//! Provider-independent billing contracts: capabilities, money, entitlements,
//! webhook deduplication, canonical state, and the [`BillingProvider`] trait.
//!
//! Capabilities are explicit flags rather than provider-name checks, and payer
//! tax identifiers and phone numbers are redacted from `Debug` output.

use std::collections::BTreeMap;
use std::fmt;
use std::str::FromStr;

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use ts_rs::TS;
use uuid::Uuid;

use crate::i18n::IsoDateTime;
use crate::tenancy::AccountId;

/// Which billing provider implements an adapter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export_to = "BillingProviderId.ts")]
pub enum BillingProviderId {
    /// Stripe.
    Stripe,
    /// Polar.sh.
    Polar,
    /// AbacatePay (API v2).
    ///
    /// The canonical slug is `abacate_pay` (with the underscore), matching
    /// [`Self::as_str`] and the `billing_provider_id` `CHECK` constraint in the
    /// `P1-Billing` schema. Any SQL check or column default must use
    /// `'abacate_pay'`, never `'abacatepay'` or `'abacate-pay'`.
    AbacatePay,
    /// Woovi (OpenPix).
    Woovi,
}

impl BillingProviderId {
    /// The flat string representation.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Stripe => "stripe",
            Self::Polar => "polar",
            Self::AbacatePay => "abacate_pay",
            Self::Woovi => "woovi",
        }
    }
}

impl fmt::Display for BillingProviderId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for BillingProviderId {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "stripe" => Ok(Self::Stripe),
            "polar" => Ok(Self::Polar),
            "abacate_pay" => Ok(Self::AbacatePay),
            "woovi" => Ok(Self::Woovi),
            other => Err(format!("unknown billing provider `{other}`")),
        }
    }
}

/// Whether an adapter talks to a live account or a sandbox.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export_to = "BillingEnvironment.ts")]
pub enum BillingEnvironment {
    /// Sandbox / test mode.
    Sandbox,
    /// Live mode.
    Live,
}

impl BillingEnvironment {
    /// The flat string representation.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Sandbox => "sandbox",
            Self::Live => "live",
        }
    }
}

impl fmt::Display for BillingEnvironment {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for BillingEnvironment {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "sandbox" => Ok(Self::Sandbox),
            "live" => Ok(Self::Live),
            other => Err(format!("unknown billing environment `{other}`")),
        }
    }
}

/// Pricing mode for a billing plan price.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PricingMode {
    /// Fixed catalog price charged exactly as configured.
    #[default]
    Fixed,
    /// Customer-chosen one-time amount bounded by `min_amount_minor` and optional `max_amount_minor`.
    PayWhatYouWant,
}

impl PricingMode {
    /// The flat string representation.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Fixed => "fixed",
            Self::PayWhatYouWant => "pay_what_you_want",
        }
    }
}

impl fmt::Display for PricingMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for PricingMode {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "fixed" => Ok(Self::Fixed),
            "pay_what_you_want" => Ok(Self::PayWhatYouWant),
            other => Err(format!("unknown pricing mode `{other}`")),
        }
    }
}

/// Whether a provider requires, accepts, or forbids a tax identifier for Pix.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export_to = "TaxIdPolicy.ts")]
pub enum TaxIdPolicy {
    /// A tax identifier is required.
    Required,
    /// A tax identifier is optional.
    Optional,
    /// A tax identifier must not be collected for this method.
    Prohibited,
}

/// Explicit capability flags for a billing provider or payment method.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "ProviderCapabilities.ts")]
pub struct ProviderCapabilities {
    /// Supports one-time checkout.
    pub one_time_checkout: bool,
    /// Supports provider-hosted checkout.
    pub hosted_checkout: bool,
    /// Supports embedded widgets or QR-code checkout.
    pub embedded_or_qr_checkout: bool,
    /// Supports recurring card charges.
    pub recurring_card: bool,
    /// Supports one-time Pix.
    pub pix_one_time: bool,
    /// Supports bank-authorized recurring Pix Automático.
    pub pix_automatico: bool,
    /// Supports manual Pix rebilling with a new QR per cycle.
    pub pix_manual_rebilling: bool,
    /// Supports free trials.
    pub free_trials: bool,
    /// Supports coupons.
    pub coupons: bool,
    /// Supports seat/quantity pricing.
    pub seat_quantity_pricing: bool,
    /// Supports metered usage billing.
    pub metered_usage_billing: bool,
    /// Supports prepaid credits.
    pub prepaid_credits: bool,
    /// Offers a customer self-service portal.
    pub customer_portal: bool,
    /// Supports partial refunds.
    pub partial_refunds: bool,
    /// Supports refunding subscription charges.
    pub refunds_subscription_charges: bool,
    /// Supports cancel-at-period-end.
    pub cancel_at_period_end: bool,
    /// Supports mid-cycle plan changes.
    pub mid_cycle_plan_change: bool,
    /// Whether the provider is the merchant of record.
    pub is_merchant_of_record: bool,
    /// Tax-id policy for Pix.
    pub pix_tax_id_policy: TaxIdPolicy,
    /// Whether webhook signatures carry a replay timestamp.
    pub webhook_has_timestamp: bool,
}

/// An ISO-3166-1 alpha-2 country code (two uppercase ASCII letters).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct CountryCode([u8; 2]);

// Hand-written `TS` impls for `CountryCode`/`CurrencyCode`/`Money.currency`:
// `#[derive(TS)]` cannot parse `#[serde(try_from/into)]`, and each
// `#[ts(type = "string")]` it falls back to costs a `ts-rs` parse warning.
// Returning `"string"` from `name()` means downstream DTOs need no
// `#[ts(inline)]` either.
impl TS for CountryCode {
    type WithoutGenerics = Self;
    type OptionInnerType = Self;

    fn name(_: &ts_rs::Config) -> String {
        String::from("string")
    }

    fn inline(cfg: &ts_rs::Config) -> String {
        <Self as TS>::name(cfg)
    }
}

impl CountryCode {
    /// Brazil.
    pub const BR: Self = Self(*b"BR");
    /// United States.
    pub const US: Self = Self(*b"US");

    /// Validate and build a country code.
    ///
    /// # Errors
    ///
    /// Returns an error when `value` is not exactly two uppercase ASCII letters.
    pub fn new(value: &str) -> Result<Self, &'static str> {
        let bytes = value.as_bytes();
        if bytes.len() == 2 && bytes.iter().all(u8::is_ascii_uppercase) {
            Ok(Self([bytes[0], bytes[1]]))
        } else {
            Err("country code must be 2 uppercase ISO-3166-1 ASCII letters")
        }
    }

    /// The two-letter code.
    #[must_use]
    pub fn as_str(&self) -> &str {
        std::str::from_utf8(&self.0).expect("country codes are validated ASCII")
    }
}

impl fmt::Display for CountryCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for CountryCode {
    type Err = &'static str;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::new(value)
    }
}

impl TryFrom<String> for CountryCode {
    type Error = &'static str;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::new(&value)
    }
}

impl From<CountryCode> for String {
    fn from(value: CountryCode) -> Self {
        value.as_str().to_owned()
    }
}

/// An ISO-4217 currency code (three uppercase ASCII letters).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct CurrencyCode([u8; 3]);

// See the note on [`CountryCode`]'s hand-written `TS` impl.
impl TS for CurrencyCode {
    type WithoutGenerics = Self;
    type OptionInnerType = Self;

    fn name(_: &ts_rs::Config) -> String {
        String::from("string")
    }

    fn inline(cfg: &ts_rs::Config) -> String {
        <Self as TS>::name(cfg)
    }
}

impl CurrencyCode {
    /// Brazilian real.
    pub const BRL: Self = Self(*b"BRL");
    /// US dollar.
    pub const USD: Self = Self(*b"USD");
    /// Euro.
    pub const EUR: Self = Self(*b"EUR");

    /// Validate and build a currency code.
    ///
    /// # Errors
    ///
    /// Returns an error when `value` is not exactly three uppercase ASCII letters.
    pub fn new(value: &str) -> Result<Self, &'static str> {
        let bytes = value.as_bytes();
        if bytes.len() == 3 && bytes.iter().all(u8::is_ascii_uppercase) {
            Ok(Self([bytes[0], bytes[1], bytes[2]]))
        } else {
            Err("currency must be 3 uppercase ISO-4217 ASCII letters")
        }
    }

    /// The three-letter code.
    #[must_use]
    pub fn as_str(&self) -> &str {
        std::str::from_utf8(&self.0).expect("currency codes are validated ASCII")
    }

    /// The number of decimal digits in the currency's minor unit.
    #[must_use]
    pub fn minor_unit_exponent(&self) -> u8 {
        match self.as_str() {
            "BIF" | "CLP" | "DJF" | "GNF" | "ISK" | "JPY" | "KMF" | "KRW" | "PYG" | "RWF"
            | "UGX" | "VND" | "VUV" | "XAF" | "XOF" | "XPF" => 0,
            "BHD" | "IQD" | "JOD" | "KWD" | "LYD" | "OMR" | "TND" => 3,
            _ => 2,
        }
    }
}

impl fmt::Display for CurrencyCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for CurrencyCode {
    type Err = &'static str;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::new(value)
    }
}

impl TryFrom<String> for CurrencyCode {
    type Error = &'static str;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::new(&value)
    }
}

impl From<CurrencyCode> for String {
    fn from(value: CurrencyCode) -> Self {
        value.as_str().to_owned()
    }
}

/// An integer amount in a currency's minor unit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "Money.ts")]
pub struct Money {
    /// The amount in minor units (for example BRL centavos).
    ///
    /// Generated TypeScript types this as `number`, so the portable range is
    /// ±(2^53 - 1) = `Number.MAX_SAFE_INTEGER` = ±9_007_199_254_740_991 minor
    /// units. That is ±90 trillion BRL in centavos, far above any real charge,
    /// but a provider payload outside the range must be rejected at the
    /// boundary instead of silently losing precision in the frontend. Rust
    /// keeps the full `i64` range for arithmetic and storage.
    #[ts(type = "number")]
    pub minor_units: i64,
    /// ISO-4217 currency.
    pub currency: CurrencyCode,
}

impl Money {
    /// Build an amount.
    #[must_use]
    pub const fn new(minor_units: i64, currency: CurrencyCode) -> Self {
        Self {
            minor_units,
            currency,
        }
    }

    /// Add two amounts if they share a currency.
    #[must_use]
    pub fn checked_add(self, other: Self) -> Option<Self> {
        (self.currency == other.currency)
            .then(|| self.minor_units.checked_add(other.minor_units))
            .flatten()
            .map(|minor_units| Self::new(minor_units, self.currency))
    }

    /// Subtract two amounts if they share a currency.
    #[must_use]
    pub fn checked_sub(self, other: Self) -> Option<Self> {
        (self.currency == other.currency)
            .then(|| self.minor_units.checked_sub(other.minor_units))
            .flatten()
            .map(|minor_units| Self::new(minor_units, self.currency))
    }

    /// Whether the amount is zero.
    #[must_use]
    pub const fn is_zero(&self) -> bool {
        self.minor_units == 0
    }

    /// Whether the amount is negative.
    #[must_use]
    pub const fn is_negative(&self) -> bool {
        self.minor_units < 0
    }
}

/// Payer details held at the billing boundary.
///
/// `Debug` redacts every value that is personal data — `email`, `name`,
/// `tax_id`, `phone`, and every `extra` value — so CPF/CNPJ, e-mail addresses,
/// names, phone numbers, and provider tokens never leak into logs, tracing
/// spans, or error reports. The non-PII tags (`tax_id_type`, `country`) and the
/// `extra` key names stay readable for diagnostics.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PayerMetadata {
    /// Billing e-mail.
    pub email: String,
    /// Payer display name.
    pub name: Option<String>,
    /// Tax identifier (CPF/CNPJ/VAT), when collected.
    pub tax_id: Option<String>,
    /// Tax identifier kind, such as `br_cpf` or `br_cnpj`.
    pub tax_id_type: Option<String>,
    /// Phone number, when collected.
    pub phone: Option<String>,
    /// Billing country.
    pub country: Option<CountryCode>,
    /// Extra provider-specific fields.
    pub extra: BTreeMap<String, String>,
}

impl fmt::Debug for PayerMetadata {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Everything here is PII except the tax-id kind tag, the ISO country,
        // and the `extra` key names. Redact every field's value and keep only
        // the key names in `extra`, so a provider token or e-mail address can
        // never reach a log, a tracing span, or an error report.
        let email = if self.email.is_empty() { "" } else { "[redacted]" };
        let extra: BTreeMap<&str, &str> = self
            .extra
            .keys()
            .map(|key| (key.as_str(), "[redacted]"))
            .collect();

        f.debug_struct("PayerMetadata")
            .field("email", &email)
            .field("name", &self.name.as_ref().map(|_| "[redacted]"))
            .field("tax_id", &self.tax_id.as_ref().map(|_| "[redacted]"))
            .field("tax_id_type", &self.tax_id_type)
            .field("phone", &self.phone.as_ref().map(|_| "[redacted]"))
            .field("country", &self.country)
            .field("extra", &extra)
            .finish()
    }
}

/// Payment method kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PaymentMethodKind {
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

/// Billing interval.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BillingInterval {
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

/// Subscription status.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SubscriptionStatus {
    /// Checkout started but payment isn't complete.
    Incomplete,
    /// Waiting for the bank mandate (Pix Automático).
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

/// Payment status.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PaymentStatus {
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

/// The kind of payment row.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PaymentKind {
    /// A one-time charge.
    OneTime,
    /// A subscription cycle charge.
    SubscriptionCycle,
    /// A refund row.
    Refund,
}

/// Where an entitlement grant originated.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EntitlementSourceType {
    /// Subscription state.
    Subscription,
    /// One-time payment.
    OneTimePayment,
    /// Manual operator grant.
    ManualGrant,
    /// Free tier.
    FreeTier,
}

/// One entitlement grant for an account.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EntitlementGrant {
    /// Grant identifier (UUIDv7).
    pub id: Uuid,
    /// Account receiving the entitlement.
    pub account_id: AccountId,
    /// Feature key.
    pub feature_key: String,
    /// How the grant was created.
    pub source_type: EntitlementSourceType,
    /// Source subscription/payment identifier, when applicable.
    pub source_id: Option<Uuid>,
    /// When the entitlement starts.
    pub granted_at: IsoDateTime,
    /// When the entitlement expires, or `None` for no expiry.
    pub expires_at: Option<IsoDateTime>,
    /// When the entitlement was explicitly revoked.
    pub revoked_at: Option<IsoDateTime>,
    /// Extra grant metadata.
    pub metadata: serde_json::Value,
}

impl EntitlementGrant {
    /// Whether the grant is active at `now`.
    ///
    /// A grant is active when it has not been revoked, has already started
    /// (`granted_at <= now`), and has not expired (`expires_at` is `None` or
    /// strictly greater than `now`).
    #[must_use]
    pub fn is_active_at(&self, now: jiff::Timestamp) -> bool {
        if self.revoked_at.is_some() {
            return false;
        }
        if self.granted_at.as_timestamp() > now {
            return false;
        }
        match self.expires_at {
            Some(expires_at) => expires_at.as_timestamp() > now,
            None => true,
        }
    }
}

/// The SHA-256 of a raw webhook body, as lowercase hex.
#[must_use]
pub fn compute_payload_sha256(raw_body: &[u8]) -> String {
    hex::encode(Sha256::digest(raw_body))
}

fn write_str(buffer: &mut Vec<u8>, value: &str) {
    let length = u64::try_from(value.len()).expect("webhook value length fits u64");
    buffer.extend_from_slice(&length.to_be_bytes());
    buffer.extend_from_slice(value.as_bytes());
}

fn write_opt(buffer: &mut Vec<u8>, value: Option<&str>) {
    match value {
        Some(value) => {
            buffer.push(1);
            write_str(buffer, value);
        }
        None => buffer.push(0),
    }
}

/// Compute the deterministic webhook deduplication key.
///
/// The key is the lowercase hex SHA-256 of six length-prefixed canonical
/// fields: provider, environment, event type, entity external id, entity
/// status, and event occurrence time. `provider_event_id` is deliberately not
/// part of the key, so AbacatePay manual dashboard redeliveries (which carry a
/// new event id) collide on `UNIQUE (provider, environment, dedup_key)`.
#[must_use]
pub fn compute_webhook_dedup_key(
    provider: BillingProviderId,
    environment: BillingEnvironment,
    event_type: &str,
    entity_external_id: Option<&str>,
    entity_status: Option<&str>,
    event_occurred_at: Option<IsoDateTime>,
) -> String {
    let mut buffer = Vec::new();
    write_str(&mut buffer, provider.as_str());
    write_str(&mut buffer, environment.as_str());
    write_str(&mut buffer, event_type);
    write_opt(&mut buffer, entity_external_id);
    write_opt(&mut buffer, entity_status);
    match event_occurred_at {
        Some(occurred_at) => {
            let formatted = occurred_at.to_rfc3339();
            write_opt(&mut buffer, Some(formatted.as_str()));
        }
        None => buffer.push(0),
    }
    hex::encode(Sha256::digest(&buffer))
}

/// A verified webhook event ready for deduplicated persistence.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BillingWebhookEvent {
    /// Provider that sent the event.
    pub provider: BillingProviderId,
    /// Provider environment.
    pub environment: BillingEnvironment,
    /// Provider event id, kept for audit only and never used for dedup.
    pub provider_event_id: Option<String>,
    /// Event type, such as `checkout.paid`.
    pub event_type: String,
    /// External identifier of the entity the event refers to.
    pub entity_external_id: Option<String>,
    /// Entity status from the payload.
    pub entity_status: Option<String>,
    /// When the event occurred according to the payload.
    pub event_occurred_at: Option<IsoDateTime>,
    /// Deterministic deduplication key.
    pub dedup_key: String,
    /// SHA-256 of the raw request body, as lowercase hex.
    pub payload_hash: String,
}

impl BillingWebhookEvent {
    /// Build a verified webhook event, computing [`Self::dedup_key`] and
    /// [`Self::payload_hash`] from the canonical fields and raw body.
    #[must_use]
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        provider: BillingProviderId,
        environment: BillingEnvironment,
        provider_event_id: Option<String>,
        event_type: impl Into<String>,
        entity_external_id: Option<String>,
        entity_status: Option<String>,
        event_occurred_at: Option<IsoDateTime>,
        raw_body: &[u8],
    ) -> Self {
        let event_type = event_type.into();
        let dedup_key = compute_webhook_dedup_key(
            provider,
            environment,
            &event_type,
            entity_external_id.as_deref(),
            entity_status.as_deref(),
            event_occurred_at,
        );
        let payload_hash = compute_payload_sha256(raw_body);
        Self {
            provider,
            environment,
            provider_event_id,
            event_type,
            entity_external_id,
            entity_status,
            event_occurred_at,
            dedup_key,
            payload_hash,
        }
    }
}

/// Request to start a checkout session.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreateCheckoutRequest {
    /// Account paying.
    pub account_id: AccountId,
    /// Internal plan slug.
    pub plan_key: String,
    /// Provider price identifier.
    pub provider_price_id: String,
    /// Billing interval.
    pub interval: BillingInterval,
    /// Amount to charge.
    pub amount: Money,
    /// Payment method requested.
    pub payment_method: PaymentMethodKind,
    /// URL to return to after a successful checkout.
    pub success_url: String,
    /// URL to return to after a canceled checkout.
    pub cancel_url: String,
    /// Optional payer metadata.
    pub payer: Option<PayerMetadata>,
    /// Optional free-trial length in days.
    pub trial_days: Option<u32>,
    /// Optional correlation/idempotency key sent to providers that accept one.
    pub correlation_id: Option<String>,
    /// Extra metadata attached to the checkout.
    pub metadata: BTreeMap<String, String>,
}

/// A created checkout session.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CheckoutSession {
    /// Provider that created the session.
    pub provider: BillingProviderId,
    /// Provider environment.
    pub environment: BillingEnvironment,
    /// Provider checkout/session identifier.
    pub external_id: String,
    /// Hosted checkout URL or embed target.
    pub url: String,
    /// Optional client secret for embedded flows.
    pub client_secret: Option<String>,
    /// Optional Pix copia-e-cola / QR payload.
    pub qr_code: Option<String>,
    /// Amount being charged.
    pub amount: Money,
    /// When the session expires.
    pub expires_at: Option<IsoDateTime>,
    /// Raw provider status.
    pub raw_status: Option<String>,
}

/// Request to cancel a subscription.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CancelSubscriptionRequest {
    /// Account that owns the subscription.
    pub account_id: AccountId,
    /// Provider subscription identifier.
    pub provider_subscription_id: String,
    /// Cancel at the end of the current period instead of immediately.
    pub at_period_end: bool,
}

/// Request to refund a payment.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RefundRequest {
    /// Account that owns the payment.
    pub account_id: AccountId,
    /// Provider payment identifier.
    pub provider_payment_id: String,
    /// Partial amount, or `None` for a full refund.
    pub amount: Option<Money>,
    /// Optional refund reason.
    pub reason: Option<String>,
    /// Optional idempotency key.
    pub idempotency_key: Option<String>,
}

/// Request to open a customer self-service portal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PortalRequest {
    /// Account that owns the customer.
    pub account_id: AccountId,
    /// Provider customer identifier.
    pub provider_customer_id: String,
    /// URL to return to from the portal.
    pub return_url: String,
}

/// A created customer portal session.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PortalSession {
    /// Portal URL.
    pub url: String,
    /// When the portal session expires.
    pub expires_at: Option<IsoDateTime>,
}

/// Canonical payment state as fetched from a provider.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CanonicalPayment {
    /// Provider.
    pub provider: BillingProviderId,
    /// Environment.
    pub environment: BillingEnvironment,
    /// Provider payment identifier.
    pub provider_payment_id: String,
    /// Provider subscription identifier, for cycle charges.
    pub provider_subscription_id: Option<String>,
    /// Provider customer identifier.
    pub provider_customer_id: Option<String>,
    /// Internal account identifier, once attributed.
    pub account_id: Option<AccountId>,
    /// Payment kind.
    pub kind: PaymentKind,
    /// Canonical status.
    pub status: PaymentStatus,
    /// Charged amount.
    pub amount: Money,
    /// Refunded amount.
    pub refunded_amount: Money,
    /// Our correlation/idempotency key, when known.
    pub correlation_id: Option<String>,
    /// When the payment succeeded.
    pub paid_at: Option<IsoDateTime>,
    /// When the payment expires.
    pub expires_at: Option<IsoDateTime>,
    /// Provider's last update time.
    pub provider_updated_at: Option<IsoDateTime>,
    /// Raw provider status.
    pub raw_status: Option<String>,
}

/// Canonical subscription state as fetched from a provider.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CanonicalSubscription {
    /// Provider.
    pub provider: BillingProviderId,
    /// Environment.
    pub environment: BillingEnvironment,
    /// Provider subscription identifier.
    pub provider_subscription_id: String,
    /// Provider customer identifier.
    pub provider_customer_id: Option<String>,
    /// Internal account identifier, once attributed.
    pub account_id: Option<AccountId>,
    /// Internal plan slug.
    pub plan_key: Option<String>,
    /// Provider price identifier.
    pub provider_price_id: Option<String>,
    /// Canonical status.
    pub status: SubscriptionStatus,
    /// Payment method kind.
    pub payment_method_kind: PaymentMethodKind,
    /// Recurring amount.
    pub amount: Money,
    /// Billing interval.
    pub interval: BillingInterval,
    /// When a trial ends.
    pub trial_ends_at: Option<IsoDateTime>,
    /// Current period start.
    pub current_period_start: Option<IsoDateTime>,
    /// Current period end.
    pub current_period_end: Option<IsoDateTime>,
    /// Whether cancellation takes effect at period end.
    pub cancel_at_period_end: bool,
    /// When the subscription was canceled.
    pub canceled_at: Option<IsoDateTime>,
    /// Provider's last update time.
    pub provider_updated_at: Option<IsoDateTime>,
    /// Raw provider status.
    pub raw_status: Option<String>,
}

/// Canonical refund state as fetched from a provider.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CanonicalRefund {
    /// Provider.
    pub provider: BillingProviderId,
    /// Environment.
    pub environment: BillingEnvironment,
    /// Provider refund identifier.
    pub provider_refund_id: String,
    /// Provider payment identifier being refunded.
    pub provider_payment_id: String,
    /// Refunded amount.
    pub amount: Money,
    /// Canonical status.
    pub status: PaymentStatus,
    /// When the refund was created.
    pub created_at: Option<IsoDateTime>,
    /// Raw provider status.
    pub raw_status: Option<String>,
}

/// Canonical billing state returned by provider reconciliation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum CanonicalBillingState {
    /// A payment.
    Payment(CanonicalPayment),
    /// A subscription.
    Subscription(CanonicalSubscription),
}

/// Fail-closed webhook verification errors.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum WebhookError {
    /// The signing secret is absent or empty.
    #[error("the webhook signing secret is not configured")]
    MissingSecret,
    /// The signature is absent or does not match the raw body.
    #[error("the webhook signature is invalid")]
    InvalidSignature,
    /// The signed timestamp is outside the allowed tolerance.
    #[error("the webhook timestamp is expired or outside the allowed tolerance")]
    ExpiredTimestamp,
    /// The payload belongs to another billing environment.
    #[error("the webhook payload environment does not match this adapter")]
    EnvironmentMismatch,
    /// The payload could not be parsed.
    #[error("the webhook payload is malformed: {0}")]
    MalformedPayload(String),
    /// Verification could not be performed (for example, keys unavailable).
    #[error("webhook verification is unavailable: {0}")]
    VerificationUnavailable(String),
}

/// Errors raised by billing adapters and operations.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum BillingError {
    /// The provider or payment method lacks the requested capability.
    #[error("billing capability `{0}` is not supported")]
    UnsupportedCapability(&'static str),
    /// The request is invalid for this provider.
    #[error("invalid billing request: {0}")]
    InvalidRequest(String),
    /// The provider object was not found.
    #[error("billing object not found: {0}")]
    NotFound(String),
    /// The provider returned an error status.
    #[error("billing provider error (status {status:?}): {message}")]
    Provider {
        /// HTTP status code, when available.
        status: Option<u16>,
        /// Error message.
        message: String,
    },
    /// The provider rate limit was exceeded.
    #[error("billing provider rate limit exceeded")]
    RateLimited,
    /// Webhook verification failed.
    #[error(transparent)]
    Webhook(#[from] WebhookError),
}

/// A provider-independent billing adapter.
#[async_trait]
pub trait BillingProvider: Send + Sync {
    /// The provider this adapter talks to.
    fn id(&self) -> BillingProviderId;

    /// Whether this adapter is configured for sandbox or live.
    fn environment(&self) -> BillingEnvironment;

    /// Capability flags for the provider as a whole.
    fn capabilities(&self) -> ProviderCapabilities;

    /// Capability flags for a specific payment method, when they differ from
    /// the adapter-wide defaults.
    fn capabilities_for_method(&self, _method: PaymentMethodKind) -> ProviderCapabilities {
        self.capabilities()
    }

    /// Tax-id policy for a merchant country.
    fn tax_id_policy_for(&self, _merchant_country: CountryCode) -> TaxIdPolicy {
        self.capabilities().pix_tax_id_policy
    }

    /// Create a checkout session.
    ///
    /// # Errors
    ///
    /// Returns [`BillingError`] when the provider rejects the request or the
    /// capability is unsupported.
    async fn create_checkout(
        &self,
        req: CreateCheckoutRequest,
    ) -> Result<CheckoutSession, BillingError>;

    /// Cancel a subscription.
    ///
    /// # Errors
    ///
    /// Returns [`BillingError`] when the provider rejects the request.
    async fn cancel_subscription(
        &self,
        req: CancelSubscriptionRequest,
    ) -> Result<CanonicalSubscription, BillingError>;

    /// Verify a webhook signature and parse the payload into a canonical event.
    ///
    /// # Errors
    ///
    /// Returns [`WebhookError`] fail-closed when the secret is missing, the
    /// signature is invalid, the timestamp is stale, the environment mismatches,
    /// or verification is unavailable.
    async fn verify_webhook(
        &self,
        headers: &http::HeaderMap,
        raw_body: &[u8],
    ) -> Result<BillingWebhookEvent, WebhookError>;

    /// Fetch canonical payment state from the provider.
    ///
    /// # Errors
    ///
    /// Returns [`BillingError`] when the provider lookup fails.
    async fn reconcile_payment(
        &self,
        provider_payment_id: &str,
    ) -> Result<CanonicalPayment, BillingError>;

    /// Fetch canonical subscription state from the provider.
    ///
    /// # Errors
    ///
    /// Returns [`BillingError`] when the provider lookup fails.
    async fn reconcile_subscription(
        &self,
        provider_subscription_id: &str,
    ) -> Result<CanonicalSubscription, BillingError>;

    /// Refund a payment, when the capability is supported.
    ///
    /// # Errors
    ///
    /// Returns [`BillingError::UnsupportedCapability`] by default, or the
    /// provider error when the call is implemented and fails.
    async fn refund_payment(&self, _req: RefundRequest) -> Result<CanonicalRefund, BillingError> {
        Err(BillingError::UnsupportedCapability("refund_payment"))
    }

    /// Create a customer self-service portal session, when supported.
    ///
    /// # Errors
    ///
    /// Returns [`BillingError::UnsupportedCapability`] by default, or the
    /// provider error when the call is implemented and fails.
    async fn create_portal_session(
        &self,
        _req: PortalRequest,
    ) -> Result<PortalSession, BillingError> {
        Err(BillingError::UnsupportedCapability("create_portal_session"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn country_and_currency_codes_validate_and_serialize_as_strings() {
        let br = CountryCode::new("BR").unwrap();
        assert_eq!(br, CountryCode::BR);
        assert_eq!(br.as_str(), "BR");
        assert_eq!(br.to_string(), "BR");
        assert_eq!("US".parse::<CountryCode>().unwrap(), CountryCode::US);
        assert_eq!(CountryCode::try_from(String::from("BR")).unwrap(), br);
        assert_eq!(String::from(br), "BR");
        assert_eq!(serde_json::to_string(&br).unwrap(), "\"BR\"");
        assert_eq!(serde_json::from_str::<CountryCode>("\"US\"").unwrap(), CountryCode::US);
        assert!(serde_json::from_str::<CountryCode>("\"br\"").is_err());
        assert!(CountryCode::new("br").is_err());
        assert!(CountryCode::new("BRA").is_err());
        assert!(CountryCode::new("B1").is_err());
        assert!(CountryCode::new("").is_err());

        let brl = CurrencyCode::new("BRL").unwrap();
        assert_eq!(brl, CurrencyCode::BRL);
        assert_eq!(brl.as_str(), "BRL");
        assert_eq!(brl.to_string(), "BRL");
        assert_eq!("USD".parse::<CurrencyCode>().unwrap(), CurrencyCode::USD);
        assert_eq!(CurrencyCode::EUR.as_str(), "EUR");
        assert_eq!(String::from(brl), "BRL");
        assert_eq!(serde_json::to_string(&brl).unwrap(), "\"BRL\"");
        assert_eq!(serde_json::from_str::<CurrencyCode>("\"EUR\"").unwrap(), CurrencyCode::EUR);
        assert!(serde_json::from_str::<CurrencyCode>("\"brl\"").is_err());
        assert!(CurrencyCode::new("brl").is_err());
        assert!(CurrencyCode::new("BR").is_err());
        assert!(CurrencyCode::new("BR1").is_err());
        assert!(CurrencyCode::new("USDT").is_err());
    }

    #[test]
    fn currency_minor_unit_exponents_match_iso_4217() {
        for code in [
            "BIF", "CLP", "DJF", "GNF", "ISK", "JPY", "KMF", "KRW", "PYG", "RWF", "UGX",
            "VND", "VUV", "XAF", "XOF", "XPF",
        ] {
            assert_eq!(CurrencyCode::new(code).unwrap().minor_unit_exponent(), 0, "{code}");
        }
        for code in ["BHD", "IQD", "JOD", "KWD", "LYD", "OMR", "TND"] {
            assert_eq!(CurrencyCode::new(code).unwrap().minor_unit_exponent(), 3, "{code}");
        }
        for code in ["BRL", "USD", "EUR", "GBP", "CAD", "ARS"] {
            assert_eq!(CurrencyCode::new(code).unwrap().minor_unit_exponent(), 2, "{code}");
        }
    }

    #[test]
    fn money_arithmetic_only_combines_matching_currencies() {
        let ten = Money::new(10, CurrencyCode::BRL);
        let five = Money::new(5, CurrencyCode::BRL);
        assert_eq!(ten.checked_add(five), Some(Money::new(15, CurrencyCode::BRL)));
        assert_eq!(ten.checked_sub(five), Some(Money::new(5, CurrencyCode::BRL)));
        assert_eq!(five.checked_sub(ten), Some(Money::new(-5, CurrencyCode::BRL)));
        assert_eq!(
            ten.checked_add(Money::new(5, CurrencyCode::USD)),
            None
        );
        assert_eq!(
            ten.checked_sub(Money::new(5, CurrencyCode::USD)),
            None
        );
        assert!(Money::new(0, CurrencyCode::BRL).is_zero());
        assert!(!ten.is_zero());
        assert!(Money::new(-1, CurrencyCode::BRL).is_negative());
        assert!(!ten.is_negative());
        assert_eq!(Money::new(i64::MAX, CurrencyCode::USD).checked_add(Money::new(1, CurrencyCode::USD)), None);
    }

    #[test]
    fn payer_metadata_debug_redacts_every_pii_field() {
        let cpf = "123.456.789-09";
        let phone = "+55 11 99999-0000";
        let token = "tok_live_S3NT1N3L";
        let invoice_url = "https://provider.test/invoices/42";
        let payer = PayerMetadata {
            email: "payer@example.test".to_owned(),
            name: Some("Ada Lovelace".to_owned()),
            tax_id: Some(cpf.to_owned()),
            tax_id_type: Some("br_cpf".to_owned()),
            phone: Some(phone.to_owned()),
            country: Some(CountryCode::BR),
            extra: BTreeMap::from([
                ("provider_token".to_owned(), token.to_owned()),
                ("invoice_url".to_owned(), invoice_url.to_owned()),
            ]),
        };
        let debug = format!("{payer:?}");

        for leaked in [
            "payer@example.test",
            "Ada Lovelace",
            cpf,
            "12345678909",
            phone,
            "99999",
            token,
            invoice_url,
        ] {
            assert!(!debug.contains(leaked), "`{leaked}` leaked: {debug}");
        }

        // Non-PII tags and `extra` key names stay readable; only values go.
        assert!(debug.contains("br_cpf"), "{debug}");
        assert!(debug.contains("Some(CountryCode([66, 82]))"), "{debug}");
        assert!(debug.contains("provider_token"), "{debug}");
        assert!(debug.contains("invoice_url"), "{debug}");
        assert!(debug.contains("Some(\"[redacted]\")"), "{debug}");

        let empty = PayerMetadata::default();
        let debug = format!("{empty:?}");
        assert!(debug.contains("email: \"\""), "{debug}");
        assert!(debug.contains("tax_id: None"), "{debug}");
        assert!(debug.contains("phone: None"), "{debug}");
        assert!(!debug.contains("[redacted]"), "{debug}");
    }

    #[test]
    fn payload_hash_is_lowercase_sha256_hex() {
        let hash = compute_payload_sha256(b"hello");
        assert_eq!(
            hash,
            "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824"
        );
        assert_eq!(hash.len(), 64);
        assert!(hash.bytes().all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase()));
    }

    #[test]
    fn webhook_dedup_key_is_deterministic_and_boundary_safe() {
        let occurred_at = IsoDateTime::parse_rfc3339("2026-12-19T12:00:00Z").unwrap();
        let base = compute_webhook_dedup_key(
            BillingProviderId::Stripe,
            BillingEnvironment::Live,
            "checkout.session.completed",
            Some("cs_123"),
            Some("paid"),
            Some(occurred_at),
        );
        assert_eq!(
            base,
            compute_webhook_dedup_key(
                BillingProviderId::Stripe,
                BillingEnvironment::Live,
                "checkout.session.completed",
                Some("cs_123"),
                Some("paid"),
                Some(occurred_at),
            )
        );
        assert_eq!(base.len(), 64);
        assert!(base.bytes().all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase()));

        // Every canonical field contributes and changing one changes the key.
        let variants = [
            compute_webhook_dedup_key(
                BillingProviderId::Polar,
                BillingEnvironment::Live,
                "checkout.session.completed",
                Some("cs_123"),
                Some("paid"),
                Some(occurred_at),
            ),
            compute_webhook_dedup_key(
                BillingProviderId::Stripe,
                BillingEnvironment::Sandbox,
                "checkout.session.completed",
                Some("cs_123"),
                Some("paid"),
                Some(occurred_at),
            ),
            compute_webhook_dedup_key(
                BillingProviderId::Stripe,
                BillingEnvironment::Live,
                "checkout.session.async_payment_succeeded",
                Some("cs_123"),
                Some("paid"),
                Some(occurred_at),
            ),
            compute_webhook_dedup_key(
                BillingProviderId::Stripe,
                BillingEnvironment::Live,
                "checkout.session.completed",
                Some("cs_124"),
                Some("paid"),
                Some(occurred_at),
            ),
            compute_webhook_dedup_key(
                BillingProviderId::Stripe,
                BillingEnvironment::Live,
                "checkout.session.completed",
                Some("cs_123"),
                Some("unpaid"),
                Some(occurred_at),
            ),
            compute_webhook_dedup_key(
                BillingProviderId::Stripe,
                BillingEnvironment::Live,
                "checkout.session.completed",
                Some("cs_123"),
                Some("paid"),
                None,
            ),
        ];
        for variant in variants {
            assert_ne!(base, variant);
        }

        // Without length framing, ("ab", "c") and ("a", "bc") could concatenate identically.
        let left = compute_webhook_dedup_key(
            BillingProviderId::Stripe,
            BillingEnvironment::Live,
            "event",
            Some("ab"),
            Some("c"),
            None,
        );
        let right = compute_webhook_dedup_key(
            BillingProviderId::Stripe,
            BillingEnvironment::Live,
            "event",
            Some("a"),
            Some("bc"),
            None,
        );
        assert_ne!(left, right);

        // Option presence is tagged, so Some("x") differs from None and from shifting fields.
        let present = compute_webhook_dedup_key(
            BillingProviderId::Stripe,
            BillingEnvironment::Live,
            "event",
            Some("x"),
            None,
            None,
        );
        let absent = compute_webhook_dedup_key(
            BillingProviderId::Stripe,
            BillingEnvironment::Live,
            "event",
            None,
            Some("x"),
            None,
        );
        assert_ne!(present, absent);
    }

    #[test]
    fn webhook_dedup_key_normalizes_offsets_and_ignores_raw_body_bytes() {
        // The same instant expressed with a UTC offset and in UTC must dedup.
        let offset = IsoDateTime::parse_rfc3339("2026-12-19T09:00:00-03:00").unwrap();
        let utc = IsoDateTime::parse_rfc3339("2026-12-19T12:00:00Z").unwrap();
        assert_eq!(offset.to_rfc3339(), utc.to_rfc3339());

        let from_offset = compute_webhook_dedup_key(
            BillingProviderId::AbacatePay,
            BillingEnvironment::Live,
            "checkout.paid",
            Some("chk_123"),
            Some("paid"),
            Some(offset),
        );
        let from_utc = compute_webhook_dedup_key(
            BillingProviderId::AbacatePay,
            BillingEnvironment::Live,
            "checkout.paid",
            Some("chk_123"),
            Some("paid"),
            Some(utc),
        );
        assert_eq!(from_offset, from_utc, "dedup must be offset-insensitive");

        // Whitespace and key order in the raw body never enter the dedup key,
        // so a reformatted redelivery still collides; only the audit-only
        // payload hash changes.
        let compact = BillingWebhookEvent::new(
            BillingProviderId::AbacatePay,
            BillingEnvironment::Live,
            Some("evt_1".to_owned()),
            "checkout.paid",
            Some("chk_123".to_owned()),
            Some("paid".to_owned()),
            Some(utc),
            br#"{"id":"evt_1","status":"paid"}"#,
        );
        let spaced = BillingWebhookEvent::new(
            BillingProviderId::AbacatePay,
            BillingEnvironment::Live,
            Some("evt_1".to_owned()),
            "checkout.paid",
            Some("chk_123".to_owned()),
            Some("paid".to_owned()),
            Some(offset),
            b"{\n  \"id\": \"evt_1\", \"status\": \"paid\"\n}",
        );
        assert_eq!(compact.dedup_key, spaced.dedup_key);
        assert_ne!(compact.payload_hash, spaced.payload_hash);
    }

    #[test]
    fn abacatepay_manual_redelivery_collides_on_dedup_key() {
        let occurred_at = IsoDateTime::parse_rfc3339("2026-12-19T12:00:00Z").unwrap();
        let first = BillingWebhookEvent::new(
            BillingProviderId::AbacatePay,
            BillingEnvironment::Live,
            Some("evt_manual_1".to_owned()),
            "checkout.paid",
            Some("chk_123".to_owned()),
            Some("paid".to_owned()),
            Some(occurred_at),
            br#"{"id":"evt_manual_1","status":"paid"}"#,
        );
        let redelivery = BillingWebhookEvent::new(
            BillingProviderId::AbacatePay,
            BillingEnvironment::Live,
            Some("evt_manual_2".to_owned()),
            "checkout.paid",
            Some("chk_123".to_owned()),
            Some("paid".to_owned()),
            Some(occurred_at),
            br#"{"id":"evt_manual_2","status":"paid"}"#,
        );
        assert_ne!(first.provider_event_id, redelivery.provider_event_id);
        assert_ne!(first.payload_hash, redelivery.payload_hash);
        assert_eq!(first.dedup_key, redelivery.dedup_key);
        assert_eq!(first.dedup_key.len(), 64);
    }

    #[test]
    fn entitlement_grant_active_window() {
        let base: jiff::Timestamp = "2026-12-19T12:00:00Z".parse().unwrap();
        let granted_at = IsoDateTime::from_timestamp(base);
        let expires_at = IsoDateTime::parse_rfc3339("2026-12-20T12:00:00Z").unwrap();
        let mut grant = EntitlementGrant {
            id: Uuid::now_v7(),
            account_id: AccountId::new(),
            feature_key: "billing.pro".to_owned(),
            source_type: EntitlementSourceType::Subscription,
            source_id: None,
            granted_at,
            expires_at: Some(expires_at),
            revoked_at: None,
            metadata: json!({ "plan": "pro" }),
        };

        let before: jiff::Timestamp = "2026-12-19T11:59:59Z".parse().unwrap();
        let at_grant: jiff::Timestamp = "2026-12-19T12:00:00Z".parse().unwrap();
        let active: jiff::Timestamp = "2026-12-20T11:59:59Z".parse().unwrap();
        let at_expiry: jiff::Timestamp = "2026-12-20T12:00:00Z".parse().unwrap();

        assert!(!grant.is_active_at(before));
        assert!(grant.is_active_at(at_grant));
        assert!(grant.is_active_at(active));
        assert!(!grant.is_active_at(at_expiry));

        grant.expires_at = None;
        assert!(grant.is_active_at(active));

        grant.revoked_at = Some(IsoDateTime::from_timestamp(active));
        assert!(!grant.is_active_at(active));
    }

    #[test]
    fn provider_capabilities_serde_is_camel_case_and_exports_tax_policy() {
        let capabilities = ProviderCapabilities {
            one_time_checkout: true,
            hosted_checkout: true,
            embedded_or_qr_checkout: false,
            recurring_card: true,
            pix_one_time: false,
            pix_automatico: false,
            pix_manual_rebilling: false,
            free_trials: true,
            coupons: true,
            seat_quantity_pricing: false,
            metered_usage_billing: false,
            prepaid_credits: false,
            customer_portal: true,
            partial_refunds: true,
            refunds_subscription_charges: true,
            cancel_at_period_end: true,
            mid_cycle_plan_change: false,
            is_merchant_of_record: false,
            pix_tax_id_policy: TaxIdPolicy::Optional,
            webhook_has_timestamp: true,
        };
        let value = serde_json::to_value(capabilities).unwrap();
        assert_eq!(value["pixTaxIdPolicy"], "optional");
        assert_eq!(value["webhookHasTimestamp"], true);
        assert_eq!(value["isMerchantOfRecord"], false);
        assert_eq!(value["refundsSubscriptionCharges"], true);
    }

    #[test]
    fn billing_provider_and_environment_parse_and_display() {
        assert_eq!(BillingProviderId::Stripe.as_str(), "stripe");
        assert_eq!(BillingProviderId::AbacatePay.to_string(), "abacate_pay");
        assert_eq!(
            "abacate_pay".parse::<BillingProviderId>().unwrap(),
            BillingProviderId::AbacatePay
        );
        assert!("unknown".parse::<BillingProviderId>().is_err());
        assert_eq!(BillingEnvironment::Sandbox.as_str(), "sandbox");
        assert_eq!("live".parse::<BillingEnvironment>().unwrap(), BillingEnvironment::Live);
        assert!("prod".parse::<BillingEnvironment>().is_err());
    }

    #[test]
    fn pricing_mode_default_serde_display_and_parse() {
        assert_eq!(PricingMode::default(), PricingMode::Fixed);
        assert_eq!(PricingMode::Fixed.as_str(), "fixed");
        assert_eq!(PricingMode::PayWhatYouWant.as_str(), "pay_what_you_want");
        assert_eq!(PricingMode::Fixed.to_string(), "fixed");
        assert_eq!(PricingMode::PayWhatYouWant.to_string(), "pay_what_you_want");

        let fixed_json = serde_json::to_string(&PricingMode::Fixed).unwrap();
        let pwyw_json = serde_json::to_string(&PricingMode::PayWhatYouWant).unwrap();
        assert_eq!(fixed_json, "\"fixed\"");
        assert_eq!(pwyw_json, "\"pay_what_you_want\"");
        assert_eq!(
            serde_json::from_str::<PricingMode>(&fixed_json).unwrap(),
            PricingMode::Fixed
        );
        assert_eq!(
            serde_json::from_str::<PricingMode>(&pwyw_json).unwrap(),
            PricingMode::PayWhatYouWant
        );

        assert_eq!("fixed".parse::<PricingMode>().unwrap(), PricingMode::Fixed);
        assert_eq!(
            "pay_what_you_want".parse::<PricingMode>().unwrap(),
            PricingMode::PayWhatYouWant
        );
        assert!("pwyw".parse::<PricingMode>().is_err());
        assert!("".parse::<PricingMode>().is_err());
    }
}
