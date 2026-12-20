//! GCS V4 signing and JSON API contract tests.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use axum::Router;
use axum::extract::{Request, State};
use axum::http::{HeaderMap, Method, StatusCode};
use axum::response::{IntoResponse, Response};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64_STANDARD;
use bytes::Bytes;
use futures_util::StreamExt;
use kit_core::storage::{
    SignedUrlMethod, SignedUrlOptions, StorageDriver, StorageError, StorageResult,
    TenantScopedStorage,
};
use kit_core::tenancy::AccountId;
use kit_storage::gcs::{
    GcsAccessTokenSource, GcsAuth, GcsConfig, GcsStaticToken, GcsStorageDriver, GcsUrlSigner,
    GcsUrlStyle, GcsV4Request, IamSignBlobSigner, ServiceAccountRsaSigner, SignBlobRequest,
    SignBlobTransport, prepare_v4_signed_url,
};
use kit_storage::shared::SharedStorageDriver;
use rsa::pkcs8::EncodePrivateKey;
use rsa::{Generate, PrivateKey, sha2::Sha256};
use tokio::net::TcpListener;

type ObjectMap = HashMap<String, (Vec<u8>, String)>;

fn decode(text: &str) -> String {
    kit_storage::encoding::percent_decode(text).unwrap_or_else(|_| text.to_owned())
}

#[derive(Clone, Default)]
struct MockState {
    objects: Arc<Mutex<ObjectMap>>,
    requests: Arc<Mutex<Vec<(String, String, HeaderMap)>>>,
}

fn object_json(key: &str, bytes: &[u8], content_type: &str) -> serde_json::Value {
    serde_json::json!({
        "name": key,
        "size": bytes.len().to_string(),
        "contentType": content_type,
        "updated": "2024-01-02T03:04:05Z",
        "md5Hash": format!("md5-{key}"),
    })
}

async fn mock_handler(State(state): State<MockState>, request: Request) -> Response {
    let (parts, body) = request.into_parts();
    let method = parts.method.clone();
    let uri = parts.uri.clone();
    let path = uri.path().to_owned();
    let query = uri.query().unwrap_or("").to_owned();
    let headers = parts.headers.clone();
    let body = axum::body::to_bytes(body, usize::MAX).await.unwrap_or_default();
    state.requests.lock().expect("requests").push((
        method.to_string(),
        format!("{path}?{query}"),
        headers.clone(),
    ));

    if let Some(auth) = headers.get("authorization") {
        assert_eq!(auth.to_str().unwrap_or(""), "Bearer test-gcs-token");
    }

    if method == Method::POST && path == "/upload/storage/v1/b/test-bucket/o" {
        let name = decode(
            query
                .split('&')
                .find_map(|pair| pair.strip_prefix("name="))
                .unwrap_or(""),
        );
        if name == "forbidden.txt" {
            return (StatusCode::FORBIDDEN, "forbidden").into_response();
        }
        let content_type = headers
            .get("content-type")
            .and_then(|value| value.to_str().ok())
            .unwrap_or("application/octet-stream")
            .to_owned();
        state
            .objects
            .lock()
            .expect("objects")
            .insert(name.clone(), (body.to_vec(), content_type.clone()));
        return (StatusCode::OK, axum::Json(object_json(&name, &body, &content_type))).into_response();
    }

    if method == Method::GET && path == "/storage/v1/b/test-bucket/o" {
        let prefix = decode(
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
        let second_page = query.contains("pageToken=page-2");
        let start = if second_page { 2 } else { 0 };
        let end = (start + 2).min(matching.len());
        let page = &matching[start.min(matching.len())..end];
        let items: Vec<serde_json::Value> = page
            .iter()
            .map(|(key, bytes, ct)| object_json(key, bytes, ct))
            .collect();
        let mut payload = serde_json::json!({ "items": items });
        if !second_page && matching.len() > 2 {
            payload["nextPageToken"] = serde_json::json!("page-2");
        }
        return (StatusCode::OK, axum::Json(payload)).into_response();
    }

    let prefix = "/storage/v1/b/test-bucket/o/";
    if let Some(rest) = path.strip_prefix(prefix) {
        let key = decode(rest);
        if key == "missing.txt" {
            return (StatusCode::NOT_FOUND, "not found").into_response();
        }
        if key == "unauthorized.txt" {
            return (StatusCode::UNAUTHORIZED, "unauthorized").into_response();
        }
        if key == "forbidden.txt" {
            return (StatusCode::FORBIDDEN, "forbidden").into_response();
        }
        if key == "server-error.txt" {
            return (StatusCode::INTERNAL_SERVER_ERROR, "internal boom").into_response();
        }
        match method {
            Method::GET => {
                let Some((bytes, content_type)) = state.objects.lock().expect("objects").get(&key).cloned()
                else {
                    return (StatusCode::NOT_FOUND, "not found").into_response();
                };
                if query.contains("alt=media") {
                    return Response::builder()
                        .status(StatusCode::OK)
                        .header("content-type", content_type)
                        .body(axum::body::Body::from(bytes))
                        .expect("response");
                }
                return (
                    StatusCode::OK,
                    axum::Json(object_json(&key, &bytes, &content_type)),
                )
                    .into_response();
            }
            Method::DELETE => {
                let removed = state.objects.lock().expect("objects").remove(&key);
                if removed.is_some() {
                    return StatusCode::NO_CONTENT.into_response();
                }
                return (StatusCode::NOT_FOUND, "not found").into_response();
            }
            _ => return (StatusCode::METHOD_NOT_ALLOWED, "method").into_response(),
        }
    }
    (StatusCode::NOT_FOUND, "unknown route").into_response()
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

fn fixed_time() -> jiff::Timestamp {
    jiff::Timestamp::from_second(1_700_000_000).expect("timestamp")
}

fn extract_signature(url: &str) -> (String, Vec<u8>) {
    let signature_hex = url
        .split_once("&X-Goog-Signature=")
        .expect("signature param")
        .1
        .to_owned();
    let bytes = hex::decode(&signature_hex).expect("hex signature");
    (signature_hex, bytes)
}

#[derive(Debug, Default)]
struct MockTransport {
    calls: Mutex<Vec<SignBlobRequest>>,
}

#[async_trait]
impl SignBlobTransport for MockTransport {
    async fn sign_blob(&self, request: SignBlobRequest) -> StorageResult<String> {
        self.calls.lock().expect("calls").push(request);
        Ok(BASE64_STANDARD.encode(b"fake-sig"))
    }
}

#[tokio::test]
async fn gcs_v4_signing_and_json_api_contract() {
    // Ephemeral RSA key generated in-test.
    let key = PrivateKey::generate();
    let signer = Arc::new(ServiceAccountRsaSigner::from_key("svc@example.test", key.clone()));
    let public_key = signer.public_key();
    let pem = key
        .to_pkcs8_pem(rsa::pkcs8::LineEnding::LF)
        .expect("pkcs8 pem");
    let from_json = ServiceAccountRsaSigner::from_service_account_json(&format!(
        "{{\"client_email\":\"svc@example.test\",\"private_key\":{:?}}}",
        pem.to_string()
    ))
    .expect("service account json");
    assert_eq!(from_json.client_email(), "svc@example.test");

    // Bare host without port in canonical host header while URL keeps the port.
    let custom = GcsUrlStyle::CustomEndpoint("http://storage.test:4443".to_owned());
    let get_request = GcsV4Request::get(900, fixed_time()).with_url_style(custom.clone());
    let prepared = prepare_v4_signed_url(
        &*signer,
        "test-bucket",
        "dir/a b.txt",
        &get_request,
    )
    .expect("prepare get");
    assert!(prepared.canonical_request.starts_with("GET\n"), "{}", prepared.canonical_request);
    assert!(
        prepared.canonical_request.contains("host:storage.test\n"),
        "bare host required: {}",
        prepared.canonical_request
    );
    assert!(
        !prepared.canonical_request.contains("storage.test:4443"),
        "port must be stripped from canonical host"
    );
    assert!(
        prepared.unsigned_url.starts_with("http://storage.test:4443/test-bucket/dir/a%20b.txt?"),
        "{}",
        prepared.unsigned_url
    );
    assert!(prepared.query_params.contains_key("X-Goog-Credential"));
    assert_eq!(
        prepared.query_params.get("X-Goog-Algorithm").map(String::as_str),
        Some("GOOG4-RSA-SHA256")
    );
    assert_eq!(
        prepared.query_params.get("X-Goog-SignedHeaders").map(String::as_str),
        Some("host")
    );
    assert_eq!(
        prepared.query_params.get("X-Goog-Expires").map(String::as_str),
        Some("900")
    );
    let string_to_sign = prepared.string_to_sign.clone();
    let signed_url = prepared.sign(&*signer).await.expect("sign get");
    let (signature_hex, signature_bytes) = extract_signature(&signed_url);
    assert_eq!(signature_hex.len(), 768, "3072-bit RSA signature is 384 bytes");
    public_key
        .pkcs1v15_verify::<Sha256>(string_to_sign.as_bytes(), &signature_bytes)
        .expect("signature verifies over the string-to-sign");

    // PUT binds Content-Type and supports x-goog-content-sha256 override.
    let put_request = GcsV4Request::put(300, "text/plain", fixed_time())
        .with_url_style(custom.clone())
        .with_header("x-goog-content-sha256", "custom-payload-digest");
    let prepared_put = prepare_v4_signed_url(&*signer, "test-bucket", "dir/up.txt", &put_request)
        .expect("prepare put");
    assert_eq!(prepared_put.signed_headers, vec!["content-type", "host", "x-goog-content-sha256"]);
    assert!(
        prepared_put.canonical_request.contains("content-type:text/plain\n"),
        "{}",
        prepared_put.canonical_request
    );
    assert!(
        prepared_put
            .canonical_request
            .ends_with("\ncontent-type;host;x-goog-content-sha256\ncustom-payload-digest"),
        "payload override: {}",
        prepared_put.canonical_request
    );
    let put_sts = prepared_put.string_to_sign.clone();
    let put_signed = prepared_put.sign(&*signer).await.expect("sign put");
    let (_, put_sig) = extract_signature(&put_signed);
    public_key
        .pkcs1v15_verify::<Sha256>(put_sts.as_bytes(), &put_sig)
        .expect("put signature verifies");

    // Content-Type is only signed for PUT.
    let mut bad_get = GcsV4Request::get(60, fixed_time());
    bad_get.content_type = Some("text/plain".to_owned());
    assert!(matches!(
        prepare_v4_signed_url(&*signer, "test-bucket", "x.txt", &bad_get),
        Err(StorageError::Config(_))
    ));
    assert!(matches!(
        prepare_v4_signed_url(&*signer, "  ", "x.txt", &GcsV4Request::get(60, fixed_time())),
        Err(StorageError::Config(_))
    ));
    let normalized_object = prepare_v4_signed_url(
        &*signer,
        "test-bucket",
        "dir//./a b.txt",
        &GcsV4Request::get(60, fixed_time()),
    )
    .expect("normalized object");
    assert!(
        normalized_object
            .unsigned_url
            .contains("/test-bucket/dir/a%20b.txt?"),
        "{}",
        normalized_object.unsigned_url
    );

    // Expiry bounds 1..=604_800.
    for bad_expiry in [0_u64, 604_801] {
        let request = GcsV4Request::get(bad_expiry, fixed_time());
        assert!(matches!(
            prepare_v4_signed_url(&*signer, "test-bucket", "x.txt", &request),
            Err(StorageError::ExpirationOutOfRange { .. })
        ));
    }

    // Keyless IAM signBlob signer with mock transport.
    let transport = Arc::new(MockTransport::default());
    let iam = IamSignBlobSigner::new(
        "svc@example.test",
        Arc::new(GcsStaticToken::new("iam-token")) as Arc<dyn GcsAccessTokenSource>,
    )
    .with_base_url("http://iam.mock")
    .with_transport(transport.clone());
    assert_eq!(
        iam.sign_blob_url(),
        "http://iam.mock/v1/projects/-/serviceAccounts/svc@example.test:signBlob"
    );
    let iam_request = GcsV4Request::get(600, fixed_time());
    let iam_prepared =
        prepare_v4_signed_url(&iam, "test-bucket", "file.txt", &iam_request).expect("iam prepare");
    let iam_sts = iam_prepared.string_to_sign.clone();
    let iam_signed = iam_prepared.sign(&iam).await.expect("iam sign");
    assert!(iam_signed.ends_with("&X-Goog-Signature=66616b652d736967"));
    {
        let calls = transport.calls.lock().expect("calls");
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].url, iam.sign_blob_url());
        assert_eq!(calls[0].bearer_token, "iam-token");
        assert_eq!(
            calls[0].payload_base64,
            BASE64_STANDARD.encode(iam_sts.as_bytes())
        );
    }

    // Axum mock JSON API.
    let (endpoint, state) = spawn_mock().await;
    let driver = GcsStorageDriver::new(
        GcsConfig::new("test-bucket")
            .endpoint(endpoint)
            .bearer_token("test-gcs-token")
            .signer(signer.clone())
            .url_style(custom),
    )
    .expect("driver");

    driver
        .put("dir/hello world.txt", Bytes::from_static(b"hello"), Some("text/plain"))
        .await
        .expect("put");
    assert_eq!(
        driver.get("dir/hello world.txt").await.expect("get"),
        Bytes::from_static(b"hello")
    );
    assert_eq!(driver.size("dir/hello world.txt").await.expect("size"), 5);
    assert!(driver.exists("dir/hello world.txt").await.expect("exists"));
    assert!(!driver.exists("missing.txt").await.expect("missing exists"));
    let metadata = driver.metadata("dir/hello world.txt").await.expect("metadata");
    assert_eq!(metadata.key, "dir/hello world.txt");
    assert_eq!(metadata.size, 5);
    assert_eq!(metadata.content_type.as_deref(), Some("text/plain"));
    assert_eq!(metadata.md5_hash.as_deref(), Some("md5-dir/hello world.txt"));
    assert!(metadata.updated.is_some());
    let mut stream = driver.get_stream("dir/hello world.txt").await.expect("stream");
    let mut collected = Vec::new();
    while let Some(chunk) = stream.next().await {
        collected.extend_from_slice(&chunk.expect("chunk"));
    }
    assert_eq!(collected, b"hello");

    // Error mapping.
    assert!(matches!(driver.get("missing.txt").await, Err(StorageError::NotFound { .. })));
    assert!(matches!(driver.get("unauthorized.txt").await, Err(StorageError::Unauthorized(_))));
    assert!(matches!(driver.get("forbidden.txt").await, Err(StorageError::Unauthorized(_))));
    assert!(matches!(
        driver.put("forbidden.txt", Bytes::from_static(b"x"), None).await,
        Err(StorageError::Unauthorized(_))
    ));
    let missing_metadata = driver.metadata("other-error.txt").await;
    assert!(matches!(missing_metadata, Err(StorageError::NotFound { .. })));
    let backend = driver.get("server-error.txt").await;
    assert!(matches!(
        backend,
        Err(StorageError::Backend { status: Some(500), .. })
    ));

    // Idempotent delete.
    driver.delete("dir/hello world.txt").await.expect("delete");
    driver.delete("dir/hello world.txt").await.expect("delete again");
    assert!(matches!(driver.get("dir/hello world.txt").await, Err(StorageError::NotFound { .. })));

    // Paginated list with trailing slash preservation.
    {
        let mut objects = state.objects.lock().expect("objects");
        for key in [
            "tenants/a/dir/a b.txt",
            "tenants/a/dir/c.txt",
            "tenants/a/dir/z.txt",
            "tenants/a/dir2/other.txt",
        ] {
            objects.insert(
                key.to_owned(),
                (vec![b'x'; 3], "text/plain".to_owned()),
            );
        }
    }
    let listed = driver.list("tenants/a/dir/").await.expect("list");
    let keys: Vec<_> = listed.iter().map(|item| item.key.as_str()).collect();
    assert_eq!(
        keys,
        vec![
            "tenants/a/dir/a b.txt",
            "tenants/a/dir/c.txt",
            "tenants/a/dir/z.txt"
        ]
    );
    let requests = state.requests.lock().expect("requests").clone();
    assert!(requests.iter().any(|(_, uri, _)| uri.contains("pageToken=page-2")));
    assert!(requests.iter().any(|(_, uri, _)| uri.contains("prefix=tenants%2Fa%2Fdir%2F")));

    // Signed URL via driver (deterministic timestamp).
    let options = SignedUrlOptions::new(SignedUrlMethod::Put, 120)
        .expect("options")
        .with_content_type("text/plain");
    let driver_signed = driver
        .signed_url_at("dir/direct.txt", &options, fixed_time())
        .await
        .expect("driver signed url");
    assert!(driver_signed.starts_with("http://storage.test:4443/test-bucket/dir/direct.txt?"));
    let (_, driver_sig) = extract_signature(&driver_signed);
    // `signed_url_at` is async and returns RSA signature; extract string-to-sign independently.
    let prepared_driver = prepare_v4_signed_url(
        &*signer,
        "test-bucket",
        "dir/direct.txt",
        &GcsV4Request::put(120, "text/plain", fixed_time())
            .with_url_style(GcsUrlStyle::CustomEndpoint("http://storage.test:4443".to_owned())),
    )
    .expect("prepared driver");
    public_key
        .pkcs1v15_verify::<Sha256>(prepared_driver.string_to_sign.as_bytes(), &driver_sig)
        .expect("driver signed url verifies");

    // TenantScopedStorage isolation.
    let account_a = AccountId::new();
    let account_b = AccountId::new();
    let shared = SharedStorageDriver::new(driver.clone());
    let scoped_a = TenantScopedStorage::new(account_a, shared.clone());
    let scoped_b = TenantScopedStorage::new(account_b, shared);
    scoped_a
        .put("same.txt", Bytes::from_static(b"tenant-a"), Some("text/plain"))
        .await
        .expect("tenant a put");
    assert!(matches!(scoped_b.get("same.txt").await, Err(StorageError::NotFound { .. })));
    assert!(scoped_b.list("").await.expect("list b").is_empty());
    let list_a = scoped_a.list("").await.expect("list a");
    assert_eq!(list_a.len(), 1);
    assert_eq!(list_a[0].key, "same.txt");

    // Default GcsConfig (without explicit endpoint) keeps public GCS endpoint.
    let default_config = GcsConfig::new("bucket").anonymous();
    let debug_config = format!("{:?}", default_config);
    assert!(!debug_config.contains("test-gcs-token"));
    let bearer_config = GcsConfig::new("bucket").bearer_token("super-secret-bearer");
    let debug_bearer = format!("{:?}", bearer_config);
    assert!(debug_bearer.contains("redacted"), "{debug_bearer}");
    assert!(!debug_bearer.contains("super-secret-bearer"));
    assert!(matches!(bearer_config.auth, GcsAuth::Bearer(_)));
}
