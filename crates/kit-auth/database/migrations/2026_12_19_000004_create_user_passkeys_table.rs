//! Creates the WebAuthn passkey credential table.

use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query(
        "CREATE TABLE IF NOT EXISTS user_passkeys (
            id UUID PRIMARY KEY,
            user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
            name TEXT NOT NULL,
            credential_id TEXT NOT NULL UNIQUE,
            user_handle TEXT NOT NULL,
            aaguid TEXT NOT NULL,
            credential JSONB NOT NULL,
            sign_count BIGINT NOT NULL DEFAULT 0 CHECK (sign_count >= 0),
            backup_eligible BOOLEAN NOT NULL DEFAULT FALSE,
            backup_state BOOLEAN NOT NULL DEFAULT FALSE,
            last_used_at TIMESTAMPTZ,
            created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
            updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
        )",
    )
    .statement()
    .await?;

    tx.query("CREATE INDEX IF NOT EXISTS user_passkeys_user_idx ON user_passkeys (user_id)")
        .statement()
        .await?;

    Ok(())
}
