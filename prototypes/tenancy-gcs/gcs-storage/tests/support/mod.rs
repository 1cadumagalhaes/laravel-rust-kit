//! Shared test helpers: an in-memory driver, and the fixture key.
//!
//! Each integration test binary compiles this module whole and uses part of it.
#![allow(dead_code)]

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use bytes::Bytes;
use gcs_storage::driver::{ByteStream, ObjectMetadata, StorageDriver};
use gcs_storage::{GcsError, Result};

/// A throwaway RSA-2048 key. **Not a credential**: it was generated for these tests only and
/// protects nothing. Never reuse it outside this crate.
pub const TEST_KEY_PEM: &str = include_str!("../../tests/fixtures/TEST-ONLY-service-account-key.pem");

/// The fake service account that owns [`TEST_KEY_PEM`].
pub const TEST_EMAIL: &str = "p0d-test@example.iam.gserviceaccount.com";

/// The stored bytes and declared content type of one object.
type StoredObject = (Bytes, Option<String>);

/// Everything the memory driver holds, keyed by object key.
type Objects = BTreeMap<String, StoredObject>;

/// An in-memory [`StorageDriver`] that records keys, for tests that need no network.
#[derive(Debug, Clone, Default)]
pub struct MemoryDriver {
    objects: Arc<Mutex<Objects>>,
}

impl MemoryDriver {
    /// An empty store.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Every key currently stored, in order.
    #[must_use]
    pub fn keys(&self) -> Vec<String> {
        self.objects.lock().unwrap().keys().cloned().collect()
    }
}

#[async_trait]
impl StorageDriver for MemoryDriver {
    async fn put(&self, key: &str, body: Bytes, content_type: Option<&str>) -> Result<()> {
        self.objects
            .lock()
            .unwrap()
            .insert(key.to_owned(), (body, content_type.map(str::to_owned)));
        Ok(())
    }

    async fn get(&self, key: &str) -> Result<Bytes> {
        self.objects
            .lock()
            .unwrap()
            .get(key)
            .map(|(body, _)| body.clone())
            .ok_or_else(|| GcsError::NotFound { path: key.to_owned() })
    }

    async fn get_stream(&self, key: &str) -> Result<ByteStream> {
        let body = self.get(key).await?;
        Ok(Box::pin(futures_util::stream::once(async move { Ok(body) })))
    }

    async fn exists(&self, key: &str) -> Result<bool> {
        Ok(self.objects.lock().unwrap().contains_key(key))
    }

    async fn metadata(&self, key: &str) -> Result<ObjectMetadata> {
        let objects = self.objects.lock().unwrap();
        let (body, content_type) = objects
            .get(key)
            .ok_or_else(|| GcsError::NotFound { path: key.to_owned() })?;
        Ok(ObjectMetadata {
            key: key.to_owned(),
            size: body.len() as u64,
            content_type: content_type.clone(),
            updated: None,
            md5_hash: None,
        })
    }

    async fn list(&self, prefix: &str) -> Result<Vec<ObjectMetadata>> {
        let objects = self.objects.lock().unwrap();
        Ok(objects
            .iter()
            .filter(|(key, _)| key.starts_with(prefix))
            .map(|(key, (body, content_type))| ObjectMetadata {
                key: key.clone(),
                size: body.len() as u64,
                content_type: content_type.clone(),
                updated: None,
                md5_hash: None,
            })
            .collect())
    }

    async fn delete(&self, key: &str) -> Result<()> {
        self.objects.lock().unwrap().remove(key);
        Ok(())
    }
}
