//! Reconciliation, PII attribution, and HTTP error-mapping contract tests.

use std::sync::{Arc, Mutex};

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::{Json, Router};
use kit_billing_woovi::{WooviBillingProvider, WooviConfig};
use kit_core::billing::{
    BillingEnvironment, BillingError, BillingInterval, BillingProvider, BillingProviderId,
    CurrencyCode, Money, PaymentMethodKind, PortalRequest, SubscriptionStatus,
};
use serde_json::{Value, json};

const APP_ID: &str = "app_secret_live_123";
const HMAC_SECRET: &str = "whsec_hmac_secret_456";
const ACCOUNT_ID: &str = "0190a5b0-0000-7000-8000-000000000001";
const CPF_DIGITS: &str = "12345678909";
const CNPJ_DIGITS: &str = "12345678000195";

type Responder = Arc<dyn Fn(&Request) -> (StatusCode, Value) + Send + Sync>;

#[derive(Clone, Debug)]
struct Request {
    method: String,
    path: String,
}

#[derive(Clone)]
struct AppState {
    responder: Responder,
    requests: Arc<Mutex<Vec<Request>>>,
}

async fn handle(State(state): State<AppState>, request: axum::extract::Request) -> Response {
    let method = request.method().to_string();
    let path = request.uri().path().to_owned();
    let recorded = Request { method, path };
    state
        .requests
        .lock()
        .expect("mock requests mutex")
        .push(recorded.clone());
    let (status, payload) = (state.responder)(&recorded);
    if payload.is_null() {
        return (status, axum::body::Body::empty()).into_response();
    }
    (status, Json(payload)).into_response()
}

struct MockServer {
    base_url: String,
    requests: Arc<Mutex<Vec<Request>>>,
    shutdown: Option<tokio::sync::oneshot::Sender<()>>,
}

impl MockServer {
    async fn start<F>(responder: F) -> Self
    where
        F: Fn(&Request) -> (StatusCode, Value) + Send + Sync + 'static,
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
        let (tx, rx) = tokio::sync::oneshot::channel::<()>();
        tokio::spawn(async move {
            let _ = axum::serve(listener, Router::new().fallback(handle).with_state(state))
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

    fn requests(&self) -> Vec<Request> {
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

fn provider_for(base_url: &str) -> WooviBillingProvider {
    WooviBillingProvider::new(
        WooviConfig::new(APP_ID, BillingEnvironment::Live)
            .api_base_url(base_url)
            .webhook_hmac_secret(HMAC_SECRET),
    )
    .expect("provider config")
}

#[tokio::test]
async fn reconcile_subscription_maps_every_status_and_method_kind() {
    const STATUSES: [(&str, &str, SubscriptionStatus); 13] = [
        ("created", "CREATED", SubscriptionStatus::AwaitingMandate),
        ("pending", "PENDING", SubscriptionStatus::AwaitingMandate),
        (
            "awaiting",
            "AWAITING_AUTHORIZATION",
            SubscriptionStatus::AwaitingMandate,
        ),
        ("active", "ACTIVE", SubscriptionStatus::Active),
        ("approved", "APPROVED", SubscriptionStatus::Active),
        ("past_due", "PAST_DUE", SubscriptionStatus::PastDue),
        ("overdue", "OVERDUE", SubscriptionStatus::PastDue),
        ("paused", "PAUSED", SubscriptionStatus::Paused),
        ("suspended", "SUSPENDED", SubscriptionStatus::Paused),
        ("canceled", "CANCELED", SubscriptionStatus::Canceled),
        ("inactive", "INACTIVE", SubscriptionStatus::Canceled),
        ("expired", "EXPIRED", SubscriptionStatus::Expired),
        ("completed", "COMPLETED", SubscriptionStatus::Expired),
    ];

    let mock = MockServer::start(|request| {
        assert_eq!(request.method, "GET");
        let id = request
            .path
            .strip_prefix("/api/v1/subscriptions/")
            .expect("subscription path");
        let raw_status = STATUSES
            .iter()
            .find(|(key, _, _)| *key == id)
            .map(|(_, raw, _)| *raw)
            .unwrap_or("ACTIVE");
        let subscription_type = if id == "approved" || id == "active" {
            "PIX_RECURRING"
        } else {
            "PIX_MANUAL"
        };
        (
            StatusCode::OK,
            json!({
                "subscription": {
                    "globalID": format!("global_{id}"),
                    "status": raw_status,
                    "type": subscription_type,
                    "value": 12990,
                    "currency": "BRL",
                    "frequency": "QUARTERLY",
                    "additionalInfo": [
                        { "key": "account_id", "value": ACCOUNT_ID },
                        { "key": "plan_key", "value": "pro" },
                        { "key": "provider_price_id", "value": "price_123" }
                    ],
                    "customer": { "correlationID": "cust_corr_7" },
                    "currentPeriodStart": "2026-12-01T00:00:00Z",
                    "currentPeriodEnd": "2027-03-01T00:00:00Z",
                    "canceledAt": "2026-12-19T15:00:00Z",
                    "updatedAt": "2026-12-19T12:05:00Z",
                    "createdAt": "2026-12-19T12:00:00Z"
                }
            }),
        )
    })
    .await;
    let provider = provider_for(&mock.base_url);

    for (id, _raw, expected) in STATUSES {
        let subscription = provider
            .reconcile_subscription(id)
            .await
            .expect("subscription");
        assert_eq!(subscription.provider, BillingProviderId::Woovi);
        assert_eq!(subscription.provider_subscription_id, format!("global_{id}"));
        assert_eq!(subscription.status, expected, "status for `{id}`");
        assert_eq!(subscription.amount, Money::new(12990, CurrencyCode::BRL));
        assert_eq!(subscription.interval, BillingInterval::Quarterly);
        assert_eq!(subscription.account_id.map(|id| id.to_string()), Some(ACCOUNT_ID.to_owned()));
        assert_eq!(subscription.plan_key.as_deref(), Some("pro"));
        assert_eq!(subscription.provider_price_id.as_deref(), Some("price_123"));
        assert_eq!(subscription.provider_customer_id.as_deref(), Some("cust_corr_7"));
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
            "2027-03-01T00:00:00Z"
        );
        assert!(subscription.canceled_at.is_some());
        assert!(!subscription.cancel_at_period_end);
        let expected_method = if id == "approved" || id == "active" {
            PaymentMethodKind::PixAutomatico
        } else {
            PaymentMethodKind::PixManual
        };
        assert_eq!(
            subscription.payment_method_kind, expected_method,
            "payment method for `{id}`"
        );
        assert!(subscription.raw_status.is_some());
    }

    // A subscription with a `pixRecurring` block is Pix Automático even when
    // the `type` field is absent, and an unmapped status fails closed.
    let mock_automatic = MockServer::start(|_| {
        (
            StatusCode::OK,
            json!({
                "subscription": {
                    "globalID": "global_auto",
                    "status": "SOMETHING_NEW",
                    "value": 100,
                    "pixRecurring": { "emv": "00020126emv", "status": "CREATED" }
                }
            }),
        )
    })
    .await;
    let subscription = provider_for(&mock_automatic.base_url)
        .reconcile_subscription("global_auto")
        .await
        .expect("subscription");
    assert_eq!(
        subscription.payment_method_kind,
        PaymentMethodKind::PixAutomatico
    );
    assert_eq!(subscription.status, SubscriptionStatus::Incomplete);
}

#[tokio::test]
async fn provider_customer_id_never_copies_the_tax_id() {
    const CHARGE_ALIASES: [&str; 2] = ["with_correlation", "tax_only"];

    let mock = MockServer::start(|request| {
        let id = request
            .path
            .strip_prefix("/api/v1/charge/")
            .expect("charge path");
        assert!(CHARGE_ALIASES.contains(&id), "{id}");
        if id == "with_correlation" {
            (
                StatusCode::OK,
                json!({
                    "charge": {
                        "id": id,
                        "status": "COMPLETED",
                        "value": 12990,
                        "customer": {
                            "name": "Ada Lovelace",
                            "taxID": CPF_DIGITS,
                            "correlationID": "cust_corr_42",
                            "email": "ada@example.test"
                        }
                    }
                }),
            )
        } else {
            // Only a CPF/CNPJ, no opaque identifier: nothing may be attributed.
            (
                StatusCode::OK,
                json!({
                    "charge": {
                        "id": id,
                        "status": "COMPLETED",
                        "value": 12990,
                        "customer": { "name": "Ada Lovelace", "taxID": CNPJ_DIGITS }
                    }
                }),
            )
        }
    })
    .await;
    let provider = provider_for(&mock.base_url);

    let payment = provider
        .reconcile_payment("with_correlation")
        .await
        .expect("payment");
    assert_eq!(
        payment.provider_customer_id.as_deref(),
        Some("cust_corr_42")
    );
    let debug = format!("{payment:?}");
    let serialized = serde_json::to_string(&payment).expect("payment json");
    for pii in [CPF_DIGITS, "ada@example.test"] {
        assert!(!debug.contains(pii), "PII leaked in Debug: {debug}");
        assert!(!serialized.contains(pii), "PII leaked in JSON: {serialized}");
    }

    let payment = provider.reconcile_payment("tax_only").await.expect("payment");
    assert_eq!(
        payment.provider_customer_id, None,
        "a tax id must never become a customer identifier"
    );
    assert!(!format!("{payment:?}").contains(CNPJ_DIGITS));
    assert!(!serde_json::to_string(&payment).expect("json").contains(CNPJ_DIGITS));

    // The same rule applies to subscriptions.
    let mock_subscription = MockServer::start(|_| {
        (
            StatusCode::OK,
            json!({
                "subscription": {
                    "globalID": "global_tax_only",
                    "status": "ACTIVE",
                    "value": 12990,
                    "customer": { "name": "Ada Lovelace", "taxID": CPF_DIGITS }
                }
            }),
        )
    })
    .await;
    let subscription = provider_for(&mock_subscription.base_url)
        .reconcile_subscription("global_tax_only")
        .await
        .expect("subscription");
    assert_eq!(subscription.provider_customer_id, None);
    assert!(!format!("{subscription:?}").contains(CPF_DIGITS));
}

#[tokio::test]
async fn reconcile_responses_must_carry_status_and_value() {
    let mock = MockServer::start(|request| {
        let id = request
            .path
            .strip_prefix("/api/v1/charge/")
            .expect("charge path");
        if id == "no_status" {
            (StatusCode::OK, json!({ "charge": { "id": id, "value": 100 } }))
        } else {
            (StatusCode::OK, json!({ "charge": { "id": id, "status": "ACTIVE" } }))
        }
    })
    .await;
    let provider = provider_for(&mock.base_url);

    let error = provider
        .reconcile_payment("no_status")
        .await
        .expect_err("missing status");
    assert!(
        matches!(&error, BillingError::Provider { message, .. } if message.contains("status")),
        "{error:?}"
    );

    let error = provider
        .reconcile_payment("no_value")
        .await
        .expect_err("missing value");
    assert!(
        matches!(&error, BillingError::Provider { message, .. } if message.contains("value")),
        "{error:?}"
    );
}

#[tokio::test]
async fn identifiers_are_validated_and_percent_encoded() {
    let mock = MockServer::start(|request| {
        assert_eq!(
            request.path,
            "/api/v1/charge/ch%20id%2Fwith%3Fchars",
            "identifier must be a single encoded path segment"
        );
        (
            StatusCode::OK,
            json!({ "charge": { "id": "ch id", "status": "ACTIVE", "value": 100 } }),
        )
    })
    .await;
    let provider = provider_for(&mock.base_url);

    for bad_id in ["", "   ", ".", ".."] {
        let error = provider
            .reconcile_payment(bad_id)
            .await
            .expect_err("bad payment id");
        assert!(matches!(error, BillingError::InvalidRequest(_)), "{error:?}");
        let error = provider
            .reconcile_subscription(bad_id)
            .await
            .expect_err("bad subscription id");
        assert!(matches!(error, BillingError::InvalidRequest(_)), "{error:?}");
    }
    assert!(mock.requests().is_empty(), "no HTTP for rejected identifiers");

    provider
        .reconcile_payment("ch id/with?chars")
        .await
        .expect("encoded identifier");
    assert_eq!(mock.requests().len(), 1);
}

#[tokio::test]
async fn http_error_mapping_and_secret_redaction() {
    let mock = MockServer::start(|request| {
        let id = request
            .path
            .strip_prefix("/api/v1/charge/")
            .expect("charge path");
        let leaked = format!("request for {} rejected: {APP_ID} / {HMAC_SECRET}", id);
        match id {
            "e400" => (StatusCode::BAD_REQUEST, json!({ "error": leaked })),
            "e404" => (StatusCode::NOT_FOUND, json!({ "error": leaked })),
            "e422" => (
                StatusCode::UNPROCESSABLE_ENTITY,
                json!({ "errors": [{ "message": leaked }] }),
            ),
            "e429" => (StatusCode::TOO_MANY_REQUESTS, json!({ "error": leaked })),
            _ => (StatusCode::INTERNAL_SERVER_ERROR, json!({ "message": leaked })),
        }
    })
    .await;
    let provider = provider_for(&mock.base_url);

    let error = provider.reconcile_payment("e400").await.expect_err("400");
    match error {
        BillingError::InvalidRequest(message) => assert_redacted(&message, "e400"),
        other => panic!("unexpected error: {other:?}"),
    }

    let error = provider.reconcile_payment("e404").await.expect_err("404");
    match error {
        BillingError::NotFound(message) => assert_redacted(&message, "e404"),
        other => panic!("unexpected error: {other:?}"),
    }

    let error = provider.reconcile_payment("e422").await.expect_err("422");
    match error {
        BillingError::InvalidRequest(message) => assert_redacted(&message, "e422"),
        other => panic!("unexpected error: {other:?}"),
    }

    assert_eq!(
        provider
            .reconcile_payment("e429")
            .await
            .expect_err("429"),
        BillingError::RateLimited
    );

    let error = provider.reconcile_payment("e500").await.expect_err("500");
    match error {
        BillingError::Provider { status, message } => {
            assert_eq!(status, Some(500));
            assert_redacted(&message, "e500");
        }
        other => panic!("unexpected error: {other:?}"),
    }
}

fn assert_redacted(message: &str, identifier: &str) {
    assert!(message.contains("[redacted]"), "{message}");
    assert!(message.contains(identifier), "{message}");
    for secret in [APP_ID, HMAC_SECRET] {
        assert!(!message.contains(secret), "secret leaked: {message}");
    }
}

#[tokio::test]
async fn create_portal_session_is_unsupported() {
    let provider = WooviBillingProvider::new(WooviConfig::new(APP_ID, BillingEnvironment::Sandbox))
        .expect("provider");
    let error = provider
        .create_portal_session(PortalRequest {
            account_id: kit_core::tenancy::AccountId::parse(ACCOUNT_ID).expect("account"),
            provider_customer_id: "cust_corr_42".to_owned(),
            return_url: "https://app.example.test/billing".to_owned(),
        })
        .await
        .expect_err("portal unsupported");
    assert_eq!(
        error,
        BillingError::UnsupportedCapability("create_portal_session")
    );
}

#[tokio::test]
async fn unknown_subscription_frequency_fails_closed() {
    let mock = MockServer::start(|_| {
        (
            StatusCode::OK,
            json!({
                "subscription": {
                    "id": "sub_bimonthly",
                    "status": "ACTIVE",
                    "value": 9900,
                    "frequency": "BIMONTHLY"
                }
            }),
        )
    })
    .await;
    let provider = provider_for(&mock.base_url);
    let error = provider
        .reconcile_subscription("sub_bimonthly")
        .await
        .expect_err("unknown frequency must fail closed");
    assert!(
        matches!(error, BillingError::Provider { ref message, .. } if message.contains("BIMONTHLY")),
        "{error:?}"
    );
}
