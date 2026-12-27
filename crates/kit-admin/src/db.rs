//! Platform-admin transactions and the `app.platform_admin` GUC.
//!
//! The read helpers created by `2026_12_20_000071_create_admin_read_helpers`
//! raise SQLSTATE `42501` unless `app.platform_admin` is `'true'`, so
//! [`with_platform_admin_tx`] is the only supported way to read across tenant
//! row level security boundaries. It refuses to elevate inside an existing
//! tenant transaction: a platform-admin read must never inherit a tenant
//! scope.

use kit_core::tenancy::{RLS_ACCOUNT_GUC, ActorContext};
use laravel::db;

use crate::error::AdminError;

/// The transaction-local PostgreSQL setting the admin read helpers check.
pub const PLATFORM_ADMIN_GUC: &str = "app.platform_admin";

/// The companion setting module-owned row level security policies check.
///
/// Modules that cannot call the admin read helpers (such as `kit-billing`
/// public checkout leads) gate their own policies on this name, so an elevated
/// admin transaction sets both settings.
pub const IS_PLATFORM_ADMIN_GUC: &str = "app.is_platform_admin";

/// Run `callback` in a transaction scoped to platform administration.
///
/// The transaction sets `app.platform_admin = 'true'` and its companion
/// `app.is_platform_admin = 'true'` with `set_config(..., true)`, so both
/// disappear when the transaction ends. The settings are applied only after
/// confirming the transaction carries no `app.current_account_id`; a nested
/// elevation attempt fails closed.
///
/// # Errors
///
/// - [`AdminError::Unauthenticated`] when the actor has no identity.
/// - [`AdminError::Forbidden`] when the actor is not a platform administrator.
/// - [`AdminError::Database`] when the tenant scope cannot be inspected, when
///   the transaction already belongs to a tenant, or when the setting cannot
///   be verified.
/// - Whatever `callback` returns.
pub async fn with_platform_admin_tx<T>(
    actor: &ActorContext,
    callback: impl AsyncFnOnce(&mut db::Transaction<'_>) -> Result<T, AdminError>,
) -> Result<T, AdminError> {
    if !actor.is_authenticated() {
        return Err(AdminError::Unauthenticated);
    }
    if !actor.is_platform_admin {
        return Err(AdminError::Forbidden(
            "platform administrator access is required".to_owned(),
        ));
    }

    db::transaction(async |tx| {
        elevate(tx, callback).await.map_err(laravel::Error::from)
    })
    .await
    .map_err(|error| recover(&error))
}

async fn elevate<T>(
    tx: &mut db::Transaction<'_>,
    callback: impl AsyncFnOnce(&mut db::Transaction<'_>) -> Result<T, AdminError>,
) -> Result<T, AdminError> {
    let tenant_scope = db::query!(
        tx,
        "SELECT COALESCE(NULLIF(current_setting('app.current_account_id', true), ''), '')"
    )
    .scalar::<String>()
    .await
    .map_err(|error| AdminError::from_db_error(&error))?
    .unwrap_or_default();

    if !tenant_scope.is_empty() {
        // Checked before any `set_config`, so the enclosing tenant scope is
        // never widened by an admin transaction.
        return Err(AdminError::Database(
            "cannot elevate to platform admin inside a tenant transaction".to_owned(),
        ));
    }

    let applied = db::query!(
        tx,
        "SELECT set_config('app.platform_admin', 'true', true)"
    )
    .scalar::<String>()
    .await
    .map_err(|error| AdminError::from_db_error(&error))?;

    // Module-owned policies that don't call the admin read helpers check this
    // companion name instead, so it is set and verified in the same
    // transaction rather than left to each caller.
    let companion_applied = db::query!(
        tx,
        "SELECT set_config('app.is_platform_admin', 'true', true)"
    )
    .scalar::<String>()
    .await
    .map_err(|error| AdminError::from_db_error(&error))?;

    if applied.as_deref() != Some("true") || companion_applied.as_deref() != Some("true") {
        return Err(AdminError::Database(
            "the platform admin scope could not be verified".to_owned(),
        ));
    }

    callback(tx).await
}

/// Recover the original [`AdminError`] the transaction carried.
fn recover(error: &laravel::Error) -> AdminError {
    error
        .downcast_ref::<AdminError>()
        .cloned()
        .unwrap_or_else(|| AdminError::Database(error.to_string()))
}

/// Whether the current transaction carries the platform-admin scope.
///
/// # Errors
///
/// Returns [`AdminError::Database`] when the setting cannot be read.
pub async fn platform_admin_guc_is_set(
    tx: &mut db::Transaction<'_>,
) -> Result<bool, AdminError> {
    let value = db::query!(
        tx,
        "SELECT COALESCE(current_setting('app.platform_admin', true), '')"
    )
    .scalar::<String>()
    .await
    .map_err(|error| AdminError::from_db_error(&error))?
    .unwrap_or_default();
    Ok(value == "true")
}

/// The tenant GUC name the admin elevation guard inspects.
#[must_use]
pub const fn tenant_scope_guc() -> &'static str {
    RLS_ACCOUNT_GUC
}

#[cfg(test)]
mod tests {
    use kit_core::tenancy::UserId;

    use super::*;

    #[tokio::test]
    async fn anonymous_and_tenant_actors_fail_before_touching_the_database() {
        let anonymous = with_platform_admin_tx(&ActorContext::anonymous(), async |_tx| Ok(1)).await;
        assert_eq!(anonymous, Err(AdminError::Unauthenticated));

        let member = ActorContext::authenticated(UserId::new(), "Ada", "ada@example.test");
        let forbidden = with_platform_admin_tx(&member, async |_tx| Ok(1)).await;
        assert!(matches!(forbidden, Err(AdminError::Forbidden(_))));
    }

    #[test]
    fn platform_admin_guc_is_the_tenancy_guc_companion() {
        assert_eq!(PLATFORM_ADMIN_GUC, "app.platform_admin");
        assert_eq!(IS_PLATFORM_ADMIN_GUC, "app.is_platform_admin");
        assert_ne!(PLATFORM_ADMIN_GUC, IS_PLATFORM_ADMIN_GUC);
        assert_eq!(tenant_scope_guc(), "app.current_account_id");
        assert_ne!(PLATFORM_ADMIN_GUC, tenant_scope_guc());
    }
}
