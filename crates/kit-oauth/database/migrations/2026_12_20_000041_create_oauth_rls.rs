//! Enables fail-closed PostgreSQL 17 row-level security on the tenant-scoped
//! OAuth connection tables and installs `app_user` grants plus idempotent
//! foreign keys when the tenancy tables exist.

use laravel::db::Transaction;

const RLS_STATEMENTS: [&str; 6] = [
    "ALTER TABLE oauth_connections ENABLE ROW LEVEL SECURITY",
    "ALTER TABLE oauth_connections FORCE ROW LEVEL SECURITY",
    "CREATE POLICY tenant_isolation ON oauth_connections
        USING (account_id = NULLIF(current_setting('app.current_account_id', true), '')::uuid)
        WITH CHECK (account_id = NULLIF(current_setting('app.current_account_id', true), '')::uuid)",
    "ALTER TABLE oauth_states ENABLE ROW LEVEL SECURITY",
    "ALTER TABLE oauth_states FORCE ROW LEVEL SECURITY",
    "CREATE POLICY tenant_isolation ON oauth_states
        USING (account_id = NULLIF(current_setting('app.current_account_id', true), '')::uuid)
        WITH CHECK (account_id = NULLIF(current_setting('app.current_account_id', true), '')::uuid)",
];

/// Apply OAuth RLS policies, `app_user` grants, and conditional foreign keys.
///
/// # Errors
///
/// Returns a database error if any DDL or grant statement fails.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    for sql in RLS_STATEMENTS {
        tx.query(sql).statement().await?;
    }

    tx.query("REVOKE ALL ON oauth_connections, oauth_states FROM PUBLIC")
        .statement()
        .await?;

    tx.query(
        "DO $$
        BEGIN
            IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'app_user') THEN
                GRANT SELECT, INSERT, UPDATE, DELETE ON oauth_connections, oauth_states TO app_user;
            END IF;
        END
        $$",
    )
    .statement()
    .await?;

    tx.query(
        "DO $$
        BEGIN
            IF to_regclass('public.accounts') IS NOT NULL THEN
                IF NOT EXISTS (
                    SELECT 1 FROM pg_constraint WHERE conname = 'fk_oauth_connections_account_id'
                ) THEN
                    ALTER TABLE oauth_connections
                        ADD CONSTRAINT fk_oauth_connections_account_id
                        FOREIGN KEY (account_id) REFERENCES accounts(id) ON DELETE CASCADE;
                END IF;
                IF NOT EXISTS (
                    SELECT 1 FROM pg_constraint WHERE conname = 'fk_oauth_states_account_id'
                ) THEN
                    ALTER TABLE oauth_states
                        ADD CONSTRAINT fk_oauth_states_account_id
                        FOREIGN KEY (account_id) REFERENCES accounts(id) ON DELETE CASCADE;
                END IF;
            END IF;
            IF to_regclass('public.users') IS NOT NULL THEN
                IF NOT EXISTS (
                    SELECT 1 FROM pg_constraint WHERE conname = 'fk_oauth_connections_connected_by_user_id'
                ) THEN
                    ALTER TABLE oauth_connections
                        ADD CONSTRAINT fk_oauth_connections_connected_by_user_id
                        FOREIGN KEY (connected_by_user_id) REFERENCES users(id) ON DELETE SET NULL;
                END IF;
                IF NOT EXISTS (
                    SELECT 1 FROM pg_constraint WHERE conname = 'fk_oauth_states_user_id'
                ) THEN
                    ALTER TABLE oauth_states
                        ADD CONSTRAINT fk_oauth_states_user_id
                        FOREIGN KEY (user_id) REFERENCES users(id) ON DELETE CASCADE;
                END IF;
            END IF;
        END
        $$",
    )
    .statement()
    .await?;

    Ok(())
}
