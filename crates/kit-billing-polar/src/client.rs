//! Polar HTTP client and `BillingProvider` implementation.

use std::fmt;

use async_trait::async_trait;
use kit_core::billing::{
    BillingEnvironment, BillingError, BillingInterval, BillingProvider, BillingProviderId,
    BillingWebhookEvent, CancelSubscriptionRequest, CanonicalPayment, CanonicalRefund,
    CanonicalSubscription, CheckoutSession, CreateCheckoutRequest, CurrencyCode, Money,
    PaymentKind, PaymentMethodKind, PaymentStatus, PortalRequest, PortalSession,
    ProviderCapabilities, RefundRequest, SubscriptionStatus, TaxIdPolicy, WebhookError,
};
use kit_core::i18n::IsoDateTime;
use kit_core::tenancy::AccountId;
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
use reqwest::Method;
use serde_json::Value;
use uuid::Uuid;

use crate::config::PolarConfig;
use crate::webhook::verify_polar_webhook_at;

/// The largest integer safely representable by JavaScript `number`
/// (`Number.MAX_SAFE_INTEGER`); provider payloads outside this bound are
/// rejected instead of losing precision at the frontend boundary.
pub const MAX_SAFE_MINOR_UNITS: i64 = 9_007_199_254_740_991;

/// The unreserved characters allowed verbatim in a URL path segment.
const PATH_SEGMENT_ENCODE_SET: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'.')
    .remove(b'_')
    .remove(b'~');

/// A thin, typed Polar.sh billing adapter implementing
/// [`BillingProvider`](kit_core::billing::BillingProvider).
///
/// `Debug` redacts the access token and webhook signing secret.
pub struct PolarBillingProvider {
    config: PolarConfig,
    http: reqwest::Client,
}

impl PolarBillingProvider {
    /// Validate `config` and build the adapter.
    ///
    /// No network request is made until a billing operation is called.
    ///
    /// # Errors
    ///
    /// Returns [`BillingError::InvalidRequest`] when the configuration is
    /// invalid, or [`BillingError::Provider`] when the HTTP client cannot be
    /// constructed.
    pub fn new(config: PolarConfig) -> Result<Self, BillingError> {
        config.validate()?;
        let http = reqwest::Client::builder()
            .timeout(config.timeout)
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|error| BillingError::Provider {
                status: None,
                message: redact_secrets(
                    &config,
                    &format!("failed to build the Polar HTTP client: {error}"),
                ),
            })?;
        Ok(Self { config, http })
    }

    /// The validated adapter configuration.
    #[must_use]
    pub const fn config(&self) -> &PolarConfig {
        &self.config
    }

    fn redact(&self, message: &str) -> String {
        redact_secrets(&self.config, message)
    }

    fn malformed(&self, detail: impl AsRef<str>) -> BillingError {
        BillingError::Provider {
            status: Some(200),
            message: self.redact(&format!("malformed Polar response: {}", detail.as_ref())),
        }
    }

    fn error_message(&self, raw_text: &str, parsed: Option<&Value>, status_code: u16) -> String {
        let from_json = parsed.and_then(|value| {
            if let Some(detail) = value.get("detail") {
                match detail {
                    Value::String(text) if !text.trim().is_empty() => {
                        return Some(text.trim().to_owned());
                    }
                    Value::Array(items) => {
                        let joined = items
                            .iter()
                            .filter_map(|item| item.get("msg").and_then(Value::as_str))
                            .map(str::trim)
                            .filter(|message| !message.is_empty())
                            .collect::<Vec<_>>()
                            .join("; ");
                        if !joined.is_empty() {
                            return Some(joined);
                        }
                    }
                    _ => {}
                }
            }
            for pointer in ["/error/message", "/message"] {
                if let Some(message) = value
                    .pointer(pointer)
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|message| !message.is_empty())
                {
                    return Some(message.to_owned());
                }
            }
            value
                .get("error")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|message| !message.is_empty())
                .map(str::to_owned)
        });
        match from_json {
            Some(message) => self.redact(&message),
            None => {
                let redacted_raw = self.redact(raw_text);
                let trimmed = redacted_raw.trim();
                if trimmed.is_empty() {
                    format!("Polar API request failed with status {status_code}")
                } else {
                    trimmed.chars().take(512).collect()
                }
            }
        }
    }

    async fn send_json(
        &self,
        method: Method,
        path: &str,
        body: Option<&Value>,
        idempotency_key: Option<&str>,
    ) -> Result<(u16, Value), BillingError> {
        let url = format!(
            "{}{}",
            self.config.api_base_url.trim().trim_end_matches('/'),
            path
        );
        let mut request = self
            .http
            .request(method, url)
            .header(
                reqwest::header::AUTHORIZATION,
                format!("Bearer {}", self.config.access_token),
            )
            .header(reqwest::header::ACCEPT, "application/json");
        if let Some(key) = idempotency_key {
            request = request.header("Idempotency-Key", key);
        }
        if let Some(body) = body {
            request = request.json(body);
        }
        let response = request
            .send()
            .await
            .map_err(|error| BillingError::Provider {
                status: None,
                message: self.redact(&format!("Polar request failed: {error}")),
            })?;
        let status = response.status();
        let status_code = status.as_u16();
        let text = response
            .text()
            .await
            .map_err(|error| BillingError::Provider {
                status: Some(status_code),
                message: self.redact(&format!("failed to read the Polar response: {error}")),
            })?;
        let parsed = serde_json::from_str::<Value>(&text);
        if status.is_success() {
            parsed
                .map(|value| (status_code, value))
                .map_err(|error| BillingError::Provider {
                    status: Some(status_code),
                    message: self.redact(&format!("Polar returned invalid JSON: {error}")),
                })
        } else {
            let message = self.error_message(&text, parsed.as_ref().ok(), status_code);
            match status_code {
                400 | 422 => Err(BillingError::InvalidRequest(message)),
                404 => Err(BillingError::NotFound(message)),
                429 => Err(BillingError::RateLimited),
                _ => Err(BillingError::Provider {
                    status: Some(status_code),
                    message,
                }),
            }
        }
    }

    fn require_str<'a>(&self, value: &'a Value, key: &str) -> Result<&'a str, BillingError> {
        match value.get(key) {
            Some(Value::String(text)) if !text.trim().is_empty() => Ok(text.as_str()),
            Some(Value::String(_)) => {
                Err(self.malformed(format!("field `{key}` must not be empty")))
            }
            Some(_) => Err(self.malformed(format!("field `{key}` must be a string"))),
            None => Err(self.malformed(format!("missing required field `{key}`"))),
        }
    }

    fn opt_string(&self, value: &Value, key: &str) -> Result<Option<String>, BillingError> {
        match value.get(key) {
            None | Some(Value::Null) => Ok(None),
            Some(Value::String(text)) => Ok(Some(text.clone())),
            Some(_) => Err(self.malformed(format!("field `{key}` must be a string"))),
        }
    }

    fn opt_i64(&self, value: &Value, key: &str) -> Result<Option<i64>, BillingError> {
        match value.get(key) {
            None | Some(Value::Null) => Ok(None),
            Some(Value::Number(number)) => number
                .as_i64()
                .map(Some)
                .ok_or_else(|| self.malformed(format!("field `{key}` must be an integer"))),
            Some(_) => Err(self.malformed(format!("field `{key}` must be an integer"))),
        }
    }

    fn require_i64(&self, value: &Value, key: &str) -> Result<i64, BillingError> {
        self.opt_i64(value, key)?
            .ok_or_else(|| self.malformed(format!("missing required integer field `{key}`")))
    }

    fn parse_provider_currency(&self, raw: &str) -> Result<CurrencyCode, BillingError> {
        let trimmed = raw.trim();
        if trimmed.len() != 3 || !trimmed.bytes().all(|byte| byte.is_ascii_alphabetic()) {
            return Err(self.malformed(format!(
                "invalid ISO-4217 currency `{raw}`: expected 3 ASCII letters"
            )));
        }
        let upper = trimmed.to_ascii_uppercase();
        CurrencyCode::new(&upper)
            .map_err(|error| self.malformed(format!("invalid ISO-4217 currency `{raw}`: {error}")))
    }

    fn response_money(
        &self,
        minor_units: i64,
        currency: CurrencyCode,
    ) -> Result<Money, BillingError> {
        if !(0..=MAX_SAFE_MINOR_UNITS).contains(&minor_units) {
            return Err(self.malformed(format!(
                "amount {minor_units} is outside the JavaScript-safe non-negative integer range"
            )));
        }
        Ok(Money::new(minor_units, currency))
    }

    /// Validate an integer amount field, preferring `total_amount` for orders
    /// and `amount` for checkouts.
    fn payment_amount_minor(&self, value: &Value, prefer_total: bool) -> Result<i64, BillingError> {
        let keys: [&str; 2] = if prefer_total {
            ["total_amount", "amount"]
        } else {
            ["amount", "total_amount"]
        };
        for key in keys {
            match value.get(key) {
                None | Some(Value::Null) => continue,
                Some(Value::Number(number)) => {
                    return number.as_i64().ok_or_else(|| {
                        self.malformed(format!("field `{key}` must be an integer"))
                    });
                }
                Some(_) => return Err(self.malformed(format!("field `{key}` must be an integer"))),
            }
        }
        Err(self.malformed("missing required integer field `total_amount`"))
    }

    fn parse_optional_timestamp(
        &self,
        value: &Value,
        key: &str,
    ) -> Result<Option<IsoDateTime>, BillingError> {
        match value.get(key) {
            None | Some(Value::Null) => Ok(None),
            Some(Value::String(text)) => {
                let trimmed = text.trim();
                if trimmed.is_empty() {
                    return Err(self.malformed(format!("field `{key}` must not be empty")));
                }
                IsoDateTime::parse_rfc3339(trimmed).map(Some).map_err(|error| {
                    self.malformed(format!(
                        "field `{key}` is not a valid RFC 3339 timestamp: {error}"
                    ))
                })
            }
            Some(_) => Err(self.malformed(format!(
                "field `{key}` must be an RFC 3339 timestamp string"
            ))),
        }
    }

    fn provider_updated_at(&self, value: &Value) -> Result<Option<IsoDateTime>, BillingError> {
        for key in ["modified_at", "updated_at", "created_at"] {
            if let Some(timestamp) = self.parse_optional_timestamp(value, key)? {
                return Ok(Some(timestamp));
            }
        }
        Ok(None)
    }

    fn extract_account_id(&self, value: &Value) -> Option<AccountId> {
        if let Some(raw) = value
            .get("metadata")
            .and_then(Value::as_object)
            .and_then(|map| map.get("account_id"))
            .and_then(Value::as_str)
            && let Ok(account_id) = AccountId::parse(raw.trim())
        {
            return Some(account_id);
        }
        if let Some(raw) = value
            .pointer("/customer/external_id")
            .and_then(Value::as_str)
            && let Ok(account_id) = AccountId::parse(raw.trim())
        {
            return Some(account_id);
        }
        if let Some(raw) = value
            .get("external_customer_id")
            .and_then(Value::as_str)
            && let Ok(account_id) = AccountId::parse(raw.trim())
        {
            return Some(account_id);
        }
        None
    }

    fn extract_correlation_id(&self, value: &Value) -> Result<Option<String>, BillingError> {
        if let Some(raw) = self.opt_string(value, "correlation_id")? {
            let trimmed = raw.trim();
            if !trimmed.is_empty() {
                return Ok(Some(trimmed.to_owned()));
            }
        }
        Ok(metadata_string(value, "correlation_id"))
    }

    fn extract_provider_price_id(&self, value: &Value) -> Result<Option<String>, BillingError> {
        if let Some(raw) = self
            .opt_string(value, "product_price_id")?
            .map(|text| text.trim().to_owned())
            .filter(|text| !text.is_empty())
        {
            return Ok(Some(raw));
        }
        for pointer in ["/product_price/id", "/product/prices/0/id", "/price/id"] {
            if let Some(raw) = value
                .pointer(pointer)
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|text| !text.is_empty())
            {
                return Ok(Some(raw.to_owned()));
            }
        }
        Ok(metadata_string(value, "product_price_id"))
    }

    fn parse_checkout_session(&self, value: &Value) -> Result<CheckoutSession, BillingError> {
        let external_id = self.require_str(value, "id")?.to_owned();
        let url = self.require_str(value, "url")?.to_owned();
        let client_secret = self.opt_string(value, "client_secret")?;
        let qr_code = self.opt_string(value, "qr_code")?;
        let currency = self.parse_provider_currency(self.require_str(value, "currency")?)?;
        let amount_minor = self.payment_amount_minor(value, false)?;
        let amount = self.response_money(amount_minor, currency)?;
        let expires_at = self.parse_optional_timestamp(value, "expires_at")?;
        let raw_status = self.opt_string(value, "status")?;
        Ok(CheckoutSession {
            provider: BillingProviderId::Polar,
            environment: self.config.environment,
            external_id,
            url,
            client_secret,
            qr_code,
            amount,
            expires_at,
            raw_status,
        })
    }

    fn parse_subscription(&self, value: &Value) -> Result<CanonicalSubscription, BillingError> {
        let provider_subscription_id = self.require_str(value, "id")?.to_owned();
        let raw_status = self.require_str(value, "status")?.to_owned();
        let status = match raw_status.as_str() {
            "incomplete" => SubscriptionStatus::Incomplete,
            "incomplete_expired" => SubscriptionStatus::Expired,
            "trialing" => SubscriptionStatus::Trialing,
            "active" => SubscriptionStatus::Active,
            "past_due" | "unpaid" => SubscriptionStatus::PastDue,
            "canceled" | "revoked" => SubscriptionStatus::Canceled,
            other => {
                return Err(self.malformed(format!("unknown Polar subscription status `{other}`")));
            }
        };

        let currency = self.parse_provider_currency(self.require_str(value, "currency")?)?;
        let amount = self.response_money(self.require_i64(value, "amount")?, currency)?;

        let interval_raw = match self.opt_string(value, "recurring_interval")? {
            Some(interval) => interval,
            None => self
                .opt_string(value, "interval")?
                .ok_or_else(|| self.malformed("missing required field `recurring_interval`"))?,
        };
        let interval_count = match self.opt_i64(value, "recurring_interval_count")? {
            Some(count) => count,
            None => self.opt_i64(value, "interval_count")?.unwrap_or(1),
        };
        if interval_count <= 0 {
            return Err(self.malformed(format!(
                "recurring_interval_count {interval_count} must be positive"
            )));
        }
        // Only exact canonical weekly cadences map to `Weekly`; reject
        // arbitrary counts rather than silently misclassifying the interval.
        let interval = match interval_raw.as_str() {
            "day" if interval_count == 7 => BillingInterval::Weekly,
            "week" if interval_count == 1 => BillingInterval::Weekly,
            "day" | "week" => {
                return Err(self.malformed(format!(
                    "unsupported Polar `{interval_raw}` interval count `{interval_count}`"
                )));
            }
            "month" => match interval_count {
                1 => BillingInterval::Monthly,
                3 => BillingInterval::Quarterly,
                6 => BillingInterval::Semiannually,
                12 => BillingInterval::Annually,
                other => {
                    return Err(self.malformed(format!(
                        "unsupported Polar monthly interval count `{other}`"
                    )));
                }
            },
            "year" => match interval_count {
                1 => BillingInterval::Annually,
                other => {
                    return Err(self.malformed(format!(
                        "unsupported Polar yearly interval count `{other}`"
                    )));
                }
            },
            other => {
                return Err(self.malformed(format!(
                    "unknown Polar subscription interval `{other}`"
                )));
            }
        };

        let payment_method_kind = PaymentMethodKind::Card;
        let trial_ends_at = match self.parse_optional_timestamp(value, "trial_end")? {
            Some(timestamp) => Some(timestamp),
            None => self.parse_optional_timestamp(value, "trial_ends_at")?,
        };
        let cancel_at_period_end = match value.get("cancel_at_period_end") {
            None | Some(Value::Null) => false,
            Some(Value::Bool(flag)) => *flag,
            Some(_) => {
                return Err(self.malformed("field `cancel_at_period_end` must be a boolean"));
            }
        };

        Ok(CanonicalSubscription {
            provider: BillingProviderId::Polar,
            environment: self.config.environment,
            provider_subscription_id,
            provider_customer_id: customer_id_of(value),
            account_id: self.extract_account_id(value),
            plan_key: metadata_string(value, "plan_key"),
            provider_price_id: self.extract_provider_price_id(value)?,
            status,
            payment_method_kind,
            amount,
            interval,
            trial_ends_at,
            current_period_start: self.parse_optional_timestamp(value, "current_period_start")?,
            current_period_end: self.parse_optional_timestamp(value, "current_period_end")?,
            cancel_at_period_end,
            canceled_at: self.parse_optional_timestamp(value, "canceled_at")?,
            provider_updated_at: self.provider_updated_at(value)?,
            raw_status: Some(raw_status),
        })
    }

    fn build_canonical_payment(
        &self,
        value: &Value,
        status: PaymentStatus,
        raw_status: String,
        prefer_total: bool,
    ) -> Result<CanonicalPayment, BillingError> {
        let provider_payment_id = self.require_str(value, "id")?.to_owned();
        let currency = self.parse_provider_currency(self.require_str(value, "currency")?)?;
        let amount = self.response_money(self.payment_amount_minor(value, prefer_total)?, currency)?;
        let refunded_minor = self.opt_i64(value, "refunded_amount")?.unwrap_or(0);
        let refunded_amount = self.response_money(refunded_minor, currency)?;

        let provider_subscription_id = field_id(value.get("subscription_id"))
            .or_else(|| field_id(value.get("subscription")));
        let billing_reason = self.opt_string(value, "billing_reason")?;
        let kind =
            payment_kind(provider_subscription_id.as_deref(), billing_reason.as_deref())
                .map_err(|detail| self.malformed(detail))?;

        Ok(CanonicalPayment {
            provider: BillingProviderId::Polar,
            environment: self.config.environment,
            provider_payment_id,
            provider_subscription_id,
            provider_customer_id: customer_id_of(value),
            account_id: self.extract_account_id(value),
            kind,
            status,
            amount,
            refunded_amount,
            correlation_id: self.extract_correlation_id(value)?,
            paid_at: self.parse_optional_timestamp(value, "paid_at")?,
            expires_at: self.parse_optional_timestamp(value, "expires_at")?,
            provider_updated_at: self.provider_updated_at(value)?,
            raw_status: Some(raw_status),
        })
    }

    fn parse_order_payment(&self, value: &Value) -> Result<CanonicalPayment, BillingError> {
        let raw_status = self.require_str(value, "status")?.to_owned();
        let status = match raw_status.as_str() {
            "draft" | "pending" => PaymentStatus::Pending,
            "paid" => PaymentStatus::Succeeded,
            "refunded" => PaymentStatus::Refunded,
            "partially_refunded" => PaymentStatus::PartiallyRefunded,
            "void" => PaymentStatus::Failed,
            other => {
                return Err(self.malformed(format!("unknown Polar order status `{other}`")));
            }
        };
        self.build_canonical_payment(value, status, raw_status, true)
    }

    fn parse_checkout_payment(&self, value: &Value) -> Result<CanonicalPayment, BillingError> {
        let raw_status = self.require_str(value, "status")?.to_owned();
        let status = match raw_status.as_str() {
            "open" => PaymentStatus::Pending,
            "confirmed" => PaymentStatus::Processing,
            "succeeded" => PaymentStatus::Succeeded,
            "failed" => PaymentStatus::Failed,
            "expired" => PaymentStatus::Expired,
            other => {
                return Err(self.malformed(format!("unknown Polar checkout status `{other}`")));
            }
        };
        self.build_canonical_payment(value, status, raw_status, false)
    }

    fn parse_refund(
        &self,
        value: &Value,
        requested_payment_id: &str,
        fallback_currency: CurrencyCode,
    ) -> Result<CanonicalRefund, BillingError> {
        let provider_refund_id = self.require_str(value, "id")?.to_owned();
        let raw_status = self.require_str(value, "status")?.to_owned();
        let status = match raw_status.as_str() {
            "pending" => PaymentStatus::RefundPending,
            "succeeded" => PaymentStatus::Refunded,
            "failed" | "canceled" => PaymentStatus::Failed,
            other => {
                return Err(self.malformed(format!("unknown Polar refund status `{other}`")));
            }
        };
        let currency = match self.opt_string(value, "currency")? {
            Some(raw) => self.parse_provider_currency(&raw)?,
            None => fallback_currency,
        };
        let amount = self.response_money(self.require_i64(value, "amount")?, currency)?;
        let created_at = self.parse_optional_timestamp(value, "created_at")?;
        let provider_payment_id = match self.opt_string(value, "order_id")? {
            Some(raw) if !raw.trim().is_empty() => raw.trim().to_owned(),
            _ => requested_payment_id.to_owned(),
        };
        Ok(CanonicalRefund {
            provider: BillingProviderId::Polar,
            environment: self.config.environment,
            provider_refund_id,
            provider_payment_id,
            amount,
            status,
            created_at,
            raw_status: Some(raw_status),
        })
    }
}

impl fmt::Debug for PolarBillingProvider {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let access_token = if self.config.access_token.is_empty() {
            ""
        } else {
            "[redacted]"
        };
        let webhook_secret = if self.config.webhook_secret.is_empty() {
            ""
        } else {
            "[redacted]"
        };
        f.debug_struct("PolarBillingProvider")
            .field("environment", &self.config.environment)
            .field("api_base_url", &self.config.api_base_url)
            .field(
                "webhook_tolerance_secs",
                &self.config.webhook_tolerance_secs,
            )
            .field("timeout", &self.config.timeout)
            .field(
                "allow_legacy_utf8_webhook_secret",
                &self.config.allow_legacy_utf8_webhook_secret,
            )
            .field("access_token", &access_token)
            .field("webhook_secret", &webhook_secret)
            .finish_non_exhaustive()
    }
}

#[async_trait]
impl BillingProvider for PolarBillingProvider {
    fn id(&self) -> BillingProviderId {
        BillingProviderId::Polar
    }

    fn environment(&self) -> BillingEnvironment {
        self.config.environment
    }

    fn capabilities(&self) -> ProviderCapabilities {
        ProviderCapabilities {
            one_time_checkout: true,
            hosted_checkout: true,
            embedded_or_qr_checkout: true,
            recurring_card: true,
            pix_one_time: false,
            pix_automatico: false,
            pix_manual_rebilling: false,
            free_trials: true,
            coupons: true,
            seat_quantity_pricing: true,
            metered_usage_billing: true,
            prepaid_credits: true,
            customer_portal: true,
            partial_refunds: true,
            refunds_subscription_charges: true,
            cancel_at_period_end: true,
            mid_cycle_plan_change: true,
            is_merchant_of_record: true,
            pix_tax_id_policy: TaxIdPolicy::Prohibited,
            webhook_has_timestamp: true,
        }
    }

    async fn create_checkout(
        &self,
        req: CreateCheckoutRequest,
    ) -> Result<CheckoutSession, BillingError> {
        validate_request_amount(req.amount, "checkout amount")?;
        if req.amount.minor_units == 0 {
            return Err(BillingError::InvalidRequest(
                "checkout amount must be greater than zero".to_owned(),
            ));
        }
        match req.payment_method {
            PaymentMethodKind::Card => {}
            PaymentMethodKind::PixManual => {
                return Err(BillingError::UnsupportedCapability("pix_manual"));
            }
            PaymentMethodKind::PixAutomatico => {
                return Err(BillingError::UnsupportedCapability("pix_automatico"));
            }
            PaymentMethodKind::Boleto => {
                return Err(BillingError::UnsupportedCapability("boleto"));
            }
            PaymentMethodKind::Other => {
                return Err(BillingError::UnsupportedCapability("other_payment_method"));
            }
        }
        if req.provider_price_id.trim().is_empty() {
            return Err(BillingError::InvalidRequest(
                "Polar provider_price_id must not be empty".to_owned(),
            ));
        }

        let is_subscription = !matches!(req.interval, BillingInterval::OneTime);
        let idempotency_key = req
            .correlation_id
            .as_deref()
            .map(str::trim)
            .filter(|key| !key.is_empty());

        let mut metadata = req.metadata.clone();
        metadata.insert("account_id".to_owned(), req.account_id.to_string());
        metadata.insert("plan_key".to_owned(), req.plan_key.clone());
        if let Some(correlation_id) = idempotency_key {
            metadata.insert("correlation_id".to_owned(), correlation_id.to_owned());
        }
        let metadata_value = Value::Object(
            metadata
                .into_iter()
                .map(|(key, value)| (key, Value::String(value)))
                .collect(),
        );

        let mut body = serde_json::Map::new();
        body.insert(
            "products".to_owned(),
            Value::Array(vec![Value::String(req.provider_price_id.clone())]),
        );
        body.insert(
            "success_url".to_owned(),
            Value::String(req.success_url.clone()),
        );
        if !req.cancel_url.trim().is_empty() {
            body.insert(
                "return_url".to_owned(),
                Value::String(req.cancel_url.clone()),
            );
        }
        body.insert(
            "external_customer_id".to_owned(),
            Value::String(req.account_id.to_string()),
        );
        if let Some(payer) = req.payer.as_ref() {
            if !payer.email.trim().is_empty() {
                body.insert(
                    "customer_email".to_owned(),
                    Value::String(payer.email.trim().to_owned()),
                );
            }
            if let Some(name) = payer
                .name
                .as_deref()
                .map(str::trim)
                .filter(|name| !name.is_empty())
            {
                body.insert("customer_name".to_owned(), Value::String(name.to_owned()));
            }
            if let Some(country) = payer.country {
                let mut address = serde_json::Map::new();
                address.insert(
                    "country".to_owned(),
                    Value::String(country.as_str().to_owned()),
                );
                body.insert(
                    "customer_billing_address".to_owned(),
                    Value::Object(address),
                );
            }
        }
        if is_subscription
            && let Some(days) = req.trial_days
            && days > 0
        {
            body.insert(
                "trial_interval".to_owned(),
                Value::String("day".to_owned()),
            );
            body.insert(
                "trial_interval_count".to_owned(),
                Value::Number(serde_json::Number::from(days)),
            );
        }
        if req.metadata.get("pricing_mode").map(String::as_str) == Some("pay_what_you_want") {
            body.insert(
                "amount".to_owned(),
                Value::Number(serde_json::Number::from(req.amount.minor_units)),
            );
        }
        body.insert("metadata".to_owned(), metadata_value);
        let body = Value::Object(body);

        let (status, value) = self
            .send_json(
                Method::POST,
                "/v1/checkouts/",
                Some(&body),
                idempotency_key,
            )
            .await?;
        self.parse_checkout_session(&value)
            .map_err(|error| with_status(status, error))
    }

    async fn cancel_subscription(
        &self,
        req: CancelSubscriptionRequest,
    ) -> Result<CanonicalSubscription, BillingError> {
        let encoded = encode_path_segment_checked(&req.provider_subscription_id)?;
        let path = format!("/v1/subscriptions/{encoded}");
        let (status, value) = if req.at_period_end {
            let body = serde_json::json!({ "cancel_at_period_end": true });
            self.send_json(Method::PATCH, &path, Some(&body), None)
                .await?
        } else {
            self.send_json(Method::DELETE, &path, None, None).await?
        };
        self.parse_subscription(&value)
            .map_err(|error| with_status(status, error))
    }

    async fn verify_webhook(
        &self,
        headers: &http::HeaderMap,
        raw_body: &[u8],
    ) -> Result<BillingWebhookEvent, WebhookError> {
        let now_unix = jiff::Timestamp::now().as_second();
        verify_polar_webhook_at(
            headers,
            raw_body,
            &self.config.webhook_secret,
            self.config.environment,
            self.config.webhook_tolerance_secs,
            now_unix,
            self.config.allow_legacy_utf8_webhook_secret,
        )
    }

    async fn reconcile_payment(
        &self,
        provider_payment_id: &str,
    ) -> Result<CanonicalPayment, BillingError> {
        let encoded = encode_path_segment_checked(provider_payment_id)?;
        let order_path = format!("/v1/orders/{encoded}");
        match self
            .send_json(Method::GET, &order_path, None, None)
            .await
        {
            Ok((status, value)) => self
                .parse_order_payment(&value)
                .map_err(|error| with_status(status, error)),
            Err(BillingError::NotFound(_)) => {
                let checkout_path = format!("/v1/checkouts/{encoded}");
                let (status, value) = self
                    .send_json(Method::GET, &checkout_path, None, None)
                    .await?;
                self.parse_checkout_payment(&value)
                    .map_err(|error| with_status(status, error))
            }
            Err(error) => Err(error),
        }
    }

    async fn reconcile_subscription(
        &self,
        provider_subscription_id: &str,
    ) -> Result<CanonicalSubscription, BillingError> {
        let encoded = encode_path_segment_checked(provider_subscription_id)?;
        let path = format!("/v1/subscriptions/{encoded}");
        let (status, value) = self.send_json(Method::GET, &path, None, None).await?;
        self.parse_subscription(&value)
            .map_err(|error| with_status(status, error))
    }

    /// Refund an order.
    ///
    /// Note: when calling this adapter directly with `req.amount = Some(money)`
    /// (bypassing `kit-billing::BillingService`), callers must ensure
    /// `money.currency` matches the target order currency; `amount.currency` is
    /// only used as a fallback if Polar omits `currency` from the refund response.
    async fn refund_payment(&self, req: RefundRequest) -> Result<CanonicalRefund, BillingError> {
        let payment_id = req.provider_payment_id.trim();
        let encoded_payment_id = encode_path_segment_checked(payment_id)?;
        let requested_amount = match req.amount {
            Some(amount) => {
                if amount.minor_units <= 0 {
                    return Err(BillingError::InvalidRequest(
                        "refund amount must be greater than zero".to_owned(),
                    ));
                }
                validate_request_amount(amount, "refund amount")?;
                Some(amount)
            }
            None => None,
        };

        let (refund_minor, fallback_currency) = match requested_amount {
            Some(amount) => (amount.minor_units, amount.currency),
            None => {
                let path = format!("/v1/orders/{encoded_payment_id}");
                let (status, order) = self.send_json(Method::GET, &path, None, None).await?;
                let order_amounts = (|| -> Result<(i64, CurrencyCode), BillingError> {
                    let currency =
                        self.parse_provider_currency(self.require_str(&order, "currency")?)?;
                    let total = self.response_money(
                        self.payment_amount_minor(&order, true)?,
                        currency,
                    )?;
                    let refunded_minor = self.opt_i64(&order, "refunded_amount")?.unwrap_or(0);
                    let refunded = self.response_money(refunded_minor, currency)?;
                    let remaining = total
                        .minor_units
                        .checked_sub(refunded.minor_units)
                        .ok_or_else(|| {
                            self.malformed("order refundable amount overflows the integer range")
                        })?;
                    if remaining <= 0 {
                        return Err(BillingError::InvalidRequest(
                            "order has no remaining refundable amount".to_owned(),
                        ));
                    }
                    if remaining > MAX_SAFE_MINOR_UNITS {
                        return Err(BillingError::InvalidRequest(
                            "remaining refundable amount exceeds the JavaScript-safe integer range"
                                .to_owned(),
                        ));
                    }
                    Ok((remaining, currency))
                })();
                order_amounts.map_err(|error| with_status(status, error))?
            }
        };

        let (reason, comment) = map_refund_reason(req.reason.as_deref());
        let mut body = serde_json::Map::new();
        body.insert(
            "order_id".to_owned(),
            Value::String(payment_id.to_owned()),
        );
        body.insert(
            "amount".to_owned(),
            Value::Number(serde_json::Number::from(refund_minor)),
        );
        body.insert("reason".to_owned(), Value::String(reason.to_owned()));
        if let Some(comment) = comment {
            body.insert("comment".to_owned(), Value::String(comment));
        }
        body.insert("revoke_benefits".to_owned(), Value::Bool(false));
        let body = Value::Object(body);
        let idempotency_key = req
            .idempotency_key
            .as_deref()
            .map(str::trim)
            .filter(|key| !key.is_empty())
            .map_or_else(|| Uuid::now_v7().to_string(), str::to_owned);
        let (status, value) = self
            .send_json(
                Method::POST,
                "/v1/refunds/",
                Some(&body),
                Some(&idempotency_key),
            )
            .await?;
        self.parse_refund(&value, payment_id, fallback_currency)
            .map_err(|error| with_status(status, error))
    }

    async fn create_portal_session(
        &self,
        req: PortalRequest,
    ) -> Result<PortalSession, BillingError> {
        if req.provider_customer_id.trim().is_empty() {
            return Err(BillingError::InvalidRequest(
                "provider_customer_id must not be empty".to_owned(),
            ));
        }
        let mut body = serde_json::Map::new();
        body.insert(
            "customer_id".to_owned(),
            Value::String(req.provider_customer_id.clone()),
        );
        if !req.return_url.trim().is_empty() {
            body.insert(
                "return_url".to_owned(),
                Value::String(req.return_url.clone()),
            );
        }
        let body = Value::Object(body);
        let (status, value) = self
            .send_json(Method::POST, "/v1/customer-sessions/", Some(&body), None)
            .await?;
        let url = self
            .require_str(&value, "customer_portal_url")
            .map_err(|error| with_status(status, error))?
            .to_owned();
        let expires_at = self
            .parse_optional_timestamp(&value, "expires_at")
            .map_err(|error| with_status(status, error))?;
        Ok(PortalSession { url, expires_at })
    }
}

fn with_status(actual_status: u16, error: BillingError) -> BillingError {
    match error {
        BillingError::Provider {
            status: Some(200),
            message,
        } => BillingError::Provider {
            status: Some(actual_status),
            message,
        },
        other => other,
    }
}

fn redact_secrets(config: &PolarConfig, message: &str) -> String {
    let mut redacted = message.to_owned();
    for secret in [
        config.access_token.as_str(),
        config.webhook_secret.as_str(),
    ] {
        if !secret.is_empty() && redacted.contains(secret) {
            redacted = redacted.replace(secret, "[redacted]");
        }
    }
    redacted
}

fn validate_request_amount(amount: Money, label: &str) -> Result<(), BillingError> {
    if amount.minor_units < 0 {
        return Err(BillingError::InvalidRequest(format!(
            "{label} must not be negative"
        )));
    }
    if amount.minor_units > MAX_SAFE_MINOR_UNITS {
        return Err(BillingError::InvalidRequest(format!(
            "{label} exceeds the JavaScript-safe integer range"
        )));
    }
    Ok(())
}

fn encode_path_segment(id: &str) -> String {
    utf8_percent_encode(id, PATH_SEGMENT_ENCODE_SET).to_string()
}

fn encode_path_segment_checked(id: &str) -> Result<String, BillingError> {
    let trimmed = id.trim();
    if trimmed.is_empty() || trimmed == "." || trimmed == ".." {
        return Err(BillingError::InvalidRequest(
            "provider identifier must not be empty, `.`, or `..`".to_owned(),
        ));
    }
    Ok(encode_path_segment(trimmed))
}

fn payment_kind(
    subscription_id: Option<&str>,
    billing_reason: Option<&str>,
) -> Result<PaymentKind, String> {
    if subscription_id.is_some() {
        return Ok(PaymentKind::SubscriptionCycle);
    }
    match billing_reason.map(|reason| reason.trim().to_ascii_lowercase()) {
        None => Ok(PaymentKind::OneTime),
        Some(reason) if reason.is_empty() || reason == "purchase" => Ok(PaymentKind::OneTime),
        Some(reason) if reason.starts_with("subscription") => Ok(PaymentKind::SubscriptionCycle),
        Some(_) => Err(format!(
            "unknown Polar billing_reason `{}`",
            billing_reason.unwrap_or_default().trim()
        )),
    }
}

fn map_refund_reason(raw: Option<&str>) -> (&'static str, Option<String>) {
    let Some(text) = raw.map(str::trim).filter(|text| !text.is_empty()) else {
        return ("other", None);
    };
    let normalized = text.to_ascii_lowercase().replace('-', "_");
    match normalized.as_str() {
        "duplicate" => ("duplicate", None),
        "fraudulent" => ("fraudulent", None),
        "customer_request" => ("customer_request", None),
        "service_disruption" => ("service_disruption", None),
        "satisfaction_guarantee" => ("satisfaction_guarantee", None),
        "other" => ("other", None),
        _ => ("other", Some(text.to_owned())),
    }
}

fn field_id(value: Option<&Value>) -> Option<String> {
    match value {
        Some(Value::String(raw)) if !raw.trim().is_empty() => Some(raw.trim().to_owned()),
        Some(Value::Object(map)) => map
            .get("id")
            .and_then(Value::as_str)
            .filter(|raw| !raw.trim().is_empty())
            .map(|raw| raw.trim().to_owned()),
        _ => None,
    }
}

fn customer_id_of(value: &Value) -> Option<String> {
    field_id(value.get("customer_id")).or_else(|| field_id(value.get("customer")))
}

fn metadata_string(value: &Value, key: &str) -> Option<String> {
    value
        .get("metadata")
        .and_then(Value::as_object)
        .and_then(|map| map.get(key))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_owned)
}
