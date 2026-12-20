//! Error hierarchy for `kit-admin`.

use http::StatusCode;
use kit_flags::FlagsError;

/// Errors raised by platform administration operations.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum AdminError {
    /// The request carried no authenticated actor.
    #[error("authentication required")]
    Unauthenticated,
    /// The actor is authenticated but is not a platform administrator, or
    /// lacks the specific permission the operation requires.
    #[error("forbidden: {0}")]
    Forbidden(String),
    /// A request field failed validation.
    #[error("invalid input: {0}")]
    InvalidInput(String),
    /// The requested user, account, flag, experiment, or event was not found.
    #[error("not found: {0}")]
    NotFound(String),
    /// The operation conflicts with existing state (for example demoting the
    /// last remaining platform administrator).
    #[error("conflict: {0}")]
    Conflict(String),
    /// A `kit-flags` operation failed.
    #[error(transparent)]
    Flags(#[from] FlagsError),
    /// An audit event could not be recorded.
    #[error("audit error: {0}")]
    Audit(String),
    /// The backing database failed.
    #[error("database error: {0}")]
    Database(String),
}

impl AdminError {
    /// The HTTP status code representing this failure.
    #[must_use]
    pub fn status_code(&self) -> StatusCode {
        match self {
            Self::Unauthenticated => StatusCode::UNAUTHORIZED,
            Self::Forbidden(_) => StatusCode::FORBIDDEN,
            Self::InvalidInput(_) => StatusCode::BAD_REQUEST,
            Self::NotFound(_) => StatusCode::NOT_FOUND,
            Self::Conflict(_) => StatusCode::CONFLICT,
            Self::Flags(error) => error.status_code(),
            Self::Audit(_) | Self::Database(_) => StatusCode::INTERNAL_SERVER_ERROR,
        }
    }

    /// A safe client-facing message that never leaks internal database details.
    #[must_use]
    pub fn public_message(&self) -> String {
        match self {
            Self::Unauthenticated => "authentication required".to_owned(),
            Self::Forbidden(_) => "forbidden".to_owned(),
            Self::InvalidInput(message) => message.clone(),
            Self::NotFound(_) => "not found".to_owned(),
            Self::Conflict(message) => message.clone(),
            Self::Flags(error) => error.public_message(),
            Self::Audit(_) => "audit sink unavailable".to_owned(),
            Self::Database(_) => "internal admin error".to_owned(),
        }
    }

    /// Convert into a `laravel::Error` preserving the HTTP status code and a
    /// safe public message.
    ///
    /// `laravel-rust 0.4.0` has a blanket `From<E: Into<anyhow::Error>>`
    /// implementation that would default to `500` and leak raw error text, so
    /// use this method at handler boundaries.
    pub fn into_laravel(self) -> laravel::Error {
        let status = self.status_code();
        let message = self.public_message();
        laravel::abort_with(status, message)
    }

    /// Wrap a database failure without exposing the SQL text to clients.
    #[must_use]
    pub fn from_db_error(error: &laravel::Error) -> Self {
        Self::Database(error.to_string())
    }
}
