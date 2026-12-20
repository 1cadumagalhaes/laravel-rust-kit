//! GDPR/privacy hook implementation for the auth module.
//!
//! Exports never include secrets (`password_hash`, `remember_token`,
//! `two_factor_secret`, recovery-code hashes, passkey credential material, or
//! session payloads). Delete and anonymize remove every auth-owned row for the
//! subject inside one transaction.

use async_trait::async_trait;
use kit_core::{
    PrivacyError, PrivacyExportBundle, PrivacyHook, PrivacyOperationReport, PrivacySubject,
};
use laravel::db;
use laravel::time::Timestamp;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::permissions::AUTH_MODULE_ID;

/// Privacy hook for auth-owned tables.
#[derive(Debug, Default, Clone, Copy)]
pub struct AuthPrivacyHook;

fn privacy_failure(operation: &'static str, error: &laravel::Error) -> PrivacyError {
    PrivacyError::HookFailed {
        module_id: AUTH_MODULE_ID.to_owned(),
        operation,
        message: error.to_string(),
    }
}

fn time_json(value: Option<Timestamp>) -> Option<String> {
    value.map(|timestamp| timestamp.to_string())
}

async fn export_inner(subject: &PrivacySubject) -> laravel::Result<PrivacyExportBundle> {
    let user_id = subject.user_id.as_uuid();

    let user_row = db::query!(
        "SELECT id, name, email, email_verified_at, locale, timezone, is_platform_admin, \
         (two_factor_secret IS NOT NULL AND two_factor_confirmed_at IS NOT NULL) AS two_factor_enabled, \
         two_factor_confirmed_at, created_at, updated_at, anonymized_at \
         FROM users WHERE id = {user_id}"
    )
    .select_one()
    .await?;
    let user = match user_row {
        Some(row) => json!({
            "id": row.try_get::<Uuid>("id")?.to_string(),
            "name": row.try_get::<String>("name")?,
            "email": row.try_get::<String>("email")?,
            "email_verified_at": time_json(row.try_get::<Option<Timestamp>>("email_verified_at")?),
            "locale": row.try_get::<String>("locale")?,
            "timezone": row.try_get::<String>("timezone")?,
            "is_platform_admin": row.try_get::<bool>("is_platform_admin")?,
            "two_factor_enabled": row.try_get::<bool>("two_factor_enabled")?,
            "two_factor_confirmed_at": time_json(row.try_get::<Option<Timestamp>>("two_factor_confirmed_at")?),
            "created_at": time_json(row.try_get::<Option<Timestamp>>("created_at")?),
            "updated_at": time_json(row.try_get::<Option<Timestamp>>("updated_at")?),
            "anonymized_at": time_json(row.try_get::<Option<Timestamp>>("anonymized_at")?),
        }),
        None => Value::Null,
    };

    let identity_rows = db::query!(
        "SELECT id, provider, provider_user_id, email, email_verified, last_login_at, created_at \
         FROM user_social_identities WHERE user_id = {user_id} ORDER BY created_at, id"
    )
    .select()
    .await?;
    let mut social_identities = Vec::with_capacity(identity_rows.len());
    for row in identity_rows {
        social_identities.push(json!({
            "id": row.try_get::<Uuid>("id")?.to_string(),
            "provider": row.try_get::<String>("provider")?,
            "provider_user_id": row.try_get::<String>("provider_user_id")?,
            "email": row.try_get::<Option<String>>("email")?,
            "email_verified": row.try_get::<bool>("email_verified")?,
            "last_login_at": time_json(row.try_get::<Option<Timestamp>>("last_login_at")?),
            "created_at": time_json(row.try_get::<Option<Timestamp>>("created_at")?),
        }));
    }

    let passkey_rows = db::query!(
        "SELECT id, name, aaguid, sign_count, backup_eligible, backup_state, last_used_at, created_at \
         FROM user_passkeys WHERE user_id = {user_id} ORDER BY created_at, id"
    )
    .select()
    .await?;
    let mut passkeys = Vec::with_capacity(passkey_rows.len());
    for row in passkey_rows {
        passkeys.push(json!({
            "id": row.try_get::<Uuid>("id")?.to_string(),
            "name": row.try_get::<String>("name")?,
            "aaguid": row.try_get::<String>("aaguid")?,
            "sign_count": row.try_get::<i64>("sign_count")?,
            "backup_eligible": row.try_get::<bool>("backup_eligible")?,
            "backup_state": row.try_get::<bool>("backup_state")?,
            "last_used_at": time_json(row.try_get::<Option<Timestamp>>("last_used_at")?),
            "created_at": time_json(row.try_get::<Option<Timestamp>>("created_at")?),
        }));
    }

    let session_rows = db::query!(
        "SELECT id, ip_address, user_agent, last_activity \
         FROM sessions WHERE user_id = {user_id} ORDER BY last_activity DESC, id"
    )
    .select()
    .await?;
    let mut sessions = Vec::with_capacity(session_rows.len());
    for row in session_rows {
        let raw_id = row.try_get::<String>("id")?;
        let prefix_end = raw_id
            .char_indices()
            .nth(8)
            .map_or(raw_id.len(), |(idx, _)| idx);
        let id_prefix = format!("{}...", &raw_id[..prefix_end]);
        sessions.push(json!({
            "id_prefix": id_prefix,
            "ip_address": row.try_get::<Option<String>>("ip_address")?,
            "user_agent": row.try_get::<Option<String>>("user_agent")?,
            "last_activity": time_json(row.try_get::<Option<Timestamp>>("last_activity")?),
        }));
    }

    Ok(PrivacyExportBundle {
        module_id: AUTH_MODULE_ID.to_owned(),
        records: json!({
            "user": user,
            "social_identities": social_identities,
            "passkeys": passkeys,
            "sessions": sessions,
        }),
    })
}

async fn delete_inner(subject: &PrivacySubject) -> laravel::Result<u64> {
    let user_id = subject.user_id.as_uuid();
    db::transaction(async move |tx| {
        let mut affected = 0u64;
        affected += db::query!(tx, "DELETE FROM magic_link_tokens WHERE user_id = {user_id}")
            .delete()
            .await?;
        affected += db::query!(tx, "DELETE FROM password_reset_tokens WHERE user_id = {user_id}")
            .delete()
            .await?;
        affected += db::query!(tx, "DELETE FROM user_passkeys WHERE user_id = {user_id}")
            .delete()
            .await?;
        affected += db::query!(tx, "DELETE FROM user_social_identities WHERE user_id = {user_id}")
            .delete()
            .await?;
        affected += db::query!(tx, "DELETE FROM user_recovery_codes WHERE user_id = {user_id}")
            .delete()
            .await?;
        affected += db::query!(tx, "DELETE FROM sessions WHERE user_id = {user_id}")
            .delete()
            .await?;
        affected += db::query!(tx, "DELETE FROM users WHERE id = {user_id}")
            .delete()
            .await?;
        Ok(affected)
    })
    .await
}

async fn anonymize_inner(subject: &PrivacySubject) -> laravel::Result<u64> {
    let user_id = subject.user_id.as_uuid();
    let email = format!("deleted-{user_id}@anonymized.invalid");
    db::transaction(async move |tx| {
        let mut affected = 0u64;
        affected += db::query!(
            tx,
            "UPDATE users SET email = {email}, name = 'Deleted User', password_hash = NULL, \
             remember_token = NULL, two_factor_secret = NULL, two_factor_confirmed_at = NULL, \
             anonymized_at = now(), updated_at = now() WHERE id = {user_id}"
        )
        .update()
        .await?;
        affected += db::query!(tx, "DELETE FROM sessions WHERE user_id = {user_id}")
            .delete()
            .await?;
        affected += db::query!(tx, "DELETE FROM user_recovery_codes WHERE user_id = {user_id}")
            .delete()
            .await?;
        affected += db::query!(tx, "DELETE FROM user_passkeys WHERE user_id = {user_id}")
            .delete()
            .await?;
        affected += db::query!(tx, "DELETE FROM user_social_identities WHERE user_id = {user_id}")
            .delete()
            .await?;
        affected += db::query!(tx, "DELETE FROM magic_link_tokens WHERE user_id = {user_id}")
            .delete()
            .await?;
        affected += db::query!(tx, "DELETE FROM password_reset_tokens WHERE user_id = {user_id}")
            .delete()
            .await?;
        Ok(affected)
    })
    .await
}

#[async_trait]
impl PrivacyHook for AuthPrivacyHook {
    fn module_id(&self) -> &'static str {
        AUTH_MODULE_ID
    }

    async fn export(&self, subject: &PrivacySubject) -> Result<PrivacyExportBundle, PrivacyError> {
        export_inner(subject)
            .await
            .map_err(|error| privacy_failure("export", &error))
    }

    async fn delete(&self, subject: &PrivacySubject) -> Result<PrivacyOperationReport, PrivacyError> {
        let records_affected = delete_inner(subject)
            .await
            .map_err(|error| privacy_failure("delete", &error))?;
        Ok(PrivacyOperationReport {
            module_id: AUTH_MODULE_ID.to_owned(),
            records_affected,
            retained_reason: None,
        })
    }

    async fn anonymize(
        &self,
        subject: &PrivacySubject,
    ) -> Result<PrivacyOperationReport, PrivacyError> {
        let records_affected = anonymize_inner(subject)
            .await
            .map_err(|error| privacy_failure("anonymize", &error))?;
        Ok(PrivacyOperationReport {
            module_id: AUTH_MODULE_ID.to_owned(),
            records_affected,
            retained_reason: None,
        })
    }
}
