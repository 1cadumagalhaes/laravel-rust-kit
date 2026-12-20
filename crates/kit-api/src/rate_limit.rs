//! Fixed-window rate limiting for API keys and accounts.
//!
//! Both the per-key and per-account buckets are checked before either is
//! incremented (in-memory) or incremented inside one transaction that rolls
//! back when the second bucket is exhausted (PostgreSQL), so a denied request
//! never burns the remaining bucket's quota.

use std::collections::BTreeMap;
use std::sync::Mutex;

use async_trait::async_trait;
use kit_core::tenancy::AccountId;
use laravel::http::Response;
use serde::{Deserialize, Serialize};

use crate::key::ApiKeyId;
use crate::ApiError;

/// Configuration for API key and account rate limits.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RateLimitConfig {
    /// Default per-key requests per window.
    pub default_key_limit: u32,
    /// Hard ceiling for per-key overrides.
    pub max_key_limit: u32,
    /// Requests per window shared by all keys of an account.
    pub account_limit: u32,
    /// Fixed window length in seconds.
    pub window_secs: u64,
}

impl Default for RateLimitConfig {
    fn default() -> Self {
        Self {
            default_key_limit: 60,
            max_key_limit: 600,
            account_limit: 300,
            window_secs: 60,
        }
    }
}

impl RateLimitConfig {
    /// Validate that limits and window are positive and ordered.
    ///
    /// # Errors
    ///
    /// Returns [`ApiError::Validation`] when a limit or window is zero, or when
    /// `default_key_limit` exceeds `max_key_limit`.
    pub fn validate(&self) -> Result<(), ApiError> {
        if self.default_key_limit == 0 {
            return Err(ApiError::Validation(
                "default_key_limit must be greater than zero".to_owned(),
            ));
        }
        if self.max_key_limit == 0 {
            return Err(ApiError::Validation(
                "max_key_limit must be greater than zero".to_owned(),
            ));
        }
        if self.account_limit == 0 {
            return Err(ApiError::Validation(
                "account_limit must be greater than zero".to_owned(),
            ));
        }
        if self.window_secs == 0 {
            return Err(ApiError::Validation(
                "window_secs must be greater than zero".to_owned(),
            ));
        }
        if self.default_key_limit > self.max_key_limit {
            return Err(ApiError::Validation(
                "default_key_limit must not exceed max_key_limit".to_owned(),
            ));
        }
        Ok(())
    }
}

/// Which bucket produced a rate limit decision.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RateLimitScope {
    /// Per-API-key bucket.
    Key,
    /// Per-account bucket.
    Account,
}

/// Input for a rate limit check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RateLimitRequest {
    /// Account owning the key.
    pub account_id: AccountId,
    /// Key being used.
    pub key_id: ApiKeyId,
    /// Optional per-key limit override.
    pub key_limit_override: Option<u32>,
    /// Current time as Unix epoch seconds.
    pub now_epoch_secs: u64,
}

/// Result of a rate limit check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RateLimitDecision {
    /// Whether the request is allowed.
    pub allowed: bool,
    /// Effective limit of the deciding bucket.
    pub limit: u32,
    /// Remaining requests in the current window.
    pub remaining: u32,
    /// Epoch second when the current window resets.
    pub reset_epoch_secs: u64,
    /// Seconds to wait before retrying when rejected.
    pub retry_after_secs: Option<u64>,
    /// Bucket that produced the decision.
    pub scope: RateLimitScope,
}

/// Fixed-window counter backend.
#[async_trait]
pub trait RateLimiter: Send + Sync {
    /// Check the key and account buckets and consume quota only if both allow
    /// the request.
    ///
    /// # Errors
    ///
    /// Returns [`ApiError::Database`] or [`ApiError::Internal`] on backend
    /// failure, or [`ApiError::Validation`] if the configured limits are
    /// invalid.
    async fn check_and_consume(
        &self,
        request: RateLimitRequest,
    ) -> Result<RateLimitDecision, ApiError>;
}

fn window_bounds(now_epoch_secs: u64, window_secs: u64) -> (u64, u64) {
    let window_start = (now_epoch_secs / window_secs) * window_secs;
    (window_start, window_start.saturating_add(window_secs))
}

fn effective_key_limit(
    config: &RateLimitConfig,
    override_limit: Option<u32>,
) -> Result<u32, ApiError> {
    if override_limit == Some(0) {
        return Err(ApiError::Validation(
            "key_limit_override must be greater than zero".to_owned(),
        ));
    }
    Ok(override_limit
        .unwrap_or(config.default_key_limit)
        .min(config.max_key_limit))
}

fn allowed_decision(
    limit: u32,
    count: u32,
    reset_epoch_secs: u64,
    scope: RateLimitScope,
) -> RateLimitDecision {
    RateLimitDecision {
        allowed: true,
        limit,
        remaining: limit.saturating_sub(count),
        reset_epoch_secs,
        retry_after_secs: None,
        scope,
    }
}

fn denied_decision(
    limit: u32,
    reset_epoch_secs: u64,
    now_epoch_secs: u64,
    scope: RateLimitScope,
) -> RateLimitDecision {
    RateLimitDecision {
        allowed: false,
        limit,
        remaining: 0,
        reset_epoch_secs,
        retry_after_secs: Some(reset_epoch_secs.saturating_sub(now_epoch_secs).max(1)),
        scope,
    }
}

fn tighter_allowed(key: RateLimitDecision, account: RateLimitDecision) -> RateLimitDecision {
    if account.remaining < key.remaining {
        account
    } else {
        key
    }
}

/// In-memory fixed-window limiter for tests and single-process deployments.
#[derive(Debug)]
pub struct InMemoryRateLimiter {
    config: RateLimitConfig,
    buckets: Mutex<BTreeMap<(String, u64, u64), u32>>,
}

impl InMemoryRateLimiter {
    /// Build a limiter with the given configuration.
    pub fn new(config: RateLimitConfig) -> Self {
        Self {
            config,
            buckets: Mutex::new(BTreeMap::new()),
        }
    }

    /// The limiter's configuration.
    #[must_use]
    pub const fn config(&self) -> &RateLimitConfig {
        &self.config
    }

    fn key_bucket(account_id: AccountId, key_id: ApiKeyId) -> String {
        format!("key:{account_id}:{key_id}")
    }

    fn account_bucket(account_id: AccountId) -> String {
        format!("acct:{account_id}")
    }

    fn count(buckets: &BTreeMap<(String, u64, u64), u32>, bucket: &str, start: u64, secs: u64) -> u32 {
        buckets
            .get(&(bucket.to_owned(), start, secs))
            .copied()
            .unwrap_or(0)
    }
}

#[async_trait]
impl RateLimiter for InMemoryRateLimiter {
    async fn check_and_consume(
        &self,
        request: RateLimitRequest,
    ) -> Result<RateLimitDecision, ApiError> {
        self.config.validate()?;
        let secs = self.config.window_secs;
        let (window_start, reset_epoch_secs) = window_bounds(request.now_epoch_secs, secs);
        let key_limit = effective_key_limit(&self.config, request.key_limit_override)?;
        let account_limit = self.config.account_limit;

        let key_bucket = Self::key_bucket(request.account_id, request.key_id);
        let account_bucket = Self::account_bucket(request.account_id);

        let mut buckets = self
            .buckets
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        buckets.retain(|(_, start, secs), _| start.saturating_add(*secs) > request.now_epoch_secs);

        let key_count = Self::count(&buckets, &key_bucket, window_start, secs);
        let account_count = Self::count(&buckets, &account_bucket, window_start, secs);

        let key_exceeded = key_count >= key_limit;
        let account_exceeded = account_count >= account_limit;

        if key_exceeded || account_exceeded {
            let key_denied = denied_decision(
                key_limit,
                reset_epoch_secs,
                request.now_epoch_secs,
                RateLimitScope::Key,
            );
            let account_denied = denied_decision(
                account_limit,
                reset_epoch_secs,
                request.now_epoch_secs,
                RateLimitScope::Account,
            );
            let decision = match (key_exceeded, account_exceeded) {
                (true, false) => key_denied,
                (false, true) => account_denied,
                (true, true) => {
                    if key_denied.remaining <= account_denied.remaining {
                        key_denied
                    } else {
                        account_denied
                    }
                }
                (false, false) => unreachable!("handled above"),
            };
            return Ok(decision);
        }

        let new_key_count = key_count + 1;
        let new_account_count = account_count + 1;
        buckets.insert((key_bucket, window_start, secs), new_key_count);
        buckets.insert((account_bucket, window_start, secs), new_account_count);

        let key_decision = allowed_decision(
            key_limit,
            new_key_count,
            reset_epoch_secs,
            RateLimitScope::Key,
        );
        let account_decision = allowed_decision(
            account_limit,
            new_account_count,
            reset_epoch_secs,
            RateLimitScope::Account,
        );
        Ok(tighter_allowed(key_decision, account_decision))
    }
}

/// PostgreSQL-backed fixed-window limiter using one tenant-scoped transaction
/// for both buckets.
#[cfg(feature = "postgres")]
#[derive(Debug, Clone)]
pub struct PostgresRateLimiter {
    config: RateLimitConfig,
}

#[cfg(feature = "postgres")]
impl PostgresRateLimiter {
    /// Build a PostgreSQL limiter with the given configuration.
    pub fn new(config: RateLimitConfig) -> Self {
        Self { config }
    }

    /// The limiter's configuration.
    #[must_use]
    pub const fn config(&self) -> &RateLimitConfig {
        &self.config
    }
}

#[cfg(feature = "postgres")]
impl Default for PostgresRateLimiter {
    fn default() -> Self {
        Self::new(RateLimitConfig::default())
    }
}

#[cfg(feature = "postgres")]
#[derive(Debug)]
struct RollbackDenied {
    decision: RateLimitDecision,
}

#[cfg(feature = "postgres")]
impl std::fmt::Display for RollbackDenied {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "rate limit denied: {:?}", self.decision)
    }
}

#[cfg(feature = "postgres")]
impl std::error::Error for RollbackDenied {}

#[cfg(feature = "postgres")]
#[async_trait]
impl RateLimiter for PostgresRateLimiter {
    async fn check_and_consume(
        &self,
        request: RateLimitRequest,
    ) -> Result<RateLimitDecision, ApiError> {
        use kit_core::tenancy::with_tenant_tx;
        use laravel::db;

        self.config.validate()?;
        let secs = self.config.window_secs;
        let (window_start, reset_epoch_secs) = window_bounds(request.now_epoch_secs, secs);
        let key_limit = effective_key_limit(&self.config, request.key_limit_override)?;
        let account_limit = self.config.account_limit;

        let account_uuid = request.account_id.as_uuid();
        let key_bucket = format!("key:{}", request.key_id);
        let account_bucket = format!("acct:{}", request.account_id);
        let key_limit_i32 = i32::try_from(key_limit).map_err(|_| {
            ApiError::Validation("key rate limit exceeds INTEGER range".to_owned())
        })?;
        let account_limit_i32 = i32::try_from(account_limit).map_err(|_| {
            ApiError::Validation("account rate limit exceeds INTEGER range".to_owned())
        })?;
        let window_secs_i32 = i32::try_from(secs)
            .map_err(|_| ApiError::Validation("rate limit window exceeds INTEGER range".to_owned()))?;
        let window_start_i64 = i64::try_from(window_start)
            .map_err(|_| ApiError::Validation("rate limit window epoch overflow".to_owned()))?;
        let now_epoch = request.now_epoch_secs;

        let outcome = with_tenant_tx(request.account_id, async move |tx| {
            let key_count = db::query!(
                tx,
                "INSERT INTO api_key_rate_limits \
                 (bucket_key, account_id, window_start_epoch, window_secs, request_count, updated_at) \
                 VALUES ({key_bucket}, {account_uuid}, {window_start_i64}, {window_secs_i32}, 1, now()) \
                 ON CONFLICT (bucket_key, window_start_epoch, window_secs) DO UPDATE \
                 SET request_count = api_key_rate_limits.request_count + 1, updated_at = now() \
                 WHERE api_key_rate_limits.request_count < {key_limit_i32} \
                 RETURNING request_count"
            )
            .insert_returning()
            .await?;

            let key_count = match key_count {
                Some(row) => row.try_get::<i32>(0)?,
                None => {
                    let decision = denied_decision(
                        key_limit,
                        reset_epoch_secs,
                        now_epoch,
                        RateLimitScope::Key,
                    );
                    return Err(laravel::Error::from(RollbackDenied { decision }));
                }
            };

            let account_count = db::query!(
                tx,
                "INSERT INTO api_key_rate_limits \
                 (bucket_key, account_id, window_start_epoch, window_secs, request_count, updated_at) \
                 VALUES ({account_bucket}, {account_uuid}, {window_start_i64}, {window_secs_i32}, 1, now()) \
                 ON CONFLICT (bucket_key, window_start_epoch, window_secs) DO UPDATE \
                 SET request_count = api_key_rate_limits.request_count + 1, updated_at = now() \
                 WHERE api_key_rate_limits.request_count < {account_limit_i32} \
                 RETURNING request_count"
            )
            .insert_returning()
            .await?;

            let account_count = match account_count {
                Some(row) => row.try_get::<i32>(0)?,
                None => {
                    let decision = denied_decision(
                        account_limit,
                        reset_epoch_secs,
                        now_epoch,
                        RateLimitScope::Account,
                    );
                    // Abort the transaction so the per-key increment above is
                    // rolled back; a denied request must not burn key quota.
                    return Err(laravel::Error::from(RollbackDenied { decision }));
                }
            };

            let key_decision = allowed_decision(
                key_limit,
                u32::try_from(key_count).unwrap_or(key_limit),
                reset_epoch_secs,
                RateLimitScope::Key,
            );
            let account_decision = allowed_decision(
                account_limit,
                u32::try_from(account_count).unwrap_or(account_limit),
                reset_epoch_secs,
                RateLimitScope::Account,
            );
            Ok(tighter_allowed(key_decision, account_decision))
        })
        .await;

        match outcome {
            Ok(decision) => Ok(decision),
            Err(error) => {
                if let Some(denied) = error.downcast_ref::<RollbackDenied>() {
                    Ok(denied.decision.clone())
                } else {
                    Err(ApiError::Database(error.to_string()))
                }
            }
        }
    }
}

fn pass_through(response: Response, decision: &RateLimitDecision) -> Response {
    let mut builder = response;
    let headers = builder.headers_mut();
    if let Ok(value) = decision.limit.to_string().parse() {
        headers.insert("x-ratelimit-limit", value);
    }
    if let Ok(value) = decision.remaining.to_string().parse() {
        headers.insert("x-ratelimit-remaining", value);
    }
    if let Ok(value) = decision.reset_epoch_secs.to_string().parse() {
        headers.insert("x-ratelimit-reset", value);
    }
    if !decision.allowed {
        let retry_after = decision.retry_after_secs.unwrap_or(1);
        if let Ok(value) = retry_after.to_string().parse() {
            headers.insert("retry-after", value);
        }
    }
    builder
}

/// Attach `x-ratelimit-*` headers and, when denied, `retry-after`.
pub fn apply_rate_limit_headers(response: Response, decision: &RateLimitDecision) -> Response {
    pass_through(response, decision)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(
        account_id: AccountId,
        key_id: ApiKeyId,
        override_limit: Option<u32>,
        now: u64,
    ) -> RateLimitRequest {
        RateLimitRequest {
            account_id,
            key_id,
            key_limit_override: override_limit,
            now_epoch_secs: now,
        }
    }

    #[test]
    fn config_defaults_and_validation() {
        let config = RateLimitConfig::default();
        assert_eq!(config.default_key_limit, 60);
        assert_eq!(config.max_key_limit, 600);
        assert_eq!(config.account_limit, 300);
        assert_eq!(config.window_secs, 60);
        assert!(config.validate().is_ok());

        for invalid in [
            RateLimitConfig {
                default_key_limit: 0,
                ..RateLimitConfig::default()
            },
            RateLimitConfig {
                max_key_limit: 0,
                default_key_limit: 0,
                ..RateLimitConfig::default()
            },
            RateLimitConfig {
                account_limit: 0,
                ..RateLimitConfig::default()
            },
            RateLimitConfig {
                window_secs: 0,
                ..RateLimitConfig::default()
            },
            RateLimitConfig {
                default_key_limit: 10,
                max_key_limit: 5,
                ..RateLimitConfig::default()
            },
        ] {
            assert!(matches!(invalid.validate(), Err(ApiError::Validation(_))));
        }
    }

    #[tokio::test]
    async fn in_memory_enforces_per_key_window_and_retry_after() {
        let limiter = InMemoryRateLimiter::new(RateLimitConfig {
            default_key_limit: 2,
            max_key_limit: 10,
            account_limit: 10,
            window_secs: 60,
        });
        let account = AccountId::new();
        let key = ApiKeyId::new();

        let first = limiter
            .check_and_consume(request(account, key, None, 120))
            .await
            .unwrap();
        assert!(first.allowed);
        assert_eq!(first.limit, 2);
        assert_eq!(first.remaining, 1);
        assert_eq!(first.reset_epoch_secs, 180);
        assert_eq!(first.retry_after_secs, None);
        assert_eq!(first.scope, RateLimitScope::Key);

        let second = limiter
            .check_and_consume(request(account, key, None, 125))
            .await
            .unwrap();
        assert!(second.allowed);
        assert_eq!(second.remaining, 0);
        assert_eq!(second.reset_epoch_secs, 180);

        let third = limiter
            .check_and_consume(request(account, key, None, 126))
            .await
            .unwrap();
        assert!(!third.allowed);
        assert_eq!(third.scope, RateLimitScope::Key);
        assert_eq!(third.remaining, 0);
        assert_eq!(third.retry_after_secs, Some(54));

        let next_window = limiter
            .check_and_consume(request(account, key, None, 180))
            .await
            .unwrap();
        assert!(next_window.allowed);
        assert_eq!(next_window.reset_epoch_secs, 240);
        assert_eq!(next_window.remaining, 1);
    }

    #[tokio::test]
    async fn denied_request_does_not_burn_other_bucket_or_same_bucket() {
        let limiter = InMemoryRateLimiter::new(RateLimitConfig {
            default_key_limit: 1,
            max_key_limit: 5,
            account_limit: 2,
            window_secs: 60,
        });
        let account = AccountId::new();
        let key_one = ApiKeyId::new();
        let key_two = ApiKeyId::new();

        let first = limiter
            .check_and_consume(request(account, key_one, None, 60))
            .await
            .unwrap();
        assert!(first.allowed);
        assert_eq!(first.scope, RateLimitScope::Key);
        assert_eq!(first.remaining, 0);

        // Key one is exhausted; this must not consume account quota.
        let denied = limiter
            .check_and_consume(request(account, key_one, None, 61))
            .await
            .unwrap();
        assert!(!denied.allowed);
        assert_eq!(denied.scope, RateLimitScope::Key);

        // Account still has one request left for key two.
        let key_two_first = limiter
            .check_and_consume(request(account, key_two, None, 62))
            .await
            .unwrap();
        assert!(key_two_first.allowed);
        assert_eq!(key_two_first.scope, RateLimitScope::Key);
        assert_eq!(key_two_first.limit, 1);
        assert_eq!(key_two_first.remaining, 0);

        // Account bucket is now exhausted; a new key is denied by account.
        let denied_account = limiter
            .check_and_consume(request(account, ApiKeyId::new(), None, 63))
            .await
            .unwrap();
        assert!(!denied_account.allowed);
        assert_eq!(denied_account.scope, RateLimitScope::Account);
        assert_eq!(denied_account.remaining, 0);
    }

    #[tokio::test]
    async fn overrides_are_capped_and_ties_prefer_key_scope() {
        let limiter = InMemoryRateLimiter::new(RateLimitConfig {
            default_key_limit: 5,
            max_key_limit: 5,
            account_limit: 100,
            window_secs: 60,
        });
        let account = AccountId::new();
        let key = ApiKeyId::new();
        for expected_remaining in (0..5).rev() {
            let decision = limiter
                .check_and_consume(request(account, key, Some(100), 60))
                .await
                .unwrap();
            assert!(decision.allowed);
            assert_eq!(decision.limit, 5);
            assert_eq!(decision.remaining, expected_remaining);
        }
        let denied = limiter
            .check_and_consume(request(account, key, Some(100), 60))
            .await
            .unwrap();
        assert!(!denied.allowed);
        assert_eq!(denied.limit, 5);

        let tie = InMemoryRateLimiter::new(RateLimitConfig {
            default_key_limit: 1,
            max_key_limit: 1,
            account_limit: 1,
            window_secs: 60,
        });
        let decision = tie
            .check_and_consume(request(AccountId::new(), ApiKeyId::new(), None, 60))
            .await
            .unwrap();
        assert!(decision.allowed);
        assert_eq!(decision.remaining, 0);
        assert_eq!(decision.scope, RateLimitScope::Key);
    }

    #[tokio::test]
    async fn lower_override_limit_is_respected() {
        let limiter = InMemoryRateLimiter::new(RateLimitConfig::default());
        let account = AccountId::new();
        let key = ApiKeyId::new();
        for _ in 0..2 {
            assert!(
                limiter
                    .check_and_consume(request(account, key, Some(2), 0))
                    .await
                    .unwrap()
                    .allowed
            );
        }
        let denied = limiter
            .check_and_consume(request(account, key, Some(2), 1))
            .await
            .unwrap();
        assert!(!denied.allowed);
        assert_eq!(denied.limit, 2);
        assert_eq!(denied.scope, RateLimitScope::Key);
    }

    #[tokio::test]
    async fn zero_key_limit_override_is_rejected_before_bucket_update() {
        let limiter = InMemoryRateLimiter::new(RateLimitConfig::default());
        let account = AccountId::new();
        let key = ApiKeyId::new();
        let result = limiter
            .check_and_consume(request(account, key, Some(0), 60))
            .await;
        assert!(matches!(result, Err(ApiError::Validation(_))));

        let outcome = limiter
            .check_and_consume(request(account, key, None, 60))
            .await
            .expect("valid request after rejected override");
        assert!(outcome.allowed);
        assert_eq!(outcome.remaining, 59, "rejected override must not consume quota");

        let postgres = PostgresRateLimiter::new(RateLimitConfig::default());
        let result = postgres
            .check_and_consume(request(account, key, Some(0), 60))
            .await;
        assert!(matches!(result, Err(ApiError::Validation(_))));
    }

    #[tokio::test]
    async fn in_memory_rejects_invalid_configuration() {
        let limiter = InMemoryRateLimiter::new(RateLimitConfig {
            window_secs: 0,
            ..RateLimitConfig::default()
        });
        let result = limiter
            .check_and_consume(request(AccountId::new(), ApiKeyId::new(), None, 0))
            .await;
        assert!(matches!(result, Err(ApiError::Validation(_))));
    }

    #[test]
    fn apply_rate_limit_headers_sets_headers_and_retry_after() {
        let allowed = RateLimitDecision {
            allowed: true,
            limit: 60,
            remaining: 59,
            reset_epoch_secs: 120,
            retry_after_secs: None,
            scope: RateLimitScope::Key,
        };
        let response = apply_rate_limit_headers(Response::new("ok"), &allowed);
        assert_eq!(response.headers().get("x-ratelimit-limit").unwrap(), "60");
        assert_eq!(response.headers().get("x-ratelimit-remaining").unwrap(), "59");
        assert_eq!(response.headers().get("x-ratelimit-reset").unwrap(), "120");
        assert!(response.headers().get("retry-after").is_none());

        let denied = RateLimitDecision {
            allowed: false,
            limit: 60,
            remaining: 0,
            reset_epoch_secs: 120,
            retry_after_secs: Some(42),
            scope: RateLimitScope::Account,
        };
        let response = apply_rate_limit_headers(Response::new("denied"), &denied);
        assert_eq!(response.headers().get("x-ratelimit-limit").unwrap(), "60");
        assert_eq!(response.headers().get("x-ratelimit-remaining").unwrap(), "0");
        assert_eq!(response.headers().get("x-ratelimit-reset").unwrap(), "120");
        assert_eq!(response.headers().get("retry-after").unwrap(), "42");

        let denied_without_retry = RateLimitDecision {
            retry_after_secs: None,
            ..denied
        };
        let response = apply_rate_limit_headers(Response::new("denied"), &denied_without_retry);
        assert_eq!(response.headers().get("retry-after").unwrap(), "1");
    }
}
