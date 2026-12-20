//! Enables fail-closed PostgreSQL 17 RLS on `storage_objects` and conditional grants/FKs.

use laravel::db::Transaction;

/// Apply storage RLS policies, grants, and conditional foreign keys.
///
/// # Errors
///
/// Returns a database error if any DDL or grant statement fails.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    for sql in [
        "ALTER TABLE storage_objects ENABLE ROW LEVEL SECURITY",
        "ALTER TABLE storage_objects FORCE ROW LEVEL SECURITY",
        "CREATE POLICY tenant_isolation ON storage_objects
            USING (account_id = NULLIF(current_setting('app.current_account_id', true), '')::uuid)
            WITH CHECK (account_id = NULLIF(current_setting('app.current_account_id', true), '')::uuid)",
        "REVOKE ALL ON storage_objects FROM PUBLIC",
    ] {
        tx.query(sql).statement().await?;
    }

    tx.query(
        "DO $$
        BEGIN
            IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'app_user') THEN
                GRANT SELECT, INSERT, UPDATE, DELETE ON storage_objects TO app_user;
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
                    SELECT 1 FROM pg_constraint WHERE conname = 'fk_storage_objects_account_id'
                ) THEN
                    ALTER TABLE storage_objects
                        ADD CONSTRAINT fk_storage_objects_account_id
                        FOREIGN KEY (account_id) REFERENCES accounts(id) ON DELETE CASCADE;
                END IF;
            END IF;
            IF to_regclass('public.users') IS NOT NULL THEN
                IF NOT EXISTS (
                    SELECT 1 FROM pg_constraint WHERE conname = 'fk_storage_objects_uploaded_by_user_id'
                ) THEN
                    ALTER TABLE storage_objects
                        ADD CONSTRAINT fk_storage_objects_uploaded_by_user_id
                        FOREIGN KEY (uploaded_by_user_id) REFERENCES users(id) ON DELETE SET NULL;
                END IF;
            END IF;
        END
        $$",
    )
    .statement()
    .await?;

    Ok(())
}
