//! Transactional mail driver config and extensibility on `laravel-rust 0.4.0`.
//!
//! These tests make zero network calls: they inspect the typed config sections, verify key
//! redaction and timeout overrides, register a custom transport factory, and verify `mail::fake()`
//! records a rendered email inside an application scope.

use std::time::Duration;

use laravel::config::mail::{Mail, Resend, Ses};
use laravel::config::Env;
use laravel::mail::{Drivers, Email, Message, SentMessage, Transport};
use laravel::Application;

#[test]
fn built_in_mailers_are_failover_log_resend_and_ses() {
    let mail = Mail::default();

    assert_eq!(mail.default, "log");

    let keys: Vec<&str> = mail.mailers.keys().map(String::as_str).collect();
    assert_eq!(keys, ["failover", "log", "resend", "ses"]);

    for absent in ["smtp", "sendmail", "array", "postmark", "mailgun", "roundrobin"] {
        assert!(
            !mail.mailers.contains_key(absent),
            "`{absent}` must not be a built-in mailer"
        );
    }

    assert_eq!(mail.mailers["failover"].driver(), "failover");
    assert_eq!(mail.mailers["log"].driver(), "log");
    assert_eq!(mail.mailers["resend"].driver(), "resend");
    assert_eq!(mail.mailers["ses"].driver(), "ses");
}

#[test]
fn resend_defaults_and_key_redaction() {
    let resend = Resend::new("re_secret");

    assert_eq!(resend.endpoint, "https://api.resend.com");
    assert_eq!(resend.timeout, Duration::from_secs(10));

    let debug = format!("{resend:?}");
    assert!(!debug.contains("re_secret"), "API key leaked in Debug: {debug}");
    assert!(debug.contains("[redacted]"), "{debug}");

    let custom = Resend {
        timeout: Duration::from_secs(3).into(),
        ..Resend::new("re_secret")
    };
    assert_eq!(custom.timeout, Duration::from_secs(3));
}

#[test]
fn ses_config_builder_defaults() {
    let default = Ses::new();
    assert!(default.region.is_none());
    assert!(default.endpoint.is_none());
    assert!(default.credentials.is_none());
    assert!(default.configuration_set.is_none());

    let ses = Ses::new().region("eu-west-1").configuration_set("transactional");
    assert_eq!(ses.region.as_deref(), Some("eu-west-1"));
    assert_eq!(ses.configuration_set.as_deref(), Some("transactional"));
    assert!(ses.endpoint.is_none());
    assert!(ses.credentials.is_none());

    // `baseline-pg-ses` verifies compilation/linking of `laravel-rust/ses` without live AWS calls.
    #[cfg(feature = "ses")]
    assert_eq!(ses.region.as_deref(), Some("eu-west-1"));
}

#[test]
fn custom_transport_registers_lowercased() {
    struct Postmark {
        token: String,
    }

    impl Transport for Postmark {
        async fn send(&self, _email: &Email) -> laravel::Result<SentMessage> {
            Ok(SentMessage::new(format!("postmark-{}", self.token)))
        }
    }

    let mut drivers = Drivers::default();
    drivers.extend("Postmark", |_app, _definition| async {
        Ok::<_, laravel::Error>(Postmark {
            token: "secret".to_owned(),
        })
    });

    let debug = format!("{drivers:?}");
    assert!(debug.contains("\"postmark\""), "{debug}");
    assert!(!debug.contains("Postmark"), "driver names are stored lowercased: {debug}");
}

#[tokio::test]
async fn mail_fake_is_available_for_tests() {
    let app = Application::configure().replace_env(Env::default()).create();

    app.scope(async || {
        let fake = laravel::mail::fake();

        laravel::mail::to("taylor@example.test")
            .send(
                Message::new()
                    .subject("Welcome")
                    .text("Hello from the fake mailer."),
            )
            .await
            .expect("the fake records a rendered email without templates or network");

        fake.assert_sent_times::<Message>(1)
            .assert_sent_to::<Message>("taylor@example.test");

        let sent = fake.sent::<Message>();
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].subject(), "Welcome");
        assert_eq!(sent[0].text(), Some("Hello from the fake mailer."));
        assert_eq!(sent[0].from().email(), "hello@example.com");
    })
    .await;
}
