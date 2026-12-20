//! Creates the single-use magic link token table and its lookup indexes.
//!
//! Schema follows Phase 0 crates-audit §5.4; lookups are only ever performed by
//! `token_hash`, never by raw token.

use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query(
        "CREATE TABLE IF NOT EXISTS magic_link_tokens (
            id UUID PRIMARY KEY,
            user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
            account_id UUID,
            email TEXT NOT NULL,
            token_hash BYTEA NOT NULL,
            expires_at TIMESTAMPTZ NOT NULL,
            used_at TIMESTAMPTZ,
            requested_ip INET,
            created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
            updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
        )",
    )
    .statement()
    .await?;

    tx.query(
        "CREATE UNIQUE INDEX IF NOT EXISTS magic_link_tokens_hash_idx
            ON magic_link_tokens (token_hash)",
    )
    .statement()
    .await?;
    tx.query(
        "CREATE INDEX IF NOT EXISTS magic_link_tokens_user_idx
            ON magic_link_tokens (user_id, created_at DESC)",
    )
    .statement()
    .await?;
    tx.query(
        "CREATE INDEX IF NOT EXISTS magic_link_tokens_account_idx
            ON magic_link_tokens (account_id, created_at DESC) WHERE account_id IS NOT NULL",
    )
    .statement()
    .await?;
    tx.query(
        "CREATE INDEX IF NOT EXISTS magic_link_tokens_expiry_idx
            ON magic_link_tokens (expires_at) WHERE used_at IS NULL",
    )
    .statement()
    .await?;

    Ok(())
}
