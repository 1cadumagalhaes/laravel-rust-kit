//! Phase 1 P1-Tenancy Slice 3 integration suite against real PostgreSQL 17
//! on `127.0.0.1:55441` using `laravel-rust 0.4.0`.
//!
//! Run with:
//! `cargo test -p kit-tenancy -- --nocapture --test-threads=1`
//!
//! Requires the temporary container:
//! `docker run -d --rm --name p1-tenancy-pg-55441 -e POSTGRES_PASSWORD=postgres -e POSTGRES_DB=kit_tenancy_test -p 127.0.0.1:55441:5432 postgres:17-alpine`

use std::collections::BTreeSet;
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use futures_util::future::join_all;
use kit_core::controls::Authorizer;
use kit_core::extensions::{
    AuditError, AuditEvent, AuditHook, AuditRegistry, PrivacyHook, PrivacySubject,
};
use kit_core::mail::{
    AuthMailError, AuthMailer, EmailVerificationMail, MagicLinkMail, OrgInvitationMail,
    PasswordResetMail,
};
use kit_core::provider::{KitCoreBootState, KitCoreServiceProvider};
use kit_core::registries::{
    ModuleRegistry, NavigationRegistry, PageContractRegistry, PermissionRegistry,
};
use kit_core::tenancy::{
    AccountId, AccountKind, AccountMode, AccountRole, ActorContext, UserId, current_account_id,
    current_tenant,
};
use kit_tenancy::provider::{NAV_ACCOUNT_SETTINGS, NAV_MEMBERS};
use kit_tenancy::{
    AUDIT_ACCOUNT_CREATED, AUDIT_ACCOUNT_DELETED, AUDIT_ACCOUNT_UPDATED, AUDIT_INVITATION_ACCEPTED,
    AUDIT_INVITATION_CREATED, AUDIT_INVITATION_REVOKED, AUDIT_MEMBER_REMOVED,
    AUDIT_MEMBER_ROLE_UPDATED, AuthenticatedUser, KitRbacAuthorizer, KitRole, MODULE_ID,
    PERM_ACCOUNT_DELETE, PERM_ACCOUNT_READ, PERM_ACCOUNT_UPDATE, PERM_INVITATIONS_REVOKE,
    PERM_MEMBERS_INVITE, PERM_MEMBERS_READ,
    PostgresRoleConfig, RbacService, RequireTenant, RoleCatalog, TENANCY_PERMISSIONS,
    TenancyConfig, TenancyPrivacyHook, TenancyService, TenancyServiceError,
    TenancyServiceProvider,
    bootstrap_postgres_roles, hash_invitation_token, run_migrations, with_tenant_tx,
};
use laravel::Application;
use laravel::broadcast::Channels;
use laravel::config::Env;
use laravel::config::broadcasting::Reverb;
use laravel::config::database::ConnectionConfig;
use laravel::crypt::{Cipher, Encrypter};
use laravel::db;
use laravel::foundation::{Providers, ServiceProvider};
use laravel::http::{Json, Middleware, Next, Request, Response, StatusCode};
use laravel::testing::MakesHttpRequests;
use serde_json::json;
use spatie_permission::RoleModel;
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
        .unwrap_or_else(|| "55441".to_owned())
}

fn app_db_url() -> String {
    format!(
        "postgres://app_user:app_pass@127.0.0.1:{}/kit_tenancy_test",
        pg_port()
    )
}

fn admin_db_url() -> String {
    format!(
        "postgres://migrator_admin:migrator_pass@127.0.0.1:{}/kit_tenancy_test",
        pg_port()
    )
}

fn super_db_url() -> String {
    format!(
        "postgres://postgres:postgres@127.0.0.1:{}/kit_tenancy_test",
        pg_port()
    )
}

async fn reset_database() -> laravel::Result<Vec<&'static str>> {
    bootstrap_postgres_roles(&super_db_url(), &PostgresRoleConfig::default(), true)
        .boxed()
        .await?;
    run_migrations(&admin_db_url()).boxed().await
}

/// Test seam emulating the real authentication layer: production auth inserts
/// [`AuthenticatedUser`] into request extensions after verifying credentials.
struct TestAuthenticate;

impl Middleware for TestAuthenticate {
    async fn handle(&self, mut request: Request, next: Next) -> laravel::Result<Response> {
        if let Some(raw) = request.header("x-test-user-id")
            && let Ok(user_id) = Uuid::parse_str(raw.trim())
        {
            request.extensions_mut().insert(AuthenticatedUser::new(
                UserId::from_uuid(user_id),
                "Test User",
                "test@example.test",
            ));
        }
        Ok(next.run(request).boxed().await)
    }
}

async fn tenant_probe_handler(request: Request) -> laravel::Result<Response> {
    let Some(tenant) = current_tenant() else {
        return Ok(Response::new((
            StatusCode::INTERNAL_SERVER_ERROR,
            "tenant context missing",
        )));
    };
    let actor = request.extension::<ActorContext>().cloned();
    let account_id_context = current_account_id();
    let tenant_context = current_tenant();
    Ok(Response::new(Json(json!({
        "tenant": tenant,
        "actor": actor,
        "account_id_context": account_id_context,
        "tenant_context": tenant_context,
    }))))
}

fn account_channels() -> Channels {
    let mut channels = Channels::default();
    channels.private(
        "account.{account_id}.notifications",
        kit_tenancy::authorize_account_channel,
    );
    channels
}

fn base_builder(max_connections: u32) -> laravel::foundation::ApplicationBuilder {
    let rbac = RbacService::new("web").expect("rbac service");
    Application::configure()
        .replace_env(Env::default())
        .with_config(move |config, _| {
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
            config.broadcasting.default = "reverb".into();
            config
                .broadcasting
                .add_connection("reverb", Reverb::new("app", "key", "secret"));
        })
        .with_routing(move |routing, _| {
            let channels = account_channels();
            routing.routes(move |routes| {
                routes
                    .get("/api/tenant-probe", tenant_probe_handler)
                    .middleware((TestAuthenticate, RequireTenant::new(rbac)));
                routes
                    .post("/broadcasting/auth", channels)
                    .middleware(TestAuthenticate);
            });
        })
}

fn test_app(max_connections: u32) -> Application {
    base_builder(max_connections).create()
}

fn provider_app(provider: TenancyServiceProvider) -> Application {
    base_builder(2)
        .with_providers(move |providers| {
            providers.add(provider);
            providers.add(OtherModuleProvider);
        })
        .create()
}

struct OtherModuleProvider;

impl ServiceProvider for OtherModuleProvider {
    fn providers(&self, providers: &mut Providers) {
        providers.add(KitCoreServiceProvider);
    }
}

fn sqlstate(error: &laravel::Error) -> Option<String> {
    error
        .downcast_ref::<db::DatabaseError>()?
        .as_server_error()?
        .code
        .clone()
}

fn constraint(error: &laravel::Error) -> Option<String> {
    error
        .downcast_ref::<db::DatabaseError>()?
        .as_server_error()?
        .constraint
        .clone()
}

async fn app_scalar_i64(sql: &'static str) -> laravel::Result<i64> {
    Ok(db::default_connection()?
        .query(sql)
        .scalar::<i64>()
        .boxed().await?
        .unwrap_or(0))
}

async fn app_scalar_string(sql: &'static str) -> laravel::Result<Option<String>> {
    db::default_connection()?.query(sql).scalar::<String>().boxed().await
}

async fn app_pid() -> laravel::Result<i32> {
    Ok(db::default_connection()?
        .query("SELECT pg_backend_pid()")
        .scalar::<i32>()
        .boxed().await?
        .unwrap_or(0))
}

async fn admin_scalar_i64(sql: &'static str) -> laravel::Result<i64> {
    Ok(db::connection("admin")?
        .query(sql)
        .scalar::<i64>()
        .boxed().await?
        .unwrap_or(0))
}

async fn admin_scalar_for_account(table: &str, account_id: AccountId) -> laravel::Result<i64> {
    let sql = format!(
        "SELECT count(*) FROM {table} WHERE account_id = '{}'",
        account_id.as_uuid()
    );
    Ok(db::connection("admin")?
        .query(db::AssertSqlSafe(sql))
        .scalar::<i64>()
        .boxed().await?
        .unwrap_or(0))
}

fn make_service(config: TenancyConfig) -> (TenancyService, RbacService) {
    let rbac = RbacService::new(config.permission_guard.clone()).expect("rbac service");
    let service = TenancyService::new(config, rbac.clone());
    (service, rbac)
}

#[derive(Default)]
struct FakeAuthMailer {
    sent: Mutex<Vec<OrgInvitationMail>>,
    fail: AtomicBool,
}

impl FakeAuthMailer {
    fn sent(&self) -> Vec<OrgInvitationMail> {
        self.sent.lock().expect("mailer lock").clone()
    }

    fn set_fail(&self, fail: bool) {
        self.fail.store(fail, Ordering::SeqCst);
    }
}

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

    async fn send_org_invitation(&self, mail: &OrgInvitationMail) -> Result<(), AuthMailError> {
        self.sent.lock().expect("mailer lock").push(mail.clone());
        if self.fail.load(Ordering::SeqCst) {
            return Err(AuthMailError::Delivery("smtp unavailable".to_owned()));
        }
        Ok(())
    }
}

#[derive(Default)]
struct RecordingAuditHook {
    events: Mutex<Vec<AuditEvent>>,
}

impl RecordingAuditHook {
    fn snapshot(&self) -> Vec<AuditEvent> {
        self.events.lock().expect("audit lock").clone()
    }
}

#[async_trait]
impl AuditHook for RecordingAuditHook {
    fn name(&self) -> &'static str {
        "tenancy-test-recorder"
    }

    async fn record(&self, event: &AuditEvent) -> Result<(), AuditError> {
        self.events
            .lock()
            .expect("audit lock")
            .push(event.clone());
        Ok(())
    }
}

fn audit_with_recorder() -> (AuditRegistry, Arc<RecordingAuditHook>) {
    let mut registry = AuditRegistry::default();
    let hook = Arc::new(RecordingAuditHook::default());
    registry.register(hook.clone());
    (registry, hook)
}

#[tokio::test]
async fn test_01_provider_registration_and_mode_aware_navigation() {
    let app = provider_app(TenancyServiceProvider::default());
    app.scope(async || -> laravel::Result<()> {
        let applied = reset_database().boxed().await?;
        assert_eq!(
            applied,
            vec!["0001_create_tenancy_tables", "0002_create_rbac_tables"]
        );
        let rerun = run_migrations(&admin_db_url()).boxed().await?;
        assert!(rerun.is_empty(), "second run must be idempotent: {rerun:?}");

        let state = app.resolve::<KitCoreBootState>().boxed().await;
        assert_eq!(state.count(), 1, "KitCoreServiceProvider boots once");

        let modules = app.resolve::<ModuleRegistry>().boxed().await;
        assert!(modules.contains(MODULE_ID));
        let module = modules
            .modules()
            .iter()
            .find(|module| module.id == MODULE_ID)
            .expect("tenancy module registered");
        assert!(module.depends_on.is_empty(), "{:?}", module.depends_on);

        let permissions = app.resolve::<PermissionRegistry>().boxed().await;
        let registered: Vec<String> = permissions
            .all()
            .iter()
            .filter(|permission| permission.module_id == MODULE_ID)
            .map(|permission| permission.key.clone())
            .collect();
        assert_eq!(registered.len(), 8, "{registered:?}");
        let expected: BTreeSet<&str> = TENANCY_PERMISSIONS.into_iter().collect();
        let actual: BTreeSet<&str> = registered.iter().map(String::as_str).collect();
        assert_eq!(actual, expected);

        let navigation = app.resolve::<NavigationRegistry>().boxed().await;
        let ids: Vec<&str> = navigation.all().iter().map(|item| item.id.as_str()).collect();
        assert!(ids.contains(&NAV_ACCOUNT_SETTINGS), "{ids:?}");
        assert!(ids.contains(&NAV_MEMBERS), "{ids:?}");

        let contracts = app.resolve::<PageContractRegistry>().boxed().await;
        assert!(contracts.component("Tenancy/AccountSettings").is_some());
        assert!(contracts.component("Tenancy/Members").is_some());

        let privacy = app.resolve::<kit_core::extensions::PrivacyRegistry>().boxed().await;
        assert!(privacy
            .hooks()
            .iter()
            .any(|hook| hook.module_id() == MODULE_ID));
        let audit = app.resolve::<AuditRegistry>().boxed().await;
        assert!(audit.hooks().iter().any(|hook| hook.name() == MODULE_ID));

        // Mode-aware navigation and page contracts.
        let personal = provider_app(TenancyServiceProvider::with_mode(AccountMode::PersonalOnly));
        personal.scope(async || {
            let navigation = personal.resolve::<NavigationRegistry>().boxed().await;
            let ids: Vec<&str> = navigation.all().iter().map(|item| item.id.as_str()).collect();
            assert!(ids.contains(&NAV_ACCOUNT_SETTINGS), "{ids:?}");
            assert!(!ids.contains(&NAV_MEMBERS), "{ids:?}");
            let contracts = personal.resolve::<PageContractRegistry>().boxed().await;
            assert!(contracts.component("Tenancy/AccountSettings").is_some());
            assert!(contracts.component("Tenancy/Members").is_none());
        })
        .boxed().await;

        for mode in [AccountMode::OrganizationsOnly, AccountMode::Both] {
            let mode_app = provider_app(TenancyServiceProvider::with_mode(mode));
            mode_app
                .scope(async || {
                    let navigation = mode_app.resolve::<NavigationRegistry>().boxed().await;
                    let ids: Vec<&str> =
                        navigation.all().iter().map(|item| item.id.as_str()).collect();
                    assert!(ids.contains(&NAV_ACCOUNT_SETTINGS), "{mode:?}: {ids:?}");
                    assert!(ids.contains(&NAV_MEMBERS), "{mode:?}: {ids:?}");
                    let contracts = mode_app.resolve::<PageContractRegistry>().boxed().await;
                    assert!(contracts.component("Tenancy/AccountSettings").is_some());
                    assert!(contracts.component("Tenancy/Members").is_some());
                })
                .boxed().await;
        }

        println!(
            "PROOF provider_registration: kit_core_boots={} module={MODULE_ID} permissions=8 mode_nav=personal_omits_members+org_modes_include_members privacy_hook=registered audit_hook=registered migrations_first={} migrations_rerun={}",
            state.count(),
            applied.len(),
            rerun.len()
        );
        Ok(())
    })
    .boxed().await
    .expect("test 01");
}

#[tokio::test]
async fn test_02_unified_schema_uuidv7_and_three_account_modes() {
    let app = test_app(2);
    app.scope(async || -> laravel::Result<()> {
        reset_database().boxed().await?;
        let mailer = FakeAuthMailer::default();

        // PersonalOnly.
        let (personal_service, _) = make_service(
            TenancyConfig::default().with_account_mode(AccountMode::PersonalOnly),
        );
        let personal_signup = personal_service
            .signup("personal@example.com", "Personal")
            .boxed().await
            .expect("personal signup");
        let _personal_account = personal_signup
            .personal_account_id
            .expect("personal account created");
        assert!(personal_signup.personal_membership_id.is_some());
        let org_err = personal_service
            .create_organization(personal_signup.user_id, "Nope", "nope-org")
            .boxed().await
            .expect_err("organizations rejected");
        assert_eq!(
            org_err,
            TenancyServiceError::OrganizationsNotAllowed {
                mode: AccountMode::PersonalOnly
            }
        );
        // Rejected before any SQL: the account id does not even exist.
        let invitation_err = personal_service
            .create_invitation(
                AccountId::new(),
                personal_signup.user_id,
                "Personal",
                "someone@example.com",
                &AccountRole::Member,
                &mailer,
            )
            .boxed().await
            .expect_err("invitations rejected");
        assert_eq!(
            invitation_err,
            TenancyServiceError::InvitationsNotAllowed {
                mode: AccountMode::PersonalOnly
            }
        );
        // Rejected before SQL even for a missing user: accept_invitation checks mode first.
        let accept_err = personal_service
            .accept_invitation(AccountId::new(), personal_signup.user_id, "token")
            .boxed().await
            .expect_err("accept rejected");
        assert_eq!(
            accept_err,
            TenancyServiceError::InvitationsNotAllowed {
                mode: AccountMode::PersonalOnly
            }
        );

        // One personal account per user.
        let dup_id = Uuid::now_v7();
        let owner_uuid = personal_signup.user_id.as_uuid();
        let dup_err = db::query!(
            "INSERT INTO accounts (id, kind, name, slug, owner_user_id)
             VALUES ({dup_id}, 'personal', 'Second', 'second-personal', {owner_uuid})"
        )
        .insert()
        .boxed().await
        .expect_err("second personal account rejected");
        assert_eq!(sqlstate(&dup_err).as_deref(), Some("23505"));
        assert_eq!(
            constraint(&dup_err).as_deref(),
            Some("uq_accounts_one_personal_per_user")
        );

        // OrganizationsOnly.
        let (orgs_service, _) = make_service(
            TenancyConfig::default().with_account_mode(AccountMode::OrganizationsOnly),
        );
        let orgs_owner = orgs_service
            .signup("orgs-owner@example.com", "Orgs Owner")
            .boxed().await
            .expect("orgs signup");
        assert!(orgs_owner.personal_account_id.is_none());
        assert!(orgs_owner.personal_membership_id.is_none());
        let org = orgs_service
            .create_organization(orgs_owner.user_id, "Orgs Co", "orgs-co")
            .boxed().await
            .expect("org created in OrganizationsOnly");
        assert_eq!(org.kind, AccountKind::Organization);
        let invitee = orgs_service
            .signup("orgs-invitee@example.com", "Orgs Invitee")
            .boxed().await
            .expect("invitee signup");
        let created = orgs_service
            .create_invitation(
                org.id,
                orgs_owner.user_id,
                "Orgs Owner",
                "orgs-invitee@example.com",
                &AccountRole::Member,
                &mailer,
            )
            .boxed().await
            .expect("invitation created in OrganizationsOnly");
        let accepted = orgs_service
            .accept_invitation(org.id, invitee.user_id, created.raw_token.expose_secret())
            .boxed().await
            .expect("invitation accepted in OrganizationsOnly");
        assert_eq!(accepted.role, AccountRole::Member);

        // Both.
        let (both_service, _) =
            make_service(TenancyConfig::default().with_account_mode(AccountMode::Both));
        let both = both_service
            .signup("both@example.com", "Both User")
            .boxed().await
            .expect("both signup");
        let both_personal = both.personal_account_id.expect("personal account");
        assert!(both.personal_membership_id.is_some());
        let both_org = both_service
            .create_organization(both.user_id, "Both Org", "both-org")
            .boxed().await
            .expect("org created in Both");
        assert_eq!(both_org.owner_user_id, both.user_id);

        // CHECK constraints return SQLSTATE 23514.
        let bad_kind_id = Uuid::now_v7();
        let bad_kind = db::query!(
            "INSERT INTO accounts (id, kind, name, slug, owner_user_id)
             VALUES ({bad_kind_id}, 'team', 'Bad', 'bad-kind', {owner_uuid})"
        )
        .insert()
        .boxed().await
        .expect_err("invalid kind rejected");
        assert_eq!(sqlstate(&bad_kind).as_deref(), Some("23514"));

        let bad_role_err = with_tenant_tx(both_personal, async move |tx| {
            let id = Uuid::now_v7();
            let user = both.user_id.as_uuid();
            let account = both_personal.as_uuid();
            db::query!(
                tx,
                "INSERT INTO account_memberships (id, account_id, user_id, role)
                 VALUES ({id}, {account}, {user}, 'BadRole')"
            )
            .insert()
            .boxed().await?;
            Ok(())
        })
        .boxed().await
        .expect_err("invalid membership role rejected");
        assert_eq!(sqlstate(&bad_role_err).as_deref(), Some("23514"));

        let bad_token_err = with_tenant_tx(both_org.id, async |tx| {
            let id = Uuid::now_v7();
            let account = both_org.id.as_uuid();
            let actor = both.user_id.as_uuid();
            db::query!(
                tx,
                "INSERT INTO account_invitations
                    (id, account_id, email, role, invited_by_user_id, token_hash, expires_at)
                 VALUES ({id}, {account}, 'bad-token@example.com', 'member', {actor},
                         'not-a-sha256-hash', now() + interval '1 day')"
            )
            .insert()
            .boxed().await?;
            Ok(())
        })
        .boxed().await
        .expect_err("invalid token_hash rejected");
        assert_eq!(sqlstate(&bad_token_err).as_deref(), Some("23514"));

        // Seed a few more invitations so every table has rows to order.
        let invite_extra = both_service
            .create_invitation(
                both_org.id,
                both.user_id,
                "Both User",
                "extra-one@example.com",
                &AccountRole::Member,
                &mailer,
            )
            .boxed().await
            .expect("extra invitation");
        let _ = invite_extra;

        // UUIDv7 (version nibble == 7) and Rust vs PG ORDER BY id across all six tables.
        let tables = [
            "users",
            "accounts",
            "account_memberships",
            "account_invitations",
            "roles",
            "permissions",
        ];
        for table in tables {
            let bad_sql = format!(
                "SELECT count(*) FROM {table} WHERE substr(id::text, 15, 1) <> '7'"
            );
            // Use admin for RLS tables so rows in both tenants are visible.
            let bad = db::connection("admin")?
                .query(db::AssertSqlSafe(bad_sql))
                .scalar::<i64>()
                .boxed().await?
                .unwrap_or(0);
            assert_eq!(bad, 0, "{table} contains non-v7 ids");

            let list_sql = format!("SELECT id::text AS id FROM {table} ORDER BY id");
            #[derive(db::FromRow)]
            struct IdRow {
                id: String,
            }
            let pg_ids: Vec<Uuid> = db::connection("admin")?
                .query(db::AssertSqlSafe(list_sql))
                .select_as::<IdRow>()
                .boxed().await?
                .into_iter()
                .map(|row| Uuid::parse_str(&row.id).expect("uuid"))
                .collect();
            let mut rust_sorted = pg_ids.clone();
            rust_sorted.sort();
            assert_eq!(rust_sorted, pg_ids, "Rust vs PG order mismatch for {table}");
            assert!(!pg_ids.is_empty(), "{table} must have rows");
        }

        println!(
            "PROOF schema_uuidv7: personal_only=ok organizations_only=ok both=ok; one_personal_per_user=23505/{}; check_kind=23514 check_role=23514 check_token_hash=23514; uuid_version=7 rust_pg_order_agreement=6/6 tables; both_personal={both_personal} both_org={}",
            constraint(&dup_err).as_deref().unwrap_or("none"),
            both_org.id
        );
        Ok(())
    })
    .boxed().await
    .expect("test 02");
}


#[tokio::test]
async fn test_03_invitation_lifecycle_auth_mailer_and_audit() {
    let app = test_app(2);
    app.scope(async || -> laravel::Result<()> {
        Box::pin(async {
        reset_database().boxed().await?;
        let mailer = FakeAuthMailer::default();
        let (audit_registry, audit_hook) = audit_with_recorder();
        let config = TenancyConfig::default()
            .with_accept_invitation_base_url("https://app.example.test/");
        let (service, _) = make_service(config);
        let service = service.with_audit_registry(audit_registry);

        let mut raw_tokens: Vec<String> = Vec::new();
        let mut audit_emails: Vec<String> = vec![
            "alice@example.com".to_owned(),
            "bob@example.com".to_owned(),
            "carol@example.com".to_owned(),
            "dave@example.com".to_owned(),
            "eve@example.com".to_owned(),
            "frank@example.com".to_owned(),
            "grace@example.com".to_owned(),
        ];

        let alice = service
            .signup("alice@example.com", "Alice")
            .boxed().await
            .expect("alice signup");
        let org = service
            .create_organization(alice.user_id, "Acme", "acme-org")
            .boxed().await
            .expect("acme org");
        let bob = service
            .signup("bob@example.com", "Bob")
            .boxed().await
            .expect("bob signup");
        let carol = service
            .signup("carol@example.com", "Carol")
            .boxed().await
            .expect("carol signup");
        let dave = service
            .signup("dave@example.com", "Dave")
            .boxed().await
            .expect("dave signup");
        let eve = service
            .signup("eve@example.com", "Eve")
            .boxed().await
            .expect("eve signup");
        let frank = service
            .signup("frank@example.com", "Frank")
            .boxed().await
            .expect("frank signup");
        let grace = service
            .signup("grace@example.com", "Grace")
            .boxed().await
            .expect("grace signup");

        let created = service
            .create_invitation(
                org.id,
                alice.user_id,
                "Alice",
                "bob@example.com",
                &AccountRole::Admin,
                &mailer,
            )
            .boxed().await
            .expect("bob invitation");
        let bob_token = created.raw_token.expose_secret().to_owned();
        raw_tokens.push(bob_token.clone());

        assert_eq!(mailer.sent().len(), 1);
        let mail = mailer.sent().remove(0);
        assert_eq!(mail.to, "bob@example.com");
        assert_eq!(mail.organization_name, "Acme");
        assert_eq!(mail.inviter_name, "Alice");
        assert_eq!(mail.role, AccountRole::Admin);
        assert!(
            mail.accept_url
                .starts_with(&format!(
                    "https://app.example.test/invitations/accept?account_id={}",
                    org.id
                )),
            "{}",
            mail.accept_url
        );
        assert!(mail.accept_url.contains(&bob_token));
        assert_eq!(mail.expires_at, Some(created.invitation.expires_at));
        let mail_debug = format!("{mail:?}");
        assert!(mail_debug.contains("[redacted]"), "{mail_debug}");
        assert!(!mail_debug.contains(&bob_token), "{mail_debug}");
        assert!(!mail_debug.contains("token="), "{mail_debug}");
        let created_debug = format!("{created:?}");
        assert!(created_debug.contains("[redacted]"), "{created_debug}");
        assert!(!created_debug.contains(&bob_token), "{created_debug}");

        // SHA-256 hash persisted, raw token never stored.
        let admin = db::connection("admin")?;
        let invitation_uuid = created.invitation.id.as_uuid();
        let stored_hash = db::query!(
            &admin,
            "SELECT token_hash FROM account_invitations WHERE id = {invitation_uuid}"
        )
        .scalar::<String>()
        .boxed().await?
        .expect("token hash row");
        let expected_hash = hash_invitation_token(&bob_token);
        assert_eq!(stored_hash, expected_hash);
        assert_eq!(stored_hash.len(), 64);
        assert_ne!(stored_hash, bob_token);

        // Wrong e-mail acceptance.
        let mismatch = service
            .accept_invitation(org.id, carol.user_id, &bob_token)
            .boxed().await
            .expect_err("wrong email");
        assert_eq!(mismatch, TenancyServiceError::InvitationEmailMismatch);

        // Expired invitation.
        let inv_dave = service
            .create_invitation(
                org.id,
                alice.user_id,
                "Alice",
                "dave@example.com",
                &AccountRole::Member,
                &mailer,
            )
            .boxed().await
            .expect("dave invitation");
        raw_tokens.push(inv_dave.raw_token.expose_secret().to_owned());
        let dave_inv_uuid = inv_dave.invitation.id.as_uuid();
        db::query!(
            &admin,
            "UPDATE account_invitations
             SET expires_at = now() - interval '1 day'
             WHERE id = {dave_inv_uuid}"
        )
        .update()
        .boxed().await?;
        let expired = service
            .accept_invitation(
                org.id,
                dave.user_id,
                inv_dave.raw_token.expose_secret(),
            )
            .boxed().await
            .expect_err("expired invitation");
        assert_eq!(expired, TenancyServiceError::InvitationInvalid);

        // Revoked invitation.
        let inv_eve = service
            .create_invitation(
                org.id,
                alice.user_id,
                "Alice",
                "eve@example.com",
                &AccountRole::Member,
                &mailer,
            )
            .boxed().await
            .expect("eve invitation");
        raw_tokens.push(inv_eve.raw_token.expose_secret().to_owned());
        service
            .revoke_invitation(org.id, alice.user_id, inv_eve.invitation.id)
            .boxed().await
            .expect("revoke eve invitation");
        let revoke_again = service
            .revoke_invitation(org.id, alice.user_id, inv_eve.invitation.id)
            .boxed().await
            .expect_err("double revoke");
        assert_eq!(revoke_again, TenancyServiceError::InvitationInvalid);
        let revoked_accept = service
            .accept_invitation(
                org.id,
                eve.user_id,
                inv_eve.raw_token.expose_secret(),
            )
            .boxed().await
            .expect_err("revoked invitation");
        assert_eq!(revoked_accept, TenancyServiceError::InvitationInvalid);

        // Single-use acceptance.
        let bob_member = service
            .accept_invitation(org.id, bob.user_id, &bob_token)
            .boxed().await
            .expect("bob accept");
        assert_eq!(bob_member.role, AccountRole::Admin);
        assert_eq!(
            kit_tenancy::membership_role(org.id, bob.user_id).boxed().await?,
            Some(AccountRole::Admin)
        );
        let replay = service
            .accept_invitation(org.id, bob.user_id, &bob_token)
            .boxed().await
            .expect_err("replay");
        assert_eq!(replay, TenancyServiceError::InvitationInvalid);

        // Already-member invitation creation and acceptance.
        let already_member_create = service
            .create_invitation(
                org.id,
                alice.user_id,
                "Alice",
                "bob@example.com",
                &AccountRole::Member,
                &mailer,
            )
            .boxed().await
            .expect_err("already member invite");
        assert_eq!(already_member_create, TenancyServiceError::AlreadyMember);

        let inv_frank1 = service
            .create_invitation(
                org.id,
                alice.user_id,
                "Alice",
                "frank@example.com",
                &AccountRole::Member,
                &mailer,
            )
            .boxed().await
            .expect("frank inv1");
        raw_tokens.push(inv_frank1.raw_token.expose_secret().to_owned());
        let inv_frank2 = service
            .create_invitation(
                org.id,
                alice.user_id,
                "Alice",
                "frank@example.com",
                &AccountRole::Member,
                &mailer,
            )
            .boxed().await
            .expect("frank inv2");
        raw_tokens.push(inv_frank2.raw_token.expose_secret().to_owned());
        service
            .accept_invitation(
                org.id,
                frank.user_id,
                inv_frank1.raw_token.expose_secret(),
            )
            .boxed().await
            .expect("frank first accept");
        let already_member_accept = service
            .accept_invitation(
                org.id,
                frank.user_id,
                inv_frank2.raw_token.expose_secret(),
            )
            .boxed().await
            .expect_err("frank second accept");
        assert_eq!(already_member_accept, TenancyServiceError::AlreadyMember);

        // Mail-delivery failure triggers compensating revoke.
        mailer.set_fail(true);
        let mail_err = service
            .create_invitation(
                org.id,
                alice.user_id,
                "Alice",
                "grace@example.com",
                &AccountRole::Member,
                &mailer,
            )
            .boxed().await
            .expect_err("mail failure");
        mailer.set_fail(false);
        assert!(
            matches!(mail_err, TenancyServiceError::Mail(ref message) if message.contains("smtp unavailable")),
            "unexpected error: {mail_err:?}"
        );
        let failed_mail = mailer.sent().pop().expect("failed mail captured");
        let grace_token = failed_mail
            .accept_url
            .rsplit("token=")
            .next()
            .expect("token query parameter")
            .to_owned();
        raw_tokens.push(grace_token.clone());
        let grace_invitation_uuid = Uuid::now_v7();
        let _ = grace_invitation_uuid;
        #[derive(db::FromRow)]
        struct GraceRow {
            revoked_at: Option<jiff::Timestamp>,
        }
        let grace_rows = db::query!(
            &admin,
            "SELECT revoked_at FROM account_invitations WHERE email = 'grace@example.com'"
        )
        .select_as::<GraceRow>()
        .boxed().await?;
        assert_eq!(grace_rows.len(), 1);
        assert!(grace_rows[0].revoked_at.is_some());
        let grace_accept = service
            .accept_invitation(org.id, grace.user_id, &grace_token)
            .boxed().await
            .expect_err("revoked by mail failure");
        assert_eq!(grace_accept, TenancyServiceError::InvitationInvalid);

        // Account update emits audit event.
        service
            .update_account(
                org.id,
                alice.user_id,
                "Acme Updated",
                "acme-org-updated",
            )
            .boxed().await
            .expect("update account");

        let events = audit_hook.snapshot();
        let actions: Vec<&str> = events.iter().map(|event| event.action.as_str()).collect();
        for expected in [
            AUDIT_ACCOUNT_CREATED,
            AUDIT_ACCOUNT_UPDATED,
            AUDIT_INVITATION_CREATED,
            AUDIT_INVITATION_ACCEPTED,
            AUDIT_INVITATION_REVOKED,
        ] {
            assert!(
                actions.contains(&expected),
                "missing audit action {expected}: {actions:?}"
            );
        }
        assert_eq!(
            actions.iter().filter(|a| **a == AUDIT_ACCOUNT_CREATED).count(),
            8
        );
        assert_eq!(
            actions.iter().filter(|a| **a == AUDIT_ACCOUNT_UPDATED).count(),
            1
        );
        assert_eq!(
            actions.iter().filter(|a| **a == AUDIT_INVITATION_CREATED).count(),
            5
        );
        assert_eq!(
            actions.iter().filter(|a| **a == AUDIT_INVITATION_ACCEPTED).count(),
            2
        );
        assert_eq!(
            actions.iter().filter(|a| **a == AUDIT_INVITATION_REVOKED).count(),
            1
        );

        let hashes: Vec<String> = raw_tokens
            .iter()
            .map(|token| hash_invitation_token(token))
            .collect();
        for event in &events {
            let metadata = serde_json::to_string(&event.metadata).expect("metadata json");
            for token in &raw_tokens {
                assert!(!metadata.contains(token), "raw token leaked in {metadata}");
            }
            for hash in &hashes {
                assert!(!metadata.contains(hash), "token hash leaked in {metadata}");
            }
            for email in &audit_emails {
                assert!(!metadata.contains(email), "email leaked in {metadata}");
            }
            assert!(!metadata.contains('@'), "email-like metadata: {metadata}");
            assert!(!metadata.contains("token_hash"));
            assert!(!metadata.contains("tokenHash"));
        }
        audit_emails.clear();

        println!(
            "PROOF invitation_lifecycle: mailer_captured={} url_debug_redacted=true token_hash_persisted=sha256 mismatch=InvitationEmailMismatch expired=InvitationInvalid revoked=InvitationInvalid replay=InvitationInvalid already_member_create=AlreadyMember already_member_accept=AlreadyMember mail_failure=Mail+revoked=true failed_accept=InvitationInvalid audit_events={} actions=account.created:8 account.updated:1 invitation.created:5 invitation.accepted:2 invitation.revoked:1 metadata_leaks=0",
            mailer.sent().len(),
            events.len()
        );
        Ok(())
        })
        .boxed().await
    })
    .boxed().await
    .expect("test 03");
}


fn sorted_perms(items: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut values: Vec<String> = items.into_iter().collect();
    values.sort();
    values.dedup();
    values
}

#[tokio::test]
async fn test_04_rbac_spatie_uuidv7_custom_roles_permissions_and_membership_gate() {
    let app = test_app(2);
    app.scope(async || -> laravel::Result<()> {
        Box::pin(async {
            reset_database().boxed().await?;
            let mailer = FakeAuthMailer::default();
            let catalog = RoleCatalog::default().with_role(
                "recruiter",
                [PERM_ACCOUNT_READ, PERM_MEMBERS_READ, PERM_MEMBERS_INVITE],
            );
            let config = TenancyConfig::default().with_role_catalog(catalog);
            let (base_service, rbac) = make_service(config);
            let (audit_registry, audit_hook) = audit_with_recorder();
            let service = base_service.with_audit_registry(audit_registry);
            let authorizer = KitRbacAuthorizer::new(rbac.clone());

            // Signup users.
            let alice = service
                .signup("alice-rbac@example.com", "Alice")
                .boxed().await
                .expect("alice");
            let org = service
                .create_organization(alice.user_id, "RBAC Org", "rbac-org")
                .boxed().await
                .expect("rbac org");
            let bob = service
                .signup("bob-rbac@example.com", "Bob")
                .boxed().await
                .expect("bob");
            let carol = service
                .signup("carol-rbac@example.com", "Carol")
                .boxed().await
                .expect("carol");
            let dave = service
                .signup("dave-rbac@example.com", "Dave")
                .boxed().await
                .expect("dave");
            let eve = service
                .signup("eve-rbac@example.com", "Eve")
                .boxed().await
                .expect("eve");

            // Invite Bob as custom recruiter, Carol as admin, Dave as member.
            let invite_bob = service
                .create_invitation(
                    org.id,
                    alice.user_id,
                    "Alice",
                    "bob-rbac@example.com",
                    &AccountRole::Custom("recruiter".to_owned()),
                    &mailer,
                )
                .boxed().await
                .expect("invite bob recruiter");
            let bob_member = service
                .accept_invitation(
                    org.id,
                    bob.user_id,
                    invite_bob.raw_token.expose_secret(),
                )
                .boxed().await
                .expect("bob accept recruiter");
            assert_eq!(bob_member.role, AccountRole::Custom("recruiter".to_owned()));

            let invite_carol = service
                .create_invitation(
                    org.id,
                    alice.user_id,
                    "Alice",
                    "carol-rbac@example.com",
                    &AccountRole::Admin,
                    &mailer,
                )
                .boxed().await
                .expect("invite carol admin");
            let carol_member = service
                .accept_invitation(
                    org.id,
                    carol.user_id,
                    invite_carol.raw_token.expose_secret(),
                )
                .boxed().await
                .expect("carol accept admin");
            assert_eq!(carol_member.role, AccountRole::Admin);

            let invite_dave = service
                .create_invitation(
                    org.id,
                    alice.user_id,
                    "Alice",
                    "dave-rbac@example.com",
                    &AccountRole::Member,
                    &mailer,
                )
                .boxed().await
                .expect("invite dave member");
            let dave_member = service
                .accept_invitation(
                    org.id,
                    dave.user_id,
                    invite_dave.raw_token.expose_secret(),
                )
                .boxed().await
                .expect("dave accept member");
            assert_eq!(dave_member.role, AccountRole::Member);

            // Default role permissions.
            let owner_perms = rbac.role_permissions(org.id, "owner").boxed().await.expect("owner perms");
            assert_eq!(
                owner_perms,
                sorted_perms(TENANCY_PERMISSIONS.iter().map(|p| (*p).to_owned()))
            );
            let admin_perms = rbac.role_permissions(org.id, "admin").boxed().await.expect("admin perms");
            assert_eq!(admin_perms.len(), 7);
            assert!(!admin_perms.contains(&PERM_ACCOUNT_DELETE.to_owned()));
            let member_perms = rbac.role_permissions(org.id, "member").boxed().await.expect("member perms");
            assert_eq!(
                member_perms,
                sorted_perms([PERM_ACCOUNT_READ.to_owned(), PERM_MEMBERS_READ.to_owned()])
            );
            let recruiter_perms = rbac
                .role_permissions(org.id, "recruiter")
                .boxed().await
                .expect("recruiter perms");
            assert_eq!(
                recruiter_perms,
                sorted_perms([
                    PERM_ACCOUNT_READ.to_owned(),
                    PERM_MEMBERS_READ.to_owned(),
                    PERM_MEMBERS_INVITE.to_owned(),
                ])
            );

            // Custom role uses permission checks, not a role-label check.
            let recruiter_invite = service
                .create_invitation(
                    org.id,
                    bob.user_id,
                    "Bob",
                    "invited-by-recruiter@example.com",
                    &AccountRole::Member,
                    &mailer,
                )
                .boxed().await
                .expect("recruiter can invite a member");
            assert_eq!(recruiter_invite.invitation.role, AccountRole::Member);
            let recruiter_update = service
                .update_account(org.id, bob.user_id, "Nope", "nope-org")
                .boxed().await
                .expect_err("recruiter cannot update account");
            assert_eq!(
                recruiter_update,
                TenancyServiceError::PermissionDenied {
                    permission: PERM_ACCOUNT_UPDATE.to_owned()
                }
            );
            let recruiter_revoke = service
                .revoke_invitation(org.id, bob.user_id, recruiter_invite.invitation.id)
                .boxed().await
                .expect_err("recruiter cannot revoke invitation");
            assert_eq!(
                recruiter_revoke,
                TenancyServiceError::PermissionDenied {
                    permission: PERM_INVITATIONS_REVOKE.to_owned()
                }
            );
            let recruiter_escalate = service
                .create_invitation(
                    org.id,
                    bob.user_id,
                    "Bob",
                    "escalate-admin@example.com",
                    &AccountRole::Admin,
                    &mailer,
                )
                .boxed().await
                .expect_err("recruiter cannot invite admin");
            assert_eq!(
                recruiter_escalate,
                TenancyServiceError::PrivilegeEscalation {
                    role: "admin".to_owned()
                }
            );

            // Global roles rejected in Rust and at the DB level.
            let global_err = <KitRole as RoleModel>::create_role("global", "web", None)
                .boxed().await
                .expect_err("global role rejected in Rust");
            assert!(global_err.to_string().contains("account_id"), "{global_err}");
            let global_id = Uuid::now_v7();
            // As app_user, fail-closed RLS rejects the unscoped insert first (42501).
            let rls_global_err = db::query!(
                "INSERT INTO roles (id, account_id, name, guard_name)
                 VALUES ({global_id}, NULL, 'global', 'web')"
            )
            .insert()
            .boxed().await
            .expect_err("global role rejected by fail-closed RLS");
            assert_eq!(sqlstate(&rls_global_err).as_deref(), Some("42501"));
            // With RLS bypassed (migrator_admin), the NOT NULL schema constraint fires (23502).
            let global_id2 = Uuid::now_v7();
            let admin = db::connection("admin")?;
            let db_global_err = db::query!(
                &admin,
                "INSERT INTO roles (id, account_id, name, guard_name)
                 VALUES ({global_id2}, NULL, 'global', 'web')"
            )
            .insert()
            .boxed().await
            .expect_err("global role rejected by schema");
            assert_eq!(sqlstate(&db_global_err).as_deref(), Some("23502"));

            // Wildcards disabled: a direct `*` permission does not grant arbitrary abilities.
            let star_id = Uuid::now_v7();
            db::query!(
                "INSERT INTO permissions (id, name, guard_name) VALUES ({star_id}, '*', 'web')"
            )
            .insert()
            .boxed().await?;
            let bob_uuid = bob.user_id.as_uuid();
            let org_uuid = org.id.as_uuid();
            with_tenant_tx(org.id, async move |tx| -> laravel::Result<()> {
                db::query!(
                    tx,
                    "INSERT INTO model_has_permissions
                        (permission_id, model_type, model_id, account_id)
                     VALUES ({star_id}, 'user', {bob_uuid}, {org_uuid})"
                )
                .insert()
                .boxed().await?;
                Ok(())
            })
            .boxed().await?;
            rbac.registrar()
                .forget_cached_permissions()
                .boxed().await
                .map_err(|error| laravel::Error::msg(error.to_string()))?;
            let bob_subject = rbac
                .verified_subject(bob.user_id, org.id)
                .boxed().await
                .expect("bob verified");
            let bob_effective = rbac
                .effective_permissions(&bob_subject)
                .boxed().await
                .expect("bob permissions");
            assert!(bob_effective.contains(&"*".to_owned()), "{bob_effective:?}");
            assert!(!rbac
                .can(&bob_subject, PERM_ACCOUNT_DELETE)
                .boxed().await
                .expect("bob can account.delete"));
            assert!(!rbac
                .can(&bob_subject, "arbitrary.unknown")
                .boxed().await
                .expect("bob can unknown"));
            let wildcard_denied = rbac
                .authorize(&bob_subject, PERM_ACCOUNT_DELETE)
                .boxed().await
                .expect_err("wildcard must not grant account.delete");
            assert_eq!(
                wildcard_denied,
                TenancyServiceError::PermissionDenied {
                    permission: PERM_ACCOUNT_DELETE.to_owned()
                }
            );
            let bob_update_after_star = service
                .update_account(org.id, bob.user_id, "Nope", "nope-org")
                .boxed().await
                .expect_err("wildcard must not grant account.update");
            assert_eq!(
                bob_update_after_star,
                TenancyServiceError::PermissionDenied {
                    permission: PERM_ACCOUNT_UPDATE.to_owned()
                }
            );

            // Rogue model_has_roles row for a non-member is denied by the app-side gate.
            let eve_uuid = eve.user_id.as_uuid();
            with_tenant_tx(org.id, async move |tx| -> laravel::Result<()> {
                let owner_role_id = db::query!(
                    tx,
                    "SELECT id FROM roles
                     WHERE account_id = {org_uuid} AND name = 'owner' AND guard_name = 'web'"
                )
                .scalar::<Uuid>()
                .boxed().await?
                .ok_or_else(|| laravel::Error::msg("owner role missing"))?;
                db::query!(
                    tx,
                    "INSERT INTO model_has_roles (role_id, model_type, model_id, account_id)
                     VALUES ({owner_role_id}, 'user', {eve_uuid}, {org_uuid})"
                )
                .insert()
                .boxed().await?;
                Ok(())
            })
            .boxed().await?;
            let rogue_rows = admin_scalar_for_account("model_has_roles", org.id).boxed().await?;
            assert!(rogue_rows >= 5, "rogue row inserted: {rogue_rows}");
            let eve_subject_err = rbac
                .verified_subject(eve.user_id, org.id)
                .boxed().await
                .expect_err("non-member subject rejected");
            assert_eq!(
                eve_subject_err,
                TenancyServiceError::NotAMember {
                    account_id: org.id,
                    user_id: eve.user_id
                }
            );
            let eve_actor = ActorContext::authenticated(
                eve.user_id,
                "Eve",
                "eve-rbac@example.com",
            )
            .with_active_account(org.id, AccountKind::Organization, AccountRole::Member);
            assert!(!authorizer
                .can(&eve_actor, PERM_ACCOUNT_DELETE)
                .boxed().await
                .expect("rogue role denied by authorizer"));
            let eve_summary = service
                .get_account_summary(org.id, eve.user_id)
                .boxed().await
                .expect_err("rogue role denied by service");
            assert!(matches!(
                eve_summary,
                TenancyServiceError::NotAMember { .. }
            ));
            let rogue_probe = app
                .get("/api/tenant-probe")
                .header("x-test-user-id", eve.user_id.to_string())
                .header("x-account-id", org.id.to_string())
                .await;
            rogue_probe.assert_forbidden();

            // Privilege escalation blocked for admin.
            let admin_owner_invite = service
                .create_invitation(
                    org.id,
                    carol.user_id,
                    "Carol",
                    "escalate-owner@example.com",
                    &AccountRole::Owner,
                    &mailer,
                )
                .boxed().await
                .expect_err("admin cannot invite owner");
            assert_eq!(
                admin_owner_invite,
                TenancyServiceError::PrivilegeEscalation {
                    role: "owner".to_owned()
                }
            );
            let admin_promote = service
                .update_member_role(
                    org.id,
                    carol.user_id,
                    bob.user_id,
                    &AccountRole::Owner,
                )
                .boxed().await
                .expect_err("admin cannot assign owner");
            assert_eq!(
                admin_promote,
                TenancyServiceError::PrivilegeEscalation {
                    role: "owner".to_owned()
                }
            );
            let admin_demote_owner = service
                .update_member_role(
                    org.id,
                    carol.user_id,
                    alice.user_id,
                    &AccountRole::Member,
                )
                .boxed().await
                .expect_err("admin cannot demote owner");
            assert_eq!(
                admin_demote_owner,
                TenancyServiceError::PrivilegeEscalation {
                    role: "owner".to_owned()
                }
            );
            let admin_remove_owner = service
                .remove_member(org.id, carol.user_id, alice.user_id)
                .boxed().await
                .expect_err("admin cannot remove owner");
            assert_eq!(
                admin_remove_owner,
                TenancyServiceError::PrivilegeEscalation {
                    role: "owner".to_owned()
                }
            );

            // Authorizer matrix.
            assert!(!authorizer
                .can(&ActorContext::anonymous(), PERM_ACCOUNT_READ)
                .boxed().await
                .expect("anonymous denied"));
            let no_account_actor = ActorContext::authenticated(
                alice.user_id,
                "Alice",
                "alice-rbac@example.com",
            );
            assert!(!authorizer
                .can(&no_account_actor, PERM_ACCOUNT_READ)
                .boxed().await
                .expect("missing account denied"));
            let owner_actor = ActorContext::authenticated(
                alice.user_id,
                "Alice",
                "alice-rbac@example.com",
            )
            .with_active_account(org.id, AccountKind::Organization, AccountRole::Owner);
            assert!(authorizer
                .can(&owner_actor, PERM_ACCOUNT_DELETE)
                .boxed().await
                .expect("owner allowed"));
            assert!(authorizer
                .can(&owner_actor, PERM_ACCOUNT_READ)
                .boxed().await
                .expect("owner allowed"));
            let recruiter_actor = ActorContext::authenticated(
                bob.user_id,
                "Bob",
                "bob-rbac@example.com",
            )
            .with_active_account(
                org.id,
                AccountKind::Organization,
                AccountRole::Custom("recruiter".to_owned()),
            );
            assert!(authorizer
                .can(&recruiter_actor, PERM_MEMBERS_INVITE)
                .boxed().await
                .expect("recruiter invite allowed"));
            assert!(!authorizer
                .can(&recruiter_actor, PERM_ACCOUNT_DELETE)
                .boxed().await
                .expect("recruiter delete denied"));
            assert!(!authorizer
                .can(&recruiter_actor, PERM_ACCOUNT_UPDATE)
                .boxed().await
                .expect("recruiter update denied"));

            // Last-owner protection.
            let remove_self = service
                .remove_member(org.id, alice.user_id, alice.user_id)
                .boxed().await
                .expect_err("last owner cannot be removed");
            assert_eq!(remove_self, TenancyServiceError::LastOwnerProtected);
            let demote_self = service
                .update_member_role(
                    org.id,
                    alice.user_id,
                    alice.user_id,
                    &AccountRole::Member,
                )
                .boxed().await
                .expect_err("last owner cannot be demoted");
            assert_eq!(demote_self, TenancyServiceError::LastOwnerProtected);

            // Successful member removal (admin Carol) emits audit and clears RBAC rows.
            service
                .remove_member(org.id, alice.user_id, carol.user_id)
                .boxed().await
                .expect("owner removes admin");
            assert_eq!(
                kit_tenancy::membership_role(org.id, carol.user_id).boxed().await?,
                None
            );

            // Promoting a second owner allows demoting the original owner.
            let promoted = service
                .update_member_role(org.id, alice.user_id, dave.user_id, &AccountRole::Owner)
                .boxed().await
                .expect("promote dave owner");
            assert_eq!(promoted.role, AccountRole::Owner);
            let demoted = service
                .update_member_role(org.id, alice.user_id, alice.user_id, &AccountRole::Member)
                .boxed().await
                .expect("demote alice after second owner");
            assert_eq!(demoted.role, AccountRole::Member);
            assert_eq!(
                kit_tenancy::membership_role(org.id, dave.user_id).boxed().await?,
                Some(AccountRole::Owner)
            );
            let alice_member_subject = rbac
                .verified_subject(alice.user_id, org.id)
                .boxed().await
                .expect("alice member subject");
            let alice_perms = rbac
                .effective_permissions(&alice_member_subject)
                .boxed().await
                .expect("alice perms");
            assert_eq!(
                alice_perms,
                sorted_perms([PERM_ACCOUNT_READ.to_owned(), PERM_MEMBERS_READ.to_owned()])
            );

            let events = audit_hook.snapshot();
            let actions: Vec<&str> = events.iter().map(|event| event.action.as_str()).collect();
            assert!(actions.contains(&AUDIT_MEMBER_ROLE_UPDATED), "{actions:?}");
            assert!(actions.contains(&AUDIT_MEMBER_REMOVED), "{actions:?}");
            assert_eq!(
                actions.iter().filter(|a| **a == AUDIT_MEMBER_REMOVED).count(),
                1
            );
            assert!(actions
                .iter()
                .filter(|a| **a == AUDIT_MEMBER_ROLE_UPDATED)
                .count()
                >= 2);

            println!(
                "PROOF rbac_spatie: owner_perms=8 admin_perms=7 member_perms=2 recruiter_perms=3 role_label_not_checked=true global_role_rust=rejected global_role_db=23502 wildcard_disabled=true rogue_model_has_roles=inserted+denied verified_subject=NotAMember authorizer_rogue=false require_tenant_rogue=403 escalation_blocked=4/4 last_owner=LastOwnerProtected second_owner_promote=ok original_owner_demote=ok authorizer_anonymous=false authorizer_no_account=false authorizer_owner_delete=true authorizer_recruiter_invite=true authorizer_recruiter_delete=false audit_member_role_updated={} audit_member_removed=1",
                actions.iter().filter(|a| **a == AUDIT_MEMBER_ROLE_UPDATED).count()
            );
            Ok(())
        })
        .boxed().await
    })
    .boxed().await
    .expect("test 04");
}


#[tokio::test]
async fn test_05_http_middleware_reverb_channel_and_privacy_hook() {
    let app = test_app(2);
    app.scope(async || -> laravel::Result<()> {
        Box::pin(async {
            reset_database().await?;
            let mailer = FakeAuthMailer::default();
            let (service, _rbac) = make_service(TenancyConfig::default());
            let mut raw_tokens: Vec<String> = Vec::new();

            let alice = service
                .signup("alice-http@example.com", "Alice")
                .boxed().await
                .expect("alice");
            let alice_personal = alice.personal_account_id.expect("alice personal");
            let alice_org = service
                .create_organization(alice.user_id, "Alice Org", "alice-org")
                .boxed().await
                .expect("alice org");
            let bob = service
                .signup("bob-http@example.com", "Bob")
                .boxed().await
                .expect("bob");
            let carol = service
                .signup("carol-http@example.com", "Carol")
                .boxed().await
                .expect("carol");
            let carol_org = service
                .create_organization(carol.user_id, "Carol Org", "carol-org")
                .boxed().await
                .expect("carol org");
            let dave = service
                .signup("dave-http@example.com", "Dave")
                .boxed().await
                .expect("dave");
            let frank = service
                .signup("frank-http@example.com", "Frank")
                .boxed().await
                .expect("frank");
            let anna = service
                .signup("anna-http@example.com", "Anna")
                .boxed().await
                .expect("anna");
            let grace = service
                .signup("grace-http@example.com", "Grace")
                .boxed().await
                .expect("grace");
            let grace_org = service
                .create_organization(grace.user_id, "Grace Org", "grace-org")
                .boxed().await
                .expect("grace solo org");

            // Carol invites Anna twice; Anna accepts one, leaving one pending.
            let inv_anna1 = service
                .create_invitation(
                    carol_org.id,
                    carol.user_id,
                    "Carol",
                    "anna-http@example.com",
                    &AccountRole::Member,
                    &mailer,
                )
                .boxed().await
                .expect("anna inv1");
            raw_tokens.push(inv_anna1.raw_token.expose_secret().to_owned());
            let inv_anna2 = service
                .create_invitation(
                    carol_org.id,
                    carol.user_id,
                    "Carol",
                    "anna-http@example.com",
                    &AccountRole::Member,
                    &mailer,
                )
                .boxed().await
                .expect("anna inv2");
            raw_tokens.push(inv_anna2.raw_token.expose_secret().to_owned());
            service
                .accept_invitation(
                    carol_org.id,
                    anna.user_id,
                    inv_anna1.raw_token.expose_secret(),
                )
                .boxed().await
                .expect("anna accepts inv1");

            // Carol invites Alice twice; Alice accepts one, leaving one pending.
            let inv_alice1 = service
                .create_invitation(
                    carol_org.id,
                    carol.user_id,
                    "Carol",
                    "alice-http@example.com",
                    &AccountRole::Member,
                    &mailer,
                )
                .boxed().await
                .expect("alice inv1");
            raw_tokens.push(inv_alice1.raw_token.expose_secret().to_owned());
            let inv_alice2 = service
                .create_invitation(
                    carol_org.id,
                    carol.user_id,
                    "Carol",
                    "alice-http@example.com",
                    &AccountRole::Member,
                    &mailer,
                )
                .boxed().await
                .expect("alice inv2");
            raw_tokens.push(inv_alice2.raw_token.expose_secret().to_owned());
            service
                .accept_invitation(
                    carol_org.id,
                    alice.user_id,
                    inv_alice1.raw_token.expose_secret(),
                )
                .boxed().await
                .expect("alice accepts inv1");

            // Alice Org members: Dave admin, Frank member, plus one pending invite.
            let inv_dave = service
                .create_invitation(
                    alice_org.id,
                    alice.user_id,
                    "Alice",
                    "dave-http@example.com",
                    &AccountRole::Admin,
                    &mailer,
                )
                .boxed().await
                .expect("dave inv");
            raw_tokens.push(inv_dave.raw_token.expose_secret().to_owned());
            service
                .accept_invitation(
                    alice_org.id,
                    dave.user_id,
                    inv_dave.raw_token.expose_secret(),
                )
                .boxed().await
                .expect("dave accepts");
            let inv_frank = service
                .create_invitation(
                    alice_org.id,
                    alice.user_id,
                    "Alice",
                    "frank-http@example.com",
                    &AccountRole::Member,
                    &mailer,
                )
                .boxed().await
                .expect("frank inv");
            raw_tokens.push(inv_frank.raw_token.expose_secret().to_owned());
            service
                .accept_invitation(
                    alice_org.id,
                    frank.user_id,
                    inv_frank.raw_token.expose_secret(),
                )
                .boxed().await
                .expect("frank accepts");
            let pending_invite = service
                .create_invitation(
                    alice_org.id,
                    alice.user_id,
                    "Alice",
                    "invitee-http@example.com",
                    &AccountRole::Member,
                    &mailer,
                )
                .boxed().await
                .expect("pending invite");
            raw_tokens.push(pending_invite.raw_token.expose_secret().to_owned());

            // Grace solo org seed data for cascade deletion proof.
            let grace_inv = service
                .create_invitation(
                    grace_org.id,
                    grace.user_id,
                    "Grace",
                    "grace-invitee@example.com",
                    &AccountRole::Member,
                    &mailer,
                )
                .boxed().await
                .expect("grace inv");
            raw_tokens.push(grace_inv.raw_token.expose_secret().to_owned());

            // --- HTTP RequireTenant middleware ---
            app.get("/api/tenant-probe")
                .header("x-account-id", alice_org.id.to_string())
                .await
                .assert_unauthorized();
            app.get("/api/tenant-probe")
                .header("x-test-user-id", alice.user_id.to_string())
                .await
                .assert_bad_request();
            app.get("/api/tenant-probe")
                .header("x-test-user-id", alice.user_id.to_string())
                .header("x-account-id", "not-a-uuid")
                .await
                .assert_bad_request();
            app.get("/api/tenant-probe")
                .header("x-test-user-id", bob.user_id.to_string())
                .header("x-account-id", alice_org.id.to_string())
                .await
                .assert_forbidden();
            app.get("/api/tenant-probe")
                .header("x-test-user-id", bob.user_id.to_string())
                .header("x-account-id", alice_personal.to_string())
                .await
                .assert_forbidden();
            app.get("/api/tenant-probe")
                .header("x-test-user-id", bob.user_id.to_string())
                .header("x-account-id", Uuid::now_v7().to_string())
                .await
                .assert_forbidden();

            let authorized = app
                .get("/api/tenant-probe")
                .header("x-test-user-id", alice.user_id.to_string())
                .header("x-account-id", alice_org.id.to_string())
                .await;
            authorized.assert_ok();
            let body = authorized.json();
            assert_eq!(body["tenant"]["account_id"], alice_org.id.to_string());
            assert_eq!(body["tenant"]["user_id"], alice.user_id.to_string());
            assert_eq!(body["tenant"]["role"], "owner");
            assert_eq!(body["tenant_context"]["account_id"], alice_org.id.to_string());
            assert_eq!(body["account_id_context"], alice_org.id.to_string());
            let actor_perms: BTreeSet<String> = body["actor"]["permissions"]
                .as_array()
                .expect("actor permissions")
                .iter()
                .map(|value| value.as_str().expect("permission str").to_owned())
                .collect();
            let expected_perms: BTreeSet<String> =
                TENANCY_PERMISSIONS.iter().map(|perm| (*perm).to_owned()).collect();
            assert_eq!(actor_perms, expected_perms);

            // Active tenant switch to Alice's personal account.
            let switched = app
                .get("/api/tenant-probe")
                .header("x-test-user-id", alice.user_id.to_string())
                .header("x-account-id", alice_personal.to_string())
                .await;
            switched.assert_ok();
            let switched_body = switched.json();
            assert_eq!(
                switched_body["tenant"]["account_id"],
                alice_personal.to_string()
            );
            assert_eq!(switched_body["tenant"]["role"], "owner");
            assert_eq!(
                switched_body["tenant_context"]["account_id"],
                alice_personal.to_string()
            );
            assert_eq!(
                switched_body["account_id_context"],
                alice_personal.to_string()
            );

            // --- Reverb /broadcasting/auth ---
            let broadcast_auth = |user_header: Option<String>, account: AccountId| {
                let wire = format!("private-account.{account}.notifications");
                let app = &app;
                async move {
                    let mut request = app.post("/broadcasting/auth").json(json!({
                        "socket_id": "3.97",
                        "channel_name": wire,
                    }));
                    if let Some(user) = user_header {
                        request = request.header("x-test-user-id", user);
                    }
                    request.await
                }
            };
            let member_broadcast =
                broadcast_auth(Some(alice.user_id.to_string()), alice_org.id).await;
            member_broadcast.assert_ok();
            assert!(member_broadcast.json()["auth"].as_str().is_some());
            broadcast_auth(Some(bob.user_id.to_string()), alice_org.id)
                .await
                .assert_forbidden();
            broadcast_auth(None, alice_org.id).await.assert_forbidden();

            // --- Page props derive can_* strictly from effective permissions ---
            let owner_settings = service
                .account_settings_page_props(alice_org.id, alice.user_id)
                .boxed().await
                .expect("owner settings");
            assert!(owner_settings.can_update);
            assert!(owner_settings.can_delete);
            let owner_members = service
                .members_page_props(alice_org.id, alice.user_id)
                .boxed().await
                .expect("owner members");
            assert!(owner_members.can_invite);
            assert!(owner_members.can_update_role);
            assert!(owner_members.can_remove_member);
            assert!(owner_members.can_revoke_invitation);
            assert!(owner_members
                .pending_invitations
                .iter()
                .any(|invitation| invitation.email == "invitee-http@example.com"));
            assert_eq!(owner_members.members.len(), 3);

            let admin_settings = service
                .account_settings_page_props(alice_org.id, dave.user_id)
                .boxed().await
                .expect("admin settings");
            assert!(admin_settings.can_update);
            assert!(!admin_settings.can_delete);
            let admin_members = service
                .members_page_props(alice_org.id, dave.user_id)
                .boxed().await
                .expect("admin members");
            assert!(admin_members.can_invite);
            assert!(admin_members.can_update_role);
            assert!(admin_members.can_remove_member);
            assert!(admin_members.can_revoke_invitation);

            let member_settings = service
                .account_settings_page_props(alice_org.id, frank.user_id)
                .boxed().await
                .expect("member settings");
            assert!(!member_settings.can_update);
            assert!(!member_settings.can_delete);
            let member_members = service
                .members_page_props(alice_org.id, frank.user_id)
                .boxed().await
                .expect("member members");
            assert!(!member_members.can_invite);
            assert!(!member_members.can_update_role);
            assert!(!member_members.can_remove_member);
            assert!(!member_members.can_revoke_invitation);

            let hashes: Vec<String> = raw_tokens
                .iter()
                .map(|token| hash_invitation_token(token))
                .collect();
            for props in [
                serde_json::to_string(&owner_settings).expect("settings json"),
                serde_json::to_string(&owner_members).expect("members json"),
            ] {
                assert!(!props.contains("token_hash"), "{props}");
                assert!(!props.contains("tokenHash"), "{props}");
                for token in &raw_tokens {
                    assert!(!props.contains(token), "raw token in page props");
                }
                for hash in &hashes {
                    assert!(!props.contains(hash), "token hash in page props");
                }
            }

            // --- Privacy export ---
            let privacy = TenancyPrivacyHook::default();
            let export = privacy
                .export(&PrivacySubject {
                    user_id: alice.user_id,
                    account_id: None,
                })
                .boxed().await
                .expect("export alice");
            assert_eq!(export.module_id, MODULE_ID);
            let records = &export.records;
            assert_eq!(records["user"]["id"], alice.user_id.to_string());
            assert_eq!(records["user"]["email"], "alice-http@example.com");
            let owned_accounts: BTreeSet<String> = records["owned_accounts"]
                .as_array()
                .expect("owned accounts")
                .iter()
                .map(|value| value["id"].as_str().expect("account id").to_owned())
                .collect();
            assert!(owned_accounts.contains(&alice_personal.to_string()));
            assert!(owned_accounts.contains(&alice_org.id.to_string()));
            let memberships: BTreeSet<String> = records["memberships"]
                .as_array()
                .expect("memberships")
                .iter()
                .map(|value| value["accountId"].as_str().expect("accountId").to_owned())
                .collect();
            assert!(memberships.contains(&alice_personal.to_string()));
            assert!(memberships.contains(&alice_org.id.to_string()));
            assert!(memberships.contains(&carol_org.id.to_string()));
            let invitations = records["invitations"].as_array().expect("invitations");
            assert!(invitations.len() >= 2, "{invitations:?}");
            let export_json = serde_json::to_string(&export).expect("export json");
            assert!(!export_json.contains("token_hash"));
            assert!(!export_json.contains("tokenHash"));
            for token in &raw_tokens {
                assert!(!export_json.contains(token), "raw token in export");
            }
            for hash in &hashes {
                assert!(!export_json.contains(hash), "token hash in export");
            }

            // --- Privacy delete refusal for sole owner with active members ---
            let refused = privacy
                .delete(&PrivacySubject {
                    user_id: alice.user_id,
                    account_id: None,
                })
                .boxed().await
                .expect("delete refusal report");
            assert_eq!(refused.module_id, MODULE_ID);
            assert_eq!(refused.records_affected, 0);
            assert!(refused
                .retained_reason
                .as_deref()
                .is_some_and(|reason| reason.contains("sole owner")));
            let admin = db::connection("admin")?;
            let alice_uuid = alice.user_id.as_uuid();
            let alice_exists = db::query!(
                &admin,
                "SELECT count(*) AS count FROM users WHERE id = {alice_uuid}"
            )
            .scalar::<i64>()
            .boxed().await?
            .unwrap_or(0);
            assert_eq!(alice_exists, 1);
            let alice_org_uuid = alice_org.id.as_uuid();
            let org_exists = db::query!(
                &admin,
                "SELECT count(*) AS count FROM accounts WHERE id = {alice_org_uuid}"
            )
            .scalar::<i64>()
            .boxed().await?
            .unwrap_or(0);
            assert_eq!(org_exists, 1);

            // --- Privacy anonymize ---
            let anonymized = privacy
                .anonymize(&PrivacySubject {
                    user_id: anna.user_id,
                    account_id: None,
                })
                .boxed().await
                .expect("anonymize anna");
            assert_eq!(anonymized.module_id, MODULE_ID);
            assert_eq!(anonymized.records_affected, 2);
            assert!(anonymized.retained_reason.is_none());
            let anna_uuid = anna.user_id.as_uuid();
            #[derive(db::FromRow)]
            struct AnonUserRow {
                name: String,
                email: String,
            }
            let anon_row = db::query!(
                &admin,
                "SELECT name, email FROM users WHERE id = {anna_uuid}"
            )
            .select_one_as::<AnonUserRow>()
            .boxed().await?
            .expect("anna row");
            assert_eq!(anon_row.name, "Deleted User");
            assert_eq!(
                anon_row.email,
                format!("deleted-{anna_uuid}@anonymized.invalid")
            );
            #[derive(db::FromRow)]
            struct InvitationFlags {
                accepted_at: Option<jiff::Timestamp>,
                revoked_at: Option<jiff::Timestamp>,
            }
            let anna_inv2_uuid = inv_anna2.invitation.id.as_uuid();
            let flags2 = db::query!(
                &admin,
                "SELECT accepted_at, revoked_at FROM account_invitations WHERE id = {anna_inv2_uuid}"
            )
            .select_one_as::<InvitationFlags>()
            .boxed().await?
            .expect("anna inv2 row");
            assert!(flags2.accepted_at.is_none());
            assert!(flags2.revoked_at.is_some());
            let anna_inv1_uuid = inv_anna1.invitation.id.as_uuid();
            let flags1 = db::query!(
                &admin,
                "SELECT accepted_at, revoked_at FROM account_invitations WHERE id = {anna_inv1_uuid}"
            )
            .select_one_as::<InvitationFlags>()
            .boxed().await?
            .expect("anna inv1 row");
            assert!(flags1.accepted_at.is_some());
            assert!(flags1.revoked_at.is_none());

            // --- Privacy delete: normal member cascades cleanly ---
            let deleted_frank = privacy
                .delete(&PrivacySubject {
                    user_id: frank.user_id,
                    account_id: None,
                })
                .boxed().await
                .expect("delete frank");
            assert_eq!(deleted_frank.module_id, MODULE_ID);
            assert!(deleted_frank.records_affected > 0);
            assert!(deleted_frank.retained_reason.is_none());
            let frank_uuid = frank.user_id.as_uuid();
            let frank_users = db::query!(
                &admin,
                "SELECT count(*) AS count FROM users WHERE id = {frank_uuid}"
            )
            .scalar::<i64>()
            .boxed().await?
            .unwrap_or(0);
            assert_eq!(frank_users, 0);
            let frank_memberships = db::query!(
                &admin,
                "SELECT count(*) AS count FROM account_memberships WHERE user_id = {frank_uuid}"
            )
            .scalar::<i64>()
            .boxed().await?
            .unwrap_or(0);
            assert_eq!(frank_memberships, 0);
            let frank_roles = db::query!(
                &admin,
                "SELECT count(*) AS count FROM model_has_roles
                 WHERE model_type = 'user' AND model_id = {frank_uuid}"
            )
            .scalar::<i64>()
            .boxed().await?
            .unwrap_or(0);
            assert_eq!(frank_roles, 0);
            let frank_personal = db::query!(
                &admin,
                "SELECT count(*) AS count FROM accounts WHERE owner_user_id = {frank_uuid} AND kind = 'personal'"
            )
            .scalar::<i64>()
            .boxed().await?
            .unwrap_or(0);
            assert_eq!(frank_personal, 0);

            // --- Privacy delete: user with solo org cascades all RLS child rows ---
            let grace_org_uuid = grace_org.id.as_uuid();
            let grace_role_ids: Vec<Uuid> = db::query!(
                &admin,
                "SELECT id FROM roles WHERE account_id = {grace_org_uuid} ORDER BY id"
            )
            .select_as::<IdUuidRow>()
            .boxed().await?
            .into_iter()
            .map(|row| row.id)
            .collect();
            assert_eq!(grace_role_ids.len(), 3);
            let deleted_grace = privacy
                .delete(&PrivacySubject {
                    user_id: grace.user_id,
                    account_id: None,
                })
                .boxed().await
                .expect("delete grace");
            assert!(deleted_grace.records_affected > 0);
            assert!(deleted_grace.retained_reason.is_none());
            let grace_uuid = grace.user_id.as_uuid();
            let grace_users = db::query!(
                &admin,
                "SELECT count(*) AS count FROM users WHERE id = {grace_uuid}"
            )
            .scalar::<i64>()
            .boxed().await?
            .unwrap_or(0);
            assert_eq!(grace_users, 0);
            let grace_org_accounts = db::query!(
                &admin,
                "SELECT count(*) AS count FROM accounts WHERE id = {grace_org_uuid}"
            )
            .scalar::<i64>()
            .boxed().await?
            .unwrap_or(0);
            assert_eq!(grace_org_accounts, 0);
            for (table, count) in [
                (
                    "account_memberships",
                    admin_scalar_for_account("account_memberships", grace_org.id).boxed().await?,
                ),
                (
                    "account_invitations",
                    admin_scalar_for_account("account_invitations", grace_org.id).boxed().await?,
                ),
                (
                    "roles",
                    admin_scalar_for_account("roles", grace_org.id).boxed().await?,
                ),
                (
                    "model_has_roles",
                    admin_scalar_for_account("model_has_roles", grace_org.id).boxed().await?,
                ),
                (
                    "model_has_permissions",
                    admin_scalar_for_account("model_has_permissions", grace_org.id).boxed().await?,
                ),
            ] {
                assert_eq!(count, 0, "grace org {table} rows remained");
            }
            for role_id in &grace_role_ids {
                let rhp = db::query!(
                    &admin,
                    "SELECT count(*) AS count FROM role_has_permissions WHERE role_id = {role_id}"
                )
                .scalar::<i64>()
                .boxed().await?
                .unwrap_or(0);
                assert_eq!(rhp, 0, "grace role_has_permissions rows remained");
            }
            let remaining_permissions = db::query!(
                &admin,
                "SELECT count(*) AS count FROM permissions"
            )
            .scalar::<i64>()
            .boxed().await?
            .unwrap_or(0);
            assert!(remaining_permissions >= 8);

            println!(
                "PROOF http_middleware: unauth=401 missing_header=400 invalid_uuid=400 spoof_cross_tenant=403 unknown_account=403 nonmember=403 authorized=200 permissions=8 active_tenant_switch=200 context_match=true; PROOF reverb_channel: member=200 nonmember=403 unauth=403 auth_signature=true; PROOF privacy_hook: export_user=true owned_accounts={} memberships={} invitations={} token_hash_absent=true delete_sole_owner_retained=true records_affected=0 anonymize_scrubbed=true anonymize_revoked=1 anonymize_affected=2 delete_member_affected={} delete_solo_org_affected={} cascade_children_zero=true; PROOF page_props: owner=update+delete admin=update_only member=none token_hash_absent=true",
                owned_accounts.len(),
                memberships.len(),
                invitations.len(),
                deleted_frank.records_affected,
                deleted_grace.records_affected
            );
            Ok(())
        })
        .await
    })
    .boxed().await
    .expect("test 05");
}

#[derive(db::FromRow)]
struct IdUuidRow {
    id: Uuid,
}


#[tokio::test]
async fn test_06_rls_invariant_role_separation_and_force_rls() {
    let app = test_app(2);
    app.scope(async || -> laravel::Result<()> {
        Box::pin(async {
            reset_database().await?;
            let mailer = FakeAuthMailer::default();
            let (base_service, _) = make_service(
                TenancyConfig::default().with_account_mode(AccountMode::OrganizationsOnly),
            );
            let (audit_registry, audit_hook) = audit_with_recorder();
            let service = base_service.with_audit_registry(audit_registry);

            let alice = service
                .signup("alice-rls6@example.com", "Alice")
                .boxed().await
                .expect("alice");
            assert!(alice.personal_account_id.is_none());
            let org_a = service
                .create_organization(alice.user_id, "RLS A", "rls-a")
                .boxed().await
                .expect("org a");
            let account_a = org_a.id;
            let bob = service
                .signup("bob-rls6@example.com", "Bob")
                .boxed().await
                .expect("bob");
            let org_b = service
                .create_organization(bob.user_id, "RLS B", "rls-b")
                .boxed().await
                .expect("org b");
            let account_b = org_b.id;
            let account_b_uuid = account_b.as_uuid();

            let inv_a = service
                .create_invitation(
                    account_a,
                    alice.user_id,
                    "Alice",
                    "invite-a6@example.com",
                    &AccountRole::Member,
                    &mailer,
                )
                .boxed().await
                .expect("invite a");
            let _ = inv_a;
            let inv_b = service
                .create_invitation(
                    account_b,
                    bob.user_id,
                    "Bob",
                    "invite-b6@example.com",
                    &AccountRole::Member,
                    &mailer,
                )
                .boxed().await
                .expect("invite b");
            let _ = inv_b;

            // Seed model_has_permissions for tenant A only.
            let alice_uuid = alice.user_id.as_uuid();
            let account_a_uuid = account_a.as_uuid();
            with_tenant_tx(account_a, async move |tx| -> laravel::Result<()> {
                db::query!(
                    tx,
                    "INSERT INTO model_has_permissions
                        (permission_id, model_type, model_id, account_id)
                     SELECT id, 'user', {alice_uuid}, {account_a_uuid}
                     FROM permissions
                     WHERE name = 'account.read' AND guard_name = 'web'"
                )
                .insert()
                .boxed().await?;
                Ok(())
            })
            .boxed().await?;

            let admin = db::connection("admin")?;

            // --- pg_roles separation ---
            #[derive(db::FromRow)]
            struct RoleRow {
                rolname: String,
                rolsuper: bool,
                rolbypassrls: bool,
                rolinherit: bool,
                rolcanlogin: bool,
            }
            let role_rows = db::query!(
                &admin,
                "SELECT rolname, rolsuper, rolbypassrls, rolinherit, rolcanlogin
                 FROM pg_roles
                 WHERE rolname IN ('app_user', 'migrator_admin')
                 ORDER BY rolname"
            )
            .select_as::<RoleRow>()
            .boxed().await?;
            assert_eq!(role_rows.len(), 2);
            let app_role = role_rows
                .iter()
                .find(|row| row.rolname == "app_user")
                .expect("app_user");
            assert!(!app_role.rolsuper);
            assert!(!app_role.rolbypassrls);
            assert!(!app_role.rolinherit);
            assert!(app_role.rolcanlogin);
            let migrator_role = role_rows
                .iter()
                .find(|row| row.rolname == "migrator_admin")
                .expect("migrator_admin");
            assert!(!migrator_role.rolsuper);
            assert!(migrator_role.rolbypassrls);
            assert!(migrator_role.rolcanlogin);

            // --- table ownership and FORCE RLS flags ---
            #[derive(db::FromRow)]
            struct ClassRow {
                relname: String,
                tableowner: String,
                relrowsecurity: bool,
                relforcerowsecurity: bool,
            }
            let class_rows = db::query!(
                &admin,
                "SELECT c.relname, pg_get_userbyid(c.relowner) AS tableowner,
                        c.relrowsecurity, c.relforcerowsecurity
                 FROM pg_class AS c
                 JOIN pg_namespace AS n ON n.oid = c.relnamespace
                 WHERE n.nspname = 'public' AND c.relkind = 'r'
                 ORDER BY c.relname"
            )
            .select_as::<ClassRow>()
            .boxed().await?;
            let all_tables = [
                "users",
                "accounts",
                "account_memberships",
                "account_invitations",
                "permissions",
                "roles",
                "role_has_permissions",
                "model_has_roles",
                "model_has_permissions",
                "kit_tenancy_migrations",
            ];
            for table in all_tables {
                let row = class_rows
                    .iter()
                    .find(|row| row.relname == table)
                    .unwrap_or_else(|| panic!("table {table} missing"));
                assert_eq!(row.tableowner, "migrator_admin", "{table}");
            }
            let rls_tables = [
                "account_memberships",
                "account_invitations",
                "roles",
                "role_has_permissions",
                "model_has_roles",
                "model_has_permissions",
            ];
            for table in rls_tables {
                let row = class_rows
                    .iter()
                    .find(|row| row.relname == table)
                    .expect("rls table");
                assert!(row.relrowsecurity, "{table} RLS disabled");
                assert!(row.relforcerowsecurity, "{table} FORCE RLS disabled");
            }
            for table in ["users", "accounts", "permissions"] {
                let row = class_rows
                    .iter()
                    .find(|row| row.relname == table)
                    .expect("global table");
                assert!(!row.relrowsecurity, "{table} should be global");
                assert!(!row.relforcerowsecurity, "{table} should be global");
            }

            // --- SET ROLE escalation fails ---
            let set_role_err = db::query!("SET ROLE migrator_admin")
                .statement()
                .boxed().await
                .expect_err("app_user cannot SET ROLE migrator_admin");
            assert_eq!(sqlstate(&set_role_err).as_deref(), Some("42501"));
            assert_eq!(
                app_scalar_string("SELECT current_user").boxed().await?.as_deref(),
                Some("app_user")
            );

            // --- DDL denied ---
            let ddl_err = db::query!("CREATE TABLE app_user_should_not_create (id INTEGER)")
                .statement()
                .boxed().await
                .expect_err("app_user cannot create tables");
            assert_eq!(sqlstate(&ddl_err).as_deref(), Some("42501"));
            let created_tables = db::query!(
                &admin,
                "SELECT count(*) AS count FROM pg_class WHERE relname = 'app_user_should_not_create'"
            )
            .scalar::<i64>()
            .boxed().await?
            .unwrap_or(0);
            assert_eq!(created_tables, 0);
            let schema_create = db::query!(
                &admin,
                "SELECT has_schema_privilege('app_user', 'public', 'CREATE')"
            )
            .scalar::<bool>()
            .boxed().await?
            .unwrap_or(true);
            assert!(!schema_create);

            // --- DML-only privileges on the 9 data tables ---
            let data_tables = [
                "users",
                "accounts",
                "account_memberships",
                "account_invitations",
                "permissions",
                "roles",
                "role_has_permissions",
                "model_has_roles",
                "model_has_permissions",
            ];
            for table in data_tables {
                for (privilege, expected) in [
                    ("SELECT", true),
                    ("INSERT", true),
                    ("UPDATE", true),
                    ("DELETE", true),
                    ("TRUNCATE", false),
                    ("TRIGGER", false),
                    ("REFERENCES", false),
                ] {
                    let sql = format!(
                        "SELECT has_table_privilege('app_user', 'public.{table}', '{privilege}')"
                    );
                    let actual = admin
                        .query(db::AssertSqlSafe(sql))
                        .scalar::<bool>()
                        .boxed().await?
                        .unwrap_or(false);
                    assert_eq!(actual, expected, "{table} {privilege}");
                }
            }
            for privilege in ["SELECT", "INSERT", "UPDATE", "DELETE"] {
                let sql = format!(
                    "SELECT has_table_privilege('app_user', 'public.kit_tenancy_migrations', '{privilege}')"
                );
                let actual = admin
                    .query(db::AssertSqlSafe(sql))
                    .scalar::<bool>()
                    .boxed().await?
                    .unwrap_or(true);
                assert!(!actual, "ledger {privilege} must be denied");
            }
            let ledger_select = db::query!("SELECT count(*) AS count FROM kit_tenancy_migrations")
                .scalar::<i64>()
                .boxed().await
                .expect_err("ledger SELECT denied");
            assert_eq!(sqlstate(&ledger_select).as_deref(), Some("42501"));
            let ledger_insert = db::query!(
                "INSERT INTO kit_tenancy_migrations (name) VALUES ('forged')"
            )
            .insert()
            .boxed().await
            .expect_err("ledger INSERT denied");
            assert_eq!(sqlstate(&ledger_insert).as_deref(), Some("42501"));
            let ledger_update = db::query!(
                "UPDATE kit_tenancy_migrations SET name = name"
            )
            .update()
            .boxed().await
            .expect_err("ledger UPDATE denied");
            assert_eq!(sqlstate(&ledger_update).as_deref(), Some("42501"));
            let ledger_delete = db::query!("DELETE FROM kit_tenancy_migrations")
                .delete()
                .boxed().await
                .expect_err("ledger DELETE denied");
            assert_eq!(sqlstate(&ledger_delete).as_deref(), Some("42501"));

            // --- Unscoped app_user sees zero rows; migrator_admin sees both tenants ---
            for table in rls_tables {
                let sql = format!("SELECT count(*) FROM {table}");
                let app_count = db::default_connection()?
                    .query(db::AssertSqlSafe(sql))
                    .scalar::<i64>()
                    .boxed().await?
                    .unwrap_or(-1);
                assert_eq!(app_count, 0, "unscoped app_user saw rows in {table}");
            }
            let expectations = [
                ("account_memberships", 2_i64),
                ("account_invitations", 2),
                ("roles", 6),
                ("role_has_permissions", 34),
                ("model_has_roles", 2),
                ("model_has_permissions", 1),
            ];
            for (table, expected) in expectations {
                let sql = format!("SELECT count(*) FROM {table}");
                let total = admin
                    .query(db::AssertSqlSafe(sql))
                    .scalar::<i64>()
                    .boxed().await?
                    .unwrap_or(-1);
                assert_eq!(total, expected, "admin total {table}");
            }
            assert_eq!(admin_scalar_for_account("account_memberships", account_b).boxed().await?, 1);
            assert_eq!(admin_scalar_for_account("account_invitations", account_b).boxed().await?, 1);
            assert_eq!(admin_scalar_for_account("roles", account_b).boxed().await?, 3);
            assert_eq!(admin_scalar_for_account("model_has_roles", account_b).boxed().await?, 1);
            assert_eq!(admin_scalar_for_account("model_has_permissions", account_a).boxed().await?, 1);
            assert_eq!(admin_scalar_for_account("model_has_permissions", account_b).boxed().await?, 0);
            let b_roles: Vec<Uuid> = db::query!(
                &admin,
                "SELECT id FROM roles WHERE account_id = {account_b_uuid}"
            )
            .select_as::<IdUuidRow>()
            .boxed().await?
            .into_iter()
            .map(|row| row.id)
            .collect();
            assert_eq!(b_roles.len(), 3);
            let mut b_rhp = 0_i64;
            for role_id in &b_roles {
                b_rhp += db::query!(
                    &admin,
                    "SELECT count(*) AS count FROM role_has_permissions WHERE role_id = {role_id}"
                )
                .scalar::<i64>()
                .boxed().await?
                .unwrap_or(0);
            }
            assert_eq!(b_rhp, 17);

            // --- delete_account cascades under app_user + fail-closed RLS ---
            let org_c = service
                .create_organization(alice.user_id, "Cascade Org", "cascade-org")
                .boxed().await
                .expect("cascade org");
            let _ = service
                .create_invitation(
                    org_c.id,
                    alice.user_id,
                    "Alice",
                    "cascade-invite@example.com",
                    &AccountRole::Member,
                    &mailer,
                )
                .boxed().await
                .expect("cascade invite");
            let org_c_uuid = org_c.id.as_uuid();
            with_tenant_tx(org_c.id, async move |tx| -> laravel::Result<()> {
                db::query!(
                    tx,
                    "INSERT INTO model_has_permissions
                        (permission_id, model_type, model_id, account_id)
                     SELECT id, 'user', {alice_uuid}, {org_c_uuid}
                     FROM permissions
                     WHERE name = 'account.read' AND guard_name = 'web'"
                )
                .insert()
                .boxed().await?;
                Ok(())
            })
            .boxed().await?;
            assert_eq!(admin_scalar_for_account("account_memberships", org_c.id).boxed().await?, 1);
            assert_eq!(admin_scalar_for_account("account_invitations", org_c.id).boxed().await?, 1);
            assert_eq!(admin_scalar_for_account("roles", org_c.id).boxed().await?, 3);
            assert_eq!(admin_scalar_for_account("model_has_roles", org_c.id).boxed().await?, 1);
            assert_eq!(admin_scalar_for_account("model_has_permissions", org_c.id).boxed().await?, 1);

            service
                .delete_account(org_c.id, alice.user_id)
                .boxed().await
                .expect("delete cascade org");
            assert_eq!(admin_scalar_for_account("account_memberships", org_c.id).boxed().await?, 0);
            assert_eq!(admin_scalar_for_account("account_invitations", org_c.id).boxed().await?, 0);
            assert_eq!(admin_scalar_for_account("roles", org_c.id).boxed().await?, 0);
            assert_eq!(admin_scalar_for_account("model_has_roles", org_c.id).boxed().await?, 0);
            assert_eq!(admin_scalar_for_account("model_has_permissions", org_c.id).boxed().await?, 0);
            let org_c_account = db::query!(
                &admin,
                "SELECT count(*) AS count FROM accounts WHERE id = {org_c_uuid}"
            )
            .scalar::<i64>()
            .boxed().await?
            .unwrap_or(0);
            assert_eq!(org_c_account, 0);
            // Other tenants untouched.
            assert_eq!(admin_scalar_i64("SELECT count(*) FROM account_memberships").boxed().await?, 2);
            assert_eq!(admin_scalar_i64("SELECT count(*) FROM account_invitations").boxed().await?, 2);
            assert_eq!(admin_scalar_i64("SELECT count(*) FROM roles").boxed().await?, 6);
            assert_eq!(admin_scalar_i64("SELECT count(*) FROM role_has_permissions").boxed().await?, 34);
            assert_eq!(admin_scalar_i64("SELECT count(*) FROM model_has_roles").boxed().await?, 2);
            let events = audit_hook.snapshot();
            assert!(events
                .iter()
                .any(|event| event.action == AUDIT_ACCOUNT_DELETED));

            println!(
                "PROOF rls_role_separation: app_user=LOGIN,NOSUPERUSER,NOBYPASSRLS,NOINHERIT migrator_admin=LOGIN,NOSUPERUSER,BYPASSRLS; tables_owned_by_migrator={all_tables_len}/{all_tables_len}; force_rls_tables={rls_tables_len}/6; global_non_rls=users,accounts,permissions; set_role=42501 create_table=42501; dml_grants=9/9_tables_select_insert_update_delete_only; ledger_privileges=denied select+insert+update+delete=42501; unscoped_app_rows=0/6_tables; admin_sees_tenants=2/2 memberships=2 invitations=2 roles=6 role_has_permissions=34 model_has_roles=2 model_has_permissions=1; delete_account_cascade=ok children_remaining=0 other_tenants_untouched=true",
                all_tables_len = all_tables.len(),
                rls_tables_len = rls_tables.len()
            );
            Ok(())
        })
        .await
    })
    .boxed().await
    .expect("test 06");
}


#[tokio::test]
async fn test_07_rls_invariant_fail_closed_and_nested_cross_tenant_rejection() {
    let app = test_app(4);
    app.scope(async || -> laravel::Result<()> {
        Box::pin(async {
            reset_database().await?;
            let mailer = FakeAuthMailer::default();
            let (service, _) =
                make_service(TenancyConfig::default().with_account_mode(AccountMode::OrganizationsOnly));

            let alice = service
                .signup("alice-rls7@example.com", "Alice")
                .boxed().await
                .expect("alice");
            let org_a = service
                .create_organization(alice.user_id, "RLS7 A", "rls7-a")
                .boxed().await
                .expect("org a");
            let account_a = org_a.id;
            let bob = service
                .signup("bob-rls7@example.com", "Bob")
                .boxed().await
                .expect("bob");
            let org_b = service
                .create_organization(bob.user_id, "RLS7 B", "rls7-b")
                .boxed().await
                .expect("org b");
            let account_b = org_b.id;

            let inv_a = service
                .create_invitation(
                    account_a,
                    alice.user_id,
                    "Alice",
                    "invite-a7@example.com",
                    &AccountRole::Member,
                    &mailer,
                )
                .boxed().await
                .expect("invite a");
            let _ = inv_a;
            let inv_b = service
                .create_invitation(
                    account_b,
                    bob.user_id,
                    "Bob",
                    "invite-b7@example.com",
                    &AccountRole::Member,
                    &mailer,
                )
                .boxed().await
                .expect("invite b");

            let alice_uuid = alice.user_id.as_uuid();
            let bob_uuid = bob.user_id.as_uuid();
            let a_uuid = account_a.as_uuid();
            let b_uuid = account_b.as_uuid();
            let b_invitation_uuid = inv_b.invitation.id.as_uuid();

            // Seed direct permissions in both tenants so all 6 RLS tables hold rows.
            for (user_uuid, account_uuid) in [(alice_uuid, a_uuid), (bob_uuid, b_uuid)] {
                let tenant = if account_uuid == a_uuid { account_a } else { account_b };
                with_tenant_tx(tenant, async move |tx| -> laravel::Result<()> {
                    db::query!(
                        tx,
                        "INSERT INTO model_has_permissions
                            (permission_id, model_type, model_id, account_id)
                         SELECT id, 'user', {user_uuid}, {account_uuid}
                         FROM permissions
                         WHERE name = 'account.read' AND guard_name = 'web'"
                    )
                    .insert()
                    .boxed().await?;
                    Ok(())
                })
                .boxed().await?;
            }

            // Controlled SECURITY DEFINER helpers work before any tenant GUC is set.
            let role_alice = db::query!(
                "SELECT COALESCE(app_account_role({alice_uuid}, {a_uuid}), '') AS role"
            )
            .scalar::<String>()
            .boxed().await?
            .unwrap_or_default();
            assert_eq!(role_alice, "owner");
            let role_bob_a = db::query!(
                "SELECT COALESCE(app_account_role({bob_uuid}, {a_uuid}), '') AS role"
            )
            .scalar::<String>()
            .boxed().await?
            .unwrap_or_default();
            assert!(role_bob_a.is_empty());
            #[derive(db::FromRow)]
            struct MembershipRow {
                account_id: Uuid,
                role: String,
            }
            let alice_memberships = db::query!(
                "SELECT account_id, role FROM app_user_memberships({alice_uuid}) ORDER BY account_id"
            )
            .select_as::<MembershipRow>()
            .boxed().await?;
            assert_eq!(alice_memberships.len(), 1);
            assert_eq!(alice_memberships[0].account_id, a_uuid);
            assert_eq!(alice_memberships[0].role, "owner");
            let bob_memberships = db::query!(
                "SELECT account_id, role FROM app_user_memberships({bob_uuid}) ORDER BY account_id"
            )
            .select_as::<MembershipRow>()
            .boxed().await?;
            assert_eq!(bob_memberships.len(), 1);
            assert_eq!(bob_memberships[0].account_id, b_uuid);

            // SECURITY DEFINER helpers pin search_path = pg_catalog, public.
            #[derive(db::FromRow)]
            struct ProcRow {
                proname: String,
                proconfig: Option<String>,
            }
            let procs = db::query!(
                "SELECT proname, proconfig[1]::text AS proconfig
                 FROM pg_proc
                 WHERE proname IN ('app_account_role', 'app_user_memberships')
                   AND pronamespace = 'public'::regnamespace
                 ORDER BY proname"
            )
            .select_as::<ProcRow>()
            .boxed().await?;
            assert_eq!(procs.len(), 2);
            for proc in &procs {
                let config = proc.proconfig.clone().unwrap_or_default();
                let normalized: String = config.chars().filter(|c| !c.is_whitespace()).collect();
                assert!(
                    normalized.contains("search_path=pg_catalog,public"),
                    "{} config: {config}",
                    proc.proname
                );
            }

            let admin = db::connection("admin")?;
            let read_perm_id = db::query!(
                &admin,
                "SELECT id FROM permissions WHERE name = 'account.read' AND guard_name = 'web'"
            )
            .scalar::<Uuid>()
            .boxed().await?
            .expect("account.read permission");
            let delete_perm_id = db::query!(
                &admin,
                "SELECT id FROM permissions WHERE name = 'account.delete' AND guard_name = 'web'"
            )
            .scalar::<Uuid>()
            .boxed().await?
            .expect("account.delete permission");
            let b_owner_role = db::query!(
                &admin,
                "SELECT id FROM roles WHERE account_id = {b_uuid} AND name = 'owner' AND guard_name = 'web'"
            )
            .scalar::<Uuid>()
            .boxed().await?
            .expect("b owner role");
            let b_member_role = db::query!(
                &admin,
                "SELECT id FROM roles WHERE account_id = {b_uuid} AND name = 'member' AND guard_name = 'web'"
            )
            .scalar::<Uuid>()
            .boxed().await?
            .expect("b member role");

            // --- Cross-tenant INSERT under Tenant A scope fails with 42501 on all 6 tables ---
            let member_err = with_tenant_tx(account_a, async move |tx| -> laravel::Result<()> {
                let id = Uuid::now_v7();
                db::query!(
                    tx,
                    "INSERT INTO account_memberships (id, account_id, user_id, role)
                     VALUES ({id}, {b_uuid}, {alice_uuid}, 'member')"
                )
                .insert()
                .boxed().await?;
                Ok(())
            })
            .boxed().await
            .expect_err("cross-tenant membership insert");
            assert_eq!(sqlstate(&member_err).as_deref(), Some("42501"));

            let invitation_hash = "a".repeat(64);
            let invitation_err =
                with_tenant_tx(account_a, async move |tx| -> laravel::Result<()> {
                    let id = Uuid::now_v7();
                    db::query!(
                        tx,
                        "INSERT INTO account_invitations
                            (id, account_id, email, role, invited_by_user_id, token_hash, expires_at)
                         VALUES ({id}, {b_uuid}, 'cross7@example.com', 'member',
                                 {alice_uuid}, {invitation_hash},
                                 now() + interval '1 day')"
                    )
                    .insert()
                    .boxed().await?;
                    Ok(())
                })
                .boxed().await
                .expect_err("cross-tenant invitation insert");
            assert_eq!(sqlstate(&invitation_err).as_deref(), Some("42501"));

            let role_err = with_tenant_tx(account_a, async move |tx| -> laravel::Result<()> {
                let id = Uuid::now_v7();
                db::query!(
                    tx,
                    "INSERT INTO roles (id, account_id, name, guard_name)
                     VALUES ({id}, {b_uuid}, 'rogue7', 'web')"
                )
                .insert()
                .boxed().await?;
                Ok(())
            })
            .boxed().await
            .expect_err("cross-tenant role insert");
            assert_eq!(sqlstate(&role_err).as_deref(), Some("42501"));

            let rhp_err = with_tenant_tx(account_a, async move |tx| -> laravel::Result<()> {
                db::query!(
                    tx,
                    "INSERT INTO role_has_permissions (permission_id, role_id)
                     VALUES ({delete_perm_id}, {b_member_role})"
                )
                .insert()
                .boxed().await?;
                Ok(())
            })
            .boxed().await
            .expect_err("cross-tenant role_has_permissions insert");
            assert_eq!(sqlstate(&rhp_err).as_deref(), Some("42501"));

            let mhr_err = with_tenant_tx(account_a, async move |tx| -> laravel::Result<()> {
                db::query!(
                    tx,
                    "INSERT INTO model_has_roles (role_id, model_type, model_id, account_id)
                     VALUES ({b_owner_role}, 'user', {alice_uuid}, {b_uuid})"
                )
                .insert()
                .boxed().await?;
                Ok(())
            })
            .boxed().await
            .expect_err("cross-tenant model_has_roles insert");
            assert_eq!(sqlstate(&mhr_err).as_deref(), Some("42501"));

            let mhp_err = with_tenant_tx(account_a, async move |tx| -> laravel::Result<()> {
                db::query!(
                    tx,
                    "INSERT INTO model_has_permissions
                        (permission_id, model_type, model_id, account_id)
                     VALUES ({read_perm_id}, 'user', {alice_uuid}, {b_uuid})"
                )
                .insert()
                .boxed().await?;
                Ok(())
            })
            .boxed().await
            .expect_err("cross-tenant model_has_permissions insert");
            assert_eq!(sqlstate(&mhp_err).as_deref(), Some("42501"));

            // --- Cross-tenant UPDATE/DELETE under Tenant A scope affect 0 rows ---
            let affected = with_tenant_tx(account_a, async move |tx| -> laravel::Result<Vec<u64>> {
                let mut counts = Vec::new();
                counts.push(
                    db::query!(tx, "UPDATE account_memberships SET role = 'member' WHERE account_id = {b_uuid}")
                        .update()
                        .boxed().await?,
                );
                counts.push(
                    db::query!(tx, "DELETE FROM account_memberships WHERE account_id = {b_uuid}")
                        .delete()
                        .boxed().await?,
                );
                counts.push(
                    db::query!(tx, "UPDATE account_invitations SET email = 'hacked@example.com' WHERE account_id = {b_uuid}")
                        .update()
                        .boxed().await?,
                );
                counts.push(
                    db::query!(tx, "DELETE FROM account_invitations WHERE id = {b_invitation_uuid}")
                        .delete()
                        .boxed().await?,
                );
                counts.push(
                    db::query!(tx, "UPDATE roles SET name = 'hacked' WHERE account_id = {b_uuid}")
                        .update()
                        .boxed().await?,
                );
                counts.push(
                    db::query!(tx, "DELETE FROM roles WHERE account_id = {b_uuid}")
                        .delete()
                        .boxed().await?,
                );
                counts.push(
                    db::query!(tx, "UPDATE role_has_permissions SET role_id = role_id WHERE role_id = {b_owner_role}")
                        .update()
                        .boxed().await?,
                );
                counts.push(
                    db::query!(tx, "DELETE FROM role_has_permissions WHERE role_id = {b_owner_role}")
                        .delete()
                        .boxed().await?,
                );
                counts.push(
                    db::query!(tx, "UPDATE model_has_roles SET model_type = 'hacked' WHERE account_id = {b_uuid}")
                        .update()
                        .boxed().await?,
                );
                counts.push(
                    db::query!(tx, "DELETE FROM model_has_roles WHERE account_id = {b_uuid}")
                        .delete()
                        .boxed().await?,
                );
                counts.push(
                    db::query!(tx, "UPDATE model_has_permissions SET model_type = 'hacked' WHERE account_id = {b_uuid}")
                        .update()
                        .boxed().await?,
                );
                counts.push(
                    db::query!(tx, "DELETE FROM model_has_permissions WHERE account_id = {b_uuid}")
                        .delete()
                        .boxed().await?,
                );
                Ok(counts)
            })
            .boxed().await?;
            assert_eq!(affected, vec![0_u64; 12]);
            // Tenant B rows intact.
            assert_eq!(admin_scalar_for_account("account_memberships", account_b).boxed().await?, 1);
            assert_eq!(admin_scalar_for_account("account_invitations", account_b).boxed().await?, 1);
            assert_eq!(admin_scalar_for_account("roles", account_b).boxed().await?, 3);
            assert_eq!(admin_scalar_for_account("model_has_roles", account_b).boxed().await?, 1);
            assert_eq!(admin_scalar_for_account("model_has_permissions", account_b).boxed().await?, 1);

            // --- Nested cross-tenant with_tenant_tx fails 500 and preserves outer Tenant A ---
            let (outer_before, nested_status, nested_message, outer_after, guc_after, b_visible) =
                with_tenant_tx(account_a, async move |tx| -> laravel::Result<(i64, u16, String, i64, String, i64)> {
                    let before = db::query!(
                        tx,
                        "SELECT count(*) AS count FROM account_memberships WHERE account_id = {a_uuid}"
                    )
                    .scalar::<i64>()
                    .boxed().await?
                    .unwrap_or(0);
                    let nested_err = with_tenant_tx(account_b, async move |inner_tx| -> laravel::Result<i64> {
                        Ok(db::query!(
                            inner_tx,
                            "SELECT count(*) AS count FROM account_memberships WHERE account_id = {b_uuid}"
                        )
                        .scalar::<i64>()
                        .boxed().await?
                        .unwrap_or(0))
                    })
                    .boxed().await
                    .expect_err("cross-tenant nested transaction must fail");
                    let status = nested_err.status().as_u16();
                    let message = nested_err.to_string();
                    let after = db::query!(
                        tx,
                        "SELECT count(*) AS count FROM account_memberships WHERE account_id = {a_uuid}"
                    )
                    .scalar::<i64>()
                    .boxed().await?
                    .unwrap_or(0);
                    let guc = db::query!(
                        tx,
                        "SELECT COALESCE(current_setting('app.current_account_id', true), '')"
                    )
                    .scalar::<String>()
                    .boxed().await?
                    .unwrap_or_default();
                    let b_visible = db::query!(
                        tx,
                        "SELECT count(*) AS count FROM account_memberships WHERE account_id = {b_uuid}"
                    )
                    .scalar::<i64>()
                    .boxed().await?
                    .unwrap_or(0);
                    Ok((before, status, message, after, guc, b_visible))
                })
                .boxed().await?;
            assert_eq!(outer_before, 1);
            assert_eq!(nested_status, 500);
            assert!(
                nested_message.contains("cross-tenant nested transaction"),
                "{nested_message}"
            );
            assert_eq!(outer_after, 1);
            assert_eq!(guc_after, a_uuid.to_string());
            assert_eq!(b_visible, 0);

            // --- Same-tenant nesting succeeds idempotently ---
            let (outer_count, inner_count) =
                with_tenant_tx(account_a, async move |tx| -> laravel::Result<(i64, i64)> {
                    let outer = db::query!(
                        tx,
                        "SELECT count(*) AS count FROM account_memberships WHERE account_id = {a_uuid}"
                    )
                    .scalar::<i64>()
                    .boxed().await?
                    .unwrap_or(0);
                    let inner = with_tenant_tx(account_a, async move |inner_tx| -> laravel::Result<i64> {
                        Ok(db::query!(
                            inner_tx,
                            "SELECT count(*) AS count FROM account_memberships WHERE account_id = {a_uuid}"
                        )
                        .scalar::<i64>()
                        .boxed().await?
                        .unwrap_or(0))
                    })
                    .boxed().await?;
                    Ok((outer, inner))
                })
                .boxed().await?;
            assert_eq!((outer_count, inner_count), (1, 1));

            // --- Non-transactional set_config(..., true) fails closed ---
            let tenant = account_a.to_string();
            let applied = db::query!(
                "SELECT set_config('app.current_account_id', {tenant}, true)"
            )
            .scalar::<String>()
            .boxed().await?;
            assert_eq!(applied.as_deref(), Some(tenant.as_str()));
            let setting_after = app_scalar_string(
                "SELECT current_setting('app.current_account_id', true)",
            )
            .boxed().await?;
            assert!(
                matches!(setting_after.as_deref(), None | Some("")),
                "{setting_after:?}"
            );
            let rows_after = db::query!(
                "SELECT count(*) AS count FROM account_memberships"
            )
            .scalar::<i64>()
            .boxed().await?
            .unwrap_or(-1);
            assert_eq!(rows_after, 0);

            // --- Empty GUC / RESET returns 0 rows ---
            db::query!("SELECT set_config('app.current_account_id', '', false)")
                .scalar::<String>()
                .boxed().await?;
            let rows_empty = db::query!(
                "SELECT count(*) AS count FROM account_memberships"
            )
            .scalar::<i64>()
            .boxed().await?
            .unwrap_or(-1);
            assert_eq!(rows_empty, 0);
            db::query!("RESET app.current_account_id")
                .statement()
                .boxed().await?;
            let setting_reset = app_scalar_string(
                "SELECT current_setting('app.current_account_id', true)",
            )
            .boxed().await?;
            assert!(
                matches!(setting_reset.as_deref(), None | Some("")),
                "{setting_reset:?}"
            );
            let rows_reset = db::query!(
                "SELECT count(*) AS count FROM account_memberships"
            )
            .scalar::<i64>()
            .boxed().await?
            .unwrap_or(-1);
            assert_eq!(rows_reset, 0);

            println!(
                "PROOF rls_fail_closed: cross_tenant_inserts=6/6_42501 cross_tenant_update_delete=12/12_zero_rows tenant_b_intact=true; nested_cross_tenant=status_500 message_matches=true outer_a_rows_before=1 after=1 outer_guc_preserved=true b_visible_in_outer=0; same_tenant_nesting=1/1; nontransactional_set_config=true_setting_empty=true unscoped_rows=0; empty_guc_rows=0 reset_rows=0; app_account_role_pre_guc=owner app_user_memberships_pre_guc=1 search_path_pinned=2/2"
            );
            Ok(())
        })
        .await
    })
    .boxed().await
    .expect("test 07");
}


#[tokio::test]
async fn test_08_rls_invariant_pooled_reuse_max1_zero_leak() {
    let app = test_app(1);
    app.scope(async || -> laravel::Result<()> {
        Box::pin(async {
            reset_database().await?;
            let (service, _) = make_service(
                TenancyConfig::default().with_account_mode(AccountMode::OrganizationsOnly),
            );
            let alice = service
                .signup("alice-pool@example.com", "Alice")
                .boxed().await
                .expect("alice");
            let org_a = service
                .create_organization(alice.user_id, "Pool A", "pool-a")
                .boxed().await
                .expect("org a");
            let account_a = org_a.id;
            let bob = service
                .signup("bob-pool@example.com", "Bob")
                .boxed().await
                .expect("bob");
            let org_b = service
                .create_organization(bob.user_id, "Pool B", "pool-b")
                .boxed().await
                .expect("org b");
            let account_b = org_b.id;
            let a_uuid = account_a.as_uuid();
            let b_uuid = account_b.as_uuid();

            let mut pids: Vec<i32> = Vec::new();
            let mut rows: Vec<i64> = Vec::new();

            // Step 1: tenant A.
            let (pid_a, rows_a) =
                with_tenant_tx(account_a, async move |tx| -> laravel::Result<(i32, i64)> {
                    let pid = db::query!(tx, "SELECT pg_backend_pid()")
                        .scalar::<i32>()
                        .boxed().await?
                        .unwrap_or(0);
                    let rows = db::query!(
                        tx,
                        "SELECT count(*) AS count FROM account_memberships WHERE account_id = {a_uuid}"
                    )
                    .scalar::<i64>()
                    .boxed().await?
                    .unwrap_or(0);
                    Ok((pid, rows))
                })
                .boxed().await?;
            assert_eq!(rows_a, 1);
            pids.push(pid_a);
            rows.push(rows_a);

            // Step 2: tenant B.
            let (pid_b, rows_b) =
                with_tenant_tx(account_b, async move |tx| -> laravel::Result<(i32, i64)> {
                    let pid = db::query!(tx, "SELECT pg_backend_pid()")
                        .scalar::<i32>()
                        .boxed().await?
                        .unwrap_or(0);
                    let rows = db::query!(
                        tx,
                        "SELECT count(*) AS count FROM account_memberships WHERE account_id = {b_uuid}"
                    )
                    .scalar::<i64>()
                    .boxed().await?
                    .unwrap_or(0);
                    Ok((pid, rows))
                })
                .boxed().await?;
            assert_eq!(rows_b, 1);
            pids.push(pid_b);
            rows.push(rows_b);

            // Step 3: unscoped read 1.
            let pid_u1 = app_pid().boxed().await?;
            let rows_u1 = app_scalar_i64("SELECT count(*) FROM account_memberships")
                .boxed().await?;
            assert_eq!(rows_u1, 0);
            pids.push(pid_u1);
            rows.push(rows_u1);

            // Step 4: rolled-back Tenant A transaction with a write probe.
            let probe_slot: Arc<Mutex<Option<i32>>> = Arc::new(Mutex::new(None));
            let slot = Arc::clone(&probe_slot);
            let rollback = with_tenant_tx(account_a, async move |tx| -> laravel::Result<()> {
                let pid = db::query!(tx, "SELECT pg_backend_pid()")
                    .scalar::<i32>()
                    .boxed().await?
                    .unwrap_or(0);
                *slot.lock().expect("slot lock") = Some(pid);
                let role_id = Uuid::now_v7();
                let a_uuid = account_a.as_uuid();
                db::query!(
                    tx,
                    "INSERT INTO roles (id, account_id, name, guard_name)
                     VALUES ({role_id}, {a_uuid}, 'rollback-probe-a', 'web')"
                )
                .insert()
                .boxed().await?;
                Err(laravel::abort_with(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "intentional rollback",
                ))
            })
            .boxed().await;
            let rollback_err = rollback.expect_err("tenant A probe must roll back");
            assert_eq!(rollback_err.status().as_u16(), 500);
            let pid_in_tx = probe_slot.lock().expect("slot lock").expect("pid stored");
            let pid_rollback_post = app_pid().boxed().await?;
            assert_eq!(pid_in_tx, pid_rollback_post);
            let rows_rollback_post = app_scalar_i64("SELECT count(*) FROM account_memberships")
                .boxed().await?;
            assert_eq!(rows_rollback_post, 0);
            let probe_rows = db::query!(
                "SELECT count(*) AS count FROM roles WHERE name = 'rollback-probe-a'"
            )
            .scalar::<i64>()
            .boxed().await?
            .unwrap_or(-1);
            assert_eq!(probe_rows, 0);
            let admin = db::connection("admin")?;
            let admin_probe = db::query!(
                &admin,
                "SELECT count(*) AS count FROM roles WHERE name = 'rollback-probe-a'"
            )
            .scalar::<i64>()
            .boxed().await?
            .unwrap_or(-1);
            assert_eq!(admin_probe, 0);
            pids.push(pid_rollback_post);
            rows.push(rows_rollback_post);

            // Step 5: unscoped read 2.
            let pid_u2 = app_pid().boxed().await?;
            let rows_u2 = app_scalar_i64("SELECT count(*) FROM account_memberships")
                .boxed().await?;
            assert_eq!(rows_u2, 0);
            let roles_u2 = app_scalar_i64("SELECT count(*) FROM roles").boxed().await?;
            assert_eq!(roles_u2, 0);
            let setting_u2 = app_scalar_string(
                "SELECT current_setting('app.current_account_id', true)",
            )
            .boxed().await?;
            assert!(matches!(setting_u2.as_deref(), None | Some("")));
            pids.push(pid_u2);
            rows.push(rows_u2);

            // Step 6: tenant B again.
            let (pid_b2, rows_b2) =
                with_tenant_tx(account_b, async move |tx| -> laravel::Result<(i32, i64)> {
                    let pid = db::query!(tx, "SELECT pg_backend_pid()")
                        .scalar::<i32>()
                        .boxed().await?
                        .unwrap_or(0);
                    let rows = db::query!(
                        tx,
                        "SELECT count(*) AS count FROM account_memberships WHERE account_id = {b_uuid}"
                    )
                    .scalar::<i64>()
                    .boxed().await?
                    .unwrap_or(0);
                    Ok((pid, rows))
                })
                .boxed().await?;
            assert_eq!(rows_b2, 1);
            pids.push(pid_b2);
            rows.push(rows_b2);

            // Step 7: tenant A again.
            let (pid_a2, rows_a2) =
                with_tenant_tx(account_a, async move |tx| -> laravel::Result<(i32, i64)> {
                    let pid = db::query!(tx, "SELECT pg_backend_pid()")
                        .scalar::<i32>()
                        .boxed().await?
                        .unwrap_or(0);
                    let rows = db::query!(
                        tx,
                        "SELECT count(*) AS count FROM account_memberships WHERE account_id = {a_uuid}"
                    )
                    .scalar::<i64>()
                    .boxed().await?
                    .unwrap_or(0);
                    Ok((pid, rows))
                })
                .boxed().await?;
            assert_eq!(rows_a2, 1);
            pids.push(pid_a2);
            rows.push(rows_a2);

            let distinct: BTreeSet<i32> = pids.iter().copied().collect();
            assert_eq!(pids.len(), 7);
            assert_eq!(
                distinct.len(),
                1,
                "max_connections=1 must reuse one backend pid: pids={pids:?}"
            );
            assert!(pids.iter().all(|pid| *pid > 0));
            assert_eq!(rows, vec![1, 1, 0, 0, 0, 1, 1]);
            let pid = *distinct.iter().next().expect("pid");
            println!(
                "PROOF pooled_reuse_max1: max_connections=1 steps=7 pg_backend_pid={pid} distinct_backend_pids={} identical_across_steps=true step_pids={pids:?} step_rows={rows:?} unscoped_1_rows=0 unscoped_2_rows=0 rollback_rows=0 rollback_probe_remaining=0 setting_after_rollback=empty zero_state_leak=true",
                distinct.len()
            );
            Ok(())
        })
        .await
    })
    .boxed().await
    .expect("test 08");
}

struct StressOutcome {
    pid: i32,
    leaks: usize,
}

#[tokio::test]
async fn test_09_rls_invariant_concurrent_48_task_stress_max2_zero_leak() {
    let app = test_app(2);
    app.scope(async || -> laravel::Result<()> {
        Box::pin(async {
            reset_database().await?;
            let (service, _) = make_service(
                TenancyConfig::default().with_account_mode(AccountMode::OrganizationsOnly),
            );
            let alice = service
                .signup("alice-stress@example.com", "Alice")
                .boxed().await
                .expect("alice");
            let org_a = service
                .create_organization(alice.user_id, "Stress A", "stress-a")
                .boxed().await
                .expect("org a");
            let account_a = org_a.id;
            let bob = service
                .signup("bob-stress@example.com", "Bob")
                .boxed().await
                .expect("bob");
            let org_b = service
                .create_organization(bob.user_id, "Stress B", "stress-b")
                .boxed().await
                .expect("org b");
            let account_b = org_b.id;
            let alice_uuid = alice.user_id.as_uuid();
            let bob_uuid = bob.user_id.as_uuid();
            let a_uuid = account_a.as_uuid();
            let b_uuid = account_b.as_uuid();

            let admin = db::connection("admin")?;
            let read_perm_id = db::query!(
                &admin,
                "SELECT id FROM permissions WHERE name = 'account.read' AND guard_name = 'web'"
            )
            .scalar::<Uuid>()
            .boxed().await?
            .expect("account.read permission");

            let mut tasks = Vec::new();
            for index in 0..48usize {
                let is_a = index % 2 == 0;
                let tenant = if is_a { account_a } else { account_b };
                let tenant_uuid = if is_a { a_uuid } else { b_uuid };
                let owner_uuid = if is_a { alice_uuid } else { bob_uuid };
                let tag = if is_a { "A" } else { "B" };
                let email = format!("stress-{tag}-{index}@example.com");
                let token_hash = format!(
                    "{:064x}",
                    (if is_a { 0xA000_0000_u128 } else { 0xB000_0000_u128 }) + index as u128
                );
                let role_name = format!("stress-role-{}-{index}", tag.to_lowercase());
                let invitation_id = Uuid::now_v7();
                let role_id = Uuid::now_v7();
                let label = format!("stress-{tag}-{index}");
                tasks.push(async move {
                    with_tenant_tx(tenant, async move |tx| -> laravel::Result<StressOutcome> {
                        let pid = db::query!(tx, "SELECT pg_backend_pid()")
                            .scalar::<i32>()
                            .boxed().await?
                            .unwrap_or(0);
                        let membership_accounts = db::query!(
                            tx,
                            "SELECT account_id AS id FROM account_memberships"
                        )
                        .select_as::<IdUuidRow>()
                        .boxed().await?;
                        let mut leaks = membership_accounts
                            .iter()
                            .filter(|row| row.id != tenant_uuid)
                            .count();
                        db::query!(
                            tx,
                            "INSERT INTO account_invitations
                                (id, account_id, email, role, invited_by_user_id, token_hash, expires_at)
                             VALUES ({invitation_id}, {tenant_uuid}, {email}, 'member',
                                     {owner_uuid}, {token_hash}, now() + interval '1 day')"
                        )
                        .insert()
                        .boxed().await?;
                        db::query!(
                            tx,
                            "INSERT INTO roles (id, account_id, name, guard_name)
                             VALUES ({role_id}, {tenant_uuid}, {role_name}, 'web')"
                        )
                        .insert()
                        .boxed().await?;
                        db::query!(
                            tx,
                            "INSERT INTO role_has_permissions (permission_id, role_id)
                             VALUES ({read_perm_id}, {role_id})"
                        )
                        .insert()
                        .boxed().await?;
                        tokio::task::yield_now().await;
                        let role_accounts = db::query!(
                            tx,
                            "SELECT account_id AS id FROM roles"
                        )
                        .select_as::<IdUuidRow>()
                        .boxed().await?;
                        leaks += role_accounts
                            .iter()
                            .filter(|row| row.id != tenant_uuid)
                            .count();
                        let invitation_accounts = db::query!(
                            tx,
                            "SELECT account_id AS id FROM account_invitations"
                        )
                        .select_as::<IdUuidRow>()
                        .boxed().await?;
                        leaks += invitation_accounts
                            .iter()
                            .filter(|row| row.id != tenant_uuid)
                            .count();
                        let own_invitation = db::query!(
                            tx,
                            "SELECT count(*) AS count FROM account_invitations WHERE id = {invitation_id}"
                        )
                        .scalar::<i64>()
                        .boxed().await?
                        .unwrap_or(0);
                        assert_eq!(own_invitation, 1, "task {label} cannot see own invitation");
                        let foreign_update = db::query!(
                            tx,
                            "UPDATE account_invitations SET email = 'stress-hacked@example.com'
                             WHERE account_id != {tenant_uuid}"
                        )
                        .update()
                        .boxed().await?;
                        assert_eq!(foreign_update, 0, "task {label} updated a foreign invitation");
                        Ok(StressOutcome { pid, leaks })
                    })
                    .boxed().await
                });
            }

            let results = join_all(tasks).boxed().await;
            let mut pids = BTreeSet::new();
            let mut total_leaks = 0_usize;
            for result in results {
                let outcome = result?;
                pids.insert(outcome.pid);
                total_leaks += outcome.leaks;
            }
            assert!(!pids.is_empty());
            assert!(pids.len() <= 2, "max_connections=2 but saw pids {pids:?}");
            assert_eq!(total_leaks, 0, "cross-tenant rows leaked");

            // Exact counts through tenant-scoped app_user reads.
            for (tenant, uuid, label) in [(account_a, a_uuid, "A"), (account_b, b_uuid, "B")] {
                let (invitations, roles, rhp, memberships) = with_tenant_tx(
                    tenant,
                    async move |tx| -> laravel::Result<(i64, i64, i64, i64)> {
                        let invitations = db::query!(
                            tx,
                            "SELECT count(*) AS count FROM account_invitations WHERE account_id = {uuid}"
                        )
                        .scalar::<i64>()
                        .boxed().await?
                        .unwrap_or(0);
                        let roles = db::query!(
                            tx,
                            "SELECT count(*) AS count FROM roles WHERE account_id = {uuid}"
                        )
                        .scalar::<i64>()
                        .boxed().await?
                        .unwrap_or(0);
                        let rhp = db::query!(
                            tx,
                            "SELECT count(*) AS count FROM role_has_permissions AS rhp
                             JOIN roles AS r ON r.id = rhp.role_id
                             WHERE r.account_id = {uuid}"
                        )
                        .scalar::<i64>()
                        .boxed().await?
                        .unwrap_or(0);
                        let memberships = db::query!(
                            tx,
                            "SELECT count(*) AS count FROM account_memberships WHERE account_id = {uuid}"
                        )
                        .scalar::<i64>()
                        .boxed().await?
                        .unwrap_or(0);
                        Ok((invitations, roles, rhp, memberships))
                    },
                )
                .boxed().await?;
                assert_eq!(invitations, 24, "tenant {label} invitations");
                assert_eq!(roles, 27, "tenant {label} roles");
                assert_eq!(rhp, 41, "tenant {label} role_has_permissions");
                assert_eq!(memberships, 1, "tenant {label} memberships");
            }

            // Exact counts match migrator_admin and show no cross-tenant rows.
            assert_eq!(admin_scalar_for_account("account_invitations", account_a).boxed().await?, 24);
            assert_eq!(admin_scalar_for_account("account_invitations", account_b).boxed().await?, 24);
            assert_eq!(admin_scalar_for_account("roles", account_a).boxed().await?, 27);
            assert_eq!(admin_scalar_for_account("roles", account_b).boxed().await?, 27);
            assert_eq!(admin_scalar_for_account("account_memberships", account_a).boxed().await?, 1);
            assert_eq!(admin_scalar_for_account("account_memberships", account_b).boxed().await?, 1);
            let admin_invitations = admin_scalar_i64("SELECT count(*) FROM account_invitations")
                .boxed().await?;
            assert_eq!(admin_invitations, 48);
            let admin_roles = admin_scalar_i64("SELECT count(*) FROM roles").boxed().await?;
            assert_eq!(admin_roles, 54);
            let admin_rhp = admin_scalar_i64("SELECT count(*) FROM role_has_permissions")
                .boxed().await?;
            assert_eq!(admin_rhp, 82);
            let rhp_a = db::query!(
                &admin,
                "SELECT count(*) AS count FROM role_has_permissions AS rhp
                 JOIN roles AS r ON r.id = rhp.role_id
                 WHERE r.account_id = {a_uuid}"
            )
            .scalar::<i64>()
            .boxed().await?
            .unwrap_or(0);
            let rhp_b = db::query!(
                &admin,
                "SELECT count(*) AS count FROM role_has_permissions AS rhp
                 JOIN roles AS r ON r.id = rhp.role_id
                 WHERE r.account_id = {b_uuid}"
            )
            .scalar::<i64>()
            .boxed().await?
            .unwrap_or(0);
            assert_eq!((rhp_a, rhp_b), (41, 41));
            let leaked_inv_a = db::query!(
                &admin,
                "SELECT count(*) AS count FROM account_invitations
                 WHERE account_id = {a_uuid} AND email LIKE 'stress-B-%'"
            )
            .scalar::<i64>()
            .boxed().await?
            .unwrap_or(0);
            let leaked_inv_b = db::query!(
                &admin,
                "SELECT count(*) AS count FROM account_invitations
                 WHERE account_id = {b_uuid} AND email LIKE 'stress-A-%'"
            )
            .scalar::<i64>()
            .boxed().await?
            .unwrap_or(0);
            let leaked_roles_a = db::query!(
                &admin,
                "SELECT count(*) AS count FROM roles
                 WHERE account_id = {a_uuid} AND name LIKE 'stress-role-b-%'"
            )
            .scalar::<i64>()
            .boxed().await?
            .unwrap_or(0);
            let leaked_roles_b = db::query!(
                &admin,
                "SELECT count(*) AS count FROM roles
                 WHERE account_id = {b_uuid} AND name LIKE 'stress-role-a-%'"
            )
            .scalar::<i64>()
            .boxed().await?
            .unwrap_or(0);
            assert_eq!((leaked_inv_a, leaked_inv_b, leaked_roles_a, leaked_roles_b), (0, 0, 0, 0));

            // After stress both pooled connections must be fail-closed unscoped.
            for index in 0..8 {
                for table in [
                    "account_invitations",
                    "roles",
                    "role_has_permissions",
                    "account_memberships",
                ] {
                    let sql = format!("SELECT count(*) FROM {table}");
                    let count = db::default_connection()?
                        .query(db::AssertSqlSafe(sql))
                        .scalar::<i64>()
                        .boxed().await?
                        .unwrap_or(-1);
                    assert_eq!(count, 0, "unscoped read {index} leaked rows in {table}");
                }
            }

            println!(
                "PROOF pool_stress: max_connections=2 tasks=48 tenant_a_tasks=24 tenant_b_tasks=24 distinct_backend_pids={} pids={:?} cross_tenant_leaks=0 tenant_counts=[invitations=24,roles=27,role_has_permissions=41,memberships=1] per_tenant admin_totals=[invitations=48,roles=54,role_has_permissions=82] admin_row_match=true unscoped_reads_after_stress=32/32_zero_rows",
                pids.len(),
                pids
            );
            Ok(())
        })
        .await
    })
    .boxed().await
    .expect("test 09");
}


async fn grant_direct_permission(
    account_id: AccountId,
    user_id: UserId,
    permission_name: &str,
) -> laravel::Result<()> {
    let account = account_id.as_uuid();
    let user = user_id.as_uuid();
    let permission = permission_name.to_owned();
    with_tenant_tx(account_id, async move |tx| {
        let permission_id = db::query!(
            tx,
            "SELECT id FROM permissions WHERE name = {permission} AND guard_name = 'web'"
        )
        .scalar::<Uuid>()
        .await?
        .ok_or_else(|| laravel::Error::msg(format!("permission `{permission}` missing")))?;
        db::query!(
            tx,
            "INSERT INTO model_has_permissions (permission_id, model_type, model_id, account_id)
             VALUES ({permission_id}, 'user', {user}, {account})"
        )
        .insert()
        .await?;
        Ok(())
    })
    .await
}

async fn insert_pending_invitation(
    account_id: AccountId,
    email: &str,
    invited_by: UserId,
) -> laravel::Result<Uuid> {
    let account = account_id.as_uuid();
    let email = email.to_owned();
    let invited_by = invited_by.as_uuid();
    let invitation_id = Uuid::now_v7();
    let token_hash = hash_invitation_token(&format!("review-token-{invitation_id}"));
    with_tenant_tx(account_id, async move |tx| {
        db::query!(
            tx,
            "INSERT INTO account_invitations
                (id, account_id, email, role, invited_by_user_id, token_hash, expires_at)
             VALUES
                ({invitation_id}, {account}, {email}, 'member', {invited_by}, {token_hash},
                 now() + interval '7 days')"
        )
        .insert()
        .await?;
        Ok(())
    })
    .await?;
    Ok(invitation_id)
}

async fn review_composite_fk(
    service: &TenancyService,
    admin: &db::Connection,
) -> laravel::Result<(String, String, i64)> {
    let fk_alice = service
        .signup("fk-alice@example.com", "FK Alice")
        .boxed()
        .await
        .expect("fk alice signup");
    let fk_bob = service
        .signup("fk-bob@example.com", "FK Bob")
        .boxed()
        .await
        .expect("fk bob signup");
    let fk_org_a = service
        .create_organization(fk_alice.user_id, "FK Org A", "fk-org-a")
        .boxed()
        .await
        .expect("fk org a");
    let fk_org_b = service
        .create_organization(fk_bob.user_id, "FK Org B", "fk-org-b")
        .boxed()
        .await
        .expect("fk org b");
    let fk_org_a_uuid = fk_org_a.id.as_uuid();
    let fk_org_b_uuid = fk_org_b.id.as_uuid();
    let fk_alice_uuid = fk_alice.user_id.as_uuid();
    let fk_b_owner_role = db::query!(
        admin,
        "SELECT id FROM roles
         WHERE account_id = {fk_org_b_uuid} AND name = 'owner' AND guard_name = 'web'"
    )
    .scalar::<Uuid>()
    .boxed()
    .await?
    .expect("fk org b owner role");
    let cross_role_err = with_tenant_tx(fk_org_a.id, async move |tx| {
        db::query!(
            tx,
            "INSERT INTO model_has_roles (role_id, model_type, model_id, account_id)
             VALUES ({fk_b_owner_role}, 'user', {fk_alice_uuid}, {fk_org_a_uuid})"
        )
        .insert()
        .await
    })
    .boxed()
    .await
    .expect_err("cross-tenant role assignment must violate the composite FK");
    let cross_fk_sqlstate = sqlstate(&cross_role_err).unwrap_or_default();
    let cross_fk_constraint = constraint(&cross_role_err).unwrap_or_default();
    assert_eq!(cross_fk_sqlstate, "23503");
    assert_eq!(
        cross_fk_constraint,
        "model_has_roles_role_id_account_id_fkey"
    );
    let fk_org_a_roles = admin_scalar_for_account("model_has_roles", fk_org_a.id)
        .boxed()
        .await?;
    assert_eq!(fk_org_a_roles, 1);
    Ok((cross_fk_sqlstate, cross_fk_constraint, fk_org_a_roles))
}

async fn review_last_owner_race(
    service: &TenancyService,
    rbac: &RbacService,
    mailer: &FakeAuthMailer,
    admin: &db::Connection,
) -> laravel::Result<(usize, i64, bool, bool)> {
    let race_alice = service
        .signup("race-alice@example.com", "Race Alice")
        .boxed()
        .await
        .expect("race alice signup");
    let race_bob = service
        .signup("race-bob@example.com", "Race Bob")
        .boxed()
        .await
        .expect("race bob signup");
    let race_org = service
        .create_organization(race_alice.user_id, "Race Org", "race-org")
        .boxed()
        .await
        .expect("race org");
    let race_invite = service
        .create_invitation(
            race_org.id,
            race_alice.user_id,
            "Race Alice",
            "race-bob@example.com",
            &AccountRole::Owner,
            mailer,
        )
        .boxed()
        .await
        .expect("race invite");
    service
        .accept_invitation(
            race_org.id,
            race_bob.user_id,
            race_invite.raw_token.expose_secret(),
        )
        .boxed()
        .await
        .expect("race accept");

    let (race_result_a, race_result_b) = tokio::join!(
        service.remove_member(race_org.id, race_alice.user_id, race_alice.user_id),
        service.remove_member(race_org.id, race_bob.user_id, race_bob.user_id),
    );
    let race_successes = usize::from(race_result_a.is_ok()) + usize::from(race_result_b.is_ok());
    assert_eq!(
        race_successes, 1,
        "exactly one owner removal may succeed: alice={race_result_a:?} bob={race_result_b:?}"
    );
    let race_error = match (&race_result_a, &race_result_b) {
        (Err(error), Ok(())) | (Ok(()), Err(error)) => error,
        other => panic!("unexpected race outcome: {other:?}"),
    };
    assert_eq!(race_error, &TenancyServiceError::LastOwnerProtected);

    let race_org_uuid = race_org.id.as_uuid();
    let race_members = admin_scalar_for_account("account_memberships", race_org.id)
        .boxed()
        .await?;
    assert_eq!(race_members, 1, "one owner must remain in the race org");
    let race_survivor = db::query!(
        admin,
        "SELECT user_id FROM account_memberships WHERE account_id = {race_org_uuid}"
    )
    .scalar::<Uuid>()
    .boxed()
    .await?
    .expect("race survivor");
    let race_owner = db::query!(
        admin,
        "SELECT owner_user_id FROM accounts WHERE id = {race_org_uuid}"
    )
    .scalar::<Uuid>()
    .boxed()
    .await?
    .expect("race owner");
    let race_owner_synced = race_owner == race_survivor;
    assert!(race_owner_synced, "owner_user_id must follow the survivor");
    let race_survivor_subject = rbac
        .verified_subject(UserId::from_uuid(race_survivor), race_org.id)
        .boxed()
        .await
        .expect("race survivor subject");
    let race_survivor_perms = rbac
        .effective_permissions(&race_survivor_subject)
        .boxed()
        .await
        .expect("race survivor perms");
    let survivor_delete_capable = race_survivor_perms.contains(&PERM_ACCOUNT_DELETE.to_owned());
    assert!(survivor_delete_capable, "{race_survivor_perms:?}");
    Ok((
        race_successes,
        race_members,
        survivor_delete_capable,
        race_owner_synced,
    ))
}

async fn review_direct_permissions(
    service: &TenancyService,
    rbac: &RbacService,
    mailer: &FakeAuthMailer,
    admin: &db::Connection,
) -> laravel::Result<(bool, bool, i64, bool, bool)> {
    let direct_alice = service
        .signup("direct-alice@example.com", "Direct Alice")
        .boxed()
        .await
        .expect("direct alice signup");
    let direct_carol = service
        .signup("direct-carol@example.com", "Direct Carol")
        .boxed()
        .await
        .expect("direct carol signup");
    let direct_bob = service
        .signup("direct-bob@example.com", "Direct Bob")
        .boxed()
        .await
        .expect("direct bob signup");
    let org_direct = service
        .create_organization(direct_alice.user_id, "Direct Org", "direct-org")
        .boxed()
        .await
        .expect("direct org");
    let direct_inv_carol = service
        .create_invitation(
            org_direct.id,
            direct_alice.user_id,
            "Direct Alice",
            "direct-carol@example.com",
            &AccountRole::Admin,
            mailer,
        )
        .boxed()
        .await
        .expect("direct invite carol");
    service
        .accept_invitation(
            org_direct.id,
            direct_carol.user_id,
            direct_inv_carol.raw_token.expose_secret(),
        )
        .boxed()
        .await
        .expect("direct accept carol");
    let direct_inv_bob = service
        .create_invitation(
            org_direct.id,
            direct_alice.user_id,
            "Direct Alice",
            "direct-bob@example.com",
            &AccountRole::Member,
            mailer,
        )
        .boxed()
        .await
        .expect("direct invite bob");
    service
        .accept_invitation(
            org_direct.id,
            direct_bob.user_id,
            direct_inv_bob.raw_token.expose_secret(),
        )
        .boxed()
        .await
        .expect("direct accept bob");
    grant_direct_permission(org_direct.id, direct_bob.user_id, PERM_ACCOUNT_DELETE)
        .boxed()
        .await?;
    let direct_bob_subject = rbac
        .verified_subject(direct_bob.user_id, org_direct.id)
        .boxed()
        .await
        .expect("direct bob subject");
    let direct_bob_perms = rbac
        .effective_permissions(&direct_bob_subject)
        .boxed()
        .await
        .expect("direct bob perms");
    assert!(
        direct_bob_perms.contains(&PERM_ACCOUNT_DELETE.to_owned()),
        "{direct_bob_perms:?}"
    );
    let direct_remove_err = service
        .remove_member(org_direct.id, direct_carol.user_id, direct_bob.user_id)
        .boxed()
        .await
        .expect_err("admin cannot remove direct account.delete holder");
    assert_eq!(
        direct_remove_err,
        TenancyServiceError::PrivilegeEscalation {
            role: "member".to_owned()
        }
    );
    let direct_demote_err = service
        .update_member_role(
            org_direct.id,
            direct_carol.user_id,
            direct_bob.user_id,
            &AccountRole::Member,
        )
        .boxed()
        .await
        .expect_err("admin cannot change role of direct account.delete holder");
    assert_eq!(
        direct_demote_err,
        TenancyServiceError::PrivilegeEscalation {
            role: "member".to_owned()
        }
    );
    let org_direct_members = admin_scalar_for_account("account_memberships", org_direct.id)
        .boxed()
        .await?;
    assert_eq!(org_direct_members, 3);

    let org_sole = service
        .create_organization(direct_bob.user_id, "Sole Org", "sole-org")
        .boxed()
        .await
        .expect("sole org");
    let sole_inv = service
        .create_invitation(
            org_sole.id,
            direct_bob.user_id,
            "Direct Bob",
            "direct-carol@example.com",
            &AccountRole::Admin,
            mailer,
        )
        .boxed()
        .await
        .expect("sole invite carol");
    service
        .accept_invitation(
            org_sole.id,
            direct_carol.user_id,
            sole_inv.raw_token.expose_secret(),
        )
        .boxed()
        .await
        .expect("sole accept carol");
    grant_direct_permission(org_sole.id, direct_carol.user_id, PERM_ACCOUNT_DELETE)
        .boxed()
        .await?;
    let bob_demoted = service
        .update_member_role(
            org_sole.id,
            direct_bob.user_id,
            direct_bob.user_id,
            &AccountRole::Member,
        )
        .boxed()
        .await
        .expect("demote allowed: direct holder counts as second delete-capable member");
    assert_eq!(bob_demoted.role, AccountRole::Member);
    let sole_org_uuid = org_sole.id.as_uuid();
    let sole_owner = db::query!(
        admin,
        "SELECT owner_user_id FROM accounts WHERE id = {sole_org_uuid}"
    )
    .scalar::<Uuid>()
    .boxed()
    .await?
    .expect("sole org owner");
    let sole_owner_synced = sole_owner == direct_carol.user_id.as_uuid();
    assert!(sole_owner_synced);
    let carol_self_remove = service
        .remove_member(org_sole.id, direct_carol.user_id, direct_carol.user_id)
        .boxed()
        .await
        .expect_err("sole direct delete-capable member is protected");
    assert_eq!(carol_self_remove, TenancyServiceError::LastOwnerProtected);

    Ok((
        matches!(
            direct_remove_err,
            TenancyServiceError::PrivilegeEscalation { .. }
        ),
        matches!(
            direct_demote_err,
            TenancyServiceError::PrivilegeEscalation { .. }
        ),
        org_direct_members,
        sole_owner_synced,
        matches!(carol_self_remove, TenancyServiceError::LastOwnerProtected),
    ))
}

async fn review_ownership_transfer(
    service: &TenancyService,
    mailer: &FakeAuthMailer,
    admin: &db::Connection,
    privacy: &TenancyPrivacyHook,
) -> laravel::Result<(bool, u64, bool, bool, u64, bool, bool)> {
    let transfer_alice = service
        .signup("transfer-alice@example.com", "Transfer Alice")
        .boxed()
        .await
        .expect("transfer alice signup");
    let transfer_dave = service
        .signup("transfer-dave@example.com", "Transfer Dave")
        .boxed()
        .await
        .expect("transfer dave signup");
    let transfer_org = service
        .create_organization(transfer_alice.user_id, "Transfer Org", "transfer-org")
        .boxed()
        .await
        .expect("transfer org");
    let transfer_inv = service
        .create_invitation(
            transfer_org.id,
            transfer_alice.user_id,
            "Transfer Alice",
            "transfer-dave@example.com",
            &AccountRole::Member,
            mailer,
        )
        .boxed()
        .await
        .expect("transfer invite");
    service
        .accept_invitation(
            transfer_org.id,
            transfer_dave.user_id,
            transfer_inv.raw_token.expose_secret(),
        )
        .boxed()
        .await
        .expect("transfer accept");
    let promote_dave = service
        .update_member_role(
            transfer_org.id,
            transfer_alice.user_id,
            transfer_dave.user_id,
            &AccountRole::Owner,
        )
        .boxed()
        .await
        .expect("promote dave");
    assert_eq!(promote_dave.role, AccountRole::Owner);
    let transfer_uuid = transfer_org.id.as_uuid();
    let owner_before = db::query!(
        admin,
        "SELECT owner_user_id FROM accounts WHERE id = {transfer_uuid}"
    )
    .scalar::<Uuid>()
    .boxed()
    .await?
    .expect("owner before");
    assert_eq!(owner_before, transfer_alice.user_id.as_uuid());
    let demote_alice = service
        .update_member_role(
            transfer_org.id,
            transfer_alice.user_id,
            transfer_alice.user_id,
            &AccountRole::Member,
        )
        .boxed()
        .await
        .expect("demote alice");
    assert_eq!(demote_alice.role, AccountRole::Member);
    let owner_after = db::query!(
        admin,
        "SELECT owner_user_id FROM accounts WHERE id = {transfer_uuid}"
    )
    .scalar::<Uuid>()
    .boxed()
    .await?
    .expect("owner after");
    let owner_after_transfer = owner_after == transfer_dave.user_id.as_uuid();
    assert!(owner_after_transfer);

    let dave_uuid = transfer_dave.user_id.as_uuid();
    let dave_delete = privacy
        .delete(&PrivacySubject {
            user_id: transfer_dave.user_id,
            account_id: None,
        })
        .boxed()
        .await
        .expect("delete dave report");
    assert_eq!(dave_delete.module_id, MODULE_ID);
    assert_eq!(dave_delete.records_affected, 0);
    let dave_retained_reason_sole = dave_delete
        .retained_reason
        .as_deref()
        .is_some_and(|reason| reason.contains("sole owner"));
    assert!(dave_retained_reason_sole);
    let dave_user_count = db::query!(
        admin,
        "SELECT count(*) AS count FROM users WHERE id = {dave_uuid}"
    )
    .scalar::<i64>()
    .boxed()
    .await?
    .unwrap_or(0);
    let dave_personal_count = db::query!(
        admin,
        "SELECT count(*) AS count FROM accounts
         WHERE owner_user_id = {dave_uuid} AND kind = 'personal'"
    )
    .scalar::<i64>()
    .boxed()
    .await?
    .unwrap_or(0);
    let transfer_members_retained = admin_scalar_for_account("account_memberships", transfer_org.id)
        .boxed()
        .await?;
    let transfer_owner_retained = db::query!(
        admin,
        "SELECT owner_user_id FROM accounts WHERE id = {transfer_uuid}"
    )
    .scalar::<Uuid>()
    .boxed()
    .await?
    .expect("owner after retained delete");
    let dave_zero_mutations = (dave_user_count, dave_personal_count, transfer_members_retained)
        == (1, 1, 2)
        && transfer_owner_retained == dave_uuid;
    assert!(dave_zero_mutations, "retained delete must not mutate any row");

    let transfer_alice_uuid = transfer_alice.user_id.as_uuid();
    let alice_delete = privacy
        .delete(&PrivacySubject {
            user_id: transfer_alice.user_id,
            account_id: None,
        })
        .boxed()
        .await
        .expect("delete alice report");
    assert!(
        alice_delete.records_affected > 0,
        "alice delete should remove her personal account, membership and user row"
    );
    let alice_delete_clean = alice_delete.retained_reason.is_none();
    assert!(alice_delete_clean);
    let alice_user_count = db::query!(
        admin,
        "SELECT count(*) AS count FROM users WHERE id = {transfer_alice_uuid}"
    )
    .scalar::<i64>()
    .boxed()
    .await?
    .unwrap_or(0);
    let alice_personal_count = db::query!(
        admin,
        "SELECT count(*) AS count FROM accounts
         WHERE owner_user_id = {transfer_alice_uuid} AND kind = 'personal'"
    )
    .scalar::<i64>()
    .boxed()
    .await?
    .unwrap_or(0);
    let transfer_account_count = db::query!(
        admin,
        "SELECT count(*) AS count FROM accounts WHERE id = {transfer_uuid}"
    )
    .scalar::<i64>()
    .boxed()
    .await?
    .unwrap_or(0);
    let transfer_owner_final = db::query!(
        admin,
        "SELECT owner_user_id FROM accounts WHERE id = {transfer_uuid}"
    )
    .scalar::<Uuid>()
    .boxed()
    .await?
    .expect("owner after alice delete");
    let transfer_members_final = admin_scalar_for_account("account_memberships", transfer_org.id)
        .boxed()
        .await?;
    let transfer_intact = alice_user_count == 0
        && alice_personal_count == 0
        && transfer_account_count == 1
        && transfer_owner_final == dave_uuid
        && transfer_members_final == 1;
    assert!(transfer_intact);

    Ok((
        owner_after_transfer,
        dave_delete.records_affected,
        dave_retained_reason_sole,
        dave_zero_mutations,
        alice_delete.records_affected,
        alice_delete_clean,
        transfer_intact,
    ))
}

async fn review_scoped_privacy(
    service: &TenancyService,
    admin: &db::Connection,
    privacy: &TenancyPrivacyHook,
) -> laravel::Result<(usize, usize, u64, bool, bool, u64, i64)> {
    let scope_alice = service
        .signup("scope-alice@example.com", "Scope Alice")
        .boxed()
        .await
        .expect("scope alice signup");
    let scope_org_a = service
        .create_organization(scope_alice.user_id, "Scoped Org A", "scoped-org-a")
        .boxed()
        .await
        .expect("scope org a");
    let scope_org_b = service
        .create_organization(scope_alice.user_id, "Scoped Org B", "scoped-org-b")
        .boxed()
        .await
        .expect("scope org b");
    let scoped_solo = service
        .create_organization(scope_alice.user_id, "Scoped Solo Org", "scoped-solo-org")
        .boxed()
        .await
        .expect("scoped solo org");
    let scope_alice_uuid = scope_alice.user_id.as_uuid();
    let scope_a_uuid = scope_org_a.id.as_uuid();
    let scope_b_uuid = scope_org_b.id.as_uuid();
    let inv_a = insert_pending_invitation(
        scope_org_a.id,
        "scope-alice@example.com",
        scope_alice.user_id,
    )
    .boxed()
    .await?;
    let inv_b = insert_pending_invitation(
        scope_org_b.id,
        "scope-alice@example.com",
        scope_alice.user_id,
    )
    .boxed()
    .await?;
    insert_pending_invitation(
        scoped_solo.id,
        "solo-invitee@example.com",
        scope_alice.user_id,
    )
    .boxed()
    .await?;
    assert_eq!(
        admin_scalar_for_account("account_invitations", scoped_solo.id)
            .boxed()
            .await?,
        1
    );

    let export_a = privacy
        .export(&PrivacySubject {
            user_id: scope_alice.user_id,
            account_id: Some(scope_org_a.id),
        })
        .boxed()
        .await
        .expect("scoped export");
    assert_eq!(export_a.module_id, MODULE_ID);
    let records = &export_a.records;
    let owned_len = records["owned_accounts"]
        .as_array()
        .expect("owned accounts")
        .len();
    assert_eq!(owned_len, 1);
    assert_eq!(
        records["owned_accounts"][0]["id"]
            .as_str()
            .map(str::to_owned),
        Some(scope_org_a.id.to_string())
    );
    let memberships_arr = records["memberships"].as_array().expect("memberships");
    assert_eq!(memberships_arr.len(), 1);
    assert_eq!(
        memberships_arr[0]["accountId"].as_str().map(str::to_owned),
        Some(scope_org_a.id.to_string())
    );
    let invitations_arr = records["invitations"].as_array().expect("invitations");
    assert_eq!(invitations_arr.len(), 1);
    assert_eq!(
        invitations_arr[0]["id"].as_str().map(str::to_owned),
        Some(inv_a.to_string())
    );
    let export_json = serde_json::to_string(&export_a).expect("export json");
    let personal_id = scope_alice.personal_account_id.expect("personal id");
    let leak_needles = [
        scope_org_b.id.to_string(),
        "Scoped Org B".to_owned(),
        "scoped-org-b".to_owned(),
        inv_b.to_string(),
        scoped_solo.id.to_string(),
        personal_id.to_string(),
    ];
    let org_b_leaks = leak_needles
        .iter()
        .filter(|needle| export_json.contains(needle.as_str()))
        .count();
    assert_eq!(org_b_leaks, 0, "scoped export leaked other accounts");
    let org_a_leak = !export_json.contains(&scope_org_a.id.to_string());
    assert!(!org_a_leak, "scoped export must include the scoped account");

    let anon_a = privacy
        .anonymize(&PrivacySubject {
            user_id: scope_alice.user_id,
            account_id: Some(scope_org_a.id),
        })
        .boxed()
        .await
        .expect("scoped anonymize");
    assert_eq!(anon_a.records_affected, 1);
    let anon_retained = anon_a
        .retained_reason
        .as_deref()
        .is_some_and(|reason| reason.contains("account_id: None"));
    assert!(anon_retained);

    #[derive(db::FromRow)]
    struct GlobalUserRow {
        name: String,
        email: String,
    }
    let global_user = db::query!(
        admin,
        "SELECT name, email FROM users WHERE id = {scope_alice_uuid}"
    )
    .select_one_as::<GlobalUserRow>()
    .boxed()
    .await?
    .expect("scope alice user row");
    let global_user_preserved =
        global_user.name == "Scope Alice" && global_user.email == "scope-alice@example.com";
    assert!(global_user_preserved, "global user row must stay untouched");

    #[derive(db::FromRow)]
    struct InvitationFlagsRow {
        revoked_at: Option<jiff::Timestamp>,
    }
    let inv_a_flags = db::query!(
        admin,
        "SELECT revoked_at FROM account_invitations WHERE id = {inv_a}"
    )
    .select_one_as::<InvitationFlagsRow>()
    .boxed()
    .await?
    .expect("invitation a");
    let inv_b_flags = db::query!(
        admin,
        "SELECT revoked_at FROM account_invitations WHERE id = {inv_b}"
    )
    .select_one_as::<InvitationFlagsRow>()
    .boxed()
    .await?
    .expect("invitation b");
    assert!(inv_a_flags.revoked_at.is_some());
    assert!(inv_b_flags.revoked_at.is_none());

    let scoped_delete = privacy
        .delete(&PrivacySubject {
            user_id: scope_alice.user_id,
            account_id: Some(scoped_solo.id),
        })
        .boxed()
        .await
        .expect("scoped solo delete");
    assert!(
        scoped_delete.records_affected > 0,
        "solo org delete must report affected rows"
    );
    assert!(scoped_delete.retained_reason.is_none());
    let solo_uuid = scoped_solo.id.as_uuid();
    let solo_account_count = db::query!(
        admin,
        "SELECT count(*) AS count FROM accounts WHERE id = {solo_uuid}"
    )
    .scalar::<i64>()
    .boxed()
    .await?
    .unwrap_or(0);
    assert_eq!(
        solo_account_count, 0,
        "solo organization must be deleted, never left as a zero-member org"
    );
    let mut solo_rows_left = 0_i64;
    for table in [
        "account_memberships",
        "account_invitations",
        "roles",
        "model_has_roles",
        "model_has_permissions",
    ] {
        solo_rows_left += admin_scalar_for_account(table, scoped_solo.id)
            .boxed()
            .await?;
    }
    let orphan_rhp = db::query!(
        admin,
        "SELECT count(*) AS count
         FROM role_has_permissions AS rhp
         LEFT JOIN roles AS r ON r.id = rhp.role_id
         WHERE r.id IS NULL"
    )
    .scalar::<i64>()
    .boxed()
    .await?
    .unwrap_or(0);
    solo_rows_left += orphan_rhp;
    assert_eq!(solo_rows_left, 0, "solo org left cascaded rows behind");
    let scope_alive = db::query!(
        admin,
        "SELECT count(*) AS count FROM users WHERE id = {scope_alice_uuid}"
    )
    .scalar::<i64>()
    .boxed()
    .await?
    .unwrap_or(0);
    let org_a_alive = db::query!(
        admin,
        "SELECT count(*) AS count FROM accounts WHERE id = {scope_a_uuid}"
    )
    .scalar::<i64>()
    .boxed()
    .await?
    .unwrap_or(0);
    let org_b_alive = db::query!(
        admin,
        "SELECT count(*) AS count FROM accounts WHERE id = {scope_b_uuid}"
    )
    .scalar::<i64>()
    .boxed()
    .await?
    .unwrap_or(0);
    assert_eq!((scope_alive, org_a_alive, org_b_alive), (1, 1, 1));

    let outsider = service
        .signup("outsider@example.com", "Outsider")
        .boxed()
        .await
        .expect("outsider signup");
    let outsider_delete = privacy
        .delete(&PrivacySubject {
            user_id: outsider.user_id,
            account_id: Some(scope_org_a.id),
        })
        .boxed()
        .await
        .expect("outsider scoped delete");
    assert_eq!(outsider_delete.records_affected, 0);
    assert!(outsider_delete.retained_reason.is_none());
    let org_a_after_outsider = db::query!(
        admin,
        "SELECT count(*) AS count FROM accounts WHERE id = {scope_a_uuid}"
    )
    .scalar::<i64>()
    .boxed()
    .await?
    .unwrap_or(0);
    assert_eq!(org_a_after_outsider, 1);

    Ok((
        owned_len,
        org_b_leaks,
        anon_a.records_affected,
        anon_retained,
        global_user_preserved,
        scoped_delete.records_affected,
        solo_rows_left,
    ))
}

async fn review_middleware(
    app: &Application,
    service: &TenancyService,
    mailer: &FakeAuthMailer,
) -> laravel::Result<(String, String, usize, usize)> {
    let mw_alice = service
        .signup("mw-alice@example.com", "MW Alice")
        .boxed()
        .await
        .expect("mw alice signup");
    let mw_bob = service
        .signup("mw-bob@example.com", "MW Bob")
        .boxed()
        .await
        .expect("mw bob signup");
    let mw_stranger = service
        .signup("mw-stranger@example.com", "MW Stranger")
        .boxed()
        .await
        .expect("mw stranger signup");
    let mw_org = service
        .create_organization(mw_alice.user_id, "MW Org", "mw-org")
        .boxed()
        .await
        .expect("mw org");
    let mw_invite = service
        .create_invitation(
            mw_org.id,
            mw_alice.user_id,
            "MW Alice",
            "mw-bob@example.com",
            &AccountRole::Member,
            mailer,
        )
        .boxed()
        .await
        .expect("mw invite");
    service
        .accept_invitation(
            mw_org.id,
            mw_bob.user_id,
            mw_invite.raw_token.expose_secret(),
        )
        .boxed()
        .await
        .expect("mw accept");

    let probe_bob = app
        .get("/api/tenant-probe")
        .header("x-test-user-id", mw_bob.user_id.to_string())
        .header("x-account-id", mw_org.id.to_string())
        .await;
    probe_bob.assert_ok();
    let probe_bob_body = probe_bob.json();
    let tenant_role = probe_bob_body["tenant"]["role"]
        .as_str()
        .expect("tenant role")
        .to_owned();
    let actor_role = probe_bob_body["actor"]["active_role"]
        .as_str()
        .expect("actor role")
        .to_owned();
    assert_eq!(tenant_role, "member");
    assert_eq!(actor_role, "member");
    let probe_bob_perms: BTreeSet<String> = probe_bob_body["actor"]["permissions"]
        .as_array()
        .expect("bob perms")
        .iter()
        .map(|value| value.as_str().expect("perm string").to_owned())
        .collect();
    let expected_member: BTreeSet<String> = [
        PERM_ACCOUNT_READ.to_owned(),
        PERM_MEMBERS_READ.to_owned(),
    ]
    .into_iter()
    .collect();
    assert_eq!(probe_bob_perms, expected_member);

    let probe_owner = app
        .get("/api/tenant-probe")
        .header("x-test-user-id", mw_alice.user_id.to_string())
        .header("x-account-id", mw_org.id.to_string())
        .await;
    probe_owner.assert_ok();
    let probe_owner_body = probe_owner.json();
    assert_eq!(probe_owner_body["tenant"]["role"], "owner");
    assert_eq!(probe_owner_body["actor"]["active_role"], "owner");
    let owner_perms_len = probe_owner_body["actor"]["permissions"]
        .as_array()
        .expect("owner perms")
        .len();

    app.get("/api/tenant-probe")
        .header("x-test-user-id", mw_stranger.user_id.to_string())
        .header("x-account-id", mw_org.id.to_string())
        .await
        .assert_forbidden();

    service
        .remove_member(mw_org.id, mw_alice.user_id, mw_bob.user_id)
        .boxed()
        .await
        .expect("remove mw bob");
    app.get("/api/tenant-probe")
        .header("x-test-user-id", mw_bob.user_id.to_string())
        .header("x-account-id", mw_org.id.to_string())
        .await
        .assert_forbidden();

    Ok((
        tenant_role,
        actor_role,
        probe_bob_perms.len(),
        owner_perms_len,
    ))
}

async fn review_base_url_validation(
    service: &TenancyService,
    mailer: &FakeAuthMailer,
) -> laravel::Result<(usize, bool)> {
    let url_owner = service
        .signup("url-owner@example.com", "URL Owner")
        .boxed()
        .await
        .expect("url owner signup");
    let url_org = service
        .create_organization(url_owner.user_id, "URL Org", "url-org")
        .boxed()
        .await
        .expect("url org");
    let mailer_before_invalid = mailer.sent().len();
    let invalid_base_urls = [
        "",
        "app.example.test",
        "ftp://app.example.test",
        "https://app.example.test?foo=bar",
        "https://app.example.test#frag",
        "https://app.example.test /space",
        "https://app.example.test/\nnewline",
    ];
    let mut rejected_base_urls = 0_usize;
    for invalid in invalid_base_urls {
        let (bad_service, _) =
            make_service(TenancyConfig::default().with_accept_invitation_base_url(invalid));
        let error = bad_service
            .create_invitation(
                url_org.id,
                url_owner.user_id,
                "URL Owner",
                "url-invitee@example.com",
                &AccountRole::Member,
                mailer,
            )
            .boxed()
            .await
            .expect_err("invalid accept_invitation_base_url must be rejected");
        assert!(
            matches!(
                error,
                TenancyServiceError::InvalidInput(ref message)
                    if message.contains("accept_invitation_base_url")
            ),
            "unexpected error for {invalid:?}: {error:?}"
        );
        rejected_base_urls += 1;
    }
    assert_eq!(rejected_base_urls, invalid_base_urls.len());
    assert_eq!(
        mailer.sent().len(),
        mailer_before_invalid,
        "rejected base urls must not send mail"
    );
    assert_eq!(
        admin_scalar_for_account("account_invitations", url_org.id)
            .boxed()
            .await?,
        0
    );

    let (path_service, _) =
        make_service(TenancyConfig::default().with_accept_invitation_base_url("/app"));
    path_service
        .create_invitation(
            url_org.id,
            url_owner.user_id,
            "URL Owner",
            "url-invitee@example.com",
            &AccountRole::Member,
            mailer,
        )
        .boxed()
        .await
        .expect("relative path base url is valid");
    let path_mail = mailer.sent();
    let last_mail = path_mail.last().expect("invitation mail captured");
    let path_base_valid = last_mail
        .accept_url
        .starts_with("/app/invitations/accept?account_id=");
    assert!(path_base_valid, "{}", last_mail.accept_url);
    Ok((rejected_base_urls, path_base_valid))
}

#[tokio::test]
async fn test_10_review_regressions() {
    let app = test_app(2);
    app.scope(async || -> laravel::Result<()> {
        Box::pin(async {
            reset_database().boxed().await?;
            let mailer = FakeAuthMailer::default();
            let (service, rbac) = make_service(TenancyConfig::default());
            let privacy = TenancyPrivacyHook::default();
            let admin = db::connection("admin")?;

            let (cross_fk_sqlstate, cross_fk_constraint, fk_org_a_roles) =
                Box::pin(review_composite_fk(&service, &admin))
                    .await
                    ?;
            let (race_successes, race_members, survivor_delete_capable, race_owner_synced) =
                Box::pin(review_last_owner_race(&service, &rbac, &mailer, &admin))
                    .await
                    ?;
            let (
                remove_escalation,
                demote_escalation,
                direct_org_members,
                sole_owner_synced,
                carol_sole_remove_protected,
            ) = Box::pin(review_direct_permissions(
                &service, &rbac, &mailer, &admin,
            ))
            .await
            ?;
            let (
                owner_after_transfer,
                dave_retained_affected,
                dave_retained_reason_sole,
                dave_zero_mutations,
                alice_delete_affected,
                alice_delete_clean,
                transfer_intact,
            ) = Box::pin(review_ownership_transfer(
                &service, &mailer, &admin, &privacy,
            ))
            .await
            ?;
            let (
                owned_len,
                org_b_leaks,
                anon_affected,
                anon_retained,
                global_user_preserved,
                solo_delete_affected,
                solo_rows_left,
            ) = Box::pin(review_scoped_privacy(&service, &admin, &privacy))
                .await
                ?;
            let (tenant_role, actor_role, member_perms_len, owner_perms_len) =
                Box::pin(review_middleware(&app, &service, &mailer))
                    .await
                    ?;
            let (rejected_base_urls, path_base_valid) =
                Box::pin(review_base_url_validation(&service, &mailer))
                    .await
                    ?;

            println!(
                "PROOF review_regressions: cross_fk_sqlstate={cross_fk_sqlstate} cross_fk_constraint={cross_fk_constraint} cross_fk_rows_after={fk_org_a_roles} race_successes={race_successes} race_remaining_members={race_members} race_survivor_delete_capable={survivor_delete_capable} race_owner_synced={race_owner_synced} direct_remove_escalation={remove_escalation} direct_demote_escalation={demote_escalation} direct_org_members={direct_org_members} sole_owner_synced={sole_owner_synced} carol_sole_remove_protected={carol_sole_remove_protected} owner_after_transfer={owner_after_transfer} dave_retained_affected={dave_retained_affected} dave_retained_reason_sole={dave_retained_reason_sole} dave_zero_mutations={dave_zero_mutations} alice_delete_affected={alice_delete_affected} alice_delete_clean={alice_delete_clean} transfer_intact={transfer_intact} scoped_export_owned_accounts={owned_len} scoped_export_other_leaks={org_b_leaks} scoped_anonymize_affected={anon_affected} scoped_anonymize_retained={anon_retained} scoped_anonymize_global_user_preserved={global_user_preserved} scoped_solo_delete_affected={solo_delete_affected} scoped_solo_rows_left={solo_rows_left} middleware_tenant_role={tenant_role} middleware_actor_role={actor_role} middleware_member_perms={member_perms_len} middleware_owner_perms={owner_perms_len} middleware_nonmember=403 middleware_revoked=403 invalid_base_urls_rejected={rejected_base_urls} path_base_url_valid={path_base_valid}",
            );
            Ok(())
        })
        .await
    })
    .boxed()
    .await
    .expect("test 10");
}
