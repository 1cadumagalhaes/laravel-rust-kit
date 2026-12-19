//! The object-store contract, and a driver over the GCS JSON API.

use std::{pin::Pin, sync::Arc};

use async_trait::async_trait;
use bytes::Bytes;
use futures_util::{Stream, StreamExt};
use serde::Deserialize;

use crate::auth::AccessTokenSource;
use crate::error::{GcsError, Result};
use crate::path::{normalize_object_path, percent_encode};
use crate::signer::UrlSigner;
use crate::v4::{self, SignedUrlRequest, UrlStyle};

/// A stream of object bytes.
pub type ByteStream = Pin<Box<dyn Stream<Item = Result<Bytes>> + Send + 'static>>;

/// What the disk knows about an object.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ObjectMetadata {
    /// The object key within the bucket.
    pub key: String,
    /// The size in bytes.
    pub size: u64,
    /// The stored content type, when the object has one.
    pub content_type: Option<String>,
    /// The RFC 3339 modification time, as the service reports it.
    pub updated: Option<String>,
    /// The base64 MD5 the service computed, when present.
    pub md5_hash: Option<String>,
}

/// The operations a disk needs from an object store.
///
/// This mirrors the public surface of `laravel::storage::Disk` closely enough that swapping the
/// two in application code is mechanical, but it is a separate trait because
/// `laravel-rust 0.4.0` offers no extension point inside its own `Disk`.
#[async_trait]
pub trait StorageDriver: Send + Sync + 'static {
    /// Writes `body` at `key`, replacing any object there.
    async fn put(&self, key: &str, body: Bytes, content_type: Option<&str>) -> Result<()>;

    /// Reads an object completely.
    async fn get(&self, key: &str) -> Result<Bytes>;

    /// Reads an object as a stream, so large files don't have to fit in memory.
    async fn get_stream(&self, key: &str) -> Result<ByteStream>;

    /// Whether an object exists at `key`.
    async fn exists(&self, key: &str) -> Result<bool>;

    /// The object's metadata.
    async fn metadata(&self, key: &str) -> Result<ObjectMetadata>;

    /// Objects whose key starts with `prefix`, sorted by key.
    async fn list(&self, prefix: &str) -> Result<Vec<ObjectMetadata>>;

    /// Deletes an object. Deleting a missing object succeeds, matching `laravel::storage`.
    async fn delete(&self, key: &str) -> Result<()>;

    /// The object's size in bytes.
    async fn size(&self, key: &str) -> Result<u64> {
        Ok(self.metadata(key).await?.size)
    }

    /// A V4 signed URL for `key`.
    ///
    /// # Errors
    ///
    /// Drivers that can't sign return [`GcsError::Unsupported`].
    async fn signed_url(&self, _key: &str, _request: SignedUrlRequest) -> Result<String> {
        Err(GcsError::Unsupported("this driver can't generate signed URLs".into()))
    }
}

/// How the JSON API authenticates.
#[derive(Clone, Default)]
pub enum GcsAuth {
    /// Send no credentials. This is what `fake-gcs-server` expects.
    #[default]
    Anonymous,
    /// Send a fixed bearer token.
    Bearer(String),
    /// Fetch a bearer token from a source that can refresh it.
    TokenSource(Arc<dyn AccessTokenSource>),
}

impl std::fmt::Debug for GcsAuth {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Anonymous => f.write_str("Anonymous"),
            Self::Bearer(_) => f.write_str("Bearer(..)"),
            Self::TokenSource(_) => f.write_str("TokenSource(..)"),
        }
    }
}

impl GcsAuth {
    async fn token(&self) -> Result<Option<String>> {
        match self {
            Self::Anonymous => Ok(None),
            Self::Bearer(token) => Ok(Some(token.clone())),
            Self::TokenSource(source) => source.access_token().await.map(Some),
        }
    }
}

/// Everything the driver needs to reach a bucket.
#[derive(Clone)]
pub struct GcsConfig {
    /// The bucket name.
    pub bucket: String,
    /// The service base URL, without a trailing slash. Defaults to
    /// `https://storage.googleapis.com`, and accepts an emulator such as
    /// `http://127.0.0.1:14443`.
    pub endpoint: String,
    /// How requests authenticate.
    pub auth: GcsAuth,
    /// The signer used by [`StorageDriver::signed_url`], if the application signs URLs.
    pub signer: Option<Arc<dyn UrlSigner>>,
    /// The URL shape signed URLs use by default. A request can still override it through
    /// [`SignedUrlRequest::with_url_style`].
    pub url_style: UrlStyle,
}

impl std::fmt::Debug for GcsConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GcsConfig")
            .field("bucket", &self.bucket)
            .field("endpoint", &self.endpoint)
            .field("auth", &self.auth)
            .field("signer", &self.signer.as_ref().map(|signer| signer.client_email()))
            .field("url_style", &self.url_style)
            .finish()
    }
}

impl GcsConfig {
    /// A configuration for `bucket` against the public GCS endpoint.
    #[must_use]
    pub fn new(bucket: impl Into<String>) -> Self {
        Self {
            bucket: bucket.into(),
            endpoint: "https://storage.googleapis.com".into(),
            auth: GcsAuth::Anonymous,
            signer: None,
            url_style: UrlStyle::PathStyle,
        }
    }

    /// Sends no credentials, for `fake-gcs-server`.
    #[must_use]
    pub fn anonymous(mut self) -> Self {
        self.auth = GcsAuth::Anonymous;
        self
    }

    /// Sends a fixed bearer token.
    #[must_use]
    pub fn bearer_token(mut self, token: impl Into<String>) -> Self {
        self.auth = GcsAuth::Bearer(token.into());
        self
    }

    /// Reads bearer tokens from `source`.
    #[must_use]
    pub fn token_source(mut self, source: Arc<dyn AccessTokenSource>) -> Self {
        self.auth = GcsAuth::TokenSource(source);
        self
    }

    /// Points the driver at another endpoint, such as an emulator.
    #[must_use]
    pub fn endpoint(mut self, endpoint: impl Into<String>) -> Self {
        self.endpoint = endpoint.into().trim_end_matches('/').to_owned();
        self
    }

    /// Enables [`StorageDriver::signed_url`].
    #[must_use]
    pub fn signer(mut self, signer: Arc<dyn UrlSigner>) -> Self {
        self.signer = Some(signer);
        self
    }

    /// Chooses the URL shape signed URLs use by default; a request's
    /// [`SignedUrlRequest::with_url_style`] overrides it.
    #[must_use]
    pub fn url_style(mut self, url_style: UrlStyle) -> Self {
        self.url_style = url_style;
        self
    }
}

/// A [`StorageDriver`] over the GCS JSON API.
#[derive(Clone)]
pub struct GcsDriver {
    inner: Arc<Inner>,
}

struct Inner {
    config: GcsConfig,
    http: reqwest::Client,
}

impl std::fmt::Debug for GcsDriver {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GcsDriver")
            .field("bucket", &self.inner.config.bucket)
            .field("endpoint", &self.inner.config.endpoint)
            .field("url_style", &self.inner.config.url_style)
            .finish_non_exhaustive()
    }
}

impl GcsDriver {
    /// Builds a driver from `config`.
    ///
    /// # Errors
    ///
    /// Fails when the bucket is empty or the endpoint isn't an absolute URL.
    pub fn new(config: GcsConfig) -> Result<Self> {
        if config.bucket.is_empty() {
            return Err(GcsError::Config("a bucket name is required".into()));
        }
        if !config.endpoint.contains("://") {
            return Err(GcsError::Config(format!(
                "the GCS endpoint `{}` must be an absolute URL",
                config.endpoint
            )));
        }
        Ok(Self {
            inner: Arc::new(Inner { config, http: reqwest::Client::new() }),
        })
    }

    /// The bucket this driver reads and writes.
    #[must_use]
    pub fn bucket(&self) -> &str {
        &self.inner.config.bucket
    }

    /// The endpoint this driver talks to.
    #[must_use]
    pub fn endpoint(&self) -> &str {
        &self.inner.config.endpoint
    }

    /// The config this driver was built from.
    #[must_use]
    pub fn config(&self) -> &GcsConfig {
        &self.inner.config
    }

    fn bucket_path(&self, suffix: &str) -> String {
        format!(
            "{}/storage/v1/b/{}{}",
            self.inner.config.endpoint,
            percent_encode(&self.inner.config.bucket, false),
            suffix
        )
    }

    /// The JSON API object resource URL for `key`.
    fn object_url(&self, key: &str) -> String {
        self.bucket_path(&format!("/o/{}", percent_encode(key, false)))
    }

    async fn send(&self, builder: reqwest::RequestBuilder) -> Result<reqwest::Response> {
        let builder = match self.inner.config.auth.token().await? {
            Some(token) => builder.bearer_auth(token),
            None => builder,
        };
        builder
            .send()
            .await
            .map_err(|error| GcsError::Http { status: 0, message: error.to_string() })
    }

    /// Maps a non-success status onto the driver's errors.
    async fn failure(&self, response: reqwest::Response, key: &str) -> GcsError {
        let status = response.status().as_u16();
        let body = response.text().await.unwrap_or_default();
        if status == 404 {
            return GcsError::NotFound { path: key.to_owned() };
        }
        if status == 401 || status == 403 {
            return GcsError::Unauthorized(body.chars().take(512).collect());
        }
        GcsError::Http { status, message: body.chars().take(512).collect() }
    }
}

#[async_trait]
impl StorageDriver for GcsDriver {
    async fn put(&self, key: &str, body: Bytes, content_type: Option<&str>) -> Result<()> {
        let key = normalize_object_path(key, false)?;
        let url = format!(
            "{}/upload/storage/v1/b/{}/o?uploadType=media&name={}",
            self.inner.config.endpoint,
            percent_encode(&self.inner.config.bucket, false),
            percent_encode(&key, false)
        );
        let response = self
            .send(
                self.inner
                    .http
                    .post(url)
                    .header(
                        reqwest::header::CONTENT_TYPE,
                        content_type.unwrap_or("application/octet-stream"),
                    )
                    .body(body),
            )
            .await?;
        if !response.status().is_success() {
            return Err(self.failure(response, &key).await);
        }
        Ok(())
    }

    async fn get(&self, key: &str) -> Result<Bytes> {
        let key = normalize_object_path(key, false)?;
        let response = self
            .send(self.inner.http.get(format!("{}?alt=media", self.object_url(&key))))
            .await?;
        if !response.status().is_success() {
            return Err(self.failure(response, &key).await);
        }
        response.bytes().await.map_err(|error| GcsError::Http {
            status: 0,
            message: error.to_string(),
        })
    }

    async fn get_stream(&self, key: &str) -> Result<ByteStream> {
        let key = normalize_object_path(key, false)?;
        let response = self
            .send(self.inner.http.get(format!("{}?alt=media", self.object_url(&key))))
            .await?;
        if !response.status().is_success() {
            return Err(self.failure(response, &key).await);
        }
        Ok(Box::pin(response.bytes_stream().map(|chunk| {
            chunk.map_err(|error| GcsError::Http { status: 0, message: error.to_string() })
        })))
    }

    async fn exists(&self, key: &str) -> Result<bool> {
        match self.metadata(key).await {
            Ok(_) => Ok(true),
            Err(GcsError::NotFound { .. }) => Ok(false),
            Err(error) => Err(error),
        }
    }

    async fn metadata(&self, key: &str) -> Result<ObjectMetadata> {
        let key = normalize_object_path(key, false)?;
        let response = self.send(self.inner.http.get(self.object_url(&key))).await?;
        if !response.status().is_success() {
            return Err(self.failure(response, &key).await);
        }
        let object: ObjectResource = response.json().await.map_err(|error| GcsError::Http {
            status: 0,
            message: format!("the object resource isn't JSON: {error}"),
        })?;
        Ok(object.into_metadata())
    }

    async fn list(&self, prefix: &str) -> Result<Vec<ObjectMetadata>> {
        let prefix = normalize_object_path(prefix, true)?;
        let mut objects = Vec::new();
        let mut page_token: Option<String> = None;

        loop {
            let mut url = format!(
                "{}?prefix={}&maxResults=1000&fields=items(name%2Csize%2CcontentType%2Cupdated%2Cmd5Hash)%2CnextPageToken",
                self.bucket_path("/o"),
                percent_encode(&prefix, false)
            );
            if let Some(token) = &page_token {
                url.push_str(&format!("&pageToken={}", percent_encode(token, false)));
            }

            let response = self.send(self.inner.http.get(url)).await?;
            if !response.status().is_success() {
                return Err(self.failure(response, &prefix).await);
            }
            let page: ListPage = response.json().await.map_err(|error| GcsError::Http {
                status: 0,
                message: format!("the object listing isn't JSON: {error}"),
            })?;
            objects.extend(page.items.into_iter().map(ObjectResource::into_metadata));

            match page.next_page_token {
                Some(token) if !token.is_empty() => page_token = Some(token),
                _ => break,
            }
        }

        objects.sort_by(|a, b| a.key.cmp(&b.key));
        Ok(objects)
    }

    async fn delete(&self, key: &str) -> Result<()> {
        let key = normalize_object_path(key, false)?;
        let response = self.send(self.inner.http.delete(self.object_url(&key))).await?;
        if !response.status().is_success() && response.status().as_u16() != 404 {
            return Err(self.failure(response, &key).await);
        }
        Ok(())
    }

    async fn signed_url(&self, key: &str, mut request: SignedUrlRequest) -> Result<String> {
        let Some(signer) = self.inner.config.signer.clone() else {
            return Err(GcsError::Config(
                "set a signer on the driver's config to generate signed URLs".into(),
            ));
        };
        let key = normalize_object_path(key, false)?;
        // The config's `url_style` is the default; an explicit request style wins.
        if request.url_style.is_none() {
            request.url_style = Some(self.inner.config.url_style.clone());
        }
        let prepared = v4::prepare(&*signer, &self.inner.config.bucket, &key, &request)?;
        prepared.sign(&*signer).await
    }
}

#[derive(Debug, Deserialize)]
struct ObjectResource {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    size: Option<serde_json::Value>,
    #[serde(default, rename = "contentType")]
    content_type: Option<String>,
    #[serde(default)]
    updated: Option<String>,
    #[serde(default, rename = "md5Hash")]
    md5_hash: Option<String>,
}

impl ObjectResource {
    fn into_metadata(self) -> ObjectMetadata {
        // The JSON API sends sizes as strings; the XML API and emulators may send numbers.
        let size = match self.size {
            Some(serde_json::Value::String(value)) => value.parse().unwrap_or_default(),
            Some(serde_json::Value::Number(value)) => value.as_u64().unwrap_or_default(),
            _ => 0,
        };
        ObjectMetadata {
            key: self.name.unwrap_or_default(),
            size,
            content_type: self.content_type,
            updated: self.updated,
            md5_hash: self.md5_hash,
        }
    }
}

#[derive(Debug, Deserialize)]
struct ListPage {
    #[serde(default)]
    items: Vec<ObjectResource>,
    #[serde(default, rename = "nextPageToken")]
    next_page_token: Option<String>,
}

#[cfg(test)]
mod tests {
    use chrono::{DateTime, Utc};

    use super::*;

    struct FixedSigner;

    #[async_trait::async_trait]
    impl UrlSigner for FixedSigner {
        fn client_email(&self) -> &str {
            "test@example.iam.gserviceaccount.com"
        }

        async fn sign_string_to_sign(&self, _string_to_sign: &[u8]) -> crate::Result<Vec<u8>> {
            Ok(vec![0xAB; 4])
        }
    }

    fn at() -> DateTime<Utc> {
        DateTime::from_timestamp(1_700_000_000, 0).unwrap()
    }

    #[tokio::test]
    async fn signed_url_uses_config_url_style_unless_the_request_overrides_it() {
        let driver = GcsDriver::new(
            GcsConfig::new("bucket")
                .signer(Arc::new(FixedSigner))
                .url_style(UrlStyle::CustomEndpoint("http://127.0.0.1:14443".into())),
        )
        .unwrap();

        let from_config = driver
            .signed_url("tenants/acme/a.txt", SignedUrlRequest::get(60, at()))
            .await
            .unwrap();
        assert!(
            from_config.starts_with("http://127.0.0.1:14443/bucket/tenants/acme/a.txt?"),
            "GcsConfig::url_style must apply automatically, got {from_config}"
        );

        let overridden = driver
            .signed_url(
                "tenants/acme/a.txt",
                SignedUrlRequest::get(60, at()).with_url_style(UrlStyle::PathStyle),
            )
            .await
            .unwrap();
        assert!(
            overridden.starts_with("https://storage.googleapis.com/bucket/tenants/acme/a.txt?"),
            "an explicit request style must override the config, got {overridden}"
        );
    }
}

/// Delegation so a shared driver can be handed to [`TenantScopedDisk`](crate::TenantScopedDisk).
#[async_trait]
impl<T: StorageDriver + ?Sized> StorageDriver for Arc<T> {
    async fn put(&self, key: &str, body: Bytes, content_type: Option<&str>) -> Result<()> {
        (**self).put(key, body, content_type).await
    }

    async fn get(&self, key: &str) -> Result<Bytes> {
        (**self).get(key).await
    }

    async fn get_stream(&self, key: &str) -> Result<ByteStream> {
        (**self).get_stream(key).await
    }

    async fn exists(&self, key: &str) -> Result<bool> {
        (**self).exists(key).await
    }

    async fn metadata(&self, key: &str) -> Result<ObjectMetadata> {
        (**self).metadata(key).await
    }

    async fn list(&self, prefix: &str) -> Result<Vec<ObjectMetadata>> {
        (**self).list(prefix).await
    }

    async fn delete(&self, key: &str) -> Result<()> {
        (**self).delete(key).await
    }

    async fn size(&self, key: &str) -> Result<u64> {
        (**self).size(key).await
    }

    async fn signed_url(&self, key: &str, request: SignedUrlRequest) -> Result<String> {
        (**self).signed_url(key, request).await
    }
}
