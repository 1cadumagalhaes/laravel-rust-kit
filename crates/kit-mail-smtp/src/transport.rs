//! The `lettre`-backed transport that implements [`laravel::mail::Transport`].

use std::fmt;
use std::str::FromStr;

use laravel::mail::{Email, SentMessage, Transport};
use lettre::address::Envelope;
use lettre::transport::smtp::authentication::Credentials;
use lettre::transport::smtp::client::{Tls, TlsParameters};
use lettre::transport::smtp::extension::ClientId;
use lettre::{Address, AsyncSmtpTransport, AsyncTransport, Tokio1Executor};

use crate::config::{SmtpConfig, SmtpTlsMode};
use crate::error::SmtpError;

/// Sends rendered e-mail over SMTP, optionally with `STARTTLS` or implicit TLS.
///
/// The transport holds one `lettre` connection pool, so a single instance reuses connections.
/// `STARTTLS` is always *required* — never opportunistic — so credentials and message bodies are
/// never written to a plaintext channel when the server stops advertising the extension.
///
/// A send renders the email's `Date` header, so [`Transport::send`] runs inside the application
/// context, as `laravel::mail` always calls it.
///
/// `send` always takes the SMTP `MAIL FROM` from the email itself
/// ([`Email::from`]), never from the transport's [`SmtpConfig`], so the envelope
/// sender and the rendered RFC 5322 `From:` header can never disagree: that is
/// what DMARC alignment (and therefore SPF/DKIM acceptance) requires. Wire
/// [`SmtpConfig::default_from`] into Laravel with
/// [`SmtpConfig::apply_default_from`] so messages that set no sender of their own
/// still carry the SMTP server's `From:`.
pub struct SmtpTransport {
    inner: AsyncSmtpTransport<Tokio1Executor>,
    config: SmtpConfig,
}

impl fmt::Debug for SmtpTransport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SmtpTransport")
            .field("config", &self.config)
            .finish_non_exhaustive()
    }
}

impl SmtpTransport {
    /// Validate `config` and build a transport for it.
    ///
    /// No connection is opened here; the first send does that.
    ///
    /// # Errors
    ///
    /// Returns [`SmtpError::InvalidConfig`] or [`SmtpError::InvalidAddress`] when `config`
    /// fails [`SmtpConfig::validate`], and [`SmtpError::Tls`] when the rustls client
    /// configuration cannot be built for the configured host.
    ///
    /// # Panics
    ///
    /// Panics outside a Tokio runtime, because `lettre`'s connection pool spawns its idle
    /// reaper when the transport is built.
    pub fn new(config: SmtpConfig) -> Result<Self, SmtpError> {
        config.validate()?;

        let tls = match config.tls {
            SmtpTlsMode::StartTls => Tls::Required(tls_parameters(&config)?),
            SmtpTlsMode::ImplicitTls => Tls::Wrapper(tls_parameters(&config)?),
            SmtpTlsMode::None => Tls::None,
        };

        let mut builder = AsyncSmtpTransport::<Tokio1Executor>::builder_dangerous(config.host.as_str())
            .port(config.port)
            .timeout(Some(config.timeout))
            .tls(tls);

        if let Some(credentials) = &config.credentials {
            builder = builder.credentials(Credentials::new(
                credentials.username.clone(),
                credentials.password.clone(),
            ));
        }
        if let Some(name) = &config.ehlo_name {
            builder = builder.hello_name(ClientId::Domain(name.clone()));
        }

        Ok(Self {
            inner: builder.build(),
            config,
        })
    }

    /// The configuration this transport sends with.
    #[must_use]
    pub const fn config(&self) -> &SmtpConfig {
        &self.config
    }
}

impl Transport for SmtpTransport {
    async fn send(&self, email: &Email) -> laravel::Result<SentMessage> {
        let envelope = envelope(email)?;
        let raw = email
            .to_mime()
            .await
            .map_err(|error| laravel::Error::new(500, SmtpError::MimeBuild(error.to_string())))?;

        self.inner
            .send_raw(&envelope, &raw)
            .await
            .map_err(|error| laravel::Error::new(500, SmtpError::Delivery(error.to_string())))?;

        Ok(SentMessage::new(email.id()))
    }
}

fn tls_parameters(config: &SmtpConfig) -> Result<TlsParameters, SmtpError> {
    TlsParameters::new(config.host.clone()).map_err(|error| SmtpError::Tls(error.to_string()))
}

/// Build the SMTP envelope.
///
/// [`Email::to_mime`] leaves the `Bcc` header out, as RFC 5322 requires, so every blind
/// recipient must be added to the envelope here or the server never sees `RCPT TO` for it.
///
/// `MAIL FROM` is [`Email::from`], the same address the rendered `From:` header carries, so
/// DMARC alignment holds even when [`SmtpConfig::from_address`] was never applied to the
/// application's mail config (a missing or different envelope sender is exactly the mismatch
/// DMARC rejects).
fn envelope(email: &Email) -> laravel::Result<Envelope> {
    let from = parse_address(email.from().email())?;
    let mut recipients = Vec::with_capacity(email.to().len() + email.cc().len() + email.bcc().len());
    for address in email.to().iter().chain(email.cc()).chain(email.bcc()) {
        recipients.push(parse_address(address.email())?);
    }

    Envelope::new(Some(from), recipients).map_err(|error| {
        laravel::Error::new(
            500,
            SmtpError::InvalidAddress {
                address: String::new(),
                message: error.to_string(),
            },
        )
    })
}

fn parse_address(address: &str) -> laravel::Result<Address> {
    Address::from_str(address).map_err(|error| {
        laravel::Error::new(
            500,
            SmtpError::InvalidAddress {
                address: address.to_owned(),
                message: error.to_string(),
            },
        )
    })
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    const SENTINEL: &str = "S3NT1N3L-SMTP-PASSWORD";

    #[tokio::test]
    async fn every_tls_mode_builds_without_a_connection() {
        let starttls = SmtpTransport::new(SmtpConfig::new("smtp.example.test", 587)).unwrap();
        assert_eq!(starttls.config().tls, SmtpTlsMode::StartTls);

        let implicit =
            SmtpTransport::new(SmtpConfig::new("smtp.example.test", 465).tls(SmtpTlsMode::ImplicitTls))
                .unwrap();
        assert_eq!(implicit.config().tls, SmtpTlsMode::ImplicitTls);

        let plain = SmtpTransport::new(SmtpConfig::local_mailpit(11025)).unwrap();
        assert_eq!(plain.config().tls, SmtpTlsMode::None);

        let full = SmtpTransport::new(
            SmtpConfig::new("smtp.example.test", 587)
                .credentials("kit", "secret")
                .ehlo_name("kit.example.test")
                .timeout(Duration::from_secs(4)),
        )
        .unwrap();
        assert_eq!(full.config().timeout, Duration::from_secs(4));
    }

    #[tokio::test]
    async fn invalid_configs_do_not_build() {
        assert!(SmtpTransport::new(SmtpConfig::new("", 587)).is_err());
        assert!(SmtpTransport::new(SmtpConfig::new("smtp.example.test", 0)).is_err());
    }

    #[tokio::test]
    async fn transport_debug_redacts_the_password() {
        let transport = SmtpTransport::new(
            SmtpConfig::new("smtp.example.test", 587).credentials("kit", SENTINEL),
        )
        .unwrap();
        let debug = format!("{transport:?}");
        assert!(!debug.contains(SENTINEL), "{debug}");
        assert!(debug.contains("[redacted]"), "{debug}");
        assert!(debug.contains("smtp.example.test"), "{debug}");
    }
}
