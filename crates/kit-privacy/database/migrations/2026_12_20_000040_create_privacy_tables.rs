//! Creates the privacy export, deletion, and consent tables with UUIDv7
//! primary keys.
//!
//! `user_id` deliberately has **no** foreign key: deletion audit rows must
//! survive the user row they describe.

use laravel::db::Transaction;

/// Apply the initial privacy schema migration.
///
/// # Errors
///
/// Returns a database error if any DDL statement fails.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query(
        "CREATE TABLE privacy_export_requests (
            id UUID PRIMARY KEY,
            account_id UUID NOT NULL,
            user_id UUID NOT NULL,
            scope TEXT NOT NULL CHECK (scope IN ('account', 'global')),
            status TEXT NOT NULL CHECK (status IN ('pending', 'processing', 'completed', 'failed', 'expired')),
            storage_object_key TEXT,
            sha256_hex TEXT CHECK (sha256_hex IS NULL OR sha256_hex ~ '^[0-9a-f]{64}$'),
            size_bytes BIGINT CHECK (size_bytes IS NULL OR size_bytes >= 0),
            redacted_field_count BIGINT NOT NULL DEFAULT 0 CHECK (redacted_field_count >= 0),
            modules_exported JSONB NOT NULL DEFAULT '[]'::jsonb,
            error_message TEXT,
            expires_at TIMESTAMPTZ,
            completed_at TIMESTAMPTZ,
            created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
            updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
        )",
    )
    .statement()
    .await?;

    tx.query(
        "CREATE INDEX idx_privacy_export_requests_account_user
            ON privacy_export_requests (account_id, user_id, created_at DESC)",
    )
    .statement()
    .await?;

    tx.query(
        "CREATE TABLE privacy_deletion_requests (
            id UUID PRIMARY KEY,
            account_id UUID NOT NULL,
            user_id UUID NOT NULL,
            mode TEXT NOT NULL CHECK (mode IN ('delete', 'anonymize')),
            scope TEXT NOT NULL CHECK (scope IN ('account', 'global')),
            status TEXT NOT NULL CHECK (status IN ('pending', 'processing', 'completed', 'retained', 'blocked_sole_owner', 'failed')),
            reason TEXT,
            module_reports JSONB NOT NULL DEFAULT '[]'::jsonb,
            retention_notices JSONB NOT NULL DEFAULT '[]'::jsonb,
            error_message TEXT,
            completed_at TIMESTAMPTZ,
            created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
            updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
        )",
    )
    .statement()
    .await?;

    tx.query(
        "CREATE INDEX idx_privacy_deletion_requests_account_user
            ON privacy_deletion_requests (account_id, user_id, created_at DESC)",
    )
    .statement()
    .await?;

    tx.query(
        "CREATE TABLE privacy_consents (
            id UUID PRIMARY KEY,
            account_id UUID NOT NULL,
            user_id UUID NOT NULL,
            purpose TEXT NOT NULL,
            policy_version TEXT NOT NULL,
            status TEXT NOT NULL CHECK (status IN ('granted', 'withdrawn')),
            granted_at TIMESTAMPTZ NOT NULL DEFAULT now(),
            withdrawn_at TIMESTAMPTZ,
            source TEXT NOT NULL DEFAULT 'settings',
            ip_address TEXT,
            user_agent TEXT,
            metadata JSONB NOT NULL DEFAULT '{}'::jsonb,
            created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
            updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
            CHECK ((status = 'granted' AND withdrawn_at IS NULL)
                OR (status = 'withdrawn' AND withdrawn_at IS NOT NULL))
        )",
    )
    .statement()
    .await?;

    tx.query(
        "CREATE UNIQUE INDEX uq_privacy_consents_active
            ON privacy_consents (account_id, user_id, purpose)
            WHERE status = 'granted'",
    )
    .statement()
    .await?;

    tx.query(
        "CREATE INDEX idx_privacy_consents_account_user_purpose
            ON privacy_consents (account_id, user_id, purpose, created_at DESC)",
    )
    .statement()
    .await?;

    Ok(())
}
