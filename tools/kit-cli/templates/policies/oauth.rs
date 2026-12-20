//! OAuth / integration product policy hooks.
//!
//! Product code may narrow this rule here without modifying `kit-oauth`.

use kit_core::ActorContext;

use crate::policies::{Decision, Policy};

/// Who may connect, refresh, and revoke third-party OAuth connections for an
/// account.
///
/// A connection carries a stored refresh token, so the permission alone is not
/// enough: the connection must belong to the account the actor is currently
/// acting in (`ActorContext::active_account_id`).
pub struct ManageConnections;

impl Policy for ManageConnections {
    const ACTION: &'static str = "integrations.manage";

    fn decide(actor: &ActorContext, owner_id: Option<&str>) -> Decision {
        if !actor.has_permission(Self::ACTION) {
            return Decision::Deny;
        }

        match owner_id {
            Some(owner)
                if actor
                    .active_account_id
                    .is_none_or(|id| id.to_string() != owner) =>
            {
                Decision::Deny
            }
            _ => Decision::Allow,
        }
    }
}
