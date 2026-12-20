//! Feature flags, release gates, and experiments crate for
//! `laravel-rust-kit`.
//!
//! Provides:
//! - Deterministic SHA-256 bucketing and weighted variant selection
//! - PostgreSQL-backed [`FlagsService`] implementing [`kit_core::controls::ReleaseGate`]
//!   and [`kit_core::controls::ExperimentAssigner`]
//! - CRUD + results APIs consumed by `kit-admin`
//! - Authenticated HTTP evaluation/assignment/exposure/outcome routes
//! - [`FlagsServiceProvider`] with embedded PostgreSQL 17 migrations
//! - Deterministic `ts-rs` DTO exports via [`export_flags_types`]

#![forbid(unsafe_code)]

pub mod bucketing;
pub mod dto;
pub mod error;
pub mod exports;
pub mod provider;
#[cfg(feature = "postgres")]
pub mod service;

#[cfg(feature = "postgres")]
pub mod http;

#[cfg(feature = "postgres")]
laravel::db::migrations!(pub fn migrations = "database/migrations");

pub use bucketing::{
    canonical_subject, is_in_rollout, is_valid_slug, pick_weighted_variant, sha256_bucket_10_000,
    validate_slug, validate_variants,
};
pub use dto::{
    CreateExperimentInput, CreateFlagInput, ExperimentDto, ExperimentResultsDto, ExperimentStatus,
    ExperimentSubjectType, ExperimentVariant, FeatureFlagDto, FlagRuleDto, FlagScopeType,
    OutcomeMetricsDto, UpdateExperimentInput, UpdateFlagInput, UpsertFlagRuleInput,
    VariantResultsDto,
};
pub use error::FlagsError;
pub use exports::{FLAGS_TYPE_FILES, export_flags_types};
#[cfg(feature = "postgres")]
pub use http::{register_api_routes, register_api_routes_with_prefix};
pub use provider::{
    DEFAULT_ROUTE_PREFIX, FlagsConfig, FlagsServiceProvider, MODULE_ID, PERMISSION_MANAGE,
    PERMISSION_READ,
};
#[cfg(feature = "postgres")]
pub use service::FlagsService;
