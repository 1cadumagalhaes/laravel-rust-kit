//! Bookmarks-specific product policy hooks.

use kit_core::ActorContext;

use super::{Decision, Policy};

/// Who may create a bookmark in this product.
///
/// The module only requires `bookmarks.create`. A product that shares bookmarks between teams
/// narrows the rule here.
pub struct CreateBookmark;

impl Policy for CreateBookmark {
    const ACTION: &'static str = "bookmarks.create";

    fn decide(actor: &ActorContext, owner_id: Option<&str>) -> Decision {
        if !actor.has_permission(Self::ACTION) {
            return Decision::Deny;
        }

        match owner_id {
            Some(owner) if actor.id != owner && !actor.has_permission("bookmarks.manage") => {
                Decision::Deny
            }
            _ => Decision::Allow,
        }
    }
}
