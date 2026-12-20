//! Auth-specific product policy hooks.

use kit_core::ActorContext;

use crate::policies::{Decision, Policy};

/// Who may manage authentication sessions in this product.
///
/// Product code may narrow this rule here without modifying `kit-auth`.
pub struct ManageSessions;

impl Policy for ManageSessions {
    const ACTION: &'static str = "auth.sessions.manage";

    fn decide(actor: &ActorContext, owner_id: Option<&str>) -> Decision {
        if actor.has_permission("auth.manage") {
            return Decision::Allow;
        }
        if !actor.has_permission(Self::ACTION) {
            return Decision::Deny;
        }

        match owner_id {
            Some(owner) if actor.user_id.is_none_or(|id| id.to_string() != owner) => Decision::Deny,
            _ => Decision::Allow,
        }
    }
}
