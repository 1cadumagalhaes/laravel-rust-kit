use kit_core::{
    ActorContext, ModuleRegistry,
    tenancy::{AccountKind, AccountMode},
};
use laravel::http::{IntoResponse, Json, Redirect, Request, Response, StatusCode};
use laravel::inertia::{self, props};
use serde_json::json;

use crate::config::kit;

const AVAILABLE_TIMEZONES: &[&str] = &[
    "UTC",
    "America/Sao_Paulo",
    "America/New_York",
    "America/Chicago",
    "America/Los_Angeles",
    "Europe/London",
    "Europe/Lisbon",
    "Europe/Berlin",
    "Asia/Tokyo",
];

/// Renders the `Onboarding/Index` Inertia page.
pub async fn index(request: Request) -> Response {
    let Some(actor) = request.extension::<ActorContext>().cloned() else {
        return unauthenticated_response(&request);
    };
    if !actor.is_authenticated() {
        return unauthenticated_response(&request);
    }

    let has_tenancy = match laravel::resolve::<ModuleRegistry>().await {
        Ok(modules) => modules.contains("tenancy"),
        Err(_) => false,
    };

    let accounts = crate::modules::registered::list_actor_accounts(&actor).await;
    let has_organization = accounts
        .iter()
        .any(|account| account.kind == AccountKind::Organization);
    let projects_count = crate::modules::metrics::projects_count_for_actor(&actor).await;

    let mut available_locales = vec![kit::DEFAULT_LOCALE.to_owned()];
    if !available_locales
        .iter()
        .any(|locale| locale.eq_ignore_ascii_case("pt-BR"))
    {
        available_locales.push("pt-BR".to_owned());
    }
    let available_timezones: Vec<&'static str> = AVAILABLE_TIMEZONES.to_vec();

    let can_create_organization = kit::ACCOUNT_MODE != AccountMode::PersonalOnly && has_tenancy;
    let can_invite_members = kit::ACCOUNT_MODE != AccountMode::PersonalOnly
        && has_tenancy
        && actor.has_permission("members.invite");
    let can_create_projects =
        actor.active_account_id.is_some() && (!has_tenancy || actor.has_permission("account.update"));

    inertia::render(
        "Onboarding/Index",
        props! {
            user => actor.to_auth_user_dto(),
            availableLocales => available_locales,
            availableTimezones => available_timezones,
            hasOrganization => has_organization,
            projectsCount => projects_count,
            canCreateOrganization => can_create_organization,
            canInviteMembers => can_invite_members,
            canCreateProjects => can_create_projects,
        },
    )
    .into_response()
}

fn unauthenticated_response(request: &Request) -> Response {
    if request.wants_json() && request.header("x-inertia").is_none() {
        (
            StatusCode::UNAUTHORIZED,
            Json(json!({ "error": "authentication required" })),
        )
            .into_response()
    } else {
        Redirect::to("/login")
            .status(StatusCode::SEE_OTHER)
            .into_response()
    }
}
