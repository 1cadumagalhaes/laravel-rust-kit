//! Privacy orchestration: exports, deletions, anonymization, and consent.
//!
//! Every database statement runs inside
//! [`with_tenant_tx`](kit_core::tenancy::with_tenant_tx), so the fail-closed
//! row level security policies on the privacy tables are always satisfied and a
//! caller can never read or write another tenant's privacy records.
//!
//! Exported documents pass through the defense-in-depth
//! [`sanitize_export_value`] sanitizer before they are stored, and the audit
//! events the service emits carry identifiers and counters only: never record
//! bodies, tokens, or personal data.

use std::collections::BTreeSet;
use std::sync::Arc;

use async_trait::async_trait;
use bytes::Bytes;
use kit_core::extensions::{
    AuditEvent, AuditRegistry, PrivacyError, PrivacyExportBundle, PrivacyHook,
    PrivacyOperationReport, PrivacyRegistry, PrivacySubject,
};
use kit_core::i18n::IsoDateTime;
use kit_core::storage::{
    BatchDeleteResult, SignedUrlMethod, SignedUrlOptions, StorageDriver, TenantScopedStorage,
};
use kit_core::tenancy::{AccountId, ActorContext, UserId, with_tenant_tx};
use laravel::db;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::config::{
    AUDIT_CONSENT_GRANTED, AUDIT_CONSENT_WITHDRAWN, AUDIT_DELETION_BLOCKED_SOLE_OWNER,
    AUDIT_DELETION_COMPLETED, AUDIT_DELETION_FAILED, AUDIT_EXPORT_COMPLETED, AUDIT_EXPORT_FAILED,
    AUDIT_EXPORT_DOWNLOAD_URL_ISSUED, MODULE_ID,
};
use crate::dto::{
    PrivacyConsentDto, PrivacyConsentStatusDto, PrivacyDeletionModeDto, PrivacyDeletionRequestDto,
    PrivacyDeletionScopeDto, PrivacyDeletionStatusDto, PrivacyExportRequestDto,
    PrivacyExportStatusDto, PrivacyModuleReportDto, PrivacyRetentionNoticeDto,
    PrivacySettingsPageProps,
};
use crate::error::PrivacyServiceError;
use crate::guard::{SoleOwnerBlock, SoleOwnerGuard};
use crate::sanitizer::sanitize_export_value;
use crate::storage::PrivacyStorage;

/// Longest message recorded on a failed row or reported to a caller.
const MAX_ERROR_MESSAGE_CHARS: usize = 500;
/// How many rows each list method returns.
const LIST_LIMIT: i64 = 100;
/// Longest accepted consent purpose or policy version.
const MAX_CONSENT_TOKEN_CHARS: usize = 100;
/// Why consent history survives a deletion.
const CONSENT_RETAINED_REASON: &str = "consent history retained for compliance proof";
/// Schema version of the exported document.
const EXPORT_SCHEMA_VERSION: u32 = 1;

/// A completed export with a freshly minted download URL.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompletedExport {
    /// The stored export request.
    pub request: PrivacyExportRequestDto,
    /// Short-lived signed download URL.
    pub download_url: String,
    /// When the signed URL stops working.
    pub download_expires_at: IsoDateTime,
}

/// Input for [`PrivacyService::record_consent`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordConsentInput {
    /// What the consent covers, such as `marketing_email`.
    pub purpose: String,
    /// Version of the policy the subject accepted.
    pub policy_version: String,
    /// Where the consent was collected; defaults to `settings`.
    pub source: Option<String>,
    /// Requester IP address, stored for proof and scrubbed on deletion.
    pub ip_address: Option<String>,
    /// Requester user agent, stored for proof and scrubbed on deletion.
    pub user_agent: Option<String>,
    /// Extra structured metadata.
    pub metadata: Value,
}

impl RecordConsentInput {
    /// Build an input with only the required fields.
    #[must_use]
    pub fn new(purpose: impl Into<String>, policy_version: impl Into<String>) -> Self {
        Self {
            purpose: purpose.into(),
            policy_version: policy_version.into(),
            source: None,
            ip_address: None,
            user_agent: None,
            metadata: json!({}),
        }
    }
}

/// The privacy orchestration service.
#[derive(Clone)]
pub struct PrivacyService {
    privacy_registry: PrivacyRegistry,
    audit_registry: AuditRegistry,
    storage: PrivacyStorage,
    sole_owner_guard: Arc<dyn SoleOwnerGuard>,
    config: crate::config::PrivacyConfig,
}

impl std::fmt::Debug for PrivacyService {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PrivacyService")
            .field("privacy_registry", &self.privacy_registry)
            .field("audit_registry", &self.audit_registry)
            .field("storage", &self.storage)
            .field("sole_owner_guard", &"[dyn SoleOwnerGuard]")
            .field("config", &self.config)
            .finish()
    }
}

impl PrivacyService {
    /// Assemble the service from its collaborators.
    #[must_use]
    pub fn new(
        privacy_registry: PrivacyRegistry,
        audit_registry: AuditRegistry,
        storage: PrivacyStorage,
        sole_owner_guard: Arc<dyn SoleOwnerGuard>,
        config: crate::config::PrivacyConfig,
    ) -> Self {
        Self {
            privacy_registry,
            audit_registry,
            storage,
            sole_owner_guard,
            config,
        }
    }

    /// The module configuration.
    #[must_use]
    pub fn config(&self) -> &crate::config::PrivacyConfig {
        &self.config
    }

    /// The privacy registry the service dispatches to.
    #[must_use]
    pub fn privacy_registry(&self) -> &PrivacyRegistry {
        &self.privacy_registry
    }

    // -----------------------------------------------------------------
    // Exports
    // -----------------------------------------------------------------

    /// Run every privacy hook, sanitize the bundles, store the document
    /// privately, and return a short-lived signed download URL.
    ///
    /// # Errors
    ///
    /// Returns [`PrivacyServiceError::Hook`] when a module fails,
    /// [`PrivacyServiceError::Storage`] when the document cannot be stored or
    /// signed, [`PrivacyServiceError::Audit`] when the audit sink fails after a
    /// successful export, and [`PrivacyServiceError::Database`] on SQL failure.
    pub async fn request_export(
        &self,
        account_id: AccountId,
        user_id: UserId,
        scope_to_account: bool,
    ) -> Result<CompletedExport, PrivacyServiceError> {
        let request_id = Uuid::now_v7();
        let scope = if scope_to_account {
            PrivacyDeletionScopeDto::Account
        } else {
            PrivacyDeletionScopeDto::Global
        };
        self.insert_export_request(request_id, account_id, user_id, scope)
            .await?;

        let subject = PrivacySubject {
            user_id,
            account_id: scope_to_account.then_some(account_id),
        };

        let mut staged_object_key: Option<String> = None;
        let result = self
            .run_export(
                account_id,
                user_id,
                request_id,
                scope_to_account,
                scope,
                &subject,
                &mut staged_object_key,
            )
            .await;

        match result {
            Ok(completed) => {
                let request = &completed.request;
                self.audit_registry
                    .dispatch(&AuditEvent {
                        account_id: Some(account_id),
                        actor_id: Some(user_id),
                        target_type: Some("privacy_export".to_owned()),
                        target_id: Some(request_id.to_string()),
                        ..AuditEvent::new(
                            AUDIT_EXPORT_COMPLETED,
                            json!({
                                "request_id": request_id.to_string(),
                                "scope": scope.as_str(),
                                "module_count": request.modules_exported.len(),
                                "size_bytes": request.size_bytes.unwrap_or(0),
                                "redacted_field_count": request.redacted_field_count,
                                "sha256_hex": request.sha256_hex.clone().unwrap_or_default(),
                            }),
                        )
                    })
                    .await?;
                Ok(completed)
            }
            Err(error) => {
                if let Some(object_key) = staged_object_key {
                    let tenant_storage =
                        TenantScopedStorage::new(account_id, self.storage.clone());
                    if let Err(cleanup) = tenant_storage.delete(&object_key).await {
                        tracing::warn!(
                            request_id = %request_id,
                            object_key = %object_key,
                            error = %cleanup,
                            "staged privacy export could not be cleaned up after failure"
                        );
                    }
                }
                let message = sanitize_error_message(&error.to_string());
                if let Err(secondary) = self
                    .mark_export_failed(account_id, request_id, &message)
                    .await
                {
                    tracing::warn!(
                        request_id = %request_id,
                        error = %secondary,
                        "privacy export failure could not be recorded"
                    );
                }
                self.emit_export_failed(account_id, user_id, request_id, scope)
                    .await;
                Err(error)
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    async fn run_export(
        &self,
        account_id: AccountId,
        user_id: UserId,
        request_id: Uuid,
        scope_to_account: bool,
        scope: PrivacyDeletionScopeDto,
        subject: &PrivacySubject,
        staged_object_key: &mut Option<String>,
    ) -> Result<CompletedExport, PrivacyServiceError> {
        let bundles = self
            .privacy_registry
            .export_all(subject)
            .await
            .map_err(PrivacyServiceError::Hook)?;

        let mut redacted_field_count = 0_u64;
        let mut modules_exported = Vec::with_capacity(bundles.len());
        let mut modules = Vec::with_capacity(bundles.len());
        for bundle in bundles {
            let (records, redacted) = sanitize_export_value(bundle.records);
            redacted_field_count += redacted;
            modules_exported.push(bundle.module_id.clone());
            modules.push(json!({
                "moduleId": bundle.module_id,
                "records": records,
            }));
        }

        let exported_at = IsoDateTime::now();
        let document = json!({
            "schemaVersion": EXPORT_SCHEMA_VERSION,
            "requestId": request_id.to_string(),
            "exportedAt": exported_at.to_rfc3339(),
            "subject": {
                "userId": user_id.to_string(),
                "accountId": scope_to_account.then(|| account_id.to_string()),
                "scope": scope.as_str(),
            },
            "redactedFieldCount": redacted_field_count,
            "modules": modules,
        });
        let bytes = serde_json::to_vec(&document).map_err(|error| {
            PrivacyServiceError::InvalidInput(format!(
                "the privacy export could not be serialized: {error}"
            ))
        })?;
        let sha256_hex = hex::encode(Sha256::digest(&bytes));
        let size_bytes = u64::try_from(bytes.len()).unwrap_or(u64::MAX);

        let object_key = format!("privacy-exports/{user_id}/{request_id}.json");
        let tenant_storage = TenantScopedStorage::new(account_id, self.storage.clone());
        tenant_storage
            .put(
                &object_key,
                Bytes::from(bytes),
                Some("application/json"),
            )
            .await?;
        *staged_object_key = Some(object_key.clone());

        let now = IsoDateTime::now();
        let download_expires_at = deadline(now, self.config.export_url_ttl_secs)?;
        let expires_at = deadline(now, self.config.export_retention_secs)?;
        let download_url = mint_download_url(
            &tenant_storage,
            &object_key,
            self.config.export_url_ttl_secs,
        )
        .await?;

        let request = self
            .mark_export_completed(
                account_id,
                request_id,
                &object_key,
                &sha256_hex,
                size_bytes,
                redacted_field_count,
                &modules_exported,
                expires_at,
            )
            .await?;

        Ok(CompletedExport {
            request,
            download_url,
            download_expires_at,
        })
    }

    /// Mint a fresh short-lived download URL for an existing export.
    ///
    /// The URL lifetime is clamped to the export's remaining retention window,
    /// so a URL never outlives the object it points at.
    ///
    /// # Errors
    ///
    /// Returns [`PrivacyServiceError::NotFound`] when the request does not
    /// belong to `(account_id, user_id)`, [`PrivacyServiceError::ExportExpired`]
    /// once the retention window has passed, and
    /// [`PrivacyServiceError::InvalidInput`] when the export never completed.
    pub async fn issue_export_download_url(
        &self,
        account_id: AccountId,
        user_id: UserId,
        request_id: Uuid,
    ) -> Result<CompletedExport, PrivacyServiceError> {
        let row = self
            .export_row_for_subject(account_id, user_id, request_id)
            .await?
            .ok_or_else(|| {
                PrivacyServiceError::NotFound(format!("export request `{request_id}`"))
            })?;

        let status = row.status();
        match status {
            PrivacyExportStatusDto::Completed => {}
            PrivacyExportStatusDto::Expired => {
                return Err(PrivacyServiceError::ExportExpired(request_id.to_string()));
            }
            other => {
                return Err(PrivacyServiceError::InvalidInput(format!(
                    "export request `{request_id}` is `{other}`, not downloadable"
                )));
            }
        }

        let Some(expires_at) = row.expires_at.map(IsoDateTime::from_timestamp) else {
            self.mark_export_expired(account_id, request_id).await?;
            return Err(PrivacyServiceError::ExportExpired(request_id.to_string()));
        };
        let now = IsoDateTime::now();
        let remaining = remaining_seconds(expires_at, now);
        if remaining == 0 {
            self.mark_export_expired(account_id, request_id).await?;
            return Err(PrivacyServiceError::ExportExpired(request_id.to_string()));
        }
        let object_key = row.storage_object_key.clone().ok_or_else(|| {
            PrivacyServiceError::Database(format!(
                "export request `{request_id}` completed without a storage object"
            ))
        })?;
        let ttl = self.config.export_url_ttl_secs.min(remaining);

        let tenant_storage = TenantScopedStorage::new(account_id, self.storage.clone());
        let download_url = mint_download_url(&tenant_storage, &object_key, ttl).await?;
        let download_expires_at = deadline(now, ttl)?;

        self.audit_registry
            .dispatch(&AuditEvent {
                account_id: Some(account_id),
                actor_id: Some(user_id),
                target_type: Some("privacy_export".to_owned()),
                target_id: Some(request_id.to_string()),
                ..AuditEvent::new(
                    AUDIT_EXPORT_DOWNLOAD_URL_ISSUED,
                    json!({
                        "request_id": request_id.to_string(),
                        "expires_in_seconds": ttl,
                    }),
                )
            })
            .await?;

        Ok(CompletedExport {
            request: row.into_dto(),
            download_url,
            download_expires_at,
        })
    }

    /// Recent export requests for one subject.
    ///
    /// # Errors
    ///
    /// Returns [`PrivacyServiceError::Database`] when the query fails.
    pub async fn list_exports(
        &self,
        account_id: AccountId,
        user_id: UserId,
    ) -> Result<Vec<PrivacyExportRequestDto>, PrivacyServiceError> {
        let user = user_id.as_uuid();
        let limit = LIST_LIMIT;
        let rows = with_tenant_tx(account_id, async move |tx| {
            db::query!(
                tx,
                "SELECT id, account_id, user_id, scope, status, storage_object_key, sha256_hex,
                        size_bytes, redacted_field_count, modules_exported, error_message,
                        expires_at, completed_at, created_at, updated_at
                 FROM privacy_export_requests
                 WHERE user_id = {user}
                 ORDER BY created_at DESC, id DESC
                 LIMIT {limit}"
            )
            .select_as::<ExportRow>()
            .await
        })
        .await
        .map_err(db_error)?;
        Ok(rows.into_iter().map(ExportRow::into_dto).collect())
    }

    /// Purge the stored objects of this account's export requests whose retention window closed.
    ///
    /// Every completed request past `expires_at` is marked `expired` inside the
    /// tenant transaction, and the staged objects it points at are removed with
    /// one batched delete per backend instead of one request per object. A key
    /// the backend refuses is reported in [`BatchDeleteResult::failures`] and
    /// logged, never a reason to keep the rest of the sweep out of the bucket.
    ///
    /// The number of requests swept is `deleted_count() + failures.len()`: both
    /// sides of the result name objects that only expired requests pointed at.
    ///
    /// # Errors
    ///
    /// Returns [`PrivacyServiceError::Database`] when the tenant transaction
    /// fails, or [`PrivacyServiceError::Storage`] when the batch itself fails.
    pub async fn purge_expired_exports(
        &self,
        account_id: AccountId,
    ) -> Result<BatchDeleteResult, PrivacyServiceError> {
        let rows = with_tenant_tx(account_id, async move |tx| {
            db::query!(
                tx,
                "UPDATE privacy_export_requests
                 SET status = 'expired', updated_at = now()
                 WHERE status = 'completed'
                   AND expires_at IS NOT NULL
                   AND expires_at <= now()
                   AND storage_object_key IS NOT NULL
                 RETURNING storage_object_key"
            )
            .select_as::<ExportObjectKeyRow>()
            .await
        })
        .await
        .map_err(db_error)?;

        let keys: Vec<String> = rows
            .into_iter()
            .filter_map(|row| row.storage_object_key)
            .collect();
        if keys.is_empty() {
            return Ok(BatchDeleteResult::default());
        }

        let tenant_storage = TenantScopedStorage::new(account_id, self.storage.clone());
        let result = tenant_storage.delete_many(&keys).await?;
        for failure in &result.failures {
            tracing::warn!(
                account_id = %account_id,
                object_key = %failure.key,
                code = ?failure.code,
                error = %failure.message,
                "expired privacy export object could not be deleted"
            );
        }
        Ok(result)
    }

    // -----------------------------------------------------------------
    // Deletions
    // -----------------------------------------------------------------

    /// Delete or anonymize the subject's data across every registered module.
    ///
    /// A `delete` request first asks the sole-owner guard. When the guard
    /// reports a block, no hook runs at all: the row records
    /// `blocked_sole_owner` and the caller receives
    /// [`PrivacyServiceError::SoleOwnerBlocked`].
    ///
    /// [`SoleOwnerGuard`] is the authoritative pre-hook gate, so modules never
    /// partially mutate state before a refusal. Hook-level sole-owner refusals
    /// are still detected as defense in depth and surface the same
    /// [`PrivacyServiceError::SoleOwnerBlocked`] result while preserving every
    /// module report and retention notice on the recorded row.
    ///
    /// # Errors
    ///
    /// Returns [`PrivacyServiceError::Forbidden`] when self-service deletion is
    /// disabled, [`PrivacyServiceError::SoleOwnerBlocked`] for a blocked sole
    /// owner, [`PrivacyServiceError::Hook`] when a module fails, and
    /// [`PrivacyServiceError::Database`] on SQL failure.
    pub async fn request_deletion(
        &self,
        account_id: AccountId,
        user_id: UserId,
        mode: PrivacyDeletionModeDto,
        scope: PrivacyDeletionScopeDto,
        reason: Option<String>,
    ) -> Result<PrivacyDeletionRequestDto, PrivacyServiceError> {
        if !self.config.allow_self_deletion {
            return Err(PrivacyServiceError::Forbidden(
                "self-service deletion is disabled for this application".to_owned(),
            ));
        }

        let request_id = Uuid::now_v7();
        let reason = normalize_reason(reason);
        self.insert_deletion_request(request_id, account_id, user_id, mode, scope, &reason)
            .await?;

        let subject = PrivacySubject {
            user_id,
            account_id: (scope == PrivacyDeletionScopeDto::Account).then_some(account_id),
        };

        if mode == PrivacyDeletionModeDto::Delete {
            let blocks = match self.sole_owner_guard.check_sole_owner(&subject).await {
                Ok(blocks) => blocks,
                Err(error) => {
                    self.record_deletion_failure(
                        account_id,
                        user_id,
                        request_id,
                        mode,
                        scope,
                        &error.to_string(),
                    )
                    .await;
                    return Err(error);
                }
            };
            if !blocks.is_empty() {
                let notices: Vec<PrivacyRetentionNoticeDto> = blocks
                    .iter()
                    .map(|block| PrivacyRetentionNoticeDto {
                        module_id: crate::config::MODULE_ID.to_owned(),
                        reason: block.reason.clone(),
                    })
                    .collect();
                if let Err(secondary) = self
                    .mark_deletion_blocked(account_id, request_id, &notices, None)
                    .await
                {
                    tracing::warn!(
                        request_id = %request_id,
                        error = %secondary,
                        "sole owner deletion block could not be recorded"
                    );
                }
                self.emit_deletion_blocked(account_id, user_id, request_id)
                    .await;
                return Err(PrivacyServiceError::SoleOwnerBlocked(blocks));
            }
        }

        let reports = match mode {
            PrivacyDeletionModeDto::Delete => self.privacy_registry.delete_all(&subject).await,
            PrivacyDeletionModeDto::Anonymize => self.privacy_registry.anonymize_all(&subject).await,
        };

        let reports = match reports {
            Ok(reports) => reports,
            Err(error) => {
                self.record_deletion_failure(
                    account_id,
                    user_id,
                    request_id,
                    mode,
                    scope,
                    &error.to_string(),
                )
                .await;
                return Err(PrivacyServiceError::Hook(error));
            }
        };

        let notices = retention_notices(&reports);
        let sole_owner_refusals: Vec<PrivacyRetentionNoticeDto> = reports
            .iter()
            .filter(|report| is_sole_owner_refusal(report))
            .map(|report| PrivacyRetentionNoticeDto {
                module_id: report.module_id.clone(),
                reason: report
                    .retained_reason
                    .clone()
                    .unwrap_or_else(|| "sole owner".to_owned()),
            })
            .collect();

        if !sole_owner_refusals.is_empty() {
            let blocks: Vec<SoleOwnerBlock> = sole_owner_refusals
                .iter()
                .map(|notice| SoleOwnerBlock {
                    account_id,
                    account_name: None,
                    member_count: 0,
                    reason: notice.reason.clone(),
                })
                .collect();
            if let Err(secondary) = self
                .mark_deletion_blocked(account_id, request_id, &notices, Some(&reports))
                .await
            {
                tracing::warn!(
                    request_id = %request_id,
                    error = %secondary,
                    "sole owner deletion block could not be recorded"
                );
            }
            self.emit_deletion_blocked(account_id, user_id, request_id)
                .await;
            return Err(PrivacyServiceError::SoleOwnerBlocked(blocks));
        }

        let status = if notices.is_empty() {
            PrivacyDeletionStatusDto::Completed
        } else {
            PrivacyDeletionStatusDto::Retained
        };
        let request = match self
            .mark_deletion_finished(account_id, request_id, status, &reports, &notices)
            .await
        {
            Ok(request) => request,
            Err(error) => {
                self.record_deletion_failure(
                    account_id,
                    user_id,
                    request_id,
                    mode,
                    scope,
                    &error.to_string(),
                )
                .await;
                return Err(error);
            }
        };

        let records_affected: u64 = reports.iter().map(|report| report.records_affected).sum();
        self.audit_registry
            .dispatch(&AuditEvent {
                account_id: Some(account_id),
                actor_id: Some(user_id),
                target_type: Some("privacy_deletion".to_owned()),
                target_id: Some(request_id.to_string()),
                ..AuditEvent::new(
                    AUDIT_DELETION_COMPLETED,
                    json!({
                        "request_id": request_id.to_string(),
                        "mode": mode.as_str(),
                        "scope": scope.as_str(),
                        "status": status.as_str(),
                        "module_count": reports.len(),
                        "records_affected": records_affected,
                        "retention_notice_count": notices.len(),
                    }),
                )
            })
            .await?;

        Ok(request)
    }

    /// Recent deletion requests for one subject.
    ///
    /// # Errors
    ///
    /// Returns [`PrivacyServiceError::Database`] when the query fails.
    pub async fn list_deletions(
        &self,
        account_id: AccountId,
        user_id: UserId,
    ) -> Result<Vec<PrivacyDeletionRequestDto>, PrivacyServiceError> {
        let user = user_id.as_uuid();
        let limit = LIST_LIMIT;
        let rows = with_tenant_tx(account_id, async move |tx| {
            db::query!(
                tx,
                "SELECT id, account_id, user_id, mode, scope, status, reason, module_reports,
                        retention_notices, error_message, completed_at, created_at, updated_at
                 FROM privacy_deletion_requests
                 WHERE user_id = {user}
                 ORDER BY created_at DESC, id DESC
                 LIMIT {limit}"
            )
            .select_as::<DeletionRow>()
            .await
        })
        .await
        .map_err(db_error)?;
        Ok(rows.into_iter().map(DeletionRow::into_dto).collect())
    }

    // -----------------------------------------------------------------
    // Consent
    // -----------------------------------------------------------------

    /// Record consent, idempotently for an unchanged policy version.
    ///
    /// When an active `granted` row exists for the same purpose and policy
    /// version, the existing row is returned and no audit event is emitted.
    /// When the policy version changed, the old row is withdrawn and a fresh
    /// `granted` row is inserted.
    ///
    /// # Errors
    ///
    /// Returns [`PrivacyServiceError::InvalidInput`] for an empty or
    /// malformed purpose/version, and [`PrivacyServiceError::Database`] on SQL
    /// failure.
    pub async fn record_consent(
        &self,
        account_id: AccountId,
        user_id: UserId,
        input: RecordConsentInput,
    ) -> Result<PrivacyConsentDto, PrivacyServiceError> {
        let purpose = input.purpose.trim().to_owned();
        let policy_version = input.policy_version.trim().to_owned();
        validate_consent_token("purpose", &purpose)?;
        validate_consent_token("policy_version", &policy_version)?;
        if !input.metadata.is_object() {
            return Err(PrivacyServiceError::InvalidInput(
                "consent metadata must be a JSON object".to_owned(),
            ));
        }

        let source = input
            .source
            .clone()
            .map(|value| value.trim().to_owned())
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| "settings".to_owned());
        let ip_address = input.ip_address.clone();
        let user_agent = input.user_agent.clone();
        let metadata = input.metadata.clone();

        let mut attempts = 0_u32;
        let (dto, granted) = loop {
            attempts += 1;
            let result = self
                .record_consent_tx(
                    account_id,
                    user_id,
                    purpose.clone(),
                    policy_version.clone(),
                    source.clone(),
                    ip_address.clone(),
                    user_agent.clone(),
                    metadata.clone(),
                )
                .await;
            match result {
                Ok(result) => break result,
                Err(error) if db::is_unique_violation(&error) => {
                    if let Some(existing) =
                        self.active_consent_row(account_id, user_id, &purpose).await?
                        && existing.policy_version == policy_version
                    {
                        break (existing.into_dto(), false);
                    }
                    if attempts >= 3 {
                        return Err(PrivacyServiceError::Conflict(format!(
                            "consent for purpose `{purpose}` changed concurrently"
                        )));
                    }
                }
                Err(error) => return Err(db_error(error)),
            }
        };

        if granted {
            self.audit_registry
                .dispatch(&AuditEvent {
                    account_id: Some(account_id),
                    actor_id: Some(user_id),
                    target_type: Some("privacy_consent".to_owned()),
                    target_id: Some(dto.id.clone()),
                    ..AuditEvent::new(
                        AUDIT_CONSENT_GRANTED,
                        json!({
                            "consent_id": dto.id,
                            "purpose": dto.purpose,
                            "policy_version": dto.policy_version,
                        }),
                    )
                })
                .await?;
        }

        Ok(dto)
    }

    #[allow(clippy::too_many_arguments)]
    async fn record_consent_tx(
        &self,
        account_id: AccountId,
        user_id: UserId,
        purpose: String,
        policy_version: String,
        source: String,
        ip_address: Option<String>,
        user_agent: Option<String>,
        metadata: Value,
    ) -> laravel::Result<(PrivacyConsentDto, bool)> {
        let consent_id = Uuid::now_v7();
        let account = account_id.as_uuid();
        let user = user_id.as_uuid();
        let limit = 1_i64;
        with_tenant_tx(account_id, async move |tx| {
            let existing = db::query!(
                tx,
                "SELECT id, account_id, user_id, purpose, policy_version, status, granted_at,
                        withdrawn_at, source, metadata, created_at, updated_at
                 FROM privacy_consents
                 WHERE account_id = {account} AND user_id = {user} AND purpose = {purpose}
                   AND status = 'granted'
                 ORDER BY created_at DESC, id DESC
                 LIMIT {limit}"
            )
            .select_one_as::<ConsentRow>()
            .await?;

            match existing {
                Some(row) if row.policy_version == policy_version => {
                    Ok((row.into_dto(), false))
                }
                Some(row) => {
                    let existing_id = row.id;
                    db::query!(
                        tx,
                        "UPDATE privacy_consents
                         SET status = 'withdrawn', withdrawn_at = now(), updated_at = now()
                         WHERE id = {existing_id}"
                    )
                    .update()
                    .await?;
                    let inserted = db::query!(
                        tx,
                        "INSERT INTO privacy_consents (
                            id, account_id, user_id, purpose, policy_version, status, source,
                            ip_address, user_agent, metadata
                         )
                         VALUES (
                            {consent_id}, {account}, {user}, {purpose}, {policy_version},
                            'granted', {source}, {ip_address}, {user_agent}, {metadata}
                         )
                         RETURNING id, account_id, user_id, purpose, policy_version, status,
                            granted_at, withdrawn_at, source, metadata, created_at, updated_at"
                    )
                    .select_one_as::<ConsentRow>()
                    .await?;
                    let inserted = inserted.ok_or_else(|| {
                        laravel::abort_with(
                            laravel::http::StatusCode::INTERNAL_SERVER_ERROR,
                            "consent insert returned no row",
                        )
                    })?;
                    Ok((inserted.into_dto(), true))
                }
                None => {
                    let inserted = db::query!(
                        tx,
                        "INSERT INTO privacy_consents (
                            id, account_id, user_id, purpose, policy_version, status, source,
                            ip_address, user_agent, metadata
                         )
                         VALUES (
                            {consent_id}, {account}, {user}, {purpose}, {policy_version},
                            'granted', {source}, {ip_address}, {user_agent}, {metadata}
                         )
                         RETURNING id, account_id, user_id, purpose, policy_version, status,
                            granted_at, withdrawn_at, source, metadata, created_at, updated_at"
                    )
                    .select_one_as::<ConsentRow>()
                    .await?;
                    let inserted = inserted.ok_or_else(|| {
                        laravel::abort_with(
                            laravel::http::StatusCode::INTERNAL_SERVER_ERROR,
                            "consent insert returned no row",
                        )
                    })?;
                    Ok((inserted.into_dto(), true))
                }
            }
        })
        .await
    }

    async fn active_consent_row(
        &self,
        account_id: AccountId,
        user_id: UserId,
        purpose: &str,
    ) -> Result<Option<ConsentRow>, PrivacyServiceError> {
        let account = account_id.as_uuid();
        let user = user_id.as_uuid();
        let purpose = purpose.to_owned();
        let limit = 1_i64;
        with_tenant_tx(account_id, async move |tx| {
            db::query!(
                tx,
                "SELECT id, account_id, user_id, purpose, policy_version, status, granted_at,
                        withdrawn_at, source, metadata, created_at, updated_at
                 FROM privacy_consents
                 WHERE account_id = {account} AND user_id = {user} AND purpose = {purpose}
                   AND status = 'granted'
                 ORDER BY created_at DESC, id DESC
                 LIMIT {limit}"
            )
            .select_one_as::<ConsentRow>()
            .await
        })
        .await
        .map_err(db_error)
    }

    /// Withdraw the active consent for `purpose`.
    ///
    /// # Errors
    ///
    /// Returns [`PrivacyServiceError::NotFound`] when no active consent exists,
    /// and [`PrivacyServiceError::Database`] on SQL failure.
    pub async fn withdraw_consent(
        &self,
        account_id: AccountId,
        user_id: UserId,
        purpose: &str,
    ) -> Result<PrivacyConsentDto, PrivacyServiceError> {
        let purpose = purpose.trim().to_owned();
        validate_consent_token("purpose", &purpose)?;
        let account = account_id.as_uuid();
        let user = user_id.as_uuid();
        let purpose_query = purpose.clone();

        let row = with_tenant_tx(account_id, async move |tx| {
            db::query!(
                tx,
                "UPDATE privacy_consents
                 SET status = 'withdrawn', withdrawn_at = now(), updated_at = now()
                 WHERE account_id = {account} AND user_id = {user} AND purpose = {purpose_query}
                   AND status = 'granted'
                 RETURNING id, account_id, user_id, purpose, policy_version, status, granted_at,
                    withdrawn_at, source, metadata, created_at, updated_at"
            )
            .select_one_as::<ConsentRow>()
            .await
        })
        .await
        .map_err(db_error)?
        .ok_or_else(|| {
            PrivacyServiceError::NotFound(format!("active consent for purpose `{purpose}`"))
        })?;

        let dto = row.into_dto();
        self.audit_registry
            .dispatch(&AuditEvent {
                account_id: Some(account_id),
                actor_id: Some(user_id),
                target_type: Some("privacy_consent".to_owned()),
                target_id: Some(dto.id.clone()),
                ..AuditEvent::new(
                    AUDIT_CONSENT_WITHDRAWN,
                    json!({
                        "consent_id": dto.id,
                        "purpose": dto.purpose,
                        "policy_version": dto.policy_version,
                    }),
                )
            })
            .await?;
        Ok(dto)
    }

    /// Consent history for one subject, newest first.
    ///
    /// # Errors
    ///
    /// Returns [`PrivacyServiceError::Database`] when the query fails.
    pub async fn list_consents(
        &self,
        account_id: AccountId,
        user_id: UserId,
    ) -> Result<Vec<PrivacyConsentDto>, PrivacyServiceError> {
        let user = user_id.as_uuid();
        let limit = LIST_LIMIT;
        let rows = with_tenant_tx(account_id, async move |tx| {
            db::query!(
                tx,
                "SELECT id, account_id, user_id, purpose, policy_version, status, granted_at,
                        withdrawn_at, source, metadata, created_at, updated_at
                 FROM privacy_consents
                 WHERE user_id = {user}
                 ORDER BY created_at DESC, id DESC
                 LIMIT {limit}"
            )
            .select_as::<ConsentRow>()
            .await
        })
        .await
        .map_err(db_error)?;
        Ok(rows.into_iter().map(ConsentRow::into_dto).collect())
    }

    /// Props for the `Settings/Privacy` page of the signed-in actor.
    ///
    /// # Errors
    ///
    /// Returns [`PrivacyServiceError::Forbidden`] for an anonymous actor and
    /// [`PrivacyServiceError::Database`] on SQL failure.
    pub async fn page_props(
        &self,
        account_id: AccountId,
        actor: &ActorContext,
    ) -> Result<PrivacySettingsPageProps, PrivacyServiceError> {
        let Some(user_id) = actor.user_id else {
            return Err(PrivacyServiceError::Forbidden(
                "authentication required".to_owned(),
            ));
        };
        Ok(PrivacySettingsPageProps {
            exports: self.list_exports(account_id, user_id).await?,
            deletions: self.list_deletions(account_id, user_id).await?,
            consents: self.list_consents(account_id, user_id).await?,
            allow_self_deletion: self.config.allow_self_deletion,
        })
    }

    // -----------------------------------------------------------------
    // Row helpers
    // -----------------------------------------------------------------

    async fn insert_export_request(
        &self,
        request_id: Uuid,
        account_id: AccountId,
        user_id: UserId,
        scope: PrivacyDeletionScopeDto,
    ) -> Result<(), PrivacyServiceError> {
        let account = account_id.as_uuid();
        let user = user_id.as_uuid();
        let scope = scope.as_str();
        with_tenant_tx(account_id, async move |tx| {
            db::query!(
                tx,
                "INSERT INTO privacy_export_requests (id, account_id, user_id, scope, status)
                 VALUES ({request_id}, {account}, {user}, {scope}, 'processing')"
            )
            .statement()
            .await?;
            Ok(())
        })
        .await
        .map_err(db_error)
    }

    async fn mark_export_failed(
        &self,
        account_id: AccountId,
        request_id: Uuid,
        message: &str,
    ) -> Result<(), PrivacyServiceError> {
        let message = message.to_owned();
        with_tenant_tx(account_id, async move |tx| {
            db::query!(
                tx,
                "UPDATE privacy_export_requests
                 SET status = 'failed', error_message = {message}, updated_at = now()
                 WHERE id = {request_id}"
            )
            .update()
            .await
        })
        .await
        .map_err(db_error)?;
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    async fn mark_export_completed(
        &self,
        account_id: AccountId,
        request_id: Uuid,
        object_key: &str,
        sha256_hex: &str,
        size_bytes: u64,
        redacted_field_count: u64,
        modules_exported: &[String],
        expires_at: IsoDateTime,
    ) -> Result<PrivacyExportRequestDto, PrivacyServiceError> {
        let object_key = object_key.to_owned();
        let sha256_hex = sha256_hex.to_owned();
        let size_bytes = i64::try_from(size_bytes).unwrap_or(i64::MAX);
        let redacted_field_count = i64::try_from(redacted_field_count).unwrap_or(i64::MAX);
        let modules_exported = Value::Array(
            modules_exported
                .iter()
                .map(|module| Value::String(module.clone()))
                .collect(),
        );
        let expires_at: jiff::Timestamp = expires_at.into();
        with_tenant_tx(account_id, async move |tx| {
            db::query!(
                tx,
                "UPDATE privacy_export_requests
                 SET status = 'completed', storage_object_key = {object_key}, sha256_hex = {sha256_hex},
                     size_bytes = {size_bytes}, redacted_field_count = {redacted_field_count},
                     modules_exported = {modules_exported}, expires_at = {expires_at},
                     completed_at = now(), updated_at = now(), error_message = NULL
                 WHERE id = {request_id}
                 RETURNING id, account_id, user_id, scope, status, storage_object_key, sha256_hex,
                    size_bytes, redacted_field_count, modules_exported, error_message,
                    expires_at, completed_at, created_at, updated_at"
            )
            .select_one_as::<ExportRow>()
            .await
        })
        .await
        .map_err(db_error)?
        .map(ExportRow::into_dto)
        .ok_or_else(|| {
            PrivacyServiceError::Database(format!("export request `{request_id}` disappeared"))
        })
    }

    async fn mark_export_expired(
        &self,
        account_id: AccountId,
        request_id: Uuid,
    ) -> Result<(), PrivacyServiceError> {
        with_tenant_tx(account_id, async move |tx| {
            db::query!(
                tx,
                "UPDATE privacy_export_requests
                 SET status = 'expired', updated_at = now()
                 WHERE id = {request_id}"
            )
            .update()
            .await
        })
        .await
        .map_err(db_error)?;
        Ok(())
    }

    async fn export_row_for_subject(
        &self,
        account_id: AccountId,
        user_id: UserId,
        request_id: Uuid,
    ) -> Result<Option<ExportRow>, PrivacyServiceError> {
        let user = user_id.as_uuid();
        with_tenant_tx(account_id, async move |tx| {
            db::query!(
                tx,
                "SELECT id, account_id, user_id, scope, status, storage_object_key, sha256_hex,
                        size_bytes, redacted_field_count, modules_exported, error_message,
                        expires_at, completed_at, created_at, updated_at
                 FROM privacy_export_requests
                 WHERE id = {request_id} AND user_id = {user}"
            )
            .select_one_as::<ExportRow>()
            .await
        })
        .await
        .map_err(db_error)
    }

    async fn insert_deletion_request(
        &self,
        request_id: Uuid,
        account_id: AccountId,
        user_id: UserId,
        mode: PrivacyDeletionModeDto,
        scope: PrivacyDeletionScopeDto,
        reason: &Option<String>,
    ) -> Result<(), PrivacyServiceError> {
        let account = account_id.as_uuid();
        let user = user_id.as_uuid();
        let mode = mode.as_str();
        let scope = scope.as_str();
        let reason = reason.clone();
        with_tenant_tx(account_id, async move |tx| {
            db::query!(
                tx,
                "INSERT INTO privacy_deletion_requests
                    (id, account_id, user_id, mode, scope, status, reason)
                 VALUES ({request_id}, {account}, {user}, {mode}, {scope}, 'processing', {reason})"
            )
            .statement()
            .await?;
            Ok(())
        })
        .await
        .map_err(db_error)
    }

    async fn mark_deletion_blocked(
        &self,
        account_id: AccountId,
        request_id: Uuid,
        notices: &[PrivacyRetentionNoticeDto],
        reports: Option<&[PrivacyOperationReport]>,
    ) -> Result<(), PrivacyServiceError> {
        let notices = serde_json::to_value(notices).map_err(|error| {
            PrivacyServiceError::InvalidInput(format!(
                "retention notices could not be serialized: {error}"
            ))
        })?;
        let reports = match reports {
            Some(reports) => module_reports_value(reports)?,
            None => json!([]),
        };
        let message = "deletion blocked because the user is the sole owner of an organization with active members";
        with_tenant_tx(account_id, async move |tx| {
            db::query!(
                tx,
                "UPDATE privacy_deletion_requests
                 SET status = 'blocked_sole_owner', retention_notices = {notices},
                     module_reports = {reports}, error_message = {message},
                     completed_at = now(), updated_at = now()
                 WHERE id = {request_id}"
            )
            .update()
            .await
        })
        .await
        .map_err(db_error)?;
        Ok(())
    }

    async fn mark_deletion_finished(
        &self,
        account_id: AccountId,
        request_id: Uuid,
        status: PrivacyDeletionStatusDto,
        reports: &[PrivacyOperationReport],
        notices: &[PrivacyRetentionNoticeDto],
    ) -> Result<PrivacyDeletionRequestDto, PrivacyServiceError> {
        let status = status.as_str();
        let reports = module_reports_value(reports)?;
        let notices = serde_json::to_value(notices).map_err(|error| {
            PrivacyServiceError::InvalidInput(format!(
                "retention notices could not be serialized: {error}"
            ))
        })?;
        with_tenant_tx(account_id, async move |tx| {
            db::query!(
                tx,
                "UPDATE privacy_deletion_requests
                 SET status = {status}, module_reports = {reports}, retention_notices = {notices},
                     completed_at = now(), updated_at = now(), error_message = NULL
                 WHERE id = {request_id}
                 RETURNING id, account_id, user_id, mode, scope, status, reason, module_reports,
                    retention_notices, error_message, completed_at, created_at, updated_at"
            )
            .select_one_as::<DeletionRow>()
            .await
        })
        .await
        .map_err(db_error)?
        .map(DeletionRow::into_dto)
        .ok_or_else(|| {
            PrivacyServiceError::Database(format!("deletion request `{request_id}` disappeared"))
        })
    }

    /// Record a failed deletion and emit the failure audit event.
    ///
    /// The primary failure is what the caller sees: an audit or update failure
    /// on this path is logged, never substituted for the real error.
    async fn record_deletion_failure(
        &self,
        account_id: AccountId,
        user_id: UserId,
        request_id: Uuid,
        mode: PrivacyDeletionModeDto,
        scope: PrivacyDeletionScopeDto,
        error_message: &str,
    ) {
        let message = sanitize_error_message(error_message);
        if let Err(secondary) = self
            .mark_deletion_failed(account_id, request_id, &message)
            .await
        {
            tracing::warn!(
                request_id = %request_id,
                error = %secondary,
                "privacy deletion failure could not be recorded"
            );
        }
        let event = AuditEvent {
            account_id: Some(account_id),
            actor_id: Some(user_id),
            target_type: Some("privacy_deletion".to_owned()),
            target_id: Some(request_id.to_string()),
            ..AuditEvent::new(
                AUDIT_DELETION_FAILED,
                json!({
                    "request_id": request_id.to_string(),
                    "mode": mode.as_str(),
                    "scope": scope.as_str(),
                }),
            )
        };
        if let Err(audit_error) = self.audit_registry.dispatch(&event).await {
            tracing::warn!(
                request_id = %request_id,
                error = %audit_error,
                "privacy deletion failure audit could not be dispatched"
            );
        }
    }

    async fn mark_deletion_failed(
        &self,
        account_id: AccountId,
        request_id: Uuid,
        message: &str,
    ) -> Result<(), PrivacyServiceError> {
        let message = message.to_owned();
        with_tenant_tx(account_id, async move |tx| {
            db::query!(
                tx,
                "UPDATE privacy_deletion_requests
                 SET status = 'failed', error_message = {message},
                     completed_at = now(), updated_at = now()
                 WHERE id = {request_id}"
            )
            .update()
            .await
        })
        .await
        .map_err(db_error)?;
        Ok(())
    }

    async fn emit_export_failed(
        &self,
        account_id: AccountId,
        user_id: UserId,
        request_id: Uuid,
        scope: PrivacyDeletionScopeDto,
    ) {
        let event = AuditEvent {
            account_id: Some(account_id),
            actor_id: Some(user_id),
            target_type: Some("privacy_export".to_owned()),
            target_id: Some(request_id.to_string()),
            ..AuditEvent::new(
                AUDIT_EXPORT_FAILED,
                json!({
                    "request_id": request_id.to_string(),
                    "scope": scope.as_str(),
                }),
            )
        };
        if let Err(error) = self.audit_registry.dispatch(&event).await {
            tracing::warn!(
                request_id = %request_id,
                error = %error,
                "privacy export failure audit could not be dispatched"
            );
        }
    }

    async fn emit_deletion_blocked(
        &self,
        account_id: AccountId,
        user_id: UserId,
        request_id: Uuid,
    ) {
        let event = AuditEvent {
            account_id: Some(account_id),
            actor_id: Some(user_id),
            target_type: Some("privacy_deletion".to_owned()),
            target_id: Some(request_id.to_string()),
            ..AuditEvent::new(
                AUDIT_DELETION_BLOCKED_SOLE_OWNER,
                json!({ "request_id": request_id.to_string() }),
            )
        };
        if let Err(error) = self.audit_registry.dispatch(&event).await {
            tracing::warn!(
                request_id = %request_id,
                error = %error,
                "privacy deletion blocked audit could not be dispatched"
            );
        }
    }
}

/// The module's own privacy hook: exports consent history and scrubs the
/// proof-of-consent requester metadata on deletion.
#[derive(Debug, Clone, Copy, Default)]
pub struct PrivacyModuleHook;

impl PrivacyModuleHook {
    /// Create the hook.
    #[must_use]
    pub const fn new() -> Self {
        Self
    }

    async fn resolve_account_scope(
        subject: &PrivacySubject,
        operation: &'static str,
    ) -> Result<Vec<AccountId>, PrivacyError> {
        if let Some(account_id) = subject.account_id {
            return Ok(vec![account_id]);
        }

        let user = subject.user_id.as_uuid();
        let tenancy_present = db::query!(
            "SELECT (to_regclass('public.accounts') IS NOT NULL
                AND (to_regproc('public.app_user_memberships(uuid)') IS NOT NULL
                    OR to_regprocedure('public.app_user_memberships(uuid)') IS NOT NULL)) AS present"
        )
        .scalar::<bool>()
        .await
        .map_err(|error| hook_failure(operation, &error))?
        .unwrap_or(false);

        if tenancy_present {
            let mut accounts = BTreeSet::new();
            let memberships = db::query!("SELECT account_id FROM app_user_memberships({user})")
                .select_as::<AccountIdRow>()
                .await
                .map_err(|error| hook_failure(operation, &error))?;
            for row in memberships {
                accounts.insert(row.account_id);
            }
            let owned = db::query!(
                "SELECT id AS account_id FROM accounts WHERE owner_user_id = {user}"
            )
            .select_as::<AccountIdRow>()
            .await
            .map_err(|error| hook_failure(operation, &error))?;
            for row in owned {
                accounts.insert(row.account_id);
            }
            if accounts.is_empty() {
                return Err(PrivacyError::HookFailed {
                    module_id: MODULE_ID.to_owned(),
                    operation,
                    message: "global privacy scope found no account for the subject".to_owned(),
                });
            }
            return Ok(accounts
                .into_iter()
                .map(AccountId::from_uuid)
                .collect());
        }

        if let Some(raw_account_id) = kit_core::tenancy::current_account_id()
            && let Ok(account_id) = Uuid::parse_str(raw_account_id.trim())
        {
            return Ok(vec![AccountId::from_uuid(account_id)]);
        }

        Err(PrivacyError::HookFailed {
            module_id: MODULE_ID.to_owned(),
            operation,
            message: "global privacy scope requires tenancy tables or an active account"
                .to_owned(),
        })
    }

    async fn export_consents(
        subject: &PrivacySubject,
    ) -> Result<PrivacyExportBundle, PrivacyError> {
        let accounts = Self::resolve_account_scope(subject, "export").await?;
        let mut consents = Vec::new();
        for account_id in accounts {
            consents.extend(Self::export_consents_for_account(account_id, subject.user_id).await?);
        }
        Ok(PrivacyExportBundle {
            module_id: MODULE_ID.to_owned(),
            records: json!({ "consents": consents }),
        })
    }

    async fn export_consents_for_account(
        account_id: AccountId,
        user_id: UserId,
    ) -> Result<Vec<Value>, PrivacyError> {
        let user = user_id.as_uuid();
        let rows = with_tenant_tx(account_id, async move |tx| {
            db::query!(
                tx,
                "SELECT id, account_id, user_id, purpose, policy_version, status, granted_at,
                        withdrawn_at, source, metadata, created_at, updated_at
                 FROM privacy_consents
                 WHERE user_id = {user}
                 ORDER BY created_at, id"
            )
            .select_as::<ConsentRow>()
            .await
        })
        .await
        .map_err(|error| hook_failure("export", &error))?;

        Ok(rows.iter().map(ConsentRow::export_json).collect())
    }

    async fn scrub_consents(
        subject: &PrivacySubject,
        operation: &'static str,
    ) -> Result<PrivacyOperationReport, PrivacyError> {
        let accounts = Self::resolve_account_scope(subject, operation).await?;
        let mut affected = 0_u64;
        let mut remaining = 0_i64;
        for account_id in accounts {
            let (account_affected, account_remaining) =
                Self::scrub_consents_for_account(account_id, subject.user_id, operation).await?;
            affected = affected.saturating_add(account_affected);
            remaining = remaining.saturating_add(account_remaining);
        }
        Ok(PrivacyOperationReport {
            module_id: MODULE_ID.to_owned(),
            records_affected: affected,
            retained_reason: (remaining > 0).then(|| CONSENT_RETAINED_REASON.to_owned()),
        })
    }

    async fn scrub_consents_for_account(
        account_id: AccountId,
        user_id: UserId,
        operation: &'static str,
    ) -> Result<(u64, i64), PrivacyError> {
        let user = user_id.as_uuid();
        let (affected, remaining) = with_tenant_tx(account_id, async move |tx| {
            let affected = db::query!(
                tx,
                "UPDATE privacy_consents
                 SET ip_address = NULL, user_agent = NULL, updated_at = now()
                 WHERE user_id = {user} AND (ip_address IS NOT NULL OR user_agent IS NOT NULL)"
            )
            .update()
            .await?;
            let remaining = db::query!(
                tx,
                "SELECT count(*) AS remaining FROM privacy_consents WHERE user_id = {user}"
            )
            .scalar::<i64>()
            .await?
            .unwrap_or(0);
            Ok((affected, remaining))
        })
        .await
        .map_err(|error| hook_failure(operation, &error))?;

        Ok((affected, remaining))
    }
}

#[async_trait]
impl PrivacyHook for PrivacyModuleHook {
    fn module_id(&self) -> &'static str {
        MODULE_ID
    }

    async fn export(&self, subject: &PrivacySubject) -> Result<PrivacyExportBundle, PrivacyError> {
        Self::export_consents(subject).await
    }

    async fn delete(
        &self,
        subject: &PrivacySubject,
    ) -> Result<PrivacyOperationReport, PrivacyError> {
        Self::scrub_consents(subject, "delete").await
    }

    async fn anonymize(
        &self,
        subject: &PrivacySubject,
    ) -> Result<PrivacyOperationReport, PrivacyError> {
        Self::scrub_consents(subject, "anonymize").await
    }
}

// ---------------------------------------------------------------------------
// Rows
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, db::FromRow)]
struct ExportRow {
    id: Uuid,
    account_id: Uuid,
    user_id: Uuid,
    scope: String,
    status: String,
    storage_object_key: Option<String>,
    sha256_hex: Option<String>,
    size_bytes: Option<i64>,
    redacted_field_count: i64,
    modules_exported: Value,
    error_message: Option<String>,
    expires_at: Option<jiff::Timestamp>,
    completed_at: Option<jiff::Timestamp>,
    created_at: jiff::Timestamp,
    updated_at: jiff::Timestamp,
}

impl ExportRow {
    fn status(&self) -> PrivacyExportStatusDto {
        self.status
            .parse()
            .unwrap_or(PrivacyExportStatusDto::Failed)
    }

    fn scope(&self) -> PrivacyDeletionScopeDto {
        self.scope
            .parse()
            .unwrap_or(PrivacyDeletionScopeDto::Account)
    }

    fn into_dto(self) -> PrivacyExportRequestDto {
        let modules_exported: Vec<String> = self
            .modules_exported
            .as_array()
            .map(|modules| {
                modules
                    .iter()
                    .filter_map(|module| module.as_str().map(ToOwned::to_owned))
                    .collect()
            })
            .unwrap_or_default();
        PrivacyExportRequestDto {
            id: self.id.to_string(),
            account_id: AccountId::from_uuid(self.account_id),
            user_id: UserId::from_uuid(self.user_id),
            scope: self.scope().as_str().to_owned(),
            status: self.status(),
            storage_object_key: self.storage_object_key,
            sha256_hex: self.sha256_hex,
            size_bytes: self
                .size_bytes
                .and_then(|value| u64::try_from(value).ok()),
            redacted_field_count: u64::try_from(self.redacted_field_count).unwrap_or(0),
            modules_exported,
            error_message: self.error_message,
            expires_at: self.expires_at.map(IsoDateTime::from_timestamp),
            completed_at: self.completed_at.map(IsoDateTime::from_timestamp),
            created_at: IsoDateTime::from_timestamp(self.created_at),
            updated_at: IsoDateTime::from_timestamp(self.updated_at),
        }
    }
}

#[derive(Debug, Clone, db::FromRow)]
struct DeletionRow {
    id: Uuid,
    account_id: Uuid,
    user_id: Uuid,
    mode: String,
    scope: String,
    status: String,
    reason: Option<String>,
    module_reports: Value,
    retention_notices: Value,
    error_message: Option<String>,
    completed_at: Option<jiff::Timestamp>,
    created_at: jiff::Timestamp,
    updated_at: jiff::Timestamp,
}

impl DeletionRow {
    fn into_dto(self) -> PrivacyDeletionRequestDto {
        let mode = self
            .mode
            .parse()
            .unwrap_or(PrivacyDeletionModeDto::Delete);
        let scope = self
            .scope
            .parse()
            .unwrap_or(PrivacyDeletionScopeDto::Account);
        let status = self
            .status
            .parse()
            .unwrap_or(PrivacyDeletionStatusDto::Failed);
        let module_reports = serde_json::from_value::<Vec<PrivacyModuleReportDto>>(
            self.module_reports,
        )
        .unwrap_or_default();
        let retention_notices = serde_json::from_value::<Vec<PrivacyRetentionNoticeDto>>(
            self.retention_notices,
        )
        .unwrap_or_default();
        PrivacyDeletionRequestDto {
            id: self.id.to_string(),
            account_id: AccountId::from_uuid(self.account_id),
            user_id: UserId::from_uuid(self.user_id),
            mode,
            scope,
            status,
            reason: self.reason,
            module_reports,
            retention_notices,
            error_message: self.error_message,
            completed_at: self.completed_at.map(IsoDateTime::from_timestamp),
            created_at: IsoDateTime::from_timestamp(self.created_at),
            updated_at: IsoDateTime::from_timestamp(self.updated_at),
        }
    }
}

#[derive(Debug, Clone, db::FromRow)]
struct AccountIdRow {
    account_id: Uuid,
}

#[derive(Debug, Clone, db::FromRow)]
struct ExportObjectKeyRow {
    storage_object_key: Option<String>,
}

#[derive(Debug, Clone, db::FromRow)]
struct ConsentRow {
    id: Uuid,
    account_id: Uuid,
    user_id: Uuid,
    purpose: String,
    policy_version: String,
    status: String,
    granted_at: jiff::Timestamp,
    withdrawn_at: Option<jiff::Timestamp>,
    source: String,
    metadata: Value,
    created_at: jiff::Timestamp,
    updated_at: jiff::Timestamp,
}

impl ConsentRow {
    fn into_dto(self) -> PrivacyConsentDto {
        let status = self
            .status
            .parse()
            .unwrap_or(PrivacyConsentStatusDto::Withdrawn);
        PrivacyConsentDto {
            id: self.id.to_string(),
            account_id: AccountId::from_uuid(self.account_id),
            user_id: UserId::from_uuid(self.user_id),
            purpose: self.purpose,
            policy_version: self.policy_version,
            status,
            granted_at: IsoDateTime::from_timestamp(self.granted_at),
            withdrawn_at: self.withdrawn_at.map(IsoDateTime::from_timestamp),
            source: self.source,
            metadata: self.metadata,
            created_at: IsoDateTime::from_timestamp(self.created_at),
            updated_at: IsoDateTime::from_timestamp(self.updated_at),
        }
    }

    /// The export shape: proof of consent without the requester's IP address or
    /// user agent, which are not selected at all.
    fn export_json(&self) -> Value {
        json!({
            "id": self.id.to_string(),
            "purpose": self.purpose,
            "policy_version": self.policy_version,
            "status": self.status,
            "granted_at": self.granted_at.to_string(),
            "withdrawn_at": self.withdrawn_at.map(|value| value.to_string()),
            "source": self.source,
            "metadata": self.metadata,
        })
    }
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

#[allow(clippy::needless_pass_by_value)] // `map_err(db_error)` supplies the error by value.
fn db_error(error: laravel::Error) -> PrivacyServiceError {
    PrivacyServiceError::Database(error.to_string())
}

fn hook_failure(operation: &'static str, error: &laravel::Error) -> PrivacyError {
    PrivacyError::HookFailed {
        module_id: MODULE_ID.to_owned(),
        operation,
        message: error.to_string(),
    }
}

fn sanitize_error_message(message: &str) -> String {
    let cleaned = message
        .chars()
        .map(|character| if character.is_control() { ' ' } else { character })
        .take(MAX_ERROR_MESSAGE_CHARS)
        .collect::<String>();
    redact_secret_assignments(cleaned.trim())
}

/// Mask `secret_key=value` and `secret_key: value` fragments so a hook error
/// can never persist a raw token.
fn redact_secret_assignments(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for (index, token) in text.split(' ').enumerate() {
        if index > 0 {
            out.push(' ');
        }
        if let Some((key, separator)) = split_secret_assignment(token) {
            out.push_str(key);
            out.push(separator);
            out.push_str("[redacted]");
        } else {
            out.push_str(token);
        }
    }
    out
}

/// Split `token` into its secret-looking key and the separator that follows it.
fn split_secret_assignment(token: &str) -> Option<(&str, char)> {
    let (separator_index, separator) = token
        .char_indices()
        .find(|(_, character)| matches!(character, '=' | ':'))?;
    let key = token.get(..separator_index)?;
    if key.is_empty()
        || !key
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || matches!(character, '_' | '-'))
        || !crate::sanitizer::is_secret_key(key)
    {
        return None;
    }
    Some((key, separator))
}

fn normalize_reason(reason: Option<String>) -> Option<String> {
    reason
        .map(|value| sanitize_error_message(value.trim()))
        .filter(|value| !value.is_empty())
}

fn validate_consent_token(field: &str, value: &str) -> Result<(), PrivacyServiceError> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Err(PrivacyServiceError::InvalidInput(format!(
            "`{field}` is required"
        )));
    }
    if trimmed.len() > MAX_CONSENT_TOKEN_CHARS {
        return Err(PrivacyServiceError::InvalidInput(format!(
            "`{field}` must be at most {MAX_CONSENT_TOKEN_CHARS} characters"
        )));
    }
    if !trimmed
        .chars()
        .all(|character| character.is_ascii_alphanumeric() || matches!(character, '.' | '_' | '-'))
    {
        return Err(PrivacyServiceError::InvalidInput(format!(
            "`{field}` may only contain letters, digits, `.`, `_`, and `-`"
        )));
    }
    Ok(())
}

fn deadline(after: IsoDateTime, secs: u64) -> Result<IsoDateTime, PrivacyServiceError> {
    let secs = i64::try_from(secs).map_err(|_| {
        PrivacyServiceError::Config(format!("a deadline of {secs} seconds is out of range"))
    })?;
    after
        .as_timestamp()
        .checked_add(jiff::SignedDuration::from_secs(secs))
        .map(IsoDateTime::from_timestamp)
        .map_err(|error| {
            PrivacyServiceError::Config(format!("the deadline could not be computed: {error}"))
        })
}

fn remaining_seconds(deadline: IsoDateTime, now: IsoDateTime) -> u64 {
    let remaining = deadline
        .as_timestamp()
        .as_second()
        .saturating_sub(now.as_timestamp().as_second());
    u64::try_from(remaining).unwrap_or(0)
}

async fn mint_download_url(
    storage: &TenantScopedStorage<PrivacyStorage>,
    object_key: &str,
    ttl_secs: u64,
) -> Result<String, PrivacyServiceError> {
    let ttl = ttl_secs.clamp(1, kit_core::storage::MAX_SIGNED_URL_SECONDS);
    let options = SignedUrlOptions::new(SignedUrlMethod::Get, ttl)?;
    storage.signed_url(object_key, options).await.map_err(Into::into)
}

fn retention_notices(reports: &[PrivacyOperationReport]) -> Vec<PrivacyRetentionNoticeDto> {
    reports
        .iter()
        .filter_map(|report| {
            report
                .retained_reason
                .as_ref()
                .map(|reason| PrivacyRetentionNoticeDto {
                    module_id: report.module_id.clone(),
                    reason: reason.clone(),
                })
        })
        .collect()
}

fn is_sole_owner_refusal(report: &PrivacyOperationReport) -> bool {
    report.records_affected == 0
        && report
            .retained_reason
            .as_deref()
            .is_some_and(|reason| reason.to_ascii_lowercase().contains("sole owner"))
}

fn module_reports_value(
    reports: &[PrivacyOperationReport],
) -> Result<Value, PrivacyServiceError> {
    let reports: Vec<PrivacyModuleReportDto> = reports
        .iter()
        .map(|report| PrivacyModuleReportDto {
            module_id: report.module_id.clone(),
            records_affected: report.records_affected,
            retained_reason: report.retained_reason.clone(),
        })
        .collect();
    serde_json::to_value(reports).map_err(|error| {
        PrivacyServiceError::InvalidInput(format!(
            "module reports could not be serialized: {error}"
        ))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_messages_drop_control_characters_and_bound_their_length() {
        let long = format!("boom\n{}", "a".repeat(MAX_ERROR_MESSAGE_CHARS * 2));
        let message = sanitize_error_message(&long);
        assert!(!message.contains('\n'));
        assert!(message.chars().count() <= MAX_ERROR_MESSAGE_CHARS);
    }

    #[test]
    fn error_messages_redact_secret_assignments() {
        let message = sanitize_error_message(
            "hook failed: access_token=raw-abc password_hash:$argon2id$leak reason=retry",
        );
        assert!(message.contains("access_token=[redacted]"), "{message}");
        assert!(message.contains("password_hash:[redacted]"), "{message}");
        assert!(!message.contains("raw-abc"), "{message}");
        assert!(!message.contains("argon2id"), "{message}");
        assert!(message.contains("reason=retry"), "{message}");
    }

    #[test]
    fn sole_owner_refusal_detection_is_case_insensitive_and_requires_zero_records() {
        assert!(is_sole_owner_refusal(&PrivacyOperationReport {
            module_id: "tenancy".to_owned(),
            records_affected: 0,
            retained_reason: Some("user is the Sole Owner of an organization".to_owned()),
        }));
        assert!(!is_sole_owner_refusal(&PrivacyOperationReport {
            module_id: "tenancy".to_owned(),
            records_affected: 3,
            retained_reason: Some("sole owner".to_owned()),
        }));
        assert!(!is_sole_owner_refusal(&PrivacyOperationReport {
            module_id: "billing".to_owned(),
            records_affected: 0,
            retained_reason: Some("fiscal retention".to_owned()),
        }));
    }
}
