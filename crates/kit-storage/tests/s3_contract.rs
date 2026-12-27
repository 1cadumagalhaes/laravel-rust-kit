//! S3-compatible SigV4 contract tests against an Axum mock server.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use axum::Router;
use axum::extract::{Request, State};
use axum::http::{HeaderMap, StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use bytes::Bytes;
use futures_util::StreamExt;
use hmac::{Hmac, KeyInit, Mac};
use kit_core::storage::{
    SignedUrlMethod, SignedUrlOptions, StorageDriver, StorageError, TenantScopedStorage,
};
use kit_core::tenancy::AccountId;
use kit_storage::s3::{S3Config, S3StorageDriver};
use kit_storage::shared::SharedStorageDriver;
use sha2::{Digest, Sha256};
use tokio::net::TcpListener;

type HmacSha256 = Hmac<Sha256>;
type ObjectMap = HashMap<String, (Vec<u8>, String)>;

#[derive(Clone, Default)]
struct MockState {
    objects: Arc<Mutex<ObjectMap>>,
    requests: Arc<Mutex<Vec<(String, String, HeaderMap)>>>,
}

fn decode_path(path: &str) -> String {
    kit_storage::encoding::percent_decode(path).unwrap_or_else(|_| path.to_owned())
}

fn xml_escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// Text content of every `tag` element, in document order, with XML entities decoded.
fn xml_texts(body: &str, tag: &str) -> Vec<String> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let mut out = Vec::new();
    let mut rest = body;
    while let Some(start) = rest.find(&open) {
        let after = &rest[start + open.len()..];
        let Some(end) = after.find(&close) else {
            break;
        };
        out.push(
            after[..end]
                .replace("&lt;", "<")
                .replace("&gt;", ">")
                .replace("&quot;", "\"")
                .replace("&apos;", "'")
                .replace("&amp;", "&"),
        );
        rest = &after[end + close.len()..];
    }
    out
}

fn is_delete_query(query: &str) -> bool {
    query
        .split('&')
        .any(|pair| pair == "delete" || pair == "delete=")
}

async fn mock_handler(State(state): State<MockState>, request: Request) -> Response {
    let (parts, body) = request.into_parts();
    let method = parts.method.to_string();
    let uri: Uri = parts.uri.clone();
    let path = uri.path().to_owned();
    let query = uri.query().unwrap_or("").to_owned();
    let headers = HeaderMap::clone(&parts.headers);
    let body = axum::body::to_bytes(body, usize::MAX).await.unwrap_or_default();
    state
        .requests
        .lock()
        .expect("requests")
        .push((method.clone(), format!("{path}?{query}"), headers.clone()));

    // Verify AWS SigV4 Authorization header shape and cryptographic signature on every live
    // request.
    let auth = headers
        .get("authorization")
        .and_then(|value| value.to_str().ok())
        .unwrap_or("");
    assert!(auth.starts_with("AWS4-HMAC-SHA256 "), "missing sigv4 auth: {auth}");
    assert!(auth.contains("Credential=test-access/"), "credential scope: {auth}");
    assert!(auth.contains("/s3/aws4_request"), "service scope: {auth}");
    assert!(
        auth.split("SignedHeaders=")
            .nth(1)
            .and_then(|rest| rest.split(',').next())
            .is_some_and(|signed| signed.split(';').any(|name| name == "host")),
        "host must be signed: {auth}"
    );
    let sig = auth.rsplit("Signature=").next().unwrap_or("");
    assert_eq!(sig.len(), 64, "signature length: {auth}");
    assert!(sig.bytes().all(|b| b.is_ascii_hexdigit()));
    verify_live_sigv4(&method, &path, &query, &headers);
    assert!(
        headers.get("x-amz-date").is_some(),
        "x-amz-date must be signed"
    );
    if let Some(token) = headers.get("x-amz-security-token") {
        assert_eq!(token.to_str().unwrap_or(""), "session-token-123");
    }
    // Private access only: no public ACL headers.
    assert!(headers.get("x-amz-acl").is_none(), "public ACLs are forbidden");

    let decoded_path = decode_path(&path);

    if method == "GET"
        && (path == "/test-bucket" || path == "/test-bucket/" || path == "/")
        && query.contains("list-type=2")
    {
        let prefix = decode_path(
            query
                .split('&')
                .find_map(|pair| pair.strip_prefix("prefix="))
                .unwrap_or(""),
        );
        let mut matching: Vec<(String, Vec<u8>, String)> = state
            .objects
            .lock()
            .expect("objects")
            .iter()
            .filter(|(key, _)| key.starts_with(&prefix))
            .map(|(key, (bytes, content_type))| (key.clone(), bytes.clone(), content_type.clone()))
            .collect();
        matching.sort_by(|left, right| left.0.cmp(&right.0));
        let start = if query.contains("continuation-token=tok-2") {
            2
        } else {
            0
        };
        let end = (start + 2).min(matching.len());
        let page = &matching[start.min(matching.len())..end];
        let truncated = !query.contains("continuation-token=tok-2") && matching.len() > 2;
        let mut body = String::from("<ListBucketResult><IsTruncated>");
        body.push_str(if truncated { "true" } else { "false" });
        body.push_str("</IsTruncated>");
        if truncated {
            body.push_str("<NextContinuationToken>tok-2</NextContinuationToken>");
        }
        for (key, bytes, _) in page {
            body.push_str(&format!(
                "<Contents><Key>{}</Key><Size>{}</Size>\
                 <LastModified>2015-10-21T07:28:00.000Z</LastModified>\
                 <ETag>&quot;etag-{key}&quot;</ETag></Contents>",
                xml_escape(key),
                bytes.len()
            ));
        }
        body.push_str("</ListBucketResult>");
        return (StatusCode::OK, body).into_response();
    }

    let key = decoded_path
        .strip_prefix("/test-bucket/")
        .unwrap_or("")
        .to_owned();
    if method == "POST" && is_delete_query(&query) {
        assert!(
            headers.get("content-md5").is_some(),
            "multi-object delete must carry Content-MD5"
        );
        let body = String::from_utf8_lossy(&body).into_owned();
        assert!(body.starts_with("<?xml"), "delete body is XML: {body}");
        assert!(body.contains("<Delete>"), "delete body names the subresource: {body}");
        let mut deleted = Vec::new();
        let mut errors = Vec::new();
        {
            let mut objects = state.objects.lock().expect("objects");
            for key in xml_texts(&body, "Key") {
                if key.starts_with("deny-") {
                    errors.push(key);
                } else {
                    objects.remove(&key);
                    deleted.push(key);
                }
            }
        }
        let mut xml = String::from("<DeleteResult>");
        for key in deleted {
            xml.push_str(&format!("<Deleted><Key>{}</Key></Deleted>", xml_escape(&key)));
        }
        for key in errors {
            xml.push_str(&format!(
                "<Error><Key>{}</Key><Code>AccessDenied</Code><Message>locked</Message></Error>",
                xml_escape(&key)
            ));
        }
        xml.push_str("</DeleteResult>");
        return (StatusCode::OK, xml).into_response();
    }
    if key == "forbidden.txt" {
        return (StatusCode::FORBIDDEN, "access denied").into_response();
    }
    if key == "server-error.txt" {
        return (StatusCode::INTERNAL_SERVER_ERROR, "internal boom").into_response();
    }
    match method.as_str() {
        "PUT" => {
            let content_type = headers
                .get("content-type")
                .and_then(|value| value.to_str().ok())
                .unwrap_or("application/octet-stream")
                .to_owned();
            state
                .objects
                .lock()
                .expect("objects")
                .insert(key, (body.to_vec(), content_type));
            StatusCode::OK.into_response()
        }
        "GET" => match state.objects.lock().expect("objects").get(&key).cloned() {
            Some((bytes, content_type)) => Response::builder()
                .status(StatusCode::OK)
                .header("content-type", content_type)
                .body(axum::body::Body::from(bytes))
                .expect("response"),
            None => (StatusCode::NOT_FOUND, "missing").into_response(),
        },
        "HEAD" => match state.objects.lock().expect("objects").get(&key).cloned() {
            Some((bytes, content_type)) => Response::builder()
                .status(StatusCode::OK)
                .header("content-length", bytes.len().to_string())
                .header("content-type", content_type)
                .header("etag", format!("\"etag-{key}\""))
                .header("last-modified", "Wed, 21 Oct 2015 07:28:00 GMT")
                .body(axum::body::Body::empty())
                .expect("response"),
            None => (StatusCode::NOT_FOUND, "missing").into_response(),
        },
        "DELETE" => {
            let removed = state.objects.lock().expect("objects").remove(&key);
            if removed.is_some() {
                StatusCode::NO_CONTENT.into_response()
            } else {
                StatusCode::NOT_FOUND.into_response()
            }
        }
        other => (StatusCode::METHOD_NOT_ALLOWED, other.to_owned()).into_response(),
    }
}

async fn spawn_mock() -> (String, MockState) {
    let state = MockState::default();
    let app = Router::new().fallback(mock_handler).with_state(state.clone());
    let listener = TcpListener::bind(("127.0.0.1", 0)).await.expect("bind");
    let addr = listener.local_addr().expect("addr");
    tokio::spawn(async move {
        axum::serve(listener, app).await.expect("mock server");
    });
    (format!("http://{addr}"), state)
}

fn base_config(endpoint: String) -> S3Config {
    S3Config::new("test-bucket", "us-east-1", "test-access", "test-secret")
        .with_endpoint(endpoint)
        .with_path_style(true)
        .with_session_token("session-token-123")
}

fn hmac_sha256(key: &[u8], data: &[u8]) -> Vec<u8> {
    let mut mac = HmacSha256::new_from_slice(key).expect("hmac");
    mac.update(data);
    mac.finalize().into_bytes().to_vec()
}

fn verify_live_sigv4(method: &str, path: &str, query: &str, headers: &HeaderMap) {
    let auth = headers
        .get("authorization")
        .and_then(|value| value.to_str().ok())
        .unwrap_or("");
    let rest = auth
        .strip_prefix("AWS4-HMAC-SHA256 ")
        .unwrap_or_else(|| panic!("missing sigv4 auth: {auth}"));
    let mut credential = "";
    let mut signed_headers = "";
    let mut signature = "";
    for part in rest.split(',') {
        let part = part.trim();
        if let Some(value) = part.strip_prefix("Credential=") {
            credential = value;
        } else if let Some(value) = part.strip_prefix("SignedHeaders=") {
            signed_headers = value;
        } else if let Some(value) = part.strip_prefix("Signature=") {
            signature = value;
        }
    }
    let scope_parts: Vec<&str> = credential.split('/').collect();
    assert_eq!(scope_parts.len(), 5, "credential scope: {credential}");
    assert_eq!(scope_parts[0], "test-access");
    let date = scope_parts[1];
    let region = scope_parts[2];
    let service = scope_parts[3];
    let terminal = scope_parts[4];
    assert_eq!(region, "us-east-1");
    assert_eq!(service, "s3");
    assert_eq!(terminal, "aws4_request");
    let amz_date = headers
        .get("x-amz-date")
        .and_then(|value| value.to_str().ok())
        .expect("x-amz-date");
    assert!(amz_date.starts_with(date), "date scope mismatch: {amz_date}");
    let payload_hash = headers
        .get("x-amz-content-sha256")
        .and_then(|value| value.to_str().ok())
        .expect("x-amz-content-sha256");
    let mut canonical_headers = String::new();
    for name in signed_headers.split(';') {
        let value = headers
            .get(name)
            .and_then(|value| value.to_str().ok())
            .unwrap_or_else(|| panic!("signed header `{name}` is missing"));
        canonical_headers.push_str(&format!("{name}:{}\n", value.trim()));
    }
    let canonical_request = format!(
        "{method}\n{path}\n{query}\n{canonical_headers}\n{signed_headers}\n{payload_hash}"
    );
    let scope = format!("{date}/{region}/{service}/{terminal}");
    let string_to_sign = format!(
        "AWS4-HMAC-SHA256\n{amz_date}\n{scope}\n{}",
        hex::encode(Sha256::digest(canonical_request.as_bytes()))
    );
    let k_date = hmac_sha256(b"AWS4test-secret", date.as_bytes());
    let k_region = hmac_sha256(&k_date, region.as_bytes());
    let k_service = hmac_sha256(&k_region, service.as_bytes());
    let signing_key = hmac_sha256(&k_service, terminal.as_bytes());
    let expected = hex::encode(hmac_sha256(&signing_key, string_to_sign.as_bytes()));
    assert_eq!(signature, expected, "live SigV4 signature must verify");
}

fn verify_presigned(url: &str, method: &str, content_type: Option<&str>) {
    let (_, after_scheme) = url.split_once("://").expect("scheme");
    let (host, path_query) = after_scheme.split_once('/').expect("host/path");
    let (path, query) = path_query.split_once('?').expect("query");
    let path = format!("/{path}");
    let mut signature = String::new();
    let mut kept = Vec::new();
    for pair in query.split('&') {
        if let Some(value) = pair.strip_prefix("X-Amz-Signature=") {
            signature = value.to_owned();
        } else {
            kept.push(pair);
        }
    }
    let canonical_query = kept.join("&");
    let param = |name: &str| -> String {
        kept.iter()
            .find_map(|pair| pair.strip_prefix(&format!("{name}=")))
            .map(kit_storage::encoding::percent_decode)
            .transpose()
            .expect("decode")
            .unwrap_or_default()
    };
    let amz_date = param("X-Amz-Date");
    let date = amz_date[..8].to_owned();
    let scope = format!("{date}/us-east-1/s3/aws4_request");
    let signed_headers = param("X-Amz-SignedHeaders");
    let mut canonical_headers = String::new();
    for name in signed_headers.split(';') {
        let value = match name {
            "host" => host.to_owned(),
            "content-type" => content_type.unwrap_or("").to_owned(),
            other => panic!("unexpected signed header {other}"),
        };
        canonical_headers.push_str(&format!("{name}:{value}\n"));
    }
    let canonical_request = format!(
        "{method}\n{path}\n{canonical_query}\n{canonical_headers}\n{signed_headers}\nUNSIGNED-PAYLOAD"
    );
    let string_to_sign = format!(
        "AWS4-HMAC-SHA256\n{amz_date}\n{scope}\n{}",
        hex::encode(Sha256::digest(canonical_request.as_bytes()))
    );
    let k_date = hmac_sha256(b"AWS4test-secret", date.as_bytes());
    let k_region = hmac_sha256(&k_date, b"us-east-1");
    let k_service = hmac_sha256(&k_region, b"s3");
    let signing_key = hmac_sha256(&k_service, b"aws4_request");
    let expected = hex::encode(hmac_sha256(&signing_key, string_to_sign.as_bytes()));
    assert_eq!(signature, expected, "presigned signature must verify");
}

#[tokio::test]
async fn s3_driver_contract_sigv4_pagination_presign_and_errors() {
    let (endpoint, state) = spawn_mock().await;
    let driver = S3StorageDriver::new(base_config(endpoint)).expect("driver");

    // Put/get/metadata/exists/stream/delete roundtrip.
    driver
        .put("dir/hello.txt", Bytes::from_static(b"hello"), Some("text/plain"))
        .await
        .expect("put");
    assert_eq!(driver.get("dir/hello.txt").await.expect("get"), Bytes::from_static(b"hello"));
    assert_eq!(driver.size("dir/hello.txt").await.expect("size"), 5);
    assert!(driver.exists("dir/hello.txt").await.expect("exists"));
    assert!(!driver.exists("dir/missing.txt").await.expect("missing exists"));
    let metadata = driver.metadata("dir/hello.txt").await.expect("metadata");
    assert_eq!(metadata.key, "dir/hello.txt");
    assert_eq!(metadata.size, 5);
    assert_eq!(metadata.content_type.as_deref(), Some("text/plain"));
    assert_eq!(metadata.md5_hash.as_deref(), Some("etag-dir/hello.txt"));
    assert!(metadata.updated.is_some());

    let mut stream = driver.get_stream("dir/hello.txt").await.expect("stream");
    let mut body = Vec::new();
    while let Some(chunk) = stream.next().await {
        body.extend_from_slice(&chunk.expect("chunk"));
    }
    assert_eq!(body, b"hello");

    // Delete is idempotent (second delete sees 404 from mock and succeeds).
    driver.delete("dir/hello.txt").await.expect("delete");
    driver.delete("dir/hello.txt").await.expect("idempotent delete");
    assert!(matches!(driver.get("dir/hello.txt").await, Err(StorageError::NotFound { .. })));

    // Error mapping.
    assert!(matches!(
        driver.get("forbidden.txt").await,
        Err(StorageError::Unauthorized(_))
    ));
    let err = driver.put("forbidden.txt", Bytes::from_static(b"x"), None).await;
    assert!(matches!(err, Err(StorageError::Unauthorized(_))));
    let backend = driver.get("server-error.txt").await;
    assert!(matches!(
        backend,
        Err(StorageError::Backend { status: Some(500), .. })
    ));

    // Paginated list with XML entities and trailing slash.
    {
        let mut objects = state.objects.lock().expect("objects");
        for (key, size) in [
            ("tenants/a/dir/a&b.txt", 3),
            ("tenants/a/dir/<tag>.txt", 4),
            ("tenants/a/dir/z.txt", 5),
        ] {
            objects.insert(key.to_owned(), (vec![b'x'; size], "text/plain".to_owned()));
        }
    }
    let listed = driver.list("tenants/a/dir/").await.expect("list");
    let keys: Vec<_> = listed.iter().map(|item| item.key.as_str()).collect();
    assert_eq!(
        keys,
        vec!["tenants/a/dir/<tag>.txt", "tenants/a/dir/a&b.txt", "tenants/a/dir/z.txt"]
    );
    assert_eq!(listed[0].size, 4);
    assert_eq!(listed[1].size, 3);
    assert!(listed[1].md5_hash.as_deref().is_some_and(|etag| etag.contains("a&b.txt")));
    assert!(listed[1].updated.is_some());
    let requests = state.requests.lock().expect("requests").clone();
    assert!(requests.iter().any(|(_, uri, _)| uri.contains("prefix=tenants%2Fa%2Fdir%2F")));
    assert!(requests.iter().any(|(_, uri, _)| uri.contains("continuation-token=tok-2")));

    // Deterministic presigned GET + independent signature verification.
    let get_options = SignedUrlOptions::new(SignedUrlMethod::Get, 900).expect("get opts");
    let get_url = driver
        .presign_at("dir/my file.txt", &get_options, 1_700_000_000)
        .expect("presign get");
    assert!(get_url.starts_with("http://127.0.0.1:"));
    assert!(get_url.contains("/test-bucket/dir/my%20file.txt?"));
    assert!(get_url.contains("X-Amz-Algorithm=AWS4-HMAC-SHA256"));
    assert!(get_url.contains("X-Amz-Credential=test-access%2F"));
    assert!(get_url.contains("X-Amz-Date=20231114T221320Z"));
    assert!(get_url.contains("X-Amz-Expires=900"));
    assert!(get_url.contains("X-Amz-Security-Token=session-token-123"));
    assert!(get_url.contains("X-Amz-SignedHeaders=host"));
    verify_presigned(&get_url, "GET", None);

    // Deterministic pool: same inputs produce identical URL.
    let get_url_again = driver
        .presign_at("dir/my file.txt", &get_options, 1_700_000_000)
        .expect("presign again");
    assert_eq!(get_url, get_url_again);

    // Presigned PUT binds content-type and keeps session token.
    let put_options = SignedUrlOptions::new(SignedUrlMethod::Put, 300)
        .expect("put opts")
        .with_content_type("text/plain");
    let put_url = driver
        .presign_at("dir/upload.txt", &put_options, 1_700_000_000)
        .expect("presign put");
    assert!(put_url.contains("X-Amz-SignedHeaders=content-type%3Bhost"));
    verify_presigned(&put_url, "PUT", Some("text/plain"));

    // GET presigned URLs reject a bound content type.
    let bad_get_options = SignedUrlOptions::new(SignedUrlMethod::Get, 60)
        .expect("bad get opts")
        .with_content_type("text/plain");
    assert!(matches!(
        driver.presign_at("dir/upload.txt", &bad_get_options, 1_700_000_000),
        Err(StorageError::Config(_))
    ));

    // Custom endpoint path suffixes are preserved in the request path.
    let suffix_driver = S3StorageDriver::new(base_config(
        "http://example.test:9000/prefix".to_owned(),
    ))
    .expect("suffix driver");
    let suffix_url = suffix_driver
        .presign_at("file.txt", &get_options, 1_700_000_000)
        .expect("suffix presign");
    assert!(
        suffix_url.starts_with("http://example.test:9000/prefix/test-bucket/file.txt?"),
        "suffix URL: {suffix_url}"
    );

    // Expiry bounds.
    assert!(matches!(
        SignedUrlOptions::new(SignedUrlMethod::Get, 0),
        Err(StorageError::ExpirationOutOfRange { .. })
    ));
    assert!(matches!(
        SignedUrlOptions::new(SignedUrlMethod::Get, 604_801),
        Err(StorageError::ExpirationOutOfRange { .. })
    ));
    assert!(matches!(
        driver.presign_at("x.txt", &get_options, i64::MAX),
        Err(StorageError::Config(_))
    ));

    // Virtual-hosted style URL shape (no network).
    let virtual_config = S3Config::new("my-bucket", "eu-west-1", "ak", "sk");
    let virtual_driver = S3StorageDriver::new(virtual_config).expect("virtual driver");
    let virtual_url = virtual_driver
        .presign_at("file.txt", &get_options, 1_700_000_000)
        .expect("virtual presign");
    assert!(
        virtual_url.starts_with("https://my-bucket.s3.eu-west-1.amazonaws.com/file.txt?"),
        "virtual hosted style URL: {virtual_url}"
    );
    assert!(virtual_url.contains("eu-west-1%2Fs3%2Faws4_request"));

    // TenantScopedStorage isolation.
    let account_a = AccountId::new();
    let account_b = AccountId::new();
    let shared = SharedStorageDriver::new(driver.clone());
    let scoped_a = TenantScopedStorage::new(account_a, shared.clone());
    let scoped_b = TenantScopedStorage::new(account_b, shared);
    scoped_a
        .put("same.txt", Bytes::from_static(b"aaa"), Some("text/plain"))
        .await
        .expect("tenant a put");
    assert!(matches!(
        scoped_b.get("same.txt").await,
        Err(StorageError::NotFound { .. })
    ));
    let listing_b = scoped_b.list("").await.expect("list b");
    assert!(listing_b.is_empty());
    let listing_a = scoped_a.list("").await.expect("list a");
    assert_eq!(listing_a.len(), 1);
    assert_eq!(listing_a[0].key, "same.txt");

    // Debug redacts secrets.
    let debug = format!("{:?}", driver.config());
    assert!(debug.contains("<redacted>"));
    assert!(!debug.contains("test-secret"));
    assert!(!debug.contains("session-token-123"));
    let driver_debug = format!("{:?}", driver);
    assert!(!driver_debug.contains("test-secret"));
}

#[tokio::test]
async fn s3_put_carries_and_signs_sse_kms_and_storage_class_headers() {
    let (endpoint, state) = spawn_mock().await;
    let config = base_config(endpoint)
        .with_server_side_encryption("aws:kms")
        .with_kms_key_id("arn:aws:kms:us-east-1:111122223333:key/abc")
        .with_bucket_key_enabled(true)
        .with_storage_class("STANDARD_IA");
    let driver = S3StorageDriver::new(config).expect("driver");
    driver
        .put("sse/object.txt", Bytes::from_static(b"x"), Some("text/plain"))
        .await
        .expect("put");

    let requests = state.requests.lock().expect("requests").clone();
    let (_, _, headers) = requests
        .iter()
        .find(|(method, uri, _)| method == "PUT" && uri.contains("sse/object.txt"))
        .expect("put request");
    let header = |name: &str| {
        headers
            .get(name)
            .and_then(|value| value.to_str().ok())
            .unwrap_or("")
    };
    assert_eq!(header("x-amz-server-side-encryption"), "aws:kms");
    assert_eq!(
        header("x-amz-server-side-encryption-aws-kms-key-id"),
        "arn:aws:kms:us-east-1:111122223333:key/abc"
    );
    assert_eq!(
        header("x-amz-server-side-encryption-bucket-key-enabled"),
        "true"
    );
    assert_eq!(header("x-amz-storage-class"), "STANDARD_IA");

    // The mock recomputes the signature from SignedHeaders, so this also proves
    // every encryption header entered the canonical request.
    let auth = header("authorization");
    let signed = auth
        .split("SignedHeaders=")
        .nth(1)
        .and_then(|rest| rest.split(',').next())
        .expect("SignedHeaders");
    for name in [
        "host",
        "x-amz-content-sha256",
        "x-amz-date",
        "x-amz-server-side-encryption",
        "x-amz-server-side-encryption-aws-kms-key-id",
        "x-amz-server-side-encryption-bucket-key-enabled",
        "x-amz-storage-class",
    ] {
        assert!(
            signed.split(';').any(|signed_name| signed_name == name),
            "`{name}` must be signed, got {signed}"
        );
    }

    // An unconfigured driver stays a no-op: no encryption or storage-class header at all.
    let (plain_endpoint, plain_state) = spawn_mock().await;
    let plain = S3StorageDriver::new(base_config(plain_endpoint)).expect("plain driver");
    plain
        .put("plain/object.txt", Bytes::from_static(b"x"), None)
        .await
        .expect("plain put");
    let plain_requests = plain_state.requests.lock().expect("requests").clone();
    let (_, _, plain_headers) = plain_requests
        .iter()
        .find(|(method, uri, _)| method == "PUT" && uri.contains("plain/object.txt"))
        .expect("plain put request");
    for name in [
        "x-amz-server-side-encryption",
        "x-amz-server-side-encryption-aws-kms-key-id",
        "x-amz-server-side-encryption-bucket-key-enabled",
        "x-amz-storage-class",
    ] {
        assert!(
            plain_headers.get(name).is_none(),
            "defaults must not send `{name}`"
        );
    }
}

#[tokio::test]
async fn s3_delete_many_batches_at_one_thousand_keys_and_reports_partial_failures() {
    let (endpoint, state) = spawn_mock().await;
    let driver = S3StorageDriver::new(base_config(endpoint)).expect("driver");

    let mut keys = Vec::with_capacity(1002);
    {
        let mut objects = state.objects.lock().expect("objects");
        for index in 0..1001 {
            let key = if index == 7 {
                "bulk/7 & <eight>.txt".to_owned()
            } else {
                format!("bulk/{index}.txt")
            };
            objects.insert(key.clone(), (vec![b'x'; 3], "text/plain".to_owned()));
            keys.push(key);
        }
    }
    keys.push("deny-locked.txt".to_owned());

    let result = driver.delete_many(&keys).await.expect("delete_many");
    assert_eq!(result.deleted_count(), 1001, "every present key is confirmed");
    assert!(result.is_partial());
    assert_eq!(result.failures.len(), 1);
    assert_eq!(result.failures[0].key, "deny-locked.txt");
    assert_eq!(result.failures[0].code.as_deref(), Some("AccessDenied"));
    assert_eq!(result.failures[0].message, "locked");
    assert!(
        result.deleted.iter().any(|key| key == "bulk/7 & <eight>.txt"),
        "an XML-special key survives the round trip"
    );

    let posts = state
        .requests
        .lock()
        .expect("requests")
        .iter()
        .filter(|(method, uri, _)| method == "POST" && is_delete_query(uri.split_once('?').map_or("", |(_, query)| query)))
        .count();
    assert_eq!(posts, 2, "1002 keys need 1000 + 2");
    assert!(state.objects.lock().expect("objects").is_empty());
}

#[tokio::test]
async fn s3_delete_many_never_leaks_another_tenants_keys() {
    let (endpoint, state) = spawn_mock().await;
    let driver = S3StorageDriver::new(base_config(endpoint)).expect("driver");
    let account = AccountId::new();
    let scoped = TenantScopedStorage::new(account, SharedStorageDriver::new(driver));

    scoped
        .put("a.txt", Bytes::from_static(b"a"), None)
        .await
        .expect("put a");
    scoped
        .put("dir/b.txt", Bytes::from_static(b"b"), None)
        .await
        .expect("put b");

    let result = scoped
        .delete_many(&["a.txt".to_owned(), "dir/b.txt".to_owned()])
        .await
        .expect("delete_many");
    assert_eq!(result.deleted, vec!["a.txt", "dir/b.txt"]);
    assert!(result.failures.is_empty());
    assert!(scoped.list("").await.expect("list").is_empty());
    assert!(state.objects.lock().expect("objects").is_empty());
}
