//! Enables fail-closed PostgreSQL 17 RLS on notifications tables and grants
//! runtime access to `app_user` when present.

use laravel::db::Transaction;

const RLS_STATEMENTS: [&str; 6] = [
    "ALTER TABLE notifications ENABLE ROW LEVEL SECURITY",
    "ALTER TABLE notifications FORCE ROW LEVEL SECURITY",
    "CREATE POLICY tenant_isolation ON notifications
        USING (account_id = NULLIF(current_setting('app.current_account_id', true), '')::uuid)
        WITH CHECK (account_id = NULLIF(current_setting('app.current_account_id', true), '')::uuid)",
    "ALTER TABLE notification_preferences ENABLE ROW LEVEL SECURITY",
    "ALTER TABLE notification_preferences FORCE ROW LEVEL SECURITY",
    "CREATE POLICY tenant_isolation ON notification_preferences
        USING (account_id = NULLIF(current_setting('app.current_account_id', true), '')::uuid)
        WITH CHECK (account_id = NULLIF(current_setting('app.current_account_id', true), '')::uuid)",
];

/// Apply notifications RLS policies, grants, and conditional foreign keys.
///
/// # Errors
///
/// Returns a database error if any DDL or grant statement fails.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    for sql in RLS_STATEMENTS {
        tx.query(sql).statement().await?;
    }

    tx.query("REVOKE ALL ON notifications, notification_preferences FROM PUBLIC")
        .statement()
        .await?;

    tx.query(
        "DO $$
        BEGIN
            IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'app_user') THEN
                GRANT SELECT, INSERT, UPDATE, DELETE ON notifications, notification_preferences TO app_user;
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
                    SELECT 1 FROM pg_constraint WHERE conname = 'fk_notifications_account_id'
                ) THEN
                    ALTER TABLE notifications
                        ADD CONSTRAINT fk_notifications_account_id
                        FOREIGN KEY (account_id) REFERENCES accounts(id) ON DELETE CASCADE;
                END IF;
                IF NOT EXISTS (
                    SELECT 1 FROM pg_constraint WHERE conname = 'fk_notification_preferences_account_id'
                ) THEN
                    ALTER TABLE notification_preferences
                        ADD CONSTRAINT fk_notification_preferences_account_id
                        FOREIGN KEY (account_id) REFERENCES accounts(id) ON DELETE CASCADE;
                END IF;
            END IF;
            IF to_regclass('public.users') IS NOT NULL THEN
                IF NOT EXISTS (
                    SELECT 1 FROM pg_constraint WHERE conname = 'fk_notifications_user_id'
                ) THEN
                    ALTER TABLE notifications
                        ADD CONSTRAINT fk_notifications_user_id
                        FOREIGN KEY (user_id) REFERENCES users(id) ON DELETE CASCADE;
                END IF;
                IF NOT EXISTS (
                    SELECT 1 FROM pg_constraint WHERE conname = 'fk_notification_preferences_user_id'
                ) THEN
                    ALTER TABLE notification_preferences
                        ADD CONSTRAINT fk_notification_preferences_user_id
                        FOREIGN KEY (user_id) REFERENCES users(id) ON DELETE CASCADE;
                END IF;
            END IF;
        END
        $$",
    )
    .statement()
    .await?;

    Ok(())
}
