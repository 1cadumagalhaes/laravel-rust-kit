//! S3-compatible storage driver with pure-Rust AWS SigV4 header signing and URL presigning.

use std::collections::{BTreeMap, HashSet};
use std::fmt;
use std::time::Duration;

use async_trait::async_trait;
use bytes::Bytes;
use futures_util::StreamExt;
use hmac::{Hmac, KeyInit, Mac};
use kit_core::i18n::IsoDateTime;
use kit_core::storage::{
    ByteStream, MAX_SIGNED_URL_SECONDS, ObjectMetadata, SignedUrlMethod, SignedUrlOptions,
    StorageDriver, StorageError, StorageResult, normalize_object_path,
};
use reqwest::header::{AUTHORIZATION, CONTENT_TYPE, HOST};
use sha2::{Digest, Sha256};

use crate::encoding::percent_encode;

type HmacSha256 = Hmac<Sha256>;

const EMPTY_SHA256: &str =
    "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
const UNSIGNED_PAYLOAD: &str = "UNSIGNED-PAYLOAD";
const MAX_ERROR_BODY_BYTES: usize = 4 * 1024;

/// Configuration for [`S3StorageDriver`].
#[derive(Clone)]
pub struct S3Config {
    /// Custom S3-compatible endpoint (`https://host[:port]`), for MinIO, R2, Backblaze, etc.
    pub endpoint: Option<String>,
    /// Use path-style addressing (`endpoint/bucket/key`) instead of virtual-hosted style.
    pub path_style: bool,
    /// AWS region used in the signing scope.
    pub region: String,
    /// Bucket name.
    pub bucket: String,
    /// Access key id.
    pub access_key_id: String,
    /// Secret access key.
    pub secret_access_key: String,
    /// Optional STS session token.
    pub session_token: Option<String>,
}

impl fmt::Debug for S3Config {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("S3Config")
            .field("endpoint", &self.endpoint)
            .field("path_style", &self.path_style)
            .field("region", &self.region)
            .field("bucket", &self.bucket)
            .field("access_key_id", &self.access_key_id)
            .field("secret_access_key", &"<redacted>")
            .field(
                "session_token",
                &self.session_token.as_ref().map(|_| "<redacted>"),
            )
            .finish()
    }
}

impl S3Config {
    /// Build an S3 config with the given bucket and credentials.
    pub fn new(
        bucket: impl Into<String>,
        region: impl Into<String>,
        access_key_id: impl Into<String>,
        secret_access_key: impl Into<String>,
    ) -> Self {
        Self {
            endpoint: None,
            path_style: false,
            region: region.into(),
            bucket: bucket.into(),
            access_key_id: access_key_id.into(),
            secret_access_key: secret_access_key.into(),
            session_token: None,
        }
    }

    /// Override the endpoint (custom S3-compatible services).
    #[must_use]
    pub fn with_endpoint(mut self, endpoint: impl Into<String>) -> Self {
        self.endpoint = Some(endpoint.into());
        self
    }

    /// Select path-style addressing.
    #[must_use]
    pub const fn with_path_style(mut self, path_style: bool) -> Self {
        self.path_style = path_style;
        self
    }

    /// Attach an STS session token.
    #[must_use]
    pub fn with_session_token(mut self, token: impl Into<String>) -> Self {
        self.session_token = Some(token.into());
        self
    }

    fn validate(&self) -> StorageResult<()> {
        if self.bucket.trim().is_empty() {
            return Err(StorageError::Config("S3 bucket must not be empty".to_owned()));
        }
        if self.region.trim().is_empty() {
            return Err(StorageError::Config("S3 region must not be empty".to_owned()));
        }
        if self.access_key_id.trim().is_empty() || self.secret_access_key.trim().is_empty() {
            return Err(StorageError::Config(
                "S3 access key id and secret access key are required".to_owned(),
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone)]
struct Target {
    scheme: String,
    host_header: String,
    base_path: String,
}

impl S3Config {
    fn target(&self) -> StorageResult<Target> {
        self.validate()?;
        if let Some(endpoint) = self.endpoint.as_deref() {
            let endpoint = endpoint.trim();
            let (scheme, rest) = endpoint.split_once("://").ok_or_else(|| {
                StorageError::Config(format!("S3 endpoint `{endpoint}` is missing a scheme"))
            })?;
            if scheme.is_empty() {
                return Err(StorageError::Config(format!(
                    "S3 endpoint `{endpoint}` is missing a scheme"
                )));
            }
            let rest = rest.trim_end_matches('/');
            let (authority, raw_suffix) = match rest.split_once('/') {
                Some((authority, suffix)) => (authority, suffix.trim_matches('/')),
                None => (rest, ""),
            };
            if authority.is_empty() {
                return Err(StorageError::Config(format!(
                    "S3 endpoint `{endpoint}` is missing a host"
                )));
            }
            let suffix = if raw_suffix.is_empty() {
                String::new()
            } else {
                format!("/{raw_suffix}")
            };
            if self.path_style {
                Ok(Target {
                    scheme: scheme.to_owned(),
                    host_header: authority.to_owned(),
                    base_path: format!("{suffix}/{}", self.bucket),
                })
            } else {
                Ok(Target {
                    scheme: scheme.to_owned(),
                    host_header: format!("{}.{authority}", self.bucket),
                    base_path: suffix,
                })
            }
        } else {
            let authority = format!("s3.{}.amazonaws.com", self.region);
            if self.path_style {
                Ok(Target {
                    scheme: "https".to_owned(),
                    host_header: authority,
                    base_path: format!("/{}", self.bucket),
                })
            } else {
                Ok(Target {
                    scheme: "https".to_owned(),
                    host_header: format!("{}.{}", self.bucket, authority),
                    base_path: String::new(),
                })
            }
        }
    }

    fn key_path(&self, target: &Target, key: &str) -> String {
        let encoded = percent_encode(key, true);
        if target.base_path.is_empty() {
            format!("/{encoded}")
        } else {
            format!("{}/{encoded}", target.base_path)
        }
    }

    fn bucket_root_path(&self, target: &Target) -> String {
        if target.base_path.is_empty() {
            "/".to_owned()
        } else {
            format!("{}/", target.base_path)
        }
    }
}

/// S3-compatible driver using AWS SigV4.
#[derive(Clone)]
pub struct S3StorageDriver {
    config: S3Config,
    client: reqwest::Client,
}

impl fmt::Debug for S3StorageDriver {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("S3StorageDriver")
            .field("config", &self.config)
            .finish_non_exhaustive()
    }
}

impl S3StorageDriver {
    /// Build a driver from config.
    ///
    /// # Errors
    ///
    /// Fails when config validation fails or the HTTP client cannot be built.
    pub fn new(config: S3Config) -> StorageResult<Self> {
        config.validate()?;
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(30))
            .build()
            .map_err(|err| StorageError::Config(format!("failed to build HTTP client: {err}")))?;
        Ok(Self { config, client })
    }

    /// The configuration.
    #[must_use]
    pub fn config(&self) -> &S3Config {
        &self.config
    }

    /// Build a presigned URL at a deterministic Unix timestamp.
    ///
    /// # Errors
    ///
    /// Fails on invalid key, TTL outside `1..=604_800`, or configuration errors.
    pub fn presign_at(
        &self,
        key: &str,
        options: &SignedUrlOptions,
        now_secs: i64,
    ) -> StorageResult<String> {
        validate_ttl(options.expires_in_seconds)?;
        if options.method == SignedUrlMethod::Get && options.content_type.is_some() {
            return Err(StorageError::Config(
                "a Content-Type is only signed for PUT requests".to_owned(),
            ));
        }
        let key = normalize_object_path(key, false)?;
        let target = self.config.target()?;
        let path = self.config.key_path(&target, &key);
        let (method, payload_hash) = match options.method {
            SignedUrlMethod::Get => ("GET", UNSIGNED_PAYLOAD),
            SignedUrlMethod::Put => ("PUT", UNSIGNED_PAYLOAD),
        };
        let timestamp = timestamp_at(now_secs)?;
        let amz_date = timestamp.strftime("%Y%m%dT%H%M%SZ").to_string();
        let date = timestamp.strftime("%Y%m%d").to_string();
        let scope = format!("{date}/{}/s3/aws4_request", self.config.region);

        let mut query: Vec<(String, String)> = vec![
            ("X-Amz-Algorithm".to_owned(), "AWS4-HMAC-SHA256".to_owned()),
            (
                "X-Amz-Credential".to_owned(),
                format!("{}/{scope}", self.config.access_key_id),
            ),
            ("X-Amz-Date".to_owned(), amz_date.clone()),
            (
                "X-Amz-Expires".to_owned(),
                options.expires_in_seconds.to_string(),
            ),
            ("X-Amz-SignedHeaders".to_owned(), String::new()),
        ];
        if let Some(token) = self.config.session_token.as_deref() {
            query.push(("X-Amz-Security-Token".to_owned(), token.to_owned()));
        }

        let mut headers = BTreeMap::new();
        headers.insert("host".to_owned(), target.host_header.clone());
        // Payload hash is part of the canonical request even though it is not a signed header
        // for presigned URLs.
        let _ = payload_hash;
        if let Some(content_type) = options.content_type.as_deref() {
            headers.insert("content-type".to_owned(), content_type.trim().to_owned());
        }
        let signed_headers = headers
            .keys()
            .map(String::as_str)
            .collect::<Vec<_>>()
            .join(";");
        for entry in &mut query {
            if entry.0 == "X-Amz-SignedHeaders" {
                entry.1 = signed_headers.clone();
            }
        }
        let canonical_query = canonical_query(&query);
        let canonical_headers = headers
            .iter()
            .map(|(name, value)| format!("{name}:{}\n", value.trim()))
            .collect::<String>();
        let canonical_request = format!(
            "{method}\n{path}\n{canonical_query}\n{canonical_headers}\n{signed_headers}\n{payload_hash}"
        );
        let string_to_sign = format!(
            "AWS4-HMAC-SHA256\n{amz_date}\n{scope}\n{}",
            hex::encode(Sha256::digest(canonical_request.as_bytes()))
        );
        let signing_key = signing_key(&self.config.secret_access_key, &date, &self.config.region);
        let signature = hex::encode(hmac_sha256(&signing_key, string_to_sign.as_bytes()));
        Ok(format!(
            "{}://{}{path}?{canonical_query}&X-Amz-Signature={signature}",
            target.scheme, target.host_header
        ))
    }

    /// Build a signed request and send it.
    async fn send(
        &self,
        method: reqwest::Method,
        key: Option<&str>,
        query: &[(String, String)],
        body: Option<Bytes>,
        content_type: Option<&str>,
    ) -> StorageResult<reqwest::Response> {
        let target = self.config.target()?;
        let path = match key {
            Some(key) => self.config.key_path(&target, key),
            None => self.config.bucket_root_path(&target),
        };
        let now = jiff::Timestamp::now();
        let amz_date = now.strftime("%Y%m%dT%H%M%SZ").to_string();
        let date = now.strftime("%Y%m%d").to_string();
        let scope = format!("{date}/{}/s3/aws4_request", self.config.region);

        let payload_hash = match body.as_deref() {
            Some(bytes) => hex::encode(Sha256::digest(bytes)),
            None => EMPTY_SHA256.to_owned(),
        };

        let mut headers = BTreeMap::new();
        headers.insert("host".to_owned(), target.host_header.clone());
        headers.insert("x-amz-content-sha256".to_owned(), payload_hash.clone());
        headers.insert("x-amz-date".to_owned(), amz_date.clone());
        if let Some(token) = self.config.session_token.as_deref() {
            headers.insert("x-amz-security-token".to_owned(), token.to_owned());
        }
        let signed_names: Vec<&str> = headers.keys().map(String::as_str).collect();
        let signed_headers = signed_names.join(";");
        let canonical_headers = headers
            .iter()
            .map(|(name, value)| format!("{name}:{}\n", value.trim()))
            .collect::<String>();
        let canonical_query = canonical_query(query);
        let canonical_request = format!(
            "{}\n{path}\n{canonical_query}\n{canonical_headers}\n{signed_headers}\n{payload_hash}",
            method.as_str()
        );
        let string_to_sign = format!(
            "AWS4-HMAC-SHA256\n{amz_date}\n{scope}\n{}",
            hex::encode(Sha256::digest(canonical_request.as_bytes()))
        );
        let signing_key = signing_key(&self.config.secret_access_key, &date, &self.config.region);
        let signature = hex::encode(hmac_sha256(&signing_key, string_to_sign.as_bytes()));
        let authorization = format!(
            "AWS4-HMAC-SHA256 Credential={}/{scope}, SignedHeaders={signed_headers}, Signature={signature}",
            self.config.access_key_id
        );

        let url = if canonical_query.is_empty() {
            format!("{}://{}{path}", target.scheme, target.host_header)
        } else {
            format!(
                "{}://{}{path}?{canonical_query}",
                target.scheme, target.host_header
            )
        };
        let mut request = self
            .client
            .request(method, url)
            .header(HOST, target.host_header.as_str())
            .header("x-amz-date", amz_date)
            .header("x-amz-content-sha256", payload_hash)
            .header(AUTHORIZATION, authorization);
        if let Some(token) = self.config.session_token.as_deref() {
            request = request.header("x-amz-security-token", token);
        }
        if let Some(content_type) = content_type {
            request = request.header(CONTENT_TYPE, content_type);
        }
        if let Some(body) = body {
            request = request.body(body);
        }
        // Never send a public ACL header: buckets and objects stay private.
        request
            .send()
            .await
            .map_err(|err| StorageError::Io(format!("S3 request failed: {err}")))
    }

    async fn response_bytes(
        response: reqwest::Response,
        path: &str,
    ) -> StorageResult<(reqwest::StatusCode, Bytes)> {
        let status = response.status();
        if !status.is_success() {
            let bytes = read_error_body(response).await;
            return Err(status_error(status.as_u16(), &bytes, path));
        }
        let bytes = response
            .bytes()
            .await
            .map_err(|err| StorageError::Io(format!("failed to read S3 response body: {err}")))?;
        Ok((status, bytes))
    }
}

#[async_trait]
impl StorageDriver for S3StorageDriver {
    async fn put(&self, key: &str, body: Bytes, content_type: Option<&str>) -> StorageResult<()> {
        let normalized = normalize_object_path(key, false)?;
        let response = self
            .send(
                reqwest::Method::PUT,
                Some(&normalized),
                &[],
                Some(body),
                content_type,
            )
            .await?;
        let _ = Self::response_bytes(response, &normalized).await?;
        Ok(())
    }

    async fn get(&self, key: &str) -> StorageResult<Bytes> {
        let normalized = normalize_object_path(key, false)?;
        let response = self
            .send(reqwest::Method::GET, Some(&normalized), &[], None, None)
            .await?;
        let (_, bytes) = Self::response_bytes(response, &normalized).await?;
        Ok(bytes)
    }

    async fn get_stream(&self, key: &str) -> StorageResult<ByteStream> {
        let normalized = normalize_object_path(key, false)?;
        let response = self
            .send(reqwest::Method::GET, Some(&normalized), &[], None, None)
            .await?;
        let status = response.status();
        if !status.is_success() {
            let bytes = read_error_body(response).await;
            return Err(status_error(status.as_u16(), &bytes, &normalized));
        }
        let stream = response.bytes_stream().map(move |chunk| {
            chunk.map_err(|err| StorageError::Io(format!("S3 stream failed: {err}")))
        });
        Ok(Box::pin(stream))
    }

    async fn exists(&self, key: &str) -> StorageResult<bool> {
        let normalized = normalize_object_path(key, false)?;
        let response = self
            .send(reqwest::Method::HEAD, Some(&normalized), &[], None, None)
            .await?;
        let status = response.status().as_u16();
        match status {
            200..=299 => Ok(true),
            404 => Ok(false),
            other => {
                let bytes = read_error_body(response).await;
                Err(status_error(other, &bytes, &normalized))
            }
        }
    }

    async fn metadata(&self, key: &str) -> StorageResult<ObjectMetadata> {
        let normalized = normalize_object_path(key, false)?;
        let response = self
            .send(reqwest::Method::HEAD, Some(&normalized), &[], None, None)
            .await?;
        let status = response.status();
        if !status.is_success() {
            let code = status.as_u16();
            let bytes = read_error_body(response).await;
            return Err(status_error(code, &bytes, &normalized));
        }
        let header = |name: &str| {
            response
                .headers()
                .get(name)
                .and_then(|value| value.to_str().ok())
                .map(str::to_owned)
        };
        let size = header("content-length")
            .and_then(|value| value.parse::<u64>().ok())
            .unwrap_or(0);
        let content_type = header("content-type");
        let md5_hash = header("etag").map(|value| value.trim_matches('"').to_owned());
        let updated = header("last-modified").and_then(|value| parse_http_date(&value));
        Ok(ObjectMetadata {
            key: normalized,
            size,
            content_type,
            updated,
            md5_hash,
        })
    }

    async fn list(&self, prefix: &str) -> StorageResult<Vec<ObjectMetadata>> {
        let trailing = prefix.ends_with('/');
        let normalized = normalize_object_path(prefix, true)?;
        let requested_prefix = if trailing && !normalized.is_empty() {
            format!("{normalized}/")
        } else {
            normalized
        };
        let mut results = Vec::new();
        let mut continuation: Option<String> = None;
        let mut seen_tokens = HashSet::new();
        loop {
            let mut query = vec![
                ("list-type".to_owned(), "2".to_owned()),
                ("prefix".to_owned(), requested_prefix.clone()),
            ];
            if let Some(token) = continuation.as_deref() {
                query.push(("continuation-token".to_owned(), token.to_owned()));
            }
            let response = self
                .send(reqwest::Method::GET, None, &query, None, None)
                .await?;
            let (_, bytes) = Self::response_bytes(response, &requested_prefix).await?;
            let body = String::from_utf8_lossy(&bytes);
            let page = parse_list_objects_v2(&body)?;
            results.extend(page.objects);
            if page.is_truncated {
                match page.next_continuation_token {
                    Some(token) if !token.is_empty() => {
                        if !seen_tokens.insert(token.clone()) {
                            return Err(StorageError::Backend {
                                status: Some(200),
                                message: "S3 pagination token repeated".to_owned(),
                            });
                        }
                        continuation = Some(token);
                    }
                    _ => break,
                }
            } else {
                break;
            }
        }
        results.sort_by(|left, right| left.key.cmp(&right.key));
        Ok(results)
    }

    async fn delete(&self, key: &str) -> StorageResult<()> {
        let normalized = normalize_object_path(key, false)?;
        let response = self
            .send(reqwest::Method::DELETE, Some(&normalized), &[], None, None)
            .await?;
        let status = response.status().as_u16();
        match status {
            200..=299 | 404 => Ok(()),
            other => {
                let bytes = read_error_body(response).await;
                Err(status_error(other, &bytes, &normalized))
            }
        }
    }

    async fn size(&self, key: &str) -> StorageResult<u64> {
        Ok(self.metadata(key).await?.size)
    }

    async fn signed_url(&self, key: &str, options: SignedUrlOptions) -> StorageResult<String> {
        let now = jiff::Timestamp::now().as_second();
        self.presign_at(key, &options, now)
    }
}

fn validate_ttl(seconds: u64) -> StorageResult<()> {
    if seconds == 0 || seconds > MAX_SIGNED_URL_SECONDS {
        return Err(StorageError::ExpirationOutOfRange { seconds });
    }
    Ok(())
}

fn timestamp_at(secs: i64) -> StorageResult<jiff::Timestamp> {
    jiff::Timestamp::from_second(secs)
        .map_err(|err| StorageError::Config(format!("invalid timestamp: {err}")))
}

fn canonical_query(pairs: &[(String, String)]) -> String {
    let mut encoded: Vec<(String, String)> = pairs
        .iter()
        .map(|(key, value)| {
            (
                percent_encode(key, false),
                percent_encode(value, false),
            )
        })
        .collect();
    encoded.sort();
    encoded
        .into_iter()
        .map(|(key, value)| format!("{key}={value}"))
        .collect::<Vec<_>>()
        .join("&")
}

fn hmac_sha256(key: &[u8], data: &[u8]) -> Vec<u8> {
    let mut mac = HmacSha256::new_from_slice(key).expect("HMAC accepts any key size");
    mac.update(data);
    mac.finalize().into_bytes().to_vec()
}

fn signing_key(secret: &str, date: &str, region: &str) -> Vec<u8> {
    let k_date = hmac_sha256(format!("AWS4{secret}").as_bytes(), date.as_bytes());
    let k_region = hmac_sha256(&k_date, region.as_bytes());
    let k_service = hmac_sha256(&k_region, b"s3");
    hmac_sha256(&k_service, b"aws4_request")
}

async fn read_error_body(response: reqwest::Response) -> Bytes {
    let mut stream = response.bytes_stream();
    let mut collected = Vec::new();
    while collected.len() < MAX_ERROR_BODY_BYTES {
        match stream.next().await {
            Some(Ok(chunk)) => {
                let remaining = MAX_ERROR_BODY_BYTES - collected.len();
                collected.extend_from_slice(&chunk[..chunk.len().min(remaining)]);
            }
            _ => break,
        }
    }
    Bytes::from(collected)
}

fn truncate_message(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).chars().take(512).collect()
}

fn status_error(status: u16, body: &[u8], path: &str) -> StorageError {
    match status {
        404 => StorageError::NotFound {
            path: path.to_owned(),
        },
        401 | 403 => StorageError::Unauthorized(truncate_message(body)),
        other => StorageError::Backend {
            status: Some(other),
            message: truncate_message(body),
        },
    }
}

fn parse_http_date(value: &str) -> Option<IsoDateTime> {
    if let Ok(timestamp) = value.parse::<jiff::Timestamp>() {
        return Some(IsoDateTime::from_timestamp(timestamp));
    }
    jiff::fmt::rfc2822::parse(value)
        .ok()
        .map(|time| IsoDateTime::from_timestamp(time.timestamp()))
}

#[derive(Debug, Default)]
struct ListPage {
    objects: Vec<ObjectMetadata>,
    is_truncated: bool,
    next_continuation_token: Option<String>,
}

fn parse_list_objects_v2(body: &str) -> StorageResult<ListPage> {
    if !body.contains("<ListBucketResult") {
        return Err(StorageError::Backend {
            status: Some(200),
            message: "S3 list response is missing ListBucketResult".to_owned(),
        });
    }
    let mut page = ListPage {
        is_truncated: text_of(body, "IsTruncated").is_some_and(|v| v.eq_ignore_ascii_case("true")),
        next_continuation_token: text_of(body, "NextContinuationToken").map(|v| unescape_xml(&v)),
        objects: Vec::new(),
    };
    let contents_marker = "<Contents>";
    let contents_end = "</Contents>";
    let mut remainder = body;
    while let Some(start) = remainder.find(contents_marker) {
        let after = &remainder[start + contents_marker.len()..];
        let Some(end) = after.find(contents_end) else {
            break;
        };
        let block = &after[..end];
        let key = text_of(block, "Key")
            .map(|value| unescape_xml(&value))
            .ok_or_else(|| StorageError::Backend {
                status: Some(200),
                message: "S3 list item is missing Key".to_owned(),
            })?;
        let size = text_of(block, "Size")
            .and_then(|value| value.trim().parse::<u64>().ok())
            .unwrap_or(0);
        let etag = text_of(block, "ETag")
            .map(|value| unescape_xml(&value).trim_matches('"').to_owned());
        let updated = text_of(block, "LastModified")
            .map(|value| unescape_xml(&value))
            .and_then(|value| value.parse::<jiff::Timestamp>().ok())
            .map(IsoDateTime::from_timestamp);
        page.objects.push(ObjectMetadata {
            key,
            size,
            content_type: None,
            updated,
            md5_hash: etag,
        });
        remainder = &after[end + contents_end.len()..];
    }
    Ok(page)
}

fn text_of(body: &str, tag: &str) -> Option<String> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let start = body.find(&open)? + open.len();
    let rest = &body[start..];
    let end = rest.find(&close)?;
    Some(rest[..end].to_owned())
}

fn unescape_xml(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut rest = value;
    while let Some(index) = rest.find('&') {
        out.push_str(&rest[..index]);
        let after = &rest[index..];
        let Some(semi) = after.find(';') else {
            out.push_str(after);
            return out;
        };
        let entity = &after[1..semi];
        match entity {
            "amp" => out.push('&'),
            "lt" => out.push('<'),
            "gt" => out.push('>'),
            "quot" => out.push('"'),
            "apos" => out.push('\''),
            numeric if numeric.starts_with("#x") || numeric.starts_with("#X") => {
                if let Ok(code) = u32::from_str_radix(&numeric[2..], 16)
                    && let Some(ch) = char::from_u32(code)
                {
                    out.push(ch);
                }
            }
            numeric if numeric.starts_with('#') => {
                if let Ok(code) = numeric[1..].parse::<u32>()
                    && let Some(ch) = char::from_u32(code)
                {
                    out.push(ch);
                }
            }
            other => {
                out.push('&');
                out.push_str(other);
                out.push(';');
            }
        }
        rest = &after[semi + 1..];
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xml_entities_are_unescaped() {
        assert_eq!(
            unescape_xml("a &amp; b &lt;c&gt; &quot;d&quot; &#39;e&#x27;"),
            "a & b <c> \"d\" 'e'"
        );
    }

    #[test]
    fn list_response_preserves_trailing_slash_and_entities() {
        let xml = r#"<ListBucketResult>
            <IsTruncated>false</IsTruncated>
            <Contents><Key>dir/a &amp; b/</Key><Size>12</Size><LastModified>2025-01-02T03:04:05Z</LastModified><ETag>&quot;abc&quot;</ETag></Contents>
        </ListBucketResult>"#;
        let page = parse_list_objects_v2(xml).expect("parse");
        assert_eq!(page.objects.len(), 1);
        assert_eq!(page.objects[0].key, "dir/a & b/");
        assert_eq!(page.objects[0].size, 12);
        assert_eq!(page.objects[0].md5_hash.as_deref(), Some("abc"));
    }

    #[test]
    fn debug_redacts_secrets() {
        let config = S3Config::new("bucket", "us-east-1", "AKIA", "super-secret")
            .with_session_token("token-secret");
        let debug = format!("{config:?}");
        assert!(!debug.contains("super-secret"));
        assert!(!debug.contains("token-secret"));
        assert!(debug.contains("<redacted>"));
    }
}
