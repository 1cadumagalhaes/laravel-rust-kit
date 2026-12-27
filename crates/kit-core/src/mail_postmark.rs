//! Postmark mail transport for `laravel::mail`.
//!
//! [`PostmarkTransport`] posts rendered mail to Postmark's `POST /email` API,
//! [`PostmarkConfig`] holds its server token and stream, and
//! [`KitMailPostmarkServiceProvider`] registers the `postmark` driver so a
//! Laravel mailer can name it.
//!
//! The server token never reaches a log or an error message: [`PostmarkConfig`]
//! redacts it in `Debug`, and every provider response is passed through
//! [`sanitize_error_message`] before it becomes part of a [`PostmarkError`].
//! The HTTP client refuses redirects, so a `3xx` cannot forward the token to
//! another host.

use std::fmt;

use laravel::config::mail::MailerConfig;
use laravel::container::Registrar;
use laravel::foundation::ServiceProvider;
use laravel::http::client::Client;
use laravel::mail::{Address, Drivers, Email, SentMessage, Transport};
use serde::{Deserialize, Serialize};

/// The driver and mailer name this module registers with `laravel::mail`.
pub const POSTMARK_DRIVER_NAME: &str = "postmark";

/// The Postmark API origin the transport posts to by default.
pub const DEFAULT_POSTMARK_BASE_URL: &str = "https://api.postmarkapp.com";

/// The Postmark message stream the transport sends on by default.
pub const DEFAULT_POSTMARK_MESSAGE_STREAM: &str = "outbound";

/// The request timeout, in seconds, a [`PostmarkConfig`] starts with.
pub const DEFAULT_POSTMARK_TIMEOUT_SECS: u64 = 10;

/// The environment variable that holds the Postmark server token.
pub const POSTMARK_TOKEN_ENV: &str = "POSTMARK_TOKEN";

/// The environment variable that overrides the message stream.
pub const POSTMARK_MESSAGE_STREAM_ENV: &str = "POSTMARK_MESSAGE_STREAM";

/// The environment variable that overrides the API origin.
pub const POSTMARK_BASE_URL_ENV: &str = "POSTMARK_BASE_URL";

/// The environment variable that overrides the request timeout.
pub const POSTMARK_TIMEOUT_SECS_ENV: &str = "POSTMARK_TIMEOUT_SECS";

/// The longest error message a [`PostmarkError`] carries, in characters.
const MAX_ERROR_MESSAGE_CHARS: usize = 512;

/// The text that replaces a leaked secret, here and in [`PostmarkConfig`]'s `Debug`.
const REDACTED: &str = "[redacted]";

/// Errors from a [`PostmarkConfig`] or a [`PostmarkTransport`].
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PostmarkError {
    /// The config is unusable, such as a blank token.
    #[error("invalid Postmark configuration: {0}")]
    InvalidConfig(String),
    /// The request never reached Postmark, or its reply was unreadable.
    #[error("Postmark delivery failed: {0}")]
    Delivery(String),
    /// Postmark answered with a non-`2xx` status.
    #[error("Postmark rejected the email (status {status}, code {error_code:?}): {message}")]
    Api {
        /// The HTTP status Postmark answered with.
        status: u16,
        /// Postmark's `ErrorCode`, when the body carried one.
        error_code: Option<i64>,
        /// Postmark's message, with the server token redacted.
        message: String,
    },
    /// Postmark accepted the email but its body has no `MessageID`.
    #[error("could not read Postmark's response: {0}")]
    Decode(String),
}

/// Replace every occurrence of `token` in `raw` and cap the result at
/// [`MAX_ERROR_MESSAGE_CHARS`] characters.
///
/// A provider may echo the server token in an error body, so a response is
/// never turned into an error message before it passes through here. The cut
/// falls on a character boundary, so the result is always valid UTF-8.
#[must_use]
pub fn sanitize_error_message(raw: &str, token: &str) -> String {
    let redacted = if token.is_empty() {
        raw.to_owned()
    } else {
        raw.replace(token, REDACTED)
    };
    if redacted.chars().count() <= MAX_ERROR_MESSAGE_CHARS {
        return redacted;
    }

    let mut truncated: String = redacted
        .chars()
        .take(MAX_ERROR_MESSAGE_CHARS - 1)
        .collect();
    truncated.push('…');
    truncated
}

/// The server token, message stream, origin, and timeout of a Postmark mailer.
///
/// `Debug` prints the token as `[redacted]`, so the config can be logged.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PostmarkConfig {
    /// The server token (`X-Postmark-Server-Token`), a secret.
    pub server_token: String,
    /// The message stream to send on, such as `outbound` or `broadcast`.
    pub message_stream: String,
    /// The API origin, such as `https://api.postmarkapp.com`.
    pub base_url: String,
    /// The request timeout in seconds, between `1` and `300`.
    pub timeout_secs: u64,
}

impl fmt::Debug for PostmarkConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PostmarkConfig")
            .field("server_token", &REDACTED)
            .field("message_stream", &self.message_stream)
            .field("base_url", &self.base_url)
            .field("timeout_secs", &self.timeout_secs)
            .finish()
    }
}

impl PostmarkConfig {
    /// Build a config for `server_token` with the defaults: the `outbound`
    /// stream, `https://api.postmarkapp.com`, and a 10 second timeout.
    #[must_use]
    pub fn new(server_token: impl Into<String>) -> Self {
        Self {
            server_token: server_token.into(),
            message_stream: DEFAULT_POSTMARK_MESSAGE_STREAM.to_owned(),
            base_url: DEFAULT_POSTMARK_BASE_URL.to_owned(),
            timeout_secs: DEFAULT_POSTMARK_TIMEOUT_SECS,
        }
    }

    /// Send on `message_stream` instead of `outbound`.
    #[must_use]
    pub fn with_message_stream(mut self, message_stream: impl Into<String>) -> Self {
        self.message_stream = message_stream.into();
        self
    }

    /// Post to `base_url` instead of `https://api.postmarkapp.com`.
    #[must_use]
    pub fn with_base_url(mut self, base_url: impl Into<String>) -> Self {
        self.base_url = base_url.into();
        self
    }

    /// Wait `timeout_secs` seconds for each reply instead of 10.
    #[must_use]
    pub fn with_timeout_secs(mut self, timeout_secs: u64) -> Self {
        self.timeout_secs = timeout_secs;
        self
    }

    /// Validate the token, the stream, the origin, and the timeout.
    ///
    /// # Errors
    ///
    /// Returns [`PostmarkError::InvalidConfig`] when the server token or the
    /// message stream is blank or holds whitespace or control characters, when
    /// `base_url` is not an `http://` or `https://` origin with a host, or when
    /// `timeout_secs` is outside `1..=300`.
    pub fn validate(&self) -> Result<(), PostmarkError> {
        validate_no_whitespace("server_token", &self.server_token)?;
        validate_no_whitespace("message_stream", &self.message_stream)?;
        validate_base_url(&self.base_url)?;
        if !(1..=300).contains(&self.timeout_secs) {
            return Err(PostmarkError::InvalidConfig(format!(
                "timeout_secs must be between 1 and 300, got {}",
                self.timeout_secs
            )));
        }
        Ok(())
    }

    /// Read the config from the process environment and validate it.
    ///
    /// # Errors
    ///
    /// Returns [`PostmarkError::InvalidConfig`] when `POSTMARK_TOKEN` is
    /// missing or any value fails [`validate`](Self::validate).
    pub fn from_env() -> Result<Self, PostmarkError> {
        let server_token = std::env::var(POSTMARK_TOKEN_ENV).unwrap_or_default();
        let config = Self::new(server_token)
            .with_message_stream(
                std::env::var(POSTMARK_MESSAGE_STREAM_ENV)
                    .unwrap_or_else(|_| DEFAULT_POSTMARK_MESSAGE_STREAM.to_owned()),
            )
            .with_base_url(
                std::env::var(POSTMARK_BASE_URL_ENV)
                    .unwrap_or_else(|_| DEFAULT_POSTMARK_BASE_URL.to_owned()),
            );
        let config = match std::env::var(POSTMARK_TIMEOUT_SECS_ENV).ok() {
            Some(raw) if !raw.trim().is_empty() => {
                let timeout_secs = raw.trim().parse::<u64>().map_err(|_| {
                    PostmarkError::InvalidConfig(
                        "POSTMARK_TIMEOUT_SECS must be a positive integer".to_owned(),
                    )
                })?;
                config.with_timeout_secs(timeout_secs)
            }
            _ => config,
        };
        config.validate()?;
        Ok(config)
    }

    /// Read the config from a `laravel::config::Env` and validate it.
    ///
    /// # Errors
    ///
    /// Returns [`PostmarkError::InvalidConfig`] when `POSTMARK_TOKEN` is
    /// absent or any value fails [`validate`](Self::validate).
    pub fn from_laravel_env(env: &laravel::config::Env) -> Result<Self, PostmarkError> {
        let server_token = env
            .get::<String>(POSTMARK_TOKEN_ENV)
            .unwrap_or_default();
        let config = Self::new(server_token)
            .with_message_stream(
                env.get::<String>(POSTMARK_MESSAGE_STREAM_ENV)
                    .unwrap_or_else(|| DEFAULT_POSTMARK_MESSAGE_STREAM.to_owned()),
            )
            .with_base_url(
                env.get::<String>(POSTMARK_BASE_URL_ENV)
                    .unwrap_or_else(|| DEFAULT_POSTMARK_BASE_URL.to_owned()),
            );
        let config = match env.get::<String>(POSTMARK_TIMEOUT_SECS_ENV) {
            Some(raw) if !raw.trim().is_empty() => {
                let timeout_secs = raw.trim().parse::<u64>().map_err(|_| {
                    PostmarkError::InvalidConfig(
                        "POSTMARK_TIMEOUT_SECS must be a positive integer".to_owned(),
                    )
                })?;
                config.with_timeout_secs(timeout_secs)
            }
            _ => config,
        };
        config.validate()?;
        Ok(config)
    }
}

fn validate_no_whitespace(field: &str, value: &str) -> Result<(), PostmarkError> {
    if value.trim().is_empty() {
        return Err(PostmarkError::InvalidConfig(format!(
            "{field} must not be empty"
        )));
    }
    if value
        .chars()
        .any(|character| character.is_whitespace() || character.is_control())
    {
        return Err(PostmarkError::InvalidConfig(format!(
            "{field} must not contain whitespace or control characters"
        )));
    }
    Ok(())
}

fn validate_base_url(value: &str) -> Result<(), PostmarkError> {
    let rest = value
        .strip_prefix("https://")
        .or_else(|| value.strip_prefix("http://"));
    let Some(rest) = rest else {
        return Err(PostmarkError::InvalidConfig(
            "base_url must start with `https://` or `http://`".to_owned(),
        ));
    };
    if value
        .chars()
        .any(|character| character.is_whitespace() || character.is_control())
    {
        return Err(PostmarkError::InvalidConfig(
            "base_url must not contain whitespace or control characters".to_owned(),
        ));
    }
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    if authority.is_empty() {
        return Err(PostmarkError::InvalidConfig(
            "base_url must name a host after its scheme".to_owned(),
        ));
    }
    if authority.contains('@') {
        return Err(PostmarkError::InvalidConfig(
            "base_url must not contain embedded credentials".to_owned(),
        ));
    }
    if authority.starts_with(':') {
        return Err(PostmarkError::InvalidConfig(
            "base_url must name a host before its port".to_owned(),
        ));
    }
    if let Some(after_open) = authority.strip_prefix('[') {
        let Some((ipv6, tail)) = after_open.split_once(']') else {
            return Err(PostmarkError::InvalidConfig(
                "base_url has an unclosed IPv6 host".to_owned(),
            ));
        };
        if ipv6.is_empty() {
            return Err(PostmarkError::InvalidConfig(
                "base_url must name a host after its scheme".to_owned(),
            ));
        }
        if !tail.is_empty() {
            let Some(port) = tail.strip_prefix(':') else {
                return Err(PostmarkError::InvalidConfig(
                    "base_url has an invalid authority".to_owned(),
                ));
            };
            if port.is_empty() || !port.bytes().all(|byte| byte.is_ascii_digit()) {
                return Err(PostmarkError::InvalidConfig(
                    "base_url port must be numeric".to_owned(),
                ));
            }
        }
    } else if let Some((host, port)) = authority.split_once(':') {
        if host.is_empty() {
            return Err(PostmarkError::InvalidConfig(
                "base_url must name a host before its port".to_owned(),
            ));
        }
        if port.is_empty() || !port.bytes().all(|byte| byte.is_ascii_digit()) {
            return Err(PostmarkError::InvalidConfig(
                "base_url port must be numeric".to_owned(),
            ));
        }
    }
    Ok(())
}

/// Sends rendered mail through Postmark's `POST /email`.
///
/// The transport keeps one [`Client`] that never follows redirects, so a `3xx`
/// from a misconfigured origin cannot carry the server token to another host.
pub struct PostmarkTransport {
    config: PostmarkConfig,
    client: Client,
}

impl fmt::Debug for PostmarkTransport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PostmarkTransport")
            .field("config", &self.config)
            .finish_non_exhaustive()
    }
}

impl PostmarkTransport {
    /// Build a transport from `config`.
    ///
    /// # Errors
    ///
    /// Returns [`PostmarkError::InvalidConfig`] when `config` is invalid.
    pub fn new(config: PostmarkConfig) -> Result<Self, PostmarkError> {
        config.validate()?;
        let client = Client::new().configure_transport(|transport| {
            transport.redirect(laravel::http::client::reqwest::redirect::Policy::none())
        });
        Ok(Self { config, client })
    }

    /// The config this transport sends with.
    #[must_use]
    pub const fn config(&self) -> &PostmarkConfig {
        &self.config
    }

    fn endpoint(&self) -> String {
        format!("{}/email", self.config.base_url.trim_end_matches('/'))
    }
}

#[derive(Debug, Serialize)]
struct PostmarkPayload<'a> {
    #[serde(rename = "From")]
    from: String,
    #[serde(rename = "To")]
    to: String,
    #[serde(rename = "Cc", skip_serializing_if = "Option::is_none")]
    cc: Option<String>,
    #[serde(rename = "Bcc", skip_serializing_if = "Option::is_none")]
    bcc: Option<String>,
    #[serde(rename = "ReplyTo", skip_serializing_if = "Option::is_none")]
    reply_to: Option<String>,
    #[serde(rename = "Subject")]
    subject: &'a str,
    #[serde(rename = "TextBody", skip_serializing_if = "Option::is_none")]
    text_body: Option<&'a str>,
    #[serde(rename = "HtmlBody", skip_serializing_if = "Option::is_none")]
    html_body: Option<&'a str>,
    #[serde(rename = "MessageStream")]
    message_stream: &'a str,
}

fn join_addresses(addresses: &[Address]) -> String {
    addresses
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(", ")
}

fn joined_addresses(addresses: &[Address]) -> Option<String> {
    if addresses.is_empty() {
        None
    } else {
        Some(join_addresses(addresses))
    }
}

fn payload<'a>(email: &'a Email, message_stream: &'a str) -> PostmarkPayload<'a> {
    PostmarkPayload {
        from: email.from().to_string(),
        to: join_addresses(email.to()),
        cc: joined_addresses(email.cc()),
        bcc: joined_addresses(email.bcc()),
        reply_to: joined_addresses(email.reply_to()),
        subject: email.subject(),
        text_body: email.text(),
        html_body: email.html(),
        message_stream,
    }
}

#[derive(Debug, Deserialize)]
struct PostmarkErrorBody {
    #[serde(default, rename = "ErrorCode")]
    error_code: Option<i64>,
    #[serde(default, rename = "Message")]
    message: Option<String>,
}

#[derive(Debug, Deserialize)]
struct PostmarkSentBody {
    #[serde(rename = "MessageID")]
    message_id: String,
}

impl Transport for PostmarkTransport {
    async fn send(&self, email: &Email) -> laravel::Result<SentMessage> {
        let token = self.config.server_token.as_str();
        let timeout = i64::try_from(self.config.timeout_secs).unwrap_or(10);
        let response = self
            .client
            .post(self.endpoint())
            .header("X-Postmark-Server-Token", token)
            .accept_json()
            .timeout(jiff::SignedDuration::from_secs(timeout))
            .json(payload(email, self.config.message_stream.as_str()))
            .send()
            .await
            .map_err(|error| {
                laravel::Error::new(
                    500,
                    PostmarkError::Delivery(sanitize_error_message(&error.to_string(), token)),
                )
            })?;

        if !response.successful() {
            let status = response.status().as_u16();
            let raw = response.text();
            let parsed = serde_json::from_str::<PostmarkErrorBody>(&raw).ok();
            let (error_code, message) = match parsed {
                Some(body) => (body.error_code, body.message.unwrap_or_else(|| raw.into_owned())),
                None => (None, raw.into_owned()),
            };
            return Err(laravel::Error::new(
                500,
                PostmarkError::Api {
                    status,
                    error_code,
                    message: sanitize_error_message(&message, token),
                },
            ));
        }

        let raw = response.text();
        let sent = serde_json::from_str::<PostmarkSentBody>(&raw).map_err(|error| {
            laravel::Error::new(
                500,
                PostmarkError::Decode(sanitize_error_message(&error.to_string(), token)),
            )
        })?;
        let message_id = sent.message_id.trim();
        if message_id.is_empty() {
            return Err(laravel::Error::new(
                500,
                PostmarkError::Decode("the response has no `MessageID`".to_owned()),
            ));
        }

        Ok(SentMessage::new(message_id))
    }
}

/// Build the mailer configuration that hands a [`PostmarkConfig`] to the
/// `postmark` driver.
///
/// ```no_run
/// use laravel::config::mail::Mail;
/// use kit_core::mail_postmark::{POSTMARK_DRIVER_NAME, PostmarkConfig, postmark_mailer_config};
///
/// let mut mail = Mail::default();
/// mail.add_mailer(
///     POSTMARK_DRIVER_NAME,
///     postmark_mailer_config(PostmarkConfig::new("server-token")),
/// );
/// ```
#[must_use]
pub fn postmark_mailer_config(config: PostmarkConfig) -> MailerConfig {
    MailerConfig::custom(POSTMARK_DRIVER_NAME)
        .settings(config)
        .into()
}

/// Register the `postmark` transport factory.
///
/// The factory reads each mailer's own [`PostmarkConfig`] settings, so several
/// `postmark` mailers can send on different streams.
pub fn register_postmark_driver(drivers: &mut Drivers) {
    drivers.extend(POSTMARK_DRIVER_NAME, |_app, definition| async move {
        let config = definition.settings::<PostmarkConfig>()?.clone();
        PostmarkTransport::new(config).map_err(|error| laravel::Error::new(500, error))
    });
}

/// Registers the `postmark` mail transport with the application.
#[derive(Debug, Default, Clone, Copy)]
pub struct KitMailPostmarkServiceProvider;

impl ServiceProvider for KitMailPostmarkServiceProvider {
    fn register(&self, app: &mut Registrar) {
        register_postmark_driver(app.mail());
    }
}
