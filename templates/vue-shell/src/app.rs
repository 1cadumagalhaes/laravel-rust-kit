//! Application configuration: migrations, providers, routes, and middleware.

use laravel::foundation::{Application, ApplicationBuilder};
use laravel::inertia;

use crate::http::middleware::{HandleInertiaRequests, security_headers, tenant_span};
use crate::modules::AppModulesServiceProvider;
use crate::routes;

laravel::db::migrations!(fn migrations = "database/migrations");

/// Build the application.
///
/// Everything that differs per deployment (database, mailer, session, cache,
/// queue) comes from the environment through `src/config`. There is no
/// hard-coded or zero-byte `APP_KEY` fallback: `laravel-rust 0.4.0` initializes
/// its `Encrypter` lazily so `Application::encrypter()` returns `Err` when
/// `APP_KEY` is missing, encrypted cookie/session routes fail closed with `500`
/// and `0` `Set-Cookie` headers, and `compose.yaml` enforces
/// `${APP_KEY:?APP_KEY must be set}` at container boot.
pub fn configure() -> ApplicationBuilder {
    // Views, translations and compiled assets resolve against this path, so the
    // server never looks for `resources/views` under the directory it happened
    // to be started from.
    let base_path =
        std::env::var("APP_BASE_PATH").unwrap_or_else(|_| env!("CARGO_MANIFEST_DIR").to_owned());

    Application::configure()
        .with_env("APP_BASE_PATH", base_path)
        .with_migrations(migrations())
        .with_auth(crate::modules::registered::configure_auth)
        .with_config(|config, env| {
            // The kit-managed product name wins over the framework default.
            if config.app.name.is_empty() {
                config.app.name = env
                    .get::<String>("APP_NAME")
                    .unwrap_or_else(|| crate::config::kit::APP_NAME.to_owned());
            }

            crate::modules::registered::configure_app(config, env);
        })
        .with_providers(|providers| {
            // The generated module list: the application names the bundle, never
            // the individual modules.
            providers.add(AppModulesServiceProvider);
        })
        .with_routing(|routing, _| {
            // Raw-body billing webhook routes are mounted outside the `web`
            // group so they run without session or CSRF middleware.
            routing.routes(crate::modules::registered::register_public_routes);

            routing
                .web(|route| {
                    crate::modules::registered::register_web_routes(route);
                    routes::web::routes(route);
                })
                .api(routes::api::routes)
                .health("/up");

            // `/up` is liveness: the kernel answers it before routing and never
            // touches the database. `/ready` is readiness and checks the database.
            routing.routes(|route| {
                route.get("/ready", crate::http::handlers::health::ready);
            });
        })
        .with_middleware(|middleware, _| {
            // The default `web` group already carries `StartSession` and
            // `PreventRequestForgery` (the Inertia CSRF check). These run after
            // them, so the session and the tenant context are available.
            middleware.web(|web| {
                web.append(security_headers)
                    .append(crate::modules::registered::bridge_auth_middleware)
                    .append(tenant_span)
                    .append(inertia::middleware(HandleInertiaRequests));
            });
        })
}

/// Create the application.
#[must_use]
pub fn create() -> Application {
    configure().create()
}
