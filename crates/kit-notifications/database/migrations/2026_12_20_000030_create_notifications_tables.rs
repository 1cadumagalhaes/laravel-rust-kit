//! Creates the tenant-scoped notifications and notification preference tables
//! with UUIDv7 primary keys.

use laravel::db::Transaction;

/// Apply the initial notifications schema migration.
///
/// # Errors
///
/// Returns a database error if any DDL statement fails.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query(
        "CREATE TABLE notifications (
            id UUID PRIMARY KEY,
            account_id UUID NOT NULL,
            user_id UUID NOT NULL,
            category TEXT NOT NULL CHECK (category ~ '^[a-z][a-z0-9_.-]{0,63}$'),
            kind TEXT NOT NULL CHECK (kind ~ '^[a-z][a-z0-9_.-]{0,63}$'),
            title TEXT NOT NULL CHECK (char_length(title) BETWEEN 1 AND 200),
            body TEXT NOT NULL DEFAULT '' CHECK (char_length(body) <= 4000),
            action_url TEXT CHECK (action_url IS NULL OR char_length(action_url) <= 2048),
            payload JSONB NOT NULL DEFAULT '{}'::jsonb,
            dedup_key TEXT,
            read_at TIMESTAMPTZ,
            created_at TIMESTAMPTZ NOT NULL DEFAULT now()
        )",
    )
    .statement()
    .await?;

    tx.query(
        "CREATE INDEX idx_notifications_account_user_created
            ON notifications (account_id, user_id, created_at DESC, id DESC)",
    )
    .statement()
    .await?;

    tx.query(
        "CREATE INDEX idx_notifications_account_user_unread
            ON notifications (account_id, user_id)
            WHERE read_at IS NULL",
    )
    .statement()
    .await?;

    tx.query(
        "CREATE UNIQUE INDEX uq_notifications_account_user_dedup
            ON notifications (account_id, user_id, dedup_key)
            WHERE dedup_key IS NOT NULL",
    )
    .statement()
    .await?;

    tx.query(
        "CREATE TABLE notification_preferences (
            id UUID PRIMARY KEY,
            account_id UUID NOT NULL,
            user_id UUID NOT NULL,
            category TEXT NOT NULL CHECK (category ~ '^[a-z][a-z0-9_.-]{0,63}$'),
            channel TEXT NOT NULL CHECK (channel ~ '^[a-z][a-z0-9_-]{0,63}$'),
            enabled BOOLEAN NOT NULL DEFAULT true,
            created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
            updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
            UNIQUE (account_id, user_id, category, channel)
        )",
    )
    .statement()
    .await?;

    tx.query(
        "CREATE INDEX idx_notification_preferences_account_user
            ON notification_preferences (account_id, user_id)",
    )
    .statement()
    .await?;

    Ok(())
}
