//! Google Cloud Storage driver over the JSON API plus GCS V4 (`GOOG4-RSA-SHA256`) URL signing.

use std::collections::{BTreeMap, HashSet};
use std::fmt;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use base64::Engine as _;
use bytes::Bytes;
use futures_util::StreamExt;
use kit_core::i18n::IsoDateTime;
use kit_core::storage::{
    ByteStream, MAX_SIGNED_URL_SECONDS, ObjectMetadata, SignedUrlMethod, SignedUrlOptions,
    StorageDriver, StorageError, StorageResult, normalize_object_path,
};
use rsa::pkcs1::DecodeRsaPrivateKey;
use rsa::pkcs8::DecodePrivateKey;
use rsa::{PrivateKey, PublicKey, sha2::Sha256};
use serde::Deserialize;
use sha2::{Digest, Sha256 as RawSha256};

use crate::encoding::percent_encode;

const SERVICE: &str = "storage";
const REGION: &str = "auto";
const TERMINAL: &str = "goog4_request";
const PAYLOAD: &str = "UNSIGNED-PAYLOAD";
const DEFAULT_ENDPOINT: &str = "https://storage.googleapis.com";
const DEFAULT_IAM_BASE_URL: &str = "https://iamcredentials.googleapis.com";
const MAX_ERROR_BODY_BYTES: usize = 4 * 1024;

/// A source of GCS OAuth bearer tokens.
#[async_trait]
pub trait GcsAccessTokenSource: Send + Sync + 'static {
    /// Return a valid access token.
    async fn access_token(&self) -> StorageResult<String>;
}

/// A fixed bearer token source, mainly for emulators and tests.
#[derive(Clone)]
pub struct GcsStaticToken(String);

impl fmt::Debug for GcsStaticToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("GcsStaticToken(<redacted>)")
    }
}

impl GcsStaticToken {
    /// Wrap a fixed token.
    #[must_use]
    pub fn new(token: impl Into<String>) -> Self {
        Self(token.into())
    }
}

#[async_trait]
impl GcsAccessTokenSource for GcsStaticToken {
    async fn access_token(&self) -> StorageResult<String> {
        Ok(self.0.clone())
    }
}

/// How the JSON API authenticates.
#[derive(Clone, Default)]
pub enum GcsAuth {
    /// No credentials (emulators such as fake-gcs-server).
    #[default]
    Anonymous,
    /// A fixed OAuth bearer token.
    Bearer(String),
    /// A token source that can refresh.
    TokenSource(Arc<dyn GcsAccessTokenSource>),
}

impl fmt::Debug for GcsAuth {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Anonymous => f.write_str("Anonymous"),
            Self::Bearer(_) => f.write_str("Bearer(<redacted>)"),
            Self::TokenSource(_) => f.write_str("TokenSource(<redacted>)"),
        }
    }
}

impl GcsAuth {
    async fn token(&self) -> StorageResult<Option<String>> {
        match self {
            Self::Anonymous => Ok(None),
            Self::Bearer(token) => Ok(Some(token.clone())),
            Self::TokenSource(source) => source.access_token().await.map(Some),
        }
    }
}

/// Which URL shape signed URLs use.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum GcsUrlStyle {
    /// `https://storage.googleapis.com/<bucket>/<object>`.
    #[default]
    PathStyle,
    /// `https://<bucket>.storage.googleapis.com/<object>`.
    VirtualHostedStyle,
    /// A custom endpoint (emulator or private endpoint); bucket stays in the path.
    CustomEndpoint(String),
}

impl GcsUrlStyle {
    /// Path style, the default.
    #[must_use]
    pub fn path_style() -> Self {
        Self::PathStyle
    }

    fn scheme_and_host(&self, bucket: &str) -> (String, String) {
        match self {
            Self::PathStyle => ("https".to_owned(), "storage.googleapis.com".to_owned()),
            Self::VirtualHostedStyle => {
                ("https".to_owned(), format!("{bucket}.storage.googleapis.com"))
            }
            Self::CustomEndpoint(endpoint) => {
                let trimmed = endpoint.trim_end_matches('/');
                match trimmed.split_once("://") {
                    Some((scheme, host)) => (scheme.to_owned(), host.to_owned()),
                    None => ("https".to_owned(), trimmed.to_owned()),
                }
            }
        }
    }

    fn canonical_uri(&self, bucket: &str, object: &str) -> String {
        let encoded_object = percent_encode(object, true);
        match self {
            Self::VirtualHostedStyle => format!("/{encoded_object}"),
            Self::PathStyle | Self::CustomEndpoint(_) => {
                if encoded_object.is_empty() {
                    format!("/{bucket}")
                } else {
                    format!("/{bucket}/{encoded_object}")
                }
            }
        }
    }
}

/// Signs a GCS V4 string-to-sign and owns the service account email in the credential.
#[async_trait]
pub trait GcsUrlSigner: Send + Sync + 'static {
    /// The service account email used in `X-Goog-Credential`.
    fn client_email(&self) -> &str;
    /// Sign the string-to-sign bytes with RSA PKCS#1 v1.5 over SHA-256, returning raw bytes.
    async fn sign_string_to_sign(&self, string_to_sign: &[u8]) -> StorageResult<Vec<u8>>;
}

/// Signs with a service-account RSA private key held in the process.
pub struct ServiceAccountRsaSigner {
    email: String,
    key: Arc<PrivateKey>,
}

impl fmt::Debug for ServiceAccountRsaSigner {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ServiceAccountRsaSigner")
            .field("email", &self.email)
            .finish_non_exhaustive()
    }
}

impl ServiceAccountRsaSigner {
    /// Build from a PEM private key, accepting PKCS#8 and PKCS#1.
    ///
    /// # Errors
    ///
    /// Fails when the PEM cannot be parsed as an RSA private key.
    pub fn from_pem(email: impl Into<String>, pem: &str) -> StorageResult<Self> {
        let key = PrivateKey::from_pkcs8_pem(pem)
            .or_else(|_| PrivateKey::from_pkcs1_pem(pem))
            .map_err(|err| {
                StorageError::Config(format!("GCS service account private key is invalid: {err}"))
            })?;
        Ok(Self {
            email: email.into(),
            key: Arc::new(key),
        })
    }

    /// Build from a parsed private key.
    #[must_use]
    pub fn from_key(email: impl Into<String>, key: PrivateKey) -> Self {
        Self {
            email: email.into(),
            key: Arc::new(key),
        }
    }

    /// Build from a service-account JSON document containing `client_email` and `private_key`.
    ///
    /// # Errors
    ///
    /// Fails on malformed JSON, missing fields, or an invalid key.
    pub fn from_service_account_json(json: &str) -> StorageResult<Self> {
        let value: serde_json::Value = serde_json::from_str(json).map_err(|err| {
            StorageError::Config(format!("GCS service account JSON is invalid: {err}"))
        })?;
        let email = value
            .get("client_email")
            .and_then(serde_json::Value::as_str)
            .filter(|email| !email.trim().is_empty())
            .ok_or_else(|| {
                StorageError::Config(
                    "GCS service account JSON is missing `client_email`".to_owned(),
                )
            })?;
        let pem = value
            .get("private_key")
            .and_then(serde_json::Value::as_str)
            .filter(|pem| !pem.trim().is_empty())
            .ok_or_else(|| {
                StorageError::Config(
                    "GCS service account JSON is missing `private_key`".to_owned(),
                )
            })?;
        Self::from_pem(email, pem)
    }

    /// The matching public key, for tests and verification.
    #[must_use]
    pub fn public_key(&self) -> PublicKey {
        self.key.to_public_key()
    }
}

#[async_trait]
impl GcsUrlSigner for ServiceAccountRsaSigner {
    fn client_email(&self) -> &str {
        &self.email
    }

    async fn sign_string_to_sign(&self, string_to_sign: &[u8]) -> StorageResult<Vec<u8>> {
        self.key
            .pkcs1v15_sign::<Sha256>(string_to_sign)
            .map_err(|err| StorageError::Signing(format!("RSA signing failed: {err}")))
    }
}

/// One IAM `signBlob` request.
#[derive(Clone)]
pub struct SignBlobRequest {
    /// Full IAM endpoint URL.
    pub url: String,
    /// OAuth bearer token for the IAM API.
    pub bearer_token: String,
    /// Base64-encoded bytes to sign.
    pub payload_base64: String,
}

impl fmt::Debug for SignBlobRequest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SignBlobRequest")
            .field("url", &self.url)
            .field("bearer_token", &"<redacted>")
            .field("payload_base64", &self.payload_base64)
            .finish()
    }
}

/// Sends `signBlob` calls.
#[async_trait]
pub trait SignBlobTransport: Send + Sync + 'static {
    /// Perform the call and return the base64 `signedBlob` from the response.
    async fn sign_blob(&self, request: SignBlobRequest) -> StorageResult<String>;
}

/// Real reqwest-backed `signBlob` transport.
pub struct ReqwestSignBlobTransport {
    client: reqwest::Client,
}

impl fmt::Debug for ReqwestSignBlobTransport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ReqwestSignBlobTransport").finish_non_exhaustive()
    }
}

impl Default for ReqwestSignBlobTransport {
    fn default() -> Self {
        Self::new()
    }
}

impl ReqwestSignBlobTransport {
    /// Build with a fresh HTTP client.
    #[must_use]
    pub fn new() -> Self {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(30))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());
        Self { client }
    }
}

#[async_trait]
impl SignBlobTransport for ReqwestSignBlobTransport {
    async fn sign_blob(&self, request: SignBlobRequest) -> StorageResult<String> {
        let response = self
            .client
            .post(&request.url)
            .bearer_auth(&request.bearer_token)
            .json(&serde_json::json!({ "payload": request.payload_base64 }))
            .send()
            .await
            .map_err(|err| StorageError::Signing(format!("signBlob call failed: {err}")))?;
        let status = response.status();
        if !status.is_success() {
            let bytes = read_error_body(response).await;
            let body = String::from_utf8_lossy(&bytes);
            let code = status.as_u16();
            let message: String = body.chars().take(512).collect();
            return match code {
                401 | 403 => Err(StorageError::Unauthorized(message)),
                other => Err(StorageError::Backend {
                    status: Some(other),
                    message,
                }),
            };
        }
        let body = response
            .text()
            .await
            .map_err(|err| StorageError::Signing(format!("signBlob body failed: {err}")))?;
        let value: serde_json::Value = serde_json::from_str(&body)
            .map_err(|err| StorageError::Signing(format!("signBlob response is not JSON: {err}")))?;
        value
            .get("signedBlob")
            .and_then(serde_json::Value::as_str)
            .map(str::to_owned)
            .ok_or_else(|| StorageError::Signing("signBlob response has no signedBlob".to_owned()))
    }
}

/// Signs through the IAM Credentials API so no private key is held at rest.
pub struct IamSignBlobSigner {
    email: String,
    base_url: String,
    credentials: Arc<dyn GcsAccessTokenSource>,
    transport: Arc<dyn SignBlobTransport>,
}

impl fmt::Debug for IamSignBlobSigner {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("IamSignBlobSigner")
            .field("email", &self.email)
            .finish_non_exhaustive()
    }
}

impl IamSignBlobSigner {
    /// Build a signer for `email` using `credentials` for the IAM call.
    pub fn new(email: impl Into<String>, credentials: Arc<dyn GcsAccessTokenSource>) -> Self {
        Self {
            email: email.into(),
            base_url: DEFAULT_IAM_BASE_URL.to_owned(),
            credentials,
            transport: Arc::new(ReqwestSignBlobTransport::new()),
        }
    }

    /// Override the IAM API base URL.
    #[must_use]
    pub fn with_base_url(mut self, base_url: impl Into<String>) -> Self {
        self.base_url = base_url.into().trim_end_matches('/').to_owned();
        self
    }

    /// Replace the transport.
    #[must_use]
    pub fn with_transport(mut self, transport: Arc<dyn SignBlobTransport>) -> Self {
        self.transport = transport;
        self
    }

    /// The IAM endpoint this signer calls.
    #[must_use]
    pub fn sign_blob_url(&self) -> String {
        format!(
            "{}/v1/projects/-/serviceAccounts/{}:signBlob",
            self.base_url, self.email
        )
    }
}

#[async_trait]
impl GcsUrlSigner for IamSignBlobSigner {
    fn client_email(&self) -> &str {
        &self.email
    }

    async fn sign_string_to_sign(&self, string_to_sign: &[u8]) -> StorageResult<Vec<u8>> {
        let token = self.credentials.access_token().await?;
        let signed_blob = self
            .transport
            .sign_blob(SignBlobRequest {
                url: self.sign_blob_url(),
                bearer_token: token,
                payload_base64: base64::engine::general_purpose::STANDARD.encode(string_to_sign),
            })
            .await?;
        base64::engine::general_purpose::STANDARD
            .decode(signed_blob.as_bytes())
            .map_err(|err| StorageError::Signing(format!("signedBlob is not base64: {err}")))
    }
}

/// Parameters for a GCS V4 signed URL.
#[derive(Debug, Clone)]
pub struct GcsV4Request {
    /// GET or PUT.
    pub method: SignedUrlMethod,
    /// Lifetime in seconds, `1..=604_800`.
    pub expires_in: u64,
    /// For PUT, the content type bound into the signature.
    pub content_type: Option<String>,
    /// Extra headers to sign.
    pub extra_headers: Vec<(String, String)>,
    /// Extra query parameters.
    pub extra_query: Vec<(String, String)>,
    /// URL shape override; otherwise the driver's configured style is used.
    pub url_style: Option<GcsUrlStyle>,
    /// Request time, deterministic in tests.
    pub timestamp: jiff::Timestamp,
}

impl GcsV4Request {
    /// A GET download request.
    #[must_use]
    pub fn get(expires_in: u64, timestamp: jiff::Timestamp) -> Self {
        Self {
            method: SignedUrlMethod::Get,
            expires_in,
            content_type: None,
            extra_headers: Vec::new(),
            extra_query: Vec::new(),
            url_style: None,
            timestamp,
        }
    }

    /// A PUT upload request binding `content_type`.
    #[must_use]
    pub fn put(
        expires_in: u64,
        content_type: impl Into<String>,
        timestamp: jiff::Timestamp,
    ) -> Self {
        Self {
            method: SignedUrlMethod::Put,
            expires_in,
            content_type: Some(content_type.into()),
            extra_headers: Vec::new(),
            extra_query: Vec::new(),
            url_style: None,
            timestamp,
        }
    }

    /// Choose the URL shape for this request.
    #[must_use]
    pub fn with_url_style(mut self, url_style: GcsUrlStyle) -> Self {
        self.url_style = Some(url_style);
        self
    }

    /// Add a header to sign.
    #[must_use]
    pub fn with_header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.extra_headers.push((name.into(), value.into()));
        self
    }

    /// Add a query parameter.
    #[must_use]
    pub fn with_query_param(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.extra_query.push((name.into(), value.into()));
        self
    }
}

/// A prepared V4 signing request before the signature is attached.
#[derive(Debug, Clone)]
pub struct GcsV4Prepared {
    /// URL with all `X-Goog-*` parameters but without the signature.
    pub unsigned_url: String,
    /// Canonical request bytes as a string.
    pub canonical_request: String,
    /// String-to-sign bytes as a string.
    pub string_to_sign: String,
    /// Header names included in `X-Goog-SignedHeaders`.
    pub signed_headers: Vec<String>,
    /// Query parameters without the signature.
    pub query_params: BTreeMap<String, String>,
}

impl GcsV4Prepared {
    /// Sign and append `X-Goog-Signature`.
    ///
    /// # Errors
    ///
    /// Fails when the signer cannot sign.
    pub async fn sign(self, signer: &dyn GcsUrlSigner) -> StorageResult<String> {
        let signature = signer
            .sign_string_to_sign(self.string_to_sign.as_bytes())
            .await?;
        Ok(format!(
            "{}&X-Goog-Signature={}",
            self.unsigned_url,
            hex::encode(signature)
        ))
    }
}

const RESERVED_QUERY_KEYS: [&str; 6] = [
    "x-goog-algorithm",
    "x-goog-credential",
    "x-goog-date",
    "x-goog-expires",
    "x-goog-signedheaders",
    "x-goog-signature",
];

/// Build the canonical request and string-to-sign for a GCS V4 URL.
///
/// # Errors
///
/// Fails on empty bucket, out-of-range expiry, invalid headers, or reserved query keys.
pub fn prepare_v4_signed_url(
    signer: &dyn GcsUrlSigner,
    bucket: &str,
    object: &str,
    request: &GcsV4Request,
) -> StorageResult<GcsV4Prepared> {
    if bucket.trim().is_empty() {
        return Err(StorageError::Config(
            "a signed URL needs a bucket".to_owned(),
        ));
    }
    let object = normalize_object_path(object, true)?;
    if request.expires_in == 0 || request.expires_in > MAX_SIGNED_URL_SECONDS {
        return Err(StorageError::ExpirationOutOfRange {
            seconds: request.expires_in,
        });
    }
    let request_time = request.timestamp.strftime("%Y%m%dT%H%M%SZ").to_string();
    let datestamp = request.timestamp.strftime("%Y%m%d").to_string();
    let credential_scope = format!("{datestamp}/{REGION}/{SERVICE}/{TERMINAL}");
    let credential = format!("{}/{}", signer.client_email(), credential_scope);

    let url_style = request.url_style.clone().unwrap_or_default();
    let (scheme, host) = url_style.scheme_and_host(bucket);
    // GCS signs the bare host; the URL keeps the port.
    let canonical_host = host_without_port(&host);
    let canonical_uri = url_style.canonical_uri(bucket, &object);

    let mut headers: BTreeMap<String, String> = BTreeMap::new();
    headers.insert("host".to_owned(), canonical_host);
    if let Some(content_type) = request.content_type.as_deref() {
        if request.method != SignedUrlMethod::Put {
            return Err(StorageError::Config(
                "a Content-Type is only signed for PUT requests".to_owned(),
            ));
        }
        headers.insert(
            "content-type".to_owned(),
            canonical_header_value(content_type),
        );
    }
    for (name, value) in &request.extra_headers {
        let name = name.to_ascii_lowercase();
        if name.is_empty() || name.chars().any(|c| c.is_whitespace() || c == ':') {
            return Err(StorageError::Config(format!(
                "`{name}` is not a valid header name"
            )));
        }
        if name == "host" {
            return Err(StorageError::Config(
                "`host` is always signed from the URL".to_owned(),
            ));
        }
        if name == "content-type" && request.content_type.is_some() {
            return Err(StorageError::Config(
                "`content-type` is already set on the request".to_owned(),
            ));
        }
        headers.insert(name, canonical_header_value(value));
    }

    let signed_headers: Vec<String> = headers.keys().cloned().collect();
    let canonical_headers = signed_headers
        .iter()
        .map(|name| format!("{name}:{}\n", headers.get(name).map(String::as_str).unwrap_or("")))
        .collect::<String>();

    let mut query_params: BTreeMap<String, String> = BTreeMap::new();
    query_params.insert("X-Goog-Algorithm".to_owned(), "GOOG4-RSA-SHA256".to_owned());
    query_params.insert("X-Goog-Credential".to_owned(), credential);
    query_params.insert("X-Goog-Date".to_owned(), request_time.clone());
    query_params.insert(
        "X-Goog-Expires".to_owned(),
        request.expires_in.to_string(),
    );
    query_params.insert(
        "X-Goog-SignedHeaders".to_owned(),
        signed_headers.join(";"),
    );
    for (name, value) in &request.extra_query {
        let lowered = name.to_ascii_lowercase();
        if RESERVED_QUERY_KEYS.contains(&lowered.as_str()) {
            return Err(StorageError::Config(format!(
                "`{name}` is a reserved X-Goog parameter"
            )));
        }
        query_params.insert(name.clone(), value.clone());
    }

    let canonical_query = canonical_query_string(&query_params);
    let payload = headers
        .get("x-goog-content-sha256")
        .map_or(PAYLOAD, String::as_str);
    let method = match request.method {
        SignedUrlMethod::Get => "GET",
        SignedUrlMethod::Put => "PUT",
    };
    let canonical_request = format!(
        "{method}\n{canonical_uri}\n{canonical_query}\n{canonical_headers}\n{}\n{payload}",
        signed_headers.join(";")
    );
    let digest = RawSha256::digest(canonical_request.as_bytes());
    let string_to_sign = format!(
        "GOOG4-RSA-SHA256\n{request_time}\n{credential_scope}\n{}",
        hex::encode(digest)
    );
    let unsigned_url = format!("{scheme}://{host}{canonical_uri}?{canonical_query}");
    Ok(GcsV4Prepared {
        unsigned_url,
        canonical_request,
        string_to_sign,
        signed_headers,
        query_params,
    })
}

fn canonical_query_string(params: &BTreeMap<String, String>) -> String {
    let mut pairs: Vec<(String, String)> = params
        .iter()
        .map(|(name, value)| (percent_encode(name, false), percent_encode(value, false)))
        .collect();
    pairs.sort();
    pairs
        .into_iter()
        .map(|(name, value)| format!("{name}={value}"))
        .collect::<Vec<_>>()
        .join("&")
}

fn host_without_port(host: &str) -> String {
    match host.rsplit_once(':') {
        Some((name, port)) if !port.is_empty() && port.chars().all(|c| c.is_ascii_digit()) => {
            name.to_owned()
        }
        _ => host.to_owned(),
    }
}

fn canonical_header_value(value: &str) -> String {
    value.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Configuration for [`GcsStorageDriver`].
#[derive(Clone)]
pub struct GcsConfig {
    /// Bucket name.
    pub bucket: String,
    /// JSON API base URL without trailing slash.
    pub endpoint: String,
    /// Authentication mode.
    pub auth: GcsAuth,
    /// Optional URL signer.
    pub signer: Option<Arc<dyn GcsUrlSigner>>,
    /// Default URL shape for signed URLs.
    pub url_style: GcsUrlStyle,
}

impl fmt::Debug for GcsConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("GcsConfig")
            .field("bucket", &self.bucket)
            .field("endpoint", &self.endpoint)
            .field("auth", &self.auth)
            .field(
                "signer",
                &self.signer.as_ref().map(|signer| signer.client_email()),
            )
            .field("url_style", &self.url_style)
            .finish()
    }
}

impl GcsConfig {
    /// Config for `bucket` against public GCS.
    #[must_use]
    pub fn new(bucket: impl Into<String>) -> Self {
        Self {
            bucket: bucket.into(),
            endpoint: DEFAULT_ENDPOINT.to_owned(),
            auth: GcsAuth::Anonymous,
            signer: None,
            url_style: GcsUrlStyle::PathStyle,
        }
    }

    /// Use anonymous requests.
    #[must_use]
    pub fn anonymous(mut self) -> Self {
        self.auth = GcsAuth::Anonymous;
        self
    }

    /// Use a fixed bearer token.
    #[must_use]
    pub fn bearer_token(mut self, token: impl Into<String>) -> Self {
        self.auth = GcsAuth::Bearer(token.into());
        self
    }

    /// Use a bearer token source.
    #[must_use]
    pub fn token_source(mut self, source: Arc<dyn GcsAccessTokenSource>) -> Self {
        self.auth = GcsAuth::TokenSource(source);
        self
    }

    /// Override the JSON API endpoint.
    #[must_use]
    pub fn endpoint(mut self, endpoint: impl Into<String>) -> Self {
        self.endpoint = endpoint.into().trim_end_matches('/').to_owned();
        self
    }

    /// Enable signed URLs with `signer`.
    #[must_use]
    pub fn signer(mut self, signer: Arc<dyn GcsUrlSigner>) -> Self {
        self.signer = Some(signer);
        self
    }

    /// Set the default signed URL style.
    #[must_use]
    pub fn url_style(mut self, url_style: GcsUrlStyle) -> Self {
        self.url_style = url_style;
        self
    }
}

/// Driver over the GCS JSON API.
#[derive(Clone, Debug)]
pub struct GcsStorageDriver {
    config: GcsConfig,
    client: reqwest::Client,
}

impl GcsStorageDriver {
    /// Build a driver from config.
    ///
    /// # Errors
    ///
    /// Fails on an empty bucket, invalid endpoint, or HTTP client build failure.
    pub fn new(config: GcsConfig) -> StorageResult<Self> {
        if config.bucket.trim().is_empty() {
            return Err(StorageError::Config("a bucket name is required".to_owned()));
        }
        if !config.endpoint.contains("://") {
            return Err(StorageError::Config(format!(
                "the GCS endpoint `{}` must be an absolute URL",
                config.endpoint
            )));
        }
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(30))
            .build()
            .map_err(|err| StorageError::Config(format!("failed to build HTTP client: {err}")))?;
        Ok(Self { config, client })
    }

    /// The configuration.
    #[must_use]
    pub fn config(&self) -> &GcsConfig {
        &self.config
    }

    fn bucket_path(&self, suffix: &str) -> String {
        format!(
            "{}/storage/v1/b/{}{}",
            self.config.endpoint,
            percent_encode(&self.config.bucket, false),
            suffix
        )
    }

    fn object_url(&self, key: &str) -> String {
        self.bucket_path(&format!("/o/{}", percent_encode(key, false)))
    }

    async fn send(&self, builder: reqwest::RequestBuilder) -> StorageResult<reqwest::Response> {
        let builder = match self.config.auth.token().await? {
            Some(token) => builder.bearer_auth(token),
            None => builder,
        };
        builder.send().await.map_err(|err| {
            StorageError::Io(format!("GCS request failed: {err}"))
        })
    }

    async fn failure(&self, response: reqwest::Response, key: &str) -> StorageError {
        let status = response.status().as_u16();
        let bytes = read_error_body(response).await;
        let message: String = String::from_utf8_lossy(&bytes).chars().take(512).collect();
        match status {
            404 => StorageError::NotFound {
                path: key.to_owned(),
            },
            401 | 403 => StorageError::Unauthorized(message),
            other => StorageError::Backend {
                status: Some(other),
                message,
            },
        }
    }
}

#[async_trait]
impl StorageDriver for GcsStorageDriver {
    async fn put(&self, key: &str, body: Bytes, content_type: Option<&str>) -> StorageResult<()> {
        let key = normalize_object_path(key, false)?;
        let url = format!(
            "{}/upload/storage/v1/b/{}/o?uploadType=media&name={}",
            self.config.endpoint,
            percent_encode(&self.config.bucket, false),
            percent_encode(&key, false)
        );
        let response = self
            .send(
                self.client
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

    async fn get(&self, key: &str) -> StorageResult<Bytes> {
        let key = normalize_object_path(key, false)?;
        let response = self
            .send(
                self.client
                    .get(format!("{}?alt=media", self.object_url(&key))),
            )
            .await?;
        if !response.status().is_success() {
            return Err(self.failure(response, &key).await);
        }
        response
            .bytes()
            .await
            .map_err(|err| StorageError::Io(format!("failed to read GCS body: {err}")))
    }

    async fn get_stream(&self, key: &str) -> StorageResult<ByteStream> {
        let key = normalize_object_path(key, false)?;
        let response = self
            .send(
                self.client
                    .get(format!("{}?alt=media", self.object_url(&key))),
            )
            .await?;
        if !response.status().is_success() {
            return Err(self.failure(response, &key).await);
        }
        Ok(Box::pin(response.bytes_stream().map(|chunk| {
            chunk.map_err(|err| StorageError::Io(format!("GCS stream failed: {err}")))
        })))
    }

    async fn exists(&self, key: &str) -> StorageResult<bool> {
        match self.metadata(key).await {
            Ok(_) => Ok(true),
            Err(StorageError::NotFound { .. }) => Ok(false),
            Err(err) => Err(err),
        }
    }

    async fn metadata(&self, key: &str) -> StorageResult<ObjectMetadata> {
        let key = normalize_object_path(key, false)?;
        let response = self
            .send(self.client.get(self.object_url(&key)))
            .await?;
        if !response.status().is_success() {
            return Err(self.failure(response, &key).await);
        }
        let object: ObjectResource = response.json().await.map_err(|err| StorageError::Backend {
            status: None,
            message: format!("GCS object resource is not JSON: {err}"),
        })?;
        Ok(object.into_metadata())
    }

    async fn list(&self, prefix: &str) -> StorageResult<Vec<ObjectMetadata>> {
        let trailing = prefix.ends_with('/');
        let normalized = normalize_object_path(prefix, true)?;
        let prefix = if trailing && !normalized.is_empty() {
            format!("{normalized}/")
        } else {
            normalized
        };
        let mut objects = Vec::new();
        let mut page_token: Option<String> = None;
        let mut seen_tokens = HashSet::new();
        loop {
            let mut url = format!(
                "{}?prefix={}&maxResults=1000&fields=items(name%2Csize%2CcontentType%2Cupdated%2Cmd5Hash)%2CnextPageToken",
                self.bucket_path("/o"),
                percent_encode(&prefix, false)
            );
            if let Some(token) = page_token.as_deref() {
                url.push_str(&format!("&pageToken={}", percent_encode(token, false)));
            }
            let response = self.send(self.client.get(url)).await?;
            if !response.status().is_success() {
                return Err(self.failure(response, &prefix).await);
            }
            let page: ListPage = response.json().await.map_err(|err| StorageError::Backend {
                status: None,
                message: format!("GCS object listing is not JSON: {err}"),
            })?;
            objects.extend(page.items.into_iter().map(ObjectResource::into_metadata));
            match page.next_page_token {
                Some(token) if !token.is_empty() => {
                    if !seen_tokens.insert(token.clone()) {
                        return Err(StorageError::Backend {
                            status: Some(200),
                            message: "GCS pagination token repeated".to_owned(),
                        });
                    }
                    page_token = Some(token);
                }
                _ => break,
            }
        }
        objects.sort_by(|left, right| left.key.cmp(&right.key));
        Ok(objects)
    }

    async fn delete(&self, key: &str) -> StorageResult<()> {
        let key = normalize_object_path(key, false)?;
        let response = self
            .send(self.client.delete(self.object_url(&key)))
            .await?;
        if !response.status().is_success() && response.status().as_u16() != 404 {
            return Err(self.failure(response, &key).await);
        }
        Ok(())
    }

    async fn size(&self, key: &str) -> StorageResult<u64> {
        Ok(self.metadata(key).await?.size)
    }

    async fn signed_url(&self, key: &str, options: SignedUrlOptions) -> StorageResult<String> {
        self.signed_url_at(key, &options, jiff::Timestamp::now()).await
    }
}

impl GcsStorageDriver {
    /// Generate a signed URL with a deterministic timestamp.
    ///
    /// # Errors
    ///
    /// Fails when no signer is configured or parameters are invalid.
    pub async fn signed_url_at(
        &self,
        key: &str,
        options: &SignedUrlOptions,
        timestamp: jiff::Timestamp,
    ) -> StorageResult<String> {
        let signer = self.config.signer.clone().ok_or_else(|| {
            StorageError::Config(
                "set a signer on the GCS config to generate signed URLs".to_owned(),
            )
        })?;
        let key = normalize_object_path(key, false)?;
        let request = GcsV4Request {
            method: options.method,
            expires_in: options.expires_in_seconds,
            content_type: options.content_type.clone(),
            extra_headers: Vec::new(),
            extra_query: Vec::new(),
            url_style: Some(self.config.url_style.clone()),
            timestamp,
        };
        let prepared = prepare_v4_signed_url(&*signer, &self.config.bucket, &key, &request)?;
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
        let size = match self.size {
            Some(serde_json::Value::String(value)) => value.parse().unwrap_or_default(),
            Some(serde_json::Value::Number(value)) => value.as_u64().unwrap_or_default(),
            _ => 0,
        };
        let updated = self
            .updated
            .as_deref()
            .and_then(|value| value.parse::<jiff::Timestamp>().ok())
            .map(IsoDateTime::from_timestamp);
        ObjectMetadata {
            key: self.name.unwrap_or_default(),
            size,
            content_type: self.content_type,
            updated,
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

#[cfg(test)]
mod tests {
    use super::*;

    struct FixedSigner;

    #[async_trait]
    impl GcsUrlSigner for FixedSigner {
        fn client_email(&self) -> &str {
            "test@example.iam.gserviceaccount.com"
        }

        async fn sign_string_to_sign(&self, _string_to_sign: &[u8]) -> StorageResult<Vec<u8>> {
            Ok(vec![0xAB; 4])
        }
    }

    fn at() -> jiff::Timestamp {
        jiff::Timestamp::from_second(1_700_000_000).expect("timestamp")
    }

    #[test]
    fn expiration_bounds_are_enforced() {
        let signer = FixedSigner;
        for rejected in [0, MAX_SIGNED_URL_SECONDS + 1] {
            let error = prepare_v4_signed_url(
                &signer,
                "b",
                "o",
                &GcsV4Request::get(rejected, at()),
            )
            .expect_err("must reject expiry");
            assert!(matches!(error, StorageError::ExpirationOutOfRange { .. }));
        }
        for accepted in [1, MAX_SIGNED_URL_SECONDS] {
            assert!(
                prepare_v4_signed_url(
                    &signer,
                    "b",
                    "o",
                    &GcsV4Request::get(accepted, at())
                )
                .is_ok()
            );
        }
    }

    #[test]
    fn custom_endpoint_bare_host_rule() {
        let prepared = prepare_v4_signed_url(
            &FixedSigner,
            "b",
            "a/c.txt",
            &GcsV4Request::get(60, at())
                .with_url_style(GcsUrlStyle::CustomEndpoint("http://127.0.0.1:14443".into())),
        )
        .expect("prepare");
        assert!(prepared.unsigned_url.starts_with("http://127.0.0.1:14443/b/a/c.txt?"));
        assert!(prepared.canonical_request.contains("host:127.0.0.1\n"));
    }

    #[test]
    fn x_goog_content_sha256_overrides_payload() {
        let prepared = prepare_v4_signed_url(
            &FixedSigner,
            "b",
            "o",
            &GcsV4Request::get(60, at()).with_header("x-goog-content-sha256", "abc123"),
        )
        .expect("prepare");
        assert!(prepared.canonical_request.ends_with("\nabc123"));
    }

    #[test]
    fn debug_redacts_auth() {
        let config = GcsConfig::new("b").bearer_token("top-secret-token");
        let debug = format!("{config:?}");
        assert!(!debug.contains("top-secret-token"));
    }
}
