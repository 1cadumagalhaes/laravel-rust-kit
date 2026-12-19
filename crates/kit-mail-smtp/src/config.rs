//! SMTP connection configuration: TLS mode, credentials, and the server settings.

use std::fmt;
use std::str::FromStr;
use std::time::Duration;

use laravel::config::mail::Mail;
use laravel::mail::Address;
use lettre::Address as LettreAddress;
use serde::{Deserialize, Serialize};

use crate::error::SmtpError;

/// The connection timeout a [`SmtpConfig`] starts with.
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(10);

/// How [`SmtpTransport`](crate::SmtpTransport) protects the connection.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SmtpTlsMode {
    /// Upgrade the plaintext connection with `STARTTLS`, and fail closed when the server does
    /// not advertise it.
    #[default]
    StartTls,
    /// Speak TLS from the first byte (implicit TLS, `SMTPS`).
    ImplicitTls,
    /// Send in plaintext with no TLS at all, for trusted local relays only.
    None,
}

impl SmtpTlsMode {
    /// The port this mode normally uses: `587` for `STARTTLS`, `465` for implicit TLS, and
    /// `1025` for plaintext local relays such as Mailpit.
    #[must_use]
    pub const fn default_port(self) -> u16 {
        match self {
            Self::StartTls => 587,
            Self::ImplicitTls => 465,
            Self::None => 1025,
        }
    }
}

/// The username and password used for SMTP authentication.
///
/// The password is redacted in `Debug`, so a config can be logged without leaking it.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SmtpCredentials {
    /// The authentication identity.
    pub username: String,
    /// The authentication secret (redacted in `Debug`).
    pub password: String,
}

impl SmtpCredentials {
    /// Build credentials from a username and a password.
    #[must_use]
    pub fn new(username: impl Into<String>, password: impl Into<String>) -> Self {
        Self {
            username: username.into(),
            password: password.into(),
        }
    }
}

impl fmt::Debug for SmtpCredentials {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SmtpCredentials")
            .field("username", &self.username)
            .field("password", &"[redacted]")
            .finish()
    }
}

/// Everything [`SmtpTransport::new`](crate::SmtpTransport::new) needs to reach a server.
///
/// `Debug` is derived and stays safe to log because
/// [`SmtpCredentials`] redacts its password.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SmtpConfig {
    /// The SMTP server's host name, or its IP address.
    pub host: String,
    /// The TCP port. Set it explicitly; the default is not inferred from `tls`.
    pub port: u16,
    /// How the connection is protected.
    pub tls: SmtpTlsMode,
    /// The credentials used for authentication, when the server requires them.
    pub credentials: Option<SmtpCredentials>,
    /// The sender address auth mail is sent from, validated as an e-mail address.
    ///
    /// It is the SMTP `MAIL FROM` only when the message itself names this
    /// sender: [`SmtpTransport::send`](crate::SmtpTransport::send) always uses
    /// the `Email`'s own `from()`, so the envelope sender and the rendered
    /// RFC 5322 `From:` header can never disagree (DMARC alignment). Use
    /// [`SmtpConfig::default_from`] or [`SmtpConfig::apply_default_from`] to
    /// make it the application's default sender.
    pub from_address: Option<String>,
    /// The sender display name, used by [`SmtpConfig::default_from`].
    ///
    /// It must not contain control characters (CR, LF, NUL, ...): a display
    /// name lands in a header, so a line break is header injection. Spaces are
    /// allowed.
    pub from_name: Option<String>,
    /// The connection and I/O timeout.
    pub timeout: Duration,
    /// The name the client presents in `EHLO`, when the OS host name is not wanted.
    pub ehlo_name: Option<String>,
}

impl SmtpConfig {
    /// Build a config for `host:port` with `STARTTLS`, no credentials, and a 10 s timeout.
    #[must_use]
    pub fn new(host: impl Into<String>, port: u16) -> Self {
        Self {
            host: host.into(),
            port,
            tls: SmtpTlsMode::default(),
            credentials: None,
            from_address: None,
            from_name: None,
            timeout: DEFAULT_TIMEOUT,
            ehlo_name: None,
        }
    }

    /// Build a plaintext config for a local Mailpit-style relay on `127.0.0.1:port`.
    #[must_use]
    pub fn local_mailpit(port: u16) -> Self {
        Self::new("127.0.0.1", port).tls(SmtpTlsMode::None)
    }

    /// Set the TLS mode.
    #[must_use]
    pub fn tls(mut self, mode: SmtpTlsMode) -> Self {
        self.tls = mode;
        self
    }

    /// Set the authentication credentials.
    #[must_use]
    pub fn credentials(mut self, username: impl Into<String>, password: impl Into<String>) -> Self {
        self.credentials = Some(SmtpCredentials::new(username, password));
        self
    }

    /// Set the sender address and display name.
    ///
    /// This configures [`SmtpConfig::default_from`]; it does not change what
    /// [`SmtpTransport::send`](crate::SmtpTransport::send) puts in `MAIL FROM`,
    /// which always comes from the `Email` itself.
    #[must_use]
    pub fn from(mut self, address: impl Into<String>, name: impl Into<String>) -> Self {
        self.from_address = Some(address.into());
        self.from_name = Some(name.into());
        self
    }

    /// The default sender this config describes, or `None` when it sets no
    /// `from_address`.
    ///
    /// `SmtpTransport::send` always uses the `Email`'s own `from()` for the SMTP
    /// `MAIL FROM`, so the sender must reach the `Email` for DMARC alignment
    /// with the rendered `From:` header. Either wire it once at boot with
    /// [`SmtpConfig::apply_default_from`], or call this and pass the result to
    /// `Message::from` on every send.
    #[must_use]
    pub fn default_from(&self) -> Option<Address> {
        let sender = Address::new(self.from_address.as_deref()?);
        Some(match &self.from_name {
            Some(name) => sender.with_name(name.as_str()),
            None => sender,
        })
    }

    /// Make this config's sender Laravel's default `From:` for every message
    /// that doesn't set its own.
    ///
    /// `laravel::mail` falls back to `Mail::from` when a message has no sender
    /// (`Message::render`), and [`SmtpTransport::send`](crate::SmtpTransport::send)
    /// takes `MAIL FROM` from that same `Email`, so both stay DMARC-aligned.
    /// Call it once, in the same `with_config` closure that registers the
    /// mailer. It is a no-op when `from_address` is `None`.
    pub fn apply_default_from(&self, mail: &mut Mail) {
        if let Some(from) = self.default_from() {
            mail.from = from;
        }
    }

    /// Set the connection and I/O timeout.
    #[must_use]
    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// Set the name the client presents in `EHLO`.
    #[must_use]
    pub fn ehlo_name(mut self, name: impl Into<String>) -> Self {
        self.ehlo_name = Some(name.into());
        self
    }

    /// Check every field the transport relies on.
    ///
    /// # Errors
    ///
    /// Returns [`SmtpError::InvalidConfig`] when `host`, `credentials.username`, or `ehlo_name`
    /// is empty, blank, or contains whitespace or control characters, when `from_name`
    /// contains a control character, when `port` is `0`, or when `timeout` is zero. Returns
    /// [`SmtpError::InvalidAddress`] when `from_address` is not a valid e-mail address.
    pub fn validate(&self) -> Result<(), SmtpError> {
        if is_blank_or_unsafe(&self.host) {
            return Err(SmtpError::InvalidConfig(
                "host must be a non-empty host name or IP address without whitespace or control characters".into(),
            ));
        }
        if self.port == 0 {
            return Err(SmtpError::InvalidConfig(
                "port must be greater than zero".into(),
            ));
        }
        if self.timeout.is_zero() {
            return Err(SmtpError::InvalidConfig(
                "timeout must be greater than zero".into(),
            ));
        }
        if let Some(credentials) = &self.credentials
            && is_blank_or_unsafe(&credentials.username)
        {
            return Err(SmtpError::InvalidConfig(
                "credentials.username must be non-empty without whitespace or control characters".into(),
            ));
        }
        if let Some(address) = &self.from_address {
            LettreAddress::from_str(address).map_err(|error| SmtpError::InvalidAddress {
                address: address.clone(),
                message: error.to_string(),
            })?;
        }
        if let Some(name) = &self.from_name
            && name.chars().any(char::is_control)
        {
            return Err(SmtpError::InvalidConfig(
                "from_name must not contain control characters".into(),
            ));
        }
        if let Some(name) = &self.ehlo_name
            && is_blank_or_unsafe(name)
        {
            return Err(SmtpError::InvalidConfig(
                "ehlo_name must be non-empty without whitespace or control characters".into(),
            ));
        }

        Ok(())
    }
}

fn is_blank_or_unsafe(value: &str) -> bool {
    value.is_empty()
        || value.trim().is_empty()
        || value
            .chars()
            .any(|character| character.is_whitespace() || character.is_control())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SmtpTransport;

    #[test]
    fn tls_modes_have_default_ports_and_start_tls_is_the_default() {
        assert_eq!(SmtpTlsMode::StartTls.default_port(), 587);
        assert_eq!(SmtpTlsMode::ImplicitTls.default_port(), 465);
        assert_eq!(SmtpTlsMode::None.default_port(), 1025);
        assert_eq!(SmtpTlsMode::default(), SmtpTlsMode::StartTls);
        assert_eq!(SmtpConfig::new("smtp.example.test", 587).tls, SmtpTlsMode::StartTls);
    }

    #[test]
    fn config_builders_set_every_field() {
        let timeout = Duration::from_secs(3);
        let config = SmtpConfig::new("smtp.example.test", 465)
            .tls(SmtpTlsMode::ImplicitTls)
            .credentials("kit", "secret")
            .from("auth@example.test", "Kit Auth")
            .timeout(timeout)
            .ehlo_name("kit.example.test");

        assert_eq!(config.host, "smtp.example.test");
        assert_eq!(config.port, 465);
        assert_eq!(config.tls, SmtpTlsMode::ImplicitTls);
        assert_eq!(
            config.credentials,
            Some(SmtpCredentials::new("kit", "secret"))
        );
        assert_eq!(config.from_address.as_deref(), Some("auth@example.test"));
        assert_eq!(config.from_name.as_deref(), Some("Kit Auth"));
        assert_eq!(config.timeout, timeout);
        assert_eq!(config.ehlo_name.as_deref(), Some("kit.example.test"));
        assert!(config.validate().is_ok());

        let mailpit = SmtpConfig::local_mailpit(11025);
        assert_eq!(mailpit.host, "127.0.0.1");
        assert_eq!(mailpit.port, 11025);
        assert_eq!(mailpit.tls, SmtpTlsMode::None);
        assert_eq!(mailpit.timeout, DEFAULT_TIMEOUT);
        assert!(mailpit.validate().is_ok());
    }

    #[test]
    fn validate_accepts_a_plain_local_config() {
        assert!(SmtpConfig::new("127.0.0.1", 2525).validate().is_ok());
        assert!(SmtpConfig::local_mailpit(1025).validate().is_ok());
    }

    #[test]
    fn validate_rejects_empty_blank_and_control_hosts() {
        for host in ["", "   ", "\t", "smtp example.test", "smtp.example.test\n"] {
            let config = SmtpConfig::new(host, 587);
            assert!(config.validate().is_err(), "{host:?} must be rejected");
        }
    }

    #[test]
    fn validate_rejects_zero_port_and_zero_timeout() {
        let config = SmtpConfig::new("smtp.example.test", 0);
        assert!(config.validate().is_err());

        let config = SmtpConfig::new("smtp.example.test", 587).timeout(Duration::ZERO);
        assert!(config.validate().is_err());
    }

    #[test]
    fn validate_rejects_blank_credential_usernames() {
        for username in ["", "  ", "user name", "user\n"] {
            let config = SmtpConfig::new("smtp.example.test", 587).credentials(username, "secret");
            assert!(config.validate().is_err(), "{username:?} must be rejected");
        }

        let config = SmtpConfig::new("smtp.example.test", 587).credentials("kit", "");
        assert!(config.validate().is_ok(), "an empty password is not validated");
    }

    #[test]
    fn validate_rejects_invalid_sender_addresses() {
        for address in ["", "no-at-sign", "user@", "@example.test", "user @example.test"] {
            let config = SmtpConfig::new("smtp.example.test", 587).from(address, "Kit Auth");
            match config.validate() {
                Err(SmtpError::InvalidAddress { address: failed, .. }) => {
                    assert_eq!(failed, address);
                }
                other => panic!("{address:?} must be rejected, got {other:?}"),
            }
        }
    }

    #[test]
    fn validate_rejects_control_characters_in_the_sender_name() {
        for name in [
            "Kit Auth\r\nBcc: eve@example.test",
            "Kit Auth\n",
            "Kit\rAuth",
            "Kit\0Auth",
        ] {
            let config =
                SmtpConfig::new("smtp.example.test", 587).from("auth@example.test", name);
            match config.validate() {
                Err(SmtpError::InvalidConfig(message)) => {
                    assert!(message.contains("from_name"), "{name:?}: {message}");
                }
                other => panic!("{name:?} must be rejected, got {other:?}"),
            }
            assert!(SmtpTransport::new(config).is_err(), "{name:?} must not build");
        }

        // Spaces are fine: a display name is prose, only line breaks are injection.
        assert!(
            SmtpConfig::new("smtp.example.test", 587)
                .from("auth@example.test", "Kit  Auth Team")
                .validate()
                .is_ok()
        );
    }

    #[test]
    fn default_from_and_apply_default_from_carry_the_sender() {
        let none = SmtpConfig::new("smtp.example.test", 587);
        assert!(none.default_from().is_none());
        let mut mail = Mail {
            from: Address::new("untouched@example.test"),
            ..Mail::default()
        };
        none.apply_default_from(&mut mail);
        assert_eq!(mail.from.email(), "untouched@example.test");

        let bare = SmtpConfig::new("smtp.example.test", 587);
        let bare = SmtpConfig { from_address: Some("auth@example.test".to_owned()), ..bare };
        let from = bare.default_from().expect("a sender");
        assert_eq!(from.email(), "auth@example.test");
        assert_eq!(from.name(), None);

        let named = SmtpConfig::new("smtp.example.test", 587).from("auth@example.test", "Kit Auth");
        let from = named.default_from().expect("a sender");
        assert_eq!(from.email(), "auth@example.test");
        assert_eq!(from.name(), Some("Kit Auth"));

        let mut mail = Mail::default();
        named.apply_default_from(&mut mail);
        assert_eq!(mail.from.email(), "auth@example.test");
        assert_eq!(mail.from.name(), Some("Kit Auth"));
    }

    #[test]
    fn validate_rejects_blank_ehlo_names() {
        for name in ["", "   ", "kit example.test", "kit.example.test\r"] {
            let config = SmtpConfig::new("smtp.example.test", 587).ehlo_name(name);
            assert!(config.validate().is_err(), "{name:?} must be rejected");
        }
    }

    #[test]
    fn debug_redacts_the_password() {
        const SENTINEL: &str = "S3NT1N3L-SMTP-PASSWORD";

        let credentials = SmtpCredentials::new("kit", SENTINEL);
        let debug = format!("{credentials:?}");
        assert!(!debug.contains(SENTINEL), "{debug}");
        assert!(debug.contains("[redacted]"), "{debug}");

        let config = SmtpConfig::new("smtp.example.test", 587).credentials("kit", SENTINEL);
        let debug = format!("{config:?}");
        assert!(!debug.contains(SENTINEL), "{debug}");
        assert!(debug.contains("[redacted]"), "{debug}");
    }
}
