//! Pure-Rust SMTP transport for the kit's transactional auth mail.
//!
//! The transport is [`lettre`] over `rustls` with the `aws-lc-rs` crypto provider, which
//! `laravel-rust` already uses, so there is no OpenSSL, no `native-tls`, and no deprecated
//! `ring` in the dependency graph. `STARTTLS` is always required, never opportunistic.
//!
//! ```
//! use laravel::Application;
//! use kit_mail_smtp::{KitMailSmtpServiceProvider, SmtpConfig, SmtpTlsMode, mailer_config};
//!
//! let smtp = SmtpConfig::new("smtp.example.test", 587)
//!     .tls(SmtpTlsMode::StartTls)
//!     .credentials("kit", "secret")
//!     .from("auth@example.test", "Kit Auth");
//!
//! let app = Application::configure()
//!     .with_config(move |config, _| {
//!         config.mail.add_mailer("smtp", mailer_config(smtp));
//!     })
//!     .with_providers(|providers| {
//!         providers.add(KitMailSmtpServiceProvider);
//!     })
//!     .create();
//! # let _ = app;
//! ```
//!
//! Sends go through [`laravel::mail`], so [`kit_core::mail::LaravelAuthMailer`] with
//! [`AuthMailDriver::Smtp`](kit_core::mail::AuthMailDriver::Smtp) delivers the kit's auth mail
//! unchanged.
//!
//! # DMARC alignment
//!
//! [`SmtpTransport::send`] always builds `MAIL FROM` from the email's own sender
//! ([`laravel::mail::Email::from`]), never from [`SmtpConfig`], so the envelope sender and the
//! rendered `From:` header always match. Call [`SmtpConfig::apply_default_from`] (or
//! [`SmtpConfig::default_from`]) so Laravel's default `From:` is the same address the SMTP
//! server authenticates:
//!
//! ```
//! # use laravel::Application;
//! # use kit_mail_smtp::{KitMailSmtpServiceProvider, SmtpConfig, mailer_config};
//! let smtp = SmtpConfig::new("smtp.example.test", 587).from("auth@example.test", "Kit Auth");
//! let app = Application::configure()
//!     .with_config(move |config, _| {
//!         config.mail.add_mailer("smtp", mailer_config(smtp.clone()));
//!         smtp.apply_default_from(&mut config.mail);
//!     })
//!     .with_providers(|providers| {
//!         providers.add(KitMailSmtpServiceProvider);
//!     })
//!     .create();
//! # let _ = app;
//! ```
//!
//! Delivery example:
//!
//! ```no_run
//! # use laravel::Application;
//! # use kit_core::mail::{AuthMailConfig, AuthMailDriver, AuthMailer, LaravelAuthMailer, MagicLinkMail};
//! # async fn example() -> Result<(), kit_core::mail::AuthMailError> {
//! # let app: Application = todo!();
//! # app.scope(async || {
//! let mailer = LaravelAuthMailer::new(AuthMailConfig::new(
//!     AuthMailDriver::Smtp,
//!     "auth@example.test",
//! ))?;
//! mailer
//!     .send_magic_link(&MagicLinkMail {
//!         to: "ada@example.test".to_owned(),
//!         magic_link_url: "https://app.example.test/magic?token=t".to_owned(),
//!         expires_at: None,
//!     })
//!     .await?;
//! # Ok(()) }).await
//! # }
//! ```

#![forbid(unsafe_code)]

mod config;
mod error;
mod registration;
mod transport;

pub use config::{DEFAULT_TIMEOUT, SmtpConfig, SmtpCredentials, SmtpTlsMode};
pub use error::SmtpError;
pub use registration::{
    KitMailSmtpServiceProvider, SMTP_DRIVER_NAME, mailer_config, register_smtp_driver,
};
pub use transport::SmtpTransport;
