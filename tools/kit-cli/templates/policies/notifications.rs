//! Notification product policy hooks.
//!
//! Product code may narrow this rule here without modifying `kit-notifications`.

use kit_core::ActorContext;

use crate::policies::{Decision, Policy};

/// Who may manage notification channels and dispatch notifications to an
/// account's members.
///
/// The permission alone is not enough: notifications are fanned out to the
/// account the actor is currently acting in
/// (`ActorContext::active_account_id`).
pub struct ManageNotifications;

impl Policy for ManageNotifications {
    const ACTION: &'static str = "notifications.manage";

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
