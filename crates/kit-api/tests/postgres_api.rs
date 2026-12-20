//! Dual-role PostgreSQL 17 integration coverage for `kit-api`.
//!
//! Every runtime call (service, principal resolver, rate limiter, middleware,
//! hooks, and HTTP handlers) runs as the least-privilege `app_user` role
//! (`NOBYPASSRLS NOINHERIT`). Administrative verification and backdating use the
//! `migrator_admin` (`BYPASSRLS`) connection.
//!
//! Run with:
//! `KIT_PG_PORT=55452 cargo test -p kit-api --test postgres_api -- --nocapture --test-threads=1`

#![allow(clippy::too_many_lines)]

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;
use std::sync::Arc;

use async_trait::async_trait;
use kit_api::{
    API_TYPE_FILES, AccountPrincipalResolver, ApiAuditHook, ApiConfig, ApiError, ApiKeyAuthContext,
    ApiKeyDto, ApiKeyEnvironment, ApiKeyId, ApiKeyService, ApiPrivacyHook, ApiRouteSpec,
    ApiServiceProvider, AuthenticateApiKey,
    CreateApiKeyInput, HttpMethod, OpenApiRegistryExt, OpenApiResponseSpec, PERMISSION_MANAGE,
    PERMISSION_READ, PostgresAccountPrincipalResolver, PostgresRateLimiter, RateLimitConfig,
    RateLimitRequest, RateLimitScope, RateLimiter, export_api_types, generate_api_key,
    hash_api_key, parse_api_key, register_api_routes, register_web_routes, verify_key_hash,
};
use kit_core::exports::{CORE_TYPE_FILES, export_core_types};
use kit_core::extensions::{
    AuditRegistry, PrivacyExportBundle, PrivacyHook, PrivacyOperationReport, PrivacySubject,
};
use kit_core::i18n::IsoDateTime;
use kit_core::mail::{
    AuthMailError, AuthMailer, EmailVerificationMail, MagicLinkMail, OrgInvitationMail,
    PasswordResetMail,
};
use kit_core::tenancy::{
    AccountId, AccountKind, AccountRole, ActorContext, TenantContext, UserId, with_tenant_tx,
};
use kit_tenancy::{
    PostgresRoleConfig, RbacService, RoleCatalog, TENANCY_PERMISSIONS, TenancyConfig, TenancyService,
    bootstrap_postgres_roles, run_migrations,
};
use laravel::Application;
use laravel::config::database::ConnectionConfig;
use laravel::config::{Config, Env};
use laravel::crypt::{Cipher, Encrypter};
use laravel::db;
use laravel::foundation::ServiceProvider;
use laravel::http::{Json, Middleware, Next, Request, Response, StatusCode};
use laravel::testing::{MakesConsoleRequests, MakesHttpRequests};
use serde_json::{Value, json};
use tempfile::TempDir;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::{Mutex as AsyncMutex, OnceCell};
use uuid::Uuid;

const DB_NAME: &str = "kit_api_mcp_test";


static PG_LOCK: AsyncMutex<()> = AsyncMutex::const_new(());
static SCHEMA_READY: OnceCell<()> = OnceCell::const_new();

fn pg_port() -> String {
    std::env::var("KIT_PG_PORT")
        .ok()
        .map(|port| port.trim().to_owned())
        .filter(|port| !port.is_empty())
        .unwrap_or_else(|| "55451".to_owned())
}

fn app_db_url() -> String {
    format!("postgres://app_user:app_pass@127.0.0.1:{}/{}", pg_port(), DB_NAME)
}

fn admin_db_url() -> String {
    format!(
        "postgres://migrator_admin:migrator_pass@127.0.0.1:{}/{}",
        pg_port(),
        DB_NAME
    )
}

fn super_db_url() -> String {
    format!(
        "postgres://postgres:postgres@127.0.0.1:{}/{}",
        pg_port(),
        DB_NAME
    )
}

fn configure_db(config: &mut Config, max_connections: u32) {
    config.app.key = Some(Encrypter::generate_key(Cipher::Aes256Cbc));
    config.cache.default = "memory".into();
    config.queue.default = "sync".into();
    config.database.default = "app".into();
    config.database.add_connection(
        "app",
        ConnectionConfig::new(app_db_url()).max_connections(max_connections),
    );
    config
        .database
        .add_connection("admin", ConnectionConfig::new(admin_db_url()));
    config
        .database
        .add_connection("superuser", ConnectionConfig::new(super_db_url()));
}

fn base_builder(max_connections: u32) -> laravel::foundation::ApplicationBuilder {
    Application::configure()
        .replace_env(Env::default())
        .with_config(move |config, _| configure_db(config, max_connections))
}

fn db_app() -> Application {
    base_builder(4)
        .with_migrations(kit_api::migrations())
        .create()
}

fn service_with_config(config: ApiConfig) -> ApiKeyService {
    let resolver = Arc::new(PostgresAccountPrincipalResolver::new(
        config.permission_guard.clone(),
    ));
    let limiter = Arc::new(PostgresRateLimiter::new(config.rate_limit.clone()));
    ApiKeyService::new(config, resolver, limiter)
}

fn default_service() -> ApiKeyService {
    service_with_config(ApiConfig::default())
}

async fn ensure_schema(app: &Application) {
    SCHEMA_READY
        .get_or_init(|| async {
            app.scope(async || {
                bootstrap_postgres_roles(&super_db_url(), &PostgresRoleConfig::default(), true)
                    .await
                    .expect("bootstrap postgres roles");
                run_migrations(&admin_db_url())
                    .await
                    .expect("tenancy + rbac migrations");
            })
            .await;
            app.command("migrate --database admin --force")
                .await
                .assert_successful();
        })
        .await;
}

#[derive(Debug, Default)]
struct NoopMailer;

#[async_trait]
impl AuthMailer for NoopMailer {
    async fn send_verification(&self, _mail: &EmailVerificationMail) -> Result<(), AuthMailError> {
        Ok(())
    }

    async fn send_password_reset(&self, _mail: &PasswordResetMail) -> Result<(), AuthMailError> {
        Ok(())
    }

    async fn send_magic_link(&self, _mail: &MagicLinkMail) -> Result<(), AuthMailError> {
        Ok(())
    }

    async fn send_org_invitation(&self, _mail: &OrgInvitationMail) -> Result<(), AuthMailError> {
        Ok(())
    }
}

fn tenancy_service() -> TenancyService {
    let owner_permissions: Vec<String> = TENANCY_PERMISSIONS
        .iter()
        .map(|permission| (*permission).to_owned())
        .chain([
            PERMISSION_READ.to_owned(),
            PERMISSION_MANAGE.to_owned(),
        ])
        .collect();
    let admin_permissions: Vec<String> = owner_permissions
        .iter()
        .filter(|permission| permission.as_str() != "account.delete")
        .cloned()
        .collect();
    let catalog = RoleCatalog::default()
        .with_role("owner", owner_permissions)
        .with_role("admin", admin_permissions);
    let config = TenancyConfig::default().with_role_catalog(catalog);
    let rbac = RbacService::new(config.permission_guard.clone()).expect("rbac service");
    TenancyService::new(config, rbac)
}

async fn create_org_owner(
    tenancy: &TenancyService,
    email: &str,
    name: &str,
    slug: &str,
) -> (AccountId, UserId) {
    let signup = tenancy.signup(email, name).await.expect("signup");
    let account = tenancy
        .create_organization(signup.user_id, name, slug)
        .await
        .expect("create organization");
    (account.id, signup.user_id)
}

async fn invite_member(
    tenancy: &TenancyService,
    account_id: AccountId,
    actor: UserId,
    inviter_name: &str,
    email: &str,
    name: &str,
    role: &AccountRole,
) -> UserId {
    let mailer = NoopMailer;
    let invitation = tenancy
        .create_invitation(
            account_id,
            actor,
            inviter_name,
            email,
            role,
            &mailer,
        )
        .await
        .expect("create invitation");
    let signup = tenancy.signup(email, name).await.expect("signup invitee");
    tenancy
        .accept_invitation(
            account_id,
            signup.user_id,
            invitation.raw_token.expose_secret(),
        )
        .await
        .expect("accept invitation");
    signup.user_id
}

async fn resolved_actor(account_id: AccountId, user_id: UserId) -> ActorContext {
    let resolver = PostgresAccountPrincipalResolver::default();
    let principal = resolver
        .resolve_principal(user_id, account_id)
        .await
        .expect("resolve principal")
        .expect("principal exists");
    ActorContext::authenticated(principal.user_id, principal.name, principal.email)
        .with_email_verified_at(principal.email_verified_at)
        .with_locale(principal.locale)
        .with_active_account(
            principal.account_id,
            principal.account_kind,
            principal.role,
        )
        .with_permissions(principal.permissions)
}

fn create_input(name: &str, scopes: &[&str]) -> CreateApiKeyInput {
    CreateApiKeyInput {
        name: name.to_owned(),
        environment: ApiKeyEnvironment::Live,
        scopes: scopes.iter().map(|scope| (*scope).to_owned()).collect(),
        rate_limit_per_minute: None,
        expires_at: None,
    }
}

fn sqlstate(error: &laravel::Error) -> Option<String> {
    error
        .downcast_ref::<db::DatabaseError>()?
        .as_server_error()?
        .code
        .clone()
}

#[derive(Debug, Clone, Copy)]
struct FixedSessionActor {
    account_id: AccountId,
    user_id: UserId,
}

impl Middleware for FixedSessionActor {
    async fn handle(&self, mut request: Request, next: Next) -> laravel::Result<Response> {
        let actor = ActorContext::authenticated(self.user_id, "Session", "session@example.test")
            .with_active_account(
                self.account_id,
                AccountKind::Organization,
                AccountRole::Owner,
            )
            .with_permissions(["*"])
            .with_platform_admin();
        let tenant = TenantContext {
            account_id: self.account_id,
            user_id: self.user_id,
            role: AccountRole::Owner,
        };
        request.extensions_mut().insert(actor);
        request.extensions_mut().insert(tenant);
        Ok(next.run(request).await)
    }
}

async fn probe(request: Request) -> Json<Value> {
    let actor = request.extension::<ActorContext>().cloned();
    let tenant = request.extension::<TenantContext>().cloned();
    let auth = request.extension::<ApiKeyAuthContext>().cloned();
    let account_context = kit_core::tenancy::current_account_id();
    Json(json!({
        "actor": actor,
        "tenant": tenant,
        "auth": auth,
        "account_context": account_context,
    }))
}

fn probe_app(service: ApiKeyService, session_account: AccountId, session_user: UserId) -> Application {
    let auth = AuthenticateApiKey::new(service);
    base_builder(4)
        .with_migrations(kit_api::migrations())
        .with_routing(move |routing, _| {
            let auth = auth.clone();
            routing.routes(move |routes| {
                routes.get("/api/probe", probe).middleware((
                    FixedSessionActor {
                        account_id: session_account,
                        user_id: session_user,
                    },
                    auth,
                ));
            });
        })
        .create()
}

struct RawHttpResponse {
    status: u16,
    body: String,
}

async fn raw_http(app: &Application, request: Vec<u8>) -> RawHttpResponse {
    app.boot().await.expect("boot application");
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind raw http listener");
    let address = listener.local_addr().expect("raw listener address");
    let router = app.clone().into_router();
    let server = tokio::spawn(async move {
        let _ = laravel::axum::serve(listener, router).await;
    });
    let mut stream = tokio::net::TcpStream::connect(address)
        .await
        .expect("connect raw listener");
    let _ = stream.write_all(&request).await;
    let mut response = Vec::new();
    let _ = tokio::time::timeout(
        std::time::Duration::from_secs(10),
        stream.read_to_end(&mut response),
    )
    .await;
    server.abort();
    let text = String::from_utf8_lossy(&response);
    let (head, body) = text.split_once("\r\n\r\n").unwrap_or((&text, ""));
    let status = head
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .and_then(|code| code.parse::<u16>().ok())
        .unwrap_or(0);
    RawHttpResponse {
        status,
        body: body.to_owned(),
    }
}

fn raw_get_request(
    path: &str,
    authorization: Option<&str>,
    extra_header_lines: &[Vec<u8>],
) -> Vec<u8> {
    let mut request =
        format!("GET {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n").into_bytes();
    if let Some(token) = authorization {
        request.extend_from_slice(format!("Authorization: Bearer {token}\r\n").as_bytes());
    }
    for line in extra_header_lines {
        request.extend_from_slice(line);
        request.extend_from_slice(b"\r\n");
    }
    request.extend_from_slice(b"\r\n");
    request
}

fn validate_key_format(plaintext: &str, environment: &str, key_prefix: &str) -> bool {
    let expected_start = format!("krk_{environment}_");
    let Some(rest) = plaintext.strip_prefix(&expected_start) else {
        return false;
    };
    let Some((prefix_hex, secret_hex)) = rest.split_once('_') else {
        return false;
    };
    if prefix_hex.len() != 12 || secret_hex.len() != 64 {
        return false;
    }
    if !prefix_hex
        .bytes()
        .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    {
        return false;
    }
    if !secret_hex
        .bytes()
        .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    {
        return false;
    }
    key_prefix == format!("{expected_start}{prefix_hex}")
}

fn permissions_from(value: &Value) -> BTreeSet<String> {
    value
        .as_array()
        .expect("permission array")
        .iter()
        .map(|entry| entry.as_str().expect("permission string").to_owned())
        .collect()
}

// ---------------------------------------------------------------------------
// Area 1: dual-role PG 17 RLS isolation and SECURITY DEFINER prefix resolver
// ---------------------------------------------------------------------------

#[derive(Debug, db::FromRow)]
struct RlsTableRow {
    relname: String,
    relrowsecurity: bool,
    relforcerowsecurity: bool,
}

#[derive(Debug, db::FromRow)]
struct FunctionRow {
    prosecdef: bool,
    proconfig: String,
}

#[derive(Debug, db::FromRow)]
struct FkRow {
    conname: String,
}

#[derive(Debug, db::FromRow)]
struct RoleAttrsRow {
    rolsuper: bool,
    rolbypassrls: bool,
}

#[tokio::test]
async fn test_01_rls_isolation_and_prefix_resolver() {
    let _guard = PG_LOCK.lock().await;
    let app = db_app();
    ensure_schema(&app).await;

    app.scope(async || {
        Box::pin(async {
            let admin = db::connection("admin").expect("admin connection");

            // FORCE ROW LEVEL SECURITY metadata.
            let tables = db::query!(
                &admin,
                "SELECT c.relname, c.relrowsecurity, c.relforcerowsecurity \
                 FROM pg_class AS c \
                 JOIN pg_namespace AS n ON n.oid = c.relnamespace \
                 WHERE n.nspname = 'public' \
                   AND c.relname IN ('api_keys', 'api_key_rate_limits') \
                 ORDER BY c.relname"
            )
            .select_as::<RlsTableRow>()
            .await
            .expect("rls metadata");
            assert_eq!(tables.len(), 2);
            for table in &tables {
                assert!(table.relrowsecurity, "{} must enable RLS", table.relname);
                assert!(
                    table.relforcerowsecurity,
                    "{} must FORCE RLS",
                    table.relname
                );
            }
            let names: BTreeSet<&str> = tables.iter().map(|row| row.relname.as_str()).collect();
            assert_eq!(
                names,
                BTreeSet::from(["api_keys", "api_key_rate_limits"])
            );

            // SECURITY DEFINER prefix resolver metadata.
            let func = db::query!(
                &admin,
                "SELECT p.prosecdef, COALESCE(p.proconfig::text, '') AS proconfig \
                 FROM pg_proc AS p \
                 JOIN pg_namespace AS n ON n.oid = p.pronamespace \
                 WHERE n.nspname = 'public' AND p.proname = 'api_resolve_key_by_prefix'"
            )
            .select_one_as::<FunctionRow>()
            .await
            .expect("function metadata")
            .expect("api_resolve_key_by_prefix exists");
            assert!(func.prosecdef, "resolver must be SECURITY DEFINER");
            assert!(
                func.proconfig.contains("search_path=pg_catalog, public"),
                "unexpected proconfig: {}",
                func.proconfig
            );

            // PUBLIC must not hold EXECUTE on the prefix resolver.
            let public_execute = db::query!(
                &admin,
                "SELECT has_function_privilege('public', 'public.api_resolve_key_by_prefix(text)', 'EXECUTE') AS allowed"
            )
            .scalar::<bool>()
            .await
            .expect("public execute privilege")
            .unwrap_or(true);
            assert!(
                !public_execute,
                "PUBLIC must not have EXECUTE on api_resolve_key_by_prefix"
            );

            // app_user is NOSUPERUSER NOBYPASSRLS and DML-only on both tables.
            let role = db::query!(
                &admin,
                "SELECT rolsuper, rolbypassrls FROM pg_roles WHERE rolname = 'app_user'"
            )
            .select_one_as::<RoleAttrsRow>()
            .await
            .expect("app_user role attributes")
            .expect("app_user role exists");
            assert!(!role.rolsuper, "app_user must not be superuser");
            assert!(!role.rolbypassrls, "app_user must be NOBYPASSRLS");
            for table in ["api_keys", "api_key_rate_limits"] {
                let qualified = format!("public.{table}");
                let allowed = db::query!(
                    &admin,
                    "SELECT has_table_privilege('app_user', {qualified}, 'TRUNCATE,REFERENCES,TRIGGER') AS allowed"
                )
                .scalar::<bool>()
                .await
                .expect("table privilege query")
                .unwrap_or(true);
                assert!(
                    !allowed,
                    "app_user must not hold TRUNCATE/REFERENCES/TRIGGER on {table}"
                );
            }

            // Conditional foreign keys exist.
            let fk_names: BTreeSet<String> = db::query!(
                &admin,
                "SELECT conname FROM pg_constraint \
                 WHERE contype = 'f' \
                   AND conname IN ( \
                       'fk_api_keys_account_id', \
                       'fk_api_key_rate_limits_account_id', \
                       'fk_api_keys_created_by_user_id', \
                       'fk_api_keys_revoked_by_user_id' \
                   )"
            )
            .select_as::<FkRow>()
            .await
            .expect("fk rows")
            .into_iter()
            .map(|row| row.conname)
            .collect();
            assert_eq!(
                fk_names,
                BTreeSet::from([
                    "fk_api_keys_account_id".to_owned(),
                    "fk_api_key_rate_limits_account_id".to_owned(),
                    "fk_api_keys_created_by_user_id".to_owned(),
                    "fk_api_keys_revoked_by_user_id".to_owned(),
                ])
            );

            // Two tenants with existing keys and rate limit buckets.
            let tenancy = tenancy_service();
            let (account_a, user_a) =
                create_org_owner(&tenancy, "rls-a@example.test", "Tenant A", "rls-a").await;
            let (account_b, user_b) =
                create_org_owner(&tenancy, "rls-b@example.test", "Tenant B", "rls-b").await;

            let key_a_plain = "krk_live_aaaaaaaaaaaa_padding";
            let _ = key_a_plain;
            let generated_a = generate_api_key(ApiKeyEnvironment::Live).expect("generate a");
            let generated_b = generate_api_key(ApiKeyEnvironment::Live).expect("generate b");
            let key_a_id = Uuid::now_v7();
            let key_b_id = Uuid::now_v7();
            let account_a_uuid = account_a.as_uuid();
            let account_b_uuid = account_b.as_uuid();
            let user_a_uuid = user_a.as_uuid();
            let user_b_uuid = user_b.as_uuid();
            let prefix_a = generated_a.key_prefix.clone();
            let prefix_b = generated_b.key_prefix.clone();
            let hash_a = generated_a.key_hash.clone();
            let hash_b = generated_b.key_hash.clone();
            let bucket_a = format!("key:{key_a_id}");
            let bucket_b = format!("key:{key_b_id}");
            let bucket_a_for_tx = bucket_a.clone();
            let bucket_b_for_tx = bucket_b.clone();
            let prefix_a_for_tx = prefix_a.clone();
            let prefix_b_for_tx = prefix_b.clone();
            let hash_a_for_tx = hash_a.clone();
            let hash_b_for_tx = hash_b.clone();

            with_tenant_tx(account_a, async move |tx| {
                db::query!(
                    tx,
                    "INSERT INTO public.api_keys \
                     (id, account_id, created_by_user_id, name, environment, key_prefix, key_hash, scopes) \
                     VALUES ({key_a_id}, {account_a_uuid}, {user_a_uuid}, 'Tenant A Key', 'live', \
                             {prefix_a_for_tx}, {hash_a_for_tx}, '[\"account.read\"]'::jsonb)"
                )
                .insert()
                .await?;
                db::query!(
                    tx,
                    "INSERT INTO public.api_key_rate_limits \
                     (bucket_key, account_id, window_start_epoch, window_secs, request_count) \
                     VALUES ({bucket_a_for_tx}, {account_a_uuid}, 0, 60, 1)"
                )
                .insert()
                .await?;
                Ok::<(), laravel::Error>(())
            })
            .await
            .expect("insert tenant A rows");

            with_tenant_tx(account_b, async move |tx| {
                db::query!(
                    tx,
                    "INSERT INTO public.api_keys \
                     (id, account_id, created_by_user_id, name, environment, key_prefix, key_hash, scopes) \
                     VALUES ({key_b_id}, {account_b_uuid}, {user_b_uuid}, 'Tenant B Key', 'live', \
                             {prefix_b_for_tx}, {hash_b_for_tx}, '[\"account.read\"]'::jsonb)"
                )
                .insert()
                .await?;
                db::query!(
                    tx,
                    "INSERT INTO public.api_key_rate_limits \
                     (bucket_key, account_id, window_start_epoch, window_secs, request_count) \
                     VALUES ({bucket_b_for_tx}, {account_b_uuid}, 0, 60, 1)"
                )
                .insert()
                .await?;
                Ok::<(), laravel::Error>(())
            })
            .await
            .expect("insert tenant B rows");

            // Unscoped app_user sees zero rows despite populated tables.
            let app_conn = db::connection("app").expect("app connection");
            let setting = db::query!(
                &app_conn,
                "SELECT COALESCE(current_setting('app.current_account_id', true), '') AS value"
            )
            .scalar::<String>()
            .await
            .expect("setting query")
            .unwrap_or_default();
            assert!(setting.is_empty(), "tenant GUC must be empty: {setting:?}");
            let unscoped_keys = db::query!(&app_conn, "SELECT count(*) FROM public.api_keys")
                .scalar::<i64>()
                .await
                .expect("unscoped key count")
                .unwrap_or(0);
            let unscoped_limits =
                db::query!(&app_conn, "SELECT count(*) FROM public.api_key_rate_limits")
                    .scalar::<i64>()
                    .await
                    .expect("unscoped limit count")
                    .unwrap_or(0);
            assert_eq!(unscoped_keys, 0, "unscoped app_user must see zero api_keys");
            assert_eq!(
                unscoped_limits, 0,
                "unscoped app_user must see zero api_key_rate_limits"
            );

            // Cross-tenant INSERT under Tenant A targeting Tenant B -> SQLSTATE 42501.
            let cross_key_id = Uuid::now_v7();
            let cross_gen = generate_api_key(ApiKeyEnvironment::Live).expect("generate cross");
            let cross_prefix = cross_gen.key_prefix;
            let cross_hash = cross_gen.key_hash;
            let cross_err = with_tenant_tx(account_a, async move |tx| {
                db::query!(
                    tx,
                    "INSERT INTO public.api_keys \
                     (id, account_id, created_by_user_id, name, environment, key_prefix, key_hash, scopes) \
                     VALUES ({cross_key_id}, {account_b_uuid}, {user_b_uuid}, 'Cross Tenant', 'live', \
                             {cross_prefix}, {cross_hash}, '[\"account.read\"]'::jsonb)"
                )
                .insert()
                .await?;
                Ok::<(), laravel::Error>(())
            })
            .await
            .expect_err("cross-tenant api_keys insert must fail");
            assert_eq!(
                sqlstate(&cross_err).as_deref(),
                Some("42501"),
                "api_keys cross-tenant insert must be rejected by RLS"
            );

            let cross_bucket = format!("key:{cross_key_id}");
            let cross_err = with_tenant_tx(account_a, async move |tx| {
                db::query!(
                    tx,
                    "INSERT INTO public.api_key_rate_limits \
                     (bucket_key, account_id, window_start_epoch, window_secs, request_count) \
                     VALUES ({cross_bucket}, {account_b_uuid}, 0, 60, 1)"
                )
                .insert()
                .await?;
                Ok::<(), laravel::Error>(())
            })
            .await
            .expect_err("cross-tenant rate limit insert must fail");
            assert_eq!(
                sqlstate(&cross_err).as_deref(),
                Some("42501"),
                "api_key_rate_limits cross-tenant insert must be rejected by RLS"
            );

            // Cross-tenant UPDATE and DELETE affect zero rows on both tables.
            let updated_keys = with_tenant_tx(account_a, async move |tx| {
                let updated = db::query!(
                    tx,
                    "UPDATE public.api_keys SET name = 'hacked' WHERE id = {key_b_id}"
                )
                .statement()
                .await?;
                Ok::<u64, laravel::Error>(updated.rows_affected())
            })
            .await
            .expect("cross tenant key update");
            assert_eq!(updated_keys, 0);

            let deleted_keys = with_tenant_tx(account_a, async move |tx| {
                let deleted = db::query!(
                    tx,
                    "DELETE FROM public.api_keys WHERE id = {key_b_id}"
                )
                .statement()
                .await?;
                Ok::<u64, laravel::Error>(deleted.rows_affected())
            })
            .await
            .expect("cross tenant key delete");
            assert_eq!(deleted_keys, 0);

            let bucket_b_update = bucket_b.clone();
            let updated_limits = with_tenant_tx(account_a, async move |tx| {
                let updated = db::query!(
                    tx,
                    "UPDATE public.api_key_rate_limits SET request_count = 99 \
                     WHERE bucket_key = {bucket_b_update}"
                )
                .statement()
                .await?;
                Ok::<u64, laravel::Error>(updated.rows_affected())
            })
            .await
            .expect("cross tenant limit update");
            assert_eq!(updated_limits, 0);

            let bucket_b_delete = bucket_b.clone();
            let deleted_limits = with_tenant_tx(account_a, async move |tx| {
                let deleted = db::query!(
                    tx,
                    "DELETE FROM public.api_key_rate_limits WHERE bucket_key = {bucket_b_delete}"
                )
                .statement()
                .await?;
                Ok::<u64, laravel::Error>(deleted.rows_affected())
            })
            .await
            .expect("cross tenant limit delete");
            assert_eq!(deleted_limits, 0);

            // Tenant B row untouched.
            let remaining_b = db::query!(
                &admin,
                "SELECT count(*) FROM public.api_keys WHERE id = {key_b_id}"
            )
            .scalar::<i64>()
            .await
            .expect("tenant b count")
            .unwrap_or(0);
            assert_eq!(remaining_b, 1);

            // SECURITY DEFINER prefix resolver works pre-GUC as app_user.
            let resolved = db::query!(
                &app_conn,
                "SELECT account_id FROM public.api_resolve_key_by_prefix({prefix_a})"
            )
            .scalar::<Uuid>()
            .await
            .expect("prefix resolve")
            .expect("prefix resolves");
            assert_eq!(resolved, account_a_uuid);
            let resolved_b = db::query!(
                &app_conn,
                "SELECT account_id FROM public.api_resolve_key_by_prefix({prefix_b})"
            )
            .scalar::<Uuid>()
            .await
            .expect("prefix resolve b")
            .expect("prefix B resolves");
            assert_eq!(resolved_b, account_b_uuid);
            let unknown = db::query!(
                &app_conn,
                "SELECT account_id FROM public.api_resolve_key_by_prefix('krk_live_000000000000')"
            )
            .scalar::<Uuid>()
            .await
            .expect("unknown prefix resolve");
            assert!(unknown.is_none());

            // Table-level CHECK rejects an environment/key_prefix mismatch.
            let bad_key_id = Uuid::now_v7();
            let bad_gen = generate_api_key(ApiKeyEnvironment::Live).expect("generate mismatched");
            let bad_prefix = bad_gen.key_prefix;
            let bad_hash = bad_gen.key_hash;
            let bad_err = with_tenant_tx(account_a, async move |tx| {
                db::query!(
                    tx,
                    "INSERT INTO public.api_keys \
                     (id, account_id, created_by_user_id, name, environment, key_prefix, key_hash, scopes) \
                     VALUES ({bad_key_id}, {account_a_uuid}, {user_a_uuid}, 'Mismatched Env', 'test', \
                             {bad_prefix}, {bad_hash}, '[\"account.read\"]'::jsonb)"
                )
                .insert()
                .await?;
                Ok::<(), laravel::Error>(())
            })
            .await
            .expect_err("environment/key_prefix mismatch must be rejected");
            assert_eq!(
                sqlstate(&bad_err).as_deref(),
                Some("23514"),
                "mismatched environment/key_prefix must violate CHECK"
            );

            println!(
                "PROOF test_01 RLS forced on 2 tables, unscoped app_user rows=0, cross-tenant INSERT=42501, cross UPDATE/DELETE=0, resolver SECURITY DEFINER search_path pinned, PUBLIC EXECUTE revoked, app_user NOBYPASSRLS and DML-only, env/prefix CHECK 23514, 4 FKs present"
            );
        })
        .await
    })
    .await;
}

// ---------------------------------------------------------------------------
// Area 2: API key lifecycle (hash, throttle, expiry, revocation)
// ---------------------------------------------------------------------------

#[derive(Debug, db::FromRow)]
struct KeyAdminRow {
    account_id: Uuid,
    key_hash: String,
    last_used_at: Option<jiff::Timestamp>,
    expires_at: Option<jiff::Timestamp>,
    revoked_at: Option<jiff::Timestamp>,
    revoked_by_user_id: Option<Uuid>,
    row_text: String,
}

async fn admin_key_row(key_id: Uuid) -> KeyAdminRow {
    let admin = db::connection("admin").expect("admin connection");
    db::query!(
        &admin,
        "SELECT account_id, key_hash, last_used_at, expires_at, revoked_at, \
                revoked_by_user_id, row_to_json(k)::text AS row_text \
         FROM public.api_keys AS k WHERE id = {key_id}"
    )
    .select_one_as::<KeyAdminRow>()
    .await
    .expect("admin key query")
    .expect("key row exists")
}

#[tokio::test]
async fn test_02_key_lifecycle_hash_expiry_revocation_and_last_used() {
    let _guard = PG_LOCK.lock().await;
    let app = db_app();
    ensure_schema(&app).await;

    app.scope(async || {
        Box::pin(async {
            let tenancy = tenancy_service();
            let (account_id, user_id) =
                create_org_owner(&tenancy, "lifecycle@example.test", "Lifecycle", "lifecycle")
                    .await;
            let actor = resolved_actor(account_id, user_id).await;
            let service = default_service();

            // Live and test keys use exact documented format.
            let mut live_input = create_input("Live Key", &["api_keys.read", "account.read"]);
            live_input.environment = ApiKeyEnvironment::Live;
            let live_created = service
                .create_key(&actor, live_input)
                .await
                .expect("create live key");
            let live_plain = live_created.plaintext_key.expose_secret().to_owned();
            assert!(
                validate_key_format(&live_plain, "live", &live_created.api_key.key_prefix),
                "live key format invalid: {live_plain}"
            );

            let mut test_input = create_input("Test Key", &["api_keys.read"]);
            test_input.environment = ApiKeyEnvironment::Test;
            let test_created = service
                .create_key(&actor, test_input)
                .await
                .expect("create test key");
            let test_plain = test_created.plaintext_key.expose_secret().to_owned();
            assert!(
                validate_key_format(&test_plain, "test", &test_created.api_key.key_prefix),
                "test key format invalid: {test_plain}"
            );
            let parsed = parse_api_key(&test_plain).expect("parse test key");
            assert_eq!(parsed.environment, ApiKeyEnvironment::Test);
            assert_eq!(parsed.key_prefix, test_created.api_key.key_prefix);

            // Debug redaction on SecretApiKey and CreatedApiKey.
            assert_eq!(format!("{:?}", live_created.plaintext_key), "[redacted]");
            let created_debug = format!("{live_created:?}");
            assert!(!created_debug.contains(&live_plain), "{created_debug}");
            assert!(created_debug.contains("[redacted]"));

            // SHA-256 stored at rest; plaintext never in DB or list metadata.
            let live_row = admin_key_row(live_created.api_key.id.as_uuid()).await;
            let expected_hash = hash_api_key(&live_plain);
            assert_eq!(live_row.key_hash, expected_hash);
            assert!(verify_key_hash(&live_plain, &live_row.key_hash));
            assert!(!live_row.row_text.contains(&live_plain));
            assert_eq!(live_row.account_id, account_id.as_uuid());

            let test_row = admin_key_row(test_created.api_key.id.as_uuid()).await;
            assert_eq!(test_row.key_hash, hash_api_key(&test_plain));
            assert!(!test_row.row_text.contains(&test_plain));

            let listed = service.list_keys(&actor).await.expect("list keys");
            let listed_dtos: Vec<ApiKeyDto> = listed.iter().map(ApiKeyDto::from).collect();
            let listed_json = serde_json::to_string(&listed_dtos).expect("serialize list");
            for plaintext in [&live_plain, &test_plain] {
                assert!(!listed_json.contains(plaintext.as_str()));
                assert!(!listed_json.contains(&hash_api_key(plaintext)));
            }
            assert!(!listed_json.contains("keyHash"));
            assert!(!listed_json.contains("key_hash"));

            // First authentication stamps last_used_at.
            assert!(live_row.last_used_at.is_none());
            let first = service
                .authenticate_bearer_token(&live_plain, None)
                .await
                .expect("first auth");
            assert_eq!(first.account_id, account_id);
            assert_eq!(first.created_by_user_id, user_id);
            let after_first = admin_key_row(live_created.api_key.id.as_uuid()).await;
            let first_used = after_first
                .last_used_at
                .expect("first auth must stamp last_used_at");

            // Immediate second authentication within throttle must not advance it.
            service
                .authenticate_bearer_token(&live_plain, None)
                .await
                .expect("second auth");
            let after_second = admin_key_row(live_created.api_key.id.as_uuid()).await;
            assert_eq!(after_second.last_used_at, Some(first_used));

            // Backdate last_used_at via migrator_admin; next auth advances it.
            let admin = db::connection("admin").expect("admin connection");
            let live_id = live_created.api_key.id.as_uuid();
            db::query!(
                &admin,
                "UPDATE public.api_keys SET last_used_at = now() - interval '10 minutes' \
                 WHERE id = {live_id}"
            )
            .statement()
            .await
            .expect("backdate last_used_at");
            let backdated = admin_key_row(live_id)
                .await
                .last_used_at
                .expect("backdated timestamp");
            assert!(backdated < first_used);
            service
                .authenticate_bearer_token(&live_plain, None)
                .await
                .expect("third auth");
            let after_third = admin_key_row(live_id)
                .await
                .last_used_at
                .expect("third timestamp");
            assert!(
                after_third > backdated,
                "auth after throttle must advance last_used_at"
            );

            // Expired key rejected with Unauthorized and HTTP 401.
            let expired_created = service
                .create_key(&actor, create_input("Expired Key", &["api_keys.read"]))
                .await
                .expect("create expired key");
            let expired_plain = expired_created.plaintext_key.expose_secret().to_owned();
            let expired_id = expired_created.api_key.id.as_uuid();
            db::query!(
                &admin,
                "UPDATE public.api_keys SET expires_at = now() - interval '1 minute' \
                 WHERE id = {expired_id}"
            )
            .statement()
            .await
            .expect("backdate expires_at");
            let expired_row = admin_key_row(expired_id).await;
            assert!(expired_row.expires_at.is_some());
            let expired_err = service
                .authenticate_bearer_token(&expired_plain, None)
                .await
                .expect_err("expired key must be rejected");
            assert!(matches!(expired_err, ApiError::Unauthorized(_)));

            let revoked_created = service
                .create_key(&actor, create_input("Revoked Key", &["api_keys.read"]))
                .await
                .expect("create revoked key");
            let revoked_plain = revoked_created.plaintext_key.expose_secret().to_owned();
            let revoked_record = service
                .revoke_key(&actor, revoked_created.api_key.id)
                .await
                .expect("revoke key");
            assert!(revoked_record.revoked_at.is_some());
            assert_eq!(revoked_record.revoked_by_user_id, Some(user_id));
            let revoked_row = admin_key_row(revoked_created.api_key.id.as_uuid()).await;
            assert!(revoked_row.revoked_at.is_some());
            assert_eq!(revoked_row.revoked_by_user_id, Some(user_id.as_uuid()));
            let revoked_err = service
                .authenticate_bearer_token(&revoked_plain, None)
                .await
                .expect_err("revoked key must be rejected");
            assert!(matches!(revoked_err, ApiError::Unauthorized(_)));

            // HTTP middleware returns 401 without leaking hashes or plaintext.
            let probe_app = probe_app(
                service.clone(),
                AccountId::new(),
                UserId::new(),
            );
            let expired_resp = probe_app
                .get("/api/probe")
                .header("authorization", format!("Bearer {expired_plain}"))
                .await;
            expired_resp.assert_status(StatusCode::UNAUTHORIZED);
            let expired_text = expired_resp.text();
            assert!(!expired_text.contains(&expired_plain));
            assert!(!expired_text.contains(&hash_api_key(&expired_plain)));

            let revoked_resp = probe_app
                .get("/api/probe")
                .header("authorization", format!("Bearer {revoked_plain}"))
                .await;
            revoked_resp.assert_status(StatusCode::UNAUTHORIZED);
            let revoked_text = revoked_resp.text();
            assert!(!revoked_text.contains(&revoked_plain));
            assert!(!revoked_text.contains(&hash_api_key(&revoked_plain)));

            println!(
                "PROOF test_02 exact krk format, Debug redaction, SHA-256 at rest, list omits hash, last_used throttle/backdate, expired 401, revoked 401 + revoked_by_user_id"
            );
        })
        .await
    })
    .await;
}

// ---------------------------------------------------------------------------
// Area 3: permission intersection, anti-escalation, session non-widening
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_03_permission_intersection_demotion_removal_and_cross_tenant() {
    let _guard = PG_LOCK.lock().await;
    let app = db_app();
    ensure_schema(&app).await;

    app.scope(async || {
        Box::pin(async {
            let tenancy = tenancy_service();
            let (account_a, owner_a) =
                create_org_owner(&tenancy, "perms-a@example.test", "Perm A", "perms-a").await;
            let (account_b, _owner_b) =
                create_org_owner(&tenancy, "perms-b@example.test", "Perm B", "perms-b").await;

            // Owner target key creator in Tenant A.
            let key_user = invite_member(
                &tenancy,
                account_a,
                owner_a,
                "Perm Owner",
                "perms-key@example.test",
                "Key User",
                &AccountRole::Owner,
            )
            .await;
            let owner_actor = resolved_actor(account_a, owner_a).await;
            let service = default_service();

            // create_key validation and anti-escalation.
            let empty = service
                .create_key(&owner_actor, create_input("Empty", &[]))
                .await
                .expect_err("empty scopes rejected");
            assert!(matches!(empty, ApiError::Validation(_)));

            let wildcard = service
                .create_key(&owner_actor, create_input("Wildcard", &["*"]))
                .await
                .expect_err("wildcard rejected");
            assert!(matches!(wildcard, ApiError::Validation(_)));

            let invalid = service
                .create_key(&owner_actor, create_input("Invalid", &["Not A Scope"]))
                .await
                .expect_err("invalid scope rejected");
            assert!(matches!(invalid, ApiError::Validation(_)));

            let too_high = service
                .create_key(
                    &owner_actor,
                    CreateApiKeyInput {
                        rate_limit_per_minute: Some(601),
                        ..create_input("Too High", &["api_keys.read"])
                    },
                )
                .await
                .expect_err("rate limit over max rejected");
            assert!(matches!(too_high, ApiError::Validation(_)));

            let past = service
                .create_key(
                    &owner_actor,
                    CreateApiKeyInput {
                        expires_at: Some(IsoDateTime::from_timestamp(
                            jiff::Timestamp::now()
                                - jiff::SignedDuration::from_secs(60),
                        )),
                        ..create_input("Past", &["api_keys.read"])
                    },
                )
                .await
                .expect_err("past expiry rejected");
            assert!(matches!(past, ApiError::Validation(_)));

            let unheld = service
                .create_key(
                    &owner_actor,
                    create_input("Unheld", &["api_keys.read", "billing.manage"]),
                )
                .await
                .expect_err("unheld scope rejected");
            assert!(matches!(unheld, ApiError::Forbidden(_)));

            // Owner key with declared scopes; intersection with live owner perms.
            let key_actor = resolved_actor(account_a, key_user).await;
            let created = service
                .create_key(
                    &key_actor,
                    create_input(
                        "Owner Scoped Key",
                        &["account.read", "api_keys.read", "members.read"],
                    ),
                )
                .await
                .expect("create owner scoped key");
            let plaintext = created.plaintext_key.expose_secret().to_owned();

            let expected_initial: BTreeSet<String> = ["account.read", "api_keys.read", "members.read"]
                .iter()
                .map(|scope| (*scope).to_owned())
                .collect();
            let authed = service
                .authenticate_bearer_token(&plaintext, None)
                .await
                .expect("authenticate owner key");
            assert_eq!(authed.effective_permissions, expected_initial);
            assert!(!authed.actor.is_platform_admin);
            assert_eq!(authed.actor.permissions, expected_initial);

            // Pre-existing session actor with wildcard + platform admin is replaced.
            let session_account = AccountId::new();
            let session_user = UserId::new();
            let probe_app = probe_app(service.clone(), session_account, session_user);
            let response = probe_app
                .get("/api/probe")
                .header("authorization", format!("Bearer {plaintext}"))
                .await;
            response.assert_ok();
            let body = response.json();
            assert_eq!(
                permissions_from(&body["actor"]["permissions"]),
                expected_initial
            );
            assert_eq!(
                permissions_from(&body["auth"]["effective_permissions"]),
                expected_initial
            );
            assert_eq!(body["actor"]["is_platform_admin"], json!(false));
            assert_eq!(
                body["actor"]["active_account_id"],
                json!(account_a.to_string())
            );
            assert_eq!(body["tenant"]["account_id"], json!(account_a.to_string()));
            assert_eq!(body["tenant"]["user_id"], json!(key_user.to_string()));
            assert_eq!(body["account_context"], json!(account_a.to_string()));
            let body_text = body.to_string();
            assert!(
                !body_text.contains(&session_account.to_string()),
                "session account leaked into bearer context"
            );
            assert!(
                !body_text.contains(&session_user.to_string()),
                "session user leaked into bearer context"
            );
            assert!(!body_text.contains("\"*\""));

            // Live role demotion immediately shrinks the existing key's permissions.
            tenancy
                .update_member_role(account_a, owner_a, key_user, &AccountRole::Member)
                .await
                .expect("demote key owner");
            let expected_demoted: BTreeSet<String> =
                ["account.read", "members.read"]
                    .iter()
                    .map(|scope| (*scope).to_owned())
                    .collect();
            let demoted = service
                .authenticate_bearer_token(&plaintext, None)
                .await
                .expect("authenticate demoted key");
            assert_eq!(demoted.effective_permissions, expected_demoted);
            assert!(
                !demoted.effective_permissions.contains("api_keys.read"),
                "api_keys.read must disappear after demotion"
            );
            assert!(demoted.effective_permissions.contains("account.read"));
            assert!(demoted.effective_permissions.contains("members.read"));

            let demoted_resp = probe_app
                .get("/api/probe")
                .header("authorization", format!("Bearer {plaintext}"))
                .await;
            demoted_resp.assert_ok();
            assert_eq!(
                permissions_from(&demoted_resp.json()["actor"]["permissions"]),
                expected_demoted
            );

            // Cross-tenant x-account-id header targeting Tenant B -> 403.
            let mismatch = probe_app
                .get("/api/probe")
                .header("authorization", format!("Bearer {plaintext}"))
                .header("x-account-id", account_b.to_string())
                .await;
            mismatch.assert_status(StatusCode::FORBIDDEN);
            assert_eq!(mismatch.json()["error"], json!("forbidden"));

            // Malformed x-account-id -> 400.
            let malformed = probe_app
                .get("/api/probe")
                .header("authorization", format!("Bearer {plaintext}"))
                .header("x-account-id", "not-a-uuid")
                .await;
            malformed.assert_status(StatusCode::BAD_REQUEST);
            assert_eq!(
                malformed.json()["error"],
                json!("invalid account header")
            );

            // Duplicate and non-ASCII x-account-id headers are rejected with 400.
            let account_line = format!("x-account-id: {account_a}");
            let duplicate_header = raw_http(
                &probe_app,
                raw_get_request(
                    "/api/probe",
                    Some(&plaintext),
                    &[account_line.clone().into_bytes(), account_line.into_bytes()],
                ),
            )
            .await;
            assert_eq!(duplicate_header.status, 400);
            let duplicate_json: Value = serde_json::from_str(&duplicate_header.body)
                .expect("duplicate account header body");
            assert_eq!(duplicate_json["error"], json!("invalid account header"));

            let non_ascii_header = raw_http(
                &probe_app,
                raw_get_request(
                    "/api/probe",
                    Some(&plaintext),
                    &[b"x-account-id: \xff\xfe".to_vec()],
                ),
            )
            .await;
            assert_eq!(non_ascii_header.status, 400);
            let non_ascii_json: Value = serde_json::from_str(&non_ascii_header.body)
                .expect("non-ascii account header body");
            assert_eq!(non_ascii_json["error"], json!("invalid account header"));

            // Removing the key owner denies the existing key with 403.
            tenancy
                .remove_member(account_a, owner_a, key_user)
                .await
                .expect("remove key owner");
            let removed_err = service
                .authenticate_bearer_token(&plaintext, None)
                .await
                .expect_err("removed owner must be denied");
            assert!(matches!(removed_err, ApiError::Forbidden(_)));
            let removed_resp = probe_app
                .get("/api/probe")
                .header("authorization", format!("Bearer {plaintext}"))
                .await;
            removed_resp.assert_status(StatusCode::FORBIDDEN);
            assert_eq!(removed_resp.json()["error"], json!("forbidden"));

            println!(
                "PROOF test_03 create_key validation/anti-escalation, intersection={:?}, session overwritten (admin=false), demotion intersection={:?}, removal 403, cross-tenant 403, malformed header 400",
                expected_initial, expected_demoted
            );
        })
        .await
    })
    .await;
}

// ---------------------------------------------------------------------------
// Area 4: PostgreSQL rate limiting with atomic rollback and headers
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_04_postgres_rate_limiting_atomic_rollback_and_headers() {
    let _guard = PG_LOCK.lock().await;
    let app = db_app();
    ensure_schema(&app).await;

    app.scope(async || {
        Box::pin(async {
            let config = ApiConfig {
                rate_limit: RateLimitConfig {
                    default_key_limit: 2,
                    max_key_limit: 10,
                    account_limit: 3,
                    window_secs: 60,
                },
                ..ApiConfig::default()
            };
            let service = service_with_config(config.clone());
            let tenancy = tenancy_service();
            let (account_a, owner_a) =
                create_org_owner(&tenancy, "rate-a@example.test", "Rate A", "rate-a").await;
            let (account_b, owner_b) =
                create_org_owner(&tenancy, "rate-b@example.test", "Rate B", "rate-b").await;
            let actor_a = resolved_actor(account_a, owner_a).await;
            let actor_b = resolved_actor(account_b, owner_b).await;

            let key1 = service
                .create_key(&actor_a, create_input("Key 1", &["api_keys.read"]))
                .await
                .expect("create key1");
            let key2 = service
                .create_key(&actor_a, create_input("Key 2", &["api_keys.read"]))
                .await
                .expect("create key2");
            let key_b = service
                .create_key(&actor_b, create_input("Key B", &["api_keys.read"]))
                .await
                .expect("create key_b");
            let key1_plain = key1.plaintext_key.expose_secret().to_owned();
            let key2_plain = key2.plaintext_key.expose_secret().to_owned();
            let key_b_plain = key_b.plaintext_key.expose_secret().to_owned();

            let probe_app = probe_app(service.clone(), AccountId::new(), UserId::new());

            let req1 = probe_app
                .get("/api/probe")
                .header("authorization", format!("Bearer {key1_plain}"))
                .await;
            req1.assert_ok();
            assert_eq!(req1.header("x-ratelimit-limit"), Some("2"));
            assert_eq!(req1.header("x-ratelimit-remaining"), Some("1"));

            let req2 = probe_app
                .get("/api/probe")
                .header("authorization", format!("Bearer {key1_plain}"))
                .await;
            req2.assert_ok();
            assert_eq!(req2.header("x-ratelimit-limit"), Some("2"));
            assert_eq!(req2.header("x-ratelimit-remaining"), Some("0"));

            // Key1 request 3 exhausted -> 429 with Retry-After.
            let req3 = probe_app
                .get("/api/probe")
                .header("authorization", format!("Bearer {key1_plain}"))
                .await;
            req3.assert_status(StatusCode::TOO_MANY_REQUESTS);
            assert_eq!(req3.header("x-ratelimit-limit"), Some("2"));
            assert_eq!(req3.header("x-ratelimit-remaining"), Some("0"));
            let retry_after: u64 = req3
                .header("retry-after")
                .expect("retry-after header")
                .parse()
                .expect("retry-after integer");
            assert!(retry_after >= 1);

            // Key2 request 1 passes; account bucket is now 3/3.
            let key2_req1 = probe_app
                .get("/api/probe")
                .header("authorization", format!("Bearer {key2_plain}"))
                .await;
            key2_req1.assert_ok();
            assert_eq!(key2_req1.header("x-ratelimit-limit"), Some("3"));
            assert_eq!(key2_req1.header("x-ratelimit-remaining"), Some("0"));

            // Key2 request 2: account denied -> 429 account scope + Retry-After.
            let key2_req2 = probe_app
                .get("/api/probe")
                .header("authorization", format!("Bearer {key2_plain}"))
                .await;
            key2_req2.assert_status(StatusCode::TOO_MANY_REQUESTS);
            assert_eq!(key2_req2.header("x-ratelimit-limit"), Some("3"));
            assert_eq!(key2_req2.header("x-ratelimit-remaining"), Some("0"));
            let retry_after: u64 = key2_req2
                .header("retry-after")
                .expect("retry-after header")
                .parse()
                .expect("retry-after integer");
            assert!(retry_after >= 1);

            // Atomic rollback: key2 per-key count stayed at 1, account count at 3.
            let admin = db::connection("admin").expect("admin connection");
            let key2_bucket = format!("key:{}", key2.api_key.id);
            let key2_count = db::query!(
                &admin,
                "SELECT COALESCE(sum(request_count), 0)::bigint \
                 FROM public.api_key_rate_limits WHERE bucket_key = {key2_bucket}"
            )
            .scalar::<i64>()
            .await
            .expect("key2 bucket query")
            .unwrap_or(0);
            assert_eq!(
                key2_count, 1,
                "denied account request must roll back per-key increment"
            );
            let account_bucket = format!("acct:{account_a}");
            let account_count = db::query!(
                &admin,
                "SELECT COALESCE(sum(request_count), 0)::bigint \
                 FROM public.api_key_rate_limits WHERE bucket_key = {account_bucket}"
            )
            .scalar::<i64>()
            .await
            .expect("account bucket query")
            .unwrap_or(0);
            assert_eq!(account_count, 3);

            // Tenant B unaffected.
            let key_b_req = probe_app
                .get("/api/probe")
                .header("authorization", format!("Bearer {key_b_plain}"))
                .await;
            key_b_req.assert_ok();
            assert_eq!(key_b_req.header("x-ratelimit-remaining"), Some("1"));

            // Direct limiter call proves RateLimitScope::Account on denial.
            let (account_c, owner_c) =
                create_org_owner(&tenancy, "rate-c@example.test", "Rate C", "rate-c").await;
            let _ = owner_c;
            let limiter = PostgresRateLimiter::new(config.rate_limit.clone());
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("clock")
                .as_secs();
            let key_c1 = ApiKeyId::new();
            let key_c2 = ApiKeyId::new();
            let request = |key_id: ApiKeyId| RateLimitRequest {
                account_id: account_c,
                key_id,
                key_limit_override: None,
                now_epoch_secs: now,
            };
            assert!(limiter.check_and_consume(request(key_c1)).await.unwrap().allowed);
            assert!(limiter.check_and_consume(request(key_c1)).await.unwrap().allowed);
            assert!(limiter.check_and_consume(request(key_c2)).await.unwrap().allowed);
            let denied = limiter.check_and_consume(request(key_c2)).await.unwrap();
            assert!(!denied.allowed);
            assert_eq!(denied.scope, RateLimitScope::Account);
            let key_c2_bucket = format!("key:{key_c2}");
            let key_c2_count = db::query!(
                &admin,
                "SELECT COALESCE(sum(request_count), 0)::bigint \
                 FROM public.api_key_rate_limits WHERE bucket_key = {key_c2_bucket}"
            )
            .scalar::<i64>()
            .await
            .expect("key_c2 bucket query")
            .unwrap_or(0);
            assert_eq!(key_c2_count, 1, "account denial must roll back per-key count");

            println!(
                "PROOF test_04 key1 200/rem 1->0 then 429 key scope + Retry-After, key2 200 then 429 account scope + Retry-After, PG key2 request_count=1 (rolled back), account=3, tenant B 200, direct scope=Account"
            );
        })
        .await
    })
    .await;
}

// ---------------------------------------------------------------------------
// Area 5: OpenAPI 3.1 endpoint and Inertia/JSON web management routes
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
struct ApiTestProvider {
    service: ApiKeyService,
}

impl ServiceProvider for ApiTestProvider {
    fn register(&self, app: &mut laravel::container::Registrar) {
        app.instance(self.service.clone());
        app.openapi().register(
            ApiRouteSpec::new(HttpMethod::Get, "/api/widgets")
                .with_operation_id("listWidgets")
                .with_summary("List widgets")
                .require_scope("widgets.read")
                .with_response(OpenApiResponseSpec::json(
                    200,
                    "OK",
                    json!({ "type": "array" }),
                )),
        );
    }
}

#[derive(Debug, Clone, Copy, Default)]
struct HeaderSessionActor;

impl Middleware for HeaderSessionActor {
    async fn handle(&self, mut request: Request, next: Next) -> laravel::Result<Response> {
        let user = request
            .header("x-test-user-id")
            .and_then(|raw| Uuid::parse_str(raw.trim()).ok());
        let account = request
            .header("x-test-account-id")
            .and_then(|raw| Uuid::parse_str(raw.trim()).ok());
        let permissions_raw = request
            .header("x-test-permissions")
            .map(str::to_owned)
            .unwrap_or_default();
        if let (Some(user), Some(account)) = (user, account) {
            let actor = ActorContext::authenticated(
                UserId::from_uuid(user),
                "Test Session",
                "session@example.test",
            )
            .with_active_account(
                AccountId::from_uuid(account),
                AccountKind::Organization,
                AccountRole::Owner,
            )
            .with_permissions(
                permissions_raw
                    .split(',')
                    .map(str::trim)
                    .filter(|value| !value.is_empty()),
            );
            let tenant = TenantContext {
                account_id: AccountId::from_uuid(account),
                user_id: UserId::from_uuid(user),
                role: AccountRole::Owner,
            };
            request.extensions_mut().insert(actor);
            request.extensions_mut().insert(tenant);
        }
        Ok(next.run(request).await)
    }
}

#[derive(Debug)]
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

fn web_app(service: ApiKeyService) -> Application {
    base_builder(4)
        .with_providers(move |providers| {
            providers.add(ApiServiceProvider);
            providers.add(ApiTestProvider { service });
        })
        .with_routing(move |routing, _| {
            routing.routes(move |routes| {
                routes.group(|routes| {
                    routes
                        .middleware((
                            HeaderSessionActor,
                            laravel::inertia::middleware(TestInertiaMiddleware),
                        ))
                        .group(register_web_routes);
                    register_api_routes(routes);
                });
            });
        })
        .create()
}

#[tokio::test]
async fn test_05_openapi_and_web_management_routes() {
    let _guard = PG_LOCK.lock().await;
    let service = default_service();
    let app = web_app(service.clone());
    ensure_schema(&app).await;

    app.scope(async || {
        Box::pin(async {
            let tenancy = tenancy_service();
            let (account_id, user_id) =
                create_org_owner(&tenancy, "web@example.test", "Web Owner", "web-owner").await;
            let user_header = user_id.to_string();
            let account_header = account_id.to_string();

            // OpenAPI 3.1 document.
            let doc_resp = app.get("/api/openapi.json").await;
            doc_resp.assert_ok();
            let doc = doc_resp.json();
            assert_eq!(doc["openapi"], json!("3.1.0"));
            assert_eq!(
                doc["components"]["securitySchemes"]["bearerAuth"]["type"],
                json!("http")
            );
            assert_eq!(
                doc["components"]["securitySchemes"]["bearerAuth"]["scheme"],
                json!("bearer")
            );
            assert!(doc["paths"]["/api/openapi.json"].is_object());
            assert!(doc["paths"]["/api/widgets"]["get"].is_object());
            let widget_get = &doc["paths"]["/api/widgets"]["get"];
            assert_eq!(
                widget_get["x-required-scopes"],
                json!(["widgets.read"])
            );
            assert_eq!(
                widget_get["security"],
                json!([{ "bearerAuth": [] }])
            );
            for status in ["200", "401", "403", "429"] {
                assert!(
                    widget_get["responses"][status].is_object(),
                    "missing OpenAPI {status} response"
                );
            }
            assert_eq!(
                widget_get["responses"]["429"]["description"],
                json!("Too Many Requests")
            );
            assert!(
                widget_get["responses"]["429"]["headers"]["Retry-After"].is_object()
            );

            // Unauthenticated calls -> 401.
            let unauth_get = app.get("/settings/api-keys").header("x-inertia", "true").await;
            unauth_get.assert_status(StatusCode::UNAUTHORIZED);
            let unauth_post = app
                .post("/settings/api-keys")
                .header("x-inertia", "true")
                .json(json!({
                    "name": "Unauth",
                    "scopes": ["api_keys.read"]
                }))
                .await;
            unauth_post.assert_status(StatusCode::UNAUTHORIZED);
            let unauth_del = app
                .delete(format!("/settings/api-keys/{}", ApiKeyId::new()))
                .await;
            unauth_del.assert_status(StatusCode::UNAUTHORIZED);

            // Read-only actor: can view page, cannot create or revoke.
            let read_only_get = app
                .get("/settings/api-keys")
                .header("x-inertia", "true")
                .header("x-test-user-id", &user_header)
                .header("x-test-account-id", &account_header)
                .header("x-test-permissions", "api_keys.read")
                .await;
            read_only_get.assert_ok();
            let read_only_page = read_only_get.json();
            assert_eq!(read_only_page["component"], json!("Settings/ApiKeys"));
            assert_eq!(read_only_page["props"]["canManage"], json!(false));

            let read_only_post = app
                .post("/settings/api-keys")
                .header("x-inertia", "true")
                .header("x-test-user-id", &user_header)
                .header("x-test-account-id", &account_header)
                .header("x-test-permissions", "api_keys.read")
                .json(json!({
                    "name": "No Manage",
                    "scopes": ["api_keys.read"]
                }))
                .await;
            read_only_post.assert_status(StatusCode::FORBIDDEN);

            let read_only_del = app
                .delete(format!("/settings/api-keys/{}", ApiKeyId::new()))
                .header("x-inertia", "true")
                .header("x-test-user-id", &user_header)
                .header("x-test-account-id", &account_header)
                .header("x-test-permissions", "api_keys.read")
                .await;
            read_only_del.assert_status(StatusCode::FORBIDDEN);

            let full_perms = format!(
                "{PERMISSION_READ},{PERMISSION_MANAGE},account.read,members.read"
            );

            // Scope escalation -> 403 and malformed JSON -> 400.
            let escalation = app
                .post("/settings/api-keys")
                .header("x-test-user-id", &user_header)
                .header("x-test-account-id", &account_header)
                .header("x-test-permissions", &full_perms)
                .json(json!({
                    "name": "Escalating",
                    "scopes": ["api_keys.read", "billing.manage"]
                }))
                .await;
            escalation.assert_status(StatusCode::FORBIDDEN);
            assert_eq!(escalation.json()["error"], json!("forbidden"));

            let malformed_json = app
                .post("/settings/api-keys")
                .header("x-test-user-id", &user_header)
                .header("x-test-account-id", &account_header)
                .header("x-test-permissions", &full_perms)
                .header("content-type", "application/json")
                .body("{not json")
                .await;
            malformed_json.assert_status(StatusCode::BAD_REQUEST);

            // POST /settings/api-keys -> 201 JSON with one-time plaintextKey.
            let create_resp = app
                .post("/settings/api-keys")
                .header("x-test-user-id", &user_header)
                .header("x-test-account-id", &account_header)
                .header("x-test-permissions", &full_perms)
                .json(json!({
                    "name": "HTTP Created",
                    "environment": "live",
                    "scopes": ["api_keys.read", "account.read"],
                    "rateLimitPerMinute": 30
                }))
                .await;
            create_resp.assert_created();
            let created_body = create_resp.json();
            let plaintext = created_body["plaintextKey"]
                .as_str()
                .expect("plaintextKey string")
                .to_owned();
            let created_key_prefix = created_body["apiKey"]["keyPrefix"]
                .as_str()
                .expect("keyPrefix string")
                .to_owned();
            assert!(
                validate_key_format(&plaintext, "live", &created_key_prefix),
                "HTTP created key format invalid"
            );
            assert_eq!(created_body["apiKey"]["name"], json!("HTTP Created"));
            assert_eq!(created_body["apiKey"]["environment"], json!("live"));
            assert_eq!(
                created_body["apiKey"]["rateLimitPerMinute"],
                json!(30)
            );
            let create_text = created_body.to_string();
            assert!(!create_text.contains("keyHash"));
            assert!(!create_text.contains("key_hash"));
            let created_id = created_body["apiKey"]["id"]
                .as_str()
                .expect("key id string")
                .to_owned();

            // GET /settings/api-keys returns props without hash/plaintext.
            let page_resp = app
                .get("/settings/api-keys")
                .header("x-inertia", "true")
                .header("x-test-user-id", &user_header)
                .header("x-test-account-id", &account_header)
                .header("x-test-permissions", &full_perms)
                .await;
            page_resp.assert_ok();
            let page = page_resp.json();
            assert_eq!(page["component"], json!("Settings/ApiKeys"));
            let props = &page["props"];
            assert_eq!(props["canManage"], json!(true));
            assert_eq!(props["defaultRateLimitPerMinute"], json!(60));
            assert_eq!(props["maxRateLimitPerMinute"], json!(600));
            let keys = props["keys"].as_array().expect("keys array");
            assert_eq!(keys.len(), 1);
            assert_eq!(keys[0]["id"], json!(created_id));
            assert_eq!(keys[0]["name"], json!("HTTP Created"));
            let page_text = page.to_string();
            assert!(!page_text.contains("keyHash"));
            assert!(!page_text.contains("key_hash"));
            assert!(!page_text.contains(&plaintext));

            // DELETE with x-inertia -> 303 See Other to /settings/api-keys.
            let delete_inertia = app
                .delete(format!("/settings/api-keys/{created_id}"))
                .header("x-inertia", "true")
                .header("x-test-user-id", &user_header)
                .header("x-test-account-id", &account_header)
                .header("x-test-permissions", &full_perms)
                .await;
            delete_inertia.assert_status(StatusCode::SEE_OTHER);
            assert_eq!(
                delete_inertia.header("location"),
                Some("/settings/api-keys")
            );

            // Second key deleted without x-inertia -> 200 JSON.
            let second_resp = app
                .post("/settings/api-keys")
                .header("x-test-user-id", &user_header)
                .header("x-test-account-id", &account_header)
                .header("x-test-permissions", &full_perms)
                .json(json!({
                    "name": "HTTP Deleted JSON",
                    "scopes": ["api_keys.read"]
                }))
                .await;
            second_resp.assert_created();
            let second_body = second_resp.json();
            let second_id = second_body["apiKey"]["id"]
                .as_str()
                .expect("second key id")
                .to_owned();
            let delete_json = app
                .delete(format!("/settings/api-keys/{second_id}"))
                .header("x-test-user-id", &user_header)
                .header("x-test-account-id", &account_header)
                .header("x-test-permissions", &full_perms)
                .await;
            delete_json.assert_ok();
            let delete_body = delete_json.json();
            assert_eq!(delete_body["apiKey"]["id"], json!(second_id));
            assert!(delete_body["apiKey"]["revokedAt"].is_string());
            let delete_text = delete_body.to_string();
            assert!(!delete_text.contains("keyHash"));
            assert!(!delete_text.contains("key_hash"));

            println!(
                "PROOF test_05 OpenAPI 3.1 bearerAuth/registered routes/x-required-scopes/401-403-429, GET Inertia props canManage=true limit=60/600, POST 201 one-time plaintext, DELETE Inertia 303 + JSON 200, unauth 401/403"
            );
        })
        .await
    })
    .await;
}

// ---------------------------------------------------------------------------
// Area 6: Audit & privacy hooks plus ts-rs exports
// ---------------------------------------------------------------------------

#[derive(Debug, db::FromRow)]
struct PrivacyKeyRow {
    name: String,
    revoked_at: Option<jiff::Timestamp>,
}

fn snapshot_ts_dir(dir: &Path) -> BTreeMap<String, String> {
    let mut files = BTreeMap::new();
    for entry in fs::read_dir(dir).expect("read temp dir") {
        let entry = entry.expect("dir entry");
        let name = entry.file_name().to_string_lossy().into_owned();
        let content = fs::read_to_string(entry.path()).expect("read ts file");
        files.insert(name, content);
    }
    files
}

#[tokio::test]
async fn test_06_audit_privacy_hooks_and_ts_exports() {
    let _guard = PG_LOCK.lock().await;
    let app = db_app();
    ensure_schema(&app).await;

    app.scope(async || {
        Box::pin(async {
            let tenancy = tenancy_service();
            let (account_a, user_a) =
                create_org_owner(&tenancy, "privacy-a@example.test", "Privacy A", "privacy-a")
                    .await;
            let (account_b, user_b) =
                create_org_owner(&tenancy, "privacy-b@example.test", "Privacy B", "privacy-b")
                    .await;
            let other_user =
                invite_member(
                    &tenancy,
                    account_a,
                    user_a,
                    "Privacy A",
                    "privacy-a-other@example.test",
                    "Other Member",
                    &AccountRole::Owner,
                )
                .await;

            let audit_hook = Arc::new(ApiAuditHook::new());
            let mut registry = AuditRegistry::default();
            registry.register(audit_hook.clone());
            let service = default_service().with_audit_registry(registry);

            let actor_a = resolved_actor(account_a, user_a).await;
            let actor_other = resolved_actor(account_a, other_user).await;
            let actor_b = resolved_actor(account_b, user_b).await;

            let key_a1 = service
                .create_key(&actor_a, create_input("User A Key 1", &["api_keys.read"]))
                .await
                .expect("key a1");
            let key_a2 = service
                .create_key(&actor_a, create_input("User A Key 2", &["account.read"]))
                .await
                .expect("key a2");
            let key_other = service
                .create_key(&actor_other, create_input("Other User Key", &["api_keys.read"]))
                .await
                .expect("key other");
            let key_b = service
                .create_key(&actor_b, create_input("Tenant B Key", &["api_keys.read"]))
                .await
                .expect("key b");

            let secrets = vec![
                key_a1.plaintext_key.expose_secret().to_owned(),
                key_a2.plaintext_key.expose_secret().to_owned(),
                key_other.plaintext_key.expose_secret().to_owned(),
                key_b.plaintext_key.expose_secret().to_owned(),
            ];
            let hashes: Vec<String> = secrets.iter().map(|secret| hash_api_key(secret)).collect();

            let revoked_once = service
                .revoke_key(&actor_a, key_a1.api_key.id)
                .await
                .expect("revoke key a1");
            let revoked_twice = service
                .revoke_key(&actor_a, key_a1.api_key.id)
                .await
                .expect("repeat revoke is idempotent");
            assert_eq!(revoked_twice, revoked_once, "repeat revoke must not change the record");

            // Audit events captured without any plaintext or hash.
            let events = audit_hook.recorded();
            let actions: BTreeSet<&str> = events.iter().map(|event| event.action.as_str()).collect();
            assert!(actions.contains("api_key.created"), "{actions:?}");
            assert!(actions.contains("api_key.revoked"), "{actions:?}");
            for event in &events {
                let text = event.metadata.to_string();
                for secret in &secrets {
                    assert!(!text.contains(secret.as_str()), "audit metadata leaked plaintext");
                }
                for hash in &hashes {
                    assert!(!text.contains(hash.as_str()), "audit metadata leaked key hash");
                }
            }
            let created_events = events
                .iter()
                .filter(|event| event.action == "api_key.created")
                .count();
            let revoked_events = events
                .iter()
                .filter(|event| event.action == "api_key.revoked")
                .count();
            assert_eq!(created_events, 4);
            assert_eq!(revoked_events, 1);
            assert_eq!(events.len(), 5);

            // Privacy export: only user A's keys in account A; metadata only.
            let hook = ApiPrivacyHook::new();
            let subject_a = PrivacySubject {
                user_id: user_a,
                account_id: Some(account_a),
            };
            let bundle: PrivacyExportBundle = hook.export(&subject_a).await.expect("export");
            assert_eq!(bundle.module_id, "api");
            let records = bundle.records.as_array().expect("records array");
            let ids: BTreeSet<String> = records
                .iter()
                .map(|record| record["id"].as_str().expect("record id").to_owned())
                .collect();
            assert_eq!(
                ids,
                BTreeSet::from([
                    key_a1.api_key.id.to_string(),
                    key_a2.api_key.id.to_string(),
                ])
            );
            let export_text = bundle.records.to_string();
            assert!(!export_text.contains("keyHash"));
            assert!(!export_text.contains("key_hash"));
            for secret in &secrets {
                assert!(!export_text.contains(secret.as_str()));
            }
            for hash in &hashes {
                assert!(!export_text.contains(hash.as_str()));
            }
            assert!(records.iter().all(|record| record["keyPrefix"].is_string()));

            // Anonymize revokes active keys and redacts names for the subject only.
            let report: PrivacyOperationReport =
                hook.anonymize(&subject_a).await.expect("anonymize");
            assert_eq!(report.module_id, "api");
            assert_eq!(report.records_affected, 2);
            let admin = db::connection("admin").expect("admin connection");
            let a_ids = [
                key_a1.api_key.id.as_uuid(),
                key_a2.api_key.id.as_uuid(),
            ];
            for key_id in a_ids {
                let row = db::query!(
                    &admin,
                    "SELECT name, revoked_at FROM public.api_keys WHERE id = {key_id}"
                )
                .select_one_as::<PrivacyKeyRow>()
                .await
                .expect("anonymized row query")
                .expect("row exists");
                assert_eq!(row.name, "Redacted API Key");
                assert!(row.revoked_at.is_some());
            }
            let other_id = key_other.api_key.id.as_uuid();
            let other_row = db::query!(
                &admin,
                "SELECT name, revoked_at FROM public.api_keys WHERE id = {other_id}"
            )
            .select_one_as::<PrivacyKeyRow>()
            .await
            .expect("other row query")
            .expect("other row exists");
            assert_eq!(other_row.name, "Other User Key");
            assert!(other_row.revoked_at.is_none());
            let b_id = key_b.api_key.id.as_uuid();
            let b_row = db::query!(
                &admin,
                "SELECT name, revoked_at FROM public.api_keys WHERE id = {b_id}"
            )
            .select_one_as::<PrivacyKeyRow>()
            .await
            .expect("b row query")
            .expect("b row exists");
            assert_eq!(b_row.name, "Tenant B Key");
            assert!(b_row.revoked_at.is_none());

            // Seed per-key and account rate limit buckets for both tenants.
            let limiter = PostgresRateLimiter::default();
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("clock")
                .as_secs();
            for (account, key_id) in [
                (account_a, key_a1.api_key.id),
                (account_a, key_a2.api_key.id),
                (account_a, key_other.api_key.id),
                (account_b, key_b.api_key.id),
            ] {
                limiter
                    .check_and_consume(RateLimitRequest {
                        account_id: account,
                        key_id,
                        key_limit_override: None,
                        now_epoch_secs: now,
                    })
                    .await
                    .expect("consume rate limit");
            }
            let key_a1_bucket = format!("key:{}", key_a1.api_key.id);
            let key_a2_bucket = format!("key:{}", key_a2.api_key.id);
            let key_other_bucket = format!("key:{}", key_other.api_key.id);
            let key_b_bucket = format!("key:{}", key_b.api_key.id);
            let account_b_bucket = format!("acct:{account_b}");

            let before_a1 = db::query!(
                &admin,
                "SELECT count(*) FROM public.api_key_rate_limits WHERE bucket_key = {key_a1_bucket}"
            )
            .scalar::<i64>()
            .await
            .expect("before a1 count")
            .unwrap_or(0);
            assert_eq!(before_a1, 1);

            // Delete removes user A's keys + their key:<id> buckets, not others.
            let delete_report: PrivacyOperationReport =
                hook.delete(&subject_a).await.expect("delete");
            assert_eq!(delete_report.module_id, "api");
            assert_eq!(delete_report.records_affected, 2);

            let account_a_uuid = account_a.as_uuid();
            let user_a_uuid = user_a.as_uuid();
            let remaining_a = db::query!(
                &admin,
                "SELECT count(*) FROM public.api_keys WHERE account_id = {account_a_uuid} \
                 AND created_by_user_id = {user_a_uuid}"
            )
            .scalar::<i64>()
            .await
            .expect("remaining a keys")
            .unwrap_or(0);
            assert_eq!(remaining_a, 0);
            for bucket in [&key_a1_bucket, &key_a2_bucket] {
                let count = db::query!(
                    &admin,
                    "SELECT count(*) FROM public.api_key_rate_limits WHERE bucket_key = {bucket}"
                )
                .scalar::<i64>()
                .await
                .expect("deleted bucket count")
                .unwrap_or(0);
                assert_eq!(count, 0, "bucket {bucket} must be deleted");
            }
            // Other user's key in tenant A and all of tenant B remain.
            let other_remaining = db::query!(
                &admin,
                "SELECT count(*) FROM public.api_keys WHERE id = {other_id}"
            )
            .scalar::<i64>()
            .await
            .expect("other remaining")
            .unwrap_or(0);
            assert_eq!(other_remaining, 1);
            let other_bucket_count = db::query!(
                &admin,
                "SELECT count(*) FROM public.api_key_rate_limits WHERE bucket_key = {key_other_bucket}"
            )
            .scalar::<i64>()
            .await
            .expect("other bucket count")
            .unwrap_or(0);
            assert_eq!(other_bucket_count, 1);
            let b_remaining = db::query!(
                &admin,
                "SELECT count(*) FROM public.api_keys WHERE id = {b_id}"
            )
            .scalar::<i64>()
            .await
            .expect("b remaining")
            .unwrap_or(0);
            assert_eq!(b_remaining, 1);
            for bucket in [&key_b_bucket, &account_b_bucket] {
                let count = db::query!(
                    &admin,
                    "SELECT count(*) FROM public.api_key_rate_limits WHERE bucket_key = {bucket}"
                )
                .scalar::<i64>()
                .await
                .expect("tenant b bucket count")
                .unwrap_or(0);
                assert_eq!(count, 1, "tenant B bucket {bucket} must remain");
            }

            // ts-rs exports: deterministic api.ts + 5 files, no bigint/keyHash,
            // coexisting with kit-core exports.
            let first_dir = TempDir::new().expect("first temp dir");
            let second_dir = TempDir::new().expect("second temp dir");
            let first_written = export_api_types(first_dir.path()).expect("first export");
            let second_written = export_api_types(second_dir.path()).expect("second export");
            assert_eq!(first_written, second_written);
            assert_eq!(first_written.len(), API_TYPE_FILES.len() + 1);
            assert!(first_written.contains(&"api.ts".to_owned()));
            assert_eq!(first_written.len(), 6);
            let mut sorted = first_written.clone();
            sorted.sort();
            assert_eq!(first_written, sorted);
            for file in API_TYPE_FILES {
                assert!(first_written.contains(&file.to_owned()), "missing {file}");
            }
            let first_files = snapshot_ts_dir(first_dir.path());
            let second_files = snapshot_ts_dir(second_dir.path());
            assert_eq!(first_files, second_files);
            for (name, content) in &first_files {
                assert!(!content.contains("bigint"), "bigint in {name}");
                assert!(
                    !content.contains("keyHash") && !content.contains("key_hash"),
                    "hash field in {name}"
                );
            }
            let api_barrel = &first_files["api.ts"];
            assert!(api_barrel.starts_with("// @generated by kit-api"));
            assert_eq!(api_barrel.matches("export type {").count(), API_TYPE_FILES.len());
            assert!(!api_barrel.contains(".ts'"));

            let coexist_dir = TempDir::new().expect("coexist temp dir");
            let core_written = export_core_types(coexist_dir.path()).expect("core export");
            let api_written = export_api_types(coexist_dir.path()).expect("api export");
            let coexist_files = snapshot_ts_dir(coexist_dir.path());
            assert!(coexist_files.contains_key("index.ts"));
            assert!(coexist_files.contains_key("api.ts"));
            for file in &core_written {
                assert!(coexist_files.contains_key(file), "missing core {file}");
            }
            for file in &api_written {
                assert!(coexist_files.contains_key(file), "missing api {file}");
            }
            assert_eq!(coexist_files.len(), CORE_TYPE_FILES.len() + API_TYPE_FILES.len() + 2);
            assert!(!coexist_files["index.ts"].contains("ApiKeyDto"));
            assert!(!coexist_files["api.ts"].contains("ShellProps"));

            println!(
                "PROOF test_06 audit recorded {created_events} created + {revoked_events} revoked with zero plaintext/hash, privacy export=2 records metadata-only, anonymize revoked+redacted 2, delete removed user A keys and key:<id> buckets leaving B intact, ts-rs deterministic 6 files + core coexistence"
            );
        })
        .await
    })
    .await;
}
