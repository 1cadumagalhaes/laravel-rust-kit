//! Passwordless magic-link sign-in flow (P0-B §5).
//!
//! Security guarantees:
//! - Anti-enumeration: unknown emails receive the exact same generic response
//!   and execute a dummy HMAC-SHA256 computation to match found-path timing.
//! - Anti-prefetch: `GET /auth/magic/{token}` performs **zero** database writes
//!   and renders a confirmation form carrying the session CSRF token.
//! - Single-use atomic consumption: `POST /auth/magic/{token}` verifies the
//!   framework signature (`ValidateSignature`), CSRF token, and atomically sets
//!   `used_at = now()` inside a single `UPDATE ... RETURNING` query keyed only
//!   by `HMAC-SHA256(APP_KEY, raw_token)` (never by email).
//! - Key rotation: consumption tries the active `APP_KEY` followed by all
//!   `APP_PREVIOUS_KEYS`.
//! - Clock skew: signed URL TTL is sized at or above the database token TTL so
//!   the URL signature is a cheap pre-filter while PostgreSQL `expires_at > now()`
//!   remains authoritative.

use std::net::IpAddr;

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use jiff::SignedDuration;
use kit_core::inertia::render_page;
use kit_core::mail::MagicLinkMail;
use kit_core::{AccountId, AuditRegistry, IsoDateTime, UserId};
use laravel::auth::Auth;
use laravel::db::{self, FromRow, Row};
use laravel::http::{Json, Redirect, Request, Response, StatusCode};
use laravel::inertia::ValidationErrors;
use laravel::rate_limit::{self, Limit};
use laravel::session::Session;
use laravel::view::Html;
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::audit::dispatch_audit;
use crate::config::AuthConfig;
use crate::dto::{MagicLinkPageMode, MagicLinkPageProps};
use crate::error::AuthError;
use crate::mail::AuthMailService;
use crate::permissions::audit_actions;
use crate::provider::{validation_error_response, wants_pure_json};
use crate::user::{
    AuthUser, all_app_key_bytes, app_key_bytes, find_user_by_email, find_user_by_id, hmac_sha256,
    normalize_email, sign_app_url,
};

/// Generic response returned by the magic-link request endpoint regardless of
/// whether the submitted e-mail address matches an account.
pub const GENERIC_MAGIC_LINK_MESSAGE: &str =
    "If an account exists for that email address, we have sent a sign-in link.";

/// Generic error message returned when a magic link is invalid, expired, or
/// already consumed.
pub const GENERIC_MAGIC_LINK_INVALID: &str = "This sign-in link is invalid or has expired.";

/// Row returned by the atomic single-use `UPDATE ... RETURNING` consume query.
#[derive(Debug, Clone)]
struct ConsumedTokenRow {
    user_id: Uuid,
    account_id: Option<Uuid>,
    email: String,
}

impl FromRow for ConsumedTokenRow {
    fn from_row(row: &Row) -> laravel::Result<Self> {
        Ok(Self {
            user_id: row.try_get("user_id")?,
            account_id: row.try_get("account_id")?,
            email: row.try_get("email")?,
        })
    }
}

/// Escape HTML special characters before interpolating values into raw HTML
/// attributes.
#[must_use]
pub fn escape_html_attr(value: &str) -> String {
    let mut escaped = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '&' => escaped.push_str("&amp;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&#x27;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            _ => escaped.push(ch),
        }
    }
    escaped
}

/// Compute the keyed HMAC-SHA256 digest stored in `magic_link_tokens.token_hash`.
///
/// The e-mail address is intentionally excluded from the digest and lookup key
/// so timing probes cannot distinguish a wrong e-mail from a wrong token.
///
/// # Panics
///
/// Panics only if the HMAC engine rejects the key (never happens for SHA-256).
#[must_use]
pub fn magic_link_token_hash(key: &[u8], raw_token: &str) -> [u8; 32] {
    hmac_sha256(key, raw_token.as_bytes()).expect("HMAC-SHA256 accepts keys of any length")
}

/// Generate a 32-byte cryptographically random magic-link token encoded as
/// URL-safe Base64 without padding (43 characters).
///
/// # Errors
///
/// Returns [`AuthError::Crypto`] when the OS random number generator fails.
pub fn generate_raw_token() -> Result<String, AuthError> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|_| AuthError::Crypto("CSPRNG failed".to_owned()))?;
    Ok(URL_SAFE_NO_PAD.encode(bytes))
}

/// Service encapsulating magic-link issuance and atomic single-use
/// consumption.
#[derive(Debug, Clone)]
pub struct MagicLinkService {
    config: AuthConfig,
}

impl MagicLinkService {
    /// Construct a new service from the auth module configuration.
    #[must_use]
    pub fn new(config: AuthConfig) -> Self {
        Self { config }
    }

    /// Borrow the active [`AuthConfig`].
    #[must_use]
    pub fn config(&self) -> &AuthConfig {
        &self.config
    }

    /// Issue a magic sign-in link for `email`, if a matching active account
    /// exists.
    ///
    /// Enforces dual per-IP and per-e-mail rate limits, performs a dummy HMAC
    /// computation on unknown e-mails to prevent timing-based enumeration,
    /// invalidates prior unused tokens for the user inside a transaction, and
    /// delivers a temporary signed URL via `mail`.
    ///
    /// # Errors
    ///
    /// Returns [`AuthError::DisabledFeature`] when magic links are disabled,
    /// [`AuthError::Validation`] when `email` is blank,
    /// [`AuthError::RateLimited`] when either rate limit is exceeded,
    /// [`AuthError::InvalidConfig`] when `APP_KEY` or `APP_URL` is missing or
    /// invalid, or database/crypto errors on unexpected failures. Mail delivery
    /// errors are logged with redaction and return `Ok(())` so mail failures
    /// cannot reveal whether an account exists.
    pub async fn request_link(
        &self,
        email: &str,
        requested_ip: Option<&str>,
        mail: &AuthMailService,
        audit: Option<&AuditRegistry>,
    ) -> Result<(), AuthError> {
        if !self.config.magic_links {
            return Err(AuthError::DisabledFeature);
        }

        let normalized = normalize_email(email);
        if normalized.is_empty() {
            return Err(AuthError::Validation(
                "email address is required".to_owned(),
            ));
        }

        let cfg = &self.config.magic_link;
        let ip_key = format!(
            "kit_auth:magic:ip:{}",
            requested_ip.unwrap_or("unknown").trim()
        );
        check_rate_limit(&ip_key, Limit::per_minute(cfg.ip_rate_limit_per_min)).await?;

        let email_key = format!("kit_auth:magic:email:{normalized}");
        check_rate_limit(&email_key, Limit::per_minute(cfg.email_rate_limit_per_min)).await?;

        let key = app_key_bytes()?;
        let user = find_user_by_email(&normalized)
            .await
            .map_err(|error| AuthError::Database(error.to_string()))?;

        let Some(user) = user else {
            // Match work on the found path so timing does not leak account existence.
            let mut dummy = [0u8; 32];
            getrandom::fill(&mut dummy)
                .map_err(|_| AuthError::Crypto("CSPRNG failed".to_owned()))?;
            let _ = hmac_sha256(&key, &dummy)?;
            return Ok(());
        };

        let raw_token = generate_raw_token()?;
        let token_hash = magic_link_token_hash(&key, &raw_token).to_vec();
        let ttl_secs = i64::try_from(cfg.token_ttl_secs).map_err(|_| {
            AuthError::InvalidConfig("magic_link.token_ttl_secs overflows i64".to_owned())
        })?;
        let expires_at = laravel::now()
            .timestamp()
            .checked_add(SignedDuration::from_secs(ttl_secs))
            .map_err(|_| AuthError::Internal("magic-link expiry overflow".to_owned()))?;

        let uid = user.id.as_uuid();
        let token_id = Uuid::now_v7();
        let account_id: Option<Uuid> = None;
        let ip_bound = requested_ip
            .map(str::trim)
            .filter(|ip| ip.parse::<IpAddr>().is_ok())
            .unwrap_or("")
            .to_owned();
        let email_for_db = normalized.clone();
        let hash_for_db = token_hash;

        db::transaction(async move |tx| {
            // Serialize concurrent link requests for the same user so two live tokens
            // can never coexist.
            db::query!(tx, "SELECT id FROM users WHERE id = {uid} FOR UPDATE")
                .select_one()
                .await?;

            db::query!(
                tx,
                "UPDATE magic_link_tokens \
                 SET used_at = now(), updated_at = now() \
                 WHERE user_id = {uid} AND used_at IS NULL"
            )
            .update()
            .await?;

            db::query!(
                tx,
                "INSERT INTO magic_link_tokens \
                 (id, user_id, account_id, email, token_hash, expires_at, requested_ip) \
                 VALUES ({token_id}, {uid}, {account_id}, {email_for_db}, {hash_for_db}, \
                         {expires_at}, NULLIF({ip_bound}, '')::inet)"
            )
            .insert()
            .await?;

            Ok(())
        })
        .await
        .map_err(|error| AuthError::Database(error.to_string()))?;

        let url_ttl_secs = i64::try_from(cfg.signed_url_ttl_secs).map_err(|_| {
            AuthError::InvalidConfig("magic_link.signed_url_ttl_secs overflows i64".to_owned())
        })?;
        let url_expires_at = laravel::now()
            .timestamp()
            .checked_add(SignedDuration::from_secs(url_ttl_secs))
            .map_err(|_| AuthError::Internal("magic-link URL expiry overflow".to_owned()))?;
        let prefix = self.config.route_prefix.trim_end_matches('/');
        let magic_link_url = sign_app_url(
            &format!("{prefix}/auth/magic/{raw_token}"),
            url_expires_at,
        )?;

        match mail
            .send_magic_link(&MagicLinkMail {
                to: normalized.clone(),
                magic_link_url,
                expires_at: Some(IsoDateTime::from_timestamp(expires_at)),
            })
            .await
        {
            Ok(()) => {}
            Err(AuthError::Mail(error)) => {
                tracing::warn!(error = %error, "failed to send a magic-link e-mail");
            }
            Err(error) => return Err(error),
        }

        if let Some(registry) = audit {
            let email_hash = hex::encode(Sha256::digest(normalized.as_bytes()));
            dispatch_audit(
                registry,
                audit_actions::MAGIC_LINK_REQUESTED,
                Some(user.id),
                None,
                Some("user"),
                Some(&user.id.to_string()),
                serde_json::json!({
                    "email_hash": email_hash,
                    "expires_at": expires_at.to_string(),
                }),
            )
            .await
            .map_err(|error| AuthError::Internal(error.to_string()))?;
        }

        Ok(())
    }

    /// Atomically consume a magic-link token and return the associated active
    /// user.
    ///
    /// Tries the active `APP_KEY` followed by every rotation key in
    /// `APP_PREVIOUS_KEYS`. The lookup uses only `token_hash` (never e-mail),
    /// and marking `used_at = now()` happens in the same `UPDATE ... RETURNING`
    /// statement so concurrent requests can never consume the same token twice.
    ///
    /// # Errors
    ///
    /// Returns [`AuthError::DisabledFeature`] when magic links are disabled,
    /// [`AuthError::InvalidConfig`] when `APP_KEY` is missing or invalid,
    /// [`AuthError::InvalidToken`] when no unused, unexpired row matches (or
    /// the user has been anonymized/deleted), or database/internal errors on
    /// unexpected failures.
    pub async fn consume_token(
        &self,
        raw_token: &str,
        audit: Option<&AuditRegistry>,
    ) -> Result<AuthUser, AuthError> {
        if !self.config.magic_links {
            return Err(AuthError::DisabledFeature);
        }
        if raw_token.is_empty() {
            return Err(AuthError::InvalidToken);
        }

        let keys = all_app_key_bytes()?;
        for key in &keys {
            let hash = magic_link_token_hash(key, raw_token).to_vec();
            let row = db::query!(
                "UPDATE magic_link_tokens \
                 SET used_at = now(), updated_at = now() \
                 WHERE token_hash = {hash} \
                   AND used_at IS NULL \
                   AND expires_at > now() \
                 RETURNING user_id, account_id, email"
            )
            .update_returning_as::<ConsumedTokenRow>()
            .await
            .map_err(|error| AuthError::Database(error.to_string()))?;

            if let Some(consumed) = row {
                let user = find_user_by_id(UserId::from_uuid(consumed.user_id))
                    .await
                    .map_err(|error| AuthError::Database(error.to_string()))?
                    .ok_or(AuthError::InvalidToken)?;

                if let Some(registry) = audit {
                    let email_hash = hex::encode(Sha256::digest(consumed.email.as_bytes()));
                    dispatch_audit(
                        registry,
                        audit_actions::MAGIC_LINK_CONSUMED,
                        Some(user.id),
                        consumed.account_id.map(AccountId::from_uuid),
                        Some("user"),
                        Some(&user.id.to_string()),
                        serde_json::json!({
                            "email_hash": email_hash,
                        }),
                    )
                    .await
                    .map_err(|error| AuthError::Internal(error.to_string()))?;
                }

                return Ok(user);
            }
        }

        Err(AuthError::InvalidToken)
    }
}

async fn check_rate_limit(key: &str, limit: Limit) -> Result<(), AuthError> {
    match rate_limit::attempt(key, limit).await {
        Ok(Ok(_)) => Ok(()),
        Ok(Err(_)) => Err(AuthError::RateLimited),
        Err(error) => Err(AuthError::Internal(error.to_string())),
    }
}

async fn resolve_service() -> laravel::Result<MagicLinkService> {
    let service = laravel::resolve::<MagicLinkService>().await?;
    Ok((*service).clone())
}

async fn resolve_audit() -> Option<AuditRegistry> {
    laravel::context::Context::current()?;
    laravel::resolve::<AuditRegistry>()
        .await
        .ok()
        .map(|registry| (*registry).clone())
}

fn is_inertia_visit(request: &Request) -> bool {
    request.header("x-inertia").is_some()
}

/// `GET /auth/magic-link` — renders the magic-link request page (Inertia or
/// JSON).
///
/// # Errors
///
/// Returns `403` when magic links are disabled, or `500` when
/// [`MagicLinkService`] is not bound in the application container.
pub async fn show_request_page(request: Request) -> laravel::Result<Response> {
    let service = resolve_service().await?;
    if !service.config().magic_links {
        return Err(AuthError::DisabledFeature.into_laravel());
    }

    let props = MagicLinkPageProps {
        mode: MagicLinkPageMode::Request,
        confirm_url: None,
        csrf_token: None,
        status: None,
    };

    if request.expects_json() && !is_inertia_visit(&request) {
        Ok(Response::new(Json(props)))
    } else {
        Ok(Response::new(render_page(props)))
    }
}

/// `POST /auth/magic-link` — CSRF-protected endpoint that requests a magic
/// sign-in link and always returns the same generic response.
///
/// Pure JSON callers keep the exact contract: `422` for a blank address, `429`
/// when rate-limited, and the generic `200` body either way. Inertia browser
/// submits get the error flashed with a `303` back to the request page, and the
/// same generic sentence flashed on success.
///
/// # Errors
///
/// Returns `403` when magic links are disabled, `422` when the request payload
/// is invalid, `429` when rate-limited, or `500` on unexpected service errors.
/// Mail delivery failures are logged with redaction and still return the same
/// generic success response so they cannot reveal account existence.
pub async fn send_magic_link(request: Request) -> laravel::Result<Response> {
    let service = resolve_service().await?;
    if !service.config().magic_links {
        return Err(AuthError::DisabledFeature.into_laravel());
    }

    let input = request.parse::<Map<String, Value>>()?;
    let raw_email = input
        .get("email")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();
    let normalized = normalize_email(&raw_email);
    let pure_json = wants_pure_json(&request);
    if !pure_json {
        let message = if normalized.is_empty() {
            Some("The email field is required.")
        } else if crate::password::is_valid_email(&normalized) {
            None
        } else {
            Some("The email field must be a valid email address.")
        };
        if let Some(message) = message {
            return Ok(validation_error_response(
                &request,
                service.config(),
                "/auth/magic-link",
                ValidationErrors::new().with("email", message),
            ));
        }
    }

    let mail = laravel::resolve::<AuthMailService>().await?;
    let audit = resolve_audit().await;
    let requested_ip = request.ip().to_string();

    if let Err(error) = service
        .request_link(&raw_email, Some(&requested_ip), &mail, audit.as_ref())
        .await
    {
        if pure_json {
            return Err(error.into_laravel());
        }
        let message = match &error {
            AuthError::RateLimited => {
                Some("Too many magic link requests. Please try again later.".to_owned())
            }
            AuthError::Validation(message) => Some(message.clone()),
            _ => None,
        };
        let Some(message) = message else {
            return Err(error.into_laravel());
        };
        return Ok(validation_error_response(
            &request,
            service.config(),
            "/auth/magic-link",
            ValidationErrors::new().with("email", message),
        ));
    }

    if pure_json {
        Ok(Response::new(Json(serde_json::json!({
            "status": GENERIC_MAGIC_LINK_MESSAGE,
        }))))
    } else {
        let prefix = service.config().route_prefix.trim_end_matches('/');
        Ok(Response::new(
            Redirect::to(format!("{prefix}/auth/magic-link"))
                .status(StatusCode::SEE_OTHER)
                .with("status", laravel::lang::get!(GENERIC_MAGIC_LINK_MESSAGE)),
        ))
    }
}

/// `GET /auth/magic/{token}` — prefetch-safe confirmation landing page.
///
/// Mounted with `ValidateSignature` middleware. Performs **zero** database
/// writes so corporate mail scanners and link prefetchers never consume the
/// token.
///
/// # Errors
///
/// Returns `403` when magic links are disabled or `500` when the session/CSRF
/// token or [`MagicLinkService`] is unavailable.
pub async fn show_magic_link(request: Request) -> laravel::Result<Response> {
    let service = resolve_service().await?;
    if !service.config().magic_links {
        return Err(AuthError::DisabledFeature.into_laravel());
    }

    let _token = request.route("token").unwrap_or_default();
    let csrf = laravel::session::csrf_token()?;
    let confirm_url = request
        .uri()
        .path_and_query()
        .map_or_else(|| request.path().to_owned(), |pq| pq.as_str().to_owned());

    if is_inertia_visit(&request) {
        return Ok(Response::new(render_page(MagicLinkPageProps {
            mode: MagicLinkPageMode::Confirm,
            confirm_url: Some(confirm_url),
            csrf_token: Some(csrf),
            status: None,
        })));
    }

    let escaped_confirm_url = escape_html_attr(&confirm_url);
    let escaped_csrf = escape_html_attr(&csrf);
    Ok(Response::new(Html::raw(format!(
        "<form method=\"post\" action=\"{escaped_confirm_url}\">\
         <input type=\"hidden\" name=\"_token\" value=\"{escaped_csrf}\">\
         <button type=\"submit\">Sign in</button>\
         </form>"
    ))))
}

/// `POST /auth/magic/{token}` — consumes the single-use magic-link token and
/// starts an authenticated session.
///
/// Mounted with `ValidateSignature` middleware and the `web` CSRF middleware.
/// Invalid, expired, or replayed tokens always return `403 Forbidden` with
/// [`GENERIC_MAGIC_LINK_INVALID`].
///
/// # Errors
///
/// Returns `403` when magic links are disabled or the token is invalid,
/// expired, or already used, or `500` on session/database errors.
pub async fn consume_magic_link(
    auth: Auth<AuthUser>,
    session: Session,
    request: Request,
) -> laravel::Result<Response> {
    let service = resolve_service().await?;
    if !service.config().magic_links {
        return Err(AuthError::DisabledFeature.into_laravel());
    }

    let token = request.route("token").unwrap_or_default().to_owned();
    let audit = resolve_audit().await;

    let user = match service.consume_token(&token, audit.as_ref()).await {
        Ok(user) => user,
        Err(AuthError::InvalidToken | AuthError::ExpiredToken) => {
            return Err(laravel::abort_with(
                StatusCode::FORBIDDEN,
                GENERIC_MAGIC_LINK_INVALID,
            ));
        }
        Err(error) => return Err(error.into_laravel()),
    };

    auth.login(&user).await?;
    session.regenerate()?;

    let redirect_to = service.config().home_redirect.clone();
    if request.expects_json() && !is_inertia_visit(&request) {
        Ok(Response::new(Json(serde_json::json!({
            "status": "ok",
            "userId": user.id.to_string(),
            "redirect": redirect_to,
        }))))
    } else {
        Ok(Response::new(Redirect::to(redirect_to)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escape_html_attr_escapes_all_special_characters() {
        let raw = r#"<a href="x?a=1&b=2" onclick='alert(1)'>"#;
        let escaped = escape_html_attr(raw);
        assert_eq!(
            escaped,
            "&lt;a href=&quot;x?a=1&amp;b=2&quot; onclick=&#x27;alert(1)&#x27;&gt;"
        );
        assert!(!escaped.contains('<'));
        assert!(!escaped.contains('>'));
        assert!(!escaped.contains('"'));
        assert!(!escaped.contains('\''));
    }

    #[test]
    fn magic_link_token_hash_is_deterministic_key_sensitive_and_email_independent() {
        let key_a = b"app-key-alpha-0123456789abcdef01";
        let key_b = b"app-key-bravo-0123456789abcdef01";
        let token = "sample-raw-magic-token-value";

        let hash_a1 = magic_link_token_hash(key_a, token);
        let hash_a2 = magic_link_token_hash(key_a, token);
        let hash_b = magic_link_token_hash(key_b, token);

        assert_eq!(hash_a1, hash_a2);
        assert_ne!(hash_a1, hash_b);

        // Digest depends strictly on (key, raw_token), never on any email address.
        let direct = hmac_sha256(key_a, token.as_bytes()).expect("hmac succeeds");
        assert_eq!(hash_a1, direct);
        assert_ne!(
            hash_a1,
            magic_link_token_hash(key_a, &format!("{token}:alice@example.test"))
        );
    }

    #[test]
    fn generate_raw_token_produces_unique_url_safe_tokens() {
        let first = generate_raw_token().expect("first token");
        let second = generate_raw_token().expect("second token");

        assert!(first.len() >= 43, "32 bytes base64url should be 43 chars");
        assert!(second.len() >= 43);
        assert_ne!(first, second);
        assert!(
            first
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_'),
            "token must be URL-safe without padding"
        );
        assert!(!first.contains('='));
    }

    #[test]
    fn generic_messages_do_not_leak_account_existence() {
        let request_msg = GENERIC_MAGIC_LINK_MESSAGE.to_ascii_lowercase();
        assert!(request_msg.contains("if an account exists"));
        assert!(!request_msg.contains("not found"));
        assert!(!request_msg.contains("registered"));

        let invalid_msg = GENERIC_MAGIC_LINK_INVALID.to_ascii_lowercase();
        assert!(invalid_msg.contains("invalid or has expired"));
        assert!(!invalid_msg.contains("already used"));
        assert!(!invalid_msg.contains("replayed"));
        assert!(!invalid_msg.contains("not found"));
    }
}
