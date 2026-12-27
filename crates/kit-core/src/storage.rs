//! Storage driver contract and tenant-scoped object paths.
//!
//! Path rules match `laravel::storage` so a path accepted here is accepted by
//! Laravel's disk too. Tenant scoping is applied on the way in, never parsed
//! out of a caller-supplied path, and `list` fails closed by dropping any key
//! outside the tenant prefix.

use std::fmt;
use std::pin::Pin;

use async_trait::async_trait;
use bytes::Bytes;
use futures_util::Stream;
use serde::{Deserialize, Serialize};

use crate::i18n::IsoDateTime;
use crate::tenancy::AccountId;

/// The result type used throughout the storage module.
pub type StorageResult<T, E = StorageError> = Result<T, E>;

/// Errors raised by storage path validation and drivers.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum StorageError {
    /// The path can't name an object on the disk: absolute, traversing, or
    /// containing control characters or backslashes.
    #[error("the storage path `{path}` is invalid: {reason}")]
    InvalidPath {
        /// The path exactly as given.
        path: String,
        /// Why the path is invalid.
        reason: String,
    },
    /// The object doesn't exist in the bucket.
    #[error("the file `{path}` doesn't exist on the disk")]
    NotFound {
        /// The object key that was looked up.
        path: String,
    },
    /// The requested signed URL lifetime is outside `1..=604_800` seconds.
    #[error("a signed URL must live between 1 and 604800 seconds, got {seconds}")]
    ExpirationOutOfRange {
        /// The rejected lifetime, in seconds.
        seconds: u64,
    },
    /// A credential was missing, expired, or refused.
    #[error("the storage request wasn't authorized: {0}")]
    Unauthorized(String),
    /// The driver or bucket configuration is unusable.
    #[error("the storage driver is misconfigured: {0}")]
    Config(String),
    /// Signing a URL failed.
    #[error("signing the storage request failed: {0}")]
    Signing(String),
    /// Local or network I/O failed.
    #[error("storage I/O error: {0}")]
    Io(String),
    /// The backend answered with a non-success status.
    #[error("storage backend error (status {status:?}): {message}")]
    Backend {
        /// The HTTP status code, when available.
        status: Option<u16>,
        /// The response body, truncated for readability.
        message: String,
    },
    /// The driver doesn't implement the requested operation.
    #[error("{0}")]
    Unsupported(String),
}

impl StorageError {
    /// Build a [`StorageError::InvalidPath`].
    #[must_use]
    pub fn invalid_path(path: impl Into<String>, reason: impl Into<String>) -> Self {
        Self::InvalidPath {
            path: path.into(),
            reason: reason.into(),
        }
    }

    /// The path the error refers to, when it refers to one.
    #[must_use]
    pub fn path(&self) -> Option<&str> {
        match self {
            Self::InvalidPath { path, .. } | Self::NotFound { path } => Some(path),
            _ => None,
        }
    }

    /// Why the path is invalid, when this is a [`StorageError::InvalidPath`].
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

/// The root every tenant's objects live under.
pub const TENANT_STORAGE_ROOT: &str = "tenants";

/// The file-name prefix Laravel reserves for its own atomic writes.
pub const LARAVEL_TEMPORARY_PREFIX: &str = ".laravel-storage-";

/// The longest signed URL lifetime, in seconds (7 days).
pub const MAX_SIGNED_URL_SECONDS: u64 = 604_800;

/// Reject an account id that can't be one path segment.
///
/// # Errors
///
/// Fails when the id is empty, `.` or `..`, or contains a separator, a
/// backslash, whitespace, or a control character — any of which could move an
/// object outside `tenants/{account_id}/` or make the prefix ambiguous.
pub fn validate_account_segment(account_id: &str) -> StorageResult<()> {
    if account_id.is_empty() {
        return Err(StorageError::invalid_path(
            account_id,
            "an account id is required",
        ));
    }
    if account_id == "." || account_id == ".." {
        return Err(StorageError::invalid_path(
            account_id,
            "the account id can't be a relative segment",
        ));
    }
    if account_id.contains('/') || account_id.contains('\\') {
        return Err(StorageError::invalid_path(
            account_id,
            "the account id must be a single path segment",
        ));
    }
    if account_id
        .chars()
        .any(|character| character.is_whitespace() || character.is_control())
    {
        return Err(StorageError::invalid_path(
            account_id,
            "the account id must not contain whitespace or control characters",
        ));
    }
    Ok(())
}

/// Normalize an object path, rejecting the shapes `laravel::storage` rejects.
///
/// Empty segments and `.` segments collapse, so `a//b/./c` becomes `a/b/c`.
///
/// # Errors
///
/// Fails for absolute paths, backslashes, control characters (including NUL),
/// `..` segments, Laravel's reserved `.laravel-storage-` prefix, and — unless
/// `allow_empty` — an empty result.
pub fn normalize_object_path(path: &str, allow_empty: bool) -> StorageResult<String> {
    if path.starts_with('/') || path.contains('\\') || path.chars().any(char::is_control) {
        return Err(StorageError::invalid_path(
            path,
            "storage paths must be relative and contain no control characters or backslashes",
        ));
    }

    let mut parts = Vec::new();
    for part in path.split('/') {
        if part.starts_with(LARAVEL_TEMPORARY_PREFIX) {
            return Err(StorageError::invalid_path(
                path,
                format!("the `{LARAVEL_TEMPORARY_PREFIX}` prefix is reserved for unpublished writes"),
            ));
        }
        match part {
            "" | "." => {}
            ".." => {
                return Err(StorageError::invalid_path(
                    path,
                    "parent traversal is forbidden",
                ));
            }
            _ => parts.push(part),
        }
    }

    if parts.is_empty() && !allow_empty {
        return Err(StorageError::invalid_path(
            path,
            "an object path is required",
        ));
    }

    Ok(parts.join("/"))
}

/// The key prefix a tenant owns, with a trailing slash.
///
/// # Errors
///
/// Fails when `account_id` is not a single path segment.
pub fn tenant_storage_prefix(account_id: &str) -> StorageResult<String> {
    validate_account_segment(account_id)?;
    Ok(format!("{TENANT_STORAGE_ROOT}/{account_id}/"))
}

/// Turn a tenant-relative path into a bucket key under `tenants/{account_id}/`.
///
/// # Errors
///
/// Fails when the account id is not one path segment, or the path is invalid.
pub fn tenant_storage_key(account_id: &str, path: &str) -> StorageResult<String> {
    let prefix = tenant_storage_prefix(account_id)?;
    let normalized = normalize_object_path(path, false)?;
    Ok(format!("{prefix}{normalized}"))
}

/// A stream of object bytes.
pub type ByteStream = Pin<Box<dyn Stream<Item = StorageResult<Bytes>> + Send + 'static>>;

/// What the disk knows about an object.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ObjectMetadata {
    /// The object key within the bucket.
    pub key: String,
    /// The size in bytes.
    pub size: u64,
    /// The stored content type, when the object has one.
    pub content_type: Option<String>,
    /// The modification time, when the service reports one.
    pub updated: Option<IsoDateTime>,
    /// The base64 MD5 the service computed, when present.
    pub md5_hash: Option<String>,
}

/// HTTP method a signed URL authorizes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SignedUrlMethod {
    /// Download (`GET`).
    Get,
    /// Upload (`PUT`).
    Put,
}

/// Options for generating a signed URL.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignedUrlOptions {
    /// HTTP method the URL authorizes.
    pub method: SignedUrlMethod,
    /// Lifetime in seconds, between 1 and [`MAX_SIGNED_URL_SECONDS`].
    pub expires_in_seconds: u64,
    /// Optional content type bound to an upload URL.
    pub content_type: Option<String>,
}

impl SignedUrlOptions {
    /// Build signed URL options, validating the lifetime bounds.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError::ExpirationOutOfRange`] when `expires_in_seconds`
    /// is 0 or exceeds [`MAX_SIGNED_URL_SECONDS`].
    pub fn new(method: SignedUrlMethod, expires_in_seconds: u64) -> StorageResult<Self> {
        if expires_in_seconds == 0 || expires_in_seconds > MAX_SIGNED_URL_SECONDS {
            return Err(StorageError::ExpirationOutOfRange {
                seconds: expires_in_seconds,
            });
        }
        Ok(Self {
            method,
            expires_in_seconds,
            content_type: None,
        })
    }

    /// Bind a content type to the URL.
    #[must_use]
    pub fn with_content_type(mut self, content_type: impl Into<String>) -> Self {
        self.content_type = Some(content_type.into());
        self
    }
}

/// One key a batched delete could not remove.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BatchDeleteFailure {
    /// The object key the backend refused.
    pub key: String,
    /// The backend's error code, when it reports one (S3's `Code`, for example).
    pub code: Option<String>,
    /// The backend's message, truncated for readability.
    pub message: String,
}

impl BatchDeleteFailure {
    /// Build a failure for `key`.
    #[must_use]
    pub fn new(
        key: impl Into<String>,
        code: Option<String>,
        message: impl Into<String>,
    ) -> Self {
        Self {
            key: key.into(),
            code,
            message: message.into(),
        }
    }
}

/// What a batched delete removed and what it refused.
///
/// `deleted` holds the keys the backend reported deleted, in request order;
/// `failures` holds one entry per key the backend refused. A driver without a
/// native batch API reports the same shape by walking single deletes, so
/// callers never have to branch on the backend to learn about partial success.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BatchDeleteResult {
    /// Keys the backend reported deleted.
    pub deleted: Vec<String>,
    /// Keys the backend refused, with its per-key reason.
    pub failures: Vec<BatchDeleteFailure>,
}

impl BatchDeleteResult {
    /// How many keys were deleted.
    #[must_use]
    pub fn deleted_count(&self) -> usize {
        self.deleted.len()
    }

    /// Whether at least one key failed.
    #[must_use]
    pub fn is_partial(&self) -> bool {
        !self.failures.is_empty()
    }

    /// Fold another batch outcome into this one.
    pub fn extend(&mut self, other: Self) {
        self.deleted.extend(other.deleted);
        self.failures.extend(other.failures);
    }

    /// Rewrite every key to be relative to `prefix_root`, dropping foreign keys.
    ///
    /// Mirrors `TenantScopedStorage::list`: a backend that reports a key outside
    /// the tenant prefix can never leak it back to the caller.
    fn into_relative(self, prefix_root: &str) -> Self {
        Self {
            deleted: self
                .deleted
                .into_iter()
                .filter_map(|key| key.strip_prefix(prefix_root).map(ToOwned::to_owned))
                .collect(),
            failures: self
                .failures
                .into_iter()
                .filter_map(|failure| {
                    let key = failure.key.strip_prefix(prefix_root)?.to_owned();
                    Some(BatchDeleteFailure { key, ..failure })
                })
                .collect(),
        }
    }
}

/// The operations a disk needs from an object store.
#[async_trait]
pub trait StorageDriver: Send + Sync + 'static {
    /// Write `body` at `key`, replacing any object there.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError`] when the key is invalid or the write fails.
    async fn put(&self, key: &str, body: Bytes, content_type: Option<&str>) -> StorageResult<()>;

    /// Read an object completely.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError`] when the key is invalid, missing, or unreadable.
    async fn get(&self, key: &str) -> StorageResult<Bytes>;

    /// Read an object as a stream.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError`] when the key is invalid, missing, or unreadable.
    async fn get_stream(&self, key: &str) -> StorageResult<ByteStream>;

    /// Whether an object exists at `key`.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError`] when the lookup fails.
    async fn exists(&self, key: &str) -> StorageResult<bool>;

    /// The object's metadata.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError`] when the key is invalid, missing, or unreachable.
    async fn metadata(&self, key: &str) -> StorageResult<ObjectMetadata>;

    /// Objects whose key starts with `prefix`, sorted by key.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError`] when the key is invalid or the listing fails.
    async fn list(&self, prefix: &str) -> StorageResult<Vec<ObjectMetadata>>;

    /// Delete an object. Deleting a missing object succeeds.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError`] when the key is invalid or the delete fails.
    async fn delete(&self, key: &str) -> StorageResult<()>;

    /// Delete several objects, reporting per-key failures instead of stopping at the first.
    ///
    /// Drivers with a native batch API override this (S3's multi-object delete,
    /// for example). The default walks [`StorageDriver::delete`] in order, so a
    /// driver that can't batch still reports partial success honestly, and a
    /// key that is already gone counts as deleted because `delete` treats a
    /// missing object as success.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError`] when a key is invalid or the batch itself fails.
    /// Per-key refusals come back in [`BatchDeleteResult::failures`].
    async fn delete_many(&self, keys: &[String]) -> StorageResult<BatchDeleteResult> {
        let mut result = BatchDeleteResult::default();
        for key in keys {
            match self.delete(key).await {
                Ok(()) | Err(StorageError::NotFound { .. }) => result.deleted.push(key.clone()),
                Err(error) => result.failures.push(BatchDeleteFailure::new(
                    key.clone(),
                    None,
                    error.to_string(),
                )),
            }
        }
        Ok(result)
    }

    /// The object's size in bytes.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError`] when metadata cannot be read.
    async fn size(&self, key: &str) -> StorageResult<u64> {
        Ok(self.metadata(key).await?.size)
    }

    /// A signed URL for `key`.
    ///
    /// # Errors
    ///
    /// Drivers that can't sign return [`StorageError::Unsupported`].
    async fn signed_url(
        &self,
        _key: &str,
        _options: SignedUrlOptions,
    ) -> StorageResult<String> {
        Err(StorageError::Unsupported(
            "this driver can't generate signed URLs".into(),
        ))
    }
}

/// A disk whose every key lives under `tenants/{account_id}/`.
///
/// The scope is applied on the way in, never parsed out of the caller's path,
/// so a caller can't address another tenant: `../other/key` and
/// `/tenants/other/key` are rejected outright, and a plain `key` can only
/// resolve under this tenant's prefix.
///
/// Every key the caller sees is tenant-relative: `list` drops objects outside
/// the prefix and strips it, and `metadata` strips it too (failing closed with
/// [`StorageError::InvalidPath`] when the driver reports a foreign key), so a
/// key returned by either is always safe to pass back to `get` or `delete`.
#[derive(Clone)]
pub struct TenantScopedStorage<D: StorageDriver> {
    account_id: String,
    driver: D,
}

impl<D: StorageDriver> fmt::Debug for TenantScopedStorage<D> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TenantScopedStorage")
            .field("account_id", &self.account_id)
            .finish_non_exhaustive()
    }
}

impl<D: StorageDriver> TenantScopedStorage<D> {
    /// Wrap `driver` in the scope of `account_id`.
    ///
    /// The `AccountId` newtype guarantees a valid single path segment.
    #[must_use]
    pub fn new(account_id: AccountId, driver: D) -> Self {
        Self {
            account_id: account_id.to_string(),
            driver,
        }
    }

    /// Wrap `driver` in the scope of an arbitrary account segment, validating it.
    ///
    /// # Errors
    ///
    /// Fails when `account_id` can't be a single path segment.
    pub fn from_segment(account_id: impl Into<String>, driver: D) -> StorageResult<Self> {
        let account_id = account_id.into();
        validate_account_segment(&account_id)?;
        Ok(Self { account_id, driver })
    }

    /// The tenant this disk serves.
    #[must_use]
    pub fn account_id(&self) -> &str {
        &self.account_id
    }

    /// The underlying driver, for administrative work that deliberately leaves the scope.
    #[must_use]
    pub fn driver(&self) -> &D {
        &self.driver
    }

    /// The bucket key a tenant-relative path resolves to.
    ///
    /// # Errors
    ///
    /// Fails for every path `laravel::storage` calls invalid.
    pub fn key(&self, path: &str) -> StorageResult<String> {
        tenant_storage_key(&self.account_id, path)
    }
}

#[async_trait]
impl<D: StorageDriver> StorageDriver for TenantScopedStorage<D> {
    async fn put(&self, key: &str, body: Bytes, content_type: Option<&str>) -> StorageResult<()> {
        self.driver.put(&self.key(key)?, body, content_type).await
    }

    async fn get(&self, key: &str) -> StorageResult<Bytes> {
        self.driver.get(&self.key(key)?).await
    }

    async fn get_stream(&self, key: &str) -> StorageResult<ByteStream> {
        self.driver.get_stream(&self.key(key)?).await
    }

    async fn exists(&self, key: &str) -> StorageResult<bool> {
        self.driver.exists(&self.key(key)?).await
    }

    async fn metadata(&self, key: &str) -> StorageResult<ObjectMetadata> {
        let prefix_root = tenant_storage_prefix(&self.account_id)?;
        let mut object = self.driver.metadata(&self.key(key)?).await?;
        // Symmetric with `list`: callers only ever see tenant-relative keys, so
        // the key here is safe to hand back to `get`, `delete`, or `size`. A
        // driver that reports a key outside this tenant's prefix fails closed
        // instead of leaking a foreign key.
        match object.key.strip_prefix(&prefix_root).map(ToOwned::to_owned) {
            Some(relative) => {
                object.key = relative;
                Ok(object)
            }
            None => Err(StorageError::invalid_path(
                object.key,
                format!("the driver returned a key outside `{prefix_root}`"),
            )),
        }
    }

    async fn list(&self, prefix: &str) -> StorageResult<Vec<ObjectMetadata>> {
        let prefix_root = tenant_storage_prefix(&self.account_id)?;
        let normalized = normalize_object_path(prefix, true)?;
        // `list("dir/")` is a directory listing, so the trailing slash is kept:
        // a prefix of `tenants/{id}/dir/` must not match `dir2/file`.
        let scoped = if normalized.is_empty() {
            prefix_root.clone()
        } else if prefix.ends_with('/') {
            format!("{prefix_root}{normalized}/")
        } else {
            format!("{prefix_root}{normalized}")
        };
        // Fail closed: an object outside this tenant's prefix is dropped, never
        // returned with a foreign key.
        Ok(self
            .driver
            .list(&scoped)
            .await?
            .into_iter()
            .filter_map(|mut object| {
                let relative = object.key.strip_prefix(&prefix_root)?.to_owned();
                object.key = relative;
                Some(object)
            })
            .collect())
    }

    async fn delete(&self, key: &str) -> StorageResult<()> {
        self.driver.delete(&self.key(key)?).await
    }

    async fn delete_many(&self, keys: &[String]) -> StorageResult<BatchDeleteResult> {
        let prefix_root = tenant_storage_prefix(&self.account_id)?;
        let scoped = keys
            .iter()
            .map(|key| self.key(key))
            .collect::<StorageResult<Vec<String>>>()?;
        // Fail closed like `list`: a key outside this tenant's prefix is dropped
        // rather than handed back to the caller.
        Ok(self
            .driver
            .delete_many(&scoped)
            .await?
            .into_relative(&prefix_root))
    }

    async fn size(&self, key: &str) -> StorageResult<u64> {
        self.driver.size(&self.key(key)?).await
    }

    async fn signed_url(
        &self,
        key: &str,
        options: SignedUrlOptions,
    ) -> StorageResult<String> {
        self.driver.signed_url(&self.key(key)?, options).await
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::sync::Mutex;

    use super::*;

    #[test]
    fn rejects_traversal_absolute_backslash_control_and_reserved_prefix() {
        for invalid in [
            "../secrets.txt",
            "a/../../b",
            "a/..",
            "/etc/passwd",
            "a\\b",
            "a\0b",
            "a\nb",
            ".laravel-storage-abc",
            "a/.laravel-storage-tmp/file",
            "..",
        ] {
            let error = normalize_object_path(invalid, false).unwrap_err();
            assert!(error.path().is_some(), "{invalid:?} should report its path");
            assert!(error.reason().is_some(), "{invalid:?} should report a reason");
            assert!(!error.is_not_found());
        }
        let error = normalize_object_path("../secrets.txt", false).unwrap_err();
        assert_eq!(error.reason(), Some("parent traversal is forbidden"));
        assert!(matches!(error, StorageError::InvalidPath { .. }));

        let reserved = normalize_object_path(".laravel-storage-x", false).unwrap_err();
        assert!(reserved.reason().unwrap().contains(LARAVEL_TEMPORARY_PREFIX));
    }

    #[test]
    fn collapses_dot_and_empty_segments() {
        assert_eq!(normalize_object_path("a//b/./c", false).unwrap(), "a/b/c");
        assert_eq!(normalize_object_path("a/b/", false).unwrap(), "a/b");
        assert_eq!(normalize_object_path("./a/./b", false).unwrap(), "a/b");

        assert!(normalize_object_path("", false).is_err());
        assert_eq!(normalize_object_path("", true).unwrap(), "");
        assert_eq!(normalize_object_path(".", true).unwrap(), "");
        assert_eq!(normalize_object_path("a//", true).unwrap(), "a");
    }

    #[test]
    fn account_segments_and_tenant_keys() {
        assert!(validate_account_segment("").is_err());
        assert!(validate_account_segment(".").is_err());
        assert!(validate_account_segment("..").is_err());
        assert!(validate_account_segment("a/b").is_err());
        assert!(validate_account_segment("a\\b").is_err());
        assert!(validate_account_segment("a\nb").is_err());
        assert!(validate_account_segment("0192f0c4-7d1a-7c3e-9f1b-2b2d7a1e5c44").is_ok());

        assert_eq!(tenant_storage_prefix("acme").unwrap(), "tenants/acme/");
        assert!(tenant_storage_prefix("../bad").is_err());
        assert_eq!(
            tenant_storage_key("acme", "avatars/bob.png").unwrap(),
            "tenants/acme/avatars/bob.png"
        );
        assert!(tenant_storage_key("acme", "../other/x").is_err());
    }

    #[test]
    fn signed_url_options_bounds() {
        assert_eq!(
            SignedUrlOptions::new(SignedUrlMethod::Get, 0).unwrap_err(),
            StorageError::ExpirationOutOfRange { seconds: 0 }
        );
        let one = SignedUrlOptions::new(SignedUrlMethod::Get, 1).unwrap();
        assert_eq!(one.expires_in_seconds, 1);
        assert_eq!(one.method, SignedUrlMethod::Get);
        let max = SignedUrlOptions::new(SignedUrlMethod::Put, MAX_SIGNED_URL_SECONDS).unwrap();
        assert_eq!(max.expires_in_seconds, 604_800);
        let with_type = max.with_content_type("image/png");
        assert_eq!(with_type.content_type.as_deref(), Some("image/png"));
        assert_eq!(
            SignedUrlOptions::new(SignedUrlMethod::Put, MAX_SIGNED_URL_SECONDS + 1).unwrap_err(),
            StorageError::ExpirationOutOfRange { seconds: 604_801 }
        );
    }

    #[test]
    fn not_found_error_helpers() {
        let error = StorageError::NotFound {
            path: "tenants/acme/a.png".to_owned(),
        };
        assert!(error.is_not_found());
        assert_eq!(error.path(), Some("tenants/acme/a.png"));
        assert_eq!(error.reason(), None);
        assert!(error.to_string().contains("tenants/acme/a.png"));
        assert!(!StorageError::Unsupported("x".to_owned()).is_not_found());
    }

    #[derive(Default)]
    struct MemoryDriver {
        objects: Mutex<HashMap<String, (Bytes, Option<String>)>>,
        injected: Mutex<Option<ObjectMetadata>>,
        injected_metadata: Mutex<Option<ObjectMetadata>>,
    }

    #[async_trait]
    impl StorageDriver for MemoryDriver {
        async fn put(&self, key: &str, body: Bytes, content_type: Option<&str>) -> StorageResult<()> {
            let key = normalize_object_path(key, false)?;
            self.objects
                .lock()
                .unwrap()
                .insert(key, (body, content_type.map(ToOwned::to_owned)));
            Ok(())
        }

        async fn get(&self, key: &str) -> StorageResult<Bytes> {
            let key = normalize_object_path(key, false)?;
            self.objects
                .lock()
                .unwrap()
                .get(&key)
                .map(|(body, _)| body.clone())
                .ok_or_else(|| StorageError::NotFound { path: key })
        }

        async fn get_stream(&self, key: &str) -> StorageResult<ByteStream> {
            let body = self.get(key).await?;
            Ok(Box::pin(futures_util::stream::once(async move { Ok(body) })))
        }

        async fn exists(&self, key: &str) -> StorageResult<bool> {
            let key = normalize_object_path(key, false)?;
            Ok(self.objects.lock().unwrap().contains_key(&key))
        }

        async fn metadata(&self, key: &str) -> StorageResult<ObjectMetadata> {
            if let Some(injected) = self.injected_metadata.lock().unwrap().clone() {
                return Ok(injected);
            }
            let key = normalize_object_path(key, false)?;
            self.objects
                .lock()
                .unwrap()
                .get(&key)
                .map(|(body, content_type)| ObjectMetadata {
                    key: key.clone(),
                    size: body.len() as u64,
                    content_type: content_type.clone(),
                    updated: None,
                    md5_hash: None,
                })
                .ok_or(StorageError::NotFound { path: key })
        }

        async fn list(&self, prefix: &str) -> StorageResult<Vec<ObjectMetadata>> {
            let mut objects: Vec<ObjectMetadata> = self
                .objects
                .lock()
                .unwrap()
                .iter()
                .filter(|(key, _)| key.starts_with(prefix))
                .map(|(key, (body, content_type))| ObjectMetadata {
                    key: key.clone(),
                    size: body.len() as u64,
                    content_type: content_type.clone(),
                    updated: None,
                    md5_hash: None,
                })
                .collect();
            if let Some(injected) = self.injected.lock().unwrap().clone() {
                objects.push(injected);
            }
            objects.sort_by(|left, right| left.key.cmp(&right.key));
            Ok(objects)
        }

        async fn delete(&self, key: &str) -> StorageResult<()> {
            let key = normalize_object_path(key, false)?;
            self.objects.lock().unwrap().remove(&key);
            Ok(())
        }
    }

    #[tokio::test]
    async fn tenant_scoped_storage_isolates_tenants_and_filters_foreign_listing_keys() {
        let alice_id = AccountId::new();
        let bob_id = AccountId::new();
        let alice = TenantScopedStorage::new(alice_id, MemoryDriver::default());
        let bob = TenantScopedStorage::new(bob_id, MemoryDriver::default());

        assert_eq!(alice.account_id(), alice_id.to_string());
        assert_eq!(
            alice.key("avatars/bob.png").unwrap(),
            format!("tenants/{alice_id}/avatars/bob.png")
        );
        assert!(alice.key("../bob/secret").is_err());

        alice
            .put("logo.png", Bytes::from_static(b"alice-logo"), Some("image/png"))
            .await
            .unwrap();
        bob.put("logo.png", Bytes::from_static(b"bob-logo"), None)
            .await
            .unwrap();

        assert_eq!(alice.get("logo.png").await.unwrap(), Bytes::from_static(b"alice-logo"));
        assert_eq!(bob.get("logo.png").await.unwrap(), Bytes::from_static(b"bob-logo"));
        assert!(alice.exists("logo.png").await.unwrap());
        assert!(!alice.exists("missing.png").await.unwrap());
        assert_eq!(alice.size("logo.png").await.unwrap(), 10);
        let logo = alice.metadata("logo.png").await.unwrap();
        assert_eq!(logo.key, "logo.png", "metadata keys are tenant-relative");
        assert_eq!(logo.content_type.as_deref(), Some("image/png"));
        // A tenant-relative key round-trips straight back into `get`.
        assert_eq!(
            alice.get(&logo.key).await.unwrap(),
            Bytes::from_static(b"alice-logo")
        );

        let streamed: Vec<Bytes> = futures_util::StreamExt::collect::<Vec<_>>(
            alice.get_stream("logo.png").await.unwrap(),
        )
        .await
        .into_iter()
        .map(Result::unwrap)
        .collect();
        assert_eq!(streamed, vec![Bytes::from_static(b"alice-logo")]);

        let alice_list = alice.list("").await.unwrap();
        assert_eq!(alice_list.len(), 1);
        assert_eq!(alice_list[0].key, "logo.png");
        assert_eq!(alice_list[0].content_type.as_deref(), Some("image/png"));

        // Simulate a misbehaving driver that returns an object from another tenant.
        *alice.driver().injected.lock().unwrap() = Some(ObjectMetadata {
            key: format!("tenants/{bob_id}/stolen.txt"),
            size: 5,
            content_type: None,
            updated: None,
            md5_hash: None,
        });
        let filtered = alice.list("").await.unwrap();
        assert_eq!(filtered.len(), 1, "foreign key must be dropped: {filtered:?}");
        assert_eq!(filtered[0].key, "logo.png");

        alice.delete("logo.png").await.unwrap();
        assert!(!alice.exists("logo.png").await.unwrap());
        assert!(bob.exists("logo.png").await.unwrap());

        let error = match alice.get_stream("missing").await {
            Ok(_) => panic!("missing object must fail"),
            Err(error) => error,
        };
        assert!(error.is_not_found());
    }

    #[tokio::test]
    async fn tenant_scoped_storage_validates_segments_and_signed_urls() {
        let driver = MemoryDriver::default();
        let scoped = TenantScopedStorage::from_segment("acme", driver).unwrap();
        assert_eq!(scoped.account_id(), "acme");
        assert!(TenantScopedStorage::from_segment("../etc", MemoryDriver::default()).is_err());

        let options = SignedUrlOptions::new(SignedUrlMethod::Get, 60).unwrap();
        let error = scoped.signed_url("a.txt", options).await.unwrap_err();
        assert!(matches!(error, StorageError::Unsupported(_)));
    }

    #[tokio::test]
    async fn tenant_scoped_metadata_rejects_a_foreign_key() {
        let alice_id = AccountId::new();
        let bob_id = AccountId::new();
        let alice = TenantScopedStorage::new(alice_id, MemoryDriver::default());
        alice
            .put("logo.png", Bytes::from_static(b"alice-logo"), None)
            .await
            .unwrap();

        *alice.driver().injected_metadata.lock().unwrap() = Some(ObjectMetadata {
            key: format!("tenants/{bob_id}/stolen.txt"),
            size: 5,
            content_type: None,
            updated: None,
            md5_hash: None,
        });
        let error = alice.metadata("logo.png").await.unwrap_err();
        assert!(matches!(error, StorageError::InvalidPath { .. }), "{error:?}");
        assert!(error.reason().unwrap().contains("outside"), "{error:?}");
        assert!(!error.path().unwrap().is_empty());
    }

    #[tokio::test]
    async fn sibling_tenant_prefixes_never_cross() {
        let driver = MemoryDriver::default();
        // Written outside the scope on purpose: `tenants/acme-2/` shares the
        // `tenants/acme` byte prefix but is a different tenant.
        driver
            .objects
            .lock()
            .unwrap()
            .insert(
                "tenants/acme-2/secret.txt".to_owned(),
                (Bytes::from_static(b"bob-secret"), None),
            );

        let scoped = TenantScopedStorage::from_segment("acme", driver).unwrap();
        scoped
            .put("own.txt", Bytes::from_static(b"alice"), None)
            .await
            .unwrap();

        let listed = scoped.list("").await.unwrap();
        let keys: Vec<&str> = listed.iter().map(|object| object.key.as_str()).collect();
        assert_eq!(keys, vec!["own.txt"], "a sibling tenant must never be listed");
        assert!(!scoped.exists("tenants/acme-2/secret.txt").await.unwrap());
        assert!(scoped.get("secret.txt").await.is_err());
    }

    #[tokio::test]
    async fn list_preserves_a_trailing_slash_in_the_prefix() {
        let scoped = TenantScopedStorage::from_segment("acme", MemoryDriver::default()).unwrap();
        for (key, body) in [
            ("dir/file.txt", b"a"),
            ("dir2/file.txt", b"b"),
            ("dir/nested/deep.txt", b"c"),
            ("other.txt", b"d"),
        ] {
            scoped.put(key, Bytes::from(&body[..]), None).await.unwrap();
        }

        // `list("dir/")` is a directory listing: it must not match `dir2/`.
        let listing = scoped.list("dir/").await.unwrap();
        let keys: Vec<&str> = listing.iter().map(|object| object.key.as_str()).collect();
        assert_eq!(keys, vec!["dir/file.txt", "dir/nested/deep.txt"], "{keys:?}");

        // Without the trailing slash it stays a plain prefix match.
        let prefix = scoped.list("dir").await.unwrap();
        let keys: Vec<&str> = prefix.iter().map(|object| object.key.as_str()).collect();
        assert_eq!(
            keys,
            vec!["dir/file.txt", "dir/nested/deep.txt", "dir2/file.txt"],
            "{keys:?}"
        );

        assert!(scoped.list("dir/missing/").await.unwrap().is_empty());
        assert_eq!(scoped.list("").await.unwrap().len(), 4);
    }

    #[test]
    fn account_segment_rejects_whitespace() {
        for invalid in ["acme corp", " acme", "acme ", "acme\tcorp", "acme.corp\n"] {
            let error = validate_account_segment(invalid).unwrap_err();
            assert!(matches!(error, StorageError::InvalidPath { .. }), "{invalid:?}");
            assert!(
                error.reason().unwrap().contains("whitespace"),
                "{invalid:?}: {error:?}"
            );
        }
        assert!(TenantScopedStorage::from_segment("acme corp", MemoryDriver::default()).is_err());
        assert!(TenantScopedStorage::from_segment("acme", MemoryDriver::default()).is_ok());
    }

    #[tokio::test]
    async fn delete_many_scopes_keys_and_reports_relative_results() {
        let alice_id = AccountId::new();
        let bob_id = AccountId::new();
        let alice = TenantScopedStorage::new(alice_id, MemoryDriver::default());
        let bob = TenantScopedStorage::new(bob_id, MemoryDriver::default());
        for key in ["a.txt", "b.txt", "dir/c.txt"] {
            alice.put(key, Bytes::from_static(b"x"), None).await.unwrap();
        }
        bob.put("b.txt", Bytes::from_static(b"bob"), None).await.unwrap();

        let result = alice
            .delete_many(&["a.txt".to_owned(), "dir/c.txt".to_owned()])
            .await
            .unwrap();
        assert_eq!(result.deleted, vec!["a.txt", "dir/c.txt"], "keys stay tenant-relative");
        assert_eq!(result.deleted_count(), 2);
        assert!(!result.is_partial());

        let remaining: Vec<String> = alice.list("").await.unwrap().into_iter().map(|o| o.key).collect();
        assert_eq!(remaining, vec!["b.txt"]);
        assert!(bob.exists("b.txt").await.unwrap(), "another tenant is untouched");

        // A key outside the scope is rejected before any backend call.
        let error = alice
            .delete_many(&["../bob/b.txt".to_owned()])
            .await
            .unwrap_err();
        assert!(matches!(error, StorageError::InvalidPath { .. }), "{error:?}");
    }

    #[tokio::test]
    async fn default_delete_many_walks_single_deletes_and_counts_missing_keys() {
        let driver = MemoryDriver::default();
        driver
            .put("kept.txt", Bytes::from_static(b"kept"), None)
            .await
            .unwrap();
        let result = driver
            .delete_many(&[
                "kept.txt".to_owned(),
                "already-gone.txt".to_owned(),
            ])
            .await
            .unwrap();
        assert_eq!(result.deleted, vec!["kept.txt", "already-gone.txt"]);
        assert!(result.failures.is_empty(), "{result:?}");
        assert!(!driver.exists("kept.txt").await.unwrap());
    }
}
