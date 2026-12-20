//! Native OAuth 2.0 social identity login on `laravel::auth::social`.
//!
//! Strictly identity authentication only: no OAuth access tokens, refresh
//! tokens, or provider credentials are ever persisted in
//! `user_social_identities`.
//!
//! Linking rules are encoded in the pure [`decide_social_link`] helper so every
//! branch (login, hijacking rejection, authenticated linking, verified-email
//! auto-link, new-user creation, and unsafe-link rejection) is unit-tested
//! without a live database or OAuth provider.

use std::fmt;
use std::sync::Arc;

use kit_core::{AuditRegistry, UserId};
use laravel::auth::{Auth, Authenticated};
use laravel::auth::social::{self, User as SocialUser};
use laravel::config::social::Credentials;
use laravel::db::{self, FromRow, Row};
use laravel::http::{Json, NoContent, Redirect, Request, Response, StatusCode};
use laravel::session::Session;
use uuid::Uuid;

use crate::audit::dispatch_audit;
use crate::config::AuthConfig;
use crate::dto::SocialProviderDto;
use crate::error::AuthError;
use crate::permissions::audit_actions;
use crate::user::{AuthUser, normalize_email};

/// Audit action emitted when a user unlinks a social identity provider.
const SOCIAL_UNLINKED_ACTION: &str = "auth.social_unlinked";

/// Resolves per-provider or per-tenant OAuth client credentials dynamically at
/// request time.
pub trait SocialClientResolver: fmt::Debug + Send + Sync + 'static {
    /// Return custom OAuth credentials for `provider`, or `None` to fall back
    /// to the statically configured Laravel social credentials.
    fn resolve(&self, provider: &str) -> Option<Credentials>;
}

/// Pure policy decision produced by [`decide_social_link`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SocialLinkDecision {
    /// Sign in as the user who already owns this provider identity.
    LoginExistingLinked {
        /// Owning user identifier.
        user_id: UserId,
    },
    /// Reject linking because this provider identity belongs to a different
    /// user (`409 Conflict`).
    RejectAlreadyLinkedToOtherUser,
    /// Link this provider identity to the currently authenticated user.
    LinkToAuthenticatedUser {
        /// Authenticated user identifier.
        user_id: UserId,
    },
    /// Auto-link this provider identity to an existing verified local account
    /// matching the provider's verified e-mail address.
    AutoLinkVerifiedEmail {
        /// Matching local user identifier.
        user_id: UserId,
    },
    /// Create a brand-new user account with the provider's verified e-mail
    /// address and link the identity.
    CreateNewUser {
        /// Normalized verified e-mail address reported by the provider.
        verified_email: String,
    },
    /// Reject the login/link because linking by e-mail would be unsafe
    /// (`403` in the callback handler, [`AuthError::UnsafeSocialLink`]).
    RejectUnsafeEmailLink,
}

/// Decide how a verified OAuth callback profile maps to a local user.
///
/// Policy matrix:
/// 1. Existing identity owned by `owner`:
///    - If authenticated as a different user -> [`SocialLinkDecision::RejectAlreadyLinkedToOtherUser`].
///    - Otherwise -> [`SocialLinkDecision::LoginExistingLinked`].
/// 2. No existing identity, authenticated as `current` -> [`SocialLinkDecision::LinkToAuthenticatedUser`].
/// 3. No existing identity, unauthenticated:
///    - Requires a non-empty `provider_verified_email` (never matches or creates
///      an account from an unverified provider e-mail).
///    - If a local account already owns that e-mail: auto-links **only** when
///      `allow_verified_email_auto_link` is `true` AND the local account's
///      e-mail is already verified; otherwise returns
///      [`SocialLinkDecision::RejectUnsafeEmailLink`].
///    - Otherwise -> [`SocialLinkDecision::CreateNewUser`].
#[must_use]
pub fn decide_social_link(
    existing_identity_owner: Option<UserId>,
    current_user_id: Option<UserId>,
    existing_email_owner: Option<(UserId, bool)>,
    provider_verified_email: Option<&str>,
    allow_verified_email_auto_link: bool,
) -> SocialLinkDecision {
    if let Some(owner) = existing_identity_owner {
        if current_user_id.is_some_and(|current| current != owner) {
            return SocialLinkDecision::RejectAlreadyLinkedToOtherUser;
        }
        return SocialLinkDecision::LoginExistingLinked { user_id: owner };
    }

    if let Some(current) = current_user_id {
        return SocialLinkDecision::LinkToAuthenticatedUser { user_id: current };
    }

    let Some(verified_email) = provider_verified_email
        .map(normalize_email)
        .filter(|email| !email.is_empty())
    else {
        return SocialLinkDecision::RejectUnsafeEmailLink;
    };

    if let Some((owner, existing_verified)) = existing_email_owner {
        if allow_verified_email_auto_link && existing_verified {
            return SocialLinkDecision::AutoLinkVerifiedEmail { user_id: owner };
        }
        return SocialLinkDecision::RejectUnsafeEmailLink;
    }

    SocialLinkDecision::CreateNewUser { verified_email }
}

#[derive(Debug, Clone)]
struct UserIdRow {
    user_id: Uuid,
}

impl FromRow for UserIdRow {
    fn from_row(row: &Row) -> laravel::Result<Self> {
        Ok(Self {
            user_id: row.try_get("user_id")?,
        })
    }
}

#[derive(Debug, Clone)]
struct EmailOwnerRow {
    user_id: Uuid,
    email_verified: bool,
}

impl FromRow for EmailOwnerRow {
    fn from_row(row: &Row) -> laravel::Result<Self> {
        Ok(Self {
            user_id: row.try_get("user_id")?,
            email_verified: row.try_get("email_verified")?,
        })
    }
}

#[derive(Debug, Clone)]
struct ProviderRow {
    provider: String,
}

impl FromRow for ProviderRow {
    fn from_row(row: &Row) -> laravel::Result<Self> {
        Ok(Self {
            provider: row.try_get("provider")?,
        })
    }
}

#[derive(Debug, Clone)]
struct PasswordPresenceRow {
    has_password: bool,
}

impl FromRow for PasswordPresenceRow {
    fn from_row(row: &Row) -> laravel::Result<Self> {
        Ok(Self {
            has_password: row.try_get("has_password")?,
        })
    }
}

#[derive(Debug, Clone)]
struct CountRow {
    count: i64,
}

impl FromRow for CountRow {
    fn from_row(row: &Row) -> laravel::Result<Self> {
        Ok(Self {
            count: row.try_get("count")?,
        })
    }
}

fn provider_label(provider: &str) -> String {
    match provider.to_ascii_lowercase().as_str() {
        "google" => "Google".to_owned(),
        "github" => "GitHub".to_owned(),
        "microsoft" => "Microsoft".to_owned(),
        other => {
            let mut chars = other.chars();
            match chars.next() {
                Some(first) => first.to_ascii_uppercase().to_string() + chars.as_str(),
                None => String::new(),
            }
        }
    }
}

fn display_name_for_social_user(
    name: Option<&str>,
    nickname: Option<&str>,
    verified_email: &str,
) -> String {
    if let Some(value) = name.map(str::trim).filter(|value| !value.is_empty()) {
        return value.to_owned();
    }
    if let Some(value) = nickname.map(str::trim).filter(|value| !value.is_empty()) {
        return value.to_owned();
    }
    verified_email
        .split('@')
        .next()
        .filter(|part| !part.is_empty())
        .unwrap_or("User")
        .to_owned()
}

/// Service encapsulating identity-only social login, account linking, and
/// unlinking.
#[derive(Clone)]
pub struct SocialAuthService {
    config: AuthConfig,
    client_resolver: Option<Arc<dyn SocialClientResolver>>,
}

impl fmt::Debug for SocialAuthService {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SocialAuthService")
            .field("config", &self.config)
            .field("client_resolver", &self.client_resolver)
            .finish()
    }
}

impl SocialAuthService {
    /// Construct a new service from the auth module configuration.
    #[must_use]
    pub fn new(config: AuthConfig) -> Self {
        Self {
            config,
            client_resolver: None,
        }
    }

    /// Attach a dynamic per-provider/per-tenant OAuth client resolver.
    #[must_use]
    pub fn with_client_resolver(mut self, resolver: Arc<dyn SocialClientResolver>) -> Self {
        self.client_resolver = Some(resolver);
        self
    }

    /// Borrow the active [`AuthConfig`].
    #[must_use]
    pub fn config(&self) -> &AuthConfig {
        &self.config
    }

    /// Check whether `provider` is enabled in `config.social.enabled_providers`
    /// (case-insensitive).
    #[must_use]
    pub fn is_provider_enabled(&self, provider: &str) -> bool {
        if !self.config.social_login {
            return false;
        }
        let candidate = provider.trim();
        !candidate.is_empty()
            && self
                .config
                .social
                .enabled_providers
                .iter()
                .any(|configured| configured.eq_ignore_ascii_case(candidate))
    }

    /// Return the enabled social providers as frontend DTOs.
    #[must_use]
    pub fn enabled_provider_dtos(&self) -> Vec<SocialProviderDto> {
        if !self.config.social_login {
            return Vec::new();
        }
        self.config
            .social
            .enabled_providers
            .iter()
            .map(|id| SocialProviderDto {
                id: id.to_ascii_lowercase(),
                label: provider_label(id),
            })
            .collect()
    }

    /// Resolve optional dynamic OAuth credentials for `provider`.
    #[must_use]
    pub fn resolve_client(&self, provider: &str) -> Option<Credentials> {
        self.client_resolver
            .as_ref()
            .and_then(|resolver| resolver.resolve(provider))
    }

    /// Complete a social login or account-link callback for `profile`.
    ///
    /// Returns `(user, newly_linked)`. Never persists `profile.token.access` or
    /// `profile.token.refresh`.
    ///
    /// # Errors
    ///
    /// Returns [`AuthError::DisabledFeature`] when social login is disabled,
    /// [`AuthError::Conflict`] when the provider identity is already linked to
    /// another user (or races with another link),
    /// [`AuthError::UnsafeSocialLink`] when linking by e-mail would be unsafe,
    /// [`AuthError::EmailAlreadyTaken`] on a concurrent registration race,
    /// [`AuthError::Unauthenticated`] when the target account is missing or
    /// anonymized, or database/internal errors on unexpected failures.
    pub async fn complete_login(
        &self,
        profile: &SocialUser,
        current_user: Option<&AuthUser>,
        audit: Option<&AuditRegistry>,
    ) -> Result<(AuthUser, bool), AuthError> {
        if !self.config.social_login {
            return Err(AuthError::DisabledFeature);
        }

        let provider = profile.provider.as_str().trim().to_ascii_lowercase();
        let provider_user_id = profile.id.clone();
        let provider_verified_email = profile
            .verified_email()
            .map(normalize_email)
            .filter(|email| !email.is_empty());
        let identity_email = profile
            .email
            .as_ref()
            .map(|email| normalize_email(&email.address))
            .filter(|email| !email.is_empty());
        let identity_email_verified = profile.email.as_ref().is_some_and(|email| email.verified);
        let current_user_id = current_user.map(|user| user.id);
        let allow_auto_link = self.config.social.allow_verified_email_auto_link;
        let display_name_hint = profile.name.clone();
        let nickname_hint = profile.nickname.clone();

        let provider_for_tx = provider.clone();
        let pid_for_tx = provider_user_id.clone();

        type SocialLoginOutcome = (AuthUser, bool, Vec<&'static str>);

        let tx_result: Result<Result<SocialLoginOutcome, AuthError>, laravel::Error> =
            db::transaction(async move |tx| {
                let existing_identity = db::query!(
                    tx,
                    "SELECT user_id FROM user_social_identities \
                     WHERE provider = {provider_for_tx} AND provider_user_id = {pid_for_tx}"
                )
                .select_one_as::<UserIdRow>()
                .await?
                .map(|row| UserId::from_uuid(row.user_id));

                let existing_email_owner =
                    if existing_identity.is_none() && current_user_id.is_none() {
                        if let Some(ref verified_email) = provider_verified_email {
                            db::query!(
                                tx,
                                "SELECT id AS user_id, \
                                        (email_verified_at IS NOT NULL) AS email_verified \
                                 FROM users \
                                 WHERE email = {verified_email} AND anonymized_at IS NULL"
                            )
                            .select_one_as::<EmailOwnerRow>()
                            .await?
                            .map(|row| (UserId::from_uuid(row.user_id), row.email_verified))
                        } else {
                            None
                        }
                    } else {
                        None
                    };

                let decision = decide_social_link(
                    existing_identity,
                    current_user_id,
                    existing_email_owner,
                    provider_verified_email.as_deref(),
                    allow_auto_link,
                );

                match decision {
                    SocialLinkDecision::RejectAlreadyLinkedToOtherUser => {
                        Ok(Err(AuthError::Conflict))
                    }
                    SocialLinkDecision::RejectUnsafeEmailLink => {
                        Ok(Err(AuthError::UnsafeSocialLink))
                    }
                    SocialLinkDecision::LoginExistingLinked { user_id } => {
                        let uid = user_id.as_uuid();
                        let Some(user) = db::query!(
                            tx,
                            "SELECT id, name, email, password_hash, remember_token, \
                                    email_verified_at, two_factor_secret, two_factor_confirmed_at, \
                                    locale, timezone, is_platform_admin, anonymized_at \
                             FROM users \
                             WHERE id = {uid} AND anonymized_at IS NULL"
                        )
                        .select_one_as::<AuthUser>()
                        .await?
                        else {
                            return Ok(Err(AuthError::Unauthenticated));
                        };

                        db::query!(
                            tx,
                            "UPDATE user_social_identities \
                             SET last_login_at = now(), updated_at = now() \
                             WHERE provider = {provider_for_tx} AND provider_user_id = {pid_for_tx}"
                        )
                        .update()
                        .await?;

                        Ok(Ok((user, false, vec![audit_actions::SOCIAL_LOGIN])))
                    }
                    SocialLinkDecision::LinkToAuthenticatedUser { user_id }
                    | SocialLinkDecision::AutoLinkVerifiedEmail { user_id } => {
                        let is_auto_link =
                            matches!(decision, SocialLinkDecision::AutoLinkVerifiedEmail { .. });
                        let uid = user_id.as_uuid();
                        let Some(user) = db::query!(
                            tx,
                            "SELECT id, name, email, password_hash, remember_token, \
                                    email_verified_at, two_factor_secret, two_factor_confirmed_at, \
                                    locale, timezone, is_platform_admin, anonymized_at \
                             FROM users \
                             WHERE id = {uid} AND anonymized_at IS NULL"
                        )
                        .select_one_as::<AuthUser>()
                        .await?
                        else {
                            return Ok(Err(AuthError::Unauthenticated));
                        };

                        let identity_id = Uuid::now_v7();
                        db::query!(
                            tx,
                            "INSERT INTO user_social_identities \
                             (id, user_id, provider, provider_user_id, email, email_verified, last_login_at) \
                             VALUES ({identity_id}, {uid}, {provider_for_tx}, {pid_for_tx}, \
                                     {identity_email}, {identity_email_verified}, now())"
                        )
                        .insert()
                        .await?;

                        let actions = if is_auto_link {
                            vec![audit_actions::SOCIAL_LINKED, audit_actions::SOCIAL_LOGIN]
                        } else {
                            vec![audit_actions::SOCIAL_LINKED]
                        };
                        Ok(Ok((user, true, actions)))
                    }
                    SocialLinkDecision::CreateNewUser { verified_email } => {
                        let user_uuid = Uuid::now_v7();
                        let name = display_name_for_social_user(
                            display_name_hint.as_deref(),
                            nickname_hint.as_deref(),
                            &verified_email,
                        );
                        let password_hash: Option<&str> = None;
                        let locale = "en";
                        let timezone = "UTC";

                        let user = db::query!(
                            tx,
                            "INSERT INTO users \
                             (id, name, email, password_hash, email_verified_at, locale, timezone) \
                             VALUES ({user_uuid}, {name}, {verified_email}, {password_hash}, \
                                     now(), {locale}, {timezone}) \
                             RETURNING id, name, email, password_hash, remember_token, \
                             email_verified_at, two_factor_secret, two_factor_confirmed_at, \
                             locale, timezone, is_platform_admin, anonymized_at"
                        )
                        .insert_returning_as::<AuthUser>()
                        .await?
                        .ok_or_else(|| {
                            AuthError::Internal("insert returned no user row".to_owned())
                                .into_laravel()
                        })?;

                        let identity_id = Uuid::now_v7();
                        db::query!(
                            tx,
                            "INSERT INTO user_social_identities \
                             (id, user_id, provider, provider_user_id, email, email_verified, last_login_at) \
                             VALUES ({identity_id}, {user_uuid}, {provider_for_tx}, {pid_for_tx}, \
                                     {identity_email}, {identity_email_verified}, now())"
                        )
                        .insert()
                        .await?;

                        Ok(Ok((user, true, vec![audit_actions::SOCIAL_LOGIN])))
                    }
                }
            })
            .await;

        let (user, newly_linked, actions) = match tx_result {
            Ok(Ok(outcome)) => outcome,
            Ok(Err(auth_error)) => return Err(auth_error),
            Err(error) if db::is_unique_violation(&error) => {
                return Err(AuthError::Conflict);
            }
            Err(error) => return Err(AuthError::Database(error.to_string())),
        };

        if let Some(registry) = audit {
            for action in actions {
                dispatch_audit(
                    registry,
                    action,
                    Some(user.id),
                    None,
                    Some("user"),
                    Some(&user.id.to_string()),
                    serde_json::json!({
                        "provider": provider,
                        "provider_user_id": provider_user_id,
                        "newly_linked": newly_linked,
                    }),
                )
                .await
                .map_err(|error| AuthError::Internal(error.to_string()))?;
            }
        }

        Ok((user, newly_linked))
    }

    /// List provider identifiers currently linked to `user_id`.
    ///
    /// # Errors
    ///
    /// Returns [`AuthError::Database`] when the query fails.
    pub async fn list_linked_providers(&self, user_id: UserId) -> Result<Vec<String>, AuthError> {
        let uid = user_id.as_uuid();
        let rows = db::query!(
            "SELECT provider FROM user_social_identities \
             WHERE user_id = {uid} ORDER BY provider ASC"
        )
        .select_as::<ProviderRow>()
        .await
        .map_err(|error| AuthError::Database(error.to_string()))?;

        Ok(rows.into_iter().map(|row| row.provider).collect())
    }

    /// Unlink `provider` from `user_id`, refusing to remove the account's last
    /// remaining sign-in method (password, another social identity, or a
    /// passkey).
    ///
    /// Returns `Ok(true)` if a row was deleted, or `Ok(false)` if that provider
    /// was not linked to `user_id`.
    ///
    /// # Errors
    ///
    /// Returns [`AuthError::NotFound`] when the user does not exist or is
    /// anonymized, [`AuthError::Conflict`] when unlinking would leave the user
    /// with zero sign-in methods, or database/internal errors on unexpected
    /// failures.
    pub async fn unlink_provider(
        &self,
        user_id: UserId,
        provider: &str,
        audit: Option<&AuditRegistry>,
    ) -> Result<bool, AuthError> {
        let uid = user_id.as_uuid();
        let provider = provider.trim().to_ascii_lowercase();
        let provider_for_tx = provider.clone();

        let tx_result: Result<Result<bool, AuthError>, laravel::Error> =
            db::transaction(async move |tx| {
                // Serialize concurrent unlink requests against the user row.
                let Some(user_row) = db::query!(
                    tx,
                    "SELECT (password_hash IS NOT NULL) AS has_password \
                     FROM users \
                     WHERE id = {uid} AND anonymized_at IS NULL \
                     FOR UPDATE"
                )
                .select_one_as::<PasswordPresenceRow>()
                .await?
                else {
                    return Ok(Err(AuthError::NotFound));
                };

                let target_count = db::query!(
                    tx,
                    "SELECT COUNT(*)::BIGINT AS count \
                     FROM user_social_identities \
                     WHERE user_id = {uid} AND provider = {provider_for_tx}"
                )
                .select_one_as::<CountRow>()
                .await?
                .map_or(0, |row| row.count);

                if target_count == 0 {
                    return Ok(Ok(false));
                }

                let other_social_count = db::query!(
                    tx,
                    "SELECT COUNT(*)::BIGINT AS count \
                     FROM user_social_identities \
                     WHERE user_id = {uid} AND provider <> {provider_for_tx}"
                )
                .select_one_as::<CountRow>()
                .await?
                .map_or(0, |row| row.count);

                let passkey_count = db::query!(
                    tx,
                    "SELECT COUNT(*)::BIGINT AS count \
                     FROM user_passkeys \
                     WHERE user_id = {uid}"
                )
                .select_one_as::<CountRow>()
                .await?
                .map_or(0, |row| row.count);

                if !user_row.has_password && other_social_count == 0 && passkey_count == 0 {
                    return Ok(Err(AuthError::Conflict));
                }

                let deleted = db::query!(
                    tx,
                    "DELETE FROM user_social_identities \
                     WHERE user_id = {uid} AND provider = {provider_for_tx}"
                )
                .delete()
                .await?;

                Ok(Ok(deleted > 0))
            })
            .await;

        let deleted = match tx_result {
            Ok(Ok(deleted)) => deleted,
            Ok(Err(auth_error)) => return Err(auth_error),
            Err(error) => return Err(AuthError::Database(error.to_string())),
        };

        if deleted && let Some(registry) = audit {
            dispatch_audit(
                registry,
                SOCIAL_UNLINKED_ACTION,
                Some(user_id),
                None,
                Some("user"),
                Some(&user_id.to_string()),
                serde_json::json!({
                    "provider": provider,
                }),
            )
            .await
            .map_err(|error| AuthError::Internal(error.to_string()))?;
        }

        Ok(deleted)
    }
}

async fn resolve_service() -> laravel::Result<SocialAuthService> {
    let service = laravel::resolve::<SocialAuthService>().await?;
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

fn map_social_error(provider: &str, error: &social::Error) -> laravel::Error {
    match error {
        social::Error::Denied => {
            laravel::abort_with(StatusCode::FORBIDDEN, "The login was cancelled.")
        }
        social::Error::InvalidState => {
            laravel::abort_with(StatusCode::FORBIDDEN, "The login has expired. Please try again.")
        }
        social::Error::UnknownProvider(_) | social::Error::NotConfigured(_) => {
            laravel::abort_with(StatusCode::NOT_FOUND, "Not Found")
        }
        social::Error::Provider(message) => {
            tracing::warn!(provider = %provider, error = %message, "social provider callback failed");
            laravel::abort_with(StatusCode::BAD_GATEWAY, "Social identity provider error.")
        }
    }
}

fn normalize_prefix(prefix: &str) -> String {
    let trimmed = prefix.trim().trim_matches('/');
    if trimmed.is_empty() {
        return String::new();
    }
    format!("/{trimmed}")
}

fn resolve_client_with_redirect(
    service: &SocialAuthService,
    provider: &str,
) -> Option<Credentials> {
    let mut credentials = service
        .resolve_client(provider)
        .or_else(|| laravel::config().social.client(provider).cloned())?;
    if credentials.redirect.is_none() {
        let prefix = normalize_prefix(&service.config().route_prefix);
        credentials.redirect = Some(format!("{prefix}/auth/social/{provider}/callback"));
    }
    Some(credentials)
}

/// `GET /auth/social/{provider}/redirect` — redirects the user to the OAuth 2.0
/// provider authorization endpoint.
///
/// # Errors
///
/// Returns `403` when social login is disabled, `404` when the provider is
/// disabled or unconfigured, or `500` when the session or
/// [`SocialAuthService`] is unavailable.
pub async fn redirect_to_provider(request: Request) -> laravel::Result<Redirect> {
    let service = resolve_service().await?;
    if !service.config().social_login {
        return Err(AuthError::DisabledFeature.into_laravel());
    }

    let provider = request
        .route("provider")
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    if !service.is_provider_enabled(&provider) {
        return Err(AuthError::NotFound.into_laravel());
    }

    let mut pending = social::provider(provider.clone());
    if let Some(credentials) = resolve_client_with_redirect(&service, &provider) {
        pending = pending.client(credentials);
    }

    pending.redirect()
}

/// `GET /auth/social/{provider}/callback` — validates the single-use `state`
/// and PKCE verifier via `laravel::auth::social`, applies
/// [`decide_social_link`], and logs the user in (or links the identity to the
/// active session).
///
/// # Errors
///
/// Returns `403` when social login is disabled, the user denied consent, the
/// OAuth state is invalid, or automatic linking would be unsafe; `404` when the
/// provider is disabled or unconfigured; `409` when the identity is already
/// linked to another user; `502` on upstream provider errors; or `500` on
/// session/database errors.
pub async fn handle_callback(
    auth: Auth<AuthUser>,
    session: Session,
    request: Request,
) -> laravel::Result<Response> {
    let service = resolve_service().await?;
    if !service.config().social_login {
        return Err(AuthError::DisabledFeature.into_laravel());
    }

    let provider = request
        .route("provider")
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    if !service.is_provider_enabled(&provider) {
        return Err(AuthError::NotFound.into_laravel());
    }

    let mut pending = social::provider(provider.clone());
    if let Some(credentials) = resolve_client_with_redirect(&service, &provider) {
        pending = pending.client(credentials);
    }

    let profile = pending
        .user()
        .await
        .map_err(|error| map_social_error(&provider, &error))?;

    let current_user = auth.user().await?;
    let audit = resolve_audit().await;

    let (user, newly_linked) = match service
        .complete_login(&profile, current_user.as_ref(), audit.as_ref())
        .await
    {
        Ok(result) => result,
        Err(AuthError::UnsafeSocialLink) => {
            return Err(laravel::abort_with(
                StatusCode::FORBIDDEN,
                AuthError::UnsafeSocialLink.public_message(),
            ));
        }
        Err(error) => return Err(error.into_laravel()),
    };

    if current_user.is_none() {
        auth.login(&user).await?;
        session.regenerate()?;
    }

    let redirect_to = service.config().home_redirect.clone();
    if request.expects_json() && !is_inertia_visit(&request) {
        Ok(Response::new(Json(serde_json::json!({
            "status": "ok",
            "userId": user.id.to_string(),
            "newlyLinked": newly_linked,
            "redirect": redirect_to,
        }))))
    } else {
        Ok(Response::new(Redirect::to(redirect_to)))
    }
}

/// `DELETE /user/social/{provider}` — unlink a social identity provider from
/// the authenticated account, refusing to remove the last sign-in method.
///
/// # Errors
///
/// Returns `403` when social login is disabled, `404` when the provider is not
/// linked to the caller, `409` when unlinking would leave the user with zero
/// sign-in methods, or `500` on database/service errors.
pub async fn unlink_provider_handler(
    user: Authenticated<AuthUser>,
    request: Request,
) -> laravel::Result<NoContent> {
    let service = resolve_service().await?;
    if !service.config().social_login {
        return Err(AuthError::DisabledFeature.into_laravel());
    }

    let provider = request
        .route("provider")
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    let audit = resolve_audit().await;
    let deleted = service
        .unlink_provider(user.0.id, &provider, audit.as_ref())
        .await
        .map_err(AuthError::into_laravel)?;
    if !deleted {
        return Err(AuthError::NotFound.into_laravel());
    }

    Ok(NoContent)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decide_social_link_covers_full_policy_matrix() {
        let owner = UserId::new();
        let other = UserId::new();

        // 1. Existing identity owned by `owner`, unauthenticated -> login as owner.
        assert_eq!(
            decide_social_link(Some(owner), None, None, None, true),
            SocialLinkDecision::LoginExistingLinked { user_id: owner }
        );

        // 2. Existing identity owned by `owner`, authenticated as same owner -> login/no-op.
        assert_eq!(
            decide_social_link(Some(owner), Some(owner), None, None, true),
            SocialLinkDecision::LoginExistingLinked { user_id: owner }
        );

        // 3. Existing identity owned by `owner`, authenticated as different user -> hijack reject.
        assert_eq!(
            decide_social_link(Some(owner), Some(other), None, Some("a@example.com"), true),
            SocialLinkDecision::RejectAlreadyLinkedToOtherUser
        );

        // 4. Unlinked identity, authenticated user -> link to current user even without email.
        assert_eq!(
            decide_social_link(None, Some(other), None, None, false),
            SocialLinkDecision::LinkToAuthenticatedUser { user_id: other }
        );

        // 5. Unlinked identity, unauthenticated, verified provider email matches verified local user, auto-link ON.
        assert_eq!(
            decide_social_link(
                None,
                None,
                Some((owner, true)),
                Some("  Alice@Example.com "),
                true,
            ),
            SocialLinkDecision::AutoLinkVerifiedEmail { user_id: owner }
        );

        // 6. Unlinked identity, unauthenticated, verified provider email matches verified local user, auto-link OFF.
        assert_eq!(
            decide_social_link(
                None,
                None,
                Some((owner, true)),
                Some("alice@example.com"),
                false,
            ),
            SocialLinkDecision::RejectUnsafeEmailLink
        );

        // 7. Unlinked identity, unauthenticated, verified provider email matches UNVERIFIED local user -> reject pre-hijack.
        assert_eq!(
            decide_social_link(
                None,
                None,
                Some((owner, false)),
                Some("alice@example.com"),
                true,
            ),
            SocialLinkDecision::RejectUnsafeEmailLink
        );

        // 8. Unlinked identity, unauthenticated, verified provider email with no existing owner -> create normalized user.
        assert_eq!(
            decide_social_link(None, None, None, Some("  NewUser@Example.COM "), true),
            SocialLinkDecision::CreateNewUser {
                verified_email: "newuser@example.com".to_owned(),
            }
        );

        // 9. Unlinked identity, unauthenticated, NO verified provider email -> reject.
        assert_eq!(
            decide_social_link(None, None, None, None, true),
            SocialLinkDecision::RejectUnsafeEmailLink
        );

        // 10. Blank verified provider email -> reject.
        assert_eq!(
            decide_social_link(None, None, None, Some("   "), true),
            SocialLinkDecision::RejectUnsafeEmailLink
        );
    }

    #[test]
    fn is_provider_enabled_is_case_insensitive_and_rejects_unknown() {
        let service = SocialAuthService::new(AuthConfig::default());
        assert!(service.is_provider_enabled("google"));
        assert!(service.is_provider_enabled("GOOGLE"));
        assert!(service.is_provider_enabled("GitHub"));
        assert!(service.is_provider_enabled("microsoft"));
        assert!(!service.is_provider_enabled("gitlab"));
        assert!(!service.is_provider_enabled(""));
        assert!(!service.is_provider_enabled("   "));

        let disabled = SocialAuthService::new(AuthConfig::default().with_social_login(false));
        assert!(!disabled.is_provider_enabled("google"));
        assert!(disabled.enabled_provider_dtos().is_empty());
    }

    #[test]
    fn enabled_provider_dtos_formats_labels() {
        let service = SocialAuthService::new(AuthConfig::default());
        let dtos = service.enabled_provider_dtos();
        assert_eq!(dtos.len(), 3);
        assert_eq!(dtos[0].id, "google");
        assert_eq!(dtos[0].label, "Google");
        assert_eq!(dtos[1].id, "github");
        assert_eq!(dtos[1].label, "GitHub");
        assert_eq!(dtos[2].id, "microsoft");
        assert_eq!(dtos[2].label, "Microsoft");
    }
}
