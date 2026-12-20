//! Tenant-scoped storage service and privacy hook over PostgreSQL 17.

use std::collections::BTreeSet;

use kit_core::extensions::{
    AuditEvent, AuditRegistry, PrivacyError, PrivacyExportBundle, PrivacyHook,
    PrivacyOperationReport, PrivacySubject,
};
use kit_core::i18n::IsoDateTime;
use kit_core::storage::{
    SignedUrlMethod, SignedUrlOptions, StorageDriver, StorageError, TenantScopedStorage,
    normalize_object_path, tenant_storage_key,
};
use kit_core::tenancy::{AccountId, ActorContext, UserId, with_tenant_tx};
use laravel::db;
use serde_json::json;
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::config::{
    AUDIT_OBJECT_DELETED, AUDIT_OBJECT_UPLOADED, MODULE_ID, PERM_STORAGE_DELETE,
    PERM_STORAGE_WRITE, StorageConfig,
};
use crate::dto::{SignedUrlDto, StorageIndexPageProps, StorageObjectDto};
use crate::shared::SharedStorageDriver;

/// Errors raised by [`StorageService`].
#[derive(Debug, thiserror::Error)]
pub enum StorageServiceError {
    /// Underlying driver error.
    #[error(transparent)]
    Storage(#[from] StorageError),
    /// Upload exceeded the configured cap.
    #[error("upload size {size} exceeds the maximum of {max} bytes")]
    UploadTooLarge {
        /// Attempted upload size.
        size: u64,
        /// Configured maximum.
        max: u64,
    },
    /// Object row was not found for this tenant.
    #[error("storage object `{0}` was not found")]
    NotFound(String),
    /// Invalid request input.
    #[error("invalid storage request: {0}")]
    InvalidRequest(String),
    /// Database failure.
    #[error("storage database error: {0}")]
    Database(String),
}

impl From<laravel::Error> for StorageServiceError {
    fn from(error: laravel::Error) -> Self {
        Self::Database(error.to_string())
    }
}

#[derive(Debug, db::FromRow)]
struct StorageObjectRow {
    id: Uuid,
    account_id: Uuid,
    uploaded_by_user_id: Option<Uuid>,
    disk: String,
    object_key: String,
    original_filename: Option<String>,
    content_type: Option<String>,
    size_bytes: i64,
    sha256_hex: Option<String>,
    visibility: String,
    metadata: serde_json::Value,
    created_at: jiff::Timestamp,
    updated_at: jiff::Timestamp,
}

enum DeleteByIdOutcome {
    Deleted(String),
    NotFound,
    DiskMismatch(String),
}

struct ObjectRowInput<'a> {
    uploaded_by_user_id: Option<UserId>,
    normalized: &'a str,
    size: u64,
    sha256_hex: &'a str,
    original_filename: Option<&'a str>,
    content_type: Option<&'a str>,
}

impl StorageObjectRow {
    fn into_dto(self) -> StorageObjectDto {
        StorageObjectDto {
            id: self.id.to_string(),
            account_id: self.account_id.to_string(),
            uploaded_by_user_id: self.uploaded_by_user_id.map(|id| id.to_string()),
            disk: self.disk,
            object_key: self.object_key,
            original_filename: self.original_filename,
            content_type: self.content_type,
            size_bytes: u64::try_from(self.size_bytes.max(0)).unwrap_or(0),
            sha256_hex: self.sha256_hex,
            visibility: self.visibility,
            metadata: self.metadata,
            created_at: IsoDateTime::from_timestamp(self.created_at),
            updated_at: IsoDateTime::from_timestamp(self.updated_at),
        }
    }
}

/// Tenant-scoped storage service binding a driver to metadata rows.
#[derive(Clone, Debug)]
pub struct StorageService {
    driver: SharedStorageDriver,
    config: StorageConfig,
    audit: Option<AuditRegistry>,
}

impl StorageService {
    /// Construct a service from a shared driver and configuration.
    #[must_use]
    pub fn new(driver: SharedStorageDriver, config: StorageConfig) -> Self {
        Self {
            driver,
            config,
            audit: None,
        }
    }

    /// Attach an audit registry used to dispatch object lifecycle events.
    #[must_use]
    pub fn with_audit_registry(mut self, audit: AuditRegistry) -> Self {
        self.audit = Some(audit);
        self
    }

    /// The service configuration.
    #[must_use]
    pub fn config(&self) -> &StorageConfig {
        &self.config
    }

    /// The shared driver.
    #[must_use]
    pub fn driver(&self) -> &SharedStorageDriver {
        &self.driver
    }

    /// A tenant-scoped view of the driver.
    #[must_use]
    pub fn driver_for(&self, account_id: AccountId) -> TenantScopedStorage<SharedStorageDriver> {
        TenantScopedStorage::new(account_id, self.driver.clone())
    }

    async fn emit_audit(
        &self,
        action: &'static str,
        account_id: AccountId,
        actor_id: Option<UserId>,
        target_id: String,
        metadata: serde_json::Value,
    ) {
        let Some(registry) = &self.audit else {
            return;
        };
        let mut event = AuditEvent::new(action, metadata);
        event.account_id = Some(account_id);
        event.actor_id = actor_id;
        event.target_type = Some("storage_object".to_owned());
        event.target_id = Some(target_id);
        if let Err(error) = registry.dispatch(&event).await {
            tracing::warn!(action, error = %error, "failed to dispatch storage audit event");
        }
    }

    async fn upsert_object_row(
        &self,
        account_id: AccountId,
        input: ObjectRowInput<'_>,
    ) -> Result<StorageObjectRow, StorageServiceError> {
        let ObjectRowInput {
            uploaded_by_user_id,
            normalized,
            size,
            sha256_hex,
            original_filename,
            content_type,
        } = input;
        let id = Uuid::now_v7();
        let account_uuid = account_id.as_uuid();
        let uploaded_by = uploaded_by_user_id.map(|user| user.as_uuid());
        let disk = self.config.driver.as_str().to_owned();
        let object_key = normalized.to_owned();
        let sha256_hex = sha256_hex.to_owned();
        let filename = original_filename.map(str::to_owned);
        let content_type = content_type.map(str::to_owned);
        let metadata = json!({});
        let result = with_tenant_tx(account_id, async move |tx| {
            let size_bytes = i64::try_from(size).unwrap_or(i64::MAX);
            db::query!(
                tx,
                "INSERT INTO storage_objects (
                    id, account_id, uploaded_by_user_id, disk, object_key,
                    original_filename, content_type, size_bytes, sha256_hex,
                    visibility, metadata
                )
                VALUES (
                    {id}, {account_uuid}, {uploaded_by}, {disk}, {object_key},
                    {filename}, {content_type}, {size_bytes}, {sha256_hex},
                    'private', {metadata}
                )
                ON CONFLICT (account_id, disk, object_key) DO UPDATE SET
                    uploaded_by_user_id = EXCLUDED.uploaded_by_user_id,
                    original_filename = EXCLUDED.original_filename,
                    content_type = EXCLUDED.content_type,
                    size_bytes = EXCLUDED.size_bytes,
                    sha256_hex = EXCLUDED.sha256_hex,
                    metadata = EXCLUDED.metadata,
                    updated_at = now()
                RETURNING id, account_id, uploaded_by_user_id, disk, object_key,
                    original_filename, content_type, size_bytes, sha256_hex,
                    visibility, metadata, created_at, updated_at"
            )
            .select_as::<StorageObjectRow>()
            .await
            .map_err(|err| laravel::Error::msg(err.to_string()))?
            .into_iter()
            .next()
            .ok_or_else(|| laravel::Error::msg("storage_objects upsert returned no row"))
        })
        .await;
        result.map_err(StorageServiceError::from)
    }

    async fn emit_uploaded_audit(
        &self,
        account_id: AccountId,
        actor_user_id: Option<UserId>,
        dto: &StorageObjectDto,
    ) {
        self.emit_audit(
            AUDIT_OBJECT_UPLOADED,
            account_id,
            actor_user_id,
            dto.id.clone(),
            json!({
                "id": dto.id,
                "key": dto.object_key,
                "disk": dto.disk,
                "sizeBytes": dto.size_bytes,
                "contentType": dto.content_type,
                "sha256Hex": dto.sha256_hex,
            }),
        )
        .await;
    }

    /// Upload an object for the tenant and upsert its metadata row.
    ///
    /// # Errors
    ///
    /// Fails when the object exceeds the upload cap, path validation fails, the driver fails, or
    /// the database transaction fails.
    pub async fn upload(
        &self,
        account_id: AccountId,
        actor_user_id: Option<UserId>,
        key: &str,
        body: bytes::Bytes,
        content_type: Option<&str>,
        original_filename: Option<&str>,
    ) -> Result<StorageObjectDto, StorageServiceError> {
        let size = u64::try_from(body.len()).unwrap_or(u64::MAX);
        if size > self.config.max_upload_bytes {
            return Err(StorageServiceError::UploadTooLarge {
                size,
                max: self.config.max_upload_bytes,
            });
        }
        let normalized = normalize_object_path(key, false)?;
        let scoped = self.driver_for(account_id);
        let existed = scoped
            .exists(&normalized)
            .await
            .map_err(StorageServiceError::Storage)?;
        scoped
            .put(&normalized, body.clone(), content_type)
            .await
            .map_err(StorageServiceError::Storage)?;

        let sha256_hex = hex::encode(Sha256::digest(&body));
        let row = match self
            .upsert_object_row(
                account_id,
                ObjectRowInput {
                    uploaded_by_user_id: actor_user_id,
                    normalized: &normalized,
                    size,
                    sha256_hex: &sha256_hex,
                    original_filename,
                    content_type,
                },
            )
            .await
        {
            Ok(row) => row,
            Err(error) => {
                // Only remove the blob when this upload created it; never destroy a previously
                // committed object on a failed metadata write.
                if !existed {
                    let _ = scoped.delete(&normalized).await;
                }
                return Err(error);
            }
        };
        let dto = row.into_dto();
        self.emit_uploaded_audit(account_id, actor_user_id, &dto).await;
        Ok(dto)
    }

    /// Record metadata for an object uploaded through a signed PUT URL.
    ///
    /// # Errors
    ///
    /// Fails when the object exceeds the upload cap, path validation fails, or the database
    /// transaction fails.
    pub async fn record_signed_upload(
        &self,
        account_id: AccountId,
        uploaded_by_user_id: Option<UserId>,
        key: &str,
        body: &[u8],
        content_type: Option<&str>,
    ) -> Result<StorageObjectDto, StorageServiceError> {
        let size = u64::try_from(body.len()).unwrap_or(u64::MAX);
        if size > self.config.max_upload_bytes {
            return Err(StorageServiceError::UploadTooLarge {
                size,
                max: self.config.max_upload_bytes,
            });
        }
        let normalized = normalize_object_path(key, false)?;
        let sha256_hex = hex::encode(Sha256::digest(body));
        let row = self
            .upsert_object_row(
                account_id,
                ObjectRowInput {
                    uploaded_by_user_id,
                    normalized: &normalized,
                    size,
                    sha256_hex: &sha256_hex,
                    original_filename: None,
                    content_type,
                },
            )
            .await?;
        let dto = row.into_dto();
        self.emit_uploaded_audit(account_id, uploaded_by_user_id, &dto)
            .await;
        Ok(dto)
    }

    /// List metadata rows for the tenant, optionally filtered by key prefix.
    ///
    /// # Errors
    ///
    /// Fails on database errors.
    pub async fn list_objects(
        &self,
        account_id: AccountId,
        prefix: Option<&str>,
    ) -> Result<Vec<StorageObjectDto>, StorageServiceError> {
        let account_uuid = account_id.as_uuid();
        let disk = self.config.driver.as_str().to_owned();
        let prefix_pattern = prefix.map(|value| format!("{}%", escape_like(value)));
        let rows = with_tenant_tx(account_id, async move |tx| {
            if let Some(pattern) = prefix_pattern {
                db::query!(
                    tx,
                    "SELECT id, account_id, uploaded_by_user_id, disk, object_key,
                        original_filename, content_type, size_bytes, sha256_hex,
                        visibility, metadata, created_at, updated_at
                    FROM storage_objects
                    WHERE account_id = {account_uuid}
                      AND disk = {disk}
                      AND object_key LIKE {pattern} ESCAPE E'\\\\'
                    ORDER BY created_at DESC, id DESC
                    LIMIT 1000"
                )
                .select_as::<StorageObjectRow>()
                .await
            } else {
                db::query!(
                    tx,
                    "SELECT id, account_id, uploaded_by_user_id, disk, object_key,
                        original_filename, content_type, size_bytes, sha256_hex,
                        visibility, metadata, created_at, updated_at
                    FROM storage_objects
                    WHERE account_id = {account_uuid}
                      AND disk = {disk}
                    ORDER BY created_at DESC, id DESC
                    LIMIT 1000"
                )
                .select_as::<StorageObjectRow>()
                .await
            }
        })
        .await?;
        Ok(rows.into_iter().map(StorageObjectRow::into_dto).collect())
    }

    /// Fetch metadata by tenant-relative key.
    ///
    /// # Errors
    ///
    /// Fails on invalid key, missing row, or database error.
    pub async fn get_metadata(
        &self,
        account_id: AccountId,
        key: &str,
    ) -> Result<StorageObjectDto, StorageServiceError> {
        let normalized = normalize_object_path(key, false)?;
        let key_for_query = normalized.clone();
        let account_uuid = account_id.as_uuid();
        let disk = self.config.driver.as_str().to_owned();
        let row = with_tenant_tx(account_id, async move |tx| {
            db::query!(
                tx,
                "SELECT id, account_id, uploaded_by_user_id, disk, object_key,
                    original_filename, content_type, size_bytes, sha256_hex,
                    visibility, metadata, created_at, updated_at
                FROM storage_objects
                WHERE account_id = {account_uuid} AND disk = {disk} AND object_key = {key_for_query}"
            )
            .select_as::<StorageObjectRow>()
            .await
        })
        .await?
        .into_iter()
        .next()
        .ok_or(StorageServiceError::NotFound(normalized))?;
        Ok(row.into_dto())
    }

    /// Fetch metadata by row identifier.
    ///
    /// # Errors
    ///
    /// Fails on missing row or database error.
    pub async fn get_metadata_by_id(
        &self,
        account_id: AccountId,
        id: Uuid,
    ) -> Result<StorageObjectDto, StorageServiceError> {
        let account_uuid = account_id.as_uuid();
        let row = with_tenant_tx(account_id, async move |tx| {
            db::query!(
                tx,
                "SELECT id, account_id, uploaded_by_user_id, disk, object_key,
                    original_filename, content_type, size_bytes, sha256_hex,
                    visibility, metadata, created_at, updated_at
                FROM storage_objects
                WHERE account_id = {account_uuid} AND id = {id}"
            )
            .select_as::<StorageObjectRow>()
            .await
        })
        .await?
        .into_iter()
        .next()
        .ok_or_else(|| StorageServiceError::NotFound(id.to_string()))?;
        Ok(row.into_dto())
    }

    /// Mint a signed download URL after checking the object row exists.
    ///
    /// # Errors
    ///
    /// Fails when the row is missing, the TTL is out of range, or signing fails.
    pub async fn signed_download_url(
        &self,
        account_id: AccountId,
        key: &str,
        ttl_secs: Option<u64>,
    ) -> Result<SignedUrlDto, StorageServiceError> {
        let object = self.get_metadata(account_id, key).await?;
        let ttl = ttl_secs.unwrap_or(self.config.default_signed_url_ttl_secs);
        let options = SignedUrlOptions::new(SignedUrlMethod::Get, ttl)?;
        let url = self
            .driver_for(account_id)
            .signed_url(&object.object_key, options)
            .await?;
        Ok(SignedUrlDto {
            url,
            method: "GET".to_owned(),
            expires_at: expiry_from_now(ttl)?,
            content_type: None,
        })
    }

    /// Mint a signed upload URL (optionally binding a content type).
    ///
    /// # Errors
    ///
    /// Fails on invalid key, out-of-range TTL, or signing failure.
    pub async fn signed_upload_url(
        &self,
        account_id: AccountId,
        key: &str,
        content_type: Option<&str>,
        ttl_secs: Option<u64>,
    ) -> Result<SignedUrlDto, StorageServiceError> {
        self.signed_upload_url_for(account_id, None, key, content_type, ttl_secs)
            .await
    }

    /// Mint a signed upload URL binding an optional uploader identifier (local driver only).
    ///
    /// # Errors
    ///
    /// Fails on invalid key, out-of-range TTL, or signing failure.
    pub async fn signed_upload_url_for(
        &self,
        account_id: AccountId,
        actor_user_id: Option<UserId>,
        key: &str,
        content_type: Option<&str>,
        ttl_secs: Option<u64>,
    ) -> Result<SignedUrlDto, StorageServiceError> {
        let normalized = normalize_object_path(key, false)?;
        let ttl = ttl_secs.unwrap_or(self.config.default_signed_url_ttl_secs);
        let mut options = SignedUrlOptions::new(SignedUrlMethod::Put, ttl)?;
        if let Some(content_type) = content_type {
            options = options.with_content_type(content_type);
        }
        let url = if let Some(local) = self.driver.local_driver() {
            let scoped_key = tenant_storage_key(account_id.as_uuid().to_string().as_str(), &normalized)?;
            let uploader = actor_user_id.map(|user| user.to_string());
            local.sign_at_binding(
                &scoped_key,
                &options,
                jiff::Timestamp::now().as_second(),
                uploader.as_deref(),
            )?
        } else {
            self.driver_for(account_id).signed_url(&normalized, options).await?
        };
        Ok(SignedUrlDto {
            url,
            method: "PUT".to_owned(),
            expires_at: expiry_from_now(ttl)?,
            content_type: content_type.map(str::to_owned),
        })
    }

    /// Delete an object by key from both the driver and the metadata table.
    ///
    /// # Errors
    ///
    /// Fails when the row is missing or deletion fails.
    pub async fn delete_object(
        &self,
        account_id: AccountId,
        actor_user_id: Option<UserId>,
        key: &str,
    ) -> Result<(), StorageServiceError> {
        let normalized = normalize_object_path(key, false)?;
        let account_uuid = account_id.as_uuid();
        let disk = self.config.driver.as_str().to_owned();
        let disk_for_tx = disk.clone();
        let key_for_query = normalized.clone();
        let id = with_tenant_tx(account_id, async move |tx| {
            db::query!(
                tx,
                "DELETE FROM storage_objects
                 WHERE account_id = {account_uuid} AND disk = {disk_for_tx} AND object_key = {key_for_query}
                 RETURNING id"
            )
            .scalar::<Uuid>()
            .await
        })
        .await?;
        let Some(id) = id else {
            return Err(StorageServiceError::NotFound(normalized));
        };
        let scoped = self.driver_for(account_id);
        if let Err(error) = scoped.delete(&normalized).await {
            match error {
                StorageError::NotFound { .. } => {}
                other => tracing::warn!(
                    key = %normalized,
                    error = %other,
                    "failed to delete storage blob after metadata delete"
                ),
            }
        }
        self.emit_audit(
            AUDIT_OBJECT_DELETED,
            account_id,
            actor_user_id,
            id.to_string(),
            json!({
                "id": id.to_string(),
                "key": normalized,
                "disk": disk,
            }),
        )
        .await;
        Ok(())
    }

    /// Delete an object by row identifier from both the driver and the metadata table.
    ///
    /// # Errors
    ///
    /// Fails when the row is missing or deletion fails.
    pub async fn delete_object_by_id(
        &self,
        account_id: AccountId,
        actor_user_id: Option<UserId>,
        id: Uuid,
    ) -> Result<(), StorageServiceError> {
        let account_uuid = account_id.as_uuid();
        let disk = self.config.driver.as_str().to_owned();
        let expected_disk = disk.clone();
        let outcome = with_tenant_tx(account_id, async move |tx| {
            #[derive(Debug, db::FromRow)]
            struct DiskRow {
                disk: String,
            }
            let existing = db::query!(
                tx,
                "SELECT disk FROM storage_objects
                 WHERE account_id = {account_uuid} AND id = {id}"
            )
            .select_as::<DiskRow>()
            .await?
            .into_iter()
            .next();
            let Some(existing) = existing else {
                return Ok::<_, laravel::Error>(DeleteByIdOutcome::NotFound);
            };
            if existing.disk != expected_disk {
                return Ok(DeleteByIdOutcome::DiskMismatch(existing.disk));
            }
            let object_key = db::query!(
                tx,
                "DELETE FROM storage_objects
                 WHERE account_id = {account_uuid} AND id = {id}
                 RETURNING object_key"
            )
            .scalar::<String>()
            .await?;
            match object_key {
                Some(object_key) => Ok(DeleteByIdOutcome::Deleted(object_key)),
                None => Ok(DeleteByIdOutcome::NotFound),
            }
        })
        .await?;
        let object_key = match outcome {
            DeleteByIdOutcome::Deleted(object_key) => object_key,
            DeleteByIdOutcome::NotFound => {
                return Err(StorageServiceError::NotFound(id.to_string()));
            }
            DeleteByIdOutcome::DiskMismatch(row_disk) => {
                return Err(StorageServiceError::InvalidRequest(format!(
                    "storage object disk `{row_disk}` does not match configured disk `{disk}`"
                )));
            }
        };
        let scoped = self.driver_for(account_id);
        if let Err(error) = scoped.delete(&object_key).await {
            match error {
                StorageError::NotFound { .. } => {}
                other => tracing::warn!(
                    key = %object_key,
                    error = %other,
                    "failed to delete storage blob after metadata delete"
                ),
            }
        }
        self.emit_audit(
            AUDIT_OBJECT_DELETED,
            account_id,
            actor_user_id,
            id.to_string(),
            json!({
                "id": id.to_string(),
                "key": object_key,
                "disk": disk,
            }),
        )
        .await;
        Ok(())
    }

    /// Build the Inertia props for the `Storage/Index` page.
    ///
    /// # Errors
    ///
    /// Fails on database errors.
    pub async fn page_props(
        &self,
        account_id: AccountId,
        actor: &ActorContext,
    ) -> Result<StorageIndexPageProps, StorageServiceError> {
        let objects = self.list_objects(account_id, None).await?;
        Ok(StorageIndexPageProps {
            driver: self.config.driver.into(),
            objects,
            default_signed_url_ttl_secs: self.config.default_signed_url_ttl_secs,
            max_upload_bytes: self.config.max_upload_bytes,
            can_write: actor.has_permission(PERM_STORAGE_WRITE),
            can_delete: actor.has_permission(PERM_STORAGE_DELETE),
        })
    }
}

fn escape_like(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for character in value.chars() {
        if matches!(character, '\\' | '%' | '_') {
            out.push('\\');
        }
        out.push(character);
    }
    out
}

fn expiry_from_now(ttl_secs: u64) -> Result<IsoDateTime, StorageServiceError> {
    let now = jiff::Timestamp::now().as_second();
    let expires = now.saturating_add(i64::try_from(ttl_secs).unwrap_or(i64::MAX));
    let timestamp = jiff::Timestamp::from_second(expires)
        .map_err(|err| StorageError::Signing(format!("invalid expiry timestamp: {err}")))?;
    Ok(IsoDateTime::from_timestamp(timestamp))
}

/// GDPR/LGPD privacy hook for storage metadata.
#[derive(Debug, Clone, Copy, Default)]
pub struct StoragePrivacyHook;

impl StoragePrivacyHook {
    /// Create a new storage privacy hook.
    #[must_use]
    pub const fn new() -> Self {
        Self
    }
}

#[async_trait::async_trait]
impl PrivacyHook for StoragePrivacyHook {
    fn module_id(&self) -> &'static str {
        MODULE_ID
    }

    async fn export(&self, subject: &PrivacySubject) -> Result<PrivacyExportBundle, PrivacyError> {
        let accounts = subject_accounts(subject, "export").await?;
        let user_uuid = subject.user_id.as_uuid();
        let mut records = Vec::new();
        for account_id in accounts {
            let account_uuid = account_id.as_uuid();
            let rows = with_tenant_tx(account_id, async move |tx| {
                db::query!(
                    tx,
                    "SELECT id, account_id, uploaded_by_user_id, disk, object_key,
                        original_filename, content_type, size_bytes, sha256_hex,
                        visibility, metadata, created_at, updated_at
                    FROM storage_objects
                    WHERE account_id = {account_uuid}
                      AND uploaded_by_user_id = {user_uuid}
                    ORDER BY created_at ASC, id ASC"
                )
                .select_as::<StorageObjectRow>()
                .await
            })
            .await
            .map_err(|error| PrivacyError::HookFailed {
                module_id: MODULE_ID.to_owned(),
                operation: "export",
                message: error.to_string(),
            })?;
            records.extend(rows.into_iter().map(|row| {
                json!({
                    "id": row.id.to_string(),
                    "disk": row.disk,
                    "objectKey": row.object_key,
                    "originalFilename": row.original_filename,
                    "contentType": row.content_type,
                    "sizeBytes": row.size_bytes,
                    "sha256Hex": row.sha256_hex,
                    "visibility": row.visibility,
                    "createdAt": IsoDateTime::from_timestamp(row.created_at).to_rfc3339(),
                    "updatedAt": IsoDateTime::from_timestamp(row.updated_at).to_rfc3339(),
                })
            }));
        }
        Ok(PrivacyExportBundle {
            module_id: MODULE_ID.to_owned(),
            records: serde_json::Value::Array(records),
        })
    }

    async fn delete(&self, subject: &PrivacySubject) -> Result<PrivacyOperationReport, PrivacyError> {
        clear_uploader(subject, "delete").await
    }

    async fn anonymize(
        &self,
        subject: &PrivacySubject,
    ) -> Result<PrivacyOperationReport, PrivacyError> {
        clear_uploader(subject, "anonymize").await
    }
}

async fn subject_accounts(
    subject: &PrivacySubject,
    operation: &'static str,
) -> Result<Vec<AccountId>, PrivacyError> {
    if let Some(account_id) = subject.account_id {
        return Ok(vec![account_id]);
    }
    let user_uuid = subject.user_id.as_uuid();
    let present = db::query!(
        "SELECT CASE WHEN to_regclass('public.accounts') IS NOT NULL
               AND to_regprocedure('public.app_user_memberships(uuid)') IS NOT NULL
             THEN 1::bigint ELSE 0::bigint END"
    )
    .scalar::<i64>()
    .await
    .map_err(|error| PrivacyError::HookFailed {
        module_id: MODULE_ID.to_owned(),
        operation,
        message: error.to_string(),
    })?
    .unwrap_or(0);
    if present != 0 {
        #[derive(Debug, db::FromRow)]
        struct MembershipAccountRow {
            account_id: Uuid,
        }
        #[derive(Debug, db::FromRow)]
        struct OwnedAccountRow {
            id: Uuid,
        }
        let memberships = db::query!(
            "SELECT account_id FROM app_user_memberships({user_uuid})"
        )
        .select_as::<MembershipAccountRow>()
        .await
        .map_err(|error| PrivacyError::HookFailed {
            module_id: MODULE_ID.to_owned(),
            operation,
            message: error.to_string(),
        })?;
        let owned = db::query!(
            "SELECT id FROM accounts WHERE owner_user_id = {user_uuid}"
        )
        .select_as::<OwnedAccountRow>()
        .await
        .map_err(|error| PrivacyError::HookFailed {
            module_id: MODULE_ID.to_owned(),
            operation,
            message: error.to_string(),
        })?;
        let mut accounts = BTreeSet::new();
        for row in memberships {
            accounts.insert(AccountId::from_uuid(row.account_id));
        }
        for row in owned {
            accounts.insert(AccountId::from_uuid(row.id));
        }
        if !accounts.is_empty() {
            return Ok(accounts.into_iter().collect());
        }
    } else if let Some(raw) = kit_core::tenancy::current_account_id()
        && let Ok(account_id) = AccountId::parse(raw.trim())
    {
        return Ok(vec![account_id]);
    }
    Err(PrivacyError::HookFailed {
        module_id: MODULE_ID.to_owned(),
        operation,
        message: "global privacy scope could not be resolved to any account".to_owned(),
    })
}

async fn clear_uploader(
    subject: &PrivacySubject,
    operation: &'static str,
) -> Result<PrivacyOperationReport, PrivacyError> {
    const RETAINED_REASON: &str =
        "tenant storage objects and metadata are retained until the account is deleted";
    let accounts = subject_accounts(subject, operation).await?;
    let user_uuid = subject.user_id.as_uuid();
    let mut total_affected = 0_u64;
    let mut any_remaining = false;
    for account_id in accounts {
        let account_uuid = account_id.as_uuid();
        let (affected, remaining) = with_tenant_tx(account_id, async move |tx| {
            let cleared = db::query!(
                tx,
                "UPDATE storage_objects
                 SET uploaded_by_user_id = NULL, updated_at = now()
                 WHERE account_id = {account_uuid}
                   AND uploaded_by_user_id = {user_uuid}
                 RETURNING id"
            )
            .select_as::<Uuid>()
            .await?;
            let affected = cleared.len() as u64;
            let remaining = db::query!(
                tx,
                "SELECT count(*) AS count FROM storage_objects WHERE account_id = {account_uuid}"
            )
            .scalar::<i64>()
            .await?
            .unwrap_or(0);
            Ok::<_, laravel::Error>((affected, remaining))
        })
        .await
        .map_err(|error| PrivacyError::HookFailed {
            module_id: MODULE_ID.to_owned(),
            operation,
            message: error.to_string(),
        })?;
        total_affected = total_affected.saturating_add(affected);
        any_remaining |= remaining > 0;
    }
    Ok(PrivacyOperationReport {
        module_id: MODULE_ID.to_owned(),
        records_affected: total_affected,
        retained_reason: any_remaining.then(|| RETAINED_REASON.to_owned()),
    })
}


