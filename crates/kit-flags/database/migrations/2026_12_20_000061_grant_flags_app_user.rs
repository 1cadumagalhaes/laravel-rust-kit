//! Grants DML-only access on flags tables to the canonical `app_user` role.

use laravel::db::Transaction;

/// Apply the flags grants migration.
///
/// # Errors
///
/// Returns a database error if any statement fails.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query(
        "REVOKE ALL ON feature_flags, flag_rules, experiments, experiment_exposures, experiment_outcomes FROM PUBLIC",
    )
    .statement()
    .await?;

    tx.query(
        "DO $$
        BEGIN
            IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'app_user') THEN
                GRANT SELECT, INSERT, UPDATE, DELETE ON feature_flags, flag_rules, experiments, experiment_exposures, experiment_outcomes TO app_user;
            END IF;
        END $$",
    )
    .statement()
    .await?;

    Ok(())
}
