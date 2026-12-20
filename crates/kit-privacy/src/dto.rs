//! TypeScript-exported Inertia DTOs and enum wrappers for `kit-privacy`.
//!
//! Every struct serializes as `camelCase` JSON and exports a deterministic
//! `.ts` file through [`crate::exports::export_privacy_types`]. Core newtypes
//! (`AccountId`, `UserId`, `IsoDateTime`) already expose hand-written `ts-rs`
//! impls returning `"string"`, so no `#[ts(inline)]` is needed.

use std::fmt;
use std::str::FromStr;

use kit_core::i18n::IsoDateTime;
use kit_core::inertia::InertiaPage;
use kit_core::tenancy::{AccountId, UserId};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Lifecycle of a privacy export request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export_to = "PrivacyExportStatusDto.ts")]
pub enum PrivacyExportStatusDto {
    /// Recorded, not started.
    Pending,
    /// Hooks are running.
    Processing,
    /// Stored and downloadable until `expires_at`.
    Completed,
    /// A hook failed.
    Failed,
    /// The retention window passed.
    Expired,
}

impl PrivacyExportStatusDto {
    /// The database representation.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Processing => "processing",
            Self::Completed => "completed",
            Self::Failed => "failed",
            Self::Expired => "expired",
        }
    }
}

impl fmt::Display for PrivacyExportStatusDto {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for PrivacyExportStatusDto {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "pending" => Ok(Self::Pending),
            "processing" => Ok(Self::Processing),
            "completed" => Ok(Self::Completed),
            "failed" => Ok(Self::Failed),
            "expired" => Ok(Self::Expired),
            other => Err(format!("unknown privacy export status `{other}`")),
        }
    }
}

/// Whether a deletion removes rows or anonymizes them in place.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export_to = "PrivacyDeletionModeDto.ts")]
pub enum PrivacyDeletionModeDto {
    /// Delete the subject's rows.
    Delete,
    /// Replace identifying data with anonymous placeholders.
    Anonymize,
}

impl PrivacyDeletionModeDto {
    /// The database representation.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Delete => "delete",
            Self::Anonymize => "anonymize",
        }
    }
}

impl fmt::Display for PrivacyDeletionModeDto {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for PrivacyDeletionModeDto {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "delete" => Ok(Self::Delete),
            "anonymize" => Ok(Self::Anonymize),
            other => Err(format!("unknown privacy deletion mode `{other}`")),
        }
    }
}

/// How much of the subject's data a request covers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export_to = "PrivacyDeletionScopeDto.ts")]
pub enum PrivacyDeletionScopeDto {
    /// Only data owned by the active account.
    Account,
    /// Every account the subject belongs to.
    Global,
}

impl PrivacyDeletionScopeDto {
    /// The database representation.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Account => "account",
            Self::Global => "global",
        }
    }
}

impl fmt::Display for PrivacyDeletionScopeDto {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for PrivacyDeletionScopeDto {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "account" => Ok(Self::Account),
            "global" => Ok(Self::Global),
            other => Err(format!("unknown privacy deletion scope `{other}`")),
        }
    }
}

/// Lifecycle of a privacy deletion request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export_to = "PrivacyDeletionStatusDto.ts")]
pub enum PrivacyDeletionStatusDto {
    /// Recorded, not started.
    Pending,
    /// Hooks are running.
    Processing,
    /// Every module removed the data.
    Completed,
    /// Some records were legally retained.
    Retained,
    /// Refused because the subject is a sole owner.
    BlockedSoleOwner,
    /// A hook failed.
    Failed,
}

impl PrivacyDeletionStatusDto {
    /// The database representation.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Processing => "processing",
            Self::Completed => "completed",
            Self::Retained => "retained",
            Self::BlockedSoleOwner => "blocked_sole_owner",
            Self::Failed => "failed",
        }
    }
}

impl fmt::Display for PrivacyDeletionStatusDto {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for PrivacyDeletionStatusDto {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "pending" => Ok(Self::Pending),
            "processing" => Ok(Self::Processing),
            "completed" => Ok(Self::Completed),
            "retained" => Ok(Self::Retained),
            "blocked_sole_owner" => Ok(Self::BlockedSoleOwner),
            "failed" => Ok(Self::Failed),
            other => Err(format!("unknown privacy deletion status `{other}`")),
        }
    }
}

/// Lifecycle of a consent record.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export_to = "PrivacyConsentStatusDto.ts")]
pub enum PrivacyConsentStatusDto {
    /// The subject accepted the policy version.
    Granted,
    /// The subject withdrew consent.
    Withdrawn,
}

impl PrivacyConsentStatusDto {
    /// The database representation.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Granted => "granted",
            Self::Withdrawn => "withdrawn",
        }
    }
}

impl fmt::Display for PrivacyConsentStatusDto {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for PrivacyConsentStatusDto {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "granted" => Ok(Self::Granted),
            "withdrawn" => Ok(Self::Withdrawn),
            other => Err(format!("unknown privacy consent status `{other}`")),
        }
    }
}

/// What one module did during a deletion or anonymization.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "PrivacyModuleReportDto.ts")]
pub struct PrivacyModuleReportDto {
    /// Module that performed the operation.
    pub module_id: String,
    /// Number of records affected.
    #[ts(type = "number")]
    pub records_affected: u64,
    /// Why some records were retained, when they were.
    pub retained_reason: Option<String>,
}

/// A legal-retention notice attached to a deletion request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "PrivacyRetentionNoticeDto.ts")]
pub struct PrivacyRetentionNoticeDto {
    /// Module that retains the records.
    pub module_id: String,
    /// Why the records are retained.
    pub reason: String,
}

/// A privacy export request as the frontend sees it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "PrivacyExportRequestDto.ts")]
pub struct PrivacyExportRequestDto {
    /// Export request identifier (UUIDv7 string).
    pub id: String,
    /// Owning account identifier.
    pub account_id: AccountId,
    /// Subject user identifier.
    pub user_id: UserId,
    /// `account` or `global`.
    pub scope: String,
    /// Current lifecycle status.
    pub status: PrivacyExportStatusDto,
    /// Tenant-relative storage key, once stored.
    pub storage_object_key: Option<String>,
    /// SHA-256 of the stored document, hex encoded.
    pub sha256_hex: Option<String>,
    /// Stored document size in bytes.
    #[ts(type = "number | null")]
    pub size_bytes: Option<u64>,
    /// Number of secret fields removed by the sanitizer.
    #[ts(type = "number")]
    pub redacted_field_count: u64,
    /// Modules that contributed records.
    pub modules_exported: Vec<String>,
    /// Sanitized failure message, when a hook failed.
    pub error_message: Option<String>,
    /// When the object stops being downloadable.
    pub expires_at: Option<IsoDateTime>,
    /// When the object was stored.
    pub completed_at: Option<IsoDateTime>,
    /// When the request was recorded.
    pub created_at: IsoDateTime,
    /// When the row last changed.
    pub updated_at: IsoDateTime,
}

/// A privacy deletion request as the frontend sees it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "PrivacyDeletionRequestDto.ts")]
pub struct PrivacyDeletionRequestDto {
    /// Deletion request identifier (UUIDv7 string).
    pub id: String,
    /// Owning account identifier.
    pub account_id: AccountId,
    /// Subject user identifier.
    pub user_id: UserId,
    /// Delete or anonymize.
    pub mode: PrivacyDeletionModeDto,
    /// `account` or `global`.
    pub scope: PrivacyDeletionScopeDto,
    /// Current lifecycle status.
    pub status: PrivacyDeletionStatusDto,
    /// Why the deletion was requested, when the caller gave a reason.
    pub reason: Option<String>,
    /// Per-module outcome.
    pub module_reports: Vec<PrivacyModuleReportDto>,
    /// Legal-retention notices.
    pub retention_notices: Vec<PrivacyRetentionNoticeDto>,
    /// Sanitized failure message, when a hook failed.
    pub error_message: Option<String>,
    /// When the request finished.
    pub completed_at: Option<IsoDateTime>,
    /// When the request was recorded.
    pub created_at: IsoDateTime,
    /// When the row last changed.
    pub updated_at: IsoDateTime,
}

/// A consent record as the frontend sees it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "PrivacyConsentDto.ts")]
pub struct PrivacyConsentDto {
    /// Consent row identifier (UUIDv7 string).
    pub id: String,
    /// Owning account identifier.
    pub account_id: AccountId,
    /// Subject user identifier.
    pub user_id: UserId,
    /// What the consent covers, such as `marketing_email`.
    pub purpose: String,
    /// Version of the policy the subject accepted.
    pub policy_version: String,
    /// Current lifecycle status.
    pub status: PrivacyConsentStatusDto,
    /// When consent was granted.
    pub granted_at: IsoDateTime,
    /// When consent was withdrawn.
    pub withdrawn_at: Option<IsoDateTime>,
    /// Where the consent was collected.
    pub source: String,
    /// Extra structured metadata.
    #[ts(type = "Record<string, unknown>")]
    pub metadata: serde_json::Value,
    /// When the row was created.
    pub created_at: IsoDateTime,
    /// When the row last changed.
    pub updated_at: IsoDateTime,
}

/// Props for the `Settings/Privacy` Inertia page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "PrivacySettingsPageProps.ts")]
pub struct PrivacySettingsPageProps {
    /// Recent export requests for the signed-in subject.
    pub exports: Vec<PrivacyExportRequestDto>,
    /// Recent deletion requests for the signed-in subject.
    pub deletions: Vec<PrivacyDeletionRequestDto>,
    /// Consent history for the signed-in subject.
    pub consents: Vec<PrivacyConsentDto>,
    /// Whether the host allows a user to request their own deletion.
    pub allow_self_deletion: bool,
}

impl InertiaPage for PrivacySettingsPageProps {
    const COMPONENT: &'static str = "Settings/Privacy";
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enum_round_trips_match_the_database_constraints() {
        for status in [
            PrivacyExportStatusDto::Pending,
            PrivacyExportStatusDto::Processing,
            PrivacyExportStatusDto::Completed,
            PrivacyExportStatusDto::Failed,
            PrivacyExportStatusDto::Expired,
        ] {
            assert_eq!(status.as_str().parse::<PrivacyExportStatusDto>(), Ok(status));
        }
        for status in [
            PrivacyDeletionStatusDto::Pending,
            PrivacyDeletionStatusDto::Processing,
            PrivacyDeletionStatusDto::Completed,
            PrivacyDeletionStatusDto::Retained,
            PrivacyDeletionStatusDto::BlockedSoleOwner,
            PrivacyDeletionStatusDto::Failed,
        ] {
            assert_eq!(status.as_str().parse::<PrivacyDeletionStatusDto>(), Ok(status));
        }
        for mode in [PrivacyDeletionModeDto::Delete, PrivacyDeletionModeDto::Anonymize] {
            assert_eq!(mode.as_str().parse::<PrivacyDeletionModeDto>(), Ok(mode));
        }
        for scope in [
            PrivacyDeletionScopeDto::Account,
            PrivacyDeletionScopeDto::Global,
        ] {
            assert_eq!(scope.as_str().parse::<PrivacyDeletionScopeDto>(), Ok(scope));
        }
        for status in [
            PrivacyConsentStatusDto::Granted,
            PrivacyConsentStatusDto::Withdrawn,
        ] {
            assert_eq!(status.as_str().parse::<PrivacyConsentStatusDto>(), Ok(status));
        }
        assert!("unknown".parse::<PrivacyDeletionModeDto>().is_err());
    }

    #[test]
    fn settings_page_component_is_registered_once() {
        assert_eq!(PrivacySettingsPageProps::COMPONENT, "Settings/Privacy");
    }
}
