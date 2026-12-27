//! Wave 3C Phase 2 full-stack E2E suite against live PostgreSQL 17.
//!
//! One generated Phase 2 application (all 11 modules + all 4 billing
//! providers) is built once and booted per scenario against its own database.
//! Migrations run as `migrator_admin`; every runtime request and every runtime
//! SQL statement runs as the least-privilege `app_user` role
//! (`NOSUPERUSER NOBYPASSRLS NOINHERIT`).
//!
//! Run with:
//! `KIT_PG_PORT=55463 cargo test -p kit-integration-tests --test phase2_e2e -- --nocapture --test-threads=1`

#![allow(clippy::too_many_lines)]

use std::path::{Path, PathBuf};
use std::process::Command as StdCommand;
use std::sync::Arc;

use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64_STANDARD;
use kit_integration_tests::{
    BILLING_PII_HASH_KEY, BILLING_PII_KEY, E2E_LOCK, HttpClient, MockApi, ServerGuard, TEST_APP_KEY,
    admin_db_url, app_db_url, bootstrap_db_roles, build_generated_app, kit_cli_bin, now_sec,
    pg_port, recreate_database, rfc3339, run_kit_cli_json, shared_e2e_target_dir, workspace_root,
};
use laravel::Application;
use laravel::config::Env;
use laravel::config::database::ConnectionConfig;
use laravel::db::{self, AssertSqlSafe};
use laravel::testing::{MakesHttpRequests, TestResponse};
use hmac::{Hmac, KeyInit, Mac};
use reqwest::{Method, StatusCode};
use serde_json::{Value, json};
use sha2::Sha256;
use tokio::sync::OnceCell;
use uuid::Uuid;

/// Port the generated Phase 2 server binds (Phase 1 uses 18015).
const PHASE2_APP_PORT: u16 = 18016;
/// Standard Webhooks secret (`whsec_` + base64 of 32 bytes).
const POLAR_WEBHOOK_SECRET: &str = "whsec_REREREREREREREREREREREREREREREREREREREREREQ=";
/// Legacy `x-openpix-signature` HMAC-SHA256 secret.
const WOOVI_WEBHOOK_HMAC_SECRET: &str = "woovi-e2e-hmac-secret";
/// 32-byte base64 AES-256-GCM key for OAuth token envelopes.
const OAUTH_ENCRYPTION_KEY: &str = "MzMzMzMzMzMzMzMzMzMzMzMzMzMzMzMzMzMzMzMzMzM=";
/// Local storage driver signing secret (>= 32 bytes).
const STORAGE_LOCAL_SIGNING_SECRET: &str = "phase2-e2e-local-storage-signing-secret";
/// Entitlement required by the in-process gated MCP tool.
const MCP_GATED_ENTITLEMENT: &str = "mcp.pro";

// ---------------------------------------------------------------------------
// Generated Phase 2 application (built once per test binary)
// ---------------------------------------------------------------------------

struct Phase2App {
    _tmp: tempfile::TempDir,
    app_dir: PathBuf,
    binary: PathBuf,
}

static PHASE2_APP: OnceCell<Phase2App> = OnceCell::const_new();

async fn phase2_app() -> &'static Phase2App {
    PHASE2_APP
        .get_or_init(|| async {
            let root = workspace_root();
            let kit_cli = kit_cli_bin(&root);
            let target_dir = shared_e2e_target_dir(&root);
            let tmp = tempfile::tempdir().expect("tempdir");
            let app_dir = tmp.path().join("phase2-app");
            let created = run_kit_cli_json(
                &kit_cli,
                &[
                    "new",
                    app_dir.to_str().expect("utf-8 app dir"),
                    "--name",
                    "Phase Two App",
                    "--account-mode",
                    "both",
                    "--modules",
                    "admin,api,auth,billing,flags,mcp,notifications,oauth,privacy,storage,tenancy",
                    "--billing-providers",
                    "stripe,abacate_pay,polar,woovi",
                    "--mail-driver",
                    "log",
                    "--kit-path",
                    root.to_str().expect("utf-8 root"),
                    "--json",
                ],
            );
            assert_eq!(created["ok"], true, "kit-cli new: {created}");
            let binary = build_generated_app(&app_dir, &target_dir, "phase-two-app");
            Phase2App {
                _tmp: tmp,
                app_dir,
                binary,
            }
        })
        .await
}

// ---------------------------------------------------------------------------
// Database + server helpers
// ---------------------------------------------------------------------------

fn db_app(db_name: &str) -> Application {
    let admin_url = admin_db_url(db_name);
    let app_url = app_db_url(db_name);
    Application::configure()
        .replace_env(Env::default())
        .with_config(move |config, _| {
            config.database.default = "admin".into();
            config
                .database
                .add_connection("admin", ConnectionConfig::new(admin_url));
            config
                .database
                .add_connection("app", ConnectionConfig::new(app_url));
        })
        .create()
}

fn db_app_as_app_user(db_name: &str) -> Application {
    let app_url = app_db_url(db_name);
    Application::configure()
        .replace_env(Env::default())
        .with_config(move |config, _| {
            config.database.default = "app".into();
            config
                .database
                .add_connection("app", ConnectionConfig::new(app_url));
        })
        .create()
}

async fn prepare_database(db_name: &str) {
    recreate_database(db_name)
        .await
        .expect("recreate phase2 database");
    bootstrap_db_roles(db_name).await.expect("bootstrap roles");
}

fn run_app_migrate(binary: &Path, app_dir: &Path, db_name: &str, envs: &[(&str, &str)]) {
    let mut cmd = StdCommand::new(binary);
    cmd.args(["migrate", "--database", "admin", "--force"])
        .current_dir(app_dir)
        .env("APP_BASE_PATH", app_dir)
        .env("APP_ENV", "testing")
        .env("APP_KEY", TEST_APP_KEY)
        .env("DB_CONNECTION", "pgsql")
        .env("DATABASE_URL", app_db_url(db_name))
        .env("DATABASE_ADMIN_URL", admin_db_url(db_name));
    for (k, v) in envs {
        cmd.env(k, v);
    }
    let out = cmd.output().expect("run generated app migrate");
    assert!(
        out.status.success(),
        "migrate failed ({:?})\nstdout: {}\nstderr: {}",
        out.status,
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}

fn base_envs(db_name: &str) -> Vec<(&'static str, String)> {
    vec![
        ("DB_CONNECTION", "pgsql".to_owned()),
        ("DATABASE_URL", app_db_url(db_name)),
        ("DATABASE_ADMIN_URL", admin_db_url(db_name)),
        ("SESSION_DRIVER", "database".to_owned()),
        ("SESSION_ENCRYPT", "false".to_owned()),
        ("CACHE_DRIVER", "memory".to_owned()),
        ("QUEUE_CONNECTION", "sync".to_owned()),
        ("MAIL_MAILER", "log".to_owned()),
        ("BILLING_PII_KEY", BILLING_PII_KEY.to_owned()),
        ("BILLING_PII_HASH_KEY", BILLING_PII_HASH_KEY.to_owned()),
        (
            "OAUTH_ENCRYPTION_KEY",
            OAUTH_ENCRYPTION_KEY.to_owned(),
        ),
        (
            "STORAGE_LOCAL_SIGNING_SECRET",
            STORAGE_LOCAL_SIGNING_SECRET.to_owned(),
        ),
        ("BROADCAST_CONNECTION", "reverb".to_owned()),
        ("REVERB_APP_ID", "phase2-e2e".to_owned()),
        ("REVERB_APP_KEY", "phase2-e2e-key".to_owned()),
        ("REVERB_APP_SECRET", "phase2-e2e-secret".to_owned()),
    ]
}

fn as_env_refs<'a>(envs: &'a [(&'static str, String)]) -> Vec<(&'static str, &'a str)> {
    envs.iter().map(|(k, v)| (*k, v.as_str())).collect()
}

/// Seed one active plan; webhook reconciliation grants its `features`.
async fn seed_billing_plan(app: &Application, plan_key: &str, features: &[&str]) {
    let features_json = serde_json::to_string(features).expect("features json");
    let plan_id = Uuid::now_v7();
    let plan_uuid = plan_id.to_string();
    let plan_key = plan_key.to_owned();
    app.scope(async move || -> laravel::Result<()> {
        db::connection("admin")?
            .query(AssertSqlSafe(format!(
                "INSERT INTO billing_plans (id, plan_key, name, description, features, is_free, active, sort_order, metadata) \
                 VALUES ('{plan_uuid}', '{plan_key}', 'Pro Plan', 'Phase 2 E2E plan', '{features_json}'::jsonb, false, true, 1, '{{}}'::jsonb) \
                 ON CONFLICT (plan_key) DO UPDATE SET active = true, features = EXCLUDED.features"
            )))
            .statement()
            .await?;
        Ok(())
    })
    .await
    .expect("seed billing plan");
}

async fn boot_server(app: &Phase2App, envs: &[(&'static str, String)]) -> (ServerGuard, HttpClient) {
    let refs = as_env_refs(envs);
    let server = ServerGuard::spawn(&app.binary, &app.app_dir, PHASE2_APP_PORT, &refs).await;
    let client = HttpClient::new(server.base_url.clone());
    (server, client)
}

async fn sqlstate_of_query(app: &Application, conn_name: &str, sql: &str) -> Option<String> {
    let conn_name = conn_name.to_owned();
    let sql = sql.to_owned();
    app.scope(async move || -> laravel::Result<Option<String>> {
        let conn = db::connection(&conn_name)?;
        let err = conn
            .query(AssertSqlSafe(sql))
            .scalar::<i64>()
            .await
            .expect_err("expected query error");
        let raw = err.to_string();
        if raw.contains("permission denied") || raw.contains("42501") {
            return Ok(Some("42501".to_owned()));
        }
        Ok(err
            .downcast_ref::<db::DatabaseError>()
            .and_then(|e| e.as_server_error())
            .and_then(|s| s.code.clone()))
    })
    .await
    .expect("sqlstate query")
}

async fn scalar_i64(app: &Application, conn: &str, sql: &str) -> i64 {
    let conn = conn.to_owned();
    let sql = sql.to_owned();
    app.scope(async move || -> laravel::Result<i64> {
        Ok(db::connection(&conn)?
            .query(AssertSqlSafe(sql))
            .scalar::<i64>()
            .await?
            .unwrap_or(-1))
    })
    .await
    .expect("scalar query")
}

/// JSON body of an Inertia page (`X-Inertia` request), falling back to `Null`.
async fn inertia_page(client: &HttpClient, path: &str) -> (StatusCode, Value) {
    let resp = client
        .request(Method::GET, path, &[("x-inertia", "true")], None, false)
        .await;
    let status = resp.status();
    let text = resp.text().await.unwrap_or_default();
    (
        status,
        serde_json::from_str::<Value>(&text).unwrap_or(Value::Null),
    )
}

async fn register_user(client: &HttpClient, name: &str, email: &str, password: &str) -> String {
    let resp = client
        .post_json(
            "/register",
            json!({
                "name": name,
                "email": email,
                "password": password,
                "password_confirmation": password,
            }),
        )
        .await;
    let status = resp.status();
    let body = resp.text().await.unwrap_or_default();
    assert!(
        status == StatusCode::CREATED || status == StatusCode::OK || status.is_redirection(),
        "register {email} failed ({status}): {body}"
    );
    if let Ok(value) = serde_json::from_str::<Value>(&body)
        && let Some(id) = value.get("userId").and_then(Value::as_str)
    {
        return id.to_owned();
    }
    String::new()
}

/// Create an organization tenant and return its account id.
async fn create_tenant(client: &HttpClient, name: &str) -> String {
    let resp = client
        .post_json("/organizations", json!({ "name": name }))
        .await;
    let status = resp.status();
    let body = resp.text().await.unwrap_or_default();
    assert_eq!(status, StatusCode::CREATED, "create tenant {name}: {body}");
    json_body(&body)["account"]["id"]
        .as_str()
        .expect("created account id")
        .to_owned()
}

async fn login(client: &HttpClient, email: &str, password: &str) {
    let resp = client
        .post_json("/login", json!({ "email": email, "password": password }))
        .await;
    let status = resp.status();
    let body = resp.text().await.unwrap_or_default();
    assert!(
        status == StatusCode::OK || status.is_redirection(),
        "login {email} failed ({status}): {body}"
    );
}

fn json_body(text: &str) -> Value {
    serde_json::from_str::<Value>(text).unwrap_or(Value::Null)
}

fn hmac_sha256_base64(secret: &str, message: &[u8]) -> String {
    let mut mac = Hmac::<Sha256>::new_from_slice(secret.as_bytes()).expect("hmac key");
    mac.update(message);
    BASE64_STANDARD.encode(mac.finalize().into_bytes())
}

/// Standard Webhooks signature: `v1,` + base64 HMAC over `id.timestamp.body`.
fn polar_signature(secret: &str, webhook_id: &str, timestamp: i64, body: &[u8]) -> String {
    let key = secret.strip_prefix("whsec_").unwrap_or(secret);
    let key_bytes = BASE64_STANDARD.decode(key).expect("base64 polar secret");
    let mut signed = format!("{webhook_id}.{timestamp}.").into_bytes();
    signed.extend_from_slice(body);
    format!("v1,{}", hmac_sha256_base64_binary(&key_bytes, &signed))
}

fn hmac_sha256_base64_binary(key: &[u8], message: &[u8]) -> String {
    let mut mac = Hmac::<Sha256>::new_from_slice(key).expect("hmac key");
    mac.update(message);
    BASE64_STANDARD.encode(mac.finalize().into_bytes())
}

// ---------------------------------------------------------------------------
// Scenario 1: unified migrations, cross-module FKs, RLS everywhere, app_user
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_p2_01_unified_migrations_and_rls_all_modules() {
    let _guard = E2E_LOCK.lock().await;
    let app_handle = phase2_app().await;
    let db_name = "kit_p2_e2e_01";
    prepare_database(db_name).await;

    let migrate_envs = [
        ("BILLING_PII_KEY", BILLING_PII_KEY),
        ("BILLING_PII_HASH_KEY", BILLING_PII_HASH_KEY),
    ];
    run_app_migrate(
        &app_handle.binary,
        &app_handle.app_dir,
        db_name,
        &migrate_envs,
    );
    // Idempotent second run must be a no-op.
    run_app_migrate(
        &app_handle.binary,
        &app_handle.app_dir,
        db_name,
        &migrate_envs,
    );

    let app = db_app(db_name);
    app.scope(async || -> laravel::Result<()> {
        let admin = db::connection("admin")?;

        // 1. Zero duplicate migration names.
        let total_migrations = admin
            .query("SELECT count(*) FROM migrations")
            .scalar::<i64>()
            .await?
            .unwrap_or(0);
        let distinct_migrations = admin
            .query("SELECT count(DISTINCT migration) FROM migrations")
            .scalar::<i64>()
            .await?
            .unwrap_or(0);
        assert_eq!(
            total_migrations, distinct_migrations,
            "duplicate migration names detected"
        );
        assert!(
            total_migrations >= 26,
            "expected the full Phase 2 migration set, got {total_migrations}"
        );

        let names = admin
            .query("SELECT migration FROM migrations ORDER BY migration")
            .select()
            .await?
            .into_iter()
            .map(|row| row.try_get::<String>(0).expect("migration name"))
            .collect::<Vec<_>>();
        for required in [
            "2026_12_20_000030_create_notifications_tables",
            "2026_12_20_000030_create_storage_objects_table",
            "2026_12_20_000040_create_oauth_tables",
            "2026_12_20_000040_create_privacy_tables",
            "2026_12_19_000050_create_api_keys_tables",
            "2026_12_20_000060_create_flags_tables",
            "2026_12_20_000070_create_kit_audit_events_table",
            "2026_12_20_000080_create_projects_table",
        ] {
            assert!(
                names.iter().any(|name| name == required),
                "missing migration {required}; got {names:?}"
            );
        }

        // 2. Conditional cross-module FKs are attached.
        let fk_names = admin
            .query(
                "SELECT c.conname \
                 FROM pg_constraint c \
                 JOIN pg_class src ON src.oid = c.conrelid \
                 JOIN pg_class dst ON dst.oid = c.confrelid \
                 WHERE c.contype = 'f' AND dst.relname = 'accounts' \
                 ORDER BY c.conname",
            )
            .select()
            .await?
            .into_iter()
            .map(|row| row.try_get::<String>(0).expect("fk name"))
            .collect::<Vec<_>>();
        for required in [
            "fk_billing_customers_account_id",
            "fk_billing_subscriptions_account_id",
            "fk_billing_payments_account_id",
            "fk_billing_webhook_events_account_id",
            "fk_storage_objects_account_id",
            "fk_privacy_consents_account_id",
            "fk_privacy_export_requests_account_id",
            "fk_privacy_deletion_requests_account_id",
            "fk_notifications_account_id",
            "fk_notification_preferences_account_id",
            "fk_oauth_connections_account_id",
            "fk_oauth_states_account_id",
            "fk_api_keys_account_id",
            "fk_api_key_rate_limits_account_id",
            "fk_projects_account_id",
        ] {
            assert!(
                fk_names.iter().any(|name| name == required),
                "missing FK {required}; got {fk_names:?}"
            );
        }

        // 3. ENABLE + FORCE RLS on every tenant-scoped table.
        let rows = admin
            .query(
                "SELECT c.relname, c.relrowsecurity, c.relforcerowsecurity \
                 FROM pg_class c \
                 JOIN pg_namespace n ON n.oid = c.relnamespace \
                 WHERE n.nspname = 'public' AND c.relkind = 'r' \
                   AND (c.relrowsecurity OR c.relforcerowsecurity) \
                 ORDER BY c.relname",
            )
            .select()
            .await?;
        let mut rls_names = Vec::new();
        for row in rows {
            let name: String = row.try_get(0).expect("table name");
            let enabled: bool = row.try_get(1).expect("relrowsecurity");
            let forced: bool = row.try_get(2).expect("relforcerowsecurity");
            assert!(
                enabled && forced,
                "table {name} must have BOTH ENABLE and FORCE RLS (enabled={enabled}, forced={forced})"
            );
            rls_names.push(name);
        }
        for required in [
            // tenancy / RBAC
            "account_memberships",
            "account_invitations",
            "roles",
            "model_has_roles",
            "model_has_permissions",
            "role_has_permissions",
            // billing
            "billing_customers",
            "billing_subscriptions",
            "billing_payments",
            "account_entitlements",
            // Phase 2 modules
            "storage_objects",
            "privacy_consents",
            "privacy_export_requests",
            "privacy_deletion_requests",
            "notifications",
            "notification_preferences",
            "oauth_connections",
            "oauth_states",
            "api_keys",
            "api_key_rate_limits",
            // sample product module
            "projects",
            // chat / AI (v1.2)
            "chat_conversations",
            "chat_messages",
            // platform / public (v1.3)
            "billing_public_leads",
            "kit_email_templates",
            "contact_submissions",
        ] {
            assert!(
                rls_names.iter().any(|name| name == required),
                "RLS table {required} missing; got {rls_names:?}"
            );
        }
        assert_eq!(
            rls_names.len(),
            26,
            "expected 26 ENABLE+FORCE RLS tables, got {rls_names:?}"
        );

        // 4. app_user is NOSUPERUSER NOBYPASSRLS NOINHERIT with DML-only grants.
        let app_role_ok = admin
            .query(
                "SELECT (NOT rolsuper AND NOT rolbypassrls AND NOT rolinherit) \
                 FROM pg_roles WHERE rolname = 'app_user'",
            )
            .scalar::<bool>()
            .await?
            .unwrap_or(false);
        assert!(app_role_ok, "app_user must be NOSUPERUSER NOBYPASSRLS NOINHERIT");

        let bad_grants = admin
            .query(
                "SELECT count(*) FROM information_schema.role_table_grants \
                 WHERE grantee = 'app_user' AND table_schema = 'public' \
                   AND privilege_type NOT IN ('SELECT', 'INSERT', 'UPDATE', 'DELETE')",
            )
            .scalar::<i64>()
            .await?
            .unwrap_or(0);
        assert_eq!(
            bad_grants, 0,
            "app_user must hold DML-only privileges on public tables"
        );

        // 5. app_user cannot read the migrations ledger.
        let mig_state = sqlstate_of_query(&app, "app", "SELECT count(*) FROM migrations").await;
        assert_eq!(
            mig_state.as_deref(),
            Some("42501"),
            "app_user must get 42501 on migrations, got {mig_state:?}"
        );

        // 6. Unscoped app_user reads 0 rows from every RLS table.
        let app_conn = db::connection("app")?;
        for table in &rls_names {
            let count = app_conn
                .query(AssertSqlSafe(format!("SELECT count(*) FROM \"{table}\"")))
                .scalar::<i64>()
                .await?
                .unwrap_or(-1);
            assert_eq!(
                count, 0,
                "unscoped app_user must read 0 rows from {table}, got {count}"
            );
        }

        println!(
            "PROOF phase2_01_unified_migrations_and_rls_all_modules: pg_port={} migrations={} fks_to_accounts={} rls_tables={} app_user_migrations_sqlstate=42501 unscoped_rows=0",
            pg_port(),
            total_migrations,
            fk_names.len(),
            rls_names.len()
        );
        Ok(())
    })
    .await
    .expect("test_p2_01 assertions");
}

// ---------------------------------------------------------------------------
// Scenario 2: four providers registered, Polar + Woovi webhooks reconcile
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_p2_02_four_provider_billing_and_polar_woovi_webhooks() {
    let _guard = E2E_LOCK.lock().await;
    let app_handle = phase2_app().await;
    let db_name = "kit_p2_e2e_02";
    prepare_database(db_name).await;

    let migrate_envs = [
        ("BILLING_PII_KEY", BILLING_PII_KEY),
        ("BILLING_PII_HASH_KEY", BILLING_PII_HASH_KEY),
    ];
    run_app_migrate(
        &app_handle.binary,
        &app_handle.app_dir,
        db_name,
        &migrate_envs,
    );

    let app = db_app(db_name);
    seed_billing_plan(&app, "pro", &["pro.access", "analytics"]).await;

    // Register a tenant: the webhook reconciliation needs a real account row for
    // every `account_*` foreign key.
    let polar_mock = MockApi::start().await;
    let woovi_mock = MockApi::start().await;
    let stripe_mock = MockApi::start().await;
    let abacate_mock = MockApi::start().await;

    let mut envs = base_envs(db_name);
    envs.extend([
        ("STRIPE_API_KEY", "sk_test_phase2".to_owned()),
        ("STRIPE_WEBHOOK_SECRET", "whsec_phase2_stripe".to_owned()),
        ("STRIPE_API_BASE_URL", stripe_mock.base_url.clone()),
        ("ABACATEPAY_API_KEY", "ak_test_phase2".to_owned()),
        (
            "ABACATEPAY_WEBHOOK_SECRET",
            "whsec_phase2_abacate".to_owned(),
        ),
        (
            "ABACATEPAY_WEBHOOK_PUBLIC_KEY",
            "whpub_phase2_abacate".to_owned(),
        ),
        (
            "ABACATEPAY_API_BASE_URL",
            format!("{}/v2", abacate_mock.base_url),
        ),
        ("POLAR_ACCESS_TOKEN", "polar_access_phase2".to_owned()),
        ("POLAR_WEBHOOK_SECRET", POLAR_WEBHOOK_SECRET.to_owned()),
        ("POLAR_API_BASE_URL", polar_mock.base_url.clone()),
        ("WOOVI_APP_ID", "woovi_app_phase2".to_owned()),
        (
            "WOOVI_WEBHOOK_HMAC_SECRET",
            WOOVI_WEBHOOK_HMAC_SECRET.to_owned(),
        ),
        ("WOOVI_API_BASE_URL", woovi_mock.base_url.clone()),
    ]);
    let (server, client) = boot_server(app_handle, &envs).await;

    let alice_email = "billing.owner@example.test";
    let password = "Password123!";
    let _alice_user_id = register_user(&client, "Billing Owner", alice_email, password).await;
    let account_id = create_tenant(&client, "Billing Tenant").await;

    // Provider registry: all four adapters registered (webhook routes exist and
    // fail closed with 401 instead of 404 when the provider is configured).
    for path in [
        "/webhooks/billing/stripe",
        "/webhooks/billing/abacate-pay",
        "/webhooks/billing/polar",
        "/webhooks/billing/woovi",
    ] {
        let resp = client
            .post_raw(
                path,
                &[("stripe-signature", "t=1,v1=deadbeef")],
                b"{}".to_vec(),
            )
            .await;
        assert_eq!(
            resp.status(),
            StatusCode::UNAUTHORIZED,
            "{path} must be registered and fail closed on a bad signature"
        );
    }

    let (status, page) = inertia_page(&client, "/billing").await;
    assert_eq!(status, StatusCode::OK, "/billing must render: {page}");
    let providers = page["props"]["providers"]
        .as_array()
        .expect("billing page providers array");
    let provider_ids = providers
        .iter()
        .filter_map(|entry| entry["provider"].as_str())
        .map(str::to_owned)
        .collect::<Vec<_>>();
    assert_eq!(
        providers.len(),
        4,
        "expected 4 registered providers, got {provider_ids:?}"
    );
    for required in ["stripe", "abacate_pay", "polar", "woovi"] {
        assert!(
            provider_ids.iter().any(|id| id == required),
            "provider {required} missing from /billing props: {provider_ids:?}"
        );
    }

    // ---- Polar: Standard Webhooks HMAC + subscription reconciliation --------
    let polar_subscription_id = "sub_polar_e2e_phase2";
    polar_mock.set(
        "GET",
        &format!("/v1/subscriptions/{polar_subscription_id}"),
        json!({
            "id": polar_subscription_id,
            "status": "active",
            "currency": "usd",
            "amount": 4900,
            "recurring_interval": "month",
            "customer_id": "cus_polar_e2e",
            "product_price_id": "price_polar_e2e",
            "current_period_start": rfc3339(now_sec()),
            "current_period_end": rfc3339(now_sec() + 2_592_000),
            "cancel_at_period_end": false,
            "metadata": { "account_id": account_id, "plan_key": "pro" }
        }),
    );

    let polar_body = serde_json::to_vec(&json!({
        "type": "subscription.active",
        "data": {
            "id": polar_subscription_id,
            "status": "active",
            "customer_id": "cus_polar_e2e"
        }
    }))
    .expect("polar payload");

    let polar_ts = now_sec();
    let pole_webhook_id = "msg_polar_e2e_1";
    let polar_sig = polar_signature(POLAR_WEBHOOK_SECRET, pole_webhook_id, polar_ts, &polar_body);
    let polar_headers = [
        ("webhook-id", pole_webhook_id.to_owned()),
        ("webhook-timestamp", polar_ts.to_string()),
        ("webhook-signature", polar_sig),
    ];
    let polar_header_refs = polar_headers
        .iter()
        .map(|(k, v)| (*k, v.as_str()))
        .collect::<Vec<_>>();

    let resp = client
        .post_raw("/webhooks/billing/polar", &polar_header_refs, polar_body.clone())
        .await;
    let status = resp.status();
    let body = resp.text().await.unwrap_or_default();
    assert_eq!(status, StatusCode::OK, "polar webhook failed: {body}");
    assert_eq!(json_body(&body)["duplicate"], false, "polar: {body}");

    let resp = client
        .post_raw("/webhooks/billing/polar", &polar_header_refs, polar_body.clone())
        .await;
    let status = resp.status();
    let body = resp.text().await.unwrap_or_default();
    assert_eq!(status, StatusCode::OK, "polar retry failed: {body}");
    assert_eq!(json_body(&body)["duplicate"], true, "polar retry: {body}");

    // ---- Woovi: x-openpix-signature HMAC + PIX_AUTOMATIC_APPROVED ----------
    let woovi_subscription_id = "sub_woovi_e2e_phase2";
    woovi_mock.set(
        "GET",
        &format!("/api/v1/subscriptions/{woovi_subscription_id}"),
        json!({
            "subscription": {
                "id": woovi_subscription_id,
                "status": "ACTIVE",
                "value": 4990,
                "currency": "BRL",
                "type": "PIX_RECURRING",
                "frequency": "MONTHLY",
                "customer": { "correlationID": "cus_woovi_e2e" },
                "pixRecurring": { "status": "ACTIVE" },
                "additionalInfo": [
                    { "key": "account_id", "value": account_id },
                    { "key": "plan_key", "value": "pro" }
                ]
            }
        }),
    );

    let woovi_body = serde_json::to_vec(&json!({
        "event": "PIX_AUTOMATIC_APPROVED",
        "eventId": "evt_woovi_e2e_phase2",
        "subscription": {
            "id": woovi_subscription_id,
            "status": "ACTIVE",
            "pixRecurring": { "status": "ACTIVE" }
        }
    }))
    .expect("woovi payload");
    let woovi_sig = hmac_sha256_base64(WOOVI_WEBHOOK_HMAC_SECRET, &woovi_body);

    let resp = client
        .post_raw(
            "/webhooks/billing/woovi",
            &[("x-openpix-signature", woovi_sig.as_str())],
            woovi_body.clone(),
        )
        .await;
    let status = resp.status();
    let body = resp.text().await.unwrap_or_default();
    assert_eq!(status, StatusCode::OK, "woovi webhook failed: {body}");
    assert_eq!(json_body(&body)["duplicate"], false, "woovi: {body}");

    let resp = client
        .post_raw(
            "/webhooks/billing/woovi",
            &[("x-openpix-signature", woovi_sig.as_str())],
            woovi_body.clone(),
        )
        .await;
    let status = resp.status();
    let body = resp.text().await.unwrap_or_default();
    assert_eq!(status, StatusCode::OK, "woovi retry failed: {body}");
    assert_eq!(json_body(&body)["duplicate"], true, "woovi retry: {body}");

    // Bad HMAC must fail closed without persisting an event.
    let resp = client
        .post_raw(
            "/webhooks/billing/woovi",
            &[("x-openpix-signature", "bm90LWEtcmVhbC1zaWduYXR1cmU=")],
            woovi_body.clone(),
        )
        .await;
    assert_eq!(
        resp.status(),
        StatusCode::UNAUTHORIZED,
        "woovi bad signature must return 401"
    );

    // ---- Persisted reconciliation state ------------------------------------
    let app_scoped = db_app(db_name);
    app_scoped
        .scope(async || -> laravel::Result<()> {
            let admin = db::connection("admin")?;

            let polar_status = admin
                .query(
                    "SELECT status FROM billing_webhook_events \
                     WHERE provider = 'polar' AND provider_event_id = 'msg_polar_e2e_1'",
                )
                .scalar::<String>()
                .await?
                .unwrap_or_default();
            assert_eq!(
                polar_status, "processed",
                "polar webhook must be persisted as processed"
            );

            let woovi_row = admin
                .query(
                    "SELECT event_type, entity_external_id, status FROM billing_webhook_events \
                     WHERE provider = 'woovi' AND provider_event_id = 'evt_woovi_e2e_phase2'",
                )
                .select()
                .await?;
            assert_eq!(woovi_row.len(), 1, "woovi webhook must persist exactly one row");
            let row = &woovi_row[0];
            assert_eq!(
                row.try_get::<String>(0).expect("event type"),
                "PIX_AUTOMATIC_APPROVED"
            );
            assert_eq!(
                row.try_get::<String>(1).expect("entity id"),
                woovi_subscription_id
            );
            assert_eq!(
                row.try_get::<String>(2).expect("status"),
                "processed",
                "PIX_AUTOMATIC_APPROVED must be reconciled, not ignored"
            );

            let woovi_sub_status = admin
                .query(AssertSqlSafe(format!(
                    "SELECT status FROM billing_subscriptions \
                     WHERE provider = 'woovi' AND provider_subscription_id = '{woovi_subscription_id}'"
                )))
                .scalar::<String>()
                .await?
                .unwrap_or_default();
            assert_eq!(
                woovi_sub_status, "active",
                "woovi reconcile must upsert an active subscription"
            );

            let polar_sub_status = admin
                .query(AssertSqlSafe(format!(
                    "SELECT status FROM billing_subscriptions \
                     WHERE provider = 'polar' AND provider_subscription_id = '{polar_subscription_id}'"
                )))
                .scalar::<String>()
                .await?
                .unwrap_or_default();
            assert_eq!(
                polar_sub_status, "active",
                "polar reconcile must upsert an active subscription"
            );

            let entitlements = admin
                .query(AssertSqlSafe(format!(
                    "SELECT count(*) FROM account_entitlements \
                     WHERE account_id = '{account_id}'::uuid AND revoked_at IS NULL"
                )))
                .scalar::<i64>()
                .await?
                .unwrap_or(0);
            assert!(
                entitlements > 0,
                "webhook reconciliation must grant entitlements, got {entitlements}"
            );

            // Both reconciles hit their provider mock exactly once.
            let polar_calls = polar_mock
                .requests()
                .iter()
                .filter(|r| r.path.ends_with(polar_subscription_id))
                .count();
            assert_eq!(
                polar_calls, 1,
                "duplicate polar delivery must not re-reconcile (calls={polar_calls})"
            );
            let woovi_calls = woovi_mock
                .requests()
                .iter()
                .filter(|r| r.path.ends_with(woovi_subscription_id))
                .count();
            assert_eq!(
                woovi_calls, 1,
                "duplicate woovi delivery must not re-reconcile (calls={woovi_calls})"
            );

            println!(
                "PROOF phase2_02_four_provider_billing_and_polar_woovi_webhooks: providers={} polar_status={} woovi_event=PIX_AUTOMATIC_APPROVED woovi_status=processed woovi_subscription=active polar_subscription=active entitlements={} bad_signature=401 duplicate_retries=idempotent",
                provider_ids.len(),
                polar_status,
                entitlements
            );
            Ok(())
        })
        .await
        .expect("test_p2_02 assertions");

    polar_mock.stop().await;
    woovi_mock.stop().await;
    stripe_mock.stop().await;
    abacate_mock.stop().await;
    server.stop().await;
}

// ---------------------------------------------------------------------------
// Scenario 3: cross-tenant RLS isolation across every Phase 2 module
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_p2_03_cross_tenant_rls_isolation_phase2_and_projects() {
    let _guard = E2E_LOCK.lock().await;
    let app_handle = phase2_app().await;
    let db_name = "kit_p2_e2e_03";
    prepare_database(db_name).await;

    let migrate_envs = [
        ("BILLING_PII_KEY", BILLING_PII_KEY),
        ("BILLING_PII_HASH_KEY", BILLING_PII_HASH_KEY),
    ];
    run_app_migrate(
        &app_handle.binary,
        &app_handle.app_dir,
        db_name,
        &migrate_envs,
    );

    let envs = base_envs(db_name);
    let (server, alice) = boot_server(app_handle, &envs).await;
    let app = db_app(db_name);

    let password = "Password123!";
    let alice_user_id = register_user(&alice, "Alice Owner", "alice.owner@example.test", password).await;
    let alice_account_id = create_tenant(&alice, "Tenant Alpha").await;

    let bob = HttpClient::new(server.base_url.clone());
    let _bob_user_id = register_user(&bob, "Bob Owner", "bob.owner@example.test", password).await;
    let bob_account_id = create_tenant(&bob, "Tenant Beta").await;
    assert_ne!(
        alice_account_id, bob_account_id,
        "each registration must own a distinct tenant"
    );

    // ---- Sample Projects ---------------------------------------------------
    let (status, page) = inertia_page(&alice, "/projects").await;
    assert_eq!(status, StatusCode::OK, "alice /projects: {page}");
    assert_eq!(
        page["props"]["projects"].as_array().map(Vec::len),
        Some(0),
        "alice starts with no projects"
    );

    let resp = alice
        .post_json(
            "/projects",
            json!({ "name": "Alpha Project", "description": "Phase 2 sample" }),
        )
        .await;
    let status = resp.status();
    let body = resp.text().await.unwrap_or_default();
    assert_eq!(status, StatusCode::CREATED, "create project: {body}");
    let project_id = json_body(&body)["project"]["id"]
        .as_str()
        .expect("project id")
        .to_owned();

    let (_, page) = inertia_page(&alice, "/projects").await;
    assert_eq!(
        page["props"]["projects"].as_array().map(Vec::len),
        Some(1),
        "alice sees her own project"
    );

    let resp = alice
        .post_json(&format!("/projects/{project_id}/toggle"), json!({}))
        .await;
    let status = resp.status();
    let body = resp.text().await.unwrap_or_default();
    assert_eq!(status, StatusCode::OK, "toggle project: {body}");
    assert_eq!(
        json_body(&body)["project"]["status"], "archived",
        "active project toggles to archived: {body}"
    );

    let (_, page) = inertia_page(&bob, "/projects").await;
    assert_eq!(
        page["props"]["projects"].as_array().map(Vec::len),
        Some(0),
        "tenant B must not see tenant A projects"
    );
    assert_eq!(
        bob.post_json(&format!("/projects/{project_id}/toggle"), json!({}))
            .await
            .status(),
        StatusCode::NOT_FOUND,
        "tenant B toggle of tenant A project must 404"
    );
    assert_eq!(
        bob.delete(&format!("/projects/{project_id}")).await.status(),
        StatusCode::NOT_FOUND,
        "tenant B delete of tenant A project must 404"
    );
    let resp = alice.delete(&format!("/projects/{project_id}")).await;
    let status = resp.status();
    let body = resp.text().await.unwrap_or_default();
    assert_eq!(status, StatusCode::OK, "alice delete: {body}");

    // ---- Storage -----------------------------------------------------------
    let payload = b"hello phase2 storage";
    let resp = alice
        .post_json(
            "/storage/objects",
            json!({
                "key": "e2e/hello.txt",
                "contentBase64": BASE64_STANDARD.encode(payload),
                "contentType": "text/plain",
                "originalFilename": "hello.txt"
            }),
        )
        .await;
    let status = resp.status();
    let body = resp.text().await.unwrap_or_default();
    assert_eq!(status, StatusCode::CREATED, "upload object: {body}");
    let object_id = json_body(&body)["object"]["id"]
        .as_str()
        .expect("storage object id")
        .to_owned();

    let resp = alice
        .post_json(
            "/storage/objects/signed-download",
            json!({ "key": "e2e/hello.txt" }),
        )
        .await;
    let status = resp.status();
    let body = resp.text().await.unwrap_or_default();
    assert_eq!(status, StatusCode::OK, "signed download url: {body}");
    let signed_url = json_body(&body)["url"]
        .as_str()
        .expect("signed url")
        .to_owned();
    let signed_path = signed_url
        .split_once("://")
        .and_then(|(_, rest)| rest.find('/').map(|idx| &rest[idx..]))
        .unwrap_or(signed_url.as_str())
        .to_owned();

    // Fetch OUTSIDE the authenticated session: signed URLs must stand alone.
    let anonymous = HttpClient::new(server.base_url.clone());
    let resp = anonymous.get(&signed_path).await;
    let status = resp.status();
    let fetched = resp.bytes().await.unwrap_or_default();
    assert_eq!(status, StatusCode::OK, "signed fetch must be anonymous: {signed_path}");
    assert_eq!(
        fetched.as_ref(),
        payload,
        "signed fetch must return the exact uploaded bytes"
    );

    let resp = bob.get("/storage/objects").await;
    let bob_objects = resp.json::<Value>().await.expect("bob storage json");
    assert_eq!(
        bob_objects["objects"].as_array().map(Vec::len),
        Some(0),
        "tenant B must not list tenant A storage objects"
    );
    assert_eq!(
        bob.delete(&format!("/storage/objects/{object_id}")).await.status(),
        StatusCode::NOT_FOUND,
        "tenant B delete of tenant A object must 404"
    );

    // ---- Privacy -----------------------------------------------------------
    let resp = alice
        .post_json(
            "/settings/privacy/consents",
            json!({ "purpose": "marketing", "policy_version": "2026-01" }),
        )
        .await;
    let status = resp.status();
    let body = resp.text().await.unwrap_or_default();
    assert_eq!(status, StatusCode::OK, "record consent: {body}");

    let resp = alice.post_empty("/settings/privacy/exports").await;
    let status = resp.status();
    let body = resp.text().await.unwrap_or_default();
    assert!(status.is_success(), "request export: {body}");

    let alice_exports = alice
        .get("/settings/privacy/exports")
        .await
        .json::<Value>()
        .await
        .expect("alice exports json");
    assert_eq!(
        alice_exports["exports"].as_array().map(Vec::len),
        Some(1),
        "alice sees her own export: {alice_exports}"
    );
    let bob_exports = bob
        .get("/settings/privacy/exports")
        .await
        .json::<Value>()
        .await
        .expect("bob exports json");
    assert_eq!(
        bob_exports["exports"].as_array().map(Vec::len),
        Some(0),
        "tenant B must not see tenant A exports"
    );
    let bob_consents = bob
        .get("/settings/privacy/consents")
        .await
        .json::<Value>()
        .await
        .expect("bob consents json");
    assert_eq!(
        bob_consents["consents"].as_array().map(Vec::len),
        Some(0),
        "tenant B must not see tenant A consents"
    );

    // ---- Notifications -----------------------------------------------------
    let alice_account = alice_account_id.parse::<kit_core::tenancy::AccountId>().expect("account id");
    let alice_user = alice_user_id.parse::<kit_core::tenancy::UserId>().expect("user id");
    let notification_id = Uuid::now_v7();
    let app_user = db_app_as_app_user(db_name);
    app_user
        .scope(async || -> laravel::Result<()> {
            kit_core::tenancy::with_tenant_tx(alice_account, async move |tx| {
                let account_uuid = alice_account.as_uuid();
                let user_uuid = alice_user.as_uuid();
                db::query!(
                    tx,
                    "INSERT INTO public.notifications (id, account_id, user_id, category, kind, title, body)
                     VALUES ({notification_id}, {account_uuid}, {user_uuid}, 'billing', 'info', 'Phase 2 notification', 'Seed row')"
                )
                .statement()
                .await?;
                Ok(())
            })
            .await
        })
        .await
        .expect("seed notification as app_user");

    let resp = alice.get("/notifications/unread-count").await;
    let alice_unread = resp.json::<Value>().await.expect("alice unread json");
    assert_eq!(
        alice_unread["unreadCount"], 1,
        "alice must see exactly one unread notification: {alice_unread}"
    );
    let resp = bob.get("/notifications/unread-count").await;
    let bob_unread = resp.json::<Value>().await.expect("bob unread json");
    assert_eq!(
        bob_unread["unreadCount"], 0,
        "tenant B must see no unread notifications"
    );

    let channel = format!("private-account.{alice_account_id}.notifications");
    let resp = alice
        .post_json(
            "/broadcasting/auth",
            json!({ "socket_id": "1234.5678", "channel_name": channel }),
        )
        .await;
    let status = resp.status();
    let body = resp.text().await.unwrap_or_default();
    assert_eq!(status, StatusCode::OK, "tenant A member authorizes: {body}");
    assert!(
        json_body(&body)["auth"].is_string(),
        "channel authorization returns a signed auth token: {body}"
    );

    let resp = bob
        .post_json(
            "/broadcasting/auth",
            json!({ "socket_id": "1234.5678", "channel_name": channel }),
        )
        .await;
    assert_eq!(
        resp.status(),
        StatusCode::FORBIDDEN,
        "tenant B must not authorize tenant A private channel"
    );

    // ---- OAuth connections -------------------------------------------------
    let keyring = kit_oauth::OAuthTokenKeyring::from_base64("k1", OAUTH_ENCRYPTION_KEY)
        .expect("oauth keyring");
    let connection_id = Uuid::now_v7();
    let aad = kit_oauth::TokenEnvelopeAad::new(
        alice_account,
        connection_id,
        "google",
        kit_oauth::EnvelopePurpose::AccessToken,
    );
    let sealed = keyring.encrypt(&aad, b"oauth-access-token").expect("seal token");
    app.scope(async || -> laravel::Result<()> {
        db::connection("admin")?
            .query(AssertSqlSafe(format!(
                "INSERT INTO oauth_connections \
                 (id, account_id, connected_by_user_id, provider, provider_account_id, \
                  provider_account_label, status, scopes, key_id, access_token_encrypted) \
                 VALUES ('{connection_id}', '{alice_account_id}', '{alice_user_id}', 'google', \
                  'google-sub-e2e', 'Alice Google', 'active', '[]'::jsonb, 'k1', \
                  decode('{ciphertext}', 'hex'))",
                ciphertext = sealed
                    .iter()
                    .map(|byte| format!("{byte:02x}"))
                    .collect::<String>()
            )))
            .statement()
            .await?;
        Ok(())
    })
    .await
    .expect("seed oauth connection");

    let alice_connections = alice
        .get("/oauth/connections")
        .await
        .json::<Value>()
        .await
        .expect("alice connections json");
    assert_eq!(
        alice_connections["connections"].as_array().map(Vec::len),
        Some(1),
        "alice sees her own oauth connection: {alice_connections}"
    );
    let bob_connections = bob
        .get("/oauth/connections")
        .await
        .json::<Value>()
        .await
        .expect("bob connections json");
    assert_eq!(
        bob_connections["connections"].as_array().map(Vec::len),
        Some(0),
        "tenant B must not see tenant A oauth connections"
    );
    assert_eq!(
        bob.post_json(&format!("/oauth/connections/{connection_id}/revoke"), json!({}))
            .await
            .status(),
        StatusCode::NOT_FOUND,
        "tenant B revoke of tenant A connection must 404"
    );
    let (status, page) = inertia_page(&alice, "/settings/connections").await;
    assert_eq!(status, StatusCode::OK, "alice /settings/connections: {page}");

    // ---- API keys ----------------------------------------------------------
    let resp = alice
        .post_json(
            "/settings/api-keys",
            json!({
                "name": "Tenant A key",
                "environment": "test",
                "scopes": [kit_api::PERMISSION_READ]
            }),
        )
        .await;
    let status = resp.status();
    let body = resp.text().await.unwrap_or_default();
    assert_eq!(status, StatusCode::CREATED, "create api key: {body}");
    let created = json_body(&body);
    let api_key_id = created["apiKey"]["id"]
        .as_str()
        .expect("api key id")
        .to_owned();
    let plaintext = created["plaintextKey"]
        .as_str()
        .expect("plaintext api key")
        .to_owned();
    assert!(
        plaintext.starts_with("krk_test_") || plaintext.starts_with("krk_"),
        "one-time plaintext key must be exposed once: {plaintext}"
    );

    let (status, page) = inertia_page(&bob, "/settings/api-keys").await;
    assert_eq!(status, StatusCode::OK, "bob api keys page: {page}");
    let bob_keys = page["props"]["apiKeys"]
        .as_array()
        .cloned()
        .or_else(|| page["props"]["keys"].as_array().cloned())
        .expect("bob api keys array");
    assert!(
        bob_keys.is_empty(),
        "tenant B must not see tenant A api keys: {bob_keys:?}"
    );
    assert_eq!(
        bob.delete(&format!("/settings/api-keys/{api_key_id}")).await.status(),
        StatusCode::NOT_FOUND,
        "tenant B revoke of tenant A api key must 404"
    );

    // ---- Flags and experiments --------------------------------------------
    app.scope(async || -> laravel::Result<()> {
        let admin = db::connection("admin")?;
        admin
            .query(AssertSqlSafe(format!(
                "INSERT INTO feature_flags (id, flag_key, name, enabled, rollout_percentage, salt) \
                 VALUES ('{}', 'e2e.phase2.flag', 'Phase 2 flag', true, 100, 'phase2-e2e')",
                Uuid::now_v7()
            )))
            .statement()
            .await?;
        admin
            .query(AssertSqlSafe(format!(
                "INSERT INTO experiments \
                 (id, experiment_key, name, status, salt, variants, traffic_percentage, started_at) \
                 VALUES ('{}', 'e2e.phase2.experiment', 'Phase 2 experiment', 'running', \
                  'phase2-e2e', '[{{\"key\":\"control\",\"label\":\"Control\",\"weight\":50}},{{\"key\":\"variant-a\",\"label\":\"Variant A\",\"weight\":50}}]'::jsonb, \
                  100, now())",
                Uuid::now_v7()
            )))
            .statement()
            .await?;
        Ok(())
    })
    .await
    .expect("seed flags");

    let first = alice
        .get("/api/flags/evaluate/e2e.phase2.flag")
        .await
        .json::<Value>()
        .await
        .expect("flag evaluate json");
    let second = alice
        .get("/api/flags/evaluate/e2e.phase2.flag")
        .await
        .json::<Value>()
        .await
        .expect("flag evaluate json");
    assert_eq!(first["released"], true, "100% rollout must release: {first}");
    assert_eq!(
        first["released"], second["released"],
        "flag evaluation must be deterministic"
    );

    let assign_one = alice
        .post_json("/api/experiments/e2e.phase2.experiment/assign", json!({}))
        .await
        .json::<Value>()
        .await
        .expect("experiment assign json");
    let assign_two = alice
        .post_json("/api/experiments/e2e.phase2.experiment/assign", json!({}))
        .await
        .json::<Value>()
        .await
        .expect("experiment assign json");
    let variant_one = assign_one["assignment"]["variant"]
        .as_str()
        .unwrap_or_default()
        .to_owned();
    assert!(
        !variant_one.is_empty(),
        "experiment assignment must return a variant: {assign_one}"
    );
    assert_eq!(
        assign_one["assignment"]["variant"], assign_two["assignment"]["variant"],
        "experiment assignment must be deterministic"
    );

    // Tenant owners must not hold flags.read/flags.manage: probing another
    // tenant's experiment subject or forcing an explicit variant must 403.
    let forbidden_assign = alice
        .post_json(
            "/api/experiments/e2e.phase2.experiment/assign",
            json!({
                "subjectType": "account",
                "subjectKey": bob_account_id.clone()
            }),
        )
        .await;
    assert_eq!(
        forbidden_assign.status(),
        StatusCode::FORBIDDEN,
        "tenant owner must not assign another tenant's account"
    );
    let forbidden_exposure = alice
        .post_json(
            "/api/experiments/e2e.phase2.experiment/exposures",
            json!({
                "subjectType": "account",
                "subjectKey": bob_account_id.clone()
            }),
        )
        .await;
    assert_eq!(
        forbidden_exposure.status(),
        StatusCode::FORBIDDEN,
        "tenant owner must not expose another tenant's account"
    );
    let forbidden_variant = alice
        .post_json(
            "/api/experiments/e2e.phase2.experiment/exposures",
            json!({ "variant": "variant-a" }),
        )
        .await;
    assert_eq!(
        forbidden_variant.status(),
        StatusCode::FORBIDDEN,
        "tenant owner must not supply an explicit variant override"
    );

    println!(
        "PROOF phase2_03_cross_tenant_rls_isolation_phase2_and_projects: projects_isolation=404 storage_isolation=404 signed_url_anonymous_bytes=match privacy_isolation=0 notifications_unread=a:1,b:0 channel_auth=a:200,b:403 oauth_isolation=404 api_key_isolation=404 flag_released={} experiment_variant={}",
        first["released"], variant_one
    );

    server.stop().await;
}

// ---------------------------------------------------------------------------
// Scenario 4: platform-admin gates and append-only audit
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_p2_04_platform_admin_gates_and_append_only_audit() {
    let _guard = E2E_LOCK.lock().await;
    let app_handle = phase2_app().await;
    let db_name = "kit_p2_e2e_04";
    prepare_database(db_name).await;

    let migrate_envs = [
        ("BILLING_PII_KEY", BILLING_PII_KEY),
        ("BILLING_PII_HASH_KEY", BILLING_PII_HASH_KEY),
    ];
    run_app_migrate(
        &app_handle.binary,
        &app_handle.app_dir,
        db_name,
        &migrate_envs,
    );

    let envs = base_envs(db_name);
    let (server, alice) = boot_server(app_handle, &envs).await;
    let app = db_app(db_name);

    let password = "Password123!";
    let alice_user_id = register_user(&alice, "Alice Owner", "alice.admin@example.test", password).await;
    let alice_account_id = create_tenant(&alice, "Alice Tenant").await;

    // Tenant owner: holds every tenant permission but is not a platform admin.
    let alice_permissions = scalar_i64(
        &app,
        "admin",
        &format!(
            "SELECT count(*) FROM role_has_permissions rp \
             JOIN model_has_roles mr ON mr.role_id = rp.role_id \
             WHERE mr.model_id = '{alice_user_id}'::uuid"
        ),
    )
    .await;
    assert!(
        alice_permissions >= 20,
        "tenant owner must hold the full permission catalog, got {alice_permissions}"
    );

    for path in [
        "/admin",
        "/admin/users",
        "/admin/accounts",
        "/admin/billing",
        "/admin/flags",
        "/admin/audit",
        "/admin/jobs",
    ] {
        let (status, page) = inertia_page(&alice, path).await;
        assert_eq!(
            status,
            StatusCode::FORBIDDEN,
            "non-platform-admin must get 403 on {path}: {page}"
        );
    }

    let (status, page) = inertia_page(&alice, "/dashboard").await;
    assert_eq!(status, StatusCode::OK, "alice dashboard: {page}");
    assert_eq!(
        page["props"]["adminNavigation"].as_array().map(Vec::len),
        Some(0),
        "non-platform-admin shared props must expose no admin links: {page}"
    );

    // Promote Bob through the admin database, then re-login: gates flip.
    let bob = HttpClient::new(server.base_url.clone());
    let bob_user_id = register_user(&bob, "Bob Admin", "bob.admin@example.test", password).await;
    app.scope(async || -> laravel::Result<()> {
        db::connection("admin")?
            .query(AssertSqlSafe(format!(
                "UPDATE users SET is_platform_admin = true WHERE id = '{bob_user_id}'::uuid"
            )))
            .statement()
            .await?;
        Ok(())
    })
    .await
    .expect("promote platform admin");
    login(&bob, "bob.admin@example.test", password).await;

    for path in [
        "/admin",
        "/admin/users",
        &format!("/admin/users/{alice_user_id}"),
        "/admin/accounts",
        "/admin/billing",
        "/admin/flags",
        "/admin/audit",
        "/admin/jobs",
    ] {
        let (status, page) = inertia_page(&bob, path).await;
        assert_eq!(
            status,
            StatusCode::OK,
            "platform admin must receive 200 on {path}: {page}"
        );
        assert!(
            page["props"].is_object(),
            "admin page {path} must render props: {page}"
        );
    }

    let (status, page) = inertia_page(&bob, "/dashboard").await;
    assert_eq!(status, StatusCode::OK, "bob dashboard: {page}");
    let admin_nav = page["props"]["adminNavigation"]
        .as_array()
        .expect("adminNavigation array");
    assert!(
        !admin_nav.is_empty(),
        "platform admin must receive admin navigation: {page}"
    );

    // Audit note: platform admin appends, app_user can neither rewrite nor delete.
    let resp = bob
        .post_json(
            "/admin/billing/audit-note",
            json!({
                "accountId": alice_account_id,
                "subject": "Manual reconciliation",
                "note": "Phase 2 audit note"
            }),
        )
        .await;
    let status = resp.status();
    let body = resp.text().await.unwrap_or_default();
    assert_eq!(status, StatusCode::OK, "audit note: {body}");
    assert_eq!(
        json_body(&body)["action"],
        "admin.billing.note_recorded",
        "audit note response: {body}"
    );

    let audit_rows = scalar_i64(
        &app,
        "admin",
        "SELECT count(*) FROM kit_audit_events WHERE action = 'admin.billing.note_recorded'",
    )
    .await;
    assert_eq!(audit_rows, 1, "audit note must be appended to kit_audit_events");

    let update_state = sqlstate_of_query(
        &app,
        "app",
        "UPDATE kit_audit_events SET action = 'tampered' WHERE action = 'admin.billing.note_recorded'",
    )
    .await;
    assert_eq!(
        update_state.as_deref(),
        Some("42501"),
        "app_user UPDATE on kit_audit_events must fail closed, got {update_state:?}"
    );
    let delete_state = sqlstate_of_query(
        &app,
        "app",
        "DELETE FROM kit_audit_events WHERE action = 'admin.billing.note_recorded'",
    )
    .await;
    assert_eq!(
        delete_state.as_deref(),
        Some("42501"),
        "app_user DELETE on kit_audit_events must fail closed, got {delete_state:?}"
    );

    // Even the migration role is refused: the append-only trigger fires.
    let admin_update = app
        .scope(async || -> laravel::Result<String> {
            let err = db::connection("admin")?
                .query(
                    "UPDATE kit_audit_events SET action = 'tampered' WHERE action = 'admin.billing.note_recorded'",
                )
                .statement()
                .await
                .expect_err("append-only trigger must refuse updates");
            Ok(err.to_string())
        })
        .await
        .expect("append-only probe");
    assert!(
        admin_update.contains("append-only"),
        "append-only trigger must reject updates for every role, got {admin_update}"
    );

    let remaining = scalar_i64(
        &app,
        "admin",
        "SELECT count(*) FROM kit_audit_events WHERE action = 'admin.billing.note_recorded'",
    )
    .await;
    assert_eq!(remaining, 1, "audit row must survive every refused mutation");

    println!(
        "PROOF phase2_04_platform_admin_gates_and_append_only_audit: owner_permissions={} non_admin_pages=403 admin_navigation=[] promoted_pages=200 admin_nav_items={} audit_action=admin.billing.note_recorded audit_rows=1 app_user_update=42501 app_user_delete=42501 trigger=append_only",
        alice_permissions,
        admin_nav.len()
    );

    server.stop().await;
}

// ---------------------------------------------------------------------------
// Scenario 5: MCP outside CSRF/origin policy, PG rate limiting, entitlements
// ---------------------------------------------------------------------------

/// Gated tool: requires the caller's key scope plus `mcp.pro`.
#[derive(Debug)]
struct GatedTool;

#[async_trait::async_trait]
impl kit_mcp::McpTool for GatedTool {
    fn descriptor(&self) -> kit_mcp::McpToolDescriptor {
        kit_mcp::McpToolDescriptor {
            name: "kit.gated".to_owned(),
            description: "Entitlement-gated Phase 2 tool".to_owned(),
            input_schema: json!({ "type": "object", "properties": {} }),
            required_scopes: vec![kit_api::PERMISSION_READ.to_owned()],
            required_entitlement: Some(MCP_GATED_ENTITLEMENT.to_owned()),
        }
    }

    async fn call(
        &self,
        _ctx: &kit_mcp::McpCallContext,
        _arguments: Value,
    ) -> Result<kit_mcp::McpToolOutput, kit_mcp::McpError> {
        Ok(kit_mcp::McpToolOutput::success(vec![
            kit_mcp::McpContentBlock::text("gated-ok"),
        ]))
    }
}

fn mcp_harness_app(db_name: &str, server: kit_mcp::McpServer) -> Application {
    let admin_url = admin_db_url(db_name);
    let app_url = app_db_url(db_name);
    Application::configure()
        .replace_env(Env::default())
        .with_config(move |config, _| {
            config.cache.default = "memory".into();
            config.queue.default = "sync".into();
            config.database.default = "app".into();
            config.database.add_connection(
                "app",
                ConnectionConfig::new(app_url.clone()).max_connections(8),
            );
            config
                .database
                .add_connection("admin", ConnectionConfig::new(admin_url));
        })
        .with_services(move |registrar| {
            registrar.instance(server);
        })
        .with_routing(|routing, _| {
            routing.routes(|routes| {
                let api_service = kit_api::ApiKeyService::new(
                    kit_api::ApiConfig::default(),
                    Arc::new(kit_api::PostgresAccountPrincipalResolver::new("web")),
                    Arc::new(kit_api::PostgresRateLimiter::new(
                        kit_api::RateLimitConfig::default(),
                    )),
                );
                let auth = kit_api::AuthenticateApiKey::new(api_service).with_realm("mcp");
                kit_mcp::register_mcp_routes(routes, auth, "/mcp");
            });
        })
        .create()
}

async fn post_mcp(
    app: &Application,
    token: Option<&str>,
    headers: &[(&str, &str)],
    body: Value,
) -> TestResponse {
    Box::pin(async move {
        let mut request = app.post("/mcp");
        for &(name, value) in headers {
            request = request.header(name, value);
        }
        if let Some(token) = token {
            request = request.header("authorization", format!("Bearer {token}"));
        }
        request.json(body).await
    })
    .await
}

fn rpc_ping(id: u64) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "method": "ping" })
}

#[tokio::test]
async fn test_p2_05_mcp_outside_csrf_origin_rate_limit_entitlements() {
    let _guard = E2E_LOCK.lock().await;
    let app_handle = phase2_app().await;
    let db_name = "kit_p2_e2e_05";
    prepare_database(db_name).await;

    let migrate_envs = [
        ("BILLING_PII_KEY", BILLING_PII_KEY),
        ("BILLING_PII_HASH_KEY", BILLING_PII_HASH_KEY),
    ];
    run_app_migrate(
        &app_handle.binary,
        &app_handle.app_dir,
        db_name,
        &migrate_envs,
    );

    let allowed_origin = format!("http://127.0.0.1:{PHASE2_APP_PORT}");
    let mut envs = base_envs(db_name);
    envs.push(("MCP_ALLOWED_ORIGINS", allowed_origin.clone()));
    let (server, alice) = boot_server(app_handle, &envs).await;
    let app = db_app(db_name);

    let password = "Password123!";
    let _alice_user_id = register_user(&alice, "Alice Mcp", "alice.mcp@example.test", password).await;
    let alice_account_id = create_tenant(&alice, "MCP Tenant").await;
    let alice_account = alice_account_id
        .parse::<kit_core::tenancy::AccountId>()
        .expect("account id");

    // Rate-limited key: 2 requests per minute, one scope the owner holds.
    let resp = alice
        .post_json(
            "/settings/api-keys",
            json!({
                "name": "MCP rate limited",
                "environment": "test",
                "scopes": [kit_api::PERMISSION_READ],
                "rateLimitPerMinute": 2
            }),
        )
        .await;
    let status = resp.status();
    let body = resp.text().await.unwrap_or_default();
    assert_eq!(status, StatusCode::CREATED, "create rate-limited key: {body}");
    let limited_key = json_body(&body)["plaintextKey"]
        .as_str()
        .expect("limited plaintext key")
        .to_owned();
    let limited_key_id = json_body(&body)["apiKey"]["id"]
        .as_str()
        .expect("limited key id")
        .to_owned();

    // A second key for the in-process entitlement harness (its own bucket).
    let resp = alice
        .post_json(
            "/settings/api-keys",
            json!({
                "name": "MCP harness",
                "environment": "test",
                "scopes": [kit_api::PERMISSION_READ]
            }),
        )
        .await;
    let status = resp.status();
    let body = resp.text().await.unwrap_or_default();
    assert_eq!(status, StatusCode::CREATED, "create harness key: {body}");
    let harness_key = json_body(&body)["plaintextKey"]
        .as_str()
        .expect("harness plaintext key")
        .to_owned();

    // 1. No bearer token: 401 with the MCP challenge, no CSRF cookie needed.
    let resp = alice
        .post_raw("/mcp", &[], serde_json::to_vec(&rpc_ping(1)).expect("ping body"))
        .await;
    assert_eq!(resp.status(), StatusCode::UNAUTHORIZED, "/mcp without bearer");
    let challenge = resp
        .headers()
        .get("www-authenticate")
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default()
        .to_owned();
    assert_eq!(
        challenge, "Bearer realm=\"mcp\"",
        "MCP must advertise its bearer realm, got {challenge:?}"
    );

    // 2. Disallowed browser origin: rejected before rate limiting spends quota.
    let resp = alice
        .post_raw(
            "/mcp",
            &[
                ("authorization", &format!("Bearer {limited_key}")),
                ("origin", "https://evil.example"),
            ],
            serde_json::to_vec(&rpc_ping(2)).expect("ping body"),
        )
        .await;
    let status = resp.status();
    let body = resp.text().await.unwrap_or_default();
    assert_eq!(
        status,
        StatusCode::FORBIDDEN,
        "disallowed origin must be refused outermost: {body}"
    );
    assert_eq!(
        json_body(&body)["error"]["code"], json!(kit_mcp::FORBIDDEN),
        "origin rejection must be a JSON-RPC error: {body}"
    );
    let buckets_after_origin = scalar_i64(
        &app,
        "admin",
        &format!(
            "SELECT COALESCE(sum(request_count), 0) FROM api_key_rate_limits WHERE bucket_key LIKE '%{limited_key_id}%'"
        ),
    )
    .await;
    assert_eq!(
        buckets_after_origin, 0,
        "disallowed origin must not consume rate-limit quota"
    );
    let rows_after_origin = scalar_i64(
        &app,
        "admin",
        "SELECT count(*) FROM api_key_rate_limits",
    )
    .await;
    assert_eq!(
        rows_after_origin, 0,
        "disallowed origin must not insert rate-limit bucket rows"
    );

    // 3. Two valid calls pass; the third is throttled by PostgreSQL state.
    for id in [3_u64, 4] {
        let resp = alice
            .post_raw(
                "/mcp",
                &[
                    ("authorization", &format!("Bearer {limited_key}")),
                    ("origin", &allowed_origin),
                ],
                serde_json::to_vec(&rpc_ping(id)).expect("ping body"),
            )
            .await;
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        assert_eq!(status, StatusCode::OK, "valid MCP call {id}: {body}");
        assert_eq!(json_body(&body)["result"], json!({}), "ping result: {body}");
    }

    let resp = alice
        .post_raw(
            "/mcp",
            &[
                ("authorization", &format!("Bearer {limited_key}")),
                ("origin", &allowed_origin),
            ],
            serde_json::to_vec(&rpc_ping(5)).expect("ping body"),
        )
        .await;
    let status = resp.status();
    let retry_after = resp
        .headers()
        .get("retry-after")
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned);
    let body = resp.text().await.unwrap_or_default();
    assert_eq!(
        status,
        StatusCode::TOO_MANY_REQUESTS,
        "third call inside the window must be throttled: {body}"
    );
    assert!(
        retry_after.is_some(),
        "429 must advertise retry-after: {body}"
    );

    let persisted = scalar_i64(
        &app,
        "admin",
        "SELECT count(*) FROM api_key_rate_limits WHERE request_count >= 2",
    )
    .await;
    assert!(
        persisted >= 1,
        "PostgresRateLimiter must persist the bucket row (rows={persisted})"
    );

    // 4. Entitlement gating with the real PostgresEntitlementChecker.
    let mut registry = kit_mcp::McpRegistry::new();
    registry
        .register_tool(Arc::new(GatedTool))
        .expect("register gated tool");
    let config = kit_mcp::McpConfig::new().with_allowed_origins([allowed_origin.clone()]);
    let server_harness = kit_mcp::McpServer::new(config, registry).with_entitlements(Arc::new(
        kit_billing::PostgresEntitlementChecker::new(),
    ));
    let harness = mcp_harness_app(db_name, server_harness);

    let call_body = json!({
        "jsonrpc": "2.0",
        "id": 10,
        "method": "tools/call",
        "params": { "name": "kit.gated", "arguments": {} }
    });
    let denied = post_mcp(
        &harness,
        Some(&harness_key),
        &[("origin", allowed_origin.as_str())],
        call_body.clone(),
    )
    .await;
    let denied_status = denied.status();
    let denied_body = denied.text();
    assert_eq!(
        denied_status,
        StatusCode::FORBIDDEN,
        "missing entitlement must be forbidden: {denied_body}"
    );
    assert_eq!(
        json_body(&denied_body)["error"]["code"],
        json!(kit_mcp::FORBIDDEN),
        "missing entitlement must map to -32003: {denied_body}"
    );

    // Grant the entitlement inside the tenant transaction as `app_user`.
    let app_user = db_app_as_app_user(db_name);
    app_user
        .scope(async || -> laravel::Result<()> {
            kit_core::tenancy::with_tenant_tx(alice_account, async move |tx| {
                let account_uuid = alice_account.as_uuid();
                db::query!(
                    tx,
                    "INSERT INTO public.account_entitlements \
                     (id, account_id, feature_key, source_type, source_id) \
                     VALUES (gen_random_uuid(), {account_uuid}, 'mcp.pro', 'manual_grant', gen_random_uuid())"
                )
                .statement()
                .await?;
                Ok(())
            })
            .await
        })
        .await
        .expect("grant mcp.pro entitlement");

    let granted = post_mcp(
        &harness,
        Some(&harness_key),
        &[("origin", allowed_origin.as_str())],
        call_body,
    )
    .await;
    let granted_status = granted.status();
    let granted_body = granted.text();
    assert_eq!(
        granted_status,
        StatusCode::OK,
        "granted entitlement must allow the call: {granted_body}"
    );
    assert!(
        granted_body.contains("gated-ok"),
        "gated tool must run once entitled: {granted_body}"
    );

    println!(
        "PROOF phase2_05_mcp_outside_csrf_origin_rate_limit_entitlements: no_bearer=401 challenge={challenge:?} bad_origin=403(-32003) origin_quota_buckets_unchanged={} valid_calls=2 third=429 retry_after={retry_after:?} pg_rate_limit_rows={persisted} entitlement_missing=403(-32003) entitlement_granted=200",
        rows_after_origin
    );

    server.stop().await;
}
