//! Core billing orchestration: catalog management, capability-driven checkout
//! / cancellation / refunds / portal, fail-closed webhook ingestion, cross-tenant
//! ownership checks, monotonic reconciliation, and entitlement recomputation.

use kit_core::billing::{
    BillingEnvironment, BillingError, BillingInterval, BillingProviderId, BillingWebhookEvent,
    EntitlementSourceType, PaymentKind, PaymentMethodKind, PaymentStatus, SubscriptionStatus,
    WebhookError,
};
use kit_core::i18n::IsoDateTime;
use kit_core::tenancy::AccountId;

#[cfg(feature = "postgres")]
use {
    crate::crypto::{BillingPiiCipher, CryptoError, scrub_webhook_payload},
    crate::dto::{
        BillingIntervalDto, BillingOverviewPageProps, EntitlementDto, PaymentDto, PlanDto,
        PlanPriceDto, PricingModeDto, PublicCheckoutOutcome, PublicCheckoutPageProps,
        PublicCheckoutPlanDto, PublicLeadGrantDto, SubscriptionDto,
    },
    crate::provider::BillingConfig,
    crate::registry::BillingProviderRegistry,
    kit_core::billing::{
        CancelSubscriptionRequest, CanonicalPayment, CanonicalRefund, CanonicalSubscription,
        CheckoutSession, CreateCheckoutRequest, CurrencyCode, Money, PayerMetadata, PortalRequest,
        PortalSession, PricingMode, RefundRequest, TaxIdPolicy,
    },
    kit_core::tenancy::with_tenant_tx,
    laravel::db,
    std::sync::Arc,
    uuid::Uuid,
};

/// Maximum minor-unit integer safe to represent as a JavaScript `number`
/// (`Number.MAX_SAFE_INTEGER`, `2^53 - 1`).
pub const MAX_SAFE_MINOR_UNITS: i64 = 9_007_199_254_740_991;

/// Errors raised by [`BillingService`].
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum BillingServiceError {
    /// No adapter is registered for `(provider, environment)`.
    #[error("no billing provider registered for `{provider}` ({environment})")]
    ProviderNotRegistered {
        /// Provider slug.
        provider: BillingProviderId,
        /// Environment.
        environment: BillingEnvironment,
    },
    /// Underlying provider adapter error.
    #[error(transparent)]
    Provider(#[from] BillingError),
    /// Fail-closed webhook verification error.
    #[error(transparent)]
    Webhook(#[from] WebhookError),
    /// Requested entity was not found.
    #[error("{0} not found: {1}")]
    NotFound(&'static str, String),
    /// Resolved owning account differs from the canonical payload account.
    #[error("cross-tenant account mismatch: resolved `{resolved}`, canonical `{canonical}`")]
    CrossTenantMismatch {
        /// Account resolved from the database.
        resolved: AccountId,
        /// Account reported by the canonical provider object.
        canonical: AccountId,
    },
    /// Webhook or reconciliation object could not be attributed to any account.
    #[error("unable to attribute billing object `{0}` to an account")]
    UnattributableEvent(String),
    /// Refund request exceeds the remaining refundable balance on the parent payment.
    #[error("refund amount {requested} exceeds remaining refundable balance {remaining}")]
    RefundExceedsRemaining {
        /// Requested refund amount in minor units.
        requested: i64,
        /// Remaining refundable balance in minor units.
        remaining: i64,
    },
    /// Invalid request parameter or domain invariant violation.
    #[error("invalid billing operation: {0}")]
    InvalidRequest(String),
    /// PII encryption/decryption failure.
    #[error("billing PII encryption error: {0}")]
    Crypto(String),
    /// Database error.
    #[error("billing database error: {0}")]
    Database(String),
}

/// Compute the lowercase hex SHA-256 digest of a raw public lead capability token.
#[must_use]
pub fn hash_public_lead_token(raw_token: &str) -> String {
    use sha2::{Digest, Sha256};

    hex::encode(Sha256::digest(raw_token.as_bytes()))
}

/// Validate a guest checkout email address after trimming and ASCII-lowercasing.
#[must_use]
pub fn is_valid_public_email(email: &str) -> bool {
    let normalized = email.trim().to_ascii_lowercase();
    if normalized.is_empty() || normalized.len() > 254 {
        return false;
    }
    if normalized
        .chars()
        .any(|ch| ch.is_whitespace() || ch.is_control())
    {
        return false;
    }
    let Some((local, domain)) = normalized.split_once('@') else {
        return false;
    };
    if domain.contains('@')
        || local.is_empty()
        || local.len() > 64
        || local.starts_with('.')
        || local.ends_with('.')
        || local.contains("..")
    {
        return false;
    }
    domain.contains('.')
        && !domain.starts_with('.')
        && !domain.ends_with('.')
        && domain
            .split('.')
            .all(|label| !label.is_empty() && !label.starts_with('-') && !label.ends_with('-'))
}

/// Extract an optional `public_lead_id` UUID from common webhook payload shapes.
#[must_use]
pub fn extract_public_lead_id(payload: &serde_json::Value) -> Option<uuid::Uuid> {
    let parse = |value: &serde_json::Value| {
        value
            .as_str()
            .map(str::trim)
            .and_then(|raw| uuid::Uuid::parse_str(raw).ok())
    };

    if let Some(id) = payload
        .get("metadata")
        .and_then(|m| m.get("public_lead_id"))
        .and_then(parse)
    {
        return Some(id);
    }
    if let Some(id) = payload
        .get("data")
        .and_then(|d| d.get("object"))
        .and_then(|o| o.get("metadata"))
        .and_then(|m| m.get("public_lead_id"))
        .and_then(parse)
    {
        return Some(id);
    }
    if let Some(id) = payload
        .get("data")
        .and_then(|d| d.get("metadata"))
        .and_then(|m| m.get("public_lead_id"))
        .and_then(parse)
    {
        return Some(id);
    }
    if let Some(entries) = payload
        .get("charge")
        .and_then(|c| c.get("additionalInfo"))
        .and_then(serde_json::Value::as_array)
    {
        for entry in entries {
            if entry.get("key").and_then(serde_json::Value::as_str) == Some("public_lead_id")
                && let Some(id) = entry.get("value").and_then(parse)
            {
                return Some(id);
            }
        }
    }
    None
}

#[cfg(feature = "postgres")]
fn generate_public_lead_token() -> Result<(String, String), BillingServiceError> {
    use base64::Engine as _;

    let mut bytes = [0_u8; 32];
    getrandom::fill(&mut bytes).map_err(|_| CryptoError::RandomnessFailed)?;
    let raw_token = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes);
    let token_hash = hash_public_lead_token(&raw_token);
    Ok((raw_token, token_hash))
}

#[cfg(feature = "postgres")]
async fn set_public_lead_token_hash_tx(
    tx: &mut db::Transaction<'_>,
    token_hash: &str,
) -> laravel::Result<()> {
    let hash_param = token_hash.to_owned();
    let applied = db::query!(
        tx,
        "SELECT set_config('app.public_lead_token_hash', {hash_param}, true)"
    )
    .scalar::<String>()
    .await?;
    if applied.as_deref() != Some(token_hash) {
        return Err(laravel::abort_with(
            laravel::http::StatusCode::INTERNAL_SERVER_ERROR,
            "the public lead token scope could not be verified",
        ));
    }
    Ok(())
}

/// Outcome of [`BillingService::ingest_webhook`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IngestWebhookOutcome {
    /// Newly inserted webhook event row ID, or `None` when deduplicated.
    pub event_id: Option<uuid::Uuid>,
    /// `true` when the `(provider, environment, dedup_key)` already existed.
    pub duplicate: bool,
    /// Verified canonical webhook event metadata.
    pub event: BillingWebhookEvent,
}

/// Routing decision for a verified webhook event type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WebhookRoute {
    Subscription,
    Payment,
    Ignored,
}

fn classify_webhook_event(event_type: &str) -> WebhookRoute {
    let event_lower = event_type.to_ascii_lowercase();
    if event_lower.contains("subscription") || event_lower.contains("pix_automatic") {
        WebhookRoute::Subscription
    } else if event_lower.contains("payment")
        || event_lower.contains("charge")
        || event_lower.contains("checkout")
        || event_lower.contains("invoice")
        || event_lower.contains("refund")
        || event_lower.contains("order")
    {
        WebhookRoute::Payment
    } else {
        WebhookRoute::Ignored
    }
}

/// Whether a subscription status is terminal (never resurrects).
#[must_use]
pub const fn is_terminal_subscription_status(status: SubscriptionStatus) -> bool {
    matches!(
        status,
        SubscriptionStatus::Canceled | SubscriptionStatus::Expired
    )
}

/// Monotonic ordering rank for subscription states used only when both updates
/// lack `provider_updated_at`.
#[must_use]
pub const fn subscription_status_rank(status: SubscriptionStatus) -> u8 {
    match status {
        SubscriptionStatus::Incomplete => 10,
        SubscriptionStatus::AwaitingMandate => 20,
        SubscriptionStatus::Trialing => 30,
        SubscriptionStatus::Active => 40,
        SubscriptionStatus::PastDue => 50,
        SubscriptionStatus::Paused => 60,
        SubscriptionStatus::Canceled => 70,
        SubscriptionStatus::Expired => 80,
    }
}

/// Decide whether an incoming canonical subscription snapshot should overwrite
/// the persisted row.
///
/// Rules:
/// - Terminal `Canceled`/`Expired` subscriptions never resurrect to a
///   non-terminal status.
/// - When both timestamps exist, the incoming update must be `>= existing`.
/// - An untimestamped update never overwrites a timestamped row.
/// - A timestamped update advances an untimestamped row (unless resurrecting a
///   terminal status).
/// - When neither carries a timestamp, only equal-or-higher rank applies.
#[must_use]
pub fn should_apply_subscription_update(
    existing_status: SubscriptionStatus,
    existing_updated_at: Option<IsoDateTime>,
    incoming_status: SubscriptionStatus,
    incoming_updated_at: Option<IsoDateTime>,
) -> bool {
    if is_terminal_subscription_status(existing_status)
        && !is_terminal_subscription_status(incoming_status)
    {
        return false;
    }

    match (existing_updated_at, incoming_updated_at) {
        (Some(existing), Some(incoming)) => incoming.as_timestamp() >= existing.as_timestamp(),
        (Some(_), None) => false,
        (None, Some(_)) => true,
        (None, None) => {
            subscription_status_rank(incoming_status) >= subscription_status_rank(existing_status)
        }
    }
}

/// Monotonic ordering rank for payment states.
#[must_use]
pub const fn payment_status_rank(status: PaymentStatus) -> u8 {
    match status {
        PaymentStatus::Pending => 10,
        PaymentStatus::Processing => 20,
        PaymentStatus::Failed | PaymentStatus::Expired => 30,
        PaymentStatus::Succeeded => 40,
        PaymentStatus::RefundPending => 50,
        PaymentStatus::PartiallyRefunded => 60,
        PaymentStatus::Refunded => 70,
        PaymentStatus::Disputed => 80,
    }
}

/// Decide whether an incoming canonical payment snapshot should overwrite the
/// persisted row.
///
/// Rules:
/// - `Disputed` never transitions to any other status.
/// - `Refunded` never transitions back to anything except `Disputed` or `Refunded`.
/// - `Succeeded`, `RefundPending`, and `PartiallyRefunded` never regress to
///   `Pending`, `Processing`, `Failed`, or `Expired` (nor back to `Succeeded`
///   from `RefundPending`/`PartiallyRefunded`).
/// - When both timestamps exist, incoming must be `>= existing`.
/// - An untimestamped update never overwrites a timestamped row.
/// - When neither has a timestamp, only equal-or-higher rank applies.
#[must_use]
pub fn should_apply_payment_update(
    existing_status: PaymentStatus,
    existing_updated_at: Option<IsoDateTime>,
    incoming_status: PaymentStatus,
    incoming_updated_at: Option<IsoDateTime>,
) -> bool {
    match existing_status {
        PaymentStatus::Disputed if incoming_status != PaymentStatus::Disputed => return false,
        PaymentStatus::Refunded
            if !matches!(
                incoming_status,
                PaymentStatus::Refunded | PaymentStatus::Disputed
            ) =>
        {
            return false;
        }
        PaymentStatus::PartiallyRefunded | PaymentStatus::RefundPending
            if matches!(
                incoming_status,
                PaymentStatus::Pending
                    | PaymentStatus::Processing
                    | PaymentStatus::Failed
                    | PaymentStatus::Expired
                    | PaymentStatus::Succeeded
            ) =>
        {
            return false;
        }
        PaymentStatus::Succeeded
            if matches!(
                incoming_status,
                PaymentStatus::Pending
                    | PaymentStatus::Processing
                    | PaymentStatus::Failed
                    | PaymentStatus::Expired
            ) =>
        {
            return false;
        }
        _ => {}
    }

    match (existing_updated_at, incoming_updated_at) {
        (Some(existing), Some(incoming)) => incoming.as_timestamp() >= existing.as_timestamp(),
        (Some(_), None) => false,
        (None, Some(_)) => true,
        (None, None) => {
            payment_status_rank(incoming_status) >= payment_status_rank(existing_status)
        }
    }
}

/// Merge cumulative refunded minor units monotonically within `[0, amount_minor]`.
#[must_use]
pub fn merged_refunded_minor(existing: i64, incoming: i64, amount_minor: i64) -> i64 {
    existing.max(incoming).clamp(0, amount_minor.max(0))
}

/// Compute the `PastDue` grace deadline from its anchor timestamp.
///
/// Returns `None` when the grace span cannot be represented or added to the
/// anchor (fail closed: no entitlement granted).
#[must_use]
pub fn past_due_deadline(anchor: IsoDateTime, grace_secs: u64) -> Option<jiff::Timestamp> {
    let grace = i64::try_from(grace_secs).ok()?;
    let span = jiff::SignedDuration::from_secs(grace);
    anchor.as_timestamp().checked_add(span).ok()
}

/// Whether a subscription in `status` grants entitlements at `now`.
///
/// `Active` and `Trialing` grant unconditionally. `PastDue` stays active while
/// inside `grace_period_secs` past `current_period_end` (or `trial_ends_at`),
/// accommodating Pix Automático pre-debit/retry windows. `Canceled`, `Expired`,
/// `Incomplete`, `AwaitingMandate`, and `Paused` do not grant.
#[must_use]
pub fn subscription_grants_entitlement(
    status: SubscriptionStatus,
    current_period_end: Option<IsoDateTime>,
    trial_ends_at: Option<IsoDateTime>,
    grace_period_secs: u64,
    now: jiff::Timestamp,
) -> bool {
    match status {
        SubscriptionStatus::Active | SubscriptionStatus::Trialing => true,
        SubscriptionStatus::PastDue => current_period_end
            .or(trial_ends_at)
            .and_then(|anchor| past_due_deadline(anchor, grace_period_secs))
            .is_some_and(|deadline| now < deadline),
        SubscriptionStatus::Incomplete
        | SubscriptionStatus::AwaitingMandate
        | SubscriptionStatus::Paused
        | SubscriptionStatus::Canceled
        | SubscriptionStatus::Expired => false,
    }
}

/// Whether a one-time payment grants entitlements.
#[must_use]
pub const fn one_time_payment_grants_entitlement(status: PaymentStatus) -> bool {
    matches!(status, PaymentStatus::Succeeded)
}

#[cfg(feature = "postgres")]
impl From<CryptoError> for BillingServiceError {
    fn from(error: CryptoError) -> Self {
        Self::Crypto(error.to_string())
    }
}

#[cfg(feature = "postgres")]
impl From<laravel::Error> for BillingServiceError {
    fn from(error: laravel::Error) -> Self {
        if let Some(service_err) = error.downcast_ref::<Self>() {
            return service_err.clone();
        }
        Self::Database(error.to_string())
    }
}

#[cfg(feature = "postgres")]
fn billing_interval_as_str(value: BillingInterval) -> &'static str {
    match value {
        BillingInterval::OneTime => "one_time",
        BillingInterval::Weekly => "weekly",
        BillingInterval::Monthly => "monthly",
        BillingInterval::Quarterly => "quarterly",
        BillingInterval::Semiannually => "semiannually",
        BillingInterval::Annually => "annually",
    }
}

#[cfg(feature = "postgres")]
fn pricing_mode_as_str(value: PricingMode) -> &'static str {
    value.as_str()
}

#[cfg(feature = "postgres")]
fn parse_pricing_mode(value: &str) -> Result<PricingMode, BillingServiceError> {
    value.parse::<PricingMode>().map_err(|_| {
        BillingServiceError::Database(format!("unknown pricing mode `{value}`"))
    })
}

#[cfg(feature = "postgres")]
fn parse_billing_interval(value: &str) -> Result<BillingInterval, BillingServiceError> {
    match value {
        "one_time" => Ok(BillingInterval::OneTime),
        "weekly" => Ok(BillingInterval::Weekly),
        "monthly" => Ok(BillingInterval::Monthly),
        "quarterly" => Ok(BillingInterval::Quarterly),
        "semiannually" => Ok(BillingInterval::Semiannually),
        "annually" => Ok(BillingInterval::Annually),
        other => Err(BillingServiceError::Database(format!(
            "unknown billing interval `{other}`"
        ))),
    }
}

#[cfg(feature = "postgres")]
fn payment_method_as_str(value: PaymentMethodKind) -> &'static str {
    match value {
        PaymentMethodKind::Card => "card",
        PaymentMethodKind::PixAutomatico => "pix_automatico",
        PaymentMethodKind::PixManual => "pix_manual",
        PaymentMethodKind::Boleto => "boleto",
        PaymentMethodKind::Other => "other",
    }
}

#[cfg(feature = "postgres")]
fn parse_payment_method(value: &str) -> Result<PaymentMethodKind, BillingServiceError> {
    match value {
        "card" => Ok(PaymentMethodKind::Card),
        "pix_automatico" => Ok(PaymentMethodKind::PixAutomatico),
        "pix_manual" => Ok(PaymentMethodKind::PixManual),
        "boleto" => Ok(PaymentMethodKind::Boleto),
        "other" => Ok(PaymentMethodKind::Other),
        other => Err(BillingServiceError::Database(format!(
            "unknown payment method kind `{other}`"
        ))),
    }
}

#[cfg(feature = "postgres")]
fn subscription_status_as_str(value: SubscriptionStatus) -> &'static str {
    match value {
        SubscriptionStatus::Incomplete => "incomplete",
        SubscriptionStatus::AwaitingMandate => "awaiting_mandate",
        SubscriptionStatus::Trialing => "trialing",
        SubscriptionStatus::Active => "active",
        SubscriptionStatus::PastDue => "past_due",
        SubscriptionStatus::Paused => "paused",
        SubscriptionStatus::Canceled => "canceled",
        SubscriptionStatus::Expired => "expired",
    }
}

#[cfg(feature = "postgres")]
fn parse_subscription_status(value: &str) -> Result<SubscriptionStatus, BillingServiceError> {
    match value {
        "incomplete" => Ok(SubscriptionStatus::Incomplete),
        "awaiting_mandate" => Ok(SubscriptionStatus::AwaitingMandate),
        "trialing" => Ok(SubscriptionStatus::Trialing),
        "active" => Ok(SubscriptionStatus::Active),
        "past_due" => Ok(SubscriptionStatus::PastDue),
        "paused" => Ok(SubscriptionStatus::Paused),
        "canceled" => Ok(SubscriptionStatus::Canceled),
        "expired" => Ok(SubscriptionStatus::Expired),
        other => Err(BillingServiceError::Database(format!(
            "unknown subscription status `{other}`"
        ))),
    }
}

#[cfg(feature = "postgres")]
fn payment_status_as_str(value: PaymentStatus) -> &'static str {
    match value {
        PaymentStatus::Pending => "pending",
        PaymentStatus::Processing => "processing",
        PaymentStatus::Succeeded => "succeeded",
        PaymentStatus::Failed => "failed",
        PaymentStatus::Expired => "expired",
        PaymentStatus::RefundPending => "refund_pending",
        PaymentStatus::Refunded => "refunded",
        PaymentStatus::PartiallyRefunded => "partially_refunded",
        PaymentStatus::Disputed => "disputed",
    }
}

#[cfg(feature = "postgres")]
fn parse_payment_status(value: &str) -> Result<PaymentStatus, BillingServiceError> {
    match value {
        "pending" => Ok(PaymentStatus::Pending),
        "processing" => Ok(PaymentStatus::Processing),
        "succeeded" => Ok(PaymentStatus::Succeeded),
        "failed" => Ok(PaymentStatus::Failed),
        "expired" => Ok(PaymentStatus::Expired),
        "refund_pending" => Ok(PaymentStatus::RefundPending),
        "refunded" => Ok(PaymentStatus::Refunded),
        "partially_refunded" => Ok(PaymentStatus::PartiallyRefunded),
        "disputed" => Ok(PaymentStatus::Disputed),
        other => Err(BillingServiceError::Database(format!(
            "unknown payment status `{other}`"
        ))),
    }
}

#[cfg(feature = "postgres")]
fn payment_kind_as_str(value: PaymentKind) -> &'static str {
    match value {
        PaymentKind::OneTime => "one_time",
        PaymentKind::SubscriptionCycle => "subscription_cycle",
        PaymentKind::Refund => "refund",
    }
}

#[cfg(feature = "postgres")]
fn parse_payment_kind(value: &str) -> Result<PaymentKind, BillingServiceError> {
    match value {
        "one_time" => Ok(PaymentKind::OneTime),
        "subscription_cycle" => Ok(PaymentKind::SubscriptionCycle),
        "refund" => Ok(PaymentKind::Refund),
        other => Err(BillingServiceError::Database(format!(
            "unknown payment kind `{other}`"
        ))),
    }
}

#[cfg(feature = "postgres")]
fn entitlement_source_as_str(value: EntitlementSourceType) -> &'static str {
    match value {
        EntitlementSourceType::Subscription => "subscription",
        EntitlementSourceType::OneTimePayment => "one_time_payment",
        EntitlementSourceType::ManualGrant => "manual_grant",
        EntitlementSourceType::FreeTier => "free_tier",
    }
}

#[cfg(feature = "postgres")]
fn parse_entitlement_source(value: &str) -> Result<EntitlementSourceType, BillingServiceError> {
    match value {
        "subscription" => Ok(EntitlementSourceType::Subscription),
        "one_time_payment" => Ok(EntitlementSourceType::OneTimePayment),
        "manual_grant" => Ok(EntitlementSourceType::ManualGrant),
        "free_tier" => Ok(EntitlementSourceType::FreeTier),
        other => Err(BillingServiceError::Database(format!(
            "unknown entitlement source type `{other}`"
        ))),
    }
}

/// Input for upserting a canonical billing plan.
#[cfg(feature = "postgres")]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpsertPlanInput {
    /// Internal stable slug.
    pub plan_key: String,
    /// Display name.
    pub name: String,
    /// Optional description.
    pub description: Option<String>,
    /// Feature keys included in the plan.
    pub features: Vec<String>,
    /// Whether this plan is the free tier.
    pub is_free: bool,
    /// Whether the plan is active.
    pub active: bool,
    /// Ascending sort order.
    pub sort_order: i32,
    /// Extra metadata JSON.
    pub metadata: serde_json::Value,
}

/// Input for upserting a provider-specific price on a plan.
#[cfg(feature = "postgres")]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpsertPlanPriceInput {
    /// Parent billing plan ID.
    pub billing_plan_id: Uuid,
    /// Provider slug.
    pub provider: BillingProviderId,
    /// Environment.
    pub environment: BillingEnvironment,
    /// Provider product ID.
    pub provider_product_id: String,
    /// Provider price ID.
    pub provider_price_id: String,
    /// Billing interval.
    pub interval: BillingInterval,
    /// Amount in minor units plus currency (exact price for `fixed`, suggested amount for `pay_what_you_want`).
    pub amount: Money,
    /// Pricing mode (`fixed` or `pay_what_you_want`).
    pub pricing_mode: PricingMode,
    /// Minimum allowed amount in minor units (used for `pay_what_you_want`).
    pub min_amount_minor: i64,
    /// Optional maximum allowed amount in minor units (used for `pay_what_you_want`).
    pub max_amount_minor: Option<i64>,
    /// Suggested preset amounts in minor units for `pay_what_you_want` UIs.
    pub preset_amounts_minor: Vec<i64>,
    /// Whether the price is active.
    pub active: bool,
    /// Extra metadata JSON.
    pub metadata: serde_json::Value,
}

/// Input for upserting a tenant's provider customer with envelope-encrypted PII.
#[cfg(feature = "postgres")]
#[derive(Clone, PartialEq, Eq)]
pub struct UpsertCustomerInput {
    /// Owning account.
    pub account_id: AccountId,
    /// Provider slug.
    pub provider: BillingProviderId,
    /// Environment.
    pub environment: BillingEnvironment,
    /// External provider customer identifier.
    pub provider_customer_id: String,
    /// Payer metadata (encrypted before persistence).
    pub payer: PayerMetadata,
    /// Optional billing address string (encrypted before persistence).
    pub billing_address: Option<String>,
    /// Non-PII provider metadata.
    pub provider_metadata: serde_json::Value,
}

#[cfg(feature = "postgres")]
impl std::fmt::Debug for UpsertCustomerInput {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("UpsertCustomerInput")
            .field("account_id", &self.account_id)
            .field("provider", &self.provider)
            .field("environment", &self.environment)
            .field("provider_customer_id", &self.provider_customer_id)
            .field("payer", &self.payer)
            .field(
                "billing_address",
                &self.billing_address.as_ref().map(|_| "[redacted]"),
            )
            .field("provider_metadata", &"[redacted]")
            .finish()
    }
}

#[cfg(feature = "postgres")]
#[derive(Debug, db::FromRow)]
struct PlanRow {
    id: Uuid,
    plan_key: String,
    name: String,
    description: Option<String>,
    features: serde_json::Value,
    is_free: bool,
    active: bool,
    sort_order: i32,
}

#[cfg(feature = "postgres")]
#[derive(Debug, db::FromRow)]
struct PlanPriceRow {
    id: Uuid,
    billing_plan_id: Uuid,
    provider: String,
    environment: String,
    provider_product_id: String,
    provider_price_id: String,
    interval: String,
    amount_minor: i64,
    currency: String,
    pricing_mode: String,
    min_amount_minor: i64,
    max_amount_minor: Option<i64>,
    preset_amounts_minor: serde_json::Value,
    active: bool,
}

#[cfg(feature = "postgres")]
#[derive(Debug, db::FromRow)]
struct ExistingSubLockRow {
    id: Uuid,
    status: String,
    provider_updated_at: Option<jiff::Timestamp>,
}

#[cfg(feature = "postgres")]
#[derive(Debug, db::FromRow)]
struct ExistingPaymentLockRow {
    id: Uuid,
    billing_customer_id: Uuid,
    plan_key: Option<String>,
    kind: String,
    status: String,
    amount_minor: i64,
    refunded_minor: i64,
    currency: String,
    provider_updated_at: Option<jiff::Timestamp>,
}

#[cfg(feature = "postgres")]
#[derive(Debug, db::FromRow)]
struct CatalogCheckoutPriceRow {
    plan_key: String,
    interval: String,
    amount_minor: i64,
    currency: String,
    is_free: bool,
    pricing_mode: String,
    min_amount_minor: i64,
    max_amount_minor: Option<i64>,
}

#[cfg(feature = "postgres")]
#[derive(Debug, db::FromRow)]
struct ExistingZeroPaymentRow {
    id: Uuid,
    provider_payment_id: String,
    plan_key: Option<String>,
    status: String,
    amount_minor: i64,
    currency: String,
}

#[cfg(feature = "postgres")]
#[derive(Debug, db::FromRow)]
struct FeatureKeyRow {
    feature_key: String,
}

#[cfg(feature = "postgres")]
struct RefundReservation {
    parent_id: Uuid,
    amount_minor: i64,
    requested_minor: i64,
    normalize_full_amount: bool,
    idempotency_key: String,
}

#[cfg(feature = "postgres")]
#[derive(Clone)]
pub struct PublicCheckoutInput {
    /// Guest email address.
    pub email: String,
    /// Optional guest display name.
    pub name: Option<String>,
    /// Optional catalog price row UUID (preferred over `plan_code`).
    pub price_id: Option<Uuid>,
    /// Optional catalog plan code / slug.
    pub plan_code: Option<String>,
    /// Chosen amount in minor units (`0` allowed only for `$0`-floor PWYW or free plans).
    pub amount_minor: i64,
    /// Optional provider constraint.
    pub provider: Option<BillingProviderId>,
    /// Optional environment constraint.
    pub environment: Option<BillingEnvironment>,
    /// Optional payment method override for paid checkouts.
    pub payment_method: Option<PaymentMethodKind>,
    /// Whether the guest opted in to marketing communications.
    pub marketing_consent: bool,
    /// Optional client IP address (hashed at rest with SHA-256).
    pub ip_address: Option<String>,
    /// Optional payer metadata merged with normalized email and optional name.
    pub payer: Option<PayerMetadata>,
    /// Validated application origin (`http(s)://host[:port]`) for PSP redirect URLs.
    pub app_origin: String,
}

#[cfg(feature = "postgres")]
impl std::fmt::Debug for PublicCheckoutInput {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PublicCheckoutInput")
            .field("email", &"[redacted]")
            .field("name", &self.name.as_ref().map(|_| "[redacted]"))
            .field("price_id", &self.price_id)
            .field("plan_code", &self.plan_code)
            .field("amount_minor", &self.amount_minor)
            .field("provider", &self.provider)
            .field("environment", &self.environment)
            .field("payment_method", &self.payment_method)
            .field("marketing_consent", &self.marketing_consent)
            .field("ip_address", &self.ip_address.as_ref().map(|_| "[redacted]"))
            .field("payer", &self.payer)
            .field("app_origin", &self.app_origin)
            .finish()
    }
}

#[cfg(feature = "postgres")]
#[derive(Debug, db::FromRow)]
struct PublicCatalogPriceRow {
    price_id: Uuid,
    plan_key: String,
    provider: String,
    environment: String,
    provider_price_id: String,
    interval: String,
    amount_minor: i64,
    currency: String,
    is_free: bool,
    pricing_mode: String,
    min_amount_minor: i64,
    max_amount_minor: Option<i64>,
}

#[cfg(feature = "postgres")]
#[derive(Debug, db::FromRow)]
struct PublicLeadRow {
    id: Uuid,
    email: String,
    name: Option<String>,
    plan_code: String,
    currency: String,
    amount_minor: i64,
    pricing_mode: String,
    provider: Option<String>,
    status: String,
    marketing_consent: bool,
    created_at: jiff::Timestamp,
}

#[cfg(feature = "postgres")]
#[derive(Debug, db::FromRow)]
struct WebhookEventRow {
    provider: String,
    environment: String,
    event_type: String,
    entity_external_id: Option<String>,
    status: String,
    payload: serde_json::Value,
}

#[cfg(feature = "postgres")]
#[derive(Debug, db::FromRow)]
struct SubscriptionRow {
    id: Uuid,
    account_id: Uuid,
    provider: String,
    environment: String,
    provider_subscription_id: String,
    plan_key: Option<String>,
    provider_price_id: Option<String>,
    status: String,
    payment_method_kind: String,
    interval: String,
    amount_minor: i64,
    currency: String,
    trial_ends_at: Option<jiff::Timestamp>,
    current_period_start: Option<jiff::Timestamp>,
    current_period_end: Option<jiff::Timestamp>,
    cancel_at_period_end: bool,
    canceled_at: Option<jiff::Timestamp>,
    updated_at: jiff::Timestamp,
}

#[cfg(feature = "postgres")]
#[derive(Debug, db::FromRow)]
struct PaymentRow {
    id: Uuid,
    account_id: Uuid,
    billing_subscription_id: Option<Uuid>,
    refund_of_payment_id: Option<Uuid>,
    provider: String,
    environment: String,
    provider_payment_id: String,
    correlation_id: Option<String>,
    kind: String,
    status: String,
    amount_minor: i64,
    refunded_minor: i64,
    currency: String,
    paid_at: Option<jiff::Timestamp>,
    expires_at: Option<jiff::Timestamp>,
    created_at: jiff::Timestamp,
}

#[cfg(feature = "postgres")]
#[derive(Debug, db::FromRow)]
struct EntitlementRow {
    id: Uuid,
    account_id: Uuid,
    feature_key: String,
    source_type: String,
    source_id: Option<Uuid>,
    granted_at: jiff::Timestamp,
    expires_at: Option<jiff::Timestamp>,
    revoked_at: Option<jiff::Timestamp>,
}

/// High-level provider-independent billing domain service.
#[cfg(feature = "postgres")]
#[derive(Debug, Clone)]
pub struct BillingService {
    providers: BillingProviderRegistry,
    cipher: Arc<BillingPiiCipher>,
    config: BillingConfig,
}

#[cfg(feature = "postgres")]
impl BillingService {
    /// Construct a new [`BillingService`].
    #[must_use]
    pub fn new(
        providers: BillingProviderRegistry,
        cipher: Arc<BillingPiiCipher>,
        config: BillingConfig,
    ) -> Self {
        Self {
            providers,
            cipher,
            config,
        }
    }

    fn require_provider(
        &self,
        provider: BillingProviderId,
        environment: BillingEnvironment,
    ) -> Result<Arc<dyn kit_core::billing::BillingProvider>, BillingServiceError> {
        self.providers.get(provider, environment).ok_or(
            BillingServiceError::ProviderNotRegistered {
                provider,
                environment,
            },
        )
    }

    /// Create or update a billing plan keyed by `plan_key`.
    ///
    /// # Errors
    ///
    /// Returns [`BillingServiceError::Database`] on SQL failure.
    pub async fn upsert_plan(&self, input: UpsertPlanInput) -> Result<Uuid, BillingServiceError> {
        let id = Uuid::now_v7();
        let plan_key = input.plan_key;
        let name = input.name;
        let description = input.description;
        let features = serde_json::to_value(&input.features)
            .map_err(|e| BillingServiceError::InvalidRequest(e.to_string()))?;
        let is_free = input.is_free;
        let active = input.active;
        let sort_order = input.sort_order;
        let metadata = input.metadata;

        let saved_id = db::query!(
            "INSERT INTO billing_plans (id, plan_key, name, description, features, is_free, active, sort_order, metadata)
            VALUES ({id}, {plan_key}, {name}, {description}, {features}, {is_free}, {active}, {sort_order}, {metadata})
            ON CONFLICT (plan_key) DO UPDATE SET
                name = EXCLUDED.name,
                description = EXCLUDED.description,
                features = EXCLUDED.features,
                is_free = EXCLUDED.is_free,
                active = EXCLUDED.active,
                sort_order = EXCLUDED.sort_order,
                metadata = EXCLUDED.metadata,
                updated_at = now()
            RETURNING id"
        )
        .scalar::<Uuid>()
        .await?
        .ok_or_else(|| BillingServiceError::Database("upsert_plan returned no id".to_owned()))?;

        Ok(saved_id)
    }

    /// Create or update a provider-specific price for a plan.
    ///
    /// # Errors
    ///
    /// Returns [`BillingServiceError::InvalidRequest`] if amount is negative, or
    /// [`BillingServiceError::Database`] on SQL failure.
    pub async fn upsert_plan_price(
        &self,
        input: UpsertPlanPriceInput,
    ) -> Result<Uuid, BillingServiceError> {
        if !(0..=MAX_SAFE_MINOR_UNITS).contains(&input.amount.minor_units) {
            return Err(BillingServiceError::InvalidRequest(format!(
                "plan price amount_minor must be between 0 and {MAX_SAFE_MINOR_UNITS}"
            )));
        }
        if !(0..=MAX_SAFE_MINOR_UNITS).contains(&input.min_amount_minor) {
            return Err(BillingServiceError::InvalidRequest(format!(
                "plan price min_amount_minor must be between 0 and {MAX_SAFE_MINOR_UNITS}"
            )));
        }
        if input
            .max_amount_minor
            .is_some_and(|m| m < input.min_amount_minor || m > MAX_SAFE_MINOR_UNITS)
        {
            return Err(BillingServiceError::InvalidRequest(format!(
                "plan price max_amount_minor must be between min_amount_minor and {MAX_SAFE_MINOR_UNITS}"
            )));
        }
        if input
            .preset_amounts_minor
            .iter()
            .any(|v| !(0..=MAX_SAFE_MINOR_UNITS).contains(v))
        {
            return Err(BillingServiceError::InvalidRequest(format!(
                "plan price preset_amounts_minor entries must be between 0 and {MAX_SAFE_MINOR_UNITS}"
            )));
        }
        if input.pricing_mode == PricingMode::PayWhatYouWant {
            if input.interval != BillingInterval::OneTime {
                return Err(BillingServiceError::InvalidRequest(
                    "pay_what_you_want pricing_mode is only supported for one_time prices"
                        .to_owned(),
                ));
            }
            if input.amount.minor_units < input.min_amount_minor {
                return Err(BillingServiceError::InvalidRequest(
                    "pay_what_you_want suggested amount_minor must be >= min_amount_minor"
                        .to_owned(),
                ));
            }
            if input
                .max_amount_minor
                .is_some_and(|max| input.amount.minor_units > max)
            {
                return Err(BillingServiceError::InvalidRequest(
                    "pay_what_you_want suggested amount_minor must be <= max_amount_minor"
                        .to_owned(),
                ));
            }
        }
        let id = Uuid::now_v7();
        let billing_plan_id = input.billing_plan_id;
        let provider = input.provider.as_str().to_owned();
        let environment = input.environment.as_str().to_owned();
        let provider_product_id = input.provider_product_id;
        let provider_price_id = input.provider_price_id;
        let interval = billing_interval_as_str(input.interval).to_owned();
        let amount_minor = input.amount.minor_units;
        let currency = input.amount.currency.as_str().to_owned();
        let pricing_mode = pricing_mode_as_str(input.pricing_mode).to_owned();
        let min_amount_minor = input.min_amount_minor;
        let max_amount_minor = input.max_amount_minor;
        let preset_amounts_minor =
            serde_json::to_value(&input.preset_amounts_minor).map_err(|e| {
                BillingServiceError::InvalidRequest(format!("invalid preset_amounts_minor: {e}"))
            })?;
        let active = input.active;
        let metadata = input.metadata;

        let saved_id = db::query!(
            "INSERT INTO billing_plan_prices (
                id, billing_plan_id, provider, environment, provider_product_id, provider_price_id,
                interval, amount_minor, currency, pricing_mode, min_amount_minor, max_amount_minor,
                preset_amounts_minor, active, metadata
            )
            VALUES (
                {id}, {billing_plan_id}, {provider}, {environment}, {provider_product_id}, {provider_price_id},
                {interval}, {amount_minor}, {currency}, {pricing_mode}, {min_amount_minor}, {max_amount_minor},
                {preset_amounts_minor}, {active}, {metadata}
            )
            ON CONFLICT (provider, environment, provider_price_id) DO UPDATE SET
                billing_plan_id = EXCLUDED.billing_plan_id,
                provider_product_id = EXCLUDED.provider_product_id,
                interval = EXCLUDED.interval,
                amount_minor = EXCLUDED.amount_minor,
                currency = EXCLUDED.currency,
                pricing_mode = EXCLUDED.pricing_mode,
                min_amount_minor = EXCLUDED.min_amount_minor,
                max_amount_minor = EXCLUDED.max_amount_minor,
                preset_amounts_minor = EXCLUDED.preset_amounts_minor,
                active = EXCLUDED.active,
                metadata = EXCLUDED.metadata,
                updated_at = now()
            RETURNING id"
        )
        .scalar::<Uuid>()
        .await?
        .ok_or_else(|| {
            BillingServiceError::Database("upsert_plan_price returned no id".to_owned())
        })?;

        Ok(saved_id)
    }

    /// List all active billing plans with their active prices.
    ///
    /// # Errors
    ///
    /// Returns [`BillingServiceError::Database`] on SQL or decode failure.
    pub async fn list_active_plans(&self) -> Result<Vec<PlanDto>, BillingServiceError> {
        let plans = db::query!(
            "SELECT id, plan_key, name, description, features, is_free, active, sort_order
            FROM billing_plans
            WHERE active = true
            ORDER BY sort_order ASC, plan_key ASC"
        )
        .select_as::<PlanRow>()
        .await?;

        let prices = db::query!(
            "SELECT id, billing_plan_id, provider, environment, provider_product_id, provider_price_id,
                    interval, amount_minor, currency, pricing_mode, min_amount_minor,
                    max_amount_minor, preset_amounts_minor, active
            FROM billing_plan_prices
            WHERE active = true
            ORDER BY provider ASC, environment ASC, amount_minor ASC"
        )
        .select_as::<PlanPriceRow>()
        .await?;

        let mut price_dtos = Vec::with_capacity(prices.len());
        for p in prices {
            let provider = p
                .provider
                .parse::<BillingProviderId>()
                .map_err(BillingServiceError::Database)?;
            let environment = p
                .environment
                .parse::<BillingEnvironment>()
                .map_err(BillingServiceError::Database)?;
            let interval = parse_billing_interval(&p.interval)?;
            let currency = CurrencyCode::new(p.currency.trim())
                .map_err(|e| BillingServiceError::Database(e.to_owned()))?;
            let pricing_mode = parse_pricing_mode(&p.pricing_mode)?;
            let preset_amounts_minor =
                serde_json::from_value::<Vec<i64>>(p.preset_amounts_minor).map_err(|e| {
                    BillingServiceError::Database(format!("invalid preset_amounts_minor JSON: {e}"))
                })?;
            price_dtos.push(PlanPriceDto {
                id: p.id.to_string(),
                billing_plan_id: p.billing_plan_id.to_string(),
                provider,
                environment,
                provider_product_id: p.provider_product_id,
                provider_price_id: p.provider_price_id,
                interval: interval.into(),
                amount: Money::new(p.amount_minor, currency),
                pricing_mode: pricing_mode.into(),
                min_amount_minor: p.min_amount_minor,
                max_amount_minor: p.max_amount_minor,
                preset_amounts_minor,
                active: p.active,
            });
        }

        let mut result = Vec::with_capacity(plans.len());
        for plan in plans {
            let plan_id_str = plan.id.to_string();
            let features: Vec<String> = serde_json::from_value(plan.features).unwrap_or_default();
            let plan_prices = price_dtos
                .iter()
                .filter(|price| price.billing_plan_id == plan_id_str)
                .cloned()
                .collect();
            result.push(PlanDto {
                id: plan_id_str,
                plan_key: plan.plan_key,
                name: plan.name,
                description: plan.description,
                features,
                is_free: plan.is_free,
                active: plan.active,
                sort_order: plan.sort_order,
                prices: plan_prices,
            });
        }

        Ok(result)
    }

    /// Upsert a tenant's billing customer record with envelope-encrypted PII
    /// inside [`with_tenant_tx`].
    ///
    /// # Errors
    ///
    /// Returns [`BillingServiceError::Crypto`] if PII encryption fails or
    /// [`BillingServiceError::Database`] on SQL failure.
    pub async fn upsert_customer(
        &self,
        input: UpsertCustomerInput,
    ) -> Result<Uuid, BillingServiceError> {
        let id = Uuid::now_v7();
        let account_id = input.account_id;
        let account_uuid = account_id.as_uuid();
        let provider = input.provider.as_str().to_owned();
        let environment = input.environment.as_str().to_owned();
        let provider_customer_id = input.provider_customer_id;
        let billing_email = input.payer.email;
        let payer_name_encrypted = input
            .payer
            .name
            .as_deref()
            .map(|v| self.cipher.encrypt(v.as_bytes()))
            .transpose()?;
        let tax_id_type = input.payer.tax_id_type;
        let tax_id_encrypted = input
            .payer
            .tax_id
            .as_deref()
            .map(|v| self.cipher.encrypt(v.as_bytes()))
            .transpose()?;
        let tax_id_hash = input
            .payer
            .tax_id
            .as_deref()
            .map(|v| self.cipher.hash_tax_id(v));
        let phone_encrypted = input
            .payer
            .phone
            .as_deref()
            .map(|v| self.cipher.encrypt(v.as_bytes()))
            .transpose()?;
        let billing_address_encrypted = input
            .billing_address
            .as_deref()
            .map(|v| self.cipher.encrypt(v.as_bytes()))
            .transpose()?;
        let country = input.payer.country.map(|c| c.as_str().to_owned());
        let provider_metadata = input.provider_metadata;

        let saved_id = with_tenant_tx(account_id, async move |tx| {
            let row_id = db::query!(
                tx,
                "INSERT INTO billing_customers (
                    id, account_id, provider, environment, provider_customer_id, billing_email,
                    payer_name_encrypted, tax_id_type, tax_id_encrypted, tax_id_hash,
                    phone_encrypted, billing_address_encrypted, country, provider_metadata
                )
                VALUES (
                    {id}, {account_uuid}, {provider}, {environment}, {provider_customer_id}, {billing_email},
                    {payer_name_encrypted}, {tax_id_type}, {tax_id_encrypted}, {tax_id_hash},
                    {phone_encrypted}, {billing_address_encrypted}, {country}, {provider_metadata}
                )
                ON CONFLICT (account_id, provider, environment) DO UPDATE SET
                    provider_customer_id = EXCLUDED.provider_customer_id,
                    billing_email = EXCLUDED.billing_email,
                    payer_name_encrypted = EXCLUDED.payer_name_encrypted,
                    tax_id_type = EXCLUDED.tax_id_type,
                    tax_id_encrypted = EXCLUDED.tax_id_encrypted,
                    tax_id_hash = EXCLUDED.tax_id_hash,
                    phone_encrypted = EXCLUDED.phone_encrypted,
                    billing_address_encrypted = EXCLUDED.billing_address_encrypted,
                    country = EXCLUDED.country,
                    provider_metadata = EXCLUDED.provider_metadata,
                    anonymized_at = NULL,
                    updated_at = now()
                RETURNING id"
            )
            .scalar::<Uuid>()
            .await?
            .ok_or_else(|| laravel::abort_with(laravel::http::StatusCode::INTERNAL_SERVER_ERROR, "upsert_customer returned no id"))?;
            Ok(row_id)
        })
        .await?;

        Ok(saved_id)
    }

    /// Start a provider checkout session after enforcing capability flags and
    /// tax-id policy. **Never grants entitlements**; access is granted solely
    /// after verified webhook reconciliation.
    ///
    /// # Errors
    ///
    /// Returns [`BillingServiceError`] if the provider is missing, lacks the
    /// required capability, rejects the tax-id policy, or returns an error.
    fn validate_provider_and_policy(
        &self,
        provider_id: BillingProviderId,
        environment: BillingEnvironment,
        req: &CreateCheckoutRequest,
    ) -> Result<Arc<dyn kit_core::billing::BillingProvider>, BillingServiceError> {
        let provider = self.require_provider(provider_id, environment)?;
        let caps = provider.capabilities_for_method(req.payment_method);

        if req.interval == BillingInterval::OneTime && !caps.one_time_checkout {
            return Err(BillingError::UnsupportedCapability("one_time_checkout").into());
        }
        match req.payment_method {
            PaymentMethodKind::PixManual if !caps.pix_one_time && !caps.pix_manual_rebilling => {
                return Err(BillingError::UnsupportedCapability("pix_one_time").into());
            }
            PaymentMethodKind::PixAutomatico if !caps.pix_automatico => {
                return Err(BillingError::UnsupportedCapability("pix_automatico").into());
            }
            PaymentMethodKind::Card
                if req.interval != BillingInterval::OneTime && !caps.recurring_card =>
            {
                return Err(BillingError::UnsupportedCapability("recurring_card").into());
            }
            _ => {}
        }
        if req.trial_days.is_some_and(|days| days > 0) && !caps.free_trials {
            return Err(BillingError::UnsupportedCapability("free_trials").into());
        }

        if matches!(
            req.payment_method,
            PaymentMethodKind::PixManual | PaymentMethodKind::PixAutomatico
        ) {
            let policy = provider.tax_id_policy_for(self.config.merchant_country);
            let has_tax_id = req
                .payer
                .as_ref()
                .and_then(|p| p.tax_id.as_deref())
                .is_some_and(|s| !s.trim().is_empty());
            match policy {
                TaxIdPolicy::Required if !has_tax_id => {
                    return Err(BillingServiceError::InvalidRequest(
                        "tax_id is required for Pix in this merchant country".to_owned(),
                    ));
                }
                TaxIdPolicy::Prohibited if has_tax_id => {
                    return Err(BillingServiceError::InvalidRequest(
                        "tax_id is prohibited for Pix in this merchant country".to_owned(),
                    ));
                }
                _ => {}
            }
        }

        Ok(provider)
    }

    /// Create a checkout session after catalog validation, capability checks,
    /// and tax-id policy checks.
    ///
    /// For one-time `pay_what_you_want` prices with `$0`, skips PSP calls and
    /// atomically records a succeeded `pwyw_zero` payment and grants the plan's
    /// entitlements. For paid one-time checkouts, records a pending payment row
    /// and never grants entitlements until verified webhook reconciliation.
    ///
    /// # Errors
    ///
    /// Returns [`BillingServiceError`] if the provider is missing, lacks the
    /// required capability, rejects the tax-id policy, fails catalog/amount
    /// validation, or returns an error.
    pub async fn create_checkout(
        &self,
        provider_id: BillingProviderId,
        environment: BillingEnvironment,
        mut req: CreateCheckoutRequest,
    ) -> Result<CheckoutSession, BillingServiceError> {
        if !(0..=MAX_SAFE_MINOR_UNITS).contains(&req.amount.minor_units) {
            return Err(BillingServiceError::InvalidRequest(format!(
                "checkout amount must be between 0 and {MAX_SAFE_MINOR_UNITS} minor units"
            )));
        }
        // Prevent tenant checkouts (HTTP or programmatic) from smuggling
        // `public_lead_id` into PSP metadata and hijacking public lead webhooks.
        req.metadata
            .retain(|k, _| !k.eq_ignore_ascii_case("public_lead_id"));

        // Server-authoritative catalog validation: look up the active catalog
        // price row before invoking any PSP so `$0` PWYW can short-circuit
        // without requiring a registered PSP adapter or payer tax ID.
        let provider_s = provider_id.as_str().to_owned();
        let env_s = environment.as_str().to_owned();
        let provider_price_id = req.provider_price_id.trim().to_owned();
        let requested_plan_key = req.plan_key.clone();
        let requested_interval_s = billing_interval_as_str(req.interval).to_owned();
        let catalog_opt = if provider_price_id.is_empty() {
            db::query!(
                "SELECT p.plan_key AS plan_key,
                        bpp.interval AS interval,
                        bpp.amount_minor AS amount_minor,
                        bpp.currency AS currency,
                        p.is_free AS is_free,
                        bpp.pricing_mode AS pricing_mode,
                        bpp.min_amount_minor AS min_amount_minor,
                        bpp.max_amount_minor AS max_amount_minor
                 FROM billing_plan_prices bpp
                 JOIN billing_plans p ON p.id = bpp.billing_plan_id
                 WHERE p.plan_key = {requested_plan_key}
                   AND bpp.provider = {provider_s}
                   AND bpp.environment = {env_s}
                   AND bpp.interval = {requested_interval_s}
                   AND bpp.active = true
                   AND p.active = true
                 ORDER BY bpp.created_at DESC
                 LIMIT 1"
            )
            .select_one_as::<CatalogCheckoutPriceRow>()
            .await?
        } else {
            db::query!(
                "SELECT p.plan_key AS plan_key,
                        bpp.interval AS interval,
                        bpp.amount_minor AS amount_minor,
                        bpp.currency AS currency,
                        p.is_free AS is_free,
                        bpp.pricing_mode AS pricing_mode,
                        bpp.min_amount_minor AS min_amount_minor,
                        bpp.max_amount_minor AS max_amount_minor
                 FROM billing_plan_prices bpp
                 JOIN billing_plans p ON p.id = bpp.billing_plan_id
                 WHERE bpp.provider = {provider_s}
                   AND bpp.environment = {env_s}
                   AND bpp.provider_price_id = {provider_price_id}
                   AND bpp.active = true
                   AND p.active = true
                 LIMIT 1"
            )
            .select_one_as::<CatalogCheckoutPriceRow>()
            .await?
        };
        let Some(catalog) = catalog_opt else {
            // Preserve capability-gate errors (e.g. unsupported `free_trials`)
            // when a paid checkout targets a registered provider even without a
            // catalog row.
            if req.amount.minor_units > 0 && self.providers.get(provider_id, environment).is_some()
            {
                self.validate_provider_and_policy(provider_id, environment, &req)?;
            }
            return Err(BillingServiceError::InvalidRequest(format!(
                "no active catalog price matches checkout (`{}`, `{provider_s}`, `{env_s}`, `{requested_interval_s}`)",
                req.plan_key
            )));
        };
        if catalog.plan_key != req.plan_key {
            return Err(BillingServiceError::InvalidRequest(format!(
                "checkout plan_key `{}` does not match catalog price plan `{}`",
                req.plan_key, catalog.plan_key
            )));
        }
        let catalog_interval = parse_billing_interval(&catalog.interval)?;
        if catalog_interval != req.interval {
            return Err(BillingServiceError::InvalidRequest(format!(
                "checkout interval `{requested_interval_s}` does not match catalog price interval `{}`",
                catalog.interval
            )));
        }
        if catalog.currency.trim() != req.amount.currency.as_str() {
            return Err(BillingServiceError::InvalidRequest(format!(
                "checkout currency `{}` does not match catalog price currency `{}`",
                req.amount.currency.as_str(),
                catalog.currency.trim()
            )));
        }
        req.plan_key = catalog.plan_key;

        let pricing_mode = parse_pricing_mode(&catalog.pricing_mode)?;
        let provider = match pricing_mode {
            PricingMode::Fixed => {
                if catalog.amount_minor != req.amount.minor_units {
                    return Err(BillingServiceError::InvalidRequest(format!(
                        "checkout amount {} does not match catalog price amount {}",
                        req.amount.minor_units, catalog.amount_minor
                    )));
                }
                if req.amount.minor_units == 0 && !catalog.is_free {
                    return Err(BillingServiceError::InvalidRequest(
                        "checkout amount must be greater than zero for a paid plan".to_owned(),
                    ));
                }
                req.metadata.remove("pricing_mode");
                req.metadata.remove("suggested_amount_minor");
                self.validate_provider_and_policy(provider_id, environment, &req)?
            }
            PricingMode::PayWhatYouWant => {
                if req.interval != BillingInterval::OneTime {
                    return Err(BillingServiceError::InvalidRequest(
                        "pay_what_you_want checkout is only supported for one_time interval"
                            .to_owned(),
                    ));
                }
                if req.amount.minor_units < catalog.min_amount_minor {
                    return Err(BillingServiceError::InvalidRequest(format!(
                        "checkout amount {} is below minimum allowed amount {}",
                        req.amount.minor_units, catalog.min_amount_minor
                    )));
                }
                if catalog
                    .max_amount_minor
                    .is_some_and(|max| req.amount.minor_units > max)
                {
                    return Err(BillingServiceError::InvalidRequest(format!(
                        "checkout amount {} exceeds maximum allowed amount {}",
                        req.amount.minor_units,
                        catalog.max_amount_minor.unwrap_or_default()
                    )));
                }

                if req.amount.minor_units == 0 {
                    if catalog.min_amount_minor != 0 {
                        return Err(BillingServiceError::InvalidRequest(
                            "zero checkout amount is not allowed when min_amount_minor > 0"
                                .to_owned(),
                        ));
                    }

                    let account_id = req.account_id;
                    let account_uuid = account_id.as_uuid();
                    let plan_key = req.plan_key.clone();
                    let currency = req.amount.currency.as_str().to_owned();
                    let correlation_id = req.correlation_id.clone();
                    let payer_email = req
                        .payer
                        .as_ref()
                        .map(|p| p.email.clone())
                        .unwrap_or_default();

                    let external_id = with_tenant_tx(account_id, async move |tx| {
                        if let Some(ref cid) = correlation_id {
                            let cid_q = cid.clone();
                            let existing = db::query!(
                                tx,
                                "SELECT id, provider_payment_id, plan_key, status, amount_minor, currency
                                 FROM billing_payments
                                 WHERE account_id = {account_uuid}
                                   AND provider = {provider_s}
                                   AND environment = {env_s}
                                   AND correlation_id = {cid_q}
                                 LIMIT 1"
                            )
                            .select_one_as::<ExistingZeroPaymentRow>()
                            .await?;
                            if let Some(row) = existing {
                                if is_matching_zero_pwyw_payment(&row, &plan_key, &currency) {
                                    grant_pwyw_zero_entitlements(
                                        tx,
                                        account_uuid,
                                        row.id,
                                        &plan_key,
                                        &currency,
                                    )
                                    .await?;
                                    return Ok(row.provider_payment_id);
                                }
                                return Err(laravel::Error::new(
                                    laravel::http::StatusCode::BAD_REQUEST,
                                    BillingServiceError::InvalidRequest(
                                        "correlation_id already used by another payment".to_owned(),
                                    ),
                                ));
                            }
                        }

                        let placeholder_id = Uuid::now_v7();
                        let placeholder_customer_id =
                            format!("pending_customer:{account_uuid}:{provider_s}:{env_s}");
                        let billing_customer_id = db::query!(
                            tx,
                            "INSERT INTO billing_customers (
                                id, account_id, provider, environment, provider_customer_id, billing_email
                            )
                            VALUES (
                                {placeholder_id}, {account_uuid}, {provider_s}, {env_s}, {placeholder_customer_id}, {payer_email}
                            )
                            ON CONFLICT (account_id, provider, environment) DO UPDATE SET
                                provider_customer_id = CASE
                                    WHEN billing_customers.provider_customer_id LIKE 'pending_customer:%'
                                        THEN EXCLUDED.provider_customer_id
                                    ELSE billing_customers.provider_customer_id
                                END,
                                billing_email = CASE
                                    WHEN EXCLUDED.billing_email <> '' THEN EXCLUDED.billing_email
                                    ELSE billing_customers.billing_email
                                END,
                                updated_at = now()
                            RETURNING id"
                        )
                        .scalar::<Uuid>()
                        .await?
                        .ok_or_else(|| {
                            laravel::abort_with(
                                laravel::http::StatusCode::INTERNAL_SERVER_ERROR,
                                "create_checkout customer upsert returned no id",
                            )
                        })?;

                        let pay_row_id = Uuid::now_v7();
                        let new_external_id = format!("pwyw_zero:{pay_row_id}");
                        let (resolved_pay_row_id, resolved_external_id) =
                            if let Some(ref cid) = correlation_id {
                                let cid_q = cid.clone();
                                let inserted = db::query!(
                                    tx,
                                    "INSERT INTO billing_payments (
                                        id, account_id, billing_customer_id,
                                        provider, environment, provider_payment_id, correlation_id,
                                        plan_key, kind, status, amount_minor, refunded_minor, currency,
                                        paid_at, raw_status
                                    )
                                    VALUES (
                                        {pay_row_id}, {account_uuid}, {billing_customer_id},
                                        {provider_s}, {env_s}, {new_external_id}, {cid_q},
                                        {plan_key}, 'one_time', 'succeeded', 0, 0, {currency},
                                        now(), 'pwyw_zero'
                                    )
                                    ON CONFLICT (provider, environment, correlation_id) WHERE correlation_id IS NOT NULL
                                    DO NOTHING
                                    RETURNING id"
                                )
                                .scalar::<Uuid>()
                                .await?;

                                if let Some(id) = inserted {
                                    (id, new_external_id)
                                } else {
                                    let cid_r = cid.clone();
                                    let existing = db::query!(
                                        tx,
                                        "SELECT id, provider_payment_id, plan_key, status, amount_minor, currency
                                         FROM billing_payments
                                         WHERE account_id = {account_uuid}
                                           AND provider = {provider_s}
                                           AND environment = {env_s}
                                           AND correlation_id = {cid_r}
                                         LIMIT 1"
                                    )
                                    .select_one_as::<ExistingZeroPaymentRow>()
                                    .await?;
                                    match existing {
                                        Some(row)
                                            if is_matching_zero_pwyw_payment(
                                                &row, &plan_key, &currency,
                                            ) =>
                                        {
                                            (row.id, row.provider_payment_id)
                                        }
                                        Some(_) => {
                                            return Err(laravel::Error::new(
                                                laravel::http::StatusCode::BAD_REQUEST,
                                                BillingServiceError::InvalidRequest(
                                                    "correlation_id already used by another payment"
                                                        .to_owned(),
                                                ),
                                            ));
                                        }
                                        None => {
                                            return Err(laravel::Error::new(
                                                laravel::http::StatusCode::BAD_REQUEST,
                                                BillingServiceError::InvalidRequest(
                                                    "correlation_id is already in use".to_owned(),
                                                ),
                                            ));
                                        }
                                    }
                                }
                            } else {
                                db::query!(
                                    tx,
                                    "INSERT INTO billing_payments (
                                        id, account_id, billing_customer_id,
                                        provider, environment, provider_payment_id, correlation_id,
                                        plan_key, kind, status, amount_minor, refunded_minor, currency,
                                        paid_at, raw_status
                                    )
                                    VALUES (
                                        {pay_row_id}, {account_uuid}, {billing_customer_id},
                                        {provider_s}, {env_s}, {new_external_id}, NULL,
                                        {plan_key}, 'one_time', 'succeeded', 0, 0, {currency},
                                        now(), 'pwyw_zero'
                                    )"
                                )
                                .statement()
                                .await?;
                                (pay_row_id, new_external_id)
                            };

                        grant_pwyw_zero_entitlements(
                            tx,
                            account_uuid,
                            resolved_pay_row_id,
                            &plan_key,
                            &currency,
                        )
                        .await?;

                        Ok(resolved_external_id)
                    })
                    .await?;

                    return Ok(CheckoutSession {
                        provider: provider_id,
                        environment,
                        external_id,
                        url: req.success_url,
                        client_secret: None,
                        qr_code: None,
                        amount: Money::new(0, req.amount.currency),
                        expires_at: None,
                        raw_status: Some("pwyw_zero".to_owned()),
                    });
                }

                // Paid PWYW checkout (> $0): enforce PSP minimum payable floor.
                let min_psp_floor = if req.amount.currency == CurrencyCode::BRL {
                    100
                } else {
                    50
                };
                if req.amount.minor_units < min_psp_floor {
                    return Err(BillingServiceError::InvalidRequest(format!(
                        "checkout amount {} {} is below minimum payable floor of {min_psp_floor} minor units",
                        req.amount.minor_units,
                        req.amount.currency.as_str()
                    )));
                }
                let provider = self.validate_provider_and_policy(provider_id, environment, &req)?;
                req.metadata
                    .insert("pricing_mode".to_owned(), "pay_what_you_want".to_owned());
                req.metadata.insert(
                    "suggested_amount_minor".to_owned(),
                    catalog.amount_minor.to_string(),
                );
                provider
            }
        };

        let is_one_time = req.interval == BillingInterval::OneTime;
        let account_id = req.account_id;
        let plan_key = req.plan_key.clone();
        let amount_minor = req.amount.minor_units;
        let currency = req.amount.currency.as_str().to_owned();
        let correlation_id = req.correlation_id.clone();
        let payer_email = req
            .payer
            .as_ref()
            .map(|p| p.email.clone())
            .unwrap_or_default();

        let session = provider.create_checkout(req).await?;

        // Record a pending payment row for one-time checkouts (creating a
        // placeholder customer row when none exists yet), WITHOUT ever granting
        // entitlements. Entitlements are granted only after verified webhook +
        // canonical reconciliation.
        if is_one_time {
            let account_uuid = account_id.as_uuid();
            let external_id = session.external_id.clone();
            let expires_at = session.expires_at.map(|t| t.as_timestamp());
            let raw_status = session.raw_status.clone();

            with_tenant_tx(account_id, async move |tx| {
                let customer_id = db::query!(
                    tx,
                    "SELECT id FROM billing_customers
                    WHERE account_id = {account_uuid}
                      AND provider = {provider_s}
                      AND environment = {env_s}
                    LIMIT 1"
                )
                .scalar::<Uuid>()
                .await?;

                let billing_customer_id = match customer_id {
                    Some(id) => id,
                    None => {
                        let placeholder_id = Uuid::now_v7();
                        let placeholder_customer_id =
                            format!("pending_customer:{account_uuid}:{provider_s}:{env_s}");
                        db::query!(
                            tx,
                            "INSERT INTO billing_customers (
                                id, account_id, provider, environment, provider_customer_id, billing_email
                            )
                            VALUES (
                                {placeholder_id}, {account_uuid}, {provider_s}, {env_s}, {placeholder_customer_id}, {payer_email}
                            )
                            ON CONFLICT (account_id, provider, environment) DO UPDATE SET
                                provider_customer_id = CASE
                                    WHEN billing_customers.provider_customer_id LIKE 'pending_customer:%'
                                        THEN EXCLUDED.provider_customer_id
                                    ELSE billing_customers.provider_customer_id
                                END,
                                updated_at = now()
                            RETURNING id"
                        )
                        .scalar::<Uuid>()
                        .await?
                        .ok_or_else(|| {
                            laravel::abort_with(
                                laravel::http::StatusCode::INTERNAL_SERVER_ERROR,
                                "create_checkout customer upsert returned no id",
                            )
                        })?
                    }
                };

                let pay_row_id = Uuid::now_v7();
                db::query!(
                    tx,
                    "INSERT INTO billing_payments (
                        id, account_id, billing_customer_id,
                        provider, environment, provider_payment_id, correlation_id,
                        plan_key, kind, status, amount_minor, refunded_minor, currency,
                        expires_at, raw_status
                    )
                    VALUES (
                        {pay_row_id}, {account_uuid}, {billing_customer_id},
                        {provider_s}, {env_s}, {external_id}, {correlation_id},
                        {plan_key}, 'one_time', 'pending', {amount_minor}, 0, {currency},
                        {expires_at}, {raw_status}
                    )
                    ON CONFLICT (provider, environment, provider_payment_id) DO UPDATE SET
                        plan_key = COALESCE(billing_payments.plan_key, EXCLUDED.plan_key),
                        correlation_id = COALESCE(billing_payments.correlation_id, EXCLUDED.correlation_id),
                        updated_at = now()"
                )
                .statement()
                .await?;

                Ok(())
            })
            .await?;
        }

        Ok(session)
    }

    /// Cancel a subscription owned by `req.account_id`, enforcing
    /// `cancel_at_period_end` capability and applying the resulting canonical
    /// state monotonically.
    ///
    /// # Errors
    ///
    /// Returns [`BillingServiceError`] if the provider is missing, lacks the
    /// capability, the subscription does not belong to `req.account_id`, or the
    /// provider call fails.
    pub async fn cancel_subscription(
        &self,
        provider_id: BillingProviderId,
        environment: BillingEnvironment,
        req: CancelSubscriptionRequest,
    ) -> Result<CanonicalSubscription, BillingServiceError> {
        let provider = self.require_provider(provider_id, environment)?;
        let caps = provider.capabilities();
        if req.at_period_end && !caps.cancel_at_period_end {
            return Err(BillingError::UnsupportedCapability("cancel_at_period_end").into());
        }

        let account_id = req.account_id;
        let account_uuid = account_id.as_uuid();
        let provider_s = provider_id.as_str().to_owned();
        let env_s = environment.as_str().to_owned();
        let sub_id = req.provider_subscription_id.clone();

        let exists = with_tenant_tx(account_id, async move |tx| {
            let found = db::query!(
                tx,
                "SELECT EXISTS (
                    SELECT 1 FROM billing_subscriptions
                    WHERE account_id = {account_uuid}
                      AND provider = {provider_s}
                      AND environment = {env_s}
                      AND provider_subscription_id = {sub_id}
                )"
            )
            .scalar::<bool>()
            .await?
            .unwrap_or(false);
            Ok(found)
        })
        .await?;

        if !exists {
            return Err(BillingServiceError::NotFound(
                "subscription",
                req.provider_subscription_id,
            ));
        }

        let canonical = provider.cancel_subscription(req).await?;
        self.apply_canonical_subscription(account_id, &canonical)
            .await?;
        Ok(canonical)
    }

    /// Refund a payment owned by `req.account_id`, gating on provider
    /// capabilities (`refunds_subscription_charges`, `partial_refunds`) and
    /// enforcing the cross-row refund ceiling inside `FOR UPDATE`.
    ///
    /// # Errors
    ///
    /// Returns [`BillingServiceError`] when the provider lacks the capability,
    /// the requested amount exceeds remaining refundable balance, currency
    /// mismatches, or the payment cannot be found.
    pub async fn refund_payment(
        &self,
        provider_id: BillingProviderId,
        environment: BillingEnvironment,
        mut req: RefundRequest,
    ) -> Result<CanonicalRefund, BillingServiceError> {
        let provider = self.require_provider(provider_id, environment)?;
        let caps = provider.capabilities();

        let account_id = req.account_id;
        let account_uuid = account_id.as_uuid();
        let provider_s = provider_id.as_str().to_owned();
        let env_s = environment.as_str().to_owned();
        let provider_payment_id = req.provider_payment_id.clone();
        let req_amount = req.amount;
        let requested_idempotency_key = req.idempotency_key.clone();
        let reservation_id = Uuid::now_v7();

        let reservation = with_tenant_tx(account_id, async move |tx| {
            let row = db::query!(
                tx,
                "SELECT id, billing_customer_id, plan_key, kind, status, amount_minor, refunded_minor, currency, provider_updated_at
                FROM billing_payments
                WHERE account_id = {account_uuid}
                  AND provider = {provider_s}
                  AND environment = {env_s}
                  AND provider_payment_id = {provider_payment_id}
                FOR UPDATE"
            )
            .select_one_as::<ExistingPaymentLockRow>()
            .await?
            .ok_or_else(|| {
                laravel::Error::new(
                    laravel::http::StatusCode::NOT_FOUND,
                    BillingServiceError::NotFound("payment", provider_payment_id.clone()),
                )
            })?;

            let kind = parse_payment_kind(&row.kind).map_err(|e| {
                laravel::Error::new(laravel::http::StatusCode::INTERNAL_SERVER_ERROR, e)
            })?;
            if kind == PaymentKind::Refund {
                return Err(laravel::Error::new(
                    laravel::http::StatusCode::BAD_REQUEST,
                    BillingServiceError::InvalidRequest("cannot refund a refund row".to_owned()),
                ));
            }
            if kind != PaymentKind::OneTime && !caps.refunds_subscription_charges {
                return Err(laravel::Error::new(
                    laravel::http::StatusCode::BAD_REQUEST,
                    BillingServiceError::from(BillingError::UnsupportedCapability(
                        "refunds_subscription_charges",
                    )),
                ));
            }
            let row_status = parse_payment_status(&row.status).map_err(|e| {
                laravel::Error::new(laravel::http::StatusCode::INTERNAL_SERVER_ERROR, e)
            })?;
            if row_status == PaymentStatus::Disputed {
                return Err(laravel::Error::new(
                    laravel::http::StatusCode::BAD_REQUEST,
                    BillingServiceError::InvalidRequest(
                        "cannot refund a disputed payment".to_owned(),
                    ),
                ));
            }

            let row_currency = CurrencyCode::new(row.currency.trim()).map_err(|e| {
                laravel::Error::new(
                    laravel::http::StatusCode::INTERNAL_SERVER_ERROR,
                    BillingServiceError::Database(e.to_owned()),
                )
            })?;

            let mut normalize_full_amount = false;
            let requested = match req_amount {
                Some(money) => {
                    if money.currency != row_currency {
                        return Err(laravel::Error::new(
                            laravel::http::StatusCode::BAD_REQUEST,
                            BillingServiceError::InvalidRequest(
                                "refund currency does not match payment currency".to_owned(),
                            ),
                        ));
                    }
                    if !caps.partial_refunds {
                        if money.minor_units == row.amount_minor {
                            normalize_full_amount = true;
                            row.amount_minor
                        } else if money.minor_units < row.amount_minor {
                            return Err(laravel::Error::new(
                                laravel::http::StatusCode::BAD_REQUEST,
                                BillingServiceError::from(BillingError::UnsupportedCapability(
                                    "partial_refunds",
                                )),
                            ));
                        } else {
                            money.minor_units
                        }
                    } else {
                        money.minor_units
                    }
                }
                None => row.amount_minor.saturating_sub(row.refunded_minor),
            };
            if requested < row.amount_minor && !caps.partial_refunds {
                return Err(laravel::Error::new(
                    laravel::http::StatusCode::BAD_REQUEST,
                    BillingServiceError::from(BillingError::UnsupportedCapability(
                        "partial_refunds",
                    )),
                ));
            }

            let parent_row_id = row.id;
            let row_billing_customer_id = row.billing_customer_id;
            let child_sum = db::query!(
                tx,
                "SELECT COALESCE(SUM(amount_minor), 0)::bigint
                FROM billing_payments
                WHERE account_id = {account_uuid}
                  AND refund_of_payment_id = {parent_row_id}
                  AND kind = 'refund'
                  AND status NOT IN ('failed', 'expired')"
            )
            .scalar::<i64>()
            .await?
            .unwrap_or(0);

            let already_refunded = row.refunded_minor.max(child_sum);
            let remaining = row.amount_minor.saturating_sub(already_refunded);
            if requested <= 0 || requested > remaining {
                return Err(laravel::Error::new(
                    laravel::http::StatusCode::CONFLICT,
                    BillingServiceError::RefundExceedsRemaining {
                        requested,
                        remaining,
                    },
                ));
            }

            let idempotency_key = requested_idempotency_key
                .as_deref()
                .map(str::trim)
                .filter(|key| !key.is_empty())
                .map(str::to_owned)
                .unwrap_or_else(|| format!("refund:{reservation_id}"));
            let pending_provider_payment_id = format!("pending_refund:{reservation_id}");
            let idempotency_opt = Some(idempotency_key.clone());
            let currency_str = row.currency.trim().to_owned();
            db::query!(
                tx,
                "INSERT INTO billing_payments (
                    id, account_id, billing_customer_id, refund_of_payment_id,
                    provider, environment, provider_payment_id, correlation_id,
                    plan_key, kind, status, amount_minor, refunded_minor, currency
                )
                VALUES (
                    {reservation_id}, {account_uuid}, {row_billing_customer_id}, {parent_row_id},
                    {provider_s}, {env_s}, {pending_provider_payment_id}, {idempotency_opt},
                    NULL, 'refund', 'refund_pending', {requested}, 0, {currency_str}
                )"
            )
            .statement()
            .await?;

            Ok(RefundReservation {
                parent_id: parent_row_id,
                amount_minor: row.amount_minor,
                requested_minor: requested,
                normalize_full_amount,
                idempotency_key,
            })
        })
        .await?;

        if reservation.normalize_full_amount {
            req.amount = None;
        }
        req.idempotency_key = Some(reservation.idempotency_key.clone());

        let refund = match provider.refund_payment(req).await {
            Ok(refund) => refund,
            Err(error) => {
                if is_definitive_refund_error(&error)
                    && let Err(cleanup_err) = with_tenant_tx(account_id, async move |tx| {
                        db::query!(
                            tx,
                            "UPDATE billing_payments
                            SET status = 'failed',
                                correlation_id = NULL,
                                updated_at = now()
                            WHERE id = {reservation_id}
                              AND account_id = {account_uuid}"
                        )
                        .statement()
                        .await?;
                        Ok(())
                    })
                    .await
                {
                    tracing::warn!(
                        reservation_id = %reservation_id,
                        account_id = %account_id,
                        error = %cleanup_err,
                        "failed to release refund reservation after definitive provider error"
                    );
                }
                return Err(error.into());
            }
        };

        // Re-lock parent, promote the reservation row to the provider's refund
        // result, and update the parent refunded balance/status monotonically.
        let parent_id = reservation.parent_id;
        let amount_minor = reservation.amount_minor;
        let requested_minor = reservation.requested_minor;
        let ref_provider_id = refund.provider_refund_id.clone();
        let ref_status = payment_status_as_str(refund.status).to_owned();
        let ref_amount = refund.amount.minor_units;
        let ref_raw_status = refund.raw_status.clone();

        with_tenant_tx(account_id, async move |tx| {
            let locked = db::query!(
                tx,
                "SELECT id, billing_customer_id, plan_key, kind, status, amount_minor, refunded_minor, currency, provider_updated_at
                FROM billing_payments
                WHERE id = {parent_id}
                  AND account_id = {account_uuid}
                FOR UPDATE"
            )
            .select_one_as::<ExistingPaymentLockRow>()
            .await?
            .ok_or_else(|| {
                laravel::Error::new(
                    laravel::http::StatusCode::NOT_FOUND,
                    BillingServiceError::NotFound("payment", parent_id.to_string()),
                )
            })?;

            if ref_amount <= 0 || ref_amount > requested_minor {
                return Err(laravel::Error::new(
                    laravel::http::StatusCode::BAD_REQUEST,
                    BillingServiceError::InvalidRequest(format!(
                        "provider refund amount {ref_amount} is outside the reserved amount {requested_minor}"
                    )),
                ));
            }

            db::query!(
                tx,
                "UPDATE billing_payments
                SET provider_payment_id = {ref_provider_id},
                    status = {ref_status},
                    amount_minor = {ref_amount},
                    raw_status = {ref_raw_status},
                    updated_at = now()
                WHERE id = {reservation_id}
                  AND account_id = {account_uuid}"
            )
            .statement()
            .await?;

            let settled_sum = db::query!(
                tx,
                "SELECT COALESCE(SUM(amount_minor), 0)::bigint
                FROM billing_payments
                WHERE account_id = {account_uuid}
                  AND refund_of_payment_id = {parent_id}
                  AND kind = 'refund'
                  AND status IN ('refunded', 'partially_refunded')"
            )
            .scalar::<i64>()
            .await?
            .unwrap_or(0);

            let has_pending = db::query!(
                tx,
                "SELECT EXISTS(
                    SELECT 1
                    FROM billing_payments
                    WHERE account_id = {account_uuid}
                      AND refund_of_payment_id = {parent_id}
                      AND kind = 'refund'
                      AND status = 'refund_pending'
                )"
            )
            .scalar::<bool>()
            .await?
            .unwrap_or(false);

            let new_refunded =
                merged_refunded_minor(locked.refunded_minor, settled_sum, amount_minor);
            let existing_parent_status = parse_payment_status(&locked.status).map_err(|e| {
                laravel::Error::new(laravel::http::StatusCode::INTERNAL_SERVER_ERROR, e)
            })?;
            let candidate_status = if new_refunded >= amount_minor {
                PaymentStatus::Refunded
            } else if new_refunded > 0 {
                PaymentStatus::PartiallyRefunded
            } else if has_pending {
                PaymentStatus::RefundPending
            } else {
                existing_parent_status
            };
            let new_parent_status = if should_apply_payment_update(
                existing_parent_status,
                None,
                candidate_status,
                None,
            ) {
                candidate_status
            } else {
                existing_parent_status
            };
            let new_parent_status_s = payment_status_as_str(new_parent_status).to_owned();

            db::query!(
                tx,
                "UPDATE billing_payments
                SET refunded_minor = {new_refunded},
                    status = {new_parent_status_s},
                    updated_at = now()
                WHERE id = {parent_id}
                  AND account_id = {account_uuid}"
            )
            .statement()
            .await?;

            if locked.kind == "one_time"
                && matches!(
                    new_parent_status,
                    PaymentStatus::Refunded | PaymentStatus::Disputed
                )
            {
                db::query!(
                    tx,
                    "UPDATE account_entitlements
                    SET revoked_at = COALESCE(revoked_at, now())
                    WHERE account_id = {account_uuid}
                      AND source_type = 'one_time_payment'
                      AND source_id = {parent_id}"
                )
                .statement()
                .await?;
            }

            Ok(())
        })
        .await?;

        Ok(refund)
    }

    /// Create a customer self-service portal session when supported by the provider.
    ///
    /// # Errors
    ///
    /// Returns [`BillingServiceError`] if the provider lacks `customer_portal`,
    /// the customer does not belong to `req.account_id`, or the provider fails.
    pub async fn create_portal_session(
        &self,
        provider_id: BillingProviderId,
        environment: BillingEnvironment,
        req: PortalRequest,
    ) -> Result<PortalSession, BillingServiceError> {
        let provider = self.require_provider(provider_id, environment)?;
        if !provider.capabilities().customer_portal {
            return Err(BillingError::UnsupportedCapability("create_portal_session").into());
        }

        let account_id = req.account_id;
        let account_uuid = account_id.as_uuid();
        let provider_s = provider_id.as_str().to_owned();
        let env_s = environment.as_str().to_owned();
        let cus_id = req.provider_customer_id.clone();

        let exists = with_tenant_tx(account_id, async move |tx| {
            let found = db::query!(
                tx,
                "SELECT EXISTS (
                    SELECT 1 FROM billing_customers
                    WHERE account_id = {account_uuid}
                      AND provider = {provider_s}
                      AND environment = {env_s}
                      AND provider_customer_id = {cus_id}
                      AND provider_customer_id NOT LIKE 'pending_customer:%'
                )"
            )
            .scalar::<bool>()
            .await?
            .unwrap_or(false);
            Ok(found)
        })
        .await?;

        if !exists {
            return Err(BillingServiceError::NotFound(
                "customer",
                req.provider_customer_id,
            ));
        }

        Ok(provider.create_portal_session(req).await?)
    }

    /// Verify a webhook fail-closed, scrub sensitive payload fields, and persist
    /// it idempotently under `UNIQUE (provider, environment, dedup_key)`.
    ///
    /// # Errors
    ///
    /// Returns [`BillingServiceError::ProviderNotRegistered`] or
    /// [`BillingServiceError::Webhook`] without touching the database when
    /// verification fails.
    pub async fn ingest_webhook(
        &self,
        provider_id: BillingProviderId,
        environment: BillingEnvironment,
        headers: &http::HeaderMap,
        raw_body: &[u8],
    ) -> Result<IngestWebhookOutcome, BillingServiceError> {
        let provider = self.require_provider(provider_id, environment)?;
        let event = provider.verify_webhook(headers, raw_body).await?;
        if event.provider != provider_id || event.environment != environment {
            return Err(BillingServiceError::InvalidRequest(format!(
                "webhook event provider/environment mismatch: expected `{provider_id}`/`{environment}`, got `{}`/`{}`",
                event.provider, event.environment
            )));
        }

        let raw_json: serde_json::Value = serde_json::from_slice(raw_body)
            .map_err(|e| WebhookError::MalformedPayload(e.to_string()))?;
        let scrubbed_payload = scrub_webhook_payload(&raw_json);

        let id = Uuid::now_v7();
        let provider_s = event.provider.as_str().to_owned();
        let env_s = event.environment.as_str().to_owned();
        let provider_event_id = event.provider_event_id.clone();
        let dedup_key = event.dedup_key.clone();
        let payload_hash = event.payload_hash.clone();
        let event_type = event.event_type.clone();
        let entity_external_id = event.entity_external_id.clone();
        let entity_status = event.entity_status.clone();
        let event_occurred_at = event.event_occurred_at.map(|t| t.as_timestamp());

        let inserted_id = db::query!(
            "INSERT INTO billing_webhook_events (
                id, provider, environment, provider_event_id, dedup_key, payload_hash,
                event_type, entity_external_id, entity_status, event_occurred_at, payload, status
            )
            VALUES (
                {id}, {provider_s}, {env_s}, {provider_event_id}, {dedup_key}, {payload_hash},
                {event_type}, {entity_external_id}, {entity_status}, {event_occurred_at}, {scrubbed_payload}, 'pending'
            )
            ON CONFLICT (provider, environment, dedup_key) DO NOTHING
            RETURNING id"
        )
        .scalar::<Uuid>()
        .await?;

        Ok(IngestWebhookOutcome {
            duplicate: inserted_id.is_none(),
            event_id: inserted_id,
            event,
        })
    }

    /// Reconcile a persisted webhook event against the provider's canonical API,
    /// enforcing cross-tenant ownership and monotonic updates.
    ///
    /// # Errors
    ///
    /// Returns [`BillingServiceError`] on cross-tenant mismatch, unattributable
    /// event, provider failure, or DB failure.
    pub async fn reconcile_webhook_event(&self, event_id: Uuid) -> Result<(), BillingServiceError> {
        let row = db::query!(
            "UPDATE billing_webhook_events
            SET attempts = CASE WHEN status IN ('processed', 'ignored') THEN attempts ELSE attempts + 1 END
            WHERE id = {event_id}
            RETURNING provider, environment, event_type, entity_external_id, status, payload"
        )
        .select_one_as::<WebhookEventRow>()
        .await?
        .ok_or_else(|| BillingServiceError::NotFound("webhook_event", event_id.to_string()))?;

        if row.status == "processed" || row.status == "ignored" {
            return Ok(());
        }

        let provider_id = row
            .provider
            .parse::<BillingProviderId>()
            .map_err(BillingServiceError::Database)?;
        let environment = row
            .environment
            .parse::<BillingEnvironment>()
            .map_err(BillingServiceError::Database)?;

        let Some(entity_id) = row.entity_external_id else {
            self.mark_webhook_status(event_id, None, "ignored", None)
                .await?;
            return Ok(());
        };

        let payload_public_lead_id = extract_public_lead_id(&row.payload);

        let outcome = match classify_webhook_event(&row.event_type) {
            WebhookRoute::Subscription => self
                .reconcile_subscription_by_id(provider_id, environment, &entity_id)
                .await
                .map(|(account_id, _)| Some(account_id)),
            WebhookRoute::Payment => {
                self.reconcile_payment_or_public_lead(
                    provider_id,
                    environment,
                    &entity_id,
                    payload_public_lead_id,
                )
                .await
            }
            WebhookRoute::Ignored => {
                self.mark_webhook_status(event_id, None, "ignored", None)
                    .await?;
                return Ok(());
            }
        };

        match outcome {
            Ok(account_id) => {
                self.mark_webhook_status(
                    event_id,
                    account_id.map(|a| a.as_uuid()),
                    "processed",
                    None,
                )
                .await?;
                Ok(())
            }
            Err(err) => {
                let message = err.to_string();
                let _ = self
                    .mark_webhook_status(event_id, None, "failed", Some(message))
                    .await;
                Err(err)
            }
        }
    }

    /// Convenience entrypoint combining [`Self::ingest_webhook`] and
    /// [`Self::reconcile_webhook_event`] for newly inserted events, and
    /// atomically claiming an existing `failed` row for retry.
    ///
    /// When a duplicate webhook matches a row whose status is `'failed'`, this
    /// method atomically transitions it to `'pending'`, clears `error`, and
    /// re-runs [`Self::reconcile_webhook_event`] using `FOR UPDATE SKIP LOCKED`
    /// so concurrent retries cannot double-reconcile the same row. Duplicates
    /// in `'pending'`, `'processed'`, or `'ignored'` states return immediately
    /// with `duplicate: true` and `event_id: None`.
    ///
    /// # Errors
    ///
    /// Returns [`BillingServiceError`] if ingestion or reconciliation fails.
    pub async fn ingest_and_reconcile_webhook(
        &self,
        provider_id: BillingProviderId,
        environment: BillingEnvironment,
        headers: &http::HeaderMap,
        raw_body: &[u8],
    ) -> Result<IngestWebhookOutcome, BillingServiceError> {
        let outcome = self
            .ingest_webhook(provider_id, environment, headers, raw_body)
            .await?;
        if let Some(event_id) = outcome.event_id {
            self.reconcile_webhook_event(event_id).await?;
            return Ok(outcome);
        }

        let provider_s = outcome.event.provider.as_str().to_owned();
        let env_s = outcome.event.environment.as_str().to_owned();
        let dedup_key = outcome.event.dedup_key.clone();
        let claimed_failed_id = db::query!(
            "UPDATE billing_webhook_events
            SET status = 'pending', error = NULL
            WHERE id = (
                SELECT id
                FROM billing_webhook_events
                WHERE provider = {provider_s}
                  AND environment = {env_s}
                  AND dedup_key = {dedup_key}
                  AND status = 'failed'
                FOR UPDATE SKIP LOCKED
            )
            RETURNING id"
        )
        .scalar::<Uuid>()
        .await?;
        if let Some(failed_id) = claimed_failed_id {
            self.reconcile_webhook_event(failed_id).await?;
            return Ok(IngestWebhookOutcome {
                duplicate: false,
                event_id: Some(failed_id),
                event: outcome.event,
            });
        }

        Ok(outcome)
    }

    /// Fetch canonical payment state from the provider, verify account ownership
    /// via `billing_resolve_account_id`, and apply monotonically inside
    /// [`with_tenant_tx`].
    ///
    /// # Errors
    ///
    /// Returns [`BillingServiceError::CrossTenantMismatch`],
    /// [`BillingServiceError::UnattributableEvent`], provider, or DB errors.
    pub async fn reconcile_payment_by_id(
        &self,
        provider_id: BillingProviderId,
        environment: BillingEnvironment,
        provider_payment_id: &str,
    ) -> Result<(AccountId, CanonicalPayment), BillingServiceError> {
        let provider = self.require_provider(provider_id, environment)?;
        let canonical = provider.reconcile_payment(provider_payment_id).await?;
        if canonical.provider != provider_id || canonical.environment != environment {
            return Err(BillingServiceError::InvalidRequest(format!(
                "canonical payment provider/environment mismatch: expected `{provider_id}`/`{environment}`, got `{}`/`{}`",
                canonical.provider, canonical.environment
            )));
        }
        let account_id = self
            .resolve_and_verify_account(
                provider_id,
                environment,
                canonical.provider_customer_id.as_deref(),
                canonical.provider_subscription_id.as_deref(),
                Some(&canonical.provider_payment_id),
                canonical.account_id,
            )
            .await?;

        self.apply_canonical_payment(account_id, &canonical).await?;
        Ok((account_id, canonical))
    }

    async fn reconcile_payment_or_public_lead(
        &self,
        provider_id: BillingProviderId,
        environment: BillingEnvironment,
        entity_id: &str,
        payload_public_lead_id: Option<Uuid>,
    ) -> Result<Option<AccountId>, BillingServiceError> {
        let provider = self.require_provider(provider_id, environment)?;
        let canonical = provider.reconcile_payment(entity_id).await?;
        if canonical.provider != provider_id || canonical.environment != environment {
            return Err(BillingServiceError::InvalidRequest(format!(
                "canonical payment provider/environment mismatch: expected `{provider_id}`/`{environment}`, got `{}`/`{}`",
                canonical.provider, canonical.environment
            )));
        }

        let candidate_lead_id = payload_public_lead_id
            .or_else(|| {
                canonical
                    .correlation_id
                    .as_deref()
                    .and_then(|cid| cid.strip_prefix("public_lead:"))
                    .and_then(|raw| Uuid::parse_str(raw.trim()).ok())
            })
            .or_else(|| canonical.account_id.map(|a| a.as_uuid()));

        let provider_s = provider_id.as_str().to_owned();
        let env_s = environment.as_str().to_owned();
        let entity_id_s = entity_id.to_owned();
        let mut matched_checkout_id = entity_id_s.clone();
        let mut matched_lead = db::query!(
            "SELECT billing_find_public_lead_for_webhook({provider_s}, {env_s}, {entity_id_s}, {candidate_lead_id})"
        )
        .scalar::<Option<Uuid>>()
        .await?
        .flatten();

        if matched_lead.is_none() && canonical.provider_payment_id != entity_id {
            let canonical_id_s = canonical.provider_payment_id.clone();
            matched_lead = db::query!(
                "SELECT billing_find_public_lead_for_webhook({provider_s}, {env_s}, {canonical_id_s}, {candidate_lead_id})"
            )
            .scalar::<Option<Uuid>>()
            .await?
            .flatten();
            if matched_lead.is_some() {
                matched_checkout_id = canonical.provider_payment_id.clone();
            }
        }

        if let Some(lead_id) = matched_lead {
            let new_status = match canonical.status {
                PaymentStatus::Succeeded => Some("paid"),
                PaymentStatus::Failed | PaymentStatus::Expired => Some("failed"),
                _ => None,
            };
            if let Some(status_s) = new_status {
                let status_param = status_s.to_owned();
                let lead_opt = Some(lead_id);
                db::query!(
                    "SELECT billing_reconcile_public_lead({provider_s}, {env_s}, {matched_checkout_id}, {lead_opt}, {status_param})"
                )
                .scalar::<Option<Uuid>>()
                .await?;
            }
            return Ok(None);
        }

        let account_id = self
            .resolve_and_verify_account(
                provider_id,
                environment,
                canonical.provider_customer_id.as_deref(),
                canonical.provider_subscription_id.as_deref(),
                Some(&canonical.provider_payment_id),
                canonical.account_id,
            )
            .await?;
        self.apply_canonical_payment(account_id, &canonical).await?;
        Ok(Some(account_id))
    }

    /// Fetch canonical subscription state from the provider, verify account
    /// ownership via `billing_resolve_account_id`, and apply monotonically
    /// inside [`with_tenant_tx`].
    ///
    /// # Errors
    ///
    /// Returns [`BillingServiceError::CrossTenantMismatch`],
    /// [`BillingServiceError::UnattributableEvent`], provider, or DB errors.
    pub async fn reconcile_subscription_by_id(
        &self,
        provider_id: BillingProviderId,
        environment: BillingEnvironment,
        provider_subscription_id: &str,
    ) -> Result<(AccountId, CanonicalSubscription), BillingServiceError> {
        let provider = self.require_provider(provider_id, environment)?;
        let canonical = provider
            .reconcile_subscription(provider_subscription_id)
            .await?;
        if canonical.provider != provider_id || canonical.environment != environment {
            return Err(BillingServiceError::InvalidRequest(format!(
                "canonical subscription provider/environment mismatch: expected `{provider_id}`/`{environment}`, got `{}`/`{}`",
                canonical.provider, canonical.environment
            )));
        }
        let account_id = self
            .resolve_and_verify_account(
                provider_id,
                environment,
                canonical.provider_customer_id.as_deref(),
                Some(&canonical.provider_subscription_id),
                None,
                canonical.account_id,
            )
            .await?;

        self.apply_canonical_subscription(account_id, &canonical)
            .await?;
        Ok((account_id, canonical))
    }

    async fn resolve_and_verify_account(
        &self,
        provider_id: BillingProviderId,
        environment: BillingEnvironment,
        customer_id: Option<&str>,
        subscription_id: Option<&str>,
        payment_id: Option<&str>,
        canonical_account: Option<AccountId>,
    ) -> Result<AccountId, BillingServiceError> {
        let provider_s = provider_id.as_str().to_owned();
        let env_s = environment.as_str().to_owned();
        let cus = customer_id.map(str::to_owned);
        let sub = subscription_id.map(str::to_owned);
        let pay = payment_id.map(str::to_owned);

        let resolution = db::query!(
            "SELECT billing_resolve_account_id({provider_s}, {env_s}, {cus}, {sub}, {pay})"
        )
        .scalar::<Option<Uuid>>()
        .await;

        let resolved = match resolution {
            Ok(value) => value.flatten().map(AccountId::from_uuid),
            Err(error) if error.to_string().contains("billing_cross_tenant_conflict") => {
                let mut accounts: Vec<AccountId> = Vec::new();
                let identifiers = [
                    (None, None, pay.clone()),
                    (None, sub.clone(), None),
                    (cus.clone(), None, None),
                ];
                for (customer, subscription, payment) in identifiers {
                    let single = db::query!(
                        "SELECT billing_resolve_account_id({provider_s}, {env_s}, {customer}, {subscription}, {payment})"
                    )
                    .scalar::<Option<Uuid>>()
                    .await?
                    .flatten()
                    .map(AccountId::from_uuid);
                    if let Some(account) = single
                        && !accounts.contains(&account)
                    {
                        accounts.push(account);
                    }
                }
                let canonical = canonical_account
                    .or_else(|| accounts.get(1).copied())
                    .unwrap_or_default();
                let resolved = accounts
                    .into_iter()
                    .find(|account| *account != canonical)
                    .unwrap_or(canonical);
                return Err(BillingServiceError::CrossTenantMismatch {
                    resolved,
                    canonical,
                });
            }
            Err(error) => return Err(error.into()),
        };

        match (resolved, canonical_account) {
            (Some(res), Some(can)) if res != can => Err(BillingServiceError::CrossTenantMismatch {
                resolved: res,
                canonical: can,
            }),
            (Some(res), _) => Ok(res),
            (None, Some(can)) => Ok(can),
            (None, None) => {
                let target = payment_id
                    .or(subscription_id)
                    .or(customer_id)
                    .unwrap_or("unknown");
                Err(BillingServiceError::UnattributableEvent(target.to_owned()))
            }
        }
    }

    async fn apply_canonical_subscription(
        &self,
        account_id: AccountId,
        canonical: &CanonicalSubscription,
    ) -> Result<(), BillingServiceError> {
        let account_uuid = account_id.as_uuid();
        let provider_s = canonical.provider.as_str().to_owned();
        let env_s = canonical.environment.as_str().to_owned();
        let provider_sub_id = canonical.provider_subscription_id.clone();
        let provider_cus_id = canonical.provider_customer_id.clone();
        let plan_key = canonical.plan_key.clone();
        let provider_price_id = canonical.provider_price_id.clone();
        let incoming_status = canonical.status;
        let incoming_status_s = subscription_status_as_str(incoming_status).to_owned();
        let pm_kind_s = payment_method_as_str(canonical.payment_method_kind).to_owned();
        let interval_s = billing_interval_as_str(canonical.interval).to_owned();
        let amount_minor = canonical.amount.minor_units;
        let currency = canonical.amount.currency.as_str().to_owned();
        let trial_ends_at = canonical.trial_ends_at.map(|t| t.as_timestamp());
        let period_start = canonical.current_period_start.map(|t| t.as_timestamp());
        let period_end = canonical.current_period_end.map(|t| t.as_timestamp());
        let cancel_at_period_end = canonical.cancel_at_period_end;
        let canceled_at = canonical.canceled_at.map(|t| t.as_timestamp());
        let incoming_updated_at = canonical.provider_updated_at;
        let incoming_updated_ts = incoming_updated_at.map(|t| t.as_timestamp());
        let raw_status = canonical.raw_status.clone();
        let grace_secs = self.config.grace_period_secs;
        let cpe_opt = canonical.current_period_end;
        let te_opt = canonical.trial_ends_at;

        with_tenant_tx(account_id, async move |tx| {
            let existing = db::query!(
                tx,
                "SELECT id, status, provider_updated_at
                FROM billing_subscriptions
                WHERE account_id = {account_uuid}
                  AND provider = {provider_s}
                  AND environment = {env_s}
                  AND provider_subscription_id = {provider_sub_id}
                FOR UPDATE"
            )
            .select_one_as::<ExistingSubLockRow>()
            .await?;

            if let Some(ref ex) = existing {
                let ex_status = parse_subscription_status(&ex.status).map_err(|e| {
                    laravel::Error::new(laravel::http::StatusCode::INTERNAL_SERVER_ERROR, e)
                })?;
                let ex_updated = ex.provider_updated_at.map(IsoDateTime::from_timestamp);
                if !should_apply_subscription_update(
                    ex_status,
                    ex_updated,
                    incoming_status,
                    incoming_updated_at,
                ) {
                    return Ok(());
                }
            }

            let billing_customer_id = if let Some(ref cus_ext) = provider_cus_id {
                match db::query!(
                    tx,
                    "SELECT id FROM billing_customers
                    WHERE account_id = {account_uuid}
                      AND provider = {provider_s}
                      AND environment = {env_s}
                      AND provider_customer_id = {cus_ext}
                    LIMIT 1"
                )
                .scalar::<Uuid>()
                .await?
                {
                    Some(id) => Some(id),
                    None => {
                        let new_cus_id = Uuid::now_v7();
                        db::query!(
                            tx,
                            "INSERT INTO billing_customers (
                                id, account_id, provider, environment, provider_customer_id, billing_email
                            )
                            VALUES (
                                {new_cus_id}, {account_uuid}, {provider_s}, {env_s}, {cus_ext}, ''
                            )
                            ON CONFLICT (account_id, provider, environment) DO UPDATE SET
                                provider_customer_id = CASE
                                    WHEN billing_customers.provider_customer_id LIKE 'pending_customer:%'
                                        THEN EXCLUDED.provider_customer_id
                                    ELSE billing_customers.provider_customer_id
                                END,
                                updated_at = now()
                            RETURNING id"
                        )
                        .scalar::<Uuid>()
                        .await?
                    }
                }
            } else {
                db::query!(
                    tx,
                    "SELECT id FROM billing_customers
                    WHERE account_id = {account_uuid}
                      AND provider = {provider_s}
                      AND environment = {env_s}
                    LIMIT 1"
                )
                .scalar::<Uuid>()
                .await?
            }
            .ok_or_else(|| {
                laravel::Error::new(
                    laravel::http::StatusCode::NOT_FOUND,
                    BillingServiceError::NotFound(
                        "customer",
                        provider_cus_id.clone().unwrap_or_default(),
                    ),
                )
            })?;

            let sub_row_id = existing.map_or_else(Uuid::now_v7, |r| r.id);
            db::query!(
                tx,
                "INSERT INTO billing_subscriptions (
                    id, account_id, billing_customer_id, provider, environment,
                    provider_subscription_id, plan_key, provider_price_id, status,
                    payment_method_kind, interval, amount_minor, currency,
                    trial_ends_at, current_period_start, current_period_end,
                    cancel_at_period_end, canceled_at, provider_updated_at, raw_status
                )
                VALUES (
                    {sub_row_id}, {account_uuid}, {billing_customer_id}, {provider_s}, {env_s},
                    {provider_sub_id}, {plan_key}, {provider_price_id}, {incoming_status_s},
                    {pm_kind_s}, {interval_s}, {amount_minor}, {currency},
                    {trial_ends_at}, {period_start}, {period_end},
                    {cancel_at_period_end}, {canceled_at}, {incoming_updated_ts}, {raw_status}
                )
                ON CONFLICT (provider, environment, provider_subscription_id) DO UPDATE SET
                    plan_key = EXCLUDED.plan_key,
                    provider_price_id = EXCLUDED.provider_price_id,
                    status = EXCLUDED.status,
                    payment_method_kind = EXCLUDED.payment_method_kind,
                    interval = EXCLUDED.interval,
                    amount_minor = EXCLUDED.amount_minor,
                    currency = EXCLUDED.currency,
                    trial_ends_at = EXCLUDED.trial_ends_at,
                    current_period_start = EXCLUDED.current_period_start,
                    current_period_end = EXCLUDED.current_period_end,
                    cancel_at_period_end = EXCLUDED.cancel_at_period_end,
                    canceled_at = EXCLUDED.canceled_at,
                    provider_updated_at = EXCLUDED.provider_updated_at,
                    raw_status = EXCLUDED.raw_status,
                    updated_at = now()"
            )
            .statement()
            .await?;

            // Recompute subscription-sourced entitlements.
            let now = jiff::Timestamp::now();
            let grants = subscription_grants_entitlement(
                incoming_status,
                cpe_opt,
                te_opt,
                grace_secs,
                now,
            );
            if grants {
                let feature_keys = load_plan_features(tx, plan_key.as_deref()).await?;
                let expires_ts = if incoming_status == SubscriptionStatus::PastDue {
                    period_end.or(trial_ends_at).and_then(|anchor| {
                        past_due_deadline(IsoDateTime::from_timestamp(anchor), grace_secs)
                    })
                } else {
                    period_end.or(trial_ends_at)
                };
                for feature_key in &feature_keys {
                    let ent_id = Uuid::now_v7();
                    let meta = serde_json::json!({ "plan_key": plan_key });
                    db::query!(
                        tx,
                        "INSERT INTO account_entitlements (
                            id, account_id, feature_key, source_type, source_id,
                            granted_at, expires_at, revoked_at, metadata
                        )
                        VALUES (
                            {ent_id}, {account_uuid}, {feature_key}, 'subscription', {sub_row_id},
                            now(), {expires_ts}, NULL, {meta}
                        )
                        ON CONFLICT (account_id, feature_key, source_type, source_id) DO UPDATE SET
                            expires_at = EXCLUDED.expires_at,
                            revoked_at = NULL,
                            metadata = EXCLUDED.metadata"
                    )
                    .statement()
                    .await?;
                }

                // Revoke features dropped by a downgrade (or all features when
                // the loaded list is empty).
                let existing_entitlements = db::query!(
                    tx,
                    "SELECT feature_key
                    FROM account_entitlements
                    WHERE account_id = {account_uuid}
                      AND source_type = 'subscription'
                      AND source_id = {sub_row_id}
                      AND revoked_at IS NULL"
                )
                .select_as::<FeatureKeyRow>()
                .await?;
                for existing_row in existing_entitlements {
                    if !feature_keys
                        .iter()
                        .any(|kept| kept == &existing_row.feature_key)
                    {
                        let dropped_key = existing_row.feature_key;
                        db::query!(
                            tx,
                            "UPDATE account_entitlements
                            SET revoked_at = COALESCE(revoked_at, now())
                            WHERE account_id = {account_uuid}
                              AND feature_key = {dropped_key}
                              AND source_type = 'subscription'
                              AND source_id = {sub_row_id}
                              AND revoked_at IS NULL"
                        )
                        .statement()
                        .await?;
                    }
                }
            } else {
                db::query!(
                    tx,
                    "UPDATE account_entitlements
                    SET revoked_at = COALESCE(revoked_at, now())
                    WHERE account_id = {account_uuid}
                      AND source_type = 'subscription'
                      AND source_id = {sub_row_id}"
                )
                .statement()
                .await?;
            }

            Ok(())
        })
        .await?;

        Ok(())
    }

    async fn apply_canonical_payment(
        &self,
        account_id: AccountId,
        canonical: &CanonicalPayment,
    ) -> Result<(), BillingServiceError> {
        let account_uuid = account_id.as_uuid();
        let provider_s = canonical.provider.as_str().to_owned();
        let env_s = canonical.environment.as_str().to_owned();
        let provider_pay_id = canonical.provider_payment_id.clone();
        let provider_sub_id = canonical.provider_subscription_id.clone();
        let provider_cus_id = canonical.provider_customer_id.clone();
        let correlation_id = canonical.correlation_id.clone();
        let kind = canonical.kind;
        let kind_s = payment_kind_as_str(kind).to_owned();
        let incoming_status = canonical.status;
        let incoming_status_s = payment_status_as_str(incoming_status).to_owned();
        let amount_minor = canonical.amount.minor_units.max(0);
        let incoming_refunded = canonical.refunded_amount.minor_units;
        let currency = canonical.amount.currency.as_str().to_owned();
        let paid_at = canonical.paid_at.map(|t| t.as_timestamp());
        let expires_at = canonical.expires_at.map(|t| t.as_timestamp());
        let incoming_updated_at = canonical.provider_updated_at;
        let incoming_updated_ts = incoming_updated_at.map(|t| t.as_timestamp());
        let raw_status = canonical.raw_status.clone();

        with_tenant_tx(account_id, async move |tx| {
            let existing = db::query!(
                tx,
                "SELECT id, billing_customer_id, plan_key, kind, status, amount_minor, refunded_minor, currency, provider_updated_at
                FROM billing_payments
                WHERE account_id = {account_uuid}
                  AND provider = {provider_s}
                  AND environment = {env_s}
                  AND provider_payment_id = {provider_pay_id}
                FOR UPDATE"
            )
            .select_one_as::<ExistingPaymentLockRow>()
            .await?;

            let existing_plan_key = existing.as_ref().and_then(|ex| ex.plan_key.clone());

            let final_refunded = if let Some(ref ex) = existing {
                let ex_status = parse_payment_status(&ex.status).map_err(|e| {
                    laravel::Error::new(laravel::http::StatusCode::INTERNAL_SERVER_ERROR, e)
                })?;
                let ex_updated = ex.provider_updated_at.map(IsoDateTime::from_timestamp);
                if !should_apply_payment_update(
                    ex_status,
                    ex_updated,
                    incoming_status,
                    incoming_updated_at,
                ) {
                    return Ok(());
                }
                merged_refunded_minor(ex.refunded_minor, incoming_refunded, amount_minor)
            } else {
                merged_refunded_minor(0, incoming_refunded, amount_minor)
            };

            let billing_customer_id = if let Some(ref cus_ext) = provider_cus_id {
                match db::query!(
                    tx,
                    "SELECT id FROM billing_customers
                    WHERE account_id = {account_uuid}
                      AND provider = {provider_s}
                      AND environment = {env_s}
                      AND provider_customer_id = {cus_ext}
                    LIMIT 1"
                )
                .scalar::<Uuid>()
                .await?
                {
                    Some(id) => Some(id),
                    None => {
                        let new_cus_id = Uuid::now_v7();
                        db::query!(
                            tx,
                            "INSERT INTO billing_customers (
                                id, account_id, provider, environment, provider_customer_id, billing_email
                            )
                            VALUES (
                                {new_cus_id}, {account_uuid}, {provider_s}, {env_s}, {cus_ext}, ''
                            )
                            ON CONFLICT (account_id, provider, environment) DO UPDATE SET
                                provider_customer_id = CASE
                                    WHEN billing_customers.provider_customer_id LIKE 'pending_customer:%'
                                        THEN EXCLUDED.provider_customer_id
                                    ELSE billing_customers.provider_customer_id
                                END,
                                updated_at = now()
                            RETURNING id"
                        )
                        .scalar::<Uuid>()
                        .await?
                    }
                }
            } else {
                db::query!(
                    tx,
                    "SELECT id FROM billing_customers
                    WHERE account_id = {account_uuid}
                      AND provider = {provider_s}
                      AND environment = {env_s}
                    LIMIT 1"
                )
                .scalar::<Uuid>()
                .await?
            }
            .ok_or_else(|| {
                laravel::Error::new(
                    laravel::http::StatusCode::NOT_FOUND,
                    BillingServiceError::NotFound(
                        "customer",
                        provider_cus_id.clone().unwrap_or_default(),
                    ),
                )
            })?;

            let billing_subscription_id = if let Some(ref sub_ext) = provider_sub_id {
                db::query!(
                    tx,
                    "SELECT id FROM billing_subscriptions
                    WHERE account_id = {account_uuid}
                      AND provider = {provider_s}
                      AND environment = {env_s}
                      AND provider_subscription_id = {sub_ext}
                    LIMIT 1"
                )
                .scalar::<Uuid>()
                .await?
            } else {
                None
            };

            let pay_row_id = existing.map_or_else(Uuid::now_v7, |r| r.id);
            db::query!(
                tx,
                "INSERT INTO billing_payments (
                    id, account_id, billing_customer_id, billing_subscription_id,
                    provider, environment, provider_payment_id, correlation_id,
                    plan_key, kind, status, amount_minor, refunded_minor, currency,
                    paid_at, expires_at, provider_updated_at, raw_status
                )
                VALUES (
                    {pay_row_id}, {account_uuid}, {billing_customer_id}, {billing_subscription_id},
                    {provider_s}, {env_s}, {provider_pay_id}, {correlation_id},
                    {existing_plan_key}, {kind_s}, {incoming_status_s}, {amount_minor}, {final_refunded}, {currency},
                    {paid_at}, {expires_at}, {incoming_updated_ts}, {raw_status}
                )
                ON CONFLICT (provider, environment, provider_payment_id) DO UPDATE SET
                    billing_subscription_id = COALESCE(EXCLUDED.billing_subscription_id, billing_payments.billing_subscription_id),
                    correlation_id = COALESCE(EXCLUDED.correlation_id, billing_payments.correlation_id),
                    plan_key = COALESCE(billing_payments.plan_key, EXCLUDED.plan_key),
                    status = EXCLUDED.status,
                    amount_minor = EXCLUDED.amount_minor,
                    refunded_minor = EXCLUDED.refunded_minor,
                    currency = EXCLUDED.currency,
                    paid_at = COALESCE(EXCLUDED.paid_at, billing_payments.paid_at),
                    expires_at = EXCLUDED.expires_at,
                    provider_updated_at = EXCLUDED.provider_updated_at,
                    raw_status = EXCLUDED.raw_status,
                    updated_at = now()"
            )
            .statement()
            .await?;

            // Only one-time payments directly grant/revoke entitlements.
            // A subscription cycle payment in `Processing` (e.g. Pix Automático
            // 3-day pre-debit window) never revokes subscription entitlements.
            if kind == PaymentKind::OneTime {
                if one_time_payment_grants_entitlement(incoming_status) {
                    if let Some(ref pk) = existing_plan_key {
                        let feature_keys = load_plan_features(tx, Some(pk.as_str())).await?;
                        for feature_key in feature_keys {
                            let ent_id = Uuid::now_v7();
                            let meta = serde_json::json!({ "plan_key": pk });
                            db::query!(
                                tx,
                                "INSERT INTO account_entitlements (
                                    id, account_id, feature_key, source_type, source_id,
                                    granted_at, expires_at, revoked_at, metadata
                                )
                                VALUES (
                                    {ent_id}, {account_uuid}, {feature_key}, 'one_time_payment', {pay_row_id},
                                    now(), NULL, NULL, {meta}
                                )
                                ON CONFLICT (account_id, feature_key, source_type, source_id) DO UPDATE SET
                                    revoked_at = NULL,
                                    metadata = EXCLUDED.metadata"
                            )
                            .statement()
                            .await?;
                        }
                    }
                } else {
                    db::query!(
                        tx,
                        "UPDATE account_entitlements
                        SET revoked_at = COALESCE(revoked_at, now())
                        WHERE account_id = {account_uuid}
                          AND source_type = 'one_time_payment'
                          AND source_id = {pay_row_id}"
                    )
                    .statement()
                    .await?;
                }
            }

            Ok(())
        })
        .await?;

        Ok(())
    }

    async fn mark_webhook_status(
        &self,
        event_id: Uuid,
        account_id: Option<Uuid>,
        status: &'static str,
        error: Option<String>,
    ) -> Result<(), BillingServiceError> {
        let status_s = status.to_owned();
        db::query!(
            "UPDATE billing_webhook_events
            SET account_id = COALESCE({account_id}, account_id),
                status = {status_s},
                processed_at = now(),
                error = {error}
            WHERE id = {event_id}"
        )
        .statement()
        .await?;
        Ok(())
    }

    /// Grant or reactivate an entitlement row for `account_id`.
    ///
    /// # Errors
    ///
    /// Returns [`BillingServiceError::Database`] on SQL failure.
    pub async fn grant_entitlement(
        &self,
        account_id: AccountId,
        feature_key: &str,
        source_type: EntitlementSourceType,
        source_id: Option<Uuid>,
        expires_at: Option<IsoDateTime>,
        metadata: serde_json::Value,
    ) -> Result<Uuid, BillingServiceError> {
        let ent_id = Uuid::now_v7();
        let account_uuid = account_id.as_uuid();
        let feature_key = feature_key.to_owned();
        let source_s = entitlement_source_as_str(source_type).to_owned();
        let expires_ts = expires_at.map(|t| t.as_timestamp());

        let saved_id = with_tenant_tx(account_id, async move |tx| {
            let row_id = db::query!(
                tx,
                "INSERT INTO account_entitlements (
                    id, account_id, feature_key, source_type, source_id,
                    granted_at, expires_at, revoked_at, metadata
                )
                VALUES (
                    {ent_id}, {account_uuid}, {feature_key}, {source_s}, {source_id},
                    now(), {expires_ts}, NULL, {metadata}
                )
                ON CONFLICT (account_id, feature_key, source_type, source_id) DO UPDATE SET
                    expires_at = EXCLUDED.expires_at,
                    revoked_at = NULL,
                    metadata = EXCLUDED.metadata
                RETURNING id"
            )
            .scalar::<Uuid>()
            .await?
            .ok_or_else(|| {
                laravel::abort_with(
                    laravel::http::StatusCode::INTERNAL_SERVER_ERROR,
                    "grant_entitlement returned no id",
                )
            })?;
            Ok(row_id)
        })
        .await?;

        Ok(saved_id)
    }

    /// Revoke an entitlement row for `account_id`.
    ///
    /// # Errors
    ///
    /// Returns [`BillingServiceError::Database`] on SQL failure.
    pub async fn revoke_entitlement(
        &self,
        account_id: AccountId,
        feature_key: &str,
        source_type: EntitlementSourceType,
        source_id: Option<Uuid>,
    ) -> Result<u64, BillingServiceError> {
        let account_uuid = account_id.as_uuid();
        let feature_key = feature_key.to_owned();
        let source_s = entitlement_source_as_str(source_type).to_owned();

        let count = with_tenant_tx(account_id, async move |tx| {
            let res = db::query!(
                tx,
                "UPDATE account_entitlements
                SET revoked_at = COALESCE(revoked_at, now())
                WHERE account_id = {account_uuid}
                  AND feature_key = {feature_key}
                  AND source_type = {source_s}
                  AND source_id IS NOT DISTINCT FROM {source_id}"
            )
            .statement()
            .await?;
            Ok(res.rows_affected())
        })
        .await?;

        Ok(count)
    }

    /// Load the `Billing/Overview` Inertia page props for `account_id`.
    ///
    /// # Errors
    ///
    /// Returns [`BillingServiceError::Database`] on SQL or decode failure.
    pub async fn get_overview(
        &self,
        account_id: AccountId,
    ) -> Result<BillingOverviewPageProps, BillingServiceError> {
        let plans = self.list_active_plans().await?;
        let account_uuid = account_id.as_uuid();
        let now = jiff::Timestamp::now();

        let (subscriptions, payments, entitlements) = with_tenant_tx(account_id, async move |tx| {
            let sub_rows = db::query!(
                tx,
                "SELECT id, account_id, provider, environment, provider_subscription_id,
                        plan_key, provider_price_id, status, payment_method_kind, interval,
                        amount_minor, currency, trial_ends_at, current_period_start,
                        current_period_end, cancel_at_period_end, canceled_at, updated_at
                FROM billing_subscriptions
                WHERE account_id = {account_uuid}
                ORDER BY created_at DESC"
            )
            .select_as::<SubscriptionRow>()
            .await?;

            let pay_rows = db::query!(
                tx,
                "SELECT id, account_id, billing_subscription_id, refund_of_payment_id,
                        provider, environment, provider_payment_id, correlation_id,
                        kind, status, amount_minor, refunded_minor, currency,
                        paid_at, expires_at, created_at
                FROM billing_payments
                WHERE account_id = {account_uuid}
                ORDER BY created_at DESC"
            )
            .select_as::<PaymentRow>()
            .await?;

            let ent_rows = db::query!(
                tx,
                "SELECT id, account_id, feature_key, source_type, source_id,
                        granted_at, expires_at, revoked_at
                FROM account_entitlements
                WHERE account_id = {account_uuid}
                ORDER BY feature_key ASC, granted_at DESC"
            )
            .select_as::<EntitlementRow>()
            .await?;

            Ok((sub_rows, pay_rows, ent_rows))
        })
        .await?;

        let mut sub_dtos = Vec::with_capacity(subscriptions.len());
        for s in subscriptions {
            let provider = s
                .provider
                .parse::<BillingProviderId>()
                .map_err(BillingServiceError::Database)?;
            let environment = s
                .environment
                .parse::<BillingEnvironment>()
                .map_err(BillingServiceError::Database)?;
            let currency = CurrencyCode::new(s.currency.trim())
                .map_err(|e| BillingServiceError::Database(e.to_owned()))?;
            sub_dtos.push(SubscriptionDto {
                id: s.id.to_string(),
                account_id: AccountId::from_uuid(s.account_id),
                provider,
                environment,
                provider_subscription_id: s.provider_subscription_id,
                plan_key: s.plan_key,
                provider_price_id: s.provider_price_id,
                status: parse_subscription_status(&s.status)?.into(),
                payment_method_kind: parse_payment_method(&s.payment_method_kind)?.into(),
                interval: parse_billing_interval(&s.interval)?.into(),
                amount: Money::new(s.amount_minor, currency),
                trial_ends_at: s.trial_ends_at.map(IsoDateTime::from_timestamp),
                current_period_start: s.current_period_start.map(IsoDateTime::from_timestamp),
                current_period_end: s.current_period_end.map(IsoDateTime::from_timestamp),
                cancel_at_period_end: s.cancel_at_period_end,
                canceled_at: s.canceled_at.map(IsoDateTime::from_timestamp),
                updated_at: IsoDateTime::from_timestamp(s.updated_at),
            });
        }

        let mut pay_dtos = Vec::with_capacity(payments.len());
        for p in payments {
            let provider = p
                .provider
                .parse::<BillingProviderId>()
                .map_err(BillingServiceError::Database)?;
            let environment = p
                .environment
                .parse::<BillingEnvironment>()
                .map_err(BillingServiceError::Database)?;
            let currency = CurrencyCode::new(p.currency.trim())
                .map_err(|e| BillingServiceError::Database(e.to_owned()))?;
            pay_dtos.push(PaymentDto {
                id: p.id.to_string(),
                account_id: AccountId::from_uuid(p.account_id),
                billing_subscription_id: p.billing_subscription_id.map(|id| id.to_string()),
                refund_of_payment_id: p.refund_of_payment_id.map(|id| id.to_string()),
                provider,
                environment,
                provider_payment_id: p.provider_payment_id,
                correlation_id: p.correlation_id,
                kind: parse_payment_kind(&p.kind)?.into(),
                status: parse_payment_status(&p.status)?.into(),
                amount: Money::new(p.amount_minor, currency),
                refunded_amount: Money::new(p.refunded_minor, currency),
                paid_at: p.paid_at.map(IsoDateTime::from_timestamp),
                expires_at: p.expires_at.map(IsoDateTime::from_timestamp),
                created_at: IsoDateTime::from_timestamp(p.created_at),
            });
        }

        let mut ent_dtos = Vec::with_capacity(entitlements.len());
        for e in entitlements {
            let active = e.revoked_at.is_none()
                && e.granted_at <= now
                && e.expires_at.is_none_or(|exp| exp > now);
            ent_dtos.push(EntitlementDto {
                id: e.id.to_string(),
                account_id: AccountId::from_uuid(e.account_id),
                feature_key: e.feature_key,
                source_type: parse_entitlement_source(&e.source_type)?.into(),
                source_id: e.source_id.map(|id| id.to_string()),
                granted_at: IsoDateTime::from_timestamp(e.granted_at),
                expires_at: e.expires_at.map(IsoDateTime::from_timestamp),
                revoked_at: e.revoked_at.map(IsoDateTime::from_timestamp),
                active,
            });
        }

        let providers = self.providers.capability_dtos(self.config.merchant_country);

        Ok(BillingOverviewPageProps {
            plans,
            subscriptions: sub_dtos,
            payments: pay_dtos,
            entitlements: ent_dtos,
            providers,
            merchant_country: self.config.merchant_country,
            default_environment: self.config.default_environment,
        })
    }

    /// Load props for the unauthenticated `Public/Checkout` Inertia page.
    ///
    /// Includes only active plans that have at least one active one-time (or
    /// PWYW) price, and exposes only those one-time prices.
    ///
    /// # Errors
    ///
    /// Returns [`BillingServiceError::Database`] on SQL or decode failure.
    pub async fn get_public_checkout_page(
        &self,
        grant: Option<PublicLeadGrantDto>,
    ) -> Result<PublicCheckoutPageProps, BillingServiceError> {
        let active_plans = self.list_active_plans().await?;
        let mut plans = Vec::new();
        let mut default_currency: Option<CurrencyCode> = None;

        for plan in active_plans {
            let one_time_prices: Vec<PlanPriceDto> = plan
                .prices
                .into_iter()
                .filter(|price| {
                    price.active
                        && (price.interval == BillingIntervalDto::OneTime
                            || price.pricing_mode == PricingModeDto::PayWhatYouWant)
                })
                .collect();
            if one_time_prices.is_empty() {
                continue;
            }
            if default_currency.is_none() {
                default_currency = Some(one_time_prices[0].amount.currency);
            }
            plans.push(PublicCheckoutPlanDto {
                id: plan.id,
                plan_code: plan.plan_key,
                name: plan.name,
                description: plan.description,
                features: plan.features,
                prices: one_time_prices,
            });
        }

        let providers = self.providers.capability_dtos(self.config.merchant_country);
        let mut available_providers: Vec<BillingProviderId> = Vec::new();
        for cap in &providers {
            if !available_providers.contains(&cap.provider) {
                available_providers.push(cap.provider);
            }
        }

        Ok(PublicCheckoutPageProps {
            plans,
            default_currency: default_currency.unwrap_or(CurrencyCode::USD),
            available_providers,
            providers,
            grant,
        })
    }

    /// Create an anonymous (guest) one-time or PWYW checkout lead.
    ///
    /// For `$0` PWYW (or fixed free) prices, records a `'granted'` row storing
    /// only the SHA-256 hash of the opaque capability token and skips PSP calls.
    /// For paid checkouts, validates pricing bounds and provider policy, stores
    /// a `'pending'` lead row, invokes the PSP with `public_lead_id` metadata,
    /// and updates the row with `provider_checkout_id` (or `'failed'` on PSP error).
    ///
    /// # Errors
    ///
    /// Returns [`BillingServiceError`] on invalid input, catalog mismatch,
    /// pricing bound violations, missing provider/capability, PSP failure, or
    /// database failure.
    pub async fn create_public_checkout(
        &self,
        input: PublicCheckoutInput,
    ) -> Result<PublicCheckoutOutcome, BillingServiceError> {
        let email = input.email.trim().to_ascii_lowercase();
        if !is_valid_public_email(&email) {
            return Err(BillingServiceError::InvalidRequest(
                "invalid email address".to_owned(),
            ));
        }

        let name = input
            .name
            .map(|raw| raw.trim().to_owned())
            .filter(|trimmed| !trimmed.is_empty());
        if name.as_ref().is_some_and(|n| n.chars().count() > 120) {
            return Err(BillingServiceError::InvalidRequest(
                "name must be at most 120 characters".to_owned(),
            ));
        }

        if !(0..=MAX_SAFE_MINOR_UNITS).contains(&input.amount_minor) {
            return Err(BillingServiceError::InvalidRequest(format!(
                "checkout amount must be between 0 and {MAX_SAFE_MINOR_UNITS} minor units"
            )));
        }

        let requested_plan_code = input
            .plan_code
            .map(|raw| raw.trim().to_owned())
            .filter(|trimmed| !trimmed.is_empty());

        let catalog_opt = if let Some(price_id) = input.price_id {
            db::query!(
                "SELECT bpp.id AS price_id,
                        p.plan_key AS plan_key,
                        bpp.provider AS provider,
                        bpp.environment AS environment,
                        bpp.provider_price_id AS provider_price_id,
                        bpp.interval AS interval,
                        bpp.amount_minor AS amount_minor,
                        bpp.currency AS currency,
                        p.is_free AS is_free,
                        bpp.pricing_mode AS pricing_mode,
                        bpp.min_amount_minor AS min_amount_minor,
                        bpp.max_amount_minor AS max_amount_minor
                 FROM billing_plan_prices bpp
                 JOIN billing_plans p ON p.id = bpp.billing_plan_id
                 WHERE bpp.id = {price_id}
                   AND bpp.active = true
                   AND p.active = true
                   AND bpp.interval = 'one_time'
                 LIMIT 1"
            )
            .select_one_as::<PublicCatalogPriceRow>()
            .await?
        } else if let Some(ref plan_code) = requested_plan_code {
            let plan_code_q = plan_code.clone();
            let provider_filter = input.provider.map(|p| p.as_str().to_owned());
            let env_filter = input.environment.map(|e| e.as_str().to_owned());
            db::query!(
                "SELECT bpp.id AS price_id,
                        p.plan_key AS plan_key,
                        bpp.provider AS provider,
                        bpp.environment AS environment,
                        bpp.provider_price_id AS provider_price_id,
                        bpp.interval AS interval,
                        bpp.amount_minor AS amount_minor,
                        bpp.currency AS currency,
                        p.is_free AS is_free,
                        bpp.pricing_mode AS pricing_mode,
                        bpp.min_amount_minor AS min_amount_minor,
                        bpp.max_amount_minor AS max_amount_minor
                 FROM billing_plan_prices bpp
                 JOIN billing_plans p ON p.id = bpp.billing_plan_id
                 WHERE p.plan_key = {plan_code_q}
                   AND bpp.active = true
                   AND p.active = true
                   AND bpp.interval = 'one_time'
                   AND ({provider_filter}::text IS NULL OR bpp.provider = {provider_filter})
                   AND ({env_filter}::text IS NULL OR bpp.environment = {env_filter})
                 ORDER BY bpp.created_at DESC
                 LIMIT 1"
            )
            .select_one_as::<PublicCatalogPriceRow>()
            .await?
        } else {
            return Err(BillingServiceError::InvalidRequest(
                "either price_id or plan_code is required".to_owned(),
            ));
        };

        let Some(catalog) = catalog_opt else {
            return Err(BillingServiceError::InvalidRequest(
                "no active one-time catalog price matches public checkout".to_owned(),
            ));
        };

        if let Some(ref req_code) = requested_plan_code
            && req_code != &catalog.plan_key
        {
            return Err(BillingServiceError::InvalidRequest(format!(
                "checkout plan_code `{req_code}` does not match catalog price plan `{}`",
                catalog.plan_key
            )));
        }

        let catalog_provider = catalog
            .provider
            .parse::<BillingProviderId>()
            .map_err(BillingServiceError::Database)?;
        let catalog_env = catalog
            .environment
            .parse::<BillingEnvironment>()
            .map_err(BillingServiceError::Database)?;
        let _catalog_interval = parse_billing_interval(&catalog.interval)?;
        let currency = CurrencyCode::new(catalog.currency.trim())
            .map_err(|e| BillingServiceError::Database(e.to_owned()))?;
        let pricing_mode = parse_pricing_mode(&catalog.pricing_mode)?;

        if let Some(requested_provider) = input.provider
            && requested_provider != catalog_provider
        {
            return Err(BillingServiceError::InvalidRequest(format!(
                "checkout provider `{requested_provider}` does not match catalog price provider `{catalog_provider}`"
            )));
        }
        if let Some(requested_env) = input.environment
            && requested_env != catalog_env
        {
            return Err(BillingServiceError::InvalidRequest(format!(
                "checkout environment `{requested_env}` does not match catalog price environment `{catalog_env}`"
            )));
        }

        match pricing_mode {
            PricingMode::Fixed => {
                if input.amount_minor != catalog.amount_minor {
                    return Err(BillingServiceError::InvalidRequest(format!(
                        "checkout amount {} does not match catalog price amount {}",
                        input.amount_minor, catalog.amount_minor
                    )));
                }
                if input.amount_minor == 0 && !catalog.is_free {
                    return Err(BillingServiceError::InvalidRequest(
                        "checkout amount must be greater than zero for a paid plan".to_owned(),
                    ));
                }
            }
            PricingMode::PayWhatYouWant => {
                if input.amount_minor < catalog.min_amount_minor {
                    return Err(BillingServiceError::InvalidRequest(format!(
                        "checkout amount {} is below minimum allowed amount {}",
                        input.amount_minor, catalog.min_amount_minor
                    )));
                }
                if catalog
                    .max_amount_minor
                    .is_some_and(|max| input.amount_minor > max)
                {
                    return Err(BillingServiceError::InvalidRequest(format!(
                        "checkout amount {} exceeds maximum allowed amount {}",
                        input.amount_minor,
                        catalog.max_amount_minor.unwrap_or_default()
                    )));
                }
            }
        }

        let lead_id = Uuid::now_v7();
        let (raw_token, token_hash) = generate_public_lead_token()?;
        let ip_hash = input
            .ip_address
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|ip| self.cipher.hash_scoped("public_lead_ip", ip));
        let thanks_url = format!("/checkout/public/thanks/{raw_token}");
        let currency_s = currency.as_str().to_owned();
        let pricing_mode_s = pricing_mode_as_str(pricing_mode).to_owned();
        let meta_json = if pricing_mode == PricingMode::PayWhatYouWant {
            serde_json::json!({
                "pricing_mode": "pay_what_you_want",
                "suggested_amount_minor": catalog.amount_minor,
                "provider_price_id": catalog.provider_price_id,
            })
        } else {
            serde_json::json!({
                "provider_price_id": catalog.provider_price_id,
            })
        };

        let is_free_grant = (pricing_mode == PricingMode::PayWhatYouWant
            && input.amount_minor == 0
            && catalog.min_amount_minor == 0)
            || (pricing_mode == PricingMode::Fixed && input.amount_minor == 0 && catalog.is_free);

        if is_free_grant {
            let plan_code_ins = catalog.plan_key;
            let price_id_ins = catalog.price_id;
            let token_hash_ins = token_hash;
            let email_ins = email;
            let name_ins = name;
            let ip_hash_ins = ip_hash;
            let marketing_consent = input.marketing_consent;

            db::transaction(async move |tx| {
                set_public_lead_token_hash_tx(tx, &token_hash_ins).await?;
                db::query!(
                    tx,
                    "INSERT INTO billing_public_leads (
                        id, email, name, plan_code, price_id, currency, amount_minor,
                        pricing_mode, provider, environment, provider_checkout_id, status,
                        download_token_hash, marketing_consent, ip_hash, metadata_json
                    )
                    VALUES (
                        {lead_id}, {email_ins}, {name_ins}, {plan_code_ins}, {price_id_ins},
                        {currency_s}, 0, {pricing_mode_s}, NULL, NULL, NULL, 'granted',
                        {token_hash_ins}, {marketing_consent}, {ip_hash_ins}, {meta_json}
                    )"
                )
                .statement()
                .await?;
                Ok(())
            })
            .await?;

            return Ok(PublicCheckoutOutcome {
                lead_id,
                status: "granted".to_owned(),
                thanks_url,
                checkout_url: None,
                qr_code: None,
                provider: None,
            });
        }

        // Paid public checkout (> $0).
        if pricing_mode == PricingMode::PayWhatYouWant {
            let min_psp_floor = if currency == CurrencyCode::BRL {
                100
            } else {
                50
            };
            if input.amount_minor < min_psp_floor {
                return Err(BillingServiceError::InvalidRequest(format!(
                    "checkout amount {} {} is below minimum payable floor of {min_psp_floor} minor units",
                    input.amount_minor,
                    currency.as_str()
                )));
            }
        }

        let origin = input.app_origin.trim().trim_end_matches('/');
        if !origin.starts_with("http://") && !origin.starts_with("https://") {
            return Err(BillingServiceError::InvalidRequest(
                "invalid app_origin URL".to_owned(),
            ));
        }

        let payment_method = input.payment_method.unwrap_or(match catalog_provider {
            BillingProviderId::AbacatePay | BillingProviderId::Woovi => {
                PaymentMethodKind::PixManual
            }
            BillingProviderId::Stripe | BillingProviderId::Polar => PaymentMethodKind::Card,
        });

        let mut payer = input.payer.unwrap_or_default();
        payer.email.clone_from(&email);
        if payer.name.as_deref().is_none_or(|s| s.trim().is_empty()) {
            payer.name.clone_from(&name);
        }

        let mut metadata = std::collections::BTreeMap::new();
        metadata.insert("public_lead_id".to_owned(), lead_id.to_string());
        if pricing_mode == PricingMode::PayWhatYouWant {
            metadata.insert("pricing_mode".to_owned(), "pay_what_you_want".to_owned());
            metadata.insert(
                "suggested_amount_minor".to_owned(),
                catalog.amount_minor.to_string(),
            );
        }

        let checkout_req = CreateCheckoutRequest {
            account_id: AccountId::from_uuid(lead_id),
            plan_key: catalog.plan_key.clone(),
            provider_price_id: catalog.provider_price_id.clone(),
            interval: BillingInterval::OneTime,
            amount: Money::new(input.amount_minor, currency),
            payment_method,
            trial_days: None,
            success_url: format!("{origin}{thanks_url}"),
            cancel_url: format!("{origin}/checkout/public"),
            payer: Some(payer),
            correlation_id: Some(format!("public_lead:{lead_id}")),
            metadata,
        };

        let provider =
            self.validate_provider_and_policy(catalog_provider, catalog_env, &checkout_req)?;

        let provider_s = catalog_provider.as_str().to_owned();
        let env_s = catalog_env.as_str().to_owned();
        let plan_code_ins = catalog.plan_key;
        let price_id_ins = catalog.price_id;
        let amount_minor = input.amount_minor;
        let marketing_consent = input.marketing_consent;
        let token_hash_ins = token_hash.clone();
        let email_ins = email;
        let name_ins = name;
        let ip_hash_ins = ip_hash;
        let currency_ins = currency_s;
        let pricing_mode_ins = pricing_mode_s;

        db::transaction(async move |tx| {
            set_public_lead_token_hash_tx(tx, &token_hash_ins).await?;
            db::query!(
                tx,
                "INSERT INTO billing_public_leads (
                    id, email, name, plan_code, price_id, currency, amount_minor,
                    pricing_mode, provider, environment, provider_checkout_id, status,
                    download_token_hash, marketing_consent, ip_hash, metadata_json
                )
                VALUES (
                    {lead_id}, {email_ins}, {name_ins}, {plan_code_ins}, {price_id_ins},
                    {currency_ins}, {amount_minor}, {pricing_mode_ins}, {provider_s}, {env_s}, NULL, 'pending',
                    {token_hash_ins}, {marketing_consent}, {ip_hash_ins}, {meta_json}
                )"
            )
            .statement()
            .await?;
            Ok(())
        })
        .await?;

        match provider.create_checkout(checkout_req).await {
            Ok(session) => {
                let checkout_id = session.external_id.clone();
                let token_hash_upd = token_hash;
                db::transaction(async move |tx| {
                    set_public_lead_token_hash_tx(tx, &token_hash_upd).await?;
                    db::query!(
                        tx,
                        "UPDATE billing_public_leads
                         SET provider_checkout_id = {checkout_id},
                             updated_at = now()
                         WHERE id = {lead_id}"
                    )
                    .statement()
                    .await?;
                    Ok(())
                })
                .await?;

                Ok(PublicCheckoutOutcome {
                    lead_id,
                    status: "pending".to_owned(),
                    thanks_url,
                    checkout_url: Some(session.url),
                    qr_code: session.qr_code,
                    provider: Some(catalog_provider),
                })
            }
            Err(err) => {
                let token_hash_upd = token_hash;
                let _ = db::transaction(async move |tx| {
                    set_public_lead_token_hash_tx(tx, &token_hash_upd).await?;
                    db::query!(
                        tx,
                        "UPDATE billing_public_leads
                         SET status = 'failed',
                             updated_at = now()
                         WHERE id = {lead_id}
                           AND status = 'pending'"
                    )
                    .statement()
                    .await?;
                    Ok(())
                })
                .await;
                Err(err.into())
            }
        }
    }

    /// Look up a sanitized public lead grant by its opaque raw capability token.
    ///
    /// Scopes the PostgreSQL transaction to `app.public_lead_token_hash` so RLS
    /// returns only the matching row and never exposes `download_token_hash` or
    /// `ip_hash`.
    ///
    /// # Errors
    ///
    /// Returns [`BillingServiceError::Database`] on SQL or decode failure.
    pub async fn get_public_lead_by_token(
        &self,
        raw_token: &str,
    ) -> Result<Option<PublicLeadGrantDto>, BillingServiceError> {
        let token = raw_token.trim();
        if token.is_empty() || token.len() > 256 {
            return Ok(None);
        }
        let token_hash = hash_public_lead_token(token);

        let row_opt = db::transaction(async move |tx| {
            set_public_lead_token_hash_tx(tx, &token_hash).await?;
            db::query!(
                tx,
                "SELECT id, email, name, plan_code, currency, amount_minor,
                        pricing_mode, provider, status, marketing_consent, created_at
                 FROM billing_public_leads
                 WHERE download_token_hash = {token_hash}
                 LIMIT 1"
            )
            .select_one_as::<PublicLeadRow>()
            .await
        })
        .await?;

        let Some(row) = row_opt else {
            return Ok(None);
        };
        let pricing_mode = parse_pricing_mode(&row.pricing_mode)?;
        let provider = row
            .provider
            .map(|raw| raw.parse::<BillingProviderId>())
            .transpose()
            .map_err(BillingServiceError::Database)?;

        Ok(Some(PublicLeadGrantDto {
            lead_id: row.id.to_string(),
            email: row.email,
            name: row.name,
            plan_code: row.plan_code,
            currency: row.currency,
            amount_minor: row.amount_minor,
            pricing_mode: pricing_mode.into(),
            provider,
            status: row.status,
            marketing_consent: row.marketing_consent,
            created_at: IsoDateTime::from_timestamp(row.created_at),
        }))
    }
}

#[cfg(feature = "postgres")]
fn is_definitive_refund_error(error: &BillingError) -> bool {
    match error {
        BillingError::InvalidRequest(_)
        | BillingError::NotFound(_)
        | BillingError::UnsupportedCapability(_) => true,
        BillingError::Provider {
            status: Some(status),
            ..
        } => (400..=499).contains(status) && *status != 408,
        BillingError::Provider { status: None, .. }
        | BillingError::RateLimited
        | BillingError::Webhook(_) => false,
    }
}

#[cfg(feature = "postgres")]
fn is_matching_zero_pwyw_payment(
    existing: &ExistingZeroPaymentRow,
    plan_key: &str,
    currency: &str,
) -> bool {
    existing.status == "succeeded"
        && existing.amount_minor == 0
        && existing.provider_payment_id.starts_with("pwyw_zero:")
        && existing.plan_key.as_deref() == Some(plan_key)
        && existing.currency.trim() == currency
}

#[cfg(feature = "postgres")]
async fn grant_pwyw_zero_entitlements(
    tx: &mut db::Transaction<'_>,
    account_uuid: Uuid,
    payment_row_id: Uuid,
    plan_key: &str,
    currency: &str,
) -> laravel::Result<()> {
    let feature_keys = load_plan_features(tx, Some(plan_key)).await?;
    for feature_key in feature_keys {
        let ent_id = Uuid::now_v7();
        let meta = serde_json::json!({
            "plan_key": plan_key,
            "pricing_mode": "pay_what_you_want",
            "amount_minor": 0,
            "currency": currency,
        });
        db::query!(
            tx,
            "INSERT INTO account_entitlements (
                id, account_id, feature_key, source_type, source_id,
                granted_at, expires_at, revoked_at, metadata
            )
            VALUES (
                {ent_id}, {account_uuid}, {feature_key}, 'one_time_payment', {payment_row_id},
                now(), NULL, NULL, {meta}
            )
            ON CONFLICT (account_id, feature_key, source_type, source_id) DO NOTHING"
        )
        .statement()
        .await?;
    }
    Ok(())
}

#[cfg(feature = "postgres")]
async fn load_plan_features(
    tx: &mut db::Transaction<'_>,
    plan_key: Option<&str>,
) -> laravel::Result<Vec<String>> {
    let Some(plan_key) = plan_key else {
        return Ok(Vec::new());
    };
    let key = plan_key.to_owned();
    let json = db::query!(
        tx,
        "SELECT features FROM billing_plans WHERE plan_key = {key} LIMIT 1"
    )
    .scalar::<serde_json::Value>()
    .await?;
    Ok(json
        .and_then(|v| serde_json::from_value::<Vec<String>>(v).ok())
        .unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ts(s: &str) -> IsoDateTime {
        IsoDateTime::parse_rfc3339(s).unwrap()
    }

    #[test]
    fn classify_webhook_event_routes_pix_automatic_to_subscription() {
        for event in [
            "PIX_AUTOMATIC_APPROVED",
            "PIX_AUTOMATIC_REJECTED",
            "PIX_AUTOMATIC_COBR_TRY_REJECTED",
            "PIX_AUTOMATIC_COBR_REJECTED",
            "pix_automatic_approved",
        ] {
            assert_eq!(
                classify_webhook_event(event),
                WebhookRoute::Subscription,
                "{event}"
            );
        }
        for event in [
            "subscription.created",
            "customer.subscription.updated",
            "SUBSCRIPTION_CANCELED",
        ] {
            assert_eq!(
                classify_webhook_event(event),
                WebhookRoute::Subscription,
                "{event}"
            );
        }
        for event in [
            "checkout.paid",
            "payment.succeeded",
            "charge.refunded",
            "invoice.paid",
            "order.created",
        ] {
            assert_eq!(
                classify_webhook_event(event),
                WebhookRoute::Payment,
                "{event}"
            );
        }
        for event in ["customer.created", "", "ping"] {
            assert_eq!(
                classify_webhook_event(event),
                WebhookRoute::Ignored,
                "{event}"
            );
        }
    }

    #[test]
    fn terminal_subscriptions_never_resurrect() {
        let t1 = ts("2026-12-19T12:00:00Z");
        let t2 = ts("2026-12-19T13:00:00Z");
        assert!(!should_apply_subscription_update(
            SubscriptionStatus::Canceled,
            Some(t1),
            SubscriptionStatus::Active,
            Some(t2),
        ));
        assert!(!should_apply_subscription_update(
            SubscriptionStatus::Expired,
            Some(t1),
            SubscriptionStatus::Trialing,
            Some(t2),
        ));
        assert!(!should_apply_subscription_update(
            SubscriptionStatus::Canceled,
            None,
            SubscriptionStatus::Active,
            Some(t2),
        ));
        assert!(should_apply_subscription_update(
            SubscriptionStatus::Canceled,
            Some(t1),
            SubscriptionStatus::Expired,
            Some(t2),
        ));
    }

    #[test]
    fn subscription_update_respects_provider_updated_at() {
        let t1 = ts("2026-12-19T12:00:00Z");
        let t2 = ts("2026-12-19T13:00:00Z");
        assert!(should_apply_subscription_update(
            SubscriptionStatus::Incomplete,
            Some(t1),
            SubscriptionStatus::Active,
            Some(t2),
        ));
        assert!(!should_apply_subscription_update(
            SubscriptionStatus::Active,
            Some(t2),
            SubscriptionStatus::Incomplete,
            Some(t1),
        ));
        assert!(!should_apply_subscription_update(
            SubscriptionStatus::Active,
            Some(t1),
            SubscriptionStatus::PastDue,
            None,
        ));
        assert!(should_apply_subscription_update(
            SubscriptionStatus::Active,
            None,
            SubscriptionStatus::PastDue,
            Some(t1),
        ));
        assert!(!should_apply_subscription_update(
            SubscriptionStatus::Active,
            None,
            SubscriptionStatus::AwaitingMandate,
            None,
        ));
    }

    #[test]
    fn payment_update_never_regresses_succeeded_refunded_or_disputed() {
        let t1 = ts("2026-12-19T12:00:00Z");
        let t2 = ts("2026-12-19T13:00:00Z");

        assert!(!should_apply_payment_update(
            PaymentStatus::Succeeded,
            Some(t1),
            PaymentStatus::Pending,
            Some(t2),
        ));
        assert!(!should_apply_payment_update(
            PaymentStatus::Succeeded,
            Some(t1),
            PaymentStatus::Processing,
            Some(t2),
        ));
        assert!(!should_apply_payment_update(
            PaymentStatus::Succeeded,
            Some(t1),
            PaymentStatus::Failed,
            Some(t2),
        ));
        assert!(should_apply_payment_update(
            PaymentStatus::Succeeded,
            Some(t1),
            PaymentStatus::PartiallyRefunded,
            Some(t2),
        ));
        assert!(should_apply_payment_update(
            PaymentStatus::PartiallyRefunded,
            Some(t1),
            PaymentStatus::Refunded,
            Some(t2),
        ));
        assert!(!should_apply_payment_update(
            PaymentStatus::Refunded,
            Some(t1),
            PaymentStatus::Succeeded,
            Some(t2),
        ));
        assert!(!should_apply_payment_update(
            PaymentStatus::Refunded,
            Some(t1),
            PaymentStatus::PartiallyRefunded,
            Some(t2),
        ));
        assert!(should_apply_payment_update(
            PaymentStatus::Refunded,
            Some(t1),
            PaymentStatus::Disputed,
            Some(t2),
        ));
        assert!(!should_apply_payment_update(
            PaymentStatus::Disputed,
            Some(t1),
            PaymentStatus::Refunded,
            Some(t2),
        ));
        assert!(!should_apply_payment_update(
            PaymentStatus::Pending,
            Some(t2),
            PaymentStatus::Succeeded,
            Some(t1),
        ));
        assert!(should_apply_payment_update(
            PaymentStatus::Pending,
            Some(t1),
            PaymentStatus::Succeeded,
            Some(t2),
        ));
    }

    #[test]
    fn merged_refunded_minor_is_monotonic_and_bounded() {
        assert_eq!(merged_refunded_minor(500, 300, 1000), 500);
        assert_eq!(merged_refunded_minor(500, 800, 1000), 800);
        assert_eq!(merged_refunded_minor(500, 1500, 1000), 1000);
        assert_eq!(merged_refunded_minor(-10, -5, 1000), 0);
    }

    #[test]
    fn entitlement_rules_handle_grace_period_and_one_time_status() {
        let end = ts("2026-12-20T00:00:00Z");
        let within_grace: jiff::Timestamp = "2026-12-25T00:00:00Z".parse().unwrap();
        let after_grace: jiff::Timestamp = "2026-12-27T00:00:01Z".parse().unwrap();
        let grace = 7 * 86_400;

        assert!(subscription_grants_entitlement(
            SubscriptionStatus::Active,
            Some(end),
            None,
            grace,
            after_grace,
        ));
        assert!(subscription_grants_entitlement(
            SubscriptionStatus::Trialing,
            None,
            Some(end),
            grace,
            after_grace,
        ));
        assert!(subscription_grants_entitlement(
            SubscriptionStatus::PastDue,
            Some(end),
            None,
            grace,
            within_grace,
        ));
        assert!(!subscription_grants_entitlement(
            SubscriptionStatus::PastDue,
            Some(end),
            None,
            grace,
            after_grace,
        ));
        assert!(!subscription_grants_entitlement(
            SubscriptionStatus::Canceled,
            Some(end),
            None,
            grace,
            within_grace,
        ));
        assert!(!subscription_grants_entitlement(
            SubscriptionStatus::Incomplete,
            Some(end),
            None,
            grace,
            within_grace,
        ));
        assert!(!subscription_grants_entitlement(
            SubscriptionStatus::AwaitingMandate,
            Some(end),
            None,
            grace,
            within_grace,
        ));

        assert!(one_time_payment_grants_entitlement(
            PaymentStatus::Succeeded
        ));
        assert!(!one_time_payment_grants_entitlement(
            PaymentStatus::Processing
        ));
        assert!(!one_time_payment_grants_entitlement(
            PaymentStatus::Refunded
        ));
        assert!(!one_time_payment_grants_entitlement(
            PaymentStatus::Disputed
        ));
    }

    #[test]
    fn hash_public_lead_token_is_lowercase_sha256_hex() {
        let hash = hash_public_lead_token("tok_example_123");
        assert_eq!(hash.len(), 64);
        assert!(hash.chars().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()));
        assert_eq!(hash, hash_public_lead_token("tok_example_123"));
        assert_ne!(hash, hash_public_lead_token("tok_example_124"));
    }

    #[test]
    fn is_valid_public_email_accepts_valid_and_rejects_malformed() {
        assert!(is_valid_public_email("ada@example.test"));
        assert!(is_valid_public_email("  Ada.Lovelace+tag@Sub.Example.TEST "));
        for bad in [
            "",
            "   ",
            "missing-at.example.test",
            "two@@example.test",
            ".leading@example.test",
            "trailing.@example.test",
            "double..dot@example.test",
            "user@localhost",
            "user@.example.test",
            "user@example.test.",
            "user@bad..example.test",
            "has space@example.test",
            "has\nctrl@example.test",
        ] {
            assert!(!is_valid_public_email(bad), "expected invalid: {bad:?}");
        }
        let too_long = format!("{}@example.test", "a".repeat(250));
        assert!(!is_valid_public_email(&too_long));
    }

    #[test]
    fn extract_public_lead_id_supports_all_provider_payload_shapes() {
        let id = uuid::Uuid::nil();
        assert_eq!(
            extract_public_lead_id(&serde_json::json!({ "metadata": { "public_lead_id": id.to_string() } })),
            Some(id)
        );
        assert_eq!(
            extract_public_lead_id(&serde_json::json!({
                "data": { "object": { "metadata": { "public_lead_id": id.to_string() } } }
            })),
            Some(id)
        );
        assert_eq!(
            extract_public_lead_id(&serde_json::json!({
                "data": { "metadata": { "public_lead_id": id.to_string() } }
            })),
            Some(id)
        );
        assert_eq!(
            extract_public_lead_id(&serde_json::json!({
                "charge": {
                    "additionalInfo": [
                        { "key": "other", "value": "x" },
                        { "key": "public_lead_id", "value": id.to_string() }
                    ]
                }
            })),
            Some(id)
        );
        assert_eq!(
            extract_public_lead_id(&serde_json::json!({ "metadata": { "public_lead_id": "not-a-uuid" } })),
            None
        );
        assert_eq!(extract_public_lead_id(&serde_json::json!({})), None);
    }
}
