//! Real PostgreSQL 17 integration coverage for the core auth flows.
//!
//! Every test builds its own application on the shared test database, runs the
//! auth migrations, and asserts against the actual rows the handlers wrote.

mod support;

use kit_auth::{
    AuthConfig, AuthPrivacyHook, GENERIC_INVALID_RESET_MESSAGE, GENERIC_RESET_MESSAGE,
    MagicLinkService, SocialAuthService, TotpService, email_verification_hash,
};
use kit_core::{
    KitCoreBootState, ModuleRegistry, NavigationRegistry, PageContractRegistry, PermissionRegistry,
    PrivacyHook, PrivacyRegistry, PrivacySubject, UserId,
};
use laravel::http::StatusCode;
use laravel::testing::MakesHttpRequests;
use serde_json::json;
use support::{
    TestEnv, TestOptions, db_exec, db_i64, db_text, path_from_url, query_param, register_user,
    user_by_email, valid_config,
};

const PASSWORD: &str = "correct horse battery";

fn config_without(feature: &str) -> AuthConfig {
    let mut config = valid_config();
    match feature {
        "email_password" => config.email_password = false,
        "social_login" => config.social_login = false,
        "magic_links" => config.magic_links = false,
        "passkeys" => config.passkeys = false,
        "totp_mfa" => config.totp_mfa = false,
        "email_verification" => config.email_verification = false,
        "password_reset" => config.password_reset = false,
        "session_management" => config.session_management = false,
        other => panic!("unknown feature {other}"),
    }
    config
}

#[tokio::test]
async fn provider_registers_foundation_modules_permissions_navigation_and_hooks() {
    let env = TestEnv::new().await;

    let state = env.app.resolve::<KitCoreBootState>().await;
    assert_eq!(
        state.count(),
        1,
        "the nested KitCoreServiceProvider boots exactly once per application"
    );

    let modules = env.app.resolve::<ModuleRegistry>().await;
    assert!(modules.contains("auth"), "the auth module is registered");
    let descriptor = modules
        .modules()
        .iter()
        .find(|module| module.id == "auth")
        .expect("the auth module descriptor exists");
    assert_eq!(descriptor.version, kit_auth::AUTH_MODULE_VERSION);
    modules.validate().expect("the module graph has no cycle");

    let permissions = env.app.resolve::<PermissionRegistry>().await;
    let registered = permissions.for_module("auth");
    let expected = kit_auth::auth_permissions();
    assert_eq!(
        registered.len(),
        expected.len(),
        "every auth permission is registered"
    );
    for permission in expected {
        assert!(
            permissions.contains(&permission.key),
            "permission `{}` is registered",
            permission.key
        );
    }

    let navigation = env.app.resolve::<NavigationRegistry>().await;
    let security = navigation
        .all()
        .iter()
        .find(|item| item.id == "auth.security")
        .expect("the security navigation entry is registered");
    assert_eq!(security.href, "/settings/security");
    assert_eq!(security.module_id, "auth");

    let contracts = env.app.resolve::<PageContractRegistry>().await;
    for (component, rust_type) in [
        ("Auth/Login", "LoginPageProps"),
        ("Auth/Register", "RegisterPageProps"),
        ("Auth/MagicLink", "MagicLinkPageProps"),
        ("Auth/MfaChallenge", "MfaChallengePageProps"),
        ("Settings/Security", "SecuritySettingsPageProps"),
    ] {
        let contract = contracts
            .component(component)
            .unwrap_or_else(|| panic!("page contract for `{component}` is registered"));
        assert_eq!(contract.rust_type, rust_type);
        assert_eq!(contract.module_id, "auth");
    }

    let privacy = env.app.resolve::<PrivacyRegistry>().await;
    assert!(
        privacy
            .hooks()
            .iter()
            .any(|hook| hook.module_id() == kit_auth::AUTH_MODULE_ID),
        "AuthPrivacyHook is registered"
    );

    // The bound services are exactly the auth services the handlers inject.
    let _ = env.app.resolve::<TotpService>().await;
    let _ = env.app.resolve::<MagicLinkService>().await;
    let _ = env.app.resolve::<SocialAuthService>().await;
}

#[tokio::test]
async fn disabled_auth_toggles_do_not_register_their_routes() {
    // (feature flag, method, path) — each route must 404 when its flag is off.
    let cases: [(&str, &str, &str); 8] = [
        ("email_password", "get", "/login"),
        // The `GET /email/verify/...` handler is the page the framework's
        // `#[laravel::auth::page(verify_email)]` mark needs, so its route always
        // exists; the gated route for this toggle is the notification endpoint.
        ("email_verification", "post", "/email/verification-notification"),
        ("password_reset", "post", "/forgot-password"),
        ("totp_mfa", "get", "/two-factor-challenge"),
        ("session_management", "get", "/user/sessions"),
        ("passkeys", "post", "/passkeys/login/options"),
        ("magic_links", "get", "/auth/magic-link"),
        ("social_login", "get", "/auth/social/google/redirect"),
    ];

    for (feature, method, path) in cases {
        let env = TestEnv::with_config(config_without(feature)).await;
        let response = if method == "get" {
            env.app.get(path).await
        } else {
            env.app.post(path).json(json!({})).await
        };
        assert_eq!(
            response.status(),
            StatusCode::NOT_FOUND,
            "`{feature}` disabled must not register `{method} {path}`: {}",
            response.text()
        );
    }

    // Control: with everything enabled the same router paths exist (they answer
    // with something other than a router 404).
    let env = TestEnv::new().await;
    for path in [
        "/login",
        "/auth/magic-link",
        "/two-factor-challenge",
    ] {
        let response = env.app.get(path).await;
        assert_ne!(
            response.status(),
            StatusCode::NOT_FOUND,
            "`GET {path}` is registered when its feature is enabled"
        );
    }
    let passkeys = env.app.post("/passkeys/login/options").json(json!({})).await;
    assert_ne!(
        passkeys.status(),
        StatusCode::NOT_FOUND,
        "POST /passkeys/login/options is registered: {}",
        passkeys.text()
    );
}

#[tokio::test]
async fn register_login_security_settings_failed_login_and_logout() {
    let env = TestEnv::new().await;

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
    registered.assert_ok();
    let body = registered.json();
    assert_eq!(body["authenticated"], true);
    let user_id = body["userId"].as_str().expect("userId").to_owned();
    assert!(
        db_text(&env, "SELECT id::text FROM users WHERE email = 'ada@example.test'".to_owned())
            .await
            .is_some_and(|stored| stored == user_id),
        "registration persists the user in PostgreSQL"
    );
    assert!(env.audit.has_action("auth.register"));

    // A fresh login on a second browser session.
    let login = env
        .app
        .post("/login")
        .json(json!({ "email": "ada@example.test", "password": PASSWORD }))
        .await;
    login.assert_ok();
    assert_eq!(login.json()["authenticated"], true);
    assert!(env.audit.has_action("auth.login"));

    // The authenticated security settings page renders the typed props.
    let settings = env
        .app
        .get("/settings/security")
        .header("x-inertia", "true")
        .with_cookies_from(&login)
        .await;
    settings.assert_ok();
    let props = settings.json();
    assert_eq!(props["component"], "Settings/Security");
    assert_eq!(props["props"]["emailVerified"], false);
    assert_eq!(props["props"]["totpEnabled"], false);
    assert_eq!(props["props"]["recoveryCodesRemaining"], 0);
    assert!(props["props"]["passkeys"].as_array().is_some());
    assert_eq!(
        props["props"]["sessions"].as_array().map(Vec::len),
        Some(2),
        "both authenticated sessions are listed: {}",
        props["props"]["sessions"]
    );

    // Wrong password: 401, no session change, failed-login audit.
    let failed = env
        .app
        .post("/login")
        .json(json!({ "email": "ada@example.test", "password": "wrong password value" }))
        .await;
    failed.assert_status(StatusCode::UNAUTHORIZED);
    assert!(env.audit.has_action("auth.login_failed"));
    assert!(
        !failed.text().to_lowercase().contains("wrong password value"),
        "the submitted password never appears in the response"
    );

    // Unknown account: the same 401 and the same public message.
    let unknown = env
        .app
        .post("/login")
        .json(json!({ "email": "nobody@example.test", "password": PASSWORD }))
        .await;
    unknown.assert_status(StatusCode::UNAUTHORIZED);
    assert_eq!(unknown.text(), failed.text());

    let user = user_by_email(&env, "ada@example.test").await.expect("user row");
    let logout = env.app.post("/logout").with_cookies_from(&login).await;
    logout.assert_ok();
    assert_eq!(logout.json()["loggedOut"], true);
    assert!(env.audit.has_action("auth.logout"));
    assert_eq!(
        db_i64(
            &env,
            format!(
                "SELECT COUNT(*)::BIGINT FROM sessions WHERE user_id = '{}'",
                user.id
            ),
        )
        .await,
        1,
        "logout removes only the caller's session"
    );
}

#[tokio::test]
async fn email_verification_end_to_end() {
    let env = TestEnv::new().await;
    let user = register_user(&env, "Grace Hopper", "grace@example.test", PASSWORD).await;
    assert!(user.email_verified_at.is_none());

    let mail = env.mail.last_verification();
    let url = path_from_url(&mail.verification_url);
    let expected_hash = email_verification_hash("grace@example.test");
    assert!(url.starts_with(&format!("/email/verify/{}/", user.id)), "{url}");
    assert!(url.contains(&expected_hash), "{url}");
    assert!(url.contains("signature="), "{url}");

    // The signature is validated and the right user's address is verified.
    let login = env
        .app
        .post("/login")
        .json(json!({ "email": "grace@example.test", "password": PASSWORD }))
        .await;
    login.assert_ok();

    let verified = env.app.get(&url).with_cookies_from(&login).await;
    verified.assert_ok();
    assert_eq!(verified.json()["verified"], true);
    assert_eq!(
        db_i64(
            &env,
            "SELECT COUNT(*)::BIGINT FROM users WHERE email_verified_at IS NOT NULL",
        )
        .await,
        1,
        "email_verified_at is written in PostgreSQL"
    );
    assert!(env.audit.has_action("auth.email_verified"));

    // A tampered signature never reaches the handler.
    let tampered = format!("{url}&tampered=1");
    env.app
        .get(&tampered)
        .with_cookies_from(&login)
        .await
        .assert_status(StatusCode::FORBIDDEN);

    let bad_signature = url.replace("signature=", "signature=0");
    assert_ne!(bad_signature, url);
    env.app
        .get(&bad_signature)
        .with_cookies_from(&login)
        .await
        .assert_status(StatusCode::FORBIDDEN);

    // A valid signature for another user is still rejected for the wrong actor.
    let other = register_user(&env, "Alan Turing", "alan@example.test", PASSWORD).await;
    let other_mail = env.mail.last_verification();
    let other_url = path_from_url(&other_mail.verification_url);
    assert!(other_url.contains(&other.id.to_string()));
    let cross = env.app.get(&other_url).with_cookies_from(&login).await;
    cross.assert_status(StatusCode::FORBIDDEN);
    assert!(
        !cross.text().contains("verified"),
        "a valid link for another user never verifies: {}",
        cross.text()
    );
    assert_eq!(
        db_i64(
            &env,
            "SELECT COUNT(*)::BIGINT FROM users WHERE email_verified_at IS NOT NULL",
        )
        .await,
        1,
        "the other account stays unverified"
    );
}

#[tokio::test]
async fn password_reset_is_anti_enumerating_atomic_and_revokes_sessions() {
    let env = TestEnv::new().await;
    let user = register_user(&env, "Ada Lovelace", "ada@example.test", PASSWORD).await;
    let original_remember = db_text(&env, "SELECT remember_token FROM users LIMIT 1").await;
    let original_hash = db_text(&env, "SELECT password_hash FROM users LIMIT 1")
        .await
        .expect("the password hash is stored");

    // A second live session that the reset must destroy.
    let first_login = env
        .app
        .post("/login")
        .json(json!({ "email": "ada@example.test", "password": PASSWORD }))
        .await;
    first_login.assert_ok();
    let second_login = env
        .app
        .post("/login")
        .json(json!({ "email": "ada@example.test", "password": PASSWORD }))
        .await;
    second_login.assert_ok();
    assert_eq!(
        db_i64(&env, "SELECT COUNT(*)::BIGINT FROM sessions").await,
        3,
        "register plus two logins created three sessions"
    );

    // Anti-enumeration: unknown and known addresses answer identically.
    let known = env
        .app
        .post("/forgot-password")
        .header("x-forwarded-host", "evil.example")
        .json(json!({ "email": "ada@example.test" }))
        .await;
    let unknown = env
        .app
        .post("/forgot-password")
        .json(json!({ "email": "nobody@example.test" }))
        .await;
    assert_eq!(known.status(), unknown.status());
    assert_eq!(known.text(), unknown.text());
    assert_eq!(known.json()["message"], GENERIC_RESET_MESSAGE);
    assert_eq!(unknown.json()["message"], GENERIC_RESET_MESSAGE);
    assert!(env.audit.has_action("auth.password_reset_requested"));
    assert_eq!(
        db_i64(&env, "SELECT COUNT(*)::BIGINT FROM password_reset_tokens").await,
        1,
        "only the known address gets a token row"
    );
    assert_eq!(
        db_i64(
            &env,
            "SELECT COUNT(*)::BIGINT FROM password_reset_tokens WHERE email = 'nobody@example.test'",
        )
        .await,
        0
    );

    let mail = env.mail.last_reset();
    let reset_url = mail.reset_url.clone();
    let token = query_param(&reset_url, "token").expect("the reset link carries a token");
    let email_param = query_param(&reset_url, "email").expect("the reset link carries the address");
    assert_eq!(email_param, "ada@example.test");
    assert!(
        reset_url.starts_with("http://localhost/reset-password?token="),
        "reset URL must use static APP_URL, not forwarded host: {reset_url}"
    );
    assert!(
        !reset_url.contains("evil.example"),
        "reset URL must ignore X-Forwarded-Host: {reset_url}"
    );

    // Spending the token rewrites the password and destroys every session.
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
    reset.assert_ok();
    assert_eq!(reset.json()["reset"], true);
    let new_hash = db_text(&env, "SELECT password_hash FROM users LIMIT 1")
        .await
        .expect("the password hash is stored");
    assert_ne!(new_hash, original_hash, "the stored password hash changed");
    assert_eq!(
        db_i64(
            &env,
            format!(
                "SELECT COUNT(*)::BIGINT FROM sessions WHERE user_id = '{}'",
                user.id
            ),
        )
        .await,
        0,
        "ALL existing sessions are deleted"
    );
    // A remember-me cookie that outlived the reset must not log the old session back in,
    // so the stored token is rotated rather than kept.
    assert_ne!(
        db_text(&env, "SELECT remember_token FROM users LIMIT 1").await,
        original_remember,
        "the remember token is rotated"
    );
    assert!(env.audit.has_action("auth.password_reset_completed"));

    // Replay: identical status and message as every other unspendable token.
    let replay = env
        .app
        .post("/reset-password")
        .json(json!({
            "token": token,
            "email": "ada@example.test",
            "password": "another password value",
            "password_confirmation": "another password value",
        }))
        .await;
    replay.assert_status(StatusCode::BAD_REQUEST);
    assert_eq!(
        replay.json()["message"].as_str().expect("message"),
        GENERIC_INVALID_RESET_MESSAGE
    );

    // Wrong address with a real token: byte-identical answer, zero `INVALID_USER` leak.
    let wrong_email = env
        .app
        .post("/reset-password")
        .json(json!({
            "token": token,
            "email": "someone-else@example.test",
            "password": "another password value",
            "password_confirmation": "another password value",
        }))
        .await;
    wrong_email.assert_status(replay.status());
    assert_eq!(wrong_email.text(), replay.text());
    assert!(!wrong_email.text().contains("INVALID_USER"));
    assert!(!wrong_email.text().to_lowercase().contains("not found"));

    // Unknown token for a known address: the same answer again.
    let unknown_token = env
        .app
        .post("/reset-password")
        .json(json!({
            "token": "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA",
            "email": "ada@example.test",
            "password": "another password value",
            "password_confirmation": "another password value",
        }))
        .await;
    unknown_token.assert_status(StatusCode::BAD_REQUEST);
    assert_eq!(
        unknown_token.json()["message"].as_str().expect("message"),
        GENERIC_INVALID_RESET_MESSAGE
    );

    // The new password is the one that works now.
    let login = env
        .app
        .post("/login")
        .json(json!({ "email": "ada@example.test", "password": "a brand new password" }))
        .await;
    login.assert_ok();
    let old = env
        .app
        .post("/login")
        .json(json!({ "email": "ada@example.test", "password": PASSWORD }))
        .await;
    old.assert_status(StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn update_password_keeps_caller_session_revokes_others_and_rotates_credentials() {
    let env = TestEnv::new().await;
    let user = register_user(&env, "Ada Lovelace", "ada@example.test", PASSWORD).await;

    let other_session = env
        .app
        .post("/login")
        .json(json!({ "email": "ada@example.test", "password": PASSWORD }))
        .await;
    other_session.assert_ok();

    let caller = env
        .app
        .post("/login")
        .json(json!({ "email": "ada@example.test", "password": PASSWORD }))
        .await;
    caller.assert_ok();

    let original_remember = db_text(
        &env,
        format!("SELECT remember_token FROM users WHERE id = '{}'", user.id),
    )
    .await;

    let new_password = "updated horse battery staple";
    let updated = env
        .app
        .put("/user/password")
        .with_cookies_from(&caller)
        .header("accept", "application/json")
        .json(json!({
            "current_password": PASSWORD,
            "password": new_password,
            "password_confirmation": new_password,
        }))
        .await;
    updated.assert_ok();
    assert_eq!(updated.json()["updated"], true);
    assert_ne!(
        db_text(
            &env,
            format!("SELECT remember_token FROM users WHERE id = '{}'", user.id),
        )
        .await,
        original_remember,
        "remember token must rotate on password update"
    );

    // (a) Caller's own session stays valid on subsequent authenticated requests
    // (using the regenerated cookie returned by PUT /user/password).
    let caller_check = env
        .app
        .get("/user/sessions")
        .with_cookies_from(&updated)
        .await;
    caller_check.assert_ok();
    assert_eq!(
        caller_check.json().as_array().map(Vec::len),
        Some(1),
        "only caller session remains"
    );

    // (b) Pre-existing other session is revoked.
    let other_check = env
        .app
        .get("/user/sessions")
        .with_cookies_from(&other_session)
        .await;
    other_check.assert_status(StatusCode::UNAUTHORIZED);

    // (c) Old password fails while new password logs in.
    env.app
        .post("/login")
        .json(json!({ "email": "ada@example.test", "password": PASSWORD }))
        .await
        .assert_status(StatusCode::UNAUTHORIZED);
    env.app
        .post("/login")
        .json(json!({ "email": "ada@example.test", "password": new_password }))
        .await
        .assert_ok();
}

#[tokio::test]
async fn register_reports_field_errors_to_inertia_and_keeps_the_json_contract() {
    let env = TestEnv::new().await;

    // Inertia browser submit: every field error at once, `303` back to /register.
    let invalid = env
        .app
        .post("/register")
        .header("x-inertia", "true")
        .json(json!({
            "name": "   ",
            "email": "not-an-email",
            "password": "short",
            "password_confirmation": "different value",
        }))
        .await;
    invalid.assert_status(StatusCode::SEE_OTHER);
    assert_eq!(invalid.header("location"), Some("/register"));

    let page = env
        .app
        .get("/register")
        .header("x-inertia", "true")
        .with_cookies_from(&invalid)
        .await;
    page.assert_ok();
    let props = page.json();
    let errors = &props["props"]["errors"];
    for field in ["name", "email", "password", "password_confirmation"] {
        assert!(
            errors[field]
                .as_str()
                .is_some_and(|message| !message.is_empty()),
            "expected a `{field}` error, got: {props}"
        );
    }
    assert_eq!(
        db_i64(&env, "SELECT COUNT(*)::BIGINT FROM users").await,
        0,
        "a failed Inertia registration creates no user"
    );

    register_user(&env, "Ada Lovelace", "ada@example.test", PASSWORD).await;

    // Duplicate address over Inertia: `303` with the email error flashed.
    let duplicate = env
        .app
        .post("/register")
        .header("x-inertia", "true")
        .json(json!({
            "name": "Ada Two",
            "email": "ADA@example.test",
            "password": PASSWORD,
            "password_confirmation": PASSWORD,
        }))
        .await;
    duplicate.assert_status(StatusCode::SEE_OTHER);
    assert_eq!(duplicate.header("location"), Some("/register"));

    let duplicate_page = env
        .app
        .get("/register")
        .header("x-inertia", "true")
        .with_cookies_from(&duplicate)
        .await;
    duplicate_page.assert_ok();
    assert!(
        duplicate_page.json()["props"]["errors"]["email"]
            .as_str()
            .is_some_and(|message| message.contains("already registered")),
        "expected the duplicate email error, got: {}",
        duplicate_page.json()
    );
    assert_eq!(
        db_i64(&env, "SELECT COUNT(*)::BIGINT FROM users").await,
        1,
        "the duplicate registration creates no second user"
    );

    // Pure JSON callers keep `409` for the duplicate address...
    let json_duplicate = env
        .app
        .post("/register")
        .header("accept", "application/json")
        .json(json!({
            "name": "Ada Two",
            "email": "ada@example.test",
            "password": PASSWORD,
            "password_confirmation": PASSWORD,
        }))
        .await;
    json_duplicate.assert_status(StatusCode::CONFLICT);
    assert!(json_duplicate.json()["message"].is_string());

    // ...and `422` with a `message` and per-field `errors` for an invalid payload.
    let json_invalid = env
        .app
        .post("/register")
        .header("accept", "application/json")
        .json(json!({
            "name": "   ",
            "email": "not-an-email",
            "password": "short",
            "password_confirmation": "different value",
        }))
        .await;
    json_invalid.assert_status(StatusCode::UNPROCESSABLE_ENTITY);
    let body = json_invalid.json();
    assert!(
        body["message"].is_string(),
        "a message accompanies the errors: {body}"
    );
    for field in ["name", "email", "password", "password_confirmation"] {
        assert!(
            body["errors"][field].is_array(),
            "expected an array of `{field}` errors, got: {body}"
        );
    }
}

#[tokio::test]
async fn login_reports_errors_to_inertia_and_keeps_the_json_contract() {
    let env = TestEnv::with_config(valid_config().with_login_rate_limit_per_min(2)).await;
    register_user(&env, "Ada Lovelace", "ada@example.test", PASSWORD).await;
    register_user(&env, "Grace Hopper", "grace@example.test", PASSWORD).await;

    // Empty field set: `303` back to /login, one error per missing field.
    let empty = env
        .app
        .post("/login")
        .header("x-inertia", "true")
        .json(json!({ "email": "", "password": "" }))
        .await;
    empty.assert_status(StatusCode::SEE_OTHER);
    assert_eq!(empty.header("location"), Some("/login"));
    let empty_page = env
        .app
        .get("/login")
        .header("x-inertia", "true")
        .with_cookies_from(&empty)
        .await;
    empty_page.assert_ok();
    assert!(empty_page.json()["props"]["errors"]["email"].is_string());
    assert!(empty_page.json()["props"]["errors"]["password"].is_string());

    // Wrong password over Inertia: the generic sentence, never the password.
    let wrong = env
        .app
        .post("/login")
        .header("x-inertia", "true")
        .json(json!({ "email": "ada@example.test", "password": "wrong password value" }))
        .await;
    wrong.assert_status(StatusCode::SEE_OTHER);
    assert_eq!(wrong.header("location"), Some("/login"));
    let wrong_page = env
        .app
        .get("/login")
        .header("x-inertia", "true")
        .with_cookies_from(&wrong)
        .await;
    wrong_page.assert_ok();
    let wrong_message = wrong_page.json()["props"]["errors"]["email"]
        .as_str()
        .expect("an email error")
        .to_owned();
    assert!(!wrong_message.contains("wrong password value"));

    // Unknown account over Inertia: the same sentence, so neither enumerates.
    let unknown = env
        .app
        .post("/login")
        .header("x-inertia", "true")
        .json(json!({ "email": "nobody@example.test", "password": PASSWORD }))
        .await;
    unknown.assert_status(StatusCode::SEE_OTHER);
    let unknown_page = env
        .app
        .get("/login")
        .header("x-inertia", "true")
        .with_cookies_from(&unknown)
        .await;
    unknown_page.assert_ok();
    assert_eq!(
        unknown_page.json()["props"]["errors"]["email"],
        json!(wrong_message.clone()),
        "an unknown account answers exactly like a wrong password"
    );
    assert!(env.audit.has_action("auth.login_failed"));

    // Third Inertia attempt inside the window trips the rate limit.
    env.app
        .post("/login")
        .header("x-inertia", "true")
        .json(json!({ "email": "ada@example.test", "password": "wrong password value" }))
        .await
        .assert_status(StatusCode::SEE_OTHER);
    let limited = env
        .app
        .post("/login")
        .header("x-inertia", "true")
        .json(json!({ "email": "ada@example.test", "password": PASSWORD }))
        .await;
    limited.assert_status(StatusCode::SEE_OTHER);
    assert_eq!(limited.header("location"), Some("/login"));
    let limited_page = env
        .app
        .get("/login")
        .header("x-inertia", "true")
        .with_cookies_from(&limited)
        .await;
    limited_page.assert_ok();
    assert!(
        limited_page.json()["props"]["errors"]["email"]
            .as_str()
            .is_some_and(|message| message.contains("Too many login attempts")),
        "expected the rate-limit error, got: {}",
        limited_page.json()
    );

    // Pure JSON: an empty field set and a wrong password keep `401`...
    let json_empty = env
        .app
        .post("/login")
        .header("accept", "application/json")
        .json(json!({ "email": "", "password": "" }))
        .await;
    json_empty.assert_status(StatusCode::UNAUTHORIZED);
    let json_wrong = env
        .app
        .post("/login")
        .header("accept", "application/json")
        .json(json!({ "email": "grace@example.test", "password": "wrong password value" }))
        .await;
    json_wrong.assert_status(StatusCode::UNAUTHORIZED);
    let json_unknown = env
        .app
        .post("/login")
        .header("accept", "application/json")
        .json(json!({ "email": "nobody-else@example.test", "password": PASSWORD }))
        .await;
    json_unknown.assert_status(StatusCode::UNAUTHORIZED);
    assert_eq!(
        json_wrong.text(),
        json_unknown.text(),
        "the JSON bodies stay byte-identical"
    );

    // ...and the exhausted window keeps `429`.
    let json_limited = env
        .app
        .post("/login")
        .header("accept", "application/json")
        .json(json!({ "email": "ada@example.test", "password": PASSWORD }))
        .await;
    json_limited.assert_status(StatusCode::TOO_MANY_REQUESTS);
}

#[tokio::test]
async fn update_password_reports_errors_to_inertia_and_keeps_the_json_contract() {
    let env = TestEnv::new().await;
    register_user(&env, "Ada Lovelace", "ada@example.test", PASSWORD).await;
    let login = env
        .app
        .post("/login")
        .json(json!({ "email": "ada@example.test", "password": PASSWORD }))
        .await;
    login.assert_ok();

    // Wrong current password over Inertia: `303` back to the security settings.
    let wrong = env
        .app
        .put("/user/password")
        .header("x-inertia", "true")
        .with_cookies_from(&login)
        .json(json!({
            "current_password": "not the current password",
            "password": "a brand new password",
            "password_confirmation": "a brand new password",
        }))
        .await;
    wrong.assert_status(StatusCode::SEE_OTHER);
    assert_eq!(wrong.header("location"), Some("/settings/security"));
    let wrong_page = env
        .app
        .get("/settings/security")
        .header("x-inertia", "true")
        .with_cookies_from(&wrong)
        .await;
    wrong_page.assert_ok();
    assert!(
        wrong_page.json()["props"]["errors"]["current_password"]
            .as_str()
            .is_some_and(|message| message.contains("does not match")),
        "expected a current_password error, got: {}",
        wrong_page.json()
    );

    // Short and mismatched new password over Inertia: both field errors.
    let invalid = env
        .app
        .put("/user/password")
        .header("x-inertia", "true")
        .with_cookies_from(&wrong_page)
        .json(json!({
            "current_password": PASSWORD,
            "password": "short",
            "password_confirmation": "a different value",
        }))
        .await;
    invalid.assert_status(StatusCode::SEE_OTHER);
    assert_eq!(invalid.header("location"), Some("/settings/security"));
    let invalid_page = env
        .app
        .get("/settings/security")
        .header("x-inertia", "true")
        .with_cookies_from(&invalid)
        .await;
    invalid_page.assert_ok();
    assert!(invalid_page.json()["props"]["errors"]["password"].is_string());
    assert!(invalid_page.json()["props"]["errors"]["password_confirmation"].is_string());

    // Pure JSON keeps `401` for the wrong current password...
    let json_wrong = env
        .app
        .put("/user/password")
        .header("accept", "application/json")
        .with_cookies_from(&invalid_page)
        .json(json!({
            "current_password": "not the current password",
            "password": "a brand new password",
        }))
        .await;
    json_wrong.assert_status(StatusCode::UNAUTHORIZED);

    // ...and `422` with field errors for an invalid new password.
    let json_invalid = env
        .app
        .put("/user/password")
        .header("accept", "application/json")
        .with_cookies_from(&invalid_page)
        .json(json!({ "current_password": PASSWORD, "password": "short" }))
        .await;
    json_invalid.assert_status(StatusCode::UNPROCESSABLE_ENTITY);
    assert!(json_invalid.json()["errors"]["password"].is_array());
}

#[tokio::test]
async fn forgot_password_reports_errors_to_inertia_and_keeps_the_json_contract() {
    let env = TestEnv::with_config(valid_config().with_login_rate_limit_per_min(50)).await;
    register_user(&env, "Ada Lovelace", "ada@example.test", PASSWORD).await;

    // Inertia: an empty and a malformed address both redirect back to the form.
    for email in ["", "not-an-email"] {
        let invalid = env
            .app
            .post("/forgot-password")
            .header("x-inertia", "true")
            .json(json!({ "email": email }))
            .await;
        invalid.assert_status(StatusCode::SEE_OTHER);
        assert_eq!(invalid.header("location"), Some("/forgot-password"));
    }

    // Inertia: a known and an unknown address answer identically.
    let known = env
        .app
        .post("/forgot-password")
        .header("x-inertia", "true")
        .json(json!({ "email": "ada@example.test" }))
        .await;
    let unknown = env
        .app
        .post("/forgot-password")
        .header("x-inertia", "true")
        .json(json!({ "email": "nobody@example.test" }))
        .await;
    known.assert_status(StatusCode::SEE_OTHER);
    unknown.assert_status(StatusCode::SEE_OTHER);
    assert_eq!(known.header("location"), Some("/forgot-password"));
    assert_eq!(known.status(), unknown.status());
    assert_eq!(known.header("location"), unknown.header("location"));
    assert_eq!(
        db_i64(&env, "SELECT COUNT(*)::BIGINT FROM password_reset_tokens").await,
        1,
        "only the known address gets a reset token"
    );

    // Pure JSON keeps the generic `200` body for both addresses.
    let json_known = env
        .app
        .post("/forgot-password")
        .header("accept", "application/json")
        .json(json!({ "email": "ada@example.test" }))
        .await;
    json_known.assert_ok();
    assert_eq!(json_known.json()["message"], json!(GENERIC_RESET_MESSAGE));
    assert_eq!(json_known.json()["sent"], json!(true));
    let json_unknown = env
        .app
        .post("/forgot-password")
        .header("accept", "application/json")
        .json(json!({ "email": "nobody-else@example.test" }))
        .await;
    json_unknown.assert_ok();
    assert_eq!(json_unknown.text(), json_known.text());
}

#[tokio::test]
async fn reset_password_reports_errors_to_inertia_and_keeps_the_json_contract() {
    let env = TestEnv::with_config(valid_config().with_login_rate_limit_per_min(50)).await;
    register_user(&env, "Ada Lovelace", "ada@example.test", PASSWORD).await;

    // Inertia: an invalid payload redirects back with `303`.
    let invalid = env
        .app
        .post("/reset-password")
        .header("x-inertia", "true")
        .json(json!({
            "email": "not-an-email",
            "token": "",
            "password": "short",
            "password_confirmation": "a different value",
        }))
        .await;
    invalid.assert_status(StatusCode::SEE_OTHER);
    assert_eq!(invalid.header("location"), Some("/reset-password"));

    // Inertia: a well-formed but unspendable token redirects back too.
    let unspendable = env
        .app
        .post("/reset-password")
        .header("x-inertia", "true")
        .json(json!({
            "email": "ada@example.test",
            "token": "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA",
            "password": "a brand new password",
            "password_confirmation": "a brand new password",
        }))
        .await;
    unspendable.assert_status(StatusCode::SEE_OTHER);
    assert_eq!(unspendable.header("location"), Some("/reset-password"));

    // Pure JSON keeps `422` for an invalid password and `400` for the token.
    let json_invalid = env
        .app
        .post("/reset-password")
        .header("accept", "application/json")
        .json(json!({
            "email": "ada@example.test",
            "token": "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA",
            "password": "short",
            "password_confirmation": "short",
        }))
        .await;
    json_invalid.assert_status(StatusCode::UNPROCESSABLE_ENTITY);
    let json_unspendable = env
        .app
        .post("/reset-password")
        .header("accept", "application/json")
        .json(json!({
            "email": "ada@example.test",
            "token": "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA",
            "password": "a brand new password",
            "password_confirmation": "a brand new password",
        }))
        .await;
    json_unspendable.assert_status(StatusCode::BAD_REQUEST);
    assert_eq!(
        json_unspendable.json()["message"],
        json!(GENERIC_INVALID_RESET_MESSAGE)
    );

    // Inertia: a real token still resets and redirects to the login page.
    env.app
        .post("/forgot-password")
        .json(json!({ "email": "ada@example.test" }))
        .await
        .assert_ok();
    let reset_url = env.mail.last_reset().reset_url.clone();
    let token = query_param(&reset_url, "token").expect("the reset link carries a token");
    let reset = env
        .app
        .post("/reset-password")
        .header("x-inertia", "true")
        .json(json!({
            "email": "ada@example.test",
            "token": token,
            "password": "a brand new password",
            "password_confirmation": "a brand new password",
        }))
        .await;
    reset.assert_status(StatusCode::SEE_OTHER);
    assert_eq!(reset.header("location"), Some("/login"));
    env.app
        .post("/login")
        .json(json!({ "email": "ada@example.test", "password": "a brand new password" }))
        .await
        .assert_ok();
}

#[tokio::test]
async fn email_verification_is_skipped_when_the_feature_is_off() {
    let config = config_without("email_verification");
    let env = TestEnv::with_options(TestOptions {
        config,
        ..TestOptions::default()
    })
    .await;
    let user = register_user(&env, "Ada Lovelace", "ada@example.test", PASSWORD).await;
    assert!(user.email_verified_at.is_none());
    assert!(
        env.mail.sent().is_empty(),
        "no verification mail is sent when verification is disabled"
    );
}

#[tokio::test]
async fn auth_privacy_hook_exports_without_secrets_and_deletes_every_row() {
    let env = TestEnv::new().await;
    let user = register_user(&env, "Ada Lovelace", "ada@example.test", PASSWORD).await;
    let login = env
        .app
        .post("/login")
        .json(json!({ "email": "ada@example.test", "password": PASSWORD }))
        .await;
    login.assert_ok();
    let subject = PrivacySubject {
        user_id: user.id,
        account_id: None,
    };

    // Give the subject a social identity, a passkey, a confirmed TOTP enrollment,
    // recovery codes, a magic-link token, and a live session.
    let social_service = env.app.resolve::<SocialAuthService>().await;
    let profile = laravel::auth::social::User::fake("privacy-subject")
        .verified_email("ada@example.test")
        .into();
    let (_, linked) = env
        .app
        .scope(async || {
            social_service
                .complete_login(&profile, Some(&user), None)
                .await
        })
        .await
        .expect("the social identity links");
    assert!(linked);

    let authenticator = support::TestPasskeyAuthenticator::new(9, "example.test");
    let options = env
        .app
        .post("/user/passkeys/options")
        .with_cookies_from(&login)
        .await;
    options.assert_ok();
    let options = options.json();
    let credential = authenticator.registration_credential(
        options["options"]["challenge"]
            .as_str()
            .or_else(|| options["challenge"].as_str())
            .expect("challenge"),
        "https://example.test",
        0,
    );
    let register = env
        .app
        .post("/user/passkeys")
        .with_cookies_from(&login)
        .json(json!({ "name": "Test key", "credential": credential }))
        .await;
    assert_eq!(register.status(), StatusCode::CREATED, "{}", register.text());

    db_exec_confirm_totp(&env, &user.id).await;
    db_exec(
        &env,
        format!(
            "INSERT INTO magic_link_tokens (id, user_id, email, token_hash, expires_at) \
             VALUES (gen_random_uuid(), '{}', 'ada@example.test', '\\x00'::bytea, now() + interval '10 minutes')",
            user.id
        ),
    )
    .await;
    assert!(db_i64(&env, "SELECT COUNT(*)::BIGINT FROM sessions").await >= 1);

    let privacy = env.app.resolve::<PrivacyRegistry>().await;
    let hook = privacy
        .hooks()
        .iter()
        .find(|hook| hook.module_id() == "auth")
        .expect("AuthPrivacyHook is registered")
        .clone();
    assert_eq!(hook.module_id(), AuthPrivacyHook.module_id());

    let raw_session_id = db_text(
        &env,
        format!(
            "SELECT id::text FROM sessions WHERE user_id = '{}' LIMIT 1",
            user.id
        ),
    )
    .await
    .expect("a live session exists");

    let bundle = env
        .app
        .scope(async || hook.export(&subject).await)
        .await
        .expect("the export succeeds");
    assert_eq!(bundle.module_id, "auth");
    let records = &bundle.records;
    assert_eq!(records["user"]["email"], "ada@example.test");
    assert_eq!(records["user"]["two_factor_enabled"], true);
    assert_eq!(records["social_identities"].as_array().map(Vec::len), Some(1));
    assert_eq!(records["passkeys"].as_array().map(Vec::len), Some(1));
    let exported_sessions = records["sessions"].as_array().expect("sessions");
    assert!(!exported_sessions.is_empty());
    assert!(exported_sessions.iter().all(|session| {
        session.get("id").is_none()
            && session["id_prefix"]
                .as_str()
                .is_some_and(|prefix| prefix.ends_with("..."))
    }));

    // Zero secret material anywhere in the exported bundle.
    let serialized = serde_json::to_string(&bundle).expect("the bundle serializes");
    assert!(
        !serialized.contains(&raw_session_id),
        "the export must never leak raw bearer session ids: {serialized}"
    );
    for secret in [
        "password_hash",
        "remember_token",
        "two_factor_secret",
        "code_hash",
        "credential",
        "payload",
        "token_hash",
    ] {
        assert!(
            !serialized.contains(secret),
            "the export must never contain `{secret}`: {serialized}"
        );
    }

    // Anonymize: PII is scrubbed and every auth-owned row is deleted.
    let report = env
        .app
        .scope(async || hook.anonymize(&subject).await)
        .await
        .expect("the anonymize succeeds");
    assert_eq!(report.module_id, "auth");
    assert!(report.records_affected >= 2, "{:?}", report);

    assert_eq!(
        db_text(&env, "SELECT name FROM users LIMIT 1").await.as_deref(),
        Some("Deleted User")
    );
    let anonymized_email = db_text(&env, "SELECT email FROM users LIMIT 1")
        .await
        .expect("the user row survives anonymization");
    assert!(anonymized_email.starts_with("deleted-"), "{anonymized_email}");
    assert!(anonymized_email.ends_with("@anonymized.invalid"), "{anonymized_email}");
    assert_eq!(
        db_text(&env, "SELECT password_hash FROM users LIMIT 1").await,
        None
    );
    assert_eq!(
        db_text(&env, "SELECT two_factor_secret FROM users LIMIT 1").await,
        None
    );
    assert_eq!(
        db_i64(&env, "SELECT COUNT(*)::BIGINT FROM users WHERE anonymized_at IS NOT NULL").await,
        1
    );
    for table in [
        "sessions",
        "user_passkeys",
        "user_social_identities",
        "user_recovery_codes",
        "magic_link_tokens",
        "password_reset_tokens",
    ] {
        assert_eq!(
            db_i64(&env, format!("SELECT COUNT(*)::BIGINT FROM {table}")).await,
            0,
            "anonymize deletes every `{table}` row"
        );
    }

    // Delete: a second subject's rows are removed entirely.
    let doomed = register_user(&env, "Temp User", "temp@example.test", PASSWORD).await;
    let doomed_subject = PrivacySubject {
        user_id: doomed.id,
        account_id: None,
    };
    let report = env
        .app
        .scope(async || hook.delete(&doomed_subject).await)
        .await
        .expect("the delete succeeds");
    assert!(report.records_affected >= 2, "{:?}", report);
    assert_eq!(
        db_i64(
            &env,
            format!("SELECT COUNT(*)::BIGINT FROM users WHERE id = '{}'", doomed.id),
        )
        .await,
        0,
        "the deleted user row is gone"
    );
    assert_eq!(
        db_i64(
            &env,
            format!("SELECT COUNT(*)::BIGINT FROM sessions WHERE user_id = '{}'", doomed.id),
        )
        .await,
        0
    );
    // The anonymized subject is untouched by the other subject's delete.
    assert_eq!(
        db_i64(&env, "SELECT COUNT(*)::BIGINT FROM users").await,
        1
    );
}

async fn db_exec_confirm_totp(env: &TestEnv, user_id: &UserId) {
    support::db_exec(
        env,
        format!(
            "UPDATE users SET two_factor_secret = 'JBSWY3DPEHPK3PXPJBSWY3DPEHPK3PXP', \
             two_factor_confirmed_at = now() WHERE id = '{user_id}'"
        ),
    )
    .await;
    support::db_exec(
        env,
        format!(
            "INSERT INTO user_recovery_codes (id, user_id, code_hash) \
             VALUES (gen_random_uuid(), '{user_id}', '\\x01'::bytea), \
                    (gen_random_uuid(), '{user_id}', '\\x02'::bytea)"
        ),
    )
    .await;
}

#[tokio::test]
async fn totp_enrollment_mfa_challenge_replay_recovery_codes_and_disable() {
    // This flow signs in more than the default five times a minute; the throttle is
    // exercised by its own test.
    let env = TestEnv::with_config(valid_config().with_login_rate_limit_per_min(100)).await;
    let user = register_user(&env, "Ada Lovelace", "ada@example.test", PASSWORD).await;

    let login = env
        .app
        .post("/login")
        .json(json!({ "email": "ada@example.test", "password": PASSWORD }))
        .await;
    login.assert_ok();

    let enable = env
        .app
        .post("/user/two-factor-authentication")
        .with_cookies_from(&login)
        .await;
    enable.assert_ok();
    let setup = enable.json();
    let secret = setup["secret"].as_str().expect("secret").to_owned();
    let otpauth = setup["otpauthUrl"].as_str().expect("otpauth url");
    assert!(otpauth.starts_with("otpauth://totp/"), "{otpauth}");
    assert!(otpauth.contains(&secret), "{otpauth}");
    let qr = setup["qrCodeSvg"].as_str().expect("qr svg");
    assert!(qr.starts_with("<svg"), "{}", &qr[..qr.len().min(40)]);
    assert!(qr.contains("<rect"), "the QR code has dark modules");
    let recovery_codes: Vec<String> = setup["recoveryCodes"]
        .as_array()
        .expect("recovery codes")
        .iter()
        .map(|code| code.as_str().expect("code").to_owned())
        .collect();
    assert_eq!(recovery_codes.len(), 8, "eight recovery codes are issued");
    assert!(env.audit.has_action("auth.mfa_enabled"));

    // Confirm with a real TOTP code for the current step.
    let code = TotpService::code_at(&secret, TotpService::current_counter()).expect("totp code");
    let confirm = env
        .app
        .post("/user/confirmed-two-factor-authentication")
        .with_cookies_from(&login)
        .json(json!({ "code": code }))
        .await;
    confirm.assert_ok();
    assert!(env.audit.has_action("auth.mfa_confirmed"));
    assert_eq!(
        db_i64(
            &env,
            "SELECT COUNT(*)::BIGINT FROM users WHERE two_factor_confirmed_at IS NOT NULL",
        )
        .await,
        1
    );

    // A password login now stops at the second factor.
    let mfa_login = env
        .app
        .post("/login")
        .json(json!({ "email": "ada@example.test", "password": PASSWORD }))
        .await;
    mfa_login.assert_ok();
    assert_eq!(mfa_login.json()["mfaRequired"], true);
    let still_guest = env
        .app
        .get("/user/sessions")
        .with_cookies_from(&mfa_login)
        .await;
    assert!(
        still_guest.status().is_client_error(),
        "the password step alone does not authenticate a session: {}",
        still_guest.text()
    );

    let challenge_page = env
        .app
        .get("/two-factor-challenge")
        .with_cookies_from(&mfa_login)
        .await;
    challenge_page.assert_ok();

    let wrong = env
        .app
        .post("/two-factor-challenge")
        .with_cookies_from(&mfa_login)
        .json(json!({ "code": "000000" }))
        .await;
    wrong.assert_status(StatusCode::UNPROCESSABLE_ENTITY);
    assert!(env.audit.has_action("auth.mfa_failed"));

    // Step `current` was reserved by the confirmation above, so the login uses the
    // next step — inside the accepted window, and a different replay slot.
    let next_code = TotpService::code_at(&secret, TotpService::current_counter() + 1)
        .expect("next totp code");
    let verified = env
        .app
        .post("/two-factor-challenge")
        .with_cookies_from(&mfa_login)
        .json(json!({ "code": next_code }))
        .await;
    verified.assert_ok();
    assert_eq!(verified.json()["authenticated"], true);
    assert!(env.audit.has_action("auth.mfa_verified"));

    // TOTP replay: the same step is accepted once, then refused for a new challenge.
    let replay_login = env
        .app
        .post("/login")
        .json(json!({ "email": "ada@example.test", "password": PASSWORD }))
        .await;
    replay_login.assert_ok();
    let replay = env
        .app
        .post("/two-factor-challenge")
        .with_cookies_from(&replay_login)
        .json(json!({ "code": next_code }))
        .await;
    replay.assert_status(StatusCode::UNPROCESSABLE_ENTITY);
    assert!(
        db_text(
            &env,
            format!(
                "SELECT payload FROM sessions WHERE user_id = '{}' ORDER BY last_activity DESC LIMIT 1",
                user.id
            )
        )
        .await
        .is_some()
    );

    // A recovery code works exactly once.
    let recovery = recovery_codes[0].clone();
    let recovery_login = env
        .app
        .post("/login")
        .json(json!({ "email": "ada@example.test", "password": PASSWORD }))
        .await;
    recovery_login.assert_ok();
    let accepted = env
        .app
        .post("/two-factor-challenge")
        .with_cookies_from(&recovery_login)
        .json(json!({ "recovery_code": recovery }))
        .await;
    accepted.assert_ok();
    assert!(env.audit.has_action("auth.mfa_recovery_code_used"));

    let recovery_replay_login = env
        .app
        .post("/login")
        .json(json!({ "email": "ada@example.test", "password": PASSWORD }))
        .await;
    recovery_replay_login.assert_ok();
    let replayed = env
        .app
        .post("/two-factor-challenge")
        .with_cookies_from(&recovery_replay_login)
        .json(json!({ "recovery_code": recovery }))
        .await;
    replayed.assert_status(StatusCode::UNPROCESSABLE_ENTITY);

    // Concurrent spend race: two parallel challenges with the exact same code.
    let racer = recovery_codes[1].clone();
    let first = env
        .app
        .post("/login")
        .json(json!({ "email": "ada@example.test", "password": PASSWORD }))
        .await;
    first.assert_ok();
    let second = env
        .app
        .post("/login")
        .json(json!({ "email": "ada@example.test", "password": PASSWORD }))
        .await;
    second.assert_ok();
    let (left, right) = tokio::join!(
        env.app
            .post("/two-factor-challenge")
            .with_cookies_from(&first)
            .json(json!({ "recovery_code": racer })),
        env.app
            .post("/two-factor-challenge")
            .with_cookies_from(&second)
            .json(json!({ "recovery_code": racer })),
    );
    let successes = [left.status(), right.status()]
        .into_iter()
        .filter(StatusCode::is_success)
        .count();
    assert_eq!(
        successes, 1,
        "exactly one concurrent recovery-code spend succeeds: {} / {}",
        left.status(),
        right.status()
    );

    // Regenerating replaces every code: the remaining original codes stop working.
    let regenerate = env
        .app
        .post("/user/two-factor-recovery-codes")
        .with_cookies_from(&verified)
        .await;
    regenerate.assert_ok();
    let regenerated: Vec<String> = regenerate.json()["recoveryCodes"]
        .as_array()
        .expect("recovery codes")
        .iter()
        .map(|code| code.as_str().expect("code").to_owned())
        .collect();
    assert_eq!(regenerated.len(), 8);
    assert!(!regenerated.contains(&recovery_codes[2]));
    assert!(env.audit.has_action("auth.mfa_recovery_codes_regenerated"));
    assert_eq!(
        db_i64(
            &env,
            "SELECT COUNT(*)::BIGINT FROM user_recovery_codes WHERE used_at IS NULL",
        )
        .await,
        8
    );

    let stale_login = env
        .app
        .post("/login")
        .json(json!({ "email": "ada@example.test", "password": PASSWORD }))
        .await;
    stale_login.assert_ok();
    let stale = env
        .app
        .post("/two-factor-challenge")
        .with_cookies_from(&stale_login)
        .json(json!({ "recovery_code": recovery_codes[2].clone() }))
        .await;
    stale.assert_status(StatusCode::UNPROCESSABLE_ENTITY);

    // Disable removes the secret and every recovery code.
    let disable = env
        .app
        .delete("/user/two-factor-authentication")
        .with_cookies_from(&verified)
        .await;
    disable.assert_ok();
    assert_eq!(disable.json()["enabled"], false);
    assert!(env.audit.has_action("auth.mfa_disabled"));
    assert_eq!(
        db_text(&env, "SELECT two_factor_secret FROM users LIMIT 1").await,
        None
    );
    assert_eq!(
        db_i64(&env, "SELECT COUNT(*)::BIGINT FROM user_recovery_codes").await,
        0
    );

    let plain_login = env
        .app
        .post("/login")
        .json(json!({ "email": "ada@example.test", "password": PASSWORD }))
        .await;
    plain_login.assert_ok();
    assert_eq!(plain_login.json()["authenticated"], true);
}

#[tokio::test]
async fn session_management_lists_revokes_and_keeps_the_current_session() {
    let env = TestEnv::new().await;
    let owner = register_user(&env, "Ada Lovelace", "ada@example.test", PASSWORD).await;
    let intruder = register_user(&env, "Eve Attacker", "eve@example.test", PASSWORD).await;

    let first = env
        .app
        .post("/login")
        .json(json!({ "email": "ada@example.test", "password": PASSWORD }))
        .await;
    first.assert_ok();
    let second = env
        .app
        .post("/login")
        .json(json!({ "email": "ada@example.test", "password": PASSWORD }))
        .await;
    second.assert_ok();

    let listed = env.app.get("/user/sessions").with_cookies_from(&first).await;
    listed.assert_ok();
    let sessions = listed.json();
    let sessions = sessions.as_array().expect("a JSON array of sessions");
    assert_eq!(sessions.len(), 3, "register plus two logins: {sessions:?}");
    let current: Vec<&serde_json::Value> = sessions
        .iter()
        .filter(|session| session["isCurrent"] == json!(true))
        .collect();
    assert_eq!(current.len(), 1, "exactly one session is current");
    assert!(sessions.iter().all(|session| session["id"].is_string()));

    let owner_first_session = sessions[0]["id"].as_str().expect("session id").to_owned();
    assert_ne!(
        owner_first_session,
        current[0]["id"].as_str().expect("current id"),
        "the first row is not necessarily the caller"
    );

    // Cross-user revoke: 404 and the target row survives.
    let intruder_session = env
        .app
        .post("/login")
        .json(json!({ "email": "eve@example.test", "password": PASSWORD }))
        .await;
    intruder_session.assert_ok();
    let target = db_text(
        &env,
        format!(
            "SELECT id FROM sessions WHERE user_id = '{}' ORDER BY last_activity ASC LIMIT 1",
            intruder.id
        ),
    )
    .await
    .expect("the intruder has a session");
    let cross = env
        .app
        .delete(format!("/user/sessions/{target}"))
        .with_cookies_from(&first)
        .await;
    cross.assert_status(StatusCode::NOT_FOUND);
    assert_eq!(
        db_i64(
            &env,
            format!("SELECT COUNT(*)::BIGINT FROM sessions WHERE id = '{target}'"),
        )
        .await,
        1,
        "the foreign session is preserved"
    );

    // Owner revoke: 204 and the row disappears.
    let owner_target = db_text(
        &env,
        format!(
            "SELECT id FROM sessions WHERE user_id = '{}' ORDER BY last_activity ASC LIMIT 1",
            owner.id
        ),
    )
    .await
    .expect("the owner has a session");
    let revoked = env
        .app
        .delete(format!("/user/sessions/{owner_target}"))
        .with_cookies_from(&first)
        .await;
    revoked.assert_status(StatusCode::NO_CONTENT);
    assert_eq!(
        db_i64(
            &env,
            format!("SELECT COUNT(*)::BIGINT FROM sessions WHERE id = '{owner_target}'"),
        )
        .await,
        0
    );
    assert!(env.audit.has_action("auth.session_revoked"));

    // DELETE /user/sessions keeps only the caller.
    let others = env
        .app
        .delete("/user/sessions")
        .with_cookies_from(&first)
        .await;
    others.assert_ok();
    let revoked_count = others.json()["revoked"].as_u64().expect("revoked count");
    assert!(revoked_count >= 1, "{revoked_count}");
    assert_eq!(
        db_i64(
            &env,
            format!("SELECT COUNT(*)::BIGINT FROM sessions WHERE user_id = '{}'", owner.id),
        )
        .await,
        1,
        "only the current session remains"
    );
    assert!(env.audit.has_action("auth.sessions_others_revoked"));
    assert!(user_by_email(&env, "ada@example.test").await.is_some());
}

#[tokio::test]
async fn closed_registration_blocks_register_and_flashes_the_public_surface() {
    let env = TestEnv::with_config(valid_config().registration_enabled(false)).await;

    // Pure JSON callers get a `403` they can branch on, for both the page and the
    // submit endpoint.
    let json_page = env
        .app
        .get("/register")
        .header("accept", "application/json")
        .await;
    json_page.assert_status(StatusCode::FORBIDDEN);
    let body = json_page.json();
    assert_eq!(body["code"], json!("registration_disabled"));
    assert!(
        body["message"]
            .as_str()
            .is_some_and(|message| message == "Registration is currently disabled."),
        "unexpected message: {body}"
    );

    let json_submit = env
        .app
        .post("/register")
        .header("accept", "application/json")
        .json(json!({
            "name": "Ada Lovelace",
            "email": "ada@example.test",
            "password": PASSWORD,
            "password_confirmation": PASSWORD,
        }))
        .await;
    json_submit.assert_status(StatusCode::FORBIDDEN);
    assert_eq!(json_submit.json()["code"], json!("registration_disabled"));
    assert_eq!(
        db_i64(&env, "SELECT COUNT(*)::BIGINT FROM users").await,
        0,
        "a closed registration creates no user"
    );
    assert!(
        !env.audit.has_action("auth.register"),
        "a refused registration writes no audit event"
    );

    // Inertia visits and plain browser form posts get a `303` back to /login.
    let inertia_page = env
        .app
        .get("/register")
        .header("x-inertia", "true")
        .await;
    inertia_page.assert_status(StatusCode::SEE_OTHER);
    assert_eq!(inertia_page.header("location"), Some("/login"));

    let browser_page = env.app.get("/register").await;
    browser_page.assert_status(StatusCode::SEE_OTHER);
    assert_eq!(browser_page.header("location"), Some("/login"));

    let inertia_submit = env
        .app
        .post("/register")
        .header("x-inertia", "true")
        .json(json!({
            "name": "Ada Lovelace",
            "email": "ada@example.test",
            "password": PASSWORD,
            "password_confirmation": PASSWORD,
        }))
        .await;
    inertia_submit.assert_status(StatusCode::SEE_OTHER);
    assert_eq!(inertia_submit.header("location"), Some("/login"));

    let browser_submit = env
        .app
        .post("/register")
        .header("accept", "text/html")
        .header("content-type", "application/x-www-form-urlencoded")
        .body("name=Grace+Hopper&email=grace%40example.test&password=correct+horse+battery&password_confirmation=correct+horse+battery")
        .await;
    browser_submit.assert_status(StatusCode::SEE_OTHER);
    assert_eq!(browser_submit.header("location"), Some("/login"));
    assert_eq!(
        db_i64(&env, "SELECT COUNT(*)::BIGINT FROM users").await,
        0,
        "no refused submit creates a user"
    );

    // The login page carries the flashed sentence and both registration flags.
    let login = env
        .app
        .get("/login")
        .header("x-inertia", "true")
        .with_cookies_from(&inertia_submit)
        .await;
    login.assert_ok();
    let page = login.json();
    let props = &page["props"];
    assert_eq!(page["component"], json!("Auth/Login"), "{page}");
    assert_eq!(
        props["status"],
        json!("Registration is currently disabled."),
        "the flashed sentence reaches the login page: {props}"
    );
    assert_eq!(props["registrationEnabled"], json!(false));
    assert_eq!(props["canRegister"], json!(false));
    assert_eq!(props["canResetPassword"], json!(true));
}

#[tokio::test]
async fn open_registration_renders_the_register_page_and_creates_users() {
    let env = TestEnv::new().await;

    let page = env
        .app
        .get("/register")
        .header("x-inertia", "true")
        .await;
    page.assert_ok();
    assert_eq!(
        page.json()["component"],
        json!("Auth/Register"),
        "{}",
        page.json()
    );

    let user = register_user(&env, "Ada Lovelace", "ada@example.test", PASSWORD).await;
    assert_eq!(user.email, "ada@example.test");
    assert!(env.audit.has_action("auth.register"));

    let login = env
        .app
        .get("/login")
        .header("x-inertia", "true")
        .await;
    login.assert_ok();
    let page = login.json();
    let props = &page["props"];
    assert_eq!(page["component"], json!("Auth/Login"), "{page}");
    assert_eq!(props["registrationEnabled"], json!(true));
    assert_eq!(props["canRegister"], json!(true));
    assert_eq!(props["status"], json!(null));
}
