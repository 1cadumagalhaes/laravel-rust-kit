//! Deterministic V4 signed URL conformance tests.
//!
//! Fixed RSA-2048 fixture key (see `tests/fixtures/`), fixed timestamps, and byte-exact
//! assertions on the canonical request and string-to-sign. The signature is verified with
//! `rsa::pkcs1v15::VerifyingKey` over the reconstructed string-to-sign, so a wrong canonical
//! request fails here rather than at GCS.

mod support;

use std::sync::{Arc, Mutex};

use chrono::{DateTime, Utc};
use gcs_storage::signer::{SignBlobRequest, SignBlobTransport};
use gcs_storage::v4::{prepare, MAX_EXPIRATION_SECONDS};
use gcs_storage::{
    GcsError, IamSignBlobSigner, ServiceAccountRsaSigner, SignedMethod, SignedUrlRequest, StaticToken,
    UrlSigner, UrlStyle,
};
use rsa::pkcs1v15::{Signature, VerifyingKey};
use rsa::signature::Verifier;
use sha2::Sha256;

const BUCKET: &str = "p0d-bucket";
/// 2026-12-19T00:00:00Z, fixed so the signature is reproducible.
const FIXED_SECONDS: i64 = 1_797_638_400;

fn signer() -> ServiceAccountRsaSigner {
    ServiceAccountRsaSigner::from_pem(support::TEST_EMAIL, support::TEST_KEY_PEM).unwrap()
}

fn at(offset_seconds: i64) -> DateTime<Utc> {
    DateTime::from_timestamp(FIXED_SECONDS + offset_seconds, 0).unwrap()
}

/// Confirms the signature is a real RSA-SHA256 signature over `string_to_sign`.
fn verify(signer: &ServiceAccountRsaSigner, string_to_sign: &str, signature_hex: &str) {
    let signature_bytes = hex::decode(signature_hex).expect("the signature must be hex");
    let signature = Signature::try_from(signature_bytes.as_slice()).expect("a PKCS#1 v1.5 signature");
    let verifying_key = VerifyingKey::<Sha256>::new(signer.public_key());
    verifying_key
        .verify(string_to_sign.as_bytes(), &signature)
        .expect("the signature must verify against the string-to-sign");
}

/// Pulls one query parameter out of a signed URL.
fn param<'a>(url: &'a str, name: &str) -> &'a str {
    let query = url.split_once('?').expect("a signed URL has a query").1;
    query
        .split('&')
        .find_map(|pair| pair.strip_prefix(&format!("{name}=")))
        .unwrap_or_else(|| panic!("`{name}` is missing from {url}"))
}

#[tokio::test]
async fn get_signed_url_is_byte_exact_and_verifies() {
    let signer = signer();
    let request = SignedUrlRequest::get(900, at(0));
    let prepared = prepare(&signer, BUCKET, "tenants/acme/avatars/bob.png", &request).unwrap();

    let expected_canonical_request = "\
GET
/p0d-bucket/tenants/acme/avatars/bob.png
X-Goog-Algorithm=GOOG4-RSA-SHA256&X-Goog-Credential=p0d-test%40example.iam.gserviceaccount.com%2F20261219%2Fauto%2Fstorage%2Fgoog4_request&X-Goog-Date=20261219T000000Z&X-Goog-Expires=900&X-Goog-SignedHeaders=host
host:storage.googleapis.com

host
UNSIGNED-PAYLOAD";
    assert_eq!(prepared.canonical_request, expected_canonical_request);

    let expected_string_to_sign = "\
GOOG4-RSA-SHA256
20261219T000000Z
20261219/auto/storage/goog4_request
3505d7312721cceba8c8b18e327956a37fe1db010bb5c25c244258c6dd96b3b4";
    assert_eq!(prepared.string_to_sign, expected_string_to_sign);

    let url = prepared.sign(&signer);
    let url = url.await.unwrap();

    assert_eq!(param(&url, "X-Goog-Algorithm"), "GOOG4-RSA-SHA256");
    assert_eq!(
        param(&url, "X-Goog-Credential"),
        "p0d-test%40example.iam.gserviceaccount.com%2F20261219%2Fauto%2Fstorage%2Fgoog4_request"
    );
    assert_eq!(param(&url, "X-Goog-Date"), "20261219T000000Z");
    assert_eq!(param(&url, "X-Goog-Expires"), "900");
    assert_eq!(param(&url, "X-Goog-SignedHeaders"), "host");
    assert!(url.starts_with(
        "https://storage.googleapis.com/p0d-bucket/tenants/acme/avatars/bob.png?X-Goog-Algorithm="
    ));

    verify(&signer, expected_string_to_sign, param(&url, "X-Goog-Signature"));
}

#[tokio::test]
async fn put_signed_url_binds_the_content_type() {
    let signer = signer();
    let request = SignedUrlRequest::put(300, "application/pdf", at(0));
    assert_eq!(request.method, SignedMethod::Put);

    let prepared = prepare(&signer, BUCKET, "tenants/acme/uploads/report final.pdf", &request).unwrap();

    assert_eq!(
        prepared.signed_headers,
        vec!["content-type".to_string(), "host".to_string()]
    );
    assert_eq!(param(&prepared.unsigned_url, "X-Goog-SignedHeaders"), "content-type%3Bhost");
    // A space in an object key is `%20`, never `+`, and the path keeps its separators.
    assert!(prepared
        .unsigned_url
        .starts_with("https://storage.googleapis.com/p0d-bucket/tenants/acme/uploads/report%20final.pdf?"));

    let expected_canonical_request = "\
PUT
/p0d-bucket/tenants/acme/uploads/report%20final.pdf
X-Goog-Algorithm=GOOG4-RSA-SHA256&X-Goog-Credential=p0d-test%40example.iam.gserviceaccount.com%2F20261219%2Fauto%2Fstorage%2Fgoog4_request&X-Goog-Date=20261219T000000Z&X-Goog-Expires=300&X-Goog-SignedHeaders=content-type%3Bhost
content-type:application/pdf
host:storage.googleapis.com

content-type;host
UNSIGNED-PAYLOAD";
    assert_eq!(prepared.canonical_request, expected_canonical_request);

    let expected_string_to_sign = "\
GOOG4-RSA-SHA256
20261219T000000Z
20261219/auto/storage/goog4_request
830634323234a0d09ff639866d086cb912883d121f5c6785b23f1e29242011d2";
    assert_eq!(prepared.string_to_sign, expected_string_to_sign);

    let url = prepared.sign(&signer).await.unwrap();
    verify(&signer, expected_string_to_sign, param(&url, "X-Goog-Signature"));
}

#[tokio::test]
async fn content_type_is_refused_for_get() {
    let signer = signer();
    let mut request = SignedUrlRequest::get(60, at(0));
    request.content_type = Some("text/plain".into());
    let error = prepare(&signer, BUCKET, "a.txt", &request).unwrap_err();
    assert!(matches!(error, GcsError::Config(_)), "got {error}");
}

#[tokio::test]
async fn expiration_bounds_match_the_gcs_spec() {
    let signer = signer();
    for rejected in [0, MAX_EXPIRATION_SECONDS + 1] {
        let error = prepare(&signer, BUCKET, "a.txt", &SignedUrlRequest::get(rejected, at(0)))
            .unwrap_err();
        assert!(
            matches!(error, GcsError::ExpirationOutOfRange { seconds } if seconds == rejected),
            "expiration {rejected} must be rejected, got {error}"
        );
    }
    for accepted in [1, MAX_EXPIRATION_SECONDS] {
        let prepared = prepare(&signer, BUCKET, "a.txt", &SignedUrlRequest::get(accepted, at(0)))
            .unwrap_or_else(|error| panic!("expiration {accepted} must be accepted: {error}"));
        assert_eq!(
            param(&prepared.unsigned_url, "X-Goog-Expires"),
            accepted.to_string()
        );
    }
    assert_eq!(MAX_EXPIRATION_SECONDS, 604_800);
}

#[tokio::test]
async fn utf8_and_reserved_characters_are_percent_encoded_per_segment() {
    let signer = signer();
    let object = "tenants/acme/relatórios/1º trimestre + 10% & (final) #1.pdf";
    let prepared = prepare(&signer, BUCKET, object, &SignedUrlRequest::get(60, at(0))).unwrap();

    let uri_line = prepared.canonical_request.lines().nth(1).unwrap();
    assert_eq!(
        uri_line,
        "/p0d-bucket/tenants/acme/relat%C3%B3rios/1%C2%BA%20trimestre%20%2B%2010%25%20%26%20%28final%29%20%231.pdf"
    );
    // Slashes stay literal, so the object stays addressable as a path.
    assert!(uri_line.starts_with("/p0d-bucket/tenants/acme/"));
    assert!(!uri_line.contains('+'), "a space must be %20, never +");
}

#[tokio::test]
async fn virtual_hosted_style_puts_the_bucket_in_the_host() {
    let signer = signer();
    let request = SignedUrlRequest::get(60, at(0)).with_url_style(UrlStyle::VirtualHostedStyle);
    let prepared = prepare(&signer, BUCKET, "tenants/acme/logo.png", &request).unwrap();

    assert_eq!(
        prepared.canonical_request.lines().nth(1).unwrap(),
        "/tenants/acme/logo.png"
    );
    assert!(prepared.canonical_request.contains("\nhost:p0d-bucket.storage.googleapis.com\n"));
    let string_to_sign = prepared.string_to_sign.clone();
    let url = prepared.sign(&signer).await.unwrap();
    assert!(url.starts_with("https://p0d-bucket.storage.googleapis.com/tenants/acme/logo.png?"));
    verify(&signer, &string_to_sign, param(&url, "X-Goog-Signature"));
}

#[tokio::test]
async fn custom_endpoint_signs_the_bare_host_but_keeps_the_port_in_the_url() {
    let signer = signer();
    let request = SignedUrlRequest::get(60, at(0))
        .with_url_style(UrlStyle::CustomEndpoint("http://127.0.0.1:14443".into()));
    let prepared = prepare(&signer, BUCKET, "tenants/acme/logo.png", &request).unwrap();

    assert!(prepared.canonical_request.contains("\nhost:127.0.0.1\n"));
    assert!(prepared
        .unsigned_url
        .starts_with("http://127.0.0.1:14443/p0d-bucket/tenants/acme/logo.png?"));
}

#[tokio::test]
async fn extra_goog_headers_are_signed_in_sorted_order() {
    let signer = signer();
    let request = SignedUrlRequest::get(60, at(0))
        .with_header("x-goog-meta-Tenant", "  acme   corp  ")
        .with_header("x-goog-acl", "private");
    let prepared = prepare(&signer, BUCKET, "a.txt", &request).unwrap();

    assert_eq!(
        prepared.signed_headers,
        vec![
            "host".to_string(),
            "x-goog-acl".to_string(),
            "x-goog-meta-tenant".to_string()
        ]
    );
    assert!(prepared.canonical_request.contains("x-goog-meta-tenant:acme corp\n"));
}

#[tokio::test]
async fn keyless_sign_blob_produces_the_same_signature_as_the_local_key() {
    let local = signer();
    let string_to_sign = "GOOG4-RSA-SHA256\n20261219T000000Z\n20261219/auto/storage/goog4_request\ndeadbeef";
    let expected = local.sign_string_to_sign(string_to_sign.as_bytes()).await.unwrap();

    #[derive(Debug)]
    struct RecordingTransport {
        seen: Mutex<Vec<SignBlobRequest>>,
        response: String,
    }

    #[async_trait::async_trait]
    impl SignBlobTransport for RecordingTransport {
        async fn sign_blob(&self, request: SignBlobRequest) -> gcs_storage::Result<String> {
            self.seen.lock().unwrap().push(request);
            Ok(self.response.clone())
        }
    }

    let transport = Arc::new(RecordingTransport {
        seen: Mutex::new(Vec::new()),
        response: base64_encode(&expected),
    });
    let keyless = IamSignBlobSigner::new(support::TEST_EMAIL, Arc::new(StaticToken::new("token-abc")))
        .with_transport(transport.clone());

    let signature = keyless.sign_string_to_sign(string_to_sign.as_bytes()).await.unwrap();
    assert_eq!(signature, expected, "signBlob must return the same bytes as local signing");

    let seen = transport.seen.lock().unwrap();
    assert_eq!(seen.len(), 1);
    assert_eq!(
        seen[0].url,
        format!(
            "https://iamcredentials.googleapis.com/v1/projects/-/serviceAccounts/{}:signBlob",
            support::TEST_EMAIL
        )
    );
    assert_eq!(seen[0].bearer_token, "token-abc");
    assert_eq!(seen[0].payload_base64, base64_encode(string_to_sign.as_bytes()));
}

#[tokio::test]
async fn keyless_signing_surfaces_iam_failures() {
    struct FailingTransport;

    #[async_trait::async_trait]
    impl SignBlobTransport for FailingTransport {
        async fn sign_blob(&self, _request: SignBlobRequest) -> gcs_storage::Result<String> {
            Err(GcsError::Http { status: 403, message: "PERMISSION_DENIED".into() })
        }
    }

    let keyless = IamSignBlobSigner::new(support::TEST_EMAIL, Arc::new(StaticToken::new("t")))
        .with_transport(Arc::new(FailingTransport));

    let error = keyless.sign_string_to_sign(b"payload").await.unwrap_err();
    assert!(error.to_string().contains("403"), "got {error}");
}

fn base64_encode(bytes: &[u8]) -> String {
    use base64::engine::general_purpose::STANDARD;
    use base64::Engine as _;
    STANDARD.encode(bytes)
}
