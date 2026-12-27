//! Application configuration: migrations, providers, routes, and middleware.

use laravel::foundation::{Application, ApplicationBuilder};
use laravel::inertia;

use crate::http::middleware::{HandleInertiaRequests, localize, security_headers, tenant_span};
use crate::modules::AppModulesServiceProvider;
use crate::routes;

/// The forwarded headers a proxy sets for this application when
/// `TRUSTED_FORWARDED_HEADERS` is unset, so a client cannot choose the host.
const DEFAULT_TRUSTED_FORWARDED_HEADERS: [&str; 2] = ["X-Forwarded-For", "X-Forwarded-Proto"];

/// The forwarded headers `laravel-rust` accepts in
/// `MiddlewareConfig::trust_forwarded_headers`, which panics on any other name.
const TRUSTABLE_FORWARDED_HEADERS: [&str; 6] = [
    "Forwarded",
    "X-Forwarded-For",
    "X-Forwarded-Host",
    "X-Forwarded-Port",
    "X-Forwarded-Prefix",
    "X-Forwarded-Proto",
];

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
            // Trusted proxies are opt-in: with `TRUSTED_PROXIES` unset or empty the
            // kernel trusts nobody and reads the client address the request
            // carries. Listing CIDRs, IPs or `*` makes the kernel believe the
            // `X-Forwarded-*` headers those proxies set, which is what a load
            // balancer in front of the application needs.
            trust_proxies_from_env(middleware);

            // The default `web` group already carries `StartSession` and
            // `PreventRequestForgery` (the Inertia CSRF check). These run after
            // them, so the session and the tenant context are available.
            middleware.web(|web| {
                web.append(security_headers)
                    .append(crate::modules::registered::bridge_auth_middleware)
                    // After the bridge, so the actor's saved locale and the
                    // session are both readable, and before anything renders.
                    .append(localize)
                    .append(tenant_span)
                    .append(inertia::middleware(HandleInertiaRequests));
            });
        })
}

/// Trust the proxies named by `TRUSTED_PROXIES`, if any.
///
/// The value is a comma-separated list of IP addresses, CIDR networks or `*` for
/// whatever proxy calls the application. `TRUSTED_FORWARDED_HEADERS` narrows the
/// headers those proxies may set; it defaults to `X-Forwarded-For` and
/// `X-Forwarded-Proto` so a client cannot pick the application's host.
///
/// Both values come from the environment, so a malformed one logs and leaves the
/// kernel trusting nobody instead of aborting the boot: a proxy misconfiguration
/// must not keep the application from starting.
fn trust_proxies_from_env(middleware: &mut laravel::http::MiddlewareConfig) {
    let proxies = std::env::var("TRUSTED_PROXIES")
        .ok()
        .map(|value| split_list(&value))
        .filter(|proxies| !proxies.is_empty());
    let Some(proxies) = proxies else {
        return;
    };

    if let Err(error) = middleware.try_trust_proxies(&proxies) {
        warn_boot(&format!(
            "TRUSTED_PROXIES is invalid ({error}); trusting no proxies"
        ));
        return;
    }

    let forwarded = std::env::var("TRUSTED_FORWARDED_HEADERS").ok();
    let (headers, ignored) = split_forwarded_headers(forwarded.as_deref());
    if let Some(ignored) = ignored {
        warn_boot(&format!(
            "TRUSTED_FORWARDED_HEADERS names unknown headers ({ignored}); ignoring them"
        ));
    }
    middleware.trust_forwarded_headers(&headers);
}

/// Report a startup problem on stderr.
///
/// `configure()` runs before the application installs its logger, so a
/// `tracing` event raised here is dropped. A proxy setting the kernel silently
/// ignored must still reach the container log, and stderr is where the server
/// writes it.
fn warn_boot(message: &str) {
    eprintln!("warning: {message}");
}

/// The comma-separated values of `raw`, without blanks.
fn split_list(raw: &str) -> Vec<String> {
    raw.split(',')
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(ToOwned::to_owned)
        .collect()
}

/// The headers to trust, and the names that were dropped because the framework
/// would reject them.
///
/// An unset or empty `raw`, or one naming no trustworthy header, trusts
/// [`DEFAULT_TRUSTED_FORWARDED_HEADERS`].
fn split_forwarded_headers(raw: Option<&str>) -> (Vec<String>, Option<String>) {
    let Some(raw) = raw.filter(|raw| !raw.trim().is_empty()) else {
        return (default_forwarded_headers(), None);
    };

    let mut headers = Vec::new();
    let mut ignored = Vec::new();
    for header in split_list(raw) {
        if TRUSTABLE_FORWARDED_HEADERS
            .iter()
            .any(|known| known.eq_ignore_ascii_case(&header))
        {
            headers.push(header);
        } else {
            ignored.push(header);
        }
    }

    if headers.is_empty() {
        return (default_forwarded_headers(), ignored_message(ignored));
    }

    (headers, ignored_message(ignored))
}

/// [`DEFAULT_TRUSTED_FORWARDED_HEADERS`] as owned strings.
fn default_forwarded_headers() -> Vec<String> {
    DEFAULT_TRUSTED_FORWARDED_HEADERS
        .map(ToOwned::to_owned)
        .to_vec()
}

/// The warning text for the header names that were dropped, if any.
fn ignored_message(ignored: Vec<String>) -> Option<String> {
    (!ignored.is_empty()).then(|| ignored.join(", "))
}

/// Create the application.
#[must_use]
pub fn create() -> Application {
    configure().create()
}
