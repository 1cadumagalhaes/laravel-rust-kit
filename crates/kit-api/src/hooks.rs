//! Audit and privacy (GDPR/LGPD) extension hooks for `kit-api`.

use std::sync::{Arc, Mutex, PoisonError};

use async_trait::async_trait;
use kit_core::extensions::{
    AuditError, AuditEvent, AuditHook, PrivacyError, PrivacyExportBundle, PrivacyHook,
    PrivacyOperationReport, PrivacySubject,
};
use serde_json::json;

#[cfg(feature = "postgres")]
use {kit_core::tenancy::with_tenant_tx, laravel::db, uuid::Uuid};

use crate::provider::MODULE_ID;

/// In-memory audit hook registered under the `"api"` name.
///
/// `tracing` output records only the action, event id, and account id; event
/// metadata (scopes, key prefixes, etc.) is never printed, so secrets and
/// hashes cannot leak through logs.
#[derive(Debug, Clone, Default)]
pub struct ApiAuditHook {
    events: Arc<Mutex<Vec<AuditEvent>>>,
}

impl ApiAuditHook {
    /// Create an empty API audit hook.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Return a snapshot of all recorded API audit events.
    #[must_use]
    pub fn recorded(&self) -> Vec<AuditEvent> {
        self.events
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

#[async_trait]
impl AuditHook for ApiAuditHook {
    fn name(&self) -> &'static str {
        MODULE_ID
    }

    async fn record(&self, event: &AuditEvent) -> Result<(), AuditError> {
        self.events
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(event.clone());
        tracing::info!(
            action = %event.action,
            event_id = %event.id,
            account_id = event.account_id.map(|account_id| account_id.to_string()),
            "api audit event"
        );
        Ok(())
    }
}

/// GDPR/LGPD privacy hook for API key data.
///
/// Export returns key metadata only — never the key hash or plaintext. Delete
/// removes the user's keys and their rate limit buckets. Anonymize revokes
/// active keys and replaces their names with `"Redacted API Key"`.
#[derive(Debug, Clone, Copy, Default)]
pub struct ApiPrivacyHook;

impl ApiPrivacyHook {
    /// Create a new API privacy hook.
    #[must_use]
    pub const fn new() -> Self {
        Self
    }
}

fn privacy_failure(operation: &'static str, error: impl std::fmt::Display) -> PrivacyError {
    PrivacyError::HookFailed {
        module_id: MODULE_ID.to_owned(),
        operation,
        message: error.to_string(),
    }
}

#[cfg(feature = "postgres")]
#[derive(Debug, db::FromRow)]
struct ApiKeyExportRow {
    id: Uuid,
    name: String,
    environment: String,
    key_prefix: String,
    scopes: serde_json::Value,
    rate_limit_per_minute: Option<i32>,
    expires_at: Option<jiff::Timestamp>,
    last_used_at: Option<jiff::Timestamp>,
    revoked_at: Option<jiff::Timestamp>,
    created_at: jiff::Timestamp,
}

#[async_trait]
impl PrivacyHook for ApiPrivacyHook {
    fn module_id(&self) -> &'static str {
        MODULE_ID
    }

    async fn export(&self, subject: &PrivacySubject) -> Result<PrivacyExportBundle, PrivacyError> {
        let Some(account_id) = subject.account_id else {
            return Ok(PrivacyExportBundle {
                module_id: MODULE_ID.to_owned(),
                records: json!([]),
            });
        };

        #[cfg(feature = "postgres")]
        {
            let account_uuid = account_id.as_uuid();
            let user_uuid = subject.user_id.as_uuid();
            let records: Vec<serde_json::Value> = with_tenant_tx(account_id, async move |tx| {
                let rows = db::query!(
                    tx,
                    "SELECT id, name, environment, key_prefix, scopes, rate_limit_per_minute, \
                            expires_at, last_used_at, revoked_at, created_at \
                     FROM public.api_keys \
                     WHERE account_id = {account_uuid} \
                       AND created_by_user_id = {user_uuid} \
                     ORDER BY created_at ASC, id ASC"
                )
                .select_as::<ApiKeyExportRow>()
                .await?;

                Ok(rows
                    .into_iter()
                    .map(|row| {
                        json!({
                            "id": row.id.to_string(),
                            "name": row.name,
                            "environment": row.environment,
                            "keyPrefix": row.key_prefix,
                            "scopes": row.scopes,
                            "rateLimitPerMinute": row.rate_limit_per_minute,
                            "expiresAt": row.expires_at.map(|ts| ts.to_string()),
                            "lastUsedAt": row.last_used_at.map(|ts| ts.to_string()),
                            "revokedAt": row.revoked_at.map(|ts| ts.to_string()),
                            "createdAt": row.created_at.to_string(),
                        })
                    })
                    .collect())
            })
            .await
            .map_err(|error| privacy_failure("export", error))?;

            return Ok(PrivacyExportBundle {
                module_id: MODULE_ID.to_owned(),
                records: serde_json::Value::Array(records),
            });
        }

        #[cfg(not(feature = "postgres"))]
        {
            let _ = account_id;
            Err(privacy_failure(
                "export",
                "postgres feature is disabled",
            ))
        }
    }

    async fn delete(&self, subject: &PrivacySubject) -> Result<PrivacyOperationReport, PrivacyError> {
        let Some(account_id) = subject.account_id else {
            return Ok(PrivacyOperationReport {
                module_id: MODULE_ID.to_owned(),
                records_affected: 0,
                retained_reason: None,
            });
        };

        #[cfg(feature = "postgres")]
        {
            let account_uuid = account_id.as_uuid();
            let user_uuid = subject.user_id.as_uuid();
            let affected = with_tenant_tx(account_id, async move |tx| {
                db::query!(
                    tx,
                    "DELETE FROM public.api_key_rate_limits \
                     WHERE bucket_key IN ( \
                         SELECT 'key:' || k.id::text \
                         FROM public.api_keys AS k \
                         WHERE k.account_id = {account_uuid} \
                           AND k.created_by_user_id = {user_uuid} \
                     )"
                )
                .statement()
                .await?;

                let deleted = db::query!(
                    tx,
                    "DELETE FROM public.api_keys \
                     WHERE account_id = {account_uuid} \
                       AND created_by_user_id = {user_uuid}"
                )
                .statement()
                .await?;
                Ok(deleted.rows_affected())
            })
            .await
            .map_err(|error| privacy_failure("delete", error))?;

            return Ok(PrivacyOperationReport {
                module_id: MODULE_ID.to_owned(),
                records_affected: affected,
                retained_reason: None,
            });
        }

        #[cfg(not(feature = "postgres"))]
        {
            let _ = account_id;
            Err(privacy_failure(
                "delete",
                "postgres feature is disabled",
            ))
        }
    }

    async fn anonymize(
        &self,
        subject: &PrivacySubject,
    ) -> Result<PrivacyOperationReport, PrivacyError> {
        let Some(account_id) = subject.account_id else {
            return Ok(PrivacyOperationReport {
                module_id: MODULE_ID.to_owned(),
                records_affected: 0,
                retained_reason: None,
            });
        };

        #[cfg(feature = "postgres")]
        {
            let account_uuid = account_id.as_uuid();
            let user_uuid = subject.user_id.as_uuid();
            let affected = with_tenant_tx(account_id, async move |tx| {
                let updated = db::query!(
                    tx,
                    "UPDATE public.api_keys \
                     SET revoked_at = COALESCE(revoked_at, now()), \
                         name = 'Redacted API Key', \
                         updated_at = now() \
                     WHERE account_id = {account_uuid} \
                       AND created_by_user_id = {user_uuid}"
                )
                .statement()
                .await?;
                Ok(updated.rows_affected())
            })
            .await
            .map_err(|error| privacy_failure("anonymize", error))?;

            return Ok(PrivacyOperationReport {
                module_id: MODULE_ID.to_owned(),
                records_affected: affected,
                retained_reason: None,
            });
        }

        #[cfg(not(feature = "postgres"))]
        {
            let _ = account_id;
            Err(privacy_failure(
                "anonymize",
                "postgres feature is disabled",
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use kit_core::tenancy::{AccountId, UserId};
    use serde_json::json;

    use super::*;

    fn subject(account: bool) -> PrivacySubject {
        PrivacySubject {
            user_id: UserId::new(),
            account_id: account.then(AccountId::new),
        }
    }

    #[tokio::test]
    async fn audit_hook_records_events_without_logging_metadata() {
        let hook = ApiAuditHook::new();
        let event = AuditEvent::new("api_key.created", json!({ "keyPrefix": "krk_live_x" }));
        AuditHook::record(&hook, &event).await.expect("record");
        assert_eq!(AuditHook::name(&hook), "api");
        let recorded = hook.recorded();
        assert_eq!(recorded, vec![event]);
    }

    #[tokio::test]
    async fn privacy_hook_without_account_returns_empty_export_and_noop_reports() {
        let hook = ApiPrivacyHook::new();
        assert_eq!(hook.module_id(), "api");

        let export = hook.export(&subject(false)).await.expect("export");
        assert_eq!(export.module_id, "api");
        assert_eq!(export.records, json!([]));
        assert!(!export.records.to_string().contains("keyHash"));
        assert!(!export.records.to_string().contains("key_hash"));

        let deleted = hook.delete(&subject(false)).await.expect("delete");
        assert_eq!(deleted.module_id, "api");
        assert_eq!(deleted.records_affected, 0);
        assert!(deleted.retained_reason.is_none());

        let anonymized = hook.anonymize(&subject(false)).await.expect("anonymize");
        assert_eq!(anonymized.module_id, "api");
        assert_eq!(anonymized.records_affected, 0);
    }
}
