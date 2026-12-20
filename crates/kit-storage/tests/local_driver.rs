//! Local storage driver tests: traversal, symlinks, atomic writes, list isolation,
//! HMAC signed URLs, and tenant isolation.

use std::os::unix::fs::symlink;

use bytes::Bytes;
use kit_core::storage::{
    SignedUrlMethod, SignedUrlOptions, StorageDriver, StorageError, TenantScopedStorage,
};
use kit_core::tenancy::AccountId;
use kit_storage::local::{LocalStorageConfig, LocalStorageDriver};
use kit_storage::shared::SharedStorageDriver;
use futures_util::StreamExt;
use tempfile::TempDir;

fn driver_at(root: &std::path::Path) -> LocalStorageDriver {
    LocalStorageDriver::new(LocalStorageConfig::new(
        root,
        "test-signing-secret",
        "http://localhost:8000",
    ))
    .expect("driver")
}

fn query_of(url: &str) -> &str {
    url.split_once('?').expect("query string").1
}

#[tokio::test]
async fn local_driver_hardening_streaming_listing_and_signed_urls() {
    let temp = TempDir::new().expect("tempdir");
    let root = temp.path().join("root");
    let outside = temp.path().join("outside");
    std::fs::create_dir_all(&outside).expect("outside dir");
    std::fs::write(outside.join("secret.txt"), b"outside-secret").expect("outside file");

    let driver = driver_at(&root);
    let shared = SharedStorageDriver::from_local(driver.clone());

    // Traversal rejection across operations.
    for bad in ["../escape.txt", "/etc/passwd", "a/../../b", "a\\b", ".laravel-storage-x"] {
        assert!(
            matches!(driver.put(bad, Bytes::from_static(b"x"), None).await, Err(StorageError::InvalidPath { .. })),
            "put({bad}) must reject invalid paths"
        );
        assert!(matches!(driver.get(bad).await, Err(StorageError::InvalidPath { .. })));
        assert!(matches!(driver.metadata(bad).await, Err(StorageError::InvalidPath { .. })));
        assert!(matches!(driver.delete(bad).await, Err(StorageError::InvalidPath { .. })));
    }

    // Symlink pointing outside the root: every operation rejects it and never reads through it.
    let file_link = root.join("leak.txt");
    symlink(outside.join("secret.txt"), &file_link).expect("symlink file");
    let dir_link = root.join("escape-dir");
    symlink(&outside, &dir_link).expect("symlink dir");

    for key in ["leak.txt", "escape-dir/secret.txt"] {
        assert!(matches!(driver.get(key).await, Err(StorageError::InvalidPath { .. })));
        assert!(matches!(driver.get_stream(key).await, Err(StorageError::InvalidPath { .. })));
        assert!(matches!(driver.metadata(key).await, Err(StorageError::InvalidPath { .. })));
        assert!(matches!(driver.exists(key).await, Err(StorageError::InvalidPath { .. })));
        assert!(matches!(driver.delete(key).await, Err(StorageError::InvalidPath { .. })));
        assert!(matches!(
            driver.put(key, Bytes::from_static(b"pwn"), None).await,
            Err(StorageError::InvalidPath { .. })
        ));
    }
    assert!(matches!(
        driver.put("escape-dir/new.txt", Bytes::from_static(b"pwn"), None).await,
        Err(StorageError::InvalidPath { .. })
    ));
    // list never follows or leaks symlinks.
    let listed = driver.list("").await.expect("list root");
    assert!(listed.is_empty(), "symlinks must be skipped, got {listed:?}");

    // Atomic write, metadata, overwrite, and no leftover temp files.
    driver
        .put("dir/a.txt", Bytes::from_static(b"hello"), Some("text/plain"))
        .await
        .expect("put");
    assert_eq!(std::fs::read(root.join("dir/a.txt")).expect("read"), b"hello");
    let meta = driver.metadata("dir/a.txt").await.expect("metadata");
    assert_eq!(meta.key, "dir/a.txt");
    assert_eq!(meta.size, 5);
    assert_eq!(meta.content_type.as_deref(), Some("text/plain"));
    assert_eq!(meta.md5_hash.as_deref(), Some("XUFAKrxLKna5cZ2REBfFkg=="));
    assert!(meta.updated.is_some());
    let entries: Vec<_> = std::fs::read_dir(root.join("dir"))
        .expect("read dir")
        .map(|entry| entry.expect("entry").file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(entries, vec!["a.txt".to_owned()], "no temp files left: {entries:?}");

    driver
        .put("dir/a.txt", Bytes::from_static(b"replaced-body"), Some("text/markdown"))
        .await
        .expect("overwrite");
    assert_eq!(driver.get("dir/a.txt").await.expect("get"), Bytes::from_static(b"replaced-body"));
    assert_eq!(driver.metadata("dir/a.txt").await.expect("meta").size, 13);
    assert!(driver.exists("dir/a.txt").await.expect("exists"));
    assert!(!driver.exists("dir/missing.txt").await.expect("exists missing"));

    // Streaming.
    let mut stream = driver.get_stream("dir/a.txt").await.expect("stream");
    let mut collected = Vec::new();
    while let Some(chunk) = stream.next().await {
        collected.extend_from_slice(&chunk.expect("chunk"));
    }
    assert_eq!(collected, b"replaced-body");

    // Trailing slash prefix isolation: dir/ must not match dir2/.
    driver.put("dir2/b.txt", Bytes::from_static(b"b"), None).await.expect("put dir2");
    driver.put("dir/c.txt", Bytes::from_static(b"c"), None).await.expect("put dir c");
    let dir_listing = driver.list("dir/").await.expect("list dir/");
    let keys: Vec<_> = dir_listing.iter().map(|item| item.key.as_str()).collect();
    assert_eq!(keys, vec!["dir/a.txt", "dir/c.txt"], "dir/ must not match dir2/");
    let root_listing = driver.list("").await.expect("list all");
    assert!(root_listing.iter().all(|item| !item.key.contains(".laravel-storage-")));
    assert_eq!(root_listing.len(), 3);

    // Delete cleans file + metadata.
    driver.delete("dir/a.txt").await.expect("delete");
    assert!(matches!(driver.get("dir/a.txt").await, Err(StorageError::NotFound { .. })));
    assert!(matches!(driver.delete("dir/a.txt").await, Err(StorageError::NotFound { .. })));
    let entries: Vec<_> = std::fs::read_dir(root.join("dir"))
        .expect("read dir")
        .map(|entry| entry.expect("entry").file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(entries, vec!["c.txt".to_owned()]);

    // HMAC signed URL verification: GET.
    let get_options = SignedUrlOptions::new(SignedUrlMethod::Get, 60).expect("get options");
    let url = driver.sign_at("dir/c.txt", &get_options, 1_000).expect("sign get");
    assert!(url.starts_with("http://localhost:8000/storage/signed?"));
    let query = query_of(&url);
    let verified = driver.verify_at("GET", query, None, 1_010).expect("verify get");
    assert_eq!(verified.key, "dir/c.txt");
    assert_eq!(verified.method, SignedUrlMethod::Get);
    assert_eq!(verified.expires_at_secs, 1_060);

    // Tampered signature, key, wrong method, expiry.
    let tampered_sig = query.replace("sig=", "sig=0");
    assert!(matches!(
        driver.verify_at("GET", &tampered_sig, None, 1_010),
        Err(StorageError::Unauthorized(_))
    ));
    let tampered_key = query.replace("key=dir", "key=dir2");
    assert!(matches!(
        driver.verify_at("GET", &tampered_key, None, 1_010),
        Err(StorageError::Unauthorized(_))
    ));
    assert!(matches!(
        driver.verify_at("PUT", query, None, 1_010),
        Err(StorageError::Unauthorized(_))
    ));
    assert!(matches!(
        driver.verify_at("GET", query, None, 1_060),
        Err(StorageError::Unauthorized(_))
    ));

    // Signed PUT binds Content-Type.
    let put_options = SignedUrlOptions::new(SignedUrlMethod::Put, 120)
        .expect("put options")
        .with_content_type("text/plain");
    let put_url = driver.sign_at("dir/upload.txt", &put_options, 2_000).expect("sign put");
    let put_query = query_of(&put_url);
    let verified_put = driver
        .verify_at("PUT", put_query, Some("text/plain"), 2_010)
        .expect("verify put");
    assert_eq!(verified_put.method, SignedUrlMethod::Put);
    assert_eq!(verified_put.content_type.as_deref(), Some("text/plain"));
    assert!(matches!(
        driver.verify_at("PUT", put_query, Some("image/png"), 2_010),
        Err(StorageError::Unauthorized(_))
    ));
    assert!(matches!(
        driver.verify_at("PUT", put_query, None, 2_010),
        Err(StorageError::Unauthorized(_))
    ));

    // TTL bounds.
    assert!(matches!(
        SignedUrlOptions::new(SignedUrlMethod::Get, 0),
        Err(StorageError::ExpirationOutOfRange { seconds: 0 })
    ));
    assert!(matches!(
        SignedUrlOptions::new(SignedUrlMethod::Get, 604_801),
        Err(StorageError::ExpirationOutOfRange { seconds: 604_801 })
    ));

    // TenantScopedStorage isolation on a shared driver.
    let account_a = AccountId::new();
    let account_b = AccountId::new();
    let scoped_a = TenantScopedStorage::new(account_a, shared.clone());
    let scoped_b = TenantScopedStorage::new(account_b, shared.clone());
    scoped_a
        .put("shared-name.txt", Bytes::from_static(b"tenant-a"), Some("text/plain"))
        .await
        .expect("tenant a put");
    assert!(matches!(
        scoped_b.get("shared-name.txt").await,
        Err(StorageError::NotFound { .. })
    ));
    let b_listing = scoped_b.list("").await.expect("tenant b list");
    assert!(b_listing.is_empty(), "tenant B must not see tenant A objects");
    let a_listing = scoped_a.list("").await.expect("tenant a list");
    assert_eq!(a_listing.len(), 1);
    assert_eq!(a_listing[0].key, "shared-name.txt");
    assert_eq!(scoped_a.get("shared-name.txt").await.expect("a get"), Bytes::from_static(b"tenant-a"));
}
