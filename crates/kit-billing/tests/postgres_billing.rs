//! Real PostgreSQL 17 + dual-adapter Axum HTTP mock end-to-end suite for
//! `kit-billing`, `kit-billing-stripe`, and `kit-billing-abacatepay`.
//!
//! Requires the running test container on `127.0.0.1:55443`:
//! `postgres://postgres:postgres@127.0.0.1:55443/kit_billing_test`.

#![allow(clippy::too_many_lines)]

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use axum::Json;
use axum::Router;
use axum::extract::{Request, State};
use axum::http::{HeaderMap, HeaderName, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::any;
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use hmac::{Hmac, KeyInit, Mac};
use kit_billing::{
    BILLING_TYPE_FILES, BillingConfig, BillingOverviewPageProps, BillingPiiCipher,
    BillingPrivacyHook, BillingProviderRegistry, BillingService, BillingServiceError,
    BillingServiceProvider, IngestWebhookOutcome, PostgresEntitlementChecker, PricingModeDto,
    UpsertCustomerInput, UpsertPlanInput, UpsertPlanPriceInput, export_billing_types,
    hash_public_lead_token, register_public_billing_routes,
};
use kit_billing_abacatepay::{AbacatePayBillingProvider, AbacatePayConfig};
use kit_billing_stripe::{StripeBillingProvider, StripeConfig};
use kit_core::billing::{
    BillingEnvironment, BillingError, BillingInterval, BillingProvider, BillingProviderId,
    BillingWebhookEvent, CancelSubscriptionRequest, CanonicalPayment, CanonicalSubscription,
    CheckoutSession, CountryCode, CreateCheckoutRequest, CurrencyCode, EntitlementSourceType,
    Money, PayerMetadata, PaymentMethodKind, PaymentStatus, PortalRequest, PricingMode,
    ProviderCapabilities, RefundRequest, SubscriptionStatus, TaxIdPolicy, WebhookError,
};
use kit_core::controls::{ActorPermissionAuthorizer, Authorizer, EntitlementChecker};
use kit_core::extensions::{PrivacyHook, PrivacySubject};
use kit_core::i18n::IsoDateTime;
use kit_core::provider::{KitCoreBootState, KitCoreServiceProvider};
use kit_core::tenancy::{AccountId, ActorContext, UserId, with_tenant_tx};
use laravel::config::Env;
use laravel::config::database::ConnectionConfig;
use laravel::testing::{MakesConsoleRequests, MakesHttpRequests};
use laravel::{Application, db};
use serde_json::{Value, json};
use sha2::Sha256;
use tempfile::TempDir;
use tokio::net::TcpListener;
use tokio::sync::{Mutex as AsyncMutex, OnceCell, mpsc};
use uuid::Uuid;

fn pg_port() -> String {
    std::env::var("KIT_PG_PORT").unwrap_or_else(|_| "55443".to_owned())
}

fn super_db_url() -> String {
    format!(
        "postgres://postgres:postgres@127.0.0.1:{}/kit_billing_test",
        pg_port()
    )
}

fn admin_db_url() -> String {
    format!(
        "postgres://migrator_admin:migrator_pass@127.0.0.1:{}/kit_billing_test",
        pg_port()
    )
}

fn app_db_url() -> String {
    format!(
        "postgres://app_user:app_pass@127.0.0.1:{}/kit_billing_test",
        pg_port()
    )
}

const STRIPE_API_KEY: &str = "sk_test_kit_billing_integration";
const STRIPE_WEBHOOK_SECRET: &str = "whsec_kit_billing_stripe_test";
const ABACATE_API_KEY: &str = "ak_test_kit_billing_integration";
const ABACATE_WEBHOOK_SECRET: &str = "whsec_kit_billing_abacate_test";
const ABACATE_WEBHOOK_PUBLIC_KEY: &str = "whpub_kit_billing_abacate_test";

const ISOLATED_PORT: u16 = 18013;

type HmacSha256 = Hmac<Sha256>;

static PG_LOCK: AsyncMutex<()> = AsyncMutex::const_new(());
static READY: OnceCell<()> = OnceCell::const_new();

// ---------------------------------------------------------------------------
// Mock provider HTTP API
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
struct MockRequest {
    method: String,
    path: String,
    headers: BTreeMap<String, String>,
    body: String,
}

#[derive(Clone)]
struct MockState {
    routes: Arc<Mutex<HashMap<String, Value>>>,
    requests: Arc<Mutex<Vec<MockRequest>>>,
}

fn route_key(method: &str, path: &str) -> String {
    format!("{} {}", method.to_ascii_uppercase(), path)
}

async fn mock_handler(State(state): State<MockState>, request: Request) -> Response {
    let (parts, body) = request.into_parts();
    let method = parts.method;
    let uri = parts.uri;
    let path = uri
        .path_and_query()
        .map_or_else(|| uri.path().to_owned(), |pq| pq.as_str().to_owned());
    let mut headers = BTreeMap::new();
    for (name, value) in &parts.headers {
        let entry = headers
            .entry(name.as_str().to_ascii_lowercase())
            .or_insert_with(String::new);
        if !entry.is_empty() {
            entry.push(',');
        }
        entry.push_str(&String::from_utf8_lossy(value.as_bytes()));
    }
    let body_bytes = axum::body::to_bytes(body, usize::MAX)
        .await
        .unwrap_or_default();
    let body_text = String::from_utf8_lossy(&body_bytes).into_owned();
    let request_method = method.as_str().to_ascii_uppercase();
    state
        .requests
        .lock()
        .expect("mock requests mutex")
        .push(MockRequest {
            method: request_method.clone(),
            path: path.clone(),
            headers,
            body: body_text,
        });
    let key = route_key(&request_method, &path);
    let body = state
        .routes
        .lock()
        .expect("mock routes mutex")
        .get(&key)
        .cloned();
    match body {
        Some(value) => (StatusCode::OK, Json(value)).into_response(),
        None => (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": { "message": format!("unmocked route {key}") } })),
        )
            .into_response(),
    }
}

struct MockApi {
    base_url: String,
    state: MockState,
    shutdown: Option<mpsc::Sender<()>>,
    task: Option<tokio::task::JoinHandle<()>>,
}

impl MockApi {
    async fn start(port: u16) -> Self {
        let listener = TcpListener::bind(("127.0.0.1", port))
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

    fn base_url(&self) -> &str {
        &self.base_url
    }

    fn set(&self, method: &str, path: &str, body: Value) {
        self.state
            .routes
            .lock()
            .expect("mock routes mutex")
            .insert(route_key(method, path), body);
    }

    fn request_paths(&self) -> Vec<(String, String)> {
        self.recorded_requests()
            .into_iter()
            .map(|request| (request.method, request.path))
            .collect()
    }

    fn recorded_requests(&self) -> Vec<MockRequest> {
        self.state
            .requests
            .lock()
            .expect("mock requests mutex")
            .clone()
    }

    async fn stop(mut self) {
        if let Some(tx) = self.shutdown.take() {
            let _ = tx.send(()).await;
        }
        if let Some(task) = self.task.take() {
            let _ = task.await;
        }
    }
}

// ---------------------------------------------------------------------------
// Application, database bootstrap, and provider construction
// ---------------------------------------------------------------------------

fn test_app() -> Application {
    Application::configure()
        .replace_env(Env::default())
        .with_config(|config, _| {
            config.cache.default = "memory".into();
            config.queue.default = "sync".into();
            config.database.default = "app".into();
            config
                .database
                .add_connection("app", ConnectionConfig::new(app_db_url()).max_connections(4));
            config
                .database
                .add_connection("admin", ConnectionConfig::new(admin_db_url()));
            config
                .database
                .add_connection("superuser", ConnectionConfig::new(super_db_url()));
        })
        .with_providers(|providers| {
            providers.add(BillingServiceProvider);
            providers.add(KitCoreServiceProvider);
        })
        .create()
}

async fn prepare_database() -> laravel::Result<()> {
    let su = db::connection("superuser")?;

    let admin_exists = su
        .query("SELECT count(*) FROM pg_roles WHERE rolname = 'migrator_admin'")
        .scalar::<i64>()
        .await?
        .unwrap_or(0);
    if admin_exists == 0 {
        su.query("CREATE ROLE migrator_admin LOGIN PASSWORD 'migrator_pass' NOSUPERUSER BYPASSRLS")
            .statement()
            .await?;
    } else {
        su.query(
            "ALTER ROLE migrator_admin WITH LOGIN PASSWORD 'migrator_pass' NOSUPERUSER BYPASSRLS",
        )
        .statement()
        .await?;
    }

    let app_exists = su
        .query("SELECT count(*) FROM pg_roles WHERE rolname = 'app_user'")
        .scalar::<i64>()
        .await?
        .unwrap_or(0);
    if app_exists == 0 {
        su.query(
            "CREATE ROLE app_user LOGIN PASSWORD 'app_pass' NOSUPERUSER NOBYPASSRLS NOINHERIT",
        )
        .statement()
        .await?;
    } else {
        su.query(
            "ALTER ROLE app_user WITH LOGIN PASSWORD 'app_pass' NOSUPERUSER NOBYPASSRLS NOINHERIT",
        )
        .statement()
        .await?;
    }
    su.query("REVOKE migrator_admin FROM app_user")
        .statement()
        .await?;

    su.query("DROP SCHEMA IF EXISTS public CASCADE")
        .statement()
        .await?;
    su.query("CREATE SCHEMA public AUTHORIZATION migrator_admin")
        .statement()
        .await?;
    su.query("GRANT USAGE ON SCHEMA public TO app_user")
        .statement()
        .await?;
    su.query("REVOKE ALL ON SCHEMA public FROM PUBLIC")
        .statement()
        .await?;

    Ok(())
}

async fn ensure_ready(app: &Application) {
    READY
        .get_or_init(|| async {
            app.scope(async || {
                prepare_database()
                    .await
                    .expect("prepare database roles + schema");
            })
            .await;
            let result = app.command("migrate --database admin --force").await;
            result.assert_successful();
        })
        .await;
}

fn test_cipher() -> BillingPiiCipher {
    BillingPiiCipher::new("k1", [0x11; 32], [0x22; 32]).expect("test cipher")
}

async fn build_service(
    app: &Application,
    mock: &MockApi,
    stripe_secret: &str,
    abacate_secret: &str,
    abacate_public_key: &str,
) -> BillingService {
    let config = (*app.resolve::<BillingConfig>().await).clone();
    let mut registry = BillingProviderRegistry::new();
    let stripe = StripeBillingProvider::new(
        StripeConfig::new(STRIPE_API_KEY, stripe_secret, BillingEnvironment::Sandbox)
            .with_api_base_url(mock.base_url()),
    )
    .expect("stripe provider");
    let abacate = AbacatePayBillingProvider::new(
        AbacatePayConfig::new(ABACATE_API_KEY, BillingEnvironment::Sandbox)
            .webhook_secret(abacate_secret)
            .webhook_public_key(abacate_public_key)
            .api_base_url(format!("{}/v2", mock.base_url())),
    )
    .expect("abacate provider");
    registry.register(Arc::new(stripe));
    registry.register(Arc::new(abacate));
    BillingService::new(registry, Arc::new(test_cipher()), config)
}

fn basic_payer(email: &str) -> PayerMetadata {
    PayerMetadata {
        email: email.to_owned(),
        name: None,
        tax_id: None,
        tax_id_type: None,
        phone: None,
        country: None,
        extra: BTreeMap::new(),
    }
}

fn pix_payer(email: &str) -> PayerMetadata {
    PayerMetadata {
        email: email.to_owned(),
        name: Some("Ana Payer".to_owned()),
        tax_id: Some("123.456.789-01".to_owned()),
        tax_id_type: Some("br_cpf".to_owned()),
        phone: Some("+5511999998888".to_owned()),
        country: Some(CountryCode::BR),
        extra: BTreeMap::new(),
    }
}

fn plan_input(plan_key: &str, features: &[&str], is_free: bool) -> UpsertPlanInput {
    UpsertPlanInput {
        plan_key: plan_key.to_owned(),
        name: format!("Plan {plan_key}"),
        description: Some(format!("Test plan {plan_key}")),
        features: features
            .iter()
            .map(|feature| (*feature).to_owned())
            .collect(),
        is_free,
        active: true,
        sort_order: 0,
        metadata: json!({}),
    }
}

fn customer_input(
    account_id: AccountId,
    provider: BillingProviderId,
    environment: BillingEnvironment,
    provider_customer_id: &str,
    payer: PayerMetadata,
) -> UpsertCustomerInput {
    UpsertCustomerInput {
        account_id,
        provider,
        environment,
        provider_customer_id: provider_customer_id.to_owned(),
        payer,
        billing_address: None,
        provider_metadata: json!({}),
    }
}

fn checkout_request(
    account_id: AccountId,
    plan_key: &str,
    interval: BillingInterval,
    amount_minor: i64,
    method: PaymentMethodKind,
    payer: Option<PayerMetadata>,
) -> CreateCheckoutRequest {
    CreateCheckoutRequest {
        account_id,
        plan_key: plan_key.to_owned(),
        provider_price_id: String::new(),
        interval,
        amount: Money::new(amount_minor, CurrencyCode::BRL),
        payment_method: method,
        success_url: "https://example.test/billing/success".to_owned(),
        cancel_url: "https://example.test/billing/cancel".to_owned(),
        payer,
        trial_days: None,
        correlation_id: None,
        metadata: BTreeMap::new(),
    }
}

// ---------------------------------------------------------------------------
// Webhook signing helpers
// ---------------------------------------------------------------------------

fn now_sec() -> i64 {
    jiff::Timestamp::now().as_second()
}

fn rfc3339(seconds: i64) -> String {
    jiff::Timestamp::from_second(seconds)
        .expect("valid unix timestamp")
        .to_string()
}

fn header_map(pairs: &[(&'static str, String)]) -> HeaderMap {
    let mut headers = HeaderMap::new();
    for (name, value) in pairs {
        headers.insert(
            HeaderName::from_static(name),
            HeaderValue::from_str(value).expect("valid header value"),
        );
    }
    headers
}

fn stripe_v1(secret: &str, timestamp: i64, body: &[u8]) -> String {
    let mut mac = HmacSha256::new_from_slice(secret.as_bytes()).expect("hmac key");
    mac.update(format!("{timestamp}.").as_bytes());
    mac.update(body);
    hex::encode(mac.finalize().into_bytes())
}

fn stripe_headers(secret: &str, timestamp: i64, body: &[u8]) -> HeaderMap {
    let sig = stripe_v1(secret, timestamp, body);
    header_map(&[("stripe-signature", format!("t={timestamp},v1={sig}"))])
}

fn abacate_signature(public_key: &str, body: &[u8]) -> String {
    let mut mac = HmacSha256::new_from_slice(public_key.as_bytes()).expect("hmac key");
    mac.update(body);
    STANDARD.encode(mac.finalize().into_bytes())
}

fn abacate_headers(secret: &str, public_key: &str, body: &[u8]) -> HeaderMap {
    header_map(&[
        ("x-webhook-secret", secret.to_owned()),
        ("x-webhook-signature", abacate_signature(public_key, body)),
    ])
}

#[allow(clippy::needless_pass_by_value)]
fn stripe_event(
    id: &str,
    event_type: &str,
    livemode: bool,
    created: i64,
    object: Value,
) -> Vec<u8> {
    serde_json::to_vec(&json!({
        "id": id,
        "type": event_type,
        "created": created,
        "livemode": livemode,
        "data": { "object": object },
    }))
    .expect("stripe event json")
}

#[allow(clippy::needless_pass_by_value)]
fn abacate_event(id: Option<&str>, event: &str, dev_mode: bool, data: Value) -> Vec<u8> {
    let mut payload = json!({
        "event": event,
        "devMode": dev_mode,
        "data": data,
    });
    if let Some(id) = id {
        payload["id"] = json!(id);
    }
    serde_json::to_vec(&payload).expect("abacate event json")
}

fn webhook_error(result: Result<IngestWebhookOutcome, BillingServiceError>) -> WebhookError {
    match result {
        Err(BillingServiceError::Webhook(error)) => error,
        other => panic!("expected webhook error, got {other:?}"),
    }
}

fn provider_capability_error<T: std::fmt::Debug>(
    result: Result<T, BillingServiceError>,
) -> &'static str {
    match result {
        Err(BillingServiceError::Provider(BillingError::UnsupportedCapability(capability))) => {
            capability
        }
        other => panic!("expected UnsupportedCapability, got {other:?}"),
    }
}

fn assert_not_found<T: std::fmt::Debug>(result: Result<T, BillingServiceError>) {
    match result {
        Err(BillingServiceError::NotFound(_, _)) => {}
        other => panic!("expected NotFound, got {other:?}"),
    }
}

async fn raw_customer_text(account: AccountId) -> String {
    let admin = db::connection("admin").expect("admin connection");
    let account_uuid = account.as_uuid();
    db::query!(
        admin,
        "SELECT COALESCE(string_agg(c::text, '|' ORDER BY c.id::text), '')
        FROM billing_customers c
        WHERE c.account_id = {account_uuid}"
    )
    .scalar::<String>()
    .await
    .expect("raw customer text")
    .unwrap_or_default()
}

async fn raw_webhook_payload_by_event_id(event_id: &str) -> String {
    let admin = db::connection("admin").expect("admin connection");
    let event_id = event_id.to_owned();
    db::query!(
        admin,
        "SELECT COALESCE(payload::text, '')
        FROM billing_webhook_events
        WHERE provider_event_id = {event_id}
        LIMIT 1"
    )
    .scalar::<String>()
    .await
    .expect("raw webhook payload")
    .unwrap_or_default()
}

async fn raw_webhook_payload_for_account(account: AccountId) -> String {
    let admin = db::connection("admin").expect("admin connection");
    let account_uuid = account.as_uuid();
    db::query!(
        admin,
        "SELECT COALESCE(string_agg(payload::text, '|'), '')
        FROM billing_webhook_events
        WHERE account_id = {account_uuid}"
    )
    .scalar::<String>()
    .await
    .expect("raw webhook payload for account")
    .unwrap_or_default()
}

async fn count_anonymized_violations(account: AccountId) -> i64 {
    let admin = db::connection("admin").expect("admin connection");
    let account_uuid = account.as_uuid();
    db::query!(
        admin,
        "SELECT count(*) FROM billing_customers
        WHERE account_id = {account_uuid}
          AND (
              billing_email <> 'anonymized@redacted.invalid'
              OR payer_name_encrypted IS NOT NULL
              OR tax_id_type IS NOT NULL
              OR tax_id_encrypted IS NOT NULL
              OR tax_id_hash IS NOT NULL
              OR phone_encrypted IS NOT NULL
              OR billing_address_encrypted IS NOT NULL
              OR anonymized_at IS NULL
          )"
    )
    .scalar::<i64>()
    .await
    .expect("anonymized violations")
    .unwrap_or(-1)
}

async fn seed_pii_account(
    service: &BillingService,
    mock: &MockApi,
    account: AccountId,
    suffix: &str,
) -> (String, String) {
    let now = now_sec();
    let stripe_customer = format!("cus_pii_stripe_{suffix}");
    let abacate_customer = format!("cus_pii_ab_{suffix}");
    let sub_id = format!("sub_pii_{suffix}");
    let life_id = format!("chk_pii_life_{suffix}");
    let hook_id = format!("chk_pii_hook_{suffix}");

    let stripe_payer = PayerMetadata {
        email: format!("pii-stripe-{suffix}@example.test"),
        name: Some("João Silva".to_owned()),
        tax_id: Some("123.456.789-01".to_owned()),
        tax_id_type: Some("br_cpf".to_owned()),
        phone: Some("+5511999998888".to_owned()),
        country: Some(CountryCode::BR),
        extra: BTreeMap::new(),
    };
    let mut stripe_input = customer_input(
        account,
        BillingProviderId::Stripe,
        BillingEnvironment::Sandbox,
        &stripe_customer,
        stripe_payer,
    );
    stripe_input.billing_address = Some("Rua Sigilosa, 123, 01001000".to_owned());
    service
        .upsert_customer(stripe_input)
        .await
        .expect("upsert stripe PII customer");
    service
        .upsert_customer(customer_input(
            account,
            BillingProviderId::AbacatePay,
            BillingEnvironment::Sandbox,
            &abacate_customer,
            pix_payer(&format!("pii-ab-{suffix}@example.test")),
        ))
        .await
        .expect("upsert abacate PII customer");

    mock.set(
        "GET",
        &format!("/v1/subscriptions/{sub_id}"),
        stripe_subscription_payload(
            &sub_id,
            &stripe_customer,
            account,
            "pii_plan",
            "active",
            now - 50,
            now + 30 * 86_400,
        ),
    );
    service
        .reconcile_subscription_by_id(
            BillingProviderId::Stripe,
            BillingEnvironment::Sandbox,
            &sub_id,
        )
        .await
        .expect("reconcile PII subscription");

    create_pending_one_time_checkout(
        service,
        mock,
        account,
        "pii_plan",
        BillingProviderId::AbacatePay,
        &life_id,
        1990,
    )
    .await;
    mock.set(
        "GET",
        &format!("/v2/checkouts/get?id={life_id}"),
        abacate_envelope(abacate_payment_payload(
            &life_id,
            "PAID",
            &abacate_customer,
            account,
            1990,
            0,
            now - 40,
        )),
    );
    service
        .reconcile_payment_by_id(
            BillingProviderId::AbacatePay,
            BillingEnvironment::Sandbox,
            &life_id,
        )
        .await
        .expect("reconcile PII payment");

    mock.set(
        "GET",
        &format!("/v2/checkouts/get?id={hook_id}"),
        abacate_envelope(abacate_payment_payload(
            &hook_id,
            "PAID",
            &abacate_customer,
            account,
            1990,
            0,
            now - 10,
        )),
    );
    let pii_email = format!("pii-ab-{suffix}@example.test");
    let webhook_body = abacate_event(
        Some(&format!("evt_pii_{suffix}")),
        "checkout.paid",
        true,
        json!({
            "id": hook_id,
            "status": "PAID",
            "taxId": "123.456.789-01",
            "cellphone": "+5511999998888",
            "email": pii_email,
            "name": "João Silva",
            "zipCode": "01001000",
            "customer": {
                "taxId": "123.456.789-01",
                "cellphone": "+5511999998888",
                "email": pii_email,
                "name": "João Silva",
                "zipCode": "01001000"
            }
        }),
    );
    service
        .ingest_and_reconcile_webhook(
            BillingProviderId::AbacatePay,
            BillingEnvironment::Sandbox,
            &abacate_headers(
                ABACATE_WEBHOOK_SECRET,
                ABACATE_WEBHOOK_PUBLIC_KEY,
                &webhook_body,
            ),
            &webhook_body,
        )
        .await
        .expect("ingest PII webhook");

    (
        payment_snapshot(account).await,
        subscription_snapshot(account).await,
    )
}

async fn assert_pii_redacted_at_rest(account: AccountId, suffix: &str) {
    let customer_text = raw_customer_text(account).await;
    assert!(!customer_text.is_empty(), "customer rows must exist");
    for needle in [
        "12345678901",
        "123.456.789-01",
        "+5511999998888",
        "João Silva",
        "Rua Sigilosa",
    ] {
        assert!(
            !customer_text.contains(needle),
            "raw billing_customers leaked {needle}: {customer_text}"
        );
    }
    let payload = raw_webhook_payload_by_event_id(&format!("evt_pii_{suffix}")).await;
    assert!(!payload.is_empty(), "webhook row must exist");
    assert!(payload.contains("[redacted]"), "payload must be scrubbed");
    for needle in [
        "12345678901",
        "123.456.789-01",
        "+5511999998888",
        "João Silva",
        "01001000",
    ] {
        assert!(
            !payload.contains(needle),
            "stored webhook payload leaked {needle}: {payload}"
        );
    }
    let admin = db::connection("admin").expect("admin connection");
    let account_uuid = account.as_uuid();
    let encrypted_count = db::query!(
        admin,
        "SELECT count(*) FROM billing_customers
        WHERE account_id = {account_uuid}
          AND tax_id_encrypted IS NOT NULL
          AND tax_id_hash IS NOT NULL
          AND phone_encrypted IS NOT NULL
          AND billing_email NOT LIKE 'anonymized@%'"
    )
    .scalar::<i64>()
    .await
    .expect("encrypted customer count")
    .unwrap_or(-1);
    assert_eq!(
        encrypted_count, 2,
        "both provider customers must have encrypted PII"
    );
}

async fn assert_privacy_export_redacted(account: AccountId) {
    let hook = BillingPrivacyHook::new();
    let subject = PrivacySubject {
        user_id: UserId::new(),
        account_id: Some(account),
    };
    let bundle = hook.export(&subject).await.expect("privacy export");
    assert_eq!(bundle.module_id, "billing");
    let customers = bundle.records["customers"]
        .as_array()
        .expect("customers array");
    assert_eq!(customers.len(), 2);
    let stripe_row = customers
        .iter()
        .find(|row| row["provider"] == "stripe")
        .expect("stripe customer export row");
    assert_eq!(stripe_row["hasTaxId"], json!(true));
    assert_eq!(stripe_row["hasPhone"], json!(true));
    assert_eq!(stripe_row["hasPayerName"], json!(true));
    assert_eq!(stripe_row["hasBillingAddress"], json!(true));
    assert_eq!(stripe_row["taxIdType"], json!("br_cpf"));
    assert!(
        bundle.records["subscriptions"]
            .as_array()
            .is_some_and(|rows| !rows.is_empty())
    );
    assert!(
        bundle.records["payments"]
            .as_array()
            .is_some_and(|rows| rows.len() >= 2)
    );
    assert!(
        bundle.records["entitlements"]
            .as_array()
            .is_some_and(|rows| !rows.is_empty())
    );
    let exported_text = bundle.records.to_string();
    for needle in [
        "123.456.789-01",
        "12345678901",
        "+5511999998888",
        "João Silva",
        "Rua Sigilosa",
        "v1:",
        "tax_id_encrypted",
        "phone_encrypted",
    ] {
        assert!(
            !exported_text.contains(needle),
            "privacy export leaked {needle}: {exported_text}"
        );
    }
}

async fn assert_anonymized_and_ledger_preserved(
    account: AccountId,
    suffix: &str,
    before_payments: &str,
    before_subscriptions: &str,
) {
    assert_eq!(
        count_anonymized_violations(account).await,
        0,
        "all customer PII columns must be wiped and anonymized_at set"
    );
    let admin = db::connection("admin").expect("admin connection");
    let account_uuid = account.as_uuid();
    let customers = db::query!(
        admin,
        "SELECT count(*) FROM billing_customers WHERE account_id = {account_uuid}"
    )
    .scalar::<i64>()
    .await
    .expect("anonymized customer count")
    .unwrap_or(-1);
    assert_eq!(customers, 2, "customer rows are anonymized, not deleted");
    assert_eq!(
        raw_webhook_payload_by_event_id(&format!("evt_pii_{suffix}")).await,
        "{}",
        "webhook payload must be cleared"
    );
    assert_eq!(
        raw_webhook_payload_for_account(account).await,
        "{}",
        "all account webhook payloads must be cleared"
    );
    assert_eq!(
        payment_snapshot(account).await,
        before_payments,
        "billing_payments ledger must be preserved untouched"
    );
    assert_eq!(
        subscription_snapshot(account).await,
        before_subscriptions,
        "billing_subscriptions ledger must be preserved untouched"
    );
}

fn stripe_subscription_payload(
    id: &str,
    customer: &str,
    account: AccountId,
    plan_key: &str,
    status: &str,
    updated: i64,
    period_end: i64,
) -> Value {
    json!({
        "id": id,
        "status": status,
        "customer": customer,
        "metadata": { "account_id": account.to_string(), "plan_key": plan_key },
        "items": {
            "data": [{
                "price": {
                    "id": "price_kit_test",
                    "unit_amount": 4990,
                    "currency": "BRL",
                    "recurring": { "interval": "month", "interval_count": 1 }
                },
                "quantity": 1
            }]
        },
        "current_period_start": updated.saturating_sub(30 * 86_400),
        "current_period_end": period_end,
        "updated": updated,
        "cancel_at_period_end": false
    })
}

fn stripe_checkout_paid_payload(
    id: &str,
    customer: &str,
    account: AccountId,
    amount: i64,
    refunded: i64,
    updated: i64,
) -> Value {
    json!({
        "id": id,
        "status": "complete",
        "payment_status": "paid",
        "amount_total": amount,
        "amount_refunded": refunded,
        "currency": "BRL",
        "customer": customer,
        "metadata": { "account_id": account.to_string() },
        "paid_at": updated,
        "created": updated,
        "updated": updated
    })
}

#[allow(clippy::needless_pass_by_value)]
fn abacate_envelope(data: Value) -> Value {
    json!({ "data": data, "success": true, "error": null })
}

fn abacate_subscription_payload(
    id: &str,
    status: &str,
    customer: &str,
    account: AccountId,
    plan_key: &str,
    amount: i64,
    updated: i64,
) -> Value {
    json!({
        "id": id,
        "status": status,
        "amount": amount,
        "currency": "BRL",
        "frequency": "MONTHLY",
        "method": "PIX_AUTOMATIC",
        "customerId": customer,
        "metadata": { "account_id": account.to_string(), "plan_key": plan_key },
        "currentPeriodStart": rfc3339(updated.saturating_sub(30 * 86_400)),
        "currentPeriodEnd": rfc3339(updated.saturating_add(30 * 86_400)),
        "updatedAt": rfc3339(updated),
        "createdAt": rfc3339(updated)
    })
}

fn abacate_payment_payload(
    id: &str,
    status: &str,
    customer: &str,
    account: AccountId,
    amount: i64,
    refunded: i64,
    updated: i64,
) -> Value {
    json!({
        "id": id,
        "status": status,
        "amount": amount,
        "refundedAmount": refunded,
        "currency": "BRL",
        "customerId": customer,
        "metadata": { "account_id": account.to_string() },
        "paidAt": rfc3339(updated),
        "updatedAt": rfc3339(updated),
        "createdAt": rfc3339(updated)
    })
}

async fn seed_catalog_price(
    service: &BillingService,
    plan_key: &str,
    provider: BillingProviderId,
    interval: BillingInterval,
    amount_minor: i64,
) {
    let plans = service
        .list_active_plans()
        .await
        .expect("list active plans");
    let plan = plans
        .into_iter()
        .find(|plan| plan.plan_key == plan_key)
        .unwrap_or_else(|| panic!("catalog plan `{plan_key}` must be seeded before price"));
    let billing_plan_id = Uuid::parse_str(&plan.id).expect("plan uuid");
    let interval_s = match interval {
        BillingInterval::OneTime => "one_time",
        BillingInterval::Weekly => "weekly",
        BillingInterval::Monthly => "monthly",
        BillingInterval::Quarterly => "quarterly",
        BillingInterval::Semiannually => "semiannually",
        BillingInterval::Annually => "annually",
    };
    let provider_price_id = format!(
        "price_{plan_key}_{}_{interval_s}_{amount_minor}",
        provider.as_str()
    )
    .to_ascii_lowercase();
    service
        .upsert_plan_price(UpsertPlanPriceInput {
            billing_plan_id,
            provider,
            environment: BillingEnvironment::Sandbox,
            provider_product_id: format!("prod_{plan_key}"),
            provider_price_id,
            interval,
            amount: Money::new(amount_minor, CurrencyCode::BRL),
            pricing_mode: PricingMode::Fixed,
            min_amount_minor: 0,
            max_amount_minor: None,
            preset_amounts_minor: Vec::new(),
            active: true,
            metadata: json!({}),
        })
        .await
        .expect("upsert catalog price");
}

async fn create_pending_one_time_checkout(
    service: &BillingService,
    mock: &MockApi,
    account: AccountId,
    plan_key: &str,
    provider: BillingProviderId,
    provider_payment_id: &str,
    amount_minor: i64,
) {
    seed_catalog_price(
        service,
        plan_key,
        provider,
        BillingInterval::OneTime,
        amount_minor,
    )
    .await;
    match provider {
        BillingProviderId::Stripe => {
            mock.set(
                "POST",
                "/v1/checkout/sessions",
                json!({
                    "id": provider_payment_id,
                    "url": format!("https://stripe.test/{provider_payment_id}"),
                    "amount_total": amount_minor,
                    "currency": "BRL",
                    "status": "open",
                    "expires_at": now_sec() + 3600,
                }),
            );
            let session = service
                .create_checkout(
                    provider,
                    BillingEnvironment::Sandbox,
                    checkout_request(
                        account,
                        plan_key,
                        BillingInterval::OneTime,
                        amount_minor,
                        PaymentMethodKind::Card,
                        Some(basic_payer("checkout@example.test")),
                    ),
                )
                .await
                .expect("stripe one-time checkout");
            assert_eq!(session.external_id, provider_payment_id);
        }
        BillingProviderId::AbacatePay => {
            mock.set(
                "POST",
                "/v2/checkouts/create",
                abacate_envelope(json!({
                    "id": provider_payment_id,
                    "url": format!("https://abacate.test/{provider_payment_id}"),
                    "amount": amount_minor,
                    "currency": "BRL",
                    "status": "PENDING",
                    "expiresAt": rfc3339(now_sec() + 3600),
                })),
            );
            let session = service
                .create_checkout(
                    provider,
                    BillingEnvironment::Sandbox,
                    checkout_request(
                        account,
                        plan_key,
                        BillingInterval::OneTime,
                        amount_minor,
                        PaymentMethodKind::PixManual,
                        Some(pix_payer("checkout@example.test")),
                    ),
                )
                .await
                .expect("abacate one-time checkout");
            assert_eq!(session.external_id, provider_payment_id);
        }
        other => panic!("unsupported provider in fixture: {other}"),
    }
}

#[derive(Debug, db::FromRow)]
struct SubscriptionStateRow {
    status: String,
    cancel_at_period_end: bool,
    payment_method_kind: String,
}

async fn subscription_state(
    account: AccountId,
    provider: BillingProviderId,
    sub_id: &str,
) -> Option<SubscriptionStateRow> {
    let admin = db::connection("admin").expect("admin connection");
    let account_uuid = account.as_uuid();
    let provider_s = provider.as_str();
    let sub_id = sub_id.to_owned();
    db::query!(
        admin,
        "SELECT status, cancel_at_period_end, payment_method_kind
        FROM billing_subscriptions
        WHERE account_id = {account_uuid}
          AND provider = {provider_s}
          AND environment = 'sandbox'
          AND provider_subscription_id = {sub_id}"
    )
    .select_one_as::<SubscriptionStateRow>()
    .await
    .expect("subscription state query")
}

#[derive(Debug, db::FromRow)]
struct PaymentStateRow {
    kind: String,
    status: String,
    refunded_minor: i64,
}

async fn payment_state(
    account: AccountId,
    provider: BillingProviderId,
    payment_id: &str,
) -> Option<PaymentStateRow> {
    let admin = db::connection("admin").expect("admin connection");
    let account_uuid = account.as_uuid();
    let provider_s = provider.as_str();
    let payment_id = payment_id.to_owned();
    db::query!(
        admin,
        "SELECT kind, status, refunded_minor
        FROM billing_payments
        WHERE account_id = {account_uuid}
          AND provider = {provider_s}
          AND environment = 'sandbox'
          AND provider_payment_id = {payment_id}"
    )
    .select_one_as::<PaymentStateRow>()
    .await
    .expect("payment state query")
}

async fn payment_snapshot(account: AccountId) -> String {
    let admin = db::connection("admin").expect("admin connection");
    let account = account.as_uuid();
    db::query!(
        admin,
        "SELECT COALESCE(string_agg(
            provider || ':' || provider_payment_id || ':' || kind || ':' || status
            || ':' || amount_minor::text || ':' || refunded_minor::text,
            ',' ORDER BY provider_payment_id
        ), '') FROM billing_payments WHERE account_id = {account}"
    )
    .scalar::<String>()
    .await
    .expect("payment snapshot")
    .unwrap_or_default()
}

async fn subscription_snapshot(account: AccountId) -> String {
    let admin = db::connection("admin").expect("admin connection");
    let account = account.as_uuid();
    db::query!(
        admin,
        "SELECT COALESCE(string_agg(
            provider || ':' || provider_subscription_id || ':' || status
            || ':' || amount_minor::text,
            ',' ORDER BY provider_subscription_id
        ), '') FROM billing_subscriptions WHERE account_id = {account}"
    )
    .scalar::<String>()
    .await
    .expect("subscription snapshot")
    .unwrap_or_default()
}

async fn insert_ledger_payment_fixture(
    account: AccountId,
    provider: BillingProviderId,
    customer_external_id: &str,
    payment_external_id: &str,
    kind: &str,
    amount_minor: i64,
) -> Uuid {
    let admin = db::connection("admin").expect("admin connection");
    let account_uuid = account.as_uuid();
    let provider_s = provider.as_str();
    let customer_ext = customer_external_id.to_owned();
    let customer_id = db::query!(
        admin,
        "SELECT id FROM billing_customers
        WHERE account_id = {account_uuid}
          AND provider = {provider_s}
          AND environment = 'sandbox'
          AND provider_customer_id = {customer_ext}"
    )
    .scalar::<Uuid>()
    .await
    .expect("customer lookup")
    .expect("customer exists");
    let id = Uuid::now_v7();
    let env = "sandbox";
    let provider_payment_id = payment_external_id.to_owned();
    let kind_s = kind.to_owned();
    let currency = "BRL";
    db::query!(
        admin,
        "INSERT INTO billing_payments (
            id, account_id, billing_customer_id, provider, environment,
            provider_payment_id, kind, status, amount_minor, refunded_minor, currency
        )
        VALUES (
            {id}, {account_uuid}, {customer_id}, {provider_s}, {env},
            {provider_payment_id}, {kind_s}, 'succeeded', {amount_minor}, 0, {currency}
        )"
    )
    .statement()
    .await
    .expect("insert ledger payment fixture");
    id
}

// ---------------------------------------------------------------------------
// Database inspection helpers (run on the BYPASSRLS admin connection)
// ---------------------------------------------------------------------------

async fn admin_scalar_i64(sql: &'static str) -> i64 {
    let admin = db::connection("admin").expect("admin connection");
    admin
        .query(sql)
        .scalar::<i64>()
        .await
        .expect("admin scalar i64")
        .unwrap_or(0)
}

async fn count_webhook_events() -> i64 {
    admin_scalar_i64("SELECT count(*) FROM billing_webhook_events").await
}

async fn count_entitlements_for_account(account_id: AccountId) -> i64 {
    let admin = db::connection("admin").expect("admin connection");
    let account = account_id.as_uuid();
    db::query!(
        admin,
        "SELECT count(*) FROM account_entitlements WHERE account_id = {account}"
    )
    .scalar::<i64>()
    .await
    .expect("count entitlements")
    .unwrap_or(0)
}

async fn count_active_entitlements_for_account(account_id: AccountId) -> i64 {
    let admin = db::connection("admin").expect("admin connection");
    let account = account_id.as_uuid();
    db::query!(
        admin,
        "SELECT count(*) FROM account_entitlements
        WHERE account_id = {account} AND revoked_at IS NULL"
    )
    .scalar::<i64>()
    .await
    .expect("count active entitlements")
    .unwrap_or(0)
}

// ---------------------------------------------------------------------------
// Scenario 0: isolated mock port 18013 works and shuts down cleanly
// ---------------------------------------------------------------------------

#[tokio::test]
async fn scenario_00_isolated_mock_port_18013() {
    let _guard = PG_LOCK.lock().await;
    let app = test_app();
    ensure_ready(&app).await;
    let mock = MockApi::start(ISOLATED_PORT).await;
    mock.set(
        "POST",
        "/v1/checkout/sessions",
        json!({
            "id": "cs_port_18013",
            "url": "https://stripe.test/cs_port_18013",
            "amount_total": 1990,
            "currency": "BRL",
            "status": "open",
            "expires_at": now_sec() + 3600,
        }),
    );
    let service = build_service(
        &app,
        &mock,
        STRIPE_WEBHOOK_SECRET,
        ABACATE_WEBHOOK_SECRET,
        ABACATE_WEBHOOK_PUBLIC_KEY,
    )
    .await;
    let account = AccountId::new();

    app.scope(async || {
        service
            .upsert_plan(plan_input("port_plan", &["export_pdf"], false))
            .await
            .expect("upsert port plan");
        seed_catalog_price(
            &service,
            "port_plan",
            BillingProviderId::Stripe,
            BillingInterval::OneTime,
            1990,
        )
        .await;
        let session = service
            .create_checkout(
                BillingProviderId::Stripe,
                BillingEnvironment::Sandbox,
                checkout_request(
                    account,
                    "port_plan",
                    BillingInterval::OneTime,
                    1990,
                    PaymentMethodKind::Card,
                    None,
                ),
            )
            .await
            .expect("checkout over isolated port");
        assert_eq!(session.external_id, "cs_port_18013");
        assert_eq!(session.url, "https://stripe.test/cs_port_18013");
    })
    .await;

    let requests = mock.request_paths();
    assert!(
        requests
            .iter()
            .any(|(method, path)| method == "POST" && path == "/v1/checkout/sessions"),
        "mock on 18013 should have received the checkout request: {requests:?}"
    );

    mock.stop().await;

    // The listener must be released after graceful shutdown.
    let rebound = TcpListener::bind(("127.0.0.1", ISOLATED_PORT))
        .await
        .expect("isolated port 18013 released after mock shutdown");
    drop(rebound);
}

// ---------------------------------------------------------------------------
// Scenario 1: boot, migrations, and RLS metadata
// ---------------------------------------------------------------------------

#[derive(Debug, db::FromRow)]
struct RlsMetadataRow {
    relname: String,
    relrowsecurity: bool,
    relforcerowsecurity: bool,
}

#[tokio::test]
async fn scenario_01_boot_migrations_and_rls_metadata() {
    let _guard = PG_LOCK.lock().await;
    let app = test_app();
    app.boot().await.expect("billing provider boots");

    let boot_state = app.resolve::<KitCoreBootState>().await;
    assert_eq!(
        boot_state.count(),
        1,
        "KitCoreServiceProvider must boot once even when registered twice"
    );
    let modules = app.resolve::<kit_core::registries::ModuleRegistry>().await;
    assert!(modules.contains(kit_billing::MODULE_ID));
    let permissions = app
        .resolve::<kit_core::registries::PermissionRegistry>()
        .await;
    assert!(permissions.contains(kit_billing::PERMISSION_READ));
    assert!(permissions.contains(kit_billing::PERMISSION_MANAGE));
    let page_contracts = app
        .resolve::<kit_core::registries::PageContractRegistry>()
        .await;
    assert!(page_contracts.component("Billing/Overview").is_some());
    assert!(
        page_contracts
            .all()
            .iter()
            .any(|contract| contract.rust_type == "BillingOverviewPageProps")
    );
    let registry = app.resolve::<BillingProviderRegistry>().await;
    assert!(
        registry.all().is_empty(),
        "fresh registry has no adapters yet"
    );
    let config = app.resolve::<BillingConfig>().await;
    assert_eq!(config.merchant_country, CountryCode::BR);
    assert_eq!(config.default_environment, BillingEnvironment::Sandbox);
    assert_eq!(
        config.grace_period_secs,
        kit_billing::DEFAULT_GRACE_PERIOD_SECS
    );

    ensure_ready(&app).await;

    app.scope(async || {
        let su = db::connection("superuser").expect("superuser connection");
        let admin = db::connection("admin").expect("admin connection");

        // All 7 billing tables exist.
        let table_count = su
            .query(
                "SELECT count(*) FROM pg_tables
                 WHERE schemaname = 'public'
                   AND tablename IN (
                       'billing_plans', 'billing_plan_prices', 'billing_customers',
                       'billing_subscriptions', 'billing_payments',
                       'billing_webhook_events', 'account_entitlements'
                   )",
            )
            .scalar::<i64>()
            .await
            .expect("count billing tables")
            .unwrap_or(0);
        assert_eq!(table_count, 7, "all 7 billing tables must exist");

        // RLS enabled AND forced on all 4 tenant tables.
        let rows = admin
            .query(
                "SELECT c.relname, c.relrowsecurity, c.relforcerowsecurity
                 FROM pg_class c
                 JOIN pg_namespace n ON n.oid = c.relnamespace
                 WHERE n.nspname = 'public'
                   AND c.relname IN (
                       'billing_customers', 'billing_subscriptions',
                       'billing_payments', 'account_entitlements'
                   )
                 ORDER BY c.relname",
            )
            .select_as::<RlsMetadataRow>()
            .await
            .expect("rls metadata");
        assert_eq!(rows.len(), 4, "expected 4 tenant tables: {rows:?}");
        for row in &rows {
            assert!(
                row.relrowsecurity,
                "{} must have ENABLE ROW LEVEL SECURITY",
                row.relname
            );
            assert!(
                row.relforcerowsecurity,
                "{} must have FORCE ROW LEVEL SECURITY",
                row.relname
            );
        }

        // billing_resolve_account_id exists, is SECURITY DEFINER, PUBLIC execute revoked,
        // app_user execute granted.
        let secdef = su
            .query(
                "SELECT p.prosecdef
                 FROM pg_proc p
                 JOIN pg_namespace n ON n.oid = p.pronamespace
                 WHERE n.nspname = 'public'
                   AND p.proname = 'billing_resolve_account_id'",
            )
            .scalar::<bool>()
            .await
            .expect("resolve function secdef")
            .unwrap_or(false);
        assert!(
            secdef,
            "billing_resolve_account_id must be SECURITY DEFINER"
        );

        let public_execute = su
            .query(
                "SELECT EXISTS (
                     SELECT 1
                     FROM pg_proc p
                     JOIN pg_namespace n ON n.oid = p.pronamespace
                     CROSS JOIN LATERAL aclexplode(
                         COALESCE(p.proacl, acldefault('f', p.proowner))
                     ) AS a
                     WHERE n.nspname = 'public'
                       AND p.proname = 'billing_resolve_account_id'
                       AND a.grantee = 0
                       AND a.privilege_type = 'EXECUTE'
                 )",
            )
            .scalar::<bool>()
            .await
            .expect("public execute check")
            .unwrap_or(true);
        assert!(
            !public_execute,
            "PUBLIC must not execute billing_resolve_account_id"
        );

        let app_user_execute = su
            .query(
                "SELECT has_function_privilege(
                     'app_user',
                     'public.billing_resolve_account_id(text,text,text,text,text)',
                     'EXECUTE'
                 )",
            )
            .scalar::<bool>()
            .await
            .expect("app_user execute check")
            .unwrap_or(false);
        assert!(
            app_user_execute,
            "app_user must execute billing_resolve_account_id"
        );

        // app_user is NOSUPERUSER NOBYPASSRLS and owns zero tables.
        let app_bypass = su
            .query("SELECT rolbypassrls FROM pg_roles WHERE rolname = 'app_user'")
            .scalar::<bool>()
            .await
            .expect("app_user bypassrls")
            .unwrap_or(true);
        assert!(!app_bypass, "app_user must be NOBYPASSRLS");
        let app_super = su
            .query("SELECT rolsuper FROM pg_roles WHERE rolname = 'app_user'")
            .scalar::<bool>()
            .await
            .expect("app_user rolsuper")
            .unwrap_or(true);
        assert!(!app_super, "app_user must be NOSUPERUSER");

        let app_owned = su
            .query(
                "SELECT count(*)
                 FROM pg_class c
                 JOIN pg_namespace n ON n.oid = c.relnamespace
                 JOIN pg_roles r ON r.oid = c.relowner
                 WHERE n.nspname = 'public'
                   AND c.relkind = 'r'
                   AND r.rolname = 'app_user'",
            )
            .scalar::<i64>()
            .await
            .expect("app_user owned tables")
            .unwrap_or(-1);
        assert_eq!(app_owned, 0, "app_user must own zero tables");
    })
    .await;
}

// ---------------------------------------------------------------------------
// Scenario 2: redirect discipline — checkout never grants entitlements
// ---------------------------------------------------------------------------

#[tokio::test]
async fn scenario_02_redirect_discipline_stripe_and_abacate() {
    let _guard = PG_LOCK.lock().await;
    let app = test_app();
    ensure_ready(&app).await;
    let mock = MockApi::start(0).await;
    let service = build_service(
        &app,
        &mock,
        STRIPE_WEBHOOK_SECRET,
        ABACATE_WEBHOOK_SECRET,
        ABACATE_WEBHOOK_PUBLIC_KEY,
    )
    .await;
    let account = AccountId::new();

    mock.set(
        "POST",
        "/v1/checkout/sessions",
        json!({
            "id": "cs_redirect_sub",
            "url": "https://stripe.test/cs_redirect_sub",
            "amount_total": 4990,
            "currency": "BRL",
            "status": "open",
            "expires_at": now_sec() + 3600,
        }),
    );
    mock.set(
        "POST",
        "/v2/checkouts/create",
        json!({
            "data": {
                "id": "pix_char_redirect_one",
                "url": "https://abacate.test/pix_char_redirect_one",
                "amount": 1990,
                "currency": "BRL",
                "status": "PENDING",
                "expiresAt": rfc3339(now_sec() + 3600),
            },
            "success": true,
            "error": null,
        }),
    );
    mock.set(
        "POST",
        "/v2/subscriptions/create",
        json!({
            "data": {
                "id": "ab_sub_redirect",
                "url": "https://abacate.test/ab_sub_redirect",
                "amount": 4990,
                "currency": "BRL",
                "status": "PENDING",
                "expiresAt": rfc3339(now_sec() + 3600),
            },
            "success": true,
            "error": null,
        }),
    );

    app.scope(async || {
        service
            .upsert_plan(plan_input("redirect_plan", &["pro_analytics"], false))
            .await
            .expect("upsert redirect plan");
        for (provider, interval, amount) in [
            (BillingProviderId::Stripe, BillingInterval::Monthly, 4990),
            (BillingProviderId::Stripe, BillingInterval::OneTime, 1990),
            (
                BillingProviderId::AbacatePay,
                BillingInterval::OneTime,
                1990,
            ),
            (
                BillingProviderId::AbacatePay,
                BillingInterval::Monthly,
                4990,
            ),
        ] {
            seed_catalog_price(&service, "redirect_plan", provider, interval, amount).await;
        }
        service
            .upsert_customer(customer_input(
                account,
                BillingProviderId::Stripe,
                BillingEnvironment::Sandbox,
                "cus_redirect_stripe",
                basic_payer("redirect-stripe@example.test"),
            ))
            .await
            .expect("upsert stripe customer");
        service
            .upsert_customer(customer_input(
                account,
                BillingProviderId::AbacatePay,
                BillingEnvironment::Sandbox,
                "cus_redirect_abacate",
                pix_payer("redirect-abacate@example.test"),
            ))
            .await
            .expect("upsert abacate customer");

        // 1. Stripe subscription checkout.
        let stripe_sub = service
            .create_checkout(
                BillingProviderId::Stripe,
                BillingEnvironment::Sandbox,
                checkout_request(
                    account,
                    "redirect_plan",
                    BillingInterval::Monthly,
                    4990,
                    PaymentMethodKind::Card,
                    Some(basic_payer("redirect-stripe@example.test")),
                ),
            )
            .await
            .expect("stripe subscription checkout");
        assert_eq!(stripe_sub.external_id, "cs_redirect_sub");
        assert_eq!(
            count_entitlements_for_account(account).await,
            0,
            "stripe subscription checkout must not grant entitlements"
        );

        // 2. Stripe one-time checkout with existing customer creates pending payment row.
        mock.set(
            "POST",
            "/v1/checkout/sessions",
            json!({
                "id": "cs_redirect_one",
                "url": "https://stripe.test/cs_redirect_one",
                "amount_total": 1990,
                "currency": "BRL",
                "status": "open",
                "expires_at": now_sec() + 3600,
            }),
        );
        let stripe_one = service
            .create_checkout(
                BillingProviderId::Stripe,
                BillingEnvironment::Sandbox,
                checkout_request(
                    account,
                    "redirect_plan",
                    BillingInterval::OneTime,
                    1990,
                    PaymentMethodKind::Card,
                    Some(basic_payer("redirect-stripe@example.test")),
                ),
            )
            .await
            .expect("stripe one-time checkout");
        assert_eq!(stripe_one.external_id, "cs_redirect_one");

        // 3. AbacatePay one-time Pix checkout (creates pending payment row).
        let abacate_one = service
            .create_checkout(
                BillingProviderId::AbacatePay,
                BillingEnvironment::Sandbox,
                checkout_request(
                    account,
                    "redirect_plan",
                    BillingInterval::OneTime,
                    1990,
                    PaymentMethodKind::PixManual,
                    Some(pix_payer("redirect-abacate@example.test")),
                ),
            )
            .await
            .expect("abacate one-time checkout");
        assert_eq!(abacate_one.external_id, "pix_char_redirect_one");

        // 4. AbacatePay subscription checkout.
        let abacate_sub = service
            .create_checkout(
                BillingProviderId::AbacatePay,
                BillingEnvironment::Sandbox,
                checkout_request(
                    account,
                    "redirect_plan",
                    BillingInterval::Monthly,
                    4990,
                    PaymentMethodKind::PixAutomatico,
                    Some(pix_payer("redirect-abacate@example.test")),
                ),
            )
            .await
            .expect("abacate subscription checkout");
        assert_eq!(abacate_sub.external_id, "ab_sub_redirect");

        // Zero entitlements granted by any checkout.
        assert_eq!(
            count_entitlements_for_account(account).await,
            0,
            "no checkout may grant entitlements before verified webhook reconciliation"
        );

        // Pending one-time payment rows exist for both providers.
        let admin = db::connection("admin").expect("admin connection");
        let account_uuid = account.as_uuid();
        let stripe_pending = db::query!(
            admin,
            "SELECT count(*) FROM billing_payments
             WHERE account_id = {account_uuid}
               AND provider = 'stripe'
               AND provider_payment_id = 'cs_redirect_one'
               AND status = 'pending'
               AND plan_key = 'redirect_plan'"
        )
        .scalar::<i64>()
        .await
        .expect("stripe pending payment")
        .unwrap_or(0);
        assert_eq!(stripe_pending, 1, "stripe pending payment row expected");
        let abacate_pending = db::query!(
            admin,
            "SELECT count(*) FROM billing_payments
             WHERE account_id = {account_uuid}
               AND provider = 'abacate_pay'
               AND provider_payment_id = 'pix_char_redirect_one'
               AND status = 'pending'
               AND plan_key = 'redirect_plan'"
        )
        .scalar::<i64>()
        .await
        .expect("abacate pending payment")
        .unwrap_or(0);
        assert_eq!(abacate_pending, 1, "abacate pending payment row expected");
    })
    .await;

    mock.stop().await;
}

// ---------------------------------------------------------------------------
// Scenario 3: fail-closed webhooks (Stripe)
// ---------------------------------------------------------------------------

#[tokio::test]
async fn scenario_03_stripe_webhooks_fail_closed() {
    let _guard = PG_LOCK.lock().await;
    let app = test_app();
    ensure_ready(&app).await;
    let mock = MockApi::start(0).await;
    let service = build_service(
        &app,
        &mock,
        STRIPE_WEBHOOK_SECRET,
        ABACATE_WEBHOOK_SECRET,
        ABACATE_WEBHOOK_PUBLIC_KEY,
    )
    .await;
    let service_missing_secret = build_service(
        &app,
        &mock,
        "",
        ABACATE_WEBHOOK_SECRET,
        ABACATE_WEBHOOK_PUBLIC_KEY,
    )
    .await;
    let account = AccountId::new();

    app.scope(async || {
        // Baseline: one manual entitlement that must remain untouched.
        service
            .grant_entitlement(
                account,
                "pro_analytics",
                EntitlementSourceType::ManualGrant,
                None,
                None,
                json!({}),
            )
            .await
            .expect("seed manual entitlement");
        let baseline_events = count_webhook_events().await;
        let baseline_entitlements = count_entitlements_for_account(account).await;
        assert_eq!(baseline_entitlements, 1);

        let body = stripe_event(
            "evt_fail_closed_1",
            "checkout.session.completed",
            false,
            now_sec(),
            json!({"id": "cs_fail_closed", "status": "complete"}),
        );
        let ts = now_sec();

        // 1. Missing configured secret.
        let fail = service_missing_secret
            .ingest_webhook(
                BillingProviderId::Stripe,
                BillingEnvironment::Sandbox,
                &stripe_headers("anything", ts, &body),
                &body,
            )
            .await;
        assert_eq!(webhook_error(fail), WebhookError::MissingSecret);
        assert_eq!(count_webhook_events().await, baseline_events);

        // 2. Bad signature (signed with the wrong secret).
        let fail = service
            .ingest_webhook(
                BillingProviderId::Stripe,
                BillingEnvironment::Sandbox,
                &stripe_headers("wrong_secret", ts, &body),
                &body,
            )
            .await;
        assert_eq!(webhook_error(fail), WebhookError::InvalidSignature);
        assert_eq!(count_webhook_events().await, baseline_events);

        // 3. Tampered raw body (signature computed over different bytes).
        let headers = stripe_headers(STRIPE_WEBHOOK_SECRET, ts, &body);
        let mut tampered = body.clone();
        let last = tampered.len() - 2;
        tampered[last] = b'X';
        let fail = service
            .ingest_webhook(
                BillingProviderId::Stripe,
                BillingEnvironment::Sandbox,
                &headers,
                &tampered,
            )
            .await;
        assert_eq!(webhook_error(fail), WebhookError::InvalidSignature);
        assert_eq!(count_webhook_events().await, baseline_events);

        // 4. Duplicate t= in the signature header.
        let sig = stripe_v1(STRIPE_WEBHOOK_SECRET, ts, &body);
        let duplicate_t = header_map(&[("stripe-signature", format!("t={ts},t={ts},v1={sig}"))]);
        let fail = service
            .ingest_webhook(
                BillingProviderId::Stripe,
                BillingEnvironment::Sandbox,
                &duplicate_t,
                &body,
            )
            .await;
        assert_eq!(webhook_error(fail), WebhookError::InvalidSignature);
        assert_eq!(count_webhook_events().await, baseline_events);

        // 5. Expired timestamp (outside the 300 s tolerance).
        let expired_ts = now_sec() - 1000;
        let fail = service
            .ingest_webhook(
                BillingProviderId::Stripe,
                BillingEnvironment::Sandbox,
                &stripe_headers(STRIPE_WEBHOOK_SECRET, expired_ts, &body),
                &body,
            )
            .await;
        assert_eq!(webhook_error(fail), WebhookError::ExpiredTimestamp);
        assert_eq!(count_webhook_events().await, baseline_events);

        // 6. Environment mismatch: livemode=true against sandbox adapter.
        let live_body = stripe_event(
            "evt_fail_closed_live",
            "checkout.session.completed",
            true,
            now_sec(),
            json!({"id": "cs_fail_closed_live", "status": "complete"}),
        );
        let fail = service
            .ingest_webhook(
                BillingProviderId::Stripe,
                BillingEnvironment::Sandbox,
                &stripe_headers(STRIPE_WEBHOOK_SECRET, ts, &live_body),
                &live_body,
            )
            .await;
        assert_eq!(webhook_error(fail), WebhookError::EnvironmentMismatch);
        assert_eq!(count_webhook_events().await, baseline_events);

        // 7. Missing signature header.
        let fail = service
            .ingest_webhook(
                BillingProviderId::Stripe,
                BillingEnvironment::Sandbox,
                &HeaderMap::new(),
                &body,
            )
            .await;
        assert_eq!(webhook_error(fail), WebhookError::InvalidSignature);
        assert_eq!(count_webhook_events().await, baseline_events);

        assert_eq!(
            count_entitlements_for_account(account).await,
            baseline_entitlements,
            "fail-closed Stripe webhooks must never mutate entitlements"
        );
    })
    .await;

    mock.stop().await;
}

// ---------------------------------------------------------------------------
// Scenario 3: fail-closed webhooks (AbacatePay)
// ---------------------------------------------------------------------------

#[tokio::test]
async fn scenario_03_abacate_webhooks_fail_closed() {
    let _guard = PG_LOCK.lock().await;
    let app = test_app();
    ensure_ready(&app).await;
    let mock = MockApi::start(0).await;
    let service = build_service(
        &app,
        &mock,
        STRIPE_WEBHOOK_SECRET,
        ABACATE_WEBHOOK_SECRET,
        ABACATE_WEBHOOK_PUBLIC_KEY,
    )
    .await;
    let service_missing_secret = build_service(
        &app,
        &mock,
        STRIPE_WEBHOOK_SECRET,
        "",
        ABACATE_WEBHOOK_PUBLIC_KEY,
    )
    .await;
    let service_missing_public_key = build_service(
        &app,
        &mock,
        STRIPE_WEBHOOK_SECRET,
        ABACATE_WEBHOOK_SECRET,
        "",
    )
    .await;
    let account = AccountId::new();

    app.scope(async || {
        service
            .grant_entitlement(
                account,
                "pro_analytics",
                EntitlementSourceType::ManualGrant,
                None,
                None,
                json!({}),
            )
            .await
            .expect("seed manual entitlement");
        let baseline_events = count_webhook_events().await;
        let baseline_entitlements = count_entitlements_for_account(account).await;
        assert_eq!(baseline_entitlements, 1);

        let body = abacate_event(
            Some("log_fail_closed_1"),
            "checkout.paid",
            true,
            json!({"id": "pix_char_fail_closed", "status": "PAID"}),
        );
        let valid_headers =
            abacate_headers(ABACATE_WEBHOOK_SECRET, ABACATE_WEBHOOK_PUBLIC_KEY, &body);

        // 1. Missing configured webhook secret.
        let fail = service_missing_secret
            .ingest_webhook(
                BillingProviderId::AbacatePay,
                BillingEnvironment::Sandbox,
                &valid_headers,
                &body,
            )
            .await;
        assert_eq!(webhook_error(fail), WebhookError::MissingSecret);
        assert_eq!(count_webhook_events().await, baseline_events);

        // 2. Missing configured public key.
        let fail = service_missing_public_key
            .ingest_webhook(
                BillingProviderId::AbacatePay,
                BillingEnvironment::Sandbox,
                &valid_headers,
                &body,
            )
            .await;
        assert_eq!(webhook_error(fail), WebhookError::MissingSecret);
        assert_eq!(count_webhook_events().await, baseline_events);

        // 3. Missing X-Webhook-Secret with otherwise valid signature.
        let no_secret_header = header_map(&[(
            "x-webhook-signature",
            abacate_signature(ABACATE_WEBHOOK_PUBLIC_KEY, &body),
        )]);
        let fail = service
            .ingest_webhook(
                BillingProviderId::AbacatePay,
                BillingEnvironment::Sandbox,
                &no_secret_header,
                &body,
            )
            .await;
        assert_eq!(webhook_error(fail), WebhookError::InvalidSignature);
        assert_eq!(count_webhook_events().await, baseline_events);

        // 4. Valid X-Webhook-Signature with wrong X-Webhook-Secret.
        let wrong_secret_header =
            abacate_headers("whsec_wrong_origin", ABACATE_WEBHOOK_PUBLIC_KEY, &body);
        let fail = service
            .ingest_webhook(
                BillingProviderId::AbacatePay,
                BillingEnvironment::Sandbox,
                &wrong_secret_header,
                &body,
            )
            .await;
        assert_eq!(webhook_error(fail), WebhookError::InvalidSignature);
        assert_eq!(count_webhook_events().await, baseline_events);

        // 5. Bad signature (wrong public key).
        let bad_sig_header = abacate_headers(ABACATE_WEBHOOK_SECRET, "whpub_wrong_key", &body);
        let fail = service
            .ingest_webhook(
                BillingProviderId::AbacatePay,
                BillingEnvironment::Sandbox,
                &bad_sig_header,
                &body,
            )
            .await;
        assert_eq!(webhook_error(fail), WebhookError::InvalidSignature);
        assert_eq!(count_webhook_events().await, baseline_events);

        // 6. Tampered raw body (headers signed over the original bytes).
        let mut tampered = body.clone();
        let last = tampered.len() - 2;
        tampered[last] = b'X';
        let fail = service
            .ingest_webhook(
                BillingProviderId::AbacatePay,
                BillingEnvironment::Sandbox,
                &valid_headers,
                &tampered,
            )
            .await;
        assert_eq!(webhook_error(fail), WebhookError::InvalidSignature);
        assert_eq!(count_webhook_events().await, baseline_events);

        // 7. Environment mismatch: devMode=false (live) against sandbox adapter.
        let live_body = abacate_event(
            Some("log_fail_closed_live"),
            "checkout.paid",
            false,
            json!({"id": "pix_char_fail_closed_live", "status": "PAID"}),
        );
        let live_headers = abacate_headers(
            ABACATE_WEBHOOK_SECRET,
            ABACATE_WEBHOOK_PUBLIC_KEY,
            &live_body,
        );
        let fail = service
            .ingest_webhook(
                BillingProviderId::AbacatePay,
                BillingEnvironment::Sandbox,
                &live_headers,
                &live_body,
            )
            .await;
        assert_eq!(webhook_error(fail), WebhookError::EnvironmentMismatch);
        assert_eq!(count_webhook_events().await, baseline_events);

        // 8. Missing both headers.
        let fail = service
            .ingest_webhook(
                BillingProviderId::AbacatePay,
                BillingEnvironment::Sandbox,
                &HeaderMap::new(),
                &body,
            )
            .await;
        assert_eq!(webhook_error(fail), WebhookError::InvalidSignature);
        assert_eq!(count_webhook_events().await, baseline_events);

        assert_eq!(
            count_entitlements_for_account(account).await,
            baseline_entitlements,
            "fail-closed AbacatePay webhooks must never mutate entitlements"
        );
    })
    .await;

    mock.stop().await;
}

// ---------------------------------------------------------------------------
// Scenario 4: deduplication (Stripe event id + AbacatePay canonical fields)
// ---------------------------------------------------------------------------

#[tokio::test]
async fn scenario_04_dedup_stripe_event_id() {
    let _guard = PG_LOCK.lock().await;
    let app = test_app();
    ensure_ready(&app).await;
    let mock = MockApi::start(0).await;
    let service = build_service(
        &app,
        &mock,
        STRIPE_WEBHOOK_SECRET,
        ABACATE_WEBHOOK_SECRET,
        ABACATE_WEBHOOK_PUBLIC_KEY,
    )
    .await;
    let account = AccountId::new();

    app.scope(async || {
        let baseline_events = count_webhook_events().await;
        let body = stripe_event(
            "evt_dedup_stripe_1",
            "checkout.session.completed",
            false,
            1_800_000_000,
            json!({"id": "cs_dedup_stripe", "status": "complete"}),
        );

        let first = service
            .ingest_webhook(
                BillingProviderId::Stripe,
                BillingEnvironment::Sandbox,
                &stripe_headers(STRIPE_WEBHOOK_SECRET, now_sec(), &body),
                &body,
            )
            .await
            .expect("first stripe ingest");
        assert!(!first.duplicate, "first delivery must be new");
        assert!(first.event_id.is_some());
        assert_eq!(count_webhook_events().await, baseline_events + 1);

        // Replay with a fresh signature timestamp still deduplicates on provider event id.
        let replay = service
            .ingest_webhook(
                BillingProviderId::Stripe,
                BillingEnvironment::Sandbox,
                &stripe_headers(STRIPE_WEBHOOK_SECRET, now_sec(), &body),
                &body,
            )
            .await
            .expect("replayed stripe ingest");
        assert!(replay.duplicate, "replay must report duplicate");
        assert!(replay.event_id.is_none());
        assert_eq!(
            count_webhook_events().await,
            baseline_events + 1,
            "exactly one billing_webhook_events row must be stored"
        );
        assert_eq!(count_entitlements_for_account(account).await, 0);
    })
    .await;

    mock.stop().await;
}

#[tokio::test]
async fn scenario_04_dedup_abacate_new_id_same_canonical_fields() {
    let _guard = PG_LOCK.lock().await;
    let app = test_app();
    ensure_ready(&app).await;
    let mock = MockApi::start(0).await;
    let service = build_service(
        &app,
        &mock,
        STRIPE_WEBHOOK_SECRET,
        ABACATE_WEBHOOK_SECRET,
        ABACATE_WEBHOOK_PUBLIC_KEY,
    )
    .await;
    let account = AccountId::new();

    mock.set(
        "POST",
        "/v2/checkouts/create",
        json!({
            "data": {
                "id": "chk_dedup_ab",
                "url": "https://abacate.test/chk_dedup_ab",
                "amount": 1990,
                "currency": "BRL",
                "status": "PENDING",
                "expiresAt": rfc3339(now_sec() + 3600),
            },
            "success": true,
            "error": null,
        }),
    );
    mock.set(
        "GET",
        "/v2/checkouts/get?id=chk_dedup_ab",
        json!({
            "data": {
                "id": "chk_dedup_ab",
                "status": "PAID",
                "amount": 1990,
                "currency": "BRL",
                "customerId": "cus_dedup_ab",
                "metadata": { "account_id": account.to_string() },
                "externalId": "corr_dedup_ab",
                "paidAt": rfc3339(now_sec() - 60),
                "updatedAt": rfc3339(now_sec() - 60),
            },
            "success": true,
            "error": null,
        }),
    );

    app.scope(async || {
        service
            .upsert_plan(plan_input("dedup_plan", &["export_pdf"], false))
            .await
            .expect("upsert dedup plan");
        seed_catalog_price(
            &service,
            "dedup_plan",
            BillingProviderId::AbacatePay,
            BillingInterval::OneTime,
            1990,
        )
        .await;
        service
            .upsert_customer(customer_input(
                account,
                BillingProviderId::AbacatePay,
                BillingEnvironment::Sandbox,
                "cus_dedup_ab",
                pix_payer("dedup-abacate@example.test"),
            ))
            .await
            .expect("upsert abacate customer");

        let session = service
            .create_checkout(
                BillingProviderId::AbacatePay,
                BillingEnvironment::Sandbox,
                checkout_request(
                    account,
                    "dedup_plan",
                    BillingInterval::OneTime,
                    1990,
                    PaymentMethodKind::PixManual,
                    Some(pix_payer("dedup-abacate@example.test")),
                ),
            )
            .await
            .expect("abacate checkout");
        assert_eq!(session.external_id, "chk_dedup_ab");

        let baseline_events = count_webhook_events().await;
        let canonical_data = json!({
            "id": "chk_dedup_ab",
            "status": "PAID",
            "amount": 1990,
            "currency": "BRL",
            "customerId": "cus_dedup_ab",
            "metadata": { "account_id": account.to_string() },
            "paidAt": rfc3339(1_800_000_000),
            "updatedAt": rfc3339(1_800_000_000),
        });
        let first_body = abacate_event(
            Some("log_001"),
            "checkout.paid",
            true,
            canonical_data.clone(),
        );
        let first = service
            .ingest_and_reconcile_webhook(
                BillingProviderId::AbacatePay,
                BillingEnvironment::Sandbox,
                &abacate_headers(
                    ABACATE_WEBHOOK_SECRET,
                    ABACATE_WEBHOOK_PUBLIC_KEY,
                    &first_body,
                ),
                &first_body,
            )
            .await
            .expect("first abacate delivery");
        assert!(!first.duplicate, "first delivery must be new");
        assert_eq!(count_webhook_events().await, baseline_events + 1);
        assert_eq!(
            count_active_entitlements_for_account(account).await,
            1,
            "first delivery must grant exactly one entitlement row"
        );

        // Manual redelivery with a brand-new provider id (log_002) but identical
        // canonical event fields must hit UNIQUE (provider, environment, dedup_key).
        let second_body = abacate_event(Some("log_002"), "checkout.paid", true, canonical_data);
        let second = service
            .ingest_and_reconcile_webhook(
                BillingProviderId::AbacatePay,
                BillingEnvironment::Sandbox,
                &abacate_headers(
                    ABACATE_WEBHOOK_SECRET,
                    ABACATE_WEBHOOK_PUBLIC_KEY,
                    &second_body,
                ),
                &second_body,
            )
            .await
            .expect("second abacate delivery");
        assert!(
            second.duplicate,
            "new id with identical canonical fields must dedup"
        );
        assert!(second.event_id.is_none());
        assert_eq!(
            count_webhook_events().await,
            baseline_events + 1,
            "manual redelivery must store exactly one row"
        );
        assert_eq!(
            count_entitlements_for_account(account).await,
            1,
            "entitlements must be granted once"
        );
        assert_eq!(
            count_active_entitlements_for_account(account).await,
            1,
            "entitlements must remain active once"
        );
    })
    .await;

    mock.stop().await;
}

// ---------------------------------------------------------------------------
// Scenario 5: out-of-order reconciliation
// ---------------------------------------------------------------------------

#[tokio::test]
async fn scenario_05_stripe_subscription_out_of_order_never_resurrects() {
    let _guard = PG_LOCK.lock().await;
    let app = test_app();
    ensure_ready(&app).await;
    let mock = MockApi::start(0).await;
    let service = build_service(
        &app,
        &mock,
        STRIPE_WEBHOOK_SECRET,
        ABACATE_WEBHOOK_SECRET,
        ABACATE_WEBHOOK_PUBLIC_KEY,
    )
    .await;
    let account = AccountId::new();
    let checker = PostgresEntitlementChecker::new();

    app.scope(async || {
        service
            .upsert_plan(plan_input("ooo_stripe_plan", &["pro_analytics"], false))
            .await
            .expect("upsert out-of-order plan");
        service
            .upsert_customer(customer_input(
                account,
                BillingProviderId::Stripe,
                BillingEnvironment::Sandbox,
                "cus_ooo_stripe",
                basic_payer("ooo-stripe@example.test"),
            ))
            .await
            .expect("upsert stripe customer");

        let now = now_sec();
        let period_end = now + 30 * 86_400;

        // 1. Canceled subscription reconciled FIRST.
        mock.set(
            "GET",
            "/v1/subscriptions/sub_ooo_stripe",
            stripe_subscription_payload(
                "sub_ooo_stripe",
                "cus_ooo_stripe",
                account,
                "ooo_stripe_plan",
                "canceled",
                now - 100,
                period_end,
            ),
        );
        let canceled_body = stripe_event(
            "evt_ooo_stripe_canceled",
            "customer.subscription.updated",
            false,
            now,
            json!({"id": "sub_ooo_stripe", "status": "canceled"}),
        );
        service
            .ingest_and_reconcile_webhook(
                BillingProviderId::Stripe,
                BillingEnvironment::Sandbox,
                &stripe_headers(STRIPE_WEBHOOK_SECRET, now, &canceled_body),
                &canceled_body,
            )
            .await
            .expect("canceled reconcile");
        assert_eq!(
            subscription_state(account, BillingProviderId::Stripe, "sub_ooo_stripe")
                .await
                .expect("subscription row")
                .status,
            "canceled"
        );
        assert_eq!(count_active_entitlements_for_account(account).await, 0);
        assert!(
            !checker
                .has_entitlement(account, "pro_analytics")
                .await
                .expect("checker")
        );

        // 2. Stale active update with older provider_updated_at delivered after.
        mock.set(
            "GET",
            "/v1/subscriptions/sub_ooo_stripe",
            stripe_subscription_payload(
                "sub_ooo_stripe",
                "cus_ooo_stripe",
                account,
                "ooo_stripe_plan",
                "active",
                now - 500,
                period_end,
            ),
        );
        let stale_active_body = stripe_event(
            "evt_ooo_stripe_stale_active",
            "customer.subscription.updated",
            false,
            now - 1,
            json!({"id": "sub_ooo_stripe", "status": "active"}),
        );
        service
            .ingest_and_reconcile_webhook(
                BillingProviderId::Stripe,
                BillingEnvironment::Sandbox,
                &stripe_headers(STRIPE_WEBHOOK_SECRET, now, &stale_active_body),
                &stale_active_body,
            )
            .await
            .expect("stale active reconcile");
        assert_eq!(
            subscription_state(account, BillingProviderId::Stripe, "sub_ooo_stripe")
                .await
                .expect("subscription row")
                .status,
            "canceled",
            "stale active update must not resurrect a terminal subscription"
        );
        assert_eq!(count_active_entitlements_for_account(account).await, 0);

        // 3. Stale active update with missing provider_updated_at delivered after.
        let mut no_timestamp = stripe_subscription_payload(
            "sub_ooo_stripe",
            "cus_ooo_stripe",
            account,
            "ooo_stripe_plan",
            "active",
            now - 600,
            period_end,
        );
        no_timestamp
            .as_object_mut()
            .expect("object payload")
            .remove("updated");
        mock.set("GET", "/v1/subscriptions/sub_ooo_stripe", no_timestamp);
        let no_timestamp_body = stripe_event(
            "evt_ooo_stripe_no_timestamp",
            "customer.subscription.updated",
            false,
            now - 2,
            json!({"id": "sub_ooo_stripe", "status": "active"}),
        );
        service
            .ingest_and_reconcile_webhook(
                BillingProviderId::Stripe,
                BillingEnvironment::Sandbox,
                &stripe_headers(STRIPE_WEBHOOK_SECRET, now, &no_timestamp_body),
                &no_timestamp_body,
            )
            .await
            .expect("untimestamped active reconcile");
        assert_eq!(
            subscription_state(account, BillingProviderId::Stripe, "sub_ooo_stripe")
                .await
                .expect("subscription row")
                .status,
            "canceled",
            "untimestamped active update must not resurrect a terminal subscription"
        );
        assert_eq!(count_active_entitlements_for_account(account).await, 0);
        assert!(
            !checker
                .has_entitlement(account, "pro_analytics")
                .await
                .expect("checker")
        );
    })
    .await;

    mock.stop().await;
}

#[tokio::test]
async fn scenario_05_abacate_subscription_out_of_order_never_resurrects() {
    let _guard = PG_LOCK.lock().await;
    let app = test_app();
    ensure_ready(&app).await;
    let mock = MockApi::start(0).await;
    let service = build_service(
        &app,
        &mock,
        STRIPE_WEBHOOK_SECRET,
        ABACATE_WEBHOOK_SECRET,
        ABACATE_WEBHOOK_PUBLIC_KEY,
    )
    .await;
    let account = AccountId::new();
    let checker = PostgresEntitlementChecker::new();

    app.scope(async || {
        service
            .upsert_plan(plan_input("ooo_ab_plan", &["pro_analytics"], false))
            .await
            .expect("upsert abacate out-of-order plan");
        service
            .upsert_customer(customer_input(
                account,
                BillingProviderId::AbacatePay,
                BillingEnvironment::Sandbox,
                "cus_ooo_ab",
                pix_payer("ooo-abacate@example.test"),
            ))
            .await
            .expect("upsert abacate customer");

        let now = now_sec();
        mock.set(
            "GET",
            "/v2/subscriptions/get?id=ab_sub_ooo",
            abacate_envelope(abacate_subscription_payload(
                "ab_sub_ooo",
                "CANCELLED",
                "cus_ooo_ab",
                account,
                "ooo_ab_plan",
                4990,
                now - 100,
            )),
        );
        service
            .reconcile_subscription_by_id(
                BillingProviderId::AbacatePay,
                BillingEnvironment::Sandbox,
                "ab_sub_ooo",
            )
            .await
            .expect("cancelled subscription reconcile");
        assert_eq!(
            subscription_state(account, BillingProviderId::AbacatePay, "ab_sub_ooo")
                .await
                .expect("subscription row")
                .status,
            "canceled"
        );
        assert_eq!(count_active_entitlements_for_account(account).await, 0);
        assert!(
            !checker
                .has_entitlement(account, "pro_analytics")
                .await
                .expect("checker")
        );

        // Stale ACTIVE delivered after CANCELLED must never resurrect.
        mock.set(
            "GET",
            "/v2/subscriptions/get?id=ab_sub_ooo",
            abacate_envelope(abacate_subscription_payload(
                "ab_sub_ooo",
                "ACTIVE",
                "cus_ooo_ab",
                account,
                "ooo_ab_plan",
                4990,
                now - 300,
            )),
        );
        service
            .reconcile_subscription_by_id(
                BillingProviderId::AbacatePay,
                BillingEnvironment::Sandbox,
                "ab_sub_ooo",
            )
            .await
            .expect("stale active reconcile");
        assert_eq!(
            subscription_state(account, BillingProviderId::AbacatePay, "ab_sub_ooo")
                .await
                .expect("subscription row")
                .status,
            "canceled",
            "stale ACTIVE update must not resurrect a cancelled subscription"
        );
        assert_eq!(count_active_entitlements_for_account(account).await, 0);
        assert!(
            !checker
                .has_entitlement(account, "pro_analytics")
                .await
                .expect("checker")
        );
    })
    .await;

    mock.stop().await;
}

#[tokio::test]
async fn scenario_05_payment_refunded_then_stale_succeeded() {
    let _guard = PG_LOCK.lock().await;
    let app = test_app();
    ensure_ready(&app).await;
    let mock = MockApi::start(0).await;
    let service = build_service(
        &app,
        &mock,
        STRIPE_WEBHOOK_SECRET,
        ABACATE_WEBHOOK_SECRET,
        ABACATE_WEBHOOK_PUBLIC_KEY,
    )
    .await;
    let account = AccountId::new();
    let checker = PostgresEntitlementChecker::new();

    app.scope(async || {
        service
            .upsert_plan(plan_input("ooo_pay_plan", &["export_pdf"], false))
            .await
            .expect("upsert payment ooo plan");
        service
            .upsert_customer(customer_input(
                account,
                BillingProviderId::AbacatePay,
                BillingEnvironment::Sandbox,
                "cus_ooo_pay",
                pix_payer("ooo-pay@example.test"),
            ))
            .await
            .expect("upsert abacate customer");

        create_pending_one_time_checkout(
            &service,
            &mock,
            account,
            "ooo_pay_plan",
            BillingProviderId::AbacatePay,
            "chk_ooo_pay",
            1990,
        )
        .await;

        let now = now_sec();

        // Succeeded first so an entitlement exists to be revoked by the refund.
        mock.set(
            "GET",
            "/v2/checkouts/get?id=chk_ooo_pay",
            abacate_envelope(abacate_payment_payload(
                "chk_ooo_pay",
                "PAID",
                "cus_ooo_pay",
                account,
                1990,
                0,
                now - 100,
            )),
        );
        service
            .reconcile_payment_by_id(
                BillingProviderId::AbacatePay,
                BillingEnvironment::Sandbox,
                "chk_ooo_pay",
            )
            .await
            .expect("succeeded payment reconcile");
        assert!(
            checker
                .has_entitlement(account, "export_pdf")
                .await
                .expect("checker")
        );
        assert_eq!(count_active_entitlements_for_account(account).await, 1);

        // Full refund reconciled.
        mock.set(
            "GET",
            "/v2/checkouts/get?id=chk_ooo_pay",
            abacate_envelope(abacate_payment_payload(
                "chk_ooo_pay",
                "REFUNDED",
                "cus_ooo_pay",
                account,
                1990,
                1990,
                now - 50,
            )),
        );
        service
            .reconcile_payment_by_id(
                BillingProviderId::AbacatePay,
                BillingEnvironment::Sandbox,
                "chk_ooo_pay",
            )
            .await
            .expect("refunded payment reconcile");
        let refunded = payment_state(account, BillingProviderId::AbacatePay, "chk_ooo_pay")
            .await
            .expect("payment row");
        assert_eq!(refunded.status, "refunded");
        assert_eq!(refunded.refunded_minor, 1990);
        assert_eq!(count_active_entitlements_for_account(account).await, 0);
        assert!(
            !checker
                .has_entitlement(account, "export_pdf")
                .await
                .expect("checker")
        );

        // Stale succeeded (even with a newer timestamp) delivered after refund must never
        // decrease refunded_minor or resurrect the entitlement.
        mock.set(
            "GET",
            "/v2/checkouts/get?id=chk_ooo_pay",
            abacate_envelope(abacate_payment_payload(
                "chk_ooo_pay",
                "PAID",
                "cus_ooo_pay",
                account,
                1990,
                0,
                now + 30,
            )),
        );
        service
            .reconcile_payment_by_id(
                BillingProviderId::AbacatePay,
                BillingEnvironment::Sandbox,
                "chk_ooo_pay",
            )
            .await
            .expect("stale succeeded reconcile");
        let after_stale = payment_state(account, BillingProviderId::AbacatePay, "chk_ooo_pay")
            .await
            .expect("payment row");
        assert_eq!(after_stale.status, "refunded");
        assert_eq!(
            after_stale.refunded_minor, 1990,
            "refunded_minor must never decrease"
        );
        assert_eq!(count_active_entitlements_for_account(account).await, 0);
        assert_eq!(count_entitlements_for_account(account).await, 1);
        assert!(
            !checker
                .has_entitlement(account, "export_pdf")
                .await
                .expect("checker")
        );
    })
    .await;

    mock.stop().await;
}

// ---------------------------------------------------------------------------
// Scenario 6: Pix Automático semantics
// ---------------------------------------------------------------------------

#[tokio::test]
async fn scenario_06_stripe_pix_automatico_processing_and_grace() {
    let _guard = PG_LOCK.lock().await;
    let app = test_app();
    ensure_ready(&app).await;
    let mock = MockApi::start(0).await;
    let service = build_service(
        &app,
        &mock,
        STRIPE_WEBHOOK_SECRET,
        ABACATE_WEBHOOK_SECRET,
        ABACATE_WEBHOOK_PUBLIC_KEY,
    )
    .await;
    let account = AccountId::new();
    let checker = PostgresEntitlementChecker::new();

    app.scope(async || {
        service
            .upsert_plan(plan_input("grace_plan", &["pro_analytics"], false))
            .await
            .expect("upsert grace plan");
        service
            .upsert_customer(customer_input(
                account,
                BillingProviderId::Stripe,
                BillingEnvironment::Sandbox,
                "cus_grace",
                basic_payer("grace@example.test"),
            ))
            .await
            .expect("upsert stripe customer");

        let now = now_sec();
        let period_end = now + 30 * 86_400;

        // Active Pix Automático subscription establishes the entitlement.
        let mut active_pix_auto = stripe_subscription_payload(
            "sub_grace",
            "cus_grace",
            account,
            "grace_plan",
            "active",
            now - 100,
            period_end,
        );
        active_pix_auto["metadata"]["payment_method_kind"] = json!("pix_automatico");
        mock.set("GET", "/v1/subscriptions/sub_grace", active_pix_auto);
        service
            .reconcile_subscription_by_id(
                BillingProviderId::Stripe,
                BillingEnvironment::Sandbox,
                "sub_grace",
            )
            .await
            .expect("active subscription reconcile");
        assert_eq!(
            subscription_state(account, BillingProviderId::Stripe, "sub_grace")
                .await
                .expect("subscription row")
                .payment_method_kind,
            "pix_automatico",
            "scenario_06 fixture must persist pix_automatico payment method kind"
        );
        assert!(
            checker
                .has_entitlement(account, "pro_analytics")
                .await
                .expect("checker")
        );
        assert_eq!(count_active_entitlements_for_account(account).await, 1);

        // Subscription cycle charge in processing (3-day pre-debit window) must retain
        // active entitlements.
        mock.set(
            "GET",
            "/v1/payment_intents/pi_grace_cycle",
            json!({
                "id": "pi_grace_cycle",
                "status": "processing",
                "amount": 4990,
                "currency": "BRL",
                "customer": "cus_grace",
                "subscription": "sub_grace",
                "metadata": { "account_id": account.to_string() },
                "created": now - 80,
                "updated": now - 80
            }),
        );
        service
            .reconcile_payment_by_id(
                BillingProviderId::Stripe,
                BillingEnvironment::Sandbox,
                "pi_grace_cycle",
            )
            .await
            .expect("processing cycle charge reconcile");
        let cycle_payment = payment_state(account, BillingProviderId::Stripe, "pi_grace_cycle")
            .await
            .expect("cycle payment row");
        assert_eq!(cycle_payment.kind, "subscription_cycle");
        assert_eq!(cycle_payment.status, "processing");
        assert!(
            checker
                .has_entitlement(account, "pro_analytics")
                .await
                .expect("checker"),
            "processing subscription cycle charge must not revoke entitlements"
        );
        assert_eq!(count_active_entitlements_for_account(account).await, 1);

        // past_due within grace window keeps entitlements active.
        mock.set(
            "GET",
            "/v1/subscriptions/sub_grace",
            stripe_subscription_payload(
                "sub_grace",
                "cus_grace",
                account,
                "grace_plan",
                "past_due",
                now - 20,
                now - 86_400,
            ),
        );
        service
            .reconcile_subscription_by_id(
                BillingProviderId::Stripe,
                BillingEnvironment::Sandbox,
                "sub_grace",
            )
            .await
            .expect("past_due within grace reconcile");
        assert_eq!(
            subscription_state(account, BillingProviderId::Stripe, "sub_grace")
                .await
                .expect("subscription row")
                .status,
            "past_due"
        );
        assert!(
            checker
                .has_entitlement(account, "pro_analytics")
                .await
                .expect("checker"),
            "past_due within grace_period_secs must retain active entitlements"
        );
        assert_eq!(count_active_entitlements_for_account(account).await, 1);

        // past_due beyond the grace window revokes entitlements.
        mock.set(
            "GET",
            "/v1/subscriptions/sub_grace",
            stripe_subscription_payload(
                "sub_grace",
                "cus_grace",
                account,
                "grace_plan",
                "past_due",
                now,
                now - 8 * 86_400,
            ),
        );
        service
            .reconcile_subscription_by_id(
                BillingProviderId::Stripe,
                BillingEnvironment::Sandbox,
                "sub_grace",
            )
            .await
            .expect("past_due beyond grace reconcile");
        assert_eq!(
            subscription_state(account, BillingProviderId::Stripe, "sub_grace")
                .await
                .expect("subscription row")
                .status,
            "past_due"
        );
        assert!(
            !checker
                .has_entitlement(account, "pro_analytics")
                .await
                .expect("checker"),
            "past_due beyond grace_period_secs must revoke entitlements"
        );
        assert_eq!(count_active_entitlements_for_account(account).await, 0);
        assert!(
            checker
                .active_entitlements(account)
                .await
                .expect("checker")
                .is_empty()
        );
    })
    .await;

    mock.stop().await;
}

#[tokio::test]
async fn scenario_06_abacate_pix_automatico_rejects_free_trials() {
    let _guard = PG_LOCK.lock().await;
    let app = test_app();
    ensure_ready(&app).await;
    let mock = MockApi::start(0).await;
    let service = build_service(
        &app,
        &mock,
        STRIPE_WEBHOOK_SECRET,
        ABACATE_WEBHOOK_SECRET,
        ABACATE_WEBHOOK_PUBLIC_KEY,
    )
    .await;
    let account = AccountId::new();

    app.scope(async || {
        let mut request = checkout_request(
            account,
            "trial_plan",
            BillingInterval::Monthly,
            4990,
            PaymentMethodKind::PixAutomatico,
            Some(pix_payer("trial@example.test")),
        );
        request.trial_days = Some(7);
        let result = service
            .create_checkout(
                BillingProviderId::AbacatePay,
                BillingEnvironment::Sandbox,
                request,
            )
            .await;
        assert_eq!(
            provider_capability_error(result),
            "free_trials",
            "Pix Automático on AbacatePay must reject trials via capability flags"
        );
        assert_eq!(count_entitlements_for_account(account).await, 0);
    })
    .await;

    assert!(
        mock.request_paths().is_empty(),
        "capability gate must fail before any outbound AbacatePay request"
    );
    mock.stop().await;
}

// ---------------------------------------------------------------------------
// Scenario 7: multi-provider coexistence + entitlement/RBAC separation
// ---------------------------------------------------------------------------

#[tokio::test]
async fn scenario_07_multi_provider_coexistence_and_rbac_separation() {
    let _guard = PG_LOCK.lock().await;
    let app = test_app();
    ensure_ready(&app).await;
    let mock = MockApi::start(0).await;
    let service = build_service(
        &app,
        &mock,
        STRIPE_WEBHOOK_SECRET,
        ABACATE_WEBHOOK_SECRET,
        ABACATE_WEBHOOK_PUBLIC_KEY,
    )
    .await;
    let account = AccountId::new();
    let checker = PostgresEntitlementChecker::new();

    app.scope(async || {
        service
            .upsert_plan(plan_input("coexist_stripe_plan", &["pro_analytics"], false))
            .await
            .expect("upsert stripe coexist plan");
        service
            .upsert_plan(plan_input("coexist_abacate_plan", &["export_pdf"], false))
            .await
            .expect("upsert abacate coexist plan");
        service
            .upsert_customer(customer_input(
                account,
                BillingProviderId::Stripe,
                BillingEnvironment::Sandbox,
                "cus_coex_stripe",
                basic_payer("coexist-stripe@example.test"),
            ))
            .await
            .expect("upsert stripe customer");
        service
            .upsert_customer(customer_input(
                account,
                BillingProviderId::AbacatePay,
                BillingEnvironment::Sandbox,
                "cus_coex_abacate",
                pix_payer("coexist-abacate@example.test"),
            ))
            .await
            .expect("upsert abacate customer");

        let now = now_sec();
        mock.set(
            "GET",
            "/v1/subscriptions/sub_coex_stripe",
            stripe_subscription_payload(
                "sub_coex_stripe",
                "cus_coex_stripe",
                account,
                "coexist_stripe_plan",
                "active",
                now - 50,
                now + 30 * 86_400,
            ),
        );
        service
            .reconcile_subscription_by_id(
                BillingProviderId::Stripe,
                BillingEnvironment::Sandbox,
                "sub_coex_stripe",
            )
            .await
            .expect("stripe subscription reconcile");

        create_pending_one_time_checkout(
            &service,
            &mock,
            account,
            "coexist_abacate_plan",
            BillingProviderId::AbacatePay,
            "chk_coex_abacate",
            1990,
        )
        .await;
        mock.set(
            "GET",
            "/v2/checkouts/get?id=chk_coex_abacate",
            abacate_envelope(abacate_payment_payload(
                "chk_coex_abacate",
                "PAID",
                "cus_coex_abacate",
                account,
                1990,
                0,
                now - 40,
            )),
        );
        service
            .reconcile_payment_by_id(
                BillingProviderId::AbacatePay,
                BillingEnvironment::Sandbox,
                "chk_coex_abacate",
            )
            .await
            .expect("abacate payment reconcile");

        // Same account holds both provider customers and both entitlements.
        let admin = db::connection("admin").expect("admin connection");
        let account_uuid = account.as_uuid();
        let customers = db::query!(
            admin,
            "SELECT count(*) FROM billing_customers WHERE account_id = {account_uuid}"
        )
        .scalar::<i64>()
        .await
        .expect("customer count")
        .unwrap_or(0);
        assert_eq!(customers, 2, "one Stripe + one AbacatePay customer row");
        let subscriptions = db::query!(
            admin,
            "SELECT count(*) FROM billing_subscriptions
            WHERE account_id = {account_uuid} AND provider = 'stripe'"
        )
        .scalar::<i64>()
        .await
        .expect("subscription count")
        .unwrap_or(0);
        assert_eq!(subscriptions, 1);
        let payments = db::query!(
            admin,
            "SELECT count(*) FROM billing_payments
            WHERE account_id = {account_uuid} AND provider = 'abacate_pay'"
        )
        .scalar::<i64>()
        .await
        .expect("payment count")
        .unwrap_or(0);
        assert_eq!(payments, 1);

        let active = checker
            .active_entitlements(account)
            .await
            .expect("active entitlements");
        assert_eq!(
            active,
            vec!["export_pdf".to_owned(), "pro_analytics".to_owned()]
        );
        assert!(
            checker
                .has_entitlement(account, "pro_analytics")
                .await
                .expect("checker")
        );
        assert!(
            checker
                .has_entitlement(account, "export_pdf")
                .await
                .expect("checker")
        );

        // Entitlements are distinct from RBAC permissions on ActorContext.
        let actor = ActorContext::authenticated(UserId::new(), "Payer", "payer@example.test")
            .with_permissions(["billing.read"]);
        let authorizer = ActorPermissionAuthorizer;
        assert!(
            !authorizer
                .can(&actor, "pro_analytics")
                .await
                .expect("authorizer")
        );
        assert!(
            authorizer
                .can(&actor, "billing.read")
                .await
                .expect("authorizer")
        );
        assert!(
            checker
                .has_entitlement(account, "pro_analytics")
                .await
                .expect("checker")
        );
        assert!(
            !checker
                .has_entitlement(account, "billing.read")
                .await
                .expect("checker")
        );
    })
    .await;

    mock.stop().await;
}

// ---------------------------------------------------------------------------
// Scenario 8: entitlement lifecycle and capability gates
// ---------------------------------------------------------------------------

#[tokio::test]
async fn scenario_08_free_tier_grant_and_duplicate_prevention() {
    let _guard = PG_LOCK.lock().await;
    let app = test_app();
    ensure_ready(&app).await;
    let mock = MockApi::start(0).await;
    let service = build_service(
        &app,
        &mock,
        STRIPE_WEBHOOK_SECRET,
        ABACATE_WEBHOOK_SECRET,
        ABACATE_WEBHOOK_PUBLIC_KEY,
    )
    .await;
    let account = AccountId::new();
    let checker = PostgresEntitlementChecker::new();

    app.scope(async || {
        service
            .upsert_plan(plan_input("free_plan", &["free_feature"], true))
            .await
            .expect("upsert free plan");

        let first = service
            .grant_entitlement(
                account,
                "free_feature",
                EntitlementSourceType::FreeTier,
                None,
                None,
                json!({"note": "first"}),
            )
            .await
            .expect("first free tier grant");
        let second = service
            .grant_entitlement(
                account,
                "free_feature",
                EntitlementSourceType::FreeTier,
                None,
                None,
                json!({"note": "second"}),
            )
            .await
            .expect("duplicate free tier grant");
        assert_eq!(
            first, second,
            "UNIQUE NULLS NOT DISTINCT must prevent duplicate free-tier rows"
        );

        let admin = db::connection("admin").expect("admin connection");
        let account_uuid = account.as_uuid();
        let rows = db::query!(
            admin,
            "SELECT count(*) FROM account_entitlements
            WHERE account_id = {account_uuid}
              AND feature_key = 'free_feature'
              AND source_type = 'free_tier'
              AND source_id IS NULL"
        )
        .scalar::<i64>()
        .await
        .expect("free tier row count")
        .unwrap_or(0);
        assert_eq!(rows, 1);
        let note = db::query!(
            admin,
            "SELECT metadata->>'note' FROM account_entitlements
            WHERE account_id = {account_uuid} AND feature_key = 'free_feature'"
        )
        .scalar::<String>()
        .await
        .expect("free tier metadata note")
        .unwrap_or_default();
        assert_eq!(note, "second");

        assert!(
            checker
                .has_entitlement(account, "free_feature")
                .await
                .expect("checker")
        );
        assert_eq!(
            checker
                .active_entitlements(account)
                .await
                .expect("active entitlements"),
            vec!["free_feature".to_owned()]
        );
    })
    .await;

    mock.stop().await;
}

#[tokio::test]
async fn scenario_08_subscription_lifecycle_trialing_active_canceled() {
    let _guard = PG_LOCK.lock().await;
    let app = test_app();
    ensure_ready(&app).await;
    let mock = MockApi::start(0).await;
    let service = build_service(
        &app,
        &mock,
        STRIPE_WEBHOOK_SECRET,
        ABACATE_WEBHOOK_SECRET,
        ABACATE_WEBHOOK_PUBLIC_KEY,
    )
    .await;
    let account = AccountId::new();
    let checker = PostgresEntitlementChecker::new();

    app.scope(async || {
        service
            .upsert_plan(plan_input("lifecycle_plan", &["pro_analytics"], false))
            .await
            .expect("upsert lifecycle plan");
        service
            .upsert_customer(customer_input(
                account,
                BillingProviderId::Stripe,
                BillingEnvironment::Sandbox,
                "cus_lifecycle",
                basic_payer("lifecycle@example.test"),
            ))
            .await
            .expect("upsert stripe customer");

        let now = now_sec();
        let period_end = now + 30 * 86_400;

        // 1. trialing
        let mut trialing = stripe_subscription_payload(
            "sub_lifecycle",
            "cus_lifecycle",
            account,
            "lifecycle_plan",
            "trialing",
            now - 40,
            now + 7 * 86_400,
        );
        trialing["trial_end"] = json!(now + 7 * 86_400);
        mock.set("GET", "/v1/subscriptions/sub_lifecycle", trialing);
        service
            .reconcile_subscription_by_id(
                BillingProviderId::Stripe,
                BillingEnvironment::Sandbox,
                "sub_lifecycle",
            )
            .await
            .expect("trialing reconcile");
        assert_eq!(
            subscription_state(account, BillingProviderId::Stripe, "sub_lifecycle")
                .await
                .expect("subscription row")
                .status,
            "trialing"
        );
        assert!(
            checker
                .has_entitlement(account, "pro_analytics")
                .await
                .expect("checker")
        );

        // 2. active
        mock.set(
            "GET",
            "/v1/subscriptions/sub_lifecycle",
            stripe_subscription_payload(
                "sub_lifecycle",
                "cus_lifecycle",
                account,
                "lifecycle_plan",
                "active",
                now - 30,
                period_end,
            ),
        );
        service
            .reconcile_subscription_by_id(
                BillingProviderId::Stripe,
                BillingEnvironment::Sandbox,
                "sub_lifecycle",
            )
            .await
            .expect("active reconcile");
        assert_eq!(
            subscription_state(account, BillingProviderId::Stripe, "sub_lifecycle")
                .await
                .expect("subscription row")
                .status,
            "active"
        );
        assert!(
            checker
                .has_entitlement(account, "pro_analytics")
                .await
                .expect("checker")
        );

        // 3. cancel_at_period_end still active until period end
        let mut cancel_scheduled = stripe_subscription_payload(
            "sub_lifecycle",
            "cus_lifecycle",
            account,
            "lifecycle_plan",
            "active",
            now - 20,
            period_end,
        );
        cancel_scheduled["cancel_at_period_end"] = json!(true);
        mock.set("GET", "/v1/subscriptions/sub_lifecycle", cancel_scheduled);
        service
            .reconcile_subscription_by_id(
                BillingProviderId::Stripe,
                BillingEnvironment::Sandbox,
                "sub_lifecycle",
            )
            .await
            .expect("cancel_at_period_end reconcile");
        let scheduled = subscription_state(account, BillingProviderId::Stripe, "sub_lifecycle")
            .await
            .expect("subscription row");
        assert_eq!(scheduled.status, "active");
        assert!(scheduled.cancel_at_period_end);
        assert!(
            checker
                .has_entitlement(account, "pro_analytics")
                .await
                .expect("checker")
        );

        // 4. canceled revokes entitlements
        let mut canceled = stripe_subscription_payload(
            "sub_lifecycle",
            "cus_lifecycle",
            account,
            "lifecycle_plan",
            "canceled",
            now - 10,
            period_end,
        );
        canceled["cancel_at_period_end"] = json!(true);
        canceled["canceled_at"] = json!(now - 10);
        mock.set("GET", "/v1/subscriptions/sub_lifecycle", canceled);
        service
            .reconcile_subscription_by_id(
                BillingProviderId::Stripe,
                BillingEnvironment::Sandbox,
                "sub_lifecycle",
            )
            .await
            .expect("canceled reconcile");
        let final_state = subscription_state(account, BillingProviderId::Stripe, "sub_lifecycle")
            .await
            .expect("subscription row");
        assert_eq!(final_state.status, "canceled");
        assert!(
            !checker
                .has_entitlement(account, "pro_analytics")
                .await
                .expect("checker")
        );
        assert_eq!(count_active_entitlements_for_account(account).await, 0);
        assert_eq!(count_entitlements_for_account(account).await, 1);
    })
    .await;

    mock.stop().await;
}

#[tokio::test]
async fn scenario_08_one_time_checkout_reconcile_refund_revokes() {
    let _guard = PG_LOCK.lock().await;
    let app = test_app();
    ensure_ready(&app).await;
    let mock = MockApi::start(0).await;
    let service = build_service(
        &app,
        &mock,
        STRIPE_WEBHOOK_SECRET,
        ABACATE_WEBHOOK_SECRET,
        ABACATE_WEBHOOK_PUBLIC_KEY,
    )
    .await;
    let account = AccountId::new();
    let checker = PostgresEntitlementChecker::new();

    app.scope(async || {
        service
            .upsert_plan(plan_input("onetime_lifecycle_plan", &["export_pdf"], false))
            .await
            .expect("upsert one-time plan");
        service
            .upsert_customer(customer_input(
                account,
                BillingProviderId::Stripe,
                BillingEnvironment::Sandbox,
                "cus_onetime_life",
                basic_payer("onetime@example.test"),
            ))
            .await
            .expect("upsert stripe customer");

        create_pending_one_time_checkout(
            &service,
            &mock,
            account,
            "onetime_lifecycle_plan",
            BillingProviderId::Stripe,
            "cs_onetime_life",
            1990,
        )
        .await;
        let pending = payment_state(account, BillingProviderId::Stripe, "cs_onetime_life")
            .await
            .expect("pending payment row");
        assert_eq!(pending.kind, "one_time");
        assert_eq!(pending.status, "pending");
        assert_eq!(count_entitlements_for_account(account).await, 0);

        let now = now_sec();
        let mut paid_session = stripe_checkout_paid_payload(
            "cs_onetime_life",
            "cus_onetime_life",
            account,
            1990,
            0,
            now,
        );
        paid_session["payment_intent"] = json!("pi_onetime_life");
        mock.set("GET", "/v1/checkout/sessions/cs_onetime_life", paid_session);
        let body = stripe_event(
            "evt_onetime_paid",
            "checkout.session.completed",
            false,
            now,
            json!({"id": "cs_onetime_life", "status": "complete"}),
        );
        service
            .ingest_and_reconcile_webhook(
                BillingProviderId::Stripe,
                BillingEnvironment::Sandbox,
                &stripe_headers(STRIPE_WEBHOOK_SECRET, now, &body),
                &body,
            )
            .await
            .expect("one-time paid webhook reconcile");
        let paid = payment_state(account, BillingProviderId::Stripe, "cs_onetime_life")
            .await
            .expect("paid payment row");
        assert_eq!(paid.status, "succeeded");
        assert_eq!(paid.refunded_minor, 0);
        assert!(
            checker
                .has_entitlement(account, "export_pdf")
                .await
                .expect("checker")
        );
        assert_eq!(count_active_entitlements_for_account(account).await, 1);

        // Full refund revokes the one-time entitlement.
        mock.set(
            "POST",
            "/v1/refunds",
            json!({
                "id": "re_onetime_life",
                "status": "succeeded",
                "amount": 1990,
                "currency": "BRL",
                "payment_intent": "pi_onetime_life",
                "created": now
            }),
        );
        let refund = service
            .refund_payment(
                BillingProviderId::Stripe,
                BillingEnvironment::Sandbox,
                RefundRequest {
                    account_id: account,
                    provider_payment_id: "cs_onetime_life".to_owned(),
                    amount: None,
                    reason: Some("customer request".to_owned()),
                    idempotency_key: Some("refund-onetime-life".to_owned()),
                },
            )
            .await
            .expect("full refund");
        assert_eq!(refund.provider_refund_id, "re_onetime_life");
        assert_eq!(refund.status, PaymentStatus::Refunded);
        let recorded = mock.recorded_requests();
        let refund_requests = recorded
            .iter()
            .filter(|request| request.method == "POST" && request.path == "/v1/refunds")
            .collect::<Vec<_>>();
        assert_eq!(refund_requests.len(), 1, "one Stripe refund request");
        assert!(
            refund_requests[0]
                .body
                .contains("payment_intent=pi_onetime_life"),
            "refund body must carry resolved payment_intent: {}",
            refund_requests[0].body
        );
        assert!(
            !refund_requests[0].body.contains("cs_onetime_life"),
            "refund body must never carry a cs_ id: {}",
            refund_requests[0].body
        );
        assert_eq!(
            refund_requests[0]
                .headers
                .get("authorization")
                .map(String::as_str),
            Some("Bearer sk_test_kit_billing_integration")
        );
        assert_eq!(
            refund_requests[0]
                .headers
                .get("content-type")
                .map(String::as_str),
            Some("application/x-www-form-urlencoded")
        );
        let refunded = payment_state(account, BillingProviderId::Stripe, "cs_onetime_life")
            .await
            .expect("refunded payment row");
        assert_eq!(refunded.status, "refunded");
        assert_eq!(refunded.refunded_minor, 1990);
        assert_eq!(
            count_entitlements_for_account(account).await,
            1,
            "grant and revoke must reuse the single entitlement row"
        );
        assert_eq!(count_active_entitlements_for_account(account).await, 0);
        assert!(
            !checker
                .has_entitlement(account, "export_pdf")
                .await
                .expect("checker")
        );
    })
    .await;

    mock.stop().await;
}

#[tokio::test]
async fn scenario_08_abacate_capability_gates() {
    let _guard = PG_LOCK.lock().await;
    let app = test_app();
    ensure_ready(&app).await;
    let mock = MockApi::start(0).await;
    let service = build_service(
        &app,
        &mock,
        STRIPE_WEBHOOK_SECRET,
        ABACATE_WEBHOOK_SECRET,
        ABACATE_WEBHOOK_PUBLIC_KEY,
    )
    .await;
    let account = AccountId::new();
    let checker = PostgresEntitlementChecker::new();

    app.scope(async || {
        service
            .upsert_plan(plan_input("ab_gate_plan", &["export_pdf"], false))
            .await
            .expect("upsert abacate gate plan");
        service
            .upsert_customer(customer_input(
                account,
                BillingProviderId::AbacatePay,
                BillingEnvironment::Sandbox,
                "cus_ab_gates",
                pix_payer("ab-gates@example.test"),
            ))
            .await
            .expect("upsert abacate customer");

        create_pending_one_time_checkout(
            &service,
            &mock,
            account,
            "ab_gate_plan",
            BillingProviderId::AbacatePay,
            "chk_ab_gates",
            1000,
        )
        .await;
        let now = now_sec();
        mock.set(
            "GET",
            "/v2/checkouts/get?id=chk_ab_gates",
            abacate_envelope(abacate_payment_payload(
                "chk_ab_gates",
                "PAID",
                "cus_ab_gates",
                account,
                1000,
                0,
                now - 10,
            )),
        );
        service
            .reconcile_payment_by_id(
                BillingProviderId::AbacatePay,
                BillingEnvironment::Sandbox,
                "chk_ab_gates",
            )
            .await
            .expect("paid one-time reconcile");
        assert_eq!(count_active_entitlements_for_account(account).await, 1);

        // Partial refund rejected via capability flag.
        let partial = service
            .refund_payment(
                BillingProviderId::AbacatePay,
                BillingEnvironment::Sandbox,
                RefundRequest {
                    account_id: account,
                    provider_payment_id: "chk_ab_gates".to_owned(),
                    amount: Some(Money::new(500, CurrencyCode::BRL)),
                    reason: None,
                    idempotency_key: None,
                },
            )
            .await;
        assert_eq!(provider_capability_error(partial), "partial_refunds");

        // cancel at period end rejected via capability flag.
        let cancel = service
            .cancel_subscription(
                BillingProviderId::AbacatePay,
                BillingEnvironment::Sandbox,
                CancelSubscriptionRequest {
                    account_id: account,
                    provider_subscription_id: "ab_sub_gate".to_owned(),
                    at_period_end: true,
                },
            )
            .await;
        assert_eq!(provider_capability_error(cancel), "cancel_at_period_end");

        // Customer portal rejected via capability flag.
        let portal = service
            .create_portal_session(
                BillingProviderId::AbacatePay,
                BillingEnvironment::Sandbox,
                PortalRequest {
                    account_id: account,
                    provider_customer_id: "cus_ab_gates".to_owned(),
                    return_url: "https://example.test/billing".to_owned(),
                },
            )
            .await;
        assert_eq!(provider_capability_error(portal), "create_portal_session");

        // Subscription-charge refund rejected via capability flag.
        insert_ledger_payment_fixture(
            account,
            BillingProviderId::AbacatePay,
            "cus_ab_gates",
            "chk_ab_cycle",
            "subscription_cycle",
            1000,
        )
        .await;
        let cycle_refund = service
            .refund_payment(
                BillingProviderId::AbacatePay,
                BillingEnvironment::Sandbox,
                RefundRequest {
                    account_id: account,
                    provider_payment_id: "chk_ab_cycle".to_owned(),
                    amount: None,
                    reason: None,
                    idempotency_key: None,
                },
            )
            .await;
        assert_eq!(
            provider_capability_error(cycle_refund),
            "refunds_subscription_charges"
        );

        // Full refund of the one-time payment is allowed and revokes the entitlement.
        mock.set(
            "POST",
            "/v2/checkouts/refund",
            abacate_envelope(json!({
                "id": "refund_ab_gates",
                "status": "REFUNDED",
                "amount": 1000,
                "currency": "BRL",
                "createdAt": rfc3339(now)
            })),
        );
        let full = service
            .refund_payment(
                BillingProviderId::AbacatePay,
                BillingEnvironment::Sandbox,
                RefundRequest {
                    account_id: account,
                    provider_payment_id: "chk_ab_gates".to_owned(),
                    amount: None,
                    reason: None,
                    idempotency_key: None,
                },
            )
            .await
            .expect("full abacate refund");
        assert_eq!(full.provider_refund_id, "refund_ab_gates");
        assert_eq!(full.status, PaymentStatus::Refunded);
        let refunded = payment_state(account, BillingProviderId::AbacatePay, "chk_ab_gates")
            .await
            .expect("refunded payment row");
        assert_eq!(refunded.status, "refunded");
        assert_eq!(refunded.refunded_minor, 1000);
        assert!(
            !checker
                .has_entitlement(account, "export_pdf")
                .await
                .expect("checker")
        );
        assert_eq!(count_active_entitlements_for_account(account).await, 0);
    })
    .await;

    mock.stop().await;
}

// ---------------------------------------------------------------------------
// Scenario 9: cross-tenant isolation under real PG17 app_user NOBYPASSRLS
// ---------------------------------------------------------------------------

#[tokio::test]
async fn scenario_09_cross_tenant_isolation_and_spoofed_webhook_fail_closed() {
    let _guard = PG_LOCK.lock().await;
    let app = test_app();
    ensure_ready(&app).await;
    let mock = MockApi::start(0).await;
    let service = build_service(
        &app,
        &mock,
        STRIPE_WEBHOOK_SECRET,
        ABACATE_WEBHOOK_SECRET,
        ABACATE_WEBHOOK_PUBLIC_KEY,
    )
    .await;
    let account_a = AccountId::new();
    let account_b = AccountId::new();
    let checker = PostgresEntitlementChecker::new();

    app.scope(async || {
        service
            .upsert_plan(plan_input("iso_a_plan", &["pro_analytics"], false))
            .await
            .expect("upsert A plan");
        service
            .upsert_plan(plan_input("iso_b_plan", &["export_pdf"], false))
            .await
            .expect("upsert B plan");
        service
            .upsert_customer(customer_input(
                account_a,
                BillingProviderId::Stripe,
                BillingEnvironment::Sandbox,
                "cus_iso_a",
                basic_payer("iso-a@example.test"),
            ))
            .await
            .expect("upsert A customer");
        service
            .upsert_customer(customer_input(
                account_b,
                BillingProviderId::Stripe,
                BillingEnvironment::Sandbox,
                "cus_iso_b",
                basic_payer("iso-b@example.test"),
            ))
            .await
            .expect("upsert B customer");

        let now = now_sec();
        mock.set(
            "GET",
            "/v1/subscriptions/sub_iso_a",
            stripe_subscription_payload(
                "sub_iso_a",
                "cus_iso_a",
                account_a,
                "iso_a_plan",
                "active",
                now - 60,
                now + 30 * 86_400,
            ),
        );
        service
            .reconcile_subscription_by_id(
                BillingProviderId::Stripe,
                BillingEnvironment::Sandbox,
                "sub_iso_a",
            )
            .await
            .expect("reconcile A subscription");

        mock.set(
            "GET",
            "/v1/subscriptions/sub_iso_b",
            stripe_subscription_payload(
                "sub_iso_b",
                "cus_iso_b",
                account_b,
                "iso_b_plan",
                "active",
                now - 50,
                now + 30 * 86_400,
            ),
        );
        service
            .reconcile_subscription_by_id(
                BillingProviderId::Stripe,
                BillingEnvironment::Sandbox,
                "sub_iso_b",
            )
            .await
            .expect("reconcile B subscription");

        create_pending_one_time_checkout(
            &service,
            &mock,
            account_b,
            "iso_b_plan",
            BillingProviderId::Stripe,
            "cs_iso_b",
            1990,
        )
        .await;
        mock.set(
            "GET",
            "/v1/checkout/sessions/cs_iso_b",
            stripe_checkout_paid_payload("cs_iso_b", "cus_iso_b", account_b, 1990, 0, now - 40),
        );
        service
            .reconcile_payment_by_id(
                BillingProviderId::Stripe,
                BillingEnvironment::Sandbox,
                "cs_iso_b",
            )
            .await
            .expect("reconcile B payment");

        // Direct unscoped SELECTs as app_user (NOBYPASSRLS) must return zero rows
        // on all four RLS tenant tables outside with_tenant_tx.
        let app_conn = db::connection("app").expect("app connection");
        let current_user = app_conn
            .query("SELECT current_user")
            .scalar::<String>()
            .await
            .expect("current_user")
            .unwrap_or_default();
        assert_eq!(current_user, "app_user");
        for query in [
            "SELECT count(*) FROM billing_customers",
            "SELECT count(*) FROM billing_subscriptions",
            "SELECT count(*) FROM billing_payments",
            "SELECT count(*) FROM account_entitlements",
        ] {
            let count = app_conn
                .query(query)
                .scalar::<i64>()
                .await
                .expect("unscoped rls count")
                .unwrap_or(-1);
            assert_eq!(
                count, 0,
                "direct unscoped `{query}` as app_user must fail closed with 0 rows"
            );
        }

        let before_a_subs = subscription_snapshot(account_a).await;
        let before_b_subs = subscription_snapshot(account_b).await;
        let before_a_pays = payment_snapshot(account_a).await;
        let before_b_pays = payment_snapshot(account_b).await;
        let before_paths = mock.request_paths().len();

        // Account A cannot cancel B's subscription.
        let cancel = service
            .cancel_subscription(
                BillingProviderId::Stripe,
                BillingEnvironment::Sandbox,
                CancelSubscriptionRequest {
                    account_id: account_a,
                    provider_subscription_id: "sub_iso_b".to_owned(),
                    at_period_end: false,
                },
            )
            .await;
        assert_not_found(cancel);

        // Account A cannot refund B's payment.
        let refund = service
            .refund_payment(
                BillingProviderId::Stripe,
                BillingEnvironment::Sandbox,
                RefundRequest {
                    account_id: account_a,
                    provider_payment_id: "cs_iso_b".to_owned(),
                    amount: None,
                    reason: None,
                    idempotency_key: None,
                },
            )
            .await;
        assert_not_found(refund);

        // Account A cannot open a portal session for B's customer.
        let portal = service
            .create_portal_session(
                BillingProviderId::Stripe,
                BillingEnvironment::Sandbox,
                PortalRequest {
                    account_id: account_a,
                    provider_customer_id: "cus_iso_b".to_owned(),
                    return_url: "https://example.test/billing".to_owned(),
                },
            )
            .await;
        assert_not_found(portal);

        assert_eq!(
            mock.request_paths().len(),
            before_paths,
            "cross-tenant attempts must fail before any outbound provider call"
        );

        // Account A cannot read B's entities.
        let overview_a = service.get_overview(account_a).await.expect("A overview");
        let overview_a_json = serde_json::to_string(&overview_a).expect("serialize A overview");
        for needle in ["sub_iso_b", "cs_iso_b", "cus_iso_b"] {
            assert!(
                !overview_a_json.contains(needle),
                "A overview leaked B entity {needle}: {overview_a_json}"
            );
        }
        assert!(
            overview_a
                .entitlements
                .iter()
                .all(|entitlement| entitlement.feature_key == "pro_analytics"),
            "A overview must only expose A's entitlements"
        );
        assert_eq!(
            checker
                .active_entitlements(account_a)
                .await
                .expect("A entitlements"),
            vec!["pro_analytics".to_owned()]
        );
        assert!(
            !checker
                .has_entitlement(account_a, "export_pdf")
                .await
                .expect("A entitlement check")
        );
        assert_eq!(
            checker
                .active_entitlements(account_b)
                .await
                .expect("B entitlements"),
            vec!["export_pdf".to_owned()]
        );
        assert_eq!(payment_snapshot(account_a).await, before_a_pays);
        assert_eq!(payment_snapshot(account_b).await, before_b_pays);
        assert_eq!(subscription_snapshot(account_a).await, before_a_subs);
        assert_eq!(subscription_snapshot(account_b).await, before_b_subs);

        // Cross-tenant webhook metadata spoofing: canonical object carries A's
        // persisted customer id but claims B's account_id in metadata.
        mock.set(
            "GET",
            "/v1/subscriptions/sub_spoof",
            stripe_subscription_payload(
                "sub_spoof",
                "cus_iso_a",
                account_b,
                "iso_b_plan",
                "active",
                now - 5,
                now + 30 * 86_400,
            ),
        );
        let spoof_body = stripe_event(
            "evt_iso_spoof",
            "customer.subscription.updated",
            false,
            now,
            json!({"id": "sub_spoof", "status": "active"}),
        );
        let spoof_result = service
            .ingest_and_reconcile_webhook(
                BillingProviderId::Stripe,
                BillingEnvironment::Sandbox,
                &stripe_headers(STRIPE_WEBHOOK_SECRET, now, &spoof_body),
                &spoof_body,
            )
            .await;
        match spoof_result {
            Err(BillingServiceError::CrossTenantMismatch {
                resolved,
                canonical,
            }) => {
                assert_eq!(resolved, account_a);
                assert_eq!(canonical, account_b);
            }
            other => panic!("expected CrossTenantMismatch, got {other:?}"),
        }

        let admin = db::connection("admin").expect("admin connection");
        let event_id = "evt_iso_spoof".to_owned();
        #[derive(Debug, db::FromRow)]
        struct WebhookStatusRow {
            status: String,
            error: Option<String>,
        }
        let webhook_row = db::query!(
            admin,
            "SELECT status, error FROM billing_webhook_events
            WHERE provider_event_id = {event_id}"
        )
        .select_one_as::<WebhookStatusRow>()
        .await
        .expect("webhook status query")
        .expect("spoofed webhook row must exist");
        assert_eq!(webhook_row.status, "failed");
        assert!(
            webhook_row
                .error
                .as_deref()
                .is_some_and(|message| message.contains("cross-tenant")),
            "failed webhook must record the cross-tenant error: {:?}",
            webhook_row.error
        );
        let spoof_sub = "sub_spoof".to_owned();
        let spoof_rows = db::query!(
            admin,
            "SELECT count(*) FROM billing_subscriptions
            WHERE provider_subscription_id = {spoof_sub}"
        )
        .scalar::<i64>()
        .await
        .expect("spoof subscription count")
        .unwrap_or(-1);
        assert_eq!(spoof_rows, 0, "spoofed subscription must not be persisted");

        // Neither account's rows nor entitlements were mutated.
        assert_eq!(payment_snapshot(account_a).await, before_a_pays);
        assert_eq!(payment_snapshot(account_b).await, before_b_pays);
        assert_eq!(subscription_snapshot(account_a).await, before_a_subs);
        assert_eq!(subscription_snapshot(account_b).await, before_b_subs);
        assert_eq!(
            checker
                .active_entitlements(account_a)
                .await
                .expect("A entitlements after spoof"),
            vec!["pro_analytics".to_owned()]
        );
        assert_eq!(
            checker
                .active_entitlements(account_b)
                .await
                .expect("B entitlements after spoof"),
            vec!["export_pdf".to_owned()]
        );
    })
    .await;

    mock.stop().await;
}

// ---------------------------------------------------------------------------
// Scenario 10: PII encryption at rest and PrivacyHook
// ---------------------------------------------------------------------------

#[tokio::test]
async fn scenario_10_pii_encryption_at_rest_and_privacy_hook() {
    let _guard = PG_LOCK.lock().await;
    let app = test_app();
    ensure_ready(&app).await;
    let mock = MockApi::start(0).await;
    let service = build_service(
        &app,
        &mock,
        STRIPE_WEBHOOK_SECRET,
        ABACATE_WEBHOOK_SECRET,
        ABACATE_WEBHOOK_PUBLIC_KEY,
    )
    .await;
    let account_anonymize = AccountId::new();
    let account_delete = AccountId::new();

    app.scope(async || {
        service
            .upsert_plan(plan_input(
                "pii_plan",
                &["pro_analytics", "export_pdf"],
                false,
            ))
            .await
            .expect("upsert PII plan");

        let (pay_before_a, sub_before_a) =
            seed_pii_account(&service, &mock, account_anonymize, "anon").await;
        assert_pii_redacted_at_rest(account_anonymize, "anon").await;
        assert_privacy_export_redacted(account_anonymize).await;

        let hook = BillingPrivacyHook::new();
        let subject = PrivacySubject {
            user_id: UserId::new(),
            account_id: Some(account_anonymize),
        };
        let report = hook.anonymize(&subject).await.expect("anonymize subject");
        assert_eq!(report.module_id, "billing");
        assert_eq!(
            report.records_affected, 3,
            "2 customer rows + 1 webhook payload row must be scrubbed"
        );
        assert!(
            report
                .retained_reason
                .as_deref()
                .is_some_and(|reason| reason.contains("fiscal")),
            "anonymize must explain retained ledger rows: {:?}",
            report.retained_reason
        );
        assert_anonymized_and_ledger_preserved(
            account_anonymize,
            "anon",
            &pay_before_a,
            &sub_before_a,
        )
        .await;

        let (pay_before_d, sub_before_d) =
            seed_pii_account(&service, &mock, account_delete, "del").await;
        assert_pii_redacted_at_rest(account_delete, "del").await;
        assert_privacy_export_redacted(account_delete).await;

        let delete_subject = PrivacySubject {
            user_id: UserId::new(),
            account_id: Some(account_delete),
        };
        let delete_report = hook.delete(&delete_subject).await.expect("delete subject");
        assert_eq!(delete_report.module_id, "billing");
        assert_eq!(delete_report.records_affected, 3);
        assert!(
            delete_report
                .retained_reason
                .as_deref()
                .is_some_and(|reason| reason.contains("fiscal"))
        );
        assert_anonymized_and_ledger_preserved(account_delete, "del", &pay_before_d, &sub_before_d)
            .await;
    })
    .await;

    mock.stop().await;
}

// ---------------------------------------------------------------------------
// Scenario 11: export_billing_types and DTO contracts
// ---------------------------------------------------------------------------

#[tokio::test]
async fn scenario_11_export_types_deterministic_and_overview_dto_contract() {
    let _guard = PG_LOCK.lock().await;
    let first_dir = TempDir::new().expect("first temp dir");
    let second_dir = TempDir::new().expect("second temp dir");
    let first_written = export_billing_types(first_dir.path()).expect("first export");
    let second_written = export_billing_types(second_dir.path()).expect("second export");
    assert_eq!(first_written, second_written);
    assert_eq!(first_written.len(), BILLING_TYPE_FILES.len() + 1);

    let required = [
        "BillingOverviewPageProps.ts",
        "PlanDto.ts",
        "SubscriptionDto.ts",
        "PaymentDto.ts",
        "EntitlementDto.ts",
        "ProviderCapabilityDto.ts",
        "PayerMetadataFormDto.ts",
        "billing.ts",
    ];
    for file in required {
        assert!(
            first_written.contains(&file.to_owned()),
            "missing exported file {file}"
        );
        assert!(
            first_dir.path().join(file).is_file(),
            "{file} must exist on disk"
        );
    }

    let mut first_files = BTreeMap::new();
    for entry in fs::read_dir(first_dir.path()).expect("read first dir") {
        let entry = entry.expect("first dir entry");
        let name = entry.file_name().to_string_lossy().into_owned();
        let bytes = fs::read(entry.path()).expect("read first file");
        let text = String::from_utf8(bytes.clone()).expect("utf8 ts file");
        assert!(
            !text.contains("bigint"),
            "`bigint` found in {name}:\n{text}"
        );
        first_files.insert(name, bytes);
    }
    let mut second_files = BTreeMap::new();
    for entry in fs::read_dir(second_dir.path()).expect("read second dir") {
        let entry = entry.expect("second dir entry");
        let name = entry.file_name().to_string_lossy().into_owned();
        let bytes = fs::read(entry.path()).expect("read second file");
        second_files.insert(name, bytes);
    }
    assert_eq!(
        first_files, second_files,
        "two exports must be byte-for-byte deterministic"
    );
    assert!(
        !first_files.contains_key("index.ts"),
        "billing export must use billing.ts, never index.ts"
    );
    let barrel = String::from_utf8(first_files["billing.ts"].clone()).expect("barrel utf8");
    assert!(!barrel.contains(".ts'"));
    assert_eq!(
        barrel.matches("export type {").count(),
        BILLING_TYPE_FILES.len()
    );

    let app = test_app();
    ensure_ready(&app).await;
    let mock = MockApi::start(0).await;
    let service = build_service(
        &app,
        &mock,
        STRIPE_WEBHOOK_SECRET,
        ABACATE_WEBHOOK_SECRET,
        ABACATE_WEBHOOK_PUBLIC_KEY,
    )
    .await;
    let account = AccountId::new();

    app.scope(async || {
        service
            .upsert_plan(plan_input("overview_plan", &["pro_analytics"], false))
            .await
            .expect("upsert overview plan");
        service
            .upsert_customer(customer_input(
                account,
                BillingProviderId::Stripe,
                BillingEnvironment::Sandbox,
                "cus_overview",
                basic_payer("overview@example.test"),
            ))
            .await
            .expect("upsert overview customer");
        let now = now_sec();
        mock.set(
            "GET",
            "/v1/subscriptions/sub_overview",
            stripe_subscription_payload(
                "sub_overview",
                "cus_overview",
                account,
                "overview_plan",
                "active",
                now - 30,
                now + 30 * 86_400,
            ),
        );
        service
            .reconcile_subscription_by_id(
                BillingProviderId::Stripe,
                BillingEnvironment::Sandbox,
                "sub_overview",
            )
            .await
            .expect("reconcile overview subscription");
        create_pending_one_time_checkout(
            &service,
            &mock,
            account,
            "overview_plan",
            BillingProviderId::Stripe,
            "cs_overview",
            1990,
        )
        .await;
        mock.set(
            "GET",
            "/v1/checkout/sessions/cs_overview",
            stripe_checkout_paid_payload("cs_overview", "cus_overview", account, 1990, 0, now - 20),
        );
        service
            .reconcile_payment_by_id(
                BillingProviderId::Stripe,
                BillingEnvironment::Sandbox,
                "cs_overview",
            )
            .await
            .expect("reconcile overview payment");

        let overview: BillingOverviewPageProps =
            service.get_overview(account).await.expect("overview props");
        assert_eq!(overview.merchant_country, CountryCode::BR);
        assert_eq!(overview.default_environment, BillingEnvironment::Sandbox);
        assert!(
            overview
                .plans
                .iter()
                .any(|plan| plan.plan_key == "overview_plan"
                    && plan.features == vec!["pro_analytics"])
        );
        assert!(
            overview
                .subscriptions
                .iter()
                .any(|sub| sub.provider_subscription_id == "sub_overview")
        );
        assert!(
            overview
                .payments
                .iter()
                .any(|payment| payment.provider_payment_id == "cs_overview")
        );
        assert!(!overview.entitlements.is_empty());
        assert!(
            overview
                .providers
                .iter()
                .any(|provider| provider.provider == BillingProviderId::Stripe)
        );
        assert!(
            overview
                .providers
                .iter()
                .any(|provider| provider.provider == BillingProviderId::AbacatePay)
        );

        let value = serde_json::to_value(&overview).expect("serialize overview props");
        let object = value.as_object().expect("overview json object");
        for key in [
            "plans",
            "subscriptions",
            "payments",
            "entitlements",
            "providers",
            "merchantCountry",
            "defaultEnvironment",
        ] {
            assert!(object.contains_key(key), "missing camelCase key {key}");
        }
        assert!(!object.contains_key("merchant_country"));
        assert!(!object.contains_key("default_environment"));
        let plan_row = value["plans"]
            .as_array()
            .expect("plans array")
            .iter()
            .find(|plan| plan["planKey"] == "overview_plan")
            .expect("overview plan in JSON");
        assert!(plan_row.get("isFree").is_some());
        assert!(plan_row.get("plan_key").is_none());
        let sub_row = value["subscriptions"]
            .as_array()
            .expect("subscriptions array")
            .iter()
            .find(|sub| sub["providerSubscriptionId"] == "sub_overview")
            .expect("overview subscription in JSON");
        assert!(sub_row.get("paymentMethodKind").is_some());
        assert!(sub_row.get("provider_subscription_id").is_none());
        let payment_row = value["payments"]
            .as_array()
            .expect("payments array")
            .iter()
            .find(|payment| payment["providerPaymentId"] == "cs_overview")
            .expect("overview payment in JSON");
        assert!(payment_row.get("refundedAmount").is_some());
        let provider_row = &value["providers"].as_array().expect("providers array")[0];
        assert!(provider_row.get("pixTaxIdPolicy").is_some());
        assert_eq!(value["merchantCountry"], json!("BR"));
        assert_eq!(value["defaultEnvironment"], json!("sandbox"));
    })
    .await;

    mock.stop().await;
}

// ---------------------------------------------------------------------------
// Additional regression coverage for cross-family review fixes
// ---------------------------------------------------------------------------

#[tokio::test]
async fn scenario_12_checkout_catalog_validation_rejects_mismatches() {
    let _guard = PG_LOCK.lock().await;
    let app = test_app();
    ensure_ready(&app).await;
    let mock = MockApi::start(0).await;
    let service = build_service(
        &app,
        &mock,
        STRIPE_WEBHOOK_SECRET,
        ABACATE_WEBHOOK_SECRET,
        ABACATE_WEBHOOK_PUBLIC_KEY,
    )
    .await;
    let account = AccountId::new();

    app.scope(async || {
        service
            .upsert_plan(plan_input("cat_plan_a", &["pro_analytics"], false))
            .await
            .expect("upsert plan a");
        service
            .upsert_plan(plan_input("cat_plan_b", &["export_pdf"], false))
            .await
            .expect("upsert plan b");
        service
            .upsert_plan(plan_input("cat_zero_plan", &["export_pdf"], false))
            .await
            .expect("upsert zero plan");
        seed_catalog_price(
            &service,
            "cat_plan_a",
            BillingProviderId::Stripe,
            BillingInterval::Monthly,
            4990,
        )
        .await;
        seed_catalog_price(
            &service,
            "cat_zero_plan",
            BillingProviderId::Stripe,
            BillingInterval::OneTime,
            0,
        )
        .await;
        let plans = service.list_active_plans().await.expect("list plans");
        let plan_b_id = Uuid::parse_str(
            &plans
                .iter()
                .find(|plan| plan.plan_key == "cat_plan_b")
                .expect("plan b")
                .id,
        )
        .expect("plan b uuid");
        service
            .upsert_plan_price(UpsertPlanPriceInput {
                billing_plan_id: plan_b_id,
                provider: BillingProviderId::Stripe,
                environment: BillingEnvironment::Sandbox,
                provider_product_id: "prod_cat_plan_b".to_owned(),
                provider_price_id: "price_explicit_b".to_owned(),
                interval: BillingInterval::Monthly,
                amount: Money::new(9990, CurrencyCode::BRL),
                pricing_mode: PricingMode::Fixed,
                min_amount_minor: 0,
                max_amount_minor: None,
                preset_amounts_minor: Vec::new(),
                active: true,
                metadata: json!({}),
            })
            .await
            .expect("upsert explicit plan b price");

        mock.set(
            "POST",
            "/v1/checkout/sessions",
            json!({
                "id": "cs_catalog_ok",
                "url": "https://stripe.test/cs_catalog_ok",
                "amount_total": 4990,
                "currency": "BRL",
                "status": "open",
                "expires_at": now_sec() + 3600,
            }),
        );

        let mut wrong_currency = checkout_request(
            account,
            "cat_plan_a",
            BillingInterval::Monthly,
            4990,
            PaymentMethodKind::Card,
            None,
        );
        wrong_currency.amount = Money::new(4990, CurrencyCode::USD);

        let mut explicit_price_mismatch = checkout_request(
            account,
            "cat_plan_a",
            BillingInterval::Monthly,
            9990,
            PaymentMethodKind::Card,
            None,
        );
        explicit_price_mismatch.provider_price_id = "price_explicit_b".to_owned();

        let cases = [
            (
                "missing plan",
                checkout_request(
                    account,
                    "cat_plan_unknown",
                    BillingInterval::Monthly,
                    4990,
                    PaymentMethodKind::Card,
                    None,
                ),
                "no active catalog price",
            ),
            (
                "wrong amount",
                checkout_request(
                    account,
                    "cat_plan_a",
                    BillingInterval::Monthly,
                    4000,
                    PaymentMethodKind::Card,
                    None,
                ),
                "does not match catalog price amount",
            ),
            (
                "wrong interval",
                checkout_request(
                    account,
                    "cat_plan_a",
                    BillingInterval::Weekly,
                    4990,
                    PaymentMethodKind::Card,
                    None,
                ),
                "no active catalog price",
            ),
            (
                "wrong currency",
                wrong_currency,
                "does not match catalog price currency",
            ),
            (
                "zero paid plan",
                checkout_request(
                    account,
                    "cat_zero_plan",
                    BillingInterval::OneTime,
                    0,
                    PaymentMethodKind::Card,
                    None,
                ),
                "must be greater than zero",
            ),
            (
                "provider price plan mismatch",
                explicit_price_mismatch,
                "does not match catalog price plan",
            ),
        ];
        for (label, request, expected) in cases {
            let error = service
                .create_checkout(
                    BillingProviderId::Stripe,
                    BillingEnvironment::Sandbox,
                    request,
                )
                .await
                .expect_err(label);
            match error {
                BillingServiceError::InvalidRequest(message) => {
                    assert!(
                        message.contains(expected),
                        "{label}: expected `{expected}` in `{message}`"
                    );
                }
                other => panic!("{label}: expected InvalidRequest, got {other:?}"),
            }
        }
        assert!(
            mock.request_paths().is_empty(),
            "catalog rejections must happen before any provider HTTP call"
        );

        let session = service
            .create_checkout(
                BillingProviderId::Stripe,
                BillingEnvironment::Sandbox,
                checkout_request(
                    account,
                    "cat_plan_a",
                    BillingInterval::Monthly,
                    4990,
                    PaymentMethodKind::Card,
                    None,
                ),
            )
            .await
            .expect("catalog-valid checkout");
        assert_eq!(session.external_id, "cs_catalog_ok");
        assert_eq!(mock.request_paths().len(), 1);
    })
    .await;

    mock.stop().await;
}

#[tokio::test]
async fn scenario_13_first_time_one_time_checkout_grants_after_webhook() {
    let _guard = PG_LOCK.lock().await;
    let app = test_app();
    ensure_ready(&app).await;
    let mock = MockApi::start(0).await;
    let service = build_service(
        &app,
        &mock,
        STRIPE_WEBHOOK_SECRET,
        ABACATE_WEBHOOK_SECRET,
        ABACATE_WEBHOOK_PUBLIC_KEY,
    )
    .await;
    let account = AccountId::new();
    let checker = PostgresEntitlementChecker::new();

    app.scope(async || {
        service
            .upsert_plan(plan_input("first_time_plan", &["export_pdf"], false))
            .await
            .expect("upsert first-time plan");
        create_pending_one_time_checkout(
            &service,
            &mock,
            account,
            "first_time_plan",
            BillingProviderId::Stripe,
            "cs_first_time",
            1990,
        )
        .await;

        let admin = db::connection("admin").expect("admin connection");
        let account_uuid = account.as_uuid();
        #[derive(Debug, db::FromRow)]
        struct CustomerPlaceholderRow {
            id: Uuid,
            provider_customer_id: String,
            billing_email: String,
        }
        let placeholder = db::query!(
            admin,
            "SELECT id, provider_customer_id, billing_email
            FROM billing_customers
            WHERE account_id = {account_uuid}
              AND provider = 'stripe'
              AND environment = 'sandbox'"
        )
        .select_one_as::<CustomerPlaceholderRow>()
        .await
        .expect("placeholder customer query")
        .expect("placeholder customer row must exist");
        assert!(
            placeholder
                .provider_customer_id
                .starts_with("pending_customer:"),
            "placeholder id: {}",
            placeholder.provider_customer_id
        );
        assert_eq!(placeholder.billing_email, "checkout@example.test");
        assert_eq!(count_entitlements_for_account(account).await, 0);

        #[derive(Debug, db::FromRow)]
        struct PendingPaymentRow {
            plan_key: Option<String>,
            status: String,
            billing_customer_id: Uuid,
        }
        let pending = db::query!(
            admin,
            "SELECT plan_key, status, billing_customer_id
            FROM billing_payments
            WHERE account_id = {account_uuid}
              AND provider = 'stripe'
              AND environment = 'sandbox'
              AND provider_payment_id = 'cs_first_time'"
        )
        .select_one_as::<PendingPaymentRow>()
        .await
        .expect("pending payment query")
        .expect("pending payment row must exist");
        assert_eq!(pending.plan_key.as_deref(), Some("first_time_plan"));
        assert_eq!(pending.status, "pending");
        assert_eq!(pending.billing_customer_id, placeholder.id);

        let now = now_sec();
        let mut paid_session = stripe_checkout_paid_payload(
            "cs_first_time",
            "cus_first_time_real",
            account,
            1990,
            0,
            now,
        );
        paid_session["payment_intent"] = json!("pi_first_time");
        mock.set("GET", "/v1/checkout/sessions/cs_first_time", paid_session);
        let body = stripe_event(
            "evt_first_time_paid",
            "checkout.session.completed",
            false,
            now,
            json!({"id": "cs_first_time", "status": "complete"}),
        );
        service
            .ingest_and_reconcile_webhook(
                BillingProviderId::Stripe,
                BillingEnvironment::Sandbox,
                &stripe_headers(STRIPE_WEBHOOK_SECRET, now, &body),
                &body,
            )
            .await
            .expect("first-time paid webhook reconcile");

        let updated_customer = db::query!(
            admin,
            "SELECT id, provider_customer_id, billing_email
            FROM billing_customers
            WHERE account_id = {account_uuid}
              AND provider = 'stripe'
              AND environment = 'sandbox'"
        )
        .select_one_as::<CustomerPlaceholderRow>()
        .await
        .expect("updated customer query")
        .expect("updated customer row");
        assert_eq!(updated_customer.id, placeholder.id);
        assert_eq!(updated_customer.provider_customer_id, "cus_first_time_real");

        let paid = db::query!(
            admin,
            "SELECT plan_key, status, billing_customer_id
            FROM billing_payments
            WHERE account_id = {account_uuid}
              AND provider = 'stripe'
              AND environment = 'sandbox'
              AND provider_payment_id = 'cs_first_time'"
        )
        .select_one_as::<PendingPaymentRow>()
        .await
        .expect("paid payment query")
        .expect("paid payment row");
        assert_eq!(paid.plan_key.as_deref(), Some("first_time_plan"));
        assert_eq!(paid.status, "succeeded");
        assert_eq!(paid.billing_customer_id, placeholder.id);

        assert!(
            checker
                .has_entitlement(account, "export_pdf")
                .await
                .expect("checker"),
            "first-time one-time payment must grant plan features after webhook"
        );
        assert_eq!(count_active_entitlements_for_account(account).await, 1);
    })
    .await;

    mock.stop().await;
}

#[tokio::test]
async fn scenario_14_refund_reservation_blocks_concurrent_duplicate_and_reconciles() {
    let _guard = PG_LOCK.lock().await;
    let app = test_app();
    ensure_ready(&app).await;
    let mock = MockApi::start(0).await;
    let service = build_service(
        &app,
        &mock,
        STRIPE_WEBHOOK_SECRET,
        ABACATE_WEBHOOK_SECRET,
        ABACATE_WEBHOOK_PUBLIC_KEY,
    )
    .await;
    let account = AccountId::new();
    let checker = PostgresEntitlementChecker::new();

    app.scope(async || {
        service
            .upsert_plan(plan_input("conc_plan", &["export_pdf"], false))
            .await
            .expect("upsert conc plan");
        service
            .upsert_customer(customer_input(
                account,
                BillingProviderId::Stripe,
                BillingEnvironment::Sandbox,
                "cus_conc",
                basic_payer("conc@example.test"),
            ))
            .await
            .expect("upsert conc customer");

        let now = now_sec();
        mock.set(
            "GET",
            "/v1/payment_intents/pi_conc",
            json!({
                "id": "pi_conc",
                "status": "succeeded",
                "amount": 1990,
                "amount_refunded": 0,
                "currency": "BRL",
                "customer": "cus_conc",
                "metadata": { "account_id": account.to_string() },
                "paid_at": now,
                "created": now,
                "updated": now
            }),
        );
        service
            .reconcile_payment_by_id(
                BillingProviderId::Stripe,
                BillingEnvironment::Sandbox,
                "pi_conc",
            )
            .await
            .expect("payment reconcile");
        let admin = db::connection("admin").expect("admin connection");
        let account_uuid = account.as_uuid();
        // Attach the plan_key a pending checkout row would have carried and
        // re-apply the canonical payment so the one-time grant exists.
        db::query!(
            admin,
            "UPDATE billing_payments
            SET plan_key = 'conc_plan', updated_at = now()
            WHERE account_id = {account_uuid}
              AND provider = 'stripe'
              AND environment = 'sandbox'
              AND provider_payment_id = 'pi_conc'"
        )
        .statement()
        .await
        .expect("attach plan_key to conc payment");
        service
            .reconcile_payment_by_id(
                BillingProviderId::Stripe,
                BillingEnvironment::Sandbox,
                "pi_conc",
            )
            .await
            .expect("payment re-reconcile grants entitlement");
        assert!(
            checker
                .has_entitlement(account, "export_pdf")
                .await
                .expect("checker")
        );

        mock.set(
            "POST",
            "/v1/refunds",
            json!({
                "id": "re_conc_1",
                "status": "succeeded",
                "amount": 1000,
                "currency": "BRL",
                "payment_intent": "pi_conc",
                "created": now
            }),
        );
        let first = service.refund_payment(
            BillingProviderId::Stripe,
            BillingEnvironment::Sandbox,
            RefundRequest {
                account_id: account,
                provider_payment_id: "pi_conc".to_owned(),
                amount: Some(Money::new(1000, CurrencyCode::BRL)),
                reason: None,
                idempotency_key: Some("conc-1".to_owned()),
            },
        );
        let second = async {
            service
                .refund_payment(
                    BillingProviderId::Stripe,
                    BillingEnvironment::Sandbox,
                    RefundRequest {
                        account_id: account,
                        provider_payment_id: "pi_conc".to_owned(),
                        amount: Some(Money::new(1000, CurrencyCode::BRL)),
                        reason: None,
                        idempotency_key: Some("conc-2".to_owned()),
                    },
                )
                .await
        };
        let (first_result, second_result) = tokio::join!(first, second);
        let (winner, loser) = match (first_result, second_result) {
            (Ok(refund), Err(loser)) | (Err(loser), Ok(refund)) => (refund, loser),
            (Ok(_), Ok(_)) => panic!("both concurrent refunds succeeded"),
            (Err(a), Err(b)) => panic!("both concurrent refunds failed: {a:?} / {b:?}"),
        };
        assert_eq!(winner.provider_refund_id, "re_conc_1");
        match loser {
            BillingServiceError::RefundExceedsRemaining {
                requested,
                remaining,
            } => {
                assert_eq!(requested, 1000);
                assert_eq!(remaining, 990, "pending reservation must consume capacity");
            }
            other => panic!("expected RefundExceedsRemaining, got {other:?}"),
        }
        let refund_posts = mock
            .recorded_requests()
            .into_iter()
            .filter(|request| request.method == "POST" && request.path == "/v1/refunds")
            .count();
        assert_eq!(
            refund_posts, 1,
            "second concurrent refund must not hit provider"
        );

        #[derive(Debug, db::FromRow)]
        struct ParentPaymentRow {
            status: String,
            refunded_minor: i64,
        }
        let parent = db::query!(
            admin,
            "SELECT status, refunded_minor FROM billing_payments
            WHERE account_id = {account_uuid}
              AND provider = 'stripe'
              AND environment = 'sandbox'
              AND provider_payment_id = 'pi_conc'"
        )
        .select_one_as::<ParentPaymentRow>()
        .await
        .expect("parent payment query")
        .expect("parent payment row");
        assert_eq!(parent.status, "partially_refunded");
        assert_eq!(parent.refunded_minor, 1000);

        #[derive(Debug, db::FromRow)]
        struct RefundChildRow {
            provider_payment_id: String,
            status: String,
            amount_minor: i64,
            correlation_id: Option<String>,
        }
        let children = db::query!(
            admin,
            "SELECT provider_payment_id, status, amount_minor, correlation_id
            FROM billing_payments
            WHERE account_id = {account_uuid}
              AND provider = 'stripe'
              AND environment = 'sandbox'
              AND kind = 'refund'
            ORDER BY created_at ASC"
        )
        .select_as::<RefundChildRow>()
        .await
        .expect("refund children query");
        assert_eq!(children.len(), 1);
        assert_eq!(children[0].provider_payment_id, "re_conc_1");
        assert_eq!(children[0].status, "refunded");
        assert_eq!(children[0].amount_minor, 1000);
        assert!(
            matches!(
                children[0].correlation_id.as_deref(),
                Some("conc-1" | "conc-2")
            ),
            "winner idempotency key expected: {:?}",
            children[0].correlation_id
        );

        // Complete the remaining balance, then the duplicate refund must fail.
        mock.set(
            "POST",
            "/v1/refunds",
            json!({
                "id": "re_conc_2",
                "status": "succeeded",
                "amount": 990,
                "currency": "BRL",
                "payment_intent": "pi_conc",
                "created": now + 1
            }),
        );
        service
            .refund_payment(
                BillingProviderId::Stripe,
                BillingEnvironment::Sandbox,
                RefundRequest {
                    account_id: account,
                    provider_payment_id: "pi_conc".to_owned(),
                    amount: Some(Money::new(990, CurrencyCode::BRL)),
                    reason: None,
                    idempotency_key: Some("conc-3".to_owned()),
                },
            )
            .await
            .expect("remaining refund succeeds");
        let completed = db::query!(
            admin,
            "SELECT status, refunded_minor FROM billing_payments
            WHERE account_id = {account_uuid}
              AND provider = 'stripe'
              AND environment = 'sandbox'
              AND provider_payment_id = 'pi_conc'"
        )
        .select_one_as::<ParentPaymentRow>()
        .await
        .expect("completed payment query")
        .expect("completed payment row");
        assert_eq!(completed.status, "refunded");
        assert_eq!(completed.refunded_minor, 1990);
        assert!(
            !checker
                .has_entitlement(account, "export_pdf")
                .await
                .expect("checker"),
            "full refund must revoke one-time entitlement"
        );

        let posts_before_duplicate = mock
            .recorded_requests()
            .into_iter()
            .filter(|request| request.method == "POST" && request.path == "/v1/refunds")
            .count();
        let duplicate = service
            .refund_payment(
                BillingProviderId::Stripe,
                BillingEnvironment::Sandbox,
                RefundRequest {
                    account_id: account,
                    provider_payment_id: "pi_conc".to_owned(),
                    amount: None,
                    reason: None,
                    idempotency_key: Some("conc-4".to_owned()),
                },
            )
            .await;
        match duplicate {
            Err(BillingServiceError::RefundExceedsRemaining {
                requested,
                remaining,
            }) => {
                assert_eq!(requested, 0);
                assert_eq!(remaining, 0);
            }
            other => panic!("expected RefundExceedsRemaining, got {other:?}"),
        }
        let posts_after_duplicate = mock
            .recorded_requests()
            .into_iter()
            .filter(|request| request.method == "POST" && request.path == "/v1/refunds")
            .count();
        assert_eq!(posts_after_duplicate, posts_before_duplicate);
    })
    .await;

    mock.stop().await;
}

#[tokio::test]
async fn scenario_14b_refund_rejects_disputed_payment() {
    let _guard = PG_LOCK.lock().await;
    let app = test_app();
    ensure_ready(&app).await;
    let mock = MockApi::start(0).await;
    let service = build_service(
        &app,
        &mock,
        STRIPE_WEBHOOK_SECRET,
        ABACATE_WEBHOOK_SECRET,
        ABACATE_WEBHOOK_PUBLIC_KEY,
    )
    .await;
    let account = AccountId::new();

    app.scope(async || {
        service
            .upsert_customer(customer_input(
                account,
                BillingProviderId::Stripe,
                BillingEnvironment::Sandbox,
                "cus_disputed",
                basic_payer("disputed@example.test"),
            ))
            .await
            .expect("upsert disputed customer");

        let now = now_sec();
        mock.set(
            "GET",
            "/v1/payment_intents/pi_disputed",
            json!({
                "id": "pi_disputed",
                "status": "succeeded",
                "amount": 1990,
                "amount_refunded": 0,
                "currency": "BRL",
                "customer": "cus_disputed",
                "metadata": { "account_id": account.to_string() },
                "paid_at": now,
                "created": now,
                "updated": now
            }),
        );
        service
            .reconcile_payment_by_id(
                BillingProviderId::Stripe,
                BillingEnvironment::Sandbox,
                "pi_disputed",
            )
            .await
            .expect("disputed payment seed reconcile");

        let admin = db::connection("admin").expect("admin connection");
        let account_uuid = account.as_uuid();
        db::query!(
            admin,
            "UPDATE billing_payments
            SET status = 'disputed', updated_at = now()
            WHERE account_id = {account_uuid}
              AND provider = 'stripe'
              AND environment = 'sandbox'
              AND provider_payment_id = 'pi_disputed'"
        )
        .statement()
        .await
        .expect("mark payment disputed");

        let requests_before = mock.recorded_requests().len();
        let error = service
            .refund_payment(
                BillingProviderId::Stripe,
                BillingEnvironment::Sandbox,
                RefundRequest {
                    account_id: account,
                    provider_payment_id: "pi_disputed".to_owned(),
                    amount: None,
                    reason: None,
                    idempotency_key: None,
                },
            )
            .await
            .expect_err("disputed payment must not be refunded");
        match error {
            BillingServiceError::InvalidRequest(message) => {
                assert_eq!(message, "cannot refund a disputed payment");
            }
            other => panic!("expected InvalidRequest, got {other:?}"),
        }
        assert_eq!(mock.recorded_requests().len(), requests_before);

        #[derive(Debug, db::FromRow)]
        struct DisputedRow {
            status: String,
            refunded_minor: i64,
        }
        let row = db::query!(
            admin,
            "SELECT status, refunded_minor FROM billing_payments
            WHERE account_id = {account_uuid}
              AND provider = 'stripe'
              AND environment = 'sandbox'
              AND provider_payment_id = 'pi_disputed'"
        )
        .select_one_as::<DisputedRow>()
        .await
        .expect("disputed row query")
        .expect("disputed row");
        assert_eq!(row.status, "disputed");
        assert_eq!(row.refunded_minor, 0);
    })
    .await;

    mock.stop().await;
}

#[tokio::test]
async fn scenario_14c_abacate_full_refund_normalizes_explicit_amount_and_rejects_partial() {
    let _guard = PG_LOCK.lock().await;
    let app = test_app();
    ensure_ready(&app).await;
    let mock = MockApi::start(0).await;
    let service = build_service(
        &app,
        &mock,
        STRIPE_WEBHOOK_SECRET,
        ABACATE_WEBHOOK_SECRET,
        ABACATE_WEBHOOK_PUBLIC_KEY,
    )
    .await;
    let account = AccountId::new();
    let checker = PostgresEntitlementChecker::new();

    app.scope(async || {
        service
            .upsert_plan(plan_input("norm_plan", &["export_pdf"], false))
            .await
            .expect("upsert norm plan");
        service
            .upsert_customer(customer_input(
                account,
                BillingProviderId::AbacatePay,
                BillingEnvironment::Sandbox,
                "cus_norm",
                pix_payer("norm@example.test"),
            ))
            .await
            .expect("upsert norm customer");
        create_pending_one_time_checkout(
            &service,
            &mock,
            account,
            "norm_plan",
            BillingProviderId::AbacatePay,
            "chk_norm",
            1990,
        )
        .await;
        let now = now_sec();
        mock.set(
            "GET",
            "/v2/checkouts/get?id=chk_norm",
            abacate_envelope(abacate_payment_payload(
                "chk_norm", "PAID", "cus_norm", account, 1990, 0, now,
            )),
        );
        service
            .reconcile_payment_by_id(
                BillingProviderId::AbacatePay,
                BillingEnvironment::Sandbox,
                "chk_norm",
            )
            .await
            .expect("reconcile norm payment");
        assert!(
            checker
                .has_entitlement(account, "export_pdf")
                .await
                .expect("checker")
        );

        let partial = service
            .refund_payment(
                BillingProviderId::AbacatePay,
                BillingEnvironment::Sandbox,
                RefundRequest {
                    account_id: account,
                    provider_payment_id: "chk_norm".to_owned(),
                    amount: Some(Money::new(1000, CurrencyCode::BRL)),
                    reason: None,
                    idempotency_key: Some("norm-partial".to_owned()),
                },
            )
            .await;
        assert!(
            matches!(
                partial,
                Err(BillingServiceError::Provider(
                    BillingError::UnsupportedCapability("partial_refunds")
                ))
            ),
            "partial refund must be rejected: {partial:?}"
        );

        mock.set(
            "POST",
            "/v2/checkouts/refund",
            abacate_envelope(json!({
                "id": "refund_norm",
                "status": "REFUNDED",
                "amount": 1990,
                "createdAt": rfc3339(now)
            })),
        );
        let refund = service
            .refund_payment(
                BillingProviderId::AbacatePay,
                BillingEnvironment::Sandbox,
                RefundRequest {
                    account_id: account,
                    provider_payment_id: "chk_norm".to_owned(),
                    amount: Some(Money::new(1990, CurrencyCode::BRL)),
                    reason: None,
                    idempotency_key: Some("norm-key".to_owned()),
                },
            )
            .await
            .expect("explicit full amount must normalize to None for AbacatePay");
        assert_eq!(refund.provider_refund_id, "refund_norm");
        assert_eq!(refund.status, PaymentStatus::Refunded);
        assert_eq!(refund.amount, Money::new(1990, CurrencyCode::BRL));

        let refund_posts: Vec<MockRequest> = mock
            .recorded_requests()
            .into_iter()
            .filter(|request| request.method == "POST" && request.path == "/v2/checkouts/refund")
            .collect();
        assert_eq!(
            refund_posts.len(),
            1,
            "only normalized full refund hit HTTP"
        );
        let refund_body: Value =
            serde_json::from_str(&refund_posts[0].body).expect("abacate refund body json");
        assert_eq!(refund_body["id"], "chk_norm");
        assert!(refund_body.get("amount").is_none());

        let admin = db::connection("admin").expect("admin connection");
        let account_uuid = account.as_uuid();
        #[derive(Debug, db::FromRow)]
        struct RefundRow {
            provider_payment_id: String,
            status: String,
            amount_minor: i64,
            correlation_id: Option<String>,
        }
        let row = db::query!(
            admin,
            "SELECT provider_payment_id, status, amount_minor, correlation_id
            FROM billing_payments
            WHERE account_id = {account_uuid}
              AND provider = 'abacate_pay'
              AND environment = 'sandbox'
              AND kind = 'refund'"
        )
        .select_one_as::<RefundRow>()
        .await
        .expect("abacate refund row query")
        .expect("abacate refund row");
        assert_eq!(row.provider_payment_id, "refund_norm");
        assert_eq!(row.status, "refunded");
        assert_eq!(row.amount_minor, 1990);
        assert_eq!(row.correlation_id.as_deref(), Some("norm-key"));
        assert!(
            !checker
                .has_entitlement(account, "export_pdf")
                .await
                .expect("checker")
        );
    })
    .await;

    mock.stop().await;
}

#[tokio::test]
async fn scenario_14d_refund_provider_client_error_marks_reservation_failed_and_releases_capacity()
{
    let _guard = PG_LOCK.lock().await;
    let app = test_app();
    ensure_ready(&app).await;
    let mock = MockApi::start(0).await;
    let service = build_service(
        &app,
        &mock,
        STRIPE_WEBHOOK_SECRET,
        ABACATE_WEBHOOK_SECRET,
        ABACATE_WEBHOOK_PUBLIC_KEY,
    )
    .await;
    let account = AccountId::new();

    app.scope(async || {
        service
            .upsert_customer(customer_input(
                account,
                BillingProviderId::Stripe,
                BillingEnvironment::Sandbox,
                "cus_cleanup",
                basic_payer("cleanup@example.test"),
            ))
            .await
            .expect("upsert cleanup customer");
        let now = now_sec();
        mock.set(
            "GET",
            "/v1/payment_intents/pi_cleanup",
            json!({
                "id": "pi_cleanup",
                "status": "succeeded",
                "amount": 1990,
                "amount_refunded": 0,
                "currency": "BRL",
                "customer": "cus_cleanup",
                "metadata": { "account_id": account.to_string() },
                "paid_at": now,
                "created": now,
                "updated": now
            }),
        );
        service
            .reconcile_payment_by_id(
                BillingProviderId::Stripe,
                BillingEnvironment::Sandbox,
                "pi_cleanup",
            )
            .await
            .expect("cleanup payment reconcile");

        // MockApi returns HTTP 404 for unmapped routes, which Stripe maps to
        // BillingError::NotFound (a definitive client error after reservation).
        mock.state
            .routes
            .lock()
            .expect("mock routes mutex")
            .remove("POST /v1/refunds");
        let error = service
            .refund_payment(
                BillingProviderId::Stripe,
                BillingEnvironment::Sandbox,
                RefundRequest {
                    account_id: account,
                    provider_payment_id: "pi_cleanup".to_owned(),
                    amount: None,
                    reason: None,
                    idempotency_key: Some("cleanup-key".to_owned()),
                },
            )
            .await
            .expect_err("unmocked 404 refund must fail");
        assert!(
            matches!(
                error,
                BillingServiceError::Provider(BillingError::NotFound(_))
            ),
            "unexpected error: {error:?}"
        );

        let admin = db::connection("admin").expect("admin connection");
        let account_uuid = account.as_uuid();
        #[derive(Debug, db::FromRow)]
        struct ChildRow {
            provider_payment_id: String,
            status: String,
            amount_minor: i64,
            correlation_id: Option<String>,
        }
        let failed_children = db::query!(
            admin,
            "SELECT provider_payment_id, status, amount_minor, correlation_id
            FROM billing_payments
            WHERE account_id = {account_uuid}
              AND provider = 'stripe'
              AND environment = 'sandbox'
              AND kind = 'refund'
            ORDER BY created_at ASC"
        )
        .select_as::<ChildRow>()
        .await
        .expect("failed children query");
        assert_eq!(failed_children.len(), 1);
        assert_eq!(failed_children[0].status, "failed");
        assert!(
            failed_children[0]
                .provider_payment_id
                .starts_with("pending_refund:"),
            "reservation id: {}",
            failed_children[0].provider_payment_id
        );
        assert_eq!(failed_children[0].amount_minor, 1990);
        assert_eq!(
            failed_children[0].correlation_id, None,
            "definitive client error must clear correlation_id so retries reuse caller key cleanly"
        );

        mock.set(
            "POST",
            "/v1/refunds",
            json!({
                "id": "re_cleanup",
                "status": "succeeded",
                "amount": 1990,
                "currency": "BRL",
                "payment_intent": "pi_cleanup",
                "created": now
            }),
        );
        let refund = service
            .refund_payment(
                BillingProviderId::Stripe,
                BillingEnvironment::Sandbox,
                RefundRequest {
                    account_id: account,
                    provider_payment_id: "pi_cleanup".to_owned(),
                    amount: None,
                    reason: None,
                    idempotency_key: Some(" cleanup-key ".to_owned()),
                },
            )
            .await
            .expect("retry after failed reservation with trimmed caller key must succeed");
        assert_eq!(refund.provider_refund_id, "re_cleanup");

        let all_children = db::query!(
            admin,
            "SELECT provider_payment_id, status, amount_minor, correlation_id
            FROM billing_payments
            WHERE account_id = {account_uuid}
              AND provider = 'stripe'
              AND environment = 'sandbox'
              AND kind = 'refund'
            ORDER BY created_at ASC"
        )
        .select_as::<ChildRow>()
        .await
        .expect("all children query");
        assert_eq!(all_children.len(), 2);
        let succeeded = all_children
            .iter()
            .find(|child| child.status == "refunded")
            .expect("succeeded refund child");
        assert_eq!(succeeded.provider_payment_id, "re_cleanup");
        assert_eq!(succeeded.correlation_id.as_deref(), Some("cleanup-key"));
        let last_refund_request = mock
            .recorded_requests()
            .into_iter()
            .rfind(|request| request.method == "POST" && request.path == "/v1/refunds")
            .expect("refund request recorded");
        assert_eq!(
            last_refund_request
                .headers
                .get("idempotency-key")
                .map(String::as_str),
            Some("cleanup-key"),
            "provider must receive trimmed caller idempotency key"
        );
    })
    .await;

    mock.stop().await;
}

#[tokio::test]
async fn scenario_14e_refund_pending_keeps_entitlement_and_reserves_capacity() {
    let _guard = PG_LOCK.lock().await;
    let app = test_app();
    ensure_ready(&app).await;
    let mock = MockApi::start(0).await;
    let service = build_service(
        &app,
        &mock,
        STRIPE_WEBHOOK_SECRET,
        ABACATE_WEBHOOK_SECRET,
        ABACATE_WEBHOOK_PUBLIC_KEY,
    )
    .await;
    let account = AccountId::new();

    app.scope(async || {
        service
            .upsert_plan(plan_input(
                "one_time_pending_refund",
                &["pending_ref_feat"],
                false,
            ))
            .await
            .expect("upsert pending refund plan");
        service
            .upsert_customer(customer_input(
                account,
                BillingProviderId::Stripe,
                BillingEnvironment::Sandbox,
                "cus_pending_ref",
                basic_payer("pending-ref@example.test"),
            ))
            .await
            .expect("upsert customer");

        create_pending_one_time_checkout(
            &service,
            &mock,
            account,
            "one_time_pending_refund",
            BillingProviderId::Stripe,
            "cs_pending_ref",
            2990,
        )
        .await;

        let now = now_sec();
        mock.set(
            "GET",
            "/v1/checkout/sessions/cs_pending_ref",
            json!({
                "id": "cs_pending_ref",
                "payment_intent": "pi_pending_ref",
                "payment_status": "paid",
                "status": "complete",
                "amount_total": 2990,
                "currency": "BRL",
                "customer": "cus_pending_ref",
                "metadata": { "account_id": account.to_string(), "plan_key": "one_time_pending_refund" },
                "created": now
            }),
        );
        let event_body = serde_json::to_vec(&json!({
            "id": "evt_pending_ref_paid",
            "type": "checkout.session.completed",
            "created": now,
            "livemode": false,
            "data": { "object": { "id": "cs_pending_ref", "status": "complete" } }
        }))
        .expect("serialize event");
        let headers = stripe_headers(STRIPE_WEBHOOK_SECRET, now, &event_body);
        service
            .ingest_and_reconcile_webhook(
                BillingProviderId::Stripe,
                BillingEnvironment::Sandbox,
                &headers,
                &event_body,
            )
            .await
            .expect("reconcile paid checkout");

        let checker = PostgresEntitlementChecker::new();
        assert!(
            checker
                .has_entitlement(account, "pending_ref_feat")
                .await
                .expect("check entitlement before refund")
        );

        mock.set(
            "POST",
            "/v1/refunds",
            json!({
                "id": "re_pending_ref",
                "status": "pending",
                "amount": 2990,
                "currency": "BRL",
                "payment_intent": "pi_pending_ref",
                "created": now
            }),
        );

        let refund = service
            .refund_payment(
                BillingProviderId::Stripe,
                BillingEnvironment::Sandbox,
                RefundRequest {
                    account_id: account,
                    provider_payment_id: "cs_pending_ref".to_owned(),
                    amount: None,
                    reason: None,
                    idempotency_key: Some("pending-ref-key".to_owned()),
                },
            )
            .await
            .expect("pending refund");
        assert_eq!(refund.status, PaymentStatus::RefundPending);

        let parent = payment_state(account, BillingProviderId::Stripe, "cs_pending_ref")
            .await
            .expect("parent payment row");
        assert_eq!(parent.status, "refund_pending");
        assert_eq!(parent.refunded_minor, 0);
        assert!(
            checker
                .has_entitlement(account, "pending_ref_feat")
                .await
                .expect("check entitlement while refund is pending"),
            "pending refund must NOT prematurely revoke entitlement"
        );

        let second_err = service
            .refund_payment(
                BillingProviderId::Stripe,
                BillingEnvironment::Sandbox,
                RefundRequest {
                    account_id: account,
                    provider_payment_id: "cs_pending_ref".to_owned(),
                    amount: None,
                    reason: None,
                    idempotency_key: Some("pending-ref-key-2".to_owned()),
                },
            )
            .await
            .expect_err("second refund while first is pending must exceed capacity");
        assert!(
            matches!(
                second_err,
                BillingServiceError::RefundExceedsRemaining {
                    requested: 2990,
                    remaining: 0
                }
            ),
            "unexpected second error: {second_err:?}"
        );
    })
    .await;

    mock.stop().await;
}

#[tokio::test]
async fn scenario_15_stripe_pii_scrubber_and_tax_id_decrypt_round_trip() {
    let _guard = PG_LOCK.lock().await;
    let app = test_app();
    ensure_ready(&app).await;
    let mock = MockApi::start(0).await;
    let service = build_service(
        &app,
        &mock,
        STRIPE_WEBHOOK_SECRET,
        ABACATE_WEBHOOK_SECRET,
        ABACATE_WEBHOOK_PUBLIC_KEY,
    )
    .await;
    let account = AccountId::new();

    app.scope(async || {
        let mut input = customer_input(
            account,
            BillingProviderId::Stripe,
            BillingEnvironment::Sandbox,
            "cus_decrypt_test",
            PayerMetadata {
                email: "decrypt@example.test".to_owned(),
                name: Some("Decrypt Name".to_owned()),
                tax_id: Some("123.456.789-01".to_owned()),
                tax_id_type: Some("br_cpf".to_owned()),
                phone: Some("+5511999990000".to_owned()),
                country: Some(CountryCode::BR),
                extra: BTreeMap::new(),
            },
        );
        input.billing_address = Some("Rua Decrypt, 10".to_owned());
        service
            .upsert_customer(input)
            .await
            .expect("upsert decrypt customer");

        let admin = db::connection("admin").expect("admin connection");
        let account_uuid = account.as_uuid();
        #[derive(Debug, db::FromRow)]
        struct TaxIdRow {
            tax_id_encrypted: Option<Vec<u8>>,
            tax_id_hash: Option<String>,
        }
        let row = db::query!(
            admin,
            "SELECT tax_id_encrypted, tax_id_hash
            FROM billing_customers
            WHERE account_id = {account_uuid}
              AND provider = 'stripe'
              AND environment = 'sandbox'
              AND provider_customer_id = 'cus_decrypt_test'"
        )
        .select_one_as::<TaxIdRow>()
        .await
        .expect("tax id query")
        .expect("tax id row");
        let encrypted = row
            .tax_id_encrypted
            .expect("tax_id_encrypted must be stored");
        let plaintext = b"123.456.789-01";
        assert!(
            !encrypted
                .windows(plaintext.len())
                .any(|window| window == plaintext),
            "encrypted column must not contain plaintext tax id"
        );
        let cipher = test_cipher();
        let decrypted = cipher.decrypt(&encrypted).expect("tax id decrypts");
        assert_eq!(decrypted, plaintext.to_vec());
        assert_eq!(
            row.tax_id_hash.as_deref(),
            Some(cipher.hash_tax_id("123.456.789-01").as_str())
        );

        let now = now_sec();
        let body = stripe_event(
            "evt_pii_scrub_test",
            "checkout.session.completed",
            false,
            now,
            json!({
                "id": "cs_pii_scrub",
                "status": "complete",
                "payment_status": "paid",
                "amount_total": 1990,
                "currency": "BRL",
                "customer": "cus_decrypt_test",
                "customer_email": "customer-scrub@example.test",
                "receipt_email": "receipt-scrub@example.test",
                "shipping": {
                    "name": "Shipping Name",
                    "phone": "+15550001111",
                    "address": { "line1": "1 Secret Shipping St" }
                },
                "customer_details": {
                    "email": "details-scrub@example.test",
                    "name": "Details Name",
                    "phone": "+15550002222",
                    "address": { "line1": "2 Secret Details St" }
                },
                "metadata": { "account_id": account.to_string() }
            }),
        );
        let headers = stripe_headers(STRIPE_WEBHOOK_SECRET, now, &body);
        let outcome = service
            .ingest_webhook(
                BillingProviderId::Stripe,
                BillingEnvironment::Sandbox,
                &headers,
                &body,
            )
            .await
            .expect("ingest PII scrub webhook");
        assert!(!outcome.duplicate);

        let raw = raw_webhook_payload_by_event_id("evt_pii_scrub_test").await;
        let payload: Value = serde_json::from_str(&raw).expect("stored payload json");
        let object = &payload["data"]["object"];
        assert_eq!(object["customer_email"], "[redacted]");
        assert_eq!(object["receipt_email"], "[redacted]");
        assert_eq!(object["shipping"], "[redacted]");
        assert_eq!(object["customer_details"]["email"], "[redacted]");
        assert_eq!(object["customer_details"]["name"], "[redacted]");
        assert_eq!(object["customer_details"]["phone"], "[redacted]");
        assert_eq!(object["customer_details"]["address"], "[redacted]");
        assert_eq!(object["id"], "cs_pii_scrub");
        assert_eq!(object["status"], "complete");
        assert_eq!(object["payment_status"], "paid");
        assert_eq!(object["amount_total"], 1990);
        assert_eq!(object["currency"], "BRL");
        assert_eq!(object["metadata"]["account_id"], account.to_string());
        for secret in [
            "customer-scrub@example.test",
            "receipt-scrub@example.test",
            "details-scrub@example.test",
            "Shipping Name",
            "+15550001111",
            "1 Secret Shipping St",
            "Details Name",
            "+15550002222",
            "2 Secret Details St",
        ] {
            assert!(
                !raw.contains(secret),
                "webhook payload leaked {secret}: {raw}"
            );
        }
    })
    .await;

    mock.stop().await;
}

#[tokio::test]
async fn scenario_16_subscription_downgrade_revokes_dropped_features() {
    let _guard = PG_LOCK.lock().await;
    let app = test_app();
    ensure_ready(&app).await;
    let mock = MockApi::start(0).await;
    let service = build_service(
        &app,
        &mock,
        STRIPE_WEBHOOK_SECRET,
        ABACATE_WEBHOOK_SECRET,
        ABACATE_WEBHOOK_PUBLIC_KEY,
    )
    .await;
    let account = AccountId::new();
    let checker = PostgresEntitlementChecker::new();

    app.scope(async || {
        service
            .upsert_plan(plan_input(
                "downgrade_plan",
                &["pro_analytics", "export_pdf"],
                false,
            ))
            .await
            .expect("upsert downgrade plan");
        service
            .upsert_customer(customer_input(
                account,
                BillingProviderId::Stripe,
                BillingEnvironment::Sandbox,
                "cus_downgrade",
                basic_payer("downgrade@example.test"),
            ))
            .await
            .expect("upsert downgrade customer");
        let now = now_sec();
        let period_end = now + 30 * 86_400;
        mock.set(
            "GET",
            "/v1/subscriptions/sub_downgrade",
            stripe_subscription_payload(
                "sub_downgrade",
                "cus_downgrade",
                account,
                "downgrade_plan",
                "active",
                now,
                period_end,
            ),
        );
        service
            .reconcile_subscription_by_id(
                BillingProviderId::Stripe,
                BillingEnvironment::Sandbox,
                "sub_downgrade",
            )
            .await
            .expect("initial subscription reconcile");
        assert!(
            checker
                .has_entitlement(account, "pro_analytics")
                .await
                .expect("checker")
        );
        assert!(
            checker
                .has_entitlement(account, "export_pdf")
                .await
                .expect("checker")
        );
        assert_eq!(count_active_entitlements_for_account(account).await, 2);

        service
            .upsert_plan(plan_input("downgrade_plan", &["export_pdf"], false))
            .await
            .expect("downgrade plan removes pro_analytics");
        mock.set(
            "GET",
            "/v1/subscriptions/sub_downgrade",
            stripe_subscription_payload(
                "sub_downgrade",
                "cus_downgrade",
                account,
                "downgrade_plan",
                "active",
                now + 10,
                period_end,
            ),
        );
        service
            .reconcile_subscription_by_id(
                BillingProviderId::Stripe,
                BillingEnvironment::Sandbox,
                "sub_downgrade",
            )
            .await
            .expect("downgraded subscription reconcile");
        assert!(
            !checker
                .has_entitlement(account, "pro_analytics")
                .await
                .expect("checker"),
            "dropped feature must be revoked on downgrade"
        );
        assert!(
            checker
                .has_entitlement(account, "export_pdf")
                .await
                .expect("checker")
        );
        assert_eq!(count_active_entitlements_for_account(account).await, 1);
        assert_eq!(count_entitlements_for_account(account).await, 2);

        service
            .upsert_plan(plan_input("downgrade_plan", &[], false))
            .await
            .expect("downgrade plan removes all features");
        mock.set(
            "GET",
            "/v1/subscriptions/sub_downgrade",
            stripe_subscription_payload(
                "sub_downgrade",
                "cus_downgrade",
                account,
                "downgrade_plan",
                "active",
                now + 20,
                period_end,
            ),
        );
        service
            .reconcile_subscription_by_id(
                BillingProviderId::Stripe,
                BillingEnvironment::Sandbox,
                "sub_downgrade",
            )
            .await
            .expect("empty-feature subscription reconcile");
        assert!(
            checker
                .active_entitlements(account)
                .await
                .expect("checker")
                .is_empty(),
            "empty feature list must revoke every active subscription entitlement"
        );
        assert_eq!(count_active_entitlements_for_account(account).await, 0);
        assert_eq!(count_entitlements_for_account(account).await, 2);
    })
    .await;

    mock.stop().await;
}

#[tokio::test]
async fn scenario_17_resolver_conflicting_identifiers_return_cross_tenant_mismatch() {
    let _guard = PG_LOCK.lock().await;
    let app = test_app();
    ensure_ready(&app).await;
    let mock = MockApi::start(0).await;
    let service = build_service(
        &app,
        &mock,
        STRIPE_WEBHOOK_SECRET,
        ABACATE_WEBHOOK_SECRET,
        ABACATE_WEBHOOK_PUBLIC_KEY,
    )
    .await;
    let account_a = AccountId::new();
    let account_b = AccountId::new();

    app.scope(async || {
        service
            .upsert_customer(customer_input(
                account_a,
                BillingProviderId::Stripe,
                BillingEnvironment::Sandbox,
                "cus_conflict_a",
                basic_payer("conflict-a@example.test"),
            ))
            .await
            .expect("upsert conflict a customer");
        service
            .upsert_customer(customer_input(
                account_b,
                BillingProviderId::Stripe,
                BillingEnvironment::Sandbox,
                "cus_conflict_b",
                basic_payer("conflict-b@example.test"),
            ))
            .await
            .expect("upsert conflict b customer");

        let now = now_sec();
        mock.set(
            "GET",
            "/v1/charges/ch_conflict",
            json!({
                "id": "ch_conflict",
                "object": "charge",
                "status": "succeeded",
                "amount": 1990,
                "amount_refunded": 0,
                "currency": "BRL",
                "customer": "cus_conflict_b",
                "metadata": { "account_id": account_b.to_string() },
                "paid_at": now,
                "created": now,
                "updated": now
            }),
        );
        service
            .reconcile_payment_by_id(
                BillingProviderId::Stripe,
                BillingEnvironment::Sandbox,
                "ch_conflict",
            )
            .await
            .expect("initial conflict payment reconcile");

        // Canonical object now carries A's customer id with B's payment id.
        mock.set(
            "GET",
            "/v1/charges/ch_conflict",
            json!({
                "id": "ch_conflict",
                "object": "charge",
                "status": "succeeded",
                "amount": 1990,
                "amount_refunded": 0,
                "currency": "BRL",
                "customer": "cus_conflict_a",
                "metadata": { "account_id": account_b.to_string() },
                "paid_at": now,
                "created": now,
                "updated": now
            }),
        );
        let result = service
            .reconcile_payment_by_id(
                BillingProviderId::Stripe,
                BillingEnvironment::Sandbox,
                "ch_conflict",
            )
            .await;
        match result {
            Err(BillingServiceError::CrossTenantMismatch {
                resolved,
                canonical,
            }) => {
                assert_eq!(resolved, account_a);
                assert_eq!(canonical, account_b);
            }
            other => panic!("expected CrossTenantMismatch, got {other:?}"),
        }

        let app_conn = db::connection("app").expect("app connection");
        let provider_s = "stripe".to_owned();
        let env_s = "sandbox".to_owned();
        let cus = Some("cus_conflict_a".to_owned());
        let sub: Option<String> = None;
        let pay = Some("ch_conflict".to_owned());
        let raw_error = db::query!(
            app_conn,
            "SELECT billing_resolve_account_id({provider_s}, {env_s}, {cus}, {sub}, {pay})"
        )
        .scalar::<Option<Uuid>>()
        .await
        .expect_err("direct resolver call must raise on cross-tenant conflict");
        assert!(
            raw_error
                .to_string()
                .contains("billing_cross_tenant_conflict"),
            "SQL error must name the conflict: {raw_error}"
        );
    })
    .await;

    mock.stop().await;
}

#[tokio::test]
async fn scenario_18_rls_with_check_denies_cross_tenant_writes_and_role_is_noinherit() {
    let _guard = PG_LOCK.lock().await;
    let app = test_app();
    ensure_ready(&app).await;
    let mock = MockApi::start(0).await;
    let service = build_service(
        &app,
        &mock,
        STRIPE_WEBHOOK_SECRET,
        ABACATE_WEBHOOK_SECRET,
        ABACATE_WEBHOOK_PUBLIC_KEY,
    )
    .await;
    let account_a = AccountId::new();
    let account_b = AccountId::new();

    app.scope(async || {
        service
            .upsert_customer(customer_input(
                account_a,
                BillingProviderId::Stripe,
                BillingEnvironment::Sandbox,
                "cus_rls_a",
                basic_payer("rls-a@example.test"),
            ))
            .await
            .expect("upsert rls a");
        service
            .upsert_customer(customer_input(
                account_b,
                BillingProviderId::Stripe,
                BillingEnvironment::Sandbox,
                "cus_rls_b",
                basic_payer("rls-b@example.test"),
            ))
            .await
            .expect("upsert rls b");

        let admin = db::connection("admin").expect("admin connection");
        #[derive(Debug, db::FromRow)]
        struct RoleAttrRow {
            rolinherit: bool,
            rolsuper: bool,
            rolbypassrls: bool,
        }
        let attrs = db::query!(
            admin,
            "SELECT rolinherit, rolsuper, rolbypassrls
            FROM pg_roles
            WHERE rolname = 'app_user'"
        )
        .select_one_as::<RoleAttrRow>()
        .await
        .expect("role attrs query")
        .expect("app_user role must exist");
        assert!(!attrs.rolinherit, "app_user must be NOINHERIT");
        assert!(!attrs.rolsuper, "app_user must not be superuser");
        assert!(!attrs.rolbypassrls, "app_user must not bypass RLS");

        let account_a_uuid = account_a.as_uuid();
        let account_b_uuid = account_b.as_uuid();

        // Direct cross-tenant INSERT under A's tenant scope must be denied by
        // the policy WITH CHECK clause.
        let insert_id = Uuid::now_v7();
        let insert_error = with_tenant_tx(account_a, async move |tx| {
            db::query!(
                tx,
                "INSERT INTO billing_customers (
                    id, account_id, provider, environment, provider_customer_id, billing_email
                )
                VALUES (
                    {insert_id}, {account_b_uuid}, 'stripe', 'sandbox',
                    'cus_rls_cross_insert', 'cross@example.test'
                )"
            )
            .statement()
            .await?;
            Ok(())
        })
        .await
        .expect_err("cross-tenant insert must violate RLS WITH CHECK");
        assert!(
            insert_error.to_string().contains("row-level security"),
            "insert error: {insert_error}"
        );

        // Moving A's row to B via UPDATE must be denied by WITH CHECK.
        let update_error = with_tenant_tx(account_a, async move |tx| {
            db::query!(
                tx,
                "UPDATE billing_customers
                SET account_id = {account_b_uuid}
                WHERE account_id = {account_a_uuid}"
            )
            .statement()
            .await?;
            Ok(())
        })
        .await
        .expect_err("cross-tenant update must violate RLS WITH CHECK");
        assert!(
            update_error.to_string().contains("row-level security"),
            "update error: {update_error}"
        );

        // Updating B's row while scoped to A is invisible (0 rows, no overwrite).
        let affected = with_tenant_tx(account_a, async move |tx| {
            let res = db::query!(
                tx,
                "UPDATE billing_customers
                SET billing_email = 'overwritten@example.test'
                WHERE account_id = {account_b_uuid}"
            )
            .statement()
            .await?;
            Ok(res.rows_affected())
        })
        .await
        .expect("cross-tenant update is invisible");
        assert_eq!(affected, 0);

        // Cross-tenant INSERT into account_entitlements is also denied.
        let ent_id = Uuid::now_v7();
        let ent_error = with_tenant_tx(account_a, async move |tx| {
            db::query!(
                tx,
                "INSERT INTO account_entitlements (id, account_id, feature_key, source_type)
                VALUES ({ent_id}, {account_b_uuid}, 'cross_feature', 'manual_grant')"
            )
            .statement()
            .await?;
            Ok(())
        })
        .await
        .expect_err("cross-tenant entitlement insert must be denied");
        assert!(
            ent_error.to_string().contains("row-level security"),
            "entitlement insert error: {ent_error}"
        );

        #[derive(Debug, db::FromRow)]
        struct CustomerAuditRow {
            account_id: Uuid,
            billing_email: String,
        }
        let rows = db::query!(
            admin,
            "SELECT account_id, billing_email
            FROM billing_customers
            WHERE provider_customer_id IN ('cus_rls_a', 'cus_rls_b')
            ORDER BY provider_customer_id ASC"
        )
        .select_as::<CustomerAuditRow>()
        .await
        .expect("customer audit query");
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].account_id, account_a_uuid);
        assert_eq!(rows[0].billing_email, "rls-a@example.test");
        assert_eq!(rows[1].account_id, account_b_uuid);
        assert_eq!(rows[1].billing_email, "rls-b@example.test");
        let cross_inserted = db::query!(
            admin,
            "SELECT count(*) FROM billing_customers
            WHERE provider_customer_id = 'cus_rls_cross_insert'"
        )
        .scalar::<i64>()
        .await
        .expect("cross insert count")
        .unwrap_or(-1);
        assert_eq!(cross_inserted, 0);
    })
    .await;

    mock.stop().await;
}

#[tokio::test]
async fn scenario_19_privacy_hook_wipes_unattributed_webhook_payloads() {
    let _guard = PG_LOCK.lock().await;
    let app = test_app();
    ensure_ready(&app).await;
    let mock = MockApi::start(0).await;
    let service = build_service(
        &app,
        &mock,
        STRIPE_WEBHOOK_SECRET,
        ABACATE_WEBHOOK_SECRET,
        ABACATE_WEBHOOK_PUBLIC_KEY,
    )
    .await;
    let account_a = AccountId::new();
    let account_b = AccountId::new();

    app.scope(async || {
        service
            .upsert_customer(customer_input(
                account_a,
                BillingProviderId::Stripe,
                BillingEnvironment::Sandbox,
                "cus_unattr_a",
                basic_payer("unattr-a@example.test"),
            ))
            .await
            .expect("upsert unattr a");
        service
            .upsert_customer(customer_input(
                account_b,
                BillingProviderId::Stripe,
                BillingEnvironment::Sandbox,
                "cus_unattr_b",
                basic_payer("unattr-b@example.test"),
            ))
            .await
            .expect("upsert unattr b");

        let admin = db::connection("admin").expect("admin connection");
        let account_a_uuid = account_a.as_uuid();
        #[derive(Debug, db::FromRow)]
        struct IdRow {
            id: Uuid,
        }
        let customer_row = db::query!(
            admin,
            "SELECT id FROM billing_customers
            WHERE account_id = {account_a_uuid}
              AND provider_customer_id = 'cus_unattr_a'"
        )
        .select_one_as::<IdRow>()
        .await
        .expect("customer id query")
        .expect("customer row");
        let pay_id = Uuid::now_v7();
        let customer_row_id = customer_row.id;
        db::query!(
            admin,
            "INSERT INTO billing_payments (
                id, account_id, billing_customer_id, provider, environment,
                provider_payment_id, kind, status, amount_minor, refunded_minor, currency
            )
            VALUES (
                {pay_id}, {account_a_uuid}, {customer_row_id}, 'stripe', 'sandbox',
                'pi_unattr_a', 'one_time', 'succeeded', 1000, 0, 'BRL'
            )"
        )
        .statement()
        .await
        .expect("insert unattr payment");

        for (index, (entity, email)) in [
            ("cus_unattr_a", "unattr-cus-a@example.test"),
            ("pi_unattr_a", "unattr-pay-a@example.test"),
            ("cus_unattr_b", "unattr-cus-b@example.test"),
            ("cus_unattr_other", "unattr-other@example.test"),
        ]
        .into_iter()
        .enumerate()
        {
            let event_row_id = Uuid::now_v7();
            let event_id = format!("evt_unattr_{index}");
            let dedup_key = format!("dedup_unattr_{index}");
            let payload_hash = format!("hash_unattr_{index}");
            let entity = entity.to_owned();
            let payload = json!({ "email": email });
            db::query!(
                admin,
                "INSERT INTO billing_webhook_events (
                    id, provider, environment, provider_event_id, dedup_key,
                    payload_hash, event_type, entity_external_id, payload, status
                )
                VALUES (
                    {event_row_id}, 'stripe', 'sandbox', {event_id}, {dedup_key},
                    {payload_hash}, 'customer.updated', {entity}, {payload}, 'pending'
                )"
            )
            .statement()
            .await
            .expect("insert unattributed webhook row");
        }
        let attributed_id = Uuid::now_v7();
        let account_a_opt: Option<Uuid> = Some(account_a_uuid);
        let attributed_event_id = "evt_unattr_attributed_a".to_owned();
        let attributed_payload = json!({ "email": "attributed-a@example.test" });
        db::query!(
            admin,
            "INSERT INTO billing_webhook_events (
                id, account_id, provider, environment, provider_event_id, dedup_key,
                payload_hash, event_type, entity_external_id, payload, status
            )
            VALUES (
                {attributed_id}, {account_a_opt}, 'stripe', 'sandbox',
                {attributed_event_id}, 'dedup_unattr_attributed_a',
                'hash_unattr_attributed_a', 'customer.updated', 'cus_unattr_a',
                {attributed_payload}, 'pending'
            )"
        )
        .statement()
        .await
        .expect("insert attributed webhook row");

        let cross_provider_collision_id = Uuid::now_v7();
        let cross_provider_payload = json!({ "email": "collision-other-provider@example.test" });
        db::query!(
            admin,
            "INSERT INTO billing_webhook_events (
                id, provider, environment, provider_event_id, dedup_key,
                payload_hash, event_type, entity_external_id, payload, status
            )
            VALUES (
                {cross_provider_collision_id}, 'abacate_pay', 'live',
                'evt_unattr_collision_other_provider', 'dedup_unattr_collision',
                'hash_unattr_collision', 'customer.updated', 'cus_unattr_a',
                {cross_provider_payload}, 'pending'
            )"
        )
        .statement()
        .await
        .expect("insert cross-provider colliding unattributed webhook row");

        let hook = BillingPrivacyHook::new();
        let subject = PrivacySubject {
            user_id: UserId::new(),
            account_id: Some(account_a),
        };
        let report = hook.anonymize(&subject).await.expect("anonymize account a");
        assert_eq!(report.module_id, "billing");
        assert_eq!(
            report.records_affected, 4,
            "1 customer row + 3 webhook payload rows (2 unattributed + 1 attributed)"
        );

        assert_eq!(
            raw_webhook_payload_by_event_id("evt_unattr_0").await,
            "{}",
            "unattributed customer match must be wiped"
        );
        assert_eq!(
            raw_webhook_payload_by_event_id("evt_unattr_1").await,
            "{}",
            "unattributed payment match must be wiped"
        );
        assert_eq!(
            raw_webhook_payload_by_event_id("evt_unattr_attributed_a").await,
            "{}",
            "account-attributed webhook row must be wiped"
        );
        let other_account_payload = raw_webhook_payload_by_event_id("evt_unattr_2").await;
        assert!(
            other_account_payload.contains("unattr-cus-b@example.test"),
            "other account's unattributed webhook must stay intact: {other_account_payload}"
        );
        let unrelated_payload = raw_webhook_payload_by_event_id("evt_unattr_3").await;
        assert!(
            unrelated_payload.contains("unattr-other@example.test"),
            "unrelated unattributed webhook must stay intact: {unrelated_payload}"
        );
        let collision_payload =
            raw_webhook_payload_by_event_id("evt_unattr_collision_other_provider").await;
        assert!(
            collision_payload.contains("collision-other-provider@example.test"),
            "different (provider, environment) sharing entity_external_id must stay intact: {collision_payload}"
        );
        assert!(
            raw_customer_text(account_b)
                .await
                .contains("unattr-b@example.test")
        );
        assert_eq!(count_anonymized_violations(account_a).await, 0);
    })
    .await;

    mock.stop().await;
}

// ---------------------------------------------------------------------------
// Scenario 20: PIX_AUTOMATIC_* webhooks route to subscription reconciliation
// ---------------------------------------------------------------------------

struct PixAutomaticProbeProvider {
    account: AccountId,
    sub_id: String,
    plan_key: String,
    now: i64,
}

#[async_trait]
impl BillingProvider for PixAutomaticProbeProvider {
    fn id(&self) -> BillingProviderId {
        BillingProviderId::Woovi
    }

    fn environment(&self) -> BillingEnvironment {
        BillingEnvironment::Sandbox
    }

    fn capabilities(&self) -> ProviderCapabilities {
        ProviderCapabilities {
            one_time_checkout: false,
            hosted_checkout: false,
            embedded_or_qr_checkout: false,
            recurring_card: false,
            pix_one_time: true,
            pix_automatico: true,
            pix_manual_rebilling: false,
            free_trials: false,
            coupons: false,
            seat_quantity_pricing: false,
            metered_usage_billing: false,
            prepaid_credits: false,
            customer_portal: false,
            partial_refunds: false,
            refunds_subscription_charges: false,
            cancel_at_period_end: true,
            mid_cycle_plan_change: false,
            is_merchant_of_record: false,
            pix_tax_id_policy: TaxIdPolicy::Optional,
            webhook_has_timestamp: false,
        }
    }

    async fn create_checkout(
        &self,
        _req: CreateCheckoutRequest,
    ) -> Result<CheckoutSession, BillingError> {
        Err(BillingError::UnsupportedCapability("probe"))
    }

    async fn cancel_subscription(
        &self,
        _req: CancelSubscriptionRequest,
    ) -> Result<CanonicalSubscription, BillingError> {
        Err(BillingError::UnsupportedCapability("probe"))
    }

    async fn verify_webhook(
        &self,
        _headers: &HeaderMap,
        raw_body: &[u8],
    ) -> Result<BillingWebhookEvent, WebhookError> {
        let payload: Value = serde_json::from_slice(raw_body)
            .map_err(|error| WebhookError::MalformedPayload(error.to_string()))?;
        let event_type = payload
            .get("event")
            .and_then(Value::as_str)
            .ok_or_else(|| WebhookError::MalformedPayload("missing event".to_owned()))?
            .to_owned();
        let entity_external_id = payload
            .pointer("/subscription/id")
            .and_then(Value::as_str)
            .map(str::to_owned);
        let entity_status = payload
            .pointer("/subscription/status")
            .and_then(Value::as_str)
            .map(str::to_owned);
        let provider_event_id = payload.get("id").and_then(Value::as_str).map(str::to_owned);
        Ok(BillingWebhookEvent::new(
            BillingProviderId::Woovi,
            BillingEnvironment::Sandbox,
            provider_event_id,
            event_type,
            entity_external_id,
            entity_status,
            None,
            raw_body,
        ))
    }

    async fn reconcile_payment(
        &self,
        _provider_payment_id: &str,
    ) -> Result<CanonicalPayment, BillingError> {
        Err(BillingError::UnsupportedCapability("probe"))
    }

    async fn reconcile_subscription(
        &self,
        provider_subscription_id: &str,
    ) -> Result<CanonicalSubscription, BillingError> {
        if provider_subscription_id != self.sub_id {
            return Err(BillingError::NotFound(provider_subscription_id.to_owned()));
        }
        Ok(CanonicalSubscription {
            provider: BillingProviderId::Woovi,
            environment: BillingEnvironment::Sandbox,
            provider_subscription_id: self.sub_id.clone(),
            provider_customer_id: Some("cus_woovi_pix_automatic".to_owned()),
            account_id: Some(self.account),
            plan_key: Some(self.plan_key.clone()),
            provider_price_id: Some("price_woovi_pix_automatic".to_owned()),
            status: SubscriptionStatus::Active,
            payment_method_kind: PaymentMethodKind::PixAutomatico,
            amount: Money::new(4990, CurrencyCode::BRL),
            interval: BillingInterval::Monthly,
            trial_ends_at: None,
            current_period_start: Some(iso_timestamp(self.now - 60)),
            current_period_end: Some(iso_timestamp(self.now + 30 * 86_400)),
            cancel_at_period_end: false,
            canceled_at: None,
            provider_updated_at: Some(iso_timestamp(self.now)),
            raw_status: Some("ACTIVE".to_owned()),
        })
    }
}

fn iso_timestamp(seconds: i64) -> IsoDateTime {
    IsoDateTime::parse_rfc3339(&rfc3339(seconds)).expect("valid rfc3339 timestamp")
}

#[tokio::test]
async fn scenario_20_pix_automatic_approved_reconciles_subscription_and_grants_entitlement() {
    let _guard = PG_LOCK.lock().await;
    let app = test_app();
    ensure_ready(&app).await;
    let account = AccountId::new();
    let sub_id = "sub_wave1a_pix_automatic_approved";
    let plan_key = "wave1a_pix_auto_plan";

    let mut registry = BillingProviderRegistry::new();
    registry.register(Arc::new(PixAutomaticProbeProvider {
        account,
        sub_id: sub_id.to_owned(),
        plan_key: plan_key.to_owned(),
        now: now_sec(),
    }));
    let config = (*app.resolve::<BillingConfig>().await).clone();
    let service = BillingService::new(registry, Arc::new(test_cipher()), config);
    let checker = PostgresEntitlementChecker::new();

    app.scope(async || {
        service
            .upsert_plan(plan_input(plan_key, &["pro_analytics"], false))
            .await
            .expect("upsert pix automatic plan");

        let body = serde_json::to_vec(&json!({
            "event": "PIX_AUTOMATIC_APPROVED",
            "id": "evt_wave1a_pix_automatic_approved",
            "subscription": {
                "id": sub_id,
                "status": "ACTIVE"
            }
        }))
        .expect("pix automatic approved event json");

        let outcome = service
            .ingest_and_reconcile_webhook(
                BillingProviderId::Woovi,
                BillingEnvironment::Sandbox,
                &HeaderMap::new(),
                &body,
            )
            .await
            .expect("PIX_AUTOMATIC_APPROVED webhook must reconcile");
        assert_eq!(outcome.event.event_type, "PIX_AUTOMATIC_APPROVED");
        let event_id = outcome.event_id.expect("webhook event row id");

        let admin = db::connection("admin").expect("admin connection");
        #[derive(Debug, db::FromRow)]
        struct WebhookStatusRow {
            status: String,
            account_id: Option<Uuid>,
            error: Option<String>,
        }
        let event_row = db::query!(
            admin,
            "SELECT status, account_id, error FROM billing_webhook_events WHERE id = {event_id}"
        )
        .select_one_as::<WebhookStatusRow>()
        .await
        .expect("webhook status query")
        .expect("webhook event row must exist");
        assert_eq!(
            event_row.status, "processed",
            "PIX_AUTOMATIC_APPROVED must be processed, not ignored: {:?}",
            event_row.error
        );
        assert_eq!(event_row.account_id, Some(account.as_uuid()));
        assert!(event_row.error.is_none(), "{:?}", event_row.error);

        let state = subscription_state(account, BillingProviderId::Woovi, sub_id)
            .await
            .expect("reconciled subscription row");
        assert_eq!(state.status, "active");
        assert_eq!(state.payment_method_kind, "pix_automatico");
        assert!(
            checker
                .has_entitlement(account, "pro_analytics")
                .await
                .expect("entitlement check")
        );
        assert_eq!(
            checker
                .active_entitlements(account)
                .await
                .expect("active entitlements"),
            vec!["pro_analytics".to_owned()]
        );
    })
    .await;
}

struct FailOnceProbeProvider {
    inner: PixAutomaticProbeProvider,
    fail_next: std::sync::atomic::AtomicBool,
}

#[async_trait]
impl BillingProvider for FailOnceProbeProvider {
    fn id(&self) -> BillingProviderId {
        self.inner.id()
    }

    fn environment(&self) -> BillingEnvironment {
        self.inner.environment()
    }

    fn capabilities(&self) -> ProviderCapabilities {
        self.inner.capabilities()
    }

    async fn create_checkout(
        &self,
        req: CreateCheckoutRequest,
    ) -> Result<CheckoutSession, BillingError> {
        self.inner.create_checkout(req).await
    }

    async fn cancel_subscription(
        &self,
        req: CancelSubscriptionRequest,
    ) -> Result<CanonicalSubscription, BillingError> {
        self.inner.cancel_subscription(req).await
    }

    async fn verify_webhook(
        &self,
        headers: &HeaderMap,
        raw_body: &[u8],
    ) -> Result<BillingWebhookEvent, WebhookError> {
        self.inner.verify_webhook(headers, raw_body).await
    }

    async fn reconcile_payment(
        &self,
        provider_payment_id: &str,
    ) -> Result<CanonicalPayment, BillingError> {
        self.inner.reconcile_payment(provider_payment_id).await
    }

    async fn reconcile_subscription(
        &self,
        provider_subscription_id: &str,
    ) -> Result<CanonicalSubscription, BillingError> {
        if self
            .fail_next
            .swap(false, std::sync::atomic::Ordering::SeqCst)
        {
            return Err(BillingError::Provider {
                status: Some(503),
                message: "transient 503".to_owned(),
            });
        }
        let mut sub = self
            .inner
            .reconcile_subscription(provider_subscription_id)
            .await?;
        // Use a dedicated customer/price id so this test never collides with scenario_20's account.
        sub.provider_customer_id = Some("cus_woovi_p4_f1_retry".to_owned());
        sub.provider_price_id = Some("price_woovi_p4_f1_retry".to_owned());
        Ok(sub)
    }
}

#[tokio::test]
async fn scenario_21_webhook_failed_retry_claim_and_attempts_preserved() {
    let _guard = PG_LOCK.lock().await;
    let app = test_app();
    ensure_ready(&app).await;
    let account = AccountId::new();
    let sub_id = "sub_p4_f1_retry_claim";
    let plan_key = "p4_f1_retry_plan";

    let mut registry = BillingProviderRegistry::new();
    registry.register(Arc::new(FailOnceProbeProvider {
        inner: PixAutomaticProbeProvider {
            account,
            sub_id: sub_id.to_owned(),
            plan_key: plan_key.to_owned(),
            now: now_sec(),
        },
        fail_next: std::sync::atomic::AtomicBool::new(true),
    }));
    let config = (*app.resolve::<BillingConfig>().await).clone();
    let service = BillingService::new(registry, Arc::new(test_cipher()), config);

    #[derive(Debug, db::FromRow)]
    struct WebhookAttemptRow {
        status: String,
        attempts: i32,
        error: Option<String>,
    }

    app.scope(async || {
        service
            .upsert_plan(plan_input(plan_key, &["pro_analytics"], false))
            .await
            .expect("upsert plan");

        let body = serde_json::to_vec(&json!({
            "event": "PIX_AUTOMATIC_APPROVED",
            "id": "evt_p4_f1_retry_claim",
            "subscription": {
                "id": sub_id,
                "status": "ACTIVE"
            }
        }))
        .expect("retry event json");

        let err = service
            .ingest_and_reconcile_webhook(
                BillingProviderId::Woovi,
                BillingEnvironment::Sandbox,
                &HeaderMap::new(),
                &body,
            )
            .await
            .expect_err("first transient failure must fail");
        assert!(err.to_string().contains("transient 503"), "{err}");

        let admin = db::connection("admin").expect("admin connection");
        let failed_id: Uuid = db::query!(
            admin,
            "SELECT id FROM billing_webhook_events \
             WHERE provider = 'woovi' AND provider_event_id = 'evt_p4_f1_retry_claim'"
        )
        .scalar::<Uuid>()
        .await
        .expect("query failed id")
        .expect("failed row exists");

        let row = db::query!(
            admin,
            "SELECT status, attempts, error FROM billing_webhook_events WHERE id = {failed_id}"
        )
        .select_one_as::<WebhookAttemptRow>()
        .await
        .expect("query failed row")
        .expect("failed row");
        assert_eq!(row.status, "failed");
        assert_eq!(row.attempts, 1);
        assert!(row.error.is_some());

        // Atomic retry claim on `failed` row must return duplicate=false and the original id.
        let retried = service
            .ingest_and_reconcile_webhook(
                BillingProviderId::Woovi,
                BillingEnvironment::Sandbox,
                &HeaderMap::new(),
                &body,
            )
            .await
            .expect("retry after recovery must succeed");
        assert!(!retried.duplicate);
        assert_eq!(retried.event_id, Some(failed_id));

        let row = db::query!(
            admin,
            "SELECT status, attempts, error FROM billing_webhook_events WHERE id = {failed_id}"
        )
        .select_one_as::<WebhookAttemptRow>()
        .await
        .expect("query processed row")
        .expect("processed row");
        assert_eq!(row.status, "processed");
        assert_eq!(row.attempts, 2);
        assert!(row.error.is_none());

        // Replay and direct reconcile on `processed` row must preserve attempts.
        let replay = service
            .ingest_and_reconcile_webhook(
                BillingProviderId::Woovi,
                BillingEnvironment::Sandbox,
                &HeaderMap::new(),
                &body,
            )
            .await
            .expect("processed replay must succeed");
        assert!(replay.duplicate);
        assert_eq!(replay.event_id, None);
        service
            .reconcile_webhook_event(failed_id)
            .await
            .expect("direct reconcile on processed row must no-op");

        let row = db::query!(
            admin,
            "SELECT status, attempts, error FROM billing_webhook_events WHERE id = {failed_id}"
        )
        .select_one_as::<WebhookAttemptRow>()
        .await
        .expect("query processed row after no-op")
        .expect("processed row");
        assert_eq!(row.status, "processed");
        assert_eq!(row.attempts, 2);
        assert!(row.error.is_none());

        // Direct reconcile on `ignored` row must also preserve attempts.
        let ignored_body = serde_json::to_vec(&json!({
            "event": "UNKNOWN_IGNORED_EVENT",
            "id": "evt_p4_f1_ignored_noop",
            "subscription": {
                "id": sub_id,
                "status": "ACTIVE"
            }
        }))
        .expect("ignored event json");
        let ignored = service
            .ingest_and_reconcile_webhook(
                BillingProviderId::Woovi,
                BillingEnvironment::Sandbox,
                &HeaderMap::new(),
                &ignored_body,
            )
            .await
            .expect("ignored event must succeed");
        let ignored_id = ignored.event_id.expect("ignored row id");
        let row = db::query!(
            admin,
            "SELECT status, attempts, error FROM billing_webhook_events WHERE id = {ignored_id}"
        )
        .select_one_as::<WebhookAttemptRow>()
        .await
        .expect("query ignored row")
        .expect("ignored row");
        assert_eq!(row.status, "ignored");
        assert_eq!(row.attempts, 1);
        assert!(row.error.is_none());

        service
            .reconcile_webhook_event(ignored_id)
            .await
            .expect("direct reconcile on ignored row must no-op");
        let row = db::query!(
            admin,
            "SELECT status, attempts, error FROM billing_webhook_events WHERE id = {ignored_id}"
        )
        .select_one_as::<WebhookAttemptRow>()
        .await
        .expect("query ignored row after no-op")
        .expect("ignored row");
        assert_eq!(row.status, "ignored");
        assert_eq!(row.attempts, 1);
        assert!(row.error.is_none());
    })
    .await;
}

// ---------------------------------------------------------------------------
// V1.2-PWYW: One-Time Pay What You Want pricing, $0 instant grant, paid flow
// ---------------------------------------------------------------------------

#[tokio::test]
async fn pwyw_migration_schema_and_check_constraints() {
    let _guard = PG_LOCK.lock().await;
    let app = test_app();
    ensure_ready(&app).await;
    let mock = MockApi::start(0).await;
    let service = build_service(
        &app,
        &mock,
        STRIPE_WEBHOOK_SECRET,
        ABACATE_WEBHOOK_SECRET,
        ABACATE_WEBHOOK_PUBLIC_KEY,
    )
    .await;

    app.scope(async || {
        let plan_id = service
            .upsert_plan(plan_input("pwyw_schema_plan", &["pwyw_ebook"], false))
            .await
            .expect("upsert schema plan");
        let admin = db::connection("admin").expect("admin connection");

        // Verify all 4 PWYW columns exist.
        let col_count = admin
            .query(
                "SELECT count(*) FROM information_schema.columns
                 WHERE table_schema = 'public'
                   AND table_name = 'billing_plan_prices'
                   AND column_name IN (
                       'pricing_mode',
                       'min_amount_minor',
                       'max_amount_minor',
                       'preset_amounts_minor'
                   )",
            )
            .scalar::<i64>()
            .await
            .expect("query columns")
            .unwrap_or(0);
        assert_eq!(col_count, 4, "all 4 PWYW columns must exist");

        let bad_cases = [
            ("non-one-time pwyw", "monthly", 4900, 0, Some(50000), "[]"),
            ("suggested below min", "one_time", 500, 1000, Some(5000), "[]"),
            ("suggested above max", "one_time", 6000, 1000, Some(5000), "[]"),
            ("max below min", "one_time", 1000, 2000, Some(1000), "[]"),
            ("presets not array", "one_time", 1000, 0, Some(5000), "{}"),
        ];
        for (label, interval, amount_minor, min_amount, max_amount, presets_json) in bad_cases {
            let row_id = Uuid::now_v7();
            let price_id = format!("price_bad_{row_id}");
            let interval_s = interval.to_owned();
            let presets_s = presets_json.to_owned();
            let res = db::query!(
                admin,
                "INSERT INTO billing_plan_prices (
                    id, billing_plan_id, provider, environment,
                    provider_product_id, provider_price_id, interval,
                    amount_minor, currency, pricing_mode,
                    min_amount_minor, max_amount_minor, preset_amounts_minor
                )
                VALUES (
                    {row_id}, {plan_id}, 'stripe', 'sandbox',
                    'prod_bad', {price_id}, {interval_s},
                    {amount_minor}, 'BRL', 'pay_what_you_want',
                    {min_amount}, {max_amount}, {presets_s}::jsonb
                )"
            )
            .statement()
            .await;
            assert!(res.is_err(), "{label}: DB CHECK constraint must reject row");
        }
    })
    .await;

    mock.stop().await;
}

#[tokio::test]
async fn pwyw_upsert_validation_and_list_active_plans() {
    let _guard = PG_LOCK.lock().await;
    let app = test_app();
    ensure_ready(&app).await;
    let mock = MockApi::start(0).await;
    let service = build_service(
        &app,
        &mock,
        STRIPE_WEBHOOK_SECRET,
        ABACATE_WEBHOOK_SECRET,
        ABACATE_WEBHOOK_PUBLIC_KEY,
    )
    .await;

    app.scope(async || {
        let plan_id = service
            .upsert_plan(plan_input("pwyw_catalog_plan", &["ebook_access"], false))
            .await
            .expect("upsert pwyw catalog plan");

        let invalid_inputs = [
            (
                "monthly pwyw",
                UpsertPlanPriceInput {
                    billing_plan_id: plan_id,
                    provider: BillingProviderId::Stripe,
                    environment: BillingEnvironment::Sandbox,
                    provider_product_id: "prod_pwyw".to_owned(),
                    provider_price_id: "price_pwyw_bad_monthly".to_owned(),
                    interval: BillingInterval::Monthly,
                    amount: Money::new(4900, CurrencyCode::BRL),
                    pricing_mode: PricingMode::PayWhatYouWant,
                    min_amount_minor: 0,
                    max_amount_minor: Some(50000),
                    preset_amounts_minor: vec![0, 2500, 4900],
                    active: true,
                    metadata: json!({}),
                },
            ),
            (
                "suggested below min",
                UpsertPlanPriceInput {
                    billing_plan_id: plan_id,
                    provider: BillingProviderId::Stripe,
                    environment: BillingEnvironment::Sandbox,
                    provider_product_id: "prod_pwyw".to_owned(),
                    provider_price_id: "price_pwyw_bad_min".to_owned(),
                    interval: BillingInterval::OneTime,
                    amount: Money::new(500, CurrencyCode::BRL),
                    pricing_mode: PricingMode::PayWhatYouWant,
                    min_amount_minor: 1000,
                    max_amount_minor: Some(5000),
                    preset_amounts_minor: vec![1000],
                    active: true,
                    metadata: json!({}),
                },
            ),
            (
                "suggested above max",
                UpsertPlanPriceInput {
                    billing_plan_id: plan_id,
                    provider: BillingProviderId::Stripe,
                    environment: BillingEnvironment::Sandbox,
                    provider_product_id: "prod_pwyw".to_owned(),
                    provider_price_id: "price_pwyw_bad_max".to_owned(),
                    interval: BillingInterval::OneTime,
                    amount: Money::new(6000, CurrencyCode::BRL),
                    pricing_mode: PricingMode::PayWhatYouWant,
                    min_amount_minor: 0,
                    max_amount_minor: Some(5000),
                    preset_amounts_minor: vec![1000],
                    active: true,
                    metadata: json!({}),
                },
            ),
            (
                "max below min",
                UpsertPlanPriceInput {
                    billing_plan_id: plan_id,
                    provider: BillingProviderId::Stripe,
                    environment: BillingEnvironment::Sandbox,
                    provider_product_id: "prod_pwyw".to_owned(),
                    provider_price_id: "price_pwyw_bad_bounds".to_owned(),
                    interval: BillingInterval::OneTime,
                    amount: Money::new(1000, CurrencyCode::BRL),
                    pricing_mode: PricingMode::PayWhatYouWant,
                    min_amount_minor: 2000,
                    max_amount_minor: Some(1000),
                    preset_amounts_minor: vec![],
                    active: true,
                    metadata: json!({}),
                },
            ),
            (
                "negative preset",
                UpsertPlanPriceInput {
                    billing_plan_id: plan_id,
                    provider: BillingProviderId::Stripe,
                    environment: BillingEnvironment::Sandbox,
                    provider_product_id: "prod_pwyw".to_owned(),
                    provider_price_id: "price_pwyw_bad_preset".to_owned(),
                    interval: BillingInterval::OneTime,
                    amount: Money::new(4900, CurrencyCode::BRL),
                    pricing_mode: PricingMode::PayWhatYouWant,
                    min_amount_minor: 0,
                    max_amount_minor: Some(50000),
                    preset_amounts_minor: vec![-100],
                    active: true,
                    metadata: json!({}),
                },
            ),
        ];

        for (label, input) in invalid_inputs {
            let err = service.upsert_plan_price(input).await.expect_err(label);
            assert!(
                matches!(err, BillingServiceError::InvalidRequest(_)),
                "{label}: expected InvalidRequest, got {err:?}"
            );
        }

        service
            .upsert_plan_price(UpsertPlanPriceInput {
                billing_plan_id: plan_id,
                provider: BillingProviderId::Stripe,
                environment: BillingEnvironment::Sandbox,
                provider_product_id: "prod_pwyw_ok".to_owned(),
                provider_price_id: "price_pwyw_catalog_ok".to_owned(),
                interval: BillingInterval::OneTime,
                amount: Money::new(4900, CurrencyCode::BRL),
                pricing_mode: PricingMode::PayWhatYouWant,
                min_amount_minor: 0,
                max_amount_minor: Some(50000),
                preset_amounts_minor: vec![0, 2500, 4900, 10000],
                active: true,
                metadata: json!({}),
            })
            .await
            .expect("upsert valid pwyw price");

        let plans = service.list_active_plans().await.expect("list active plans");
        let plan = plans
            .iter()
            .find(|p| p.plan_key == "pwyw_catalog_plan")
            .expect("pwyw plan");
        let price = plan
            .prices
            .iter()
            .find(|p| p.provider_price_id == "price_pwyw_catalog_ok")
            .expect("pwyw price");
        assert_eq!(price.pricing_mode, PricingModeDto::PayWhatYouWant);
        assert_eq!(price.amount, Money::new(4900, CurrencyCode::BRL));
        assert_eq!(price.min_amount_minor, 0);
        assert_eq!(price.max_amount_minor, Some(50000));
        assert_eq!(price.preset_amounts_minor, vec![0, 2500, 4900, 10000]);
    })
    .await;

    mock.stop().await;
}

#[tokio::test]
async fn pwyw_zero_instant_free_checkout_rls_idempotency_and_customer_preservation() {
    #[derive(Debug, db::FromRow)]
    struct ZeroPayRow {
        id: Uuid,
        provider_payment_id: String,
        status: String,
        amount_minor: i64,
        refunded_minor: i64,
        paid_at: Option<jiff::Timestamp>,
        raw_status: Option<String>,
    }

    #[derive(Debug, db::FromRow)]
    struct EntMetaRow {
        source_type: String,
        source_id: Option<Uuid>,
        metadata: serde_json::Value,
    }

    #[derive(Debug, db::FromRow)]
    struct CustRow {
        provider_customer_id: String,
        billing_email: String,
    }

    let _guard = PG_LOCK.lock().await;
    let app = test_app();
    ensure_ready(&app).await;
    let mock = MockApi::start(0).await;
    let service = build_service(
        &app,
        &mock,
        STRIPE_WEBHOOK_SECRET,
        ABACATE_WEBHOOK_SECRET,
        ABACATE_WEBHOOK_PUBLIC_KEY,
    )
    .await;
    let account_a = AccountId::new();
    let account_b = AccountId::new();
    let account_c = AccountId::new();
    let checker = PostgresEntitlementChecker::new();

    app.scope(async || {
        let plan_id = service
            .upsert_plan(plan_input(
                "pwyw_zero_plan",
                &["pwyw_zero_feature"],
                false,
            ))
            .await
            .expect("upsert pwyw zero plan");

        // Register PWYW price under Polar (deliberately unregistered in `build_service`).
        service
            .upsert_plan_price(UpsertPlanPriceInput {
                billing_plan_id: plan_id,
                provider: BillingProviderId::Polar,
                environment: BillingEnvironment::Sandbox,
                provider_product_id: "prod_pwyw_polar".to_owned(),
                provider_price_id: "price_pwyw_polar_zero".to_owned(),
                interval: BillingInterval::OneTime,
                amount: Money::new(4900, CurrencyCode::BRL),
                pricing_mode: PricingMode::PayWhatYouWant,
                min_amount_minor: 0,
                max_amount_minor: Some(50000),
                preset_amounts_minor: vec![0, 2500, 4900],
                active: true,
                metadata: json!({}),
            })
            .await
            .expect("upsert polar pwyw price");

        // 1. $0 checkout works with unregistered provider, PaymentMethodKind::Other, no payer/CPF.
        let cid = format!("pwyw_zero_cid_{}", Uuid::now_v7());
        let mut req_a = checkout_request(
            account_a,
            "pwyw_zero_plan",
            BillingInterval::OneTime,
            0,
            PaymentMethodKind::Other,
            None,
        );
        req_a.provider_price_id = "price_pwyw_polar_zero".to_owned();
        req_a.correlation_id = Some(cid.clone());
        let expected_success_url = req_a.success_url.clone();

        let session_a1 = service
            .create_checkout(BillingProviderId::Polar, BillingEnvironment::Sandbox, req_a.clone())
            .await
            .expect("$0 pwyw checkout must succeed without registered provider");
        assert_eq!(session_a1.raw_status.as_deref(), Some("pwyw_zero"));
        assert!(session_a1.external_id.starts_with("pwyw_zero:"));
        assert_eq!(session_a1.amount, Money::new(0, CurrencyCode::BRL));
        assert_eq!(session_a1.url, expected_success_url);
        assert!(
            mock.request_paths().is_empty(),
            "$0 PWYW must make zero outbound PSP requests"
        );

        // Verify atomic payment + entitlement rows.
        let admin = db::connection("admin").expect("admin connection");
        let a_uuid = account_a.as_uuid();
        let pay_row = db::query!(
            admin,
            "SELECT id, provider_payment_id, status, amount_minor, refunded_minor, paid_at, raw_status
             FROM billing_payments
             WHERE account_id = {a_uuid} AND provider = 'polar' AND environment = 'sandbox'
             LIMIT 1"
        )
        .select_one_as::<ZeroPayRow>()
        .await
        .expect("query zero payment")
        .expect("zero payment row");
        assert_eq!(pay_row.provider_payment_id, session_a1.external_id);
        assert_eq!(pay_row.status, "succeeded");
        assert_eq!(pay_row.amount_minor, 0);
        assert_eq!(pay_row.refunded_minor, 0);
        assert!(pay_row.paid_at.is_some());
        assert_eq!(pay_row.raw_status.as_deref(), Some("pwyw_zero"));

        let ent_row = db::query!(
            admin,
            "SELECT source_type, source_id, metadata
             FROM account_entitlements
             WHERE account_id = {a_uuid} AND feature_key = 'pwyw_zero_feature'
             LIMIT 1"
        )
        .select_one_as::<EntMetaRow>()
        .await
        .expect("query entitlement")
        .expect("entitlement row");
        assert_eq!(ent_row.source_type, "one_time_payment");
        assert_eq!(ent_row.source_id, Some(pay_row.id));
        assert_eq!(ent_row.metadata["pricing_mode"], "pay_what_you_want");
        assert_eq!(ent_row.metadata["amount_minor"], 0);
        assert!(
            checker
                .has_entitlement(account_a, "pwyw_zero_feature")
                .await
                .expect("check entitlement a")
        );

        // 2. RLS isolation: Account B sees 0 payments and 0 entitlements for Account A.
        let b_visible_payments = with_tenant_tx(account_b, async move |tx| {
            db::query!(
                tx,
                "SELECT count(*) FROM billing_payments WHERE provider = 'polar'"
            )
            .scalar::<i64>()
            .await
        })
        .await
        .expect("rls payment query")
        .unwrap_or(-1);
        assert_eq!(b_visible_payments, 0);
        assert!(
            !checker
                .has_entitlement(account_b, "pwyw_zero_feature")
                .await
                .expect("check entitlement b")
        );

        // 3. Same-account correlation_id idempotency.
        let session_a2 = service
            .create_checkout(
                BillingProviderId::Polar,
                BillingEnvironment::Sandbox,
                req_a.clone(),
            )
            .await
            .expect("idempotent replay must succeed");
        assert_eq!(session_a2.external_id, session_a1.external_id);
        let a_payment_count = db::query!(
            admin,
            "SELECT count(*) FROM billing_payments WHERE account_id = {a_uuid}"
        )
        .scalar::<i64>()
        .await
        .expect("count account a payments")
        .unwrap_or(0);
        assert_eq!(a_payment_count, 1);
        assert!(
            checker
                .has_entitlement(account_a, "pwyw_zero_feature")
                .await
                .expect("entitlement still active")
        );

        // 3b. Same-account correlation_id reuse with a different plan fails closed.
        let other_plan_id = service
            .upsert_plan(plan_input(
                "pwyw_zero_plan_other",
                &["pwyw_zero_other_feature"],
                false,
            ))
            .await
            .expect("upsert second pwyw zero plan");
        service
            .upsert_plan_price(UpsertPlanPriceInput {
                billing_plan_id: other_plan_id,
                provider: BillingProviderId::Polar,
                environment: BillingEnvironment::Sandbox,
                provider_product_id: "prod_pwyw_zero_other".to_owned(),
                provider_price_id: "price_pwyw_polar_zero_other".to_owned(),
                interval: BillingInterval::OneTime,
                amount: Money::new(2900, CurrencyCode::BRL),
                pricing_mode: PricingMode::PayWhatYouWant,
                min_amount_minor: 0,
                max_amount_minor: None,
                preset_amounts_minor: vec![0, 2900],
                active: true,
                metadata: json!({}),
            })
            .await
            .expect("upsert second pwyw zero price");
        let mut mismatch_req = checkout_request(
            account_a,
            "pwyw_zero_plan_other",
            BillingInterval::OneTime,
            0,
            PaymentMethodKind::Other,
            None,
        );
        mismatch_req.provider_price_id = "price_pwyw_polar_zero_other".to_owned();
        mismatch_req.correlation_id = Some(cid.clone());
        let mismatch_err = service
            .create_checkout(
                BillingProviderId::Polar,
                BillingEnvironment::Sandbox,
                mismatch_req,
            )
            .await
            .expect_err("same-account correlation_id reuse with different plan must fail closed");
        assert!(
            matches!(mismatch_err, BillingServiceError::InvalidRequest(_)),
            "expected InvalidRequest, got {mismatch_err:?}"
        );

        // 3c. Replaying a correlation_id after explicit revocation never resurrects the entitlement.
        db::query!(
            admin,
            "UPDATE account_entitlements
             SET revoked_at = now()
             WHERE account_id = {a_uuid} AND feature_key = 'pwyw_zero_feature'"
        )
        .statement()
        .await
        .expect("revoke entitlement");
        assert!(
            !checker
                .has_entitlement(account_a, "pwyw_zero_feature")
                .await
                .expect("entitlement revoked")
        );
        let replay_after_revoke = service
            .create_checkout(BillingProviderId::Polar, BillingEnvironment::Sandbox, req_a)
            .await
            .expect("idempotent replay after revoke still returns payment");
        assert_eq!(replay_after_revoke.external_id, session_a1.external_id);
        assert!(
            !checker
                .has_entitlement(account_a, "pwyw_zero_feature")
                .await
                .expect("replay must not un-revoke entitlement")
        );

        // 4. Cross-account correlation_id collision fails closed and leaves 0 rows for Account B.
        let mut req_b = checkout_request(
            account_b,
            "pwyw_zero_plan",
            BillingInterval::OneTime,
            0,
            PaymentMethodKind::Other,
            None,
        );
        req_b.provider_price_id = "price_pwyw_polar_zero".to_owned();
        req_b.correlation_id = Some(cid);
        let collision_err = service
            .create_checkout(BillingProviderId::Polar, BillingEnvironment::Sandbox, req_b)
            .await
            .expect_err("cross-account correlation_id collision must fail closed");
        assert!(
            matches!(collision_err, BillingServiceError::InvalidRequest(_)),
            "expected InvalidRequest, got {collision_err:?}"
        );
        let b_uuid = account_b.as_uuid();
        let b_payments = db::query!(
            admin,
            "SELECT count(*) FROM billing_payments WHERE account_id = {b_uuid}"
        )
        .scalar::<i64>()
        .await
        .expect("count account b payments")
        .unwrap_or(-1);
        assert_eq!(b_payments, 0);
        assert_eq!(count_entitlements_for_account(account_b).await, 0);

        // 5. Existing real provider_customer_id and non-empty billing_email are preserved.
        service
            .upsert_customer(UpsertCustomerInput {
                account_id: account_c,
                provider: BillingProviderId::Polar,
                environment: BillingEnvironment::Sandbox,
                provider_customer_id: "cus_real_123".to_owned(),
                payer: basic_payer("real@example.test"),
                billing_address: None,
                provider_metadata: json!({}),
            })
            .await
            .expect("seed real customer");
        let mut req_c = checkout_request(
            account_c,
            "pwyw_zero_plan",
            BillingInterval::OneTime,
            0,
            PaymentMethodKind::Other,
            None,
        );
        req_c.provider_price_id = "price_pwyw_polar_zero".to_owned();
        service
            .create_checkout(BillingProviderId::Polar, BillingEnvironment::Sandbox, req_c)
            .await
            .expect("$0 pwyw checkout for existing customer");
        let c_uuid = account_c.as_uuid();
        let cust_row = db::query!(
            admin,
            "SELECT provider_customer_id, billing_email
             FROM billing_customers
             WHERE account_id = {c_uuid} AND provider = 'polar' AND environment = 'sandbox'
             LIMIT 1"
        )
        .select_one_as::<CustRow>()
        .await
        .expect("query customer c")
        .expect("customer c row");
        assert_eq!(cust_row.provider_customer_id, "cus_real_123");
        assert_eq!(cust_row.billing_email, "real@example.test");
    })
    .await;

    mock.stop().await;
}

#[tokio::test]
async fn pwyw_paid_checkout_forwards_amount_and_metadata_and_enforces_bounds_and_floors() {
    let _guard = PG_LOCK.lock().await;
    let app = test_app();
    ensure_ready(&app).await;
    let mock = MockApi::start(0).await;
    let service = build_service(
        &app,
        &mock,
        STRIPE_WEBHOOK_SECRET,
        ABACATE_WEBHOOK_SECRET,
        ABACATE_WEBHOOK_PUBLIC_KEY,
    )
    .await;
    let account = AccountId::new();
    let checker = PostgresEntitlementChecker::new();

    app.scope(async || {
        let plan_id = service
            .upsert_plan(plan_input("pwyw_paid_plan", &["pwyw_paid_feature"], false))
            .await
            .expect("upsert pwyw paid plan");

        service
            .upsert_plan_price(UpsertPlanPriceInput {
                billing_plan_id: plan_id,
                provider: BillingProviderId::Stripe,
                environment: BillingEnvironment::Sandbox,
                provider_product_id: "prod_pwyw_stripe".to_owned(),
                provider_price_id: "price_pwyw_brl".to_owned(),
                interval: BillingInterval::OneTime,
                amount: Money::new(4900, CurrencyCode::BRL),
                pricing_mode: PricingMode::PayWhatYouWant,
                min_amount_minor: 0,
                max_amount_minor: Some(50000),
                preset_amounts_minor: vec![0, 2500, 4900],
                active: true,
                metadata: json!({}),
            })
            .await
            .expect("upsert stripe brl pwyw price");

        service
            .upsert_plan_price(UpsertPlanPriceInput {
                billing_plan_id: plan_id,
                provider: BillingProviderId::Stripe,
                environment: BillingEnvironment::Sandbox,
                provider_product_id: "prod_pwyw_stripe_min".to_owned(),
                provider_price_id: "price_pwyw_brl_min".to_owned(),
                interval: BillingInterval::OneTime,
                amount: Money::new(4900, CurrencyCode::BRL),
                pricing_mode: PricingMode::PayWhatYouWant,
                min_amount_minor: 1000,
                max_amount_minor: Some(50000),
                preset_amounts_minor: vec![1000, 4900],
                active: true,
                metadata: json!({}),
            })
            .await
            .expect("upsert stripe brl min pwyw price");

        service
            .upsert_plan_price(UpsertPlanPriceInput {
                billing_plan_id: plan_id,
                provider: BillingProviderId::Stripe,
                environment: BillingEnvironment::Sandbox,
                provider_product_id: "prod_pwyw_usd".to_owned(),
                provider_price_id: "price_pwyw_usd".to_owned(),
                interval: BillingInterval::OneTime,
                amount: Money::new(1000, CurrencyCode::USD),
                pricing_mode: PricingMode::PayWhatYouWant,
                min_amount_minor: 0,
                max_amount_minor: Some(50000),
                preset_amounts_minor: vec![0, 1000],
                active: true,
                metadata: json!({}),
            })
            .await
            .expect("upsert stripe usd pwyw price");

        service
            .upsert_plan_price(UpsertPlanPriceInput {
                billing_plan_id: plan_id,
                provider: BillingProviderId::AbacatePay,
                environment: BillingEnvironment::Sandbox,
                provider_product_id: "prod_pwyw_ab".to_owned(),
                provider_price_id: "price_pwyw_ab_brl".to_owned(),
                interval: BillingInterval::OneTime,
                amount: Money::new(4900, CurrencyCode::BRL),
                pricing_mode: PricingMode::PayWhatYouWant,
                min_amount_minor: 0,
                max_amount_minor: Some(50000),
                preset_amounts_minor: vec![0, 4900],
                active: true,
                metadata: json!({}),
            })
            .await
            .expect("upsert abacate pwyw price");

        // Reject < min, > max, < 100 BRL floor, < 50 USD floor, missing tax_id on AbacatePay Pix.
        let mut below_min = checkout_request(
            account,
            "pwyw_paid_plan",
            BillingInterval::OneTime,
            500,
            PaymentMethodKind::Card,
            None,
        );
        below_min.provider_price_id = "price_pwyw_brl_min".to_owned();

        let mut above_max = checkout_request(
            account,
            "pwyw_paid_plan",
            BillingInterval::OneTime,
            60000,
            PaymentMethodKind::Card,
            None,
        );
        above_max.provider_price_id = "price_pwyw_brl".to_owned();

        let mut below_brl_floor = checkout_request(
            account,
            "pwyw_paid_plan",
            BillingInterval::OneTime,
            50,
            PaymentMethodKind::Card,
            None,
        );
        below_brl_floor.provider_price_id = "price_pwyw_brl".to_owned();

        let mut below_usd_floor = checkout_request(
            account,
            "pwyw_paid_plan",
            BillingInterval::OneTime,
            25,
            PaymentMethodKind::Card,
            None,
        );
        below_usd_floor.provider_price_id = "price_pwyw_usd".to_owned();
        below_usd_floor.amount = Money::new(25, CurrencyCode::USD);

        let mut abacate_no_tax = checkout_request(
            account,
            "pwyw_paid_plan",
            BillingInterval::OneTime,
            2500,
            PaymentMethodKind::PixManual,
            Some(basic_payer("notax@example.test")),
        );
        abacate_no_tax.provider_price_id = "price_pwyw_ab_brl".to_owned();

        for (label, provider, req) in [
            ("below min", BillingProviderId::Stripe, below_min),
            ("above max", BillingProviderId::Stripe, above_max),
            ("below BRL floor", BillingProviderId::Stripe, below_brl_floor),
            ("below USD floor", BillingProviderId::Stripe, below_usd_floor),
            (
                "missing tax_id on AbacatePay Pix",
                BillingProviderId::AbacatePay,
                abacate_no_tax,
            ),
        ] {
            let err = service
                .create_checkout(provider, BillingEnvironment::Sandbox, req)
                .await
                .expect_err(label);
            assert!(
                matches!(err, BillingServiceError::InvalidRequest(_)),
                "{label}: expected InvalidRequest, got {err:?}"
            );
        }
        assert!(
            mock.request_paths().is_empty(),
            "rejected PWYW checkouts must not call PSP"
        );

        // Paid PWYW checkout (2500 BRL on suggested 4900).
        let session_id = "cs_pwyw_paid_2500";
        mock.set(
            "POST",
            "/v1/checkout/sessions",
            json!({
                "id": session_id,
                "url": "https://stripe.test/cs_pwyw_paid_2500",
                "amount_total": 2500,
                "currency": "BRL",
                "status": "open",
                "expires_at": now_sec() + 3600,
            }),
        );
        let mut paid_req = checkout_request(
            account,
            "pwyw_paid_plan",
            BillingInterval::OneTime,
            2500,
            PaymentMethodKind::Card,
            Some(basic_payer("payer@example.test")),
        );
        paid_req.provider_price_id = "price_pwyw_brl".to_owned();
        paid_req.metadata.insert(
            "public_lead_id".to_owned(),
            "01950000-0000-7000-8000-000000000099".to_owned(),
        );
        paid_req.metadata.insert(
            "Public_Lead_Id".to_owned(),
            "01950000-0000-7000-8000-000000000098".to_owned(),
        );
        paid_req
            .metadata
            .insert("utm_source".to_owned(), "tenant_checkout".to_owned());
        let session = service
            .create_checkout(
                BillingProviderId::Stripe,
                BillingEnvironment::Sandbox,
                paid_req,
            )
            .await
            .expect("paid pwyw checkout");
        assert_eq!(session.external_id, session_id);

        // Verify mock Stripe received exact custom amount and PWYW metadata,
        // and never received smuggled `public_lead_id` keys.
        let recorded = mock.recorded_requests();
        assert_eq!(recorded.len(), 1);
        let body = &recorded[0].body;
        assert!(body.contains("2500"), "expected custom amount in body: {body}");
        assert!(
            body.contains("pay_what_you_want"),
            "expected pricing_mode=pay_what_you_want in body: {body}"
        );
        assert!(
            body.contains("suggested_amount_minor") && body.contains("4900"),
            "expected suggested_amount_minor=4900 in body: {body}"
        );
        assert!(
            body.contains("utm_source") && body.contains("tenant_checkout"),
            "expected non-reserved metadata preserved: {body}"
        );
        assert!(
            !body.to_ascii_lowercase().contains("public_lead_id"),
            "tenant create_checkout must strip public_lead_id metadata: {body}"
        );

        // Verify pending payment row with amount_minor = 2500 and ZERO entitlements before webhook.
        #[derive(Debug, db::FromRow)]
        struct PaidPayRow {
            status: String,
            amount_minor: i64,
        }
        let admin = db::connection("admin").expect("admin connection");
        let acc_uuid = account.as_uuid();
        let paid_row = db::query!(
            admin,
            "SELECT status, amount_minor
             FROM billing_payments
             WHERE account_id = {acc_uuid}
               AND provider = 'stripe'
               AND provider_payment_id = {session_id}
             LIMIT 1"
        )
        .select_one_as::<PaidPayRow>()
        .await
        .expect("query paid pwyw payment")
        .expect("paid pwyw payment row");
        assert_eq!(paid_row.status, "pending");
        assert_eq!(paid_row.amount_minor, 2500);
        assert_eq!(count_entitlements_for_account(account).await, 0);
        assert!(
            !checker
                .has_entitlement(account, "pwyw_paid_feature")
                .await
                .expect("no entitlement before webhook")
        );

        // Reconcile verified Stripe webhook -> grants entitlement.
        let ts = now_sec();
        let paid_payload = stripe_checkout_paid_payload(
            session_id,
            &format!("pending_customer:{}:stripe:sandbox", account.as_uuid()),
            account,
            2500,
            0,
            ts,
        );
        mock.set(
            "GET",
            &format!("/v1/checkout/sessions/{session_id}"),
            paid_payload.clone(),
        );
        let body = stripe_event(
            "evt_pwyw_paid_2500",
            "checkout.session.completed",
            false,
            ts,
            paid_payload,
        );
        let headers = stripe_headers(STRIPE_WEBHOOK_SECRET, ts, &body);
        service
            .ingest_and_reconcile_webhook(
                BillingProviderId::Stripe,
                BillingEnvironment::Sandbox,
                &headers,
                &body,
            )
            .await
            .expect("reconcile paid pwyw webhook");

        let state_after = payment_state(account, BillingProviderId::Stripe, session_id)
            .await
            .expect("payment state after webhook");
        assert_eq!(state_after.status, "succeeded");
        assert!(
            checker
                .has_entitlement(account, "pwyw_paid_feature")
                .await
                .expect("entitlement granted after webhook")
        );
    })
    .await;

    mock.stop().await;
}

#[tokio::test]
async fn pwyw_fixed_plan_regression_rejects_zero_and_wrong_amount() {
    let _guard = PG_LOCK.lock().await;
    let app = test_app();
    ensure_ready(&app).await;
    let mock = MockApi::start(0).await;
    let service = build_service(
        &app,
        &mock,
        STRIPE_WEBHOOK_SECRET,
        ABACATE_WEBHOOK_SECRET,
        ABACATE_WEBHOOK_PUBLIC_KEY,
    )
    .await;
    let account = AccountId::new();

    app.scope(async || {
        service
            .upsert_plan(plan_input("fixed_reg_plan", &["fixed_feature"], false))
            .await
            .expect("upsert fixed plan");
        seed_catalog_price(
            &service,
            "fixed_reg_plan",
            BillingProviderId::Stripe,
            BillingInterval::OneTime,
            4900,
        )
        .await;

        let zero_err = service
            .create_checkout(
                BillingProviderId::Stripe,
                BillingEnvironment::Sandbox,
                checkout_request(
                    account,
                    "fixed_reg_plan",
                    BillingInterval::OneTime,
                    0,
                    PaymentMethodKind::Card,
                    None,
                ),
            )
            .await
            .expect_err("fixed paid plan must reject $0");
        assert!(matches!(zero_err, BillingServiceError::InvalidRequest(_)));

        let wrong_err = service
            .create_checkout(
                BillingProviderId::Stripe,
                BillingEnvironment::Sandbox,
                checkout_request(
                    account,
                    "fixed_reg_plan",
                    BillingInterval::OneTime,
                    2500,
                    PaymentMethodKind::Card,
                    None,
                ),
            )
            .await
            .expect_err("fixed paid plan must reject wrong amount");
        assert!(matches!(wrong_err, BillingServiceError::InvalidRequest(_)));

        assert_eq!(count_entitlements_for_account(account).await, 0);
        assert!(mock.request_paths().is_empty());

        // Fixed-plan checkout strips spoofed PWYW metadata keys before dispatching to Stripe.
        mock.set(
            "POST",
            "/v1/checkout/sessions",
            json!({
                "id": "cs_fixed_no_spoof",
                "url": "https://stripe.test/cs_fixed_no_spoof",
                "amount_total": 4900,
                "currency": "BRL",
                "status": "open",
                "expires_at": now_sec() + 3600,
            }),
        );
        let mut spoofed_req = checkout_request(
            account,
            "fixed_reg_plan",
            BillingInterval::OneTime,
            4900,
            PaymentMethodKind::Card,
            None,
        );
        spoofed_req.provider_price_id = "price_fixed_reg_plan_stripe_one_time_4900".to_owned();
        spoofed_req
            .metadata
            .insert("pricing_mode".to_owned(), "pay_what_you_want".to_owned());
        spoofed_req
            .metadata
            .insert("suggested_amount_minor".to_owned(), "1".to_owned());
        let session = service
            .create_checkout(
                BillingProviderId::Stripe,
                BillingEnvironment::Sandbox,
                spoofed_req,
            )
            .await
            .expect("fixed checkout strips spoofed PWYW metadata");
        assert_eq!(session.external_id, "cs_fixed_no_spoof");
        let recorded = mock.recorded_requests();
        assert_eq!(recorded.len(), 1);
        let body = &recorded[0].body;
        assert!(
            body.contains("line_items%5B0%5D%5Bprice%5D=")
                || body.contains("line_items[0][price]="),
            "fixed checkout must keep catalog price_id: {body}"
        );
        assert!(
            !body.contains("price_data"),
            "fixed checkout must not use inline price_data: {body}"
        );
        assert!(
            !body.contains("pay_what_you_want"),
            "fixed checkout must strip spoofed pricing_mode: {body}"
        );
        assert!(
            !body.contains("suggested_amount_minor"),
            "fixed checkout must strip spoofed suggested_amount_minor: {body}"
        );
        assert_eq!(count_entitlements_for_account(account).await, 0);
    })
    .await;

    mock.stop().await;
}

// ---------------------------------------------------------------------------
// Public (guest) PWYW checkout & billing_public_leads RLS tests
// ---------------------------------------------------------------------------

#[derive(Debug)]
struct PublicInertia;

impl laravel::inertia::Middleware for PublicInertia {}

fn public_test_app(service: BillingService) -> Application {
    Application::configure()
        .replace_env(Env::default())
        .with_config(|config, _| {
            config.cache.default = "memory".into();
            config.queue.default = "sync".into();
            config.database.default = "app".into();
            config
                .database
                .add_connection("app", ConnectionConfig::new(app_db_url()).max_connections(4));
            config
                .database
                .add_connection("admin", ConnectionConfig::new(admin_db_url()));
            config
                .database
                .add_connection("superuser", ConnectionConfig::new(super_db_url()));
        })
        .with_middleware(|middleware, _| {
            middleware.append(laravel::inertia::middleware(PublicInertia));
        })
        .with_providers(|providers| {
            providers.add(BillingServiceProvider);
            providers.add(KitCoreServiceProvider);
        })
        .with_services(move |services| {
            services.instance(service);
        })
        .with_routing(|routing, _| {
            routing.routes(register_public_billing_routes);
        })
        .create()
}

fn header_str<'a>(headers: &'a axum::http::HeaderMap, name: &str) -> Option<&'a str> {
    headers.get(name).and_then(|v| v.to_str().ok())
}

#[tokio::test]
async fn public_pwyw_leads_migration_rls_and_isolation() {
    let _guard = PG_LOCK.lock().await;
    let app = test_app();
    ensure_ready(&app).await;

    app.scope(async || {
        let su = db::connection("superuser").expect("superuser connection");
        let admin = db::connection("admin").expect("admin connection");

        let rls = admin
            .query(
                "SELECT c.relname, c.relrowsecurity, c.relforcerowsecurity
                 FROM pg_class c
                 JOIN pg_namespace n ON n.oid = c.relnamespace
                 WHERE n.nspname = 'public'
                   AND c.relname = 'billing_public_leads'",
            )
            .select_one_as::<RlsMetadataRow>()
            .await
            .expect("query billing_public_leads rls")
            .expect("billing_public_leads must exist");
        assert!(rls.relrowsecurity, "ENABLE ROW LEVEL SECURITY required");
        assert!(rls.relforcerowsecurity, "FORCE ROW LEVEL SECURITY required");

        for fn_name in [
            "billing_find_public_lead_for_webhook",
            "billing_reconcile_public_lead",
        ] {
            let fn_name_q = fn_name.to_owned();
            let secdef = db::query!(
                su,
                "SELECT p.prosecdef
                 FROM pg_proc p
                 JOIN pg_namespace n ON n.oid = p.pronamespace
                 WHERE n.nspname = 'public'
                   AND p.proname = {fn_name_q}"
            )
            .scalar::<bool>()
            .await
            .expect("query secdef")
            .unwrap_or(false);
            assert!(secdef, "{fn_name} must be SECURITY DEFINER");

            let proconfig = db::query!(
                su,
                "SELECT array_to_string(p.proconfig, ';')
                 FROM pg_proc p
                 JOIN pg_namespace n ON n.oid = p.pronamespace
                 WHERE n.nspname = 'public'
                   AND p.proname = {fn_name_q}"
            )
            .scalar::<Option<String>>()
            .await
            .expect("query proconfig")
            .flatten()
            .unwrap_or_default();
            assert!(
                proconfig.contains("search_path=pg_catalog, public, pg_temp"),
                "{fn_name} must pin search_path=pg_catalog, public, pg_temp, got: {proconfig}"
            );
        }

        let public_exec_find = su
            .query(
                "SELECT has_function_privilege(
                    'public',
                    'public.billing_find_public_lead_for_webhook(text, text, text, uuid)',
                    'EXECUTE'
                )",
            )
            .scalar::<bool>()
            .await
            .expect("public exec find")
            .unwrap_or(true);
        assert!(!public_exec_find, "PUBLIC must not execute find helper");

        let public_exec_rec = su
            .query(
                "SELECT has_function_privilege(
                    'public',
                    'public.billing_reconcile_public_lead(text, text, text, uuid, text)',
                    'EXECUTE'
                )",
            )
            .scalar::<bool>()
            .await
            .expect("public exec reconcile")
            .unwrap_or(true);
        assert!(!public_exec_rec, "PUBLIC must not execute reconcile helper");

        let app_exec_find = su
            .query(
                "SELECT has_function_privilege(
                    'app_user',
                    'public.billing_find_public_lead_for_webhook(text, text, text, uuid)',
                    'EXECUTE'
                )",
            )
            .scalar::<bool>()
            .await
            .expect("app_user exec find")
            .unwrap_or(false);
        assert!(app_exec_find, "app_user must execute find helper");

        let app_exec_rec = su
            .query(
                "SELECT has_function_privilege(
                    'app_user',
                    'public.billing_reconcile_public_lead(text, text, text, uuid, text)',
                    'EXECUTE'
                )",
            )
            .scalar::<bool>()
            .await
            .expect("app_user exec reconcile")
            .unwrap_or(false);
        assert!(app_exec_rec, "app_user must execute reconcile helper");

        // RLS isolation as app_user (NOBYPASSRLS).
        let id_a = Uuid::now_v7();
        let id_b = Uuid::now_v7();
        let hash_a = hash_public_lead_token(&format!("tok_a_{id_a}"));
        let hash_b = hash_public_lead_token(&format!("tok_b_{id_b}"));

        db::transaction(async move |tx| {
            let ha = hash_a.clone();
            let hb = hash_b.clone();
            db::query!(
                tx,
                "INSERT INTO billing_public_leads (
                    id, email, plan_code, currency, amount_minor, pricing_mode,
                    status, download_token_hash
                )
                VALUES ({id_a}, 'a@example.test', 'ebook', 'BRL', 0, 'pay_what_you_want', 'granted', {ha})"
            )
            .statement()
            .await?;
            db::query!(
                tx,
                "INSERT INTO billing_public_leads (
                    id, email, plan_code, currency, amount_minor, pricing_mode,
                    status, download_token_hash
                )
                VALUES ({id_b}, 'b@example.test', 'ebook', 'BRL', 2500, 'pay_what_you_want', 'pending', {hb})"
            )
            .statement()
            .await?;

            // Unscoped SELECT returns 0 rows.
            let unscoped = tx
                .query("SELECT count(*) FROM billing_public_leads")
                .scalar::<i64>()
                .await?
                .unwrap_or(-1);
            assert_eq!(unscoped, 0, "unscoped app_user SELECT must return 0 rows");

            // Scoped to hash_a returns ONLY row A.
            db::query!(tx, "SELECT set_config('app.public_lead_token_hash', {ha}, true)")
                .scalar::<String>()
                .await?;
            let scoped_ids: Vec<Uuid> = tx
                .query("SELECT id FROM billing_public_leads ORDER BY id")
                .select_as::<(Uuid,)>()
                .await?
                .into_iter()
                .map(|r| r.0)
                .collect();
            assert_eq!(scoped_ids, vec![id_a], "token scope must return ONLY row A");

            // Empty-string token hash must fail closed (0 rows) BEFORE enabling platform admin.
            tx.query("SELECT set_config('app.public_lead_token_hash', '', true)")
                .scalar::<String>()
                .await?;
            let empty_token_cnt = db::query!(
                tx,
                "SELECT count(*) FROM billing_public_leads WHERE id IN ({id_a}, {id_b})"
            )
            .scalar::<i64>()
            .await?
            .unwrap_or(-1);
            assert_eq!(
                empty_token_cnt, 0,
                "empty app.public_lead_token_hash must return 0 rows under RLS"
            );

            // Verify is_platform_admin = 'true' returns both rows.
            tx.query("SELECT set_config('app.is_platform_admin', 'true', true)")
                .scalar::<String>()
                .await?;
            let admin_cnt_1 = db::query!(
                tx,
                "SELECT count(*) FROM billing_public_leads WHERE id IN ({id_a}, {id_b})"
            )
            .scalar::<i64>()
            .await?
            .unwrap_or(0);
            assert_eq!(admin_cnt_1, 2, "is_platform_admin must see both rows");

            // Verify platform_admin = 'true' also returns both rows.
            tx.query("SELECT set_config('app.is_platform_admin', '', true)")
                .scalar::<String>()
                .await?;
            tx.query("SELECT set_config('app.platform_admin', 'true', true)")
                .scalar::<String>()
                .await?;
            let admin_cnt_2 = db::query!(
                tx,
                "SELECT count(*) FROM billing_public_leads WHERE id IN ({id_a}, {id_b})"
            )
            .scalar::<i64>()
            .await?
            .unwrap_or(0);
            assert_eq!(admin_cnt_2, 2, "platform_admin must see both rows");

            Ok(())
        })
        .await
        .expect("app_user RLS assertions");

        // Monotonic transitions via SECURITY DEFINER helper.
        let bad_status = db::query!(
            "SELECT billing_reconcile_public_lead(NULL, NULL, NULL, {id_a}, 'pending')"
        )
        .scalar::<Option<Uuid>>()
        .await;
        assert!(bad_status.is_err(), "invalid status must raise exception");

        // granted must NOT regress to failed.
        let rec_a = db::query!(
            "SELECT billing_reconcile_public_lead(NULL, NULL, NULL, {id_a}, 'failed')"
        )
        .scalar::<Option<Uuid>>()
        .await
        .expect("reconcile granted->failed")
        .flatten();
        assert_eq!(rec_a, Some(id_a));
        let status_a = db::query!(admin, "SELECT status FROM billing_public_leads WHERE id = {id_a}")
            .scalar::<String>()
            .await
            .expect("status_a")
            .unwrap_or_default();
        assert_eq!(status_a, "granted", "granted must never regress to failed");

        // pending -> paid, then paid must NOT regress to failed.
        db::query!(
            "SELECT billing_reconcile_public_lead(NULL, NULL, NULL, {id_b}, 'paid')"
        )
        .scalar::<Option<Uuid>>()
        .await
        .expect("reconcile pending->paid");
        db::query!(
            "SELECT billing_reconcile_public_lead(NULL, NULL, NULL, {id_b}, 'failed')"
        )
        .scalar::<Option<Uuid>>()
        .await
        .expect("reconcile paid->failed");
        let status_b = db::query!(admin, "SELECT status FROM billing_public_leads WHERE id = {id_b}")
            .scalar::<String>()
            .await
            .expect("status_b")
            .unwrap_or_default();
        assert_eq!(status_b, "paid", "paid must never regress to failed");

        // Cross-environment, cross-provider, and non-pending lookup isolation.
        let id_pending_sandbox = Uuid::now_v7();
        let hash_pending_sandbox =
            hash_public_lead_token(&format!("tok_ps_{id_pending_sandbox}"));
        let checkout_id = format!("cs_env_iso_{id_pending_sandbox}");
        db::query!(
            admin,
            "INSERT INTO billing_public_leads (
                id, email, plan_code, currency, amount_minor, pricing_mode,
                provider, environment, provider_checkout_id, status, download_token_hash
            )
            VALUES (
                {id_pending_sandbox}, 'ps@example.test', 'ebook', 'BRL', 2500, 'pay_what_you_want',
                'stripe', 'sandbox', {checkout_id}, 'pending', {hash_pending_sandbox}
            )"
        )
        .statement()
        .await
        .expect("insert sandbox pending lead");

        // Matching (provider, environment, checkout_id) finds the lead.
        let found_exact = db::query!(
            "SELECT billing_find_public_lead_for_webhook('stripe', 'sandbox', {checkout_id}, NULL)"
        )
        .scalar::<Option<Uuid>>()
        .await
        .expect("find exact")
        .flatten();
        assert_eq!(found_exact, Some(id_pending_sandbox));

        // Matching (provider, environment) + pending lead_id fallback finds the lead.
        let found_fallback = db::query!(
            "SELECT billing_find_public_lead_for_webhook('stripe', 'sandbox', 'cs_other', {id_pending_sandbox})"
        )
        .scalar::<Option<Uuid>>()
        .await
        .expect("find fallback pending")
        .flatten();
        assert_eq!(found_fallback, Some(id_pending_sandbox));

        // Cross-environment (live vs sandbox) must return NULL.
        let found_cross_env = db::query!(
            "SELECT billing_find_public_lead_for_webhook('stripe', 'live', {checkout_id}, {id_pending_sandbox})"
        )
        .scalar::<Option<Uuid>>()
        .await
        .expect("find cross env")
        .flatten();
        assert_eq!(found_cross_env, None, "cross-env lookup must be rejected");

        // Cross-provider (abacatepay vs stripe) must return NULL.
        let found_cross_provider = db::query!(
            "SELECT billing_find_public_lead_for_webhook('abacatepay', 'sandbox', {checkout_id}, {id_pending_sandbox})"
        )
        .scalar::<Option<Uuid>>()
        .await
        .expect("find cross provider")
        .flatten();
        assert_eq!(
            found_cross_provider, None,
            "cross-provider lookup must be rejected"
        );

        // Non-pending lead ID (paid id_b, granted id_a) must NOT match via fallback.
        let found_paid_fallback = db::query!(
            "SELECT billing_find_public_lead_for_webhook('stripe', 'sandbox', 'cs_other', {id_b})"
        )
        .scalar::<Option<Uuid>>()
        .await
        .expect("find paid fallback")
        .flatten();
        assert_eq!(found_paid_fallback, None, "non-pending lead must not match");
        let found_granted_fallback = db::query!(
            "SELECT billing_find_public_lead_for_webhook('stripe', 'sandbox', 'cs_other', {id_a})"
        )
        .scalar::<Option<Uuid>>()
        .await
        .expect("find granted fallback")
        .flatten();
        assert_eq!(
            found_granted_fallback, None,
            "granted lead must not match"
        );

        // Reconcile rejects cross-environment, cross-provider, and half-NULL calls.
        let rec_cross_env = db::query!(
            "SELECT billing_reconcile_public_lead('stripe', 'live', {checkout_id}, {id_pending_sandbox}, 'paid')"
        )
        .scalar::<Option<Uuid>>()
        .await
        .expect("reconcile cross env")
        .flatten();
        assert_eq!(rec_cross_env, None);
        let rec_cross_provider = db::query!(
            "SELECT billing_reconcile_public_lead('abacatepay', 'sandbox', {checkout_id}, {id_pending_sandbox}, 'paid')"
        )
        .scalar::<Option<Uuid>>()
        .await
        .expect("reconcile cross provider")
        .flatten();
        assert_eq!(rec_cross_provider, None);
        let rec_half_null = db::query!(
            "SELECT billing_reconcile_public_lead('stripe', NULL, {checkout_id}, {id_pending_sandbox}, 'paid')"
        )
        .scalar::<Option<Uuid>>()
        .await
        .expect("reconcile half null")
        .flatten();
        assert_eq!(rec_half_null, None);
        let status_still_pending = db::query!(
            admin,
            "SELECT status FROM billing_public_leads WHERE id = {id_pending_sandbox}"
        )
        .scalar::<String>()
        .await
        .expect("status still pending")
        .unwrap_or_default();
        assert_eq!(status_still_pending, "pending");
    })
    .await;
}

#[tokio::test]
async fn public_pwyw_http_free_grant_validation_and_rate_limit() {
    let _guard = PG_LOCK.lock().await;
    let boot_app = test_app();
    ensure_ready(&boot_app).await;
    let mock = MockApi::start(0).await;
    let service = build_service(
        &boot_app,
        &mock,
        STRIPE_WEBHOOK_SECRET,
        ABACATE_WEBHOOK_SECRET,
        ABACATE_WEBHOOK_PUBLIC_KEY,
    )
    .await;
    let app = public_test_app(service.clone());

    let pwyw_price_id = boot_app
        .scope(async || {
            let pwyw_plan_id = service
                .upsert_plan(plan_input("pub_pwyw_free", &["dl_kit"], false))
                .await
                .expect("upsert public pwyw plan");
            let rec_plan_id = service
                .upsert_plan(plan_input("pub_recurring_only", &["sub_feat"], false))
                .await
                .expect("upsert recurring-only plan");
            service
                .upsert_plan_price(UpsertPlanPriceInput {
                    billing_plan_id: rec_plan_id,
                    provider: BillingProviderId::Stripe,
                    environment: BillingEnvironment::Sandbox,
                    provider_product_id: "prod_pub_rec".to_owned(),
                    provider_price_id: "price_pub_rec_monthly".to_owned(),
                    interval: BillingInterval::Monthly,
                    amount: Money::new(2900, CurrencyCode::BRL),
                    pricing_mode: PricingMode::Fixed,
                    min_amount_minor: 0,
                    max_amount_minor: None,
                    preset_amounts_minor: vec![],
                    active: true,
                    metadata: json!({}),
                })
                .await
                .expect("upsert recurring price");
            service
                .upsert_plan_price(UpsertPlanPriceInput {
                    billing_plan_id: pwyw_plan_id,
                    provider: BillingProviderId::Stripe,
                    environment: BillingEnvironment::Sandbox,
                    provider_product_id: "prod_pub_pwyw".to_owned(),
                    provider_price_id: "price_pub_pwyw_brl".to_owned(),
                    interval: BillingInterval::OneTime,
                    amount: Money::new(1900, CurrencyCode::BRL),
                    pricing_mode: PricingMode::PayWhatYouWant,
                    min_amount_minor: 0,
                    max_amount_minor: Some(50000),
                    preset_amounts_minor: vec![0, 1900, 3900],
                    active: true,
                    metadata: json!({}),
                })
                .await
                .expect("upsert pwyw price")
        })
        .await;

    // Anonymous GET /checkout/public returns active PWYW plan and excludes recurring-only plan.
    let get_res = app
        .get("/checkout/public")
        .header("x-inertia", "true")
        .await;
    assert_eq!(get_res.status().as_u16(), 200);
    let get_body = get_res.text();
    assert!(get_body.contains("pub_pwyw_free"), "{get_body}");
    assert!(!get_body.contains("pub_recurring_only"), "{get_body}");
    assert!(get_body.contains("Public/Checkout"), "{get_body}");

    // Pure JSON POST /checkout/public with $0 PWYW creates 'granted' lead storing ONLY hash.
    let zero_res = app
        .post("/checkout/public")
        .header("accept", "application/json")
        .header("content-type", "application/json")
        .body(
            json!({
                "email": "Guest@Example.Test",
                "name": "Ada Guest",
                "priceId": pwyw_price_id.to_string(),
                "amountMinor": 0,
                "marketingConsent": true
            })
            .to_string(),
        )
        .await;
    assert_eq!(zero_res.status().as_u16(), 200);
    let zero_json: Value = serde_json::from_str(&zero_res.text()).expect("zero json");
    assert_eq!(zero_json["status"], "granted");
    assert!(zero_json["checkoutUrl"].is_null());
    assert!(zero_json["provider"].is_null());
    let thanks_url = zero_json["thanksUrl"]
        .as_str()
        .expect("thanksUrl")
        .to_owned();
    let raw_token = thanks_url
        .strip_prefix("/checkout/public/thanks/")
        .expect("thanks prefix")
        .to_owned();
    let lead_id = Uuid::parse_str(zero_json["leadId"].as_str().expect("leadId")).expect("uuid");

    boot_app
        .scope(async || {
            #[derive(Debug, db::FromRow)]
            struct StoredLeadRow {
                email: String,
                status: String,
                environment: Option<String>,
                download_token_hash: Option<String>,
                ip_hash: Option<String>,
            }
            let admin = db::connection("admin").expect("admin connection");
            let stored = db::query!(
                admin,
                "SELECT email, status, environment, download_token_hash, ip_hash
                 FROM billing_public_leads
                 WHERE id = {lead_id}"
            )
            .select_one_as::<StoredLeadRow>()
            .await
            .expect("query stored lead")
            .expect("stored lead row");
            assert_eq!(stored.email, "guest@example.test");
            assert_eq!(stored.status, "granted");
            assert_eq!(
                stored.environment, None,
                "providerless free grant must store NULL environment"
            );
            assert_eq!(
                stored.download_token_hash.as_deref(),
                Some(hash_public_lead_token(&raw_token).as_str()),
                "must store SHA-256 hash only"
            );
            assert_ne!(stored.download_token_hash.as_deref(), Some(raw_token.as_str()));
            if let Some(ref ip_hash) = stored.ip_hash {
                assert_eq!(ip_hash.len(), 64);
                assert!(!ip_hash.contains("127.0.0.1"));
            }
        })
        .await;

    // GET /checkout/public/thanks/{token} returns 200 with grant and no secrets.
    let thanks_res = app
        .get(&thanks_url)
        .header("x-inertia", "true")
        .await;
    assert_eq!(thanks_res.status().as_u16(), 200);
    let thanks_body = thanks_res.text();
    assert!(thanks_body.contains("granted"), "{thanks_body}");
    assert!(thanks_body.contains("guest@example.test"), "{thanks_body}");
    assert!(!thanks_body.contains("downloadTokenHash"), "{thanks_body}");
    assert!(!thanks_body.contains("ipHash"), "{thanks_body}");

    // Unknown token returns 404.
    let missing_res = app
        .get("/checkout/public/thanks/does-not-exist-token")
        .header("accept", "application/json")
        .await;
    assert_eq!(missing_res.status().as_u16(), 404);

    // Invalid email and out-of-bounds amount return 400.
    let bad_email = app
        .post("/checkout/public")
        .header("accept", "application/json")
        .header("content-type", "application/json")
        .body(
            json!({
                "email": "not-an-email",
                "priceId": pwyw_price_id.to_string(),
                "amountMinor": 0
            })
            .to_string(),
        )
        .await;
    assert_eq!(bad_email.status().as_u16(), 400);

    let bad_amount = app
        .post("/checkout/public")
        .header("accept", "application/json")
        .header("content-type", "application/json")
        .body(
            json!({
                "email": "valid@example.test",
                "priceId": pwyw_price_id.to_string(),
                "amountMinor": 999_999
            })
            .to_string(),
        )
        .await;
    assert_eq!(bad_amount.status().as_u16(), 400);

    // Browser POST redirects 303 See Other to thanks_url.
    let redirect_res = app
        .post("/checkout/public")
        .header("content-type", "application/json")
        .body(
            json!({
                "email": "browser@example.test",
                "priceId": pwyw_price_id.to_string(),
                "amountMinor": 0
            })
            .to_string(),
        )
        .await;
    assert_eq!(redirect_res.status().as_u16(), 303);
    let loc = header_str(redirect_res.headers(), "location").expect("location header");
    assert!(loc.starts_with("/checkout/public/thanks/"), "{loc}");

    // Rate limit triggers 429 after 10 attempts per minute from same IP.
    let mut saw_429 = false;
    for _ in 0..12 {
        let res = app
            .post("/checkout/public")
            .header("accept", "application/json")
            .header("content-type", "application/json")
            .body(
                json!({
                    "email": "bad-email",
                    "priceId": pwyw_price_id.to_string(),
                    "amountMinor": 0
                })
                .to_string(),
            )
            .await;
        if res.status().as_u16() == 429 {
            saw_429 = true;
            break;
        }
    }
    assert!(saw_429, "expected 429 Too Many Requests under rate limit");
    assert!(
        mock.request_paths().is_empty(),
        "free grants and validation errors must never call PSP"
    );

    mock.stop().await;
}

#[tokio::test]
async fn public_pwyw_http_paid_checkout_and_webhook_reconciliation() {
    let _guard = PG_LOCK.lock().await;
    let boot_app = test_app();
    ensure_ready(&boot_app).await;
    let mock = MockApi::start(0).await;
    let service = build_service(
        &boot_app,
        &mock,
        STRIPE_WEBHOOK_SECRET,
        ABACATE_WEBHOOK_SECRET,
        ABACATE_WEBHOOK_PUBLIC_KEY,
    )
    .await;
    let app = public_test_app(service.clone());

    let price_id = boot_app
        .scope(async || {
            let paid_plan_id = service
                .upsert_plan(plan_input("pub_pwyw_paid", &["paid_kit"], false))
                .await
                .expect("upsert paid pwyw plan");
            service
                .upsert_plan_price(UpsertPlanPriceInput {
                    billing_plan_id: paid_plan_id,
                    provider: BillingProviderId::Stripe,
                    environment: BillingEnvironment::Sandbox,
                    provider_product_id: "prod_pub_paid".to_owned(),
                    provider_price_id: "price_pub_paid_brl".to_owned(),
                    interval: BillingInterval::OneTime,
                    amount: Money::new(4900, CurrencyCode::BRL),
                    pricing_mode: PricingMode::PayWhatYouWant,
                    min_amount_minor: 0,
                    max_amount_minor: Some(100_000),
                    preset_amounts_minor: vec![0, 2500, 4900],
                    active: true,
                    metadata: json!({}),
                })
                .await
                .expect("upsert paid pwyw price")
        })
        .await;

    let session_id = "cs_pub_pwyw_2500";
    let session_url = "https://stripe.test/cs_pub_pwyw_2500";
    mock.set(
        "POST",
        "/v1/checkout/sessions",
        json!({
            "id": session_id,
            "url": session_url,
            "amount_total": 2500,
            "currency": "BRL",
            "status": "open",
            "expires_at": now_sec() + 3600,
        }),
    );

    // X-Inertia paid checkout returns 409 Conflict with X-Inertia-Location.
    let inertia_res = app
        .post("/checkout/public")
        .header("x-inertia", "true")
        .header("accept", "application/json")
        .header("content-type", "application/json")
        .body(
            json!({
                "email": "paid.guest@example.test",
                "name": "Paid Guest",
                "priceId": price_id.to_string(),
                "amountMinor": 2500
            })
            .to_string(),
        )
        .await;
    assert_eq!(inertia_res.status().as_u16(), 409);
    assert_eq!(
        header_str(inertia_res.headers(), "x-inertia-location"),
        Some(session_url)
    );
    let outcome: Value = serde_json::from_str(&inertia_res.text()).expect("outcome json");
    assert_eq!(outcome["status"], "pending");
    assert_eq!(outcome["checkoutUrl"], session_url);
    assert_eq!(outcome["provider"], "stripe");
    let lead_id = Uuid::parse_str(outcome["leadId"].as_str().expect("leadId")).expect("uuid");
    let thanks_url = outcome["thanksUrl"].as_str().expect("thanksUrl").to_owned();

    // Verify mock Stripe received public_lead_id in metadata.
    let recorded = mock.recorded_requests();
    assert_eq!(recorded.len(), 1);
    assert!(
        recorded[0].body.contains("public_lead_id")
            && recorded[0].body.contains(&lead_id.to_string()),
        "expected public_lead_id metadata in Stripe request: {}",
        recorded[0].body
    );

    // Reconcile signed Stripe webhook -> lead status becomes 'paid' with no tenant rows.
    let ts = now_sec();
    let mut paid_payload = stripe_checkout_paid_payload(
        session_id,
        "cus_pub_guest",
        AccountId::from_uuid(lead_id),
        2500,
        0,
        ts,
    );
    paid_payload["metadata"]["public_lead_id"] = json!(lead_id.to_string());
    mock.set(
        "GET",
        &format!("/v1/checkout/sessions/{session_id}"),
        paid_payload.clone(),
    );
    let body = stripe_event(
        "evt_pub_pwyw_paid",
        "checkout.session.completed",
        false,
        ts,
        paid_payload,
    );
    let headers = stripe_headers(STRIPE_WEBHOOK_SECRET, ts, &body);

    boot_app
        .scope(async || {
            let outcome = service
                .ingest_and_reconcile_webhook(
                    BillingProviderId::Stripe,
                    BillingEnvironment::Sandbox,
                    &headers,
                    &body,
                )
                .await
                .expect("reconcile public lead webhook");
            let event_id = outcome.event_id.expect("event_id");

            #[derive(Debug, db::FromRow)]
            struct EventRow {
                status: String,
                account_id: Option<Uuid>,
            }
            let admin = db::connection("admin").expect("admin connection");
            let ev = db::query!(
                admin,
                "SELECT status, account_id FROM billing_webhook_events WHERE id = {event_id}"
            )
            .select_one_as::<EventRow>()
            .await
            .expect("query webhook event")
            .expect("webhook event row");
            assert_eq!(ev.status, "processed");
            assert!(ev.account_id.is_none(), "public lead webhook must keep account_id NULL");

            let lead_env = db::query!(
                admin,
                "SELECT environment FROM billing_public_leads WHERE id = {lead_id}"
            )
            .scalar::<Option<String>>()
            .await
            .expect("query lead environment")
            .flatten();
            assert_eq!(lead_env.as_deref(), Some("sandbox"));

            let lead_status = db::query!(
                admin,
                "SELECT status FROM billing_public_leads WHERE id = {lead_id}"
            )
            .scalar::<String>()
            .await
            .expect("query lead status")
            .unwrap_or_default();
            assert_eq!(lead_status, "paid");

            let tenant_payments = count_entitlements_for_account(AccountId::from_uuid(lead_id)).await;
            assert_eq!(tenant_payments, 0, "public lead must not create tenant entitlements");

            // Stale failure event must NOT regress 'paid' to 'failed'.
            let mut failed_payload = stripe_checkout_paid_payload(
                session_id,
                "cus_pub_guest",
                AccountId::from_uuid(lead_id),
                2500,
                0,
                ts + 10,
            );
            failed_payload["payment_status"] = json!("unpaid");
            failed_payload["status"] = json!("expired");
            failed_payload["metadata"]["public_lead_id"] = json!(lead_id.to_string());
            mock.set(
                "GET",
                &format!("/v1/checkout/sessions/{session_id}"),
                failed_payload.clone(),
            );
            let fail_body = stripe_event(
                "evt_pub_pwyw_expired",
                "checkout.session.expired",
                false,
                ts + 10,
                failed_payload,
            );
            let fail_headers = stripe_headers(STRIPE_WEBHOOK_SECRET, ts + 10, &fail_body);
            service
                .ingest_and_reconcile_webhook(
                    BillingProviderId::Stripe,
                    BillingEnvironment::Sandbox,
                    &fail_headers,
                    &fail_body,
                )
                .await
                .expect("reconcile stale expired event");
            let lead_status_after = db::query!(
                admin,
                "SELECT status FROM billing_public_leads WHERE id = {lead_id}"
            )
            .scalar::<String>()
            .await
            .expect("query lead status after expired")
            .unwrap_or_default();
            assert_eq!(lead_status_after, "paid", "paid lead must never regress");
        })
        .await;

    // GET /checkout/public/thanks/{token} reflects status: "paid".
    let thanks_res = app.get(&thanks_url).header("x-inertia", "true").await;
    assert_eq!(thanks_res.status().as_u16(), 200);
    let thanks_body = thanks_res.text();
    assert!(thanks_body.contains("\"status\":\"paid\""), "{thanks_body}");

    mock.stop().await;
}
