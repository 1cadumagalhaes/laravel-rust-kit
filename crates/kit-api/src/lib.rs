//! API key management, bearer authentication middleware, rate limiting,
//! OpenAPI document generation, and Inertia page contracts for
//! `laravel-rust-kit`.
//!
//! API keys are generated with 256 bits of secret entropy and 48 bits of
//! prefix entropy, stored only as SHA-256
//! digests, resolved through a narrow `SECURITY DEFINER` prefix lookup before
//! tenant GUC binding, and always scoped to the intersection of the creating
//! user's live permissions and the key's declared scopes. Bearer requests
//! never inherit a wider session permission set and never become platform
//! administrators.

#![forbid(unsafe_code)]

pub mod dto;
pub mod exports;
pub mod hooks;
#[cfg(feature = "postgres")]
pub mod http;
pub mod key;
#[cfg(feature = "postgres")]
pub mod middleware;
pub mod openapi;
pub mod principal;
pub mod provider;
pub mod rate_limit;
pub mod service;

pub use dto::{
    ApiKeyDto, ApiKeysPageProps, ApiScopeOptionDto, CreatedApiKeyResponseDto,
};
pub use exports::{API_TYPE_FILES, export_api_types};
pub use hooks::{ApiAuditHook, ApiPrivacyHook};
#[cfg(feature = "postgres")]
pub use http::{register_api_routes, register_web_routes};
pub use key::{
    ApiKeyEnvironment, ApiKeyId, CreatedApiKey, GeneratedApiKey, ParsedApiKey, SecretApiKey,
    generate_api_key, hash_api_key, parse_api_key, validate_key_name, validate_scope,
    validate_scopes, verify_key_hash,
};
#[cfg(feature = "postgres")]
pub use middleware::{
    ApiKeyAuthContext, AuthenticateApiKey, DEFAULT_ACCOUNT_HEADER, DEFAULT_REALM, RequireApiScope,
    require_api_permission,
};
pub use openapi::{
    ApiRouteSpec, HttpMethod, OpenApiBodySpec, OpenApiInfo, OpenApiParameterIn,
    OpenApiParameterSpec, OpenApiRegistry, OpenApiRegistryExt, OpenApiResponseSpec,
    build_openapi_document,
};
#[cfg(feature = "postgres")]
pub use provider::migrations;
pub use provider::{
    ApiServiceProvider, MODULE_ID, NAV_HREF, NAV_ITEM_ID, PERMISSION_MANAGE, PERMISSION_READ,
};
pub use principal::{
    AccountPrincipalResolver, ResolvedPrincipal, StaticPrincipalResolver, intersect_permissions,
};
#[cfg(feature = "postgres")]
pub use principal::PostgresAccountPrincipalResolver;
pub use rate_limit::{
    InMemoryRateLimiter, RateLimitConfig, RateLimitDecision, RateLimitRequest, RateLimitScope,
    RateLimiter, apply_rate_limit_headers,
};
#[cfg(feature = "postgres")]
pub use rate_limit::PostgresRateLimiter;
pub use service::ApiConfig;
#[cfg(feature = "postgres")]
pub use service::{ApiKeyRecord, ApiKeyService, AuthenticatedApiKey, CreateApiKeyInput};

/// Shared error type for the API key module.
///
/// Error messages are designed for server-side diagnostics; HTTP handlers map
/// them to generic client-facing messages so prefixes, hashes, plaintexts, and
/// database details never leak.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ApiError {
    /// Input failed validation.
    #[error("validation error: {0}")]
    Validation(String),
    /// Cryptographic randomness or digest failure.
    #[error("crypto error: {0}")]
    Crypto(String),
    /// API key format or payload parsing failure.
    #[error("parse error: {0}")]
    Parse(String),
    /// Missing, malformed, revoked, or expired credentials.
    #[error("unauthorized: {0}")]
    Unauthorized(String),
    /// Caller lacks permission, active account, or scope.
    #[error("forbidden: {0}")]
    Forbidden(String),
    /// Requested resource does not exist in the active account.
    #[error("not found: {0}")]
    NotFound(String),
    /// Request conflicts with existing state.
    #[error("conflict: {0}")]
    Conflict(String),
    /// Rate limit exceeded.
    #[error("rate limited: {0}")]
    RateLimited(String),
    /// Persistence failure.
    #[error("database error: {0}")]
    Database(String),
    /// Unexpected internal failure.
    #[error("internal error: {0}")]
    Internal(String),
}
