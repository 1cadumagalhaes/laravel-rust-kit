//! Polar adapter configuration and fail-fast validation.

use std::fmt;
use std::time::Duration;

use kit_core::billing::{BillingEnvironment, BillingError};

/// The default live Polar API base URL.
pub const DEFAULT_LIVE_API_BASE_URL: &str = "https://api.polar.sh";

/// The default sandbox Polar API base URL.
pub const DEFAULT_SANDBOX_API_BASE_URL: &str = "https://sandbox-api.polar.sh";

/// The default webhook timestamp tolerance, in seconds.
pub const DEFAULT_WEBHOOK_TOLERANCE_SECS: i64 = 300;

/// The default outbound HTTP request timeout.
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(30);

/// Everything [`PolarBillingProvider`](crate::PolarBillingProvider) needs to
/// talk to Polar.
///
/// `Debug` redacts `access_token` and `webhook_secret` as `"[redacted]"` (an
/// empty value stays `""`), so the config can be logged without leaking
/// secrets.
#[derive(Clone, PartialEq, Eq)]
pub struct PolarConfig {
    /// The Polar organization access token, sent as `Authorization: Bearer <token>`.
    pub access_token: String,
    /// The Standard Webhooks signing secret (`whsec_...`), used for HMAC-SHA256.
    pub webhook_secret: String,
    /// Whether this adapter targets the sandbox or live environment.
    pub environment: BillingEnvironment,
    /// The Polar API base URL, selected from `environment` by default.
    pub api_base_url: String,
    /// The allowed webhook timestamp skew, in seconds. Must be positive when
    /// verifying webhooks; non-positive values fail closed.
    pub webhook_tolerance_secs: i64,
    /// The outbound HTTP request timeout.
    pub timeout: Duration,
    /// Whether to verify webhooks using the pre-2026-09-08 legacy scheme that
    /// used the raw UTF-8 bytes of the complete `whsec_...` secret as the HMAC
    /// key. Only for endpoints whose secret predates the migration.
    pub allow_legacy_utf8_webhook_secret: bool,
}

impl PolarConfig {
    /// Build a config with the environment-appropriate default base URL,
    /// 300 s webhook tolerance, and 30 s timeout.
    #[must_use]
    pub fn new(
        access_token: impl Into<String>,
        webhook_secret: impl Into<String>,
        environment: BillingEnvironment,
    ) -> Self {
        let api_base_url = match environment {
            BillingEnvironment::Sandbox => DEFAULT_SANDBOX_API_BASE_URL,
            BillingEnvironment::Live => DEFAULT_LIVE_API_BASE_URL,
        };
        Self {
            access_token: access_token.into(),
            webhook_secret: webhook_secret.into(),
            environment,
            api_base_url: api_base_url.to_owned(),
            webhook_tolerance_secs: DEFAULT_WEBHOOK_TOLERANCE_SECS,
            timeout: DEFAULT_TIMEOUT,
            allow_legacy_utf8_webhook_secret: false,
        }
    }

    /// Override the Polar API base URL (for example, a local contract-test
    /// server).
    #[must_use]
    pub fn with_api_base_url(mut self, api_base_url: impl Into<String>) -> Self {
        self.api_base_url = api_base_url.into();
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

    /// Opt in to the pre-2026-09-08 legacy webhook signing key (raw UTF-8
    /// bytes of the full `whsec_...` secret).
    #[must_use]
    pub fn with_legacy_utf8_webhook_secret(mut self) -> Self {
        self.allow_legacy_utf8_webhook_secret = true;
        self
    }

    /// Validate the configuration before an adapter is built.
    ///
    /// An empty `webhook_secret` is allowed here: outbound-only adapters need
    /// no webhook secret, and webhook verification itself fails closed with
    /// [`WebhookError::MissingSecret`](kit_core::billing::WebhookError::MissingSecret).
    ///
    /// # Errors
    ///
    /// Returns [`BillingError::InvalidRequest`] when `access_token` is empty
    /// or blank, when `access_token` cannot be sent as an HTTP bearer header
    /// value, when `api_base_url` is empty, not a valid URL, not `http`/`https`,
    /// or has no host, or when `timeout` is zero.
    pub fn validate(&self) -> Result<(), BillingError> {
        if self.access_token.trim().is_empty() {
            return Err(BillingError::InvalidRequest(
                "Polar access_token must not be empty".to_owned(),
            ));
        }
        if http::HeaderValue::from_str(&format!("Bearer {}", self.access_token)).is_err() {
            return Err(BillingError::InvalidRequest(
                "Polar access_token contains characters that are not valid in an HTTP header"
                    .to_owned(),
            ));
        }
        if self.api_base_url.trim().is_empty() {
            return Err(BillingError::InvalidRequest(
                "Polar api_base_url must not be empty".to_owned(),
            ));
        }
        let parsed_url = reqwest::Url::parse(self.api_base_url.trim()).map_err(|error| {
            BillingError::InvalidRequest(format!("Polar api_base_url is not a valid URL: {error}"))
        })?;
        if !matches!(parsed_url.scheme(), "http" | "https") || parsed_url.host_str().is_none() {
            return Err(BillingError::InvalidRequest(
                "Polar api_base_url must be an http or https URL with a host".to_owned(),
            ));
        }
        if self.timeout.is_zero() {
            return Err(BillingError::InvalidRequest(
                "Polar timeout must be greater than zero".to_owned(),
            ));
        }
        Ok(())
    }
}

impl Default for PolarConfig {
    fn default() -> Self {
        Self::new(String::new(), String::new(), BillingEnvironment::Sandbox)
    }
}

impl fmt::Debug for PolarConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let access_token = if self.access_token.is_empty() {
            ""
        } else {
            "[redacted]"
        };
        let webhook_secret = if self.webhook_secret.is_empty() {
            ""
        } else {
            "[redacted]"
        };
        f.debug_struct("PolarConfig")
            .field("access_token", &access_token)
            .field("webhook_secret", &webhook_secret)
            .field("environment", &self.environment)
            .field("api_base_url", &self.api_base_url)
            .field("webhook_tolerance_secs", &self.webhook_tolerance_secs)
            .field("timeout", &self.timeout)
            .field(
                "allow_legacy_utf8_webhook_secret",
                &self.allow_legacy_utf8_webhook_secret,
            )
            .finish()
    }
}
