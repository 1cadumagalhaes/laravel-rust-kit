//! Real PostgreSQL 17 integration coverage for privacy exports, deletions,
//! anonymizations, consents, RLS, and HTTP RBAC.
//!
//! The suite boots a dual-role database (`migrator_admin` runs the migrations,
//! `app_user` is `NOBYPASSRLS NOINHERIT` and serves every application query) on
//! `127.0.0.1:${KIT_PG_PORT:-55451}` in the `kit_privacy_test` database.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use bytes::Bytes;
use futures_util::future::FutureExt as _;
use kit_core::extensions::{
    AuditError, AuditEvent, AuditHook, AuditRegistry, PrivacyError, PrivacyExportBundle,
    PrivacyHook, PrivacyOperationReport, PrivacyRegistry, PrivacySubject,
};
use kit_core::provider::{KitCoreBootState, KitCoreServiceProvider};
use kit_core::registries::{
    ModuleRegistry, NavigationRegistry, PageContractRegistry, PermissionRegistry,
};
use kit_core::storage::{
    ByteStream, ObjectMetadata, SignedUrlMethod, SignedUrlOptions, StorageDriver, StorageError,
    StorageResult,
};
use kit_core::tenancy::{
    AccountId, AccountRole, ActorContext, TenantContext, UserId, with_tenant_tx,
};
use kit_privacy::{
    AUDIT_CONSENT_GRANTED, AUDIT_CONSENT_WITHDRAWN, AUDIT_DELETION_BLOCKED_SOLE_OWNER,
    AUDIT_DELETION_COMPLETED, AUDIT_DELETION_FAILED, AUDIT_EXPORT_COMPLETED,
    AUDIT_EXPORT_DOWNLOAD_URL_ISSUED, AUDIT_EXPORT_FAILED, MODULE_ID, NoopSoleOwnerGuard, PERM_PRIVACY_CONSENT, PERM_PRIVACY_DELETE,
    PERM_PRIVACY_EXPORT, PERM_PRIVACY_READ, PRIVACY_PERMISSIONS, PRIVACY_TYPE_FILES,
    PostgresSoleOwnerGuard, PrivacyConfig, PrivacyConsentStatusDto, PrivacyDeletionModeDto,
    PrivacyDeletionScopeDto, PrivacyDeletionStatusDto, PrivacyExportStatusDto, PrivacyModuleHook,
    PrivacyService, PrivacyServiceError, PrivacyServiceProvider, PrivacyStorage,
    RecordConsentInput, SOLE_OWNER_REASON, SoleOwnerBlock, SoleOwnerGuard, export_privacy_types,
};
use laravel::config::Env;
use laravel::config::database::ConnectionConfig;
use laravel::db;
use laravel::foundation::{ApplicationBuilder, Providers};
use laravel::http::{Middleware, Next, Request, Response};
use laravel::testing::{MakesConsoleRequests, MakesHttpRequests};
use laravel::{Application, db::AssertSqlSafe};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tempfile::TempDir;
use tokio::sync::{Mutex as AsyncMutex, OnceCell};
use uuid::Uuid;

// ---------------------------------------------------------------------------
// Database bootstrap
// ---------------------------------------------------------------------------

const APP_KEY: &str = "base64:MDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDA=";

fn pg_port() -> String {
    std::env::var("KIT_PG_PORT").unwrap_or_else(|_| "55451".to_owned())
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

fn base_builder(service: PrivacyService) -> ApplicationBuilder {
    Application::configure()
        .replace_env(Env::default())
        .with_config(|config, _| {
            config.app.key = Some(APP_KEY.to_owned());
            config.app.url = "http://localhost".to_owned();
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
            app.instance(service);
        })
        .with_routing(|routing, _| {
            routing.web(|routes| {
                routes.middleware(TestContexts).group(|routes| {
                    kit_privacy::register_web_routes(routes);
                });
            });
        })
        .with_middleware(|middleware, _| {
            middleware.web(|web| {
                web.append(laravel::inertia::middleware(TestInertiaMiddleware));
            });
        })
}

async fn prepare_database() -> laravel::Result<()> {
    let superuser = db::connection("superuser")?;

    for (role, password, extra) in [
        (
            "migrator_admin",
            "migrator_pass",
            "NOSUPERUSER BYPASSRLS",
        ),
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

const STANDIN_TENANCY_STATEMENTS: [&str; 9] = [
    "CREATE TABLE accounts (
        id UUID PRIMARY KEY,
        name TEXT NOT NULL DEFAULT 'Org',
        kind TEXT NOT NULL,
        owner_user_id UUID NOT NULL,
        created_at TIMESTAMPTZ NOT NULL DEFAULT now()
    )",
    "CREATE TABLE account_memberships (
        id UUID PRIMARY KEY,
        account_id UUID NOT NULL,
        user_id UUID NOT NULL,
        role TEXT NOT NULL,
        created_at TIMESTAMPTZ NOT NULL DEFAULT now()
    )",
    "GRANT SELECT ON accounts, account_memberships TO app_user",
    "ALTER TABLE account_memberships ENABLE ROW LEVEL SECURITY",
    "ALTER TABLE account_memberships FORCE ROW LEVEL SECURITY",
    "CREATE POLICY tenant_isolation ON account_memberships
        USING (account_id = NULLIF(current_setting('app.current_account_id', true), '')::uuid)
        WITH CHECK (account_id = NULLIF(current_setting('app.current_account_id', true), '')::uuid)",
    "CREATE FUNCTION app_user_memberships(p_user_id uuid)
        RETURNS TABLE (account_id uuid, role text)
        LANGUAGE sql
        STABLE
        SECURITY DEFINER
        SET search_path = pg_catalog, public
        AS $$
            SELECT m.account_id, m.role
            FROM public.account_memberships AS m
            WHERE m.user_id = p_user_id
            ORDER BY m.account_id
        $$",
    "REVOKE ALL ON FUNCTION app_user_memberships(uuid) FROM PUBLIC",
    "GRANT EXECUTE ON FUNCTION app_user_memberships(uuid) TO app_user",
];

async fn create_standin_tenancy(app: &Application) {
    app.scope(async || {
        let admin = db::connection("admin").expect("admin connection");
        for statement in STANDIN_TENANCY_STATEMENTS {
            admin
                .query(statement)
                .statement()
                .await
                .unwrap_or_else(|error| panic!("create stand-in tenancy object: {error}"));
        }
    })
    .await;
}

async fn drop_standin_tenancy(app: &Application) {
    app.scope(async || {
        let admin = db::connection("admin").expect("admin connection");
        for statement in [
            "DROP FUNCTION app_user_memberships(uuid)",
            "DROP TABLE account_memberships",
            "DROP TABLE accounts",
        ] {
            admin
                .query(statement)
                .statement()
                .await
                .unwrap_or_else(|error| panic!("drop stand-in tenancy object: {error}"));
        }
    })
    .await;
}

// ---------------------------------------------------------------------------
// Request contexts: the host middleware kit-privacy expects
// ---------------------------------------------------------------------------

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

/// Inserts the [`ActorContext`] and [`TenantContext`] the real auth and tenant
/// middleware insert, driven by test headers.
struct TestContexts;

impl Middleware for TestContexts {
    async fn handle(&self, mut request: Request, next: Next) -> laravel::Result<Response> {
        let raw_user = request.header("x-test-user-id").map(str::to_owned);
        let raw_account = request.header("x-account-id").map(str::to_owned);
        let raw_permissions = request
            .header("x-test-permissions")
            .unwrap_or_default()
            .to_owned();

        if let Some(user_id) = raw_user
            .as_deref()
            .and_then(|raw| Uuid::parse_str(raw.trim()).ok())
            .map(UserId::from_uuid)
        {
            let permissions: Vec<String> = raw_permissions
                .split(',')
                .map(|value| value.trim().to_owned())
                .filter(|value| !value.is_empty())
                .collect();
            request.extensions_mut().insert(
                ActorContext::authenticated(user_id, "Test User", "test@example.test")
                    .with_permissions(permissions),
            );
            if let Some(account_id) = raw_account
                .as_deref()
                .and_then(|raw| Uuid::parse_str(raw.trim()).ok())
                .map(AccountId::from_uuid)
            {
                request.extensions_mut().insert(TenantContext {
                    account_id,
                    user_id,
                    role: AccountRole::Owner,
                });
            }
        }

        Ok(next.run(request).boxed().await)
    }
}

// ---------------------------------------------------------------------------
// In-memory storage driver
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default)]
struct MemoryStorage {
    state: Arc<Mutex<MemoryState>>,
}

#[derive(Debug, Default)]
struct MemoryState {
    objects: BTreeMap<String, StoredObject>,
    signed: Vec<SignedCall>,
    fail_put: bool,
    fail_signed_url: bool,
}

#[derive(Debug, Clone)]
struct StoredObject {
    body: Bytes,
    content_type: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct SignedCall {
    key: String,
    method: SignedUrlMethod,
    ttl: u64,
}

impl MemoryStorage {
    fn object(&self, key: &str) -> Option<StoredObject> {
        self.state.lock().unwrap().objects.get(key).cloned()
    }

    fn keys(&self) -> Vec<String> {
        self.state.lock().unwrap().objects.keys().cloned().collect()
    }

    fn signed_calls(&self) -> Vec<SignedCall> {
        self.state.lock().unwrap().signed.clone()
    }

    fn set_fail_put(&self, fail: bool) {
        self.state.lock().unwrap().fail_put = fail;
    }

    fn set_fail_signed_url(&self, fail: bool) {
        self.state.lock().unwrap().fail_signed_url = fail;
    }
}

#[async_trait]
impl StorageDriver for MemoryStorage {
    async fn put(&self, key: &str, body: Bytes, content_type: Option<&str>) -> StorageResult<()> {
        if self.state.lock().unwrap().fail_put {
            return Err(StorageError::Io("injected put failure".to_owned()));
        }
        self.state.lock().unwrap().objects.insert(
            key.to_owned(),
            StoredObject {
                body,
                content_type: content_type.map(ToOwned::to_owned),
            },
        );
        Ok(())
    }

    async fn get(&self, key: &str) -> StorageResult<Bytes> {
        self.object(key)
            .map(|object| object.body)
            .ok_or_else(|| StorageError::NotFound {
                path: key.to_owned(),
            })
    }

    async fn get_stream(&self, key: &str) -> StorageResult<ByteStream> {
        let body = self.get(key).await?;
        Ok(Box::pin(futures_util::stream::once(async move {
            Ok(body)
        })))
    }

    async fn exists(&self, key: &str) -> StorageResult<bool> {
        Ok(self.object(key).is_some())
    }

    async fn metadata(&self, key: &str) -> StorageResult<ObjectMetadata> {
        self.object(key)
            .map(|object| ObjectMetadata {
                key: key.to_owned(),
                size: u64::try_from(object.body.len()).unwrap_or_default(),
                content_type: object.content_type,
                updated: None,
                md5_hash: None,
            })
            .ok_or_else(|| StorageError::NotFound {
                path: key.to_owned(),
            })
    }

    async fn list(&self, prefix: &str) -> StorageResult<Vec<ObjectMetadata>> {
        let keys: Vec<String> = self
            .keys()
            .into_iter()
            .filter(|key| key.starts_with(prefix))
            .collect();
        let mut listed = Vec::with_capacity(keys.len());
        for key in keys {
            listed.push(self.metadata(&key).await?);
        }
        Ok(listed)
    }

    async fn delete(&self, key: &str) -> StorageResult<()> {
        self.state.lock().unwrap().objects.remove(key);
        Ok(())
    }

    async fn signed_url(&self, key: &str, options: SignedUrlOptions) -> StorageResult<String> {
        if self.state.lock().unwrap().fail_signed_url {
            return Err(StorageError::Signing("injected signing failure".to_owned()));
        }
        self.state.lock().unwrap().signed.push(SignedCall {
            key: key.to_owned(),
            method: options.method,
            ttl: options.expires_in_seconds,
        });
        Ok(format!(
            "memory://{key}?ttl={}",
            options.expires_in_seconds
        ))
    }
}

// ---------------------------------------------------------------------------
// Audit capture, fake hooks, and the recording sole-owner guard
// ---------------------------------------------------------------------------

#[derive(Debug, Default)]
struct CapturingAudit {
    events: Mutex<Vec<AuditEvent>>,
    failing: Mutex<bool>,
}

impl CapturingAudit {
    fn clear(&self) {
        self.events.lock().unwrap().clear();
    }

    fn actions(&self) -> Vec<String> {
        self.events
            .lock()
            .unwrap()
            .iter()
            .map(|event| event.action.clone())
            .collect()
    }

    fn set_failing(&self, failing: bool) {
        *self.failing.lock().unwrap() = failing;
    }

    fn events_named(&self, action: &str) -> Vec<AuditEvent> {
        self.events
            .lock()
            .unwrap()
            .iter()
            .filter(|event| event.action == action)
            .cloned()
            .collect()
    }
}

#[async_trait]
impl AuditHook for CapturingAudit {
    fn name(&self) -> &'static str {
        "privacy.test.capture"
    }

    async fn record(&self, event: &AuditEvent) -> Result<(), AuditError> {
        if *self.failing.lock().unwrap() {
            return Err(AuditError::HookFailed {
                hook: self.name().to_owned(),
                message: "injected audit sink failure".to_owned(),
            });
        }
        self.events.lock().unwrap().push(event.clone());
        Ok(())
    }
}

#[derive(Debug, Clone, Default)]
struct Calls {
    entries: Arc<Mutex<Vec<String>>>,
}

impl Calls {
    fn record(&self, call: impl Into<String>) {
        self.entries.lock().unwrap().push(call.into());
    }

    fn snapshot(&self) -> Vec<String> {
        self.entries.lock().unwrap().clone()
    }
}

struct FakeHook {
    module_id: &'static str,
    export: Value,
    delete: PrivacyOperationReport,
    anonymize: PrivacyOperationReport,
    fail_on: Option<&'static str>,
    calls: Calls,
}

impl FakeHook {
    fn new(module_id: &'static str, export: Value) -> Self {
        Self {
            module_id,
            export,
            delete: PrivacyOperationReport {
                module_id: module_id.to_owned(),
                records_affected: 2,
                retained_reason: None,
            },
            anonymize: PrivacyOperationReport {
                module_id: module_id.to_owned(),
                records_affected: 2,
                retained_reason: None,
            },
            fail_on: None,
            calls: Calls::default(),
        }
    }

    fn retaining(mut self, reason: &str, records_affected: u64) -> Self {
        self.delete = PrivacyOperationReport {
            module_id: self.module_id.to_owned(),
            records_affected,
            retained_reason: Some(reason.to_owned()),
        };
        self
    }

    fn failing(mut self, operation: &'static str) -> Self {
        self.fail_on = Some(operation);
        self
    }

    fn calls(&self) -> Calls {
        self.calls.clone()
    }

    fn failure(&self, operation: &'static str) -> PrivacyError {
        PrivacyError::HookFailed {
            module_id: self.module_id.to_owned(),
            operation,
            message:
                "hook exploded: access_token=at_secret password_hash:$argon2id$leak retry=manual"
                    .to_owned(),
        }
    }
}

#[async_trait]
impl PrivacyHook for FakeHook {
    fn module_id(&self) -> &'static str {
        self.module_id
    }

    async fn export(&self, _subject: &PrivacySubject) -> Result<PrivacyExportBundle, PrivacyError> {
        self.calls.record(format!("{}:export", self.module_id));
        if self.fail_on == Some("export") {
            return Err(self.failure("export"));
        }
        Ok(PrivacyExportBundle {
            module_id: self.module_id.to_owned(),
            records: self.export.clone(),
        })
    }

    async fn delete(&self, _subject: &PrivacySubject) -> Result<PrivacyOperationReport, PrivacyError> {
        self.calls.record(format!("{}:delete", self.module_id));
        if self.fail_on == Some("delete") {
            return Err(self.failure("delete"));
        }
        Ok(self.delete.clone())
    }

    async fn anonymize(
        &self,
        _subject: &PrivacySubject,
    ) -> Result<PrivacyOperationReport, PrivacyError> {
        self.calls.record(format!("{}:anonymize", self.module_id));
        if self.fail_on == Some("anonymize") {
            return Err(self.failure("anonymize"));
        }
        Ok(self.anonymize.clone())
    }
}

#[derive(Debug, Clone, Default)]
struct RecordingGuard {
    blocks: Vec<SoleOwnerBlock>,
    checks: Arc<Mutex<u32>>,
}

impl RecordingGuard {
    fn blocking(blocks: Vec<SoleOwnerBlock>) -> Self {
        Self {
            blocks,
            checks: Arc::new(Mutex::new(0)),
        }
    }

    fn checks(&self) -> u32 {
        *self.checks.lock().unwrap()
    }
}

#[async_trait]
impl SoleOwnerGuard for RecordingGuard {
    async fn check_sole_owner(
        &self,
        _subject: &PrivacySubject,
    ) -> Result<Vec<SoleOwnerBlock>, PrivacyServiceError> {
        *self.checks.lock().unwrap() += 1;
        Ok(self.blocks.clone())
    }
}

// ---------------------------------------------------------------------------
// Harness
// ---------------------------------------------------------------------------

struct Harness {
    app: Application,
    service: PrivacyService,
    storage: MemoryStorage,
    audit: Arc<CapturingAudit>,
}

impl Harness {
    fn new(
        hooks: Vec<Arc<dyn PrivacyHook>>,
        guard: Arc<dyn SoleOwnerGuard>,
        config: PrivacyConfig,
    ) -> Self {
        let storage = MemoryStorage::default();
        let audit = Arc::new(CapturingAudit::default());

        let mut audit_registry = AuditRegistry::default();
        audit_registry.register(audit.clone());
        let mut privacy_registry = PrivacyRegistry::default();
        for hook in hooks {
            privacy_registry.register(hook);
        }

        let service = PrivacyService::new(
            privacy_registry,
            audit_registry,
            PrivacyStorage::new(storage.clone()),
            guard,
            config,
        );
        let app = base_builder(service.clone()).create();
        Self {
            app,
            service,
            storage,
            audit,
        }
    }

    async fn prepare(&self) {
        ensure_ready(&self.app).await;
        reset_privacy_data(&self.app).await;
        self.audit.clear();
    }
}

// ---------------------------------------------------------------------------
// Assertions helpers
// ---------------------------------------------------------------------------

fn assert_absent(rendered: &str, needles: &[&str]) {
    for needle in needles {
        assert!(!rendered.contains(needle), "`{needle}` leaked: {rendered}");
    }
}

fn export_key(account: AccountId, user: UserId, request_id: &str) -> String {
    format!("tenants/{account}/privacy-exports/{user}/{request_id}.json")
}

fn auth_export_fixture() -> Value {
    json!({
        "user": {
            "id": "u-1",
            "email": "ada@example.test",
            "name": "Ada Lovelace",
            "two_factor_enabled": true,
            "password_hash": "$argon2id$leak",
            "remember_token": "remember-live",
            "two_factor_secret": "TOTPSECRET",
            "recovery_codes": ["recovery-one", "recovery-two"],
            "access_token": "access-live",
            "session_payload": { "id": "s-1" }
        },
        "sessions": [
            {
                "id": "s-1",
                "token_hash": "hash-live",
                "ip_address": "203.0.113.9",
                "user_agent": "KitTest/1.0"
            }
        ]
    })
}

fn billing_export_fixture() -> Value {
    json!({
        "customers": [
            {
                "id": "c-1",
                "provider": "stripe",
                "hasTaxId": true,
                "has_tax_id": true,
                "payer_name_encrypted": "ENC-PAYER",
                "hasPayerName": true,
                "hasPhone": false,
                "hasBillingAddress": true
            }
        ]
    })
}

// ---------------------------------------------------------------------------
// Scenario 1: fail-closed RLS and tenant isolation
// ---------------------------------------------------------------------------

async fn seeded_counts(account: AccountId) -> (i64, i64, i64) {
    with_tenant_tx(account, async |tx| {
        let exports = db::query!(tx, "SELECT count(*) FROM privacy_export_requests")
            .scalar::<i64>()
            .await?
            .unwrap_or(0);
        let deletions = db::query!(tx, "SELECT count(*) FROM privacy_deletion_requests")
            .scalar::<i64>()
            .await?
            .unwrap_or(0);
        let consents = db::query!(tx, "SELECT count(*) FROM privacy_consents")
            .scalar::<i64>()
            .await?
            .unwrap_or(0);
        Ok((exports, deletions, consents))
    })
    .await
    .expect("tenant-scoped counts")
}

#[tokio::test]
async fn scenario_01_rls_is_fail_closed_and_tenant_isolated() {
    let _lock = PG_LOCK.lock().await;
    let harness = Harness::new(
        Vec::new(),
        Arc::new(NoopSoleOwnerGuard),
        PrivacyConfig::default(),
    );
    harness.prepare().await;
    let app = &harness.app;

    // `app_user` never reads the migrator's ledger.
    let denied = app
        .scope(async || {
            let app_connection = db::connection("app").expect("app connection");
            app_connection
                .query("SELECT count(*) FROM migrations")
                .scalar::<i64>()
                .await
                .expect_err("app_user must not read the migrations ledger")
        })
        .await;
    let denied_text = denied.to_string();
    assert!(
        denied_text.contains("42501") || denied_text.to_lowercase().contains("permission denied"),
        "{denied_text}"
    );

    // RLS is enabled and forced on all three tables.
    let metadata = app
        .scope(async || {
            let admin = db::connection("admin").expect("admin connection");
            admin
                .query(
                    "SELECT c.relname, c.relrowsecurity, c.relforcerowsecurity
                     FROM pg_class c
                     JOIN pg_namespace n ON n.oid = c.relnamespace
                     WHERE n.nspname = 'public'
                       AND c.relname IN (
                           'privacy_export_requests',
                           'privacy_deletion_requests',
                           'privacy_consents'
                       )
                     ORDER BY c.relname",
                )
                .select_as::<RlsRow>()
                .await
                .expect("rls metadata")
        })
        .await;
    assert_eq!(metadata.len(), 3, "{metadata:?}");
    for row in &metadata {
        assert!(row.relrowsecurity, "{} must ENABLE RLS", row.relname);
        assert!(row.relforcerowsecurity, "{} must FORCE RLS", row.relname);
    }

    let account_a = AccountId::new();
    let account_b = AccountId::new();
    let user = UserId::new();

    app.scope(async move || {
        let admin = db::connection("admin").expect("admin connection");
        for (account, purpose) in [(account_a, "analytics_a"), (account_b, "analytics_b")] {
            let statements = [
                format!(
                    "INSERT INTO privacy_export_requests (id, account_id, user_id, scope, status)
                     VALUES ('{}', '{account}', '{user}', 'account', 'completed')",
                    Uuid::now_v7()
                ),
                format!(
                    "INSERT INTO privacy_deletion_requests (id, account_id, user_id, mode, scope, status)
                     VALUES ('{}', '{account}', '{user}', 'delete', 'account', 'completed')",
                    Uuid::now_v7()
                ),
                format!(
                    "INSERT INTO privacy_consents (id, account_id, user_id, purpose, policy_version, status)
                     VALUES ('{}', '{account}', '{user}', '{purpose}', 'v1', 'granted')",
                    Uuid::now_v7()
                ),
            ];
            for statement in statements {
                admin
                    .query(AssertSqlSafe(statement))
                    .statement()
                    .await
                    .expect("seed privacy rows as migrator");
            }
        }
    })
    .await;

    // Tenant A sees exactly its own rows; the unscoped role sees none.
    assert_eq!(
        app.scope(async || seeded_counts(account_a).await).await,
        (1, 1, 1)
    );
    assert_eq!(
        app.scope(async || seeded_counts(account_b).await).await,
        (1, 1, 1)
    );

    let unscoped = app
        .scope(async || {
            let app_connection = db::connection("app").expect("app connection");
            app_connection
                .query(
                    "SELECT (SELECT count(*) FROM privacy_export_requests)
                          + (SELECT count(*) FROM privacy_deletion_requests)
                          + (SELECT count(*) FROM privacy_consents)",
                )
                .scalar::<i64>()
                .await
                .expect("unscoped count")
                .unwrap_or(-1)
        })
        .await;
    assert_eq!(unscoped, 0, "RLS must hide every row without a tenant");

    // A cross-tenant write is refused by the WITH CHECK clause.
    let cross = app
        .scope(async move || {
            with_tenant_tx(account_a, async move |tx| {
                let id = Uuid::now_v7();
                let account = account_b.as_uuid();
                let user = user.as_uuid();
                db::query!(
                    tx,
                    "INSERT INTO privacy_consents (id, account_id, user_id, purpose, policy_version, status)
                     VALUES ({id}, {account}, {user}, 'cross', 'v1', 'granted')"
                )
                .statement()
                .await?;
                Ok(())
            })
            .await
        })
        .await;
    assert!(cross.is_err(), "RLS must refuse a cross-tenant insert");

    // Cross-tenant UPDATE and DELETE affect zero rows on every privacy table.
    let cross_mutations = app
        .scope(async move || {
            with_tenant_tx(account_a, async move |tx| {
                let target = account_b.as_uuid();
                let export_updated = db::query!(
                    tx,
                    "UPDATE privacy_export_requests SET updated_at = now() WHERE account_id = {target}"
                )
                .update()
                .await?;
                let export_deleted = db::query!(
                    tx,
                    "DELETE FROM privacy_export_requests WHERE account_id = {target}"
                )
                .delete()
                .await?;
                let deletion_updated = db::query!(
                    tx,
                    "UPDATE privacy_deletion_requests SET updated_at = now() WHERE account_id = {target}"
                )
                .update()
                .await?;
                let deletion_deleted = db::query!(
                    tx,
                    "DELETE FROM privacy_deletion_requests WHERE account_id = {target}"
                )
                .delete()
                .await?;
                let consent_updated = db::query!(
                    tx,
                    "UPDATE privacy_consents SET updated_at = now() WHERE account_id = {target}"
                )
                .update()
                .await?;
                let consent_deleted = db::query!(
                    tx,
                    "DELETE FROM privacy_consents WHERE account_id = {target}"
                )
                .delete()
                .await?;
                Ok([
                    export_updated,
                    export_deleted,
                    deletion_updated,
                    deletion_deleted,
                    consent_updated,
                    consent_deleted,
                ])
            })
            .await
        })
        .await
        .expect("cross-tenant mutations run under RLS");
    assert_eq!(
        cross_mutations,
        [0, 0, 0, 0, 0, 0],
        "cross-tenant UPDATE/DELETE must affect zero rows on all three tables"
    );
    assert_eq!(
        app.scope(async || seeded_counts(account_b).await).await,
        (1, 1, 1),
        "tenant B rows must survive cross-tenant mutations"
    );

    // Both storage constructors compose with `TenantScopedStorage`.
    let driver = MemoryStorage::default();
    let from_arc = PrivacyStorage::from_arc(Arc::new(driver));
    let scoped = kit_core::storage::TenantScopedStorage::new(account_a, from_arc.clone());
    assert_eq!(scoped.account_id(), account_a.to_string());
    let debug = format!("{from_arc:?}");
    assert!(debug.contains("PrivacyStorage"), "{debug}");
    assert!(debug.contains("[dyn StorageDriver]"), "{debug}");
}

#[derive(Debug, db::FromRow)]
struct ConsentContactRow {
    ip_address: Option<String>,
    user_agent: Option<String>,
}

#[derive(Debug, db::FromRow)]
struct RlsRow {
    relname: String,
    relrowsecurity: bool,
    relforcerowsecurity: bool,
}

// ---------------------------------------------------------------------------
// Scenario 2: export orchestration sanitizes, stores privately, and signs
// ---------------------------------------------------------------------------

#[tokio::test]
async fn scenario_02_export_orchestration_sanitizes_and_signs() {
    let _lock = PG_LOCK.lock().await;
    let auth = FakeHook::new("auth", auth_export_fixture());
    let auth_calls = auth.calls();
    let billing = FakeHook::new("billing", billing_export_fixture());
    let billing_calls = billing.calls();
    let harness = Harness::new(
        vec![Arc::new(auth), Arc::new(billing)],
        Arc::new(NoopSoleOwnerGuard),
        PrivacyConfig::default(),
    );
    harness.prepare().await;
    let app = &harness.app;
    let account = AccountId::new();
    let user = UserId::new();

    let completed = app
        .scope(async || harness.service.request_export(account, user, true).await)
        .await
        .expect("export completes");

    assert_eq!(auth_calls.snapshot(), ["auth:export"]);
    assert_eq!(billing_calls.snapshot(), ["billing:export"]);

    let request = &completed.request;
    assert_eq!(request.status, PrivacyExportStatusDto::Completed);
    assert_eq!(request.scope, "account");
    assert_eq!(request.redacted_field_count, 8);
    assert_eq!(
        request.modules_exported,
        ["auth".to_owned(), "billing".to_owned()]
    );

    let key = export_key(account, user, &request.id);
    assert_eq!(harness.storage.keys(), std::slice::from_ref(&key));
    let object = harness.storage.object(&key).expect("stored export object");
    assert_eq!(object.content_type.as_deref(), Some("application/json"));

    let document: Value = serde_json::from_slice(&object.body).expect("export document");
    let rendered = document.to_string();
    assert_absent(
        &rendered,
        &[
            "argon2id",
            "remember-live",
            "TOTPSECRET",
            "recovery-one",
            "access-live",
            "hash-live",
            "ENC-PAYER",
            "password_hash",
            "session_payload",
        ],
    );
    assert_eq!(document["schemaVersion"], json!(1));
    assert_eq!(document["requestId"], json!(request.id));
    assert_eq!(document["redactedFieldCount"], json!(8));
    assert_eq!(document["subject"]["userId"], json!(user.to_string()));
    assert_eq!(document["subject"]["accountId"], json!(account.to_string()));
    assert_eq!(document["subject"]["scope"], json!("account"));

    let auth_records = &document["modules"][0]["records"];
    assert_eq!(auth_records["user"]["two_factor_enabled"], json!(true));
    assert_eq!(auth_records["user"]["email"], json!("ada@example.test"));
    assert!(auth_records["user"]["password_hash"].is_null());
    assert_eq!(
        auth_records["sessions"][0]["ip_address"],
        json!("203.0.113.9")
    );
    let billing_records = &document["modules"][1]["records"];
    assert_eq!(billing_records["customers"][0]["hasTaxId"], json!(true));
    assert_eq!(billing_records["customers"][0]["hasPayerName"], json!(true));
    assert!(billing_records["customers"][0]["payer_name_encrypted"].is_null());

    let digest = hex::encode(Sha256::digest(&object.body));
    assert_eq!(request.sha256_hex.as_deref(), Some(digest.as_str()));
    assert_eq!(
        request.size_bytes,
        Some(u64::try_from(object.body.len()).unwrap_or_default())
    );

    // A short-lived signed GET URL, clamped to the configured TTL.
    let signed = harness.storage.signed_calls();
    assert_eq!(signed.len(), 1);
    assert_eq!(signed[0].method, SignedUrlMethod::Get);
    assert_eq!(signed[0].ttl, PrivacyConfig::default().export_url_ttl_secs);
    assert_eq!(signed[0].key, key);
    assert!(completed.download_url.starts_with("memory://tenants/"));
    assert!(completed.download_expires_at > kit_core::i18n::IsoDateTime::now());

    // The completed event carries identifiers and counters only.
    let completed_events = harness.audit.events_named(AUDIT_EXPORT_COMPLETED);
    assert_eq!(completed_events.len(), 1);
    let metadata = &completed_events[0].metadata;
    let mut keys: Vec<&str> = metadata
        .as_object()
        .expect("metadata object")
        .keys()
        .map(String::as_str)
        .collect();
    keys.sort_unstable();
    assert_eq!(
        keys,
        [
            "module_count",
            "redacted_field_count",
            "request_id",
            "scope",
            "sha256_hex",
            "size_bytes"
        ]
    );
    assert_absent(
        &metadata.to_string(),
        &["ada@example.test", "access-live", "TOTPSECRET", "203.0.113.9"],
    );
    assert_eq!(completed_events[0].actor_id, Some(user));
    assert_eq!(completed_events[0].account_id, Some(account));

    // Re-issuing mints a fresh URL and records the issue event.
    let reissued = app
        .scope(async || {
            harness
                .service
                .issue_export_download_url(account, user, Uuid::parse_str(&request.id).unwrap())
                .await
        })
        .await
        .expect("download URL re-issued");
    assert_eq!(reissued.request.id, request.id);
    assert_eq!(harness.storage.signed_calls().len(), 2);
    assert_eq!(
        harness
            .audit
            .events_named(AUDIT_EXPORT_DOWNLOAD_URL_ISSUED)
            .len(),
        1
    );

    // Foreign subjects cannot re-issue: RLS plus the subject check hide the row.
    let foreign_account = AccountId::new();
    let foreign_user = UserId::new();
    let foreign = app
        .scope(async || {
            harness
                .service
                .issue_export_download_url(
                    foreign_account,
                    user,
                    Uuid::parse_str(&request.id).unwrap(),
                )
                .await
        })
        .await
        .expect_err("foreign account must not download the export");
    assert!(matches!(foreign, PrivacyServiceError::NotFound(_)), "{foreign:?}");
    let foreign = app
        .scope(async || {
            harness
                .service
                .issue_export_download_url(
                    account,
                    foreign_user,
                    Uuid::parse_str(&request.id).unwrap(),
                )
                .await
        })
        .await
        .expect_err("foreign user must not download the export");
    assert!(matches!(foreign, PrivacyServiceError::NotFound(_)), "{foreign:?}");

    // An expired export is marked expired and refused.
    app.scope(async || {
        let admin = db::connection("admin").expect("admin connection");
        admin
            .query(AssertSqlSafe(format!(
                "UPDATE privacy_export_requests SET expires_at = now() - interval '1 hour'
                 WHERE id = '{}'",
                request.id
            )))
            .statement()
            .await
            .expect("expire export");
    })
    .await;
    let expired = app
        .scope(async || {
            harness
                .service
                .issue_export_download_url(account, user, Uuid::parse_str(&request.id).unwrap())
                .await
        })
        .await
        .expect_err("expired export must not be downloadable");
    assert!(
        matches!(expired, PrivacyServiceError::ExportExpired(_)),
        "{expired:?}"
    );
    let listed = app
        .scope(async || harness.service.list_exports(account, user).await)
        .await
        .expect("list exports");
    assert_eq!(listed[0].status, PrivacyExportStatusDto::Expired);

    // A failing hook marks the row failed and emits the failure event.
    let failing = FakeHook::new("auth", auth_export_fixture()).failing("export");
    let failing_calls = failing.calls();
    let harness = Harness::new(
        vec![Arc::new(failing)],
        Arc::new(NoopSoleOwnerGuard),
        PrivacyConfig::default(),
    );
    harness.prepare().await;
    let app = &harness.app;
    let failure = app
        .scope(async || harness.service.request_export(account, user, true).await)
        .await
        .expect_err("failing export must surface the hook error");
    assert!(matches!(failure, PrivacyServiceError::Hook(_)), "{failure:?}");
    assert_eq!(failing_calls.snapshot(), ["auth:export"]);
    assert!(harness.storage.keys().is_empty());

    let failed = app
        .scope(async || harness.service.list_exports(account, user).await)
        .await
        .expect("list failed exports");
    assert_eq!(failed.len(), 1);
    assert_eq!(failed[0].status, PrivacyExportStatusDto::Failed);
    let message = failed[0].error_message.clone().expect("failure message");
    assert_absent(&message, &["at_secret", "argon2id"]);
    assert!(message.contains("access_token=[redacted]"), "{message}");
    assert_eq!(
        harness.audit.events_named(AUDIT_EXPORT_FAILED).len(),
        1,
        "{:?}",
        harness.audit.actions()
    );

    // Storage put failure marks the row failed with a sanitized message.
    let harness = Harness::new(
        vec![Arc::new(FakeHook::new("auth", auth_export_fixture()))],
        Arc::new(NoopSoleOwnerGuard),
        PrivacyConfig::default(),
    );
    harness.prepare().await;
    let app = &harness.app;
    harness.storage.set_fail_put(true);
    let put_failure = app
        .scope(async || harness.service.request_export(account, user, true).await)
        .await
        .expect_err("storage put failure must surface");
    assert!(
        matches!(put_failure, PrivacyServiceError::Storage(_)),
        "{put_failure:?}"
    );
    assert!(harness.storage.keys().is_empty(), "no object may remain");
    let rows = app
        .scope(async || harness.service.list_exports(account, user).await)
        .await
        .expect("list exports after put failure");
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].status, PrivacyExportStatusDto::Failed);
    assert!(rows[0].error_message.is_some());
    assert_eq!(harness.audit.events_named(AUDIT_EXPORT_FAILED).len(), 1);

    // Signing failure after a successful put deletes the staged object, marks
    // the row failed, and emits the failure event.
    let harness = Harness::new(
        vec![Arc::new(FakeHook::new("auth", auth_export_fixture()))],
        Arc::new(NoopSoleOwnerGuard),
        PrivacyConfig::default(),
    );
    harness.prepare().await;
    let app = &harness.app;
    harness.storage.set_fail_signed_url(true);
    let signing_failure = app
        .scope(async || harness.service.request_export(account, user, true).await)
        .await
        .expect_err("signing failure must surface");
    assert!(
        matches!(signing_failure, PrivacyServiceError::Storage(_)),
        "{signing_failure:?}"
    );
    assert!(
        harness.storage.keys().is_empty(),
        "the staged object must be deleted after a post-put failure"
    );
    let rows = app
        .scope(async || harness.service.list_exports(account, user).await)
        .await
        .expect("list exports after signing failure");
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].status, PrivacyExportStatusDto::Failed);
    let message = rows[0].error_message.clone().expect("failure message");
    assert!(message.contains("signing"), "{message}");
    assert_eq!(harness.audit.events_named(AUDIT_EXPORT_FAILED).len(), 1);

    // An audit-sink failure never masks a hook error.
    let failing_hook = FakeHook::new("auth", auth_export_fixture()).failing("export");
    let hook_calls = failing_hook.calls();
    let harness = Harness::new(
        vec![Arc::new(failing_hook)],
        Arc::new(NoopSoleOwnerGuard),
        PrivacyConfig::default(),
    );
    harness.prepare().await;
    let app = &harness.app;
    harness.audit.set_failing(true);
    let hook_failure = app
        .scope(async || harness.service.request_export(account, user, true).await)
        .await
        .expect_err("hook error must surface even when audit fails");
    assert!(
        matches!(hook_failure, PrivacyServiceError::Hook(_)),
        "{hook_failure:?}"
    );
    assert_eq!(hook_calls.snapshot(), ["auth:export"]);
    let rows = app
        .scope(async || harness.service.list_exports(account, user).await)
        .await
        .expect("list failed exports with audit down");
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].status, PrivacyExportStatusDto::Failed);
}

// ---------------------------------------------------------------------------
// Scenario 3: deletion, anonymization, retention, and refusal
// ---------------------------------------------------------------------------

#[tokio::test]
async fn scenario_03_deletion_and_anonymization_statuses() {
    let _lock = PG_LOCK.lock().await;

    // A fiscal retention notice keeps the request `retained`.
    let auth = FakeHook::new("auth", auth_export_fixture());
    let auth_calls = auth.calls();
    let billing = FakeHook::new("billing", billing_export_fixture())
        .retaining("invoices retained for 5 years under fiscal law", 4);
    let billing_calls = billing.calls();
    let harness = Harness::new(
        vec![Arc::new(auth), Arc::new(billing)],
        Arc::new(NoopSoleOwnerGuard),
        PrivacyConfig::default(),
    );
    harness.prepare().await;
    let app = &harness.app;
    let account = AccountId::new();
    let user = UserId::new();

    let retained = app
        .scope(async || {
            harness
                .service
                .request_deletion(
                    account,
                    user,
                    PrivacyDeletionModeDto::Delete,
                    PrivacyDeletionScopeDto::Account,
                    Some("account closure".to_owned()),
                )
                .await
        })
        .await
        .expect("retained deletion");
    assert_eq!(retained.status, PrivacyDeletionStatusDto::Retained);
    assert_eq!(retained.module_reports.len(), 2);
    assert_eq!(retained.retention_notices.len(), 1);
    assert_eq!(retained.retention_notices[0].module_id, "billing");
    assert!(retained.retention_notices[0].reason.contains("fiscal"));
    assert_eq!(retained.reason.as_deref(), Some("account closure"));
    assert!(retained.completed_at.is_some());
    assert_eq!(auth_calls.snapshot(), ["auth:delete"]);
    assert_eq!(billing_calls.snapshot(), ["billing:delete"]);
    let events = harness.audit.events_named(AUDIT_DELETION_COMPLETED);
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].metadata["status"], json!("retained"));
    assert_eq!(events[0].metadata["retention_notice_count"], json!(1));

    // Fresh hooks with no retention finish `completed` and anonymize in place.
    let anonymizing = FakeHook::new("tenancy", auth_export_fixture());
    let anonymizing_calls = anonymizing.calls();
    let harness = Harness::new(
        vec![Arc::new(anonymizing)],
        Arc::new(NoopSoleOwnerGuard),
        PrivacyConfig::default(),
    );
    harness.prepare().await;
    let app = &harness.app;
    let completed = app
        .scope(async || {
            harness
                .service
                .request_deletion(
                    account,
                    user,
                    PrivacyDeletionModeDto::Anonymize,
                    PrivacyDeletionScopeDto::Global,
                    None,
                )
                .await
        })
        .await
        .expect("completed anonymization");
    assert_eq!(completed.status, PrivacyDeletionStatusDto::Completed);
    assert!(completed.retention_notices.is_empty());
    assert_eq!(completed.scope, PrivacyDeletionScopeDto::Global);
    assert_eq!(anonymizing_calls.snapshot(), ["tenancy:anonymize"]);

    // A failing hook records `failed` and a sanitized message.
    let failing = FakeHook::new("tenancy", auth_export_fixture()).failing("delete");
    let harness = Harness::new(
        vec![Arc::new(failing)],
        Arc::new(NoopSoleOwnerGuard),
        PrivacyConfig::default(),
    );
    harness.prepare().await;
    let app = &harness.app;
    let failure = app
        .scope(async || {
            harness
                .service
                .request_deletion(
                    account,
                    user,
                    PrivacyDeletionModeDto::Delete,
                    PrivacyDeletionScopeDto::Account,
                    None,
                )
                .await
        })
        .await
        .expect_err("failing deletion");
    assert!(matches!(failure, PrivacyServiceError::Hook(_)), "{failure:?}");
    let listed = app
        .scope(async || harness.service.list_deletions(account, user).await)
        .await
        .expect("list deletions");
    assert_eq!(listed[0].status, PrivacyDeletionStatusDto::Failed);
    let message = listed[0].error_message.clone().expect("failure message");
    assert_absent(&message, &["at_secret", "argon2id"]);
    assert_eq!(
        harness.audit.events_named(AUDIT_DELETION_FAILED).len(),
        1,
        "{:?}",
        harness.audit.actions()
    );

    // Disabled self-service deletion is refused before any row or hook.
    let disabled = PrivacyConfig {
        allow_self_deletion: false,
        ..PrivacyConfig::default()
    };
    let hook = FakeHook::new("tenancy", auth_export_fixture());
    let hook_calls = hook.calls();
    let harness = Harness::new(vec![Arc::new(hook)], Arc::new(NoopSoleOwnerGuard), disabled);
    harness.prepare().await;
    let app = &harness.app;
    let forbidden = app
        .scope(async || {
            harness
                .service
                .request_deletion(
                    account,
                    user,
                    PrivacyDeletionModeDto::Delete,
                    PrivacyDeletionScopeDto::Account,
                    None,
                )
                .await
        })
        .await
        .expect_err("self-service deletion is disabled");
    assert!(
        matches!(forbidden, PrivacyServiceError::Forbidden(_)),
        "{forbidden:?}"
    );
    assert!(hook_calls.snapshot().is_empty());
    let listed = app
        .scope(async || harness.service.list_deletions(account, user).await)
        .await
        .expect("list deletions");
    assert!(listed.is_empty(), "{listed:?}");
}

// ---------------------------------------------------------------------------
// Scenario 4: sole-owner guard blocks before any hook runs
// ---------------------------------------------------------------------------

#[tokio::test]
async fn scenario_04_sole_owner_guard_blocks_before_hooks() {
    let _lock = PG_LOCK.lock().await;
    let account = AccountId::new();
    let user = UserId::new();

    let hook = FakeHook::new("tenancy", auth_export_fixture());
    let hook_calls = hook.calls();
    let guard = RecordingGuard::blocking(vec![SoleOwnerBlock::new(
        account,
        Some("Acme".to_owned()),
        2,
    )]);
    let harness = Harness::new(
        vec![Arc::new(hook)],
        Arc::new(guard.clone()),
        PrivacyConfig::default(),
    );
    harness.prepare().await;
    let app = &harness.app;

    let blocked = app
        .scope(async || {
            harness
                .service
                .request_deletion(
                    account,
                    user,
                    PrivacyDeletionModeDto::Delete,
                    PrivacyDeletionScopeDto::Account,
                    None,
                )
                .await
        })
        .await
        .expect_err("sole owner is blocked");
    match &blocked {
        PrivacyServiceError::SoleOwnerBlocked(blocks) => {
            assert_eq!(blocks.len(), 1);
            assert_eq!(blocks[0].account_id, account);
            assert_eq!(blocks[0].member_count, 2);
            assert_eq!(blocks[0].reason, SOLE_OWNER_REASON);
        }
        other => panic!("unexpected error: {other:?}"),
    }
    assert!(hook_calls.snapshot().is_empty(), "no hook may run");
    assert_eq!(guard.checks(), 1);

    let listed = app
        .scope(async || harness.service.list_deletions(account, user).await)
        .await
        .expect("list deletions");
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].status, PrivacyDeletionStatusDto::BlockedSoleOwner);
    assert_eq!(listed[0].retention_notices.len(), 1);
    assert_eq!(
        harness.audit.events_named(AUDIT_DELETION_BLOCKED_SOLE_OWNER).len(),
        1
    );

    // The HTTP route answers 409 Conflict with the blocks.
    let response = app
        .post("/settings/privacy/deletions")
        .header("x-test-user-id", user.to_string())
        .header("x-account-id", account.to_string())
        .header("x-test-permissions", PERM_PRIVACY_DELETE)
        .json(json!({ "mode": "delete", "scope": "account" }))
        .await;
    response.assert_conflict();
    let payload = response.json();
    assert_eq!(payload["blocks"].as_array().map(Vec::len), Some(1));
    assert_eq!(payload["blocks"][0]["accountId"], json!(account.to_string()));
    assert!(
        hook_calls.snapshot().is_empty(),
        "the HTTP route must not run hooks"
    );

    // The real PostgreSQL guard reads accounts/account_memberships, with
    // account_memberships protected by fail-closed tenant RLS.
    create_standin_tenancy(app).await;

    let guard = PostgresSoleOwnerGuard::new();
    // No organization: nothing to block.
    let none = app
        .scope(async || {
            guard
                .check_sole_owner(&PrivacySubject {
                    user_id: user,
                    account_id: Some(account),
                })
                .await
        })
        .await
        .expect("guard without organizations");
    assert!(none.is_empty(), "{none:?}");

    // Sole owner of an organization with another member blocks.
    app.scope(async move || {
        let admin = db::connection("admin").expect("admin connection");
        let org = Uuid::now_v7();
        let other = Uuid::now_v7();
        let statements = [
            format!(
                "INSERT INTO accounts (id, name, kind, owner_user_id)
                 VALUES ('{org}', 'Acme', 'organization', '{user}')"
            ),
            format!(
                "INSERT INTO accounts (id, name, kind, owner_user_id)
                 VALUES ('{}', 'Ada Personal', 'personal', '{user}')",
                Uuid::now_v7()
            ),
            format!(
                "INSERT INTO account_memberships (id, account_id, user_id, role)
                 VALUES ('{}', '{org}', '{user}', 'owner')",
                Uuid::now_v7()
            ),
            format!(
                "INSERT INTO account_memberships (id, account_id, user_id, role)
                 VALUES ('{}', '{org}', '{other}', 'member')",
                Uuid::now_v7()
            ),
        ];
        for statement in statements {
            admin
                .query(AssertSqlSafe(statement))
                .statement()
                .await
                .expect("seed organizations");
        }
        org
    })
    .await;

    let blocks = app
        .scope(async || {
            guard
                .check_sole_owner(&PrivacySubject {
                    user_id: user,
                    account_id: None,
                })
                .await
        })
        .await
        .expect("guard blocks the sole owner");
    assert_eq!(blocks.len(), 1, "{blocks:?}");
    assert_eq!(blocks[0].member_count, 1);
    assert_eq!(blocks[0].account_name.as_deref(), Some("Acme"));
    assert!(blocks[0].reason.contains("sole owner"));

    // Another delete-capable member removes the block.
    app.scope(async move || {
        let admin = db::connection("admin").expect("admin connection");
        let sql = format!(
            "INSERT INTO account_memberships (id, account_id, user_id, role)
             VALUES ('{}', (SELECT id FROM accounts WHERE kind = 'organization' AND owner_user_id = '{}' LIMIT 1), '{}', 'admin')",
            Uuid::now_v7(),
            user,
            Uuid::now_v7()
        );
        admin
            .query(AssertSqlSafe(sql))
            .statement()
            .await
            .expect("add another admin");
    })
    .await;
    let blocks = app
        .scope(async || {
            guard
                .check_sole_owner(&PrivacySubject {
                    user_id: user,
                    account_id: None,
                })
                .await
        })
        .await
        .expect("guard allows ownership transfer");
    assert!(blocks.is_empty(), "{blocks:?}");

    // The stand-in membership table is fail-closed under RLS: unscoped reads
    // return no rows while the SECURITY DEFINER helper resolves the user's
    // accounts before a tenant GUC is bound.
    let unscoped_memberships = app
        .scope(async || {
            let app_connection = db::connection("app").expect("app connection");
            app_connection
                .query("SELECT count(*) FROM account_memberships")
                .scalar::<i64>()
                .await
                .expect("unscoped membership count")
                .unwrap_or(-1)
        })
        .await;
    assert_eq!(unscoped_memberships, 0, "RLS must hide memberships without a tenant");
    let resolved_memberships = app
        .scope(async move || {
            let app_connection = db::connection("app").expect("app connection");
            app_connection
                .query(AssertSqlSafe(format!(
                    "SELECT count(*) FROM app_user_memberships('{user}')"
                )))
                .scalar::<i64>()
                .await
                .expect("security definer memberships")
                .unwrap_or(-1)
        })
        .await;
    assert_eq!(resolved_memberships, 1, "function resolves the user's membership");

    // Audit-sink failure never masks a sole-owner refusal: the guard block
    // still returns SoleOwnerBlocked and the HTTP route still answers 409.
    harness.audit.set_failing(true);
    let blocked_with_bad_audit = app
        .scope(async || {
            harness
                .service
                .request_deletion(
                    account,
                    user,
                    PrivacyDeletionModeDto::Delete,
                    PrivacyDeletionScopeDto::Account,
                    None,
                )
                .await
        })
        .await
        .expect_err("audit failure must not mask the sole-owner refusal");
    assert!(
        matches!(blocked_with_bad_audit, PrivacyServiceError::SoleOwnerBlocked(_)),
        "{blocked_with_bad_audit:?}"
    );
    let blocked_response = app
        .post("/settings/privacy/deletions")
        .header("x-test-user-id", user.to_string())
        .header("x-account-id", account.to_string())
        .header("x-test-permissions", PERM_PRIVACY_DELETE)
        .json(json!({ "mode": "delete", "scope": "account" }))
        .await;
    blocked_response.assert_conflict();
    let blocked_rows = app
        .scope(async || harness.service.list_deletions(account, user).await)
        .await
        .expect("list blocked deletions");
    assert_eq!(blocked_rows.len(), 4, "{blocked_rows:?}");
    assert!(
        blocked_rows
            .iter()
            .all(|row| row.status == PrivacyDeletionStatusDto::BlockedSoleOwner),
        "{blocked_rows:?}"
    );
    harness.audit.set_failing(false);

    drop_standin_tenancy(app).await;
}

// ---------------------------------------------------------------------------
// Scenario 5: consent lifecycle and the module hook
// ---------------------------------------------------------------------------

#[tokio::test]
async fn scenario_05_consent_lifecycle_and_module_hook() {
    let _lock = PG_LOCK.lock().await;
    let harness = Harness::new(
        vec![Arc::new(PrivacyModuleHook::new())],
        Arc::new(NoopSoleOwnerGuard),
        PrivacyConfig::default(),
    );
    harness.prepare().await;
    let app = &harness.app;
    let account = AccountId::new();
    let other_account = AccountId::new();
    let user = UserId::new();

    let mut input = RecordConsentInput::new("marketing_email", "2026-01");
    input.source = Some("settings".to_owned());
    input.ip_address = Some("203.0.113.7".to_owned());
    input.user_agent = Some("KitTest/1.0".to_owned());
    input.metadata = json!({ "channel": "web" });

    let granted = app
        .scope(async || {
            harness
                .service
                .record_consent(account, user, input.clone())
                .await
        })
        .await
        .expect("consent granted");
    assert_eq!(granted.status, PrivacyConsentStatusDto::Granted);
    assert_eq!(granted.policy_version, "2026-01");
    assert_eq!(granted.metadata["channel"], json!("web"));

    // Re-granting the same policy version is idempotent and silent.
    let again = app
        .scope(async || {
            harness
                .service
                .record_consent(account, user, input.clone())
                .await
        })
        .await
        .expect("idempotent re-grant");
    assert_eq!(again.id, granted.id);
    assert_eq!(
        harness.audit.events_named(AUDIT_CONSENT_GRANTED).len(),
        1,
        "{:?}",
        harness.audit.actions()
    );

    // A new policy version supersedes the active row.
    let mut upgraded = input.clone();
    upgraded.policy_version = "2026-02".to_owned();
    let upgraded = app
        .scope(async || harness.service.record_consent(account, user, upgraded).await)
        .await
        .expect("policy upgrade");
    assert_ne!(upgraded.id, granted.id);

    let listed = app
        .scope(async || harness.service.list_consents(account, user).await)
        .await
        .expect("list consents");
    assert_eq!(listed.len(), 2);
    let withdrawn = listed
        .iter()
        .find(|consent| consent.id == granted.id)
        .expect("superseded row");
    assert_eq!(withdrawn.status, PrivacyConsentStatusDto::Withdrawn);
    assert!(withdrawn.withdrawn_at.is_some());
    assert_eq!(
        harness.audit.events_named(AUDIT_CONSENT_GRANTED).len(),
        2
    );

    // Withdraw, then refuse a second withdrawal.
    let withdrawn = app
        .scope(async || {
            harness
                .service
                .withdraw_consent(account, user, "marketing_email")
                .await
        })
        .await
        .expect("consent withdrawn");
    assert_eq!(withdrawn.status, PrivacyConsentStatusDto::Withdrawn);
    assert_eq!(
        harness.audit.events_named(AUDIT_CONSENT_WITHDRAWN).len(),
        1
    );
    let missing = app
        .scope(async || {
            harness
                .service
                .withdraw_consent(account, user, "marketing_email")
                .await
        })
        .await
        .expect_err("nothing left to withdraw");
    assert!(matches!(missing, PrivacyServiceError::NotFound(_)), "{missing:?}");

    let regranted = app
        .scope(async || {
            harness
                .service
                .record_consent(account, user, input.clone())
                .await
        })
        .await
        .expect("re-grant after withdrawal");
    assert_eq!(regranted.status, PrivacyConsentStatusDto::Granted);
    assert_eq!(
        harness.audit.events_named(AUDIT_CONSENT_GRANTED).len(),
        3
    );

    // Consent tokens are trimmed before persistence and lookup.
    let trim_user = UserId::new();
    let mut trimmed_input = RecordConsentInput::new("  policy_updates  ", " 2026-03 ");
    trimmed_input.ip_address = Some("203.0.113.8".to_owned());
    let trimmed = app
        .scope(async || {
            harness
                .service
                .record_consent(account, trim_user, trimmed_input.clone())
                .await
        })
        .await
        .expect("trimmed consent");
    assert_eq!(trimmed.purpose, "policy_updates");
    assert_eq!(trimmed.policy_version, "2026-03");
    let withdrawn_trimmed = app
        .scope(async || {
            harness
                .service
                .withdraw_consent(account, trim_user, "  policy_updates  ")
                .await
        })
        .await
        .expect("trimmed withdraw");
    assert_eq!(withdrawn_trimmed.id, trimmed.id);
    assert_eq!(withdrawn_trimmed.status, PrivacyConsentStatusDto::Withdrawn);

    // A concurrent duplicate grant is reconciled idempotently through the
    // unique active-consent index instead of surfacing a database error.
    let concurrent_user = UserId::new();
    let concurrent_input = RecordConsentInput::new("analytics", "2026-04");
    let (first, second) = app
        .scope(async || {
            let service = harness.service.clone();
            let input_a = concurrent_input.clone();
            let input_b = concurrent_input.clone();
            tokio::join!(
                service.record_consent(account, concurrent_user, input_a),
                service.record_consent(account, concurrent_user, input_b)
            )
        })
        .await;
    let first = first.expect("first concurrent consent");
    let second = second.expect("second concurrent consent");
    assert_eq!(first.id, second.id);
    assert_eq!(first.status, PrivacyConsentStatusDto::Granted);
    assert_eq!(second.status, PrivacyConsentStatusDto::Granted);
    let concurrent_rows = app
        .scope(async || harness.service.list_consents(account, concurrent_user).await)
        .await
        .expect("concurrent consent rows");
    assert_eq!(concurrent_rows.len(), 1, "{concurrent_rows:?}");

    // Consent history is tenant isolated.
    let other = app
        .scope(async || harness.service.list_consents(other_account, user).await)
        .await
        .expect("other tenant consents");
    assert!(other.is_empty(), "{other:?}");

    // The module hook exports consent history without requester metadata.
    let export = app
        .scope(async || harness.service.request_export(account, user, true).await)
        .await
        .expect("export includes consent history");
    let key = export_key(account, user, &export.request.id);
    let document: Value = serde_json::from_slice(
        &harness
            .storage
            .object(&key)
            .expect("stored export")
            .body,
    )
    .expect("export document");
    let consents = document["modules"][0]["records"]["consents"]
        .as_array()
        .expect("consent array")
        .clone();
    assert_eq!(consents.len(), 3, "{consents:?}");
    for consent in &consents {
        assert!(consent.get("ip_address").is_none(), "{consent}");
        assert!(consent.get("user_agent").is_none(), "{consent}");
        assert!(consent["purpose"].is_string());
    }

    // Anonymization scrubs the requester metadata and reports retention.
    let anonymized = app
        .scope(async || {
            harness
                .service
                .request_deletion(
                    account,
                    user,
                    PrivacyDeletionModeDto::Anonymize,
                    PrivacyDeletionScopeDto::Account,
                    None,
                )
                .await
        })
        .await
        .expect("consent anonymization");
    assert_eq!(anonymized.status, PrivacyDeletionStatusDto::Retained);
    assert_eq!(anonymized.module_reports[0].module_id, MODULE_ID);
    assert_eq!(anonymized.retention_notices.len(), 1);
    assert!(
        anonymized.retention_notices[0]
            .reason
            .contains("consent history retained")
    );

    let surviving = app
        .scope(async move || {
            let admin = db::connection("admin").expect("admin connection");
            admin
                .query(AssertSqlSafe(format!(
                    "SELECT count(*) FROM privacy_consents
                     WHERE account_id = '{account}' AND user_id = '{user}'
                       AND ip_address IS NOT NULL"
                )))
                .scalar::<i64>()
                .await
                .expect("count requester metadata")
                .unwrap_or(-1)
        })
        .await;
    assert_eq!(surviving, 0, "requester metadata must be scrubbed");
}

// ---------------------------------------------------------------------------
// Scenario 6: HTTP RBAC, provider boot, and TypeScript exports
// ---------------------------------------------------------------------------

#[tokio::test]
async fn scenario_06_http_rbac_provider_boot_and_types() {
    let _lock = PG_LOCK.lock().await;
    let harness = Harness::new(
        Vec::new(),
        Arc::new(NoopSoleOwnerGuard),
        PrivacyConfig::default(),
    );
    harness.prepare().await;
    let app = &harness.app;
    let account = AccountId::new();
    let user = UserId::new();

    // 401 without an actor.
    app.get("/settings/privacy").await.assert_unauthorized();

    // 403 without the permission, and 403 without a tenant.
    app.get("/settings/privacy")
        .header("x-test-user-id", user.to_string())
        .header("x-account-id", account.to_string())
        .await
        .assert_forbidden();
    app.get("/settings/privacy")
        .header("x-test-user-id", user.to_string())
        .header("x-test-permissions", PERM_PRIVACY_READ)
        .await
        .assert_forbidden();

    // 200 with the exact permission and a tenant: the page renders.
    let page = app
        .get("/settings/privacy")
        .header("x-test-user-id", user.to_string())
        .header("x-account-id", account.to_string())
        .header("x-test-permissions", PERM_PRIVACY_READ)
        .header("x-inertia", "true")
        .await;
    page.assert_ok();
    let payload = page.json();
    assert_eq!(payload["component"], json!("Settings/Privacy"));
    assert_eq!(payload["props"]["allowSelfDeletion"], json!(true));
    assert!(payload["props"]["exports"].is_array());

    // Export routes require `privacy.export`.
    app.post("/settings/privacy/exports")
        .header("x-test-user-id", user.to_string())
        .header("x-account-id", account.to_string())
        .header("x-test-permissions", PERM_PRIVACY_READ)
        .json(json!({}))
        .await
        .assert_forbidden();
    let export_response = app
        .post("/settings/privacy/exports")
        .header("x-test-user-id", user.to_string())
        .header("x-account-id", account.to_string())
        .header("x-test-permissions", PERM_PRIVACY_EXPORT)
        .json(json!({ "scope": "global" }))
        .await;
    export_response.assert_ok();
    assert_eq!(
        export_response.header("cache-control"),
        Some("private, no-store")
    );
    let export_id = export_response.json()["export"]["id"]
        .as_str()
        .expect("export id")
        .to_owned();
    let download_response = app
        .post(format!("/settings/privacy/exports/{export_id}/download-url"))
        .header("x-test-user-id", user.to_string())
        .header("x-account-id", account.to_string())
        .header("x-test-permissions", PERM_PRIVACY_EXPORT)
        .await;
    download_response.assert_ok();
    assert_eq!(
        download_response.header("cache-control"),
        Some("private, no-store")
    );
    app.get("/settings/privacy/exports")
        .header("x-test-user-id", user.to_string())
        .header("x-account-id", account.to_string())
        .header("x-test-permissions", PERM_PRIVACY_READ)
        .await
        .assert_ok();

    // Consent routes require `privacy.consent`.
    app.post("/settings/privacy/consents")
        .header("x-test-user-id", user.to_string())
        .header("x-account-id", account.to_string())
        .header("x-test-permissions", PERM_PRIVACY_READ)
        .json(json!({ "purpose": "analytics", "policy_version": "v1" }))
        .await
        .assert_forbidden();
    let consent = app
        .post("/settings/privacy/consents")
        .header("x-test-user-id", user.to_string())
        .header("x-account-id", account.to_string())
        .header("x-test-permissions", PERM_PRIVACY_CONSENT)
        .header("user-agent", "KitHttp/1.0")
        .json(json!({
            "purpose": "analytics",
            "policy_version": "v1",
            "ip_address": "203.0.113.11",
            "user_agent": "Spoofed/9.9",
            "metadata": { "channel": "web" }
        }))
        .await;
    consent.assert_ok();
    assert_eq!(consent.json()["consent"]["status"], json!("granted"));
    let consent_id = consent.json()["consent"]["id"]
        .as_str()
        .expect("consent id")
        .to_owned();
    let stored_contact = app
        .scope(async move || {
            let admin = db::connection("admin").expect("admin connection");
            admin
                .query(AssertSqlSafe(format!(
                    "SELECT ip_address, user_agent FROM privacy_consents WHERE id = '{consent_id}'"
                )))
                .select_one_as::<ConsentContactRow>()
                .await
                .expect("stored consent contact")
                .expect("consent row exists")
        })
        .await;
    assert_eq!(
        stored_contact.ip_address.as_deref(),
        Some("127.0.0.1"),
        "ip must come from the request, not the JSON body"
    );
    assert_eq!(
        stored_contact.user_agent.as_deref(),
        Some("KitHttp/1.0"),
        "user agent must come from the request header"
    );
    app.get("/settings/privacy/consents")
        .header("x-test-user-id", user.to_string())
        .header("x-account-id", account.to_string())
        .header("x-test-permissions", PERM_PRIVACY_READ)
        .await
        .assert_ok();
    app.delete("/settings/privacy/consents/analytics")
        .header("x-test-user-id", user.to_string())
        .header("x-account-id", account.to_string())
        .header("x-test-permissions", PERM_PRIVACY_CONSENT)
        .await
        .assert_ok();
    app.post("/settings/privacy/consents/withdraw")
        .header("x-test-user-id", user.to_string())
        .header("x-account-id", account.to_string())
        .header("x-test-permissions", PERM_PRIVACY_CONSENT)
        .json(json!({ "purpose": "analytics" }))
        .await
        .assert_not_found();

    // Deletion routes require `privacy.delete`.
    app.post("/settings/privacy/deletions")
        .header("x-test-user-id", user.to_string())
        .header("x-account-id", account.to_string())
        .header("x-test-permissions", PERM_PRIVACY_READ)
        .json(json!({ "mode": "delete", "scope": "account" }))
        .await
        .assert_forbidden();
    app.post("/settings/privacy/deletions")
        .header("x-test-user-id", user.to_string())
        .header("x-account-id", account.to_string())
        .header("x-test-permissions", PERM_PRIVACY_DELETE)
        .json(json!({ "mode": "anonymize", "scope": "account" }))
        .await
        .assert_ok();
    app.get("/settings/privacy/deletions")
        .header("x-test-user-id", user.to_string())
        .header("x-account-id", account.to_string())
        .header("x-test-permissions", PERM_PRIVACY_READ)
        .await
        .assert_ok();

    // Provider boot registers the module, permissions, nav, and page contract.
    let provider_app = Application::configure()
        .replace_env(Env::default())
        .with_config(|config, _| {
            config.cache.default = "memory".into();
            config.queue.default = "sync".into();
            config.database.default = "app".into();
            config.database.add_connection(
                "app",
                ConnectionConfig::new(app_db_url()).max_connections(2),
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
        .create();
    provider_app.boot().await.expect("privacy provider boots");
    let boot_state = provider_app.resolve::<KitCoreBootState>().await;
    assert_eq!(boot_state.count(), 1);
    assert!(
        provider_app
            .resolve::<ModuleRegistry>()
            .await
            .contains(MODULE_ID)
    );
    let permissions = provider_app.resolve::<PermissionRegistry>().await;
    for permission in PRIVACY_PERMISSIONS {
        assert!(permissions.contains(permission), "{permission}");
    }
    let navigation = provider_app.resolve::<NavigationRegistry>().await;
    let reader = ActorContext::authenticated(user, "Ada", "ada@example.test")
        .with_permissions([PERM_PRIVACY_READ]);
    let items = navigation.visible_for(&reader);
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].href, "/settings/privacy");
    let contracts = provider_app.resolve::<PageContractRegistry>().await;
    assert!(contracts.component("Settings/Privacy").is_some());
    let privacy = provider_app.resolve::<PrivacyRegistry>().await;
    assert_eq!(privacy.hooks().len(), 1);
    assert_eq!(privacy.hooks()[0].module_id(), MODULE_ID);

    // Type exports are deterministic, complete, and bigint-free.
    let first = TempDir::new().expect("first temp dir");
    let second = TempDir::new().expect("second temp dir");
    let first_files = export_privacy_types(first.path()).expect("first export");
    let second_files = export_privacy_types(second.path()).expect("second export");
    assert_eq!(first_files, second_files);
    for file in PRIVACY_TYPE_FILES {
        assert!(first_files.iter().any(|name| name == file), "{file}");
        let first_bytes = read_file(first.path(), file);
        let second_bytes = read_file(second.path(), file);
        assert_eq!(first_bytes, second_bytes, "{file} must be deterministic");
        assert!(!first_bytes.contains("bigint"), "{file} leaks bigint");
    }
    let barrel = read_file(first.path(), "privacy.ts");
    for file in PRIVACY_TYPE_FILES {
        let type_name = file.strip_suffix(".ts").expect("ts suffix");
        assert!(
            barrel.contains(&format!("export type {{ {type_name} }} from './{type_name}';")),
            "{type_name} missing from the barrel"
        );
    }
    assert!(first_files.iter().any(|name| name == "privacy.ts"));
}

// ---------------------------------------------------------------------------
// Scenario 7: hook-level sole-owner refusals with notices, and global scope
// resolution under real RLS across multiple accounts
// ---------------------------------------------------------------------------

#[tokio::test]
async fn scenario_07_sole_owner_hook_and_global_scope_under_rls() {
    let _lock = PG_LOCK.lock().await;

    // Hook-level sole-owner refusal combined with billing and privacy
    // retention notices still surfaces blocked_sole_owner and preserves every
    // report and notice on the recorded row.
    let tenancy_hook =
        FakeHook::new("tenancy", auth_export_fixture()).retaining(SOLE_OWNER_REASON, 0);
    let billing_hook = FakeHook::new("billing", billing_export_fixture())
        .retaining("invoices retained for 5 years under fiscal law", 4);
    let harness = Harness::new(
        vec![
            Arc::new(tenancy_hook),
            Arc::new(billing_hook),
            Arc::new(PrivacyModuleHook::new()),
        ],
        Arc::new(NoopSoleOwnerGuard),
        PrivacyConfig::default(),
    );
    harness.prepare().await;
    let app = &harness.app;
    let account = AccountId::new();
    let user = UserId::new();
    app.scope(async || {
        harness
            .service
            .record_consent(account, user, RecordConsentInput::new("marketing_email", "v1"))
            .await
    })
    .await
    .expect("seed consent for retention notice");

    let blocked = app
        .scope(async || {
            harness
                .service
                .request_deletion(
                    account,
                    user,
                    PrivacyDeletionModeDto::Delete,
                    PrivacyDeletionScopeDto::Account,
                    None,
                )
                .await
        })
        .await
        .expect_err("hook-level sole-owner refusal must block");
    match &blocked {
        PrivacyServiceError::SoleOwnerBlocked(blocks) => {
            assert_eq!(blocks.len(), 1);
            assert_eq!(blocks[0].reason, SOLE_OWNER_REASON);
        }
        other => panic!("unexpected error: {other:?}"),
    }
    let rows = app
        .scope(async || harness.service.list_deletions(account, user).await)
        .await
        .expect("list blocked deletion");
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].status, PrivacyDeletionStatusDto::BlockedSoleOwner);
    assert_eq!(rows[0].module_reports.len(), 3, "{rows:?}");
    assert_eq!(rows[0].retention_notices.len(), 3, "{rows:?}");
    let notice_modules: Vec<&str> = rows[0]
        .retention_notices
        .iter()
        .map(|notice| notice.module_id.as_str())
        .collect();
    assert_eq!(notice_modules, ["tenancy", "billing", MODULE_ID]);
    assert!(
        rows[0]
            .retention_notices
            .iter()
            .any(|notice| notice.reason.contains("sole owner"))
    );
    assert!(
        rows[0]
            .retention_notices
            .iter()
            .any(|notice| notice.reason.contains("fiscal"))
    );
    assert!(
        rows[0]
            .retention_notices
            .iter()
            .any(|notice| notice.reason.contains("consent history retained"))
    );

    let response = app
        .post("/settings/privacy/deletions")
        .header("x-test-user-id", user.to_string())
        .header("x-account-id", account.to_string())
        .header("x-test-permissions", PERM_PRIVACY_DELETE)
        .json(json!({ "mode": "delete", "scope": "account" }))
        .await;
    response.assert_conflict();
    assert_eq!(
        response.json()["blocks"].as_array().map(Vec::len),
        Some(1)
    );

    // Global-scope PrivacyModuleHook resolves every account the user belongs
    // to or owns, under real RLS across multiple accounts.
    let harness = Harness::new(
        vec![Arc::new(PrivacyModuleHook::new())],
        Arc::new(NoopSoleOwnerGuard),
        PrivacyConfig::default(),
    );
    harness.prepare().await;
    let app = &harness.app;
    create_standin_tenancy(app).await;

    let member_account = AccountId::new();
    let owned_account = AccountId::new();
    let owned_only_account = AccountId::new();
    let other_account = AccountId::new();
    let global_user = UserId::new();
    let other_user = UserId::new();

    app.scope(async move || {
        let admin = db::connection("admin").expect("admin connection");
        for (id, name, kind, owner) in [
            (member_account, "Member Org", "organization", other_user),
            (owned_account, "Owned Org", "organization", global_user),
            (owned_only_account, "Owned Personal", "personal", global_user),
            (other_account, "Other Org", "organization", other_user),
        ] {
            admin
                .query(AssertSqlSafe(format!(
                    "INSERT INTO accounts (id, name, kind, owner_user_id)
                     VALUES ('{id}', '{name}', '{kind}', '{owner}')"
                )))
                .statement()
                .await
                .expect("seed stand-in account");
        }
        for (account_id, member, role) in [
            (member_account, global_user, "member"),
            (owned_account, global_user, "owner"),
            (other_account, other_user, "owner"),
        ] {
            admin
                .query(AssertSqlSafe(format!(
                    "INSERT INTO account_memberships (id, account_id, user_id, role)
                     VALUES ('{}', '{account_id}', '{member}', '{role}')",
                    Uuid::now_v7()
                )))
                .statement()
                .await
                .expect("seed stand-in membership");
        }
    })
    .await;

    let unscoped_memberships = app
        .scope(async || {
            let app_connection = db::connection("app").expect("app connection");
            app_connection
                .query("SELECT count(*) FROM account_memberships")
                .scalar::<i64>()
                .await
                .expect("unscoped membership count")
                .unwrap_or(-1)
        })
        .await;
    assert_eq!(unscoped_memberships, 0, "memberships must be fail-closed under RLS");

    for (account_id, purpose, ip) in [
        (member_account, "member_consent", "203.0.113.1"),
        (owned_account, "owned_consent", "203.0.113.2"),
        (owned_only_account, "owned_only_consent", "203.0.113.3"),
        (other_account, "other_consent", "203.0.113.4"),
    ] {
        let mut input = RecordConsentInput::new(purpose, "v1");
        input.ip_address = Some(ip.to_owned());
        input.user_agent = Some("KitGlobal/1.0".to_owned());
        app.scope(async || {
            harness
                .service
                .record_consent(account_id, global_user, input)
                .await
        })
        .await
        .expect("seed global consent");
    }

    let completed = app
        .scope(async || {
            harness
                .service
                .request_export(member_account, global_user, false)
                .await
        })
        .await
        .expect("global export resolves the account union");
    assert_eq!(completed.request.scope, "global");
    assert_eq!(
        completed.request.modules_exported,
        [MODULE_ID.to_owned()]
    );
    let key = export_key(member_account, global_user, &completed.request.id);
    let document: Value = serde_json::from_slice(
        &harness
            .storage
            .object(&key)
            .expect("stored global export")
            .body,
    )
    .expect("global export document");
    let consents = document["modules"][0]["records"]["consents"]
        .as_array()
        .expect("consent array");
    assert_eq!(consents.len(), 3, "{consents:?}");
    let purposes: Vec<&str> = consents
        .iter()
        .filter_map(|consent| consent["purpose"].as_str())
        .collect();
    assert!(purposes.contains(&"member_consent"), "{purposes:?}");
    assert!(purposes.contains(&"owned_consent"), "{purposes:?}");
    assert!(purposes.contains(&"owned_only_consent"), "{purposes:?}");
    assert!(!purposes.contains(&"other_consent"), "{purposes:?}");

    let anonymized = app
        .scope(async || {
            harness
                .service
                .request_deletion(
                    member_account,
                    global_user,
                    PrivacyDeletionModeDto::Anonymize,
                    PrivacyDeletionScopeDto::Global,
                    None,
                )
                .await
        })
        .await
        .expect("global anonymization");
    assert_eq!(anonymized.status, PrivacyDeletionStatusDto::Retained);
    assert_eq!(anonymized.module_reports[0].records_affected, 3);
    assert_eq!(anonymized.retention_notices.len(), 1);

    let (remaining_metadata, other_intact) = app
        .scope(async move || {
            let admin = db::connection("admin").expect("admin connection");
            let remaining = admin
                .query(AssertSqlSafe(format!(
                    "SELECT count(*) FROM privacy_consents
                     WHERE user_id = '{global_user}' AND ip_address IS NOT NULL"
                )))
                .scalar::<i64>()
                .await
                .expect("remaining metadata")
                .unwrap_or(-1);
            let other = admin
                .query(AssertSqlSafe(format!(
                    "SELECT count(*) FROM privacy_consents
                     WHERE user_id = '{global_user}' AND purpose = 'other_consent'
                       AND ip_address IS NOT NULL"
                )))
                .scalar::<i64>()
                .await
                .expect("other account metadata")
                .unwrap_or(-1);
            (remaining, other)
        })
        .await;
    assert_eq!(remaining_metadata, 1, "only the unrelated account is untouched");
    assert_eq!(other_intact, 1);

    // Global scope with no resolvable account fails closed.
    let stranger = UserId::new();
    let failed = app
        .scope(async || {
            harness
                .service
                .request_export(member_account, stranger, false)
                .await
        })
        .await
        .expect_err("global scope without accounts must fail closed");
    assert!(matches!(failed, PrivacyServiceError::Hook(_)), "{failed:?}");
    let failed_rows = app
        .scope(async || harness.service.list_exports(member_account, stranger).await)
        .await
        .expect("list failed global exports");
    assert_eq!(failed_rows.len(), 1);
    assert_eq!(failed_rows[0].status, PrivacyExportStatusDto::Failed);

    // Without tenancy tables, the hook falls back to the active account scope.
    drop_standin_tenancy(app).await;
    let fallback_user = UserId::new();
    app.scope(async || {
        harness
            .service
            .record_consent(
                member_account,
                fallback_user,
                RecordConsentInput::new("fallback_consent", "v1"),
            )
            .await
    })
    .await
    .expect("seed fallback consent");
    let exported = app
        .scope(async || {
            laravel::context::add(
                kit_core::tenancy::ACCOUNT_ID_CONTEXT_KEY,
                member_account.to_string(),
            );
            harness
                .service
                .request_export(member_account, fallback_user, false)
                .await
        })
        .await
        .expect("fallback to the active account context");
    let key = export_key(member_account, fallback_user, &exported.request.id);
    let document: Value = serde_json::from_slice(
        &harness
            .storage
            .object(&key)
            .expect("stored fallback export")
            .body,
    )
    .expect("fallback export document");
    assert_eq!(
        document["modules"][0]["records"]["consents"]
            .as_array()
            .map(Vec::len),
        Some(1)
    );

    let contextless_user = UserId::new();
    let failed = app
        .scope(async || {
            harness
                .service
                .request_export(member_account, contextless_user, false)
                .await
        })
        .await
        .expect_err("no tenancy and no active account must fail closed");
    assert!(matches!(failed, PrivacyServiceError::Hook(_)), "{failed:?}");
}

fn read_file(dir: &Path, name: &str) -> String {
    std::fs::read_to_string(dir.join(name)).unwrap_or_else(|error| panic!("{name}: {error}"))
}
