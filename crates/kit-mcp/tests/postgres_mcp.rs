//! Dual-role PostgreSQL 17 end-to-end suite for the `kit-mcp` Streamable HTTP
//! transport.
//!
//! Every runtime HTTP request goes through `kit_api`'s bearer middleware
//! (`AuthenticateApiKey` with the `mcp` realm), the PostgreSQL account
//! principal resolver, the PostgreSQL rate limiter, and the MCP JSON-RPC
//! dispatcher. All runtime SQL runs as the least-privilege `app_user` role
//! (`NOBYPASSRLS NOINHERIT`) inside `with_tenant_tx`; only migrations and
//! fixtures run as `migrator_admin`.
//!
//! Run with:
//! `KIT_PG_PORT=55453 cargo test -p kit-mcp --test postgres_mcp -- --nocapture --test-threads=1`
//!
//! Requires the temporary container:
//! `docker run -d --rm --name p2-mcp-pg-test -e POSTGRES_PASSWORD=postgres -e POSTGRES_DB=kit_api_mcp_test -p 127.0.0.1:55453:5432 postgres:17-alpine`

#![allow(clippy::too_many_lines)]

use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use kit_api::{
    ApiConfig, ApiKeyEnvironment, ApiKeyService, AuthenticateApiKey, CreateApiKeyInput,
    CreatedApiKey, PostgresAccountPrincipalResolver, PostgresRateLimiter, RateLimitConfig,
};
use kit_core::controls::{ControlError, EntitlementChecker};
use kit_core::extensions::{AuditError, AuditEvent, AuditHook, AuditRegistry};
use kit_core::mail::{
    AuthMailError, AuthMailer, EmailVerificationMail, MagicLinkMail, OrgInvitationMail,
    PasswordResetMail,
};
use kit_core::tenancy::{
    AccountId, AccountKind, AccountRole, ActorContext, UserId, with_tenant_tx,
};
use kit_mcp::{
    DEFAULT_PROTOCOL_VERSION, FORBIDDEN, INVALID_PARAMS, INVALID_REQUEST, McpCallContext,
    McpConfig, McpContentBlock, McpError, McpRegistry, McpResource, McpResourceContent,
    McpResourceDescriptor, McpServer, McpTool, McpToolDescriptor, McpToolOutput,
    register_mcp_routes,
};
use kit_tenancy::{
    PERM_ACCOUNT_DELETE, PERM_ACCOUNT_READ, PERM_MEMBERS_READ, PostgresRoleConfig, RbacService,
    RoleCatalog, TENANCY_PERMISSIONS, TenancyConfig, TenancyService, bootstrap_postgres_roles,
    run_migrations,
};
use laravel::config::Env;
use laravel::config::database::ConnectionConfig;
use laravel::http::StatusCode;
use laravel::testing::{MakesConsoleRequests, MakesHttpRequests, TestResponse};
use laravel::{Application, db};
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::{Mutex as AsyncMutex, OnceCell};

/// Browser origin explicitly allowlisted by the server configuration.
const ALLOWED_ORIGIN: &str = "https://app.example.test";
/// Bearer realm advertised by the MCP endpoint.
const REALM: &str = "mcp";
/// Scopes every fixture owner holds and may therefore mint API keys for.
const MCP_KEY_SCOPES: [&str; 3] = ["resources.read", "tools.admin", "tools.read"];
/// Entitlement the gated tool requires; the fixture checker never grants it.
const GATED_ENTITLEMENT: &str = "mcp.pro";

static PG_LOCK: AsyncMutex<()> = AsyncMutex::const_new(());
static SEED: OnceCell<Seed> = OnceCell::const_new();

// ---------------------------------------------------------------------------
// Database wiring
// ---------------------------------------------------------------------------

fn pg_port() -> String {
    std::env::var("KIT_PG_PORT")
        .ok()
        .map(|port| port.trim().to_owned())
        .filter(|port| !port.is_empty())
        .unwrap_or_else(|| "55451".to_owned())
}

fn app_db_url() -> String {
    format!(
        "postgres://app_user:app_pass@127.0.0.1:{}/kit_api_mcp_test",
        pg_port()
    )
}

fn admin_db_url() -> String {
    format!(
        "postgres://migrator_admin:migrator_pass@127.0.0.1:{}/kit_api_mcp_test",
        pg_port()
    )
}

fn super_db_url() -> String {
    format!(
        "postgres://postgres:postgres@127.0.0.1:{}/kit_api_mcp_test",
        pg_port()
    )
}

fn test_app(server: McpServer, auth: AuthenticateApiKey) -> Application {
    Application::configure()
        .replace_env(Env::default())
        .with_config(|config, _| {
            config.cache.default = "memory".into();
            config.queue.default = "sync".into();
            config.database.default = "app".into();
            config.database.add_connection(
                "app",
                ConnectionConfig::new(app_db_url()).max_connections(8),
            );
            config
                .database
                .add_connection("admin", ConnectionConfig::new(admin_db_url()));
            config
                .database
                .add_connection("superuser", ConnectionConfig::new(super_db_url()));
        })
        .with_migrations(kit_api::migrations())
        .with_services(move |registrar| {
            registrar.instance(server);
        })
        .with_routing(move |routing, _| {
            routing.routes(move |routes| {
                register_mcp_routes(routes, auth, "/mcp");
            });
        })
        .create()
}

// ---------------------------------------------------------------------------
// Audit recorder
// ---------------------------------------------------------------------------

#[derive(Clone, Default)]
struct RecordingHook {
    events: Arc<Mutex<Vec<AuditEvent>>>,
}

impl std::fmt::Debug for RecordingHook {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("RecordingHook")
            .field("recorded", &self.events.lock().map_or(0, |events| events.len()))
            .finish()
    }
}

impl RecordingHook {
    fn events(&self) -> Vec<AuditEvent> {
        self.events
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    fn actions(&self) -> Vec<String> {
        self.events().into_iter().map(|event| event.action).collect()
    }

    fn event(&self, action: &str) -> AuditEvent {
        self.events()
            .into_iter()
            .find(|event| event.action == action)
            .unwrap_or_else(|| panic!("expected audit event `{action}` in {:?}", self.actions()))
    }
}

#[async_trait]
impl AuditHook for RecordingHook {
    fn name(&self) -> &'static str {
        "mcp-postgres-recorder"
    }

    async fn record(&self, event: &AuditEvent) -> Result<(), AuditError> {
        self.events
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(event.clone());
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// Entitlement checker
// ---------------------------------------------------------------------------

/// Grants the `mcp` feature and denies every other feature key, so an
/// entitlement-gated tool must fail closed.
#[derive(Debug, Clone, Copy)]
struct TestEntitlements;

#[async_trait]
impl EntitlementChecker for TestEntitlements {
    async fn has_entitlement(
        &self,
        _account_id: AccountId,
        feature_key: &str,
    ) -> Result<bool, ControlError> {
        Ok(feature_key == "mcp")
    }

    async fn active_entitlements(
        &self,
        _account_id: AccountId,
    ) -> Result<Vec<String>, ControlError> {
        Ok(vec!["mcp".to_owned()])
    }
}

// ---------------------------------------------------------------------------
// Tools and resources
// ---------------------------------------------------------------------------

fn empty_schema() -> Value {
    json!({ "type": "object", "properties": {}, "additionalProperties": false })
}

/// Lists the `api_keys` rows visible to the caller's tenant inside a
/// `with_tenant_tx` transaction: RLS decides, not the handler.
#[derive(Debug)]
struct TenantApiKeysTool;

#[async_trait]
impl McpTool for TenantApiKeysTool {
    fn descriptor(&self) -> McpToolDescriptor {
        McpToolDescriptor {
            name: "kit.tenant_api_keys".to_owned(),
            description: "List API key identifiers visible to the caller's tenant".to_owned(),
            input_schema: empty_schema(),
            required_scopes: vec!["tools.read".to_owned()],
            required_entitlement: None,
        }
    }

    async fn call(
        &self,
        ctx: &McpCallContext,
        _arguments: Value,
    ) -> Result<McpToolOutput, McpError> {
        let account_id = ctx.tenant.account_id;
        let joined = with_tenant_tx(account_id, async move |tx| {
            db::query!(
                tx,
                "SELECT array_to_string(array_agg(id::text ORDER BY id), ',') AS ids \
                 FROM public.api_keys"
            )
            .scalar::<String>()
            .await
        })
        .await
        .map_err(|error| McpError::Internal(error.to_string()))?
        .unwrap_or_default();
        let ids: Vec<&str> = joined
            .split(',')
            .filter(|id| !id.is_empty())
            .collect();
        Ok(McpToolOutput::success(vec![McpContentBlock::json(
            json!({ "accountId": account_id.to_string(), "apiKeyIds": ids }),
        )]))
    }
}

/// Echoes its single string argument.
#[derive(Debug)]
struct EchoTool;

#[async_trait]
impl McpTool for EchoTool {
    fn descriptor(&self) -> McpToolDescriptor {
        McpToolDescriptor {
            name: "kit.echo".to_owned(),
            description: "Echo a string argument".to_owned(),
            input_schema: json!({
                "type": "object",
                "properties": { "query": { "type": "string" } },
                "required": ["query"],
                "additionalProperties": false,
            }),
            required_scopes: vec!["tools.read".to_owned()],
            required_entitlement: None,
        }
    }

    async fn call(
        &self,
        _ctx: &McpCallContext,
        arguments: Value,
    ) -> Result<McpToolOutput, McpError> {
        let query = arguments
            .get("query")
            .and_then(Value::as_str)
            .unwrap_or_default();
        Ok(McpToolOutput::success(vec![
            McpContentBlock::text(format!("echo:{query}")),
            McpContentBlock::json(json!({ "length": query.len() })),
        ]))
    }
}

/// Requires the `tools.admin` scope.
#[derive(Debug)]
struct PrivilegedTool;

#[async_trait]
impl McpTool for PrivilegedTool {
    fn descriptor(&self) -> McpToolDescriptor {
        McpToolDescriptor {
            name: "kit.privileged".to_owned(),
            description: "Privileged administrative tool".to_owned(),
            input_schema: empty_schema(),
            required_scopes: vec!["tools.admin".to_owned()],
            required_entitlement: None,
        }
    }

    async fn call(
        &self,
        _ctx: &McpCallContext,
        _arguments: Value,
    ) -> Result<McpToolOutput, McpError> {
        Ok(McpToolOutput::success(vec![McpContentBlock::text(
            "privileged-ok",
        )]))
    }
}

/// Requires the `mcp` scope plus the `mcp.pro` entitlement the fixture never
/// grants.
#[derive(Debug)]
struct GatedTool;

#[async_trait]
impl McpTool for GatedTool {
    fn descriptor(&self) -> McpToolDescriptor {
        McpToolDescriptor {
            name: "kit.gated".to_owned(),
            description: "Entitlement-gated tool".to_owned(),
            input_schema: empty_schema(),
            required_scopes: vec!["tools.read".to_owned()],
            required_entitlement: Some(GATED_ENTITLEMENT.to_owned()),
        }
    }

    async fn call(
        &self,
        _ctx: &McpCallContext,
        _arguments: Value,
    ) -> Result<McpToolOutput, McpError> {
        Ok(McpToolOutput::success(vec![McpContentBlock::text("gated-ok")]))
    }
}

/// Summarizes the caller's tenant inside `with_tenant_tx`.
#[derive(Debug)]
struct TenantSummaryResource;

#[async_trait]
impl McpResource for TenantSummaryResource {
    fn descriptor(&self) -> McpResourceDescriptor {
        McpResourceDescriptor {
            uri: "kit://tenant/summary".to_owned(),
            name: "tenant summary".to_owned(),
            description: "Active API key count for the caller's tenant".to_owned(),
            mime_type: "application/json".to_owned(),
            required_scopes: vec!["resources.read".to_owned()],
            required_entitlement: None,
        }
    }

    async fn read(&self, ctx: &McpCallContext) -> Result<McpResourceContent, McpError> {
        let account_id = ctx.tenant.account_id;
        let count = with_tenant_tx(account_id, async move |tx| {
            db::query!(
                tx,
                "SELECT count(*) FROM public.api_keys WHERE revoked_at IS NULL"
            )
            .scalar::<i64>()
            .await
        })
        .await
        .map_err(|error| McpError::Internal(error.to_string()))?
        .unwrap_or(0);
        Ok(McpResourceContent::json(
            "kit://tenant/summary",
            "application/json",
            json!({ "accountId": account_id.to_string(), "activeApiKeys": count }),
        ))
    }
}

fn test_registry() -> McpRegistry {
    let mut registry = McpRegistry::new();
    registry
        .register_tool(Arc::new(TenantApiKeysTool))
        .expect("register tenant api keys tool");
    registry.register_tool(Arc::new(EchoTool)).expect("register echo tool");
    registry
        .register_tool(Arc::new(PrivilegedTool))
        .expect("register privileged tool");
    registry.register_tool(Arc::new(GatedTool)).expect("register gated tool");
    registry
        .register_resource(Arc::new(TenantSummaryResource))
        .expect("register tenant summary resource");
    registry
}

fn mcp_config() -> McpConfig {
    McpConfig::default()
        .with_allowed_origins([ALLOWED_ORIGIN])
        .with_max_body_bytes(1_048_576)
}

struct Harness {
    app: Application,
    audit: Arc<RecordingHook>,
}

fn harness() -> Harness {
    mcp_config().validate().expect("valid mcp config");
    let audit = Arc::new(RecordingHook::default());
    let mut registry = AuditRegistry::default();
    registry.register(audit.clone());
    let server = McpServer::new(mcp_config(), test_registry())
        .with_entitlements(Arc::new(TestEntitlements))
        .with_audit_registry(registry);
    let auth = AuthenticateApiKey::new(api_key_service()).with_realm(REALM);
    Harness {
        app: test_app(server, auth),
        audit,
    }
}

// ---------------------------------------------------------------------------
// Fixtures
// ---------------------------------------------------------------------------

fn api_key_service() -> ApiKeyService {
    ApiKeyService::new(
        ApiConfig::default(),
        Arc::new(PostgresAccountPrincipalResolver::new("web")),
        Arc::new(PostgresRateLimiter::new(RateLimitConfig::default())),
    )
}

/// Seed catalog: every owner holds the MCP scopes; a member holds only
/// `tools.read`, so demoting an owner removes `tools.admin` on the next call.
fn test_catalog() -> RoleCatalog {
    RoleCatalog::default()
        .with_role(
            "owner",
            TENANCY_PERMISSIONS.iter().copied().chain(MCP_KEY_SCOPES),
        )
        .with_role(
            "admin",
            TENANCY_PERMISSIONS
                .iter()
                .copied()
                .filter(|permission| *permission != PERM_ACCOUNT_DELETE)
                .chain(MCP_KEY_SCOPES),
        )
        .with_role("member", [PERM_ACCOUNT_READ, PERM_MEMBERS_READ, "tools.read"])
}

fn tenancy_service() -> TenancyService {
    let config = TenancyConfig::default().with_role_catalog(test_catalog());
    let rbac = RbacService::new(config.permission_guard.clone()).expect("rbac service");
    TenancyService::new(config, rbac)
}

fn key_actor(account_id: AccountId, user_id: UserId) -> ActorContext {
    ActorContext::authenticated(user_id, "Fixture Owner", "owner@mcp.test")
        .with_active_account(account_id, AccountKind::Organization, AccountRole::Owner)
        .with_permissions(
            MCP_KEY_SCOPES
                .iter()
                .copied()
                .chain(["api_keys.manage", "api_keys.read"]),
        )
}

async fn create_fixture_key(
    api: &ApiKeyService,
    account_id: AccountId,
    user_id: UserId,
    name: &str,
    scopes: &[&str],
    rate_limit_per_minute: Option<u32>,
) -> CreatedApiKey {
    api.create_key(
        &key_actor(account_id, user_id),
        CreateApiKeyInput {
            name: name.to_owned(),
            environment: ApiKeyEnvironment::Test,
            scopes: scopes.iter().map(|scope| (*scope).to_owned()).collect(),
            rate_limit_per_minute,
            expires_at: None,
        },
    )
    .await
    .unwrap_or_else(|error| panic!("create api key `{name}`: {error}"))
}

#[derive(Default)]
struct FakeAuthMailer;

#[async_trait]
impl AuthMailer for FakeAuthMailer {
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

/// Seeded tenants and API keys shared by every scenario.
#[derive(Debug, Clone)]
struct Seed {
    org_a: AccountId,
    org_b: AccountId,
    carol: UserId,
    org_c: AccountId,
    dave: UserId,
    eve: UserId,
    /// Tenant A owner key with `tools.read` + `tools.admin` + `resources.read`.
    a_full: String,
    /// Tenant A key limited to `tools.read`.
    a_read: String,
    /// Tenant A key revoked after creation.
    a_revoked: String,
    /// Tenant A key whose expiry moved into the past.
    a_expired: String,
    /// Tenant A key with a per-key rate limit of two requests per minute.
    a_rate: String,
    /// Tenant B keys, which must never be visible from Tenant A.
    b_key_ids: Vec<String>,
    /// Tenant C key with `tools.admin`, demoted mid-suite.
    c_privileged: String,
    /// Every API key identifier that exists in Tenant A.
    a_key_ids: Vec<String>,
}

fn plaintext(created: &CreatedApiKey) -> String {
    created.plaintext_key.expose_secret().to_owned()
}

async fn seed_fixture() -> Seed {
    let tenancy = tenancy_service();
    let api = api_key_service();
    let mailer = FakeAuthMailer;

    let alice = tenancy
        .signup("alice@mcp.test", "Alice")
        .await
        .expect("signup alice")
        .user_id;
    let org_a = tenancy
        .create_organization(alice, "MCP Alpha", "mcp-alpha")
        .await
        .expect("create tenant a")
        .id;

    let carol = tenancy
        .signup("carol@mcp.test", "Carol")
        .await
        .expect("signup carol")
        .user_id;
    let org_b = tenancy
        .create_organization(carol, "MCP Beta", "mcp-beta")
        .await
        .expect("create tenant b")
        .id;

    let dave = tenancy
        .signup("dave@mcp.test", "Dave")
        .await
        .expect("signup dave")
        .user_id;
    let org_c = tenancy
        .create_organization(dave, "MCP Gamma", "mcp-gamma")
        .await
        .expect("create tenant c")
        .id;
    let eve = tenancy
        .signup("eve@mcp.test", "Eve")
        .await
        .expect("signup eve")
        .user_id;
    let invitation = tenancy
        .create_invitation(
            org_c,
            dave,
            "Dave",
            "eve@mcp.test",
            &AccountRole::Owner,
            &mailer,
        )
        .await
        .expect("invite eve as owner");
    tenancy
        .accept_invitation(org_c, eve, invitation.raw_token.expose_secret())
        .await
        .expect("eve accepts invitation");

    let a_full = create_fixture_key(
        &api,
        org_a,
        alice,
        "alpha full",
        &["resources.read", "tools.admin", "tools.read"],
        None,
    )
    .await;
    let a_read =
        create_fixture_key(&api, org_a, alice, "alpha read", &["tools.read"], None).await;
    let a_revoked =
        create_fixture_key(&api, org_a, alice, "alpha revoked", &["tools.read"], None).await;
    let a_expired =
        create_fixture_key(&api, org_a, alice, "alpha expired", &["tools.read"], None).await;
    let a_rate = create_fixture_key(
        &api,
        org_a,
        alice,
        "alpha rate limited",
        &["tools.read"],
        Some(2),
    )
    .await;
    let b_first = create_fixture_key(
        &api,
        org_b,
        carol,
        "beta first",
        &["resources.read", "tools.read"],
        None,
    )
    .await;
    let b_second = create_fixture_key(
        &api,
        org_b,
        carol,
        "beta second",
        &["resources.read", "tools.read"],
        None,
    )
    .await;
    let c_privileged = create_fixture_key(
        &api,
        org_c,
        dave,
        "gamma privileged",
        &["tools.admin"],
        None,
    )
    .await;
    let _c_read =
        create_fixture_key(&api, org_c, dave, "gamma read", &["tools.read"], None).await;

    api.revoke_key(&key_actor(org_a, alice), a_revoked.api_key.id)
        .await
        .expect("revoke alpha key");

    // Fixture-only write through the migrator role: create_key rejects a past
    // expiry, so the expired key is aged out after creation.
    let expired_id = a_expired.api_key.id.as_uuid();
    let admin = db::connection("admin").expect("admin connection");
    db::query!(
        &admin,
        "UPDATE public.api_keys \
         SET expires_at = now() - interval '1 hour', updated_at = now() \
         WHERE id = {expired_id}"
    )
    .update()
    .await
    .expect("expire alpha key");

    let a_key_ids = [
        &a_full,
        &a_read,
        &a_revoked,
        &a_expired,
        &a_rate,
    ]
    .into_iter()
    .map(|created: &CreatedApiKey| created.api_key.id.to_string())
    .collect();

    Seed {
        org_a,
        org_b,
        carol,
        org_c,
        dave,
        eve,
        a_full: plaintext(&a_full),
        a_read: plaintext(&a_read),
        a_revoked: plaintext(&a_revoked),
        a_expired: plaintext(&a_expired),
        a_rate: plaintext(&a_rate),
        b_key_ids: vec![
            b_first.api_key.id.to_string(),
            b_second.api_key.id.to_string(),
        ],
        c_privileged: plaintext(&c_privileged),
        a_key_ids,
    }
}

async fn bootstrap_database(app: &Application) -> Seed {
    bootstrap_postgres_roles(&super_db_url(), &PostgresRoleConfig::default(), true)
        .await
        .expect("bootstrap migrator_admin/app_user roles");
    let applied = run_migrations(&admin_db_url())
        .await
        .expect("run tenancy migrations as migrator_admin");
    assert_eq!(
        applied,
        vec!["0001_create_tenancy_tables", "0002_create_rbac_tables"],
        "tenancy migrations apply once"
    );
    app.command("migrate --database admin --force")
        .await
        .assert_successful();
    app.scope(async || Box::pin(seed_fixture()).await).await
}

async fn seed_for(app: &Application) -> &'static Seed {
    SEED.get_or_init(|| async { Box::pin(bootstrap_database(app)).await })
        .await
}

// ---------------------------------------------------------------------------
// Request helpers
// ---------------------------------------------------------------------------

fn rpc(method: &str, id: u64, params: Option<Value>) -> Value {
    let mut request = json!({ "jsonrpc": "2.0", "id": id, "method": method });
    if let Some(params) = params {
        request["params"] = params;
    }
    request
}

fn tool_call(name: &str, arguments: &Value) -> Value {
    rpc(
        "tools/call",
        7,
        Some(json!({ "name": name, "arguments": arguments })),
    )
}

async fn post_mcp(
    app: &Application,
    token: Option<&str>,
    headers: &[(&str, &str)],
    body: Value,
) -> TestResponse {
    // The transport stack (router, middleware, MCP dispatch, database) builds a
    // deep future in debug builds; keep it on the heap so the scenario futures
    // stay well inside the default test thread stack.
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

fn raw_mcp_request(
    token: Option<&str>,
    origin_headers: &[&[u8]],
    body: &[u8],
    content_length: Option<usize>,
    chunked: bool,
) -> Vec<u8> {
    let mut request =
        b"POST /mcp HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n".to_vec();
    if let Some(token) = token {
        request.extend_from_slice(format!("Authorization: Bearer {token}\r\n").as_bytes());
    }
    for origin in origin_headers {
        request.extend_from_slice(b"Origin: ");
        request.extend_from_slice(origin);
        request.extend_from_slice(b"\r\n");
    }
    request.extend_from_slice(b"Content-Type: application/json\r\n");
    if let Some(length) = content_length {
        request.extend_from_slice(format!("Content-Length: {length}\r\n").as_bytes());
    }
    if chunked {
        request.extend_from_slice(b"Transfer-Encoding: chunked\r\n");
    }
    request.extend_from_slice(b"\r\n");
    if chunked {
        for chunk in body.chunks(65_536) {
            request.extend_from_slice(format!("{:x}\r\n", chunk.len()).as_bytes());
            request.extend_from_slice(chunk);
            request.extend_from_slice(b"\r\n");
        }
        request.extend_from_slice(b"0\r\n\r\n");
    } else if !body.is_empty() {
        request.extend_from_slice(body);
    }
    request
}

async fn call_with_origin(app: &Application, token: &str, body: Value) -> TestResponse {
    post_mcp(app, Some(token), &[("origin", ALLOWED_ORIGIN)], body).await
}

fn error_code(response: &TestResponse) -> i32 {
    let code = response
        .json()
        .get("error")
        .and_then(|error| error.get("code"))
        .and_then(Value::as_i64)
        .unwrap_or_else(|| panic!("expected a JSON-RPC error body: {}", response.text()));
    i32::try_from(code).unwrap_or_else(|_| panic!("JSON-RPC error code {code} out of range"))
}

fn result_of(response: &TestResponse) -> Value {
    response
        .json()
        .get("result")
        .cloned()
        .unwrap_or_else(|| panic!("expected a JSON-RPC result body: {}", response.text()))
}

fn names_of(result: &Value, field: &str, key: &str) -> Vec<String> {
    result
        .get(field)
        .and_then(Value::as_array)
        .map(|entries| {
            entries
                .iter()
                .filter_map(|entry| entry.get(key).and_then(Value::as_str))
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

async fn tools_list(app: &Application, token: &str) -> Vec<String> {
    let response = call_with_origin(app, token, rpc("tools/list", 2, None)).await;
    assert_eq!(response.status(), StatusCode::OK);
    names_of(&result_of(&response), "tools", "name")
}

async fn resources_list(app: &Application, token: &str) -> Vec<String> {
    let response = call_with_origin(app, token, rpc("resources/list", 3, None)).await;
    assert_eq!(response.status(), StatusCode::OK);
    names_of(&result_of(&response), "resources", "uri")
}

// ---------------------------------------------------------------------------
// Scenario 1: unauthenticated requests are challenged
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_01_unauthenticated_post_is_unauthorized_with_mcp_challenge() {
    let _guard = PG_LOCK.lock().await;
    let Harness { app, audit } = harness();
    let _seed = seed_for(&app).await;

    app.scope(async || {
        let response = post_mcp(
            &app,
            None,
            &[("origin", ALLOWED_ORIGIN)],
            rpc("ping", 1, None),
        )
        .await;
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
        let challenge = response.header("www-authenticate").unwrap_or_default();
        assert_eq!(challenge, "Bearer realm=\"mcp\"", "{challenge}");
        // The bearer middleware answers before dispatch, so the body is the
        // generic kit-api error and never a JSON-RPC payload or key material.
        assert_eq!(response.json()["error"], "invalid api key");
        assert!(audit.events().is_empty(), "{:?}", audit.actions());

        // A non-bearer scheme is rejected without touching the database.
        let basic = post_mcp(
            &app,
            None,
            &[
                ("origin", ALLOWED_ORIGIN),
                ("authorization", "Basic cm9vdDpzZWNyZXQ="),
            ],
            rpc("ping", 2, None),
        )
        .await;
        assert_eq!(basic.status(), StatusCode::UNAUTHORIZED);
        assert_eq!(
            basic.header("www-authenticate"),
            Some("Bearer realm=\"mcp\"")
        );

        println!(
            "PROOF 01 unauthenticated POST /mcp -> 401 Unauthorized with WWW-Authenticate: Bearer realm=\"mcp\" (generic error body, no JSON-RPC dispatch, no audit)"
        );
    })
    .await;
}

// ---------------------------------------------------------------------------
// Scenario 2: malformed, unknown, revoked, and expired keys
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_02_malformed_unknown_revoked_and_expired_keys_are_unauthorized() {
    let _guard = PG_LOCK.lock().await;
    let Harness { app, .. } = harness();
    let seed = seed_for(&app).await;

    app.scope(async || {
        let unknown = format!("krk_test_0123456789ab_{}", "0".repeat(64));
        let cases: [(&str, String); 4] = [
            ("malformed", "not-a-key".to_owned()),
            ("unknown", unknown),
            ("revoked", seed.a_revoked.clone()),
            ("expired", seed.a_expired.clone()),
        ];
        for (label, token) in cases {
            let response =
                call_with_origin(&app, &token, rpc("ping", 1, None)).await;
            assert_eq!(
                response.status(),
                StatusCode::UNAUTHORIZED,
                "{label} key must be rejected"
            );
            assert_eq!(response.header("www-authenticate"), Some("Bearer realm=\"mcp\""));
            assert_eq!(response.json()["error"], "invalid api key", "{label}");
            let body = response.text();
            assert!(!body.contains(&token), "{label} leaked the presented key");
            assert!(
                !body.to_lowercase().contains("hash"),
                "{label} leaked hash material"
            );
        }

        // A valid, unexpired, unrevoked key still works, proving the failures
        // above are about key state and not the harness.
        let healthy = call_with_origin(&app, &seed.a_full, rpc("ping", 9, None)).await;
        assert_eq!(healthy.status(), StatusCode::OK);

        println!(
            "PROOF 02 malformed/unknown/revoked/expired keys -> 401 Unauthorized (no key material echoed); a healthy key -> 200 OK"
        );
    })
    .await;
}

// ---------------------------------------------------------------------------
// Scenario 3: scope denial with audit and discovery filtering
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_03_wrong_scope_is_forbidden_audited_and_hidden_from_discovery() {
    let _guard = PG_LOCK.lock().await;
    let Harness { app, audit } = harness();
    let seed = seed_for(&app).await;

    app.scope(async || {
        let denied_tool =
            call_with_origin(&app, &seed.a_read, tool_call("kit.privileged", &json!({}))).await;
        assert_eq!(denied_tool.status(), StatusCode::FORBIDDEN);
        assert_eq!(error_code(&denied_tool), FORBIDDEN);
        assert_eq!(denied_tool.json()["error"]["message"], "forbidden");

        let denied_event = audit.event("mcp.tool.denied");
        assert_eq!(denied_event.target_type.as_deref(), Some("mcp_tool"));
        assert_eq!(denied_event.target_id.as_deref(), Some("kit.privileged"));
        assert_eq!(denied_event.metadata["reason"], "missing_scope");
        assert_eq!(denied_event.metadata["tool"], "kit.privileged");
        assert_eq!(denied_event.account_id, Some(seed.org_a));

        let denied_resource = call_with_origin(
            &app,
            &seed.a_read,
            rpc(
                "resources/read",
                4,
                Some(json!({ "uri": "kit://tenant/summary" })),
            ),
        )
        .await;
        assert_eq!(denied_resource.status(), StatusCode::FORBIDDEN);
        assert_eq!(error_code(&denied_resource), FORBIDDEN);
        let resource_event = audit.event("mcp.resource.denied");
        assert_eq!(resource_event.target_type.as_deref(), Some("mcp_resource"));
        assert_eq!(resource_event.metadata["reason"], "missing_scope");

        let tools = tools_list(&app, &seed.a_read).await;
        assert!(!tools.contains(&"kit.privileged".to_owned()), "{tools:?}");
        assert!(tools.contains(&"kit.echo".to_owned()), "{tools:?}");
        let resources = resources_list(&app, &seed.a_read).await;
        assert!(
            !resources.contains(&"kit://tenant/summary".to_owned()),
            "{resources:?}"
        );

        println!(
            "PROOF 03 wrong-scope key -> 403 (-32003) on tools/call and resources/read, audit mcp.tool.denied/mcp.resource.denied reason=missing_scope, entries omitted from tools/list and resources/list"
        );
    })
    .await;
}

// ---------------------------------------------------------------------------
// Scenario 4: entitlement gate fails closed
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_04_missing_entitlement_is_forbidden_and_hidden_from_discovery() {
    let _guard = PG_LOCK.lock().await;
    let Harness { app, audit } = harness();
    let seed = seed_for(&app).await;

    app.scope(async || {
        // The tool's scope is held; only the `mcp.pro` entitlement is missing.
        let denied = call_with_origin(&app, &seed.a_read, tool_call("kit.gated", &json!({}))).await;
        assert_eq!(denied.status(), StatusCode::FORBIDDEN);
        assert_eq!(error_code(&denied), FORBIDDEN);
        let event = audit.event("mcp.tool.denied");
        assert_eq!(event.metadata["tool"], "kit.gated");
        assert_eq!(event.metadata["reason"], "missing_entitlement");

        let tools = tools_list(&app, &seed.a_read).await;
        assert!(!tools.contains(&"kit.gated".to_owned()), "{tools:?}");

        println!(
            "PROOF 04 entitlement `{GATED_ENTITLEMENT}` absent -> 403 (-32003) with audit reason=missing_entitlement and kit.gated omitted from tools/list"
        );
    })
    .await;
}

// ---------------------------------------------------------------------------
// Scenario 5: cross-tenant denial and RLS isolation inside a tool
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_05_cross_tenant_header_denied_and_tool_rls_isolation() {
    let _guard = PG_LOCK.lock().await;
    let Harness { app, .. } = harness();
    let seed = seed_for(&app).await;

    app.scope(async || {
        // A Tenant A key demanding Tenant B fails closed in the middleware.
        let mismatch = post_mcp(
            &app,
            Some(&seed.a_full),
            &[
                ("origin", ALLOWED_ORIGIN),
                ("x-account-id", &seed.org_b.to_string()),
            ],
            rpc("ping", 1, None),
        )
        .await;
        assert_eq!(mismatch.status(), StatusCode::FORBIDDEN);
        assert_eq!(mismatch.json()["error"], "forbidden");
        assert!(mismatch.header("www-authenticate").is_none());

        // The tenant-scoped tool filters inside `with_tenant_tx`, so the RLS
        // policy and not the handler decides what is visible.
        let scoped = call_with_origin(
            &app,
            &seed.a_read,
            tool_call("kit.tenant_api_keys", &json!({})),
        )
        .await;
        assert_eq!(scoped.status(), StatusCode::OK);
        let result = result_of(&scoped);
        assert_eq!(result["isError"], false);
        let visible: Vec<String> = result["content"]
            .as_array()
            .and_then(|blocks| blocks.first())
            .and_then(|block| block.get("data"))
            .and_then(|data| data.get("apiKeyIds"))
            .and_then(Value::as_array)
            .map(|ids| {
                ids.iter()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default();
        assert_eq!(
            result["content"][0]["data"]["accountId"],
            seed.org_a.to_string()
        );
        assert!(!visible.is_empty(), "Tenant A must see its own keys");
        for key_id in &visible {
            assert!(
                seed.a_key_ids.contains(key_id),
                "Tenant A saw a foreign key: {key_id}"
            );
            assert!(
                !seed.b_key_ids.contains(key_id),
                "Tenant B key leaked into Tenant A: {key_id}"
            );
        }
        assert_eq!(visible.len(), seed.a_key_ids.len());
        for key_id in &seed.b_key_ids {
            assert!(
                !visible.contains(key_id),
                "Tenant B key {key_id} leaked through MCP"
            );
        }

        // `app_user` without a tenant GUC sees nothing: the policy fails closed.
        let unscoped = db::default_connection()
            .expect("app connection")
            .query("SELECT count(*) FROM public.api_keys")
            .scalar::<i64>()
            .await
            .expect("unscoped count")
            .unwrap_or(-1);
        assert_eq!(unscoped, 0, "app_user without a tenant GUC must see no keys");

        println!(
            "PROOF 05 Tenant A key + x-account-id: Tenant B -> 403 Forbidden; tenant-scoped tool returned {} of {} Tenant A keys and 0 of {} Tenant B keys; app_user without GUC saw 0 rows",
            visible.len(),
            seed.a_key_ids.len(),
            seed.b_key_ids.len()
        );
    })
    .await;
}

// ---------------------------------------------------------------------------
// Scenario 6: live permission intersection after a demotion
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_06_demoting_the_key_creator_revokes_privileged_access() {
    let _guard = PG_LOCK.lock().await;
    let Harness { app, audit } = harness();
    let seed = seed_for(&app).await;

    app.scope(async || {
        let allowed = call_with_origin(
            &app,
            &seed.c_privileged,
            tool_call("kit.privileged", &json!({})),
        )
        .await;
        assert_eq!(allowed.status(), StatusCode::OK);
        assert_eq!(allowed.json()["result"]["isError"], false);

        // Eve (a second owner of Tenant C) demotes Dave, the key creator.
        let tenancy = tenancy_service();
        let member = tenancy
            .update_member_role(seed.org_c, seed.eve, seed.dave, &AccountRole::Member)
            .await
            .expect("demote key creator");
        assert_eq!(member.role, AccountRole::Member);

        let denied = call_with_origin(
            &app,
            &seed.c_privileged,
            tool_call("kit.privileged", &json!({})),
        )
        .await;
        assert_eq!(denied.status(), StatusCode::FORBIDDEN);
        assert_eq!(error_code(&denied), FORBIDDEN);
        let event = audit.event("mcp.tool.denied");
        assert_eq!(event.metadata["reason"], "missing_scope");
        assert_eq!(event.target_id.as_deref(), Some("kit.privileged"));

        // Discovery narrows too: the live intersection no longer holds any
        // tool scope, so the key cannot even be advertised the tool.
        let tools = tools_list(&app, &seed.c_privileged).await;
        assert!(!tools.contains(&"kit.privileged".to_owned()), "{tools:?}");

        println!(
            "PROOF 06 privileged tool 200 OK before owner->member demotion of the key creator, 403 (-32003) on the very next POST /mcp; tools/list no longer advertises kit.privileged"
        );
    })
    .await;
}

// ---------------------------------------------------------------------------
// Scenario 7: strict origin policy with no loopback bypass
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_07_strict_origin_policy_has_no_loopback_bypass() {
    let _guard = PG_LOCK.lock().await;
    let Harness { app, .. } = harness();
    let seed = seed_for(&app).await;

    app.scope(async || {
        let rejected = [
            "https://evil.example",
            "http://localhost:9999",
            "http://127.0.0.1:8080",
            "http://[::1]:3000",
        ];
        for origin in rejected {
            let response = post_mcp(
                &app,
                Some(&seed.a_full),
                &[("origin", origin)],
                rpc("ping", 1, None),
            )
            .await;
            assert_eq!(
                response.status(),
                StatusCode::FORBIDDEN,
                "origin {origin} must be rejected"
            );
            assert_eq!(error_code(&response), FORBIDDEN);
            assert_eq!(response.json()["error"]["message"], "origin not allowed");
        }

        let missing = post_mcp(&app, Some(&seed.a_full), &[], rpc("ping", 2, None)).await;
        assert_eq!(missing.status(), StatusCode::OK);

        let allowlisted = call_with_origin(&app, &seed.a_full, rpc("ping", 3, None)).await;
        assert_eq!(allowlisted.status(), StatusCode::OK);

        // Origin middleware runs before bearer authentication: an unauthenticated
        // request with a disallowed Origin is rejected with 403, not 401.
        let unauth_origin = post_mcp(
            &app,
            None,
            &[("origin", "https://evil.example")],
            rpc("ping", 4, None),
        )
        .await;
        assert_eq!(unauth_origin.status(), StatusCode::FORBIDDEN);
        assert_eq!(error_code(&unauth_origin), FORBIDDEN);
        assert_eq!(unauth_origin.json()["error"]["message"], "origin not allowed");

        // A valid key with a disallowed Origin is rejected before the rate
        // limiter consumes quota.
        let api = api_key_service();
        let origin_rate = create_fixture_key(
            &api,
            seed.org_b,
            seed.carol,
            "origin rate",
            &["tools.read"],
            Some(2),
        )
        .await;
        let origin_rate_token = plaintext(&origin_rate);
        let denied_origin = post_mcp(
            &app,
            Some(&origin_rate_token),
            &[("origin", "https://evil.example")],
            rpc("ping", 5, None),
        )
        .await;
        assert_eq!(denied_origin.status(), StatusCode::FORBIDDEN);
        assert_eq!(error_code(&denied_origin), FORBIDDEN);
        let full_quota = call_with_origin(&app, &origin_rate_token, rpc("ping", 6, None)).await;
        assert_eq!(full_quota.status(), StatusCode::OK);
        assert_eq!(full_quota.header("x-ratelimit-limit"), Some("2"));
        assert_eq!(
            full_quota.header("x-ratelimit-remaining"),
            Some("1"),
            "disallowed origin must not consume rate limit quota"
        );

        let ping = serde_json::to_vec(&rpc("ping", 7, None)).expect("serialize ping");
        let duplicated_origin = raw_http(
            &app,
            raw_mcp_request(
                Some(&seed.a_full),
                &[ALLOWED_ORIGIN.as_bytes(), b"https://evil.example"],
                &ping,
                Some(ping.len()),
                false,
            ),
        )
        .await;
        assert_eq!(duplicated_origin.status, 403);
        let duplicated_json: Value =
            serde_json::from_str(&duplicated_origin.body).expect("duplicate origin body");
        assert_eq!(duplicated_json["error"]["code"], FORBIDDEN);

        let non_ascii_origin = raw_http(
            &app,
            raw_mcp_request(
                Some(&seed.a_full),
                &[b"https://app.example.test\xff\xfe"],
                &ping,
                Some(ping.len()),
                false,
            ),
        )
        .await;
        assert_eq!(non_ascii_origin.status, 403);
        let non_ascii_json: Value =
            serde_json::from_str(&non_ascii_origin.body).expect("non-ascii origin body");
        assert_eq!(non_ascii_json["error"]["code"], FORBIDDEN);

        println!(
            "PROOF 07 disallowed origin and loopback origins (localhost/127.0.0.1/[::1]) -> 403 when not allowlisted; missing Origin -> 200 OK; allowlisted {ALLOWED_ORIGIN} -> 200 OK"
        );
    })
    .await;
}

// ---------------------------------------------------------------------------
// Scenario 8: PostgreSQL rate limiting
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_08_rate_limit_headers_and_429_when_exhausted() {
    let _guard = PG_LOCK.lock().await;
    let Harness { app, .. } = harness();
    let seed = seed_for(&app).await;

    app.scope(async || {
        let first = call_with_origin(&app, &seed.a_rate, rpc("ping", 1, None)).await;
        assert_eq!(first.status(), StatusCode::OK);
        assert_eq!(first.header("x-ratelimit-limit"), Some("2"));
        assert_eq!(first.header("x-ratelimit-remaining"), Some("1"));
        let reset = first.header("x-ratelimit-reset").expect("reset header");
        assert!(reset.parse::<u64>().expect("epoch reset") > 0);
        assert!(first.header("retry-after").is_none());

        let second = call_with_origin(&app, &seed.a_rate, rpc("ping", 2, None)).await;
        assert_eq!(second.status(), StatusCode::OK);
        assert_eq!(second.header("x-ratelimit-limit"), Some("2"));
        assert_eq!(second.header("x-ratelimit-remaining"), Some("0"));

        let exhausted = call_with_origin(&app, &seed.a_rate, rpc("ping", 3, None)).await;
        assert_eq!(exhausted.status(), StatusCode::TOO_MANY_REQUESTS);
        assert_eq!(exhausted.header("x-ratelimit-limit"), Some("2"));
        assert_eq!(exhausted.header("x-ratelimit-remaining"), Some("0"));
        assert!(exhausted.header("x-ratelimit-reset").is_some());
        let retry_after = exhausted.header("retry-after").expect("retry-after header");
        assert!(retry_after.parse::<u64>().expect("numeric retry") >= 1);
        assert_eq!(exhausted.json()["error"], "rate limit exceeded");

        // A different key in the same account is unaffected.
        let other = call_with_origin(&app, &seed.a_read, rpc("ping", 4, None)).await;
        assert_eq!(other.status(), StatusCode::OK);

        println!(
            "PROOF 08 POST /mcp with a 2/min key -> 200 with X-RateLimit-Limit=2, X-RateLimit-Remaining=1 then 0 and X-RateLimit-Reset; third call -> 429 with Retry-After={retry_after} while another key still gets 200"
        );
    })
    .await;
}

// ---------------------------------------------------------------------------
// Scenario 9: method and body-size guards
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_09_method_and_size_guards() {
    let _guard = PG_LOCK.lock().await;
    let Harness { app, .. } = harness();
    let seed = seed_for(&app).await;

    app.scope(async || {
        for method in ["get", "delete"] {
            let response = if method == "get" {
                app.get("/mcp")
                    .header("authorization", format!("Bearer {}", seed.a_full))
                    .await
            } else {
                app.delete("/mcp")
                    .header("authorization", format!("Bearer {}", seed.a_full))
                    .await
            };
            assert_eq!(
                response.status(),
                StatusCode::METHOD_NOT_ALLOWED,
                "{method} must be rejected"
            );
            assert_eq!(response.header("allow"), Some("POST"));
            assert_eq!(error_code(&response), INVALID_REQUEST);
        }

        let oversized = json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "ping",
            "params": { "pad": "j".repeat(1_100_000) },
        });
        let response = post_mcp(
            &app,
            Some(&seed.a_full),
            &[
                ("origin", ALLOWED_ORIGIN),
                ("content-type", "application/json"),
            ],
            oversized,
        )
        .await;
        assert_eq!(response.status(), StatusCode::PAYLOAD_TOO_LARGE);
        assert_eq!(error_code(&response), INVALID_REQUEST);
        assert_eq!(
            response.json()["error"]["message"],
            "request body is too large"
        );

        // Oversized Content-Length is rejected before any body read.
        let declared_oversized = app
            .post("/mcp")
            .header("authorization", format!("Bearer {}", seed.a_full))
            .header("origin", ALLOWED_ORIGIN)
            .header("content-length", "2000000")
            .json(rpc("ping", 2, None))
            .await;
        assert_eq!(declared_oversized.status(), StatusCode::PAYLOAD_TOO_LARGE);
        assert_eq!(error_code(&declared_oversized), INVALID_REQUEST);
        assert_eq!(
            declared_oversized.json()["error"]["message"],
            "request body is too large"
        );

        // Oversized streaming body without Content-Length (chunked transfer).
        let streaming_body = serde_json::to_vec(&json!({
            "jsonrpc": "2.0",
            "id": 3,
            "method": "ping",
            "params": { "pad": "s".repeat(1_100_000) },
        }))
        .expect("serialize streaming body");
        let streamed = raw_http(
            &app,
            raw_mcp_request(
                Some(&seed.a_full),
                &[ALLOWED_ORIGIN.as_bytes()],
                &streaming_body,
                None,
                true,
            ),
        )
        .await;
        assert_eq!(streamed.status, 413);
        assert!(
            streamed.body.contains(&format!("\"code\":{INVALID_REQUEST}")),
            "expected -32600 error body, got: {}",
            streamed.body
        );

        println!(
            "PROOF 09 GET /mcp and DELETE /mcp -> 405 Method Not Allowed with Allow: POST; a 1.1 MB body (declared Content-Length or chunked stream) -> 413 Payload Too Large (-32600)"
        );
    })
    .await;
}

// ---------------------------------------------------------------------------
// Scenario 10: full protocol happy paths and redacted audit
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_10_protocol_happy_paths_and_redacted_audit() {
    let _guard = PG_LOCK.lock().await;
    let Harness { app, audit } = harness();
    let seed = seed_for(&app).await;

    app.scope(async || {
        // initialize: negotiation and fallback.
        let negotiated = call_with_origin(
            &app,
            &seed.a_full,
            rpc(
                "initialize",
                1,
                Some(json!({ "protocolVersion": "2025-03-26" })),
            ),
        )
        .await;
        assert_eq!(negotiated.status(), StatusCode::OK);
        let result = result_of(&negotiated);
        assert_eq!(result["protocolVersion"], "2025-03-26");
        assert_eq!(result["capabilities"]["tools"], json!({}));
        assert_eq!(result["capabilities"]["resources"], json!({}));
        assert_eq!(result["serverInfo"]["name"], "laravel-rust-kit-mcp");

        let fallback = call_with_origin(
            &app,
            &seed.a_full,
            rpc(
                "initialize",
                2,
                Some(json!({ "protocolVersion": "1999-01-01" })),
            ),
        )
        .await;
        assert_eq!(fallback.status(), StatusCode::OK);
        assert_eq!(
            result_of(&fallback)["protocolVersion"],
            DEFAULT_PROTOCOL_VERSION
        );

        // ping.
        let ping = call_with_origin(&app, &seed.a_full, rpc("ping", 3, None)).await;
        assert_eq!(ping.status(), StatusCode::OK);
        assert_eq!(result_of(&ping), json!({}));

        // notifications/initialized is acknowledged without a body.
        let notification = call_with_origin(
            &app,
            &seed.a_full,
            json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
        )
        .await;
        assert_eq!(notification.status(), StatusCode::ACCEPTED);
        assert!(notification.bytes().is_empty());

        // tools/list advertises every tool whose scope is held and whose
        // entitlement is granted; `kit.gated` is filtered out.
        let tools = tools_list(&app, &seed.a_full).await;
        assert_eq!(
            tools,
            vec![
                "kit.tenant_api_keys".to_owned(),
                "kit.echo".to_owned(),
                "kit.privileged".to_owned()
            ],
            "{tools:?}"
        );

        // tools/call with valid arguments.
        let call = call_with_origin(
            &app,
            &seed.a_full,
            tool_call("kit.echo", &json!({ "query": "secret-hunter-42" })),
        )
        .await;
        assert_eq!(call.status(), StatusCode::OK);
        let result = result_of(&call);
        assert_eq!(result["isError"], false);
        assert_eq!(result["content"][0]["type"], "text");
        assert_eq!(result["content"][0]["text"], "echo:secret-hunter-42");
        assert_eq!(result["content"][1]["data"]["length"], 16);

        let called = audit.event("mcp.tool.called");
        assert_eq!(called.target_type.as_deref(), Some("mcp_tool"));
        assert_eq!(called.target_id.as_deref(), Some("kit.echo"));
        assert_eq!(called.account_id, Some(seed.org_a));
        assert_eq!(called.metadata["tool"], "kit.echo");
        assert_eq!(called.metadata["isError"], false);
        assert!(called.metadata["durationMs"].is_u64());
        assert!(called.metadata["keyId"].is_string());
        let rendered = called.metadata.to_string();
        assert!(
            !rendered.contains("secret-hunter-42"),
            "audit leaked raw tool arguments: {rendered}"
        );
        assert!(
            !rendered.to_lowercase().contains("hash"),
            "audit leaked key hash material: {rendered}"
        );
        assert!(
            !rendered.contains(seed.a_full.as_str()),
            "audit leaked the bearer secret: {rendered}"
        );
        assert!(
            !rendered.contains("Bearer"),
            "audit leaked an authorization header: {rendered}"
        );

        // Invalid schema arguments are rejected before the tool runs.
        let invalid = call_with_origin(
            &app,
            &seed.a_full,
            tool_call("kit.echo", &json!({ "query": 7 })),
        )
        .await;
        assert_eq!(invalid.status(), StatusCode::BAD_REQUEST);
        assert_eq!(error_code(&invalid), INVALID_PARAMS);
        let failed = audit.event("mcp.tool.failed");
        assert_eq!(failed.metadata["reason"], "invalid_arguments");

        // resources/list and resources/read.
        let resources = resources_list(&app, &seed.a_full).await;
        assert_eq!(resources, vec!["kit://tenant/summary".to_owned()]);

        let read = call_with_origin(
            &app,
            &seed.a_full,
            rpc(
                "resources/read",
                5,
                Some(json!({ "uri": "kit://tenant/summary" })),
            ),
        )
        .await;
        assert_eq!(read.status(), StatusCode::OK);
        let result = result_of(&read);
        assert_eq!(result["contents"][0]["uri"], "kit://tenant/summary");
        assert_eq!(
            result["contents"][0]["json"]["accountId"],
            seed.org_a.to_string()
        );
        assert_eq!(
            result["contents"][0]["json"]["activeApiKeys"],
            seed.a_key_ids.len() - 1
        );
        let resource_event = audit.event("mcp.resource.read");
        assert_eq!(resource_event.target_type.as_deref(), Some("mcp_resource"));
        assert_eq!(resource_event.target_id.as_deref(), Some("kit://tenant/summary"));

        println!(
            "PROOF 10 initialize negotiated 2025-03-26 and fell back to {DEFAULT_PROTOCOL_VERSION}; ping 200; notifications/initialized 202 Accepted with empty body; tools/list {tools:?}; tools/call 200 with mcp.tool.called audit carrying no raw args, hash, or bearer; invalid args -32602; resources/read 200 with mcp.resource.read audit"
        );
    })
    .await;
}
