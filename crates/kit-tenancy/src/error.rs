//! Domain errors for tenancy operations.

use kit_core::tenancy::{AccountId, AccountMode, UserId};

/// Errors returned by tenancy service operations.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum TenancyServiceError {
    /// Organizations are not allowed under the configured account mode.
    #[error("organizations are not allowed in {mode:?} account mode")]
    OrganizationsNotAllowed {
        /// The configured account mode that rejected the operation.
        mode: AccountMode,
    },
    /// Invitations are not allowed under the configured account mode.
    #[error("invitations are not allowed in {mode:?} account mode")]
    InvitationsNotAllowed {
        /// The configured account mode that rejected the operation.
        mode: AccountMode,
    },
    /// Invitations can only target organization accounts.
    #[error("invitations require an organization account")]
    InvitationsRequireOrganization,
    /// Personal accounts cannot be deleted.
    #[error("personal accounts cannot be deleted")]
    CannotDeletePersonalAccount,
    /// The user is not a member of the account.
    #[error("user {user_id} is not a member of account {account_id}")]
    NotAMember {
        /// The account the user does not belong to.
        account_id: AccountId,
        /// The user that is not a member.
        user_id: UserId,
    },
    /// The actor lacks the required permission.
    #[error("missing permission `{permission}`")]
    PermissionDenied {
        /// The permission that was required.
        permission: String,
    },
    /// The actor tried to assign a role with permissions they do not hold.
    #[error("cannot assign role `{role}` because it grants permissions the actor does not hold")]
    PrivilegeEscalation {
        /// The role that would escalate privileges.
        role: String,
    },
    /// The account would lose its last owner.
    #[error("the account must retain at least one owner")]
    LastOwnerProtected,
    /// A role slug is malformed.
    #[error("invalid role slug `{0}`")]
    InvalidRoleSlug(String),
    /// A role slug is not present in the configured catalog or account.
    #[error("unknown role `{0}`")]
    UnknownRole(String),
    /// An account slug is malformed.
    #[error("invalid account slug `{0}`")]
    InvalidAccountSlug(String),
    /// Caller input is otherwise invalid.
    #[error("invalid input: {0}")]
    InvalidInput(String),
    /// The invitation is invalid, expired, or already accepted.
    #[error("the invitation is invalid, expired, or already accepted")]
    InvitationInvalid,
    /// The invitation email does not match the accepting user.
    #[error("the invitation email does not match the accepting user")]
    InvitationEmailMismatch,
    /// The target user does not exist.
    #[error("the user does not exist")]
    UserNotFound,
    /// The target account does not exist.
    #[error("the account does not exist")]
    AccountNotFound,
    /// The user is already a member of the account.
    #[error("the user is already a member of the account")]
    AlreadyMember,
    /// Outbound invitation mail failed.
    #[error("mail delivery failed: {0}")]
    Mail(String),
    /// The RBAC backend rejected the operation.
    #[error("rbac error: {0}")]
    Rbac(String),
    /// The database backend failed.
    #[error("database error: {0}")]
    Database(String),
}

impl From<laravel::Error> for TenancyServiceError {
    fn from(error: laravel::Error) -> Self {
        // A transaction callback can abort by returning a `TenancyServiceError` converted into a
        // `laravel::Error` (for example, to force a rollback); restore the original variant.
        if let Some(tenancy) = error.downcast_ref::<Self>() {
            return tenancy.clone();
        }
        Self::Database(error.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn laravel_error_round_trip_preserves_tenancy_variant() {
        let original = TenancyServiceError::NotAMember {
            account_id: AccountId::default(),
            user_id: UserId::default(),
        };
        let wrapped: laravel::Error = original.clone().into();
        assert_eq!(TenancyServiceError::from(wrapped), original);
    }

    #[test]
    fn foreign_laravel_error_maps_to_database_variant() {
        let wrapped = laravel::Error::msg("connection refused");
        let mapped = TenancyServiceError::from(wrapped);
        assert!(matches!(mapped, TenancyServiceError::Database(message) if message.contains("connection refused")));
    }

    #[test]
    fn error_messages_render_domain_context() {
        assert_eq!(
            TenancyServiceError::LastOwnerProtected.to_string(),
            "the account must retain at least one owner"
        );
        assert_eq!(
            TenancyServiceError::PermissionDenied {
                permission: "account.delete".to_owned(),
            }
            .to_string(),
            "missing permission `account.delete`"
        );
        assert_eq!(
            TenancyServiceError::OrganizationsNotAllowed {
                mode: AccountMode::PersonalOnly,
            }
            .to_string(),
            "organizations are not allowed in PersonalOnly account mode"
        );
    }
}
