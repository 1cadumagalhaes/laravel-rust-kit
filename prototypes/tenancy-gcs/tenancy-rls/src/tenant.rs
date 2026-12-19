//! Typed tenant context carried in `laravel::context` and request extensions.
//!
//! `account_id` is also added as a plain string key so log lines and queued jobs
//! can read it without depending on this crate's types.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// The trusted authenticated identity produced by the authentication layer.
///
/// Tenant middleware reads this request extension; it never derives the user
/// from an `x-account-id` or similar client-supplied header.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuthenticatedUser {
    pub user_id: Uuid,
}

/// The resolved active tenant for the current request or job.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TenantContext {
    pub account_id: Uuid,
    pub user_id: Uuid,
    pub role: String,
}

/// Read the typed tenant context attached by the middleware.
pub fn current_tenant() -> Option<TenantContext> {
    laravel::context::get("tenant")
}

/// Read the string `account_id` context key used for logs and propagated jobs.
pub fn current_account_id() -> Option<String> {
    laravel::context::get("account_id")
}
