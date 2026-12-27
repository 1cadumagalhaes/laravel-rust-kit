//! Wave 3A-v2 full-stack E2E integration suite against live PostgreSQL 17,
//! real generated HTTP server binaries, local SMTP stub, and mock Stripe +
//! AbacatePay API servers.

#![allow(clippy::too_many_lines)]

use std::fs;
use std::path::Path;
use std::process::Command as StdCommand;
use std::time::Instant;

use kit_integration_tests::{
    ABACATE_API_KEY, ABACATE_WEBHOOK_PUBLIC_KEY, ABACATE_WEBHOOK_SECRET, BILLING_PII_HASH_KEY,
    BILLING_PII_KEY, E2E_APP_BASE_URL, E2E_APP_PORT, E2E_LOCK, E2E_SMTP_PORT, HttpClient, MockApi,
    STRIPE_API_KEY, STRIPE_WEBHOOK_SECRET, ServerGuard, SmtpStub, TEST_APP_KEY,
    TestPasskeyAuthenticator, abacate_event, abacate_signature, admin_db_url, app_db_url,
    bootstrap_db_roles, build_generated_app, decode_quoted_printable, extract_csrf_input,
    kit_cli_bin, now_sec, pg_port, recreate_database, rfc3339, run_app_cargo, run_kit_cli_json,
    sha256_hex, shared_e2e_target_dir, stripe_event, stripe_sig_header, workspace_root,
};
use laravel::Application;
use laravel::config::Env;
use laravel::config::database::ConnectionConfig;
use laravel::db::{self, AssertSqlSafe};
use reqwest::StatusCode;
use serde_json::{Value, json};
use uuid::Uuid;

fn db_app(db_name: &str) -> Application {
    let admin_url = admin_db_url(db_name);
    let app_url = app_db_url(db_name);
    Application::configure()
        .replace_env(Env::default())
        .with_config(move |config, _| {
            config.database.default = "admin".into();
            config
                .database
                .add_connection("admin", ConnectionConfig::new(admin_url.clone()));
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

fn generate_base_envs<'a>(
    db_name: &'a str,
    admin_url: &'a str,
    app_url: &'a str,
) -> Vec<(&'a str, &'a str)> {
    let _ = db_name;
    vec![
        ("DB_CONNECTION", "pgsql"),
        ("DATABASE_URL", app_url),
        ("DATABASE_ADMIN_URL", admin_url),
        ("SESSION_DRIVER", "database"),
        ("SESSION_ENCRYPT", "false"),
        ("CACHE_DRIVER", "memory"),
        ("QUEUE_CONNECTION", "sync"),
    ]
}

async fn seed_billing_catalog(db_name: &str) {
    let app = db_app(db_name);
    app.scope(async || -> laravel::Result<()> {
        let conn = db::connection("admin")?;
        let plan_id = Uuid::now_v7();
        conn.query(AssertSqlSafe(format!(
            "INSERT INTO billing_plans (id, plan_key, name, description, features, is_free, active, sort_order, metadata) \
             VALUES ('{plan_id}', 'pro', 'Pro Plan', 'Full SaaS Pro plan', '[\"pro.access\",\"analytics\"]'::jsonb, false, true, 1, '{{}}'::jsonb) \
             ON CONFLICT (plan_key) DO UPDATE SET active = true, features = EXCLUDED.features \
             RETURNING id"
        )))
        .scalar::<Uuid>()
        .await?;

        let actual_plan_id = conn
            .query("SELECT id FROM billing_plans WHERE plan_key = 'pro'")
            .scalar::<Uuid>()
            .await?
            .expect("pro plan id");

        let stripe_price_row = Uuid::now_v7();
        conn.query(AssertSqlSafe(format!(
            "INSERT INTO billing_plan_prices \
             (id, billing_plan_id, provider, environment, provider_product_id, provider_price_id, interval, amount_minor, currency, active, metadata) \
             VALUES ('{stripe_price_row}', '{actual_plan_id}', 'stripe', 'sandbox', 'prod_e2e_pro', 'price_e2e_pro_monthly', 'monthly', 4900, 'USD', true, '{{}}'::jsonb) \
             ON CONFLICT (provider, environment, provider_price_id) DO NOTHING"
        )))
        .statement()
        .await?;

        let abacate_price_row = Uuid::now_v7();
        conn.query(AssertSqlSafe(format!(
            "INSERT INTO billing_plan_prices \
             (id, billing_plan_id, provider, environment, provider_product_id, provider_price_id, interval, amount_minor, currency, active, metadata) \
             VALUES ('{abacate_price_row}', '{actual_plan_id}', 'abacate_pay', 'sandbox', 'prod_e2e_pro_pix', 'prod_e2e_pro_pix', 'one_time', 1990, 'BRL', true, '{{}}'::jsonb) \
             ON CONFLICT (provider, environment, provider_price_id) DO NOTHING"
        )))
        .statement()
        .await?;
        Ok(())
    })
    .await
    .expect("seed billing catalog");
}

fn extract_path_and_query_after(haystack: &str, needle: &str) -> Option<String> {
    let start = haystack.find(needle)?;
    let rest = &haystack[start..];
    let raw: String = rest
        .chars()
        .take_while(|c| !c.is_whitespace() && !matches!(c, '"' | '\'' | '<' | '>' | ')'))
        .collect();
    if raw.is_empty() {
        None
    } else {
        Some(raw.replace("&amp;", "&"))
    }
}

fn extract_token_after(haystack: &str, needle: &str) -> Option<String> {
    let start = haystack.find(needle)? + needle.len();
    let rest = &haystack[start..];
    let token: String = rest
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        .collect();
    if token.is_empty() { None } else { Some(token) }
}

fn extract_query_param_from_text(text: &str, key: &str) -> Option<String> {
    let marker = format!("{key}=");
    let start = text.find(&marker)? + marker.len();
    let rest = &text[start..];
    let val: String = rest
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        .collect();
    if val.is_empty() { None } else { Some(val) }
}

fn totp_code_at(secret_b32: &str, at_sec: i64) -> String {
    let secret = totp_rs::Secret::try_from_base32(secret_b32).expect("decode base32 totp secret");
    let totp = totp_rs::Builder::new()
        .with_algorithm(totp_rs::Algorithm::SHA1)
        .with_digits(6)
        .with_secret(secret)
        .with_step_duration(30)
        .with_skew(1)
        .build()
        .expect("build totp");
    totp.generate(u64::try_from(at_sec).expect("non-negative unix time"))
        .to_string()
}

async fn sqlstate_of_query(conn_name: &str, sql: &str) -> Option<String> {
    let conn = db::connection(conn_name).expect("db conn");
    let err = conn
        .query(AssertSqlSafe(sql.to_owned()))
        .scalar::<i64>()
        .await
        .expect_err("expected query error");
    let raw = err.to_string();
    if raw.contains("permission denied") || raw.contains("42501") {
        return Some("42501".to_owned());
    }
    err.downcast_ref::<db::DatabaseError>()
        .and_then(|e| e.as_server_error())
        .and_then(|s| s.code.clone())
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
    if let Ok(v) = serde_json::from_str::<Value>(&body)
        && let Some(id) = v.get("userId").and_then(Value::as_str)
    {
        return id.to_owned();
    }
    String::new()
}

// ---------------------------------------------------------------------------
// Test 1: Unified migrations + RLS + FKs + least-privilege app_user
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_01_unified_migrations_and_rls() {
    let _guard = E2E_LOCK.lock().await;
    let root = workspace_root();
    let kit_cli = kit_cli_bin(&root);
    let target_dir = shared_e2e_target_dir(&root);
    let tmp = tempfile::tempdir().expect("tempdir");
    let app_dir = tmp.path().join("unified-app");

    let created = run_kit_cli_json(
        &kit_cli,
        &[
            "new",
            app_dir.to_str().unwrap(),
            "--name",
            "Unified App",
            "--account-mode",
            "both",
            "--modules",
            "auth,tenancy,billing",
            "--billing-providers",
            "stripe,abacatepay",
            "--mail-driver",
            "log",
            "--kit-path",
            root.to_str().unwrap(),
            "--json",
        ],
    );
    assert_eq!(created["ok"], true);
    let binary = build_generated_app(&app_dir, &target_dir, "unified-app");

    let db_name = "kit_e2e_unified";
    recreate_database(db_name)
        .await
        .expect("recreate kit_e2e_unified");
    bootstrap_db_roles(db_name)
        .await
        .expect("bootstrap roles");

    let migrate_envs = [
        ("BILLING_PII_KEY", BILLING_PII_KEY),
        ("BILLING_PII_HASH_KEY", BILLING_PII_HASH_KEY),
    ];
    run_app_migrate(&binary, &app_dir, db_name, &migrate_envs);
    // Idempotent second run.
    run_app_migrate(&binary, &app_dir, db_name, &migrate_envs);

    let app = db_app(db_name);
    app.scope(async || -> laravel::Result<()> {
        let admin = db::connection("admin")?;

        // 1. Check migrations ledger: zero duplicate names, unified sequence.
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
        assert!(total_migrations >= 10, "expected >=10 unified migrations, got {total_migrations}");
        assert_eq!(
            total_migrations, distinct_migrations,
            "duplicate migration names detected"
        );

        let names = admin
            .query("SELECT migration FROM migrations ORDER BY migration")
            .select()
            .await?
            .into_iter()
            .map(|r| r.try_get::<String>(0).expect("migration name"))
            .collect::<Vec<_>>();
        assert!(
            names.iter().any(|n| n.contains("_000000_")),
            "expected framework 000000 migration, got {names:?}"
        );
        assert!(
            names.iter().any(|n| n.contains("_000001_")),
            "expected auth 000001 migration, got {names:?}"
        );
        assert!(
            names.iter().any(|n| n.contains("_000010_")),
            "expected tenancy 000010 migration, got {names:?}"
        );
        assert!(
            names.iter().any(|n| n.contains("_000020_")),
            "expected billing 000020 migration, got {names:?}"
        );

        // 2. Verify all 5 fk_*_account_id billing->accounts FKs.
        let fk_rows = admin
            .query(
                "SELECT c.conname \
                 FROM pg_constraint c \
                 JOIN pg_class src ON src.oid = c.conrelid \
                 JOIN pg_class dst ON dst.oid = c.confrelid \
                 WHERE c.contype = 'f' \
                   AND (src.relname LIKE 'billing_%' OR src.relname = 'account_entitlements') \
                   AND dst.relname = 'accounts' \
                   AND c.conname LIKE 'fk_%_account_id' \
                 ORDER BY c.conname",
            )
            .select()
            .await?
            .into_iter()
            .map(|r| r.try_get::<String>(0).expect("fk name"))
            .collect::<Vec<_>>();
        assert_eq!(
            fk_rows.len(),
            5,
            "expected 5 billing->accounts FKs, got {fk_rows:?}"
        );

        // 3. Verify ENABLE + FORCE RLS on all 15 tables (6 tenancy/RBAC + 5 billing
        //    [incl. billing_public_leads] + 1 sample `projects` + 2 chat + 1 contact_submissions;
        //    `admin` is not installed here so `kit_email_templates` is absent).
        let rls_tables = admin
            .query(
                "SELECT c.relname, c.relrowsecurity, c.relforcerowsecurity \
                 FROM pg_class c \
                 JOIN pg_namespace n ON n.oid = c.relnamespace \
                 WHERE n.nspname = 'public' \
                   AND c.relkind = 'r' \
                   AND (c.relrowsecurity OR c.relforcerowsecurity) \
                 ORDER BY c.relname",
            )
            .select()
            .await?;
        let mut rls_names = Vec::new();
        for row in rls_tables {
            let name: String = row.try_get(0).expect("table name");
            let enabled: bool = row.try_get(1).expect("relrowsecurity");
            let forced: bool = row.try_get(2).expect("relforcerowsecurity");
            assert!(
                enabled && forced,
                "table {name} must have BOTH ENABLE and FORCE RLS (enabled={enabled}, forced={forced})"
            );
            rls_names.push(name);
        }
        for required in ["billing_public_leads", "contact_submissions"] {
            assert!(
                rls_names.iter().any(|name| name == required),
                "RLS table {required} missing; got {rls_names:?}"
            );
        }
        assert_eq!(
            rls_names.len(),
            15,
            "expected exactly 15 ENABLE+FORCE RLS tables (6 tenancy/RBAC + 5 billing + 1 projects + 2 chat + 1 contact_submissions), got {rls_names:?}"
        );

        // 4. Verify app_user is NOBYPASSRLS, NOINHERIT, DML-only on RLS tables, and 42501 on migrations ledger.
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
        assert_eq!(bad_grants, 0, "app_user must hold DML-only privileges");

        let mig_err = sqlstate_of_query("app", "SELECT count(*) FROM migrations").await;
        assert_eq!(
            mig_err.as_deref(),
            Some("42501"),
            "app_user must get 42501 on migrations ledger, got {mig_err:?}"
        );

        // 5. Unscoped app_user reads 0 rows across all 15 RLS tables.
        let app_conn = db::connection("app")?;
        for table in &rls_names {
            let count = app_conn
                .query(AssertSqlSafe(format!("SELECT count(*) FROM \"{table}\"")))
                .scalar::<i64>()
                .await?
                .unwrap_or(-1);
            assert_eq!(
                count, 0,
                "unscoped app_user must read 0 rows from RLS table {table}, got {count}"
            );
        }

        println!(
            "PROOF unified_migrations_and_rls: pg_port={} migrations={} fks={} rls_tables={} app_user_migrations_sqlstate=42501 unscoped_rows=0",
            pg_port(),
            total_migrations,
            fk_rows.len(),
            rls_names.len()
        );
        Ok(())
    })
    .await
    .expect("test_01 assertions");
}

// ---------------------------------------------------------------------------
// Test 2: Lean internal tool (personal_only, no billing, log mail)
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_02_lean_internal_tool_e2e() {
    let _guard = E2E_LOCK.lock().await;
    let root = workspace_root();
    let kit_cli = kit_cli_bin(&root);
    let target_dir = shared_e2e_target_dir(&root);
    let tmp = tempfile::tempdir().expect("tempdir");
    let app_dir = tmp.path().join("lean-tool");

    let created = run_kit_cli_json(
        &kit_cli,
        &[
            "new",
            app_dir.to_str().unwrap(),
            "--name",
            "Lean Tool",
            "--account-mode",
            "personal",
            "--modules",
            "auth,tenancy",
            "--mail-driver",
            "log",
            "--kit-path",
            root.to_str().unwrap(),
            "--json",
        ],
    );
    assert_eq!(created["ok"], true);
    assert!(!app_dir.join("resources/js/pages/Billing").exists());
    assert!(!app_dir.join("resources/js/pages/Organizations").exists());

    let binary = build_generated_app(&app_dir, &target_dir, "lean-tool");
    let db_name = "kit_e2e_lean";
    recreate_database(db_name)
        .await
        .expect("recreate kit_e2e_lean");
    bootstrap_db_roles(db_name)
        .await
        .expect("bootstrap roles");
    run_app_migrate(&binary, &app_dir, db_name, &[]);

    let app_url = app_db_url(db_name);
    let admin_url = admin_db_url(db_name);
    let mut envs = generate_base_envs(db_name, &admin_url, &app_url);
    envs.push(("MAIL_MAILER", "log"));
    let server = ServerGuard::spawn(&binary, &app_dir, E2E_APP_PORT, &envs).await;

    let client = HttpClient::new(E2E_APP_BASE_URL);
    assert_eq!(client.get("/up").await.status(), StatusCode::OK);
    assert_eq!(client.get("/ready").await.status(), StatusCode::OK);

    // Register & verify personal account + Inertia accountMode prop.
    register_user(&client, "Lean Owner", "lean@example.test", "SuperSecret123!").await;
    let html_resp = client.get_html("/dashboard").await;
    assert_eq!(html_resp.status(), StatusCode::OK);
    let html = html_resp.text().await.expect("dashboard html");
    assert!(
        html.contains("\"accountMode\":\"personal_only\"")
            || html.contains("&quot;accountMode&quot;:&quot;personal_only&quot;"),
        "expected Inertia props to report accountMode=personal_only"
    );

    // POST /organizations must be forbidden in personal_only mode.
    let org_resp = client
        .post_json("/organizations", json!({ "name": "Forbidden Org" }))
        .await;
    assert_eq!(
        org_resp.status(),
        StatusCode::FORBIDDEN,
        "POST /organizations must return 403 in personal_only mode"
    );

    // Billing endpoints must return 404.
    assert_eq!(client.get("/billing").await.status(), StatusCode::NOT_FOUND);
    assert_eq!(
        client
            .post_raw("/webhooks/billing/stripe", &[], b"{}".to_vec())
            .await
            .status(),
        StatusCode::NOT_FOUND
    );

    // Zero billing tables in pg_tables.
    let db_check = db_app(db_name);
    let billing_tables = db_check
        .scope(async || -> laravel::Result<i64> {
            Ok(db::connection("admin")?
                .query(
                    "SELECT count(*) FROM pg_tables \
                     WHERE schemaname = 'public' AND tablename LIKE 'billing_%'",
                )
                .scalar::<i64>()
                .await?
                .unwrap_or(-1))
        })
        .await
        .expect("billing table count");
    assert_eq!(billing_tables, 0, "lean app must have zero billing tables");

    server.stop().await;
    println!(
        "PROOF lean_internal_tool_e2e: up=200 ready=200 account_mode=personal_only org_create=403 billing_get=404 stripe_webhook=404 billing_tables=0"
    );
}

// ---------------------------------------------------------------------------
// Test 3: Full SaaS (auth, magic link, TOTP, passkey, tenancy/RBAC, RLS, dual billing)
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_03_full_saas_e2e() {
    let _guard = E2E_LOCK.lock().await;
    let root = workspace_root();
    let kit_cli = kit_cli_bin(&root);
    let target_dir = shared_e2e_target_dir(&root);
    let tmp = tempfile::tempdir().expect("tempdir");
    let app_dir = tmp.path().join("full-saas");

    let created = run_kit_cli_json(
        &kit_cli,
        &[
            "new",
            app_dir.to_str().unwrap(),
            "--name",
            "Full SaaS",
            "--account-mode",
            "both",
            "--modules",
            "auth,tenancy,billing",
            "--billing-providers",
            "stripe,abacatepay",
            "--mail-driver",
            "smtp",
            "--kit-path",
            root.to_str().unwrap(),
            "--json",
        ],
    );
    assert_eq!(created["ok"], true);
    let binary = build_generated_app(&app_dir, &target_dir, "full-saas");

    let db_name = "kit_e2e_saas";
    recreate_database(db_name)
        .await
        .expect("recreate kit_e2e_saas");
    bootstrap_db_roles(db_name)
        .await
        .expect("bootstrap roles");

    let smtp = SmtpStub::start(E2E_SMTP_PORT).await;
    let stripe_mock = MockApi::start().await;
    let abacate_mock = MockApi::start().await;
    let abacate_api_base = format!("{}/v2", abacate_mock.base_url);
    let smtp_port_str = E2E_SMTP_PORT.to_string();

    let migrate_envs = [
        ("BILLING_PII_KEY", BILLING_PII_KEY),
        ("BILLING_PII_HASH_KEY", BILLING_PII_HASH_KEY),
    ];
    run_app_migrate(&binary, &app_dir, db_name, &migrate_envs);
    seed_billing_catalog(db_name).await;

    let app_url = app_db_url(db_name);
    let admin_url = admin_db_url(db_name);
    let mut envs = generate_base_envs(db_name, &admin_url, &app_url);
    envs.extend_from_slice(&[
        ("MAIL_MAILER", "smtp"),
        ("SMTP_HOST", "127.0.0.1"),
        ("SMTP_PORT", &smtp_port_str),
        ("SMTP_TLS", "none"),
        ("MAIL_FROM_ADDRESS", "noreply@example.test"),
        ("AUTH_PASSKEYS_ENABLED", "true"),
        ("PASSKEY_RP_ID", "localhost"),
        ("PASSKEY_ALLOWED_ORIGINS", E2E_APP_BASE_URL),
        ("PASSKEY_ALLOW_INSECURE_LOCALHOST", "true"),
        ("BILLING_PII_KEY", BILLING_PII_KEY),
        ("BILLING_PII_HASH_KEY", BILLING_PII_HASH_KEY),
        ("STRIPE_API_KEY", STRIPE_API_KEY),
        ("STRIPE_WEBHOOK_SECRET", STRIPE_WEBHOOK_SECRET),
        ("STRIPE_API_BASE_URL", &stripe_mock.base_url),
        ("ABACATEPAY_API_KEY", ABACATE_API_KEY),
        ("ABACATEPAY_WEBHOOK_SECRET", ABACATE_WEBHOOK_SECRET),
        ("ABACATEPAY_WEBHOOK_PUBLIC_KEY", ABACATE_WEBHOOK_PUBLIC_KEY),
        ("ABACATEPAY_API_BASE_URL", &abacate_api_base),
    ]);

    let server = ServerGuard::spawn(&binary, &app_dir, E2E_APP_PORT, &envs).await;

    let alice = HttpClient::new(E2E_APP_BASE_URL);
    assert_eq!(alice.get("/up").await.status(), StatusCode::OK);
    assert_eq!(alice.get("/ready").await.status(), StatusCode::OK);

    // 1. Register Alice -> login -> logout -> re-login -> session list + revoke.
    let password = "CorrectHorseBattery99!";
    let alice_email = "alice@example.test";
    register_user(&alice, "Alice Owner", alice_email, password).await;
    assert!(alice.post_empty("/logout").await.status().is_success() || alice.post_empty("/logout").await.status().is_redirection());

    let login = alice
        .post_json("/login", json!({ "email": alice_email, "password": password }))
        .await;
    assert_eq!(login.status(), StatusCode::OK, "alice login");

    // Second browser session to revoke.
    let alice_other = HttpClient::new(E2E_APP_BASE_URL);
    assert_eq!(
        alice_other
            .post_json("/login", json!({ "email": alice_email, "password": password }))
            .await
            .status(),
        StatusCode::OK
    );
    let sessions_resp = alice.get("/user/sessions").await;
    assert_eq!(sessions_resp.status(), StatusCode::OK);
    let sessions: Vec<Value> = sessions_resp.json().await.expect("sessions json");
    assert!(sessions.len() >= 2, "expected >=2 sessions, got {}", sessions.len());
    let revoke_id = sessions
        .iter()
        .find(|s| !s.get("current").and_then(Value::as_bool).unwrap_or(false))
        .and_then(|s| s.get("id").and_then(Value::as_str))
        .expect("non-current session id")
        .to_owned();
    let revoke_resp = alice.delete(&format!("/user/sessions/{revoke_id}")).await;
    assert!(
        revoke_resp.status().is_success(),
        "revoke session failed: {}",
        revoke_resp.status()
    );

    // 2. Magic link via SMTP stub (11027) -> GET anti-prefetch -> POST single-use -> replay 403.
    smtp.clear();
    let magic_client = HttpClient::new(E2E_APP_BASE_URL);
    let req_magic = magic_client
        .post_json("/auth/magic-link", json!({ "email": alice_email }))
        .await;
    assert!(req_magic.status().is_success(), "request magic link");
    let msgs = smtp.wait_for_messages(1).await;
    let decoded_magic = decode_quoted_printable(&msgs[0]);
    let magic_path = extract_path_and_query_after(&decoded_magic, "/auth/magic/")
        .expect("extract signed magic link URL from SMTP email");

    // GET anti-prefetch must make 0 writes (consumed_at IS NULL).
    let get_magic = magic_client.get_html(&magic_path).await;
    assert_eq!(get_magic.status(), StatusCode::OK, "GET magic link: {magic_path}");
    let magic_html = get_magic.text().await.expect("magic html");
    let magic_csrf = extract_csrf_input(&magic_html).expect("csrf hidden input on magic link");

    let db_check = db_app(db_name);
    let consumed_before = db_check
        .scope(async || -> laravel::Result<i64> {
            Ok(db::connection("admin")?
                .query("SELECT count(*) FROM magic_link_tokens WHERE used_at IS NOT NULL")
                .scalar::<i64>()
                .await?
                .unwrap_or(-1))
        })
        .await
        .expect("check magic consumed_at");
    assert_eq!(consumed_before, 0, "GET magic link must not consume token");

    let post_magic = magic_client
        .post_form(&magic_path, &[("_token", &magic_csrf)])
        .await;
    assert!(
        post_magic.status().is_success() || post_magic.status().is_redirection(),
        "POST magic link consume failed: {}",
        post_magic.status()
    );
    let replay_magic = magic_client
        .post_form(&magic_path, &[("_token", &magic_csrf)])
        .await;
    assert_eq!(
        replay_magic.status(),
        StatusCode::FORBIDDEN,
        "replayed magic link must return 403"
    );

    // 3. TOTP MFA enable -> confirm -> challenge login -> disable.
    let enable = alice
        .post_empty("/user/two-factor-authentication")
        .await;
    assert_eq!(enable.status(), StatusCode::OK, "enable totp");
    let enable_json: Value = enable.json().await.expect("totp setup json");
    let totp_secret = enable_json["secret"].as_str().expect("totp secret");
    let t_now = now_sec();
    // Use the previous 30s step (within skew=1) for confirmation so the
    // immediate challenge login uses a distinct step and satisfies anti-replay.
    let totp_code = totp_code_at(totp_secret, t_now - 30);
    let confirm = alice
        .post_json(
            "/user/confirmed-two-factor-authentication",
            json!({ "code": totp_code }),
        )
        .await;
    assert_eq!(confirm.status(), StatusCode::OK, "confirm totp");

    let mfa_client = HttpClient::new(E2E_APP_BASE_URL);
    let mfa_login = mfa_client
        .post_json("/login", json!({ "email": alice_email, "password": password }))
        .await;
    assert_eq!(mfa_login.status(), StatusCode::OK, "mfa step 1 login");
    let mfa_login_json: Value = mfa_login.json().await.expect("mfa login json");
    assert_eq!(mfa_login_json["mfaRequired"], true, "login must require 2FA");
    let mfa_verify = mfa_client
        .post_json(
            "/two-factor-challenge",
            json!({ "code": totp_code_at(totp_secret, t_now) }),
        )
        .await;
    assert_eq!(mfa_verify.status(), StatusCode::OK, "mfa challenge verify");
    assert_eq!(
        alice.delete("/user/two-factor-authentication").await.status(),
        StatusCode::OK,
        "disable totp"
    );

    // 4. Passkey ES256 register + authenticate.
    let authn = TestPasskeyAuthenticator::new(42, "localhost");
    let pk_opts_resp = alice.post_empty("/user/passkeys/options").await;
    assert_eq!(pk_opts_resp.status(), StatusCode::OK, "passkey reg options");
    let pk_opts: Value = pk_opts_resp.json().await.expect("pk reg options json");
    let pk_challenge = pk_opts["challenge"].as_str().expect("pk challenge");
    let reg_cred = authn.registration_credential(pk_challenge, E2E_APP_BASE_URL, 0);
    let pk_store = alice
        .post_json(
            "/user/passkeys",
            json!({ "name": "E2E Passkey", "credential": reg_cred }),
        )
        .await;
    assert_eq!(pk_store.status(), StatusCode::CREATED, "store passkey");

    let pk_login_client = HttpClient::new(E2E_APP_BASE_URL);
    let pk_login_opts = pk_login_client
        .post_empty("/passkeys/login/options")
        .await;
    assert_eq!(pk_login_opts.status(), StatusCode::OK, "passkey login options");
    let pk_login_opts_json: Value = pk_login_opts.json().await.expect("pk login options json");
    let login_challenge = pk_login_opts_json["challenge"]
        .as_str()
        .expect("login challenge");
    let assertion = authn.assertion_credential(login_challenge, E2E_APP_BASE_URL, 1, None);
    let pk_auth = pk_login_client
        .post_json("/passkeys/login", assertion)
        .await;
    assert_eq!(pk_auth.status(), StatusCode::OK, "passkey login");

    // 5. Org creation -> invitation via SMTP stub -> Bob accepts as member -> RBAC enforcement.
    let org_a_resp = alice
        .post_json("/organizations", json!({ "name": "Tenant Alpha" }))
        .await;
    assert_eq!(org_a_resp.status(), StatusCode::CREATED, "create org alpha");
    let org_a_json: Value = org_a_resp.json().await.expect("org alpha json");
    let tenant_a = org_a_json["account"]["id"].as_str().expect("tenant A id").to_owned();

    smtp.clear();
    let invite_resp = alice
        .post_json(
            "/organizations/invitations",
            json!({ "email": "bob@example.test", "role": "member" }),
        )
        .await;
    assert_eq!(invite_resp.status(), StatusCode::CREATED, "invite bob");
    let invite_msgs = smtp.wait_for_messages(1).await;
    let decoded_invite = decode_quoted_printable(&invite_msgs[0]);
    let invite_token = extract_query_param_from_text(&decoded_invite, "token")
        .or_else(|| extract_token_after(&decoded_invite, "/invitations/accept/"))
        .expect("extract invitation token from SMTP email");

    let bob = HttpClient::new(E2E_APP_BASE_URL);
    register_user(&bob, "Bob Member", "bob@example.test", password).await;
    let accept_resp = bob
        .post_json(
            "/invitations/accept",
            json!({ "account_id": tenant_a, "token": invite_token }),
        )
        .await;
    assert_eq!(accept_resp.status(), StatusCode::OK, "bob accept invitation");
    assert_eq!(
        bob.post_json("/account/switch", json!({ "accountId": tenant_a }))
            .await
            .status(),
        StatusCode::OK,
        "bob switch to tenant A"
    );

    // Bob (member) is forbidden on owner/admin actions.
    assert_eq!(
        bob.put_json("/organizations/settings", json!({ "name": "Hacked" }))
            .await
            .status(),
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        bob.post_json(
            "/organizations/invitations",
            json!({ "email": "eve@example.test", "role": "member" }),
        )
        .await
        .status(),
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        bob.post_json(
            "/billing/checkout",
            json!({
                "provider": "stripe",
                "plan_key": "pro",
                "provider_price_id": "price_e2e_pro_monthly",
                "interval": "monthly",
                "amount_minor": 4900,
                "currency": "USD",
                "payment_method": "card",
                "success_url": "http://127.0.0.1:18015/billing?ok=1",
                "cancel_url": "http://127.0.0.1:18015/billing?ok=0",
                "payer": { "email": "bob@example.test" }
            }),
        )
        .await
        .status(),
        StatusCode::FORBIDDEN
    );

    // Alice (owner) IS allowed on org settings & billing checkout.
    assert_eq!(
        alice
            .put_json("/organizations/settings", json!({ "name": "Tenant Alpha Updated" }))
            .await
            .status(),
        StatusCode::OK
    );

    // Configure Stripe & AbacatePay mocks for checkout.
    stripe_mock.set(
        "POST",
        "/v1/customers",
        json!({ "id": "cus_e2e_alpha", "email": alice_email }),
    );
    stripe_mock.set(
        "POST",
        "/v1/checkout/sessions",
        json!({
            "id": "cs_e2e_alpha_1",
            "url": "https://checkout.stripe.test/cs_e2e_alpha_1",
            "customer": "cus_e2e_alpha",
            "status": "open"
        }),
    );
    stripe_mock.set(
        "GET",
        "/v1/checkout/sessions/cs_e2e_alpha_1",
        json!({
            "id": "cs_e2e_alpha_1",
            "status": "complete",
            "payment_status": "paid",
            "customer": "cus_e2e_alpha",
            "subscription": "sub_e2e_alpha_1",
            "amount_total": 4900,
            "currency": "usd",
            "metadata": { "account_id": tenant_a, "plan_key": "pro" }
        }),
    );
    stripe_mock.set(
        "GET",
        "/v1/subscriptions/sub_e2e_alpha_1",
        json!({
            "id": "sub_e2e_alpha_1",
            "customer": "cus_e2e_alpha",
            "status": "active",
            "current_period_start": now_sec(),
            "current_period_end": now_sec() + 2_592_000,
            "cancel_at_period_end": false,
            "metadata": { "account_id": tenant_a, "plan_key": "pro" },
            "items": {
                "data": [{
                    "price": {
                        "id": "price_e2e_pro_monthly",
                        "unit_amount": 4900,
                        "currency": "usd",
                        "recurring": { "interval": "month" }
                    }
                }]
            }
        }),
    );
    abacate_mock.set(
        "POST",
        "/v2/customers/create",
        json!({ "data": { "id": "cus_ab_alpha" }, "success": true, "error": null }),
    );
    abacate_mock.set(
        "POST",
        "/v2/checkouts/create",
        json!({
            "data": {
                "id": "chk_ab_alpha_1",
                "url": "https://abacate.test/chk_ab_alpha_1",
                "status": "PENDING",
                "amount": 1990
            },
            "success": true,
            "error": null
        }),
    );

    stripe_mock.set(
        "POST",
        "/v1/billing_portal/sessions",
        json!({
            "id": "bps_e2e_1",
            "url": "https://billing.stripe.test/session/bps_e2e_1"
        }),
    );

    // Before checkout creates a billing_customers row, /billing/portal returns 404 without hitting Stripe.
    assert_eq!(
        alice
            .post_json(
                "/billing/portal",
                json!({
                    "provider": "stripe",
                    "returnUrl": "http://127.0.0.1:18015/billing"
                }),
            )
            .await
            .status(),
        StatusCode::NOT_FOUND,
        "portal before checkout must return 404"
    );
    assert_eq!(
        stripe_mock
            .requests()
            .iter()
            .filter(|r| r.path == "/v1/billing_portal/sessions")
            .count(),
        0,
        "portal before checkout must not call Stripe"
    );

    let stripe_co = alice
        .post_json(
            "/billing/checkout",
            json!({
                "provider": "stripe",
                "plan_key": "pro",
                "provider_price_id": "price_e2e_pro_monthly",
                "interval": "monthly",
                "amount_minor": 4900,
                "currency": "USD",
                "payment_method": "card",
                "success_url": "http://127.0.0.1:18015/billing?ok=1",
                "cancel_url": "http://127.0.0.1:18015/billing?ok=0",
                "payer": { "email": alice_email }
            }),
        )
        .await;
    assert_eq!(stripe_co.status(), StatusCode::OK, "alice stripe checkout");

    // Immediately after checkout, billing_customers holds a pending_customer:* placeholder;
    // /billing/portal must still return 404 without calling Stripe until webhook reconciliation.
    assert_eq!(
        alice
            .post_json(
                "/billing/portal",
                json!({
                    "provider": "stripe",
                    "returnUrl": "http://127.0.0.1:18015/billing"
                }),
            )
            .await
            .status(),
        StatusCode::NOT_FOUND,
        "portal while customer is pending_customer:* must return 404"
    );
    assert_eq!(
        stripe_mock
            .requests()
            .iter()
            .filter(|r| r.path == "/v1/billing_portal/sessions")
            .count(),
        0,
        "portal while customer is pending_customer:* must not call Stripe"
    );

    // 6. Fail-closed webhooks + reconcile + dedup (Stripe & AbacatePay new-id redelivery) + cancel/refund.
    let ts = now_sec();
    let stripe_paid_body = stripe_event(
        "evt_e2e_stripe_paid_1",
        "customer.subscription.created",
        false,
        ts,
        &json!({
            "id": "sub_e2e_alpha_1",
            "customer": "cus_e2e_alpha",
            "status": "active",
            "metadata": { "account_id": tenant_a, "plan_key": "pro" }
        }),
    );
    // Missing & bad sig -> 401
    assert_eq!(
        alice
            .post_raw("/webhooks/billing/stripe", &[], stripe_paid_body.clone())
            .await
            .status(),
        StatusCode::UNAUTHORIZED
    );
    let bad_stripe_sig = stripe_sig_header("wrong_secret", ts, &stripe_paid_body);
    assert_eq!(
        alice
            .post_raw(
                "/webhooks/billing/stripe",
                &[("stripe-signature", &bad_stripe_sig)],
                stripe_paid_body.clone(),
            )
            .await
            .status(),
        StatusCode::UNAUTHORIZED
    );
    let events_after_bad = db_check
        .scope(async || -> laravel::Result<i64> {
            Ok(db::connection("admin")?
                .query("SELECT count(*) FROM billing_webhook_events")
                .scalar::<i64>()
                .await?
                .unwrap_or(-1))
        })
        .await
        .expect("count webhook events");
    assert_eq!(events_after_bad, 0, "invalid webhook must insert 0 rows");

    let good_stripe_sig = stripe_sig_header(STRIPE_WEBHOOK_SECRET, ts, &stripe_paid_body);
    let s1_resp = alice
        .post_raw(
            "/webhooks/billing/stripe",
            &[("stripe-signature", &good_stripe_sig)],
            stripe_paid_body.clone(),
        )
        .await;
    let s1_status = s1_resp.status();
    let s1_text = s1_resp.text().await.unwrap_or_default();
    assert_eq!(s1_status, StatusCode::OK, "stripe webhook 1 failed: {s1_text}");
    let s1: Value = serde_json::from_str(&s1_text).expect("stripe webhook 1 json");
    assert_eq!(s1["duplicate"], false, "stripe webhook 1 body: {s1_text}");

    let s2_resp = alice
        .post_raw(
            "/webhooks/billing/stripe",
            &[("stripe-signature", &good_stripe_sig)],
            stripe_paid_body,
        )
        .await;
    let s2_status = s2_resp.status();
    let s2_text = s2_resp.text().await.unwrap_or_default();
    assert_eq!(s2_status, StatusCode::OK, "stripe webhook dup failed: {s2_text}");
    let s2: Value = serde_json::from_str(&s2_text).expect("stripe webhook dup json");
    assert_eq!(s2["duplicate"], true, "stripe webhook dup body: {s2_text}");

    let ent_after_stripe: Value = alice
        .get("/billing/entitlements")
        .await
        .json()
        .await
        .expect("entitlements json");
    assert!(
        !ent_after_stripe["entitlements"]
            .as_array()
            .expect("entitlements array")
            .is_empty(),
        "stripe webhook must grant entitlement"
    );

    // Portal session after webhook reconciliation derives cus_e2e_alpha server-side.
    let portal_resp = alice
        .post_json(
            "/billing/portal",
            json!({
                "provider": "stripe",
                "returnUrl": "http://127.0.0.1:18015/billing"
            }),
        )
        .await;
    let portal_status = portal_resp.status();
    let portal_text = portal_resp.text().await.unwrap_or_default();
    assert_eq!(
        portal_status,
        StatusCode::OK,
        "portal session with server-derived customer failed: {portal_text}"
    );
    let portal_json: Value = serde_json::from_str(&portal_text).expect("portal json");
    assert_eq!(
        portal_json["url"],
        "https://billing.stripe.test/session/bps_e2e_1"
    );
    let portal_calls: Vec<_> = stripe_mock
        .requests()
        .into_iter()
        .filter(|r| r.method == "POST" && r.path == "/v1/billing_portal/sessions")
        .collect();
    assert_eq!(portal_calls.len(), 1, "expected 1 Stripe portal call");
    assert!(
        portal_calls[0].body.contains("customer=cus_e2e_alpha"),
        "expected server-derived customer=cus_e2e_alpha, got: {}",
        portal_calls[0].body
    );

    // Mismatched client-supplied provider_customer_id returns 404 without calling Stripe.
    assert_eq!(
        alice
            .post_json(
                "/billing/portal",
                json!({
                    "provider": "stripe",
                    "provider_customer_id": "cus_other_tenant",
                    "return_url": "http://127.0.0.1:18015/billing"
                }),
            )
            .await
            .status(),
        StatusCode::NOT_FOUND,
        "mismatched provider_customer_id must return 404"
    );
    assert_eq!(
        stripe_mock
            .requests()
            .iter()
            .filter(|r| r.path == "/v1/billing_portal/sessions")
            .count(),
        1,
        "mismatched provider_customer_id must not call Stripe"
    );

    // Tenant B / Carol for cross-tenant RLS + AbacatePay flow.
    let carol = HttpClient::new(E2E_APP_BASE_URL);
    register_user(&carol, "Carol Owner", "carol@example.test", password).await;
    let org_b_resp = carol
        .post_json("/organizations", json!({ "name": "Tenant Beta" }))
        .await;
    assert_eq!(org_b_resp.status(), StatusCode::CREATED);
    let org_b_json: Value = org_b_resp.json().await.expect("org beta json");
    let tenant_b = org_b_json["account"]["id"].as_str().expect("tenant B id").to_owned();

    // Carol cannot access Tenant A via x-account-id header.
    assert_eq!(
        carol
            .request(
                reqwest::Method::GET,
                "/billing/entitlements",
                &[("x-account-id", &tenant_a)],
                None,
                false,
            )
            .await
            .status(),
        StatusCode::FORBIDDEN
    );

    // AbacatePay checkout + webhooks (fail-closed, valid, brand-new id redelivery, refund revoke).
    abacate_mock.set(
        "POST",
        "/v2/customers/create",
        json!({ "data": { "id": "cus_ab_beta" }, "success": true, "error": null }),
    );
    abacate_mock.set(
        "POST",
        "/v2/checkouts/create",
        json!({
            "data": {
                "id": "chk_ab_beta_1",
                "url": "https://abacate.test/chk_ab_beta_1",
                "status": "PENDING",
                "amount": 1990
            },
            "success": true,
            "error": null
        }),
    );
    let ab_co = carol
        .post_json(
            "/billing/checkout",
            json!({
                "provider": "abacate_pay",
                "plan_key": "pro",
                "provider_price_id": "prod_e2e_pro_pix",
                "interval": "one_time",
                "amount_minor": 1990,
                "currency": "BRL",
                "payment_method": "pix_manual",
                "success_url": "http://127.0.0.1:18015/billing?ok=1",
                "cancel_url": "http://127.0.0.1:18015/billing?ok=0",
                "payer": {
                    "email": "carol@example.test",
                    "name": "Carol Beta",
                    "tax_id": "123.456.789-01",
                    "tax_id_type": "br_cpf",
                    "phone": "+5511999998888",
                    "country": "BR"
                }
            }),
        )
        .await;
    let ab_co_status = ab_co.status();
    let ab_co_text = ab_co.text().await.unwrap_or_default();
    assert_eq!(
        ab_co_status,
        StatusCode::OK,
        "carol abacate checkout failed: {ab_co_text} | requests={:?}",
        abacate_mock.requests()
    );

    let ab_data = json!({
        "id": "chk_ab_beta_1",
        "status": "PAID",
        "amount": 1990,
        "currency": "BRL",
        "customerId": "cus_ab_beta",
        "metadata": { "account_id": tenant_b },
        "paidAt": rfc3339(ts),
        "updatedAt": rfc3339(ts),
    });
    abacate_mock.set(
        "GET",
        "/v2/checkouts/get?id=chk_ab_beta_1",
        json!({ "data": ab_data, "success": true, "error": null }),
    );
    let ab_body_1 = abacate_event(Some("log_e2e_001"), "checkout.paid", true, &ab_data);
    // Missing/bad sig -> 401
    assert_eq!(
        carol
            .post_raw("/webhooks/billing/abacate-pay", &[], ab_body_1.clone())
            .await
            .status(),
        StatusCode::UNAUTHORIZED
    );
    let ab_sig_1 = abacate_signature(ABACATE_WEBHOOK_PUBLIC_KEY, &ab_body_1);
    let a1_resp = carol
        .post_raw(
            "/webhooks/billing/abacate-pay",
            &[
                ("x-webhook-secret", ABACATE_WEBHOOK_SECRET),
                ("x-webhook-signature", &ab_sig_1),
            ],
            ab_body_1,
        )
        .await;
    let a1_status = a1_resp.status();
    let a1_text = a1_resp.text().await.unwrap_or_default();
    assert_eq!(a1_status, StatusCode::OK, "abacate webhook 1 failed: {a1_text}");
    let a1: Value = serde_json::from_str(&a1_text).expect("abacate webhook 1 json");
    assert_eq!(a1["duplicate"], false, "abacate webhook 1 body: {a1_text}");

    // Brand-new id redelivery MUST still deduplicate!
    let ab_body_2 = abacate_event(Some("log_e2e_002"), "checkout.paid", true, &ab_data);
    let ab_sig_2 = abacate_signature(ABACATE_WEBHOOK_PUBLIC_KEY, &ab_body_2);
    let a2_resp = carol
        .post_raw(
            "/webhooks/billing/abacate-pay",
            &[
                ("x-webhook-secret", ABACATE_WEBHOOK_SECRET),
                ("x-webhook-signature", &ab_sig_2),
            ],
            ab_body_2,
        )
        .await;
    let a2_status = a2_resp.status();
    let a2_text = a2_resp.text().await.unwrap_or_default();
    assert_eq!(a2_status, StatusCode::OK, "abacate redelivery failed: {a2_text}");
    let a2: Value = serde_json::from_str(&a2_text).expect("abacate redelivery json");
    assert_eq!(
        a2["duplicate"], true,
        "AbacatePay redelivery with new id must deduplicate: {a2_text}"
    );

    let ent_carol_paid: Value = carol
        .get("/billing/entitlements")
        .await
        .json()
        .await
        .expect("carol entitlements");
    assert!(
        !ent_carol_paid["entitlements"]
            .as_array()
            .expect("entitlements array")
            .is_empty(),
        "abacate webhook must grant entitlement to tenant B"
    );

    // Refund webhook revokes Carol's entitlement.
    let ab_refund_data = json!({
        "id": "chk_ab_beta_1",
        "status": "REFUNDED",
        "amount": 1990,
        "currency": "BRL",
        "customerId": "cus_ab_beta",
        "metadata": { "account_id": tenant_b },
        "refundedAt": rfc3339(ts + 5),
        "updatedAt": rfc3339(ts + 5),
    });
    abacate_mock.set(
        "GET",
        "/v2/checkouts/get?id=chk_ab_beta_1",
        json!({ "data": ab_refund_data, "success": true, "error": null }),
    );
    let ab_refund = abacate_event(
        Some("log_e2e_003"),
        "checkout.refunded",
        true,
        &ab_refund_data,
    );
    let ab_sig_ref = abacate_signature(ABACATE_WEBHOOK_PUBLIC_KEY, &ab_refund);
    let refund_resp = carol
        .post_raw(
            "/webhooks/billing/abacate-pay",
            &[
                ("x-webhook-secret", ABACATE_WEBHOOK_SECRET),
                ("x-webhook-signature", &ab_sig_ref),
            ],
            ab_refund,
        )
        .await;
    assert_eq!(refund_resp.status(), StatusCode::OK);
    let ent_carol_after: Value = carol
        .get("/billing/entitlements")
        .await
        .json()
        .await
        .expect("carol entitlements after refund");
    assert!(
        ent_carol_after["entitlements"]
            .as_array()
            .expect("entitlements array")
            .is_empty(),
        "refund webhook must revoke entitlement"
    );

    // 7. Cross-tenant RLS isolation across ALL 15 RLS tables under app_user.
    type RlsTableList = Vec<(String, String)>;
    let tenant_a_uuid = Uuid::parse_str(&tenant_a).expect("tenant A uuid");
    let tenant_b_uuid = Uuid::parse_str(&tenant_b).expect("tenant B uuid");
    let (rls_tables, tenant_b_role_ids) = db_check
        .scope(async || -> laravel::Result<(RlsTableList, Vec<Uuid>)> {
            let admin = db::connection("admin")?;
            // Seed 1 row in each platform/public table so unscoped app_user 0-row checks are non-vacuous.
            let seed_lead_id = Uuid::now_v7();
            let seed_lead_hash = sha256_hex(format!("e2e-lead-{seed_lead_id}").as_bytes());
            admin
                .query(AssertSqlSafe(format!(
                    "INSERT INTO billing_public_leads (
                        id, email, name, plan_code, currency, amount_minor,
                        pricing_mode, status, download_token_hash
                    ) VALUES (
                        '{seed_lead_id}'::uuid, 'e2e-lead@example.test', 'E2E Lead',
                        'ebook', 'USD', 0, 'pay_what_you_want', 'granted', '{seed_lead_hash}'
                    )"
                )))
                .statement()
                .await?;
            let seed_contact_id = Uuid::now_v7();
            let seed_contact_ip_hash = sha256_hex(format!("e2e-contact-{seed_contact_id}").as_bytes());
            admin
                .query(AssertSqlSafe(format!(
                    "INSERT INTO contact_submissions (
                        id, name, email, subject, message, ip_hash, status
                    ) VALUES (
                        '{seed_contact_id}'::uuid, 'E2E Contact', 'e2e-contact@example.test',
                        'RLS Isolation Check', 'Seeded contact submission for fail-closed RLS check.',
                        '{seed_contact_ip_hash}', 'new'
                    )"
                )))
                .statement()
                .await?;

            let tables = admin
                .query(
                    "SELECT c.relname FROM pg_class c \
                     JOIN pg_namespace n ON n.oid = c.relnamespace \
                     WHERE n.nspname = 'public' AND c.relkind = 'r' \
                       AND c.relrowsecurity AND c.relforcerowsecurity \
                     ORDER BY c.relname",
                )
                .select()
                .await?
                .into_iter()
                .map(|r| r.try_get::<String>(0).expect("relname"))
                .collect::<Vec<_>>();
            let mut out = Vec::new();
            for t in tables {
                let col = if t == "accounts" {
                    "id".to_owned()
                } else {
                    admin
                        .query(AssertSqlSafe(format!(
                            "SELECT column_name FROM information_schema.columns \
                             WHERE table_schema = 'public' AND table_name = '{t}' \
                               AND column_name IN ('account_id', 'team_id') LIMIT 1"
                        )))
                        .scalar::<String>()
                        .await?
                        .unwrap_or_default()
                };
                out.push((t, col));
            }
            let roles_col = out
                .iter()
                .find(|(t, _)| t == "roles")
                .map(|(_, c)| c.as_str())
                .filter(|c| !c.is_empty())
                .unwrap_or("account_id");
            let b_roles = admin
                .query(AssertSqlSafe(format!(
                    "SELECT id FROM roles WHERE \"{roles_col}\" = '{tenant_b_uuid}'"
                )))
                .select()
                .await?
                .into_iter()
                .map(|r| r.try_get::<Uuid>(0).expect("role id"))
                .collect::<Vec<_>>();
            Ok((out, b_roles))
        })
        .await
        .expect("list RLS tables");
    assert_eq!(rls_tables.len(), 15, "expected 15 RLS tables: {rls_tables:?}");

    let app_user_db = db_app_as_app_user(db_name);
    let rls_table_count = app_user_db
        .scope(async || -> laravel::Result<usize> {
            for (table, col) in &rls_tables {
                let saw_other = db::transaction(async |tx| {
                    tx.query(AssertSqlSafe(format!(
                        "SELECT set_config('app.current_account_id', '{tenant_a_uuid}', true)"
                    )))
                    .statement()
                    .await?;
                    if table == "role_has_permissions" {
                        let mut leaked = 0_i64;
                        for rid in &tenant_b_role_ids {
                            leaked += tx
                                .query(AssertSqlSafe(format!(
                                    "SELECT count(*) FROM \"role_has_permissions\" WHERE role_id = '{rid}'"
                                )))
                                .scalar::<i64>()
                                .await?
                                .unwrap_or(0);
                        }
                        Ok(Some(leaked))
                    } else if col.is_empty() {
                        tx.query(AssertSqlSafe(format!(
                            "SELECT count(*) FROM \"{table}\""
                        )))
                        .scalar::<i64>()
                        .await
                    } else {
                        tx.query(AssertSqlSafe(format!(
                            "SELECT count(*) FROM \"{table}\" WHERE \"{col}\" = '{tenant_b_uuid}'"
                        )))
                        .scalar::<i64>()
                        .await
                    }
                })
                .await?
                .unwrap_or(-1);
                assert_eq!(
                    saw_other, 0,
                    "tenant A must see 0 rows belonging to tenant B in {table} (col={col})"
                );
            }
            Ok(rls_tables.len())
        })
        .await
        .expect("cross-tenant RLS check");

    server.stop().await;
    stripe_mock.stop().await;
    abacate_mock.stop().await;
    drop(smtp);

    println!(
        "PROOF full_saas_e2e: auth=ok magic_link_smtp=ok totp=ok passkey_es256=ok rbac_403=ok rls_tables={} stripe_dedup=true abacate_new_id_dedup=true refund_revoke=ok portal=ok",
        rls_table_count
    );
}

// ---------------------------------------------------------------------------
// Test 4: Customized lean app + `kit-cli add billing` byte-identical + export_types
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_04_customized_lean_add_billing_e2e() {
    let _guard = E2E_LOCK.lock().await;
    let root = workspace_root();
    let kit_cli = kit_cli_bin(&root);
    let target_dir = shared_e2e_target_dir(&root);
    let tmp = tempfile::tempdir().expect("tempdir");
    let app_dir = tmp.path().join("custom-lean");

    let created = run_kit_cli_json(
        &kit_cli,
        &[
            "new",
            app_dir.to_str().unwrap(),
            "--name",
            "Custom App",
            "--account-mode",
            "both",
            "--modules",
            "auth,tenancy",
            "--mail-driver",
            "log",
            "--kit-path",
            root.to_str().unwrap(),
            "--json",
        ],
    );
    assert_eq!(created["ok"], true);

    let custom_files: &[(&str, &str)] = &[
        ("src/app.rs", "\n// E2E_CUSTOM: src/app.rs\n"),
        ("src/modules/mod.rs", "\n// E2E_CUSTOM: src/modules/mod.rs\n"),
        ("src/modules/product.rs", "\n// E2E_CUSTOM: src/modules/product.rs\n"),
        ("src/policies/mod.rs", "\n// E2E_CUSTOM: src/policies/mod.rs\n"),
        ("resources/css/app.css", "\n/* E2E_CUSTOM: resources/css/app.css */\n"),
        ("resources/js/lib/i18n.ts", "\n// E2E_CUSTOM: resources/js/lib/i18n.ts\n"),
    ];

    let mut before = Vec::new();
    for (rel, marker) in custom_files {
        let path = app_dir.join(rel);
        let mut content = fs::read_to_string(&path).expect("read customizable file");
        content.push_str(marker);
        let bytes = content.into_bytes();
        fs::write(&path, &bytes).expect("write customized file");
        before.push((*rel, bytes.clone(), sha256_hex(&bytes)));
    }

    let added = run_kit_cli_json(
        &kit_cli,
        &[
            "add",
            "billing",
            "--app",
            app_dir.to_str().unwrap(),
            "--billing-providers",
            "stripe,abacatepay",
            "--json",
        ],
    );
    assert_eq!(added["ok"], true);

    for (rel, expected_bytes, expected_sha) in &before {
        let actual_bytes = fs::read(app_dir.join(rel)).expect("read file after add");
        let actual_sha = sha256_hex(&actual_bytes);
        assert_eq!(
            &actual_bytes, expected_bytes,
            "CUSTOM_FILES_BYTE_IDENTICAL failed for {rel}"
        );
        assert_eq!(&actual_sha, expected_sha, "SHA-256 mismatch for {rel}");
    }

    let status = run_kit_cli_json(
        &kit_cli,
        &["status", "--app", app_dir.to_str().unwrap(), "--json"],
    );
    assert_eq!(status["managedFilesClean"], true);

    let start = Instant::now();
    let check_out = run_app_cargo(&app_dir, &target_dir, &["check", "--all-targets"], Some("-D warnings"));
    assert!(
        check_out.status.success(),
        "cargo check failed ({:.2}s)\nstderr:\n{}",
        start.elapsed().as_secs_f64(),
        String::from_utf8_lossy(&check_out.stderr)
    );

    let export_out = run_app_cargo(&app_dir, &target_dir, &["run", "--bin", "export_types"], Some("-D warnings"));
    assert!(
        export_out.status.success(),
        "export_types failed\nstderr:\n{}",
        String::from_utf8_lossy(&export_out.stderr)
    );

    let billing_ts = app_dir.join("resources/js/types/billing.ts");
    assert!(billing_ts.exists(), "expected {} to be exported", billing_ts.display());
    let billing_ts_content = fs::read_to_string(&billing_ts).expect("read billing.ts");
    assert!(
        billing_ts_content.contains("Billing"),
        "expected billing DTOs in billing.ts"
    );

    println!(
        "PROOF customized_lean_add_billing_e2e: CUSTOM_FILES_BYTE_IDENTICAL={} managed_clean=true check_warnings_denied=ok export_types=billing.ts",
        before.len()
    );
}
