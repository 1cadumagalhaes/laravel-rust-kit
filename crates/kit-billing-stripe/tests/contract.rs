//! Local contract tests against an Axum mock of the Stripe API.
//!
//! Every outbound request goes to `127.0.0.1:0`; no test touches the network
//! or a real Stripe account.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::Router;
use axum::body::Bytes;
use axum::extract::State;
use axum::http::{HeaderMap, Method, StatusCode, Uri};
use axum::response::IntoResponse;
use axum::routing::any;
use hmac::{Hmac, KeyInit, Mac};
use http::HeaderValue;
use kit_billing_stripe::{
    DEFAULT_API_BASE_URL, DEFAULT_TIMEOUT, DEFAULT_WEBHOOK_TOLERANCE_SECS, FormValue,
    MAX_SAFE_MINOR_UNITS, PINNED_STRIPE_VERSION, StripeBillingProvider, StripeConfig,
    encode_form_body, encode_path_segment, encode_path_segment_checked, flatten_form_pairs,
    flatten_json_object, validate_path_segment, verify_stripe_webhook_at,
};
use kit_core::billing::{
    BillingEnvironment, BillingError, BillingInterval, BillingProvider, BillingProviderId,
    CancelSubscriptionRequest, CountryCode, CreateCheckoutRequest, CurrencyCode, Money,
    PayerMetadata, PaymentKind, PaymentMethodKind, PaymentStatus, PortalRequest, RefundRequest,
    SubscriptionStatus, TaxIdPolicy, WebhookError, compute_payload_sha256,
    compute_webhook_dedup_key,
};
use kit_core::tenancy::AccountId;
use serde_json::{Value, json};
use sha2::Sha256;
use tokio::net::TcpListener;

const API_KEY: &str = "sk_test_kit_secret_key";
const WEBHOOK_SECRET: &str = "whsec_kit_test_secret";
const ACCOUNT_UUID: &str = "0190a1b2-c3d4-7e5f-8a9b-0c1d2e3f4a5b";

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

    fn form(&self) -> BTreeMap<String, String> {
        decode_form_body(&self.body)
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

struct MockStripe {
    base_url: String,
    requests: Arc<Mutex<Vec<RecordedRequest>>>,
    server: Option<tokio::task::JoinHandle<()>>,
}

impl MockStripe {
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

impl Drop for MockStripe {
    fn drop(&mut self) {
        if let Some(server) = self.server.take() {
            server.abort();
        }
    }
}

fn account_id() -> AccountId {
    AccountId::parse(ACCOUNT_UUID).expect("valid account uuid")
}

fn test_config(base_url: &str) -> StripeConfig {
    StripeConfig::new(API_KEY, WEBHOOK_SECRET, BillingEnvironment::Sandbox)
        .with_api_base_url(base_url)
}

fn provider(base_url: &str) -> StripeBillingProvider {
    StripeBillingProvider::new(test_config(base_url)).expect("valid Stripe config")
}

fn assert_common_headers(request: &RecordedRequest) {
    let expected_auth = format!("Bearer {API_KEY}");
    assert_eq!(
        request.header("authorization"),
        Some(expected_auth.as_str()),
        "Authorization header"
    );
    assert_eq!(
        request.header("stripe-version"),
        Some(PINNED_STRIPE_VERSION),
        "Stripe-Version header"
    );
}

fn decode_form_body(body: &[u8]) -> BTreeMap<String, String> {
    let text = std::str::from_utf8(body).expect("form body must be UTF-8");
    let mut map = BTreeMap::new();
    if text.is_empty() {
        return map;
    }
    for pair in text.split('&') {
        let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
        map.insert(percent_decode(key), percent_decode(value));
    }
    map
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'+' => {
                out.push(b' ');
                index += 1;
            }
            b'%' if index + 2 < bytes.len() => {
                let high = hex_nibble(bytes[index + 1]);
                let low = hex_nibble(bytes[index + 2]);
                out.push((high << 4) | low);
                index += 3;
            }
            byte => {
                out.push(byte);
                index += 1;
            }
        }
    }
    String::from_utf8(out).expect("decoded form body must be UTF-8")
}

fn hex_nibble(byte: u8) -> u8 {
    match byte {
        b'0'..=b'9' => byte - b'0',
        b'a'..=b'f' => byte - b'a' + 10,
        b'A'..=b'F' => byte - b'A' + 10,
        _ => panic!("invalid percent escape"),
    }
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

fn checkout_session_json(id: &str, amount_total: i64, currency: &str) -> Value {
    json!({
        "id": id,
        "object": "checkout.session",
        "url": format!("https://checkout.stripe.test/{id}"),
        "client_secret": null,
        "amount_total": amount_total,
        "currency": currency,
        "status": "open",
        "created": 1_700_000_000_i64,
        "expires_at": 1_700_014_400_i64
    })
}

fn subscription_json(id: &str, status: &str) -> Value {
    json!({
        "id": id,
        "object": "subscription",
        "customer": "cus_123",
        "status": status,
        "cancel_at_period_end": false,
        "canceled_at": null,
        "currency": "brl",
        "created": 1_700_000_000_i64,
        "current_period_start": 1_700_000_000_i64,
        "current_period_end": 1_700_259_200_i64,
        "trial_end": null,
        "metadata": {
            "account_id": ACCOUNT_UUID,
            "plan_key": "pro"
        },
        "items": {
            "object": "list",
            "data": [{
                "id": "si_123",
                "quantity": 1,
                "price": {
                    "id": "price_pro_monthly",
                    "unit_amount": 9_900_i64,
                    "currency": "brl",
                    "recurring": { "interval": "month", "interval_count": 1 }
                }
            }]
        }
    })
}

// ---------------------------------------------------------------------------
// Checkout
// ---------------------------------------------------------------------------

#[tokio::test]
async fn checkout_card_one_time_sends_expected_form_and_headers() {
    let mock = MockStripe::start(|_| {
        (
            200,
            checkout_session_json("cs_test_123", 9_900, "brl").to_string(),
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

    let session = provider
        .create_checkout(request)
        .await
        .expect("checkout succeeds");

    let recorded = mock.last_request();
    assert_eq!(recorded.method, "POST");
    assert_eq!(recorded.path, "/v1/checkout/sessions");
    assert_eq!(recorded.header("idempotency-key"), Some("corr-123"));
    assert_common_headers(&recorded);
    assert_eq!(
        recorded.header("content-type"),
        Some("application/x-www-form-urlencoded")
    );
    let form = recorded.form();
    assert_eq!(form.get("mode").map(String::as_str), Some("payment"));
    assert_eq!(
        form.get("success_url").map(String::as_str),
        Some("https://app.example.test/billing/success")
    );
    assert_eq!(
        form.get("cancel_url").map(String::as_str),
        Some("https://app.example.test/billing/cancel")
    );
    assert_eq!(
        form.get("line_items[0][price]").map(String::as_str),
        Some("price_pro_monthly")
    );
    assert_eq!(
        form.get("line_items[0][quantity]").map(String::as_str),
        Some("1")
    );
    assert_eq!(
        form.get("metadata[account_id]").map(String::as_str),
        Some(ACCOUNT_UUID)
    );
    assert_eq!(
        form.get("metadata[plan_key]").map(String::as_str),
        Some("pro")
    );
    assert_eq!(
        form.get("metadata[campaign]").map(String::as_str),
        Some("spring")
    );
    assert!(form.keys().all(|key| !key.starts_with("subscription_data")));
    assert!(form.keys().all(|key| key != "payment_method_types[0]"));

    assert_eq!(session.provider, BillingProviderId::Stripe);
    assert_eq!(session.environment, BillingEnvironment::Sandbox);
    assert_eq!(session.external_id, "cs_test_123");
    assert_eq!(session.url, "https://checkout.stripe.test/cs_test_123");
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
        1_700_014_400
    );
}

#[tokio::test]
async fn checkout_price_data_fallback_when_price_id_is_blank() {
    let mock = MockStripe::start(|_| {
        (
            200,
            checkout_session_json("cs_price_data", 5_000, "usd").to_string(),
        )
    })
    .await;
    let provider = provider(&mock.base_url);
    let mut request = checkout_request(
        PaymentMethodKind::Card,
        BillingInterval::OneTime,
        Money::new(5_000, CurrencyCode::USD),
    );
    request.provider_price_id = "  ".to_owned();

    let session = provider
        .create_checkout(request)
        .await
        .expect("checkout succeeds");
    let form = mock.last_request().form();
    assert!(!form.contains_key("line_items[0][price]"));
    assert_eq!(
        form.get("line_items[0][price_data][currency]")
            .map(String::as_str),
        Some("USD")
    );
    assert_eq!(
        form.get("line_items[0][price_data][unit_amount]")
            .map(String::as_str),
        Some("5000")
    );
    assert_eq!(
        form.get("line_items[0][price_data][product_data][name]")
            .map(String::as_str),
        Some("pro")
    );
    assert_eq!(session.amount, Money::new(5_000, CurrencyCode::USD));
}

#[tokio::test]
async fn checkout_rejects_zero_amount_before_any_http_request() {
    let mock = MockStripe::start(|_| panic!("Stripe must not be called")).await;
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
async fn checkout_pwyw_uses_inline_price_data_even_with_provider_price_id() {
    let mock = MockStripe::start(|_| {
        (
            200,
            checkout_session_json("cs_pwyw_1", 2_750, "usd").to_string(),
        )
    })
    .await;
    let provider = provider(&mock.base_url);
    let mut request = checkout_request(
        PaymentMethodKind::Card,
        BillingInterval::OneTime,
        Money::new(2_750, CurrencyCode::USD),
    );
    request.provider_price_id = "price_pwyw_1".to_owned();
    request
        .metadata
        .insert("pricing_mode".to_owned(), "pay_what_you_want".to_owned());

    let session = provider
        .create_checkout(request)
        .await
        .expect("PWYW checkout succeeds");

    let form = mock.last_request().form();
    assert!(!form.contains_key("line_items[0][price]"));
    assert_eq!(
        form.get("line_items[0][price_data][currency]")
            .map(String::as_str),
        Some("USD")
    );
    assert_eq!(
        form.get("line_items[0][price_data][product_data][name]")
            .map(String::as_str),
        Some("pro")
    );
    assert_eq!(
        form.get("line_items[0][price_data][unit_amount]")
            .map(String::as_str),
        Some("2750")
    );
    assert_eq!(
        form.get("metadata[pricing_mode]").map(String::as_str),
        Some("pay_what_you_want")
    );
    assert_eq!(session.amount, Money::new(2_750, CurrencyCode::USD));
}

#[tokio::test]
async fn checkout_subscription_copies_metadata_and_positive_trial_only() {
    let mock = MockStripe::start(|_| {
        (
            200,
            checkout_session_json("cs_sub_1", 9_900, "brl").to_string(),
        )
    })
    .await;
    let provider = provider(&mock.base_url);

    let mut request = checkout_request(
        PaymentMethodKind::Card,
        BillingInterval::Monthly,
        Money::new(9_900, CurrencyCode::BRL),
    );
    request.trial_days = Some(14);
    provider
        .create_checkout(request)
        .await
        .expect("subscription checkout with trial succeeds");

    let recorded = mock.last_request();
    assert_eq!(recorded.method, "POST");
    assert_eq!(recorded.path, "/v1/checkout/sessions");
    assert_common_headers(&recorded);
    let idempotency = recorded
        .header("idempotency-key")
        .expect("fresh idempotency key");
    assert!(!idempotency.is_empty());
    let form = recorded.form();
    assert_eq!(form.get("mode").map(String::as_str), Some("subscription"));
    assert_eq!(
        form.get("subscription_data[trial_period_days]")
            .map(String::as_str),
        Some("14")
    );
    assert_eq!(
        form.get("subscription_data[metadata][account_id]")
            .map(String::as_str),
        Some(ACCOUNT_UUID)
    );
    assert_eq!(
        form.get("subscription_data[metadata][plan_key]")
            .map(String::as_str),
        Some("pro")
    );
    assert_eq!(
        form.get("subscription_data[metadata][campaign]")
            .map(String::as_str),
        Some("spring")
    );

    let mut zero_trial = checkout_request(
        PaymentMethodKind::Card,
        BillingInterval::Monthly,
        Money::new(9_900, CurrencyCode::BRL),
    );
    zero_trial.trial_days = Some(0);
    provider
        .create_checkout(zero_trial)
        .await
        .expect("zero trial checkout succeeds");
    let form = mock.last_request().form();
    assert!(!form.contains_key("subscription_data[trial_period_days]"));
}

#[tokio::test]
async fn checkout_pix_brl_sets_expected_fields_and_rejects_non_brl() {
    let mock = MockStripe::start(|_| {
        (
            200,
            checkout_session_json("cs_pix_1", 10_000, "brl").to_string(),
        )
    })
    .await;
    let provider = provider(&mock.base_url);

    let manual = checkout_request(
        PaymentMethodKind::PixManual,
        BillingInterval::OneTime,
        Money::new(10_000, CurrencyCode::BRL),
    );
    provider
        .create_checkout(manual)
        .await
        .expect("Pix manual checkout succeeds");
    let form = mock.last_request().form();
    assert_eq!(
        form.get("payment_method_types[0]").map(String::as_str),
        Some("pix")
    );
    assert_eq!(
        form.get("payment_method_options[pix][expires_after_seconds]")
            .map(String::as_str),
        Some("14400")
    );

    let automatic = checkout_request(
        PaymentMethodKind::PixAutomatico,
        BillingInterval::Monthly,
        Money::new(10_000, CurrencyCode::BRL),
    );
    provider
        .create_checkout(automatic)
        .await
        .expect("Pix automatico checkout succeeds");
    let form = mock.last_request().form();
    assert_eq!(
        form.get("payment_method_types[0]").map(String::as_str),
        Some("pix")
    );
    assert!(!form.contains_key("payment_method_options[pix][expires_after_seconds]"));

    let before = mock.requests().len();
    for method in [
        PaymentMethodKind::PixManual,
        PaymentMethodKind::PixAutomatico,
    ] {
        let request = checkout_request(
            method,
            BillingInterval::OneTime,
            Money::new(10_000, CurrencyCode::USD),
        );
        let error = provider
            .create_checkout(request)
            .await
            .expect_err("non-BRL Pix must be rejected");
        assert!(
            matches!(error, BillingError::InvalidRequest(_)),
            "unexpected error: {error:?}"
        );
    }
    assert_eq!(
        mock.requests().len(),
        before,
        "rejected requests must not hit Stripe"
    );

    let boleto = checkout_request(
        PaymentMethodKind::Boleto,
        BillingInterval::OneTime,
        Money::new(10_000, CurrencyCode::BRL),
    );
    let error = provider
        .create_checkout(boleto)
        .await
        .expect_err("boleto is unsupported");
    assert_eq!(error, BillingError::UnsupportedCapability("boleto"));
}

#[tokio::test]
async fn checkout_tax_id_policy_blocks_prohibited_explicit_tax_id() {
    let mock = MockStripe::start(|_| {
        (
            200,
            checkout_session_json("cs_tax_1", 9_900, "brl").to_string(),
        )
    })
    .await;

    let br_provider = provider(&mock.base_url);
    assert_eq!(
        br_provider.tax_id_policy_for(CountryCode::US),
        TaxIdPolicy::Required
    );
    assert_eq!(
        br_provider.tax_id_policy_for(CountryCode::BR),
        TaxIdPolicy::Optional
    );
    assert_eq!(
        br_provider.tax_id_policy_for(CountryCode::new("GB").expect("GB")),
        TaxIdPolicy::Prohibited
    );

    let mut allowed = checkout_request(
        PaymentMethodKind::Card,
        BillingInterval::OneTime,
        Money::new(9_900, CurrencyCode::BRL),
    );
    allowed.payer = Some(PayerMetadata {
        email: "payer@example.test".to_owned(),
        tax_id: Some("123.456.789-09".to_owned()),
        ..PayerMetadata::default()
    });
    br_provider
        .create_checkout(allowed)
        .await
        .expect("BR merchant allows optional tax_id");

    let gb_config =
        test_config(&mock.base_url).with_merchant_country(CountryCode::new("GB").unwrap());
    let gb_provider = StripeBillingProvider::new(gb_config).expect("valid GB config");
    assert_eq!(
        gb_provider.capabilities().pix_tax_id_policy,
        TaxIdPolicy::Prohibited
    );
    let before = mock.requests().len();
    let mut prohibited = checkout_request(
        PaymentMethodKind::Card,
        BillingInterval::OneTime,
        Money::new(9_900, CurrencyCode::BRL),
    );
    prohibited.payer = Some(PayerMetadata {
        email: "payer@example.test".to_owned(),
        tax_id: Some("123.456.789-09".to_owned()),
        ..PayerMetadata::default()
    });
    let error = gb_provider
        .create_checkout(prohibited)
        .await
        .expect_err("prohibited tax_id must be rejected");
    assert!(
        matches!(error, BillingError::InvalidRequest(_)),
        "unexpected error: {error:?}"
    );
    assert_eq!(mock.requests().len(), before);
}

#[tokio::test]
async fn checkout_rejects_out_of_range_money_before_http() {
    let mock = MockStripe::start(|_| (500, "{}".to_owned())).await;
    let provider = provider(&mock.base_url);

    for amount in [
        Money::new(-1, CurrencyCode::BRL),
        Money::new(MAX_SAFE_MINOR_UNITS + 1, CurrencyCode::BRL),
    ] {
        let request = checkout_request(PaymentMethodKind::Card, BillingInterval::OneTime, amount);
        let error = provider
            .create_checkout(request)
            .await
            .expect_err("out-of-range money must be rejected");
        assert!(matches!(error, BillingError::InvalidRequest(_)));
    }
    assert!(mock.requests().is_empty());
}

// ---------------------------------------------------------------------------
// Portal, cancel, refund
// ---------------------------------------------------------------------------

#[tokio::test]
async fn portal_session_posts_customer_and_return_url() {
    let mock = MockStripe::start(|_| {
        (
            200,
            json!({
                "id": "bps_1",
                "url": "https://billing.stripe.test/portal/bps_1",
                "expires_at": 1_700_014_400_i64
            })
            .to_string(),
        )
    })
    .await;
    let provider = provider(&mock.base_url);

    let session = provider
        .create_portal_session(PortalRequest {
            account_id: account_id(),
            provider_customer_id: "cus_123".to_owned(),
            return_url: "https://app.example.test/billing".to_owned(),
        })
        .await
        .expect("portal session succeeds");

    let recorded = mock.last_request();
    assert_eq!(recorded.method, "POST");
    assert_eq!(recorded.path, "/v1/billing_portal/sessions");
    assert_common_headers(&recorded);
    assert!(
        recorded
            .header("idempotency-key")
            .is_some_and(|key| !key.is_empty())
    );
    let form = recorded.form();
    assert_eq!(form.get("customer").map(String::as_str), Some("cus_123"));
    assert_eq!(
        form.get("return_url").map(String::as_str),
        Some("https://app.example.test/billing")
    );

    assert_eq!(session.url, "https://billing.stripe.test/portal/bps_1");
    assert_eq!(
        session
            .expires_at
            .expect("expires_at")
            .as_timestamp()
            .as_second(),
        1_700_014_400
    );
}

#[tokio::test]
async fn cancel_subscription_uses_delete_immediately_and_post_at_period_end() {
    let mock = MockStripe::start(|request| {
        if request.method == "DELETE" {
            (
                200,
                subscription_json("sub_immediate", "canceled").to_string(),
            )
        } else {
            let mut value = subscription_json("sub_period_end", "active");
            value["cancel_at_period_end"] = json!(true);
            (200, value.to_string())
        }
    })
    .await;
    let provider = provider(&mock.base_url);

    let canceled = provider
        .cancel_subscription(CancelSubscriptionRequest {
            account_id: account_id(),
            provider_subscription_id: "sub_immediate".to_owned(),
            at_period_end: false,
        })
        .await
        .expect("immediate cancel succeeds");
    let recorded = mock.last_request();
    assert_eq!(recorded.method, "DELETE");
    assert_eq!(recorded.path, "/v1/subscriptions/sub_immediate");
    assert_common_headers(&recorded);
    assert!(recorded.body.is_empty());
    assert_eq!(canceled.provider_subscription_id, "sub_immediate");
    assert_eq!(canceled.status, SubscriptionStatus::Canceled);
    assert!(!canceled.cancel_at_period_end);

    let scheduled = provider
        .cancel_subscription(CancelSubscriptionRequest {
            account_id: account_id(),
            provider_subscription_id: "sub_period_end".to_owned(),
            at_period_end: true,
        })
        .await
        .expect("period-end cancel succeeds");
    let recorded = mock.last_request();
    assert_eq!(recorded.method, "POST");
    assert_eq!(recorded.path, "/v1/subscriptions/sub_period_end");
    assert_common_headers(&recorded);
    assert!(
        recorded
            .header("idempotency-key")
            .is_some_and(|key| !key.is_empty())
    );
    assert_eq!(
        recorded
            .form()
            .get("cancel_at_period_end")
            .map(String::as_str),
        Some("true")
    );
    assert_eq!(scheduled.status, SubscriptionStatus::Active);
    assert!(scheduled.cancel_at_period_end);
}

#[tokio::test]
async fn cancel_subscription_encodes_path_segments_and_rejects_relative_ids() {
    let mock =
        MockStripe::start(|_| (200, subscription_json("sub_evil", "canceled").to_string())).await;
    let provider = provider(&mock.base_url);

    provider
        .cancel_subscription(CancelSubscriptionRequest {
            account_id: account_id(),
            provider_subscription_id: "sub_123/evil?x=1".to_owned(),
            at_period_end: false,
        })
        .await
        .expect("encoded id request succeeds");
    let recorded = mock.last_request();
    assert_eq!(recorded.method, "DELETE");
    assert_eq!(recorded.path, "/v1/subscriptions/sub_123%2Fevil%3Fx%3D1");

    let before = mock.requests().len();
    for bad_id in ["", "   ", ".", ".."] {
        let error = provider
            .cancel_subscription(CancelSubscriptionRequest {
                account_id: account_id(),
                provider_subscription_id: bad_id.to_owned(),
                at_period_end: false,
            })
            .await
            .expect_err("relative id must be rejected");
        assert!(
            matches!(error, BillingError::InvalidRequest(_)),
            "unexpected error for {bad_id:?}: {error:?}"
        );
    }
    assert_eq!(mock.requests().len(), before);
}

#[tokio::test]
async fn refund_full_and_partial_send_expected_fields_and_idempotency() {
    let mock = MockStripe::start(|request| {
        let form = request.form();
        if form.contains_key("charge") {
            (
                200,
                json!({
                    "id": "re_full",
                    "object": "refund",
                    "payment_intent": null,
                    "charge": "ch_123",
                    "amount": 9_900_i64,
                    "currency": "brl",
                    "status": "succeeded",
                    "created": 1_700_000_000_i64
                })
                .to_string(),
            )
        } else {
            (
                200,
                json!({
                    "id": "re_partial",
                    "object": "refund",
                    "payment_intent": "pi_123",
                    "charge": null,
                    "amount": 1_500_i64,
                    "currency": "brl",
                    "status": "succeeded",
                    "created": 1_700_000_100_i64
                })
                .to_string(),
            )
        }
    })
    .await;
    let provider = provider(&mock.base_url);

    let partial = provider
        .refund_payment(RefundRequest {
            account_id: account_id(),
            provider_payment_id: "pi_123".to_owned(),
            amount: Some(Money::new(1_500, CurrencyCode::BRL)),
            reason: Some("requested_by_customer".to_owned()),
            idempotency_key: Some("idem-partial".to_owned()),
        })
        .await
        .expect("partial refund succeeds");
    let recorded = mock.last_request();
    assert_eq!(recorded.method, "POST");
    assert_eq!(recorded.path, "/v1/refunds");
    assert_common_headers(&recorded);
    assert_eq!(recorded.header("idempotency-key"), Some("idem-partial"));
    let form = recorded.form();
    assert_eq!(
        form.get("payment_intent").map(String::as_str),
        Some("pi_123")
    );
    assert!(!form.contains_key("charge"));
    assert_eq!(form.get("amount").map(String::as_str), Some("1500"));
    assert_eq!(
        form.get("reason").map(String::as_str),
        Some("requested_by_customer")
    );
    assert_eq!(partial.provider_refund_id, "re_partial");
    assert_eq!(partial.provider_payment_id, "pi_123");
    assert_eq!(partial.amount, Money::new(1_500, CurrencyCode::BRL));
    assert_eq!(partial.status, PaymentStatus::Refunded);
    assert_eq!(partial.raw_status.as_deref(), Some("succeeded"));
    assert_eq!(
        partial
            .created_at
            .expect("created_at")
            .as_timestamp()
            .as_second(),
        1_700_000_100
    );

    let full = provider
        .refund_payment(RefundRequest {
            account_id: account_id(),
            provider_payment_id: "ch_123".to_owned(),
            amount: None,
            reason: None,
            idempotency_key: None,
        })
        .await
        .expect("full refund succeeds");
    let recorded = mock.last_request();
    assert_eq!(recorded.path, "/v1/refunds");
    assert_common_headers(&recorded);
    assert!(
        recorded
            .header("idempotency-key")
            .is_some_and(|key| !key.is_empty())
    );
    let form = recorded.form();
    assert_eq!(form.get("charge").map(String::as_str), Some("ch_123"));
    assert!(!form.contains_key("payment_intent"));
    assert!(!form.contains_key("amount"));
    assert!(!form.contains_key("reason"));
    assert_eq!(full.provider_payment_id, "ch_123");
    assert_eq!(full.amount, Money::new(9_900, CurrencyCode::BRL));
    assert_eq!(full.status, PaymentStatus::Refunded);
}

#[tokio::test]
async fn refund_rejects_non_positive_amount_before_http() {
    let mock = MockStripe::start(|_| (500, "{}".to_owned())).await;
    let provider = provider(&mock.base_url);
    for minor_units in [0, -100] {
        let error = provider
            .refund_payment(RefundRequest {
                account_id: account_id(),
                provider_payment_id: "pi_123".to_owned(),
                amount: Some(Money::new(minor_units, CurrencyCode::BRL)),
                reason: None,
                idempotency_key: None,
            })
            .await
            .expect_err("non-positive refund amount rejected");
        assert!(matches!(error, BillingError::InvalidRequest(_)));
    }
    assert!(mock.requests().is_empty());
}

// ---------------------------------------------------------------------------
// Reconciliation
// ---------------------------------------------------------------------------

#[tokio::test]
async fn reconcile_payment_maps_payment_intent_states_including_processing() {
    let mock = MockStripe::start(|request| {
        let status = if request.path.contains("pi_req") {
            "requires_payment_method"
        } else if request.path.contains("pi_canceled") {
            "canceled"
        } else if request.path.contains("pi_refunded") {
            "succeeded"
        } else {
            "processing"
        };
        let mut value = json!({
            "id": request.path.rsplit('/').next().unwrap_or("pi"),
            "object": "payment_intent",
            "status": status,
            "amount": 10_000_i64,
            "amount_refunded": if request.path.contains("pi_refunded") { 2_500 } else { 0 },
            "currency": "brl",
            "customer": "cus_123",
            "created": 1_700_000_000_i64,
            "metadata": {
                "account_id": ACCOUNT_UUID,
                "correlation_id": "corr-pix"
            }
        });
        if request.path.contains("pi_partial") {
            value["status"] = json!("succeeded");
            value["amount_refunded"] = json!(2_500);
        }
        (200, value.to_string())
    })
    .await;
    let provider = provider(&mock.base_url);

    // Pix Automático's 3-day pre-debit grace keeps the payment in `processing`.
    let processing = provider
        .reconcile_payment("pi_pix_auto")
        .await
        .expect("processing payment reconciles");
    let recorded = mock.last_request();
    assert_eq!(recorded.method, "GET");
    assert_eq!(recorded.path, "/v1/payment_intents/pi_pix_auto");
    assert_common_headers(&recorded);
    assert!(recorded.header("idempotency-key").is_none());
    assert_eq!(processing.provider, BillingProviderId::Stripe);
    assert_eq!(processing.environment, BillingEnvironment::Sandbox);
    assert_eq!(processing.provider_payment_id, "pi_pix_auto");
    assert_eq!(processing.status, PaymentStatus::Processing);
    assert_eq!(processing.amount, Money::new(10_000, CurrencyCode::BRL));
    assert_eq!(processing.refunded_amount, Money::new(0, CurrencyCode::BRL));
    assert_eq!(processing.kind, PaymentKind::OneTime);
    assert_eq!(processing.account_id, Some(account_id()));
    assert_eq!(processing.provider_customer_id.as_deref(), Some("cus_123"));
    assert_eq!(processing.correlation_id.as_deref(), Some("corr-pix"));
    assert_eq!(processing.raw_status.as_deref(), Some("processing"));
    assert_eq!(
        processing
            .provider_updated_at
            .expect("provider_updated_at")
            .as_timestamp()
            .as_second(),
        1_700_000_000
    );

    let pending = provider
        .reconcile_payment("pi_req")
        .await
        .expect("requires_* maps to pending");
    assert_eq!(pending.status, PaymentStatus::Pending);

    let canceled = provider
        .reconcile_payment("pi_canceled")
        .await
        .expect("canceled maps to expired");
    assert_eq!(canceled.status, PaymentStatus::Expired);

    let succeeded = provider
        .reconcile_payment("pi_partial")
        .await
        .expect("succeeded maps to succeeded");
    assert_eq!(succeeded.status, PaymentStatus::Succeeded);
    assert_eq!(
        succeeded.refunded_amount,
        Money::new(2_500, CurrencyCode::BRL)
    );
}

#[tokio::test]
async fn reconcile_payment_from_checkout_session_id_maps_fields() {
    let mock = MockStripe::start(|request| {
        let mut value = json!({
            "id": "cs_123",
            "object": "checkout.session",
            "status": "complete",
            "payment_status": "paid",
            "amount_total": 5_000_i64,
            "currency": "brl",
            "subscription": "sub_123",
            "customer": "cus_9",
            "created": 1_700_000_000_i64,
            "expires_at": 1_700_014_400_i64,
            "metadata": { "account_id": ACCOUNT_UUID }
        });
        if request.path.contains("cs_open") {
            value["id"] = json!("cs_open");
            value["status"] = json!("open");
            value["payment_status"] = json!("unpaid");
            value["subscription"] = Value::Null;
        }
        (200, value.to_string())
    })
    .await;
    let provider = provider(&mock.base_url);

    let payment = provider
        .reconcile_payment("cs_123")
        .await
        .expect("checkout session reconciles");
    let recorded = mock.last_request();
    assert_eq!(recorded.method, "GET");
    assert_eq!(recorded.path, "/v1/checkout/sessions/cs_123");
    assert_common_headers(&recorded);
    assert_eq!(payment.provider_payment_id, "cs_123");
    assert_eq!(payment.status, PaymentStatus::Succeeded);
    assert_eq!(payment.provider_subscription_id.as_deref(), Some("sub_123"));
    assert_eq!(payment.provider_customer_id.as_deref(), Some("cus_9"));
    assert_eq!(payment.kind, PaymentKind::SubscriptionCycle);
    assert_eq!(payment.amount, Money::new(5_000, CurrencyCode::BRL));
    assert_eq!(payment.raw_status.as_deref(), Some("paid"));
    assert_eq!(
        payment
            .expires_at
            .expect("expires_at")
            .as_timestamp()
            .as_second(),
        1_700_014_400
    );
    assert_eq!(payment.account_id, Some(account_id()));

    let open = provider
        .reconcile_payment("cs_open")
        .await
        .expect("open checkout session reconciles");
    assert_eq!(open.status, PaymentStatus::Pending);
    assert_eq!(open.kind, PaymentKind::OneTime);
    assert_eq!(open.raw_status.as_deref(), Some("unpaid"));
}

#[tokio::test]
async fn reconcile_payment_validates_currency_and_safe_money_bounds() {
    let mock = MockStripe::start(|request| {
        let body = if request.path.contains("unsafe") {
            json!({
                "id": "pi_unsafe",
                "status": "succeeded",
                "amount": MAX_SAFE_MINOR_UNITS + 1,
                "currency": "usd"
            })
        } else if request.path.contains("bad_currency") {
            json!({
                "id": "pi_bad_currency",
                "status": "succeeded",
                "amount": 100_i64,
                "currency": "US1"
            })
        } else {
            json!({
                "id": "pi_negative",
                "status": "succeeded",
                "amount": -5_i64,
                "currency": "usd"
            })
        };
        (200, body.to_string())
    })
    .await;
    let provider = provider(&mock.base_url);

    for id in ["pi_unsafe", "pi_bad_currency", "pi_negative"] {
        let error = provider
            .reconcile_payment(id)
            .await
            .expect_err("invalid provider money or currency must be rejected");
        assert!(
            matches!(error, BillingError::Provider { .. }),
            "unexpected error for {id}: {error:?}"
        );
    }
}

#[tokio::test]
async fn reconcile_subscription_maps_all_statuses_and_pix_automatico() {
    let mock = MockStripe::start(|request| {
        let id = request.path.rsplit('/').next().unwrap_or("sub");
        let known = [
            "incomplete",
            "incomplete_expired",
            "trialing",
            "active",
            "past_due",
            "paused",
            "canceled",
            "unpaid",
        ];
        let status = id
            .strip_prefix("sub_")
            .filter(|candidate| known.contains(candidate))
            .unwrap_or("active");
        let mut value = json!({
            "id": id,
            "object": "subscription",
            "customer": "cus_123",
            "status": status,
            "cancel_at_period_end": id == "sub_active",
            "canceled_at": if status == "canceled" { json!(1_700_100_000_i64) } else { Value::Null },
            "created": 1_700_000_000_i64,
            "current_period_start": 1_700_000_000_i64,
            "current_period_end": 1_700_259_200_i64,
            "trial_end": if status == "trialing" { json!(1_700_086_400_i64) } else { Value::Null },
            "metadata": {
                "account_id": ACCOUNT_UUID,
                "plan_key": "pro",
                "payment_method_kind": "pix_automatico"
            },
            "items": {
                "object": "list",
                "data": [{
                    "id": "si_123",
                    "quantity": 2,
                    "price": {
                        "id": "price_pro_monthly",
                        "unit_amount": 4_950_i64,
                        "currency": "brl",
                        "recurring": { "interval": "month", "interval_count": 3 }
                    }
                }]
            }
        });
        if id == "sub_payment_settings_pix" {
            value["metadata"] = json!({});
            value["payment_settings"] = json!({
                "payment_method_types": ["pix"]
            });
            value["items"]["data"][0]["price"]["recurring"] = json!({
                "interval": "month",
                "interval_count": 1
            });
        }
        if id == "sub_card" {
            value["metadata"] = json!({});
            value["payment_settings"] = json!({
                "payment_method_types": ["card"]
            });
        }
        (200, value.to_string())
    })
    .await;
    let provider = provider(&mock.base_url);

    let active = provider
        .reconcile_subscription("sub_active")
        .await
        .expect("active subscription reconciles");
    let recorded = mock.last_request();
    assert_eq!(recorded.method, "GET");
    assert_eq!(recorded.path, "/v1/subscriptions/sub_active");
    assert_common_headers(&recorded);
    assert_eq!(active.provider, BillingProviderId::Stripe);
    assert_eq!(active.environment, BillingEnvironment::Sandbox);
    assert_eq!(active.provider_subscription_id, "sub_active");
    assert_eq!(active.provider_customer_id.as_deref(), Some("cus_123"));
    assert_eq!(active.account_id, Some(account_id()));
    assert_eq!(active.plan_key.as_deref(), Some("pro"));
    assert_eq!(
        active.provider_price_id.as_deref(),
        Some("price_pro_monthly")
    );
    assert_eq!(active.status, SubscriptionStatus::Active);
    assert_eq!(active.payment_method_kind, PaymentMethodKind::PixAutomatico);
    assert_eq!(active.amount, Money::new(9_900, CurrencyCode::BRL));
    assert_eq!(active.interval, BillingInterval::Quarterly);
    assert!(active.cancel_at_period_end);
    assert_eq!(
        active
            .current_period_end
            .expect("current_period_end")
            .as_timestamp()
            .as_second(),
        1_700_259_200
    );
    assert_eq!(
        active
            .provider_updated_at
            .expect("provider_updated_at")
            .as_timestamp()
            .as_second(),
        1_700_000_000
    );
    assert_eq!(active.raw_status.as_deref(), Some("active"));

    let expected = [
        ("incomplete", SubscriptionStatus::Incomplete),
        ("incomplete_expired", SubscriptionStatus::Expired),
        ("trialing", SubscriptionStatus::Trialing),
        ("active", SubscriptionStatus::Active),
        ("past_due", SubscriptionStatus::PastDue),
        ("paused", SubscriptionStatus::Paused),
        ("canceled", SubscriptionStatus::Canceled),
        ("unpaid", SubscriptionStatus::PastDue),
    ];
    for (raw, expected_status) in expected {
        let mapped = provider
            .reconcile_subscription(&format!("sub_{raw}"))
            .await
            .expect("subscription status maps");
        assert_eq!(mapped.status, expected_status, "status {raw}");
    }

    let from_payment_settings = provider
        .reconcile_subscription("sub_payment_settings_pix")
        .await
        .expect("payment_settings pix reconciles");
    assert_eq!(
        from_payment_settings.payment_method_kind,
        PaymentMethodKind::PixAutomatico
    );
    assert_eq!(from_payment_settings.interval, BillingInterval::Monthly);
    assert_eq!(from_payment_settings.plan_key, None);
    assert_eq!(from_payment_settings.account_id, None);

    let card = provider
        .reconcile_subscription("sub_card")
        .await
        .expect("card subscription reconciles");
    assert_eq!(card.payment_method_kind, PaymentMethodKind::Card);
}

// ---------------------------------------------------------------------------
// Errors, config, form encoding, headers
// ---------------------------------------------------------------------------

#[tokio::test]
async fn http_error_status_mapping_and_secret_redaction() {
    let mock = MockStripe::start(|request| {
        if request.path.contains("missing") {
            (
                404,
                json!({"error": {"message": "No such payment_intent: pi_missing"}}).to_string(),
            )
        } else if request.path.contains("rate") {
            (
                429,
                json!({"error": {"message": "rate limited"}}).to_string(),
            )
        } else if request.path.contains("invalid") {
            (
                400,
                json!({"error": {"message": "Invalid request parameter"}}).to_string(),
            )
        } else if request.path.contains("unprocessable") {
            (
                422,
                json!({"error": {"message": "Unprocessable entity"}}).to_string(),
            )
        } else {
            (
                500,
                json!({
                    "error": {
                        "message": format!("upstream exploded for {API_KEY} and {WEBHOOK_SECRET}")
                    }
                })
                .to_string(),
            )
        }
    })
    .await;
    let provider = provider(&mock.base_url);

    let missing = provider
        .reconcile_payment("pi_missing")
        .await
        .expect_err("404 maps to NotFound");
    assert!(
        matches!(missing, BillingError::NotFound(ref message) if message.contains("No such payment_intent")),
        "unexpected: {missing:?}"
    );

    let rate = provider
        .reconcile_payment("pi_rate")
        .await
        .expect_err("429 maps to RateLimited");
    assert_eq!(rate, BillingError::RateLimited);

    let invalid = provider
        .reconcile_payment("pi_invalid")
        .await
        .expect_err("400 maps to InvalidRequest");
    assert!(
        matches!(invalid, BillingError::InvalidRequest(ref message) if message.contains("Invalid request parameter")),
        "unexpected: {invalid:?}"
    );

    let unprocessable = provider
        .reconcile_payment("pi_unprocessable")
        .await
        .expect_err("422 maps to InvalidRequest");
    assert!(matches!(unprocessable, BillingError::InvalidRequest(_)));

    let server = provider
        .reconcile_payment("pi_boom")
        .await
        .expect_err("500 maps to Provider");
    match server {
        BillingError::Provider { status, message } => {
            assert_eq!(status, Some(500));
            assert!(message.contains("[redacted]"), "message: {message}");
            assert!(!message.contains(API_KEY), "leaked api key: {message}");
            assert!(
                !message.contains(WEBHOOK_SECRET),
                "leaked webhook secret: {message}"
            );
        }
        other => panic!("unexpected error: {other:?}"),
    }

    for recorded in mock.requests() {
        assert_common_headers(&recorded);
    }
}

#[test]
fn debug_redacts_secrets_and_config_validates() {
    assert_eq!(DEFAULT_API_BASE_URL, "https://api.stripe.com");
    assert_eq!(DEFAULT_WEBHOOK_TOLERANCE_SECS, 300);
    assert_eq!(DEFAULT_TIMEOUT, Duration::from_secs(30));
    assert_eq!(PINNED_STRIPE_VERSION, "2026-08-26.dahlia");

    let config = StripeConfig::new(API_KEY, WEBHOOK_SECRET, BillingEnvironment::Sandbox);
    let debug = format!("{config:?}");
    assert!(debug.contains("[redacted]"), "{debug}");
    assert!(!debug.contains(API_KEY), "api key leaked: {debug}");
    assert!(
        !debug.contains(WEBHOOK_SECRET),
        "webhook secret leaked: {debug}"
    );
    assert!(
        debug.contains("api_base_url: \"https://api.stripe.com\""),
        "{debug}"
    );
    assert!(
        debug.contains("api_version: \"2026-08-26.dahlia\""),
        "{debug}"
    );
    assert!(debug.contains("merchant_country"), "{debug}");

    let empty = StripeConfig::default();
    let debug = format!("{empty:?}");
    assert!(debug.contains("api_key: \"\""), "{debug}");
    assert!(debug.contains("webhook_secret: \"\""), "{debug}");
    assert!(!debug.contains("[redacted]"), "{debug}");

    assert!(
        StripeConfig::new("", WEBHOOK_SECRET, BillingEnvironment::Sandbox)
            .validate()
            .is_err()
    );
    assert!(
        StripeConfig::new("   ", WEBHOOK_SECRET, BillingEnvironment::Sandbox)
            .validate()
            .is_err()
    );
    assert!(
        StripeConfig::new(API_KEY, WEBHOOK_SECRET, BillingEnvironment::Sandbox)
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
            StripeConfig::new(API_KEY, WEBHOOK_SECRET, BillingEnvironment::Sandbox)
                .with_api_base_url(bad_url)
                .validate()
                .is_err(),
            "base url `{bad_url}` must be rejected"
        );
        assert!(
            StripeBillingProvider::new(
                StripeConfig::new(API_KEY, WEBHOOK_SECRET, BillingEnvironment::Sandbox)
                    .with_api_base_url(bad_url)
            )
            .is_err(),
            "provider must reject base url `{bad_url}`"
        );
    }
    assert!(
        StripeConfig::new(API_KEY, WEBHOOK_SECRET, BillingEnvironment::Sandbox)
            .with_api_version(" ")
            .validate()
            .is_err()
    );
    assert!(
        StripeConfig::new(API_KEY, WEBHOOK_SECRET, BillingEnvironment::Sandbox)
            .with_timeout(Duration::ZERO)
            .validate()
            .is_err()
    );
    assert!(
        StripeConfig::new(API_KEY, WEBHOOK_SECRET, BillingEnvironment::Sandbox)
            .validate()
            .is_ok()
    );
    assert!(
        StripeBillingProvider::new(StripeConfig::new(
            "",
            WEBHOOK_SECRET,
            BillingEnvironment::Sandbox
        ))
        .is_err()
    );

    let provider = StripeBillingProvider::new(config).expect("valid config");
    let debug = format!("{provider:?}");
    assert!(debug.contains("[redacted]"), "{debug}");
    assert!(!debug.contains(API_KEY), "api key leaked: {debug}");
    assert!(
        !debug.contains(WEBHOOK_SECRET),
        "webhook secret leaked: {debug}"
    );
    assert_eq!(provider.id(), BillingProviderId::Stripe);
    assert_eq!(provider.environment(), BillingEnvironment::Sandbox);
    assert_eq!(provider.config().api_version, PINNED_STRIPE_VERSION);

    let capabilities = provider.capabilities();
    assert!(capabilities.one_time_checkout);
    assert!(capabilities.hosted_checkout);
    assert!(capabilities.embedded_or_qr_checkout);
    assert!(capabilities.recurring_card);
    assert!(capabilities.pix_one_time);
    assert!(capabilities.pix_automatico);
    assert!(!capabilities.pix_manual_rebilling);
    assert!(capabilities.free_trials);
    assert!(capabilities.coupons);
    assert!(capabilities.seat_quantity_pricing);
    assert!(capabilities.metered_usage_billing);
    assert!(!capabilities.prepaid_credits);
    assert!(capabilities.customer_portal);
    assert!(capabilities.partial_refunds);
    assert!(capabilities.refunds_subscription_charges);
    assert!(capabilities.cancel_at_period_end);
    assert!(capabilities.mid_cycle_plan_change);
    assert!(!capabilities.is_merchant_of_record);
    assert_eq!(capabilities.pix_tax_id_policy, TaxIdPolicy::Optional);
    assert!(capabilities.webhook_has_timestamp);
}

#[test]
fn form_flattening_is_deterministic_and_urlencodes() {
    let fields = vec![
        ("mode".to_owned(), FormValue::from("subscription")),
        (
            "items".to_owned(),
            FormValue::array([FormValue::object([
                ("price".to_owned(), FormValue::from("price_1")),
                ("quantity".to_owned(), FormValue::from(2_i64)),
            ])]),
        ),
        (
            "nested".to_owned(),
            FormValue::object([
                ("empty".to_owned(), FormValue::Object(BTreeMap::new())),
                ("key".to_owned(), FormValue::from("a b&c=d%")),
            ]),
        ),
    ];

    let pairs = flatten_form_pairs(&fields);
    assert_eq!(
        pairs,
        vec![
            ("mode".to_owned(), "subscription".to_owned()),
            ("items[0][price]".to_owned(), "price_1".to_owned()),
            ("items[0][quantity]".to_owned(), "2".to_owned()),
            ("nested[key]".to_owned(), "a b&c=d%".to_owned()),
        ]
    );
    assert_eq!(
        pairs,
        flatten_form_pairs(&fields),
        "flattening is deterministic"
    );

    let encoded = encode_form_body(&[
        ("a b".to_owned(), "x+y&z=1".to_owned()),
        ("items[0][price]".to_owned(), "price_1".to_owned()),
    ]);
    assert_eq!(
        String::from_utf8(encoded.clone()).unwrap(),
        "a+b=x%2By%26z%3D1&items%5B0%5D%5Bprice%5D=price_1"
    );
    let decoded = decode_form_body(&encoded);
    assert_eq!(decoded.get("a b").map(String::as_str), Some("x+y&z=1"));
    assert_eq!(
        decoded.get("items[0][price]").map(String::as_str),
        Some("price_1")
    );

    let json_object = json!({
        "mode": "payment",
        "items": [{ "price": "price_1" }],
        "metadata": { "account_id": ACCOUNT_UUID }
    });
    let map = json_object.as_object().expect("object");
    let flat = flatten_json_object(map).expect("json object flattens");
    assert_eq!(
        flat,
        vec![
            ("items[0][price]".to_owned(), "price_1".to_owned()),
            ("metadata[account_id]".to_owned(), ACCOUNT_UUID.to_owned()),
            ("mode".to_owned(), "payment".to_owned()),
        ]
    );
    assert!(flatten_json_object(json!({"amount": 1.5}).as_object().unwrap()).is_err());
    assert!(flatten_json_object(json!({"amount": null}).as_object().unwrap()).is_err());
}

#[test]
fn path_segment_encoding_escapes_delimiters_and_rejects_relative_ids() {
    assert_eq!(
        encode_path_segment("sub_123/evil?x=1 #%"),
        "sub_123%2Fevil%3Fx%3D1%20%23%25"
    );
    assert_eq!(encode_path_segment_checked("sub_ok").unwrap(), "sub_ok");
    for bad in ["", "   ", ".", ".."] {
        let error = validate_path_segment(bad).expect_err("relative id rejected");
        assert!(matches!(error, BillingError::InvalidRequest(_)));
        assert!(matches!(
            encode_path_segment_checked(bad),
            Err(BillingError::InvalidRequest(_))
        ));
    }
}

// ---------------------------------------------------------------------------
// Webhooks
// ---------------------------------------------------------------------------

fn sign_payload(secret: &str, timestamp: i64, body: &[u8]) -> String {
    let mut mac = Hmac::<Sha256>::new_from_slice(secret.as_bytes()).expect("hmac accepts any key");
    mac.update(format!("{timestamp}.").as_bytes());
    mac.update(body);
    hex::encode(mac.finalize().into_bytes())
}

fn webhook_headers(signature_header: &str) -> HeaderMap {
    let mut headers = HeaderMap::new();
    headers.insert(
        "stripe-signature",
        HeaderValue::from_str(signature_header).expect("valid header value"),
    );
    headers
}

fn signed_headers(secret: &str, timestamp: i64, body: &[u8]) -> HeaderMap {
    let signature = sign_payload(secret, timestamp, body);
    webhook_headers(&format!("t={timestamp},v1={signature}"))
}

fn webhook_body(livemode: bool, event_id: &str) -> Vec<u8> {
    json!({
        "id": event_id,
        "object": "event",
        "type": "checkout.session.completed",
        "created": 1_700_000_000_i64,
        "livemode": livemode,
        "data": {
            "object": {
                "id": "cs_webhook_1",
                "object": "checkout.session",
                "status": "paid",
                "amount_total": 5_000_i64,
                "currency": "brl"
            }
        }
    })
    .to_string()
    .into_bytes()
}

#[test]
fn webhook_valid_signature_builds_canonical_dedup_event() {
    let body = webhook_body(false, "evt_123");
    let timestamp = 1_700_000_000_i64;
    let now = timestamp + 100;
    let headers = signed_headers(WEBHOOK_SECRET, timestamp, &body);

    let event = verify_stripe_webhook_at(
        &headers,
        &body,
        WEBHOOK_SECRET,
        BillingEnvironment::Sandbox,
        300,
        now,
    )
    .expect("valid webhook verifies");

    assert_eq!(event.provider, BillingProviderId::Stripe);
    assert_eq!(event.environment, BillingEnvironment::Sandbox);
    assert_eq!(event.provider_event_id.as_deref(), Some("evt_123"));
    assert_eq!(event.event_type, "checkout.session.completed");
    assert_eq!(event.entity_external_id.as_deref(), Some("cs_webhook_1"));
    assert_eq!(event.entity_status.as_deref(), Some("paid"));
    let occurred_at = event.event_occurred_at.expect("event_occurred_at");
    assert_eq!(occurred_at.as_timestamp().as_second(), timestamp);
    assert_eq!(
        event.dedup_key,
        compute_webhook_dedup_key(
            BillingProviderId::Stripe,
            BillingEnvironment::Sandbox,
            "checkout.session.completed",
            Some("cs_webhook_1"),
            Some("paid"),
            Some(occurred_at),
        )
    );
    assert_eq!(event.dedup_key.len(), 64);
    assert_eq!(event.payload_hash, compute_payload_sha256(&body));
    assert_eq!(event.payload_hash.len(), 64);

    // Reformatting the body changes the audit hash but not the dedup key.
    let reformatted =
        serde_json::to_string_pretty(&serde_json::from_slice::<Value>(&body).unwrap())
            .unwrap()
            .into_bytes();
    let reformatted_headers = signed_headers(WEBHOOK_SECRET, timestamp, &reformatted);
    let reformatted_event = verify_stripe_webhook_at(
        &reformatted_headers,
        &reformatted,
        WEBHOOK_SECRET,
        BillingEnvironment::Sandbox,
        300,
        now,
    )
    .expect("reformatted webhook verifies");
    assert_eq!(event.dedup_key, reformatted_event.dedup_key);
    assert_ne!(event.payload_hash, reformatted_event.payload_hash);
}

#[tokio::test]
async fn webhook_provider_method_uses_current_clock_and_missing_secret_fails_closed() {
    let provider = provider("http://127.0.0.1:1");
    let body = webhook_body(false, "evt_now");
    let now = jiff::Timestamp::now().as_second();
    let headers = signed_headers(WEBHOOK_SECRET, now, &body);
    let event = provider
        .verify_webhook(&headers, &body)
        .await
        .expect("fresh webhook verifies through the trait method");
    assert_eq!(event.provider_event_id.as_deref(), Some("evt_now"));

    let expired_headers = signed_headers(WEBHOOK_SECRET, now - 1_000, &body);
    assert_eq!(
        provider.verify_webhook(&expired_headers, &body).await,
        Err(WebhookError::ExpiredTimestamp)
    );

    let no_secret =
        StripeBillingProvider::new(StripeConfig::new(API_KEY, "", BillingEnvironment::Sandbox))
            .expect("empty webhook secret is allowed at construction");
    let headers = signed_headers("", now, &body);
    assert_eq!(
        no_secret.verify_webhook(&headers, &body).await,
        Err(WebhookError::MissingSecret)
    );
}

#[test]
fn webhook_missing_or_blank_secret_always_fails_closed() {
    let body = webhook_body(false, "evt_1");
    let now = 1_700_000_100;
    let timestamp = 1_700_000_000;
    let empty_headers = HeaderMap::new();
    assert_eq!(
        verify_stripe_webhook_at(
            &empty_headers,
            &body,
            "",
            BillingEnvironment::Sandbox,
            300,
            now
        ),
        Err(WebhookError::MissingSecret)
    );
    assert_eq!(
        verify_stripe_webhook_at(
            &empty_headers,
            &body,
            "   ",
            BillingEnvironment::Sandbox,
            300,
            now
        ),
        Err(WebhookError::MissingSecret)
    );
    let headers = signed_headers("", timestamp, &body);
    assert_eq!(
        verify_stripe_webhook_at(&headers, &body, "", BillingEnvironment::Sandbox, 300, now),
        Err(WebhookError::MissingSecret)
    );
}

#[test]
fn webhook_rejects_malformed_and_fail_open_signature_headers() {
    let body = webhook_body(false, "evt_1");
    let timestamp = 1_700_000_000_i64;
    let now = timestamp + 10;
    let good = sign_payload(WEBHOOK_SECRET, timestamp, &body);

    let assert_invalid = |headers: &HeaderMap, raw_body: &[u8]| {
        assert_eq!(
            verify_stripe_webhook_at(
                headers,
                raw_body,
                WEBHOOK_SECRET,
                BillingEnvironment::Sandbox,
                300,
                now
            ),
            Err(WebhookError::InvalidSignature)
        );
    };

    assert_invalid(&HeaderMap::new(), &body);

    let mut duplicate_headers = HeaderMap::new();
    duplicate_headers.insert(
        "stripe-signature",
        HeaderValue::from_str(&format!("t={timestamp},v1={good}")).unwrap(),
    );
    duplicate_headers.append(
        "stripe-signature",
        HeaderValue::from_str(&format!("t={timestamp},v1={good}")).unwrap(),
    );
    assert_invalid(&duplicate_headers, &body);

    let invalid_headers = [
        String::new(),
        format!("t={timestamp}"),
        format!("t={timestamp},v1="),
        format!("t={timestamp},v1"),
        format!("t=abc,v1={good}"),
        format!("t=-1,v1={good}"),
        format!("t=+1,v1={good}"),
        format!("t={timestamp},v1=deadbeef"),
        format!("v1={good}"),
        format!("t={timestamp},v1={good},t={timestamp}"),
        format!("t={},t={timestamp},v1={good}", timestamp - 1),
        format!("t={timestamp},v1={good},garbage"),
        format!("t={timestamp},foo=bar,v1={good}"),
        format!("t={timestamp},v1={good};"),
        format!("t={timestamp},=v1{good}"),
    ];
    for header in invalid_headers {
        assert_invalid(&webhook_headers(&header), &body);
    }

    // Duplicate t= is rejected even when the first timestamp signs a valid body.
    let good_earlier = sign_payload(WEBHOOK_SECRET, timestamp - 1, &body);
    assert_invalid(
        &webhook_headers(&format!("t={},t={timestamp},v1={good}", timestamp - 1)),
        &body,
    );
    let _ = good_earlier;

    // Tampered body with a valid signature for the original body.
    let mut tampered = body.clone();
    tampered.extend_from_slice(b" ");
    assert_invalid(&signed_headers(WEBHOOK_SECRET, timestamp, &body), &tampered);

    // Wrong signing secret.
    let wrong_secret_headers = signed_headers("whsec_other", timestamp, &body);
    assert_invalid(&wrong_secret_headers, &body);

    // Non-UTF-8 header bytes are rejected.
    let mut binary_headers = HeaderMap::new();
    binary_headers.insert(
        "stripe-signature",
        HeaderValue::from_bytes(b"t=1700000000,v1=\x80\x81").expect("obs-text header"),
    );
    assert_invalid(&binary_headers, &body);
}

#[test]
fn webhook_multi_v1_rotation_checks_every_candidate() {
    let body = webhook_body(false, "evt_rotation");
    let timestamp = 1_700_000_000_i64;
    let now = timestamp + 10;
    let good = sign_payload(WEBHOOK_SECRET, timestamp, &body);
    let wrong_same_length = sign_payload("whsec_rotated_old", timestamp, &body);

    let verify = |header: &str| {
        verify_stripe_webhook_at(
            &webhook_headers(header),
            &body,
            WEBHOOK_SECRET,
            BillingEnvironment::Sandbox,
            300,
            now,
        )
    };

    assert!(verify(&format!("t={timestamp},v1={wrong_same_length},v1={good}")).is_ok());
    assert!(verify(&format!("t={timestamp},v1={good},v1={wrong_same_length}")).is_ok());
    assert!(verify(&format!("t={timestamp},v1=zzzz,v1={good}")).is_ok());
    assert!(verify(&format!("t={timestamp},v1={good},v1=zzzz")).is_ok());
    assert!(verify(&format!("t={timestamp},v1=abcd,v1={good}")).is_ok());
    assert_eq!(
        verify(&format!("t={timestamp},v1={wrong_same_length},v1=zzzz")),
        Err(WebhookError::InvalidSignature)
    );
}

#[test]
fn webhook_timestamp_tolerance_is_positive_and_bounded() {
    let body = webhook_body(false, "evt_time");
    let timestamp = 1_700_000_000_i64;

    let verify = |now: i64, tolerance: i64| {
        verify_stripe_webhook_at(
            &signed_headers(WEBHOOK_SECRET, timestamp, &body),
            &body,
            WEBHOOK_SECRET,
            BillingEnvironment::Sandbox,
            tolerance,
            now,
        )
    };

    assert!(verify(timestamp, 300).is_ok());
    assert!(verify(timestamp + 300, 300).is_ok());
    assert!(verify(timestamp - 300, 300).is_ok());
    assert_eq!(
        verify(timestamp + 301, 300),
        Err(WebhookError::ExpiredTimestamp)
    );
    assert_eq!(
        verify(timestamp - 301, 300),
        Err(WebhookError::ExpiredTimestamp)
    );
    assert_eq!(verify(timestamp, 0), Err(WebhookError::ExpiredTimestamp));
    assert_eq!(verify(timestamp, -10), Err(WebhookError::ExpiredTimestamp));

    // Signature verification runs before timestamp validation.
    let mut tampered = body.clone();
    tampered.push(b' ');
    assert_eq!(
        verify_stripe_webhook_at(
            &signed_headers(WEBHOOK_SECRET, timestamp, &body),
            &tampered,
            WEBHOOK_SECRET,
            BillingEnvironment::Sandbox,
            300,
            timestamp + 10_000,
        ),
        Err(WebhookError::InvalidSignature)
    );
}

#[test]
fn webhook_environment_and_payload_validation() {
    let timestamp = 1_700_000_000_i64;
    let now = timestamp + 10;

    let verify = |body: &[u8], env: BillingEnvironment| {
        verify_stripe_webhook_at(
            &signed_headers(WEBHOOK_SECRET, timestamp, body),
            body,
            WEBHOOK_SECRET,
            env,
            300,
            now,
        )
    };

    let live_body = webhook_body(true, "evt_live");
    assert_eq!(
        verify(&live_body, BillingEnvironment::Sandbox),
        Err(WebhookError::EnvironmentMismatch)
    );
    assert!(
        verify(&live_body, BillingEnvironment::Live)
            .expect("live payload matches live adapter")
            .environment
            == BillingEnvironment::Live
    );

    let sandbox_body = webhook_body(false, "evt_sandbox");
    assert_eq!(
        verify(&sandbox_body, BillingEnvironment::Live),
        Err(WebhookError::EnvironmentMismatch)
    );

    let malformed = verify(b"not json", BillingEnvironment::Sandbox);
    assert!(matches!(malformed, Err(WebhookError::MalformedPayload(_))));

    let missing_fields = [
        json!({}),
        json!({"id": "evt_1"}),
        json!({
            "id": "",
            "type": "checkout.session.completed",
            "created": timestamp,
            "livemode": false,
            "data": {"object": {"id": "cs_1"}}
        }),
        json!({
            "id": "evt_1",
            "type": "",
            "created": timestamp,
            "livemode": false,
            "data": {"object": {"id": "cs_1"}}
        }),
        json!({
            "id": "evt_1",
            "type": "checkout.session.completed",
            "created": "not-an-integer",
            "livemode": false,
            "data": {"object": {"id": "cs_1"}}
        }),
        json!({
            "id": "evt_1",
            "type": "checkout.session.completed",
            "created": timestamp,
            "livemode": false,
            "data": {"object": {"status": "paid"}}
        }),
        json!({
            "id": "evt_1",
            "type": "checkout.session.completed",
            "created": timestamp,
            "livemode": false,
            "data": {"object": {"id": "cs_1", "status": 7}}
        }),
        json!({
            "id": "evt_1",
            "type": "checkout.session.completed",
            "created": timestamp,
            "livemode": false,
            "data": {}
        }),
    ];
    for payload in missing_fields {
        let body = payload.to_string().into_bytes();
        let result = verify(&body, BillingEnvironment::Sandbox);
        assert!(
            matches!(result, Err(WebhookError::MalformedPayload(_))),
            "payload {payload} gave {result:?}"
        );
    }

    let without_status = json!({
        "id": "evt_no_status",
        "type": "customer.created",
        "created": timestamp,
        "livemode": false,
        "data": {"object": {"id": "cus_1"}}
    })
    .to_string()
    .into_bytes();
    let event = verify(&without_status, BillingEnvironment::Sandbox).expect("status is optional");
    assert_eq!(event.entity_external_id.as_deref(), Some("cus_1"));
    assert_eq!(event.entity_status, None);
}

#[tokio::test]
async fn refund_checkout_session_id_resolves_payment_intent_before_refund() {
    let mock = MockStripe::start(|request| {
        if request.method == "GET" && request.path == "/v1/checkout/sessions/cs_abc" {
            (
                200,
                json!({
                    "id": "cs_abc",
                    "object": "checkout.session",
                    "payment_intent": "pi_from_session"
                })
                .to_string(),
            )
        } else if request.method == "POST" && request.path == "/v1/refunds" {
            (
                200,
                json!({
                    "id": "re_cs",
                    "object": "refund",
                    "payment_intent": "pi_from_session",
                    "charge": null,
                    "amount": 9_900_i64,
                    "currency": "brl",
                    "status": "succeeded",
                    "created": 1_700_000_000_i64
                })
                .to_string(),
            )
        } else {
            (500, "{}".to_owned())
        }
    })
    .await;
    let provider = provider(&mock.base_url);
    let refund = provider
        .refund_payment(RefundRequest {
            account_id: account_id(),
            provider_payment_id: "cs_abc".to_owned(),
            amount: None,
            reason: None,
            idempotency_key: Some("idem-cs".to_owned()),
        })
        .await
        .expect("cs_ refund succeeds via payment_intent");
    assert_eq!(refund.provider_refund_id, "re_cs");
    assert_eq!(refund.status, PaymentStatus::Refunded);
    assert_eq!(refund.amount, Money::new(9_900, CurrencyCode::BRL));

    let requests = mock.requests();
    assert_eq!(requests.len(), 2);
    assert_eq!(requests[0].method, "GET");
    assert_eq!(requests[0].path, "/v1/checkout/sessions/cs_abc");
    assert_common_headers(&requests[0]);
    assert_eq!(requests[1].method, "POST");
    assert_eq!(requests[1].path, "/v1/refunds");
    assert_common_headers(&requests[1]);
    assert_eq!(requests[1].header("idempotency-key"), Some("idem-cs"));
    let form = requests[1].form();
    assert_eq!(
        form.get("payment_intent").map(String::as_str),
        Some("pi_from_session")
    );
    assert!(!form.contains_key("charge"));
    assert!(
        !requests
            .iter()
            .any(|request| request.form().values().any(|v| v == "cs_abc")),
        "cs_ id must never be forwarded to /v1/refunds"
    );
}

#[tokio::test]
async fn refund_checkout_session_without_payment_intent_fails_before_refund() {
    let mock = MockStripe::start(|request| {
        if request.method == "GET" && request.path == "/v1/checkout/sessions/cs_nopi" {
            (
                200,
                json!({
                    "id": "cs_nopi",
                    "object": "checkout.session",
                    "payment_intent": null
                })
                .to_string(),
            )
        } else {
            (500, "{}".to_owned())
        }
    })
    .await;
    let provider = provider(&mock.base_url);
    let error = provider
        .refund_payment(RefundRequest {
            account_id: account_id(),
            provider_payment_id: "cs_nopi".to_owned(),
            amount: None,
            reason: None,
            idempotency_key: None,
        })
        .await
        .expect_err("session without payment_intent");
    assert!(
        matches!(error, BillingError::InvalidRequest(ref message) if message.contains("payment_intent")),
        "unexpected error: {error:?}"
    );
    let requests = mock.requests();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].path, "/v1/checkout/sessions/cs_nopi");
}

#[tokio::test]
async fn reconcile_payment_accepts_charge_prefix_and_rejects_unknown_prefixes() {
    let mock = MockStripe::start(|request| {
        if request.method == "GET" && request.path == "/v1/charges/ch_123" {
            (
                200,
                json!({
                    "id": "ch_123",
                    "object": "charge",
                    "status": "succeeded",
                    "amount": 9_900_i64,
                    "amount_refunded": 0,
                    "currency": "brl",
                    "customer": "cus_123",
                    "paid_at": 1_700_000_000_i64,
                    "created": 1_700_000_000_i64
                })
                .to_string(),
            )
        } else {
            (500, "{}".to_owned())
        }
    })
    .await;
    let provider = provider(&mock.base_url);

    let payment = provider
        .reconcile_payment("ch_123")
        .await
        .expect("charge reconciliation");
    assert_eq!(payment.provider_payment_id, "ch_123");
    assert_eq!(payment.status, PaymentStatus::Succeeded);
    assert_eq!(payment.amount, Money::new(9_900, CurrencyCode::BRL));
    assert_eq!(payment.provider_customer_id.as_deref(), Some("cus_123"));
    let requests = mock.requests();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].method, "GET");
    assert_eq!(requests[0].path, "/v1/charges/ch_123");

    let before = mock.requests().len();
    let err = provider
        .reconcile_payment("sub_123")
        .await
        .expect_err("unknown reconcile prefix");
    assert!(
        matches!(err, BillingError::InvalidRequest(ref message) if message.contains("must start with")),
        "unexpected: {err:?}"
    );
    let err = provider
        .refund_payment(RefundRequest {
            account_id: account_id(),
            provider_payment_id: "foo_123".to_owned(),
            amount: None,
            reason: None,
            idempotency_key: None,
        })
        .await
        .expect_err("unknown refund prefix");
    assert!(
        matches!(err, BillingError::InvalidRequest(ref message) if message.contains("must start with")),
        "unexpected: {err:?}"
    );
    assert_eq!(mock.requests().len(), before);
}

#[tokio::test]
async fn us_merchant_pix_checkout_requires_tax_id_before_http() {
    let mock = MockStripe::start(|_| {
        (
            200,
            checkout_session_json("cs_us_pix", 10_000, "brl").to_string(),
        )
    })
    .await;
    let us_provider = StripeBillingProvider::new(
        test_config(&mock.base_url).with_merchant_country(CountryCode::US),
    )
    .expect("valid US config");

    for method in [
        PaymentMethodKind::PixManual,
        PaymentMethodKind::PixAutomatico,
    ] {
        let request = checkout_request(
            method,
            BillingInterval::Monthly,
            Money::new(10_000, CurrencyCode::BRL),
        );
        let before = mock.requests().len();
        let err = us_provider
            .create_checkout(request)
            .await
            .expect_err("US Pix without tax_id must be rejected");
        assert!(
            matches!(err, BillingError::InvalidRequest(ref message) if message.contains("tax_id")),
            "unexpected: {err:?}"
        );
        assert_eq!(mock.requests().len(), before);
    }

    let mut allowed = checkout_request(
        PaymentMethodKind::PixManual,
        BillingInterval::OneTime,
        Money::new(10_000, CurrencyCode::BRL),
    );
    allowed.payer = Some(PayerMetadata {
        email: "payer@example.test".to_owned(),
        tax_id: Some("123-45-6789".to_owned()),
        ..PayerMetadata::default()
    });
    us_provider
        .create_checkout(allowed)
        .await
        .expect("US Pix with tax_id succeeds");
}

#[tokio::test]
async fn inline_subscription_price_data_includes_recurring_interval() {
    let mock = MockStripe::start(|_| {
        (
            200,
            checkout_session_json("cs_inline_sub", 9_900, "brl").to_string(),
        )
    })
    .await;
    let provider = provider(&mock.base_url);

    let mut monthly = checkout_request(
        PaymentMethodKind::Card,
        BillingInterval::Monthly,
        Money::new(9_900, CurrencyCode::BRL),
    );
    monthly.provider_price_id = String::new();
    provider
        .create_checkout(monthly)
        .await
        .expect("monthly inline");
    let form = mock.last_request().form();
    assert_eq!(
        form.get("line_items[0][price_data][recurring][interval]")
            .map(String::as_str),
        Some("month")
    );
    assert!(!form.contains_key("line_items[0][price_data][recurring][interval_count]"));

    let mut quarterly = checkout_request(
        PaymentMethodKind::Card,
        BillingInterval::Quarterly,
        Money::new(9_900, CurrencyCode::BRL),
    );
    quarterly.provider_price_id = "  ".to_owned();
    provider
        .create_checkout(quarterly)
        .await
        .expect("quarterly inline");
    let form = mock.last_request().form();
    assert_eq!(
        form.get("line_items[0][price_data][recurring][interval]")
            .map(String::as_str),
        Some("month")
    );
    assert_eq!(
        form.get("line_items[0][price_data][recurring][interval_count]")
            .map(String::as_str),
        Some("3")
    );

    let mut one_time = checkout_request(
        PaymentMethodKind::Card,
        BillingInterval::OneTime,
        Money::new(9_900, CurrencyCode::BRL),
    );
    one_time.provider_price_id = String::new();
    provider
        .create_checkout(one_time)
        .await
        .expect("one-time inline");
    let form = mock.last_request().form();
    assert!(
        form.keys()
            .all(|key| !key.contains("[price_data][recurring]")),
        "one-time inline price_data must not carry recurring fields"
    );
}

#[tokio::test]
async fn reconcile_subscription_requires_explicit_currency() {
    let mock = MockStripe::start(|_| {
        let mut value = subscription_json("sub_nocur", "active");
        value.as_object_mut().expect("object").remove("currency");
        value["items"]["data"][0]["price"]
            .as_object_mut()
            .expect("price object")
            .remove("currency");
        (200, value.to_string())
    })
    .await;
    let provider = provider(&mock.base_url);
    let error = provider
        .reconcile_subscription("sub_nocur")
        .await
        .expect_err("missing currency must be rejected");
    match error {
        BillingError::Provider { message, .. } => {
            assert!(message.contains("missing its currency"), "{message}");
        }
        other => panic!("unexpected error: {other:?}"),
    }
}

#[tokio::test]
async fn secret_straddling_error_truncation_boundary_is_redacted_before_truncating() {
    let raw = format!("{}{}", "x".repeat(505), API_KEY);
    let mock = MockStripe::start(move |_| (500, raw.clone())).await;
    let provider = provider(&mock.base_url);
    let error = provider
        .reconcile_payment("pi_boom")
        .await
        .expect_err("server error");
    match error {
        BillingError::Provider { status, message } => {
            assert_eq!(status, Some(500));
            assert!(message.contains("[redact"), "message: {message}");
            assert!(!message.contains("sk_t"), "leaked secret prefix: {message}");
            assert!(!message.contains(API_KEY), "leaked full secret: {message}");
            assert_eq!(message.chars().count(), 512);
        }
        other => panic!("unexpected error: {other:?}"),
    }
}
