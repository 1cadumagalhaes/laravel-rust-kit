//! Object-path rules and tenant scoping.
//!
//! The rules are the ones `laravel-rust 0.4.0` applies in `laravel_http::storage::disk::normalize`,
//! so a path accepted by this crate is accepted by `laravel::storage` and vice versa. The
//! difference is ownership: Laravel's `InvalidPath` can't be constructed outside the framework,
//! so violations surface as [`GcsError::InvalidPath`](crate::GcsError::InvalidPath) with the same
//! message.

use crate::error::{GcsError, Result};

/// The root every tenant's objects live under.
pub const TENANT_ROOT: &str = "tenants";

/// The file-name prefix Laravel reserves for its own atomic writes.
pub const TEMPORARY_PREFIX: &str = ".laravel-storage-";

/// Rejects an account id that can't be one path segment.
///
/// # Errors
///
/// Fails when the id is empty, `.` or `..`, or contains a separator, a backslash, or a control
/// character — any of which could move an object outside `tenants/{account_id}/`.
pub fn validate_account_id(account_id: &str) -> Result<()> {
    if account_id.is_empty() {
        return Err(GcsError::invalid_path(account_id, "an account id is required"));
    }
    if account_id == "." || account_id == ".." {
        return Err(GcsError::invalid_path(account_id, "the account id can't be a relative segment"));
    }
    if account_id.contains('/') || account_id.contains('\\') {
        return Err(GcsError::invalid_path(
            account_id,
            "the account id must be a single path segment",
        ));
    }
    if account_id.chars().any(char::is_control) {
        return Err(GcsError::invalid_path(
            account_id,
            "the account id must not contain control characters",
        ));
    }
    Ok(())
}

/// Normalizes an object path, rejecting the shapes `laravel::storage` rejects.
///
/// Empty segments and `.` segments collapse, so `a//b/./c` becomes `a/b/c`.
///
/// # Errors
///
/// Fails for absolute paths, backslashes, control characters (including NUL), `..` segments,
/// Laravel's reserved `.laravel-storage-` prefix, and — unless `allow_empty` — an empty result.
pub fn normalize_object_path(path: &str, allow_empty: bool) -> Result<String> {
    if path.starts_with('/') || path.contains('\\') || path.chars().any(char::is_control) {
        return Err(GcsError::invalid_path(
            path,
            "storage paths must be relative and contain no control characters or backslashes",
        ));
    }

    let mut parts = Vec::new();
    for part in path.split('/') {
        if part.starts_with(TEMPORARY_PREFIX) {
            return Err(GcsError::invalid_path(
                path,
                format!("the `{TEMPORARY_PREFIX}` prefix is reserved for unpublished writes"),
            ));
        }
        match part {
            "" | "." => {}
            ".." => return Err(GcsError::invalid_path(path, "parent traversal is forbidden")),
            _ => parts.push(part),
        }
    }

    if parts.is_empty() && !allow_empty {
        return Err(GcsError::invalid_path(path, "an object path is required"));
    }

    Ok(parts.join("/"))
}

/// The key prefix a tenant owns, with a trailing slash.
pub fn tenant_prefix(account_id: &str) -> String {
    format!("{TENANT_ROOT}/{account_id}/")
}

/// Turns a tenant-relative path into a bucket key under `tenants/{account_id}/`.
///
/// # Errors
///
/// Fails when the account id is not one path segment, or the path is invalid.
pub fn tenant_key(account_id: &str, path: &str) -> Result<String> {
    validate_account_id(account_id)?;
    let normalized = normalize_object_path(path, false)?;
    Ok(format!("{}{normalized}", tenant_prefix(account_id)))
}

/// Percent-encodes one component per RFC 3986, leaving `/` alone when `keep_slash` is set.
///
/// Unreserved characters (`A-Z a-z 0-9 - . _ ~`) pass through; everything else, including
/// spaces, `+`, and every non-ASCII byte of a UTF-8 sequence, becomes uppercase `%XX`.
pub fn percent_encode(value: &str, keep_slash: bool) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.as_bytes() {
        let plain = byte.is_ascii_alphanumeric()
            || matches!(byte, b'-' | b'.' | b'_' | b'~')
            || (keep_slash && *byte == b'/');
        if plain {
            out.push(char::from(*byte));
        } else {
            out.push('%');
            out.push_str(&format!("{byte:02X}"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_parent_traversal() {
        let error = normalize_object_path("../secrets.txt", false).unwrap_err();
        assert_eq!(error.reason(), Some("parent traversal is forbidden"));
    }

    #[test]
    fn rejects_embedded_traversal() {
        assert!(normalize_object_path("a/../../b", false).is_err());
        assert!(normalize_object_path("a/..", false).is_err());
    }

    #[test]
    fn rejects_absolute_and_backslash_and_nul() {
        assert!(normalize_object_path("/etc/passwd", false).is_err());
        assert!(normalize_object_path("a\\b", false).is_err());
        assert!(normalize_object_path("a\0b", false).is_err());
    }

    #[test]
    fn collapses_empty_and_dot_segments() {
        assert_eq!(normalize_object_path("a//b/./c", false).unwrap(), "a/b/c");
        assert_eq!(normalize_object_path("a/b/", false).unwrap(), "a/b");
    }

    #[test]
    fn empty_path_is_rejected_unless_allowed() {
        assert!(normalize_object_path("", false).is_err());
        assert_eq!(normalize_object_path("", true).unwrap(), "");
        assert_eq!(normalize_object_path(".", true).unwrap(), "");
    }

    #[test]
    fn account_ids_stay_one_segment() {
        assert!(validate_account_id("").is_err());
        assert!(validate_account_id("..").is_err());
        assert!(validate_account_id("a/b").is_err());
        assert!(validate_account_id("a\nb").is_err());
        assert!(validate_account_id("0192f0c4-7d1a-7c3e-9f1b-2b2d7a1e5c44").is_ok());
    }

    #[test]
    fn tenant_keys_are_prefixed() {
        assert_eq!(
            tenant_key("acme", "avatars/bob.png").unwrap(),
            "tenants/acme/avatars/bob.png"
        );
    }

    #[test]
    fn percent_encoding_preserves_slash_and_escapes_utf8() {
        assert_eq!(percent_encode("a b/c", true), "a%20b/c");
        assert_eq!(percent_encode("a b/c", false), "a%20b%2Fc");
        assert_eq!(percent_encode("café", false), "caf%C3%A9");
        assert_eq!(percent_encode("a+b&c=d*e", false), "a%2Bb%26c%3Dd%2Ae");
        assert_eq!(percent_encode("-._~", false), "-._~");
    }
}
