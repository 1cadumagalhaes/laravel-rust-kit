//! TOTP multi-factor authentication: enrollment, challenge verification, and
//! one-time recovery codes.
//!
//! Secrets come from the operating-system CSPRNG, are stored encrypted with the
//! application key (`APP_KEY`, and readable through `APP_PREVIOUS_KEYS` while a
//! key rotates), and are never written to logs or audit metadata. Every accepted
//! time step is reserved in the cache under a per-user key, so a captured code
//! cannot be replayed. Recovery codes are stored only as keyed HMAC-SHA256
//! hashes and spent by a single atomic `UPDATE ... RETURNING` statement, so two
//! concurrent requests can never both spend the same code.

use std::fmt;

use kit_core::{AuditRegistry, UserId, render_page};
use laravel::auth::Auth;
use laravel::container::Inject;
use laravel::db;
use laravel::http::{IntoResponse, Json, Redirect, Request, Response, StatusCode};
use laravel::rate_limit::{self, Limit};
use laravel::session::Session;
use laravel::time::ToSpan;
use serde_json::{Map, Value, json};
use subtle::ConstantTimeEq;
use uuid::Uuid;

use crate::audit::{dispatch_audit, dispatch_audit_from_app};
use crate::config::{AuthConfig, TotpConfig};
use crate::dto::MfaChallengePageProps;
use crate::error::AuthError;
use crate::permissions::audit_actions;
use crate::user::{
    AuthUser, all_app_key_bytes, app_key_bytes, find_user_by_id, hmac_sha256, normalize_email,
};

/// Session key holding the user id that passed the password step and still owes
/// a second factor.
pub const MFA_PENDING_USER_KEY: &str = "auth.mfa.pending_user_id";
/// Session key holding the remember-me choice made during the password step.
pub const MFA_PENDING_REMEMBER_KEY: &str = "auth.mfa.pending_remember";

/// Seconds covered by one TOTP time step (RFC 6238 recommends 30).
const TOTP_STEP_SECS: u64 = 30;
/// Digits in a generated TOTP code (RFC 6238 compatible with every authenticator).
const TOTP_DIGITS: u8 = 6;
/// Shortest accepted TOTP secret, in Base32 characters (130 bits).
const MIN_SECRET_LENGTH: usize = 26;
/// Upper bound on accepted clock skew, protecting the replay cache from abuse.
const MAX_WINDOW: u32 = 10;
/// Cache key prefix for per-user time-step reservations.
const TOTP_REPLAY_KEY_PREFIX: &str = "kit_auth:totp";
/// RFC 4648 Base32 alphabet, used for TOTP secrets.
const BASE32_ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";
/// Alphabet for recovery codes: uppercase alphanumerics without `0`, `1`, `I`, `O`.
const RECOVERY_ALPHABET: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
// Ensure uniform byte-to-alphabet mapping with zero modulo bias.
const _: () = assert!(256 % RECOVERY_ALPHABET.len() == 0);
/// Groups in a recovery code (`XXXXX-XXXXX-XXXXX-XXXXX`).
const RECOVERY_GROUPS: usize = 4;
/// Characters per recovery code group.
const RECOVERY_GROUP_LENGTH: usize = 5;
/// Side length of the generated QR code image, in CSS pixels.
const QR_IMAGE_PIXELS: u32 = 192;
/// Quiet zone around the QR code, in modules (the spec asks for 4).
const QR_QUIET_ZONE: usize = 4;

/// A freshly generated TOTP enrollment, shown to the user exactly once.
///
/// `Debug` redacts both the secret and the recovery codes, so the value can be
/// logged in an error path without leaking either.
#[derive(Clone, PartialEq, Eq)]
pub struct TotpSetup {
    /// Raw Base32 TOTP secret, for manual entry.
    pub secret: String,
    /// `otpauth://` URL an authenticator app scans.
    pub otpauth_url: String,
    /// Inline SVG QR code of [`TotpSetup::otpauth_url`].
    pub qr_code_svg: String,
    /// One-time recovery codes, in plain text because they are shown only now.
    pub recovery_codes: Vec<String>,
}

impl fmt::Debug for TotpSetup {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TotpSetup")
            .field("secret", &"[redacted]")
            .field("otpauth_url", &"[redacted]")
            .field(
                "qr_code_svg",
                &format_args!("[svg; {} bytes]", self.qr_code_svg.len()),
            )
            .field("recovery_codes", &"[redacted]")
            .finish()
    }
}

/// TOTP enrollment and verification backed by the `users` and
/// `user_recovery_codes` tables.
#[derive(Debug, Clone, Default)]
pub struct TotpService {
    config: TotpConfig,
}

impl TotpService {
    /// Build the service for a TOTP configuration.
    #[must_use]
    pub fn new(config: TotpConfig) -> Self {
        Self { config }
    }

    /// The TOTP configuration this service was built with.
    #[must_use]
    pub const fn config(&self) -> &TotpConfig {
        &self.config
    }

    /// Build an `otpauth://totp/` URL for an enrollment.
    ///
    /// The issuer and the account name are percent-encoded, and the label joins
    /// them with the colon the Key URI format requires. Parameters follow RFC
    /// 6238 defaults: SHA-1, six digits, and a 30-second step.
    #[must_use]
    pub fn otpauth_url(issuer: &str, account_email: &str, secret: &str) -> String {
        let issuer = percent_encode(issuer);
        let account = percent_encode(&normalize_email(account_email));
        let secret = percent_encode(secret);
        format!(
            "otpauth://totp/{issuer}:{account}?secret={secret}&issuer={issuer}&algorithm=SHA1&digits={TOTP_DIGITS}&period={TOTP_STEP_SECS}"
        )
    }

    /// Render a QR code for an `otpauth://` URL as a crisp, self-contained SVG.
    ///
    /// # Errors
    ///
    /// Returns [`AuthError::Internal`] when the URL is too long for a QR code.
    pub fn qr_code_svg(otpauth_url: &str) -> Result<String, AuthError> {
        use qrcode::{Color, EcLevel, QrCode};

        let code = QrCode::with_error_correction_level(otpauth_url.as_bytes(), EcLevel::L)
            .map_err(|error| AuthError::Internal(format!("QR code generation failed: {error}")))?;
        let modules = code.width();
        let side = modules + QR_QUIET_ZONE * 2;
        let mut svg = String::with_capacity(modules * modules * 4);
        svg.push_str(&format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="{QR_IMAGE_PIXELS}" height="{QR_IMAGE_PIXELS}" viewBox="0 0 {side} {side}" shape-rendering="crispEdges" role="img" aria-label="Authenticator enrollment QR code"><rect width="{side}" height="{side}" fill="#ffffff"/>"##
        ));
        for (index, color) in code.to_colors().iter().enumerate() {
            if *color != Color::Dark {
                continue;
            }
            let x = index % modules + QR_QUIET_ZONE;
            let y = index / modules + QR_QUIET_ZONE;
            svg.push_str(&format!(
                r##"<rect x="{x}" y="{y}" width="1" height="1" fill="#000000"/>"##
            ));
        }
        svg.push_str("</svg>");
        Ok(svg)
    }

    /// The six-digit code for a Base32 secret at a specific time step.
    ///
    /// Returns `None` when the secret is not valid Base32 of a usable length.
    #[must_use]
    pub fn code_at(secret: &str, counter: u64) -> Option<String> {
        let totp = build_totp(secret)?;
        Some(
            totp.generate(counter.saturating_mul(TOTP_STEP_SECS))
                .to_string(),
        )
    }

    /// The current time step, in 30-second units.
    #[must_use]
    pub fn current_counter() -> u64 {
        let seconds = jiff::Timestamp::now().as_second();
        u64::try_from(seconds).unwrap_or(0) / TOTP_STEP_SECS
    }

    /// Verify a TOTP code against a secret, accepting `window` steps either side
    /// of the current one, and reserve the accepted step so it cannot be reused.
    ///
    /// Codes are compared in constant time. A reservation that already exists
    /// means the code was replayed, which this method reports as `false`.
    ///
    /// # Errors
    ///
    /// Returns [`AuthError::Internal`] when the replay-protection cache fails.
    pub async fn verify_code(
        &self,
        user_id: UserId,
        secret: &str,
        code: &str,
        window: u32,
    ) -> Result<bool, AuthError> {
        let code = code.trim();
        if !is_totp_code(code) {
            return Ok(false);
        }
        let window = u64::from(window.min(MAX_WINDOW));
        let replay_ttl_secs = i64::try_from(((window * 2 + 2) * TOTP_STEP_SECS).max(120))
            .unwrap_or(120);
        let current = Self::current_counter();
        let start = current.saturating_sub(window);
        let end = current.saturating_add(window);
        for step in start..=end {
            let Some(expected) = Self::code_at(secret, step) else {
                continue;
            };
            if !bool::from(expected.as_bytes().ct_eq(code.as_bytes())) {
                continue;
            }
            let key = format!("{TOTP_REPLAY_KEY_PREFIX}:{user_id}:{step}");
            let reserved = laravel::cache::add(&key, true, replay_ttl_secs.seconds())
                .await
                .map_err(|error| AuthError::Internal(error.to_string()))?;
            return Ok(reserved);
        }
        Ok(false)
    }

    /// Start TOTP enrollment: store an encrypted, unconfirmed secret and replace
    /// the user's recovery codes with a fresh set.
    ///
    /// # Errors
    ///
    /// Returns [`AuthError::InvalidConfig`] when the TOTP configuration is
    /// invalid, [`AuthError::Crypto`] when encryption or random generation fails,
    /// and [`AuthError::Database`] when the enrolment cannot be stored.
    pub async fn enable(
        &self,
        user: &AuthUser,
        audit: Option<&AuditRegistry>,
    ) -> Result<TotpSetup, AuthError> {
        self.config.validate()?;
        let secret = self.generate_secret()?;
        let otpauth_url = Self::otpauth_url(&self.config.issuer, &user.email, &secret);
        let qr_code_svg = Self::qr_code_svg(&otpauth_url)?;
        let recovery_codes = self.generate_recovery_codes()?;

        let key = app_key_bytes()?;
        let mut hashes = Vec::with_capacity(recovery_codes.len());
        for code in &recovery_codes {
            hashes.push(hmac_sha256(&key, normalize_recovery_code(code).as_bytes())?.to_vec());
        }

        let encrypted = laravel::crypt::encrypt_string(&secret)
            .map_err(|error| AuthError::Crypto(error.to_string()))?;
        let uid = user.id.as_uuid();
        let recovery_code_count = recovery_codes.len();
        db::transaction(async |tx| {
            db::query!(
                tx,
                "UPDATE users SET two_factor_secret = {encrypted}, \
                 two_factor_confirmed_at = NULL, updated_at = now() WHERE id = {uid}"
            )
            .update()
            .await?;
            db::query!(tx, "DELETE FROM user_recovery_codes WHERE user_id = {uid}")
                .delete()
                .await?;
            for hash in &hashes {
                let id = Uuid::now_v7();
                db::query!(
                    tx,
                    "INSERT INTO user_recovery_codes (id, user_id, code_hash) \
                     VALUES ({id}, {uid}, {hash})"
                )
                .insert()
                .await?;
            }
            Ok(())
        })
        .await
        .map_err(|error| AuthError::Database(error.to_string()))?;

        emit_audit(
            audit,
            audit_actions::MFA_ENABLED,
            user.id,
            json!({ "recovery_code_count": recovery_code_count }),
        )
        .await;

        Ok(TotpSetup {
            secret,
            otpauth_url,
            qr_code_svg,
            recovery_codes,
        })
    }

    /// Confirm enrollment with the first code from the authenticator app.
    ///
    /// # Errors
    ///
    /// Returns [`AuthError::Conflict`] when enrollment was never started,
    /// [`AuthError::InvalidMfaCode`] when the code is wrong or replayed,
    /// [`AuthError::Crypto`] when the stored secret cannot be decrypted, and
    /// [`AuthError::Database`] when the confirmation cannot be stored.
    pub async fn confirm(
        &self,
        user: &AuthUser,
        code: &str,
        audit: Option<&AuditRegistry>,
    ) -> Result<(), AuthError> {
        let secret = self.decrypt_secret(user)?;
        if !self
            .verify_code(user.id, &secret, code, self.config.window)
            .await?
        {
            emit_audit(
                audit,
                audit_actions::MFA_FAILED,
                user.id,
                json!({ "stage": "confirm", "method": "totp" }),
            )
            .await;
            return Err(AuthError::InvalidMfaCode);
        }
        let uid = user.id.as_uuid();
        db::query!(
            "UPDATE users SET two_factor_confirmed_at = now(), updated_at = now() WHERE id = {uid}"
        )
        .update()
        .await
        .map_err(|error| AuthError::Database(error.to_string()))?;

        emit_audit(
            audit,
            audit_actions::MFA_CONFIRMED,
            user.id,
            json!({ "method": "totp" }),
        )
        .await;
        Ok(())
    }

    /// Check a second factor during a login challenge.
    ///
    /// A TOTP code is accepted only once; a recovery code is spent by an atomic
    /// update. A wrong or already-used code returns `Ok(false)` and emits
    /// [`audit_actions::MFA_FAILED`] rather than an error, so the caller decides
    /// how to respond.
    ///
    /// # Errors
    ///
    /// Returns [`AuthError::Conflict`] when enrollment was never started,
    /// [`AuthError::Crypto`] when the stored secret cannot be decrypted, and
    /// [`AuthError::Database`] when the recovery-code update fails.
    pub async fn verify_challenge(
        &self,
        user: &AuthUser,
        code: Option<&str>,
        recovery_code: Option<&str>,
        audit: Option<&AuditRegistry>,
    ) -> Result<bool, AuthError> {
        if let Some(code) = code.filter(|value| !value.trim().is_empty()) {
            let secret = self.decrypt_secret(user)?;
            if self
                .verify_code(user.id, &secret, code, self.config.window)
                .await?
            {
                emit_audit(
                    audit,
                    audit_actions::MFA_VERIFIED,
                    user.id,
                    json!({ "method": "totp" }),
                )
                .await;
                return Ok(true);
            }
            emit_audit(
                audit,
                audit_actions::MFA_FAILED,
                user.id,
                json!({ "method": "totp" }),
            )
            .await;
            return Ok(false);
        }

        if let Some(recovery_code) = recovery_code.filter(|value| !value.trim().is_empty()) {
            if self.consume_recovery_code(user.id, recovery_code).await? {
                emit_audit(
                    audit,
                    audit_actions::MFA_RECOVERY_CODE_USED,
                    user.id,
                    json!({ "method": "recovery_code" }),
                )
                .await;
                return Ok(true);
            }
            emit_audit(
                audit,
                audit_actions::MFA_FAILED,
                user.id,
                json!({ "method": "recovery_code" }),
            )
            .await;
            return Ok(false);
        }

        emit_audit(
            audit,
            audit_actions::MFA_FAILED,
            user.id,
            json!({ "method": "none" }),
        )
        .await;
        Ok(false)
    }

    /// Replace every recovery code with a fresh set, invalidating the old ones.
    ///
    /// # Errors
    ///
    /// Returns [`AuthError::Crypto`] when random generation or hashing fails and
    /// [`AuthError::Database`] when the replacement cannot be stored.
    pub async fn regenerate_recovery_codes(
        &self,
        user: &AuthUser,
        audit: Option<&AuditRegistry>,
    ) -> Result<Vec<String>, AuthError> {
        self.config.validate()?;
        let recovery_codes = self.generate_recovery_codes()?;
        let key = app_key_bytes()?;
        let mut hashes = Vec::with_capacity(recovery_codes.len());
        for code in &recovery_codes {
            hashes.push(hmac_sha256(&key, normalize_recovery_code(code).as_bytes())?.to_vec());
        }
        let uid = user.id.as_uuid();
        let count = recovery_codes.len();
        db::transaction(async |tx| {
            db::query!(tx, "DELETE FROM user_recovery_codes WHERE user_id = {uid}")
                .delete()
                .await?;
            for hash in &hashes {
                let id = Uuid::now_v7();
                db::query!(
                    tx,
                    "INSERT INTO user_recovery_codes (id, user_id, code_hash) \
                     VALUES ({id}, {uid}, {hash})"
                )
                .insert()
                .await?;
            }
            Ok(())
        })
        .await
        .map_err(|error| AuthError::Database(error.to_string()))?;

        emit_audit(
            audit,
            audit_actions::MFA_RECOVERY_CODES_REGENERATED,
            user.id,
            json!({ "recovery_code_count": count }),
        )
        .await;
        Ok(recovery_codes)
    }

    /// Turn TOTP off: clear the secret and confirmation, and drop every recovery
    /// code.
    ///
    /// # Errors
    ///
    /// Returns [`AuthError::Database`] when the update or delete fails.
    pub async fn disable(
        &self,
        user: &AuthUser,
        audit: Option<&AuditRegistry>,
    ) -> Result<(), AuthError> {
        let uid = user.id.as_uuid();
        db::transaction(async |tx| {
            db::query!(
                tx,
                "UPDATE users SET two_factor_secret = NULL, \
                 two_factor_confirmed_at = NULL, updated_at = now() WHERE id = {uid}"
            )
            .update()
            .await?;
            db::query!(tx, "DELETE FROM user_recovery_codes WHERE user_id = {uid}")
                .delete()
                .await?;
            Ok(())
        })
        .await
        .map_err(|error| AuthError::Database(error.to_string()))?;

        emit_audit(audit, audit_actions::MFA_DISABLED, user.id, json!({})).await;
        Ok(())
    }

    /// How many recovery codes the user has not spent yet.
    ///
    /// # Errors
    ///
    /// Returns [`AuthError::Database`] when the count query fails.
    pub async fn remaining_recovery_codes(&self, user_id: UserId) -> Result<u32, AuthError> {
        let uid = user_id.as_uuid();
        let count = db::query!(
            "SELECT count(*) FROM user_recovery_codes \
             WHERE user_id = {uid} AND used_at IS NULL"
        )
        .scalar::<i64>()
        .await
        .map_err(|error| AuthError::Database(error.to_string()))?
        .unwrap_or(0);
        Ok(u32::try_from(count).unwrap_or(0))
    }

    /// Generate a Base32 TOTP secret of at least 26 characters (130 bits).
    ///
    /// # Errors
    ///
    /// Returns [`AuthError::Crypto`] when the operating system CSPRNG fails.
    pub fn generate_secret(&self) -> Result<String, AuthError> {
        let length = self.config.secret_length.max(MIN_SECRET_LENGTH);
        let bytes_needed = (length * 5).div_ceil(8);
        let mut bytes = vec![0u8; bytes_needed];
        getrandom::fill(&mut bytes)
            .map_err(|error| AuthError::Crypto(format!("random generation failed: {error}")))?;
        let encoded = base32_encode(&bytes);
        let secret = encoded.get(..length).unwrap_or(&encoded).to_owned();
        Ok(secret)
    }

    /// Generate the configured number of one-time recovery codes.
    ///
    /// # Errors
    ///
    /// Returns [`AuthError::Crypto`] when the operating system CSPRNG fails.
    pub fn generate_recovery_codes(&self) -> Result<Vec<String>, AuthError> {
        let count = self.config.recovery_code_count.max(1);
        let mut codes = Vec::with_capacity(count);
        while codes.len() < count {
            codes.push(generate_recovery_code()?);
        }
        Ok(codes)
    }

    /// Decrypt the user's stored TOTP secret.
    ///
    /// # Errors
    ///
    /// Returns [`AuthError::Conflict`] when enrollment was never started and
    /// [`AuthError::Crypto`] when the stored value cannot be decrypted with the
    /// application key (or any rotation key).
    fn decrypt_secret(&self, user: &AuthUser) -> Result<String, AuthError> {
        let encrypted = user
            .two_factor_secret
            .as_deref()
            .ok_or(AuthError::Conflict)?;
        laravel::crypt::decrypt_string(encrypted).map_err(|error| {
            AuthError::Crypto(format!("stored TOTP secret is unreadable: {error}"))
        })
    }

    /// Spend one recovery code, returning whether this request won the race.
    ///
    /// Each rotation key is tried in turn; the single `UPDATE ... RETURNING`
    /// makes the spend atomic, so a code presented twice is accepted once.
    ///
    /// # Errors
    ///
    /// Returns [`AuthError::Crypto`] when no usable application key exists and
    /// [`AuthError::Database`] when the update fails.
    async fn consume_recovery_code(&self, user_id: UserId, code: &str) -> Result<bool, AuthError> {
        let normalized = normalize_recovery_code(code);
        if normalized.len() != RECOVERY_GROUPS * RECOVERY_GROUP_LENGTH {
            return Ok(false);
        }
        let uid = user_id.as_uuid();
        for key in all_app_key_bytes()? {
            let hash = hmac_sha256(&key, normalized.as_bytes())?;
            let consumed = db::query!(
                "UPDATE user_recovery_codes SET used_at = now() \
                 WHERE user_id = {uid} AND code_hash = {hash} AND used_at IS NULL \
                 RETURNING id"
            )
            .update_returning()
            .await
            .map_err(|error| AuthError::Database(error.to_string()))?;
            if consumed.is_some() {
                return Ok(true);
            }
        }
        Ok(false)
    }
}

/// `GET /two-factor-challenge` — show the challenge to a user who passed the
/// password step, and send everyone else back to the login page.
///
/// # Errors
///
/// Returns an error only when the login redirect cannot be built.
pub async fn show_mfa_challenge(session: Session) -> laravel::Result<Response> {
    let config = current_auth_config();
    if session
        .get::<String>(MFA_PENDING_USER_KEY)
        .is_none_or(|value| value.is_empty())
    {
        return Ok(Redirect::to(route_path(&config, "/login")).into_response());
    }
    Ok(render_page(MfaChallengePageProps {
        recovery_codes_enabled: config.totp_mfa,
        status: None,
    })
    .into_response())
}

/// `POST /two-factor-challenge` — finish a login by verifying a TOTP or recovery
/// code for the user held in the session.
///
/// # Errors
///
/// Returns `401` when no challenge is pending, `422` when the code is wrong, and
/// a database or crypto error when the user or secret cannot be read.
pub async fn verify_mfa_challenge(
    service: Inject<TotpService>,
    audit: Inject<AuditRegistry>,
    auth: Auth<AuthUser>,
    session: Session,
    request: Request,
) -> laravel::Result<Response> {
    let config = current_auth_config();
    let Some(pending) = session
        .get::<String>(MFA_PENDING_USER_KEY)
        .filter(|value| !value.is_empty())
    else {
        return Ok(Redirect::to(route_path(&config, "/login")).into_response());
    };
    let user_id = UserId::parse(&pending).map_err(|_| AuthError::Unauthenticated.into_laravel())?;
    let user = find_user_by_id(user_id)
        .await?
        .ok_or_else(|| AuthError::Unauthenticated.into_laravel())?;

    // Counted per pending user, so guesses against one account cannot be spread
    // across sessions, and one account cannot exhaust another's budget.
    match rate_limit::attempt(
        &format!("mfa:{user_id}"),
        Limit::per_minute(config.login_rate_limit_per_min),
    )
    .await
    {
        Ok(Ok(_)) => {}
        Ok(Err(_)) => return Err(AuthError::RateLimited.into_laravel()),
        Err(error) => return Err(AuthError::Internal(error.to_string()).into_laravel()),
    }

    let input = request.parse::<Map<String, Value>>()?;
    let code = text_field(&input, "code");
    let recovery_code = text_field(&input, "recovery_code");
    let verified = service
        .verify_challenge(
            &user,
            code.as_deref(),
            recovery_code.as_deref(),
            Some(&audit),
        )
        .await
        .map_err(AuthError::into_laravel)?;
    if !verified {
        return Err(AuthError::InvalidMfaCode.into_laravel());
    }

    let remember = session
        .get::<bool>(MFA_PENDING_REMEMBER_KEY)
        .unwrap_or(false);
    session.forget(MFA_PENDING_USER_KEY);
    session.forget(MFA_PENDING_REMEMBER_KEY);
    auth.login(&user).remember(remember).await?;
    session.regenerate()?;
    emit_audit(
        Some(&audit),
        audit_actions::LOGIN,
        user.id,
        json!({ "method": "mfa" }),
    )
    .await;

    if request.wants_json() {
        return Ok(Json(json!({
            "authenticated": true,
            "userId": user.id.to_string(),
        }))
        .into_response());
    }
    Ok(Redirect::to(config.home_redirect.clone())
        .status(StatusCode::SEE_OTHER)
        .into_response())
}

/// `POST /user/two-factor-authentication` — start TOTP enrollment and return the
/// secret, QR code, and recovery codes exactly once.
///
/// # Errors
///
/// Returns `403` when TOTP is disabled in configuration, and a crypto or
/// database error when enrollment cannot be stored.
pub async fn enable_totp(
    service: Inject<TotpService>,
    audit: Inject<AuditRegistry>,
    user: laravel::auth::Authenticated<AuthUser>,
) -> laravel::Result<Response> {
    let config = current_auth_config();
    if !config.totp_mfa {
        return Err(AuthError::DisabledFeature.into_laravel());
    }
    let setup = service
        .enable(&user.0, Some(&audit))
        .await
        .map_err(AuthError::into_laravel)?;
    Ok(Json(json!({
        "secret": setup.secret,
        "otpauthUrl": setup.otpauth_url,
        "qrCodeSvg": setup.qr_code_svg,
        "recoveryCodes": setup.recovery_codes,
    }))
    .into_response())
}

/// `POST /user/confirmed-two-factor-authentication` — confirm enrollment with a
/// code from the authenticator app.
///
/// # Errors
///
/// Returns `422` when the code is wrong or replayed, `409` when enrollment was
/// never started, and a crypto or database error otherwise.
pub async fn confirm_totp(
    service: Inject<TotpService>,
    audit: Inject<AuditRegistry>,
    user: laravel::auth::Authenticated<AuthUser>,
    request: Request,
) -> laravel::Result<Response> {
    let input = request.parse::<Map<String, Value>>()?;
    let code =
        text_field(&input, "code").ok_or_else(|| AuthError::InvalidMfaCode.into_laravel())?;
    service
        .confirm(&user.0, &code, Some(&audit))
        .await
        .map_err(AuthError::into_laravel)?;
    Ok(Json(json!({ "confirmed": true })).into_response())
}

/// `DELETE /user/two-factor-authentication` — turn TOTP off and delete every
/// recovery code.
///
/// # Errors
///
/// Returns a database error when the update or delete fails.
pub async fn disable_totp(
    service: Inject<TotpService>,
    audit: Inject<AuditRegistry>,
    user: laravel::auth::Authenticated<AuthUser>,
) -> laravel::Result<Response> {
    service
        .disable(&user.0, Some(&audit))
        .await
        .map_err(AuthError::into_laravel)?;
    Ok(Json(json!({ "enabled": false })).into_response())
}

/// `POST /user/two-factor-recovery-codes` — replace every recovery code.
///
/// # Errors
///
/// Returns `403` when TOTP is disabled in configuration, and a crypto or
/// database error when the new codes cannot be stored.
pub async fn regenerate_codes(
    service: Inject<TotpService>,
    audit: Inject<AuditRegistry>,
    user: laravel::auth::Authenticated<AuthUser>,
) -> laravel::Result<Response> {
    let config = current_auth_config();
    if !config.totp_mfa {
        return Err(AuthError::DisabledFeature.into_laravel());
    }
    let codes = service
        .regenerate_recovery_codes(&user.0, Some(&audit))
        .await
        .map_err(AuthError::into_laravel)?;
    Ok(Json(json!({ "recoveryCodes": codes })).into_response())
}

/// A trimmed, non-empty text field from a submitted form or JSON body.
fn text_field(input: &Map<String, Value>, field: &str) -> Option<String> {
    let value = input.get(field).and_then(Value::as_str)?.trim();
    if value.is_empty() {
        None
    } else {
        Some(value.to_owned())
    }
}

/// The auth configuration snapshot handlers read routes from.
fn current_auth_config() -> AuthConfig {
    laravel::config()
        .get::<AuthConfig>()
        .cloned()
        .unwrap_or_default()
}

/// Join the configured route prefix with an auth route path.
fn route_path(config: &AuthConfig, path: &str) -> String {
    format!("{}{}", config.route_prefix.trim_end_matches('/'), path)
}

/// Build a TOTP value for a Base32 secret.
fn build_totp(secret: &str) -> Option<totp_rs::Totp> {
    let secret = totp_rs::Secret::try_from_base32(secret).ok()?;
    totp_rs::Builder::new()
        .with_algorithm(totp_rs::Algorithm::SHA1)
        .with_digits(TOTP_DIGITS)
        .with_secret(secret)
        .with_step_duration(TOTP_STEP_SECS)
        .with_skew(1)
        .build()
        .ok()
}

/// Whether a submitted value has the shape of a six-digit TOTP code.
fn is_totp_code(code: &str) -> bool {
    code.len() == usize::from(TOTP_DIGITS) && code.bytes().all(|byte| byte.is_ascii_digit())
}

/// Uppercase a recovery code and strip every separator, so `xxxxx-xxxxx` and
/// `XXXXX XXXXX` hash the same.
#[must_use]
pub fn normalize_recovery_code(code: &str) -> String {
    code.chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|character| character.to_ascii_uppercase())
        .collect()
}

/// Percent-encode one URL component, keeping RFC 3986 unreserved characters.
fn percent_encode(value: &str) -> String {
    let mut encoded = String::with_capacity(value.len());
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            encoded.push(char::from(byte));
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    encoded
}

/// Encode bytes as unpadded RFC 4648 Base32.
fn base32_encode(bytes: &[u8]) -> String {
    let mut encoded = String::with_capacity(bytes.len().div_ceil(5) * 8);
    let mut buffer = 0u32;
    let mut bits = 0u32;
    for byte in bytes {
        buffer = (buffer << 8) | u32::from(*byte);
        bits += 8;
        while bits >= 5 {
            bits -= 5;
            let index = (buffer >> bits) & 0x1F;
            encoded.push(char::from(
                BASE32_ALPHABET[usize::try_from(index).unwrap_or(0)],
            ));
        }
    }
    if bits > 0 {
        let index = (buffer << (5 - bits)) & 0x1F;
        encoded.push(char::from(
            BASE32_ALPHABET[usize::try_from(index).unwrap_or(0)],
        ));
    }
    encoded
}

/// Generate one `XXXXX-XXXXX-XXXXX-XXXXX` recovery code without modulo bias.
fn generate_recovery_code() -> Result<String, AuthError> {
    let length = RECOVERY_GROUPS * RECOVERY_GROUP_LENGTH;
    let mut buffer = [0u8; 32];
    let mut characters = String::with_capacity(length + RECOVERY_GROUPS - 1);
    let mut drawn = 0;
    while drawn < length {
        let needed = (length - drawn).min(buffer.len());
        getrandom::fill(&mut buffer[..needed])
            .map_err(|error| AuthError::Crypto(format!("random generation failed: {error}")))?;
        for byte in &buffer[..needed] {
            if drawn == length {
                break;
            }
            if drawn > 0 && drawn % RECOVERY_GROUP_LENGTH == 0 {
                characters.push('-');
            }
            let index = usize::from(*byte) % RECOVERY_ALPHABET.len();
            characters.push(char::from(RECOVERY_ALPHABET[index]));
            drawn += 1;
        }
    }
    Ok(characters)
}

/// Dispatch an audit event for `user_id`, logging instead of failing the flow.
async fn emit_audit(
    audit: Option<&AuditRegistry>,
    action: &str,
    user_id: UserId,
    metadata: serde_json::Value,
) {
    let target = user_id.to_string();
    let dispatched = match audit {
        Some(registry) => {
            dispatch_audit(
                registry,
                action,
                Some(user_id),
                None,
                Some("user"),
                Some(&target),
                metadata,
            )
            .await
        }
        None => {
            dispatch_audit_from_app(
                action,
                Some(user_id),
                None,
                Some("user"),
                Some(&target),
                metadata,
            )
            .await
        }
    };
    if let Err(error) = dispatched {
        tracing::warn!(
            action,
            error = %error,
            "failed to dispatch an auth audit event"
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// RFC 6238's SHA-1 test secret: the ASCII bytes of `12345678901234567890`.
    const RFC_SECRET: &str = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ";

    #[test]
    fn rfc6238_sha1_vectors_match() {
        // Counter 1 covers T=59 (59 / 30 = 1) and counter 37_037_036 covers
        // T=1_111_111_109.
        assert_eq!(
            TotpService::code_at(RFC_SECRET, 1).as_deref(),
            Some("287082")
        );
        assert_eq!(
            TotpService::code_at(RFC_SECRET, 1_111_111_109 / TOTP_STEP_SECS).as_deref(),
            Some("081804")
        );
        assert_eq!(TotpService::code_at("not base32!", 1), None);
    }

    #[test]
    fn secrets_are_base32_and_at_least_26_characters() {
        let service = TotpService::new(TotpConfig {
            secret_length: 8,
            ..TotpConfig::default()
        });
        let first = service.generate_secret().unwrap();
        let second = service.generate_secret().unwrap();

        assert!(first.len() >= MIN_SECRET_LENGTH, "{}", first.len());
        assert_eq!(first.len(), 26);
        assert!(
            first.bytes().all(|byte| BASE32_ALPHABET.contains(&byte)),
            "{first}"
        );
        assert_ne!(first, second, "two secrets must never repeat");
    }

    #[test]
    fn recovery_codes_are_grouped_unique_and_normalizable() {
        let service = TotpService::new(TotpConfig::default());
        let codes = service.generate_recovery_codes().unwrap();

        assert_eq!(codes.len(), 8);
        for code in &codes {
            assert_eq!(code.len(), 23, "{code}");
            assert_eq!(code.matches('-').count(), 3, "{code}");
            assert!(
                code.bytes()
                    .filter(|byte| *byte != b'-')
                    .all(|byte| RECOVERY_ALPHABET.contains(&byte)),
                "{code}"
            );
        }
        let mut unique = codes.clone();
        unique.sort_unstable();
        unique.dedup();
        assert_eq!(unique.len(), codes.len(), "recovery codes must be unique");

        assert_eq!(
            normalize_recovery_code(&codes[0].to_lowercase().replace('-', " ")),
            codes[0].replace('-', "")
        );
    }

    #[test]
    fn otpauth_url_encodes_issuer_and_label() {
        let url = TotpService::otpauth_url("ACME & Co", "User+tag@example.com", "JBSWY3DPEHPK3PXP");

        assert!(
            url.starts_with("otpauth://totp/ACME%20%26%20Co:user%2Btag%40example.com?"),
            "{url}"
        );
        assert!(url.contains("secret=JBSWY3DPEHPK3PXP"), "{url}");
        assert!(url.contains("issuer=ACME%20%26%20Co"), "{url}");
        assert!(url.contains("algorithm=SHA1"), "{url}");
        assert!(url.contains("digits=6"), "{url}");
        assert!(url.contains("period=30"), "{url}");
    }

    #[test]
    fn qr_code_svg_is_a_scalable_document() {
        let url = TotpService::otpauth_url(
            TotpConfig::default().issuer.as_str(),
            "user@example.com",
            &TotpService::new(TotpConfig::default())
                .generate_secret()
                .unwrap(),
        );
        let svg = TotpService::qr_code_svg(&url).unwrap();

        assert!(svg.starts_with("<svg "), "{}", &svg[..32]);
        assert!(svg.ends_with("</svg>"));
        assert!(svg.contains(r#"width="192""#), "{svg}");
        assert!(svg.contains("crispEdges"));
        assert!(svg.contains("<rect"), "the code needs dark modules");
    }

    #[test]
    fn setup_debug_redacts_secrets_and_recovery_codes() {
        let secret = "JBSWY3DPEHPK3PXP".to_owned();
        let setup = TotpSetup {
            secret: secret.clone(),
            otpauth_url: format!("otpauth://totp/ACME:user@example.com?secret={secret}"),
            qr_code_svg: "<svg></svg>".to_owned(),
            recovery_codes: vec!["AAAAA-BBBBB-CCCCC-DDDDD".to_owned()],
        };
        let debugged = format!("{setup:?}");

        assert!(debugged.contains("[redacted]"), "{debugged}");
        assert!(!debugged.contains("secret="), "{debugged}");
        assert!(!debugged.contains(&secret), "{debugged}");
        assert!(!debugged.contains("AAAAA-BBBBB-CCCCC-DDDDD"), "{debugged}");
    }

    #[test]
    fn totp_codes_are_six_digits() {
        let service = TotpService::new(TotpConfig::default());
        let secret = service.generate_secret().unwrap();
        let counter = TotpService::current_counter();
        let code = TotpService::code_at(&secret, counter).unwrap();

        assert_eq!(code.len(), 6);
        assert!(code.bytes().all(|byte| byte.is_ascii_digit()));
        assert!(is_totp_code(&code));
        assert!(!is_totp_code("12345a"));
        assert!(!is_totp_code("1234567"));
    }

    #[test]
    fn base32_encoding_matches_rfc4648() {
        assert_eq!(base32_encode(b"foobar"), "MZXW6YTBOI");
        assert_eq!(base32_encode(b"12345678901234567890"), RFC_SECRET);
    }
}
