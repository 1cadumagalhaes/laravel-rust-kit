//! Real PostgreSQL 17 integration suite for `kit-flags`.
//!
//! Requires PostgreSQL on `127.0.0.1:${KIT_PG_PORT:-55471}` with superuser
//! credentials `postgres:postgres`. The suite bootstraps database
//! `kit_flags_test`, dual roles `migrator_admin` / `app_user`, runs migrations
//! as `migrator_admin`, and executes all feature tests as `app_user`.

#![allow(clippy::too_many_lines)]

use std::future::Future;
use std::pin::Pin;

use kit_core::controls::{
    ControlError, ExperimentAssignment, ExperimentAssigner, ExperimentOutcome, ExperimentSubject,
    ReleaseGate, ReleaseScope,
};
use kit_core::provider::{KitCoreBootState, KitCoreServiceProvider};
use kit_core::registries::{ModuleRegistry, PermissionRegistry};
use kit_core::tenancy::{AccountId, ActorContext, UserId};
use kit_flags::bucketing::{
    canonical_subject, is_in_rollout, is_valid_slug, pick_weighted_variant,
    sha256_bucket_10_000, validate_slug,
};
use kit_flags::dto::{
    CreateExperimentInput, CreateFlagInput, ExperimentStatus, ExperimentVariant, FlagScopeType,
    UpdateExperimentInput, UpdateFlagInput, UpsertFlagRuleInput,
};
use kit_flags::{
    FLAGS_TYPE_FILES, FlagsConfig, FlagsError, FlagsService, FlagsServiceProvider, MODULE_ID,
    PERMISSION_MANAGE, PERMISSION_READ, export_flags_types, register_api_routes,
    register_api_routes_with_prefix,
};
use laravel::Application;
use laravel::config::Env;
use laravel::config::database::ConnectionConfig;
use laravel::db;
use laravel::foundation::ApplicationBuilder;
use laravel::http::{Middleware, Next, Request, Response, StatusCode};
use laravel::testing::{MakesConsoleRequests, MakesHttpRequests};
use serde_json::json;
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
        .unwrap_or_else(|| "55471".to_owned())
}

fn bootstrap_db_url() -> String {
    format!(
        "postgres://postgres:postgres@127.0.0.1:{}/postgres",
        pg_port()
    )
}

fn super_db_url() -> String {
    format!(
        "postgres://postgres:postgres@127.0.0.1:{}/kit_flags_test",
        pg_port()
    )
}

fn admin_db_url() -> String {
    format!(
        "postgres://migrator_admin:migrator_pass@127.0.0.1:{}/kit_flags_test",
        pg_port()
    )
}

fn app_db_url() -> String {
    format!(
        "postgres://app_user:app_pass@127.0.0.1:{}/kit_flags_test",
        pg_port()
    )
}

static READY: OnceCell<()> = OnceCell::const_new();

/// Test seam emulating production authentication by inserting [`ActorContext`].
struct TestActor;

impl Middleware for TestActor {
    async fn handle(&self, mut request: Request, next: Next) -> laravel::Result<Response> {
        if let Some(raw) = request.header("x-test-user-id")
            && let Ok(user_id) = Uuid::parse_str(raw.trim())
        {
            let mut actor = ActorContext::authenticated(
                UserId::from_uuid(user_id),
                "Test User",
                "test@example.test",
            );
            if let Some(account) = request.header("x-test-account-id")
                && let Ok(account_uuid) = Uuid::parse_str(account.trim())
            {
                actor.active_account_id = Some(AccountId::from_uuid(account_uuid));
            }
            if let Some(permissions) = request.header("x-test-permissions") {
                actor = actor.with_permissions(
                    permissions
                        .split(',')
                        .map(str::trim)
                        .filter(|permission| !permission.is_empty()),
                );
            }
            request.extensions_mut().insert(actor);
        }
        Ok(next.run(request).boxed().await)
    }
}

fn base_builder() -> ApplicationBuilder {
    builder_with_prefix(None)
}

fn builder_with_prefix(prefix: Option<&str>) -> ApplicationBuilder {
    let prefix = prefix.map(ToOwned::to_owned);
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
            config.database.add_connection(
                "superuser",
                ConnectionConfig::new(super_db_url()),
            );
            config.database.add_connection(
                "bootstrap",
                ConnectionConfig::new(bootstrap_db_url()),
            );
        })
        .with_middleware(|middleware, _| {
            middleware.append(TestActor);
        })
        .with_routing(move |routing, _| {
            routing.routes(move |routes| match prefix.as_deref() {
                Some(prefix) => register_api_routes_with_prefix(routes, prefix),
                None => register_api_routes(routes),
            });
        })
}

fn test_app() -> Application {
    base_builder()
        .with_providers(|providers| {
            providers.add(FlagsServiceProvider::new());
            providers.add(KitCoreServiceProvider);
        })
        .create()
}

fn test_app_with_prefix(prefix: &str) -> Application {
    builder_with_prefix(Some(prefix))
        .with_providers(|providers| {
            providers.add(FlagsServiceProvider::new());
            providers.add(KitCoreServiceProvider);
        })
        .create()
}

async fn prepare_database() -> laravel::Result<()> {
    let su = db::connection("bootstrap")?;

    let admin_exists = su
        .query("SELECT count(*) FROM pg_roles WHERE rolname = 'migrator_admin'")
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

    let app_exists = su
        .query("SELECT count(*) FROM pg_roles WHERE rolname = 'app_user'")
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

    su.query("DROP DATABASE IF EXISTS kit_flags_test WITH (FORCE)")
        .statement()
        .await?;
    su.query("CREATE DATABASE kit_flags_test")
        .statement()
        .await?;

    let superuser = db::connection("superuser")?;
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
                    .expect("prepare kit_flags_test database and roles");
            })
            .await;
            app.command("migrate --database admin --force")
                .await
                .assert_successful();
        })
        .await;
}

fn unique_key(prefix: &str) -> String {
    format!("{prefix}.{}", Uuid::now_v7().simple())
}

fn variants(spec: &[(&str, u32)]) -> Vec<ExperimentVariant> {
    spec.iter()
        .map(|(key, weight)| ExperimentVariant::new(*key, key.to_uppercase(), *weight))
        .collect()
}

fn user_id(seed: u128) -> UserId {
    UserId::from_uuid(Uuid::from_u128(seed))
}

fn account_id(seed: u128) -> AccountId {
    AccountId::from_uuid(Uuid::from_u128(seed))
}

// ---------------------------------------------------------------------------
// Test 1: provider registration, permissions, idempotent migrations
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_01_provider_registration_and_idempotent_migrations() {
    let app = test_app();
    ensure_ready(&app).await;

    // A second migration run must be idempotent.
    app.command("migrate --database admin --force")
        .await
        .assert_successful();

    app.scope(async || {
        let state = app.resolve::<KitCoreBootState>().await;
        assert_eq!(state.count(), 1, "KitCoreServiceProvider must boot once");

        let modules = app.resolve::<ModuleRegistry>().await;
        assert!(modules.contains(MODULE_ID));
        let module = modules
            .modules()
            .iter()
            .find(|module| module.id == MODULE_ID)
            .expect("flags module registered");
        assert!(module.depends_on.is_empty(), "{:?}", module.depends_on);

        let permissions = app.resolve::<PermissionRegistry>().await;
        let mut registered: Vec<String> = permissions
            .all()
            .iter()
            .filter(|permission| permission.module_id == MODULE_ID)
            .map(|permission| permission.key.clone())
            .collect();
        registered.sort();
        assert_eq!(registered, vec![PERMISSION_MANAGE, PERMISSION_READ]);

        let config = app.resolve::<FlagsConfig>().await;
        assert_eq!(config.route_prefix, "/api");

        let _service = app.resolve::<FlagsService>().await;

        let admin = db::connection("admin").expect("admin connection");
        let table_count = admin
            .query(
                "SELECT count(*) FROM information_schema.tables
                 WHERE table_schema = 'public'
                   AND table_name IN ('feature_flags', 'flag_rules', 'experiments', 'experiment_exposures', 'experiment_outcomes')",
            )
            .scalar::<i64>()
            .await
            .expect("table count")
            .unwrap_or(0);
        assert_eq!(table_count, 5);

        let ledger_count = admin
            .query("SELECT count(*) FROM migrations")
            .scalar::<i64>()
            .await
            .expect("migration ledger count")
            .unwrap_or(0);
        assert_eq!(ledger_count, 2, "rerun must not add duplicate migrations");
    })
    .await;
}

// ---------------------------------------------------------------------------
// Test 2: bucketing determinism, distributions, monotonicity, baseline
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_02_bucketing_distribution_monotonicity_and_baseline() {
    let buckets: Vec<u32> = (0..1000)
        .map(|index| {
            sha256_bucket_10_000(
                "flag_rollout",
                "salt-1",
                "my.flag",
                &format!("user:u-{index}"),
            )
        })
        .collect();
    assert!(buckets.iter().all(|bucket| *bucket < 10_000));
    for index in 0..100 {
        let subject = format!("user:repeat-{index}");
        let first = sha256_bucket_10_000("flag_rollout", "salt-1", "my.flag", &subject);
        for _ in 0..5 {
            assert_eq!(
                sha256_bucket_10_000("flag_rollout", "salt-1", "my.flag", &subject),
                first
            );
        }
    }
    assert_eq!(
        buckets
            .iter()
            .filter(|bucket| is_in_rollout(**bucket, 0))
            .count(),
        0
    );
    assert_eq!(
        buckets
            .iter()
            .filter(|bucket| is_in_rollout(**bucket, 100))
            .count(),
        1000
    );
    let at_50 = buckets
        .iter()
        .filter(|bucket| is_in_rollout(**bucket, 50))
        .count();
    assert!((430..=570).contains(&at_50), "50% count was {at_50}");
    for bucket in &buckets {
        if is_in_rollout(*bucket, 25) {
            assert!(is_in_rollout(*bucket, 50));
            assert!(is_in_rollout(*bucket, 75));
        }
        if is_in_rollout(*bucket, 50) {
            assert!(is_in_rollout(*bucket, 75));
        }
    }

    let app = test_app();
    ensure_ready(&app).await;
    app.scope(async || {
        let service = FlagsService::new();
        let key = unique_key("baseline");
        let created = service
            .create_flag(
                CreateFlagInput::new(&key, "Baseline flag")
                    .with_enabled(true)
                    .with_rollout_percentage(0),
            )
            .await
            .expect("create flag");
        assert!(created.enabled && created.rollout_percentage == 0);
        let subject = user_id(2001);
        assert!(
            !service
                .evaluate_for_context(&key, Some(subject), None)
                .await
                .expect("evaluate 0%")
        );

        service
            .update_flag(
                &key,
                UpdateFlagInput::new().with_rollout_percentage(100),
            )
            .await
            .expect("update 100%");
        assert!(
            service
                .evaluate_for_context(&key, Some(subject), None)
                .await
                .expect("evaluate 100%")
        );

        let missing = unique_key("missing");
        assert!(
            !service
                .evaluate_for_context(&missing, Some(subject), None)
                .await
                .expect("missing flag fails closed")
        );
        assert!(
            matches!(
                service.get_flag(&missing).await,
                Err(FlagsError::NotFound(_))
            ),
            "missing flag must be NotFound"
        );
    })
    .await;
}

// ---------------------------------------------------------------------------
// Test 3: override precedence, allowlist + denylist rules
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_03_override_precedence_allowlist_and_denylist() {
    let app = test_app();
    ensure_ready(&app).await;
    app.scope(async || {
        let service = FlagsService::new();
        let user = user_id(3001);
        let account = account_id(3101);
        let other_account = account_id(3102);

        // Allowlist: flag baseline off, global on, account off, user on.
        let flag_key = unique_key("allow");
        service
            .create_flag(CreateFlagInput::new(&flag_key, "Allowlist flag"))
            .await
            .expect("create allowlist flag");

        service
            .upsert_flag_rule(
                &flag_key,
                UpsertFlagRuleInput::new(FlagScopeType::Global, None, true),
            )
            .await
            .expect("global rule");
        assert!(
            service
                .evaluate_for_context(&flag_key, Some(user), Some(account))
                .await
                .expect("global allow")
        );

        service
            .upsert_flag_rule(
                &flag_key,
                UpsertFlagRuleInput::new(FlagScopeType::Account, Some(account.as_uuid()), false),
            )
            .await
            .expect("account deny rule");
        assert!(
            !service
                .evaluate_for_context(&flag_key, None, Some(account))
                .await
                .expect("account deny")
        );
        assert!(
            service
                .evaluate_for_context(&flag_key, None, Some(other_account))
                .await
                .expect("other account inherits global allow")
        );

        service
            .upsert_flag_rule(
                &flag_key,
                UpsertFlagRuleInput::new(FlagScopeType::User, Some(user.as_uuid()), true),
            )
            .await
            .expect("user allow rule");
        assert!(
            service
                .evaluate_for_context(&flag_key, Some(user), Some(account))
                .await
                .expect("user override beats account deny")
        );

        // Denylist: flag baseline on at 100%, global off, account on, user off.
        let deny_key = unique_key("deny");
        service
            .create_flag(
                CreateFlagInput::new(&deny_key, "Denylist flag")
                    .with_enabled(true)
                    .with_rollout_percentage(100),
            )
            .await
            .expect("create denylist flag");
        service
            .upsert_flag_rule(
                &deny_key,
                UpsertFlagRuleInput::new(FlagScopeType::Global, None, false),
            )
            .await
            .expect("global deny");
        assert!(
            !service
                .evaluate_for_context(&deny_key, Some(user), Some(account))
                .await
                .expect("global deny")
        );

        service
            .upsert_flag_rule(
                &deny_key,
                UpsertFlagRuleInput::new(FlagScopeType::Account, Some(account.as_uuid()), true),
            )
            .await
            .expect("account allow");
        assert!(
            service
                .evaluate_for_context(&deny_key, Some(user), Some(account))
                .await
                .expect("account allow beats global deny")
        );

        service
            .upsert_flag_rule(
                &deny_key,
                UpsertFlagRuleInput::new(FlagScopeType::User, Some(user.as_uuid()), false),
            )
            .await
            .expect("user deny");
        assert!(
            !service
                .evaluate_for_context(&deny_key, Some(user), Some(account))
                .await
                .expect("user deny beats account allow")
        );
        let other_user = user_id(3002);
        assert!(
            service
                .evaluate_for_context(&deny_key, Some(other_user), Some(account))
                .await
                .expect("other user inherits account allow")
        );

        // ReleaseGate trait precedence and fail-closed missing flag.
        assert!(
            !service
                .is_released(&deny_key, &ReleaseScope::User(user))
                .await
                .expect("ReleaseGate user deny")
        );
        assert!(
            service
                .is_released(&deny_key, &ReleaseScope::Account(account))
                .await
                .expect("ReleaseGate account allow")
        );
        assert!(
            !service
                .is_released(&deny_key, &ReleaseScope::Global)
                .await
                .expect("ReleaseGate global deny")
        );
        let missing = unique_key("gate-missing");
        assert!(
            !service
                .is_released(&missing, &ReleaseScope::Global)
                .await
                .expect("missing gate fails closed")
        );

        // Rule with rollout percentage is gated multiplicatively with enabled.
        let rollout_key = unique_key("rule-rollout");
        service
            .create_flag(CreateFlagInput::new(&rollout_key, "Rollout rule flag"))
            .await
            .expect("create rollout rule flag");
        service
            .upsert_flag_rule(
                &rollout_key,
                UpsertFlagRuleInput::new(FlagScopeType::Global, None, true)
                    .with_rollout_percentage(0),
            )
            .await
            .expect("zero rollout rule");
        assert!(
            !service
                .evaluate_for_context(&rollout_key, Some(user), None)
                .await
                .expect("0% rule denies")
        );
        service
            .upsert_flag_rule(
                &rollout_key,
                UpsertFlagRuleInput::new(FlagScopeType::Global, None, true)
                    .with_rollout_percentage(100),
            )
            .await
            .expect("100 rollout rule");
        assert!(
            service
                .evaluate_for_context(&rollout_key, Some(user), None)
                .await
                .expect("100% rule allows")
        );

        // Input validation for rules.
        assert!(matches!(
            service
                .upsert_flag_rule(
                    &rollout_key,
                    UpsertFlagRuleInput::new(FlagScopeType::Global, Some(account.as_uuid()), true)
                )
                .await,
            Err(FlagsError::InvalidInput(_))
        ));
        assert!(matches!(
            service
                .upsert_flag_rule(
                    &rollout_key,
                    UpsertFlagRuleInput::new(FlagScopeType::Account, None, true)
                )
                .await,
            Err(FlagsError::InvalidInput(_))
        ));
    })
    .await;
}

// ---------------------------------------------------------------------------
// Test 4: weighted assignment, sticky bucketing, traffic gate, statuses
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_04_assignment_sticky_bucketing_and_status_gating() {
    // Pure weighted distribution / overflow guard / validation.
    let distribution = variants(&[("control", 50), ("treatment", 50)]);
    let mut control = 0_usize;
    let mut treatment = 0_usize;
    for index in 0..1000 {
        let subject = format!("user:dist-{index}");
        match pick_weighted_variant(
            &distribution,
            "salt-dist",
            "exp.dist",
            &subject,
            100,
        )
        .as_deref()
        {
            Some("control") => control += 1,
            Some("treatment") => treatment += 1,
            other => panic!("unexpected variant {other:?}"),
        }
    }
    assert!((400..=600).contains(&control), "control={control}");
    assert_eq!(control + treatment, 1000);
    let heavy = variants(&[("a", u32::MAX), ("b", u32::MAX)]);
    assert!(
        pick_weighted_variant(&heavy, "salt", "exp.heavy", "user:1", 100).is_some(),
        "large weights must not overflow"
    );
    let heavy_repeat =
        pick_weighted_variant(&heavy, "salt", "exp.heavy", "user:1", 100);
    assert_eq!(
        heavy_repeat,
        pick_weighted_variant(&heavy, "salt", "exp.heavy", "user:1", 100)
    );
    assert!(is_valid_slug("a"));
    assert!(is_valid_slug("a.b_c-d9"));
    assert!(!is_valid_slug("1abc"));
    assert!(!is_valid_slug("ABC"));
    assert!(!is_valid_slug(""));
    assert!(!is_valid_slug(&"a".repeat(129)));
    assert!(validate_slug("ok.key", "key").is_ok());
    assert!(matches!(
        validate_slug("Bad Key", "key"),
        Err(FlagsError::InvalidKey(_))
    ));

    let app = test_app();
    ensure_ready(&app).await;
    app.scope(async || {
        let service = FlagsService::new();
        let experiment_key = unique_key("sticky");
        let subject = ExperimentSubject::User(user_id(4001));
        let subject_uuid = match &subject {
            ExperimentSubject::User(id) => *id,
            _ => unreachable!(),
        };

        service
            .create_experiment(
                CreateExperimentInput::new(
                    &experiment_key,
                    "Sticky experiment",
                    variants(&[("a", 50), ("b", 50)]),
                )
                .with_status(ExperimentStatus::Draft)
                .with_salt("sticky-salt"),
            )
            .await
            .expect("create experiment");
        assert!(
            service
                .assign(&experiment_key, &subject)
                .await
                .expect("draft assign")
                .is_none(),
            "draft experiment must not assign"
        );

        service
            .update_experiment(
                &experiment_key,
                UpdateExperimentInput::new().with_status(ExperimentStatus::Running),
            )
            .await
            .expect("start experiment");
        let experiment = service
            .get_experiment(&experiment_key)
            .await
            .expect("get running experiment");
        assert!(experiment.started_at.is_some());
        assert!(experiment.ended_at.is_none());

        let first = service
            .assign(&experiment_key, &subject)
            .await
            .expect("assign")
            .expect("running experiment assigns");
        assert!(first.variant == "a" || first.variant == "b");
        let repeated = service
            .assign(&experiment_key, &subject)
            .await
            .expect("assign again")
            .expect("assign");
        assert_eq!(first.variant, repeated.variant, "assignment must be deterministic");

        service
            .record_exposure(&first)
            .await
            .expect("record exposure");

        // Flip weights so the other variant gets 100% of new traffic.
        let flipped = if first.variant == "a" {
            variants(&[("a", 0), ("b", 100)])
        } else {
            variants(&[("a", 100), ("b", 0)])
        };
        let other_variant = if first.variant == "a" { "b" } else { "a" };
        service
            .update_experiment(
                &experiment_key,
                UpdateExperimentInput::new().with_variants(flipped),
            )
            .await
            .expect("flip weights");
        let sticky = service
            .assign(&experiment_key, &subject)
            .await
            .expect("assign sticky")
            .expect("sticky assignment");
        assert_eq!(
            sticky.variant, first.variant,
            "exposed subject must stay sticky to original variant"
        );

        // A fresh subject follows the new weights.
        let fresh_subject = ExperimentSubject::User(user_id(4002));
        let fresh = service
            .assign(&experiment_key, &fresh_subject)
            .await
            .expect("assign fresh")
            .expect("fresh assignment");
        assert_eq!(fresh.variant, other_variant);

        // Traffic gate at 0% blocks everyone; 100% restores assignment.
        service
            .update_experiment(
                &experiment_key,
                UpdateExperimentInput::new().with_traffic_percentage(0),
            )
            .await
            .expect("traffic 0");
        assert!(
            service
                .assign(&experiment_key, &ExperimentSubject::User(user_id(4003)))
                .await
                .expect("traffic 0 assign")
                .is_none()
        );
        service
            .update_experiment(
                &experiment_key,
                UpdateExperimentInput::new().with_traffic_percentage(100),
            )
            .await
            .expect("traffic 100");
        assert!(
            service
                .assign(&experiment_key, &ExperimentSubject::User(user_id(4004)))
                .await
                .expect("traffic 100 assign")
                .is_some()
        );

        // Paused and completed experiments return None.
        service
            .update_experiment(
                &experiment_key,
                UpdateExperimentInput::new().with_status(ExperimentStatus::Paused),
            )
            .await
            .expect("pause");
        assert!(
            service
                .assign(&experiment_key, &subject)
                .await
                .expect("paused assign")
                .is_none()
        );
        service
            .update_experiment(
                &experiment_key,
                UpdateExperimentInput::new().with_status(ExperimentStatus::Completed),
            )
            .await
            .expect("complete");
        let completed = service
            .get_experiment(&experiment_key)
            .await
            .expect("completed experiment");
        assert!(completed.ended_at.is_some());
        assert!(
            service
                .assign(&experiment_key, &subject)
                .await
                .expect("completed assign")
                .is_none()
        );

        // Blank anonymous subject rejected.
        assert!(
            service
                .assign(&experiment_key, &ExperimentSubject::Anonymous("   ".to_owned()))
                .await
                .is_err()
        );
        assert!(matches!(
            canonical_subject(&ExperimentSubject::Anonymous(String::new())),
            Err(FlagsError::InvalidInput(_))
        ));

        // Determinism of sticky initialization via explicit subject key handling.
        assert_eq!(
            canonical_subject(&ExperimentSubject::User(subject_uuid))
                .expect("canonical")
                .1,
            subject_uuid.to_string()
        );
    })
    .await;
}

// ---------------------------------------------------------------------------
// Test 5: idempotent exposures and outcomes
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_05_idempotent_exposures_and_outcomes() {
    let app = test_app();
    ensure_ready(&app).await;
    app.scope(async || {
        let service = FlagsService::new();
        let experiment_key = unique_key("idempotent");
        let subject = ExperimentSubject::User(user_id(5001));
        service
            .create_experiment(
                CreateExperimentInput::new(
                    &experiment_key,
                    "Idempotent experiment",
                    variants(&[("a", 50), ("b", 50)]),
                )
                .with_status(ExperimentStatus::Running)
                .with_salt("idem-salt"),
            )
            .await
            .expect("create experiment");
        let assignment = service
            .assign(&experiment_key, &subject)
            .await
            .expect("assign")
            .expect("assignment");

        for _ in 0..5 {
            service
                .record_exposure(&assignment)
                .await
                .expect("record exposure");
        }
        let results = service
            .experiment_results(&experiment_key)
            .await
            .expect("results");
        assert_eq!(results.total_unique_exposures, 1);
        assert_eq!(results.total_exposures, 5);
        let variant = results
            .variants
            .iter()
            .find(|variant| variant.variant_key == assignment.variant)
            .expect("variant results");
        assert_eq!(variant.unique_exposures, 1);
        assert_eq!(variant.total_exposures, 5);

        let outcome = ExperimentOutcome {
            experiment_key: experiment_key.clone(),
            variant: assignment.variant.clone(),
            subject: subject.clone(),
            outcome_key: "signup".to_owned(),
            value: Some(10.0),
        };
        assert!(
            service
                .record_outcome_idempotent(&outcome, Some("idem-1"))
                .await
                .expect("first outcome")
        );
        assert!(
            !service
                .record_outcome_idempotent(&outcome, Some("idem-1"))
                .await
                .expect("duplicate outcome skipped")
        );
        assert!(
            service
                .record_outcome_idempotent(&outcome, Some("idem-2"))
                .await
                .expect("distinct idempotency key inserts")
        );
        assert!(
            service
                .record_outcome_idempotent(&outcome, Some("   "))
                .await
                .expect("blank idempotency key treated as absent")
        );
        assert!(
            service
                .record_outcome_idempotent(&outcome, None)
                .await
                .expect("null idempotency key inserts repeatedly")
        );

        // Trait record_outcome permits repeated NULL-key conversions.
        service
            .record_outcome(&outcome)
            .await
            .expect("trait record outcome");
        let results = service
            .experiment_results(&experiment_key)
            .await
            .expect("results after outcomes");
        let variant = results
            .variants
            .iter()
            .find(|variant| variant.variant_key == assignment.variant)
            .expect("variant results");
        let metrics = variant
            .outcomes
            .iter()
            .find(|outcome| outcome.outcome_key == "signup")
            .expect("outcome metrics");
        assert_eq!(metrics.total_outcomes, 5);
        assert_eq!(metrics.unique_converted_subjects, 1);
        assert_eq!(metrics.sum_value, Some(50.0));
        assert_eq!(metrics.avg_value, Some(10.0));
        assert!((metrics.conversion_rate - 1.0).abs() < f64::EPSILON);

        // Non-finite values rejected.
        for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let bad_outcome = ExperimentOutcome {
                value: Some(bad),
                ..outcome.clone()
            };
            assert!(matches!(
                service.record_outcome_idempotent(&bad_outcome, None).await,
                Err(FlagsError::InvalidInput(_))
            ));
        }

        // Blank anonymous subject rejected for outcomes and exposures.
        let anonymous_outcome = ExperimentOutcome {
            experiment_key: experiment_key.clone(),
            variant: assignment.variant.clone(),
            subject: ExperimentSubject::Anonymous("  ".to_owned()),
            outcome_key: "signup".to_owned(),
            value: None,
        };
        assert!(matches!(
            service
                .record_outcome_idempotent(&anonymous_outcome, None)
                .await,
            Err(FlagsError::InvalidInput(_))
        ));
        let anonymous_assignment = kit_core::controls::ExperimentAssignment {
            experiment_key: experiment_key.clone(),
            variant: assignment.variant.clone(),
            subject: ExperimentSubject::Anonymous(String::new()),
        };
        assert!(matches!(
            service.record_exposure(&anonymous_assignment).await,
            Err(kit_core::controls::ControlError::Backend(_))
        ));

        // Unknown variant rejected.
        let bad_variant = ExperimentOutcome {
            variant: "does-not-exist".to_owned(),
            ..outcome.clone()
        };
        assert!(matches!(
            service.record_outcome_idempotent(&bad_variant, None).await,
            Err(FlagsError::InvalidInput(_))
        ));
    })
    .await;
}

// ---------------------------------------------------------------------------
// Test 6: aggregated experiment results
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_06_experiment_results_aggregation() {
    let app = test_app();
    ensure_ready(&app).await;
    app.scope(async || {
        let service = FlagsService::new();
        let experiment_key = unique_key("results");
        let experiment = service
            .create_experiment(
                CreateExperimentInput::new(
                    &experiment_key,
                    "Results experiment",
                    variants(&[("a", 50), ("b", 50), ("c", 0)]),
                )
                .with_status(ExperimentStatus::Running)
                .with_salt("results-salt"),
            )
            .await
            .expect("create experiment");
        assert_eq!(experiment.variants.len(), 3);
        assert_eq!(experiment.traffic_percentage, 100);

        let mut a_subjects = Vec::new();
        let mut b_subjects = Vec::new();
        for index in 0..20_000 {
            if a_subjects.len() >= 3 && !b_subjects.is_empty() {
                break;
            }
            let subject = ExperimentSubject::User(user_id(6001 + index));
            let assignment = service
                .assign(&experiment_key, &subject)
                .await
                .expect("assign")
                .expect("running assigns");
            match assignment.variant.as_str() {
                "a" if a_subjects.len() < 3 => a_subjects.push(assignment),
                "b" if b_subjects.is_empty() => b_subjects.push(assignment),
                _ => {}
            }
        }
        assert_eq!(a_subjects.len(), 3);
        assert_eq!(b_subjects.len(), 1);

        // a: 3 unique subjects, 4 total exposures; 2 converted with values 10 and 20.
        service
            .record_exposure(&a_subjects[0])
            .await
            .expect("exposure a1");
        service
            .record_exposure(&a_subjects[0])
            .await
            .expect("exposure a1 repeat");
        service
            .record_exposure(&a_subjects[1])
            .await
            .expect("exposure a2");
        service
            .record_exposure(&a_subjects[2])
            .await
            .expect("exposure a3");
        for (assignment, value, idem) in [
            (&a_subjects[0], 10.0, "a1-1"),
            (&a_subjects[1], 20.0, "a2-1"),
        ] {
            let outcome = ExperimentOutcome {
                experiment_key: experiment_key.clone(),
                variant: "a".to_owned(),
                subject: assignment.subject.clone(),
                outcome_key: "signup".to_owned(),
                value: Some(value),
            };
            assert!(
                service
                    .record_outcome_idempotent(&outcome, Some(idem))
                    .await
                    .expect("record a outcome")
            );
        }

        // b: 1 unique subject exposed; outcome with NULL value.
        service
            .record_exposure(&b_subjects[0])
            .await
            .expect("exposure b1");
        let b_outcome = ExperimentOutcome {
            experiment_key: experiment_key.clone(),
            variant: "b".to_owned(),
            subject: b_subjects[0].subject.clone(),
            outcome_key: "signup".to_owned(),
            value: None,
        };
        assert!(
            service
                .record_outcome_idempotent(&b_outcome, None)
                .await
                .expect("record b outcome")
        );

        // c: 0 weight variant with no exposures or outcomes.
        let results = service
            .experiment_results(&experiment_key)
            .await
            .expect("aggregate results");
        assert_eq!(results.experiment_key, experiment_key);
        assert_eq!(results.status, ExperimentStatus::Running);
        assert_eq!(results.total_unique_exposures, 4);
        assert_eq!(results.total_exposures, 5);
        assert_eq!(
            results
                .variants
                .iter()
                .map(|variant| variant.variant_key.as_str())
                .collect::<Vec<_>>(),
            vec!["a", "b", "c"]
        );

        let a = &results.variants[0];
        assert_eq!(a.label, "A");
        assert_eq!(a.weight, 50);
        assert_eq!(a.unique_exposures, 3);
        assert_eq!(a.total_exposures, 4);
        assert_eq!(a.outcomes.len(), 1);
        let a_signup = &a.outcomes[0];
        assert_eq!(a_signup.outcome_key, "signup");
        assert_eq!(a_signup.total_outcomes, 2);
        assert_eq!(a_signup.unique_converted_subjects, 2);
        assert_eq!(a_signup.sum_value, Some(30.0));
        assert_eq!(a_signup.avg_value, Some(15.0));
        assert!((a_signup.conversion_rate - (2.0 / 3.0)).abs() < 1e-12);

        let b = &results.variants[1];
        assert_eq!(b.unique_exposures, 1);
        assert_eq!(b.total_exposures, 1);
        let b_signup = &b.outcomes[0];
        assert_eq!(b_signup.total_outcomes, 1);
        assert_eq!(b_signup.unique_converted_subjects, 1);
        assert_eq!(b_signup.sum_value, None);
        assert_eq!(b_signup.avg_value, None);
        assert!((b_signup.conversion_rate - 1.0).abs() < f64::EPSILON);

        let c = &results.variants[2];
        assert_eq!(c.weight, 0);
        assert_eq!(c.unique_exposures, 0);
        assert_eq!(c.total_exposures, 0);
        assert!(c.outcomes.is_empty());

        // CRUD: requests for missing experiments/rules return NotFound.
        assert!(matches!(
            service.get_experiment(&unique_key("absent")).await,
            Err(FlagsError::NotFound(_))
        ));
        assert!(matches!(
            service.delete_experiment(&unique_key("absent")).await,
            Err(FlagsError::NotFound(_))
        ));
    })
    .await;
}

// ---------------------------------------------------------------------------
// Test 7: HTTP API roundtrip
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_07_http_api_roundtrip_and_permissions() {
    let app = test_app();
    ensure_ready(&app).await;
    let flag_key = unique_key("httpflag");
    let experiment_key = unique_key("httpexp");
    let caller = user_id(7001);
    let other = user_id(7002);

    app.scope(async || {
        let service = FlagsService::new();
        service
            .create_flag(
                CreateFlagInput::new(&flag_key, "HTTP flag")
                    .with_enabled(true)
                    .with_rollout_percentage(100),
            )
            .await
            .expect("create http flag");
        service
            .create_experiment(
                CreateExperimentInput::new(
                    &experiment_key,
                    "HTTP experiment",
                    variants(&[("control", 100)]),
                )
                .with_status(ExperimentStatus::Running)
                .with_salt("http-salt"),
            )
            .await
            .expect("create http experiment");
    })
    .await;

    // Anonymous evaluate -> 401.
    app.get(format!("/api/flags/evaluate/{flag_key}"))
        .await
        .assert_status(StatusCode::UNAUTHORIZED);

    // Authenticated evaluate -> 200 released true.
    let evaluate = app
        .get(format!("/api/flags/evaluate/{flag_key}"))
        .header("x-test-user-id", caller.to_string())
        .await;
    evaluate.assert_ok();
    assert_eq!(evaluate.json()["flagKey"], json!(flag_key));
    assert_eq!(evaluate.json()["released"], json!(true));

    // Missing flag evaluates false.
    let missing = app
        .get("/api/flags/evaluate/does-not-exist")
        .header("x-test-user-id", caller.to_string())
        .await;
    missing.assert_ok();
    assert_eq!(missing.json()["released"], json!(false));

    // Default assign uses caller's own user subject.
    let assign_default = app
        .post(format!("/api/experiments/{experiment_key}/assign"))
        .header("x-test-user-id", caller.to_string())
        .json(json!({}))
        .await;
    assign_default.assert_ok();
    let assignment = &assign_default.json()["assignment"];
    assert_eq!(assignment["experimentKey"], json!(experiment_key));
    assert_eq!(assignment["variant"], json!("control"));
    assert_eq!(assignment["subjectType"], json!("user"));
    assert_eq!(assignment["subjectKey"], json!(caller.to_string()));

    // Explicit other subject without flags.read -> 403.
    app.post(format!("/api/experiments/{experiment_key}/assign"))
        .header("x-test-user-id", caller.to_string())
        .json(json!({ "subjectType": "user", "subjectKey": other.to_string() }))
        .await
        .assert_status(StatusCode::FORBIDDEN);

    // Explicit other subject with flags.read -> 200.
    let assign_other = app
        .post(format!("/api/experiments/{experiment_key}/assign"))
        .header("x-test-user-id", caller.to_string())
        .header("x-test-permissions", PERMISSION_READ)
        .json(json!({ "subjectType": "user", "subjectKey": other.to_string() }))
        .await;
    assign_other.assert_ok();
    assert_eq!(
        assign_other.json()["assignment"]["subjectKey"],
        json!(other.to_string())
    );

    // Self-report exposure derives the variant server-side -> 200.
    let exposure = app
        .post(format!("/api/experiments/{experiment_key}/exposures"))
        .header("x-test-user-id", caller.to_string())
        .json(json!({}))
        .await;
    exposure.assert_ok();
    assert_eq!(exposure.json()["ok"], json!(true));

    // Exposure targeting another subject without flags.manage -> 403.
    app.post(format!("/api/experiments/{experiment_key}/exposures"))
        .header("x-test-user-id", caller.to_string())
        .json(json!({
            "variant": "control",
            "subjectType": "anonymous",
            "subjectKey": "anon-1"
        }))
        .await
        .assert_status(StatusCode::FORBIDDEN);

    // Exposure for anonymous subject with flags.manage -> 200.
    let exposure_anon = app
        .post(format!("/api/experiments/{experiment_key}/exposures"))
        .header("x-test-user-id", caller.to_string())
        .header("x-test-permissions", PERMISSION_MANAGE)
        .json(json!({
            "variant": "control",
            "subjectType": "anonymous",
            "subjectKey": "anon-1"
        }))
        .await;
    exposure_anon.assert_ok();

    // Outcome for own subject derives the variant from the sticky exposure ->
    // true then false.
    let outcome_body = json!({
        "outcomeKey": "signup",
        "value": 2.5,
        "idempotencyKey": "http-outcome-1"
    });
    let outcome_first = app
        .post(format!("/api/experiments/{experiment_key}/outcomes"))
        .header("x-test-user-id", caller.to_string())
        .json(outcome_body.clone())
        .await;
    outcome_first.assert_ok();
    assert_eq!(outcome_first.json()["recorded"], json!(true));
    let outcome_second = app
        .post(format!("/api/experiments/{experiment_key}/outcomes"))
        .header("x-test-user-id", caller.to_string())
        .json(outcome_body)
        .await;
    outcome_second.assert_ok();
    assert_eq!(outcome_second.json()["recorded"], json!(false));

    // Outcome targeting another subject without flags.manage -> 403.
    app.post(format!("/api/experiments/{experiment_key}/outcomes"))
        .header("x-test-user-id", caller.to_string())
        .json(json!({
            "variant": "control",
            "outcomeKey": "signup",
            "value": 1.0,
            "subjectType": "anonymous",
            "subjectKey": "anon-2"
        }))
        .await
        .assert_status(StatusCode::FORBIDDEN);
}

// ---------------------------------------------------------------------------
// Test 8: database privileges (PUBLIC revoked, app_user DML only)
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_08_database_privileges() {
    let app = test_app();
    ensure_ready(&app).await;
    app.scope(async || {
        let app_conn = db::connection("app").expect("app connection");
        let current_user = app_conn
            .query("SELECT current_user::text")
            .scalar::<String>()
            .await
            .expect("current_user")
            .unwrap_or_default();
        assert_eq!(current_user, "app_user");

        let public_grants = app_conn
            .query(
                "SELECT count(*) FROM information_schema.role_table_grants
                 WHERE table_schema = 'public'
                   AND grantee = 'PUBLIC'
                   AND table_name IN ('feature_flags', 'flag_rules', 'experiments', 'experiment_exposures', 'experiment_outcomes')",
            )
            .scalar::<i64>()
            .await
            .expect("public grant count")
            .unwrap_or(-1);
        assert_eq!(public_grants, 0, "PUBLIC must have no table grants");

        let app_grants = app_conn
            .query(
                "SELECT count(*) FROM information_schema.role_table_grants
                 WHERE table_schema = 'public'
                   AND grantee = 'app_user'
                   AND table_name IN ('feature_flags', 'flag_rules', 'experiments', 'experiment_exposures', 'experiment_outcomes')
                   AND privilege_type IN ('SELECT', 'INSERT', 'UPDATE', 'DELETE')",
            )
            .scalar::<i64>()
            .await
            .expect("app_user DML grant count")
            .unwrap_or(0);
        assert_eq!(app_grants, 20, "app_user must hold DML on all five tables");

        assert!(
            app_conn
                .query("CREATE TABLE flags_ddl_must_fail (id integer)")
                .statement()
                .await
                .is_err(),
            "app_user must not have DDL privileges"
        );
        assert!(
            app_conn
                .query("TRUNCATE feature_flags")
                .statement()
                .await
                .is_err(),
            "app_user must not have TRUNCATE privilege"
        );
    })
    .await;
}

// ---------------------------------------------------------------------------
// Test 9: deterministic ts-rs export, zero bigint, core coexistence
// ---------------------------------------------------------------------------

#[test]
fn test_09_type_export_determinism_and_coexistence() {
    let first = TempDir::new().expect("temp dir");
    let second = TempDir::new().expect("temp dir");
    let written_first = export_flags_types(first.path()).expect("first export");
    let written_second = export_flags_types(second.path()).expect("second export");
    assert_eq!(written_first, written_second);
    assert_eq!(written_first.len(), FLAGS_TYPE_FILES.len() + 1);
    assert!(written_first.iter().any(|file| file == "flags.ts"));
    assert!(!written_first.iter().any(|file| file == "index.ts"));

    for file in &written_first {
        let path = first.path().join(file);
        let second_path = second.path().join(file);
        let content = std::fs::read_to_string(&path).expect("read exported ts");
        let content_second = std::fs::read_to_string(second_path).expect("read second ts");
        assert_eq!(content, content_second, "export not deterministic for {file}");
        assert!(!content.contains("bigint"), "bigint leaked into {file}");
    }
    let barrel = std::fs::read_to_string(first.path().join("flags.ts")).expect("barrel");
    assert!(barrel.starts_with("// @generated by kit-flags — DO NOT EDIT MANUALLY.\n"));
    assert!(!barrel.contains(".ts'"));

    let core = kit_core::exports::export_core_types(first.path()).expect("core export");
    assert!(first.path().join("index.ts").exists());
    assert!(first.path().join("flags.ts").exists());
    for file in core {
        assert!(first.path().join(&file).exists(), "missing core file {file}");
    }
    for file in &written_first {
        assert!(first.path().join(file).exists(), "missing flags file {file}");
    }
}

// ---------------------------------------------------------------------------
// Test 10: HTTP permission, body parsing, and value regressions
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_10_http_permission_body_and_value_regressions() {
    let app = test_app();
    ensure_ready(&app).await;
    let experiment_key = unique_key("httpreg");
    let caller = user_id(10001);
    let account = account_id(10101);

    app.scope(async || {
        FlagsService::new()
            .create_experiment(
                CreateExperimentInput::new(
                    &experiment_key,
                    "HTTP regression",
                    variants(&[("control", 100)]),
                )
                .with_status(ExperimentStatus::Running)
                .with_salt("http-reg"),
            )
            .await
            .expect("create experiment");
    })
    .await;

    // Unprivileged explicit variant on exposures -> 403.
    app.post(format!("/api/experiments/{experiment_key}/exposures"))
        .header("x-test-user-id", caller.to_string())
        .json(json!({ "variant": "control" }))
        .await
        .assert_status(StatusCode::FORBIDDEN);

    // Unprivileged explicit variant on outcomes -> 403.
    app.post(format!("/api/experiments/{experiment_key}/outcomes"))
        .header("x-test-user-id", caller.to_string())
        .json(json!({ "variant": "control", "outcomeKey": "signup" }))
        .await
        .assert_status(StatusCode::FORBIDDEN);

    // Unprivileged Account subject writes -> 403 even for the active account.
    app.post(format!("/api/experiments/{experiment_key}/exposures"))
        .header("x-test-user-id", caller.to_string())
        .header("x-test-account-id", account.to_string())
        .json(json!({
            "subjectType": "account",
            "subjectKey": account.to_string()
        }))
        .await
        .assert_status(StatusCode::FORBIDDEN);
    app.post(format!("/api/experiments/{experiment_key}/outcomes"))
        .header("x-test-user-id", caller.to_string())
        .header("x-test-account-id", account.to_string())
        .json(json!({
            "subjectType": "account",
            "subjectKey": account.to_string(),
            "outcomeKey": "signup"
        }))
        .await
        .assert_status(StatusCode::FORBIDDEN);

    // Unprivileged self-report exposure then outcome derives variant server-side.
    let exposure = app
        .post(format!("/api/experiments/{experiment_key}/exposures"))
        .header("x-test-user-id", caller.to_string())
        .json(json!({}))
        .await;
    exposure.assert_ok();
    let outcome = app
        .post(format!("/api/experiments/{experiment_key}/outcomes"))
        .header("x-test-user-id", caller.to_string())
        .json(json!({
            "outcomeKey": "signup",
            "value": 2.0,
            "idempotencyKey": "self-1"
        }))
        .await;
    outcome.assert_ok();
    assert_eq!(outcome.json()["recorded"], json!(true));

    // Outcome before any exposure -> 409.
    app.post(format!("/api/experiments/{experiment_key}/outcomes"))
        .header("x-test-user-id", user_id(10002).to_string())
        .json(json!({ "outcomeKey": "signup" }))
        .await
        .assert_status(StatusCode::CONFLICT);

    // Malformed JSON and non-object bodies -> 400.
    for body in ["{oops", "[1,2]"] {
        app.post(format!("/api/experiments/{experiment_key}/assign"))
            .header("x-test-user-id", caller.to_string())
            .header("content-type", "application/json")
            .body(body)
            .await
            .assert_status(StatusCode::BAD_REQUEST);
    }

    // An absent or whitespace-only body is treated as an empty object.
    app.post(format!("/api/experiments/{experiment_key}/assign"))
        .header("x-test-user-id", caller.to_string())
        .body("   ")
        .await
        .assert_ok();
    app.post(format!("/api/experiments/{experiment_key}/assign"))
        .header("x-test-user-id", caller.to_string())
        .await
        .assert_ok();

    // Wrong recognized field types -> 400.
    for (path, body) in [
        (
            format!("/api/experiments/{experiment_key}/outcomes"),
            json!({ "outcomeKey": "signup", "idempotencyKey": 123 }),
        ),
        (
            format!("/api/experiments/{experiment_key}/outcomes"),
            json!({ "outcomeKey": "signup", "value": "bad" }),
        ),
        (
            format!("/api/experiments/{experiment_key}/outcomes"),
            json!({ "outcomeKey": "signup", "variant": 7 }),
        ),
        (
            format!("/api/experiments/{experiment_key}/exposures"),
            json!({ "subjectType": 123, "subjectKey": "x" }),
        ),
    ] {
        app.post(path)
            .header("x-test-user-id", caller.to_string())
            .json(body)
            .await
            .assert_status(StatusCode::BAD_REQUEST);
    }

    // Out-of-range and overflowing values -> 400.
    app.post(format!("/api/experiments/{experiment_key}/outcomes"))
        .header("x-test-user-id", caller.to_string())
        .json(json!({ "outcomeKey": "signup", "value": 1e16 }))
        .await
        .assert_status(StatusCode::BAD_REQUEST);
    app.post(format!("/api/experiments/{experiment_key}/outcomes"))
        .header("x-test-user-id", caller.to_string())
        .header("content-type", "application/json")
        .body(r#"{"outcomeKey":"signup","value":1e400}"#)
        .await
        .assert_status(StatusCode::BAD_REQUEST);

    // Custom route prefix normalizes leading slash and strips trailing slash.
    let custom = test_app_with_prefix("v3/");
    ensure_ready(&custom).await;
    let prefix_flag = unique_key("prefixflag");
    custom
        .scope(async || {
            FlagsService::new()
                .create_flag(
                    CreateFlagInput::new(&prefix_flag, "Prefix flag")
                        .with_enabled(true)
                        .with_rollout_percentage(100),
                )
                .await
                .expect("create prefix flag");
        })
        .await;
    let prefixed = custom
        .get(format!("/v3/flags/evaluate/{prefix_flag}"))
        .header("x-test-user-id", caller.to_string())
        .await;
    prefixed.assert_ok();
    assert_eq!(prefixed.json()["released"], json!(true));
    custom
        .get(format!("/api/flags/evaluate/{prefix_flag}"))
        .header("x-test-user-id", caller.to_string())
        .await
        .assert_status(StatusCode::NOT_FOUND);
}

// ---------------------------------------------------------------------------
// Test 11: lifecycle invariants, validation, CRUD, and error redaction
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_11_lifecycle_removal_and_validation_regressions() {
    let app = test_app();
    ensure_ready(&app).await;
    app.scope(async || {
        let service = FlagsService::new();
        let experiment_key = unique_key("lifecycle");
        let subject = ExperimentSubject::User(user_id(11001));
        service
            .create_experiment(
                CreateExperimentInput::new(
                    &experiment_key,
                    "Lifecycle experiment",
                    variants(&[("a", 50), ("b", 50)]),
                )
                .with_status(ExperimentStatus::Running)
                .with_salt("life-salt"),
            )
            .await
            .expect("create lifecycle experiment");
        let assignment = service
            .assign(&experiment_key, &subject)
            .await
            .expect("assign")
            .expect("assignment");
        let other_variant = if assignment.variant == "a" { "b" } else { "a" };

        // Mismatched variant exposure -> Conflict.
        let mismatched = ExperimentAssignment {
            experiment_key: experiment_key.clone(),
            variant: other_variant.to_owned(),
            subject: subject.clone(),
        };
        match service.record_exposure(&mismatched).await {
            Err(ControlError::Backend(message)) => {
                assert!(message.contains("deterministic"), "{message}");
            }
            other => panic!("expected backend conflict, got {other:?}"),
        }

        // Draft experiment rejects exposures and outcomes.
        let draft_key = unique_key("draftreg");
        let draft_subject = ExperimentSubject::User(user_id(11002));
        service
            .create_experiment(
                CreateExperimentInput::new(
                    &draft_key,
                    "Draft regression",
                    variants(&[("control", 100)]),
                )
                .with_status(ExperimentStatus::Draft)
                .with_salt("draft-salt"),
            )
            .await
            .expect("create draft experiment");
        let draft_assignment = ExperimentAssignment {
            experiment_key: draft_key.clone(),
            variant: "control".to_owned(),
            subject: draft_subject.clone(),
        };
        assert!(matches!(
            service.record_exposure(&draft_assignment).await,
            Err(ControlError::Backend(_))
        ));
        let draft_outcome = ExperimentOutcome {
            experiment_key: draft_key.clone(),
            variant: "control".to_owned(),
            subject: draft_subject,
            outcome_key: "signup".to_owned(),
            value: Some(1.0),
        };
        assert!(matches!(
            service.record_outcome_idempotent(&draft_outcome, None).await,
            Err(FlagsError::Conflict(_))
        ));

        // Record a real exposure; removing its variant must conflict.
        service.record_exposure(&assignment).await.expect("exposure");
        assert_eq!(
            service
                .exposed_variant(&experiment_key, &subject)
                .await
                .expect("exposed variant"),
            Some(assignment.variant.clone())
        );
        let try_remove = || {
            if assignment.variant == "a" {
                variants(&[("b", 100)])
            } else {
                variants(&[("a", 100)])
            }
        };
        assert!(matches!(
            service
                .update_experiment(
                    &experiment_key,
                    UpdateExperimentInput::new().with_variants(try_remove()),
                )
                .await,
            Err(FlagsError::Conflict(_))
        ));
        let results = service
            .experiment_results(&experiment_key)
            .await
            .expect("results");
        assert_eq!(
            results.total_unique_exposures,
            results
                .variants
                .iter()
                .map(|variant| variant.unique_exposures)
                .sum::<i64>()
        );
        assert_eq!(
            results.total_exposures,
            results
                .variants
                .iter()
                .map(|variant| variant.total_exposures)
                .sum::<i64>()
        );

        // Unexposed subject outcome -> Conflict.
        let unexposed_outcome = ExperimentOutcome {
            experiment_key: experiment_key.clone(),
            variant: assignment.variant.clone(),
            subject: ExperimentSubject::User(user_id(11099)),
            outcome_key: "signup".to_owned(),
            value: Some(1.0),
        };
        assert!(matches!(
            service
                .record_outcome_idempotent(&unexposed_outcome, None)
                .await,
            Err(FlagsError::Conflict(_))
        ));

        // Recorded outcome also blocks variant removal; conversion rate <= 1.0.
        let outcome = ExperimentOutcome {
            experiment_key: experiment_key.clone(),
            variant: assignment.variant.clone(),
            subject: subject.clone(),
            outcome_key: "signup".to_owned(),
            value: Some(10.0),
        };
        assert!(
            service
                .record_outcome_idempotent(&outcome, Some("life-out-1"))
                .await
                .expect("outcome")
        );
        assert!(
            service
                .record_outcome_idempotent(&outcome, None)
                .await
                .expect("repeat outcome")
        );
        assert!(matches!(
            service
                .update_experiment(
                    &experiment_key,
                    UpdateExperimentInput::new().with_variants(try_remove()),
                )
                .await,
            Err(FlagsError::Conflict(_))
        ));
        let results = service
            .experiment_results(&experiment_key)
            .await
            .expect("results after outcome");
        let variant_results = results
            .variants
            .iter()
            .find(|variant| variant.variant_key == assignment.variant)
            .expect("variant results");
        let metrics = variant_results
            .outcomes
            .iter()
            .find(|metrics| metrics.outcome_key == "signup")
            .expect("signup metrics");
        assert!((0.0..=1.0).contains(&metrics.conversion_rate));
        assert!((metrics.conversion_rate - 1.0).abs() < f64::EPSILON);

        // -0.0 normalizes to 0.0; bounds and non-finite values are rejected.
        let zero_outcome = ExperimentOutcome {
            outcome_key: "zero".to_owned(),
            value: Some(-0.0),
            ..outcome.clone()
        };
        assert!(
            service
                .record_outcome_idempotent(&zero_outcome, Some("zero-1"))
                .await
                .expect("zero outcome")
        );
        let app_conn = db::connection("app").expect("app connection");
        let stored = app_conn
            .query(
                "SELECT value::text FROM experiment_outcomes WHERE idempotency_key = 'zero-1'",
            )
            .scalar::<String>()
            .await
            .expect("stored value");
        assert_eq!(stored.as_deref(), Some("0"));
        for bad in [1e16, -1e16, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let bad_outcome = ExperimentOutcome {
                outcome_key: "bad".to_owned(),
                value: Some(bad),
                ..outcome.clone()
            };
            assert!(matches!(
                service.record_outcome_idempotent(&bad_outcome, None).await,
                Err(FlagsError::InvalidInput(_))
            ));
        }
        let max_outcome = ExperimentOutcome {
            outcome_key: "max".to_owned(),
            value: Some(1e15),
            ..outcome.clone()
        };
        assert!(
            service
                .record_outcome_idempotent(&max_outcome, Some("max-1"))
                .await
                .expect("max outcome")
        );
        for statement in [
            "UPDATE experiment_outcomes SET value = 'NaN'::double precision WHERE idempotency_key = 'zero-1'",
            "UPDATE experiment_outcomes SET value = 'Infinity'::double precision WHERE idempotency_key = 'zero-1'",
            "UPDATE experiment_outcomes SET value = '-Infinity'::double precision WHERE idempotency_key = 'zero-1'",
        ] {
            let error = app_conn
                .query(statement)
                .statement()
                .await
                .expect_err("non-finite double must be rejected by CHECK");
            assert!(
                db::is_check_violation(&error),
                "expected CHECK violation, got {error:?}"
            );
        }

        // Paused experiment rejects exposures.
        let paused_key = unique_key("pausedreg");
        service
            .create_experiment(
                CreateExperimentInput::new(
                    &paused_key,
                    "Paused regression",
                    variants(&[("control", 100)]),
                )
                .with_status(ExperimentStatus::Running)
                .with_salt("paused-salt"),
            )
            .await
            .expect("create paused experiment");
        let paused_subject = ExperimentSubject::User(user_id(11003));
        let paused_assignment = service
            .assign(&paused_key, &paused_subject)
            .await
            .expect("assign paused")
            .expect("paused assignment");
        service
            .update_experiment(
                &paused_key,
                UpdateExperimentInput::new().with_status(ExperimentStatus::Paused),
            )
            .await
            .expect("pause");
        assert!(matches!(
            service.record_exposure(&paused_assignment).await,
            Err(ControlError::Backend(_))
        ));

        // Completed experiments preserve ended_at on unrelated patches and
        // clearing ended_at when resumed.
        let patch_key = unique_key("patchreg");
        service
            .create_experiment(
                CreateExperimentInput::new(
                    &patch_key,
                    "Patch regression",
                    variants(&[("control", 100)]),
                )
                .with_status(ExperimentStatus::Running)
                .with_salt("patch-salt"),
            )
            .await
            .expect("create patch experiment");
        let started = service.get_experiment(&patch_key).await.expect("started");
        service
            .update_experiment(
                &patch_key,
                UpdateExperimentInput::new().with_status(ExperimentStatus::Completed),
            )
            .await
            .expect("complete");
        let completed = service
            .get_experiment(&patch_key)
            .await
            .expect("completed");
        assert!(completed.ended_at.is_some());
        let patched = service
            .update_experiment(
                &patch_key,
                UpdateExperimentInput::new().with_name("Renamed"),
            )
            .await
            .expect("patch completed");
        assert_eq!(patched.ended_at, completed.ended_at);
        assert_eq!(patched.started_at, completed.started_at);
        assert_eq!(patched.status, ExperimentStatus::Completed);
        let resumed = service
            .update_experiment(
                &patch_key,
                UpdateExperimentInput::new().with_status(ExperimentStatus::Running),
            )
            .await
            .expect("resume");
        assert!(resumed.ended_at.is_none());
        assert_eq!(resumed.started_at, started.started_at);

        // Blank salt rejected; blank description clears to NULL.
        let flag_key = unique_key("patchflag");
        service
            .create_flag(
                CreateFlagInput::new(&flag_key, "Desc flag")
                    .with_description("keep me")
                    .with_salt("orig-salt"),
            )
            .await
            .expect("create patch flag");
        let cleared = service
            .update_flag(&flag_key, UpdateFlagInput::new().with_description("   "))
            .await
            .expect("clear description");
        assert!(cleared.description.is_none());
        assert!(matches!(
            service
                .update_flag(&flag_key, UpdateFlagInput::new().with_salt("   "))
                .await,
            Err(FlagsError::InvalidInput(_))
        ));
        assert!(matches!(
            service
                .update_experiment(
                    &patch_key,
                    UpdateExperimentInput::new().with_salt("")
                )
                .await,
            Err(FlagsError::InvalidInput(_))
        ));
        service
            .update_experiment(
                &patch_key,
                UpdateExperimentInput::new().with_description("temp desc"),
            )
            .await
            .expect("set description");
        let cleared_experiment = service
            .update_experiment(
                &patch_key,
                UpdateExperimentInput::new().with_description("  "),
            )
            .await
            .expect("clear experiment description");
        assert!(cleared_experiment.description.is_none());

        // Delete flag/rule, duplicates, and redaction.
        let delete_key = unique_key("deleteflag");
        service
            .create_flag(CreateFlagInput::new(&delete_key, "Delete flag"))
            .await
            .expect("create delete flag");
        assert!(matches!(
            service
                .create_flag(CreateFlagInput::new(&delete_key, "Dup flag"))
                .await,
            Err(FlagsError::Conflict(_))
        ));
        let rule = service
            .upsert_flag_rule(
                &delete_key,
                UpsertFlagRuleInput::new(FlagScopeType::Global, None, true),
            )
            .await
            .expect("upsert rule");
        service
            .delete_flag_rule(&delete_key, rule.id)
            .await
            .expect("delete rule");
        assert!(matches!(
            service.delete_flag_rule(&delete_key, rule.id).await,
            Err(FlagsError::NotFound(_))
        ));
        service
            .delete_flag(&delete_key)
            .await
            .expect("delete flag");
        assert!(matches!(
            service.delete_flag(&delete_key).await,
            Err(FlagsError::NotFound(_))
        ));
        assert!(matches!(
            service.delete_flag_rule(&delete_key, rule.id).await,
            Err(FlagsError::NotFound(_))
        ));
        let duplicate_experiment = unique_key("dupexp");
        service
            .create_experiment(CreateExperimentInput::new(
                &duplicate_experiment,
                "Dup exp",
                variants(&[("a", 100)]),
            ))
            .await
            .expect("create dup exp");
        assert!(matches!(
            service
                .create_experiment(CreateExperimentInput::new(
                    &duplicate_experiment,
                    "Dup exp 2",
                    variants(&[("a", 100)]),
                ))
                .await,
            Err(FlagsError::Conflict(_))
        ));

        // Anonymous subject and variant label validation.
        for bad in ["bad".to_owned() + "\0key", "a".repeat(257)] {
            assert!(matches!(
                canonical_subject(&ExperimentSubject::Anonymous(bad)),
                Err(FlagsError::InvalidInput(_))
            ));
        }
        let blank_label_key = unique_key("blanklabel");
        assert!(matches!(
            service
                .create_experiment(CreateExperimentInput::new(
                    &blank_label_key,
                    "Blank label",
                    vec![ExperimentVariant::new("a", "   ", 100)],
                ))
                .await,
            Err(FlagsError::InvalidInput(_))
        ));

        // Error conversions never leak database details.
        let db_error = FlagsError::Database("pg secret detail".to_owned());
        assert_eq!(db_error.public_message(), "internal flags error");
        let control = db_error.clone().into_control_error();
        assert_eq!(
            control,
            kit_core::controls::ControlError::Backend("internal flags error".to_owned())
        );
        assert!(!format!("{control:?}").contains("pg secret detail"));
        let laravel_error = db_error.into_laravel();
        assert_eq!(laravel_error.status(), StatusCode::INTERNAL_SERVER_ERROR);
        assert!(!format!("{laravel_error:?}").contains("pg secret detail"));
    })
    .await;
}

// ---------------------------------------------------------------------------
// Test 12: concurrent exposures and idempotent outcomes
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_12_concurrent_exposures_and_outcomes() {
    let app = test_app();
    ensure_ready(&app).await;
    app.scope(async || {
        let service = FlagsService::new();
        let experiment_key = unique_key("race");
        let subject = ExperimentSubject::User(user_id(12001));
        service
            .create_experiment(
                CreateExperimentInput::new(
                    &experiment_key,
                    "Race experiment",
                    variants(&[("control", 100)]),
                )
                .with_status(ExperimentStatus::Running)
                .with_salt("race-salt"),
            )
            .await
            .expect("create race experiment");
        let assignment = service
            .assign(&experiment_key, &subject)
            .await
            .expect("assign")
            .expect("assignment");

        let first = assignment.clone();
        let second = assignment.clone();
        let (left, right) = tokio::join!(
            service.record_exposure(&first),
            service.record_exposure(&second)
        );
        left.expect("concurrent exposure 1");
        right.expect("concurrent exposure 2");
        let results = service
            .experiment_results(&experiment_key)
            .await
            .expect("results after exposures");
        assert_eq!(results.total_unique_exposures, 1);
        assert_eq!(results.total_exposures, 2);

        let outcome = ExperimentOutcome {
            experiment_key: experiment_key.clone(),
            variant: assignment.variant.clone(),
            subject: subject.clone(),
            outcome_key: "signup".to_owned(),
            value: Some(1.0),
        };
        let first = outcome.clone();
        let second = outcome.clone();
        let (left, right) = tokio::join!(
            service.record_outcome_idempotent(&first, Some("race-outcome-1")),
            service.record_outcome_idempotent(&second, Some("race-outcome-1"))
        );
        let left = left.expect("concurrent outcome 1");
        let right = right.expect("concurrent outcome 2");
        assert_ne!(left, right, "exactly one concurrent outcome inserts");
        let results = service
            .experiment_results(&experiment_key)
            .await
            .expect("results after outcomes");
        let metrics = results
            .variants
            .iter()
            .flat_map(|variant| variant.outcomes.iter())
            .find(|metrics| metrics.outcome_key == "signup")
            .expect("signup metrics");
        assert_eq!(metrics.total_outcomes, 1);
        assert!((0.0..=1.0).contains(&metrics.conversion_rate));
    })
    .await;
}
