//! Audit and privacy hooks contributed by the tenancy module.
//!
//! [`TenancyAuditHook`] turns [`AuditEvent`]s into structured `tracing` fields
//! without ever logging e-mail addresses, invitation tokens, or token hashes.
//! [`TenancyPrivacyHook`] exports, deletes, and anonymizes the account data the
//! tenancy module owns (`users`, `accounts`, `account_memberships`,
//! `account_invitations`, and the RBAC pivots).
//!
//! Every tenant-scoped statement runs inside [`with_tenant_tx`], because
//! `account_memberships`, `account_invitations`, `roles`,
//! `role_has_permissions`, `model_has_roles`, and `model_has_permissions` are
//! fail-closed under row level security.

use std::collections::BTreeSet;
use std::str::FromStr;

use async_trait::async_trait;
use kit_core::extensions::{
    AuditError, AuditEvent, AuditHook, PrivacyError, PrivacyExportBundle, PrivacyHook,
    PrivacyOperationReport, PrivacySubject,
};
use kit_core::i18n::IsoDateTime;
use kit_core::tenancy::{AccountId, AccountKind, AccountRole, UserId};
use laravel::db;
use serde_json::json;
use uuid::Uuid;

use crate::config::{DEFAULT_PERMISSION_GUARD, MODULE_ID};
use crate::db::{user_memberships, with_tenant_tx};
use crate::rbac::USER_MODEL_TYPE;
use crate::service::{
    count_delete_capable_members, earliest_delete_capable_member, earliest_member,
    member_is_delete_capable,
};

/// Why a privacy deletion was refused.
const SOLE_OWNER_RETAINED_REASON: &str =
    "user is the sole owner of an organization with active members; transfer ownership or delete the organization first";

/// Why an account-scoped anonymization (or delete) left the global `users` row
/// untouched.
const SCOPED_ANONYMIZE_RETAINED_REASON: &str =
    "global user identity cannot be anonymized in an account-scoped request; pass account_id: None to anonymize the user record";

/// Why the global `users` row was retained after partial account cleanup.
const OWNED_ACCOUNTS_RETAINED_REASON: &str =
    "user still owns one or more accounts after cleanup; delete or transfer those accounts and retry";

/// Why the global `users` row was retained when a concurrent membership appeared.
const REMAINING_MEMBERSHIPS_RETAINED_REASON: &str =
    "user still holds one or more account memberships after cleanup; retry deletion";

/// The display name written by [`TenancyPrivacyHook::anonymize`].
const ANONYMIZED_NAME: &str = "Deleted User";

/// Membership facts used to enforce delete-capable ownership rules for one
/// account inside its tenant transaction.
#[derive(Debug, Clone, Copy)]
struct DeletePlan {
    other_members: i64,
    user_delete_capable: bool,
    other_delete_capable: i64,
}

impl DeletePlan {
    fn retains_last_owner(&self) -> bool {
        self.other_members > 0 && self.user_delete_capable && self.other_delete_capable == 0
    }
}

/// Outcome of removing the subject from one account inside its tenant tx.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AccountDeleteOutcome {
    /// Account missing or subject is neither a member nor the owner.
    NoOp,
    /// Multi-member organization would lose its last delete-capable member.
    Retained,
    /// Number of rows deleted or updated.
    Affected(u64),
}

/// Attribute a tenancy privacy failure to `operation`.
fn privacy_failure(operation: &'static str, error: impl std::fmt::Display) -> PrivacyError {
    PrivacyError::HookFailed {
        module_id: MODULE_ID.to_owned(),
        operation,
        message: error.to_string(),
    }
}

/// The audit sink that emits tenancy events as structured `tracing` fields.
///
/// Only identifiers and action names are logged: `account_id`, `actor_id`,
/// `target_type`, `target_id`, and the action. `AuditEvent::metadata` is never
/// printed, so a caller cannot accidentally leak an e-mail address or token
/// through this hook.
#[derive(Debug, Default, Clone, Copy)]
pub struct TenancyAuditHook;

#[async_trait]
impl AuditHook for TenancyAuditHook {
    fn name(&self) -> &'static str {
        MODULE_ID
    }

    async fn record(&self, event: &AuditEvent) -> Result<(), AuditError> {
        tracing::info!(
            action = %event.action,
            account_id = event.account_id.map(|account_id| account_id.to_string()),
            actor_id = event.actor_id.map(|actor_id| actor_id.to_string()),
            target_type = event.target_type.as_deref(),
            target_id = event.target_id.as_deref(),
            occurred_at = %event.occurred_at,
            "tenancy audit event"
        );
        Ok(())
    }
}

/// One `users` row as the privacy hook reads it.
#[derive(db::FromRow)]
struct UserRow {
    id: Uuid,
    email: String,
    name: String,
    created_at: jiff::Timestamp,
    updated_at: jiff::Timestamp,
}

/// One `accounts` row owned by the subject.
#[derive(db::FromRow)]
struct OwnedAccountRow {
    id: Uuid,
    kind: String,
    name: String,
    slug: String,
    created_at: jiff::Timestamp,
}

/// One `account_memberships` row of the subject.
#[derive(db::FromRow)]
struct MembershipRow {
    account_id: Uuid,
    role: String,
    created_at: jiff::Timestamp,
}

/// One `account_invitations` row addressed to the subject.
///
/// `token_hash` is deliberately absent from this projection: it must never
/// leave the database, not even into a data-export bundle.
#[derive(db::FromRow)]
struct InvitationRow {
    id: Uuid,
    account_id: Uuid,
    email: String,
    role: String,
    expires_at: jiff::Timestamp,
    accepted_at: Option<jiff::Timestamp>,
    revoked_at: Option<jiff::Timestamp>,
    created_at: jiff::Timestamp,
}

fn iso(timestamp: jiff::Timestamp) -> String {
    IsoDateTime::from_timestamp(timestamp).to_rfc3339()
}

fn account_kind(value: &str) -> String {
    AccountKind::from_str(value)
        .map(|kind| kind.as_str().to_owned())
        .unwrap_or_else(|_| value.to_owned())
}

fn account_role(value: &str) -> String {
    AccountRole::from_str(value)
        .map(|role| role.as_str().to_owned())
        .unwrap_or_else(|_| value.to_owned())
}

/// Every account the subject is in scope for: the explicit subject account, or
/// every account they belong to and own.
async fn scoped_accounts(
    subject: &PrivacySubject,
    operation: &'static str,
) -> Result<Vec<AccountId>, PrivacyError> {
    if let Some(account_id) = subject.account_id {
        return Ok(vec![account_id]);
    }

    let memberships = user_memberships(subject.user_id)
        .await
        .map_err(|error| privacy_failure(operation, error))?;
    let mut accounts: BTreeSet<AccountId> = memberships
        .into_iter()
        .map(|(account_id, _role)| account_id)
        .collect();

    let user = subject.user_id.as_uuid();
    #[derive(db::FromRow)]
    struct AccountIdRow {
        id: Uuid,
    }
    let owned = db::query!("SELECT id FROM accounts WHERE owner_user_id = {user}")
        .select_as::<AccountIdRow>()
        .await
        .map_err(|error| privacy_failure(operation, error))?;
    accounts.extend(owned.into_iter().map(|row| AccountId::from_uuid(row.id)));

    Ok(accounts.into_iter().collect())
}

/// The tenancy module's privacy export, delete, and anonymize implementation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TenancyPrivacyHook {
    guard: String,
}

impl Default for TenancyPrivacyHook {
    fn default() -> Self {
        Self {
            guard: DEFAULT_PERMISSION_GUARD.to_owned(),
        }
    }
}

impl TenancyPrivacyHook {
    /// Build a privacy hook using [`DEFAULT_PERMISSION_GUARD`].
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Build a privacy hook scoped to the application's configured RBAC guard.
    #[must_use]
    pub fn with_guard(guard: impl Into<String>) -> Self {
        Self {
            guard: guard.into(),
        }
    }

    /// The RBAC guard queried during sole-owner delete checks.
    #[must_use]
    pub fn guard(&self) -> &str {
        &self.guard
    }

    async fn user_row(user_id: UserId, operation: &'static str) -> Result<Option<UserRow>, PrivacyError> {
        let user = user_id.as_uuid();
        db::query!(
            "SELECT id, email, name, created_at, updated_at FROM users WHERE id = {user}"
        )
        .select_one_as::<UserRow>()
        .await
        .map_err(|error| privacy_failure(operation, error))
    }

    /// Membership facts for `user_id` in `account_id` inside the active tenant
    /// transaction.
    async fn delete_plan(
        tx: &mut db::Transaction<'_>,
        account_id: AccountId,
        user_id: UserId,
        guard: &str,
    ) -> laravel::Result<DeletePlan> {
        let account_uuid = account_id.as_uuid();
        let user_uuid = user_id.as_uuid();
        let other_members = db::query!(
            tx,
            "SELECT count(*) AS others FROM account_memberships
             WHERE account_id = {account_uuid} AND user_id <> {user_uuid}"
        )
        .scalar::<i64>()
        .await?
        .unwrap_or(0);
        let user_delete_capable =
            member_is_delete_capable(tx, account_id, user_id, guard).await?;
        let other_delete_capable =
            count_delete_capable_members(tx, account_id, guard, Some(user_uuid)).await?;
        Ok(DeletePlan {
            other_members,
            user_delete_capable,
            other_delete_capable,
        })
    }

    /// Remove the subject from one account inside the active tenant transaction.
    ///
    /// The account row is locked first so concurrent membership changes and
    /// deletions serialize. An empty personal account or solo organization is
    /// deleted atomically (never left behind as a zero-member organization); a
    /// multi-member organization transfers `accounts.owner_user_id` to the
    /// earliest remaining delete-capable member before the subject's membership
    /// and RBAC assignments are removed.
    async fn apply_account_delete(
        tx: &mut db::Transaction<'_>,
        account_id: AccountId,
        user_id: UserId,
        guard: &str,
    ) -> laravel::Result<AccountDeleteOutcome> {
        let account_uuid = account_id.as_uuid();
        let user_uuid = user_id.as_uuid();

        #[derive(db::FromRow)]
        struct AccountLockRow {
            owner_user_id: Uuid,
        }

        let Some(account) = db::query!(
            tx,
            "SELECT owner_user_id FROM accounts WHERE id = {account_uuid} FOR UPDATE"
        )
        .select_one_as::<AccountLockRow>()
        .await?
        else {
            return Ok(AccountDeleteOutcome::NoOp);
        };

        let membership_present = db::query!(
            tx,
            "SELECT count(*) AS count FROM account_memberships
             WHERE account_id = {account_uuid} AND user_id = {user_uuid}"
        )
        .scalar::<i64>()
        .await?
        .unwrap_or(0)
            > 0;
        let is_owner = account.owner_user_id == user_uuid;
        if !membership_present && !is_owner {
            return Ok(AccountDeleteOutcome::NoOp);
        }

        let plan = Self::delete_plan(tx, account_id, user_id, guard).await?;
        if plan.retains_last_owner() {
            return Ok(AccountDeleteOutcome::Retained);
        }

        if plan.other_members == 0 {
            // Personal account or solo organization: delete the account row so
            // no zero-member organization is left behind. Cascading foreign keys
            // remove all tenant children atomically.
            let cascade_rows = db::query!(
                tx,
                "SELECT
                    (SELECT count(*) FROM account_memberships WHERE account_id = {account_uuid})
                  + (SELECT count(*) FROM account_invitations WHERE account_id = {account_uuid})
                  + (SELECT count(*) FROM roles WHERE account_id = {account_uuid})
                  + (SELECT count(*) FROM role_has_permissions AS rhp
                      WHERE rhp.role_id IN (SELECT r.id FROM roles AS r WHERE r.account_id = {account_uuid}))
                  + (SELECT count(*) FROM model_has_roles WHERE account_id = {account_uuid})
                  + (SELECT count(*) FROM model_has_permissions WHERE account_id = {account_uuid})
                    AS rows"
            )
            .scalar::<i64>()
            .await?
            .unwrap_or(0);
            let deleted = db::query!(tx, "DELETE FROM accounts WHERE id = {account_uuid}")
                .delete()
                .await?;
            if deleted == 0 {
                return Ok(AccountDeleteOutcome::NoOp);
            }
            return Ok(AccountDeleteOutcome::Affected(
                u64::try_from(cascade_rows.max(0)).unwrap_or(0) + deleted,
            ));
        }

        let mut affected: u64 = 0;
        if account.owner_user_id == user_uuid {
            let replacement = match earliest_delete_capable_member(
                tx,
                account_id,
                guard,
                user_id,
            )
            .await?
            {
                Some(replacement) => Some(replacement),
                None => earliest_member(tx, account_id, user_id).await?,
            };
            if let Some(new_owner) = replacement {
                affected += db::query!(
                    tx,
                    "UPDATE accounts
                     SET owner_user_id = {new_owner}, updated_at = now()
                     WHERE id = {account_uuid}"
                )
                .update()
                .await?;
            }
        }

        let model_type = USER_MODEL_TYPE;
        affected += db::query!(
            tx,
            "DELETE FROM model_has_permissions
             WHERE account_id = {account_uuid} AND model_type = {model_type} AND model_id = {user_uuid}"
        )
        .delete()
        .await?;
        affected += db::query!(
            tx,
            "DELETE FROM model_has_roles
             WHERE account_id = {account_uuid} AND model_type = {model_type} AND model_id = {user_uuid}"
        )
        .delete()
        .await?;
        affected += db::query!(
            tx,
            "DELETE FROM account_memberships
             WHERE account_id = {account_uuid} AND user_id = {user_uuid}"
        )
        .delete()
        .await?;

        Ok(AccountDeleteOutcome::Affected(affected))
    }
}

#[async_trait]
impl PrivacyHook for TenancyPrivacyHook {
    fn module_id(&self) -> &'static str {
        MODULE_ID
    }

    async fn export(&self, subject: &PrivacySubject) -> Result<PrivacyExportBundle, PrivacyError> {
        let user = Self::user_row(subject.user_id, "export").await?;

        let owner = subject.user_id.as_uuid();
        let owned_accounts: Vec<OwnedAccountRow> = if let Some(scoped_id) = subject.account_id {
            let scoped = scoped_id.as_uuid();
            db::query!(
                "SELECT id, kind, name, slug, created_at FROM accounts
                 WHERE owner_user_id = {owner} AND id = {scoped} ORDER BY created_at, id"
            )
            .select_as::<OwnedAccountRow>()
            .await
            .map_err(|error| privacy_failure("export", error))?
        } else {
            db::query!(
                "SELECT id, kind, name, slug, created_at FROM accounts
                 WHERE owner_user_id = {owner} ORDER BY created_at, id"
            )
            .select_as::<OwnedAccountRow>()
            .await
            .map_err(|error| privacy_failure("export", error))?
        };

        let accounts = scoped_accounts(subject, "export").await?;

        let mut memberships: Vec<MembershipRow> = Vec::new();
        let mut invitations: Vec<InvitationRow> = Vec::new();
        let email = user.as_ref().map(|row| row.email.clone());
        let scoped_user = subject.user_id.as_uuid();
        for account_id in &accounts {
            let account = account_id.as_uuid();
            memberships.extend(
                with_tenant_tx(*account_id, async move |tx| {
                    db::query!(
                        tx,
                        "SELECT account_id, role, created_at FROM account_memberships
                         WHERE account_id = {account} AND user_id = {scoped_user}
                         ORDER BY created_at, account_id"
                    )
                    .select_as::<MembershipRow>()
                    .await
                })
                .await
                .map_err(|error| privacy_failure("export", error))?,
            );

            let Some(email) = email.as_deref() else {
                continue;
            };
            invitations.extend(
                with_tenant_tx(*account_id, async move |tx| {
                    db::query!(
                        tx,
                        "SELECT id, account_id, email, role, expires_at, accepted_at,
                                revoked_at, created_at
                         FROM account_invitations
                         WHERE account_id = {account} AND lower(email) = lower({email})
                         ORDER BY created_at, id"
                    )
                    .select_as::<InvitationRow>()
                    .await
                })
                .await
                .map_err(|error| privacy_failure("export", error))?,
            );
        }

        let user_json = user.as_ref().map(|row| {
            json!({
                "id": UserId::from_uuid(row.id).to_string(),
                "name": row.name.clone(),
                "email": row.email.clone(),
                "createdAt": iso(row.created_at),
                "updatedAt": iso(row.updated_at),
            })
        });

        let records = json!({
            "user": user_json,
            "owned_accounts": owned_accounts
                .iter()
                .map(|row| json!({
                    "id": AccountId::from_uuid(row.id).to_string(),
                    "kind": account_kind(&row.kind),
                    "name": row.name.clone(),
                    "slug": row.slug.clone(),
                    "createdAt": iso(row.created_at),
                }))
                .collect::<Vec<serde_json::Value>>(),
            "memberships": memberships
                .iter()
                .map(|row| json!({
                    "accountId": AccountId::from_uuid(row.account_id).to_string(),
                    "role": account_role(&row.role),
                    "joinedAt": iso(row.created_at),
                }))
                .collect::<Vec<serde_json::Value>>(),
            "invitations": invitations
                .iter()
                .map(|row| json!({
                    "id": row.id.to_string(),
                    "accountId": AccountId::from_uuid(row.account_id).to_string(),
                    "email": row.email.clone(),
                    "role": account_role(&row.role),
                    "expiresAt": iso(row.expires_at),
                    "acceptedAt": row.accepted_at.map(iso),
                    "revokedAt": row.revoked_at.map(iso),
                    "createdAt": iso(row.created_at),
                }))
                .collect::<Vec<serde_json::Value>>(),
        });

        Ok(PrivacyExportBundle {
            module_id: MODULE_ID.to_owned(),
            records,
        })
    }

    async fn delete(
        &self,
        subject: &PrivacySubject,
    ) -> Result<PrivacyOperationReport, PrivacyError> {
        let user_id = subject.user_id;

        if let Some(scoped_id) = subject.account_id {
            let guard = self.guard.clone();
            let outcome = with_tenant_tx(scoped_id, async move |tx| {
                TenancyPrivacyHook::apply_account_delete(tx, scoped_id, user_id, &guard).await
            })
            .await
            .map_err(|error| privacy_failure("delete", error))?;
            return Ok(match outcome {
                AccountDeleteOutcome::NoOp => PrivacyOperationReport {
                    module_id: MODULE_ID.to_owned(),
                    records_affected: 0,
                    retained_reason: None,
                },
                AccountDeleteOutcome::Retained => PrivacyOperationReport {
                    module_id: MODULE_ID.to_owned(),
                    records_affected: 0,
                    retained_reason: Some(SOLE_OWNER_RETAINED_REASON.to_owned()),
                },
                AccountDeleteOutcome::Affected(records_affected) => PrivacyOperationReport {
                    module_id: MODULE_ID.to_owned(),
                    records_affected,
                    retained_reason: None,
                },
            });
        }

        // Global deletion: candidates are deduplicated and sorted by account id
        // so per-account locks are always acquired in a deterministic order.
        let candidates = scoped_accounts(subject, "delete").await?;

        // Pre-check every candidate before mutating anything: a sole
        // delete-capable member of a multi-member organization retains the
        // entire deletion with zero mutations.
        for account_id in &candidates {
            let account_id = *account_id;
            let guard = self.guard.clone();
            let retains = with_tenant_tx(account_id, async move |tx| {
                let plan = TenancyPrivacyHook::delete_plan(tx, account_id, user_id, &guard).await?;
                Ok::<bool, laravel::Error>(plan.retains_last_owner())
            })
            .await
            .map_err(|error| privacy_failure("delete", error))?;
            if retains {
                return Ok(PrivacyOperationReport {
                    module_id: MODULE_ID.to_owned(),
                    records_affected: 0,
                    retained_reason: Some(SOLE_OWNER_RETAINED_REASON.to_owned()),
                });
            }
        }

        let mut affected: u64 = 0;
        for account_id in &candidates {
            let account_id = *account_id;
            let guard = self.guard.clone();
            let outcome = with_tenant_tx(account_id, async move |tx| {
                TenancyPrivacyHook::apply_account_delete(tx, account_id, user_id, &guard).await
            })
            .await
            .map_err(|error| privacy_failure("delete", error))?;
            match outcome {
                AccountDeleteOutcome::NoOp => {}
                AccountDeleteOutcome::Retained => {
                    // A concurrent membership change invalidated the pre-check;
                    // keep the user row and report partial retention.
                    return Ok(PrivacyOperationReport {
                        module_id: MODULE_ID.to_owned(),
                        records_affected: affected,
                        retained_reason: Some(SOLE_OWNER_RETAINED_REASON.to_owned()),
                    });
                }
                AccountDeleteOutcome::Affected(rows) => affected += rows,
            }
        }

        let user = user_id.as_uuid();
        let remaining_owned = db::query!(
            "SELECT count(*) AS count FROM accounts WHERE owner_user_id = {user}"
        )
        .scalar::<i64>()
        .await
        .map_err(|error| privacy_failure("delete", error))?
        .unwrap_or(0);
        if remaining_owned > 0 {
            return Ok(PrivacyOperationReport {
                module_id: MODULE_ID.to_owned(),
                records_affected: affected,
                retained_reason: Some(OWNED_ACCOUNTS_RETAINED_REASON.to_owned()),
            });
        }
        let remaining_memberships = user_memberships(user_id)
            .await
            .map_err(|error| privacy_failure("delete", error))?;
        if !remaining_memberships.is_empty() {
            return Ok(PrivacyOperationReport {
                module_id: MODULE_ID.to_owned(),
                records_affected: affected,
                retained_reason: Some(REMAINING_MEMBERSHIPS_RETAINED_REASON.to_owned()),
            });
        }

        affected += db::query!("DELETE FROM users WHERE id = {user}")
            .delete()
            .await
            .map_err(|error| privacy_failure("delete", error))?;

        Ok(PrivacyOperationReport {
            module_id: MODULE_ID.to_owned(),
            records_affected: affected,
            retained_reason: None,
        })
    }

    async fn anonymize(
        &self,
        subject: &PrivacySubject,
    ) -> Result<PrivacyOperationReport, PrivacyError> {
        let Some(user_row) = TenancyPrivacyHook::user_row(subject.user_id, "anonymize").await? else {
            return Ok(PrivacyOperationReport {
                module_id: MODULE_ID.to_owned(),
                records_affected: 0,
                retained_reason: None,
            });
        };

        let old_email = user_row.email;
        if let Some(scoped_id) = subject.account_id {
            // Account-scoped requests must never mutate the global user row.
            let account = scoped_id.as_uuid();
            let scoped_email = old_email.clone();
            let affected = with_tenant_tx(scoped_id, async move |tx| {
                db::query!(
                    tx,
                    "UPDATE account_invitations
                     SET revoked_at = now()
                     WHERE account_id = {account}
                       AND lower(email) = lower({scoped_email})
                       AND accepted_at IS NULL
                       AND revoked_at IS NULL"
                )
                .update()
                .await
            })
            .await
            .map_err(|error| privacy_failure("anonymize", error))?;
            return Ok(PrivacyOperationReport {
                module_id: MODULE_ID.to_owned(),
                records_affected: affected,
                retained_reason: Some(SCOPED_ANONYMIZE_RETAINED_REASON.to_owned()),
            });
        }

        let user = subject.user_id.as_uuid();
        let anonymized_name = ANONYMIZED_NAME;
        let anonymized_email = format!("deleted-{}@anonymized.invalid", subject.user_id);
        let mut affected = db::query!(
            "UPDATE users
             SET name = {anonymized_name}, email = {anonymized_email}, updated_at = now()
             WHERE id = {user}"
        )
        .update()
        .await
        .map_err(|error| privacy_failure("anonymize", error))?;

        let accounts = scoped_accounts(subject, "anonymize").await?;
        for account_id in accounts {
            let account = account_id.as_uuid();
            let scoped_email = old_email.clone();
            affected += with_tenant_tx(account_id, async move |tx| {
                db::query!(
                    tx,
                    "UPDATE account_invitations
                     SET revoked_at = now()
                     WHERE account_id = {account}
                       AND lower(email) = lower({scoped_email})
                       AND accepted_at IS NULL
                       AND revoked_at IS NULL"
                )
                .update()
                .await
            })
            .await
            .map_err(|error| privacy_failure("anonymize", error))?;
        }

        Ok(PrivacyOperationReport {
            module_id: MODULE_ID.to_owned(),
            records_affected: affected,
            retained_reason: None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn audit_hook_is_named_after_the_module_and_records_events() {
        let hook = TenancyAuditHook;
        assert_eq!(AuditHook::name(&hook), "tenancy");
        assert_eq!(AuditHook::name(&TenancyAuditHook), MODULE_ID);
        assert_eq!(format!("{hook:?}"), "TenancyAuditHook");
        let copied = hook;
        assert_eq!(AuditHook::name(&copied), MODULE_ID);

        let mut event = AuditEvent::new("tenancy.account.created", json!({ "kind": "personal" }));
        event.account_id = Some(AccountId::default());
        event.actor_id = Some(UserId::default());
        event.target_type = Some("account".to_owned());
        event.target_id = Some("account-id".to_owned());
        hook.record(&event).await.expect("recording is infallible");
    }

    #[test]
    fn privacy_hook_is_named_after_the_module() {
        let hook = TenancyPrivacyHook::new();
        assert_eq!(PrivacyHook::module_id(&hook), "tenancy");
        assert_eq!(hook.module_id(), MODULE_ID);
        assert_eq!(hook.guard(), DEFAULT_PERMISSION_GUARD);
        assert!(format!("{hook:?}").contains("TenancyPrivacyHook"));
        let cloned = hook.clone();
        assert_eq!(cloned, hook);

        let api_hook = TenancyPrivacyHook::with_guard("api");
        assert_eq!(api_hook.guard(), "api");
        assert_eq!(api_hook.module_id(), MODULE_ID);
    }

    #[test]
    fn privacy_failures_are_attributed_to_the_module_and_operation() {
        for operation in ["export", "delete", "anonymize"] {
            let error = privacy_failure(operation, "boom");
            assert_eq!(
                error,
                PrivacyError::HookFailed {
                    module_id: "tenancy".to_owned(),
                    operation,
                    message: "boom".to_owned(),
                }
            );
            assert_eq!(
                error.to_string(),
                format!("privacy hook `tenancy` failed during {operation}: boom")
            );
        }
    }

    #[test]
    fn retained_reason_states_the_required_action() {
        assert!(SOLE_OWNER_RETAINED_REASON.contains("sole owner"));
        assert!(SOLE_OWNER_RETAINED_REASON.contains("transfer ownership"));
        assert!(SCOPED_ANONYMIZE_RETAINED_REASON.contains("account_id: None"));
        assert!(OWNED_ACCOUNTS_RETAINED_REASON.contains("still owns"));
        assert!(REMAINING_MEMBERSHIPS_RETAINED_REASON.contains("memberships"));
    }
}
