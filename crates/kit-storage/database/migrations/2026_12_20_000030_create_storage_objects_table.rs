//! Creates the tenant-scoped `storage_objects` table with UUIDv7 primary keys.

use laravel::db::Transaction;

/// Apply the initial storage schema migration.
///
/// # Errors
///
/// Returns a database error if any DDL statement fails.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query(
        "CREATE TABLE storage_objects (
            id UUID PRIMARY KEY,
            account_id UUID NOT NULL,
            uploaded_by_user_id UUID,
            disk TEXT NOT NULL,
            object_key TEXT NOT NULL,
            original_filename TEXT,
            content_type TEXT,
            size_bytes BIGINT NOT NULL CHECK (size_bytes >= 0),
            sha256_hex TEXT CHECK (sha256_hex IS NULL OR sha256_hex ~ '^[0-9a-f]{64}$'),
            visibility TEXT NOT NULL DEFAULT 'private' CHECK (visibility = 'private'),
            metadata JSONB NOT NULL DEFAULT '{}'::jsonb,
            created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
            updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
            UNIQUE (account_id, disk, object_key)
        )",
    )
    .statement()
    .await?;

    tx.query(
        "CREATE INDEX storage_objects_account_created_idx ON storage_objects (account_id, created_at DESC)",
    )
    .statement()
    .await?;

    Ok(())
}
