//! Webhook verification contract tests.
//!
//! Both RSA key sizes are generated at runtime: 1024-bit (what Woovi
//! publishes) and 2048-bit. No private key material is committed anywhere.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use axum::extract::State;
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::{Json, Router};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use hmac::{Hmac, KeyInit, Mac};
use kit_billing_woovi::{
    OPENPIX_SIGNATURE_HEADER, WEBHOOK_SIGNATURE_HEADER, WooviBillingProvider, WooviConfig,
    verify_woovi_webhook_hmac, verify_woovi_webhook_rsa,
};
use kit_core::billing::{
    BillingEnvironment, BillingProvider, BillingProviderId, WebhookError,
    compute_webhook_dedup_key,
};
use rand::SeedableRng;
use rand::rngs::ChaCha8Rng;
use rsa::PrivateKey;
use rsa::pkcs1v15::SigningKey;
use rsa::pkcs8::{EncodePublicKey, LineEnding};
use serde_json::{Value, json};
use sha2::Sha256;
use signature::{SignatureEncoding, Signer};

const APP_ID: &str = "app_secret_live_123";
const HMAC_SECRET: &str = "whsec_hmac_secret_456";
const AUTH_HEADER: &str = "origin_secret_789";

struct TestKeys {
    private_1024: PrivateKey,
    public_pem_1024: String,
    private_2048: PrivateKey,
    public_pem_2048: String,
}

fn test_keys() -> &'static TestKeys {
    static KEYS: OnceLock<TestKeys> = OnceLock::new();
    KEYS.get_or_init(|| {
        let mut rng = ChaCha8Rng::from_seed([7_u8; 32]);
        let private_1024 = PrivateKey::new(&mut rng, 1024).expect("1024-bit key");
        let private_2048 = PrivateKey::new(&mut rng, 2048).expect("2048-bit key");
        TestKeys {
            public_pem_1024: private_1024
                .to_public_key()
                .to_public_key_pem(LineEnding::LF)
                .expect("1024-bit pem"),
            public_pem_2048: private_2048
                .to_public_key()
                .to_public_key_pem(LineEnding::LF)
                .expect("2048-bit pem"),
            private_1024,
            private_2048,
        }
    })
}

fn sign_body(private: &PrivateKey, body: &[u8]) -> String {
    let signing_key = SigningKey::<Sha256>::new(private.clone());
    let signature = signing_key.sign(body);
    let bytes = signature.to_bytes();
    // Signature length is the modulus width: this is what proves the key size.
    assert!(matches!(bytes.len(), 128 | 256), "unexpected signature length");
    STANDARD.encode(bytes)
}

fn sign_hmac(secret: &str, body: &[u8]) -> String {
    let mut mac = Hmac::<Sha256>::new_from_slice(secret.as_bytes()).expect("hmac key");
    mac.update(body);
    STANDARD.encode(mac.finalize().into_bytes())
}

fn headers(pairs: &[(&'static str, &str)]) -> HeaderMap {
    let mut map = HeaderMap::new();
    for (name, value) in pairs {
        map.append(*name, HeaderValue::from_str(value).expect("header value"));
    }
    map
}

fn charge_payload(event_id: &str, event: &str, status: &str) -> Vec<u8> {
    serde_json::to_vec(&json!({
        "id": event_id,
        "event": event,
        "charge": {
            "correlationID": "corr_9f8e7d",
            "transactionID": "E23114447202612191217abc",
            "identifier": "ch_identifier",
            "status": status,
            "value": 12990,
            "paidAt": "2026-12-19T12:05:00Z"
        }
    }))
    .expect("charge payload")
}

type Responder = Arc<dyn Fn(&str) -> (StatusCode, Value) + Send + Sync>;

#[derive(Clone)]
struct AppState {
    responder: Responder,
    requests: Arc<Mutex<Vec<String>>>,
}

async fn handle(State(state): State<AppState>, request: axum::extract::Request) -> Response {
    let path = request.uri().path().to_owned();
    let body = axum::body::to_bytes(request.into_body(), 1_048_576)
        .await
        .unwrap_or_default();
    let _ = body;
    state
        .requests
        .lock()
        .expect("mock requests mutex")
        .push(path.clone());
    let (status, payload) = (state.responder)(&path);
    if payload.is_null() {
        return (status, axum::body::Body::empty()).into_response();
    }
    (status, Json(payload)).into_response()
}

struct MockServer {
    base_url: String,
    requests: Arc<Mutex<Vec<String>>>,
    shutdown: Option<tokio::sync::oneshot::Sender<()>>,
}

impl MockServer {
    async fn start<F>(responder: F) -> Self
    where
        F: Fn(&str) -> (StatusCode, Value) + Send + Sync + 'static,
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

    fn public_key_calls(&self) -> usize {
        self.requests
            .lock()
            .expect("mock requests mutex")
            .iter()
            .filter(|path| path.as_str() == "/api/v1/webhook/public-keys")
            .count()
    }
}

impl Drop for MockServer {
    fn drop(&mut self) {
        if let Some(tx) = self.shutdown.take() {
            let _ = tx.send(());
        }
    }
}

fn provider_with_keys(base_url: &str, pems: Vec<String>) -> WooviBillingProvider {
    WooviBillingProvider::new(
        WooviConfig::new(APP_ID, BillingEnvironment::Sandbox)
            .api_base_url(base_url)
            .webhook_public_keys_pem(pems),
    )
    .expect("provider config")
}

fn provider_without_keys(base_url: &str) -> WooviBillingProvider {
    WooviBillingProvider::new(
        WooviConfig::new(APP_ID, BillingEnvironment::Sandbox).api_base_url(base_url),
    )
    .expect("provider config")
}

#[test]
fn rsa_helper_verifies_both_1024_and_2048_bit_keys() {
    let keys = test_keys();
    let body = b"{\"event\":\"OPENPIX:CHARGE_COMPLETED\"}";

    let signature_1024 = sign_body(&keys.private_1024, body);
    let signature_2048 = sign_body(&keys.private_2048, body);
    // 1024-bit = 128-byte modulus, 2048-bit = 256-byte modulus.
    assert_eq!(STANDARD.decode(&signature_1024).expect("b64").len(), 128);
    assert_eq!(STANDARD.decode(&signature_2048).expect("b64").len(), 256);

    for (signature, pem) in [
        (&signature_1024, keys.public_pem_1024.clone()),
        (&signature_2048, keys.public_pem_2048.clone()),
    ] {
        verify_woovi_webhook_rsa(body, signature, &[pem]).expect("valid signature");
    }

    // A key configured twice, or in a set, still verifies.
    verify_woovi_webhook_rsa(
        body,
        &signature_2048,
        &[
            keys.public_pem_1024.clone(),
            keys.public_pem_2048.clone(),
        ],
    )
    .expect("valid signature in a key set");

    // Wrong key, tampered body, garbage base64, and empty key lists fail closed.
    assert_eq!(
        verify_woovi_webhook_rsa(body, &signature_1024, std::slice::from_ref(&keys.public_pem_2048)),
        Err(WebhookError::InvalidSignature)
    );
    assert_eq!(
        verify_woovi_webhook_rsa(b"tampered", &signature_1024, std::slice::from_ref(&keys.public_pem_1024)),
        Err(WebhookError::InvalidSignature)
    );
    assert_eq!(
        verify_woovi_webhook_rsa(body, "not base64!!", std::slice::from_ref(&keys.public_pem_1024)),
        Err(WebhookError::InvalidSignature)
    );
    assert_eq!(
        verify_woovi_webhook_rsa(body, &signature_1024, &[]),
        Err(WebhookError::MissingSecret)
    );
    assert_eq!(
        verify_woovi_webhook_rsa(body, &signature_1024, &[String::from("  ")]),
        Err(WebhookError::MissingSecret)
    );
    assert!(matches!(
        verify_woovi_webhook_rsa(body, &signature_1024, &[String::from("not a pem")]),
        Err(WebhookError::VerificationUnavailable(_))
    ));
}

#[test]
fn hmac_helper_requires_a_secret_and_compares_in_constant_time() {
    let body = b"{\"event\":\"OPENPIX:CHARGE_COMPLETED\"}";
    let signature = sign_hmac(HMAC_SECRET, body);
    verify_woovi_webhook_hmac(body, &signature, Some(HMAC_SECRET)).expect("valid hmac");
    assert_eq!(
        verify_woovi_webhook_hmac(b"tampered", &signature, Some(HMAC_SECRET)),
        Err(WebhookError::InvalidSignature)
    );
    assert_eq!(
        verify_woovi_webhook_hmac(body, &signature, Some("other secret")),
        Err(WebhookError::InvalidSignature)
    );
    assert_eq!(
        verify_woovi_webhook_hmac(body, "%%%", Some(HMAC_SECRET)),
        Err(WebhookError::InvalidSignature)
    );
    assert_eq!(
        verify_woovi_webhook_hmac(body, &signature, None),
        Err(WebhookError::MissingSecret)
    );
    assert_eq!(
        verify_woovi_webhook_hmac(body, &signature, Some("   ")),
        Err(WebhookError::MissingSecret)
    );
}

#[tokio::test]
async fn provider_verifies_static_rsa_keys_of_both_sizes() {
    let keys = test_keys();
    let body = charge_payload("evt_1", "OPENPIX:CHARGE_COMPLETED", "COMPLETED");

    for (private, pem) in [
        (&keys.private_1024, keys.public_pem_1024.clone()),
        (&keys.private_2048, keys.public_pem_2048.clone()),
    ] {
        let provider = provider_with_keys("https://woovi.test", vec![pem]);
        let signature = sign_body(private, &body);
        let event = provider
            .verify_webhook(&headers(&[(WEBHOOK_SIGNATURE_HEADER, &signature)]), &body)
            .await
            .expect("verified webhook");

        assert_eq!(event.provider, BillingProviderId::Woovi);
        assert_eq!(event.environment, BillingEnvironment::Sandbox);
        assert_eq!(event.event_type, "OPENPIX:CHARGE_COMPLETED");
        assert_eq!(event.provider_event_id.as_deref(), Some("evt_1"));
        assert_eq!(event.entity_external_id.as_deref(), Some("corr_9f8e7d"));
        assert_eq!(event.entity_status.as_deref(), Some("COMPLETED"));
        assert_eq!(
            event.event_occurred_at.expect("occurred_at").to_rfc3339(),
            "2026-12-19T12:05:00Z"
        );
        assert_eq!(event.payload_hash.len(), 64);
        assert_eq!(event.dedup_key.len(), 64);
    }
}

#[tokio::test]
async fn dynamic_public_keys_are_fetched_once_and_cached() {
    let keys = test_keys();
    let pem = keys.public_pem_2048.clone();
    let mock = MockServer::start(move |_| {
        (
            StatusCode::OK,
            json!({ "publicKeys": [{ "key": pem.clone() }] }),
        )
    })
    .await;
    let provider = provider_without_keys(&mock.base_url);
    let body = charge_payload("evt_1", "OPENPIX:CHARGE_COMPLETED", "COMPLETED");
    let signature = sign_body(&keys.private_2048, &body);

    for _ in 0..3 {
        provider
            .verify_webhook(&headers(&[(WEBHOOK_SIGNATURE_HEADER, &signature)]), &body)
            .await
            .expect("verified webhook");
    }
    // Three verifications, one key fetch: the cache holds.
    assert_eq!(mock.public_key_calls(), 1);
}

#[tokio::test]
async fn dynamic_public_keys_refresh_once_on_rotation() {
    let keys = test_keys();
    let pem_old = keys.public_pem_1024.clone();
    let pem_new = keys.public_pem_2048.clone();
    let calls = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&calls);
    let mock = MockServer::start(move |_| {
        let index = counter.fetch_add(1, Ordering::SeqCst);
        let key = if index == 0 {
            pem_old.clone()
        } else {
            pem_new.clone()
        };
        (StatusCode::OK, json!({ "publicKeys": [{ "key": key }] }))
    })
    .await;
    let provider = WooviBillingProvider::new(
        WooviConfig::new(APP_ID, BillingEnvironment::Sandbox)
            .api_base_url(&mock.base_url)
            .public_key_refresh_cooldown(std::time::Duration::ZERO),
    )
    .expect("provider config");
    let body = charge_payload("evt_2", "OPENPIX:CHARGE_COMPLETED", "COMPLETED");

    // Signed with the new key while the cache still holds the old one.
    let signature = sign_body(&keys.private_2048, &body);
    provider
        .verify_webhook(&headers(&[(WEBHOOK_SIGNATURE_HEADER, &signature)]), &body)
        .await
        .expect("verified after one refresh");
    assert_eq!(mock.public_key_calls(), 2, "exactly one refresh");

    // The refreshed keys are cached again.
    provider
        .verify_webhook(&headers(&[(WEBHOOK_SIGNATURE_HEADER, &signature)]), &body)
        .await
        .expect("verified from cache");
    assert_eq!(mock.public_key_calls(), 2);

    // A signature that matches nothing still fails after the single refresh.
    let unknown = sign_body(&keys.private_2048, b"different body");
    assert_eq!(
        provider
            .verify_webhook(&headers(&[(WEBHOOK_SIGNATURE_HEADER, &unknown)]), &body)
            .await,
        Err(WebhookError::InvalidSignature)
    );
    assert_eq!(mock.public_key_calls(), 3, "one refresh per failing delivery");
}

#[tokio::test]
async fn dynamic_public_keys_failures_are_verification_unavailable() {
    let keys = test_keys();
    let body = charge_payload("evt_3", "OPENPIX:CHARGE_COMPLETED", "COMPLETED");
    let signature = sign_body(&keys.private_1024, &body);

    for (status, payload) in [
        (StatusCode::INTERNAL_SERVER_ERROR, json!({ "error": "boom" })),
        (StatusCode::OK, json!({ "publicKeys": [] })),
        (StatusCode::OK, json!({ "publicKeys": [{ "key": "   " }] })),
        (StatusCode::OK, Value::Null),
    ] {
        let mock = MockServer::start(move |_| (status, payload.clone())).await;
        let provider = provider_without_keys(&mock.base_url);
        let error = provider
            .verify_webhook(&headers(&[(WEBHOOK_SIGNATURE_HEADER, &signature)]), &body)
            .await
            .expect_err("keys unavailable");
        assert!(
            matches!(error, WebhookError::VerificationUnavailable(_)),
            "unexpected error for {status}: {error:?}"
        );
    }
}

#[tokio::test]
async fn hmac_mode_requires_a_configured_secret_and_rejects_downgrades() {
    let body = charge_payload("evt_4", "OPENPIX:CHARGE_COMPLETED", "COMPLETED");
    let signature = sign_hmac(HMAC_SECRET, &body);

    let provider = WooviBillingProvider::new(
        WooviConfig::new(APP_ID, BillingEnvironment::Sandbox)
            .api_base_url("https://woovi.test")
            .webhook_hmac_secret(HMAC_SECRET),
    )
    .expect("provider");
    let event = provider
        .verify_webhook(&headers(&[(OPENPIX_SIGNATURE_HEADER, &signature)]), &body)
        .await
        .expect("hmac verified");
    assert_eq!(event.entity_external_id.as_deref(), Some("corr_9f8e7d"));

    assert_eq!(
        provider
            .verify_webhook(&headers(&[(OPENPIX_SIGNATURE_HEADER, &signature)]), b"tampered")
            .await,
        Err(WebhookError::InvalidSignature)
    );

    // No secret and no RSA keys: the adapter cannot verify anything.
    let provider = provider_without_keys("https://woovi.test");
    assert_eq!(
        provider
            .verify_webhook(&headers(&[(OPENPIX_SIGNATURE_HEADER, &signature)]), &body)
            .await,
        Err(WebhookError::MissingSecret)
    );

    // RSA keys configured: an HMAC-only delivery is a downgrade and is refused.
    let provider = provider_with_keys(
        "https://woovi.test",
        vec![test_keys().public_pem_1024.clone()],
    );
    assert_eq!(
        provider
            .verify_webhook(&headers(&[(OPENPIX_SIGNATURE_HEADER, &signature)]), &body)
            .await,
        Err(WebhookError::InvalidSignature)
    );
}

#[tokio::test]
async fn hmac_defense_in_depth_when_both_schemes_are_configured() {
    let keys = test_keys();
    let body = charge_payload("evt_5", "OPENPIX:CHARGE_COMPLETED", "COMPLETED");
    let rsa_signature = sign_body(&keys.private_1024, &body);
    let hmac_signature = sign_hmac(HMAC_SECRET, &body);

    let provider = WooviBillingProvider::new(
        WooviConfig::new(APP_ID, BillingEnvironment::Sandbox)
            .api_base_url("https://woovi.test")
            .webhook_public_keys_pem([keys.public_pem_1024.clone()])
            .webhook_hmac_secret(HMAC_SECRET),
    )
    .expect("provider");

    provider
        .verify_webhook(
            &headers(&[
                (WEBHOOK_SIGNATURE_HEADER, &rsa_signature),
                (OPENPIX_SIGNATURE_HEADER, &hmac_signature),
            ]),
            &body,
        )
        .await
        .expect("both signatures hold");

    // A valid RSA signature cannot rescue a wrong HMAC.
    let wrong_hmac = sign_hmac("attacker secret", &body);
    assert_eq!(
        provider
            .verify_webhook(
                &headers(&[
                    (WEBHOOK_SIGNATURE_HEADER, &rsa_signature),
                    (OPENPIX_SIGNATURE_HEADER, &wrong_hmac),
                ]),
                &body,
            )
            .await,
        Err(WebhookError::InvalidSignature)
    );

    // Stripping `x-openpix-signature` when HMAC is configured fails closed.
    assert_eq!(
        provider
            .verify_webhook(&headers(&[(WEBHOOK_SIGNATURE_HEADER, &rsa_signature)]), &body)
            .await,
        Err(WebhookError::InvalidSignature)
    );

    // Stripping `x-webhook-signature` when static RSA keys are configured fails closed.
    assert_eq!(
        provider
            .verify_webhook(&headers(&[(OPENPIX_SIGNATURE_HEADER, &hmac_signature)]), &body)
            .await,
        Err(WebhookError::InvalidSignature)
    );
}

#[tokio::test]
async fn malformed_rsa_signature_never_fetches_public_keys() {
    let mock = MockServer::start(|_| (StatusCode::OK, json!({ "publicKeys": [] }))).await;
    let provider = provider_without_keys(&mock.base_url);
    let body = charge_payload("evt_dos_1", "OPENPIX:CHARGE_COMPLETED", "COMPLETED");

    for bad_sig in ["", "   ", "not-base64!!!", "eA=="] {
        assert_eq!(
            provider
                .verify_webhook(&headers(&[(WEBHOOK_SIGNATURE_HEADER, bad_sig)]), &body)
                .await,
            Err(WebhookError::InvalidSignature),
            "bad sig `{bad_sig}`"
        );
    }
    assert_eq!(mock.public_key_calls(), 0);
}

#[tokio::test]
async fn refresh_cooldown_blocks_repeated_forged_signature_refreshes() {
    let keys = test_keys();
    let pem = keys.public_pem_2048.clone();
    let mock = MockServer::start(move |_| {
        (
            StatusCode::OK,
            json!({ "publicKeys": [{ "key": pem.clone() }] }),
        )
    })
    .await;
    let provider = WooviBillingProvider::new(
        WooviConfig::new(APP_ID, BillingEnvironment::Sandbox)
            .api_base_url(&mock.base_url)
            .public_key_refresh_cooldown(std::time::Duration::from_secs(60)),
    )
    .expect("provider config");
    let body = charge_payload("evt_dos_2", "OPENPIX:CHARGE_COMPLETED", "COMPLETED");
    let forged = sign_body(&keys.private_2048, b"forged");

    assert_eq!(
        provider
            .verify_webhook(&headers(&[(WEBHOOK_SIGNATURE_HEADER, &forged)]), &body)
            .await,
        Err(WebhookError::InvalidSignature)
    );
    assert_eq!(mock.public_key_calls(), 1, "initial fetch only within cooldown");

    // Repeated forged signatures must not hammer `/api/v1/webhook/public-keys`.
    assert_eq!(
        provider
            .verify_webhook(&headers(&[(WEBHOOK_SIGNATURE_HEADER, &forged)]), &body)
            .await,
        Err(WebhookError::InvalidSignature)
    );
    assert_eq!(mock.public_key_calls(), 1);
}

#[tokio::test]
async fn unparseable_dynamic_public_keys_are_not_cached() {
    let keys = test_keys();
    let good_pem = keys.public_pem_2048.clone();
    let calls = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&calls);
    let mock = MockServer::start(move |_| {
        let index = counter.fetch_add(1, Ordering::SeqCst);
        let key = if index == 0 {
            "not-a-valid-pem".to_owned()
        } else {
            good_pem.clone()
        };
        (StatusCode::OK, json!({ "publicKeys": [{ "key": key }] }))
    })
    .await;
    let provider = provider_without_keys(&mock.base_url);
    let body = charge_payload("evt_poison", "OPENPIX:CHARGE_COMPLETED", "COMPLETED");
    let signature = sign_body(&keys.private_2048, &body);

    let err = provider
        .verify_webhook(&headers(&[(WEBHOOK_SIGNATURE_HEADER, &signature)]), &body)
        .await
        .expect_err("unparseable key set must fail closed");
    assert!(matches!(err, WebhookError::VerificationUnavailable(_)));
    assert_eq!(mock.public_key_calls(), 1);

    // Poisoned response was not cached, so recovery succeeds immediately.
    provider
        .verify_webhook(&headers(&[(WEBHOOK_SIGNATURE_HEADER, &signature)]), &body)
        .await
        .expect("recovered fetch verifies");
    assert_eq!(mock.public_key_calls(), 2);
}

#[tokio::test]
async fn refund_webhook_never_routes_to_refund_correlation_id_and_reads_nested_timestamps() {
    let keys = test_keys();
    let provider = provider_with_keys(
        "https://woovi.test",
        vec![keys.public_pem_1024.clone()],
    );
    let sign = |body: &[u8]| headers(&[(WEBHOOK_SIGNATURE_HEADER, &sign_body(&keys.private_1024, body))]);

    let refund_only = serde_json::to_vec(&json!({
        "event": "OPENPIX:CHARGE_REFUNDED",
        "refund": {
            "correlationID": "refund_idem_99",
            "chargeCorrelationID": "parent_charge_42",
            "status": "CONFIRMED"
        },
        "pix": { "time": "2026-12-19T14:00:00Z" }
    }))
    .expect("refund payload");
    let refund_event = provider
        .verify_webhook(&sign(&refund_only), &refund_only)
        .await
        .expect("refund event");
    assert_eq!(
        refund_event.entity_external_id.as_deref(),
        Some("parent_charge_42")
    );
    assert_eq!(
        refund_event.event_occurred_at.expect("pix.time").to_rfc3339(),
        "2026-12-19T14:00:00Z"
    );

    let pix_auto_no_charge = serde_json::to_vec(&json!({
        "event": "OPENPIX:CHARGE_REFUNDED",
        "refund": {
            "correlationID": "refund_only_no_parent",
            "status": "CONFIRMED"
        }
    }))
    .expect("refund without parent");
    let no_parent_event = provider
        .verify_webhook(&sign(&pix_auto_no_charge), &pix_auto_no_charge)
        .await
        .expect("refund without parent");
    assert_eq!(no_parent_event.entity_external_id, None);
}

#[tokio::test]
async fn authorization_header_is_enforced_and_duplicates_fail_closed() {
    let keys = test_keys();
    let body = charge_payload("evt_6", "OPENPIX:CHARGE_COMPLETED", "COMPLETED");
    let signature = sign_body(&keys.private_1024, &body);
    let provider = WooviBillingProvider::new(
        WooviConfig::new(APP_ID, BillingEnvironment::Sandbox)
            .api_base_url("https://woovi.test")
            .webhook_public_keys_pem([keys.public_pem_1024.clone()])
            .webhook_auth_header(AUTH_HEADER),
    )
    .expect("provider");

    // Missing origin secret.
    assert_eq!(
        provider
            .verify_webhook(&headers(&[(WEBHOOK_SIGNATURE_HEADER, &signature)]), &body)
            .await,
        Err(WebhookError::InvalidSignature)
    );

    // Wrong origin secret.
    assert_eq!(
        provider
            .verify_webhook(
                &headers(&[
                    ("authorization", "wrong"),
                    (WEBHOOK_SIGNATURE_HEADER, &signature),
                ]),
                &body,
            )
            .await,
        Err(WebhookError::InvalidSignature)
    );

    // Duplicate origin headers are rejected even when one of them matches.
    assert_eq!(
        provider
            .verify_webhook(
                &headers(&[
                    ("authorization", AUTH_HEADER),
                    ("authorization", AUTH_HEADER),
                    (WEBHOOK_SIGNATURE_HEADER, &signature),
                ]),
                &body,
            )
            .await,
        Err(WebhookError::InvalidSignature)
    );

    // Duplicate signature headers are rejected too.
    assert_eq!(
        provider
            .verify_webhook(
                &headers(&[
                    ("authorization", AUTH_HEADER),
                    (WEBHOOK_SIGNATURE_HEADER, &signature),
                    (WEBHOOK_SIGNATURE_HEADER, &signature),
                ]),
                &body,
            )
            .await,
        Err(WebhookError::InvalidSignature)
    );

    provider
        .verify_webhook(
            &headers(&[
                ("authorization", AUTH_HEADER),
                (WEBHOOK_SIGNATURE_HEADER, &signature),
            ]),
            &body,
        )
        .await
        .expect("authorized delivery");
}

#[tokio::test]
async fn unsigned_or_forged_deliveries_fail_closed() {
    let keys = test_keys();
    let body = charge_payload("evt_7", "OPENPIX:CHARGE_COMPLETED", "COMPLETED");
    let provider = provider_with_keys(
        "https://woovi.test",
        vec![keys.public_pem_1024.clone()],
    );

    // No signature header at all.
    assert_eq!(
        provider.verify_webhook(&HeaderMap::new(), &body).await,
        Err(WebhookError::InvalidSignature)
    );

    // A signature produced by a key Woovi never published.
    let forged = sign_body(&keys.private_2048, &body);
    assert_eq!(
        provider
            .verify_webhook(&headers(&[(WEBHOOK_SIGNATURE_HEADER, &forged)]), &body)
            .await,
        Err(WebhookError::InvalidSignature)
    );

    // A body modified after signing.
    let signature = sign_body(&keys.private_1024, &body);
    let tampered = String::from_utf8(body.clone())
        .expect("utf8")
        .replace("COMPLETED", "EXPIRED");
    assert_eq!(
        provider
            .verify_webhook(
                &headers(&[(WEBHOOK_SIGNATURE_HEADER, &signature)]),
                tampered.as_bytes(),
            )
            .await,
        Err(WebhookError::InvalidSignature)
    );

    // A non-base64 signature value.
    assert_eq!(
        provider
            .verify_webhook(&headers(&[(WEBHOOK_SIGNATURE_HEADER, "%%%")]), &body)
            .await,
        Err(WebhookError::InvalidSignature)
    );
}

#[tokio::test]
async fn environment_mismatches_fail_closed_after_verification() {
    let keys = test_keys();
    let provider = provider_with_keys(
        "https://woovi.test",
        vec![keys.public_pem_1024.clone()],
    );

    let mismatched = serde_json::to_vec(&json!({
        "event": "OPENPIX:CHARGE_COMPLETED",
        "environment": "live",
        "charge": { "correlationID": "corr_1", "status": "COMPLETED" }
    }))
    .expect("payload");
    let signature = sign_body(&keys.private_1024, &mismatched);
    assert_eq!(
        provider
            .verify_webhook(&headers(&[(WEBHOOK_SIGNATURE_HEADER, &signature)]), &mismatched)
            .await,
        Err(WebhookError::EnvironmentMismatch)
    );

    // A present but unparseable environment is fail-closed, not skipped.
    let unknown = serde_json::to_vec(&json!({
        "event": "OPENPIX:CHARGE_COMPLETED",
        "environment": 7,
        "charge": { "correlationID": "corr_1", "status": "COMPLETED" }
    }))
    .expect("payload");
    let signature = sign_body(&keys.private_1024, &unknown);
    assert_eq!(
        provider
            .verify_webhook(&headers(&[(WEBHOOK_SIGNATURE_HEADER, &signature)]), &unknown)
            .await,
        Err(WebhookError::EnvironmentMismatch)
    );

    let matching = serde_json::to_vec(&json!({
        "event": "OPENPIX:CHARGE_COMPLETED",
        "environment": "sandbox",
        "charge": { "correlationID": "corr_1", "status": "COMPLETED" }
    }))
    .expect("payload");
    let signature = sign_body(&keys.private_1024, &matching);
    provider
        .verify_webhook(&headers(&[(WEBHOOK_SIGNATURE_HEADER, &signature)]), &matching)
        .await
        .expect("matching environment");

    // A payload without an `event` is malformed, never accepted.
    let eventless = serde_json::to_vec(&json!({ "charge": { "status": "COMPLETED" } }))
        .expect("payload");
    let signature = sign_body(&keys.private_1024, &eventless);
    assert!(matches!(
        provider
            .verify_webhook(&headers(&[(WEBHOOK_SIGNATURE_HEADER, &signature)]), &eventless)
            .await,
        Err(WebhookError::MalformedPayload(_))
    ));
}

#[tokio::test]
async fn duplicate_deliveries_collide_on_the_dedup_key() {
    let keys = test_keys();
    let provider = provider_with_keys(
        "https://woovi.test",
        vec![keys.public_pem_1024.clone()],
    );
    let sign = |body: &[u8]| headers(&[(WEBHOOK_SIGNATURE_HEADER, &sign_body(&keys.private_1024, body))]);

    // Charge: a redelivery with a new provider event id still collides.
    let first = charge_payload("evt_charge_1", "OPENPIX:CHARGE_COMPLETED", "COMPLETED");
    let redelivery = charge_payload("evt_charge_2", "OPENPIX:CHARGE_COMPLETED", "COMPLETED");
    let first_event = provider.verify_webhook(&sign(&first), &first).await.expect("first");
    let second_event = provider
        .verify_webhook(&sign(&redelivery), &redelivery)
        .await
        .expect("redelivery");
    assert_ne!(first_event.provider_event_id, second_event.provider_event_id);
    assert_ne!(first_event.payload_hash, second_event.payload_hash);
    assert_eq!(first_event.dedup_key, second_event.dedup_key);
    assert_eq!(
        first_event.dedup_key,
        compute_webhook_dedup_key(
            BillingProviderId::Woovi,
            BillingEnvironment::Sandbox,
            "OPENPIX:CHARGE_COMPLETED",
            Some("corr_9f8e7d"),
            Some("COMPLETED"),
            first_event.event_occurred_at,
        )
    );

    // Refund: the charge correlation identifies the entity.
    let refund = serde_json::to_vec(&json!({
        "event": "OPENPIX:CHARGE_REFUNDED",
        "charge": { "correlationID": "corr_9f8e7d", "status": "REFUNDED" },
        "refund": { "correlationID": "refund_corr_1", "status": "CONFIRMED" }
    }))
    .expect("refund payload");
    let refund_event = provider.verify_webhook(&sign(&refund), &refund).await.expect("refund");
    assert_eq!(refund_event.entity_external_id.as_deref(), Some("corr_9f8e7d"));
    assert_eq!(refund_event.entity_status.as_deref(), Some("REFUNDED"));
    assert_ne!(refund_event.dedup_key, first_event.dedup_key);

    // Pix Automático: `subscription.globalID` identifies the entity.
    let subscription = serde_json::to_vec(&json!({
        "event": "PIX_AUTOMATIC_AUTHORIZED",
        "subscription": {
            "globalID": "global_pix_auto_1",
            "correlationID": "corr_sub",
            "status": "ACTIVE",
            "createdAt": "2026-12-19T12:00:00Z"
        }
    }))
    .expect("subscription payload");
    let subscription_event = provider
        .verify_webhook(&sign(&subscription), &subscription)
        .await
        .expect("subscription");
    assert_eq!(
        subscription_event.entity_external_id.as_deref(),
        Some("global_pix_auto_1")
    );
    assert_eq!(subscription_event.entity_status.as_deref(), Some("ACTIVE"));
    assert_eq!(subscription_event.event_type, "PIX_AUTOMATIC_AUTHORIZED");

    let redelivered = serde_json::to_vec(&json!({
        "event": "PIX_AUTOMATIC_AUTHORIZED",
        "subscription": {
            "globalID": "global_pix_auto_1",
            "correlationID": "corr_sub",
            "status": "ACTIVE",
            "createdAt": "2026-12-19T12:00:00Z"
        }
    }))
    .expect("subscription payload");
    let redelivered_event = provider
        .verify_webhook(&sign(&redelivered), &redelivered)
        .await
        .expect("redelivery");
    assert_eq!(subscription_event.dedup_key, redelivered_event.dedup_key);

    // A different status is a distinct event, not a duplicate.
    let expired = serde_json::to_vec(&json!({
        "event": "PIX_AUTOMATIC_EXPIRED",
        "subscription": {
            "globalID": "global_pix_auto_1",
            "status": "EXPIRED",
            "createdAt": "2026-12-19T12:00:00Z"
        }
    }))
    .expect("expired payload");
    let expired_event = provider.verify_webhook(&sign(&expired), &expired).await.expect("expired");
    assert_ne!(subscription_event.dedup_key, expired_event.dedup_key);
    assert_ne!(expired_event.dedup_key, first_event.dedup_key);
}
