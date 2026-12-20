//! PostgreSQL-backed [`EntitlementChecker`] strictly separate from RBAC and
//! feature release flags.

use async_trait::async_trait;
use kit_core::controls::{ControlError, EntitlementChecker};
use kit_core::tenancy::{AccountId, with_tenant_tx};
use laravel::db;

/// Checks account feature entitlements directly against `account_entitlements`
/// inside fail-closed tenant RLS transactions ([`with_tenant_tx`]).
#[derive(Debug, Clone, Copy, Default)]
pub struct PostgresEntitlementChecker;

impl PostgresEntitlementChecker {
    /// Create a new PostgreSQL entitlement checker.
    #[must_use]
    pub const fn new() -> Self {
        Self
    }
}

#[async_trait]
impl EntitlementChecker for PostgresEntitlementChecker {
    async fn has_entitlement(
        &self,
        account_id: AccountId,
        feature_key: &str,
    ) -> Result<bool, ControlError> {
        let account_uuid = account_id.as_uuid();
        let feature_key = feature_key.to_owned();
        let now = jiff::Timestamp::now();

        let exists = with_tenant_tx(account_id, async move |tx| {
            let found = db::query!(
                tx,
                "SELECT EXISTS (
                    SELECT 1
                    FROM account_entitlements
                    WHERE account_id = {account_uuid}
                      AND feature_key = {feature_key}
                      AND revoked_at IS NULL
                      AND granted_at <= {now}
                      AND (expires_at IS NULL OR expires_at > {now})
                )"
            )
            .scalar::<bool>()
            .await?
            .unwrap_or(false);
            Ok(found)
        })
        .await
        .map_err(|error| ControlError::Backend(error.to_string()))?;

        Ok(exists)
    }

    async fn active_entitlements(
        &self,
        account_id: AccountId,
    ) -> Result<Vec<String>, ControlError> {
        let account_uuid = account_id.as_uuid();
        let now = jiff::Timestamp::now();

        let keys = with_tenant_tx(account_id, async move |tx| {
            let rows = db::query!(
                tx,
                "SELECT DISTINCT feature_key
                FROM account_entitlements
                WHERE account_id = {account_uuid}
                  AND revoked_at IS NULL
                  AND granted_at <= {now}
                  AND (expires_at IS NULL OR expires_at > {now})
                ORDER BY feature_key ASC"
            )
            .select_as::<String>()
            .await?;
            Ok(rows)
        })
        .await
        .map_err(|error| ControlError::Backend(error.to_string()))?;

        Ok(keys)
    }
}
