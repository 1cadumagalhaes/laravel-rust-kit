//! Real PostgreSQL 17 integration suite for `kit-admin`.
//!
//! Requires PostgreSQL on `127.0.0.1:${KIT_PG_PORT:-55472}` with superuser
//! credentials `postgres:postgres`. The suite bootstraps two databases
//! (`kit_admin_test` with the full phase 1 schema, `kit_admin_standalone_test`
//! with only the `kit-flags` + `kit-admin` schema) plus the dual roles
//! `migrator_admin` (`BYPASSRLS`) and `app_user` (`NOBYPASSRLS`), runs every
//! migration as `migrator_admin`, and executes all runtime traffic as
//! `app_user`.

#![allow(clippy::too_many_lines)]

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use kit_admin::audit::PostgresAuditHook;
use kit_admin::authz::{PERM_JOBS_MANAGE, PERM_LEADS_EXPORT, PERM_LEADS_READ};
use kit_admin::db::{platform_admin_guc_is_set, with_platform_admin_tx};
use kit_admin::dto::{
    AccountsFilter, AdminAccountsPageProps, AdminAuditPageProps, AdminBillingPageProps,
    AdminDashboardPageProps, AdminFlagsPageProps, AdminJobsPageProps, AdminLeadsPageProps,
    AdminUserDetailPageProps, AdminUsersPageProps, AuditFilter, BillingFilter, JobsFilter,
    LeadsFilter, UsersFilter,
};
use kit_admin::mail_templates::{
    AUDIT_ACTION_MAIL_TEMPLATE_TEST_SENT, AUDIT_ACTION_MAIL_TEMPLATE_UPDATED, AdminMailPageProps,
};
use kit_admin::{
    ADMIN_OWNED_TYPE_FILES, ADMIN_TYPE_FILES, ALL_ADMIN_PERMISSIONS, AdminError, AdminService,
    AdminServiceProvider, PERM_ACCOUNTS_READ, PERM_ADMIN_ACCESS, PERM_AUDIT_READ,
    PERM_BILLING_MANAGE, PERM_BILLING_READ, PERM_FLAGS_MANAGE, PERM_FLAGS_READ, PERM_JOBS_READ,
    PERM_MAIL_MANAGE, PERM_MAIL_READ, PERM_USERS_MANAGE, PERM_USERS_READ, admin_navigation_for,
    export_admin_types, normalize_prefix, register_admin_routes, register_admin_routes_with_prefix,
};
use kit_core::extensions::{AuditEvent, AuditRegistry};
use kit_core::inertia::InertiaPage;
use kit_core::provider::KitCoreServiceProvider;
use kit_core::tenancy::{
    AccountId, AccountKind, AccountRole, ActorContext, UserId, with_tenant_tx,
};
use laravel::Application;
use laravel::config::Env;
use laravel::config::database::ConnectionConfig;
use laravel::container::Registrar;
use laravel::db;
use laravel::foundation::{ApplicationBuilder, ServiceProvider};
use laravel::http::{Middleware, Next, Request, Response, StatusCode};
use laravel::testing::{MakesConsoleRequests, MakesHttpRequests};
use serde_json::{Value, json};
use tempfile::TempDir;
use tokio::sync::OnceCell;
use uuid::Uuid;

trait BoxFuture: Future + Sized {
    fn boxed(self) -> Pin<Box<Self>> {
        Box::pin(self)
    }
}

impl<F: Future> BoxFuture for F {}

fn pg_port() -> String {
    std::env::var("KIT_PG_PORT")
        .ok()
        .map(|port| port.trim().to_owned())
        .filter(|port| !port.is_empty())
        .unwrap_or_else(|| "55472".to_owned())
}

fn bootstrap_url() -> String {
    format!("postgres://postgres:postgres@127.0.0.1:{}/postgres", pg_port())
}

fn url(user: &str, password: &str, db_name: &str) -> String {
    format!(
        "postgres://{user}:{password}@127.0.0.1:{}/{db_name}",
        pg_port()
    )
}

const FULL_DB: &str = "kit_admin_test";
const STANDALONE_DB: &str = "kit_admin_standalone_test";
const PERMISSIONS_ALL: &str = "*";

// Seeded identifiers.
const ADMIN_SEED: u128 = 0x00ad_0000_0000_0000_0000_0000_0000_0001;
const REGULAR_SEED: u128 = 0x00ad_0000_0000_0000_0000_0000_0000_0002;
const OWNER_SEED: u128 = 0x00ad_0000_0000_0000_0000_0000_0000_0003;
const PERCENT_SEED: u128 = 0x00ad_0000_0000_0000_0000_0000_0000_0004;
const ACCOUNT_ONE: u128 = 0x00ac_0000_0000_0000_0000_0000_0000_0001;
const ACCOUNT_TWO: u128 = 0x00ac_0000_0000_0000_0000_0000_0000_0002;
const UNKNOWN_USER: u128 = 0x00ff_0000_0000_0000_0000_0000_0000_0009;

fn user_id(seed: u128) -> UserId {
    UserId::from_uuid(Uuid::from_u128(seed))
}

fn account_id(seed: u128) -> AccountId {
    AccountId::from_uuid(Uuid::from_u128(seed))
}

/// Inertia middleware with the default shared props.
#[derive(Debug)]
struct AdminInertia;

impl laravel::inertia::Middleware for AdminInertia {}

/// Test seam emulating production authentication by inserting [`ActorContext`].
struct TestActor;

impl Middleware for TestActor {
    async fn handle(&self, mut request: Request, next: Next) -> laravel::Result<Response> {
        if let Some(raw) = request.header("x-test-user-id")
            && let Ok(uuid) = Uuid::parse_str(raw.trim())
        {
            let permissions: Vec<String> = request
                .header("x-test-permissions")
                .map(|value| {
                    value
                        .split(',')
                        .map(str::trim)
                        .filter(|permission| !permission.is_empty())
                        .map(ToOwned::to_owned)
                        .collect()
                })
                .unwrap_or_default();
            let mut actor = ActorContext::authenticated(
                UserId::from_uuid(uuid),
                "Test User",
                "test@example.test",
            )
            .with_permissions(permissions);
            if request.header("x-test-platform-admin") == Some("true") {
                actor = actor.with_platform_admin();
            }
            if let (Some(raw_account), Some(role)) = (
                request.header("x-test-account-id"),
                request.header("x-test-role"),
            ) && let Ok(uuid) = Uuid::parse_str(raw_account.trim())
            {
                let role = match role {
                    "owner" => AccountRole::Owner,
                    "admin" => AccountRole::Admin,
                    _ => AccountRole::Member,
                };
                actor = actor.with_active_account(
                    AccountId::from_uuid(uuid),
                    AccountKind::Organization,
                    role,
                );
            }
            request.extensions_mut().insert(actor);
        }
        Ok(next.run(request).boxed().await)
    }
}

fn base_builder(db_name: &str, suffix: &str) -> ApplicationBuilder {
    let app_url = url("app_user", "app_pass", db_name);
    let admin_url = url("migrator_admin", "migrator_pass", db_name);
    let super_url = url("postgres", "postgres", db_name);
    let app_connection = format!("app{suffix}");
    let admin_connection = format!("admin{suffix}");
    let super_connection = format!("super{suffix}");

    Application::configure()
        .replace_env(Env::default())
        .with_config(move |config, _| {
            config.cache.default = "memory".into();
            config.queue.default = "sync".into();
            config.database.default = app_connection.clone();
            config.database.add_connection(
                &app_connection,
                ConnectionConfig::new(app_url).max_connections(4),
            );
            config
                .database
                .add_connection(&admin_connection, ConnectionConfig::new(admin_url));
            config
                .database
                .add_connection(&super_connection, ConnectionConfig::new(super_url));
            config
                .database
                .add_connection("bootstrap", ConnectionConfig::new(bootstrap_url()));
        })
        .with_middleware(|middleware, _| {
            middleware.append(TestActor);
            middleware.append(laravel::inertia::middleware(AdminInertia));
        })
        .with_routing(|routing, _| {
            routing.routes(|routes| {
                register_admin_routes(routes);
            });
        })
}

/// Registers the phase 1 migrations plus the framework queue tables.
struct PhaseOneMigrations;

impl ServiceProvider for PhaseOneMigrations {
    fn register(&self, app: &mut Registrar) {
        app.migrations().add(kit_tenancy::migrations());
        app.migrations().add(kit_auth::migrations());
        app.migrations().add(kit_billing::migrations());
    }
}

fn full_builder() -> ApplicationBuilder {
    base_builder(FULL_DB, "").with_providers(|providers| {
        providers.add(AdminServiceProvider::new());
        providers.add(PhaseOneMigrations);
        providers.add(KitCoreServiceProvider);
    })
}

fn full_app() -> Application {
    full_builder().create()
}

/// The full database with the database queue driver, so `queue::retry` can
/// requeue a failed job. The shared app keeps the `sync` driver, which cannot.
fn full_app_with_database_queue() -> Application {
    full_builder()
        .with_config(|config, _| {
            config.queue.default = "database".into();
            config.queue.failed = laravel::config::queue::DatabaseFailedJobs::new()
                .connection("app")
                .into();
        })
        .create()
}

fn standalone_app() -> Application {
    base_builder(STANDALONE_DB, "_standalone")
        .with_providers(|providers| {
            providers.add(AdminServiceProvider::new());
            providers.add(KitCoreServiceProvider);
        })
        .create()
}

fn admin_connection() -> db::Connection {
    db::connection("admin").expect("admin connection")
}

async fn prepare_roles(bootstrap: &db::Connection) -> laravel::Result<()> {
    for (role, attributes) in [
        (
            "migrator_admin",
            "LOGIN PASSWORD 'migrator_pass' NOSUPERUSER BYPASSRLS",
        ),
        (
            "app_user",
            "LOGIN PASSWORD 'app_pass' NOSUPERUSER NOBYPASSRLS NOINHERIT",
        ),
    ] {
        let exists = bootstrap
            .query("SELECT count(*) FROM pg_roles WHERE rolname = $1")
            .bind(role)
            .scalar::<i64>()
            .await?
            .unwrap_or(0);
        if exists == 0 {
            bootstrap
                .query(laravel::db::AssertSqlSafe(format!(
                    "CREATE ROLE {role} {attributes}"
                )))
                .statement()
                .await?;
        } else {
            bootstrap
                .query(laravel::db::AssertSqlSafe(format!(
                    "ALTER ROLE {role} WITH {attributes}"
                )))
                .statement()
                .await?;
        }
    }
    bootstrap.query("REVOKE migrator_admin FROM app_user").statement().await?;
    Ok(())
}

async fn reset_database(
    bootstrap: &db::Connection,
    db_name: &str,
    super_connection: &str,
) -> laravel::Result<()> {
    bootstrap
        .query(laravel::db::AssertSqlSafe(format!(
            "DROP DATABASE IF EXISTS {db_name} WITH (FORCE)"
        )))
        .statement()
        .await?;
    bootstrap
        .query(laravel::db::AssertSqlSafe(format!("CREATE DATABASE {db_name}")))
        .statement()
        .await?;

    let superuser = db::connection(super_connection)?;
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

/// The framework queue tables, matching
/// `templates/vue-shell/database/migrations/2026_12_19_000000_create_framework_tables.rs`.
async fn create_framework_tables() -> laravel::Result<()> {
    let admin = admin_connection();
    for statement in [
        "CREATE TABLE jobs (
            id BIGSERIAL PRIMARY KEY,
            queue VARCHAR(255) NOT NULL,
            payload TEXT NOT NULL,
            attempts INTEGER NOT NULL DEFAULT 0,
            reserved_at TIMESTAMP NULL,
            available_at TIMESTAMP NOT NULL,
            created_at TIMESTAMP NOT NULL
        )",
        "CREATE INDEX jobs_queue_id_index ON jobs (queue, id)",
        "CREATE TABLE failed_jobs (
            id BIGSERIAL PRIMARY KEY,
            job_id VARCHAR(36) NOT NULL UNIQUE,
            connection VARCHAR(255) NOT NULL,
            queue VARCHAR(255) NOT NULL,
            payload TEXT NOT NULL,
            error TEXT NOT NULL,
            failed_at TIMESTAMP NOT NULL
        )",
        "CREATE INDEX failed_jobs_connection_queue_failed_at_index
            ON failed_jobs (connection, queue, failed_at)",
        "GRANT SELECT, INSERT, UPDATE, DELETE ON jobs, failed_jobs TO app_user",
        "GRANT USAGE, SELECT ON SEQUENCE jobs_id_seq, failed_jobs_id_seq TO app_user",
    ] {
        admin.query(statement).statement().await?;
    }
    Ok(())
}

static FULL_READY: OnceCell<()> = OnceCell::const_new();
static STANDALONE_READY: OnceCell<()> = OnceCell::const_new();

async fn ensure_full_ready(app: &Application) {
    FULL_READY
        .get_or_init(|| async {
            app.scope(async || {
                let bootstrap = db::connection("bootstrap").expect("bootstrap connection");
                prepare_roles(&bootstrap).await.expect("prepare roles");
                reset_database(&bootstrap, FULL_DB, "super")
                    .await
                    .expect("reset full database");
            })
            .await;

            app.command("migrate --database admin --force")
                .await
                .assert_successful();

            app.scope(async || {
                create_framework_tables()
                    .await
                    .expect("create framework queue tables");
                seed_phase_one().await.expect("seed phase 1 data");
            })
            .await;
        })
        .await;
}

async fn ensure_standalone_ready(app: &Application) {
    STANDALONE_READY
        .get_or_init(|| async {
            app.scope(async || {
                let bootstrap = db::connection("bootstrap").expect("bootstrap connection");
                prepare_roles(&bootstrap).await.expect("prepare roles");
                reset_database(&bootstrap, STANDALONE_DB, "super_standalone")
                    .await
                    .expect("reset standalone database");
            })
            .await;

            app.command("migrate --database admin_standalone --force")
                .await
                .assert_successful();
        })
        .await;
}

async fn seed_phase_one() -> laravel::Result<()> {
    let admin = admin_connection();

    for (id, email, name, is_admin) in [
        (
            user_id(ADMIN_SEED),
            "admin@example.test",
            "Ada Admin",
            true,
        ),
        (
            user_id(REGULAR_SEED),
            "regular@example.test",
            "Rita Regular",
            false,
        ),
        (
            user_id(OWNER_SEED),
            "owner@example.test",
            "Otto Owner",
            false,
        ),
        (
            user_id(PERCENT_SEED),
            "percent@example.test",
            "Percent % Literal",
            false,
        ),
    ] {
        admin
            .query(
                "INSERT INTO users (id, email, name, is_platform_admin, email_verified_at)
                 VALUES ($1, $2, $3, $4, now())",
            )
            .bind(id.as_uuid())
            .bind(email)
            .bind(name)
            .bind(is_admin)
            .statement()
            .await?;
    }

    for (id, kind, name, slug, owner, created) in [
        (
            account_id(ACCOUNT_ONE),
            "organization",
            "Acme Organization",
            "acme-organization",
            user_id(OWNER_SEED),
            "2026-01-05T00:00:00Z",
        ),
        (
            account_id(ACCOUNT_TWO),
            "personal",
            "Beta Personal",
            "beta-personal",
            user_id(REGULAR_SEED),
            "2026-02-05T00:00:00Z",
        ),
    ] {
        admin
            .query(
                "INSERT INTO accounts (id, kind, name, slug, owner_user_id, created_at)
                 VALUES ($1, $2, $3, $4, $5, $6::timestamptz)",
            )
            .bind(id.as_uuid())
            .bind(kind)
            .bind(name)
            .bind(slug)
            .bind(owner.as_uuid())
            .bind(created)
            .statement()
            .await?;
    }

    for (account, user, role) in [
        (account_id(ACCOUNT_ONE), user_id(OWNER_SEED), "owner"),
        (account_id(ACCOUNT_ONE), user_id(REGULAR_SEED), "member"),
        (account_id(ACCOUNT_TWO), user_id(REGULAR_SEED), "owner"),
        (account_id(ACCOUNT_TWO), user_id(OWNER_SEED), "member"),
    ] {
        admin
            .query(
                "INSERT INTO account_memberships (id, account_id, user_id, role)
                 VALUES ($1, $2, $3, $4)",
            )
            .bind(Uuid::now_v7())
            .bind(account.as_uuid())
            .bind(user.as_uuid())
            .bind(role)
            .statement()
            .await?;
    }

    for (index, account) in [account_id(ACCOUNT_ONE), account_id(ACCOUNT_TWO)]
        .into_iter()
        .enumerate()
    {
        let customer_id = Uuid::from_u128(0x00bc_0000_0000_0000_0000_0000_0000_0000 + index as u128);
        admin
            .query(
                "INSERT INTO billing_customers
                    (id, account_id, provider, environment, provider_customer_id, billing_email)
                 VALUES ($1, $2, 'stripe', 'sandbox', $3, $4)",
            )
            .bind(customer_id)
            .bind(account.as_uuid())
            .bind(format!("cus_test_{index}"))
            .bind(format!("billing{index}@example.test"))
            .statement()
            .await?;

        let subscription_id =
            Uuid::from_u128(0x00bd_0000_0000_0000_0000_0000_0000_0000 + index as u128);
        admin
            .query(
                "INSERT INTO billing_subscriptions
                    (id, account_id, billing_customer_id, provider, environment,
                     provider_subscription_id, plan_key, status, payment_method_kind,
                     interval, amount_minor, currency, current_period_end, cancel_at_period_end)
                 VALUES ($1, $2, $3, 'stripe', 'sandbox', $4, 'pro', 'active', 'card',
                         'monthly', 2900, 'USD', now() + interval '20 days', false)",
            )
            .bind(subscription_id)
            .bind(account.as_uuid())
            .bind(customer_id)
            .bind(format!("sub_test_{index}"))
            .statement()
            .await?;

        admin
            .query(
                "INSERT INTO billing_payments
                    (id, account_id, billing_customer_id, billing_subscription_id, provider,
                     environment, provider_payment_id, kind, status, amount_minor,
                     refunded_minor, currency, paid_at)
                 VALUES ($1, $2, $3, $4, 'stripe', 'sandbox', $5, 'subscription_cycle',
                         'succeeded', 2900, 0, 'USD', now())",
            )
            .bind(Uuid::from_u128(
                0x00be_0000_0000_0000_0000_0000_0000_0000 + index as u128,
            ))
            .bind(account.as_uuid())
            .bind(customer_id)
            .bind(subscription_id)
            .bind(format!("pay_test_{index}"))
            .statement()
            .await?;
    }

    admin
        .query(
            "INSERT INTO jobs (queue, payload, attempts, available_at, created_at)
             VALUES ('default', $1, 0, now()::timestamp, now()::timestamp),
                    ('emails', $2, 2, now()::timestamp, now()::timestamp)",
        )
        .bind(json!({ "job": "Kit\\Jobs\\SendWelcome", "user": "regular" }).to_string())
        .bind(json!({ "job": "Kit\\Jobs\\SendDigest" }).to_string())
        .statement()
        .await?;

    admin
        .query(
            "INSERT INTO failed_jobs (job_id, connection, queue, payload, error, failed_at)
             VALUES ($1, 'database', 'default', $2, $3, now()::timestamp)",
        )
        .bind(Uuid::now_v7().to_string())
        .bind(json!({ "job": "Kit\\Jobs\\Broken", "password": "hunter2" }).to_string())
        .bind("E".repeat(800))
        .statement()
        .await?;

    Ok(())
}

fn admin_header() -> String {
    user_id(ADMIN_SEED).to_string()
}

fn all_permissions_header() -> String {
    ALL_ADMIN_PERMISSIONS.join(",")
}

// ---------------------------------------------------------------------------
// Test 1: standalone database serves graceful empty states
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_01_standalone_database_serves_graceful_empty_states() {
    let app = standalone_app();
    ensure_standalone_ready(&app).await;

    app.scope(async || {
        let admin = db::connection("admin_standalone").expect("admin connection");
        let tables = admin
            .query(
                "SELECT count(*) FROM information_schema.tables
                 WHERE table_schema = 'public'
                   AND table_name IN ('users', 'accounts', 'account_memberships',
                                      'billing_subscriptions', 'billing_payments',
                                      'jobs', 'failed_jobs')",
            )
            .scalar::<i64>()
            .await
            .expect("table count")
            .unwrap_or(0);
        assert_eq!(tables, 0, "standalone database has no phase 1 tables");

        let dashboard = app
            .get("/admin")
            .header("x-test-user-id", admin_header())
            .header("x-test-platform-admin", "true")
            .header("x-test-permissions", all_permissions_header())
            .header("x-inertia", "true")
            .await;
        dashboard.assert_ok();
        let props = dashboard.json();
        assert_eq!(props["component"], "Admin/Dashboard");
        for key in [
            "usersCount",
            "accountsCount",
            "activeSubscriptionsCount",
            "pendingJobsCount",
            "failedJobsCount",
            "auditEventsCount",
            "flagsCount",
            "experimentsCount",
        ] {
            assert_eq!(props["props"][key], json!(0), "{key}");
        }
        assert_eq!(props["props"]["billingAvailable"], json!(false));
        assert_eq!(props["props"]["jobsAvailable"], json!(false));
        assert_eq!(props["props"]["failedJobsAvailable"], json!(false));

        for (path, component) in [
            ("/admin/users", "Admin/Users"),
            ("/admin/accounts", "Admin/Accounts"),
            ("/admin/billing", "Admin/Billing"),
            ("/admin/jobs", "Admin/Jobs"),
            ("/admin/flags", "Admin/Flags"),
            ("/admin/audit", "Admin/Audit"),
            ("/admin/leads", "Admin/Leads"),
        ] {
            let page = app
                .get(path)
                .header("x-test-user-id", admin_header())
                .header("x-test-platform-admin", "true")
                .header("x-test-permissions", all_permissions_header())
                .header("x-inertia", "true")
                .await;
            page.assert_ok();
            assert_eq!(page.json()["component"], component, "{path}");
        }

        // Without the billing leads table the page reports a graceful empty
        // state instead of failing the whole admin area.
        let leads = app
            .get("/admin/leads")
            .header("x-test-user-id", admin_header())
            .header("x-test-platform-admin", "true")
            .header("x-test-permissions", all_permissions_header())
            .header("x-inertia", "true")
            .await;
        leads.assert_ok();
        let props = leads.json();
        assert_eq!(props["component"], "Admin/Leads");
        assert_eq!(props["props"]["available"], json!(false));
        assert_eq!(props["props"]["leads"], json!([]));
        assert_eq!(props["props"]["search"], json!(null));
        assert_eq!(props["props"]["statusFilter"], json!(null));
        for key in ["totalLeads", "grantedCount", "paidCount", "totalRevenueMinor"] {
            assert_eq!(props["props"][key], json!(0), "{key}");
        }
        assert_eq!(props["props"]["canExport"], json!(true));

        // The export is header-only, never cached, and still audited.
        let audit_before = admin
            .query("SELECT count(*) FROM kit_audit_events WHERE action = 'admin.leads.exported'")
            .scalar::<i64>()
            .await
            .expect("audit count")
            .unwrap_or(0);
        let csv = app
            .get("/admin/leads/export.csv")
            .header("x-test-user-id", admin_header())
            .header("x-test-platform-admin", "true")
            .header("x-test-permissions", all_permissions_header())
            .await;
        csv.assert_ok();
        csv.assert_header("content-type", "text/csv; charset=utf-8");
        csv.assert_header("content-disposition", "attachment; filename=\"leads.csv\"");
        csv.assert_header("x-content-type-options", "nosniff");
        csv.assert_header("cache-control", "no-store");
        assert_eq!(
            csv.text(),
            "id,email,name,plan_code,currency,amount_minor,pricing_mode,provider,status,\
marketing_consent,created_at\r\n"
        );
        let audit_after = admin
            .query("SELECT count(*) FROM kit_audit_events WHERE action = 'admin.leads.exported'")
            .scalar::<i64>()
            .await
            .expect("audit count")
            .unwrap_or(0);
        assert_eq!(
            audit_after,
            audit_before + 1,
            "an export must be recorded even when it matches no lead"
        );
    })
    .await;
}

// ---------------------------------------------------------------------------
// Test 2: anonymous requests are unauthenticated
// ---------------------------------------------------------------------------

const ALL_ROUTES: [(&str, &str); 23] = [
    ("GET", "/admin"),
    ("GET", "/admin/users"),
    ("GET", "/admin/users/{user}"),
    ("POST", "/admin/users/{user}/platform-admin"),
    ("GET", "/admin/accounts"),
    ("GET", "/admin/billing"),
    ("POST", "/admin/billing/audit-note"),
    ("GET", "/admin/flags"),
    ("POST", "/admin/flags/evaluate"),
    ("POST", "/admin/flags"),
    ("PUT", "/admin/flags/{flag}"),
    ("DELETE", "/admin/flags/{flag}"),
    ("POST", "/admin/flags/{flag}/rules"),
    ("DELETE", "/admin/flags/{flag}/rules/{rule}"),
    ("POST", "/admin/experiments"),
    ("PUT", "/admin/experiments/{experiment}"),
    ("DELETE", "/admin/experiments/{experiment}"),
    ("GET", "/admin/experiments/{experiment}/results"),
    ("GET", "/admin/audit"),
    ("GET", "/admin/jobs"),
    ("POST", "/admin/jobs/{id}/retry"),
    ("GET", "/admin/leads"),
    ("GET", "/admin/leads/export.csv"),
];

fn resolve(path: &str) -> String {
    path.replace("{user}", &user_id(REGULAR_SEED).to_string())
        .replace("{id}", &Uuid::now_v7().to_string())
        .replace("{flag}", "kit.admin.probe")
        .replace("{experiment}", "kit.admin.probe")
        .replace("{rule}", &Uuid::now_v7().to_string())
}

fn valid_body(method: &str, path: &str) -> Value {
    if !matches!(method, "POST" | "PUT") {
        return json!({});
    }
    if path.ends_with("/platform-admin") {
        json!({ "isPlatformAdmin": false })
    } else if path.ends_with("/flags/evaluate") {
        json!({ "flagKey": "kit.admin.probe" })
    } else if path.ends_with("/audit-note") {
        json!({
            "accountId": account_id(ACCOUNT_ONE).to_string(),
            "subject": "probe",
            "note": "probe"
        })
    } else if path == "/admin/flags" {
        json!({
            "flagKey": "kit.admin.probe",
            "name": "Probe flag",
            "enabled": false,
            "rolloutPercentage": 0
        })
    } else if path.ends_with("/rules") {
        json!({ "scopeType": "global", "enabled": true })
    } else if path == "/admin/experiments" {
        json!({
            "experimentKey": "kit.admin.probe",
            "name": "Probe experiment",
            "variants": [{ "key": "control", "label": "Control", "weight": 100 }],
            "trafficPercentage": 100
        })
    } else {
        json!({})
    }
}

async fn send(
    app: &Application,
    method: &str,
    path: &str,
    headers: &[(&str, String)],
) -> laravel::testing::TestResponse {
    let uri = resolve(path);
    let body = valid_body(method, path);
    let mut request = match method {
        "GET" => app.get(uri),
        "POST" => app.post(uri),
        "PUT" => app.put(uri),
        "DELETE" => app.delete(uri),
        other => panic!("unsupported method {other}"),
    };
    if method == "GET" {
        request = request.header("x-inertia", "true");
    }
    for (name, value) in headers {
        request = request.header(name, value.clone());
    }
    if matches!(method, "POST" | "PUT") {
        request = request.json(body);
    }
    request.await
}

#[tokio::test]
async fn test_02_anonymous_requests_are_unauthenticated() {
    let app = full_app();
    ensure_full_ready(&app).await;

    app.scope(async || {
        for (method, path) in ALL_ROUTES {
            let response = send(
                &app,
                method,
                path,
                &[("x-test-permissions", all_permissions_header())],
            )
            .await;
            assert_eq!(
                response.status(),
                StatusCode::UNAUTHORIZED,
                "{method} {path} must be 401"
            );
        }
    })
    .await;
}

// ---------------------------------------------------------------------------
// Test 3: tenant roles holding every permission are still forbidden
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_03_tenant_roles_and_partial_platform_admins_are_forbidden() {
    let app = full_app();
    ensure_full_ready(&app).await;

    app.scope(async || {
        // a. Regular authenticated user.
        let regular = [
            ("x-test-user-id", user_id(REGULAR_SEED).to_string()),
            ("x-test-permissions", all_permissions_header()),
        ];
        for (method, path) in ALL_ROUTES {
            let response = send(&app, method, path, &regular).await;
            assert_eq!(
                response.status(),
                StatusCode::FORBIDDEN,
                "regular user: {method} {path}"
            );
        }

        // b. Organization owner with `*` and every admin permission.
        let owner = [
            ("x-test-user-id", user_id(OWNER_SEED).to_string()),
            ("x-test-permissions", PERMISSIONS_ALL.to_owned()),
            (
                "x-test-account-id",
                account_id(ACCOUNT_ONE).to_string(),
            ),
            ("x-test-role", "owner".to_owned()),
        ];
        for (method, path) in ALL_ROUTES {
            let response = send(&app, method, path, &owner).await;
            assert_eq!(
                response.status(),
                StatusCode::FORBIDDEN,
                "organization owner: {method} {path}"
            );
        }

        // c. Platform administrator missing the specific permission.
        let partial = [
            ("x-test-user-id", admin_header()),
            ("x-test-platform-admin", "true".to_owned()),
            ("x-test-permissions", PERM_ADMIN_ACCESS.to_owned()),
        ];
        for (method, path) in ALL_ROUTES {
            if path == "/admin" {
                continue;
            }
            let response = send(&app, method, path, &partial).await;
            assert_eq!(
                response.status(),
                StatusCode::FORBIDDEN,
                "partial platform admin: {method} {path}"
            );
        }
        let dashboard = send(&app, "GET", "/admin", &partial).await;
        dashboard.assert_ok();
    })
    .await;
}

// ---------------------------------------------------------------------------
// Test 4: append-only audit store
// ---------------------------------------------------------------------------

async fn assert_statement_fails_with_42501(connection: &db::Connection, statement: &str) {
    let block = format!(
        "DO $$
        BEGIN
            BEGIN
                {statement};
            EXCEPTION
                WHEN insufficient_privilege THEN RETURN;
            END;
            RAISE EXCEPTION 'statement did not fail closed with SQLSTATE 42501';
        END $$"
    );
    let result = connection
        .query(laravel::db::AssertSqlSafe(block))
        .statement()
        .await;
    assert!(
        result.is_ok(),
        "statement did not fail closed with SQLSTATE 42501: {statement}: {result:?}"
    );
}

/// `TRUNCATE` must fail with SQLSTATE 42501 for any role.
async fn assert_truncate_fails_with_42501(connection: &db::Connection) {
    let block = "DO $$
        BEGIN
            BEGIN
                EXECUTE 'TRUNCATE kit_audit_events';
            EXCEPTION
                WHEN insufficient_privilege THEN RETURN;
            END;
            RAISE EXCEPTION 'TRUNCATE did not fail closed with SQLSTATE 42501';
        END $$";
    let result = connection
        .query(laravel::db::AssertSqlSafe(block))
        .statement()
        .await;
    assert!(
        result.is_ok(),
        "TRUNCATE did not fail closed with SQLSTATE 42501: {result:?}"
    );
}

#[tokio::test]
async fn test_04_audit_events_are_append_only_for_every_role() {
    let app = full_app();
    ensure_full_ready(&app).await;

    app.scope(async || {
        let registry = {
            let mut registry = AuditRegistry::default();
            registry.register(Arc::new(PostgresAuditHook::new()));
            registry
        };
        let mut event = AuditEvent::new("admin.test.append_only", json!({ "probe": 1 }));
        event.actor_id = Some(user_id(ADMIN_SEED));
        registry.dispatch(&event).await.expect("record audit event");

        let app_connection = db::connection("app").expect("app connection");
        assert_statement_fails_with_42501(
            &app_connection,
            "UPDATE kit_audit_events SET action = 'tampered' WHERE TRUE",
        )
        .await;
        assert_statement_fails_with_42501(
            &app_connection,
            "DELETE FROM kit_audit_events WHERE TRUE",
        )
        .await;

        let admin = admin_connection();
        assert_statement_fails_with_42501(
            &admin,
            "UPDATE kit_audit_events SET action = 'tampered' WHERE TRUE",
        )
        .await;
        assert_statement_fails_with_42501(
            &admin,
            "DELETE FROM kit_audit_events WHERE TRUE",
        )
        .await;

        // `TRUNCATE` bypasses row triggers, so a statement trigger must reject
        // it for the runtime role and for the table owner alike.
        assert_truncate_fails_with_42501(&app_connection).await;
        assert_truncate_fails_with_42501(&admin_connection()).await;

        // app_user may only append and read.
        let mut second = AuditEvent::new("admin.test.append_only.second", json!({}));
        second.actor_id = Some(user_id(ADMIN_SEED));
        registry.dispatch(&second).await.expect("second audit event");

        let count = app_connection
            .query("SELECT count(*) FROM kit_audit_events WHERE action LIKE 'admin.test.append_only%'")
            .scalar::<i64>()
            .await
            .expect("audit count")
            .unwrap_or(0);
        assert_eq!(count, 2);
    })
    .await;
}

// ---------------------------------------------------------------------------
// Test 5: helpers fail closed without the platform-admin scope
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_05_helpers_fail_closed_without_platform_admin_scope() {
    let app = full_app();
    ensure_full_ready(&app).await;

    app.scope(async || {
        let app_connection = db::connection("app").expect("app connection");

        assert_statement_fails_with_42501(
            &app_connection,
            "PERFORM * FROM kit_admin_dashboard_counts()",
        )
        .await;
        assert_statement_fails_with_42501(
            &app_connection,
            "PERFORM * FROM kit_admin_list_accounts(NULL, NULL, 10, 0)",
        )
        .await;
        assert_statement_fails_with_42501(
            &app_connection,
            "PERFORM * FROM kit_admin_list_subscriptions(NULL, NULL, 10, 0)",
        )
        .await;

        // The GUC is transaction-local, so a committed transaction leaves it unset.
        let set = with_platform_admin_tx(
            &platform_actor(),
            async |tx| {
                assert!(platform_admin_guc_is_set(tx).await?);
                Ok::<(), AdminError>(())
            },
        )
        .await;
        set.expect("platform admin scope inside the callback");
        assert!(
            !app_connection
                .query("SELECT current_setting('app.platform_admin', true)")
                .scalar::<Option<String>>()
                .await
                .expect("read GUC")
                .flatten()
                .is_some_and(|value| value == "true"),
            "the platform admin GUC must not survive the transaction"
        );

        // Elevation inside a tenant transaction is refused.
        let nested = with_tenant_tx(account_id(ACCOUNT_ONE), async |_tx| {
            let outcome = with_platform_admin_tx(&platform_actor(), async |_tx| {
                Ok::<(), AdminError>(())
            })
            .await;
            match outcome {
                Err(AdminError::Database(message)) => {
                    assert!(message.contains("tenant transaction"), "{message}");
                }
                other => panic!("elevation must be refused, got {other:?}"),
            }
            Ok::<(), laravel::Error>(())
        })
        .await;
        nested.expect("tenant transaction completes");
    })
    .await;
}

fn platform_actor() -> ActorContext {
    ActorContext::authenticated(user_id(ADMIN_SEED), "Ada Admin", "admin@example.test")
        .with_permissions(ALL_ADMIN_PERMISSIONS)
        .with_platform_admin()
}

// ---------------------------------------------------------------------------
// Test 6: secret redaction persists through the hook
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_06_secret_redaction_persists_through_the_hook() {
    let app = full_app();
    ensure_full_ready(&app).await;

    app.scope(async || {
        let registry = {
            let mut registry = AuditRegistry::default();
            registry.register(Arc::new(PostgresAuditHook::new()));
            registry
        };
        let mut event = AuditEvent::new(
            "admin.test.redaction",
            json!({
                "flag_key": "checkout.v2",
                "user_id": user_id(REGULAR_SEED).to_string(),
                "status": "updated",
                "password": "hunter2",
                "api_key": "key-123",
                "clientSecret": "shh",
                "webhook_secret": "whsec",
                "tax_id": "12345678900",
                "authorization": "Bearer abc",
                "token": "t-1",
                "nested": { "passphrase": "p", "keep": "kept" }
            }),
        );
        event.actor_id = Some(user_id(ADMIN_SEED));
        registry.dispatch(&event).await.expect("record redacted event");

        let row = admin_connection()
            
            .query("SELECT metadata FROM kit_audit_events WHERE id = $1")
            .bind(event.id)
            .select_one_as::<MetadataRow>()
            .await
            .expect("read metadata")
            .expect("event row")
            .metadata;
        assert_eq!(row["flag_key"], json!("checkout.v2"));
        assert_eq!(row["user_id"], json!(user_id(REGULAR_SEED).to_string()));
        assert_eq!(row["status"], json!("updated"));
        for key in [
            "password",
            "api_key",
            "clientSecret",
            "webhook_secret",
            "tax_id",
            "authorization",
            "token",
        ] {
            assert_eq!(row[key], json!("[redacted]"), "{key}");
        }
        assert_eq!(row["nested"]["passphrase"], json!("[redacted]"));
        assert_eq!(row["nested"]["keep"], json!("kept"));
    })
    .await;
}

// ---------------------------------------------------------------------------
// Test 7: cross-tenant reads under app_user
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_07_cross_tenant_reads_under_app_user() {
    let app = full_app();
    ensure_full_ready(&app).await;

    app.scope(async || {
        let service = app.resolve::<AdminService>().await;
        let actor = platform_actor();

        let dashboard = service.dashboard(&actor).await.expect("dashboard");
        assert_eq!(dashboard.users_count, 4);
        assert_eq!(dashboard.accounts_count, 2);
        assert_eq!(dashboard.active_subscriptions_count, 2);
        assert!(dashboard.billing_available);
        assert!(dashboard.jobs_available);
        assert!(dashboard.failed_jobs_available);

        let accounts = service
            .list_accounts(&actor, &AccountsFilter::default())
            .await
            .expect("accounts");
        assert_eq!(accounts.pagination.total, 2);
        let acme = accounts
            .accounts
            .iter()
            .find(|account| account.slug == "acme-organization")
            .expect("acme account");
        assert_eq!(acme.member_count, 2);
        assert_eq!(acme.owner_email.as_deref(), Some("owner@example.test"));
        assert_eq!(acme.kind, "organization");

        let billing = service
            .billing_overview(&actor, &BillingFilter::default())
            .await
            .expect("billing");
        assert!(billing.available);
        assert_eq!(billing.subscriptions_pagination.total, 2);
        assert_eq!(billing.payments_pagination.total, 2);
        let tenants: Vec<String> = billing
            .subscriptions
            .iter()
            .map(|subscription| subscription.account_id.to_string())
            .collect();
        assert!(tenants.contains(&account_id(ACCOUNT_ONE).to_string()));
        assert!(tenants.contains(&account_id(ACCOUNT_TWO).to_string()));
        assert!(
            billing
                .subscriptions
                .iter()
                .all(|subscription| subscription.currency == "USD")
        );

        // Unscoped runtime queries still see nothing.
        let memberships = db::query!("SELECT count(*) FROM account_memberships")
            .scalar::<i64>()
            .await
            .expect("membership count")
            .unwrap_or(0);
        assert_eq!(memberships, 0, "RLS keeps account_memberships tenant-scoped");
        let subscriptions = db::query!("SELECT count(*) FROM billing_subscriptions")
            .scalar::<i64>()
            .await
            .expect("subscription count")
            .unwrap_or(0);
        assert_eq!(subscriptions, 0, "RLS keeps billing_subscriptions scoped");
    })
    .await;
}

// ---------------------------------------------------------------------------
// Test 8: flag and experiment mutations are audited
// ---------------------------------------------------------------------------

async fn audit_actions() -> Vec<String> {
    admin_connection()
        
        .query("SELECT action FROM kit_audit_events ORDER BY occurred_at, id")
        .select_as::<String>()
        .await
        .expect("audit actions")
}

#[derive(Debug, laravel::db::FromRow)]
struct TargetRow {
    target_id: Option<String>,
}

#[derive(Debug, laravel::db::FromRow)]
struct MetadataRow {
    metadata: Value,
}

#[derive(Debug, laravel::db::FromRow)]
struct BillingNoteRow {
    account_id: Option<Uuid>,
    metadata: Value,
}

#[tokio::test]
async fn test_08_flag_and_experiment_mutations_are_audited() {
    let app = full_app();
    ensure_full_ready(&app).await;

    app.scope(async || {
        let flag_key = format!("admin.probe.{}", Uuid::now_v7().simple());
        let experiment_key = format!("admin.experiment.{}", Uuid::now_v7().simple());

        let created = app
            .post("/admin/flags")
            .header("x-test-user-id", admin_header())
            .header("x-test-platform-admin", "true")
            .header("x-test-permissions", all_permissions_header())
            .json(json!({
                "flagKey": flag_key,
                "name": "Probe flag",
                "enabled": true,
                "rolloutPercentage": 50
            }))
            .await;
        created.assert_ok();
        assert_eq!(created.json()["ok"], json!(true));
        assert_eq!(created.json()["flag"]["flagKey"], json!(flag_key));

        let updated = app
            .put(format!("/admin/flags/{flag_key}"))
            .header("x-test-user-id", admin_header())
            .header("x-test-platform-admin", "true")
            .header("x-test-permissions", all_permissions_header())
            .json(json!({ "enabled": false, "rolloutPercentage": 0 }))
            .await;
        updated.assert_ok();

        let rule = app
            .post(format!("/admin/flags/{flag_key}/rules"))
            .header("x-test-user-id", admin_header())
            .header("x-test-platform-admin", "true")
            .header("x-test-permissions", all_permissions_header())
            .json(json!({
                "scopeType": "account",
                "scopeId": account_id(ACCOUNT_ONE).to_string(),
                "enabled": true,
                "rolloutPercentage": 100
            }))
            .await;
        rule.assert_ok();

        let rule_id = admin_connection()
            
            .query(
                "SELECT r.id FROM flag_rules r JOIN feature_flags f ON f.id = r.flag_id
                 WHERE f.flag_key = $1",
            )
            .bind(&flag_key)
            .scalar::<Uuid>()
            .await
            .expect("rule id")
            .expect("rule row");

        let rule_deleted = app
            .delete(format!("/admin/flags/{flag_key}/rules/{rule_id}"))
            .header("x-test-user-id", admin_header())
            .header("x-test-platform-admin", "true")
            .header("x-test-permissions", all_permissions_header())
            .await;
        rule_deleted.assert_ok();

        let experiment = app
            .post("/admin/experiments")
            .header("x-test-user-id", admin_header())
            .header("x-test-platform-admin", "true")
            .header("x-test-permissions", all_permissions_header())
            .json(json!({
                "experimentKey": experiment_key,
                "name": "Probe experiment",
                "status": "running",
                "variants": [
                    { "key": "control", "label": "Control", "weight": 50 },
                    { "key": "treatment", "label": "Treatment", "weight": 50 }
                ],
                "trafficPercentage": 100
            }))
            .await;
        experiment.assert_ok();

        let experiment_updated = app
            .put(format!("/admin/experiments/{experiment_key}"))
            .header("x-test-user-id", admin_header())
            .header("x-test-platform-admin", "true")
            .header("x-test-permissions", all_permissions_header())
            .json(json!({ "name": "Probe experiment v2" }))
            .await;
        experiment_updated.assert_ok();

        let results = app
            .get(format!("/admin/experiments/{experiment_key}/results"))
            .header("x-test-user-id", admin_header())
            .header("x-test-platform-admin", "true")
            .header("x-test-permissions", all_permissions_header())
            .await;
        results.assert_ok();
        assert_eq!(results.json()["experimentKey"], json!(experiment_key));

        let flags_page = app
            .get("/admin/flags")
            .header("x-test-user-id", admin_header())
            .header("x-test-platform-admin", "true")
            .header("x-test-permissions", all_permissions_header())
            .header("x-inertia", "true")
            .await;
        flags_page.assert_ok();
        let props = flags_page.json();
        assert_eq!(props["component"], "Admin/Flags");
        let flags = props["props"]["flags"].as_array().expect("flags array");
        assert!(
            flags
                .iter()
                .any(|flag| flag["flagKey"] == json!(flag_key)),
            "created flag is listed"
        );
        let results = props["props"]["results"].as_array().expect("results array");
        assert!(
            results
                .iter()
                .any(|result| result["experimentKey"] == json!(experiment_key)),
            "experiment results are listed"
        );

        let experiment_deleted = app
            .delete(format!("/admin/experiments/{experiment_key}"))
            .header("x-test-user-id", admin_header())
            .header("x-test-platform-admin", "true")
            .header("x-test-permissions", all_permissions_header())
            .await;
        experiment_deleted.assert_ok();

        let flag_deleted = app
            .delete(format!("/admin/flags/{flag_key}"))
            .header("x-test-user-id", admin_header())
            .header("x-test-platform-admin", "true")
            .header("x-test-permissions", all_permissions_header())
            .await;
        flag_deleted.assert_ok();

        let actions = audit_actions().await;
        for expected in [
            "admin.flag.created",
            "admin.flag.updated",
            "admin.flag.rule_upserted",
            "admin.flag.rule_deleted",
            "admin.flag.deleted",
            "admin.experiment.created",
            "admin.experiment.updated",
            "admin.experiment.deleted",
        ] {
            assert!(actions.iter().any(|action| action == expected), "{expected}");
        }

        let recorded = admin_connection()
            
            .query(
                "SELECT target_id FROM kit_audit_events
                 WHERE action = 'admin.flag.created' AND target_id = $1",
            )
            .bind(&flag_key)
            .select_as::<TargetRow>()
            .await
            .expect("audit row");
        assert_eq!(recorded.len(), 1);
        assert_eq!(recorded[0].target_id.as_deref(), Some(flag_key.as_str()));
    })
    .await;
}

// ---------------------------------------------------------------------------
// Test 9: user detail and guarded platform-admin toggle
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_09_user_detail_and_guarded_platform_admin_toggle() {
    let app = full_app();
    ensure_full_ready(&app).await;

    app.scope(async || {
        let admin = admin_connection();
        // Deterministic starting state: only the seeded admin is a platform admin.
        admin
            .query("UPDATE users SET is_platform_admin = (id = $1)")
            .bind(user_id(ADMIN_SEED).as_uuid())
            .update()
            .await
            .expect("reset platform admins");

        let detail = app
            .get(format!("/admin/users/{}", user_id(REGULAR_SEED)))
            .header("x-test-user-id", admin_header())
            .header("x-test-platform-admin", "true")
            .header("x-test-permissions", all_permissions_header())
            .header("x-inertia", "true")
            .await;
        detail.assert_ok();
        let props = detail.json();
        assert_eq!(props["component"], "Admin/UserDetail");
        assert_eq!(props["props"]["user"]["email"], json!("regular@example.test"));
        assert_eq!(props["props"]["user"]["isPlatformAdmin"], json!(false));
        assert_eq!(props["props"]["user"]["accountCount"], json!(2));
        assert_eq!(props["props"]["user"]["locale"], json!("en"));
        assert_eq!(props["props"]["user"]["timezone"], json!("UTC"));

        let missing = app
            .get(format!("/admin/users/{}", user_id(UNKNOWN_USER)))
            .header("x-test-user-id", admin_header())
            .header("x-test-platform-admin", "true")
            .header("x-test-permissions", all_permissions_header())
            .await;
        missing.assert_status(StatusCode::NOT_FOUND);

        // Promote user B.
        let promoted = app
            .post(format!(
                "/admin/users/{}/platform-admin",
                user_id(REGULAR_SEED)
            ))
            .header("x-test-user-id", admin_header())
            .header("x-test-platform-admin", "true")
            .header("x-test-permissions", all_permissions_header())
            .json(json!({ "isPlatformAdmin": true }))
            .await;
        promoted.assert_ok();
        assert_eq!(promoted.json()["user"]["isPlatformAdmin"], json!(true));

        // Inertia mutation answers 303 See Other.
        let inertia = app
            .post(format!(
                "/admin/users/{}/platform-admin",
                user_id(REGULAR_SEED)
            ))
            .header("x-test-user-id", admin_header())
            .header("x-test-platform-admin", "true")
            .header("x-test-permissions", all_permissions_header())
            .header("x-inertia", "true")
            .json(json!({ "isPlatformAdmin": true }))
            .await;
        inertia.assert_status(StatusCode::SEE_OTHER);

        // Demote user B while two admins exist.
        let demoted = app
            .post(format!(
                "/admin/users/{}/platform-admin",
                user_id(REGULAR_SEED)
            ))
            .header("x-test-user-id", admin_header())
            .header("x-test-platform-admin", "true")
            .header("x-test-permissions", all_permissions_header())
            .json(json!({ "isPlatformAdmin": false }))
            .await;
        demoted.assert_ok();
        assert_eq!(demoted.json()["user"]["isPlatformAdmin"], json!(false));

        // Demoting the last remaining platform admin conflicts.
        let last = app
            .post(format!("/admin/users/{}/platform-admin", user_id(ADMIN_SEED)))
            .header("x-test-user-id", admin_header())
            .header("x-test-platform-admin", "true")
            .header("x-test-permissions", all_permissions_header())
            .json(json!({ "isPlatformAdmin": false }))
            .await;
        last.assert_status(StatusCode::CONFLICT);

        let actions = audit_actions().await;
        assert!(
            actions
                .iter()
                .any(|action| action == "admin.user.platform_admin_updated"),
            "toggle is audited"
        );
    })
    .await;
}

// ---------------------------------------------------------------------------
// Test 10: billing audit note is safe
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_10_billing_audit_note_is_safe() {
    let app = full_app();
    ensure_full_ready(&app).await;

    app.scope(async || {
        let before = admin_connection()
            
            .query("SELECT count(*) FROM billing_subscriptions")
            .scalar::<i64>()
            .await
            .expect("subscription count")
            .unwrap_or(0);

        let note = app
            .post("/admin/billing/audit-note")
            .header("x-test-user-id", admin_header())
            .header("x-test-platform-admin", "true")
            .header("x-test-permissions", all_permissions_header())
            .json(json!({
                "accountId": account_id(ACCOUNT_ONE).to_string(),
                "subject": "Refund review",
                "note": "Customer asked about invoice 42"
            }))
            .await;
        note.assert_ok();
        assert_eq!(note.json()["action"], json!("admin.billing.note_recorded"));

        let after = admin_connection()
            
            .query("SELECT count(*) FROM billing_subscriptions")
            .scalar::<i64>()
            .await
            .expect("subscription count")
            .unwrap_or(0);
        assert_eq!(before, after, "billing tables are untouched");

        let row = admin_connection()
            
            .query(
                "SELECT account_id, metadata FROM kit_audit_events
                 WHERE action = 'admin.billing.note_recorded'
                 ORDER BY recorded_at DESC LIMIT 1",
            )
            .select_one_as::<BillingNoteRow>()
            .await
            .expect("audit row")
            .expect("event exists");
        assert_eq!(row.account_id, Some(account_id(ACCOUNT_ONE).as_uuid()));
        assert_eq!(row.metadata["subject"], json!("Refund review"));
    })
    .await;
}

// ---------------------------------------------------------------------------
// Test 11: pagination, wildcard escaping, audit filters
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_11_pagination_wildcards_and_audit_filters() {
    let app = full_app();
    ensure_full_ready(&app).await;

    app.scope(async || {
        let service = app.resolve::<AdminService>().await;
        let actor = platform_actor();

        // `%` and `_` are escaped, so they never match arbitrary rows.
        let percent = service
            .list_users(
                &actor,
                &UsersFilter {
                    search: Some("%".to_owned()),
                    ..UsersFilter::default()
                },
            )
            .await
            .expect("percent search");
        assert_eq!(percent.pagination.total, 1);
        assert_eq!(percent.users[0].name, "Percent % Literal");

        let underscore = service
            .list_users(
                &actor,
                &UsersFilter {
                    search: Some("_".to_owned()),
                    ..UsersFilter::default()
                },
            )
            .await
            .expect("underscore search");
        assert_eq!(underscore.pagination.total, 0);

        // Pagination clamps.
        let clamped = service
            .list_users(
                &actor,
                &UsersFilter {
                    page: Some(0),
                    per_page: Some(500),
                    ..UsersFilter::default()
                },
            )
            .await
            .expect("clamped page");
        assert_eq!(clamped.pagination.page, 1);
        assert_eq!(clamped.pagination.per_page, 100);
        assert_eq!(clamped.pagination.total, 4);

        let second_page = service
            .list_users(
                &actor,
                &UsersFilter {
                    page: Some(2),
                    per_page: Some(3),
                    ..UsersFilter::default()
                },
            )
            .await
            .expect("second page");
        assert_eq!(second_page.users.len(), 1);
        assert_eq!(second_page.pagination.total_pages, 2);

        // Accounts kind filter.
        let organizations = service
            .list_accounts(
                &actor,
                &AccountsFilter {
                    kind: Some("organization".to_owned()),
                    ..AccountsFilter::default()
                },
            )
            .await
            .expect("organizations");
        assert_eq!(organizations.pagination.total, 1);
        assert_eq!(organizations.accounts[0].slug, "acme-organization");

        // Audit filters: seed three events with known attributes.
        let actor_id = user_id(ADMIN_SEED).as_uuid();
        let account = account_id(ACCOUNT_TWO).as_uuid();
        let connection = db::connection("app").expect("app connection");
        for (action, occurred_at) in [
            ("admin.test.filter.early", "2026-01-01T00:00:00Z"),
            ("admin.test.filter.middle", "2026-03-01T00:00:00Z"),
            ("admin.test.filter.late", "2026-06-01T12:00:00Z"),
        ] {
            connection
                .query(
                    "INSERT INTO kit_audit_events
                        (id, account_id, actor_id, action, target_type, target_id, metadata, occurred_at)
                     VALUES ($1, $2, $3, $4, 'admin_probe_target', $5, '{}'::jsonb, $6::timestamptz)",
                )
                .bind(Uuid::now_v7())
                .bind(account)
                .bind(actor_id)
                .bind(action)
                .bind(account.to_string())
                .bind(occurred_at)
                .statement()
                .await
                .expect("seed audit event");
        }

        // Regression for the `COALESCE(param, column)` bug: a row whose
        // `account_id`, `actor_id`, `target_type`, and `target_id` are NULL was
        // dropped by every unfiltered query. Platform-admin events with no
        // tenant are exactly that shape.
        connection
            .query(
                "INSERT INTO kit_audit_events
                    (id, account_id, actor_id, action, target_type, target_id, metadata, occurred_at)
                 VALUES ($1, NULL, NULL, 'admin.test.filter.nulls', NULL, NULL, '{}'::jsonb,
                         '2026-07-01T00:00:00Z'::timestamptz)",
            )
            .bind(Uuid::now_v7())
            .statement()
            .await
            .expect("seed null-column audit event");

        let unfiltered = service
            .audit_page(&actor, &AuditFilter::default())
            .await
            .expect("unfiltered audit page");
        assert!(
            unfiltered
                .events
                .iter()
                .any(|event| event.action == "admin.test.filter.nulls"
                    && event.account_id.is_none()
                    && event.actor_id.is_none()
                    && event.target_id.is_none()),
            "audit rows with NULL nullable columns must not be dropped"
        );

        let filtered = service
            .audit_page(
                &actor,
                &AuditFilter {
                    action: Some("admin.test.filter.middle".to_owned()),
                    ..AuditFilter::default()
                },
            )
            .await
            .expect("audit action filter");
        assert_eq!(filtered.pagination.total, 1);
        assert_eq!(filtered.events[0].action, "admin.test.filter.middle");

        let by_actor = service
            .audit_page(
                &actor,
                &AuditFilter {
                    actor_id: Some(actor_id),
                    target_type: Some("admin_probe_target".to_owned()),
                    ..AuditFilter::default()
                },
            )
            .await
            .expect("audit actor filter");
        assert_eq!(by_actor.pagination.total, 3);

        let by_account = service
            .audit_page(
                &actor,
                &AuditFilter {
                    account_id: Some(account),
                    ..AuditFilter::default()
                },
            )
            .await
            .expect("audit account filter");
        assert_eq!(by_account.pagination.total, 3);

        let by_range = service
            .audit_page(
                &actor,
                &AuditFilter {
                    target_id: Some(account.to_string()),
                    from: Some(
                        kit_core::i18n::IsoDateTime::parse_rfc3339("2026-02-01T00:00:00Z")
                            .expect("from"),
                    ),
                    to: Some(
                        kit_core::i18n::IsoDateTime::parse_rfc3339("2026-12-01T00:00:00Z")
                            .expect("to"),
                    ),
                    ..AuditFilter::default()
                },
            )
            .await
            .expect("audit range filter");
        assert_eq!(by_range.pagination.total, 2);
        assert_eq!(by_range.events[0].action, "admin.test.filter.late");
        assert_eq!(by_range.events[1].action, "admin.test.filter.middle");
    })
    .await;
}

// ---------------------------------------------------------------------------
// Test 12: jobs and failed jobs
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_12_jobs_and_failed_jobs() {
    let app = full_app();
    ensure_full_ready(&app).await;

    app.scope(async || {
        let service = app.resolve::<AdminService>().await;
        let actor = platform_actor();

        let page = service
            .jobs_page(&actor, &JobsFilter::default())
            .await
            .expect("jobs page");
        assert!(page.jobs_available);
        assert!(page.failed_jobs_available);
        assert_eq!(page.jobs_pagination.total, 2);
        assert_eq!(page.failed_jobs_pagination.total, 1);
        assert!(page.jobs.iter().any(|job| job.queue == "emails" && job.attempts == 2));
        let failed = &page.failed_jobs[0];
        let summary = failed.error_summary.as_deref().expect("error summary");
        assert_eq!(summary.chars().count(), 500, "summary is truncated to 500 chars");
        assert!(summary.chars().all(|character| character == 'E'), "{summary}");
        assert_eq!(failed.connection, "database");

        let emails = service
            .jobs_page(
                &actor,
                &JobsFilter {
                    queue: Some("emails".to_owned()),
                    ..JobsFilter::default()
                },
            )
            .await
            .expect("queue filter");
        assert_eq!(emails.jobs_pagination.total, 1);
        assert_eq!(emails.failed_jobs_pagination.total, 0);

        // The raw payload never leaves the database.
        let page = app
            .get("/admin/jobs")
            .header("x-test-user-id", admin_header())
            .header("x-test-platform-admin", "true")
            .header("x-test-permissions", all_permissions_header())
            .header("x-inertia", "true")
            .await;
        page.assert_ok();
        let text = page.text();
        assert!(!text.contains("hunter2"), "payload secret leaked");
        let props = page.json();
        assert_eq!(props["component"], "Admin/Jobs");
        let failed_jobs = props["props"]["failedJobs"]
            .as_array()
            .expect("failed jobs array");
        assert_eq!(failed_jobs.len(), 1);
        assert!(
            failed_jobs[0].get("payload").is_none(),
            "raw payload must never be exposed"
        );
    })
    .await;
}

// ---------------------------------------------------------------------------
// Test 13: native Inertia envelopes
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_13_inertia_envelopes() {
    let app = full_app();
    ensure_full_ready(&app).await;

    app.scope(async || {
        for (path, component) in [
            ("/admin", "Admin/Dashboard"),
            ("/admin/users", "Admin/Users"),
            ("/admin/accounts", "Admin/Accounts"),
            ("/admin/billing", "Admin/Billing"),
            ("/admin/flags", "Admin/Flags"),
            ("/admin/audit", "Admin/Audit"),
            ("/admin/jobs", "Admin/Jobs"),
        ] {
            let response = app
                .get(path)
                .header("x-test-user-id", admin_header())
                .header("x-test-platform-admin", "true")
                .header("x-test-permissions", all_permissions_header())
                .header("x-inertia", "true")
                .await;
            response.assert_ok();
            let props = response.json();
            assert_eq!(props["component"], component, "{path}");
            assert!(props["props"].is_object(), "{path} props are an object");
            assert!(props["url"].is_string(), "{path} has a url");
            assert!(props.get("version").is_some(), "{path} has a version");
        }

        let users = app
            .get("/admin/users?search=percent")
            .header("x-test-user-id", admin_header())
            .header("x-test-platform-admin", "true")
            .header("x-test-permissions", all_permissions_header())
            .header("x-inertia", "true")
            .await;
        users.assert_ok();
        let props = users.json();
        assert_eq!(props["props"]["search"], json!("percent"));
        assert_eq!(props["props"]["pagination"]["total"], json!(1));
        assert_eq!(props["props"]["users"][0]["email"], json!("percent@example.test"));
        assert!(props["props"]["users"][0]["accountCount"].is_number());
    })
    .await;
}

// ---------------------------------------------------------------------------
// Test 14: type exports coexist
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_14_type_exports_coexist() {
    let dir = TempDir::new().expect("temp dir");
    let first = export_admin_types(dir.path()).expect("export admin types");
    assert_eq!(first.len(), ADMIN_TYPE_FILES.len() + 1);
    assert!(first.contains(&"admin.ts".to_owned()));

    kit_core::exports::export_core_types(dir.path()).expect("export core types");
    kit_flags::export_flags_types(dir.path()).expect("export flags types");

    let second = export_admin_types(dir.path()).expect("re-export admin types");
    assert_eq!(second, first, "export is deterministic");

    let barrel = std::fs::read_to_string(dir.path().join("admin.ts")).expect("barrel");
    assert!(barrel.contains("// @generated by kit-admin"));
    assert!(!barrel.contains("index.ts"));
    assert!(!barrel.contains("flags.ts"));
    let mut entries: Vec<String> = barrel
        .lines()
        .map(str::trim)
        .filter_map(|line| {
            let rest = line.strip_prefix("export type { ")?;
            let (name, rest) = rest.split_once(" } from './")?;
            let file = rest.strip_suffix("';")?;
            assert_eq!(name, file, "barrel entry names its own file: {line}");
            Some(format!("{file}.ts"))
        })
        .collect();
    assert_eq!(
        entries.len(),
        ADMIN_OWNED_TYPE_FILES.len(),
        "the barrel parser must match every entry: {barrel}"
    );
    let mut expected: Vec<String> = ADMIN_OWNED_TYPE_FILES
        .iter()
        .map(|file| (*file).to_owned())
        .collect();
    expected.sort();
    entries.sort();
    assert_eq!(entries, expected, "barrel lists exactly the admin-owned files");

    for file in ADMIN_TYPE_FILES {
        let path = dir.path().join(file);
        assert!(path.exists(), "{file} exists");
        let contents = std::fs::read_to_string(&path).expect("read type file");
        assert!(
            !contents.contains("bigint"),
            "{file} must not emit bigint: {contents}"
        );
    }

    // `index.ts` and `flags.ts` from the other exporters are untouched.
    assert!(dir.path().join("flags.ts").exists());
    assert!(dir.path().join("index.ts").exists());
}

// ---------------------------------------------------------------------------
// Unit-level contracts that need the app container
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_15_provider_boots_once_and_registers_everything() {
    let app = full_app();
    ensure_full_ready(&app).await;

    app.scope(async || {
        let modules = app
            .resolve::<kit_core::registries::ModuleRegistry>()
            .await;
        assert!(modules.contains("admin"));
        assert!(modules.contains("flags"));

        let pages = app
            .resolve::<kit_core::registries::PageContractRegistry>()
            .await;
        assert_eq!(pages.all().len(), 10);
        assert_eq!(AdminDashboardPageProps::COMPONENT, "Admin/Dashboard");

        let contracts = [
            AdminUsersPageProps::COMPONENT,
            AdminAccountsPageProps::COMPONENT,
            AdminBillingPageProps::COMPONENT,
            AdminFlagsPageProps::COMPONENT,
            AdminAuditPageProps::COMPONENT,
            AdminJobsPageProps::COMPONENT,
            AdminLeadsPageProps::COMPONENT,
            AdminMailPageProps::COMPONENT,
            AdminUserDetailPageProps::COMPONENT,
        ];
        for component in contracts {
            assert!(pages.component(component).is_some(), "{component}");
        }

        let permissions = app
            .resolve::<kit_core::registries::PermissionRegistry>()
            .await;
        assert_eq!(ALL_ADMIN_PERMISSIONS.len(), 15);
        let mut registered: Vec<String> = permissions
            .for_module("admin")
            .into_iter()
            .map(|permission| permission.key)
            .collect();
        registered.sort();
        let mut expected: Vec<String> = ALL_ADMIN_PERMISSIONS
            .iter()
            .map(|permission| (*permission).to_owned())
            .collect();
        expected.sort();
        assert_eq!(registered, expected);

        let _ = (
            PERM_USERS_READ,
            PERM_USERS_MANAGE,
            PERM_ACCOUNTS_READ,
            PERM_FLAGS_READ,
            PERM_FLAGS_MANAGE,
            PERM_AUDIT_READ,
            PERM_BILLING_READ,
            PERM_JOBS_READ,
            PERM_JOBS_MANAGE,
            PERM_LEADS_READ,
            PERM_LEADS_EXPORT,
            PERM_MAIL_READ,
            PERM_MAIL_MANAGE,
            PERM_ADMIN_ACCESS,
        );
    })
    .await;
}

// ---------------------------------------------------------------------------
// Test 16: malformed JSON is rejected and never mutates or audits
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_16_malformed_json_is_rejected_without_audit() {
    let app = full_app();
    ensure_full_ready(&app).await;

    app.scope(async || {
        let before = admin_connection()
            .query("SELECT count(*) FROM kit_audit_events")
            .scalar::<i64>()
            .await
            .expect("audit count")
            .unwrap_or(0);

        for (method, path) in [
            ("PUT", "/admin/flags/kit.admin.malformed"),
            ("PUT", "/admin/experiments/kit.admin.malformed"),
            ("POST", "/admin/flags"),
            ("POST", "/admin/experiments"),
        ] {
            for body in ["{bad", "[1,2]", "", "null", "\"text\""] {
                let mut request = match method {
                    "PUT" => app.put(path),
                    _ => app.post(path),
                };
                request = request
                    .header("x-test-user-id", admin_header())
                    .header("x-test-platform-admin", "true")
                    .header("x-test-permissions", all_permissions_header())
                    .header("content-type", "application/json")
                    .body(body.to_owned());
                let response = request.await;
                assert_eq!(
                    response.status(),
                    StatusCode::BAD_REQUEST,
                    "{method} {path} with body {body:?}"
                );
            }
        }

        let after = admin_connection()
            .query("SELECT count(*) FROM kit_audit_events")
            .scalar::<i64>()
            .await
            .expect("audit count")
            .unwrap_or(0);
        assert_eq!(before, after, "a rejected body must not write an audit row");
    })
    .await;
}

// ---------------------------------------------------------------------------
// Test 17: malformed query filters are rejected instead of dropped
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_17_invalid_audit_query_filters_are_rejected() {
    let app = full_app();
    ensure_full_ready(&app).await;

    app.scope(async || {
        for query in [
            "?actorId=bad",
            "?accountId=not-a-uuid",
            "?from=garbage",
            "?from=2026-12-20T00:00:00Z&to=2026-12-19T00:00:00Z",
            "?page=0",
            "?perPage=-5",
        ] {
            let response = app
                .get(format!("/admin/audit{query}"))
                .header("x-test-user-id", admin_header())
                .header("x-test-platform-admin", "true")
                .header("x-test-permissions", all_permissions_header())
                .await;
            assert_eq!(
                response.status(),
                StatusCode::BAD_REQUEST,
                "GET /admin/audit{query} must be 400"
            );
        }

        for query in ["?page=0", "?adminOnly=maybe"] {
            let response = app
                .get(format!("/admin/users{query}"))
                .header("x-test-user-id", admin_header())
                .header("x-test-platform-admin", "true")
                .header("x-test-permissions", all_permissions_header())
                .await;
            assert_eq!(response.status(), StatusCode::BAD_REQUEST, "{query}");
        }

        let response = app
            .get("/admin/accounts?kind=alien")
            .header("x-test-user-id", admin_header())
            .header("x-test-platform-admin", "true")
            .header("x-test-permissions", all_permissions_header())
            .await;
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    })
    .await;
}

// ---------------------------------------------------------------------------
// Test 18: authorization is decided before body or path validation
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_18_unauthorized_callers_never_see_validation_errors() {
    let app = full_app();
    ensure_full_ready(&app).await;

    app.scope(async || {
        let regular = [
            ("x-test-user-id", user_id(REGULAR_SEED).to_string()),
            ("x-test-permissions", all_permissions_header()),
        ];

        // A body that parses as JSON but is not an object reaches the handler;
        // authorization must be decided before the body is validated.
        for body in ["[1,2]", "null", "{}"] {
            let response = app
                .put("/admin/flags/kit.admin.probe")
                .header(regular[0].0, regular[0].1.clone())
                .header(regular[1].0, regular[1].1.clone())
                .header("content-type", "application/json")
                .body(body)
                .await;
            assert_eq!(
                response.status(),
                StatusCode::FORBIDDEN,
                "body {body:?} must not leak a validation error"
            );
        }

        // Syntactically malformed JSON is rejected by the framework's body
        // validation before dispatch, which is also safe: no handler, no
        // mutation, no audit row.
        let response = app
            .put("/admin/flags/kit.admin.probe")
            .header(regular[0].0, regular[0].1.clone())
            .header(regular[1].0, regular[1].1.clone())
            .header("content-type", "application/json")
            .body("{bad")
            .await;
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);

        // Bad UUID in the path.
        let response = app
            .post("/admin/users/not-a-uuid/platform-admin")
            .header(regular[0].0, regular[0].1.clone())
            .header(regular[1].0, regular[1].1.clone())
            .json(json!({ "isPlatformAdmin": true }))
            .await;
        assert_eq!(response.status(), StatusCode::FORBIDDEN);

        // Bad rule UUID in the path.
        let response = app
            .delete("/admin/flags/kit.admin.probe/rules/not-a-uuid")
            .header(regular[0].0, regular[0].1.clone())
            .header(regular[1].0, regular[1].1.clone())
            .await;
        assert_eq!(response.status(), StatusCode::FORBIDDEN);

        // Bad failed-job UUID in the path.
        let response = app
            .post("/admin/jobs/not-a-uuid/retry")
            .header(regular[0].0, regular[0].1.clone())
            .header(regular[1].0, regular[1].1.clone())
            .json(json!({}))
            .await;
        assert_eq!(response.status(), StatusCode::FORBIDDEN);

        // Anonymous callers never get past authentication for a valid body.
        let response = app
            .post("/admin/flags")
            .header("content-type", "application/json")
            .body("{}")
            .await;
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    })
    .await;
}

// ---------------------------------------------------------------------------
// Test 19: anonymized users are never promoted, and the last admin survives
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_19_anonymized_users_and_concurrent_demotions() {
    let app = full_app();
    ensure_full_ready(&app).await;

    app.scope(async || {
        let admin = admin_connection();
        admin
            .query("UPDATE users SET is_platform_admin = (id = $1), anonymized_at = NULL")
            .bind(user_id(ADMIN_SEED).as_uuid())
            .update()
            .await
            .expect("reset platform admins");
        admin
            .query("UPDATE users SET anonymized_at = now() WHERE id = $1")
            .bind(user_id(REGULAR_SEED).as_uuid())
            .update()
            .await
            .expect("anonymize regular user");

        let promoted = app
            .post(format!(
                "/admin/users/{}/platform-admin",
                user_id(REGULAR_SEED)
            ))
            .header("x-test-user-id", admin_header())
            .header("x-test-platform-admin", "true")
            .header("x-test-permissions", all_permissions_header())
            .json(json!({ "isPlatformAdmin": true }))
            .await;
        assert_eq!(
            promoted.status(),
            StatusCode::CONFLICT,
            "an anonymized user must never become a platform admin"
        );

        admin
            .query("UPDATE users SET anonymized_at = NULL WHERE id = $1")
            .bind(user_id(REGULAR_SEED).as_uuid())
            .update()
            .await
            .expect("clear anonymized_at");

        // Two admins exist: both concurrent demotions must not both succeed.
        admin
            .query("UPDATE users SET is_platform_admin = (id = $1 OR id = $2)")
            .bind(user_id(ADMIN_SEED).as_uuid())
            .bind(user_id(REGULAR_SEED).as_uuid())
            .update()
            .await
            .expect("two platform admins");

        let service = app.resolve::<AdminService>().await;
        let actor = platform_actor();
        let (first, second) = tokio::join!(
            service.set_platform_admin(&actor, user_id(ADMIN_SEED), false),
            service.set_platform_admin(&actor, user_id(REGULAR_SEED), false),
        );
        let successes = [first.is_ok(), second.is_ok()]
            .iter()
            .filter(|ok| **ok)
            .count();
        assert_eq!(
            successes, 1,
            "exactly one demotion may win: {first:?} {second:?}"
        );
        let remaining = admin
            .query("SELECT count(*) FROM users WHERE is_platform_admin AND anonymized_at IS NULL")
            .scalar::<i64>()
            .await
            .expect("admin count")
            .unwrap_or(0);
        assert_eq!(remaining, 1, "one platform admin must remain");

        admin
            .query("UPDATE users SET is_platform_admin = (id = $1)")
            .bind(user_id(ADMIN_SEED).as_uuid())
            .update()
            .await
            .expect("restore platform admins");
    })
    .await;
}

// ---------------------------------------------------------------------------
// Test 20: the shared navigation registry never leaks admin items
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_20_navigation_registry_never_exposes_admin_items() {
    let app = full_app();
    ensure_full_ready(&app).await;

    app.scope(async || {
        let navigation = app
            .resolve::<kit_core::registries::NavigationRegistry>()
            .await;
        let owner = ActorContext::authenticated(user_id(OWNER_SEED), "Otto", "owner@example.test")
            .with_permissions([PERMISSIONS_ALL])
            .with_active_account(
                account_id(ACCOUNT_ONE),
                AccountKind::Organization,
                AccountRole::Owner,
            );
        let visible = navigation.visible_for(&owner);
        assert!(
            visible
                .iter()
                .all(|item| !item.id.starts_with("admin.")),
            "a wildcard tenant owner must not see admin navigation: {visible:?}"
        );

        let platform_admin = platform_actor();
        assert!(
            navigation
                .visible_for(&platform_admin)
                .iter()
                .all(|item| !item.id.starts_with("admin.")),
            "platform admin links come from admin_navigation_for"
        );
        assert_eq!(
            admin_navigation_for(&platform_admin, "/admin").len(),
            9,
            "the platform admin still gets all nine entries"
        );
    })
    .await;
}

// ---------------------------------------------------------------------------
// Test 21: a custom prefix drives every mutation redirect
// ---------------------------------------------------------------------------

fn prefixed_app() -> Application {
    let app_url = url("app_user", "app_pass", FULL_DB);
    let admin_url = url("migrator_admin", "migrator_pass", FULL_DB);
    let super_url = url("postgres", "postgres", FULL_DB);

    Application::configure()
        .replace_env(Env::default())
        .with_config(move |config, _| {
            config.cache.default = "memory".into();
            config.queue.default = "sync".into();
            config.database.default = "app".into();
            config
                .database
                .add_connection("app", ConnectionConfig::new(app_url).max_connections(4));
            config
                .database
                .add_connection("admin", ConnectionConfig::new(admin_url));
            config
                .database
                .add_connection("super", ConnectionConfig::new(super_url));
            config
                .database
                .add_connection("bootstrap", ConnectionConfig::new(bootstrap_url()));
        })
        .with_middleware(|middleware, _| {
            middleware.append(TestActor);
            middleware.append(laravel::inertia::middleware(AdminInertia));
        })
        .with_routing(|routing, _| {
            routing.routes(|routes| {
                register_admin_routes_with_prefix(routes, "/platform");
            });
        })
        .with_providers(|providers| {
            providers.add(AdminServiceProvider::new());
            providers.add(PhaseOneMigrations);
            providers.add(KitCoreServiceProvider);
        })
        .create()
}

#[tokio::test]
async fn test_21_custom_prefix_redirects_stay_local() {
    let app = prefixed_app();
    ensure_full_ready(&app).await;

    app.scope(async || {
        let inertia = app
            .post("/platform/flags")
            .header("x-test-user-id", admin_header())
            .header("x-test-platform-admin", "true")
            .header("x-test-permissions", all_permissions_header())
            .header("x-inertia", "true")
            .json(json!({
                "flagKey": "kit.admin.prefixed",
                "name": "Prefixed flag",
                "enabled": false,
                "rolloutPercentage": 0
            }))
            .await;
        inertia.assert_status(StatusCode::SEE_OTHER);
        assert_eq!(
            inertia.header("location"),
            Some("/platform/flags"),
            "the redirect follows the mount point"
        );

        // `x-inertia: false` is not an Inertia request: JSON, never a 303.
        let plain = app
            .put("/platform/flags/kit.admin.prefixed")
            .header("x-test-user-id", admin_header())
            .header("x-test-platform-admin", "true")
            .header("x-test-permissions", all_permissions_header())
            .header("x-inertia", "false")
            .json(json!({ "enabled": true }))
            .await;
        plain.assert_ok();
        assert_eq!(plain.json()["flag"]["enabled"], json!(true));

        let cleaned = app
            .delete("/platform/flags/kit.admin.prefixed")
            .header("x-test-user-id", admin_header())
            .header("x-test-platform-admin", "true")
            .header("x-test-permissions", all_permissions_header())
            .await;
        cleaned.assert_ok();

        assert_eq!(normalize_prefix("//evil.com"), "/evil.com");
        assert!(!normalize_prefix("//evil.com").starts_with("//"));
    })
    .await;
}

// ---------------------------------------------------------------------------
// Test 22: a failing audit insert rolls the mutation back
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_22_audit_failure_rolls_back_the_mutation() {
    let app = full_app();
    ensure_full_ready(&app).await;

    app.scope(async || {
        let admin = admin_connection();
        admin
            .query("REVOKE INSERT ON kit_audit_events FROM app_user")
            .statement()
            .await
            .expect("revoke audit insert");
        let service = app.resolve::<AdminService>().await;
        let actor = platform_actor();

        let outcome = service
            .create_flag(
                &actor,
                kit_flags::CreateFlagInput {
                    flag_key: "kit.admin.atomic".to_owned(),
                    name: "Atomic flag".to_owned(),
                    description: None,
                    enabled: true,
                    rollout_percentage: 0,
                    salt: None,
                },
            )
            .await;

        admin
            .query("GRANT SELECT, INSERT ON kit_audit_events TO app_user")
            .statement()
            .await
            .expect("restore audit insert");

        assert!(
            matches!(outcome, Err(AdminError::Audit(_)) | Err(AdminError::Database(_))),
            "an unwritable audit row must fail the mutation: {outcome:?}"
        );
        let rows = admin
            .query("SELECT count(*) FROM feature_flags WHERE flag_key = 'kit.admin.atomic'")
            .scalar::<i64>()
            .await
            .expect("flag count")
            .unwrap_or(0);
        assert_eq!(rows, 0, "the flag must have rolled back with the audit row");
        let events = admin
            .query(
                "SELECT count(*) FROM kit_audit_events
                 WHERE action = 'admin.flag.created' AND target_id = 'kit.admin.atomic'",
            )
            .scalar::<i64>()
            .await
            .expect("audit count")
            .unwrap_or(0);
        assert_eq!(events, 0, "no audit row survives the rollback");
    })
    .await;
}

// ---------------------------------------------------------------------------
// Test 23: billing read never mutates; manage allows the note
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_23_billing_note_requires_the_manage_permission() {
    let app = full_app();
    ensure_full_ready(&app).await;

    app.scope(async || {
        let body = json!({
            "accountId": account_id(ACCOUNT_ONE).to_string(),
            "subject": "Read-only probe",
            "note": "should never be written"
        });

        let manager_body = json!({
            "accountId": account_id(ACCOUNT_ONE).to_string(),
            "subject": "Manage probe",
            "note": "written by a billing manager"
        });

        let read_only = app
            .post("/admin/billing/audit-note")
            .header("x-test-user-id", admin_header())
            .header("x-test-platform-admin", "true")
            .header(
                "x-test-permissions",
                format!("{PERM_ADMIN_ACCESS},{PERM_BILLING_READ}"),
            )
            .json(body.clone())
            .await;
        assert_eq!(
            read_only.status(),
            StatusCode::FORBIDDEN,
            "admin.billing.read must never append to any table"
        );

        let manager = app
            .post("/admin/billing/audit-note")
            .header("x-test-user-id", admin_header())
            .header("x-test-platform-admin", "true")
            .header(
                "x-test-permissions",
                format!("{PERM_ADMIN_ACCESS},{PERM_BILLING_MANAGE}"),
            )
            .json(manager_body)
            .await;
        manager.assert_ok();

        let long_subject = app
            .post("/admin/billing/audit-note")
            .header("x-test-user-id", admin_header())
            .header("x-test-platform-admin", "true")
            .header(
                "x-test-permissions",
                format!("{PERM_ADMIN_ACCESS},{PERM_BILLING_MANAGE}"),
            )
            .json(json!({
                "accountId": account_id(ACCOUNT_ONE).to_string(),
                "subject": "s".repeat(201),
                "note": "note"
            }))
            .await;
        assert_eq!(
            long_subject.status(),
            StatusCode::BAD_REQUEST,
            "a subject longer than 200 characters is rejected"
        );

        let written = admin_connection()
            .query(
                "SELECT count(*) FROM kit_audit_events
                 WHERE action = 'admin.billing.note_recorded'
                   AND metadata->>'subject' IN ('Read-only probe', 'Manage probe')",
            )
            .scalar::<i64>()
            .await
            .expect("note count")
            .unwrap_or(0);
        assert_eq!(written, 1, "only the billing manager's note is written");
    })
    .await;
}

// ---------------------------------------------------------------------------
// Test 24: secrets are scrubbed in failed jobs and persisted metadata
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_24_secrets_are_scrubbed_end_to_end() {
    let app = full_app();
    ensure_full_ready(&app).await;

    app.scope(async || {
        admin_connection()
            .query(
                "INSERT INTO failed_jobs (job_id, connection, queue, payload, error, failed_at)
                 VALUES ($1, 'database', 'emails', '{}', $2, now()::timestamp)",
            )
            .bind(Uuid::now_v7().to_string())
            .bind(
                "boom: connect postgres://app:hunter2@db.local:5432/app failed; \
                 Authorization: Bearer abc.def-123; -----BEGIN PRIVATE KEY-----MIIE-----END PRIVATE KEY-----",
            )
            .statement()
            .await
            .expect("seed failing job with secrets");

        let service = app.resolve::<AdminService>().await;
        let page = service
            .jobs_page(
                &platform_actor(),
                &JobsFilter {
                    queue: Some("emails".to_owned()),
                    ..JobsFilter::default()
                },
            )
            .await
            .expect("jobs page");
        let summary = page.failed_jobs[0]
            .error_summary
            .as_deref()
            .expect("error summary");
        assert!(!summary.contains("hunter2"), "{summary}");
        assert!(!summary.contains("abc.def-123"), "{summary}");
        assert!(!summary.contains("MIIE"), "{summary}");
        assert!(summary.contains("postgres://[redacted]@db.local:5432/app"), "{summary}");
        assert!(summary.contains("[redacted-pem]"), "{summary}");

        // Audit metadata goes through the same scrubbing.
        let registry = {
            let mut registry = AuditRegistry::default();
            registry.register(Arc::new(PostgresAuditHook::new()));
            registry
        };
        let mut event = AuditEvent::new(
            "admin.test.scrub",
            json!({
                "note": "used postgres://app:hunter2@db/app and Bearer tok.123",
                "pem": "-----BEGIN CERT-----AAAA-----END CERT-----"
            }),
        );
        event.actor_id = Some(user_id(ADMIN_SEED));
        registry.dispatch(&event).await.expect("record scrubbed event");

        let metadata = admin_connection()
            .query("SELECT metadata FROM kit_audit_events WHERE id = $1")
            .bind(event.id)
            .select_one_as::<MetadataRow>()
            .await
            .expect("read metadata")
            .expect("event row")
            .metadata;
        let serialized = metadata.to_string();
        assert!(!serialized.contains("hunter2"), "{serialized}");
        assert!(!serialized.contains("tok.123"), "{serialized}");
        assert!(serialized.contains("[redacted]"), "{serialized}");
        assert!(serialized.contains("[redacted-pem]"), "{serialized}");
    })
    .await;
}

// ---------------------------------------------------------------------------
// Test 25: flag evaluation matches the flags service and fails closed
// ---------------------------------------------------------------------------

/// POST `body` to `path` as a platform administrator holding every permission.
async fn post_admin(app: &Application, path: &str, body: Value) -> laravel::testing::TestResponse {
    app.post(path)
        .header("x-test-user-id", admin_header())
        .header("x-test-platform-admin", "true")
        .header("x-test-permissions", all_permissions_header())
        .json(body)
        .await
}

#[tokio::test]
async fn test_25_flag_evaluation_matches_the_flags_service() {
    let app = full_app();
    ensure_full_ready(&app).await;

    app.scope(async || {
        let evaluate_path = "/admin/flags/evaluate";
        let flag_key = format!("admin.eval.{}", Uuid::now_v7().simple());
        let account = account_id(ACCOUNT_ONE);
        let admin_user = user_id(ADMIN_SEED);
        let regular_user = user_id(REGULAR_SEED);

        // a. Non-admin actors and partial platform admins are refused.
        let regular = app
            .post(evaluate_path)
            .header("x-test-user-id", regular_user.to_string())
            .header("x-test-permissions", all_permissions_header())
            .json(json!({ "flagKey": flag_key }))
            .await;
        assert_eq!(regular.status(), StatusCode::FORBIDDEN);

        let partial = app
            .post(evaluate_path)
            .header("x-test-user-id", admin_header())
            .header("x-test-platform-admin", "true")
            .header("x-test-permissions", PERM_USERS_READ)
            .json(json!({ "flagKey": flag_key }))
            .await;
        assert_eq!(
            partial.status(),
            StatusCode::FORBIDDEN,
            "a platform admin without admin.flags.read is refused"
        );

        // b. Authorization runs before the body is validated: a body the
        // handler would reject with `400` still answers `401`/`403`.
        let anonymous = app
            .post(evaluate_path)
            .json(json!({ "flagKey": flag_key, "accountId": "not-a-uuid" }))
            .await;
        assert_eq!(anonymous.status(), StatusCode::UNAUTHORIZED);

        let unauthorized_body = app
            .post(evaluate_path)
            .header("x-test-user-id", regular_user.to_string())
            .header("x-test-permissions", all_permissions_header())
            .json(json!({ "flagKey": flag_key, "accountId": "not-a-uuid" }))
            .await;
        assert_eq!(
            unauthorized_body.status(),
            StatusCode::FORBIDDEN,
            "a non-admin caller sees the authz failure, not a validation error"
        );

        // c. Identifier parsing.
        for (body, expected) in [
            (
                json!({ "flagKey": flag_key, "accountId": "not-a-uuid" }),
                "invalid accountId",
            ),
            (
                json!({ "flagKey": flag_key, "userId": "not-a-uuid" }),
                "invalid userId",
            ),
            (
                json!({ "flagKey": flag_key, "accountId": 7 }),
                "accountId must be a valid UUID",
            ),
            (
                json!({ "flagKey": flag_key, "userId": 7 }),
                "userId must be a valid UUID",
            ),
        ] {
            let response = post_admin(&app, evaluate_path, body).await;
            assert_eq!(response.status(), StatusCode::BAD_REQUEST, "{expected}");
            assert_eq!(response.json()["error"], json!(expected));
        }

        let missing_key = post_admin(&app, evaluate_path, json!({})).await;
        assert_eq!(missing_key.status(), StatusCode::BAD_REQUEST);
        assert_eq!(missing_key.json()["error"], json!("flagKey is required"));

        // d. A missing flag fails closed.
        let absent = post_admin(
            &app,
            evaluate_path,
            json!({ "flagKey": "kit.admin.absent.flag" }),
        )
        .await;
        absent.assert_ok();
        let body = absent.json();
        assert_eq!(body["flagKey"], json!("kit.admin.absent.flag"));
        assert_eq!(body["enabled"], json!(false));
        assert_eq!(body["reason"], json!("flag_not_found"));
        assert_eq!(body["rolloutPercentage"], json!(0));
        assert!(body["bucket"].is_null());
        assert!(body["matchedRuleScope"].is_null());

        // e. Baseline rollout.
        let created = post_admin(
            &app,
            "/admin/flags",
            json!({
                "flagKey": flag_key,
                "name": "Eval flag",
                "enabled": true,
                "rolloutPercentage": 50
            }),
        )
        .await;
        created.assert_ok();

        let flags = kit_flags::FlagsService::new();
        let baseline = post_admin(
            &app,
            evaluate_path,
            json!({
                "flagKey": flag_key,
                "accountId": account.to_string(),
                "userId": regular_user.to_string()
            }),
        )
        .await;
        baseline.assert_ok();
        let body = baseline.json();
        assert_eq!(body["flagKey"], json!(flag_key));
        assert_eq!(body["rolloutPercentage"], json!(50));
        assert!(body["matchedRuleScope"].is_null());
        let bucket = u32::try_from(body["bucket"].as_u64().expect("bucket")).expect("u32 bucket");
        assert!(bucket < 10_000, "bucket {bucket} is inside 0..10_000");
        let expected = flags
            .evaluate_for_context(&flag_key, Some(regular_user), Some(account))
            .await
            .expect("flags evaluation");
        assert_eq!(body["enabled"], json!(expected), "baseline parity");
        assert_eq!(
            body["reason"],
            json!(if expected {
                "baseline_rollout_match"
            } else {
                "baseline_rollout_miss"
            })
        );

        let repeated = post_admin(
            &app,
            evaluate_path,
            json!({
                "flagKey": flag_key,
                "accountId": account.to_string(),
                "userId": regular_user.to_string()
            }),
        )
        .await;
        assert_eq!(repeated.json()["bucket"], json!(bucket), "bucket is stable");

        // f. Account override rule.
        let account_rule = post_admin(
            &app,
            &format!("/admin/flags/{flag_key}/rules"),
            json!({
                "scopeType": "account",
                "scopeId": account.to_string(),
                "enabled": true,
                "rolloutPercentage": 100
            }),
        )
        .await;
        account_rule.assert_ok();

        let account_eval = post_admin(
            &app,
            evaluate_path,
            json!({
                "flagKey": flag_key,
                "accountId": account.to_string(),
                "userId": regular_user.to_string()
            }),
        )
        .await;
        account_eval.assert_ok();
        let body = account_eval.json();
        assert_eq!(body["matchedRuleScope"], json!("account"));
        assert_eq!(body["reason"], json!("rule_rollout_match"));
        assert_eq!(body["rolloutPercentage"], json!(100));
        assert_eq!(body["enabled"], json!(true));
        let expected = flags
            .evaluate_for_context(&flag_key, Some(regular_user), Some(account))
            .await
            .expect("flags evaluation");
        assert_eq!(body["enabled"], json!(expected), "account rule parity");

        // g. User override rule wins over the account rule.
        let user_rule = post_admin(
            &app,
            &format!("/admin/flags/{flag_key}/rules"),
            json!({
                "scopeType": "user",
                "scopeId": admin_user.to_string(),
                "enabled": true
            }),
        )
        .await;
        user_rule.assert_ok();

        let user_eval = post_admin(
            &app,
            evaluate_path,
            json!({
                "flagKey": flag_key,
                "accountId": account.to_string(),
                "userId": admin_user.to_string()
            }),
        )
        .await;
        user_eval.assert_ok();
        let body = user_eval.json();
        assert_eq!(body["matchedRuleScope"], json!("user"));
        assert_eq!(body["reason"], json!("rule_enabled"));
        assert_eq!(body["rolloutPercentage"], json!(100));
        assert_eq!(body["enabled"], json!(true));
        let expected = flags
            .evaluate_for_context(&flag_key, Some(admin_user), Some(account))
            .await
            .expect("flags evaluation");
        assert_eq!(body["enabled"], json!(expected), "user rule parity");

        // h. Omitted identifiers fall back to the actor's active account and
        // user id, which is exactly the explicit subject above.
        let defaults = app
            .post(evaluate_path)
            .header("x-test-user-id", admin_header())
            .header("x-test-platform-admin", "true")
            .header("x-test-permissions", all_permissions_header())
            .header("x-test-account-id", account.to_string())
            .header("x-test-role", "owner")
            .json(json!({ "flagKey": flag_key }))
            .await;
        defaults.assert_ok();
        assert_eq!(defaults.json(), user_eval.json());

        let blank = app
            .post(evaluate_path)
            .header("x-test-user-id", admin_header())
            .header("x-test-platform-admin", "true")
            .header("x-test-permissions", all_permissions_header())
            .header("x-test-account-id", account.to_string())
            .header("x-test-role", "owner")
            .json(json!({ "flagKey": flag_key, "accountId": "  ", "userId": null }))
            .await;
        blank.assert_ok();
        assert_eq!(blank.json(), user_eval.json());

        // i. Cleanup.
        let deleted = app
            .delete(format!("/admin/flags/{flag_key}"))
            .header("x-test-user-id", admin_header())
            .header("x-test-platform-admin", "true")
            .header("x-test-permissions", all_permissions_header())
            .await;
        deleted.assert_ok();
    })
    .await;
}

// ---------------------------------------------------------------------------
// Test 26: a subject-less evaluation never matches user or account rules
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_26_flag_evaluation_absent_subject_ignores_scoped_rules() {
    let app = full_app();
    ensure_full_ready(&app).await;

    app.scope(async || {
        let service = app.resolve::<AdminService>().await;
        let actor = platform_actor();
        let flag_key = format!("admin.absent.{}", Uuid::now_v7().simple());

        service
            .create_flag(
                &actor,
                kit_flags::CreateFlagInput {
                    flag_key: flag_key.clone(),
                    name: "Absent subject flag".to_owned(),
                    description: None,
                    enabled: false,
                    rollout_percentage: 0,
                    salt: None,
                },
            )
            .await
            .expect("create flag");

        service
            .upsert_flag_rule(
                &actor,
                &flag_key,
                kit_flags::UpsertFlagRuleInput::new(
                    kit_flags::FlagScopeType::User,
                    Some(user_id(ADMIN_SEED).as_uuid()),
                    true,
                ),
            )
            .await
            .expect("user rule");
        service
            .upsert_flag_rule(
                &actor,
                &flag_key,
                kit_flags::UpsertFlagRuleInput::new(
                    kit_flags::FlagScopeType::Account,
                    Some(account_id(ACCOUNT_ONE).as_uuid()),
                    true,
                ),
            )
            .await
            .expect("account rule");
        service
            .upsert_flag_rule(
                &actor,
                &flag_key,
                kit_flags::UpsertFlagRuleInput::new(kit_flags::FlagScopeType::Global, None, false),
            )
            .await
            .expect("global rule");

        // No subject at all: only the global rule may win. A user or account
        // rule whose `scope_id` compared equal to a `None` subject would leak a
        // scoped override to anonymous/tenant-less evaluations.
        let absent = service
            .evaluate_flag(&actor, &flag_key, None, None)
            .await
            .expect("evaluate without subject");
        assert_eq!(
            absent.matched_rule_scope.as_deref(),
            Some("global"),
            "a subject-less evaluation must fall through to the global rule: {absent:?}"
        );
        assert_eq!(absent.reason, "rule_disabled");
        assert!(!absent.enabled);

        // Account only, no user: the user rule must stay out of the way.
        let account_only = service
            .evaluate_flag(&actor, &flag_key, Some(account_id(ACCOUNT_ONE)), None)
            .await
            .expect("evaluate by account");
        assert_eq!(
            account_only.matched_rule_scope.as_deref(),
            Some("account"),
            "an account-only evaluation must match the account rule, not the user rule: \
             {account_only:?}"
        );
        assert_eq!(account_only.reason, "rule_enabled");
        assert!(account_only.enabled);

        // User only, no account: the account rule must stay out of the way.
        let user_only = service
            .evaluate_flag(&actor, &flag_key, None, Some(user_id(ADMIN_SEED)))
            .await
            .expect("evaluate by user");
        assert_eq!(
            user_only.matched_rule_scope.as_deref(),
            Some("user"),
            "a user-only evaluation must match the user rule, not the account rule: {user_only:?}"
        );
        assert_eq!(user_only.reason, "rule_enabled");
        assert!(user_only.enabled);

        service
            .delete_flag(&actor, &flag_key)
            .await
            .expect("delete flag");
        let leftover = admin_connection()
            .query("SELECT count(*) FROM feature_flags WHERE flag_key = $1")
            .bind(&flag_key)
            .scalar::<i64>()
            .await
            .expect("flag count")
            .unwrap_or(0);
        assert_eq!(leftover, 0, "the probe flag must be deleted");
    })
    .await;
}

// ---------------------------------------------------------------------------
// Test 27: public PWYW leads page, filters, and CSV export
// ---------------------------------------------------------------------------

/// One seeded `billing_public_leads` row.
struct LeadSeed {
    id: u128,
    email: &'static str,
    name: Option<&'static str>,
    plan_code: &'static str,
    currency: &'static str,
    amount_minor: i64,
    pricing_mode: &'static str,
    provider: Option<&'static str>,
    provider_checkout_id: Option<&'static str>,
    status: &'static str,
    marketing_consent: bool,
    created_at: &'static str,
}

const LEAD_SEEDS: [LeadSeed; 9] = [
    LeadSeed {
        id: 0x00ce_0000_0000_0000_0000_0000_0000_0001,
        email: "ada.paid@example.test",
        name: Some("Ada Paid"),
        plan_code: "pro",
        currency: "USD",
        amount_minor: 4_900,
        pricing_mode: "pay_what_you_want",
        provider: Some("stripe"),
        provider_checkout_id: Some("cs_paid_1"),
        status: "paid",
        marketing_consent: true,
        created_at: "2026-03-01T00:00:00Z",
    },
    LeadSeed {
        id: 0x00ce_0000_0000_0000_0000_0000_0000_0002,
        email: "bob.granted@example.test",
        name: Some("Bob Granted"),
        plan_code: "pro",
        currency: "USD",
        amount_minor: 2_900,
        pricing_mode: "fixed",
        provider: Some("stripe"),
        provider_checkout_id: Some("cs_granted_1"),
        status: "granted",
        marketing_consent: false,
        created_at: "2026-03-02T00:00:00Z",
    },
    LeadSeed {
        id: 0x00ce_0000_0000_0000_0000_0000_0000_0003,
        email: "carol.pending@example.test",
        name: Some("Carol Pending"),
        plan_code: "starter",
        currency: "USD",
        amount_minor: 0,
        pricing_mode: "pay_what_you_want",
        provider: None,
        provider_checkout_id: None,
        status: "pending",
        marketing_consent: false,
        created_at: "2026-03-03T00:00:00Z",
    },
    LeadSeed {
        id: 0x00ce_0000_0000_0000_0000_0000_0000_0004,
        email: "dave.failed@example.test",
        name: None,
        plan_code: "starter",
        currency: "BRL",
        amount_minor: 0,
        pricing_mode: "fixed",
        provider: Some("abacatepay"),
        provider_checkout_id: Some("chr_failed_1"),
        status: "failed",
        marketing_consent: false,
        created_at: "2026-03-04T00:00:00Z",
    },
    LeadSeed {
        id: 0x00ce_0000_0000_0000_0000_0000_0000_0005,
        email: "erin.paid@example.test",
        name: Some("=CMD|'/C calc'!A0"),
        plan_code: "pro",
        currency: "USD",
        amount_minor: 1_000,
        pricing_mode: "fixed",
        provider: Some("stripe"),
        provider_checkout_id: Some("cs_paid_2"),
        status: "paid",
        marketing_consent: false,
        created_at: "2026-03-05T00:00:00Z",
    },
    LeadSeed {
        id: 0x00ce_0000_0000_0000_0000_0000_0000_0006,
        email: "frank.pending@example.test",
        name: Some("+1+1"),
        plan_code: "starter",
        currency: "USD",
        amount_minor: 0,
        pricing_mode: "fixed",
        provider: None,
        provider_checkout_id: None,
        status: "pending",
        marketing_consent: false,
        created_at: "2026-03-06T00:00:00Z",
    },
    LeadSeed {
        id: 0x00ce_0000_0000_0000_0000_0000_0000_0007,
        email: "gina.pending@example.test",
        name: Some("-2"),
        plan_code: "starter",
        currency: "USD",
        amount_minor: 0,
        pricing_mode: "fixed",
        provider: None,
        provider_checkout_id: None,
        status: "pending",
        marketing_consent: false,
        created_at: "2026-03-07T00:00:00Z",
    },
    LeadSeed {
        id: 0x00ce_0000_0000_0000_0000_0000_0000_0008,
        email: "hugo.pending@example.test",
        name: Some("@SUM"),
        plan_code: "starter",
        currency: "USD",
        amount_minor: 0,
        pricing_mode: "fixed",
        provider: None,
        provider_checkout_id: None,
        status: "pending",
        marketing_consent: false,
        created_at: "2026-03-08T00:00:00Z",
    },
    LeadSeed {
        id: 0x00ce_0000_0000_0000_0000_0000_0000_0009,
        email: "percent.pending@example.test",
        name: Some("\t=1"),
        plan_code: "starter",
        currency: "USD",
        amount_minor: 0,
        pricing_mode: "fixed",
        provider: None,
        provider_checkout_id: None,
        status: "pending",
        marketing_consent: false,
        created_at: "2026-03-09T00:00:00Z",
    },
];

async fn seed_public_leads() -> laravel::Result<()> {
    let admin = admin_connection();
    admin
        .query("DELETE FROM billing_public_leads")
        .statement()
        .await?;
    for seed in LEAD_SEEDS {
        admin
            .query(
                "INSERT INTO billing_public_leads
                    (id, email, name, plan_code, currency, amount_minor, pricing_mode,
                     provider, provider_checkout_id, status, marketing_consent, created_at,
                     updated_at)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12::timestamptz,
                         $12::timestamptz)",
            )
            .bind(Uuid::from_u128(seed.id))
            .bind(seed.email)
            .bind(seed.name)
            .bind(seed.plan_code)
            .bind(seed.currency)
            .bind(seed.amount_minor)
            .bind(seed.pricing_mode)
            .bind(seed.provider)
            .bind(seed.provider_checkout_id)
            .bind(seed.status)
            .bind(seed.marketing_consent)
            .bind(seed.created_at)
            .statement()
            .await?;
    }
    Ok(())
}

async fn leads_export_audit_count() -> i64 {
    admin_connection()
        .query("SELECT count(*) FROM kit_audit_events WHERE action = 'admin.leads.exported'")
        .scalar::<i64>()
        .await
        .expect("audit count")
        .unwrap_or(0)
}

#[tokio::test]
async fn test_27_public_leads_page_filters_and_csv_export() {
    let app = full_app();
    ensure_full_ready(&app).await;

    app.scope(async || {
        seed_public_leads().await.expect("seed public leads");
        let service = app.resolve::<AdminService>().await;
        let actor = platform_actor();
        let admin = admin_connection();

        // a. Unfiltered page: counters, newest first, no PII hashes.
        let page: AdminLeadsPageProps = service
            .leads_page(&actor, &LeadsFilter::default())
            .await
            .expect("leads page");
        assert!(page.available, "the leads table exists in the full database");
        assert_eq!(page.pagination.total, 9);
        assert_eq!(page.total_leads, 9);
        assert_eq!(page.granted_count, 1);
        assert_eq!(page.paid_count, 2);
        assert_eq!(page.total_revenue_minor, 5_900);
        assert!(page.can_export);
        assert_eq!(page.leads.len(), 9);
        assert_eq!(page.leads[0].email, "percent.pending@example.test");
        assert_eq!(page.leads[0].name.as_deref(), Some("\t=1"));
        assert_eq!(page.leads[8].email, "ada.paid@example.test");
        assert!(page.leads.iter().all(|lead| lead.price_id.is_none()));

        // b. Search matches e-mail, name, and plan code.
        let by_email = service
            .leads_page(
                &actor,
                &LeadsFilter {
                    search: Some("  ada.paid  ".to_owned()),
                    ..LeadsFilter::default()
                },
            )
            .await
            .expect("search by email");
        assert_eq!(by_email.pagination.total, 1, "{by_email:?}");
        assert_eq!(by_email.leads[0].email, "ada.paid@example.test");
        assert_eq!(by_email.search.as_deref(), Some("ada.paid"));

        let by_name = service
            .leads_page(
                &actor,
                &LeadsFilter {
                    search: Some("Bob Granted".to_owned()),
                    ..LeadsFilter::default()
                },
            )
            .await
            .expect("search by name");
        assert_eq!(by_name.pagination.total, 1);

        let by_plan = service
            .leads_page(
                &actor,
                &LeadsFilter {
                    search: Some("pro".to_owned()),
                    ..LeadsFilter::default()
                },
            )
            .await
            .expect("search by plan code");
        assert_eq!(by_plan.pagination.total, 3, "{by_plan:?}");

        // A wildcard is a literal in a search term, not a match-anything.
        let wildcard = service
            .leads_page(
                &actor,
                &LeadsFilter {
                    search: Some("%".to_owned()),
                    ..LeadsFilter::default()
                },
            )
            .await
            .expect("search for a literal percent");
        assert_eq!(wildcard.pagination.total, 0, "{wildcard:?}");

        // c. Status filter is case-insensitive and validated.
        let paid = service
            .leads_page(
                &actor,
                &LeadsFilter {
                    status: Some("PAID".to_owned()),
                    ..LeadsFilter::default()
                },
            )
            .await
            .expect("status filter");
        assert_eq!(paid.pagination.total, 2);
        assert!(paid.leads.iter().all(|lead| lead.status == "paid"));
        assert_eq!(paid.status_filter.as_deref(), Some("paid"));

        let invalid = service
            .leads_page(
                &actor,
                &LeadsFilter {
                    status: Some("refunded".to_owned()),
                    ..LeadsFilter::default()
                },
            )
            .await
            .expect_err("an unknown status must be refused");
        assert_eq!(invalid.status_code(), StatusCode::BAD_REQUEST);

        // d. Paging, including an out-of-range trailing page.
        let second = service
            .leads_page(
                &actor,
                &LeadsFilter {
                    page: Some(2),
                    per_page: Some(4),
                    ..LeadsFilter::default()
                },
            )
            .await
            .expect("second page");
        assert_eq!(second.leads.len(), 4);
        assert_eq!(second.pagination.total, 9);
        assert_eq!(second.pagination.total_pages, 3);
        assert_eq!(second.leads[0].email, "erin.paid@example.test");

        let beyond = service
            .leads_page(
                &actor,
                &LeadsFilter {
                    page: Some(99),
                    per_page: Some(4),
                    ..LeadsFilter::default()
                },
            )
            .await
            .expect("out-of-range page");
        assert!(beyond.leads.is_empty());
        assert_eq!(beyond.pagination.total, 9, "the true total is still reported");

        // e. HTTP: authorization comes before any filter handling.
        let anonymous = app.get("/admin/leads").header("x-inertia", "true").await;
        assert_eq!(anonymous.status(), StatusCode::UNAUTHORIZED);

        let tenant_owner = app
            .get("/admin/leads")
            .header("x-test-user-id", user_id(OWNER_SEED).to_string())
            .header("x-test-permissions", PERMISSIONS_ALL)
            .header("x-test-account-id", account_id(ACCOUNT_ONE).to_string())
            .header("x-test-role", "owner")
            .header("x-inertia", "true")
            .await;
        assert_eq!(tenant_owner.status(), StatusCode::FORBIDDEN);

        let without_leads_read = app
            .get("/admin/leads")
            .header("x-test-user-id", admin_header())
            .header("x-test-platform-admin", "true")
            .header("x-test-permissions", PERM_AUDIT_READ)
            .header("x-inertia", "true")
            .await;
        assert_eq!(without_leads_read.status(), StatusCode::FORBIDDEN);

        let without_leads_read_invalid_query = app
            .get("/admin/leads?page=0")
            .header("x-test-user-id", admin_header())
            .header("x-test-platform-admin", "true")
            .header("x-test-permissions", PERM_AUDIT_READ)
            .header("x-inertia", "true")
            .await;
        assert_eq!(
            without_leads_read_invalid_query.status(),
            StatusCode::FORBIDDEN,
            "authorization must run before query validation on /admin/leads"
        );

        let tenant_owner_invalid_query = app
            .get("/admin/leads?page=0")
            .header("x-test-user-id", user_id(OWNER_SEED).to_string())
            .header("x-test-permissions", PERMISSIONS_ALL)
            .header("x-test-account-id", account_id(ACCOUNT_ONE).to_string())
            .header("x-test-role", "owner")
            .header("x-inertia", "true")
            .await;
        assert_eq!(
            tenant_owner_invalid_query.status(),
            StatusCode::FORBIDDEN,
            "non-admin callers sending invalid query params must get 403, not 400"
        );

        let reader_only = app
            .get("/admin/leads")
            .header("x-test-user-id", admin_header())
            .header("x-test-platform-admin", "true")
            .header("x-test-permissions", PERM_LEADS_READ)
            .header("x-inertia", "true")
            .await;
        reader_only.assert_ok();
        assert_eq!(reader_only.json()["props"]["canExport"], json!(false));

        let reader_export = app
            .get("/admin/leads/export.csv")
            .header("x-test-user-id", admin_header())
            .header("x-test-platform-admin", "true")
            .header("x-test-permissions", PERM_LEADS_READ)
            .await;
        assert_eq!(
            reader_export.status(),
            StatusCode::FORBIDDEN,
            "admin.leads.read must never export"
        );

        // The permissions are independent in the other direction too: an
        // exporter without `admin.leads.read` may still download the CSV.
        let exporter = app
            .get("/admin/leads/export.csv")
            .header("x-test-user-id", admin_header())
            .header("x-test-platform-admin", "true")
            .header("x-test-permissions", PERM_LEADS_EXPORT)
            .await;
        exporter.assert_ok();
        let exporter_page = app
            .get("/admin/leads")
            .header("x-test-user-id", admin_header())
            .header("x-test-platform-admin", "true")
            .header("x-test-permissions", PERM_LEADS_EXPORT)
            .header("x-inertia", "true")
            .await;
        assert_eq!(
            exporter_page.status(),
            StatusCode::FORBIDDEN,
            "admin.leads.export must not open the leads page"
        );

        // f. HTTP page: filters are echoed and PII hashes never serialized.
        let filtered = app
            .get("/admin/leads?q=ada.paid&status=paid")
            .header("x-test-user-id", admin_header())
            .header("x-test-platform-admin", "true")
            .header("x-test-permissions", all_permissions_header())
            .header("x-inertia", "true")
            .await;
        filtered.assert_ok();
        let props = filtered.json();
        assert_eq!(props["component"], "Admin/Leads");
        assert_eq!(props["props"]["pagination"]["total"], json!(1));
        assert_eq!(props["props"]["search"], json!("ada.paid"));
        assert_eq!(props["props"]["statusFilter"], json!("paid"));
        let lead = &props["props"]["leads"][0];
        assert_eq!(lead["email"], json!("ada.paid@example.test"));
        assert_eq!(lead["amountMinor"], json!(4_900));
        assert_eq!(lead["marketingConsent"], json!(true));
        for absent in ["downloadTokenHash", "ipHash"] {
            assert!(lead.get(absent).is_none(), "{absent} must not be exposed");
        }
        assert_eq!(lead["priceId"], json!(null));

        // g. CSV export: headers, RFC 4180 body, neutralized formulas, audit.
        let audit_before = leads_export_audit_count().await;
        let csv = app
            .get("/admin/leads/export.csv")
            .header("x-test-user-id", admin_header())
            .header("x-test-platform-admin", "true")
            .header("x-test-permissions", all_permissions_header())
            .await;
        csv.assert_ok();
        csv.assert_header("content-type", "text/csv; charset=utf-8");
        csv.assert_header("content-disposition", "attachment; filename=\"leads.csv\"");
        csv.assert_header("x-content-type-options", "nosniff");
        csv.assert_header("cache-control", "no-store");
        let body = csv.text();
        assert!(
            body.starts_with(
                "id,email,name,plan_code,currency,amount_minor,pricing_mode,provider,status,\
marketing_consent,created_at\r\n"
            ),
            "{body}"
        );
        assert_eq!(body.matches('\n').count(), 10, "header plus nine leads");
        for neutralized in ["'=CMD|'/C calc'!A0", "'+1+1", "'-2", "'@SUM", "'\t=1"] {
            assert!(body.contains(neutralized), "{neutralized:?} not neutralized: {body}");
        }
        assert!(!body.contains("\"=CMD"), "an injection cell must not stay live");
        assert_eq!(
            leads_export_audit_count().await,
            audit_before + 1,
            "every export is audited"
        );
        let row_count = admin
            .query(
                "SELECT metadata->>'rowCount' FROM kit_audit_events
                 WHERE action = 'admin.leads.exported'
                 ORDER BY occurred_at DESC, id DESC
                 LIMIT 1",
            )
            .scalar::<String>()
            .await
            .expect("audit rowCount");
        assert_eq!(row_count.as_deref(), Some("9"));
        let target_type = admin
            .query(
                "SELECT target_type FROM kit_audit_events
                 WHERE action = 'admin.leads.exported'
                 ORDER BY occurred_at DESC, id DESC
                 LIMIT 1",
            )
            .scalar::<String>()
            .await
            .expect("audit target type");
        assert_eq!(target_type.as_deref(), Some("leads"));

        // A filtered export writes only the matching leads and its own count.
        let paid_csv = app
            .get("/admin/leads/export.csv?status=paid")
            .header("x-test-user-id", admin_header())
            .header("x-test-platform-admin", "true")
            .header("x-test-permissions", all_permissions_header())
            .await;
        paid_csv.assert_ok();
        assert_eq!(paid_csv.text().matches('\n').count(), 3);

        let invalid_export = app
            .get("/admin/leads/export.csv?status=refunded")
            .header("x-test-user-id", admin_header())
            .header("x-test-platform-admin", "true")
            .header("x-test-permissions", all_permissions_header())
            .await;
        assert_eq!(invalid_export.status(), StatusCode::BAD_REQUEST);
    })
    .await;
}

// ---------------------------------------------------------------------------
// Test 28: failed job retry requires jobs.manage and is audited
// ---------------------------------------------------------------------------

/// The `target_type`/`target_id` pair of one audit row.
#[derive(Debug, db::FromRow)]
struct RetriedAuditRow {
    target_type: Option<String>,
    target_id: Option<String>,
}

/// Seed one retained failed job and return its id.
async fn seed_failed_job(job_id: Uuid) -> laravel::Result<()> {
    admin_connection()
        .query(
            "INSERT INTO failed_jobs (job_id, connection, queue, payload, error, failed_at)
             VALUES ($1, 'database', 'default', $2, 'boom', now()::timestamp)",
        )
        .bind(job_id.to_string())
        .bind(
            json!({
                "version": 1,
                "id": job_id.to_string(),
                "job": "Kit\\Jobs\\Broken",
                "data": { "probe": true },
                "dispatched_at": 1_767_225_600_i64,
            })
            .to_string(),
        )
        .statement()
        .await?;
    Ok(())
}

async fn failed_job_retry_audit_count() -> i64 {
    admin_connection()
        .query("SELECT count(*) FROM kit_audit_events WHERE action = 'admin.job.retried'")
        .scalar::<i64>()
        .await
        .expect("audit count")
        .unwrap_or(0)
}

#[tokio::test]
async fn test_28_failed_job_retry_requires_manage_and_is_audited() {
    let app = full_app_with_database_queue();
    ensure_full_ready(&app).await;

    app.scope(async || {
        let admin = admin_connection();
        let job_id = Uuid::now_v7();
        seed_failed_job(job_id).await.expect("seed failed job");

        // a. `canRetry` follows admin.jobs.manage, not admin.jobs.read.
        let reader = app
            .get("/admin/jobs")
            .header("x-test-user-id", admin_header())
            .header("x-test-platform-admin", "true")
            .header("x-test-permissions", PERM_JOBS_READ)
            .header("x-inertia", "true")
            .await;
        reader.assert_ok();
        assert_eq!(reader.json()["props"]["canRetry"], json!(false));

        let manager = app
            .get("/admin/jobs")
            .header("x-test-user-id", admin_header())
            .header("x-test-platform-admin", "true")
            .header(
                "x-test-permissions",
                format!("{PERM_JOBS_READ},{PERM_JOBS_MANAGE}"),
            )
            .header("x-inertia", "true")
            .await;
        manager.assert_ok();
        assert_eq!(manager.json()["props"]["canRetry"], json!(true));

        // b. Authorization is decided before the id is parsed.
        let read_only = app
            .post(format!("/admin/jobs/{job_id}/retry"))
            .header("x-test-user-id", admin_header())
            .header("x-test-platform-admin", "true")
            .header("x-test-permissions", PERM_JOBS_READ)
            .json(json!({}))
            .await;
        assert_eq!(read_only.status(), StatusCode::FORBIDDEN);

        let anonymous = app
            .post(format!("/admin/jobs/{job_id}/retry"))
            .json(json!({}))
            .await;
        assert_eq!(anonymous.status(), StatusCode::UNAUTHORIZED);

        let malformed = app
            .post("/admin/jobs/not-a-uuid/retry")
            .header("x-test-user-id", admin_header())
            .header("x-test-platform-admin", "true")
            .header("x-test-permissions", all_permissions_header())
            .json(json!({}))
            .await;
        assert_eq!(malformed.status(), StatusCode::BAD_REQUEST);

        // c. An unknown id is a 404 and adds no audit row.
        let audit_before = failed_job_retry_audit_count().await;
        let unknown = Uuid::now_v7();
        let missing = app
            .post(format!("/admin/jobs/{unknown}/retry"))
            .header("x-test-user-id", admin_header())
            .header("x-test-platform-admin", "true")
            .header("x-test-permissions", all_permissions_header())
            .json(json!({}))
            .await;
        assert_eq!(missing.status(), StatusCode::NOT_FOUND);
        assert_eq!(
            failed_job_retry_audit_count().await,
            audit_before,
            "a missing failed job must not be audited as retried"
        );

        // d. A valid id is requeued, removed from `failed_jobs`, and audited.
        let retried = app
            .post(format!("/admin/jobs/{job_id}/retry"))
            .header("x-test-user-id", admin_header())
            .header("x-test-platform-admin", "true")
            .header("x-test-permissions", all_permissions_header())
            .json(json!({}))
            .await;
        retried.assert_ok();
        assert_eq!(retried.json()["ok"], json!(true));
        assert_eq!(retried.json()["jobId"], json!(job_id.to_string()));

        let remaining = admin
            .query("SELECT count(*) FROM failed_jobs WHERE job_id = $1")
            .bind(job_id.to_string())
            .scalar::<i64>()
            .await
            .expect("failed job count")
            .unwrap_or(0);
        assert_eq!(remaining, 0, "a retried job leaves the failed job table");

        let requeued = admin
            .query("SELECT payload FROM jobs WHERE payload LIKE '%' || $1 || '%'")
            .bind(job_id.to_string())
            .scalar::<String>()
            .await
            .expect("requeued payload");
        assert!(
            requeued.is_some_and(|payload| payload.contains(&job_id.to_string())),
            "the retried job must be pushed back onto the queue"
        );

        assert_eq!(
            failed_job_retry_audit_count().await,
            audit_before + 1,
            "a retry is audited"
        );
        let retried_target = admin
            .query(
                "SELECT target_type, target_id FROM kit_audit_events
                 WHERE action = 'admin.job.retried'
                 ORDER BY occurred_at DESC, id DESC
                 LIMIT 1",
            )
            .select_one_as::<RetriedAuditRow>()
            .await
            .expect("audit row")
            .expect("one audit row");
        assert_eq!(retried_target.target_type.as_deref(), Some("failed_job"));
        let expected_target = job_id.to_string();
        assert_eq!(
            retried_target.target_id.as_deref(),
            Some(expected_target.as_str())
        );

        // e. An Inertia retry redirects back to the jobs page.
        let second_job = Uuid::now_v7();
        seed_failed_job(second_job).await.expect("seed second job");
        let inertia = app
            .post(format!("/admin/jobs/{second_job}/retry"))
            .header("x-test-user-id", admin_header())
            .header("x-test-platform-admin", "true")
            .header("x-test-permissions", all_permissions_header())
            .header("x-inertia", "true")
            .json(json!({}))
            .await;
        assert_eq!(inertia.status(), StatusCode::SEE_OTHER);
        inertia.assert_redirect_to("/admin/jobs");
    })
    .await;
}

// ---------------------------------------------------------------------------
// Test 26: email templates FORCE RLS and HTTP CRUD + test send
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_26_email_templates_rls_and_http_crud() {
    let app = full_app();
    ensure_full_ready(&app).await;

    app.scope(async || {
        let admin = admin_connection();
        let app_conn = db::default_connection().expect("app connection");

        // 1. FORCE RLS is enabled on `kit_email_templates`.
        let rls_flags = admin
            .query(
                "SELECT relrowsecurity, relforcerowsecurity
                 FROM pg_class
                 WHERE relname = 'kit_email_templates'",
            )
            .select_one_as::<(bool, bool)>()
            .await
            .expect("pg_class query")
            .expect("kit_email_templates table exists");
        assert_eq!(
            rls_flags,
            (true, true),
            "kit_email_templates must have ENABLE and FORCE ROW LEVEL SECURITY"
        );

        // 2. GET /admin/mail enforces PERM_MAIL_READ and renders built-in defaults.
        let forbidden_get = app
            .get("/admin/mail")
            .header("x-test-user-id", admin_header())
            .header("x-test-platform-admin", "true")
            .header("x-test-permissions", PERM_ADMIN_ACCESS)
            .header("x-inertia", "true")
            .await;
        assert_eq!(forbidden_get.status(), StatusCode::FORBIDDEN);

        let mail_page = app
            .get("/admin/mail")
            .header("x-test-user-id", admin_header())
            .header("x-test-platform-admin", "true")
            .header("x-test-permissions", PERM_MAIL_READ)
            .header("x-inertia", "true")
            .await;
        mail_page.assert_ok();
        let page_json = mail_page.json();
        assert_eq!(page_json["component"], json!("Admin/Mail"));
        assert!(
            page_json["props"]["templates"]
                .as_array()
                .is_some_and(|templates| !templates.is_empty()),
            "GET /admin/mail must include built-in defaults: {page_json}"
        );

        // 3. POST /admin/mail/preview escapes XSS and reports unknown variables.
        let preview = app
            .post("/admin/mail/preview")
            .header("x-test-user-id", admin_header())
            .header("x-test-platform-admin", "true")
            .header("x-test-permissions", PERM_MAIL_READ)
            .json(json!({
                "templateKey": "welcome",
                "locale": "en",
                "subject": "Hi {{user_name}} {{mystery_var}}",
                "bodyMarkdown": "<script>alert(1)</script>\n\nHello {{user_name}}!",
                "variables": {
                    "user_name": "<img src=x onerror=\"boom()\">"
                }
            }))
            .await;
        preview.assert_ok();
        let preview_json = preview.json();
        let html = preview_json["html"].as_str().expect("preview html");
        assert!(!html.contains("<script>"), "{html}");
        assert!(!html.contains("<img"), "{html}");
        assert!(html.contains("&lt;script&gt;alert(1)&lt;/script&gt;"), "{html}");
        assert_eq!(preview_json["unknownVariables"], json!(["mystery_var"]));

        // 4. PUT /admin/mail/templates enforces PERM_MAIL_MANAGE and audits upserts.
        let read_only_put = app
            .put("/admin/mail/templates")
            .header("x-test-user-id", admin_header())
            .header("x-test-platform-admin", "true")
            .header("x-test-permissions", PERM_MAIL_READ)
            .json(json!({
                "templateKey": "welcome",
                "locale": "en",
                "subject": "Blocked",
                "bodyMarkdown": "Blocked",
                "enabled": true
            }))
            .await;
        assert_eq!(read_only_put.status(), StatusCode::FORBIDDEN);

        let updated_before = admin
            .query("SELECT count(*) FROM kit_audit_events WHERE action = $1")
            .bind(AUDIT_ACTION_MAIL_TEMPLATE_UPDATED)
            .scalar::<i64>()
            .await
            .expect("audit updated before")
            .unwrap_or(0);

        let enabled_upsert = app
            .put("/admin/mail/templates")
            .header("x-test-user-id", admin_header())
            .header("x-test-platform-admin", "true")
            .header("x-test-permissions", PERM_MAIL_MANAGE)
            .json(json!({
                "templateKey": "welcome",
                "locale": "en",
                "subject": "Custom Welcome {{app_name}}",
                "bodyMarkdown": "Hello {{user_name}}!",
                "enabled": true
            }))
            .await;
        enabled_upsert.assert_ok();
        let enabled_id = Uuid::parse_str(
            enabled_upsert.json()["template"]["id"]
                .as_str()
                .expect("enabled template id"),
        )
        .expect("enabled template uuid");

        let disabled_upsert = app
            .put("/admin/mail/templates")
            .header("x-test-user-id", admin_header())
            .header("x-test-platform-admin", "true")
            .header("x-test-permissions", PERM_MAIL_MANAGE)
            .json(json!({
                "templateKey": "welcome",
                "locale": "pt-BR",
                "subject": "Bem-vindo desativado {{app_name}}",
                "bodyMarkdown": "Oi {{user_name}}!",
                "enabled": false
            }))
            .await;
        disabled_upsert.assert_ok();
        let disabled_id = Uuid::parse_str(
            disabled_upsert.json()["template"]["id"]
                .as_str()
                .expect("disabled template id"),
        )
        .expect("disabled template uuid");

        let updated_after = admin
            .query("SELECT count(*) FROM kit_audit_events WHERE action = $1")
            .bind(AUDIT_ACTION_MAIL_TEMPLATE_UPDATED)
            .scalar::<i64>()
            .await
            .expect("audit updated after")
            .unwrap_or(0);
        assert_eq!(updated_after, updated_before + 2);

        // 5. Unscoped app_user sees only enabled=TRUE rows; writes are denied by RLS.
        let visible_ids = app_conn
            .query("SELECT id FROM kit_email_templates WHERE id IN ($1, $2)")
            .bind(enabled_id)
            .bind(disabled_id)
            .select_as::<Uuid>()
            .await
            .expect("app_user select");
        assert_eq!(visible_ids, vec![enabled_id]);

        let blocked_insert = format!(
            "INSERT INTO kit_email_templates (id, template_key, locale, subject, body_markdown, enabled) \
             VALUES ('{}', 'magic_link', 'en', 'Hijack', 'Body', true)",
            Uuid::now_v7()
        );
        assert_statement_fails_with_42501(&app_conn, &blocked_insert).await;

        let updated_enabled_rows = app_conn
            .query("UPDATE kit_email_templates SET subject = 'Hijack' WHERE id = $1")
            .bind(enabled_id)
            .update()
            .await
            .expect("app_user update enabled");
        assert_eq!(updated_enabled_rows, 0);

        let updated_disabled_rows = app_conn
            .query("UPDATE kit_email_templates SET subject = 'Hijack' WHERE id = $1")
            .bind(disabled_id)
            .update()
            .await
            .expect("app_user update disabled");
        assert_eq!(updated_disabled_rows, 0);

        let deleted_enabled_rows = app_conn
            .query("DELETE FROM kit_email_templates WHERE id = $1")
            .bind(enabled_id)
            .update()
            .await
            .expect("app_user delete enabled");
        assert_eq!(deleted_enabled_rows, 0);

        let deleted_disabled_rows = app_conn
            .query("DELETE FROM kit_email_templates WHERE id = $1")
            .bind(disabled_id)
            .update()
            .await
            .expect("app_user delete disabled");
        assert_eq!(deleted_disabled_rows, 0);

        // 6. POST /admin/mail/test with PERM_MAIL_MANAGE succeeds via log mailer and audits.
        let test_sent_before = admin
            .query("SELECT count(*) FROM kit_audit_events WHERE action = $1")
            .bind(AUDIT_ACTION_MAIL_TEMPLATE_TEST_SENT)
            .scalar::<i64>()
            .await
            .expect("audit test sent before")
            .unwrap_or(0);

        let sent = app
            .post("/admin/mail/test")
            .header("x-test-user-id", admin_header())
            .header("x-test-platform-admin", "true")
            .header("x-test-permissions", PERM_MAIL_MANAGE)
            .json(json!({
                "to": "ada@example.test",
                "templateKey": "welcome",
                "locale": "en"
            }))
            .await;
        sent.assert_ok();
        let sent_json = sent.json();
        assert_eq!(sent_json["ok"], json!(true));
        assert_eq!(sent_json["result"]["to"], json!("ada@example.test"));
        assert_eq!(sent_json["result"]["templateKey"], json!("welcome"));
        assert_eq!(sent_json["result"]["locale"], json!("en"));

        let test_sent_after = admin
            .query("SELECT count(*) FROM kit_audit_events WHERE action = $1")
            .bind(AUDIT_ACTION_MAIL_TEMPLATE_TEST_SENT)
            .scalar::<i64>()
            .await
            .expect("audit test sent after")
            .unwrap_or(0);
        assert_eq!(test_sent_after, test_sent_before + 1);

        // Clean up inserted overrides so shared test DB stays tidy.
        let actor = platform_actor();
        with_platform_admin_tx(&actor, async |tx| {
            tx.query("DELETE FROM kit_email_templates WHERE id IN ($1, $2)")
                .bind(enabled_id)
                .bind(disabled_id)
                .statement()
                .await
                .map_err(|error| AdminError::from_db_error(&error))
        })
        .await
        .expect("cleanup email templates");
    })
    .await;
}
