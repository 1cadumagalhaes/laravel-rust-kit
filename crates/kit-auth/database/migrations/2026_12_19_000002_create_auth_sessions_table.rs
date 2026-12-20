//! Creates the auth session store and password reset token tables.
//!
//! The `sessions` table is declared by hand instead of `laravel::session_table!`
//! because the built-in macro uses a `BIGINT` `user_id`, while every auth user id
//! in this kit is a UUIDv7.

use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query(
        "CREATE TABLE IF NOT EXISTS sessions (
            id TEXT PRIMARY KEY,
            user_id UUID REFERENCES users(id) ON DELETE CASCADE,
            ip_address TEXT,
            user_agent TEXT,
            payload TEXT NOT NULL,
            last_activity TIMESTAMPTZ NOT NULL
        )",
    )
    .statement()
    .await?;

    tx.query("CREATE INDEX IF NOT EXISTS sessions_user_id_idx ON sessions (user_id)")
        .statement()
        .await?;
    tx.query("CREATE INDEX IF NOT EXISTS sessions_last_activity_idx ON sessions (last_activity)")
        .statement()
        .await?;

    tx.query(
        "CREATE TABLE IF NOT EXISTS password_reset_tokens (
            id UUID PRIMARY KEY,
            user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
            email TEXT NOT NULL,
            token_hash BYTEA NOT NULL UNIQUE,
            expires_at TIMESTAMPTZ NOT NULL,
            used_at TIMESTAMPTZ,
            created_at TIMESTAMPTZ NOT NULL DEFAULT now()
        )",
    )
    .statement()
    .await?;

    tx.query(
        "CREATE INDEX IF NOT EXISTS password_reset_tokens_user_idx
            ON password_reset_tokens (user_id, created_at DESC)",
    )
    .statement()
    .await?;
    tx.query(
        "CREATE INDEX IF NOT EXISTS password_reset_tokens_expiry_idx
            ON password_reset_tokens (expires_at) WHERE used_at IS NULL",
    )
    .statement()
    .await?;

    Ok(())
}
