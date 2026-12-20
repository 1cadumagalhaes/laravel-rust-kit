use laravel::prelude::*;

use crate::http::handlers::welcome;

pub fn routes(route: &mut Router) {
    route.get("/", welcome::show);
    route.get("/dashboard", welcome::dashboard);

    route.fallback(async || laravel::abort(404));
}
