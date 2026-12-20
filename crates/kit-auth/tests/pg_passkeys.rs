//! Real PostgreSQL 17 WebAuthn coverage: ES256 registration and authentication
//! through the HTTP endpoints, with the ceremony state kept in the session.

mod support;

use kit_auth::AuthUser;
use laravel::http::StatusCode;
use laravel::testing::{MakesHttpRequests, TestResponse};
use serde_json::{Value, json};
use support::{
    TestEnv, TestPasskeyAuthenticator, db_i64, db_text, register_user, user_by_email, valid_config,
};

const PASSWORD: &str = "correct horse battery";
const ORIGIN: &str = "https://example.test";

/// Register a user through the public endpoint and sign them in.
async fn signed_in_user(env: &TestEnv, email: &str) -> (AuthUser, TestResponse) {
    let user = register_user(env, "Ada Lovelace", email, PASSWORD).await;
    let login = env
        .app
        .post("/login")
        .json(json!({ "email": email, "password": PASSWORD }))
        .await;
    login.assert_ok();
    (user, login)
}

/// Ask for a registration challenge over HTTP and build the credential for it.
async fn registration_credential(
    env: &TestEnv,
    session: &TestResponse,
    authenticator: &TestPasskeyAuthenticator,
    sign_count: u32,
) -> (String, Value) {
    let options = env
        .app
        .post("/user/passkeys/options")
        .with_cookies_from(session)
        .await;
    options.assert_ok();
    let options = options.json();
    let challenge = options["challenge"]
        .as_str()
        .expect("the options carry a challenge")
        .to_owned();
    let credential = authenticator.registration_credential(&challenge, ORIGIN, sign_count);
    (challenge, credential)
}

/// Perform a full registration and return the created passkey DTO.
async fn register_passkey(
    env: &TestEnv,
    session: &TestResponse,
    authenticator: &TestPasskeyAuthenticator,
    sign_count: u32,
) -> Value {
    let (_, credential) = registration_credential(env, session, authenticator, sign_count).await;
    let created = env
        .app
        .post("/user/passkeys")
        .with_cookies_from(session)
        .json(json!({ "name": "MacBook Touch ID", "credential": credential }))
        .await;
    assert_eq!(created.status(), StatusCode::CREATED, "{}", created.text());
    created.json()
}

/// Ask for an authentication challenge over HTTP and build the assertion for it.
async fn login_assertion(
    env: &TestEnv,
    session: Option<&TestResponse>,
    authenticator: &TestPasskeyAuthenticator,
    origin: &str,
    sign_count: u32,
    rp_id_override: Option<&str>,
) -> (Value, Value) {
    let request = env.app.post("/passkeys/login/options");
    let request = match session {
        Some(session) => request.with_cookies_from(session),
        None => request,
    };
    let options = request.await;
    options.assert_ok();
    let options = options.json();
    let challenge = options["challenge"]
        .as_str()
        .expect("the options carry a challenge");
    let assertion = authenticator.assertion_credential(
        challenge,
        origin,
        sign_count,
        rp_id_override,
        None,
    );
    (options, assertion)
}

#[tokio::test]
async fn es256_registration_stores_a_uuidv7_row_and_returns_the_dto() {
    let env = TestEnv::new().await;
    let (user, login) = signed_in_user(&env, "ada@example.test").await;
    let authenticator = TestPasskeyAuthenticator::new(7, "example.test");

    let dto = register_passkey(&env, &login, &authenticator, 0).await;

    let passkey_id = dto["id"].as_str().expect("the dto carries an id");
    // UUIDv7: version nibble 7 and the RFC 9562 variant.
    let parsed: uuid::Uuid = passkey_id.parse().expect("the id is a uuid");
    assert_eq!(parsed.get_version_num(), 7, "passkey ids are UUIDv7");
    assert_eq!(dto["name"], "MacBook Touch ID");
    assert_eq!(dto["signCount"], 0);
    assert_eq!(dto["backupEligible"], false);

    assert_eq!(
        db_text(
            &env,
            format!(
                "SELECT user_id::text FROM user_passkeys WHERE id = '{passkey_id}'"
            ),
        )
        .await
        .as_deref(),
        Some(user.id.to_string().as_str()),
        "the row belongs to the signed-in user"
    );
    assert_eq!(
        db_i64(&env, "SELECT sign_count::BIGINT FROM user_passkeys").await,
        0
    );
    assert_eq!(
        db_text(&env, "SELECT last_used_at::text FROM user_passkeys").await,
        None,
        "a fresh passkey has never been used"
    );
    assert!(env.audit.has_action("auth.passkey_registered"));
}

#[tokio::test]
async fn registration_challenge_is_single_use() {
    let env = TestEnv::new().await;
    let (_, login) = signed_in_user(&env, "ada@example.test").await;
    let authenticator = TestPasskeyAuthenticator::new(8, "example.test");

    let (_, credential) = registration_credential(&env, &login, &authenticator, 0).await;
    let first = env
        .app
        .post("/user/passkeys")
        .with_cookies_from(&login)
        .json(json!({ "name": "Key", "credential": credential.clone() }))
        .await;
    assert_eq!(first.status(), StatusCode::CREATED, "{}", first.text());

    let replay = env
        .app
        .post("/user/passkeys")
        .with_cookies_from(&login)
        .json(json!({ "name": "Key again", "credential": credential }))
        .await;
    assert_eq!(
        replay.status(),
        StatusCode::BAD_REQUEST,
        "the ceremony state is pulled from the session: {}",
        replay.text()
    );
    assert_eq!(
        db_i64(&env, "SELECT COUNT(*)::BIGINT FROM user_passkeys").await,
        1,
        "the replay stores nothing"
    );
}

#[tokio::test]
async fn duplicate_credential_id_is_rejected() {
    let env = TestEnv::new().await;
    let (_, login) = signed_in_user(&env, "ada@example.test").await;
    let authenticator = TestPasskeyAuthenticator::new(9, "example.test");

    register_passkey(&env, &login, &authenticator, 0).await;

    // The same authenticator, in a second ceremony: the credential id is now in
    // the ceremony's exclude list, which the browser and the verifier both refuse.
    let (_, credential) = registration_credential(&env, &login, &authenticator, 0).await;
    let duplicate = env
        .app
        .post("/user/passkeys")
        .with_cookies_from(&login)
        .json(json!({ "name": "Second key", "credential": credential }))
        .await;
    assert_eq!(
        duplicate.status(),
        StatusCode::BAD_REQUEST,
        "an already-registered credential is excluded from the request: {}",
        duplicate.text()
    );
    assert_eq!(
        db_i64(&env, "SELECT COUNT(*)::BIGINT FROM user_passkeys").await,
        1
    );

    // A different account cannot claim the same `credential_id` either: its own
    // ceremony has no reason to exclude a credential it never saw.
    let (_, other_login) = signed_in_user(&env, "grace@example.test").await;
    let (_, credential) = registration_credential(&env, &other_login, &authenticator, 0).await;
    let stolen = env
        .app
        .post("/user/passkeys")
        .with_cookies_from(&other_login)
        .json(json!({ "name": "Stolen", "credential": credential }))
        .await;
    assert_eq!(
        stolen.status(),
        StatusCode::CONFLICT,
        "the unique credential id is enforced across accounts: {}",
        stolen.text()
    );
    assert_eq!(
        db_i64(&env, "SELECT COUNT(*)::BIGINT FROM user_passkeys").await,
        1
    );
}

#[tokio::test]
async fn es256_authentication_logs_in_and_updates_the_sign_count() {
    let env = TestEnv::new().await;
    let (user, login) = signed_in_user(&env, "ada@example.test").await;
    let authenticator = TestPasskeyAuthenticator::new(10, "example.test");
    register_passkey(&env, &login, &authenticator, 0).await;

    // A signed-out browser starts the ceremony without a session user.
    let visitor = env.app.get("/login").await;
    let (_, assertion) =
        login_assertion(&env, Some(&visitor), &authenticator, ORIGIN, 4, None).await;
    let authenticated = env
        .app
        .post("/passkeys/login")
        .with_cookies_from(&visitor)
        .json(assertion)
        .await;
    assert_eq!(
        authenticated.status(),
        StatusCode::OK,
        "the assertion verifies: {}",
        authenticated.text()
    );
    assert_eq!(authenticated.json()["authenticated"], true);
    assert_eq!(
        authenticated.json()["userId"].as_str().expect("user id"),
        user.id.to_string()
    );

    // The session that the ceremony started in is now authenticated.
    let sessions = env
        .app
        .get("/user/sessions")
        .with_cookies_from(&authenticated)
        .await;
    sessions.assert_ok();
    assert!(
        !sessions
            .json()
            .as_array()
            .expect("a JSON array of sessions")
            .is_empty(),
        "the passkey ceremony authenticated the session"
    );

    assert_eq!(
        db_i64(&env, "SELECT sign_count::BIGINT FROM user_passkeys").await,
        4,
        "the stored counter follows the authenticator"
    );
    assert!(
        db_text(&env, "SELECT last_used_at::text FROM user_passkeys")
            .await
            .is_some(),
        "the passkey records its last use"
    );
    assert!(env.audit.has_action("auth.passkey_authenticated"));
}

#[tokio::test]
async fn authentication_challenge_is_single_use() {
    let env = TestEnv::new().await;
    let (_, login) = signed_in_user(&env, "ada@example.test").await;
    let authenticator = TestPasskeyAuthenticator::new(11, "example.test");
    register_passkey(&env, &login, &authenticator, 0).await;

    let visitor = env.app.get("/login").await;
    let (_, assertion) =
        login_assertion(&env, Some(&visitor), &authenticator, ORIGIN, 1, None).await;
    let first = env
        .app
        .post("/passkeys/login")
        .with_cookies_from(&visitor)
        .json(assertion.clone())
        .await;
    assert_eq!(first.status(), StatusCode::OK, "{}", first.text());

    let replay = env
        .app
        .post("/passkeys/login")
        .with_cookies_from(&visitor)
        .json(assertion)
        .await;
    assert_eq!(
        replay.status(),
        StatusCode::BAD_REQUEST,
        "the authentication ceremony state is single use: {}",
        replay.text()
    );
}

#[tokio::test]
async fn origin_mismatch_is_rejected() {
    let env = TestEnv::new().await;
    let (_, login) = signed_in_user(&env, "ada@example.test").await;
    let authenticator = TestPasskeyAuthenticator::new(12, "example.test");
    register_passkey(&env, &login, &authenticator, 0).await;

    let visitor = env.app.get("/login").await;
    let (_, assertion) = login_assertion(
        &env,
        Some(&visitor),
        &authenticator,
        "https://evil.example.test",
        1,
        None,
    )
    .await;
    let rejected = env
        .app
        .post("/passkeys/login")
        .with_cookies_from(&visitor)
        .json(assertion)
        .await;
    assert_eq!(
        rejected.status(),
        StatusCode::BAD_REQUEST,
        "an assertion made on another origin never verifies: {}",
        rejected.text()
    );
    assert_eq!(
        db_i64(&env, "SELECT sign_count::BIGINT FROM user_passkeys").await,
        0,
        "the rejected assertion leaves the counter alone"
    );
    assert_eq!(
        env.app
            .get("/user/sessions")
            .with_cookies_from(&rejected)
            .await
            .status(),
        StatusCode::UNAUTHORIZED,
        "no session is authenticated"
    );
}

#[tokio::test]
async fn rp_id_mismatch_is_rejected() {
    let env = TestEnv::new().await;
    let (_, login) = signed_in_user(&env, "ada@example.test").await;
    let authenticator = TestPasskeyAuthenticator::new(13, "example.test");
    register_passkey(&env, &login, &authenticator, 0).await;

    let visitor = env.app.get("/login").await;
    let (_, assertion) = login_assertion(
        &env,
        Some(&visitor),
        &authenticator,
        ORIGIN,
        1,
        Some("evil.example.test"),
    )
    .await;
    let rejected = env
        .app
        .post("/passkeys/login")
        .with_cookies_from(&visitor)
        .json(assertion)
        .await;
    assert_eq!(
        rejected.status(),
        StatusCode::BAD_REQUEST,
        "the rpIdHash must match the relying party id: {}",
        rejected.text()
    );
}

#[tokio::test]
async fn sign_count_regression_is_rejected() {
    let env = TestEnv::new().await;
    let (_, login) = signed_in_user(&env, "ada@example.test").await;
    let authenticator = TestPasskeyAuthenticator::new(14, "example.test");
    register_passkey(&env, &login, &authenticator, 0).await;

    // A forward jump is fine and is persisted.
    let visitor = env.app.get("/login").await;
    let (_, forward) = login_assertion(&env, Some(&visitor), &authenticator, ORIGIN, 5, None).await;
    let ok = env
        .app
        .post("/passkeys/login")
        .with_cookies_from(&visitor)
        .json(forward)
        .await;
    assert_eq!(ok.status(), StatusCode::OK, "{}", ok.text());
    assert_eq!(
        db_i64(&env, "SELECT sign_count::BIGINT FROM user_passkeys").await,
        5
    );

    // Repeating the counter, then going backwards, is refused.
    for regression in [5u32, 4] {
        let visitor = env.app.get("/login").await;
        let (_, assertion) =
            login_assertion(&env, Some(&visitor), &authenticator, ORIGIN, regression, None).await;
        let rejected = env
            .app
            .post("/passkeys/login")
            .with_cookies_from(&visitor)
            .json(assertion)
            .await;
        assert_eq!(
            rejected.status(),
            StatusCode::BAD_REQUEST,
            "counter {regression} after 5 is a regression: {}",
            rejected.text()
        );
        assert!(
            rejected
                .text()
                .to_lowercase()
                .contains("signature counter"),
            "the error names the counter: {}",
            rejected.text()
        );
    }
    assert_eq!(
        db_i64(&env, "SELECT sign_count::BIGINT FROM user_passkeys").await,
        5,
        "a refused counter is never stored"
    );
}

#[tokio::test]
async fn cross_user_delete_is_404_and_the_owner_delete_is_204() {
    let env = TestEnv::new().await;
    let (_, owner_login) = signed_in_user(&env, "owner@example.test").await;
    let authenticator = TestPasskeyAuthenticator::new(15, "example.test");
    let dto = register_passkey(&env, &owner_login, &authenticator, 0).await;
    let passkey_id = dto["id"].as_str().expect("passkey id").to_owned();

    let (_, intruder_login) = signed_in_user(&env, "intruder@example.test").await;
    let denied = env
        .app
        .delete(format!("/user/passkeys/{passkey_id}"))
        .with_cookies_from(&intruder_login)
        .await;
    assert_eq!(
        denied.status(),
        StatusCode::NOT_FOUND,
        "another user's passkey is invisible: {}",
        denied.text()
    );
    assert_eq!(
        db_i64(&env, "SELECT COUNT(*)::BIGINT FROM user_passkeys").await,
        1,
        "the row is preserved"
    );

    let deleted = env
        .app
        .delete(format!("/user/passkeys/{passkey_id}"))
        .with_cookies_from(&owner_login)
        .await;
    assert_eq!(deleted.status(), StatusCode::NO_CONTENT, "{}", deleted.text());
    assert_eq!(
        db_i64(&env, "SELECT COUNT(*)::BIGINT FROM user_passkeys").await,
        0
    );
    assert!(env.audit.has_action("auth.passkey_deleted"));

    // The owner still resolves; the delete did not touch the user row.
    assert!(user_by_email(&env, "owner@example.test").await.is_some());
    let _ = valid_config();
}
