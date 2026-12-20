//! Test application factory used by `#[laravel::test]`.
//!
//! The integration tests run against a real PostgreSQL database: `refresh_database`
//! migrates it once and every test rolls back its own transaction. Point
//! `DATABASE_URL` at a disposable database before running the suite.

use laravel::Application;
use laravel::foundation::ApplicationBuilder;

/// The test application builder.
pub fn configure() -> ApplicationBuilder {
    crate::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([
            ("APP_ENV", "testing"),
            ("APP_DEBUG", "true"),
            ("BCRYPT_ROUNDS", "4"),
            ("BROADCAST_CONNECTION", "discard"),
            ("CACHE_STORE", "memory"),
            ("INERTIA_SSR", "false"),
            ("MAIL_MAILER", "log"),
            // Traces must never leave the test process.
            ("OTEL_SDK_DISABLED", "true"),
            ("QUEUE_CONNECTION", "sync"),
            ("SESSION_DRIVER", "memory"),
        ])
        .refresh_database()
}

/// The test application.
#[must_use]
pub fn create() -> Application {
    configure().create()
}
