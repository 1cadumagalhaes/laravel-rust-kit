//! The SMTP envelope must carry every blind recipient, and the message must not.

mod support;

use kit_mail_smtp::{KitMailSmtpServiceProvider, SmtpConfig, mailer_config};
use laravel::Application;
use laravel::config::Env;
use laravel::mail::{Address, Message};

use support::SmtpStub;

fn app(port: u16) -> Application {
    Application::configure()
        .replace_env(Env::default())
        .with_config(move |config, _| {
            config
                .mail
                .add_mailer("smtp", mailer_config(SmtpConfig::local_mailpit(port)));
        })
        .with_providers(|providers| {
            providers.add(KitMailSmtpServiceProvider);
        })
        .create()
}

#[tokio::test]
async fn bcc_is_a_rcpt_to_recipient_and_never_appears_in_the_message() {
    let stub = SmtpStub::start().await;
    let app = app(stub.port());

    app.scope(async || {
        laravel::mail::to("ada@example.test")
            .cc("grace@example.test")
            .bcc("hidden@example.test")
            .mailer("smtp")
            .send(
                Message::new()
                    .from(Address::new("auth@example.test"))
                    .subject("Envelope")
                    .text("Body"),
            )
            .await
            .expect("the message is accepted");
    })
    .await;

    let transcript = stub.transcript();
    for recipient in ["ada", "grace", "hidden"] {
        assert!(
            transcript.has_command(&format!("RCPT TO:<{recipient}@example.test>")),
            "`{recipient}` must be an SMTP recipient: {:?}",
            transcript.commands()
        );
    }

    let message = &transcript.messages()[0];
    let lowercased = message.to_ascii_lowercase();
    assert!(!lowercased.contains("hidden@example.test"), "{message}");
    assert!(!lowercased.contains("bcc:"), "{message}");
    assert!(lowercased.contains("to: <ada@example.test>"), "{message}");
    assert!(
        lowercased.contains("cc: <grace@example.test>"),
        "{message}"
    );
}
