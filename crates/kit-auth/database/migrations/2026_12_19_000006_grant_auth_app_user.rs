//! Tightens auth table privileges and grants the runtime `app_user` role DML
//! access when it exists.
//!
//! `app_user` stays `NOBYPASSRLS`; the grant is additive and safe whether the
//! unified application created the role or this crate runs standalone.

use laravel::db::Transaction;

/// Revoke public access and grant DML to `app_user` when the role exists.
///
/// # Errors
///
/// Returns a database error if any grant statement fails.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query(
        "REVOKE ALL ON
            users,
            user_recovery_codes,
            sessions,
            password_reset_tokens,
            user_social_identities,
            user_passkeys,
            magic_link_tokens
        FROM PUBLIC",
    )
    .statement()
    .await?;

    tx.query(
        "DO $$
        BEGIN
            IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'app_user') THEN
                GRANT SELECT, INSERT, UPDATE, DELETE ON
                    users,
                    user_recovery_codes,
                    sessions,
                    password_reset_tokens,
                    user_social_identities,
                    user_passkeys,
                    magic_link_tokens
                TO app_user;
            END IF;
        END;
        $$",
    )
    .statement()
    .await?;

    Ok(())
}
