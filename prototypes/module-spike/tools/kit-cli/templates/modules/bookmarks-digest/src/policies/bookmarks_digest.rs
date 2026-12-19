//! Bookmarks Digest-specific product policy hooks.
//!
//! This module depends on `bookmarks`: the digest reads bookmarks owned by the
//! current account and never exposes them across tenants. This file is owned by
//! your application after generation; customize it freely.

use kit_core::ActorContext;

use super::{Decision, Policy};

/// Who may send a bookmarks digest in this product.
///
/// Authorization checks permission keys (`bookmarks_digest.send`,
/// `bookmarks_digest.manage`), never role labels.
pub struct SendBookmarksDigest;

impl Policy for SendBookmarksDigest {
    const ACTION: &'static str = "bookmarks_digest.send";

    fn decide(actor: &ActorContext, owner_id: Option<&str>) -> Decision {
        if !actor.has_permission(Self::ACTION) {
            return Decision::Deny;
        }

        match owner_id {
            Some(owner) if actor.id != owner && !actor.has_permission("bookmarks_digest.manage") => {
                Decision::Deny
            }
            _ => Decision::Allow,
        }
    }
}
