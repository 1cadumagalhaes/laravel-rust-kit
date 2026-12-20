//! Enables fail-closed PostgreSQL 17 RLS on API key tables and installs the
//! narrow `SECURITY DEFINER` key prefix resolver used before tenant GUC binding.

use laravel::db::Transaction;

const RLS_STATEMENTS: [&str; 6] = [
    "ALTER TABLE api_keys ENABLE ROW LEVEL SECURITY",
    "ALTER TABLE api_keys FORCE ROW LEVEL SECURITY",
    "CREATE POLICY tenant_isolation ON api_keys
        USING (account_id = NULLIF(current_setting('app.current_account_id', true), '')::uuid)
        WITH CHECK (account_id = NULLIF(current_setting('app.current_account_id', true), '')::uuid)",
    "ALTER TABLE api_key_rate_limits ENABLE ROW LEVEL SECURITY",
    "ALTER TABLE api_key_rate_limits FORCE ROW LEVEL SECURITY",
    "CREATE POLICY tenant_isolation ON api_key_rate_limits
        USING (account_id = NULLIF(current_setting('app.current_account_id', true), '')::uuid)
        WITH CHECK (account_id = NULLIF(current_setting('app.current_account_id', true), '')::uuid)",
];

/// Apply API key RLS policies, the prefix resolver function, and `app_user` grants.
///
/// # Errors
///
/// Returns a database error if any DDL or grant statement fails.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    for sql in RLS_STATEMENTS {
        tx.query(sql).statement().await?;
    }

    tx.query(
        "CREATE FUNCTION api_resolve_key_by_prefix(p_key_prefix TEXT)
        RETURNS TABLE (
            id UUID,
            account_id UUID,
            created_by_user_id UUID,
            name TEXT,
            environment TEXT,
            key_prefix TEXT,
            key_hash TEXT,
            scopes JSONB,
            rate_limit_per_minute INTEGER,
            expires_at TIMESTAMPTZ,
            last_used_at TIMESTAMPTZ,
            revoked_at TIMESTAMPTZ,
            revoked_by_user_id UUID,
            created_at TIMESTAMPTZ
        )
        LANGUAGE sql
        STABLE
        SECURITY DEFINER
        SET search_path = pg_catalog, public
        AS $$
            SELECT k.id,
                   k.account_id,
                   k.created_by_user_id,
                   k.name,
                   k.environment,
                   k.key_prefix,
                   k.key_hash,
                   k.scopes,
                   k.rate_limit_per_minute,
                   k.expires_at,
                   k.last_used_at,
                   k.revoked_at,
                   k.revoked_by_user_id,
                   k.created_at
            FROM public.api_keys AS k
            WHERE k.key_prefix = p_key_prefix
            LIMIT 1
        $$",
    )
    .statement()
    .await?;

    tx.query("REVOKE ALL ON FUNCTION api_resolve_key_by_prefix(TEXT) FROM PUBLIC")
        .statement()
        .await?;

    tx.query("REVOKE ALL ON api_keys, api_key_rate_limits FROM PUBLIC")
        .statement()
        .await?;

    tx.query(
        "DO $$
        BEGIN
            IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'app_user') THEN
                GRANT SELECT, INSERT, UPDATE, DELETE ON api_keys, api_key_rate_limits TO app_user;
                GRANT EXECUTE ON FUNCTION api_resolve_key_by_prefix(TEXT) TO app_user;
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
                    SELECT 1 FROM pg_constraint WHERE conname = 'fk_api_keys_account_id'
                ) THEN
                    ALTER TABLE api_keys
                        ADD CONSTRAINT fk_api_keys_account_id
                        FOREIGN KEY (account_id) REFERENCES accounts(id) ON DELETE CASCADE;
                END IF;
                IF NOT EXISTS (
                    SELECT 1 FROM pg_constraint WHERE conname = 'fk_api_key_rate_limits_account_id'
                ) THEN
                    ALTER TABLE api_key_rate_limits
                        ADD CONSTRAINT fk_api_key_rate_limits_account_id
                        FOREIGN KEY (account_id) REFERENCES accounts(id) ON DELETE CASCADE;
                END IF;
            END IF;
            IF to_regclass('public.users') IS NOT NULL THEN
                IF NOT EXISTS (
                    SELECT 1 FROM pg_constraint WHERE conname = 'fk_api_keys_created_by_user_id'
                ) THEN
                    ALTER TABLE api_keys
                        ADD CONSTRAINT fk_api_keys_created_by_user_id
                        FOREIGN KEY (created_by_user_id) REFERENCES users(id) ON DELETE CASCADE;
                END IF;
                IF NOT EXISTS (
                    SELECT 1 FROM pg_constraint WHERE conname = 'fk_api_keys_revoked_by_user_id'
                ) THEN
                    ALTER TABLE api_keys
                        ADD CONSTRAINT fk_api_keys_revoked_by_user_id
                        FOREIGN KEY (revoked_by_user_id) REFERENCES users(id) ON DELETE SET NULL;
                END IF;
            END IF;
        END
        $$",
    )
    .statement()
    .await?;

    Ok(())
}
