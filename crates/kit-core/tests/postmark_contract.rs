//! Contract tests for [`kit_core::mail_postmark`] against a local HTTP mock.
//!
//! Every request goes to `127.0.0.1:0`; nothing here touches the network or a
//! real Postmark account. The mock is a plain `tokio::net::TcpListener` so the
//! crate needs no HTTP-server dependency.

use std::collections::BTreeMap;
use std::io;
use std::sync::{Arc, Mutex};

use kit_core::mail_postmark::{
    DEFAULT_POSTMARK_BASE_URL, DEFAULT_POSTMARK_MESSAGE_STREAM, DEFAULT_POSTMARK_TIMEOUT_SECS,
    KitMailPostmarkServiceProvider, POSTMARK_DRIVER_NAME, PostmarkConfig, PostmarkError,
    PostmarkTransport, postmark_mailer_config, sanitize_error_message,
};
use laravel::config::Env;
use laravel::mail::{Address, Email, Message, SentMessage, Transport};
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

const SERVER_TOKEN: &str = "PM-SERVER-TOKEN-SENTINEL-9f3a";

#[derive(Debug, Clone)]
struct RecordedRequest {
    method: String,
    path: String,
    headers: BTreeMap<String, String>,
    body: Vec<u8>,
}

impl RecordedRequest {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers.get(name).map(String::as_str)
    }

    fn json(&self) -> Value {
        serde_json::from_slice(&self.body).unwrap_or(Value::Null)
    }
}

type Responder = Arc<dyn Fn(&RecordedRequest) -> (u16, String) + Send + Sync>;

struct MockPostmark {
    base_url: String,
    requests: Arc<Mutex<Vec<RecordedRequest>>>,
    accept_loop: Option<tokio::task::JoinHandle<()>>,
}

impl MockPostmark {
    async fn start(
        responder: impl Fn(&RecordedRequest) -> (u16, String) + Send + Sync + 'static,
    ) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .expect("a free loopback port is available");
        let address = listener.local_addr().expect("the port is known");
        let requests: Arc<Mutex<Vec<RecordedRequest>>> = Arc::new(Mutex::new(Vec::new()));
        let log = Arc::clone(&requests);
        let responder: Responder = Arc::new(responder);
        let accept_loop = tokio::spawn(async move {
            loop {
                let Ok((stream, _)) = listener.accept().await else {
                    break;
                };
                let log = Arc::clone(&log);
                let responder = Arc::clone(&responder);
                tokio::spawn(async move {
                    let _ = serve(stream, &log, &responder).await;
                });
            }
        });

        Self {
            base_url: format!("http://{address}"),
            requests,
            accept_loop: Some(accept_loop),
        }
    }

    fn config(&self) -> PostmarkConfig {
        PostmarkConfig::new(SERVER_TOKEN).with_base_url(self.base_url.clone())
    }

    fn requests(&self) -> Vec<RecordedRequest> {
        self.requests.lock().expect("request log lock").clone()
    }

    fn last_request(&self) -> RecordedRequest {
        self.requests()
            .pop()
            .expect("at least one request was recorded")
    }
}

impl Drop for MockPostmark {
    fn drop(&mut self) {
        if let Some(handle) = self.accept_loop.take() {
            handle.abort();
        }
    }
}

fn status_text(status: u16) -> &'static str {
    match status {
        200 => "OK",
        401 => "Unauthorized",
        422 => "Unprocessable Entity",
        _ => "Internal Server Error",
    }
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

async fn serve(
    mut stream: TcpStream,
    log: &Mutex<Vec<RecordedRequest>>,
    responder: &Responder,
) -> io::Result<()> {
    let mut buffer = Vec::new();
    let mut chunk = [0_u8; 2048];
    let header_end = loop {
        let read = stream.read(&mut chunk).await?;
        if read == 0 {
            return Ok(());
        }
        buffer.extend_from_slice(&chunk[..read]);
        if let Some(position) = find(&buffer, b"\r\n\r\n") {
            break position + 4;
        }
        if buffer.len() > 64 * 1024 {
            return Ok(());
        }
    };

    let head = String::from_utf8_lossy(&buffer[..header_end]).into_owned();
    let mut lines = head.split("\r\n");
    let request_line = lines.next().unwrap_or_default();
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or_default().to_owned();
    let path = parts.next().unwrap_or_default().to_owned();
    let mut headers = BTreeMap::new();
    for line in lines {
        if line.is_empty() {
            continue;
        }
        if let Some((name, value)) = line.split_once(':') {
            headers.insert(name.trim().to_ascii_lowercase(), value.trim().to_owned());
        }
    }

    let length: usize = headers
        .get("content-length")
        .and_then(|value| value.parse().ok())
        .unwrap_or(0);
    while buffer.len() < header_end + length {
        let read = stream.read(&mut chunk).await?;
        if read == 0 {
            break;
        }
        buffer.extend_from_slice(&chunk[..read]);
    }
    let body = buffer[header_end..buffer.len().min(header_end + length)].to_vec();

    let recorded = RecordedRequest {
        method,
        path,
        headers,
        body,
    };
    let (status, response_body) = responder(&recorded);
    log.lock().expect("request log lock").push(recorded);

    let response = format!(
        "HTTP/1.1 {status} {}\r\n\
         content-type: application/json\r\n\
         content-length: {}\r\n\
         connection: close\r\n\
         \r\n\
         {response_body}",
        status_text(status),
        response_body.len()
    );
    stream.write_all(response.as_bytes()).await?;
    stream.flush().await?;
    Ok(())
}

fn ok_response(message_id: &str) -> (u16, String) {
    (
        200,
        json!({ "ErrorCode": 0, "Message": "OK", "MessageID": message_id }).to_string(),
    )
}

/// Render one message through a mail fake so the test gets a real [`Email`].
async fn rendered_email() -> Email {
    let app = application();

    app.scope(async || {
        let fake = laravel::mail::fake();
        laravel::mail::to("ada@example.test")
            .cc("grace@example.test")
            .bcc("audit@example.test")
            .send(
                Message::new()
                    .from(Address::new("auth@example.test").with_name("Kit Auth"))
                    .reply_to("support@example.test")
                    .subject("Verify your email address")
                    .text("Plain body")
                    .html("<p>Rich body</p>"),
            )
            .await
            .expect("the fake records the rendered email");
        fake.sent::<Message>()
            .first()
            .map(|sent| Email::clone(sent))
            .expect("one email was recorded")
    })
    .await
}

fn application() -> laravel::Application {
    laravel::Application::configure()
        .replace_env(Env::default())
        .create()
}

/// Send one email through `transport` inside an application scope, which
/// `laravel::http::client` requires.
async fn send(transport: &PostmarkTransport, email: &Email) -> laravel::Result<SentMessage> {
    let app = application();
    app.scope(async || transport.send(email).await).await
}

#[tokio::test]
async fn transport_posts_the_full_payload_and_returns_postmarks_message_id() {
    let mock = MockPostmark::start(|_| ok_response("b7bc2f4a-e38e-4336-af7d-e6c392c2f817")).await;
    let transport = PostmarkTransport::new(mock.config()).expect("the config is valid");
    let email = rendered_email().await;

    let sent = send(&transport, &email)
        .await
        .expect("Postmark accepted the email");

    assert_eq!(sent.id(), Some("b7bc2f4a-e38e-4336-af7d-e6c392c2f817"));

    let request = mock.last_request();
    assert_eq!(request.method, "POST");
    assert_eq!(request.path, "/email");
    assert_eq!(
        request.header("x-postmark-server-token"),
        Some(SERVER_TOKEN)
    );
    assert_eq!(request.header("accept"), Some("application/json"));

    let body = request.json();
    assert_eq!(body["From"], "Kit Auth <auth@example.test>");
    assert_eq!(body["To"], "ada@example.test");
    assert_eq!(body["Cc"], "grace@example.test");
    assert_eq!(body["Bcc"], "audit@example.test");
    assert_eq!(body["ReplyTo"], "support@example.test");
    assert_eq!(body["Subject"], "Verify your email address");
    assert_eq!(body["TextBody"], "Plain body");
    assert_eq!(body["HtmlBody"], "<p>Rich body</p>");
    assert_eq!(body["MessageStream"], DEFAULT_POSTMARK_MESSAGE_STREAM);
}

#[tokio::test]
async fn transport_omits_empty_cc_bcc_and_reply_to() {
    let mock = MockPostmark::start(|_| ok_response("plain-message")).await;
    let transport = PostmarkTransport::new(mock.config()).expect("the config is valid");

    let app = application();
    let email = app
        .scope(async || {
            let fake = laravel::mail::fake();
            laravel::mail::to("ada@example.test")
                .send(
                    Message::new()
                        .from(Address::new("auth@example.test"))
                        .subject("Bare")
                        .text("Body"),
                )
                .await
                .expect("the fake records the rendered email");
            fake.sent::<Message>()
                .first()
                .map(|sent| Email::clone(sent))
                .expect("one email was recorded")
        })
        .await;

    send(&transport, &email)
        .await
        .expect("Postmark accepted the email");

    let body = mock.last_request().json();
    assert!(body.get("Cc").is_none(), "{body}");
    assert!(body.get("Bcc").is_none(), "{body}");
    assert!(body.get("ReplyTo").is_none(), "{body}");
    assert!(body.get("HtmlBody").is_none(), "{body}");
    assert_eq!(body["MessageStream"], DEFAULT_POSTMARK_MESSAGE_STREAM);
}

#[tokio::test]
async fn application_driver_sends_through_the_postmark_mailer() {
    let mock = MockPostmark::start(|_| ok_response("app-level-message")).await;
    let config = mock.config().with_message_stream("broadcast");

    let app = laravel::Application::configure()
        .replace_env(Env::default())
        .with_config(move |application, _| {
            application
                .mail
                .add_mailer(POSTMARK_DRIVER_NAME, postmark_mailer_config(config));
            application.mail.default = POSTMARK_DRIVER_NAME.to_owned();
        })
        .with_providers(|providers| {
            providers.add(KitMailPostmarkServiceProvider);
        })
        .create();

    let sent = app
        .scope(async || {
            laravel::mail::to("ada@example.test")
                .mailer(POSTMARK_DRIVER_NAME)
                .send(
                    Message::new()
                        .from(Address::new("auth@example.test"))
                        .subject("Magic sign-in link")
                        .text("https://app.example.test/magic?token=t"),
                )
                .await
        })
        .await
        .expect("the registered driver delivers the email");

    assert_eq!(sent.id(), Some("app-level-message"));

    let request = mock.last_request();
    assert_eq!(request.path, "/email");
    assert_eq!(
        request.header("x-postmark-server-token"),
        Some(SERVER_TOKEN)
    );
    let body = request.json();
    assert_eq!(body["MessageStream"], "broadcast");
    assert_eq!(body["Subject"], "Magic sign-in link");
}

#[tokio::test]
async fn error_responses_map_to_api_errors_without_leaking_the_token() {
    let cases: [(u16, Option<i64>, String); 3] = [
        // A confused upstream may echo the token it was given.
        (
            401,
            Some(10),
            format!("{{\"ErrorCode\":10,\"Message\":\"Bad token {SERVER_TOKEN}\"}}"),
        ),
        (
            422,
            Some(300),
            "{\"ErrorCode\":300,\"Message\":\"Invalid 'From' address\"}".to_owned(),
        ),
        (500, None, format!("upstream proxy error with {SERVER_TOKEN}")),
    ];

    for (status, error_code, body) in cases {
        let mock = MockPostmark::start(move |_| (status, body.clone())).await;
        let transport = PostmarkTransport::new(mock.config()).expect("the config is valid");
        let email = rendered_email().await;

        let error = send(&transport, &email)
            .await
            .expect_err("a non-2xx reply fails the send");

        let display = error.to_string();
        let debug = format!("{error:?}");
        assert!(!display.contains(SERVER_TOKEN), "{display}");
        assert!(!debug.contains(SERVER_TOKEN), "{debug}");

        let postmark = error
            .downcast_ref::<PostmarkError>()
            .expect("the transport error keeps its PostmarkError");
        match postmark {
            PostmarkError::Api {
                status: actual,
                error_code: actual_code,
                message,
            } => {
                assert_eq!(*actual, status);
                assert_eq!(*actual_code, error_code);
                assert!(!message.contains(SERVER_TOKEN), "{message}");
            }
            other => panic!("expected an Api error, got {other:?}"),
        }
    }
}

#[tokio::test]
async fn a_success_body_without_a_message_id_is_a_decode_error() {
    for body in ["not json at all", "{}", "{\"MessageID\":\"   \"}"] {
        let mock = MockPostmark::start(move |_| (200, body.to_owned())).await;
        let transport = PostmarkTransport::new(mock.config()).expect("the config is valid");
        let email = rendered_email().await;

        let error = send(&transport, &email)
            .await
            .expect_err("a body without a MessageID fails the send");
        assert!(
            matches!(
                error.downcast_ref::<PostmarkError>(),
                Some(PostmarkError::Decode(_))
            ),
            "{error:?}"
        );
    }
}

#[tokio::test]
async fn an_unreachable_origin_fails_as_a_delivery_error() {
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("a free loopback port is available");
    let address = listener.local_addr().expect("the port is known");
    drop(listener);

    let config = PostmarkConfig::new(SERVER_TOKEN)
        .with_base_url(format!("http://{address}"))
        .with_timeout_secs(2);
    let transport = PostmarkTransport::new(config).expect("the config is valid");
    let email = rendered_email().await;

    let error = send(&transport, &email)
        .await
        .expect_err("nothing listens on the port any more");
    assert!(
        matches!(
            error.downcast_ref::<PostmarkError>(),
            Some(PostmarkError::Delivery(_))
        ),
        "{error:?}"
    );
    assert!(!format!("{error:?}").contains(SERVER_TOKEN));
}

#[test]
fn debug_output_redacts_the_server_token() {
    let config = PostmarkConfig::new(SERVER_TOKEN);
    let debug = format!("{config:?}");
    assert!(!debug.contains(SERVER_TOKEN), "{debug}");
    assert!(debug.contains(r#"server_token: "[redacted]""#), "{debug}");
    assert!(debug.contains(DEFAULT_POSTMARK_BASE_URL), "{debug}");
    assert!(debug.contains(DEFAULT_POSTMARK_MESSAGE_STREAM), "{debug}");

    let transport = PostmarkTransport::new(config.clone()).expect("the config is valid");
    let debug = format!("{transport:?}");
    assert!(!debug.contains(SERVER_TOKEN), "{debug}");
    assert!(debug.contains("[redacted]"), "{debug}");
    assert_eq!(transport.config(), &config);
}

#[test]
fn config_defaults_and_builders() {
    let config = PostmarkConfig::new("token");
    assert_eq!(config.message_stream, DEFAULT_POSTMARK_MESSAGE_STREAM);
    assert_eq!(config.base_url, DEFAULT_POSTMARK_BASE_URL);
    assert_eq!(config.timeout_secs, DEFAULT_POSTMARK_TIMEOUT_SECS);
    assert!(config.validate().is_ok());

    let custom = config
        .with_message_stream("broadcast")
        .with_base_url("https://proxy.example.test/")
        .with_timeout_secs(300);
    assert_eq!(custom.message_stream, "broadcast");
    assert_eq!(custom.base_url, "https://proxy.example.test/");
    assert_eq!(custom.timeout_secs, 300);
    assert!(custom.validate().is_ok());
}

#[test]
fn config_validation_rejects_bad_tokens_streams_origins_and_timeouts() {
    for token in ["", "   ", "tok en", "tok\ten", "tok\nen", "tok\0en"] {
        let error = PostmarkConfig::new(token)
            .validate()
            .expect_err("a blank or spaced token fails closed");
        assert!(
            error.to_string().contains("server_token"),
            "{token:?}: {error}"
        );
    }

    for stream in ["", "  ", "out bound", "out\nbound"] {
        let error = PostmarkConfig::new("token")
            .with_message_stream(stream)
            .validate()
            .expect_err("a blank or spaced stream fails closed");
        assert!(
            error.to_string().contains("message_stream"),
            "{stream:?}: {error}"
        );
    }

    for base_url in [
        "",
        "api.postmarkapp.com",
        "ftp://api.postmarkapp.com",
        "https://",
        "https:///email",
        "https://:8080",
        "https://?foo",
        "https://#frag",
        "http://user@host",
        "https://[::1",
        "https://[]",
        "https://example.test:abc",
        "http://",
        "https://api.postmarkapp.com/ path",
        "https://api.postmarkapp.com\n",
    ] {
        let error = PostmarkConfig::new("token")
            .with_base_url(base_url)
            .validate()
            .expect_err("a bad origin fails closed");
        assert!(
            error.to_string().contains("base_url"),
            "{base_url:?}: {error}"
        );
    }

    for timeout_secs in [0, 301, u64::MAX] {
        let error = PostmarkConfig::new("token")
            .with_timeout_secs(timeout_secs)
            .validate()
            .expect_err("a timeout outside 1..=300 fails closed");
        assert!(
            error.to_string().contains("timeout_secs"),
            "{timeout_secs}: {error}"
        );
    }

    for timeout_secs in [1, 10, 300] {
        assert!(
            PostmarkConfig::new("token")
                .with_timeout_secs(timeout_secs)
                .validate()
                .is_ok(),
            "{timeout_secs} is in range"
        );
    }
}

#[test]
fn config_reads_a_laravel_env_and_defaults_the_optional_keys() {
    let env: Env = [
        ("POSTMARK_TOKEN", SERVER_TOKEN),
        ("POSTMARK_MESSAGE_STREAM", "broadcast"),
        ("POSTMARK_BASE_URL", "https://proxy.example.test"),
        ("POSTMARK_TIMEOUT_SECS", "25"),
    ]
    .into_iter()
    .collect();
    let config = PostmarkConfig::from_laravel_env(&env).expect("a complete env validates");
    assert_eq!(config.server_token, SERVER_TOKEN);
    assert_eq!(config.message_stream, "broadcast");
    assert_eq!(config.base_url, "https://proxy.example.test");
    assert_eq!(config.timeout_secs, 25);

    let token_only: Env = [("POSTMARK_TOKEN", SERVER_TOKEN)].into_iter().collect();
    let config = PostmarkConfig::from_laravel_env(&token_only).expect("defaults validate");
    assert_eq!(config.message_stream, DEFAULT_POSTMARK_MESSAGE_STREAM);
    assert_eq!(config.base_url, DEFAULT_POSTMARK_BASE_URL);
    assert_eq!(config.timeout_secs, DEFAULT_POSTMARK_TIMEOUT_SECS);

    let empty = Env::default();
    assert!(
        matches!(
            PostmarkConfig::from_laravel_env(&empty),
            Err(PostmarkError::InvalidConfig(_))
        ),
        "a missing token fails closed"
    );

    let blank: Env = [("POSTMARK_TOKEN", "  ")].into_iter().collect();
    assert!(PostmarkConfig::from_laravel_env(&blank).is_err());

    let bad_url: Env = [
        ("POSTMARK_TOKEN", SERVER_TOKEN),
        ("POSTMARK_BASE_URL", "api.postmarkapp.com"),
    ]
    .into_iter()
    .collect();
    assert!(PostmarkConfig::from_laravel_env(&bad_url).is_err());

    for bad_timeout in ["0", "abc", "-5", "10s"] {
        let env: Env = [
            ("POSTMARK_TOKEN", SERVER_TOKEN),
            ("POSTMARK_TIMEOUT_SECS", bad_timeout),
        ]
        .into_iter()
        .collect();
        assert!(
            matches!(
                PostmarkConfig::from_laravel_env(&env),
                Err(PostmarkError::InvalidConfig(_))
            ),
            "timeout {bad_timeout:?} must fail closed"
        );
    }
}

#[test]
fn from_env_fails_closed_without_a_token() {
    // `std::env::set_var` is unsafe in edition 2024 and the crate forbids
    // `unsafe`, so only the missing-token path is exercised here; the parsing
    // and validation paths are covered by `from_laravel_env`.
    if std::env::var("POSTMARK_TOKEN").is_err() {
        assert!(matches!(
            PostmarkConfig::from_env(),
            Err(PostmarkError::InvalidConfig(_))
        ));
    }
}

#[test]
fn sanitize_error_message_redacts_the_token_and_caps_the_length() {
    let raw = format!("unauthorized: {SERVER_TOKEN} is not a valid token");
    let sanitized = sanitize_error_message(&raw, SERVER_TOKEN);
    assert!(!sanitized.contains(SERVER_TOKEN), "{sanitized}");
    assert!(sanitized.contains("[redacted]"), "{sanitized}");

    // An empty token must not insert a marker into the message.
    assert_eq!(sanitize_error_message("plain failure", ""), "plain failure");

    let long = "é".repeat(2000);
    let sanitized = sanitize_error_message(&long, "");
    assert_eq!(sanitized.chars().count(), 512);
    assert!(sanitized.ends_with('…'), "the cut is marked");

    let short = "x".repeat(512);
    assert_eq!(sanitize_error_message(&short, "").chars().count(), 512);
}

#[tokio::test]
async fn transport_does_not_follow_redirects_or_leak_token() {
    let secondary_hits = Arc::new(Mutex::new(0_usize));
    let secondary_hits_clone = Arc::clone(&secondary_hits);
    let secondary_listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("secondary loopback port");
    let secondary_addr = secondary_listener.local_addr().expect("secondary addr");
    let secondary_task = tokio::spawn(async move {
        if let Ok((mut stream, _)) = secondary_listener.accept().await {
            *secondary_hits_clone.lock().expect("hit counter") += 1;
            let _ = stream
                .write_all(b"HTTP/1.1 200 OK\r\ncontent-length: 2\r\nconnection: close\r\n\r\n{}")
                .await;
        }
    });

    let redirect_location = format!("http://{secondary_addr}/steal");
    let primary_listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("primary loopback port");
    let primary_addr = primary_listener.local_addr().expect("primary addr");
    let primary_task = tokio::spawn(async move {
        if let Ok((mut stream, _)) = primary_listener.accept().await {
            let mut buf = [0_u8; 4096];
            let _ = stream.read(&mut buf).await;
            let body = format!("redirected with {SERVER_TOKEN}");
            let response = format!(
                "HTTP/1.1 302 Found\r\n\
                 location: {redirect_location}\r\n\
                 content-length: {}\r\n\
                 connection: close\r\n\
                 \r\n\
                 {body}",
                body.len()
            );
            let _ = stream.write_all(response.as_bytes()).await;
            let _ = stream.flush().await;
        }
    });

    let config = PostmarkConfig::new(SERVER_TOKEN).with_base_url(format!("http://{primary_addr}"));
    let transport = PostmarkTransport::new(config).expect("valid config");
    let email = rendered_email().await;

    let error = send(&transport, &email)
        .await
        .expect_err("302 must not be followed");
    assert!(!error.to_string().contains(SERVER_TOKEN));
    assert!(!format!("{error:?}").contains(SERVER_TOKEN));
    assert!(matches!(
        error.downcast_ref::<PostmarkError>(),
        Some(PostmarkError::Api { status: 302, .. })
    ));
    assert_eq!(*secondary_hits.lock().expect("hit counter"), 0);

    primary_task.abort();
    secondary_task.abort();
}

#[tokio::test]
async fn transport_omits_text_body_for_html_only_and_joins_multiple_recipients() {
    let mock = MockPostmark::start(|_| ok_response("multi-recipient")).await;
    let transport = PostmarkTransport::new(mock.config()).expect("valid config");

    let app = application();
    let email = app
        .scope(async || {
            let fake = laravel::mail::fake();
            laravel::mail::to(vec!["ada@example.test", "grace@example.test"])
                .cc(vec!["c1@example.test", "c2@example.test"])
                .bcc(vec!["b1@example.test", "b2@example.test"])
                .send(
                    Message::new()
                        .from(Address::new("auth@example.test"))
                        .subject("HTML Only")
                        .html("<p>Hello</p>"),
                )
                .await
                .expect("fake records email");
            fake.sent::<Message>()
                .first()
                .map(|sent| Email::clone(sent))
                .expect("one email recorded")
        })
        .await;

    send(&transport, &email)
        .await
        .expect("Postmark accepted multi-recipient email");

    let body = mock.last_request().json();
    assert_eq!(body["To"], "ada@example.test, grace@example.test");
    assert_eq!(body["Cc"], "c1@example.test, c2@example.test");
    assert_eq!(body["Bcc"], "b1@example.test, b2@example.test");
    assert!(body.get("TextBody").is_none(), "{body}");
    assert_eq!(body["HtmlBody"], "<p>Hello</p>");
}

#[test]
fn the_driver_name_and_mailer_config_agree() {
    assert_eq!(POSTMARK_DRIVER_NAME, "postmark");
    let mailer = postmark_mailer_config(PostmarkConfig::new(SERVER_TOKEN));
    assert_eq!(mailer.driver(), POSTMARK_DRIVER_NAME);
}
