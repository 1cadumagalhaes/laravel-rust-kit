//! Application configuration: providers, routes, and the Inertia middleware.

use kit_core::{ActorContext, ModuleRegistry, NavigationRegistry, SharedProps};
use laravel::config::database::{ConnectionConfig, Database};
use laravel::foundation::{Application, ApplicationBuilder};
use laravel::http::{Request, StatusCode};
use laravel::inertia::{self, IntoProps, Props};

use crate::modules::AppModulesServiceProvider;

/// Database used when `DATABASE_URL` is not set.
pub const DEFAULT_DATABASE_URL: &str = "postgres://laravel:laravel@127.0.0.1:55434/module_spike";

/// The URL the prototype serves at when `APP_URL` is not set.
pub const DEFAULT_APP_URL: &str = "http://127.0.0.1:18003";

/// A valid 32-byte key for local runs without an `.env` file.
///
/// Prototype only: a real application generates its key with `key:generate` and keeps it in
/// `.env`.
pub const DEVELOPMENT_APP_KEY: &str = "base64:MDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDA=";

/// Build the application.
pub fn configure() -> ApplicationBuilder {
    // Views, translations and the rest resolve against this path. Without it the server would
    // look for `resources/views` under the directory it happened to start in.
    let base_path = std::env::var("APP_BASE_PATH")
        .unwrap_or_else(|_| env!("CARGO_MANIFEST_DIR").to_owned());

    Application::configure()
        .with_env("APP_BASE_PATH", base_path)
        .with_config(|config, env| {
            let url = env
                .get::<String>("DATABASE_URL")
                .unwrap_or_else(|| DEFAULT_DATABASE_URL.to_owned());
            let database: &mut Database = &mut config.database;
            let name = database.default.clone();
            database.add_connection(name, ConnectionConfig::new(url));

            if config.app.name.is_empty() || config.app.name == "Laravel" {
                config.app.name = env
                    .get::<String>("APP_NAME")
                    .unwrap_or_else(|| "Module Spike".to_owned());
            }

            if config.app.key.is_none() {
                config.app.key = Some(DEVELOPMENT_APP_KEY.to_owned());
            }

            if config.app.url.is_empty() || config.app.url == "http://localhost" {
                config.app.url = env
                    .get::<String>("APP_URL")
                    .unwrap_or_else(|| DEFAULT_APP_URL.to_owned());
            }
        })
        .with_providers(|providers| {
            // The generated module list: the app names the bundle, never the modules.
            providers.add(AppModulesServiceProvider);
        })
        .with_routing(|routing, _config| {
            // `GET /health` answers `ok` outside the `web` group, so it needs no session.
            routing.routes(|route| {
                route.get("/health", health);
            });
        })
        .with_middleware(|middleware, _config| {
            // `TrustHosts` rejects any other `Host` with `400`, so the local addresses are trusted
            // explicitly. A deployment names its own hosts, or the `APP_URL` it is served at.
            middleware.trust_hosts(["127.0.0.1", "localhost"]);

            middleware.web(|web| {
                web.append(inertia::middleware(HandleInertiaRequests));
            });
        })
}

async fn health() -> &'static str {
    "ok"
}

/// Shares the shell's props with every Inertia page.
///
/// `navigation` is computed per request from the actor's permissions, so a module contributes one
/// navigation entry and the shell decides whether each actor sees it.
pub struct HandleInertiaRequests;

impl inertia::Middleware for HandleInertiaRequests {
    async fn share(&self, request: &Request) -> laravel::Result<Props> {
        let actor = ActorContext::from_request(request);

        let navigation = match laravel::resolve::<NavigationRegistry>().await {
            Ok(registry) => registry.visible_for(&actor),
            Err(_) => Vec::new(),
        };

        let installed_modules = match laravel::resolve::<ModuleRegistry>().await {
            Ok(registry) => registry.ids(),
            Err(_) => Vec::new(),
        };

        SharedProps {
            app_name: laravel::config().app.name.clone(),
            auth: actor.to_auth_user_props(),
            navigation,
            installed_modules,
        }
        .into_props()
        .map_err(|error| laravel::Error::new(StatusCode::INTERNAL_SERVER_ERROR, error))
    }
}
