use laravel::config::database::{ConnectionConfig, Database};
use laravel::config::{self, Env};

/// The database section.
///
/// `DATABASE_URL` defines the default connection and the `DB_*` overrides refine
/// it. There is deliberately no fallback URL: a missing `DATABASE_URL` fails at
/// boot instead of silently pointing at a local database.
///
/// When `DATABASE_ADMIN_URL` is set, it is registered as the named `admin`
/// connection so privileged migrations (`migrate --database admin --force`) can
/// run separately from the least-privilege runtime role.
#[config::section]
fn database(env: &Env) -> Database {
    let mut database = Database::from_env(env);
    if let Some(admin_url) = env
        .get::<String>("DATABASE_ADMIN_URL")
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
    {
        database.add_connection("admin", ConnectionConfig::new(admin_url));
    }
    database
}
