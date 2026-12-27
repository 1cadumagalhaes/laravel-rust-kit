//! Platform administrator authorization.
//!
//! Every admin operation requires an authenticated actor that is *also* a
//! platform administrator **and** holds the specific `admin.*` permission.
//! The platform-admin check runs before the permission check, so an
//! organization owner holding `*` or `admin.access` is still refused: tenant
//! roles never grant platform administration.

use kit_core::tenancy::{ActorContext, UserId};

use crate::error::AdminError;
pub use crate::mail_templates::{PERM_MAIL_MANAGE, PERM_MAIL_READ};

/// Canonical module identifier.
pub const MODULE_ID: &str = "admin";

/// Permission required to open the platform administration area.
pub const PERM_ADMIN_ACCESS: &str = "admin.access";
/// Permission required to list and read users.
pub const PERM_USERS_READ: &str = "admin.users.read";
/// Permission required to change user-level platform state.
pub const PERM_USERS_MANAGE: &str = "admin.users.manage";
/// Permission required to list and read accounts.
pub const PERM_ACCOUNTS_READ: &str = "admin.accounts.read";
/// Permission required to read subscription and payment overviews.
pub const PERM_BILLING_READ: &str = "admin.billing.read";
/// Permission required to record a platform-administrator billing note.
///
/// Separate from [`PERM_BILLING_READ`] so a read-only billing auditor can never
/// append to any table, including the audit log.
pub const PERM_BILLING_MANAGE: &str = "admin.billing.manage";
/// Permission required to read flags and experiment results.
pub const PERM_FLAGS_READ: &str = "admin.flags.read";
/// Permission required to mutate flags, rules, and experiments.
pub const PERM_FLAGS_MANAGE: &str = "admin.flags.manage";
/// Permission required to read the audit log.
pub const PERM_AUDIT_READ: &str = "admin.audit.read";
/// Permission required to read queue and failed job state.
pub const PERM_JOBS_READ: &str = "admin.jobs.read";
/// Permission required to retry a failed job.
///
/// Separate from [`PERM_JOBS_READ`] so an operator watching the queue can
/// never requeue a job, which re-runs its side effects.
pub const PERM_JOBS_MANAGE: &str = "admin.jobs.manage";
/// Permission required to read public PWYW checkout leads.
pub const PERM_LEADS_READ: &str = "admin.leads.read";
/// Permission required to export public PWYW checkout leads as CSV.
///
/// Separate from [`PERM_LEADS_READ`] so a read-only auditor cannot pull the
/// whole email list off the platform.
pub const PERM_LEADS_EXPORT: &str = "admin.leads.export";

/// Every `kit-admin` permission, in canonical order.
pub const ALL_ADMIN_PERMISSIONS: [&str; 15] = [
    PERM_ADMIN_ACCESS,
    PERM_USERS_READ,
    PERM_USERS_MANAGE,
    PERM_ACCOUNTS_READ,
    PERM_BILLING_READ,
    PERM_BILLING_MANAGE,
    PERM_FLAGS_READ,
    PERM_FLAGS_MANAGE,
    PERM_AUDIT_READ,
    PERM_JOBS_READ,
    PERM_JOBS_MANAGE,
    PERM_LEADS_READ,
    PERM_LEADS_EXPORT,
    PERM_MAIL_READ,
    PERM_MAIL_MANAGE,
];

/// Require an authenticated platform administrator holding `permission`.
///
/// Returns the actor's [`UserId`] on success.
///
/// # Errors
///
/// - [`AdminError::Unauthenticated`] when the actor has no identity.
/// - [`AdminError::Forbidden`] when the actor is not a platform administrator,
///   checked before permissions so a tenant role holding `*` is still refused.
/// - [`AdminError::Forbidden`] when the actor lacks `permission`.
pub fn require_platform_admin(
    actor: &ActorContext,
    permission: &str,
) -> Result<UserId, AdminError> {
    let Some(user_id) = actor.user_id else {
        return Err(AdminError::Unauthenticated);
    };
    if !actor.is_authenticated() {
        return Err(AdminError::Unauthenticated);
    }
    if !actor.is_platform_admin {
        return Err(AdminError::Forbidden(
            "platform administrator access is required".to_owned(),
        ));
    }
    if !actor.has_permission(permission) {
        return Err(AdminError::Forbidden(format!(
            "missing permission `{permission}`"
        )));
    }
    Ok(user_id)
}

#[cfg(test)]
mod tests {
    use kit_core::tenancy::{AccountId, AccountKind, AccountRole};

    use super::*;

    fn actor(platform_admin: bool, permissions: &[&str]) -> ActorContext {
        let mut actor = ActorContext::authenticated(UserId::new(), "Ada", "ada@example.test")
            .with_permissions(permissions.iter().copied());
        if platform_admin {
            actor = actor.with_platform_admin();
        }
        actor
    }

    #[test]
    fn anonymous_actor_is_unauthenticated() {
        let error = require_platform_admin(&ActorContext::anonymous(), PERM_ADMIN_ACCESS)
            .expect_err("anonymous");
        assert_eq!(error, AdminError::Unauthenticated);
        assert_eq!(error.status_code(), http::StatusCode::UNAUTHORIZED);
    }

    #[test]
    fn organization_owner_with_wildcard_is_still_forbidden() {
        let actor = actor(false, &["*", PERM_ADMIN_ACCESS, PERM_USERS_MANAGE]).with_active_account(
            AccountId::new(),
            AccountKind::Organization,
            AccountRole::Owner,
        );
        let error =
            require_platform_admin(&actor, PERM_ADMIN_ACCESS).expect_err("tenant owner refused");
        assert!(matches!(error, AdminError::Forbidden(_)));
        assert_eq!(error.status_code(), http::StatusCode::FORBIDDEN);
    }

    #[test]
    fn platform_admin_without_the_specific_permission_is_forbidden() {
        let actor = actor(true, &[PERM_ADMIN_ACCESS]);
        let error = require_platform_admin(&actor, PERM_BILLING_READ).expect_err("missing perm");
        assert!(matches!(error, AdminError::Forbidden(_)));
    }

    #[test]
    fn platform_admin_with_the_permission_succeeds() {
        let actor = actor(true, &[PERM_ADMIN_ACCESS, PERM_BILLING_READ]);
        let user = require_platform_admin(&actor, PERM_BILLING_READ).expect("allowed");
        assert_eq!(Some(user), actor.user_id);
    }

    #[test]
    fn every_permission_is_registered_once_and_namespaced() {
        let mut sorted = ALL_ADMIN_PERMISSIONS;
        sorted.sort_unstable();
        for permission in ALL_ADMIN_PERMISSIONS {
            assert!(permission.starts_with("admin."), "{permission}");
        }
        assert_eq!(ALL_ADMIN_PERMISSIONS.len(), 15);
        let mut unique: Vec<&str> = ALL_ADMIN_PERMISSIONS.to_vec();
        unique.sort_unstable();
        unique.dedup();
        assert_eq!(unique.len(), ALL_ADMIN_PERMISSIONS.len(), "no duplicates");
    }

    #[test]
    fn billing_read_never_grants_billing_manage() {
        let reader = actor(true, &[PERM_ADMIN_ACCESS, PERM_BILLING_READ]);
        require_platform_admin(&reader, PERM_BILLING_READ).expect("read allowed");
        let error = require_platform_admin(&reader, PERM_BILLING_MANAGE)
            .expect_err("billing.read must not mutate");
        assert!(matches!(error, AdminError::Forbidden(_)));
        assert_eq!(error.status_code(), http::StatusCode::FORBIDDEN);
        assert_ne!(PERM_BILLING_READ, PERM_BILLING_MANAGE);
    }

    #[test]
    fn leads_read_never_grants_leads_export() {
        let reader = actor(true, &[PERM_ADMIN_ACCESS, PERM_LEADS_READ]);
        require_platform_admin(&reader, PERM_LEADS_READ).expect("read allowed");
        let error = require_platform_admin(&reader, PERM_LEADS_EXPORT)
            .expect_err("leads.read must not export");
        assert!(matches!(error, AdminError::Forbidden(_)));
        assert_eq!(error.status_code(), http::StatusCode::FORBIDDEN);
        assert_ne!(PERM_LEADS_READ, PERM_LEADS_EXPORT);
    }

    #[test]
    fn jobs_read_never_grants_jobs_manage() {
        let reader = actor(true, &[PERM_ADMIN_ACCESS, PERM_JOBS_READ]);
        require_platform_admin(&reader, PERM_JOBS_READ).expect("read allowed");
        let error = require_platform_admin(&reader, PERM_JOBS_MANAGE)
            .expect_err("jobs.read must not retry");
        assert!(matches!(error, AdminError::Forbidden(_)));
        assert_eq!(error.status_code(), http::StatusCode::FORBIDDEN);
        assert_ne!(PERM_JOBS_READ, PERM_JOBS_MANAGE);
    }

    #[test]
    fn mail_read_never_grants_mail_manage() {
        let reader = actor(true, &[PERM_ADMIN_ACCESS, PERM_MAIL_READ]);
        require_platform_admin(&reader, PERM_MAIL_READ).expect("read allowed");
        let error = require_platform_admin(&reader, PERM_MAIL_MANAGE)
            .expect_err("mail.read must not manage");
        assert!(matches!(error, AdminError::Forbidden(_)));
        assert_eq!(error.status_code(), http::StatusCode::FORBIDDEN);
        assert_ne!(PERM_MAIL_READ, PERM_MAIL_MANAGE);
    }
}
