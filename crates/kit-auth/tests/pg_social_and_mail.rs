//! Real PostgreSQL 17 social-login and transactional-mail coverage: a live
//! OAuth2/OIDC provider on `127.0.0.1:18012`, `laravel::auth::social::fake()`
//! against real rows, and real SMTP delivery to a local stub on
//! `127.0.0.1:11026`.

mod support;

use kit_auth::{
    AuthConfig, AuthMailSettings, AuthUser, SocialAuthService,
};
use kit_core::UserId;
use kit_mail_smtp::SmtpConfig;
use laravel::auth::social::{self, Provider};
use laravel::http::StatusCode;
use laravel::testing::MakesHttpRequests;
use serde_json::json;
use support::{
    MockOAuth2Server, SmtpStub, TestEnv, TestOptions, db_exec, db_i64, db_text, query_param,
    register_user, user_by_email, valid_config,
};

const PASSWORD: &str = "correct horse battery";
const FROM: &str = "auth@example.test";

/// A config that also enables the `mock` provider the local OAuth2 server backs.
fn config_with_mock_provider() -> AuthConfig {
    let mut config = valid_config();
    config.social.enabled_providers.push("mock".to_owned());
    config
}

/// Pull a query parameter out of a redirect target.
fn redirect_param(location: &str, key: &str) -> String {
    query_param(location, key).unwrap_or_else(|| panic!("`{key}` is in {location}"))
}

#[tokio::test]
async fn oauth2_round_trip_uses_pkce_and_persists_only_the_identity() {
    let _server = MockOAuth2Server::start().await;
    let env = TestEnv::with_options(TestOptions {
        config: config_with_mock_provider(),
        oauth_mock: true,
        ..TestOptions::default()
    })
    .await;

    let redirect = env.app.get("/auth/social/mock/redirect").await;
    assert_eq!(redirect.status(), StatusCode::FOUND, "{}", redirect.text());
    let location = redirect.header("location").expect("a location").to_owned();
    assert!(
        location.starts_with("http://127.0.0.1:18012/authorize?"),
        "{location}"
    );
    let state = redirect_param(&location, "state");
    let challenge = redirect_param(&location, "code_challenge");
    assert_eq!(
        redirect_param(&location, "code_challenge_method"),
        "S256",
        "PKCE uses the S256 challenge method: {location}"
    );
    assert!(!challenge.contains('='), "the challenge is base64url");
    assert_eq!(redirect_param(&location, "client_id"), "mock-client");
    let redirect_uri = redirect_param(&location, "redirect_uri");
    assert_eq!(
        redirect_uri, "http://localhost/auth/social/mock/callback",
        "authorization request uses registered callback URI: {location}"
    );
    assert!(!state.is_empty());

    let guest_session = db_text(
        &env,
        "SELECT id::text FROM sessions ORDER BY last_activity DESC, id DESC LIMIT 1",
    )
    .await
    .expect("redirect opened a guest session");

    // The provider checks both the PKCE verifier and the exact redirect_uri.
    _server.expect_pkce_challenge(&challenge);
    _server.expect_redirect_uri(&redirect_uri);

    let callback = env
        .app
        .get(format!(
            "/auth/social/mock/callback?code=authorization-code&state={state}"
        ))
        .with_cookies_from(&redirect)
        .await;
    assert!(
        callback.status().is_redirection(),
        "the callback signs the user in: {} {}",
        callback.status(),
        callback.text()
    );
    assert_eq!(callback.header("location"), Some("/dashboard"));
    assert_eq!(
        _server.received_redirect_uris(),
        vec![redirect_uri.clone()],
        "token exchange must send the identical registered redirect_uri"
    );

    // Mismatched redirect_uri is rejected at /token.
    let mismatch_status = post_token_raw(
        "grant_type=authorization_code&code=other&code_verifier=bad&redirect_uri=http%3A%2F%2Fevil.example%2Fcb",
    )
    .await;
    assert_eq!(
        mismatch_status, 400,
        "token endpoint must reject mismatched redirect_uri"
    );

    let user = user_by_email(&env, "mock@example.test")
        .await
        .expect("the provider's verified address created the account");
    assert!(
        user.email_verified_at.is_some(),
        "a new social account starts verified"
    );
    assert!(env.audit.has_action("auth.social_login"));

    let fresh_session = db_text(
        &env,
        format!(
            "SELECT id::text FROM sessions WHERE user_id = '{}' ORDER BY last_activity DESC, id DESC LIMIT 1",
            user.id
        ),
    )
    .await
    .expect("callback created an authenticated session");
    assert_ne!(
        fresh_session, guest_session,
        "social callback must regenerate the session id"
    );

    for event in env.audit.events() {
        let meta = serde_json::to_string(&event.metadata).expect("metadata json");
        assert!(
            !meta.contains("mock-access-token") && !meta.contains("mock-refresh-token"),
            "audit event `{}` leaked OAuth token: {meta}",
            event.action
        );
    }

    let identity = db_text(
        &env,
        "SELECT id::text FROM user_social_identities WHERE provider = 'mock' \
         AND provider_user_id = 'mock-user-1'"
            .to_owned(),
    )
    .await
    .expect("the identity row exists");
    let identity_id: uuid::Uuid = identity.parse().expect("a uuid");
    assert_eq!(identity_id.get_version_num(), 7, "identity ids are UUIDv7");
    assert_eq!(
        db_text(
            &env,
            format!(
                "SELECT user_id::text FROM user_social_identities WHERE id = '{identity}'"
            ),
        )
        .await
        .as_deref(),
        Some(user.id.to_string().as_str())
    );

    // Identity only: no token column, and no token value anywhere in the row.
    assert_eq!(
        db_i64(
            &env,
            "SELECT COUNT(*)::BIGINT FROM information_schema.columns \
             WHERE table_name = 'user_social_identities' \
               AND (column_name LIKE '%token%' OR column_name LIKE '%secret%')",
        )
        .await,
        0,
        "the identity table has no token columns"
    );
    let row = db_text(
        &env,
        format!("SELECT row_to_json(t)::text FROM user_social_identities t WHERE id = '{identity}'"),
    )
    .await
    .expect("the row renders as json");
    assert!(
        !row.contains("mock-access-token"),
        "no OAuth access token is stored: {row}"
    );
    assert!(!row.contains("Bearer"), "no OAuth token is stored: {row}");

    // The session the callback started is authenticated and sees the link.
    let settings = env
        .app
        .get("/settings/security")
        .header("x-inertia", "true")
        .with_cookies_from(&callback)
        .await;
    settings.assert_ok();
    let props = settings.json();
    assert!(
        props["props"]["linkedSocialProviders"]
            .as_array()
            .expect("linked providers")
            .iter()
            .any(|provider| provider.as_str() == Some("mock")),
        "the linked provider is listed: {}",
        props["props"]["linkedSocialProviders"]
    );
}

#[tokio::test]
async fn callback_rejects_mismatched_state_replay_and_denied_consent() {
    let _server = MockOAuth2Server::start().await;
    let env = TestEnv::with_options(TestOptions {
        config: config_with_mock_provider(),
        oauth_mock: true,
        ..TestOptions::default()
    })
    .await;

    let redirect = env.app.get("/auth/social/mock/redirect").await;
    let location = redirect.header("location").expect("a location").to_owned();
    let state = redirect_param(&location, "state");
    let challenge = redirect_param(&location, "code_challenge");
    _server.expect_pkce_challenge(&challenge);

    // A forged state never reaches the provider.
    let forged = env
        .app
        .get("/auth/social/mock/callback?code=authorization-code&state=forged-state")
        .with_cookies_from(&redirect)
        .await;
    assert_eq!(
        forged.status(),
        StatusCode::FORBIDDEN,
        "an unknown state is refused: {}",
        forged.text()
    );
    assert_eq!(
        db_i64(&env, "SELECT COUNT(*)::BIGINT FROM users").await,
        0,
        "the refused callback writes nothing"
    );

    // Consent denied: the provider reports `error=access_denied`.
    let denied = env
        .app
        .get(format!(
            "/auth/social/mock/callback?error=access_denied&state={state}"
        ))
        .with_cookies_from(&redirect)
        .await;
    assert_eq!(
        denied.status(),
        StatusCode::FORBIDDEN,
        "a cancelled login is refused: {}",
        denied.text()
    );
    assert_eq!(
        db_i64(&env, "SELECT COUNT(*)::BIGINT FROM users").await,
        0
    );

    // The state is pulled once: the second real callback cannot reuse it.
    let redirect = env.app.get("/auth/social/mock/redirect").await;
    let location = redirect.header("location").expect("a location").to_owned();
    let state = redirect_param(&location, "state");
    _server.expect_pkce_challenge(&redirect_param(&location, "code_challenge"));
    let first = env
        .app
        .get(format!(
            "/auth/social/mock/callback?code=authorization-code&state={state}"
        ))
        .with_cookies_from(&redirect)
        .await;
    assert!(
        first.status().is_redirection(),
        "the first callback succeeds: {} {}",
        first.status(),
        first.text()
    );
    let replay = env
        .app
        .get(format!(
            "/auth/social/mock/callback?code=authorization-code&state={state}"
        ))
        .with_cookies_from(&first)
        .await;
    assert_eq!(
        replay.status(),
        StatusCode::FORBIDDEN,
        "a replayed state is refused: {}",
        replay.text()
    );
    assert_eq!(
        db_i64(&env, "SELECT COUNT(*)::BIGINT FROM users").await,
        1,
        "the replay creates no second account"
    );
    assert_eq!(
        db_i64(&env, "SELECT COUNT(*)::BIGINT FROM user_social_identities").await,
        1
    );
}

#[tokio::test]
async fn auto_link_requires_a_verified_provider_and_local_email() {
    let env = TestEnv::new().await;
    let local = register_user(&env, "Ada Lovelace", "ada@example.test", PASSWORD).await;
    db_exec(
        &env,
        format!(
            "UPDATE users SET email_verified_at = now() WHERE id = '{}'",
            local.id
        ),
    )
    .await;

    // 1. Verified provider address matching a verified local account auto-links.
    let callback = env
        .app
        .scope(async || {
            let _social = social::fake().with(
                Provider::GOOGLE,
                social::User::fake("google-1")
                    .name("Ada Lovelace")
                    .verified_email("ada@example.test"),
            );
            env.app
                .get("/auth/social/google/callback?code=any&state=any")
                .await
        })
        .await;
    assert!(
        callback.status().is_redirection(),
        "the verified address links to the existing account: {} {}",
        callback.status(),
        callback.text()
    );
    assert_eq!(
        db_i64(&env, "SELECT COUNT(*)::BIGINT FROM users").await,
        1,
        "auto-linking never creates a second account"
    );
    assert_eq!(
        db_text(
            &env,
            "SELECT user_id::text FROM user_social_identities WHERE provider = 'google' \
             AND provider_user_id = 'google-1'"
                .to_owned(),
        )
        .await
        .as_deref(),
        Some(local.id.to_string().as_str()),
        "the identity belongs to the existing account"
    );
    assert!(env.audit.has_action("auth.social_linked"));
    assert!(env.audit.has_action("auth.social_login"));

    // 2. An unverified provider address for an unknown e-mail is refused.
    let callback = env
        .app
        .scope(async || {
            let _social = social::fake().with(
                Provider::GOOGLE,
                social::User::fake("google-unverified")
                    .unverified_email("stranger@example.test"),
            );
            env.app
                .get("/auth/social/google/callback?code=any&state=any")
                .await
        })
        .await;
    assert_eq!(
        callback.status(),
        StatusCode::FORBIDDEN,
        "an unverified provider address never creates an account: {}",
        callback.text()
    );
    assert_eq!(
        db_i64(&env, "SELECT COUNT(*)::BIGINT FROM users").await,
        1
    );

    // 3. A matching local account that never verified its own address is refused too.
    let unverified = register_user(&env, "Grace Hopper", "grace@example.test", PASSWORD).await;
    assert!(unverified.email_verified_at.is_none());
    let callback = env
        .app
        .scope(async || {
            let _social = social::fake().with(
                Provider::GITHUB,
                social::User::fake("github-grace")
                    .name("Grace Hopper")
                    .verified_email("grace@example.test"),
            );
            env.app
                .get("/auth/social/github/callback?code=any&state=any")
                .await
        })
        .await;
    assert_eq!(
        callback.status(),
        StatusCode::FORBIDDEN,
        "an unverified local account is never silently linked: {}",
        callback.text()
    );
    assert_eq!(
        db_i64(&env, "SELECT COUNT(*)::BIGINT FROM users").await,
        2
    );
    assert_eq!(
        db_i64(
            &env,
            "SELECT COUNT(*)::BIGINT FROM user_social_identities WHERE provider = 'github'",
        )
        .await,
        0
    );
}

#[tokio::test]
async fn authenticated_linking_conflicts_and_last_login_method_guards() {
    let env = TestEnv::new().await;
    let owner = register_user(&env, "Ada Lovelace", "ada@example.test", PASSWORD).await;
    let intruder = register_user(&env, "Grace Hopper", "grace@example.test", PASSWORD).await;

    let owner_login = env
        .app
        .post("/login")
        .json(json!({ "email": "ada@example.test", "password": PASSWORD }))
        .await;
    owner_login.assert_ok();

    // 1. A signed-in user explicitly links a new provider.
    let callback = env
        .app
        .scope(async || {
            let _social = social::fake().with(
                Provider::GITHUB,
                social::User::fake("github-ada")
                    .name("Ada Lovelace")
                    .verified_email("ada@example.test"),
            );
            env.app
                .get("/auth/social/github/callback?code=any&state=any")
                .with_cookies_from(&owner_login)
                .await
        })
        .await;
    assert!(
        callback.status().is_redirection(),
        "the link succeeds while signed in: {} {}",
        callback.status(),
        callback.text()
    );
    assert_eq!(
        db_text(
            &env,
            "SELECT user_id::text FROM user_social_identities \
             WHERE provider = 'github' AND provider_user_id = 'github-ada'"
                .to_owned(),
        )
        .await
        .as_deref(),
        Some(owner.id.to_string().as_str())
    );
    assert!(env.audit.has_action("auth.social_linked"));

    // 2. Another signed-in user cannot claim an identity that belongs to someone else.
    let intruder_login = env
        .app
        .post("/login")
        .json(json!({ "email": "grace@example.test", "password": PASSWORD }))
        .await;
    intruder_login.assert_ok();
    let callback = env
        .app
        .scope(async || {
            let _social = social::fake().with(
                Provider::GITHUB,
                social::User::fake("github-ada").verified_email("ada@example.test"),
            );
            env.app
                .get("/auth/social/github/callback?code=any&state=any")
                .with_cookies_from(&intruder_login)
                .await
        })
        .await;
    assert_eq!(
        callback.status(),
        StatusCode::CONFLICT,
        "an identity already linked elsewhere is a conflict: {}",
        callback.text()
    );
    assert_eq!(
        db_text(
            &env,
            "SELECT user_id::text FROM user_social_identities WHERE provider = 'github'",
        )
        .await
        .as_deref(),
        Some(owner.id.to_string().as_str()),
        "the row still belongs to the owner"
    );

    // 3. Unlinking the last sign-in method is refused at the HTTP boundary (409).
    let owner_id = owner.id;
    db_exec(
        &env,
        format!(
            "UPDATE users SET password_hash = NULL WHERE id = '{}'",
            owner_id
        ),
    )
    .await;
    // Re-authenticate via social login so the session matches the passwordless row.
    let social_only_session = env
        .app
        .scope(async || {
            let _social = social::fake().with(
                Provider::GITHUB,
                social::User::fake("github-ada")
                    .name("Ada Lovelace")
                    .verified_email("ada@example.test"),
            );
            env.app
                .get("/auth/social/github/callback?code=any&state=any")
                .await
        })
        .await;
    assert!(social_only_session.status().is_redirection());
    let last_method_http = env
        .app
        .delete("/user/social/github")
        .with_cookies_from(&social_only_session)
        .await;
    assert_eq!(
        last_method_http.status(),
        StatusCode::CONFLICT,
        "DELETE /user/social/github must refuse removing the last sign-in method: {}",
        last_method_http.text()
    );
    assert_eq!(
        db_i64(
            &env,
            "SELECT COUNT(*)::BIGINT FROM user_social_identities WHERE provider = 'github'",
        )
        .await,
        1,
        "the identity row survives the refused unlink"
    );

    // With a password back in place the HTTP unlink goes through (204) and is audited.
    db_exec(
        &env,
        format!(
            "UPDATE users SET password_hash = '$argon2id$v=19$m=19456,t=2,p=1$c2FsdHNhbHQ$aGFzaGhhc2hoYXNoaGFzaGhhc2hoYXNoaGFzaA' \
             WHERE id = '{}'",
            owner.id
        ),
    )
    .await;
    let reauthed = env
        .app
        .scope(async || {
            let _social = social::fake().with(
                Provider::GITHUB,
                social::User::fake("github-ada")
                    .name("Ada Lovelace")
                    .verified_email("ada@example.test"),
            );
            env.app
                .get("/auth/social/github/callback?code=any&state=any")
                .await
        })
        .await;
    assert!(reauthed.status().is_redirection());
    let unlinked = env
        .app
        .delete("/user/social/github")
        .with_cookies_from(&reauthed)
        .await;
    assert_eq!(
        unlinked.status(),
        StatusCode::NO_CONTENT,
        "DELETE /user/social/github should succeed when password remains: {}",
        unlinked.text()
    );
    assert!(env.audit.has_action("auth.social_unlinked"));
    // Second unlink returns 404.
    let missing = env
        .app
        .delete("/user/social/github")
        .with_cookies_from(&reauthed)
        .await;
    assert_eq!(missing.status(), StatusCode::NOT_FOUND);
    assert!(user_by_email(&env, "grace@example.test").await.is_some());
    let _ = intruder;
    let _: Option<UserId> = None;
}

#[tokio::test]
async fn auth_mail_settings_validate_every_driver_and_redact_secrets() {
    // Every driver validates, and every secret is redacted in `Debug`.
    let log = AuthMailSettings::log(FROM);
    log.validate().expect("log settings validate");
    assert!(format!("{log:?}").contains("Log"));

    let smtp = AuthMailSettings::smtp(FROM, SmtpConfig::local_mailpit(11026));
    smtp.validate().expect("smtp settings validate");

    let smtp_with_secret = AuthMailSettings::smtp(FROM, SmtpConfig::new("smtp.test", 587)
        .credentials("mailer", "smtp-secret-value"));
    let debug = format!("{smtp_with_secret:?}");
    assert!(
        !debug.contains("smtp-secret-value"),
        "the SMTP password is redacted: {debug}"
    );
    assert!(debug.contains("[redacted]"), "{debug}");

    let resend = AuthMailSettings::resend(FROM, "re_live_secret_key_value");
    resend.validate().expect("resend settings validate");
    let debug = format!("{resend:?}");
    assert!(
        !debug.contains("re_live_secret_key_value"),
        "the Resend API key is redacted: {debug}"
    );

    let ses = AuthMailSettings::ses(FROM, "eu-west-1");
    ses.validate().expect("ses settings validate");

    // Missing transport settings and blank secrets fail closed.
    let missing_smtp = AuthMailSettings {
        smtp: None,
        ..AuthMailSettings::smtp(FROM, SmtpConfig::local_mailpit(11026))
    };
    assert!(missing_smtp.validate().is_err(), "smtp needs a transport");
    let blank_resend = AuthMailSettings::resend(FROM, "  ");
    assert!(blank_resend.validate().is_err(), "a blank key fails closed");
    let bad_sender = AuthMailSettings::log("not-an-address");
    assert!(
        bad_sender.validate().is_err(),
        "an invalid sender address fails closed"
    );
    let blank_region = AuthMailSettings::ses(FROM, " ");
    assert!(blank_region.validate().is_err(), "a blank region fails closed");
    assert!(AuthMailSettings::smtp(FROM, SmtpConfig::new("", 25))
        .validate()
        .is_err());
}

#[tokio::test]
async fn smtp_delivery_of_verification_reset_and_magic_link_mails() {
    let stub = SmtpStub::start_fixed().await;
    let env = TestEnv::with_options(TestOptions {
        config: valid_config(),
        mail_settings: Some(
            AuthMailSettings::smtp(
                FROM,
                SmtpConfig::local_mailpit(stub.port()).from(FROM, "Kit Auth"),
            )
            .with_from_name("Kit Auth"),
        ),
        use_capturing_mailer: false,
        oauth_mock: false,
        ..TestOptions::default()
    })
    .await;

    let registered = env
        .app
        .post("/register")
        .json(json!({
            "name": "Ada Lovelace",
            "email": "ada@example.test",
            "password": PASSWORD,
            "password_confirmation": PASSWORD,
        }))
        .await;
    assert!(
        registered.status().is_success() || registered.status().is_redirection(),
        "register: {} {}",
        registered.status(),
        registered.text()
    );
    let user = user_by_email(&env, "ada@example.test")
        .await
        .expect("the registered user row");
    env.app
        .post("/forgot-password")
        .json(json!({ "email": "ada@example.test" }))
        .await
        .assert_ok();
    env.app
        .post("/auth/magic-link")
        .json(json!({ "email": "ada@example.test" }))
        .await
        .assert_ok();

    let (senders, recipient_reached, commands, messages) = {
        let transcript = stub.transcript();
        (
            transcript
                .commands_starting_with(&format!("MAIL FROM:<{FROM}>"))
                .len(),
            transcript.has_command("RCPT TO:<ada@example.test>"),
            transcript.commands().to_vec(),
            transcript.messages().to_vec(),
        )
    };
    assert_eq!(
        senders, 3,
        "one message per flow, all DMARC-aligned with the sender: {commands:?}"
    );
    assert!(
        recipient_reached,
        "the recipient reached the relay: {commands:?}"
    );
    assert_eq!(messages.len(), 3, "{messages:?}");
    let subjects = [
        "Verify your email address",
        "Reset your password",
        "Your magic sign-in link",
    ];
    for (message, subject) in messages.iter().zip(subjects) {
        assert!(
            message.contains(subject),
            "the subject `{subject}` is missing: {message}"
        );
        assert!(
            message.contains(&format!("From: \"Kit Auth\" <{FROM}>")),
            "the MIME From: header matches the envelope sender: {message}"
        );
        assert!(
            message
                .lines()
                .any(|line| line.starts_with("To:") && line.contains("ada@example.test")),
            "the recipient header is present: {message}"
        );
    }

    // The verification link is the real one: opening it verifies the address.
    let verification_url = link_in(&messages[0], "/email/verify/");
    assert!(
        verification_url.contains(&user.id.to_string()),
        "the link names the user: {verification_url}"
    );
    let verified = env
        .app
        .get(support::path_from_url(&verification_url))
        .with_cookies_from(&registered)
        .await;
    assert!(
        verified.status().is_redirection() || verified.status().is_success(),
        "the mailed link {} verifies the address: {} {}",
        verification_url,
        verified.status(),
        verified.text()
    );
    assert!(
        user_by_email(&env, "ada@example.test")
            .await
            .expect("the user row")
            .email_verified_at
            .is_some(),
        "the mailed verification link set `email_verified_at`"
    );

    // The reset link is the real one: its token spends.
    let reset_url = link_in(&messages[1], "/reset-password");
    let token = query_param(&reset_url, "token").expect("the reset link carries a token");
    let reset = env
        .app
        .post("/reset-password")
        .json(json!({
            "token": token,
            "email": "ada@example.test",
            "password": "a brand new password",
            "password_confirmation": "a brand new password",
        }))
        .await;
    assert_eq!(reset.status(), StatusCode::OK, "{}", reset.text());

    // The magic link is the real one: its page renders.
    let magic_url = link_in(&messages[2], "/auth/magic/");
    env.app
        .get(support::path_from_url(&magic_url))
        .await
        .assert_ok();
}

/// Undo the quoted-printable soft line breaks and `=XX` escapes of a MIME body.
fn unquote_printable(message: &str) -> String {
    let unwrapped = message.replace("=\r\n", "").replace("=\n", "");
    let bytes = unwrapped.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'=' && index + 2 < bytes.len() {
            let hex = &unwrapped[index + 1..index + 3];
            if let Ok(byte) = u8::from_str_radix(hex, 16) {
                out.push(byte);
                index += 3;
                continue;
            }
        }
        out.push(bytes[index]);
        index += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The first absolute link in `message` whose path starts with `prefix`.
fn link_in(message: &str, prefix: &str) -> String {
    let message = unquote_printable(message);
    for word in message.split_whitespace() {
        let candidate = word.trim_end_matches(['"', '\'', ')', '>']);
        if let Some(index) = candidate.find(prefix) {
            let tail = &candidate[index..];
            if tail.starts_with(prefix) {
                let scheme = candidate[..index].rfind("http").unwrap_or(0);
                return candidate[scheme..].to_owned();
            }
        }
    }
    panic!("no link starting with `{prefix}` in: {message}");
}

#[tokio::test]
async fn new_social_sign_in_resolves_the_bound_session_guard() {
    // The service is reachable through the container the same way the handlers use it, and a
    // profile with no e-mail never links by address.
    let env = TestEnv::new().await;
    let service = env.app.resolve::<SocialAuthService>().await;
    let anonymous = social::User::fake("google-no-mail").into();
    let outcome = env
        .app
        .scope(async || service.complete_login(&anonymous, None, None).await)
        .await;
    assert_eq!(
        outcome,
        Err(kit_auth::AuthError::UnsafeSocialLink),
        "an identity without a verified address cannot create an account"
    );
    assert_eq!(
        db_i64(&env, "SELECT COUNT(*)::BIGINT FROM users").await,
        0
    );
    let _: Option<AuthUser> = None;
}

async fn post_token_raw(body: &str) -> u16 {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let mut stream = tokio::net::TcpStream::connect(("127.0.0.1", support::OAUTH_PORT))
        .await
        .expect("connect oauth mock");
    let request = format!(
        "POST /token HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nContent-Type: application/x-www-form-urlencoded\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        support::OAUTH_PORT,
        body.len()
    );
    stream.write_all(request.as_bytes()).await.expect("write");
    let mut response = String::new();
    stream.read_to_string(&mut response).await.expect("read");
    response
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .and_then(|code| code.parse::<u16>().ok())
        .expect("http status code")
}

#[tokio::test]
async fn auto_link_disabled_returns_403_over_http() {
    let mut config = valid_config();
    config.social.allow_verified_email_auto_link = false;
    let env = TestEnv::with_options(TestOptions {
        config,
        ..TestOptions::default()
    })
    .await;
    let user = register_user(&env, "Ada Lovelace", "ada@example.test", PASSWORD).await;
    db_exec(
        &env,
        format!(
            "UPDATE users SET email_verified_at = now() WHERE id = '{}'",
            user.id
        ),
    )
    .await;

    let callback = env
        .app
        .scope(async || {
            let _social = social::fake().with(
                Provider::GITHUB,
                social::User::fake("github-no-autolink")
                    .name("Ada Lovelace")
                    .verified_email("ada@example.test"),
            );
            env.app
                .get("/auth/social/github/callback?code=any&state=any")
                .await
        })
        .await;
    assert_eq!(
        callback.status(),
        StatusCode::FORBIDDEN,
        "disabled auto-link must return 403: {}",
        callback.text()
    );
    assert_eq!(
        db_i64(
            &env,
            "SELECT COUNT(*)::BIGINT FROM user_social_identities WHERE provider = 'github'",
        )
        .await,
        0
    );
}
