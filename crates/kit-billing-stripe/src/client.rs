//! Stripe HTTP client and `BillingProvider` implementation.

use std::fmt;

use async_trait::async_trait;
use kit_core::billing::{
    BillingEnvironment, BillingError, BillingInterval, BillingProvider, BillingProviderId,
    BillingWebhookEvent, CancelSubscriptionRequest, CanonicalPayment, CanonicalRefund,
    CanonicalSubscription, CheckoutSession, CountryCode, CreateCheckoutRequest, CurrencyCode,
    Money, PaymentKind, PaymentMethodKind, PaymentStatus, PortalRequest, PortalSession,
    ProviderCapabilities, RefundRequest, SubscriptionStatus, TaxIdPolicy, WebhookError,
};
use kit_core::i18n::IsoDateTime;
use kit_core::tenancy::AccountId;
use reqwest::Method;
use serde_json::Value;
use uuid::Uuid;

use crate::config::StripeConfig;
use crate::form::{encode_form_body, encode_path_segment_checked};
use crate::webhook::verify_stripe_webhook_at;

/// The largest integer safely representable by JavaScript `number`
/// (`Number.MAX_SAFE_INTEGER`); provider payloads outside this bound are
/// rejected instead of losing precision at the frontend boundary.
pub const MAX_SAFE_MINOR_UNITS: i64 = 9_007_199_254_740_991;

/// A thin, typed Stripe billing adapter implementing
/// [`BillingProvider`](kit_core::billing::BillingProvider).
///
/// `Debug` redacts the API key and webhook signing secret.
pub struct StripeBillingProvider {
    config: StripeConfig,
    http: reqwest::Client,
}

impl StripeBillingProvider {
    /// Validate `config` and build the adapter.
    ///
    /// No network request is made until a billing operation is called.
    ///
    /// # Errors
    ///
    /// Returns [`BillingError::InvalidRequest`] when the configuration is
    /// invalid, or [`BillingError::Provider`] when the HTTP client cannot be
    /// constructed.
    pub fn new(config: StripeConfig) -> Result<Self, BillingError> {
        config.validate()?;
        let http = reqwest::Client::builder()
            .timeout(config.timeout)
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|error| BillingError::Provider {
                status: None,
                message: format!("failed to build the Stripe HTTP client: {error}"),
            })?;
        Ok(Self { config, http })
    }

    /// The validated adapter configuration.
    #[must_use]
    pub const fn config(&self) -> &StripeConfig {
        &self.config
    }

    /// Tax-id policy for a merchant country: required in the US, optional in
    /// Brazil, and prohibited everywhere else.
    #[must_use]
    pub fn tax_id_policy_for(&self, merchant_country: CountryCode) -> TaxIdPolicy {
        tax_id_policy_for_country(merchant_country)
    }

    fn redact(&self, message: &str) -> String {
        let mut redacted = message.to_owned();
        for secret in [
            self.config.api_key.as_str(),
            self.config.webhook_secret.as_str(),
        ] {
            if !secret.is_empty() && redacted.contains(secret) {
                redacted = redacted.replace(secret, "[redacted]");
            }
        }
        redacted
    }

    fn malformed(&self, detail: impl AsRef<str>) -> BillingError {
        BillingError::Provider {
            status: Some(200),
            message: self.redact(&format!("malformed Stripe response: {}", detail.as_ref())),
        }
    }

    fn error_message(&self, raw_text: &str, parsed: Option<&Value>, status_code: u16) -> String {
        let redacted_raw = self.redact(raw_text);
        let from_json = parsed
            .and_then(|value| value.pointer("/error/message"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|message| !message.is_empty())
            .map(str::to_owned);
        match from_json {
            Some(message) => self.redact(&message),
            None => {
                let trimmed = redacted_raw.trim();
                if trimmed.is_empty() {
                    format!("Stripe API request failed with status {status_code}")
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
        form: Option<&[(String, String)]>,
        idempotency_key: Option<&str>,
    ) -> Result<Value, BillingError> {
        let url = format!("{}{}", self.config.api_base_url.trim_end_matches('/'), path);
        let mut request = self
            .http
            .request(method, url)
            .header(
                reqwest::header::AUTHORIZATION,
                format!("Bearer {}", self.config.api_key),
            )
            .header("Stripe-Version", self.config.api_version.as_str())
            .header(reqwest::header::ACCEPT, "application/json");
        if let Some(key) = idempotency_key {
            request = request.header("Idempotency-Key", key);
        }
        if let Some(pairs) = form {
            request = request
                .header(
                    reqwest::header::CONTENT_TYPE,
                    "application/x-www-form-urlencoded",
                )
                .body(encode_form_body(pairs));
        }
        let response = request
            .send()
            .await
            .map_err(|error| BillingError::Provider {
                status: None,
                message: self.redact(&format!("Stripe request failed: {error}")),
            })?;
        let status = response.status();
        let status_code = status.as_u16();
        let text = response
            .text()
            .await
            .map_err(|error| BillingError::Provider {
                status: Some(status_code),
                message: self.redact(&format!("failed to read the Stripe response: {error}")),
            })?;
        let parsed = serde_json::from_str::<Value>(&text);
        if status.is_success() {
            parsed.map_err(|error| BillingError::Provider {
                status: Some(status_code),
                message: self.redact(&format!("Stripe returned invalid JSON: {error}")),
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

    fn parse_timestamp_value(
        &self,
        raw: Option<&Value>,
        label: &str,
    ) -> Result<Option<IsoDateTime>, BillingError> {
        match raw {
            None | Some(Value::Null) => Ok(None),
            Some(Value::Number(number)) => {
                let seconds = number.as_i64().ok_or_else(|| {
                    self.malformed(format!("{label} must be an integer Unix timestamp"))
                })?;
                let timestamp = jiff::Timestamp::from_second(seconds)
                    .map_err(|error| self.malformed(format!("{label} is invalid: {error}")))?;
                Ok(Some(IsoDateTime::from_timestamp(timestamp)))
            }
            Some(_) => Err(self.malformed(format!("{label} must be an integer Unix timestamp"))),
        }
    }

    fn opt_timestamp(&self, value: &Value, key: &str) -> Result<Option<IsoDateTime>, BillingError> {
        self.parse_timestamp_value(value.get(key), key)
    }

    fn parse_checkout_session(
        &self,
        value: &Value,
        requested_amount: Money,
    ) -> Result<CheckoutSession, BillingError> {
        let external_id = self.require_str(value, "id")?.to_owned();
        let url = self.require_str(value, "url")?.to_owned();
        let client_secret = self.opt_string(value, "client_secret")?;
        let qr_code = self.opt_string(value, "qr_code")?;
        let currency = match self.opt_string(value, "currency")? {
            Some(raw) => self.parse_provider_currency(&raw)?,
            None => requested_amount.currency,
        };
        let amount = match self.opt_i64(value, "amount_total")? {
            Some(minor_units) => self.response_money(minor_units, currency)?,
            None => Money::new(requested_amount.minor_units, currency),
        };
        let expires_at = self.opt_timestamp(value, "expires_at")?;
        let raw_status = self.opt_string(value, "status")?;
        Ok(CheckoutSession {
            provider: BillingProviderId::Stripe,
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

    fn parse_refund(
        &self,
        value: &Value,
        requested_payment_id: &str,
    ) -> Result<CanonicalRefund, BillingError> {
        let provider_refund_id = self.require_str(value, "id")?.to_owned();
        let raw_status = self.require_str(value, "status")?.to_owned();
        let status = match raw_status.as_str() {
            "pending" | "requires_action" => PaymentStatus::RefundPending,
            "succeeded" => PaymentStatus::Refunded,
            "failed" | "canceled" => PaymentStatus::Failed,
            other => {
                return Err(self.malformed(format!("unknown Stripe refund status `{other}`")));
            }
        };
        let currency = self.parse_provider_currency(self.require_str(value, "currency")?)?;
        let amount = self.response_money(self.require_i64(value, "amount")?, currency)?;
        let created_at = self.opt_timestamp(value, "created")?;
        let provider_payment_id = field_id(value.get("payment_intent"))
            .or_else(|| field_id(value.get("charge")))
            .unwrap_or_else(|| requested_payment_id.to_owned());
        Ok(CanonicalRefund {
            provider: BillingProviderId::Stripe,
            environment: self.config.environment,
            provider_refund_id,
            provider_payment_id,
            amount,
            status,
            created_at,
            raw_status: Some(raw_status),
        })
    }

    fn parse_payment(
        &self,
        value: &Value,
        is_checkout_session: bool,
    ) -> Result<CanonicalPayment, BillingError> {
        let provider_payment_id = self.require_str(value, "id")?.to_owned();
        let raw_status = if is_checkout_session {
            match self.opt_string(value, "payment_status")? {
                Some(payment_status) => Some(payment_status),
                None => self.opt_string(value, "status")?,
            }
        } else {
            Some(self.require_str(value, "status")?.to_owned())
        };
        let status = if is_checkout_session {
            let session_status = self.opt_string(value, "status")?.unwrap_or_default();
            let payment_status = self
                .opt_string(value, "payment_status")?
                .unwrap_or_default();
            match payment_status.as_str() {
                "paid" | "no_payment_required" => PaymentStatus::Succeeded,
                "unpaid" => match session_status.as_str() {
                    "expired" => PaymentStatus::Expired,
                    "complete" => PaymentStatus::Processing,
                    _ => PaymentStatus::Pending,
                },
                other => match session_status.as_str() {
                    "expired" => PaymentStatus::Expired,
                    "open" => PaymentStatus::Pending,
                    "complete" => PaymentStatus::Processing,
                    _ => {
                        return Err(self.malformed(format!(
                            "unknown Stripe checkout session status `{other}`"
                        )));
                    }
                },
            }
        } else {
            match raw_status.as_deref().unwrap_or_default() {
                status if status.starts_with("requires_") => PaymentStatus::Pending,
                "processing" => PaymentStatus::Processing,
                "succeeded" => PaymentStatus::Succeeded,
                "canceled" | "expired" => PaymentStatus::Expired,
                "failed" => PaymentStatus::Failed,
                other => {
                    return Err(self.malformed(format!("unknown Stripe payment status `{other}`")));
                }
            }
        };

        let amount_minor = if is_checkout_session {
            match self.opt_i64(value, "amount_total")? {
                Some(minor_units) => minor_units,
                None => self.require_i64(value, "amount_subtotal")?,
            }
        } else {
            self.require_i64(value, "amount")?
        };
        let currency = self.parse_provider_currency(self.require_str(value, "currency")?)?;
        let amount = self.response_money(amount_minor, currency)?;
        let refunded_minor = self.opt_i64(value, "amount_refunded")?.unwrap_or(0);
        let refunded_amount = self.response_money(refunded_minor, currency)?;

        let metadata = value.get("metadata").and_then(Value::as_object);
        let account_id = metadata
            .and_then(|map| map.get("account_id"))
            .and_then(Value::as_str)
            .and_then(|raw| AccountId::parse(raw).ok());
        let correlation_id = match self.opt_string(value, "correlation_id")? {
            Some(value) => Some(value),
            None => metadata
                .and_then(|map| map.get("correlation_id"))
                .and_then(Value::as_str)
                .filter(|raw| !raw.trim().is_empty())
                .map(str::to_owned),
        };
        let provider_subscription_id = field_id(value.get("subscription")).or_else(|| {
            metadata
                .and_then(|map| map.get("subscription_id"))
                .and_then(Value::as_str)
                .filter(|raw| !raw.trim().is_empty())
                .map(str::to_owned)
        });
        let provider_customer_id = field_id(value.get("customer"));
        let kind = if provider_subscription_id.is_some() {
            PaymentKind::SubscriptionCycle
        } else {
            PaymentKind::OneTime
        };
        let paid_at = self.opt_timestamp(value, "paid_at")?;
        let expires_at = self.opt_timestamp(value, "expires_at")?;
        let provider_updated_at = match self.opt_timestamp(value, "updated")? {
            Some(timestamp) => Some(timestamp),
            None => match self.opt_timestamp(value, "updated_at")? {
                Some(timestamp) => Some(timestamp),
                None => self.opt_timestamp(value, "created")?,
            },
        };

        Ok(CanonicalPayment {
            provider: BillingProviderId::Stripe,
            environment: self.config.environment,
            provider_payment_id,
            provider_subscription_id,
            provider_customer_id,
            account_id,
            kind,
            status,
            amount,
            refunded_amount,
            correlation_id,
            paid_at,
            expires_at,
            provider_updated_at,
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
            "paused" => SubscriptionStatus::Paused,
            "canceled" => SubscriptionStatus::Canceled,
            other => {
                return Err(self.malformed(format!("unknown Stripe subscription status `{other}`")));
            }
        };

        let metadata = value.get("metadata").and_then(Value::as_object);
        let account_id = metadata
            .and_then(|map| map.get("account_id"))
            .and_then(Value::as_str)
            .and_then(|raw| AccountId::parse(raw).ok());
        let plan_key = metadata
            .and_then(|map| map.get("plan_key"))
            .and_then(Value::as_str)
            .filter(|raw| !raw.trim().is_empty())
            .map(str::to_owned);

        let first_item = value.pointer("/items/data/0");
        let price = first_item.and_then(|item| item.get("price"));
        let provider_price_id = match price {
            Some(Value::String(price_id)) if !price_id.trim().is_empty() => Some(price_id.clone()),
            Some(Value::Object(map)) => map
                .get("id")
                .and_then(Value::as_str)
                .filter(|raw| !raw.trim().is_empty())
                .map(str::to_owned),
            _ => None,
        };
        let quantity = first_item
            .and_then(|item| item.get("quantity"))
            .and_then(Value::as_i64)
            .unwrap_or(1);
        if quantity < 0 {
            return Err(self.malformed(format!(
                "subscription item quantity {quantity} must not be negative"
            )));
        }
        let unit_amount =
            match price.and_then(|price| price.get("unit_amount")) {
                None | Some(Value::Null) => None,
                Some(Value::Number(number)) => Some(number.as_i64().ok_or_else(|| {
                    self.malformed("subscription unit_amount must be an integer")
                })?),
                Some(_) => {
                    return Err(self.malformed("subscription unit_amount must be an integer"));
                }
            };
        let currency_raw = match self.opt_string(value, "currency")? {
            Some(currency) => Some(currency),
            None => match price {
                Some(Value::Object(map)) => match map.get("currency") {
                    Some(Value::String(currency)) => Some(currency.clone()),
                    None | Some(Value::Null) => None,
                    Some(_) => {
                        return Err(self.malformed("subscription price currency must be a string"));
                    }
                },
                _ => None,
            },
        };
        let currency = match currency_raw {
            Some(raw) => self.parse_provider_currency(&raw)?,
            None => {
                return Err(self.malformed("subscription amount is missing its currency"));
            }
        };
        let minor_units = match unit_amount {
            Some(unit_amount) => {
                let total = unit_amount.checked_mul(quantity).ok_or_else(|| {
                    self.malformed("subscription amount overflows the integer range")
                })?;
                self.response_money(total, currency)?.minor_units
            }
            None => 0,
        };
        let amount = Money::new(minor_units, currency);

        let recurring = price.and_then(|price| price.get("recurring"));
        let recurring_interval = recurring
            .and_then(|value| value.get("interval"))
            .and_then(Value::as_str);
        let recurring_count = recurring
            .and_then(|value| value.get("interval_count"))
            .and_then(Value::as_i64)
            .unwrap_or(1);
        let interval = recurring_interval
            .and_then(|name| map_stripe_interval(name, recurring_count))
            .or_else(|| {
                metadata
                    .and_then(|map| map.get("interval"))
                    .and_then(Value::as_str)
                    .and_then(parse_named_interval)
            })
            .unwrap_or(BillingInterval::Monthly);

        let first_item = value.pointer("/items/data/0");
        let current_period_start = match self.opt_timestamp(value, "current_period_start")? {
            Some(timestamp) => Some(timestamp),
            None => self.parse_timestamp_value(
                first_item.and_then(|item| item.get("current_period_start")),
                "items.data[0].current_period_start",
            )?,
        };
        let current_period_end = match self.opt_timestamp(value, "current_period_end")? {
            Some(timestamp) => Some(timestamp),
            None => self.parse_timestamp_value(
                first_item.and_then(|item| item.get("current_period_end")),
                "items.data[0].current_period_end",
            )?,
        };
        let trial_ends_at = self.opt_timestamp(value, "trial_end")?;
        let canceled_at = self.opt_timestamp(value, "canceled_at")?;
        let provider_updated_at = match self.opt_timestamp(value, "updated")? {
            Some(timestamp) => Some(timestamp),
            None => match self.opt_timestamp(value, "updated_at")? {
                Some(timestamp) => Some(timestamp),
                None => self.opt_timestamp(value, "created")?,
            },
        };
        let cancel_at_period_end = match value.get("cancel_at_period_end") {
            None | Some(Value::Null) => false,
            Some(Value::Bool(flag)) => *flag,
            Some(_) => {
                return Err(self.malformed("field `cancel_at_period_end` must be a boolean"));
            }
        };
        let payment_method_kind = detect_payment_method_kind(value, metadata);

        Ok(CanonicalSubscription {
            provider: BillingProviderId::Stripe,
            environment: self.config.environment,
            provider_subscription_id,
            provider_customer_id: field_id(value.get("customer")),
            account_id,
            plan_key,
            provider_price_id,
            status,
            payment_method_kind,
            amount,
            interval,
            trial_ends_at,
            current_period_start,
            current_period_end,
            cancel_at_period_end,
            canceled_at,
            provider_updated_at,
            raw_status: Some(raw_status),
        })
    }
}

impl fmt::Debug for StripeBillingProvider {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let api_key = if self.config.api_key.is_empty() {
            ""
        } else {
            "[redacted]"
        };
        let webhook_secret = if self.config.webhook_secret.is_empty() {
            ""
        } else {
            "[redacted]"
        };
        f.debug_struct("StripeBillingProvider")
            .field("environment", &self.config.environment)
            .field("merchant_country", &self.config.merchant_country)
            .field("api_base_url", &self.config.api_base_url)
            .field("api_version", &self.config.api_version)
            .field(
                "webhook_tolerance_secs",
                &self.config.webhook_tolerance_secs,
            )
            .field("timeout", &self.config.timeout)
            .field("api_key", &api_key)
            .field("webhook_secret", &webhook_secret)
            .finish_non_exhaustive()
    }
}

#[async_trait]
impl BillingProvider for StripeBillingProvider {
    fn id(&self) -> BillingProviderId {
        BillingProviderId::Stripe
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
            pix_one_time: true,
            pix_automatico: true,
            pix_manual_rebilling: false,
            free_trials: true,
            coupons: true,
            seat_quantity_pricing: true,
            metered_usage_billing: true,
            prepaid_credits: false,
            customer_portal: true,
            partial_refunds: true,
            refunds_subscription_charges: true,
            cancel_at_period_end: true,
            mid_cycle_plan_change: true,
            is_merchant_of_record: false,
            pix_tax_id_policy: self.tax_id_policy_for(self.config.merchant_country),
            webhook_has_timestamp: true,
        }
    }

    fn tax_id_policy_for(&self, merchant_country: CountryCode) -> TaxIdPolicy {
        tax_id_policy_for_country(merchant_country)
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
        let tax_policy = self.tax_id_policy_for(self.config.merchant_country);
        let explicit_tax_id = req
            .payer
            .as_ref()
            .and_then(|payer| payer.tax_id.as_deref())
            .filter(|value| !value.trim().is_empty());
        if tax_policy == TaxIdPolicy::Prohibited && explicit_tax_id.is_some() {
            return Err(BillingError::InvalidRequest(format!(
                "tax_id is prohibited for a Stripe merchant in {}",
                self.config.merchant_country
            )));
        }
        if tax_policy == TaxIdPolicy::Required
            && explicit_tax_id.is_none()
            && matches!(
                req.payment_method,
                PaymentMethodKind::PixManual | PaymentMethodKind::PixAutomatico
            )
        {
            return Err(BillingError::InvalidRequest(format!(
                "tax_id is required for Pix checkouts with a Stripe merchant in {}",
                self.config.merchant_country
            )));
        }

        let is_subscription = !matches!(req.interval, BillingInterval::OneTime);
        let mut pairs: Vec<(String, String)> = Vec::new();
        pairs.push((
            "mode".to_owned(),
            if is_subscription {
                "subscription".to_owned()
            } else {
                "payment".to_owned()
            },
        ));
        pairs.push(("success_url".to_owned(), req.success_url.clone()));
        pairs.push(("cancel_url".to_owned(), req.cancel_url.clone()));
        let is_pwyw =
            req.metadata.get("pricing_mode").map(String::as_str) == Some("pay_what_you_want");
        if req.provider_price_id.trim().is_empty() || is_pwyw {
            pairs.push((
                "line_items[0][price_data][currency]".to_owned(),
                req.amount.currency.as_str().to_owned(),
            ));
            pairs.push((
                "line_items[0][price_data][product_data][name]".to_owned(),
                req.plan_key.clone(),
            ));
            pairs.push((
                "line_items[0][price_data][unit_amount]".to_owned(),
                req.amount.minor_units.to_string(),
            ));
            if is_subscription
                && let Some((interval, count)) = stripe_recurring_interval(req.interval)
            {
                pairs.push((
                    "line_items[0][price_data][recurring][interval]".to_owned(),
                    interval.to_owned(),
                ));
                if count != "1" {
                    pairs.push((
                        "line_items[0][price_data][recurring][interval_count]".to_owned(),
                        count.to_owned(),
                    ));
                }
            }
        } else {
            pairs.push((
                "line_items[0][price]".to_owned(),
                req.provider_price_id.clone(),
            ));
        }
        pairs.push(("line_items[0][quantity]".to_owned(), "1".to_owned()));

        match req.payment_method {
            PaymentMethodKind::Card => {}
            PaymentMethodKind::PixManual => {
                if req.amount.currency != CurrencyCode::BRL {
                    return Err(BillingError::InvalidRequest(
                        "Stripe Pix checkouts require BRL currency".to_owned(),
                    ));
                }
                pairs.push(("payment_method_types[0]".to_owned(), "pix".to_owned()));
                pairs.push((
                    "payment_method_options[pix][expires_after_seconds]".to_owned(),
                    "14400".to_owned(),
                ));
            }
            PaymentMethodKind::PixAutomatico => {
                if req.amount.currency != CurrencyCode::BRL {
                    return Err(BillingError::InvalidRequest(
                        "Stripe Pix checkouts require BRL currency".to_owned(),
                    ));
                }
                pairs.push(("payment_method_types[0]".to_owned(), "pix".to_owned()));
            }
            PaymentMethodKind::Boleto => {
                return Err(BillingError::UnsupportedCapability("boleto"));
            }
            PaymentMethodKind::Other => {
                return Err(BillingError::UnsupportedCapability("other_payment_method"));
            }
        }

        let mut metadata = req.metadata.clone();
        metadata.insert("account_id".to_owned(), req.account_id.to_string());
        metadata.insert("plan_key".to_owned(), req.plan_key.clone());
        for (key, value) in &metadata {
            pairs.push((format!("metadata[{key}]"), value.clone()));
        }
        if is_subscription {
            for (key, value) in &metadata {
                pairs.push((format!("subscription_data[metadata][{key}]"), value.clone()));
            }
            if let Some(days) = req.trial_days
                && days > 0
            {
                pairs.push((
                    "subscription_data[trial_period_days]".to_owned(),
                    days.to_string(),
                ));
            }
        }

        let idempotency_key = req
            .correlation_id
            .as_deref()
            .map(str::trim)
            .filter(|key| !key.is_empty())
            .map(str::to_owned)
            .unwrap_or_else(|| Uuid::now_v7().to_string());
        let value = self
            .send_json(
                Method::POST,
                "/v1/checkout/sessions",
                Some(&pairs),
                Some(&idempotency_key),
            )
            .await?;
        self.parse_checkout_session(&value, req.amount)
    }

    async fn cancel_subscription(
        &self,
        req: CancelSubscriptionRequest,
    ) -> Result<CanonicalSubscription, BillingError> {
        let encoded = encode_path_segment_checked(&req.provider_subscription_id)?;
        let path = format!("/v1/subscriptions/{encoded}");
        let value = if req.at_period_end {
            let pairs = vec![("cancel_at_period_end".to_owned(), "true".to_owned())];
            let idempotency_key = Uuid::now_v7().to_string();
            self.send_json(Method::POST, &path, Some(&pairs), Some(&idempotency_key))
                .await?
        } else {
            self.send_json(Method::DELETE, &path, None, None).await?
        };
        self.parse_subscription(&value)
    }

    async fn verify_webhook(
        &self,
        headers: &http::HeaderMap,
        raw_body: &[u8],
    ) -> Result<BillingWebhookEvent, WebhookError> {
        let now_unix = jiff::Timestamp::now().as_second();
        verify_stripe_webhook_at(
            headers,
            raw_body,
            &self.config.webhook_secret,
            self.config.environment,
            self.config.webhook_tolerance_secs,
            now_unix,
        )
    }

    async fn reconcile_payment(
        &self,
        provider_payment_id: &str,
    ) -> Result<CanonicalPayment, BillingError> {
        let trimmed = provider_payment_id.trim();
        let encoded = encode_path_segment_checked(trimmed)?;
        let (path, is_checkout_session) = if trimmed.starts_with("cs_") {
            (format!("/v1/checkout/sessions/{encoded}"), true)
        } else if trimmed.starts_with("pi_") {
            (format!("/v1/payment_intents/{encoded}"), false)
        } else if trimmed.starts_with("ch_") {
            (format!("/v1/charges/{encoded}"), false)
        } else {
            return Err(BillingError::InvalidRequest(
                "provider_payment_id must start with `cs_`, `pi_`, or `ch_`".to_owned(),
            ));
        };
        let value = self.send_json(Method::GET, &path, None, None).await?;
        self.parse_payment(&value, is_checkout_session)
    }

    async fn reconcile_subscription(
        &self,
        provider_subscription_id: &str,
    ) -> Result<CanonicalSubscription, BillingError> {
        let encoded = encode_path_segment_checked(provider_subscription_id)?;
        let path = format!("/v1/subscriptions/{encoded}");
        let value = self.send_json(Method::GET, &path, None, None).await?;
        self.parse_subscription(&value)
    }

    async fn refund_payment(&self, req: RefundRequest) -> Result<CanonicalRefund, BillingError> {
        if req.provider_payment_id.trim().is_empty() {
            return Err(BillingError::InvalidRequest(
                "provider_payment_id must not be empty".to_owned(),
            ));
        }
        if let Some(amount) = req.amount {
            if amount.minor_units <= 0 {
                return Err(BillingError::InvalidRequest(
                    "refund amount must be greater than zero".to_owned(),
                ));
            }
            validate_request_amount(amount, "refund amount")?;
        }

        let payment_id = req.provider_payment_id.trim();
        let mut pairs: Vec<(String, String)> = Vec::new();
        if payment_id.starts_with("ch_") {
            pairs.push(("charge".to_owned(), payment_id.to_owned()));
        } else if payment_id.starts_with("pi_") {
            pairs.push(("payment_intent".to_owned(), payment_id.to_owned()));
        } else if payment_id.starts_with("cs_") {
            let encoded = encode_path_segment_checked(payment_id)?;
            let path = format!("/v1/checkout/sessions/{encoded}");
            let session = self.send_json(Method::GET, &path, None, None).await?;
            let payment_intent = field_id(session.get("payment_intent")).ok_or_else(|| {
                BillingError::InvalidRequest(format!(
                    "checkout session `{payment_id}` has no payment_intent to refund"
                ))
            })?;
            if !payment_intent.starts_with("pi_") {
                return Err(BillingError::InvalidRequest(format!(
                    "checkout session `{payment_id}` returned an invalid payment_intent"
                )));
            }
            pairs.push(("payment_intent".to_owned(), payment_intent));
        } else {
            return Err(BillingError::InvalidRequest(
                "provider_payment_id must start with `pi_`, `ch_`, or `cs_`".to_owned(),
            ));
        }
        if let Some(amount) = req.amount {
            pairs.push(("amount".to_owned(), amount.minor_units.to_string()));
        }
        if let Some(reason) = req
            .reason
            .as_deref()
            .map(str::trim)
            .filter(|reason| !reason.is_empty())
        {
            pairs.push(("reason".to_owned(), reason.to_owned()));
        }
        let idempotency_key = req
            .idempotency_key
            .as_deref()
            .map(str::trim)
            .filter(|key| !key.is_empty())
            .map(str::to_owned)
            .unwrap_or_else(|| Uuid::now_v7().to_string());
        let value = self
            .send_json(
                Method::POST,
                "/v1/refunds",
                Some(&pairs),
                Some(&idempotency_key),
            )
            .await?;
        self.parse_refund(&value, payment_id)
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
        let pairs = vec![
            ("customer".to_owned(), req.provider_customer_id.clone()),
            ("return_url".to_owned(), req.return_url.clone()),
        ];
        let idempotency_key = Uuid::now_v7().to_string();
        let value = self
            .send_json(
                Method::POST,
                "/v1/billing_portal/sessions",
                Some(&pairs),
                Some(&idempotency_key),
            )
            .await?;
        let url = self.require_str(&value, "url")?.to_owned();
        let expires_at = self.opt_timestamp(&value, "expires_at")?;
        Ok(PortalSession { url, expires_at })
    }
}

fn stripe_recurring_interval(interval: BillingInterval) -> Option<(&'static str, &'static str)> {
    match interval {
        BillingInterval::Weekly => Some(("week", "1")),
        BillingInterval::Monthly => Some(("month", "1")),
        BillingInterval::Quarterly => Some(("month", "3")),
        BillingInterval::Semiannually => Some(("month", "6")),
        BillingInterval::Annually => Some(("year", "1")),
        BillingInterval::OneTime => None,
    }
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

fn tax_id_policy_for_country(country: CountryCode) -> TaxIdPolicy {
    if country == CountryCode::US {
        TaxIdPolicy::Required
    } else if country == CountryCode::BR {
        TaxIdPolicy::Optional
    } else {
        TaxIdPolicy::Prohibited
    }
}

fn field_id(value: Option<&Value>) -> Option<String> {
    match value {
        Some(Value::String(raw)) if !raw.trim().is_empty() => Some(raw.clone()),
        Some(Value::Object(map)) => map
            .get("id")
            .and_then(Value::as_str)
            .filter(|raw| !raw.trim().is_empty())
            .map(str::to_owned),
        _ => None,
    }
}

fn normalize_token(raw: &str) -> String {
    raw.trim().to_ascii_lowercase().replace('-', "_")
}

fn detect_payment_method_kind(
    value: &Value,
    metadata: Option<&serde_json::Map<String, Value>>,
) -> PaymentMethodKind {
    let mut candidates: Vec<String> = Vec::new();
    for key in [
        "payment_method_kind",
        "payment_method",
        "payment_method_type",
    ] {
        if let Some(raw) = metadata
            .and_then(|map| map.get(key))
            .and_then(Value::as_str)
        {
            candidates.push(normalize_token(raw));
        }
        if let Some(raw) = value.get(key).and_then(Value::as_str) {
            candidates.push(normalize_token(raw));
        }
    }
    for pointer in [
        "/payment_method_types",
        "/payment_settings/payment_method_types",
    ] {
        if let Some(types) = value.pointer(pointer).and_then(Value::as_array) {
            for item in types {
                if let Some(raw) = item.as_str() {
                    candidates.push(normalize_token(raw));
                }
            }
        }
    }
    for pointer in [
        "/payment_settings/payment_method_options",
        "/payment_method_options",
    ] {
        if let Some(options) = value.pointer(pointer).and_then(Value::as_object) {
            for key in options.keys() {
                candidates.push(normalize_token(key));
            }
        }
    }
    if let Some(raw) = value
        .pointer("/default_payment_method/type")
        .and_then(Value::as_str)
    {
        candidates.push(normalize_token(raw));
    }

    let has = |needle: &str| candidates.iter().any(|candidate| candidate == needle);
    if has("pix_automatico") || has("pix_automatic") || has("pix_recurring") {
        PaymentMethodKind::PixAutomatico
    } else if has("pix_manual") || has("pix_one_time") {
        PaymentMethodKind::PixManual
    } else if has("pix") {
        PaymentMethodKind::PixAutomatico
    } else if has("card") {
        PaymentMethodKind::Card
    } else if has("boleto") {
        PaymentMethodKind::Boleto
    } else {
        PaymentMethodKind::Other
    }
}

fn map_stripe_interval(interval: &str, count: i64) -> Option<BillingInterval> {
    match interval {
        "day" if count == 7 => Some(BillingInterval::Weekly),
        "week" => Some(BillingInterval::Weekly),
        "month" => Some(match count {
            3 => BillingInterval::Quarterly,
            6 => BillingInterval::Semiannually,
            12 => BillingInterval::Annually,
            _ => BillingInterval::Monthly,
        }),
        "year" => Some(BillingInterval::Annually),
        _ => None,
    }
}

fn parse_named_interval(interval: &str) -> Option<BillingInterval> {
    match interval.trim().to_ascii_lowercase().as_str() {
        "one_time" => Some(BillingInterval::OneTime),
        "weekly" => Some(BillingInterval::Weekly),
        "monthly" => Some(BillingInterval::Monthly),
        "quarterly" => Some(BillingInterval::Quarterly),
        "semiannually" | "semiannual" => Some(BillingInterval::Semiannually),
        "annually" | "annual" | "yearly" => Some(BillingInterval::Annually),
        _ => None,
    }
}
