//! Embedded PostgreSQL migrations, role bootstrap, and migration runner.
//!
//! Migration SQL is embedded at compile time via [`TENANCY_MIGRATIONS`].
//! [`bootstrap_postgres_roles`] creates (or updates) the canonical
//! `migrator_admin` (BYPASSRLS) and `app_user` (NOBYPASSRLS) roles, and
//! [`run_migrations`] applies every embedded migration exactly once through the
//! `kit_tenancy_migrations` ledger table.

use std::fmt;

use laravel::config::database::{ConnectionConfig, Database as DatabaseConfig};
use laravel::db::{self, AssertSqlSafe};

/// Canonical migrator role name targeted by the embedded migration DDL.
pub const CANONICAL_MIGRATOR_ROLE: &str = "migrator_admin";
/// Canonical runtime role name targeted by the embedded migration DDL.
pub const CANONICAL_APP_ROLE: &str = "app_user";
/// Canonical schema targeted by the embedded migration DDL.
pub const CANONICAL_SCHEMA: &str = "public";

/// One embedded SQL migration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EmbeddedMigration {
    /// Stable migration name recorded in `kit_tenancy_migrations.name`.
    pub name: &'static str,
    /// Raw SQL split into statements by `-- @statement` markers.
    pub sql: &'static str,
}

/// Embedded tenancy migrations in apply order.
pub const TENANCY_MIGRATIONS: [EmbeddedMigration; 2] = [
    EmbeddedMigration {
        name: "0001_create_tenancy_tables",
        sql: include_str!("../migrations/0001_create_tenancy_tables.sql"),
    },
    EmbeddedMigration {
        name: "0002_create_rbac_tables",
        sql: include_str!("../migrations/0002_create_rbac_tables.sql"),
    },
];

/// PostgreSQL role and schema configuration for tenancy bootstrapping.
///
/// `Debug` redacts both passwords.
///
/// [`Default`] uses the hardcoded passwords `migrator_pass` and `app_pass`
/// for local development and tests only; production callers must pass
/// explicit secrets via [`with_migrator_password`](Self::with_migrator_password)
/// and [`with_app_password`](Self::with_app_password).
#[derive(Clone, PartialEq, Eq)]
pub struct PostgresRoleConfig {
    /// Login role that owns the schema and runs migrations (`BYPASSRLS`).
    pub migrator_role: String,
    /// Password for [`migrator_role`](Self::migrator_role).
    pub migrator_password: String,
    /// Least-privilege runtime login role (`NOBYPASSRLS NOINHERIT`).
    pub app_role: String,
    /// Password for [`app_role`](Self::app_role).
    pub app_password: String,
    /// Schema that owns every tenancy table and function.
    pub schema: String,
}

impl fmt::Debug for PostgresRoleConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PostgresRoleConfig")
            .field("migrator_role", &self.migrator_role)
            .field("migrator_password", &"[redacted]")
            .field("app_role", &self.app_role)
            .field("app_password", &"[redacted]")
            .field("schema", &self.schema)
            .finish()
    }
}

/// Local development and test defaults only.
///
/// The hardcoded `migrator_pass` / `app_pass` passwords must never be used in
/// production; pass explicit secrets through
/// [`with_migrator_password`](PostgresRoleConfig::with_migrator_password) and
/// [`with_app_password`](PostgresRoleConfig::with_app_password).
impl Default for PostgresRoleConfig {
    fn default() -> Self {
        Self {
            migrator_role: CANONICAL_MIGRATOR_ROLE.to_owned(),
            migrator_password: "migrator_pass".to_owned(),
            app_role: CANONICAL_APP_ROLE.to_owned(),
            app_password: "app_pass".to_owned(),
            schema: CANONICAL_SCHEMA.to_owned(),
        }
    }
}

impl PostgresRoleConfig {
    /// Set the migrator role name.
    #[must_use]
    pub fn with_migrator_role(mut self, role: impl Into<String>) -> Self {
        self.migrator_role = role.into();
        self
    }

    /// Set the migrator password.
    #[must_use]
    pub fn with_migrator_password(mut self, password: impl Into<String>) -> Self {
        self.migrator_password = password.into();
        self
    }

    /// Set the runtime application role name.
    #[must_use]
    pub fn with_app_role(mut self, role: impl Into<String>) -> Self {
        self.app_role = role.into();
        self
    }

    /// Set the runtime application password.
    #[must_use]
    pub fn with_app_password(mut self, password: impl Into<String>) -> Self {
        self.app_password = password.into();
        self
    }

    /// Set the schema name.
    #[must_use]
    pub fn with_schema(mut self, schema: impl Into<String>) -> Self {
        self.schema = schema.into();
        self
    }

    /// Validate role names, schema name, and passwords before interpolating
    /// them into DDL.
    ///
    /// # Errors
    ///
    /// Returns a Laravel error when a role or schema name is not a safe
    /// unquoted PostgreSQL identifier, when a password is empty or contains a
    /// single quote, backslash, or control character, or when the two role
    /// names are equal.
    pub fn validate(&self) -> laravel::Result<()> {
        validate_identifier("migrator_role", &self.migrator_role)?;
        validate_identifier("app_role", &self.app_role)?;
        validate_identifier("schema", &self.schema)?;
        validate_password("migrator_password", &self.migrator_password)?;
        validate_password("app_password", &self.app_password)?;
        if self.migrator_role == self.app_role {
            return Err(laravel::Error::msg(
                "migrator_role and app_role must be distinct roles",
            ));
        }
        Ok(())
    }
}

/// Validate a PostgreSQL identifier before it is interpolated into DDL.
fn validate_identifier(field: &str, value: &str) -> laravel::Result<()> {
    let bytes = value.as_bytes();
    let valid = !bytes.is_empty()
        && bytes.len() <= 63
        && (bytes[0].is_ascii_lowercase() || bytes[0] == b'_')
        && bytes[1..].iter().all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || *byte == b'_'
        });
    if valid {
        Ok(())
    } else {
        Err(laravel::Error::msg(format!(
            "invalid PostgreSQL identifier for {field}: must match ^[a-z_][a-z0-9_]{{0,62}}$"
        )))
    }
}

/// Validate a password literal interpolated into `CREATE`/`ALTER ROLE`.
fn validate_password(field: &str, value: &str) -> laravel::Result<()> {
    if value.is_empty()
        || value
            .chars()
            .any(|character| character.is_control() || character == '\'' || character == '\\')
    {
        return Err(laravel::Error::msg(format!(
            "invalid PostgreSQL password for {field}: must be non-empty without single quotes, backslashes, or control characters"
        )));
    }
    Ok(())
}

fn on_demand_connection(url: &str) -> laravel::Result<db::Connection> {
    let manager = db::DatabaseManager::new(&DatabaseConfig::default(), ".");
    manager.connect(ConnectionConfig::new(url))
}

async fn ensure_role(
    connection: &db::Connection,
    role: &str,
    password: &str,
    bypass_rls: bool,
) -> laravel::Result<()> {
    let role_name = role.to_owned();
    let existing = db::query!(
        connection,
        "SELECT count(*) AS role_count FROM pg_roles WHERE rolname = {role_name}"
    )
    .scalar::<i64>()
    .await?
    .unwrap_or(0);

    let options = if bypass_rls {
        "LOGIN NOSUPERUSER BYPASSRLS"
    } else {
        "LOGIN NOSUPERUSER NOBYPASSRLS NOINHERIT"
    };
    let sql = if existing == 0 {
        format!("CREATE ROLE {role} {options} PASSWORD '{password}'")
    } else {
        format!("ALTER ROLE {role} WITH {options} PASSWORD '{password}'")
    };
    connection.query(AssertSqlSafe(sql)).statement().await?;
    Ok(())
}

/// Create or update the migrator and runtime roles and recreate the schema.
///
/// Connects as a superuser using `superuser_connection`. The migrator role is
/// created with `LOGIN NOSUPERUSER BYPASSRLS` so migrations and the
/// `SECURITY DEFINER` membership helpers bypass tenant RLS; the application
/// role is created with `LOGIN NOSUPERUSER NOBYPASSRLS NOINHERIT` and the
/// migrator role is revoked from it. When `reset_schema` is `true`, the
/// configured schema (normally `public`) is dropped with `CASCADE` and
/// recreated owned by the migrator role.
///
/// The embedded migration DDL grants target the canonical role names
/// `migrator_admin` and `app_user` and the canonical schema `public`, so this
/// function rejects any other names after validating them.
///
/// # Errors
///
/// Returns a Laravel error when validation fails, when the names are not the
/// canonical DDL targets, or when any role/schema DDL statement fails.
pub async fn bootstrap_postgres_roles(
    superuser_connection: &str,
    config: &PostgresRoleConfig,
    reset_schema: bool,
) -> laravel::Result<()> {
    config.validate()?;

    if config.migrator_role != CANONICAL_MIGRATOR_ROLE
        || config.app_role != CANONICAL_APP_ROLE
        || config.schema != CANONICAL_SCHEMA
    {
        return Err(laravel::Error::msg(format!(
            "embedded tenancy migrations target canonical roles `{CANONICAL_MIGRATOR_ROLE}`/`{CANONICAL_APP_ROLE}` and schema `{CANONICAL_SCHEMA}`; got roles `{}`/`{}` and schema `{}`",
            config.migrator_role, config.app_role, config.schema
        )));
    }

    let connection = on_demand_connection(superuser_connection)?;

    ensure_role(
        &connection,
        &config.migrator_role,
        &config.migrator_password,
        true,
    )
    .await?;
    ensure_role(
        &connection,
        &config.app_role,
        &config.app_password,
        false,
    )
    .await?;

    let revoke_membership = format!("REVOKE {} FROM {}", config.migrator_role, config.app_role);
    connection
        .query(AssertSqlSafe(revoke_membership))
        .statement()
        .await?;

    if reset_schema {
        let drop_schema = format!("DROP SCHEMA IF EXISTS {} CASCADE", config.schema);
        connection
            .query(AssertSqlSafe(drop_schema))
            .statement()
            .await?;
        let create_schema = format!(
            "CREATE SCHEMA {} AUTHORIZATION {}",
            config.schema, config.migrator_role
        );
        connection
            .query(AssertSqlSafe(create_schema))
            .statement()
            .await?;
    } else {
        let create_schema = format!(
            "CREATE SCHEMA IF NOT EXISTS {} AUTHORIZATION {}",
            config.schema, config.migrator_role
        );
        connection
            .query(AssertSqlSafe(create_schema))
            .statement()
            .await?;
        let alter_schema = format!(
            "ALTER SCHEMA {} OWNER TO {}",
            config.schema, config.migrator_role
        );
        connection
            .query(AssertSqlSafe(alter_schema))
            .statement()
            .await?;
    }

    Ok(())
}

/// Split an embedded migration into single SQL statements.
fn split_statements(sql: &str) -> Vec<String> {
    sql.split("\n-- @statement\n")
        .filter_map(|chunk| {
            let cleaned = chunk
                .lines()
                .filter(|line| !line.trim_start().starts_with("--"))
                .collect::<Vec<_>>()
                .join("\n");
            let statement = cleaned.trim().trim_end_matches(';').trim();
            if statement.is_empty() {
                None
            } else {
                Some(statement.to_owned())
            }
        })
        .collect()
}

/// Apply one embedded migration's statements inside the caller's transaction.
///
/// Each statement split from [`EmbeddedMigration::sql`] on `-- @statement`
/// markers runs on `tx`, so the migration ledger and the tenant migration
/// itself commit atomically through `laravel::db::migrations!()`.
///
/// # Errors
///
/// Returns a Laravel error when any statement fails.
pub async fn apply_embedded_migration(
    tx: &mut laravel::db::Transaction<'_>,
    migration: &EmbeddedMigration,
) -> laravel::Result<()> {
    for statement in split_statements(migration.sql) {
        tx.query(AssertSqlSafe(statement)).statement().await?;
    }
    Ok(())
}

/// Apply every embedded tenancy migration that has not yet been recorded in
/// `kit_tenancy_migrations`, in order, returning the newly applied names.
///
/// Connect as the canonical `migrator_admin` role so every created table,
/// function, and the `kit_tenancy_migrations` ledger itself are owned by the
/// migrator and stay inaccessible to `app_user`. Each migration and its ledger
/// row commit in a single transaction. Calling the function again skips
/// already-applied migrations.
///
/// # Errors
///
/// Returns a Laravel error when the ledger table cannot be created or read, or
/// when any migration statement fails (the migration's transaction rolls back).
pub async fn run_migrations(admin_connection: &str) -> laravel::Result<Vec<&'static str>> {
    let connection = on_demand_connection(admin_connection)?;

    connection
        .query(
            "CREATE TABLE IF NOT EXISTS kit_tenancy_migrations (
                name TEXT PRIMARY KEY,
                applied_at TIMESTAMPTZ NOT NULL DEFAULT now()
            )",
        )
        .statement()
        .await?;
    connection
        .query("REVOKE ALL ON kit_tenancy_migrations FROM PUBLIC")
        .statement()
        .await?;

    #[derive(db::FromRow)]
    struct AppliedMigrationRow {
        name: String,
    }

    let applied: Vec<String> = db::query!(
        &connection,
        "SELECT name FROM kit_tenancy_migrations ORDER BY name"
    )
    .select_as::<AppliedMigrationRow>()
    .await?
    .into_iter()
    .map(|row| row.name)
    .collect();

    let mut applied_now = Vec::new();
    for migration in TENANCY_MIGRATIONS {
        if applied.iter().any(|name| name == migration.name) {
            continue;
        }
        let name = migration.name.to_owned();
        let migration_name = migration.name;
        connection
            .transaction(async move |tx| {
                apply_embedded_migration(tx, &migration).await?;
                db::query!(
                    tx,
                    "INSERT INTO kit_tenancy_migrations (name) VALUES ({name})"
                )
                .insert()
                .await?;
                Ok::<(), laravel::Error>(())
            })
            .await?;
        applied_now.push(migration_name);
    }

    Ok(applied_now)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_migrations_are_registered_in_order() {
        assert_eq!(TENANCY_MIGRATIONS.len(), 2);
        assert_eq!(TENANCY_MIGRATIONS[0].name, "0001_create_tenancy_tables");
        assert_eq!(TENANCY_MIGRATIONS[1].name, "0002_create_rbac_tables");
        let statements_0001 = split_statements(TENANCY_MIGRATIONS[0].sql);
        let statements_0002 = split_statements(TENANCY_MIGRATIONS[1].sql);
        assert!(statements_0001.len() >= 20, "{}", statements_0001.len());
        assert!(statements_0002.len() >= 20, "{}", statements_0002.len());
        for (migration, statements) in [
            (TENANCY_MIGRATIONS[0], &statements_0001),
            (TENANCY_MIGRATIONS[1], &statements_0002),
        ] {
            assert!(!migration.sql.contains("ON ALL TABLES"), "{}", migration.name);
            for statement in statements {
                assert!(!statement.is_empty(), "{}", migration.name);
                assert!(!statement.ends_with(';'), "{statement}");
                assert!(!statement.trim_start().starts_with("--"), "{statement}");
            }
            assert!(migration.sql.contains("FORCE ROW LEVEL SECURITY"));
            assert!(migration.sql.contains("TO app_user"));
        }
    }

    #[test]
    fn migrations_protect_ledger_and_rbac_global_roles() {
        let tenancy = TENANCY_MIGRATIONS[0].sql;
        assert!(tenancy.contains("REVOKE ALL ON SCHEMA public FROM PUBLIC"));
        assert!(tenancy.contains("GRANT USAGE ON SCHEMA public TO app_user"));
        assert!(tenancy.contains("GRANT USAGE, CREATE ON SCHEMA public TO migrator_admin"));
        assert!(tenancy.contains("token_hash"));
        assert!(tenancy.contains("uq_accounts_one_personal_per_user"));
        assert!(tenancy.contains("idx_account_memberships_user_id"));
        assert!(tenancy.contains("idx_account_invitations_account_email"));
        assert!(tenancy.contains("CREATE FUNCTION app_account_role"));
        assert!(tenancy.contains("CREATE FUNCTION app_user_memberships"));
        assert!(tenancy.contains("GRANT EXECUTE ON FUNCTION app_account_role(uuid, uuid) TO app_user"));
        assert!(tenancy.contains("GRANT EXECUTE ON FUNCTION app_user_memberships(uuid) TO app_user"));
        assert!(
            tenancy.contains(
                "REVOKE ALL ON users, accounts, account_memberships, account_invitations FROM PUBLIC"
            )
        );
        let tenancy_statements = split_statements(tenancy).join("\n");
        assert!(!tenancy_statements.contains("kit_tenancy_migrations"));

        let rbac = TENANCY_MIGRATIONS[1].sql;
        assert!(rbac.contains("account_id UUID NOT NULL REFERENCES accounts(id) ON DELETE CASCADE"));
        assert!(rbac.contains("UNIQUE (id, account_id)"));
        assert!(rbac.contains(
            "FOREIGN KEY (role_id, account_id) REFERENCES roles(id, account_id) ON DELETE CASCADE"
        ));
        assert!(rbac.contains("CREATE TABLE model_has_roles (\n    role_id UUID NOT NULL,"));
        assert!(!rbac.contains(
            "CREATE TABLE model_has_roles (\n    role_id UUID NOT NULL REFERENCES roles(id)"
        ));
        assert!(rbac.contains("idx_role_has_permissions_role_id"));
        assert!(rbac.contains("CREATE POLICY tenant_isolation ON role_has_permissions"));
        assert!(rbac.contains("FROM public.roles AS r"));
        assert!(!rbac.contains("ON ALL TABLES"));
        let rbac_statements = split_statements(rbac).join("\n");
        assert!(!rbac_statements.contains("kit_tenancy_migrations"));
    }

    #[test]
    fn every_tenant_table_enables_and_forces_row_level_security() {
        let all_sql = TENANCY_MIGRATIONS
            .iter()
            .map(|migration| migration.sql)
            .collect::<Vec<_>>()
            .join("\n");

        // `ENABLE` alone is bypassed by the table owner (`migrator_admin`), so
        // every tenant table needs `FORCE` as well; a table with a policy but no
        // `ENABLE` (the Slice 1 `role_has_permissions` gap) has no RLS at all.
        for table in [
            "account_memberships",
            "account_invitations",
            "roles",
            "role_has_permissions",
            "model_has_roles",
            "model_has_permissions",
        ] {
            for statement in [
                format!("ALTER TABLE {table} ENABLE ROW LEVEL SECURITY"),
                format!("ALTER TABLE {table} FORCE ROW LEVEL SECURITY"),
                format!("CREATE POLICY tenant_isolation ON {table}"),
            ] {
                assert!(all_sql.contains(&statement), "missing `{statement}`");
            }
        }
    }

    #[test]
    fn split_statements_strips_comments_and_trailing_semicolon() {
        let sql = "-- header comment\n\n-- @statement\nCREATE TABLE a (\n    id int\n);\n-- another comment\n\n-- @statement\nSELECT 1;\n";
        let statements = split_statements(sql);
        assert_eq!(
            statements,
            vec![
                "CREATE TABLE a (\n    id int\n)".to_owned(),
                "SELECT 1".to_owned(),
            ]
        );
    }

    #[test]
    fn role_config_debug_redacts_passwords() {
        let config = PostgresRoleConfig::default()
            .with_migrator_password("s3cr3t-migrator")
            .with_app_password("s3cr3t-app");
        let debug = format!("{config:?}");
        assert!(debug.contains("migrator_admin"), "{debug}");
        assert!(debug.contains("app_user"), "{debug}");
        assert!(debug.contains("migrator_password: \"[redacted]\""), "{debug}");
        assert!(debug.contains("app_password: \"[redacted]\""), "{debug}");
        assert!(!debug.contains("s3cr3t-migrator"), "{debug}");
        assert!(!debug.contains("s3cr3t-app"), "{debug}");
        let defaults = PostgresRoleConfig::default();
        assert_eq!(defaults.migrator_role, CANONICAL_MIGRATOR_ROLE);
        assert_eq!(defaults.migrator_password, "migrator_pass");
        assert_eq!(defaults.app_role, CANONICAL_APP_ROLE);
        assert_eq!(defaults.app_password, "app_pass");
        assert_eq!(defaults.schema, CANONICAL_SCHEMA);
    }

    #[test]
    fn role_config_builders_and_validation() {
        let config = PostgresRoleConfig::default();
        assert!(config.validate().is_ok());

        let custom = PostgresRoleConfig::default()
            .with_migrator_role("owner_role")
            .with_migrator_password("other pass")
            .with_app_role("runtime_role")
            .with_app_password("runtime pass")
            .with_schema("tenancy");
        assert!(custom.validate().is_ok());
        assert_eq!(custom.migrator_role, "owner_role");
        assert_eq!(custom.app_role, "runtime_role");
        assert_eq!(custom.schema, "tenancy");

        let same_roles = PostgresRoleConfig::default().with_app_role(CANONICAL_MIGRATOR_ROLE);
        assert!(same_roles.validate().is_err());
    }

    #[test]
    fn role_config_rejects_injection_identifiers_and_unsafe_passwords() {
        for injection in [
            "app_user; DROP TABLE users",
            "app_user--",
            "app user",
            "app-user",
            "AppUser",
            "app'user",
            "",
            &"a".repeat(64),
        ] {
            assert!(
                PostgresRoleConfig::default()
                    .with_migrator_role(injection)
                    .validate()
                    .is_err(),
                "migrator_role should reject {injection:?}"
            );
            assert!(
                PostgresRoleConfig::default()
                    .with_app_role(injection)
                    .validate()
                    .is_err(),
                "app_role should reject {injection:?}"
            );
            assert!(
                PostgresRoleConfig::default()
                    .with_schema(injection)
                    .validate()
                    .is_err(),
                "schema should reject {injection:?}"
            );
        }
        for password in [
            "",
            "bad'password",
            "bad\\password",
            "line\nbreak",
            "line\rbreak",
            "tab\there",
        ] {
            assert!(
                PostgresRoleConfig::default()
                    .with_migrator_password(password)
                    .validate()
                    .is_err(),
                "migrator_password should reject {password:?}"
            );
            assert!(
                PostgresRoleConfig::default()
                    .with_app_password(password)
                    .validate()
                    .is_err(),
                "app_password should reject {password:?}"
            );
        }
    }

    #[test]
    fn role_config_rejects_backslash_in_password() {
        for config in [
            PostgresRoleConfig::default().with_migrator_password("bad\\password"),
            PostgresRoleConfig::default().with_app_password("bad\\password"),
        ] {
            let error = config.validate().expect_err("backslash must be rejected");
            assert!(error.to_string().contains("backslash"), "{error}");
        }
    }
}
