use laravel::prelude::*;

use crate::http::handlers::welcome;

pub fn routes(route: &mut Router) {
    route.get("/", welcome::show);
    route.get("/dashboard", welcome::dashboard);
    crate::modules::projects::register_web_routes(route);

    route.fallback(async || laravel::abort(404));
}
