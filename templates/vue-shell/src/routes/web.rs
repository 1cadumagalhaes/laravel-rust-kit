use laravel::prelude::*;

use crate::http::handlers::{analytics, onboarding, welcome};

pub fn routes(route: &mut Router) {
    route.get("/", welcome::show);
    route.get("/dashboard", welcome::dashboard);
    route.get("/analytics", analytics::index);
    route.get("/onboarding", onboarding::index);
    route.post(
        "/experiments/{key}/outcome",
        analytics::record_experiment_outcome,
    );
    if crate::config::kit::FRONTEND == "vue" {
        crate::modules::chat::register_web_routes(route);
    }
    crate::modules::projects::register_web_routes(route);

    route.fallback(async || laravel::abort(404));
}
