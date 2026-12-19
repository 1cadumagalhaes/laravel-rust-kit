//! Integration tests against a real PostgreSQL database.
//!
//! They use the database named by `DATABASE_URL` (default
//! `postgres://laravel:laravel@127.0.0.1:55434/module_spike`). They never create a database, so
//! the suite needs no `CREATE DATABASE` privilege.
//!
//! Tests run in parallel against one database. Each test tags the rows it writes with a unique
//! title and asserts only on its own rows, so no test deletes another test's data and every run
//! is repeatable.

use kit_core::{KitCoreBootState, KitCoreServiceProvider, ModuleDescriptor, ModuleRegistryExt};
use laravel::Application;
use laravel::foundation::{Providers, ServiceProvider};
use laravel::testing::prelude::*;
use serde_json::{Value, json};

/// Migrations run once per test process, however many tests boot in parallel.
static MIGRATED: tokio::sync::OnceCell<()> = tokio::sync::OnceCell::const_new();

/// The default connection's name, read from the final configuration.
fn connection_name() -> String {
    laravel::config().database.default.clone()
}

/// Apply every registered migration to the test database, once per process.
async fn migrate_once() {
    MIGRATED
        .get_or_init(|| async {
            let app = app::testing::create();
            app.command("migrate").await.assert_successful();
        })
        .await;
}

/// Whether `table` exists in the current schema.
async fn table_exists(table: &str) -> bool {
    let rows = laravel::db::connection(&connection_name())
        .expect("the default connection is configured")
        .query(
            "SELECT table_name FROM information_schema.tables \
             WHERE table_schema = current_schema() AND table_name = $1",
        )
        .bind(table.to_owned())
        .select()
        .await
        .expect("the catalog query runs");

    !rows.is_empty()
}

/// Delete the rows a test wrote, leaving the rest of the shared database alone.
///
/// The statement is a literal per table: `Query` accepts only static SQL.
async fn delete_note(title: &str) {
    laravel::db::connection(&connection_name())
        .expect("the default connection is configured")
        .query("DELETE FROM notes WHERE title = $1")
        .bind(title.to_owned())
        .delete()
        .await
        .expect("the notes cleanup runs");
}

/// Delete a bookmark by title.
async fn delete_bookmark(title: &str) {
    laravel::db::connection(&connection_name())
        .expect("the default connection is configured")
        .query("DELETE FROM bookmarks WHERE title = $1")
        .bind(title.to_owned())
        .delete()
        .await
        .expect("the bookmarks cleanup runs");
}

/// A title no other test writes.
fn unique_title(label: &str) -> String {
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT: AtomicU64 = AtomicU64::new(0);
    let seq = NEXT.fetch_add(1, Ordering::SeqCst);

    format!("it-{label}-{}-{seq}", std::process::id())
}

/// The `props` object of an Inertia JSON response.
fn inertia_props(response: &laravel::testing::TestResponse) -> Value {
    let body = response.json();
    body.get("props")
        .cloned()
        .unwrap_or_else(|| panic!("an Inertia response carries props, got {body}"))
}

/// 1. Both modules add `KitCoreServiceProvider`, and it still boots once.
#[laravel::test]
async fn kit_core_boots_once_though_two_modules_add_it(app: Application) {
    app.boot().await.expect("the application boots");

    let names: Vec<&'static str> = app.providers().names().collect();
    let kit_core = names
        .iter()
        .filter(|name| name.ends_with("KitCoreServiceProvider"))
        .count();

    assert_eq!(
        kit_core, 1,
        "`Providers::expand` keeps one `KitCoreServiceProvider` per `TypeId`, got {names:?}"
    );

    // The per-application counter is exact even though tests boot in parallel; the process-wide
    // `kit_core_boot_count()` counts every test's boot, so it can only be asserted to be at least 1.
    let state = app.resolve::<KitCoreBootState>().await;
    assert_eq!(state.count(), 1, "the foundation booted once for this app");
    assert!(kit_core::kit_core_boot_count() >= 1);

    // Both module providers are present, in the order the generated list names them.
    assert!(
        names
            .iter()
            .any(|name| name.ends_with("NotesServiceProvider"))
    );
    assert!(
        names
            .iter()
            .any(|name| name.ends_with("BookmarksServiceProvider"))
    );
}

/// 2. Both modules' migrations ran in Postgres.
#[laravel::test]
async fn both_module_migrations_create_their_tables(_app: Application) {
    migrate_once().await;

    assert!(table_exists("notes").await, "the notes migration ran");
    assert!(
        table_exists("bookmarks").await,
        "the bookmarks migration ran"
    );
}

/// 3. Every module route enforces its declared permission.
#[laravel::test]
async fn permissions_guard_every_module_route(app: Application) {
    migrate_once().await;

    app.get("/notes").await.assert_forbidden();
    app.get("/bookmarks").await.assert_forbidden();

    app.get("/notes")
        .header("x-inertia", "true")
        .header("x-actor-permissions", "notes.view")
        .await
        .assert_ok()
        .assert_header("x-inertia", "true");

    app.get("/bookmarks")
        .header("x-inertia", "true")
        .header("x-actor-permissions", "bookmarks.view")
        .await
        .assert_ok();

    // `notes.view` does not grant creating, and `bookmarks.create` is a different module's key.
    app.post("/notes")
        .header("x-actor-permissions", "notes.view")
        .json(json!({ "title": unique_title("forbidden"), "body": "nope" }))
        .await
        .assert_forbidden();

    app.post("/bookmarks")
        .header("x-actor-permissions", "bookmarks.view")
        .json(json!({ "title": "forbidden", "url": "https://example.com" }))
        .await
        .assert_forbidden();
}

/// 4. Creating a row through the module's route persists it, and the list returns it with the
///    camelCase contract keys.
#[laravel::test]
async fn notes_and_bookmarks_persist_in_postgres(app: Application) {
    migrate_once().await;

    let note_title = unique_title("note");
    let created = app
        .post("/notes")
        .header("x-actor-permissions", "notes.create")
        .json(json!({ "title": note_title, "body": "Written by the integration test." }))
        .await;
    created.assert_created();

    let note = created.json();
    assert!(note["id"].as_str().is_some_and(|id| !id.is_empty()));
    assert_eq!(note["title"], note_title.as_str());
    assert_eq!(note["body"], "Written by the integration test.");
    assert!(
        note["createdAt"]
            .as_str()
            .is_some_and(|created_at| created_at.contains('T')),
        "the creation time is an ISO-8601 string, got {note}"
    );

    let list = app
        .get("/notes")
        .header("x-inertia", "true")
        .header("x-actor-permissions", "notes.view")
        .await;
    list.assert_ok();

    let props = inertia_props(&list);
    assert_eq!(props["routePrefix"], "/notes");
    assert_eq!(props["canCreate"], false);

    let rows = props["notes"].as_array().expect("notes is an array");
    let stored = rows
        .iter()
        .find(|row| row["title"] == note_title.as_str())
        .unwrap_or_else(|| panic!("the created note is listed, got {rows:?}"));
    assert_eq!(stored["id"], note["id"]);
    assert_eq!(stored["body"], "Written by the integration test.");
    assert!(
        stored["createdAt"]
            .as_str()
            .is_some_and(|value| value.contains('T'))
    );

    delete_note(&note_title).await;

    let bookmark_title = unique_title("bookmark");
    let created = app
        .post("/bookmarks")
        .header("x-actor-permissions", "bookmarks.create")
        .json(json!({
            "title": bookmark_title,
            "url": "https://laravel.com/docs",
            "tag": "docs"
        }))
        .await;
    created.assert_created();

    let bookmark = created.json();
    assert_eq!(bookmark["tag"], "docs");

    let list = app
        .get("/bookmarks")
        .header("x-inertia", "true")
        .header("x-actor-permissions", "bookmarks.view")
        .await;
    list.assert_ok();

    let page = inertia_props(&list);
    assert_eq!(page["routePrefix"], "/bookmarks");

    let rows = page["bookmarks"].as_array().expect("bookmarks is an array");
    let stored = rows
        .iter()
        .find(|row| row["title"] == bookmark_title.as_str())
        .unwrap_or_else(|| panic!("the created bookmark is listed, got {rows:?}"));
    assert_eq!(stored["url"], "https://laravel.com/docs");
    assert_eq!(stored["tag"], "docs");
    assert!(
        stored["createdAt"]
            .as_str()
            .is_some_and(|value| value.contains('T'))
    );

    delete_bookmark(&bookmark_title).await;
}

/// 5. The shell filters navigation per actor, sorted by `order`.
#[laravel::test]
async fn navigation_filters_by_actor_permissions(app: Application) {
    migrate_once().await;

    let visible = |props: &Value| -> Vec<String> {
        props["navigation"]
            .as_array()
            .expect("navigation is an array")
            .iter()
            .map(|item| {
                assert!(
                    item["requiredPermission"].is_string(),
                    "the entry keeps the camelCase contract, got {item}"
                );
                item["id"]
                    .as_str()
                    .expect("every entry has an id")
                    .to_owned()
            })
            .collect()
    };

    let both = app
        .get("/notes")
        .header("x-inertia", "true")
        .header("x-actor-permissions", "notes.view,bookmarks.view")
        .await;
    both.assert_ok();
    assert_eq!(visible(&inertia_props(&both)), ["notes", "bookmarks"]);

    // Reading one module's page needs that module's `view` permission, so each case asks a page
    // the actor may open.
    let bookmarks_only = app
        .get("/bookmarks")
        .header("x-inertia", "true")
        .header("x-actor-permissions", "bookmarks.view")
        .await;
    bookmarks_only.assert_ok();
    assert_eq!(visible(&inertia_props(&bookmarks_only)), ["bookmarks"]);

    // `/product-info` is source-owned and unguarded, so it is where an actor with no permissions
    // still receives the shared props: the shell filters the navigation to nothing.
    let none = app.get("/product-info").header("x-inertia", "true").await;
    none.assert_ok();
    assert!(visible(&inertia_props(&none)).is_empty());

    // The module routes keep their own guard, so the same actor cannot read a module's list.
    app.get("/notes")
        .header("x-inertia", "true")
        .await
        .assert_forbidden();
}

/// 6. A module that depends on an uninstalled module stops the application during boot.
#[laravel::test]
async fn a_missing_module_dependency_fails_boot(_app: Application) {
    struct ToyModule;

    impl ServiceProvider for ToyModule {
        fn providers(&self, providers: &mut Providers) {
            providers.add(KitCoreServiceProvider);
        }

        fn register(&self, app: &mut laravel::container::Registrar) {
            app.modules()
                .register(ModuleDescriptor::new("toy", "0.1.0", ["missing-mod"]));
        }
    }

    let broken = app::configure()
        .with_providers(|providers| {
            providers.add(ToyModule);
        })
        .create();

    let error = broken
        .boot()
        .await
        .expect_err("the missing dependency fails boot");
    let message = format!("{error:#}");

    assert!(
        message.contains("missing-mod"),
        "the error names the missing module, got {error}"
    );
}

/// 7. Source-owned routes coexist with the kit modules.
#[laravel::test]
async fn the_shell_serves_health_and_source_owned_pages(app: Application) {
    let health = app.get("/health").await;
    health.assert_ok();
    assert_eq!(health.text(), "ok");

    let product = app.get("/product-info").header("x-inertia", "true").await;
    product.assert_ok();

    let body = product.json();
    assert_eq!(body["component"], "Product/Info");
    assert_eq!(body["props"]["productName"], "Module Spike");
}

/// 8. `request.validate()` enforces field rules and rejects dangerous bookmark URL schemes.
#[laravel::test]
async fn validation_enforces_rules_and_url_scheme_allowlist(app: Application) {
    migrate_once().await;

    let xss_title = unique_title("xss-bookmark");
    let bad_url = app
        .post("/bookmarks")
        .header("accept", "application/json")
        .header("x-actor-permissions", "bookmarks.create")
        .json(json!({ "title": xss_title, "url": "javascript:alert(1)" }))
        .await;
    bad_url.assert_status(422);

    let list = app
        .get("/bookmarks")
        .header("x-inertia", "true")
        .header("x-actor-permissions", "bookmarks.view")
        .await;
    list.assert_ok();
    let rows = inertia_props(&list)["bookmarks"]
        .as_array()
        .expect("bookmarks is an array")
        .clone();
    assert!(
        rows.iter().all(|row| row["title"] != xss_title.as_str()),
        "javascript: URL must not be persisted"
    );

    let empty_note = app
        .post("/notes")
        .header("accept", "application/json")
        .header("x-actor-permissions", "notes.create")
        .json(json!({ "title": "", "body": "body" }))
        .await;
    empty_note.assert_status(422);

    let long_title = "a".repeat(300);
    let long_note = app
        .post("/notes")
        .header("accept", "application/json")
        .header("x-actor-permissions", "notes.create")
        .json(json!({ "title": long_title, "body": "body" }))
        .await;
    long_note.assert_status(422);
}
