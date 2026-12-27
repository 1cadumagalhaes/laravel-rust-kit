//! Auth mail configuration and delivery service.
//!
//! [`AuthMailSettings`] captures the selected driver plus its transport
//! settings and redacts every secret in `Debug`. [`configure_auth_mail`] wires
//! the settings into `laravel::config::Config`, including the `kit-mail-smtp`
//! mailer and its DMARC-aligned default sender. [`AuthMailService`] wraps
//! `kit_core::mail::AuthMailer` for handlers.

use std::fmt;
use std::sync::Arc;

use kit_core::mail::{
    AuthMailConfig, AuthMailDriver, AuthMailer, EmailVerificationMail, LaravelAuthMailer,
    MagicLinkMail, PasswordResetMail,
};
use kit_core::mail_postmark::{POSTMARK_DRIVER_NAME, PostmarkConfig, postmark_mailer_config};
use kit_mail_smtp::SmtpConfig;
use laravel::config::mail::{MailerConfig, Resend, Ses};
use laravel::mail::Address;

use crate::error::AuthError;

/// Configuration for the auth module's outbound mail.
///
/// The `Debug` implementation redacts SMTP credentials, the Resend API key,
/// and the Postmark server token.
#[derive(Clone)]
pub struct AuthMailSettings {
    /// Driver and sender identity used by `LaravelAuthMailer`.
    pub mail: AuthMailConfig,
    /// SMTP transport settings, required for [`AuthMailDriver::Smtp`].
    pub smtp: Option<SmtpConfig>,
    /// Resend API key, required for [`AuthMailDriver::Resend`].
    pub resend_api_key: Option<String>,
    /// Optional Amazon SES region, used for [`AuthMailDriver::Ses`].
    pub ses_region: Option<String>,
    /// Postmark server token, required for [`AuthMailDriver::Postmark`].
    pub postmark_token: Option<String>,
    /// Optional Postmark message stream override.
    pub postmark_message_stream: Option<String>,
    /// Optional Postmark API base URL override.
    pub postmark_base_url: Option<String>,
    /// Optional Postmark request timeout override, in seconds.
    pub postmark_timeout_secs: Option<u64>,
}

impl fmt::Debug for AuthMailSettings {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AuthMailSettings")
            .field("mail", &self.mail)
            .field("smtp", &self.smtp)
            .field(
                "resend_api_key",
                &self.resend_api_key.as_ref().map(|_| "[redacted]"),
            )
            .field("ses_region", &self.ses_region)
            .field(
                "postmark_token",
                &self.postmark_token.as_ref().map(|_| "[redacted]"),
            )
            .field("postmark_message_stream", &self.postmark_message_stream)
            .field("postmark_base_url", &self.postmark_base_url)
            .field("postmark_timeout_secs", &self.postmark_timeout_secs)
            .finish()
    }
}

impl AuthMailSettings {
    fn for_driver(driver: AuthMailDriver, from: impl Into<String>) -> Self {
        Self {
            mail: AuthMailConfig::new(driver, from),
            smtp: None,
            resend_api_key: None,
            ses_region: None,
            postmark_token: None,
            postmark_message_stream: None,
            postmark_base_url: None,
            postmark_timeout_secs: None,
        }
    }

    /// Log-driver settings (writes mail to the application log).
    #[must_use]
    pub fn log(from: impl Into<String>) -> Self {
        Self::for_driver(AuthMailDriver::Log, from)
    }

    /// SMTP settings.
    #[must_use]
    pub fn smtp(from: impl Into<String>, smtp_config: SmtpConfig) -> Self {
        Self {
            smtp: Some(smtp_config),
            ..Self::for_driver(AuthMailDriver::Smtp, from)
        }
    }

    /// Resend settings.
    #[must_use]
    pub fn resend(from: impl Into<String>, api_key: impl Into<String>) -> Self {
        Self {
            resend_api_key: Some(api_key.into()),
            ..Self::for_driver(AuthMailDriver::Resend, from)
        }
    }

    /// Amazon SES settings with an explicit region.
    #[must_use]
    pub fn ses(from: impl Into<String>, region: impl Into<String>) -> Self {
        Self {
            ses_region: Some(region.into()),
            ..Self::for_driver(AuthMailDriver::Ses, from)
        }
    }

    /// Postmark settings.
    #[must_use]
    pub fn postmark(from: impl Into<String>, server_token: impl Into<String>) -> Self {
        Self {
            postmark_token: Some(server_token.into()),
            ..Self::for_driver(AuthMailDriver::Postmark, from)
        }
    }

    /// Set the sender display name.
    #[must_use]
    pub fn with_from_name(mut self, name: impl Into<String>) -> Self {
        self.mail = self.mail.with_from_name(name);
        self
    }

    /// Override the Postmark message stream.
    #[must_use]
    pub fn with_postmark_message_stream(mut self, stream: impl Into<String>) -> Self {
        self.postmark_message_stream = Some(stream.into());
        self
    }

    /// Override the Postmark API base URL.
    #[must_use]
    pub fn with_postmark_base_url(mut self, base_url: impl Into<String>) -> Self {
        self.postmark_base_url = Some(base_url.into());
        self
    }

    /// Override the Postmark request timeout in seconds.
    #[must_use]
    pub fn with_postmark_timeout_secs(mut self, timeout_secs: u64) -> Self {
        self.postmark_timeout_secs = Some(timeout_secs);
        self
    }

    /// Build and validate a [`PostmarkConfig`] from these settings.
    ///
    /// # Errors
    ///
    /// Returns [`AuthError::InvalidConfig`] when the server token is missing,
    /// blank, or contains whitespace/control characters, or when any Postmark
    /// override fails validation.
    pub fn postmark_config(&self) -> Result<PostmarkConfig, AuthError> {
        let token = self.postmark_token.as_deref().ok_or_else(|| {
            AuthError::InvalidConfig("postmark driver requires a server token".to_owned())
        })?;
        if token.trim().is_empty() || token.chars().any(|c| c.is_whitespace() || c.is_control()) {
            return Err(AuthError::InvalidConfig(
                "postmark server token must be non-empty without whitespace or control characters"
                    .to_owned(),
            ));
        }
        let mut config = PostmarkConfig::new(token);
        if let Some(stream) = &self.postmark_message_stream {
            config = config.with_message_stream(stream.clone());
        }
        if let Some(base_url) = &self.postmark_base_url {
            config = config.with_base_url(base_url.clone());
        }
        if let Some(timeout_secs) = self.postmark_timeout_secs {
            config = config.with_timeout_secs(timeout_secs);
        }
        config
            .validate()
            .map_err(|error| AuthError::InvalidConfig(error.to_string()))?;
        Ok(config)
    }

    /// Validate the settings for the selected driver.
    ///
    /// # Errors
    ///
    /// Returns [`AuthError::InvalidConfig`] when the sender is invalid, the
    /// driver's required transport settings are missing or invalid, or a
    /// secret is blank.
    pub fn validate(&self) -> Result<(), AuthError> {
        self.mail
            .validate()
            .map_err(|error| AuthError::InvalidConfig(error.to_string()))?;
        match &self.mail.driver {
            AuthMailDriver::Log => {}
            AuthMailDriver::Smtp => {
                let smtp = self.smtp.as_ref().ok_or_else(|| {
                    AuthError::InvalidConfig(
                        "smtp driver requires smtp transport settings".to_owned(),
                    )
                })?;
                smtp.validate()
                    .map_err(|error| AuthError::InvalidConfig(error.to_string()))?;
            }
            AuthMailDriver::Resend => {
                let key = self.resend_api_key.as_deref().ok_or_else(|| {
                    AuthError::InvalidConfig("resend driver requires an API key".to_owned())
                })?;
                if key.trim().is_empty()
                    || key.chars().any(|c| c.is_whitespace() || c.is_control())
                {
                    return Err(AuthError::InvalidConfig(
                        "resend API key must be non-empty without whitespace or control characters"
                            .to_owned(),
                    ));
                }
            }
            AuthMailDriver::Ses => {
                if self.ses_region.as_deref().is_some_and(|region| {
                    region.trim().is_empty()
                        || region.chars().any(|c| c.is_whitespace() || c.is_control())
                }) {
                    return Err(AuthError::InvalidConfig(
                        "ses region must be non-empty without whitespace or control characters"
                            .to_owned(),
                    ));
                }
            }
            AuthMailDriver::Postmark => {
                self.postmark_config().map(|_| ())?;
            }
            AuthMailDriver::Custom(_) => {}
        }
        Ok(())
    }
}

fn sender_address(mail: &AuthMailConfig) -> Address {
    let address = Address::new(mail.from_address.as_str());
    match &mail.from_name {
        Some(name) => address.with_name(name.as_str()),
        None => address,
    }
}

/// Apply auth mail settings to the Laravel mail configuration.
///
/// Registers the selected mailer in `config.mail.mailers`, makes it the
/// default mailer, and sets `config.mail.from` from the auth sender. For SMTP,
/// `SmtpConfig::apply_default_from` runs after so the SMTP sender wins and
/// stays DMARC-aligned with the transport credentials.
///
/// # Errors
///
/// Returns [`AuthError::InvalidConfig`] when `settings` is invalid or a
/// custom driver names a mailer that is not configured.
pub fn configure_auth_mail(
    config: &mut laravel::config::Config,
    settings: &AuthMailSettings,
) -> Result<(), AuthError> {
    settings.validate()?;
    config.mail.from = sender_address(&settings.mail);
    match &settings.mail.driver {
        AuthMailDriver::Log => {
            config.mail.add_mailer("log", MailerConfig::Log);
            config.mail.default = "log".to_owned();
        }
        AuthMailDriver::Smtp => {
            let smtp = settings.smtp.as_ref().ok_or_else(|| {
                AuthError::InvalidConfig(
                    "smtp driver requires smtp transport settings".to_owned(),
                )
            })?;
            config.mail.add_mailer(
                kit_mail_smtp::SMTP_DRIVER_NAME,
                kit_mail_smtp::mailer_config(smtp.clone()),
            );
            smtp.apply_default_from(&mut config.mail);
            config.mail.default = kit_mail_smtp::SMTP_DRIVER_NAME.to_owned();
        }
        AuthMailDriver::Resend => {
            let key = settings.resend_api_key.as_deref().ok_or_else(|| {
                AuthError::InvalidConfig("resend driver requires an API key".to_owned())
            })?;
            config
                .mail
                .add_mailer("resend", Resend::new(key.to_owned()));
            config.mail.default = "resend".to_owned();
        }
        AuthMailDriver::Ses => {
            let mut ses = Ses::new();
            if let Some(region) = &settings.ses_region {
                ses = ses.region(region.clone());
            }
            config.mail.add_mailer("ses", ses);
            config.mail.default = "ses".to_owned();
        }
        AuthMailDriver::Postmark => {
            let postmark = settings.postmark_config()?;
            config
                .mail
                .add_mailer(POSTMARK_DRIVER_NAME, postmark_mailer_config(postmark));
            config.mail.default = POSTMARK_DRIVER_NAME.to_owned();
        }
        AuthMailDriver::Custom(name) => {
            if !config.mail.mailers.contains_key(name.as_str()) {
                return Err(AuthError::InvalidConfig(format!(
                    "custom mailer `{name}` is not configured in laravel mail settings"
                )));
            }
            config.mail.default = name.clone();
        }
    }
    Ok(())
}

/// Service wrapper around the configured [`AuthMailer`].
#[derive(Clone)]
pub struct AuthMailService {
    mailer: Arc<dyn AuthMailer>,
    mailer_name: String,
}

impl fmt::Debug for AuthMailService {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AuthMailService")
            .field("mailer", &self.mailer_name)
            .finish()
    }
}

impl AuthMailService {
    /// Wrap a custom [`AuthMailer`].
    #[must_use]
    pub fn new(mailer: Arc<dyn AuthMailer>) -> Self {
        Self {
            mailer,
            mailer_name: "custom".to_owned(),
        }
    }

    /// Build the `LaravelAuthMailer` for `config`.
    ///
    /// # Errors
    ///
    /// Returns [`AuthError::InvalidConfig`] when `config` is invalid.
    pub fn from_config(config: AuthMailConfig) -> Result<Self, AuthError> {
        let mailer_name = config.driver.mailer_name().to_owned();
        let mailer = LaravelAuthMailer::new(config)
            .map_err(|error| AuthError::InvalidConfig(error.to_string()))?;
        Ok(Self {
            mailer: Arc::new(mailer),
            mailer_name,
        })
    }

    /// Send an e-mail verification message.
    ///
    /// # Errors
    ///
    /// Returns [`AuthError::Mail`] when delivery fails.
    pub async fn send_verification(
        &self,
        mail: &EmailVerificationMail,
    ) -> Result<(), AuthError> {
        self.mailer
            .send_verification(mail)
            .await
            .map_err(|error| AuthError::Mail(error.to_string()))
    }

    /// Send a password reset message.
    ///
    /// # Errors
    ///
    /// Returns [`AuthError::Mail`] when delivery fails.
    pub async fn send_password_reset(&self, mail: &PasswordResetMail) -> Result<(), AuthError> {
        self.mailer
            .send_password_reset(mail)
            .await
            .map_err(|error| AuthError::Mail(error.to_string()))
    }

    /// Send a magic sign-in link message.
    ///
    /// # Errors
    ///
    /// Returns [`AuthError::Mail`] when delivery fails.
    pub async fn send_magic_link(&self, mail: &MagicLinkMail) -> Result<(), AuthError> {
        self.mailer
            .send_magic_link(mail)
            .await
            .map_err(|error| AuthError::Mail(error.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use laravel::config::Env;

    use super::*;

    const SERVER_TOKEN: &str = "PM-SERVER-TOKEN-SENTINEL-9f3a";

    #[test]
    fn postmark_settings_select_the_driver_and_redact_the_token() {
        let settings = AuthMailSettings::postmark("auth@example.test", SERVER_TOKEN);
        assert_eq!(settings.mail.driver, AuthMailDriver::Postmark);
        assert_eq!(settings.mail.driver.mailer_name(), POSTMARK_DRIVER_NAME);
        assert_eq!(settings.postmark_token.as_deref(), Some(SERVER_TOKEN));
        assert!(settings.validate().is_ok());

        let debug = format!("{settings:?}");
        assert!(!debug.contains(SERVER_TOKEN), "{debug}");
        assert!(debug.contains("[redacted]"), "{debug}");
        assert!(debug.contains("auth@example.test"), "{debug}");

        // A driver constructed through `for_driver` starts with no secrets.
        let log = AuthMailSettings::log("auth@example.test");
        assert!(log.postmark_token.is_none());
        assert!(log.resend_api_key.is_none());
        assert!(log.smtp.is_none());
        assert!(log.ses_region.is_none());
    }

    #[test]
    fn postmark_validation_fails_closed_without_a_usable_token() {
        let missing = AuthMailSettings {
            postmark_token: None,
            ..AuthMailSettings::postmark("auth@example.test", SERVER_TOKEN)
        };
        let error = missing
            .validate()
            .expect_err("postmark needs a server token");
        assert!(error.to_string().contains("server token"), "{error}");
        assert!(configure_auth_mail_into_default(&missing).is_err());

        for token in ["", "   ", "tok en", "tok\ten", "tok\nen"] {
            let settings = AuthMailSettings::postmark("auth@example.test", token);
            assert!(
                settings.validate().is_err(),
                "{token:?} must be rejected"
            );
        }
    }

    fn configure_auth_mail_into_default(
        settings: &AuthMailSettings,
    ) -> Result<(), AuthError> {
        let mut config = laravel::config::Config::from_env(&Env::default());
        configure_auth_mail(&mut config, settings)
    }

    #[test]
    fn configure_auth_mail_registers_the_postmark_mailer_as_default() {
        let settings = AuthMailSettings::postmark("auth@example.test", SERVER_TOKEN)
            .with_from_name("Kit Auth");
        let mut config = laravel::config::Config::from_env(&Env::default());

        configure_auth_mail(&mut config, &settings).expect("configure postmark mail");

        assert_eq!(config.mail.default, POSTMARK_DRIVER_NAME);
        assert_eq!(
            config
                .mail
                .mailers
                .get(POSTMARK_DRIVER_NAME)
                .map(|mailer| mailer.driver()),
            Some(POSTMARK_DRIVER_NAME)
        );
        assert_eq!(config.mail.from.email(), "auth@example.test");
        assert_eq!(config.mail.from.name(), Some("Kit Auth"));

        // The server token must not reach the config's `Debug` output.
        let debug = format!("{:?}", config.mail.mailers);
        assert!(!debug.contains(SERVER_TOKEN), "{debug}");

        // The auth mailer built from the same settings names the postmark mailer.
        let mailer = AuthMailService::from_config(settings.mail.clone()).expect("a valid mailer");
        assert_eq!(format!("{mailer:?}"), "AuthMailService { mailer: \"postmark\" }");
    }

    #[test]
    fn postmark_overrides_survive_configure_auth_mail_and_keep_token_redacted() {
        let settings = AuthMailSettings::postmark("auth@example.test", SERVER_TOKEN)
            .with_postmark_message_stream("transactional-eu")
            .with_postmark_base_url("https://postmark.internal.test")
            .with_postmark_timeout_secs(25);
        let debug = format!("{settings:?}");
        assert!(!debug.contains(SERVER_TOKEN), "{debug}");
        assert!(debug.contains("transactional-eu"), "{debug}");
        assert!(debug.contains("https://postmark.internal.test"), "{debug}");
        assert!(debug.contains("25"), "{debug}");

        let mut config = laravel::config::Config::from_env(&Env::default());
        configure_auth_mail(&mut config, &settings).expect("configure postmark overrides");

        let stored = match config
            .mail
            .mailers
            .get(POSTMARK_DRIVER_NAME)
            .expect("postmark mailer registered")
        {
            MailerConfig::Custom(custom) => laravel::config::DriverSettings::downcast::<PostmarkConfig>(
                custom.settings.as_ref(),
                POSTMARK_DRIVER_NAME,
            )
            .expect("postmark settings stored"),
            other => panic!("expected custom mailer config, got {other:?}"),
        };
        assert_eq!(stored.server_token, SERVER_TOKEN);
        assert_eq!(stored.message_stream, "transactional-eu");
        assert_eq!(stored.base_url, "https://postmark.internal.test");
        assert_eq!(stored.timeout_secs, 25);

        let mailers_debug = format!("{:?}", config.mail.mailers);
        assert!(!mailers_debug.contains(SERVER_TOKEN), "{mailers_debug}");
    }

    #[test]
    fn postmark_invalid_overrides_fail_validation() {
        let bad_stream = AuthMailSettings::postmark("auth@example.test", SERVER_TOKEN)
            .with_postmark_message_stream("bad stream");
        assert!(bad_stream.validate().is_err());

        let bad_url = AuthMailSettings::postmark("auth@example.test", SERVER_TOKEN)
            .with_postmark_base_url("ftp://postmark.example.test");
        assert!(bad_url.validate().is_err());

        let bad_timeout = AuthMailSettings::postmark("auth@example.test", SERVER_TOKEN)
            .with_postmark_timeout_secs(0);
        assert!(bad_timeout.validate().is_err());
    }
}
