//! Notes-specific product policy hooks.

use kit_core::ActorContext;

use super::{Decision, Policy};

/// Who may create a note in this product.
///
/// The module only requires `notes.create`. This hook documents where a product adds its own
/// rule, such as "only the workspace owner may create notes".
pub struct CreateNote;

impl Policy for CreateNote {
    const ACTION: &'static str = "notes.create";

    fn decide(actor: &ActorContext, owner_id: Option<&str>) -> Decision {
        if !actor.has_permission(Self::ACTION) {
            return Decision::Deny;
        }

        match owner_id {
            // A product with owned notes narrows the module permission to the owner.
            Some(owner) if actor.id != owner && !actor.has_permission("notes.manage") => {
                Decision::Deny
            }
            _ => Decision::Allow,
        }
    }
}
