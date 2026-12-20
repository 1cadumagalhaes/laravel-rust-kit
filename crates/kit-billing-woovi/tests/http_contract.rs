//! HTTP contract tests against a fake Woovi API.
//!
//! Every case asserts the exact request the adapter produces (method, path,
//! headers, JSON body) and the canonical mapping of the response.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::{Json, Router};
use kit_billing_woovi::{MAX_SAFE_CENTAVOS, WooviBillingProvider, WooviConfig};
use kit_core::billing::{
    BillingEnvironment, BillingError, BillingInterval, BillingProvider, BillingProviderId,
    CancelSubscriptionRequest, CountryCode, CreateCheckoutRequest, CurrencyCode, Money,
    PayerMetadata, PaymentKind, PaymentMethodKind, PaymentStatus, RefundRequest,
    SubscriptionStatus,
};
use kit_core::tenancy::AccountId;
use serde_json::{Value, json};

const APP_ID: &str = "app_secret_live_123";
const HMAC_SECRET: &str = "whsec_hmac_secret_456";
const AUTH_HEADER: &str = "origin_secret_789";
const ACCOUNT_ID: &str = "0190a5b0-0000-7000-8000-000000000001";
const CPF: &str = "123.456.789-09";
const CPF_DIGITS: &str = "12345678909";

type Responder = Arc<dyn Fn(&RecordedRequest) -> (StatusCode, Value) + Send + Sync>;

#[derive(Clone, Debug)]
struct RecordedRequest {
    method: String,
    path: String,
    authorization: Option<String>,
    body: Value,
}

#[derive(Clone)]
struct AppState {
    responder: Responder,
    requests: Arc<Mutex<Vec<RecordedRequest>>>,
}

async fn handle(State(state): State<AppState>, request: axum::extract::Request) -> Response {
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
        authorization,
        body,
    };
    state
        .requests
        .lock()
        .expect("mock requests mutex")
        .push(recorded.clone());
    let (status, payload) = (state.responder)(&recorded);
    // `Value::Null` means "no body at all", which is what a 204 looks like.
    if payload.is_null() {
        return (status, axum::body::Body::empty()).into_response();
    }
    (status, Json(payload)).into_response()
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
            base_url: format!("http://{addr}"),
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

fn config(base_url: &str, environment: BillingEnvironment) -> WooviConfig {
    WooviConfig::new(APP_ID, environment)
        .api_base_url(base_url)
        .webhook_hmac_secret(HMAC_SECRET)
        .webhook_auth_header(AUTH_HEADER)
}

fn provider(base_url: &str, environment: BillingEnvironment) -> WooviBillingProvider {
    WooviBillingProvider::new(config(base_url, environment)).expect("provider config")
}

fn account_id() -> AccountId {
    AccountId::parse(ACCOUNT_ID).expect("test account id")
}

fn payer() -> PayerMetadata {
    PayerMetadata {
        email: "ada@example.test".to_owned(),
        name: Some("Ada Lovelace".to_owned()),
        tax_id: Some(CPF.to_owned()),
        tax_id_type: Some("br_cpf".to_owned()),
        phone: Some("+55 11 99999-0000".to_owned()),
        country: Some(CountryCode::BR),
        extra: BTreeMap::new(),
    }
}

fn checkout_request(method: PaymentMethodKind, interval: BillingInterval) -> CreateCheckoutRequest {
    CreateCheckoutRequest {
        account_id: account_id(),
        plan_key: "pro".to_owned(),
        provider_price_id: "price_123".to_owned(),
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

fn charge_response(correlation_id: &str, status: &str, value: i64) -> Value {
    json!({
        "charge": {
            "id": "ch_abc123",
            "correlationID": correlation_id,
            "status": status,
            "value": value,
            "brCode": "00020101021226870014br.gov.bcb.pix2565qr-h.woovi.digital/qr/v2/cob/464b5204000053039865802BR",
            "paymentLinkUrl": "https://woovi.dev/pay/ch_abc123",
            "expiresAt": "2026-12-20T12:00:00Z",
            "createdAt": "2026-12-19T12:00:00Z"
        }
    })
}

#[tokio::test]
async fn one_time_charge_posts_typed_body_and_maps_response() {
    let mock = MockServer::start(|request| {
        assert_eq!(request.method, "POST");
        assert_eq!(request.path, "/api/v1/charge");
        (StatusCode::OK, charge_response("corr_123", "ACTIVE", 12990))
    })
    .await;
    let provider = WooviBillingProvider::new(
        config(&mock.base_url, BillingEnvironment::Sandbox).ensure_same_tax_id(true),
    )
    .expect("provider");

    let mut req = checkout_request(PaymentMethodKind::PixManual, BillingInterval::OneTime);
    req.metadata
        .insert("expires_in".to_owned(), "600".to_owned());
    let session = provider.create_checkout(req).await.expect("one-time charge");

    assert_eq!(session.provider, BillingProviderId::Woovi);
    assert_eq!(session.environment, BillingEnvironment::Sandbox);
    assert_eq!(session.external_id, "ch_abc123");
    assert_eq!(session.url, "https://woovi.dev/pay/ch_abc123");
    assert_eq!(
        session.qr_code.as_deref(),
        Some("00020101021226870014br.gov.bcb.pix2565qr-h.woovi.digital/qr/v2/cob/464b5204000053039865802BR")
    );
    assert_eq!(session.amount, Money::new(12990, CurrencyCode::BRL));
    assert_eq!(
        session.expires_at.expect("expires_at").to_rfc3339(),
        "2026-12-20T12:00:00Z"
    );
    assert_eq!(session.raw_status.as_deref(), Some("ACTIVE"));
    assert_eq!(session.client_secret, None);

    let requests = mock.requests();
    assert_eq!(requests.len(), 1);
    let request = &requests[0];
    // Woovi wants the raw AppID: no `Bearer ` prefix.
    assert_eq!(request.authorization.as_deref(), Some(APP_ID));
    assert!(
        !request.authorization.as_deref().unwrap_or_default().starts_with("Bearer "),
        "Woovi must not receive a Bearer prefix"
    );
    assert_eq!(request.body["correlationID"], "corr_123");
    assert_eq!(request.body["value"], 12990);
    assert_eq!(request.body["ensureSameTaxID"], true);
    assert_eq!(request.body["expiresIn"], 600);
    assert_eq!(request.body["customer"]["name"], "Ada Lovelace");
    assert_eq!(request.body["customer"]["taxID"], CPF_DIGITS);
    assert_eq!(request.body["customer"]["phone"], "5511999990000");
    assert_eq!(request.body["customer"]["email"], "ada@example.test");

    let additional_info = request.body["additionalInfo"]
        .as_array()
        .expect("additionalInfo array");
    let entries: Vec<(&str, &str)> = additional_info
        .iter()
        .map(|entry| {
            (
                entry["key"].as_str().expect("key"),
                entry["value"].as_str().expect("value"),
            )
        })
        .collect();
    assert!(entries.contains(&("account_id", ACCOUNT_ID)), "{entries:?}");
    assert!(entries.contains(&("plan_key", "pro")), "{entries:?}");
    assert!(entries.contains(&("provider_price_id", "price_123")), "{entries:?}");
    assert!(entries.contains(&("source", "checkout_test")), "{entries:?}");
}

#[tokio::test]
async fn charge_without_envelope_or_link_uses_br_code_as_url() {
    let mock = MockServer::start(|_| {
        (
            StatusCode::OK,
            json!({
                "id": "ch_top",
                "correlationID": "corr_top",
                "status": "ACTIVE",
                "value": 5000,
                "brCode": "00020126emergencypix"
            }),
        )
    })
    .await;
    let provider = provider(&mock.base_url, BillingEnvironment::Live);

    let mut req = checkout_request(PaymentMethodKind::PixManual, BillingInterval::OneTime);
    req.payer = None;
    let session = provider.create_checkout(req).await.expect("charge");
    assert_eq!(session.external_id, "ch_top");
    assert_eq!(session.url, "00020126emergencypix");
    assert_eq!(session.qr_code.as_deref(), Some("00020126emergencypix"));
    assert_eq!(session.amount, Money::new(5000, CurrencyCode::BRL));

    let request = &mock.requests()[0];
    // No payer means no customer object, and `ensureSameTaxID` stays off.
    assert!(request.body.get("customer").is_none(), "{:?}", request.body);
    assert!(
        request.body.get("ensureSameTaxID").is_none(),
        "{:?}",
        request.body
    );
}

#[tokio::test]
async fn checkout_rejects_unsupported_requests_before_any_http_call() {
    let mock = MockServer::start(|_| (StatusCode::OK, json!({}))).await;
    let provider = provider(&mock.base_url, BillingEnvironment::Sandbox);

    type Case = (CreateCheckoutRequest, fn(&BillingError) -> bool);
    let cases: [Case; 8] = [
        (
            {
                let mut req = checkout_request(PaymentMethodKind::PixManual, BillingInterval::OneTime);
                req.amount = Money::new(12990, CurrencyCode::USD);
                req
            },
            |error| matches!(error, BillingError::InvalidRequest(m) if m.contains("BRL")),
        ),
        (
            {
                let mut req = checkout_request(PaymentMethodKind::PixManual, BillingInterval::OneTime);
                req.amount = Money::new(-1, CurrencyCode::BRL);
                req
            },
            |error| matches!(error, BillingError::InvalidRequest(m) if m.contains("negative")),
        ),
        (
            {
                let mut req = checkout_request(PaymentMethodKind::PixManual, BillingInterval::OneTime);
                req.amount = Money::new(MAX_SAFE_CENTAVOS + 1, CurrencyCode::BRL);
                req
            },
            |error| matches!(error, BillingError::InvalidRequest(m) if m.contains("safe")),
        ),
        (
            {
                let mut req = checkout_request(PaymentMethodKind::PixManual, BillingInterval::OneTime);
                req.trial_days = Some(7);
                req
            },
            |error| matches!(error, BillingError::UnsupportedCapability("free_trials")),
        ),
        (
            checkout_request(PaymentMethodKind::Card, BillingInterval::OneTime),
            |error| matches!(error, BillingError::UnsupportedCapability("payment_method")),
        ),
        (
            checkout_request(PaymentMethodKind::Boleto, BillingInterval::OneTime),
            |error| matches!(error, BillingError::UnsupportedCapability("payment_method")),
        ),
        (
            checkout_request(PaymentMethodKind::Other, BillingInterval::Monthly),
            |error| matches!(error, BillingError::UnsupportedCapability("payment_method")),
        ),
        (
            checkout_request(PaymentMethodKind::PixAutomatico, BillingInterval::OneTime),
            |error| matches!(error, BillingError::InvalidRequest(m) if m.contains("recurring")),
        ),
    ];

    for (index, (request, matches_error)) in cases.into_iter().enumerate() {
        let error = provider
            .create_checkout(request)
            .await
            .expect_err("request must be rejected");
        assert!(matches_error(&error), "case {index} produced {error:?}");
    }

    // The maximum safe value is accepted (and never sent, because the mock
    // answers with an empty envelope).
    let mut max_amount = checkout_request(PaymentMethodKind::PixManual, BillingInterval::OneTime);
    max_amount.amount = Money::new(MAX_SAFE_CENTAVOS, CurrencyCode::BRL);
    let error = provider
        .create_checkout(max_amount)
        .await
        .expect_err("empty envelope");
    assert!(matches!(error, BillingError::Provider { .. }), "{error:?}");

    assert_eq!(
        mock.requests().len(),
        1,
        "only the in-range amount may reach the network"
    );
}

#[tokio::test]
async fn checkout_rejects_zero_amount_before_any_http_request() {
    let mock = MockServer::start(|_| panic!("Woovi must not be called")).await;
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
async fn pwyw_one_time_charge_forwards_custom_value() {
    let mock = MockServer::start(|request| {
        assert_eq!(request.method, "POST");
        assert_eq!(request.path, "/api/v1/charge");
        (StatusCode::OK, charge_response("corr_pwyw", "ACTIVE", 2750))
    })
    .await;
    let provider = provider(&mock.base_url, BillingEnvironment::Sandbox);

    let mut req = checkout_request(PaymentMethodKind::PixManual, BillingInterval::OneTime);
    req.amount = Money::new(2750, CurrencyCode::BRL);
    req.correlation_id = Some("corr_pwyw".to_owned());
    req.metadata
        .insert("pricing_mode".to_owned(), "pay_what_you_want".to_owned());

    let session = provider
        .create_checkout(req)
        .await
        .expect("PWYW one-time charge");

    assert_eq!(session.amount, Money::new(2750, CurrencyCode::BRL));
    let requests = mock.requests();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].body["value"], 2750);
    let entries: Vec<(&str, &str)> = requests[0].body["additionalInfo"]
        .as_array()
        .expect("additionalInfo array")
        .iter()
        .map(|entry| {
            (
                entry["key"].as_str().expect("key"),
                entry["value"].as_str().expect("value"),
            )
        })
        .collect();
    assert!(
        entries.contains(&("pricing_mode", "pay_what_you_want")),
        "{entries:?}"
    );
}

#[tokio::test]
async fn recurring_pix_automatico_posts_pix_recurring_options_and_requires_tax_id() {
    let mock = MockServer::start(|request| {
        assert_eq!(request.method, "POST");
        assert_eq!(request.path, "/api/v1/subscriptions");
        (
            StatusCode::OK,
            json!({
                "subscription": {
                    "globalID": "UGF5bWVudFN1YnNjcmlwdGlvbjo2ODljYWZlMWQ3OTQzYWM2NDI1MTg1NGY=",
                    "correlationID": "corr_sub",
                    "status": "ACTIVE",
                    "value": 12990,
                    "frequency": "MONTHLY",
                    "paymentLinkUrl": "https://woovi.dev/pay/sub_123",
                    "pixRecurring": {
                        "emv": "00020126pixautomatico",
                        "status": "CREATED"
                    }
                }
            }),
        )
    })
    .await;
    let provider = provider(&mock.base_url, BillingEnvironment::Sandbox);

    // Pix Automático requires a CPF/CNPJ, rejected before any HTTP call.
    let mut without_tax_id =
        checkout_request(PaymentMethodKind::PixAutomatico, BillingInterval::Monthly);
    without_tax_id.payer = Some(PayerMetadata {
        tax_id: None,
        tax_id_type: None,
        ..payer()
    });
    let error = provider
        .create_checkout(without_tax_id)
        .await
        .expect_err("tax id required");
    assert!(
        matches!(&error, BillingError::InvalidRequest(message) if message.contains("tax_id")),
        "{error:?}"
    );
    assert!(mock.requests().is_empty());

    let mut req = checkout_request(PaymentMethodKind::PixAutomatico, BillingInterval::Monthly);
    req.metadata.insert(
        "pix_recurring_journey".to_owned(),
        "ONLY_RECURRENCY".to_owned(),
    );
    req.metadata.insert(
        "pix_recurring_retry_policy".to_owned(),
        "THREE_RETRIES_7_DAYS".to_owned(),
    );
    req.metadata.insert(
        "day_generate_charge".to_owned(),
        "2026-02-22T00:00:00.000Z".to_owned(),
    );
    let session = provider.create_checkout(req).await.expect("subscription");

    assert_eq!(
        session.external_id,
        "UGF5bWVudFN1YnNjcmlwdGlvbjo2ODljYWZlMWQ3OTQzYWM2NDI1MTg1NGY="
    );
    assert_eq!(session.url, "https://woovi.dev/pay/sub_123");
    assert_eq!(session.qr_code.as_deref(), Some("00020126pixautomatico"));
    assert_eq!(session.amount, Money::new(12990, CurrencyCode::BRL));
    assert_eq!(session.raw_status.as_deref(), Some("ACTIVE"));

    let request = &mock.requests()[0];
    assert_eq!(request.body["type"], "PIX_RECURRING");
    assert_eq!(request.body["frequency"], "MONTHLY");
    assert_eq!(request.body["value"], 12990);
    assert_eq!(request.body["customer"]["taxID"], CPF_DIGITS);
    assert_eq!(
        request.body["pixRecurringOptions"]["journey"],
        "ONLY_RECURRENCY"
    );
    assert_eq!(
        request.body["pixRecurringOptions"]["retryPolicy"],
        "THREE_RETRIES_7_DAYS"
    );
    assert_eq!(
        request.body["dayGenerateCharge"],
        "2026-02-22T00:00:00.000Z"
    );
}

#[tokio::test]
async fn recurring_pix_manual_posts_subscription_without_pix_recurring() {
    let mock = MockServer::start(|request| {
        assert_eq!(request.method, "POST");
        assert_eq!(request.path, "/api/v1/subscriptions");
        (
            StatusCode::OK,
            json!({
                "subscription": {
                    "globalID": "global_pix_manual",
                    "status": "PENDING",
                    "value": 4990,
                    "frequency": "ANNUALLY",
                    "paymentLinkUrl": "https://woovi.dev/pay/manual"
                }
            }),
        )
    })
    .await;
    let provider = provider(&mock.base_url, BillingEnvironment::Sandbox);

    let mut req = checkout_request(PaymentMethodKind::PixManual, BillingInterval::Annually);
    req.amount = Money::new(4990, CurrencyCode::BRL);
    req.payer = Some(PayerMetadata {
        tax_id: None,
        tax_id_type: None,
        phone: None,
        ..payer()
    });
    let session = provider.create_checkout(req).await.expect("manual subscription");
    assert_eq!(session.external_id, "global_pix_manual");
    assert_eq!(session.qr_code, None);

    // When `ensure_same_tax_id` is enabled, recurring PixManual also requires `tax_id`.
    let strict_provider = WooviBillingProvider::new(
        WooviConfig::new(APP_ID, BillingEnvironment::Sandbox)
            .api_base_url(&mock.base_url)
            .ensure_same_tax_id(true),
    )
    .expect("strict provider");
    let mut strict_req = checkout_request(PaymentMethodKind::PixManual, BillingInterval::Monthly);
    strict_req.payer = Some(PayerMetadata {
        tax_id: None,
        tax_id_type: None,
        phone: None,
        ..payer()
    });
    let error = strict_provider
        .create_checkout(strict_req)
        .await
        .expect_err("ensure_same_tax_id requires tax_id on recurring PixManual");
    assert!(
        matches!(error, BillingError::InvalidRequest(ref m) if m.contains("tax_id")),
        "{error:?}"
    );
    assert_eq!(mock.requests().len(), 1);
    assert_eq!(session.raw_status.as_deref(), Some("PENDING"));

    let request = &mock.requests()[0];
    assert_eq!(request.body["frequency"], "ANNUALLY");
    assert!(
        request.body.get("type").is_none(),
        "manual recurring Pix sends no PIX_RECURRING type: {:?}",
        request.body
    );
    assert!(
        request.body.get("pixRecurringOptions").is_none(),
        "{:?}",
        request.body
    );
    assert!(request.body["customer"].get("taxID").is_none());
}

#[tokio::test]
async fn cancel_subscription_rejects_at_period_end_and_encodes_the_identifier() {
    let mock = MockServer::start(|request| {
        assert_eq!(request.method, "DELETE");
        assert_eq!(request.path, "/api/v1/subscriptions/sub%20id%2F..%2Fx");
        (
            StatusCode::OK,
            json!({
                "subscription": {
                    "globalID": "global_canceled",
                    "status": "CANCELED",
                    "value": 12990,
                    "frequency": "MONTHLY",
                    "canceledAt": "2026-12-19T15:00:00Z"
                }
            }),
        )
    })
    .await;
    let provider = provider(&mock.base_url, BillingEnvironment::Sandbox);

    let error = provider
        .cancel_subscription(CancelSubscriptionRequest {
            account_id: account_id(),
            provider_subscription_id: "global_canceled".to_owned(),
            at_period_end: true,
        })
        .await
        .expect_err("cancel-at-period-end unsupported");
    assert_eq!(
        error,
        BillingError::UnsupportedCapability("cancel_at_period_end")
    );

    for bad_id in ["", "   ", ".", ".."] {
        let error = provider
            .cancel_subscription(CancelSubscriptionRequest {
                account_id: account_id(),
                provider_subscription_id: bad_id.to_owned(),
                at_period_end: false,
            })
            .await
            .expect_err("bad identifier");
        assert!(
            matches!(error, BillingError::InvalidRequest(_)),
            "`{bad_id}` produced {error:?}"
        );
    }
    assert!(mock.requests().is_empty(), "no HTTP before validation passes");

    let subscription = provider
        .cancel_subscription(CancelSubscriptionRequest {
            account_id: account_id(),
            provider_subscription_id: "sub id/../x".to_owned(),
            at_period_end: false,
        })
        .await
        .expect("immediate cancel");
    assert_eq!(subscription.status, SubscriptionStatus::Canceled);
    assert_eq!(subscription.provider_subscription_id, "global_canceled");
    assert_eq!(subscription.payment_method_kind, PaymentMethodKind::PixManual);
    assert_eq!(subscription.amount, Money::new(12990, CurrencyCode::BRL));
    assert_eq!(
        subscription.canceled_at.expect("canceled_at").to_rfc3339(),
        "2026-12-19T15:00:00Z"
    );
    assert!(!subscription.cancel_at_period_end);
    assert_eq!(mock.requests().len(), 1);
}

#[tokio::test]
async fn cancel_subscription_accepts_an_empty_success_body() {
    let mock = MockServer::start(|_| (StatusCode::NO_CONTENT, Value::Null)).await;
    let provider = provider(&mock.base_url, BillingEnvironment::Sandbox);
    let subscription = provider
        .cancel_subscription(CancelSubscriptionRequest {
            account_id: account_id(),
            provider_subscription_id: "global_gone".to_owned(),
            at_period_end: false,
        })
        .await
        .expect("204 cancel");
    assert_eq!(subscription.status, SubscriptionStatus::Canceled);
    assert_eq!(subscription.provider_subscription_id, "global_gone");
    assert_eq!(subscription.raw_status, None);
}

#[tokio::test]
async fn partial_refund_posts_value_and_truncates_the_comment() {
    let long_reason = "customer asked for a partial refund ".repeat(10);
    let mock = MockServer::start(move |request| {
        assert_eq!(request.method, "POST");
        assert_eq!(request.path, "/api/v1/charge/ch_abc123/refund");
        assert_eq!(request.body["correlationID"], "idem_key_1");
        assert_eq!(request.body["value"], 5000);
        assert_eq!(
            request.body["comment"].as_str().expect("comment").chars().count(),
            140
        );
        (
            StatusCode::OK,
            json!({
                "refund": {
                    "status": "IN_PROCESSING",
                    "value": 5000,
                    "correlationID": "idem_key_1",
                    "createdAt": "2026-12-19T12:30:00Z"
                }
            }),
        )
    })
    .await;
    let provider = provider(&mock.base_url, BillingEnvironment::Live);

    let refund = provider
        .refund_payment(RefundRequest {
            account_id: account_id(),
            provider_payment_id: "ch_abc123".to_owned(),
            amount: Some(Money::new(5000, CurrencyCode::BRL)),
            reason: Some(long_reason),
            idempotency_key: Some("idem_key_1".to_owned()),
        })
        .await
        .expect("partial refund");
    assert_eq!(refund.provider, BillingProviderId::Woovi);
    assert_eq!(refund.environment, BillingEnvironment::Live);
    assert_eq!(refund.provider_payment_id, "ch_abc123");
    assert_eq!(refund.provider_refund_id, "idem_key_1");
    assert_eq!(refund.amount, Money::new(5000, CurrencyCode::BRL));
    assert_eq!(refund.status, PaymentStatus::RefundPending);
    assert_eq!(refund.raw_status.as_deref(), Some("IN_PROCESSING"));
    assert_eq!(
        refund.created_at.expect("created_at").to_rfc3339(),
        "2026-12-19T12:30:00Z"
    );
    assert_eq!(mock.requests().len(), 1);
}

#[tokio::test]
async fn full_refund_omits_value_and_generates_a_correlation_id() {
    let mock = MockServer::start(|request| {
        assert!(
            request.body.get("value").is_none(),
            "a full refund sends no value: {:?}",
            request.body
        );
        let correlation_id = request.body["correlationID"]
            .as_str()
            .expect("correlationID")
            .to_owned();
        // Generated ids are UUIDv7 so they sort by creation time.
        let uuid = uuid::Uuid::parse_str(&correlation_id).expect("uuid");
        assert_eq!(uuid.get_version_num(), 7, "{correlation_id}");
        (
            StatusCode::OK,
            json!({
                "refund": { "status": "CONFIRMED", "value": 12990 }
            }),
        )
    })
    .await;
    let provider = provider(&mock.base_url, BillingEnvironment::Live);

    let refund = provider
        .refund_payment(RefundRequest {
            account_id: account_id(),
            provider_payment_id: "ch_abc123".to_owned(),
            amount: None,
            reason: None,
            idempotency_key: None,
        })
        .await
        .expect("full refund");
    assert_eq!(refund.status, PaymentStatus::Refunded);
    assert_eq!(refund.amount, Money::new(12990, CurrencyCode::BRL));
    assert_eq!(refund.provider_refund_id.len(), 36);
    assert!(refund.raw_status.as_deref() == Some("CONFIRMED"));
    assert!(mock.requests()[0].body.get("comment").is_none());
}

#[tokio::test]
async fn refund_rejects_invalid_amounts_and_identifiers_before_http() {
    let mock = MockServer::start(|_| (StatusCode::OK, json!({}))).await;
    let provider = provider(&mock.base_url, BillingEnvironment::Live);

    let base = RefundRequest {
        account_id: account_id(),
        provider_payment_id: "ch_abc123".to_owned(),
        amount: Some(Money::new(5000, CurrencyCode::BRL)),
        reason: None,
        idempotency_key: None,
    };

    for (amount, expected) in [
        (Money::new(5000, CurrencyCode::USD), "BRL"),
        (Money::new(0, CurrencyCode::BRL), "positive"),
        (Money::new(-10, CurrencyCode::BRL), "positive"),
        (Money::new(MAX_SAFE_CENTAVOS + 1, CurrencyCode::BRL), "positive"),
    ] {
        let error = provider
            .refund_payment(RefundRequest {
                amount: Some(amount),
                ..base.clone()
            })
            .await
            .expect_err("invalid amount");
        match error {
            BillingError::InvalidRequest(message) => {
                assert!(message.contains(expected), "{message}");
            }
            other => panic!("unexpected error: {other:?}"),
        }
    }

    for bad_id in ["", "  ", ".", ".."] {
        let error = provider
            .refund_payment(RefundRequest {
                provider_payment_id: bad_id.to_owned(),
                ..base.clone()
            })
            .await
            .expect_err("bad identifier");
        assert!(matches!(error, BillingError::InvalidRequest(_)), "{error:?}");
    }

    assert!(mock.requests().is_empty(), "no HTTP for rejected refunds");
}

#[tokio::test]
async fn reconcile_payment_maps_every_status_and_parses_additional_info() {
    const STATUSES: [(&str, &str, PaymentStatus); 12] = [
        ("active", "ACTIVE", PaymentStatus::Pending),
        ("completed", "COMPLETED", PaymentStatus::Succeeded),
        ("expired", "EXPIRED", PaymentStatus::Expired),
        ("refund_pending", "REFUND_PENDING", PaymentStatus::RefundPending),
        ("in_processing", "IN_PROCESSING", PaymentStatus::RefundPending),
        ("refunded", "REFUNDED", PaymentStatus::Refunded),
        ("partial", "PARTIALLY_REFUNDED", PaymentStatus::PartiallyRefunded),
        ("failed", "FAILED", PaymentStatus::Failed),
        ("rejected", "REJECTED", PaymentStatus::Failed),
        ("canceled", "CANCELED", PaymentStatus::Failed),
        ("disputed", "DISPUTED", PaymentStatus::Disputed),
        ("med", "MED", PaymentStatus::Disputed),
    ];

    let mock = MockServer::start(|request| {
        assert_eq!(request.method, "GET");
        let id = request
            .path
            .strip_prefix("/api/v1/charge/")
            .expect("charge path");
        let raw_status = STATUSES
            .iter()
            .find(|(key, _, _)| *key == id)
            .map(|(_, raw, _)| *raw)
            .unwrap_or("ACTIVE");
        let subscription = if id == "partial" {
            json!("global_sub_1")
        } else {
            Value::Null
        };
        (
            StatusCode::OK,
            json!({
                "charge": {
                    "id": id,
                    "correlationID": "corr_lookup",
                    "status": raw_status,
                    "value": 12990,
                    "currency": "BRL",
                    "refundedValue": 1000,
                    "paymentLinkUrl": "https://woovi.dev/pay/x",
                    "subscriptionID": subscription,
                    "additionalInfo": [
                        { "key": "account_id", "value": ACCOUNT_ID },
                        { "key": "plan_key", "value": "pro" }
                    ],
                    "customer": { "correlationID": "cust_corr_9" },
                    "paidAt": "2026-12-19T12:01:00Z",
                    "expiresAt": "2026-12-20T12:00:00Z",
                    "updatedAt": "2026-12-19T12:05:00Z",
                    "createdAt": "2026-12-19T12:00:00Z"
                }
            }),
        )
    })
    .await;
    let provider = provider(&mock.base_url, BillingEnvironment::Sandbox);

    for (id, _raw, expected) in STATUSES {
        let payment = provider.reconcile_payment(id).await.expect("payment");
        assert_eq!(payment.provider, BillingProviderId::Woovi);
        assert_eq!(payment.provider_payment_id, id);
        assert_eq!(payment.status, expected, "status for `{id}`");
        assert_eq!(payment.amount, Money::new(12990, CurrencyCode::BRL));
        assert_eq!(payment.refunded_amount, Money::new(1000, CurrencyCode::BRL));
        assert_eq!(payment.account_id, Some(account_id()));
        assert_eq!(payment.correlation_id.as_deref(), Some("corr_lookup"));
        assert_eq!(payment.provider_customer_id.as_deref(), Some("cust_corr_9"));
        assert_eq!(
            payment.paid_at.expect("paid_at").to_rfc3339(),
            "2026-12-19T12:01:00Z"
        );
        assert_eq!(
            payment.expires_at.expect("expires_at").to_rfc3339(),
            "2026-12-20T12:00:00Z"
        );
        assert_eq!(
            payment.provider_updated_at.expect("updated_at").to_rfc3339(),
            "2026-12-19T12:05:00Z"
        );
        assert!(payment.raw_status.is_some());
        if id == "partial" {
            assert_eq!(payment.kind, PaymentKind::SubscriptionCycle);
            assert_eq!(
                payment.provider_subscription_id.as_deref(),
                Some("global_sub_1")
            );
        } else {
            assert_eq!(payment.kind, PaymentKind::OneTime);
            assert_eq!(payment.provider_subscription_id, None);
        }
    }

    // An unknown status fails closed to `Pending` instead of inventing success.
    let payment = provider.reconcile_payment("unmapped").await.expect("payment");
    assert_eq!(payment.status, PaymentStatus::Pending);
    assert_eq!(mock.requests().len(), STATUSES.len() + 1);
}

#[tokio::test]
async fn reserved_metadata_keys_are_filtered_from_additional_info() {
    let mock = MockServer::start(|_| {
        (
            StatusCode::OK,
            json!({
                "charge": {
                    "id": "ch_reserved",
                    "status": "ACTIVE",
                    "value": 12990,
                    "brCode": "00020126reserved"
                }
            }),
        )
    })
    .await;
    let provider = provider(&mock.base_url, BillingEnvironment::Sandbox);

    let mut req = checkout_request(PaymentMethodKind::PixManual, BillingInterval::OneTime);
    req.metadata.insert(
        "account_id".to_owned(),
        "00000000-0000-0000-0000-000000000000".to_owned(),
    );
    req.metadata
        .insert("PLAN_KEY".to_owned(), "spoofed_enterprise".to_owned());
    req.metadata
        .insert("provider_price_id".to_owned(), "spoofed_price".to_owned());
    req.metadata
        .insert("tenant_note".to_owned(), "kept".to_owned());

    provider.create_checkout(req).await.expect("charge");
    let recorded = mock.requests();
    let entries: Vec<(&str, &str)> = recorded[0].body["additionalInfo"]
        .as_array()
        .expect("additionalInfo")
        .iter()
        .map(|item| {
            (
                item["key"].as_str().expect("key"),
                item["value"].as_str().expect("value"),
            )
        })
        .collect();
    assert_eq!(
        entries
            .iter()
            .filter(|(k, _)| k.eq_ignore_ascii_case("account_id"))
            .count(),
        1,
        "{entries:?}"
    );
    assert_eq!(
        entries
            .iter()
            .filter(|(k, _)| k.eq_ignore_ascii_case("plan_key"))
            .count(),
        1,
        "{entries:?}"
    );
    assert_eq!(
        entries
            .iter()
            .filter(|(k, _)| k.eq_ignore_ascii_case("provider_price_id"))
            .count(),
        1,
        "{entries:?}"
    );
    assert!(entries.contains(&("account_id", ACCOUNT_ID)), "{entries:?}");
    assert!(entries.contains(&("plan_key", "pro")), "{entries:?}");
    assert!(
        entries.contains(&("provider_price_id", "price_123")),
        "{entries:?}"
    );
    assert!(entries.contains(&("tenant_note", "kept")), "{entries:?}");
}

#[tokio::test]
async fn charge_id_precedence_matches_between_checkout_and_reconcile() {
    let mock = MockServer::start(|_| {
        (
            StatusCode::OK,
            json!({
                "charge": {
                    "correlationID": "corr_canonical",
                    "identifier": "ident_secondary",
                    "transactionID": "tx_tertiary",
                    "status": "COMPLETED",
                    "value": 12990,
                    "brCode": "00020126precedence"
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
        .expect("checkout");
    let payment = provider
        .reconcile_payment("corr_canonical")
        .await
        .expect("reconcile");
    assert_eq!(session.external_id, "corr_canonical");
    assert_eq!(payment.provider_payment_id, "corr_canonical");
}
