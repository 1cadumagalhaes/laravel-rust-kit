//! Errors raised by the privacy service and its HTTP layer.

use kit_core::extensions::{AuditError, PrivacyError};
use kit_core::storage::StorageError;

use crate::guard::SoleOwnerBlock;

/// Errors raised while orchestrating a privacy operation.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PrivacyServiceError {
    /// The request is malformed or violates a domain invariant.
    #[error("invalid privacy operation: {0}")]
    InvalidInput(String),
    /// The requested record does not exist for this tenant and user.
    #[error("privacy record not found: {0}")]
    NotFound(String),
    /// The caller is not allowed to perform this operation.
    #[error("privacy operation forbidden: {0}")]
    Forbidden(String),
    /// The export's retention window has passed.
    #[error("the privacy export `{0}` has expired")]
    ExportExpired(String),
    /// The record changed concurrently in a way the request cannot reconcile.
    #[error("privacy operation conflict: {0}")]
    Conflict(String),
    /// Deletion was refused because the subject is the sole owner of an
    /// organization that still has active members.
    #[error("deletion blocked: the user is the sole owner of {} organization account(s)", .0.len())]
    SoleOwnerBlocked(Vec<SoleOwnerBlock>),
    /// A registered privacy hook failed.
    #[error(transparent)]
    Hook(#[from] PrivacyError),
    /// The storage driver failed.
    #[error(transparent)]
    Storage(#[from] StorageError),
    /// The audit sink failed.
    #[error(transparent)]
    Audit(#[from] AuditError),
    /// A database statement failed.
    #[error("privacy database error: {0}")]
    Database(String),
    /// The module configuration is unusable.
    #[error("privacy configuration error: {0}")]
    Config(String),
}
