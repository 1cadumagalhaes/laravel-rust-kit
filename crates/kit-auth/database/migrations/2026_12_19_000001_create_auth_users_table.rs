//! Creates the shared `users` table and auth-only user columns.
//!
//! The base table uses only `id`, `email`, `name`, and `created_at` so it
//! interoperates with the tenancy migration regardless of which one runs first.
//! Every auth column is added with `ADD COLUMN IF NOT EXISTS`.

use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query(
        "CREATE TABLE IF NOT EXISTS users (
            id UUID PRIMARY KEY,
            email TEXT UNIQUE NOT NULL,
            name TEXT NOT NULL,
            created_at TIMESTAMPTZ NOT NULL DEFAULT now()
        )",
    )
    .statement()
    .await?;

    tx.query("ALTER TABLE users ADD COLUMN IF NOT EXISTS password_hash TEXT")
        .statement()
        .await?;
    tx.query("ALTER TABLE users ADD COLUMN IF NOT EXISTS remember_token TEXT")
        .statement()
        .await?;
    tx.query("ALTER TABLE users ADD COLUMN IF NOT EXISTS email_verified_at TIMESTAMPTZ")
        .statement()
        .await?;
    tx.query("ALTER TABLE users ADD COLUMN IF NOT EXISTS two_factor_secret TEXT")
        .statement()
        .await?;
    tx.query("ALTER TABLE users ADD COLUMN IF NOT EXISTS two_factor_confirmed_at TIMESTAMPTZ")
        .statement()
        .await?;
    tx.query("ALTER TABLE users ADD COLUMN IF NOT EXISTS locale TEXT NOT NULL DEFAULT 'en'")
        .statement()
        .await?;
    tx.query("ALTER TABLE users ADD COLUMN IF NOT EXISTS timezone TEXT NOT NULL DEFAULT 'UTC'")
        .statement()
        .await?;
    tx.query(
        "ALTER TABLE users ADD COLUMN IF NOT EXISTS is_platform_admin BOOLEAN NOT NULL DEFAULT FALSE",
    )
    .statement()
    .await?;
    tx.query(
        "ALTER TABLE users ADD COLUMN IF NOT EXISTS updated_at TIMESTAMPTZ NOT NULL DEFAULT now()",
    )
    .statement()
    .await?;
    tx.query("ALTER TABLE users ADD COLUMN IF NOT EXISTS anonymized_at TIMESTAMPTZ")
        .statement()
        .await?;

    tx.query(
        "CREATE TABLE IF NOT EXISTS user_recovery_codes (
            id UUID PRIMARY KEY,
            user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
            code_hash BYTEA NOT NULL,
            used_at TIMESTAMPTZ,
            created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
            UNIQUE (user_id, code_hash)
        )",
    )
    .statement()
    .await?;

    tx.query(
        "CREATE INDEX IF NOT EXISTS user_recovery_codes_user_idx
            ON user_recovery_codes (user_id) WHERE used_at IS NULL",
    )
    .statement()
    .await?;

    Ok(())
}
