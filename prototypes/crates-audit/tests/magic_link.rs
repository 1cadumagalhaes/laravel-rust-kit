//! Hardened magic-link flow on `laravel-rust 0.4.0`.
//!
//! The tests exercise the framework primitives a production magic-link consume endpoint relies on:
//! temporary signed routes with `ValidateSignature`, CSRF protection on the `web` group with
//! `PreventRequestForgery` and `session::csrf_token`, keyed HMAC-SHA256 token hashes compared in
//! constant time, and an atomic single-use consume step backed by a `Mutex` (the Postgres query
//! that mirrors it is documented in `CONSUME_TOKEN_SQL`; no live database is required).

use std::sync::{LazyLock, Mutex};

use hmac::{Hmac, KeyInit, Mac};
use laravel::config::session::Driver;
use laravel::config::Env;
use laravel::crypt::{Cipher, Encrypter};
use laravel::http::middleware::ValidateSignature;
use laravel::http::{Redirect, Request};
use laravel::routing::Router;
use laravel::testing::prelude::*;
use laravel::testing::TestResponse;
use laravel::time::{Timestamp, ToSpan};
use laravel::url::{temporary_signed_route, InvalidSignature};
use laravel::view::Html;
use laravel::Application;
use sha2::Sha256;
use subtle::ConstantTimeEq;

/// The exact Postgres statement the in-memory store stands in for. `UPDATE ... WHERE used_at IS
/// NULL ... RETURNING` is atomic in a single statement, so two concurrent consumes of the same
/// token can never both succeed.
#[allow(dead_code)]
const CONSUME_TOKEN_SQL: &str = "UPDATE magic_link_tokens SET used_at = now() WHERE token_hash = $1 AND used_at IS NULL AND expires_at > now() RETURNING account_id, email";

/// Escape HTML special characters before interpolating values into raw HTML attributes.
fn escape_html_attr(value: &str) -> String {
    let mut escaped = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '&' => escaped.push_str("&amp;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&#x27;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            _ => escaped.push(ch),
        }
    }
    escaped
}

/// One application key for every test in this binary: the same bytes sign URLs, encrypt
/// cookies, and key the magic-link token hashes.
static APP_KEY: LazyLock<String> = LazyLock::new(|| Encrypter::generate_key(Cipher::Aes256Cbc));

#[derive(Debug, Clone)]
struct TokenRecord {
    token_hash: String,
    email: String,
    account_id: String,
    expires_at: i64,
    used_at: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ConsumedToken {
    account_id: String,
    email: String,
}

#[derive(Default)]
struct TokenStore {
    records: Mutex<Vec<TokenRecord>>,
}

impl TokenStore {
    fn issue(&self, token_hash: String, email: &str, account_id: &str, expires_at: i64) {
        let mut records = self.records.lock().expect("token store lock");
        records.push(TokenRecord {
            token_hash,
            email: email.to_owned(),
            account_id: account_id.to_owned(),
            expires_at,
            used_at: None,
        });
    }

    /// Atomically check and mark one token as used. Mirrors `CONSUME_TOKEN_SQL`: lookup is by
    /// `token_hash` only (no email in the lookup key), and marking it used happens under the same
    /// lock.
    fn consume(&self, key: &[u8], token: &str, now: i64) -> Option<ConsumedToken> {
        let candidate = token_hash(key, token);
        let mut records = self.records.lock().expect("token store lock");

        // Compare every stored hash in constant time instead of short-circuiting on a mismatch.
        let mut matched = None;
        for (index, record) in records.iter().enumerate() {
            let equal = bool::from(record.token_hash.as_bytes().ct_eq(candidate.as_bytes()));
            if equal {
                matched = Some(index);
            }
        }

        let record = &mut records[matched?];
        if record.used_at.is_some() || record.expires_at <= now {
            return None;
        }
        record.used_at = Some(now);
        Some(ConsumedToken {
            account_id: record.account_id.clone(),
            email: record.email.clone(),
        })
    }

    fn is_consumed(&self, key: &[u8], token: &str) -> bool {
        let candidate = token_hash(key, token);
        let records = self.records.lock().expect("token store lock");
        records.iter().any(|record| {
            bool::from(record.token_hash.as_bytes().ct_eq(candidate.as_bytes())) && record.used_at.is_some()
        })
    }
}

static TOKEN_STORE: LazyLock<TokenStore> = LazyLock::new(TokenStore::default);

/// Keyed HMAC-SHA256 over `token` only, hex encoded (email is not part of the lookup key,
/// matching `docs/phase-0/02-crates-audit.md` §5.4).
fn token_hash(key: &[u8], token: &str) -> String {
    let mut mac = Hmac::<Sha256>::new_from_slice(key).expect("HMAC accepts any key length");
    mac.update(token.as_bytes());
    hex::encode(mac.finalize().into_bytes())
}

fn issue_token(token: &str, email: &str, expires_at: i64, account_id: &str) {
    TOKEN_STORE.issue(
        token_hash(APP_KEY.as_bytes(), token),
        email,
        account_id,
        expires_at,
    );
}

fn is_consumed(token: &str) -> bool {
    TOKEN_STORE.is_consumed(APP_KEY.as_bytes(), token)
}

/// Prefetch-safe landing page: returns the session CSRF token without consuming the link or
/// placing email PII in the URL. All interpolated attributes are HTML-escaped.
async fn show_magic_link(request: Request) -> laravel::Result<Html> {
    let token = request.route("token").unwrap_or_default().to_owned();
    let csrf = laravel::session::csrf_token()?;

    Ok(Html::raw(format!(
        "<form method=\"post\" action=\"/magic-link/{token}\">\
         <input type=\"hidden\" name=\"_token\" value=\"{csrf}\">\
         </form>",
        token = escape_html_attr(&token),
        csrf = escape_html_attr(&csrf),
    )))
}

/// Single-use consume: recomputes the keyed token hash and atomically marks the record used.
async fn consume_magic_link(request: Request) -> laravel::Result<Redirect> {
    let token = request.route("token").unwrap_or_default().to_owned();
    let now = laravel::now().timestamp().as_second();

    let consumed = TOKEN_STORE
        .consume(APP_KEY.as_bytes(), &token, now)
        .ok_or_else(|| laravel::abort(403))?;

    // A real endpoint would log the account in here; the token was consumed once and only once.
    let _ = consumed;

    Ok(Redirect::to("/dashboard"))
}

fn magic_link_app() -> Application {
    Application::configure()
        .replace_env(Env::default())
        .with_config(|config, _| {
            config.app.key = Some(APP_KEY.clone());
            config.session.driver = Driver::Memory;
        })
        .with_errors(|errors, _| {
            errors.render(|invalid: &InvalidSignature, _request, status| {
                (*invalid == InvalidSignature::Expired)
                    .then_some((status, "This link has expired: we've sent you a new one."))
            });
        })
        .with_routing(|routing, _| {
            // `routing.web(..)` installs StartSession and PreventRequestForgery, so POST consume
            // enforces the session CSRF token.
            routing.web(|route: &mut Router| {
                route
                    .get("/magic-link/{token}", show_magic_link)
                    .middleware(ValidateSignature);
                route
                    .post("/magic-link/{token}", consume_magic_link)
                    .middleware(ValidateSignature);
            });
        })
        .create()
}

/// `signed_route` returns an absolute URL from `context.origin()`; test requests take a path.
fn path(url: &str) -> &str {
    url.strip_prefix("http://localhost").unwrap()
}

fn csrf_from_page(page: &TestResponse) -> String {
    let body = page.text();
    let marker = "name=\"_token\" value=\"";
    let start = body.find(marker).expect("page contains a `_token` field") + marker.len();
    let end = start + body[start..].find('"').expect("`_token` value is quoted");
    body[start..end].to_owned()
}

fn replace_query_value(url: &str, name: &str, value: &str) -> String {
    let (prefix, query) = url.split_once('?').expect("signed URL has a query string");
    let replaced = query
        .split('&')
        .map(|part| {
            if part.starts_with(&format!("{name}=")) {
                format!("{name}={value}")
            } else {
                part.to_owned()
            }
        })
        .collect::<Vec<_>>()
        .join("&");
    format!("{prefix}?{replaced}")
}

#[tokio::test]
async fn valid_signed_url_and_single_use_token_succeeds_once() {
    let app = magic_link_app();
    let token = "valid-single-use-token";
    let email = "alice@example.test";
    let now = app.scope(async || laravel::now().timestamp().as_second()).await;
    issue_token(token, email, now + 600, "0194b1a0-0000-7000-8000-000000000001");

    let url = app
        .scope(async || temporary_signed_route(show_magic_link, 10.minutes(), [("token", token)]))
        .await
        .expect("signed URL is generated");
    assert!(
        url.starts_with(&format!("http://localhost/magic-link/{token}?")),
        "{url}"
    );

    let page = app.get(path(&url)).await;
    page.assert_ok();
    let csrf = csrf_from_page(&page);
    assert!(!csrf.is_empty(), "GET page must expose the session CSRF token");

    app.post(path(&url))
        .with_cookies_from(&page)
        .header("sec-fetch-site", "cross-site")
        .form([("_token", csrf.as_str())])
        .await
        .assert_redirect_to("/dashboard");

    assert!(is_consumed(token), "the single-use token record is marked used");
}

#[tokio::test]
async fn replay_after_consumption_is_rejected() {
    let app = magic_link_app();
    let token = "replay-token";
    let email = "replay@example.test";
    let now = app.scope(async || laravel::now().timestamp().as_second()).await;
    issue_token(token, email, now + 600, "0194b1a0-0000-7000-8000-000000000002");

    let url = app
        .scope(async || temporary_signed_route(show_magic_link, 10.minutes(), [("token", token)]))
        .await
        .expect("signed URL is generated");
    let page = app.get(path(&url)).await;
    page.assert_ok();
    let csrf = csrf_from_page(&page);

    let post = || {
        app.post(path(&url))
            .with_cookies_from(&page)
            .header("sec-fetch-site", "cross-site")
            .form([("_token", csrf.as_str())])
    };

    post().await.assert_redirect_to("/dashboard");
    assert!(is_consumed(token));

    // Repeating the exact same POST (valid signature and valid CSRF/cookies) is rejected because
    // the token is already consumed.
    post().await.assert_forbidden();
}

#[tokio::test]
async fn tampered_url_or_signature_fails_verification() {
    let app = magic_link_app();
    let token = "tamper-token";
    let email = "tamper@example.test";
    let now = app.scope(async || laravel::now().timestamp().as_second()).await;
    issue_token(token, email, now + 600, "0194b1a0-0000-7000-8000-000000000003");

    let url = app
        .scope(async || temporary_signed_route(show_magic_link, 10.minutes(), [("token", token)]))
        .await
        .expect("signed URL is generated");

    // Fetch a legitimate session/CSRF pair so the tampered POST exercises signature validation,
    // not CSRF failure.
    let page = app.get(path(&url)).await;
    page.assert_ok();
    let csrf = csrf_from_page(&page);

    let tampered = [
        url.replacen(
            &format!("/magic-link/{token}"),
            &format!("/magic-link/{token}-changed"),
            1,
        ),
        replace_query_value(&url, "expires", "9999999999"),
        replace_query_value(&url, "signature", "0000000000000000000000000000000000000000000000000000000000000000"),
        format!("{url}&admin=1"),
    ];

    for (index, changed) in tampered.iter().enumerate() {
        assert_ne!(changed, &url, "mutation #{index} must change the URL");
        app.get(path(changed)).await.assert_forbidden();
        app.post(path(changed))
            .with_cookies_from(&page)
            .header("sec-fetch-site", "cross-site")
            .header("x-csrf-token", &csrf)
            .await
            .assert_forbidden();
    }

    assert!(!is_consumed(token), "failed signature checks never consume the token");
}

#[tokio::test]
async fn expired_signed_url_and_expired_token_fail_verification() {
    let app = magic_link_app();
    app.travel_to("2026-10-05T09:00:00Z".parse::<Timestamp>().expect("valid timestamp"));

    let token = "expiring-signed-token";
    let email = "expired-link@example.test";
    let now = app.scope(async || laravel::now().timestamp().as_second()).await;
    issue_token(token, email, now + 3600, "0194b1a0-0000-7000-8000-000000000004");

    let url = app
        .scope(async || temporary_signed_route(show_magic_link, 10.minutes(), [("token", token)]))
        .await
        .expect("signed URL is generated");

    app.travel(11.minutes());
    app.get(path(&url))
        .await
        .assert_forbidden()
        .assert_see("we've sent you a new one");

    // A fresh signed URL whose token record is already past `expires_at` in the store still fails
    // consume with 403, proving the store-level expiry check is independent of the URL expiry.
    let expired_token = "expired-store-token";
    let expired_email = "expired-record@example.test";
    let now = app.scope(async || laravel::now().timestamp().as_second()).await;
    issue_token(expired_token, expired_email, now - 1, "0194b1a0-0000-7000-8000-000000000005");

    let fresh_url = app
        .scope(async || temporary_signed_route(show_magic_link, 10.minutes(), [("token", expired_token)]))
        .await
        .expect("signed URL is generated");

    let page = app.get(path(&fresh_url)).await;
    page.assert_ok();
    let csrf = csrf_from_page(&page);

    app.post(path(&fresh_url))
        .with_cookies_from(&page)
        .header("sec-fetch-site", "cross-site")
        .form([("_token", csrf.as_str())])
        .await
        .assert_forbidden();

    assert!(!is_consumed(expired_token));
}

#[tokio::test]
async fn get_prefetch_does_not_consume_token_and_post_consumes_atomically() {
    let app = magic_link_app();
    let token = "prefetch-token";
    let email = "prefetch@example.test";
    let now = app.scope(async || laravel::now().timestamp().as_second()).await;
    issue_token(token, email, now + 600, "0194b1a0-0000-7000-8000-000000000006");

    let url = app
        .scope(async || temporary_signed_route(show_magic_link, 10.minutes(), [("token", token)]))
        .await
        .expect("signed URL is generated");

    // Link scanners and mail prefetchers issue repeated GETs; none may consume the token.
    let mut page = app.get(path(&url)).await;
    page.assert_ok();
    for _ in 0..2 {
        page = app.get(path(&url)).await;
        page.assert_ok();
    }
    assert!(!is_consumed(token), "GET prefetches leave the token unconsumed");
    let csrf = csrf_from_page(&page);

    // POST without a CSRF token: cross-site request is rejected by PreventRequestForgery.
    app.post(path(&url))
        .with_cookies_from(&page)
        .header("sec-fetch-site", "cross-site")
        .await
        .assert_forbidden()
        .assert_header("x-csrf-error", "token-mismatch");
    assert!(!is_consumed(token), "CSRF failure never reaches consume");

    // POST with a wrong `_token` value must also fail CSRF validation without consuming.
    app.post(path(&url))
        .with_cookies_from(&page)
        .header("sec-fetch-site", "cross-site")
        .form([("_token", "wrong-csrf-token")])
        .await
        .assert_forbidden()
        .assert_header("x-csrf-error", "token-mismatch");
    assert!(!is_consumed(token));

    // `TestRequest::token()` sends `Authorization: Bearer`, not CSRF; it must not pass.
    app.post(path(&url))
        .with_cookies_from(&page)
        .header("sec-fetch-site", "cross-site")
        .token(&csrf)
        .await
        .assert_forbidden();
    assert!(!is_consumed(token));

    let valid_post = || {
        app.post(path(&url))
            .with_cookies_from(&page)
            .header("sec-fetch-site", "cross-site")
            .header("x-csrf-token", &csrf)
    };

    valid_post().await.assert_redirect_to("/dashboard");
    assert!(is_consumed(token), "first valid POST consumes the token");

    valid_post().await.assert_forbidden();
}
