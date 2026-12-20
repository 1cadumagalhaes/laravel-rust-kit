use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::extract::State;
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::response::IntoResponse;
use axum::{Json, Router};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use hmac::{Hmac, KeyInit, Mac};
use kit_billing_abacatepay::{
    AbacateCustomerInput, AbacatePayBillingProvider, AbacatePayConfig, WEBHOOK_SECRET_HEADER,
    WEBHOOK_SIGNATURE_HEADER, normalize_and_validate_tax_id, verify_webhook,
};
use kit_core::billing::{
    BillingEnvironment, BillingError, BillingInterval, BillingProvider, BillingProviderId,
    BillingWebhookEvent, CancelSubscriptionRequest, CountryCode, CreateCheckoutRequest,
    CurrencyCode, Money, PayerMetadata, PaymentKind, PaymentMethodKind, PaymentStatus,
    PortalRequest, ProviderCapabilities, RefundRequest, SubscriptionStatus, TaxIdPolicy,
    WebhookError,
};
use kit_core::tenancy::AccountId;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

const API_KEY: &str = "ak_test_secret_key_123";
const WEBHOOK_SECRET: &str = "whsec_origin_secret_456";
const WEBHOOK_PUBLIC_KEY: &str = "whpub_global_key_789";
const ACCOUNT_ID: &str = "0190a5b0-0000-7000-8000-000000000001";

type Responder = Arc<dyn Fn(&RecordedRequest) -> (StatusCode, Value) + Send + Sync>;

#[derive(Clone, Debug)]
struct RecordedRequest {
    method: String,
    path: String,
    query: Option<String>,
    authorization: Option<String>,
    body: Value,
}

#[derive(Clone)]
struct AppState {
    responder: Responder,
    requests: Arc<Mutex<Vec<RecordedRequest>>>,
}

async fn handle(
    State(state): State<AppState>,
    request: axum::extract::Request,
) -> impl IntoResponse {
    let method = request.method().to_string();
    let uri = request.uri().clone();
    let authorization = request
        .headers()
        .get("authorization")
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned);
    let body_bytes = axum::body::to_bytes(request.into_body(), 1_048_576)
        .await
        .unwrap_or_default();
    let body = serde_json::from_slice::<Value>(&body_bytes).unwrap_or(Value::Null);
    let recorded = RecordedRequest {
        method,
        path: uri.path().to_owned(),
        query: uri.query().map(str::to_owned),
        authorization,
        body,
    };
    state
        .requests
        .lock()
        .expect("mock requests mutex")
        .push(recorded.clone());
    let (status, json) = (state.responder)(&recorded);
    (status, Json(json))
}

struct MockServer {
    base_url: String,
    requests: Arc<Mutex<Vec<RecordedRequest>>>,
    shutdown: Option<tokio::sync::oneshot::Sender<()>>,
}

impl MockServer {
    async fn start<F>(responder: F) -> Self
    where
        F: Fn(&RecordedRequest) -> (StatusCode, Value) + Send + Sync + 'static,
    {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind mock listener");
        let addr = listener.local_addr().expect("mock local_addr");
        let requests = Arc::new(Mutex::new(Vec::new()));
        let state = AppState {
            responder: Arc::new(responder),
            requests: Arc::clone(&requests),
        };
        let router = Router::new().fallback(handle).with_state(state);
        let (tx, rx) = tokio::sync::oneshot::channel::<()>();
        tokio::spawn(async move {
            let _ = axum::serve(listener, router)
                .with_graceful_shutdown(async move {
                    let _ = rx.await;
                })
                .await;
        });
        Self {
            base_url: format!("http://{addr}/v2"),
            requests,
            shutdown: Some(tx),
        }
    }

    fn requests(&self) -> Vec<RecordedRequest> {
        self.requests.lock().expect("mock requests mutex").clone()
    }
}

impl Drop for MockServer {
    fn drop(&mut self) {
        if let Some(tx) = self.shutdown.take() {
            let _ = tx.send(());
        }
    }
}

fn config(base_url: &str, environment: BillingEnvironment) -> AbacatePayConfig {
    AbacatePayConfig::new(API_KEY, environment)
        .webhook_secret(WEBHOOK_SECRET)
        .webhook_public_key(WEBHOOK_PUBLIC_KEY)
        .api_base_url(base_url)
}

fn provider(base_url: &str, environment: BillingEnvironment) -> AbacatePayBillingProvider {
    AbacatePayBillingProvider::new(config(base_url, environment)).expect("provider config")
}

fn account_id() -> AccountId {
    AccountId::parse(ACCOUNT_ID).expect("test account id")
}

fn payer() -> PayerMetadata {
    PayerMetadata {
        email: "ada@example.test".to_owned(),
        name: Some("Ada Lovelace".to_owned()),
        tax_id: Some("123.456.789-09".to_owned()),
        tax_id_type: Some("br_cpf".to_owned()),
        phone: Some("+55 11 99999-0000".to_owned()),
        country: Some(CountryCode::BR),
        extra: BTreeMap::from([("zipCode".to_owned(), "01310-100".to_owned())]),
    }
}

fn checkout_request(method: PaymentMethodKind, interval: BillingInterval) -> CreateCheckoutRequest {
    CreateCheckoutRequest {
        account_id: account_id(),
        plan_key: "pro".to_owned(),
        provider_price_id: "prod_123".to_owned(),
        interval,
        amount: Money::new(12990, CurrencyCode::BRL),
        payment_method: method,
        success_url: "https://app.example.test/billing/success".to_owned(),
        cancel_url: "https://app.example.test/billing/cancel".to_owned(),
        payer: Some(payer()),
        trial_days: None,
        correlation_id: Some("corr_123".to_owned()),
        metadata: BTreeMap::from([("source".to_owned(), "checkout_test".to_owned())]),
    }
}

fn sign_webhook(public_key: &str, raw_body: &[u8]) -> String {
    let mut mac = Hmac::<Sha256>::new_from_slice(public_key.as_bytes()).expect("hmac key");
    mac.update(raw_body);
    let bytes = mac.finalize().into_bytes();
    STANDARD.encode(bytes)
}

fn webhook_headers(secret: Option<&str>, signature: Option<&str>) -> HeaderMap {
    let mut headers = HeaderMap::new();
    if let Some(secret) = secret {
        headers.insert(
            WEBHOOK_SECRET_HEADER,
            HeaderValue::from_str(secret).expect("secret header"),
        );
    }
    if let Some(signature) = signature {
        headers.insert(
            WEBHOOK_SIGNATURE_HEADER,
            HeaderValue::from_str(signature).expect("signature header"),
        );
    }
    headers
}

fn valid_webhook_headers(body: &[u8]) -> HeaderMap {
    let signature = sign_webhook(WEBHOOK_PUBLIC_KEY, body);
    webhook_headers(Some(WEBHOOK_SECRET), Some(&signature))
}

fn webhook_body(event_id: &str, event: &str, dev_mode: bool, data: Value) -> Vec<u8> {
    let mut payload = serde_json::Map::new();
    payload.insert("id".to_owned(), Value::String(event_id.to_owned()));
    payload.insert("event".to_owned(), Value::String(event.to_owned()));
    payload.insert("devMode".to_owned(), Value::Bool(dev_mode));
    payload.insert("data".to_owned(), data);
    serde_json::to_vec(&Value::Object(payload)).expect("webhook json")
}

async fn parse_webhook(
    provider: &AbacatePayBillingProvider,
    event: &str,
    data: Value,
) -> BillingWebhookEvent {
    let body = webhook_body("log_1", event, true, data);
    let headers = valid_webhook_headers(&body);
    provider
        .verify_webhook(&headers, &body)
        .await
        .expect("valid webhook")
}

#[test]
fn config_and_provider_debug_redact_secrets_and_empty_secrets_stay_empty() {
    let cfg = AbacatePayConfig::new(API_KEY, BillingEnvironment::Live)
        .webhook_secret(WEBHOOK_SECRET)
        .webhook_public_key(WEBHOOK_PUBLIC_KEY);
    let debug = format!("{cfg:?}");
    for secret in [API_KEY, WEBHOOK_SECRET, WEBHOOK_PUBLIC_KEY] {
        assert!(!debug.contains(secret), "secret leaked: {debug}");
    }
    assert!(debug.contains("api_key: \"[redacted]\""), "{debug}");
    assert!(debug.contains("webhook_secret: \"[redacted]\""), "{debug}");
    assert!(
        debug.contains("webhook_public_key: \"[redacted]\""),
        "{debug}"
    );
    assert!(debug.contains("Live"), "{debug}");
    assert_eq!(cfg.api_base_url, "https://api.abacatepay.com/v2");
    assert_eq!(cfg.timeout, Duration::from_secs(30));

    let empty = AbacatePayConfig::new(API_KEY, BillingEnvironment::Sandbox);
    let debug = format!("{empty:?}");
    assert!(debug.contains("webhook_secret: \"\""), "{debug}");
    assert!(debug.contains("webhook_public_key: \"\""), "{debug}");

    let provider = AbacatePayBillingProvider::new(cfg).expect("provider");
    let debug = format!("{provider:?}");
    for secret in [API_KEY, WEBHOOK_SECRET, WEBHOOK_PUBLIC_KEY] {
        assert!(!debug.contains(secret), "secret leaked: {debug}");
    }
    assert!(debug.contains("[redacted]"), "{debug}");
}

#[test]
fn config_validation_rejects_empty_api_key_invalid_urls_and_zero_timeout() {
    let mut cfg = config("https://api.abacatepay.com/v2", BillingEnvironment::Live);
    cfg.api_key = "  ".to_owned();
    assert!(matches!(
        cfg.validate(),
        Err(BillingError::InvalidRequest(_))
    ));
    assert!(matches!(
        AbacatePayBillingProvider::new(cfg),
        Err(BillingError::InvalidRequest(_))
    ));

    let cfg = config("not a url", BillingEnvironment::Live);
    assert!(matches!(
        cfg.validate(),
        Err(BillingError::InvalidRequest(_))
    ));

    let cfg = config("ftp://api.abacatepay.test/v2", BillingEnvironment::Live);
    assert!(matches!(
        cfg.validate(),
        Err(BillingError::InvalidRequest(_))
    ));

    let mut cfg = config("https://api.abacatepay.com/v2", BillingEnvironment::Live);
    cfg.timeout = Duration::ZERO;
    assert!(matches!(
        cfg.validate(),
        Err(BillingError::InvalidRequest(_))
    ));
}

#[test]
fn tax_id_normalization_accepts_sandbox_cpf_and_cnpj_and_rejects_invalid() {
    assert_eq!(
        normalize_and_validate_tax_id("000.000.000-00").expect("sandbox cpf"),
        "00000000000"
    );
    assert_eq!(
        normalize_and_validate_tax_id(" 12.345.678/0001-95 ").expect("cnpj"),
        "12345678000195"
    );
    assert_eq!(
        normalize_and_validate_tax_id("12345678909").expect("bare cpf"),
        "12345678909"
    );
    for invalid in [
        "",
        "123",
        "1234567890",
        "123456789012",
        "123456789012345",
        "1234567890a",
        "12.345.678/0001-9X",
        "123.456.789-09 extra",
    ] {
        let err = normalize_and_validate_tax_id(invalid).expect_err("invalid tax id");
        assert!(matches!(err, BillingError::InvalidRequest(_)));
        if !invalid.is_empty() {
            assert!(
                !err.to_string().contains(invalid),
                "error leaked raw tax id: {err}"
            );
        }
    }
}

#[test]
fn payer_metadata_maps_to_customer_input_and_debug_redacts_all_pii() {
    let mut payer = payer();
    payer.extra = BTreeMap::from([("zip_code".to_owned(), "01310-100".to_owned())]);
    let input = AbacateCustomerInput::from_payer_metadata(&payer).expect("customer input");
    assert_eq!(input.email, "ada@example.test");
    assert_eq!(input.name.as_deref(), Some("Ada Lovelace"));
    assert_eq!(input.tax_id.as_deref(), Some("12345678909"));
    assert_eq!(input.cellphone.as_deref(), Some("+55 11 99999-0000"));
    assert_eq!(input.zip_code.as_deref(), Some("01310-100"));

    let json = serde_json::to_value(&input).expect("serialize customer");
    assert_eq!(json["email"], "ada@example.test");
    assert_eq!(json["name"], "Ada Lovelace");
    assert_eq!(json["taxId"], "12345678909");
    assert_eq!(json["cellphone"], "+55 11 99999-0000");
    assert_eq!(json["zipCode"], "01310-100");

    let minimal = AbacateCustomerInput {
        email: "a@b.test".to_owned(),
        ..AbacateCustomerInput::default()
    };
    let json = serde_json::to_value(&minimal).expect("serialize minimal customer");
    assert_eq!(json["email"], "a@b.test");
    assert!(json.get("name").is_none());
    assert!(json.get("taxId").is_none());
    assert!(json.get("cellphone").is_none());
    assert!(json.get("zipCode").is_none());

    let debug = format!("{input:?}");
    for pii in [
        "ada@example.test",
        "Ada Lovelace",
        "12345678909",
        "123.456.789-09",
        "+55 11 99999-0000",
        "01310-100",
    ] {
        assert!(!debug.contains(pii), "`{pii}` leaked in {debug}");
    }
    assert_eq!(debug.matches("[redacted]").count(), 5, "{debug}");
}

#[test]
fn payer_metadata_rejects_empty_email_and_invalid_tax_id_without_echoing_values() {
    let mut empty_email = payer();
    empty_email.email = "   ".to_owned();
    let err = AbacateCustomerInput::from_payer_metadata(&empty_email).expect_err("empty email");
    assert!(matches!(err, BillingError::InvalidRequest(_)));

    let mut bad_tax = payer();
    bad_tax.tax_id = Some("123.456.789-0X".to_owned());
    let err = AbacateCustomerInput::from_payer_metadata(&bad_tax).expect_err("invalid tax id");
    assert!(matches!(err, BillingError::InvalidRequest(_)));
    let message = err.to_string();
    assert!(!message.contains("123.456.789-0X"), "{message}");
    assert!(!message.contains("1234567890"), "{message}");
}

#[test]
fn capabilities_are_honest_and_pix_automatico_overrides_apply() {
    let provider = provider("https://api.abacatepay.test/v2", BillingEnvironment::Live);
    let expected = ProviderCapabilities {
        one_time_checkout: true,
        hosted_checkout: true,
        embedded_or_qr_checkout: true,
        recurring_card: true,
        pix_one_time: true,
        pix_automatico: true,
        pix_manual_rebilling: false,
        free_trials: true,
        coupons: true,
        seat_quantity_pricing: false,
        metered_usage_billing: false,
        prepaid_credits: false,
        customer_portal: false,
        partial_refunds: false,
        refunds_subscription_charges: false,
        cancel_at_period_end: false,
        mid_cycle_plan_change: false,
        is_merchant_of_record: false,
        pix_tax_id_policy: TaxIdPolicy::Required,
        webhook_has_timestamp: false,
    };
    assert_eq!(provider.id(), BillingProviderId::AbacatePay);
    assert_eq!(provider.environment(), BillingEnvironment::Live);
    assert_eq!(provider.capabilities(), expected);
    assert_eq!(
        provider.tax_id_policy_for(CountryCode::BR),
        TaxIdPolicy::Required
    );

    let mut automatic_expected = expected;
    automatic_expected.free_trials = false;
    automatic_expected.coupons = false;
    automatic_expected.metered_usage_billing = false;
    automatic_expected.mid_cycle_plan_change = false;
    automatic_expected.cancel_at_period_end = false;
    let automatic = provider.capabilities_for_method(PaymentMethodKind::PixAutomatico);
    assert_eq!(automatic, automatic_expected);
    assert!(!automatic.free_trials);
    assert!(!automatic.coupons);
    assert!(automatic.pix_automatico);

    assert_eq!(
        provider.capabilities_for_method(PaymentMethodKind::Card),
        expected
    );
    assert_eq!(
        provider.capabilities_for_method(PaymentMethodKind::PixManual),
        expected
    );
}

#[tokio::test]
async fn envelope_success_false_on_http_200_fails_and_redacts_secrets() {
    let mock = MockServer::start(|_| {
        (
            StatusCode::OK,
            json!({
                "data": null,
                "success": false,
                "error": {
                    "message": format!("token {API_KEY} rejected"),
                    "code": "UNAUTHORIZED"
                }
            }),
        )
    })
    .await;
    let provider = provider(&mock.base_url, BillingEnvironment::Sandbox);
    let error = provider
        .create_checkout(checkout_request(
            PaymentMethodKind::Card,
            BillingInterval::OneTime,
        ))
        .await
        .expect_err("success=false must fail");
    match error {
        BillingError::Provider { status, message } => {
            assert_eq!(status, Some(200));
            assert!(message.contains("rejected"), "{message}");
            assert!(!message.contains(API_KEY), "{message}");
            assert!(message.contains("[redacted]"), "{message}");
        }
        other => panic!("unexpected error: {other:?}"),
    }
    assert_eq!(mock.requests().len(), 1);
}

#[tokio::test]
async fn envelope_error_without_success_field_and_missing_data_fail() {
    let mock = MockServer::start(|request| {
        if request.body.get("method").and_then(Value::as_str) == Some("CARD") {
            (
                StatusCode::OK,
                json!({ "error": "Token de autenticação inválido" }),
            )
        } else {
            (
                StatusCode::OK,
                json!({ "success": true, "error": null, "data": null }),
            )
        }
    })
    .await;
    let provider = provider(&mock.base_url, BillingEnvironment::Sandbox);

    let error = provider
        .create_checkout(checkout_request(
            PaymentMethodKind::Card,
            BillingInterval::OneTime,
        ))
        .await
        .expect_err("error-only envelope fails");
    assert_eq!(
        error,
        BillingError::Provider {
            status: Some(200),
            message: "Token de autenticação inválido".to_owned(),
        }
    );

    let error = provider
        .create_checkout(checkout_request(
            PaymentMethodKind::PixManual,
            BillingInterval::OneTime,
        ))
        .await
        .expect_err("missing data fails");
    match error {
        BillingError::Provider { status, message } => {
            assert_eq!(status, Some(200));
            assert!(message.contains("missing `data`"), "{message}");
        }
        other => panic!("unexpected error: {other:?}"),
    }
}

#[tokio::test]
async fn hosted_one_time_checkout_posts_typed_body_and_maps_response() {
    let mock = MockServer::start(|request| {
        assert_eq!(request.method, "POST");
        assert_eq!(request.path, "/v2/checkouts/create");
        (
            StatusCode::OK,
            json!({
                "success": true,
                "error": null,
                "data": {
                    "id": "bill_abc123",
                    "url": "https://app.abacatepay.test/pay/bill_abc123",
                    "amount": 12990,
                    "status": "PENDING",
                    "expiresAt": "2026-12-20T12:00:00Z"
                }
            }),
        )
    })
    .await;
    let provider = provider(&mock.base_url, BillingEnvironment::Sandbox);
    let session = provider
        .create_checkout(checkout_request(
            PaymentMethodKind::PixManual,
            BillingInterval::OneTime,
        ))
        .await
        .expect("hosted checkout");
    assert_eq!(session.provider, BillingProviderId::AbacatePay);
    assert_eq!(session.environment, BillingEnvironment::Sandbox);
    assert_eq!(session.external_id, "bill_abc123");
    assert_eq!(session.url, "https://app.abacatepay.test/pay/bill_abc123");
    assert_eq!(session.client_secret, None);
    assert_eq!(session.qr_code, None);
    assert_eq!(session.amount, Money::new(12990, CurrencyCode::BRL));
    assert_eq!(
        session.expires_at.expect("expires_at").to_rfc3339(),
        "2026-12-20T12:00:00Z"
    );
    assert_eq!(session.raw_status.as_deref(), Some("PENDING"));

    let requests = mock.requests();
    assert_eq!(requests.len(), 1);
    let recorded = &requests[0];
    let expected_auth = format!("Bearer {API_KEY}");
    assert_eq!(
        recorded.authorization.as_deref(),
        Some(expected_auth.as_str())
    );
    assert_eq!(recorded.body["method"], "PIX");
    assert_eq!(recorded.body["frequency"], "ONE_TIME");
    assert_eq!(recorded.body["amount"], 12990);
    assert_eq!(
        recorded.body["returnUrl"],
        "https://app.example.test/billing/cancel"
    );
    assert_eq!(
        recorded.body["completionUrl"],
        "https://app.example.test/billing/success"
    );
    assert_eq!(recorded.body["externalId"], "corr_123");
    assert_eq!(recorded.body["metadata"]["account_id"], ACCOUNT_ID);
    assert_eq!(recorded.body["metadata"]["plan_key"], "pro");
    assert_eq!(recorded.body["metadata"]["provider_price_id"], "prod_123");
    assert_eq!(recorded.body["metadata"]["source"], "checkout_test");
    assert_eq!(recorded.body["customer"]["email"], "ada@example.test");
    assert_eq!(recorded.body["customer"]["taxId"], "12345678909");
    assert_eq!(recorded.body["customer"]["cellphone"], "+55 11 99999-0000");
    assert_eq!(recorded.body["customer"]["zipCode"], "01310-100");
    assert!(recorded.body.get("payer").is_none());
}

#[tokio::test]
async fn transparent_pix_checkout_uses_transparents_endpoint_and_returns_br_code() {
    let mock = MockServer::start(|request| {
        assert_eq!(request.method, "POST");
        assert_eq!(request.path, "/v2/transparents/create");
        (
            StatusCode::OK,
            json!({
                "success": true,
                "error": null,
                "data": {
                    "id": "pix_char_abc",
                    "brCode": "00020126360014BR.GOV.BCB.PIX",
                    "url": "https://app.abacatepay.test/transparents/pix_char_abc",
                    "amount": 12990,
                    "status": "PENDING",
                    "expiresAt": "2026-12-19T13:00:00Z"
                }
            }),
        )
    })
    .await;
    let provider = provider(&mock.base_url, BillingEnvironment::Sandbox);
    let mut req = checkout_request(PaymentMethodKind::PixManual, BillingInterval::OneTime);
    req.metadata
        .insert("checkout_mode".to_owned(), "transparent".to_owned());
    let session = provider
        .create_checkout(req)
        .await
        .expect("transparent checkout");
    assert_eq!(session.external_id, "pix_char_abc");
    assert_eq!(
        session.qr_code.as_deref(),
        Some("00020126360014BR.GOV.BCB.PIX")
    );
    assert_eq!(
        session.url,
        "https://app.abacatepay.test/transparents/pix_char_abc"
    );
    assert_eq!(
        session.expires_at.expect("expires_at").to_rfc3339(),
        "2026-12-19T13:00:00Z"
    );
    assert_eq!(session.amount, Money::new(12990, CurrencyCode::BRL));

    let requests = mock.requests();
    assert_eq!(requests.len(), 1);
    let recorded = &requests[0];
    assert_eq!(recorded.body["method"], "PIX");
    assert_eq!(recorded.body["amount"], 12990);
    assert_eq!(recorded.body["customer"]["taxId"], "12345678909");
    assert_eq!(recorded.body["metadata"]["checkout_mode"], "transparent");
    assert_eq!(recorded.body["externalId"], "corr_123");
    assert!(recorded.body["frequency"].is_null());
}

#[tokio::test]
async fn pix_automatico_subscription_checkout_posts_frequency_method_and_metadata() {
    let mock = MockServer::start(|request| {
        assert_eq!(request.method, "POST");
        assert_eq!(request.path, "/v2/subscriptions/create");
        (
            StatusCode::OK,
            json!({
                "success": true,
                "error": null,
                "data": {
                    "id": "sub_pix_auto_1",
                    "url": "https://app.abacatepay.test/pay/sub_pix_auto_1",
                    "brCode": "000201PIXAUTOMATICO",
                    "amount": 4990,
                    "status": "PENDING",
                    "expiresAt": "2026-12-19T13:00:00Z"
                }
            }),
        )
    })
    .await;
    let provider = provider(&mock.base_url, BillingEnvironment::Sandbox);
    let mut req = checkout_request(PaymentMethodKind::PixAutomatico, BillingInterval::Monthly);
    req.amount = Money::new(4990, CurrencyCode::BRL);
    let session = provider
        .create_checkout(req)
        .await
        .expect("pix automatico checkout");
    assert_eq!(session.external_id, "sub_pix_auto_1");
    assert_eq!(
        session.url,
        "https://app.abacatepay.test/pay/sub_pix_auto_1"
    );
    assert_eq!(session.qr_code.as_deref(), Some("000201PIXAUTOMATICO"));
    assert_eq!(session.amount, Money::new(4990, CurrencyCode::BRL));

    let requests = mock.requests();
    assert_eq!(requests.len(), 1);
    let recorded = &requests[0];
    assert_eq!(recorded.body["frequency"], "MONTHLY");
    assert_eq!(recorded.body["method"], "PIX_AUTOMATIC");
    assert_eq!(recorded.body["amount"], 4990);
    assert_eq!(recorded.body["customer"]["taxId"], "12345678909");
    assert_eq!(recorded.body["metadata"]["account_id"], ACCOUNT_ID);
    assert_eq!(recorded.body["metadata"]["plan_key"], "pro");
    assert_eq!(
        recorded.body["returnUrl"],
        "https://app.example.test/billing/cancel"
    );
    assert_eq!(
        recorded.body["completionUrl"],
        "https://app.example.test/billing/success"
    );
}

#[tokio::test]
async fn card_subscription_checkout_maps_every_frequency() {
    let mock = MockServer::start(|request| {
        assert_eq!(request.path, "/v2/subscriptions/create");
        assert_eq!(request.body["method"], "CARD");
        (
            StatusCode::OK,
            json!({
                "success": true,
                "error": null,
                "data": {
                    "id": "sub_card_1",
                    "url": "https://app.abacatepay.test/pay/sub_card_1",
                    "amount": 12990,
                    "status": "PENDING"
                }
            }),
        )
    })
    .await;
    let provider = provider(&mock.base_url, BillingEnvironment::Sandbox);
    let frequencies = [
        (BillingInterval::Weekly, "WEEKLY"),
        (BillingInterval::Monthly, "MONTHLY"),
        (BillingInterval::Quarterly, "QUARTERLY"),
        (BillingInterval::Semiannually, "SEMIANNUALLY"),
        (BillingInterval::Annually, "ANNUALLY"),
    ];
    for (interval, expected) in frequencies {
        let session = provider
            .create_checkout(checkout_request(PaymentMethodKind::Card, interval))
            .await
            .expect("card subscription");
        assert_eq!(session.external_id, "sub_card_1");
        let requests = mock.requests();
        let recorded = requests.last().expect("recorded request");
        assert_eq!(recorded.body["frequency"], expected);
    }
    assert_eq!(mock.requests().len(), frequencies.len());
}

#[tokio::test]
async fn brl_centavos_are_enforced_before_any_http_request() {
    let mock = MockServer::start(|_| {
        (
            StatusCode::OK,
            json!({ "success": false, "error": "must not be called" }),
        )
    })
    .await;
    let provider = provider(&mock.base_url, BillingEnvironment::Sandbox);

    let mut wrong_currency = checkout_request(PaymentMethodKind::Card, BillingInterval::OneTime);
    wrong_currency.amount = Money::new(1000, CurrencyCode::USD);
    assert!(matches!(
        provider.create_checkout(wrong_currency).await,
        Err(BillingError::InvalidRequest(_))
    ));

    let mut negative = checkout_request(PaymentMethodKind::Card, BillingInterval::OneTime);
    negative.amount = Money::new(-1, CurrencyCode::BRL);
    assert!(matches!(
        provider.create_checkout(negative).await,
        Err(BillingError::InvalidRequest(_))
    ));

    let mut too_large = checkout_request(PaymentMethodKind::Card, BillingInterval::OneTime);
    too_large.amount = Money::new(9_007_199_254_740_992, CurrencyCode::BRL);
    assert!(matches!(
        provider.create_checkout(too_large).await,
        Err(BillingError::InvalidRequest(_))
    ));

    let mut max_safe = checkout_request(PaymentMethodKind::Card, BillingInterval::OneTime);
    max_safe.amount = Money::new(9_007_199_254_740_991, CurrencyCode::BRL);
    // Passes validation, then fails at the mock's envelope; proves the boundary is inclusive.
    let err = provider
        .create_checkout(max_safe)
        .await
        .expect_err("mock rejects");
    assert!(matches!(err, BillingError::Provider { .. }));
    assert_eq!(mock.requests().len(), 1);
    assert_eq!(mock.requests()[0].body["amount"], 9_007_199_254_740_991_i64);
}

#[tokio::test]
async fn checkout_rejects_zero_amount_before_any_http_request() {
    let mock = MockServer::start(|_| panic!("AbacatePay must not be called")).await;
    let provider = provider(&mock.base_url, BillingEnvironment::Sandbox);

    let mut req = checkout_request(PaymentMethodKind::PixManual, BillingInterval::OneTime);
    req.amount = Money::new(0, CurrencyCode::BRL);
    let err = provider
        .create_checkout(req)
        .await
        .expect_err("zero checkout amount must be rejected");
    assert!(
        matches!(err, BillingError::InvalidRequest(ref msg) if msg == "checkout amount must be greater than zero"),
        "unexpected error: {err:?}"
    );
    assert!(mock.requests().is_empty());
}

#[tokio::test]
async fn pwyw_hosted_checkout_forwards_custom_amount_and_pricing_mode() {
    let mock = MockServer::start(|request| {
        assert_eq!(request.method, "POST");
        assert_eq!(request.path, "/v2/checkouts/create");
        (
            StatusCode::OK,
            json!({
                "success": true,
                "error": null,
                "data": {
                    "id": "bill_pwyw_1",
                    "url": "https://app.abacatepay.test/pay/bill_pwyw_1",
                    "amount": 2750,
                    "status": "PENDING"
                }
            }),
        )
    })
    .await;
    let provider = provider(&mock.base_url, BillingEnvironment::Sandbox);

    let mut req = checkout_request(PaymentMethodKind::PixManual, BillingInterval::OneTime);
    req.amount = Money::new(2750, CurrencyCode::BRL);
    req.metadata
        .insert("pricing_mode".to_owned(), "pay_what_you_want".to_owned());

    let session = provider
        .create_checkout(req)
        .await
        .expect("PWYW hosted checkout");

    assert_eq!(session.amount, Money::new(2750, CurrencyCode::BRL));
    let requests = mock.requests();
    assert_eq!(requests.len(), 1);
    let recorded = &requests[0];
    assert_eq!(recorded.body["amount"], 2750);
    assert_eq!(recorded.body["metadata"]["pricing_mode"], "pay_what_you_want");
}

#[tokio::test]
async fn unsupported_capabilities_and_invalid_requests_fail_before_any_http_request() {
    let mock = MockServer::start(|_| {
        (
            StatusCode::OK,
            json!({ "success": false, "error": "unexpected call" }),
        )
    })
    .await;
    let provider = provider(&mock.base_url, BillingEnvironment::Sandbox);

    let mut pix_auto_trial =
        checkout_request(PaymentMethodKind::PixAutomatico, BillingInterval::Monthly);
    pix_auto_trial.trial_days = Some(7);
    assert!(matches!(
        provider.create_checkout(pix_auto_trial).await,
        Err(BillingError::UnsupportedCapability("free_trials"))
    ));

    let mut card_trial = checkout_request(PaymentMethodKind::Card, BillingInterval::Monthly);
    card_trial.trial_days = Some(14);
    let err = provider
        .create_checkout(card_trial)
        .await
        .expect_err("card trial still hits provider");
    assert!(matches!(err, BillingError::Provider { .. }));
    assert_eq!(mock.requests().len(), 1);
    assert_eq!(mock.requests()[0].body["trialDays"], Value::Null);
    assert_eq!(mock.requests()[0].path, "/v2/subscriptions/create");

    let cancel_err = provider
        .cancel_subscription(CancelSubscriptionRequest {
            account_id: account_id(),
            provider_subscription_id: "sub_1".to_owned(),
            at_period_end: true,
        })
        .await
        .expect_err("cancel at period end unsupported");
    assert!(matches!(
        cancel_err,
        BillingError::UnsupportedCapability("cancel_at_period_end")
    ));

    let refund_err = provider
        .refund_payment(RefundRequest {
            account_id: account_id(),
            provider_payment_id: "bill_1".to_owned(),
            amount: Some(Money::new(100, CurrencyCode::BRL)),
            reason: None,
            idempotency_key: None,
        })
        .await
        .expect_err("partial refund unsupported");
    assert!(matches!(
        refund_err,
        BillingError::UnsupportedCapability("partial_refunds")
    ));

    let portal_err = provider
        .create_portal_session(PortalRequest {
            account_id: account_id(),
            provider_customer_id: "cust_1".to_owned(),
            return_url: "https://app.example.test/billing".to_owned(),
        })
        .await
        .expect_err("portal unsupported");
    assert!(matches!(
        portal_err,
        BillingError::UnsupportedCapability("create_portal_session")
    ));

    let pix_manual_recurring =
        checkout_request(PaymentMethodKind::PixManual, BillingInterval::Monthly);
    assert!(matches!(
        provider.create_checkout(pix_manual_recurring).await,
        Err(BillingError::UnsupportedCapability("pix_manual_rebilling"))
    ));

    let boleto = checkout_request(PaymentMethodKind::Boleto, BillingInterval::OneTime);
    assert!(matches!(
        provider.create_checkout(boleto).await,
        Err(BillingError::UnsupportedCapability("payment_method"))
    ));

    let mut pix_auto_one_time =
        checkout_request(PaymentMethodKind::PixAutomatico, BillingInterval::OneTime);
    pix_auto_one_time.trial_days = Some(0);
    assert!(matches!(
        provider.create_checkout(pix_auto_one_time).await,
        Err(BillingError::InvalidRequest(_))
    ));

    let mut missing_payer =
        checkout_request(PaymentMethodKind::PixManual, BillingInterval::OneTime);
    missing_payer.payer = None;
    assert!(matches!(
        provider.create_checkout(missing_payer).await,
        Err(BillingError::InvalidRequest(_))
    ));

    let mut missing_tax =
        checkout_request(PaymentMethodKind::PixAutomatico, BillingInterval::Monthly);
    missing_tax.payer.as_mut().expect("payer").tax_id = None;
    assert!(matches!(
        provider.create_checkout(missing_tax).await,
        Err(BillingError::InvalidRequest(_))
    ));

    let mut invalid_tax = checkout_request(PaymentMethodKind::PixManual, BillingInterval::OneTime);
    invalid_tax.payer.as_mut().expect("payer").tax_id = Some("123.456.789-0X".to_owned());
    let err = provider
        .create_checkout(invalid_tax)
        .await
        .expect_err("invalid tax id");
    assert!(matches!(err, BillingError::InvalidRequest(_)));
    assert!(!err.to_string().contains("123.456.789-0X"));

    let mut missing_customer_subscription =
        checkout_request(PaymentMethodKind::Card, BillingInterval::Monthly);
    missing_customer_subscription.payer = None;
    assert!(matches!(
        provider
            .create_checkout(missing_customer_subscription)
            .await,
        Err(BillingError::InvalidRequest(_))
    ));

    assert!(matches!(
        provider.reconcile_payment("  ").await,
        Err(BillingError::InvalidRequest(_))
    ));
    assert!(matches!(
        provider.reconcile_subscription("").await,
        Err(BillingError::InvalidRequest(_))
    ));
    assert!(matches!(
        provider
            .refund_payment(RefundRequest {
                account_id: account_id(),
                provider_payment_id: "   ".to_owned(),
                amount: None,
                reason: None,
                idempotency_key: None,
            })
            .await,
        Err(BillingError::InvalidRequest(_))
    ));
    assert!(matches!(
        provider
            .cancel_subscription(CancelSubscriptionRequest {
                account_id: account_id(),
                provider_subscription_id: String::new(),
                at_period_end: false,
            })
            .await,
        Err(BillingError::InvalidRequest(_))
    ));

    assert_eq!(
        mock.requests().len(),
        1,
        "only the card-trial request may hit HTTP; every other path must fail locally"
    );
}

#[tokio::test]
async fn cancel_subscription_posts_id_and_returns_canonical_subscription() {
    let mock = MockServer::start(|request| {
        assert_eq!(request.method, "POST");
        assert_eq!(request.path, "/v2/subscriptions/cancel");
        assert_eq!(request.body["id"], "sub_abc");
        (
            StatusCode::OK,
            json!({
                "success": true,
                "error": null,
                "data": {
                    "id": "sub_abc",
                    "status": "CANCELLED",
                    "amount": 4990,
                    "frequency": "MONTHLY",
                    "method": "PIX_AUTOMATIC",
                    "customerId": "cust_42",
                    "metadata": {
                        "account_id": ACCOUNT_ID,
                        "plan_key": "pro",
                        "provider_price_id": "prod_123"
                    },
                    "updatedAt": "2026-12-19T12:30:00Z",
                    "canceledAt": "2026-12-19T12:30:00Z",
                    "trialEndsAt": null,
                    "currentPeriodStart": "2026-12-01T00:00:00Z",
                    "currentPeriodEnd": "2027-01-01T00:00:00Z"
                }
            }),
        )
    })
    .await;
    let provider = provider(&mock.base_url, BillingEnvironment::Sandbox);
    let subscription = provider
        .cancel_subscription(CancelSubscriptionRequest {
            account_id: account_id(),
            provider_subscription_id: "sub_abc".to_owned(),
            at_period_end: false,
        })
        .await
        .expect("cancel subscription");
    assert_eq!(subscription.provider, BillingProviderId::AbacatePay);
    assert_eq!(subscription.environment, BillingEnvironment::Sandbox);
    assert_eq!(subscription.provider_subscription_id, "sub_abc");
    assert_eq!(
        subscription.provider_customer_id.as_deref(),
        Some("cust_42")
    );
    assert_eq!(subscription.account_id, Some(account_id()));
    assert_eq!(subscription.plan_key.as_deref(), Some("pro"));
    assert_eq!(subscription.provider_price_id.as_deref(), Some("prod_123"));
    assert_eq!(subscription.status, SubscriptionStatus::Canceled);
    assert_eq!(
        subscription.payment_method_kind,
        PaymentMethodKind::PixAutomatico
    );
    assert_eq!(subscription.amount, Money::new(4990, CurrencyCode::BRL));
    assert_eq!(subscription.interval, BillingInterval::Monthly);
    assert_eq!(subscription.trial_ends_at, None);
    assert_eq!(
        subscription
            .current_period_start
            .expect("period start")
            .to_rfc3339(),
        "2026-12-01T00:00:00Z"
    );
    assert_eq!(
        subscription
            .current_period_end
            .expect("period end")
            .to_rfc3339(),
        "2027-01-01T00:00:00Z"
    );
    assert!(!subscription.cancel_at_period_end);
    assert_eq!(
        subscription.canceled_at.expect("canceled_at").to_rfc3339(),
        "2026-12-19T12:30:00Z"
    );
    assert_eq!(
        subscription
            .provider_updated_at
            .expect("updated_at")
            .to_rfc3339(),
        "2026-12-19T12:30:00Z"
    );
    assert_eq!(subscription.raw_status.as_deref(), Some("CANCELLED"));
}

#[tokio::test]
async fn full_refund_routes_checkout_and_transparent_ids_to_matching_endpoints() {
    let mock = MockServer::start(|request| {
        assert_eq!(request.method, "POST");
        let id = request.body["id"].as_str().unwrap_or_default();
        let (expected_path, refund_id, amount) = if id.starts_with("pix_char_") {
            ("/v2/transparents/refund", "refund_pix_1", 12990)
        } else {
            ("/v2/checkouts/refund", "refund_bill_1", 1990)
        };
        assert_eq!(request.path, expected_path);
        (
            StatusCode::OK,
            json!({
                "success": true,
                "error": null,
                "data": {
                    "id": refund_id,
                    "status": "REFUNDED",
                    "amount": amount,
                    "createdAt": "2026-12-19T12:00:00Z"
                }
            }),
        )
    })
    .await;
    let provider = provider(&mock.base_url, BillingEnvironment::Sandbox);

    let refund = provider
        .refund_payment(RefundRequest {
            account_id: account_id(),
            provider_payment_id: "bill_xyz".to_owned(),
            amount: None,
            reason: Some("customer request".to_owned()),
            idempotency_key: Some("refund_corr_1".to_owned()),
        })
        .await
        .expect("checkout refund");
    assert_eq!(refund.provider, BillingProviderId::AbacatePay);
    assert_eq!(refund.environment, BillingEnvironment::Sandbox);
    assert_eq!(refund.provider_refund_id, "refund_bill_1");
    assert_eq!(refund.provider_payment_id, "bill_xyz");
    assert_eq!(refund.amount, Money::new(1990, CurrencyCode::BRL));
    assert_eq!(refund.status, PaymentStatus::Refunded);
    assert_eq!(
        refund.created_at.expect("created_at").to_rfc3339(),
        "2026-12-19T12:00:00Z"
    );
    assert_eq!(refund.raw_status.as_deref(), Some("REFUNDED"));

    let refund = provider
        .refund_payment(RefundRequest {
            account_id: account_id(),
            provider_payment_id: "pix_char_abc".to_owned(),
            amount: None,
            reason: None,
            idempotency_key: None,
        })
        .await
        .expect("pix refund");
    assert_eq!(refund.provider_refund_id, "refund_pix_1");
    assert_eq!(refund.provider_payment_id, "pix_char_abc");
    assert_eq!(refund.amount, Money::new(12990, CurrencyCode::BRL));

    let requests = mock.requests();
    assert_eq!(requests.len(), 2);
    assert_eq!(requests[0].path, "/v2/checkouts/refund");
    assert_eq!(requests[0].body["id"], "bill_xyz");
    assert_eq!(requests[1].path, "/v2/transparents/refund");
    assert_eq!(requests[1].body["id"], "pix_char_abc");
    let expected_auth = format!("Bearer {API_KEY}");
    assert_eq!(
        requests[0].authorization.as_deref(),
        Some(expected_auth.as_str())
    );
}

#[tokio::test]
async fn reconcile_payment_maps_statuses_and_fields_in_brl_centavos() {
    let mock = MockServer::start(|request| {
        assert_eq!(request.method, "GET");
        let query = request.query.as_deref().unwrap_or_default();
        let id = query.strip_prefix("id=").unwrap_or(query);
        let status = match id {
            "bill_pending" => "PENDING",
            "bill_processing" => "PROCESSING",
            "bill_paid" => "PAID",
            "bill_completed" => "COMPLETED",
            "bill_succeeded" => "SUCCEEDED",
            "bill_expired" => "EXPIRED",
            "bill_cancelled" => "CANCELLED",
            "bill_canceled" => "CANCELED",
            "bill_failed" => "FAILED",
            "bill_refunded" => "REFUNDED",
            "pix_char_abc" => {
                assert_eq!(request.path, "/v2/transparents/check");
                "PAID"
            }
            other => {
                assert_eq!(request.path, "/v2/checkouts/get");
                panic!("unexpected payment id {other}");
            }
        };
        (
            StatusCode::OK,
            json!({
                "success": true,
                "error": null,
                "data": {
                    "id": id,
                    "status": status,
                    "amount": 12990,
                    "refundedAmount": 0,
                    "currency": "BRL",
                    "customerId": "cust_42",
                    "subscriptionId": "sub_42",
                    "externalId": "corr_123",
                    "metadata": { "account_id": ACCOUNT_ID },
                    "paidAt": "2026-12-19T12:05:00Z",
                    "expiresAt": "2026-12-19T13:00:00Z",
                    "updatedAt": "2026-12-19T12:05:00Z",
                    "createdAt": "2026-12-19T12:00:00Z"
                }
            }),
        )
    })
    .await;
    let provider = provider(&mock.base_url, BillingEnvironment::Live);
    let cases = [
        ("bill_pending", PaymentStatus::Pending),
        ("bill_processing", PaymentStatus::Processing),
        ("bill_paid", PaymentStatus::Succeeded),
        ("bill_completed", PaymentStatus::Succeeded),
        ("bill_succeeded", PaymentStatus::Succeeded),
        ("bill_expired", PaymentStatus::Expired),
        ("bill_cancelled", PaymentStatus::Failed),
        ("bill_canceled", PaymentStatus::Failed),
        ("bill_failed", PaymentStatus::Failed),
        ("bill_refunded", PaymentStatus::Refunded),
    ];
    for (id, expected_status) in cases {
        let payment = provider
            .reconcile_payment(id)
            .await
            .expect("reconcile payment");
        assert_eq!(payment.provider, BillingProviderId::AbacatePay);
        assert_eq!(payment.environment, BillingEnvironment::Live);
        assert_eq!(payment.provider_payment_id, id);
        assert_eq!(payment.status, expected_status, "{id}");
        assert!(payment.raw_status.is_some(), "{id}");
        assert_eq!(payment.kind, PaymentKind::SubscriptionCycle);
        assert_eq!(payment.amount, Money::new(12990, CurrencyCode::BRL));
        assert_eq!(payment.refunded_amount, Money::new(0, CurrencyCode::BRL));
        assert_eq!(payment.provider_customer_id.as_deref(), Some("cust_42"));
        assert_eq!(payment.provider_subscription_id.as_deref(), Some("sub_42"));
        assert_eq!(payment.correlation_id.as_deref(), Some("corr_123"));
        assert_eq!(payment.account_id, Some(account_id()));
        assert_eq!(
            payment.paid_at.expect("paid_at").to_rfc3339(),
            "2026-12-19T12:05:00Z"
        );
        assert_eq!(
            payment.expires_at.expect("expires_at").to_rfc3339(),
            "2026-12-19T13:00:00Z"
        );
        assert_eq!(
            payment
                .provider_updated_at
                .expect("updated_at")
                .to_rfc3339(),
            "2026-12-19T12:05:00Z"
        );
    }

    let transparent = provider
        .reconcile_payment("pix_char_abc")
        .await
        .expect("transparent reconcile");
    assert_eq!(transparent.status, PaymentStatus::Succeeded);
    assert_eq!(transparent.provider_payment_id, "pix_char_abc");
}

#[tokio::test]
async fn reconcile_subscription_maps_statuses_and_fields_in_brl_centavos() {
    let mock = MockServer::start(|request| {
        assert_eq!(request.method, "GET");
        assert_eq!(request.path, "/v2/subscriptions/get");
        let query = request.query.as_deref().unwrap_or_default();
        let id = query.strip_prefix("id=").unwrap_or(query);
        let status = match id {
            "sub_awaiting" => "AWAITING_AUTHORIZATION",
            "sub_pending" => "PENDING",
            "sub_created" => "CREATED",
            "sub_trialing" => "TRIALING",
            "sub_active" => "ACTIVE",
            "sub_past_due" => "PAST_DUE",
            "sub_overdue" => "OVERDUE",
            "sub_paused" => "PAUSED",
            "sub_cancelled" => "CANCELLED",
            "sub_canceled" => "CANCELED",
            "sub_expired" => "EXPIRED",
            other => panic!("unexpected subscription id {other}"),
        };
        (
            StatusCode::OK,
            json!({
                "success": true,
                "error": null,
                "data": {
                    "id": id,
                    "status": status,
                    "amount": 4990,
                    "currency": "BRL",
                    "frequency": "ANNUALLY",
                    "method": "CARD",
                    "customerId": "cust_42",
                    "metadata": {
                        "account_id": ACCOUNT_ID,
                        "plan_key": "pro",
                        "provider_price_id": "prod_123"
                    },
                    "trialEndsAt": "2026-12-25T00:00:00Z",
                    "currentPeriodStart": "2026-12-01T00:00:00Z",
                    "currentPeriodEnd": "2027-12-01T00:00:00Z",
                    "canceledAt": "2026-12-19T12:30:00Z",
                    "updatedAt": "2026-12-19T12:30:00Z",
                    "createdAt": "2026-11-01T00:00:00Z"
                }
            }),
        )
    })
    .await;
    let provider = provider(&mock.base_url, BillingEnvironment::Sandbox);
    let cases = [
        ("sub_awaiting", SubscriptionStatus::AwaitingMandate),
        ("sub_pending", SubscriptionStatus::AwaitingMandate),
        ("sub_created", SubscriptionStatus::AwaitingMandate),
        ("sub_trialing", SubscriptionStatus::Trialing),
        ("sub_active", SubscriptionStatus::Active),
        ("sub_past_due", SubscriptionStatus::PastDue),
        ("sub_overdue", SubscriptionStatus::PastDue),
        ("sub_paused", SubscriptionStatus::Paused),
        ("sub_cancelled", SubscriptionStatus::Canceled),
        ("sub_canceled", SubscriptionStatus::Canceled),
        ("sub_expired", SubscriptionStatus::Expired),
    ];
    for (id, expected_status) in cases {
        let subscription = provider
            .reconcile_subscription(id)
            .await
            .expect("reconcile subscription");
        assert_eq!(subscription.provider, BillingProviderId::AbacatePay);
        assert_eq!(subscription.environment, BillingEnvironment::Sandbox);
        assert_eq!(subscription.provider_subscription_id, id);
        assert_eq!(subscription.status, expected_status, "{id}");
        assert!(subscription.raw_status.is_some(), "{id}");
        assert_eq!(
            subscription.provider_customer_id.as_deref(),
            Some("cust_42")
        );
        assert_eq!(subscription.account_id, Some(account_id()));
        assert_eq!(subscription.plan_key.as_deref(), Some("pro"));
        assert_eq!(subscription.provider_price_id.as_deref(), Some("prod_123"));
        assert_eq!(subscription.payment_method_kind, PaymentMethodKind::Card);
        assert_eq!(subscription.amount, Money::new(4990, CurrencyCode::BRL));
        assert_eq!(subscription.interval, BillingInterval::Annually);
        assert_eq!(
            subscription
                .trial_ends_at
                .expect("trial_ends_at")
                .to_rfc3339(),
            "2026-12-25T00:00:00Z"
        );
        assert_eq!(
            subscription
                .current_period_start
                .expect("current_period_start")
                .to_rfc3339(),
            "2026-12-01T00:00:00Z"
        );
        assert_eq!(
            subscription
                .current_period_end
                .expect("current_period_end")
                .to_rfc3339(),
            "2027-12-01T00:00:00Z"
        );
        assert!(!subscription.cancel_at_period_end);
        assert_eq!(
            subscription.canceled_at.expect("canceled_at").to_rfc3339(),
            "2026-12-19T12:30:00Z"
        );
        assert_eq!(
            subscription
                .provider_updated_at
                .expect("updated_at")
                .to_rfc3339(),
            "2026-12-19T12:30:00Z"
        );
    }
}

#[tokio::test]
async fn reconcile_percent_encodes_query_ids() {
    let mock = MockServer::start(|request| {
        if request.path == "/v2/checkouts/get" {
            assert_eq!(
                request.query.as_deref(),
                Some("id=bill%2Fwith%20space%26x%3D1")
            );
        } else {
            assert_eq!(request.path, "/v2/subscriptions/get");
            assert_eq!(
                request.query.as_deref(),
                Some("id=sub%2Fwith%20space%26y%3D2")
            );
        }
        (
            StatusCode::OK,
            json!({
                "success": true,
                "error": null,
                "data": {
                    "id": "fixed_id",
                    "status": "PAID",
                    "amount": 100,
                    "frequency": "MONTHLY",
                    "method": "CARD"
                }
            }),
        )
    })
    .await;
    let provider = provider(&mock.base_url, BillingEnvironment::Sandbox);
    let payment = provider
        .reconcile_payment("bill/with space&x=1")
        .await
        .expect("encoded payment id");
    assert_eq!(payment.provider_payment_id, "fixed_id");
    let subscription = provider
        .reconcile_subscription("sub/with space&y=2")
        .await
        .expect("encoded subscription id");
    assert_eq!(subscription.provider_subscription_id, "fixed_id");
    assert_eq!(mock.requests().len(), 2);
}

async fn error_from_response(status: u16, body: Value) -> BillingError {
    let mock = MockServer::start(move |_| {
        (
            StatusCode::from_u16(status).expect("test status"),
            body.clone(),
        )
    })
    .await;
    let provider = provider(&mock.base_url, BillingEnvironment::Sandbox);
    provider
        .create_checkout(checkout_request(
            PaymentMethodKind::Card,
            BillingInterval::OneTime,
        ))
        .await
        .expect_err("expected error response")
}

#[tokio::test]
async fn http_errors_map_to_canonical_billing_errors_and_redact_secrets() {
    let not_found = error_from_response(
        404,
        json!({ "success": false, "error": { "message": "checkout missing" } }),
    )
    .await;
    assert_eq!(
        not_found,
        BillingError::NotFound("checkout missing".to_owned())
    );

    let rate_limited =
        error_from_response(429, json!({ "success": false, "error": "slow down" })).await;
    assert_eq!(rate_limited, BillingError::RateLimited);

    let bad_request = error_from_response(
        400,
        json!({ "success": false, "error": { "message": "bad field" } }),
    )
    .await;
    assert_eq!(
        bad_request,
        BillingError::InvalidRequest("bad field".to_owned())
    );

    let unprocessable =
        error_from_response(422, json!({ "success": false, "error": "invalid payload" })).await;
    assert_eq!(
        unprocessable,
        BillingError::InvalidRequest("invalid payload".to_owned())
    );

    let server_error = error_from_response(
        500,
        json!({ "success": false, "error": format!("upstream failed for {API_KEY}") }),
    )
    .await;
    match server_error {
        BillingError::Provider { status, message } => {
            assert_eq!(status, Some(500));
            assert!(!message.contains(API_KEY), "{message}");
            assert!(message.contains("[redacted]"), "{message}");
        }
        other => panic!("unexpected error: {other:?}"),
    }

    let invalid_json = error_from_response(200, json!("not-an-envelope")).await;
    match invalid_json {
        BillingError::Provider { status, message } => {
            assert_eq!(status, Some(200));
            assert!(message.contains("invalid AbacatePay envelope"), "{message}");
        }
        other => panic!("unexpected error: {other:?}"),
    }
}

#[test]
fn free_verify_webhook_function_matches_provider_behavior() {
    let body = webhook_body(
        "log_free",
        "checkout.paid",
        true,
        json!({ "checkout": { "id": "bill_1", "status": "PAID" } }),
    );
    let headers = valid_webhook_headers(&body);
    let event = verify_webhook(
        &headers,
        &body,
        WEBHOOK_SECRET,
        WEBHOOK_PUBLIC_KEY,
        BillingEnvironment::Sandbox,
    )
    .expect("free verify_webhook");
    assert_eq!(event.provider_event_id.as_deref(), Some("log_free"));
    let err = verify_webhook(
        &headers,
        &body,
        "",
        WEBHOOK_PUBLIC_KEY,
        BillingEnvironment::Sandbox,
    )
    .expect_err("empty secret");
    assert_eq!(err, WebhookError::MissingSecret);
}

#[tokio::test]
async fn webhook_requires_both_origin_secret_and_body_signature() {
    let provider = provider(
        "https://api.abacatepay.test/v2",
        BillingEnvironment::Sandbox,
    );
    let body = webhook_body(
        "log_001",
        "checkout.paid",
        true,
        json!({
            "checkout": { "id": "bill_123", "status": "PAID" },
            "paidAt": "2026-12-19T12:05:00Z",
            "createdAt": "2026-12-19T12:00:00Z"
        }),
    );
    let signature = sign_webhook(WEBHOOK_PUBLIC_KEY, &body);

    let event = provider
        .verify_webhook(
            &webhook_headers(Some(WEBHOOK_SECRET), Some(&signature)),
            &body,
        )
        .await
        .expect("valid webhook");
    assert_eq!(event.provider, BillingProviderId::AbacatePay);
    assert_eq!(event.environment, BillingEnvironment::Sandbox);
    assert_eq!(event.provider_event_id.as_deref(), Some("log_001"));
    assert_eq!(event.event_type, "checkout.paid");
    assert_eq!(event.entity_external_id.as_deref(), Some("bill_123"));
    assert_eq!(event.entity_status.as_deref(), Some("PAID"));
    assert_eq!(
        event.event_occurred_at.expect("occurred_at").to_rfc3339(),
        "2026-12-19T12:05:00Z"
    );
    assert_eq!(event.payload_hash, hex::encode(Sha256::digest(&body)));
    assert_eq!(event.dedup_key.len(), 64);

    for headers in [
        // Layer 1: missing, wrong, or non-UTF8 per-account secret.
        webhook_headers(None, Some(&signature)),
        webhook_headers(Some("wrong-secret"), Some(&signature)),
        // Layer 2: missing, malformed base64, or wrong-key signature.
        webhook_headers(Some(WEBHOOK_SECRET), None),
        webhook_headers(Some(WEBHOOK_SECRET), Some("not-base64!!")),
        webhook_headers(
            Some(WEBHOOK_SECRET),
            Some(&sign_webhook("wrong-public-key", &body)),
        ),
        // Empty headers.
        HeaderMap::new(),
    ] {
        let err = provider
            .verify_webhook(&headers, &body)
            .await
            .expect_err("invalid headers");
        assert!(matches!(err, WebhookError::InvalidSignature), "got {err:?}");
    }

    // Tampered body with the original valid secret and signature.
    let tampered = webhook_body(
        "log_001",
        "checkout.paid",
        true,
        json!({
            "checkout": { "id": "bill_123", "status": "PAID" },
            "paidAt": "2026-12-19T12:06:00Z"
        }),
    );
    let err = provider
        .verify_webhook(
            &webhook_headers(Some(WEBHOOK_SECRET), Some(&signature)),
            &tampered,
        )
        .await
        .expect_err("tampered body");
    assert!(matches!(err, WebhookError::InvalidSignature));

    // Non-UTF8 header values fail closed.
    let mut non_utf8_secret = HeaderMap::new();
    non_utf8_secret.insert(
        WEBHOOK_SECRET_HEADER,
        HeaderValue::from_bytes(&[0xff, 0xfe]).expect("opaque header value"),
    );
    non_utf8_secret.insert(
        WEBHOOK_SIGNATURE_HEADER,
        HeaderValue::from_str(&signature).expect("signature header"),
    );
    assert!(matches!(
        provider
            .verify_webhook(&non_utf8_secret, &body)
            .await
            .expect_err("non-utf8 secret"),
        WebhookError::InvalidSignature
    ));

    let mut non_utf8_signature = HeaderMap::new();
    non_utf8_signature.insert(
        WEBHOOK_SECRET_HEADER,
        HeaderValue::from_str(WEBHOOK_SECRET).expect("secret header"),
    );
    non_utf8_signature.insert(
        WEBHOOK_SIGNATURE_HEADER,
        HeaderValue::from_bytes(&[0xff]).expect("opaque header value"),
    );
    assert!(matches!(
        provider
            .verify_webhook(&non_utf8_signature, &body)
            .await
            .expect_err("non-utf8 signature"),
        WebhookError::InvalidSignature
    ));
}

#[tokio::test]
async fn webhook_has_no_query_param_secret_fallback() {
    let provider = provider(
        "https://api.abacatepay.test/v2",
        BillingEnvironment::Sandbox,
    );
    let body = webhook_body(
        "log_001",
        "checkout.paid",
        true,
        json!({ "checkout": { "id": "bill_123", "status": "PAID" } }),
    );
    let signature = sign_webhook(WEBHOOK_PUBLIC_KEY, &body);
    let mut headers = HeaderMap::new();
    headers.insert(
        WEBHOOK_SIGNATURE_HEADER,
        HeaderValue::from_str(&signature).expect("signature header"),
    );
    let err = provider
        .verify_webhook(&headers, &body)
        .await
        .expect_err("missing secret header");
    assert!(matches!(err, WebhookError::InvalidSignature));
}

#[tokio::test]
async fn webhook_fails_closed_when_configured_secrets_are_missing_or_whitespace() {
    let body = webhook_body(
        "log_001",
        "checkout.paid",
        true,
        json!({ "checkout": { "id": "bill_123", "status": "PAID" } }),
    );
    let headers = valid_webhook_headers(&body);
    let configs = [
        AbacatePayConfig::new(API_KEY, BillingEnvironment::Sandbox)
            .webhook_public_key(WEBHOOK_PUBLIC_KEY),
        AbacatePayConfig::new(API_KEY, BillingEnvironment::Sandbox).webhook_secret(WEBHOOK_SECRET),
        AbacatePayConfig::new(API_KEY, BillingEnvironment::Sandbox)
            .webhook_secret("   ")
            .webhook_public_key(WEBHOOK_PUBLIC_KEY),
        AbacatePayConfig::new(API_KEY, BillingEnvironment::Sandbox)
            .webhook_secret(WEBHOOK_SECRET)
            .webhook_public_key(" \t "),
    ];
    for cfg in configs {
        let provider = AbacatePayBillingProvider::new(cfg).expect("provider");
        let err = provider
            .verify_webhook(&headers, &body)
            .await
            .expect_err("missing secret config");
        assert_eq!(err, WebhookError::MissingSecret);
        // Checked before headers, so an empty header map also reports MissingSecret.
        let err = provider
            .verify_webhook(&HeaderMap::new(), &body)
            .await
            .expect_err("missing secret config with empty headers");
        assert_eq!(err, WebhookError::MissingSecret);
    }
}

#[tokio::test]
async fn webhook_dev_mode_must_match_configured_environment() {
    let sandbox_provider = provider(
        "https://api.abacatepay.test/v2",
        BillingEnvironment::Sandbox,
    );
    let live_provider = provider("https://api.abacatepay.test/v2", BillingEnvironment::Live);

    let live_body = webhook_body(
        "log_002",
        "checkout.paid",
        false,
        json!({ "checkout": { "id": "bill_123", "status": "PAID" } }),
    );
    let headers = valid_webhook_headers(&live_body);
    assert_eq!(
        sandbox_provider
            .verify_webhook(&headers, &live_body)
            .await
            .expect_err("live payload in sandbox"),
        WebhookError::EnvironmentMismatch
    );
    let event = live_provider
        .verify_webhook(&headers, &live_body)
        .await
        .expect("live payload in live");
    assert_eq!(event.environment, BillingEnvironment::Live);

    let sandbox_body = webhook_body(
        "log_003",
        "checkout.paid",
        true,
        json!({ "checkout": { "id": "bill_123", "status": "PAID" } }),
    );
    let headers = valid_webhook_headers(&sandbox_body);
    assert_eq!(
        live_provider
            .verify_webhook(&headers, &sandbox_body)
            .await
            .expect_err("sandbox payload in live"),
        WebhookError::EnvironmentMismatch
    );
    sandbox_provider
        .verify_webhook(&headers, &sandbox_body)
        .await
        .expect("sandbox payload in sandbox");
}

#[tokio::test]
async fn webhook_rejects_malformed_payloads_after_signature_layers() {
    let provider = provider(
        "https://api.abacatepay.test/v2",
        BillingEnvironment::Sandbox,
    );
    let bodies: Vec<Vec<u8>> = vec![
        b"{not json".to_vec(),
        serde_json::to_vec(&json!({ "id": "log_1", "event": "checkout.paid", "devMode": true }))
            .expect("json"),
        serde_json::to_vec(&json!({ "id": "log_1", "event": "checkout.paid", "data": {} }))
            .expect("json"),
        serde_json::to_vec(&json!({ "id": "log_1", "devMode": true, "data": {} })).expect("json"),
        serde_json::to_vec(&json!({ "id": "log_1", "event": "", "devMode": true, "data": {} }))
            .expect("json"),
        serde_json::to_vec(
            &json!({ "id": "log_1", "event": "checkout.paid", "devMode": true, "data": null }),
        )
        .expect("json"),
        serde_json::to_vec(
            &json!({ "id": "log_1", "event": "checkout.paid", "devMode": true, "data": [] }),
        )
        .expect("json"),
    ];
    for body in bodies {
        let headers = valid_webhook_headers(&body);
        let err = provider
            .verify_webhook(&headers, &body)
            .await
            .expect_err("malformed body");
        assert!(
            matches!(err, WebhookError::MalformedPayload(_)),
            "got {err:?}"
        );
    }

    // A bad signature beats payload parsing: malformed JSON with a bad signature is InvalidSignature.
    let body = b"{not json".to_vec();
    let err = provider
        .verify_webhook(&webhook_headers(Some(WEBHOOK_SECRET), Some("AAAA")), &body)
        .await
        .expect_err("bad signature");
    assert!(matches!(err, WebhookError::InvalidSignature));
}

#[tokio::test]
async fn webhook_extracts_canonical_entity_and_timestamp_with_precedence() {
    let provider = provider(
        "https://api.abacatepay.test/v2",
        BillingEnvironment::Sandbox,
    );

    let event = parse_webhook(
        &provider,
        "checkout.paid",
        json!({
            "billing": { "id": "bill_1", "status": "PAID" },
            "checkout": { "id": "chk_2", "status": "PENDING" },
            "createdAt": "2026-12-19T12:00:00Z",
            "updatedAt": "2026-12-19T12:10:00Z"
        }),
    )
    .await;
    assert_eq!(event.entity_external_id.as_deref(), Some("bill_1"));
    assert_eq!(event.entity_status.as_deref(), Some("PAID"));
    assert_eq!(
        event.event_occurred_at.expect("occurred_at").to_rfc3339(),
        "2026-12-19T12:00:00Z"
    );

    let event = parse_webhook(
        &provider,
        "checkout.paid",
        json!({
            "checkout": { "id": "chk_2", "status": "PAID" },
            "paidAt": "2026-12-19T12:05:00Z",
            "createdAt": "2026-12-19T12:00:00Z"
        }),
    )
    .await;
    assert_eq!(event.entity_external_id.as_deref(), Some("chk_2"));
    assert_eq!(event.entity_status.as_deref(), Some("PAID"));
    assert_eq!(
        event.event_occurred_at.expect("occurred_at").to_rfc3339(),
        "2026-12-19T12:05:00Z"
    );

    let event = parse_webhook(
        &provider,
        "subscription.paid",
        json!({
            "subscription": { "id": "sub_3", "status": "ACTIVE" },
            "updatedAt": "2026-12-19T12:20:00Z"
        }),
    )
    .await;
    assert_eq!(event.entity_external_id.as_deref(), Some("sub_3"));
    assert_eq!(event.entity_status.as_deref(), Some("ACTIVE"));
    assert_eq!(
        event.event_occurred_at.expect("occurred_at").to_rfc3339(),
        "2026-12-19T12:20:00Z"
    );

    let event = parse_webhook(
        &provider,
        "pix.paid",
        json!({ "pixQrCode": { "id": "pix_4", "status": "PAID" } }),
    )
    .await;
    assert_eq!(event.entity_external_id.as_deref(), Some("pix_4"));
    assert_eq!(event.entity_status.as_deref(), Some("PAID"));
    assert_eq!(event.event_occurred_at, None);

    let event = parse_webhook(
        &provider,
        "transparent.paid",
        json!({
            "transparent": { "id": "pix_char_5", "status": "PAID" },
            "createdAt": "2026-12-19T12:00:00Z"
        }),
    )
    .await;
    assert_eq!(event.entity_external_id.as_deref(), Some("pix_char_5"));
    assert_eq!(event.entity_status.as_deref(), Some("PAID"));

    let event = parse_webhook(
        &provider,
        "customer.updated",
        json!({ "id": "cust_6", "status": "ACTIVE" }),
    )
    .await;
    assert_eq!(event.entity_external_id.as_deref(), Some("cust_6"));
    assert_eq!(event.entity_status.as_deref(), Some("ACTIVE"));

    // Container without status falls back to data.status.
    let event = parse_webhook(
        &provider,
        "checkout.paid",
        json!({ "checkout": { "id": "chk_7" }, "status": "PAID" }),
    )
    .await;
    assert_eq!(event.entity_external_id.as_deref(), Some("chk_7"));
    assert_eq!(event.entity_status.as_deref(), Some("PAID"));

    // Nested container timestamp wins over data-level timestamps.
    let event = parse_webhook(
        &provider,
        "checkout.paid",
        json!({
            "checkout": {
                "id": "chk_8",
                "status": "PAID",
                "paidAt": "2026-12-19T12:07:00Z"
            },
            "paidAt": "2026-12-19T12:05:00Z"
        }),
    )
    .await;
    assert_eq!(
        event.event_occurred_at.expect("occurred_at").to_rfc3339(),
        "2026-12-19T12:07:00Z"
    );

    // Top-level payload timestamp works when data has none.
    let body = serde_json::to_vec(&json!({
        "id": "log_root",
        "event": "checkout.paid",
        "devMode": true,
        "createdAt": "2026-12-19T12:30:00Z",
        "data": { "id": "bill_8" }
    }))
    .expect("json");
    let headers = valid_webhook_headers(&body);
    let event = provider
        .verify_webhook(&headers, &body)
        .await
        .expect("root timestamp");
    assert_eq!(
        event.event_occurred_at.expect("occurred_at").to_rfc3339(),
        "2026-12-19T12:30:00Z"
    );

    // Empty or invalid timestamps are ignored.
    let event = parse_webhook(
        &provider,
        "checkout.paid",
        json!({
            "id": "bill_9",
            "paidAt": "not-a-timestamp",
            "createdAt": "2026-12-19T12:00:00Z"
        }),
    )
    .await;
    assert_eq!(
        event.event_occurred_at.expect("occurred_at").to_rfc3339(),
        "2026-12-19T12:00:00Z"
    );
}

#[tokio::test]
async fn manual_redelivery_with_new_event_id_reuses_the_same_dedup_key() {
    let provider = provider(
        "https://api.abacatepay.test/v2",
        BillingEnvironment::Sandbox,
    );

    let first = webhook_body(
        "log_001",
        "checkout.paid",
        true,
        json!({
            "checkout": { "id": "bill_123", "status": "PAID" },
            "paidAt": "2026-12-19T12:05:00Z"
        }),
    );
    let second = webhook_body(
        "log_002",
        "checkout.paid",
        true,
        json!({
            "checkout": { "id": "bill_123", "status": "PAID" },
            "paidAt": "2026-12-19T12:05:00Z"
        }),
    );

    let first_event = provider
        .verify_webhook(&valid_webhook_headers(&first), &first)
        .await
        .expect("first delivery");
    let second_event = provider
        .verify_webhook(&valid_webhook_headers(&second), &second)
        .await
        .expect("manual redelivery");

    assert_eq!(first_event.provider_event_id.as_deref(), Some("log_001"));
    assert_eq!(second_event.provider_event_id.as_deref(), Some("log_002"));
    assert_ne!(
        first_event.provider_event_id,
        second_event.provider_event_id
    );
    assert_ne!(first_event.payload_hash, second_event.payload_hash);
    assert_eq!(
        first_event.dedup_key, second_event.dedup_key,
        "manual redelivery must collide on dedup_key even with a new event id"
    );
    assert_eq!(
        first_event.entity_external_id,
        second_event.entity_external_id
    );
    assert_eq!(first_event.entity_status, second_event.entity_status);
    assert_eq!(
        first_event.event_occurred_at,
        second_event.event_occurred_at
    );
    assert_eq!(first_event.event_type, second_event.event_type);

    // A reformatted redelivery with yet another id keeps the same dedup_key too.
    let reformatted = serde_json::to_vec_pretty(&json!({
        "id": "log_003",
        "event": "checkout.paid",
        "devMode": true,
        "data": {
            "checkout": { "id": "bill_123", "status": "PAID" },
            "paidAt": "2026-12-19T12:05:00Z"
        }
    }))
    .expect("pretty json");
    let reformatted_event = provider
        .verify_webhook(&valid_webhook_headers(&reformatted), &reformatted)
        .await
        .expect("reformatted redelivery");
    assert_eq!(
        reformatted_event.dedup_key, first_event.dedup_key,
        "body formatting must not change dedup_key"
    );
    assert_ne!(reformatted_event.payload_hash, first_event.payload_hash);
}

#[tokio::test]
async fn payment_kind_is_subscription_cycle_only_when_subscription_id_present() {
    let mock = MockServer::start(|request| {
        assert_eq!(request.method, "GET");
        let query = request.query.as_deref().unwrap_or_default();
        let id = query.strip_prefix("id=").unwrap_or(query);
        let subscription = if id == "bill_sub" {
            Value::String("sub_42".to_owned())
        } else {
            Value::Null
        };
        (
            StatusCode::OK,
            json!({
                "success": true,
                "error": null,
                "data": {
                    "id": id,
                    "status": "PAID",
                    "amount": 1990,
                    "refundedAmount": 0,
                    "currency": "BRL",
                    "customerId": "cust_42",
                    "subscriptionId": subscription,
                    "metadata": { "account_id": ACCOUNT_ID },
                    "updatedAt": "2026-12-19T12:05:00Z",
                    "createdAt": "2026-12-19T12:00:00Z"
                }
            }),
        )
    })
    .await;
    let provider = provider(&mock.base_url, BillingEnvironment::Sandbox);

    let recurring = provider
        .reconcile_payment("bill_sub")
        .await
        .expect("subscription payment");
    assert_eq!(recurring.kind, PaymentKind::SubscriptionCycle);
    assert_eq!(
        recurring.provider_subscription_id.as_deref(),
        Some("sub_42")
    );

    let one_time = provider
        .reconcile_payment("bill_one")
        .await
        .expect("one-time payment");
    assert_eq!(one_time.kind, PaymentKind::OneTime);
    assert_eq!(one_time.provider_subscription_id, None);
}

#[tokio::test]
async fn secret_straddling_error_truncation_boundary_is_redacted_before_truncating() {
    let secret = API_KEY;
    let mut raw = String::from("\"");
    raw.push_str(&"x".repeat(505));
    raw.push_str(secret);
    raw.push('"');
    let mock = MockServer::start(move |_| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Value::String(raw.clone()),
        )
    })
    .await;
    let provider = provider(&mock.base_url, BillingEnvironment::Sandbox);
    let error = provider
        .create_checkout(checkout_request(
            PaymentMethodKind::Card,
            BillingInterval::OneTime,
        ))
        .await
        .expect_err("server error");
    match error {
        BillingError::Provider { status, message } => {
            assert_eq!(status, Some(500));
            assert!(message.contains("[red"), "message: {message}");
            assert!(!message.contains("ak_t"), "leaked secret prefix: {message}");
            assert!(!message.contains(secret), "leaked full secret: {message}");
            assert_eq!(message.chars().count(), 512);
        }
        other => panic!("unexpected error: {other:?}"),
    }
}

#[tokio::test]
async fn refund_status_mapping_handles_pending_processing_and_fails_closed_on_unknown() {
    let mock = MockServer::start(|request| {
        assert_eq!(request.method, "POST");
        let id = request.body["id"].as_str().unwrap_or_default();
        let status = match id {
            "bill_pending" => "PENDING",
            "bill_processing" => "PROCESSING",
            _ => "SOMETHING_NEW",
        };
        (
            StatusCode::OK,
            json!({
                "success": true,
                "error": null,
                "data": {
                    "id": format!("refund_{id}"),
                    "status": status,
                    "amount": 1990,
                    "createdAt": "2026-12-19T12:00:00Z"
                }
            }),
        )
    })
    .await;
    let provider = provider(&mock.base_url, BillingEnvironment::Sandbox);

    for (id, expected) in [
        ("bill_pending", PaymentStatus::RefundPending),
        ("bill_processing", PaymentStatus::RefundPending),
    ] {
        let refund = provider
            .refund_payment(RefundRequest {
                account_id: account_id(),
                provider_payment_id: id.to_owned(),
                amount: None,
                reason: None,
                idempotency_key: None,
            })
            .await
            .expect("pending-processing refund");
        assert_eq!(refund.status, expected, "{id}");
    }

    let error = provider
        .refund_payment(RefundRequest {
            account_id: account_id(),
            provider_payment_id: "bill_unknown".to_owned(),
            amount: None,
            reason: None,
            idempotency_key: None,
        })
        .await
        .expect_err("unknown refund status must fail closed");
    match error {
        BillingError::Provider { status, message } => {
            assert_eq!(status, None);
            assert!(
                message.contains("unknown AbacatePay refund status"),
                "{message}"
            );
        }
        other => panic!("unexpected error: {other:?}"),
    }
}

#[tokio::test]
async fn webhook_rejects_duplicate_secret_or_signature_headers() {
    let body = webhook_body(
        "log_dup",
        "checkout.paid",
        true,
        json!({ "checkout": { "id": "bill_dup", "status": "PAID" } }),
    );
    let signature = sign_webhook(WEBHOOK_PUBLIC_KEY, &body);

    let provider = provider("http://127.0.0.1:1/v2", BillingEnvironment::Sandbox);

    let mut duplicate_secret = valid_webhook_headers(&body);
    duplicate_secret.append(
        WEBHOOK_SECRET_HEADER,
        HeaderValue::from_str(WEBHOOK_SECRET).expect("secret header"),
    );
    let err = provider
        .verify_webhook(&duplicate_secret, &body)
        .await
        .expect_err("duplicate secret header");
    assert!(matches!(err, WebhookError::InvalidSignature), "{err:?}");

    let mut duplicate_signature = valid_webhook_headers(&body);
    duplicate_signature.append(
        WEBHOOK_SIGNATURE_HEADER,
        HeaderValue::from_str(&signature).expect("signature header"),
    );
    let err = provider
        .verify_webhook(&duplicate_signature, &body)
        .await
        .expect_err("duplicate signature header");
    assert!(matches!(err, WebhookError::InvalidSignature), "{err:?}");
}
