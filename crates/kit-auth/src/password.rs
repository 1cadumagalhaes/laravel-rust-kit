//! Email + password authentication: registration, login, logout, password
//! changes, e-mail verification, and password reset.
//!
//! The flows here are written to leak as little as possible. A login always
//! spends the same time whether or not the account exists, a failed login never
//! records the submitted password, a password reset request always answers with
//! the same sentence, and an unspendable reset token is indistinguishable from an
//! unknown address, an expired token, or one already used.


use base64::Engine as _;
use hmac::{Hmac, KeyInit, Mac};
use kit_core::mail::{EmailVerificationMail, PasswordResetMail};
use kit_core::{AuditRegistry, IsoDateTime, UserId, render_page};
use laravel::auth::{Auth, Authenticatable, Authenticated};
use laravel::container::Inject;
use laravel::db;
use laravel::hash::{self, PasswordHash};
use laravel::http::{IntoResponse, Json, Request, Response, StatusCode};
use laravel::inertia::{Page, ValidationErrors};
use laravel::rate_limit::{self, Limit};
use laravel::routing::Params;
use laravel::session::Session;
use serde_json::{Map, Value, json};
use sha2::{Digest as _, Sha256};
use subtle::ConstantTimeEq;
use uuid::Uuid;

use crate::audit::{dispatch_audit, dispatch_audit_from_app};
use crate::config::AuthConfig;
use crate::dto::{LoginPageProps, RegisterPageProps, SocialProviderDto};
use crate::error::AuthError;
use crate::mail::AuthMailService;
use crate::permissions::audit_actions;
use crate::provider::{validation_error_response, wants_pure_json};
use crate::sessions::SessionService;
use crate::totp::{MFA_PENDING_REMEMBER_KEY, MFA_PENDING_USER_KEY};
use crate::user::{
    AuthUser, create_user, find_user_by_email, mark_user_email_verified, normalize_email,
};

/// Lifetime of a password reset link, in seconds.
pub const PASSWORD_RESET_TTL_SECS: u64 = 3600;
/// Lifetime of an e-mail verification link, in seconds.
pub const EMAIL_VERIFY_TTL_SECS: u64 = 3600;
/// Sentence returned for every password reset request, whether or not the
/// address is registered.
pub const GENERIC_RESET_MESSAGE: &str =
    "If an account exists for that email address, we have sent a password reset link.";
/// Sentence returned for every reset token that cannot be spent.
pub const GENERIC_INVALID_RESET_MESSAGE: &str =
    "This password reset token is invalid or has expired.";
/// Minimum password length, in characters.
const MIN_PASSWORD_LENGTH: usize = 8;
/// Maximum length of a stored name or e-mail address, in bytes.
const MAX_TEXT_LENGTH: usize = 255;
/// Random bytes behind a password reset token (256 bits).
const RESET_TOKEN_BYTES: usize = 32;
/// Random bytes behind a rotated remember-me token (256 bits).
const REMEMBER_TOKEN_BYTES: usize = 32;

/// Email + password authentication flows.
#[derive(Debug, Clone)]
pub struct PasswordAuthService {
    config: AuthConfig,
}

impl PasswordAuthService {
    /// Build the service for an auth configuration.
    #[must_use]
    pub const fn new(config: AuthConfig) -> Self {
        Self { config }
    }

    /// The auth configuration these flows run with.
    #[must_use]
    pub const fn config(&self) -> &AuthConfig {
        &self.config
    }

    /// The social providers offered on the login and registration pages.
    #[must_use]
    pub fn social_providers(&self) -> Vec<SocialProviderDto> {
        if !self.config.social_login {
            return Vec::new();
        }
        self.config
            .social
            .enabled_providers
            .iter()
            .map(|id| SocialProviderDto {
                id: id.clone(),
                label: provider_label(id),
            })
            .collect()
    }
}

/// SHA-256 of the normalized e-mail address, as lowercase hex.
///
/// The digest stands in for the address in verification links and audit
/// metadata, so neither carries the plain address.
#[must_use]
pub fn email_verification_hash(email: &str) -> String {
    let normalized = normalize_email(email);
    let digest = Sha256::digest(normalized.as_bytes());
    hex::encode(digest)
}

/// Keyed HMAC-SHA256 of a raw password reset token.
///
/// Storing this digest instead of the token means a database leak cannot be
/// replayed against the reset endpoint.
#[must_use]
pub fn password_reset_token_hash(key: &[u8], raw_token: &str) -> [u8; 32] {
    // HMAC accepts a key of any length, so this fallback is unreachable.
    hmac_sha256(key, raw_token.as_bytes()).unwrap_or_default()
}

/// `GET /login` — render the login page.
///
/// # Errors
///
/// Returns an error only when the page cannot be rendered.
pub async fn show_login(service: Inject<PasswordAuthService>) -> laravel::Result<Page> {
    let config = service.config();
    Ok(render_page(LoginPageProps {
        can_register: config.email_password,
        can_reset_password: config.password_reset,
        can_magic_link: config.magic_links,
        can_passkey: config.passkeys,
        social_providers: service.social_providers(),
        status: None,
    }))
}

/// `GET /register` — render the registration page.
///
/// # Errors
///
/// Returns `403` when registration is disabled, and an error when the page cannot
/// be rendered.
pub async fn show_register(service: Inject<PasswordAuthService>) -> laravel::Result<Response> {
    let config = service.config();
    if !config.email_password {
        return Err(AuthError::DisabledFeature.into_laravel());
    }
    Ok(render_page(RegisterPageProps {
        email_verification_required: config.email_verification,
        social_providers: service.social_providers(),
        status: None,
    })
    .into_response())
}

/// `POST /register` — create an account, sign the new user in, and optionally send
/// a verification e-mail.
///
/// Inertia browser submits get every field error flashed and a `303` back to the
/// registration page; pure JSON callers get the same errors in a `422` body.
///
/// # Errors
///
/// Returns `422` for invalid or missing fields, `409` when the address is already
/// registered, and a hashing or database error when the account cannot be created.
pub async fn register(
    service: Inject<PasswordAuthService>,
    mail: Inject<AuthMailService>,
    audit: Inject<AuditRegistry>,
    auth: Auth<AuthUser>,
    session: Session,
    request: Request,
) -> laravel::Result<Response> {
    let config = service.config();
    if !config.email_password {
        return Err(AuthError::DisabledFeature.into_laravel());
    }
    let input = request.parse::<Map<String, Value>>()?;
    let mut errors = ValidationErrors::new();

    let name = input
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_owned();
    if name.is_empty() {
        errors.add("name", "The name field is required.");
    } else if name.len() > MAX_TEXT_LENGTH {
        errors.add("name", "The name may not be longer than 255 characters.");
    }

    let email = normalize_email(input.get("email").and_then(Value::as_str).unwrap_or(""));
    if email.is_empty() {
        errors.add("email", "The email field is required.");
    } else if !is_valid_email(&email) {
        errors.add("email", "The email field must be a valid email address.");
    } else if email.len() > MAX_TEXT_LENGTH {
        errors.add("email", "The email may not be longer than 255 characters.");
    }

    let password = input
        .get("password")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();
    if password.is_empty() {
        errors.add("password", "The password field is required.");
    } else if password.chars().count() < MIN_PASSWORD_LENGTH {
        errors.add(
            "password",
            format!("The password must be at least {MIN_PASSWORD_LENGTH} characters."),
        );
    } else if password.len() > hash::MAX_PASSWORD_BYTES {
        errors.add(
            "password",
            format!(
                "The password may not be longer than {} bytes.",
                hash::MAX_PASSWORD_BYTES
            ),
        );
    }
    if let Some(confirmation) = input.get("password_confirmation").and_then(Value::as_str)
        && confirmation != password
    {
        errors.add(
            "password_confirmation",
            "The password confirmation does not match the password.",
        );
    }

    if !errors.is_empty() {
        return Ok(validation_error_response(
            &request,
            config,
            "/register",
            errors,
        ));
    }

    let password_hash = hash::make(&password)
        .await
        .map_err(|error| AuthError::Internal(error.to_string()).into_laravel())?;
    let user = match create_user(&name, &email, Some(&password_hash), None, "en", "UTC").await {
        Ok(user) => user,
        Err(error) if error.status() == StatusCode::CONFLICT => {
            if wants_pure_json(&request) {
                return Err(AuthError::EmailAlreadyTaken.into_laravel());
            }
            return Ok(validation_error_response(
                &request,
                config,
                "/register",
                ValidationErrors::new().with("email", "This email address is already registered."),
            ));
        }
        Err(error) => return Err(error),
    };

    auth.login(&user).await?;
    session.regenerate()?;
    emit_audit(
        Some(&audit),
        audit_actions::REGISTER,
        user.id,
        json!({ "email_verification_required": config.email_verification }),
    )
    .await;

    if config.email_verification {
        send_verification(&mail, config, &user).await;
    }

    if wants_pure_json(&request) {
        return Ok(Json(json!({
            "authenticated": true,
            "userId": user.id.to_string(),
        }))
        .into_response());
    }
    Ok(redirect_home(config))
}

/// `POST /login` — verify credentials and start a session, or a second-factor
/// challenge when TOTP is enrolled.
///
/// Inertia browser submits get their errors flashed and a `303` back to the login
/// page, still answering the same sentence for an unknown account and a wrong
/// password so neither reveals whether the address is registered. Pure JSON
/// callers keep the exact `401` / `429` contract.
///
/// # Errors
///
/// Returns `429` when the rate limit is hit, `401` when the credentials are wrong,
/// and a database or cache error when the attempt cannot be evaluated.
pub async fn login(
    service: Inject<PasswordAuthService>,
    audit: Inject<AuditRegistry>,
    auth: Auth<AuthUser>,
    session: Session,
    request: Request,
) -> laravel::Result<Response> {
    let config = service.config();
    if !config.email_password {
        return Err(AuthError::DisabledFeature.into_laravel());
    }
    let input = request.parse::<Map<String, Value>>()?;
    let email = normalize_email(input.get("email").and_then(Value::as_str).unwrap_or(""));
    let password = input
        .get("password")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();
    let remember = boolean(&input, "remember");

    if email.is_empty() || password.is_empty() {
        if wants_pure_json(&request) {
            return Err(AuthError::InvalidCredentials.into_laravel());
        }
        let mut errors = ValidationErrors::new();
        if email.is_empty() {
            errors.add("email", "The email field is required.");
        }
        if password.is_empty() {
            errors.add("password", "The password field is required.");
        }
        return Ok(validation_error_response(
            &request, config, "/login", errors,
        ));
    }

    // Counted per client address and address typed, so one noisy client cannot
    // exhaust another's budget and a distributed guess is still bounded.
    let key = format!("login:{}|{email}", request.ip());
    match rate_limit::attempt(&key, Limit::per_minute(config.login_rate_limit_per_min)).await {
        Ok(Ok(_)) => {}
        Ok(Err(_)) if wants_pure_json(&request) => {
            return Err(AuthError::RateLimited.into_laravel());
        }
        Ok(Err(_)) => {
            return Ok(validation_error_response(
                &request,
                config,
                "/login",
                ValidationErrors::new()
                    .with("email", "Too many login attempts. Please try again later."),
            ));
        }
        Err(error) => return Err(AuthError::Internal(error.to_string()).into_laravel()),
    }

    let found = find_user_by_email(&email).await?;
    // The check spends the same work when there is no account or no usable hash, so
    // a missing account and a wrong password take the same time.
    let credentials_ok =
        check_login(&password, found.as_ref().and_then(AuthUser::auth_password)).await;
    let Some(user) = found else {
        emit_audit_anonymous(
            Some(&audit),
            audit_actions::LOGIN_FAILED,
            json!({ "email_hash": email_verification_hash(&email), "reason": "unknown_account" }),
        )
        .await;
        if wants_pure_json(&request) {
            return Err(AuthError::InvalidCredentials.into_laravel());
        }
        return Ok(invalid_credentials_response(&request, config));
    };
    if !credentials_ok {
        emit_audit(
            Some(&audit),
            audit_actions::LOGIN_FAILED,
            user.id,
            json!({ "email_hash": email_verification_hash(&email), "reason": "wrong_password" }),
        )
        .await;
        if wants_pure_json(&request) {
            return Err(AuthError::InvalidCredentials.into_laravel());
        }
        return Ok(invalid_credentials_response(&request, config));
    }

    if config.totp_mfa && user.has_confirmed_totp() {
        session.regenerate()?;
        session.put(MFA_PENDING_USER_KEY, user.id.to_string());
        session.put(MFA_PENDING_REMEMBER_KEY, remember);
        if wants_pure_json(&request) {
            return Ok(Json(json!({ "mfaRequired": true })).into_response());
        }
        return Ok(redirect_auth(config, "/two-factor-challenge"));
    }

    auth.login(&user).remember(remember).await?;
    session.regenerate()?;
    emit_audit(
        Some(&audit),
        audit_actions::LOGIN,
        user.id,
        json!({ "method": "password", "remember": remember }),
    )
    .await;

    if wants_pure_json(&request) {
        return Ok(Json(json!({
            "authenticated": true,
            "userId": user.id.to_string(),
        }))
        .into_response());
    }
    Ok(redirect_home(config))
}

/// `POST /logout` — end the session and record who left.
///
/// # Errors
///
/// Returns a session or provider error when the logout cannot be completed.
pub async fn logout(
    auth: Auth<AuthUser>,
    audit: Inject<AuditRegistry>,
) -> laravel::Result<Response> {
    let user_id = auth.id().await?;
    auth.logout().await?;
    if let Some(user_id) = user_id {
        emit_audit(
            Some(&audit),
            audit_actions::LOGOUT,
            user_id,
            json!({ "method": "session" }),
        )
        .await;
    }
    Ok(Json(json!({ "loggedOut": true })).into_response())
}

/// `PUT /user/password` — change the password after re-checking the current one,
/// then revoke every other session.
///
/// Inertia browser submits get their errors flashed and a `303` back to the
/// security settings page; pure JSON callers keep the exact `401` / `422`
/// contract.
///
/// # Errors
///
/// Returns `401` when the current password is wrong, `422` when the new password is
/// invalid, and a hashing or database error when the change cannot be stored.
pub async fn update_password(
    service: Inject<PasswordAuthService>,
    audit: Inject<AuditRegistry>,
    auth: Auth<AuthUser>,
    session: Session,
    request: Request,
) -> laravel::Result<Response> {
    let config = service.config();
    let mut user = auth
        .user()
        .await?
        .ok_or_else(|| AuthError::Unauthenticated.into_laravel())?;
    let input = request.parse::<Map<String, Value>>()?;

    let current_password = input
        .get("current_password")
        .and_then(Value::as_str)
        .unwrap_or("");
    let current_ok = match user.auth_password() {
        Some(stored) => hash::check(current_password, stored).await,
        None => false,
    };
    if !current_ok {
        emit_audit(
            Some(&audit),
            audit_actions::LOGIN_FAILED,
            user.id,
            json!({ "reason": "wrong_current_password" }),
        )
        .await;
        if wants_pure_json(&request) {
            return Err(AuthError::InvalidCredentials.into_laravel());
        }
        return Ok(validation_error_response(
            &request,
            config,
            "/settings/security",
            ValidationErrors::new().with(
                "current_password",
                "The provided password does not match your current password.",
            ),
        ));
    }

    let password = input
        .get("password")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();
    let mut errors = ValidationErrors::new();
    if password.chars().count() < MIN_PASSWORD_LENGTH {
        errors.add(
            "password",
            format!("The password must be at least {MIN_PASSWORD_LENGTH} characters."),
        );
    } else if password.len() > hash::MAX_PASSWORD_BYTES {
        errors.add(
            "password",
            format!(
                "The password may not be longer than {} bytes.",
                hash::MAX_PASSWORD_BYTES
            ),
        );
    }
    if let Some(confirmation) = input.get("password_confirmation").and_then(Value::as_str)
        && confirmation != password
    {
        errors.add(
            "password_confirmation",
            "The password confirmation does not match the password.",
        );
    }
    if !errors.is_empty() {
        return Ok(validation_error_response(
            &request,
            config,
            "/settings/security",
            errors,
        ));
    }

    let password_hash = hash::make(&password)
        .await
        .map_err(|error| AuthError::Internal(error.to_string()).into_laravel())?;
    let remember_token = new_remember_token()?;
    let uid = user.id.as_uuid();
    let password_hash_str = password_hash.as_str().to_owned();
    let remember_token_db = remember_token.clone();
    db::transaction(async |tx| {
        db::query!(
            tx,
            "UPDATE users SET password_hash = {password_hash_str}, \
             remember_token = {remember_token_db}, updated_at = now() WHERE id = {uid}"
        )
        .update()
        .await?;
        Ok(())
    })
    .await
    .map_err(|error| AuthError::Database(error.to_string()).into_laravel())?;
    user.password_hash = Some(password_hash);
    user.remember_token = Some(laravel::auth::RememberToken(remember_token));

    // Re-login so the session guard keeps a fingerprint that matches the new hash,
    // then drop every other session: a stolen cookie must not survive a change.
    auth.login(&user).await?;
    let current = session.id();
    let revoked = SessionService::new()
        .revoke_other_sessions(user.id, current.as_str(), Some(&audit))
        .await
        .map_err(AuthError::into_laravel)?;
    emit_audit(
        Some(&audit),
        audit_actions::PASSWORD_UPDATED,
        user.id,
        json!({ "revoked_sessions": revoked }),
    )
    .await;

    if wants_pure_json(&request) {
        return Ok(Json(json!({ "updated": true, "revokedSessions": revoked })).into_response());
    }
    Ok(redirect_auth(config, "/settings/security"))
}

/// `POST /email/verification-notification` — send (or resend) the verification
/// link for the signed-in user.
///
/// # Errors
///
/// Returns `401` for a guest and a mail error when the message cannot be sent.
pub async fn send_verification_email(
    service: Inject<PasswordAuthService>,
    mail: Inject<AuthMailService>,
    user: Authenticated<AuthUser>,
) -> laravel::Result<Response> {
    let config = service.config();
    if user.0.email_verified_at.is_some() {
        return Ok(Json(json!({ "verified": true })).into_response());
    }
    if !send_verification(&mail, config, &user.0).await {
        return Err(
            AuthError::Mail("verification e-mail could not be sent".to_owned()).into_laravel(),
        );
    }
    Ok(Json(json!({ "sent": true })).into_response())
}

/// `GET /email/verify/{id}/{hash}` — mark the signed-in user's address verified
/// when both route parameters match it.
///
/// The route is always registered because the framework requires the page that
/// `#[laravel::auth::page(verify_email)]` marks to have one; the handler answers
/// `404` when the `email_verification` feature is disabled.
///
/// # Errors
///
/// Returns `404` when e-mail verification is disabled, `403` when the identifier
/// or hash does not belong to the signed-in user, and a database error when the
/// update fails.
#[laravel::auth::page(verify_email)]
pub async fn verify_email(
    audit: Inject<AuditRegistry>,
    user: Authenticated<AuthUser>,
    params: Params<(String, String)>,
) -> laravel::Result<Response> {
    if !current_config().email_verification {
        return Err(AuthError::NotFound.into_laravel());
    }
    let (id, hash) = params.0;
    let expected_id = user.0.id.to_string();
    let expected_hash = email_verification_hash(&user.0.email);
    let id_matches = expected_id.as_bytes().ct_eq(id.as_bytes());
    let hash_matches = expected_hash.as_bytes().ct_eq(hash.as_bytes());
    if !bool::from(id_matches & hash_matches) {
        return Err(AuthError::Forbidden.into_laravel());
    }
    if user.0.email_verified_at.is_none() {
        mark_user_email_verified(user.0.id).await?;
        emit_audit(
            Some(&audit),
            audit_actions::EMAIL_VERIFIED,
            user.0.id,
            json!({ "email_hash": expected_hash }),
        )
        .await;
    }
    Ok(Json(json!({ "verified": true })).into_response())
}

/// `POST /forgot-password` — always answer with [`GENERIC_RESET_MESSAGE`], and
/// send a link only when the address belongs to an account.
///
/// Pure JSON callers get the generic `200` body whichever address they submit.
/// Inertia browser submits get the same sentence flashed and a `303` back to the
/// request page; only rate limiting and a malformed address flash a field error.
///
/// # Errors
///
/// Returns `403` when password reset is disabled, and a crypto or database error
/// when the token cannot be stored.
pub async fn request_password_reset(
    service: Inject<PasswordAuthService>,
    mail: Inject<AuthMailService>,
    audit: Inject<AuditRegistry>,
    request: Request,
) -> laravel::Result<Response> {
    let config = service.config();
    if !config.password_reset {
        return Err(AuthError::DisabledFeature.into_laravel());
    }
    let input = request.parse::<Map<String, Value>>()?;
    let email = normalize_email(input.get("email").and_then(Value::as_str).unwrap_or(""));
    let limit = Limit::per_minute(config.login_rate_limit_per_min);
    let ip_key = format!("password_reset:ip:{}", request.ip());
    match rate_limit::attempt(&ip_key, limit).await {
        Ok(Ok(_)) => {}
        Ok(Err(_)) if wants_pure_json(&request) => {
            return Err(AuthError::RateLimited.into_laravel());
        }
        Ok(Err(_)) => {
            return Ok(validation_error_response(
                &request,
                config,
                "/forgot-password",
                ValidationErrors::new().with(
                    "email",
                    "Too many password reset requests. Please try again later.",
                ),
            ));
        }
        Err(error) => return Err(AuthError::Internal(error.to_string()).into_laravel()),
    }
    if !email.is_empty() {
        let email_key = format!("password_reset:email:{email}");
        match rate_limit::attempt(&email_key, limit).await {
            Ok(Ok(_)) => {}
            Ok(Err(_)) if wants_pure_json(&request) => {
                return Err(AuthError::RateLimited.into_laravel());
            }
            Ok(Err(_)) => {
                return Ok(validation_error_response(
                    &request,
                    config,
                    "/forgot-password",
                    ValidationErrors::new().with(
                        "email",
                        "Too many password reset requests. Please try again later.",
                    ),
                ));
            }
            Err(error) => return Err(AuthError::Internal(error.to_string()).into_laravel()),
        }
    }
    let response = || -> laravel::Result<Response> {
        if !wants_pure_json(&request) {
            if let Ok(session) = request.session() {
                session.flash("status", laravel::lang::get!(GENERIC_RESET_MESSAGE));
            }
            return Ok(redirect_auth(config, "/forgot-password"));
        }
        Ok(Json(json!({ "message": GENERIC_RESET_MESSAGE, "sent": true })).into_response())
    };

    if !is_valid_email(&email) {
        if !wants_pure_json(&request) {
            let message = if email.is_empty() {
                "The email field is required."
            } else {
                "The email field must be a valid email address."
            };
            return Ok(validation_error_response(
                &request,
                config,
                "/forgot-password",
                ValidationErrors::new().with("email", message),
            ));
        }
        return response();
    }

    let keys = all_keys()?;
    let Some(user) = find_user_by_email(&email).await? else {
        // Spend the same work as the found-account path so response time does not
        // reveal whether the address is registered.
        let dummy = new_reset_token()?;
        if let Some(key) = keys.first() {
            let _ = password_reset_token_hash(key, &dummy);
        }
        return response();
    };

    let key = keys.first().ok_or_else(|| {
        AuthError::InvalidConfig("APP_KEY is required to store a reset token".to_owned())
            .into_laravel()
    })?;
    let token = new_reset_token()?;
    let token_hash = password_reset_token_hash(key, &token);
    let uid = user.id.as_uuid();
    let expires_at = expiry(PASSWORD_RESET_TTL_SECS);
    let token_id = Uuid::now_v7();
    db::transaction(async |tx| {
        db::query!(
            tx,
            "UPDATE password_reset_tokens SET used_at = now() \
             WHERE user_id = {uid} AND used_at IS NULL"
        )
        .update()
        .await?;
        db::query!(
            tx,
            "INSERT INTO password_reset_tokens (id, user_id, email, token_hash, expires_at) \
             VALUES ({token_id}, {uid}, {email}, {token_hash}, {expires_at})"
        )
        .insert()
        .await?;
        Ok(())
    })
    .await
    .map_err(|error| AuthError::Database(error.to_string()).into_laravel())?;

    let app_url = laravel::config().app.url.trim_end_matches('/').to_owned();
    let reset_url = reset_url(&app_url, &config.route_prefix, &token, &email);
    let message = PasswordResetMail {
        to: user.email.clone(),
        recipient_name: Some(user.name.clone()),
        reset_url,
        expires_at: expires_at.map(IsoDateTime::from_timestamp),
    };
    match mail.send_password_reset(&message).await {
        Ok(()) => {}
        Err(AuthError::Mail(error)) => {
            tracing::warn!(error = %error, "failed to send a password reset e-mail");
        }
        Err(error) => return Err(error.into_laravel()),
    }
    emit_audit(
        Some(&audit),
        audit_actions::PASSWORD_RESET_REQUESTED,
        user.id,
        json!({ "email_hash": email_verification_hash(&email) }),
    )
    .await;

    response()
}

/// `POST /reset-password` — spend a reset token, replace the password, rotate the
/// remember token, and revoke every session.
///
/// An unknown address, a wrong token, an expired token, and a token already used
/// all answer with [`GENERIC_INVALID_RESET_MESSAGE`] and the same status, so the
/// endpoint cannot be used to enumerate accounts.
///
/// # Errors
///
/// Returns `400` with [`GENERIC_INVALID_RESET_MESSAGE`] for an unspendable token,
/// `422` for an invalid new password, and a hashing or database error otherwise.
pub async fn reset_password(
    service: Inject<PasswordAuthService>,
    audit: Inject<AuditRegistry>,
    request: Request,
) -> laravel::Result<Response> {
    let config = service.config();
    if !config.password_reset {
        return Err(AuthError::DisabledFeature.into_laravel());
    }
    let input = request.parse::<Map<String, Value>>()?;
    let email = normalize_email(input.get("email").and_then(Value::as_str).unwrap_or(""));
    let token = input
        .get("token")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_owned();

    // Pure JSON callers keep the exact `422` / `400` contract: the new password is
    // validated first, then a blank address or token is an unspendable token.
    // Inertia browser submits get every field error flashed and a `303` back.
    let password = if wants_pure_json(&request) {
        let password = validate_new_password(&input)?;
        if email.is_empty() || token.is_empty() {
            return Err(invalid_reset_token());
        }
        password
    } else {
        let mut errors = ValidationErrors::new();
        if email.is_empty() {
            errors.add("email", "The email field is required.");
        } else if !is_valid_email(&email) {
            errors.add("email", "The email field must be a valid email address.");
        }
        if token.is_empty() {
            errors.add("token", "The token field is required.");
        }
        let password = input
            .get("password")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned();
        if password.chars().count() < MIN_PASSWORD_LENGTH {
            errors.add(
                "password",
                format!("The password must be at least {MIN_PASSWORD_LENGTH} characters."),
            );
        } else if password.len() > hash::MAX_PASSWORD_BYTES {
            errors.add(
                "password",
                format!(
                    "The password may not be longer than {} bytes.",
                    hash::MAX_PASSWORD_BYTES
                ),
            );
        }
        if let Some(confirmation) = input.get("password_confirmation").and_then(Value::as_str)
            && confirmation != password
        {
            errors.add(
                "password_confirmation",
                "The password confirmation does not match the password.",
            );
        }
        if !errors.is_empty() {
            return Ok(validation_error_response(
                &request,
                config,
                "/reset-password",
                errors,
            ));
        }
        password
    };

    let keys = all_keys()?;
    let password_hash = hash::make(&password)
        .await
        .map_err(|error| AuthError::Internal(error.to_string()).into_laravel())?;
    let password_hash_str = password_hash.as_str().to_owned();
    let remember_token = new_remember_token()?;
    let outcome: Option<(Uuid, u64)> = db::transaction(async |tx| {
        let mut spent: Option<Uuid> = None;
        for key in &keys {
            let token_hash = password_reset_token_hash(key, &token);
            let consumed = db::query!(
                tx,
                "UPDATE password_reset_tokens SET used_at = now() \
                 WHERE token_hash = {token_hash} AND email = {email} \
                 AND used_at IS NULL AND expires_at > now() \
                 RETURNING user_id"
            )
            .update_returning()
            .await?;
            if let Some(row) = consumed {
                spent = Some(row.try_get::<Uuid>("user_id")?);
                break;
            }
        }
        let Some(uid) = spent else {
            return Ok(None);
        };
        db::query!(
            tx,
            "UPDATE users SET password_hash = {password_hash_str}, \
             remember_token = {remember_token}, updated_at = now() WHERE id = {uid}"
        )
        .update()
        .await?;
        let revoked = db::query!(tx, "DELETE FROM sessions WHERE user_id = {uid}")
            .delete()
            .await?;
        Ok(Some((uid, revoked)))
    })
    .await
    .map_err(|error| AuthError::Database(error.to_string()).into_laravel())?;

    let Some((user_id, revoked)) = outcome else {
        if wants_pure_json(&request) {
            return Err(invalid_reset_token());
        }
        return Ok(validation_error_response(
            &request,
            config,
            "/reset-password",
            ValidationErrors::new().with("token", GENERIC_INVALID_RESET_MESSAGE),
        ));
    };
    emit_audit(
        Some(&audit),
        audit_actions::PASSWORD_RESET_COMPLETED,
        UserId::from_uuid(user_id),
        json!({ "revoked_sessions": revoked }),
    )
    .await;

    if wants_pure_json(&request) {
        return Ok(Json(json!({ "reset": true })).into_response());
    }
    Ok(redirect_auth(config, "/login"))
}

/// A `303` redirect to the configured post-login page.
fn redirect_home(config: &AuthConfig) -> Response {
    laravel::http::Redirect::to(config.home_redirect.clone())
        .status(StatusCode::SEE_OTHER)
        .into_response()
}

/// A `303` redirect to an auth route under the configured prefix.
fn redirect_auth(config: &AuthConfig, path: &str) -> Response {
    laravel::http::Redirect::to(format!(
        "{}{path}",
        config.route_prefix.trim_end_matches('/')
    ))
    .status(StatusCode::SEE_OTHER)
    .into_response()
}

/// The one sentence a failed login answers with, whatever the reason.
fn invalid_credentials_response(request: &Request, config: &AuthConfig) -> Response {
    validation_error_response(
        request,
        config,
        "/login",
        ValidationErrors::new().with("email", "These credentials do not match our records."),
    )
}

/// A checkbox or boolean field, read as Laravel's `$request->boolean()` reads it.
fn boolean(input: &Map<String, Value>, field: &str) -> bool {
    match input.get(field) {
        Some(Value::Bool(value)) => *value,
        Some(Value::Number(number)) => number.as_i64() == Some(1),
        Some(Value::String(text)) => matches!(
            text.trim().to_ascii_lowercase().as_str(),
            "1" | "true" | "on" | "yes"
        ),
        _ => false,
    }
}

/// A `422` validation error carrying a client-safe sentence.
fn validation(message: impl Into<String>) -> laravel::Error {
    AuthError::Validation(message.into()).into_laravel()
}

/// A pragmatic address check: one `@`, a non-empty local part, and a dotted
/// domain without whitespace.
pub(crate) fn is_valid_email(email: &str) -> bool {
    if email.is_empty()
        || email.len() > MAX_TEXT_LENGTH
        || email.chars().any(|character| character.is_whitespace())
    {
        return false;
    }
    let Some((local, domain)) = email.split_once('@') else {
        return false;
    };
    !local.is_empty()
        && !domain.is_empty()
        && !domain.contains('@')
        && domain.contains('.')
        && !domain.starts_with('.')
        && !domain.ends_with('.')
}

/// Validate a new password and its optional confirmation, returning the password.
fn validate_new_password(input: &Map<String, Value>) -> Result<String, laravel::Error> {
    let password = input
        .get("password")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();
    if password.chars().count() < MIN_PASSWORD_LENGTH {
        return Err(validation(format!(
            "The password must be at least {MIN_PASSWORD_LENGTH} characters."
        )));
    }
    if password.len() > hash::MAX_PASSWORD_BYTES {
        return Err(validation(format!(
            "The password may not be longer than {} bytes.",
            hash::MAX_PASSWORD_BYTES
        )));
    }
    if let Some(confirmation) = input.get("password_confirmation").and_then(Value::as_str)
        && confirmation != password
    {
        return Err(validation(
            "The password confirmation does not match the password.",
        ));
    }
    Ok(password)
}

/// A fresh URL-safe reset token (256 bits of CSPRNG output).
fn new_reset_token() -> Result<String, laravel::Error> {
    let mut bytes = [0u8; RESET_TOKEN_BYTES];
    getrandom::fill(&mut bytes)
        .map_err(|error| AuthError::Crypto(format!("random generation failed: {error}")))?;
    Ok(base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes))
}

/// A fresh URL-safe remember-me token (256 bits of CSPRNG output).
fn new_remember_token() -> Result<String, laravel::Error> {
    let mut bytes = [0u8; REMEMBER_TOKEN_BYTES];
    getrandom::fill(&mut bytes)
        .map_err(|error| AuthError::Crypto(format!("random generation failed: {error}")))?;
    Ok(base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes))
}

/// `now + ttl`, or `None` when the clock cannot represent it.
fn expiry(ttl_secs: u64) -> Option<jiff::Timestamp> {
    let ttl = jiff::SignedDuration::from_secs(i64::try_from(ttl_secs).unwrap_or(i64::MAX));
    jiff::Timestamp::now().checked_add(ttl).ok()
}

/// Whether a submitted password matches a stored hash, spending comparable work
/// when there is no usable hash.
///
/// `laravel-rust 0.4.0` keeps `hash::check_login` crate-private, so the same
/// guarantee is composed from the public API: a real hash is compared, and a
/// missing or unusable hash pays for one throw-away `make`.
async fn check_login(password: &str, stored: Option<&PasswordHash>) -> bool {
    match stored {
        Some(stored) => hash::check(password, stored).await,
        None => {
            let _filler = hash::make(password).await;
            false
        }
    }
}

/// The absolute password reset link for an e-mail address.
fn reset_url(origin: &str, route_prefix: &str, token: &str, email: &str) -> String {
    let email: String = url::form_urlencoded::byte_serialize(email.as_bytes()).collect();
    format!(
        "{origin}{}/reset-password?token={token}&email={email}",
        route_prefix.trim_end_matches('/')
    )
}

/// The auth configuration snapshot handlers read toggles from.
fn current_config() -> AuthConfig {
    laravel::config()
        .get::<AuthConfig>()
        .cloned()
        .unwrap_or_default()
}

/// Send (or resend) the verification e-mail, logging instead of failing a flow
/// that already committed its data.
pub(crate) async fn send_verification(mail: &AuthMailService, config: &AuthConfig, user: &AuthUser) -> bool {
    let Some(url) = verification_url(config, user) else {
        return false;
    };
    let message = EmailVerificationMail {
        to: user.email.clone(),
        recipient_name: Some(user.name.clone()),
        verification_url: url,
        expires_at: expiry(EMAIL_VERIFY_TTL_SECS).map(IsoDateTime::from_timestamp),
    };
    match mail.send_verification(&message).await {
        Ok(()) => true,
        Err(error) => {
            tracing::warn!(error = %error, "failed to send a verification e-mail");
            false
        }
    }
}

/// A temporary signed verification URL bound to static `APP_URL`, or `None`
/// when `APP_KEY` / `APP_URL` cannot sign it.
fn verification_url(config: &AuthConfig, user: &AuthUser) -> Option<String> {
    let expires_at = expiry(EMAIL_VERIFY_TTL_SECS)?;
    let hash = email_verification_hash(&user.email);
    let prefix = config.route_prefix.trim_end_matches('/');
    let path = format!("{prefix}/email/verify/{}/{hash}", user.id);
    match crate::user::sign_app_url(&path, expires_at) {
        Ok(url) => Some(url),
        Err(error) => {
            tracing::warn!(
                error = %error,
                prefix = config.route_prefix,
                "failed to build an e-mail verification URL"
            );
            None
        }
    }
}

/// Every application key, current first, for rotation-safe token matching.
fn all_keys() -> Result<Vec<Vec<u8>>, laravel::Error> {
    crate::user::all_app_key_bytes().map_err(AuthError::into_laravel)
}

/// The generic error every unspendable reset token returns.
///
/// It carries the exact status of [`AuthError::InvalidToken`] but the fixed
/// sentence in [`GENERIC_INVALID_RESET_MESSAGE`], so an unknown address, a wrong
/// token, an expired token, and one already used are indistinguishable.
fn invalid_reset_token() -> laravel::Error {
    laravel::abort_with(
        AuthError::InvalidToken.status_code(),
        GENERIC_INVALID_RESET_MESSAGE,
    )
}

/// HMAC-SHA256 over a value with an explicit key.
fn hmac_sha256(key: &[u8], value: &[u8]) -> Result<[u8; 32], AuthError> {
    let mut mac = Hmac::<Sha256>::new_from_slice(key)
        .map_err(|_| AuthError::Crypto("HMAC key is invalid".to_owned()))?;
    mac.update(value);
    let bytes = mac.finalize().into_bytes();
    let mut digest = [0u8; 32];
    digest.copy_from_slice(&bytes);
    Ok(digest)
}

/// A human-readable label for a social provider id, such as `github` -> `Github`.
fn provider_label(id: &str) -> String {
    let mut characters = id.chars();
    match characters.next() {
        Some(first) => first.to_uppercase().collect::<String>() + characters.as_str(),
        None => String::new(),
    }
}

/// Dispatch an audit event with no actor, for a step that has no known user yet.
async fn emit_audit_anonymous(
    audit: Option<&AuditRegistry>,
    action: &str,
    metadata: serde_json::Value,
) {
    let dispatched = match audit {
        Some(registry) => dispatch_audit(registry, action, None, None, None, None, metadata).await,
        None => dispatch_audit_from_app(action, None, None, None, None, metadata).await,
    };
    if let Err(error) = dispatched {
        tracing::warn!(
            action,
            error = %error,
            "failed to dispatch an auth audit event"
        );
    }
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

    #[test]
    fn email_verification_hash_normalizes_and_is_deterministic() {
        let first = email_verification_hash("  User@Example.COM ");
        let second = email_verification_hash("user@example.com");

        assert_eq!(first, second, "normalization must not change the digest");
        assert_eq!(first.len(), 64, "SHA-256 prints as 64 hex characters");
        assert!(first.bytes().all(|byte| byte.is_ascii_hexdigit()));
        assert_ne!(first, email_verification_hash("other@example.com"));
    }

    #[test]
    fn password_reset_token_hash_is_deterministic_and_keyed() {
        let token = "0V6Z4Wq3S1n0kYQ2m9b8xJ7cL5p4rT2v";
        let first = password_reset_token_hash(b"key-one", token);
        let second = password_reset_token_hash(b"key-one", token);
        let rotated = password_reset_token_hash(b"key-two", token);

        assert_eq!(first, second);
        assert_ne!(
            first, rotated,
            "a rotation key must not verify the same token"
        );
        assert_ne!(first, password_reset_token_hash(b"key-one", "another"));
        assert_ne!(first, [0u8; 32]);
    }

    #[test]
    fn generic_messages_are_identical_for_every_outcome() {
        assert_eq!(
            GENERIC_RESET_MESSAGE,
            "If an account exists for that email address, we have sent a password reset link."
        );
        assert_eq!(
            GENERIC_INVALID_RESET_MESSAGE,
            "This password reset token is invalid or has expired."
        );
        assert!(!GENERIC_RESET_MESSAGE.contains("not found"));
    }

    #[test]
    fn reset_url_encodes_the_address() {
        let url = reset_url(
            "https://app.example.com",
            "/auth/",
            "tok+en",
            "user+tag@example.com",
        );

        assert_eq!(
            url,
            "https://app.example.com/auth/reset-password?token=tok+en&email=user%2Btag%40example.com"
        );
    }

    #[test]
    fn password_validation_enforces_length_and_confirmation() {
        let too_short = std::iter::once(("password".to_owned(), json!("short")))
            .collect::<Map<String, Value>>();
        assert!(validate_new_password(&too_short).is_err());

        let mismatched = std::iter::once(("password".to_owned(), json!("correct horse")))
            .chain(std::iter::once((
                "password_confirmation".to_owned(),
                json!("correct horsey"),
            )))
            .collect::<Map<String, Value>>();
        assert!(validate_new_password(&mismatched).is_err());

        let accepted = std::iter::once(("password".to_owned(), json!("correct horse")))
            .chain(std::iter::once((
                "password_confirmation".to_owned(),
                json!("correct horse"),
            )))
            .collect::<Map<String, Value>>();
        assert_eq!(validate_new_password(&accepted).unwrap(), "correct horse");
    }

    #[test]
    fn email_validation_accepts_and_rejects_the_expected_shapes() {
        assert!(is_valid_email("user@example.com"));
        assert!(is_valid_email(&normalize_email(" User@Example.COM ")));
        assert!(!is_valid_email("user"));
        assert!(!is_valid_email("user@"));
        assert!(!is_valid_email("@example.com"));
        assert!(!is_valid_email("user@localhost"));
        assert!(!is_valid_email("user name@example.com"));
    }

    #[test]
    fn reset_tokens_are_unique_url_safe_and_256_bits() {
        let first = new_reset_token().unwrap();
        let second = new_reset_token().unwrap();

        assert_eq!(
            first.len(),
            43,
            "32 bytes print as 43 unpadded base64url chars"
        );
        assert_ne!(first, second);
        assert!(
            first
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_'),
            "{first}"
        );
        assert_eq!(new_remember_token().unwrap().len(), 43);
    }

    #[test]
    fn provider_labels_are_readable() {
        assert_eq!(provider_label("github"), "Github");
        assert_eq!(provider_label(""), "");
    }
}
