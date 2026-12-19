//! `BookmarksServiceProvider`: composes `kit-core`, then contributes migrations, routes, a
//! service, a module descriptor, permissions, a navigation entry, and a page contract.

use kit_core::{
    ActorContext, InertiaPage, KitCoreServiceProvider, ModuleDescriptor, ModuleRegistryExt,
    NavItem, NavigationRegistryExt, PageContractDef, PageContractRegistryExt, PermissionDef,
    PermissionRegistryExt, render_page,
};
use laravel::config::{Config, Env};
use laravel::container::{Inject, Registrar};
use laravel::foundation::{Providers, ServiceProvider};
use laravel::http::{Created, IntoResponse, Redirect, Request, Response, StatusCode};

use crate::config::BookmarksConfig;
use crate::service::BookmarksService;
use crate::types::{BookmarksIndexProps, CreateBookmark};

/// Permission to read the bookmarks list.
pub const PERMISSION_VIEW: &str = "bookmarks.view";
/// Permission to create a bookmark.
pub const PERMISSION_CREATE: &str = "bookmarks.create";

laravel::db::migrations!(pub fn migrations = "database/migrations");

/// The bookmarks module.
pub struct BookmarksServiceProvider;

impl ServiceProvider for BookmarksServiceProvider {
    fn providers(&self, providers: &mut Providers) {
        // The second module to compose the foundation. `Providers::expand` deduplicates it.
        providers.add(KitCoreServiceProvider);
    }

    fn config(&self, config: &mut Config, _env: &Env) {
        config.set(BookmarksConfig::default());
    }

    fn register(&self, app: &mut Registrar) {
        let prefix = app
            .config()
            .section::<BookmarksConfig>()
            .route_prefix
            .clone();

        app.migrations().add(migrations());
        app.instance(BookmarksService);

        app.modules()
            .register(ModuleDescriptor::new("bookmarks", "0.1.0", [] as [&str; 0]));
        app.permissions().register(PermissionDef::new(
            PERMISSION_VIEW,
            "bookmarks",
            "View the bookmarks list",
        ));
        app.permissions().register(PermissionDef::new(
            PERMISSION_CREATE,
            "bookmarks",
            "Create a bookmark",
        ));
        app.navigation().register(NavItem::new(
            "bookmarks",
            "bookmarks",
            "Bookmarks",
            prefix.clone(),
            "bookmark",
            Some(PERMISSION_VIEW.to_owned()),
            20,
        ));
        app.page_contracts().register(PageContractDef::new(
            BookmarksIndexProps::COMPONENT,
            "BookmarksIndexProps",
            "bookmarks",
        ));

        app.routing().web(move |route| {
            route.get(&prefix, index);
            route.post(&prefix, store);
        });
    }
}

/// The module's route prefix, read from the final configuration.
#[must_use]
pub fn route_prefix() -> String {
    laravel::config()
        .section::<BookmarksConfig>()
        .route_prefix
        .clone()
}

async fn index(
    bookmarks: Inject<BookmarksService>,
    request: Request,
) -> laravel::Result<laravel::inertia::Page> {
    let actor = ActorContext::from_request(&request);
    actor.require_permission(PERMISSION_VIEW)?;

    let bookmarks = bookmarks.list().await?;

    Ok(render_page(BookmarksIndexProps {
        bookmarks,
        can_create: actor.has_permission(PERMISSION_CREATE),
        route_prefix: route_prefix(),
    }))
}

async fn store(bookmarks: Inject<BookmarksService>, request: Request) -> laravel::Result<Response> {
    let mut request = request;

    let actor = ActorContext::from_request(&request);
    actor.require_permission(PERMISSION_CREATE)?;

    let prefix = route_prefix();
    let inertia = request.header("x-inertia").is_some();

    request.load_input().await?;
    let input: CreateBookmark = request.validate().await?;

    let bookmark = bookmarks.create(input.title, input.url, input.tag).await?;

    if inertia {
        Ok(Redirect::to(prefix)
            .status(StatusCode::SEE_OTHER)
            .into_response())
    } else {
        Ok(Created(bookmark).into_response())
    }
}
