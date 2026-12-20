//! Error hierarchy for `kit-flags`.

use http::StatusCode;
use kit_core::controls::ControlError;

/// Errors raised by feature flag and experiment operations.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum FlagsError {
    /// A flag, experiment, outcome, or variant key failed slug validation.
    #[error("invalid key: {0}")]
    InvalidKey(String),
    /// A request field failed validation.
    #[error("invalid input: {0}")]
    InvalidInput(String),
    /// The requested flag, experiment, rule, or resource was not found.
    #[error("not found: {0}")]
    NotFound(String),
    /// The operation conflicts with existing state (for example a duplicate key).
    #[error("conflict: {0}")]
    Conflict(String),
    /// The backing database failed.
    #[error("database error: {0}")]
    Database(String),
}

impl FlagsError {
    /// The HTTP status code representing this failure.
    #[must_use]
    pub fn status_code(&self) -> StatusCode {
        match self {
            Self::InvalidKey(_) | Self::InvalidInput(_) => StatusCode::BAD_REQUEST,
            Self::NotFound(_) => StatusCode::NOT_FOUND,
            Self::Conflict(_) => StatusCode::CONFLICT,
            Self::Database(_) => StatusCode::INTERNAL_SERVER_ERROR,
        }
    }

    /// A safe client-facing message that never leaks internal database details.
    #[must_use]
    pub fn public_message(&self) -> String {
        match self {
            Self::InvalidKey(message) | Self::InvalidInput(message) => message.clone(),
            Self::NotFound(_) => "not found".to_owned(),
            Self::Conflict(message) => message.clone(),
            Self::Database(_) => "internal flags error".to_owned(),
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

    /// Convert into a [`ControlError`], preserving diagnostic messages while
    /// redacting raw database errors.
    #[must_use]
    pub fn into_control_error(self) -> ControlError {
        match self {
            Self::Database(_) => ControlError::Backend("internal flags error".to_owned()),
            other => ControlError::Backend(other.to_string()),
        }
    }
}

impl From<FlagsError> for ControlError {
    fn from(error: FlagsError) -> Self {
        error.into_control_error()
    }
}
