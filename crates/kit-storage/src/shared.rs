//! Shared driver wrapper and driver-kind enumeration.

use std::fmt;
use std::str::FromStr;
use std::sync::Arc;

use async_trait::async_trait;
use bytes::Bytes;
use kit_core::storage::{
    BatchDeleteResult, ByteStream, ObjectMetadata, SignedUrlOptions, StorageDriver, StorageError,
    StorageResult,
};
use serde::{Deserialize, Serialize};

use crate::local::LocalStorageDriver;

/// A cloneable shared handle to any [`StorageDriver].
///
/// Implements [`StorageDriver`] itself so [`kit_core::storage::TenantScopedStorage`] can wrap it
/// without orphan-rule or generic-inference friction.
#[derive(Clone)]
pub struct SharedStorageDriver {
    inner: Arc<dyn StorageDriver>,
    local: Option<LocalStorageDriver>,
}

impl fmt::Debug for SharedStorageDriver {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("SharedStorageDriver").finish_non_exhaustive()
    }
}

impl SharedStorageDriver {
    /// Wrap a concrete driver in a shared handle.
    #[must_use]
    pub fn new<D: StorageDriver>(driver: D) -> Self {
        Self {
            inner: Arc::new(driver),
            local: None,
        }
    }

    /// Wrap a local driver while keeping its signed-URL verifier reachable.
    #[must_use]
    pub fn from_local(driver: LocalStorageDriver) -> Self {
        Self {
            inner: Arc::new(driver.clone()),
            local: Some(driver),
        }
    }

    /// Wrap an existing trait-object handle.
    #[must_use]
    pub fn from_arc(driver: Arc<dyn StorageDriver>) -> Self {
        Self {
            inner: driver,
            local: None,
        }
    }

    /// The underlying trait object.
    #[must_use]
    pub fn inner(&self) -> Arc<dyn StorageDriver> {
        Arc::clone(&self.inner)
    }

    /// The local driver, when this handle wraps one.
    #[must_use]
    pub fn local_driver(&self) -> Option<&LocalStorageDriver> {
        self.local.as_ref()
    }
}

#[async_trait]
impl StorageDriver for SharedStorageDriver {
    async fn put(&self, key: &str, body: Bytes, content_type: Option<&str>) -> StorageResult<()> {
        self.inner.put(key, body, content_type).await
    }

    async fn get(&self, key: &str) -> StorageResult<Bytes> {
        self.inner.get(key).await
    }

    async fn get_stream(&self, key: &str) -> StorageResult<ByteStream> {
        self.inner.get_stream(key).await
    }

    async fn exists(&self, key: &str) -> StorageResult<bool> {
        self.inner.exists(key).await
    }

    async fn metadata(&self, key: &str) -> StorageResult<ObjectMetadata> {
        self.inner.metadata(key).await
    }

    async fn list(&self, prefix: &str) -> StorageResult<Vec<ObjectMetadata>> {
        self.inner.list(prefix).await
    }

    async fn delete(&self, key: &str) -> StorageResult<()> {
        self.inner.delete(key).await
    }

    async fn delete_many(&self, keys: &[String]) -> StorageResult<BatchDeleteResult> {
        self.inner.delete_many(keys).await
    }

    async fn size(&self, key: &str) -> StorageResult<u64> {
        self.inner.size(key).await
    }

    async fn signed_url(
        &self,
        key: &str,
        options: SignedUrlOptions,
    ) -> StorageResult<String> {
        self.inner.signed_url(key, options).await
    }
}

/// Which storage driver backs the application.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StorageDriverKind {
    /// Local filesystem rooted at a configured directory.
    Local,
    /// S3-compatible bucket using AWS SigV4.
    S3,
    /// Google Cloud Storage bucket using JSON API and GCS V4 signed URLs.
    Gcs,
    /// A host-supplied custom driver.
    Custom,
}

impl StorageDriverKind {
    /// The canonical snake_case name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Local => "local",
            Self::S3 => "s3",
            Self::Gcs => "gcs",
            Self::Custom => "custom",
        }
    }
}

impl fmt::Display for StorageDriverKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for StorageDriverKind {
    type Err = StorageError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value.trim().to_ascii_lowercase().as_str() {
            "local" => Ok(Self::Local),
            "s3" => Ok(Self::S3),
            "gcs" => Ok(Self::Gcs),
            "custom" => Ok(Self::Custom),
            other => Err(StorageError::Config(format!(
                "unknown STORAGE_DRIVER `{other}` (expected local, s3, gcs, or custom)"
            ))),
        }
    }
}
