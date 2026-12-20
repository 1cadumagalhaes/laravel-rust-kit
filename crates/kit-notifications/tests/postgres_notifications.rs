//! Real PostgreSQL 17 integration suite for `kit-notifications`.
//!
//! Requires PostgreSQL on `127.0.0.1:55453` (override with `KIT_PG_PORT`) with
//! database `kit_notifications_test` and roles `migrator_admin` / `app_user`.

#![allow(clippy::too_many_lines)]

use std::sync::Arc;

use kit_core::extensions::{PrivacyHook, PrivacySubject};
use kit_core::provider::{KitCoreBootState, KitCoreServiceProvider};
use kit_core::registries::{
    ModuleRegistry, NavigationRegistry, PageContractRegistry, PermissionRegistry,
};
use kit_core::tenancy::{
    AccountId, AccountKind, AccountRole, ActorContext, TenantContext, UserId, with_tenant_tx,
};
use kit_notifications::{
    BROADCAST_CHANNEL_PATTERN, CHANNEL_IN_APP, ChannelAuthorizerService, DispatchNotificationInput,
    EVENT_NOTIFICATION_CREATED, ExternalNotificationChannelRegistry, ListNotificationsQuery,
    MODULE_ID, NotificationError, NotificationsConfig, NotificationsPrivacyHook,
    NotificationsService, NotificationsServiceProvider, PERMISSION_MANAGE, PERMISSION_READ,
    PostgresMembershipAuthorizer, RecordingExternalChannel, UpsertPreferenceInput,
    register_web_routes,
};
use kit_tenancy::TenancyServiceProvider;
use laravel::Application;
use laravel::broadcast::Channels;
use laravel::config::Env;
use laravel::config::app::Environment;
use laravel::config::broadcasting::Reverb;
use laravel::config::database::ConnectionConfig;
use laravel::config::session::Driver;
use laravel::crypt::{Cipher, Encrypter};
use laravel::db;
use laravel::foundation::ApplicationBuilder;
use laravel::http::{Middleware, Next, Request, Response};
use laravel::inertia::{self, RootPage};
use laravel::testing::{MakesConsoleRequests, MakesHttpRequests};
use laravel::view::Html;
use serde_json::json;
use tokio::sync::OnceCell;
use uuid::Uuid;

fn pg_port() -> String {
    std::env::var("KIT_PG_PORT").unwrap_or_else(|_| "55453".to_owned())
}

fn super_db_url() -> String {
    format!(
        "postgres://postgres:postgres@127.0.0.1:{}/kit_notifications_test",
        pg_port()
    )
}

fn admin_db_url() -> String {
    format!(
        "postgres://migrator_admin:migrator_pass@127.0.0.1:{}/kit_notifications_test",
        pg_port()
    )
}

fn app_db_url() -> String {
    format!(
        "postgres://app_user:app_pass@127.0.0.1:{}/kit_notifications_test",
        pg_port()
    )
}

static READY: OnceCell<()> = OnceCell::const_new();

struct TestAuth;

impl Middleware for TestAuth {
    async fn handle(&self, mut request: Request, next: Next) -> laravel::Result<Response> {
        let user = request
            .header("x-test-user-id")
            .and_then(|raw| Uuid::parse_str(raw.trim()).ok())
            .map(UserId::from_uuid);
        let Some(user_id) = user else {
            return Ok(next.run(request).await);
        };
        let permissions: Vec<String> = request
            .header("x-test-permissions")
            .unwrap_or("")
            .split(',')
            .map(str::trim)
            .filter(|permission| !permission.is_empty())
            .map(ToOwned::to_owned)
            .collect();
        let mut actor = ActorContext::authenticated(user_id, "Test User", "test@example.test")
            .with_permissions(permissions);
        let active_account = request
            .header("x-test-account-id")
            .and_then(|raw| AccountId::parse(raw.trim()).ok());
        if let Some(account_id) = active_account {
            actor =
                actor.with_active_account(account_id, AccountKind::Personal, AccountRole::Member);
        }
        request.extensions_mut().insert(actor);

        let tenant_account = request
            .header("x-test-tenant-account-id")
            .and_then(|raw| AccountId::parse(raw.trim()).ok());
        if let Some(account_id) = tenant_account {
            request.extensions_mut().insert(TenantContext {
                account_id,
                user_id,
                role: AccountRole::Member,
            });
        }
        Ok(next.run(request).await)
    }
}

struct TestInertia;

impl inertia::Middleware for TestInertia {
    fn root_view(&self, page: &RootPage<'_>) -> laravel::Result<Html> {
        Ok(Html::raw(format!(
            "<!DOCTYPE html><html><head>{}</head><body>{}</body></html>",
            page.head(),
            page.body()
        )))
    }
}

fn base_builder() -> ApplicationBuilder {
    Application::configure()
        .replace_env(Env::default())
        .with_config(|config, _| {
            config.app.key = Some(Encrypter::generate_key(Cipher::Aes256Cbc));
            config.session.driver = Driver::Memory;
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
            config.broadcasting.default = "reverb".into();
            config
                .broadcasting
                .add_connection("reverb", Reverb::new("app", "key", "secret"));
        })
        .with_providers(|providers| {
            providers.add(NotificationsServiceProvider);
            providers.add(TenancyServiceProvider::default());
            providers.add(KitCoreServiceProvider);
        })
}

fn plain_app() -> Application {
    base_builder().create()
}

fn http_app(with_authorizer: bool) -> Application {
    http_app_in(Environment::Production, with_authorizer)
}

/// HTTP app whose `app.env` is `env`, so the `/notifications/test` guard can be
/// exercised in a non-production environment as well as in production.
fn http_app_in(env: Environment, with_authorizer: bool) -> Application {
    let builder = base_builder()
        .with_config(move |config, _| {
            config.app.env = env;
        })
        .with_middleware(|middleware, _| {
            middleware.append(TestAuth);
            middleware.web(|web| {
                web.append(inertia::middleware(TestInertia));
            });
        })
        .with_routing(|routing, _| {
            routing.web(|routes| {
                register_web_routes(routes);
            });
            routing.routes(|routes| {
                let mut channels = Channels::default();
                kit_notifications::register_broadcast_channels(&mut channels);
                routes.post("/broadcasting/auth", channels);
            });
        });
    if with_authorizer {
        builder
            .with_services(|services| {
                services.instance(ChannelAuthorizerService::new(Arc::new(
                    PostgresMembershipAuthorizer,
                )));
            })
            .create()
    } else {
        builder.create()
    }
}

async fn prepare_database() -> laravel::Result<()> {
    let su = db::connection("superuser")?;

    let admin_exists = db::query!(
        su,
        "SELECT count(*) FROM pg_roles WHERE rolname = 'migrator_admin'"
    )
    .scalar::<i64>()
    .await?
    .unwrap_or(0);
    if admin_exists == 0 {
        su.query("CREATE ROLE migrator_admin LOGIN PASSWORD 'migrator_pass' NOSUPERUSER BYPASSRLS")
            .statement()
            .await?;
    } else {
        su.query(
            "ALTER ROLE migrator_admin WITH LOGIN PASSWORD 'migrator_pass' NOSUPERUSER BYPASSRLS",
        )
        .statement()
        .await?;
    }

    let app_exists = db::query!(
        su,
        "SELECT count(*) FROM pg_roles WHERE rolname = 'app_user'"
    )
    .scalar::<i64>()
    .await?
    .unwrap_or(0);
    if app_exists == 0 {
        su.query(
            "CREATE ROLE app_user LOGIN PASSWORD 'app_pass' NOSUPERUSER NOBYPASSRLS NOINHERIT",
        )
        .statement()
        .await?;
    } else {
        su.query(
            "ALTER ROLE app_user WITH LOGIN PASSWORD 'app_pass' NOSUPERUSER NOBYPASSRLS NOINHERIT",
        )
        .statement()
        .await?;
    }
    su.query("REVOKE migrator_admin FROM app_user")
        .statement()
        .await?;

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
    Ok(())
}

async fn ensure_ready(app: &Application) {
    READY
        .get_or_init(|| async {
            app.scope(async || {
                prepare_database()
                    .await
                    .expect("prepare database roles + schema");
            })
            .await;
            let result = app.command("migrate --database admin --force").await;
            result.assert_successful();
        })
        .await;
}

async fn reset_rows() -> laravel::Result<()> {
    let admin = db::connection("admin")?;
    db::query!(admin, "DELETE FROM notifications")
        .statement()
        .await?;
    db::query!(admin, "DELETE FROM notification_preferences")
        .statement()
        .await?;
    db::query!(admin, "DELETE FROM account_memberships")
        .statement()
        .await?;
    db::query!(admin, "DELETE FROM accounts")
        .statement()
        .await?;
    db::query!(admin, "DELETE FROM users").statement().await?;
    Ok(())
}

async fn seed_user(user_id: UserId, email: &str, name: &str) -> laravel::Result<()> {
    let admin = db::connection("admin")?;
    let uuid = user_id.as_uuid();
    let name = name.to_owned();
    let email = email.to_owned();
    db::query!(
        admin,
        "INSERT INTO users (id, email, name) VALUES ({uuid}, {email}, {name})"
    )
    .statement()
    .await?;
    Ok(())
}

async fn seed_account(
    account_id: AccountId,
    owner: UserId,
    slug: &str,
    kind: &str,
) -> laravel::Result<()> {
    let admin = db::connection("admin")?;
    let uuid = account_id.as_uuid();
    let owner_uuid = owner.as_uuid();
    let slug = slug.to_owned();
    let kind = kind.to_owned();
    let name = format!("Account {slug}");
    db::query!(
        admin,
        "INSERT INTO accounts (id, kind, name, slug, owner_user_id)
         VALUES ({uuid}, {kind}, {name}, {slug}, {owner_uuid})"
    )
    .statement()
    .await?;
    Ok(())
}

async fn seed_membership(
    account_id: AccountId,
    user_id: UserId,
    role: &str,
) -> laravel::Result<()> {
    let admin = db::connection("admin")?;
    let membership_id = Uuid::now_v7();
    let account_uuid = account_id.as_uuid();
    let user_uuid = user_id.as_uuid();
    let role = role.to_owned();
    db::query!(
        admin,
        "INSERT INTO account_memberships (id, account_id, user_id, role)
         VALUES ({membership_id}, {account_uuid}, {user_uuid}, {role})"
    )
    .statement()
    .await?;
    Ok(())
}

async fn seed_tenant(
    account_id: AccountId,
    user_id: UserId,
    slug: &str,
    role: &str,
) -> laravel::Result<()> {
    seed_user(user_id, &format!("{slug}@example.test"), "Test User").await?;
    seed_account(account_id, user_id, slug, "organization").await?;
    seed_membership(account_id, user_id, role).await?;
    Ok(())
}

fn notification_input(
    account_id: AccountId,
    user_id: UserId,
    category: &str,
    title: &str,
) -> DispatchNotificationInput {
    DispatchNotificationInput {
        account_id,
        user_id,
        category: category.to_owned(),
        kind: "system.notice".to_owned(),
        title: title.to_owned(),
        body: format!("Body for {title}"),
        action_url: Some("/notifications".to_owned()),
        payload: json!({ "title": title }),
        dedup_key: None,
        bypass_preferences: false,
    }
}

#[tokio::test]
async fn provider_boots_registers_contracts_and_types_export_coexist() {
    let app = Application::configure()
        .replace_env(Env::default())
        .with_providers(|providers| {
            providers.add(NotificationsServiceProvider);
            providers.add(KitCoreServiceProvider);
        })
        .create();
    app.boot().await.expect("notifications provider boots");

    let boot_state = app.resolve::<KitCoreBootState>().await;
    assert_eq!(boot_state.count(), 1);

    let modules = app.resolve::<ModuleRegistry>().await;
    assert!(modules.contains(MODULE_ID));

    let permissions = app.resolve::<PermissionRegistry>().await;
    assert!(permissions.contains(PERMISSION_READ));
    assert!(permissions.contains(PERMISSION_MANAGE));
    assert_eq!(permissions.for_module(MODULE_ID).len(), 2);

    let nav = app.resolve::<NavigationRegistry>().await;
    assert!(nav.visible_for(&ActorContext::anonymous()).is_empty());
    let reader = ActorContext::authenticated(UserId::new(), "Ada", "ada@example.test")
        .with_permissions([PERMISSION_READ]);
    let visible = nav.visible_for(&reader);
    assert_eq!(visible.len(), 1);
    assert_eq!(visible[0].id, "notifications");
    assert_eq!(visible[0].order, 30);
    assert_eq!(visible[0].icon, "bell");
    assert_eq!(
        visible[0].required_permission.as_deref(),
        Some(PERMISSION_READ)
    );

    let contracts = app.resolve::<PageContractRegistry>().await;
    let index = contracts
        .component("Notifications/Index")
        .expect("index contract");
    assert_eq!(index.rust_type, "NotificationsIndexPageProps");
    assert_eq!(index.module_id, MODULE_ID);
    let prefs = contracts
        .component("Notifications/Preferences")
        .expect("preferences contract");
    assert_eq!(prefs.rust_type, "NotificationsPreferencesPageProps");

    let privacy = app.resolve::<kit_core::extensions::PrivacyRegistry>().await;
    assert_eq!(privacy.hooks().len(), 1);
    assert_eq!(privacy.hooks()[0].module_id(), MODULE_ID);

    let registry = app.resolve::<ExternalNotificationChannelRegistry>().await;
    assert!(registry.all().is_empty());
    let config = app.resolve::<NotificationsConfig>().await;
    assert_eq!(config.route_prefix, "/notifications");
    assert_eq!(config.default_page_size, 20);
    assert_eq!(config.max_page_size, 100);
    assert!(config.broadcast_enabled);
    assert!(!config.categories.is_empty());
    let _service = app.resolve::<NotificationsService>().await;
    assert_eq!(
        BROADCAST_CHANNEL_PATTERN,
        "account.{account_id}.notifications"
    );

    let dir = tempfile::tempdir().expect("tempdir");
    let notifications_files =
        kit_notifications::export_notifications_types(dir.path()).expect("notifications export");
    let core_files = kit_core::exports::export_core_types(dir.path()).expect("core export");
    assert_eq!(notifications_files.len(), 8);
    assert!(notifications_files.contains(&"notifications.ts".to_owned()));
    assert!(core_files.contains(&"index.ts".to_owned()));
    let barrel = std::fs::read_to_string(dir.path().join("notifications.ts")).expect("barrel");
    assert!(barrel.contains("from './NotificationDto'"));
    assert!(!barrel.contains(".ts'") && !barrel.contains(".ts\""));
    assert!(
        !std::fs::read_to_string(dir.path().join("index.ts"))
            .unwrap()
            .contains("NotificationDto")
    );
}

#[tokio::test]
async fn rls_enforces_tenant_and_user_isolation() {
    let app = plain_app();
    ensure_ready(&app).await;

    let account_a = AccountId::new();
    let account_b = AccountId::new();
    let user_a = UserId::new();
    let user_b = UserId::new();
    let user_c = UserId::new();
    let user_other = UserId::new();

    app.scope(async || {
        reset_rows().await.expect("reset rows");
        seed_tenant(account_a, user_a, "tenant-a", "owner")
            .await
            .expect("seed tenant a");
        seed_user(user_b, "user-b@example.test", "User B")
            .await
            .expect("seed user b");
        seed_membership(account_a, user_b, "member")
            .await
            .expect("membership b");
        seed_tenant(account_b, user_other, "tenant-b", "owner")
            .await
            .expect("seed tenant b");
        seed_user(user_c, "user-c@example.test", "User C")
            .await
            .expect("seed user c");
    })
    .await;

    let service = (*app.resolve::<NotificationsService>().await).clone();
    let (notif_a, notif_b, notif_user_b) = app
        .scope(async || {
            let _broadcasts = laravel::broadcast::fake();
            let outcome_a = service
                .dispatch(notification_input(account_a, user_a, "system", "For A"))
                .await
                .expect("dispatch a");
            let notif_a = outcome_a.notification.expect("persisted a").id;
            let outcome_b = service
                .dispatch(notification_input(account_b, user_other, "system", "For B"))
                .await
                .expect("dispatch b");
            let notif_b = outcome_b.notification.expect("persisted b").id;
            let outcome_ub = service
                .dispatch(notification_input(
                    account_a,
                    user_b,
                    "system",
                    "For user B",
                ))
                .await
                .expect("dispatch user b");
            let notif_user_b = outcome_ub.notification.expect("persisted user b").id;
            (notif_a, notif_b, notif_user_b)
        })
        .await;

    app.scope(async || {
        // app_user cannot read the migrations ledger.
        let app_conn = db::connection("app").expect("app connection");
        let migration_read = app_conn
            .query("SELECT count(*) FROM migrations")
            .scalar::<i64>()
            .await;
        let error = migration_read.expect_err("app_user must not read migrations");
        let message = error.to_string();
        assert!(
            message.contains("permission denied") || message.contains("42501"),
            "unexpected permission error: {message}"
        );

        // Unscoped RLS reads return zero rows even though rows exist.
        let unscoped = db::query!("SELECT count(*) FROM notifications")
            .scalar::<i64>()
            .await
            .expect("unscoped count")
            .unwrap_or(-1);
        assert_eq!(unscoped, 0, "unscoped RLS read must return zero rows");

        let unscoped_prefs = db::query!("SELECT count(*) FROM notification_preferences")
            .scalar::<i64>()
            .await
            .expect("unscoped prefs")
            .unwrap_or(-1);
        assert_eq!(unscoped_prefs, 0);

        // Tenant A cannot see Tenant B rows under tenant scope.
        let account_a_uuid = account_a.as_uuid();
        let visible_b = with_tenant_tx(account_a, async move |tx| {
            db::query!(
                tx,
                "SELECT count(*) FROM notifications WHERE id = {notif_b}"
            )
            .scalar::<i64>()
            .await
        })
        .await
        .expect("tenant query")
        .unwrap_or(-1);
        assert_eq!(visible_b, 0);

        // Tenant A cannot modify Tenant B rows even by id.
        let account_a_uuid_copy = account_a_uuid;
        let updated_b = with_tenant_tx(account_a, async move |tx| {
            let result = db::query!(
                tx,
                "UPDATE notifications SET read_at = now()
                 WHERE id = {notif_b} AND account_id = {account_a_uuid_copy}"
            )
            .statement()
            .await?;
            Ok(result.rows_affected())
        })
        .await
        .expect("tenant update");
        assert_eq!(updated_b, 0);
    })
    .await;

    app.scope(async || {
        // Cross-tenant and cross-user service checks.
        let list_a = service
            .list(
                account_a,
                user_a,
                ListNotificationsQuery {
                    limit: Some(10),
                    ..ListNotificationsQuery::default()
                },
            )
            .await
            .expect("list a");
        assert_eq!(list_a.items.len(), 1);
        assert_eq!(list_a.items[0].id, notif_a);

        assert!(matches!(
            service.mark_read(account_a, user_a, notif_b).await,
            Err(NotificationError::NotFound)
        ));
        assert!(matches!(
            service.mark_read(account_a, user_a, notif_user_b).await,
            Err(NotificationError::NotFound)
        ));
        assert!(matches!(
            service.mark_read(account_b, user_other, notif_a).await,
            Err(NotificationError::NotFound)
        ));
        assert!(matches!(
            service
                .delete_preference(account_a, user_other, "system", "in_app")
                .await,
            Ok(false)
        ));
        let list_user_a_after = service
            .list(account_a, user_a, ListNotificationsQuery::default())
            .await
            .expect("list a");
        assert_eq!(list_user_a_after.unread_count, 1);
        let list_user_b = service
            .list(account_a, user_b, ListNotificationsQuery::default())
            .await
            .expect("list user b");
        assert_eq!(list_user_b.items.len(), 1);
        assert_eq!(list_user_b.items[0].id, notif_user_b);
        assert_eq!(list_user_b.unread_count, 1);
        // user_b's mark_all_read must not touch user_a's rows.
        let marked = service
            .mark_all_read(account_a, user_b, None)
            .await
            .expect("mark user b read");
        assert_eq!(marked, 1);
        assert_eq!(
            service
                .unread_count(account_a, user_a)
                .await
                .expect("unread a"),
            1
        );
        assert_eq!(
            service
                .unread_count(account_a, user_b)
                .await
                .expect("unread b"),
            0
        );
        let _ = user_c;
    })
    .await;
}

#[tokio::test]
async fn dispatch_dedup_pagination_and_read_state() {
    let app = plain_app();
    ensure_ready(&app).await;
    let account = AccountId::new();
    let user = UserId::new();
    app.scope(async || {
        reset_rows().await.expect("reset rows");
        seed_tenant(account, user, "dispatch", "owner")
            .await
            .expect("seed tenant");
    })
    .await;

    let service = (*app.resolve::<NotificationsService>().await).clone();
    app.scope(async || {
        let broadcasts = laravel::broadcast::fake();
        let outcome = service
            .dispatch(notification_input(account, user, "system", "First"))
            .await
            .expect("dispatch first");
        assert!(!outcome.deduplicated);
        assert!(outcome.notification_id.is_some());
        assert_eq!(outcome.unread_count, 1);
        assert!(outcome.broadcast);

        let wire =
            kit_notifications::notifications_channel_wire_name(account).expect("wire channel name");
        assert_eq!(wire, format!("private-account.{account}.notifications"));
        let recorded = broadcasts.broadcast_named(EVENT_NOTIFICATION_CREATED);
        assert_eq!(recorded.len(), 1);
        assert_eq!(recorded[0].channels, vec![wire.clone()]);
        assert_eq!(recorded[0].payload["title"], "First");
        assert_eq!(recorded[0].payload["unreadCount"], 1);

        // Dedup: second dispatch with same dedup_key is idempotent and does not broadcast.
        let mut dedup_input = notification_input(account, user, "system", "Dedup");
        dedup_input.dedup_key = Some("invoice-1".to_owned());
        let first_dedup = service
            .dispatch(dedup_input.clone())
            .await
            .expect("dispatch dedup first");
        assert!(!first_dedup.deduplicated);
        assert!(first_dedup.notification_id.is_some());
        let count_after_first = broadcasts.broadcast_named(EVENT_NOTIFICATION_CREATED).len();
        let second_dedup = service
            .dispatch(dedup_input)
            .await
            .expect("dispatch dedup second");
        assert!(second_dedup.deduplicated);
        assert!(second_dedup.notification.is_none());
        assert!(!second_dedup.broadcast);
        assert_eq!(
            broadcasts.broadcast_named(EVENT_NOTIFICATION_CREATED).len(),
            count_after_first,
            "deduplicated dispatch must not broadcast again"
        );
        let all_after_dedup = service
            .list(
                account,
                user,
                ListNotificationsQuery {
                    limit: Some(100),
                    ..ListNotificationsQuery::default()
                },
            )
            .await
            .expect("list after dedup");
        assert_eq!(
            all_after_dedup
                .items
                .iter()
                .filter(|item| item.dedup_key.as_deref() == Some("invoice-1"))
                .count(),
            1
        );

        // Add more notifications with mixed categories.
        for index in 0..4 {
            let category = if index % 2 == 0 { "billing" } else { "system" };
            service
                .dispatch(notification_input(
                    account,
                    user,
                    category,
                    &format!("Item {index}"),
                ))
                .await
                .expect("dispatch item");
        }

        // Keyset pagination across all pages.
        let mut seen_ids = Vec::new();
        let mut cursor: Option<String> = None;
        let mut pages = 0;
        loop {
            let page = service
                .list(
                    account,
                    user,
                    ListNotificationsQuery {
                        cursor: cursor.clone(),
                        limit: Some(2),
                        unread_only: false,
                        category: None,
                    },
                )
                .await
                .expect("list page");
            assert_eq!(page.unread_count, 6);
            pages += 1;
            for item in &page.items {
                assert!(!seen_ids.contains(&item.id), "duplicate item across pages");
                seen_ids.push(item.id);
            }
            if !page.has_more {
                assert!(page.next_cursor.is_none());
                break;
            }
            assert_eq!(page.items.len(), 2);
            cursor = page.next_cursor;
            assert!(cursor.is_some());
            assert!(pages < 10, "pagination did not terminate");
        }
        assert_eq!(seen_ids.len(), 6);
        assert_eq!(pages, 3);

        // Category filter.
        let billing = service
            .list(
                account,
                user,
                ListNotificationsQuery {
                    limit: Some(10),
                    category: Some("billing".to_owned()),
                    ..ListNotificationsQuery::default()
                },
            )
            .await
            .expect("billing list");
        assert_eq!(billing.items.len(), 2);
        assert!(billing.items.iter().all(|item| item.category == "billing"));

        // Invalid cursor / category rejected.
        assert!(matches!(
            service
                .list(
                    account,
                    user,
                    ListNotificationsQuery {
                        cursor: Some("bad!".to_owned()),
                        ..ListNotificationsQuery::default()
                    },
                )
                .await,
            Err(NotificationError::InvalidInput(_))
        ));
        assert!(matches!(
            service
                .list(
                    account,
                    user,
                    ListNotificationsQuery {
                        category: Some("Bad Category".to_owned()),
                        ..ListNotificationsQuery::default()
                    },
                )
                .await,
            Err(NotificationError::InvalidInput(_))
        ));

        // Unread only and mark_read idempotency.
        let target = seen_ids[0];
        let read_once = service
            .mark_read(account, user, target)
            .await
            .expect("mark read");
        assert!(read_once.read_at.is_some());
        let read_again = service
            .mark_read(account, user, target)
            .await
            .expect("mark read again");
        assert_eq!(read_again.read_at, read_once.read_at);
        assert_eq!(
            service.unread_count(account, user).await.expect("unread"),
            5
        );
        let unread_only = service
            .list(
                account,
                user,
                ListNotificationsQuery {
                    limit: Some(10),
                    unread_only: true,
                    ..ListNotificationsQuery::default()
                },
            )
            .await
            .expect("unread only");
        assert_eq!(unread_only.items.len(), 5);
        assert!(unread_only.items.iter().all(|item| item.read_at.is_none()));

        // mark_all_read with category filter, then none.
        let marked_billing = service
            .mark_all_read(account, user, Some("billing"))
            .await
            .expect("mark billing");
        assert_eq!(marked_billing, 2);
        let marked_rest = service
            .mark_all_read(account, user, None)
            .await
            .expect("mark rest");
        assert_eq!(marked_rest, 3);
        assert_eq!(
            service
                .mark_all_read(account, user, None)
                .await
                .expect("again"),
            0
        );
        assert_eq!(
            service.unread_count(account, user).await.expect("unread"),
            0
        );
    })
    .await;

    // Broadcast disabled config suppresses broadcast.
    let config = (*app.resolve::<NotificationsConfig>().await).clone();
    let mut quiet_config = config;
    quiet_config.broadcast_enabled = false;
    let quiet_service =
        NotificationsService::new(quiet_config, ExternalNotificationChannelRegistry::new());
    app.scope(async || {
        let broadcasts = laravel::broadcast::fake();
        let outcome = quiet_service
            .dispatch(notification_input(account, user, "system", "Quiet"))
            .await
            .expect("quiet dispatch");
        assert!(!outcome.broadcast);
        assert!(
            broadcasts
                .broadcast_named(EVENT_NOTIFICATION_CREATED)
                .is_empty()
        );
    })
    .await;
}

#[tokio::test]
async fn broadcast_failure_preserves_notification_and_delivers_external_channels() {
    let app = base_builder()
        .with_config(|config, _| {
            config.broadcasting.add_connection(
                "reverb",
                Reverb::new("app", "key", "secret").endpoint("http://127.0.0.1:1"),
            );
        })
        .create();
    ensure_ready(&app).await;
    let account = AccountId::new();
    let user = UserId::new();
    app.scope(async || {
        reset_rows().await.expect("reset rows");
        seed_tenant(account, user, "broadcast-fail", "owner")
            .await
            .expect("seed tenant");
    })
    .await;

    let config = (*app.resolve::<NotificationsConfig>().await).clone();
    let recording = RecordingExternalChannel::new("email", "Email", true);
    let mut registry = ExternalNotificationChannelRegistry::new();
    registry
        .register(Arc::new(recording.clone()))
        .expect("register email");
    let service = NotificationsService::new(config, registry);

    app.scope(async || {
        let outcome = service
            .dispatch(notification_input(
                account,
                user,
                "system",
                "Broadcast fails",
            ))
            .await
            .expect("dispatch survives broadcast failure");
        assert!(outcome.notification.is_some());
        assert!(outcome.notification_id.is_some());
        assert!(!outcome.broadcast);
        assert!(outcome.broadcast_error.is_some());
        assert_eq!(outcome.external_deliveries.len(), 1);
        assert!(outcome.external_deliveries[0].delivered);
        assert_eq!(outcome.external_deliveries[0].channel, "email");
        assert_eq!(recording.delivery_count(), 1);
        assert_eq!(
            service
                .list(account, user, ListNotificationsQuery::default())
                .await
                .expect("persisted notification")
                .items
                .len(),
            1
        );
    })
    .await;
}

#[tokio::test]
async fn preferences_crud_and_external_channel_enforcement() {
    let app = plain_app();
    ensure_ready(&app).await;
    let account = AccountId::new();
    let user = UserId::new();
    app.scope(async || {
        reset_rows().await.expect("reset rows");
        seed_tenant(account, user, "prefs", "owner")
            .await
            .expect("seed tenant");
    })
    .await;

    let config = (*app.resolve::<NotificationsConfig>().await).clone();
    let recording = RecordingExternalChannel::new("email", "Email", false);
    let mut registry = ExternalNotificationChannelRegistry::new();
    assert!(registry.all().is_empty());
    assert!(matches!(
        registry.register(Arc::new(RecordingExternalChannel::new(
            "in_app", "In-app", true
        ))),
        Err(NotificationError::ChannelConflict(_))
    ));
    assert!(matches!(
        registry.register(Arc::new(RecordingExternalChannel::new(
            "auth_mail",
            "Auth mail",
            true
        ))),
        Err(NotificationError::ChannelConflict(_))
    ));
    assert!(matches!(
        registry.register(Arc::new(RecordingExternalChannel::new(
            "Bad Key", "Bad", true
        ))),
        Err(NotificationError::InvalidInput(_))
    ));
    registry
        .register(Arc::new(recording.clone()))
        .expect("register email");
    assert!(matches!(
        registry.register(Arc::new(RecordingExternalChannel::new(
            "email", "Email 2", false
        ))),
        Err(NotificationError::ChannelConflict(_))
    ));
    assert!(registry.contains("email"));
    assert_eq!(registry.keys(), vec!["email".to_owned()]);
    let service = NotificationsService::new(config, registry);

    app.scope(async || {
        // Preference CRUD.
        assert!(
            service
                .list_preferences(account, user)
                .await
                .expect("empty prefs")
                .is_empty()
        );
        let first = service
            .upsert_preference(
                account,
                user,
                UpsertPreferenceInput {
                    category: "system".to_owned(),
                    channel: CHANNEL_IN_APP.to_owned(),
                    enabled: false,
                },
            )
            .await
            .expect("upsert in_app false");
        assert!(!first.enabled);
        let second = service
            .upsert_preference(
                account,
                user,
                UpsertPreferenceInput {
                    category: "system".to_owned(),
                    channel: CHANNEL_IN_APP.to_owned(),
                    enabled: true,
                },
            )
            .await
            .expect("upsert in_app true");
        assert_eq!(second.id, first.id);
        assert!(second.enabled);
        let batch = service
            .upsert_preferences_batch(
                account,
                user,
                vec![
                    UpsertPreferenceInput {
                        category: "system".to_owned(),
                        channel: "email".to_owned(),
                        enabled: true,
                    },
                    UpsertPreferenceInput {
                        category: "billing".to_owned(),
                        channel: CHANNEL_IN_APP.to_owned(),
                        enabled: false,
                    },
                ],
            )
            .await
            .expect("batch upsert");
        assert_eq!(batch.len(), 2);
        assert_eq!(
            service
                .list_preferences(account, user)
                .await
                .expect("list prefs")
                .len(),
            3
        );
        assert!(matches!(
            service
                .upsert_preference(
                    account,
                    user,
                    UpsertPreferenceInput {
                        category: "system".to_owned(),
                        channel: "auth_mail".to_owned(),
                        enabled: true,
                    },
                )
                .await,
            Err(NotificationError::ChannelConflict(_))
        ));
        assert!(matches!(
            service
                .upsert_preference(
                    account,
                    user,
                    UpsertPreferenceInput {
                        category: "Bad".to_owned(),
                        channel: "email".to_owned(),
                        enabled: true,
                    },
                )
                .await,
            Err(NotificationError::InvalidInput(_))
        ));
        let deleted = service
            .delete_preference(account, user, "billing", CHANNEL_IN_APP)
            .await
            .expect("delete pref");
        assert!(deleted);
        let deleted_again = service
            .delete_preference(account, user, "billing", CHANNEL_IN_APP)
            .await
            .expect("delete pref again");
        assert!(!deleted_again);

        // Disable in_app for category system; email pref is true.
        service
            .upsert_preference(
                account,
                user,
                UpsertPreferenceInput {
                    category: "system".to_owned(),
                    channel: CHANNEL_IN_APP.to_owned(),
                    enabled: false,
                },
            )
            .await
            .expect("disable in_app");
        let broadcasts = laravel::broadcast::fake();
        let before = service
            .list(account, user, ListNotificationsQuery::default())
            .await
            .expect("before")
            .items
            .len();

        // Disabling in_app skips DB insert & broadcast but still delivers enabled external.
        let outcome = service
            .dispatch(notification_input(account, user, "system", "No in-app"))
            .await
            .expect("dispatch no in_app");
        assert!(!outcome.in_app_enabled);
        assert!(outcome.notification.is_none());
        assert!(!outcome.broadcast);
        assert!(
            broadcasts
                .broadcast_named(EVENT_NOTIFICATION_CREATED)
                .is_empty()
        );
        assert_eq!(recording.delivery_count(), 1);
        assert_eq!(outcome.external_deliveries.len(), 1);
        assert!(outcome.external_deliveries[0].delivered);
        assert_eq!(
            service
                .list(account, user, ListNotificationsQuery::default())
                .await
                .expect("after")
                .items
                .len(),
            before
        );

        // Disable email external too: nothing happens.
        service
            .upsert_preference(
                account,
                user,
                UpsertPreferenceInput {
                    category: "system".to_owned(),
                    channel: "email".to_owned(),
                    enabled: false,
                },
            )
            .await
            .expect("disable email");
        let outcome = service
            .dispatch(notification_input(account, user, "system", "Nothing"))
            .await
            .expect("dispatch nothing");
        assert!(outcome.notification.is_none());
        assert!(outcome.external_deliveries.is_empty());
        assert_eq!(recording.delivery_count(), 1);

        // External failure does not roll back in-app insert; re-enable in_app and email.
        service
            .upsert_preferences_batch(
                account,
                user,
                vec![
                    UpsertPreferenceInput {
                        category: "system".to_owned(),
                        channel: CHANNEL_IN_APP.to_owned(),
                        enabled: true,
                    },
                    UpsertPreferenceInput {
                        category: "system".to_owned(),
                        channel: "email".to_owned(),
                        enabled: true,
                    },
                ],
            )
            .await
            .expect("re-enable both");
        recording.set_failure(Some("smtp down"));
        let outcome = service
            .dispatch(notification_input(account, user, "system", "Email fails"))
            .await
            .expect("dispatch with failing external");
        assert!(outcome.notification.is_some());
        assert!(outcome.broadcast);
        assert_eq!(outcome.external_deliveries.len(), 1);
        assert!(!outcome.external_deliveries[0].delivered);
        assert_eq!(
            outcome.external_deliveries[0].error.as_deref(),
            Some("smtp down")
        );
        assert_eq!(
            service
                .list(account, user, ListNotificationsQuery::default())
                .await
                .expect("persisted")
                .items
                .len(),
            before + 1
        );
        recording.set_failure(None);

        // bypass_preferences overrides disabled in_app.
        service
            .upsert_preference(
                account,
                user,
                UpsertPreferenceInput {
                    category: "system".to_owned(),
                    channel: CHANNEL_IN_APP.to_owned(),
                    enabled: false,
                },
            )
            .await
            .expect("disable in_app again");
        let mut bypass = notification_input(account, user, "system", "Bypass");
        bypass.bypass_preferences = true;
        let outcome = service.dispatch(bypass).await.expect("dispatch bypass");
        assert!(outcome.in_app_enabled);
        assert!(outcome.notification.is_some());
        assert!(outcome.broadcast);
    })
    .await;
}

#[tokio::test]
async fn broadcasting_auth_enforces_membership_permission_and_tenant_context() {
    let app = http_app(true);
    ensure_ready(&app).await;
    let account_a = AccountId::new();
    let account_b = AccountId::new();
    let member_user = UserId::new();
    let no_perm_user = UserId::new();
    let outsider = UserId::new();
    app.scope(async || {
        reset_rows().await.expect("reset rows");
        seed_tenant(account_a, member_user, "broadcast-a", "owner")
            .await
            .expect("seed account a");
        seed_user(no_perm_user, "noperm@example.test", "No Perm")
            .await
            .expect("seed no perm");
        seed_membership(account_a, no_perm_user, "member")
            .await
            .expect("membership no perm");
        seed_tenant(account_b, outsider, "broadcast-b", "owner")
            .await
            .expect("seed account b");
    })
    .await;

    let wire = format!("private-account.{account_a}.notifications");
    let body = json!({ "socket_id": "3.97", "channel_name": wire });
    let member = member_user.to_string();
    let no_perm = no_perm_user.to_string();
    let outsider_id = outsider.to_string();
    let account_a_str = account_a.to_string();
    let account_b_str = account_b.to_string();

    // Member with notifications.read and matching tenant -> 200 with auth signature.
    let response = app
        .post("/broadcasting/auth")
        .json(body.clone())
        .header("x-test-user-id", &member)
        .header("x-test-permissions", PERMISSION_READ)
        .header("x-test-account-id", &account_a_str)
        .header("x-test-tenant-account-id", &account_a_str)
        .await;
    assert_eq!(response.status().as_u16(), 200);
    let json = response.json();
    assert!(
        json["auth"].as_str().is_some_and(|value| !value.is_empty()),
        "expected auth signature: {json}"
    );

    // Member without notifications.read -> 403.
    app.post("/broadcasting/auth")
        .json(body.clone())
        .header("x-test-user-id", &no_perm)
        .header("x-test-permissions", "billing.read")
        .header("x-test-account-id", &account_a_str)
        .header("x-test-tenant-account-id", &account_a_str)
        .await
        .assert_forbidden();

    // Outsider (not a member) with permission -> 403.
    app.post("/broadcasting/auth")
        .json(body.clone())
        .header("x-test-user-id", &outsider_id)
        .header("x-test-permissions", PERMISSION_READ)
        .header("x-test-account-id", &account_a_str)
        .header("x-test-tenant-account-id", &account_a_str)
        .await
        .assert_forbidden();

    // Unauthenticated -> 403.
    app.post("/broadcasting/auth")
        .json(body.clone())
        .await
        .assert_forbidden();

    // Malformed account id and unregistered channel -> 403.
    app.post("/broadcasting/auth")
        .json(json!({ "socket_id": "3.97", "channel_name": "private-account.not-a-uuid.notifications" }))
        .header("x-test-user-id", &member)
        .header("x-test-permissions", PERMISSION_READ)
        .header("x-test-account-id", &account_a_str)
        .header("x-test-tenant-account-id", &account_a_str)
        .await
        .assert_forbidden();
    app.post("/broadcasting/auth")
        .json(json!({ "socket_id": "3.97", "channel_name": format!("private-account.{account_a}.other") }))
        .header("x-test-user-id", &member)
        .header("x-test-permissions", PERMISSION_READ)
        .header("x-test-account-id", &account_a_str)
        .header("x-test-tenant-account-id", &account_a_str)
        .await
        .assert_forbidden();

    // Mismatched TenantContext -> 403 even for a member with permission.
    app.post("/broadcasting/auth")
        .json(body.clone())
        .header("x-test-user-id", &member)
        .header("x-test-permissions", PERMISSION_READ)
        .header("x-test-account-id", &account_a_str)
        .header("x-test-tenant-account-id", &account_b_str)
        .await
        .assert_forbidden();

    // Without a bound authorizer, authorization fails closed even when active
    // account and tenant context both match the channel account.
    let fallback = http_app(false);
    fallback
        .post("/broadcasting/auth")
        .json(body.clone())
        .header("x-test-user-id", &member)
        .header("x-test-permissions", PERMISSION_READ)
        .header("x-test-account-id", &account_a_str)
        .header("x-test-tenant-account-id", &account_a_str)
        .await
        .assert_forbidden();
    fallback
        .post("/broadcasting/auth")
        .json(body.clone())
        .header("x-test-user-id", &member)
        .header("x-test-permissions", PERMISSION_READ)
        .header("x-test-account-id", &account_a_str)
        .await
        .assert_forbidden();
}

#[tokio::test]
async fn http_routes_enforce_rbac_and_inertia_redirects() {
    let app = http_app(false);
    ensure_ready(&app).await;
    let account = AccountId::new();
    let user = UserId::new();
    app.scope(async || {
        reset_rows().await.expect("reset rows");
        seed_tenant(account, user, "http", "owner")
            .await
            .expect("seed tenant");
    })
    .await;

    let user_str = user.to_string();
    let account_str = account.to_string();

    // Unauthenticated -> 401.
    app.get("/notifications").await.assert_unauthorized();
    app.get("/notifications/unread-count")
        .await
        .assert_unauthorized();
    app.post("/notifications/read-all")
        .json(json!({}))
        .await
        .assert_unauthorized();

    // Authenticated without permission -> 403.
    app.get("/notifications")
        .header("x-test-user-id", &user_str)
        .header("x-test-permissions", "billing.read")
        .header("x-test-account-id", &account_str)
        .header("x-test-tenant-account-id", &account_str)
        .await
        .assert_forbidden();

    // Missing tenant context -> 403.
    app.get("/notifications")
        .header("x-test-user-id", &user_str)
        .header("x-test-permissions", PERMISSION_READ)
        .await
        .assert_forbidden();

    // Reader can view index JSON, unread count, preferences; cannot manage.
    let index = app
        .get("/notifications")
        .header("x-inertia", "true")
        .header("x-test-user-id", &user_str)
        .header("x-test-permissions", PERMISSION_READ)
        .header("x-test-account-id", &account_str)
        .header("x-test-tenant-account-id", &account_str)
        .await;
    index.assert_ok();
    assert_eq!(index.json()["component"], "Notifications/Index");

    let unread = app
        .get("/notifications/unread-count")
        .header("x-test-user-id", &user_str)
        .header("x-test-permissions", PERMISSION_READ)
        .header("x-test-account-id", &account_str)
        .header("x-test-tenant-account-id", &account_str)
        .await;
    unread.assert_ok();
    assert_eq!(unread.json()["unreadCount"], 0);

    let prefs = app
        .get("/notifications/preferences")
        .header("x-inertia", "true")
        .header("x-test-user-id", &user_str)
        .header("x-test-permissions", PERMISSION_READ)
        .header("x-test-account-id", &account_str)
        .header("x-test-tenant-account-id", &account_str)
        .await;
    prefs.assert_ok();
    assert_eq!(prefs.json()["component"], "Notifications/Preferences");

    app.post("/notifications/read-all")
        .json(json!({}))
        .header("x-test-user-id", &user_str)
        .header("x-test-permissions", PERMISSION_READ)
        .header("x-test-account-id", &account_str)
        .header("x-test-tenant-account-id", &account_str)
        .await
        .assert_forbidden();
    app.put("/notifications/preferences")
        .json(json!({ "category": "system", "channel": "in_app", "enabled": false }))
        .header("x-test-user-id", &user_str)
        .header("x-test-permissions", PERMISSION_READ)
        .header("x-test-account-id", &account_str)
        .header("x-test-tenant-account-id", &account_str)
        .await
        .assert_forbidden();

    // Seed a notification for mark-read.
    let service = (*app.resolve::<NotificationsService>().await).clone();
    let notification_id = app
        .scope(async || {
            let _broadcasts = laravel::broadcast::fake();
            service
                .dispatch(notification_input(account, user, "system", "HTTP"))
                .await
                .expect("dispatch")
                .notification_id
                .expect("id")
        })
        .await;
    let notification_id_str = notification_id.to_string();

    // Manage permissions: Inertia 303 redirects and JSON responses.
    let mark = app
        .post(format!("/notifications/{notification_id_str}/read"))
        .json(json!({}))
        .header("x-inertia", "true")
        .header("x-test-user-id", &user_str)
        .header(
            "x-test-permissions",
            format!("{PERMISSION_READ},{PERMISSION_MANAGE}"),
        )
        .header("x-test-account-id", &account_str)
        .header("x-test-tenant-account-id", &account_str)
        .await;
    assert_eq!(mark.status().as_u16(), 303);
    assert_eq!(mark.header("location"), Some("/notifications"));

    let read_all = app
        .post("/notifications/read-all")
        .json(json!({}))
        .header("x-inertia", "true")
        .header("x-test-user-id", &user_str)
        .header(
            "x-test-permissions",
            format!("{PERMISSION_READ},{PERMISSION_MANAGE}"),
        )
        .header("x-test-account-id", &account_str)
        .header("x-test-tenant-account-id", &account_str)
        .await;
    assert_eq!(read_all.status().as_u16(), 303);
    assert_eq!(read_all.header("location"), Some("/notifications"));

    let update_prefs = app
        .put("/notifications/preferences")
        .json(json!({
            "preferences": [
                { "category": "system", "channel": "in_app", "enabled": false }
            ]
        }))
        .header("x-inertia", "true")
        .header("x-test-user-id", &user_str)
        .header(
            "x-test-permissions",
            format!("{PERMISSION_READ},{PERMISSION_MANAGE}"),
        )
        .header("x-test-account-id", &account_str)
        .header("x-test-tenant-account-id", &account_str)
        .await;
    assert_eq!(update_prefs.status().as_u16(), 303);
    assert_eq!(
        update_prefs.header("location"),
        Some("/notifications/preferences")
    );

    let patch_prefs = app
        .patch("/notifications/preferences")
        .json(json!({ "category": "system", "channel": "in_app", "enabled": true }))
        .header("x-test-user-id", &user_str)
        .header(
            "x-test-permissions",
            format!("{PERMISSION_READ},{PERMISSION_MANAGE}"),
        )
        .header("x-test-account-id", &account_str)
        .header("x-test-tenant-account-id", &account_str)
        .await;
    patch_prefs.assert_ok();

    app.post("/notifications/read-all")
        .json(json!({}))
        .header("x-test-user-id", &user_str)
        .header(
            "x-test-permissions",
            format!("{PERMISSION_READ},{PERMISSION_MANAGE}"),
        )
        .header("x-test-account-id", &account_str)
        .header("x-test-tenant-account-id", &account_str)
        .await
        .assert_ok();

    // Another user's notification id through the HTTP route -> 404.
    app.post(format!("/notifications/{}/read", Uuid::now_v7()))
        .json(json!({}))
        .header("x-test-user-id", &user_str)
        .header(
            "x-test-permissions",
            format!("{PERMISSION_READ},{PERMISSION_MANAGE}"),
        )
        .header("x-test-account-id", &account_str)
        .header("x-test-tenant-account-id", &account_str)
        .await
        .assert_not_found();

    // Malformed JSON body -> 400; whitespace-only body remains valid.
    app.post("/notifications/read-all")
        .header("content-type", "application/json")
        .body("{ not json")
        .header("x-test-user-id", &user_str)
        .header(
            "x-test-permissions",
            format!("{PERMISSION_READ},{PERMISSION_MANAGE}"),
        )
        .header("x-test-account-id", &account_str)
        .header("x-test-tenant-account-id", &account_str)
        .await
        .assert_bad_request();
    app.post("/notifications/read-all")
        .body("{ not json")
        .header("x-test-user-id", &user_str)
        .header(
            "x-test-permissions",
            format!("{PERMISSION_READ},{PERMISSION_MANAGE}"),
        )
        .header("x-test-account-id", &account_str)
        .header("x-test-tenant-account-id", &account_str)
        .await
        .assert_bad_request();
    app.post("/notifications/read-all")
        .body("   ")
        .header("x-test-user-id", &user_str)
        .header(
            "x-test-permissions",
            format!("{PERMISSION_READ},{PERMISSION_MANAGE}"),
        )
        .header("x-test-account-id", &account_str)
        .header("x-test-tenant-account-id", &account_str)
        .await
        .assert_ok();
}

#[tokio::test]
async fn http_routes_reject_tenant_context_without_matching_active_account() {
    let app = http_app(false);
    ensure_ready(&app).await;
    let account = AccountId::new();
    let user = UserId::new();
    app.scope(async || {
        reset_rows().await.expect("reset rows");
        seed_tenant(account, user, "active-account-guard", "owner")
            .await
            .expect("seed tenant");
    })
    .await;

    let user_str = user.to_string();
    let account_str = account.to_string();

    // TenantContext without an actor active account fails closed with 403.
    app.get("/notifications/unread-count")
        .header("x-test-user-id", &user_str)
        .header("x-test-permissions", PERMISSION_READ)
        .header("x-test-tenant-account-id", &account_str)
        .await
        .assert_forbidden();
    app.post("/notifications/read-all")
        .json(json!({}))
        .header("x-test-user-id", &user_str)
        .header("x-test-permissions", PERMISSION_READ)
        .header("x-test-tenant-account-id", &account_str)
        .await
        .assert_forbidden();

    // Matching active account and tenant context still succeeds.
    app.get("/notifications/unread-count")
        .header("x-test-user-id", &user_str)
        .header("x-test-permissions", PERMISSION_READ)
        .header("x-test-account-id", &account_str)
        .header("x-test-tenant-account-id", &account_str)
        .await
        .assert_ok();
}

#[tokio::test]
async fn privacy_hook_exports_anonymizes_and_deletes() {
    let app = plain_app();
    ensure_ready(&app).await;
    let account = AccountId::new();
    let user = UserId::new();
    let other_user = UserId::new();
    let other_account = AccountId::new();
    let tenant_b_user = UserId::new();
    app.scope(async || {
        reset_rows().await.expect("reset rows");
        seed_tenant(account, user, "privacy", "owner")
            .await
            .expect("seed tenant");
        seed_user(other_user, "other-privacy@example.test", "Other")
            .await
            .expect("seed other");
        seed_membership(account, other_user, "member")
            .await
            .expect("membership other");
        seed_tenant(other_account, tenant_b_user, "privacy-b", "owner")
            .await
            .expect("seed tenant b");
    })
    .await;

    let service = (*app.resolve::<NotificationsService>().await).clone();
    let hook = NotificationsPrivacyHook::new();
    let subject = PrivacySubject {
        user_id: user,
        account_id: Some(account),
    };
    let other_subject = PrivacySubject {
        user_id: other_user,
        account_id: Some(account),
    };
    let tenant_b_subject = PrivacySubject {
        user_id: tenant_b_user,
        account_id: Some(other_account),
    };

    app.scope(async || {
        let _broadcasts = laravel::broadcast::fake();
        let mut user_input = notification_input(account, user, "system", "Private");
        user_input.dedup_key = Some("pii-dedup-key".to_owned());
        service.dispatch(user_input).await.expect("dispatch user");
        let mut other_input = notification_input(account, other_user, "system", "Other");
        other_input.dedup_key = Some("other-dedup-key".to_owned());
        service.dispatch(other_input).await.expect("dispatch other");
        let mut tenant_b_input =
            notification_input(other_account, tenant_b_user, "system", "Tenant B");
        tenant_b_input.dedup_key = Some("tenant-b-dedup-key".to_owned());
        service
            .dispatch(tenant_b_input)
            .await
            .expect("dispatch tenant b");
        service
            .upsert_preference(
                account,
                user,
                UpsertPreferenceInput {
                    category: "system".to_owned(),
                    channel: CHANNEL_IN_APP.to_owned(),
                    enabled: false,
                },
            )
            .await
            .expect("pref user");
        service
            .upsert_preference(
                account,
                other_user,
                UpsertPreferenceInput {
                    category: "system".to_owned(),
                    channel: CHANNEL_IN_APP.to_owned(),
                    enabled: false,
                },
            )
            .await
            .expect("pref other");
        service
            .upsert_preference(
                other_account,
                tenant_b_user,
                UpsertPreferenceInput {
                    category: "system".to_owned(),
                    channel: CHANNEL_IN_APP.to_owned(),
                    enabled: false,
                },
            )
            .await
            .expect("pref tenant b");

        // Export.
        let bundle = hook.export(&subject).await.expect("export");
        assert_eq!(bundle.module_id, MODULE_ID);
        let notifications = bundle.records["notifications"]
            .as_array()
            .expect("notifications array");
        assert_eq!(notifications.len(), 1);
        assert_eq!(notifications[0]["title"], "Private");
        let prefs = bundle.records["preferences"]
            .as_array()
            .expect("preferences array");
        assert_eq!(prefs.len(), 1);
        let empty = hook
            .export(&PrivacySubject {
                user_id: user,
                account_id: None,
            })
            .await
            .expect("export no account");
        assert!(
            empty.records["notifications"]
                .as_array()
                .unwrap()
                .is_empty()
        );
        assert!(empty.records["preferences"].as_array().unwrap().is_empty());

        // Anonymize: scrub notifications, delete preferences, retain rows, leave other user.
        let report = hook.anonymize(&subject).await.expect("anonymize");
        assert_eq!(report.module_id, MODULE_ID);
        assert_eq!(report.records_affected, 2);
        assert!(report.retained_reason.is_none());
        let bundle = hook.export(&subject).await.expect("export after anonymize");
        let notifications = bundle.records["notifications"].as_array().unwrap();
        assert_eq!(notifications.len(), 1);
        assert_eq!(notifications[0]["title"], "[redacted]");
        assert_eq!(notifications[0]["body"], "");
        assert!(notifications[0]["action_url"].is_null());
        assert!(notifications[0]["dedup_key"].is_null());
        assert_eq!(notifications[0]["payload"], json!({}));
        assert!(bundle.records["preferences"].as_array().unwrap().is_empty());
        let other_bundle = hook.export(&other_subject).await.expect("other export");
        assert_eq!(
            other_bundle.records["notifications"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
        assert_eq!(
            other_bundle.records["notifications"].as_array().unwrap()[0]["title"],
            "Other"
        );
        assert_eq!(
            other_bundle.records["notifications"].as_array().unwrap()[0]["dedup_key"],
            "other-dedup-key"
        );
        assert_eq!(
            other_bundle.records["preferences"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
        let tenant_b_bundle = hook
            .export(&tenant_b_subject)
            .await
            .expect("tenant b export");
        let tenant_b_notifications = tenant_b_bundle.records["notifications"].as_array().unwrap();
        assert_eq!(tenant_b_notifications.len(), 1);
        assert_eq!(tenant_b_notifications[0]["title"], "Tenant B");
        assert_eq!(tenant_b_notifications[0]["dedup_key"], "tenant-b-dedup-key");
        assert_eq!(
            tenant_b_bundle.records["preferences"]
                .as_array()
                .unwrap()
                .len(),
            1
        );

        // Delete: removes notification rows; other user untouched.
        let deleted = hook.delete(&subject).await.expect("delete");
        assert_eq!(deleted.records_affected, 1);
        assert!(deleted.retained_reason.is_none());
        let bundle = hook.export(&subject).await.expect("export after delete");
        assert!(
            bundle.records["notifications"]
                .as_array()
                .unwrap()
                .is_empty()
        );
        assert!(bundle.records["preferences"].as_array().unwrap().is_empty());
        let other_bundle = hook
            .export(&other_subject)
            .await
            .expect("other after delete");
        assert_eq!(
            other_bundle.records["notifications"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
        let tenant_b_bundle = hook
            .export(&tenant_b_subject)
            .await
            .expect("tenant b after delete");
        assert_eq!(
            tenant_b_bundle.records["notifications"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
        assert_eq!(
            tenant_b_bundle.records["preferences"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
        let deleted_again = hook.delete(&subject).await.expect("delete again");
        assert_eq!(deleted_again.records_affected, 0);
    })
    .await;
}

// ---------------------------------------------------------------------------
// Live test-notification endpoint
// ---------------------------------------------------------------------------

/// Count the unread notification rows for `account_id` / `user_id`.
async fn unread_rows(account_id: AccountId, user_id: UserId) -> i64 {
    let admin = db::connection("admin").expect("admin connection");
    let account_uuid = account_id.as_uuid();
    let user_uuid = user_id.as_uuid();
    db::query!(
        admin,
        "SELECT count(*) FROM notifications
         WHERE account_id = {account_uuid}
           AND user_id = {user_uuid}
           AND read_at IS NULL"
    )
    .scalar::<i64>()
    .await
    .expect("unread count")
    .unwrap_or(0)
}

#[tokio::test]
async fn live_test_notification_creates_rows_and_reports_the_latest() {
    let app = http_app_in(Environment::Local, false);
    ensure_ready(&app).await;
    let account = AccountId::new();
    let user = UserId::new();
    app.scope(async || {
        reset_rows().await.expect("reset rows");
        seed_tenant(account, user, "live-test", "owner")
            .await
            .expect("seed tenant");
    })
    .await;

    let user_str = user.to_string();
    let account_str = account.to_string();

    // An empty inbox reports zero with no latest notification.
    let empty = app
        .get("/notifications/unread-count")
        .header("x-test-user-id", &user_str)
        .header("x-test-permissions", PERMISSION_READ)
        .header("x-test-account-id", &account_str)
        .header("x-test-tenant-account-id", &account_str)
        .await;
    empty.assert_ok();
    assert_eq!(empty.json()["unreadCount"], json!(0));
    assert!(empty.json()["latest"].is_null(), "latest starts null");

    // Unauthenticated -> 401.
    app.post("/notifications/test")
        .json(json!({}))
        .await
        .assert_unauthorized();

    // Neither `notifications.read` nor `notifications.manage` -> 403.
    app.post("/notifications/test")
        .json(json!({}))
        .header("x-test-user-id", &user_str)
        .header("x-test-permissions", "billing.read")
        .header("x-test-account-id", &account_str)
        .header("x-test-tenant-account-id", &account_str)
        .await
        .assert_forbidden();

    // Unknown kind -> 422.
    let invalid = app
        .post("/notifications/test")
        .json(json!({ "kind": "bogus" }))
        .header("x-test-user-id", &user_str)
        .header("x-test-permissions", PERMISSION_READ)
        .header("x-test-account-id", &account_str)
        .header("x-test-tenant-account-id", &account_str)
        .await;
    assert_eq!(invalid.status().as_u16(), 422);
    assert_eq!(
        invalid.json()["error"],
        json!("kind must be one of info, success, warning, error")
    );

    // JSON caller -> 201 with the persisted notification.
    let created = app
        .post("/notifications/test")
        .header("accept", "application/json")
        .json(json!({ "kind": "success", "title": "Live smoke" }))
        .header("x-test-user-id", &user_str)
        .header("x-test-permissions", PERMISSION_READ)
        .header("x-test-account-id", &account_str)
        .header("x-test-tenant-account-id", &account_str)
        .await;
    assert_eq!(created.status().as_u16(), 201);
    let payload = created.json();
    assert_eq!(payload["unreadCount"], json!(1));
    let notification = payload["notification"].clone();
    let first_id = notification["id"].as_str().expect("id").to_owned();
    assert_eq!(notification["category"], json!("system"));
    assert_eq!(notification["kind"], json!("success"));
    assert_eq!(notification["title"], json!("Live smoke"));
    assert_eq!(notification["actionUrl"], json!("/notifications"));
    assert_eq!(notification["payload"], json!({ "simulated": true }));

    app.scope(async || {
        assert_eq!(
            unread_rows(account, user).await,
            1,
            "exactly one unread row persisted"
        );
    })
    .await;

    let after = app
        .get("/notifications/unread-count")
        .header("x-test-user-id", &user_str)
        .header("x-test-permissions", PERMISSION_READ)
        .header("x-test-account-id", &account_str)
        .header("x-test-tenant-account-id", &account_str)
        .await;
    after.assert_ok();
    assert_eq!(after.json()["unreadCount"], json!(1));
    assert_eq!(after.json()["latest"]["id"], json!(first_id));

    // Inertia caller -> 303 back to the notifications page.
    let redirected = app
        .post("/notifications/test")
        .json(json!({}))
        .header("x-inertia", "true")
        .header("x-test-user-id", &user_str)
        .header("x-test-permissions", PERMISSION_MANAGE)
        .header("x-test-account-id", &account_str)
        .header("x-test-tenant-account-id", &account_str)
        .await;
    assert_eq!(redirected.status().as_u16(), 303);
    assert_eq!(redirected.header("location"), Some("/notifications"));

    app.scope(async || {
        assert_eq!(
            unread_rows(account, user).await,
            2,
            "the simulated notification persisted"
        );
    })
    .await;

    let latest = app
        .get("/notifications/unread-count")
        .header("x-test-user-id", &user_str)
        .header("x-test-permissions", PERMISSION_READ)
        .header("x-test-account-id", &account_str)
        .header("x-test-tenant-account-id", &account_str)
        .await;
    latest.assert_ok();
    assert_eq!(latest.json()["unreadCount"], json!(2));
    let latest_id = latest.json()["latest"]["id"]
        .as_str()
        .expect("latest id")
        .to_owned();
    assert_ne!(latest_id, first_id, "latest follows the newest row");
    assert_eq!(latest.json()["latest"]["kind"], json!("info"));
    assert_eq!(
        latest.json()["latest"]["title"],
        json!("Live notification test")
    );
}

#[tokio::test]
async fn live_test_notification_is_disabled_in_production() {
    let app = http_app_in(Environment::Production, false);
    ensure_ready(&app).await;
    let account = AccountId::new();
    let user = UserId::new();
    app.scope(async || {
        reset_rows().await.expect("reset rows");
        seed_tenant(account, user, "prod-live-test", "owner")
            .await
            .expect("seed tenant");
    })
    .await;

    let user_str = user.to_string();
    let account_str = account.to_string();

    // Fail closed before authentication: even a manage-holding JSON caller and
    // an Inertia caller are refused, and unauthenticated callers get 403 (not
    // 401) because the environment guard runs first.
    let json_caller = app
        .post("/notifications/test")
        .header("accept", "application/json")
        .json(json!({}))
        .header("x-test-user-id", &user_str)
        .header(
            "x-test-permissions",
            format!("{PERMISSION_READ},{PERMISSION_MANAGE}"),
        )
        .header("x-test-account-id", &account_str)
        .header("x-test-tenant-account-id", &account_str)
        .await;
    assert_eq!(json_caller.status().as_u16(), 403);
    assert_eq!(
        json_caller.json()["error"],
        json!("test notifications are disabled in production")
    );

    let inertia_caller = app
        .post("/notifications/test")
        .json(json!({}))
        .header("x-inertia", "true")
        .header("x-test-user-id", &user_str)
        .header("x-test-permissions", PERMISSION_MANAGE)
        .header("x-test-account-id", &account_str)
        .header("x-test-tenant-account-id", &account_str)
        .await;
    assert_eq!(inertia_caller.status().as_u16(), 403);

    app.post("/notifications/test")
        .json(json!({}))
        .await
        .assert_forbidden();

    app.scope(async || {
        assert_eq!(
            unread_rows(account, user).await,
            0,
            "production persists no rows"
        );
    })
    .await;
}
