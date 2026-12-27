//! Platform administration pages, append-only audit store, and read helpers
//! for `laravel-rust-kit`.
//!
//! Provides:
//! - Ten native Inertia `/admin/*` pages (dashboard, users, user detail,
//!   accounts, billing, flags, audit, jobs, leads, mail) with TypeScript-exported props
//! - [`AdminService`] wrapping [`kit_flags::FlagsService`] plus platform-admin
//!   guard rails and audit emission
//! - An append-only PostgreSQL 17 `kit_audit_events` store with
//!   [`PostgresAuditHook`] and recursive secret redaction
//! - Narrow `SECURITY DEFINER` read helpers that fail closed unless the
//!   platform-admin GUC was set through [`with_platform_admin_tx`]
//! - [`AdminServiceProvider`] with embedded PostgreSQL 17 migrations
//! - Deterministic `ts-rs` DTO exports via [`export_admin_types`]

#![forbid(unsafe_code)]

pub mod audit;
pub mod authz;
pub mod dto;
pub mod error;
pub mod exports;
pub mod mail_templates;
pub mod provider;

#[cfg(feature = "postgres")]
pub mod db;
#[cfg(feature = "postgres")]
pub mod http;
#[cfg(feature = "postgres")]
pub mod service;

#[cfg(feature = "postgres")]
laravel::db::migrations!(pub fn migrations = "database/migrations");

pub use audit::{
    PostgresAuditHook, emit_admin_audit, redact_audit_metadata, scrub_secret_string,
};
pub use authz::{
    ALL_ADMIN_PERMISSIONS, MODULE_ID, PERM_ADMIN_ACCESS, PERM_ACCOUNTS_READ, PERM_AUDIT_READ,
    PERM_BILLING_MANAGE, PERM_BILLING_READ, PERM_FLAGS_MANAGE, PERM_FLAGS_READ, PERM_JOBS_MANAGE,
    PERM_JOBS_READ, PERM_LEADS_EXPORT, PERM_LEADS_READ, PERM_MAIL_MANAGE, PERM_MAIL_READ,
    PERM_USERS_MANAGE, PERM_USERS_READ, require_platform_admin,
};
pub use dto::{
    AccountsFilter, AdminAccountDto, AdminAccountsPageProps, AdminAuditPageProps,
    AdminBillingPageProps, AdminDashboardPageProps, AdminFailedJobDto, AdminFlagsPageProps,
    AdminJobDto, AdminJobsPageProps, AdminLeadDto, AdminLeadsPageProps, AdminPaymentDto,
    AdminSubscriptionDto, AdminUserDetailDto, AdminUserDetailPageProps, AdminUserDto,
    AdminUsersPageProps, AuditEventDto, AuditFilter, AuditFilterDto, BillingFilter,
    FlagEvaluationDto, JobsFilter, LeadsFilter, PaginationMeta, PaginationParams, UsersFilter,
};
pub use mail_templates::{
    AdminMailPageProps, EmailTemplateDto, EmailTemplatePreviewDto, MAIL_TEMPLATE_TYPE_FILES,
    SendTestEmailResultDto,
};
pub use error::AdminError;
pub use exports::{ADMIN_OWNED_TYPE_FILES, ADMIN_TYPE_FILES, export_admin_types};
#[cfg(feature = "postgres")]
pub use http::{register_admin_routes, register_admin_routes_with_prefix};
pub use provider::{
    AdminConfig, AdminServiceProvider, DEFAULT_ROUTE_PREFIX, admin_navigation_for, normalize_prefix,
};
#[cfg(feature = "postgres")]
pub use service::{AdminService, MAX_AUDIT_SUBJECT_LEN};
