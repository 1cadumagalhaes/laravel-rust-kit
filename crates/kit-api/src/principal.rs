//! Resolution of the user behind an API key and strict permission
//! intersection for effective bearer permissions.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use kit_core::i18n::{IsoDateTime, LocaleContext};
use kit_core::tenancy::{AccountId, AccountKind, AccountRole, UserId};

use crate::ApiError;

/// Default permission guard queried when resolving RBAC permissions.
pub const DEFAULT_PERMISSION_GUARD: &str = "web";

/// A user's live membership and permission snapshot within one account.
///
/// `is_platform_admin` is carried for informational/reference purposes only:
/// API key bearer authentication MUST never grant platform-admin privileges,
/// regardless of this flag.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedPrincipal {
    /// User identifier.
    pub user_id: UserId,
    /// Display name.
    pub name: String,
    /// E-mail address.
    pub email: String,
    /// When the e-mail address was verified.
    pub email_verified_at: Option<IsoDateTime>,
    /// Locale and timezone preferences.
    pub locale: LocaleContext,
    /// Account the principal was resolved against.
    pub account_id: AccountId,
    /// Kind of the account.
    pub account_kind: AccountKind,
    /// Membership role in the account.
    pub role: AccountRole,
    /// Live effective permissions held by the user in the account.
    pub permissions: BTreeSet<String>,
    /// Whether the user is a platform administrator (reference only; never
    /// propagated to API key actors).
    pub is_platform_admin: bool,
}

/// Resolves a user's live account membership and permissions.
#[async_trait]
pub trait AccountPrincipalResolver: Send + Sync {
    /// Resolve `user_id` as a member of `account_id`.
    ///
    /// # Errors
    ///
    /// Returns [`ApiError::Database`] or [`ApiError::Internal`] when the
    /// backing lookup fails.
    async fn resolve_principal(
        &self,
        user_id: UserId,
        account_id: AccountId,
    ) -> Result<Option<ResolvedPrincipal>, ApiError>;
}

/// In-memory principal resolver for tests and embedding.
#[derive(Debug, Clone, Default)]
pub struct StaticPrincipalResolver {
    principals: Arc<Mutex<BTreeMap<(UserId, AccountId), ResolvedPrincipal>>>,
}

impl StaticPrincipalResolver {
    /// Create an empty resolver.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Insert or replace a principal.
    pub fn insert(&self, principal: ResolvedPrincipal) -> Option<ResolvedPrincipal> {
        let key = (principal.user_id, principal.account_id);
        self.lock().insert(key, principal)
    }

    /// Remove a principal.
    pub fn remove(
        &self,
        user_id: UserId,
        account_id: AccountId,
    ) -> Option<ResolvedPrincipal> {
        self.lock().remove(&(user_id, account_id))
    }

    /// Builder-style insert returning `self`.
    #[must_use]
    pub fn with_principal(self, principal: ResolvedPrincipal) -> Self {
        self.insert(principal);
        self
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, BTreeMap<(UserId, AccountId), ResolvedPrincipal>> {
        self.principals
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

#[async_trait]
impl AccountPrincipalResolver for StaticPrincipalResolver {
    async fn resolve_principal(
        &self,
        user_id: UserId,
        account_id: AccountId,
    ) -> Result<Option<ResolvedPrincipal>, ApiError> {
        Ok(self.lock().get(&(user_id, account_id)).cloned())
    }
}

/// PostgreSQL-backed resolver reading the membership row and the RBAC
/// permission set inside a tenant-scoped transaction.
#[cfg(feature = "postgres")]
#[derive(Debug, Clone)]
pub struct PostgresAccountPrincipalResolver {
    permission_guard: String,
}

#[cfg(feature = "postgres")]
impl PostgresAccountPrincipalResolver {
    /// Build a resolver querying permissions for `permission_guard`.
    #[must_use]
    pub fn new(permission_guard: impl Into<String>) -> Self {
        let permission_guard = permission_guard.into();
        Self {
            permission_guard: if permission_guard.trim().is_empty() {
                DEFAULT_PERMISSION_GUARD.to_owned()
            } else {
                permission_guard
            },
        }
    }

    /// The RBAC guard name used for permission lookups.
    #[must_use]
    pub fn permission_guard(&self) -> &str {
        &self.permission_guard
    }
}

#[cfg(feature = "postgres")]
impl Default for PostgresAccountPrincipalResolver {
    fn default() -> Self {
        Self::new(DEFAULT_PERMISSION_GUARD)
    }
}

#[cfg(feature = "postgres")]
#[derive(Debug, laravel::db::FromRow)]
struct IdentityRow {
    name: String,
    email: String,
    kind: String,
    role: String,
}

#[cfg(feature = "postgres")]
#[derive(Debug, laravel::db::FromRow)]
struct PermissionNameRow {
    name: String,
}

#[cfg(feature = "postgres")]
#[async_trait]
impl AccountPrincipalResolver for PostgresAccountPrincipalResolver {
    async fn resolve_principal(
        &self,
        user_id: UserId,
        account_id: AccountId,
    ) -> Result<Option<ResolvedPrincipal>, ApiError> {
        use std::str::FromStr;

        use kit_core::tenancy::with_tenant_tx;
        use laravel::db;

        let user_uuid = user_id.as_uuid();
        let account_uuid = account_id.as_uuid();
        let guard = self.permission_guard.clone();

        let resolved = with_tenant_tx(account_id, async move |tx| {
            let identity = db::query!(
                tx,
                "SELECT u.name, u.email, a.kind, m.role \
                 FROM public.users AS u \
                 JOIN public.account_memberships AS m ON m.user_id = u.id \
                 JOIN public.accounts AS a ON a.id = m.account_id \
                 WHERE m.user_id = {user_uuid} AND m.account_id = {account_uuid}"
            )
            .select_one_as::<IdentityRow>()
            .await?;

            let Some(identity) = identity else {
                return Ok(None);
            };

            let role_rows = db::query!(
                tx,
                "SELECT p.name \
                 FROM public.model_has_roles AS mr \
                 JOIN public.roles AS r ON r.id = mr.role_id AND r.account_id = mr.account_id \
                 JOIN public.role_has_permissions AS rp ON rp.role_id = r.id \
                 JOIN public.permissions AS p ON p.id = rp.permission_id \
                 WHERE mr.model_type = 'user' AND mr.model_id = {user_uuid} \
                   AND mr.account_id = {account_uuid} \
                   AND r.guard_name = {guard} AND p.guard_name = {guard} \
                 UNION \
                 SELECT p.name \
                 FROM public.model_has_permissions AS mp \
                 JOIN public.permissions AS p ON p.id = mp.permission_id \
                 WHERE mp.model_type = 'user' AND mp.model_id = {user_uuid} \
                   AND mp.account_id = {account_uuid} \
                   AND p.guard_name = {guard} \
                 ORDER BY 1"
            )
            .select_as::<PermissionNameRow>()
            .await?;

            let account_kind = AccountKind::from_str(&identity.kind)
                .map_err(|error| laravel::Error::msg(format!("invalid account kind: {error}")))?;
            let role = AccountRole::from_str(&identity.role)
                .map_err(|error| laravel::Error::msg(format!("invalid account role: {error}")))?;

            let permissions: BTreeSet<String> = role_rows
                .into_iter()
                .map(|row| row.name)
                .filter(|name| name != "*")
                .collect();

            Ok(Some(ResolvedPrincipal {
                user_id,
                name: identity.name,
                email: identity.email,
                email_verified_at: None,
                locale: LocaleContext::default(),
                account_id,
                account_kind,
                role,
                permissions,
                is_platform_admin: false,
            }))
        })
        .await
        .map_err(|error| ApiError::Database(error.to_string()))?;

        Ok(resolved)
    }
}

/// Intersect the actor's live permissions with the key's declared scopes.
///
/// The result is sorted and NEVER contains `"*"`, even when either input does.
#[must_use]
pub fn intersect_permissions(
    actor_perms: &BTreeSet<String>,
    key_scopes: &BTreeSet<String>,
) -> BTreeSet<String> {
    actor_perms
        .intersection(key_scopes)
        .filter(|permission| permission.as_str() != "*")
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scopes(values: &[&str]) -> BTreeSet<String> {
        values.iter().map(|value| (*value).to_owned()).collect()
    }

    #[test]
    fn intersection_is_sorted_never_contains_wildcard() {
        let actor = scopes(&["api_keys.read", "api_keys.manage", "billing.read"]);
        let key = scopes(&["api_keys.read", "billing.read", "notes.read"]);
        assert_eq!(
            intersect_permissions(&actor, &key)
                .into_iter()
                .collect::<Vec<_>>(),
            vec!["api_keys.read".to_owned(), "billing.read".to_owned()]
        );

        let actor_wildcard = scopes(&["*", "api_keys.read"]);
        let key = scopes(&["api_keys.read"]);
        assert_eq!(
            intersect_permissions(&actor_wildcard, &key)
                .into_iter()
                .collect::<Vec<_>>(),
            vec!["api_keys.read".to_owned()]
        );

        let actor = scopes(&["api_keys.read"]);
        let key_wildcard = scopes(&["*", "api_keys.read"]);
        assert_eq!(
            intersect_permissions(&actor, &key_wildcard)
                .into_iter()
                .collect::<Vec<_>>(),
            vec!["api_keys.read".to_owned()]
        );

        assert!(intersect_permissions(&scopes(&["*"]), &scopes(&["*"])).is_empty());
        assert!(intersect_permissions(&scopes(&["a.b"]), &scopes(&["c.d"])).is_empty());
        assert!(intersect_permissions(&BTreeSet::new(), &key).is_empty());
    }

    #[tokio::test]
    async fn static_resolver_insert_resolve_remove() {
        let account = AccountId::new();
        let other_account = AccountId::new();
        let user = UserId::new();
        let principal = ResolvedPrincipal {
            user_id: user,
            name: "Ada".to_owned(),
            email: "ada@example.test".to_owned(),
            email_verified_at: Some(IsoDateTime::now()),
            locale: LocaleContext::default(),
            account_id: account,
            account_kind: AccountKind::Organization,
            role: AccountRole::Owner,
            permissions: scopes(&["api_keys.read", "api_keys.manage"]),
            is_platform_admin: true,
        };
        let resolver = StaticPrincipalResolver::new().with_principal(principal.clone());
        assert_eq!(
            resolver.resolve_principal(user, account).await.unwrap(),
            Some(principal.clone())
        );
        assert_eq!(
            resolver
                .resolve_principal(user, other_account)
                .await
                .unwrap(),
            None
        );
        let rejected_duplicate = resolver.insert(principal.clone());
        assert_eq!(rejected_duplicate, Some(principal.clone()));
        assert_eq!(resolver.remove(user, account), Some(principal));
        assert_eq!(resolver.resolve_principal(user, account).await.unwrap(), None);
    }

    #[cfg(feature = "postgres")]
    #[test]
    fn postgres_resolver_defaults_guard_to_web() {
        let resolver = PostgresAccountPrincipalResolver::default();
        assert_eq!(resolver.permission_guard(), "web");
        let custom = PostgresAccountPrincipalResolver::new("api");
        assert_eq!(custom.permission_guard(), "api");
        let blank = PostgresAccountPrincipalResolver::new("   ");
        assert_eq!(blank.permission_guard(), "web");
    }
}
