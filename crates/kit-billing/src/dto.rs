//! TypeScript-exported Inertia DTOs and enum wrappers for `kit-billing`.
//!
//! All structs serialize as `camelCase` JSON and export deterministic `.ts`
//! files via [`crate::exports::export_billing_types`]. Core string newtypes
//! (`AccountId`, `IsoDateTime`, `CountryCode`, `CurrencyCode`) already expose
//! hand-written `ts-rs` impls returning `"string"`, so no `#[ts(inline)]` is
//! needed here.

use std::fmt;

use kit_core::billing::{
    BillingEnvironment, BillingInterval, BillingProviderId, CountryCode, CurrencyCode,
    EntitlementSourceType, Money, PaymentKind, PaymentMethodKind, PaymentStatus, PricingMode,
    ProviderCapabilities, SubscriptionStatus, TaxIdPolicy,
};
use kit_core::i18n::IsoDateTime;
use kit_core::inertia::InertiaPage;
use kit_core::tenancy::AccountId;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// TS-exported mirror of [`BillingInterval`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export_to = "BillingIntervalDto.ts")]
pub enum BillingIntervalDto {
    /// One-time charge.
    OneTime,
    /// Weekly subscription.
    Weekly,
    /// Monthly subscription.
    Monthly,
    /// Quarterly subscription.
    Quarterly,
    /// Semiannual subscription.
    Semiannually,
    /// Annual subscription.
    Annually,
}

impl From<BillingInterval> for BillingIntervalDto {
    fn from(value: BillingInterval) -> Self {
        match value {
            BillingInterval::OneTime => Self::OneTime,
            BillingInterval::Weekly => Self::Weekly,
            BillingInterval::Monthly => Self::Monthly,
            BillingInterval::Quarterly => Self::Quarterly,
            BillingInterval::Semiannually => Self::Semiannually,
            BillingInterval::Annually => Self::Annually,
        }
    }
}

impl From<BillingIntervalDto> for BillingInterval {
    fn from(value: BillingIntervalDto) -> Self {
        match value {
            BillingIntervalDto::OneTime => Self::OneTime,
            BillingIntervalDto::Weekly => Self::Weekly,
            BillingIntervalDto::Monthly => Self::Monthly,
            BillingIntervalDto::Quarterly => Self::Quarterly,
            BillingIntervalDto::Semiannually => Self::Semiannually,
            BillingIntervalDto::Annually => Self::Annually,
        }
    }
}

/// TS-exported mirror of [`PaymentKind`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export_to = "PaymentKindDto.ts")]
pub enum PaymentKindDto {
    /// One-time charge.
    OneTime,
    /// Subscription cycle charge.
    SubscriptionCycle,
    /// Refund row.
    Refund,
}

impl From<PaymentKind> for PaymentKindDto {
    fn from(value: PaymentKind) -> Self {
        match value {
            PaymentKind::OneTime => Self::OneTime,
            PaymentKind::SubscriptionCycle => Self::SubscriptionCycle,
            PaymentKind::Refund => Self::Refund,
        }
    }
}

impl From<PaymentKindDto> for PaymentKind {
    fn from(value: PaymentKindDto) -> Self {
        match value {
            PaymentKindDto::OneTime => Self::OneTime,
            PaymentKindDto::SubscriptionCycle => Self::SubscriptionCycle,
            PaymentKindDto::Refund => Self::Refund,
        }
    }
}

/// TS-exported mirror of [`PaymentMethodKind`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export_to = "PaymentMethodKindDto.ts")]
pub enum PaymentMethodKindDto {
    /// Credit/debit card.
    Card,
    /// Bank-authorized recurring Pix.
    PixAutomatico,
    /// Manual one-time Pix.
    PixManual,
    /// Boleto.
    Boleto,
    /// Another payment method.
    Other,
}

impl From<PaymentMethodKind> for PaymentMethodKindDto {
    fn from(value: PaymentMethodKind) -> Self {
        match value {
            PaymentMethodKind::Card => Self::Card,
            PaymentMethodKind::PixAutomatico => Self::PixAutomatico,
            PaymentMethodKind::PixManual => Self::PixManual,
            PaymentMethodKind::Boleto => Self::Boleto,
            PaymentMethodKind::Other => Self::Other,
        }
    }
}

impl From<PaymentMethodKindDto> for PaymentMethodKind {
    fn from(value: PaymentMethodKindDto) -> Self {
        match value {
            PaymentMethodKindDto::Card => Self::Card,
            PaymentMethodKindDto::PixAutomatico => Self::PixAutomatico,
            PaymentMethodKindDto::PixManual => Self::PixManual,
            PaymentMethodKindDto::Boleto => Self::Boleto,
            PaymentMethodKindDto::Other => Self::Other,
        }
    }
}

/// TS-exported mirror of [`PaymentStatus`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export_to = "PaymentStatusDto.ts")]
pub enum PaymentStatusDto {
    /// Awaiting payment.
    Pending,
    /// Processing.
    Processing,
    /// Succeeded.
    Succeeded,
    /// Failed.
    Failed,
    /// Expired.
    Expired,
    /// Refund requested and processing.
    RefundPending,
    /// Fully refunded.
    Refunded,
    /// Partially refunded.
    PartiallyRefunded,
    /// Disputed.
    Disputed,
}

impl From<PaymentStatus> for PaymentStatusDto {
    fn from(value: PaymentStatus) -> Self {
        match value {
            PaymentStatus::Pending => Self::Pending,
            PaymentStatus::Processing => Self::Processing,
            PaymentStatus::Succeeded => Self::Succeeded,
            PaymentStatus::Failed => Self::Failed,
            PaymentStatus::Expired => Self::Expired,
            PaymentStatus::RefundPending => Self::RefundPending,
            PaymentStatus::Refunded => Self::Refunded,
            PaymentStatus::PartiallyRefunded => Self::PartiallyRefunded,
            PaymentStatus::Disputed => Self::Disputed,
        }
    }
}

impl From<PaymentStatusDto> for PaymentStatus {
    fn from(value: PaymentStatusDto) -> Self {
        match value {
            PaymentStatusDto::Pending => Self::Pending,
            PaymentStatusDto::Processing => Self::Processing,
            PaymentStatusDto::Succeeded => Self::Succeeded,
            PaymentStatusDto::Failed => Self::Failed,
            PaymentStatusDto::Expired => Self::Expired,
            PaymentStatusDto::RefundPending => Self::RefundPending,
            PaymentStatusDto::Refunded => Self::Refunded,
            PaymentStatusDto::PartiallyRefunded => Self::PartiallyRefunded,
            PaymentStatusDto::Disputed => Self::Disputed,
        }
    }
}

/// TS-exported mirror of [`SubscriptionStatus`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export_to = "SubscriptionStatusDto.ts")]
pub enum SubscriptionStatusDto {
    /// Checkout started but payment isn't complete.
    Incomplete,
    /// Waiting for bank mandate (Pix Automático).
    AwaitingMandate,
    /// In a free trial.
    Trialing,
    /// Active and paid.
    Active,
    /// Payment failed and recovery is in progress.
    PastDue,
    /// Paused.
    Paused,
    /// Canceled.
    Canceled,
    /// Expired.
    Expired,
}

impl From<SubscriptionStatus> for SubscriptionStatusDto {
    fn from(value: SubscriptionStatus) -> Self {
        match value {
            SubscriptionStatus::Incomplete => Self::Incomplete,
            SubscriptionStatus::AwaitingMandate => Self::AwaitingMandate,
            SubscriptionStatus::Trialing => Self::Trialing,
            SubscriptionStatus::Active => Self::Active,
            SubscriptionStatus::PastDue => Self::PastDue,
            SubscriptionStatus::Paused => Self::Paused,
            SubscriptionStatus::Canceled => Self::Canceled,
            SubscriptionStatus::Expired => Self::Expired,
        }
    }
}

impl From<SubscriptionStatusDto> for SubscriptionStatus {
    fn from(value: SubscriptionStatusDto) -> Self {
        match value {
            SubscriptionStatusDto::Incomplete => Self::Incomplete,
            SubscriptionStatusDto::AwaitingMandate => Self::AwaitingMandate,
            SubscriptionStatusDto::Trialing => Self::Trialing,
            SubscriptionStatusDto::Active => Self::Active,
            SubscriptionStatusDto::PastDue => Self::PastDue,
            SubscriptionStatusDto::Paused => Self::Paused,
            SubscriptionStatusDto::Canceled => Self::Canceled,
            SubscriptionStatusDto::Expired => Self::Expired,
        }
    }
}

/// TS-exported mirror of [`EntitlementSourceType`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export_to = "EntitlementSourceTypeDto.ts")]
pub enum EntitlementSourceTypeDto {
    /// Derived from a subscription.
    Subscription,
    /// Derived from a one-time payment.
    OneTimePayment,
    /// Granted manually.
    ManualGrant,
    /// Baseline free tier.
    FreeTier,
}

impl From<EntitlementSourceType> for EntitlementSourceTypeDto {
    fn from(value: EntitlementSourceType) -> Self {
        match value {
            EntitlementSourceType::Subscription => Self::Subscription,
            EntitlementSourceType::OneTimePayment => Self::OneTimePayment,
            EntitlementSourceType::ManualGrant => Self::ManualGrant,
            EntitlementSourceType::FreeTier => Self::FreeTier,
        }
    }
}

impl From<EntitlementSourceTypeDto> for EntitlementSourceType {
    fn from(value: EntitlementSourceTypeDto) -> Self {
        match value {
            EntitlementSourceTypeDto::Subscription => Self::Subscription,
            EntitlementSourceTypeDto::OneTimePayment => Self::OneTimePayment,
            EntitlementSourceTypeDto::ManualGrant => Self::ManualGrant,
            EntitlementSourceTypeDto::FreeTier => Self::FreeTier,
        }
    }
}

/// TS-exported mirror of [`PricingMode`].
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export_to = "PricingModeDto.ts")]
pub enum PricingModeDto {
    /// Fixed catalog price charged exactly as configured.
    #[default]
    Fixed,
    /// Customer-chosen one-time amount bounded by `min_amount_minor` and optional `max_amount_minor`.
    PayWhatYouWant,
}

impl From<PricingMode> for PricingModeDto {
    fn from(value: PricingMode) -> Self {
        match value {
            PricingMode::Fixed => Self::Fixed,
            PricingMode::PayWhatYouWant => Self::PayWhatYouWant,
        }
    }
}

impl From<PricingModeDto> for PricingMode {
    fn from(value: PricingModeDto) -> Self {
        match value {
            PricingModeDto::Fixed => Self::Fixed,
            PricingModeDto::PayWhatYouWant => Self::PayWhatYouWant,
        }
    }
}

/// Provider-specific price attached to a billing plan.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "PlanPriceDto.ts")]
pub struct PlanPriceDto {
    /// Price row identifier (UUIDv7 string).
    pub id: String,
    /// Parent billing plan identifier (UUIDv7 string).
    pub billing_plan_id: String,
    /// Provider slug.
    pub provider: BillingProviderId,
    /// Billing environment.
    pub environment: BillingEnvironment,
    /// Provider product identifier.
    pub provider_product_id: String,
    /// Provider price identifier.
    pub provider_price_id: String,
    /// Billing interval.
    pub interval: BillingIntervalDto,
    /// Amount in minor units plus currency (exact price for `fixed`, suggested amount for `pay_what_you_want`).
    pub amount: Money,
    /// Pricing mode for this price.
    #[serde(default)]
    pub pricing_mode: PricingModeDto,
    /// Minimum allowed amount in minor units for `pay_what_you_want` prices.
    #[serde(default)]
    #[ts(type = "number")]
    pub min_amount_minor: i64,
    /// Optional maximum allowed amount in minor units for `pay_what_you_want` prices.
    #[serde(default)]
    #[ts(type = "number | null")]
    pub max_amount_minor: Option<i64>,
    /// Suggested preset amounts in minor units for `pay_what_you_want` prices.
    #[serde(default)]
    #[ts(type = "Array<number>")]
    pub preset_amounts_minor: Vec<i64>,
    /// Whether this price is active.
    pub active: bool,
}

/// Canonical billing plan with its active provider prices.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "PlanDto.ts")]
pub struct PlanDto {
    /// Plan identifier (UUIDv7 string).
    pub id: String,
    /// Stable internal plan slug.
    pub plan_key: String,
    /// Display name.
    pub name: String,
    /// Optional description.
    pub description: Option<String>,
    /// Feature keys included in this plan.
    pub features: Vec<String>,
    /// Whether this is the free tier.
    pub is_free: bool,
    /// Whether the plan is active.
    pub active: bool,
    /// Ascending sort order.
    pub sort_order: i32,
    /// Provider-specific prices attached to the plan.
    pub prices: Vec<PlanPriceDto>,
}

/// Subscription snapshot sent to Inertia pages.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "SubscriptionDto.ts")]
pub struct SubscriptionDto {
    /// Subscription row identifier (UUIDv7 string).
    pub id: String,
    /// Owning account identifier.
    pub account_id: AccountId,
    /// Provider slug.
    pub provider: BillingProviderId,
    /// Billing environment.
    pub environment: BillingEnvironment,
    /// Provider subscription identifier.
    pub provider_subscription_id: String,
    /// Internal plan slug.
    pub plan_key: Option<String>,
    /// Provider price identifier.
    pub provider_price_id: Option<String>,
    /// Canonical subscription status.
    pub status: SubscriptionStatusDto,
    /// Payment method kind.
    pub payment_method_kind: PaymentMethodKindDto,
    /// Billing interval.
    pub interval: BillingIntervalDto,
    /// Recurring amount.
    pub amount: Money,
    /// When the free trial ends.
    pub trial_ends_at: Option<IsoDateTime>,
    /// Current billing period start.
    pub current_period_start: Option<IsoDateTime>,
    /// Current billing period end.
    pub current_period_end: Option<IsoDateTime>,
    /// Whether cancellation happens at period end.
    pub cancel_at_period_end: bool,
    /// When the subscription was canceled.
    pub canceled_at: Option<IsoDateTime>,
    /// Last updated timestamp.
    pub updated_at: IsoDateTime,
}

/// Payment or refund snapshot sent to Inertia pages.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "PaymentDto.ts")]
pub struct PaymentDto {
    /// Payment row identifier (UUIDv7 string).
    pub id: String,
    /// Owning account identifier.
    pub account_id: AccountId,
    /// Parent subscription identifier, for cycle charges.
    pub billing_subscription_id: Option<String>,
    /// Original payment identifier, for refund rows.
    pub refund_of_payment_id: Option<String>,
    /// Provider slug.
    pub provider: BillingProviderId,
    /// Billing environment.
    pub environment: BillingEnvironment,
    /// Provider payment identifier.
    pub provider_payment_id: String,
    /// Correlation/idempotency key, when present.
    pub correlation_id: Option<String>,
    /// Payment kind.
    pub kind: PaymentKindDto,
    /// Canonical payment status.
    pub status: PaymentStatusDto,
    /// Original amount.
    pub amount: Money,
    /// Cumulative refunded amount.
    pub refunded_amount: Money,
    /// When the payment succeeded.
    pub paid_at: Option<IsoDateTime>,
    /// When the payment expires.
    pub expires_at: Option<IsoDateTime>,
    /// Row creation timestamp.
    pub created_at: IsoDateTime,
}

/// Account entitlement projection sent to Inertia pages.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "EntitlementDto.ts")]
pub struct EntitlementDto {
    /// Entitlement row identifier (UUIDv7 string).
    pub id: String,
    /// Owning account identifier.
    pub account_id: AccountId,
    /// Feature key granted by this row.
    pub feature_key: String,
    /// Source of the entitlement grant.
    pub source_type: EntitlementSourceTypeDto,
    /// Source subscription or payment identifier, when applicable.
    pub source_id: Option<String>,
    /// When the grant became active.
    pub granted_at: IsoDateTime,
    /// Optional expiry timestamp.
    pub expires_at: Option<IsoDateTime>,
    /// Optional revocation timestamp.
    pub revoked_at: Option<IsoDateTime>,
    /// Whether the entitlement is currently active.
    pub active: bool,
}

/// Capability description exposed to the frontend per registered provider adapter.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "ProviderCapabilityDto.ts")]
pub struct ProviderCapabilityDto {
    /// Provider slug.
    pub provider: BillingProviderId,
    /// Billing environment.
    pub environment: BillingEnvironment,
    /// Explicit capability flags.
    pub capabilities: ProviderCapabilities,
    /// Pix tax-id policy for the merchant country.
    pub pix_tax_id_policy: TaxIdPolicy,
}

/// Checkout payer metadata form submitted from the frontend.
///
/// `Debug` redacts every PII field (`email`, `name`, `tax_id`, `phone`, `zip_code`).
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "PayerMetadataFormDto.ts")]
pub struct PayerMetadataFormDto {
    /// Billing email address.
    pub email: String,
    /// Payer full name.
    pub name: Option<String>,
    /// Tax identifier (CPF/CNPJ/VAT).
    pub tax_id: Option<String>,
    /// Tax identifier kind tag (e.g. `br_cpf`, `br_cnpj`).
    pub tax_id_type: Option<String>,
    /// Payer phone number.
    pub phone: Option<String>,
    /// Postal / ZIP code.
    pub zip_code: Option<String>,
    /// ISO-3166-1 alpha-2 country code.
    pub country: Option<CountryCode>,
}

impl fmt::Debug for PayerMetadataFormDto {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let email = if self.email.is_empty() {
            ""
        } else {
            "[redacted]"
        };
        f.debug_struct("PayerMetadataFormDto")
            .field("email", &email)
            .field("name", &self.name.as_ref().map(|_| "[redacted]"))
            .field("tax_id", &self.tax_id.as_ref().map(|_| "[redacted]"))
            .field("tax_id_type", &self.tax_id_type)
            .field("phone", &self.phone.as_ref().map(|_| "[redacted]"))
            .field("zip_code", &self.zip_code.as_ref().map(|_| "[redacted]"))
            .field("country", &self.country)
            .finish()
    }
}

/// Props for the `Billing/Overview` Inertia page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "BillingOverviewPageProps.ts")]
pub struct BillingOverviewPageProps {
    /// Active billing plans and prices.
    pub plans: Vec<PlanDto>,
    /// Account subscriptions.
    pub subscriptions: Vec<SubscriptionDto>,
    /// Account payments and refunds.
    pub payments: Vec<PaymentDto>,
    /// Account entitlements.
    pub entitlements: Vec<EntitlementDto>,
    /// Capabilities of registered providers for the merchant country.
    pub providers: Vec<ProviderCapabilityDto>,
    /// Merchant ISO-3166-1 alpha-2 country code.
    pub merchant_country: CountryCode,
    /// Default billing environment.
    pub default_environment: BillingEnvironment,
}

impl InertiaPage for BillingOverviewPageProps {
    const COMPONENT: &'static str = "Billing/Overview";
}

/// Public-facing plan card exposed on the guest checkout page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "PublicCheckoutPlanDto.ts")]
pub struct PublicCheckoutPlanDto {
    /// Plan identifier (UUIDv7 string).
    pub id: String,
    /// Stable internal plan slug.
    pub plan_code: String,
    /// Display name.
    pub name: String,
    /// Optional description.
    pub description: Option<String>,
    /// Feature keys included in this plan.
    pub features: Vec<String>,
    /// Active one-time prices attached to this plan.
    pub prices: Vec<PlanPriceDto>,
}

/// Sanitized public lead grant returned on the thank-you page.
///
/// Never exposes `download_token_hash` or `ip_hash`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "PublicLeadGrantDto.ts")]
pub struct PublicLeadGrantDto {
    /// Public lead identifier (UUIDv7 string).
    pub lead_id: String,
    /// Normalized lead email address.
    pub email: String,
    /// Optional lead display name.
    pub name: Option<String>,
    /// Internal plan slug.
    pub plan_code: String,
    /// Three-letter ISO currency code.
    pub currency: String,
    /// Amount in minor units.
    #[ts(type = "number")]
    pub amount_minor: i64,
    /// Pricing mode used for this lead.
    pub pricing_mode: PricingModeDto,
    /// Provider slug when a paid PSP checkout was used.
    pub provider: Option<BillingProviderId>,
    /// Lead status (`pending`, `granted`, `paid`, or `failed`).
    pub status: String,
    /// Whether marketing consent was granted.
    pub marketing_consent: bool,
    /// Creation timestamp.
    pub created_at: IsoDateTime,
}

/// Props for the `Public/Checkout` Inertia page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "PublicCheckoutPageProps.ts")]
pub struct PublicCheckoutPageProps {
    /// Publicly purchasable one-time / PWYW plans.
    pub plans: Vec<PublicCheckoutPlanDto>,
    /// Default currency inferred from the first public price (or `USD`).
    pub default_currency: CurrencyCode,
    /// Distinct registered provider identifiers available for checkout.
    pub available_providers: Vec<BillingProviderId>,
    /// Capability descriptions for registered providers.
    pub providers: Vec<ProviderCapabilityDto>,
    /// Lead grant shown on the thank-you route, when a valid token is present.
    pub grant: Option<PublicLeadGrantDto>,
}

impl InertiaPage for PublicCheckoutPageProps {
    const COMPONENT: &'static str = "Public/Checkout";
}

/// Result of submitting a public (guest) checkout.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PublicCheckoutOutcome {
    /// Newly created public lead identifier (UUIDv7).
    pub lead_id: uuid::Uuid,
    /// Initial lead status (`granted` for free/$0 PWYW, `pending` for paid PSP checkout).
    pub status: String,
    /// Relative thank-you URL containing the opaque capability token.
    pub thanks_url: String,
    /// Hosted PSP checkout URL for paid checkouts.
    pub checkout_url: Option<String>,
    /// Inline Pix QR code payload when provided by the PSP.
    pub qr_code: Option<String>,
    /// Provider slug for paid checkouts.
    pub provider: Option<BillingProviderId>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn payer_metadata_form_debug_redacts_pii() {
        let form = PayerMetadataFormDto {
            email: "payer@example.test".to_owned(),
            name: Some("Grace Hopper".to_owned()),
            tax_id: Some("987.654.321-01".to_owned()),
            tax_id_type: Some("br_cpf".to_owned()),
            phone: Some("+55 21 98888-7777".to_owned()),
            zip_code: Some("20040-002".to_owned()),
            country: Some(CountryCode::BR),
        };
        let debug = format!("{form:?}");
        for leaked in [
            "payer@example.test",
            "Grace Hopper",
            "987.654.321-01",
            "+55 21 98888-7777",
            "20040-002",
        ] {
            assert!(!debug.contains(leaked), "`{leaked}` leaked: {debug}");
        }
        assert!(debug.contains("br_cpf"), "{debug}");
        assert!(debug.contains("[redacted]"), "{debug}");
    }
}
