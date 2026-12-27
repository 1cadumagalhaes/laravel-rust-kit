//! Storage wrapper that lets any [`StorageDriver`] back privacy exports.
//!
//! `kit-privacy` never depends on `kit-storage`: it composes with whatever
//! driver the host application binds by erasing it behind an `Arc`.

use std::fmt;
use std::sync::Arc;

use async_trait::async_trait;
use bytes::Bytes;
use kit_core::storage::{
    BatchDeleteResult, ByteStream, ObjectMetadata, SignedUrlOptions, StorageDriver, StorageResult,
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

    async fn delete_many(&self, keys: &[String]) -> StorageResult<BatchDeleteResult> {
        self.0.delete_many(keys).await
    }

    async fn size(&self, key: &str) -> StorageResult<u64> {
        self.0.size(key).await
    }

    async fn signed_url(&self, key: &str, options: SignedUrlOptions) -> StorageResult<String> {
        self.0.signed_url(key, options).await
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use async_trait::async_trait;
    use kit_core::storage::{
        BatchDeleteFailure, BatchDeleteResult, ByteStream, ObjectMetadata, StorageError,
        TenantScopedStorage,
    };
    use kit_core::tenancy::AccountId;

    use super::*;

    /// A driver that records every batched delete and refuses keys starting with `deny-`.
    #[derive(Default)]
    struct RecordingDriver {
        batches: Mutex<Vec<Vec<String>>>,
    }

    #[async_trait]
    impl StorageDriver for RecordingDriver {
        async fn put(
            &self,
            _key: &str,
            _body: Bytes,
            _content_type: Option<&str>,
        ) -> StorageResult<()> {
            Ok(())
        }

        async fn get(&self, key: &str) -> StorageResult<Bytes> {
            Err(StorageError::NotFound { path: key.to_owned() })
        }

        async fn get_stream(&self, key: &str) -> StorageResult<ByteStream> {
            Err(StorageError::NotFound { path: key.to_owned() })
        }

        async fn exists(&self, _key: &str) -> StorageResult<bool> {
            Ok(false)
        }

        async fn metadata(&self, key: &str) -> StorageResult<ObjectMetadata> {
            Err(StorageError::NotFound { path: key.to_owned() })
        }

        async fn list(&self, _prefix: &str) -> StorageResult<Vec<ObjectMetadata>> {
            Ok(Vec::new())
        }

        async fn delete(&self, _key: &str) -> StorageResult<()> {
            Ok(())
        }

        async fn delete_many(&self, keys: &[String]) -> StorageResult<BatchDeleteResult> {
            self.batches.lock().unwrap().push(keys.to_vec());
            let mut result = BatchDeleteResult::default();
            for key in keys {
                if key.contains("deny-") {
                    result.failures.push(BatchDeleteFailure::new(
                        key.clone(),
                        Some("AccessDenied".to_owned()),
                        "locked".to_owned(),
                    ));
                } else {
                    result.deleted.push(key.clone());
                }
            }
            Ok(result)
        }
    }

    #[tokio::test]
    async fn privacy_storage_forwards_one_batched_delete_and_unwraps_tenant_keys() {
        let driver = std::sync::Arc::new(RecordingDriver::default());
        let privacy = PrivacyStorage::from_arc(driver.clone());

        let direct = privacy
            .delete_many(&["privacy-exports/a.json".to_owned()])
            .await
            .expect("forwarded batch");
        assert_eq!(direct.deleted, vec!["privacy-exports/a.json"]);

        let account = AccountId::new();
        let scoped = TenantScopedStorage::new(account, privacy);
        let result = scoped
            .delete_many(&[
                "privacy-exports/one.json".to_owned(),
                "privacy-exports/deny-two.json".to_owned(),
            ])
            .await
            .expect("scoped batch");

        // One batched call, not one call per key.
        let batches = driver.batches.lock().unwrap().clone();
        assert_eq!(batches.len(), 2, "{batches:?}");
        assert_eq!(
            batches[1],
            vec![
                format!("tenants/{account}/privacy-exports/one.json"),
                format!("tenants/{account}/privacy-exports/deny-two.json"),
            ],
            "keys are scoped on the way in"
        );
        // ...and the reply comes back tenant-relative.
        assert_eq!(result.deleted, vec!["privacy-exports/one.json"]);
        assert_eq!(result.failures.len(), 1);
        assert_eq!(result.failures[0].key, "privacy-exports/deny-two.json");
        assert_eq!(result.failures[0].code.as_deref(), Some("AccessDenied"));
    }
}
