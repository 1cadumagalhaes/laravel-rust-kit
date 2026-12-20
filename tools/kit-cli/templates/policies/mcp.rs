//! MCP product policy hooks.
//!
//! Model Context Protocol requests arrive over the `kit-api` bearer-key surface,
//! so `kit-mcp` authorizes them with the API-key permission keys rather than a
//! separate MCP grant.
//!
//! Product code may narrow this rule here without modifying `kit-mcp`.

use kit_core::ActorContext;

use crate::policies::{Decision, Policy};

/// Who may invoke MCP tools and read MCP resources in this product.
///
/// Either `api_keys.read` or `api_keys.manage` grants the MCP surface, but the
/// caller must be acting in the account that owns the key
/// (`ActorContext::active_account_id`): a key issued for one account never
/// reaches another account's MCP surface.
pub struct InvokeMcp;

impl Policy for InvokeMcp {
    const ACTION: &'static str = "mcp.use";

    fn decide(actor: &ActorContext, owner_id: Option<&str>) -> Decision {
        if !actor.has_permission("api_keys.read") && !actor.has_permission("api_keys.manage") {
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
