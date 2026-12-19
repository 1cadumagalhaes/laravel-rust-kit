//! Tenant-prefixed cache keys on top of `laravel::cache`.

use std::time::Duration;

use serde::{Serialize, de::DeserializeOwned};
use uuid::Uuid;

/// Build the tenant-scoped cache key `acct:{account_id}:{key}`.
pub fn tenant_cache_key(account_id: Uuid, key: &str) -> String {
    format!("acct:{account_id}:{key}")
}

/// Read a value for `account_id` from the default cache store.
pub async fn tenant_cache_get<T: DeserializeOwned>(
    account_id: Uuid,
    key: &str,
) -> laravel::Result<Option<T>> {
    laravel::cache::get(&tenant_cache_key(account_id, key)).await
}

/// Write a value for `account_id` to the default cache store.
pub async fn tenant_cache_put(
    account_id: Uuid,
    key: &str,
    value: impl Serialize,
    ttl: Duration,
) -> laravel::Result<()> {
    laravel::cache::put(&tenant_cache_key(account_id, key), value, ttl).await
}

/// Forget a tenant-scoped cache key.
pub async fn tenant_cache_forget(account_id: Uuid, key: &str) -> laravel::Result<bool> {
    laravel::cache::forget(&tenant_cache_key(account_id, key)).await
}
