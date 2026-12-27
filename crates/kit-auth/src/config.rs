//! Auth module configuration and validation.
//!
//! [`AuthConfig`] controls every feature flag, route target, and
//! feature-specific policy. Validation fails closed: an enabled feature must
//! carry a valid configuration before the application accepts auth traffic.

use laravel::config::Env;
use serde::{Deserialize, Serialize};

use crate::dto::AuthPublicConfigDto;
use crate::error::AuthError;

/// Default sender/issuer label used by TOTP and passkey settings.
const DEFAULT_APP_NAME: &str = "Laravel Rust Kit";

/// Environment variable turning public self-service registration on or off.
const REGISTRATION_ENABLED_ENV: &str = "AUTH_REGISTRATION_ENABLED";

/// Top-level authentication configuration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AuthConfig {
    /// Enable email + password registration and login.
    pub email_password: bool,
    /// Allow new accounts to be created through the registration endpoint.
    pub registration_enabled: bool,
    /// Enable social login providers.
    pub social_login: bool,
    /// Enable passwordless magic-link sign-in.
    pub magic_links: bool,
    /// Enable WebAuthn passkey login and management.
    pub passkeys: bool,
    /// Enable TOTP multi-factor authentication.
    pub totp_mfa: bool,
    /// Require new users to verify their e-mail address.
    pub email_verification: bool,
    /// Enable the password reset flow.
    pub password_reset: bool,
    /// Enable authenticated session listing and revocation.
    pub session_management: bool,
    /// Route prefix prepended to every auth route (empty means root).
    pub route_prefix: String,
    /// Where to redirect after a successful login.
    pub home_redirect: String,
    /// Maximum login attempts per minute per client.
    pub login_rate_limit_per_min: u32,
    /// WebAuthn relying party configuration.
    pub passkey: PasskeyConfig,
    /// Magic-link token and rate-limit configuration.
    pub magic_link: MagicLinkConfig,
    /// TOTP multi-factor configuration.
    pub totp: TotpConfig,
    /// Social login provider configuration.
    pub social: SocialAuthConfig,
}

impl Default for AuthConfig {
    fn default() -> Self {
        Self {
            email_password: true,
            registration_enabled: true,
            social_login: true,
            magic_links: true,
            passkeys: true,
            totp_mfa: true,
            email_verification: true,
            password_reset: true,
            session_management: true,
            route_prefix: String::new(),
            home_redirect: "/dashboard".to_owned(),
            login_rate_limit_per_min: 5,
            passkey: PasskeyConfig::default(),
            magic_link: MagicLinkConfig::default(),
            totp: TotpConfig::default(),
            social: SocialAuthConfig::default(),
        }
    }
}

impl AuthConfig {
    /// Validate every enabled feature's configuration.
    ///
    /// Feature-specific rules run only when the feature is enabled. Note that
    /// `passkeys` defaults to `true` while [`PasskeyConfig::default`] has no
    /// relying party yet, so the default configuration fails closed until
    /// `passkey.rp_id` and `passkey.allowed_origins` are configured (or
    /// passkeys are disabled).
    ///
    /// # Errors
    ///
    /// Returns [`AuthError::InvalidConfig`] when the rate limit is zero or an
    /// enabled feature has invalid settings.
    pub fn validate(&self) -> Result<(), AuthError> {
        if self.login_rate_limit_per_min == 0 {
            return Err(AuthError::InvalidConfig(
                "login_rate_limit_per_min must be greater than zero".to_owned(),
            ));
        }
        if !self.route_prefix.is_empty()
            && (!self.route_prefix.starts_with('/')
                || self.route_prefix.ends_with('/')
                || self
                    .route_prefix
                    .chars()
                    .any(|ch| ch.is_whitespace() || ch.is_control() || ch == '?' || ch == '#'))
        {
            return Err(AuthError::InvalidConfig(
                "route_prefix must be empty or start with '/' without a trailing '/', whitespace, or query/fragment"
                    .to_owned(),
            ));
        }
        if self.passkeys {
            self.passkey.validate()?;
        }
        if self.magic_links {
            self.magic_link.validate()?;
        }
        if self.totp_mfa {
            self.totp.validate()?;
        }
        if self.social_login {
            self.social.validate()?;
        }
        Ok(())
    }

    /// Set whether email + password auth is enabled.
    #[must_use]
    pub fn with_email_password(mut self, enabled: bool) -> Self {
        self.email_password = enabled;
        self
    }

    /// Set whether public self-service registration is enabled.
    #[must_use]
    pub fn registration_enabled(mut self, enabled: bool) -> Self {
        self.registration_enabled = enabled;
        self
    }

    /// Set whether public self-service registration is enabled.
    #[must_use]
    pub fn with_registration_enabled(self, enabled: bool) -> Self {
        self.registration_enabled(enabled)
    }

    /// Whether a visitor may create an account: email + password auth must be
    /// on and registration must not be closed.
    #[must_use]
    pub const fn can_register(&self) -> bool {
        self.email_password && self.registration_enabled
    }

    /// The public, brand-agnostic capability surface a frontend may render.
    #[must_use]
    pub fn public_config(&self) -> AuthPublicConfigDto {
        AuthPublicConfigDto {
            registration_enabled: self.registration_enabled,
            can_register: self.can_register(),
            can_login: self.email_password,
            can_reset_password: self.password_reset,
            can_magic_link: self.magic_links,
            can_passkey: self.passkeys,
        }
    }

    /// Resolve [`AuthConfig::registration_enabled`] from `AUTH_REGISTRATION_ENABLED`.
    ///
    /// An absent or blank value keeps registration open; a non-boolean value is
    /// a configuration error rather than a silent default, so a typo cannot
    /// quietly close or open the endpoint.
    ///
    /// # Errors
    ///
    /// Returns [`AuthError::InvalidConfig`] when the variable is set to a value
    /// that is not a boolean.
    pub fn registration_enabled_from_env(env: &Env) -> Result<bool, AuthError> {
        let Some(value) = env.get::<String>(REGISTRATION_ENABLED_ENV) else {
            return Ok(true);
        };
        if value.trim().is_empty() {
            return Ok(true);
        }
        env.get::<bool>(REGISTRATION_ENABLED_ENV).ok_or_else(|| {
            AuthError::InvalidConfig(format!(
                "invalid boolean value for {REGISTRATION_ENABLED_ENV}"
            ))
        })
    }

    /// Set whether social login is enabled.
    #[must_use]
    pub fn with_social_login(mut self, enabled: bool) -> Self {
        self.social_login = enabled;
        self
    }

    /// Set whether magic-link login is enabled.
    #[must_use]
    pub fn with_magic_links(mut self, enabled: bool) -> Self {
        self.magic_links = enabled;
        self
    }

    /// Set whether passkeys are enabled.
    #[must_use]
    pub fn with_passkeys(mut self, enabled: bool) -> Self {
        self.passkeys = enabled;
        self
    }

    /// Set whether TOTP multi-factor authentication is enabled.
    #[must_use]
    pub fn with_totp_mfa(mut self, enabled: bool) -> Self {
        self.totp_mfa = enabled;
        self
    }

    /// Set whether e-mail verification is required.
    #[must_use]
    pub fn with_email_verification(mut self, enabled: bool) -> Self {
        self.email_verification = enabled;
        self
    }

    /// Set whether password reset is enabled.
    #[must_use]
    pub fn with_password_reset(mut self, enabled: bool) -> Self {
        self.password_reset = enabled;
        self
    }

    /// Set whether session management is enabled.
    #[must_use]
    pub fn with_session_management(mut self, enabled: bool) -> Self {
        self.session_management = enabled;
        self
    }

    /// Set the route prefix.
    #[must_use]
    pub fn with_route_prefix(mut self, prefix: impl Into<String>) -> Self {
        self.route_prefix = prefix.into();
        self
    }

    /// Set the post-login redirect target.
    #[must_use]
    pub fn with_home_redirect(mut self, redirect: impl Into<String>) -> Self {
        self.home_redirect = redirect.into();
        self
    }

    /// Set the per-minute login rate limit.
    #[must_use]
    pub fn with_login_rate_limit_per_min(mut self, limit: u32) -> Self {
        self.login_rate_limit_per_min = limit;
        self
    }

    /// Replace the passkey configuration.
    #[must_use]
    pub fn with_passkey(mut self, passkey: PasskeyConfig) -> Self {
        self.passkey = passkey;
        self
    }

    /// Replace the magic-link configuration.
    #[must_use]
    pub fn with_magic_link(mut self, magic_link: MagicLinkConfig) -> Self {
        self.magic_link = magic_link;
        self
    }

    /// Replace the TOTP configuration.
    #[must_use]
    pub fn with_totp(mut self, totp: TotpConfig) -> Self {
        self.totp = totp;
        self
    }

    /// Replace the social login configuration.
    #[must_use]
    pub fn with_social(mut self, social: SocialAuthConfig) -> Self {
        self.social = social;
        self
    }
}

/// WebAuthn relying party configuration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PasskeyConfig {
    /// Relying party ID, the bare host name browsers bind credentials to.
    pub rp_id: String,
    /// Human-readable relying party name shown in browser prompts.
    pub rp_name: String,
    /// Allowed ceremony origins, each a bare `scheme://host[:port]`.
    pub allowed_origins: Vec<String>,
    /// Ceremony timeout in milliseconds.
    pub timeout_ms: u64,
    /// Allow `http://localhost`, `http://127.0.0.1`, and `http://[::1]` origins.
    pub allow_insecure_localhost: bool,
}

impl Default for PasskeyConfig {
    fn default() -> Self {
        Self {
            rp_id: String::new(),
            rp_name: String::new(),
            allowed_origins: Vec::new(),
            timeout_ms: 60_000,
            allow_insecure_localhost: false,
        }
    }
}

impl PasskeyConfig {
    /// Validate relying party ID, allowed origins, and timeout.
    ///
    /// Rules: `rp_id` must be a bare non-wildcard host; `allowed_origins` must
    /// be non-empty bare origins (scheme + host + optional port, no path,
    /// query, fragment, or credentials) with no wildcards; origins must use
    /// `https` unless `allow_insecure_localhost` is set and the host is
    /// `localhost`, `127.0.0.1`, or `[::1]`; `timeout_ms` must be non-zero.
    ///
    /// # Errors
    ///
    /// Returns [`AuthError::InvalidConfig`] when any rule is violated.
    pub fn validate(&self) -> Result<(), AuthError> {
        let rp_id = self.rp_id.as_str();
        if rp_id.trim().is_empty() {
            return Err(AuthError::InvalidConfig(
                "passkey rp_id must not be empty".to_owned(),
            ));
        }
        if rp_id.contains('*') {
            return Err(AuthError::InvalidConfig(
                "passkey rp_id must not contain a wildcard".to_owned(),
            ));
        }
        if rp_id.chars().any(|c| c.is_whitespace() || c.is_control())
            || rp_id.contains('/')
            || rp_id.contains(':')
        {
            return Err(AuthError::InvalidConfig(
                "passkey rp_id must be a bare host name without scheme, port, or path".to_owned(),
            ));
        }
        if self.allowed_origins.is_empty() {
            return Err(AuthError::InvalidConfig(
                "passkey allowed_origins must not be empty".to_owned(),
            ));
        }
        if self.timeout_ms == 0 {
            return Err(AuthError::InvalidConfig(
                "passkey timeout_ms must be greater than zero".to_owned(),
            ));
        }
        for origin in &self.allowed_origins {
            self.validate_origin(origin)?;
        }
        Ok(())
    }

    fn validate_origin(&self, origin: &str) -> Result<(), AuthError> {
        if origin.contains('*') {
            return Err(AuthError::InvalidConfig(format!(
                "passkey origin `{origin}` must not contain a wildcard"
            )));
        }
        if origin.chars().any(|c| c.is_whitespace() || c.is_control()) {
            return Err(AuthError::InvalidConfig(format!(
                "passkey origin `{origin}` must not contain whitespace or control characters"
            )));
        }
        let url = url::Url::parse(origin).map_err(|error| {
            AuthError::InvalidConfig(format!("invalid passkey origin `{origin}`: {error}"))
        })?;
        if !url.username().is_empty() || url.password().is_some() {
            return Err(AuthError::InvalidConfig(format!(
                "passkey origin `{origin}` must not contain credentials"
            )));
        }
        if url.query().is_some() || url.fragment().is_some() {
            return Err(AuthError::InvalidConfig(format!(
                "passkey origin `{origin}` must not contain a query or fragment"
            )));
        }
        if url.path() != "/" {
            return Err(AuthError::InvalidConfig(format!(
                "passkey origin `{origin}` must not contain a path"
            )));
        }
        let host = url.host_str().unwrap_or_default();
        if host.is_empty() {
            return Err(AuthError::InvalidConfig(format!(
                "passkey origin `{origin}` must contain a host"
            )));
        }
        let rp_id_norm = self.rp_id.trim().trim_end_matches('.').to_ascii_lowercase();
        let host_norm = host.trim_end_matches('.').to_ascii_lowercase();
        let matches_rp_id = host_norm == rp_id_norm
            || host_norm.ends_with(&format!(".{rp_id_norm}"));
        match url.scheme() {
            "https" => {
                if matches_rp_id {
                    Ok(())
                } else {
                    Err(AuthError::InvalidConfig(format!(
                        "passkey origin `{origin}` host `{host}` does not match rp_id `{}`",
                        self.rp_id
                    )))
                }
            }
            "http" => {
                let is_localhost = host.eq_ignore_ascii_case("localhost")
                    || host == "127.0.0.1"
                    || host == "[::1]"
                    || host == "::1";
                if self.allow_insecure_localhost && is_localhost {
                    if matches_rp_id || rp_id_norm == "localhost" {
                        Ok(())
                    } else {
                        Err(AuthError::InvalidConfig(format!(
                            "passkey origin `{origin}` host `{host}` does not match rp_id `{}`",
                            self.rp_id
                        )))
                    }
                } else if is_localhost {
                    Err(AuthError::InvalidConfig(format!(
                        "passkey origin `{origin}` uses http and requires allow_insecure_localhost"
                    )))
                } else {
                    Err(AuthError::InvalidConfig(format!(
                        "passkey origin `{origin}` must use https"
                    )))
                }
            }
            scheme => Err(AuthError::InvalidConfig(format!(
                "passkey origin `{origin}` uses unsupported scheme `{scheme}`"
            ))),
        }
    }
}

/// Magic-link login configuration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct MagicLinkConfig {
    /// Lifetime of a stored magic-link token, in seconds.
    pub token_ttl_secs: u64,
    /// Lifetime of the signed confirmation URL, in seconds.
    pub signed_url_ttl_secs: u64,
    /// Maximum magic-link requests per IP per minute.
    pub ip_rate_limit_per_min: u32,
    /// Maximum magic-link requests per e-mail address per minute.
    pub email_rate_limit_per_min: u32,
}

impl Default for MagicLinkConfig {
    fn default() -> Self {
        Self {
            token_ttl_secs: 900,
            signed_url_ttl_secs: 960,
            ip_rate_limit_per_min: 10,
            email_rate_limit_per_min: 5,
        }
    }
}

impl MagicLinkConfig {
    /// Validate magic-link lifetimes and rate limits.
    ///
    /// # Errors
    ///
    /// Returns [`AuthError::InvalidConfig`] when a lifetime or limit is zero,
    /// or when the signed URL would expire before the stored token.
    pub fn validate(&self) -> Result<(), AuthError> {
        if self.token_ttl_secs == 0 {
            return Err(AuthError::InvalidConfig(
                "magic_link.token_ttl_secs must be greater than zero".to_owned(),
            ));
        }
        if self.signed_url_ttl_secs < self.token_ttl_secs {
            return Err(AuthError::InvalidConfig(
                "magic_link.signed_url_ttl_secs must be at least token_ttl_secs".to_owned(),
            ));
        }
        if self.ip_rate_limit_per_min == 0 {
            return Err(AuthError::InvalidConfig(
                "magic_link.ip_rate_limit_per_min must be greater than zero".to_owned(),
            ));
        }
        if self.email_rate_limit_per_min == 0 {
            return Err(AuthError::InvalidConfig(
                "magic_link.email_rate_limit_per_min must be greater than zero".to_owned(),
            ));
        }
        Ok(())
    }
}

/// TOTP multi-factor authentication configuration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct TotpConfig {
    /// Issuer label shown in authenticator apps.
    pub issuer: String,
    /// Base32 secret length in characters (must be at least 26 for 128-bit secrets).
    pub secret_length: usize,
    /// Number of time steps accepted before and after the current step.
    pub window: u32,
    /// Number of one-time recovery codes generated per enrollment.
    pub recovery_code_count: usize,
}

impl Default for TotpConfig {
    fn default() -> Self {
        Self {
            issuer: DEFAULT_APP_NAME.to_owned(),
            secret_length: 32,
            window: 1,
            recovery_code_count: 8,
        }
    }
}

impl TotpConfig {
    /// Validate TOTP enrollment parameters.
    ///
    /// # Errors
    ///
    /// Returns [`AuthError::InvalidConfig`] when the secret is shorter than 26
    /// characters, the issuer is empty, or no recovery codes are configured.
    pub fn validate(&self) -> Result<(), AuthError> {
        if self.secret_length < 26 {
            return Err(AuthError::InvalidConfig(
                "totp.secret_length must be at least 26".to_owned(),
            ));
        }
        if self.issuer.trim().is_empty() {
            return Err(AuthError::InvalidConfig(
                "totp.issuer must not be empty".to_owned(),
            ));
        }
        if self.recovery_code_count == 0 {
            return Err(AuthError::InvalidConfig(
                "totp.recovery_code_count must be at least 1".to_owned(),
            ));
        }
        Ok(())
    }
}

/// Social login configuration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SocialAuthConfig {
    /// Provider identifiers enabled for this application.
    pub enabled_providers: Vec<String>,
    /// Auto-link a provider identity to an existing user when the provider
    /// reports a verified e-mail that matches the account.
    pub allow_verified_email_auto_link: bool,
}

impl Default for SocialAuthConfig {
    fn default() -> Self {
        Self {
            enabled_providers: vec![
                "google".to_owned(),
                "github".to_owned(),
                "microsoft".to_owned(),
            ],
            allow_verified_email_auto_link: true,
        }
    }
}

impl SocialAuthConfig {
    /// Validate the configured provider identifiers.
    ///
    /// # Errors
    ///
    /// Returns [`AuthError::InvalidConfig`] when a provider id is blank,
    /// contains whitespace or control characters, or is duplicated.
    pub fn validate(&self) -> Result<(), AuthError> {
        let mut seen = std::collections::BTreeSet::new();
        for provider in &self.enabled_providers {
            if provider.trim().is_empty()
                || provider.chars().any(|c| c.is_whitespace() || c.is_control())
            {
                return Err(AuthError::InvalidConfig(
                    "social provider ids must be non-empty without whitespace".to_owned(),
                ));
            }
            if !seen.insert(provider.as_str()) {
                return Err(AuthError::InvalidConfig(format!(
                    "social provider `{provider}` is listed more than once"
                )));
            }
        }
        Ok(())
    }
}
