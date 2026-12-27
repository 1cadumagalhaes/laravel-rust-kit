//! Local contract tests against an Axum mock of the Polar API.
//!
//! Every outbound request goes to `127.0.0.1:0`; no test touches the network
//! or a real Polar account.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::Router;
use axum::body::Bytes;
use axum::extract::State;
use axum::http::{HeaderMap, Method, StatusCode, Uri};
use axum::response::IntoResponse;
use axum::routing::any;
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use hmac::{Hmac, KeyInit, Mac};
use http::HeaderValue;
use kit_billing_polar::{
    DEFAULT_LIVE_API_BASE_URL, DEFAULT_SANDBOX_API_BASE_URL, DEFAULT_TIMEOUT,
    DEFAULT_WEBHOOK_TOLERANCE_SECS, MAX_SAFE_MINOR_UNITS, PolarBillingProvider, PolarConfig,
    WEBHOOK_ID_HEADER, WEBHOOK_SIGNATURE_HEADER, WEBHOOK_TIMESTAMP_HEADER,
    verify_polar_webhook_at,
};
use kit_core::billing::{
    BillingEnvironment, BillingError, BillingInterval, BillingProvider, BillingProviderId,
    BillingWebhookEvent, CancelSubscriptionRequest, CreateCheckoutRequest, CurrencyCode, Money,
    PayerMetadata, PaymentKind, PaymentMethodKind, PaymentStatus, PortalRequest, RefundRequest,
    SubscriptionStatus, TaxIdPolicy, WebhookError, compute_payload_sha256,
    compute_webhook_dedup_key,
};
use kit_core::i18n::IsoDateTime;
use kit_core::tenancy::AccountId;
use serde_json::{Value, json};
use sha2::Sha256;
use tokio::net::TcpListener;

const API_TOKEN: &str = "polar_oat_kit_secret_token";
const WEBHOOK_SECRET: &str = "whsec_a2l0LXBvbGFyLXdlYmhvb2stc2VjcmV0";
const ACCOUNT_UUID: &str = "0190a1b2-c3d4-7e5f-8a9b-0c1d2e3f4a5b";
const PAYLOAD_TIMESTAMP: &str = "2026-12-19T12:00:00Z";
const WEBHOOK_TS: i64 = 1_700_000_000;

type HmacSha256 = Hmac<Sha256>;

#[derive(Clone)]
struct RecordedRequest {
    method: String,
    path: String,
    headers: HeaderMap,
    body: Vec<u8>,
}

impl RecordedRequest {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers.get(name).and_then(|value| value.to_str().ok())
    }

    fn json(&self) -> Value {
        serde_json::from_slice(&self.body).unwrap_or(Value::Null)
    }
}

type Responder = Arc<dyn Fn(&RecordedRequest) -> (u16, String) + Send + Sync>;

#[derive(Clone)]
struct MockState {
    requests: Arc<Mutex<Vec<RecordedRequest>>>,
    responder: Responder,
}

async fn handle(
    State(state): State<MockState>,
    method: Method,
    uri: Uri,
    headers: HeaderMap,
    body: Bytes,
) -> impl IntoResponse {
    let recorded = RecordedRequest {
        method: method.to_string(),
        path: uri.path().to_owned(),
        headers,
        body: body.to_vec(),
    };
    state
        .requests
        .lock()
        .expect("request log lock")
        .push(recorded.clone());
    let (status, body) = (state.responder)(&recorded);
    (
        StatusCode::from_u16(status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR),
        [(http::header::CONTENT_TYPE, "application/json")],
        body,
    )
}

struct MockPolar {
    base_url: String,
    requests: Arc<Mutex<Vec<RecordedRequest>>>,
    server: Option<tokio::task::JoinHandle<()>>,
}

impl MockPolar {
    async fn start(
        responder: impl Fn(&RecordedRequest) -> (u16, String) + Send + Sync + 'static,
    ) -> Self {
        let requests = Arc::new(Mutex::new(Vec::new()));
        let state = MockState {
            requests: Arc::clone(&requests),
            responder: Arc::new(responder),
        };
        let app = Router::new()
            .route("/{*path}", any(handle))
            .with_state(state);
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind mock listener");
        let addr = listener.local_addr().expect("mock listener addr");
        let server = tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });
        Self {
            base_url: format!("http://{addr}"),
            requests,
            server: Some(server),
        }
    }

    fn requests(&self) -> Vec<RecordedRequest> {
        self.requests.lock().expect("request log lock").clone()
    }

    fn last_request(&self) -> RecordedRequest {
        self.requests()
            .pop()
            .expect("expected at least one recorded request")
    }
}

impl Drop for MockPolar {
    fn drop(&mut self) {
        if let Some(server) = self.server.take() {
            server.abort();
        }
    }
}

fn account_id() -> AccountId {
    AccountId::parse(ACCOUNT_UUID).expect("valid account uuid")
}

fn test_config(base_url: &str) -> PolarConfig {
    PolarConfig::new(API_TOKEN, WEBHOOK_SECRET, BillingEnvironment::Sandbox)
        .with_api_base_url(base_url)
}

fn provider(base_url: &str) -> PolarBillingProvider {
    PolarBillingProvider::new(test_config(base_url)).expect("valid Polar config")
}

fn assert_common_headers(request: &RecordedRequest) {
    let expected_auth = format!("Bearer {API_TOKEN}");
    assert_eq!(
        request.header("authorization"),
        Some(expected_auth.as_str()),
        "Authorization header"
    );
    assert_eq!(
        request.header("accept"),
        Some("application/json"),
        "Accept header"
    );
}

fn checkout_request(
    payment_method: PaymentMethodKind,
    interval: BillingInterval,
    amount: Money,
) -> CreateCheckoutRequest {
    CreateCheckoutRequest {
        account_id: account_id(),
        plan_key: "pro".to_owned(),
        provider_price_id: "price_pro_monthly".to_owned(),
        interval,
        amount,
        payment_method,
        success_url: "https://app.example.test/billing/success".to_owned(),
        cancel_url: "https://app.example.test/billing/cancel".to_owned(),
        payer: None,
        trial_days: None,
        correlation_id: None,
        metadata: BTreeMap::from([("campaign".to_owned(), "spring".to_owned())]),
    }
}

fn checkout_json(id: &str, amount: i64, currency: &str, status: &str) -> Value {
    json!({
        "id": id,
        "status": status,
        "client_secret": null,
        "url": format!("https://polar.test/checkout/{id}"),
        "amount": amount,
        "currency": currency,
        "expires_at": "2026-12-19T13:00:00Z",
        "created_at": "2026-12-19T12:00:00Z",
        "modified_at": "2026-12-19T12:00:00Z",
        "metadata": {
            "account_id": ACCOUNT_UUID,
            "plan_key": "pro"
        }
    })
}

fn order_json(id: &str, status: &str) -> Value {
    json!({
        "id": id,
        "status": status,
        "total_amount": 10_000,
        "refunded_amount": 1_500,
        "currency": "brl",
        "billing_reason": "purchase",
        "customer_id": "cust_123",
        "customer": {
            "id": "cust_123",
            "external_id": ACCOUNT_UUID
        },
        "subscription_id": null,
        "metadata": {
            "account_id": ACCOUNT_UUID,
            "plan_key": "pro"
        },
        "created_at": "2026-12-19T11:00:00Z",
        "modified_at": "2026-12-19T12:00:00Z"
    })
}

fn subscription_json(id: &str, status: &str) -> Value {
    json!({
        "id": id,
        "status": status,
        "amount": 9_900,
        "currency": "brl",
        "recurring_interval": "month",
        "recurring_interval_count": 1,
        "current_period_start": "2026-12-01T00:00:00Z",
        "current_period_end": "2027-01-01T00:00:00Z",
        "trial_end": null,
        "cancel_at_period_end": false,
        "canceled_at": null,
        "customer_id": "cust_123",
        "customer": {
            "id": "cust_123",
            "external_id": ACCOUNT_UUID
        },
        "product_price_id": "price_pro_monthly",
        "metadata": {
            "account_id": ACCOUNT_UUID,
            "plan_key": "pro"
        },
        "created_at": "2026-12-01T00:00:00Z",
        "modified_at": "2026-12-19T12:00:00Z"
    })
}

fn refund_json(id: &str, status: &str, amount: i64, order_id: &str) -> Value {
    json!({
        "id": id,
        "status": status,
        "amount": amount,
        "currency": "brl",
        "order_id": order_id,
        "created_at": "2026-12-19T12:30:00Z",
        "modified_at": "2026-12-19T12:31:00Z"
    })
}

fn standard_webhook_key() -> Vec<u8> {
    STANDARD
        .decode(WEBHOOK_SECRET.strip_prefix("whsec_").expect("whsec_ prefix"))
        .expect("valid base64 test webhook secret")
}

fn signature_header(key: &[u8], webhook_id: &str, timestamp: i64, body: &[u8]) -> String {
    let mut mac = HmacSha256::new_from_slice(key).expect("hmac key");
    mac.update(format!("{webhook_id}.{timestamp}.").as_bytes());
    mac.update(body);
    format!("v1,{}", STANDARD.encode(mac.finalize().into_bytes()))
}

fn webhook_headers(key: &[u8], webhook_id: &str, timestamp: i64, body: &[u8]) -> HeaderMap {
    let mut headers = HeaderMap::new();
    headers.insert(
        WEBHOOK_ID_HEADER,
        HeaderValue::from_str(webhook_id).expect("valid webhook id"),
    );
    headers.insert(
        WEBHOOK_TIMESTAMP_HEADER,
        HeaderValue::from_str(&timestamp.to_string()).expect("valid timestamp"),
    );
    headers.insert(
        WEBHOOK_SIGNATURE_HEADER,
        HeaderValue::from_str(&signature_header(key, webhook_id, timestamp, body))
            .expect("valid signature"),
    );
    headers
}

fn webhook_payload(event_type: &str, data: Value) -> Vec<u8> {
    let payload = json!({
        "type": event_type,
        "timestamp": PAYLOAD_TIMESTAMP,
        "data": data
    });
    drop(data);
    payload.to_string().into_bytes()
}

fn verify_at(
    headers: &HeaderMap,
    body: &[u8],
    secret: &str,
    environment: BillingEnvironment,
    tolerance: i64,
    now: i64,
) -> Result<BillingWebhookEvent, WebhookError> {
    verify_polar_webhook_at(headers, body, secret, environment, tolerance, now, false)
}

// ---------------------------------------------------------------------------
// Config, capabilities, Debug
// ---------------------------------------------------------------------------

#[test]
fn config_validation_and_debug_redaction() {
    assert_eq!(DEFAULT_LIVE_API_BASE_URL, "https://api.polar.sh");
    assert_eq!(DEFAULT_SANDBOX_API_BASE_URL, "https://sandbox-api.polar.sh");
    assert_eq!(DEFAULT_WEBHOOK_TOLERANCE_SECS, 300);
    assert_eq!(DEFAULT_TIMEOUT, Duration::from_secs(30));

    let sandbox = PolarConfig::new(API_TOKEN, WEBHOOK_SECRET, BillingEnvironment::Sandbox);
    assert_eq!(sandbox.api_base_url, DEFAULT_SANDBOX_API_BASE_URL);
    assert_eq!(sandbox.webhook_tolerance_secs, 300);
    assert_eq!(sandbox.timeout, Duration::from_secs(30));
    assert!(!sandbox.allow_legacy_utf8_webhook_secret);

    let live = PolarConfig::new(API_TOKEN, WEBHOOK_SECRET, BillingEnvironment::Live);
    assert_eq!(live.api_base_url, DEFAULT_LIVE_API_BASE_URL);

    let debug = format!("{sandbox:?}");
    assert!(debug.contains("[redacted]"), "{debug}");
    assert!(!debug.contains(API_TOKEN), "access token leaked: {debug}");
    assert!(
        !debug.contains(WEBHOOK_SECRET),
        "webhook secret leaked: {debug}"
    );
    assert!(
        debug.contains("api_base_url: \"https://sandbox-api.polar.sh\""),
        "{debug}"
    );
    assert!(
        debug.contains("allow_legacy_utf8_webhook_secret: false"),
        "{debug}"
    );

    let empty = PolarConfig::default();
    let debug = format!("{empty:?}");
    assert!(debug.contains("access_token: \"\""), "{debug}");
    assert!(debug.contains("webhook_secret: \"\""), "{debug}");
    assert!(!debug.contains("[redacted]"), "{debug}");

    let custom = PolarConfig::new(API_TOKEN, WEBHOOK_SECRET, BillingEnvironment::Sandbox)
        .with_api_base_url("http://127.0.0.1:1234")
        .with_webhook_tolerance_secs(120)
        .with_timeout(Duration::from_secs(7))
        .with_legacy_utf8_webhook_secret();
    assert_eq!(custom.api_base_url, "http://127.0.0.1:1234");
    assert_eq!(custom.webhook_tolerance_secs, 120);
    assert_eq!(custom.timeout, Duration::from_secs(7));
    assert!(custom.allow_legacy_utf8_webhook_secret);
    assert!(custom.validate().is_ok());

    // Empty webhook secret is allowed for outbound-only adapters.
    assert!(
        PolarConfig::new(API_TOKEN, "", BillingEnvironment::Sandbox)
            .validate()
            .is_ok()
    );

    // Blank access token.
    assert!(
        PolarConfig::new("", WEBHOOK_SECRET, BillingEnvironment::Sandbox)
            .validate()
            .is_err()
    );
    assert!(
        PolarConfig::new("   ", WEBHOOK_SECRET, BillingEnvironment::Sandbox)
            .validate()
            .is_err()
    );
    // Header injection in access token.
    for bad_token in ["tok\r\nX-Injected: 1", "tok\nrest", "tok\0null"] {
        assert!(
            PolarConfig::new(bad_token, WEBHOOK_SECRET, BillingEnvironment::Sandbox)
                .validate()
                .is_err(),
            "token `{bad_token}` must be rejected"
        );
    }
    // Invalid base URLs.
    assert!(
        PolarConfig::new(API_TOKEN, WEBHOOK_SECRET, BillingEnvironment::Sandbox)
            .with_api_base_url("  ")
            .validate()
            .is_err()
    );
    for bad_url in [
        "ftp://example.com",
        "not a url",
        "https://",
        "mailto:user@example.com",
    ] {
        assert!(
            PolarConfig::new(API_TOKEN, WEBHOOK_SECRET, BillingEnvironment::Sandbox)
                .with_api_base_url(bad_url)
                .validate()
                .is_err(),
            "base url `{bad_url}` must be rejected"
        );
        assert!(
            PolarBillingProvider::new(
                PolarConfig::new(API_TOKEN, WEBHOOK_SECRET, BillingEnvironment::Sandbox)
                    .with_api_base_url(bad_url)
            )
            .is_err(),
            "provider must reject base url `{bad_url}`"
        );
    }
    // Zero timeout.
    assert!(
        PolarConfig::new(API_TOKEN, WEBHOOK_SECRET, BillingEnvironment::Sandbox)
            .with_timeout(Duration::ZERO)
            .validate()
            .is_err()
    );
    assert!(
        PolarBillingProvider::new(PolarConfig::new(
            "",
            WEBHOOK_SECRET,
            BillingEnvironment::Sandbox
        ))
        .is_err()
    );

    let provider = PolarBillingProvider::new(sandbox).expect("valid config");
    let debug = format!("{provider:?}");
    assert!(debug.contains("[redacted]"), "{debug}");
    assert!(!debug.contains(API_TOKEN), "access token leaked: {debug}");
    assert!(
        !debug.contains(WEBHOOK_SECRET),
        "webhook secret leaked: {debug}"
    );
    assert_eq!(provider.id(), BillingProviderId::Polar);
    assert_eq!(provider.environment(), BillingEnvironment::Sandbox);
    assert_eq!(provider.config().api_base_url, DEFAULT_SANDBOX_API_BASE_URL);
}

#[test]
fn capabilities_declare_explicit_merchant_of_record_contract() {
    let provider = PolarBillingProvider::new(test_config("http://127.0.0.1:1")).expect("valid");
    let capabilities = provider.capabilities();
    assert!(capabilities.one_time_checkout);
    assert!(capabilities.hosted_checkout);
    assert!(capabilities.embedded_or_qr_checkout);
    assert!(capabilities.recurring_card);
    assert!(!capabilities.pix_one_time);
    assert!(!capabilities.pix_automatico);
    assert!(!capabilities.pix_manual_rebilling);
    assert!(capabilities.free_trials);
    assert!(capabilities.coupons);
    assert!(capabilities.seat_quantity_pricing);
    assert!(capabilities.metered_usage_billing);
    assert!(capabilities.prepaid_credits);
    assert!(capabilities.customer_portal);
    assert!(capabilities.partial_refunds);
    assert!(capabilities.refunds_subscription_charges);
    assert!(capabilities.cancel_at_period_end);
    assert!(capabilities.mid_cycle_plan_change);
    assert!(capabilities.is_merchant_of_record);
    assert_eq!(capabilities.pix_tax_id_policy, TaxIdPolicy::Prohibited);
    assert!(capabilities.webhook_has_timestamp);
}

// ---------------------------------------------------------------------------
// Checkout & portal
// ---------------------------------------------------------------------------

#[tokio::test]
async fn checkout_card_one_time_posts_expected_json_and_headers() {
    let mock = MockPolar::start(|_| {
        (
            200,
            checkout_json("chk_one_time", 9_900, "brl", "open").to_string(),
        )
    })
    .await;
    let provider = provider(&mock.base_url);
    let mut request = checkout_request(
        PaymentMethodKind::Card,
        BillingInterval::OneTime,
        Money::new(9_900, CurrencyCode::BRL),
    );
    request.correlation_id = Some("corr-123".to_owned());
    request.payer = Some(PayerMetadata {
        email: "payer@example.test".to_owned(),
        name: Some("Ada Lovelace".to_owned()),
        country: Some(kit_core::billing::CountryCode::BR),
        ..PayerMetadata::default()
    });

    let session = provider
        .create_checkout(request)
        .await
        .expect("checkout succeeds");

    let recorded = mock.last_request();
    assert_eq!(recorded.method, "POST");
    assert_eq!(recorded.path, "/v1/checkouts/");
    assert_eq!(recorded.header("idempotency-key"), Some("corr-123"));
    assert_eq!(
        recorded.header("content-type"),
        Some("application/json"),
        "Content-Type header"
    );
    assert_common_headers(&recorded);

    let body = recorded.json();
    assert_eq!(body["products"], json!(["price_pro_monthly"]));
    assert_eq!(
        body["success_url"],
        "https://app.example.test/billing/success"
    );
    assert_eq!(body["return_url"], "https://app.example.test/billing/cancel");
    assert_eq!(body["external_customer_id"], ACCOUNT_UUID);
    assert_eq!(body["customer_email"], "payer@example.test");
    assert_eq!(body["customer_name"], "Ada Lovelace");
    assert_eq!(body["customer_billing_address"], json!({"country": "BR"}));
    assert_eq!(body["metadata"]["account_id"], ACCOUNT_UUID);
    assert_eq!(body["metadata"]["plan_key"], "pro");
    assert_eq!(body["metadata"]["campaign"], "spring");
    assert_eq!(body["metadata"]["correlation_id"], "corr-123");
    assert!(body.get("amount").is_none());
    assert!(body.get("trial_interval").is_none());
    assert!(body.get("trial_interval_count").is_none());

    assert_eq!(session.provider, BillingProviderId::Polar);
    assert_eq!(session.environment, BillingEnvironment::Sandbox);
    assert_eq!(session.external_id, "chk_one_time");
    assert_eq!(session.url, "https://polar.test/checkout/chk_one_time");
    assert_eq!(session.amount, Money::new(9_900, CurrencyCode::BRL));
    assert_eq!(session.client_secret, None);
    assert_eq!(session.qr_code, None);
    assert_eq!(session.raw_status.as_deref(), Some("open"));
    assert_eq!(
        session
            .expires_at
            .expect("expires_at")
            .as_timestamp()
            .as_second(),
        IsoDateTime::parse_rfc3339("2026-12-19T13:00:00Z")
            .expect("timestamp")
            .as_timestamp()
            .as_second()
    );
}

#[tokio::test]
async fn checkout_rejects_zero_amount_before_any_http_request() {
    let mock = MockPolar::start(|_| panic!("Polar must not be called")).await;
    let provider = provider(&mock.base_url);
    let request = checkout_request(
        PaymentMethodKind::Card,
        BillingInterval::OneTime,
        Money::new(0, CurrencyCode::USD),
    );

    let err = provider
        .create_checkout(request)
        .await
        .expect_err("zero checkout amount must be rejected");
    assert!(
        matches!(err, BillingError::InvalidRequest(ref msg) if msg == "checkout amount must be greater than zero"),
        "unexpected error: {err:?}"
    );
    assert!(mock.requests().is_empty());
}

#[tokio::test]
async fn checkout_pwyw_includes_amount_in_request_body() {
    let mock = MockPolar::start(|_| {
        (
            200,
            checkout_json("chk_pwyw", 3_500, "usd", "open").to_string(),
        )
    })
    .await;
    let provider = provider(&mock.base_url);
    let mut request = checkout_request(
        PaymentMethodKind::Card,
        BillingInterval::OneTime,
        Money::new(3_500, CurrencyCode::USD),
    );
    request
        .metadata
        .insert("pricing_mode".to_owned(), "pay_what_you_want".to_owned());

    let session = provider
        .create_checkout(request)
        .await
        .expect("PWYW checkout succeeds");

    let recorded = mock.last_request();
    assert_eq!(recorded.method, "POST");
    assert_eq!(recorded.path, "/v1/checkouts/");
    let body = recorded.json();
    assert_eq!(body["amount"], 3_500);
    assert_eq!(body["metadata"]["pricing_mode"], "pay_what_you_want");
    assert_eq!(session.amount, Money::new(3_500, CurrencyCode::USD));
}

#[tokio::test]
async fn checkout_subscription_sets_positive_trial_and_omits_absent_idempotency_key() {
    let mock = MockPolar::start(|_| {
        (
            200,
            checkout_json("chk_sub", 9_900, "brl", "open").to_string(),
        )
    })
    .await;
    let provider_sub = provider(&mock.base_url);
    let mut request = checkout_request(
        PaymentMethodKind::Card,
        BillingInterval::Monthly,
        Money::new(9_900, CurrencyCode::BRL),
    );
    request.trial_days = Some(14);
    request.payer = None;

    provider_sub
        .create_checkout(request)
        .await
        .expect("subscription checkout succeeds");
    let recorded = mock.last_request();
    assert_eq!(recorded.path, "/v1/checkouts/");
    assert!(recorded.header("idempotency-key").is_none());
    let body = recorded.json();
    assert_eq!(body["trial_interval"], "day");
    assert_eq!(body["trial_interval_count"], 14);
    assert!(body["metadata"].get("correlation_id").is_none());
    assert!(body.get("customer_email").is_none());
    assert!(body.get("customer_name").is_none());
    assert!(body.get("customer_billing_address").is_none());

    // A zero-day trial and a one-time interval never send trial fields.
    let mock = MockPolar::start(|_| {
        (
            200,
            checkout_json("chk_no_trial", 9_900, "brl", "open").to_string(),
        )
    })
    .await;
    let provider_no_trial = provider(&mock.base_url);
    let mut request = checkout_request(
        PaymentMethodKind::Card,
        BillingInterval::Monthly,
        Money::new(9_900, CurrencyCode::BRL),
    );
    request.trial_days = Some(0);
    provider_no_trial
        .create_checkout(request)
        .await
        .expect("checkout succeeds");
    let body = mock.last_request().json();
    assert!(body.get("trial_interval").is_none());
    assert!(body.get("trial_interval_count").is_none());

    let mock = MockPolar::start(|_| {
        (
            200,
            checkout_json("chk_one_time_trial", 9_900, "brl", "open").to_string(),
        )
    })
    .await;
    let provider_one_time_trial = provider(&mock.base_url);
    let mut request = checkout_request(
        PaymentMethodKind::Card,
        BillingInterval::OneTime,
        Money::new(9_900, CurrencyCode::BRL),
    );
    request.trial_days = Some(7);
    provider_one_time_trial
        .create_checkout(request)
        .await
        .expect("one-time checkout succeeds");
    let body = mock.last_request().json();
    assert!(body.get("trial_interval").is_none());
}

#[tokio::test]
async fn checkout_rejects_unsupported_methods_and_invalid_inputs_before_http() {
    let mock = MockPolar::start(|_| (500, "{}".to_owned())).await;
    let provider = provider(&mock.base_url);
    for method in [
        PaymentMethodKind::PixManual,
        PaymentMethodKind::PixAutomatico,
        PaymentMethodKind::Boleto,
        PaymentMethodKind::Other,
    ] {
        let request = checkout_request(
            method,
            BillingInterval::OneTime,
            Money::new(1_000, CurrencyCode::BRL),
        );
        let error = provider
            .create_checkout(request)
            .await
            .expect_err("unsupported method rejected");
        assert!(
            matches!(error, BillingError::UnsupportedCapability(_)),
            "unexpected: {error:?}"
        );
    }
    for amount in [
        Money::new(-1, CurrencyCode::BRL),
        Money::new(MAX_SAFE_MINOR_UNITS + 1, CurrencyCode::BRL),
    ] {
        let request = checkout_request(PaymentMethodKind::Card, BillingInterval::OneTime, amount);
        let error = provider
            .create_checkout(request)
            .await
            .expect_err("out-of-range amount rejected");
        assert!(
            matches!(error, BillingError::InvalidRequest(_)),
            "unexpected: {error:?}"
        );
    }
    let mut blank_price = checkout_request(
        PaymentMethodKind::Card,
        BillingInterval::Monthly,
        Money::new(1_000, CurrencyCode::BRL),
    );
    blank_price.provider_price_id = "   ".to_owned();
    let error = provider
        .create_checkout(blank_price)
        .await
        .expect_err("blank price id rejected");
    assert!(
        matches!(error, BillingError::InvalidRequest(_)),
        "unexpected: {error:?}"
    );
    assert!(
        mock.requests().is_empty(),
        "no HTTP request may be sent for rejected inputs"
    );
}

#[tokio::test]
async fn portal_session_posts_customer_and_return_url() {
    let mock = MockPolar::start(|_| {
        (
            200,
            json!({
                "id": "sess_123",
                "customer_portal_url": "https://polar.test/customer-portal/sess_123",
                "expires_at": "2026-12-19T13:00:00Z",
                "return_url": "https://app.example.test/billing"
            })
            .to_string(),
        )
    })
    .await;
    let provider = provider(&mock.base_url);
    let session = provider
        .create_portal_session(PortalRequest {
            account_id: account_id(),
            provider_customer_id: "cust_123".to_owned(),
            return_url: "https://app.example.test/billing".to_owned(),
        })
        .await
        .expect("portal session succeeds");

    let recorded = mock.last_request();
    assert_eq!(recorded.method, "POST");
    assert_eq!(recorded.path, "/v1/customer-sessions/");
    assert_common_headers(&recorded);
    let body = recorded.json();
    assert_eq!(body["customer_id"], "cust_123");
    assert_eq!(body["return_url"], "https://app.example.test/billing");
    assert_eq!(
        session.url,
        "https://polar.test/customer-portal/sess_123"
    );
    assert_eq!(
        session
            .expires_at
            .expect("expires_at")
            .as_timestamp()
            .as_second(),
        IsoDateTime::parse_rfc3339("2026-12-19T13:00:00Z")
            .expect("timestamp")
            .as_timestamp()
            .as_second()
    );

    let error = provider
        .create_portal_session(PortalRequest {
            account_id: account_id(),
            provider_customer_id: "  ".to_owned(),
            return_url: "https://app.example.test/billing".to_owned(),
        })
        .await
        .expect_err("blank customer id rejected");
    assert!(matches!(error, BillingError::InvalidRequest(_)));
}

// ---------------------------------------------------------------------------
// Subscriptions
// ---------------------------------------------------------------------------

#[tokio::test]
async fn cancel_subscription_patches_at_period_end_or_deletes_immediately() {
    let mock = MockPolar::start(|request| {
        let mut subscription = subscription_json("sub_123", "active");
        if request.method == "PATCH" {
            subscription["cancel_at_period_end"] = json!(true);
        } else {
            subscription["status"] = json!("canceled");
            subscription["canceled_at"] = json!("2026-12-19T12:00:00Z");
        }
        (200, subscription.to_string())
    })
    .await;
    let provider = provider(&mock.base_url);

    let scheduled = provider
        .cancel_subscription(CancelSubscriptionRequest {
            account_id: account_id(),
            provider_subscription_id: "sub_123".to_owned(),
            at_period_end: true,
        })
        .await
        .expect("cancel at period end succeeds");
    let recorded = mock.last_request();
    assert_eq!(recorded.method, "PATCH");
    assert_eq!(recorded.path, "/v1/subscriptions/sub_123");
    assert_eq!(
        recorded.header("content-type"),
        Some("application/json"),
        "Content-Type header"
    );
    assert_common_headers(&recorded);
    assert_eq!(recorded.json(), json!({"cancel_at_period_end": true}));
    assert_eq!(scheduled.provider_subscription_id, "sub_123");
    assert_eq!(scheduled.status, SubscriptionStatus::Active);
    assert!(scheduled.cancel_at_period_end);

    let immediate = provider
        .cancel_subscription(CancelSubscriptionRequest {
            account_id: account_id(),
            provider_subscription_id: "sub_123".to_owned(),
            at_period_end: false,
        })
        .await
        .expect("immediate cancel succeeds");
    let recorded = mock.last_request();
    assert_eq!(recorded.method, "DELETE");
    assert_eq!(recorded.path, "/v1/subscriptions/sub_123");
    assert!(recorded.body.is_empty());
    assert_common_headers(&recorded);
    assert_eq!(immediate.status, SubscriptionStatus::Canceled);
    assert!(immediate.canceled_at.is_some());
}

#[tokio::test]
async fn provider_ids_are_path_encoded_and_unsafe_segments_rejected() {
    let mock = MockPolar::start(|_| {
        (
            200,
            subscription_json("sub/with space", "active").to_string(),
        )
    })
    .await;
    let provider = provider(&mock.base_url);
    provider
        .cancel_subscription(CancelSubscriptionRequest {
            account_id: account_id(),
            provider_subscription_id: "sub/with space".to_owned(),
            at_period_end: false,
        })
        .await
        .expect("encoded id succeeds");
    let recorded = mock.last_request();
    assert_eq!(recorded.path, "/v1/subscriptions/sub%2Fwith%20space");

    let before = mock.requests().len();
    for bad_id in ["", "   ", ".", ".."] {
        let cancel = provider
            .cancel_subscription(CancelSubscriptionRequest {
                account_id: account_id(),
                provider_subscription_id: bad_id.to_owned(),
                at_period_end: false,
            })
            .await
            .expect_err("unsafe id rejected");
        assert!(
            matches!(cancel, BillingError::InvalidRequest(_)),
            "unexpected: {cancel:?}"
        );
        let reconcile = provider
            .reconcile_subscription(bad_id)
            .await
            .expect_err("unsafe id rejected");
        assert!(
            matches!(reconcile, BillingError::InvalidRequest(_)),
            "unexpected: {reconcile:?}"
        );
        let reconcile_payment = provider
            .reconcile_payment(bad_id)
            .await
            .expect_err("unsafe id rejected");
        assert!(
            matches!(reconcile_payment, BillingError::InvalidRequest(_)),
            "unexpected: {reconcile_payment:?}"
        );
    }
    assert_eq!(
        mock.requests().len(),
        before,
        "unsafe identifiers must not trigger HTTP"
    );
}

#[tokio::test]
async fn reconcile_subscription_maps_all_statuses_and_fields() {
    let statuses = [
        ("incomplete", SubscriptionStatus::Incomplete),
        ("incomplete_expired", SubscriptionStatus::Expired),
        ("trialing", SubscriptionStatus::Trialing),
        ("active", SubscriptionStatus::Active),
        ("past_due", SubscriptionStatus::PastDue),
        ("unpaid", SubscriptionStatus::PastDue),
        ("canceled", SubscriptionStatus::Canceled),
        ("revoked", SubscriptionStatus::Canceled),
    ];
    let mock = MockPolar::start(move |request| {
        let id = request
            .path
            .rsplit('/')
            .next()
            .unwrap_or("sub_x")
            .to_owned();
        for (name, _) in statuses {
            if id == format!("sub_{name}") {
                let mut subscription = subscription_json(&id, name);
                subscription["cancel_at_period_end"] = json!(true);
                subscription["canceled_at"] = json!("2026-12-19T12:00:00Z");
                subscription["trial_end"] = json!("2026-12-25T00:00:00Z");
                return (200, subscription.to_string());
            }
        }
        if id == "sub_unknown" {
            return (200, subscription_json(&id, "weird").to_string());
        }
        if id == "sub_quarterly" {
            let mut subscription = subscription_json(&id, "active");
            subscription["recurring_interval_count"] = json!(3);
            return (200, subscription.to_string());
        }
        if id == "sub_semiannual" {
            let mut subscription = subscription_json(&id, "active");
            subscription["recurring_interval_count"] = json!(6);
            return (200, subscription.to_string());
        }
        if id == "sub_annual" {
            let mut subscription = subscription_json(&id, "active");
            subscription["recurring_interval"] = json!("year");
            return (200, subscription.to_string());
        }
        if id == "sub_weekly_day" {
            let mut subscription = subscription_json(&id, "active");
            subscription["recurring_interval"] = json!("day");
            return (200, subscription.to_string());
        }
        if id == "sub_weekly_week" {
            let mut subscription = subscription_json(&id, "active");
            subscription["recurring_interval"] = json!("week");
            return (200, subscription.to_string());
        }
        if id == "sub_bad_interval" {
            let mut subscription = subscription_json(&id, "active");
            subscription["recurring_interval"] = json!("quarter");
            return (200, subscription.to_string());
        }
        if id == "sub_bad_count" {
            let mut subscription = subscription_json(&id, "active");
            subscription["recurring_interval_count"] = json!(2);
            return (200, subscription.to_string());
        }
        if id == "sub_bad_currency" {
            let mut subscription = subscription_json(&id, "active");
            subscription["currency"] = json!("usdt");
            return (200, subscription.to_string());
        }
        if id == "sub_negative_amount" {
            let mut subscription = subscription_json(&id, "active");
            subscription["amount"] = json!(-1);
            return (200, subscription.to_string());
        }
        if id == "sub_huge_amount" {
            let mut subscription = subscription_json(&id, "active");
            subscription["amount"] = json!(MAX_SAFE_MINOR_UNITS + 1);
            return (200, subscription.to_string());
        }
        if id == "sub_external_only" {
            let mut subscription = subscription_json(&id, "active");
            subscription["metadata"] = json!({});
            return (200, subscription.to_string());
        }
        (404, json!({"detail": "not found"}).to_string())
    })
    .await;
    let provider = provider(&mock.base_url);

    for (name, expected) in statuses {
        let subscription = provider
            .reconcile_subscription(&format!("sub_{name}"))
            .await
            .expect("subscription reconciles");
        assert_eq!(subscription.status, expected, "status `{name}`");
        assert_eq!(subscription.provider, BillingProviderId::Polar);
        assert_eq!(subscription.environment, BillingEnvironment::Sandbox);
        assert_eq!(
            subscription.provider_subscription_id,
            format!("sub_{name}")
        );
        assert_eq!(
            subscription.provider_customer_id.as_deref(),
            Some("cust_123")
        );
        assert_eq!(subscription.account_id, Some(account_id()));
        assert_eq!(subscription.plan_key.as_deref(), Some("pro"));
        assert_eq!(
            subscription.provider_price_id.as_deref(),
            Some("price_pro_monthly")
        );
        assert_eq!(subscription.payment_method_kind, PaymentMethodKind::Card);
        assert_eq!(subscription.amount, Money::new(9_900, CurrencyCode::BRL));
        assert_eq!(subscription.interval, BillingInterval::Monthly);
        assert!(subscription.trial_ends_at.is_some());
        assert!(subscription.current_period_start.is_some());
        assert!(subscription.current_period_end.is_some());
        assert!(subscription.cancel_at_period_end);
        assert!(subscription.canceled_at.is_some());
        assert!(subscription.provider_updated_at.is_some());
        assert_eq!(subscription.raw_status.as_deref(), Some(name));
    }

    let quarterly = provider
        .reconcile_subscription("sub_quarterly")
        .await
        .expect("quarterly");
    assert_eq!(quarterly.interval, BillingInterval::Quarterly);
    let semiannual = provider
        .reconcile_subscription("sub_semiannual")
        .await
        .expect("semiannual");
    assert_eq!(semiannual.interval, BillingInterval::Semiannually);
    let annual = provider
        .reconcile_subscription("sub_annual")
        .await
        .expect("annual");
    assert_eq!(annual.interval, BillingInterval::Annually);
    let weekly_day_err = provider
        .reconcile_subscription("sub_weekly_day")
        .await
        .expect_err("1-day interval must fail closed instead of mapping to Weekly");
    assert!(
        matches!(weekly_day_err, BillingError::Provider { status: Some(200), .. }),
        "{weekly_day_err:?}"
    );
    let weekly_week = provider
        .reconcile_subscription("sub_weekly_week")
        .await
        .expect("weekly week");
    assert_eq!(weekly_week.interval, BillingInterval::Weekly);

    for (id, label) in [
        ("sub_unknown", "unknown status"),
        ("sub_bad_interval", "unknown interval"),
        ("sub_bad_count", "unsupported count"),
        ("sub_bad_currency", "invalid currency"),
        ("sub_negative_amount", "negative amount"),
        ("sub_huge_amount", "out-of-range amount"),
    ] {
        let error = provider
            .reconcile_subscription(id)
            .await
            .expect_err(label);
        assert!(
            matches!(error, BillingError::Provider { .. }),
            "{label} must fail closed: {error:?}"
        );
    }

    let external_only = provider
        .reconcile_subscription("sub_external_only")
        .await
        .expect("account id from customer.external_id");
    assert_eq!(external_only.account_id, Some(account_id()));
    assert_eq!(
        mock.last_request().path,
        "/v1/subscriptions/sub_external_only"
    );
    assert_common_headers(&mock.last_request());
}

// ---------------------------------------------------------------------------
// Payment reconciliation & checkout fallback
// ---------------------------------------------------------------------------

#[tokio::test]
async fn reconcile_payment_orders_checkout_fallback_and_status_mappings() {
    let order_statuses = [
        ("draft", PaymentStatus::Pending),
        ("pending", PaymentStatus::Pending),
        ("paid", PaymentStatus::Succeeded),
        ("refunded", PaymentStatus::Refunded),
        ("partially_refunded", PaymentStatus::PartiallyRefunded),
        ("void", PaymentStatus::Failed),
    ];
    let checkout_statuses = [
        ("open", PaymentStatus::Pending),
        ("confirmed", PaymentStatus::Processing),
        ("succeeded", PaymentStatus::Succeeded),
        ("failed", PaymentStatus::Failed),
        ("expired", PaymentStatus::Expired),
    ];
    let mock = MockPolar::start(move |request| {
        let id = request.path.rsplit('/').next().unwrap_or("").to_owned();
        if request.path.starts_with("/v1/orders/") {
            for (name, _) in order_statuses {
                if id == format!("order_{name}") {
                    let mut order = order_json(&id, name);
                    if name == "paid" {
                        order["subscription_id"] = json!("sub_cycle");
                        order["billing_reason"] = json!("subscription_cycle");
                    }
                    return (200, order.to_string());
                }
            }
            if id == "order_sub_reason" {
                let mut order = order_json(&id, "paid");
                order["billing_reason"] = json!("subscription_create");
                return (200, order.to_string());
            }
            if id == "order_bad_reason" {
                let mut order = order_json(&id, "paid");
                order["billing_reason"] = json!("manual_invoice");
                return (200, order.to_string());
            }
            if id == "order_bad_status" {
                return (200, order_json(&id, "weird").to_string());
            }
            if id == "order_bad_currency" {
                let mut order = order_json(&id, "paid");
                order["currency"] = json!("br");
                return (200, order.to_string());
            }
            if id == "order_negative_refunded" {
                let mut order = order_json(&id, "paid");
                order["refunded_amount"] = json!(-1);
                return (200, order.to_string());
            }
            if id == "order_huge_total" {
                let mut order = order_json(&id, "paid");
                order["total_amount"] = json!(MAX_SAFE_MINOR_UNITS + 1);
                return (200, order.to_string());
            }
            if id == "order_external_only" {
                let mut order = order_json(&id, "paid");
                order["metadata"] = json!({});
                return (200, order.to_string());
            }
            if id == "order_amount_field" {
                let mut order = order_json(&id, "paid");
                order.as_object_mut()
                    .expect("object")
                    .remove("total_amount");
                order["amount"] = json!(4_200);
                return (200, order.to_string());
            }
            return (
                404,
                json!({"error": "ResourceNotFound", "detail": "order not found"}).to_string(),
            );
        }
        if request.path.starts_with("/v1/checkouts/") {
            for (name, _) in checkout_statuses {
                if id == format!("chk_{name}") {
                    return (200, checkout_json(&id, 7_500, "usd", name).to_string());
                }
            }
            if id == "chk_bad_status" {
                return (200, checkout_json(&id, 7_500, "usd", "canceled").to_string());
            }
            if id == "chk_bad_currency" {
                let mut checkout = checkout_json(&id, 7_500, "usd", "succeeded");
                checkout["currency"] = json!("");
                return (200, checkout.to_string());
            }
            if id == "chk_missing_currency" {
                let mut checkout = checkout_json(&id, 7_500, "usd", "succeeded");
                checkout.as_object_mut().expect("object").remove("currency");
                return (200, checkout.to_string());
            }
            if id == "chk_huge_amount" {
                let mut checkout = checkout_json(&id, 7_500, "usd", "succeeded");
                checkout["amount"] = json!(MAX_SAFE_MINOR_UNITS + 1);
                return (200, checkout.to_string());
            }
            if id == "chk_subscription" {
                let mut checkout = checkout_json(&id, 7_500, "usd", "succeeded");
                checkout["subscription_id"] = json!("sub_from_checkout");
                return (200, checkout.to_string());
            }
            return (
                404,
                json!({"error": "ResourceNotFound", "detail": "checkout not found"}).to_string(),
            );
        }
        (500, json!({"detail": "unexpected path"}).to_string())
    })
    .await;
    let provider = provider(&mock.base_url);

    for (name, expected) in order_statuses {
        let payment = provider
            .reconcile_payment(&format!("order_{name}"))
            .await
            .expect("order reconciles");
        assert_eq!(payment.status, expected, "order status `{name}`");
        assert_eq!(payment.provider, BillingProviderId::Polar);
        assert_eq!(payment.environment, BillingEnvironment::Sandbox);
        assert_eq!(payment.provider_payment_id, format!("order_{name}"));
        assert_eq!(payment.provider_customer_id.as_deref(), Some("cust_123"));
        assert_eq!(payment.account_id, Some(account_id()));
        assert_eq!(payment.amount, Money::new(10_000, CurrencyCode::BRL));
        assert_eq!(payment.refunded_amount, Money::new(1_500, CurrencyCode::BRL));
        assert_eq!(payment.correlation_id, None);
        assert!(payment.paid_at.is_none());
        assert!(payment.expires_at.is_none());
        assert!(payment.provider_updated_at.is_some());
        assert_eq!(payment.raw_status.as_deref(), Some(name));
        if name == "paid" {
            assert_eq!(payment.kind, PaymentKind::SubscriptionCycle);
            assert_eq!(payment.provider_subscription_id.as_deref(), Some("sub_cycle"));
        } else {
            assert_eq!(payment.kind, PaymentKind::OneTime);
            assert_eq!(payment.provider_subscription_id, None);
        }
    }

    let sub_reason = provider
        .reconcile_payment("order_sub_reason")
        .await
        .expect("subscription billing reason");
    assert_eq!(sub_reason.kind, PaymentKind::SubscriptionCycle);
    let amount_field = provider
        .reconcile_payment("order_amount_field")
        .await
        .expect("amount fallback");
    assert_eq!(amount_field.amount, Money::new(4_200, CurrencyCode::BRL));
    let external_only = provider
        .reconcile_payment("order_external_only")
        .await
        .expect("external account id");
    assert_eq!(external_only.account_id, Some(account_id()));

    for (id, label) in [
        ("order_bad_status", "unknown order status"),
        ("order_bad_reason", "unknown billing reason"),
        ("order_bad_currency", "invalid currency"),
        ("order_negative_refunded", "negative refunded amount"),
        ("order_huge_total", "out-of-range total"),
    ] {
        let error = provider.reconcile_payment(id).await.expect_err(label);
        assert!(
            matches!(error, BillingError::Provider { .. }),
            "{label} must fail closed: {error:?}"
        );
    }

    for (name, expected) in checkout_statuses {
        let payment = provider
            .reconcile_payment(&format!("chk_{name}"))
            .await
            .expect("checkout fallback reconciles");
        assert_eq!(payment.status, expected, "checkout status `{name}`");
        assert_eq!(payment.provider_payment_id, format!("chk_{name}"));
        assert_eq!(payment.amount, Money::new(7_500, CurrencyCode::USD));
        assert_eq!(payment.kind, PaymentKind::OneTime);
        assert_eq!(payment.refunded_amount, Money::new(0, CurrencyCode::USD));
        assert_eq!(payment.provider_customer_id, None);
        assert_eq!(payment.account_id, Some(account_id()));
        assert_eq!(payment.raw_status.as_deref(), Some(name));
    }

    let subscription_checkout = provider
        .reconcile_payment("chk_subscription")
        .await
        .expect("checkout subscription kind");
    assert_eq!(subscription_checkout.kind, PaymentKind::SubscriptionCycle);
    assert_eq!(
        subscription_checkout.provider_subscription_id.as_deref(),
        Some("sub_from_checkout")
    );

    for (id, label) in [
        ("chk_bad_status", "unknown checkout status"),
        ("chk_bad_currency", "invalid checkout currency"),
        ("chk_missing_currency", "missing checkout currency"),
        ("chk_huge_amount", "out-of-range checkout amount"),
    ] {
        let error = provider.reconcile_payment(id).await.expect_err(label);
        assert!(
            matches!(error, BillingError::Provider { .. }),
            "{label} must fail closed: {error:?}"
        );
    }

    let requests = mock.requests();
    let fallback_paths: Vec<&str> = requests
        .iter()
        .filter(|request| request.path.contains("chk_open"))
        .map(|request| request.path.as_str())
        .collect();
    assert_eq!(
        fallback_paths,
        vec!["/v1/orders/chk_open", "/v1/checkouts/chk_open"]
    );
    for request in &requests {
        assert_common_headers(request);
    }
}

#[tokio::test]
async fn reconcile_payment_returns_not_found_when_both_order_and_checkout_404() {
    let mock = MockPolar::start(|_| {
        (
            404,
            json!({"detail": "not found"}).to_string(),
        )
    })
    .await;
    let provider = provider(&mock.base_url);
    let error = provider
        .reconcile_payment("ord_missing")
        .await
        .expect_err("missing payment");
    assert!(
        matches!(error, BillingError::NotFound(_)),
        "unexpected: {error:?}"
    );
    let paths: Vec<String> = mock
        .requests()
        .into_iter()
        .map(|request| format!("{} {}", request.method, request.path))
        .collect();
    assert_eq!(
        paths,
        vec![
            "GET /v1/orders/ord_missing",
            "GET /v1/checkouts/ord_missing"
        ]
    );
}

// ---------------------------------------------------------------------------
// Refunds
// ---------------------------------------------------------------------------

#[tokio::test]
async fn refund_partial_and_full_with_order_remaining_calculation() {
    let mock = MockPolar::start(|request| {
        if request.method == "GET" && request.path == "/v1/orders/ord_full" {
            let mut order = order_json("ord_full", "paid");
            order["total_amount"] = json!(10_000);
            order["refunded_amount"] = json!(4_000);
            return (200, order.to_string());
        }
        if request.method == "GET" && request.path == "/v1/orders/ord_exhausted" {
            let mut order = order_json("ord_exhausted", "refunded");
            order["total_amount"] = json!(10_000);
            order["refunded_amount"] = json!(10_000);
            return (200, order.to_string());
        }
        if request.method == "POST" && request.path == "/v1/refunds/" {
            let body = request.json();
            let amount = body["amount"].as_i64().unwrap_or(0);
            let order_id = body["order_id"].as_str().unwrap_or("");
            let status = if order_id == "ord_full" {
                "pending"
            } else {
                "succeeded"
            };
            return (
                200,
                refund_json("ref_123", status, amount, order_id).to_string(),
            );
        }
        (500, json!({"detail": "unexpected request"}).to_string())
    })
    .await;
    let provider = provider(&mock.base_url);

    let partial = provider
        .refund_payment(RefundRequest {
            account_id: account_id(),
            provider_payment_id: "ord_partial".to_owned(),
            amount: Some(Money::new(2_500, CurrencyCode::BRL)),
            reason: Some("duplicate".to_owned()),
            idempotency_key: Some("idem-partial".to_owned()),
        })
        .await
        .expect("partial refund succeeds");
    let recorded = mock.last_request();
    assert_eq!(recorded.method, "POST");
    assert_eq!(recorded.path, "/v1/refunds/");
    assert_eq!(recorded.header("idempotency-key"), Some("idem-partial"));
    assert_common_headers(&recorded);
    assert_eq!(
        recorded.json(),
        json!({
            "order_id": "ord_partial",
            "amount": 2_500,
            "reason": "duplicate",
            "revoke_benefits": false
        })
    );
    assert_eq!(partial.provider, BillingProviderId::Polar);
    assert_eq!(partial.environment, BillingEnvironment::Sandbox);
    assert_eq!(partial.provider_refund_id, "ref_123");
    assert_eq!(partial.provider_payment_id, "ord_partial");
    assert_eq!(partial.amount, Money::new(2_500, CurrencyCode::BRL));
    assert_eq!(partial.status, PaymentStatus::Refunded);
    assert!(partial.created_at.is_some());
    assert_eq!(partial.raw_status.as_deref(), Some("succeeded"));

    let full = provider
        .refund_payment(RefundRequest {
            account_id: account_id(),
            provider_payment_id: "ord_full".to_owned(),
            amount: None,
            reason: Some("fraudulent".to_owned()),
            idempotency_key: None,
        })
        .await
        .expect("full refund succeeds");
    let requests = mock.requests();
    let last_two = &requests[requests.len() - 2..];
    assert_eq!(last_two[0].method, "GET");
    assert_eq!(last_two[0].path, "/v1/orders/ord_full");
    assert_eq!(last_two[1].method, "POST");
    assert_eq!(last_two[1].path, "/v1/refunds/");
    assert_eq!(last_two[1].json()["amount"], 6_000);
    assert_eq!(last_two[1].json()["reason"], "fraudulent");
    assert!(last_two[1].header("idempotency-key").is_some());
    assert_eq!(full.status, PaymentStatus::RefundPending);
    assert_eq!(full.amount, Money::new(6_000, CurrencyCode::BRL));

    let before = mock.requests().len();
    let error = provider
        .refund_payment(RefundRequest {
            account_id: account_id(),
            provider_payment_id: "ord_exhausted".to_owned(),
            amount: None,
            reason: None,
            idempotency_key: None,
        })
        .await
        .expect_err("nothing remaining to refund");
    assert!(
        matches!(error, BillingError::InvalidRequest(_)),
        "unexpected: {error:?}"
    );
    let requests = mock.requests();
    assert_eq!(requests.len(), before + 1, "only the order lookup runs");
    assert_eq!(requests[before].method, "GET");
}

#[tokio::test]
async fn refund_reason_mapping_and_validation_before_http() {
    let mock = MockPolar::start(|request| {
        let amount = request.json()["amount"].as_i64().unwrap_or(0);
        (
            200,
            refund_json("ref_reason", "succeeded", amount, "ord_reason").to_string(),
        )
    })
    .await;
    let provider = provider(&mock.base_url);

    for (input, expected_reason, expected_comment) in [
        ("customer_request", "customer_request", None),
        (
            "Customer changed their mind",
            "other",
            Some("Customer changed their mind"),
        ),
        ("satisfaction_guarantee", "satisfaction_guarantee", None),
        ("service_disruption", "service_disruption", None),
        ("other", "other", None),
        ("fraudulent", "fraudulent", None),
    ] {
        provider
            .refund_payment(RefundRequest {
                account_id: account_id(),
                provider_payment_id: "ord_reason".to_owned(),
                amount: Some(Money::new(100, CurrencyCode::BRL)),
                reason: Some(input.to_owned()),
                idempotency_key: None,
            })
            .await
            .expect("refund succeeds");
        let body = mock.last_request().json();
        assert_eq!(body["reason"], expected_reason, "reason for `{input}`");
        match expected_comment {
            Some(comment) => assert_eq!(body["comment"], comment),
            None => assert!(body.get("comment").is_none(), "unexpected comment: {body}"),
        }
    }

    let before = mock.requests().len();
    for amount in [
        Some(Money::new(0, CurrencyCode::BRL)),
        Some(Money::new(-5, CurrencyCode::BRL)),
        Some(Money::new(MAX_SAFE_MINOR_UNITS + 1, CurrencyCode::BRL)),
    ] {
        let error = provider
            .refund_payment(RefundRequest {
                account_id: account_id(),
                provider_payment_id: "ord_invalid".to_owned(),
                amount,
                reason: None,
                idempotency_key: None,
            })
            .await
            .expect_err("invalid amount rejected");
        assert!(
            matches!(error, BillingError::InvalidRequest(_)),
            "unexpected: {error:?}"
        );
    }
    let error = provider
        .refund_payment(RefundRequest {
            account_id: account_id(),
            provider_payment_id: "   ".to_owned(),
            amount: Some(Money::new(100, CurrencyCode::BRL)),
            reason: None,
            idempotency_key: None,
        })
        .await
        .expect_err("blank payment id rejected");
    assert!(matches!(error, BillingError::InvalidRequest(_)));
    assert_eq!(
        mock.requests().len(),
        before,
        "invalid refunds must not trigger HTTP"
    );
}

#[tokio::test]
async fn refund_unknown_status_and_currency_fail_closed() {
    let mock = MockPolar::start(|request| {
        if request.path.ends_with("unknown_status") {
            return (
                200,
                refund_json("ref_1", "weird", 100, "ord_unknown_status").to_string(),
            );
        }
        (
            200,
            json!({
                "id": "ref_2",
                "status": "succeeded",
                "amount": 100,
                "currency": "usdt",
                "order_id": "ord_bad_currency"
            })
            .to_string(),
        )
    })
    .await;
    let provider = provider(&mock.base_url);

    let error = provider
        .refund_payment(RefundRequest {
            account_id: account_id(),
            provider_payment_id: "ord_unknown_status".to_owned(),
            amount: Some(Money::new(100, CurrencyCode::BRL)),
            reason: None,
            idempotency_key: None,
        })
        .await
        .expect_err("unknown refund status rejected");
    assert!(matches!(error, BillingError::Provider { .. }));

    let error = provider
        .refund_payment(RefundRequest {
            account_id: account_id(),
            provider_payment_id: "ord_bad_currency".to_owned(),
            amount: Some(Money::new(100, CurrencyCode::BRL)),
            reason: None,
            idempotency_key: None,
        })
        .await
        .expect_err("invalid refund currency rejected");
    assert!(matches!(error, BillingError::Provider { .. }));
}

// ---------------------------------------------------------------------------
// HTTP errors and redaction
// ---------------------------------------------------------------------------

#[tokio::test]
async fn http_error_status_mapping_and_secret_redaction() {
    let mock = MockPolar::start(|request| {
        if request.path.contains("missing") {
            (
                404,
                json!({"error": "ResourceNotFound", "detail": "Subscription not found"}).to_string(),
            )
        } else if request.path.contains("rate") {
            (429, json!({"detail": "rate limited"}).to_string())
        } else if request.path.contains("invalid") {
            (
                400,
                json!({"error": "BadRequest", "detail": "Invalid request parameter"}).to_string(),
            )
        } else if request.path.contains("unprocessable") {
            (
                422,
                json!({"detail": [{"loc": ["body", "amount"], "msg": "amount must be positive"}]})
                    .to_string(),
            )
        } else {
            (
                500,
                json!({
                    "detail": format!("upstream exploded for {API_TOKEN} and {WEBHOOK_SECRET}")
                })
                .to_string(),
            )
        }
    })
    .await;
    let provider = provider(&mock.base_url);

    let missing = provider
        .reconcile_subscription("missing")
        .await
        .expect_err("404 maps to NotFound");
    assert!(
        matches!(missing, BillingError::NotFound(ref message) if message.contains("Subscription not found")),
        "unexpected: {missing:?}"
    );
    let rate = provider
        .reconcile_subscription("rate")
        .await
        .expect_err("429 maps to RateLimited");
    assert_eq!(rate, BillingError::RateLimited);
    let invalid = provider
        .reconcile_subscription("invalid")
        .await
        .expect_err("400 maps to InvalidRequest");
    assert!(
        matches!(invalid, BillingError::InvalidRequest(ref message) if message.contains("Invalid request parameter")),
        "unexpected: {invalid:?}"
    );
    let unprocessable = provider
        .reconcile_subscription("unprocessable")
        .await
        .expect_err("422 maps to InvalidRequest");
    assert!(
        matches!(unprocessable, BillingError::InvalidRequest(ref message) if message.contains("amount must be positive")),
        "unexpected: {unprocessable:?}"
    );
    let server = provider
        .reconcile_subscription("boom")
        .await
        .expect_err("500 maps to Provider");
    match server {
        BillingError::Provider { status, message } => {
            assert_eq!(status, Some(500));
            assert!(message.contains("[redacted]"), "message: {message}");
            assert!(!message.contains(API_TOKEN), "leaked access token: {message}");
            assert!(
                !message.contains(WEBHOOK_SECRET),
                "leaked webhook secret: {message}"
            );
        }
        other => panic!("unexpected error: {other:?}"),
    }

    for request in mock.requests() {
        assert_common_headers(&request);
    }
}

#[tokio::test]
async fn malformed_success_payload_fails_closed_and_redacts_raw_text() {
    let mock = MockPolar::start(|request| {
        if request.path.contains("not-json") {
            (
                200,
                format!("not json for {API_TOKEN} {WEBHOOK_SECRET}"),
            )
        } else {
            (
                200,
                json!({"detail": format!("boom {API_TOKEN} {WEBHOOK_SECRET}")}).to_string(),
            )
        }
    })
    .await;
    let provider = provider(&mock.base_url);

    let error = provider
        .reconcile_subscription("not-json")
        .await
        .expect_err("invalid JSON fails");
    match error {
        BillingError::Provider { message, .. } => {
            assert!(!message.contains(API_TOKEN), "leaked token: {message}");
            assert!(
                !message.contains(WEBHOOK_SECRET),
                "leaked secret: {message}"
            );
        }
        other => panic!("unexpected: {other:?}"),
    }

    // A 200 with a JSON object missing required fields fails as malformed.
    let error = provider
        .reconcile_subscription("boom")
        .await
        .expect_err("missing fields fail");
    match error {
        BillingError::Provider { message, .. } => {
            assert!(message.contains("malformed Polar response"), "{message}");
            assert!(!message.contains(API_TOKEN), "leaked token: {message}");
        }
        other => panic!("unexpected: {other:?}"),
    }
}

// ---------------------------------------------------------------------------
// Standard Webhooks verification
// ---------------------------------------------------------------------------

#[test]
fn webhook_valid_signature_builds_canonical_dedup_event() {
    let key = standard_webhook_key();
    let body = webhook_payload(
        "order.paid",
        json!({"id": "ord_webhook_1", "status": "paid"}),
    );
    let headers = webhook_headers(&key, "wh_123", WEBHOOK_TS, &body);

    for secret in [
        WEBHOOK_SECRET.to_owned(),
        STANDARD.encode(&key),
    ] {
        let event = verify_at(
            &headers,
            &body,
            &secret,
            BillingEnvironment::Sandbox,
            300,
            WEBHOOK_TS,
        )
        .expect("valid webhook verifies");
        assert_eq!(event.provider, BillingProviderId::Polar);
        assert_eq!(event.environment, BillingEnvironment::Sandbox);
        assert_eq!(event.provider_event_id.as_deref(), Some("wh_123"));
        assert_eq!(event.event_type, "order.paid");
        assert_eq!(event.entity_external_id.as_deref(), Some("ord_webhook_1"));
        assert_eq!(event.entity_status.as_deref(), Some("paid"));
        assert_eq!(
            event.event_occurred_at,
            Some(IsoDateTime::parse_rfc3339(PAYLOAD_TIMESTAMP).expect("timestamp"))
        );
        assert_eq!(event.payload_hash, compute_payload_sha256(&body));
        assert_eq!(
            event.dedup_key,
            compute_webhook_dedup_key(
                BillingProviderId::Polar,
                BillingEnvironment::Sandbox,
                "order.paid",
                Some("ord_webhook_1"),
                Some("paid"),
                Some(IsoDateTime::parse_rfc3339(PAYLOAD_TIMESTAMP).expect("timestamp")),
            )
        );
    }
}

#[test]
fn webhook_supports_multi_signature_key_rotation() {
    let key = standard_webhook_key();
    let old_key = b"rotated-out-old-key";
    let body = webhook_payload("subscription.active", json!({"id": "sub_1"}));
    let old_sig = signature_header(old_key, "wh_rot", WEBHOOK_TS, &body);
    let new_sig = signature_header(&key, "wh_rot", WEBHOOK_TS, &body);
    let mut headers = webhook_headers(&key, "wh_rot", WEBHOOK_TS, &body);
    headers.insert(
        WEBHOOK_SIGNATURE_HEADER,
        HeaderValue::from_str(&format!("{old_sig} {new_sig}")).expect("header"),
    );
    let event = verify_at(
        &headers,
        &body,
        WEBHOOK_SECRET,
        BillingEnvironment::Sandbox,
        300,
        WEBHOOK_TS,
    )
    .expect("rotated signature verifies");
    assert_eq!(event.entity_external_id.as_deref(), Some("sub_1"));

    headers.insert(
        WEBHOOK_SIGNATURE_HEADER,
        HeaderValue::from_str(&format!("{new_sig} {old_sig}")).expect("header"),
    );
    assert!(
        verify_at(
            &headers,
            &body,
            WEBHOOK_SECRET,
            BillingEnvironment::Sandbox,
            300,
            WEBHOOK_TS,
        )
        .is_ok()
    );
}

#[test]
fn webhook_rejects_missing_duplicate_and_malformed_headers() {
    let key = standard_webhook_key();
    let body = webhook_payload("order.paid", json!({"id": "ord_1"}));
    let valid = webhook_headers(&key, "wh_1", WEBHOOK_TS, &body);

    for header in [
        WEBHOOK_ID_HEADER,
        WEBHOOK_TIMESTAMP_HEADER,
        WEBHOOK_SIGNATURE_HEADER,
    ] {
        let mut missing = valid.clone();
        missing.remove(header);
        assert_eq!(
            verify_at(
                &missing,
                &body,
                WEBHOOK_SECRET,
                BillingEnvironment::Sandbox,
                300,
                WEBHOOK_TS,
            ),
            Err(WebhookError::InvalidSignature),
            "missing `{header}`"
        );

        let mut duplicate = valid.clone();
        let value = duplicate.get(header).expect("header").clone();
        duplicate.append(header, value);
        assert_eq!(
            verify_at(
                &duplicate,
                &body,
                WEBHOOK_SECRET,
                BillingEnvironment::Sandbox,
                300,
                WEBHOOK_TS,
            ),
            Err(WebhookError::InvalidSignature),
            "duplicate `{header}`"
        );
    }

    for bad_timestamp in ["abc", "-1", "+123", "12.5", ""] {
        let mut headers = valid.clone();
        headers.insert(
            WEBHOOK_TIMESTAMP_HEADER,
            HeaderValue::from_str(bad_timestamp).expect("header value"),
        );
        assert_eq!(
            verify_at(
                &headers,
                &body,
                WEBHOOK_SECRET,
                BillingEnvironment::Sandbox,
                300,
                WEBHOOK_TS,
            ),
            Err(WebhookError::InvalidSignature),
            "bad timestamp `{bad_timestamp}`"
        );
    }

    for bad_signature in [
        "garbage",
        "v1,",
        ",abc",
        "v1,abc extra",
        "v2,abcdef",
        "   ",
    ] {
        let mut headers = valid.clone();
        headers.insert(
            WEBHOOK_SIGNATURE_HEADER,
            HeaderValue::from_str(bad_signature).expect("header value"),
        );
        assert_eq!(
            verify_at(
                &headers,
                &body,
                WEBHOOK_SECRET,
                BillingEnvironment::Sandbox,
                300,
                WEBHOOK_TS,
            ),
            Err(WebhookError::InvalidSignature),
            "bad signature header `{bad_signature}`"
        );
    }

    // Tampered body or wrong signing key never verifies.
    assert_eq!(
        verify_at(
            &valid,
            br#"{"tampered":true}"#,
            WEBHOOK_SECRET,
            BillingEnvironment::Sandbox,
            300,
            WEBHOOK_TS,
        ),
        Err(WebhookError::InvalidSignature)
    );
    let wrong_key_headers = webhook_headers(b"wrong-key", "wh_1", WEBHOOK_TS, &body);
    assert_eq!(
        verify_at(
            &wrong_key_headers,
            &body,
            WEBHOOK_SECRET,
            BillingEnvironment::Sandbox,
            300,
            WEBHOOK_TS,
        ),
        Err(WebhookError::InvalidSignature)
    );
}

#[test]
fn webhook_missing_secret_and_invalid_base64_key_fail_closed() {
    let key = standard_webhook_key();
    let body = webhook_payload("order.paid", json!({"id": "ord_1"}));
    let headers = webhook_headers(&key, "wh_1", WEBHOOK_TS, &body);

    for secret in ["", "   ", "\t\n"] {
        assert_eq!(
            verify_at(
                &headers,
                &body,
                secret,
                BillingEnvironment::Sandbox,
                300,
                WEBHOOK_TS,
            ),
            Err(WebhookError::MissingSecret)
        );
    }

    for invalid_secret in [
        "whsec_not-valid-base64!!!",
        "not-valid-base64!!!",
        "whsec_",
    ] {
        assert!(
            matches!(
                verify_at(
                    &headers,
                    &body,
                    invalid_secret,
                    BillingEnvironment::Sandbox,
                    300,
                    WEBHOOK_TS,
                ),
                Err(WebhookError::VerificationUnavailable(_))
            ),
            "invalid base64 secret `{invalid_secret}` must not fall back to UTF-8"
        );
    }

    // Critical migration guard: a signature computed with the raw UTF-8 bytes
    // of a non-base64 secret must NOT verify unless the legacy opt-in is on.
    let legacy_looking_secret = "whsec_legacy-not-base64!!!";
    let legacy_key = legacy_looking_secret.as_bytes();
    let legacy_body = webhook_payload("order.paid", json!({"id": "ord_legacy"}));
    let legacy_headers = webhook_headers(legacy_key, "wh_legacy", WEBHOOK_TS, &legacy_body);
    assert!(
        matches!(
            verify_at(
                &legacy_headers,
                &legacy_body,
                legacy_looking_secret,
                BillingEnvironment::Sandbox,
                300,
                WEBHOOK_TS,
            ),
            Err(WebhookError::VerificationUnavailable(_))
        ),
        "standard mode must never fall back to legacy UTF-8"
    );
    let event = verify_polar_webhook_at(
        &legacy_headers,
        &legacy_body,
        legacy_looking_secret,
        BillingEnvironment::Sandbox,
        300,
        WEBHOOK_TS,
        true,
    )
    .expect("legacy opt-in verifies raw UTF-8 key");
    assert_eq!(event.entity_external_id.as_deref(), Some("ord_legacy"));

    // With a valid base64 secret, a legacy raw-UTF-8 signature is rejected by
    // default and accepted only when legacy mode is enabled.
    let legacy_valid_headers = webhook_headers(
        WEBHOOK_SECRET.as_bytes(),
        "wh_legacy_b64",
        WEBHOOK_TS,
        &body,
    );
    assert_eq!(
        verify_at(
            &legacy_valid_headers,
            &body,
            WEBHOOK_SECRET,
            BillingEnvironment::Sandbox,
            300,
            WEBHOOK_TS,
        ),
        Err(WebhookError::InvalidSignature)
    );
    assert!(
        verify_polar_webhook_at(
            &legacy_valid_headers,
            &body,
            WEBHOOK_SECRET,
            BillingEnvironment::Sandbox,
            300,
            WEBHOOK_TS,
            true,
        )
        .is_ok()
    );
}

#[test]
fn webhook_timestamp_replay_window_is_bounded_and_fails_closed() {
    let key = standard_webhook_key();
    let body = webhook_payload("order.paid", json!({"id": "ord_1"}));
    let headers = webhook_headers(&key, "wh_1", WEBHOOK_TS, &body);

    assert!(
        verify_at(
            &headers,
            &body,
            WEBHOOK_SECRET,
            BillingEnvironment::Sandbox,
            300,
            WEBHOOK_TS + 300,
        )
        .is_ok(),
        "boundary tolerance inclusive"
    );
    assert!(
        verify_at(
            &headers,
            &body,
            WEBHOOK_SECRET,
            BillingEnvironment::Sandbox,
            300,
            WEBHOOK_TS - 300,
        )
        .is_ok()
    );
    assert_eq!(
        verify_at(
            &headers,
            &body,
            WEBHOOK_SECRET,
            BillingEnvironment::Sandbox,
            300,
            WEBHOOK_TS + 301,
        ),
        Err(WebhookError::ExpiredTimestamp),
        "past timestamp outside window"
    );
    assert_eq!(
        verify_at(
            &headers,
            &body,
            WEBHOOK_SECRET,
            BillingEnvironment::Sandbox,
            300,
            WEBHOOK_TS - 301,
        ),
        Err(WebhookError::ExpiredTimestamp),
        "future timestamp outside window"
    );
    for tolerance in [0, -1, -300] {
        assert_eq!(
            verify_at(
                &headers,
                &body,
                WEBHOOK_SECRET,
                BillingEnvironment::Sandbox,
                tolerance,
                WEBHOOK_TS,
            ),
            Err(WebhookError::ExpiredTimestamp),
            "non-positive tolerance {tolerance} must fail closed"
        );
    }
}

#[test]
fn webhook_environment_and_payload_validation() {
    let key = standard_webhook_key();
    let make_body = |environment: Value| {
        json!({
            "type": "order.paid",
            "environment": environment,
            "timestamp": PAYLOAD_TIMESTAMP,
            "data": {"id": "ord_1", "status": "paid"}
        })
        .to_string()
        .into_bytes()
    };

    let live_body = make_body(json!("live"));
    let live_headers = webhook_headers(&key, "wh_1", WEBHOOK_TS, &live_body);
    assert_eq!(
        verify_at(
            &live_headers,
            &live_body,
            WEBHOOK_SECRET,
            BillingEnvironment::Sandbox,
            300,
            WEBHOOK_TS,
        ),
        Err(WebhookError::EnvironmentMismatch)
    );
    assert!(
        verify_at(
            &live_headers,
            &live_body,
            WEBHOOK_SECRET,
            BillingEnvironment::Live,
            300,
            WEBHOOK_TS,
        )
        .is_ok()
    );
    let sandbox_body = make_body(json!("sandbox"));
    let sandbox_headers = webhook_headers(&key, "wh_2", WEBHOOK_TS, &sandbox_body);
    assert!(
        verify_at(
            &sandbox_headers,
            &sandbox_body,
            WEBHOOK_SECRET,
            BillingEnvironment::Sandbox,
            300,
            WEBHOOK_TS,
        )
        .is_ok()
    );
    assert_eq!(
        verify_at(
            &sandbox_headers,
            &sandbox_body,
            WEBHOOK_SECRET,
            BillingEnvironment::Live,
            300,
            WEBHOOK_TS,
        ),
        Err(WebhookError::EnvironmentMismatch)
    );
    for bad_environment in [json!("production"), json!(123), json!(null)] {
        let body = make_body(bad_environment.clone());
        let headers = webhook_headers(&key, "wh_3", WEBHOOK_TS, &body);
        let error = verify_at(
            &headers,
            &body,
            WEBHOOK_SECRET,
            BillingEnvironment::Sandbox,
            300,
            WEBHOOK_TS,
        )
        .expect_err("invalid environment rejected");
        assert!(
            matches!(error, WebhookError::MalformedPayload(_)),
            "environment {bad_environment}: {error:?}"
        );
    }

    for bad_payload in [
        b"not json".to_vec(),
        json!([]).to_string().into_bytes(),
        json!({"data": {"id": "ord_1"}}).to_string().into_bytes(),
        json!({"type": "  ", "data": {"id": "ord_1"}})
            .to_string()
            .into_bytes(),
        json!({"type": "order.paid", "data": []})
            .to_string()
            .into_bytes(),
        json!({"type": "order.paid", "data": {}})
            .to_string()
            .into_bytes(),
        json!({"type": "order.paid", "data": {"id": "  "}})
            .to_string()
            .into_bytes(),
        json!({"type": "order.paid", "data": {"id": 7}})
            .to_string()
            .into_bytes(),
        json!({"type": "order.paid", "data": {"id": "ord_1", "status": 5}})
            .to_string()
            .into_bytes(),
        json!({"type": "order.paid", "timestamp": 1_700_000_000, "data": {"id": "ord_1"}})
            .to_string()
            .into_bytes(),
        json!({"type": "order.paid", "timestamp": "not-a-date", "data": {"id": "ord_1"}})
            .to_string()
            .into_bytes(),
    ] {
        let headers = webhook_headers(&key, "wh_bad", WEBHOOK_TS, &bad_payload);
        let error = verify_at(
            &headers,
            &bad_payload,
            WEBHOOK_SECRET,
            BillingEnvironment::Sandbox,
            300,
            WEBHOOK_TS,
        )
        .expect_err("malformed payload rejected");
        assert!(
            matches!(error, WebhookError::MalformedPayload(_)),
            "payload `{}` gave {error:?}",
            String::from_utf8_lossy(&bad_payload)
        );
    }

    // A null status is allowed and omitted from the canonical event.
    let body = webhook_payload("order.paid", json!({"id": "ord_1", "status": null}));
    let headers = webhook_headers(&key, "wh_null_status", WEBHOOK_TS, &body);
    let event = verify_at(
        &headers,
        &body,
        WEBHOOK_SECRET,
        BillingEnvironment::Sandbox,
        300,
        WEBHOOK_TS,
    )
    .expect("null status allowed");
    assert_eq!(event.entity_status, None);
}

#[test]
fn webhook_retry_with_new_timestamp_header_keeps_identical_dedup_key() {
    let key = standard_webhook_key();
    let body = webhook_payload(
        "order.paid",
        json!({
            "id": "ord_retry",
            "status": "paid",
            "modified_at": "2026-12-19T12:30:00Z",
            "created_at": "2026-12-19T12:00:00Z"
        }),
    );
    let first_headers = webhook_headers(&key, "wh_retry", WEBHOOK_TS, &body);
    let second_headers = webhook_headers(&key, "wh_retry", WEBHOOK_TS + 60, &body);

    let first = verify_at(
        &first_headers,
        &body,
        WEBHOOK_SECRET,
        BillingEnvironment::Sandbox,
        300,
        WEBHOOK_TS,
    )
    .expect("first delivery verifies");
    let second = verify_at(
        &second_headers,
        &body,
        WEBHOOK_SECRET,
        BillingEnvironment::Sandbox,
        300,
        WEBHOOK_TS + 60,
    )
    .expect("retry verifies");

    assert_eq!(first.event_occurred_at, second.event_occurred_at);
    assert_eq!(
        first.event_occurred_at,
        Some(IsoDateTime::parse_rfc3339(PAYLOAD_TIMESTAMP).expect("timestamp"))
    );
    assert_eq!(first.provider_event_id, second.provider_event_id);
    assert_eq!(first.dedup_key, second.dedup_key);
    assert_eq!(first.payload_hash, second.payload_hash);
}

#[test]
fn webhook_occurrence_time_prefers_payload_timestamps() {
    let key = standard_webhook_key();

    let payload = |value: Value| value.to_string().into_bytes();

    // root.timestamp wins over data.modified_at / data.created_at.
    let body = payload(json!({
        "type": "order.paid",
        "timestamp": "2026-12-19T10:00:00Z",
        "data": {
            "id": "ord_1",
            "modified_at": "2026-12-19T11:00:00Z",
            "created_at": "2026-12-19T12:00:00Z"
        }
    }));
    let headers = webhook_headers(&key, "wh_time", WEBHOOK_TS, &body);
    let event = verify_at(
        &headers,
        &body,
        WEBHOOK_SECRET,
        BillingEnvironment::Sandbox,
        300,
        WEBHOOK_TS,
    )
    .expect("verifies");
    assert_eq!(
        event.event_occurred_at,
        Some(IsoDateTime::parse_rfc3339("2026-12-19T10:00:00Z").expect("timestamp"))
    );

    // data.modified_at falls back after missing root.timestamp.
    let body = payload(json!({
        "type": "order.paid",
        "data": {
            "id": "ord_1",
            "modified_at": "2026-12-19T11:00:00Z",
            "created_at": "2026-12-19T12:00:00Z"
        }
    }));
    let headers = webhook_headers(&key, "wh_time", WEBHOOK_TS, &body);
    let event = verify_at(
        &headers,
        &body,
        WEBHOOK_SECRET,
        BillingEnvironment::Sandbox,
        300,
        WEBHOOK_TS,
    )
    .expect("verifies");
    assert_eq!(
        event.event_occurred_at,
        Some(IsoDateTime::parse_rfc3339("2026-12-19T11:00:00Z").expect("timestamp"))
    );

    // data.created_at is the final fallback.
    let body = payload(json!({
        "type": "order.paid",
        "data": {
            "id": "ord_1",
            "created_at": "2026-12-19T12:00:00Z"
        }
    }));
    let headers = webhook_headers(&key, "wh_time", WEBHOOK_TS, &body);
    let event = verify_at(
        &headers,
        &body,
        WEBHOOK_SECRET,
        BillingEnvironment::Sandbox,
        300,
        WEBHOOK_TS,
    )
    .expect("verifies");
    assert_eq!(
        event.event_occurred_at,
        Some(IsoDateTime::parse_rfc3339("2026-12-19T12:00:00Z").expect("timestamp"))
    );

    // No payload timestamp means None (never the header timestamp).
    let body = payload(json!({"type": "order.paid", "data": {"id": "ord_1"}}));
    let headers = webhook_headers(&key, "wh_time", WEBHOOK_TS, &body);
    let event = verify_at(
        &headers,
        &body,
        WEBHOOK_SECRET,
        BillingEnvironment::Sandbox,
        300,
        WEBHOOK_TS,
    )
    .expect("verifies");
    assert_eq!(event.event_occurred_at, None);
}

#[test]
fn webhook_refund_events_prefer_order_id_as_entity_external_id() {
    let key = standard_webhook_key();

    let refund_with_order = webhook_payload(
        "refund.created",
        json!({"id": "ref_1", "order_id": "ord_parent", "status": "pending"}),
    );
    let headers = webhook_headers(&key, "wh_refund", WEBHOOK_TS, &refund_with_order);
    let event = verify_at(
        &headers,
        &refund_with_order,
        WEBHOOK_SECRET,
        BillingEnvironment::Sandbox,
        300,
        WEBHOOK_TS,
    )
    .expect("refund verifies");
    assert_eq!(event.entity_external_id.as_deref(), Some("ord_parent"));
    assert_eq!(event.entity_status.as_deref(), Some("pending"));

    let refund_without_order = webhook_payload(
        "refund.updated",
        json!({"id": "ref_2", "order_id": "   ", "status": "succeeded"}),
    );
    let headers = webhook_headers(&key, "wh_refund", WEBHOOK_TS, &refund_without_order);
    let event = verify_at(
        &headers,
        &refund_without_order,
        WEBHOOK_SECRET,
        BillingEnvironment::Sandbox,
        300,
        WEBHOOK_TS,
    )
    .expect("refund falls back to data.id");
    assert_eq!(event.entity_external_id.as_deref(), Some("ref_2"));

    let order_event = webhook_payload(
        "order.created",
        json!({"id": "ord_1", "order_id": "other", "status": "pending"}),
    );
    let headers = webhook_headers(&key, "wh_order", WEBHOOK_TS, &order_event);
    let event = verify_at(
        &headers,
        &order_event,
        WEBHOOK_SECRET,
        BillingEnvironment::Sandbox,
        300,
        WEBHOOK_TS,
    )
    .expect("order event verifies");
    assert_eq!(event.entity_external_id.as_deref(), Some("ord_1"));
    assert_eq!(
        event.dedup_key,
        compute_webhook_dedup_key(
            BillingProviderId::Polar,
            BillingEnvironment::Sandbox,
            "order.created",
            Some("ord_1"),
            Some("pending"),
            Some(IsoDateTime::parse_rfc3339(PAYLOAD_TIMESTAMP).expect("timestamp")),
        )
    );
}

#[tokio::test]
async fn provider_verify_webhook_uses_config_secret_and_fails_closed_when_empty() {
    let key = standard_webhook_key();
    let body = webhook_payload("order.paid", json!({"id": "ord_trait"}));
    let now = jiff::Timestamp::now().as_second();
    let headers = webhook_headers(&key, "wh_trait", now, &body);

    let mock = MockPolar::start(|_| (500, "{}".to_owned())).await;
    let provider = provider(&mock.base_url);
    let event = provider
        .verify_webhook(&headers, &body)
        .await
        .expect("fresh webhook verifies through the trait method");
    assert_eq!(event.entity_external_id.as_deref(), Some("ord_trait"));

    let expired_headers = webhook_headers(&key, "wh_trait", now - 600, &body);
    assert_eq!(
        provider.verify_webhook(&expired_headers, &body).await,
        Err(WebhookError::ExpiredTimestamp)
    );

    let no_secret_provider = PolarBillingProvider::new(
        PolarConfig::new(API_TOKEN, "", BillingEnvironment::Sandbox)
            .with_api_base_url(&mock.base_url),
    )
    .expect("outbound-only config valid");
    assert_eq!(
        no_secret_provider.verify_webhook(&headers, &body).await,
        Err(WebhookError::MissingSecret)
    );

    let legacy_provider = PolarBillingProvider::new(
        PolarConfig::new(API_TOKEN, WEBHOOK_SECRET, BillingEnvironment::Sandbox)
            .with_api_base_url(&mock.base_url)
            .with_legacy_utf8_webhook_secret(),
    )
    .expect("legacy config valid");
    assert_eq!(
        legacy_provider.verify_webhook(&headers, &body).await,
        Err(WebhookError::InvalidSignature),
        "legacy key does not verify a Standard Webhooks signature"
    );
}

#[tokio::test]
async fn review_regressions_interval_counts_and_trimmed_path_segments() {
    let mock = MockPolar::start(|request| {
        match request.path.as_str() {
            "/v1/subscriptions/sub_bad_week" => (
                200,
                json!({
                    "id": "sub_bad_week",
                    "status": "active",
                    "amount": 1000,
                    "currency": "usd",
                    "recurring_interval": "week",
                    "recurring_interval_count": 4
                })
                .to_string(),
            ),
            "/v1/subscriptions/sub_bad_day" => (
                200,
                json!({
                    "id": "sub_bad_day",
                    "status": "active",
                    "amount": 1000,
                    "currency": "usd",
                    "recurring_interval": "day",
                    "recurring_interval_count": 30
                })
                .to_string(),
            ),
            "/v1/subscriptions/sub_day_7" => (
                200,
                json!({
                    "id": "sub_day_7",
                    "status": "active",
                    "amount": 1000,
                    "currency": "usd",
                    "recurring_interval": "day",
                    "recurring_interval_count": 7
                })
                .to_string(),
            ),
            "/v1/checkouts/" => (
                201,
                json!({
                    "id": "chk_201",
                    "status": "open"
                })
                .to_string(),
            ),
            _ => (404, "{}".to_owned()),
        }
    })
    .await;
    let provider = provider(&mock.base_url);

    for bad_sub in ["sub_bad_week", "sub_bad_day"] {
        let error = provider
            .reconcile_subscription(bad_sub)
            .await
            .expect_err("unsupported day/week count must fail closed");
        assert!(
            matches!(error, BillingError::Provider { status: Some(200), .. }),
            "{error:?}"
        );
    }

    let weekly = provider
        .reconcile_subscription("sub_day_7")
        .await
        .expect("7-day interval maps to Weekly");
    assert_eq!(weekly.interval, BillingInterval::Weekly);

    // Malformed 201 response preserves status 201 rather than hardcoding 200.
    let checkout_err = provider
        .create_checkout(checkout_request(
            PaymentMethodKind::Card,
            BillingInterval::OneTime,
            Money::new(1000, CurrencyCode::USD),
        ))
        .await
        .expect_err("missing url on 201");
    assert!(
        matches!(checkout_err, BillingError::Provider { status: Some(201), .. }),
        "{checkout_err:?}"
    );

    // Whitespace-padded relative segments are rejected before HTTP.
    let calls_before = mock.requests().len();
    for bad_id in [" . ", " .. "] {
        assert!(matches!(
            provider.reconcile_subscription(bad_id).await,
            Err(BillingError::InvalidRequest(_))
        ));
        assert!(matches!(
            provider
                .refund_payment(RefundRequest {
                    account_id: account_id(),
                    provider_payment_id: bad_id.to_owned(),
                    amount: Some(Money::new(500, CurrencyCode::USD)),
                    reason: None,
                    idempotency_key: None,
                })
                .await,
            Err(BillingError::InvalidRequest(_))
        ));
    }
    assert_eq!(mock.requests().len(), calls_before);
}
