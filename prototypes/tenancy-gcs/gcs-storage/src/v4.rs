//! GCS V4 signed URLs (`GOOG4-RSA-SHA256`).
//!
//! Ported from the published GCS V4 signing process: a canonical request is built from the
//! method, the canonical URI, the sorted canonical query string, and the sorted canonical
//! headers; its SHA-256 digest goes into a string-to-sign that the signer signs; the hex
//! signature joins the query string.
//!
//! Two details matter and are easy to get wrong:
//!
//! * The canonical URI percent-encodes every byte outside the RFC 3986 unreserved set,
//!   preserving `/` as the segment separator. A space is `%20`, never `+`.
//! * Header values are trimmed and their internal runs of whitespace collapse to one space
//!   before they are hashed, and `host` is always signed.

use std::collections::BTreeMap;

use chrono::{DateTime, Utc};
use sha2::{Digest, Sha256};

use crate::error::{GcsError, Result};
use crate::path::percent_encode;
use crate::signer::UrlSigner;

/// The longest lifetime a V4 signed URL may have: seven days.
pub const MAX_EXPIRATION_SECONDS: u64 = 604_800;

/// The service the credential scope names, always `storage` for GCS.
const SERVICE: &str = "storage";
/// GCS signs for the `auto` region.
const REGION: &str = "auto";
/// The terminal scope element of a V4 signed request.
const TERMINAL: &str = "goog4_request";
/// Signed URLs carry no body, so the payload hash is this literal.
const PAYLOAD: &str = "UNSIGNED-PAYLOAD";

/// The HTTP method a signed URL is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SignedMethod {
    /// A private object download.
    Get,
    /// A direct upload.
    Put,
}

impl SignedMethod {
    /// The method as it appears in the canonical request.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Get => "GET",
            Self::Put => "PUT",
        }
    }
}

/// Where the object lives in the URL.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UrlStyle {
    /// `https://storage.googleapis.com/<bucket>/<object>`.
    PathStyle,
    /// `https://<bucket>.storage.googleapis.com/<object>`.
    VirtualHostedStyle,
    /// A custom endpoint, such as `http://127.0.0.1:14443` for `fake-gcs-server`. The bucket
    /// stays in the path.
    CustomEndpoint(String),
}

impl UrlStyle {
    /// The default style, which needs no DNS entry.
    #[must_use]
    pub fn path_style() -> Self {
        Self::PathStyle
    }

    fn scheme_and_host(&self, bucket: &str) -> (String, String) {
        match self {
            Self::PathStyle => ("https".into(), "storage.googleapis.com".into()),
            Self::VirtualHostedStyle => ("https".into(), format!("{bucket}.storage.googleapis.com")),
            Self::CustomEndpoint(endpoint) => {
                let trimmed = endpoint.trim_end_matches('/');
                match trimmed.split_once("://") {
                    Some((scheme, host)) => (scheme.to_owned(), host.to_owned()),
                    // A bare host signs over https, as GCS does.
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

/// Everything a V4 signed URL needs besides the signer.
#[derive(Debug, Clone)]
pub struct SignedUrlRequest {
    /// `GET` to download, `PUT` to upload.
    pub method: SignedMethod,
    /// How long the URL stays valid, in seconds: `1..=604_800`.
    pub expires_in: u64,
    /// For `PUT`, the `Content-Type` the client must send. It is canonicalized into
    /// `X-Goog-SignedHeaders`, so a client that changes it gets a signature mismatch.
    pub content_type: Option<String>,
    /// Extra headers to sign, such as `x-goog-meta-tenant`.
    pub extra_headers: Vec<(String, String)>,
    /// Extra query parameters, such as `response-content-disposition`.
    pub extra_query: Vec<(String, String)>,
    /// Which URL shape to produce. `None` uses the driver's configured
    /// [`GcsConfig::url_style`](crate::GcsConfig::url_style); `Some(style)` overrides it for this
    /// request.
    pub url_style: Option<UrlStyle>,
    /// The request time. Pass a fixed value in tests; production uses `Utc::now()`.
    pub timestamp: DateTime<Utc>,
}

impl SignedUrlRequest {
    /// A `GET` download URL valid for `expires_in` seconds, signed at `timestamp`.
    #[must_use]
    pub fn get(expires_in: u64, timestamp: DateTime<Utc>) -> Self {
        Self {
            method: SignedMethod::Get,
            expires_in,
            content_type: None,
            extra_headers: Vec::new(),
            extra_query: Vec::new(),
            url_style: None,
            timestamp,
        }
    }

    /// A `PUT` upload URL that binds `content_type` into the signature.
    #[must_use]
    pub fn put(expires_in: u64, content_type: impl Into<String>, timestamp: DateTime<Utc>) -> Self {
        Self {
            method: SignedMethod::Put,
            expires_in,
            content_type: Some(content_type.into()),
            extra_headers: Vec::new(),
            extra_query: Vec::new(),
            url_style: None,
            timestamp,
        }
    }

    /// Chooses the URL shape, overriding the driver's configured default for this request.
    #[must_use]
    pub fn with_url_style(mut self, url_style: UrlStyle) -> Self {
        self.url_style = Some(url_style);
        self
    }

    /// Adds a header to sign.
    #[must_use]
    pub fn with_header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.extra_headers.push((name.into(), value.into()));
        self
    }

    /// Adds a query parameter, such as `response-content-disposition`.
    #[must_use]
    pub fn with_query_param(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.extra_query.push((name.into(), value.into()));
        self
    }
}

/// A signed request before the signature exists: enough to assert the exact canonical request
/// and string-to-sign, and then to finish signing.
#[derive(Debug, Clone)]
pub struct V4Prepared {
    /// The URL with every `X-Goog-*` parameter but no signature.
    pub unsigned_url: String,
    /// The canonical request, byte for byte.
    pub canonical_request: String,
    /// The string-to-sign, byte for byte.
    pub string_to_sign: String,
    /// The signed header names, in the order they appear in `X-Goog-SignedHeaders`.
    pub signed_headers: Vec<String>,
    /// The query parameters, without the signature.
    pub query_params: BTreeMap<String, String>,
}

impl V4Prepared {
    /// Signs the prepared request and returns the final URL.
    ///
    /// # Errors
    ///
    /// Fails when the signer can't sign.
    pub async fn sign(self, signer: &dyn UrlSigner) -> Result<String> {
        let signature = signer.sign_string_to_sign(self.string_to_sign.as_bytes()).await?;
        Ok(format!("{}&X-Goog-Signature={}", self.unsigned_url, hex::encode(signature)))
    }
}

/// Builds the canonical request and string-to-sign for a V4 signed URL.
///
/// # Errors
///
/// Fails when `expires_in` is outside `1..=604_800`, when the bucket is empty, or when a header
/// name or value can't appear in a signed URL.
pub fn prepare(
    signer: &dyn UrlSigner,
    bucket: &str,
    object: &str,
    request: &SignedUrlRequest,
) -> Result<V4Prepared> {
    if bucket.is_empty() {
        return Err(GcsError::Config("a signed URL needs a bucket".into()));
    }
    if !(1..=MAX_EXPIRATION_SECONDS).contains(&request.expires_in) {
        return Err(GcsError::ExpirationOutOfRange { seconds: request.expires_in });
    }

    let request_time = request.timestamp.format("%Y%m%dT%H%M%SZ").to_string();
    let datestamp = request.timestamp.format("%Y%m%d").to_string();
    let credential_scope = format!("{datestamp}/{REGION}/{SERVICE}/{TERMINAL}");
    let credential = format!("{}/{}", signer.client_email(), credential_scope);

    let url_style = request.url_style.clone().unwrap_or_else(UrlStyle::path_style);
    let (scheme, host) = url_style.scheme_and_host(bucket);
    // GCS signs the bare host: the URL may carry a port, the signed `host` header never does.
    let canonical_host = host_without_port(&host);
    let canonical_uri = url_style.canonical_uri(bucket, object);

    let mut headers: BTreeMap<String, String> = BTreeMap::new();
    headers.insert("host".into(), canonical_host);
    if let Some(content_type) = &request.content_type {
        if request.method != SignedMethod::Put {
            return Err(GcsError::Config(
                "a Content-Type is only signed for PUT requests".into(),
            ));
        }
        headers.insert("content-type".into(), canonical_header_value(content_type));
    }
    for (name, value) in &request.extra_headers {
        let name = name.to_ascii_lowercase();
        if name.is_empty() || name.chars().any(|c| c.is_whitespace() || c == ':') {
            return Err(GcsError::Config(format!("`{name}` isn't a header name")));
        }
        if name == "host" {
            return Err(GcsError::Config(
                "`host` is always signed from the URL and can't be passed in extra_headers".into(),
            ));
        }
        if name == "content-type" && request.content_type.is_some() {
            return Err(GcsError::Config(
                "`content-type` is already set on the request; don't pass it in extra_headers"
                    .into(),
            ));
        }
        headers.insert(name, canonical_header_value(value));
    }

    let signed_headers: Vec<String> = {
        let mut names: Vec<String> = headers.keys().cloned().collect();
        names.sort();
        names
    };
    let canonical_headers = signed_headers
        .iter()
        .map(|name| match headers.get(name) {
            Some(value) => format!("{name}:{value}\n"),
            None => String::new(),
        })
        .collect::<String>();

    let mut query_params: BTreeMap<String, String> = BTreeMap::new();
    query_params.insert("X-Goog-Algorithm".into(), "GOOG4-RSA-SHA256".into());
    query_params.insert("X-Goog-Credential".into(), credential);
    query_params.insert("X-Goog-Date".into(), request_time.clone());
    query_params.insert("X-Goog-Expires".into(), request.expires_in.to_string());
    query_params.insert("X-Goog-SignedHeaders".into(), signed_headers.join(";"));
    for (name, value) in &request.extra_query {
        let lowered = name.to_ascii_lowercase();
        if RESERVED_QUERY_KEYS.contains(&lowered.as_str()) {
            return Err(GcsError::Config(format!(
                "`{name}` is a reserved X-Goog parameter and can't be passed in extra_query"
            )));
        }
        query_params.insert(name.clone(), value.clone());
    }

    let canonical_query = canonical_query_string(&query_params);

    // An `x-goog-content-sha256` header replaces the payload line, which is how a caller signs
    // the actual body hash instead of `UNSIGNED-PAYLOAD`.
    let payload = headers.get("x-goog-content-sha256").map_or(PAYLOAD, String::as_str);
    let canonical_request = format!(
        "{}\n{}\n{}\n{}\n{}\n{}",
        request.method.as_str(),
        canonical_uri,
        canonical_query,
        canonical_headers,
        signed_headers.join(";"),
        payload
    );

    let digest = Sha256::digest(canonical_request.as_bytes());
    let string_to_sign = format!(
        "GOOG4-RSA-SHA256\n{}\n{}\n{}",
        request_time,
        credential_scope,
        hex::encode(digest)
    );

    let unsigned_url = format!("{scheme}://{host}{canonical_uri}?{canonical_query}");

    Ok(V4Prepared {
        unsigned_url,
        canonical_request,
        string_to_sign,
        signed_headers,
        query_params,
    })
}

/// The `X-Goog-*` query parameters the signer owns; callers can't add or replace them.
const RESERVED_QUERY_KEYS: [&str; 6] = [
    "x-goog-algorithm",
    "x-goog-credential",
    "x-goog-date",
    "x-goog-expires",
    "x-goog-signedheaders",
    "x-goog-signature",
];

/// Percent-encodes and sorts query parameters by encoded name, then by encoded value.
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

/// The host without its port. GCS's reference signers canonicalize `host` this way while the URL
/// keeps the port, which Google's own conformance vectors pin down.
fn host_without_port(host: &str) -> String {
    match host.rsplit_once(':') {
        Some((name, port)) if !port.is_empty() && port.chars().all(|c| c.is_ascii_digit()) => {
            name.to_owned()
        }
        _ => host.to_owned(),
    }
}

/// Trims a header value and collapses internal whitespace runs to a single space.
fn canonical_header_value(value: &str) -> String {
    value.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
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

    fn at(seconds: i64) -> DateTime<Utc> {
        DateTime::from_timestamp(1_700_000_000 + seconds, 0).unwrap()
    }

    #[test]
    fn expiration_bounds_are_enforced() {
        let signer = FixedSigner;
        for rejected in [0, MAX_EXPIRATION_SECONDS + 1] {
            let error = prepare(&signer, "b", "o", &SignedUrlRequest::get(rejected, at(0)))
                .unwrap_err();
            assert!(matches!(error, GcsError::ExpirationOutOfRange { .. }));
        }
        for accepted in [1, MAX_EXPIRATION_SECONDS] {
            assert!(prepare(&signer, "b", "o", &SignedUrlRequest::get(accepted, at(0))).is_ok());
        }
    }

    #[test]
    fn canonical_query_is_sorted() {
        let mut params = BTreeMap::new();
        params.insert("b".to_string(), "2".to_string());
        params.insert("a".to_string(), "1".to_string());
        assert_eq!(canonical_query_string(&params), "a=1&b=2");
    }

    #[test]
    fn canonical_query_sorts_percent_encoded_pairs() {
        let mut params = BTreeMap::new();
        params.insert("z".to_string(), "1".to_string());
        params.insert("é".to_string(), "2".to_string());
        // `%C3%A9` sorts before `z` by encoded bytes, even though `é` sorts after `z` in Unicode.
        assert_eq!(canonical_query_string(&params), "%C3%A9=2&z=1");
    }

    #[test]
    fn reserved_headers_are_rejected() {
        let signer = FixedSigner;
        let host = SignedUrlRequest::get(60, at(0)).with_header("Host", "example.com");
        let host_error = prepare(&signer, "b", "o", &host).unwrap_err();
        assert!(matches!(host_error, GcsError::Config(_)), "got {host_error}");

        let content_type = SignedUrlRequest::put(60, "text/plain", at(0))
            .with_header("Content-Type", "text/plain");
        let content_type_error = prepare(&signer, "b", "o", &content_type).unwrap_err();
        assert!(
            matches!(content_type_error, GcsError::Config(_)),
            "got {content_type_error}"
        );
    }

    #[test]
    fn reserved_query_params_are_rejected() {
        let signer = FixedSigner;
        for name in [
            "X-Goog-Algorithm",
            "x-goog-credential",
            "X-Goog-Date",
            "x-goog-expires",
            "X-Goog-SignedHeaders",
            "x-goog-signature",
        ] {
            let request = SignedUrlRequest::get(60, at(0)).with_query_param(name, "x");
            let error = prepare(&signer, "b", "o", &request).unwrap_err();
            assert!(
                matches!(error, GcsError::Config(_)),
                "`{name}` must be rejected, got {error}"
            );
        }
    }

    #[test]
    fn header_values_collapse_whitespace() {
        assert_eq!(canonical_header_value("  a \t b  "), "a b");
    }

    #[test]
    fn virtual_hosted_style_moves_the_bucket_to_the_host() {
        let signer = FixedSigner;
        let prepared = prepare(
            &signer,
            "b",
            "a/c.txt",
            &SignedUrlRequest::get(60, at(0)).with_url_style(UrlStyle::VirtualHostedStyle),
        )
        .unwrap();
        assert!(prepared.unsigned_url.starts_with("https://b.storage.googleapis.com/a/c.txt?"));
    }

    #[test]
    fn custom_endpoint_keeps_the_bucket_in_the_path() {
        let signer = FixedSigner;
        let prepared = prepare(
            &signer,
            "b",
            "a/c.txt",
            &SignedUrlRequest::get(60, at(0))
                .with_url_style(UrlStyle::CustomEndpoint("http://127.0.0.1:14443".into())),
        )
        .unwrap();
        assert!(prepared.unsigned_url.starts_with("http://127.0.0.1:14443/b/a/c.txt?"));
        assert!(prepared.canonical_request.contains("host:127.0.0.1\n"));
    }
}
