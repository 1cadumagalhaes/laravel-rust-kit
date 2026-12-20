//! Audit and privacy (GDPR/LGPD) extension hooks for `kit-oauth`.
//!
//! Tokens never leave the encrypted columns here: exports contain metadata and
//! presence flags only, and deletion/anonymization wipe ciphertext.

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

/// In-memory audit hook registered under the `"oauth"` name.
#[derive(Debug, Clone, Default)]
pub struct OAuthAuditHook {
    events: Arc<Mutex<Vec<AuditEvent>>>,
}

impl OAuthAuditHook {
    /// Create a new empty OAuth audit hook.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Return a snapshot of all recorded OAuth audit events.
    #[must_use]
    pub fn recorded(&self) -> Vec<AuditEvent> {
        self.events
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

#[async_trait]
impl AuditHook for OAuthAuditHook {
    fn name(&self) -> &'static str {
        MODULE_ID
    }

    async fn record(&self, event: &AuditEvent) -> Result<(), AuditError> {
        self.events
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(event.clone());
        Ok(())
    }
}

/// GDPR/LGPD privacy hook for external OAuth connections.
#[derive(Debug, Clone, Copy, Default)]
pub struct OAuthPrivacyHook;

impl OAuthPrivacyHook {
    /// Create a new OAuth privacy hook.
    #[must_use]
    pub const fn new() -> Self {
        Self
    }
}

#[cfg(feature = "postgres")]
#[derive(Debug, db::FromRow)]
struct ConnectionExportRow {
    id: Uuid,
    provider: String,
    provider_account_id: String,
    provider_account_label: Option<String>,
    status: String,
    scopes: serde_json::Value,
    token_type: String,
    access_token_expires_at: Option<jiff::Timestamp>,
    last_refreshed_at: Option<jiff::Timestamp>,
    revoked_at: Option<jiff::Timestamp>,
    created_at: jiff::Timestamp,
    has_access_token: bool,
    has_refresh_token: bool,
    has_id_token: bool,
}

#[async_trait]
impl PrivacyHook for OAuthPrivacyHook {
    fn module_id(&self) -> &'static str {
        MODULE_ID
    }

    async fn export(&self, subject: &PrivacySubject) -> Result<PrivacyExportBundle, PrivacyError> {
        let Some(account_id) = subject.account_id else {
            return Ok(PrivacyExportBundle {
                module_id: MODULE_ID.to_owned(),
                records: json!({ "connections": [] }),
            });
        };

        #[cfg(feature = "postgres")]
        {
            let account_uuid = account_id.as_uuid();
            let records = with_tenant_tx(account_id, async move |tx| {
                let connections = db::query!(
                    tx,
                    "SELECT id, provider, provider_account_id, provider_account_label, status,
                            scopes, token_type, access_token_expires_at, last_refreshed_at,
                            revoked_at, created_at,
                            (access_token_encrypted IS NOT NULL) AS has_access_token,
                            (refresh_token_encrypted IS NOT NULL) AS has_refresh_token,
                            (id_token_encrypted IS NOT NULL) AS has_id_token
                     FROM oauth_connections
                     WHERE account_id = {account_uuid}
                     ORDER BY created_at ASC"
                )
                .select_as::<ConnectionExportRow>()
                .await?;

                let exported: Vec<serde_json::Value> = connections
                    .into_iter()
                    .map(|row| {
                        json!({
                            "id": row.id.to_string(),
                            "provider": row.provider,
                            "providerAccountId": row.provider_account_id,
                            "providerAccountLabel": row.provider_account_label,
                            "status": row.status,
                            "scopes": row.scopes,
                            "tokenType": row.token_type,
                            "accessTokenExpiresAt": row.access_token_expires_at.map(|ts| ts.to_string()),
                            "lastRefreshedAt": row.last_refreshed_at.map(|ts| ts.to_string()),
                            "revokedAt": row.revoked_at.map(|ts| ts.to_string()),
                            "createdAt": row.created_at.to_string(),
                            "hasAccessToken": row.has_access_token,
                            "hasRefreshToken": row.has_refresh_token,
                            "hasIdToken": row.has_id_token,
                        })
                    })
                    .collect();

                Ok(json!({ "connections": exported }))
            })
            .await
            .map_err(|error| PrivacyError::HookFailed {
                module_id: MODULE_ID.to_owned(),
                operation: "export",
                message: error.to_string(),
            })?;

            Ok(PrivacyExportBundle {
                module_id: MODULE_ID.to_owned(),
                records,
            })
        }

        #[cfg(not(feature = "postgres"))]
        {
            let _ = account_id;
            Err(PrivacyError::HookFailed {
                module_id: MODULE_ID.to_owned(),
                operation: "export",
                message: "postgres feature is disabled".to_owned(),
            })
        }
    }

    async fn delete(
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
            let affected = with_tenant_tx(account_id, async move |tx| {
                let states = db::query!(
                    tx,
                    "DELETE FROM oauth_states WHERE account_id = {account_uuid}"
                )
                .statement()
                .await?;
                let connections = db::query!(
                    tx,
                    "DELETE FROM oauth_connections WHERE account_id = {account_uuid}"
                )
                .statement()
                .await?;
                Ok(states.rows_affected() + connections.rows_affected())
            })
            .await
            .map_err(|error| PrivacyError::HookFailed {
                module_id: MODULE_ID.to_owned(),
                operation: "delete",
                message: error.to_string(),
            })?;

            Ok(PrivacyOperationReport {
                module_id: MODULE_ID.to_owned(),
                records_affected: affected,
                retained_reason: None,
            })
        }

        #[cfg(not(feature = "postgres"))]
        {
            let _ = account_id;
            Err(PrivacyError::HookFailed {
                module_id: MODULE_ID.to_owned(),
                operation: "delete",
                message: "postgres feature is disabled".to_owned(),
            })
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
            let affected = with_tenant_tx(account_id, async move |tx| {
                let states = db::query!(
                    tx,
                    "DELETE FROM oauth_states WHERE account_id = {account_uuid}"
                )
                .statement()
                .await?;
                let connections = db::query!(
                    tx,
                    "UPDATE oauth_connections SET
                        status = 'revoked',
                        revoked_at = COALESCE(revoked_at, now()),
                        access_token_encrypted = NULL,
                        refresh_token_encrypted = NULL,
                        id_token_encrypted = NULL,
                        provider_account_label = NULL,
                        connected_by_user_id = NULL,
                        last_error_code = NULL,
                        metadata = '{{}}'::jsonb,
                        updated_at = now()
                     WHERE account_id = {account_uuid}"
                )
                .statement()
                .await?;
                Ok(states.rows_affected() + connections.rows_affected())
            })
            .await
            .map_err(|error| PrivacyError::HookFailed {
                module_id: MODULE_ID.to_owned(),
                operation: "anonymize",
                message: error.to_string(),
            })?;

            Ok(PrivacyOperationReport {
                module_id: MODULE_ID.to_owned(),
                records_affected: affected,
                retained_reason: None,
            })
        }

        #[cfg(not(feature = "postgres"))]
        {
            let _ = account_id;
            Err(PrivacyError::HookFailed {
                module_id: MODULE_ID.to_owned(),
                operation: "anonymize",
                message: "postgres feature is disabled".to_owned(),
            })
        }
    }
}
