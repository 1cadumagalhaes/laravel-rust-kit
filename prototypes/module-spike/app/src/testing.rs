//! Test application factory used by `#[laravel::test]`.
//!
//! The integration tests run against a real Postgres database. They connect to the database named
//! by `DATABASE_URL` and clean the module tables themselves; no per-test database is created, so
//! the suite needs no `CREATE DATABASE` privilege.

use laravel::Application;
use laravel::foundation::ApplicationBuilder;

/// The database the integration tests use.
#[must_use]
pub fn database_url() -> String {
    std::env::var("DATABASE_URL").unwrap_or_else(|_| crate::app::DEFAULT_DATABASE_URL.to_owned())
}

/// The test application builder.
pub fn configure() -> ApplicationBuilder {
    crate::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([
            ("APP_ENV", "testing"),
            ("APP_DEBUG", "true"),
            ("SESSION_DRIVER", "memory"),
            ("CACHE_STORE", "memory"),
            ("QUEUE_CONNECTION", "sync"),
            ("MAIL_MAILER", "log"),
            ("INERTIA_SSR", "false"),
            ("OTEL_SDK_DISABLED", "true"),
        ])
        .with_env("DATABASE_URL", database_url())
}

/// The test application.
#[must_use]
pub fn create() -> Application {
    configure().create()
}
