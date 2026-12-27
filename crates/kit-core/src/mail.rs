//! Transactional auth mail contracts over `laravel::mail`.
//!
//! The [`AuthMailer`] trait decouples auth flows from the configured mailer
//! driver, and payload `Debug` implementations redact verification, reset,
//! magic-link, and invitation URLs so tokens never reach logs.

use std::fmt;

use async_trait::async_trait;
use laravel::mail::{Address, Message};
use serde::{Deserialize, Serialize};

use crate::i18n::IsoDateTime;
use crate::tenancy::AccountRole;

/// The mailer driver used for transactional auth mail.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AuthMailDriver {
    /// Laravel's `log` driver.
    Log,
    /// Resend.
    Resend,
    /// Amazon SES.
    Ses,
    /// SMTP (implemented by `kit-mail-smtp`).
    Smtp,
    /// Postmark (implemented by [`crate::mail_postmark`]).
    Postmark,
    /// A custom mailer name configured by the application.
    Custom(String),
}

impl AuthMailDriver {
    /// The Laravel mailer name to pass to `laravel::mail`.
    #[must_use]
    pub fn mailer_name(&self) -> &str {
        match self {
            Self::Log => "log",
            Self::Resend => "resend",
            Self::Ses => "ses",
            Self::Smtp => "smtp",
            Self::Postmark => crate::mail_postmark::POSTMARK_DRIVER_NAME,
            Self::Custom(name) => name.as_str(),
        }
    }
}

/// Configuration for sending transactional auth mail.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuthMailConfig {
    /// Mailer driver.
    pub driver: AuthMailDriver,
    /// Sender address.
    pub from_address: String,
    /// Optional sender display name.
    pub from_name: Option<String>,
}

impl AuthMailConfig {
    /// Build an auth mail configuration.
    #[must_use]
    pub fn new(driver: AuthMailDriver, from_address: impl Into<String>) -> Self {
        Self {
            driver,
            from_address: from_address.into(),
            from_name: None,
        }
    }

    /// Set the sender display name.
    #[must_use]
    pub fn with_from_name(mut self, from_name: impl Into<String>) -> Self {
        self.from_name = Some(from_name.into());
        self
    }

    /// Validate the sender address, the sender display name, and the custom
    /// driver name.
    ///
    /// # Errors
    ///
    /// Returns [`AuthMailError::InvalidConfig`] when `from_address` is empty,
    /// contains whitespace or control characters, or lacks an `@` with non-empty
    /// local and domain parts, when `from_name` contains a control character
    /// (CR, LF, NUL, ... — a display name may contain spaces, so whitespace
    /// alone is not rejected), or when a custom driver name is blank or
    /// contains whitespace or control characters.
    pub fn validate(&self) -> Result<(), AuthMailError> {
        let address = self.from_address.as_str();
        if address.is_empty()
            || address.trim().is_empty()
            || address
                .chars()
                .any(|character| character.is_whitespace() || character.is_control())
        {
            return Err(AuthMailError::InvalidConfig(
                "from_address must be a non-empty e-mail address without whitespace or control characters".into(),
            ));
        }
        let Some((local, domain)) = address.split_once('@') else {
            return Err(AuthMailError::InvalidConfig(
                "from_address must contain `@`".into(),
            ));
        };
        if local.is_empty() || domain.is_empty() || domain.contains('@') {
            return Err(AuthMailError::InvalidConfig(
                "from_address must have non-empty local and domain parts".into(),
            ));
        }

        if let Some(name) = &self.from_name
            && name.chars().any(char::is_control)
        {
            return Err(AuthMailError::InvalidConfig(
                "from_name must not contain control characters".into(),
            ));
        }

        if let AuthMailDriver::Custom(name) = &self.driver
            && (name.trim().is_empty()
                || name
                    .chars()
                    .any(|character| character.is_whitespace() || character.is_control()))
        {
            return Err(AuthMailError::InvalidConfig(
                "a custom mailer name must be non-empty without whitespace or control characters"
                    .into(),
            ));
        }

        Ok(())
    }
}

/// An email verification message.
#[derive(Clone, PartialEq, Eq)]
pub struct EmailVerificationMail {
    /// Recipient e-mail address.
    pub to: String,
    /// Optional recipient display name.
    pub recipient_name: Option<String>,
    /// Verification link (secret; redacted in `Debug`).
    pub verification_url: String,
    /// When the link expires.
    pub expires_at: Option<IsoDateTime>,
}

impl fmt::Debug for EmailVerificationMail {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("EmailVerificationMail")
            .field("to", &self.to)
            .field("recipient_name", &self.recipient_name)
            .field("verification_url", &"[redacted]")
            .field("expires_at", &self.expires_at)
            .finish()
    }
}

/// A password reset message.
#[derive(Clone, PartialEq, Eq)]
pub struct PasswordResetMail {
    /// Recipient e-mail address.
    pub to: String,
    /// Optional recipient display name.
    pub recipient_name: Option<String>,
    /// Password reset link (secret; redacted in `Debug`).
    pub reset_url: String,
    /// When the link expires.
    pub expires_at: Option<IsoDateTime>,
}

impl fmt::Debug for PasswordResetMail {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PasswordResetMail")
            .field("to", &self.to)
            .field("recipient_name", &self.recipient_name)
            .field("reset_url", &"[redacted]")
            .field("expires_at", &self.expires_at)
            .finish()
    }
}

/// A magic sign-in link message.
#[derive(Clone, PartialEq, Eq)]
pub struct MagicLinkMail {
    /// Recipient e-mail address.
    pub to: String,
    /// Magic link (secret; redacted in `Debug`).
    pub magic_link_url: String,
    /// When the link expires.
    pub expires_at: Option<IsoDateTime>,
}

impl fmt::Debug for MagicLinkMail {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("MagicLinkMail")
            .field("to", &self.to)
            .field("magic_link_url", &"[redacted]")
            .field("expires_at", &self.expires_at)
            .finish()
    }
}

/// An organization invitation message.
#[derive(Clone, PartialEq, Eq)]
pub struct OrgInvitationMail {
    /// Invitee e-mail address.
    pub to: String,
    /// Organization display name.
    pub organization_name: String,
    /// Name of the user who sent the invitation.
    pub inviter_name: String,
    /// Role offered to the invitee.
    pub role: AccountRole,
    /// Acceptance link (secret; redacted in `Debug`).
    pub accept_url: String,
    /// When the invitation expires.
    pub expires_at: Option<IsoDateTime>,
}

impl fmt::Debug for OrgInvitationMail {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OrgInvitationMail")
            .field("to", &self.to)
            .field("organization_name", &self.organization_name)
            .field("inviter_name", &self.inviter_name)
            .field("role", &self.role)
            .field("accept_url", &"[redacted]")
            .field("expires_at", &self.expires_at)
            .finish()
    }
}

/// Errors from auth mail configuration or delivery.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum AuthMailError {
    /// The mail configuration is invalid.
    #[error("invalid auth mail configuration: {0}")]
    InvalidConfig(String),
    /// The mail transport failed.
    #[error("auth mail delivery failed: {0}")]
    Delivery(String),
}

/// Sends transactional auth mail.
#[async_trait]
pub trait AuthMailer: Send + Sync {
    /// Send an e-mail verification message.
    ///
    /// # Errors
    ///
    /// Returns [`AuthMailError`] when the mail cannot be rendered or delivered.
    async fn send_verification(&self, mail: &EmailVerificationMail) -> Result<(), AuthMailError>;

    /// Send a password reset message.
    ///
    /// # Errors
    ///
    /// Returns [`AuthMailError`] when the mail cannot be rendered or delivered.
    async fn send_password_reset(&self, mail: &PasswordResetMail) -> Result<(), AuthMailError>;

    /// Send a magic sign-in link.
    ///
    /// # Errors
    ///
    /// Returns [`AuthMailError`] when the mail cannot be rendered or delivered.
    async fn send_magic_link(&self, mail: &MagicLinkMail) -> Result<(), AuthMailError>;

    /// Send an organization invitation.
    ///
    /// # Errors
    ///
    /// Returns [`AuthMailError`] when the mail cannot be rendered or delivered.
    async fn send_org_invitation(&self, mail: &OrgInvitationMail) -> Result<(), AuthMailError>;
}

/// The [`AuthMailer`] backed by `laravel::mail`.
#[derive(Debug, Clone)]
pub struct LaravelAuthMailer {
    config: AuthMailConfig,
}

impl LaravelAuthMailer {
    /// Build a mailer from a validated configuration.
    ///
    /// # Errors
    ///
    /// Returns [`AuthMailError::InvalidConfig`] when `config` is invalid.
    pub fn new(config: AuthMailConfig) -> Result<Self, AuthMailError> {
        config.validate()?;
        Ok(Self { config })
    }

    /// The configuration this mailer uses.
    #[must_use]
    pub fn config(&self) -> &AuthMailConfig {
        &self.config
    }

    fn sender(&self) -> Address {
        let address = Address::new(self.config.from_address.as_str());
        match &self.config.from_name {
            Some(name) => address.with_name(name.as_str()),
            None => address,
        }
    }

    async fn deliver(&self, to: &str, subject: &str, body: &str) -> Result<(), AuthMailError> {
        let message = Message::new()
            .from(self.sender())
            .subject(subject)
            .text(body);
        laravel::mail::to(to)
            .mailer(self.config.driver.mailer_name())
            .send(message)
            .await
            .map_err(|error| AuthMailError::Delivery(error.to_string()))?;
        Ok(())
    }
}

fn expiry_line(expires_at: Option<IsoDateTime>) -> String {
    match expires_at {
        Some(at) => format!("\nThis link expires at {at}."),
        None => String::new(),
    }
}

fn greeting(recipient_name: Option<&str>) -> String {
    match recipient_name {
        Some(name) if !name.trim().is_empty() => format!("Hi {name},"),
        _ => "Hi,".to_owned(),
    }
}

#[async_trait]
impl AuthMailer for LaravelAuthMailer {
    async fn send_verification(&self, mail: &EmailVerificationMail) -> Result<(), AuthMailError> {
        let subject = "Verify your email address";
        let body = format!(
            "{}\n\nConfirm your email address by opening this link:\n{}\n{}",
            greeting(mail.recipient_name.as_deref()),
            mail.verification_url,
            expiry_line(mail.expires_at)
        );
        self.deliver(&mail.to, subject, &body).await
    }

    async fn send_password_reset(&self, mail: &PasswordResetMail) -> Result<(), AuthMailError> {
        let subject = "Reset your password";
        let body = format!(
            "{}\n\nReset your password by opening this link:\n{}\n{}",
            greeting(mail.recipient_name.as_deref()),
            mail.reset_url,
            expiry_line(mail.expires_at)
        );
        self.deliver(&mail.to, subject, &body).await
    }

    async fn send_magic_link(&self, mail: &MagicLinkMail) -> Result<(), AuthMailError> {
        let subject = "Your magic sign-in link";
        let body = format!(
            "Hi,\n\nSign in by opening this link:\n{}\n{}",
            mail.magic_link_url,
            expiry_line(mail.expires_at)
        );
        self.deliver(&mail.to, subject, &body).await
    }

    async fn send_org_invitation(&self, mail: &OrgInvitationMail) -> Result<(), AuthMailError> {
        let subject = format!("You've been invited to {}", mail.organization_name);
        let body = format!(
            "Hi,\n\n{} invited you to join {} as {}.\nAccept the invitation by opening this link:\n{}\n{}",
            mail.inviter_name,
            mail.organization_name,
            mail.role,
            mail.accept_url,
            expiry_line(mail.expires_at)
        );
        self.deliver(&mail.to, &subject, &body).await
    }
}

#[cfg(test)]
mod tests {
    use laravel::Application;
    use laravel::config::Env;

    use super::*;

    #[test]
    fn mailer_names_match_drivers() {
        assert_eq!(AuthMailDriver::Log.mailer_name(), "log");
        assert_eq!(AuthMailDriver::Resend.mailer_name(), "resend");
        assert_eq!(AuthMailDriver::Ses.mailer_name(), "ses");
        assert_eq!(AuthMailDriver::Smtp.mailer_name(), "smtp");
        assert_eq!(AuthMailDriver::Postmark.mailer_name(), "postmark");
        assert_eq!(
            AuthMailDriver::Custom("mailgun".to_owned()).mailer_name(),
            "mailgun"
        );
    }

    #[test]
    fn postmark_driver_serializes_as_postmark() {
        let json = serde_json::to_string(&AuthMailDriver::Postmark).unwrap();
        assert_eq!(json, "\"postmark\"");
        let parsed: AuthMailDriver = serde_json::from_str("\"postmark\"").unwrap();
        assert_eq!(parsed, AuthMailDriver::Postmark);

        // `Custom` keeps the tagged form, so a caller cannot smuggle a built-in
        // driver name past the `Custom` arm.
        let custom = serde_json::to_string(&AuthMailDriver::Custom("mailgun".to_owned())).unwrap();
        assert_eq!(custom, "{\"custom\":\"mailgun\"}");
    }

    #[test]
    fn config_validation_rejects_bad_addresses_and_blank_custom_drivers() {
        let valid = AuthMailConfig::new(AuthMailDriver::Log, "auth@example.test")
            .with_from_name("Kit Auth");
        assert_eq!(valid.from_name.as_deref(), Some("Kit Auth"));
        assert!(valid.validate().is_ok());
        assert!(LaravelAuthMailer::new(valid).is_ok());

        for invalid in [
            "",
            "   ",
            "no-at-sign",
            "@example.test",
            "user@",
            "user @example.test",
            "user@example.test\n",
            "a@@b.test",
        ] {
            let config = AuthMailConfig::new(AuthMailDriver::Log, invalid);
            assert!(config.validate().is_err(), "{invalid:?} must be rejected");
        }

        for invalid_custom in ["", "   ", "\t", "mail gun", "mailgun\n", "mail\0gun"] {
            let config = AuthMailConfig::new(
                AuthMailDriver::Custom(invalid_custom.to_owned()),
                "auth@example.test",
            );
            assert!(config.validate().is_err(), "{invalid_custom:?} must be rejected");
        }

        // A display name may contain spaces but never a control character: CRLF
        // in the `From:` header is header injection.
        let spaced = AuthMailConfig::new(AuthMailDriver::Log, "auth@example.test")
            .with_from_name("Kit  Auth Team");
        assert!(spaced.validate().is_ok());

        for injected in [
            "Kit Auth\r\nBcc: eve@example.test",
            "Kit Auth\n",
            "Kit Auth\r",
            "Kit\0Auth",
        ] {
            let config = AuthMailConfig::new(AuthMailDriver::Log, "auth@example.test")
                .with_from_name(injected);
            match config.validate() {
                Err(AuthMailError::InvalidConfig(message)) => {
                    assert!(message.contains("from_name"), "{injected:?}: {message}");
                }
                other => panic!("{injected:?} must be rejected, got {other:?}"),
            }
            assert!(
                LaravelAuthMailer::new(config).is_err(),
                "{injected:?} must be rejected by the mailer"
            );
        }

        let custom = AuthMailConfig::new(
            AuthMailDriver::Custom("mailgun".to_owned()),
            "auth@example.test",
        );
        assert!(custom.validate().is_ok());
        assert!(LaravelAuthMailer::new(AuthMailConfig::new(AuthMailDriver::Smtp, "bad")).is_err());
    }

    #[test]
    fn payload_debug_redacts_secret_urls() {
        let verification_url = "https://app.example.test/verify?token=VERIFY_SECRET_123";
        let verification = EmailVerificationMail {
            to: "ada@example.test".to_owned(),
            recipient_name: Some("Ada".to_owned()),
            verification_url: verification_url.to_owned(),
            expires_at: None,
        };
        let debug = format!("{verification:?}");
        assert!(!debug.contains("VERIFY_SECRET_123"), "{debug}");
        assert!(!debug.contains(verification_url), "{debug}");
        assert!(debug.contains("[redacted]"), "{debug}");
        assert!(debug.contains("ada@example.test"), "{debug}");

        let reset_url = "https://app.example.test/reset?token=RESET_SECRET_456";
        let reset = PasswordResetMail {
            to: "ada@example.test".to_owned(),
            recipient_name: None,
            reset_url: reset_url.to_owned(),
            expires_at: None,
        };
        let debug = format!("{reset:?}");
        assert!(!debug.contains("RESET_SECRET_456"), "{debug}");
        assert!(!debug.contains(reset_url), "{debug}");
        assert!(debug.contains("[redacted]"), "{debug}");

        let magic_url = "https://app.example.test/magic?token=MAGIC_SECRET_789";
        let magic = MagicLinkMail {
            to: "ada@example.test".to_owned(),
            magic_link_url: magic_url.to_owned(),
            expires_at: None,
        };
        let debug = format!("{magic:?}");
        assert!(!debug.contains("MAGIC_SECRET_789"), "{debug}");
        assert!(!debug.contains(magic_url), "{debug}");
        assert!(debug.contains("[redacted]"), "{debug}");

        let accept_url = "https://app.example.test/invitations/accept?token=INVITE_SECRET_000";
        let invitation = OrgInvitationMail {
            to: "grace@example.test".to_owned(),
            organization_name: "Acme".to_owned(),
            inviter_name: "Ada".to_owned(),
            role: AccountRole::Admin,
            accept_url: accept_url.to_owned(),
            expires_at: None,
        };
        let debug = format!("{invitation:?}");
        assert!(!debug.contains("INVITE_SECRET_000"), "{debug}");
        assert!(!debug.contains(accept_url), "{debug}");
        assert!(debug.contains("[redacted]"), "{debug}");
        assert!(debug.contains("Acme"), "{debug}");
        assert!(debug.contains("Ada"), "{debug}");
        assert!(debug.contains("Admin"), "{debug}");
    }

    #[tokio::test]
    async fn laravel_auth_mailer_fails_cleanly_on_crlf_in_recipient_or_organization() {
        let app = Application::configure()
            .replace_env(Env::default())
            .create();

        app.scope(async || {
            let fake = laravel::mail::fake();
            let mailer = LaravelAuthMailer::new(AuthMailConfig::new(
                AuthMailDriver::Log,
                "auth@example.test",
            ))
            .expect("the config is valid; the payload is what injects CRLF");

            // CRLF in `to` is header injection into `To:`; Laravel's recipient
            // check rejects it and the failure surfaces as a delivery error.
            let error = mailer
                .send_magic_link(&MagicLinkMail {
                    to: "ada@example.test\r\nBcc: eve@example.test".to_owned(),
                    magic_link_url: "https://app.example.test/magic?token=t".to_owned(),
                    expires_at: None,
                })
                .await
                .unwrap_err();
            assert!(matches!(error, AuthMailError::Delivery(_)), "{error:?}");

            // CRLF in `organization_name` lands in the subject header, which is
            // validated at render time.
            let error = mailer
                .send_org_invitation(&OrgInvitationMail {
                    to: "grace@example.test".to_owned(),
                    organization_name: "Acme\r\nBcc: eve@example.test".to_owned(),
                    inviter_name: "Ada".to_owned(),
                    role: AccountRole::Admin,
                    accept_url: "https://app.example.test/accept?token=t".to_owned(),
                    expires_at: None,
                })
                .await
                .unwrap_err();
            assert!(matches!(error, AuthMailError::Delivery(_)), "{error:?}");

            assert_eq!(fake.sent::<Message>().len(), 0, "nothing may be sent");
        })
        .await;
    }

    #[tokio::test]
    async fn laravel_auth_mailer_delivers_all_four_messages_through_fake() {
        let app = Application::configure()
            .replace_env(Env::default())
            .create();

        app.scope(async || {
            let fake = laravel::mail::fake();
            let mailer = LaravelAuthMailer::new(
                AuthMailConfig::new(AuthMailDriver::Log, "auth@example.test")
                    .with_from_name("Kit Auth"),
            )
            .unwrap();

            let expires = IsoDateTime::parse_rfc3339("2026-12-19T15:00:00Z").unwrap();
            mailer
                .send_verification(&EmailVerificationMail {
                    to: "ada@example.test".to_owned(),
                    recipient_name: Some("Ada".to_owned()),
                    verification_url: "https://app.example.test/verify?token=verify-token".to_owned(),
                    expires_at: Some(expires),
                })
                .await
                .unwrap();
            mailer
                .send_password_reset(&PasswordResetMail {
                    to: "ada@example.test".to_owned(),
                    recipient_name: Some("Ada".to_owned()),
                    reset_url: "https://app.example.test/reset?token=reset-token".to_owned(),
                    expires_at: Some(expires),
                })
                .await
                .unwrap();
            mailer
                .send_magic_link(&MagicLinkMail {
                    to: "grace@example.test".to_owned(),
                    magic_link_url: "https://app.example.test/magic?token=magic-token".to_owned(),
                    expires_at: None,
                })
                .await
                .unwrap();
            mailer
                .send_org_invitation(&OrgInvitationMail {
                    to: "grace@example.test".to_owned(),
                    organization_name: "Acme".to_owned(),
                    inviter_name: "Ada".to_owned(),
                    role: AccountRole::Admin,
                    accept_url: "https://app.example.test/accept?token=invite-token".to_owned(),
                    expires_at: Some(expires),
                })
                .await
                .unwrap();

            let sent = fake.sent::<Message>();
            assert_eq!(sent.len(), 4);
            fake.assert_sent_times::<Message>(4)
                .assert_sent_to::<Message>("ada@example.test")
                .assert_sent_to::<Message>("grace@example.test");

            for email in &sent {
                assert_eq!(email.from().email(), "auth@example.test");
                assert_eq!(email.from().name(), Some("Kit Auth"));
            }

            assert_eq!(sent[0].subject(), "Verify your email address");
            assert!(sent[0].text().unwrap().contains("https://app.example.test/verify?token=verify-token"));
            assert!(sent[0].text().unwrap().contains("2026-12-19T15:00:00Z"));

            assert_eq!(sent[1].subject(), "Reset your password");
            assert!(sent[1].text().unwrap().contains("https://app.example.test/reset?token=reset-token"));

            assert_eq!(sent[2].subject(), "Your magic sign-in link");
            assert!(sent[2].text().unwrap().contains("https://app.example.test/magic?token=magic-token"));

            assert_eq!(sent[3].subject(), "You've been invited to Acme");
            assert!(sent[3].text().unwrap().contains("https://app.example.test/accept?token=invite-token"));
            assert!(sent[3].text().unwrap().contains("as admin"));
        })
        .await;
    }
}
