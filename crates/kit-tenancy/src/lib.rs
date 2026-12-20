//! Tenancy module for `laravel-rust-kit`: accounts, memberships, invitations,
//! UUIDv7 RBAC, embedded PostgreSQL migrations, and Inertia page contracts.
//!
//! The module owns the unified account schema (`users`, `accounts`,
//! `account_memberships`, `account_invitations`) and the account-scoped RBAC
//! tables (`permissions`, `roles`, `role_has_permissions`, `model_has_roles`,
//! `model_has_permissions`) with fail-closed PostgreSQL row level security.
//! Runtime DML runs as the least-privilege `app_user` role inside
//! [`db::with_tenant_tx`] transactions; migrations run as `migrator_admin`.

#![forbid(unsafe_code)]

pub mod config;
pub mod db;
pub mod dto;
pub mod error;
pub mod hooks;
#[cfg(feature = "postgres")]
pub mod http;
pub mod middleware;
pub mod migrations;
pub mod provider;
pub mod rbac;
pub mod service;

pub use config::{
    AUDIT_ACCOUNT_CREATED, AUDIT_ACCOUNT_DELETED, AUDIT_ACCOUNT_UPDATED, AUDIT_INVITATION_ACCEPTED,
    AUDIT_INVITATION_CREATED, AUDIT_INVITATION_REVOKED, AUDIT_MEMBER_REMOVED,
    AUDIT_MEMBER_ROLE_UPDATED, DEFAULT_INVITATION_TTL_SECS, DEFAULT_PERMISSION_GUARD, MODULE_ID,
    PERM_ACCOUNT_DELETE, PERM_ACCOUNT_READ, PERM_ACCOUNT_UPDATE, PERM_INVITATIONS_REVOKE,
    PERM_MEMBERS_INVITE, PERM_MEMBERS_READ, PERM_MEMBERS_REMOVE, PERM_MEMBERS_UPDATE_ROLE,
    RoleCatalog, RoleDefinition, TENANCY_AUDIT_EVENTS, TENANCY_PERMISSIONS, TenancyConfig,
    validate_account_slug, validate_role_slug,
};
pub use db::{
    SecretInvitationToken, generate_invitation_token, hash_invitation_token, membership_role,
    user_memberships, with_tenant_tx,
};
pub use dto::{
    AccountSettingsPageProps, AccountSummaryDto, InvitationDto, InvitationId, MemberDto,
    MembersPageProps, MembershipId, TENANCY_TYPE_FILES, export_tenancy_types,
};
pub use error::TenancyServiceError;
pub use hooks::{TenancyAuditHook, TenancyPrivacyHook};
pub use middleware::{
    AuthenticatedUser, DEFAULT_ACCOUNT_HEADER, RequireTenant, authorize_account_channel,
};
pub use migrations::{
    CANONICAL_APP_ROLE, CANONICAL_MIGRATOR_ROLE, CANONICAL_SCHEMA, EmbeddedMigration,
    PostgresRoleConfig, TENANCY_MIGRATIONS, bootstrap_postgres_roles, run_migrations,
};
pub use provider::TenancyServiceProvider;
pub use rbac::{
    KitPermission, KitRbacAuthorizer, KitRole, RbacService, USER_MODEL_TYPE, VerifiedSubject,
};
pub use service::{CreatedInvitation, SignupOutcome, TenancyService};

#[cfg(feature = "postgres")]
laravel::db::migrations!(pub fn migrations = "database/migrations");
