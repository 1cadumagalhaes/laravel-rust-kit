//! Failures are errors, never panics, and never a silent plaintext downgrade.

mod support;

use std::time::Duration;

use kit_mail_smtp::{
    KitMailSmtpServiceProvider, SmtpConfig, SmtpTlsMode, mailer_config, register_smtp_driver,
};
use laravel::Application;
use laravel::config::Env;
use laravel::mail::{Address, Drivers, Message, SentMessage, Transport};

use support::{SmtpStub, StubOptions};

const SENTINEL: &str = "S3NT1N3L-SMTP-PASSWORD";

fn app(config: SmtpConfig) -> Application {
    Application::configure()
        .replace_env(Env::default())
        .with_config(move |application, _| {
            application
                .mail
                .add_mailer("smtp", mailer_config(config));
        })
        .with_providers(|providers| {
            providers.add(KitMailSmtpServiceProvider);
        })
        .create()
}

async fn send_through(mailer: &str) -> laravel::Result<SentMessage> {
    laravel::mail::mailer(mailer)
        .to("ada@example.test")
        .send(
            Message::new()
                .from(Address::new("auth@example.test"))
                .subject("Rejected")
                .text("Body"),
        )
        .await
}

#[tokio::test]
async fn a_rejected_recipient_fails_without_panicking_or_leaking_credentials() {
    let stub = SmtpStub::start_with(StubOptions {
        reject_recipients: true,
        advertise_auth: true,
        ..StubOptions::default()
    })
    .await;

    let app = app(
        SmtpConfig::local_mailpit(stub.port()).credentials("kit", SENTINEL),
    );

    let error = app
        .scope(async || send_through("smtp").await)
        .await
        .expect_err("a 550 reply to RCPT TO fails the send");

    let debug = format!("{error:?}");
    assert!(!debug.contains(SENTINEL), "{debug}");
    assert!(
        stub.transcript().has_command("AUTH "),
        "the client authenticated before the rejection: {:?}",
        stub.transcript().commands()
    );
    assert!(
        stub.transcript().has_command("RCPT TO:<ada@example.test>"),
        "{:?}",
        stub.transcript().commands()
    );
    assert!(stub.transcript().messages().is_empty());
}

#[tokio::test]
async fn an_unreachable_port_fails_the_send() {
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
        .await
        .expect("a free loopback port is available");
    let port = listener.local_addr().expect("the port is known").port();
    drop(listener);

    let app = app(SmtpConfig::local_mailpit(port).timeout(Duration::from_secs(2)));

    let error = app
        .scope(async || send_through("smtp").await)
        .await
        .expect_err("nothing listens on the port any more");
    assert!(!format!("{error:?}").contains(SENTINEL));
}

#[tokio::test]
async fn required_starttls_fails_closed_when_the_server_does_not_offer_it() {
    let stub = SmtpStub::start_with(StubOptions {
        advertise_starttls: false,
        advertise_auth: true,
        reject_recipients: false,
    })
    .await;

    let app = app(
        SmtpConfig::new("127.0.0.1", stub.port())
            .tls(SmtpTlsMode::StartTls)
            .credentials("kit", SENTINEL),
    );

    let error = app
        .scope(async || send_through("smtp").await)
        .await
        .expect_err("STARTTLS is required, so a server without it fails closed");

    let debug = format!("{error:?}");
    assert!(!debug.contains(SENTINEL), "{debug}");
    assert!(
        debug.to_ascii_uppercase().contains("STARTTLS"),
        "the failure names the missing extension: {debug}"
    );

    let transcript = stub.transcript();
    assert!(
        transcript.has_command("EHLO "),
        "the client greeted the server"
    );
    assert!(
        !transcript.has_command("AUTH "),
        "credentials must not be sent in plaintext: {:?}",
        transcript.commands()
    );
    assert!(
        !transcript.has_command("MAIL FROM:"),
        "no envelope must reach a plaintext server: {:?}",
        transcript.commands()
    );
}

#[test]
fn the_driver_factory_registers_under_the_smtp_name() {
    let mut drivers = Drivers::default();
    register_smtp_driver(&mut drivers);
    assert!(format!("{drivers:?}").contains("\"smtp\""));
}

/// The transport is a plain `laravel::mail::Transport`, so it sends a rendered email directly.
#[tokio::test]
async fn a_transport_built_from_a_config_sends_a_rendered_email() {
    let stub = SmtpStub::start().await;
    let transport = kit_mail_smtp::SmtpTransport::new(SmtpConfig::local_mailpit(stub.port()))
        .expect("the local config is valid");

    let app = Application::configure().replace_env(Env::default()).create();
    let email = app
        .scope(async || {
            laravel::mail::render(
                Message::new()
                    .from(Address::new("auth@example.test"))
                    .to("ada@example.test")
                    .subject("Direct")
                    .text("Body"),
            )
        })
        .await
        .expect("the message renders without a network");

    let sent = app
        .scope(async || transport.send(&email).await)
        .await
        .expect("the stub accepts");
    assert_eq!(sent.id(), Some(email.id()));

    let transcript = stub.transcript();
    assert_eq!(transcript.messages().len(), 1);
    assert!(transcript.messages()[0].contains("Direct"));
    assert!(transcript.has_command("MAIL FROM:<auth@example.test>"));
}
