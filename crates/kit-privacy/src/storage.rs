//! Storage wrapper that lets any [`StorageDriver`] back privacy exports.
//!
//! `kit-privacy` never depends on `kit-storage`: it composes with whatever
//! driver the host application binds by erasing it behind an `Arc`.

use std::fmt;
use std::sync::Arc;

use async_trait::async_trait;
use bytes::Bytes;
use kit_core::storage::{
    ByteStream, ObjectMetadata, SignedUrlOptions, StorageDriver, StorageResult,
};

/// A shared, cloneable handle to any storage driver.
///
/// Cloning is cheap and preserves the underlying driver instance, so
/// `TenantScopedStorage::new(account_id, storage.clone())` composes the same
/// object store per tenant.
#[derive(Clone)]
pub struct PrivacyStorage(Arc<dyn StorageDriver>);

impl fmt::Debug for PrivacyStorage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PrivacyStorage")
            .field("driver", &"[dyn StorageDriver]")
            .finish()
    }
}

impl PrivacyStorage {
    /// Wrap a driver in a shared handle.
    #[must_use]
    pub fn new(driver: impl StorageDriver) -> Self {
        Self(Arc::new(driver))
    }

    /// Wrap a driver that is already shared.
    #[must_use]
    pub fn from_arc(driver: Arc<dyn StorageDriver>) -> Self {
        Self(driver)
    }

    /// The shared driver, for administrative work that deliberately leaves the
    /// tenant scope.
    #[must_use]
    pub fn driver(&self) -> &Arc<dyn StorageDriver> {
        &self.0
    }
}

#[async_trait]
impl StorageDriver for PrivacyStorage {
    async fn put(&self, key: &str, body: Bytes, content_type: Option<&str>) -> StorageResult<()> {
        self.0.put(key, body, content_type).await
    }

    async fn get(&self, key: &str) -> StorageResult<Bytes> {
        self.0.get(key).await
    }

    async fn get_stream(&self, key: &str) -> StorageResult<ByteStream> {
        self.0.get_stream(key).await
    }

    async fn exists(&self, key: &str) -> StorageResult<bool> {
        self.0.exists(key).await
    }

    async fn metadata(&self, key: &str) -> StorageResult<ObjectMetadata> {
        self.0.metadata(key).await
    }

    async fn list(&self, prefix: &str) -> StorageResult<Vec<ObjectMetadata>> {
        self.0.list(prefix).await
    }

    async fn delete(&self, key: &str) -> StorageResult<()> {
        self.0.delete(key).await
    }

    async fn size(&self, key: &str) -> StorageResult<u64> {
        self.0.size(key).await
    }

    async fn signed_url(&self, key: &str, options: SignedUrlOptions) -> StorageResult<String> {
        self.0.signed_url(key, options).await
    }
}
