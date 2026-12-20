//! Shared helpers for the real PostgreSQL 17 integration suites.
#![allow(dead_code)]

use std::collections::BTreeMap;
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Duration;

use axum::extract::{Form, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use kit_auth::{
    AuthConfig, AuthMailSettings, AuthServiceProvider, AuthUser, AuthUserProvider, PasskeyConfig,
};
use kit_auth::mail::AuthMailService;
use kit_core::mail::{
    AuthMailError, AuthMailer, EmailVerificationMail, MagicLinkMail, OrgInvitationMail,
    PasswordResetMail,
};
use kit_core::{
    AuditError, AuditEvent, AuditHook, AuditRegistryExt, IsoDateTime, UserId,
};
use laravel::Application;
use laravel::auth::social::{self, Driver, Profile, Tokens};
use laravel::config::Env;
use laravel::config::database::ConnectionConfig;
use laravel::config::session::Driver as SessionDriver;
use laravel::config::social::Credentials;
use laravel::foundation::ApplicationBuilder;
use laravel::foundation::{Providers, ServiceProvider};
use laravel::http::IntoResponse;
use laravel::testing::{MakesConsoleRequests, MakesHttpRequests};
use p256::ecdsa::{SigningKey, signature::Signer};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};

/// A valid 32-byte application key for tests.
pub const APP_KEY: &str = "base64:MDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDA=";
/// Default Postgres 17 URL from the task environment.
pub const DEFAULT_DATABASE_URL: &str =
    "postgres://kit:kit_test_pw@127.0.0.1:55442/kit_auth_test";
/// Fixed local SMTP stub port.
pub const SMTP_PORT: u16 = 11026;
/// Fixed local OAuth2 mock port.
pub const OAUTH_PORT: u16 = 18012;

/// Process-wide async lock serializing `TestEnv` instances around shared
/// PostgreSQL tables.
static TEST_LOCK: LazyLock<Arc<tokio::sync::Mutex<()>>> =
    LazyLock::new(|| Arc::new(tokio::sync::Mutex::new(())));
/// Process-wide async lock serializing the fixed local SMTP stub port.
static SMTP_LOCK: LazyLock<Arc<tokio::sync::Mutex<()>>> =
    LazyLock::new(|| Arc::new(tokio::sync::Mutex::new(())));
/// Process-wide async lock serializing the fixed local OAuth2 mock port.
static OAUTH_LOCK: LazyLock<Arc<tokio::sync::Mutex<()>>> =
    LazyLock::new(|| Arc::new(tokio::sync::Mutex::new(())));

/// A valid passkey configuration for integration tests.
pub fn passkey_config() -> PasskeyConfig {
    PasskeyConfig {
        rp_id: "example.test".to_owned(),
        rp_name: "Kit Auth Test".to_owned(),
        allowed_origins: vec!["https://example.test".to_owned()],
        timeout_ms: 60_000,
        allow_insecure_localhost: false,
    }
}

/// A valid auth config (all features on, passkeys configured).
pub fn valid_config() -> AuthConfig {
    AuthConfig {
        passkey: passkey_config(),
        ..AuthConfig::default()
    }
}

/// Read the Postgres URL from the environment or use the shared test database.
///
/// When `DATABASE_URL` is unset, the default URL uses `KIT_PG_PORT` (default
/// `55442`) so tests can target another local Postgres port.
pub fn database_url() -> String {
    std::env::var("DATABASE_URL").unwrap_or_else(|_| {
        let port = std::env::var("KIT_PG_PORT").unwrap_or_else(|_| "55442".to_owned());
        format!("postgres://kit:kit_test_pw@127.0.0.1:{port}/kit_auth_test")
    })
}

/// Audit hook capturing every event in memory.
#[derive(Debug, Default)]
pub struct RecordingAuditHook {
    events: Mutex<Vec<AuditEvent>>,
}

impl RecordingAuditHook {
    pub fn events(&self) -> Vec<AuditEvent> {
        self.events.lock().expect("audit lock").clone()
    }

    pub fn actions(&self) -> Vec<String> {
        self.events().into_iter().map(|event| event.action).collect()
    }

    pub fn has_action(&self, action: &str) -> bool {
        self.actions().iter().any(|value| value == action)
    }

    pub fn clear(&self) {
        self.events.lock().expect("audit lock").clear();
    }
}

#[async_trait::async_trait]
impl AuditHook for RecordingAuditHook {
    fn name(&self) -> &'static str {
        "recording"
    }

    async fn record(&self, event: &AuditEvent) -> Result<(), AuditError> {
        self.events.lock().expect("audit lock").push(event.clone());
        Ok(())
    }
}

/// A captured transactional auth mail.
#[derive(Debug, Clone)]
pub enum CapturedMail {
    Verification(EmailVerificationMail),
    Reset(PasswordResetMail),
    Magic(MagicLinkMail),
}

/// An [`AuthMailer`] that records every message instead of sending it.
#[derive(Debug, Default)]
pub struct CapturingMailer {
    sent: Mutex<Vec<CapturedMail>>,
}

impl CapturingMailer {
    pub fn sent(&self) -> Vec<CapturedMail> {
        self.sent.lock().expect("mail lock").clone()
    }

    pub fn last_verification(&self) -> EmailVerificationMail {
        self.sent()
            .into_iter()
            .rev()
            .find_map(|mail| match mail {
                CapturedMail::Verification(value) => Some(value),
                _ => None,
            })
            .expect("a verification mail was sent")
    }

    pub fn last_reset(&self) -> PasswordResetMail {
        self.sent()
            .into_iter()
            .rev()
            .find_map(|mail| match mail {
                CapturedMail::Reset(value) => Some(value),
                _ => None,
            })
            .expect("a reset mail was sent")
    }

    pub fn last_magic(&self) -> MagicLinkMail {
        self.sent()
            .into_iter()
            .rev()
            .find_map(|mail| match mail {
                CapturedMail::Magic(value) => Some(value),
                _ => None,
            })
            .expect("a magic link mail was sent")
    }
}

#[async_trait::async_trait]
impl AuthMailer for CapturingMailer {
    async fn send_verification(&self, mail: &EmailVerificationMail) -> Result<(), AuthMailError> {
        self.sent
            .lock()
            .expect("mail lock")
            .push(CapturedMail::Verification(mail.clone()));
        Ok(())
    }

    async fn send_password_reset(&self, mail: &PasswordResetMail) -> Result<(), AuthMailError> {
        self.sent
            .lock()
            .expect("mail lock")
            .push(CapturedMail::Reset(mail.clone()));
        Ok(())
    }

    async fn send_magic_link(&self, mail: &MagicLinkMail) -> Result<(), AuthMailError> {
        self.sent
            .lock()
            .expect("mail lock")
            .push(CapturedMail::Magic(mail.clone()));
        Ok(())
    }

    async fn send_org_invitation(&self, _mail: &OrgInvitationMail) -> Result<(), AuthMailError> {
        Ok(())
    }
}

/// A booted application wired against real Postgres 17.
pub struct TestEnv {
    pub app: Application,
    pub audit: Arc<RecordingAuditHook>,
    pub mail: Arc<CapturingMailer>,
    _guard: tokio::sync::OwnedMutexGuard<()>,
}

/// Options for building a test application.
pub struct TestOptions {
    pub config: AuthConfig,
    pub mail_settings: Option<AuthMailSettings>,
    pub use_capturing_mailer: bool,
    pub mailer_override: Option<Arc<dyn AuthMailer>>,
    pub oauth_mock: bool,
    pub previous_keys: Vec<String>,
}

impl Default for TestOptions {
    fn default() -> Self {
        Self {
            config: valid_config(),
            mail_settings: Some(AuthMailSettings::log("auth@example.test")),
            use_capturing_mailer: true,
            mailer_override: None,
            oauth_mock: false,
            previous_keys: Vec::new(),
        }
    }
}

impl TestEnv {
    pub async fn new() -> Self {
        Self::with_options(TestOptions::default()).await
    }

    pub async fn with_config(config: AuthConfig) -> Self {
        Self::with_options(TestOptions {
            config,
            ..TestOptions::default()
        })
        .await
    }

    pub async fn with_options(options: TestOptions) -> Self {
        let guard = TEST_LOCK.clone().lock_owned().await;
        let audit = Arc::new(RecordingAuditHook::default());
        let mail = Arc::new(CapturingMailer::default());
        let config = options.config.clone();
        let mail_settings = options.mail_settings.clone();
        let database_url = database_url();
        let previous_keys = options.previous_keys.clone();

        let mut provider = AuthServiceProvider::new()
            .with_config(config.clone());
        if let Some(settings) = mail_settings {
            provider = provider.with_mail_settings(settings);
        }
        if let Some(mailer) = options.mailer_override {
            provider = provider.with_mailer(mailer);
        } else if options.use_capturing_mailer {
            provider = provider.with_mailer(mail.clone());
        }

        let audit_for_provider = audit.clone();
        let oauth_mock = options.oauth_mock;
        let mut builder: ApplicationBuilder = Application::configure()
            .replace_env(Env::default())
            .with_config(move |config, _env| {
                config.app.key = Some(APP_KEY.to_owned());
                config.app.previous_keys = previous_keys.clone();
                config.app.url = "http://localhost".to_owned();
                config.app.env = laravel::config::app::Environment::Testing;
                config.session.driver = SessionDriver::Database;
                config.session.table = "sessions".to_owned();
                config.session.encrypt = false;
                let name = config.database.default.clone();
                config
                    .database
                    .add_connection(name, ConnectionConfig::new(database_url.clone()));
                if oauth_mock {
                    config.social.clients.insert(
                        "mock".to_owned(),
                        Credentials {
                            client_id: "mock-client".to_owned(),
                            client_secret: "mock-secret".to_owned(),
                            redirect: None,
                        },
                    );
                }
            })
            .with_providers(move |providers: &mut Providers| {
                providers.add(provider);
            })
            .with_services(move |app| {
                app.audit().register(audit_for_provider.clone());
                if oauth_mock {
                    app.social().extend("mock", |_config| MockOAuth2Driver);
                }
            })
            .with_auth(|auth, _config| {
                auth.session::<AuthUserProvider>();
                // `kit-auth` marks `verify_email` with `#[laravel::auth::page(verify_email)]`
                // so verification links have a page to open; a host pulls in the
                // markers of a library crate by name.
                auth.discover("kit_auth");
            });
        builder = builder.with_middleware(|middleware, _config| {
            middleware.web(|web| {
                web.append(laravel::inertia::middleware(TestInertiaMiddleware));
            });
        });
        let app = builder.create();

        app.scope(async || {
            app.command("migrate").await.assert_successful();
            truncate_auth_tables().await;
        })
        .await;

        Self {
            app,
            audit,
            mail,
            _guard: guard,
        }
    }
}

/// Delete all auth rows between tests.
pub async fn truncate_auth_tables() {
    let connection = laravel::db::connection(&laravel::config().database.default.clone())
        .expect("the default database connection is configured");
    connection
        .query(
            "TRUNCATE TABLE user_recovery_codes, password_reset_tokens, magic_link_tokens, \
             user_passkeys, user_social_identities, sessions, users CASCADE",
        )
        .statement()
        .await
        .expect("auth tables truncate");
}

/// Run a raw SQL statement on the current default connection.
pub async fn exec_sql(sql: &'static str) {
    let connection = laravel::db::connection(&laravel::config().database.default.clone())
        .expect("the default database connection is configured");
    connection
        .query(sql)
        .statement()
        .await
        .expect("raw sql statement succeeds");
}

/// Fetch the current user row by email, inside the application scope.
pub async fn user_by_email(env: &TestEnv, email: &str) -> Option<AuthUser> {
    let email = email.to_owned();
    env.app
        .scope(async || kit_auth::find_user_by_email(&email).await.expect("user query"))
        .await
}

/// Fetch the current user row by id string, inside the application scope.
pub async fn user_by_id(env: &TestEnv, id: &str) -> Option<AuthUser> {
    let parsed = UserId::parse(id).expect("valid user id");
    env.app
        .scope(async || kit_auth::find_user_by_id(parsed).await.expect("user query"))
        .await
}

/// Extract the `_token` hidden input from the magic-link confirmation HTML.
pub fn extract_csrf(html: &str) -> String {
    let marker = "name=\"_token\" value=\"";
    let start = html.find(marker).expect("csrf hidden input present") + marker.len();
    let rest = &html[start..];
    let end = rest.find('"').expect("closing quote");
    rest[..end].to_owned()
}

/// Read the `value` of a query parameter from a URL string.
pub fn query_param(url: &str, key: &str) -> Option<String> {
    let query = url.split_once('?')?.1;
    url::form_urlencoded::parse(query.as_bytes())
        .find(|(name, _)| name == key)
        .map(|(_, value)| value.into_owned())
}

/// Strip the test origin from a signed URL so it can be sent to `TestRequest`.
pub fn path_from_url(url: &str) -> String {
    url.strip_prefix("http://localhost")
        .or_else(|| url.strip_prefix("https://localhost"))
        .unwrap_or(url)
        .to_owned()
}

/// Register a user through the public endpoint and return the user row.
pub async fn register_user(
    env: &TestEnv,
    name: &str,
    email: &str,
    password: &str,
) -> AuthUser {
    let response = env
        .app
        .post("/register")
        .json(json!({
            "name": name,
            "email": email,
            "password": password,
            "password_confirmation": password,
        }))
        .await;
    assert!(
        response.status().is_success() || response.status().is_redirection(),
        "register failed: {} {}",
        response.status(),
        response.text()
    );
    user_by_email(env, email).await.expect("registered user exists")
}

/// Dispatch an audit action helper.
pub fn has_audit(env: &TestEnv, action: &str) -> bool {
    env.audit.has_action(action)
}

// ---------------------------------------------------------------------------
// SMTP stub (mirrors `crates/kit-mail-smtp/tests/support/mod.rs`).
// ---------------------------------------------------------------------------

#[derive(Debug, Default)]
pub struct Transcript {
    commands: Vec<String>,
    messages: Vec<String>,
}

impl Transcript {
    pub fn commands(&self) -> &[String] {
        &self.commands
    }

    pub fn messages(&self) -> &[String] {
        &self.messages
    }

    pub fn commands_starting_with(&self, prefix: &str) -> Vec<&str> {
        let prefix = prefix.to_ascii_lowercase();
        self.commands
            .iter()
            .map(String::as_str)
            .filter(|command| command.to_ascii_lowercase().starts_with(&prefix))
            .collect()
    }

    pub fn has_command(&self, prefix: &str) -> bool {
        !self.commands_starting_with(prefix).is_empty()
    }
}

pub struct SmtpStub {
    port: u16,
    transcript: Arc<Mutex<Transcript>>,
    listener: tokio::task::JoinHandle<()>,
    _guard: Option<tokio::sync::OwnedMutexGuard<()>>,
}

impl SmtpStub {
    pub async fn start() -> Self {
        Self::start_on_with_guard(0, None).await
    }

    pub async fn start_fixed() -> Self {
        let guard = SMTP_LOCK.clone().lock_owned().await;
        Self::start_on_with_guard(SMTP_PORT, Some(guard)).await
    }

    pub async fn start_on(port: u16) -> Self {
        let guard = if port == SMTP_PORT {
            Some(SMTP_LOCK.clone().lock_owned().await)
        } else {
            None
        };
        Self::start_on_with_guard(port, guard).await
    }

    async fn start_on_with_guard(
        port: u16,
        guard: Option<tokio::sync::OwnedMutexGuard<()>>,
    ) -> Self {
        let listener = TcpListener::bind(("127.0.0.1", port))
            .await
            .expect("smtp stub binds");
        let port = listener.local_addr().expect("local addr").port();
        let transcript = Arc::new(Mutex::new(Transcript::default()));
        let shared = transcript.clone();
        let handle = tokio::spawn(async move {
            loop {
                let Ok((socket, _)) = listener.accept().await else {
                    return;
                };
                let transcript = shared.clone();
                tokio::spawn(async move {
                    let _ = serve_smtp(socket, &transcript).await;
                });
            }
        });
        Self {
            port,
            transcript,
            listener: handle,
            _guard: guard,
        }
    }

    pub const fn port(&self) -> u16 {
        self.port
    }

    pub fn transcript(&self) -> std::sync::MutexGuard<'_, Transcript> {
        self.transcript.lock().expect("transcript lock")
    }
}

impl Drop for SmtpStub {
    fn drop(&mut self) {
        self.listener.abort();
    }
}

async fn serve_smtp(
    socket: TcpStream,
    transcript: &Arc<Mutex<Transcript>>,
) -> std::io::Result<()> {
    let (read_half, mut write_half) = socket.into_split();
    let mut reader = BufReader::new(read_half);
    write_half.write_all(b"220 stub.test ESMTP ready\r\n").await?;
    write_half.flush().await?;
    let mut line = String::new();
    loop {
        line.clear();
        let read = tokio::time::timeout(Duration::from_secs(10), reader.read_line(&mut line)).await;
        match read {
            Ok(Ok(0)) | Err(_) | Ok(Err(_)) => return Ok(()),
            Ok(Ok(_)) => {}
        }
        let command = line.trim_end_matches(['\r', '\n']).to_owned();
        let upper = command.to_ascii_uppercase();
        if upper.starts_with("EHLO") {
            record(transcript, command);
            write_half
                .write_all(b"250-stub.test greets you\r\n250 HELP\r\n")
                .await?;
        } else if upper == "DATA" {
            record(transcript, command);
            write_half
                .write_all(b"354 End data with <CR><LF>.<CR><LF>\r\n")
                .await?;
            write_half.flush().await?;
            let mut body = String::new();
            loop {
                line.clear();
                let read =
                    tokio::time::timeout(Duration::from_secs(10), reader.read_line(&mut line)).await;
                match read {
                    Ok(Ok(0)) | Err(_) | Ok(Err(_)) => return Ok(()),
                    Ok(Ok(_)) => {}
                }
                if line == ".\r\n" || line == ".\n" {
                    break;
                }
                body.push_str(&line);
            }
            transcript
                .lock()
                .expect("transcript lock")
                .messages
                .push(body);
            write_half.write_all(b"250 2.0.0 Ok: queued\r\n").await?;
        } else if upper == "QUIT" {
            record(transcript, command);
            write_half.write_all(b"221 2.0.0 Bye\r\n").await?;
            write_half.flush().await?;
            return Ok(());
        } else if upper.starts_with("MAIL FROM:") || upper.starts_with("RCPT TO:") {
            record(transcript, command);
            write_half.write_all(b"250 2.1.0 Ok\r\n").await?;
        } else {
            record(transcript, command);
            write_half.write_all(b"250 2.0.0 Ok\r\n").await?;
        }
        write_half.flush().await?;
    }
}

fn record(transcript: &Arc<Mutex<Transcript>>, command: String) {
    transcript
        .lock()
        .expect("transcript lock")
        .commands
        .push(command);
}

// ---------------------------------------------------------------------------
// Mock OAuth2 server on fixed port 127.0.0.1:18012.
// ---------------------------------------------------------------------------

#[derive(Clone)]
struct OAuthState {
    expected_challenge: Arc<Mutex<Option<String>>>,
    expected_redirect_uri: Arc<Mutex<Option<String>>>,
    received_redirect_uris: Arc<Mutex<Vec<String>>>,
    profile: Arc<Mutex<Value>>,
    token_requests: Arc<Mutex<Vec<String>>>,
}

/// A configurable OAuth2/OIDC provider for end-to-end social login tests.
pub struct MockOAuth2Server {
    pub expected_challenge: Arc<Mutex<Option<String>>>,
    pub expected_redirect_uri: Arc<Mutex<Option<String>>>,
    pub received_redirect_uris: Arc<Mutex<Vec<String>>>,
    pub profile: Arc<Mutex<Value>>,
    pub token_requests: Arc<Mutex<Vec<String>>>,
    handle: tokio::task::JoinHandle<()>,
    _guard: Option<tokio::sync::OwnedMutexGuard<()>>,
}

impl MockOAuth2Server {
    pub async fn start() -> Self {
        Self::start_on(OAUTH_PORT).await
    }

    pub async fn start_on(port: u16) -> Self {
        let guard = if port == OAUTH_PORT {
            Some(OAUTH_LOCK.clone().lock_owned().await)
        } else {
            None
        };
        let expected_challenge = Arc::new(Mutex::new(None));
        let expected_redirect_uri = Arc::new(Mutex::new(None));
        let received_redirect_uris = Arc::new(Mutex::new(Vec::new()));
        let profile = Arc::new(Mutex::new(json!({
            "sub": "mock-user-1",
            "name": "Mock User",
            "preferred_username": "mock",
            "email": "mock@example.test",
            "email_verified": true,
            "picture": "https://example.test/avatar.png",
        })));
        let token_requests = Arc::new(Mutex::new(Vec::new()));
        let state = OAuthState {
            expected_challenge: expected_challenge.clone(),
            expected_redirect_uri: expected_redirect_uri.clone(),
            received_redirect_uris: received_redirect_uris.clone(),
            profile: profile.clone(),
            token_requests: token_requests.clone(),
        };
        let router = Router::new()
            .route("/token", post(oauth_token))
            .route("/userinfo", get(oauth_userinfo))
            .with_state(state);
        let listener = TcpListener::bind(("127.0.0.1", port))
            .await
            .expect("oauth mock binds");
        let handle = tokio::spawn(async move {
            let _ = axum::serve(listener, router).await;
        });
        // Wait for the fixed port to accept connections.
        for _ in 0..100 {
            if TcpStream::connect(("127.0.0.1", port)).await.is_ok() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        Self {
            expected_challenge,
            expected_redirect_uri,
            received_redirect_uris,
            profile,
            token_requests,
            handle,
            _guard: guard,
        }
    }

    pub fn expect_pkce_challenge(&self, challenge: &str) {
        *self.expected_challenge.lock().expect("challenge lock") =
            Some(challenge.to_owned());
    }

    pub fn expect_redirect_uri(&self, uri: &str) {
        *self
            .expected_redirect_uri
            .lock()
            .expect("redirect_uri lock") = Some(uri.to_owned());
    }

    pub fn received_redirect_uris(&self) -> Vec<String> {
        self.received_redirect_uris
            .lock()
            .expect("redirect_uris lock")
            .clone()
    }

    pub fn set_profile(&self, profile: Value) {
        *self.profile.lock().expect("profile lock") = profile;
    }
}

impl Drop for MockOAuth2Server {
    fn drop(&mut self) {
        self.handle.abort();
    }
}

async fn oauth_token(
    State(state): State<OAuthState>,
    Form(form): Form<BTreeMap<String, String>>,
) -> Result<Json<Value>, (StatusCode, String)> {
    let verifier = form.get("code_verifier").cloned().unwrap_or_default();
    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
    let expected = state.expected_challenge.lock().expect("challenge lock").clone();
    match expected {
        Some(expected) if expected == challenge => {}
        _ => {
            return Err((
                StatusCode::BAD_REQUEST,
                "pkce verification failed".to_owned(),
            ));
        }
    }
    let redirect_uri = form.get("redirect_uri").cloned().unwrap_or_default();
    state
        .received_redirect_uris
        .lock()
        .expect("redirect_uris lock")
        .push(redirect_uri.clone());
    if let Some(expected_uri) = state
        .expected_redirect_uri
        .lock()
        .expect("redirect_uri lock")
        .clone()
        && redirect_uri != expected_uri
    {
        return Err((
            StatusCode::BAD_REQUEST,
            format!("redirect_uri mismatch: got `{redirect_uri}`, expected `{expected_uri}`"),
        ));
    }
    let mut requests = state.token_requests.lock().expect("requests lock");
    requests.push(form.get("code").cloned().unwrap_or_default());
    Ok(Json(json!({
        "access_token": "mock-access-token",
        "refresh_token": "mock-refresh-token",
        "token_type": "Bearer",
        "expires_in": 3600,
        "scope": "openid email profile",
    })))
}

async fn oauth_userinfo(State(state): State<OAuthState>) -> Json<Value> {
    Json(state.profile.lock().expect("profile lock").clone())
}

/// A custom `laravel::auth::social::Driver` pointing at the local mock.
#[derive(Debug, Clone, Copy)]
pub struct MockOAuth2Driver;

impl Driver for MockOAuth2Driver {
    fn authorize_url(&self) -> String {
        format!("http://127.0.0.1:{OAUTH_PORT}/authorize")
    }

    fn token_url(&self) -> String {
        format!("http://127.0.0.1:{OAUTH_PORT}/token")
    }

    fn scopes(&self) -> &[&str] {
        &["openid", "email", "profile"]
    }

    async fn user(&self, tokens: &Tokens<'_>) -> Result<Profile, social::Error> {
        tokens
            .user_info(format!("http://127.0.0.1:{OAUTH_PORT}/userinfo"))
            .await
    }
}

// ---------------------------------------------------------------------------
// Real ES256 WebAuthn software authenticator.
// ---------------------------------------------------------------------------

/// A deterministic ES256 soft authenticator producing valid WebAuthn payloads.
pub struct TestPasskeyAuthenticator {
    signing_key: SigningKey,
    pub credential_id: Vec<u8>,
    pub rp_id: String,
}

impl TestPasskeyAuthenticator {
    pub fn new(secret_byte: u8, rp_id: &str) -> Self {
        let signing_key = SigningKey::from_slice(&[secret_byte; 32])
            .expect("valid P-256 scalar");
        let mut credential_id = Vec::from(&b"credential-"[..]);
        credential_id.push(secret_byte);
        credential_id.extend_from_slice(&[0x42, 0x17, 0x99, 0xaa]);
        Self {
            signing_key,
            credential_id,
            rp_id: rp_id.to_owned(),
        }
    }

    fn rp_id_hash(&self) -> [u8; 32] {
        Sha256::digest(self.rp_id.as_bytes()).into()
    }

    fn cose_public_key(&self) -> Vec<u8> {
        let point = self
            .signing_key
            .verifying_key()
            .to_sec1_point(false);
        let x = point.x().expect("x coordinate");
        let y = point.y().expect("y coordinate");
        let x = &x[..];
        let y = &y[..];
        let mut out = Vec::new();
        cbor_map_header(&mut out, 5);
        cbor_int(&mut out, 1);
        cbor_int(&mut out, 2); // kty EC2
        cbor_int(&mut out, 3);
        cbor_int(&mut out, -7); // alg ES256
        cbor_int(&mut out, -1);
        cbor_int(&mut out, 1); // crv P-256
        cbor_int(&mut out, -2);
        cbor_bytes(&mut out, x);
        cbor_int(&mut out, -3);
        cbor_bytes(&mut out, y);
        out
    }

    fn client_data_json(&self, kind: &str, challenge: &str, origin: &str) -> Vec<u8> {
        serde_json::to_vec(&json!({
            "type": kind,
            "challenge": challenge,
            "origin": origin,
            "crossOrigin": false,
        }))
        .expect("client data json")
    }

    /// Build a `RegisterPublicKeyCredential` JSON payload for the challenge.
    pub fn registration_credential(
        &self,
        challenge: &str,
        origin: &str,
        sign_count: u32,
    ) -> Value {
        let client_data = self.client_data_json("webauthn.create", challenge, origin);
        let rp_hash = self.rp_id_hash();
        let mut auth_data = Vec::new();
        auth_data.extend_from_slice(&rp_hash);
        auth_data.push(0x45); // UP | UV | AT
        auth_data.extend_from_slice(&sign_count.to_be_bytes());
        auth_data.extend_from_slice(&[0u8; 16]); // AAGUID
        auth_data.extend_from_slice(&(self.credential_id.len() as u16).to_be_bytes());
        auth_data.extend_from_slice(&self.credential_id);
        auth_data.extend_from_slice(&self.cose_public_key());

        let mut attestation = Vec::new();
        cbor_map_header(&mut attestation, 3);
        cbor_text(&mut attestation, "fmt");
        cbor_text(&mut attestation, "none");
        cbor_text(&mut attestation, "attStmt");
        cbor_map_header(&mut attestation, 0);
        cbor_text(&mut attestation, "authData");
        cbor_bytes(&mut attestation, &auth_data);

        let encoded_id = URL_SAFE_NO_PAD.encode(&self.credential_id);
        json!({
            "id": encoded_id,
            "rawId": URL_SAFE_NO_PAD.encode(&self.credential_id),
            "type": "public-key",
            "response": {
                "attestationObject": URL_SAFE_NO_PAD.encode(&attestation),
                "clientDataJSON": URL_SAFE_NO_PAD.encode(&client_data),
            }
        })
    }

    /// Build a `PublicKeyCredential` assertion JSON payload for the challenge.
    pub fn assertion_credential(
        &self,
        challenge: &str,
        origin: &str,
        sign_count: u32,
        rp_id_override: Option<&str>,
        user_handle: Option<&str>,
    ) -> Value {
        let client_data = self.client_data_json("webauthn.get", challenge, origin);
        let rp_id = rp_id_override.unwrap_or(self.rp_id.as_str());
        let rp_hash = Sha256::digest(rp_id.as_bytes());
        let mut auth_data = Vec::new();
        auth_data.extend_from_slice(&rp_hash);
        auth_data.push(0x05); // UP | UV
        auth_data.extend_from_slice(&sign_count.to_be_bytes());

        let mut signed = Vec::new();
        signed.extend_from_slice(&auth_data);
        signed.extend_from_slice(&Sha256::digest(&client_data));
        let signature: p256::ecdsa::Signature = self.signing_key.sign(&signed);
        let der = signature.to_der();

        let encoded_id = URL_SAFE_NO_PAD.encode(&self.credential_id);
        json!({
            "id": encoded_id,
            "rawId": URL_SAFE_NO_PAD.encode(&self.credential_id),
            "type": "public-key",
            "response": {
                "authenticatorData": URL_SAFE_NO_PAD.encode(&auth_data),
                "clientDataJSON": URL_SAFE_NO_PAD.encode(&client_data),
                "signature": URL_SAFE_NO_PAD.encode(der.as_bytes()),
                "userHandle": user_handle.map(|value| URL_SAFE_NO_PAD.encode(value.as_bytes())),
            }
        })
    }
}

fn cbor_len(out: &mut Vec<u8>, major: u8, len: usize) {
    if len < 24 {
        out.push((major << 5) | len as u8);
    } else if len <= 0xff {
        out.push((major << 5) | 24);
        out.push(len as u8);
    } else if len <= 0xffff {
        out.push((major << 5) | 25);
        out.extend_from_slice(&(len as u16).to_be_bytes());
    } else {
        out.push((major << 5) | 26);
        out.extend_from_slice(&(len as u32).to_be_bytes());
    }
}

fn cbor_map_header(out: &mut Vec<u8>, len: usize) {
    cbor_len(out, 5, len);
}

fn cbor_text(out: &mut Vec<u8>, value: &str) {
    cbor_len(out, 3, value.len());
    out.extend_from_slice(value.as_bytes());
}

fn cbor_bytes(out: &mut Vec<u8>, value: &[u8]) {
    cbor_len(out, 2, value.len());
    out.extend_from_slice(value);
}

fn cbor_int(out: &mut Vec<u8>, value: i64) {
    if value >= 0 {
        cbor_len(out, 0, value as usize);
    } else {
        cbor_len(out, 1, (-1 - value) as usize);
    }
}

/// Simple JSON response helper for ad-hoc test routes if needed.
pub fn json_ok(value: Value) -> laravel::http::Response {
    laravel::http::Json(value).into_response()
}

/// Fixed auth provider options marker so unused import stays meaningful.
pub fn _options_default_marker() -> Option<IsoDateTime> {
    None
}

/// Build an application with an already-built `AuthServiceProvider` (helper for
/// specialized SMTP tests).
pub fn build_with_provider(
    provider: AuthServiceProvider,
    audit: Arc<RecordingAuditHook>,
    oauth_mock: bool,
) -> Application {
    let database_url = database_url();
    Application::configure()
        .replace_env(Env::default())
        .with_config(move |config, _env| {
            config.app.key = Some(APP_KEY.to_owned());
            config.app.url = "http://localhost".to_owned();
            config.app.env = laravel::config::app::Environment::Testing;
            config.session.driver = SessionDriver::Database;
            config.session.table = "sessions".to_owned();
            config.session.encrypt = false;
            let name = config.database.default.clone();
            config
                .database
                .add_connection(name, ConnectionConfig::new(database_url.clone()));
            if oauth_mock {
                config.social.clients.insert(
                    "mock".to_owned(),
                    Credentials {
                        client_id: "mock-client".to_owned(),
                        client_secret: "mock-secret".to_owned(),
                        redirect: None,
                    },
                );
            }
        })
        .with_providers(move |providers: &mut Providers| {
            providers.add(provider);
        })
        .with_services(move |app| {
            app.audit().register(audit.clone());
            if oauth_mock {
                app.social().extend("mock", |_config| MockOAuth2Driver);
            }
        })
        .with_auth(|auth, _config| {
            auth.session::<AuthUserProvider>();
            auth.discover("kit_auth");
        })
        .with_middleware(|middleware, _config| {
            middleware.web(|web| {
                web.append(laravel::inertia::middleware(TestInertiaMiddleware));
            });
        })
        .create()
}

/// Resolve the bound auth mail service (verifies provider wiring).
pub async fn has_bound_mail_service(app: &Application) -> bool {
    // `Application::resolve` panics when the binding is missing, so reaching the
    // next line proves the provider registered the auth mail service.
    let _service = app.resolve::<AuthMailService>().await;
    true
}

/// Keep `ServiceProvider` import used for provider trait helpers.
pub fn _assert_provider_trait<T: ServiceProvider>() {}

// ---------------------------------------------------------------------------
// Direct PostgreSQL assertions.
// ---------------------------------------------------------------------------

use laravel::db::AssertSqlSafe;

/// Run a statement against the test database and wait for it to finish.
pub async fn db_exec(env: &TestEnv, sql: impl Into<String>) {
    let sql: String = sql.into();
    env.app
        .scope(async || {
            let connection = laravel::db::connection(&laravel::config().database.default.clone())
                .expect("the default database connection is configured");
            connection
                .query(AssertSqlSafe(sql))
                .statement()
                .await
                .expect("raw sql statement succeeds");
        })
        .await;
}

/// Run a statement against the test database and return the first column as `i64`.
pub async fn db_i64(env: &TestEnv, sql: impl Into<String>) -> i64 {
    let sql: String = sql.into();
    env.app
        .scope(async || {
            let connection = laravel::db::connection(&laravel::config().database.default.clone())
                .expect("the default database connection is configured");
            connection
                .query(AssertSqlSafe(sql))
                .select_one()
                .await
                .expect("raw sql select succeeds")
                .map(|row| row.try_get::<i64>(0).expect("the first column decodes as i64"))
                .unwrap_or(0)
        })
        .await
}

/// Run a statement against the test database and return the first column as text.
pub async fn db_text(env: &TestEnv, sql: impl Into<String>) -> Option<String> {
    let sql: String = sql.into();
    env.app
        .scope(async || {
            let connection = laravel::db::connection(&laravel::config().database.default.clone())
                .expect("the default database connection is configured");
            connection
                .query(AssertSqlSafe(sql))
                .select_one()
                .await
                .expect("raw sql select succeeds")
                .and_then(|row| row.try_get::<Option<String>>(0).expect("the first column decodes as text"))
        })
        .await
}

/// A minimal Inertia middleware: it renders a self-contained root document, so
/// the tests never need a Blade/Vite build.
pub struct TestInertiaMiddleware;

impl laravel::inertia::Middleware for TestInertiaMiddleware {
    fn root_view(
        &self,
        page: &laravel::inertia::RootPage<'_>,
    ) -> laravel::Result<laravel::view::Html> {
        Ok(laravel::view::Html::raw(format!(
            "<!DOCTYPE html><html><head>{}</head><body>{}</body></html>",
            page.head(),
            page.body()
        )))
    }
}
