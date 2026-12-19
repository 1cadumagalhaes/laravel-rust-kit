//! Source-owned authorization policies.
//!
//! The kit modules ship coarse permission checks (`notes.view`, `notes.create`). A product
//! narrows them here, after the module's route has already matched: a policy reads the request
//! actor and returns `403` when the product's rule forbids the action. Keeping the hooks in the
//! application means the module crates never learn a product's ownership or tenancy model.

pub mod bookmarks;
pub mod notes;

use kit_core::ActorContext;

/// The decision a policy returns.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    /// The actor may perform the action.
    Allow,
    /// The actor may not perform the action.
    Deny,
}

/// A product-specific authorization hook.
pub trait Policy {
    /// The action, named as the module names it, such as `notes.create`.
    const ACTION: &'static str;

    /// Decide for `actor`, given the resource's owner, if the product has one.
    fn decide(actor: &ActorContext, owner_id: Option<&str>) -> Decision;
}

/// Turn a [`Decision`] into the module's `403`, for use inside a source-owned route or middleware.
///
/// # Errors
///
/// Returns a `403` error when the decision is [`Decision::Deny`].
pub fn enforce(decision: Decision) -> laravel::Result<()> {
    match decision {
        Decision::Allow => Ok(()),
        Decision::Deny => Err(laravel::abort(laravel::http::StatusCode::FORBIDDEN)),
    }
}
