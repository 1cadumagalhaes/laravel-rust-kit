//! Cross-crate end-to-end coverage: `PrivacyService` wired to the real
//! `kit_storage::LocalStorageDriver` (HMAC signing) and served through
//! `kit_storage::http::register_signed_routes` on a real PostgreSQL 17
//! database (`kit_privacy_test`, `app_user` is `NOBYPASSRLS NOINHERIT`).

use std::sync::Arc;

use async_trait::async_trait;
use kit_core::extensions::{
    AuditRegistry, PrivacyError, PrivacyExportBundle, PrivacyHook, PrivacyOperationReport,
    PrivacyRegistry, PrivacySubject,
};
use kit_core::provider::KitCoreServiceProvider;
use kit_core::tenancy::{AccountId, UserId};
use kit_privacy::{
    NoopSoleOwnerGuard, PrivacyConfig, PrivacyService, PrivacyServiceError, PrivacyServiceProvider,
    PrivacyStorage,
};
use kit_storage::local::{LocalStorageConfig, LocalStorageDriver};
use kit_storage::shared::SharedStorageDriver;
use kit_storage::{StorageConfig, StorageService};
use laravel::config::Env;
use laravel::config::database::ConnectionConfig;
use laravel::db;
use laravel::foundation::{ApplicationBuilder, Providers};
use laravel::http::StatusCode;
use laravel::testing::{MakesConsoleRequests, MakesHttpRequests};
use laravel::{Application, db::AssertSqlSafe};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tempfile::TempDir;
use tokio::sync::{Mutex as AsyncMutex, OnceCell};
use uuid::Uuid;

const APP_KEY: &str = "base64:MDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDA=";
const SIGNING_SECRET: &str = "e2e-storage-privacy-signing-secret";
const BASE_URL: &str = "http://localhost:8000";

fn pg_port() -> String {
    std::env::var("KIT_PG_PORT")
        .ok()
        .map(|port| port.trim().to_owned())
        .filter(|port| !port.is_empty())
        .unwrap_or_else(|| "55451".to_owned())
}

fn super_db_url() -> String {
    format!(
        "postgres://postgres:postgres@127.0.0.1:{}/kit_privacy_test",
        pg_port()
    )
}

fn admin_db_url() -> String {
    format!(
        "postgres://migrator_admin:migrator_pass@127.0.0.1:{}/kit_privacy_test",
        pg_port()
    )
}

fn app_db_url() -> String {
    format!(
        "postgres://app_user:app_pass@127.0.0.1:{}/kit_privacy_test",
        pg_port()
    )
}

static PG_LOCK: AsyncMutex<()> = AsyncMutex::const_new(());
static READY: OnceCell<()> = OnceCell::const_new();

fn base_builder(privacy: PrivacyService, storage: StorageService) -> ApplicationBuilder {
    Application::configure()
        .replace_env(Env::default())
        .with_config(|config, _| {
            config.app.key = Some(APP_KEY.to_owned());
            config.app.url = BASE_URL.to_owned();
            config.cache.default = "memory".into();
            config.queue.default = "sync".into();
            config.database.default = "app".into();
            config.database.add_connection(
                "app",
                ConnectionConfig::new(app_db_url()).max_connections(4),
            );
            config
                .database
                .add_connection("admin", ConnectionConfig::new(admin_db_url()));
            config
                .database
                .add_connection("superuser", ConnectionConfig::new(super_db_url()));
        })
        .with_providers(|providers: &mut Providers| {
            providers.add(PrivacyServiceProvider::default());
            providers.add(KitCoreServiceProvider);
        })
        .with_services(move |app| {
            app.instance(privacy);
            app.instance(storage);
        })
        .with_routing(|routing, _| {
            routing.routes(kit_storage::http::register_signed_routes);
        })
}

async fn prepare_database() -> laravel::Result<()> {
    let superuser = db::connection("superuser")?;

    for (role, password, extra) in [
        ("migrator_admin", "migrator_pass", "NOSUPERUSER BYPASSRLS"),
        ("app_user", "app_pass", "NOSUPERUSER NOBYPASSRLS NOINHERIT"),
    ] {
        let exists = superuser
            .query(AssertSqlSafe(format!(
                "SELECT count(*) FROM pg_roles WHERE rolname = '{role}'"
            )))
            .scalar::<i64>()
            .await?
            .unwrap_or(0);
        let statement = if exists == 0 {
            format!("CREATE ROLE {role} LOGIN PASSWORD '{password}' {extra}")
        } else {
            format!("ALTER ROLE {role} WITH LOGIN PASSWORD '{password}' {extra}")
        };
        superuser.query(AssertSqlSafe(statement)).statement().await?;
    }

    superuser
        .query("REVOKE migrator_admin FROM app_user")
        .statement()
        .await?;
    superuser
        .query("DROP SCHEMA IF EXISTS public CASCADE")
        .statement()
        .await?;
    superuser
        .query("CREATE SCHEMA public AUTHORIZATION migrator_admin")
        .statement()
        .await?;
    superuser
        .query("GRANT USAGE ON SCHEMA public TO app_user")
        .statement()
        .await?;
    superuser
        .query("REVOKE ALL ON SCHEMA public FROM PUBLIC")
        .statement()
        .await?;

    Ok(())
}

async fn ensure_ready(app: &Application) {
    READY
        .get_or_init(|| async {
            app.scope(async || {
                prepare_database()
                    .await
                    .expect("prepare database roles and schema");
            })
            .await;
            app.command("migrate --database admin --force")
                .await
                .assert_successful();
        })
        .await;
}

async fn reset_privacy_data(app: &Application) {
    app.scope(async || {
        let admin = db::connection("admin").expect("admin connection");
        admin
            .query(
                "TRUNCATE TABLE privacy_export_requests, privacy_deletion_requests, privacy_consents",
            )
            .statement()
            .await
            .expect("truncate privacy tables");
    })
    .await;
}

// ---------------------------------------------------------------------------
// Fake privacy hooks: one auth hook with secrets, one billing hook
// ---------------------------------------------------------------------------

struct FakeHook {
    module_id: &'static str,
    export: Value,
}

impl FakeHook {
    fn new(module_id: &'static str, export: Value) -> Self {
        Self { module_id, export }
    }

    fn report(&self) -> PrivacyOperationReport {
        PrivacyOperationReport {
            module_id: self.module_id.to_owned(),
            records_affected: 1,
            retained_reason: None,
        }
    }
}

#[async_trait]
impl PrivacyHook for FakeHook {
    fn module_id(&self) -> &'static str {
        self.module_id
    }

    async fn export(&self, _subject: &PrivacySubject) -> Result<PrivacyExportBundle, PrivacyError> {
        Ok(PrivacyExportBundle {
            module_id: self.module_id.to_owned(),
            records: self.export.clone(),
        })
    }

    async fn delete(&self, _subject: &PrivacySubject) -> Result<PrivacyOperationReport, PrivacyError> {
        Ok(self.report())
    }

    async fn anonymize(
        &self,
        _subject: &PrivacySubject,
    ) -> Result<PrivacyOperationReport, PrivacyError> {
        Ok(self.report())
    }
}

fn auth_export_fixture() -> Value {
    json!({
        "user": {
            "id": "u-1",
            "email": "ada@example.test",
            "name": "Ada Lovelace",
            "two_factor_enabled": true,
            "password_hash": "$argon2id$v=19$leak",
            "remember_token": "remember-live-secret",
            "two_factor_secret": "TOTP-LIVE-SECRET",
            "access_token": "access-live-secret",
            "recovery_codes": ["recovery-one-secret", "recovery-two-secret"]
        }
    })
}

fn billing_export_fixture() -> Value {
    json!({
        "customers": [
            {
                "id": "c-1",
                "provider": "stripe",
                "hasTaxId": true,
                "payer_name_encrypted": "ENC-PAYER-SECRET",
                "hasPayerName": true
            }
        ]
    })
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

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

fn replace_query_param(url: &str, name: &str, value: &str) -> String {
    let (path, query) = url.split_once('?').expect("query string");
    let prefix = format!("{name}=");
    let params: Vec<String> = query
        .split('&')
        .map(|pair| {
            if pair.starts_with(&prefix) {
                format!("{prefix}{value}")
            } else {
                pair.to_owned()
            }
        })
        .collect();
    format!("{path}?{}", params.join("&"))
}

fn assert_absent(rendered: &str, needles: &[&str]) {
    for needle in needles {
        assert!(!rendered.contains(needle), "`{needle}` leaked: {rendered}");
    }
}

// ---------------------------------------------------------------------------
// End-to-end test
// ---------------------------------------------------------------------------

#[tokio::test]
async fn storage_privacy_e2e_signed_export_download_and_isolation() {
    let _lock = PG_LOCK.lock().await;

    let temp = TempDir::new().expect("tempdir");
    let root = temp.path().join("storage-root");
    let local = LocalStorageDriver::new(LocalStorageConfig::new(
        &root,
        SIGNING_SECRET,
        BASE_URL,
    ))
    .expect("local driver");
    let canonical_root = std::fs::canonicalize(&root).expect("canonical root");

    let mut privacy_registry = PrivacyRegistry::default();
    privacy_registry.register(Arc::new(FakeHook::new("auth", auth_export_fixture())));
    privacy_registry.register(Arc::new(FakeHook::new("billing", billing_export_fixture())));

    let service = PrivacyService::new(
        privacy_registry,
        AuditRegistry::default(),
        PrivacyStorage::new(local.clone()),
        Arc::new(NoopSoleOwnerGuard),
        PrivacyConfig::default(),
    );
    let storage_service = StorageService::new(
        SharedStorageDriver::from_local(local.clone()),
        StorageConfig::default(),
    );

    let app = base_builder(service.clone(), storage_service).create();
    ensure_ready(&app).await;
    reset_privacy_data(&app).await;

    let account_a = AccountId::new();
    let account_b = AccountId::new();
    let user_a = UserId::new();
    let user_b = UserId::new();

    // 1) Request the export: stores the object on disk and signs the URL.
    let completed = app
        .scope(async || service.request_export(account_a, user_a, true).await)
        .await
        .expect("export completes");
    let request = &completed.request;
    assert_eq!(request.redacted_field_count, 6);
    assert_eq!(
        request.modules_exported,
        ["auth".to_owned(), "billing".to_owned()]
    );

    let disk_path = canonical_root.join(format!(
        "tenants/{account_a}/privacy-exports/{user_a}/{}.json",
        request.id
    ));
    assert!(
        disk_path.is_file(),
        "expected stored export at {}",
        disk_path.display()
    );
    let disk_bytes = std::fs::read(&disk_path).expect("read stored export");

    assert!(
        completed.download_url.starts_with(&format!("{BASE_URL}/storage/signed?")),
        "{}",
        completed.download_url
    );
    assert!(completed.download_url.contains("sig="), "{}", completed.download_url);

    // 2) Fetch the signed URL through the real signed routes.
    let signed_path = path_and_query(&completed.download_url);
    let response = app.get(&signed_path).await;
    response.assert_status(StatusCode::OK);
    assert_eq!(response.header("cache-control"), Some("private, no-store"));
    assert_eq!(response.header("x-content-type-options"), Some("nosniff"));
    assert_eq!(response.header("content-type"), Some("application/json"));
    let downloaded = response.bytes().clone();
    assert_eq!(downloaded.as_ref(), disk_bytes.as_slice());

    // 3) Body: safe metadata present, secret keys and values absent.
    let document: Value = serde_json::from_slice(&downloaded).expect("valid export JSON");
    assert_eq!(document["schemaVersion"], json!(1));
    assert_eq!(document["requestId"], json!(request.id));
    let modules = document["modules"].as_array().expect("modules array");
    assert_eq!(modules.len(), 2);
    let auth = modules
        .iter()
        .find(|module| module["moduleId"] == "auth")
        .expect("auth module");
    let billing = modules
        .iter()
        .find(|module| module["moduleId"] == "billing")
        .expect("billing module");
    assert_eq!(auth["records"]["user"]["two_factor_enabled"], json!(true));
    assert_eq!(auth["records"]["user"]["email"], json!("ada@example.test"));
    assert_eq!(auth["records"]["user"]["name"], json!("Ada Lovelace"));
    assert_eq!(billing["records"]["customers"][0]["hasTaxId"], json!(true));
    assert_eq!(
        billing["records"]["customers"][0]["hasPayerName"],
        json!(true)
    );

    for key in [
        "password_hash",
        "remember_token",
        "two_factor_secret",
        "access_token",
        "recovery_codes",
        "payer_name_encrypted",
    ] {
        assert!(
            auth["records"]["user"].get(key).is_none(),
            "`{key}` survived sanitization"
        );
        assert!(
            billing["records"]["customers"][0].get(key).is_none(),
            "`{key}` survived sanitization"
        );
    }
    let rendered = document.to_string();
    assert_absent(
        &rendered,
        &[
            "password_hash",
            "remember_token",
            "two_factor_secret",
            "access_token",
            "payer_name_encrypted",
            "argon2id",
            "remember-live-secret",
            "TOTP-LIVE-SECRET",
            "access-live-secret",
            "recovery-one-secret",
            "ENC-PAYER-SECRET",
        ],
    );

    // 4) SHA-256 of downloaded bytes matches the recorded export digest.
    let digest = hex::encode(Sha256::digest(&downloaded));
    assert_eq!(
        request.sha256_hex.as_deref(),
        Some(digest.as_str()),
        "sha256 mismatch"
    );

    // 5) Tampered signature and tampered key are both rejected with 403.
    let bad_sig = path_and_query(&tamper_sig(&completed.download_url));
    app.get(&bad_sig)
        .await
        .assert_status(StatusCode::FORBIDDEN);
    let foreign_key = format!(
        "tenants/{account_b}/privacy-exports/{user_b}/{}.json",
        request.id
    );
    let bad_key_url = replace_query_param(&completed.download_url, "key", &foreign_key);
    app.get(path_and_query(&bad_key_url))
        .await
        .assert_status(StatusCode::FORBIDDEN);

    // 6) Cross-tenant re-issue is refused and the foreign list is empty.
    let request_id = Uuid::parse_str(&request.id).expect("request uuid");
    let foreign_reissue = app
        .scope(async || {
            service
                .issue_export_download_url(account_b, user_b, request_id)
                .await
        })
        .await
        .expect_err("foreign tenant must not re-issue the download URL");
    assert!(
        matches!(foreign_reissue, PrivacyServiceError::NotFound(_)),
        "{foreign_reissue:?}"
    );
    let foreign_list = app
        .scope(async || service.list_exports(account_b, user_b).await)
        .await
        .expect("list foreign exports");
    assert!(foreign_list.is_empty(), "{foreign_list:?}");
}
