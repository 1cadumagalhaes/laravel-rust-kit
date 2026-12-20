use laravel::config::database::Database;
use laravel::config::{self, Env};

/// The database section.
///
/// `DATABASE_URL` defines the default connection and the `DB_*` overrides refine
/// it. There is deliberately no fallback URL: a missing `DATABASE_URL` fails at
/// boot instead of silently pointing at a local database.
#[config::section]
fn database(env: &Env) -> Database {
    Database::from_env(env)
}
