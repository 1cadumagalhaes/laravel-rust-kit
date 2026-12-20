//! Privacy product policy hooks.
//!
//! Product code may narrow this rule here without modifying `kit-privacy`.

use kit_core::ActorContext;

use crate::policies::{Decision, Policy};

/// Who may export or erase an account's personal data.
///
/// `kit-privacy` splits the work across two permission keys
/// (`privacy.export` and `privacy.delete`); this hook accepts either one, but
/// only inside the account the actor is currently acting in
/// (`ActorContext::active_account_id`). An export bundle crosses every module's
/// data, so a permission key held in one account must never reach another.
pub struct ManagePrivacy;

impl Policy for ManagePrivacy {
    const ACTION: &'static str = "privacy.manage";

    fn decide(actor: &ActorContext, owner_id: Option<&str>) -> Decision {
        if !actor.has_permission("privacy.export") && !actor.has_permission("privacy.delete") {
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
