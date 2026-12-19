//! Phase 0 P0-D Slice 1A integration suite against real PostgreSQL 17 on
//! `127.0.0.1:55435` using `laravel-rust 0.4.0`.
//!
//! Run with:
//! `cargo test -- --nocapture --test-threads=1`
//!
//! Requires the temporary container:
//! `docker run -d --name p0d-postgres-55435 -e POSTGRES_PASSWORD=postgres -e POSTGRES_DB=laravel_rls_test -p 127.0.0.1:55435:5432 postgres:17-alpine`

use std::collections::BTreeSet;
use std::time::Duration;

use futures_util::future::join_all;
use laravel::Application;
use laravel::broadcast::ChannelKind;
use laravel::config::database::ConnectionConfig;
use laravel::config::Env;
use laravel::config::broadcasting::Reverb;
use laravel::crypt::{Cipher, Encrypter};
use laravel::db;
use laravel::http::{Middleware, Next, Request, Response};
use laravel::testing::MakesHttpRequests;
use serde_json::{Value, json};
use tenancy_rls::broadcast::{
    account_channels, account_notifications_channel, account_notifications_channel_name,
};
use tenancy_rls::cache::{
    tenant_cache_forget, tenant_cache_get, tenant_cache_key, tenant_cache_put,
};
use tenancy_rls::db::{membership_role, with_tenant_tx};
use tenancy_rls::domain::{
    AccountMode, DomainError, Project, ProjectSnapshot, accept_invitation, create_invitation,
    create_organization, create_project, list_projects, signup,
};
use tenancy_rls::http::{RequireTenant, tenant_projects_handler};
use tenancy_rls::jobs::{TenantAuditJob, clear_job_observations, job_observations};
use tenancy_rls::tenant::AuthenticatedUser;
use uuid::Uuid;

const APP_DB_URL: &str = "postgres://app_user:app_pass@127.0.0.1:55435/laravel_rls_test";
const ADMIN_DB_URL: &str = "postgres://migrator_admin:migrator_pass@127.0.0.1:55435/laravel_rls_test";
const SUPER_DB_URL: &str = "postgres://postgres:postgres@127.0.0.1:55435/laravel_rls_test";
const MIGRATION: &str = include_str!("../migrations/0001_unified_accounts.sql");

/// Test seam emulating the real authentication layer: production auth inserts
/// [`AuthenticatedUser`] into request extensions after verifying credentials.
/// The tenant middleware itself never reads this header or trusts x-account-id.
struct TestAuthenticate;

impl Middleware for TestAuthenticate {
    async fn handle(&self, mut request: Request, next: Next) -> laravel::Result<Response> {
        if let Some(raw) = request.header("x-test-user-id") {
            if let Ok(user_id) = Uuid::parse_str(raw.trim()) {
                request.extensions_mut().insert(AuthenticatedUser { user_id });
            }
        }

        Ok(next.run(request).await)
    }
}

fn test_app(app_max_connections: u32) -> Application {
    Application::configure()
        .replace_env(Env::default())
        .with_config(move |config, _| {
            config.app.key = Some(Encrypter::generate_key(Cipher::Aes256Cbc));
            config.cache.default = "memory".into();
            config.queue.default = "sync".into();
            config.database.default = "app".into();
            config.database.add_connection(
                "app",
                ConnectionConfig::new(APP_DB_URL).max_connections(app_max_connections),
            );
            config
                .database
                .add_connection("admin", ConnectionConfig::new(ADMIN_DB_URL));
            config
                .database
                .add_connection("superuser", ConnectionConfig::new(SUPER_DB_URL));
            config.broadcasting.default = "reverb".into();
            config
                .broadcasting
                .add_connection("reverb", Reverb::new("app", "key", "secret"));
        })
        .with_routing(|routing, _| {
            routing.routes(|routes| {
                routes
                    .get("/api/tenant-projects", tenant_projects_handler)
                    .middleware((TestAuthenticate, RequireTenant));
                routes
                    .post("/broadcasting/auth", account_channels())
                    .middleware(TestAuthenticate);
            });
        })
        .create()
}

async fn prepare_database() -> laravel::Result<()> {
    let su = db::connection("superuser")?;

    let admin_exists = su
        .query("SELECT count(*) FROM pg_roles WHERE rolname = 'migrator_admin'")
        .scalar::<i64>()
        .await?
        .unwrap_or(0);
    if admin_exists == 0 {
        su.query(
            "CREATE ROLE migrator_admin LOGIN PASSWORD 'migrator_pass' NOSUPERUSER BYPASSRLS",
        )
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
    // Ensure app_user has no role membership escalation path.
    su.query("REVOKE migrator_admin FROM app_user")
        .statement()
        .await?;

    su.query("DROP SCHEMA IF EXISTS public CASCADE")
        .statement()
        .await?;
    su.query("CREATE SCHEMA public AUTHORIZATION migrator_admin")
        .statement()
        .await?;

    // Migrations run as migrator_admin (table owner with BYPASSRLS).
    let admin = db::connection("admin")?;
    for raw in MIGRATION.split("\n-- @statement\n") {
        let cleaned = raw
            .lines()
            .filter(|line| !line.trim_start().starts_with("--"))
            .collect::<Vec<_>>()
            .join("\n");
        let statement = cleaned.trim().trim_end_matches(';').trim_end();
        if statement.is_empty() {
            continue;
        }
        admin
            .query(db::AssertSqlSafe(statement.to_owned()))
            .statement()
            .await?;
    }

    Ok(())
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
        .await?
        .unwrap_or(0))
}

async fn app_scalar_string(sql: &'static str) -> laravel::Result<Option<String>> {
    db::default_connection()?.query(sql).scalar::<String>().await
}

async fn app_pid() -> laravel::Result<i32> {
    Ok(db::default_connection()?
        .query("SELECT pg_backend_pid()")
        .scalar::<i32>()
        .await?
        .unwrap_or(0))
}

async fn admin_project_name(project_id: Uuid) -> laravel::Result<Option<String>> {
    let admin = db::connection("admin")?;
    db::query!(
        admin,
        "SELECT name FROM projects WHERE id = {project_id}"
    )
    .scalar::<String>()
    .await
}

async fn admin_project_names(account_id: Uuid) -> laravel::Result<Vec<String>> {
    let admin = db::connection("admin")?;
    db::query!(
        admin,
        "SELECT name FROM projects WHERE account_id = {account_id} ORDER BY name"
    )
    .select_as::<NameRow>()
    .await
    .map(|rows| rows.into_iter().map(|row| row.name).collect())
}

#[derive(db::FromRow)]
struct NameRow {
    name: String,
}

#[derive(db::FromRow)]
struct RlsMetaRow {
    relname: String,
    tableowner: String,
    relrowsecurity: bool,
    relforcerowsecurity: bool,
}

#[derive(db::FromRow)]
struct IdRow {
    id: Uuid,
}

async fn project_ids_for_tenant(account_id: Uuid) -> laravel::Result<Vec<Uuid>> {
    with_tenant_tx(account_id, async move |tx| {
        db::query!(tx, "SELECT id FROM projects ORDER BY id")
            .select_as::<IdRow>()
            .await
            .map(|rows| rows.into_iter().map(|row| row.id).collect())
    })
    .await
}

async fn project_ids_and_pid_for_tenant(account_id: Uuid) -> laravel::Result<(i32, Vec<Uuid>)> {
    with_tenant_tx(account_id, async move |tx| {
        let pid = db::query!(tx, "SELECT pg_backend_pid()")
            .scalar::<i32>()
            .await?
            .unwrap_or(0);
        let rows = db::query!(tx, "SELECT id FROM projects ORDER BY id")
            .select_as::<IdRow>()
            .await?;
        Ok((pid, rows.into_iter().map(|row| row.id).collect()))
    })
    .await
}

fn sorted(mut ids: Vec<Uuid>) -> Vec<Uuid> {
    ids.sort();
    ids
}

#[tokio::test]
async fn test_01_uuidv7_schema_and_account_modes() {
    let app = test_app(2);
    app.scope(async || -> laravel::Result<()> {
        prepare_database().await?;

        // UUIDv7 time ordering in Rust and through PostgreSQL ORDER BY id.
        let first = Uuid::now_v7();
        tokio::time::sleep(Duration::from_millis(3)).await;
        let second = Uuid::now_v7();
        assert_eq!(first.get_version_num(), 7);
        assert_eq!(second.get_version_num(), 7);
        assert!(first < second, "UUIDv7 must sort by time: {first} !< {second}");

        // PersonalOnly: personal account on signup; organizations + invitations rejected.
        let alice = signup(AccountMode::PersonalOnly, "alice@example.com", "Alice").await?;
        let alice_id = alice.user_id;
        let a = alice.personal_account_id.expect("personal account");
        assert!(alice.personal_membership_id.is_some());
        assert_eq!(
            membership_role(a, alice_id).await?.as_deref(),
            Some("owner")
        );
        assert_eq!(
            create_organization(AccountMode::PersonalOnly, alice_id, "Acme", "acme")
                .await
                .unwrap_err(),
            DomainError::OrganizationsNotAllowed {
                mode: AccountMode::PersonalOnly
            }
        );
        assert_eq!(
            create_invitation(
                AccountMode::PersonalOnly,
                a,
                alice_id,
                "x@example.com",
                "member",
                "tok"
            )
            .await
            .unwrap_err(),
            DomainError::InvitationsNotAllowed {
                mode: AccountMode::PersonalOnly
            }
        );
        assert_eq!(
            accept_invitation(AccountMode::PersonalOnly, a, alice_id, "tok")
                .await
                .unwrap_err(),
            DomainError::InvitationsNotAllowed {
                mode: AccountMode::PersonalOnly
            }
        );

        // Partial unique index uq_accounts_one_personal_per_user.
        let dup_id = Uuid::now_v7();
        let dup_slug = format!("dup-{dup_id}");
        let dup_err = match db::query!(
            "INSERT INTO accounts (id, kind, name, slug, owner_user_id)
             VALUES ({dup_id}, 'personal', 'Duplicate', {dup_slug}, {alice_id})"
        )
        .insert()
        .await
        {
            Ok(_) => panic!("second personal account for the same user must fail"),
            Err(error) => error,
        };
        assert_eq!(sqlstate(&dup_err).as_deref(), Some("23505"));
        assert_eq!(
            constraint(&dup_err).as_deref(),
            Some("uq_accounts_one_personal_per_user")
        );
        assert!(
            dup_err
                .downcast_ref::<db::DatabaseError>()
                .is_some_and(db::DatabaseError::is_unique_violation)
        );

        // accounts.kind CHECK constraint rejects unknown kinds.
        let bad_id = Uuid::now_v7();
        let bad_slug = format!("bad-{bad_id}");
        let check_err = match db::query!(
            "INSERT INTO accounts (id, kind, name, slug, owner_user_id)
             VALUES ({bad_id}, 'team', 'Bad Kind', {bad_slug}, {alice_id})"
        )
        .insert()
        .await
        {
            Ok(_) => panic!("invalid accounts.kind must fail"),
            Err(error) => error,
        };
        assert_eq!(sqlstate(&check_err).as_deref(), Some("23514"));

        // OrganizationsOnly: no personal account; org creation, invitations, memberships.
        let bob = signup(AccountMode::OrganizationsOnly, "bob@example.com", "Bob").await?;
        let charlie = signup(
            AccountMode::OrganizationsOnly,
            "charlie@example.com",
            "Charlie",
        )
        .await?;
        let wrong = signup(AccountMode::OrganizationsOnly, "wrong@example.com", "Wrong").await?;
        assert!(bob.personal_account_id.is_none());
        let org_id = create_organization(
            AccountMode::OrganizationsOnly,
            bob.user_id,
            "Acme Org",
            "acme-org",
        )
        .await?;
        assert_eq!(
            membership_role(org_id, bob.user_id).await?.as_deref(),
            Some("owner")
        );
        assert_eq!(membership_role(org_id, charlie.user_id).await?, None);
        create_invitation(
            AccountMode::OrganizationsOnly,
            org_id,
            bob.user_id,
            "charlie@example.com",
            "member",
            "hash-invite-1",
        )
        .await?;
        // A second invitation with the same token hash in the same account is rejected by the
        // `UNIQUE (account_id, token_hash)` constraint.
        let dup_invitation_id = Uuid::now_v7();
        let dup_invitation_err = match with_tenant_tx(org_id, async move |tx| {
            db::query!(
                tx,
                "INSERT INTO account_invitations
                    (id, account_id, email, role, token_hash, expires_at)
                 VALUES
                    ({dup_invitation_id}, {org_id}, 'dup@example.com', 'member', 'hash-invite-1', now() + interval '7 days')"
            )
            .insert()
            .await
            .map(|_| ())
        })
        .await
        {
            Ok(()) => panic!("duplicate (account_id, token_hash) must be rejected"),
            Err(error) => error,
        };
        assert_eq!(sqlstate(&dup_invitation_err).as_deref(), Some("23505"));
        assert_eq!(
            accept_invitation(
                AccountMode::OrganizationsOnly,
                org_id,
                wrong.user_id,
                "hash-invite-1"
            )
            .await
            .unwrap_err(),
            DomainError::InvitationEmailMismatch
        );
        let membership_id = accept_invitation(
            AccountMode::OrganizationsOnly,
            org_id,
            charlie.user_id,
            "hash-invite-1",
        )
        .await?;
        assert!(!membership_id.is_nil());
        assert_eq!(
            membership_role(org_id, charlie.user_id).await?.as_deref(),
            Some("member")
        );
        assert_eq!(
            accept_invitation(
                AccountMode::OrganizationsOnly,
                org_id,
                charlie.user_id,
                "hash-invite-1"
            )
            .await
            .unwrap_err(),
            DomainError::InvitationInvalid
        );
        let charlie_org = create_organization(
            AccountMode::OrganizationsOnly,
            charlie.user_id,
            "Charlie Org",
            "charlie-org",
        )
        .await?;
        assert_eq!(
            membership_role(charlie_org, charlie.user_id)
                .await?
                .as_deref(),
            Some("owner")
        );
        assert_eq!(
            create_invitation(
                AccountMode::OrganizationsOnly,
                charlie_org,
                bob.user_id,
                "someone@example.com",
                "member",
                "hash-forbidden"
            )
            .await
            .unwrap_err(),
            DomainError::Forbidden
        );

        // Both: personal account + organizations + invitations + active tenant switch.
        let dave = signup(AccountMode::Both, "dave@example.com", "Dave").await?;
        let eve = signup(AccountMode::Both, "eve@example.com", "Eve").await?;
        let dave_personal = dave.personal_account_id.expect("personal account");
        assert!(eve.personal_account_id.is_some());
        let dave_org = create_organization(AccountMode::Both, dave.user_id, "Dave Org", "dave-org").await?;
        create_invitation(
            AccountMode::Both,
            dave_org,
            dave.user_id,
            "eve@example.com",
            "admin",
            "hash-both",
        )
        .await?;
        accept_invitation(AccountMode::Both, dave_org, eve.user_id, "hash-both").await?;
        assert_eq!(
            membership_role(dave_org, eve.user_id).await?.as_deref(),
            Some("admin")
        );
        assert_eq!(
            membership_role(dave_personal, dave.user_id)
                .await?
                .as_deref(),
            Some("owner")
        );

        let p_personal_1 = create_project(dave_personal, "Personal 1").await?;
        tokio::time::sleep(Duration::from_millis(3)).await;
        let p_personal_2 = create_project(dave_personal, "Personal 2").await?;
        tokio::time::sleep(Duration::from_millis(3)).await;
        let p_org_1 = create_project(dave_org, "Org 1").await?;
        assert!(p_personal_1 < p_personal_2 && p_personal_2 < p_org_1);

        let personal_projects = list_projects(dave_personal).await?;
        let org_projects = list_projects(dave_org).await?;
        assert_eq!(
            personal_projects.iter().map(|p| p.id).collect::<Vec<_>>(),
            vec![p_personal_1, p_personal_2]
        );
        assert_eq!(
            org_projects.iter().map(|p| p.id).collect::<Vec<_>>(),
            vec![p_org_1]
        );
        assert!(
            personal_projects
                .iter()
                .all(|p| p.account_id == dave_personal)
        );
        assert!(org_projects.iter().all(|p| p.account_id == dave_org));

        let ordered_rows = with_tenant_tx(dave_personal, async move |tx| {
            db::query!(tx, "SELECT id FROM projects ORDER BY id")
                .select_as::<IdRow>()
                .await
        })
        .await?;
        let ordered_ids: Vec<Uuid> = ordered_rows.into_iter().map(|row| row.id).collect();
        assert_eq!(ordered_ids, vec![p_personal_1, p_personal_2]);

        let admin = db::connection("admin")?;
        let pg_type = db::query!(
            admin,
            "SELECT pg_typeof(id)::text FROM projects WHERE id = {p_personal_1}"
        )
        .scalar::<String>()
        .await?;
        let stored_text = db::query!(
            admin,
            "SELECT id::text FROM projects WHERE id = {p_personal_1}"
        )
        .scalar::<String>()
        .await?;
        assert_eq!(pg_type.as_deref(), Some("uuid"));
        assert_eq!(stored_text.as_deref(), Some(p_personal_1.to_string().as_str()));
        let decoded = db::query!(admin, "SELECT id FROM projects WHERE id = {p_personal_1}")
            .scalar::<Uuid>()
            .await?;
        assert_eq!(decoded, Some(p_personal_1));

        println!(
            "PROOF uuidv7: rust_ordered={first} < {second}={}; version={}; pg_order_by_matches=true; pg_type={pg_type:?}; direct_uuid_bind_decode=true",
            first < second,
            first.get_version_num()
        );
        println!(
            "PROOF account_modes: personal_only=ok organizations_only=ok both=ok; one_personal_unique_constraint={:?}; check_constraint_sqlstate={:?}",
            constraint(&dup_err),
            sqlstate(&check_err)
        );

        Ok(())
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn test_02_http_tenant_middleware_and_active_tenant_switch() {
    let app = test_app(2);
    struct HttpSetup {
        alice_id: Uuid,
        bob_id: Uuid,
        account_a: Uuid,
        account_b: Uuid,
        alice_org: Uuid,
        project_a1: Uuid,
        project_a2: Uuid,
        project_b: Uuid,
        project_org: Uuid,
    }

    let setup = app
        .scope(async || -> laravel::Result<HttpSetup> {
            prepare_database().await?;
            let alice = signup(AccountMode::Both, "alice-http@example.com", "Alice").await?;
            let bob = signup(AccountMode::Both, "bob-http@example.com", "Bob").await?;
            let account_a = alice.personal_account_id.expect("alice personal");
            let account_b = bob.personal_account_id.expect("bob personal");
            let alice_org = create_organization(
                AccountMode::Both,
                alice.user_id,
                "Alice Org",
                "alice-http-org",
            )
            .await?;
            let project_a1 = create_project(account_a, "A project 1").await?;
            let project_a2 = create_project(account_a, "A project 2").await?;
            let project_b = create_project(account_b, "B project").await?;
            let project_org = create_project(alice_org, "Org project").await?;
            Ok(HttpSetup {
                alice_id: alice.user_id,
                bob_id: bob.user_id,
                account_a,
                account_b,
                alice_org,
                project_a1,
                project_a2,
                project_b,
                project_org,
            })
        })
        .await
        .unwrap();

    let response = app
        .get("/api/tenant-projects")
        .header("x-test-user-id", setup.alice_id.to_string())
        .header("x-account-id", setup.account_a.to_string())
        .await;
    response.assert_ok();
    let body = response.json();
    assert_eq!(body["tenant"]["account_id"], json!(setup.account_a.to_string()));
    assert_eq!(body["tenant"]["role"], json!("owner"));
    assert_eq!(
        body["account_id_context"],
        json!(setup.account_a.to_string())
    );
    assert_eq!(
        body["tenant_context"]["account_id"],
        json!(setup.account_a.to_string())
    );
    let ids: Vec<String> = body["projects"]
        .as_array()
        .expect("projects array")
        .iter()
        .map(|project| project["id"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(ids.len(), 2);
    assert!(ids.contains(&setup.project_a1.to_string()));
    assert!(ids.contains(&setup.project_a2.to_string()));
    assert!(!ids.contains(&setup.project_b.to_string()));

    // Switching active tenant to Alice's organization returns only that tenant's project.
    let org_response = app
        .get("/api/tenant-projects")
        .header("x-test-user-id", setup.alice_id.to_string())
        .header("x-account-id", setup.alice_org.to_string())
        .await;
    org_response.assert_ok();
    let org_body = org_response.json();
    assert_eq!(org_body["tenant"]["role"], json!("owner"));
    let org_ids: Vec<String> = org_body["projects"]
        .as_array()
        .expect("org projects array")
        .iter()
        .map(|project| project["id"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(org_ids, vec![setup.project_org.to_string()]);

    // Spoofed cross-tenant header: Alice authenticated, requesting Bob's account -> 403.
    app.get("/api/tenant-projects")
        .header("x-test-user-id", setup.alice_id.to_string())
        .header("x-account-id", setup.account_b.to_string())
        .await
        .assert_forbidden();

    // Non-member spoofing another account: Bob requesting Alice's org -> 403.
    app.get("/api/tenant-projects")
        .header("x-test-user-id", setup.bob_id.to_string())
        .header("x-account-id", setup.alice_org.to_string())
        .await
        .assert_forbidden();

    // Missing authenticated user -> 401.
    app.get("/api/tenant-projects")
        .header("x-account-id", setup.account_a.to_string())
        .await
        .assert_unauthorized();

    // Missing / malformed requested tenant header -> 400.
    app.get("/api/tenant-projects")
        .header("x-test-user-id", setup.alice_id.to_string())
        .await
        .assert_bad_request();
    app.get("/api/tenant-projects")
        .header("x-test-user-id", setup.alice_id.to_string())
        .header("x-account-id", "not-a-uuid")
        .await
        .assert_bad_request();

    println!(
        "PROOF http_middleware: authorized=200 active_tenant_switch=200 spoof_cross_tenant_header=403 nonmember=403 unauthenticated=401 missing_or_invalid_header=400; context_account_id_matches=true"
    );
}

#[tokio::test]
async fn test_03_background_job_context_and_isolation() {
    let app = test_app(2);
    app.scope(async || -> laravel::Result<()> {
        prepare_database().await?;
        let alice = signup(AccountMode::Both, "alice-job@example.com", "Alice").await?;
        let bob = signup(AccountMode::Both, "bob-job@example.com", "Bob").await?;
        let account_a = alice.personal_account_id.expect("alice personal");
        let account_b = bob.personal_account_id.expect("bob personal");
        let project_a = create_project(account_a, "A job project").await?;
        let project_b = create_project(account_b, "B job project").await?;

        clear_job_observations();

        laravel::context::add("account_id", account_a.to_string());
        TenantAuditJob {
            account_id: account_a,
            foreign_project_id: project_b,
            label: "job-a".into(),
        }
        .dispatch()
        .await?;

        laravel::context::add("account_id", account_b.to_string());
        TenantAuditJob {
            account_id: account_b,
            foreign_project_id: project_a,
            label: "job-b".into(),
        }
        .dispatch()
        .await?;

        // Defense-in-depth: context says A, payload says B -> SQL scopes with payload B only.
        laravel::context::add("account_id", account_a.to_string());
        TenantAuditJob {
            account_id: account_b,
            foreign_project_id: project_a,
            label: "job-mismatch".into(),
        }
        .dispatch()
        .await?;

        let observations = job_observations();
        assert_eq!(observations.len(), 3);

        let job_a = observations
            .iter()
            .find(|o| o.label == "job-a")
            .expect("job-a observation");
        assert_eq!(job_a.payload_account_id, account_a);
        assert_eq!(
            job_a.context_account_id.as_deref(),
            Some(account_a.to_string().as_str())
        );
        assert_eq!(job_a.visible_project_ids, vec![project_a]);
        assert_eq!(job_a.visible_account_ids, vec![account_a]);
        assert_eq!(job_a.foreign_read_count, 0);
        assert_eq!(job_a.foreign_update_rows, 0);
        assert!(job_a.backend_pid > 0);

        let job_b = observations
            .iter()
            .find(|o| o.label == "job-b")
            .expect("job-b observation");
        assert_eq!(job_b.payload_account_id, account_b);
        assert_eq!(
            job_b.context_account_id.as_deref(),
            Some(account_b.to_string().as_str())
        );
        assert_eq!(job_b.visible_project_ids, vec![project_b]);
        assert_eq!(job_b.visible_account_ids, vec![account_b]);
        assert_eq!(job_b.foreign_read_count, 0);
        assert_eq!(job_b.foreign_update_rows, 0);

        let job_mismatch = observations
            .iter()
            .find(|o| o.label == "job-mismatch")
            .expect("job-mismatch observation");
        assert_eq!(job_mismatch.payload_account_id, account_b);
        assert_eq!(
            job_mismatch.context_account_id.as_deref(),
            Some(account_a.to_string().as_str())
        );
        assert_eq!(job_mismatch.visible_project_ids, vec![project_b]);
        assert_eq!(job_mismatch.visible_account_ids, vec![account_b]);
        assert_eq!(job_mismatch.foreign_read_count, 0);
        assert_eq!(job_mismatch.foreign_update_rows, 0);

        assert_eq!(
            admin_project_name(project_a).await?.as_deref(),
            Some("A job project")
        );
        assert_eq!(
            admin_project_name(project_b).await?.as_deref(),
            Some("B job project")
        );

        println!(
            "PROOF queue_job: #[laravel::queue::job] TenantAuditJob dispatched_on_sync; context_propagates=true; job_a_context={:?} visible_a_only=true; job_b_context={:?} visible_b_only=true; payload_defense_mismatch_context={:?} payload_tenant_b_only=true; foreign_reads=0 foreign_updates=0 backend_pids={},{},{}",
            job_a.context_account_id,
            job_b.context_account_id,
            job_mismatch.context_account_id,
            job_a.backend_pid,
            job_b.backend_pid,
            job_mismatch.backend_pid
        );

        Ok(())
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn test_04_cache_tenant_prefix_isolation() {
    let app = test_app(2);
    app.scope(async || -> laravel::Result<()> {
        let account_a = Uuid::now_v7();
        tokio::time::sleep(Duration::from_millis(1)).await;
        let account_b = Uuid::now_v7();
        assert_ne!(account_a, account_b);

        assert_eq!(
            tenant_cache_key(account_a, "stats"),
            format!("acct:{account_a}:stats")
        );
        assert_eq!(
            tenant_cache_key(account_b, "stats"),
            format!("acct:{account_b}:stats")
        );

        tenant_cache_put(
            account_a,
            "stats",
            json!({"tenant": "a", "count": 1}),
            Duration::from_secs(60),
        )
        .await?;
        tenant_cache_put(
            account_b,
            "stats",
            json!({"tenant": "b", "count": 2}),
            Duration::from_secs(60),
        )
        .await?;

        let value_a: Option<Value> = tenant_cache_get(account_a, "stats").await?;
        let value_b: Option<Value> = tenant_cache_get(account_b, "stats").await?;
        assert_eq!(value_a.as_ref().unwrap()["tenant"], json!("a"));
        assert_eq!(value_a.as_ref().unwrap()["count"], json!(1));
        assert_eq!(value_b.as_ref().unwrap()["tenant"], json!("b"));
        assert_eq!(value_b.as_ref().unwrap()["count"], json!(2));

        // Raw key lookup confirms the tenant prefix is physically in the cache key.
        let raw_a: Option<Value> =
            laravel::cache::get(&tenant_cache_key(account_a, "stats")).await?;
        assert_eq!(raw_a.unwrap()["count"], json!(1));

        assert!(tenant_cache_forget(account_a, "stats").await?);
        assert_eq!(
            tenant_cache_get::<Value>(account_a, "stats").await?,
            None
        );
        assert_eq!(
            tenant_cache_get::<Value>(account_b, "stats")
                .await?
                .unwrap()["tenant"],
            json!("b")
        );

        println!(
            "PROOF cache_isolation: logical_key=stats; key_a={}; key_b={}; tenant_a_count=1; tenant_b_count=2; collision=false; forget_a_isolated=true",
            tenant_cache_key(account_a, "stats"),
            tenant_cache_key(account_b, "stats")
        );

        Ok(())
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn test_05_broadcast_channel_authorization() {
    let app = test_app(2);
    struct BroadcastSetup {
        alice_id: Uuid,
        bob_id: Uuid,
        account_a: Uuid,
        account_b: Uuid,
        alice_org: Uuid,
    }
    let setup = app
        .scope(async || -> laravel::Result<BroadcastSetup> {
            prepare_database().await?;
            let alice = signup(AccountMode::Both, "alice-bc@example.com", "Alice").await?;
            let bob = signup(AccountMode::Both, "bob-bc@example.com", "Bob").await?;
            let account_a = alice.personal_account_id.expect("alice personal");
            let account_b = bob.personal_account_id.expect("bob personal");
            let alice_org = create_organization(
                AccountMode::Both,
                alice.user_id,
                "Alice Broadcast Org",
                "alice-bc-org",
            )
            .await?;
            Ok(BroadcastSetup {
                alice_id: alice.user_id,
                bob_id: bob.user_id,
                account_a,
                account_b,
                alice_org,
            })
        })
        .await
        .unwrap();

    let channel_name = account_notifications_channel_name(setup.account_a);
    assert_eq!(
        channel_name,
        format!("account.{}.notifications", setup.account_a)
    );
    let channel = account_notifications_channel(setup.account_a).unwrap();
    assert_eq!(channel.kind(), ChannelKind::Private);
    assert_eq!(channel.name(), channel_name);

    // Channel authorization endpoint backed by account_memberships.
    let auth_for = |user_header: Option<String>, account: Uuid| {
        let app = app.clone();
        async move {
            let wire = format!(
                "private-account.{}.notifications",
                account
            );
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

    let alice_member = auth_for(Some(setup.alice_id.to_string()), setup.account_a).await;
    alice_member.assert_ok();
    let member_body = alice_member.json();
    assert!(
        member_body["auth"].as_str().is_some(),
        "expected Reverb auth signature, got {member_body}"
    );

    let alice_org_member = auth_for(Some(setup.alice_id.to_string()), setup.alice_org).await;
    alice_org_member.assert_ok();

    let bob_member = auth_for(Some(setup.bob_id.to_string()), setup.account_b).await;
    bob_member.assert_ok();

    // Cross-tenant: Alice requesting Bob's account channel is denied.
    auth_for(Some(setup.alice_id.to_string()), setup.account_b)
        .await
        .assert_forbidden();
    // Cross-tenant: Bob requesting Alice's personal/org channels is denied.
    auth_for(Some(setup.bob_id.to_string()), setup.account_a)
        .await
        .assert_forbidden();
    auth_for(Some(setup.bob_id.to_string()), setup.alice_org)
        .await
        .assert_forbidden();
    // Unauthenticated request is denied.
    auth_for(None, setup.account_a).await.assert_forbidden();

    println!(
        "PROOF broadcast: channel={channel_name} kind=private; member_authorized=200; org_member_authorized=200; nonmember_cross_tenant=403; unauthenticated=403; auth_signature_present=true"
    );
}

#[tokio::test]
async fn test_06_transactional_rls_reads_writes_and_forbidden_ops() {
    let app = test_app(2);
    app.scope(async || -> laravel::Result<()> {
        prepare_database().await?;
        let alice = signup(AccountMode::Both, "alice-rls@example.com", "Alice").await?;
        let bob = signup(AccountMode::Both, "bob-rls@example.com", "Bob").await?;
        let account_a = alice.personal_account_id.expect("alice personal");
        let account_b = bob.personal_account_id.expect("bob personal");
        let project_a1 = create_project(account_a, "A1").await?;
        let project_a2 = create_project(account_a, "A2").await?;
        let project_b1 = create_project(account_b, "B1").await?;
        let project_b2 = create_project(account_b, "B2").await?;
        create_invitation(
            AccountMode::Both,
            account_a,
            alice.user_id,
            "invite-a@example.com",
            "member",
            "hash-a",
        )
        .await?;
        create_invitation(
            AccountMode::Both,
            account_b,
            bob.user_id,
            "invite-b@example.com",
            "member",
            "hash-b",
        )
        .await?;

        // Tenant A sees only A; Tenant B sees only B.
        let ids_a = project_ids_for_tenant(account_a).await?;
        let ids_b = project_ids_for_tenant(account_b).await?;
        assert_eq!(ids_a, sorted(vec![project_a1, project_a2]));
        assert_eq!(ids_b, sorted(vec![project_b1, project_b2]));

        let invitation_a = with_tenant_tx(account_a, async |tx| {
            db::query!(tx, "SELECT email FROM account_invitations")
                .select_as::<EmailRow>()
                .await
        })
        .await?;
        assert_eq!(
            invitation_a
                .into_iter()
                .map(|row| row.email)
                .collect::<Vec<_>>(),
            vec!["invite-a@example.com".to_owned()]
        );
        let invitation_b = with_tenant_tx(account_b, async |tx| {
            db::query!(tx, "SELECT email FROM account_invitations")
                .select_as::<EmailRow>()
                .await
        })
        .await?;
        assert_eq!(
            invitation_b
                .into_iter()
                .map(|row| row.email)
                .collect::<Vec<_>>(),
            vec!["invite-b@example.com".to_owned()]
        );

        let memberships_a = with_tenant_tx(account_a, async |tx| {
            db::query!(tx, "SELECT count(*) FROM account_memberships")
                .scalar::<i64>()
                .await
                .map(|value| value.unwrap_or(0))
        })
        .await?;
        let memberships_b = with_tenant_tx(account_b, async |tx| {
            db::query!(tx, "SELECT count(*) FROM account_memberships")
                .scalar::<i64>()
                .await
                .map(|value| value.unwrap_or(0))
        })
        .await?;
        assert_eq!(memberships_a, 1);
        assert_eq!(memberships_b, 1);

        // Unscoped app_user fails closed: 0 rows on every tenant-owned RLS table.
        assert_eq!(app_scalar_i64("SELECT count(*) FROM projects").await?, 0);
        assert_eq!(
            app_scalar_i64("SELECT count(*) FROM account_invitations").await?,
            0
        );
        assert_eq!(
            app_scalar_i64("SELECT count(*) FROM account_memberships").await?,
            0
        );

        // Controlled SECURITY DEFINER membership lookup works before tenant GUC is set.
        assert_eq!(
            membership_role(account_a, alice.user_id).await?.as_deref(),
            Some("owner")
        );
        assert_eq!(
            membership_role(account_a, bob.user_id).await?,
            None
        );

        // Cross-tenant INSERT fails with SQLSTATE 42501 on all three RLS tables.
        let cross_project_err = match with_tenant_tx(account_a, async move |tx| {
            let id = Uuid::now_v7();
            db::query!(
                tx,
                "INSERT INTO projects (id, account_id, name)
                 VALUES ({id}, {account_b}, 'cross-tenant-project')"
            )
            .insert()
            .await
            .map(|_| ())
        })
        .await
        {
            Ok(()) => panic!("cross-tenant project INSERT must fail"),
            Err(error) => error,
        };
        assert_eq!(sqlstate(&cross_project_err).as_deref(), Some("42501"));

        let cross_invitation_err = match with_tenant_tx(account_a, async move |tx| {
            let id = Uuid::now_v7();
            db::query!(
                tx,
                "INSERT INTO account_invitations
                    (id, account_id, email, role, token_hash, expires_at)
                 VALUES
                    ({id}, {account_b}, 'evil@example.com', 'owner', 'hash-evil', now() + interval '1 day')"
            )
            .insert()
            .await
            .map(|_| ())
        })
        .await
        {
            Ok(()) => panic!("cross-tenant invitation INSERT must fail"),
            Err(error) => error,
        };
        assert_eq!(sqlstate(&cross_invitation_err).as_deref(), Some("42501"));

        let cross_membership_err = match with_tenant_tx(account_a, async move |tx| {
            let id = Uuid::now_v7();
            let user_id = bob.user_id;
            db::query!(
                tx,
                "INSERT INTO account_memberships (id, account_id, user_id, role)
                 VALUES ({id}, {account_b}, {user_id}, 'member')"
            )
            .insert()
            .await
            .map(|_| ())
        })
        .await
        {
            Ok(()) => panic!("cross-tenant membership INSERT must fail"),
            Err(error) => error,
        };
        assert_eq!(sqlstate(&cross_membership_err).as_deref(), Some("42501"));

        // Cross-tenant UPDATE and DELETE affect 0 rows.
        let (update_project, delete_project) = with_tenant_tx(account_a, async move |tx| {
            let updated = db::query!(
                tx,
                "UPDATE projects SET name = 'hacked' WHERE id = {project_b1}"
            )
            .update()
            .await?;
            let deleted = db::query!(tx, "DELETE FROM projects WHERE id = {project_b1}")
                .delete()
                .await?;
            Ok((updated, deleted))
        })
        .await?;
        assert_eq!(update_project, 0);
        assert_eq!(delete_project, 0);

        let (update_invitation, delete_invitation) =
            with_tenant_tx(account_a, async |tx| {
                let updated = db::query!(
                    tx,
                    "UPDATE account_invitations SET role = 'owner'"
                )
                .update()
                .await?;
                let deleted = db::query!(tx, "DELETE FROM account_invitations")
                    .delete()
                    .await?;
                Ok((updated, deleted))
            })
            .await?;
        assert_eq!(update_invitation, 1); // updates only Tenant A's own invitation
        assert_eq!(delete_invitation, 1); // deletes only Tenant A's own invitation

        let (update_membership, delete_membership) =
            with_tenant_tx(account_a, async |tx| {
                let updated = db::query!(
                    tx,
                    "UPDATE account_memberships SET role = 'admin' WHERE account_id = {account_b}"
                )
                .update()
                .await?;
                let deleted = db::query!(
                    tx,
                    "DELETE FROM account_memberships WHERE account_id = {account_b}"
                )
                .delete()
                .await?;
                Ok((updated, deleted))
            })
            .await?;
        assert_eq!(update_membership, 0);
        assert_eq!(delete_membership, 0);

        // B's project is untouched; A's invitation was affected only in A.
        assert_eq!(admin_project_name(project_b1).await?.as_deref(), Some("B1"));
        assert_eq!(
            admin_project_names(account_b).await?,
            vec!["B1".to_owned(), "B2".to_owned()]
        );
        assert_eq!(
            admin_project_names(account_a).await?,
            vec!["A1".to_owned(), "A2".to_owned()]
        );

        let invitation_b_still_present = with_tenant_tx(account_b, async |tx| {
            db::query!(tx, "SELECT count(*) FROM account_invitations")
                .scalar::<i64>()
                .await
                .map(|value| value.unwrap_or(0))
        })
        .await?;
        assert_eq!(invitation_b_still_present, 1);

        let membership_b_still_present = with_tenant_tx(account_b, async |tx| {
            db::query!(tx, "SELECT count(*) FROM account_memberships")
                .scalar::<i64>()
                .await
                .map(|value| value.unwrap_or(0))
        })
        .await?;
        assert_eq!(membership_b_still_present, 1);

        // Cross-tenant UPDATE/DELETE with explicit tenant B id also 0 for Tenant A.
        let (cross_update, cross_delete) = with_tenant_tx(account_a, async move |tx| {
            let updated = db::query!(
                tx,
                "UPDATE projects SET name = 'hacked' WHERE id = {project_b2}"
            )
            .update()
            .await?;
            let deleted = db::query!(tx, "DELETE FROM projects WHERE id = {project_b2}")
                .delete()
                .await?;
            Ok((updated, deleted))
        })
        .await?;
        assert_eq!(cross_update, 0);
        assert_eq!(cross_delete, 0);
        assert_eq!(admin_project_name(project_b2).await?.as_deref(), Some("B2"));

        println!(
            "PROOF rls_tx: tenant_a_projects={:?}; tenant_b_projects={:?}; cross_insert_sqlstates=42501,42501,42501; cross_update_rows=0,0; cross_delete_rows=0,0; own_invitation_update_delete=1,1; tenant_b_untouched=true; unscoped_projects=0 unscoped_invitations=0 unscoped_memberships=0; membership_lookup=Some(owner)/None",
            sorted(vec![project_a1, project_a2]),
            sorted(vec![project_b1, project_b2])
        );

        Ok(())
    })
    .await
    .unwrap();
}

#[derive(db::FromRow)]
struct EmailRow {
    email: String,
}

#[tokio::test]
async fn test_07_nontransactional_guc_and_query_builder_model_tx_join() {
    let app = test_app(1);
    app.scope(async || -> laravel::Result<()> {
        prepare_database().await?;
        let alice = signup(AccountMode::Both, "alice-guc@example.com", "Alice").await?;
        let bob = signup(AccountMode::Both, "bob-guc@example.com", "Bob").await?;
        let account_a = alice.personal_account_id.expect("alice personal");
        let account_b = bob.personal_account_id.expect("bob personal");
        let project_a1 = create_project(account_a, "A1").await?;
        let project_a2 = create_project(account_a, "A2").await?;
        let project_b1 = create_project(account_b, "B1").await?;
        let project_b2 = create_project(account_b, "B2").await?;

        let pid0 = app_pid().await?;
        let unscoped_before = app_scalar_i64("SELECT count(*) FROM projects").await?;
        assert_eq!(unscoped_before, 0);
        let setting_before =
            app_scalar_string("SELECT COALESCE(current_setting('app.current_account_id', true), '<null>')")
                .await?;
        // PostgreSQL returns '' for a custom GUC that was only ever set transaction-locally
        // and then rolled back/cleared; NULLIF(..., '') handles both '' and NULL fail-closed.
        assert!(
            matches!(setting_before.as_deref(), Some("") | Some("<null>")),
            "expected unset/empty GUC, got {setting_before:?}"
        );

        // Transaction-local set_config(..., true) outside a transaction must not persist.
        let tenant_a = account_a.to_string();
        let set_local = db::query!(
            "SELECT set_config('app.current_account_id', {tenant_a}, true)"
        )
        .scalar::<String>()
        .await?;
        assert_eq!(set_local.as_deref(), Some(tenant_a.as_str()));
        let pid_after_local = app_pid().await?;
        let rows_after_local = app_scalar_i64("SELECT count(*) FROM projects").await?;
        let setting_after_local =
            app_scalar_string("SELECT COALESCE(current_setting('app.current_account_id', true), '<null>')")
                .await?;
        assert_eq!(pid_after_local, pid0);
        assert_eq!(rows_after_local, 0);
        println!(
            "PROOF nontransactional_local: pg_backend_pid={pid_after_local} set_config_local_returned={set_local:?} next_query_rows={rows_after_local} next_setting={setting_after_local:?} persistent=false"
        );

        // Session-scoped set_config(..., false) LEAKS to the next standalone query on the same pooled connection.
        let set_session = db::query!(
            "SELECT set_config('app.current_account_id', {tenant_a}, false)"
        )
        .scalar::<String>()
        .await?;
        assert_eq!(set_session.as_deref(), Some(tenant_a.as_str()));
        let pid_leak = app_pid().await?;
        let leaked_rows = app_scalar_i64("SELECT count(*) FROM projects").await?;
        assert_eq!(pid_leak, pid0);
        assert_eq!(
            leaked_rows, 2,
            "session-scoped set_config must leak Tenant A rows to the next standalone query"
        );
        assert_eq!(db::query!("SELECT count(*) FROM projects WHERE account_id = {account_b}").scalar::<i64>().await?.unwrap_or(0), 0);
        println!(
            "PROOF nontransactional_session: pg_backend_pid={pid_leak} next_query_rows_after_session_set={leaked_rows} leaked_tenant=A persistent=true"
        );

        // Cleanup session setting; an empty GUC must evaluate fail-closed through NULLIF.
        db::query!("RESET app.current_account_id").statement().await?;
        let pid_reset = app_pid().await?;
        let rows_after_reset = app_scalar_i64("SELECT count(*) FROM projects").await?;
        let setting_after_reset =
            app_scalar_string("SELECT COALESCE(current_setting('app.current_account_id', true), '<null>')")
                .await?;
        assert_eq!(pid_reset, pid0);
        assert_eq!(rows_after_reset, 0);
        db::query!("SELECT set_config('app.current_account_id', '', false)")
            .scalar::<String>()
            .await?;
        let rows_with_empty_guc = app_scalar_i64("SELECT count(*) FROM projects").await?;
        assert_eq!(rows_with_empty_guc, 0);
        println!(
            "PROOF nontransactional_reset: pg_backend_pid={pid_reset} rows_after_reset={rows_after_reset} reset_setting={setting_after_reset:?} rows_with_empty_guc={rows_with_empty_guc} fail_closed=true"
        );

        // Inside an active transaction, plain db::query!, db::table(...) and Model
        // queries all join the transaction's connection (no &mut Transaction argument).
        let (tx_pid, plain_pid, plain_rows, table_count, model_accounts) =
            with_tenant_tx(account_a, async move |tx| {
                let tx_pid = db::query!(tx, "SELECT pg_backend_pid()")
                    .scalar::<i32>()
                    .await?
                    .unwrap_or(0);
                let plain_pid = db::query!("SELECT pg_backend_pid()")
                    .scalar::<i32>()
                    .await?
                    .unwrap_or(0);
                let plain_rows = db::query!("SELECT count(*) FROM projects")
                    .scalar::<i64>()
                    .await?
                    .unwrap_or(0);
                let table_count = db::table("projects").count().await?;
                let model_rows: Vec<Project> = Project::query().get().await?;
                let model_accounts: Vec<Uuid> =
                    model_rows.iter().map(|row| row.account_id).collect();
                Ok((tx_pid, plain_pid, plain_rows, table_count, model_accounts))
            })
            .await?;

        assert_eq!(tx_pid, pid0);
        assert_eq!(plain_pid, tx_pid, "plain db::query! must join active transaction");
        assert_eq!(plain_rows, 2);
        assert_eq!(table_count, 2);
        assert_eq!(model_accounts, vec![account_a, account_a]);

        let (table_count_b, model_count_b) =
            with_tenant_tx(account_b, async move |tx| {
                let table_count = db::table("projects").count().await?;
                let model_rows: Vec<Project> = Project::query().get().await?;
                let _ = db::query!(tx, "SELECT count(*) FROM projects")
                    .scalar::<i64>()
                    .await?;
                Ok((table_count, model_rows.len()))
            })
            .await?;
        assert_eq!(table_count_b, 2);
        assert_eq!(model_count_b, 2);

        let table_rows_a: Vec<ProjectSnapshot> = with_tenant_tx(account_a, async |_tx| {
            db::table("projects")
                .select(["id", "account_id", "name"])
                .get::<ProjectSnapshot>()
                .await
        })
        .await?;
        assert_eq!(table_rows_a.len(), 2);
        assert!(
            table_rows_a
                .iter()
                .all(|row| row.account_id == account_a)
        );

        // After leaving the transaction, the same pooled connection is fail-closed.
        let pid_after_tx = app_pid().await?;
        let rows_after_tx = app_scalar_i64("SELECT count(*) FROM projects").await?;
        assert_eq!(pid_after_tx, pid0);
        assert_eq!(rows_after_tx, 0);

        println!(
            "PROOF orm_tx_join: explicit_tx_pid={tx_pid} plain_db_query_pid={plain_pid} plain_db_query_rows={plain_rows}; db_table_count={table_count} model_count={} all_joined_same_tx=true; db_query_accepts_tx=true db_table_and_model_accept_tx_param=false (auto-join default tx); db_table_rows_a={} unscoped_after_tx={rows_after_tx}",
            model_accounts.len(),
            table_rows_a.len()
        );
        let _ = (project_a1, project_a2, project_b1, project_b2);

        Ok(())
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn test_08_pooled_connection_reuse_max1_zero_state_leak() {
    let app = test_app(1);
    app.scope(async || -> laravel::Result<()> {
        prepare_database().await?;
        let alice = signup(AccountMode::Both, "alice-pool@example.com", "Alice").await?;
        let bob = signup(AccountMode::Both, "bob-pool@example.com", "Bob").await?;
        let account_a = alice.personal_account_id.expect("alice personal");
        let account_b = bob.personal_account_id.expect("bob personal");
        let project_a1 = create_project(account_a, "A1").await?;
        let project_a2 = create_project(account_a, "A2").await?;
        let project_b1 = create_project(account_b, "B1").await?;
        let project_b2 = create_project(account_b, "B2").await?;

        let mut pids = BTreeSet::new();
        let expected_a = sorted(vec![project_a1, project_a2]);
        let expected_b = sorted(vec![project_b1, project_b2]);

        // Step 1: Tenant A.
        let (pid_a, rows_a) = with_tenant_tx(account_a, async move |tx| {
            let pid = db::query!(tx, "SELECT pg_backend_pid()")
                .scalar::<i32>()
                .await?
                .unwrap_or(0);
            let rows = db::query!(tx, "SELECT id FROM projects ORDER BY id")
                .select_as::<IdRow>()
                .await?;
            Ok((pid, rows.into_iter().map(|r| r.id).collect::<Vec<_>>()))
        })
        .await?;
        assert_eq!(rows_a, expected_a);
        pids.insert(pid_a);
        println!("PROOF pg_backend_pid step=tenant_A pid={pid_a} rows={}", rows_a.len());

        // Step 2: Tenant B.
        let (pid_b, rows_b) = with_tenant_tx(account_b, async move |tx| {
            let pid = db::query!(tx, "SELECT pg_backend_pid()")
                .scalar::<i32>()
                .await?
                .unwrap_or(0);
            let rows = db::query!(tx, "SELECT id FROM projects ORDER BY id")
                .select_as::<IdRow>()
                .await?;
            Ok((pid, rows.into_iter().map(|r| r.id).collect::<Vec<_>>()))
        })
        .await?;
        assert_eq!(rows_b, expected_b);
        pids.insert(pid_b);
        println!("PROOF pg_backend_pid step=tenant_B pid={pid_b} rows={}", rows_b.len());

        // Step 3: Unscoped standalone query.
        let pid_u1 = app_pid().await?;
        let rows_u1 = app_scalar_i64("SELECT count(*) FROM projects").await?;
        assert_eq!(rows_u1, 0);
        pids.insert(pid_u1);
        println!("PROOF pg_backend_pid step=unscoped_1 pid={pid_u1} rows={rows_u1}");

        // Step 4: Rolled-back Tenant A transaction.
        let rollback_result = with_tenant_tx(account_a, async |tx| -> laravel::Result<()> {
            let visible = db::query!(tx, "SELECT count(*) FROM projects")
                .scalar::<i64>()
                .await?
                .unwrap_or(0);
            assert_eq!(visible, 2);
            Err(laravel::abort_with(500, "intentional rollback"))
        })
        .await;
        assert!(rollback_result.is_err());
        let pid_rollback_post = app_pid().await?;
        let rows_rollback_post = app_scalar_i64("SELECT count(*) FROM projects").await?;
        assert_eq!(rows_rollback_post, 0);
        pids.insert(pid_rollback_post);
        println!(
            "PROOF pg_backend_pid step=rolled_back_tenant_A pid={pid_rollback_post} rows_after={rows_rollback_post}"
        );

        // Step 5: Unscoped again.
        let pid_u2 = app_pid().await?;
        let rows_u2 = app_scalar_i64("SELECT count(*) FROM projects").await?;
        assert_eq!(rows_u2, 0);
        pids.insert(pid_u2);
        println!("PROOF pg_backend_pid step=unscoped_2 pid={pid_u2} rows={rows_u2}");

        // Step 6: Tenant B again; the pid is read inside the transaction itself.
        let (pid_b2, rows_b2) = project_ids_and_pid_for_tenant(account_b).await?;
        assert_eq!(rows_b2, expected_b);
        pids.insert(pid_b2);
        println!("PROOF pg_backend_pid step=tenant_B_2 pid={pid_b2} rows={}", rows_b2.len());

        // Step 7: Tenant A again; the pid is read inside the transaction itself.
        let (pid_a2, rows_a2) = project_ids_and_pid_for_tenant(account_a).await?;
        assert_eq!(rows_a2, expected_a);
        pids.insert(pid_a2);
        println!("PROOF pg_backend_pid step=tenant_A_2 pid={pid_a2} rows={}", rows_a2.len());

        assert_eq!(pids.len(), 1, "max_connections=1 must reuse one backend pid: {pids:?}");
        let pid = *pids.iter().next().unwrap();
        println!(
            "PROOF pooled_reuse_max1: pg_backend_pid={pid} identical_across_steps=true steps=[tenant_A,tenant_B,unscoped,rolled_back_tenant_A,unscoped,tenant_B,tenant_A] rows=[2,2,0,0,0,2,2] zero_state_leak=true"
        );

        Ok(())
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn test_09_concurrent_pool_stress_max2_zero_cross_tenant_leaks() {
    let app = test_app(2);
    app.scope(async || -> laravel::Result<()> {
        prepare_database().await?;
        let alice = signup(AccountMode::Both, "alice-stress@example.com", "Alice").await?;
        let bob = signup(AccountMode::Both, "bob-stress@example.com", "Bob").await?;
        let account_a = alice.personal_account_id.expect("alice personal");
        let account_b = bob.personal_account_id.expect("bob personal");
        for i in 0..4 {
            create_project(account_a, &format!("seed-A-{i}")).await?;
            create_project(account_b, &format!("seed-B-{i}")).await?;
        }
        let foreign_for_a = create_project(account_b, "foreign-for-a").await?;
        let foreign_for_b = create_project(account_a, "foreign-for-b").await?;

        let mut tasks = Vec::new();
        for index in 0..48usize {
            let is_a = index % 2 == 0;
            let tenant = if is_a { account_a } else { account_b };
            let foreign = if is_a { foreign_for_a } else { foreign_for_b };
            let label = format!("stress-{}-{index}", if is_a { "A" } else { "B" });
            tasks.push(async move {
                with_tenant_tx(tenant, async move |tx| {
                    let pid = db::query!(tx, "SELECT pg_backend_pid()")
                        .scalar::<i32>()
                        .await?
                        .unwrap_or(0);
                    let rows = db::query!(
                        tx,
                        "SELECT id, account_id, name FROM projects ORDER BY id"
                    )
                    .select_as::<ProjectSnapshot>()
                    .await?;
                    assert!(
                        rows.iter().all(|row| row.account_id == tenant),
                        "task {label} saw a row from another tenant"
                    );
                    tokio::task::yield_now().await;
                    let foreign_count = db::query!(
                        tx,
                        "SELECT count(*) FROM projects WHERE id = {foreign}"
                    )
                    .scalar::<i64>()
                    .await?
                    .unwrap_or(0);
                    assert_eq!(foreign_count, 0, "task {label} saw a foreign project");
                    let insert_id = Uuid::now_v7();
                    db::query!(
                        tx,
                        "INSERT INTO projects (id, account_id, name)
                         VALUES ({insert_id}, {tenant}, {label})"
                    )
                    .insert()
                    .await?;
                    let after = db::query!(
                        tx,
                        "SELECT id, account_id, name FROM projects ORDER BY id"
                    )
                    .select_as::<ProjectSnapshot>()
                    .await?;
                    assert!(
                        after.iter().all(|row| row.account_id == tenant),
                        "task {label} saw a foreign row after insert"
                    );
                    let foreign_update = db::query!(
                        tx,
                        "UPDATE projects SET name = 'stress-hacked' WHERE id = {foreign}"
                    )
                    .update()
                    .await?;
                    assert_eq!(foreign_update, 0, "task {label} updated a foreign row");
                    Ok(pid)
                })
                .await
            });
        }

        let results = join_all(tasks).await;
        let mut pids = BTreeSet::new();
        for result in results {
            pids.insert(result?);
        }
        assert!(!pids.is_empty());
        assert!(
            pids.len() <= 2,
            "app pool max_connections=2 but saw backend pids {pids:?}"
        );

        // After concurrent stress, unscoped pooled connections must all be fail-closed.
        for index in 0..8 {
            let unscoped = app_scalar_i64("SELECT count(*) FROM projects").await?;
            assert_eq!(unscoped, 0, "unscoped read {index} leaked rows");
        }
        let projects_a = list_projects(account_a).await?;
        let projects_b = list_projects(account_b).await?;
        // 5 seed (4 loop + 1 foreign seed) + 24 stress = 29 per tenant.
        assert_eq!(projects_a.len(), 29);
        assert_eq!(projects_b.len(), 29);
        assert!(projects_a.iter().all(|p| p.account_id == account_a));
        assert!(projects_b.iter().all(|p| p.account_id == account_b));

        let admin = db::connection("admin")?;
        let admin_total = db::query!(admin, "SELECT count(*) FROM projects")
            .scalar::<i64>()
            .await?
            .unwrap_or(0);
        assert_eq!(admin_total, 58);
        let leaked_a = db::query!(
            admin,
            "SELECT count(*) FROM projects WHERE account_id = {account_a} AND name LIKE 'stress-B-%'"
        )
        .scalar::<i64>()
        .await?
        .unwrap_or(0);
        let leaked_b = db::query!(
            admin,
            "SELECT count(*) FROM projects WHERE account_id = {account_b} AND name LIKE 'stress-A-%'"
        )
        .scalar::<i64>()
        .await?
        .unwrap_or(0);
        assert_eq!(leaked_a, 0);
        assert_eq!(leaked_b, 0);

        println!(
            "PROOF pool_stress: max_connections=2 tasks=48 distinct_backend_pids={} pids={:?} tenant_a_projects={} tenant_b_projects={} admin_total={admin_total} unscoped_after_stress=0 cross_tenant_name_leaks=0",
            pids.len(),
            pids,
            projects_a.len(),
            projects_b.len()
        );

        Ok(())
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn test_10_migration_roles_and_platform_admin_bypass() {
    let app = test_app(2);
    app.scope(async || -> laravel::Result<()> {
        prepare_database().await?;
        let su = db::connection("superuser")?;

        // Role attributes: app_user is LOGIN NOSUPERUSER NOBYPASSRLS NOINHERIT;
        // migrator_admin is table owner with BYPASSRLS.
        let app_super = su
            .query("SELECT rolsuper FROM pg_roles WHERE rolname = 'app_user'")
            .scalar::<bool>()
            .await?;
        let app_bypass = su
            .query("SELECT rolbypassrls FROM pg_roles WHERE rolname = 'app_user'")
            .scalar::<bool>()
            .await?;
        let app_inherit = su
            .query("SELECT rolinherit FROM pg_roles WHERE rolname = 'app_user'")
            .scalar::<bool>()
            .await?;
        let app_login = su
            .query("SELECT rolcanlogin FROM pg_roles WHERE rolname = 'app_user'")
            .scalar::<bool>()
            .await?;
        let admin_super = su
            .query("SELECT rolsuper FROM pg_roles WHERE rolname = 'migrator_admin'")
            .scalar::<bool>()
            .await?;
        let admin_bypass = su
            .query("SELECT rolbypassrls FROM pg_roles WHERE rolname = 'migrator_admin'")
            .scalar::<bool>()
            .await?;
        assert_eq!(app_super, Some(false));
        assert_eq!(app_bypass, Some(false));
        assert_eq!(app_inherit, Some(false));
        assert_eq!(app_login, Some(true));
        assert_eq!(admin_super, Some(false));
        assert_eq!(admin_bypass, Some(true));

        let app_user_name = app_scalar_string("SELECT current_user").await?;
        assert_eq!(app_user_name.as_deref(), Some("app_user"));
        let admin_user_name = db::connection("admin")?
            .query("SELECT current_user")
            .scalar::<String>()
            .await?;
        assert_eq!(admin_user_name.as_deref(), Some("migrator_admin"));

        // Schema privileges: app_user has DML and no DDL.
        let can_create = su
            .query("SELECT has_schema_privilege('app_user', 'public', 'CREATE')")
            .scalar::<bool>()
            .await?;
        assert_eq!(can_create, Some(false));

        // app_user has DML only on all five tables: SELECT, INSERT, UPDATE, DELETE granted;
        // TRUNCATE, TRIGGER and REFERENCES denied.
        let privilege_tables = [
            "users",
            "accounts",
            "account_memberships",
            "account_invitations",
            "projects",
        ];
        let privileges = [
            ("SELECT", true),
            ("INSERT", true),
            ("UPDATE", true),
            ("DELETE", true),
            ("TRUNCATE", false),
            ("TRIGGER", false),
            ("REFERENCES", false),
        ];
        let mut grant_only_dml = true;
        for table in privilege_tables {
            for (privilege, expected) in privileges {
                let probe = format!(
                    "SELECT has_table_privilege('app_user', 'public.{table}', '{privilege}')"
                );
                let granted = su
                    .query(db::AssertSqlSafe(probe))
                    .scalar::<bool>()
                    .await?;
                assert_eq!(
                    granted,
                    Some(expected),
                    "app_user {privilege} on {table} must be {expected}"
                );
                grant_only_dml &= granted == Some(expected);
            }
        }

        // Tables owned by migrator_admin, with ENABLE and FORCE RLS on all three tables.
        let admin = db::connection("admin")?;
        let rls_rows = admin
            .query(
                "SELECT c.relname,
                        pg_get_userbyid(c.relowner) AS tableowner,
                        c.relrowsecurity,
                        c.relforcerowsecurity
                 FROM pg_class c
                 JOIN pg_namespace n ON n.oid = c.relnamespace
                 WHERE n.nspname = 'public'
                   AND c.relname IN ('projects', 'account_invitations', 'account_memberships')
                 ORDER BY c.relname",
            )
            .select_as::<RlsMetaRow>()
            .await?;
        assert_eq!(rls_rows.len(), 3);
        for row in &rls_rows {
            assert_eq!(row.tableowner, "migrator_admin");
            assert!(row.relrowsecurity, "{} must have RLS enabled", row.relname);
            assert!(
                row.relforcerowsecurity,
                "{} must have FORCE RLS enabled",
                row.relname
            );
        }
        let function_owner = su
            .query(
                "SELECT pg_get_userbyid(p.proowner)
                 FROM pg_proc p
                 JOIN pg_namespace n ON n.oid = p.pronamespace
                 WHERE n.nspname = 'public' AND p.proname = 'app_account_role'",
            )
            .scalar::<String>()
            .await?;
        assert_eq!(function_owner.as_deref(), Some("migrator_admin"));

        // Seed data as app_user (normal runtime role), then verify admin sees every tenant.
        let alice = signup(AccountMode::Both, "alice-admin@example.com", "Alice").await?;
        let bob = signup(AccountMode::Both, "bob-admin@example.com", "Bob").await?;
        let account_a = alice.personal_account_id.expect("alice personal");
        let account_b = bob.personal_account_id.expect("bob personal");
        let project_a = create_project(account_a, "Admin-visible A").await?;
        let project_b = create_project(account_b, "Admin-visible B").await?;
        create_invitation(
            AccountMode::Both,
            account_a,
            alice.user_id,
            "invite-admin@example.com",
            "member",
            "hash-admin",
        )
        .await?;

        let admin_projects = db::query!(admin, "SELECT count(*) FROM projects")
            .scalar::<i64>()
            .await?
            .unwrap_or(0);
        let admin_memberships = db::query!(admin, "SELECT count(*) FROM account_memberships")
            .scalar::<i64>()
            .await?
            .unwrap_or(0);
        let admin_invitations = db::query!(admin, "SELECT count(*) FROM account_invitations")
            .scalar::<i64>()
            .await?
            .unwrap_or(0);
        assert_eq!(admin_projects, 2);
        assert_eq!(admin_memberships, 2);
        assert_eq!(admin_invitations, 1);

        let admin_names: Vec<String> = db::query!(
            admin,
            "SELECT name FROM projects ORDER BY name"
        )
        .select_as::<NameRow>()
        .await?
        .into_iter()
        .map(|row| row.name)
        .collect();
        assert_eq!(
            admin_names,
            vec!["Admin-visible A".to_owned(), "Admin-visible B".to_owned()]
        );

        // app_user unscoped reads fail closed on all three RLS tables.
        assert_eq!(app_scalar_i64("SELECT count(*) FROM projects").await?, 0);
        assert_eq!(
            app_scalar_i64("SELECT count(*) FROM account_invitations").await?,
            0
        );
        assert_eq!(
            app_scalar_i64("SELECT count(*) FROM account_memberships").await?,
            0
        );
        // Controlled membership lookup function still works unscoped.
        assert_eq!(
            membership_role(account_a, alice.user_id).await?.as_deref(),
            Some("owner")
        );

        // app_user cannot SET ROLE migrator_admin.
        let set_role_err = match db::query!("SET ROLE migrator_admin").statement().await {
            Ok(_) => panic!("app_user must not be able to SET ROLE migrator_admin"),
            Err(error) => error,
        };
        assert_eq!(sqlstate(&set_role_err).as_deref(), Some("42501"));
        assert_eq!(
            app_scalar_string("SELECT current_user").await?.as_deref(),
            Some("app_user")
        );

        // app_user cannot run DDL.
        let ddl_err =
            match db::query!("CREATE TABLE app_user_should_not_create (id INTEGER)").statement().await
            {
                Ok(_) => panic!("app_user must not be able to run DDL"),
                Err(error) => error,
            };
        assert_eq!(sqlstate(&ddl_err).as_deref(), Some("42501"));

        let _ = (project_a, project_b);

        println!(
            "PROOF migration_admin_bypass: migrations_run_as=migrator_admin; app_user=LOGIN NOSUPERUSER NOBYPASSRLS NOINHERIT; migrator_admin=BYPASSRLS; tableowner=migrator_admin; rls_enabled=true force_rls=true tables={:?}; admin_sees_projects={admin_projects} admin_sees_memberships={admin_memberships} admin_sees_invitations={admin_invitations}; app_unscoped_projects=0 invitations=0 memberships=0; set_role_migrator_admin_sqlstate={:?}; ddl_as_app_sqlstate={:?}; grant_only_dml={grant_only_dml}",
            rls_rows
                .iter()
                .map(|row| format!("{}:rls={},force={}", row.relname, row.relrowsecurity, row.relforcerowsecurity))
                .collect::<Vec<_>>(),
            sqlstate(&set_role_err),
            sqlstate(&ddl_err)
        );

        Ok(())
    })
    .await
    .unwrap();
}
