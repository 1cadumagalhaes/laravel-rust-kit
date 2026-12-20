//! Creates the identity-only social login table.
//!
//! Only provider identity data is stored: no access tokens, refresh tokens, or
//! provider credentials are ever persisted.

use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query(
        "CREATE TABLE IF NOT EXISTS user_social_identities (
            id UUID PRIMARY KEY,
            user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
            provider TEXT NOT NULL,
            provider_user_id TEXT NOT NULL,
            email TEXT,
            email_verified BOOLEAN NOT NULL DEFAULT FALSE,
            last_login_at TIMESTAMPTZ,
            created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
            updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
            UNIQUE (provider, provider_user_id)
        )",
    )
    .statement()
    .await?;

    tx.query(
        "CREATE INDEX IF NOT EXISTS user_social_identities_user_idx
            ON user_social_identities (user_id)",
    )
    .statement()
    .await?;

    Ok(())
}
