//! Tenant scoping over any [`StorageDriver`].

use async_trait::async_trait;
use bytes::Bytes;

use crate::driver::{ByteStream, ObjectMetadata, StorageDriver};
use crate::error::Result;
use crate::path::{normalize_object_path, tenant_key, tenant_prefix, validate_account_id};
use crate::v4::SignedUrlRequest;

/// A disk whose every key lives under `tenants/{account_id}/`.
///
/// The scope is applied on the way in, never parsed out of the caller's path, so a caller can't
/// address another tenant: `../other/key` and `/tenants/other/key` are rejected outright, and a
/// plain `key` can only resolve under this tenant's prefix.
///
/// ```no_run
/// # async fn example() -> Result<(), gcs_storage::GcsError> {
/// # use gcs_storage::{GcsConfig, GcsDriver, StorageDriver, TenantScopedDisk};
/// # let driver = GcsDriver::new(GcsConfig::new("b"))?;
/// let tenant = TenantScopedDisk::new("acme", driver)?;
/// tenant.put("logo.png", bytes::Bytes::from_static(b"x"), None).await?;
/// assert_eq!(tenant.key("logo.png")?, "tenants/acme/logo.png");
/// # Ok(()) }
/// ```
#[derive(Debug, Clone)]
pub struct TenantScopedDisk<D: StorageDriver> {
    account_id: String,
    driver: D,
}

impl<D: StorageDriver> TenantScopedDisk<D> {
    /// Wraps `driver` in the scope of `account_id`.
    ///
    /// # Errors
    ///
    /// Fails when the account id can't be a single path segment.
    pub fn new(account_id: impl Into<String>, driver: D) -> Result<Self> {
        let account_id = account_id.into();
        validate_account_id(&account_id)?;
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
    pub fn key(&self, path: &str) -> Result<String> {
        tenant_key(&self.account_id, path)
    }
}

#[async_trait]
impl<D: StorageDriver> StorageDriver for TenantScopedDisk<D> {
    async fn put(&self, key: &str, body: Bytes, content_type: Option<&str>) -> Result<()> {
        self.driver.put(&self.key(key)?, body, content_type).await
    }

    async fn get(&self, key: &str) -> Result<Bytes> {
        self.driver.get(&self.key(key)?).await
    }

    async fn get_stream(&self, key: &str) -> Result<ByteStream> {
        self.driver.get_stream(&self.key(key)?).await
    }

    async fn exists(&self, key: &str) -> Result<bool> {
        self.driver.exists(&self.key(key)?).await
    }

    async fn metadata(&self, key: &str) -> Result<ObjectMetadata> {
        self.driver.metadata(&self.key(key)?).await
    }

    async fn list(&self, prefix: &str) -> Result<Vec<ObjectMetadata>> {
        // Listing is scoped too, so the keys come back exactly as the caller would address them.
        let prefix_root = tenant_prefix(&self.account_id);
        let scoped = format!("{prefix_root}{}", normalize_object_path(prefix, true)?);
        // Fail closed: an object outside this tenant's prefix is dropped, never returned with a
        // foreign key.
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

    async fn delete(&self, key: &str) -> Result<()> {
        self.driver.delete(&self.key(key)?).await
    }

    async fn signed_url(&self, key: &str, request: SignedUrlRequest) -> Result<String> {
        self.driver.signed_url(&self.key(key)?, request).await
    }
}
