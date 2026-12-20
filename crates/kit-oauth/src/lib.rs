//! External OAuth account connections for `laravel-rust-kit`.
//!
//! This crate is **not** social login: `kit-auth` signs users in, while
//! `kit-oauth` connects a tenant's external provider accounts and keeps their
//! tokens envelope-encrypted and tenant-isolated. There are deliberately no
//! generic business API clients here.
//!
//! Provides:
//! - [`OAuthServiceProvider`] & [`OAuthConfig`]
//! - Embedded PostgreSQL 17 migrations with UUIDv7 PKs and fail-closed RLS
//! - [`OAuthTokenKeyring`] (AES-256-GCM envelopes, key rotation, AAD binding)
//!   plus PKCE and CSRF state helpers
//! - [`OAuthConnectionProvider`] adapters ([`StandardOAuth2Provider`],
//!   [`FakeOAuthProvider`]) and [`OAuthProviderRegistry`]
//! - [`OAuthConnectionService`] with authorize → callback → refresh → revoke →
//!   key-rotation orchestration
//! - [`OAuthAuditHook`] and [`OAuthPrivacyHook`]
//! - [`export_oauth_types`] for deterministic `ts-rs` Inertia DTOs

#![forbid(unsafe_code)]

pub mod adapter;
pub mod crypto;
pub mod dto;
pub mod error;
pub mod exports;
pub mod hooks;
#[cfg(feature = "postgres")]
pub mod http;
pub mod provider;
#[cfg(feature = "postgres")]
pub mod service;

pub use adapter::{
    AuthorizationRequest, FakeOAuthProvider, OAuthConnectionProvider, OAuthProviderRegistry,
    OAuthTokenResponse, RefreshTokenRequest, RevokeTokenRequest, StandardOAuth2Config,
    StandardOAuth2Provider, TokenExchangeRequest,
};
pub use crypto::{
    CryptoError, EnvelopePurpose, OAuthTokenKeyring, SecretString, TokenEnvelopeAad,
    build_keyring_from_env, generate_pkce_pair, generate_state_token, hash_state_token,
    verify_pkce_s256,
};
pub use dto::{
    ConnectionsSettingsPageProps, OAuthConnectionDto, OAuthConnectionStatusDto, OAuthProviderDto,
};
pub use error::{OAuthError, OAuthProviderError};
pub use exports::{OAUTH_TYPE_FILES, export_oauth_types};
pub use hooks::{OAuthAuditHook, OAuthPrivacyHook};
#[cfg(feature = "postgres")]
pub use http::register_web_routes;
#[cfg(feature = "postgres")]
pub use provider::migrations;
pub use provider::{
    DEFAULT_CALLBACK_BASE_PATH, DEFAULT_ROUTE_PREFIX, DEFAULT_STATE_TTL_SECS, MODULE_ID,
    OAuthConfig, OAuthServiceProvider, PERMISSION_MANAGE, PERMISSION_READ,
};
#[cfg(feature = "postgres")]
pub use service::{
    AUDIT_AUTHORIZATION_STARTED, AUDIT_CONNECTED, AUDIT_KEYRING_ROTATED, AUDIT_REFRESH_FAILED,
    AUDIT_REFRESHED, AUDIT_REVOKED, AuthorizationStart, CallbackOutcome, DecryptedOAuthTokens,
    KeyRotationReport, OAuthConnectionService, RevokeOutcome,
};
