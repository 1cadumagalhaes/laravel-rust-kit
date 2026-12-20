//! Inertia page props and TypeScript-exported DTOs for `kit-api`.
//!
//! All structs serialize as `camelCase` JSON and never expose `key_hash` or
//! any plaintext secret except the one-time `plaintextKey` field of
//! [`CreatedApiKeyResponseDto`].

use kit_core::i18n::IsoDateTime;
use kit_core::inertia::InertiaPage;
use kit_core::tenancy::{AccountId, UserId};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::key::{ApiKeyEnvironment, ApiKeyId};
use crate::service::ApiKeyRecord;

/// API key metadata as shown in settings pages and API responses.
///
/// Never contains a key hash or plaintext secret.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "ApiKeyDto.ts")]
pub struct ApiKeyDto {
    /// Key identifier.
    pub id: ApiKeyId,
    /// Owning account.
    pub account_id: AccountId,
    /// User that created the key.
    pub created_by_user_id: UserId,
    /// Display name.
    pub name: String,
    /// Environment scope.
    pub environment: ApiKeyEnvironment,
    /// Visible key prefix.
    pub key_prefix: String,
    /// Declared permission scopes.
    pub scopes: Vec<String>,
    /// Optional per-key rate limit override.
    pub rate_limit_per_minute: Option<u32>,
    /// Optional expiration instant.
    pub expires_at: Option<IsoDateTime>,
    /// Last authenticated use.
    pub last_used_at: Option<IsoDateTime>,
    /// Revocation instant.
    pub revoked_at: Option<IsoDateTime>,
    /// User that revoked the key.
    pub revoked_by_user_id: Option<UserId>,
    /// Creation instant.
    pub created_at: IsoDateTime,
    /// Last update instant.
    pub updated_at: IsoDateTime,
}

impl From<&ApiKeyRecord> for ApiKeyDto {
    fn from(record: &ApiKeyRecord) -> Self {
        Self {
            id: record.id,
            account_id: record.account_id,
            created_by_user_id: record.created_by_user_id,
            name: record.name.clone(),
            environment: record.environment,
            key_prefix: record.key_prefix.clone(),
            scopes: record.scopes.clone(),
            rate_limit_per_minute: record.rate_limit_per_minute,
            expires_at: record.expires_at,
            last_used_at: record.last_used_at,
            revoked_at: record.revoked_at,
            revoked_by_user_id: record.revoked_by_user_id,
            created_at: record.created_at,
            updated_at: record.updated_at,
        }
    }
}

/// One scope the current actor may assign to a new API key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "ApiScopeOptionDto.ts")]
pub struct ApiScopeOptionDto {
    /// Permission scope key.
    pub scope: String,
    /// Human-readable label.
    pub label: String,
}

/// Response returned once when a new API key is created.
///
/// `plaintext_key` is the only place the plaintext secret is ever serialized.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "CreatedApiKeyResponseDto.ts")]
pub struct CreatedApiKeyResponseDto {
    /// Persisted key metadata.
    pub api_key: ApiKeyDto,
    /// Plaintext secret, shown once at creation time.
    pub plaintext_key: String,
}

/// Props for the `Settings/ApiKeys` Inertia page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "ApiKeysPageProps.ts")]
pub struct ApiKeysPageProps {
    /// API keys in the active account.
    pub keys: Vec<ApiKeyDto>,
    /// Scopes the current actor may assign.
    pub available_scopes: Vec<ApiScopeOptionDto>,
    /// Available environments.
    pub environments: Vec<ApiKeyEnvironment>,
    /// Default environment for new keys.
    pub default_environment: ApiKeyEnvironment,
    /// Whether the current actor may create or revoke API keys.
    pub can_manage: bool,
    /// Default per-key requests per minute.
    pub default_rate_limit_per_minute: u32,
    /// Maximum allowed per-key requests per minute.
    pub max_rate_limit_per_minute: u32,
}

impl InertiaPage for ApiKeysPageProps {
    const COMPONENT: &'static str = "Settings/ApiKeys";
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn api_key_dto_serializes_camel_case_without_hash() {
        let record = ApiKeyRecord {
            id: ApiKeyId::new(),
            account_id: AccountId::new(),
            created_by_user_id: UserId::new(),
            name: "CI".to_owned(),
            environment: ApiKeyEnvironment::Live,
            key_prefix: "krk_live_0123456789ab".to_owned(),
            scopes: vec!["api_keys.read".to_owned()],
            rate_limit_per_minute: Some(30),
            expires_at: None,
            last_used_at: None,
            revoked_at: None,
            revoked_by_user_id: None,
            created_at: IsoDateTime::now(),
            updated_at: IsoDateTime::now(),
        };
        let dto = ApiKeyDto::from(&record);
        let value = serde_json::to_value(&dto).unwrap();
        assert_eq!(value["keyPrefix"], "krk_live_0123456789ab");
        assert_eq!(value["rateLimitPerMinute"], 30);
        assert_eq!(value["environment"], "live");
        assert_eq!(value["createdByUserId"], record.created_by_user_id.to_string());
        assert!(value.get("keyHash").is_none());
        assert!(value.get("key_hash").is_none());
        let text = value.to_string();
        assert!(!text.contains("keyHash"));
        assert!(!text.contains("key_hash"));
    }

    #[test]
    fn page_contract_and_props_serialize() {
        let props = ApiKeysPageProps {
            keys: Vec::new(),
            available_scopes: vec![ApiScopeOptionDto {
                scope: "api_keys.read".to_owned(),
                label: "Read API keys".to_owned(),
            }],
            environments: vec![ApiKeyEnvironment::Live, ApiKeyEnvironment::Test],
            default_environment: ApiKeyEnvironment::Test,
            can_manage: true,
            default_rate_limit_per_minute: 60,
            max_rate_limit_per_minute: 600,
        };
        assert_eq!(ApiKeysPageProps::COMPONENT, "Settings/ApiKeys");
        let value = serde_json::to_value(&props).unwrap();
        assert_eq!(value["defaultEnvironment"], "test");
        assert_eq!(value["canManage"], true);
        assert_eq!(value["defaultRateLimitPerMinute"], 60);
        assert_eq!(value["maxRateLimitPerMinute"], 600);
        assert_eq!(value["availableScopes"][0]["scope"], "api_keys.read");
        assert_eq!(value["environments"], serde_json::json!(["live", "test"]));
    }
}
