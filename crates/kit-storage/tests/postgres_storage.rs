//! Real PostgreSQL 17 storage tests: RLS, StorageService, HTTP RBAC + signed
//! URL routes, privacy hook, provider boot, and TypeScript export determinism.

use std::collections::BTreeMap;
use std::fs;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use bytes::Bytes;
use kit_core::extensions::{
    AuditError, AuditEvent, AuditHook, AuditRegistry, PrivacyHook, PrivacySubject,
};
use kit_core::provider::{KitCoreBootState, KitCoreServiceProvider};
use kit_core::registries::{
    ModuleRegistry, NavigationRegistry, PageContractRegistry, PermissionRegistry,
};
use kit_core::storage::{SignedUrlMethod, SignedUrlOptions, StorageDriver};
use kit_core::tenancy::{AccountId, AccountKind, AccountRole, ActorContext, TenantContext, UserId};
use kit_storage::{
    MODULE_ID, PERM_STORAGE_DELETE, PERM_STORAGE_READ, PERM_STORAGE_WRITE, STORAGE_TYPE_FILES,
    StorageConfig, StoragePrivacyHook, StorageService, StorageServiceProvider,
    export_storage_types,
};
use kit_storage::local::{LocalStorageConfig, LocalStorageDriver};
use kit_storage::shared::SharedStorageDriver;
use laravel::config::Env;
use laravel::config::database::ConnectionConfig;
use laravel::crypt::{Cipher, Encrypter};
use laravel::http::{Middleware, Next, Request, Response, StatusCode};
use laravel::testing::{MakesConsoleRequests, MakesHttpRequests};
use laravel::{Application, db};
use serde_json::json;
use tempfile::TempDir;
use tokio::sync::Mutex as AsyncMutex;
use uuid::Uuid;

static PG_LOCK: AsyncMutex<()> = AsyncMutex::const_new(());

fn pg_port() -> String {
    std::env::var("KIT_PG_PORT")
        .ok()
        .map(|port| port.trim().to_owned())
        .filter(|port| !port.is_empty())
        .unwrap_or_else(|| "55451".to_owned())
}

fn super_db_url() -> String {
    format!(
        "postgres://postgres:postgres@127.0.0.1:{}/kit_storage_test",
        pg_port()
    )
}

fn admin_db_url() -> String {
    format!(
        "postgres://migrator_admin:migrator_pass@127.0.0.1:{}/kit_storage_test",
        pg_port()
    )
}

fn app_db_url() -> String {
    format!(
        "postgres://app_user:app_pass@127.0.0.1:{}/kit_storage_test",
        pg_port()
    )
}

fn sqlstate(error: &laravel::Error) -> Option<String> {
    error
        .downcast_ref::<db::DatabaseError>()?
        .as_server_error()?
        .code
        .clone()
}

#[derive(Debug, Default)]
struct CapturingAuditHook {
    events: Mutex<Vec<AuditEvent>>,
}

#[async_trait]
impl AuditHook for CapturingAuditHook {
    fn name(&self) -> &'static str {
        "capture"
    }

    async fn record(&self, event: &AuditEvent) -> Result<(), AuditError> {
        self.events.lock().expect("events").push(event.clone());
        Ok(())
    }
}

struct TestContextMiddleware;

impl Middleware for TestContextMiddleware {
    async fn handle(&self, mut request: Request, next: Next) -> laravel::Result<Response> {
        let account = request
            .header("x-test-account-id")
            .and_then(|raw| Uuid::parse_str(raw.trim()).ok())
            .map(AccountId::from_uuid);
        let user = request
            .header("x-test-user-id")
            .and_then(|raw| Uuid::parse_str(raw.trim()).ok())
            .map(UserId::from_uuid);
        let permissions: Vec<String> = request
            .header("x-test-permissions")
            .unwrap_or("")
            .split(',')
            .map(str::trim)
            .filter(|item| !item.is_empty())
            .map(str::to_owned)
            .collect();
        if let Some(user_id) = user {
            let mut actor = ActorContext::authenticated(user_id, "Test User", "test@example.test")
                .with_permissions(permissions);
            if let Some(account_id) = account {
                actor = actor.with_active_account(
                    account_id,
                    AccountKind::Organization,
                    AccountRole::Owner,
                );
            }
            request.extensions_mut().insert(actor);
        }
        if let (Some(account_id), Some(user_id)) = (account, user) {
            request.extensions_mut().insert(TenantContext {
                account_id,
                user_id,
                role: AccountRole::Owner,
            });
        }
        Ok(next.run(request).await)
    }
}

async fn prepare_database() -> laravel::Result<()> {
    let su = db::connection("superuser")?;
    for (exists, role) in [
        (
            "SELECT count(*) FROM pg_roles WHERE rolname = 'migrator_admin'",
            "CREATE ROLE migrator_admin LOGIN PASSWORD 'migrator_pass' NOSUPERUSER BYPASSRLS",
        ),
        (
            "SELECT count(*) FROM pg_roles WHERE rolname = 'app_user'",
            "CREATE ROLE app_user LOGIN PASSWORD 'app_pass' NOSUPERUSER NOBYPASSRLS NOINHERIT",
        ),
    ] {
        let found = su.query(exists).scalar::<i64>().await?.unwrap_or(0);
        if found == 0 {
            su.query(role).statement().await?;
        }
    }
    su.query("ALTER ROLE migrator_admin WITH LOGIN PASSWORD 'migrator_pass' NOSUPERUSER BYPASSRLS")
        .statement()
        .await?;
    su.query("ALTER ROLE app_user WITH LOGIN PASSWORD 'app_pass' NOSUPERUSER NOBYPASSRLS NOINHERIT")
        .statement()
        .await?;
    su.query("REVOKE migrator_admin FROM app_user")
        .statement()
        .await?;
    su.query("DROP SCHEMA IF EXISTS public CASCADE")
        .statement()
        .await?;
    su.query("CREATE SCHEMA public AUTHORIZATION migrator_admin")
        .statement()
        .await?;
    su.query("GRANT USAGE ON SCHEMA public TO app_user")
        .statement()
        .await?;
    su.query("REVOKE ALL ON SCHEMA public FROM PUBLIC")
        .statement()
        .await?;
    Ok(())
}

struct TestInertiaMiddleware;

impl laravel::inertia::Middleware for TestInertiaMiddleware {
    fn root_view(
        &self,
        page: &laravel::inertia::RootPage<'_>,
    ) -> laravel::Result<laravel::view::Html> {
        Ok(laravel::view::Html::raw(format!(
            "<!DOCTYPE html><html><head>{}</head><body>{}</body></html>",
            page.head(),
            page.body()
        )))
    }
}

fn db_builder() -> laravel::foundation::ApplicationBuilder {
    Application::configure()
        .replace_env(Env::default())
        .with_config(|config, _| {
            config.app.key = Some(Encrypter::generate_key(Cipher::Aes256Cbc));
            config.cache.default = "memory".into();
            config.queue.default = "sync".into();
            config.database.default = "app".into();
            config
                .database
                .add_connection("app", ConnectionConfig::new(app_db_url()).max_connections(4));
            config
                .database
                .add_connection("admin", ConnectionConfig::new(admin_db_url()));
            config
                .database
                .add_connection("superuser", ConnectionConfig::new(super_db_url()));
        })
}

fn path_and_query(url: &str) -> String {
    let after_scheme = url.split_once("://").expect("scheme").1;
    let slash = after_scheme.find('/').expect("path");
    after_scheme[slash..].to_owned()
}

fn tamper_sig(url: &str) -> String {
    let (prefix, sig) = url.split_once("sig=").expect("sig param");
    let first = sig.chars().next().expect("sig char");
    let replacement = if first == 'a' { 'b' } else { 'a' };
    format!("{prefix}sig={replacement}{}", &sig[first.len_utf8()..])
}

#[tokio::test]
async fn postgres_storage_rls_service_http_privacy_provider_and_types() {
    let _guard = PG_LOCK.lock().await;
    let temp = TempDir::new().expect("tempdir");
    let root = temp.path().join("storage-root");
    let local = LocalStorageDriver::new(LocalStorageConfig::new(
        &root,
        "pg-test-signing-secret",
        "http://localhost:8000",
    ))
    .expect("local driver");
    let driver = SharedStorageDriver::from_local(local);
    let capture = Arc::new(CapturingAuditHook::default());
    let mut audit = AuditRegistry::default();
    audit.register(capture.clone());
    let service = StorageService::new(driver, StorageConfig::default())
        .with_audit_registry(audit);

    let service_for_app = service.clone();
    let app = db_builder()
        .with_providers(|providers| {
            providers.add(KitCoreServiceProvider);
        })
        .with_services(move |app| {
            app.migrations().add(kit_storage::migrations());
            app.instance(service_for_app);
        })
        .with_middleware(|middleware, _config| {
            middleware.web(|web| {
                web.append(laravel::inertia::middleware(TestInertiaMiddleware));
            });
        })
        .with_routing(|routing, _| {
            routing.web(|routes| {
                routes
                    .middleware(TestContextMiddleware)
                    .group(kit_storage::http::register_web_routes);
            });
            routing.routes(kit_storage::http::register_signed_routes);
        })
        .create();
    app.boot().await.expect("boot");
    app.scope(async || prepare_database().await.expect("prepare db"))
        .await;
    app.command("migrate --database admin --force")
        .await
        .assert_successful();

    let account_a = AccountId::new();
    let account_b = AccountId::new();
    let user_a = UserId::new();
    let user_http = UserId::new();
    let user_privacy = UserId::new();

    // Schema + RLS metadata, `_migrations` privilege boundary, unscoped reads.
    app.scope(async || {
        let su = db::connection("superuser").expect("superuser");
        let rls = su
            .query(
                "SELECT count(*) FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace
                 WHERE n.nspname = 'public' AND c.relname = 'storage_objects'
                   AND c.relrowsecurity AND c.relforcerowsecurity",
            )
            .scalar::<i64>()
            .await
            .expect("rls metadata")
            .unwrap_or(0);
        assert_eq!(rls, 1, "storage_objects must enable and force RLS");
        let policy_count = su
            .query("SELECT count(*) FROM pg_policies WHERE tablename = 'storage_objects' AND policyname = 'tenant_isolation'")
            .scalar::<i64>()
            .await
            .expect("policy count")
            .unwrap_or(0);
        assert_eq!(policy_count, 1);
        let app_conn = db::connection("app").expect("app connection");
        let err = app_conn
            .query("SELECT count(*) FROM migrations")
            .scalar::<i64>()
            .await
            .expect_err("migration ledger must be blocked");
        assert_eq!(sqlstate(&err).as_deref(), Some("42501"));
        let unscoped = app_conn
            .query("SELECT count(*) FROM storage_objects")
            .scalar::<i64>()
            .await
            .expect("unscoped count")
            .unwrap_or(-1);
        assert_eq!(unscoped, 0, "unscoped app_user reads must return 0 rows via RLS");
    })
    .await;

    // Service CRUD + audit events + tenant isolation.
    let object_id_a = app
        .scope(async || {
            let a1 = service
                .upload(
                    account_a,
                    Some(user_a),
                    "docs/a.txt",
                    Bytes::from_static(b"hello"),
                    Some("text/plain"),
                    Some("a.txt"),
                )
                .await
                .expect("upload a1");
            assert_eq!(a1.object_key, "docs/a.txt");
            assert_eq!(a1.size_bytes, 5);
            assert_eq!(a1.uploaded_by_user_id, Some(user_a.to_string()));
            assert_eq!(a1.visibility, "private");
            assert_eq!(a1.disk, "local");
            assert!(Uuid::parse_str(&a1.id).is_ok());
            let _ = service
                .upload(
                    account_a,
                    Some(user_a),
                    "docs/b.txt",
                    Bytes::from_static(b"world!"),
                    Some("text/plain"),
                    None,
                )
                .await
                .expect("upload a2");
            let _ = service
                .upload(
                    account_b,
                    Some(user_a),
                    "docs/b.txt",
                    Bytes::from_static(b"tenant-b"),
                    None,
                    None,
                )
                .await
                .expect("upload b1");

            let list_a = service.list_objects(account_a, Some("docs/")).await.expect("list a");
            assert_eq!(list_a.len(), 2);
            let list_a_only = service.list_objects(account_a, Some("docs/a")).await.expect("list a prefix");
            assert_eq!(list_a_only.len(), 1);
            assert_eq!(list_a_only[0].object_key, "docs/a.txt");
            let list_b = service.list_objects(account_b, None).await.expect("list b");
            assert_eq!(list_b.len(), 1);
            assert_eq!(list_b[0].object_key, "docs/b.txt");
            assert_eq!(list_b[0].size_bytes, 8);
            assert!(matches!(
                service.get_metadata(account_b, "docs/a.txt").await,
                Err(kit_storage::StorageServiceError::NotFound(_))
            ));
            let meta_a = service.get_metadata(account_a, "docs/a.txt").await.expect("meta a");
            assert_eq!(meta_a.sha256_hex.as_deref(), Some("2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824"));
            let by_id = service.get_metadata_by_id(account_a, Uuid::parse_str(&a1.id).unwrap()).await.expect("by id");
            assert_eq!(by_id.id, a1.id);
            assert!(matches!(
                service.get_metadata_by_id(account_b, Uuid::parse_str(&a1.id).unwrap()).await,
                Err(kit_storage::StorageServiceError::NotFound(_))
            ));
            let download = service
                .signed_download_url(account_a, "docs/a.txt", Some(60))
                .await
                .expect("signed download");
            assert_eq!(download.method, "GET");
            assert!(download.url.contains("/storage/signed?key=tenants/"));
            let upload = service
                .signed_upload_url(account_a, "uploads/new.txt", Some("text/plain"), Some(90))
                .await
                .expect("signed upload");
            assert_eq!(upload.method, "PUT");
            assert_eq!(upload.content_type.as_deref(), Some("text/plain"));
            assert!(upload.url.contains("method=PUT"));
            assert!(matches!(
                service.signed_download_url(account_a, "docs/missing.txt", None).await,
                Err(kit_storage::StorageServiceError::NotFound(_))
            ));
            Uuid::parse_str(&a1.id).unwrap()
        })
        .await;

    // Audit capture saw the 3 uploads without bodies or secrets.
    {
        let events = capture.events.lock().expect("events");
        let uploads: Vec<_> = events
            .iter()
            .filter(|event| event.action == "storage.object.uploaded")
            .collect();
        assert_eq!(uploads.len(), 3);
        let serialized = serde_json::to_string(&*events).expect("serialize");
        assert!(!serialized.contains("hello"));
        assert!(!serialized.contains("tenant-b"));
        assert!(!serialized.contains("secret"));
    }

    // HTTP RBAC and endpoints.
    let headers_read = [
        ("x-test-account-id", account_a.to_string()),
        ("x-test-user-id", user_http.to_string()),
        ("x-test-permissions", PERM_STORAGE_READ.to_owned()),
    ];
    let headers_write = [
        ("x-test-account-id", account_a.to_string()),
        ("x-test-user-id", user_http.to_string()),
        ("x-test-permissions", format!("{PERM_STORAGE_READ},{PERM_STORAGE_WRITE}")),
    ];
    let headers_delete = [
        ("x-test-account-id", account_a.to_string()),
        ("x-test-user-id", user_http.to_string()),
        ("x-test-permissions", PERM_STORAGE_DELETE.to_owned()),
    ];
    let apply_headers = |request: laravel::testing::TestRequest, headers: &[(&str, String)]| {
        let mut request = request;
        for (name, value) in headers {
            request = request.header(name, value);
        }
        request
    };

    // 401 without actor, 403 without tenant/context permission.
    app.get("/storage/objects").await.assert_status(StatusCode::UNAUTHORIZED);
    let no_account = [("x-test-user-id", user_http.to_string()), ("x-test-permissions", PERM_STORAGE_READ.to_owned())];
    apply_headers(app.get("/storage/objects"), &no_account)
        .await
        .assert_status(StatusCode::FORBIDDEN);
    let no_perms = [("x-test-account-id", account_a.to_string()), ("x-test-user-id", user_http.to_string())];
    apply_headers(app.get("/storage/objects"), &no_perms)
        .await
        .assert_status(StatusCode::FORBIDDEN);
    apply_headers(app.get("/storage"), &headers_read)
        .await
        .assert_ok();
    let listed = apply_headers(app.get("/storage/objects"), &headers_read)
        .await;
    listed.assert_ok();
    let listed_json = listed.json();
    assert_eq!(listed_json["objects"].as_array().expect("objects").len(), 2);
    apply_headers(app.post("/storage/objects"), &headers_read)
        .await
        .assert_status(StatusCode::FORBIDDEN);
    apply_headers(app.delete("/storage/objects"), &headers_read)
        .json(json!({ "key": "docs/a.txt" }))
        .await
        .assert_status(StatusCode::FORBIDDEN);
    apply_headers(app.post("/storage/objects/signed-upload"), &headers_read)
        .json(json!({ "key": "x.txt" }))
        .await
        .assert_status(StatusCode::FORBIDDEN);

    // Raw upload via x-storage-key.
    let raw_created = apply_headers(
        app.post("/storage/objects")
            .header("x-storage-key", "http/raw.bin")
            .header("x-storage-content-type", "application/octet-stream")
            .header("x-storage-original-filename", "raw.bin")
            .body(Bytes::from_static(b"raw-bytes")),
        &headers_write,
    )
    .await;
    raw_created.assert_created();
    let raw_json = raw_created.json();
    assert_eq!(raw_json["object"]["objectKey"], "http/raw.bin");
    assert_eq!(raw_json["object"]["sizeBytes"], 9);
    assert_eq!(raw_json["object"]["originalFilename"], "raw.bin");

    // JSON upload via contentBase64.
    let json_created = apply_headers(
        app.post("/storage/objects").json(json!({
            "key": "http/json.txt",
            "contentBase64": "aGVsbG8=",
            "contentType": "text/plain",
            "originalFilename": "json.txt"
        })),
        &headers_write,
    )
    .await;
    json_created.assert_created();
    let json_object = json_created.json();
    assert_eq!(json_object["object"]["objectKey"], "http/json.txt");
    assert_eq!(json_object["object"]["sizeBytes"], 5);

    // Signed download HTTP -> auth mint -> signed GET roundtrip.
    let signed_download_resp = apply_headers(
        app.post("/storage/objects/signed-download")
            .json(json!({ "key": "docs/a.txt", "ttlSeconds": 60 })),
        &headers_read,
    )
    .await;
    signed_download_resp.assert_ok();
    let download_url = signed_download_resp.json()["url"]
        .as_str()
        .expect("url")
        .to_owned();
    assert_eq!(signed_download_resp.json()["method"], "GET");
    let path = path_and_query(&download_url);
    let signed_get = app.get(&path).await;
    signed_get.assert_ok();
    assert_eq!(signed_get.text(), "hello");
    assert_eq!(signed_get.header("cache-control"), Some("private, no-store"));
    assert_eq!(signed_get.header("x-content-type-options"), Some("nosniff"));
    assert_eq!(signed_get.header("content-type"), Some("text/plain"));
    let tampered_path = path_and_query(&tamper_sig(&download_url));
    app.get(&tampered_path).await.assert_status(StatusCode::FORBIDDEN);
    // Wrong method on signed GET and expiry are rejected.
    app.put(&path).header("content-type", "text/plain").await.assert_status(StatusCode::FORBIDDEN);

    // Signed upload HTTP -> auth mint -> signed PUT roundtrip.
    let signed_upload_resp = apply_headers(
        app.post("/storage/objects/signed-upload").json(json!({
            "key": "uploads/new.txt",
            "contentType": "text/plain",
            "ttlSeconds": 90
        })),
        &headers_write,
    )
    .await;
    signed_upload_resp.assert_ok();
    let upload_url = signed_upload_resp.json()["url"]
        .as_str()
        .expect("url")
        .to_owned();
    assert_eq!(signed_upload_resp.json()["method"], "PUT");
    assert_eq!(signed_upload_resp.json()["contentType"], "text/plain");
    let upload_path = path_and_query(&upload_url);
    app.put(&upload_path)
        .header("content-type", "text/plain")
        .body(Bytes::from_static(b"uploaded via signed"))
        .await
        .assert_no_content();
    app.put(&upload_path)
        .header("content-type", "image/png")
        .body(Bytes::from_static(b"wrong type"))
        .await
        .assert_status(StatusCode::FORBIDDEN);
    app.scope(async || {
        assert_eq!(
            service
                .driver_for(account_a)
                .get("uploads/new.txt")
                .await
                .expect("signed upload stored"),
            Bytes::from_static(b"uploaded via signed")
        );
    })
    .await;

    // Signed GET of missing object returns 404; malformed signed query returns 400.
    let now = jiff::Timestamp::now().as_second();
    let ghost_key = format!("tenants/{}/ghost.txt", account_a.as_uuid());
    let ghost_url = service
        .driver()
        .local_driver()
        .expect("local")
        .sign_at(
            &ghost_key,
            &SignedUrlOptions::new(SignedUrlMethod::Get, 60).expect("opts"),
            now,
        )
        .expect("sign ghost");
    app.get(path_and_query(&ghost_url)).await.assert_status(StatusCode::NOT_FOUND);
    app.get("/storage/signed?key=ghost.txt").await.assert_status(StatusCode::BAD_REQUEST);

    // Delete by key and by UUID (and cross-tenant 404).
    apply_headers(
        app.delete("/storage/objects").json(json!({ "key": "http/json.txt" })),
        &headers_delete,
    )
    .await
    .assert_no_content();
    app.scope(async || {
        assert!(matches!(
            service.get_metadata(account_a, "http/json.txt").await,
            Err(kit_storage::StorageServiceError::NotFound(_))
        ));
    })
    .await;
    let cross_headers = [
        ("x-test-account-id", account_b.to_string()),
        ("x-test-user-id", user_http.to_string()),
        ("x-test-permissions", PERM_STORAGE_DELETE.to_owned()),
    ];
    apply_headers(
        app.delete(format!("/storage/objects/{object_id_a}")),
        &cross_headers,
    )
    .await
    .assert_status(StatusCode::NOT_FOUND);
    apply_headers(
        app.delete(format!("/storage/objects/{object_id_a}")),
        &headers_delete,
    )
    .await
    .assert_no_content();
    apply_headers(app.delete("/storage/objects/not-a-uuid"), &headers_delete)
        .await
        .assert_status(StatusCode::BAD_REQUEST);

    // Audit events include deletes as well.
    {
        let events = capture.events.lock().expect("events");
        let deletes = events
            .iter()
            .filter(|event| event.action == "storage.object.deleted")
            .count();
        assert!(deletes >= 2, "expected delete audit events, got {deletes}");
        assert!(events.iter().any(|event| event.action == kit_storage::AUDIT_OBJECT_UPLOADED));
        assert!(events.iter().any(|event| event.action == kit_storage::AUDIT_OBJECT_DELETED));
    }

    // Privacy hook export / anonymize / delete.
    app.scope(async || {
        service
            .upload(
                account_a,
                Some(user_privacy),
                "privacy/only.txt",
                Bytes::from_static(b"private-content"),
                Some("text/plain"),
                Some("only.txt"),
            )
            .await
            .expect("privacy upload");
        let hook = StoragePrivacyHook::new();
        let subject = PrivacySubject {
            user_id: user_privacy,
            account_id: Some(account_a),
        };
        let bundle = PrivacyHook::export(&hook, &subject).await.expect("privacy export");
        assert_eq!(bundle.module_id, "storage");
        let records = bundle.records.as_array().expect("records array");
        assert_eq!(records.len(), 1);
        assert_eq!(records[0]["objectKey"], "privacy/only.txt");
        let serialized = serde_json::to_string(&bundle).expect("serialize");
        assert!(!serialized.contains("private-content"));
        assert!(!serialized.contains("PRIVATE KEY"));

        let report = PrivacyHook::anonymize(&hook, &subject)
            .await
            .expect("privacy anonymize");
        assert_eq!(report.module_id, "storage");
        assert_eq!(report.records_affected, 1);
        assert!(report.retained_reason.is_some());
        let meta = service
            .get_metadata(account_a, "privacy/only.txt")
            .await
            .expect("meta after anonymize");
        assert!(meta.uploaded_by_user_id.is_none());

        let bundle_after = PrivacyHook::export(&hook, &subject).await.expect("export after");
        assert_eq!(bundle_after.records.as_array().expect("array").len(), 0);
        let report_delete = PrivacyHook::delete(&hook, &subject).await.expect("privacy delete");
        assert_eq!(report_delete.records_affected, 0);
        assert!(report_delete.retained_reason.is_some());
        let empty_subject = PrivacySubject {
            user_id: user_privacy,
            account_id: None,
        };
        let empty = PrivacyHook::export(&hook, &empty_subject).await.expect("no tenant");
        assert_eq!(empty.records.as_array().expect("array").len(), 0);
    })
    .await;

    // StorageServiceProvider boot + KitCore dedup.
    let provider_app = Application::configure()
        .replace_env(Env::default())
        .with_providers(|providers| {
            providers.add(StorageServiceProvider::new());
            providers.add(KitCoreServiceProvider);
        })
        .create();
    provider_app.boot().await.expect("storage provider boots");
    let boot_state = provider_app.resolve::<KitCoreBootState>().await;
    assert_eq!(boot_state.count(), 1);
    let modules = provider_app.resolve::<ModuleRegistry>().await;
    assert!(modules.contains(MODULE_ID));
    let permissions = provider_app.resolve::<PermissionRegistry>().await;
    for permission in [PERM_STORAGE_READ, PERM_STORAGE_WRITE, PERM_STORAGE_DELETE] {
        assert!(permissions.contains(permission), "missing {permission}");
    }
    assert_eq!(kit_storage::STORAGE_PERMISSIONS.len(), 3);
    let navigation = provider_app.resolve::<NavigationRegistry>().await;
    assert!(navigation.visible_for(&ActorContext::anonymous()).is_empty());
    let reader = ActorContext::authenticated(UserId::new(), "Reader", "reader@example.test")
        .with_permissions([PERM_STORAGE_READ]);
    let visible = navigation.visible_for(&reader);
    assert_eq!(visible.len(), 1);
    assert_eq!(visible[0].id, "storage");
    assert_eq!(visible[0].label, "Storage");
    assert_eq!(visible[0].href, "/storage");
    assert_eq!(visible[0].icon, "hard-drive");
    assert_eq!(visible[0].order, 50);
    assert_eq!(visible[0].required_permission.as_deref(), Some(PERM_STORAGE_READ));
    let contracts = provider_app.resolve::<PageContractRegistry>().await;
    let contract = contracts.component("Storage/Index").expect("page contract");
    assert_eq!(contract.rust_type, "StorageIndexPageProps");
    assert_eq!(contract.module_id, MODULE_ID);
    let privacy = provider_app.resolve::<kit_core::extensions::PrivacyRegistry>().await;
    assert_eq!(privacy.hooks().len(), 1);
    assert_eq!(privacy.hooks()[0].module_id(), "storage");
    let config = provider_app.resolve::<StorageConfig>().await;
    assert_eq!(config.driver.as_str(), "local");
    assert_eq!(config.route_prefix, "/storage");

    // Deterministic TypeScript export with zero `bigint`.
    let dir1 = TempDir::new().expect("dir1");
    let dir2 = TempDir::new().expect("dir2");
    let written1 = export_storage_types(dir1.path()).expect("export 1");
    let written2 = export_storage_types(dir2.path()).expect("export 2");
    assert_eq!(written1, written2);
    assert_eq!(written1.len(), STORAGE_TYPE_FILES.len() + 1);
    assert!(written1.contains(&"storage.ts".to_owned()));
    let mut files1 = BTreeMap::new();
    for entry in fs::read_dir(dir1.path()).expect("read dir") {
        let entry = entry.expect("entry");
        let content = fs::read_to_string(entry.path()).expect("read file");
        assert!(
            !content.contains("bigint"),
            "bigint found in {}",
            entry.file_name().to_string_lossy()
        );
        files1.insert(entry.file_name().to_string_lossy().into_owned(), content);
    }
    let mut files2 = BTreeMap::new();
    for entry in fs::read_dir(dir2.path()).expect("read dir") {
        let entry = entry.expect("entry");
        files2.insert(
            entry.file_name().to_string_lossy().into_owned(),
            fs::read_to_string(entry.path()).expect("read file"),
        );
    }
    assert_eq!(files1, files2);
    assert_eq!(files1.len(), written1.len());
    let barrel = &files1["storage.ts"];
    assert!(!barrel.contains(".ts'"));
    assert_eq!(barrel.matches("export type {").count(), STORAGE_TYPE_FILES.len());

}
