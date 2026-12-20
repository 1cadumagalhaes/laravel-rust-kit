//! Feature-flag product policy hooks.
//!
//! Product code may narrow this rule here without modifying `kit-flags`.

use kit_core::ActorContext;

use crate::policies::{Decision, Policy};

/// Who may create, update, and delete feature flags and experiments.
///
/// Reading a flag (`flags.read`) is deliberately not enough: changing a rollout
/// affects every actor in the account.
pub struct ManageFlags;

impl Policy for ManageFlags {
    const ACTION: &'static str = "flags.manage";

    fn decide(actor: &ActorContext, _owner_id: Option<&str>) -> Decision {
        if !actor.has_permission(Self::ACTION) {
            return Decision::Deny;
        }

        Decision::Allow
    }
}
