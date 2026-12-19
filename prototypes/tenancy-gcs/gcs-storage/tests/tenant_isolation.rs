//! Tenant scoping and path-traversal rejection, over an in-memory driver.

mod support;

use bytes::Bytes;
use gcs_storage::{GcsError, StorageDriver, TenantScopedDisk};

const TENANT_A: &str = "0192f0c4-7d1a-7c3e-9f1b-2b2d7a1e5c44";
const TENANT_B: &str = "0192f0c4-7d1a-7c3e-9f1b-99aa88bb77cc";

fn disk(account_id: &str) -> TenantScopedDisk<support::MemoryDriver> {
    TenantScopedDisk::new(account_id, support::MemoryDriver::new()).unwrap()
}

/// Two tenant disks over one shared, empty backing store.
fn shared_disks() -> (
    TenantScopedDisk<support::MemoryDriver>,
    TenantScopedDisk<support::MemoryDriver>,
) {
    let shared = support::MemoryDriver::new();
    (
        TenantScopedDisk::new(TENANT_A, shared.clone()).unwrap(),
        TenantScopedDisk::new(TENANT_B, shared).unwrap(),
    )
}

#[tokio::test]
async fn tenant_keys_are_prefixed_with_the_account_id() {
    let disk = disk(TENANT_A);
    disk.put("avatars/bob.png", Bytes::from_static(b"png"), Some("image/png"))
        .await
        .unwrap();

    assert_eq!(disk.key("avatars/bob.png").unwrap(), format!("tenants/{TENANT_A}/avatars/bob.png"));
    assert_eq!(
        disk.driver().keys(),
        vec![format!("tenants/{TENANT_A}/avatars/bob.png")]
    );
}

#[tokio::test]
async fn valid_nested_paths_round_trip() {
    let disk = disk(TENANT_A);
    let path = "reports/2026/12/quarterly summary.csv";
    disk.put(path, Bytes::from_static(b"a,b\n"), Some("text/csv")).await.unwrap();

    assert_eq!(disk.get(path).await.unwrap(), Bytes::from_static(b"a,b\n"));
    assert!(disk.exists(path).await.unwrap());
    assert_eq!(disk.size(path).await.unwrap(), 4);
    assert_eq!(disk.metadata(path).await.unwrap().content_type.as_deref(), Some("text/csv"));

    disk.delete(path).await.unwrap();
    assert!(!disk.exists(path).await.unwrap());
    assert!(disk.get(path).await.unwrap_err().is_not_found());
}

#[tokio::test]
async fn traversal_is_rejected_before_it_reaches_the_driver() {
    let disk = disk(TENANT_A);
    let rejected = [
        "../tenant-b/secret.txt",
        "avatars/../../tenant-b/secret.txt",
        "/tenants/tenant-b/secret.txt",
        "avatars\\..\\..\\secret.txt",
        "avatars/bob\0.png",
        "..",
    ];

    for path in rejected {
        let error = disk.put(path, Bytes::from_static(b"x"), None).await.unwrap_err();
        assert!(
            matches!(error, GcsError::InvalidPath { .. }),
            "`{path}` should be rejected, got {error}"
        );
    }

    assert!(disk.driver().keys().is_empty(), "no write may reach the driver");
}

#[test]
fn invalid_paths_report_laravel_wording() {
    let error = gcs_storage::tenant_key(TENANT_A, "../x").unwrap_err();
    assert_eq!(
        error.to_string(),
        "the storage path `../x` is invalid: parent traversal is forbidden"
    );
    assert_eq!(error.path(), Some("../x"));
    assert_eq!(error.reason(), Some("parent traversal is forbidden"));
}

#[tokio::test]
async fn tenant_a_cannot_read_tenant_b_objects() {
    let (a, b) = shared_disks();

    b.put("payroll/salaries.csv", Bytes::from_static(b"secret"), Some("text/csv"))
        .await
        .unwrap();

    // The same relative path resolves under a different prefix, so it simply isn't there.
    assert!(!a.exists("payroll/salaries.csv").await.unwrap());
    let error = a.get("payroll/salaries.csv").await.unwrap_err();
    assert!(error.is_not_found());

    // And no path shape can reach across: the scope is applied, never parsed from the input.
    for escape in ["../0192f0c4-7d1a-7c3e-9f1b-99aa88bb77cc/payroll/salaries.csv", "/payroll/salaries.csv"] {
        assert!(matches!(
            a.get(escape).await.unwrap_err(),
            GcsError::InvalidPath { .. }
        ));
    }

    assert_eq!(b.get("payroll/salaries.csv").await.unwrap(), Bytes::from_static(b"secret"));
}

#[tokio::test]
async fn listing_is_scoped_and_keys_come_back_relative() {
    let (a, b) = shared_disks();

    a.put("avatars/one.png", Bytes::from_static(b"1"), None).await.unwrap();
    a.put("avatars/two.png", Bytes::from_static(b"22"), None).await.unwrap();
    a.put("docs/readme.txt", Bytes::from_static(b"333"), None).await.unwrap();
    b.put("avatars/other.png", Bytes::from_static(b"4444"), None).await.unwrap();

    let avatars = a.list("avatars").await.unwrap();
    assert_eq!(
        avatars.iter().map(|o| o.key.as_str()).collect::<Vec<_>>(),
        vec!["avatars/one.png", "avatars/two.png"]
    );

    let everything = a.list("").await.unwrap();
    assert_eq!(everything.len(), 3, "tenant B's object must not appear");
    assert!(everything.iter().all(|o| !o.key.contains(TENANT_B)));
}

#[tokio::test]
async fn percent_encoded_traversal_is_literal_and_never_resolves_across_tenants() {
    let (a, b) = shared_disks();
    b.put("secret.txt", Bytes::from_static(b"tenant-b"), None).await.unwrap();
    a.put("%2e%2e/secret.txt", Bytes::from_static(b"literal"), None)
        .await
        .unwrap();
    a.put("..%2fsecret.txt", Bytes::from_static(b"also-literal"), None)
        .await
        .unwrap();

    let tenant_a_keys: Vec<String> = a
        .driver()
        .keys()
        .into_iter()
        .filter(|key| key.starts_with(&format!("tenants/{TENANT_A}/")))
        .collect();
    assert_eq!(
        tenant_a_keys,
        vec![
            format!("tenants/{TENANT_A}/%2e%2e/secret.txt"),
            format!("tenants/{TENANT_A}/..%2fsecret.txt"),
        ]
    );
    assert_eq!(
        a.get("%2e%2e/secret.txt").await.unwrap(),
        Bytes::from_static(b"literal")
    );
    assert_eq!(
        a.get("..%2fsecret.txt").await.unwrap(),
        Bytes::from_static(b"also-literal")
    );
    assert_eq!(b.get("secret.txt").await.unwrap(), Bytes::from_static(b"tenant-b"));
    assert!(
        !a.exists("secret.txt").await.unwrap(),
        "encoded traversal must not resolve to a plain key"
    );

    // On the wire the JSON API percent-encodes the whole key, so the literal `%` becomes `%25`:
    // `%2e%2e` is sent as `%252e%252e` and `..%2f` as `..%252f`. The server sees text, not dots.
    let wire_dotdot =
        gcs_storage::path::percent_encode(&a.key("%2e%2e/secret.txt").unwrap(), false);
    assert!(wire_dotdot.contains("%252e%252e"), "got {wire_dotdot}");
    let wire_slash =
        gcs_storage::path::percent_encode(&a.key("..%2fsecret.txt").unwrap(), false);
    assert!(wire_slash.contains("..%252f"), "got {wire_slash}");
}

#[test]
fn account_ids_must_be_one_segment() {
    assert!(TenantScopedDisk::new("", support::MemoryDriver::new()).is_err());
    assert!(TenantScopedDisk::new("..", support::MemoryDriver::new()).is_err());
    assert!(TenantScopedDisk::new("a/b", support::MemoryDriver::new()).is_err());
    assert!(TenantScopedDisk::new(TENANT_A, support::MemoryDriver::new()).is_ok());
}

#[tokio::test]
async fn laravel_error_conversion_keeps_the_status() {
    let invalid: laravel::Error = gcs_storage::tenant_key(TENANT_A, "../x").unwrap_err().into();
    assert_eq!(invalid.status().as_u16(), 500, "matches laravel::storage::InvalidPath");
    assert!(invalid.is::<GcsError>());

    let missing: laravel::Error = GcsError::NotFound { path: "a".into() }.into();
    assert_eq!(missing.status().as_u16(), 404);
}
