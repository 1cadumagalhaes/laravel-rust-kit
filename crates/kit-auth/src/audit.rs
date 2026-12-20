//! Audit event construction and dispatch helpers for auth flows.
//!
//! Handlers and services should prefer [`dispatch_audit`] with an injected
//! [`AuditRegistry`] so failures are explicit. [`dispatch_audit_from_app`] is a
//! convenience wrapper that resolves the registry from the active Laravel
//! application context without panicking when no context is active.

use kit_core::{AccountId, AuditError, AuditEvent, AuditRegistry, UserId};

/// Build an [`AuditEvent`] for an auth action with optional actor, account, and
/// target metadata.
#[must_use]
pub fn build_audit_event(
    action: &str,
    actor_id: Option<UserId>,
    account_id: Option<AccountId>,
    target_type: Option<&str>,
    target_id: Option<&str>,
    metadata: serde_json::Value,
) -> AuditEvent {
    let mut event = AuditEvent::new(action, metadata);
    event.actor_id = actor_id;
    event.account_id = account_id;
    event.target_type = target_type.map(str::to_owned);
    event.target_id = target_id.map(str::to_owned);
    event
}

/// Build and dispatch an audit event through an explicit registry.
///
/// # Errors
///
/// Returns [`AuditError`] when the first registered hook fails.
pub async fn dispatch_audit(
    registry: &AuditRegistry,
    action: &str,
    actor_id: Option<UserId>,
    account_id: Option<AccountId>,
    target_type: Option<&str>,
    target_id: Option<&str>,
    metadata: serde_json::Value,
) -> Result<(), AuditError> {
    let event = build_audit_event(
        action,
        actor_id,
        account_id,
        target_type,
        target_id,
        metadata,
    );
    registry.dispatch(&event).await
}

/// Resolve the [`AuditRegistry`] from the active application context and
/// dispatch an audit event.
///
/// Unlike `laravel::resolve`, this never panics: when no application context is
/// active or the registry is not bound, it returns
/// [`AuditError::HookFailed`] with hook `"audit-registry"`.
///
/// # Errors
///
/// Returns [`AuditError`] when the registry cannot be resolved or a hook fails.
pub async fn dispatch_audit_from_app(
    action: &str,
    actor_id: Option<UserId>,
    account_id: Option<AccountId>,
    target_type: Option<&str>,
    target_id: Option<&str>,
    metadata: serde_json::Value,
) -> Result<(), AuditError> {
    if laravel::context::Context::current().is_none() {
        return Err(AuditError::HookFailed {
            hook: "audit-registry".to_owned(),
            message: "no active application context".to_owned(),
        });
    }
    let registry = laravel::resolve::<AuditRegistry>()
        .await
        .map_err(|error| AuditError::HookFailed {
            hook: "audit-registry".to_owned(),
            message: error.to_string(),
        })?;
    dispatch_audit(
        &registry,
        action,
        actor_id,
        account_id,
        target_type,
        target_id,
        metadata,
    )
    .await
}
