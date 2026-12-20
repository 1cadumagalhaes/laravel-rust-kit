//! Authentication error hierarchy.
//!
//! [`AuthError`] maps every failure mode of the auth module to a stable HTTP
//! status code and a non-secret client message, so handlers can return
//! `laravel::Error` without ever leaking credentials, tokens, or internal
//! database details.

use http::StatusCode;

/// Errors returned by authentication services and handlers.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum AuthError {
    /// The requested authentication feature is disabled in configuration.
    #[error("authentication feature is disabled")]
    DisabledFeature,
    /// The auth configuration is missing or invalid.
    #[error("invalid authentication configuration: {0}")]
    InvalidConfig(String),
    /// The supplied login credentials are wrong.
    #[error("invalid credentials")]
    InvalidCredentials,
    /// Authentication is required for this action.
    #[error("unauthenticated")]
    Unauthenticated,
    /// The authenticated user may not perform this action.
    #[error("forbidden")]
    Forbidden,
    /// The requested auth record was not found.
    #[error("not found")]
    NotFound,
    /// The request conflicts with an existing auth record or state.
    #[error("conflict")]
    Conflict,
    /// The supplied token is malformed or does not verify.
    #[error("invalid token")]
    InvalidToken,
    /// The supplied token has expired.
    #[error("expired token")]
    ExpiredToken,
    /// Too many attempts were made in the current window.
    #[error("rate limit exceeded")]
    RateLimited,
    /// A second-factor challenge must be completed before signing in.
    #[error("multi-factor authentication is required")]
    MfaRequired,
    /// The supplied TOTP or recovery code is invalid.
    #[error("invalid multi-factor authentication code")]
    InvalidMfaCode,
    /// The supplied passkey assertion or registration is invalid.
    #[error("invalid passkey")]
    InvalidPasskey,
    /// The passkey ceremony origin is not in the allow-list.
    #[error("passkey origin mismatch")]
    PasskeyOriginMismatch,
    /// The passkey signature counter moved backwards.
    #[error("passkey signature counter regression")]
    PasskeyCounterRegression,
    /// The e-mail address is already registered.
    #[error("email address is already registered")]
    EmailAlreadyTaken,
    /// Automatically linking the social identity would be unsafe.
    #[error("unsafe social account link")]
    UnsafeSocialLink,
    /// A user-supplied field failed validation.
    #[error("validation error: {0}")]
    Validation(String),
    /// Sending an auth email failed.
    #[error("auth mail error: {0}")]
    Mail(String),
    /// Token hashing, encryption, or random generation failed.
    #[error("cryptographic error: {0}")]
    Crypto(String),
    /// A database operation failed.
    #[error("database error: {0}")]
    Database(String),
    /// An unexpected internal error occurred.
    #[error("internal auth error: {0}")]
    Internal(String),
}

impl AuthError {
    /// The HTTP status code that represents this failure.
    #[must_use]
    pub fn status_code(&self) -> StatusCode {
        match self {
            Self::DisabledFeature => StatusCode::FORBIDDEN,
            Self::InvalidConfig(_) => StatusCode::INTERNAL_SERVER_ERROR,
            Self::InvalidCredentials | Self::Unauthenticated | Self::MfaRequired => {
                StatusCode::UNAUTHORIZED
            }
            Self::Forbidden => StatusCode::FORBIDDEN,
            Self::NotFound => StatusCode::NOT_FOUND,
            Self::Conflict | Self::EmailAlreadyTaken | Self::UnsafeSocialLink => {
                StatusCode::CONFLICT
            }
            Self::InvalidToken
            | Self::ExpiredToken
            | Self::InvalidPasskey
            | Self::PasskeyOriginMismatch
            | Self::PasskeyCounterRegression => StatusCode::BAD_REQUEST,
            Self::RateLimited => StatusCode::TOO_MANY_REQUESTS,
            Self::InvalidMfaCode | Self::Validation(_) => StatusCode::UNPROCESSABLE_ENTITY,
            Self::Mail(_)
            | Self::Crypto(_)
            | Self::Database(_)
            | Self::Internal(_) => StatusCode::INTERNAL_SERVER_ERROR,
        }
    }

    /// A safe client-facing message that never contains secrets or internal
    /// diagnostic details.
    #[must_use]
    pub fn public_message(&self) -> String {
        match self {
            Self::DisabledFeature => "this authentication feature is disabled".to_owned(),
            Self::InvalidCredentials => "these credentials do not match our records".to_owned(),
            Self::Unauthenticated => "authentication is required".to_owned(),
            Self::Forbidden => "this action is forbidden".to_owned(),
            Self::NotFound => "not found".to_owned(),
            Self::Conflict => "the request conflicts with the current state".to_owned(),
            Self::InvalidToken => "the token is invalid".to_owned(),
            Self::ExpiredToken => "the token has expired".to_owned(),
            Self::RateLimited => "too many attempts; try again later".to_owned(),
            Self::MfaRequired => "multi-factor authentication is required".to_owned(),
            Self::InvalidMfaCode => "the authentication code is invalid".to_owned(),
            Self::InvalidPasskey => "the passkey is invalid".to_owned(),
            Self::PasskeyOriginMismatch => "the passkey origin is not allowed".to_owned(),
            Self::PasskeyCounterRegression => "the passkey signature counter is invalid".to_owned(),
            Self::EmailAlreadyTaken => "this email address is already registered".to_owned(),
            Self::UnsafeSocialLink => "this social account cannot be linked automatically".to_owned(),
            Self::Validation(message) => message.clone(),
            Self::InvalidConfig(_)
            | Self::Mail(_)
            | Self::Crypto(_)
            | Self::Database(_)
            | Self::Internal(_) => "authentication service error".to_owned(),
        }
    }
}

impl AuthError {
    /// Convert into a `laravel::Error` preserving the HTTP status code and the
    /// safe public message.
    ///
    /// `laravel-rust 0.4.0` has a blanket `impl<E: Into<anyhow::Error>>
    /// From<E> for laravel::Error`, which conflicts with a dedicated `From`
    /// impl for this error type and would default to `500` with the raw error
    /// text. Always use this method (or `.map_err(AuthError::into_laravel)`) at
    /// handler boundaries.
    pub fn into_laravel(self) -> laravel::Error {
        let status = self.status_code();
        let message = self.public_message();
        laravel::abort_with(status, message)
    }
}
