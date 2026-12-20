//! Sole-owner deletion guard.
//!
//! A user who is the only delete-capable member of an organization with active
//! members must not disappear from it: the organization would be left without
//! an owner. The guard runs **before** any privacy hook, so a blocked deletion
//! never touches module data.
//!
//! The reason text is the one `kit-tenancy` uses, so both layers describe the
//! same invariant and the service's case-insensitive `sole owner` detection
//! recognizes a hook-level refusal too.

use async_trait::async_trait;
use kit_core::extensions::PrivacySubject;
use kit_core::tenancy::AccountId;
use serde::{Deserialize, Serialize};

use crate::error::PrivacyServiceError;

/// The reason recorded when the sole-owner invariant blocks a deletion.
pub const SOLE_OWNER_REASON: &str = "user is the sole owner of an organization with active members; transfer ownership or delete the organization first";

/// Membership roles that keep an organization delete-capable.
#[cfg(feature = "postgres")]
const DELETE_CAPABLE_ROLES: [&str; 2] = ["owner", "admin"];

/// One organization account that blocks the subject's deletion.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SoleOwnerBlock {
    /// The organization account the subject owns.
    pub account_id: AccountId,
    /// The organization's display name, when it is known.
    pub account_name: Option<String>,
    /// Members of the organization other than the subject.
    pub member_count: u64,
    /// Why the deletion was refused.
    pub reason: String,
}

impl SoleOwnerBlock {
    /// Build a block with the canonical sole-owner reason.
    #[must_use]
    pub fn new(account_id: AccountId, account_name: Option<String>, member_count: u64) -> Self {
        Self {
            account_id,
            account_name,
            member_count,
            reason: SOLE_OWNER_REASON.to_owned(),
        }
    }
}

/// A check that refuses deletion for a sole owner.
///
/// The service consults the guard **before** running any privacy hook, so a
/// sole-owner refusal never lets a module partially mutate its data.
#[async_trait]
pub trait SoleOwnerGuard: Send + Sync {
    /// Return every organization account that blocks the subject's deletion.
    ///
    /// # Errors
    ///
    /// Returns [`PrivacyServiceError`] when the check cannot be completed. A
    /// failing check is treated as a failed deletion request, never as "no
    /// blocks".
    async fn check_sole_owner(
        &self,
        subject: &PrivacySubject,
    ) -> Result<Vec<SoleOwnerBlock>, PrivacyServiceError>;
}

/// A guard that never blocks. Useful for single-user hosts and tests.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoopSoleOwnerGuard;

#[async_trait]
impl SoleOwnerGuard for NoopSoleOwnerGuard {
    async fn check_sole_owner(
        &self,
        _subject: &PrivacySubject,
    ) -> Result<Vec<SoleOwnerBlock>, PrivacyServiceError> {
        Ok(Vec::new())
    }
}

/// The PostgreSQL guard that reads `accounts` and `account_memberships`.
///
/// Both tables are optional: a host that never installed `kit-tenancy` simply
/// has no organization accounts, so the guard returns no blocks. Membership
/// rows are read inside [`with_tenant_tx`](kit_core::tenancy::with_tenant_tx)
/// because they are fail-closed under row level security.
#[cfg(feature = "postgres")]
#[derive(Debug, Clone, Copy, Default)]
pub struct PostgresSoleOwnerGuard;

#[cfg(feature = "postgres")]
impl PostgresSoleOwnerGuard {
    /// Create the guard.
    #[must_use]
    pub const fn new() -> Self {
        Self
    }

    fn database_failure(error: &laravel::Error) -> PrivacyServiceError {
        PrivacyServiceError::Database(error.to_string())
    }

    /// Whether the tenancy tables exist in this database.
    async fn tenancy_tables_present() -> Result<bool, PrivacyServiceError> {
        laravel::db::query!(
            "SELECT (to_regclass('public.accounts') IS NOT NULL
                AND to_regclass('public.account_memberships') IS NOT NULL) AS present"
        )
        .scalar::<bool>()
        .await
        .map_err(|error| Self::database_failure(&error))
        .map(|present| present.unwrap_or(false))
    }

    /// Organization accounts owned by the subject, narrowed to the subject's
    /// account scope when it has one.
    async fn owned_organizations(
        subject: &PrivacySubject,
    ) -> Result<Vec<OwnedOrganizationRow>, PrivacyServiceError> {
        use laravel::db;

        let owner = subject.user_id.as_uuid();
        let rows = match subject.account_id {
            Some(account_id) => {
                let scoped = account_id.as_uuid();
                db::query!(
                    "SELECT id, name FROM accounts
                     WHERE kind = 'organization' AND owner_user_id = {owner} AND id = {scoped}
                     ORDER BY created_at, id"
                )
                .select_as::<OwnedOrganizationRow>()
                .await
            }
            None => {
                db::query!(
                    "SELECT id, name FROM accounts
                     WHERE kind = 'organization' AND owner_user_id = {owner}
                     ORDER BY created_at, id"
                )
                .select_as::<OwnedOrganizationRow>()
                .await
            }
        };
        rows.map_err(|error| Self::database_failure(&error))
    }

    /// Other members and other delete-capable members of one account, read
    /// inside the account's tenant transaction.
    async fn membership_counts(
        account_id: AccountId,
        user_id: kit_core::tenancy::UserId,
    ) -> Result<(u64, u64), PrivacyServiceError> {
        use kit_core::tenancy::with_tenant_tx;
        use laravel::db;

        let account = account_id.as_uuid();
        let subject = user_id.as_uuid();
        let owner_role = DELETE_CAPABLE_ROLES[0];
        let admin_role = DELETE_CAPABLE_ROLES[1];
        let counts = with_tenant_tx(account_id, async move |tx| {
            let other_members = db::query!(
                tx,
                "SELECT count(*) AS others FROM account_memberships
                 WHERE account_id = {account} AND user_id <> {subject}"
            )
            .scalar::<i64>()
            .await?
            .unwrap_or(0);
            let other_capable = db::query!(
                tx,
                "SELECT count(*) AS capable FROM account_memberships
                 WHERE account_id = {account} AND user_id <> {subject}
                   AND role IN ({owner_role}, {admin_role})"
            )
            .scalar::<i64>()
            .await?
            .unwrap_or(0);
            Ok((other_members, other_capable))
        })
        .await
        .map_err(|error| Self::database_failure(&error))?;

        Ok((
            u64::try_from(counts.0).unwrap_or(0),
            u64::try_from(counts.1).unwrap_or(0),
        ))
    }
}

#[cfg(feature = "postgres")]
#[derive(Debug, laravel::db::FromRow)]
struct OwnedOrganizationRow {
    id: uuid::Uuid,
    name: String,
}

#[cfg(feature = "postgres")]
#[async_trait]
impl SoleOwnerGuard for PostgresSoleOwnerGuard {
    async fn check_sole_owner(
        &self,
        subject: &PrivacySubject,
    ) -> Result<Vec<SoleOwnerBlock>, PrivacyServiceError> {
        if !Self::tenancy_tables_present().await? {
            return Ok(Vec::new());
        }

        let mut blocks = Vec::new();
        for organization in Self::owned_organizations(subject).await? {
            let account_id = AccountId::from_uuid(organization.id);
            let (other_members, other_capable) =
                Self::membership_counts(account_id, subject.user_id).await?;
            if other_members > 0 && other_capable == 0 {
                blocks.push(SoleOwnerBlock::new(
                    account_id,
                    Some(organization.name),
                    other_members,
                ));
            }
        }
        Ok(blocks)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sole_owner_reason_matches_the_tenancy_wording() {
        assert!(SOLE_OWNER_REASON.contains("sole owner"));
        assert!(SOLE_OWNER_REASON.contains("transfer ownership"));
        let block = SoleOwnerBlock::new(AccountId::new(), Some("Acme".to_owned()), 2);
        assert_eq!(block.reason, SOLE_OWNER_REASON);
        assert_eq!(block.member_count, 2);
    }

    #[tokio::test]
    async fn noop_guard_never_blocks() {
        let guard = NoopSoleOwnerGuard;
        let subject = PrivacySubject {
            user_id: kit_core::tenancy::UserId::new(),
            account_id: None,
        };
        assert!(
            SoleOwnerGuard::check_sole_owner(&guard, &subject)
                .await
                .expect("noop guard")
                .is_empty()
        );
    }
}
