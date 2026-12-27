//! Phase 4 PostgreSQL 17 readiness tests: security/RLS/pool stress/CSRF/MCP/APP_URL,
//! platform-admin audit access/immutability/scrubbing, and health/fail-closed env config.
//!
//! Run with:
//! `KIT_PG_PORT=55483 cargo test -p kit-integration-tests --test phase4_security_audit_health --locked -- --nocapture --test-threads=1`

#![forbid(unsafe_code)]
#![allow(clippy::too_many_lines)]

use std::path::{Path, PathBuf};
use std::process::{Command as StdCommand, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};

use kit_admin::{
    AdminError, AdminService, AuditFilter, PERM_ADMIN_ACCESS, PERM_AUDIT_READ, PostgresAuditHook,
    require_platform_admin,
};
use kit_core::extensions::{AuditEvent, AuditHook, AuditRegistry};
use kit_core::tenancy::{AccountId, AccountKind, AccountRole, ActorContext, UserId, with_tenant_tx};
use kit_flags::FlagsService;
use kit_integration_tests::{
    BILLING_PII_HASH_KEY, BILLING_PII_KEY, E2E_LOCK, HttpClient, ServerGuard, TEST_APP_KEY,
    admin_db_url, app_db_url, bootstrap_db_roles, build_generated_app, kit_cli_bin,
    recreate_database, run_kit_cli_json, sha256_hex, shared_e2e_target_dir, workspace_root,
};
use laravel::Application;
use laravel::config::Env;
use laravel::config::database::ConnectionConfig;
use laravel::db::{self, AssertSqlSafe};
use reqwest::{Client, Method, StatusCode, redirect};
use serde_json::{Value, json};
use tokio::process::Command as TokioCommand;
use tokio::sync::OnceCell;
use uuid::Uuid;

const MAIN_APP_PORT: u16 = 18017;
const DEGRADED_DB_PORT: u16 = 18018;
const BOOT_FAIL_PORT: u16 = 18019;
const NO_APP_KEY_PORT: u16 = 18020;
const V13_APP_PORT: u16 = 18021;
const REG_DISABLED_PORT: u16 = 18022;

const OAUTH_ENCRYPTION_KEY: &str = "MzMzMzMzMzMzMzMzMzMzMzMzMzMzMzMzMzMzMzMzMzM=";
const STORAGE_LOCAL_SIGNING_SECRET: &str = "phase4-sec-local-storage-signing-secret";

const ALL_RLS_TABLES: [&str; 23] = [
    "account_memberships",
    "account_invitations",
    "roles",
    "model_has_roles",
    "model_has_permissions",
    "role_has_permissions",
    "billing_customers",
    "billing_subscriptions",
    "billing_payments",
    "account_entitlements",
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
    "projects",
    "chat_conversations",
    "chat_messages",
];

const PLATFORM_PUBLIC_RLS_TABLES: [&str; 3] = [
    "billing_public_leads",
    "contact_submissions",
    "kit_email_templates",
];

// ---------------------------------------------------------------------------
// Generated Phase 4 application (built once per test binary)
// ---------------------------------------------------------------------------

struct Phase4SecApp {
    _tmp: tempfile::TempDir,
    app_dir: PathBuf,
    binary: PathBuf,
}

static PHASE4_SEC_APP: OnceCell<Phase4SecApp> = OnceCell::const_new();

async fn phase4_sec_app() -> &'static Phase4SecApp {
    PHASE4_SEC_APP
        .get_or_init(|| async {
            let root = workspace_root();
            let kit_cli = kit_cli_bin(&root);
            let target_dir = shared_e2e_target_dir(&root);
            let tmp = tempfile::tempdir().expect("tempdir");
            let app_dir = tmp.path().join("phase4-sec-app");
            let created = run_kit_cli_json(
                &kit_cli,
                &[
                    "new",
                    app_dir.to_str().expect("utf-8 app dir"),
                    "--name",
                    "Phase Four Sec App",
                    "--account-mode",
                    "both",
                    "--modules",
                    "admin,api,auth,billing,flags,mcp,notifications,oauth,privacy,storage,tenancy",
                    "--billing-providers",
                    "stripe,abacate_pay,polar,woovi",
                    "--mail-driver",
                    "smtp",
                    "--kit-path",
                    root.to_str().expect("utf-8 root"),
                    "--json",
                ],
            );
            assert_eq!(created["ok"], true, "kit-cli new: {created}");
            let binary = build_generated_app(&app_dir, &target_dir, "phase-four-sec-app");
            Phase4SecApp {
                _tmp: tmp,
                app_dir,
                binary,
            }
        })
        .await
}

// ---------------------------------------------------------------------------
// Database & server helpers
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

fn db_app_as_app_user(db_name: &str, max_connections: u32) -> Application {
    let app_url = app_db_url(db_name);
    Application::configure()
        .replace_env(Env::default())
        .with_config(move |config, _| {
            config.database.default = "app".into();
            config.database.add_connection(
                "app",
                ConnectionConfig::new(app_url).max_connections(max_connections),
            );
        })
        .create()
}

async fn prepare_database(db_name: &str) {
    recreate_database(db_name)
        .await
        .expect("recreate phase4 database");
    bootstrap_db_roles(db_name).await.expect("bootstrap roles");
}

fn run_app_migrate(binary: &Path, app_dir: &Path, db_name: &str) {
    let out = StdCommand::new(binary)
        .args(["migrate", "--database", "admin", "--force"])
        .current_dir(app_dir)
        .env("APP_BASE_PATH", app_dir)
        .env("APP_ENV", "testing")
        .env("APP_KEY", TEST_APP_KEY)
        .env("DB_CONNECTION", "pgsql")
        .env("DATABASE_URL", app_db_url(db_name))
        .env("DATABASE_ADMIN_URL", admin_db_url(db_name))
        .env("BILLING_PII_KEY", BILLING_PII_KEY)
        .env("BILLING_PII_HASH_KEY", BILLING_PII_HASH_KEY)
        .env("OAUTH_ENCRYPTION_KEY", OAUTH_ENCRYPTION_KEY)
        .env("STORAGE_LOCAL_SIGNING_SECRET", STORAGE_LOCAL_SIGNING_SECRET)
        .output()
        .expect("run generated app migrate");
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
        ("OAUTH_ENCRYPTION_KEY", OAUTH_ENCRYPTION_KEY.to_owned()),
        (
            "STORAGE_LOCAL_SIGNING_SECRET",
            STORAGE_LOCAL_SIGNING_SECRET.to_owned(),
        ),
        ("BROADCAST_CONNECTION", "reverb".to_owned()),
        ("REVERB_APP_ID", "phase4-sec".to_owned()),
        ("REVERB_APP_KEY", "phase4-sec-key".to_owned()),
        ("REVERB_APP_SECRET", "phase4-sec-secret".to_owned()),
    ]
}

fn as_env_refs<'a>(envs: &'a [(&'static str, String)]) -> Vec<(&'static str, &'a str)> {
    envs.iter().map(|(k, v)| (*k, v.as_str())).collect()
}

async fn boot_server(
    app: &Phase4SecApp,
    port: u16,
    envs: &[(&'static str, String)],
) -> (ServerGuard, HttpClient) {
    let refs = as_env_refs(envs);
    let server = ServerGuard::spawn(&app.binary, &app.app_dir, port, &refs).await;
    let client = HttpClient::new(server.base_url.clone());
    (server, client)
}

fn extract_sqlstate(err: &laravel::Error) -> Option<String> {
    if let Some(code) = err
        .downcast_ref::<db::DatabaseError>()
        .and_then(|e| e.as_server_error())
        .and_then(|s| s.code.clone())
    {
        return Some(code);
    }
    let raw = err.to_string();
    if raw.contains("42501") || raw.contains("permission denied") {
        return Some("42501".to_owned());
    }
    None
}

async fn sqlstate_of_statement(app: &Application, conn_name: &str, sql: &str) -> Option<String> {
    let conn_name = conn_name.to_owned();
    let sql = sql.to_owned();
    app.scope(async move || -> laravel::Result<Option<String>> {
        let conn = db::connection(&conn_name)?;
        let err = conn
            .query(AssertSqlSafe(sql))
            .statement()
            .await
            .expect_err("expected statement error");
        Ok(extract_sqlstate(&err))
    })
    .await
    .expect("sqlstate statement")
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
        Ok(extract_sqlstate(&err))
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

async fn exec_sql(app: &Application, conn: &str, sql: &str) {
    let conn = conn.to_owned();
    let sql = sql.to_owned();
    app.scope(async move || -> laravel::Result<()> {
        db::connection(&conn)?
            .query(AssertSqlSafe(sql))
            .statement()
            .await?;
        Ok(())
    })
    .await
    .expect("exec sql");
}

fn json_body(text: &str) -> Value {
    serde_json::from_str::<Value>(text).unwrap_or(Value::Null)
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
    json_body(&body)["userId"]
        .as_str()
        .expect("registered userId")
        .to_owned()
}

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

async fn inertia_page(client: &HttpClient, path: &str) -> (StatusCode, Value) {
    let resp = client
        .request(Method::GET, path, &[("x-inertia", "true")], None, false)
        .await;
    let status = resp.status();
    let text = resp.text().await.unwrap_or_default();
    (status, json_body(&text))
}

struct BootAttemptOutcome {
    exited: bool,
    status_code: Option<i32>,
    stderr: String,
    stdout: String,
}

/// Spawn the generated binary on `port` with explicit env overrides and wait up
/// to 10s for either a boot exit or a `GET /up` response. Always kills any
/// still-running process before returning.
async fn run_boot_check(
    app: &Phase4SecApp,
    port: u16,
    envs: &[(&str, &str)],
    remove_envs: &[&str],
) -> BootAttemptOutcome {
    let mut cmd = TokioCommand::new(&app.binary);
    cmd.arg("serve")
        .arg("--host")
        .arg("127.0.0.1")
        .arg("--port")
        .arg(port.to_string())
        .current_dir(&app.app_dir)
        .env("APP_BASE_PATH", &app.app_dir)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    for (key, value) in envs {
        cmd.env(key, value);
    }
    for key in remove_envs {
        cmd.env_remove(key);
    }

    let mut child = cmd.spawn().expect("spawn boot check");
    let stdout_pipe = child.stdout.take();
    let stderr_pipe = child.stderr.take();

    let stdout_task = tokio::spawn(async move {
        let mut buf = Vec::new();
        if let Some(mut s) = stdout_pipe {
            let _ = tokio::io::AsyncReadExt::read_to_end(&mut s, &mut buf).await;
        }
        String::from_utf8_lossy(&buf).into_owned()
    });
    let stderr_task = tokio::spawn(async move {
        let mut buf = Vec::new();
        if let Some(mut s) = stderr_pipe {
            let _ = tokio::io::AsyncReadExt::read_to_end(&mut s, &mut buf).await;
        }
        String::from_utf8_lossy(&buf).into_owned()
    });

    let deadline = Instant::now() + Duration::from_secs(10);
    let mut exited_status = None;
    loop {
        if let Some(status) = child.try_wait().expect("poll boot check child") {
            exited_status = Some(status);
            break;
        }
        if Instant::now() >= deadline {
            let _ = child.start_kill();
            let _ = child.wait().await;
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }

    let stdout = stdout_task.await.unwrap_or_default();
    let stderr = stderr_task.await.unwrap_or_default();
    BootAttemptOutcome {
        exited: exited_status.is_some(),
        status_code: exited_status.and_then(|s| s.code()),
        stderr,
        stdout,
    }
}

    // Verify the helper below uses SpawnedChild directly.

struct SpawnedChild {
    child: tokio::process::Child,
    base_url: String,
}

impl SpawnedChild {
    async fn stop(mut self) {
        let _ = self.child.start_kill();
        let _ = self.child.wait().await;
    }
}

impl Drop for SpawnedChild {
    fn drop(&mut self) {
        let _ = self.child.start_kill();
    }
}

enum ProbeResult {
    Exited { code: Option<i32>, stderr: String },
    Up(SpawnedChild),
}

async fn spawn_for_probe(
    app: &Phase4SecApp,
    port: u16,
    envs: &[(&str, &str)],
    remove_envs: &[&str],
) -> ProbeResult {
    let mut cmd = TokioCommand::new(&app.binary);
    cmd.arg("serve")
        .arg("--host")
        .arg("127.0.0.1")
        .arg("--port")
        .arg(port.to_string())
        .current_dir(&app.app_dir)
        .env("APP_BASE_PATH", &app.app_dir)
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    for (key, value) in envs {
        cmd.env(key, value);
    }
    for key in remove_envs {
        cmd.env_remove(key);
    }
    let mut child = cmd.spawn().expect("spawn_for_probe");
    let stderr_pipe = child.stderr.take();
    let client = Client::builder()
        .timeout(Duration::from_secs(2))
        .redirect(redirect::Policy::none())
        .build()
        .expect("probe client");
    let base_url = format!("http://127.0.0.1:{port}");
    let deadline = Instant::now() + Duration::from_secs(10);

    loop {
        if let Some(status) = child.try_wait().expect("poll spawn_for_probe") {
            let mut buf = Vec::new();
            if let Some(mut s) = stderr_pipe {
                let _ = tokio::io::AsyncReadExt::read_to_end(&mut s, &mut buf).await;
            }
            return ProbeResult::Exited {
                code: status.code(),
                stderr: String::from_utf8_lossy(&buf).into_owned(),
            };
        }
        if client.get(format!("{base_url}/up")).send().await.is_ok() {
            return ProbeResult::Up(SpawnedChild { child, base_url });
        }
        if Instant::now() >= deadline {
            let _ = child.start_kill();
            let _ = child.wait().await;
            panic!("timed out waiting for exit or /up on port {port}");
        }
        tokio::time::sleep(Duration::from_millis(80)).await;
    }
}

/// Seed >= 1 real row for `account_id` in every one of the 23 tenant-scoped RLS tables.
/// Returns `(role_id, project_id)` created for this tenant.
async fn seed_all_rls_tables(
    app: &Application,
    label: &str,
    account_id: &str,
    user_id: &str,
) -> (String, String) {
    let role_id = Uuid::now_v7().to_string();
    let inv_id = Uuid::now_v7().to_string();
    let perm_id = Uuid::now_v7().to_string();
    let cust_id = Uuid::now_v7().to_string();
    let sub_id = Uuid::now_v7().to_string();
    let pay_id = Uuid::now_v7().to_string();
    let ent_id = Uuid::now_v7().to_string();
    let storage_id = Uuid::now_v7().to_string();
    let consent_id = Uuid::now_v7().to_string();
    let export_id = Uuid::now_v7().to_string();
    let delete_id = Uuid::now_v7().to_string();
    let notif_id = Uuid::now_v7().to_string();
    let pref_id = Uuid::now_v7().to_string();
    let oauth_conn_id = Uuid::now_v7().to_string();
    let oauth_state_id = Uuid::now_v7().to_string();
    let api_key_id = Uuid::now_v7().to_string();
    let project_id = Uuid::now_v7().to_string();
    let conv_id = Uuid::now_v7().to_string();
    let msg_id = Uuid::now_v7().to_string();

    let token_hash = sha256_hex(format!("inv-{label}").as_bytes());
    let state_hash = sha256_hex(format!("oauth-state-{label}").as_bytes());
    let key_hash = sha256_hex(format!("api-key-{label}").as_bytes());
    let prefix_hex = &sha256_hex(format!("prefix-{label}").as_bytes())[..12];
    let key_prefix = format!("krk_test_{prefix_hex}");
    let role_name = format!("p4_{label}");
    let perm_name = format!("p4.perm.{label}");

    let sqls = [
        // Ensure membership exists (create_tenant already creates owner membership).
        format!(
            "INSERT INTO account_memberships (id, account_id, user_id, role) \
             VALUES ('{}', '{account_id}', '{user_id}', 'owner') \
             ON CONFLICT (account_id, user_id) DO NOTHING",
            Uuid::now_v7()
        ),
        format!(
            "INSERT INTO account_invitations (id, account_id, email, role, invited_by_user_id, token_hash, expires_at) \
             VALUES ('{inv_id}', '{account_id}', 'invite.{label}@example.test', 'member', '{user_id}', '{token_hash}', now() + interval '7 days')"
        ),
        format!(
            "INSERT INTO permissions (id, name, guard_name) \
             VALUES ('{perm_id}', '{perm_name}', 'web') \
             ON CONFLICT (name, guard_name) DO NOTHING"
        ),
        format!(
            "INSERT INTO roles (id, account_id, name, guard_name) \
             VALUES ('{role_id}', '{account_id}', '{role_name}', 'web')"
        ),
        format!(
            "INSERT INTO model_has_roles (role_id, model_type, model_id, account_id) \
             VALUES ('{role_id}', 'user', '{user_id}', '{account_id}') \
             ON CONFLICT DO NOTHING"
        ),
        format!(
            "INSERT INTO model_has_permissions (permission_id, model_type, model_id, account_id) \
             SELECT p.id, 'user', '{user_id}'::uuid, '{account_id}'::uuid \
             FROM permissions p WHERE p.name = '{perm_name}' AND p.guard_name = 'web' \
             ON CONFLICT DO NOTHING"
        ),
        format!(
            "INSERT INTO role_has_permissions (permission_id, role_id) \
             SELECT p.id, '{role_id}'::uuid \
             FROM permissions p WHERE p.name = '{perm_name}' AND p.guard_name = 'web' \
             ON CONFLICT DO NOTHING"
        ),
        format!(
            "INSERT INTO billing_customers (id, account_id, provider, environment, provider_customer_id, billing_email) \
             VALUES ('{cust_id}', '{account_id}', 'stripe', 'sandbox', 'cus_p4_{label}', 'bill.{label}@example.test')"
        ),
        format!(
            "INSERT INTO billing_subscriptions (id, account_id, billing_customer_id, provider, environment, provider_subscription_id, status, payment_method_kind, interval, amount_minor, currency) \
             VALUES ('{sub_id}', '{account_id}', '{cust_id}', 'stripe', 'sandbox', 'sub_p4_{label}', 'active', 'card', 'monthly', 1900, 'USD')"
        ),
        format!(
            "INSERT INTO billing_payments (id, account_id, billing_customer_id, billing_subscription_id, provider, environment, provider_payment_id, kind, status, amount_minor, currency) \
             VALUES ('{pay_id}', '{account_id}', '{cust_id}', '{sub_id}', 'stripe', 'sandbox', 'pay_p4_{label}', 'subscription_cycle', 'succeeded', 1900, 'USD')"
        ),
        format!(
            "INSERT INTO account_entitlements (id, account_id, feature_key, source_type, source_id) \
             VALUES ('{ent_id}', '{account_id}', 'p4.feature', 'manual_grant', '{sub_id}')"
        ),
        format!(
            "INSERT INTO storage_objects (id, account_id, uploaded_by_user_id, disk, object_key, size_bytes) \
             VALUES ('{storage_id}', '{account_id}', '{user_id}', 'local', 'p4/{label}/file.txt', 42)"
        ),
        format!(
            "INSERT INTO privacy_consents (id, account_id, user_id, purpose, policy_version, status) \
             VALUES ('{consent_id}', '{account_id}', '{user_id}', 'terms', '2026-01', 'granted')"
        ),
        format!(
            "INSERT INTO privacy_export_requests (id, account_id, user_id, scope, status) \
             VALUES ('{export_id}', '{account_id}', '{user_id}', 'account', 'pending')"
        ),
        format!(
            "INSERT INTO privacy_deletion_requests (id, account_id, user_id, mode, scope, status) \
             VALUES ('{delete_id}', '{account_id}', '{user_id}', 'anonymize', 'account', 'pending')"
        ),
        format!(
            "INSERT INTO notifications (id, account_id, user_id, category, kind, title, body) \
             VALUES ('{notif_id}', '{account_id}', '{user_id}', 'system', 'p4.alert', 'P4 {label}', 'seed body')"
        ),
        format!(
            "INSERT INTO notification_preferences (id, account_id, user_id, category, channel, enabled) \
             VALUES ('{pref_id}', '{account_id}', '{user_id}', 'system', 'email', true)"
        ),
        format!(
            "INSERT INTO oauth_connections (id, account_id, connected_by_user_id, provider, provider_account_id, status, key_id, access_token_encrypted) \
             VALUES ('{oauth_conn_id}', '{account_id}', '{user_id}', 'github', 'gh_{label}', 'active', 'k1', E'\\\\x01020304')"
        ),
        format!(
            "INSERT INTO oauth_states (id, account_id, user_id, provider, state_hash, pkce_verifier_encrypted, pkce_key_id, redirect_uri, expires_at) \
             VALUES ('{oauth_state_id}', '{account_id}', '{user_id}', 'github', '{state_hash}', E'\\\\x05060708', 'k1', 'https://app.example.test/oauth/callback', now() + interval '10 minutes')"
        ),
        format!(
            "INSERT INTO api_keys (id, account_id, created_by_user_id, name, environment, key_prefix, key_hash, scopes) \
             VALUES ('{api_key_id}', '{account_id}', '{user_id}', 'P4 key {label}', 'test', '{key_prefix}', '{key_hash}', '[\"read\"]'::jsonb)"
        ),
        format!(
            "INSERT INTO api_key_rate_limits (bucket_key, account_id, window_start_epoch, window_secs, request_count) \
             VALUES ('p4:{label}:{api_key_id}', '{account_id}', 1700000000, 60, 1)"
        ),
        format!(
            "INSERT INTO projects (id, account_id, created_by_user_id, name, description) \
             VALUES ('{project_id}', '{account_id}', '{user_id}', 'P4 Project {label}', 'RLS isolation seed')"
        ),
        format!(
            "INSERT INTO chat_conversations (id, account_id, user_id, title) \
             VALUES ('{conv_id}', '{account_id}', '{user_id}', 'P4 chat {label}')"
        ),
        format!(
            "INSERT INTO chat_messages (id, account_id, conversation_id, role, content) \
             VALUES ('{msg_id}', '{account_id}', '{conv_id}', 'user', 'RLS isolation seed')"
        ),
    ];

    for sql in sqls {
        exec_sql(app, "admin", &sql).await;
    }

    (role_id, project_id)
}

async fn assert_tenant_isolation(
    app_user: &Application,
    tenant_id: AccountId,
    other_tenant_uuid: &str,
    other_role_ids_sql: &str,
    label: &str,
) {
    let other_tenant_uuid = other_tenant_uuid.to_owned();
    let other_role_ids_sql = other_role_ids_sql.to_owned();
    let label = label.to_owned();
    app_user
        .scope(async move || -> laravel::Result<()> {
            with_tenant_tx(tenant_id, async move |tx| {
                for table in ALL_RLS_TABLES {
                    let total = tx
                        .query(AssertSqlSafe(format!("SELECT count(*) FROM \"{table}\"")))
                        .scalar::<i64>()
                        .await?
                        .unwrap_or(0);
                    assert!(
                        total >= 1,
                        "{label}: expected >= 1 row in {table} under RLS, got {total}"
                    );

                    let leaked = if table == "role_has_permissions" {
                        tx.query(AssertSqlSafe(format!(
                            "SELECT count(*) FROM role_has_permissions \
                             WHERE role_id IN ({other_role_ids_sql})"
                        )))
                        .scalar::<i64>()
                        .await?
                        .unwrap_or(-1)
                    } else {
                        tx.query(AssertSqlSafe(format!(
                            "SELECT count(*) FROM \"{table}\" \
                             WHERE account_id = '{other_tenant_uuid}'::uuid"
                        )))
                        .scalar::<i64>()
                        .await?
                        .unwrap_or(-1)
                    };
                    assert_eq!(
                        leaked, 0,
                        "{label}: cross-tenant leak detected in {table}: {leaked} rows"
                    );
                }
                Ok(())
            })
            .await
        })
        .await
        .expect("tenant isolation across all RLS tables");
}

// ---------------------------------------------------------------------------
// Test 1: RLS (all 26 tables), pool stress, privileges, CSRF, MCP, APP_URL
// (the function name keeps its original `all_21` wording because Phase 4 docs
// reference it; the schema has 26 `ENABLE + FORCE` RLS tables since v1.3:
// 23 tenant-scoped + 3 platform/public.)
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_p4_sec_01_rls_all_21_tables_pool_interleaving_privileges_csrf_mcp_app_url() {
    let _guard = E2E_LOCK.lock().await;
    let app_handle = phase4_sec_app().await;
    let db_name = "kit_p4_sec_01";
    prepare_database(db_name).await;
    run_app_migrate(&app_handle.binary, &app_handle.app_dir, db_name);

    let allowed_origin = format!("http://127.0.0.1:{MAIN_APP_PORT}");
    let mut envs = base_envs(db_name);
    envs.push(("MCP_ALLOWED_ORIGINS", allowed_origin.clone()));
    let (server, alice) = boot_server(app_handle, MAIN_APP_PORT, &envs).await;
    let app = db_app(db_name);

    // 1. app_user least-privilege audit.
    let role_flags_ok = app
        .scope(async || -> laravel::Result<bool> {
            Ok(db::connection("admin")?
                .query(
                    "SELECT (NOT rolsuper AND NOT rolbypassrls AND NOT rolinherit) \
                     FROM pg_roles WHERE rolname = 'app_user'",
                )
                .scalar::<bool>()
                .await?
                .unwrap_or(false))
        })
        .await
        .expect("app_user flags");
    assert!(role_flags_ok, "app_user must have rolsuper=f, rolbypassrls=f, rolinherit=f");

    let owned_tables = scalar_i64(
        &app,
        "admin",
        "SELECT count(*) FROM pg_class c \
         JOIN pg_namespace n ON n.oid = c.relnamespace \
         WHERE n.nspname = 'public' AND c.relkind IN ('r', 'p') \
           AND pg_get_userbyid(c.relowner) = 'app_user'",
    )
    .await;
    assert_eq!(owned_tables, 0, "app_user must own 0 tables in public");

    let non_dml_grants = scalar_i64(
        &app,
        "admin",
        "SELECT count(*) FROM information_schema.role_table_grants \
         WHERE grantee = 'app_user' AND table_schema = 'public' \
           AND privilege_type NOT IN ('SELECT', 'INSERT', 'UPDATE', 'DELETE')",
    )
    .await;
    assert_eq!(non_dml_grants, 0, "app_user must have 0 non-DML grants in public");

    assert_eq!(
        sqlstate_of_query(&app, "app", "SELECT count(*) FROM public.migrations").await.as_deref(),
        Some("42501"),
        "app_user SELECT on public.migrations must fail with 42501"
    );
    assert_eq!(
        sqlstate_of_statement(
            &app,
            "app",
            "INSERT INTO public.migrations (migration, batch) VALUES ('evil', 999)",
        )
        .await
        .as_deref(),
        Some("42501"),
        "app_user INSERT on public.migrations must fail with 42501"
    );
    assert_eq!(
        sqlstate_of_statement(
            &app,
            "app",
            "UPDATE public.migrations SET batch = 999 WHERE true",
        )
        .await
        .as_deref(),
        Some("42501"),
        "app_user UPDATE on public.migrations must fail with 42501"
    );
    assert_eq!(
        sqlstate_of_statement(&app, "app", "DELETE FROM public.migrations WHERE true")
            .await
            .as_deref(),
        Some("42501"),
        "app_user DELETE on public.migrations must fail with 42501"
    );

    // 2. Verify ENABLE + FORCE RLS on all 26 tables (23 tenant-scoped + 3 platform/public)
    //    and seed Tenant A + Tenant B.
    let rls_table_count = scalar_i64(
        &app,
        "admin",
        "SELECT count(*) FROM pg_class c \
         JOIN pg_namespace n ON n.oid = c.relnamespace \
         WHERE n.nspname = 'public' AND c.relkind = 'r' \
           AND c.relrowsecurity AND c.relforcerowsecurity",
    )
    .await;
    let expected_rls_tables = (ALL_RLS_TABLES.len() + PLATFORM_PUBLIC_RLS_TABLES.len()) as i64;
    assert_eq!(
        rls_table_count, expected_rls_tables,
        "expected {expected_rls_tables} ENABLE+FORCE RLS tables"
    );

    let password = "Password123!";
    let alice_user_id = register_user(&alice, "Alice Sec", "alice.sec@example.test", password).await;
    let tenant_a_str = create_tenant(&alice, "Tenant A Sec").await;
    let bob = HttpClient::new(server.base_url.clone());
    let bob_user_id = register_user(&bob, "Bob Sec", "bob.sec@example.test", password).await;
    let tenant_b_str = create_tenant(&bob, "Tenant B Sec").await;

    let tenant_a: AccountId = tenant_a_str.parse().expect("tenant_a AccountId");
    let tenant_b: AccountId = tenant_b_str.parse().expect("tenant_b AccountId");

    let (_role_a, _project_a) = seed_all_rls_tables(&app, "a", &tenant_a_str, &alice_user_id).await;
    let (_role_b, project_b) = seed_all_rls_tables(&app, "b", &tenant_b_str, &bob_user_id).await;

    let fetch_role_ids_sql = |acct: &str| {
        let acct_owned = acct.to_owned();
        let acct_msg = acct.to_owned();
        let app_clone = &app;
        async move {
            let ids: Vec<String> = app_clone
                .scope(async move || -> laravel::Result<Vec<String>> {
                    let rows = db::connection("admin")?
                        .query(AssertSqlSafe(format!(
                            "SELECT id::text FROM roles WHERE account_id = '{acct_owned}'::uuid"
                        )))
                        .select()
                        .await?;
                    Ok(rows
                        .into_iter()
                        .map(|r| r.try_get::<String>(0).expect("role id text"))
                        .collect())
                })
                .await
                .expect("fetch role ids");
            assert!(!ids.is_empty(), "expected role ids for {acct_msg}");
            ids.into_iter()
                .map(|id| format!("'{id}'::uuid"))
                .collect::<Vec<_>>()
                .join(", ")
        }
    };
    let tenant_a_role_ids_sql = fetch_role_ids_sql(&tenant_a_str).await;
    let tenant_b_role_ids_sql = fetch_role_ids_sql(&tenant_b_str).await;

    // 2a. Unscoped app_user reads 0 rows from all 23 tables.
    let app_user = db_app_as_app_user(db_name, 4);
    for table in ALL_RLS_TABLES {
        let count = scalar_i64(
            &app_user,
            "app",
            &format!("SELECT count(*) FROM \"{table}\""),
        )
        .await;
        assert_eq!(count, 0, "unscoped app_user must read 0 rows from {table}");
    }

    // 2b. Scoped Tenant A & Tenant B isolation on all 23 tables.
    assert_tenant_isolation(
        &app_user,
        tenant_a,
        &tenant_b_str,
        &tenant_b_role_ids_sql,
        "tenant_a",
    )
    .await;
    assert_tenant_isolation(
        &app_user,
        tenant_b,
        &tenant_a_str,
        &tenant_a_role_ids_sql,
        "tenant_b",
    )
    .await;

    // 2b-ii. Platform/public RLS isolation on all 3 tables in PLATFORM_PUBLIC_RLS_TABLES.
    let lead_1_id = Uuid::now_v7();
    let lead_2_id = Uuid::now_v7();
    let lead_1_hash = sha256_hex(format!("p4-lead-1-{lead_1_id}").as_bytes());
    let lead_2_hash = sha256_hex(format!("p4-lead-2-{lead_2_id}").as_bytes());
    exec_sql(
        &app,
        "admin",
        &format!(
            "INSERT INTO billing_public_leads (
                id, email, name, plan_code, currency, amount_minor,
                pricing_mode, status, download_token_hash
            ) VALUES
            ('{lead_1_id}'::uuid, 'lead1@example.test', 'Lead One', 'ebook', 'USD', 0, 'pay_what_you_want', 'granted', '{lead_1_hash}'),
            ('{lead_2_id}'::uuid, 'lead2@example.test', 'Lead Two', 'ebook', 'USD', 1500, 'pay_what_you_want', 'pending', '{lead_2_hash}')"
        ),
    )
    .await;

    let tpl_enabled_id = Uuid::now_v7();
    let tpl_disabled_id = Uuid::now_v7();
    exec_sql(
        &app,
        "admin",
        &format!(
            "INSERT INTO kit_email_templates (
                id, template_key, locale, subject, body_markdown, enabled
            ) VALUES
            ('{tpl_enabled_id}'::uuid, 'rls_enabled', 'en', 'Enabled Subject', 'Enabled body', TRUE),
            ('{tpl_disabled_id}'::uuid, 'rls_disabled', 'en', 'Disabled Subject', 'Disabled body', FALSE)"
        ),
    )
    .await;

    let contact_ok_id = Uuid::now_v7();
    let contact_bad_id = Uuid::now_v7();
    let contact_ip_hash = sha256_hex(b"p4-sec-contact-ip");
    // contact_submissions: app_user INSERT with status = 'new' (NO RETURNING) succeeds.
    exec_sql(
        &app_user,
        "app",
        &format!(
            "INSERT INTO contact_submissions (
                id, name, email, subject, message, ip_hash, status
            ) VALUES (
                '{contact_ok_id}'::uuid, 'Contact Ok', 'contact-ok@example.test',
                'Allowed Status', 'Valid contact submission inserted by app_user.',
                '{contact_ip_hash}', 'new'
            )"
        ),
    )
    .await;
    // contact_submissions: app_user INSERT with status = 'reviewed' fails with 42501.
    assert_eq!(
        sqlstate_of_statement(
            &app_user,
            "app",
            &format!(
                "INSERT INTO contact_submissions (
                    id, name, email, subject, message, ip_hash, status
                ) VALUES (
                    '{contact_bad_id}'::uuid, 'Contact Bad', 'contact-bad@example.test',
                    'Denied Status', 'Disallowed status must fail RLS WITH CHECK.',
                    '{contact_ip_hash}', 'reviewed'
                )"
            ),
        )
        .await
        .as_deref(),
        Some("42501"),
        "app_user INSERT into contact_submissions with status='reviewed' must fail with 42501"
    );

    // kit_email_templates: unscoped app_user INSERT fails with 42501.
    let tpl_denied_id = Uuid::now_v7();
    assert_eq!(
        sqlstate_of_statement(
            &app_user,
            "app",
            &format!(
                "INSERT INTO kit_email_templates (
                    id, template_key, locale, subject, body_markdown, enabled
                ) VALUES (
                    '{tpl_denied_id}'::uuid, 'rls_denied', 'en', 'Denied', 'Body', TRUE
                )"
            ),
        )
        .await
        .as_deref(),
        Some("42501"),
        "unscoped app_user INSERT into kit_email_templates must fail with 42501"
    );

    // Unscoped SELECT/UPDATE/DELETE checks & scoped SET LOCAL checks across all 3 tables.
    let lead_1_hash_check = lead_1_hash.clone();
    app_user
        .scope(async move || -> laravel::Result<()> {
            // billing_public_leads
            assert_eq!(
                db::query!("SELECT count(*) FROM billing_public_leads")
                    .scalar::<i64>()
                    .await?
                    .unwrap_or(-1),
                0,
                "unscoped app_user SELECT on billing_public_leads must return 0"
            );
            db::transaction(async move |tx| {
                tx.query(AssertSqlSafe(format!(
                    "SET LOCAL app.public_lead_token_hash = '{lead_1_hash_check}'"
                )))
                .statement()
                .await?;
                let visible_total = tx
                    .query("SELECT count(*) FROM billing_public_leads")
                    .scalar::<i64>()
                    .await?
                    .unwrap_or(-1);
                let visible_lead_1 = tx
                    .query(AssertSqlSafe(format!(
                        "SELECT count(*) FROM billing_public_leads WHERE id = '{lead_1_id}'::uuid"
                    )))
                    .scalar::<i64>()
                    .await?
                    .unwrap_or(-1);
                let visible_lead_2 = tx
                    .query(AssertSqlSafe(format!(
                        "SELECT count(*) FROM billing_public_leads WHERE id = '{lead_2_id}'::uuid"
                    )))
                    .scalar::<i64>()
                    .await?
                    .unwrap_or(-1);
                assert_eq!(visible_total, 1, "token-scoped app_user must see exactly 1 lead");
                assert_eq!(visible_lead_1, 1, "token-scoped app_user must see lead 1");
                assert_eq!(visible_lead_2, 0, "token-scoped app_user must see 0 rows for lead 2");
                Ok(())
            })
            .await?;

            // Unscoped UPDATE and DELETE on billing_public_leads affect 0 rows.
            let upd = db::query!(
                "UPDATE billing_public_leads SET status = 'failed'"
            )
            .statement()
            .await?;
            assert_eq!(
                upd.rows_affected(),
                0,
                "unscoped app_user UPDATE on billing_public_leads must affect 0 rows"
            );
            let del = db::query!("DELETE FROM billing_public_leads")
                .statement()
                .await?;
            assert_eq!(
                del.rows_affected(),
                0,
                "unscoped app_user DELETE on billing_public_leads must affect 0 rows"
            );

            // contact_submissions: unscoped SELECT = 0, UPDATE/DELETE = 0 rows affected.
            assert_eq!(
                db::query!("SELECT count(*) FROM contact_submissions")
                    .scalar::<i64>()
                    .await?
                    .unwrap_or(-1),
                0,
                "unscoped app_user SELECT on contact_submissions must return 0"
            );
            let c_upd = db::query!("UPDATE contact_submissions SET status = 'spam'")
                .statement()
                .await?;
            assert_eq!(
                c_upd.rows_affected(),
                0,
                "unscoped app_user UPDATE on contact_submissions must affect 0 rows"
            );
            let c_del = db::query!("DELETE FROM contact_submissions")
                .statement()
                .await?;
            assert_eq!(
                c_del.rows_affected(),
                0,
                "unscoped app_user DELETE on contact_submissions must affect 0 rows"
            );

            // kit_email_templates: unscoped SELECT sees ONLY enabled = TRUE rows; UPDATE/DELETE = 0.
            let tpl_enabled_seen = db::query!(
                "SELECT count(*) FROM kit_email_templates WHERE enabled = TRUE AND id = {tpl_enabled_id}"
            )
            .scalar::<i64>()
            .await?
            .unwrap_or(-1);
            let tpl_disabled_seen = db::query!(
                "SELECT count(*) FROM kit_email_templates WHERE enabled = FALSE"
            )
            .scalar::<i64>()
            .await?
            .unwrap_or(-1);
            assert_eq!(
                tpl_enabled_seen, 1,
                "unscoped app_user SELECT on kit_email_templates must return enabled row"
            );
            assert_eq!(
                tpl_disabled_seen, 0,
                "unscoped app_user SELECT on kit_email_templates must return 0 disabled rows"
            );
            let t_upd = db::query!("UPDATE kit_email_templates SET subject = 'Tampered'")
                .statement()
                .await?;
            assert_eq!(
                t_upd.rows_affected(),
                0,
                "unscoped app_user UPDATE on kit_email_templates must affect 0 rows"
            );
            let t_del = db::query!("DELETE FROM kit_email_templates")
                .statement()
                .await?;
            assert_eq!(
                t_del.rows_affected(),
                0,
                "unscoped app_user DELETE on kit_email_templates must affect 0 rows"
            );

            // platform_admin = 'true' reads all seeded rows across all 3 tables.
            db::transaction(async move |tx| {
                tx.query("SET LOCAL app.platform_admin = 'true'")
                    .statement()
                    .await?;
                let leads_admin = tx
                    .query("SELECT count(*) FROM billing_public_leads")
                    .scalar::<i64>()
                    .await?
                    .unwrap_or(-1);
                let contacts_admin = tx
                    .query("SELECT count(*) FROM contact_submissions")
                    .scalar::<i64>()
                    .await?
                    .unwrap_or(-1);
                let templates_admin = tx
                    .query(AssertSqlSafe(format!(
                        "SELECT count(*) FROM kit_email_templates \
                         WHERE id IN ('{tpl_enabled_id}'::uuid, '{tpl_disabled_id}'::uuid)"
                    )))
                    .scalar::<i64>()
                    .await?
                    .unwrap_or(-1);
                assert!(
                    leads_admin >= 2,
                    "platform_admin must see >= 2 billing_public_leads rows, got {leads_admin}"
                );
                assert!(
                    contacts_admin >= 1,
                    "platform_admin must see >= 1 contact_submissions rows, got {contacts_admin}"
                );
                assert_eq!(
                    templates_admin, 2,
                    "platform_admin must see both enabled and disabled kit_email_templates rows, got {templates_admin}"
                );
                Ok(())
            })
            .await?;

            Ok(())
        })
        .await
        .expect("platform/public RLS isolation checks");

    // 2c. Cross-tenant write denial & nested tx guard inside with_tenant_tx(tenant_a).
    let tenant_b_clone = tenant_b_str.clone();
    let project_b_clone = project_b.clone();
    let tenant_a_clone = tenant_a_str.clone();
    app_user
        .scope(async move || -> laravel::Result<()> {
            let _ = with_tenant_tx(tenant_a, async move |tx| {
                let bad_id = Uuid::now_v7();
                let insert_err = tx
                    .query(AssertSqlSafe(format!(
                        "INSERT INTO projects (id, account_id, name) \
                         VALUES ('{bad_id}', '{tenant_b_clone}', 'Injected B Project')"
                    )))
                    .statement()
                    .await
                    .expect_err("cross-tenant INSERT must fail RLS WITH CHECK");
                assert_eq!(
                    extract_sqlstate(&insert_err).as_deref(),
                    Some("42501"),
                    "cross-tenant INSERT must return 42501, got {insert_err}"
                );
                Ok(())
            })
            .await
            .expect_err("failed SQL inside tx aborts outer tx");

            with_tenant_tx(tenant_a, async move |tx| {
                let updated = tx
                    .query(AssertSqlSafe(format!(
                        "UPDATE projects SET name = 'Tampered' WHERE id = '{project_b_clone}'::uuid"
                    )))
                    .statement()
                    .await?;
                assert_eq!(updated.rows_affected(), 0, "cross-tenant UPDATE must affect 0 rows");

                let deleted = tx
                    .query(AssertSqlSafe(format!(
                        "DELETE FROM projects WHERE id = '{project_b_clone}'::uuid"
                    )))
                    .statement()
                    .await?;
                assert_eq!(deleted.rows_affected(), 0, "cross-tenant DELETE must affect 0 rows");

                let nested_err = with_tenant_tx(tenant_b, async move |_inner_tx| Ok(()))
                    .await
                    .expect_err("cross-tenant nested tx must fail");
                assert!(
                    nested_err
                        .to_string()
                        .contains("cross-tenant nested transaction is forbidden"),
                    "unexpected nested tx error: {nested_err}"
                );

                let outer_guc = tx
                    .query("SELECT COALESCE(current_setting('app.current_account_id', true), '')")
                    .scalar::<String>()
                    .await?
                    .unwrap_or_default();
                assert_eq!(
                    outer_guc, tenant_a_clone,
                    "outer tenant_a GUC must stay intact after nested tx rejection"
                );
                Ok(())
            })
            .await
        })
        .await
        .expect("cross-tenant write denial checks");

    let tenant_b_project_intact = scalar_i64(
        &app,
        "admin",
        &format!(
            "SELECT count(*) FROM projects \
             WHERE id = '{project_b}'::uuid AND name = 'P4 Project b'"
        ),
    )
    .await;
    assert_eq!(tenant_b_project_intact, 1, "Tenant B project must remain intact");

    // 3. Concurrent pool interleaving stress: 32 tasks (16 A, 16 B) x 20 txs = 640 txs on max_connections=4.
    let stress_app = Arc::new(db_app_as_app_user(db_name, 4));
    let mut handles = Vec::with_capacity(32);
    for task_idx in 0..32_usize {
        let is_a = task_idx < 16;
        let expected_account = if is_a { tenant_a } else { tenant_b };
        let expected_str = if is_a {
            tenant_a_str.clone()
        } else {
            tenant_b_str.clone()
        };
        let stress_app = Arc::clone(&stress_app);
        handles.push(tokio::spawn(async move {
            stress_app
                .scope(async move || -> laravel::Result<()> {
                    for _ in 0..20_usize {
                        let expected_str_inner = expected_str.clone();
                        with_tenant_tx(expected_account, async move |tx| {
                            let guc_before = tx
                                .query(
                                    "SELECT COALESCE(current_setting('app.current_account_id', true), '')",
                                )
                                .scalar::<String>()
                                .await?
                                .unwrap_or_default();
                            assert_eq!(guc_before, expected_str_inner, "GUC mismatch before yield");

                            tokio::task::yield_now().await;

                            let guc_after = tx
                                .query(
                                    "SELECT COALESCE(current_setting('app.current_account_id', true), '')",
                                )
                                .scalar::<String>()
                                .await?
                                .unwrap_or_default();
                            assert_eq!(guc_after, expected_str_inner, "GUC mismatch after yield");

                            for table in ["projects", "storage_objects", "billing_customers"] {
                                let count = tx
                                    .query(AssertSqlSafe(format!("SELECT count(*) FROM \"{table}\"")))
                                    .scalar::<i64>()
                                    .await?
                                    .unwrap_or(0);
                                let wrong = tx
                                    .query(AssertSqlSafe(format!(
                                        "SELECT count(*) FROM \"{table}\" \
                                         WHERE account_id <> '{expected_str_inner}'::uuid"
                                    )))
                                    .scalar::<i64>()
                                    .await?
                                    .unwrap_or(-1);
                                assert!(count >= 1, "stress {table} expected >= 1 row, got {count}");
                                assert_eq!(wrong, 0, "stress {table} leaked {wrong} cross-tenant rows");
                            }
                            Ok(())
                        })
                        .await?;
                    }
                    Ok(())
                })
                .await
                .expect("stress task ok");
        }));
    }
    for handle in handles {
        handle.await.expect("join stress task");
    }

    // After join: unscoped pool query returns 0 rows and "" GUC.
    let guc_post_stress = stress_app
        .scope(async || -> laravel::Result<String> {
            let conn = db::connection("app")?;
            for table in ["projects", "storage_objects", "billing_customers"] {
                let c = conn
                    .query(AssertSqlSafe(format!("SELECT count(*) FROM \"{table}\"")))
                    .scalar::<i64>()
                    .await?
                    .unwrap_or(-1);
                assert_eq!(c, 0, "post-stress unscoped {table} must return 0 rows, got {c}");
            }
            Ok(conn
                .query("SELECT COALESCE(current_setting('app.current_account_id', true), '')")
                .scalar::<String>()
                .await?
                .unwrap_or_default())
        })
        .await
        .expect("post-stress unscoped check");
    assert_eq!(guc_post_stress, "", "post-stress GUC must be empty");

    // 4. Auth session, CSRF enforcement, and baseline security headers.
    let anon = HttpClient::new(server.base_url.clone());
    assert_eq!(
        alice
            .request(
                Method::POST,
                "/projects",
                &[],
                Some(json!({ "name": "No CSRF" })),
                false,
            )
            .await
            .status(),
        StatusCode::FORBIDDEN,
        "POST /projects without X-XSRF-TOKEN must be 403"
    );
    assert_eq!(
        alice
            .request(
                Method::POST,
                "/projects",
                &[("x-xsrf-token", "invalid-csrf-token")],
                Some(json!({ "name": "Bad CSRF" })),
                false,
            )
            .await
            .status(),
        StatusCode::FORBIDDEN,
        "POST /projects with invalid X-XSRF-TOKEN must be 403"
    );
    assert_eq!(
        anon.request(
            Method::POST,
            "/login",
            &[],
            Some(json!({ "email": "alice.sec@example.test", "password": password })),
            false,
        )
        .await
        .status(),
        StatusCode::FORBIDDEN,
        "POST /login without X-XSRF-TOKEN must be 403"
    );
    anon.ensure_csrf().await;
    assert_eq!(
        anon.request(
            Method::POST,
            "/login",
            &[("x-xsrf-token", "invalid-csrf-token")],
            Some(json!({ "email": "alice.sec@example.test", "password": password })),
            false,
        )
        .await
        .status(),
        StatusCode::FORBIDDEN,
        "POST /login with invalid X-XSRF-TOKEN must be 403"
    );

    let login_resp = anon.get_html("/login").await;
    assert_eq!(login_resp.status(), StatusCode::OK, "GET /login must return 200");
    let headers = login_resp.headers();
    let has_nosniff = headers.get("x-content-type-options").is_some();
    let has_frame_or_csp =
        headers.get("x-frame-options").is_some() || headers.get("content-security-policy").is_some();
    assert!(
        has_nosniff,
        "GET /login must include x-content-type-options header"
    );
    assert!(
        has_frame_or_csp,
        "GET /login must include x-frame-options or content-security-policy header"
    );

    // 5. MCP outside CSRF + McpOriginMiddleware before rate limiting.
    // First clear the seeded rate-limit rows from step 2 so count == 0 is exact.
    exec_sql(&app, "admin", "DELETE FROM api_key_rate_limits").await;

    let ping_body = |id: u64| {
        serde_json::to_vec(&json!({ "jsonrpc": "2.0", "id": id, "method": "ping" }))
            .expect("ping body")
    };
    let no_bearer = alice.post_raw("/mcp", &[], ping_body(1)).await;
    assert_eq!(no_bearer.status(), StatusCode::UNAUTHORIZED, "/mcp missing bearer");

    let key_resp = alice
        .post_json(
            "/settings/api-keys",
            json!({
                "name": "P4 MCP limited",
                "environment": "test",
                "scopes": [kit_api::PERMISSION_READ],
                "rateLimitPerMinute": 2
            }),
        )
        .await;
    let key_status = key_resp.status();
    let key_body = key_resp.text().await.unwrap_or_default();
    assert_eq!(key_status, StatusCode::CREATED, "create API key: {key_body}");
    let bearer = json_body(&key_body)["plaintextKey"]
        .as_str()
        .expect("plaintextKey")
        .to_owned();
    let auth_header = format!("Bearer {bearer}");

    for req_id in 10..15_u64 {
        let resp = alice
            .post_raw(
                "/mcp",
                &[
                    ("authorization", &auth_header),
                    ("origin", "https://evil.example"),
                ],
                ping_body(req_id),
            )
            .await;
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        assert_eq!(status, StatusCode::FORBIDDEN, "evil origin req {req_id}: {body}");
        assert_eq!(
            json_body(&body)["error"]["code"],
            json!(-32003),
            "evil origin must return JSON-RPC -32003: {body}"
        );
    }

    let rate_limit_rows = scalar_i64(&app, "admin", "SELECT count(*) FROM api_key_rate_limits").await;
    assert_eq!(
        rate_limit_rows, 0,
        "disallowed origins must not consume api_key_rate_limits"
    );

    for req_id in [20_u64, 21] {
        let resp = alice
            .post_raw(
                "/mcp",
                &[("authorization", &auth_header), ("origin", &allowed_origin)],
                ping_body(req_id),
            )
            .await;
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        assert_eq!(status, StatusCode::OK, "allowed origin req {req_id}: {body}");
    }
    let throttled = alice
        .post_raw(
            "/mcp",
            &[("authorization", &auth_header), ("origin", &allowed_origin)],
            ping_body(22),
        )
        .await;
    assert_eq!(
        throttled.status(),
        StatusCode::TOO_MANY_REQUESTS,
        "3rd allowed MCP call must return 429"
    );

    server.stop().await;

    // 6. Production APP_URL loopback rejection (10s timeout per case).
    for bad_url in [
        "http://localhost",
        "https://localhost",
        "http://127.0.0.1",
        "http://[::1]",
    ] {
        let outcome = run_boot_check(
            app_handle,
            BOOT_FAIL_PORT,
            &[
                ("APP_ENV", "production"),
                ("APP_KEY", TEST_APP_KEY),
                ("APP_URL", bad_url),
                ("DB_CONNECTION", "pgsql"),
                ("DATABASE_URL", &app_db_url(db_name)),
                ("OAUTH_ENCRYPTION_KEY", OAUTH_ENCRYPTION_KEY),
                ("BILLING_PII_KEY", BILLING_PII_KEY),
                ("BILLING_PII_HASH_KEY", BILLING_PII_HASH_KEY),
                ("STORAGE_LOCAL_SIGNING_SECRET", STORAGE_LOCAL_SIGNING_SECRET),
                ("MAIL_MAILER", "log"),
            ],
            &[],
        )
        .await;
        assert!(
            outcome.exited && outcome.status_code != Some(0),
            "APP_ENV=production APP_URL={bad_url} must exit non-zero, got exited={} code={:?} stderr={} stdout={}",
            outcome.exited,
            outcome.status_code,
            outcome.stderr,
            outcome.stdout
        );
        let combined = format!("{}{}", outcome.stderr, outcome.stdout);
        assert!(
            combined.contains("non-localhost URL"),
            "APP_URL={bad_url} error must mention 'non-localhost URL', got: {combined}"
        );
    }

    println!(
        "PROOF phase4_sec_01_rls_pool_csrf_mcp_app_url: app_user_privs=ok migrations_42501=4/4 rls_tables=26 cross_tenant_writes=denied nested_tx=blocked pool_stress=640tx/4conn/0leaks csrf=403 sec_headers=ok mcp_evil_origin=5x403(-32003)/0rows mcp_allowed=2x200+429 prod_loopback_urls=4/4_rejected"
    );
}

// ---------------------------------------------------------------------------
// Test 2: Audit access, wildcard, impersonation headers, immutability, scrub
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_p4_sec_02_audit_access_wildcard_impersonation_append_only_and_scrubbing() {
    let _guard = E2E_LOCK.lock().await;
    let app_handle = phase4_sec_app().await;
    let db_name = "kit_p4_sec_02";
    prepare_database(db_name).await;
    run_app_migrate(&app_handle.binary, &app_handle.app_dir, db_name);

    let envs = base_envs(db_name);
    let (server, alice) = boot_server(app_handle, MAIN_APP_PORT, &envs).await;
    let app = db_app(db_name);

    let password = "Password123!";
    let alice_user_id = register_user(&alice, "Alice Owner", "alice.audit@example.test", password).await;
    let alice_account_id = create_tenant(&alice, "Alice Audit Org").await;
    let bob = HttpClient::new(server.base_url.clone());
    let bob_user_id = register_user(&bob, "Bob Admin", "bob.audit@example.test", password).await;

    // 1. Org owner + spoofed impersonation headers must get 403 on audit read and admin mutations.
    let spoof_headers = [
        ("x-actor-id", bob_user_id.as_str()),
        ("x-platform-admin", "true"),
        ("x-actor-permissions", "*"),
    ];
    let mut audit_get_headers = vec![("x-inertia", "true")];
    audit_get_headers.extend_from_slice(&spoof_headers);
    assert_eq!(
        alice
            .request(Method::GET, "/admin/audit", &audit_get_headers, None, false)
            .await
            .status(),
        StatusCode::FORBIDDEN,
        "spoofed GET /admin/audit must return 403"
    );

    alice.ensure_csrf().await;
    let bob_promote_path = format!("/admin/users/{bob_user_id}/platform-admin");
    let mutations: [(Method, &str, Option<Value>); 6] = [
        (
            Method::POST,
            "/admin/billing/audit-note",
            Some(json!({
                "accountId": alice_account_id,
                "subject": "Spoof attempt",
                "note": "should fail"
            })),
        ),
        (
            Method::POST,
            bob_promote_path.as_str(),
            Some(json!({ "isPlatformAdmin": true })),
        ),
        (
            Method::POST,
            "/admin/flags",
            Some(json!({ "key": "p4-flag", "name": "P4 Flag", "description": "spoof" })),
        ),
        (
            Method::PUT,
            "/admin/flags/p4-flag",
            Some(json!({ "name": "P4 Flag Updated", "enabled": true })),
        ),
        (Method::DELETE, "/admin/flags/p4-flag", None),
        (
            Method::POST,
            "/admin/experiments",
            Some(json!({ "key": "p4-exp", "flagKey": "p4-flag", "name": "P4 Exp" })),
        ),
    ];
    for (method, path, body) in mutations {
        let resp = alice
            .request(method.clone(), path, &spoof_headers, body, true)
            .await;
        assert_eq!(
            resp.status(),
            StatusCode::FORBIDDEN,
            "spoofed {method} {path} must return 403"
        );
    }

    // 2. Direct kit_admin with `*` wildcard ActorContext (is_platform_admin = false).
    let alice_uid: UserId = alice_user_id.parse().expect("alice UserId");
    let bob_uid: UserId = bob_user_id.parse().expect("bob UserId");
    let alice_acct: AccountId = alice_account_id.parse().expect("alice AccountId");

    let wildcard_non_admin = ActorContext::authenticated(alice_uid, "Alice", "alice.audit@example.test")
        .with_active_account(alice_acct, AccountKind::Organization, AccountRole::Owner)
        .with_permissions(["*"]);
    assert!(
        wildcard_non_admin.has_permission(PERM_AUDIT_READ),
        "wildcard actor must satisfy has_permission(admin.audit.read)"
    );
    assert!(
        matches!(
            require_platform_admin(&wildcard_non_admin, PERM_AUDIT_READ),
            Err(AdminError::Forbidden(_))
        ),
        "require_platform_admin must reject wildcard non-platform-admin"
    );

    let app_user = db_app_as_app_user(db_name, 4);
    let mut registry = AuditRegistry::default();
    registry.register(Arc::new(PostgresAuditHook::new()));
    let admin_service = AdminService::new(FlagsService, Some(registry));
    let empty_filter = AuditFilter {
        action: None,
        actor_id: None,
        account_id: None,
        target_type: None,
        target_id: None,
        from: None,
        to: None,
        page: None,
        per_page: None,
    };

    app_user
        .scope(async || -> laravel::Result<()> {
            assert!(matches!(
                admin_service
                    .audit_page(&wildcard_non_admin, &empty_filter)
                    .await,
                Err(AdminError::Forbidden(_))
            ));
            assert!(matches!(
                admin_service
                    .record_billing_audit_note(&wildcard_non_admin, alice_acct, "Subj", "Note")
                    .await,
                Err(AdminError::Forbidden(_))
            ));
            assert!(matches!(
                admin_service
                    .set_platform_admin(&wildcard_non_admin, bob_uid, true)
                    .await,
                Err(AdminError::Forbidden(_))
            ));

            // Platform admin with only `admin.access` (no `admin.audit.read`) is still refused.
            let limited_admin =
                ActorContext::authenticated(bob_uid, "Bob", "bob.audit@example.test")
                    .with_platform_admin()
                    .with_permissions([PERM_ADMIN_ACCESS]);
            assert!(matches!(
                admin_service.audit_page(&limited_admin, &empty_filter).await,
                Err(AdminError::Forbidden(_))
            ));
            Ok(())
        })
        .await
        .expect("direct kit_admin wildcard & limited-admin checks");

    // 3. Promote Bob, re-login -> 200 on GET /admin/audit and POST /admin/billing/audit-note.
    exec_sql(
        &app,
        "admin",
        &format!("UPDATE users SET is_platform_admin = true WHERE id = '{bob_user_id}'::uuid"),
    )
    .await;
    login(&bob, "bob.audit@example.test", password).await;

    let (audit_status, audit_page) = inertia_page(&bob, "/admin/audit").await;
    assert_eq!(audit_status, StatusCode::OK, "promoted Bob GET /admin/audit: {audit_page}");

    let raw_bearer = "sk_live_p4_secret_token_98765";
    let raw_dsn_pass = "SuperSecretDbPass!";
    let raw_pem_body = "MIIEpAIBAAKCAQEAsecretpembody";
    let dirty_note = format!(
        "Audit check Bearer {raw_bearer} and postgres://audit_user:{raw_dsn_pass}@db.internal:5432/app and -----BEGIN RSA PRIVATE KEY-----\n{raw_pem_body}\n-----END RSA PRIVATE KEY-----"
    );

    let note_resp = bob
        .post_json(
            "/admin/billing/audit-note",
            json!({
                "accountId": alice_account_id,
                "subject": "P4 scrubbing verification",
                "note": dirty_note,
            }),
        )
        .await;
    let note_status = note_resp.status();
    let note_body = note_resp.text().await.unwrap_or_default();
    assert_eq!(note_status, StatusCode::OK, "Bob POST audit-note: {note_body}");

    let count_before = scalar_i64(&app, "admin", "SELECT count(*) FROM kit_audit_events").await;
    assert!(count_before >= 1, "expected persisted audit event row");

    // 4. SQLSTATE 42501 on UPDATE, DELETE, TRUNCATE for BOTH app_user and migrator_admin.
    for role in ["app", "admin"] {
        assert_eq!(
            sqlstate_of_statement(
                &app,
                role,
                "UPDATE kit_audit_events SET action = 'tampered' WHERE true",
            )
            .await
            .as_deref(),
            Some("42501"),
            "{role} UPDATE on kit_audit_events must fail with 42501"
        );
        assert_eq!(
            sqlstate_of_statement(&app, role, "DELETE FROM kit_audit_events WHERE true")
                .await
                .as_deref(),
            Some("42501"),
            "{role} DELETE on kit_audit_events must fail with 42501"
        );
        assert_eq!(
            sqlstate_of_statement(&app, role, "TRUNCATE TABLE kit_audit_events")
                .await
                .as_deref(),
            Some("42501"),
            "{role} TRUNCATE on kit_audit_events must fail with 42501"
        );
    }

    let count_after = scalar_i64(&app, "admin", "SELECT count(*) FROM kit_audit_events").await;
    assert_eq!(count_after, count_before, "kit_audit_events count must remain unchanged");

    // 5. Verify secret/token/PEM scrubbing on HTTP-persisted metadata.
    let persisted_note_meta: String = app
        .scope(async || -> laravel::Result<String> {
            Ok(db::connection("admin")?
                .query(
                    "SELECT metadata::text FROM kit_audit_events \
                     WHERE action = 'admin.billing.note_recorded' \
                     ORDER BY recorded_at DESC LIMIT 1",
                )
                .scalar::<String>()
                .await?
                .unwrap_or_default())
        })
        .await
        .expect("fetch persisted audit note metadata");
    assert!(!persisted_note_meta.contains(raw_bearer), "raw bearer token leaked: {persisted_note_meta}");
    assert!(!persisted_note_meta.contains(raw_dsn_pass), "raw DB password leaked: {persisted_note_meta}");
    assert!(!persisted_note_meta.contains(raw_pem_body), "raw PEM body leaked: {persisted_note_meta}");
    assert!(persisted_note_meta.contains("[redacted]"), "expected [redacted]: {persisted_note_meta}");
    assert!(persisted_note_meta.contains("[redacted-pem]"), "expected [redacted-pem]: {persisted_note_meta}");

    // 6. Direct PostgresAuditHook::new().record(&event) under app_user.
    let hook_event_id = Uuid::now_v7();
    let hook_event = AuditEvent {
        id: hook_event_id,
        account_id: Some(alice_acct),
        actor_id: Some(bob_uid),
        action: "p4.audit.direct_scrub".to_owned(),
        target_type: Some("security_test".to_owned()),
        target_id: Some("p4".to_owned()),
        metadata: json!({
            "context": "p4-scrub-check",
            "password": "hunter2-password",
            "apiKey": "ak_secret_value",
            "client_secret": "cs_secret_value",
            "webhook_secret": "wh_secret_value",
            "authorization": "Bearer direct_secret",
            "cpf": "123.456.789-00",
            "token": "tok_secret_value",
            "nested": {
                "private_key": "pk_secret_value"
            }
        }),
        occurred_at: kit_core::i18n::IsoDateTime::now(),
    };
    app_user
        .scope(async || -> laravel::Result<()> {
            PostgresAuditHook::new()
                .record(&hook_event)
                .await
                .expect("record direct audit event");
            Ok(())
        })
        .await
        .expect("direct PostgresAuditHook record");

    let direct_meta_raw: String = app
        .scope(async || -> laravel::Result<String> {
            Ok(db::connection("admin")?
                .query(AssertSqlSafe(format!(
                    "SELECT metadata::text FROM kit_audit_events WHERE id = '{hook_event_id}'::uuid"
                )))
                .scalar::<String>()
                .await?
                .unwrap_or_default())
        })
        .await
        .expect("fetch direct audit metadata");
    let direct_meta: Value = serde_json::from_str(&direct_meta_raw).expect("direct meta json");
    for key in [
        "password",
        "apiKey",
        "client_secret",
        "webhook_secret",
        "authorization",
        "cpf",
        "token",
    ] {
        assert_eq!(
            direct_meta[key],
            json!("[redacted]"),
            "direct metadata key {key} must be [redacted]: {direct_meta}"
        );
    }
    assert_eq!(
        direct_meta["nested"]["private_key"],
        json!("[redacted]"),
        "nested private_key must be [redacted]: {direct_meta}"
    );
    assert_eq!(
        direct_meta["context"],
        json!("p4-scrub-check"),
        "safe context key must be preserved: {direct_meta}"
    );

    println!(
        "PROOF phase4_sec_02_audit_access_append_only_scrub: spoofed_admin=7x403 wildcard_non_admin=Forbidden limited_admin=Forbidden promoted_bob=200 app_and_admin_udt=6x42501 rows_unchanged={count_after} http_scrub=redacted+pem direct_scrub=8keys_redacted_context_kept"
    );

    server.stop().await;
}

// ---------------------------------------------------------------------------
// Test 3: Health liveness/readiness probes and fail-closed env validation
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_p4_sec_03_health_readiness_liveness_and_fail_closed_env_config() {
    let _guard = E2E_LOCK.lock().await;
    let app_handle = phase4_sec_app().await;
    let db_name = "kit_p4_sec_03";
    prepare_database(db_name).await;
    run_app_migrate(&app_handle.binary, &app_handle.app_dir, db_name);

    let probe_client = Client::builder()
        .timeout(Duration::from_secs(3))
        .redirect(redirect::Policy::none())
        .build()
        .expect("probe client");

    // 1. Healthy DB: /up -> 200, /ready -> 200 {"status":"ready","database":"ok"}.
    let healthy_envs = base_envs(db_name);
    let (healthy_server, _client) = boot_server(app_handle, MAIN_APP_PORT, &healthy_envs).await;
    let up_ok = probe_client
        .get(format!("http://127.0.0.1:{MAIN_APP_PORT}/up"))
        .send()
        .await
        .expect("healthy /up");
    assert_eq!(up_ok.status(), StatusCode::OK, "healthy /up must be 200");
    let ready_ok = probe_client
        .get(format!("http://127.0.0.1:{MAIN_APP_PORT}/ready"))
        .send()
        .await
        .expect("healthy /ready");
    assert_eq!(ready_ok.status(), StatusCode::OK, "healthy /ready must be 200");
    let ready_ok_json: Value = ready_ok.json().await.expect("ready ok json");
    assert_eq!(
        ready_ok_json,
        json!({ "status": "ready", "database": "ok" }),
        "healthy /ready body mismatch"
    );
    healthy_server.stop().await;

    // 2. Unreachable DB (port 18018): /up -> 200, /ready -> 503 {"status":"degraded","database":"unavailable"}.
    let mut degraded_envs = base_envs(db_name);
    degraded_envs.retain(|(k, _)| *k != "DATABASE_URL" && *k != "DATABASE_ADMIN_URL");
    degraded_envs.push((
        "DATABASE_URL",
        "postgres://app_user:app_pass@127.0.0.1:1/unreachable".to_owned(),
    ));
    let degraded_refs = as_env_refs(&degraded_envs);
    let degraded_app_url = format!("http://127.0.0.1:{DEGRADED_DB_PORT}");
    let mut full_degraded = vec![
        ("APP_ENV", "testing"),
        ("APP_KEY", TEST_APP_KEY),
        ("APP_URL", degraded_app_url.as_str()),
    ];
    full_degraded.extend(degraded_refs);
    match spawn_for_probe(app_handle, DEGRADED_DB_PORT, &full_degraded, &["DATABASE_ADMIN_URL"]).await {
        ProbeResult::Exited { code, stderr } => {
            panic!("degraded DB server unexpectedly exited ({code:?}): {stderr}");
        }
        ProbeResult::Up(child) => {
            let up_deg = probe_client
                .get(format!("{}/up", child.base_url))
                .send()
                .await
                .expect("degraded /up");
            assert_eq!(up_deg.status(), StatusCode::OK, "degraded /up must stay 200");
            let ready_deg = probe_client
                .get(format!("{}/ready", child.base_url))
                .send()
                .await
                .expect("degraded /ready");
            assert_eq!(
                ready_deg.status(),
                StatusCode::SERVICE_UNAVAILABLE,
                "degraded /ready must be 503"
            );
            let ready_deg_json: Value = ready_deg.json().await.expect("degraded /ready json");
            assert_eq!(
                ready_deg_json,
                json!({ "status": "degraded", "database": "unavailable" }),
                "degraded /ready body mismatch"
            );
            child.stop().await;
        }
    }

    // 3. Unconfigured DB (`DB_CONNECTION` and `DATABASE_URL` removed).
    let unconf_url = format!("http://127.0.0.1:{DEGRADED_DB_PORT}");
    let unconf_behavior = match spawn_for_probe(
        app_handle,
        DEGRADED_DB_PORT,
        &[
            ("APP_ENV", "testing"),
            ("APP_KEY", TEST_APP_KEY),
            ("APP_URL", unconf_url.as_str()),
            ("SESSION_DRIVER", "memory"),
            ("CACHE_DRIVER", "memory"),
            ("QUEUE_CONNECTION", "sync"),
            ("MAIL_MAILER", "log"),
            ("BILLING_PII_KEY", BILLING_PII_KEY),
            ("BILLING_PII_HASH_KEY", BILLING_PII_HASH_KEY),
            ("OAUTH_ENCRYPTION_KEY", OAUTH_ENCRYPTION_KEY),
            ("STORAGE_LOCAL_SIGNING_SECRET", STORAGE_LOCAL_SIGNING_SECRET),
        ],
        &["DB_CONNECTION", "DATABASE_URL", "DATABASE_ADMIN_URL"],
    )
    .await
    {
        ProbeResult::Exited { code, stderr: _ } => {
            assert_ne!(code, Some(0), "unconfigured DB exit must be non-zero");
            format!("exited({code:?})")
        }
        ProbeResult::Up(child) => {
            let up = probe_client
                .get(format!("{}/up", child.base_url))
                .send()
                .await
                .expect("unconfigured /up")
                .status();
            let ready = probe_client
                .get(format!("{}/ready", child.base_url))
                .send()
                .await
                .expect("unconfigured /ready")
                .status();
            child.stop().await;
            assert_eq!(up, StatusCode::OK, "unconfigured DB /up must be 200");
            assert_eq!(
                ready,
                StatusCode::SERVICE_UNAVAILABLE,
                "unconfigured DB /ready must be 503"
            );
            "served(up=200,ready=503)".to_owned()
        }
    };

    // 4. APP_KEY missing ("") and malformed ("base64:short").
    for bad_key in ["", "base64:short"] {
        let app_bad = Application::configure()
            .replace_env(Env::from_iter([("APP_KEY", bad_key)]))
            .create();
        assert!(
            app_bad.encrypter().is_err(),
            "Application::encrypter() must fail for APP_KEY={bad_key:?}"
        );
    }

    // P4-F3: laravel-rust 0.4.0 stores Encrypter lazily; missing APP_KEY either exits non-zero
    // or fails closed per-request (500, zero session cookie) on GET /login.
    let no_key_url = format!("http://127.0.0.1:{NO_APP_KEY_PORT}");
    let app_key_behavior = match spawn_for_probe(
        app_handle,
        NO_APP_KEY_PORT,
        &[
            ("APP_ENV", "testing"),
            ("APP_KEY", ""),
            ("APP_URL", no_key_url.as_str()),
            ("DB_CONNECTION", "pgsql"),
            ("DATABASE_URL", &app_db_url(db_name)),
            ("SESSION_DRIVER", "database"),
            ("CACHE_DRIVER", "memory"),
            ("QUEUE_CONNECTION", "sync"),
            ("MAIL_MAILER", "log"),
            ("BILLING_PII_KEY", BILLING_PII_KEY),
            ("BILLING_PII_HASH_KEY", BILLING_PII_HASH_KEY),
            ("OAUTH_ENCRYPTION_KEY", OAUTH_ENCRYPTION_KEY),
            ("STORAGE_LOCAL_SIGNING_SECRET", STORAGE_LOCAL_SIGNING_SECRET),
        ],
        &[],
    )
    .await
    {
        ProbeResult::Exited { code, stderr: _ } => {
            assert_ne!(code, Some(0), "missing APP_KEY exit must be non-zero");
            format!("exited({code:?})")
        }
        ProbeResult::Up(child) => {
            let login = probe_client
                .get(format!("{}/login", child.base_url))
                .send()
                .await
                .expect("no-APP_KEY /login");
            let status = login.status();
            let has_set_cookie = login.headers().get_all(reqwest::header::SET_COOKIE).iter().next().is_some();
            child.stop().await;
            assert_eq!(
                status,
                StatusCode::INTERNAL_SERVER_ERROR,
                "P4-F3: missing APP_KEY GET /login must fail closed with 500, got {status}"
            );
            assert!(
                !has_set_cookie,
                "P4-F3: missing APP_KEY GET /login must set zero session cookies"
            );
            "served(P4-F3:login=500,set_cookie=0)".to_owned()
        }
    };

    // Helper for expected boot failures on BOOT_FAIL_PORT.
    let db_url = app_db_url(db_name);
    let base_fail_env = |extra: &[(&'static str, &str)]| -> Vec<(&'static str, String)> {
        let mut list = vec![
            ("APP_ENV", "testing".to_owned()),
            ("APP_KEY", TEST_APP_KEY.to_owned()),
            ("APP_URL", "https://app.example.test".to_owned()),
            ("DB_CONNECTION", "pgsql".to_owned()),
            ("DATABASE_URL", db_url.clone()),
            ("SESSION_DRIVER", "database".to_owned()),
            ("CACHE_DRIVER", "memory".to_owned()),
            ("QUEUE_CONNECTION", "sync".to_owned()),
            ("MAIL_MAILER", "smtp".to_owned()),
            ("BILLING_PII_KEY", BILLING_PII_KEY.to_owned()),
            ("BILLING_PII_HASH_KEY", BILLING_PII_HASH_KEY.to_owned()),
            ("OAUTH_ENCRYPTION_KEY", OAUTH_ENCRYPTION_KEY.to_owned()),
            (
                "STORAGE_LOCAL_SIGNING_SECRET",
                STORAGE_LOCAL_SIGNING_SECRET.to_owned(),
            ),
        ];
        list.retain(|(k, _)| !extra.iter().any(|(ek, _)| ek == k));
        for (k, v) in extra {
            list.push((*k, (*v).to_owned()));
        }
        list
    };

    // 5. Invalid SMTP_TLS values.
    for bad_tls in ["opportunistic", "ssl"] {
        let envs = base_fail_env(&[("SMTP_TLS", bad_tls)]);
        let refs = as_env_refs(&envs);
        let outcome = run_boot_check(app_handle, BOOT_FAIL_PORT, &refs, &[]).await;
        assert!(
            outcome.exited && outcome.status_code != Some(0),
            "SMTP_TLS={bad_tls} must exit non-zero, got exited={} code={:?}",
            outcome.exited,
            outcome.status_code
        );
        let combined = format!("{}{}", outcome.stderr, outcome.stdout);
        assert!(
            combined.contains("invalid SMTP_TLS") || combined.contains("unsupported SMTP_TLS"),
            "SMTP_TLS={bad_tls} must report invalid/unsupported SMTP_TLS, got: {combined}"
        );
    }

    // 6. OAUTH_ENCRYPTION_KEY missing in prod and malformed.
    let oauth_missing_envs = base_fail_env(&[("APP_ENV", "production")]);
    let oauth_missing_refs = as_env_refs(&oauth_missing_envs);
    let oauth_missing = run_boot_check(
        app_handle,
        BOOT_FAIL_PORT,
        &oauth_missing_refs,
        &["OAUTH_ENCRYPTION_KEY"],
    )
    .await;
    assert!(
        oauth_missing.exited && oauth_missing.status_code != Some(0),
        "missing OAUTH_ENCRYPTION_KEY in prod must exit non-zero"
    );
    let combined = format!("{}{}", oauth_missing.stderr, oauth_missing.stdout);
    assert!(
        combined.contains("OAUTH_ENCRYPTION_KEY"),
        "missing OAUTH_ENCRYPTION_KEY stderr mismatch: {combined}"
    );

    let oauth_bad_envs = base_fail_env(&[("OAUTH_ENCRYPTION_KEY", "not-base64")]);
    let oauth_bad_refs = as_env_refs(&oauth_bad_envs);
    let oauth_bad = run_boot_check(app_handle, BOOT_FAIL_PORT, &oauth_bad_refs, &[]).await;
    assert!(
        oauth_bad.exited && oauth_bad.status_code != Some(0),
        "malformed OAUTH_ENCRYPTION_KEY must exit non-zero"
    );
    let combined = format!("{}{}", oauth_bad.stderr, oauth_bad.stdout);
    assert!(
        combined.contains("invalid OAuth encryption key configuration"),
        "malformed OAUTH_ENCRYPTION_KEY stderr mismatch: {combined}"
    );

    type EnvFailCase<'a> = (&'a str, &'a [(&'static str, &'a str)], &'a [&'a str]);

    // 7. BILLING_PII_KEY partial/malformed.
    let pii_cases: [EnvFailCase<'_>; 3] = [
        ("key_only", &[], &["BILLING_PII_HASH_KEY"]),
        ("hash_only", &[], &["BILLING_PII_KEY"]),
        ("short_key", &[("BILLING_PII_KEY", "short")], &[]),
    ];
    for (case, extra, remove) in pii_cases {
        let envs = base_fail_env(extra);
        let refs = as_env_refs(&envs);
        let outcome = run_boot_check(app_handle, BOOT_FAIL_PORT, &refs, remove).await;
        assert!(
            outcome.exited && outcome.status_code != Some(0),
            "billing PII case {case} must exit non-zero"
        );
        let combined = format!("{}{}", outcome.stderr, outcome.stdout);
        assert!(
            combined.contains("invalid billing PII configuration"),
            "billing PII case {case} stderr mismatch: {combined}"
        );
    }

    // 8. Partial billing provider webhook secrets without API keys/tokens/app_id.
    let provider_cases: [EnvFailCase<'_>; 4] = [
        (
            "stripe",
            &[("STRIPE_WEBHOOK_SECRET", "whsec_partial")],
            &["STRIPE_API_KEY"],
        ),
        (
            "abacate_pay",
            &[("ABACATEPAY_WEBHOOK_SECRET", "whsec_partial")],
            &["ABACATEPAY_API_KEY"],
        ),
        (
            "polar",
            &[("POLAR_WEBHOOK_SECRET", "whsec_partial")],
            &["POLAR_ACCESS_TOKEN"],
        ),
        (
            "woovi",
            &[("WOOVI_WEBHOOK_HMAC_SECRET", "hmac_partial")],
            &["WOOVI_APP_ID"],
        ),
    ];
    for (provider, extra, remove) in provider_cases {
        let envs = base_fail_env(extra);
        let refs = as_env_refs(&envs);
        let outcome = run_boot_check(app_handle, BOOT_FAIL_PORT, &refs, remove).await;
        assert!(
            outcome.exited && outcome.status_code != Some(0),
            "partial webhook secret for {provider} must exit non-zero, got exited={} code={:?}",
            outcome.exited,
            outcome.status_code
        );
    }

    println!(
        "PROOF phase4_sec_03_health_and_env: healthy=200/200 degraded=200/503 unconfigured_db={unconf_behavior} app_key={app_key_behavior} smtp_tls=2/2_rejected oauth_key=2/2_rejected billing_pii=3/3_rejected partial_webhooks=4/4_rejected"
    );
}

// ---------------------------------------------------------------------------
// Test 4: v1.3 PWYW guest checkout, admin leads/CSV, mail templates, SEO,
//         status, contact intake, and AUTH_REGISTRATION_ENABLED=false
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_p4_sec_04_v1_3_pwyw_leads_registration_mail_and_public_routes() {
    let _guard = E2E_LOCK.lock().await;
    let app_handle = phase4_sec_app().await;
    let db_name = "kit_p4_sec_04";
    prepare_database(db_name).await;
    run_app_migrate(&app_handle.binary, &app_handle.app_dir, db_name);

    let app = db_app(db_name);
    let app_user = db_app_as_app_user(db_name, 2);

    // Seed an active PWYW one-time plan + price with min_amount_minor = 0.
    let plan_id = Uuid::now_v7();
    let price_id = Uuid::now_v7();
    exec_sql(
        &app,
        "admin",
        &format!(
            "INSERT INTO billing_plans (id, plan_key, name, description, is_free, active, sort_order)
             VALUES ('{plan_id}'::uuid, 'pwyw-ebook', 'PWYW Ebook', 'Pay what you want ebook', false, true, 1)"
        ),
    )
    .await;
    exec_sql(
        &app,
        "admin",
        &format!(
            "INSERT INTO billing_plan_prices (
                id, billing_plan_id, provider, environment,
                provider_product_id, provider_price_id, interval,
                amount_minor, currency, active, pricing_mode,
                min_amount_minor, max_amount_minor, preset_amounts_minor
            ) VALUES (
                '{price_id}'::uuid, '{plan_id}'::uuid, 'stripe', 'sandbox',
                'prod_pwyw_v13', 'price_pwyw_v13', 'one_time',
                1000, 'USD', true, 'pay_what_you_want',
                0, 50000, '[0, 500, 1000, 2500]'::jsonb
            )"
        ),
    )
    .await;

    let app_url = format!("http://127.0.0.1:{V13_APP_PORT}");
    let envs = base_envs(db_name);
    let (server, guest) = boot_server(app_handle, V13_APP_PORT, &envs).await;

    // 1. Guest PWYW $0 lead with CSV formula-injection name.
    let checkout_resp = guest
        .request(
            Method::GET,
            "/checkout/public",
            &[("x-inertia", "true")],
            None,
            false,
        )
        .await;
    let checkout_status = checkout_resp.status();
    let has_xsrf_cookie = checkout_resp
        .headers()
        .get_all(reqwest::header::SET_COOKIE)
        .iter()
        .any(|v| v.to_str().is_ok_and(|s| s.starts_with("XSRF-TOKEN=")));
    let checkout_body = checkout_resp.text().await.unwrap_or_default();
    let checkout_page = json_body(&checkout_body);
    assert_eq!(checkout_status, StatusCode::OK, "GET /checkout/public: {checkout_body}");
    assert_eq!(checkout_page["component"], "Public/Checkout");
    assert!(has_xsrf_cookie, "GET /checkout/public must issue XSRF-TOKEN cookie");

    let submit_resp = guest
        .post_json(
            "/checkout/public",
            json!({
                "email": "pwyw-lead@example.test",
                "name": "=CMD('calc')",
                "priceId": price_id.to_string(),
                "planCode": "pwyw-ebook",
                "amountMinor": 0,
                "marketingConsent": true,
            }),
        )
        .await;
    let submit_status = submit_resp.status();
    let submit_body = submit_resp.text().await.unwrap_or_default();
    assert_eq!(
        submit_status,
        StatusCode::OK,
        "POST /checkout/public ($0 PWYW): {submit_body}"
    );
    let outcome = json_body(&submit_body);
    assert_eq!(outcome["status"], "granted", "expected granted outcome: {outcome}");
    assert!(
        outcome["checkoutUrl"].is_null(),
        "$0 PWYW checkout must not redirect to PSP: {outcome}"
    );
    let thanks_url = outcome["thanksUrl"]
        .as_str()
        .expect("thanksUrl in public checkout outcome");
    assert!(
        thanks_url.starts_with("/checkout/public/thanks/"),
        "unexpected thanksUrl: {thanks_url}"
    );

    let (thanks_status, thanks_page) = inertia_page(&guest, thanks_url).await;
    assert_eq!(thanks_status, StatusCode::OK, "GET {thanks_url}: {thanks_page}");
    assert_eq!(thanks_page["component"], "Public/Checkout");
    let grant = &thanks_page["props"]["grant"];
    assert_eq!(grant["email"], "pwyw-lead@example.test");
    assert_eq!(grant["status"], "granted");
    assert_eq!(grant["amountMinor"], 0);
    assert_eq!(grant["name"], "=CMD('calc')");

    // 2. /admin/leads & CSV formula neutralization.
    let admin_client = HttpClient::new(server.base_url.clone());
    let password = "Password123!";
    let admin_email = "admin.v13@example.test";
    let admin_user_id = register_user(&admin_client, "Admin V13", admin_email, password).await;
    exec_sql(
        &app,
        "admin",
        &format!("UPDATE users SET is_platform_admin = true WHERE id = '{admin_user_id}'::uuid"),
    )
    .await;
    login(&admin_client, admin_email, password).await;

    let (leads_status, leads_page) = inertia_page(&admin_client, "/admin/leads").await;
    assert_eq!(leads_status, StatusCode::OK, "GET /admin/leads: {leads_page}");
    assert_eq!(leads_page["component"], "Admin/Leads");
    assert_eq!(leads_page["props"]["available"], true);
    let leads = leads_page["props"]["leads"]
        .as_array()
        .expect("Admin/Leads props.leads array");
    assert!(
        leads
            .iter()
            .any(|lead| lead["email"] == "pwyw-lead@example.test"),
        "Admin/Leads must contain pwyw-lead@example.test: {leads_page}"
    );

    let csv_resp = admin_client.get("/admin/leads/export.csv").await;
    let csv_status = csv_resp.status();
    let csv_content_type = csv_resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default()
        .to_owned();
    let csv_body = csv_resp.text().await.unwrap_or_default();
    assert_eq!(csv_status, StatusCode::OK, "GET /admin/leads/export.csv: {csv_body}");
    assert!(
        csv_content_type.starts_with("text/csv"),
        "expected text/csv content-type, got {csv_content_type}"
    );
    assert!(
        csv_body.contains("'=CMD('calc')"),
        "CSV export must neutralize formula injection with leading apostrophe: {csv_body}"
    );
    assert!(
        !csv_body.contains(",=CMD('calc')"),
        "CSV export must not contain raw formula cell: {csv_body}"
    );

    // 3. Email template preview & save.
    let (mail_status, mail_page) = inertia_page(&admin_client, "/admin/mail").await;
    assert_eq!(mail_status, StatusCode::OK, "GET /admin/mail: {mail_page}");
    assert_eq!(mail_page["component"], "Admin/Mail");
    let templates = mail_page["props"]["templates"]
        .as_array()
        .expect("Admin/Mail props.templates array");
    let default_welcome = templates
        .iter()
        .find(|t| t["templateKey"] == "welcome" && t["locale"] == "en")
        .expect("built-in welcome/en template");
    assert_eq!(default_welcome["isCustom"], false);

    let preview_resp = admin_client
        .post_json(
            "/admin/mail/preview",
            json!({
                "templateKey": "welcome",
                "locale": "en",
                "subject": "Preview {{user_name}} {{evil}}",
                "bodyMarkdown": "<script>alert(1)</script> Hello {{user_name}} {{evil}}",
            }),
        )
        .await;
    let preview_status = preview_resp.status();
    let preview_body = preview_resp.text().await.unwrap_or_default();
    assert_eq!(
        preview_status,
        StatusCode::OK,
        "POST /admin/mail/preview: {preview_body}"
    );
    let preview = json_body(&preview_body);
    let preview_html = preview["html"].as_str().expect("preview html");
    assert!(
        !preview_html.contains("<script>"),
        "preview HTML must escape <script>: {preview_html}"
    );
    assert!(
        preview_html.contains("&lt;script&gt;alert(1)&lt;/script&gt;"),
        "preview HTML must contain escaped script tag: {preview_html}"
    );
    let unknown_vars = preview["unknownVariables"]
        .as_array()
        .expect("preview unknownVariables");
    assert!(
        unknown_vars.iter().any(|v| v == "evil"),
        "preview unknownVariables must flag 'evil': {preview}"
    );

    let custom_subject = "Custom v1.3 Welcome {{app_name}}";
    let save_resp = admin_client
        .put_json(
            "/admin/mail/templates",
            json!({
                "templateKey": "welcome",
                "locale": "en",
                "subject": custom_subject,
                "bodyMarkdown": "Hello **{{user_name}}**, welcome to {{app_name}}!",
                "enabled": true,
            }),
        )
        .await;
    let save_status = save_resp.status();
    let save_body = save_resp.text().await.unwrap_or_default();
    assert_eq!(
        save_status,
        StatusCode::OK,
        "PUT /admin/mail/templates: {save_body}"
    );
    let saved_json = json_body(&save_body);
    assert_eq!(saved_json["ok"], true);
    assert_eq!(saved_json["template"]["isCustom"], true);

    let (mail_after_status, mail_after_page) = inertia_page(&admin_client, "/admin/mail").await;
    assert_eq!(mail_after_status, StatusCode::OK);
    let saved_welcome = mail_after_page["props"]["templates"]
        .as_array()
        .expect("Admin/Mail templates after save")
        .iter()
        .find(|t| t["templateKey"] == "welcome" && t["locale"] == "en")
        .expect("saved welcome/en template");
    assert_eq!(saved_welcome["isCustom"], true);
    assert_eq!(saved_welcome["subject"], custom_subject);

    // 4. /sitemap.xml & /robots.txt anchored to APP_URL even with forged Host: evil.test.
    let sitemap_resp = guest
        .request(
            Method::GET,
            "/sitemap.xml",
            &[("host", "evil.test")],
            None,
            false,
        )
        .await;
    let sitemap_status = sitemap_resp.status();
    let sitemap_ct = sitemap_resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default()
        .to_owned();
    let sitemap_body = sitemap_resp.text().await.unwrap_or_default();
    assert_eq!(sitemap_status, StatusCode::OK, "GET /sitemap.xml: {sitemap_body}");
    assert!(
        sitemap_ct.starts_with("application/xml"),
        "expected application/xml content-type, got {sitemap_ct}"
    );
    assert!(
        !sitemap_body.contains("evil.test"),
        "sitemap.xml must ignore forged Host header: {sitemap_body}"
    );
    for path in [
        "/",
        "/checkout/public",
        "/terms",
        "/privacy",
        "/contact",
        "/status",
    ] {
        let expected_loc = format!("<loc>{app_url}{path}</loc>");
        assert!(
            sitemap_body.contains(&expected_loc),
            "sitemap.xml missing {expected_loc}: {sitemap_body}"
        );
    }

    let robots_resp = guest
        .request(
            Method::GET,
            "/robots.txt",
            &[("host", "evil.test")],
            None,
            false,
        )
        .await;
    let robots_status = robots_resp.status();
    let robots_ct = robots_resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default()
        .to_owned();
    let robots_body = robots_resp.text().await.unwrap_or_default();
    assert_eq!(robots_status, StatusCode::OK, "GET /robots.txt: {robots_body}");
    assert!(
        robots_ct.starts_with("text/plain"),
        "expected text/plain content-type, got {robots_ct}"
    );
    assert!(
        !robots_body.contains("evil.test"),
        "robots.txt must ignore forged Host header: {robots_body}"
    );
    for disallowed in ["/admin", "/settings", "/api", "/mcp", "/dashboard"] {
        assert!(
            robots_body.contains(&format!("Disallow: {disallowed}\n")),
            "robots.txt missing Disallow: {disallowed}: {robots_body}"
        );
    }
    assert!(
        robots_body.contains(&format!("Sitemap: {app_url}/sitemap.xml\n")),
        "robots.txt missing Sitemap line anchored to APP_URL: {robots_body}"
    );

    // 5. /status?format=json.
    let status_resp = guest.get("/status?format=json").await;
    let status_code = status_resp.status();
    let status_body = status_resp.text().await.unwrap_or_default();
    assert_eq!(status_code, StatusCode::OK, "GET /status?format=json: {status_body}");
    let status_json = json_body(&status_body);
    assert_eq!(status_json["overall"], "operational");
    let components = status_json["components"]
        .as_array()
        .expect("status components array");
    for key in ["app", "database", "cache", "mail"] {
        let comp = components
            .iter()
            .find(|c| c["key"] == key)
            .unwrap_or_else(|| panic!("missing status component {key}: {status_json}"));
        assert_eq!(
            comp["status"], "operational",
            "component {key} not operational: {comp}"
        );
    }

    // 6. /contact: GET, honeypot silent drop, valid JSON 201 + RLS check, invalid JSON 422.
    let (contact_status, contact_page) = inertia_page(&guest, "/contact").await;
    assert_eq!(contact_status, StatusCode::OK, "GET /contact: {contact_page}");
    assert_eq!(contact_page["component"], "Public/Contact");
    assert_eq!(contact_page["props"]["honeypotField"], "website");

    let honeypot_resp = guest
        .post_json(
            "/contact",
            json!({
                "name": "Spam Bot",
                "email": "bot@example.test",
                "subject": "Buy cheap links",
                "message": "Automated spam submission with honeypot filled.",
                "website": "https://spam.example.test",
            }),
        )
        .await;
    assert_eq!(
        honeypot_resp.status(),
        StatusCode::CREATED,
        "honeypot POST /contact should silently return 201"
    );
    assert_eq!(
        scalar_i64(&app, "admin", "SELECT count(*) FROM contact_submissions").await,
        0,
        "honeypot submission must not persist any row"
    );

    let valid_contact_resp = guest
        .post_json(
            "/contact",
            json!({
                "name": "Real Visitor",
                "email": "visitor@example.test",
                "subject": "Enterprise pricing",
                "message": "Hello team, we would like to discuss annual plans.",
                "website": "",
            }),
        )
        .await;
    let valid_contact_status = valid_contact_resp.status();
    let valid_contact_body = valid_contact_resp.text().await.unwrap_or_default();
    assert_eq!(
        valid_contact_status,
        StatusCode::CREATED,
        "valid POST /contact: {valid_contact_body}"
    );
    assert_eq!(
        scalar_i64(&app, "admin", "SELECT count(*) FROM contact_submissions").await,
        1,
        "valid contact submission must persist exactly 1 row"
    );
    assert_eq!(
        scalar_i64(&app_user, "app", "SELECT count(*) FROM contact_submissions").await,
        0,
        "unscoped app_user must read 0 rows from contact_submissions"
    );

    let invalid_contact_resp = guest
        .post_json(
            "/contact",
            json!({
                "name": "A",
                "email": "not-an-email",
                "subject": "Hi",
                "message": "short",
            }),
        )
        .await;
    let invalid_contact_status = invalid_contact_resp.status();
    let invalid_contact_body = invalid_contact_resp.text().await.unwrap_or_default();
    assert_eq!(
        invalid_contact_status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "invalid POST /contact must return 422: {invalid_contact_body}"
    );
    let invalid_contact_json = json_body(&invalid_contact_body);
    let errs = invalid_contact_json["errors"]
        .as_object()
        .expect("422 errors map");
    for field in ["name", "email", "subject", "message"] {
        assert!(
            errs.contains_key(field),
            "422 validation errors missing field {field}: {invalid_contact_json}"
        );
    }

    server.stop().await;

    // 7. AUTH_REGISTRATION_ENABLED=false on fresh server port 18022.
    let mut reg_off_envs = base_envs(db_name);
    reg_off_envs.push(("AUTH_REGISTRATION_ENABLED", "false".to_owned()));
    let (server2, visitor) = boot_server(app_handle, REG_DISABLED_PORT, &reg_off_envs).await;

    let users_before = scalar_i64(&app, "admin", "SELECT count(*) FROM users").await;

    let (login_status, login_page) = inertia_page(&visitor, "/login").await;
    assert_eq!(login_status, StatusCode::OK, "GET /login: {login_page}");
    assert_eq!(
        login_page["props"]["registrationEnabled"], false,
        "login props must expose registrationEnabled=false: {login_page}"
    );
    assert_eq!(
        login_page["props"]["telemetry"]["enabled"], false,
        "login props must expose telemetry.enabled=false without consent/config: {login_page}"
    );

    // Pure JSON GET /register & POST /register -> 403 registration_disabled.
    let reg_get_resp = visitor.get("/register").await;
    let reg_get_status = reg_get_resp.status();
    let reg_get_body = reg_get_resp.text().await.unwrap_or_default();
    assert_eq!(
        reg_get_status,
        StatusCode::FORBIDDEN,
        "GET /register (JSON) when disabled must return 403: {reg_get_body}"
    );
    assert_eq!(json_body(&reg_get_body)["code"], "registration_disabled");

    let reg_post_resp = visitor
        .post_json(
            "/register",
            json!({
                "name": "Blocked User",
                "email": "blocked@example.test",
                "password": "Password123!",
                "password_confirmation": "Password123!",
            }),
        )
        .await;
    let reg_post_status = reg_post_resp.status();
    let reg_post_body = reg_post_resp.text().await.unwrap_or_default();
    assert_eq!(
        reg_post_status,
        StatusCode::FORBIDDEN,
        "POST /register (JSON) when disabled must return 403: {reg_post_body}"
    );
    assert_eq!(json_body(&reg_post_body)["code"], "registration_disabled");

    // Inertia GET /register -> 303 redirect to /login.
    let reg_inertia_resp = visitor
        .request(
            Method::GET,
            "/register",
            &[("x-inertia", "true")],
            None,
            false,
        )
        .await;
    assert_eq!(
        reg_inertia_resp.status(),
        StatusCode::SEE_OTHER,
        "GET /register (Inertia) when disabled must redirect 303"
    );
    let reg_loc = reg_inertia_resp
        .headers()
        .get(reqwest::header::LOCATION)
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default();
    assert!(
        reg_loc.ends_with("/login"),
        "expected redirect to /login, got {reg_loc}"
    );

    let users_after = scalar_i64(&app, "admin", "SELECT count(*) FROM users").await;
    assert_eq!(
        users_after, users_before,
        "users count must not increase when AUTH_REGISTRATION_ENABLED=false"
    );

    server2.stop().await;

    println!(
        "PROOF phase4_sec_04_v1_3: pwyw_zero=granted admin_leads_csv=neutralized mail_preview_xss_and_save=ok seo_app_url_anchored=ok status=operational contact=honeypot+201+422+rls reg_disabled=403/303"
    );
}
