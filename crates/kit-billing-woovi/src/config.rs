//! Woovi adapter configuration with secret redaction.

use std::fmt;
use std::time::Duration;

use kit_core::billing::{BillingEnvironment, BillingError};

/// The Woovi (OpenPix) live API base URL.
pub const DEFAULT_LIVE_API_BASE_URL: &str = "https://api.woovi.com";

/// The Woovi (OpenPix) sandbox API base URL.
pub const DEFAULT_SANDBOX_API_BASE_URL: &str = "https://api.woovi-sandbox.com";

/// The default HTTP request timeout.
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(30);

/// How long dynamically fetched webhook public keys stay cached.
pub const DEFAULT_PUBLIC_KEY_CACHE_TTL: Duration = Duration::from_secs(3600);

/// Minimum delay between unscheduled dynamic public-key refreshes triggered by
/// a failing `x-webhook-signature` (key-rotation path), protecting Woovi's
/// `10 req/s` API budget from unauthenticated webhook DoS amplification.
pub const DEFAULT_PUBLIC_KEY_REFRESH_COOLDOWN: Duration = Duration::from_secs(30);

/// Configuration for [`WooviBillingProvider`](crate::WooviBillingProvider).
///
/// `Debug` redacts `app_id`, `webhook_hmac_secret`, and `webhook_auth_header`
/// and reports the number of configured public keys instead of their PEM
/// bodies, so a config can be logged without leaking credentials.
#[derive(Clone, PartialEq, Eq)]
pub struct WooviConfig {
    /// Woovi AppID, sent verbatim as `Authorization: <AppID>` (redacted in `Debug`).
    ///
    /// Woovi does not use a `Bearer ` prefix; the raw AppID is the credential.
    pub app_id: String,
    /// Static RSA public keys (PEM) trusted for `x-webhook-signature`.
    ///
    /// Leave empty to fetch and cache the keys from
    /// `GET {api_base_url}/api/v1/webhook/public-keys` instead.
    pub webhook_public_keys_pem: Vec<String>,
    /// Optional HMAC secret for the legacy `x-openpix-signature` header (redacted in `Debug`).
    pub webhook_hmac_secret: Option<String>,
    /// Optional origin secret expected in the `Authorization` webhook header (redacted in `Debug`).
    pub webhook_auth_header: Option<String>,
    /// Whether this adapter talks to the sandbox or live environment.
    pub environment: BillingEnvironment,
    /// API base URL, defaulting to the environment's Woovi host.
    pub api_base_url: String,
    /// HTTP request timeout, defaulting to [`DEFAULT_TIMEOUT`].
    pub timeout: Duration,
    /// Public-key cache lifetime, defaulting to [`DEFAULT_PUBLIC_KEY_CACHE_TTL`].
    pub public_key_cache_ttl: Duration,
    /// Minimum delay between rotation-triggered dynamic public-key refreshes,
    /// defaulting to [`DEFAULT_PUBLIC_KEY_REFRESH_COOLDOWN`].
    pub public_key_refresh_cooldown: Duration,
    /// Whether charges and customers must be paid by the same tax identifier.
    pub ensure_same_tax_id: bool,
}

impl WooviConfig {
    /// Build a config for `app_id` and `environment` with the environment's
    /// default base URL, timeout, and public-key cache lifetime.
    #[must_use]
    pub fn new(app_id: impl Into<String>, environment: BillingEnvironment) -> Self {
        Self {
            app_id: app_id.into(),
            webhook_public_keys_pem: Vec::new(),
            webhook_hmac_secret: None,
            webhook_auth_header: None,
            environment,
            api_base_url: default_api_base_url(environment).to_owned(),
            timeout: DEFAULT_TIMEOUT,
            public_key_cache_ttl: DEFAULT_PUBLIC_KEY_CACHE_TTL,
            public_key_refresh_cooldown: DEFAULT_PUBLIC_KEY_REFRESH_COOLDOWN,
            ensure_same_tax_id: false,
        }
    }

    /// Set the AppID.
    #[must_use]
    pub fn app_id(mut self, app_id: impl Into<String>) -> Self {
        self.app_id = app_id.into();
        self
    }

    /// Set the static RSA public keys trusted for `x-webhook-signature`.
    #[must_use]
    pub fn webhook_public_keys_pem(
        mut self,
        webhook_public_keys_pem: impl IntoIterator<Item = impl Into<String>>,
    ) -> Self {
        self.webhook_public_keys_pem = webhook_public_keys_pem.into_iter().map(Into::into).collect();
        self
    }

    /// Set the optional `x-openpix-signature` HMAC secret.
    #[must_use]
    pub fn webhook_hmac_secret(mut self, webhook_hmac_secret: impl Into<String>) -> Self {
        self.webhook_hmac_secret = Some(webhook_hmac_secret.into());
        self
    }

    /// Set the optional `Authorization` origin secret expected on webhooks.
    #[must_use]
    pub fn webhook_auth_header(mut self, webhook_auth_header: impl Into<String>) -> Self {
        self.webhook_auth_header = Some(webhook_auth_header.into());
        self
    }

    /// Set the environment.
    #[must_use]
    pub fn environment(mut self, environment: BillingEnvironment) -> Self {
        self.environment = environment;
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

    /// Set the public-key cache lifetime.
    #[must_use]
    pub fn public_key_cache_ttl(mut self, public_key_cache_ttl: Duration) -> Self {
        self.public_key_cache_ttl = public_key_cache_ttl;
        self
    }

    /// Set the minimum delay between rotation-triggered public-key refreshes.
    #[must_use]
    pub fn public_key_refresh_cooldown(mut self, cooldown: Duration) -> Self {
        self.public_key_refresh_cooldown = cooldown;
        self
    }

    /// Require the payer's tax identifier to match the charge's customer.
    #[must_use]
    pub fn ensure_same_tax_id(mut self, ensure_same_tax_id: bool) -> Self {
        self.ensure_same_tax_id = ensure_same_tax_id;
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
    /// Returns [`BillingError::InvalidRequest`] when the AppID is blank or not a
    /// valid HTTP header value, when a configured `webhook_auth_header` is not a
    /// valid header value, when the base URL is not an absolute `http`/`https`
    /// URL with a host, when the timeout or public-key cache lifetime is zero,
    /// or when a configured webhook public key is not a parseable RSA PEM.
    pub fn validate(&self) -> Result<(), BillingError> {
        if self.app_id.trim().is_empty() {
            return Err(BillingError::InvalidRequest(
                "Woovi app_id must not be empty".to_owned(),
            ));
        }
        // The AppID goes out as a raw header value, so a newline or control
        // character has to be rejected here rather than silently sanitized.
        http::HeaderValue::from_str(&self.app_id).map_err(|_| {
            BillingError::InvalidRequest(
                "Woovi app_id is not a valid HTTP header value".to_owned(),
            )
        })?;
        if let Some(auth_header) = self.webhook_auth_header.as_deref()
            && !auth_header.trim().is_empty()
        {
            http::HeaderValue::from_str(auth_header).map_err(|_| {
                BillingError::InvalidRequest(
                    "Woovi webhook_auth_header is not a valid HTTP header value".to_owned(),
                )
            })?;
        }
        if self.timeout.is_zero() {
            return Err(BillingError::InvalidRequest(
                "Woovi timeout must be greater than zero".to_owned(),
            ));
        }
        if self.public_key_cache_ttl.is_zero() {
            return Err(BillingError::InvalidRequest(
                "Woovi public_key_cache_ttl must be greater than zero".to_owned(),
            ));
        }
        let url = reqwest::Url::parse(&self.api_base_url).map_err(|_| {
            BillingError::InvalidRequest("Woovi api_base_url must be an absolute URL".to_owned())
        })?;
        if !matches!(url.scheme(), "http" | "https") || url.host_str().is_none() {
            return Err(BillingError::InvalidRequest(
                "Woovi api_base_url must be an http(s) URL with a host".to_owned(),
            ));
        }
        for (index, pem) in self.webhook_public_keys_pem.iter().enumerate() {
            if pem.trim().is_empty() {
                return Err(BillingError::InvalidRequest(format!(
                    "Woovi webhook_public_keys_pem[{index}] must not be empty"
                )));
            }
            if crate::webhook::parse_verifying_key(pem).is_none() {
                return Err(BillingError::InvalidRequest(format!(
                    "Woovi webhook_public_keys_pem[{index}] is not a parseable RSA public key"
                )));
            }
        }
        Ok(())
    }
}

impl fmt::Debug for WooviConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("WooviConfig")
            .field("app_id", &redacted(&self.app_id))
            .field("webhook_public_keys_count", &self.webhook_public_keys_pem.len())
            .field(
                "webhook_hmac_secret",
                &self.webhook_hmac_secret.as_deref().map(redacted),
            )
            .field(
                "webhook_auth_header",
                &self.webhook_auth_header.as_deref().map(redacted),
            )
            .field("environment", &self.environment)
            .field("api_base_url", &self.api_base_url)
            .field("timeout", &self.timeout)
            .field("public_key_cache_ttl", &self.public_key_cache_ttl)
            .field(
                "public_key_refresh_cooldown",
                &self.public_key_refresh_cooldown,
            )
            .field("ensure_same_tax_id", &self.ensure_same_tax_id)
            .finish()
    }
}

fn default_api_base_url(environment: BillingEnvironment) -> &'static str {
    match environment {
        BillingEnvironment::Sandbox => DEFAULT_SANDBOX_API_BASE_URL,
        BillingEnvironment::Live => DEFAULT_LIVE_API_BASE_URL,
    }
}

/// Render a secret as `"[redacted]"`, keeping an empty value visibly empty.
pub(crate) fn redacted(value: &str) -> &'static str {
    if value.is_empty() { "" } else { "[redacted]" }
}
