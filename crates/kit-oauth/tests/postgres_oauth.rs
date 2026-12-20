//! Real PostgreSQL 17 + Axum mock OAuth server integration suite for
//! `crates/kit-oauth`.
//!
//! Run with:
//! `KIT_PG_PORT=55453 cargo test -p kit-oauth -- --test-threads=1`
//!
//! Requires a PostgreSQL 17 instance at `127.0.0.1:$KIT_PG_PORT` (default
//! `55453`) with the database `kit_oauth_test` and the cluster roles
//! `migrator_admin` / `app_user` already created. The suite resets the
//! `public` schema itself, so it never depends on leftover state.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::Json as AxumJson;
use axum::Router;
use axum::body::to_bytes;
use axum::extract::{Request as AxumRequest, State};
use axum::http::StatusCode as AxumStatus;
use axum::response::{IntoResponse as _, Response as AxumResponse};
use axum::routing::{get, post};
use kit_core::extensions::{AuditRegistry, PrivacyHook, PrivacySubject};
use kit_core::inertia::InertiaPage;
use kit_core::provider::{KitCoreBootState, KitCoreServiceProvider};
use kit_core::tenancy::{
    AccountId, AccountKind, AccountRole, ActorContext, TenantContext, UserId, with_tenant_tx,
};
use laravel::Application;
use laravel::config::Env;
use laravel::config::database::ConnectionConfig;
use laravel::db;
use laravel::foundation::{Providers, ServiceProvider};
use laravel::http::{Middleware, Next, Request, Response, StatusCode};
use laravel::testing::{MakesConsoleRequests, MakesHttpRequests};
use serde_json::{Value, json};
use tokio::net::TcpListener;
use tokio::sync::{Mutex as AsyncMutex, OnceCell, mpsc};
use uuid::Uuid;

use kit_oauth::adapter::{StandardOAuth2Config, StandardOAuth2Provider};
use kit_oauth::crypto::{EnvelopePurpose, OAuthTokenKeyring, SecretString, TokenEnvelopeAad};
use kit_oauth::dto::{ConnectionsSettingsPageProps, OAuthConnectionDto, OAuthConnectionStatusDto};
use kit_oauth::error::{OAuthError, OAuthProviderError};
use kit_oauth::hooks::{OAuthAuditHook, OAuthPrivacyHook};
use kit_oauth::provider::{
    DEFAULT_ROUTE_PREFIX, OAuthConfig, OAuthServiceProvider, PERMISSION_MANAGE, PERMISSION_READ,
};
use kit_oauth::service::{AUDIT_CONNECTED, AUDIT_REFRESH_FAILED, AUDIT_REVOKED};
use kit_oauth::{
    FakeOAuthProvider, OAuthConnectionProvider, OAuthConnectionService, OAuthProviderRegistry,
    register_web_routes,
};

// ---------------------------------------------------------------------------
// Database URLs and shared bootstrap
// ---------------------------------------------------------------------------

const DATABASE: &str = "kit_oauth_test";

fn pg_port() -> String {
    std::env::var("KIT_PG_PORT").unwrap_or_else(|_| "55453".to_owned())
}

fn super_db_url() -> String {
    format!(
        "postgres://postgres:postgres@127.0.0.1:{}/{DATABASE}",
        pg_port()
    )
}

fn admin_db_url() -> String {
    format!(
        "postgres://migrator_admin:migrator_pass@127.0.0.1:{}/{DATABASE}",
        pg_port()
    )
}

fn app_db_url() -> String {
    format!(
        "postgres://app_user:app_pass@127.0.0.1:{}/{DATABASE}",
        pg_port()
    )
}

static PG_LOCK: AsyncMutex<()> = AsyncMutex::const_new(());
static READY: OnceCell<()> = OnceCell::const_new();

const REDIRECT_URI: &str = "https://app.example.test/oauth/connections/github/callback";

// ---------------------------------------------------------------------------
// Axum mock OAuth 2.0 provider
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
struct MockCode {
    challenge: Option<String>,
    redirect_uri: String,
    scope: Vec<String>,
    provider_account_id: String,
    provider_account_label: String,
}

#[derive(Clone, Debug)]
struct MockRefresh {
    scope: Vec<String>,
    provider_account_id: String,
    provider_account_label: String,
    revoked: bool,
}

#[derive(Clone, Debug)]
struct MockCall {
    method: String,
    path: String,
    content_type: Option<String>,
    form: BTreeMap<String, String>,
    authorization: Option<String>,
}

#[derive(Clone, Default)]
struct MockOAuthState {
    codes: Arc<Mutex<HashMap<String, MockCode>>>,
    refresh: Arc<Mutex<HashMap<String, MockRefresh>>>,
    calls: Arc<Mutex<Vec<MockCall>>>,
    counter: Arc<Mutex<u64>>,
    client_id: Arc<Mutex<String>>,
    client_secret: Arc<Mutex<String>>,
    reject_pkce: Arc<Mutex<bool>>,
}

struct MockOAuthServer {
    base_url: String,
    state: MockOAuthState,
    shutdown: Option<mpsc::Sender<()>>,
    task: Option<tokio::task::JoinHandle<()>>,
}

impl MockOAuthServer {
    async fn start() -> Self {
        let listener = TcpListener::bind(("127.0.0.1", 0))
            .await
            .expect("bind mock oauth listener");
        let addr = listener.local_addr().expect("mock oauth local addr");
        let state = MockOAuthState {
            client_id: Arc::new(Mutex::new("kit-oauth-client".to_owned())),
            client_secret: Arc::new(Mutex::new("kit-oauth-client-secret".to_owned())),
            ..MockOAuthState::default()
        };
        let app = Router::new()
            .route("/oauth/token", post(token_handler))
            .route("/oauth/revoke", post(revoke_handler))
            .route("/oauth/userinfo", get(userinfo_handler))
            .with_state(state.clone());
        let (tx, mut rx) = mpsc::channel::<()>(1);
        let task = tokio::spawn(async move {
            let _ = axum::serve(listener, app)
                .with_graceful_shutdown(async move {
                    let _ = rx.recv().await;
                })
                .await;
        });
        Self {
            base_url: format!("http://{addr}"),
            state,
            shutdown: Some(tx),
            task: Some(task),
        }
    }

    fn base_url(&self) -> &str {
        &self.base_url
    }

    fn register_code(&self, code: &str, challenge: Option<String>, scope: &[&str]) {
        self.state.codes.lock().expect("mock codes").insert(
            code.to_owned(),
            MockCode {
                challenge,
                redirect_uri: REDIRECT_URI.to_owned(),
                scope: scope.iter().map(|scope| (*scope).to_owned()).collect(),
                provider_account_id: "mock-octo-42".to_owned(),
                provider_account_label: "Mock Octo".to_owned(),
            },
        );
    }

    fn calls(&self) -> Vec<MockCall> {
        self.state.calls.lock().expect("mock calls").clone()
    }

    fn refresh_tokens(&self) -> Vec<String> {
        self.state
            .refresh
            .lock()
            .expect("mock refresh")
            .keys()
            .cloned()
            .collect()
    }

    fn revoked(&self) -> Vec<String> {
        self.state
            .refresh
            .lock()
            .expect("mock refresh")
            .iter()
            .filter(|(_, grant)| grant.revoked)
            .map(|(token, _)| token.clone())
            .collect()
    }

    async fn stop(mut self) {
        if let Some(tx) = self.shutdown.take() {
            let _ = tx.send(()).await;
        }
        if let Some(task) = self.task.take() {
            let _ = task.await;
        }
    }
}

async fn form_body(request: AxumRequest) -> BTreeMap<String, String> {
    let (_parts, body) = request.into_parts();
    let bytes = to_bytes(body, 1 << 20).await.unwrap_or_default();
    let text = String::from_utf8_lossy(&bytes).into_owned();
    let mut form = BTreeMap::new();
    for (key, value) in url::form_urlencoded::parse(text.as_bytes()) {
        form.insert(key.into_owned(), value.into_owned());
    }
    form
}

async fn token_handler(State(state): State<MockOAuthState>, request: AxumRequest) -> AxumResponse {
    let content_type = request
        .headers()
        .get(axum::http::header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned);
    let form = form_body(request).await;
    state.calls.lock().expect("mock calls").push(MockCall {
        method: "POST".to_owned(),
        path: "/oauth/token".to_owned(),
        content_type,
        form: form.clone(),
        authorization: None,
    });

    let expected_id = state.client_id.lock().expect("client id").clone();
    let expected_secret = state.client_secret.lock().expect("client secret").clone();
    if form.get("client_id") != Some(&expected_id)
        || form.get("client_secret") != Some(&expected_secret)
    {
        return json_error(AxumStatus::UNAUTHORIZED, "invalid_client");
    }

    match form.get("grant_type").map(String::as_str) {
        Some("authorization_code") => {
            let Some(code) = form.get("code") else {
                return json_error(AxumStatus::BAD_REQUEST, "invalid_request");
            };
            let Some(entry) = state.codes.lock().expect("mock codes").remove(code) else {
                return json_error(AxumStatus::BAD_REQUEST, "invalid_grant");
            };
            if form.get("redirect_uri") != Some(&entry.redirect_uri) {
                return json_error(AxumStatus::BAD_REQUEST, "invalid_grant");
            }
            let reject_pkce = *state.reject_pkce.lock().expect("reject pkce");
            if let Some(challenge) = entry.challenge.as_deref() {
                let Some(verifier) = form.get("code_verifier") else {
                    return json_error(AxumStatus::BAD_REQUEST, "invalid_request");
                };
                if reject_pkce || !kit_oauth::verify_pkce_s256(verifier, challenge) {
                    return json_error(AxumStatus::BAD_REQUEST, "invalid_grant");
                }
            }
            issue_tokens(
                &state,
                &entry.scope,
                &entry.provider_account_id,
                &entry.provider_account_label,
                true,
            )
        }
        Some("refresh_token") => {
            let Some(token) = form.get("refresh_token") else {
                return json_error(AxumStatus::BAD_REQUEST, "invalid_request");
            };
            let grant = state.refresh.lock().expect("mock refresh").remove(token);
            let Some(grant) = grant.filter(|grant| !grant.revoked) else {
                return json_error(AxumStatus::BAD_REQUEST, "invalid_grant");
            };
            issue_tokens(
                &state,
                &grant.scope,
                &grant.provider_account_id,
                &grant.provider_account_label,
                true,
            )
        }
        _ => json_error(AxumStatus::BAD_REQUEST, "unsupported_grant_type"),
    }
}

fn issue_tokens(
    state: &MockOAuthState,
    scope: &[String],
    provider_account_id: &str,
    provider_account_label: &str,
    with_id_token: bool,
) -> AxumResponse {
    let mut counter = state.counter.lock().expect("counter");
    *counter += 1;
    let serial = *counter;
    drop(counter);
    let access = format!("mock-access-{serial}");
    let refresh = format!("mock-refresh-{serial}");
    state.refresh.lock().expect("mock refresh").insert(
        refresh.clone(),
        MockRefresh {
            scope: scope.to_vec(),
            provider_account_id: provider_account_id.to_owned(),
            provider_account_label: provider_account_label.to_owned(),
            revoked: false,
        },
    );
    let mut body = json!({
        "access_token": access,
        "token_type": "Bearer",
        "expires_in": 3600,
        "refresh_token": refresh,
        "scope": scope.join(" "),
    });
    if with_id_token {
        body["id_token"] = json!(format!("mock-id-{serial}"));
    }
    (AxumStatus::OK, AxumJson(body)).into_response()
}

async fn revoke_handler(State(state): State<MockOAuthState>, request: AxumRequest) -> AxumResponse {
    let form = form_body(request).await;
    state.calls.lock().expect("mock calls").push(MockCall {
        method: "POST".to_owned(),
        path: "/oauth/revoke".to_owned(),
        content_type: None,
        form: form.clone(),
        authorization: None,
    });
    let Some(token) = form.get("token") else {
        return json_error(AxumStatus::BAD_REQUEST, "invalid_request");
    };
    if let Some(grant) = state.refresh.lock().expect("mock refresh").get_mut(token) {
        grant.revoked = true;
    }
    (AxumStatus::OK, AxumJson(json!({ "revoked": true }))).into_response()
}

async fn userinfo_handler(
    State(state): State<MockOAuthState>,
    request: AxumRequest,
) -> AxumResponse {
    let authorization = request
        .headers()
        .get(axum::http::header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned);
    state.calls.lock().expect("mock calls").push(MockCall {
        method: "GET".to_owned(),
        path: "/oauth/userinfo".to_owned(),
        content_type: None,
        form: BTreeMap::new(),
        authorization: authorization.clone(),
    });
    match authorization.as_deref() {
        Some(value) if value.starts_with("Bearer mock-access-") => (
            AxumStatus::OK,
            AxumJson(json!({ "sub": "mock-octo-42", "name": "Mock Octo" })),
        )
            .into_response(),
        _ => json_error(AxumStatus::UNAUTHORIZED, "invalid_token"),
    }
}

fn json_error(status: AxumStatus, code: &str) -> AxumResponse {
    (status, AxumJson(json!({ "error": code }))).into_response()
}

// ---------------------------------------------------------------------------
// Application bootstrap
// ---------------------------------------------------------------------------

fn test_app() -> Application {
    Application::configure()
        .replace_env(Env::default())
        .with_config(|config, _| {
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
        .with_providers(|providers| {
            providers.add(OAuthServiceProvider);
            providers.add(KitCoreServiceProvider);
        })
        .create()
}

/// Test seam that binds the already-built [`OAuthConnectionService`] and mounts
/// the production route table behind a context middleware.
struct HttpTestProvider {
    service: Mutex<Option<OAuthConnectionService>>,
}

impl ServiceProvider for HttpTestProvider {
    fn register(&self, app: &mut laravel::container::Registrar) {
        if let Some(service) = self
            .service
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take()
        {
            app.instance(service);
        }
    }
}

/// Minimal Inertia root view, as a host application provides.
struct HandleInertiaRequests;

impl laravel::inertia::Middleware for HandleInertiaRequests {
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

/// Inserts [`ActorContext`] and [`TenantContext`] from request headers, the way
/// the real auth and tenancy middleware would.
struct TestContext;

impl Middleware for TestContext {
    async fn handle(&self, mut request: Request, next: Next) -> laravel::Result<Response> {
        let user = request
            .header("x-test-user")
            .and_then(|raw| Uuid::parse_str(raw.trim()).ok())
            .map(UserId::from_uuid);
        let account = request
            .header("x-test-account")
            .and_then(|raw| Uuid::parse_str(raw.trim()).ok())
            .map(AccountId::from_uuid);
        // `x-test-actor-account` lets a test select a *different* active account
        // for the actor than the tenant middleware resolved.
        let actor_account = request
            .header("x-test-actor-account")
            .and_then(|raw| Uuid::parse_str(raw.trim()).ok())
            .map(AccountId::from_uuid)
            .or(account);
        let perms: Vec<String> = request
            .header("x-test-perms")
            .map(|raw| {
                raw.split(',')
                    .map(str::trim)
                    .filter(|p| !p.is_empty())
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default();
        if let Some(user) = user {
            let mut actor = ActorContext::authenticated(user, "Ada", "ada@example.test")
                .with_permissions(perms);
            if let Some(actor_account) = actor_account {
                actor = actor.with_active_account(
                    actor_account,
                    AccountKind::Personal,
                    AccountRole::Owner,
                );
            }
            request.extensions_mut().insert(actor);
        }
        if let (Some(account), Some(user)) = (account, user) {
            request.extensions_mut().insert(TenantContext {
                account_id: account,
                user_id: user,
                role: AccountRole::Owner,
            });
        }
        Ok(next.run(request).await)
    }
}

fn http_app(service: OAuthConnectionService) -> Application {
    Application::configure()
        .replace_env(Env::default())
        .with_config(|config, _| {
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
        .with_routing(|routing, _| {
            routing.routes(|routes| {
                routes
                    .middleware((
                        TestContext,
                        laravel::inertia::middleware(HandleInertiaRequests),
                    ))
                    .group(register_web_routes);
            });
        })
        .with_providers(move |providers: &mut Providers| {
            providers.add(OAuthServiceProvider);
            providers.add(KitCoreServiceProvider);
            providers.add(HttpTestProvider {
                service: Mutex::new(Some(service)),
            });
        })
        .create()
}

fn oauth_config() -> OAuthConfig {
    // The redirect allowlist is fail-closed, so every test configures the exact
    // origin of the redirect URI it authorizes.
    OAuthConfig {
        allowed_redirect_origins: vec!["https://app.example.test".to_owned()],
        ..OAuthConfig::default()
    }
}

fn keyring(active: &str, key: [u8; 32], previous: &[(&str, [u8; 32])]) -> OAuthTokenKeyring {
    let mut keyring = OAuthTokenKeyring::new(active, key).expect("keyring");
    for (id, material) in previous {
        keyring = keyring
            .with_previous_key(*id, *material)
            .expect("previous keyring");
    }
    keyring
}

// ---------------------------------------------------------------------------
// Shared bootstrap and helpers
// ---------------------------------------------------------------------------

async fn prepare_database() -> laravel::Result<()> {
    let su = db::connection("superuser")?;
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

    // Stand-ins for the host tenancy schema, so the conditional foreign-key
    // branches of the RLS migration are exercised.
    let admin = db::connection("admin")?;
    admin
        .query("CREATE TABLE accounts (id UUID PRIMARY KEY)")
        .statement()
        .await?;
    admin
        .query("CREATE TABLE users (id UUID PRIMARY KEY)")
        .statement()
        .await?;
    Ok(())
}

async fn ensure_ready(app: &Application) {
    READY
        .get_or_init(|| async {
            app.scope(async || {
                prepare_database().await.expect("prepare schema and roles");
            })
            .await;
            let result = app.command("migrate --database admin --force").await;
            result.assert_successful();
        })
        .await;
}

fn sqlstate(error: &laravel::Error) -> Option<String> {
    error
        .downcast_ref::<db::DatabaseError>()?
        .as_server_error()?
        .code
        .clone()
}

async fn seed_identity(user: UserId, account: AccountId) -> laravel::Result<()> {
    let admin = db::connection("admin")?;
    let user_uuid = user.as_uuid();
    let account_uuid = account.as_uuid();
    db::query!(
        admin,
        "INSERT INTO users (id) VALUES ({user_uuid}) ON CONFLICT (id) DO NOTHING"
    )
    .statement()
    .await?;
    db::query!(
        admin,
        "INSERT INTO accounts (id) VALUES ({account_uuid}) ON CONFLICT (id) DO NOTHING"
    )
    .statement()
    .await?;
    Ok(())
}

fn scopes_list(scopes: &[&str]) -> Vec<String> {
    scopes.iter().map(|scope| (*scope).to_owned()).collect()
}

fn state_and_challenge(url: &str) -> (String, String) {
    let parsed = url::Url::parse(url).expect("authorization url");
    let pairs: HashMap<String, String> = parsed.query_pairs().into_owned().collect();
    assert_eq!(
        pairs.get("code_challenge_method").map(String::as_str),
        Some("S256")
    );
    (
        pairs.get("state").cloned().expect("state"),
        pairs.get("code_challenge").cloned().expect("challenge"),
    )
}

#[derive(Debug, db::FromRow)]
struct RawTokenRow {
    key_id: String,
    status: String,
    access_token_encrypted: Option<Vec<u8>>,
    refresh_token_encrypted: Option<Vec<u8>>,
    id_token_encrypted: Option<Vec<u8>>,
    provider_account_label: Option<String>,
    metadata: Value,
}

async fn raw_token_row(account: AccountId, connection_id: Uuid) -> laravel::Result<RawTokenRow> {
    with_tenant_tx(account, async move |tx| {
        let account_uuid = account.as_uuid();
        let rows = db::query!(
            tx,
            "SELECT key_id, status, access_token_encrypted, refresh_token_encrypted,
                    id_token_encrypted, provider_account_label, metadata
             FROM oauth_connections
             WHERE id = {connection_id} AND account_id = {account_uuid}"
        )
        .select_as::<RawTokenRow>()
        .await?;
        Ok(rows.into_iter().next().expect("connection row"))
    })
    .await
}

async fn connect_with_fake(
    service: &OAuthConnectionService,
    fake: &FakeOAuthProvider,
    account: AccountId,
    user: UserId,
    scopes: &[&str],
    provider_account_id: &str,
) -> OAuthConnectionDto {
    let requested = scopes_list(scopes);
    let start = service
        .start_authorization(
            account,
            user,
            "fake",
            REDIRECT_URI,
            Some("/settings/connections"),
            Some(&requested),
        )
        .await
        .expect("start authorization");
    let (state, challenge) = state_and_challenge(&start.authorization_url);
    let code = fake.issue_code_with(Some(provider_account_id), Some(&challenge), &requested);
    service
        .complete_callback(account, user, "fake", &state, &SecretString::new(code))
        .await
        .expect("complete callback")
}

// ---------------------------------------------------------------------------
// Scenario 1: boot, migrations, conditional foreign keys, RLS metadata
// ---------------------------------------------------------------------------

#[derive(Debug, db::FromRow)]
struct RlsRow {
    relname: String,
    relrowsecurity: bool,
    relforcerowsecurity: bool,
}

#[derive(Debug, db::FromRow)]
struct ConstraintRow {
    conname: String,
}

#[tokio::test]
async fn scenario_01_boot_migrations_and_rls_metadata() {
    let _guard = PG_LOCK.lock().await;
    let app = test_app();
    app.boot().await.expect("oauth provider boots");

    let boot_state = app.resolve::<KitCoreBootState>().await;
    assert_eq!(boot_state.count(), 1);

    ensure_ready(&app).await;

    app.scope(async || {
        let admin = db::connection("admin").expect("admin connection");

        let tables = admin
            .query(
                "SELECT count(*) FROM pg_tables
                 WHERE schemaname = 'public' AND tablename IN ('oauth_connections','oauth_states')",
            )
            .scalar::<i64>()
            .await
            .expect("count oauth tables")
            .unwrap_or(0);
        assert_eq!(tables, 2);

        let rls = admin
            .query(
                "SELECT c.relname, c.relrowsecurity, c.relforcerowsecurity
                 FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace
                 WHERE n.nspname = 'public'
                   AND c.relname IN ('oauth_connections','oauth_states')
                 ORDER BY c.relname",
            )
            .select_as::<RlsRow>()
            .await
            .expect("rls metadata");
        assert_eq!(rls.len(), 2);
        for row in &rls {
            assert!(row.relrowsecurity, "{} must ENABLE RLS", row.relname);
            assert!(row.relforcerowsecurity, "{} must FORCE RLS", row.relname);
        }

        let constraints = admin
            .query(
                "SELECT conname FROM pg_constraint
                 WHERE conname IN (
                     'fk_oauth_connections_account_id',
                     'fk_oauth_states_account_id',
                     'fk_oauth_connections_connected_by_user_id',
                     'fk_oauth_states_user_id'
                 ) ORDER BY conname",
            )
            .select_as::<ConstraintRow>()
            .await
            .expect("fk metadata");
        let names: Vec<String> = constraints.into_iter().map(|row| row.conname).collect();
        assert_eq!(
            names,
            vec![
                "fk_oauth_connections_account_id".to_owned(),
                "fk_oauth_connections_connected_by_user_id".to_owned(),
                "fk_oauth_states_account_id".to_owned(),
                "fk_oauth_states_user_id".to_owned(),
            ]
        );

        let indexes = admin
            .query(
                "SELECT count(*) FROM pg_indexes
                 WHERE schemaname = 'public' AND indexname IN (
                     'idx_oauth_connections_account_provider',
                     'idx_oauth_connections_account_key_id',
                     'idx_oauth_states_account_expires',
                     'oauth_states_state_hash_key'
                 )",
            )
            .scalar::<i64>()
            .await
            .expect("index metadata")
            .unwrap_or(0);
        assert_eq!(indexes, 4);
    })
    .await;
}

// ---------------------------------------------------------------------------
// Scenario 2: full FakeOAuthProvider lifecycle
// ---------------------------------------------------------------------------

#[tokio::test]
async fn scenario_02_fake_provider_lifecycle() {
    let _guard = PG_LOCK.lock().await;
    let app = test_app();
    ensure_ready(&app).await;

    let fake = FakeOAuthProvider::new("fake");
    let mut registry = OAuthProviderRegistry::new();
    registry.register(Arc::new(fake.clone()));
    let hook = Arc::new(OAuthAuditHook::new());
    let mut audit = AuditRegistry::default();
    audit.register(hook.clone());
    let keyring = Arc::new(keyring("k1", [0x11; 32], &[]));
    let service =
        OAuthConnectionService::new(registry, keyring, oauth_config()).with_audit(Arc::new(audit));

    let account = AccountId::new();
    let user = UserId::new();

    app.scope(async || {
        seed_identity(user, account).await.expect("seed identity");

        let connected =
            connect_with_fake(&service, &fake, account, user, &["read"], "account-1").await;
        assert_eq!(connected.provider, "fake");
        assert_eq!(connected.status, OAuthConnectionStatusDto::Active);
        assert_eq!(connected.scopes, vec!["read".to_owned()]);
        assert!(connected.has_access_token);
        assert!(connected.has_refresh_token);
        assert!(connected.has_id_token);
        assert_eq!(
            connected.connected_by_user_id.as_deref(),
            Some(user.as_uuid().to_string()).as_deref()
        );

        let tokens = service
            .get_decrypted_tokens(account, Uuid::parse_str(&connected.id).expect("uuid"))
            .await
            .expect("decrypted tokens");
        assert!(
            tokens
                .access_token
                .expose_secret()
                .starts_with("fake-access-fake-")
        );
        assert!(tokens.refresh_token.is_some());
        assert!(tokens.access_token_expires_at.is_some());
        assert_eq!(tokens.key_id, "k1");
        let debug = format!("{tokens:?}");
        assert!(!debug.contains(tokens.access_token.expose_secret()));
        assert!(debug.contains("[redacted]"));

        // Reconnect with the same provider account must reuse the row id so the
        // stored envelopes keep matching their AAD.
        let reconnected =
            connect_with_fake(&service, &fake, account, user, &["read"], "account-1").await;
        assert_eq!(reconnected.id, connected.id);
        let count = with_tenant_tx(account, async move |tx| {
            let account_uuid = account.as_uuid();
            Ok(db::query!(
                tx,
                "SELECT count(*) FROM oauth_connections WHERE account_id = {account_uuid}"
            )
            .scalar::<i64>()
            .await?
            .unwrap_or(0))
        })
        .await
        .expect("count connections");
        assert_eq!(count, 1);
        service
            .get_decrypted_tokens(account, Uuid::parse_str(&reconnected.id).expect("uuid"))
            .await
            .expect("AAD still matches after reconnect");

        // Scope upgrade merges existing scopes into the authorization request.
        let upgrade = service
            .start_scope_upgrade(
                account,
                user,
                Uuid::parse_str(&connected.id).expect("uuid"),
                &["write".to_owned()],
                REDIRECT_URI,
                None,
            )
            .await
            .expect("scope upgrade start");
        let parsed = url::Url::parse(&upgrade.authorization_url).expect("upgrade url");
        let scope_param = parsed
            .query_pairs()
            .find(|(key, _)| key == "scope")
            .map(|(_, value)| value.into_owned())
            .expect("scope param");
        assert_eq!(scope_param, "read write");
        let (state, challenge) = state_and_challenge(&upgrade.authorization_url);
        let code = fake.issue_code_with(
            Some("account-1"),
            Some(&challenge),
            &["read".to_owned(), "write".to_owned()],
        );
        let upgraded = service
            .complete_callback(account, user, "fake", &state, &SecretString::new(code))
            .await
            .expect("scope upgrade callback");
        assert_eq!(upgraded.scopes, vec!["read".to_owned(), "write".to_owned()]);
        assert!(OAuthConnectionService::connection_has_scopes(
            &upgraded,
            &["write".to_owned()]
        ));
        assert!(!OAuthConnectionService::connection_has_scopes(
            &upgraded,
            &["admin".to_owned()]
        ));

        // Refresh rotates the provider refresh token.
        let before = service
            .get_decrypted_tokens(account, Uuid::parse_str(&upgraded.id).expect("uuid"))
            .await
            .expect("tokens before refresh");
        let refreshed = service
            .refresh_connection(account, Uuid::parse_str(&upgraded.id).expect("uuid"))
            .await
            .expect("refresh");
        assert!(refreshed.last_refreshed_at.is_some());
        let after = service
            .get_decrypted_tokens(account, Uuid::parse_str(&upgraded.id).expect("uuid"))
            .await
            .expect("tokens after refresh");
        assert_ne!(
            before.access_token.expose_secret(),
            after.access_token.expose_secret()
        );

        // Transient provider failure keeps the connection active.
        fake.inject_refresh_failure();
        let transient = service
            .refresh_connection(account, Uuid::parse_str(&upgraded.id).expect("uuid"))
            .await;
        assert!(matches!(
            transient,
            Err(OAuthError::Provider(OAuthProviderError::Injected(_)))
        ));
        let still_active = service
            .get_connection(account, Uuid::parse_str(&upgraded.id).expect("uuid"))
            .await
            .expect("connection");
        assert_eq!(still_active.status, OAuthConnectionStatusDto::Active);
        assert!(still_active.last_error_code.is_none());

        // Permanent provider failure marks the connection as errored.
        fake.inject_permanent_refresh_failure();
        let permanent = service
            .refresh_connection(account, Uuid::parse_str(&upgraded.id).expect("uuid"))
            .await;
        assert!(matches!(
            permanent,
            Err(OAuthError::Provider(OAuthProviderError::InvalidGrant))
        ));
        let errored = service
            .get_connection(account, Uuid::parse_str(&upgraded.id).expect("uuid"))
            .await
            .expect("connection");
        assert_eq!(errored.status, OAuthConnectionStatusDto::Error);
        assert_eq!(errored.last_error_code.as_deref(), Some("invalid_grant"));
        fake.clear_failures();

        // Revocation wipes every local token column in the same statement.
        let revoked = service
            .revoke_connection(account, Uuid::parse_str(&upgraded.id).expect("uuid"))
            .await
            .expect("revoke");
        assert!(revoked.remote_revoked);
        assert_eq!(revoked.connection.status, OAuthConnectionStatusDto::Revoked);
        assert!(revoked.connection.revoked_at.is_some());
        assert!(!revoked.connection.has_access_token);
        assert!(!revoked.connection.has_refresh_token);
        assert!(!revoked.connection.has_id_token);
        assert!(
            !fake.revoked_tokens().is_empty(),
            "the fake provider records the revoked refresh token"
        );
        let raw = raw_token_row(account, Uuid::parse_str(&upgraded.id).expect("uuid"))
            .await
            .expect("raw row");
        assert_eq!(raw.status, "revoked");
        assert!(raw.access_token_encrypted.is_none());
        assert!(raw.refresh_token_encrypted.is_none());
        assert!(raw.id_token_encrypted.is_none());

        // Reading decrypted tokens of a revoked connection fails closed.
        let after_revoke = service
            .get_decrypted_tokens(account, Uuid::parse_str(&upgraded.id).expect("uuid"))
            .await;
        assert!(matches!(after_revoke, Err(OAuthError::Revoked)));

        // The CHECK constraint rejects a revoked row that still keeps ciphertext.
        let id = Uuid::parse_str(&upgraded.id).expect("uuid");
        let check = with_tenant_tx(account, async move |tx| {
            db::query!(
                tx,
                "UPDATE oauth_connections SET status = 'revoked', revoked_at = now(),
                    access_token_encrypted = '\\x00'::bytea
                 WHERE id = {id}"
            )
            .statement()
            .await?;
            Ok(())
        })
        .await
        .expect_err("check constraint rejects ciphertext on a revoked row");
        assert_eq!(sqlstate(&check).as_deref(), Some("23514"));

        // Audit trail names every lifecycle action and never carries a token.
        let actions: BTreeSet<String> = hook
            .recorded()
            .into_iter()
            .map(|event| event.action)
            .collect();
        assert!(actions.contains(AUDIT_CONNECTED));
        assert!(actions.contains(AUDIT_REFRESH_FAILED));
        assert!(actions.contains(AUDIT_REVOKED));
        let serialized = serde_json::to_string(&hook.recorded()).expect("audit json");
        assert!(!serialized.contains("fake-access-fake-"));
        assert!(!serialized.contains("fake-refresh-fake-"));
        assert!(!serialized.contains("fake-id-fake-"));

        // Settings page props list the provider with its connection state.
        let props = service
            .settings_page_props(account, true)
            .await
            .expect("props");
        assert!(props.can_manage);
        assert_eq!(props.providers.len(), 1);
        assert_eq!(props.providers[0].provider, "fake");
        assert!(
            !props.providers[0].connected,
            "the only connection is revoked"
        );
        assert_eq!(props.connections.len(), 1);
        assert_eq!(
            ConnectionsSettingsPageProps::COMPONENT,
            "Settings/Connections"
        );
    })
    .await;
}

// ---------------------------------------------------------------------------
// Scenario 3: StandardOAuth2Provider against a real Axum mock server
// ---------------------------------------------------------------------------

#[tokio::test]
async fn scenario_03_standard_provider_against_axum_mock() {
    let _guard = PG_LOCK.lock().await;
    let app = test_app();
    ensure_ready(&app).await;

    let mock = MockOAuthServer::start().await;
    let standard = StandardOAuth2Provider::new(
        StandardOAuth2Config::new(
            "github",
            "GitHub",
            "kit-oauth-client",
            SecretString::new("kit-oauth-client-secret"),
            format!("{}/oauth/authorize", mock.base_url()),
            format!("{}/oauth/token", mock.base_url()),
        )
        .with_default_scopes(vec!["read:user".to_owned()])
        .with_revocation_endpoint(format!("{}/oauth/revoke", mock.base_url()))
        .with_userinfo_endpoint(format!("{}/oauth/userinfo", mock.base_url()))
        .with_timeout(Duration::from_secs(5)),
    )
    .expect("standard provider");
    let debug = format!("{standard:?}");
    assert!(!debug.contains("kit-oauth-client-secret"));
    assert!(debug.contains("[redacted]"));

    let mut registry = OAuthProviderRegistry::new();
    registry.register(Arc::new(standard));
    let service = OAuthConnectionService::new(
        registry,
        Arc::new(keyring("k1", [0x22; 32], &[])),
        oauth_config(),
    );

    let account = AccountId::new();
    let user = UserId::new();

    app.scope(async || {
        seed_identity(user, account).await.expect("seed identity");

        let requested = scopes_list(&["read:user"]);
        let start = service
            .start_authorization(
                account,
                user,
                "github",
                REDIRECT_URI,
                None,
                Some(&requested),
            )
            .await
            .expect("start authorization");
        let (state, challenge) = state_and_challenge(&start.authorization_url);
        let parsed = url::Url::parse(&start.authorization_url).expect("auth url");
        let pairs: HashMap<String, String> = parsed.query_pairs().into_owned().collect();
        assert_eq!(
            pairs.get("client_id").map(String::as_str),
            Some("kit-oauth-client")
        );
        assert_eq!(
            pairs.get("redirect_uri").map(String::as_str),
            Some(REDIRECT_URI)
        );

        mock.register_code("mock-code-1", Some(challenge), &["read:user"]);
        let connected = service
            .complete_callback(
                account,
                user,
                "github",
                &state,
                &SecretString::new("mock-code-1"),
            )
            .await
            .expect("callback against the mock server");
        assert_eq!(connected.provider_account_id, "mock-octo-42");
        assert_eq!(
            connected.provider_account_label.as_deref(),
            Some("Mock Octo")
        );
        assert_eq!(connected.status, OAuthConnectionStatusDto::Active);

        let token_calls: Vec<MockCall> = mock
            .calls()
            .into_iter()
            .filter(|call| call.path == "/oauth/token")
            .collect();
        assert_eq!(token_calls.len(), 1);
        let call = &token_calls[0];
        assert_eq!(call.method, "POST");
        assert_eq!(
            call.content_type.as_deref(),
            Some("application/x-www-form-urlencoded")
        );
        assert_eq!(
            call.form.get("grant_type").map(String::as_str),
            Some("authorization_code")
        );
        assert_eq!(
            call.form.get("client_id").map(String::as_str),
            Some("kit-oauth-client")
        );
        assert!(
            call.form.contains_key("code_verifier"),
            "PKCE verifier sent"
        );
        let userinfo_calls: Vec<MockCall> = mock
            .calls()
            .into_iter()
            .filter(|call| call.path == "/oauth/userinfo")
            .collect();
        assert_eq!(userinfo_calls.len(), 1);
        assert!(
            userinfo_calls[0]
                .authorization
                .as_deref()
                .is_some_and(|value| value.starts_with("Bearer mock-access-"))
        );

        // Refresh rotates the provider-side refresh token.
        let before = service
            .get_decrypted_tokens(account, Uuid::parse_str(&connected.id).expect("uuid"))
            .await
            .expect("tokens");
        let old_refresh = before
            .refresh_token
            .as_ref()
            .expect("refresh token")
            .expose_secret()
            .to_owned();
        let refreshed = service
            .refresh_connection(account, Uuid::parse_str(&connected.id).expect("uuid"))
            .await
            .expect("refresh through the mock server");
        assert!(refreshed.last_refreshed_at.is_some());
        let after = service
            .get_decrypted_tokens(account, Uuid::parse_str(&connected.id).expect("uuid"))
            .await
            .expect("tokens after refresh");
        assert_ne!(
            after
                .refresh_token
                .as_ref()
                .expect("new refresh")
                .expose_secret(),
            old_refresh
        );
        assert!(!mock.refresh_tokens().is_empty());

        // RFC 7009 revocation reaches the mock server before the local wipe.
        let revoked = service
            .revoke_connection(account, Uuid::parse_str(&connected.id).expect("uuid"))
            .await
            .expect("revoke");
        assert!(revoked.remote_revoked);
        let revoke_calls: Vec<MockCall> = mock
            .calls()
            .into_iter()
            .filter(|call| call.path == "/oauth/revoke")
            .collect();
        assert_eq!(revoke_calls.len(), 1);
        assert_eq!(
            revoke_calls[0]
                .form
                .get("token_type_hint")
                .map(String::as_str),
            Some("refresh_token")
        );
        assert!(!mock.revoked().is_empty());

        // PKCE mismatch from the provider maps to a redacted domain error.
        let start = service
            .start_authorization(account, user, "github", REDIRECT_URI, None, None)
            .await
            .expect("start second authorization");
        let (state, challenge) = state_and_challenge(&start.authorization_url);
        *mock.state.reject_pkce.lock().expect("reject pkce") = true;
        mock.register_code("mock-code-2", Some(challenge), &["read:user"]);
        let mismatch = service
            .complete_callback(
                account,
                user,
                "github",
                &state,
                &SecretString::new("mock-code-2"),
            )
            .await;
        assert!(matches!(
            mismatch,
            Err(OAuthError::Provider(OAuthProviderError::InvalidGrant))
        ));
        let message = format!("{}", mismatch.expect_err("error"));
        assert!(!message.contains("mock-code-2"));
        assert!(!message.contains("kit-oauth-client-secret"));
        *mock.state.reject_pkce.lock().expect("reject pkce") = false;

        // Unknown provider fails closed without touching the network.
        let unknown = service
            .start_authorization(account, user, "gitlab", REDIRECT_URI, None, None)
            .await;
        assert!(matches!(
            unknown,
            Err(OAuthError::ProviderNotRegistered { .. })
        ));
    })
    .await;

    mock.stop().await;
}

// ---------------------------------------------------------------------------
// Scenario 4: CSRF state and PKCE failure modes
// ---------------------------------------------------------------------------

#[tokio::test]
async fn scenario_04_state_and_pkce_failure_modes() {
    let _guard = PG_LOCK.lock().await;
    let app = test_app();
    ensure_ready(&app).await;

    let fake = FakeOAuthProvider::new("fake");
    let github = FakeOAuthProvider::new("github");
    let mut registry = OAuthProviderRegistry::new();
    registry.register(Arc::new(fake.clone()));
    registry.register(Arc::new(github));
    let service = OAuthConnectionService::new(
        registry,
        Arc::new(keyring("k1", [0x33; 32], &[])),
        oauth_config(),
    );

    let account = AccountId::new();
    let user = UserId::new();
    let other_user = UserId::new();

    app.scope(async || {
        seed_identity(user, account).await.expect("seed identity");
        seed_identity(other_user, account)
            .await
            .expect("seed second identity");

        // PKCE verifier/challenge mismatch.
        let start = service
            .start_authorization(account, user, "fake", REDIRECT_URI, None, None)
            .await
            .expect("start");
        let (state, _challenge) = state_and_challenge(&start.authorization_url);
        let code = fake.issue_code_for_challenge("a-totally-different-challenge");
        let pkce = service
            .complete_callback(account, user, "fake", &state, &SecretString::new(code))
            .await;
        assert!(matches!(
            pkce,
            Err(OAuthError::Provider(OAuthProviderError::PkceMismatch))
        ));

        // Unknown state.
        let unknown = service
            .complete_callback(
                account,
                user,
                "fake",
                "not-a-real-state",
                &SecretString::new("fake-code"),
            )
            .await;
        assert!(matches!(unknown, Err(OAuthError::InvalidState)));

        // State issued for another account is invisible under RLS.
        let other_account = AccountId::new();
        let other_owner = UserId::new();
        seed_identity(other_owner, other_account)
            .await
            .expect("seed other tenant");
        let foreign = service
            .start_authorization(other_account, other_owner, "fake", REDIRECT_URI, None, None)
            .await
            .expect("foreign start");
        let (foreign_state, _) = state_and_challenge(&foreign.authorization_url);
        let cross_tenant = service
            .complete_callback(
                account,
                user,
                "fake",
                &foreign_state,
                &SecretString::new("fake-code"),
            )
            .await;
        assert!(matches!(cross_tenant, Err(OAuthError::InvalidState)));

        // User mismatch in the same account.
        let start = service
            .start_authorization(account, user, "fake", REDIRECT_URI, None, None)
            .await
            .expect("start");
        let (state, challenge) = state_and_challenge(&start.authorization_url);
        let code = fake.issue_code_for_challenge(&challenge);
        let wrong_user = service
            .complete_callback(
                account,
                other_user,
                "fake",
                &state,
                &SecretString::new(code),
            )
            .await;
        assert!(matches!(wrong_user, Err(OAuthError::StateMismatch)));

        // Provider mismatch in the same account.
        let start = service
            .start_authorization(account, user, "fake", REDIRECT_URI, None, None)
            .await
            .expect("start");
        let (state, challenge) = state_and_challenge(&start.authorization_url);
        let code = fake.issue_code_for_challenge(&challenge);
        let wrong_provider = service
            .complete_callback(account, user, "github", &state, &SecretString::new(code))
            .await;
        assert!(matches!(wrong_provider, Err(OAuthError::StateMismatch)));

        // Replay after a successful callback.
        let start = service
            .start_authorization(account, user, "fake", REDIRECT_URI, None, None)
            .await
            .expect("start");
        let (state, challenge) = state_and_challenge(&start.authorization_url);
        let code = fake.issue_code_for_challenge(&challenge);
        service
            .complete_callback(account, user, "fake", &state, &SecretString::new(code))
            .await
            .expect("first use");
        let replay = service
            .complete_callback(
                account,
                user,
                "fake",
                &state,
                &SecretString::new(fake.issue_code()),
            )
            .await;
        assert!(matches!(replay, Err(OAuthError::StateReplayed)));

        // Expired state.
        let start = service
            .start_authorization(account, user, "fake", REDIRECT_URI, None, None)
            .await
            .expect("start");
        let (state, _) = state_and_challenge(&start.authorization_url);
        with_tenant_tx(account, async |tx| {
            db::query!(
                tx,
                "UPDATE oauth_states SET expires_at = now() - interval '1 second'
                 WHERE consumed_at IS NULL"
            )
            .statement()
            .await?;
            Ok(())
        })
        .await
        .expect("expire states");
        let expired = service
            .complete_callback(
                account,
                user,
                "fake",
                &state,
                &SecretString::new(fake.issue_code()),
            )
            .await;
        assert!(matches!(expired, Err(OAuthError::StateExpired)));

        // Redirect and return-path validation fail closed.
        let bad_redirect = service
            .start_authorization(account, user, "fake", "javascript:alert(1)", None, None)
            .await;
        assert!(matches!(bad_redirect, Err(OAuthError::InvalidRedirectUri)));
        for bad in ["//evil.example", "javascript:alert(1)", "https://evil.example/x", "/a\nb"] {
            let rejected = service
                .start_authorization(account, user, "fake", REDIRECT_URI, Some(bad), None)
                .await;
            assert!(
                matches!(rejected, Err(OAuthError::InvalidReturnTo)),
                "return_to `{bad}` must be rejected"
            );
        }

        let restricted = OAuthConnectionService::new(
            {
                let mut registry = OAuthProviderRegistry::new();
                registry.register(Arc::new(fake.clone()));
                registry
            },
            Arc::new(keyring("k1", [0x33; 32], &[])),
            OAuthConfig {
                allowed_redirect_origins: vec!["https://app.example.test".to_owned()],
                ..OAuthConfig::default()
            },
        );
        let wrong_origin = restricted
            .start_authorization(
                account,
                user,
                "fake",
                "https://attacker.example.test/cb",
                None,
                None,
            )
            .await;
        assert!(matches!(wrong_origin, Err(OAuthError::InvalidRedirectUri)));
        restricted
            .start_authorization(account, user, "fake", REDIRECT_URI, None, None)
            .await
            .expect("allowed origin passes");

        // The stored PKCE verifier is never readable as plaintext.
        let verifier_rows = with_tenant_tx(account, async |tx| {
            Ok(db::query!(
                tx,
                "SELECT count(*) FROM oauth_states
                 WHERE pkce_verifier_encrypted IS NOT NULL AND encode(pkce_verifier_encrypted, 'escape') LIKE '%fake-code%'"
            )
            .scalar::<i64>()
            .await?
            .unwrap_or(0))
        })
        .await
        .expect("verifier scan");
        assert_eq!(verifier_rows, 0);
    })
    .await;
}

// ---------------------------------------------------------------------------
// Scenario 5: key rotation and AAD tampering
// ---------------------------------------------------------------------------

#[tokio::test]
async fn scenario_05_key_rotation_and_aad_tampering() {
    let _guard = PG_LOCK.lock().await;
    let app = test_app();
    ensure_ready(&app).await;

    let fake = FakeOAuthProvider::new("fake");
    let mut registry = OAuthProviderRegistry::new();
    registry.register(Arc::new(fake.clone()));
    let k1 = keyring("k1", [0x44; 32], &[]);
    let service =
        OAuthConnectionService::new(registry.clone(), Arc::new(k1.clone()), oauth_config());

    let account = AccountId::new();
    let user = UserId::new();

    app.scope(async || {
        seed_identity(user, account).await.expect("seed identity");
        let connected =
            connect_with_fake(&service, &fake, account, user, &["read"], "account-1").await;
        let connection_id = Uuid::parse_str(&connected.id).expect("uuid");
        let before = raw_token_row(account, connection_id)
            .await
            .expect("raw row");
        assert_eq!(before.key_id, "k1");
        let old_envelope = before
            .access_token_encrypted
            .clone()
            .expect("access envelope");

        // AAD tampering across every bound field fails decryption.
        let aad = TokenEnvelopeAad::new(
            account,
            connection_id,
            "fake".to_owned(),
            EnvelopePurpose::AccessToken,
        );
        let other_account = AccountId::new();
        let tampered = [
            TokenEnvelopeAad::new(
                other_account,
                connection_id,
                "fake".to_owned(),
                EnvelopePurpose::AccessToken,
            ),
            TokenEnvelopeAad::new(
                account,
                Uuid::now_v7(),
                "fake".to_owned(),
                EnvelopePurpose::AccessToken,
            ),
            TokenEnvelopeAad::new(
                account,
                connection_id,
                "github".to_owned(),
                EnvelopePurpose::AccessToken,
            ),
            TokenEnvelopeAad::new(
                account,
                connection_id,
                "fake".to_owned(),
                EnvelopePurpose::RefreshToken,
            ),
            TokenEnvelopeAad::new(
                account,
                connection_id,
                "fake".to_owned(),
                EnvelopePurpose::PkceVerifier,
            ),
        ];
        for context in &tampered {
            let error = k1
                .decrypt(context, &old_envelope)
                .expect_err("AAD mismatch must fail");
            assert!(matches!(error, kit_oauth::CryptoError::DecryptionFailed));
        }
        k1.decrypt(&aad, &old_envelope).expect("exact AAD decrypts");

        // Tampering the key-id prefix in the envelope header fails closed.
        let header = b"v1:k1:";
        assert!(old_envelope.starts_with(header));
        let mut renamed = old_envelope.clone();
        renamed[3..5].copy_from_slice(b"k9");
        let unknown = k1
            .decrypt(&aad, &renamed)
            .expect_err("unknown key id must fail");
        match unknown {
            kit_oauth::CryptoError::UnknownKeyId(key_id) => assert_eq!(key_id, "k9"),
            other => panic!("expected UnknownKeyId, got {other:?}"),
        }
        assert_eq!(k1.envelope_key_id(&old_envelope).expect("key id"), "k1");
        assert!(!k1.needs_rotation(&old_envelope).expect("rotation check"));

        // Rotate k1 -> k2 keeping k1 as the previous key.
        let k2_prev_k1 = keyring("k2", [0x55; 32], &[("k1", [0x44; 32])]);
        assert!(
            k2_prev_k1
                .needs_rotation(&old_envelope)
                .expect("needs rotation")
        );
        let rotating =
            OAuthConnectionService::new(registry.clone(), Arc::new(k2_prev_k1), oauth_config());
        let report = rotating
            .rotate_account_keys(account)
            .await
            .expect("rotate account keys");
        assert_eq!(report.connections_scanned, 1);
        assert_eq!(report.connections_rotated, 1);
        assert_eq!(report.tokens_rotated, 3);

        let rotated = raw_token_row(account, connection_id)
            .await
            .expect("raw row");
        assert_eq!(rotated.key_id, "k2");
        let new_envelope = rotated
            .access_token_encrypted
            .clone()
            .expect("access envelope");
        assert_ne!(new_envelope, old_envelope, "fresh nonces on re-encryption");
        assert!(new_envelope.starts_with(b"v1:k2:"));

        let tokens = rotating
            .get_decrypted_tokens(account, connection_id)
            .await
            .expect("decrypt after rotation");
        assert_eq!(tokens.key_id, "k2");
        assert!(
            tokens
                .access_token
                .expose_secret()
                .starts_with("fake-access-")
        );

        // Dropping k1 entirely still decrypts, and the old keyring no longer can.
        let k2_only = keyring("k2", [0x55; 32], &[]);
        let rotated_aad = TokenEnvelopeAad::new(
            account,
            connection_id,
            "fake".to_owned(),
            EnvelopePurpose::AccessToken,
        );
        k2_only
            .decrypt(&rotated_aad, &new_envelope)
            .expect("k2 decrypts after k1 is dropped");
        assert!(matches!(
            k1.decrypt(&rotated_aad, &new_envelope),
            Err(kit_oauth::CryptoError::UnknownKeyId(_))
        ));

        // Idempotent second rotation touches nothing.
        let again = rotating
            .rotate_account_keys(account)
            .await
            .expect("second rotation");
        assert_eq!(again.connections_rotated, 0);
        assert_eq!(again.tokens_rotated, 0);

        // Single-connection rotation only touches the requested row.
        let second =
            connect_with_fake(&service, &fake, account, user, &["read"], "account-2").await;
        let second_id = Uuid::parse_str(&second.id).expect("uuid");
        let single = rotating
            .rotate_connection_key(account, second_id)
            .await
            .expect("rotate one connection");
        assert_eq!(single.connections_rotated, 1);
        let first_row = raw_token_row(account, connection_id).await.expect("row");
        assert_eq!(first_row.key_id, "k2");
    })
    .await;
}

// ---------------------------------------------------------------------------
// Scenario 6: dual-role RLS isolation
// ---------------------------------------------------------------------------

#[tokio::test]
async fn scenario_06_rls_dual_role_isolation() {
    let _guard = PG_LOCK.lock().await;
    let app = test_app();
    ensure_ready(&app).await;

    let fake = FakeOAuthProvider::new("fake");
    let mut registry = OAuthProviderRegistry::new();
    registry.register(Arc::new(fake.clone()));
    let service = OAuthConnectionService::new(
        registry,
        Arc::new(keyring("k1", [0x66; 32], &[])),
        oauth_config(),
    );

    let personal = AccountId::new();
    let personal_user = UserId::new();
    let organization = AccountId::new();
    let org_user = UserId::new();

    app.scope(async || {
        seed_identity(personal_user, personal)
            .await
            .expect("seed personal");
        seed_identity(org_user, organization)
            .await
            .expect("seed organization");

        let a = connect_with_fake(
            &service,
            &fake,
            personal,
            personal_user,
            &["read"],
            "tenant-a",
        )
        .await;
        let b = connect_with_fake(
            &service,
            &fake,
            organization,
            org_user,
            &["read"],
            "tenant-b",
        )
        .await;
        assert_ne!(a.id, b.id);

        service
            .start_authorization(personal, personal_user, "fake", REDIRECT_URI, None, None)
            .await
            .expect("personal state");
        service
            .start_authorization(organization, org_user, "fake", REDIRECT_URI, None, None)
            .await
            .expect("organization state");

        // `app_user` may not even read the migration ledger.
        let denied = db::query!("SELECT count(*) FROM migrations")
            .scalar::<i64>()
            .await
            .expect_err("app_user cannot read _migrations");
        assert_eq!(
            sqlstate(&denied).as_deref(),
            Some("42501"),
            "app_user cannot read the migration ledger"
        );

        // Unscoped queries see nothing on either table.
        let unscoped_connections = db::query!("SELECT count(*) FROM oauth_connections")
            .scalar::<i64>()
            .await
            .expect("unscoped connections")
            .unwrap_or(-1);
        assert_eq!(unscoped_connections, 0);
        let unscoped_states = db::query!("SELECT count(*) FROM oauth_states")
            .scalar::<i64>()
            .await
            .expect("unscoped states")
            .unwrap_or(-1);
        assert_eq!(unscoped_states, 0);

        // Scoped queries see exactly one tenant each.
        for (account, expected_account, expected_provider_account) in [
            (personal, personal.as_uuid(), "tenant-a"),
            (organization, organization.as_uuid(), "tenant-b"),
        ] {
            let rows = with_tenant_tx(account, async move |tx| {
                let account_uuid = expected_account;
                let rows = db::query!(
                    tx,
                    "SELECT account_id, provider_account_id FROM oauth_connections
                     WHERE account_id = {account_uuid}"
                )
                .select_as::<TenantRow>()
                .await?;
                let states = db::query!(
                    tx,
                    "SELECT count(*) FROM oauth_states WHERE account_id = {account_uuid}"
                )
                .scalar::<i64>()
                .await?
                .unwrap_or(0);
                Ok((rows, states))
            })
            .await
            .expect("scoped read");
            assert_eq!(rows.0.len(), 1);
            assert_eq!(rows.0[0].provider_account_id, expected_provider_account);
            assert_eq!(
                rows.1, 2,
                "one consumed callback state plus one pending state"
            );
        }

        // Cross-tenant lookups return nothing even when the id is known.
        let foreign_id = Uuid::parse_str(&b.id).expect("uuid");
        let cross = with_tenant_tx(personal, async move |tx| {
            Ok(db::query!(
                tx,
                "SELECT count(*) FROM oauth_connections WHERE id = {foreign_id}"
            )
            .scalar::<i64>()
            .await?
            .unwrap_or(0))
        })
        .await
        .expect("cross tenant count");
        assert_eq!(cross, 0);
        assert!(matches!(
            service
                .get_connection(personal, Uuid::parse_str(&b.id).expect("uuid"))
                .await,
            Err(OAuthError::NotFound(_, _))
        ));

        // Writing a row tagged with another tenant is rejected by WITH CHECK.
        let written = with_tenant_tx(personal, async move |tx| {
            let id = Uuid::now_v7();
            let owner = personal.as_uuid();
            let foreign = organization.as_uuid();
            db::query!(
                tx,
                "INSERT INTO oauth_connections
                    (id, account_id, provider, provider_account_id, key_id)
                 VALUES ({id}, {foreign}, 'fake', 'forged', 'k1')"
            )
            .insert()
            .await?;
            let _ = owner;
            Ok(())
        })
        .await
        .expect_err("WITH CHECK rejects a foreign account_id");
        assert_eq!(sqlstate(&written).as_deref(), Some("42501"));
    })
    .await;
}

#[derive(Debug, db::FromRow)]
struct TenantRow {
    #[allow(dead_code)]
    account_id: Uuid,
    provider_account_id: String,
}

// ---------------------------------------------------------------------------
// Scenario 7: privacy hook export / anonymize / delete
// ---------------------------------------------------------------------------

#[tokio::test]
async fn scenario_07_privacy_hooks() {
    let _guard = PG_LOCK.lock().await;
    let app = test_app();
    ensure_ready(&app).await;

    let fake = FakeOAuthProvider::new("fake");
    let mut registry = OAuthProviderRegistry::new();
    registry.register(Arc::new(fake.clone()));
    let service = OAuthConnectionService::new(
        registry,
        Arc::new(keyring("k1", [0x77; 32], &[])),
        oauth_config(),
    );
    let hook = OAuthPrivacyHook::new();

    let account = AccountId::new();
    let user = UserId::new();

    app.scope(async || {
        seed_identity(user, account).await.expect("seed identity");
        let connected =
            connect_with_fake(&service, &fake, account, user, &["read"], "account-1").await;
        let connection_id = Uuid::parse_str(&connected.id).expect("uuid");
        let tokens = service
            .get_decrypted_tokens(account, connection_id)
            .await
            .expect("tokens");
        service
            .start_authorization(account, user, "fake", REDIRECT_URI, None, None)
            .await
            .expect("pending state");

        let subject = PrivacySubject {
            user_id: user,
            account_id: Some(account),
        };

        // Export is metadata only.
        let bundle = hook.export(&subject).await.expect("export");
        assert_eq!(bundle.module_id, "oauth");
        let serialized = serde_json::to_string(&bundle.records).expect("export json");
        assert!(serialized.contains("providerAccountId"));
        assert!(serialized.contains("\"hasAccessToken\":true"));
        assert!(!serialized.contains("accessTokenEncrypted"));
        assert!(!serialized.contains("accessToken\""));
        assert!(!serialized.contains(tokens.access_token.expose_secret()));
        assert!(!serialized.contains("encrypted"));
        assert!(!serialized.contains("oauth_states"));
        assert!(!serialized.contains("state_hash"));

        // Anonymize revokes, wipes ciphertext, and drops states.
        let anonymized = hook.anonymize(&subject).await.expect("anonymize");
        assert_eq!(anonymized.module_id, "oauth");
        assert!(anonymized.records_affected >= 2);
        assert!(anonymized.retained_reason.is_none());
        let raw = raw_token_row(account, connection_id).await.expect("row");
        assert_eq!(raw.status, "revoked");
        assert!(raw.access_token_encrypted.is_none());
        assert!(raw.refresh_token_encrypted.is_none());
        assert!(raw.id_token_encrypted.is_none());
        assert!(raw.provider_account_label.is_none());
        assert_eq!(raw.metadata, json!({}));
        let states_left = with_tenant_tx(account, async move |tx| {
            let account_uuid = account.as_uuid();
            Ok(db::query!(
                tx,
                "SELECT count(*) FROM oauth_states WHERE account_id = {account_uuid}"
            )
            .scalar::<i64>()
            .await?
            .unwrap_or(0))
        })
        .await
        .expect("states count");
        assert_eq!(states_left, 0);

        // Delete removes the rows entirely.
        let deleted = hook.delete(&subject).await.expect("delete");
        assert!(deleted.records_affected >= 1);
        assert!(deleted.retained_reason.is_none());
        let remaining = with_tenant_tx(account, async move |tx| {
            let account_uuid = account.as_uuid();
            Ok(db::query!(
                tx,
                "SELECT count(*) FROM oauth_connections WHERE account_id = {account_uuid}"
            )
            .scalar::<i64>()
            .await?
            .unwrap_or(0))
        })
        .await
        .expect("count after delete");
        assert_eq!(remaining, 0);
        assert!(matches!(
            service.get_connection(account, connection_id).await,
            Err(OAuthError::NotFound(_, _))
        ));

        // A subject without an account scope exports nothing and deletes nothing.
        let unscoped = PrivacySubject {
            user_id: user,
            account_id: None,
        };
        let empty = hook.export(&unscoped).await.expect("empty export");
        assert_eq!(empty.records, json!({ "connections": [] }));
        let noop = hook.delete(&unscoped).await.expect("noop delete");
        assert_eq!(noop.records_affected, 0);
    })
    .await;
}

// ---------------------------------------------------------------------------
// Scenario 8: HTTP route RBAC and zero token exposure
// ---------------------------------------------------------------------------

#[tokio::test]
async fn scenario_08_http_routes_rbac() {
    let _guard = PG_LOCK.lock().await;

    let probe = test_app();
    ensure_ready(&probe).await;

    let fake = FakeOAuthProvider::new("fake");
    let mut registry = OAuthProviderRegistry::new();
    registry.register(Arc::new(fake.clone()));
    let service = OAuthConnectionService::new(
        registry,
        Arc::new(keyring("k1", [0x88; 32], &[])),
        oauth_config(),
    );

    let account = AccountId::new();
    let user = UserId::new();
    probe
        .scope(async || {
            seed_identity(user, account).await.expect("seed identity");
        })
        .await;

    let app = http_app(service);
    app.boot().await.expect("http app boots");

    let user_id = user.as_uuid().to_string();
    let account_id = account.as_uuid().to_string();
    let manage_perms = format!("{PERMISSION_READ},{PERMISSION_MANAGE}");

    // 401 without authentication.
    let anonymous = app.get("/oauth/connections").await;
    anonymous.assert_status(StatusCode::UNAUTHORIZED);

    // 403 without tenant context.
    let no_tenant = app
        .get("/oauth/connections")
        .header("x-test-user", &user_id)
        .await;
    no_tenant.assert_status(StatusCode::FORBIDDEN);

    // 403 without the exact permission.
    let no_permission = app
        .get("/oauth/connections")
        .header("x-test-user", &user_id)
        .header("x-test-account", &account_id)
        .header("x-test-perms", "integrations.other")
        .await;
    no_permission.assert_status(StatusCode::FORBIDDEN);

    // 200 with `integrations.read`, and no token material in the payload.
    let list = app
        .get("/oauth/connections")
        .header("x-test-user", &user_id)
        .header("x-test-account", &account_id)
        .header("x-test-perms", PERMISSION_READ)
        .await;
    list.assert_status(StatusCode::OK);
    let body = list.text();
    let json_body: Value = list.json();
    assert_eq!(json_body["providers"][0]["provider"], "fake");
    assert!(
        json_body["connections"]
            .as_array()
            .expect("connections")
            .is_empty()
    );
    for banned in [
        "\"accessToken\":",
        "\"refreshToken\":",
        "\"idToken\":",
        "encrypted",
        "codeVerifier",
    ] {
        assert!(!body.contains(banned), "response leaked `{banned}`");
    }

    // Settings page renders the Inertia component.
    let page = app
        .get("/settings/connections")
        .header("x-test-user", &user_id)
        .header("x-test-account", &account_id)
        .header("x-test-perms", PERMISSION_READ)
        .await;
    page.assert_status(StatusCode::OK);
    let page_body = page.text();
    assert!(
        page_body.contains("Settings\\/Connections") || page_body.contains("Settings/Connections"),
        "Inertia root page must name the settings component"
    );
    assert!(page_body.contains("\"canManage\":false"));

    // Authorize requires `integrations.manage`.
    let forbidden_authorize = app
        .post("/oauth/connections/fake/authorize")
        .header("x-test-user", &user_id)
        .header("x-test-account", &account_id)
        .header("x-test-perms", PERMISSION_READ)
        .json(json!({ "redirectUri": REDIRECT_URI }))
        .await;
    forbidden_authorize.assert_status(StatusCode::FORBIDDEN);

    let authorized = app
        .post("/oauth/connections/fake/authorize")
        .header("x-test-user", &user_id)
        .header("x-test-account", &account_id)
        .header("x-test-perms", &manage_perms)
        .json(json!({
            "redirectUri": REDIRECT_URI,
            "returnTo": DEFAULT_ROUTE_PREFIX,
            "scopes": ["read"],
        }))
        .await;
    authorized.assert_status(StatusCode::OK);
    let authorize_json: Value = authorized.json();
    let authorization_url = authorize_json["authorizationUrl"]
        .as_str()
        .expect("authorizationUrl")
        .to_owned();
    assert!(authorize_json["expiresAt"].is_string());
    let (state, challenge) = state_and_challenge(&authorization_url);

    // Invalid state is rejected without echoing it.
    let callback = app
        .get("/oauth/connections/fake/callback?state=bogus&code=fake-code")
        .header("x-test-user", &user_id)
        .header("x-test-account", &account_id)
        .header("x-test-perms", &manage_perms)
        .await;
    callback.assert_status(StatusCode::BAD_REQUEST);
    assert!(!callback.text().contains("bogus"));

    // Happy path callback returns metadata only.
    let code = fake.issue_code_with(Some("http-account"), Some(&challenge), &["read".to_owned()]);
    let callback = app
        .get(format!(
            "/oauth/connections/fake/callback?state={state}&code={code}"
        ))
        .header("x-test-user", &user_id)
        .header("x-test-account", &account_id)
        .header("x-test-perms", &manage_perms)
        .await;
    callback.assert_status(StatusCode::OK);
    let callback_body = callback.text();
    let connection_json: Value = callback.json();
    let connection_id = connection_json["connection"]["id"]
        .as_str()
        .expect("connection id")
        .to_owned();
    for banned in [
        "fake-access",
        "fake-refresh",
        "\"accessToken\":",
        "\"refreshToken\":",
        "encrypted",
    ] {
        assert!(
            !callback_body.contains(banned),
            "callback leaked `{banned}`"
        );
    }
    assert_eq!(
        connection_json["connection"]["providerAccountId"],
        "http-account"
    );

    // Inertia clients get a 303 redirect instead of JSON.
    let start_again = app
        .post("/oauth/connections/fake/authorize")
        .header("x-test-user", &user_id)
        .header("x-test-account", &account_id)
        .header("x-test-perms", &manage_perms)
        .json(json!({ "redirectUri": REDIRECT_URI }))
        .await;
    start_again.assert_status(StatusCode::OK);
    let start_json: Value = start_again.json();
    let url = start_json["authorizationUrl"]
        .as_str()
        .expect("authorizationUrl");
    let (inertia_state, inertia_challenge) = state_and_challenge(url);
    let inertia_code = fake.issue_code_with(
        Some("http-account"),
        Some(&inertia_challenge),
        &["read".to_owned()],
    );
    let redirect = app
        .get(format!(
            "/oauth/connections/fake/callback?state={inertia_state}&code={inertia_code}"
        ))
        .header("x-test-user", &user_id)
        .header("x-test-account", &account_id)
        .header("x-test-perms", &manage_perms)
        .header("x-inertia", "true")
        .await;
    redirect.assert_status(StatusCode::SEE_OTHER);
    assert_eq!(redirect.header("location"), Some(DEFAULT_ROUTE_PREFIX));

    // Refresh returns a redirect for Inertia clients.
    let refreshed = app
        .post(format!("/oauth/connections/{connection_id}/refresh"))
        .header("x-test-user", &user_id)
        .header("x-test-account", &account_id)
        .header("x-test-perms", &manage_perms)
        .header("x-inertia", "true")
        .await;
    refreshed.assert_status(StatusCode::SEE_OTHER);
    assert_eq!(refreshed.header("location"), Some(DEFAULT_ROUTE_PREFIX));

    // Delete revokes and returns metadata only.
    let revoke = app
        .delete(format!("/oauth/connections/{connection_id}"))
        .header("x-test-user", &user_id)
        .header("x-test-account", &account_id)
        .header("x-test-perms", &manage_perms)
        .await;
    revoke.assert_status(StatusCode::OK);
    let revoke_body = revoke.text();
    let revoke_json: Value = revoke.json();
    assert_eq!(revoke_json["connection"]["status"], "revoked");
    assert_eq!(revoke_json["remoteRevoked"], true);
    assert!(!revoke_body.contains("fake-access"));
    assert!(!revoke_body.contains("fake-refresh"));

    // Revoking an unknown connection is a 404, never a leak.
    let missing = app
        .post(format!("/oauth/connections/{}/revoke", Uuid::now_v7()))
        .header("x-test-user", &user_id)
        .header("x-test-account", &account_id)
        .header("x-test-perms", &manage_perms)
        .await;
    missing.assert_status(StatusCode::NOT_FOUND);

    // Malformed ids are rejected before any database work.
    let malformed = app
        .post("/oauth/connections/not-a-uuid/refresh")
        .header("x-test-user", &user_id)
        .header("x-test-account", &account_id)
        .header("x-test-perms", &manage_perms)
        .await;
    malformed.assert_status(StatusCode::UNPROCESSABLE_ENTITY);
}

// ---------------------------------------------------------------------------
// Scenario 9: mixed-key rotation keeps preserved token columns readable
// ---------------------------------------------------------------------------

/// Revoke a connection's local state the way `revoke_connection` does, without
/// going through the service, so it can run from inside a provider adapter.
async fn revoke_local(account: AccountId) -> laravel::Result<()> {
    with_tenant_tx(account, async move |tx| {
        let account_uuid = account.as_uuid();
        db::query!(
            tx,
            "UPDATE oauth_connections SET
                status = 'revoked',
                revoked_at = COALESCE(revoked_at, now()),
                access_token_encrypted = NULL,
                refresh_token_encrypted = NULL,
                id_token_encrypted = NULL,
                last_error_code = NULL,
                updated_at = now()
             WHERE account_id = {account_uuid}"
        )
        .statement()
        .await?;
        Ok(())
    })
    .await
}

#[tokio::test]
async fn scenario_09_mixed_key_rotation_and_preserved_tokens() {
    let _guard = PG_LOCK.lock().await;
    let app = test_app();
    ensure_ready(&app).await;

    let fake = FakeOAuthProvider::new("fake");
    let mut registry = OAuthProviderRegistry::new();
    registry.register(Arc::new(fake.clone()));
    let service_k1 = OAuthConnectionService::new(
        registry.clone(),
        Arc::new(keyring("k1", [0x91; 32], &[])),
        oauth_config(),
    );
    let account = AccountId::new();
    let user = UserId::new();

    app.scope(async || {
        seed_identity(user, account).await.expect("seed identity");
        let connected =
            connect_with_fake(&service_k1, &fake, account, user, &["read"], "account-1").await;
        let connection_id = Uuid::parse_str(&connected.id).expect("uuid");
        let before = raw_token_row(account, connection_id)
            .await
            .expect("raw row");
        assert_eq!(before.key_id, "k1");
        let refresh_before = service_k1
            .get_decrypted_tokens(account, connection_id)
            .await
            .expect("tokens before refresh")
            .refresh_token
            .expect("refresh token")
            .expose_secret()
            .to_owned();

        // Active key becomes k2 while k1 stays readable.
        let rotating = OAuthConnectionService::new(
            registry.clone(),
            Arc::new(keyring("k2", [0x92; 32], &[("k1", [0x91; 32])])),
            oauth_config(),
        );

        // A provider that does not rotate the refresh token omits it, so the
        // stored envelope is preserved and must be re-encrypted under k2.
        fake.omit_refresh_token_on_next_refresh();
        let refreshed = rotating
            .refresh_connection(account, connection_id)
            .await
            .expect("refresh that omits the refresh token");
        assert_eq!(refreshed.status, OAuthConnectionStatusDto::Active);
        let preserved = raw_token_row(account, connection_id)
            .await
            .expect("raw row");
        assert_eq!(preserved.key_id, "k2");
        let access = preserved.access_token_encrypted.clone().expect("access");
        let refresh = preserved.refresh_token_encrypted.clone().expect("refresh");
        assert!(access.starts_with(b"v1:k2:"), "fresh access token uses k2");
        assert!(
            refresh.starts_with(b"v1:k2:"),
            "the preserved refresh token must be re-encrypted under the active key"
        );

        // A row whose recorded key id is already active can still hold a stale
        // column: rotation must look at every envelope, not at `key_id`.
        let stale = keyring("k1", [0x91; 32], &[]);
        let stale_aad = TokenEnvelopeAad::new(
            account,
            connection_id,
            "fake".to_owned(),
            EnvelopePurpose::IdToken,
        );
        let id_under_k1 = stale
            .encrypt(&stale_aad, b"fake-id-preserved")
            .expect("stale id token");
        let account_uuid = account.as_uuid();
        with_tenant_tx(account, async move |tx| {
            db::query!(
                tx,
                "UPDATE oauth_connections SET
                    key_id = 'k2',
                    id_token_encrypted = {id_under_k1}
                 WHERE id = {connection_id} AND account_id = {account_uuid}"
            )
            .statement()
            .await?;
            Ok(())
        })
        .await
        .expect("mixed-key row");

        let report = rotating
            .rotate_account_keys(account)
            .await
            .expect("rotate mixed-key row");
        assert_eq!(report.connections_scanned, 1);
        assert_eq!(report.connections_rotated, 1);
        assert_eq!(report.tokens_rotated, 1, "only the stale column rotates");
        let mixed = raw_token_row(account, connection_id)
            .await
            .expect("raw row");
        assert!(
            mixed
                .id_token_encrypted
                .as_ref()
                .expect("id token")
                .starts_with(b"v1:k2:"),
            "the id token must be readable under the active key only"
        );

        // Idempotent once every column is on k2.
        let again = rotating.rotate_account_keys(account).await.expect("noop");
        assert_eq!(again.connections_rotated, 0);
        assert_eq!(again.tokens_rotated, 0);

        // Dropping k1 leaves both the access and the preserved refresh token
        // decryptable with the active key alone.
        let k2_only = OAuthConnectionService::new(
            registry.clone(),
            Arc::new(keyring("k2", [0x92; 32], &[])),
            oauth_config(),
        );
        let tokens = k2_only
            .get_decrypted_tokens(account, connection_id)
            .await
            .expect("both tokens decrypt without k1");
        assert_eq!(tokens.key_id, "k2");
        assert!(
            tokens
                .access_token
                .expose_secret()
                .starts_with("fake-access-fake-")
        );
        assert_eq!(
            tokens
                .refresh_token
                .expect("preserved refresh token")
                .expose_secret(),
            refresh_before
        );

        let id_token = k2_only
            .get_decrypted_tokens(account, connection_id)
            .await
            .expect("id token decrypts")
            .id_token
            .expect("id token");
        assert_eq!(id_token.expose_secret(), "fake-id-preserved");
    })
    .await;
}

// ---------------------------------------------------------------------------
// Scenario 10: concurrent first-time upsert serializes on the advisory lock
// ---------------------------------------------------------------------------

#[tokio::test]
async fn scenario_10_concurrent_first_time_upsert() {
    let _guard = PG_LOCK.lock().await;
    let app = test_app();
    ensure_ready(&app).await;

    let fake = FakeOAuthProvider::new("fake");
    let mut registry = OAuthProviderRegistry::new();
    registry.register(Arc::new(fake.clone()));
    let service = OAuthConnectionService::new(
        registry,
        Arc::new(keyring("k1", [0xA1; 32], &[])),
        oauth_config(),
    );
    let account = AccountId::new();
    let user = UserId::new();

    app.scope(async || {
        seed_identity(user, account).await.expect("seed identity");

        // Two independent authorizations for the same provider account, both
        // redeemed at the same time: the advisory lock must serialize them so
        // the second one reuses the id the first one encrypted under.
        let first = service
            .start_authorization(account, user, "fake", REDIRECT_URI, None, None)
            .await
            .expect("first authorization");
        let second = service
            .start_authorization(account, user, "fake", REDIRECT_URI, None, None)
            .await
            .expect("second authorization");
        let (first_state, first_challenge) = state_and_challenge(&first.authorization_url);
        let (second_state, second_challenge) = state_and_challenge(&second.authorization_url);
        assert_ne!(first_state, second_state);
        let scopes = ["read".to_owned()];
        let first_code = SecretString::new(fake.issue_code_with(
            Some("racing-account"),
            Some(&first_challenge),
            &scopes,
        ));
        let second_code = SecretString::new(fake.issue_code_with(
            Some("racing-account"),
            Some(&second_challenge),
            &scopes,
        ));

        let (left, right) = tokio::join!(
            service.complete_callback(account, user, "fake", &first_state, &first_code),
            service.complete_callback(account, user, "fake", &second_state, &second_code),
        );
        let left = left.expect("first concurrent upsert");
        let right = right.expect("second concurrent upsert");
        assert_eq!(left.id, right.id, "both callbacks land on the same row");
        assert_eq!(left.provider_account_id, "racing-account");

        let connection_id = Uuid::parse_str(&left.id).expect("uuid");
        let rows = with_tenant_tx(account, async move |tx| {
            let account_uuid = account.as_uuid();
            Ok(db::query!(
                tx,
                "SELECT count(*) FROM oauth_connections WHERE account_id = {account_uuid}"
            )
            .scalar::<i64>()
            .await?
            .unwrap_or(0))
        })
        .await
        .expect("count connections");
        assert_eq!(rows, 1);

        let tokens = service
            .get_decrypted_tokens(account, connection_id)
            .await
            .expect("stored envelopes match their AAD");
        assert!(
            tokens
                .access_token
                .expose_secret()
                .starts_with("fake-access-fake-")
        );
        assert!(tokens.refresh_token.is_some());
    })
    .await;
}

// ---------------------------------------------------------------------------
// Scenario 11: a revoked connection can never be resurrected by a refresh
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RevokeMode {
    /// Revoke concurrently, then let the refresh succeed.
    DuringRefresh,
    /// Revoke concurrently, then answer with a permanent provider failure.
    BeforePermanentFailure,
}

#[derive(Debug, Clone)]
struct RevokeOnRefreshProvider {
    inner: FakeOAuthProvider,
    account: AccountId,
    mode: RevokeMode,
}

#[async_trait::async_trait]
impl OAuthConnectionProvider for RevokeOnRefreshProvider {
    fn provider_id(&self) -> &str {
        self.inner.provider_id()
    }

    fn display_name(&self) -> &str {
        self.inner.display_name()
    }

    fn default_scopes(&self) -> &[String] {
        self.inner.default_scopes()
    }

    fn supports_pkce(&self) -> bool {
        self.inner.supports_pkce()
    }

    fn supports_revocation(&self) -> bool {
        self.inner.supports_revocation()
    }

    fn build_authorization_url(
        &self,
        request: &kit_oauth::AuthorizationRequest<'_>,
    ) -> Result<String, OAuthProviderError> {
        self.inner.build_authorization_url(request)
    }

    async fn exchange_code(
        &self,
        request: &kit_oauth::TokenExchangeRequest<'_>,
    ) -> Result<kit_oauth::OAuthTokenResponse, OAuthProviderError> {
        self.inner.exchange_code(request).await
    }

    async fn refresh_token(
        &self,
        request: &kit_oauth::RefreshTokenRequest<'_>,
    ) -> Result<kit_oauth::OAuthTokenResponse, OAuthProviderError> {
        // The user revokes the connection while the refresh is in flight.
        revoke_local(self.account)
            .await
            .expect("concurrent local revoke");
        match self.mode {
            RevokeMode::DuringRefresh => self.inner.refresh_token(request).await,
            RevokeMode::BeforePermanentFailure => Err(OAuthProviderError::InvalidGrant),
        }
    }

    async fn revoke_token(
        &self,
        request: &kit_oauth::RevokeTokenRequest<'_>,
    ) -> Result<(), OAuthProviderError> {
        self.inner.revoke_token(request).await
    }
}

#[tokio::test]
async fn scenario_11_revoked_connection_is_never_resurrected() {
    let _guard = PG_LOCK.lock().await;
    let app = test_app();
    ensure_ready(&app).await;

    let account = AccountId::new();
    let user = UserId::new();

    for (mode, label) in [
        (RevokeMode::DuringRefresh, "successful refresh"),
        (
            RevokeMode::BeforePermanentFailure,
            "permanent refresh failure",
        ),
    ] {
        let fake = FakeOAuthProvider::new("fake");
        let provider = RevokeOnRefreshProvider {
            inner: fake.clone(),
            account,
            mode,
        };
        let mut registry = OAuthProviderRegistry::new();
        registry.register(Arc::new(provider));
        // Connect through a plain fake adapter so the seeded row is untouched.
        let mut setup_registry = OAuthProviderRegistry::new();
        setup_registry.register(Arc::new(fake.clone()));
        let setup = OAuthConnectionService::new(
            setup_registry,
            Arc::new(keyring("k1", [0xB1; 32], &[])),
            oauth_config(),
        );
        let service = OAuthConnectionService::new(
            registry,
            Arc::new(keyring("k1", [0xB1; 32], &[])),
            oauth_config(),
        );

        let account_id = account;
        let user_id = user;
        app.scope(async move || {
            seed_identity(user_id, account_id)
                .await
                .expect("seed identity");
            let connected = connect_with_fake(
                &setup,
                &fake,
                account_id,
                user_id,
                &["read"],
                &format!("revoked-{label}"),
            )
            .await;
            let connection_id = Uuid::parse_str(&connected.id).expect("uuid");

            let outcome = service.refresh_connection(account_id, connection_id).await;
            assert!(
                matches!(outcome, Err(OAuthError::Revoked)),
                "{label}: refresh must fail closed on a revoked connection, got {outcome:?}"
            );

            let raw = raw_token_row(account_id, connection_id)
                .await
                .expect("raw row");
            assert_eq!(raw.status, "revoked", "{label}: status must stay revoked");
            assert!(
                raw.access_token_encrypted.is_none(),
                "{label}: no access ciphertext may survive"
            );
            assert!(
                raw.refresh_token_encrypted.is_none(),
                "{label}: no refresh ciphertext may survive"
            );
            assert!(
                raw.id_token_encrypted.is_none(),
                "{label}: no id ciphertext may survive"
            );
            assert_eq!(raw.metadata, json!({}), "{label}: no resurrected metadata");
            assert!(matches!(
                service
                    .get_decrypted_tokens(account_id, connection_id)
                    .await,
                Err(OAuthError::Revoked)
            ));
        })
        .await;
    }
}

// ---------------------------------------------------------------------------
// Scenario 12: HTTP hardening — actor account guard, return_to, fail-closed
// ---------------------------------------------------------------------------

#[tokio::test]
async fn scenario_12_http_account_guard_and_return_to() {
    let _guard = PG_LOCK.lock().await;

    let probe = test_app();
    ensure_ready(&probe).await;

    let fake = FakeOAuthProvider::new("fake");
    let mut registry = OAuthProviderRegistry::new();
    registry.register(Arc::new(fake.clone()));
    let service = OAuthConnectionService::new(
        registry.clone(),
        Arc::new(keyring("k1", [0xC1; 32], &[])),
        oauth_config(),
    );

    let account = AccountId::new();
    let user = UserId::new();
    probe
        .scope(async || {
            seed_identity(user, account).await.expect("seed identity");
        })
        .await;

    let app = http_app(service);
    app.boot().await.expect("http app boots");

    let user_id = user.as_uuid().to_string();
    let account_id = account.as_uuid().to_string();
    let other_account_id = AccountId::new().as_uuid().to_string();
    let manage_perms = format!("{PERMISSION_READ},{PERMISSION_MANAGE}");

    // The tenant must be the actor's selected account.
    let mismatch = app
        .get("/oauth/connections")
        .header("x-test-user", &user_id)
        .header("x-test-account", &account_id)
        .header("x-test-actor-account", &other_account_id)
        .header("x-test-perms", PERMISSION_READ)
        .await;
    mismatch.assert_status(StatusCode::FORBIDDEN);

    // A callback with a persisted `return_to` redirects there, not to the
    // default connections page.
    let return_to = "/settings/connections?tab=github";
    let authorize = app
        .post("/oauth/connections/fake/authorize")
        .header("x-test-user", &user_id)
        .header("x-test-account", &account_id)
        .header("x-test-perms", &manage_perms)
        .json(json!({ "redirectUri": REDIRECT_URI, "returnTo": return_to }))
        .await;
    authorize.assert_status(StatusCode::OK);
    let authorization_url = authorize.json()["authorizationUrl"]
        .as_str()
        .expect("authorizationUrl")
        .to_owned();
    let (state, challenge) = state_and_challenge(&authorization_url);
    let code = fake.issue_code_with(
        Some("return-to-account"),
        Some(&challenge),
        &["read".to_owned()],
    );
    let redirect = app
        .get(format!(
            "/oauth/connections/fake/callback?state={state}&code={code}"
        ))
        .header("x-test-user", &user_id)
        .header("x-test-account", &account_id)
        .header("x-test-perms", &manage_perms)
        .header("x-inertia", "true")
        .await;
    redirect.assert_status(StatusCode::SEE_OTHER);
    assert_eq!(redirect.header("location"), Some(return_to));

    // Without `return_to` the callback falls back to the configured prefix.
    let plain = app
        .post("/oauth/connections/fake/authorize")
        .header("x-test-user", &user_id)
        .header("x-test-account", &account_id)
        .header("x-test-perms", &manage_perms)
        .json(json!({ "redirectUri": REDIRECT_URI }))
        .await;
    plain.assert_status(StatusCode::OK);
    let plain_url = plain.json()["authorizationUrl"]
        .as_str()
        .expect("authorizationUrl")
        .to_owned();
    let (plain_state, plain_challenge) = state_and_challenge(&plain_url);
    let plain_code = fake.issue_code_with(
        Some("return-to-account"),
        Some(&plain_challenge),
        &["read".to_owned()],
    );
    let fallback = app
        .get(format!(
            "/oauth/connections/fake/callback?state={plain_state}&code={plain_code}"
        ))
        .header("x-test-user", &user_id)
        .header("x-test-account", &account_id)
        .header("x-test-perms", &manage_perms)
        .header("x-inertia", "true")
        .await;
    fallback.assert_status(StatusCode::SEE_OTHER);
    assert_eq!(fallback.header("location"), Some(DEFAULT_ROUTE_PREFIX));

    // An empty allowlist rejects every authorization attempt.
    let locked_service = OAuthConnectionService::new(
        registry,
        Arc::new(keyring("k1", [0xC2; 32], &[])),
        OAuthConfig::default(),
    );
    let locked_app = http_app(locked_service);
    locked_app.boot().await.expect("locked app boots");
    let rejected = locked_app
        .post("/oauth/connections/fake/authorize")
        .header("x-test-user", &user_id)
        .header("x-test-account", &account_id)
        .header("x-test-perms", &manage_perms)
        .json(json!({ "redirectUri": REDIRECT_URI }))
        .await;
    rejected.assert_status(StatusCode::UNPROCESSABLE_ENTITY);
}
