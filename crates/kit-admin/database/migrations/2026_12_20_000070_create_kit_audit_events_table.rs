//! Creates the append-only `kit_audit_events` store.
//!
//! The table is write-once: row triggers reject `UPDATE` and `DELETE`, and a
//! statement trigger rejects `TRUNCATE`, for every role (including the
//! `migrator_admin` table owner). `app_user` receives only `SELECT` and
//! `INSERT` privileges, and `TRUNCATE` is revoked separately because a table
//! privilege grant does not imply it.

use laravel::db::Transaction;

/// Apply the audit event store migration.
///
/// # Errors
///
/// Returns a database error if any DDL or grant statement fails.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query(
        "CREATE TABLE kit_audit_events (
            id UUID PRIMARY KEY,
            account_id UUID,
            actor_id UUID,
            action TEXT NOT NULL CHECK (btrim(action) <> ''),
            target_type TEXT,
            target_id TEXT,
            metadata JSONB NOT NULL DEFAULT '{}'::jsonb,
            occurred_at TIMESTAMPTZ NOT NULL,
            recorded_at TIMESTAMPTZ NOT NULL DEFAULT now()
        )",
    )
    .statement()
    .await?;

    tx.query(
        "CREATE INDEX idx_kit_audit_events_occurred_at
            ON kit_audit_events (occurred_at DESC, id DESC)",
    )
    .statement()
    .await?;

    tx.query(
        "CREATE INDEX idx_kit_audit_events_action_occurred
            ON kit_audit_events (action, occurred_at DESC)",
    )
    .statement()
    .await?;

    tx.query(
        "CREATE INDEX idx_kit_audit_events_actor_occurred
            ON kit_audit_events (actor_id, occurred_at DESC) WHERE actor_id IS NOT NULL",
    )
    .statement()
    .await?;

    tx.query(
        "CREATE INDEX idx_kit_audit_events_account_occurred
            ON kit_audit_events (account_id, occurred_at DESC) WHERE account_id IS NOT NULL",
    )
    .statement()
    .await?;

    tx.query(
        "CREATE INDEX idx_kit_audit_events_target
            ON kit_audit_events (target_type, target_id) WHERE target_type IS NOT NULL",
    )
    .statement()
    .await?;

    tx.query(
        "CREATE FUNCTION kit_audit_events_prevent_mutation()
        RETURNS trigger
        LANGUAGE plpgsql
        SET search_path = pg_catalog, public, pg_temp
        AS $$
        BEGIN
            RAISE EXCEPTION 'kit_audit_events is append-only; updates, deletes, and truncates are forbidden'
                USING ERRCODE = '42501';
        END;
        $$",
    )
    .statement()
    .await?;

    tx.query(
        "CREATE TRIGGER kit_audit_events_append_only
            BEFORE UPDATE OR DELETE ON kit_audit_events
            FOR EACH ROW
            EXECUTE FUNCTION kit_audit_events_prevent_mutation()",
    )
    .statement()
    .await?;

    // `TRUNCATE` is not a row operation, so it needs its own statement trigger:
    // the row-level trigger above never fires for it.
    tx.query(
        "CREATE TRIGGER kit_audit_events_no_truncate
            BEFORE TRUNCATE ON kit_audit_events
            FOR EACH STATEMENT
            EXECUTE FUNCTION kit_audit_events_prevent_mutation()",
    )
    .statement()
    .await?;

    tx.query("REVOKE ALL ON kit_audit_events FROM PUBLIC")
        .statement()
        .await?;

    // `REVOKE ALL` covers the default privilege set; `TRUNCATE` is spelled out
    // so the intent survives a future privilege grant.
    tx.query("REVOKE TRUNCATE ON kit_audit_events FROM PUBLIC")
        .statement()
        .await?;

    // Strictly read/append for the runtime role: no UPDATE, no DELETE, no TRUNCATE.
    tx.query(
        "DO $$
        BEGIN
            IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'app_user') THEN
                GRANT SELECT, INSERT ON kit_audit_events TO app_user;
            END IF;
        END $$",
    )
    .statement()
    .await?;

    Ok(())
}
