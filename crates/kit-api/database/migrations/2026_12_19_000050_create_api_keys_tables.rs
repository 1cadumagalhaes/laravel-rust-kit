//! Creates the API key and API key rate limit tables with UUIDv7 primary keys.

use laravel::db::Transaction;

/// Apply the initial API key schema migration.
///
/// # Errors
///
/// Returns a database error if any DDL statement fails.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query(
        "CREATE TABLE api_keys (
            id UUID PRIMARY KEY,
            account_id UUID NOT NULL,
            created_by_user_id UUID NOT NULL,
            name TEXT NOT NULL CHECK (char_length(btrim(name)) BETWEEN 1 AND 120),
            environment TEXT NOT NULL CHECK (environment IN ('live', 'test')),
            key_prefix TEXT NOT NULL UNIQUE CHECK (key_prefix ~ '^krk_(live|test)_[0-9a-f]{12}$'),
            key_hash TEXT NOT NULL UNIQUE CHECK (key_hash ~ '^[0-9a-f]{64}$'),
            scopes JSONB NOT NULL CHECK (jsonb_typeof(scopes) = 'array' AND jsonb_array_length(scopes) > 0),
            rate_limit_per_minute INTEGER CHECK (rate_limit_per_minute IS NULL OR rate_limit_per_minute > 0),
            expires_at TIMESTAMPTZ,
            last_used_at TIMESTAMPTZ,
            revoked_at TIMESTAMPTZ,
            revoked_by_user_id UUID,
            created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
            updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
            CONSTRAINT chk_api_keys_key_prefix_environment
                CHECK (key_prefix LIKE 'krk_' || environment || '_%')
        )",
    )
    .statement()
    .await?;

    tx.query(
        "CREATE INDEX idx_api_keys_account_created_at
            ON api_keys (account_id, created_at DESC)",
    )
    .statement()
    .await?;

    tx.query(
        "CREATE INDEX idx_api_keys_created_by_user_id
            ON api_keys (created_by_user_id)",
    )
    .statement()
    .await?;

    tx.query(
        "CREATE INDEX idx_api_keys_account_active
            ON api_keys (account_id)
            WHERE revoked_at IS NULL",
    )
    .statement()
    .await?;

    tx.query(
        "CREATE TABLE api_key_rate_limits (
            bucket_key TEXT NOT NULL,
            account_id UUID NOT NULL,
            window_start_epoch BIGINT NOT NULL CHECK (window_start_epoch >= 0),
            window_secs INTEGER NOT NULL CHECK (window_secs > 0),
            request_count INTEGER NOT NULL CHECK (request_count >= 0),
            updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
            PRIMARY KEY (bucket_key, window_start_epoch, window_secs)
        )",
    )
    .statement()
    .await?;

    tx.query(
        "CREATE INDEX idx_api_key_rate_limits_account_updated_at
            ON api_key_rate_limits (account_id, updated_at)",
    )
    .statement()
    .await?;

    Ok(())
}
