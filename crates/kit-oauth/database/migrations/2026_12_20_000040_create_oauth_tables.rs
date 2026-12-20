//! Creates the external OAuth account-connection tables with UUIDv7 primary
//! keys.
//!
//! `oauth_connections` stores one encrypted token set per
//! `(account, provider, provider account)`; `oauth_states` stores the
//! short-lived CSRF state plus the envelope-encrypted PKCE verifier.

use laravel::db::Transaction;

/// Apply the initial OAuth connection schema migration.
///
/// # Errors
///
/// Returns a database error if any DDL statement fails.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query(
        "CREATE TABLE oauth_connections (
            id UUID PRIMARY KEY,
            account_id UUID NOT NULL,
            connected_by_user_id UUID,
            provider TEXT NOT NULL CHECK (provider ~ '^[a-z][a-z0-9_-]{0,63}$'),
            provider_account_id TEXT NOT NULL CHECK (char_length(provider_account_id) BETWEEN 1 AND 255),
            provider_account_label TEXT,
            status TEXT NOT NULL DEFAULT 'active' CHECK (status IN ('active', 'expired', 'revoked', 'error')),
            scopes JSONB NOT NULL DEFAULT '[]'::jsonb,
            key_id TEXT NOT NULL CHECK (key_id ~ '^[A-Za-z0-9._-]{1,64}$'),
            access_token_encrypted BYTEA,
            refresh_token_encrypted BYTEA,
            id_token_encrypted BYTEA,
            token_type TEXT NOT NULL DEFAULT 'Bearer',
            access_token_expires_at TIMESTAMPTZ,
            last_refreshed_at TIMESTAMPTZ,
            last_error_code TEXT,
            revoked_at TIMESTAMPTZ,
            metadata JSONB NOT NULL DEFAULT '{}'::jsonb,
            created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
            updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
            UNIQUE (account_id, provider, provider_account_id),
            CHECK (
                (status = 'revoked'
                    AND revoked_at IS NOT NULL
                    AND access_token_encrypted IS NULL
                    AND refresh_token_encrypted IS NULL
                    AND id_token_encrypted IS NULL)
                OR (status <> 'revoked' AND access_token_encrypted IS NOT NULL)
            )
        )",
    )
    .statement()
    .await?;

    tx.query(
        "CREATE INDEX idx_oauth_connections_account_provider
            ON oauth_connections (account_id, provider, status)",
    )
    .statement()
    .await?;

    tx.query(
        "CREATE INDEX idx_oauth_connections_account_key_id
            ON oauth_connections (account_id, key_id)",
    )
    .statement()
    .await?;

    tx.query(
        "CREATE TABLE oauth_states (
            id UUID PRIMARY KEY,
            account_id UUID NOT NULL,
            user_id UUID NOT NULL,
            provider TEXT NOT NULL CHECK (provider ~ '^[a-z][a-z0-9_-]{0,63}$'),
            state_hash TEXT NOT NULL UNIQUE CHECK (state_hash ~ '^[0-9a-f]{64}$'),
            pkce_verifier_encrypted BYTEA NOT NULL,
            pkce_key_id TEXT NOT NULL CHECK (pkce_key_id ~ '^[A-Za-z0-9._-]{1,64}$'),
            requested_scopes JSONB NOT NULL DEFAULT '[]'::jsonb,
            redirect_uri TEXT NOT NULL CHECK (char_length(redirect_uri) BETWEEN 1 AND 2048),
            return_to TEXT CHECK (return_to IS NULL OR char_length(return_to) <= 2048),
            expires_at TIMESTAMPTZ NOT NULL,
            consumed_at TIMESTAMPTZ,
            created_at TIMESTAMPTZ NOT NULL DEFAULT now()
        )",
    )
    .statement()
    .await?;

    tx.query(
        "CREATE INDEX idx_oauth_states_account_expires ON oauth_states (account_id, expires_at)",
    )
    .statement()
    .await?;

    Ok(())
}
