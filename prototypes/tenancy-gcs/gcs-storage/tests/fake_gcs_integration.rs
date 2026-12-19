//! Integration tests against a real `fake-gcs-server` on `127.0.0.1:14443`.
//!
//! Start it with:
//!
//! ```text
//! docker run -d --name p0d-fake-gcs-14443 -p 127.0.0.1:14443:4443 \
//!   fsouza/fake-gcs-server -scheme http -port 4443 -external-url http://127.0.0.1:14443
//! ```
//!
//! `fake-gcs-server` neither validates the RSA signature on a V4 signed URL nor enforces the
//! OAuth token, so this file proves the data path (create/read/metadata/list/delete and tenant
//! isolation) and only inspects the signed URL's shape. Signature soundness is proven
//! cryptographically in `tests/v4_signed_urls.rs`.

mod support;

use std::sync::Arc;

use bytes::Bytes;
use gcs_storage::v4::SignedUrlRequest;
use gcs_storage::{
    GcsConfig, GcsDriver, GcsError, ServiceAccountRsaSigner, StorageDriver, TenantScopedDisk,
    UrlStyle,
};

const ENDPOINT: &str = "http://127.0.0.1:14443";
/// Each test gets its own bucket, so the three run in parallel without racing.
const BUCKET_ROUNDTRIP: &str = "p0d-gcs-roundtrip";
const BUCKET_TENANTS: &str = "p0d-gcs-tenants";
const BUCKET_SIGNED: &str = "p0d-gcs-signed";
const TENANT_A: &str = "0192f0c4-7d1a-7c3e-9f1b-2b2d7a1e5c44";
const TENANT_B: &str = "0192f0c4-7d1a-7c3e-9f1b-99aa88bb77cc";

fn client() -> reqwest::Client {
    reqwest::Client::new()
}

/// Returns false when the emulator isn't reachable, so the suite can run without Docker.
async fn emulator_is_up() -> bool {
    match client().get(format!("{ENDPOINT}/storage/v1/b?project=test")).send().await {
        Ok(response) => response.status().is_success(),
        Err(_) => false,
    }
}

/// Empties and recreates a private bucket, so a rerun starts from nothing.
async fn reset_bucket(bucket: &str) {
    let http = client();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(6);
    let mut delay = std::time::Duration::from_millis(20);
    loop {
        let response = http
            .post(format!("{ENDPOINT}/storage/v1/b?project=p0d"))
            .json(&serde_json::json!({ "name": bucket }))
            .send()
            .await
            .expect("the emulator must accept a bucket creation");
        if response.status().is_success() {
            return;
        }
        // A bucket left over from an earlier run: empty it, delete it, and try again.
        let listed: serde_json::Value = http
            .get(format!("{ENDPOINT}/storage/v1/b/{bucket}/o"))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap_or(serde_json::Value::Null);
        for object in listed["items"].as_array().cloned().unwrap_or_default() {
            if let Some(name) = object["name"].as_str() {
                let _ = http
                    .delete(format!(
                        "{ENDPOINT}/storage/v1/b/{bucket}/o/{}",
                        name.replace('/', "%2F")
                    ))
                    .send()
                    .await;
            }
        }
        let _ = http.delete(format!("{ENDPOINT}/storage/v1/b/{bucket}")).send().await;
        if std::time::Instant::now() > deadline {
            panic!(
                "the bucket `{bucket}` couldn't be reset: {}",
                response.text().await.unwrap_or_default()
            );
        }
        tokio::time::sleep(delay).await;
        delay = (delay * 2).min(std::time::Duration::from_millis(500));
    }
}

fn driver(bucket: &str) -> GcsDriver {
    let signer = ServiceAccountRsaSigner::from_pem(support::TEST_EMAIL, support::TEST_KEY_PEM).unwrap();
    GcsDriver::new(
        GcsConfig::new(bucket)
            .endpoint(ENDPOINT)
            .anonymous()
            .signer(Arc::new(signer))
            .url_style(UrlStyle::CustomEndpoint(ENDPOINT.into())),
    )
    .unwrap()
}

/// Fails loudly when the emulator is missing, so a green run never means "nothing ran". Set
/// `P0D_ALLOW_SKIP_GCS=1` to opt out on a machine that can't run Docker.
macro_rules! require_emulator {
    ($bucket:expr) => {
        if !emulator_is_up().await {
            assert!(
                std::env::var_os("P0D_ALLOW_SKIP_GCS").is_some(),
                "no fake-gcs-server on {ENDPOINT}. Start it with:\n  docker run -d --name p0d-fake-gcs-14443 \
                 -p 127.0.0.1:14443:4443 fsouza/fake-gcs-server -scheme http -port 4443 \
                 -external-url {ENDPOINT}\nor set P0D_ALLOW_SKIP_GCS=1 to skip these tests."
            );
            eprintln!("SKIPPED: P0D_ALLOW_SKIP_GCS is set and no fake-gcs-server answers on {ENDPOINT}");
            return;
        }
        reset_bucket($bucket).await;
    };
}

#[tokio::test]
async fn put_get_exists_metadata_list_delete_round_trip() {
    require_emulator!(BUCKET_ROUNDTRIP);
    let driver = driver(BUCKET_ROUNDTRIP);

    // Text, then binary: the roundtrip must be byte-exact, including NUL bytes.
    driver
        .put("tenants/acme/docs/notes.txt", Bytes::from_static(b"hello gcs\n"), Some("text/plain"))
        .await
        .unwrap();
    assert_eq!(
        driver.get("tenants/acme/docs/notes.txt").await.unwrap(),
        Bytes::from_static(b"hello gcs\n")
    );

    let binary: Vec<u8> = (0..=255u8).collect();
    driver
        .put("tenants/acme/blobs/all-bytes.bin", Bytes::from(binary.clone()), Some("application/octet-stream"))
        .await
        .unwrap();
    assert_eq!(
        driver.get("tenants/acme/blobs/all-bytes.bin").await.unwrap().as_ref(),
        binary.as_slice()
    );

    // Metadata carries the size the emulator recorded.
    let metadata = driver.metadata("tenants/acme/blobs/all-bytes.bin").await.unwrap();
    assert_eq!(metadata.size, binary.len() as u64);
    assert_eq!(metadata.key, "tenants/acme/blobs/all-bytes.bin");
    assert_eq!(driver.size("tenants/acme/blobs/all-bytes.bin").await.unwrap(), 256);

    // exists: true, then false after a delete.
    assert!(driver.exists("tenants/acme/docs/notes.txt").await.unwrap());
    assert!(!driver.exists("tenants/acme/docs/missing.txt").await.unwrap());

    // Prefix listing sees both objects, sorted.
    let listed = driver.list("tenants/acme/blobs").await.unwrap();
    assert_eq!(
        listed.iter().map(|o| o.key.as_str()).collect::<Vec<_>>(),
        vec!["tenants/acme/blobs/all-bytes.bin"]
    );

    // Streaming reads the same bytes.
    {
        use futures_util::StreamExt as _;
        let mut stream = driver.get_stream("tenants/acme/blobs/all-bytes.bin").await.unwrap();
        let mut collected = Vec::new();
        while let Some(chunk) = stream.next().await {
            collected.extend_from_slice(&chunk.unwrap());
        }
        assert_eq!(collected, binary);
    }

    driver.delete("tenants/acme/docs/notes.txt").await.unwrap();
    assert!(!driver.exists("tenants/acme/docs/notes.txt").await.unwrap());
    let error = driver.get("tenants/acme/docs/notes.txt").await.unwrap_err();
    assert!(matches!(error, GcsError::NotFound { .. }), "got {error}");

    // Deleting a missing object is not an error, matching `laravel::storage`.
    driver.delete("tenants/acme/docs/notes.txt").await.unwrap();
}

#[tokio::test]
async fn tenants_are_isolated_on_real_objects() {
    require_emulator!(BUCKET_TENANTS);
    let driver = driver(BUCKET_TENANTS);

    let a = TenantScopedDisk::new(TENANT_A, driver.clone()).unwrap();
    let b = TenantScopedDisk::new(TENANT_B, driver.clone()).unwrap();

    a.put("contracts/msa.pdf", Bytes::from_static(b"tenant-a"), Some("application/pdf"))
        .await
        .unwrap();
    b.put("contracts/msa.pdf", Bytes::from_static(b"tenant-b"), Some("application/pdf"))
        .await
        .unwrap();

    // Same relative key, different bytes: the prefix is what separates them.
    assert_eq!(a.get("contracts/msa.pdf").await.unwrap(), Bytes::from_static(b"tenant-a"));
    assert_eq!(b.get("contracts/msa.pdf").await.unwrap(), Bytes::from_static(b"tenant-b"));

    // Tenant A can't reach across, neither by traversal nor by absolute key.
    for escape in ["../0192f0c4-7d1a-7c3e-9f1b-99aa88bb77cc/contracts/msa.pdf", "/contracts/msa.pdf"] {
        let error = a.get(escape).await.unwrap_err();
        assert!(matches!(error, GcsError::InvalidPath { .. }), "`{escape}` gave {error}");
    }

    let listed = a.list("").await.unwrap();
    assert_eq!(
        listed.iter().map(|o| o.key.as_str()).collect::<Vec<_>>(),
        vec!["contracts/msa.pdf"],
        "listing must not leak tenant B"
    );

    // The bucket is private: it exists and holds the objects, with no ACL work from the driver.
    let bucket: serde_json::Value = client()
        .get(format!("{ENDPOINT}/storage/v1/b/{BUCKET_TENANTS}"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(bucket["name"], BUCKET_TENANTS);
    let raw_objects: serde_json::Value = client()
        .get(format!("{ENDPOINT}/storage/v1/b/{BUCKET_TENANTS}/o?prefix=tenants/"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(raw_objects["items"].as_array().unwrap().len(), 2);
}

#[tokio::test]
async fn signed_url_points_at_the_emulator_bucket_and_object() {
    require_emulator!(BUCKET_SIGNED);
    let driver = driver(BUCKET_SIGNED);
    let disk = TenantScopedDisk::new(TENANT_A, driver.clone()).unwrap();

    disk.put("avatars/bob.png", Bytes::from_static(b"png"), Some("image/png"))
        .await
        .unwrap();

    // No per-request url_style: the driver's `GcsConfig::url_style` (CustomEndpoint) applies.
    let url = disk
        .signed_url("avatars/bob.png", SignedUrlRequest::get(600, chrono::Utc::now()))
        .await
        .unwrap();

    let expected_prefix = format!("{ENDPOINT}/{BUCKET_SIGNED}/tenants/{TENANT_A}/avatars/bob.png?X-Goog-Algorithm=GOOG4-RSA-SHA256");
    assert!(url.starts_with(&expected_prefix), "got {url}");
    assert!(url.contains("&X-Goog-Expires=600&"));
    assert!(url.contains("X-Goog-SignedHeaders=host"));
    assert!(url.contains("&X-Goog-Signature="));

    // A request-level style still overrides the config's default.
    let overridden = disk
        .signed_url(
            "avatars/bob.png",
            SignedUrlRequest::get(600, chrono::Utc::now()).with_url_style(UrlStyle::PathStyle),
        )
        .await
        .unwrap();
    assert!(
        overridden.starts_with(&format!(
            "https://storage.googleapis.com/{BUCKET_SIGNED}/tenants/{TENANT_A}/avatars/bob.png?"
        )),
        "got {overridden}"
    );

    // The emulator ignores the signature, which is exactly why the cryptographic check lives in
    // `tests/v4_signed_urls.rs`: this only proves the URL addresses the right object.
    let response = client()
        .get(format!("{ENDPOINT}/storage/v1/b/{BUCKET_SIGNED}/o/{}?alt=media", urlencoding(&format!("tenants/{TENANT_A}/avatars/bob.png"))))
        .send()
        .await
        .unwrap();
    assert_eq!(response.bytes().await.unwrap(), Bytes::from_static(b"png"));
}

fn urlencoding(value: &str) -> String {
    value.replace('%', "%25").replace('/', "%2F")
}
