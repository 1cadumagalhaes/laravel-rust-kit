//! Accounts, actors, tenant context, RLS transactions, cache keys, and Reverb channels.
//!
//! `UserId` and `AccountId` are UUIDv7 newtypes with transparent serde and a
//! `string` TypeScript contract. [`ActorContext`] is the authenticated request
//! actor; [`TenantContext`] is the resolved active account for a request or job.

use std::collections::BTreeSet;
use std::fmt;
use std::str::FromStr;
use std::time::Duration;

use laravel::http::StatusCode;
use serde::{Deserialize, Deserializer, Serialize, Serializer, de};
use ts_rs::TS;
use uuid::Uuid;

#[cfg(feature = "postgres")]
use laravel::db;

use crate::i18n::{IsoDateTime, LocaleContext};
use crate::inertia::AuthUserDto;

/// Errors from tenancy parsing and channel validation.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum TenancyError {
    /// A tenant identifier is empty or malformed.
    #[error("invalid identifier: {0}")]
    InvalidId(String),
    /// An account kind string is not `personal` or `organization`.
    #[error("invalid account kind `{0}`")]
    InvalidAccountKind(String),
    /// An account role string is empty, whitespace, or invalid.
    #[error("invalid account role `{0}`")]
    InvalidRole(String),
    /// A Reverb channel topic is empty or contains unsupported characters.
    #[error("invalid broadcast channel topic `{0}`")]
    InvalidChannelTopic(String),
}

/// A user identifier (UUIDv7).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct UserId(pub Uuid);

// The `TS` impl is written by hand rather than derived: `#[derive(TS)]` cannot
// parse `#[serde(transparent)]`, and every `#[ts(type = "string")]` the derive
// would emit costs a `ts-rs` parse warning at build time.
impl TS for UserId {
    type WithoutGenerics = Self;
    type OptionInnerType = Self;

    fn name(_: &ts_rs::Config) -> String {
        String::from("string")
    }

    fn inline(cfg: &ts_rs::Config) -> String {
        <Self as TS>::name(cfg)
    }
}

impl UserId {
    /// Generate a fresh UUIDv7 user identifier.
    #[must_use]
    pub fn new() -> Self {
        Self(Uuid::now_v7())
    }

    /// Wrap an existing UUID.
    #[must_use]
    pub const fn from_uuid(value: Uuid) -> Self {
        Self(value)
    }

    /// The underlying UUID.
    #[must_use]
    pub const fn as_uuid(&self) -> Uuid {
        self.0
    }

    /// Parse a UUID string into a user identifier.
    ///
    /// # Errors
    ///
    /// Returns the `uuid` parse error when `value` is not a valid UUID.
    pub fn parse(value: &str) -> Result<Self, uuid::Error> {
        value.parse::<Uuid>().map(Self)
    }
}

impl Default for UserId {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Display for UserId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

impl FromStr for UserId {
    type Err = uuid::Error;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::parse(value)
    }
}

impl From<Uuid> for UserId {
    fn from(value: Uuid) -> Self {
        Self(value)
    }
}

impl From<UserId> for Uuid {
    fn from(value: UserId) -> Self {
        value.0
    }
}

/// An account identifier (UUIDv7).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct AccountId(pub Uuid);

// Hand-written for the same reason as [`UserId`]: no `ts-rs` serde warning.
impl TS for AccountId {
    type WithoutGenerics = Self;
    type OptionInnerType = Self;

    fn name(_: &ts_rs::Config) -> String {
        String::from("string")
    }

    fn inline(cfg: &ts_rs::Config) -> String {
        <Self as TS>::name(cfg)
    }
}

impl AccountId {
    /// Generate a fresh UUIDv7 account identifier.
    #[must_use]
    pub fn new() -> Self {
        Self(Uuid::now_v7())
    }

    /// Wrap an existing UUID.
    #[must_use]
    pub const fn from_uuid(value: Uuid) -> Self {
        Self(value)
    }

    /// The underlying UUID.
    #[must_use]
    pub const fn as_uuid(&self) -> Uuid {
        self.0
    }

    /// Parse a UUID string into an account identifier.
    ///
    /// # Errors
    ///
    /// Returns the `uuid` parse error when `value` is not a valid UUID.
    pub fn parse(value: &str) -> Result<Self, uuid::Error> {
        value.parse::<Uuid>().map(Self)
    }
}

impl Default for AccountId {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Display for AccountId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

impl FromStr for AccountId {
    type Err = uuid::Error;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::parse(value)
    }
}

impl From<Uuid> for AccountId {
    fn from(value: Uuid) -> Self {
        Self(value)
    }
}

impl From<AccountId> for Uuid {
    fn from(value: AccountId) -> Self {
        value.0
    }
}

/// Which account shapes a generated application allows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export_to = "AccountMode.ts")]
pub enum AccountMode {
    /// Every user gets one personal account; organizations and invitations are rejected.
    PersonalOnly,
    /// Signup skips the personal account; users create organizations and invite members.
    OrganizationsOnly,
    /// Personal account on signup plus any number of organizations.
    Both,
}

impl AccountMode {
    /// Whether an explicit personal account is created during signup.
    #[must_use]
    pub const fn creates_personal_account(self) -> bool {
        matches!(self, Self::PersonalOnly | Self::Both)
    }

    /// Whether organization creation is allowed.
    #[must_use]
    pub const fn allows_organizations(self) -> bool {
        !matches!(self, Self::PersonalOnly)
    }

    /// Whether invitations may be created or accepted.
    #[must_use]
    pub const fn allows_invitations(self) -> bool {
        !matches!(self, Self::PersonalOnly)
    }
}

/// The kind of an account, matching the `accounts.kind` CHECK constraint.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export_to = "AccountKind.ts")]
pub enum AccountKind {
    /// A personal account owned by one user.
    Personal,
    /// An organization account with members.
    Organization,
}

impl AccountKind {
    /// The database/string representation.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Personal => "personal",
            Self::Organization => "organization",
        }
    }
}

impl fmt::Display for AccountKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for AccountKind {
    type Err = TenancyError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value.trim() {
            "personal" => Ok(Self::Personal),
            "organization" => Ok(Self::Organization),
            other => Err(TenancyError::InvalidAccountKind(other.to_owned())),
        }
    }
}

/// A member's role within an account, including custom slugs.
#[derive(Debug, Clone, PartialEq, Eq, Hash, TS)]
#[ts(
    export_to = "AccountRole.ts",
    type = "\"owner\" | \"admin\" | \"member\" | (string & {})"
)]
pub enum AccountRole {
    /// Full control of the account.
    Owner,
    /// Administrative control below the owner.
    Admin,
    /// Standard member.
    Member,
    /// Application-defined custom role slug.
    Custom(String),
}

impl AccountRole {
    /// The flat string representation.
    #[must_use]
    pub fn as_str(&self) -> &str {
        match self {
            Self::Owner => "owner",
            Self::Admin => "admin",
            Self::Member => "member",
            Self::Custom(role) => role.as_str(),
        }
    }
}

impl fmt::Display for AccountRole {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for AccountRole {
    type Err = TenancyError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let trimmed = value.trim();
        if trimmed.is_empty() || trimmed.chars().any(char::is_whitespace) {
            return Err(TenancyError::InvalidRole(value.to_owned()));
        }
        match trimmed {
            "owner" => Ok(Self::Owner),
            "admin" => Ok(Self::Admin),
            "member" => Ok(Self::Member),
            custom => Ok(Self::Custom(custom.to_owned())),
        }
    }
}

impl Serialize for AccountRole {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for AccountRole {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct RoleVisitor;

        impl de::Visitor<'_> for RoleVisitor {
            type Value = AccountRole;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("an account role string")
            }

            fn visit_str<E: de::Error>(self, value: &str) -> Result<Self::Value, E> {
                AccountRole::from_str(value).map_err(E::custom)
            }

            fn visit_string<E: de::Error>(self, value: String) -> Result<Self::Value, E> {
                AccountRole::from_str(&value).map_err(E::custom)
            }
        }

        deserializer.deserialize_str(RoleVisitor)
    }
}

/// The authenticated request actor and their permissions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActorContext {
    /// Signed-in user, or `None` for an anonymous request.
    pub user_id: Option<UserId>,
    /// Display name.
    pub name: String,
    /// E-mail address.
    pub email: String,
    /// When the e-mail address was verified.
    pub email_verified_at: Option<IsoDateTime>,
    /// Active account selected for this request.
    pub active_account_id: Option<AccountId>,
    /// Kind of the active account.
    pub active_account_kind: Option<AccountKind>,
    /// Role of the actor in the active account.
    pub active_role: Option<AccountRole>,
    /// Permission keys held by the actor.
    pub permissions: BTreeSet<String>,
    /// Locale and timezone preferences.
    pub locale: LocaleContext,
    /// Whether the actor may bypass account-level tenancy as platform admin.
    pub is_platform_admin: bool,
}

impl Default for ActorContext {
    fn default() -> Self {
        Self::anonymous()
    }
}

impl ActorContext {
    /// An actor with no identity and no permissions.
    #[must_use]
    pub fn anonymous() -> Self {
        Self {
            user_id: None,
            name: "Anonymous".to_owned(),
            email: String::new(),
            email_verified_at: None,
            active_account_id: None,
            active_account_kind: None,
            active_role: None,
            permissions: BTreeSet::new(),
            locale: LocaleContext::default(),
            is_platform_admin: false,
        }
    }

    /// An authenticated actor with the given identity and no permissions yet.
    #[must_use]
    pub fn authenticated(
        user_id: UserId,
        name: impl Into<String>,
        email: impl Into<String>,
    ) -> Self {
        Self {
            user_id: Some(user_id),
            name: name.into(),
            email: email.into(),
            ..Self::anonymous()
        }
    }

    /// Attach the active account and role for the request.
    #[must_use]
    pub fn with_active_account(
        mut self,
        account_id: AccountId,
        kind: AccountKind,
        role: AccountRole,
    ) -> Self {
        self.active_account_id = Some(account_id);
        self.active_account_kind = Some(kind);
        self.active_role = Some(role);
        self
    }

    /// Add permissions to the actor.
    #[must_use]
    pub fn with_permissions(
        mut self,
        permissions: impl IntoIterator<Item = impl Into<String>>,
    ) -> Self {
        self.permissions
            .extend(permissions.into_iter().map(Into::into));
        self
    }

    /// Set the actor's locale and timezone preferences.
    #[must_use]
    pub fn with_locale(mut self, locale: LocaleContext) -> Self {
        self.locale = locale;
        self
    }

    /// Mark the actor's e-mail as verified at `at`.
    #[must_use]
    pub fn with_email_verified_at(mut self, at: impl Into<Option<IsoDateTime>>) -> Self {
        self.email_verified_at = at.into();
        self
    }

    /// Mark the actor as a platform administrator.
    #[must_use]
    pub fn with_platform_admin(mut self) -> Self {
        self.is_platform_admin = true;
        self
    }

    /// Whether the actor is authenticated.
    #[must_use]
    pub fn is_authenticated(&self) -> bool {
        self.user_id.is_some()
    }

    /// Whether the actor holds `permission`. The wildcard `*` grants every permission.
    #[must_use]
    pub fn has_permission(&self, permission: &str) -> bool {
        self.permissions
            .iter()
            .any(|held| held == permission || held == "*")
    }

    /// Require `permission`, returning `403 Forbidden` when the actor lacks it.
    ///
    /// # Errors
    ///
    /// Returns a `403` Laravel error when the actor lacks the permission.
    pub fn require_permission(&self, permission: &str) -> laravel::Result<()> {
        if self.has_permission(permission) {
            Ok(())
        } else {
            Err(laravel::abort_with(
                StatusCode::FORBIDDEN,
                format!("missing permission `{permission}`"),
            ))
        }
    }

    /// Require platform-admin status, returning `403 Forbidden` otherwise.
    ///
    /// # Errors
    ///
    /// Returns a `403` Laravel error when the actor is not a platform admin.
    pub fn require_platform_admin(&self) -> laravel::Result<()> {
        if self.is_platform_admin {
            Ok(())
        } else {
            Err(laravel::abort_with(
                StatusCode::FORBIDDEN,
                "platform administrator access is required",
            ))
        }
    }

    /// The actor as the frontend auth DTO, or `None` when anonymous.
    #[must_use]
    pub fn to_auth_user_dto(&self) -> Option<AuthUserDto> {
        self.user_id.map(|id| AuthUserDto {
            id,
            name: self.name.clone(),
            email: self.email.clone(),
            email_verified_at: self.email_verified_at,
            is_platform_admin: self.is_platform_admin,
            permissions: self.permissions.iter().cloned().collect(),
        })
    }
}

/// The resolved active tenant for the current request or job.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TenantContext {
    /// Active account.
    pub account_id: AccountId,
    /// Signed-in user.
    pub user_id: UserId,
    /// Role in the active account.
    pub role: AccountRole,
}

/// Context key holding the typed [`TenantContext`].
pub const TENANT_CONTEXT_KEY: &str = "tenant";
/// Context key holding the string account identifier for logs and queued jobs.
pub const ACCOUNT_ID_CONTEXT_KEY: &str = "account_id";

/// Read the typed tenant context attached by middleware.
#[must_use]
pub fn current_tenant() -> Option<TenantContext> {
    laravel::context::get(TENANT_CONTEXT_KEY)
}

/// Read the string account identifier used for logs and propagated jobs.
#[must_use]
pub fn current_account_id() -> Option<String> {
    laravel::context::get(ACCOUNT_ID_CONTEXT_KEY)
}

/// The PostgreSQL setting that tenant-scoped RLS policies read.
pub const RLS_ACCOUNT_GUC: &str = "app.current_account_id";

/// Run `callback` inside a transaction on the default connection with the
/// transaction-local PostgreSQL setting `app.current_account_id`
/// ([`RLS_ACCOUNT_GUC`]) bound as a query parameter.
///
/// `set_config(key, value, true)` is used instead of `SET LOCAL` because
/// PostgreSQL does not accept bind parameters in `SET` statements. The helper
/// fails closed twice over:
///
/// 1. **Nested transactions.** `db::transaction` nests as `SAVEPOINT`, so a
///    call inside an existing tenant transaction runs inside the outer
///    transaction's GUC scope. Before binding anything, the helper reads
///    `current_setting(RLS_ACCOUNT_GUC, true)`: a non-empty value that differs
///    from `account_id` returns `500` immediately, so the savepoint rolls back
///    without ever clobbering the outer tenant scope (a plain `set_config`
///    would leak the inner tenant to the rest of the outer transaction). A
///    non-empty value equal to `account_id` is safely idempotent and proceeds.
/// 2. **Unverifiable scope.** When the setting is unset (a root transaction),
///    it binds `set_config` and checks PostgreSQL echoed the exact requested
///    tenant; a mismatch returns `500` and rolls back.
///
/// Because the check happens before `set_config` and the error rolls back to
/// the `SAVEPOINT`, the outer transaction keeps its tenant even when the nested
/// call is refused.
///
/// # Errors
///
/// Returns a Laravel error when the transaction fails, when a nested call asks
/// for a different tenant (`500 cross-tenant nested transaction is forbidden`),
/// when the tenant setting can't be verified, or when `callback` returns an
/// error.
#[cfg(feature = "postgres")]
pub async fn with_tenant_tx<T>(
    account_id: AccountId,
    callback: impl AsyncFnOnce(&mut laravel::db::Transaction<'_>) -> laravel::Result<T>,
) -> laravel::Result<T> {
    let tenant = account_id.to_string();

    db::transaction(async move |tx| {
        // Bind the setting name as a parameter: PostgreSQL takes the setting
        // name as a text expression, so no identifier interpolation is needed.
        let guc = RLS_ACCOUNT_GUC;
        let existing = db::query!(
            tx,
            "SELECT COALESCE(NULLIF(current_setting({guc}, true), ''), '')"
        )
        .scalar::<String>()
        .await?
        .unwrap_or_default();

        if !existing.is_empty() {
            if existing != tenant {
                // Checked before any `set_config`, so the enclosing tenant
                // scope survives this savepoint's rollback untouched.
                return Err(laravel::abort_with(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "cross-tenant nested transaction is forbidden",
                ));
            }
            // Same-tenant nesting: the setting is already what we need.
            return callback(tx).await;
        }

        let applied = db::query!(tx, "SELECT set_config({guc}, {tenant}, true)")
            .scalar::<String>()
            .await?;

        if applied.as_deref() != Some(tenant.as_str()) {
            return Err(laravel::abort_with(
                StatusCode::INTERNAL_SERVER_ERROR,
                "the transaction tenant scope could not be verified",
            ));
        }

        callback(tx).await
    })
    .await
}

/// Build the tenant-scoped cache key `acct:{account_id}:{key}`.
#[must_use]
pub fn tenant_cache_key(account_id: AccountId, key: &str) -> String {
    format!("acct:{account_id}:{key}")
}

/// Read a value for `account_id` from the default cache store.
///
/// # Errors
///
/// Returns the cache store error when the read fails or the cached value is
/// not valid JSON for `T`.
pub async fn tenant_cache_get<T: serde::de::DeserializeOwned>(
    account_id: AccountId,
    key: &str,
) -> laravel::Result<Option<T>> {
    laravel::cache::get(&tenant_cache_key(account_id, key)).await
}

/// Write a value for `account_id` to the default cache store.
///
/// # Errors
///
/// Returns the cache store error when the write fails.
pub async fn tenant_cache_put(
    account_id: AccountId,
    key: &str,
    value: impl Serialize,
    ttl: Duration,
) -> laravel::Result<()> {
    laravel::cache::put(&tenant_cache_key(account_id, key), value, ttl).await
}

/// Forget a tenant-scoped cache key.
///
/// # Errors
///
/// Returns the cache store error when the delete fails.
pub async fn tenant_cache_forget(account_id: AccountId, key: &str) -> laravel::Result<bool> {
    laravel::cache::forget(&tenant_cache_key(account_id, key)).await
}

fn valid_channel_topic(topic: &str) -> bool {
    !topic.is_empty()
        && topic
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"_.,=@;-".contains(&byte))
}

/// The logical Reverb channel name `account.{account_id}.{topic}`.
///
/// # Errors
///
/// Returns [`TenancyError::InvalidChannelTopic`] when `topic` is empty,
/// contains whitespace or control characters, or includes characters outside
/// `[A-Za-z0-9_.,=@;-]`.
pub fn account_channel_logical_name(
    account_id: AccountId,
    topic: &str,
) -> Result<String, TenancyError> {
    if !valid_channel_topic(topic) {
        return Err(TenancyError::InvalidChannelTopic(topic.to_owned()));
    }
    Ok(format!("account.{account_id}.{topic}"))
}

/// The private wire channel name `private-account.{account_id}.{topic}`.
///
/// # Errors
///
/// Returns [`TenancyError::InvalidChannelTopic`] when `topic` is invalid.
pub fn account_private_channel_name(
    account_id: AccountId,
    topic: &str,
) -> Result<String, TenancyError> {
    let logical = account_channel_logical_name(account_id, topic)?;
    Ok(format!("private-{logical}"))
}

/// Build the private [`Channel`](laravel::broadcast::Channel) for an account topic.
///
/// `Channel::private` takes the logical name without its `private-` prefix and
/// prepends that prefix when the channel is serialized, so the wire name equals
/// [`account_private_channel_name`] while [`Channel::name`] returns the logical
/// name.
///
/// # Errors
///
/// Returns a `400` Laravel error when `topic` is invalid, or the broadcast
/// channel error when the resulting name exceeds the provider's length limit.
pub fn account_private_channel(
    account_id: AccountId,
    topic: &str,
) -> laravel::Result<laravel::broadcast::Channel> {
    let logical = account_channel_logical_name(account_id, topic)
        .map_err(|error| laravel::Error::new(StatusCode::BAD_REQUEST, error))?;
    laravel::broadcast::Channel::private(logical)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn user_and_account_ids_are_uuidv7_and_roundtrip() {
        let user = UserId::new();
        assert_eq!(user.as_uuid().get_version_num(), 7);
        assert_eq!(UserId::parse(&user.to_string()).unwrap(), user);
        assert_eq!(user.to_string().parse::<UserId>().unwrap(), user);
        let user_json = serde_json::to_string(&user).unwrap();
        assert_eq!(user_json, format!("\"{user}\""));
        assert_eq!(serde_json::from_str::<UserId>(&user_json).unwrap(), user);

        let account = AccountId::new();
        assert_eq!(account.as_uuid().get_version_num(), 7);
        assert_eq!(AccountId::parse(&account.to_string()).unwrap(), account);
        let account_json = serde_json::to_string(&account).unwrap();
        assert_eq!(account_json, format!("\"{account}\""));
        assert_eq!(
            serde_json::from_str::<AccountId>(&account_json).unwrap(),
            account
        );

        let uuid = Uuid::now_v7();
        assert_eq!(UserId::from(uuid).as_uuid(), uuid);
        assert_eq!(Uuid::from(AccountId::from(uuid)), uuid);
        assert!(UserId::parse("not-a-uuid").is_err());
        assert!(AccountId::parse("not-a-uuid").is_err());
    }

    #[test]
    fn account_mode_and_kind_behaviour_matches_serde() {
        assert_eq!(serde_json::to_string(&AccountMode::PersonalOnly).unwrap(), "\"personal_only\"");
        assert_eq!(serde_json::to_string(&AccountMode::OrganizationsOnly).unwrap(), "\"organizations_only\"");
        assert_eq!(serde_json::to_string(&AccountMode::Both).unwrap(), "\"both\"");

        assert!(AccountMode::PersonalOnly.creates_personal_account());
        assert!(!AccountMode::PersonalOnly.allows_organizations());
        assert!(!AccountMode::PersonalOnly.allows_invitations());
        assert!(!AccountMode::OrganizationsOnly.creates_personal_account());
        assert!(AccountMode::OrganizationsOnly.allows_organizations());
        assert!(AccountMode::Both.creates_personal_account());
        assert!(AccountMode::Both.allows_organizations());

        assert_eq!(AccountKind::Personal.as_str(), "personal");
        assert_eq!(AccountKind::Organization.as_str(), "organization");
        assert_eq!(serde_json::to_string(&AccountKind::Organization).unwrap(), "\"organization\"");
        assert_eq!("personal".parse::<AccountKind>().unwrap(), AccountKind::Personal);
        assert_eq!(
            "bogus".parse::<AccountKind>(),
            Err(TenancyError::InvalidAccountKind("bogus".to_owned()))
        );
    }

    #[test]
    fn account_role_serde_and_validation() {
        assert_eq!(serde_json::to_string(&AccountRole::Owner).unwrap(), "\"owner\"");
        assert_eq!(serde_json::to_string(&AccountRole::Admin).unwrap(), "\"admin\"");
        assert_eq!(serde_json::to_string(&AccountRole::Member).unwrap(), "\"member\"");
        assert_eq!(
            serde_json::to_string(&AccountRole::Custom("auditor".to_owned())).unwrap(),
            "\"auditor\""
        );
        assert_eq!(serde_json::from_str::<AccountRole>("\"owner\"").unwrap(), AccountRole::Owner);
        assert_eq!(
            serde_json::from_str::<AccountRole>("\"auditor\"").unwrap(),
            AccountRole::Custom("auditor".to_owned())
        );
        assert_eq!(
            serde_json::from_str::<AccountRole>("\"  auditor \"").unwrap(),
            AccountRole::Custom("auditor".to_owned())
        );

        assert!(serde_json::from_str::<AccountRole>("\"\"").is_err());
        assert!(serde_json::from_str::<AccountRole>("\"   \"").is_err());
        assert!("   ".parse::<AccountRole>().is_err());
        assert!("".parse::<AccountRole>().is_err());
        assert_eq!("admin".parse::<AccountRole>().unwrap(), AccountRole::Admin);
        assert_eq!("auditor".parse::<AccountRole>().unwrap(), AccountRole::Custom("auditor".to_owned()));
        assert_eq!(AccountRole::Custom("auditor".to_owned()).to_string(), "auditor");
        assert_eq!(AccountRole::Owner.to_string(), "owner");
    }

    #[test]
    fn actor_context_permissions_and_dto() {
        let anonymous = ActorContext::anonymous();
        assert!(!anonymous.is_authenticated());
        assert!(anonymous.to_auth_user_dto().is_none());
        assert!(!anonymous.has_permission("notes.view"));
        let err = anonymous.require_permission("notes.view").unwrap_err();
        assert_eq!(err.status(), StatusCode::FORBIDDEN);
        let err = anonymous.require_platform_admin().unwrap_err();
        assert_eq!(err.status(), StatusCode::FORBIDDEN);

        let user_id = UserId::new();
        let account_id = AccountId::new();
        let verified_at = IsoDateTime::now();
        let actor = ActorContext::authenticated(user_id, "Ada", "ada@example.test")
            .with_active_account(account_id, AccountKind::Organization, AccountRole::Admin)
            .with_permissions(["notes.view", "notes.create"])
            .with_locale(LocaleContext::new("pt-BR", "en", "America/Sao_Paulo"))
            .with_email_verified_at(verified_at);
        assert!(actor.is_authenticated());
        assert!(actor.has_permission("notes.view"));
        assert!(!actor.has_permission("billing.manage"));
        assert!(actor.require_permission("notes.view").is_ok());
        assert_eq!(
            actor.require_permission("billing.manage").unwrap_err().status(),
            StatusCode::FORBIDDEN
        );
        assert_eq!(
            actor.require_platform_admin().unwrap_err().status(),
            StatusCode::FORBIDDEN
        );

        let dto = actor.to_auth_user_dto().unwrap();
        assert_eq!(dto.id, user_id);
        assert_eq!(dto.name, "Ada");
        assert_eq!(dto.email, "ada@example.test");
        assert_eq!(dto.email_verified_at, Some(verified_at));
        assert!(!dto.is_platform_admin);
        assert_eq!(dto.permissions, vec!["notes.create", "notes.view"]);

        let wildcard = actor
            .with_permissions(["*"])
            .with_platform_admin();
        assert!(wildcard.has_permission("anything.at.all"));
        assert!(wildcard.require_permission("anything.at.all").is_ok());
        assert!(wildcard.require_platform_admin().is_ok());
        assert!(wildcard.to_auth_user_dto().unwrap().is_platform_admin);
    }

    #[test]
    fn tenant_cache_key_uses_account_prefix() {
        let account_id = AccountId::from_uuid(
            "0192f0c4-7d1a-7c3e-9f1b-2b2d7a1e5c44".parse().unwrap(),
        );
        assert_eq!(
            tenant_cache_key(account_id, "dashboard.stats"),
            "acct:0192f0c4-7d1a-7c3e-9f1b-2b2d7a1e5c44:dashboard.stats"
        );
    }

    #[test]
    fn broadcast_channel_names_and_validation() {
        let account_id = AccountId::from_uuid(
            "0192f0c4-7d1a-7c3e-9f1b-2b2d7a1e5c44".parse().unwrap(),
        );
        assert_eq!(
            account_channel_logical_name(account_id, "notifications").unwrap(),
            format!("account.{account_id}.notifications")
        );
        let private_name = account_private_channel_name(account_id, "notifications").unwrap();
        assert_eq!(
            private_name,
            format!("private-account.{account_id}.notifications")
        );

        let channel = account_private_channel(account_id, "notifications").unwrap();
        assert_eq!(channel.kind(), laravel::broadcast::ChannelKind::Private);
        // `Channel::name()` returns the logical name without its `private-`
        // prefix; `account_private_channel_name` is the prefixed wire name.
        assert_eq!(
            channel.name(),
            format!("account.{account_id}.notifications")
        );
        assert_eq!(
            format!("private-{}", channel.name()),
            private_name
        );

        for invalid in ["", "bad topic", "bad:topic", "bad/topic", "bad\ntopic", "café"] {
            assert!(account_channel_logical_name(account_id, invalid).is_err(), "{invalid:?}");
            assert!(account_private_channel_name(account_id, invalid).is_err(), "{invalid:?}");
            let error = account_private_channel(account_id, invalid).unwrap_err();
            assert_eq!(error.status(), StatusCode::BAD_REQUEST);
        }
    }
}
