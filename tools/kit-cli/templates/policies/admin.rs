//! Platform-administration product policy hooks.
//!
//! `kit-admin` keeps its own authorization guard; this hook exists so a product
//! can tighten the rule without patching the module.

use kit_core::ActorContext;

use crate::policies::{Decision, Policy};

/// Who may open the platform administration area in this product.
///
/// Platform administration is orthogonal to account membership: an account
/// owner's tenant permissions (`account.update`, `account.delete`, ...) never
/// grant it, so the check requires both the platform-admin flag and the
/// `admin.access` permission key.
pub struct AccessPlatformAdmin;

impl Policy for AccessPlatformAdmin {
    const ACTION: &'static str = "admin.access";

    fn decide(actor: &ActorContext, _owner_id: Option<&str>) -> Decision {
        if actor.is_platform_admin && actor.has_permission(Self::ACTION) {
            return Decision::Allow;
        }

        Decision::Deny
    }
}
