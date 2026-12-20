//! **Replaceable sample product domain:** projects.
//!
//! This module is sample source-owned code, not framework code. It exists so a
//! generated application boots with one working domain screen (list, create,
//! archive/unarchive, delete) that shows the conventions the `kit-*` modules
//! use. Delete `src/modules/projects.rs`, its `pub mod projects;` line in
//! `src/modules/mod.rs`, the `ProjectsServiceProvider` line in
//! `src/modules/product.rs`, the `projects` sample page, and
//! `database/migrations/2026_12_20_000080_create_projects_table.rs` when you
//! write your own first domain.
//!
//! What it demonstrates:
//!
//! - a provider that adds `KitCoreServiceProvider` and contributes to
//!   `NavigationRegistry` and `PageContractRegistry`;
//! - tenant-scoped SQL through `kit_core::tenancy::with_tenant_tx`, so
//!   `app.current_account_id` is bound and the table's row level security
//!   filters rows;
//! - permission checks per verb (`account.read` to list, `account.update` to
//!   mutate), matching the `kit-tenancy` role catalog where `owner` and `admin`
//!   hold `account.update` and `member` holds only `account.read`;
//! - one route set that answers Inertia `303 See Other` for form posts and JSON
//!   for programmatic callers, and never echoes a database error.
//!
//! Migrations are *not* registered here: `laravel::db::migrations!` in
//! `src/app.rs` scans `database/migrations`, so the sample migration is picked
//! up automatically.

use kit_core::inertia::NavItemDto;
use kit_core::provider::KitCoreServiceProvider;
use kit_core::registries::{NavigationRegistryExt, PageContractDef, PageContractRegistryExt};
use kit_core::tenancy::{AccountId, ActorContext, TenantContext, UserId, with_tenant_tx};
use laravel::container::Registrar;
use laravel::db;
use laravel::foundation::{Providers, ServiceProvider};
use laravel::http::{IntoResponse, Json, Request, Response, StatusCode};
use laravel::routing::{Params, Router};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

/// Module identifier for the sample domain.
pub const MODULE_ID: &str = "projects";
/// Inertia component rendered by `GET /projects`.
pub const COMPONENT_INDEX: &str = "Projects/Index";
/// Permission required to list projects.
pub const PERMISSION_READ: &str = "account.read";
/// Permission required to create, toggle, and delete projects.
pub const PERMISSION_MANAGE: &str = "account.update";
/// Where the sample screen lives and where mutations redirect to.
pub const ROUTE_PREFIX: &str = "/projects";

/// Maximum accepted project name length, matching the `projects.name` CHECK.
const MAX_NAME_CHARS: usize = 120;
/// Maximum accepted project description length, matching the column CHECK.
const MAX_DESCRIPTION_CHARS: usize = 500;
/// Hard cap on the rows `GET /projects` returns.
const LIST_LIMIT: i64 = 200;

/// Registers the sample domain with the application.
#[derive(Debug, Default, Clone, Copy)]
pub struct ProjectsServiceProvider;

impl ServiceProvider for ProjectsServiceProvider {
    fn providers(&self, providers: &mut Providers) {
        // `kit-core` owns the registries this provider writes into. Adding it
        // here is safe: nested providers deduplicate by type, so it still boots
        // exactly once when a generated module provider adds it too.
        providers.add(KitCoreServiceProvider);
    }

    fn register(&self, app: &mut Registrar) {
        app.navigation().register(NavItemDto::new(
            MODULE_ID,
            MODULE_ID,
            "Projects",
            ROUTE_PREFIX,
            "folder-kanban",
            Some(PERMISSION_READ.to_owned()),
            20,
        ));
        app.page_contracts().register(PageContractDef::new(
            COMPONENT_INDEX,
            "ProjectsIndexPageProps",
            MODULE_ID,
        ));
    }
}

/// One project, as the sample screen receives it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectDto {
    /// Project identifier (UUIDv7, formatted as a string).
    pub id: String,
    /// Account that owns the project.
    pub account_id: String,
    /// Display name.
    pub name: String,
    /// Optional longer description.
    pub description: Option<String>,
    /// `active` or `archived`.
    pub status: String,
    /// Creation timestamp, RFC 3339 in UTC.
    pub created_at: String,
    /// Last update timestamp, RFC 3339 in UTC.
    pub updated_at: String,
}

/// Props for the `Projects/Index` page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectsIndexPageProps {
    /// Every project visible in the active account, newest first.
    pub projects: Vec<ProjectDto>,
    /// Whether the actor may create, archive, and delete projects.
    pub can_manage: bool,
}

/// A `projects` row, mapped by column name.
///
/// Identifiers are selected as text and timestamps as RFC 3339 strings, so the
/// sample needs no type adapters beyond the columns it already declares.
#[derive(Debug, Clone, db::FromRow)]
struct ProjectRow {
    id: String,
    account_id: String,
    name: String,
    description: Option<String>,
    status: String,
    created_at: String,
    updated_at: String,
}

impl From<ProjectRow> for ProjectDto {
    fn from(row: ProjectRow) -> Self {
        Self {
            id: row.id,
            account_id: row.account_id,
            name: row.name,
            description: row.description,
            status: row.status,
            created_at: row.created_at,
            updated_at: row.updated_at,
        }
    }
}

/// Register the sample project routes.
///
/// Mount this inside the `web` group, after authentication and tenant
/// resolution, so `ActorContext` and `TenantContext` are request extensions.
pub fn register_web_routes(route: &mut Router) {
    route.get(ROUTE_PREFIX, list_projects);
    route.post(ROUTE_PREFIX, create_project);
    route.post(&format!("{ROUTE_PREFIX}/{{id}}/toggle"), toggle_project);
    route.patch(&format!("{ROUTE_PREFIX}/{{id}}/toggle"), toggle_project);
    route.delete(&format!("{ROUTE_PREFIX}/{{id}}"), delete_project);
}

/// The tenant and permission scope a handler works in.
struct RouteContext {
    account_id: AccountId,
    user_id: UserId,
    can_manage: bool,
}

/// Fail closed on a missing actor (`401`), a missing or mismatched tenant
/// (`403`), or a missing permission (`403`).
fn require_context(request: &Request, permission: &str) -> Result<RouteContext, Response> {
    let Some(actor) = request.extension::<ActorContext>() else {
        return Err(error_json(
            StatusCode::UNAUTHORIZED,
            "authentication required",
        ));
    };
    if !actor.is_authenticated() {
        return Err(error_json(
            StatusCode::UNAUTHORIZED,
            "authentication required",
        ));
    }
    let Some(user_id) = actor.user_id else {
        return Err(error_json(
            StatusCode::UNAUTHORIZED,
            "authentication required",
        ));
    };
    let Some(tenant) = request.extension::<TenantContext>() else {
        return Err(error_json(StatusCode::FORBIDDEN, "active account required"));
    };
    if tenant.user_id != user_id {
        return Err(error_json(StatusCode::FORBIDDEN, "forbidden"));
    }
    if actor.active_account_id != Some(tenant.account_id) {
        return Err(error_json(StatusCode::FORBIDDEN, "forbidden"));
    }
    if !actor.has_permission(permission) {
        return Err(error_json(StatusCode::FORBIDDEN, "forbidden"));
    }

    Ok(RouteContext {
        account_id: tenant.account_id,
        user_id,
        can_manage: actor.has_permission(PERMISSION_MANAGE),
    })
}

async fn list_projects(request: Request) -> Response {
    let context = match require_context(&request, PERMISSION_READ) {
        Ok(context) => context,
        Err(response) => return response,
    };

    match projects_for_account(context.account_id).await {
        Ok(projects) => laravel::inertia::render(
            COMPONENT_INDEX,
            ProjectsIndexPageProps {
                projects,
                can_manage: context.can_manage,
            },
        )
        .into_response(),
        Err(error) => internal_error(&error),
    }
}

async fn create_project(request: Request) -> Response {
    let context = match require_context(&request, PERMISSION_MANAGE) {
        Ok(context) => context,
        Err(response) => return response,
    };
    let input = match parse_body_map(&request) {
        Ok(input) => input,
        Err(response) => return response,
    };
    let name = match parse_name(&input) {
        Ok(name) => name,
        Err(message) => return error_json(StatusCode::UNPROCESSABLE_ENTITY, message),
    };
    let description = match parse_description(&input) {
        Ok(description) => description,
        Err(message) => return error_json(StatusCode::UNPROCESSABLE_ENTITY, message),
    };

    match insert_project(context.account_id, context.user_id, name, description).await {
        Ok(project) => {
            if is_inertia_request(&request) {
                inertia_redirect(ROUTE_PREFIX)
            } else {
                Json(json!({ "project": project }))
                    .into_response()
                    .with_status(StatusCode::CREATED)
            }
        }
        Err(error) => internal_error(&error),
    }
}

async fn toggle_project(Params(id): Params<String>, request: Request) -> Response {
    let context = match require_context(&request, PERMISSION_MANAGE) {
        Ok(context) => context,
        Err(response) => return response,
    };
    let Ok(project_id) = uuid::Uuid::parse_str(&id) else {
        return error_json(StatusCode::BAD_REQUEST, "invalid project id");
    };

    match toggle_status(context.account_id, project_id).await {
        Ok(Some(project)) => {
            if is_inertia_request(&request) {
                inertia_redirect(ROUTE_PREFIX)
            } else {
                Json(json!({ "project": project })).into_response()
            }
        }
        Ok(None) => error_json(StatusCode::NOT_FOUND, "project not found"),
        Err(error) => internal_error(&error),
    }
}

async fn delete_project(Params(id): Params<String>, request: Request) -> Response {
    let context = match require_context(&request, PERMISSION_MANAGE) {
        Ok(context) => context,
        Err(response) => return response,
    };
    let Ok(project_id) = uuid::Uuid::parse_str(&id) else {
        return error_json(StatusCode::BAD_REQUEST, "invalid project id");
    };

    match delete_by_id(context.account_id, project_id).await {
        Ok(true) => {
            if is_inertia_request(&request) {
                inertia_redirect(ROUTE_PREFIX)
            } else {
                Json(json!({ "deleted": true })).into_response()
            }
        }
        Ok(false) => error_json(StatusCode::NOT_FOUND, "project not found"),
        Err(error) => internal_error(&error),
    }
}

async fn projects_for_account(account_id: AccountId) -> laravel::Result<Vec<ProjectDto>> {
    let rows = with_tenant_tx(account_id, async move |tx| {
        db::query!(
            tx,
            "SELECT id::text AS id, account_id::text AS account_id, name, description, status, \
                    to_char(created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') AS created_at, \
                    to_char(updated_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') AS updated_at \
             FROM projects \
             ORDER BY projects.created_at DESC, projects.id DESC \
             LIMIT {LIST_LIMIT}"
        )
        .select_as::<ProjectRow>()
        .await
    })
    .await?;

    Ok(rows.into_iter().map(ProjectDto::from).collect())
}

async fn insert_project(
    account_id: AccountId,
    user_id: UserId,
    name: String,
    description: Option<String>,
) -> laravel::Result<ProjectDto> {
    let project_id = uuid::Uuid::now_v7();
    let account_uuid = account_id.as_uuid();
    let user_uuid = user_id.as_uuid();

    let row = with_tenant_tx(account_id, async move |tx| {
        db::query!(
            tx,
            "INSERT INTO projects (id, account_id, created_by_user_id, name, description) \
             VALUES ({project_id}, {account_uuid}, {user_uuid}, {name}, {description}) \
             RETURNING id::text AS id, account_id::text AS account_id, name, description, status, \
                       to_char(created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') AS created_at, \
                       to_char(updated_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') AS updated_at"
        )
        .insert_returning_as::<ProjectRow>()
        .await
    })
    .await?
    .ok_or_else(|| {
        laravel::abort_with(
            StatusCode::INTERNAL_SERVER_ERROR,
            "project insert returned no row",
        )
    })?;

    Ok(ProjectDto::from(row))
}

async fn toggle_status(
    account_id: AccountId,
    project_id: uuid::Uuid,
) -> laravel::Result<Option<ProjectDto>> {
    let account_uuid = account_id.as_uuid();
    let row = with_tenant_tx(account_id, async move |tx| {
        db::query!(
            tx,
            "UPDATE projects \
             SET status = CASE WHEN status = 'active' THEN 'archived' ELSE 'active' END, \
                 updated_at = now() \
             WHERE id = {project_id} AND account_id = {account_uuid} \
             RETURNING id::text AS id, account_id::text AS account_id, name, description, status, \
                       to_char(created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') AS created_at, \
                       to_char(updated_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') AS updated_at"
        )
        .update_returning_as::<ProjectRow>()
        .await
    })
    .await?;

    Ok(row.map(ProjectDto::from))
}

async fn delete_by_id(account_id: AccountId, project_id: uuid::Uuid) -> laravel::Result<bool> {
    let account_uuid = account_id.as_uuid();
    let deleted = with_tenant_tx(account_id, async move |tx| {
        db::query!(
            tx,
            "DELETE FROM projects WHERE id = {project_id} AND account_id = {account_uuid}"
        )
        .delete()
        .await
    })
    .await?;

    Ok(deleted > 0)
}

fn parse_body_map(request: &Request) -> Result<Map<String, Value>, Response> {
    request
        .parse::<Map<String, Value>>()
        .map_err(|_| error_json(StatusCode::BAD_REQUEST, "invalid request body"))
}

/// Read the required `name`: trimmed, 1 to [`MAX_NAME_CHARS`] characters.
fn parse_name(input: &Map<String, Value>) -> Result<String, &'static str> {
    let Some(Value::String(raw)) = input.get("name") else {
        return Err("name is required");
    };
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("name is required");
    }
    if trimmed.chars().count() > MAX_NAME_CHARS {
        return Err("name must be at most 120 characters");
    }

    Ok(trimmed.to_owned())
}

/// Read the optional `description`: trimmed, at most [`MAX_DESCRIPTION_CHARS`]
/// characters, and `None` when absent, null, or blank.
fn parse_description(input: &Map<String, Value>) -> Result<Option<String>, &'static str> {
    match input.get("description") {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(raw)) => {
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                return Ok(None);
            }
            if trimmed.chars().count() > MAX_DESCRIPTION_CHARS {
                return Err("description must be at most 500 characters");
            }
            Ok(Some(trimmed.to_owned()))
        }
        Some(_) => Err("description must be a string"),
    }
}

fn is_inertia_request(request: &Request) -> bool {
    request.header("x-inertia").is_some()
}

fn inertia_redirect(location: &str) -> Response {
    laravel::http::Redirect::to(location)
        .status(StatusCode::SEE_OTHER)
        .into_response()
}

fn error_json(status: StatusCode, message: &'static str) -> Response {
    (status, Json(json!({ "error": message }))).into_response()
}

/// Log the database error and answer with a body that never echoes it.
fn internal_error(error: &laravel::Error) -> Response {
    tracing::error!(error = %error, "projects request failed");
    error_json(StatusCode::INTERNAL_SERVER_ERROR, "internal projects error")
}
