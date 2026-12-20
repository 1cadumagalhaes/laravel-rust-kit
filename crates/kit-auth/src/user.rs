//! Authenticated user model, `laravel::auth` provider, and user repository helpers.
//!
//! Every identifier is a UUIDv7 [`UserId`]; no `i64` user ids are used. Users
//! that have been anonymized (`anonymized_at IS NOT NULL`) are never returned
//! by [`AuthUser::auth_id`] lookups or login queries, so they cannot
//! authenticate.

use std::fmt;

use base64::Engine as _;
use hmac::{Hmac, KeyInit, Mac};
use jiff::Timestamp;
use kit_core::{ActorContext, IsoDateTime, LocaleContext, UserId};
use laravel::auth::{Authenticatable, MustVerifyEmail, RememberToken, UserProvider};
use laravel::db::{self, FromRow, Row};
use laravel::hash::PasswordHash;
use sha2::Sha256;
use uuid::Uuid;

use crate::error::AuthError;

/// Normalize an e-mail address for storage and lookup: trim surrounding
/// whitespace and lowercase ASCII characters.
#[must_use]
pub fn normalize_email(email: &str) -> String {
    email.trim().to_ascii_lowercase()
}

/// A user row from the shared `users` table with auth-specific columns.
#[derive(Clone, PartialEq, Eq)]
pub struct AuthUser {
    /// UUIDv7 user identifier.
    pub id: UserId,
    /// Display name.
    pub name: String,
    /// Normalized e-mail address.
    pub email: String,
    /// Password hash, when the account supports password login.
    pub password_hash: Option<PasswordHash>,
    /// Remember-me token, when one is active.
    pub remember_token: Option<RememberToken>,
    /// When the e-mail address was verified.
    pub email_verified_at: Option<IsoDateTime>,
    /// Raw Base32 TOTP secret, when enrollment started.
    pub two_factor_secret: Option<String>,
    /// When TOTP enrollment was confirmed.
    pub two_factor_confirmed_at: Option<IsoDateTime>,
    /// BCP 47 locale identifier.
    pub locale: String,
    /// IANA timezone identifier.
    pub timezone: String,
    /// Whether the user may bypass account-level tenancy.
    pub is_platform_admin: bool,
    /// When the account was anonymized, if ever.
    pub anonymized_at: Option<IsoDateTime>,
}

impl fmt::Debug for AuthUser {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AuthUser")
            .field("id", &self.id)
            .field("name", &self.name)
            .field("email", &self.email)
            .field(
                "password_hash",
                &self.password_hash.as_ref().map(|_| "[redacted]"),
            )
            .field(
                "remember_token",
                &self.remember_token.as_ref().map(|_| "[redacted]"),
            )
            .field("email_verified_at", &self.email_verified_at)
            .field(
                "two_factor_secret",
                &self.two_factor_secret.as_ref().map(|_| "[redacted]"),
            )
            .field("two_factor_confirmed_at", &self.two_factor_confirmed_at)
            .field("locale", &self.locale)
            .field("timezone", &self.timezone)
            .field("is_platform_admin", &self.is_platform_admin)
            .field("anonymized_at", &self.anonymized_at)
            .finish()
    }
}

impl AuthUser {
    /// Whether TOTP is enrolled and confirmed.
    #[must_use]
    pub fn has_confirmed_totp(&self) -> bool {
        self.two_factor_secret.is_some() && self.two_factor_confirmed_at.is_some()
    }

    /// Build the kit-core actor context for this user.
    ///
    /// The locale falls back to `"en"` because `AuthUser` does not store a
    /// separate fallback locale column.
    #[must_use]
    pub fn to_actor_context(&self) -> ActorContext {
        let locale = LocaleContext::new(self.locale.clone(), "en", self.timezone.clone());
        let actor = ActorContext::authenticated(self.id, self.name.clone(), self.email.clone())
            .with_email_verified_at(self.email_verified_at)
            .with_locale(locale);
        if self.is_platform_admin {
            actor.with_platform_admin()
        } else {
            actor
        }
    }
}

impl Authenticatable for AuthUser {
    type Id = UserId;

    fn auth_id(&self) -> Self::Id {
        self.id
    }

    fn auth_password(&self) -> Option<&PasswordHash> {
        self.password_hash.as_ref()
    }

    fn remember_token(&self) -> Option<&str> {
        self.remember_token.as_ref().map(RememberToken::as_str)
    }
}

impl MustVerifyEmail for AuthUser {
    fn email_for_verification(&self) -> &str {
        &self.email
    }

    fn has_verified_email(&self) -> bool {
        self.email_verified_at.is_some()
    }
}

impl laravel::auth::__private::DerivedMustVerifyEmail for AuthUser {}

// Register `AuthUser` with the session guard's verification registry, matching
// what `#[derive(MustVerifyEmail)]` emits. The derive is avoided because our
// `email_verified_at` is a `kit_core::IsoDateTime` newtype rather than a bare
// `Option<jiff::Timestamp>`.
laravel::__inventory::submit! {
    laravel::auth::__VerifiedUser {
        user: || std::any::TypeId::of::<AuthUser>(),
        verified: |user| {
            <dyn std::any::Any>::downcast_ref::<AuthUser>(user)
                .is_some_and(<AuthUser as MustVerifyEmail>::has_verified_email)
        },
        verify: |user| {
            if let Some(user) = <dyn std::any::Any>::downcast_mut::<AuthUser>(user) {
                user.email_verified_at = Some(IsoDateTime::now());
            }
        },
    }
}

impl FromRow for AuthUser {
    fn from_row(row: &Row) -> laravel::Result<Self> {
        let id: Uuid = row.try_get("id")?;
        let email_verified_at: Option<Timestamp> = row.try_get("email_verified_at")?;
        let two_factor_confirmed_at: Option<Timestamp> = row.try_get("two_factor_confirmed_at")?;
        let anonymized_at: Option<Timestamp> = row.try_get("anonymized_at")?;
        Ok(Self {
            id: UserId::from_uuid(id),
            name: row.try_get("name")?,
            email: row.try_get("email")?,
            password_hash: row.try_get("password_hash")?,
            remember_token: row.try_get("remember_token")?,
            email_verified_at: email_verified_at.map(IsoDateTime::from_timestamp),
            two_factor_secret: row.try_get("two_factor_secret")?,
            two_factor_confirmed_at: two_factor_confirmed_at.map(IsoDateTime::from_timestamp),
            locale: row.try_get("locale")?,
            timezone: row.try_get("timezone")?,
            is_platform_admin: row.try_get("is_platform_admin")?,
            anonymized_at: anonymized_at.map(IsoDateTime::from_timestamp),
        })
    }
}

/// `laravel::auth::UserProvider` backed by the PostgreSQL `users` table.
#[derive(Debug, Clone, Default)]
pub struct AuthUserProvider;

impl AuthUserProvider {
    /// Create a provider instance.
    #[must_use]
    pub const fn new() -> Self {
        Self
    }
}

impl UserProvider for AuthUserProvider {
    type User = AuthUser;

    async fn find(&self, id: &UserId) -> laravel::Result<Option<AuthUser>> {
        let id = id.as_uuid();
        db::query!(
            "SELECT id, name, email, password_hash, remember_token, email_verified_at, \
             two_factor_secret, two_factor_confirmed_at, locale, timezone, \
             is_platform_admin, anonymized_at \
             FROM users WHERE id = {id} AND anonymized_at IS NULL"
        )
        .select_one_as::<AuthUser>()
        .await
    }

    async fn find_for_login(&self, login: &str) -> laravel::Result<Option<AuthUser>> {
        self.find_by_email(login).await
    }

    async fn find_by_email(&self, email: &str) -> laravel::Result<Option<AuthUser>> {
        let email = normalize_email(email);
        db::query!(
            "SELECT id, name, email, password_hash, remember_token, email_verified_at, \
             two_factor_secret, two_factor_confirmed_at, locale, timezone, \
             is_platform_admin, anonymized_at \
             FROM users WHERE email = {email} AND anonymized_at IS NULL"
        )
        .select_one_as::<AuthUser>()
        .await
    }

    async fn update_password(
        &self,
        user: &AuthUser,
        password: &PasswordHash,
    ) -> laravel::Result<()> {
        let id = user.id.as_uuid();
        let password = password.as_str();
        db::query!(
            "UPDATE users SET password_hash = {password}, updated_at = now() WHERE id = {id}"
        )
        .update()
        .await?;
        Ok(())
    }

    async fn update_remember_token(
        &self,
        user: &AuthUser,
        token: &str,
    ) -> laravel::Result<()> {
        let id = user.id.as_uuid();
        db::query!(
            "UPDATE users SET remember_token = {token}, updated_at = now() WHERE id = {id}"
        )
        .update()
        .await?;
        Ok(())
    }

    async fn mark_email_as_verified(&self, user: &AuthUser) -> laravel::Result<()> {
        mark_user_email_verified(user.id).await
    }
}

/// Find a non-anonymized user by id.
///
/// # Errors
///
/// Returns a Laravel error when the query fails.
pub async fn find_user_by_id(id: UserId) -> laravel::Result<Option<AuthUser>> {
    AuthUserProvider::new().find(&id).await
}

/// Find a non-anonymized user by e-mail address (normalized before lookup).
///
/// # Errors
///
/// Returns a Laravel error when the query fails.
pub async fn find_user_by_email(email: &str) -> laravel::Result<Option<AuthUser>> {
    AuthUserProvider::new().find_by_email(email).await
}

/// Insert a new user with a fresh UUIDv7 identifier.
///
/// The e-mail address is normalized with [`normalize_email`]. A unique
/// violation on `users.email` is mapped to [`AuthError::EmailAlreadyTaken`]
/// (`409 Conflict`).
///
/// # Errors
///
/// Returns `409 Conflict` when the e-mail address is already registered, or a
/// Laravel database error when the insert fails.
pub async fn create_user(
    name: &str,
    email: &str,
    password_hash: Option<&PasswordHash>,
    email_verified_at: Option<Timestamp>,
    locale: &str,
    timezone: &str,
) -> laravel::Result<AuthUser> {
    let id = UserId::new().as_uuid();
    let email = normalize_email(email);
    let password_hash = password_hash.map(PasswordHash::as_str);
    let result = db::query!(
        "INSERT INTO users (id, name, email, password_hash, email_verified_at, locale, timezone) \
         VALUES ({id}, {name}, {email}, {password_hash}, {email_verified_at}, {locale}, {timezone}) \
         RETURNING id, name, email, password_hash, remember_token, email_verified_at, \
         two_factor_secret, two_factor_confirmed_at, locale, timezone, \
         is_platform_admin, anonymized_at"
    )
    .insert_returning_as::<AuthUser>()
    .await;
    match result {
        Ok(Some(user)) => Ok(user),
        Ok(None) => Err(AuthError::Internal("insert returned no user row".to_owned()).into_laravel()),
        Err(error) if db::is_unique_violation(&error) => {
            Err(AuthError::EmailAlreadyTaken.into_laravel())
        }
        Err(error) => Err(error),
    }
}

/// Mark a user's e-mail address as verified.
///
/// # Errors
///
/// Returns a Laravel error when the update fails.
pub async fn mark_user_email_verified(id: UserId) -> laravel::Result<()> {
    let id = id.as_uuid();
    db::query!(
        "UPDATE users SET email_verified_at = now(), updated_at = now() WHERE id = {id}"
    )
    .update()
    .await?;
    Ok(())
}

/// Replace a user's password hash.
///
/// # Errors
///
/// Returns a Laravel error when the update fails.
pub async fn update_user_password(id: UserId, password_hash: &PasswordHash) -> laravel::Result<()> {
    let id = id.as_uuid();
    let password_hash = password_hash.as_str();
    db::query!(
        "UPDATE users SET password_hash = {password_hash}, updated_at = now() WHERE id = {id}"
    )
    .update()
    .await?;
    Ok(())
}

/// Replace a user's remember token.
///
/// # Errors
///
/// Returns a Laravel error when the update fails.
pub async fn update_user_remember_token(id: UserId, token: &str) -> laravel::Result<()> {
    let id = id.as_uuid();
    db::query!(
        "UPDATE users SET remember_token = {token}, updated_at = now() WHERE id = {id}"
    )
    .update()
    .await?;
    Ok(())
}

/// Parse an application key into raw bytes.
///
/// A `base64:` prefix decodes standard Base64 (matching Laravel's `APP_KEY`
/// format); otherwise the string bytes are used directly. This explicit-key
/// helper lets unit tests hash tokens without a booted application config.
///
/// # Errors
///
/// Returns [`AuthError::InvalidConfig`] when the key is empty or invalid
/// Base64.
pub fn parse_app_key(key: &str) -> Result<Vec<u8>, AuthError> {
    if key.trim().is_empty() {
        return Err(AuthError::InvalidConfig(
            "application key must not be empty".to_owned(),
        ));
    }
    let bytes = match key.strip_prefix("base64:") {
        Some(encoded) => base64::engine::general_purpose::STANDARD
            .decode(encoded)
            .map_err(|_| {
                AuthError::InvalidConfig("application key is not valid base64".to_owned())
            })?,
        None => key.as_bytes().to_vec(),
    };
    if bytes.is_empty() {
        return Err(AuthError::InvalidConfig(
            "application key must not be empty".to_owned(),
        ));
    }
    Ok(bytes)
}

/// The current application key bytes from `laravel::config().app.key`.
///
/// # Errors
///
/// Returns [`AuthError::InvalidConfig`] when `APP_KEY` is missing or invalid.
pub fn app_key_bytes() -> Result<Vec<u8>, AuthError> {
    let config = laravel::config();
    let key = config.app.key.as_deref().ok_or_else(|| {
        AuthError::InvalidConfig("APP_KEY is not configured".to_owned())
    })?;
    parse_app_key(key)
}

/// The current application key followed by every rotation key from
/// `laravel::config().app.previous_keys`, for rotation-safe token verification.
///
/// # Errors
///
/// Returns [`AuthError::InvalidConfig`] when `APP_KEY` is missing/invalid or
/// any previous key cannot be parsed.
pub fn all_app_key_bytes() -> Result<Vec<Vec<u8>>, AuthError> {
    let config = laravel::config();
    let key = config.app.key.as_deref().ok_or_else(|| {
        AuthError::InvalidConfig("APP_KEY is not configured".to_owned())
    })?;
    let mut keys = vec![parse_app_key(key)?];
    for previous in &config.app.previous_keys {
        if previous.trim().is_empty() {
            continue;
        }
        keys.push(parse_app_key(previous)?);
    }
    Ok(keys)
}

/// Build a temporary signed URL bound to the static `laravel::config().app.url`
/// origin rather than incoming request headers (`Host` / `X-Forwarded-Host`).
///
/// Matches `laravel-rust-http`'s `signed::verify` payload normalization and raw
/// `APP_KEY` string signing (including any `base64:` prefix), so URLs pass
/// `ValidateSignature` while resisting Host-header poisoning.
///
/// # Errors
///
/// Returns [`AuthError::InvalidConfig`] when `APP_KEY` or `APP_URL` is missing
/// or empty, or [`AuthError::Crypto`] when HMAC signing fails.
pub fn sign_app_url(path: &str, expires_at: Timestamp) -> Result<String, AuthError> {
    let config = laravel::config();
    let app = &config.app;
    let raw_key = app
        .key
        .as_deref()
        .filter(|key| !key.is_empty())
        .ok_or_else(|| AuthError::InvalidConfig("APP_KEY is not configured".to_owned()))?;

    let raw_origin = app.url.trim().trim_end_matches('/');
    if raw_origin.is_empty() {
        return Err(AuthError::InvalidConfig("APP_URL is not configured".to_owned()));
    }
    let lower_origin = raw_origin.to_ascii_lowercase();
    let origin = lower_origin
        .strip_suffix(":80")
        .filter(|origin| origin.starts_with("http://"))
        .or_else(|| {
            lower_origin
                .strip_suffix(":443")
                .filter(|origin| origin.starts_with("https://"))
        })
        .unwrap_or(&lower_origin);

    let normalized_path = if path.starts_with('/') {
        path.to_owned()
    } else {
        format!("/{path}")
    };
    let (path_only, existing_query) = normalized_path
        .split_once('?')
        .map_or((normalized_path.as_str(), None), |(p, q)| (p, Some(q)));
    let expires_param = format!("expires={}", expires_at.as_second());
    let query = match existing_query.filter(|q| !q.is_empty()) {
        Some(existing) => format!("{existing}&{expires_param}"),
        None => expires_param,
    };

    let base = format!("{origin}{path_only}");
    let payload = format!("{}?{query}", base.trim_end_matches('/'));
    let signature = hex::encode(hmac_sha256(raw_key.as_bytes(), payload.as_bytes())?);
    Ok(format!("{origin}{path_only}?{query}&signature={signature}"))
}

/// Compute an HMAC-SHA256 digest over `value` with an explicit key slice.
///
/// Wave B token stores use this to hash magic-link, reset, and recovery tokens
/// without requiring a booted application configuration in unit tests.
///
/// # Errors
///
/// Returns [`AuthError::Crypto`] when the key is rejected by the HMAC engine.
pub fn hmac_sha256(key: &[u8], value: &[u8]) -> Result<[u8; 32], AuthError> {
    let mut mac = Hmac::<Sha256>::new_from_slice(key)
        .map_err(|_| AuthError::Crypto("HMAC key is invalid".to_owned()))?;
    mac.update(value);
    let bytes = mac.finalize().into_bytes();
    let mut digest = [0u8; 32];
    digest.copy_from_slice(&bytes);
    Ok(digest)
}
