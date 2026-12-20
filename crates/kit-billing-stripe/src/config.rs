//! Stripe adapter configuration, pinned API version, and fail-fast validation.

use std::fmt;
use std::time::Duration;

use kit_core::billing::{BillingEnvironment, BillingError, CountryCode};

/// The Stripe API version every request is pinned to.
pub const PINNED_STRIPE_VERSION: &str = "2026-08-26.dahlia";

/// The default Stripe API base URL.
pub const DEFAULT_API_BASE_URL: &str = "https://api.stripe.com";

/// The default webhook timestamp tolerance, in seconds.
pub const DEFAULT_WEBHOOK_TOLERANCE_SECS: i64 = 300;

/// The default outbound HTTP request timeout.
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(30);

/// Everything [`StripeBillingProvider`](crate::StripeBillingProvider) needs to
/// talk to Stripe.
///
/// `Debug` redacts `api_key` and `webhook_secret` as `"[redacted]"` (an empty
/// value stays `""`), so the config can be logged without leaking secrets.
#[derive(Clone, PartialEq, Eq)]
pub struct StripeConfig {
    /// The Stripe secret API key, sent as `Authorization: Bearer <api_key>`.
    pub api_key: String,
    /// The Stripe webhook signing secret, used for HMAC-SHA256 verification.
    pub webhook_secret: String,
    /// Whether this adapter targets a sandbox or a live account.
    pub environment: BillingEnvironment,
    /// The merchant account country, used to gate explicit tax identifiers.
    pub merchant_country: CountryCode,
    /// The Stripe API base URL.
    pub api_base_url: String,
    /// The pinned `Stripe-Version` header value.
    pub api_version: String,
    /// The allowed webhook `t=` clock skew, in seconds. Must be positive.
    pub webhook_tolerance_secs: i64,
    /// The outbound HTTP request timeout.
    pub timeout: Duration,
}

impl StripeConfig {
    /// Build a config with the pinned API version, default base URL, BR
    /// merchant country, 300 s webhook tolerance, and 30 s timeout.
    #[must_use]
    pub fn new(
        api_key: impl Into<String>,
        webhook_secret: impl Into<String>,
        environment: BillingEnvironment,
    ) -> Self {
        Self {
            api_key: api_key.into(),
            webhook_secret: webhook_secret.into(),
            environment,
            merchant_country: CountryCode::BR,
            api_base_url: DEFAULT_API_BASE_URL.to_owned(),
            api_version: PINNED_STRIPE_VERSION.to_owned(),
            webhook_tolerance_secs: DEFAULT_WEBHOOK_TOLERANCE_SECS,
            timeout: DEFAULT_TIMEOUT,
        }
    }

    /// Set the merchant country used for tax-id policy decisions.
    #[must_use]
    pub fn with_merchant_country(mut self, merchant_country: CountryCode) -> Self {
        self.merchant_country = merchant_country;
        self
    }

    /// Override the Stripe API base URL (for example, a local contract-test
    /// server).
    #[must_use]
    pub fn with_api_base_url(mut self, api_base_url: impl Into<String>) -> Self {
        self.api_base_url = api_base_url.into();
        self
    }

    /// Override the pinned `Stripe-Version` header.
    #[must_use]
    pub fn with_api_version(mut self, api_version: impl Into<String>) -> Self {
        self.api_version = api_version.into();
        self
    }

    /// Set the allowed webhook timestamp skew, in seconds.
    #[must_use]
    pub fn with_webhook_tolerance_secs(mut self, webhook_tolerance_secs: i64) -> Self {
        self.webhook_tolerance_secs = webhook_tolerance_secs;
        self
    }

    /// Set the outbound HTTP request timeout.
    #[must_use]
    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// Validate the configuration before an adapter is built.
    ///
    /// # Errors
    ///
    /// Returns [`BillingError::InvalidRequest`] when `api_key`,
    /// `api_base_url`, or `api_version` is empty or blank, when `timeout` is
    /// zero, or when the API key or API version cannot be sent as an HTTP
    /// header value.
    pub fn validate(&self) -> Result<(), BillingError> {
        if self.api_key.trim().is_empty() {
            return Err(BillingError::InvalidRequest(
                "Stripe api_key must not be empty".to_owned(),
            ));
        }
        if self.api_base_url.trim().is_empty() {
            return Err(BillingError::InvalidRequest(
                "Stripe api_base_url must not be empty".to_owned(),
            ));
        }
        let parsed_url = reqwest::Url::parse(self.api_base_url.trim()).map_err(|error| {
            BillingError::InvalidRequest(format!("Stripe api_base_url is not a valid URL: {error}"))
        })?;
        if !matches!(parsed_url.scheme(), "http" | "https") || parsed_url.host_str().is_none() {
            return Err(BillingError::InvalidRequest(
                "Stripe api_base_url must be an http or https URL with a host".to_owned(),
            ));
        }
        if self.api_version.trim().is_empty() {
            return Err(BillingError::InvalidRequest(
                "Stripe api_version must not be empty".to_owned(),
            ));
        }
        if self.timeout.is_zero() {
            return Err(BillingError::InvalidRequest(
                "Stripe timeout must be greater than zero".to_owned(),
            ));
        }
        if http::HeaderValue::from_str(&format!("Bearer {}", self.api_key)).is_err() {
            return Err(BillingError::InvalidRequest(
                "Stripe api_key contains characters that are not valid in an HTTP header"
                    .to_owned(),
            ));
        }
        if http::HeaderValue::from_str(&self.api_version).is_err() {
            return Err(BillingError::InvalidRequest(
                "Stripe api_version contains characters that are not valid in an HTTP header"
                    .to_owned(),
            ));
        }
        Ok(())
    }
}

impl Default for StripeConfig {
    fn default() -> Self {
        Self::new(String::new(), String::new(), BillingEnvironment::Sandbox)
    }
}

impl fmt::Debug for StripeConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let api_key = if self.api_key.is_empty() {
            ""
        } else {
            "[redacted]"
        };
        let webhook_secret = if self.webhook_secret.is_empty() {
            ""
        } else {
            "[redacted]"
        };
        f.debug_struct("StripeConfig")
            .field("api_key", &api_key)
            .field("webhook_secret", &webhook_secret)
            .field("environment", &self.environment)
            .field("merchant_country", &self.merchant_country)
            .field("api_base_url", &self.api_base_url)
            .field("api_version", &self.api_version)
            .field("webhook_tolerance_secs", &self.webhook_tolerance_secs)
            .field("timeout", &self.timeout)
            .finish()
    }
}
