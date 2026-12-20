//! TypeScript-exported DTOs for the connections settings page.
//!
//! Every struct serializes as `camelCase` JSON, carries **no** token, secret,
//! ciphertext, or raw `bigint` field, and exports to a deterministic `.ts`
//! file via [`export_oauth_types`](crate::export_oauth_types).

use kit_core::i18n::IsoDateTime;
use kit_core::inertia::InertiaPage;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Lifecycle state of one external OAuth connection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export_to = "OAuthConnectionStatusDto.ts")]
pub enum OAuthConnectionStatusDto {
    /// Tokens are present and believed valid.
    Active,
    /// The access token expired and no refresh happened yet.
    Expired,
    /// Tokens were wiped after local or remote revocation.
    Revoked,
    /// The last refresh failed permanently.
    Error,
}

impl OAuthConnectionStatusDto {
    /// Parse the database status string.
    #[must_use]
    pub fn from_db(value: &str) -> Option<Self> {
        match value {
            "active" => Some(Self::Active),
            "expired" => Some(Self::Expired),
            "revoked" => Some(Self::Revoked),
            "error" => Some(Self::Error),
            _ => None,
        }
    }

    /// The database status string.
    #[must_use]
    pub const fn as_db_str(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Expired => "expired",
            Self::Revoked => "revoked",
            Self::Error => "error",
        }
    }
}

/// One registered OAuth provider as the settings page shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "OAuthProviderDto.ts")]
pub struct OAuthProviderDto {
    /// Provider slug, such as `github`.
    pub provider: String,
    /// Human-readable provider name.
    pub display_name: String,
    /// Scopes requested when the account connects without naming any.
    pub default_scopes: Vec<String>,
    /// Whether the provider supports RFC 7636 PKCE.
    pub supports_pkce: bool,
    /// Whether the provider supports RFC 7009 revocation.
    pub supports_revocation: bool,
    /// Whether this account already has a connection for the provider.
    pub connected: bool,
}

/// One external OAuth connection, metadata only.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "OAuthConnectionDto.ts")]
pub struct OAuthConnectionDto {
    /// Connection identifier.
    pub id: String,
    /// Provider slug.
    pub provider: String,
    /// Stable provider-side account identifier.
    pub provider_account_id: String,
    /// Human-readable provider-side account label.
    pub provider_account_label: Option<String>,
    /// Lifecycle state.
    pub status: OAuthConnectionStatusDto,
    /// Granted scopes.
    pub scopes: Vec<String>,
    /// Token type, normally `Bearer`.
    pub token_type: String,
    /// Absolute access-token expiry.
    pub access_token_expires_at: Option<IsoDateTime>,
    /// When the tokens were last refreshed.
    pub last_refreshed_at: Option<IsoDateTime>,
    /// Last permanent provider error code.
    pub last_error_code: Option<String>,
    /// When the connection was revoked.
    pub revoked_at: Option<IsoDateTime>,
    /// User who first connected the account.
    pub connected_by_user_id: Option<String>,
    /// Row creation timestamp.
    pub created_at: IsoDateTime,
    /// Row update timestamp.
    pub updated_at: IsoDateTime,
    /// Whether an encrypted access token is stored.
    pub has_access_token: bool,
    /// Whether an encrypted refresh token is stored.
    pub has_refresh_token: bool,
    /// Whether an encrypted ID token is stored.
    pub has_id_token: bool,
}

/// Props of the `Settings/Connections` Inertia page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "ConnectionsSettingsPageProps.ts")]
pub struct ConnectionsSettingsPageProps {
    /// Registered providers with connection state.
    pub providers: Vec<OAuthProviderDto>,
    /// Connections visible to this account.
    pub connections: Vec<OAuthConnectionDto>,
    /// Whether the actor may start, refresh, or revoke connections.
    pub can_manage: bool,
}

impl InertiaPage for ConnectionsSettingsPageProps {
    const COMPONENT: &'static str = "Settings/Connections";
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn connection_dto_has_no_secret_and_no_snake_case_keys() {
        let dto = OAuthConnectionDto {
            id: "01950000-0000-7000-8000-000000000001".to_owned(),
            provider: "github".to_owned(),
            provider_account_id: "42".to_owned(),
            provider_account_label: Some("Ada".to_owned()),
            status: OAuthConnectionStatusDto::Active,
            scopes: vec!["read".to_owned()],
            token_type: "Bearer".to_owned(),
            access_token_expires_at: None,
            last_refreshed_at: None,
            last_error_code: None,
            revoked_at: None,
            connected_by_user_id: None,
            created_at: IsoDateTime::now(),
            updated_at: IsoDateTime::now(),
            has_access_token: true,
            has_refresh_token: false,
            has_id_token: false,
        };
        let value = serde_json::to_value(&dto).expect("serialize dto");
        let object = value.as_object().expect("dto object");
        for key in [
            "providerAccountId",
            "providerAccountLabel",
            "accessTokenExpiresAt",
            "lastRefreshedAt",
            "lastErrorCode",
            "revokedAt",
            "connectedByUserId",
            "hasAccessToken",
            "hasRefreshToken",
            "hasIdToken",
        ] {
            assert!(object.contains_key(key), "missing camelCase key {key}");
        }
        for key in [
            "provider_account_id",
            "access_token",
            "refresh_token",
            "id_token",
            "access_token_encrypted",
        ] {
            assert!(!object.contains_key(key), "leaked key {key}");
        }
        assert_eq!(value["status"], serde_json::json!("active"));
    }

    #[test]
    fn status_roundtrips_through_db_strings() {
        for status in [
            OAuthConnectionStatusDto::Active,
            OAuthConnectionStatusDto::Expired,
            OAuthConnectionStatusDto::Revoked,
            OAuthConnectionStatusDto::Error,
        ] {
            assert_eq!(
                OAuthConnectionStatusDto::from_db(status.as_db_str()),
                Some(status)
            );
        }
        assert_eq!(OAuthConnectionStatusDto::from_db("bogus"), None);
        assert_eq!(
            ConnectionsSettingsPageProps::COMPONENT,
            "Settings/Connections"
        );
    }
}
