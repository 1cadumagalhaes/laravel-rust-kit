use laravel::prelude::*;

use crate::http::handlers::{analytics, contact, onboarding, public_pages, seo, status, welcome};

pub fn routes(route: &mut Router) {
    route.get("/", welcome::show);
    route.get("/dashboard", welcome::dashboard);
    route.get("/analytics", analytics::index);
    route.get("/onboarding", onboarding::index);
    route.post(
        "/experiments/{key}/outcome",
        analytics::record_experiment_outcome,
    );
    route.get("/terms", public_pages::terms);
    route.get("/privacy", public_pages::privacy);
    route.get("/telemetry/config.json", public_pages::telemetry_config);
    route.get("/contact", contact::show);
    route.post("/contact", contact::submit);
    route.get("/status", status::show);
    route.get("/sitemap.xml", seo::sitemap_xml);
    route.get("/robots.txt", seo::robots_txt);
    crate::modules::chat::register_web_routes(route);
    crate::modules::projects::register_web_routes(route);

    route.fallback(async || laravel::abort(404));
}
