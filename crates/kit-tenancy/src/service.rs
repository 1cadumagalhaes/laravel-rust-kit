//! Tenant-aware account, membership, and invitation service.
//!
//! Every authorization decision is permission-based: callers are verified as
//! account members through [`RbacService`] and must hold the exact tenancy
//! permission for the operation. Role labels are never compared directly.
//! Tenant-scoped reads and writes run inside [`with_tenant_tx`] so the
//! fail-closed row level security policies on `account_memberships`,
//! `account_invitations`, and the RBAC tables see the bound account.

use std::fmt;
use std::str::FromStr;

use kit_core::extensions::{AuditEvent, AuditRegistry};
use kit_core::i18n::IsoDateTime;
use kit_core::inertia::ActiveAccountDto;
use kit_core::mail::{AuthMailer, OrgInvitationMail};
use kit_core::tenancy::{AccountId, AccountKind, AccountRole, UserId};
use laravel::db;
use serde::{Deserialize, Serialize};
use serde_json::json;
use uuid::Uuid;

use crate::config::{
    AUDIT_ACCOUNT_CREATED, AUDIT_ACCOUNT_DELETED, AUDIT_ACCOUNT_UPDATED, AUDIT_INVITATION_ACCEPTED,
    AUDIT_INVITATION_CREATED, AUDIT_INVITATION_REVOKED, AUDIT_MEMBER_REMOVED,
    AUDIT_MEMBER_ROLE_UPDATED, PERM_ACCOUNT_DELETE, PERM_ACCOUNT_READ, PERM_ACCOUNT_UPDATE,
    PERM_INVITATIONS_REVOKE, PERM_MEMBERS_INVITE, PERM_MEMBERS_READ, PERM_MEMBERS_REMOVE,
    PERM_MEMBERS_UPDATE_ROLE, TenancyConfig, validate_account_slug, validate_role_slug,
};
use crate::db::{
    SecretInvitationToken, generate_invitation_token, hash_invitation_token, membership_role,
    user_memberships, with_tenant_tx,
};
use crate::dto::{
    AccountSettingsPageProps, AccountSummaryDto, InvitationDto, InvitationId, MemberDto,
    MembershipId, MembersPageProps,
};
use crate::error::TenancyServiceError;
use crate::rbac::{RbacService, USER_MODEL_TYPE, VerifiedSubject};

/// Result of [`TenancyService::signup`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignupOutcome {
    /// Newly created user.
    pub user_id: UserId,
    /// Personal account created for the user, when the account mode allows it.
    pub personal_account_id: Option<AccountId>,
    /// Membership linking the user to their personal account.
    pub personal_membership_id: Option<MembershipId>,
}

/// A created invitation and the raw token that is mailed exactly once.
///
/// `Debug` redacts `raw_token` so the secret cannot leak through logs; the
/// stored `token_hash` never leaves the database.
#[derive(Clone, PartialEq, Eq)]
pub struct CreatedInvitation {
    /// Persisted invitation metadata.
    pub invitation: InvitationDto,
    /// Raw bearer token included in the invitation link.
    pub raw_token: SecretInvitationToken,
}

impl fmt::Debug for CreatedInvitation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CreatedInvitation")
            .field("invitation", &self.invitation)
            .field("raw_token", &"[redacted]")
            .finish()
    }
}

#[derive(db::FromRow)]
struct AccountRow {
    id: Uuid,
    kind: String,
    name: String,
    slug: String,
    owner_user_id: Uuid,
    created_at: jiff::Timestamp,
}

#[derive(db::FromRow)]
struct AccountLookupRow {
    kind: String,
    name: String,
}

#[derive(db::FromRow)]
struct AccountListRow {
    id: Uuid,
    kind: String,
    name: String,
    slug: String,
}

#[derive(db::FromRow)]
struct InvitationRow {
    id: Uuid,
    account_id: Uuid,
    email: String,
    role: String,
    expires_at: jiff::Timestamp,
    accepted_at: Option<jiff::Timestamp>,
    revoked_at: Option<jiff::Timestamp>,
    created_at: jiff::Timestamp,
}

impl InvitationRow {
    fn into_dto(self) -> Result<InvitationDto, TenancyServiceError> {
        Ok(InvitationDto {
            id: InvitationId::from_uuid(self.id),
            account_id: AccountId::from_uuid(self.account_id),
            email: self.email,
            role: parse_account_role(&self.role)?,
            expires_at: IsoDateTime::from_timestamp(self.expires_at),
            accepted_at: self.accepted_at.map(IsoDateTime::from_timestamp),
            revoked_at: self.revoked_at.map(IsoDateTime::from_timestamp),
            created_at: IsoDateTime::from_timestamp(self.created_at),
        })
    }
}

#[derive(db::FromRow)]
struct MemberRow {
    id: Uuid,
    user_id: Uuid,
    name: String,
    email: String,
    role: String,
    created_at: jiff::Timestamp,
}

impl MemberRow {
    fn into_dto(self) -> Result<MemberDto, TenancyServiceError> {
        Ok(MemberDto {
            id: MembershipId::from_uuid(self.id),
            user_id: UserId::from_uuid(self.user_id),
            name: self.name,
            email: self.email,
            role: parse_account_role(&self.role)?,
            joined_at: IsoDateTime::from_timestamp(self.created_at),
        })
    }
}

#[derive(db::FromRow)]
struct UserContactRow {
    name: String,
    email: String,
}

fn is_personal_account_conflict(error: &laravel::Error) -> bool {
    if !db::is_unique_violation(error) {
        return false;
    }
    error
        .downcast_ref::<db::DatabaseError>()
        .and_then(|database| database.as_server_error())
        .and_then(|server| server.constraint.as_deref())
        == Some("uq_accounts_one_personal_per_user")
}

fn slugify_account_base(value: &str) -> String {
    let mut slug = String::new();
    for character in value.trim().to_ascii_lowercase().chars() {
        if character.is_ascii_alphanumeric() {
            slug.push(character);
        } else if !slug.is_empty() && !slug.ends_with('-') {
            slug.push('-');
        }
    }
    while slug.ends_with('-') {
        slug.pop();
    }
    slug
}

fn personal_account_slug(display_name: &str, account_id: AccountId) -> String {
    let simple = account_id.as_uuid().simple().to_string();
    let suffix = &simple[simple.len() - 8..];
    let mut base = slugify_account_base(display_name);
    if base.is_empty() {
        base.push_str("personal");
    }
    let max_base_len = 63 - 1 - suffix.len();
    if base.len() > max_base_len {
        base.truncate(max_base_len);
        while base.ends_with('-') {
            base.pop();
        }
    }
    if base.is_empty() {
        base.push_str("personal");
    }
    format!("{base}-{suffix}")
}

fn parse_account_role(value: &str) -> Result<AccountRole, TenancyServiceError> {
    AccountRole::from_str(value)
        .map_err(|error| TenancyServiceError::Database(error.to_string()))
}

fn parse_account_kind(value: &str) -> Result<AccountKind, TenancyServiceError> {
    AccountKind::from_str(value)
        .map_err(|error| TenancyServiceError::Database(error.to_string()))
}

/// Whether every permission in `required` is present in `granted`.
fn is_subset(required: &[String], granted: &[String]) -> bool {
    required
        .iter()
        .all(|permission| granted.contains(permission))
}

fn has_permission(permissions: &[String], permission: &str) -> bool {
    permissions.iter().any(|held| held == permission)
}

/// Validate the configured invitation base URL before it is embedded in mail.
fn validate_accept_invitation_base_url(base_url: &str) -> Result<(), TenancyServiceError> {
    let has_supported_prefix = (base_url.starts_with('/') && !base_url.starts_with("//"))
        || base_url.starts_with("http://")
        || base_url.starts_with("https://");
    let has_unsafe_characters = base_url.chars().any(|character| {
        character.is_whitespace()
            || character.is_control()
            || character == '?'
            || character == '#'
    });
    if base_url.is_empty() || !has_supported_prefix || has_unsafe_characters {
        return Err(TenancyServiceError::InvalidInput(
            "accept_invitation_base_url must be a non-empty path or http(s) URL without whitespace, control characters, `?` or `#`"
                .to_owned(),
        ));
    }
    Ok(())
}

/// Build the [`TenancyServiceError::Mail`] returned when invitation delivery
/// fails, including a compensating-revoke failure when that also failed.
fn invitation_mail_failure(
    mail_error: impl fmt::Display,
    invitation_id: InvitationId,
    revoke_error: Option<String>,
) -> TenancyServiceError {
    match revoke_error {
        Some(revoke_error) => TenancyServiceError::Mail(format!(
            "{mail_error}; compensating revoke of invitation {invitation_id} also failed ({revoke_error}); the invitation may still be active"
        )),
        None => TenancyServiceError::Mail(mail_error.to_string()),
    }
}

/// Count the account members whose effective grants include
/// [`PERM_ACCOUNT_DELETE`] through a role or a direct `model_has_permissions`
/// grant, optionally excluding one user.
///
/// Reads `roles`, `role_has_permissions`, `permissions`, and
/// `model_has_permissions` through the active tenant transaction; the
/// delete-capable permission is the source of truth for "owner"-level
/// authority, never the `"owner"` label or `accounts.owner_user_id`.
pub(crate) async fn count_delete_capable_members(
    tx: &mut db::Transaction<'_>,
    account_id: AccountId,
    guard: &str,
    excluded_user: Option<Uuid>,
) -> laravel::Result<i64> {
    let account_uuid = account_id.as_uuid();
    let model_type = USER_MODEL_TYPE;
    let guard = guard.to_owned();
    let permission = PERM_ACCOUNT_DELETE;
    match excluded_user {
        Some(excluded) => {
            db::query!(
                tx,
                "SELECT count(DISTINCT m.user_id) AS owners
                 FROM account_memberships AS m
                 WHERE m.account_id = {account_uuid}
                   AND m.user_id <> {excluded}
                   AND (
                       EXISTS (
                           SELECT 1
                           FROM model_has_roles AS mhr
                           JOIN roles AS r
                             ON r.id = mhr.role_id AND r.account_id = mhr.account_id
                           JOIN role_has_permissions AS rhp ON rhp.role_id = r.id
                           JOIN permissions AS p ON p.id = rhp.permission_id
                           WHERE mhr.account_id = m.account_id
                             AND mhr.model_id = m.user_id
                             AND mhr.model_type = {model_type}
                             AND r.guard_name = {guard}
                             AND p.name = {permission}
                             AND p.guard_name = {guard}
                       )
                       OR EXISTS (
                           SELECT 1
                           FROM model_has_permissions AS mhp
                           JOIN permissions AS p ON p.id = mhp.permission_id
                           WHERE mhp.account_id = m.account_id
                             AND mhp.model_id = m.user_id
                             AND mhp.model_type = {model_type}
                             AND p.name = {permission}
                             AND p.guard_name = {guard}
                       )
                   )"
            )
            .scalar::<i64>()
            .await
            .map(Option::unwrap_or_default)
        }
        None => {
            db::query!(
                tx,
                "SELECT count(DISTINCT m.user_id) AS owners
                 FROM account_memberships AS m
                 WHERE m.account_id = {account_uuid}
                   AND (
                       EXISTS (
                           SELECT 1
                           FROM model_has_roles AS mhr
                           JOIN roles AS r
                             ON r.id = mhr.role_id AND r.account_id = mhr.account_id
                           JOIN role_has_permissions AS rhp ON rhp.role_id = r.id
                           JOIN permissions AS p ON p.id = rhp.permission_id
                           WHERE mhr.account_id = m.account_id
                             AND mhr.model_id = m.user_id
                             AND mhr.model_type = {model_type}
                             AND r.guard_name = {guard}
                             AND p.name = {permission}
                             AND p.guard_name = {guard}
                       )
                       OR EXISTS (
                           SELECT 1
                           FROM model_has_permissions AS mhp
                           JOIN permissions AS p ON p.id = mhp.permission_id
                           WHERE mhp.account_id = m.account_id
                             AND mhp.model_id = m.user_id
                             AND mhp.model_type = {model_type}
                             AND p.name = {permission}
                             AND p.guard_name = {guard}
                       )
                   )"
            )
            .scalar::<i64>()
            .await
            .map(Option::unwrap_or_default)
        }
    }
}

/// Whether `user_id` has a direct `model_has_permissions` grant for
/// `permission` in `account_id`.
pub(crate) async fn member_has_direct_permission(
    tx: &mut db::Transaction<'_>,
    account_id: AccountId,
    user_id: UserId,
    guard: &str,
    permission: &str,
) -> laravel::Result<bool> {
    let account_uuid = account_id.as_uuid();
    let user_uuid = user_id.as_uuid();
    let model_type = USER_MODEL_TYPE;
    let guard = guard.to_owned();
    let permission = permission.to_owned();
    let grants = db::query!(
        tx,
        "SELECT count(*) AS grants
         FROM model_has_permissions AS mhp
         JOIN permissions AS p ON p.id = mhp.permission_id
         WHERE mhp.account_id = {account_uuid}
           AND mhp.model_id = {user_uuid}
           AND mhp.model_type = {model_type}
           AND p.name = {permission}
           AND p.guard_name = {guard}"
    )
    .scalar::<i64>()
    .await?
    .unwrap_or(0);
    Ok(grants > 0)
}

/// Whether `user_id` is a member of `account_id` whose effective grants
/// include [`PERM_ACCOUNT_DELETE`] through its role or a direct grant.
pub(crate) async fn member_is_delete_capable(
    tx: &mut db::Transaction<'_>,
    account_id: AccountId,
    user_id: UserId,
    guard: &str,
) -> laravel::Result<bool> {
    let account_uuid = account_id.as_uuid();
    let user_uuid = user_id.as_uuid();
    let model_type = USER_MODEL_TYPE;
    let guard = guard.to_owned();
    let permission = PERM_ACCOUNT_DELETE;
    let grants = db::query!(
        tx,
        "SELECT count(*) AS grants
         FROM account_memberships AS m
         WHERE m.account_id = {account_uuid}
           AND m.user_id = {user_uuid}
           AND (
               EXISTS (
                   SELECT 1
                   FROM model_has_roles AS mhr
                   JOIN roles AS r
                     ON r.id = mhr.role_id AND r.account_id = mhr.account_id
                   JOIN role_has_permissions AS rhp ON rhp.role_id = r.id
                   JOIN permissions AS p ON p.id = rhp.permission_id
                   WHERE mhr.account_id = m.account_id
                     AND mhr.model_id = m.user_id
                     AND mhr.model_type = {model_type}
                     AND r.guard_name = {guard}
                     AND p.name = {permission}
                     AND p.guard_name = {guard}
               )
               OR EXISTS (
                   SELECT 1
                   FROM model_has_permissions AS mhp
                   JOIN permissions AS p ON p.id = mhp.permission_id
                   WHERE mhp.account_id = m.account_id
                     AND mhp.model_id = m.user_id
                     AND mhp.model_type = {model_type}
                     AND p.name = {permission}
                     AND p.guard_name = {guard}
               )
           )"
    )
    .scalar::<i64>()
    .await?
    .unwrap_or(0);
    Ok(grants > 0)
}

/// The earliest remaining delete-capable member of `account_id`, excluding
/// `excluded_user`, ordered by membership creation.
pub(crate) async fn earliest_delete_capable_member(
    tx: &mut db::Transaction<'_>,
    account_id: AccountId,
    guard: &str,
    excluded_user: UserId,
) -> laravel::Result<Option<Uuid>> {
    let account_uuid = account_id.as_uuid();
    let excluded = excluded_user.as_uuid();
    let model_type = USER_MODEL_TYPE;
    let guard = guard.to_owned();
    let permission = PERM_ACCOUNT_DELETE;
    db::query!(
        tx,
        "SELECT m.user_id AS user_id
         FROM account_memberships AS m
         WHERE m.account_id = {account_uuid}
           AND m.user_id <> {excluded}
           AND (
               EXISTS (
                   SELECT 1
                   FROM model_has_roles AS mhr
                   JOIN roles AS r
                     ON r.id = mhr.role_id AND r.account_id = mhr.account_id
                   JOIN role_has_permissions AS rhp ON rhp.role_id = r.id
                   JOIN permissions AS p ON p.id = rhp.permission_id
                   WHERE mhr.account_id = m.account_id
                     AND mhr.model_id = m.user_id
                     AND mhr.model_type = {model_type}
                     AND r.guard_name = {guard}
                     AND p.name = {permission}
                     AND p.guard_name = {guard}
               )
               OR EXISTS (
                   SELECT 1
                   FROM model_has_permissions AS mhp
                   JOIN permissions AS p ON p.id = mhp.permission_id
                   WHERE mhp.account_id = m.account_id
                     AND mhp.model_id = m.user_id
                     AND mhp.model_type = {model_type}
                     AND p.name = {permission}
                     AND p.guard_name = {guard}
               )
           )
         ORDER BY m.created_at, m.id
         LIMIT 1"
    )
    .scalar::<Uuid>()
    .await
}

/// The earliest remaining member of `account_id`, excluding `excluded_user`,
/// ordered by membership creation.
pub(crate) async fn earliest_member(
    tx: &mut db::Transaction<'_>,
    account_id: AccountId,
    excluded_user: UserId,
) -> laravel::Result<Option<Uuid>> {
    let account_uuid = account_id.as_uuid();
    let excluded = excluded_user.as_uuid();
    db::query!(
        tx,
        "SELECT m.user_id AS user_id
         FROM account_memberships AS m
         WHERE m.account_id = {account_uuid}
           AND m.user_id <> {excluded}
         ORDER BY m.created_at, m.id
         LIMIT 1"
    )
    .scalar::<Uuid>()
    .await
}

/// Account, membership, and invitation operations for the tenancy module.
#[derive(Debug, Clone)]
pub struct TenancyService {
    config: TenancyConfig,
    rbac: RbacService,
    audit: Option<AuditRegistry>,
}

impl TenancyService {
    /// Build a service from the tenancy configuration and RBAC backend.
    #[must_use]
    pub fn new(config: TenancyConfig, rbac: RbacService) -> Self {
        Self {
            config,
            rbac,
            audit: None,
        }
    }

    /// Attach the audit registry that receives tenancy audit events.
    #[must_use]
    pub fn with_audit_registry(mut self, audit: AuditRegistry) -> Self {
        self.audit = Some(audit);
        self
    }

    /// Borrow the service configuration.
    #[must_use]
    pub fn config(&self) -> &TenancyConfig {
        &self.config
    }

    /// Borrow the RBAC backend.
    #[must_use]
    pub fn rbac(&self) -> &RbacService {
        &self.rbac
    }

    /// Dispatch an audit event when an audit registry is wired.
    ///
    /// `metadata` must contain only non-sensitive identifiers: never raw
    /// tokens, token hashes, or e-mail addresses.
    async fn emit_audit(
        &self,
        action: &'static str,
        account_id: Option<AccountId>,
        actor_id: Option<UserId>,
        target_type: &'static str,
        target_id: Option<String>,
        metadata: serde_json::Value,
    ) {
        let Some(registry) = &self.audit else {
            return;
        };
        let mut event = AuditEvent::new(action, metadata);
        event.account_id = account_id;
        event.actor_id = actor_id;
        event.target_type = Some(target_type.to_owned());
        event.target_id = target_id;
        if let Err(error) = registry.dispatch(&event).await {
            tracing::warn!(action, error = %error, "failed to dispatch tenancy audit event");
        }
    }

    /// Verify that `actor_user_id` belongs to `account_id` and holds
    /// `permission`.
    async fn require_permission(
        &self,
        account_id: AccountId,
        actor_user_id: UserId,
        permission: &str,
    ) -> Result<VerifiedSubject, TenancyServiceError> {
        let subject = self
            .rbac
            .verified_subject(actor_user_id, account_id)
            .await?;
        self.rbac.authorize(&subject, permission).await?;
        Ok(subject)
    }

    /// Load the summary of `account_id` with the actor's membership role.
    async fn summary_for(
        &self,
        account_id: AccountId,
        actor_user_id: UserId,
    ) -> Result<AccountSummaryDto, TenancyServiceError> {
        let role = membership_role(account_id, actor_user_id)
            .await?
            .ok_or(TenancyServiceError::NotAMember {
                account_id,
                user_id: actor_user_id,
            })?;
        let account_uuid = account_id.as_uuid();
        let row = db::query!(
            "SELECT id, kind, name, slug, owner_user_id, created_at
             FROM accounts WHERE id = {account_uuid}"
        )
        .select_one_as::<AccountRow>()
        .await?
        .ok_or(TenancyServiceError::AccountNotFound)?;

        let member_count = with_tenant_tx(account_id, async move |tx| -> laravel::Result<i64> {
            db::query!(
                tx,
                "SELECT count(*) AS count FROM account_memberships
                 WHERE account_id = {account_uuid}"
            )
            .scalar::<i64>()
            .await
            .map(Option::unwrap_or_default)
        })
        .await?;

        let kind = parse_account_kind(&row.kind)?;
        let member_count = u32::try_from(member_count.max(0)).unwrap_or(u32::MAX);
        Ok(AccountSummaryDto {
            id: AccountId::from_uuid(row.id),
            kind,
            name: row.name,
            slug: row.slug,
            owner_user_id: UserId::from_uuid(row.owner_user_id),
            role,
            member_count,
            created_at: IsoDateTime::from_timestamp(row.created_at),
        })
    }

    async fn members_for(
        &self,
        account_id: AccountId,
    ) -> Result<Vec<MemberDto>, TenancyServiceError> {
        let account_uuid = account_id.as_uuid();
        let rows = with_tenant_tx(account_id, async move |tx| -> laravel::Result<Vec<MemberRow>> {
            db::query!(
                tx,
                "SELECT m.id AS id, m.user_id AS user_id, u.name AS name, u.email AS email,
                        m.role AS role, m.created_at AS created_at
                 FROM account_memberships AS m
                 JOIN users AS u ON u.id = m.user_id
                 WHERE m.account_id = {account_uuid}
                 ORDER BY m.created_at, m.id"
            )
            .select_as::<MemberRow>()
            .await
        })
        .await?;
        rows.into_iter().map(MemberRow::into_dto).collect()
    }

    async fn invitations_for(
        &self,
        account_id: AccountId,
    ) -> Result<Vec<InvitationDto>, TenancyServiceError> {
        let account_uuid = account_id.as_uuid();
        let rows = with_tenant_tx(account_id, async move |tx| -> laravel::Result<Vec<InvitationRow>> {
            // Never select `token_hash`: the stored hash stays in the database.
            db::query!(
                tx,
                "SELECT id, account_id, email, role, expires_at, accepted_at,
                        revoked_at, created_at
                 FROM account_invitations
                 WHERE account_id = {account_uuid}
                 ORDER BY created_at, id"
            )
            .select_as::<InvitationRow>()
            .await
        })
        .await?;
        rows.into_iter()
            .map(InvitationRow::into_dto)
            .collect()
    }

    /// Create a user and, when the account mode creates personal accounts, the
    /// user's personal account, owner membership, seeded roles, and role
    /// assignment.
    ///
    /// # Errors
    ///
    /// Returns [`TenancyServiceError::InvalidInput`] when `email` or `name` is
    /// blank, or a database/RBAC error when the inserts or role setup fail.
    pub async fn signup(
        &self,
        email: &str,
        name: &str,
    ) -> Result<SignupOutcome, TenancyServiceError> {
        let normalized_email = email.trim().to_lowercase();
        let display_name = name.trim().to_owned();
        if normalized_email.is_empty() {
            return Err(TenancyServiceError::InvalidInput(
                "email must not be empty".to_owned(),
            ));
        }
        if display_name.is_empty() {
            return Err(TenancyServiceError::InvalidInput(
                "name must not be empty".to_owned(),
            ));
        }

        let user_id = UserId::new();
        let user_uuid = user_id.as_uuid();

        if !self.config.account_mode.creates_personal_account() {
            db::query!(
                "INSERT INTO users (id, email, name)
                 VALUES ({user_uuid}, {normalized_email}, {display_name})"
            )
            .insert()
            .await?;
            return Ok(SignupOutcome {
                user_id,
                personal_account_id: None,
                personal_membership_id: None,
            });
        }

        let account_id = AccountId::new();
        let account_uuid = account_id.as_uuid();
        let membership_id = MembershipId::new();
        let membership_uuid = membership_id.as_uuid();
        let personal_name = format!("{display_name}'s personal account");
        let personal_slug = format!("personal-{user_id}");
        let rbac = self.rbac.clone();
        let catalog = self.config.role_catalog.clone();

        with_tenant_tx(account_id, async move |tx| -> laravel::Result<()> {
            db::query!(
                tx,
                "INSERT INTO users (id, email, name)
                 VALUES ({user_uuid}, {normalized_email}, {display_name})"
            )
            .insert()
            .await?;

            db::query!(
                tx,
                "INSERT INTO accounts (id, kind, name, slug, owner_user_id)
                 VALUES ({account_uuid}, 'personal', {personal_name}, {personal_slug}, {user_uuid})"
            )
            .insert()
            .await?;

            db::query!(
                tx,
                "INSERT INTO account_memberships (id, account_id, user_id, role)
                 VALUES ({membership_uuid}, {account_uuid}, {user_uuid}, 'owner')"
            )
            .insert()
            .await?;

            rbac.seed_account_roles_in_tx(account_id, &catalog).await?;
            let subject = rbac.verified_subject(user_id, account_id).await?;
            rbac.sync_user_role_in_tx(&subject, &AccountRole::Owner)
                .await?;
            Ok(())
        })
        .await?;

        self.emit_audit(
            AUDIT_ACCOUNT_CREATED,
            Some(account_id),
            Some(user_id),
            "account",
            Some(account_id.to_string()),
            json!({
                "kind": AccountKind::Personal.as_str(),
                "user_id": user_id.to_string(),
            }),
        )
        .await;

        Ok(SignupOutcome {
            user_id,
            personal_account_id: Some(account_id),
            personal_membership_id: Some(membership_id),
        })
    }

    /// Ensure `user_id` owns a personal account when the configured account
    /// mode creates personal accounts.
    ///
    /// Returns `Ok(None)` in [`AccountMode::OrganizationsOnly`]. An existing
    /// personal account owned by the user is returned without writing. New
    /// accounts are created with an owner membership, seeded account roles, and
    /// an `owner` role assignment inside one tenant transaction. A concurrent
    /// first request for the same user that loses the
    /// `uq_accounts_one_personal_per_user` race re-reads and returns the winning
    /// account instead of failing.
    ///
    /// # Errors
    ///
    /// Returns a database/RBAC error when the account, membership, or role
    /// setup fails, or [`TenancyServiceError::InvalidAccountSlug`] if the
    /// derived personal slug is somehow invalid.
    pub async fn ensure_personal_account(
        &self,
        user_id: UserId,
        display_name: &str,
    ) -> Result<Option<AccountSummaryDto>, TenancyServiceError> {
        if !self.config.account_mode.creates_personal_account() {
            return Ok(None);
        }

        let user_uuid = user_id.as_uuid();
        if let Some(existing_id) = db::query!(
            "SELECT id FROM accounts
             WHERE owner_user_id = {user_uuid} AND kind = 'personal'
             LIMIT 1"
        )
        .scalar::<Uuid>()
        .await?
        {
            let account_id = AccountId::from_uuid(existing_id);
            return self.summary_for(account_id, user_id).await.map(Some);
        }

        let account_id = AccountId::new();
        let account_uuid = account_id.as_uuid();
        let membership_id = MembershipId::new();
        let membership_uuid = membership_id.as_uuid();
        let trimmed_name = display_name.trim();
        let display = if trimmed_name.is_empty() {
            "Personal"
        } else {
            trimmed_name
        };
        let personal_name = format!("{display}'s personal account");
        let personal_slug = personal_account_slug(display_name, account_id);
        validate_account_slug(&personal_slug)?;
        let rbac = self.rbac.clone();
        let catalog = self.config.role_catalog.clone();
        let personal_name_for_tx = personal_name.clone();
        let personal_slug_for_tx = personal_slug.clone();

        let created = with_tenant_tx(account_id, async move |tx| -> laravel::Result<()> {
            db::query!(
                tx,
                "INSERT INTO accounts (id, kind, name, slug, owner_user_id)
                 VALUES ({account_uuid}, 'personal', {personal_name_for_tx}, {personal_slug_for_tx}, {user_uuid})"
            )
            .insert()
            .await?;

            db::query!(
                tx,
                "INSERT INTO account_memberships (id, account_id, user_id, role)
                 VALUES ({membership_uuid}, {account_uuid}, {user_uuid}, 'owner')
                 ON CONFLICT (account_id, user_id) DO NOTHING"
            )
            .insert()
            .await?;

            rbac.seed_account_roles_in_tx(account_id, &catalog).await?;
            let subject = rbac.verified_subject(user_id, account_id).await?;
            rbac.sync_user_role_in_tx(&subject, &AccountRole::Owner)
                .await?;
            Ok(())
        })
        .await;

        match created {
            Ok(()) => {
                self.emit_audit(
                    AUDIT_ACCOUNT_CREATED,
                    Some(account_id),
                    Some(user_id),
                    "account",
                    Some(account_id.to_string()),
                    json!({
                        "kind": AccountKind::Personal.as_str(),
                        "user_id": user_id.to_string(),
                    }),
                )
                .await;
                self.summary_for(account_id, user_id).await.map(Some)
            }
            Err(error) if is_personal_account_conflict(&error) => {
                let Some(existing_id) = db::query!(
                    "SELECT id FROM accounts
                     WHERE owner_user_id = {user_uuid} AND kind = 'personal'
                     LIMIT 1"
                )
                .scalar::<Uuid>()
                .await?
                else {
                    return Err(TenancyServiceError::Database(
                        "personal account conflict could not be resolved".to_owned(),
                    ));
                };
                let account_id = AccountId::from_uuid(existing_id);
                self.summary_for(account_id, user_id).await.map(Some)
            }
            Err(error) => Err(TenancyServiceError::from(error)),
        }
    }

    /// Create an organization account owned by `owner_user_id`.
    ///
    /// # Errors
    ///
    /// Returns [`TenancyServiceError::OrganizationsNotAllowed`] when the
    /// configured account mode forbids organizations,
    /// [`TenancyServiceError::InvalidInput`] for a blank name,
    /// [`TenancyServiceError::InvalidAccountSlug`] for a malformed slug,
    /// [`TenancyServiceError::UserNotFound`] when the owner does not exist, or
    /// a database/RBAC error when the inserts or role setup fail.
    pub async fn create_organization(
        &self,
        owner_user_id: UserId,
        name: &str,
        slug: &str,
    ) -> Result<AccountSummaryDto, TenancyServiceError> {
        if !self.config.account_mode.allows_organizations() {
            return Err(TenancyServiceError::OrganizationsNotAllowed {
                mode: self.config.account_mode,
            });
        }

        let organization_name = name.trim().to_owned();
        if organization_name.is_empty() {
            return Err(TenancyServiceError::InvalidInput(
                "organization name must not be empty".to_owned(),
            ));
        }
        let organization_slug = slug.trim().to_owned();
        validate_account_slug(&organization_slug)?;

        let owner_uuid = owner_user_id.as_uuid();
        let existing_owner = db::query!(
            "SELECT count(*) AS count FROM users WHERE id = {owner_uuid}"
        )
        .scalar::<i64>()
        .await?
        .unwrap_or(0);
        if existing_owner == 0 {
            return Err(TenancyServiceError::UserNotFound);
        }

        let account_id = AccountId::new();
        let account_uuid = account_id.as_uuid();
        let membership_uuid = MembershipId::new().as_uuid();
        let rbac = self.rbac.clone();
        let catalog = self.config.role_catalog.clone();
        let organization_name_for_tx = organization_name.clone();
        let organization_slug_for_tx = organization_slug.clone();

        with_tenant_tx(account_id, async move |tx| -> laravel::Result<()> {
            db::query!(
                tx,
                "INSERT INTO accounts (id, kind, name, slug, owner_user_id)
                 VALUES ({account_uuid}, 'organization', {organization_name_for_tx}, {organization_slug_for_tx}, {owner_uuid})"
            )
            .insert()
            .await?;

            db::query!(
                tx,
                "INSERT INTO account_memberships (id, account_id, user_id, role)
                 VALUES ({membership_uuid}, {account_uuid}, {owner_uuid}, 'owner')"
            )
            .insert()
            .await?;

            rbac.seed_account_roles_in_tx(account_id, &catalog).await?;
            let subject = rbac.verified_subject(owner_user_id, account_id).await?;
            rbac.sync_user_role_in_tx(&subject, &AccountRole::Owner)
                .await?;
            Ok(())
        })
        .await?;

        self.emit_audit(
            AUDIT_ACCOUNT_CREATED,
            Some(account_id),
            Some(owner_user_id),
            "account",
            Some(account_id.to_string()),
            json!({
                "kind": AccountKind::Organization.as_str(),
                "slug": organization_slug,
            }),
        )
        .await;

        self.summary_for(account_id, owner_user_id).await
    }

    /// Load the summary of an account the actor may read.
    ///
    /// # Errors
    ///
    /// Returns [`TenancyServiceError::NotAMember`] or
    /// [`TenancyServiceError::PermissionDenied`] when the actor may not read the
    /// account, [`TenancyServiceError::AccountNotFound`] when it does not
    /// exist, or a database/RBAC error.
    pub async fn get_account_summary(
        &self,
        account_id: AccountId,
        actor_user_id: UserId,
    ) -> Result<AccountSummaryDto, TenancyServiceError> {
        let _subject = self
            .require_permission(account_id, actor_user_id, PERM_ACCOUNT_READ)
            .await?;
        self.summary_for(account_id, actor_user_id).await
    }

    /// List every account `user_id` belongs to, with their role in each.
    ///
    /// # Errors
    ///
    /// Returns a database error when the memberships or account rows cannot be
    /// loaded, or when a stored role or kind is malformed.
    pub async fn list_user_accounts(
        &self,
        user_id: UserId,
    ) -> Result<Vec<ActiveAccountDto>, TenancyServiceError> {
        let memberships = user_memberships(user_id).await?;
        let mut accounts = Vec::with_capacity(memberships.len());
        for (account_id, role) in memberships {
            let account_uuid = account_id.as_uuid();
            let Some(row) = db::query!(
                "SELECT id, kind, name, slug FROM accounts WHERE id = {account_uuid}"
            )
            .select_one_as::<AccountListRow>()
            .await?
            else {
                continue;
            };
            accounts.push(ActiveAccountDto {
                id: AccountId::from_uuid(row.id),
                kind: parse_account_kind(&row.kind)?,
                name: row.name,
                slug: row.slug,
                role,
            });
        }
        Ok(accounts)
    }

    /// Update an account's name and slug.
    ///
    /// # Errors
    ///
    /// Returns [`TenancyServiceError::NotAMember`] or
    /// [`TenancyServiceError::PermissionDenied`] when the actor lacks
    /// `account.update`, [`TenancyServiceError::InvalidInput`] for a blank
    /// name, [`TenancyServiceError::InvalidAccountSlug`] for a malformed slug,
    /// [`TenancyServiceError::AccountNotFound`] when the account is missing, or
    /// a database/RBAC error.
    pub async fn update_account(
        &self,
        account_id: AccountId,
        actor_user_id: UserId,
        name: &str,
        slug: &str,
    ) -> Result<AccountSummaryDto, TenancyServiceError> {
        let _subject = self
            .require_permission(account_id, actor_user_id, PERM_ACCOUNT_UPDATE)
            .await?;

        let account_name = name.trim().to_owned();
        if account_name.is_empty() {
            return Err(TenancyServiceError::InvalidInput(
                "account name must not be empty".to_owned(),
            ));
        }
        let account_slug = slug.trim().to_owned();
        validate_account_slug(&account_slug)?;

        let account_uuid = account_id.as_uuid();
        let account_name_for_tx = account_name.clone();
        let account_slug_for_tx = account_slug.clone();
        let updated =
            with_tenant_tx(account_id, async move |tx| -> laravel::Result<u64> {
                db::query!(
                    tx,
                    "UPDATE accounts
                     SET name = {account_name_for_tx}, slug = {account_slug_for_tx}, updated_at = now()
                     WHERE id = {account_uuid}"
                )
                .update()
                .await
            })
            .await?;

        if updated != 1 {
            return Err(TenancyServiceError::AccountNotFound);
        }

        self.emit_audit(
            AUDIT_ACCOUNT_UPDATED,
            Some(account_id),
            Some(actor_user_id),
            "account",
            Some(account_id.to_string()),
            json!({
                "name": account_name,
                "slug": account_slug,
            }),
        )
        .await;

        self.summary_for(account_id, actor_user_id).await
    }

    /// Delete an organization account.
    ///
    /// # Errors
    ///
    /// Returns [`TenancyServiceError::NotAMember`] or
    /// [`TenancyServiceError::PermissionDenied`] when the actor lacks
    /// `account.delete`, [`TenancyServiceError::CannotDeletePersonalAccount`]
    /// for a personal account, [`TenancyServiceError::AccountNotFound`] when
    /// the account is missing, or a database/RBAC error.
    pub async fn delete_account(
        &self,
        account_id: AccountId,
        actor_user_id: UserId,
    ) -> Result<(), TenancyServiceError> {
        let rbac = self.rbac.clone();
        let account_uuid = account_id.as_uuid();
        with_tenant_tx(account_id, async move |tx| -> laravel::Result<()> {
            #[derive(db::FromRow)]
            struct AccountDeleteRow {
                kind: String,
            }

            // Lock the account row first so concurrent membership changes
            // serialize with the deletion and authorization snapshot.
            let Some(account) = db::query!(
                tx,
                "SELECT kind FROM accounts WHERE id = {account_uuid} FOR UPDATE"
            )
            .select_one_as::<AccountDeleteRow>()
            .await?
            else {
                return Err(TenancyServiceError::AccountNotFound.into());
            };

            let actor_subject = rbac.verified_subject(actor_user_id, account_id).await?;
            if !rbac.can_in_tx(&actor_subject, PERM_ACCOUNT_DELETE).await? {
                return Err(TenancyServiceError::PermissionDenied {
                    permission: PERM_ACCOUNT_DELETE.to_owned(),
                }
                .into());
            }

            match account.kind.as_str() {
                "organization" => {}
                "personal" => {
                    return Err(TenancyServiceError::CannotDeletePersonalAccount.into());
                }
                other => {
                    return Err(TenancyServiceError::Database(format!(
                        "invalid account kind `{other}`"
                    ))
                    .into());
                }
            }

            let deleted = db::query!(tx, "DELETE FROM accounts WHERE id = {account_uuid}")
                .delete()
                .await?;
            if deleted != 1 {
                return Err(TenancyServiceError::AccountNotFound.into());
            }
            Ok(())
        })
        .await?;

        self.emit_audit(
            AUDIT_ACCOUNT_DELETED,
            Some(account_id),
            Some(actor_user_id),
            "account",
            Some(account_id.to_string()),
            json!({ "kind": AccountKind::Organization.as_str() }),
        )
        .await;
        Ok(())
    }

    /// Create and mail an invitation to an organization account.
    ///
    /// # Errors
    ///
    /// Returns [`TenancyServiceError::InvitationsNotAllowed`] when the account
    /// mode forbids invitations,
    /// [`TenancyServiceError::InvitationsRequireOrganization`] for a personal
    /// account, [`TenancyServiceError::AccountNotFound`] when the account is
    /// missing, [`TenancyServiceError::NotAMember`] or
    /// [`TenancyServiceError::PermissionDenied`] when the actor lacks
    /// `members.invite`, [`TenancyServiceError::InvalidRoleSlug`] or
    /// [`TenancyServiceError::UnknownRole`] for an unusable role,
    /// [`TenancyServiceError::PrivilegeEscalation`] when the role grants
    /// permissions the actor does not hold, [`TenancyServiceError::AlreadyMember`]
    /// when the address already belongs to a member,
    /// [`TenancyServiceError::Mail`] when delivery fails (the invitation is
    /// revoked), or a database/RBAC error.
    pub async fn create_invitation(
        &self,
        account_id: AccountId,
        actor_user_id: UserId,
        inviter_name: &str,
        email: &str,
        role: &AccountRole,
        mailer: &dyn AuthMailer,
    ) -> Result<CreatedInvitation, TenancyServiceError> {
        if !self.config.account_mode.allows_invitations() {
            return Err(TenancyServiceError::InvitationsNotAllowed {
                mode: self.config.account_mode,
            });
        }

        let normalized_email = email.trim().to_lowercase();
        if normalized_email.is_empty() {
            return Err(TenancyServiceError::InvalidInput(
                "invitation email must not be empty".to_owned(),
            ));
        }
        let role_slug = role.as_str().to_owned();
        validate_role_slug(&role_slug)?;
        validate_accept_invitation_base_url(&self.config.accept_invitation_base_url)?;

        let account_uuid = account_id.as_uuid();
        let account = db::query!(
            "SELECT kind, name FROM accounts WHERE id = {account_uuid}"
        )
        .select_one_as::<AccountLookupRow>()
        .await?
        .ok_or(TenancyServiceError::AccountNotFound)?;
        match parse_account_kind(&account.kind)? {
            AccountKind::Organization => {}
            AccountKind::Personal => {
                return Err(TenancyServiceError::InvitationsRequireOrganization);
            }
        }

        let subject = self
            .require_permission(account_id, actor_user_id, PERM_MEMBERS_INVITE)
            .await?;
        let role_permissions = self
            .rbac
            .role_permissions(account_id, &role_slug)
            .await?;
        let actor_permissions = self.rbac.effective_permissions(&subject).await?;
        if !is_subset(&role_permissions, &actor_permissions) {
            return Err(TenancyServiceError::PrivilegeEscalation { role: role_slug });
        }

        let (raw_token, token_hash) = generate_invitation_token()?;
        let invitation_id = InvitationId::new();
        let invitation_uuid = invitation_id.as_uuid();
        let actor_uuid = actor_user_id.as_uuid();
        let email_for_check = normalized_email.clone();
        let email_for_insert = normalized_email.clone();
        let role_for_insert = role_slug.clone();
        let ttl_secs = self.config.invitation_ttl.as_secs_f64();

        let invitation = with_tenant_tx(
            account_id,
            async move |tx| -> laravel::Result<InvitationDto> {
                let existing_member = db::query!(
                    tx,
                    "SELECT count(*) AS members
                     FROM account_memberships AS m
                     JOIN users AS u ON u.id = m.user_id
                     WHERE m.account_id = {account_uuid}
                       AND lower(u.email) = lower({email_for_check})"
                )
                .scalar::<i64>()
                .await?
                .unwrap_or(0);
                if existing_member > 0 {
                    return Err(TenancyServiceError::AlreadyMember.into());
                }

                let row = db::query!(
                    tx,
                    "INSERT INTO account_invitations
                        (id, account_id, email, role, invited_by_user_id, token_hash, expires_at)
                     VALUES
                        ({invitation_uuid}, {account_uuid}, {email_for_insert}, {role_for_insert},
                         {actor_uuid}, {token_hash},
                         now() + make_interval(secs => {ttl_secs}))
                     RETURNING id, account_id, email, role, expires_at, accepted_at,
                               revoked_at, created_at"
                )
                .select_one_as::<InvitationRow>()
                .await?
                .ok_or_else(|| laravel::Error::msg("inserting the invitation returned no row"))?;
                InvitationRow::into_dto(row).map_err(laravel::Error::from)
            },
        )
        .await?;

        let base = self.config.accept_invitation_base_url.trim_end_matches('/');
        let accept_url = format!(
            "{base}/invitations/accept?account_id={account_id}&token={}",
            raw_token.expose_secret()
        );
        let mail = OrgInvitationMail {
            to: normalized_email,
            organization_name: account.name,
            inviter_name: inviter_name.to_owned(),
            role: role.clone(),
            accept_url,
            expires_at: Some(invitation.expires_at),
        };

        if let Err(error) = mailer.send_org_invitation(&mail).await {
            let revoke_uuid = invitation.id.as_uuid();
            let revoked = with_tenant_tx(account_id, async move |tx| -> laravel::Result<()> {
                db::query!(
                    tx,
                    "UPDATE account_invitations SET revoked_at = now()
                     WHERE id = {revoke_uuid}
                       AND account_id = {account_uuid}
                       AND accepted_at IS NULL
                       AND revoked_at IS NULL"
                )
                .update()
                .await?;
                Ok(())
            })
            .await;
            let revoke_error = match revoked {
                Ok(()) => None,
                Err(revoke_error) => {
                    tracing::error!(
                        invitation_id = %invitation.id,
                        error = %revoke_error,
                        "failed to revoke invitation after mail failure"
                    );
                    Some(revoke_error.to_string())
                }
            };
            return Err(invitation_mail_failure(error, invitation.id, revoke_error));
        }

        self.emit_audit(
            AUDIT_INVITATION_CREATED,
            Some(account_id),
            Some(actor_user_id),
            "invitation",
            Some(invitation.id.to_string()),
            json!({
                "invitation_id": invitation.id.to_string(),
                "role": role_slug,
            }),
        )
        .await;

        Ok(CreatedInvitation {
            invitation,
            raw_token,
        })
    }

    /// Accept a pending invitation for `user_id`, creating the membership and
    /// syncing its RBAC role.
    ///
    /// # Errors
    ///
    /// Returns [`TenancyServiceError::InvitationsNotAllowed`] when the account
    /// mode forbids invitations, [`TenancyServiceError::InvitationInvalid`]
    /// when the token is unknown, expired, revoked, or already accepted,
    /// [`TenancyServiceError::UserNotFound`] when the user is missing,
    /// [`TenancyServiceError::InvitationEmailMismatch`] when the user's e-mail
    /// differs from the invited address, [`TenancyServiceError::AlreadyMember`]
    /// when the user already belongs to the account, or a database/RBAC error.
    pub async fn accept_invitation(
        &self,
        account_id: AccountId,
        user_id: UserId,
        raw_token: &str,
    ) -> Result<MemberDto, TenancyServiceError> {
        if !self.config.account_mode.allows_invitations() {
            return Err(TenancyServiceError::InvitationsNotAllowed {
                mode: self.config.account_mode,
            });
        }

        let account_uuid = account_id.as_uuid();
        let user_uuid = user_id.as_uuid();
        let token_hash = hash_invitation_token(raw_token);
        let rbac = self.rbac.clone();

        let (invitation_id, member) = with_tenant_tx(
            account_id,
            async move |tx| -> laravel::Result<(InvitationId, MemberRow)> {
                #[derive(db::FromRow)]
                struct InvitationAcceptRow {
                    id: Uuid,
                    email: String,
                    role: String,
                }

                // Share-lock the account so concurrent `delete_account` and
                // membership mutations serialize with invitation acceptance.
                let account_lock = db::query!(
                    tx,
                    "SELECT 1 AS locked FROM accounts WHERE id = {account_uuid} FOR SHARE"
                )
                .scalar::<i32>()
                .await?;
                if account_lock.is_none() {
                    return Err(TenancyServiceError::InvitationInvalid.into());
                }

                let invitation = db::query!(
                    tx,
                    "SELECT id, email, role FROM account_invitations
                     WHERE account_id = {account_uuid}
                       AND token_hash = {token_hash}
                       AND accepted_at IS NULL
                       AND revoked_at IS NULL
                       AND expires_at > now()
                     FOR UPDATE"
                )
                .select_one_as::<InvitationAcceptRow>()
                .await?;
                let Some(invitation) = invitation else {
                    return Err(TenancyServiceError::InvitationInvalid.into());
                };

                let user_row = db::query!(
                    tx,
                    "SELECT name, email FROM users WHERE id = {user_uuid}"
                )
                .select_one_as::<UserContactRow>()
                .await?;
                let Some(user_row) = user_row else {
                    return Err(TenancyServiceError::UserNotFound.into());
                };

                if user_row.email.trim().to_lowercase()
                    != invitation.email.trim().to_lowercase()
                {
                    return Err(TenancyServiceError::InvitationEmailMismatch.into());
                }

                let already_member = db::query!(
                    tx,
                    "SELECT count(*) AS count FROM account_memberships
                     WHERE account_id = {account_uuid} AND user_id = {user_uuid}"
                )
                .scalar::<i64>()
                .await?
                .unwrap_or(0)
                    > 0;
                if already_member {
                    return Err(TenancyServiceError::AlreadyMember.into());
                }

                let invitation_uuid = invitation.id;
                let updated = db::query!(
                    tx,
                    "UPDATE account_invitations SET accepted_at = now()
                     WHERE id = {invitation_uuid}
                       AND account_id = {account_uuid}
                       AND accepted_at IS NULL
                       AND revoked_at IS NULL
                       AND expires_at > now()"
                )
                .update()
                .await?;
                if updated != 1 {
                    // Abort the transaction so a raced acceptance cannot leave
                    // a half-applied membership behind.
                    return Err(TenancyServiceError::InvitationInvalid.into());
                }

                let role = parse_account_role(&invitation.role)
                    .map_err(laravel::Error::from)?;
                let memberships_id = MembershipId::new();
                let membership_uuid = memberships_id.as_uuid();
                let role_slug = role.as_str().to_owned();
                let created_at = db::query!(
                    tx,
                    "INSERT INTO account_memberships (id, account_id, user_id, role)
                     VALUES ({membership_uuid}, {account_uuid}, {user_uuid}, {role_slug})
                     RETURNING created_at"
                )
                .scalar::<jiff::Timestamp>()
                .await?
                .ok_or_else(|| laravel::Error::msg("inserting the membership returned no row"))?;

                let subject = rbac.verified_subject(user_id, account_id).await?;
                rbac.sync_user_role_in_tx(&subject, &role).await?;

                Ok((
                    InvitationId::from_uuid(invitation.id),
                    MemberRow {
                        id: membership_uuid,
                        user_id: user_uuid,
                        name: user_row.name,
                        email: user_row.email,
                        role: role_slug,
                        created_at,
                    },
                ))
            },
        )
        .await?;

        let member_dto = member.into_dto()?;
        self.emit_audit(
            AUDIT_INVITATION_ACCEPTED,
            Some(account_id),
            Some(user_id),
            "invitation",
            Some(invitation_id.to_string()),
            json!({
                "invitation_id": invitation_id.to_string(),
                "user_id": user_id.to_string(),
                "role": member_dto.role.as_str(),
            }),
        )
        .await;
        Ok(member_dto)
    }

    /// Revoke a pending invitation.
    ///
    /// # Errors
    ///
    /// Returns [`TenancyServiceError::InvitationsNotAllowed`] when the account
    /// mode forbids invitations, [`TenancyServiceError::NotAMember`] or
    /// [`TenancyServiceError::PermissionDenied`] when the actor lacks
    /// `invitations.revoke`, [`TenancyServiceError::InvitationInvalid`] when the
    /// invitation is missing, accepted, or already revoked, or a
    /// database/RBAC error.
    pub async fn revoke_invitation(
        &self,
        account_id: AccountId,
        actor_user_id: UserId,
        invitation_id: InvitationId,
    ) -> Result<(), TenancyServiceError> {
        if !self.config.account_mode.allows_invitations() {
            return Err(TenancyServiceError::InvitationsNotAllowed {
                mode: self.config.account_mode,
            });
        }
        let _subject = self
            .require_permission(account_id, actor_user_id, PERM_INVITATIONS_REVOKE)
            .await?;

        let account_uuid = account_id.as_uuid();
        let invitation_uuid = invitation_id.as_uuid();
        let updated = with_tenant_tx(account_id, async move |tx| -> laravel::Result<u64> {
            db::query!(
                tx,
                "UPDATE account_invitations SET revoked_at = now()
                 WHERE id = {invitation_uuid}
                   AND account_id = {account_uuid}
                   AND accepted_at IS NULL
                   AND revoked_at IS NULL"
            )
            .update()
            .await
        })
        .await?;
        if updated != 1 {
            return Err(TenancyServiceError::InvitationInvalid);
        }

        self.emit_audit(
            AUDIT_INVITATION_REVOKED,
            Some(account_id),
            Some(actor_user_id),
            "invitation",
            Some(invitation_id.to_string()),
            json!({ "invitation_id": invitation_id.to_string() }),
        )
        .await;
        Ok(())
    }

    /// List the accepted members of an account.
    ///
    /// # Errors
    ///
    /// Returns [`TenancyServiceError::NotAMember`] or
    /// [`TenancyServiceError::PermissionDenied`] when the actor lacks
    /// `members.read`, or a database/RBAC error.
    pub async fn list_members(
        &self,
        account_id: AccountId,
        actor_user_id: UserId,
    ) -> Result<Vec<MemberDto>, TenancyServiceError> {
        let _subject = self
            .require_permission(account_id, actor_user_id, PERM_MEMBERS_READ)
            .await?;
        self.members_for(account_id).await
    }

    /// List the invitations of an account. The stored token hash is never
    /// selected or returned.
    ///
    /// # Errors
    ///
    /// Returns [`TenancyServiceError::NotAMember`] or
    /// [`TenancyServiceError::PermissionDenied`] when the actor lacks
    /// `members.read`, or a database/RBAC error.
    pub async fn list_invitations(
        &self,
        account_id: AccountId,
        actor_user_id: UserId,
    ) -> Result<Vec<InvitationDto>, TenancyServiceError> {
        let _subject = self
            .require_permission(account_id, actor_user_id, PERM_MEMBERS_READ)
            .await?;
        self.invitations_for(account_id).await
    }

    /// Change a member's role, enforcing permission-based anti-escalation and
    /// last-owner protection inside one tenant transaction that locks the
    /// account row.
    ///
    /// # Errors
    ///
    /// Returns [`TenancyServiceError::AccountNotFound`] when the account is
    /// missing, [`TenancyServiceError::NotAMember`] or
    /// [`TenancyServiceError::PermissionDenied`] when the actor lacks
    /// `members.update_role`, [`TenancyServiceError::InvalidRoleSlug`] for a
    /// malformed slug, [`TenancyServiceError::UnknownRole`] when the new role is
    /// not seeded, [`TenancyServiceError::PrivilegeEscalation`] when either the
    /// target's effective permissions (role and direct grants) or the new role
    /// grants permissions the actor does not hold,
    /// [`TenancyServiceError::LastOwnerProtected`] when the change would remove
    /// the final delete-capable member, or a database/RBAC error.
    pub async fn update_member_role(
        &self,
        account_id: AccountId,
        actor_user_id: UserId,
        target_user_id: UserId,
        new_role: &AccountRole,
    ) -> Result<MemberDto, TenancyServiceError> {
        let rbac = self.rbac.clone();
        let guard = self.rbac.guard().to_owned();
        let account_uuid = account_id.as_uuid();
        let target_uuid = target_user_id.as_uuid();
        let new_role_slug = new_role.as_str().to_owned();
        let new_role_slug_for_tx = new_role_slug.clone();
        let new_role_owned = new_role.clone();

        let (member, current_role_slug) = with_tenant_tx(
            account_id,
            async move |tx| -> laravel::Result<(MemberRow, String)> {
                #[derive(db::FromRow)]
                struct AccountLockRow {
                    owner_user_id: Uuid,
                }

                // Lock the account row so concurrent membership changes and
                // deletions serialize with this authorization snapshot.
                let account = db::query!(
                    tx,
                    "SELECT owner_user_id FROM accounts WHERE id = {account_uuid} FOR UPDATE"
                )
                .select_one_as::<AccountLockRow>()
                .await?
                .ok_or(TenancyServiceError::AccountNotFound)?;

                let actor_subject = rbac.verified_subject(actor_user_id, account_id).await?;
                if !rbac
                    .can_in_tx(&actor_subject, PERM_MEMBERS_UPDATE_ROLE)
                    .await?
                {
                    return Err(TenancyServiceError::PermissionDenied {
                        permission: PERM_MEMBERS_UPDATE_ROLE.to_owned(),
                    }
                    .into());
                }

                validate_role_slug(&new_role_slug_for_tx)?;
                let new_permissions = rbac
                    .role_permissions_in_tx(account_id, &new_role_slug_for_tx)
                    .await?;

                let Some(current_role) = db::query!(
                    tx,
                    "SELECT role FROM account_memberships
                     WHERE account_id = {account_uuid} AND user_id = {target_uuid}"
                )
                .scalar::<String>()
                .await?
                else {
                    return Err(TenancyServiceError::NotAMember {
                        account_id,
                        user_id: target_user_id,
                    }
                    .into());
                };

                let target_subject = rbac.verified_subject(target_user_id, account_id).await?;
                let actor_permissions = rbac
                    .effective_permissions_in_tx(&actor_subject)
                    .await?;
                let target_permissions = rbac
                    .effective_permissions_in_tx(&target_subject)
                    .await?;

                if !is_subset(&new_permissions, &actor_permissions) {
                    return Err(TenancyServiceError::PrivilegeEscalation {
                        role: new_role_slug_for_tx.clone(),
                    }
                    .into());
                }
                if !is_subset(&target_permissions, &actor_permissions) {
                    return Err(TenancyServiceError::PrivilegeEscalation {
                        role: current_role.clone(),
                    }
                    .into());
                }

                let new_role_has_delete = has_permission(&new_permissions, PERM_ACCOUNT_DELETE);
                let target_has_delete = has_permission(&target_permissions, PERM_ACCOUNT_DELETE);
                let target_direct_delete = member_has_direct_permission(
                    tx,
                    account_id,
                    target_user_id,
                    &guard,
                    PERM_ACCOUNT_DELETE,
                )
                .await?;
                // A direct `account.delete` grant survives a role change.
                let retains_delete = new_role_has_delete || target_direct_delete;
                if target_has_delete && !retains_delete {
                    let owners =
                        count_delete_capable_members(tx, account_id, &guard, None).await?;
                    if owners <= 1 {
                        return Err(TenancyServiceError::LastOwnerProtected.into());
                    }
                }

                let updated = db::query!(
                    tx,
                    "UPDATE account_memberships
                     SET role = {new_role_slug_for_tx}, updated_at = now()
                     WHERE account_id = {account_uuid} AND user_id = {target_uuid}"
                )
                .update()
                .await?;
                if updated != 1 {
                    return Err(TenancyServiceError::NotAMember {
                        account_id,
                        user_id: target_user_id,
                    }
                    .into());
                }
                rbac.sync_user_role_in_tx(&target_subject, &new_role_owned)
                    .await?;

                // Keep `accounts.owner_user_id` synchronized with the
                // earliest remaining delete-capable member.
                if account.owner_user_id == target_uuid && !retains_delete {
                    let replacement = match earliest_delete_capable_member(
                        tx,
                        account_id,
                        &guard,
                        target_user_id,
                    )
                    .await?
                    {
                        Some(user_id) => Some(user_id),
                        None => earliest_member(tx, account_id, target_user_id).await?,
                    };
                    if let Some(new_owner) = replacement {
                        db::query!(
                            tx,
                            "UPDATE accounts
                             SET owner_user_id = {new_owner}, updated_at = now()
                             WHERE id = {account_uuid}"
                        )
                        .update()
                        .await?;
                    }
                }

                let row = db::query!(
                    tx,
                    "SELECT m.id AS id, m.user_id AS user_id, u.name AS name,
                            u.email AS email, m.role AS role, m.created_at AS created_at
                     FROM account_memberships AS m
                     JOIN users AS u ON u.id = m.user_id
                     WHERE m.account_id = {account_uuid} AND m.user_id = {target_uuid}"
                )
                .select_one_as::<MemberRow>()
                .await?
                .ok_or_else(|| laravel::Error::msg("updated membership was not found"))?;
                Ok((row, current_role))
            },
        )
        .await?;

        let member_dto = member.into_dto()?;
        self.emit_audit(
            AUDIT_MEMBER_ROLE_UPDATED,
            Some(account_id),
            Some(actor_user_id),
            "member",
            Some(target_user_id.to_string()),
            json!({
                "target_user_id": target_user_id.to_string(),
                "previous_role": current_role_slug,
                "role": new_role_slug,
            }),
        )
        .await;
        Ok(member_dto)
    }

    /// Remove a member from an account, enforcing permission-based
    /// anti-escalation and last-owner protection inside one tenant transaction
    /// that locks the account row.
    ///
    /// # Errors
    ///
    /// Returns [`TenancyServiceError::AccountNotFound`] when the account is
    /// missing, [`TenancyServiceError::NotAMember`] or
    /// [`TenancyServiceError::PermissionDenied`] when the actor lacks
    /// `members.remove`, [`TenancyServiceError::PrivilegeEscalation`] when the
    /// target's effective permissions (role and direct grants) include
    /// permissions the actor does not hold,
    /// [`TenancyServiceError::LastOwnerProtected`] when the target is the final
    /// delete-capable member, or a database/RBAC error.
    pub async fn remove_member(
        &self,
        account_id: AccountId,
        actor_user_id: UserId,
        target_user_id: UserId,
    ) -> Result<(), TenancyServiceError> {
        let rbac = self.rbac.clone();
        let guard = self.rbac.guard().to_owned();
        let account_uuid = account_id.as_uuid();
        let target_uuid = target_user_id.as_uuid();

        let current_role_slug = with_tenant_tx(
            account_id,
            async move |tx| -> laravel::Result<String> {
                #[derive(db::FromRow)]
                struct AccountLockRow {
                    owner_user_id: Uuid,
                }

                // Lock the account row so concurrent membership changes and
                // deletions serialize with this authorization snapshot.
                let account = db::query!(
                    tx,
                    "SELECT owner_user_id FROM accounts WHERE id = {account_uuid} FOR UPDATE"
                )
                .select_one_as::<AccountLockRow>()
                .await?
                .ok_or(TenancyServiceError::AccountNotFound)?;

                let actor_subject = rbac.verified_subject(actor_user_id, account_id).await?;
                if !rbac.can_in_tx(&actor_subject, PERM_MEMBERS_REMOVE).await? {
                    return Err(TenancyServiceError::PermissionDenied {
                        permission: PERM_MEMBERS_REMOVE.to_owned(),
                    }
                    .into());
                }

                let Some(current_role) = db::query!(
                    tx,
                    "SELECT role FROM account_memberships
                     WHERE account_id = {account_uuid} AND user_id = {target_uuid}"
                )
                .scalar::<String>()
                .await?
                else {
                    return Err(TenancyServiceError::NotAMember {
                        account_id,
                        user_id: target_user_id,
                    }
                    .into());
                };

                let target_subject = rbac.verified_subject(target_user_id, account_id).await?;
                let actor_permissions = rbac
                    .effective_permissions_in_tx(&actor_subject)
                    .await?;
                let target_permissions = rbac
                    .effective_permissions_in_tx(&target_subject)
                    .await?;
                if !is_subset(&target_permissions, &actor_permissions) {
                    return Err(TenancyServiceError::PrivilegeEscalation {
                        role: current_role.clone(),
                    }
                    .into());
                }

                if has_permission(&target_permissions, PERM_ACCOUNT_DELETE) {
                    let owners =
                        count_delete_capable_members(tx, account_id, &guard, None).await?;
                    if owners <= 1 {
                        return Err(TenancyServiceError::LastOwnerProtected.into());
                    }
                }

                let deleted = db::query!(
                    tx,
                    "DELETE FROM account_memberships
                     WHERE account_id = {account_uuid} AND user_id = {target_uuid}"
                )
                .delete()
                .await?;
                if deleted != 1 {
                    return Err(TenancyServiceError::NotAMember {
                        account_id,
                        user_id: target_user_id,
                    }
                    .into());
                }
                rbac.clear_user_assignments_in_tx(&target_subject).await?;

                // Keep `accounts.owner_user_id` synchronized with the
                // earliest remaining delete-capable member.
                if account.owner_user_id == target_uuid {
                    let replacement = match earliest_delete_capable_member(
                        tx,
                        account_id,
                        &guard,
                        target_user_id,
                    )
                    .await?
                    {
                        Some(user_id) => Some(user_id),
                        None => earliest_member(tx, account_id, target_user_id).await?,
                    };
                    if let Some(new_owner) = replacement {
                        db::query!(
                            tx,
                            "UPDATE accounts
                             SET owner_user_id = {new_owner}, updated_at = now()
                             WHERE id = {account_uuid}"
                        )
                        .update()
                        .await?;
                    }
                }
                Ok(current_role)
            },
        )
        .await?;

        self.emit_audit(
            AUDIT_MEMBER_REMOVED,
            Some(account_id),
            Some(actor_user_id),
            "member",
            Some(target_user_id.to_string()),
            json!({
                "removed_user_id": target_user_id.to_string(),
                "role": current_role_slug,
            }),
        )
        .await;
        Ok(())
    }

    /// Build the props for the `Tenancy/AccountSettings` Inertia page.
    ///
    /// # Errors
    ///
    /// Returns [`TenancyServiceError::NotAMember`] or
    /// [`TenancyServiceError::PermissionDenied`] when the actor lacks
    /// `account.read`, [`TenancyServiceError::AccountNotFound`] when the
    /// account is missing, or a database/RBAC error.
    pub async fn account_settings_page_props(
        &self,
        account_id: AccountId,
        actor_user_id: UserId,
    ) -> Result<AccountSettingsPageProps, TenancyServiceError> {
        let subject = self
            .require_permission(account_id, actor_user_id, PERM_ACCOUNT_READ)
            .await?;
        let permissions = self.rbac.effective_permissions(&subject).await?;
        let account = self.summary_for(account_id, actor_user_id).await?;
        Ok(AccountSettingsPageProps {
            account,
            account_mode: self.config.account_mode,
            can_update: has_permission(&permissions, PERM_ACCOUNT_UPDATE),
            can_delete: has_permission(&permissions, PERM_ACCOUNT_DELETE),
        })
    }

    /// Build the props for the `Tenancy/Members` Inertia page.
    ///
    /// # Errors
    ///
    /// Returns [`TenancyServiceError::NotAMember`] or
    /// [`TenancyServiceError::PermissionDenied`] when the actor lacks
    /// `members.read`, [`TenancyServiceError::AccountNotFound`] when the
    /// account is missing, or a database/RBAC error.
    pub async fn members_page_props(
        &self,
        account_id: AccountId,
        actor_user_id: UserId,
    ) -> Result<MembersPageProps, TenancyServiceError> {
        let subject = self
            .require_permission(account_id, actor_user_id, PERM_MEMBERS_READ)
            .await?;
        let permissions = self.rbac.effective_permissions(&subject).await?;
        let account = self.summary_for(account_id, actor_user_id).await?;
        let members = self.members_for(account_id).await?;
        let now = IsoDateTime::now();
        let pending_invitations = self
            .invitations_for(account_id)
            .await?
            .into_iter()
            .filter(|invitation| {
                invitation.accepted_at.is_none()
                    && invitation.revoked_at.is_none()
                    && invitation.expires_at > now
            })
            .collect();
        let available_roles = self
            .config
            .role_catalog
            .available_role_slugs()
            .iter()
            .map(|slug| parse_account_role(slug))
            .collect::<Result<Vec<_>, _>>()?;

        Ok(MembersPageProps {
            account,
            members,
            pending_invitations,
            available_roles,
            can_invite: has_permission(&permissions, PERM_MEMBERS_INVITE),
            can_update_role: has_permission(&permissions, PERM_MEMBERS_UPDATE_ROLE),
            can_remove_member: has_permission(&permissions, PERM_MEMBERS_REMOVE),
            can_revoke_invitation: has_permission(&permissions, PERM_INVITATIONS_REVOKE),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn created_invitation_debug_redacts_the_raw_token() {
        let created = CreatedInvitation {
            invitation: InvitationDto {
                id: InvitationId::new(),
                account_id: AccountId::new(),
                email: "grace@example.test".to_owned(),
                role: AccountRole::Admin,
                expires_at: IsoDateTime::now(),
                accepted_at: None,
                revoked_at: None,
                created_at: IsoDateTime::now(),
            },
            raw_token: SecretInvitationToken::new("RAW_SECRET_TOKEN_123"),
        };
        let debug = format!("{created:?}");
        assert!(debug.contains("CreatedInvitation"), "{debug}");
        assert!(debug.contains("[redacted]"), "{debug}");
        assert!(!debug.contains("RAW_SECRET_TOKEN_123"), "{debug}");
        assert!(!debug.contains("token_hash"), "{debug}");
    }

    #[test]
    fn accept_invitation_base_url_validation_rejects_unsafe_values() {
        for valid in [
            "http://localhost",
            "https://app.example.test/",
            "https://app.example.test/base",
            "/",
            "/invitations",
        ] {
            assert!(
                validate_accept_invitation_base_url(valid).is_ok(),
                "expected valid: {valid}"
            );
        }
        for invalid in [
            "",
            "//evil.example",
            "//evil.example/path",
            "app.example.test",
            "ftp://app.example.test",
            "https://app.example.test?x=1",
            "https://app.example.test#frag",
            "https://app.example.test /path",
            "https://app.example.test/\npath",
            "https://app.example.test/\tpath",
        ] {
            assert!(
                matches!(
                    validate_accept_invitation_base_url(invalid),
                    Err(TenancyServiceError::InvalidInput(_))
                ),
                "expected InvalidInput: {invalid:?}"
            );
        }
    }

    #[test]
    fn invitation_mail_failure_includes_compensating_revoke_failure() {
        let invitation_id = InvitationId::new();
        let mail_only = invitation_mail_failure("smtp unavailable", invitation_id, None);
        assert_eq!(
            mail_only,
            TenancyServiceError::Mail("smtp unavailable".to_owned())
        );

        let both = invitation_mail_failure(
            "smtp unavailable",
            invitation_id,
            Some("database unavailable".to_owned()),
        );
        let TenancyServiceError::Mail(message) = both else {
            panic!("expected Mail error, got {both:?}");
        };
        assert!(message.contains("smtp unavailable"), "{message}");
        assert!(message.contains(&invitation_id.to_string()), "{message}");
        assert!(message.contains("database unavailable"), "{message}");
        assert!(message.contains("may still be active"), "{message}");
    }
}
