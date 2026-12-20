//! Real PostgreSQL 17 integration coverage for `/settings/profile` and
//! `/settings/appearance`.

mod support;

use kit_auth::{AuthConfig, email_verification_hash};
use laravel::http::StatusCode;
use laravel::testing::MakesHttpRequests;
use serde_json::json;
use support::{
    CapturedMail, TestEnv, db_exec, db_text, path_from_url, register_user, user_by_id,
    valid_config,
};

const PASSWORD: &str = "correct horse battery";

fn verification_mail_count(env: &TestEnv) -> usize {
    env.mail
        .sent()
        .into_iter()
        .filter(|mail| matches!(mail, CapturedMail::Verification(_)))
        .count()
}

fn config_with_prefix(prefix: &str) -> AuthConfig {
    let mut config = valid_config();
    config.route_prefix = prefix.to_owned();
    config
}

#[tokio::test]
async fn settings_routes_require_authentication() {
    let env = TestEnv::new().await;

    for (method, path) in [
        ("get", "/settings/profile"),
        ("post", "/settings/profile"),
        ("get", "/settings/appearance"),
        ("post", "/settings/appearance"),
    ] {
        let response = if method == "get" {
            env.app.get(path).header("x-inertia", "true").await
        } else {
            env.app
                .post(path)
                .header("x-inertia", "true")
                .json(json!({}))
                .await
        };
        assert_ne!(
            response.status(),
            StatusCode::NOT_FOUND,
            "{method} {path} must be registered"
        );
        assert_ne!(
            response.status(),
            StatusCode::OK,
            "{method} {path} must reject unauthenticated callers"
        );
    }
}

#[tokio::test]
async fn profile_settings_get_update_email_reset_and_validation() {
    let env = TestEnv::new().await;
    let ada = register_user(&env, "Ada Lovelace", "ada@example.test", PASSWORD).await;
    let _grace = register_user(&env, "Grace Hopper", "grace@example.test", PASSWORD).await;

    // Mark Ada verified so we can assert name-only update preserves verification
    // and email change clears it.
    db_exec(
        &env,
        format!(
            "UPDATE users SET email_verified_at = now() WHERE id = '{}'",
            ada.id
        ),
    )
    .await;

    let login = env
        .app
        .post("/login")
        .json(json!({ "email": "ada@example.test", "password": PASSWORD }))
        .await;
    login.assert_ok();

    let sent_before = verification_mail_count(&env);

    // GET /settings/profile returns camelCase ProfileSettingsPageProps.
    let page = env
        .app
        .get("/settings/profile")
        .header("x-inertia", "true")
        .with_cookies_from(&login)
        .await;
    page.assert_ok();
    let payload = page.json();
    assert_eq!(payload["component"], "Settings/Profile");
    assert_eq!(payload["props"]["user"]["id"], ada.id.to_string());
    assert_eq!(payload["props"]["user"]["name"], "Ada Lovelace");
    assert_eq!(payload["props"]["user"]["email"], "ada@example.test");
    assert!(payload["props"]["user"]["emailVerifiedAt"].is_string());
    assert_eq!(payload["props"]["canChangeEmail"], true);
    assert!(payload["props"]["status"].is_null());

    // Updating name only (same email, different casing/whitespace) keeps
    // email_verified_at and does not re-send verification mail.
    let update_name = env
        .app
        .post("/settings/profile")
        .header("x-inertia", "true")
        .with_cookies_from(&login)
        .json(json!({
            "name": "  Ada Byron  ",
            "email": "  ADA@EXAMPLE.TEST  ",
        }))
        .await;
    update_name.assert_status(StatusCode::SEE_OTHER);
    assert_eq!(update_name.header("location"), Some("/settings/profile"));

    let refreshed_after_name = env
        .app
        .get("/settings/profile")
        .header("x-inertia", "true")
        .with_cookies_from(&update_name)
        .await;
    refreshed_after_name.assert_ok();
    let name_props = refreshed_after_name.json();
    assert_eq!(name_props["props"]["user"]["name"], "Ada Byron");
    assert_eq!(name_props["props"]["user"]["email"], "ada@example.test");
    assert!(name_props["props"]["user"]["emailVerifiedAt"].is_string());
    assert_eq!(name_props["props"]["status"], "Profile updated.");
    assert_eq!(verification_mail_count(&env), sent_before);

    // Flash status is cleared on the following request.
    let after_flash = env
        .app
        .get("/settings/profile")
        .header("x-inertia", "true")
        .with_cookies_from(&refreshed_after_name)
        .await;
    after_flash.assert_ok();
    assert!(after_flash.json()["props"]["status"].is_null());

    // Duplicate email (case-insensitive) is rejected with Inertia errors.
    let duplicate = env
        .app
        .post("/settings/profile")
        .header("x-inertia", "true")
        .with_cookies_from(&after_flash)
        .json(json!({
            "name": "Ada Byron",
            "email": "GRACE@EXAMPLE.TEST",
        }))
        .await;
    duplicate.assert_status(StatusCode::SEE_OTHER);
    assert_eq!(duplicate.header("location"), Some("/settings/profile"));

    let duplicate_page = env
        .app
        .get("/settings/profile")
        .header("x-inertia", "true")
        .with_cookies_from(&duplicate)
        .await;
    duplicate_page.assert_ok();
    assert!(
        duplicate_page.json()["props"]["errors"]["email"]
            .as_str()
            .is_some_and(|msg| msg.contains("already registered")),
        "expected duplicate email error, got: {}",
        duplicate_page.json()
    );
    assert_eq!(
        user_by_id(&env, &ada.id.to_string()).await.expect("ada").email,
        "ada@example.test"
    );

    // Invalid name (>120 chars) and invalid email populate both field errors.
    let invalid = env
        .app
        .post("/settings/profile")
        .header("x-inertia", "true")
        .with_cookies_from(&duplicate_page)
        .json(json!({
            "name": "a".repeat(121),
            "email": "not-an-email",
        }))
        .await;
    invalid.assert_status(StatusCode::SEE_OTHER);

    let invalid_page = env
        .app
        .get("/settings/profile")
        .header("x-inertia", "true")
        .with_cookies_from(&invalid)
        .await;
    invalid_page.assert_ok();
    assert!(invalid_page.json()["props"]["errors"]["name"].is_string());
    assert!(invalid_page.json()["props"]["errors"]["email"].is_string());

    // Pure JSON request (no x-inertia) gets 422 JSON with field errors.
    let invalid_json = env
        .app
        .post("/settings/profile")
        .header("accept", "application/json")
        .with_cookies_from(&invalid_page)
        .json(json!({
            "name": "   ",
            "email": format!("{}@example.test", "a".repeat(250)),
        }))
        .await;
    invalid_json.assert_status(StatusCode::UNPROCESSABLE_ENTITY);
    let invalid_body = invalid_json.json();
    assert!(invalid_body["errors"]["name"].is_array());
    assert!(invalid_body["errors"]["email"].is_array());

    // Pure JSON duplicate email also returns 422 with email error.
    let duplicate_json = env
        .app
        .post("/settings/profile")
        .header("accept", "application/json")
        .with_cookies_from(&invalid_json)
        .json(json!({
            "name": "Ada Byron",
            "email": "grace@example.test",
        }))
        .await;
    duplicate_json.assert_status(StatusCode::UNPROCESSABLE_ENTITY);
    assert!(duplicate_json.json()["errors"]["email"].is_array());

    // Changing email resets email_verified_at and sends a new verification email.
    let change_email = env
        .app
        .post("/settings/profile")
        .header("x-inertia", "true")
        .with_cookies_from(&duplicate_json)
        .json(json!({
            "name": "Ada King",
            "email": "  ADA.NEW@EXAMPLE.TEST ",
        }))
        .await;
    change_email.assert_status(StatusCode::SEE_OTHER);
    assert_eq!(change_email.header("location"), Some("/settings/profile"));

    let changed_page = env
        .app
        .get("/settings/profile")
        .header("x-inertia", "true")
        .with_cookies_from(&change_email)
        .await;
    changed_page.assert_ok();
    let changed_props = changed_page.json();
    assert_eq!(changed_props["props"]["user"]["name"], "Ada King");
    assert_eq!(changed_props["props"]["user"]["email"], "ada.new@example.test");
    assert!(changed_props["props"]["user"]["emailVerifiedAt"].is_null());
    assert_eq!(
        changed_props["props"]["status"],
        "Profile updated. Please verify your new e-mail address."
    );
    assert_eq!(verification_mail_count(&env), sent_before + 1);

    let last_mail = env.mail.last_verification();
    assert_eq!(last_mail.to, "ada.new@example.test");
    let verify_path = path_from_url(&last_mail.verification_url);
    assert!(verify_path.contains(&email_verification_hash("ada.new@example.test")));

    let stored = user_by_id(&env, &ada.id.to_string()).await.expect("ada row");
    assert_eq!(stored.name, "Ada King");
    assert_eq!(stored.email, "ada.new@example.test");
    assert!(stored.email_verified_at.is_none());

    // Pure JSON success returns 200 with { updated, emailChanged }.
    let json_ok = env
        .app
        .post("/settings/profile")
        .header("accept", "application/json")
        .with_cookies_from(&changed_page)
        .json(json!({
            "name": "Ada Countess",
            "email": "ada.new@example.test",
        }))
        .await;
    json_ok.assert_ok();
    assert_eq!(json_ok.json()["updated"], true);
    assert_eq!(json_ok.json()["emailChanged"], false);
}

#[tokio::test]
async fn profile_email_change_skips_verification_mail_when_disabled() {
    let mut config = valid_config();
    config.email_verification = false;
    let env = TestEnv::with_config(config).await;
    let user = register_user(&env, "Linus Torvalds", "linus@example.test", PASSWORD).await;
    db_exec(
        &env,
        format!(
            "UPDATE users SET email_verified_at = now() WHERE id = '{}'",
            user.id
        ),
    )
    .await;

    let login = env
        .app
        .post("/login")
        .json(json!({ "email": "linus@example.test", "password": PASSWORD }))
        .await;
    login.assert_ok();

    let response = env
        .app
        .post("/settings/profile")
        .header("accept", "application/json")
        .with_cookies_from(&login)
        .json(json!({
            "name": "Linus Torvalds",
            "email": "linus2@example.test",
        }))
        .await;
    response.assert_ok();
    assert_eq!(response.json()["updated"], true);
    assert_eq!(response.json()["emailChanged"], true);
    assert_eq!(verification_mail_count(&env), 0);
    assert!(
        user_by_id(&env, &user.id.to_string())
            .await
            .expect("user")
            .email_verified_at
            .is_none()
    );
}

#[tokio::test]
async fn appearance_settings_persists_locale_timezone_theme_and_preset() {
    let env = TestEnv::new().await;
    let user = register_user(&env, "Barbara Liskov", "barbara@example.test", PASSWORD).await;

    let login = env
        .app
        .post("/login")
        .json(json!({ "email": "barbara@example.test", "password": PASSWORD }))
        .await;
    login.assert_ok();

    // Initial GET returns allowed options and null stored theme/preset/status.
    let initial = env
        .app
        .get("/settings/appearance")
        .header("x-inertia", "true")
        .with_cookies_from(&login)
        .await;
    initial.assert_ok();
    let initial_json = initial.json();
    assert_eq!(initial_json["component"], "Settings/Appearance");
    assert_eq!(initial_json["props"]["availableLocales"], json!(["en", "pt-BR"]));
    assert_eq!(
        initial_json["props"]["availableTimezones"],
        json!([
            "UTC",
            "America/Sao_Paulo",
            "America/New_York",
            "America/Chicago",
            "America/Los_Angeles",
            "Europe/London",
            "Europe/Lisbon",
            "Europe/Berlin",
            "Asia/Tokyo",
        ])
    );
    assert!(initial_json["props"]["currentTheme"].is_null());
    assert!(initial_json["props"]["currentThemePreset"].is_null());
    assert!(initial_json["props"]["status"].is_null());

    // Valid Inertia POST persists locale/timezone in DB and theme/preset in session.
    let save = env
        .app
        .post("/settings/appearance")
        .header("x-inertia", "true")
        .with_cookies_from(&initial)
        .json(json!({
            "theme": "dark",
            "themePreset": "emerald",
            "locale": "pt-BR",
            "timezone": "America/Sao_Paulo",
        }))
        .await;
    save.assert_status(StatusCode::SEE_OTHER);
    assert_eq!(save.header("location"), Some("/settings/appearance"));

    let updated = env
        .app
        .get("/settings/appearance")
        .header("x-inertia", "true")
        .with_cookies_from(&save)
        .await;
    updated.assert_ok();
    let updated_json = updated.json();
    assert_eq!(updated_json["props"]["currentTheme"], "dark");
    assert_eq!(updated_json["props"]["currentThemePreset"], "emerald");
    assert_eq!(
        updated_json["props"]["status"],
        "Appearance preferences updated."
    );
    assert_eq!(
        db_text(
            &env,
            format!("SELECT locale FROM users WHERE id = '{}'", user.id)
        )
        .await
        .as_deref(),
        Some("pt-BR")
    );
    assert_eq!(
        db_text(
            &env,
            format!("SELECT timezone FROM users WHERE id = '{}'", user.id)
        )
        .await
        .as_deref(),
        Some("America/Sao_Paulo")
    );

    // Next GET clears flash status while keeping persisted theme/preset.
    let second_get = env
        .app
        .get("/settings/appearance")
        .header("x-inertia", "true")
        .with_cookies_from(&updated)
        .await;
    second_get.assert_ok();
    assert_eq!(second_get.json()["props"]["currentTheme"], "dark");
    assert_eq!(second_get.json()["props"]["currentThemePreset"], "emerald");
    assert!(second_get.json()["props"]["status"].is_null());

    // Omitting themePreset keeps the existing preset in session.
    let without_preset = env
        .app
        .post("/settings/appearance")
        .header("accept", "application/json")
        .with_cookies_from(&second_get)
        .json(json!({
            "theme": "light",
            "locale": "en",
            "timezone": "UTC",
        }))
        .await;
    without_preset.assert_ok();
    assert_eq!(without_preset.json()["updated"], true);
    assert_eq!(without_preset.json()["theme"], "light");
    assert_eq!(without_preset.json()["locale"], "en");
    assert_eq!(without_preset.json()["timezone"], "UTC");

    let check_preset = env
        .app
        .get("/settings/appearance")
        .header("x-inertia", "true")
        .with_cookies_from(&without_preset)
        .await;
    check_preset.assert_ok();
    assert_eq!(check_preset.json()["props"]["currentTheme"], "light");
    assert_eq!(check_preset.json()["props"]["currentThemePreset"], "emerald");

    // Invalid values are rejected with Inertia field errors and do not mutate state.
    let invalid = env
        .app
        .post("/settings/appearance")
        .header("x-inertia", "true")
        .with_cookies_from(&check_preset)
        .json(json!({
            "theme": "sepia",
            "themePreset": "neon",
            "locale": "fr",
            "timezone": "Mars/Olympus",
        }))
        .await;
    invalid.assert_status(StatusCode::SEE_OTHER);

    let invalid_page = env
        .app
        .get("/settings/appearance")
        .header("x-inertia", "true")
        .with_cookies_from(&invalid)
        .await;
    invalid_page.assert_ok();
    let errors = &invalid_page.json()["props"]["errors"];
    assert!(errors["theme"].is_string());
    assert!(errors["themePreset"].is_string());
    assert!(errors["locale"].is_string());
    assert!(errors["timezone"].is_string());
    assert_eq!(invalid_page.json()["props"]["currentTheme"], "light");
    assert_eq!(
        db_text(
            &env,
            format!("SELECT locale FROM users WHERE id = '{}'", user.id)
        )
        .await
        .as_deref(),
        Some("en")
    );

    // Pure JSON invalid returns 422 with errors object.
    let invalid_json = env
        .app
        .post("/settings/appearance")
        .header("accept", "application/json")
        .with_cookies_from(&invalid_page)
        .json(json!({
            "theme": "invalid",
            "themePreset": "invalid",
            "locale": "de",
            "timezone": "Invalid/Zone",
        }))
        .await;
    invalid_json.assert_status(StatusCode::UNPROCESSABLE_ENTITY);
    let body = invalid_json.json();
    assert!(body["errors"]["theme"].is_array());
    assert!(body["errors"]["themePreset"].is_array());
    assert!(body["errors"]["locale"].is_array());
    assert!(body["errors"]["timezone"].is_array());
}

#[tokio::test]
async fn settings_redirects_honor_route_prefix() {
    let env = TestEnv::with_config(config_with_prefix("/account")).await;
    let register = env
        .app
        .post("/account/register")
        .json(json!({
            "name": "Margaret Hamilton",
            "email": "margaret@example.test",
            "password": PASSWORD,
            "password_confirmation": PASSWORD,
        }))
        .await;
    register.assert_ok();
    let login = env
        .app
        .post("/account/login")
        .json(json!({ "email": "margaret@example.test", "password": PASSWORD }))
        .await;
    login.assert_ok();

    let profile = env
        .app
        .post("/account/settings/profile")
        .header("x-inertia", "true")
        .with_cookies_from(&login)
        .json(json!({
            "name": "Margaret H.",
            "email": "margaret@example.test",
        }))
        .await;
    profile.assert_status(StatusCode::SEE_OTHER);
    assert_eq!(profile.header("location"), Some("/account/settings/profile"));

    let appearance = env
        .app
        .post("/account/settings/appearance")
        .header("x-inertia", "true")
        .with_cookies_from(&profile)
        .json(json!({
            "theme": "system",
            "locale": "en",
            "timezone": "UTC",
        }))
        .await;
    appearance.assert_status(StatusCode::SEE_OTHER);
    assert_eq!(
        appearance.header("location"),
        Some("/account/settings/appearance")
    );
}
