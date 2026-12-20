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
use kit_mail_smtp::SmtpConfig;
use laravel::config::mail::{MailerConfig, Resend, Ses};
use laravel::mail::Address;

use crate::error::AuthError;

/// Configuration for the auth module's outbound mail.
///
/// The `Debug` implementation redacts SMTP credentials and the Resend API key.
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

    /// Set the sender display name.
    #[must_use]
    pub fn with_from_name(mut self, name: impl Into<String>) -> Self {
        self.mail = self.mail.with_from_name(name);
        self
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
