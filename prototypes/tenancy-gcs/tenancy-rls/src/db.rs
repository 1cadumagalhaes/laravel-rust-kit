//! PostgreSQL helpers for tenant-scoped transactions and membership lookup.

use laravel::db;
use laravel::db::Transaction;
use uuid::Uuid;

/// Run `callback` inside a transaction on the default (`app`) connection with
/// the transaction-local PostgreSQL setting `app.current_account_id` bound as a
/// query parameter.
///
/// `set_config(key, value, true)` is used instead of `SET LOCAL` because
/// PostgreSQL does not accept bind parameters in `SET` statements: `$1` is a
/// syntax error. Passing `true` makes the setting local to the transaction, so
/// commit or rollback always clears it before the pooled connection is reused.
pub async fn with_tenant_tx<T>(
    account_id: Uuid,
    callback: impl AsyncFnOnce(&mut Transaction<'_>) -> laravel::Result<T>,
) -> laravel::Result<T> {
    let tenant = account_id.to_string();

    db::transaction(async move |tx| {
        db::query!(tx, "SELECT set_config('app.current_account_id', {tenant}, true)")
            .scalar::<String>()
            .await?;

        callback(tx).await
    })
    .await
}

/// Resolve a user's role in an account before any tenant GUC has been set.
///
/// `account_memberships` itself is protected by fail-closed tenant RLS, so a
/// direct unscoped `SELECT` as `app_user` returns zero rows. The migration
/// installs a narrow `SECURITY DEFINER` function, `app_account_role`, owned by
/// `migrator_admin` (which has `BYPASSRLS`), that returns only the role for an
/// exact `(user_id, account_id)` pair.
pub async fn membership_role(account_id: Uuid, user_id: Uuid) -> laravel::Result<Option<String>> {
    let role = db::query!(
        "SELECT COALESCE(app_account_role({user_id}, {account_id}), '') AS role"
    )
    .scalar::<String>()
    .await?;

    Ok(role.filter(|role| !role.is_empty()))
}
