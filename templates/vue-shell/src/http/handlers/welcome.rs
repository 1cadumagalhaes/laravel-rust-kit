use kit_core::{ActorContext, ModuleRegistry, tenancy::AccountMode};
use laravel::http::Request;
use laravel::inertia::{self, Page, props};

use crate::config::kit;

/// The public landing page.
pub async fn show() -> Page {
    inertia::render(
        "Welcome",
        props! {
            canLogin => true,
            canRegister => true,
        },
    )
}

/// The signed-in dashboard.
///
/// The page itself reads the shell props that
/// `http::middleware::HandleInertiaRequests` shares on every response.
pub async fn dashboard(request: Request) -> Page {
    let actor = request
        .extension::<ActorContext>()
        .cloned()
        .unwrap_or_default();
    let (has_billing, has_tenancy) = match laravel::resolve::<ModuleRegistry>().await {
        Ok(modules) => (modules.contains("billing"), modules.contains("tenancy")),
        Err(_) => (false, false),
    };

    let can_access_billing = has_billing && actor.has_permission("billing.read");
    let can_access_organization_settings = kit::ACCOUNT_MODE != AccountMode::PersonalOnly
        && has_tenancy
        && actor.has_permission("account.read");
    let range = match query_param(request.uri().query(), "range") {
        Some("7d") => "7d",
        Some("90d") => "90d",
        _ => "30d",
    };
    let metrics = crate::modules::registered::dashboard_metrics_json(&actor, range).await;

    inertia::render(
        "Dashboard",
        props! {
            canAccessBilling => can_access_billing,
            canAccessOrganizationSettings => can_access_organization_settings,
            metrics => metrics,
        },
    )
}

fn query_param<'a>(query: Option<&'a str>, name: &str) -> Option<&'a str> {
    query?.split('&').find_map(|pair| {
        let (key, value) = pair.split_once('=')?;
        if key == name { Some(value) } else { None }
    })
}
