//! Creates the `kit_email_templates` table for platform-managed email
//! templates.
//!
//! Row level security is enabled and forced:
//! - Platform administrators (transactions setting `app.platform_admin = 'true'`
//!   or `app.is_platform_admin = 'true'`) have full read/write access.
//! - Runtime readers (`app_user`) can `SELECT` only rows where `enabled = TRUE`
//!   and have no non-admin write access.

use laravel::db::Transaction;

/// Apply the email templates table migration.
///
/// # Errors
///
/// Returns a database error if any DDL, policy, or grant statement fails.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query(
        "CREATE TABLE kit_email_templates (
            id UUID PRIMARY KEY,
            template_key TEXT NOT NULL CHECK (btrim(template_key) <> ''),
            locale TEXT NOT NULL CHECK (btrim(locale) <> ''),
            subject TEXT NOT NULL CHECK (btrim(subject) <> ''),
            body_markdown TEXT NOT NULL,
            enabled BOOLEAN NOT NULL DEFAULT TRUE,
            updated_by UUID,
            created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
            updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
            UNIQUE (template_key, locale)
        )",
    )
    .statement()
    .await?;

    tx.query(
        "CREATE INDEX idx_kit_email_templates_key_locale_enabled
            ON kit_email_templates (template_key, locale)
            WHERE enabled = TRUE",
    )
    .statement()
    .await?;

    tx.query("ALTER TABLE kit_email_templates ENABLE ROW LEVEL SECURITY")
        .statement()
        .await?;

    tx.query("ALTER TABLE kit_email_templates FORCE ROW LEVEL SECURITY")
        .statement()
        .await?;

    tx.query(
        "CREATE POLICY kit_email_templates_platform_admin_all
            ON kit_email_templates
            FOR ALL
            USING (
                current_setting('app.platform_admin', true) = 'true'
                OR current_setting('app.is_platform_admin', true) = 'true'
            )
            WITH CHECK (
                current_setting('app.platform_admin', true) = 'true'
                OR current_setting('app.is_platform_admin', true) = 'true'
            )",
    )
    .statement()
    .await?;

    tx.query(
        "CREATE POLICY kit_email_templates_runtime_read_enabled
            ON kit_email_templates
            FOR SELECT
            USING (enabled = TRUE)",
    )
    .statement()
    .await?;

    tx.query("REVOKE ALL ON kit_email_templates FROM PUBLIC")
        .statement()
        .await?;

    tx.query("REVOKE TRUNCATE ON kit_email_templates FROM PUBLIC")
        .statement()
        .await?;

    // RLS enforces zero non-admin writes and hides disabled rows from runtime
    // readers while allowing `with_platform_admin_tx` full CRUD.
    tx.query(
        "DO $$
        BEGIN
            IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'app_user') THEN
                GRANT SELECT, INSERT, UPDATE, DELETE ON kit_email_templates TO app_user;
            END IF;
        END $$",
    )
    .statement()
    .await?;

    Ok(())
}
