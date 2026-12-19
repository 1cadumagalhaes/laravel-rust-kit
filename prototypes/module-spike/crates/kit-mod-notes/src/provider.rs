//! `NotesServiceProvider`: composes `kit-core`, then contributes migrations, routes, a service,
//! a module descriptor, permissions, a navigation entry, and a page contract.

use kit_core::{
    ActorContext, InertiaPage, KitCoreServiceProvider, ModuleDescriptor, ModuleRegistryExt,
    NavItem, NavigationRegistryExt, PageContractDef, PageContractRegistryExt, PermissionDef,
    PermissionRegistryExt, render_page,
};
use laravel::config::{Config, Env};
use laravel::container::{Inject, Registrar};
use laravel::foundation::{Providers, ServiceProvider};
use laravel::http::{Created, IntoResponse, Redirect, Request, Response, StatusCode};

use crate::config::NotesConfig;
use crate::service::NotesService;
use crate::types::{CreateNote, NotesIndexProps};

/// Permission to read the notes list.
pub const PERMISSION_VIEW: &str = "notes.view";
/// Permission to create a note.
pub const PERMISSION_CREATE: &str = "notes.create";

laravel::db::migrations!(pub fn migrations = "database/migrations");

/// The notes module.
pub struct NotesServiceProvider;

impl ServiceProvider for NotesServiceProvider {
    fn providers(&self, providers: &mut Providers) {
        // Composed, not re-declared: `Providers::expand` keeps a single `KitCoreServiceProvider`
        // even though the bookmarks module adds it too.
        providers.add(KitCoreServiceProvider);
    }

    fn config(&self, config: &mut Config, _env: &Env) {
        config.set(NotesConfig::default());
    }

    fn register(&self, app: &mut Registrar) {
        let prefix = app.config().section::<NotesConfig>().route_prefix.clone();

        app.migrations().add(migrations());
        app.instance(NotesService);

        app.modules()
            .register(ModuleDescriptor::new("notes", "0.1.0", [] as [&str; 0]));
        app.permissions().register(PermissionDef::new(
            PERMISSION_VIEW,
            "notes",
            "View the notes list",
        ));
        app.permissions().register(PermissionDef::new(
            PERMISSION_CREATE,
            "notes",
            "Create a note",
        ));
        app.navigation().register(NavItem::new(
            "notes",
            "notes",
            "Notes",
            prefix.clone(),
            "file-text",
            Some(PERMISSION_VIEW.to_owned()),
            10,
        ));
        app.page_contracts().register(PageContractDef::new(
            NotesIndexProps::COMPONENT,
            "NotesIndexProps",
            "notes",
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
        .section::<NotesConfig>()
        .route_prefix
        .clone()
}

async fn index(
    notes: Inject<NotesService>,
    request: Request,
) -> laravel::Result<laravel::inertia::Page> {
    let actor = ActorContext::from_request(&request);
    actor.require_permission(PERMISSION_VIEW)?;

    let notes = notes.list().await?;

    Ok(render_page(NotesIndexProps {
        notes,
        can_create: actor.has_permission(PERMISSION_CREATE),
        route_prefix: route_prefix(),
    }))
}

async fn store(notes: Inject<NotesService>, request: Request) -> laravel::Result<Response> {
    let mut request = request;

    let actor = ActorContext::from_request(&request);
    actor.require_permission(PERMISSION_CREATE)?;

    let prefix = route_prefix();
    let inertia = request.header("x-inertia").is_some();

    request.load_input().await?;
    let input: CreateNote = request.validate().await?;

    let note = notes.create(input.title, input.body).await?;

    if inertia {
        Ok(Redirect::to(prefix)
            .status(StatusCode::SEE_OTHER)
            .into_response())
    } else {
        Ok(Created(note).into_response())
    }
}
