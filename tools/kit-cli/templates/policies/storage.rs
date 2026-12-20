//! Storage product policy hooks.
//!
//! Product code may narrow this rule here without modifying `kit-storage`.

use kit_core::ActorContext;

use crate::policies::{Decision, Policy};

/// Who may write to and delete an account's stored objects.
///
/// `kit-storage` splits the work across two permission keys (`storage.write` and
/// `storage.delete`); this hook accepts either one, but only inside the account
/// the actor is currently acting in (`ActorContext::active_account_id`):
/// objects are tenant scoped, so a permission key held in one account must never
/// reach another account's blobs.
pub struct ManageStorage;

impl Policy for ManageStorage {
    const ACTION: &'static str = "storage.manage";

    fn decide(actor: &ActorContext, owner_id: Option<&str>) -> Decision {
        if !actor.has_permission("storage.write") && !actor.has_permission("storage.delete") {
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
