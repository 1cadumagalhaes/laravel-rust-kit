//! Privacy export, deletion, anonymization, and consent orchestration for
//! `laravel-rust-kit`.
//!
//! Provides:
//! - [`PrivacyServiceProvider`] & [`PrivacyConfig`]
//! - Embedded PostgreSQL 17 migrations with UUIDv7 PKs and fail-closed RLS
//! - [`PrivacyService`] orchestrating `PrivacyRegistry` exports, deletions, and
//!   anonymizations with a defense-in-depth [`sanitize_export_value`] sanitizer
//! - [`SoleOwnerGuard`]/[`PostgresSoleOwnerGuard`], which refuse a deletion
//!   before any hook runs when the subject owns an organization with members
//! - Consent grant/withdraw/history with policy-version supersession
//! - [`PrivacyModuleHook`], which exports consent history and scrubs the
//!   requester metadata on deletion
//! - Deterministic `ts-rs` Inertia DTO exports via [`export_privacy_types`]

#![forbid(unsafe_code)]

pub mod config;
pub mod dto;
pub mod error;
pub mod exports;
pub mod guard;
#[cfg(feature = "postgres")]
pub mod http;
pub mod provider;
pub mod sanitizer;
#[cfg(feature = "postgres")]
pub mod service;
pub mod storage;

pub use config::{
    AUDIT_CONSENT_GRANTED, AUDIT_CONSENT_WITHDRAWN, AUDIT_DELETION_BLOCKED_SOLE_OWNER,
    AUDIT_DELETION_COMPLETED, AUDIT_DELETION_FAILED, AUDIT_EXPORT_COMPLETED, AUDIT_EXPORT_DOWNLOAD_URL_ISSUED,
    AUDIT_EXPORT_FAILED, DEFAULT_EXPORT_RETENTION_SECS, DEFAULT_EXPORT_URL_TTL_SECS,
    DEFAULT_ROUTE_PREFIX, MAX_EXPORT_URL_TTL_SECS, MODULE_ID, PERM_PRIVACY_CONSENT,
    PERM_PRIVACY_DELETE, PERM_PRIVACY_EXPORT, PERM_PRIVACY_READ, PRIVACY_PERMISSIONS,
    PrivacyConfig,
};
pub use dto::{
    PrivacyConsentDto, PrivacyConsentStatusDto, PrivacyDeletionModeDto, PrivacyDeletionRequestDto,
    PrivacyDeletionScopeDto, PrivacyDeletionStatusDto, PrivacyExportRequestDto,
    PrivacyExportStatusDto, PrivacyModuleReportDto, PrivacyRetentionNoticeDto,
    PrivacySettingsPageProps,
};
pub use error::PrivacyServiceError;
pub use exports::{PRIVACY_TYPE_FILES, export_privacy_types};
pub use guard::{
    NoopSoleOwnerGuard, SOLE_OWNER_REASON, SoleOwnerBlock, SoleOwnerGuard,
};
#[cfg(feature = "postgres")]
pub use guard::PostgresSoleOwnerGuard;
#[cfg(feature = "postgres")]
pub use http::register_web_routes;
#[cfg(feature = "postgres")]
pub use provider::migrations;
pub use provider::{NAV_PRIVACY_SETTINGS, PrivacyServiceProvider};
pub use sanitizer::{is_secret_key, sanitize_export_value};
#[cfg(feature = "postgres")]
pub use service::{
    CompletedExport, PrivacyModuleHook, PrivacyService, RecordConsentInput,
};
pub use storage::PrivacyStorage;
