//! Conformance against Google's published V4 signed URL test vectors.
//!
//! `tests/fixtures/conformance/v4_signatures.json` is Google's `v4_signatures.json`, the suite
//! every GCS SDK runs, with the matching dummy service-account key. Both files are taken
//! verbatim from `googleapis/google-cloud-rust` (`google-cloud-storage/src/storage/conformance/`,
//! Apache-2.0). The key is a published **test** key: it protects nothing.
//!
//! Each vector pins the exact URL, canonical request, and string-to-sign that GCS expects, so
//! passing this file is stronger evidence than any assertion this crate could invent.

use chrono::{DateTime, Utc};
use gcs_storage::v4::prepare;
use gcs_storage::{ServiceAccountRsaSigner, SignedMethod, SignedUrlRequest, UrlStyle};
use serde::Deserialize;

const VECTORS: &str = include_str!("../tests/fixtures/conformance/v4_signatures.json");
const KEY_PEM: &str = include_str!("../tests/fixtures/conformance/TEST-ONLY-service-account-key.pem");
const CLIENT_EMAIL: &str = "test-iam-credentials@dummy-project-id.iam.gserviceaccount.com";

#[derive(Debug, Deserialize)]
struct Suite {
    #[serde(rename = "signingV4Tests")]
    signing_v4_tests: Vec<Vector>,
}

#[derive(Debug, Deserialize)]
struct Vector {
    description: String,
    bucket: String,
    #[serde(default)]
    object: Option<String>,
    method: String,
    expiration: u64,
    timestamp: String,
    #[serde(default)]
    headers: Option<serde_json::Map<String, serde_json::Value>>,
    #[serde(default, rename = "queryParameters")]
    query_parameters: Option<serde_json::Map<String, serde_json::Value>>,
    #[serde(default, rename = "urlStyle")]
    url_style: Option<String>,
    #[serde(default, rename = "expectedUrl")]
    expected_url: Option<String>,
    #[serde(default, rename = "expectedCanonicalRequest")]
    expected_canonical_request: Option<String>,
    #[serde(default, rename = "expectedStringToSign")]
    expected_string_to_sign: Option<String>,
    // Vectors that need a feature this prototype deliberately doesn't implement.
    #[serde(default, rename = "emulatorHostname")]
    emulator_hostname: Option<String>,
    #[serde(default)]
    hostname: Option<String>,
    #[serde(default, rename = "bucketBoundHostname")]
    bucket_bound_hostname: Option<String>,
    #[serde(default, rename = "universeDomain")]
    universe_domain: Option<String>,
    #[serde(default, rename = "clientEndpoint")]
    client_endpoint: Option<String>,
}

fn signer() -> ServiceAccountRsaSigner {
    ServiceAccountRsaSigner::from_pem(CLIENT_EMAIL, KEY_PEM).expect("the fixture key parses")
}

/// The vectors this prototype can express: no emulator host, no alternate universe, no custom
/// endpoint, and an expected URL to compare against.
fn is_in_scope(vector: &Vector) -> bool {
    vector.expected_url.is_some()
        // The emulator host only matters when no client endpoint overrides it.
        && (vector.emulator_hostname.is_none() || vector.client_endpoint.is_some())
        && vector.hostname.is_none()
        && vector.bucket_bound_hostname.is_none()
        && vector.universe_domain.is_none()
        && matches!(
            vector.url_style.as_deref(),
            None | Some("PATH_STYLE") | Some("VIRTUAL_HOSTED_STYLE")
        )
        && matches!(vector.method.as_str(), "GET" | "PUT")
}

#[tokio::test]
async fn google_conformance_vectors_pass() {
    let suite: Suite = serde_json::from_str(VECTORS).expect("the conformance suite parses");
    assert_eq!(suite.signing_v4_tests.len(), 29, "the vendored suite is complete");

    let signer = signer();
    let mut checked = 0;
    let mut skipped = Vec::new();

    for vector in &suite.signing_v4_tests {
        if !is_in_scope(vector) {
            skipped.push(vector.description.clone());
            continue;
        }

        let timestamp = DateTime::parse_from_rfc3339(&vector.timestamp)
            .expect("a timestamp")
            .with_timezone(&Utc);
        let object = vector.object.clone().unwrap_or_default();
        let style = match (vector.url_style.as_deref(), vector.client_endpoint.as_deref()) {
            (Some("VIRTUAL_HOSTED_STYLE"), _) => UrlStyle::VirtualHostedStyle,
            (_, Some(endpoint)) => UrlStyle::CustomEndpoint(endpoint.to_owned()),
            _ => UrlStyle::PathStyle,
        };
        let mut request = SignedUrlRequest::get(vector.expiration, timestamp);
        request.method = match vector.method.as_str() {
            "PUT" => SignedMethod::Put,
            _ => SignedMethod::Get,
        };
        request.url_style = Some(style);

        // A vector's headers replace the defaults, except `host`, which signing adds.
        for (name, value) in vector.headers.iter().flatten() {
            let lowered = name.to_ascii_lowercase();
            if lowered == "host" {
                continue;
            }
            let value = value.as_str().unwrap_or_default();
            if lowered == "content-type" {
                request.content_type = Some(value.to_owned());
            } else {
                request.extra_headers.push((name.clone(), value.to_owned()));
            }
        }
        for (name, value) in vector.query_parameters.iter().flatten() {
            request
                .extra_query
                .push((name.clone(), value.as_str().unwrap_or_default().to_owned()));
        }

        let prepared = prepare(&signer, &vector.bucket, &object, &request)
            .unwrap_or_else(|error| panic!("`{}` failed to prepare: {error}", vector.description));

        assert_eq!(
            prepared.canonical_request,
            vector.expected_canonical_request.clone().unwrap_or_default(),
            "canonical request for `{}`",
            vector.description
        );
        assert_eq!(
            prepared.string_to_sign,
            vector.expected_string_to_sign.clone().unwrap_or_default(),
            "string-to-sign for `{}`",
            vector.description
        );

        // The signature is deterministic for the same key and string-to-sign, so the whole URL,
        // signature included, must match Google's expectation byte for byte.
        let url = prepared.sign(&signer).await.expect("it signs");
        assert_eq!(url, vector.expected_url.clone().unwrap_or_default(), "url for `{}`", vector.description);

        checked += 1;
    }

    println!("conformance: {checked} vectors matched byte for byte");
    println!("conformance: {} vectors out of scope: {skipped:?}", skipped.len());
    assert!(checked >= 20, "expected at least 20 in-scope vectors, ran {checked}");
}

#[test]
fn signed_method_strings_are_uppercase() {
    assert_eq!(SignedMethod::Get.as_str(), "GET");
    assert_eq!(SignedMethod::Put.as_str(), "PUT");
}
