//! The kit's four auth mails travel through the real SMTP driver to a local stub.

mod support;

use kit_core::mail::{
    AuthMailConfig, AuthMailDriver, AuthMailer, EmailVerificationMail, LaravelAuthMailer,
    MagicLinkMail, OrgInvitationMail, PasswordResetMail,
};
use kit_core::tenancy::AccountRole;
use kit_mail_smtp::{KitMailSmtpServiceProvider, SmtpConfig, mailer_config};
use laravel::Application;
use laravel::config::Env;
use laravel::config::mail::{Mail, MailerConfig};

use support::{SmtpStub, StubOptions};

#[tokio::test]
async fn auth_mailer_delivers_all_four_messages_through_the_smtp_driver() {
    let stub = SmtpStub::start_with(StubOptions::default()).await;
    let port = stub.port();

    let app = Application::configure()
        .replace_env(Env::default())
        .with_config(move |config, _| {
            config.mail.add_mailer(
                "smtp",
                mailer_config(SmtpConfig::local_mailpit(port)),
            );
        })
        .with_providers(|providers| {
            providers.add(KitMailSmtpServiceProvider);
        })
        .create();

    app.scope(async || {
        let mailer = LaravelAuthMailer::new(
            AuthMailConfig::new(AuthMailDriver::Smtp, "auth@example.test").with_from_name("Kit Auth"),
        )
        .expect("the auth mail config is valid");

        mailer
            .send_verification(&EmailVerificationMail {
                to: "ada@example.test".to_owned(),
                recipient_name: Some("Ada".to_owned()),
                verification_url: "https://app.example.test/verify?token=verify-token".to_owned(),
                expires_at: None,
            })
            .await
            .expect("the verification mail is delivered over SMTP");

        mailer
            .send_password_reset(&PasswordResetMail {
                to: "ada@example.test".to_owned(),
                recipient_name: Some("Ada".to_owned()),
                reset_url: "https://app.example.test/reset?token=reset-token".to_owned(),
                expires_at: None,
            })
            .await
            .expect("the password reset mail is delivered over SMTP");

        mailer
            .send_magic_link(&MagicLinkMail {
                to: "grace@example.test".to_owned(),
                magic_link_url: "https://app.example.test/magic?token=magic-token".to_owned(),
                expires_at: None,
            })
            .await
            .expect("the magic link mail is delivered over SMTP");

        mailer
            .send_org_invitation(&OrgInvitationMail {
                to: "grace@example.test".to_owned(),
                organization_name: "Acme".to_owned(),
                inviter_name: "Ada".to_owned(),
                role: AccountRole::Admin,
                accept_url: "https://app.example.test/accept?token=invite-token".to_owned(),
                expires_at: None,
            })
            .await
            .expect("the organization invitation is delivered over SMTP");
    })
    .await;

    let transcript = stub.transcript();
    let senders = transcript.commands_starting_with("MAIL FROM:<auth@example.test>");
    assert_eq!(senders.len(), 4, "{:?}", transcript.commands());
    for recipient in ["<ada@example.test>", "<grace@example.test>"] {
        assert!(
            transcript.has_command(&format!("RCPT TO:{recipient}")),
            "{recipient} is a recipient: {:?}",
            transcript.commands()
        );
    }

    let messages = transcript.messages();
    assert_eq!(messages.len(), 4, "{messages:?}");
    let expected = [
        ("Verify your email address", "https://app.example.test/verify?token=verify-token"),
        ("Reset your password", "https://app.example.test/reset?token=reset-token"),
        ("Your magic sign-in link", "https://app.example.test/magic?token=magic-token"),
        ("You've been invited to Acme", "https://app.example.test/accept?token=invite-token"),
    ];
    for (message, (subject, link)) in messages.iter().zip(expected) {
        assert!(message.contains(subject), "subject `{subject}` is missing: {message}");
        assert!(message.contains(link), "link `{link}` is missing: {message}");
        assert!(
            message.contains("From: \"Kit Auth\" <auth@example.test>"),
            "the sender is missing: {message}"
        );
    }
}

#[tokio::test]
async fn several_smtp_mailers_read_their_own_settings() {
    let primary_stub = SmtpStub::start_with(StubOptions::default()).await;
    let secondary_stub = SmtpStub::start_with(StubOptions::default()).await;
    let (primary, secondary) = (primary_stub.port(), secondary_stub.port());

    let app = Application::configure()
        .replace_env(Env::default())
        .with_config(move |config, _| {
            config.mail.add_mailer(
                "smtp",
                mailer_config(SmtpConfig::local_mailpit(primary)),
            );
            config.mail.add_mailer(
                "smtp-backup",
                mailer_config(SmtpConfig::local_mailpit(secondary)),
            );
        })
        .with_providers(|providers| {
            providers.add(KitMailSmtpServiceProvider);
        })
        .create();

    app.scope(async || {
        for mailer in ["smtp", "smtp-backup"] {
            laravel::mail::mailer(mailer)
                .to("ada@example.test")
                .send(
                    laravel::mail::Message::new()
                        .from(laravel::mail::Address::new("auth@example.test"))
                        .subject(format!("Hello from {mailer}"))
                        .text("Body"),
                )
                .await
                .expect("the mailer sends through its own server");
        }
    })
    .await;

    assert_eq!(primary_stub.transcript().messages().len(), 1);
    assert_eq!(secondary_stub.transcript().messages().len(), 1);
    assert!(primary_stub.transcript().messages()[0].contains("Hello from smtp"));
    assert!(secondary_stub.transcript().messages()[0].contains("Hello from smtp-backup"));
}

#[tokio::test]
async fn apply_default_from_makes_the_smtp_sender_both_mail_from_and_the_mime_from_header() {
    let stub = SmtpStub::start_with(StubOptions::default()).await;
    let port = stub.port();

    let smtp = SmtpConfig::local_mailpit(port).from("auth@example.test", "Kit Auth");
    let app = Application::configure()
        .replace_env(Env::default())
        .with_config(move |config, _| {
            config.mail.add_mailer("smtp", mailer_config(smtp.clone()));
            // The message below never calls `.from(..)`, so Laravel falls back
            // to `config.mail.from` — which must be the SMTP server's sender.
            smtp.apply_default_from(&mut config.mail);
        })
        .with_providers(|providers| {
            providers.add(KitMailSmtpServiceProvider);
        })
        .create();

    app.scope(async || {
        laravel::mail::mailer("smtp")
            .to("ada@example.test")
            .send(laravel::mail::Message::new().subject("Defaults").text("Body"))
            .await
            .expect("the message uses the configured default sender");
    })
    .await;

    let transcript = stub.transcript();
    assert!(
        transcript.has_command("MAIL FROM:<auth@example.test>"),
        "MAIL FROM must be the SmtpConfig sender: {:?}",
        transcript.commands()
    );
    let messages = transcript.messages();
    assert_eq!(messages.len(), 1, "{messages:?}");
    assert!(
        messages[0].contains("From: \"Kit Auth\" <auth@example.test>"),
        "the MIME From: header must match SmtpConfig: {}",
        messages[0]
    );
}

#[test]
fn the_mailer_config_names_the_smtp_driver() {
    let config: MailerConfig = mailer_config(SmtpConfig::local_mailpit(1025));
    assert_eq!(config.driver(), "smtp");

    let mut mail = Mail::default();
    mail.add_mailer("smtp", config);
    assert_eq!(mail.mailers["smtp"].driver(), "smtp");
}
