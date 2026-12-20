//! API-key product policy hooks.
//!
//! `kit-api` already requires `api_keys.manage` on its own routes. A product
//! narrows that rule here, so a permission key held through one account never
//! reaches another account's keys.
//!
//! Product code may narrow this rule here without modifying `kit-api`.

use kit_core::ActorContext;

use crate::policies::{Decision, Policy};

/// Who may create, list, and revoke API keys in this product.
///
/// The permission alone is not enough: the key must belong to the account the
/// actor is currently acting in (`ActorContext::active_account_id`).
pub struct ManageApiKeys;

impl Policy for ManageApiKeys {
    const ACTION: &'static str = "api_keys.manage";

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
