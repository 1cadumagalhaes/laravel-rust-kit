//! Provider-independent billing domain crate for `laravel-rust-kit`.
//!
//! Provides:
//! - [`BillingServiceProvider`] & [`BillingConfig`]
//! - Embedded PostgreSQL 17 migrations with UUIDv7 PKs and fail-closed RLS
//! - [`BillingPiiCipher`] (AES-256-GCM envelope encryption + HMAC-SHA256) and
//!   [`scrub_webhook_payload`]
//! - [`BillingProviderRegistry`] for coexisting `(provider, environment)` adapters
//! - [`PostgresEntitlementChecker`] (distinct from RBAC and release flags)
//! - [`BillingAuditHook`] and [`BillingPrivacyHook`]
//! - [`BillingService`] with capability-driven checkout/refund/cancel/portal,
//!   fail-closed webhook ingestion, cross-tenant checks, and order-tolerant
//!   reconciliation
//! - Deterministic `ts-rs` Inertia DTO exports via [`export_billing_types`]

#![forbid(unsafe_code)]

pub mod crypto;
pub mod dto;
#[cfg(feature = "postgres")]
pub mod entitlements;
pub mod exports;
pub mod hooks;
#[cfg(feature = "postgres")]
pub mod http;
pub mod provider;
pub mod registry;
pub mod service;

pub use crypto::{BillingPiiCipher, CryptoError, scrub_webhook_payload};
pub use dto::{
    BillingIntervalDto, BillingOverviewPageProps, EntitlementDto, EntitlementSourceTypeDto,
    PayerMetadataFormDto, PaymentDto, PaymentKindDto, PaymentMethodKindDto, PaymentStatusDto,
    PlanDto, PlanPriceDto, PricingModeDto, ProviderCapabilityDto, PublicCheckoutOutcome,
    PublicCheckoutPageProps, PublicCheckoutPlanDto, PublicLeadGrantDto, SubscriptionDto,
    SubscriptionStatusDto,
};
#[cfg(feature = "postgres")]
pub use entitlements::PostgresEntitlementChecker;
pub use exports::{BILLING_TYPE_FILES, export_billing_types};
pub use hooks::{BillingAuditHook, BillingPrivacyHook};
#[cfg(feature = "postgres")]
pub use http::register_public_billing_routes;
#[cfg(feature = "postgres")]
pub use provider::migrations;
pub use provider::{
    BillingConfig, BillingServiceProvider, DEFAULT_GRACE_PERIOD_SECS, DEFAULT_ROUTE_PREFIX,
    MODULE_ID, PERMISSION_MANAGE, PERMISSION_READ,
};
pub use registry::BillingProviderRegistry;
#[cfg(feature = "postgres")]
pub use service::{
    BillingService, PublicCheckoutInput, UpsertCustomerInput, UpsertPlanInput, UpsertPlanPriceInput,
};
pub use service::{
    BillingServiceError, IngestWebhookOutcome, hash_public_lead_token, is_terminal_subscription_status,
    is_valid_public_email, merged_refunded_minor, one_time_payment_grants_entitlement,
    past_due_deadline, payment_status_rank, should_apply_payment_update,
    should_apply_subscription_update, subscription_grants_entitlement, subscription_status_rank,
};
