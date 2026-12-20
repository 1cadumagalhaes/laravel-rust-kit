//! PostgreSQL helpers for membership lookups and invitation tokens.

use std::fmt;
use std::str::FromStr;

use kit_core::tenancy::{AccountId, AccountRole, UserId};
use laravel::db;
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::error::TenancyServiceError;

pub use kit_core::tenancy::with_tenant_tx;

/// Resolve a user's role in an account before any tenant GUC has been set.
///
/// `account_memberships` is protected by fail-closed tenant RLS, so a direct
/// unscoped `SELECT` as `app_user` returns zero rows. The migration installs a
/// narrow `SECURITY DEFINER` function, `app_account_role`, owned by
/// `migrator_admin` (which has `BYPASSRLS`), that returns only the role for an
/// exact `(user_id, account_id)` pair.
///
/// # Errors
///
/// Returns a Laravel error when the query fails or the stored role string is
/// not a valid [`AccountRole`].
pub async fn membership_role(
    account_id: AccountId,
    user_id: UserId,
) -> laravel::Result<Option<AccountRole>> {
    let user = user_id.as_uuid();
    let account = account_id.as_uuid();
    let role = db::query!(
        "SELECT COALESCE(app_account_role({user}, {account}), '') AS role"
    )
    .scalar::<String>()
    .await?
    .unwrap_or_default();

    if role.is_empty() {
        return Ok(None);
    }

    AccountRole::from_str(&role)
        .map(Some)
        .map_err(|error| laravel::Error::msg(format!("invalid membership role `{role}`: {error}")))
}

/// List every account a user belongs to, with their role in each account.
///
/// Uses the `app_user_memberships` `SECURITY DEFINER` function so membership
/// resolution works before a tenant GUC is bound.
///
/// # Errors
///
/// Returns a Laravel error when the query fails or a stored role string is not
/// a valid [`AccountRole`].
pub async fn user_memberships(user_id: UserId) -> laravel::Result<Vec<(AccountId, AccountRole)>> {
    #[derive(db::FromRow)]
    struct MembershipRow {
        account_id: Uuid,
        role: String,
    }

    let user = user_id.as_uuid();
    let rows = db::query!("SELECT account_id, role FROM app_user_memberships({user})")
        .select_as::<MembershipRow>()
        .await?;

    rows.into_iter()
        .map(|row| {
            let role = AccountRole::from_str(&row.role).map_err(|error| {
                laravel::Error::msg(format!(
                    "invalid membership role `{}`: {error}",
                    row.role
                ))
            })?;
            Ok((AccountId::from_uuid(row.account_id), role))
        })
        .collect()
}

/// A raw invitation token that has not yet been hashed.
///
/// Its `Debug` output is redacted so the token cannot leak through logs.
#[derive(Clone, PartialEq, Eq)]
pub struct SecretInvitationToken(String);

impl SecretInvitationToken {
    /// Wrap a raw invitation token string.
    #[must_use]
    pub fn new(secret: impl Into<String>) -> Self {
        Self(secret.into())
    }

    /// Borrow the raw token for hashing or URL construction.
    #[must_use]
    pub fn expose_secret(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for SecretInvitationToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("SecretInvitationToken")
            .field(&"[redacted]")
            .finish()
    }
}

/// Generate a fresh invitation token and its storage hash.
///
/// The raw token is 32 random bytes rendered as 64 lowercase hexadecimal
/// characters; the hash is the lowercase SHA-256 hex digest stored in
/// `account_invitations.token_hash`.
///
/// # Errors
///
/// Returns [`TenancyServiceError::InvalidInput`] when the operating system
/// randomness source fails.
pub fn generate_invitation_token(
) -> Result<(SecretInvitationToken, String), TenancyServiceError> {
    let mut bytes = [0_u8; 32];
    getrandom::fill(&mut bytes).map_err(|error| {
        TenancyServiceError::InvalidInput(format!(
            "failed to gather invitation token entropy: {error}"
        ))
    })?;
    let raw = hex::encode(bytes);
    let hash = hash_invitation_token(&raw);
    Ok((SecretInvitationToken::new(raw), hash))
}

/// Hash a raw invitation token with SHA-256, returning lowercase hex.
#[must_use]
pub fn hash_invitation_token(raw: &str) -> String {
    let digest = Sha256::digest(raw.as_bytes());
    hex::encode(digest)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secret_invitation_token_debug_is_redacted() {
        let token = SecretInvitationToken::new("super-secret-token");
        let debug = format!("{token:?}");
        assert_eq!(debug, "SecretInvitationToken(\"[redacted]\")");
        assert!(!debug.contains("super-secret-token"));
        assert_eq!(token.expose_secret(), "super-secret-token");
        assert_eq!(token.clone(), token);
    }

    #[test]
    fn generated_invitation_tokens_are_hex_and_hash_matches() {
        let (token, hash) = generate_invitation_token().expect("token generation");
        let raw = token.expose_secret();
        assert_eq!(raw.len(), 64);
        assert!(raw.bytes().all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte)));
        assert_eq!(hash.len(), 64);
        assert!(
            hash.bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
        );
        assert_eq!(hash, hash_invitation_token(raw));
        assert!(!format!("{token:?}").contains(raw));

        let (second, second_hash) = generate_invitation_token().expect("token generation");
        assert_ne!(token, second);
        assert_ne!(hash, second_hash);
    }

    #[test]
    fn hash_matches_known_sha256_vector() {
        assert_eq!(
            hash_invitation_token("abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }
}
