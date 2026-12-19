//! Errors from SMTP configuration, TLS setup, MIME rendering, and delivery.

/// A failure while configuring or driving the SMTP transport.
///
/// Every variant is safe to log: credentials never reach a message, because
/// [`SmtpCredentials`](crate::SmtpCredentials) redacts its password in `Debug`.
#[derive(Debug, thiserror::Error)]
pub enum SmtpError {
    /// The transport configuration is invalid.
    #[error("invalid SMTP configuration: {0}")]
    InvalidConfig(String),
    /// An e-mail address could not be parsed as an SMTP address.
    #[error("invalid e-mail address `{address}`: {message}")]
    InvalidAddress {
        /// The address that failed to parse.
        address: String,
        /// The parser's message.
        message: String,
    },
    /// The TLS parameters or the TLS handshake failed.
    #[error("SMTP TLS failure: {0}")]
    Tls(String),
    /// The e-mail could not be rendered as an RFC 5322 message.
    #[error("SMTP MIME failure: {0}")]
    MimeBuild(String),
    /// The server refused the connection, the envelope, or the message.
    #[error("SMTP delivery failure: {0}")]
    Delivery(String),
}
