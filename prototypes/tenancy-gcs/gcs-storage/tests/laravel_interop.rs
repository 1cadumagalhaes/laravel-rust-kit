//! Proves the driver compiles against `laravel-rust 0.4.0` and coexists with the framework's own
//! storage: the provider binds a `GcsDriver` in the container while `laravel::storage::disk("local")`
//! keeps serving local files.

mod support;

use std::sync::Arc;

use bytes::Bytes;
use gcs_storage::{GcsConfig, GcsDriver, GcsStorageServiceProvider};
use laravel::Application;
use laravel::config::Env;

#[test]
fn gcs_driver_registers_through_a_service_provider() {
    let app = Application::configure()
        .replace_env(Env::default())
        .with_providers(|providers| {
            providers.add(GcsStorageServiceProvider::new(
                GcsConfig::new("p0d-unused-bucket").anonymous(),
            ));
        })
        .create();

    laravel::testing::__run(async move {
        let driver: Arc<GcsDriver> = app.resolve::<GcsDriver>().await.into();
        assert_eq!(driver.bucket(), "p0d-unused-bucket");
        assert_eq!(driver.endpoint(), "https://storage.googleapis.com");

        // `laravel::storage::disk` needs the application scope, exactly as in a handler.
        app.scope(|| async {
            let local = laravel::storage::disk("local").expect("the framework's `local` disk exists");
            local.put("p0d/greeting.txt", "hello from laravel").await.unwrap();
            assert_eq!(
                local.get("p0d/greeting.txt").await.unwrap(),
                Bytes::from_static(b"hello from laravel")
            );
            assert!(local.exists("p0d/greeting.txt").await.unwrap());
            local.delete("p0d/greeting.txt").await.unwrap();
        })
        .await;

        // Both live in the same process, and neither shadows the other.
        assert_eq!(driver.bucket(), "p0d-unused-bucket");
    });
}

#[test]
fn laravel_rejects_the_same_paths_and_reports_the_same_message() {
    let app = Application::configure().replace_env(Env::default()).create();

    laravel::testing::__run(async move {
        let (framework_message, framework_status, ours) = app
            .scope(|| async {
                let local = laravel::storage::disk("local").expect("the `local` disk exists");
                let framework_error = local
                    .put("../escape.txt", "x")
                    .await
                    .expect_err("laravel rejects traversal");

                assert!(framework_error.is::<laravel::storage::InvalidPath>());

                let ours = gcs_storage::tenant_key("acme", "../escape.txt").unwrap_err();
                (framework_error.to_string(), framework_error.status(), ours)
            })
            .await;

        // Our driver reports the identical sentence, so a caller can log or match one shape.
        assert_eq!(ours.to_string(), framework_message);

        // `InvalidPath` has no public constructor in `laravel-rust 0.4.0`, so a third-party driver
        // cannot produce that exact type; it matches the wording and the status instead.
        let converted: laravel::Error = ours.into();
        assert!(!converted.is::<laravel::storage::InvalidPath>());
        assert_eq!(converted.status(), framework_status);
    });
}
