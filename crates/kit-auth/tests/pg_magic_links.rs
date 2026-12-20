//! Real PostgreSQL 17 coverage for the magic-link flow: anti-enumeration,
//! single-use consumption, signature/CSRF rejection and prefetch safety.

mod support;

use std::sync::Arc;

use kit_auth::{AuthConfig, GENERIC_MAGIC_LINK_MESSAGE, magic_link_token_hash, parse_app_key};
use kit_core::mail::{
    AuthMailError, AuthMailer, EmailVerificationMail, MagicLinkMail, OrgInvitationMail,
    PasswordResetMail,
};
use laravel::http::StatusCode;
use laravel::testing::MakesHttpRequests;
use serde_json::json;
use support::{
    CapturedMail, TestEnv, TestOptions, db_exec, db_i64, db_text, extract_csrf, path_from_url,
    register_user, valid_config,
};

const PASSWORD: &str = "correct horse battery";
const EMAIL: &str = "ada@example.test";

/// A config with magic links on and the given rate limits.
fn config_with_limits(ip: u32, email: u32) -> AuthConfig {
    let mut config = valid_config();
    config.magic_link.ip_rate_limit_per_min = ip;
    config.magic_link.email_rate_limit_per_min = email;
    config
}

/// Replace one query parameter's value in a URL.
fn replace_query_value(url: &str, key: &str, value: &str) -> String {
    let Some((prefix, query)) = url.split_once('?') else {
        return url.to_owned();
    };
    let mut changed = false;
    let rebuilt: Vec<String> = query
        .split('&')
        .map(|pair| {
            let (name, _) = pair.split_once('=').unwrap_or((pair, ""));
            if name == key {
                changed = true;
                format!("{name}={value}")
            } else {
                pair.to_owned()
            }
        })
        .collect();
    assert!(changed, "`{key}` is in the URL");
    format!("{prefix}?{}", rebuilt.join("&"))
}

/// How many magic-link messages the capturing mailer holds.
fn magic_mails(env: &TestEnv) -> usize {
    env.mail
        .sent()
        .iter()
        .filter(|mail| matches!(mail, CapturedMail::Magic(_)))
        .count()
}

/// The number of unused magic-link rows.
async fn unused_tokens(env: &TestEnv) -> i64 {
    db_i64(
        env,
        "SELECT COUNT(*)::BIGINT FROM magic_link_tokens WHERE used_at IS NULL",
    )
    .await
}

/// The id of the newest unused magic-link row.
async fn newest_unused_id(env: &TestEnv) -> String {
    db_text(
        env,
        "SELECT id::text FROM magic_link_tokens WHERE used_at IS NULL \
         ORDER BY expires_at DESC, id DESC LIMIT 1",
    )
    .await
    .expect("an unused magic link exists")
}

#[tokio::test]
async fn request_is_anti_enumerating_invalidates_prior_tokens_and_rate_limits() {
    let env = TestEnv::new().await;
    register_user(&env, "Ada Lovelace", EMAIL, PASSWORD).await;

    let known = env
        .app
        .post("/auth/magic-link")
        .json(json!({ "email": EMAIL }))
        .await;
    known.assert_ok();
    let unknown = env
        .app
        .post("/auth/magic-link")
        .json(json!({ "email": "nobody@example.test" }))
        .await;
    assert_eq!(
        unknown.status(),
        known.status(),
        "an unknown address answers exactly like a known one"
    );
    assert_eq!(
        unknown.text(),
        known.text(),
        "the body does not reveal whether the account exists"
    );
    assert_eq!(
        db_i64(&env, "SELECT COUNT(*)::BIGINT FROM magic_link_tokens").await,
        1,
        "only the known address gets a row"
    );

    // A second request invalidates the first unused token.
    let first_id = newest_unused_id(&env).await;
    let second = env
        .app
        .post("/auth/magic-link")
        .json(json!({ "email": EMAIL }))
        .await;
    second.assert_ok();
    assert_eq!(unused_tokens(&env).await, 1, "exactly one live token");
    assert_eq!(
        db_i64(
            &env,
            format!("SELECT COUNT(*)::BIGINT FROM magic_link_tokens WHERE id = '{first_id}' AND used_at IS NOT NULL"),
        )
        .await,
        1,
        "the earlier link is burned by the new request"
    );
    assert_ne!(newest_unused_id(&env).await, first_id);
    assert_eq!(
        magic_mails(&env),
        2,
        "both requests mailed a link; the unknown address mailed nothing"
    );

    // Per-email limit.
    drop(env);
    let email_limited = TestEnv::with_config(config_with_limits(100, 1)).await;
    register_user(&email_limited, "Ada Lovelace", EMAIL, PASSWORD).await;
    let allowed = email_limited
        .app
        .post("/auth/magic-link")
        .json(json!({ "email": EMAIL }))
        .await;
    allowed.assert_ok();
    let limited = email_limited
        .app
        .post("/auth/magic-link")
        .json(json!({ "email": EMAIL }))
        .await;
    assert_eq!(
        limited.status(),
        StatusCode::TOO_MANY_REQUESTS,
        "one link a minute per address: {}",
        limited.text()
    );

    // Per-IP limit, with two different addresses from the same client.
    drop(email_limited);
    let ip_limited = TestEnv::with_config(config_with_limits(1, 100)).await;
    register_user(&ip_limited, "Ada Lovelace", EMAIL, PASSWORD).await;
    register_user(&ip_limited, "Grace Hopper", "grace@example.test", PASSWORD).await;
    let first_ip = ip_limited
        .app
        .post("/auth/magic-link")
        .json(json!({ "email": EMAIL }))
        .await;
    first_ip.assert_ok();
    let second_ip = ip_limited
        .app
        .post("/auth/magic-link")
        .json(json!({ "email": "grace@example.test" }))
        .await;
    assert_eq!(
        second_ip.status(),
        StatusCode::TOO_MANY_REQUESTS,
        "one link a minute per client address: {}",
        second_ip.text()
    );
}

#[tokio::test]
async fn request_reports_errors_to_inertia_and_keeps_the_json_contract() {
    let env = TestEnv::with_config(config_with_limits(100, 1)).await;
    register_user(&env, "Ada Lovelace", EMAIL, PASSWORD).await;

    // Blank and malformed addresses redirect back with a field error.
    for (email, expected) in [("", "required"), ("not-an-email", "valid email")] {
        let invalid = env
            .app
            .post("/auth/magic-link")
            .header("x-inertia", "true")
            .json(json!({ "email": email }))
            .await;
        invalid.assert_status(StatusCode::SEE_OTHER);
        assert_eq!(invalid.header("location"), Some("/auth/magic-link"));

        let page = env
            .app
            .get("/auth/magic-link")
            .header("x-inertia", "true")
            .with_cookies_from(&invalid)
            .await;
        page.assert_ok();
        assert!(
            page.json()["props"]["errors"]["email"]
                .as_str()
                .is_some_and(|message| message.contains(expected)),
            "expected a `{expected}` error, got: {}",
            page.json()
        );
    }
    assert_eq!(magic_mails(&env), 0, "a rejected address mails nothing");

    // A known address redirects back to the request page and mails one link.
    let known = env
        .app
        .post("/auth/magic-link")
        .header("x-inertia", "true")
        .json(json!({ "email": EMAIL }))
        .await;
    known.assert_status(StatusCode::SEE_OTHER);
    assert_eq!(known.header("location"), Some("/auth/magic-link"));
    assert_eq!(magic_mails(&env), 1);

    // The same address again is rate limited, flashed as an email error.
    let limited = env
        .app
        .post("/auth/magic-link")
        .header("x-inertia", "true")
        .json(json!({ "email": EMAIL }))
        .await;
    limited.assert_status(StatusCode::SEE_OTHER);
    assert_eq!(limited.header("location"), Some("/auth/magic-link"));
    let limited_page = env
        .app
        .get("/auth/magic-link")
        .header("x-inertia", "true")
        .with_cookies_from(&limited)
        .await;
    limited_page.assert_ok();
    assert!(
        limited_page.json()["props"]["errors"]["email"]
            .as_str()
            .is_some_and(|message| message.contains("Too many magic link requests")),
        "expected the rate-limit error, got: {}",
        limited_page.json()
    );

    // Pure JSON keeps `422` for a blank address...
    let json_blank = env
        .app
        .post("/auth/magic-link")
        .header("accept", "application/json")
        .json(json!({ "email": "" }))
        .await;
    json_blank.assert_status(StatusCode::UNPROCESSABLE_ENTITY);

    // ...the generic `200` for an unknown address, and `429` once the address
    // exhausts its window.
    let json_unknown = env
        .app
        .post("/auth/magic-link")
        .header("accept", "application/json")
        .json(json!({ "email": "grace@example.test" }))
        .await;
    json_unknown.assert_ok();
    assert_eq!(
        json_unknown.json()["status"],
        json!(GENERIC_MAGIC_LINK_MESSAGE)
    );
    let json_unknown_limited = env
        .app
        .post("/auth/magic-link")
        .header("accept", "application/json")
        .json(json!({ "email": "grace@example.test" }))
        .await;
    json_unknown_limited.assert_status(StatusCode::TOO_MANY_REQUESTS);
}

#[tokio::test]
async fn confirmation_page_writes_nothing_even_when_prefetched() {
    let env = TestEnv::new().await;
    register_user(&env, "Ada Lovelace", EMAIL, PASSWORD).await;
    env.app
        .post("/auth/magic-link")
        .json(json!({ "email": EMAIL }))
        .await
        .assert_ok();

    let url = env.mail.last_magic().magic_link_url;
    let path = path_from_url(&url);
    let token_id = newest_unused_id(&env).await;

    // Mail scanners and link prefetchers: repeated GETs, zero writes.
    let first = env.app.get(&path).await;
    first.assert_ok();
    let html = first.text();
    assert!(html.contains("<form"), "the page is a confirmation form");
    assert!(html.contains("name=\"_token\""), "the form carries a CSRF token");
    assert!(!extract_csrf(&html).is_empty());
    for _ in 0..3 {
        env.app.get(&path).await.assert_ok();
    }
    assert_eq!(
        db_text(
            &env,
            format!("SELECT used_at::text FROM magic_link_tokens WHERE id = '{token_id}'"),
        )
        .await,
        None,
        "prefetching never consumes the token"
    );
    assert_eq!(unused_tokens(&env).await, 1);
}

#[tokio::test]
async fn valid_post_consumes_once_regenerates_the_session_and_logs_in() {
    let env = TestEnv::new().await;
    let user = register_user(&env, "Ada Lovelace", EMAIL, PASSWORD).await;
    env.app
        .post("/auth/magic-link")
        .json(json!({ "email": EMAIL }))
        .await
        .assert_ok();

    let url = env.mail.last_magic().magic_link_url;
    let path = path_from_url(&url);
    let page = env.app.get(&path).await;
    page.assert_ok();
    let csrf = extract_csrf(&page.text());
    let token_id = newest_unused_id(&env).await;

    // Sessions alive before the confirmation: the guest session the page opened.
    let guest_session = db_text(
        &env,
        "SELECT id::text FROM sessions ORDER BY last_activity DESC, id DESC LIMIT 1",
    )
    .await
    .unwrap_or_default();

    let consumed = env
        .app
        .post(&path)
        .with_cookies_from(&page)
        .header("sec-fetch-site", "cross-site")
        .form([("_token", csrf.as_str())])
        .await;
    assert!(
        consumed.status().is_redirection(),
        "a browser confirmation redirects: {} {}",
        consumed.status(),
        consumed.text()
    );
    assert_eq!(consumed.header("location"), Some("/dashboard"));

    assert_ne!(
        db_text(
            &env,
            format!("SELECT used_at::text FROM magic_link_tokens WHERE id = '{token_id}'"),
        )
        .await,
        None,
        "the token is marked used"
    );
    assert_eq!(unused_tokens(&env).await, 0);
    assert!(env.audit.has_action("auth.magic_link_consumed"));

    // Registration already left one authenticated session; the magic link adds a
    // second, and it is not any id that existed before the confirmation.
    assert_eq!(
        db_i64(
            &env,
            format!(
                "SELECT COUNT(*)::BIGINT FROM sessions WHERE user_id = '{}'",
                user.id
            ),
        )
        .await,
        2,
        "the magic link logged the user in"
    );
    let fresh_session = db_text(
        &env,
        format!(
            "SELECT id::text FROM sessions WHERE user_id = '{}' AND id <> '{guest_session}' \
             ORDER BY last_activity DESC, id DESC LIMIT 1",
            user.id
        ),
    )
    .await
    .expect("the magic link opened a session");
    assert_ne!(
        fresh_session, guest_session,
        "the session id is regenerated on login"
    );

    let sessions = env
        .app
        .get("/user/sessions")
        .with_cookies_from(&consumed)
        .await;
    sessions.assert_ok();
    let sessions = sessions.json();
    let sessions = sessions.as_array().expect("a JSON array of sessions");
    assert_eq!(sessions.len(), 2);
    assert_eq!(
        sessions
            .iter()
            .filter(|session| session["isCurrent"] == true)
            .count(),
        1,
        "exactly one session is the current one"
    );
}

#[tokio::test]
async fn replay_and_tampering_are_forbidden_without_consuming() {
    let env = TestEnv::new().await;
    register_user(&env, "Ada Lovelace", EMAIL, PASSWORD).await;
    env.app
        .post("/auth/magic-link")
        .json(json!({ "email": EMAIL }))
        .await
        .assert_ok();

    let url = env.mail.last_magic().magic_link_url;
    let path = path_from_url(&url);
    let page = env.app.get(&path).await;
    page.assert_ok();
    let csrf = extract_csrf(&page.text());
    let token_id = newest_unused_id(&env).await;
    let raw_token = path
        .split('/')
        .nth(3)
        .map(str::to_owned)
        .expect("the path carries the token");

    // Tampered links: path token, `expires`, `signature`, and an extra parameter.
    let tampered = [
        url.replacen(&raw_token, &format!("{raw_token}changed"), 1),
        replace_query_value(&url, "expires", "9999999999"),
        replace_query_value(
            &url,
            "signature",
            "0000000000000000000000000000000000000000000000000000000000000000",
        ),
        format!("{url}&admin=1"),
    ];
    for (index, changed) in tampered.iter().enumerate() {
        assert_ne!(changed, &url, "mutation #{index} changes the URL");
        env.app
            .get(path_from_url(changed))
            .await
            .assert_status(StatusCode::FORBIDDEN);
        let rejected = env
            .app
            .post(path_from_url(changed))
            .with_cookies_from(&page)
            .header("sec-fetch-site", "cross-site")
            .header("x-csrf-token", &csrf)
            .await;
        assert_eq!(
            rejected.status(),
            StatusCode::FORBIDDEN,
            "mutation #{index} keeps the signature check first: {}",
            rejected.text()
        );
    }
    assert_eq!(
        db_text(
            &env,
            format!("SELECT used_at::text FROM magic_link_tokens WHERE id = '{token_id}'"),
        )
        .await,
        None,
        "a failed signature never consumes the token"
    );

    // Missing and wrong CSRF tokens are refused, and consume nothing.
    let missing = env
        .app
        .post(&path)
        .with_cookies_from(&page)
        .header("sec-fetch-site", "cross-site")
        .await;
    assert_eq!(
        missing.status(),
        StatusCode::FORBIDDEN,
        "a cross-site POST needs a token: {}",
        missing.text()
    );
    let wrong = env
        .app
        .post(&path)
        .with_cookies_from(&page)
        .header("sec-fetch-site", "cross-site")
        .form([("_token", "not-the-session-token")])
        .await;
    assert_eq!(wrong.status(), StatusCode::FORBIDDEN, "{}", wrong.text());
    // A bearer token is not a CSRF token.
    let bearer = env
        .app
        .post(&path)
        .with_cookies_from(&page)
        .header("sec-fetch-site", "cross-site")
        .token(&csrf)
        .await;
    assert_eq!(
        bearer.status(),
        StatusCode::FORBIDDEN,
        "`Authorization: Bearer` never satisfies CSRF: {}",
        bearer.text()
    );
    assert_eq!(unused_tokens(&env).await, 1, "nothing was consumed");

    // The real confirmation still works once.
    let consumed = env
        .app
        .post(&path)
        .with_cookies_from(&page)
        .header("sec-fetch-site", "cross-site")
        .form([("_token", csrf.as_str())])
        .await;
    assert!(consumed.status().is_redirection(), "{}", consumed.text());
    assert_eq!(unused_tokens(&env).await, 0);

    // Replay of the very same request.
    let replay = env
        .app
        .post(&path)
        .with_cookies_from(&consumed)
        .header("sec-fetch-site", "same-origin")
        .await;
    assert_eq!(
        replay.status(),
        StatusCode::FORBIDDEN,
        "a spent token is dead: {}",
        replay.text()
    );
}

#[tokio::test]
async fn expired_signed_url_and_expired_row_are_forbidden() {
    let env = TestEnv::new().await;
    register_user(&env, "Ada Lovelace", EMAIL, PASSWORD).await;
    env.app
        .post("/auth/magic-link")
        .json(json!({ "email": EMAIL }))
        .await
        .assert_ok();
    let url = env.mail.last_magic().magic_link_url;
    let path = path_from_url(&url);

    // The signed URL outlives nothing: its own expiry rejects the request.
    let page = env.app.get(&path).await;
    page.assert_ok();
    let csrf = extract_csrf(&page.text());
    env.app.travel(
        jiff::SignedDuration::from_secs(
            i64::try_from(valid_config().magic_link.signed_url_ttl_secs).expect("ttl fits") + 5,
        ),
    );
    env.app
        .get(&path)
        .await
        .assert_status(StatusCode::FORBIDDEN);
    let expired_post = env
        .app
        .post(&path)
        .with_cookies_from(&page)
        .header("sec-fetch-site", "cross-site")
        .form([("_token", csrf.as_str())])
        .await;
    assert_eq!(
        expired_post.status(),
        StatusCode::FORBIDDEN,
        "an expired signature never consumes: {}",
        expired_post.text()
    );
    assert_eq!(unused_tokens(&env).await, 1);

    // A fresh signature over a row whose `expires_at` already passed still fails.
    env.app
        .post("/auth/magic-link")
        .json(json!({ "email": EMAIL }))
        .await
        .assert_ok();
    let fresh_url = env.mail.last_magic().magic_link_url;
    db_exec(
        &env,
        "UPDATE magic_link_tokens SET expires_at = now() - interval '1 minute' WHERE used_at IS NULL",
    )
    .await;
    let fresh_path = path_from_url(&fresh_url);
    let fresh_page = env.app.get(&fresh_path).await;
    fresh_page.assert_ok();
    let fresh_csrf = extract_csrf(&fresh_page.text());
    let stale = env
        .app
        .post(&fresh_path)
        .with_cookies_from(&fresh_page)
        .header("sec-fetch-site", "cross-site")
        .form([("_token", fresh_csrf.as_str())])
        .await;
    assert_eq!(
        stale.status(),
        StatusCode::FORBIDDEN,
        "the row's own expiry is enforced: {}",
        stale.text()
    );
    assert_eq!(unused_tokens(&env).await, 1);
}

struct FailingMailer;

#[async_trait::async_trait]
impl AuthMailer for FailingMailer {
    async fn send_verification(&self, _mail: &EmailVerificationMail) -> Result<(), AuthMailError> {
        Err(AuthMailError::Delivery("smtp down".to_owned()))
    }

    async fn send_password_reset(&self, _mail: &PasswordResetMail) -> Result<(), AuthMailError> {
        Err(AuthMailError::Delivery("smtp down".to_owned()))
    }

    async fn send_magic_link(&self, _mail: &MagicLinkMail) -> Result<(), AuthMailError> {
        Err(AuthMailError::Delivery("smtp down".to_owned()))
    }

    async fn send_org_invitation(&self, _mail: &OrgInvitationMail) -> Result<(), AuthMailError> {
        Err(AuthMailError::Delivery("smtp down".to_owned()))
    }
}

#[tokio::test]
async fn mail_failure_returns_generic_ok_without_leaking_account_existence() {
    let env = TestEnv::with_options(TestOptions {
        mailer_override: Some(Arc::new(FailingMailer)),
        ..TestOptions::default()
    })
    .await;
    register_user(&env, "Ada Lovelace", EMAIL, PASSWORD).await;

    let known = env
        .app
        .post("/auth/magic-link")
        .json(json!({ "email": EMAIL }))
        .await;
    let unknown = env
        .app
        .post("/auth/magic-link")
        .json(json!({ "email": "nobody@example.test" }))
        .await;

    known.assert_ok();
    assert_eq!(unknown.status(), known.status());
    assert_eq!(unknown.text(), known.text());
}

#[tokio::test]
async fn previous_app_key_can_consume_and_audit_metadata_omits_token_and_url() {
    const PREVIOUS_KEY: &str = "base64:MTExMTExMTExMTExMTExMTExMTExMTExMTExMTExMTE=";
    let env = TestEnv::with_options(TestOptions {
        previous_keys: vec![PREVIOUS_KEY.to_owned()],
        ..TestOptions::default()
    })
    .await;
    register_user(&env, "Ada Lovelace", EMAIL, PASSWORD).await;

    // Issue a real magic link to verify audit metadata omits raw token and URL.
    env.app
        .post("/auth/magic-link")
        .json(json!({ "email": EMAIL }))
        .await
        .assert_ok();
    let url = env.mail.last_magic().magic_link_url;
    let path = path_from_url(&url);
    let raw_token = path
        .split('?')
        .next()
        .unwrap_or(&path)
        .split('/')
        .nth(3)
        .map(str::to_owned)
        .expect("token segment");

    // Re-key the stored hash to simulate a link minted under APP_PREVIOUS_KEYS.
    let old_hash = magic_link_token_hash(&parse_app_key(PREVIOUS_KEY).expect("key"), &raw_token);
    let old_hash_hex = old_hash
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    db_exec(
        &env,
        format!(
            "UPDATE magic_link_tokens SET token_hash = decode('{old_hash_hex}', 'hex') \
             WHERE used_at IS NULL"
        ),
    )
    .await;

    let page = env.app.get(&path).await;
    page.assert_ok();
    let csrf = extract_csrf(&page.text());
    let consumed = env
        .app
        .post(&path)
        .with_cookies_from(&page)
        .header("sec-fetch-site", "cross-site")
        .form([("_token", csrf.as_str())])
        .await;
    assert!(
        consumed.status().is_redirection(),
        "rotation key must consume valid token: {} {}",
        consumed.status(),
        consumed.text()
    );
    assert_eq!(unused_tokens(&env).await, 0);

    // Audit metadata must never leak the raw token or signed magic-link URL.
    for event in env.audit.events() {
        let meta = serde_json::to_string(&event.metadata).expect("metadata json");
        assert!(
            !meta.contains(&raw_token),
            "audit event `{}` leaked raw token: {meta}",
            event.action
        );
        assert!(
            !meta.contains("/auth/magic/"),
            "audit event `{}` leaked magic-link URL: {meta}",
            event.action
        );
    }
}

#[tokio::test]
async fn request_endpoint_rejects_cross_site_csrf() {
    let env = TestEnv::new().await;
    register_user(&env, "Ada Lovelace", EMAIL, PASSWORD).await;

    let response = env
        .app
        .post("/auth/magic-link")
        .header("sec-fetch-site", "cross-site")
        .json(json!({ "email": EMAIL }))
        .await;
    assert_eq!(
        response.status(),
        StatusCode::FORBIDDEN,
        "cross-site POST without CSRF token must be rejected: {}",
        response.text()
    );
    assert_eq!(unused_tokens(&env).await, 0);
}

#[tokio::test]
async fn request_ignores_forwarded_host_header_and_validates_against_app_url() {
    let env = TestEnv::new().await;
    register_user(&env, "Ada Lovelace", EMAIL, PASSWORD).await;

    env.app
        .post("/auth/magic-link")
        .header("x-forwarded-host", "evil.example")
        .header("x-forwarded-proto", "https")
        .json(json!({ "email": EMAIL }))
        .await
        .assert_ok();

    let url = env.mail.last_magic().magic_link_url;
    assert!(
        url.starts_with("http://localhost/auth/magic/"),
        "signed magic-link URL must use static APP_URL, got: {url}"
    );
    assert!(
        !url.contains("evil.example"),
        "forged X-Forwarded-Host must never enter signed magic-link URL: {url}"
    );

    let path = path_from_url(&url);
    let page = env.app.get(&path).await;
    page.assert_ok();
    let csrf = extract_csrf(&page.text());
    let consumed = env
        .app
        .post(&path)
        .with_cookies_from(&page)
        .header("sec-fetch-site", "cross-site")
        .form([("_token", csrf.as_str())])
        .await;
    assert!(
        consumed.status().is_redirection(),
        "static APP_URL signed link must consume cleanly: {} {}",
        consumed.status(),
        consumed.text()
    );

    for event in env.audit.events() {
        let meta = serde_json::to_string(&event.metadata).expect("metadata json");
        assert!(
            !meta.contains(EMAIL),
            "magic-link audit metadata must hash email, not log plaintext: {meta}"
        );
    }
}
