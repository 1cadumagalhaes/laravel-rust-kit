//! Plug the SMTP transport into `laravel-rust`'s mail manager.

use laravel::config::mail::MailerConfig;
use laravel::container::Registrar;
use laravel::foundation::ServiceProvider;
use laravel::mail::Drivers;

use crate::config::SmtpConfig;
use crate::transport::SmtpTransport;

/// The driver and mailer name this crate registers.
pub const SMTP_DRIVER_NAME: &str = "smtp";

/// Build the mailer configuration that hands a [`SmtpConfig`] to the `smtp` driver.
///
/// ```no_run
/// use laravel::config::mail::Mail;
/// use kit_mail_smtp::{SMTP_DRIVER_NAME, SmtpConfig, mailer_config};
///
/// let mut mail = Mail::default();
/// mail.add_mailer(SMTP_DRIVER_NAME, mailer_config(SmtpConfig::local_mailpit(1025)));
/// ```
#[must_use]
pub fn mailer_config(config: SmtpConfig) -> MailerConfig {
    MailerConfig::custom(SMTP_DRIVER_NAME).settings(config).into()
}

/// Register the `smtp` transport factory.
///
/// The factory reads each mailer's own [`SmtpConfig`] settings, so several `smtp` mailers can
/// point at different servers.
pub fn register_smtp_driver(drivers: &mut Drivers) {
    drivers.extend(SMTP_DRIVER_NAME, |_app, definition| async move {
        let config = definition.settings::<SmtpConfig>()?.clone();
        SmtpTransport::new(config).map_err(|error| laravel::Error::new(500, error))
    });
}

/// Registers the `smtp` mail transport with the application.
#[derive(Debug, Default, Clone, Copy)]
pub struct KitMailSmtpServiceProvider;

impl ServiceProvider for KitMailSmtpServiceProvider {
    fn register(&self, app: &mut Registrar) {
        register_smtp_driver(app.mail());
    }
}
