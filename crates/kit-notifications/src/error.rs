//! Error type for `kit-notifications`.

use thiserror::Error;

/// Errors returned by notification services and helpers.
#[derive(Debug, Error)]
pub enum NotificationError {
    /// Input failed validation (category, kind, title, body, action URL, cursor, …).
    #[error("invalid notification input: {0}")]
    InvalidInput(String),
    /// The notification does not exist in the caller's tenant/user scope.
    #[error("notification not found")]
    NotFound,
    /// A channel registration conflicts with an existing or reserved channel key.
    #[error("notification channel conflict: {0}")]
    ChannelConflict(String),
    /// The caller is not allowed to perform the operation.
    #[error("notification operation forbidden")]
    Forbidden,
    /// Database read/write failed.
    #[error("notification database error: {0}")]
    Database(String),
    /// Real-time broadcast failed after the notification was persisted.
    #[error("notification broadcast error: {0}")]
    Broadcast(String),
    /// An external notification channel failed to deliver.
    #[error("external notification channel `{channel}` failed: {message}")]
    ExternalChannel {
        /// Channel key that failed.
        channel: String,
        /// Underlying error message.
        message: String,
    },
}
