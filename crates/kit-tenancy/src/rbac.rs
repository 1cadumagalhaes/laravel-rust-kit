//! UUIDv7, team-scoped RBAC wrapper around `spatie-laravel-permission 0.1.7`.
//!
//! The wrapper closes the upstream footguns documented in the Phase 0 audit:
//!
//! - [`KitRole`] and [`KitPermission`] use UUIDv7 keys and every role is owned
//!   by an account (`account_id NOT NULL`); [`KitRole::create_role`] rejects
//!   `team: None` so global roles cannot be created.
//! - [`VerifiedSubject`] cannot be constructed with a caller-asserted team:
//!   its constructor [`RbacService::verified_subject`] verifies the membership
//!   row through the `app_account_role` SECURITY DEFINER function.
//! - Wildcard permissions are disabled, so only exact seeded permission names
//!   grant access.
//! - Permission catalog and role seeding take a transaction-scoped advisory
//!   lock and upsert idempotently before syncing role permissions.

use kit_core::controls::{Authorizer, ControlError};
use kit_core::tenancy::{AccountId, AccountRole, ActorContext, UserId};
use laravel::db::{self, Builder};
use laravel::model::{BelongsToMany, Column, ManyToMany, create, model};
use laravel::time::Timestamp;
use spatie_permission::{
    GrantModel, PermissionConfig, PermissionModel, Registrar, RoleModel, Subject,
};
use uuid::Uuid;

use crate::config::{RoleCatalog, TENANCY_PERMISSIONS};
use crate::error::TenancyServiceError;

/// Morph type stored in `model_has_roles.model_type` and
/// `model_has_permissions.model_type` for user subjects.
pub const USER_MODEL_TYPE: &str = "user";

/// UUIDv7 `permissions` model for `spatie-laravel-permission`.
#[model(table = "permissions")]
pub struct KitPermission {
    /// Persisted UUIDv7 key.
    pub id: Uuid,
    /// Ability name within the guard namespace.
    pub name: String,
    /// Authorization namespace.
    pub guard_name: String,
    /// Creation time.
    pub created_at: Option<Timestamp>,
    /// Last update time.
    pub updated_at: Option<Timestamp>,
    /// Inverse role relation through `role_has_permissions`.
    #[belongs_to_many(
        table = "role_has_permissions",
        foreign_join_key = "permission_id",
        related_join_key = "role_id"
    )]
    pub roles: BelongsToMany<KitRole>,
}

/// UUIDv7 `roles` model for `spatie-laravel-permission`.
///
/// Every role belongs to exactly one account through the non-null
/// `account_id` team column; global roles are forbidden by the schema and by
/// [`RoleModel::create_role`].
#[model(table = "roles", morph = "role")]
pub struct KitRole {
    /// Persisted UUIDv7 key.
    pub id: Uuid,
    /// Account that owns the role.
    pub account_id: Uuid,
    /// Role slug within the account and guard namespace.
    pub name: String,
    /// Authorization namespace.
    pub guard_name: String,
    /// Creation time.
    pub created_at: Option<Timestamp>,
    /// Last update time.
    pub updated_at: Option<Timestamp>,
    /// Native relation to this role's permissions.
    #[belongs_to_many(
        table = "role_has_permissions",
        foreign_join_key = "role_id",
        related_join_key = "permission_id"
    )]
    pub permissions: BelongsToMany<KitPermission>,
}

impl GrantModel for KitPermission {
    const NAME: Column<Self, String> = Self::name;
    const GUARD: Column<Self, String> = Self::guard_name;

    fn query() -> Builder<Self> {
        Self::query()
    }
}

impl GrantModel for KitRole {
    const NAME: Column<Self, String> = Self::name;
    const GUARD: Column<Self, String> = Self::guard_name;

    fn query() -> Builder<Self> {
        Self::query()
    }
}

impl PermissionModel for KitPermission {
    const MODEL_PERMISSIONS: &'static str = "model_has_permissions";

    async fn create_permission(name: &str, guard: &str) -> laravel::Result<Self> {
        // Assign the UUIDv7 key explicitly: `Uuid`'s `ModelKey` source is generated, but the
        // package contract requires the wrapper to persist keys deterministically.
        let id = Uuid::now_v7();
        create!(KitPermission {
            id,
            name,
            guard_name: guard,
        })
        .await
    }
}

impl RoleModel for KitRole {
    type Permission = KitPermission;
    type ModelKey = Uuid;
    type TeamKey = Uuid;

    const TEAM: Option<&'static str> = Some("account_id");
    const MODEL_ROLES: &'static str = "model_has_roles";
    const ROLE_PERMISSIONS: &'static str = "role_has_permissions";
    const ROLE_PIVOT_KEY: &'static str = "role_id";
    const PERMISSION_PIVOT_KEY: &'static str = "permission_id";
    const MODEL_MORPH_KEY: &'static str = "model_id";
    const TEAM_FOREIGN_KEY: &'static str = "account_id";

    fn team_id(&self) -> Option<String> {
        Some(self.account_id.to_string())
    }

    async fn create_role(name: &str, guard: &str, team: Option<&str>) -> laravel::Result<Self> {
        let Some(team) = team else {
            return Err(laravel::Error::msg(
                "tenancy roles require an account_id; global roles are not allowed",
            ));
        };
        let account_id: Uuid = team.parse()?;
        let id = Uuid::now_v7();
        create!(KitRole {
            id,
            account_id,
            name,
            guard_name: guard,
        })
        .await
    }

    fn permission_relation(&self) -> ManyToMany<Self, Self::Permission> {
        self.permissions()
    }
}

/// Map a Laravel error into a tenancy error, preserving downcasted
/// [`TenancyServiceError`] values and classifying RBAC failures as
/// [`TenancyServiceError::Rbac`].
#[expect(
    clippy::needless_pass_by_value,
    reason = "Used directly with Result::map_err"
)]
fn rbac_error(error: laravel::Error) -> TenancyServiceError {
    if let Some(tenancy) = error.downcast_ref::<TenancyServiceError>() {
        return tenancy.clone();
    }
    TenancyServiceError::Rbac(error.to_string())
}

/// An authorization subject whose account membership was verified.
///
/// The inner [`Subject`] is private and the struct can only be constructed by
/// [`RbacService::verified_subject`], so callers cannot assert a team the user
/// does not belong to.
#[derive(Debug, Clone)]
pub struct VerifiedSubject {
    user_id: UserId,
    account_id: AccountId,
    role: AccountRole,
    subject: Subject,
}

impl VerifiedSubject {
    /// The verified user identifier.
    #[must_use]
    pub fn user_id(&self) -> UserId {
        self.user_id
    }

    /// The verified account (team) identifier.
    #[must_use]
    pub fn account_id(&self) -> AccountId {
        self.account_id
    }

    /// The membership role read during the single verification lookup.
    #[must_use]
    pub fn role(&self) -> &AccountRole {
        &self.role
    }

    /// Borrow the underlying `spatie-laravel-permission` subject.
    #[must_use]
    pub fn subject(&self) -> &Subject {
        &self.subject
    }
}

/// Team-scoped RBAC service backed by UUIDv7 [`KitRole`] models.
#[derive(Debug, Clone)]
pub struct RbacService {
    registrar: Registrar<KitRole>,
}

impl RbacService {
    /// Build an RBAC service for `default_guard` with teams enabled and
    /// wildcard permissions disabled.
    ///
    /// # Errors
    ///
    /// Returns [`TenancyServiceError::Rbac`] when `default_guard` is empty or
    /// whitespace-only.
    pub fn new(default_guard: impl Into<String>) -> Result<Self, TenancyServiceError> {
        let config = PermissionConfig {
            default_guard: default_guard.into(),
            teams: true,
            enable_wildcard_permission: false,
            ..PermissionConfig::default()
        };
        let registrar = Registrar::<KitRole>::new(config).map_err(rbac_error)?;
        Ok(Self { registrar })
    }

    /// Borrow the underlying registrar.
    #[must_use]
    pub fn registrar(&self) -> &Registrar<KitRole> {
        &self.registrar
    }

    /// The configured default guard namespace.
    #[must_use]
    pub fn guard(&self) -> &str {
        &self.registrar.config().default_guard
    }

    /// Verify that `user_id` is a member of `account_id` and build a
    /// [`VerifiedSubject`] for that account.
    ///
    /// Membership is checked through `app_account_role`, a `SECURITY DEFINER`
    /// helper that bypasses the fail-closed membership RLS policy.
    ///
    /// # Errors
    ///
    /// Returns [`TenancyServiceError::NotAMember`] when the user is not a
    /// member of the account, or a database error when the lookup fails.
    pub async fn verified_subject(
        &self,
        user_id: UserId,
        account_id: AccountId,
    ) -> Result<VerifiedSubject, TenancyServiceError> {
        let role = crate::db::membership_role(account_id, user_id).await?;
        let Some(role) = role else {
            return Err(TenancyServiceError::NotAMember {
                account_id,
                user_id,
            });
        };
        let subject = Subject::new(USER_MODEL_TYPE, user_id.as_uuid(), self.guard())
            .for_team(account_id.as_uuid());
        Ok(VerifiedSubject {
            user_id,
            account_id,
            role,
            subject,
        })
    }

    /// Seed the eight canonical tenancy permissions for the configured guard.
    ///
    /// Uses `ON CONFLICT DO NOTHING`, so repeated calls are safe.
    ///
    /// # Errors
    ///
    /// Returns a database error when the insert fails.
    pub async fn seed_permissions(&self) -> Result<(), TenancyServiceError> {
        let guard = self.guard().to_owned();
        for permission in TENANCY_PERMISSIONS {
            let id = Uuid::now_v7();
            db::query!(
                "INSERT INTO permissions (id, name, guard_name)
                 VALUES ({id}, {permission}, {guard})
                 ON CONFLICT (name, guard_name) DO NOTHING"
            )
            .insert()
            .await?;
        }
        self.registrar
            .forget_cached_permissions()
            .await
            .map_err(rbac_error)?;
        Ok(())
    }

    /// Seed the catalog's permissions and account-scoped roles inside the
    /// caller's active tenant transaction.
    ///
    /// The caller must already run inside
    /// [`crate::db::with_tenant_tx`] for `account_id`: the `roles` and
    /// `role_has_permissions` policies are fail-closed and the advisory lock is
    /// transaction-scoped. A `pg_advisory_xact_lock` keyed by the account
    /// serializes concurrent seeding, permissions and roles are upserted with
    /// `ON CONFLICT DO NOTHING` using fresh UUIDv7 keys, and every role's
    /// permissions are then synced to match the catalog.
    ///
    /// # Errors
    ///
    /// Returns a database/RBAC error when a statement or permission sync
    /// fails, or [`TenancyServiceError::UnknownRole`] if an inserted role
    /// cannot be reloaded.
    pub async fn seed_account_roles_in_tx(
        &self,
        account_id: AccountId,
        catalog: &RoleCatalog,
    ) -> Result<(), TenancyServiceError> {
        let account_uuid = account_id.as_uuid();
        let lock_key = format!("tenancy:rbac:{account_id}");
        db::query!(
            "SELECT count(*) AS lock_count
             FROM (SELECT pg_advisory_xact_lock(hashtextextended({lock_key}, 0))) AS tenancy_rbac_lock"
        )
        .scalar::<i64>()
        .await?;

        let guard = self.guard().to_owned();
        for permission in catalog.all_permissions() {
            let id = Uuid::now_v7();
            db::query!(
                "INSERT INTO permissions (id, name, guard_name)
                 VALUES ({id}, {permission}, {guard})
                 ON CONFLICT (name, guard_name) DO NOTHING"
            )
            .insert()
            .await?;
        }

        for definition in catalog.roles() {
            let role_id = Uuid::now_v7();
            let slug = definition.slug.clone();
            db::query!(
                "INSERT INTO roles (id, account_id, name, guard_name)
                 VALUES ({role_id}, {account_uuid}, {slug}, {guard})
                 ON CONFLICT (account_id, name, guard_name) DO NOTHING"
            )
            .insert()
            .await?;

            let role = self
                .find_account_role(account_id, &definition.slug)
                .await?;
            let permissions = definition.permissions.clone();
            self.registrar
                .role(&role)
                .await
                .map_err(rbac_error)?
                .sync_permissions(permissions.iter().map(String::as_str))
                .await
                .map_err(rbac_error)?;
        }
        // The catalog changed, so every cached permission listing (including
        // `get_all_permissions`) is stale. `forget_cached_permissions` registers an
        // `after_commit` hook, so the store is only touched once the caller's tenant
        // transaction commits.
        self.registrar
            .forget_cached_permissions()
            .await
            .map_err(rbac_error)?;
        Ok(())
    }

    /// Seed the catalog's permissions and account roles inside a fresh
    /// [`crate::db::with_tenant_tx`] transaction for `account_id`.
    ///
    /// # Errors
    ///
    /// Returns a database/RBAC error when the transaction or seeding fails.
    pub async fn seed_account_roles(
        &self,
        account_id: AccountId,
        catalog: &RoleCatalog,
    ) -> Result<(), TenancyServiceError> {
        let this = self.clone();
        let catalog = catalog.clone();
        crate::db::with_tenant_tx(account_id, async move |_tx| {
            this.seed_account_roles_in_tx(account_id, &catalog)
                .await
                .map_err(laravel::Error::from)
        })
        .await?;
        Ok(())
    }

    /// Replace a member's assigned roles inside the caller's active tenant
    /// transaction.
    ///
    /// First checks that the `(account_id, user_id)` membership row exists in
    /// the current tenant transaction (failing closed if the transaction's RLS
    /// scope is a different account or unset), then syncs the single `role`
    /// for the verified subject. Any other role assignments for the subject in
    /// this account are detached.
    ///
    /// # Errors
    ///
    /// Returns [`TenancyServiceError::NotAMember`] when the membership row is
    /// not visible in the current transaction, [`TenancyServiceError::UnknownRole`]
    /// when the role is not seeded for the account, or an RBAC/database error.
    pub async fn sync_user_role_in_tx(
        &self,
        subject: &VerifiedSubject,
        role: &AccountRole,
    ) -> Result<(), TenancyServiceError> {
        let account_uuid = subject.account_id.as_uuid();
        let user_uuid = subject.user_id.as_uuid();
        let present = db::query!(
            "SELECT 1 AS present FROM account_memberships
             WHERE account_id = {account_uuid} AND user_id = {user_uuid}"
        )
        .scalar::<i32>()
        .await?;
        if present.is_none() {
            return Err(TenancyServiceError::NotAMember {
                account_id: subject.account_id,
                user_id: subject.user_id,
            });
        }

        let role_row = self
            .find_account_role(subject.account_id, role.as_str())
            .await?;
        self.registrar
            .user(subject.subject.clone())
            .map_err(rbac_error)?
            .sync_roles([role_row.identifier()])
            .await
            .map_err(rbac_error)?;
        Ok(())
    }

    /// Delete every role and direct-permission assignment for `subject` in its
    /// account, inside the caller's active tenant transaction.
    ///
    /// Runs during member removal inside [`crate::db::with_tenant_tx`]; every
    /// delete is explicitly filtered by `account_id` in addition to the
    /// fail-closed RLS policy on the pivot tables.
    ///
    /// # Errors
    ///
    /// Returns a database error when either delete fails.
    pub async fn clear_user_assignments_in_tx(
        &self,
        subject: &VerifiedSubject,
    ) -> Result<(), TenancyServiceError> {
        let account_uuid = subject.account_id.as_uuid();
        let user_uuid = subject.user_id.as_uuid();
        db::table(<KitRole as RoleModel>::MODEL_ROLES)
            .filter(
                db::col("model_type").eq(USER_MODEL_TYPE)
                    & db::col(<KitRole as RoleModel>::MODEL_MORPH_KEY).eq(user_uuid)
                    & db::col(<KitRole as RoleModel>::TEAM_FOREIGN_KEY).eq(account_uuid),
            )
            .delete()
            .await?;
        db::table(<KitPermission as PermissionModel>::MODEL_PERMISSIONS)
            .filter(
                db::col("model_type").eq(USER_MODEL_TYPE)
                    & db::col(<KitRole as RoleModel>::MODEL_MORPH_KEY).eq(user_uuid)
                    & db::col(<KitRole as RoleModel>::TEAM_FOREIGN_KEY).eq(account_uuid),
            )
            .delete()
            .await?;
        Ok(())
    }

    /// Whether `subject` holds `permission`.
    ///
    /// Unknown permission names deny (`false`); database failures propagate as
    /// errors instead of turning into grants. The lookup always runs inside
    /// [`crate::db::with_tenant_tx`] for the subject's account, so
    /// `app.current_account_id` is bound even when the caller is not already in a
    /// tenant transaction (same-tenant nesting is idempotent; a cross-tenant
    /// nested call fails closed with `500`).
    ///
    /// # Errors
    ///
    /// Returns [`TenancyServiceError::Rbac`] when the RBAC lookup fails.
    pub async fn can(
        &self,
        subject: &VerifiedSubject,
        permission: &str,
    ) -> Result<bool, TenancyServiceError> {
        let account_id = subject.account_id;
        let this = self.clone();
        let subject = subject.clone();
        let permission = permission.to_owned();
        crate::db::with_tenant_tx(account_id, async move |_tx| {
            this.can_in_tx(&subject, &permission)
                .await
                .map_err(laravel::Error::from)
        })
        .await
        .map_err(TenancyServiceError::from)
    }

    /// Whether `subject` holds `permission` inside the caller's active tenant
    /// transaction.
    ///
    /// The caller must already run inside `with_tenant_tx` for the subject's
    /// account so the fail-closed RBAC policies see the tenant GUC.
    ///
    /// # Errors
    ///
    /// Returns [`TenancyServiceError::Rbac`] when the RBAC lookup fails.
    pub(crate) async fn can_in_tx(
        &self,
        subject: &VerifiedSubject,
        permission: &str,
    ) -> Result<bool, TenancyServiceError> {
        self.registrar
            .user(subject.subject.clone())
            .map_err(rbac_error)?
            .can(permission)
            .await
            .map_err(rbac_error)
    }

    /// Require `permission` for `subject`, returning
    /// [`TenancyServiceError::PermissionDenied`] when it is absent.
    ///
    /// # Errors
    ///
    /// Returns [`TenancyServiceError::PermissionDenied`] when the subject lacks
    /// the permission, or an RBAC error when the lookup fails.
    pub async fn authorize(
        &self,
        subject: &VerifiedSubject,
        permission: &str,
    ) -> Result<(), TenancyServiceError> {
        if self.can(subject, permission).await? {
            Ok(())
        } else {
            Err(TenancyServiceError::PermissionDenied {
                permission: permission.to_owned(),
            })
        }
    }

    /// Every permission name effectively granted to `subject` through its
    /// roles and direct assignments, sorted alphabetically.
    ///
    /// Runs inside [`crate::db::with_tenant_tx`] for the subject's account, so the
    /// role and pivot policies are always evaluated with the tenant bound.
    ///
    /// # Errors
    ///
    /// Returns [`TenancyServiceError::Rbac`] when the RBAC lookup fails.
    pub async fn effective_permissions(
        &self,
        subject: &VerifiedSubject,
    ) -> Result<Vec<String>, TenancyServiceError> {
        let account_id = subject.account_id;
        let this = self.clone();
        let subject = subject.clone();
        crate::db::with_tenant_tx(account_id, async move |_tx| {
            this.effective_permissions_in_tx(&subject)
                .await
                .map_err(laravel::Error::from)
        })
        .await
        .map_err(TenancyServiceError::from)
    }

    /// Every permission name effectively granted to `subject` (role and direct)
    /// inside the caller's active tenant transaction.
    ///
    /// # Errors
    ///
    /// Returns [`TenancyServiceError::Rbac`] when the RBAC lookup fails.
    pub(crate) async fn effective_permissions_in_tx(
        &self,
        subject: &VerifiedSubject,
    ) -> Result<Vec<String>, TenancyServiceError> {
        let mut permissions: Vec<String> = self
            .registrar
            .user(subject.subject.clone())
            .map_err(rbac_error)?
            .get_all_permissions()
            .await
            .map_err(rbac_error)?
            .into_iter()
            .map(|permission| permission.grant_name().to_owned())
            .collect();
        permissions.sort();
        permissions.dedup();
        Ok(permissions)
    }

    /// The permission names granted to an account-scoped role, sorted
    /// alphabetically.
    ///
    /// Reads through [`crate::db::with_tenant_tx`] so `roles`,
    /// `role_has_permissions` and `permissions` resolve under the tenant GUC.
    ///
    /// # Errors
    ///
    /// Returns [`TenancyServiceError::UnknownRole`] when the role is not
    /// seeded for the account, or an RBAC error when the lookup fails.
    pub async fn role_permissions(
        &self,
        account_id: AccountId,
        role: &str,
    ) -> Result<Vec<String>, TenancyServiceError> {
        let this = self.clone();
        let role = role.to_owned();
        crate::db::with_tenant_tx(account_id, async move |_tx| {
            this.role_permissions_in_tx(account_id, &role)
                .await
                .map_err(laravel::Error::from)
        })
        .await
        .map_err(TenancyServiceError::from)
    }

    /// The permission names granted to an account-scoped role inside the
    /// caller's active tenant transaction.
    ///
    /// # Errors
    ///
    /// Returns [`TenancyServiceError::UnknownRole`] when the role is not
    /// seeded for the account, or an RBAC error when the lookup fails.
    pub(crate) async fn role_permissions_in_tx(
        &self,
        account_id: AccountId,
        role: &str,
    ) -> Result<Vec<String>, TenancyServiceError> {
        let role_row = self.find_account_role(account_id, role).await?;
        let mut permissions: Vec<String> = self
            .registrar
            .role(&role_row)
            .await
            .map_err(rbac_error)?
            .permissions()
            .await
            .map_err(rbac_error)?
            .into_iter()
            .map(|permission| permission.grant_name().to_owned())
            .collect();
        permissions.sort();
        permissions.dedup();
        Ok(permissions)
    }

    async fn find_account_role(
        &self,
        account_id: AccountId,
        role: &str,
    ) -> Result<KitRole, TenancyServiceError> {
        let team = account_id.to_string();
        match self
            .registrar
            .find_role(role, self.guard(), Some(&team))
            .await
        {
            Ok(role) => Ok(role),
            Err(error) => {
                if error
                    .downcast_ref::<spatie_permission::Error>()
                    .is_some_and(|error| {
                        matches!(error, spatie_permission::Error::RoleDoesNotExist(..))
                    })
                {
                    Err(TenancyServiceError::UnknownRole(role.to_owned()))
                } else {
                    Err(rbac_error(error))
                }
            }
        }
    }
}

/// [`Authorizer`] implementation backed by [`RbacService`].
///
/// Denies (`false`) anonymous actors, actors without an active account, and
/// actors whose membership in the active account cannot be verified. Backend
/// failures other than missing membership surface as
/// [`ControlError::Backend`].
#[derive(Debug, Clone)]
pub struct KitRbacAuthorizer {
    rbac: RbacService,
}

impl KitRbacAuthorizer {
    /// Wrap an [`RbacService`].
    #[must_use]
    pub fn new(rbac: RbacService) -> Self {
        Self { rbac }
    }

    /// Borrow the wrapped RBAC service.
    #[must_use]
    pub fn rbac(&self) -> &RbacService {
        &self.rbac
    }
}

#[async_trait::async_trait]
impl Authorizer for KitRbacAuthorizer {
    /// Whether `actor` holds `permission`.
    ///
    /// # Errors
    ///
    /// Returns [`ControlError::Backend`] when membership verification or the
    /// RBAC lookup fails.
    async fn can(&self, actor: &ActorContext, permission: &str) -> Result<bool, ControlError> {
        let (Some(user_id), Some(account_id)) = (actor.user_id, actor.active_account_id) else {
            return Ok(false);
        };
        let subject = match self.rbac.verified_subject(user_id, account_id).await {
            Ok(subject) => subject,
            Err(TenancyServiceError::NotAMember { .. }) => return Ok(false),
            Err(error) => return Err(ControlError::Backend(error.to_string())),
        };
        self.rbac
            .can(&subject, permission)
            .await
            .map_err(|error| ControlError::Backend(error.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn service_enables_teams_and_disables_wildcards() {
        let service = RbacService::new("web").expect("service");
        assert_eq!(service.guard(), "web");
        let config = service.registrar().config();
        assert_eq!(config.default_guard, "web");
        assert!(config.teams);
        assert!(!config.enable_wildcard_permission);
        assert!(!config.events_enabled);
    }

    #[test]
    fn service_rejects_empty_guard() {
        let error = RbacService::new("   ").expect_err("empty guard");
        assert!(
            matches!(error, TenancyServiceError::Rbac(ref message) if message.contains("default guard")),
            "unexpected error: {error:?}"
        );
    }

    #[test]
    fn models_use_uuidv7_account_scoped_team_contract() {
        assert_eq!(USER_MODEL_TYPE, "user");
        assert_eq!(<KitRole as RoleModel>::TEAM, Some("account_id"));
        assert_eq!(<KitRole as RoleModel>::TEAM_FOREIGN_KEY, "account_id");
        assert_eq!(<KitRole as RoleModel>::MODEL_ROLES, "model_has_roles");
        assert_eq!(<KitRole as RoleModel>::ROLE_PERMISSIONS, "role_has_permissions");
        assert_eq!(<KitRole as RoleModel>::ROLE_PIVOT_KEY, "role_id");
        assert_eq!(<KitRole as RoleModel>::PERMISSION_PIVOT_KEY, "permission_id");
        assert_eq!(<KitRole as RoleModel>::MODEL_MORPH_KEY, "model_id");
        assert_eq!(
            <KitPermission as PermissionModel>::MODEL_PERMISSIONS,
            "model_has_permissions"
        );
        // The `GrantModel` column constants are wired in the impls above; the
        // registrar constructor already accepted this model with teams enabled.
        let service = RbacService::new("web").expect("service");
        assert_eq!(service.guard(), "web");
    }

    #[tokio::test]
    async fn create_role_rejects_global_roles() {
        let error = <KitRole as RoleModel>::create_role("owner", "web", None)
            .await
            .expect_err("global roles must be rejected");
        assert!(error.to_string().contains("account_id"), "{error}");
    }
}
