//! API key domain types and the service orchestrating creation, listing,
//! revocation, and bearer authentication.

use std::collections::BTreeSet;
use std::fmt;

use kit_core::i18n::IsoDateTime;
use kit_core::tenancy::{AccountId, ActorContext, TenantContext, UserId};
use serde::{Deserialize, Serialize};

use crate::key::{
    ApiKeyEnvironment, ApiKeyId, CreatedApiKey, GeneratedApiKey, SecretApiKey, generate_api_key,
    parse_api_key, validate_key_name, validate_scope, validate_scopes, verify_key_hash,
};
use crate::principal::{DEFAULT_PERMISSION_GUARD, intersect_permissions};
use crate::rate_limit::RateLimitConfig;
use crate::ApiError;

/// Configuration for the API key module.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApiConfig {
    /// Rate limit settings.
    pub rate_limit: RateLimitConfig,
    /// Minimum interval in seconds between `last_used_at` writes.
    pub last_used_throttle_secs: u64,
    /// RBAC guard queried when resolving the key owner's live permissions.
    pub permission_guard: String,
    /// Default environment for newly created keys.
    pub default_environment: ApiKeyEnvironment,
    /// Title emitted in the OpenAPI document.
    pub api_title: String,
    /// Version emitted in the OpenAPI document.
    pub api_version: String,
}

impl Default for ApiConfig {
    fn default() -> Self {
        Self {
            rate_limit: RateLimitConfig::default(),
            last_used_throttle_secs: 60,
            permission_guard: DEFAULT_PERMISSION_GUARD.to_owned(),
            default_environment: ApiKeyEnvironment::Test,
            api_title: "API".to_owned(),
            api_version: "1.0.0".to_owned(),
        }
    }
}

impl ApiConfig {
    /// Validate configuration invariants.
    ///
    /// # Errors
    ///
    /// Returns [`ApiError::Validation`] when rate limits or throttle values are
    /// invalid.
    pub fn validate(&self) -> Result<(), ApiError> {
        self.rate_limit.validate()?;
        if self.last_used_throttle_secs > i64::MAX.unsigned_abs() {
            return Err(ApiError::Validation(
                "last_used_throttle_secs exceeds the supported range".to_owned(),
            ));
        }
        Ok(())
    }
}

/// Stored API key metadata returned by service methods.
///
/// Never contains the key hash or plaintext secret.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApiKeyRecord {
    /// Key identifier.
    pub id: ApiKeyId,
    /// Owning account.
    pub account_id: AccountId,
    /// User that created the key.
    pub created_by_user_id: UserId,
    /// Display name.
    pub name: String,
    /// Environment scope.
    pub environment: ApiKeyEnvironment,
    /// Visible key prefix.
    pub key_prefix: String,
    /// Validated, sorted scopes.
    pub scopes: Vec<String>,
    /// Optional per-key rate limit override.
    pub rate_limit_per_minute: Option<u32>,
    /// Optional expiration instant.
    pub expires_at: Option<IsoDateTime>,
    /// Last authenticated use.
    pub last_used_at: Option<IsoDateTime>,
    /// Revocation instant.
    pub revoked_at: Option<IsoDateTime>,
    /// User that revoked the key.
    pub revoked_by_user_id: Option<UserId>,
    /// Creation instant.
    pub created_at: IsoDateTime,
    /// Last update instant.
    pub updated_at: IsoDateTime,
}

/// Input for [`ApiKeyService::create_key`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CreateApiKeyInput {
    /// Display name.
    pub name: String,
    /// Environment scope.
    pub environment: ApiKeyEnvironment,
    /// Requested scopes.
    pub scopes: Vec<String>,
    /// Optional per-key rate limit override.
    pub rate_limit_per_minute: Option<u32>,
    /// Optional expiration instant.
    pub expires_at: Option<IsoDateTime>,
}

/// Result of authenticating a bearer API key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthenticatedApiKey {
    /// Key identifier.
    pub api_key_id: ApiKeyId,
    /// Owning account.
    pub account_id: AccountId,
    /// User that created the key.
    pub created_by_user_id: UserId,
    /// Visible key prefix.
    pub key_prefix: String,
    /// Environment scope.
    pub environment: ApiKeyEnvironment,
    /// Scopes declared on the key.
    pub scopes: BTreeSet<String>,
    /// Intersection of the owner's live permissions and key scopes.
    pub effective_permissions: BTreeSet<String>,
    /// Optional per-key rate limit override.
    pub rate_limit_per_minute: Option<u32>,
    /// Strictly account-scoped actor (never platform admin).
    pub actor: ActorContext,
    /// Tenant context for the key's account.
    pub tenant: TenantContext,
}

fn parse_scopes_json(value: &serde_json::Value) -> Result<Vec<String>, ApiError> {
    let array = value.as_array().ok_or_else(|| {
        ApiError::Internal("stored api key scopes are not an array".to_owned())
    })?;
    if array.is_empty() {
        return Err(ApiError::Internal(
            "stored api key has no scopes".to_owned(),
        ));
    }
    let mut scopes = Vec::with_capacity(array.len());
    for item in array {
        let Some(scope) = item.as_str() else {
            return Err(ApiError::Internal(
                "stored api key scope is not a string".to_owned(),
            ));
        };
        let validated = validate_scope(scope)
            .map_err(|_| ApiError::Internal("stored api key scope is invalid".to_owned()))?;
        scopes.push(validated);
    }
    scopes.sort();
    scopes.dedup();
    Ok(scopes)
}

fn require_actor(
    actor: &ActorContext,
    permission: &str,
) -> Result<(AccountId, UserId), ApiError> {
    let Some(user_id) = actor.user_id else {
        return Err(ApiError::Unauthorized(
            "authentication required".to_owned(),
        ));
    };
    if !actor.is_authenticated() {
        return Err(ApiError::Unauthorized(
            "authentication required".to_owned(),
        ));
    }
    let Some(account_id) = actor.active_account_id else {
        return Err(ApiError::Forbidden(
            "an active account is required".to_owned(),
        ));
    };
    if !actor.has_permission(permission) {
        return Err(ApiError::Forbidden(format!(
            "missing permission `{permission}`"
        )));
    }
    Ok((account_id, user_id))
}

#[cfg(feature = "postgres")]
use std::sync::Arc;

#[cfg(feature = "postgres")]
use async_trait::async_trait;
#[cfg(feature = "postgres")]
use kit_core::extensions::{AuditEvent, AuditRegistry};
#[cfg(feature = "postgres")]
use kit_core::tenancy::with_tenant_tx;
#[cfg(feature = "postgres")]
use laravel::db;
#[cfg(feature = "postgres")]
use uuid::Uuid;

#[cfg(feature = "postgres")]
use crate::principal::AccountPrincipalResolver;
#[cfg(feature = "postgres")]
use crate::rate_limit::RateLimiter;

/// Stored key material used during bearer authentication (internal only).
#[cfg(feature = "postgres")]
#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(feature = "postgres", derive(db::FromRow))]
pub(crate) struct StoredApiKey {
    pub(crate) id: Uuid,
    pub(crate) account_id: Uuid,
    pub(crate) created_by_user_id: Uuid,
    pub(crate) environment: String,
    pub(crate) key_prefix: String,
    pub(crate) key_hash: String,
    pub(crate) scopes: serde_json::Value,
    pub(crate) rate_limit_per_minute: Option<i32>,
    pub(crate) expires_at: Option<jiff::Timestamp>,
    pub(crate) last_used_at: Option<jiff::Timestamp>,
    pub(crate) revoked_at: Option<jiff::Timestamp>,
}

#[cfg(feature = "postgres")]
impl fmt::Debug for StoredApiKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("StoredApiKey")
            .field("id", &self.id)
            .field("account_id", &self.account_id)
            .field("created_by_user_id", &self.created_by_user_id)
            .field("environment", &self.environment)
            .field("key_prefix", &self.key_prefix)
            .field("key_hash", &"[redacted]")
            .field("scopes", &self.scopes)
            .field("rate_limit_per_minute", &self.rate_limit_per_minute)
            .field("expires_at", &self.expires_at)
            .field("last_used_at", &self.last_used_at)
            .field("revoked_at", &self.revoked_at)
            .finish()
    }
}

/// Internal authentication lookup store, isolated so tests can exercise the
/// service and middleware without a live database.
#[cfg(feature = "postgres")]
#[async_trait]
pub(crate) trait ApiKeyAuthStore: Send + Sync {
    async fn find_by_prefix(&self, key_prefix: &str) -> Result<Option<StoredApiKey>, ApiError>;

    async fn touch_last_used(
        &self,
        account_id: AccountId,
        key_id: ApiKeyId,
        cutoff: jiff::Timestamp,
    ) -> Result<(), ApiError>;
}

#[cfg(feature = "postgres")]
#[derive(Debug, Clone, Copy, Default)]
struct PostgresApiKeyAuthStore;

#[cfg(feature = "postgres")]
#[async_trait]
impl ApiKeyAuthStore for PostgresApiKeyAuthStore {
    async fn find_by_prefix(&self, key_prefix: &str) -> Result<Option<StoredApiKey>, ApiError> {
        let prefix = key_prefix.to_owned();
        db::query!(
            "SELECT id, account_id, created_by_user_id, environment, key_prefix, key_hash, \
                    scopes, rate_limit_per_minute, expires_at, last_used_at, revoked_at \
             FROM api_resolve_key_by_prefix({prefix})"
        )
        .select_one_as::<StoredApiKey>()
        .await
        .map_err(|error| ApiError::Database(error.to_string()))
    }

    async fn touch_last_used(
        &self,
        account_id: AccountId,
        key_id: ApiKeyId,
        cutoff: jiff::Timestamp,
    ) -> Result<(), ApiError> {
        let account_uuid = account_id.as_uuid();
        let key_uuid = key_id.as_uuid();
        with_tenant_tx(account_id, async move |tx| {
            db::query!(
                tx,
                "UPDATE public.api_keys \
                 SET last_used_at = now(), updated_at = now() \
                 WHERE id = {key_uuid} \
                   AND account_id = {account_uuid} \
                   AND revoked_at IS NULL \
                   AND (last_used_at IS NULL OR last_used_at <= {cutoff})"
            )
            .statement()
            .await?;
            Ok(())
        })
        .await
        .map_err(|error| ApiError::Database(error.to_string()))
    }
}

#[cfg(feature = "postgres")]
#[derive(Debug, db::FromRow)]
struct ApiKeyRow {
    id: Uuid,
    account_id: Uuid,
    created_by_user_id: Uuid,
    name: String,
    environment: String,
    key_prefix: String,
    scopes: serde_json::Value,
    rate_limit_per_minute: Option<i32>,
    expires_at: Option<jiff::Timestamp>,
    last_used_at: Option<jiff::Timestamp>,
    revoked_at: Option<jiff::Timestamp>,
    revoked_by_user_id: Option<Uuid>,
    created_at: jiff::Timestamp,
    updated_at: jiff::Timestamp,
}

#[cfg(feature = "postgres")]
impl TryFrom<ApiKeyRow> for ApiKeyRecord {
    type Error = ApiError;

    fn try_from(row: ApiKeyRow) -> Result<Self, Self::Error> {
        let environment = row
            .environment
            .parse::<ApiKeyEnvironment>()
            .map_err(|_| ApiError::Internal("stored api key environment is invalid".to_owned()))?;
        let scopes = parse_scopes_json(&row.scopes)?;
        let rate_limit_per_minute = match row.rate_limit_per_minute {
            None => None,
            Some(value) => Some(u32::try_from(value).map_err(|_| {
                ApiError::Internal("stored api key rate limit is invalid".to_owned())
            })?),
        };
        Ok(Self {
            id: ApiKeyId::from_uuid(row.id),
            account_id: AccountId::from_uuid(row.account_id),
            created_by_user_id: UserId::from_uuid(row.created_by_user_id),
            name: row.name,
            environment,
            key_prefix: row.key_prefix,
            scopes,
            rate_limit_per_minute,
            expires_at: row.expires_at.map(IsoDateTime::from_timestamp),
            last_used_at: row.last_used_at.map(IsoDateTime::from_timestamp),
            revoked_at: row.revoked_at.map(IsoDateTime::from_timestamp),
            revoked_by_user_id: row.revoked_by_user_id.map(UserId::from_uuid),
            created_at: IsoDateTime::from_timestamp(row.created_at),
            updated_at: IsoDateTime::from_timestamp(row.updated_at),
        })
    }
}

/// API key management and bearer authentication service.
#[cfg(feature = "postgres")]
#[derive(Clone)]
pub struct ApiKeyService {
    config: ApiConfig,
    principal_resolver: Arc<dyn AccountPrincipalResolver>,
    rate_limiter: Arc<dyn RateLimiter>,
    audit: Option<AuditRegistry>,
    auth_store: Arc<dyn ApiKeyAuthStore>,
}

#[cfg(feature = "postgres")]
impl fmt::Debug for ApiKeyService {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ApiKeyService")
            .field("config", &self.config)
            .field("audit_enabled", &self.audit.is_some())
            .finish_non_exhaustive()
    }
}

#[cfg(feature = "postgres")]
impl ApiKeyService {
    /// Create a service with PostgreSQL-backed key authentication storage.
    #[must_use]
    pub fn new(
        config: ApiConfig,
        principal_resolver: Arc<dyn AccountPrincipalResolver>,
        rate_limiter: Arc<dyn RateLimiter>,
    ) -> Self {
        Self {
            config,
            principal_resolver,
            rate_limiter,
            audit: None,
            auth_store: Arc::new(PostgresApiKeyAuthStore),
        }
    }

    /// Attach an audit registry used to dispatch API key lifecycle events.
    #[must_use]
    pub fn with_audit_registry(mut self, audit: AuditRegistry) -> Self {
        self.audit = Some(audit);
        self
    }

    /// Replace the internal authentication store. Test-only hook.
    #[cfg(test)]
    pub(crate) fn with_auth_store_for_tests(mut self, store: Arc<dyn ApiKeyAuthStore>) -> Self {
        self.auth_store = store;
        self
    }

    /// Service configuration.
    #[must_use]
    pub const fn config(&self) -> &ApiConfig {
        &self.config
    }

    /// Configured rate limiter.
    #[must_use]
    pub fn rate_limiter(&self) -> &dyn RateLimiter {
        self.rate_limiter.as_ref()
    }

    /// Configured principal resolver.
    #[must_use]
    pub fn principal_resolver(&self) -> &dyn AccountPrincipalResolver {
        self.principal_resolver.as_ref()
    }

    /// Create a new API key for the actor's active account.
    ///
    /// Enforces `api_keys.manage`, validates the name/scopes/limits/expiry,
    /// rejects scopes the actor does not currently hold, stores only the hash,
    /// and returns the plaintext once.
    ///
    /// # Errors
    ///
    /// Returns [`ApiError::Unauthorized`], [`ApiError::Forbidden`],
    /// [`ApiError::Validation`], [`ApiError::Crypto`], or
    /// [`ApiError::Database`] on failure.
    pub async fn create_key(
        &self,
        actor: &ActorContext,
        input: CreateApiKeyInput,
    ) -> Result<CreatedApiKey, ApiError> {
        self.config.validate()?;
        let (account_id, user_id) = require_actor(actor, crate::provider::PERMISSION_MANAGE)?;

        let name = validate_key_name(&input.name)?;
        let scopes = validate_scopes(&input.scopes)?;

        // Anti-escalation: every requested scope must be held live by the actor.
        for scope in &scopes {
            if !actor.has_permission(scope) {
                return Err(ApiError::Forbidden(
                    "requested scope exceeds the actor's permissions".to_owned(),
                ));
            }
        }

        if let Some(limit) = input.rate_limit_per_minute {
            if limit == 0 || limit > self.config.rate_limit.max_key_limit {
                return Err(ApiError::Validation(format!(
                    "rate limit must be between 1 and {}",
                    self.config.rate_limit.max_key_limit
                )));
            }
            i32::try_from(limit).map_err(|_| {
                ApiError::Validation("rate limit exceeds supported range".to_owned())
            })?;
        }

        if let Some(expires_at) = input.expires_at
            && expires_at.as_timestamp() <= jiff::Timestamp::now()
        {
            return Err(ApiError::Validation(
                "expiration must be in the future".to_owned(),
            ));
        }

        let environment = input.environment;
        let GeneratedApiKey {
            plaintext_key,
            key_prefix,
            key_hash,
            ..
        } = generate_api_key(environment)?;

        let key_id = ApiKeyId::new();
        let key_uuid = key_id.as_uuid();
        let account_uuid = account_id.as_uuid();
        let user_uuid = user_id.as_uuid();
        let environment_str = environment.as_str().to_owned();
        let scopes_vec: Vec<String> = scopes.into_iter().collect();
        let scopes_json = serde_json::json!(scopes_vec);
        let rate_limit_i32 = input
            .rate_limit_per_minute
            .map(i32::try_from)
            .transpose()
            .map_err(|_| ApiError::Validation("rate limit exceeds supported range".to_owned()))?;
        let expires_at = input.expires_at.map(|value| value.as_timestamp());

        let row = with_tenant_tx(account_id, async move |tx| {
            db::query!(
                tx,
                "INSERT INTO public.api_keys \
                 (id, account_id, created_by_user_id, name, environment, key_prefix, key_hash, \
                  scopes, rate_limit_per_minute, expires_at) \
                 VALUES ({key_uuid}, {account_uuid}, {user_uuid}, {name}, {environment_str}, \
                         {key_prefix}, {key_hash}, {scopes_json}, {rate_limit_i32}, {expires_at}) \
                 RETURNING id, account_id, created_by_user_id, name, environment, key_prefix, \
                           scopes, rate_limit_per_minute, expires_at, last_used_at, revoked_at, \
                           revoked_by_user_id, created_at, updated_at"
            )
            .insert_returning_as::<ApiKeyRow>()
            .await
        })
        .await
        .map_err(|error| ApiError::Database(error.to_string()))?;

        let Some(row) = row else {
            return Err(ApiError::Internal(
                "api key insert returned no row".to_owned(),
            ));
        };
        let record = ApiKeyRecord::try_from(row)?;

        let metadata = serde_json::json!({
            "keyId": record.id.to_string(),
            "keyPrefix": &record.key_prefix,
            "environment": record.environment,
            "scopes": &record.scopes,
            "rateLimitPerMinute": record.rate_limit_per_minute,
            "expiresAt": record.expires_at.map(|value| value.to_rfc3339()),
        });
        self.emit_audit(
            "api_key.created",
            account_id,
            user_id,
            "api_key",
            record.id.to_string(),
            metadata,
        )
        .await;

        Ok(CreatedApiKey {
            api_key: record,
            plaintext_key,
        })
    }

    /// List API keys for the actor's active account, excluding hashes and
    /// plaintext secrets.
    ///
    /// # Errors
    ///
    /// Returns [`ApiError::Unauthorized`], [`ApiError::Forbidden`], or
    /// [`ApiError::Database`] on failure.
    pub async fn list_keys(&self, actor: &ActorContext) -> Result<Vec<ApiKeyRecord>, ApiError> {
        self.config.validate()?;
        let (account_id, _) = require_actor(actor, crate::provider::PERMISSION_READ)?;
        let account_uuid = account_id.as_uuid();

        let rows = with_tenant_tx(account_id, async move |tx| {
            db::query!(
                tx,
                "SELECT id, account_id, created_by_user_id, name, environment, key_prefix, \
                        scopes, rate_limit_per_minute, expires_at, last_used_at, revoked_at, \
                        revoked_by_user_id, created_at, updated_at \
                 FROM public.api_keys \
                 WHERE account_id = {account_uuid} \
                 ORDER BY created_at DESC, id DESC"
            )
            .select_as::<ApiKeyRow>()
            .await
        })
        .await
        .map_err(|error| ApiError::Database(error.to_string()))?;

        rows.into_iter().map(ApiKeyRecord::try_from).collect()
    }

    /// Revoke an API key in the actor's active account.
    ///
    /// # Errors
    ///
    /// Returns [`ApiError::Unauthorized`], [`ApiError::Forbidden`],
    /// [`ApiError::NotFound`], or [`ApiError::Database`] on failure.
    pub async fn revoke_key(
        &self,
        actor: &ActorContext,
        key_id: ApiKeyId,
    ) -> Result<ApiKeyRecord, ApiError> {
        self.config.validate()?;
        let (account_id, user_id) = require_actor(actor, crate::provider::PERMISSION_MANAGE)?;
        let account_uuid = account_id.as_uuid();
        let user_uuid = user_id.as_uuid();
        let key_uuid = key_id.as_uuid();

        let (row, newly_revoked) = with_tenant_tx(account_id, async move |tx| {
            let updated = db::query!(
                tx,
                "UPDATE public.api_keys \
                 SET revoked_at = now(), \
                     revoked_by_user_id = {user_uuid}, \
                     updated_at = now() \
                 WHERE id = {key_uuid} AND account_id = {account_uuid} AND revoked_at IS NULL \
                 RETURNING id, account_id, created_by_user_id, name, environment, key_prefix, \
                           scopes, rate_limit_per_minute, expires_at, last_used_at, revoked_at, \
                           revoked_by_user_id, created_at, updated_at"
            )
            .update_returning_as::<ApiKeyRow>()
            .await?;
            if let Some(row) = updated {
                return Ok::<_, laravel::Error>((Some(row), true));
            }
            let existing = db::query!(
                tx,
                "SELECT id, account_id, created_by_user_id, name, environment, key_prefix, \
                        scopes, rate_limit_per_minute, expires_at, last_used_at, revoked_at, \
                        revoked_by_user_id, created_at, updated_at \
                 FROM public.api_keys \
                 WHERE id = {key_uuid} AND account_id = {account_uuid}"
            )
            .select_one_as::<ApiKeyRow>()
            .await?;
            Ok((existing, false))
        })
        .await
        .map_err(|error| ApiError::Database(error.to_string()))?;

        let Some(row) = row else {
            return Err(ApiError::NotFound("api key not found".to_owned()));
        };
        let record = ApiKeyRecord::try_from(row)?;

        if newly_revoked {
            let metadata = serde_json::json!({
                "keyId": record.id.to_string(),
                "keyPrefix": &record.key_prefix,
            });
            self.emit_audit(
                "api_key.revoked",
                account_id,
                user_id,
                "api_key",
                record.id.to_string(),
                metadata,
            )
            .await;
        }

        Ok(record)
    }

    /// Authenticate a bearer token and build strictly account-scoped actor and
    /// tenant contexts.
    ///
    /// # Errors
    ///
    /// Returns [`ApiError::Unauthorized`] for malformed, unknown, revoked, or
    /// expired keys, [`ApiError::Forbidden`] for account mismatches or missing
    /// principal memberships, and [`ApiError::Database`]/[`ApiError::Internal`]
    /// on backend failure.
    pub async fn authenticate_bearer_token(
        &self,
        token: &str,
        requested_account_id: Option<AccountId>,
    ) -> Result<AuthenticatedApiKey, ApiError> {
        self.config.validate()?;
        let parsed = parse_api_key(token)
            .map_err(|_| ApiError::Unauthorized("invalid api key".to_owned()))?;

        let Some(stored) = self.auth_store.find_by_prefix(&parsed.key_prefix).await? else {
            return Err(ApiError::Unauthorized("invalid api key".to_owned()));
        };

        if !verify_key_hash(token, &stored.key_hash) {
            return Err(ApiError::Unauthorized("invalid api key".to_owned()));
        }

        if stored.revoked_at.is_some() {
            return Err(ApiError::Unauthorized("api key revoked".to_owned()));
        }

        if let Some(expires_at) = stored.expires_at
            && expires_at <= jiff::Timestamp::now()
        {
            return Err(ApiError::Unauthorized("api key expired".to_owned()));
        }

        let account_id = AccountId::from_uuid(stored.account_id);
        let created_by_user_id = UserId::from_uuid(stored.created_by_user_id);
        let key_id = ApiKeyId::from_uuid(stored.id);

        if let Some(requested) = requested_account_id
            && requested != account_id
        {
            return Err(ApiError::Forbidden(
                "cross-tenant account mismatch".to_owned(),
            ));
        }

        let stored_environment = stored
            .environment
            .parse::<ApiKeyEnvironment>()
            .map_err(|_| ApiError::Unauthorized("invalid api key".to_owned()))?;
        if stored_environment != parsed.environment {
            return Err(ApiError::Unauthorized("invalid api key".to_owned()));
        }

        let Some(principal) = self
            .principal_resolver
            .resolve_principal(created_by_user_id, account_id)
            .await?
        else {
            return Err(ApiError::Forbidden(
                "api key owner is not a member of this account".to_owned(),
            ));
        };
        if principal.user_id != created_by_user_id || principal.account_id != account_id {
            return Err(ApiError::Forbidden(
                "api key owner membership mismatch".to_owned(),
            ));
        }

        let key_scopes: BTreeSet<String> = parse_scopes_json(&stored.scopes)?.into_iter().collect();
        let effective_permissions = intersect_permissions(&principal.permissions, &key_scopes);

        let rate_limit_per_minute = match stored.rate_limit_per_minute {
            None => None,
            Some(value) => Some(u32::try_from(value).map_err(|_| {
                ApiError::Internal("stored api key rate limit is invalid".to_owned())
            })?),
        };

        let now = jiff::Timestamp::now();
        let throttle_secs = i64::try_from(self.config.last_used_throttle_secs)
            .unwrap_or(i64::MAX);
        let cutoff = now
            .checked_sub(jiff::SignedDuration::from_secs(throttle_secs))
            .unwrap_or(now);
        let should_touch = match stored.last_used_at {
            None => true,
            Some(last_used) => last_used <= cutoff,
        };
        if should_touch {
            self.auth_store
                .touch_last_used(account_id, key_id, cutoff)
                .await?;
        }

        // Never propagate `principal.is_platform_admin`: API keys are strictly
        // account-scoped regardless of the owner's platform role.
        let actor = ActorContext::authenticated(
            principal.user_id,
            principal.name.clone(),
            principal.email.clone(),
        )
        .with_email_verified_at(principal.email_verified_at)
        .with_locale(principal.locale.clone())
        .with_active_account(
            principal.account_id,
            principal.account_kind,
            principal.role.clone(),
        )
        .with_permissions(effective_permissions.iter().cloned());

        let tenant = TenantContext {
            account_id,
            user_id: created_by_user_id,
            role: principal.role,
        };

        Ok(AuthenticatedApiKey {
            api_key_id: key_id,
            account_id,
            created_by_user_id,
            key_prefix: stored.key_prefix,
            environment: stored_environment,
            scopes: key_scopes,
            effective_permissions,
            rate_limit_per_minute,
            actor,
            tenant,
        })
    }

    async fn emit_audit(
        &self,
        action: &str,
        account_id: AccountId,
        actor_id: UserId,
        target_type: &str,
        target_id: String,
        metadata: serde_json::Value,
    ) {
        let Some(registry) = &self.audit else {
            return;
        };
        let mut event = AuditEvent::new(action, metadata);
        event.account_id = Some(account_id);
        event.actor_id = Some(actor_id);
        event.target_type = Some(target_type.to_owned());
        event.target_id = Some(target_id);
        if let Err(error) = registry.dispatch(&event).await {
            tracing::warn!(action = %action, error = %error, "api audit dispatch failed");
        }
    }
}

/// Plaintext secret helper re-export for service callers.
impl CreatedApiKey {
    /// The plaintext secret returned once at creation, wrapped in
    /// [`SecretApiKey`].
    #[must_use]
    pub fn secret(&self) -> &SecretApiKey {
        &self.plaintext_key
    }
}

#[cfg(all(test, feature = "postgres"))]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex};

    use kit_core::i18n::LocaleContext;
    use kit_core::tenancy::{AccountKind, AccountRole};
    use serde_json::json;

    use super::*;
    use crate::principal::{ResolvedPrincipal, StaticPrincipalResolver};
    use crate::rate_limit::InMemoryRateLimiter;

    #[derive(Debug, Default)]
    struct FakeAuthStore {
        keys: Mutex<Vec<StoredApiKey>>,
        touches: AtomicUsize,
    }

    impl FakeAuthStore {
        fn with_key(self, key: StoredApiKey) -> Self {
            self.insert(key);
            self
        }

        fn insert(&self, key: StoredApiKey) {
            self.keys
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .push(key);
        }

        fn touch_count(&self) -> usize {
            self.touches.load(Ordering::SeqCst)
        }
    }

    #[async_trait]
    impl ApiKeyAuthStore for FakeAuthStore {
        async fn find_by_prefix(
            &self,
            key_prefix: &str,
        ) -> Result<Option<StoredApiKey>, ApiError> {
            Ok(self
                .keys
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .iter()
                .find(|key| key.key_prefix == key_prefix)
                .cloned())
        }

        async fn touch_last_used(
            &self,
            _account_id: AccountId,
            _key_id: ApiKeyId,
            _cutoff: jiff::Timestamp,
        ) -> Result<(), ApiError> {
            self.touches.fetch_add(1, Ordering::SeqCst);
            Ok(())
        }
    }

    fn principal_for(
        user_id: UserId,
        account_id: AccountId,
        permissions: &[&str],
    ) -> ResolvedPrincipal {
        ResolvedPrincipal {
            user_id,
            name: "Ada Lovelace".to_owned(),
            email: "ada@example.test".to_owned(),
            email_verified_at: None,
            locale: LocaleContext::default(),
            account_id,
            account_kind: AccountKind::Organization,
            role: AccountRole::Owner,
            permissions: permissions.iter().map(|value| (*value).to_owned()).collect(),
            is_platform_admin: true,
        }
    }

    fn actor_with(account_id: AccountId, permissions: &[&str]) -> ActorContext {
        let user_id = UserId::new();
        ActorContext::authenticated(user_id, "Actor", "actor@example.test")
            .with_active_account(account_id, AccountKind::Organization, AccountRole::Owner)
            .with_permissions(permissions.iter().map(|value| (*value).to_owned()))
    }

    fn configured_service(
        resolver: Arc<StaticPrincipalResolver>,
        store: Arc<FakeAuthStore>,
    ) -> ApiKeyService {
        let config = ApiConfig {
            rate_limit: RateLimitConfig {
                default_key_limit: 5,
                max_key_limit: 10,
                account_limit: 20,
                window_secs: 60,
            },
            ..ApiConfig::default()
        };
        let limiter = Arc::new(InMemoryRateLimiter::new(config.rate_limit.clone()));
        ApiKeyService::new(config, resolver, limiter).with_auth_store_for_tests(store)
    }

    fn stored_key_for(
        account_id: AccountId,
        user_id: UserId,
        environment: ApiKeyEnvironment,
    ) -> (StoredApiKey, String) {
        let generated = generate_api_key(environment).unwrap();
        let plaintext = generated.plaintext_key.expose_secret().to_owned();
        let key = StoredApiKey {
            id: ApiKeyId::new().as_uuid(),
            account_id: account_id.as_uuid(),
            created_by_user_id: user_id.as_uuid(),
            environment: environment.as_str().to_owned(),
            key_prefix: generated.key_prefix,
            key_hash: generated.key_hash,
            scopes: json!(["api_keys.read", "notes.write"]),
            rate_limit_per_minute: None,
            expires_at: None,
            last_used_at: None,
            revoked_at: None,
        };
        (key, plaintext)
    }

    #[test]
    fn config_defaults_and_validation() {
        let config = ApiConfig::default();
        assert_eq!(config.last_used_throttle_secs, 60);
        assert_eq!(config.permission_guard, "web");
        assert_eq!(config.default_environment, ApiKeyEnvironment::Test);
        assert_eq!(config.api_title, "API");
        assert_eq!(config.api_version, "1.0.0");
        assert!(config.validate().is_ok());

        let invalid = ApiConfig {
            rate_limit: RateLimitConfig {
                window_secs: 0,
                ..RateLimitConfig::default()
            },
            ..ApiConfig::default()
        };
        assert!(matches!(invalid.validate(), Err(ApiError::Validation(_))));
    }

    #[tokio::test]
    async fn create_key_enforces_auth_account_permission_and_validation() {
        let resolver = Arc::new(StaticPrincipalResolver::new());
        let store = Arc::new(FakeAuthStore::default());
        let service = configured_service(resolver, store);
        let account_id = AccountId::new();
        let input = || CreateApiKeyInput {
            name: "CI key".to_owned(),
            environment: ApiKeyEnvironment::Test,
            scopes: vec!["api_keys.read".to_owned()],
            rate_limit_per_minute: None,
            expires_at: None,
        };

        let anonymous = ActorContext::anonymous();
        assert!(matches!(
            service.create_key(&anonymous, input()).await,
            Err(ApiError::Unauthorized(_))
        ));

        let no_account = ActorContext::authenticated(UserId::new(), "A", "a@example.test")
            .with_permissions(["api_keys.manage"]);
        assert!(matches!(
            service.create_key(&no_account, input()).await,
            Err(ApiError::Forbidden(_))
        ));

        let no_manage = actor_with(account_id, &["api_keys.read"]);
        assert!(matches!(
            service.create_key(&no_manage, input()).await,
            Err(ApiError::Forbidden(_))
        ));

        let allowed = actor_with(account_id, &["api_keys.manage", "api_keys.read"]);

        let mut bad_name = input();
        bad_name.name = "   ".to_owned();
        assert!(matches!(
            service.create_key(&allowed, bad_name).await,
            Err(ApiError::Validation(_))
        ));

        let mut empty_scopes = input();
        empty_scopes.scopes = Vec::new();
        assert!(matches!(
            service.create_key(&allowed, empty_scopes).await,
            Err(ApiError::Validation(_))
        ));

        let mut wildcard = input();
        wildcard.scopes = vec!["*".to_owned()];
        assert!(matches!(
            service.create_key(&allowed, wildcard).await,
            Err(ApiError::Validation(_))
        ));

        let mut malformed_scope = input();
        malformed_scope.scopes = vec!["api_keys".to_owned()];
        assert!(matches!(
            service.create_key(&allowed, malformed_scope).await,
            Err(ApiError::Validation(_))
        ));

        let mut zero_limit = input();
        zero_limit.rate_limit_per_minute = Some(0);
        assert!(matches!(
            service.create_key(&allowed, zero_limit).await,
            Err(ApiError::Validation(_))
        ));

        let mut high_limit = input();
        high_limit.rate_limit_per_minute = Some(11);
        assert!(matches!(
            service.create_key(&allowed, high_limit).await,
            Err(ApiError::Validation(_))
        ));

        let mut past_expiry = input();
        past_expiry.expires_at = Some(IsoDateTime::from_timestamp(
            jiff::Timestamp::now() - jiff::SignedDuration::from_secs(60),
        ));
        assert!(matches!(
            service.create_key(&allowed, past_expiry).await,
            Err(ApiError::Validation(_))
        ));
    }

    #[tokio::test]
    async fn create_key_rejects_scope_escalation_above_actor_permissions() {
        let resolver = Arc::new(StaticPrincipalResolver::new());
        let store = Arc::new(FakeAuthStore::default());
        let service = configured_service(resolver, store);
        let account_id = AccountId::new();
        let actor = actor_with(
            account_id,
            &["api_keys.manage", "api_keys.read", "notes.write"],
        );

        let escalated = CreateApiKeyInput {
            name: "Escalated".to_owned(),
            environment: ApiKeyEnvironment::Live,
            scopes: vec!["api_keys.read".to_owned(), "billing.manage".to_owned()],
            rate_limit_per_minute: None,
            expires_at: None,
        };
        assert!(matches!(
            service.create_key(&actor, escalated).await,
            Err(ApiError::Forbidden(_))
        ));

        let two_valid = CreateApiKeyInput {
            name: "Mixed".to_owned(),
            environment: ApiKeyEnvironment::Test,
            scopes: vec![
                "api_keys.read".to_owned(),
                "notes.write".to_owned(),
                "billing.read".to_owned(),
            ],
            rate_limit_per_minute: None,
            expires_at: None,
        };
        assert!(matches!(
            service.create_key(&actor, two_valid).await,
            Err(ApiError::Forbidden(_))
        ));
    }

    #[tokio::test]
    async fn list_and_revoke_require_permissions_before_touching_db() {
        let resolver = Arc::new(StaticPrincipalResolver::new());
        let store = Arc::new(FakeAuthStore::default());
        let service = configured_service(resolver, store);
        let account_id = AccountId::new();
        let anonymous = ActorContext::anonymous();
        assert!(matches!(
            service.list_keys(&anonymous).await,
            Err(ApiError::Unauthorized(_))
        ));
        let no_account = ActorContext::authenticated(UserId::new(), "A", "a@example.test")
            .with_permissions(["api_keys.read", "api_keys.manage"]);
        assert!(matches!(
            service.list_keys(&no_account).await,
            Err(ApiError::Forbidden(_))
        ));
        let reader = actor_with(account_id, &["api_keys.read"]);
        assert!(matches!(
            service.revoke_key(&reader, ApiKeyId::new()).await,
            Err(ApiError::Forbidden(_))
        ));
    }

    #[tokio::test]
    async fn authenticate_rejects_malformed_wrong_revoked_expired_and_mismatched() {
        let account_id = AccountId::new();
        let other_account = AccountId::new();
        let user_id = UserId::new();
        let resolver = Arc::new(
            StaticPrincipalResolver::new().with_principal(principal_for(
                user_id,
                account_id,
                &["api_keys.read", "notes.write"],
            )),
        );
        let (stored, plaintext) =
            stored_key_for(account_id, user_id, ApiKeyEnvironment::Live);
        let store = Arc::new(FakeAuthStore::default().with_key(stored.clone()));
        let service = configured_service(resolver, store);

        assert!(matches!(
            service.authenticate_bearer_token("not-a-key", None).await,
            Err(ApiError::Unauthorized(_))
        ));
        assert!(matches!(
            service
                .authenticate_bearer_token(&plaintext.replace("krk_live_", "krk_test_"), None)
                .await,
            Err(ApiError::Unauthorized(_))
        ));

        // Wrong secret with a matching prefix.
        let wrong_secret = format!(
            "{}_0000000000000000000000000000000000000000000000000000000000000000",
            stored.key_prefix
        );
        assert!(matches!(
            service.authenticate_bearer_token(&wrong_secret, None).await,
            Err(ApiError::Unauthorized(_))
        ));

        // Cross-tenant account mismatch.
        assert!(matches!(
            service
                .authenticate_bearer_token(&plaintext, Some(other_account))
                .await,
            Err(ApiError::Forbidden(_))
        ));

        // Revoked.
        let mut revoked = stored.clone();
        revoked.revoked_at = Some(jiff::Timestamp::now());
        let revoked_store = Arc::new(FakeAuthStore::default().with_key(revoked));
        let revoked_service = configured_service(
            Arc::new(
                StaticPrincipalResolver::new()
                    .with_principal(principal_for(user_id, account_id, &["api_keys.read"])),
            ),
            revoked_store,
        );
        assert!(matches!(
            revoked_service
                .authenticate_bearer_token(&plaintext, None)
                .await,
            Err(ApiError::Unauthorized(_))
        ));

        // Expired.
        let mut expired = stored;
        expired.expires_at =
            Some(jiff::Timestamp::now() - jiff::SignedDuration::from_secs(1));
        let expired_store = Arc::new(FakeAuthStore::default().with_key(expired));
        let expired_service = configured_service(
            Arc::new(
                StaticPrincipalResolver::new()
                    .with_principal(principal_for(user_id, account_id, &["api_keys.read"])),
            ),
            expired_store,
        );
        assert!(matches!(
            expired_service
                .authenticate_bearer_token(&plaintext, None)
                .await,
            Err(ApiError::Unauthorized(_))
        ));
    }

    #[tokio::test]
    async fn authenticate_requires_live_principal_membership() {
        let account_id = AccountId::new();
        let user_id = UserId::new();
        let resolver = Arc::new(StaticPrincipalResolver::new());
        let (stored, plaintext) =
            stored_key_for(account_id, user_id, ApiKeyEnvironment::Test);
        let store = Arc::new(FakeAuthStore::default().with_key(stored));
        let service = configured_service(resolver, store);
        assert!(matches!(
            service
                .authenticate_bearer_token(&plaintext, Some(account_id))
                .await,
            Err(ApiError::Forbidden(_))
        ));
    }

    #[tokio::test]
    async fn authenticate_intersects_permissions_strips_wildcard_and_never_escalates_platform_admin()
    {
        let account_id = AccountId::new();
        let user_id = UserId::new();
        let resolver = Arc::new(
            StaticPrincipalResolver::new().with_principal(principal_for(
                user_id,
                account_id,
                &["*", "api_keys.read", "billing.read"],
            )),
        );
        let (stored, plaintext) =
            stored_key_for(account_id, user_id, ApiKeyEnvironment::Live);
        let store = Arc::new(FakeAuthStore::default().with_key(stored));
        let service = configured_service(resolver, store);

        let authenticated = service
            .authenticate_bearer_token(&plaintext, Some(account_id))
            .await
            .unwrap();
        assert_eq!(authenticated.account_id, account_id);
        assert_eq!(authenticated.created_by_user_id, user_id);
        assert_eq!(authenticated.api_key_id.as_uuid().get_version_num(), 7);
        assert_eq!(
            authenticated.effective_permissions,
            ["api_keys.read".to_owned()].into_iter().collect::<BTreeSet<_>>()
        );
        assert!(!authenticated.effective_permissions.contains("*"));
        assert!(!authenticated.actor.has_permission("*"));
        assert!(!authenticated.actor.is_platform_admin);
        assert!(!authenticated.actor.has_permission("billing.read"));
        assert!(authenticated.actor.has_permission("api_keys.read"));
        assert!(!authenticated.actor.has_permission("notes.write"));
        assert_eq!(authenticated.actor.active_account_id, Some(account_id));
        assert_eq!(authenticated.tenant.account_id, account_id);
        assert_eq!(authenticated.tenant.user_id, user_id);
        assert_eq!(authenticated.environment, ApiKeyEnvironment::Live);
        assert!(!authenticated.key_prefix.is_empty());
    }

    #[tokio::test]
    async fn last_used_touch_is_throttled() {
        let account_id = AccountId::new();
        let user_id = UserId::new();
        let resolver = Arc::new(
            StaticPrincipalResolver::new().with_principal(principal_for(
                user_id,
                account_id,
                &["api_keys.read"],
            )),
        );

        let (fresh, plaintext) = stored_key_for(account_id, user_id, ApiKeyEnvironment::Test);
        let store = Arc::new(FakeAuthStore::default().with_key(fresh));
        let service = configured_service(resolver.clone(), store.clone());
        service
            .authenticate_bearer_token(&plaintext, None)
            .await
            .unwrap();
        assert_eq!(store.touch_count(), 1);

        let (mut recent, plaintext_recent) =
            stored_key_for(account_id, user_id, ApiKeyEnvironment::Test);
        recent.last_used_at = Some(jiff::Timestamp::now());
        let recent_store = Arc::new(FakeAuthStore::default().with_key(recent));
        let recent_service = configured_service(resolver.clone(), recent_store.clone());
        recent_service
            .authenticate_bearer_token(&plaintext_recent, None)
            .await
            .unwrap();
        assert_eq!(recent_store.touch_count(), 0);

        let (mut stale, plaintext_stale) =
            stored_key_for(account_id, user_id, ApiKeyEnvironment::Test);
        stale.last_used_at = Some(
            jiff::Timestamp::now() - jiff::SignedDuration::from_secs(3600),
        );
        let stale_store = Arc::new(FakeAuthStore::default().with_key(stale));
        let stale_service = configured_service(resolver, stale_store.clone());
        stale_service
            .authenticate_bearer_token(&plaintext_stale, None)
            .await
            .unwrap();
        assert_eq!(stale_store.touch_count(), 1);
    }

    #[test]
    fn parse_scopes_json_rejects_invalid_stored_values() {
        assert_eq!(
            parse_scopes_json(&json!(["b.read", "a.read", "a.read"])).unwrap(),
            vec!["a.read".to_owned(), "b.read".to_owned()]
        );
        for invalid in [json!([]), json!("a.b"), json!([1]), json!(["*"]), json!(["bad"])] {
            assert!(matches!(
                parse_scopes_json(&invalid),
                Err(ApiError::Internal(_))
            ));
        }
    }
}
