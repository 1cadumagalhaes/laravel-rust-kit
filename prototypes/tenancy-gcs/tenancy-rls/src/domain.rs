//! Unified Account domain model and operations backed by UUIDv7 ids.

use laravel::db;
use laravel::model::model;
use laravel::str::Uuid;
use serde::{Deserialize, Serialize};

use crate::db::with_tenant_tx;

/// The three account modes supported by the same schema.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AccountMode {
    /// Every user gets one personal account. Organizations and invitations are rejected.
    PersonalOnly,
    /// Signup skips the personal account; users create organizations and invite members.
    OrganizationsOnly,
    /// Personal account on signup plus any number of organizations.
    Both,
}

impl AccountMode {
    /// Whether an explicit personal account is created during signup.
    pub const fn creates_personal_account(self) -> bool {
        matches!(self, Self::PersonalOnly | Self::Both)
    }

    /// Whether organization creation is allowed.
    pub const fn allows_organizations(self) -> bool {
        !matches!(self, Self::PersonalOnly)
    }

    /// Whether invitations may be created or accepted.
    pub const fn allows_invitations(self) -> bool {
        !matches!(self, Self::PersonalOnly)
    }
}

/// Account kinds enforced by the `accounts.kind` CHECK constraint.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AccountKind {
    Personal,
    Organization,
}

impl AccountKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Personal => "personal",
            Self::Organization => "organization",
        }
    }
}

/// Domain-level rejections that are expected business outcomes, distinct from
/// database or connection failures.
#[derive(Debug, Clone, thiserror::Error, PartialEq, Eq)]
pub enum DomainError {
    #[error("organizations are not allowed in {mode:?} account mode")]
    OrganizationsNotAllowed { mode: AccountMode },

    #[error("invitations are not allowed in {mode:?} account mode")]
    InvitationsNotAllowed { mode: AccountMode },

    #[error("the actor is not an owner or admin of the account")]
    Forbidden,

    #[error("the invitation is invalid, expired, or already accepted")]
    InvitationInvalid,

    #[error("the invitation email does not match the accepting user")]
    InvitationEmailMismatch,

    #[error("the user does not exist")]
    UserNotFound,

    #[error("the user is already a member of the account")]
    AlreadyMember,

    #[error("database error: {0}")]
    Database(String),
}

impl From<laravel::Error> for DomainError {
    fn from(error: laravel::Error) -> Self {
        // A transaction callback can abort by returning a `DomainError` converted into a
        // `laravel::Error` (for example, to force a rollback); restore the original variant.
        if let Some(domain) = error.downcast_ref::<Self>() {
            return domain.clone();
        }
        Self::Database(error.to_string())
    }
}

/// Result of signup under one of the three [`AccountMode`] values.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignupOutcome {
    pub user_id: Uuid,
    pub personal_account_id: Option<Uuid>,
    pub personal_membership_id: Option<Uuid>,
}

/// A project row selected with the columns tenant tests care about.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, db::FromRow)]
pub struct ProjectSnapshot {
    pub id: Uuid,
    pub account_id: Uuid,
    pub name: String,
}

/// A real `#[model]` mapped to `projects`, used to prove model queries join
/// an active `db::transaction` on the default connection.
#[model(table = "projects")]
pub struct Project {
    pub id: Uuid,
    pub account_id: Uuid,
    pub name: String,
    pub created_at: laravel::time::Timestamp,
}

#[derive(Debug, db::FromRow)]
struct InvitationRow {
    id: Uuid,
    email: String,
    role: String,
}

/// Create a user, optionally creating their personal account and owner membership.
///
/// The personal account has a partial unique index (`kind = 'personal'`), so a
/// second personal account for the same user is rejected by PostgreSQL.
pub async fn signup(
    mode: AccountMode,
    email: &str,
    name: &str,
) -> laravel::Result<SignupOutcome> {
    let user_id = Uuid::now_v7();
    let email = email.trim().to_lowercase();
    let display_name = name.trim().to_owned();

    if mode.creates_personal_account() {
        let account_id = Uuid::now_v7();
        let membership_id = Uuid::now_v7();
        let personal_name = format!("{display_name}'s personal account");
        let slug = format!("personal-{user_id}");

        with_tenant_tx(account_id, async move |tx| {
            db::query!(
                tx,
                "INSERT INTO users (id, email, name) VALUES ({user_id}, {email}, {display_name})"
            )
            .insert()
            .await?;

            db::query!(
                tx,
                "INSERT INTO accounts (id, kind, name, slug, owner_user_id)
                 VALUES ({account_id}, 'personal', {personal_name}, {slug}, {user_id})"
            )
            .insert()
            .await?;

            db::query!(
                tx,
                "INSERT INTO account_memberships (id, account_id, user_id, role)
                 VALUES ({membership_id}, {account_id}, {user_id}, 'owner')"
            )
            .insert()
            .await?;

            Ok(())
        })
        .await?;

        Ok(SignupOutcome {
            user_id,
            personal_account_id: Some(account_id),
            personal_membership_id: Some(membership_id),
        })
    } else {
        db::transaction(async move |tx| {
            db::query!(
                tx,
                "INSERT INTO users (id, email, name) VALUES ({user_id}, {email}, {display_name})"
            )
            .insert()
            .await?;

            Ok(())
        })
        .await?;

        Ok(SignupOutcome {
            user_id,
            personal_account_id: None,
            personal_membership_id: None,
        })
    }
}

/// Create an organization account owned by `owner_user_id`.
///
/// In `PersonalOnly` mode the operation is rejected before SQL runs. In the
/// other modes the account and its owner membership are inserted inside a
/// tenant transaction scoped to the new account id.
pub async fn create_organization(
    mode: AccountMode,
    owner_user_id: Uuid,
    name: &str,
    slug: &str,
) -> Result<Uuid, DomainError> {
    if !mode.allows_organizations() {
        return Err(DomainError::OrganizationsNotAllowed { mode });
    }

    let account_id = Uuid::now_v7();
    let membership_id = Uuid::now_v7();
    let name = name.trim().to_owned();
    let slug = slug.trim().to_lowercase();

    with_tenant_tx(account_id, async move |tx| {
        db::query!(
            tx,
            "INSERT INTO accounts (id, kind, name, slug, owner_user_id)
             VALUES ({account_id}, 'organization', {name}, {slug}, {owner_user_id})"
        )
        .insert()
        .await?;

        db::query!(
            tx,
            "INSERT INTO account_memberships (id, account_id, user_id, role)
             VALUES ({membership_id}, {account_id}, {owner_user_id}, 'owner')"
        )
        .insert()
        .await?;

        Ok(())
    })
    .await?;

    Ok(account_id)
}

/// Create an invitation in an account. Only owners and admins may invite.
///
/// Invitations are rejected in `PersonalOnly` mode.
pub async fn create_invitation(
    mode: AccountMode,
    account_id: Uuid,
    actor_user_id: Uuid,
    email: &str,
    role: &str,
    token_hash: &str,
) -> Result<Uuid, DomainError> {
    if !mode.allows_invitations() {
        return Err(DomainError::InvitationsNotAllowed { mode });
    }

    let invitation_id = Uuid::now_v7();
    let email = email.trim().to_lowercase();
    let role = role.to_owned();
    let token_hash = token_hash.to_owned();

    with_tenant_tx(account_id, async move |tx| {
        let actor_role = db::query!(
            tx,
            "SELECT role FROM account_memberships
             WHERE account_id = {account_id} AND user_id = {actor_user_id}"
        )
        .scalar::<String>()
        .await?;

        if !matches!(actor_role.as_deref(), Some("owner" | "admin")) {
            return Ok(Err(DomainError::Forbidden));
        }

        db::query!(
            tx,
            "INSERT INTO account_invitations
                (id, account_id, email, role, token_hash, expires_at)
             VALUES
                ({invitation_id}, {account_id}, {email}, {role}, {token_hash}, now() + interval '7 days')"
        )
        .insert()
        .await?;

        Ok(Ok(invitation_id))
    })
    .await?
}

/// Accept an invitation as `user_id`, verifying the invited email and creating
/// a membership with the invitation's role.
///
/// Invitations are rejected in `PersonalOnly` mode.
pub async fn accept_invitation(
    mode: AccountMode,
    account_id: Uuid,
    user_id: Uuid,
    token_hash: &str,
) -> Result<Uuid, DomainError> {
    if !mode.allows_invitations() {
        return Err(DomainError::InvitationsNotAllowed { mode });
    }

    let token_hash = token_hash.to_owned();

    with_tenant_tx(account_id, async move |tx| {
        let invitation = db::query!(
            tx,
            "SELECT id, email, role FROM account_invitations
             WHERE account_id = {account_id}
               AND token_hash = {token_hash}
               AND accepted_at IS NULL
               AND expires_at > now()
             FOR UPDATE"
        )
        .select_one_as::<InvitationRow>()
        .await?;

        let Some(invitation) = invitation else {
            return Ok(Err(DomainError::InvitationInvalid));
        };

        let user_email = db::query!(tx, "SELECT email FROM users WHERE id = {user_id}")
            .scalar::<String>()
            .await?;

        let Some(user_email) = user_email else {
            return Ok(Err(DomainError::UserNotFound));
        };

        if !user_email.eq_ignore_ascii_case(&invitation.email) {
            return Ok(Err(DomainError::InvitationEmailMismatch));
        }

        let already_member = db::query!(
            tx,
            "SELECT 1 FROM account_memberships
             WHERE account_id = {account_id} AND user_id = {user_id}"
        )
        .select_one()
        .await?
        .is_some();

        if already_member {
            return Ok(Err(DomainError::AlreadyMember));
        }

        let updated = db::query!(
            tx,
            "UPDATE account_invitations SET accepted_at = now()
             WHERE id = {invitation.id}
               AND accepted_at IS NULL
               AND expires_at > now()"
        )
        .update()
        .await?;

        if updated != 1 {
            // Return an error instead of `Ok(Err(..))` so `with_tenant_tx` rolls the whole
            // transaction back rather than committing a partially applied acceptance. The
            // outer `From<laravel::Error>` maps this back to `DomainError::InvitationInvalid`.
            return Err(DomainError::InvitationInvalid.into());
        }

        let membership_id = Uuid::now_v7();
        db::query!(
            tx,
            "INSERT INTO account_memberships (id, account_id, user_id, role)
             VALUES ({membership_id}, {account_id}, {user_id}, {invitation.role})"
        )
        .insert()
        .await?;

        Ok(Ok(membership_id))
    })
    .await?
}

/// Create a project scoped to `account_id` inside `with_tenant_tx`.
pub async fn create_project(account_id: Uuid, name: &str) -> laravel::Result<Uuid> {
    let id = Uuid::now_v7();
    let name = name.trim().to_owned();

    with_tenant_tx(account_id, async move |tx| {
        db::query!(
            tx,
            "INSERT INTO projects (id, account_id, name)
             VALUES ({id}, {account_id}, {name})"
        )
        .insert()
        .await?;

        Ok(id)
    })
    .await
}

/// List projects visible under `with_tenant_tx(account_id, ...)`; RLS filters
/// any row belonging to another account.
pub async fn list_projects(account_id: Uuid) -> laravel::Result<Vec<ProjectSnapshot>> {
    with_tenant_tx(account_id, async move |tx| {
        db::query!(
            tx,
            "SELECT id, account_id, name FROM projects
             WHERE account_id = {account_id}
             ORDER BY id"
        )
        .select_as::<ProjectSnapshot>()
        .await
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn domain_error_survives_the_laravel_error_round_trip() {
        let error: laravel::Error = DomainError::InvitationInvalid.into();
        assert_eq!(DomainError::from(error), DomainError::InvitationInvalid);
    }
}
