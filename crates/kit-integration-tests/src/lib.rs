//! Shared test harness for full-stack E2E integration tests.
//!
//! Covers isolated PostgreSQL 17 database management (port `55445` by default),
//! a cookie + CSRF-aware pure-Rust HTTP client, a local SMTP stub (`11027`),
//! an Axum mock HTTP API server for Stripe + AbacatePay, HMAC webhook signing,
//! an ES256 P-256 WebAuthn soft authenticator, and generated-app server lifecycle.

#![forbid(unsafe_code)]

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command as StdCommand, Output, Stdio};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

use axum::extract::{Request as AxumRequest, State};
use axum::http::StatusCode as AxumStatusCode;
use axum::response::{IntoResponse, Response as AxumResponse};
use axum::routing::any;
use axum::{Json, Router};
use base64::Engine as _;
use base64::engine::general_purpose::{STANDARD as BASE64_STANDARD, URL_SAFE_NO_PAD};
use hmac::{Hmac, KeyInit, Mac};
use p256::ecdsa::{SigningKey, signature::Signer};
use reqwest::header::{COOKIE, HeaderMap, HeaderName, HeaderValue, SET_COOKIE};
use reqwest::{Client, Method, Response, StatusCode, redirect};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use tokio::process::{Child, Command as TokioCommand};
use tokio::sync::mpsc;

/// Isolated app HTTP port reserved for Wave 3A-v2 E2E tests.
pub const E2E_APP_PORT: u16 = 18015;
/// Isolated SMTP stub port reserved for Wave 3A-v2 E2E tests.
pub const E2E_SMTP_PORT: u16 = 11027;
/// Default isolated PostgreSQL 17 port.
pub const DEFAULT_PG_PORT: &str = "55445";

/// Base URL of the booted E2E application server.
pub const E2E_APP_BASE_URL: &str = "http://127.0.0.1:18015";

/// Test `APP_KEY` (valid 32-byte base64 key).
pub const TEST_APP_KEY: &str = "base64:MDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDA=";
/// Test Stripe API key.
pub const STRIPE_API_KEY: &str = "sk_test_kit_e2e_stripe";
/// Test Stripe webhook secret.
pub const STRIPE_WEBHOOK_SECRET: &str = "whsec_kit_e2e_stripe_secret";
/// Test AbacatePay API key.
pub const ABACATE_API_KEY: &str = "ak_test_kit_e2e_abacate";
/// Test AbacatePay webhook origin secret.
pub const ABACATE_WEBHOOK_SECRET: &str = "whsec_kit_e2e_abacate_secret";
/// Test AbacatePay webhook signing public key.
pub const ABACATE_WEBHOOK_PUBLIC_KEY: &str = "whpub_kit_e2e_abacate_public";
/// Test billing PII AES-256-GCM key (32 bytes of 0x11, base64).
pub const BILLING_PII_KEY: &str = "ERERERERERERERERERERERERERERERERERERERERERE=";
/// Test billing PII HMAC-SHA256 key (32 bytes of 0x22, base64).
pub const BILLING_PII_HASH_KEY: &str = "IiIiIiIiIiIiIiIiIiIiIiIiIiIiIiIiIiIiIiIiIiI=";

type HmacSha256 = Hmac<Sha256>;

/// Process-wide async lock serializing tests across shared ports and PG instance.
pub static E2E_LOCK: LazyLock<tokio::sync::Mutex<()>> = LazyLock::new(|| tokio::sync::Mutex::new(()));

/// Return the isolated PostgreSQL port (`KIT_PG_PORT`, default `55445`).
#[must_use]
pub fn pg_port() -> String {
    std::env::var("KIT_PG_PORT")
        .ok()
        .map(|port| port.trim().to_owned())
        .filter(|port| !port.is_empty())
        .unwrap_or_else(|| DEFAULT_PG_PORT.to_owned())
}

/// Superuser connection URL for the given database.
#[must_use]
pub fn super_db_url(db_name: &str) -> String {
    format!("postgres://postgres:postgres@127.0.0.1:{}/{db_name}", pg_port())
}

/// `migrator_admin` (`BYPASSRLS`) connection URL for the given database.
#[must_use]
pub fn admin_db_url(db_name: &str) -> String {
    format!(
        "postgres://migrator_admin:migrator_pass@127.0.0.1:{}/{db_name}",
        pg_port()
    )
}

/// `app_user` (`NOBYPASSRLS NOINHERIT`) connection URL for the given database.
#[must_use]
pub fn app_db_url(db_name: &str) -> String {
    format!("postgres://app_user:app_pass@127.0.0.1:{}/{db_name}", pg_port())
}

/// Canonical workspace root path.
#[must_use]
pub fn workspace_root() -> PathBuf {
    fs::canonicalize(Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."))
        .expect("canonicalize workspace root")
}

/// Shared cargo target directory for generated E2E apps.
#[must_use]
pub fn shared_e2e_target_dir(root: &Path) -> PathBuf {
    root.join("target/e2e-cache")
}

/// Build (if needed) and return the path to the workspace `kit-cli` binary.
///
/// The returned path honours `CARGO_TARGET_DIR` so a build that lands in a
/// shared or incremental target directory never resolves to a stale
/// `target/debug/kit-cli` left behind by an earlier run.
#[must_use]
pub fn kit_cli_bin(root: &Path) -> PathBuf {
    let status = StdCommand::new("cargo")
        .args([
            "build",
            "--manifest-path",
            root.join("Cargo.toml").to_str().expect("utf-8 path"),
            "--bin",
            "kit-cli",
        ])
        .status()
        .expect("build kit-cli");
    assert!(status.success(), "cargo build --bin kit-cli failed");
    cargo_target_dir(root).join("debug/kit-cli")
}

/// The cargo target directory, resolving a relative `CARGO_TARGET_DIR` against `root`.
fn cargo_target_dir(root: &Path) -> PathBuf {
    match std::env::var_os("CARGO_TARGET_DIR") {
        Some(dir) if !dir.is_empty() => {
            let dir = PathBuf::from(dir);
            if dir.is_absolute() { dir } else { root.join(dir) }
        }
        _ => root.join("target"),
    }
}

/// Run `kit-cli` and assert JSON success.
#[must_use]
pub fn run_kit_cli_json(kit_cli: &Path, args: &[&str]) -> Value {
    let output = StdCommand::new(kit_cli)
        .args(args)
        .output()
        .expect("execute kit-cli");
    assert!(
        output.status.success(),
        "kit-cli {:?} failed ({:?})\nstdout: {}\nstderr: {}",
        args,
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).expect("kit-cli stdout must be valid JSON")
}

/// Run a cargo command inside a generated app using the shared `target/e2e-cache`.
#[must_use]
pub fn run_app_cargo(app_dir: &Path, target_dir: &Path, args: &[&str], rustflags: Option<&str>) -> Output {
    let mut cmd = StdCommand::new("cargo");
    cmd.args(args)
        .arg("--manifest-path")
        .arg(app_dir.join("Cargo.toml"))
        .env("CARGO_TARGET_DIR", target_dir);
    if let Some(flags) = rustflags {
        cmd.env("RUSTFLAGS", flags);
    }
    cmd.output().expect("execute app cargo command")
}

/// Build a generated app binary with `RUSTFLAGS="-D warnings"` and return its path.
#[must_use]
pub fn build_generated_app(app_dir: &Path, target_dir: &Path, pkg_name: &str) -> PathBuf {
    let start = Instant::now();
    let out = run_app_cargo(app_dir, target_dir, &["build"], Some("-D warnings"));
    eprintln!(
        "[e2e] cargo build ({pkg_name}) finished in {:.2}s (status={})",
        start.elapsed().as_secs_f64(),
        out.status
    );
    assert!(
        out.status.success(),
        "cargo build failed for {pkg_name}\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    target_dir.join("debug").join(pkg_name)
}

/// Compute lowercase hex SHA-256 of bytes.
#[must_use]
pub fn sha256_hex(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

/// Current UNIX timestamp in seconds.
#[must_use]
pub fn now_sec() -> i64 {
    jiff::Timestamp::now().as_second()
}

/// Format UNIX seconds as RFC 3339 timestamp string.
#[must_use]
pub fn rfc3339(seconds: i64) -> String {
    jiff::Timestamp::from_second(seconds)
        .expect("valid unix timestamp")
        .to_string()
}

/// Compute Stripe `v1` HMAC-SHA256 webhook signature.
#[must_use]
pub fn stripe_v1(secret: &str, timestamp: i64, body: &[u8]) -> String {
    let mut mac = HmacSha256::new_from_slice(secret.as_bytes()).expect("hmac key");
    mac.update(format!("{timestamp}.").as_bytes());
    mac.update(body);
    hex::encode(mac.finalize().into_bytes())
}

/// Build Stripe `stripe-signature` header value.
#[must_use]
pub fn stripe_sig_header(secret: &str, timestamp: i64, body: &[u8]) -> String {
    format!("t={timestamp},v1={}", stripe_v1(secret, timestamp, body))
}

/// Compute AbacatePay v2 `X-Webhook-Signature` header value.
#[must_use]
pub fn abacate_signature(public_key: &str, body: &[u8]) -> String {
    let mut mac = HmacSha256::new_from_slice(public_key.as_bytes()).expect("hmac key");
    mac.update(body);
    BASE64_STANDARD.encode(mac.finalize().into_bytes())
}

/// Serialize a Stripe webhook event envelope.
#[must_use]
pub fn stripe_event(id: &str, event_type: &str, livemode: bool, created: i64, object: &Value) -> Vec<u8> {
    serde_json::to_vec(&json!({
        "id": id,
        "type": event_type,
        "created": created,
        "livemode": livemode,
        "data": { "object": object },
    }))
    .expect("stripe event json")
}

/// Serialize an AbacatePay v2 webhook event envelope.
#[must_use]
pub fn abacate_event(id: Option<&str>, event: &str, dev_mode: bool, data: &Value) -> Vec<u8> {
    let mut payload = json!({
        "event": event,
        "devMode": dev_mode,
        "data": data,
    });
    if let Some(id) = id {
        payload["id"] = Value::String(id.to_owned());
    }
    serde_json::to_vec(&payload).expect("abacate event json")
}

/// Recreate an empty database via the `postgres` maintenance database.
///
/// # Errors
///
/// Returns a `laravel::Error` if PostgreSQL cannot drop or create the database.
pub async fn recreate_database(db_name: &str) -> laravel::Result<()> {
    let maint_url = super_db_url("postgres");
    let app = laravel::Application::configure()
        .replace_env(laravel::config::Env::default())
        .with_config(move |config, _| {
            config.database.default = "maint".into();
            config
                .database
                .add_connection("maint", laravel::config::database::ConnectionConfig::new(maint_url));
        })
        .create();
    let db_name_owned = db_name.to_owned();
    app.scope(async move || -> laravel::Result<()> {
        let conn = laravel::db::connection("maint")?;
        let terminate_sql = format!(
            "SELECT pg_terminate_backend(pid) FROM pg_stat_activity \
             WHERE datname = '{db_name_owned}' AND pid <> pg_backend_pid()"
        );
        let _ = conn
            .query(laravel::db::AssertSqlSafe(terminate_sql))
            .statement()
            .await;
        conn.query(laravel::db::AssertSqlSafe(format!(
            "DROP DATABASE IF EXISTS \"{db_name_owned}\""
        )))
        .statement()
        .await?;
        conn.query(laravel::db::AssertSqlSafe(format!(
            "CREATE DATABASE \"{db_name_owned}\""
        )))
        .statement()
        .await?;
        Ok(())
    })
    .await
}

/// Bootstrap `migrator_admin` (`BYPASSRLS`) and `app_user` (`NOBYPASSRLS NOINHERIT`)
/// inside the given database.
///
/// # Errors
///
/// Returns a `laravel::Error` if role or schema setup fails.
pub async fn bootstrap_db_roles(db_name: &str) -> laravel::Result<()> {
    let url = super_db_url(db_name);
    let app = laravel::Application::configure()
        .replace_env(laravel::config::Env::default())
        .with_config(move |config, _| {
            config.database.default = "su".into();
            config
                .database
                .add_connection("su", laravel::config::database::ConnectionConfig::new(url));
        })
        .create();
    app.scope(async || -> laravel::Result<()> {
        kit_tenancy::bootstrap_postgres_roles(
            &super_db_url(db_name),
            &kit_tenancy::PostgresRoleConfig::default(),
            true,
        )
        .await?;
        let su = laravel::db::connection("su")?;
        su.query("REVOKE migrator_admin FROM app_user")
            .statement()
            .await?;
        Ok(())
    })
    .await
}

/// Handle to a spawned generated app HTTP server process.
#[derive(Debug)]
pub struct ServerGuard {
    child: Child,
    pub base_url: String,
}

impl ServerGuard {
    /// Spawn a generated app binary with the provided environment and wait for `/up` 200.
    pub async fn spawn(
        binary: &Path,
        app_dir: &Path,
        port: u16,
        envs: &[(&str, &str)],
    ) -> Self {
        let mut cmd = TokioCommand::new(binary);
        cmd.arg("serve")
            .arg("--host")
            .arg("127.0.0.1")
            .arg("--port")
            .arg(port.to_string())
            .current_dir(app_dir)
            .env("APP_BASE_PATH", app_dir)
            .env("APP_ENV", "testing")
            .env("APP_DEBUG", "true")
            .env("APP_KEY", TEST_APP_KEY)
            .env("APP_URL", format!("http://127.0.0.1:{port}"))
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .kill_on_drop(true);
        for (k, v) in envs {
            cmd.env(k, v);
        }
        let mut child = cmd.spawn().expect("spawn generated app server");
        let base_url = format!("http://127.0.0.1:{port}");
        let client = Client::builder()
            .timeout(Duration::from_secs(2))
            .build()
            .expect("health client");
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            if let Some(status) = child.try_wait().expect("poll child status") {
                panic!("generated app server exited early with status {status}");
            }
            if let Ok(resp) = client.get(format!("{base_url}/up")).send().await
                && resp.status() == StatusCode::OK
            {
                return Self { child, base_url };
            }
            if Instant::now() >= deadline {
                let _ = child.start_kill();
                panic!("timed out waiting for {base_url}/up");
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }

    /// Gracefully kill and reap the server process.
    pub async fn stop(mut self) {
        let _ = self.child.start_kill();
        let _ = self.child.wait().await;
    }
}

/// Pure-Rust HTTP test client with a per-client cookie jar and automatic
/// `X-XSRF-TOKEN` forwarding from the `XSRF-TOKEN` cookie.
#[derive(Debug, Clone)]
pub struct HttpClient {
    client: Client,
    pub base_url: String,
    cookies: Arc<Mutex<BTreeMap<String, String>>>,
}

impl HttpClient {
    #[must_use]
    pub fn new(base_url: impl Into<String>) -> Self {
        let client = Client::builder()
            .redirect(redirect::Policy::none())
            .timeout(Duration::from_secs(15))
            .build()
            .expect("build reqwest client");
        Self {
            client,
            base_url: base_url.into(),
            cookies: Arc::new(Mutex::new(BTreeMap::new())),
        }
    }

    fn absorb_cookies(&self, headers: &HeaderMap) {
        let mut jar = self.cookies.lock().expect("cookie jar");
        for raw in headers.get_all(SET_COOKIE) {
            if let Ok(s) = raw.to_str()
                && let Some((pair, attrs)) = s.split_once(';').or(Some((s, "")))
                && let Some((name, val)) = pair.split_once('=')
            {
                let name = name.trim();
                let val = val.trim();
                let max_age_zero = attrs
                    .to_ascii_lowercase()
                    .split(';')
                    .any(|a| a.trim() == "max-age=0");
                if val.is_empty() || max_age_zero {
                    jar.remove(name);
                } else {
                    jar.insert(name.to_owned(), val.to_owned());
                }
            }
        }
    }

    fn apply_headers(&self, mut req: reqwest::RequestBuilder, send_csrf: bool) -> reqwest::RequestBuilder {
        let jar = self.cookies.lock().expect("cookie jar");
        if !jar.is_empty() {
            let cookie_header = jar
                .iter()
                .map(|(k, v)| format!("{k}={v}"))
                .collect::<Vec<_>>()
                .join("; ");
            req = req.header(COOKIE, cookie_header);
        }
        if send_csrf && let Some(xsrf) = jar.get("XSRF-TOKEN") {
            let decoded = url::form_urlencoded::parse(format!("v={xsrf}").as_bytes())
                .find(|(k, _)| k == "v")
                .map(|(_, v)| v.into_owned())
                .unwrap_or_else(|| xsrf.clone());
            req = req.header("x-xsrf-token", decoded);
        }
        req
    }

    /// Fetch a fresh `XSRF-TOKEN` cookie if not already present.
    pub async fn ensure_csrf(&self) {
        let has = self.cookies.lock().expect("cookie jar").contains_key("XSRF-TOKEN");
        if !has {
            let _ = self.get("/login").await;
        }
    }

    pub async fn request(
        &self,
        method: Method,
        path: &str,
        extra_headers: &[(&str, &str)],
        json_body: Option<Value>,
        send_csrf: bool,
    ) -> Response {
        let url = format!("{}{path}", self.base_url);
        let mut req = self.client.request(method, url);
        req = req.header("accept", "application/json");
        for (k, v) in extra_headers {
            req = req.header(*k, *v);
        }
        if let Some(body) = json_body {
            req = req.json(&body);
        }
        req = self.apply_headers(req, send_csrf);
        let resp = req.send().await.expect("http request");
        self.absorb_cookies(resp.headers());
        resp
    }

    pub async fn get(&self, path: &str) -> Response {
        self.request(Method::GET, path, &[], None, false).await
    }

    pub async fn get_html(&self, path: &str) -> Response {
        let url = format!("{}{path}", self.base_url);
        let req = self.apply_headers(
            self.client.get(url).header("accept", "text/html"),
            false,
        );
        let resp = req.send().await.expect("http get html");
        self.absorb_cookies(resp.headers());
        resp
    }

    pub async fn post_json(&self, path: &str, body: Value) -> Response {
        self.ensure_csrf().await;
        self.request(Method::POST, path, &[], Some(body), true).await
    }

    pub async fn post_json_with_headers(
        &self,
        path: &str,
        headers: &[(&str, &str)],
        body: Value,
    ) -> Response {
        self.ensure_csrf().await;
        self.request(Method::POST, path, headers, Some(body), true)
            .await
    }

    pub async fn post_empty(&self, path: &str) -> Response {
        self.ensure_csrf().await;
        self.request(Method::POST, path, &[], None, true).await
    }

    pub async fn put_json(&self, path: &str, body: Value) -> Response {
        self.ensure_csrf().await;
        self.request(Method::PUT, path, &[], Some(body), true).await
    }

    pub async fn delete(&self, path: &str) -> Response {
        self.ensure_csrf().await;
        self.request(Method::DELETE, path, &[], None, true).await
    }

    /// POST raw bytes without cookies or CSRF token (for webhooks).
    pub async fn post_raw(&self, path: &str, headers: &[(&str, &str)], body: Vec<u8>) -> Response {
        let url = format!("{}{path}", self.base_url);
        let mut req = self
            .client
            .post(url)
            .header("content-type", "application/json");
        for (k, v) in headers {
            req = req.header(
                HeaderName::from_bytes(k.as_bytes()).expect("header name"),
                HeaderValue::from_str(v).expect("header value"),
            );
        }
        req.body(body).send().await.expect("http post raw")
    }

    pub async fn post_form(&self, path: &str, form: &[(&str, &str)]) -> Response {
        let url = format!("{}{path}", self.base_url);
        let mut ser = url::form_urlencoded::Serializer::new(String::new());
        for (k, v) in form {
            ser.append_pair(k, v);
        }
        let body = ser.finish();
        let mut req = self
            .client
            .post(url)
            .header("accept", "application/json")
            .header("content-type", "application/x-www-form-urlencoded")
            .body(body);
        req = self.apply_headers(req, false);
        let resp = req.send().await.expect("http post form");
        self.absorb_cookies(resp.headers());
        resp
    }
}

/// Extract `_token` hidden input value from HTML form.
#[must_use]
pub fn extract_csrf_input(html: &str) -> Option<String> {
    let marker = "name=\"_token\" value=\"";
    let start = html.find(marker)? + marker.len();
    let rest = &html[start..];
    let end = rest.find('"')?;
    Some(rest[..end].to_owned())
}

/// Decode MIME quoted-printable encoding (common in lettre SMTP payloads).
#[must_use]
pub fn decode_quoted_printable(input: &str) -> String {
    let joined = input.replace("=\r\n", "").replace("=\n", "");
    let bytes = joined.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'='
            && i + 2 < bytes.len()
            && let (Some(h), Some(l)) = (
                (bytes[i + 1] as char).to_digit(16),
                (bytes[i + 2] as char).to_digit(16),
            )
        {
            out.push(((h << 4) | l) as u8);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Captured SMTP commands and raw email bodies.
#[derive(Debug, Default, Clone)]
pub struct SmtpTranscript {
    pub commands: Vec<String>,
    pub messages: Vec<String>,
}

/// Local plaintext SMTP stub bound on `127.0.0.1:E2E_SMTP_PORT`.
#[derive(Debug)]
pub struct SmtpStub {
    transcript: Arc<Mutex<SmtpTranscript>>,
    handle: tokio::task::JoinHandle<()>,
}

impl SmtpStub {
    pub async fn start(port: u16) -> Self {
        let listener = TcpListener::bind(("127.0.0.1", port))
            .await
            .expect("bind smtp stub");
        let transcript = Arc::new(Mutex::new(SmtpTranscript::default()));
        let t = transcript.clone();
        let handle = tokio::spawn(async move {
            loop {
                let Ok((stream, _)) = listener.accept().await else {
                    break;
                };
                let t = t.clone();
                tokio::spawn(async move {
                    let _ = handle_smtp_conn(stream, t).await;
                });
            }
        });
        Self { transcript, handle }
    }

    #[must_use]
    pub fn messages(&self) -> Vec<String> {
        self.transcript
            .lock()
            .expect("smtp transcript")
            .messages
            .clone()
    }

    pub fn clear(&self) {
        let mut t = self.transcript.lock().expect("smtp transcript");
        t.commands.clear();
        t.messages.clear();
    }

    /// Wait until at least `count` messages have arrived.
    pub async fn wait_for_messages(&self, count: usize) -> Vec<String> {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            let msgs = self.messages();
            if msgs.len() >= count {
                return msgs;
            }
            if Instant::now() >= deadline {
                panic!("timed out waiting for {count} SMTP messages, got {}", msgs.len());
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }
}

impl Drop for SmtpStub {
    fn drop(&mut self) {
        self.handle.abort();
    }
}

async fn handle_smtp_conn(
    stream: TcpStream,
    transcript: Arc<Mutex<SmtpTranscript>>,
) -> std::io::Result<()> {
    let (read_half, mut write_half) = stream.into_split();
    let mut reader = BufReader::new(read_half);
    write_half
        .write_all(b"220 e2e-stub.test ESMTP ready\r\n")
        .await?;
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
            transcript.lock().expect("smtp").commands.push(command);
            write_half
                .write_all(b"250-e2e-stub.test greets you\r\n250 HELP\r\n")
                .await?;
        } else if upper == "DATA" {
            transcript.lock().expect("smtp").commands.push(command);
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
            transcript.lock().expect("smtp").messages.push(body);
            write_half.write_all(b"250 2.0.0 Ok: queued\r\n").await?;
        } else if upper == "QUIT" {
            transcript.lock().expect("smtp").commands.push(command);
            write_half.write_all(b"221 2.0.0 Bye\r\n").await?;
            write_half.flush().await?;
            return Ok(());
        } else if upper.starts_with("MAIL FROM:") || upper.starts_with("RCPT TO:") {
            transcript.lock().expect("smtp").commands.push(command);
            write_half.write_all(b"250 2.1.0 Ok\r\n").await?;
        } else {
            transcript.lock().expect("smtp").commands.push(command);
            write_half.write_all(b"250 2.0.0 Ok\r\n").await?;
        }
        write_half.flush().await?;
    }
}

/// Recorded mock billing provider HTTP request.
#[derive(Clone, Debug)]
pub struct MockRequest {
    pub method: String,
    pub path: String,
    pub body: String,
}

#[derive(Clone, Debug)]
struct MockState {
    routes: Arc<Mutex<HashMap<String, Value>>>,
    requests: Arc<Mutex<Vec<MockRequest>>>,
}

fn route_key(method: &str, path: &str) -> String {
    format!("{} {}", method.to_ascii_uppercase(), path)
}

async fn mock_handler(State(state): State<MockState>, request: AxumRequest) -> AxumResponse {
    let (parts, body) = request.into_parts();
    let method = parts.method.as_str().to_ascii_uppercase();
    let path = parts
        .uri
        .path_and_query()
        .map_or_else(|| parts.uri.path().to_owned(), |pq| pq.as_str().to_owned());
    let body_bytes = axum::body::to_bytes(body, usize::MAX)
        .await
        .unwrap_or_default();
    let body_text = String::from_utf8_lossy(&body_bytes).into_owned();
    state
        .requests
        .lock()
        .expect("mock requests")
        .push(MockRequest {
            method: method.clone(),
            path: path.clone(),
            body: body_text,
        });
    let key = route_key(&method, &path);
    let reply = state.routes.lock().expect("mock routes").get(&key).cloned();
    match reply {
        Some(value) => (AxumStatusCode::OK, Json(value)).into_response(),
        None => (
            AxumStatusCode::NOT_FOUND,
            Json(json!({ "error": { "message": format!("unmocked route {key}") } })),
        )
            .into_response(),
    }
}

/// Axum mock API server for Stripe or AbacatePay on an ephemeral localhost port.
#[derive(Debug)]
pub struct MockApi {
    pub base_url: String,
    state: MockState,
    shutdown: Option<mpsc::Sender<()>>,
    task: Option<tokio::task::JoinHandle<()>>,
}

impl MockApi {
    pub async fn start() -> Self {
        let listener = TcpListener::bind(("127.0.0.1", 0))
            .await
            .expect("bind mock listener");
        let addr = listener.local_addr().expect("mock local addr");
        let state = MockState {
            routes: Arc::new(Mutex::new(HashMap::new())),
            requests: Arc::new(Mutex::new(Vec::new())),
        };
        let app = Router::new()
            .fallback(any(mock_handler))
            .with_state(state.clone());
        let (tx, mut rx) = mpsc::channel::<()>(1);
        let task = tokio::spawn(async move {
            let _ = axum::serve(listener, app)
                .with_graceful_shutdown(async move {
                    let _ = rx.recv().await;
                })
                .await;
        });
        Self {
            base_url: format!("http://{addr}"),
            state,
            shutdown: Some(tx),
            task: Some(task),
        }
    }

    pub fn set(&self, method: &str, path: &str, body: Value) {
        self.state
            .routes
            .lock()
            .expect("mock routes")
            .insert(route_key(method, path), body);
    }

    #[must_use]
    pub fn requests(&self) -> Vec<MockRequest> {
        self.state.requests.lock().expect("mock requests").clone()
    }

    pub async fn stop(mut self) {
        if let Some(tx) = self.shutdown.take() {
            let _ = tx.send(()).await;
        }
        if let Some(task) = self.task.take() {
            let _ = task.await;
        }
    }
}

/// Deterministic P-256 ES256 WebAuthn software authenticator.
#[derive(Debug)]
pub struct TestPasskeyAuthenticator {
    signing_key: SigningKey,
    pub credential_id: Vec<u8>,
    pub rp_id: String,
}

impl TestPasskeyAuthenticator {
    #[must_use]
    pub fn new(secret_byte: u8, rp_id: &str) -> Self {
        let signing_key = SigningKey::from_slice(&[secret_byte; 32]).expect("valid P-256 scalar");
        let mut credential_id = Vec::from(&b"e2e-cred-"[..]);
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
        let point = self.signing_key.verifying_key().to_sec1_point(false);
        let x = &point.x().expect("x coord")[..];
        let y = &point.y().expect("y coord")[..];
        let mut out = Vec::new();
        cbor_map_header(&mut out, 5);
        cbor_int(&mut out, 1);
        cbor_int(&mut out, 2);
        cbor_int(&mut out, 3);
        cbor_int(&mut out, -7);
        cbor_int(&mut out, -1);
        cbor_int(&mut out, 1);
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

    #[must_use]
    pub fn registration_credential(&self, challenge: &str, origin: &str, sign_count: u32) -> Value {
        let client_data = self.client_data_json("webauthn.create", challenge, origin);
        let mut auth_data = Vec::new();
        auth_data.extend_from_slice(&self.rp_id_hash());
        auth_data.push(0x45); // UP | UV | AT
        auth_data.extend_from_slice(&sign_count.to_be_bytes());
        auth_data.extend_from_slice(&[0u8; 16]);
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

    #[must_use]
    pub fn assertion_credential(
        &self,
        challenge: &str,
        origin: &str,
        sign_count: u32,
        user_handle: Option<&str>,
    ) -> Value {
        let client_data = self.client_data_json("webauthn.get", challenge, origin);
        let mut auth_data = Vec::new();
        auth_data.extend_from_slice(&self.rp_id_hash());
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
                "userHandle": user_handle.map(|v| URL_SAFE_NO_PAD.encode(v.as_bytes())),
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
