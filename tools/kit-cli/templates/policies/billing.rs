//! Billing-specific product policy hooks.

use kit_core::ActorContext;

use crate::policies::{Decision, Policy};

/// Who may manage subscriptions, payment methods, and billing settings.
///
/// Product code may narrow this rule here without modifying `kit-billing`.
pub struct ManageBilling;

impl Policy for ManageBilling {
    const ACTION: &'static str = "billing.manage";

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

/// Who may start a billing checkout session in this product.
pub struct StartCheckout;

impl Policy for StartCheckout {
    const ACTION: &'static str = "billing.checkout";

    fn decide(actor: &ActorContext, owner_id: Option<&str>) -> Decision {
        if !actor.has_permission(Self::ACTION) && !actor.has_permission("billing.manage") {
            return Decision::Deny;
        }

        match owner_id {
            Some(owner)
                if !actor.has_permission("billing.manage")
                    && actor
                        .active_account_id
                        .is_none_or(|id| id.to_string() != owner) =>
            {
                Decision::Deny
            }
            _ => Decision::Allow,
        }
    }
}
