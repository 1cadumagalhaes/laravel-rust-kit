//! TypeScript-exported Inertia DTOs for the storage module.

use std::collections::BTreeMap;

use kit_core::i18n::IsoDateTime;
use kit_core::inertia::InertiaPage;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::shared::StorageDriverKind;

/// TS-exported mirror of [`StorageDriverKind`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export_to = "StorageDriverKindDto.ts")]
pub enum StorageDriverKindDto {
    /// Local filesystem.
    Local,
    /// S3-compatible.
    S3,
    /// Google Cloud Storage.
    Gcs,
    /// Custom driver.
    Custom,
}

impl From<StorageDriverKind> for StorageDriverKindDto {
    fn from(value: StorageDriverKind) -> Self {
        match value {
            StorageDriverKind::Local => Self::Local,
            StorageDriverKind::S3 => Self::S3,
            StorageDriverKind::Gcs => Self::Gcs,
            StorageDriverKind::Custom => Self::Custom,
        }
    }
}

/// A stored object row exposed to Inertia and JSON endpoints.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "StorageObjectDto.ts")]
pub struct StorageObjectDto {
    /// Object row identifier (UUIDv7 string).
    pub id: String,
    /// Owning account identifier.
    pub account_id: String,
    /// Uploader user identifier, cleared on user erasure.
    pub uploaded_by_user_id: Option<String>,
    /// Storage disk name.
    pub disk: String,
    /// Tenant-relative object key.
    pub object_key: String,
    /// Original uploaded file name.
    pub original_filename: Option<String>,
    /// Stored content type.
    pub content_type: Option<String>,
    /// Object size in bytes.
    #[ts(type = "number")]
    pub size_bytes: u64,
    /// Lowercase hex SHA-256 of the object bytes.
    pub sha256_hex: Option<String>,
    /// Visibility (always `private`).
    pub visibility: String,
    /// Extra metadata.
    #[ts(type = "Record<string, unknown>")]
    pub metadata: serde_json::Value,
    /// Creation timestamp.
    pub created_at: IsoDateTime,
    /// Last update timestamp.
    pub updated_at: IsoDateTime,
}

impl StorageObjectDto {
    /// Convert a row map of string metadata into a JSON value.
    #[must_use]
    pub fn metadata_object(metadata: BTreeMap<String, String>) -> serde_json::Value {
        serde_json::to_value(metadata).unwrap_or_else(|_| serde_json::json!({}))
    }
}

/// A minted signed URL.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "SignedUrlDto.ts")]
pub struct SignedUrlDto {
    /// The signed URL.
    pub url: String,
    /// HTTP method (`GET` or `PUT`).
    pub method: String,
    /// Expiry instant.
    pub expires_at: IsoDateTime,
    /// Bound content type, when present.
    pub content_type: Option<String>,
}

/// Props for the `Storage/Index` Inertia page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "StorageIndexPageProps.ts")]
pub struct StorageIndexPageProps {
    /// Active driver kind.
    pub driver: StorageDriverKindDto,
    /// Objects visible in the current tenant.
    pub objects: Vec<StorageObjectDto>,
    /// Default signed URL lifetime in seconds.
    #[ts(type = "number")]
    pub default_signed_url_ttl_secs: u64,
    /// Maximum upload size in bytes.
    #[ts(type = "number")]
    pub max_upload_bytes: u64,
    /// Whether the actor may upload.
    pub can_write: bool,
    /// Whether the actor may delete.
    pub can_delete: bool,
}

impl InertiaPage for StorageIndexPageProps {
    const COMPONENT: &'static str = "Storage/Index";
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn driver_kind_serializes_snake_case() {
        let value = serde_json::to_value(StorageDriverKindDto::Gcs).expect("serialize");
        assert_eq!(value, serde_json::json!("gcs"));
        assert_eq!(StorageIndexPageProps::COMPONENT, "Storage/Index");
    }
}
