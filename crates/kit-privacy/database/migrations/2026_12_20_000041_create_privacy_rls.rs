//! Enables fail-closed PostgreSQL 17 RLS on every privacy table and grants the
//! narrow `app_user` DML access the application role needs.

use laravel::db::Transaction;

const RLS_STATEMENTS: [&str; 9] = [
    "ALTER TABLE privacy_export_requests ENABLE ROW LEVEL SECURITY",
    "ALTER TABLE privacy_export_requests FORCE ROW LEVEL SECURITY",
    "CREATE POLICY tenant_isolation ON privacy_export_requests
        USING (account_id = NULLIF(current_setting('app.current_account_id', true), '')::uuid)
        WITH CHECK (account_id = NULLIF(current_setting('app.current_account_id', true), '')::uuid)",
    "ALTER TABLE privacy_deletion_requests ENABLE ROW LEVEL SECURITY",
    "ALTER TABLE privacy_deletion_requests FORCE ROW LEVEL SECURITY",
    "CREATE POLICY tenant_isolation ON privacy_deletion_requests
        USING (account_id = NULLIF(current_setting('app.current_account_id', true), '')::uuid)
        WITH CHECK (account_id = NULLIF(current_setting('app.current_account_id', true), '')::uuid)",
    "ALTER TABLE privacy_consents ENABLE ROW LEVEL SECURITY",
    "ALTER TABLE privacy_consents FORCE ROW LEVEL SECURITY",
    "CREATE POLICY tenant_isolation ON privacy_consents
        USING (account_id = NULLIF(current_setting('app.current_account_id', true), '')::uuid)
        WITH CHECK (account_id = NULLIF(current_setting('app.current_account_id', true), '')::uuid)",
];

/// Apply privacy RLS policies, public revocation, `app_user` grants, and the
/// conditional account foreign keys.
///
/// # Errors
///
/// Returns a database error if any DDL or grant statement fails.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    for sql in RLS_STATEMENTS {
        tx.query(sql).statement().await?;
    }

    tx.query(
        "REVOKE ALL ON privacy_export_requests, privacy_deletion_requests, privacy_consents FROM PUBLIC",
    )
    .statement()
    .await?;

    tx.query(
        "DO $$
        BEGIN
            IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'app_user') THEN
                GRANT SELECT, INSERT, UPDATE, DELETE ON
                    privacy_export_requests,
                    privacy_deletion_requests,
                    privacy_consents
                TO app_user;
            END IF;
        END
        $$",
    )
    .statement()
    .await?;

    // `user_id` intentionally has no foreign key: deletion and anonymization
    // audit rows must survive the user row they describe. Only the account
    // scope cascades.
    tx.query(
        "DO $$
        BEGIN
            IF to_regclass('public.accounts') IS NOT NULL THEN
                IF NOT EXISTS (
                    SELECT 1 FROM pg_constraint WHERE conname = 'fk_privacy_export_requests_account_id'
                ) THEN
                    ALTER TABLE privacy_export_requests
                        ADD CONSTRAINT fk_privacy_export_requests_account_id
                        FOREIGN KEY (account_id) REFERENCES accounts(id) ON DELETE CASCADE;
                END IF;
                IF NOT EXISTS (
                    SELECT 1 FROM pg_constraint WHERE conname = 'fk_privacy_deletion_requests_account_id'
                ) THEN
                    ALTER TABLE privacy_deletion_requests
                        ADD CONSTRAINT fk_privacy_deletion_requests_account_id
                        FOREIGN KEY (account_id) REFERENCES accounts(id) ON DELETE CASCADE;
                END IF;
                IF NOT EXISTS (
                    SELECT 1 FROM pg_constraint WHERE conname = 'fk_privacy_consents_account_id'
                ) THEN
                    ALTER TABLE privacy_consents
                        ADD CONSTRAINT fk_privacy_consents_account_id
                        FOREIGN KEY (account_id) REFERENCES accounts(id) ON DELETE CASCADE;
                END IF;
            END IF;
        END
        $$",
    )
    .statement()
    .await?;

    Ok(())
}
