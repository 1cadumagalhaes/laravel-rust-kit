//! Tenancy module configuration, permission catalog, and role catalog.

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use kit_core::tenancy::AccountMode;

use crate::error::TenancyServiceError;

/// Module identifier registered in the module registry.
pub const MODULE_ID: &str = "tenancy";

/// Permission to read an account and its settings.
pub const PERM_ACCOUNT_READ: &str = "account.read";
/// Permission to update an account's name and settings.
pub const PERM_ACCOUNT_UPDATE: &str = "account.update";
/// Permission to delete an organization account.
pub const PERM_ACCOUNT_DELETE: &str = "account.delete";
/// Permission to list the account's members and invitations.
pub const PERM_MEMBERS_READ: &str = "members.read";
/// Permission to invite new members to the account.
pub const PERM_MEMBERS_INVITE: &str = "members.invite";
/// Permission to change a member's role.
pub const PERM_MEMBERS_UPDATE_ROLE: &str = "members.update_role";
/// Permission to remove a member from the account.
pub const PERM_MEMBERS_REMOVE: &str = "members.remove";
/// Permission to revoke a pending invitation.
pub const PERM_INVITATIONS_REVOKE: &str = "invitations.revoke";

/// Every permission declared by the tenancy module.
pub const TENANCY_PERMISSIONS: [&str; 8] = [
    PERM_ACCOUNT_READ,
    PERM_ACCOUNT_UPDATE,
    PERM_ACCOUNT_DELETE,
    PERM_MEMBERS_READ,
    PERM_MEMBERS_INVITE,
    PERM_MEMBERS_UPDATE_ROLE,
    PERM_MEMBERS_REMOVE,
    PERM_INVITATIONS_REVOKE,
];

/// Default RBAC guard namespace for tenancy permissions and roles.
pub const DEFAULT_PERMISSION_GUARD: &str = "web";

/// Default invitation lifetime: seven days.
pub const DEFAULT_INVITATION_TTL_SECS: u64 = 7 * 24 * 60 * 60;

/// Audit event emitted when an account is created.
pub const AUDIT_ACCOUNT_CREATED: &str = "tenancy.account.created";
/// Audit event emitted when an account is updated.
pub const AUDIT_ACCOUNT_UPDATED: &str = "tenancy.account.updated";
/// Audit event emitted when an account is deleted.
pub const AUDIT_ACCOUNT_DELETED: &str = "tenancy.account.deleted";
/// Audit event emitted when an invitation is created.
pub const AUDIT_INVITATION_CREATED: &str = "tenancy.invitation.created";
/// Audit event emitted when an invitation is accepted.
pub const AUDIT_INVITATION_ACCEPTED: &str = "tenancy.invitation.accepted";
/// Audit event emitted when an invitation is revoked.
pub const AUDIT_INVITATION_REVOKED: &str = "tenancy.invitation.revoked";
/// Audit event emitted when a member's role changes.
pub const AUDIT_MEMBER_ROLE_UPDATED: &str = "tenancy.member.role_updated";
/// Audit event emitted when a member is removed.
pub const AUDIT_MEMBER_REMOVED: &str = "tenancy.member.removed";

/// Every audit event emitted by the tenancy module.
pub const TENANCY_AUDIT_EVENTS: [&str; 8] = [
    AUDIT_ACCOUNT_CREATED,
    AUDIT_ACCOUNT_UPDATED,
    AUDIT_ACCOUNT_DELETED,
    AUDIT_INVITATION_CREATED,
    AUDIT_INVITATION_ACCEPTED,
    AUDIT_INVITATION_REVOKED,
    AUDIT_MEMBER_ROLE_UPDATED,
    AUDIT_MEMBER_REMOVED,
];

/// Validate a role slug against `^[a-z][a-z0-9_-]{0,63}$`.
///
/// # Errors
///
/// Returns [`TenancyServiceError::InvalidRoleSlug`] when `value` does not
/// match the allowed role slug pattern.
pub fn validate_role_slug(value: &str) -> Result<(), TenancyServiceError> {
    let bytes = value.as_bytes();
    let valid = !bytes.is_empty()
        && bytes.len() <= 64
        && bytes[0].is_ascii_lowercase()
        && bytes[1..].iter().all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || *byte == b'_' || *byte == b'-'
        });
    if valid {
        Ok(())
    } else {
        Err(TenancyServiceError::InvalidRoleSlug(value.to_owned()))
    }
}

/// Validate an account slug against `^[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?$`.
///
/// # Errors
///
/// Returns [`TenancyServiceError::InvalidAccountSlug`] when `value` does not
/// match the allowed account slug pattern.
pub fn validate_account_slug(value: &str) -> Result<(), TenancyServiceError> {
    let bytes = value.as_bytes();
    let valid = if bytes.len() == 1 {
        bytes[0].is_ascii_lowercase() || bytes[0].is_ascii_digit()
    } else if (2..=63).contains(&bytes.len()) {
        let first = bytes[0];
        let last = bytes[bytes.len() - 1];
        let edge_ok = |byte: u8| byte.is_ascii_lowercase() || byte.is_ascii_digit();
        edge_ok(first)
            && edge_ok(last)
            && bytes[1..bytes.len() - 1]
                .iter()
                .all(|byte| edge_ok(*byte) || *byte == b'-')
    } else {
        false
    };
    if valid {
        Ok(())
    } else {
        Err(TenancyServiceError::InvalidAccountSlug(value.to_owned()))
    }
}

/// One role in a [`RoleCatalog`]: its slug and the permissions it grants.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoleDefinition {
    /// Role slug stored in `account_memberships.role` and `roles.name`.
    pub slug: String,
    /// Permission names granted to the role.
    pub permissions: Vec<String>,
}

/// The roles and permissions seeded for every account.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoleCatalog {
    roles: BTreeMap<String, RoleDefinition>,
    permissions: BTreeSet<String>,
}

impl Default for RoleCatalog {
    fn default() -> Self {
        let admin_permissions = TENANCY_PERMISSIONS
            .iter()
            .copied()
            .filter(|permission| *permission != PERM_ACCOUNT_DELETE);
        let catalog = Self {
            roles: BTreeMap::new(),
            permissions: TENANCY_PERMISSIONS
                .iter()
                .map(|permission| (*permission).to_owned())
                .collect(),
        };
        catalog
            .with_role("owner", TENANCY_PERMISSIONS)
            .with_role("admin", admin_permissions)
            .with_role("member", [PERM_ACCOUNT_READ, PERM_MEMBERS_READ])
    }
}

impl RoleCatalog {
    /// Register (or replace) a role with its permissions.
    ///
    /// Any permission referenced by the role is added to the catalog's
    /// permission set.
    #[must_use]
    pub fn with_role(
        mut self,
        slug: impl Into<String>,
        permissions: impl IntoIterator<Item = impl Into<String>>,
    ) -> Self {
        let slug = slug.into();
        let permissions: Vec<String> = permissions.into_iter().map(Into::into).collect();
        self.permissions
            .extend(permissions.iter().cloned());
        self.roles.insert(
            slug.clone(),
            RoleDefinition {
                slug,
                permissions,
            },
        );
        self
    }

    /// Add a permission to the catalog's seedable permission set.
    #[must_use]
    pub fn with_permission(mut self, permission: impl Into<String>) -> Self {
        self.permissions.insert(permission.into());
        self
    }

    /// Every role in the catalog, ordered by slug.
    #[must_use]
    pub fn roles(&self) -> Vec<RoleDefinition> {
        self.roles.values().cloned().collect()
    }

    /// Look up a role by slug.
    #[must_use]
    pub fn role(&self, slug: &str) -> Option<&RoleDefinition> {
        self.roles.get(slug)
    }

    /// Every permission in the catalog, ordered alphabetically.
    #[must_use]
    pub fn all_permissions(&self) -> Vec<String> {
        self.permissions.iter().cloned().collect()
    }

    /// Every role slug in the catalog, ordered alphabetically.
    #[must_use]
    pub fn available_role_slugs(&self) -> Vec<String> {
        self.roles.keys().cloned().collect()
    }
}

/// Configuration for the tenancy module.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TenancyConfig {
    /// Which account shapes the application allows.
    pub account_mode: AccountMode,
    /// Lifetime of newly created invitations.
    pub invitation_ttl: Duration,
    /// RBAC guard namespace used for tenancy permissions and roles.
    pub permission_guard: String,
    /// Base URL prepended to the invitation accept path in outbound mail.
    pub accept_invitation_base_url: String,
    /// Roles and permissions seeded for every account.
    pub role_catalog: RoleCatalog,
}

impl Default for TenancyConfig {
    fn default() -> Self {
        Self {
            account_mode: AccountMode::Both,
            invitation_ttl: Duration::from_secs(DEFAULT_INVITATION_TTL_SECS),
            permission_guard: DEFAULT_PERMISSION_GUARD.to_owned(),
            accept_invitation_base_url: "http://localhost".to_owned(),
            role_catalog: RoleCatalog::default(),
        }
    }
}

impl TenancyConfig {
    /// Set the allowed account mode.
    #[must_use]
    pub fn with_account_mode(mut self, mode: AccountMode) -> Self {
        self.account_mode = mode;
        self
    }

    /// Set the invitation lifetime.
    #[must_use]
    pub fn with_invitation_ttl(mut self, ttl: Duration) -> Self {
        self.invitation_ttl = ttl;
        self
    }

    /// Set the RBAC guard namespace.
    #[must_use]
    pub fn with_permission_guard(mut self, guard: impl Into<String>) -> Self {
        self.permission_guard = guard.into();
        self
    }

    /// Set the base URL used in invitation links.
    #[must_use]
    pub fn with_accept_invitation_base_url(mut self, base_url: impl Into<String>) -> Self {
        self.accept_invitation_base_url = base_url.into();
        self
    }

    /// Replace the role catalog.
    #[must_use]
    pub fn with_role_catalog(mut self, role_catalog: RoleCatalog) -> Self {
        self.role_catalog = role_catalog;
        self
    }
}

#[cfg(test)]
mod tests {
    use kit_core::tenancy::AccountMode;

    use super::*;

    #[test]
    fn constants_cover_all_permissions_and_audit_events() {
        assert_eq!(MODULE_ID, "tenancy");
        assert_eq!(TENANCY_PERMISSIONS.len(), 8);
        assert!(TENANCY_PERMISSIONS.contains(&PERM_ACCOUNT_READ));
        assert!(TENANCY_PERMISSIONS.contains(&PERM_ACCOUNT_UPDATE));
        assert!(TENANCY_PERMISSIONS.contains(&PERM_ACCOUNT_DELETE));
        assert!(TENANCY_PERMISSIONS.contains(&PERM_MEMBERS_READ));
        assert!(TENANCY_PERMISSIONS.contains(&PERM_MEMBERS_INVITE));
        assert!(TENANCY_PERMISSIONS.contains(&PERM_MEMBERS_UPDATE_ROLE));
        assert!(TENANCY_PERMISSIONS.contains(&PERM_MEMBERS_REMOVE));
        assert!(TENANCY_PERMISSIONS.contains(&PERM_INVITATIONS_REVOKE));
        assert_eq!(DEFAULT_PERMISSION_GUARD, "web");
        assert_eq!(DEFAULT_INVITATION_TTL_SECS, 604_800);

        assert_eq!(TENANCY_AUDIT_EVENTS.len(), 8);
        assert!(TENANCY_AUDIT_EVENTS.contains(&AUDIT_ACCOUNT_CREATED));
        assert!(TENANCY_AUDIT_EVENTS.contains(&AUDIT_ACCOUNT_UPDATED));
        assert!(TENANCY_AUDIT_EVENTS.contains(&AUDIT_ACCOUNT_DELETED));
        assert!(TENANCY_AUDIT_EVENTS.contains(&AUDIT_INVITATION_CREATED));
        assert!(TENANCY_AUDIT_EVENTS.contains(&AUDIT_INVITATION_ACCEPTED));
        assert!(TENANCY_AUDIT_EVENTS.contains(&AUDIT_INVITATION_REVOKED));
        assert!(TENANCY_AUDIT_EVENTS.contains(&AUDIT_MEMBER_ROLE_UPDATED));
        assert!(TENANCY_AUDIT_EVENTS.contains(&AUDIT_MEMBER_REMOVED));
    }

    #[test]
    fn role_slug_validation_accepts_and_rejects_expected_values() {
        for valid in ["a", "owner", "admin", "member", "custom_role-1", &"a".repeat(64)] {
            assert!(validate_role_slug(valid).is_ok(), "expected valid: {valid}");
        }
        for invalid in [
            "",
            "Owner",
            "1role",
            "-role",
            "_role",
            "bad slug",
            "bad.slug",
            "caf\u{e9}",
            "bad/slug",
        ] {
            assert_eq!(
                validate_role_slug(invalid),
                Err(TenancyServiceError::InvalidRoleSlug(invalid.to_owned())),
                "expected invalid: {invalid}"
            );
        }
        assert!(validate_role_slug(&"a".repeat(65)).is_err());
    }

    #[test]
    fn account_slug_validation_accepts_and_rejects_expected_values() {
        for valid in ["a", "0", "acme", "acme-co", "a-b-c", "acme-2", &"a".repeat(63)] {
            assert!(validate_account_slug(valid).is_ok(), "expected valid: {valid}");
        }
        for invalid in [
            "",
            "Acme",
            "-acme",
            "acme-",
            "ac_me",
            "acme co",
            "acme.co",
            &"a".repeat(64),
        ] {
            assert_eq!(
                validate_account_slug(invalid),
                Err(TenancyServiceError::InvalidAccountSlug(invalid.to_owned())),
                "expected invalid: {invalid}"
            );
        }
    }

    #[test]
    fn default_role_catalog_has_owner_admin_and_member() {
        let catalog = RoleCatalog::default();
        assert_eq!(
            catalog.available_role_slugs(),
            vec!["admin".to_owned(), "member".to_owned(), "owner".to_owned()]
        );
        assert_eq!(catalog.all_permissions().len(), 8);
        for permission in TENANCY_PERMISSIONS {
            assert!(
                catalog.all_permissions().contains(&permission.to_owned()),
                "missing permission {permission}"
            );
        }

        let owner = catalog.role("owner").expect("owner role");
        assert_eq!(owner.slug, "owner");
        assert_eq!(owner.permissions.len(), 8);
        assert!(owner.permissions.contains(&PERM_ACCOUNT_DELETE.to_owned()));

        let admin = catalog.role("admin").expect("admin role");
        assert_eq!(admin.permissions.len(), 7);
        assert!(!admin.permissions.contains(&PERM_ACCOUNT_DELETE.to_owned()));
        for permission in TENANCY_PERMISSIONS {
            if permission != PERM_ACCOUNT_DELETE {
                assert!(admin.permissions.contains(&permission.to_owned()));
            }
        }

        let member = catalog.role("member").expect("member role");
        assert_eq!(
            member.permissions,
            vec![PERM_ACCOUNT_READ.to_owned(), PERM_MEMBERS_READ.to_owned()]
        );
        assert!(catalog.role("unknown").is_none());
    }

    #[test]
    fn custom_roles_and_permissions_register_in_order() {
        let catalog = RoleCatalog::default()
            .with_role("auditor", ["account.read", "audit.read"])
            .with_permission("extra.perm");

        let auditor = catalog.role("auditor").expect("auditor role");
        assert_eq!(auditor.permissions, vec!["account.read", "audit.read"]);
        assert!(catalog.all_permissions().contains(&"audit.read".to_owned()));
        assert!(catalog.all_permissions().contains(&"extra.perm".to_owned()));
        assert_eq!(
            catalog.available_role_slugs(),
            vec![
                "admin".to_owned(),
                "auditor".to_owned(),
                "member".to_owned(),
                "owner".to_owned(),
            ]
        );
        let mut sorted = catalog.all_permissions();
        let expected = sorted.clone();
        sorted.sort();
        assert_eq!(sorted, expected);
    }

    #[test]
    fn config_defaults_and_builders() {
        let config = TenancyConfig::default();
        assert_eq!(config.account_mode, AccountMode::Both);
        assert_eq!(
            config.invitation_ttl,
            Duration::from_secs(DEFAULT_INVITATION_TTL_SECS)
        );
        assert_eq!(config.permission_guard, DEFAULT_PERMISSION_GUARD);
        assert_eq!(config.accept_invitation_base_url, "http://localhost");
        assert_eq!(config.role_catalog, RoleCatalog::default());

        let custom_catalog = RoleCatalog::default().with_role("viewer", [PERM_ACCOUNT_READ]);
        let configured = TenancyConfig::default()
            .with_account_mode(AccountMode::OrganizationsOnly)
            .with_invitation_ttl(Duration::from_secs(60))
            .with_permission_guard("api")
            .with_accept_invitation_base_url("https://app.example.test")
            .with_role_catalog(custom_catalog.clone());
        assert_eq!(configured.account_mode, AccountMode::OrganizationsOnly);
        assert_eq!(configured.invitation_ttl, Duration::from_secs(60));
        assert_eq!(configured.permission_guard, "api");
        assert_eq!(
            configured.accept_invitation_base_url,
            "https://app.example.test"
        );
        assert_eq!(configured.role_catalog, custom_catalog);
    }
}
