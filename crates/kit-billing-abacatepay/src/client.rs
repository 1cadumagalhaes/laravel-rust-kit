//! Typed AbacatePay API v2 HTTP client implementing
//! [`kit_core::billing::BillingProvider`].

use std::collections::BTreeMap;
use std::fmt;

use async_trait::async_trait;
use http::{HeaderMap, Method};
use kit_core::billing::{
    BillingEnvironment, BillingError, BillingInterval, BillingProvider, BillingProviderId,
    BillingWebhookEvent, CancelSubscriptionRequest, CanonicalPayment, CanonicalRefund,
    CanonicalSubscription, CheckoutSession, CountryCode, CreateCheckoutRequest, CurrencyCode,
    Money, PaymentKind, PaymentMethodKind, PaymentStatus, PortalRequest, PortalSession,
    ProviderCapabilities, RefundRequest, SubscriptionStatus, TaxIdPolicy, WebhookError,
};
use kit_core::i18n::IsoDateTime;
use kit_core::tenancy::AccountId;
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::config::AbacatePayConfig;
use crate::payer::{AbacateCustomerInput, normalize_and_validate_tax_id};
use crate::webhook::verify_webhook;

/// Largest integer that round-trips through IEEE-754 JSON numbers.
const MAX_SAFE_CENTAVOS: i64 = 9_007_199_254_740_991;

const QUERY_VALUE_ENCODE_SET: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'_')
    .remove(b'.')
    .remove(b'~');

const ERROR_MESSAGE_LIMIT: usize = 512;

/// Typed AbacatePay v2 response envelope: `{ "data", "success", "error" }`.
///
/// AbacatePay returns HTTP 200 with `success: false` for business errors, so
/// callers check `success` and `error` even on a 2xx status.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct AbacateEnvelope<T> {
    /// Response payload, present when `success` is `true`.
    pub data: Option<T>,
    /// Whether AbacatePay accepted the request.
    #[serde(default)]
    pub success: bool,
    /// Provider error payload (object or string) when the request failed.
    pub error: Option<serde_json::Value>,
}

/// AbacatePay API v2 billing provider.
pub struct AbacatePayBillingProvider {
    config: AbacatePayConfig,
    http: reqwest::Client,
    base_url: String,
}

impl fmt::Debug for AbacatePayBillingProvider {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AbacatePayBillingProvider")
            .field("config", &self.config)
            .field("base_url", &self.base_url)
            .finish()
    }
}

impl AbacatePayBillingProvider {
    /// Create a provider from configuration, building a rustls-backed HTTP client.
    ///
    /// # Errors
    ///
    /// Returns [`BillingError::InvalidRequest`] when the configuration is
    /// invalid and [`BillingError::Provider`] when the HTTP client cannot be
    /// built.
    pub fn new(config: AbacatePayConfig) -> Result<Self, BillingError> {
        config.validate()?;
        let http = reqwest::Client::builder()
            .timeout(config.timeout)
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|error| BillingError::Provider {
                status: None,
                message: format!("failed to build AbacatePay HTTP client: {error}"),
            })?;
        let base_url = config.api_base_url.trim_end_matches('/').to_owned();
        Ok(Self {
            config,
            http,
            base_url,
        })
    }

    fn request(&self, method: Method, path: &str) -> reqwest::RequestBuilder {
        self.http
            .request(method, format!("{}{}", self.base_url, path))
            .bearer_auth(&self.config.api_key)
            .header(reqwest::header::ACCEPT, "application/json")
    }

    async fn execute<T: DeserializeOwned>(
        &self,
        builder: reqwest::RequestBuilder,
    ) -> Result<T, BillingError> {
        let response = builder
            .send()
            .await
            .map_err(|error| BillingError::Provider {
                status: None,
                message: self.redact(&format!("AbacatePay request failed: {error}")),
            })?;
        let status = response.status().as_u16();
        let body = response
            .bytes()
            .await
            .map_err(|error| BillingError::Provider {
                status: Some(status),
                message: self.redact(&format!("failed to read AbacatePay response body: {error}")),
            })?;
        self.decode_envelope(status, &body)
    }

    fn decode_envelope<T: DeserializeOwned>(
        &self,
        status: u16,
        body: &[u8],
    ) -> Result<T, BillingError> {
        let parsed = serde_json::from_slice::<AbacateEnvelope<T>>(body);
        let parse_error = parsed.as_ref().err().map(ToString::to_string);
        let envelope = parsed.ok();

        let fallback = if body.is_empty() {
            format!("AbacatePay returned HTTP {status} with an empty body")
        } else {
            String::from_utf8_lossy(body).trim().to_owned()
        };
        let raw_message = error_message(
            envelope.as_ref().and_then(|value| value.error.as_ref()),
            &fallback,
        );
        let message = truncate_message(&self.redact(&raw_message));

        match status {
            404 => return Err(BillingError::NotFound(message)),
            429 => return Err(BillingError::RateLimited),
            400 | 422 => return Err(BillingError::InvalidRequest(message)),
            _ => {}
        }
        if !(200..300).contains(&status) {
            return Err(BillingError::Provider {
                status: Some(status),
                message,
            });
        }

        let Some(envelope) = envelope else {
            let detail = parse_error.unwrap_or_else(|| "invalid JSON".to_owned());
            return Err(BillingError::Provider {
                status: Some(status),
                message: self.redact(&format!("invalid AbacatePay envelope: {detail}")),
            });
        };
        if !envelope.success || envelope.error.is_some() {
            return Err(BillingError::Provider {
                status: Some(status),
                message,
            });
        }
        envelope.data.ok_or_else(|| BillingError::Provider {
            status: Some(status),
            message: "AbacatePay response is missing `data`".to_owned(),
        })
    }

    fn redact(&self, message: &str) -> String {
        let mut redacted = message.to_owned();
        for secret in [
            &self.config.api_key,
            &self.config.webhook_secret,
            &self.config.webhook_public_key,
        ] {
            if !secret.is_empty() {
                redacted = redacted.replace(secret.as_str(), "[redacted]");
            }
        }
        redacted
    }

    fn to_checkout_session(
        &self,
        data: CheckoutData,
        requested_amount_cents: i64,
    ) -> Result<CheckoutSession, BillingError> {
        let external_id = data.id.trim().to_owned();
        if external_id.is_empty() {
            return Err(BillingError::Provider {
                status: None,
                message: "AbacatePay checkout response is missing `id`".to_owned(),
            });
        }
        let amount = validated_brl_money(
            data.amount.unwrap_or(requested_amount_cents),
            data.currency.as_deref(),
        )?;
        let url = data
            .url
            .filter(|value| !value.trim().is_empty())
            .ok_or_else(|| BillingError::Provider {
                status: None,
                message: "AbacatePay checkout response is missing `url`".to_owned(),
            })?;
        Ok(CheckoutSession {
            provider: BillingProviderId::AbacatePay,
            environment: self.config.environment,
            external_id,
            url,
            client_secret: None,
            qr_code: data.br_code.filter(|value| !value.trim().is_empty()),
            amount,
            expires_at: parse_datetime(data.expires_at.as_deref()),
            raw_status: data.status.filter(|value| !value.trim().is_empty()),
        })
    }

    fn to_transparent_session(
        &self,
        data: CheckoutData,
        requested_amount_cents: i64,
    ) -> Result<CheckoutSession, BillingError> {
        let external_id = data.id.trim().to_owned();
        if external_id.is_empty() {
            return Err(BillingError::Provider {
                status: None,
                message: "AbacatePay transparent checkout response is missing `id`".to_owned(),
            });
        }
        let amount = validated_brl_money(
            data.amount.unwrap_or(requested_amount_cents),
            data.currency.as_deref(),
        )?;
        let qr_code = data.br_code.filter(|value| !value.trim().is_empty());
        let url = data
            .url
            .filter(|value| !value.trim().is_empty())
            .or_else(|| qr_code.clone())
            .ok_or_else(|| BillingError::Provider {
                status: None,
                message: "AbacatePay transparent checkout response is missing `url` and `brCode`"
                    .to_owned(),
            })?;
        Ok(CheckoutSession {
            provider: BillingProviderId::AbacatePay,
            environment: self.config.environment,
            external_id,
            url,
            client_secret: None,
            qr_code,
            amount,
            expires_at: parse_datetime(data.expires_at.as_deref()),
            raw_status: data.status.filter(|value| !value.trim().is_empty()),
        })
    }

    fn to_canonical_payment(
        &self,
        data: PaymentData,
        fallback_id: &str,
    ) -> Result<CanonicalPayment, BillingError> {
        let payment_id = data
            .id
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_owned)
            .unwrap_or_else(|| fallback_id.trim().to_owned());
        if payment_id.is_empty() {
            return Err(BillingError::InvalidRequest(
                "provider_payment_id must not be empty".to_owned(),
            ));
        }
        let raw_status = data.status.trim().to_owned();
        if raw_status.is_empty() {
            return Err(BillingError::Provider {
                status: None,
                message: "AbacatePay payment response is missing `status`".to_owned(),
            });
        }
        let amount_cents = data.amount.ok_or_else(|| BillingError::Provider {
            status: None,
            message: "AbacatePay payment response is missing `amount`".to_owned(),
        })?;
        let currency = data.currency.as_deref();
        let amount = validated_brl_money(amount_cents, currency)?;
        let refunded_amount = validated_brl_money(data.refunded_amount.unwrap_or(0), currency)?;
        let metadata = data.metadata.as_ref();
        let provider_subscription_id = non_empty_owned(data.subscription_id);
        let kind = if provider_subscription_id.is_some() {
            PaymentKind::SubscriptionCycle
        } else {
            PaymentKind::OneTime
        };
        Ok(CanonicalPayment {
            provider: BillingProviderId::AbacatePay,
            environment: self.config.environment,
            provider_payment_id: payment_id,
            provider_subscription_id,
            provider_customer_id: non_empty_owned(data.customer_id),
            account_id: metadata_account_id(metadata),
            kind,
            status: map_payment_status(&raw_status),
            amount,
            refunded_amount,
            correlation_id: non_empty_owned(data.external_id),
            paid_at: parse_datetime(data.paid_at.as_deref()),
            expires_at: parse_datetime(data.expires_at.as_deref()),
            provider_updated_at: parse_datetime(
                data.updated_at.as_deref().or(data.created_at.as_deref()),
            ),
            raw_status: Some(raw_status),
        })
    }

    fn to_canonical_subscription(
        &self,
        data: SubscriptionData,
        fallback_id: Option<&str>,
    ) -> Result<CanonicalSubscription, BillingError> {
        let subscription_id = data
            .id
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_owned)
            .or_else(|| fallback_id.map(str::to_owned))
            .filter(|value| !value.is_empty())
            .ok_or_else(|| BillingError::Provider {
                status: None,
                message: "AbacatePay subscription response is missing `id`".to_owned(),
            })?;
        let raw_status = data.status.trim().to_owned();
        if raw_status.is_empty() {
            return Err(BillingError::Provider {
                status: None,
                message: "AbacatePay subscription response is missing `status`".to_owned(),
            });
        }
        let amount_cents = data.amount.ok_or_else(|| BillingError::Provider {
            status: None,
            message: "AbacatePay subscription response is missing `amount`".to_owned(),
        })?;
        let amount = validated_brl_money(amount_cents, data.currency.as_deref())?;
        let metadata = data.metadata.as_ref();
        let payment_method_kind = data
            .method
            .as_deref()
            .or_else(|| {
                data.methods
                    .as_ref()
                    .and_then(|methods| methods.first().map(String::as_str))
            })
            .map(map_payment_method)
            .unwrap_or(PaymentMethodKind::Other);
        let interval = data
            .frequency
            .as_deref()
            .map(map_frequency)
            .unwrap_or(BillingInterval::Monthly);
        Ok(CanonicalSubscription {
            provider: BillingProviderId::AbacatePay,
            environment: self.config.environment,
            provider_subscription_id: subscription_id,
            provider_customer_id: non_empty_owned(data.customer_id),
            account_id: metadata_account_id(metadata),
            plan_key: metadata_str(metadata, "plan_key").map(str::to_owned),
            provider_price_id: metadata_str(metadata, "provider_price_id").map(str::to_owned),
            status: map_subscription_status(&raw_status),
            payment_method_kind,
            amount,
            interval,
            trial_ends_at: parse_datetime(data.trial_ends_at.as_deref()),
            current_period_start: parse_datetime(data.current_period_start.as_deref()),
            current_period_end: parse_datetime(data.current_period_end.as_deref()),
            cancel_at_period_end: false,
            canceled_at: parse_datetime(data.canceled_at.as_deref()),
            provider_updated_at: parse_datetime(
                data.updated_at.as_deref().or(data.created_at.as_deref()),
            ),
            raw_status: Some(raw_status),
        })
    }

    fn to_canonical_refund(
        &self,
        data: &RefundData,
        fallback_payment_id: &str,
    ) -> Result<CanonicalRefund, BillingError> {
        let refund_id = data
            .id
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_owned)
            .unwrap_or_else(|| fallback_payment_id.trim().to_owned());
        let amount_cents =
            data.refunded_amount
                .or(data.amount)
                .ok_or_else(|| BillingError::Provider {
                    status: None,
                    message: "AbacatePay refund response is missing `amount`".to_owned(),
                })?;
        let amount = validated_brl_money(amount_cents, data.currency.as_deref())?;
        let raw_status = data
            .status
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_owned);
        let status = match raw_status.as_deref() {
            Some(raw) => map_refund_status(raw).map_err(|_| BillingError::Provider {
                status: None,
                message: truncate_message(&format!(
                    "unknown AbacatePay refund status `{}`",
                    self.redact(raw)
                )),
            })?,
            None => PaymentStatus::RefundPending,
        };
        Ok(CanonicalRefund {
            provider: BillingProviderId::AbacatePay,
            environment: self.config.environment,
            provider_refund_id: refund_id,
            provider_payment_id: fallback_payment_id.to_owned(),
            amount,
            status,
            created_at: parse_datetime(data.created_at.as_deref()),
            raw_status,
        })
    }
}

#[async_trait]
impl BillingProvider for AbacatePayBillingProvider {
    fn id(&self) -> BillingProviderId {
        BillingProviderId::AbacatePay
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
            seat_quantity_pricing: false,
            metered_usage_billing: false,
            prepaid_credits: false,
            customer_portal: false,
            partial_refunds: false,
            refunds_subscription_charges: false,
            cancel_at_period_end: false,
            mid_cycle_plan_change: false,
            is_merchant_of_record: false,
            pix_tax_id_policy: TaxIdPolicy::Required,
            webhook_has_timestamp: false,
        }
    }

    fn capabilities_for_method(&self, method: PaymentMethodKind) -> ProviderCapabilities {
        let mut capabilities = self.capabilities();
        if method == PaymentMethodKind::PixAutomatico {
            capabilities.free_trials = false;
            capabilities.coupons = false;
            capabilities.metered_usage_billing = false;
            capabilities.mid_cycle_plan_change = false;
            capabilities.cancel_at_period_end = false;
        }
        capabilities
    }

    fn tax_id_policy_for(&self, _merchant_country: CountryCode) -> TaxIdPolicy {
        TaxIdPolicy::Required
    }

    async fn create_checkout(
        &self,
        req: CreateCheckoutRequest,
    ) -> Result<CheckoutSession, BillingError> {
        validate_brl_amount(req.amount)?;
        if req.amount.minor_units == 0 {
            return Err(BillingError::InvalidRequest(
                "checkout amount must be greater than zero".to_owned(),
            ));
        }

        if req.payment_method == PaymentMethodKind::PixAutomatico
            && req.trial_days.is_some_and(|days| days > 0)
        {
            return Err(BillingError::UnsupportedCapability("free_trials"));
        }

        let customer = match &req.payer {
            Some(payer) => Some(AbacateCustomerInput::from_payer_metadata(payer)?),
            None => None,
        };

        if matches!(
            req.payment_method,
            PaymentMethodKind::PixManual | PaymentMethodKind::PixAutomatico
        ) {
            let tax_id = req
                .payer
                .as_ref()
                .and_then(|payer| payer.tax_id.as_deref())
                .ok_or_else(|| {
                    BillingError::InvalidRequest(
                        "Pix checkout requires a payer tax_id (CPF or CNPJ)".to_owned(),
                    )
                })?;
            normalize_and_validate_tax_id(tax_id)?;
        }

        let amount_cents = req.amount.minor_units;

        if req.interval != BillingInterval::OneTime {
            let method = match req.payment_method {
                PaymentMethodKind::PixAutomatico => "PIX_AUTOMATIC",
                PaymentMethodKind::Card => "CARD",
                PaymentMethodKind::PixManual => {
                    return Err(BillingError::UnsupportedCapability("pix_manual_rebilling"));
                }
                PaymentMethodKind::Boleto | PaymentMethodKind::Other => {
                    return Err(BillingError::UnsupportedCapability("payment_method"));
                }
            };
            let customer = customer.ok_or_else(|| {
                BillingError::InvalidRequest(
                    "subscription checkout requires payer metadata".to_owned(),
                )
            })?;
            let body = SubscriptionCreateBody {
                frequency: frequency_str(req.interval),
                method,
                amount: amount_cents,
                customer,
                return_url: &req.cancel_url,
                completion_url: &req.success_url,
                external_id: req.correlation_id.as_deref(),
                metadata: request_metadata(&req),
            };
            let builder = self
                .request(Method::POST, "/subscriptions/create")
                .json(&body);
            let data: CheckoutData = self.execute(builder).await?;
            return self.to_checkout_session(data, amount_cents);
        }

        let transparent = req.payment_method == PaymentMethodKind::PixManual
            && req.metadata.get("checkout_mode").map(String::as_str) == Some("transparent");
        if transparent {
            let customer = customer.ok_or_else(|| {
                BillingError::InvalidRequest(
                    "transparent Pix checkout requires payer metadata".to_owned(),
                )
            })?;
            let body = TransparentCreateBody {
                method: "PIX",
                amount: amount_cents,
                description: format!("{} ({})", req.plan_key, req.provider_price_id),
                customer,
                external_id: req.correlation_id.as_deref(),
                metadata: request_metadata(&req),
            };
            let builder = self
                .request(Method::POST, "/transparents/create")
                .json(&body);
            let data: CheckoutData = self.execute(builder).await?;
            return self.to_transparent_session(data, amount_cents);
        }

        let method = match req.payment_method {
            PaymentMethodKind::PixManual => "PIX",
            PaymentMethodKind::Card => "CARD",
            PaymentMethodKind::PixAutomatico => {
                return Err(BillingError::InvalidRequest(
                    "Pix Automático requires a recurring interval".to_owned(),
                ));
            }
            PaymentMethodKind::Boleto | PaymentMethodKind::Other => {
                return Err(BillingError::UnsupportedCapability("payment_method"));
            }
        };
        let body = CheckoutCreateBody {
            method,
            frequency: "ONE_TIME",
            amount: amount_cents,
            customer: customer.as_ref(),
            return_url: &req.cancel_url,
            completion_url: &req.success_url,
            external_id: req.correlation_id.as_deref(),
            metadata: request_metadata(&req),
        };
        let builder = self.request(Method::POST, "/checkouts/create").json(&body);
        let data: CheckoutData = self.execute(builder).await?;
        self.to_checkout_session(data, amount_cents)
    }

    async fn cancel_subscription(
        &self,
        req: CancelSubscriptionRequest,
    ) -> Result<CanonicalSubscription, BillingError> {
        if req.at_period_end {
            return Err(BillingError::UnsupportedCapability("cancel_at_period_end"));
        }
        let subscription_id = req.provider_subscription_id.trim();
        if subscription_id.is_empty() {
            return Err(BillingError::InvalidRequest(
                "provider_subscription_id must not be empty".to_owned(),
            ));
        }
        let body = IdBody {
            id: subscription_id,
        };
        let builder = self
            .request(Method::POST, "/subscriptions/cancel")
            .json(&body);
        let data: SubscriptionData = self.execute(builder).await?;
        self.to_canonical_subscription(data, Some(subscription_id))
    }

    async fn refund_payment(&self, req: RefundRequest) -> Result<CanonicalRefund, BillingError> {
        if req.amount.is_some() {
            return Err(BillingError::UnsupportedCapability("partial_refunds"));
        }
        let payment_id = req.provider_payment_id.trim();
        if payment_id.is_empty() {
            return Err(BillingError::InvalidRequest(
                "provider_payment_id must not be empty".to_owned(),
            ));
        }
        let path = if payment_id.starts_with("pix_char_") {
            "/transparents/refund"
        } else {
            "/checkouts/refund"
        };
        let body = IdBody { id: payment_id };
        let builder = self.request(Method::POST, path).json(&body);
        let data: RefundData = self.execute(builder).await?;
        self.to_canonical_refund(&data, payment_id)
    }

    async fn create_portal_session(
        &self,
        _req: PortalRequest,
    ) -> Result<PortalSession, BillingError> {
        Err(BillingError::UnsupportedCapability("create_portal_session"))
    }

    async fn reconcile_payment(
        &self,
        provider_payment_id: &str,
    ) -> Result<CanonicalPayment, BillingError> {
        let payment_id = provider_payment_id.trim();
        if payment_id.is_empty() {
            return Err(BillingError::InvalidRequest(
                "provider_payment_id must not be empty".to_owned(),
            ));
        }
        let encoded = utf8_percent_encode(payment_id, QUERY_VALUE_ENCODE_SET);
        let path = if payment_id.starts_with("pix_char_") {
            format!("/transparents/check?id={encoded}")
        } else {
            format!("/checkouts/get?id={encoded}")
        };
        let builder = self.request(Method::GET, &path);
        let data: PaymentData = self.execute(builder).await?;
        self.to_canonical_payment(data, payment_id)
    }

    async fn reconcile_subscription(
        &self,
        provider_subscription_id: &str,
    ) -> Result<CanonicalSubscription, BillingError> {
        let subscription_id = provider_subscription_id.trim();
        if subscription_id.is_empty() {
            return Err(BillingError::InvalidRequest(
                "provider_subscription_id must not be empty".to_owned(),
            ));
        }
        let encoded = utf8_percent_encode(subscription_id, QUERY_VALUE_ENCODE_SET);
        let path = format!("/subscriptions/get?id={encoded}");
        let builder = self.request(Method::GET, &path);
        let data: SubscriptionData = self.execute(builder).await?;
        self.to_canonical_subscription(data, Some(subscription_id))
    }

    async fn verify_webhook(
        &self,
        headers: &HeaderMap,
        raw_body: &[u8],
    ) -> Result<BillingWebhookEvent, WebhookError> {
        verify_webhook(
            headers,
            raw_body,
            &self.config.webhook_secret,
            &self.config.webhook_public_key,
            self.config.environment,
        )
    }
}

fn frequency_str(interval: BillingInterval) -> &'static str {
    match interval {
        BillingInterval::Weekly => "WEEKLY",
        BillingInterval::Monthly => "MONTHLY",
        BillingInterval::Quarterly => "QUARTERLY",
        BillingInterval::Semiannually => "SEMIANNUALLY",
        BillingInterval::Annually => "ANNUALLY",
        BillingInterval::OneTime => "ONE_TIME",
    }
}

fn map_frequency(raw: &str) -> BillingInterval {
    match raw.trim().to_ascii_uppercase().as_str() {
        "WEEKLY" => BillingInterval::Weekly,
        "MONTHLY" => BillingInterval::Monthly,
        "QUARTERLY" => BillingInterval::Quarterly,
        "SEMIANNUALLY" | "SEMIANNUAL" | "SEMI_ANNUALLY" => BillingInterval::Semiannually,
        "ANNUALLY" | "ANNUAL" | "YEARLY" => BillingInterval::Annually,
        "ONE_TIME" | "ONETIME" => BillingInterval::OneTime,
        _ => BillingInterval::Monthly,
    }
}

fn map_payment_method(raw: &str) -> PaymentMethodKind {
    match raw.trim().to_ascii_uppercase().as_str() {
        "PIX_AUTOMATIC" | "PIX_AUTOMATICO" => PaymentMethodKind::PixAutomatico,
        "PIX" => PaymentMethodKind::PixManual,
        "CARD" => PaymentMethodKind::Card,
        "BOLETO" => PaymentMethodKind::Boleto,
        _ => PaymentMethodKind::Other,
    }
}

fn map_payment_status(raw: &str) -> PaymentStatus {
    match raw.trim().to_ascii_uppercase().as_str() {
        "PENDING" => PaymentStatus::Pending,
        "PROCESSING" => PaymentStatus::Processing,
        "PAID" | "COMPLETED" | "SUCCEEDED" => PaymentStatus::Succeeded,
        "EXPIRED" => PaymentStatus::Expired,
        "CANCELLED" | "CANCELED" | "FAILED" => PaymentStatus::Failed,
        "REFUNDED" => PaymentStatus::Refunded,
        "REFUND_PENDING" => PaymentStatus::RefundPending,
        "PARTIALLY_REFUNDED" => PaymentStatus::PartiallyRefunded,
        "DISPUTED" => PaymentStatus::Disputed,
        _ => PaymentStatus::Pending,
    }
}

fn map_refund_status(raw: &str) -> Result<PaymentStatus, BillingError> {
    match raw.trim().to_ascii_uppercase().as_str() {
        "PENDING" | "PROCESSING" => Ok(PaymentStatus::RefundPending),
        "REFUNDED" | "PAID" | "COMPLETED" | "SUCCEEDED" => Ok(PaymentStatus::Refunded),
        "CANCELLED" | "CANCELED" | "FAILED" => Ok(PaymentStatus::Failed),
        other => Err(BillingError::Provider {
            status: None,
            message: format!("unknown AbacatePay refund status `{other}`"),
        }),
    }
}

fn map_subscription_status(raw: &str) -> SubscriptionStatus {
    match raw.trim().to_ascii_uppercase().as_str() {
        "AWAITING_AUTHORIZATION" | "PENDING" | "CREATED" => SubscriptionStatus::AwaitingMandate,
        "TRIALING" => SubscriptionStatus::Trialing,
        "ACTIVE" => SubscriptionStatus::Active,
        "PAST_DUE" | "OVERDUE" => SubscriptionStatus::PastDue,
        "PAUSED" => SubscriptionStatus::Paused,
        "CANCELLED" | "CANCELED" => SubscriptionStatus::Canceled,
        "EXPIRED" => SubscriptionStatus::Expired,
        _ => SubscriptionStatus::Incomplete,
    }
}

fn validate_brl_amount(amount: Money) -> Result<i64, BillingError> {
    if amount.currency != CurrencyCode::BRL {
        return Err(BillingError::InvalidRequest(format!(
            "AbacatePay only supports BRL, got `{}`",
            amount.currency
        )));
    }
    if amount.minor_units < 0 {
        return Err(BillingError::InvalidRequest(
            "amount must not be negative".to_owned(),
        ));
    }
    if amount.minor_units > MAX_SAFE_CENTAVOS {
        return Err(BillingError::InvalidRequest(
            "amount exceeds the largest safe BRL centavo value".to_owned(),
        ));
    }
    Ok(amount.minor_units)
}

fn validated_brl_money(minor_units: i64, currency: Option<&str>) -> Result<Money, BillingError> {
    if let Some(code) = currency
        && !code.trim().eq_ignore_ascii_case("BRL")
    {
        return Err(BillingError::InvalidRequest(format!(
            "AbacatePay only supports BRL, got `{code}`"
        )));
    }
    validate_brl_amount(Money::new(minor_units, CurrencyCode::BRL))?;
    Ok(Money::new(minor_units, CurrencyCode::BRL))
}

fn request_metadata(req: &CreateCheckoutRequest) -> BTreeMap<String, String> {
    let mut metadata = req.metadata.clone();
    metadata.insert("account_id".to_owned(), req.account_id.to_string());
    metadata.insert("plan_key".to_owned(), req.plan_key.clone());
    metadata.insert(
        "provider_price_id".to_owned(),
        req.provider_price_id.clone(),
    );
    metadata
}

fn error_message(error: Option<&serde_json::Value>, fallback: &str) -> String {
    let extracted = error.and_then(|value| match value {
        serde_json::Value::String(text) if !text.trim().is_empty() => Some(text.trim().to_owned()),
        serde_json::Value::Object(map) => map
            .get("message")
            .and_then(serde_json::Value::as_str)
            .or_else(|| map.get("code").and_then(serde_json::Value::as_str))
            .map(str::trim)
            .filter(|text| !text.is_empty())
            .map(str::to_owned),
        _ => None,
    });
    extracted.unwrap_or_else(|| fallback.to_owned())
}

fn truncate_message(message: &str) -> String {
    message.chars().take(ERROR_MESSAGE_LIMIT).collect()
}

fn non_empty_owned(value: Option<String>) -> Option<String> {
    value
        .map(|text| text.trim().to_owned())
        .filter(|text| !text.is_empty())
}

fn metadata_str<'a>(metadata: Option<&'a serde_json::Value>, key: &str) -> Option<&'a str> {
    metadata?
        .as_object()?
        .get(key)?
        .as_str()
        .map(str::trim)
        .filter(|value| !value.is_empty())
}

fn metadata_account_id(metadata: Option<&serde_json::Value>) -> Option<AccountId> {
    metadata_str(metadata, "account_id").and_then(|value| AccountId::parse(value).ok())
}

fn parse_datetime(value: Option<&str>) -> Option<IsoDateTime> {
    let raw = value?.trim();
    if raw.is_empty() {
        return None;
    }
    IsoDateTime::parse_rfc3339(raw).ok()
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct CheckoutCreateBody<'a> {
    method: &'static str,
    frequency: &'static str,
    amount: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    customer: Option<&'a AbacateCustomerInput>,
    return_url: &'a str,
    completion_url: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    external_id: Option<&'a str>,
    metadata: BTreeMap<String, String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct SubscriptionCreateBody<'a> {
    frequency: &'static str,
    method: &'static str,
    amount: i64,
    customer: AbacateCustomerInput,
    return_url: &'a str,
    completion_url: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    external_id: Option<&'a str>,
    metadata: BTreeMap<String, String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct TransparentCreateBody<'a> {
    method: &'static str,
    amount: i64,
    description: String,
    customer: AbacateCustomerInput,
    #[serde(skip_serializing_if = "Option::is_none")]
    external_id: Option<&'a str>,
    metadata: BTreeMap<String, String>,
}

#[derive(Debug, Serialize)]
struct IdBody<'a> {
    id: &'a str,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CheckoutData {
    #[serde(default)]
    id: String,
    #[serde(default)]
    url: Option<String>,
    #[serde(default, alias = "qrCode")]
    br_code: Option<String>,
    #[serde(default)]
    amount: Option<i64>,
    #[serde(default)]
    currency: Option<String>,
    #[serde(default)]
    status: Option<String>,
    #[serde(default)]
    expires_at: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PaymentData {
    #[serde(default)]
    id: Option<String>,
    #[serde(default)]
    status: String,
    #[serde(default)]
    amount: Option<i64>,
    #[serde(default)]
    refunded_amount: Option<i64>,
    #[serde(default)]
    currency: Option<String>,
    #[serde(default)]
    customer_id: Option<String>,
    #[serde(default)]
    subscription_id: Option<String>,
    #[serde(default)]
    external_id: Option<String>,
    #[serde(default)]
    metadata: Option<serde_json::Value>,
    #[serde(default)]
    paid_at: Option<String>,
    #[serde(default)]
    expires_at: Option<String>,
    #[serde(default)]
    updated_at: Option<String>,
    #[serde(default)]
    created_at: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SubscriptionData {
    #[serde(default)]
    id: Option<String>,
    #[serde(default)]
    status: String,
    #[serde(default)]
    amount: Option<i64>,
    #[serde(default)]
    currency: Option<String>,
    #[serde(default)]
    frequency: Option<String>,
    #[serde(default)]
    method: Option<String>,
    #[serde(default)]
    methods: Option<Vec<String>>,
    #[serde(default)]
    customer_id: Option<String>,
    #[serde(default)]
    metadata: Option<serde_json::Value>,
    #[serde(default)]
    trial_ends_at: Option<String>,
    #[serde(default)]
    current_period_start: Option<String>,
    #[serde(default)]
    current_period_end: Option<String>,
    #[serde(default)]
    canceled_at: Option<String>,
    #[serde(default)]
    updated_at: Option<String>,
    #[serde(default)]
    created_at: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RefundData {
    #[serde(default)]
    id: Option<String>,
    #[serde(default)]
    status: Option<String>,
    #[serde(default)]
    amount: Option<i64>,
    #[serde(default)]
    refunded_amount: Option<i64>,
    #[serde(default)]
    currency: Option<String>,
    #[serde(default)]
    created_at: Option<String>,
}
