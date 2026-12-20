//! Tenancy-specific product policy hooks.

use kit_core::ActorContext;

use crate::policies::{Decision, Policy};

/// Who may invite members into an account in this product.
///
/// Product code may narrow this rule here without modifying `kit-tenancy`.
pub struct InviteMember;

impl Policy for InviteMember {
    const ACTION: &'static str = "tenancy.members.invite";

    fn decide(actor: &ActorContext, owner_id: Option<&str>) -> Decision {
        if actor.has_permission("tenancy.manage") {
            return Decision::Allow;
        }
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
