//! Privacy (GDPR/LGPD) extension hook for `kit-notifications`.

use async_trait::async_trait;
use kit_core::extensions::{
    PrivacyError, PrivacyExportBundle, PrivacyHook, PrivacyOperationReport, PrivacySubject,
};
use serde_json::json;

#[cfg(feature = "postgres")]
use {kit_core::tenancy::with_tenant_tx, laravel::db, serde::Serialize, uuid::Uuid};

use crate::provider::MODULE_ID;

/// Privacy hook covering `notifications` and `notification_preferences`.
#[derive(Debug, Clone, Copy, Default)]
pub struct NotificationsPrivacyHook;

impl NotificationsPrivacyHook {
    /// Create a new notifications privacy hook.
    #[must_use]
    pub const fn new() -> Self {
        Self
    }
}

#[cfg(feature = "postgres")]
fn hook_failed(operation: &'static str, error: impl std::fmt::Display) -> PrivacyError {
    PrivacyError::HookFailed {
        module_id: MODULE_ID.to_owned(),
        operation,
        message: error.to_string(),
    }
}

#[cfg(feature = "postgres")]
#[derive(Debug, db::FromRow, Serialize)]
struct NotificationExportRow {
    id: Uuid,
    account_id: Uuid,
    user_id: Uuid,
    category: String,
    kind: String,
    title: String,
    body: String,
    action_url: Option<String>,
    payload: serde_json::Value,
    dedup_key: Option<String>,
    read_at: Option<jiff::Timestamp>,
    created_at: jiff::Timestamp,
}

#[cfg(feature = "postgres")]
#[derive(Debug, db::FromRow, Serialize)]
struct PreferenceExportRow {
    id: Uuid,
    account_id: Uuid,
    user_id: Uuid,
    category: String,
    channel: String,
    enabled: bool,
    created_at: jiff::Timestamp,
    updated_at: jiff::Timestamp,
}

#[cfg(feature = "postgres")]
async fn scrub_user_notifications(
    subject: &PrivacySubject,
    operation: &'static str,
    delete: bool,
) -> Result<PrivacyOperationReport, PrivacyError> {
    let Some(account_id) = subject.account_id else {
        return Ok(PrivacyOperationReport {
            module_id: MODULE_ID.to_owned(),
            records_affected: 0,
            retained_reason: None,
        });
    };
    let account_uuid = account_id.as_uuid();
    let user_uuid = subject.user_id.as_uuid();
    let affected = with_tenant_tx(account_id, async move |tx| {
        let mut affected = 0_u64;
        if delete {
            let notifications = db::query!(
                tx,
                "DELETE FROM notifications
                WHERE account_id = {account_uuid} AND user_id = {user_uuid}"
            )
            .statement()
            .await?;
            affected += notifications.rows_affected();
            let preferences = db::query!(
                tx,
                "DELETE FROM notification_preferences
                WHERE account_id = {account_uuid} AND user_id = {user_uuid}"
            )
            .statement()
            .await?;
            affected += preferences.rows_affected();
        } else {
            let notifications = db::query!(
                tx,
                "UPDATE notifications
                SET title = '[redacted]',
                    body = '',
                    action_url = NULL,
                    payload = '{{}}'::jsonb,
                    dedup_key = NULL
                WHERE account_id = {account_uuid}
                  AND user_id = {user_uuid}
                  AND (
                      title <> '[redacted]'
                      OR body <> ''
                      OR action_url IS NOT NULL
                      OR payload <> '{{}}'::jsonb
                      OR dedup_key IS NOT NULL
                  )"
            )
            .statement()
            .await?;
            affected += notifications.rows_affected();
            let preferences = db::query!(
                tx,
                "DELETE FROM notification_preferences
                WHERE account_id = {account_uuid} AND user_id = {user_uuid}"
            )
            .statement()
            .await?;
            affected += preferences.rows_affected();
        }
        Ok(affected)
    })
    .await
    .map_err(|error| hook_failed(operation, error))?;

    Ok(PrivacyOperationReport {
        module_id: MODULE_ID.to_owned(),
        records_affected: affected,
        retained_reason: None,
    })
}

#[async_trait]
impl PrivacyHook for NotificationsPrivacyHook {
    fn module_id(&self) -> &'static str {
        MODULE_ID
    }

    async fn export(&self, subject: &PrivacySubject) -> Result<PrivacyExportBundle, PrivacyError> {
        let Some(account_id) = subject.account_id else {
            return Ok(PrivacyExportBundle {
                module_id: MODULE_ID.to_owned(),
                records: json!({ "notifications": [], "preferences": [] }),
            });
        };

        #[cfg(feature = "postgres")]
        {
            let account_uuid = account_id.as_uuid();
            let user_uuid = subject.user_id.as_uuid();
            let (notifications, preferences) = with_tenant_tx(account_id, async move |tx| {
                let notifications = db::query!(
                    tx,
                    "SELECT id,
                            account_id,
                            user_id,
                            category,
                            kind,
                            title,
                            body,
                            action_url,
                            payload,
                            dedup_key,
                            read_at,
                            created_at
                    FROM notifications
                    WHERE account_id = {account_uuid} AND user_id = {user_uuid}
                    ORDER BY created_at ASC, id ASC"
                )
                .select_as::<NotificationExportRow>()
                .await?;
                let preferences = db::query!(
                    tx,
                    "SELECT id,
                            account_id,
                            user_id,
                            category,
                            channel,
                            enabled,
                            created_at,
                            updated_at
                    FROM notification_preferences
                    WHERE account_id = {account_uuid} AND user_id = {user_uuid}
                    ORDER BY category ASC, channel ASC"
                )
                .select_as::<PreferenceExportRow>()
                .await?;
                Ok((notifications, preferences))
            })
            .await
            .map_err(|error| hook_failed("export", error))?;

            Ok(PrivacyExportBundle {
                module_id: MODULE_ID.to_owned(),
                records: json!({
                    "notifications": notifications,
                    "preferences": preferences
                }),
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
        #[cfg(feature = "postgres")]
        {
            scrub_user_notifications(subject, "delete", true).await
        }
        #[cfg(not(feature = "postgres"))]
        {
            let _ = subject;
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
        #[cfg(feature = "postgres")]
        {
            scrub_user_notifications(subject, "anonymize", false).await
        }
        #[cfg(not(feature = "postgres"))]
        {
            let _ = subject;
            Err(PrivacyError::HookFailed {
                module_id: MODULE_ID.to_owned(),
                operation: "anonymize",
                message: "postgres feature is disabled".to_owned(),
            })
        }
    }
}
