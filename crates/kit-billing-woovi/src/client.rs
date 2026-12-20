//! Typed Woovi (OpenPix) HTTP client implementing
//! [`kit_core::billing::BillingProvider`].

use std::fmt;
use std::time::Instant;

use async_trait::async_trait;
use http::{HeaderMap, Method};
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
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use tokio::sync::{Mutex, RwLock};

use crate::config::WooviConfig;
use crate::payer::WooviCustomerInput;
use crate::webhook::{
    OPENPIX_SIGNATURE_HEADER, WEBHOOK_SIGNATURE_HEADER, decode_rsa_signature, extract_public_keys,
    parse_verifying_key, parse_woovi_webhook, single_header, verify_authorization_header,
    verify_rsa_signature_bytes, verify_woovi_webhook_hmac,
};

/// Largest integer that round-trips through IEEE-754 JSON numbers.
pub const MAX_SAFE_CENTAVOS: i64 = 9_007_199_254_740_991;

const CHARGE_PATH: &str = "/api/v1/charge";
const SUBSCRIPTIONS_PATH: &str = "/api/v1/subscriptions";
const PUBLIC_KEYS_PATH: &str = "/api/v1/webhook/public-keys";

const ERROR_MESSAGE_LIMIT: usize = 512;
const REFUND_COMMENT_LIMIT: usize = 140;

/// RFC 3986 unreserved characters, used for path segments and query values.
const PATH_SEGMENT_ENCODE_SET: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'_')
    .remove(b'.')
    .remove(b'~');

const DEFAULT_PIX_RECURRING_JOURNEY: &str = "PAYMENT_ON_APPROVAL";
const DEFAULT_PIX_RECURRING_RETRY_POLICY: &str = "NON_PERMITED";

/// Woovi (OpenPix) billing provider.
///
/// `Debug` redacts the AppID and every webhook secret, so the provider can be
/// logged inside an application state dump.
pub struct WooviBillingProvider {
    config: WooviConfig,
    http: reqwest::Client,
    base_url: String,
    public_keys: RwLock<Option<CachedPublicKeys>>,
    key_refresh_lock: Mutex<()>,
}

#[derive(Clone)]
struct CachedPublicKeys {
    keys: Vec<String>,
    fetched_at: Instant,
}

impl fmt::Debug for WooviBillingProvider {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("WooviBillingProvider")
            .field("config", &self.config)
            .field("base_url", &self.base_url)
            .finish_non_exhaustive()
    }
}

impl WooviBillingProvider {
    /// Create a provider from configuration, building a rustls-backed HTTP client.
    ///
    /// # Errors
    ///
    /// Returns [`BillingError::InvalidRequest`] when the configuration is
    /// invalid and [`BillingError::Provider`] when the HTTP client cannot be
    /// built.
    pub fn new(config: WooviConfig) -> Result<Self, BillingError> {
        config.validate()?;
        let http = reqwest::Client::builder()
            .timeout(config.timeout)
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|error| BillingError::Provider {
                status: None,
                message: redact_with_config(
                    &config,
                    &format!("failed to build Woovi HTTP client: {error}"),
                ),
            })?;
        let base_url = config.api_base_url.trim_end_matches('/').to_owned();
        Ok(Self {
            config,
            http,
            base_url,
            public_keys: RwLock::new(None),
            key_refresh_lock: Mutex::new(()),
        })
    }

    /// The static webhook public keys configured on this adapter.
    fn static_public_keys(&self) -> Vec<String> {
        self.config
            .webhook_public_keys_pem
            .iter()
            .map(|pem| pem.trim())
            .filter(|pem| !pem.is_empty())
            .map(str::to_owned)
            .collect()
    }

    fn hmac_secret(&self) -> Option<&str> {
        self.config
            .webhook_hmac_secret
            .as_deref()
            .map(str::trim)
            .filter(|secret| !secret.is_empty())
    }

    fn request(&self, method: Method, path: &str) -> reqwest::RequestBuilder {
        // Woovi authenticates with the raw AppID: no `Bearer ` prefix.
        self.http
            .request(method, format!("{}{}", self.base_url, path))
            .header(reqwest::header::AUTHORIZATION, &self.config.app_id)
            .header(reqwest::header::ACCEPT, "application/json")
    }

    async fn send(
        &self,
        builder: reqwest::RequestBuilder,
    ) -> Result<(u16, Vec<u8>), BillingError> {
        let response = builder
            .send()
            .await
            .map_err(|error| BillingError::Provider {
                status: None,
                message: self.redact(&format!("Woovi request failed: {error}")),
            })?;
        let status = response.status().as_u16();
        let body = response
            .bytes()
            .await
            .map_err(|error| BillingError::Provider {
                status: Some(status),
                message: self.redact(&format!("failed to read Woovi response body: {error}")),
            })?;
        Ok((status, body.to_vec()))
    }

    async fn execute<T: DeserializeOwned>(
        &self,
        builder: reqwest::RequestBuilder,
        wrapper: &str,
    ) -> Result<T, BillingError> {
        let (status, body) = self.send(builder).await?;
        self.decode(status, &body, wrapper)
    }

    /// Decode a Woovi response, unwrapping the single-key envelope Woovi uses
    /// (`{"charge": {...}}`, `{"subscription": {...}}`, `{"refund": {...}}`).
    fn decode<T: DeserializeOwned>(
        &self,
        status: u16,
        body: &[u8],
        wrapper: &str,
    ) -> Result<T, BillingError> {
        let parsed = serde_json::from_slice::<serde_json::Value>(body);
        let parse_error = parsed.as_ref().err().map(ToString::to_string);
        let value = parsed.ok();

        let fallback = if body.is_empty() {
            format!("Woovi returned HTTP {status} with an empty body")
        } else {
            String::from_utf8_lossy(body).trim().to_owned()
        };
        let message = truncate_message(&self.redact(&error_message(value.as_ref(), &fallback)));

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

        let Some(mut value) = value else {
            let detail = parse_error.unwrap_or_else(|| "invalid JSON".to_owned());
            return Err(BillingError::Provider {
                status: Some(status),
                message: self.redact(&format!("invalid Woovi response: {detail}")),
            });
        };
        // Woovi occasionally answers 2xx with an error object; never treat that
        // as success.
        if value
            .get("error")
            .is_some_and(|error| !error.is_null())
        {
            return Err(BillingError::Provider {
                status: Some(status),
                message,
            });
        }
        if !wrapper.is_empty()
            && let Some(inner) = value.get(wrapper)
        {
            value = inner.clone();
        }
        serde_json::from_value(value).map_err(|error| BillingError::Provider {
            status: Some(status),
            message: self.redact(&format!("unexpected Woovi response shape: {error}")),
        })
    }

    fn redact(&self, message: &str) -> String {
        redact_with_config(&self.config, message)
    }

    /// Fetch (and cache) Woovi's webhook public keys, coalescing concurrent
    /// refreshes and enforcing `public_key_refresh_cooldown` on unscheduled
    /// rotation-triggered refreshes.
    async fn cached_public_keys(
        &self,
        refresh_if_unchanged_from: Option<Instant>,
    ) -> Result<(Vec<String>, Instant), WebhookError> {
        if refresh_if_unchanged_from.is_none() {
            let cached = self.public_keys.read().await;
            if let Some(cached) = cached.as_ref()
                && cached.fetched_at.elapsed() < self.config.public_key_cache_ttl
            {
                return Ok((cached.keys.clone(), cached.fetched_at));
            }
        }

        let _refresh_guard = self.key_refresh_lock.lock().await;
        {
            let cached = self.public_keys.read().await;
            if let Some(cached) = cached.as_ref() {
                match refresh_if_unchanged_from {
                    None if cached.fetched_at.elapsed() < self.config.public_key_cache_ttl => {
                        return Ok((cached.keys.clone(), cached.fetched_at));
                    }
                    Some(observed_at) if cached.fetched_at != observed_at => {
                        return Ok((cached.keys.clone(), cached.fetched_at));
                    }
                    Some(_)
                        if cached.fetched_at.elapsed()
                            < self.config.public_key_refresh_cooldown =>
                    {
                        return Err(WebhookError::InvalidSignature);
                    }
                    _ => {}
                }
            }
        }

        let keys = self.fetch_public_keys().await?;
        let fetched_at = Instant::now();
        tracing::debug!(
            key_count = keys.len(),
            "refreshed Woovi webhook public keys"
        );
        *self.public_keys.write().await = Some(CachedPublicKeys {
            keys: keys.clone(),
            fetched_at,
        });
        Ok((keys, fetched_at))
    }

    async fn fetch_public_keys(&self) -> Result<Vec<String>, WebhookError> {
        let builder = self.request(Method::GET, PUBLIC_KEYS_PATH);
        let response = builder.send().await.map_err(|error| {
            WebhookError::VerificationUnavailable(
                self.redact(&format!("failed to fetch Woovi webhook public keys: {error}")),
            )
        })?;
        let status = response.status().as_u16();
        if !(200..300).contains(&status) {
            return Err(WebhookError::VerificationUnavailable(format!(
                "Woovi webhook public-keys endpoint returned HTTP {status}"
            )));
        }
        let body = response.bytes().await.map_err(|error| {
            WebhookError::VerificationUnavailable(
                self.redact(&format!("failed to read Woovi webhook public keys: {error}")),
            )
        })?;
        let payload: serde_json::Value = serde_json::from_slice(&body).map_err(|_| {
            WebhookError::VerificationUnavailable(
                "Woovi webhook public-keys response is not valid JSON".to_owned(),
            )
        })?;
        let keys: Vec<String> = extract_public_keys(&payload)
            .into_iter()
            .filter(|pem| parse_verifying_key(pem).is_some())
            .collect();
        if keys.is_empty() {
            return Err(WebhookError::VerificationUnavailable(
                "Woovi returned no parseable webhook public keys".to_owned(),
            ));
        }
        Ok(keys)
    }

    /// Verify the RSA-SHA256 body signature, pre-decoding the signature first
    /// so malformed inputs never touch the cache or remote endpoint, and
    /// refreshing dynamically fetched keys at most once per cooldown window.
    async fn verify_rsa_signature(
        &self,
        raw_body: &[u8],
        signature_header: &str,
    ) -> Result<(), WebhookError> {
        let signature = decode_rsa_signature(signature_header)?;

        // Static keys are operator-managed, so a mismatch is final.
        let static_keys = self.static_public_keys();
        if !static_keys.is_empty() {
            return verify_rsa_signature_bytes(raw_body, &signature, &static_keys);
        }

        let (keys, observed_at) = self.cached_public_keys(None).await?;
        match verify_rsa_signature_bytes(raw_body, &signature, &keys) {
            Ok(()) => Ok(()),
            Err(WebhookError::InvalidSignature) => {
                let (refreshed, _) = self.cached_public_keys(Some(observed_at)).await?;
                verify_rsa_signature_bytes(raw_body, &signature, &refreshed)
            }
            Err(error) => Err(error),
        }
    }

    fn to_checkout_session_from_charge(
        &self,
        data: ChargeData,
        requested_amount_cents: i64,
    ) -> Result<CheckoutSession, BillingError> {
        let external_id = first_non_empty([
            data.id.as_deref(),
            data.correlation_id.as_deref(),
            data.identifier.as_deref(),
            data.transaction_id.as_deref(),
        ])
        .ok_or_else(|| BillingError::Provider {
            status: None,
            message: "Woovi charge response is missing an identifier".to_owned(),
        })?
        .to_owned();
        let amount = validated_brl_money(
            data.value.unwrap_or(requested_amount_cents),
            data.currency.as_deref(),
        )?;
        let url = first_owned([&data.payment_link_url, &data.br_code]).ok_or_else(|| {
            BillingError::Provider {
                status: None,
                message: "Woovi charge response is missing `paymentLinkUrl` and `brCode`"
                    .to_owned(),
            }
        })?;
        Ok(CheckoutSession {
            provider: BillingProviderId::Woovi,
            environment: self.config.environment,
            external_id,
            url,
            client_secret: None,
            qr_code: non_empty_owned(data.br_code),
            amount,
            expires_at: parse_datetime(data.expires_at.as_deref()),
            raw_status: non_empty_owned(data.status),
        })
    }

    fn to_checkout_session_from_subscription(
        &self,
        data: SubscriptionData,
        requested_amount_cents: i64,
    ) -> Result<CheckoutSession, BillingError> {
        let external_id = first_non_empty([
            data.id.as_deref(),
            data.global_id.as_deref(),
            data.correlation_id.as_deref(),
        ])
        .ok_or_else(|| BillingError::Provider {
            status: None,
            message: "Woovi subscription response is missing an identifier".to_owned(),
        })?
        .to_owned();
        let amount = validated_brl_money(
            data.value.unwrap_or(requested_amount_cents),
            data.currency.as_deref(),
        )?;
        let qr_code = data
            .pix_recurring
            .as_ref()
            .and_then(|pix_recurring| non_empty_owned(pix_recurring.emv.clone()));
        let url = non_empty_owned(data.payment_link_url).or_else(|| qr_code.clone());
        let url = url.ok_or_else(|| BillingError::Provider {
            status: None,
            message: "Woovi subscription response is missing `paymentLinkUrl` and `emv`".to_owned(),
        })?;
        Ok(CheckoutSession {
            provider: BillingProviderId::Woovi,
            environment: self.config.environment,
            external_id,
            url,
            client_secret: None,
            qr_code,
            amount,
            expires_at: parse_datetime(
                data.next_charge_at
                    .as_deref()
                    .or(data.current_period_end.as_deref()),
            ),
            raw_status: non_empty_owned(data.status),
        })
    }

    fn to_canonical_payment(
        &self,
        data: ChargeData,
        fallback_id: &str,
    ) -> Result<CanonicalPayment, BillingError> {
        let payment_id = first_non_empty([
            data.id.as_deref(),
            data.correlation_id.as_deref(),
            data.identifier.as_deref(),
            data.transaction_id.as_deref(),
        ])
        .map(str::to_owned)
        .unwrap_or_else(|| fallback_id.trim().to_owned());
        if payment_id.is_empty() {
            return Err(BillingError::InvalidRequest(
                "provider_payment_id must not be empty".to_owned(),
            ));
        }
        let raw_status = non_empty_owned(data.status).ok_or_else(|| BillingError::Provider {
            status: None,
            message: "Woovi charge response is missing `status`".to_owned(),
        })?;
        let amount_cents = data.value.ok_or_else(|| BillingError::Provider {
            status: None,
            message: "Woovi charge response is missing `value`".to_owned(),
        })?;
        let currency = data.currency.as_deref();
        let amount = validated_brl_money(amount_cents, currency)?;
        let refunded_amount = validated_brl_money(data.refunded_value.unwrap_or(0), currency)?;
        let provider_subscription_id = non_empty_owned(data.subscription_id);
        let kind = if provider_subscription_id.is_some() {
            PaymentKind::SubscriptionCycle
        } else {
            PaymentKind::OneTime
        };
        let provider_customer_id = data
            .customer
            .as_ref()
            .and_then(CustomerData::identifier);
        Ok(CanonicalPayment {
            provider: BillingProviderId::Woovi,
            environment: self.config.environment,
            provider_payment_id: payment_id,
            provider_subscription_id,
            // Only opaque customer ids; `taxID` is never read as an identifier.
            provider_customer_id,
            account_id: data
                .additional_info
                .as_deref()
                .and_then(|entries| additional_value(entries, "account_id"))
                .and_then(|value| AccountId::parse(value).ok()),
            kind,
            status: map_payment_status(&raw_status),
            amount,
            refunded_amount,
            correlation_id: non_empty_owned(data.correlation_id),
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
        let subscription_id = first_non_empty([
            data.id.as_deref(),
            data.global_id.as_deref(),
            data.correlation_id.as_deref(),
        ])
        .map(str::to_owned)
        .or_else(|| fallback_id.map(str::to_owned))
        .filter(|value| !value.is_empty())
        .ok_or_else(|| BillingError::Provider {
            status: None,
            message: "Woovi subscription response is missing an identifier".to_owned(),
        })?;
        let raw_status = non_empty_owned(data.status).ok_or_else(|| BillingError::Provider {
            status: None,
            message: "Woovi subscription response is missing `status`".to_owned(),
        })?;
        let amount_cents = data.value.ok_or_else(|| BillingError::Provider {
            status: None,
            message: "Woovi subscription response is missing `value`".to_owned(),
        })?;
        let amount = validated_brl_money(amount_cents, data.currency.as_deref())?;
        let additional_info = data.additional_info.as_deref();
        let is_pix_automatic = data
            .kind
            .as_deref()
            .map(|kind| {
                matches!(
                    kind.trim().to_ascii_uppercase().as_str(),
                    "PIX_RECURRING" | "PIX_AUTOMATIC"
                )
            })
            .unwrap_or(false)
            || data.pix_recurring.is_some();
        Ok(CanonicalSubscription {
            provider: BillingProviderId::Woovi,
            environment: self.config.environment,
            provider_subscription_id: subscription_id,
            // Only opaque customer ids; `taxID` is never read as an identifier.
            provider_customer_id: data
                .customer
                .as_ref()
                .and_then(CustomerData::identifier),
            account_id: additional_info
                .and_then(|entries| additional_value(entries, "account_id"))
                .and_then(|value| AccountId::parse(value).ok()),
            plan_key: additional_info
                .and_then(|entries| additional_value(entries, "plan_key"))
                .map(str::to_owned),
            provider_price_id: additional_info
                .and_then(|entries| additional_value(entries, "provider_price_id"))
                .map(str::to_owned),
            status: map_subscription_status(&raw_status),
            payment_method_kind: if is_pix_automatic {
                PaymentMethodKind::PixAutomatico
            } else {
                PaymentMethodKind::PixManual
            },
            amount,
            interval: match data.frequency.as_deref() {
                Some(raw) => map_frequency(raw).ok_or_else(|| BillingError::Provider {
                    status: None,
                    message: format!("unknown Woovi subscription frequency `{raw}`"),
                })?,
                None => BillingInterval::Monthly,
            },
            trial_ends_at: parse_datetime(data.trial_ends_at.as_deref()),
            current_period_start: parse_datetime(data.current_period_start.as_deref()),
            current_period_end: parse_datetime(
                data.current_period_end
                    .as_deref()
                    .or(data.next_charge_at.as_deref()),
            ),
            cancel_at_period_end: false,
            canceled_at: parse_datetime(data.canceled_at.as_deref()),
            provider_updated_at: parse_datetime(
                data.updated_at.as_deref().or(data.created_at.as_deref()),
            ),
            raw_status: Some(raw_status),
        })
    }

    /// A cancellation Woovi confirmed without returning the subscription body.
    fn cancelled_subscription(&self, provider_subscription_id: &str) -> CanonicalSubscription {
        CanonicalSubscription {
            provider: BillingProviderId::Woovi,
            environment: self.config.environment,
            provider_subscription_id: provider_subscription_id.trim().to_owned(),
            provider_customer_id: None,
            account_id: None,
            plan_key: None,
            provider_price_id: None,
            status: SubscriptionStatus::Canceled,
            payment_method_kind: PaymentMethodKind::PixManual,
            amount: Money::new(0, CurrencyCode::BRL),
            interval: BillingInterval::Monthly,
            trial_ends_at: None,
            current_period_start: None,
            current_period_end: None,
            cancel_at_period_end: false,
            canceled_at: None,
            provider_updated_at: None,
            raw_status: None,
        }
    }

    fn to_canonical_refund(
        &self,
        data: &RefundData,
        fallback_payment_id: &str,
        fallback_refund_id: &str,
        requested_amount_cents: Option<i64>,
    ) -> Result<CanonicalRefund, BillingError> {
        let refund_id = first_non_empty([
            data.id.as_deref(),
            data.correlation_id.as_deref(),
            data.end_to_end_id.as_deref(),
        ])
        .map(str::to_owned)
        .unwrap_or_else(|| fallback_refund_id.trim().to_owned());
        let amount_cents = data
            .value
            .or(requested_amount_cents)
            .ok_or_else(|| BillingError::Provider {
                status: None,
                message: "Woovi refund response is missing `value`".to_owned(),
            })?;
        let amount = validated_brl_money(amount_cents, data.currency.as_deref())?;
        let raw_status = non_empty_owned(data.status.clone());
        let status = match raw_status.as_deref() {
            Some(raw) => map_refund_status(raw).ok_or_else(|| BillingError::Provider {
                status: None,
                message: truncate_message(&format!(
                    "unknown Woovi refund status `{}`",
                    self.redact(raw)
                )),
            })?,
            None => PaymentStatus::RefundPending,
        };
        Ok(CanonicalRefund {
            provider: BillingProviderId::Woovi,
            environment: self.config.environment,
            provider_refund_id: refund_id,
            provider_payment_id: fallback_payment_id.trim().to_owned(),
            amount,
            status,
            created_at: parse_datetime(data.created_at.as_deref()),
            raw_status,
        })
    }

    async fn verify_webhook_inner(
        &self,
        headers: &HeaderMap,
        raw_body: &[u8],
    ) -> Result<BillingWebhookEvent, WebhookError> {
        if let Some(auth_header) = self
            .config
            .webhook_auth_header
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
        {
            verify_authorization_header(headers, auth_header)?;
        }

        let rsa_signature = single_header(headers, WEBHOOK_SIGNATURE_HEADER)?;
        let hmac_signature = single_header(headers, OPENPIX_SIGNATURE_HEADER)?;

        match (rsa_signature, hmac_signature) {
            (Some(rsa_signature), Some(hmac_signature)) => {
                self.verify_rsa_signature(raw_body, rsa_signature).await?;
                if self.hmac_secret().is_some() {
                    verify_woovi_webhook_hmac(raw_body, hmac_signature, self.hmac_secret())?;
                }
            }
            (Some(rsa_signature), None) => {
                // Defense in depth: if an HMAC secret is configured, stripping
                // `x-openpix-signature` must fail closed instead of bypassing it.
                if self.hmac_secret().is_some() {
                    return Err(WebhookError::InvalidSignature);
                }
                self.verify_rsa_signature(raw_body, rsa_signature).await?;
            }
            (None, Some(hmac_signature)) => {
                if !self.static_public_keys().is_empty() {
                    // Static RSA keys are configured: stripping `x-webhook-signature`
                    // must fail closed instead of downgrading to HMAC-only.
                    return Err(WebhookError::InvalidSignature);
                }
                if self.hmac_secret().is_some() {
                    verify_woovi_webhook_hmac(raw_body, hmac_signature, self.hmac_secret())?;
                } else {
                    return Err(WebhookError::MissingSecret);
                }
            }
            (None, None) => return Err(WebhookError::InvalidSignature),
        }

        parse_woovi_webhook(raw_body, self.config.environment)
    }
}

#[async_trait]
impl BillingProvider for WooviBillingProvider {
    fn id(&self) -> BillingProviderId {
        BillingProviderId::Woovi
    }

    fn environment(&self) -> BillingEnvironment {
        self.config.environment
    }

    fn capabilities(&self) -> ProviderCapabilities {
        ProviderCapabilities {
            one_time_checkout: true,
            hosted_checkout: true,
            embedded_or_qr_checkout: true,
            recurring_card: false,
            pix_one_time: true,
            pix_automatico: true,
            pix_manual_rebilling: true,
            free_trials: false,
            coupons: false,
            seat_quantity_pricing: false,
            metered_usage_billing: false,
            prepaid_credits: false,
            customer_portal: false,
            partial_refunds: true,
            refunds_subscription_charges: true,
            cancel_at_period_end: false,
            mid_cycle_plan_change: false,
            is_merchant_of_record: false,
            pix_tax_id_policy: if self.config.ensure_same_tax_id {
                TaxIdPolicy::Required
            } else {
                TaxIdPolicy::Optional
            },
            webhook_has_timestamp: false,
        }
    }

    fn capabilities_for_method(&self, method: PaymentMethodKind) -> ProviderCapabilities {
        let mut capabilities = self.capabilities();
        if method == PaymentMethodKind::PixAutomatico {
            capabilities.pix_tax_id_policy = TaxIdPolicy::Required;
        }
        capabilities
    }

    async fn create_checkout(
        &self,
        req: CreateCheckoutRequest,
    ) -> Result<CheckoutSession, BillingError> {
        // Everything below runs before the first HTTP call.
        let amount_cents = validate_brl_amount(req.amount)?;
        if amount_cents == 0 {
            return Err(BillingError::InvalidRequest(
                "checkout amount must be greater than zero".to_owned(),
            ));
        }
        if req.trial_days.is_some_and(|days| days > 0) {
            return Err(BillingError::UnsupportedCapability("free_trials"));
        }
        if matches!(
            req.payment_method,
            PaymentMethodKind::Card | PaymentMethodKind::Boleto | PaymentMethodKind::Other
        ) {
            return Err(BillingError::UnsupportedCapability("payment_method"));
        }

        let correlation_id = req
            .correlation_id
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_owned)
            .unwrap_or_else(|| uuid::Uuid::now_v7().to_string());
        let additional_info = additional_info(&req);

        if req.interval == BillingInterval::OneTime {
            if req.payment_method == PaymentMethodKind::PixAutomatico {
                return Err(BillingError::InvalidRequest(
                    "Pix Automático requires a recurring interval".to_owned(),
                ));
            }
            let customer = req
                .payer
                .as_ref()
                .map(|payer| {
                    WooviCustomerInput::from_payer_metadata(payer, self.config.ensure_same_tax_id)
                })
                .transpose()?;
            let body = ChargeCreateBody {
                correlation_id: &correlation_id,
                value: amount_cents,
                customer: customer.as_ref(),
                ensure_same_tax_id: self.config.ensure_same_tax_id,
                additional_info,
                expires_in: expires_in(&req)?,
            };
            let builder = self.request(Method::POST, CHARGE_PATH).json(&body);
            let data: ChargeData = self.execute(builder, "charge").await?;
            return self.to_checkout_session_from_charge(data, amount_cents);
        }

        let is_pix_automatic = req.payment_method == PaymentMethodKind::PixAutomatico;
        let require_tax_id = is_pix_automatic || self.config.ensure_same_tax_id;
        let customer = req
            .payer
            .as_ref()
            .map(|payer| WooviCustomerInput::from_payer_metadata(payer, require_tax_id))
            .transpose()?
            .ok_or_else(|| {
                BillingError::InvalidRequest(
                    "recurring Pix checkout requires payer metadata".to_owned(),
                )
            })?;
        if is_pix_automatic && customer.tax_id.is_none() {
            return Err(BillingError::InvalidRequest(
                "Pix Automático requires a payer tax_id (CPF or CNPJ)".to_owned(),
            ));
        }
        let body = SubscriptionCreateBody {
            correlation_id: &correlation_id,
            value: amount_cents,
            customer: &customer,
            frequency: frequency_str(req.interval),
            kind: is_pix_automatic.then_some("PIX_RECURRING"),
            pix_recurring_options: is_pix_automatic.then(|| pix_recurring_options(&req)),
            day_generate_charge: req
                .metadata
                .get("day_generate_charge")
                .map(String::as_str)
                .map(str::trim)
                .filter(|value| !value.is_empty()),
            additional_info,
        };
        let builder = self
            .request(Method::POST, SUBSCRIPTIONS_PATH)
            .json(&body);
        let data: SubscriptionData = self.execute(builder, "subscription").await?;
        self.to_checkout_session_from_subscription(data, amount_cents)
    }

    async fn cancel_subscription(
        &self,
        req: CancelSubscriptionRequest,
    ) -> Result<CanonicalSubscription, BillingError> {
        if req.at_period_end {
            return Err(BillingError::UnsupportedCapability("cancel_at_period_end"));
        }
        let segment = validated_path_segment(&req.provider_subscription_id)?;
        let builder = self.request(
            Method::DELETE,
            &format!("{SUBSCRIPTIONS_PATH}/{segment}"),
        );
        let (status, body) = self.send(builder).await?;
        if body.is_empty() {
            if (200..300).contains(&status) {
                return Ok(self.cancelled_subscription(&req.provider_subscription_id));
            }
            return Err(BillingError::Provider {
                status: Some(status),
                message: "Woovi cancel-subscription response is empty".to_owned(),
            });
        }
        let data: SubscriptionData = self.decode(status, &body, "subscription")?;
        self.to_canonical_subscription(data, Some(req.provider_subscription_id.trim()))
    }

    async fn refund_payment(&self, req: RefundRequest) -> Result<CanonicalRefund, BillingError> {
        let segment = validated_path_segment(&req.provider_payment_id)?;
        let value = match req.amount {
            Some(amount) => Some(validate_refund_amount(amount)?),
            None => None,
        };
        let correlation_id = req
            .idempotency_key
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_owned)
            .unwrap_or_else(|| uuid::Uuid::now_v7().to_string());
        let comment = req
            .reason
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(|value| value.chars().take(REFUND_COMMENT_LIMIT).collect::<String>());
        let body = RefundCreateBody {
            correlation_id: &correlation_id,
            value,
            comment: comment.as_deref(),
        };
        let builder = self
            .request(Method::POST, &format!("{CHARGE_PATH}/{segment}/refund"))
            .json(&body);
        let data: RefundData = self.execute(builder, "refund").await?;
        self.to_canonical_refund(&data, &req.provider_payment_id, &correlation_id, value)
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
        let segment = validated_path_segment(provider_payment_id)?;
        let builder = self.request(Method::GET, &format!("{CHARGE_PATH}/{segment}"));
        let data: ChargeData = self.execute(builder, "charge").await?;
        self.to_canonical_payment(data, provider_payment_id.trim())
    }

    async fn reconcile_subscription(
        &self,
        provider_subscription_id: &str,
    ) -> Result<CanonicalSubscription, BillingError> {
        let segment = validated_path_segment(provider_subscription_id)?;
        let builder = self.request(Method::GET, &format!("{SUBSCRIPTIONS_PATH}/{segment}"));
        let data: SubscriptionData = self.execute(builder, "subscription").await?;
        self.to_canonical_subscription(data, Some(provider_subscription_id.trim()))
    }

    async fn verify_webhook(
        &self,
        headers: &HeaderMap,
        raw_body: &[u8],
    ) -> Result<BillingWebhookEvent, WebhookError> {
        self.verify_webhook_inner(headers, raw_body).await
    }
}

fn frequency_str(interval: BillingInterval) -> &'static str {
    match interval {
        BillingInterval::Weekly => "WEEKLY",
        BillingInterval::Monthly => "MONTHLY",
        BillingInterval::Quarterly => "QUARTERLY",
        BillingInterval::Semiannually => "SEMIANNUALLY",
        BillingInterval::Annually => "ANNUALLY",
        // Woovi has no one-time subscription frequency; the caller is expected
        // to use `/api/v1/charge`, so monthly is the safe recurrence default.
        BillingInterval::OneTime => "MONTHLY",
    }
}

fn validate_brl_amount(amount: Money) -> Result<i64, BillingError> {
    if amount.currency != CurrencyCode::BRL {
        return Err(BillingError::InvalidRequest(format!(
            "Woovi only supports BRL, got `{}`",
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

fn validate_refund_amount(amount: Money) -> Result<i64, BillingError> {
    if amount.currency != CurrencyCode::BRL {
        return Err(BillingError::InvalidRequest(format!(
            "Woovi only supports BRL, got `{}`",
            amount.currency
        )));
    }
    if amount.minor_units <= 0 || amount.minor_units > MAX_SAFE_CENTAVOS {
        return Err(BillingError::InvalidRequest(
            "refund amount must be a positive number of BRL centavos".to_owned(),
        ));
    }
    Ok(amount.minor_units)
}

fn validated_brl_money(minor_units: i64, currency: Option<&str>) -> Result<Money, BillingError> {
    if let Some(code) = currency
        && !code.trim().eq_ignore_ascii_case("BRL")
    {
        return Err(BillingError::InvalidRequest(format!(
            "Woovi only supports BRL, got `{code}`"
        )));
    }
    if !(0..=MAX_SAFE_CENTAVOS).contains(&minor_units) {
        return Err(BillingError::InvalidRequest(
            "provider amount is outside the safe BRL centavo range".to_owned(),
        ));
    }
    Ok(Money::new(minor_units, CurrencyCode::BRL))
}

/// Build `additionalInfo` entries: our attribution keys first, then caller metadata.
fn additional_info(req: &CreateCheckoutRequest) -> Vec<AdditionalInfo> {
    let mut entries = Vec::with_capacity(3 + req.metadata.len());
    entries.push(AdditionalInfo {
        key: "account_id".to_owned(),
        value: req.account_id.to_string(),
    });
    entries.push(AdditionalInfo {
        key: "plan_key".to_owned(),
        value: req.plan_key.clone(),
    });
    entries.push(AdditionalInfo {
        key: "provider_price_id".to_owned(),
        value: req.provider_price_id.clone(),
    });
    for (key, value) in &req.metadata {
        // Never allow caller metadata to duplicate or override authoritative
        // attribution keys.
        if key.eq_ignore_ascii_case("account_id")
            || key.eq_ignore_ascii_case("plan_key")
            || key.eq_ignore_ascii_case("provider_price_id")
        {
            continue;
        }
        entries.push(AdditionalInfo {
            key: key.clone(),
            value: value.clone(),
        });
    }
    entries
}

fn additional_value<'a>(entries: &'a [AdditionalInfo], key: &str) -> Option<&'a str> {
    entries
        .iter()
        .find(|entry| entry.key == key)
        .map(|entry| entry.value.trim())
        .filter(|value| !value.is_empty())
}

fn pix_recurring_options(req: &CreateCheckoutRequest) -> PixRecurringOptions {
    let journey = req
        .metadata
        .get("pix_recurring_journey")
        .map(String::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or(DEFAULT_PIX_RECURRING_JOURNEY);
    let retry_policy = req
        .metadata
        .get("pix_recurring_retry_policy")
        .map(String::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or(DEFAULT_PIX_RECURRING_RETRY_POLICY);
    PixRecurringOptions {
        journey: journey.to_owned(),
        retry_policy: retry_policy.to_owned(),
    }
}

fn is_false(value: &bool) -> bool {
    !*value
}

fn expires_in(req: &CreateCheckoutRequest) -> Result<Option<i64>, BillingError> {
    let Some(raw) = req.metadata.get("expires_in") else {
        return Ok(None);
    };
    let raw = raw.trim();
    if raw.is_empty() {
        return Ok(None);
    }
    raw.parse::<i64>()
        .ok()
        .filter(|seconds| *seconds > 0)
        .map(Some)
        .ok_or_else(|| {
            BillingError::InvalidRequest("metadata `expires_in` must be a positive integer".to_owned())
        })
}

/// Validate and percent-encode one provider identifier as a single path segment.
fn validated_path_segment(raw: &str) -> Result<String, BillingError> {
    let segment = raw.trim();
    if segment.is_empty() {
        return Err(BillingError::InvalidRequest(
            "provider identifier must not be empty".to_owned(),
        ));
    }
    if matches!(segment, "." | "..") {
        return Err(BillingError::InvalidRequest(
            "provider identifier must not be a path traversal segment".to_owned(),
        ));
    }
    Ok(utf8_percent_encode(segment, PATH_SEGMENT_ENCODE_SET).to_string())
}

fn redact_with_config(config: &WooviConfig, message: &str) -> String {
    let mut redacted = message.to_owned();
    let secrets = [
        Some(config.app_id.as_str()),
        config.webhook_hmac_secret.as_deref(),
        config.webhook_auth_header.as_deref(),
    ];
    for secret in secrets.into_iter().flatten() {
        if !secret.trim().is_empty() {
            redacted = redacted.replace(secret, "[redacted]");
        }
    }
    redacted
}

fn map_frequency(raw: &str) -> Option<BillingInterval> {
    match raw.trim().to_ascii_uppercase().as_str() {
        "WEEKLY" => Some(BillingInterval::Weekly),
        "MONTHLY" => Some(BillingInterval::Monthly),
        "QUARTERLY" => Some(BillingInterval::Quarterly),
        "SEMIANNUALLY" | "SEMIANNUAL" | "SEMI_ANNUALLY" => Some(BillingInterval::Semiannually),
        "ANNUALLY" | "ANNUAL" | "YEARLY" => Some(BillingInterval::Annually),
        _ => None,
    }
}

fn map_payment_status(raw: &str) -> PaymentStatus {
    match raw.trim().to_ascii_uppercase().as_str() {
        // Fail closed: anything unrecognized stays `Pending` so an operator
        // reconciles it instead of the adapter inventing a success.
        // `PAID_AFTER_EXPIRED` stays `Pending` until reviewed/refunded.
        "ACTIVE" | "PAID_AFTER_EXPIRED" => PaymentStatus::Pending,
        "COMPLETED" => PaymentStatus::Succeeded,
        "EXPIRED" => PaymentStatus::Expired,
        // Woovi reports an in-flight refund as `IN_PROCESSING` on the charge.
        "REFUND_PENDING" | "IN_PROCESSING" => PaymentStatus::RefundPending,
        "REFUNDED" => PaymentStatus::Refunded,
        "PARTIALLY_REFUNDED" => PaymentStatus::PartiallyRefunded,
        "FAILED" | "REJECTED" | "CANCELED" | "CANCELLED" => PaymentStatus::Failed,
        "DISPUTED" | "MED" => PaymentStatus::Disputed,
        _ => PaymentStatus::Pending,
    }
}

fn map_refund_status(raw: &str) -> Option<PaymentStatus> {
    match raw.trim().to_ascii_uppercase().as_str() {
        "IN_PROCESSING" | "PENDING" => Some(PaymentStatus::RefundPending),
        "CONFIRMED" | "COMPLETED" | "REFUNDED" => Some(PaymentStatus::Refunded),
        "REJECTED" | "FAILED" => Some(PaymentStatus::Failed),
        _ => None,
    }
}

fn map_subscription_status(raw: &str) -> SubscriptionStatus {
    match raw.trim().to_ascii_uppercase().as_str() {
        "CREATED" | "PENDING" | "AWAITING_AUTHORIZATION" => SubscriptionStatus::AwaitingMandate,
        "ACTIVE" | "APPROVED" => SubscriptionStatus::Active,
        "PAST_DUE" | "OVERDUE" => SubscriptionStatus::PastDue,
        "PAUSED" | "SUSPENDED" => SubscriptionStatus::Paused,
        "CANCELED" | "CANCELLED" | "INACTIVE" | "REJECTED" => SubscriptionStatus::Canceled,
        "EXPIRED" | "COMPLETED" => SubscriptionStatus::Expired,
        _ => SubscriptionStatus::Incomplete,
    }
}

fn error_message(value: Option<&serde_json::Value>, fallback: &str) -> String {
    let extracted = value.and_then(|value| {
        for key in ["error", "errors", "message"] {
            let Some(entry) = value.get(key) else {
                continue;
            };
            if let Some(text) = entry
                .as_str()
                .map(str::trim)
                .filter(|text| !text.is_empty())
            {
                return Some(text.to_owned());
            }
            for inner_key in ["message", "description", "code"] {
                if let Some(text) = entry
                    .get(inner_key)
                    .and_then(serde_json::Value::as_str)
                    .map(str::trim)
                    .filter(|text| !text.is_empty())
                {
                    return Some(text.to_owned());
                }
            }
            if let Some(first) = entry.as_array().and_then(|list| list.first()) {
                if let Some(text) = first
                    .as_str()
                    .map(str::trim)
                    .filter(|text| !text.is_empty())
                {
                    return Some(text.to_owned());
                }
                for inner_key in ["message", "description"] {
                    if let Some(text) = first
                        .get(inner_key)
                        .and_then(serde_json::Value::as_str)
                        .map(str::trim)
                        .filter(|text| !text.is_empty())
                    {
                        return Some(text.to_owned());
                    }
                }
            }
        }
        None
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

fn first_non_empty<const N: usize>(candidates: [Option<&str>; N]) -> Option<&str> {
    candidates
        .into_iter()
        .flatten()
        .map(str::trim)
        .find(|value| !value.is_empty())
}

fn first_owned<const N: usize>(candidates: [&Option<String>; N]) -> Option<String> {
    candidates
        .into_iter()
        .filter_map(|value| value.as_deref())
        .map(str::trim)
        .find(|value| !value.is_empty())
        .map(str::to_owned)
}

fn parse_datetime(value: Option<&str>) -> Option<IsoDateTime> {
    let raw = value?.trim();
    if raw.is_empty() {
        return None;
    }
    IsoDateTime::parse_rfc3339(raw).ok()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct AdditionalInfo {
    key: String,
    value: String,
}

#[derive(Debug, Serialize)]
struct ChargeCreateBody<'a> {
    #[serde(rename = "correlationID")]
    correlation_id: &'a str,
    value: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    customer: Option<&'a WooviCustomerInput>,
    #[serde(rename = "ensureSameTaxID", skip_serializing_if = "is_false")]
    ensure_same_tax_id: bool,
    #[serde(rename = "additionalInfo", skip_serializing_if = "Vec::is_empty")]
    additional_info: Vec<AdditionalInfo>,
    #[serde(rename = "expiresIn", skip_serializing_if = "Option::is_none")]
    expires_in: Option<i64>,
}

#[derive(Debug, Serialize)]
struct SubscriptionCreateBody<'a> {
    #[serde(rename = "correlationID")]
    correlation_id: &'a str,
    value: i64,
    customer: &'a WooviCustomerInput,
    frequency: &'static str,
    #[serde(rename = "type", skip_serializing_if = "Option::is_none")]
    kind: Option<&'static str>,
    #[serde(rename = "pixRecurringOptions", skip_serializing_if = "Option::is_none")]
    pix_recurring_options: Option<PixRecurringOptions>,
    #[serde(
        rename = "dayGenerateCharge",
        skip_serializing_if = "Option::is_none"
    )]
    day_generate_charge: Option<&'a str>,
    #[serde(rename = "additionalInfo", skip_serializing_if = "Vec::is_empty")]
    additional_info: Vec<AdditionalInfo>,
}

#[derive(Debug, Serialize)]
struct PixRecurringOptions {
    journey: String,
    #[serde(rename = "retryPolicy")]
    retry_policy: String,
}

#[derive(Debug, Serialize)]
struct RefundCreateBody<'a> {
    #[serde(rename = "correlationID")]
    correlation_id: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    value: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    comment: Option<&'a str>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CustomerData {
    #[serde(default)]
    id: Option<String>,
    #[serde(default, rename = "correlationID", alias = "correlationId")]
    correlation_id: Option<String>,
}

impl CustomerData {
    /// The opaque customer identifier: never the `taxID` (CPF/CNPJ) field.
    fn identifier(&self) -> Option<String> {
        non_empty_owned(self.correlation_id.clone()).or_else(|| non_empty_owned(self.id.clone()))
    }
}

#[derive(Debug, Deserialize)]
struct ChargeData {
    #[serde(default)]
    id: Option<String>,
    #[serde(default, rename = "correlationID", alias = "correlationId")]
    correlation_id: Option<String>,
    #[serde(default, rename = "transactionID", alias = "transactionId")]
    transaction_id: Option<String>,
    #[serde(default)]
    identifier: Option<String>,
    #[serde(default, rename = "subscriptionID", alias = "subscriptionId")]
    subscription_id: Option<String>,
    #[serde(default)]
    status: Option<String>,
    #[serde(default)]
    value: Option<i64>,
    #[serde(default)]
    currency: Option<String>,
    #[serde(default, rename = "refundedValue", alias = "refundedAmount")]
    refunded_value: Option<i64>,
    #[serde(default, rename = "paymentLinkUrl")]
    payment_link_url: Option<String>,
    #[serde(default, rename = "brCode")]
    br_code: Option<String>,
    #[serde(default, rename = "additionalInfo")]
    additional_info: Option<Vec<AdditionalInfo>>,
    #[serde(default)]
    customer: Option<CustomerData>,
    #[serde(default, rename = "paidAt")]
    paid_at: Option<String>,
    #[serde(default, rename = "expiresAt")]
    expires_at: Option<String>,
    #[serde(default, rename = "updatedAt")]
    updated_at: Option<String>,
    #[serde(default, rename = "createdAt")]
    created_at: Option<String>,
}

#[derive(Debug, Deserialize)]
struct SubscriptionData {
    #[serde(default)]
    id: Option<String>,
    #[serde(default, rename = "globalID", alias = "globalId")]
    global_id: Option<String>,
    #[serde(default, rename = "correlationID", alias = "correlationId")]
    correlation_id: Option<String>,
    #[serde(default, rename = "type")]
    kind: Option<String>,
    #[serde(default)]
    status: Option<String>,
    #[serde(default)]
    value: Option<i64>,
    #[serde(default)]
    currency: Option<String>,
    #[serde(default)]
    frequency: Option<String>,
    #[serde(default, rename = "paymentLinkUrl")]
    payment_link_url: Option<String>,
    #[serde(default, rename = "additionalInfo")]
    additional_info: Option<Vec<AdditionalInfo>>,
    #[serde(default)]
    customer: Option<CustomerData>,
    #[serde(default, rename = "pixRecurring")]
    pix_recurring: Option<PixRecurringData>,
    #[serde(default, rename = "trialEndsAt")]
    trial_ends_at: Option<String>,
    #[serde(default, rename = "currentPeriodStart")]
    current_period_start: Option<String>,
    #[serde(default, rename = "currentPeriodEnd")]
    current_period_end: Option<String>,
    #[serde(default, rename = "nextChargeAt")]
    next_charge_at: Option<String>,
    #[serde(default, rename = "canceledAt")]
    canceled_at: Option<String>,
    #[serde(default, rename = "updatedAt")]
    updated_at: Option<String>,
    #[serde(default, rename = "createdAt")]
    created_at: Option<String>,
}

#[derive(Debug, Deserialize)]
struct PixRecurringData {
    #[serde(default)]
    emv: Option<String>,
}

#[derive(Debug, Deserialize)]
struct RefundData {
    #[serde(default)]
    id: Option<String>,
    #[serde(default, rename = "correlationID", alias = "correlationId")]
    correlation_id: Option<String>,
    #[serde(default)]
    status: Option<String>,
    #[serde(default)]
    value: Option<i64>,
    #[serde(default)]
    currency: Option<String>,
    #[serde(default, rename = "endToEndId")]
    end_to_end_id: Option<String>,
    #[serde(default, rename = "createdAt")]
    created_at: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::{map_frequency, map_payment_status, map_refund_status, map_subscription_status};
    use kit_core::billing::{BillingInterval, PaymentStatus, SubscriptionStatus};

    #[test]
    fn frequency_mapping_covers_woovi_labels() {
        assert_eq!(map_frequency("WEEKLY"), Some(BillingInterval::Weekly));
        assert_eq!(map_frequency(" monthly "), Some(BillingInterval::Monthly));
        assert_eq!(map_frequency("QUARTERLY"), Some(BillingInterval::Quarterly));
        assert_eq!(
            map_frequency("SEMIANNUALLY"),
            Some(BillingInterval::Semiannually)
        );
        assert_eq!(map_frequency("ANNUALLY"), Some(BillingInterval::Annually));
        assert_eq!(map_frequency("BIMONTHLY"), None);
    }

    #[test]
    fn payment_status_mapping_fails_closed() {
        assert_eq!(map_payment_status("ACTIVE"), PaymentStatus::Pending);
        assert_eq!(
            map_payment_status("PAID_AFTER_EXPIRED"),
            PaymentStatus::Pending
        );
        assert_eq!(map_payment_status("COMPLETED"), PaymentStatus::Succeeded);
        assert_eq!(map_payment_status("EXPIRED"), PaymentStatus::Expired);
        assert_eq!(
            map_payment_status("REFUND_PENDING"),
            PaymentStatus::RefundPending
        );
        assert_eq!(map_payment_status("REFUNDED"), PaymentStatus::Refunded);
        assert_eq!(
            map_payment_status("PARTIALLY_REFUNDED"),
            PaymentStatus::PartiallyRefunded
        );
        assert_eq!(map_payment_status("CANCELED"), PaymentStatus::Failed);
        assert_eq!(map_payment_status("MED"), PaymentStatus::Disputed);
        assert_eq!(map_payment_status("SOMETHING_NEW"), PaymentStatus::Pending);
    }

    #[test]
    fn refund_and_subscription_status_mapping_fails_closed() {
        assert_eq!(
            map_refund_status("IN_PROCESSING"),
            Some(PaymentStatus::RefundPending)
        );
        assert_eq!(map_refund_status("CONFIRMED"), Some(PaymentStatus::Refunded));
        assert_eq!(map_refund_status("REJECTED"), Some(PaymentStatus::Failed));
        assert_eq!(map_refund_status("WHAT"), None);

        assert_eq!(
            map_subscription_status("AWAITING_AUTHORIZATION"),
            SubscriptionStatus::AwaitingMandate
        );
        assert_eq!(map_subscription_status("ACTIVE"), SubscriptionStatus::Active);
        assert_eq!(map_subscription_status("PAST_DUE"), SubscriptionStatus::PastDue);
        assert_eq!(map_subscription_status("PAUSED"), SubscriptionStatus::Paused);
        assert_eq!(
            map_subscription_status("INACTIVE"),
            SubscriptionStatus::Canceled
        );
        assert_eq!(map_subscription_status("EXPIRED"), SubscriptionStatus::Expired);
        assert_eq!(
            map_subscription_status("UNSEEN"),
            SubscriptionStatus::Incomplete
        );
    }
}
