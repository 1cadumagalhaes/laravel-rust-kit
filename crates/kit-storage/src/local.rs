//! Local filesystem storage driver with symlink hardening, atomic writes, and HMAC signed URLs.

use std::fmt;
use std::path::{Path, PathBuf};

use async_trait::async_trait;
use base64::Engine;
use bytes::Bytes;
use hmac::{Hmac, KeyInit, Mac};
use kit_core::i18n::IsoDateTime;
use kit_core::storage::{
    ByteStream, LARAVEL_TEMPORARY_PREFIX, MAX_SIGNED_URL_SECONDS, ObjectMetadata,
    SignedUrlMethod, SignedUrlOptions, StorageDriver, StorageError, StorageResult,
    normalize_object_path,
};
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

use crate::encoding::{percent_decode, percent_encode};

type HmacSha256 = Hmac<Sha256>;

const META_DIR: &str = ".laravel-storage-meta";

/// Configuration for [`LocalStorageDriver`].
#[derive(Clone)]
pub struct LocalStorageConfig {
    /// Root directory on disk. Created on driver construction.
    pub root: PathBuf,
    /// Secret used to sign and verify local `/storage/signed` URLs.
    pub signing_secret: String,
    /// Public base URL prefixed to signed URLs, e.g. `http://localhost:8000`.
    pub base_url: String,
}

impl fmt::Debug for LocalStorageConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LocalStorageConfig")
            .field("root", &self.root)
            .field("signing_secret", &"<redacted>")
            .field("base_url", &self.base_url)
            .finish()
    }
}

impl LocalStorageConfig {
    /// Build a local config.
    #[must_use]
    pub fn new(root: impl Into<PathBuf>, signing_secret: impl Into<String>, base_url: impl Into<String>) -> Self {
        Self {
            root: root.into(),
            signing_secret: signing_secret.into(),
            base_url: base_url.into(),
        }
    }
}

/// A signed local URL request verified by [`LocalStorageDriver`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedLocalSignedRequest {
    /// The normalized object key the signature authorizes.
    pub key: String,
    /// The HTTP method bound in the signature.
    pub method: SignedUrlMethod,
    /// The content type bound in the signature, when present.
    pub content_type: Option<String>,
    /// The user identifier bound at mint time for a signed upload, when present.
    pub uploader: Option<String>,
    /// The expiry instant, in Unix seconds.
    pub expires_at_secs: i64,
}

/// Local filesystem driver.
#[derive(Clone, Debug)]
pub struct LocalStorageDriver {
    config: LocalStorageConfig,
    root: PathBuf,
}

impl LocalStorageDriver {
    /// Create the driver, creating the root directory if needed and canonicalizing it.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError::Io`] when the root cannot be created or canonicalized.
    pub fn new(config: LocalStorageConfig) -> StorageResult<Self> {
        if config.signing_secret.trim().is_empty() {
            return Err(StorageError::Config(
                "local storage signing secret must not be empty".to_owned(),
            ));
        }
        std::fs::create_dir_all(&config.root)
            .map_err(|err| io_error(config.root.display().to_string(), &err))?;
        let root = std::fs::canonicalize(&config.root)
            .map_err(|err| io_error(config.root.display().to_string(), &err))?;
        Ok(Self { config, root })
    }

    /// The driver configuration.
    #[must_use]
    pub fn config(&self) -> &LocalStorageConfig {
        &self.config
    }

    /// Resolve a key to a path under the root, walking every component with `lstat` and rejecting
    /// symlinks. Missing suffixes are allowed: callers that create files create the parents next.
    async fn resolve(&self, key: &str) -> StorageResult<(String, PathBuf)> {
        let normalized = normalize_object_path(key, false)?;
        let mut current = self.root.clone();
        for component in normalized.split('/') {
            current.push(component);
            match tokio::fs::symlink_metadata(&current).await {
                Ok(meta) => {
                    if meta.file_type().is_symlink() {
                        return Err(StorageError::invalid_path(
                            key,
                            "the path traverses a symbolic link",
                        ));
                    }
                }
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => break,
                Err(err) => return Err(io_error(normalized, &err)),
            }
        }
        let path = self.root.join(&normalized);
        Ok((normalized, path))
    }

    /// Create missing parent directories after re-validating each component is not a symlink.
    async fn ensure_parent_dirs(&self, key: &str, normalized: &str) -> StorageResult<()> {
        let mut current = self.root.clone();
        let components: Vec<&str> = normalized.split('/').collect();
        for component in &components[..components.len().saturating_sub(1)] {
            current.push(component);
            match tokio::fs::symlink_metadata(&current).await {
                Ok(meta) => {
                    if meta.file_type().is_symlink() {
                        return Err(StorageError::invalid_path(
                            key,
                            "the path traverses a symbolic link",
                        ));
                    }
                    if !meta.is_dir() {
                        return Err(StorageError::invalid_path(
                            key,
                            "a parent path component is not a directory",
                        ));
                    }
                }
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                    match tokio::fs::create_dir(&current).await {
                        Ok(()) => {}
                        Err(create_err) if create_err.kind() == std::io::ErrorKind::AlreadyExists => {}
                        Err(create_err) => return Err(io_error(normalized, &create_err)),
                    }
                    let meta = tokio::fs::symlink_metadata(&current)
                        .await
                        .map_err(|err| io_error(normalized, &err))?;
                    if meta.file_type().is_symlink() || !meta.is_dir() {
                        return Err(StorageError::invalid_path(
                            key,
                            "a parent path component is not a real directory",
                        ));
                    }
                }
                Err(err) => return Err(io_error(normalized, &err)),
            }
        }
        Ok(())
    }

    fn meta_path(&self, normalized: &str) -> PathBuf {
        let hash = hex::encode(Sha256::digest(normalized.as_bytes()));
        self.root.join(META_DIR).join(hash)
    }

    async fn ensure_meta_dir(&self) -> StorageResult<PathBuf> {
        let dir = self.root.join(META_DIR);
        match tokio::fs::symlink_metadata(&dir).await {
            Ok(meta) => {
                if meta.file_type().is_symlink() || !meta.is_dir() {
                    return Err(StorageError::Config(
                        "local storage metadata directory is not a real directory".to_owned(),
                    ));
                }
            }
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                tokio::fs::create_dir(&dir)
                    .await
                    .map_err(|err| io_error(dir.display().to_string(), &err))?;
            }
            Err(err) => return Err(io_error(dir.display().to_string(), &err)),
        }
        Ok(dir)
    }

    async fn write_content_type(
        &self,
        normalized: &str,
        content_type: Option<&str>,
    ) -> StorageResult<()> {
        let meta_path = self.meta_path(normalized);
        match content_type {
            Some(value) => {
                self.ensure_meta_dir().await?;
                let tmp = self.meta_path(&format!(
                    "{normalized}.tmp-{}",
                    random_hex().await?
                ));
                if let Err(err) = tokio::fs::write(&tmp, value.as_bytes()).await {
                    let _ = tokio::fs::remove_file(&tmp).await;
                    return Err(io_error(normalized, &err));
                }
                if let Err(err) = tokio::fs::rename(&tmp, &meta_path).await {
                    let _ = tokio::fs::remove_file(&tmp).await;
                    return Err(io_error(normalized, &err));
                }
            }
            None => match tokio::fs::remove_file(&meta_path).await {
                Ok(()) => {}
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
                Err(err) => return Err(io_error(normalized, &err)),
            },
        }
        Ok(())
    }

    async fn read_content_type(&self, normalized: &str) -> Option<String> {
        match tokio::fs::read_to_string(self.meta_path(normalized)).await {
            Ok(value) if !value.is_empty() => Some(value),
            _ => None,
        }
    }

    async fn lstat_file(&self, key: &str) -> StorageResult<(String, PathBuf)> {
        let (normalized, path) = self.resolve(key).await?;
        let meta = tokio::fs::symlink_metadata(&path)
            .await
            .map_err(|err| map_not_found_or_io(&normalized, &err))?;
        if meta.file_type().is_symlink() {
            return Err(StorageError::invalid_path(key, "the path is a symbolic link"));
        }
        if !meta.is_file() {
            return Err(StorageError::NotFound {
                path: normalized,
            });
        }
        Ok((normalized, path))
    }

    async fn metadata_for_path(
        &self,
        normalized: &str,
        path: &Path,
        fs_meta: &std::fs::Metadata,
    ) -> StorageResult<ObjectMetadata> {
        let md5 = self.md5_for_path(normalized, path).await?;
        let updated = fs_meta
            .modified()
            .ok()
            .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
            .and_then(|duration| i64::try_from(duration.as_secs()).ok())
            .and_then(|secs| jiff::Timestamp::from_second(secs).ok())
            .map(IsoDateTime::from_timestamp);
        Ok(ObjectMetadata {
            key: normalized.to_owned(),
            size: fs_meta.len(),
            content_type: self.read_content_type(normalized).await,
            updated,
            md5_hash: Some(base64::engine::general_purpose::STANDARD.encode(md5)),
        })
    }

    async fn md5_for_path(&self, normalized: &str, path: &Path) -> StorageResult<[u8; 16]> {
        use md5::Digest as _;
        let mut file = tokio::fs::File::open(path)
            .await
            .map_err(|err| map_not_found_or_io(normalized, &err))?;
        let mut hasher = md5::Md5::new();
        let mut buffer = [0_u8; 64 * 1024];
        loop {
            let read = file
                .read(&mut buffer)
                .await
                .map_err(|err| map_not_found_or_io(normalized, &err))?;
            if read == 0 {
                break;
            }
            hasher.update(&buffer[..read]);
        }
        let digest = hasher.finalize();
        let mut out = [0_u8; 16];
        out.copy_from_slice(&digest);
        Ok(out)
    }

    /// Read the stored content type for an object without hashing its body.
    ///
    /// # Errors
    ///
    /// Fails when the key is invalid, missing, or unreadable.
    pub async fn content_type(&self, key: &str) -> StorageResult<Option<String>> {
        let (normalized, _) = self.lstat_file(key).await?;
        Ok(self.read_content_type(&normalized).await)
    }

    /// Build a signed URL with a deterministic "now" (Unix seconds).
    ///
    /// # Errors
    ///
    /// Fails on invalid key, TTL outside `1..=604_800`, or misconfiguration.
    pub fn sign_at(
        &self,
        key: &str,
        options: &SignedUrlOptions,
        now_secs: i64,
    ) -> StorageResult<String> {
        self.sign_at_binding(key, options, now_secs, None)
    }

    /// Build a signed URL binding an optional uploader identifier into the HMAC.
    ///
    /// # Errors
    ///
    /// Fails on invalid key, TTL outside `1..=604_800`, or misconfiguration.
    pub fn sign_at_binding(
        &self,
        key: &str,
        options: &SignedUrlOptions,
        now_secs: i64,
        uploader: Option<&str>,
    ) -> StorageResult<String> {
        validate_ttl(options.expires_in_seconds)?;
        let normalized = normalize_object_path(key, false)?;
        if normalized.starts_with(META_DIR) {
            return Err(StorageError::invalid_path(key, "internal path is reserved"));
        }
        let base = self.config.base_url.trim_end_matches('/');
        if base.is_empty() {
            return Err(StorageError::Config(
                "local storage base URL must not be empty".to_owned(),
            ));
        }
        let method = match options.method {
            SignedUrlMethod::Get => "GET",
            SignedUrlMethod::Put => "PUT",
        };
        let expires = now_secs
            .checked_add(i64::try_from(options.expires_in_seconds).unwrap_or(i64::MAX))
            .ok_or_else(|| StorageError::Config("signed URL expiry overflow".to_owned()))?;
        let sig = self.signature(
            method,
            &normalized,
            expires,
            options.content_type.as_deref(),
            uploader,
        )?;
        let mut url = format!(
            "{base}/storage/signed?key={}&method={method}&expires={expires}&sig={sig}",
            percent_encode(&normalized, true)
        );
        if let Some(content_type) = options.content_type.as_deref() {
            url.push_str("&content_type=");
            url.push_str(&percent_encode(content_type, false));
        }
        if let Some(uploader) = uploader {
            url.push_str("&uploader=");
            url.push_str(&percent_encode(uploader, false));
        }
        Ok(url)
    }

    /// Verify a signed request with a deterministic "now" (Unix seconds).
    ///
    /// # Errors
    ///
    /// Returns [`StorageError::Unauthorized`] for expired or tampered URLs (including wrong
    /// method or content type) and [`StorageError::InvalidPath`] for malformed parameters.
    pub fn verify_at(
        &self,
        method: &str,
        query: &str,
        content_type: Option<&str>,
        now_secs: i64,
    ) -> StorageResult<VerifiedLocalSignedRequest> {
        let params = parse_query(query)?;
        let key = params
            .get("key")
            .ok_or_else(|| StorageError::invalid_path(query, "missing `key` parameter"))?;
        let normalized = normalize_object_path(key, false)?;
        let signed_method = params
            .get("method")
            .ok_or_else(|| StorageError::invalid_path(query, "missing `method` parameter"))?;
        let requested_method = method.to_ascii_uppercase();
        if !signed_method.eq_ignore_ascii_case(&requested_method) {
            return Err(StorageError::Unauthorized(
                "signed URL method does not match the request".to_owned(),
            ));
        }
        let expires_raw = params
            .get("expires")
            .ok_or_else(|| StorageError::invalid_path(query, "missing `expires` parameter"))?;
        let expires = expires_raw
            .parse::<i64>()
            .map_err(|_| StorageError::invalid_path(expires_raw, "invalid `expires` parameter"))?;
        let provided_sig = params
            .get("sig")
            .ok_or_else(|| StorageError::invalid_path(query, "missing `sig` parameter"))?;
        if !provided_sig
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit())
        {
            return Err(StorageError::Unauthorized("signature is malformed".to_owned()));
        }
        let bound_content_type = params.get("content_type").cloned();
        let bound_uploader = params.get("uploader").cloned();
        let expected = self.signature(
            &requested_method,
            &normalized,
            expires,
            bound_content_type.as_deref(),
            bound_uploader.as_deref(),
        )?;
        let valid: bool = bool::from(
            expected
                .as_bytes()
                .ct_eq(provided_sig.to_ascii_lowercase().as_bytes()),
        );
        if !valid {
            return Err(StorageError::Unauthorized(
                "signed URL signature is invalid".to_owned(),
            ));
        }
        if now_secs >= expires {
            return Err(StorageError::Unauthorized("signed URL has expired".to_owned()));
        }
        if let Some(bound) = bound_content_type.as_deref()
            && content_type.map(str::trim) != Some(bound.trim())
        {
            return Err(StorageError::Unauthorized(
                "signed URL content type does not match the request".to_owned(),
            ));
        }
        let signed_method = match requested_method.as_str() {
            "GET" => SignedUrlMethod::Get,
            "PUT" => SignedUrlMethod::Put,
            other => {
                return Err(StorageError::invalid_path(
                    other,
                    "method must be GET or PUT",
                ));
            }
        };
        Ok(VerifiedLocalSignedRequest {
            key: normalized,
            method: signed_method,
            content_type: bound_content_type,
            uploader: bound_uploader,
            expires_at_secs: expires,
        })
    }

    /// Verify a signed request against the current clock.
    ///
    /// # Errors
    ///
    /// Same as [`Self::verify_at`].
    pub fn verify_signed_url(
        &self,
        method: &str,
        query: &str,
        content_type: Option<&str>,
    ) -> StorageResult<VerifiedLocalSignedRequest> {
        self.verify_at(method, query, content_type, now_secs())
    }

    fn signature(
        &self,
        method: &str,
        key: &str,
        expires: i64,
        content_type: Option<&str>,
        uploader: Option<&str>,
    ) -> StorageResult<String> {
        let mut mac = HmacSha256::new_from_slice(self.config.signing_secret.as_bytes())
            .map_err(|_| StorageError::Config("invalid HMAC key".to_owned()))?;
        let content_type = match content_type {
            None => "0:".to_owned(),
            Some(value) => format!("1:{value}"),
        };
        let uploader = match uploader {
            None => "0:".to_owned(),
            Some(value) => format!("1:{value}"),
        };
        let payload = format!("{method}\n{expires}\n{key}\n{content_type}\n{uploader}");
        mac.update(payload.as_bytes());
        Ok(hex::encode(mac.finalize().into_bytes()))
    }

    async fn walk(
        &self,
        dir: &Path,
        relative_prefix: &str,
        match_prefix: &str,
        out: &mut Vec<ObjectMetadata>,
    ) -> StorageResult<()> {
        let mut entries = match tokio::fs::read_dir(dir).await {
            Ok(entries) => entries,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(err) => return Err(io_error(dir.display().to_string(), &err)),
        };
        while let Some(entry) = entries
            .next_entry()
            .await
            .map_err(|err| io_error(dir.display().to_string(), &err))?
        {
            let name = entry.file_name();
            let Some(name) = name.to_str() else {
                continue;
            };
            if name.starts_with(LARAVEL_TEMPORARY_PREFIX) || name == META_DIR {
                continue;
            }
            let path = entry.path();
            let meta = tokio::fs::symlink_metadata(&path)
                .await
                .map_err(|err| io_error(path.display().to_string(), &err))?;
            if meta.file_type().is_symlink() {
                // Never follow or leak symlinks, including ones escaping the root.
                continue;
            }
            let key = if relative_prefix.is_empty() {
                name.to_owned()
            } else {
                format!("{relative_prefix}/{name}")
            };
            if meta.is_dir() {
                let mut next = relative_prefix.to_owned();
                if !next.is_empty() {
                    next.push('/');
                }
                next.push_str(name);
                Box::pin(self.walk(&path, &next, match_prefix, out)).await?;
            } else if meta.is_file() && key.starts_with(match_prefix) {
                out.push(self.metadata_for_path(&key, &path, &meta).await?);
            }
        }
        Ok(())
    }
}

#[async_trait]
impl StorageDriver for LocalStorageDriver {
    async fn put(&self, key: &str, body: Bytes, content_type: Option<&str>) -> StorageResult<()> {
        let normalized = normalize_object_path(key, false)?;
        let (_, path) = self.resolve(key).await?;
        self.ensure_parent_dirs(key, &normalized).await?;
        let parent = path
            .parent()
            .ok_or_else(|| StorageError::invalid_path(key, "object has no parent directory"))?;
        // Re-check the final component immediately before writing.
        if let Ok(meta) = tokio::fs::symlink_metadata(&path).await {
            if meta.file_type().is_symlink() {
                return Err(StorageError::invalid_path(key, "the path is a symbolic link"));
            }
            if meta.is_dir() {
                return Err(StorageError::invalid_path(key, "the path is a directory"));
            }
        }
        let temp_name = format!("{LARAVEL_TEMPORARY_PREFIX}tmp-{}", random_hex().await?);
        let temp_path = parent.join(temp_name);
        let write_result = async {
            let mut file = tokio::fs::OpenOptions::new()
                .create_new(true)
                .write(true)
                .open(&temp_path)
                .await
                .map_err(|err| io_error(normalized.clone(), &err))?;
            file.write_all(&body)
                .await
                .map_err(|err| io_error(normalized.clone(), &err))?;
            file.flush()
                .await
                .map_err(|err| io_error(normalized.clone(), &err))?;
            file.sync_all()
                .await
                .map_err(|err| io_error(normalized.clone(), &err))?;
            drop(file);
            tokio::fs::rename(&temp_path, &path)
                .await
                .map_err(|err| io_error(normalized.clone(), &err))?;
            self.write_content_type(&normalized, content_type).await
        }
        .await;
        if write_result.is_err() {
            let _ = tokio::fs::remove_file(&temp_path).await;
        }
        write_result
    }

    async fn get(&self, key: &str) -> StorageResult<Bytes> {
        let (normalized, path) = self.lstat_file(key).await?;
        tokio::fs::read(&path)
            .await
            .map(Bytes::from)
            .map_err(|err| map_not_found_or_io(&normalized, &err))
    }

    async fn get_stream(&self, key: &str) -> StorageResult<ByteStream> {
        let (normalized, path) = self.lstat_file(key).await?;
        let file = tokio::fs::File::open(&path)
            .await
            .map_err(|err| map_not_found_or_io(&normalized, &err))?;
        let stream = futures_util::stream::try_unfold(file, move |mut file| {
            let normalized = normalized.clone();
            async move {
                let mut buffer = vec![0_u8; 64 * 1024];
                match file.read(&mut buffer).await {
                    Ok(0) => Ok(None),
                    Ok(read) => {
                        buffer.truncate(read);
                        Ok(Some((Bytes::from(buffer), file)))
                    }
                    Err(err) => Err(io_error(normalized.clone(), &err)),
                }
            }
        });
        Ok(Box::pin(stream))
    }

    async fn exists(&self, key: &str) -> StorageResult<bool> {
        match self.lstat_file(key).await {
            Ok(_) => Ok(true),
            Err(StorageError::NotFound { .. }) => Ok(false),
            Err(err) => Err(err),
        }
    }

    async fn metadata(&self, key: &str) -> StorageResult<ObjectMetadata> {
        let (normalized, path) = self.lstat_file(key).await?;
        let meta = tokio::fs::symlink_metadata(&path)
            .await
            .map_err(|err| map_not_found_or_io(&normalized, &err))?;
        self.metadata_for_path(&normalized, &path, &meta).await
    }

    async fn list(&self, prefix: &str) -> StorageResult<Vec<ObjectMetadata>> {
        let trailing = prefix.ends_with('/');
        let normalized = normalize_object_path(prefix, true)?;
        if normalized.starts_with(META_DIR) {
            return Ok(Vec::new());
        }
        let match_prefix = if normalized.is_empty() {
            String::new()
        } else if trailing {
            format!("{normalized}/")
        } else {
            normalized
        };
        let mut results = Vec::new();
        let dir_rel = match match_prefix.rfind('/') {
            Some(index) => &match_prefix[..index],
            None => "",
        };
        let mut start_dir = self.root.clone();
        let mut valid = true;
        for component in dir_rel.split('/').filter(|part| !part.is_empty()) {
            start_dir.push(component);
            match tokio::fs::symlink_metadata(&start_dir).await {
                Ok(meta) if meta.file_type().is_symlink() || !meta.is_dir() => {
                    valid = false;
                    break;
                }
                Ok(_) => {}
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                    valid = false;
                    break;
                }
                Err(err) => return Err(io_error(start_dir.display().to_string(), &err)),
            }
        }
        if valid {
            self.walk(&start_dir, dir_rel, &match_prefix, &mut results)
                .await?;
        }
        results.sort_by(|left, right| left.key.cmp(&right.key));
        Ok(results)
    }

    async fn delete(&self, key: &str) -> StorageResult<()> {
        let (normalized, path) = self.lstat_file(key).await?;
        tokio::fs::remove_file(&path)
            .await
            .map_err(|err| map_not_found_or_io(&normalized, &err))?;
        let meta_path = self.meta_path(&normalized);
        match tokio::fs::remove_file(&meta_path).await {
            Ok(()) => {}
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
            Err(err) => return Err(io_error(normalized, &err)),
        }
        Ok(())
    }

    async fn size(&self, key: &str) -> StorageResult<u64> {
        let (_, path) = self.lstat_file(key).await?;
        let meta = tokio::fs::symlink_metadata(&path)
            .await
            .map_err(|err| map_not_found_or_io(key, &err))?;
        Ok(meta.len())
    }

    async fn signed_url(&self, key: &str, options: SignedUrlOptions) -> StorageResult<String> {
        self.sign_at(key, &options, now_secs())
    }
}

fn validate_ttl(seconds: u64) -> StorageResult<()> {
    if seconds == 0 || seconds > MAX_SIGNED_URL_SECONDS {
        return Err(StorageError::ExpirationOutOfRange { seconds });
    }
    Ok(())
}

fn parse_query(query: &str) -> StorageResult<std::collections::HashMap<String, String>> {
    let mut params = std::collections::HashMap::new();
    for pair in query.split('&').filter(|pair| !pair.is_empty()) {
        let (raw_key, raw_value) = pair
            .split_once('=')
            .ok_or_else(|| StorageError::invalid_path(pair, "query parameter is malformed"))?;
        let key = percent_decode(raw_key)?;
        let value = percent_decode(raw_value)?;
        if params.insert(key, value).is_some() {
            return Err(StorageError::invalid_path(pair, "duplicate query parameter"));
        }
    }
    Ok(params)
}

fn now_secs() -> i64 {
    jiff::Timestamp::now().as_second()
}

async fn random_hex() -> StorageResult<String> {
    let mut bytes = [0_u8; 16];
    getrandom::fill(&mut bytes)
        .map_err(|err| StorageError::Io(format!("failed to gather randomness: {err}")))?;
    Ok(hex::encode(bytes))
}

fn io_error(path: impl Into<String>, err: &std::io::Error) -> StorageError {
    StorageError::Io(format!("{}: {err}", path.into()))
}

fn map_not_found_or_io(path: &str, err: &std::io::Error) -> StorageError {
    if err.kind() == std::io::ErrorKind::NotFound {
        StorageError::NotFound {
            path: path.to_owned(),
        }
    } else {
        io_error(path, err)
    }
}
