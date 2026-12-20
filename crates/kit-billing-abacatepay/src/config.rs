//! AbacatePay adapter configuration with secret redaction.

use std::fmt;
use std::time::Duration;

use kit_core::billing::{BillingEnvironment, BillingError};

/// The AbacatePay API v2 base URL.
pub const DEFAULT_API_BASE_URL: &str = "https://api.abacatepay.com/v2";

/// The default HTTP request timeout.
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(30);

/// Configuration for [`AbacatePayBillingProvider`](crate::AbacatePayBillingProvider).
///
/// `Debug` redacts `api_key`, `webhook_secret`, and `webhook_public_key`, so a
/// config can be logged without leaking credentials.
#[derive(Clone, PartialEq, Eq)]
pub struct AbacatePayConfig {
    /// AbacatePay API key sent as `Authorization: Bearer <key>` (redacted in `Debug`).
    pub api_key: String,
    /// Per-account secret AbacatePay sends in the `X-Webhook-Secret` header (redacted in `Debug`).
    pub webhook_secret: String,
    /// AbacatePay global public key for the `X-Webhook-Signature` HMAC (redacted in `Debug`).
    pub webhook_public_key: String,
    /// Whether this adapter talks to the sandbox or live environment.
    pub environment: BillingEnvironment,
    /// API base URL, defaulting to [`DEFAULT_API_BASE_URL`].
    pub api_base_url: String,
    /// HTTP request timeout, defaulting to [`DEFAULT_TIMEOUT`].
    pub timeout: Duration,
}

impl AbacatePayConfig {
    /// Build a config for `api_key` and `environment` with the default base URL and timeout.
    #[must_use]
    pub fn new(api_key: impl Into<String>, environment: BillingEnvironment) -> Self {
        Self {
            api_key: api_key.into(),
            webhook_secret: String::new(),
            webhook_public_key: String::new(),
            environment,
            api_base_url: DEFAULT_API_BASE_URL.to_owned(),
            timeout: DEFAULT_TIMEOUT,
        }
    }

    /// Set the API key.
    #[must_use]
    pub fn api_key(mut self, api_key: impl Into<String>) -> Self {
        self.api_key = api_key.into();
        self
    }

    /// Set the per-account `X-Webhook-Secret` verification secret.
    #[must_use]
    pub fn webhook_secret(mut self, webhook_secret: impl Into<String>) -> Self {
        self.webhook_secret = webhook_secret.into();
        self
    }

    /// Set the global AbacatePay public key used to verify `X-Webhook-Signature`.
    #[must_use]
    pub fn webhook_public_key(mut self, webhook_public_key: impl Into<String>) -> Self {
        self.webhook_public_key = webhook_public_key.into();
        self
    }

    /// Set the API base URL.
    #[must_use]
    pub fn api_base_url(mut self, api_base_url: impl Into<String>) -> Self {
        self.api_base_url = api_base_url.into();
        self
    }

    /// Set the HTTP request timeout.
    #[must_use]
    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// Validate the configuration needed to make API calls.
    ///
    /// Webhook secrets are intentionally not required here: an adapter used
    /// only for outbound API calls may leave them empty, and webhook
    /// verification itself fails closed with
    /// [`WebhookError::MissingSecret`](kit_core::billing::WebhookError::MissingSecret).
    ///
    /// # Errors
    ///
    /// Returns [`BillingError::InvalidRequest`] when the API key is empty or
    /// whitespace, when the base URL is not an absolute `http`/`https` URL with
    /// a host, or when the timeout is zero.
    pub fn validate(&self) -> Result<(), BillingError> {
        if self.api_key.trim().is_empty() {
            return Err(BillingError::InvalidRequest(
                "AbacatePay api_key must not be empty".to_owned(),
            ));
        }
        if self.timeout.is_zero() {
            return Err(BillingError::InvalidRequest(
                "AbacatePay timeout must be greater than zero".to_owned(),
            ));
        }
        let url = reqwest::Url::parse(&self.api_base_url).map_err(|_| {
            BillingError::InvalidRequest(
                "AbacatePay api_base_url must be an absolute URL".to_owned(),
            )
        })?;
        if !matches!(url.scheme(), "http" | "https") || url.host_str().is_none() {
            return Err(BillingError::InvalidRequest(
                "AbacatePay api_base_url must be an http(s) URL with a host".to_owned(),
            ));
        }
        Ok(())
    }
}

impl fmt::Debug for AbacatePayConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AbacatePayConfig")
            .field("api_key", &redacted(&self.api_key))
            .field("webhook_secret", &redacted(&self.webhook_secret))
            .field("webhook_public_key", &redacted(&self.webhook_public_key))
            .field("environment", &self.environment)
            .field("api_base_url", &self.api_base_url)
            .field("timeout", &self.timeout)
            .finish()
    }
}

/// Render a secret as `"[redacted]"`, keeping an empty value visibly empty.
pub(crate) fn redacted(value: &str) -> &'static str {
    if value.is_empty() { "" } else { "[redacted]" }
}
