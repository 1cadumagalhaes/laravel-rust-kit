//! Errors for the GCS driver, shaped like `laravel::storage` errors.

use std::{error::Error as StdError, fmt};

/// The result type used throughout this crate.
pub type Result<T, E = GcsError> = std::result::Result<T, E>;

/// Everything the driver can fail with.
///
/// [`GcsError::InvalidPath`] mirrors `laravel::storage::InvalidPath`: the same rules decide
/// which paths are rejected, and [`fmt::Display`] produces the same sentence. `InvalidPath`
/// in `laravel-rust 0.4.0` has private fields and no public constructor, so a third-party
/// driver cannot produce that exact type; it produces this one, and
/// [`From<GcsError> for laravel::Error`] keeps the wording and the status that Laravel would
/// report. See `COMPARISON.md`.
#[derive(Debug, laravel::errors::Status)]
pub enum GcsError {
    /// The path can't name an object on the disk: absolute, traversing, or containing
    /// control characters or backslashes.
    InvalidPath {
        /// The path exactly as it was given.
        path: String,
        /// Why the path is invalid.
        reason: String,
    },
    /// The object doesn't exist in the bucket.
    #[status(404)]
    NotFound {
        /// The object key that was looked up.
        path: String,
    },
    /// The requested signed URL lifetime is outside `1..=604_800` seconds (7 days).
    ExpirationOutOfRange {
        /// The rejected lifetime, in seconds.
        seconds: u64,
    },
    /// A credential was missing, expired, or refused.
    #[status(403)]
    Unauthorized(String),
    /// The driver or bucket configuration is unusable.
    Config(String),
    /// Signing the string-to-sign failed.
    Signing(String),
    /// The service answered with a non-success status.
    Http {
        /// The HTTP status code.
        status: u16,
        /// The response body, truncated for readability.
        message: String,
    },
    /// The driver doesn't implement the requested operation.
    Unsupported(String),
}

impl GcsError {
    /// Builds an [`GcsError::InvalidPath`].
    pub fn invalid_path(path: impl Into<String>, reason: impl Into<String>) -> Self {
        Self::InvalidPath { path: path.into(), reason: reason.into() }
    }

    /// The path the error refers to, when it refers to one.
    #[must_use]
    pub fn path(&self) -> Option<&str> {
        match self {
            Self::InvalidPath { path, .. } | Self::NotFound { path } => Some(path),
            _ => None,
        }
    }

    /// Why the path is invalid, when this is an [`GcsError::InvalidPath`].
    #[must_use]
    pub fn reason(&self) -> Option<&str> {
        match self {
            Self::InvalidPath { reason, .. } => Some(reason),
            _ => None,
        }
    }

    /// Whether the error means "this object isn't there".
    #[must_use]
    pub fn is_not_found(&self) -> bool {
        matches!(self, Self::NotFound { .. })
    }
}

impl fmt::Display for GcsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            // Deliberately identical to `laravel::storage::InvalidPath`'s message.
            Self::InvalidPath { path, reason } => write!(
                f,
                "the storage path `{}` is invalid: {}",
                path.escape_debug(),
                reason
            ),
            Self::NotFound { path } => {
                write!(f, "the file `{}` doesn't exist on the disk", path.escape_debug())
            }
            Self::ExpirationOutOfRange { seconds } => write!(
                f,
                "a signed URL must live between 1 and 604800 seconds, got {seconds}"
            ),
            Self::Unauthorized(message) => write!(f, "the GCS request wasn't authorized: {message}"),
            Self::Config(message) => write!(f, "the GCS driver is misconfigured: {message}"),
            Self::Signing(message) => write!(f, "signing the GCS request failed: {message}"),
            Self::Http { status, message } => {
                write!(f, "GCS answered with status {status}: {message}")
            }
            Self::Unsupported(message) => write!(f, "{message}"),
        }
    }
}

impl StdError for GcsError {}
