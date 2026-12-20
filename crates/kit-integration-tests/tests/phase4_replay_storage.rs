//! Phase 4 PostgreSQL 17 readiness tests:
//! 1. Four-provider billing webhook forgery, expiry, environment mismatch,
//!    missing-secret fail-closed behavior, idempotent duplicate replay, and
//!    transient-failure atomic HTTP retry (`failed` -> `processed`) plus
//!    no-op `attempts` preservation on `processed` rows (P4-F1 fix).
//! 2. Storage tenant privacy, signed URL tampering & expiry, path traversal,
//!    active MIME & size cap enforcement, clean deletion, and privacy DSAR
//!    (consent/export/erasure) cross-tenant isolation under `app_user` RLS.
//!
//! Run with:
//! `KIT_PG_PORT=55484 cargo test -p kit-integration-tests --test phase4_replay_storage --locked -- --nocapture --test-threads=1`

#![forbid(unsafe_code)]
#![allow(clippy::too_many_lines)]

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command as StdCommand;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use axum::extract::{Request as AxumRequest, State};
use axum::http::StatusCode as AxumStatusCode;
use axum::response::{IntoResponse, Response as AxumResponse};
use axum::routing::any;
use axum::{Json, Router};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64_STANDARD;
use hmac::{Hmac, KeyInit, Mac};
use kit_billing::{BillingConfig, BillingPiiCipher, BillingProviderRegistry, BillingService};
use kit_billing_polar::{PolarBillingProvider, PolarConfig};
use kit_billing_woovi::{WooviBillingProvider, WooviConfig};
use kit_core::billing::{
    BillingEnvironment, BillingError, BillingInterval, BillingProvider, BillingProviderId,
    BillingWebhookEvent, CancelSubscriptionRequest, CanonicalPayment, CanonicalSubscription,
    CheckoutSession, CreateCheckoutRequest, CurrencyCode, Money, PaymentKind, PaymentMethodKind,
    PaymentStatus, ProviderCapabilities, SubscriptionStatus, TaxIdPolicy, WebhookError,
};
use kit_core::i18n::IsoDateTime;
use kit_core::storage::{SignedUrlMethod, SignedUrlOptions};
use kit_core::tenancy::{AccountId, with_tenant_tx};
use kit_integration_tests::{
    ABACATE_API_KEY, ABACATE_WEBHOOK_PUBLIC_KEY, ABACATE_WEBHOOK_SECRET, BILLING_PII_HASH_KEY,
    BILLING_PII_KEY, E2E_LOCK, HttpClient, STRIPE_API_KEY, STRIPE_WEBHOOK_SECRET, ServerGuard,
    TEST_APP_KEY, abacate_event, abacate_signature, admin_db_url, app_db_url, bootstrap_db_roles,
    build_generated_app, kit_cli_bin, now_sec, recreate_database, rfc3339, run_kit_cli_json,
    shared_e2e_target_dir, stripe_event, stripe_sig_header, workspace_root,
};
use kit_storage::local::{LocalStorageConfig, LocalStorageDriver};
use laravel::Application;
use laravel::config::Env;
use laravel::config::database::ConnectionConfig;
use laravel::db::{self, AssertSqlSafe};
use reqwest::{Method, StatusCode};
use serde_json::{Value, json};
use sha2::Sha256;
use tokio::net::TcpListener;
use tokio::sync::{OnceCell, mpsc};
use uuid::Uuid;

const PHASE4_REP_PORT: u16 = 18021;
const PHASE4_REP_NOSECRET_PORT: u16 = 18022;
const POLAR_ACCESS_TOKEN: &str = "polar_access_phase4_rep";
const POLAR_WEBHOOK_SECRET: &str = "whsec_REREREREREREREREREREREREREREREREREREREREREQ=";
const WOOVI_APP_ID: &str = "woovi_app_phase4_rep";
const WOOVI_WEBHOOK_HMAC_SECRET: &str = "woovi-phase4-rep-hmac-secret";
const OAUTH_ENCRYPTION_KEY: &str = "MzMzMzMzMzMzMzMzMzMzMzMzMzMzMzMzMzMzMzMzMzM=";
const STORAGE_LOCAL_SIGNING_SECRET: &str = "phase4-pr-local-storage-signing-secret";
const STORAGE_MAX_UPLOAD_BYTES: u64 = 4096;

// ---------------------------------------------------------------------------
// Generated Phase 4 Replay/Storage app (built once per test binary)
// ---------------------------------------------------------------------------

struct Phase4RepApp {
    _tmp: tempfile::TempDir,
    app_dir: PathBuf,
    binary: PathBuf,
}

static PHASE4_REP_APP: OnceCell<Phase4RepApp> = OnceCell::const_new();

async fn phase4_rep_app() -> &'static Phase4RepApp {
    PHASE4_REP_APP
        .get_or_init(|| async {
            let root = workspace_root();
            let kit_cli = kit_cli_bin(&root);
            let target_dir = shared_e2e_target_dir(&root);
            let tmp = tempfile::tempdir().expect("tempdir");
            let app_dir = tmp.path().join("phase-four-rep-app");
            let created = run_kit_cli_json(
                &kit_cli,
                &[
                    "new",
                    app_dir.to_str().expect("utf-8 app dir"),
                    "--name",
                    "Phase Four Rep App",
                    "--account-mode",
                    "both",
                    "--modules",
                    "admin,api,auth,billing,flags,mcp,notifications,oauth,privacy,storage,tenancy",
                    "--billing-providers",
                    "stripe,abacate_pay,polar,woovi",
                    "--mail-driver",
                    "log",
                    "--kit-path",
                    root.to_str().expect("utf-8 root"),
                    "--json",
                ],
            );
            assert_eq!(created["ok"], true, "kit-cli new: {created}");
            let binary = build_generated_app(&app_dir, &target_dir, "phase-four-rep-app");
            Phase4RepApp {
                _tmp: tmp,
                app_dir,
                binary,
            }
        })
        .await
}

// ---------------------------------------------------------------------------
// Local status-configurable mock HTTP server (supports dynamic 200 vs 503)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
struct CapturedRequest {
    path: String,
}

#[derive(Clone, Debug)]
struct StatusMockRoute {
    status: AxumStatusCode,
    body: Value,
}

#[derive(Clone, Debug)]
struct StatusMockState {
    routes: Arc<Mutex<HashMap<String, StatusMockRoute>>>,
    requests: Arc<Mutex<Vec<CapturedRequest>>>,
}

async fn status_mock_handler(
    State(state): State<StatusMockState>,
    request: AxumRequest,
) -> AxumResponse {
    let (parts, body) = request.into_parts();
    let method = parts.method.as_str().to_ascii_uppercase();
    let path = parts
        .uri
        .path_and_query()
        .map_or_else(|| parts.uri.path().to_owned(), |pq| pq.as_str().to_owned());
    let _ = axum::body::to_bytes(body, usize::MAX).await;
    state
        .requests
        .lock()
        .expect("status mock requests")
        .push(CapturedRequest { path: path.clone() });
    let key = format!("{method} {path}");
    let reply = state
        .routes
        .lock()
        .expect("status mock routes")
        .get(&key)
        .cloned();
    match reply {
        Some(route) => (route.status, Json(route.body)).into_response(),
        None => (
            AxumStatusCode::NOT_FOUND,
            Json(json!({ "error": { "message": format!("unmocked route {key}") } })),
        )
            .into_response(),
    }
}

struct StatusMockApi {
    base_url: String,
    state: StatusMockState,
    shutdown: Option<mpsc::Sender<()>>,
    task: Option<tokio::task::JoinHandle<()>>,
}

impl StatusMockApi {
    async fn start() -> Self {
        let listener = TcpListener::bind(("127.0.0.1", 0))
            .await
            .expect("bind status mock");
        let addr = listener.local_addr().expect("status mock addr");
        let state = StatusMockState {
            routes: Arc::new(Mutex::new(HashMap::new())),
            requests: Arc::new(Mutex::new(Vec::new())),
        };
        let app = Router::new()
            .fallback(any(status_mock_handler))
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

    fn set(&self, method: &str, path: &str, body: Value) {
        self.set_with_status(method, path, AxumStatusCode::OK, body);
    }

    fn set_with_status(&self, method: &str, path: &str, status: AxumStatusCode, body: Value) {
        let key = format!("{} {path}", method.to_ascii_uppercase());
        self.state
            .routes
            .lock()
            .expect("status mock routes")
            .insert(key, StatusMockRoute { status, body });
    }

    fn count_requests_containing(&self, needle: &str) -> usize {
        self.state
            .requests
            .lock()
            .expect("status mock requests")
            .iter()
            .filter(|r| r.path.contains(needle))
            .count()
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
// Lightweight HTTP-backed BillingProvider stubs for Stripe & AbacatePay
// (since kit-billing-stripe and kit-billing-abacatepay are not dev-deps)
// ---------------------------------------------------------------------------

fn stub_capabilities() -> ProviderCapabilities {
    ProviderCapabilities {
        one_time_checkout: true,
        hosted_checkout: true,
        embedded_or_qr_checkout: false,
        recurring_card: true,
        pix_one_time: true,
        pix_automatico: false,
        pix_manual_rebilling: false,
        free_trials: false,
        coupons: false,
        seat_quantity_pricing: false,
        metered_usage_billing: false,
        prepaid_credits: false,
        customer_portal: false,
        partial_refunds: false,
        refunds_subscription_charges: false,
        cancel_at_period_end: false,
        mid_cycle_plan_change: false,
        is_merchant_of_record: false,
        pix_tax_id_policy: TaxIdPolicy::Optional,
        webhook_has_timestamp: true,
    }
}

struct HttpStubStripeProvider {
    base_url: String,
    http: reqwest::Client,
}

#[async_trait]
impl BillingProvider for HttpStubStripeProvider {
    fn id(&self) -> BillingProviderId {
        BillingProviderId::Stripe
    }

    fn environment(&self) -> BillingEnvironment {
        BillingEnvironment::Sandbox
    }

    fn capabilities(&self) -> ProviderCapabilities {
        stub_capabilities()
    }

    async fn create_checkout(
        &self,
        _req: CreateCheckoutRequest,
    ) -> Result<CheckoutSession, BillingError> {
        Err(BillingError::UnsupportedCapability("create_checkout"))
    }

    async fn cancel_subscription(
        &self,
        _req: CancelSubscriptionRequest,
    ) -> Result<CanonicalSubscription, BillingError> {
        Err(BillingError::UnsupportedCapability("cancel_subscription"))
    }

    async fn verify_webhook(
        &self,
        _headers: &axum::http::HeaderMap,
        _raw_body: &[u8],
    ) -> Result<BillingWebhookEvent, WebhookError> {
        Err(WebhookError::VerificationUnavailable(
            "stub only supports reconcile".to_owned(),
        ))
    }

    async fn reconcile_payment(
        &self,
        _provider_payment_id: &str,
    ) -> Result<CanonicalPayment, BillingError> {
        Err(BillingError::UnsupportedCapability("reconcile_payment"))
    }

    async fn reconcile_subscription(
        &self,
        provider_subscription_id: &str,
    ) -> Result<CanonicalSubscription, BillingError> {
        let url = format!("{}/v1/subscriptions/{provider_subscription_id}", self.base_url);
        let resp = self
            .http
            .get(url)
            .send()
            .await
            .map_err(|e| BillingError::Provider {
                status: None,
                message: e.to_string(),
            })?;
        if !resp.status().is_success() {
            return Err(BillingError::Provider {
                status: Some(resp.status().as_u16()),
                message: format!("stripe stub HTTP {}", resp.status()),
            });
        }
        let body: Value = resp
            .json()
            .await
            .map_err(|e| BillingError::Provider {
                status: None,
                message: e.to_string(),
            })?;
        let account_id = body["metadata"]["account_id"]
            .as_str()
            .and_then(|s| s.parse::<AccountId>().ok());
        let plan_key = body["metadata"]["plan_key"].as_str().map(str::to_owned);
        let customer_id = body["customer"].as_str().map(str::to_owned);
        let price_obj = &body["items"]["data"][0]["price"];
        let amount_minor = price_obj["unit_amount"].as_i64().unwrap_or(4900);
        let currency = CurrencyCode::USD;
        let start = body["current_period_start"]
            .as_i64()
            .and_then(|s| IsoDateTime::parse_rfc3339(&rfc3339(s)).ok());
        let end = body["current_period_end"]
            .as_i64()
            .and_then(|s| IsoDateTime::parse_rfc3339(&rfc3339(s)).ok());
        Ok(CanonicalSubscription {
            provider: BillingProviderId::Stripe,
            environment: BillingEnvironment::Sandbox,
            provider_subscription_id: provider_subscription_id.to_owned(),
            provider_customer_id: customer_id,
            account_id,
            plan_key,
            provider_price_id: price_obj["id"].as_str().map(str::to_owned),
            status: SubscriptionStatus::Active,
            payment_method_kind: PaymentMethodKind::Card,
            amount: Money::new(amount_minor, currency),
            interval: BillingInterval::Monthly,
            trial_ends_at: None,
            current_period_start: start,
            current_period_end: end,
            cancel_at_period_end: body["cancel_at_period_end"].as_bool().unwrap_or(false),
            canceled_at: None,
            provider_updated_at: start,
            raw_status: body["status"].as_str().map(str::to_owned),
        })
    }
}

struct HttpStubAbacateProvider {
    base_url: String,
    http: reqwest::Client,
}

#[async_trait]
impl BillingProvider for HttpStubAbacateProvider {
    fn id(&self) -> BillingProviderId {
        BillingProviderId::AbacatePay
    }

    fn environment(&self) -> BillingEnvironment {
        BillingEnvironment::Sandbox
    }

    fn capabilities(&self) -> ProviderCapabilities {
        stub_capabilities()
    }

    async fn create_checkout(
        &self,
        _req: CreateCheckoutRequest,
    ) -> Result<CheckoutSession, BillingError> {
        Err(BillingError::UnsupportedCapability("create_checkout"))
    }

    async fn cancel_subscription(
        &self,
        _req: CancelSubscriptionRequest,
    ) -> Result<CanonicalSubscription, BillingError> {
        Err(BillingError::UnsupportedCapability("cancel_subscription"))
    }

    async fn verify_webhook(
        &self,
        _headers: &axum::http::HeaderMap,
        _raw_body: &[u8],
    ) -> Result<BillingWebhookEvent, WebhookError> {
        Err(WebhookError::VerificationUnavailable(
            "stub only supports reconcile".to_owned(),
        ))
    }

    async fn reconcile_payment(
        &self,
        provider_payment_id: &str,
    ) -> Result<CanonicalPayment, BillingError> {
        let url = format!(
            "{}/v2/checkouts/get?id={provider_payment_id}",
            self.base_url
        );
        let resp = self
            .http
            .get(url)
            .send()
            .await
            .map_err(|e| BillingError::Provider {
                status: None,
                message: e.to_string(),
            })?;
        if !resp.status().is_success() {
            return Err(BillingError::Provider {
                status: Some(resp.status().as_u16()),
                message: format!("abacate stub HTTP {}", resp.status()),
            });
        }
        let body: Value = resp
            .json()
            .await
            .map_err(|e| BillingError::Provider {
                status: None,
                message: e.to_string(),
            })?;
        let data = &body["data"];
        let account_id = data["metadata"]["account_id"]
            .as_str()
            .and_then(|s| s.parse::<AccountId>().ok());
        let amount_minor = data["amount"].as_i64().unwrap_or(1990);
        let paid_at = data["paidAt"]
            .as_str()
            .and_then(|s| IsoDateTime::parse_rfc3339(s).ok());
        let updated_at = data["updatedAt"]
            .as_str()
            .and_then(|s| IsoDateTime::parse_rfc3339(s).ok());
        Ok(CanonicalPayment {
            provider: BillingProviderId::AbacatePay,
            environment: BillingEnvironment::Sandbox,
            provider_payment_id: provider_payment_id.to_owned(),
            provider_subscription_id: None,
            provider_customer_id: data["customerId"].as_str().map(str::to_owned),
            account_id,
            kind: PaymentKind::OneTime,
            status: PaymentStatus::Succeeded,
            amount: Money::new(amount_minor, CurrencyCode::BRL),
            refunded_amount: Money::new(0, CurrencyCode::BRL),
            correlation_id: None,
            paid_at,
            expires_at: None,
            provider_updated_at: updated_at,
            raw_status: data["status"].as_str().map(str::to_owned),
        })
    }

    async fn reconcile_subscription(
        &self,
        _provider_subscription_id: &str,
    ) -> Result<CanonicalSubscription, BillingError> {
        Err(BillingError::UnsupportedCapability("reconcile_subscription"))
    }
}

// ---------------------------------------------------------------------------
// Database, server, auth, and webhook signing helpers
// ---------------------------------------------------------------------------

fn db_app(db_name: &str) -> Application {
    let admin_url = admin_db_url(db_name);
    let app_url = app_db_url(db_name);
    Application::configure()
        .replace_env(Env::default())
        .with_config(move |config, _| {
            config.database.default = "admin".into();
            config
                .database
                .add_connection("admin", ConnectionConfig::new(admin_url));
            config
                .database
                .add_connection("app", ConnectionConfig::new(app_url));
        })
        .create()
}

fn db_app_as_app_user(db_name: &str) -> Application {
    let app_url = app_db_url(db_name);
    Application::configure()
        .replace_env(Env::default())
        .with_config(move |config, _| {
            config.database.default = "app".into();
            config
                .database
                .add_connection("app", ConnectionConfig::new(app_url));
        })
        .create()
}

async fn prepare_database(db_name: &str) {
    recreate_database(db_name)
        .await
        .expect("recreate phase4_rep database");
    bootstrap_db_roles(db_name).await.expect("bootstrap roles");
}

fn run_app_migrate(binary: &Path, app_dir: &Path, db_name: &str, envs: &[(&str, &str)]) {
    let mut cmd = StdCommand::new(binary);
    cmd.args(["migrate", "--database", "admin", "--force"])
        .current_dir(app_dir)
        .env("APP_BASE_PATH", app_dir)
        .env("APP_ENV", "testing")
        .env("APP_KEY", TEST_APP_KEY)
        .env("DB_CONNECTION", "pgsql")
        .env("DATABASE_URL", app_db_url(db_name))
        .env("DATABASE_ADMIN_URL", admin_db_url(db_name));
    for (k, v) in envs {
        cmd.env(k, v);
    }
    let out = cmd.output().expect("run generated app migrate");
    assert!(
        out.status.success(),
        "migrate failed ({:?})\nstdout: {}\nstderr: {}",
        out.status,
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}

fn base_envs(db_name: &str) -> Vec<(&'static str, String)> {
    vec![
        ("DB_CONNECTION", "pgsql".to_owned()),
        ("DATABASE_URL", app_db_url(db_name)),
        ("DATABASE_ADMIN_URL", admin_db_url(db_name)),
        ("SESSION_DRIVER", "database".to_owned()),
        ("SESSION_ENCRYPT", "false".to_owned()),
        ("CACHE_DRIVER", "memory".to_owned()),
        ("QUEUE_CONNECTION", "sync".to_owned()),
        ("MAIL_MAILER", "log".to_owned()),
        ("BILLING_ENVIRONMENT", "sandbox".to_owned()),
        ("BILLING_PII_KEY", BILLING_PII_KEY.to_owned()),
        ("BILLING_PII_HASH_KEY", BILLING_PII_HASH_KEY.to_owned()),
        ("OAUTH_ENCRYPTION_KEY", OAUTH_ENCRYPTION_KEY.to_owned()),
        (
            "STORAGE_LOCAL_SIGNING_SECRET",
            STORAGE_LOCAL_SIGNING_SECRET.to_owned(),
        ),
        ("BROADCAST_CONNECTION", "reverb".to_owned()),
        ("REVERB_APP_ID", "phase4-rep".to_owned()),
        ("REVERB_APP_KEY", "phase4-rep-key".to_owned()),
        ("REVERB_APP_SECRET", "phase4-rep-secret".to_owned()),
    ]
}

fn as_env_refs<'a>(envs: &'a [(&'static str, String)]) -> Vec<(&'static str, &'a str)> {
    envs.iter().map(|(k, v)| (*k, v.as_str())).collect()
}

async fn boot_server(
    app: &Phase4RepApp,
    port: u16,
    envs: &[(&'static str, String)],
) -> (ServerGuard, HttpClient) {
    let refs = as_env_refs(envs);
    let server = ServerGuard::spawn(&app.binary, &app.app_dir, port, &refs).await;
    let client = HttpClient::new(server.base_url.clone());
    (server, client)
}

async fn scalar_i64(app: &Application, conn: &str, sql: &str) -> i64 {
    let conn = conn.to_owned();
    let sql = sql.to_owned();
    app.scope(async move || -> laravel::Result<i64> {
        Ok(db::connection(&conn)?
            .query(AssertSqlSafe(sql))
            .scalar::<i64>()
            .await?
            .unwrap_or(-1))
    })
    .await
    .expect("scalar query")
}

async fn seed_billing_plan(app: &Application, plan_key: &str, features: &[&str]) {
    let features_json = serde_json::to_string(features).expect("features json");
    let plan_uuid = Uuid::now_v7().to_string();
    let plan_key = plan_key.to_owned();
    app.scope(async move || -> laravel::Result<()> {
        db::connection("admin")?
            .query(AssertSqlSafe(format!(
                "INSERT INTO billing_plans (id, plan_key, name, description, features, is_free, active, sort_order, metadata) \
                 VALUES ('{plan_uuid}', '{plan_key}', 'Pro Plan', 'Phase 4 Rep plan', '{features_json}'::jsonb, false, true, 1, '{{}}'::jsonb) \
                 ON CONFLICT (plan_key) DO UPDATE SET active = true, features = EXCLUDED.features"
            )))
            .statement()
            .await?;
        Ok(())
    })
    .await
    .expect("seed billing plan");
}

async fn seed_abacate_pending_payment(
    app: &Application,
    account_id: &str,
    provider_customer_id: &str,
    provider_payment_id: &str,
    plan_key: &str,
) {
    let account_id = account_id.to_owned();
    let provider_customer_id = provider_customer_id.to_owned();
    let provider_payment_id = provider_payment_id.to_owned();
    let plan_key = plan_key.to_owned();
    app.scope(async move || -> laravel::Result<()> {
        let admin = db::connection("admin")?;
        let existing_cus = admin
            .query(AssertSqlSafe(format!(
                "SELECT id FROM billing_customers \
                 WHERE account_id = '{account_id}'::uuid AND provider = 'abacate_pay' AND environment = 'sandbox'"
            )))
            .scalar::<Uuid>()
            .await?;
        let cus_id = if let Some(id) = existing_cus {
            id
        } else {
            let new_id = Uuid::now_v7();
            admin
                .query(AssertSqlSafe(format!(
                    "INSERT INTO billing_customers (id, account_id, provider, environment, provider_customer_id, billing_email) \
                     VALUES ('{new_id}', '{account_id}'::uuid, 'abacate_pay', 'sandbox', '{provider_customer_id}', '')"
                )))
                .statement()
                .await?;
            new_id
        };
        let pay_id = Uuid::now_v7();
        admin
            .query(AssertSqlSafe(format!(
                "INSERT INTO billing_payments ( \
                    id, account_id, billing_customer_id, provider, environment, provider_payment_id, \
                    plan_key, kind, status, amount_minor, refunded_minor, currency \
                 ) VALUES ( \
                    '{pay_id}', '{account_id}'::uuid, '{cus_id}', 'abacate_pay', 'sandbox', '{provider_payment_id}', \
                    '{plan_key}', 'one_time', 'pending', 1990, 0, 'BRL' \
                 )"
            )))
            .statement()
            .await?;
        Ok(())
    })
    .await
    .expect("seed abacate pending payment");
}

async fn register_user(client: &HttpClient, name: &str, email: &str, password: &str) -> String {
    let resp = client
        .post_json(
            "/register",
            json!({
                "name": name,
                "email": email,
                "password": password,
                "password_confirmation": password,
            }),
        )
        .await;
    let status = resp.status();
    let body = resp.text().await.unwrap_or_default();
    assert!(
        status == StatusCode::CREATED || status == StatusCode::OK || status.is_redirection(),
        "register {email} failed ({status}): {body}"
    );
    json_body(&body)["userId"]
        .as_str()
        .unwrap_or_default()
        .to_owned()
}

async fn create_tenant(client: &HttpClient, name: &str) -> String {
    let resp = client
        .post_json("/organizations", json!({ "name": name }))
        .await;
    let status = resp.status();
    let body = resp.text().await.unwrap_or_default();
    assert_eq!(status, StatusCode::CREATED, "create tenant {name}: {body}");
    json_body(&body)["account"]["id"]
        .as_str()
        .expect("created account id")
        .to_owned()
}

fn json_body(text: &str) -> Value {
    serde_json::from_str::<Value>(text).unwrap_or(Value::Null)
}

fn hmac_sha256_base64(secret: &str, message: &[u8]) -> String {
    let mut mac = Hmac::<Sha256>::new_from_slice(secret.as_bytes()).expect("hmac key");
    mac.update(message);
    BASE64_STANDARD.encode(mac.finalize().into_bytes())
}

fn polar_signature(secret: &str, webhook_id: &str, timestamp: i64, body: &[u8]) -> String {
    let key = secret.strip_prefix("whsec_").unwrap_or(secret);
    let key_bytes = BASE64_STANDARD.decode(key).expect("base64 polar secret");
    let mut signed = format!("{webhook_id}.{timestamp}.").into_bytes();
    signed.extend_from_slice(body);
    let mut mac = Hmac::<Sha256>::new_from_slice(&key_bytes).expect("hmac key");
    mac.update(&signed);
    format!("v1,{}", BASE64_STANDARD.encode(mac.finalize().into_bytes()))
}

fn signed_path_from_url(signed_url: &str) -> String {
    signed_url
        .split_once("://")
        .and_then(|(_, rest)| rest.find('/').map(|idx| &rest[idx..]))
        .unwrap_or(signed_url)
        .to_owned()
}

fn replace_query_param(path: &str, key: &str, value: &str) -> String {
    let (base, query) = path.split_once('?').expect("query string");
    let mut replaced = false;
    let pairs = query
        .split('&')
        .map(|part| {
            let (k, v) = part.split_once('=').unwrap_or((part, ""));
            if k == key {
                replaced = true;
                format!("{k}={value}")
            } else {
                format!("{k}={v}")
            }
        })
        .collect::<Vec<_>>();
    assert!(replaced, "query param {key} not found in {path}");
    format!("{base}?{}", pairs.join("&"))
}

fn build_reconcile_service(
    stripe_base: &str,
    abacate_base: &str,
    polar_base: &str,
    woovi_base: &str,
) -> BillingService {
    let mut registry = BillingProviderRegistry::new();
    let http = reqwest::Client::new();
    registry.register(Arc::new(HttpStubStripeProvider {
        base_url: stripe_base.to_owned(),
        http: http.clone(),
    }));
    registry.register(Arc::new(HttpStubAbacateProvider {
        base_url: abacate_base.to_owned(),
        http,
    }));
    let polar_cfg = PolarConfig::new(
        POLAR_ACCESS_TOKEN,
        POLAR_WEBHOOK_SECRET,
        BillingEnvironment::Sandbox,
    )
    .with_api_base_url(polar_base);
    registry.register(Arc::new(
        PolarBillingProvider::new(polar_cfg).expect("polar provider"),
    ));
    let woovi_cfg = WooviConfig::new(WOOVI_APP_ID, BillingEnvironment::Sandbox)
        .webhook_hmac_secret(WOOVI_WEBHOOK_HMAC_SECRET)
        .api_base_url(woovi_base);
    registry.register(Arc::new(
        WooviBillingProvider::new(woovi_cfg).expect("woovi provider"),
    ));
    let cipher = Arc::new(
        BillingPiiCipher::from_base64_key("k1", BILLING_PII_KEY, BILLING_PII_HASH_KEY)
            .expect("billing pii cipher"),
    );
    BillingService::new(registry, cipher, BillingConfig::default())
}

async fn webhook_event_row(app: &Application, provider: &str, event_id: &str) -> (Uuid, String, i32, Option<String>) {
    let provider = provider.to_owned();
    let event_id = event_id.to_owned();
    app.scope(async move || -> laravel::Result<(Uuid, String, i32, Option<String>)> {
        let row = db::connection("admin")?
            .query(AssertSqlSafe(format!(
                "SELECT id, status, attempts, error FROM billing_webhook_events \
                 WHERE provider = '{provider}' AND provider_event_id = '{event_id}'"
            )))
            .select_one()
            .await?
            .expect("webhook event row");
        Ok((
            row.try_get::<Uuid>(0).expect("id"),
            row.try_get::<String>(1).expect("status"),
            row.try_get::<i32>(2).expect("attempts"),
            row.try_get::<Option<String>>(3).expect("error"),
        ))
    })
    .await
    .expect("fetch webhook event row")
}

async fn assert_zero_billing_tables(app: &Application, label: &str) {
    for table in [
        "billing_webhook_events",
        "billing_subscriptions",
        "billing_payments",
        "account_entitlements",
    ] {
        let count = scalar_i64(app, "admin", &format!("SELECT count(*) FROM {table}")).await;
        assert_eq!(count, 0, "{label}: expected {table} count == 0, got {count}");
    }
}

fn stripe_sub_mock_body(sub_id: &str, account_id: &str, customer_id: &str, ts: i64) -> Value {
    json!({
        "id": sub_id,
        "customer": customer_id,
        "status": "active",
        "current_period_start": ts,
        "current_period_end": ts + 2_592_000,
        "cancel_at_period_end": false,
        "metadata": { "account_id": account_id, "plan_key": "pro" },
        "items": {
            "data": [{
                "price": {
                    "id": "price_phase4_pro",
                    "unit_amount": 4900,
                    "currency": "usd",
                    "recurring": { "interval": "month" }
                }
            }]
        }
    })
}

fn abacate_pay_mock_body(pay_id: &str, account_id: &str, customer_id: &str, ts: i64) -> Value {
    json!({
        "data": {
            "id": pay_id,
            "status": "PAID",
            "amount": 1990,
            "currency": "BRL",
            "customerId": customer_id,
            "metadata": { "account_id": account_id, "plan_key": "pro" },
            "paidAt": rfc3339(ts),
            "updatedAt": rfc3339(ts),
        },
        "success": true,
        "error": null
    })
}

fn polar_sub_mock_body(sub_id: &str, account_id: &str, customer_id: &str, ts: i64) -> Value {
    json!({
        "id": sub_id,
        "status": "active",
        "currency": "usd",
        "amount": 4900,
        "recurring_interval": "month",
        "customer_id": customer_id,
        "product_price_id": "price_polar_phase4",
        "current_period_start": rfc3339(ts),
        "current_period_end": rfc3339(ts + 2_592_000),
        "cancel_at_period_end": false,
        "metadata": { "account_id": account_id, "plan_key": "pro" }
    })
}

fn woovi_sub_mock_body(sub_id: &str, account_id: &str, customer_id: &str) -> Value {
    json!({
        "subscription": {
            "id": sub_id,
            "status": "ACTIVE",
            "value": 4990,
            "currency": "BRL",
            "type": "PIX_RECURRING",
            "frequency": "MONTHLY",
            "customer": { "correlationID": customer_id },
            "pixRecurring": { "status": "ACTIVE" },
            "additionalInfo": [
                { "key": "account_id", "value": account_id },
                { "key": "plan_key", "value": "pro" }
            ]
        }
    })
}

// ---------------------------------------------------------------------------
// Test 1: 4-provider webhook forgery, replay, retry, and fail-closed
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_p4_rep_01_webhook_forgery_replay_retry_and_fail_closed_all_4_providers() {
    let _guard = E2E_LOCK.lock().await;
    let app_handle = phase4_rep_app().await;
    let db_name = "kit_p4_rep_01";
    prepare_database(db_name).await;

    let migrate_envs = [
        ("BILLING_PII_KEY", BILLING_PII_KEY),
        ("BILLING_PII_HASH_KEY", BILLING_PII_HASH_KEY),
    ];
    run_app_migrate(
        &app_handle.binary,
        &app_handle.app_dir,
        db_name,
        &migrate_envs,
    );

    let app = db_app(db_name);
    seed_billing_plan(&app, "pro", &["pro.feature"]).await;

    let stripe_mock = StatusMockApi::start().await;
    let abacate_mock = StatusMockApi::start().await;
    let polar_mock = StatusMockApi::start().await;
    let woovi_mock = StatusMockApi::start().await;
    woovi_mock.set(
        "GET",
        "/api/v1/webhook/public-keys",
        json!({ "publicKeys": [] }),
    );

    let mut envs = base_envs(db_name);
    envs.extend([
        ("STRIPE_API_KEY", STRIPE_API_KEY.to_owned()),
        ("STRIPE_WEBHOOK_SECRET", STRIPE_WEBHOOK_SECRET.to_owned()),
        ("STRIPE_API_BASE_URL", stripe_mock.base_url.clone()),
        ("ABACATEPAY_API_KEY", ABACATE_API_KEY.to_owned()),
        (
            "ABACATEPAY_WEBHOOK_SECRET",
            ABACATE_WEBHOOK_SECRET.to_owned(),
        ),
        (
            "ABACATEPAY_WEBHOOK_PUBLIC_KEY",
            ABACATE_WEBHOOK_PUBLIC_KEY.to_owned(),
        ),
        (
            "ABACATEPAY_API_BASE_URL",
            format!("{}/v2", abacate_mock.base_url),
        ),
        ("POLAR_ACCESS_TOKEN", POLAR_ACCESS_TOKEN.to_owned()),
        ("POLAR_WEBHOOK_SECRET", POLAR_WEBHOOK_SECRET.to_owned()),
        ("POLAR_API_BASE_URL", polar_mock.base_url.clone()),
        ("WOOVI_APP_ID", WOOVI_APP_ID.to_owned()),
        (
            "WOOVI_WEBHOOK_HMAC_SECRET",
            WOOVI_WEBHOOK_HMAC_SECRET.to_owned(),
        ),
        ("WOOVI_API_BASE_URL", woovi_mock.base_url.clone()),
    ]);
    let (server, client) = boot_server(app_handle, PHASE4_REP_PORT, &envs).await;

    register_user(&client, "Webhook Owner", "webhooks@example.test", "Password123!").await;
    let account_id = create_tenant(&client, "Webhook Tenant").await;

    let ts = now_sec();

    // ---- 1. Fail-closed rejections: tampered signatures, expiry, env mismatch ----
    let stripe_probe = stripe_event(
        "evt_stripe_bad",
        "customer.subscription.updated",
        false,
        ts,
        &json!({ "id": "sub_stripe_bad", "status": "active" }),
    );
    assert_eq!(
        client
            .post_raw(
                "/webhooks/billing/stripe",
                &[("stripe-signature", &format!("t={ts},v1=deadbeef"))],
                stripe_probe.clone(),
            )
            .await
            .status(),
        StatusCode::UNAUTHORIZED,
        "stripe tampered signature must 401"
    );
    let stripe_expired_ts = ts - 600;
    let stripe_expired_sig = stripe_sig_header(STRIPE_WEBHOOK_SECRET, stripe_expired_ts, &stripe_probe);
    assert_eq!(
        client
            .post_raw(
                "/webhooks/billing/stripe",
                &[("stripe-signature", &stripe_expired_sig)],
                stripe_probe,
            )
            .await
            .status(),
        StatusCode::UNAUTHORIZED,
        "stripe expired timestamp must 401"
    );
    let stripe_live_body = stripe_event(
        "evt_stripe_live",
        "customer.subscription.updated",
        true,
        ts,
        &json!({ "id": "sub_stripe_live", "status": "active" }),
    );
    let stripe_live_sig = stripe_sig_header(STRIPE_WEBHOOK_SECRET, ts, &stripe_live_body);
    assert_eq!(
        client
            .post_raw(
                "/webhooks/billing/stripe",
                &[("stripe-signature", &stripe_live_sig)],
                stripe_live_body,
            )
            .await
            .status(),
        StatusCode::UNAUTHORIZED,
        "stripe livemode=true mismatch must 401"
    );

    // AbacatePay: bad X-Webhook-Secret, bad X-Webhook-Signature, devMode=false mismatch
    let ab_probe = abacate_event(
        Some("evt_ab_bad"),
        "checkout.paid",
        true,
        &json!({ "id": "chk_ab_bad", "status": "PAID" }),
    );
    let ab_good_sig = abacate_signature(ABACATE_WEBHOOK_PUBLIC_KEY, &ab_probe);
    assert_eq!(
        client
            .post_raw(
                "/webhooks/billing/abacate-pay",
                &[
                    ("x-webhook-secret", "wrong-secret"),
                    ("x-webhook-signature", &ab_good_sig),
                ],
                ab_probe.clone(),
            )
            .await
            .status(),
        StatusCode::UNAUTHORIZED,
        "abacate bad X-Webhook-Secret must 401"
    );
    assert_eq!(
        client
            .post_raw(
                "/webhooks/billing/abacate-pay",
                &[
                    ("x-webhook-secret", ABACATE_WEBHOOK_SECRET),
                    ("x-webhook-signature", "bm90LWEtdmFsaWQtc2ln"),
                ],
                ab_probe,
            )
            .await
            .status(),
        StatusCode::UNAUTHORIZED,
        "abacate bad X-Webhook-Signature must 401"
    );
    let ab_live_body = abacate_event(
        Some("evt_ab_live"),
        "checkout.paid",
        false,
        &json!({ "id": "chk_ab_live", "status": "PAID" }),
    );
    let ab_live_sig = abacate_signature(ABACATE_WEBHOOK_PUBLIC_KEY, &ab_live_body);
    assert_eq!(
        client
            .post_raw(
                "/webhooks/billing/abacate-pay",
                &[
                    ("x-webhook-secret", ABACATE_WEBHOOK_SECRET),
                    ("x-webhook-signature", &ab_live_sig),
                ],
                ab_live_body,
            )
            .await
            .status(),
        StatusCode::UNAUTHORIZED,
        "abacate devMode=false mismatch must 401"
    );

    // Polar: bad signature, expired timestamp, environment=live mismatch
    let polar_probe = serde_json::to_vec(&json!({
        "type": "subscription.active",
        "data": { "id": "sub_polar_bad", "status": "active", "customer_id": "cus_polar_bad" }
    }))
    .expect("polar probe");
    let polar_expired_ts = ts - 600;
    let polar_expired_sig = polar_signature(
        POLAR_WEBHOOK_SECRET,
        "msg_polar_expired",
        polar_expired_ts,
        &polar_probe,
    );
    assert_eq!(
        client
            .post_raw(
                "/webhooks/billing/polar",
                &[
                    ("webhook-id", "msg_polar_bad"),
                    ("webhook-timestamp", &ts.to_string()),
                    ("webhook-signature", "v1,bm90LXZhbGlk"),
                ],
                polar_probe.clone(),
            )
            .await
            .status(),
        StatusCode::UNAUTHORIZED,
        "polar tampered signature must 401"
    );
    assert_eq!(
        client
            .post_raw(
                "/webhooks/billing/polar",
                &[
                    ("webhook-id", "msg_polar_expired"),
                    ("webhook-timestamp", &polar_expired_ts.to_string()),
                    ("webhook-signature", &polar_expired_sig),
                ],
                polar_probe,
            )
            .await
            .status(),
        StatusCode::UNAUTHORIZED,
        "polar expired timestamp must 401"
    );
    let polar_live_body = serde_json::to_vec(&json!({
        "type": "subscription.active",
        "environment": "live",
        "data": { "id": "sub_polar_live", "status": "active", "customer_id": "cus_polar_live" }
    }))
    .expect("polar live body");
    let polar_live_sig = polar_signature(POLAR_WEBHOOK_SECRET, "msg_polar_live", ts, &polar_live_body);
    assert_eq!(
        client
            .post_raw(
                "/webhooks/billing/polar",
                &[
                    ("webhook-id", "msg_polar_live"),
                    ("webhook-timestamp", &ts.to_string()),
                    ("webhook-signature", &polar_live_sig),
                ],
                polar_live_body,
            )
            .await
            .status(),
        StatusCode::UNAUTHORIZED,
        "polar environment=live mismatch must 401"
    );

    // Woovi: bad x-openpix-signature, bad x-webhook-signature, environment=live mismatch
    let woovi_probe = serde_json::to_vec(&json!({
        "event": "PIX_AUTOMATIC_APPROVED",
        "eventId": "evt_woovi_bad",
        "subscription": { "id": "sub_woovi_bad", "status": "ACTIVE" }
    }))
    .expect("woovi probe");
    assert_eq!(
        client
            .post_raw(
                "/webhooks/billing/woovi",
                &[("x-openpix-signature", "bm90LXZhbGlk")],
                woovi_probe.clone(),
            )
            .await
            .status(),
        StatusCode::UNAUTHORIZED,
        "woovi bad x-openpix-signature must 401"
    );
    assert_eq!(
        client
            .post_raw(
                "/webhooks/billing/woovi",
                &[("x-webhook-signature", "bm90LXZhbGlk")],
                woovi_probe,
            )
            .await
            .status(),
        StatusCode::UNAUTHORIZED,
        "woovi bad x-webhook-signature must 401"
    );
    let woovi_live_body = serde_json::to_vec(&json!({
        "event": "PIX_AUTOMATIC_APPROVED",
        "eventId": "evt_woovi_live",
        "environment": "live",
        "subscription": { "id": "sub_woovi_live", "status": "ACTIVE" }
    }))
    .expect("woovi live body");
    let woovi_live_sig = hmac_sha256_base64(WOOVI_WEBHOOK_HMAC_SECRET, &woovi_live_body);
    assert_eq!(
        client
            .post_raw(
                "/webhooks/billing/woovi",
                &[("x-openpix-signature", &woovi_live_sig)],
                woovi_live_body,
            )
            .await
            .status(),
        StatusCode::UNAUTHORIZED,
        "woovi environment=live mismatch must 401"
    );

    assert_zero_billing_tables(&app, "after forgery/expiry/env-mismatch rejections").await;

    // ---- 2. Missing webhook secrets server on 18022 -> HTTP 500 + zero rows ----
    let mut nosecret_envs = base_envs(db_name);
    nosecret_envs.extend([
        ("STRIPE_API_KEY", STRIPE_API_KEY.to_owned()),
        ("STRIPE_API_BASE_URL", stripe_mock.base_url.clone()),
        ("ABACATEPAY_API_KEY", ABACATE_API_KEY.to_owned()),
        (
            "ABACATEPAY_API_BASE_URL",
            format!("{}/v2", abacate_mock.base_url),
        ),
        ("POLAR_ACCESS_TOKEN", POLAR_ACCESS_TOKEN.to_owned()),
        ("POLAR_API_BASE_URL", polar_mock.base_url.clone()),
        ("WOOVI_APP_ID", WOOVI_APP_ID.to_owned()),
        ("WOOVI_API_BASE_URL", woovi_mock.base_url.clone()),
    ]);
    let (nosecret_server, nosecret_client) =
        boot_server(app_handle, PHASE4_REP_NOSECRET_PORT, &nosecret_envs).await;

    assert_eq!(
        nosecret_client
            .post_raw(
                "/webhooks/billing/stripe",
                &[("stripe-signature", &format!("t={ts},v1=deadbeef"))],
                b"{}".to_vec(),
            )
            .await
            .status(),
        StatusCode::INTERNAL_SERVER_ERROR,
        "stripe missing secret must 500"
    );
    assert_eq!(
        nosecret_client
            .post_raw(
                "/webhooks/billing/abacate-pay",
                &[
                    ("x-webhook-secret", "any"),
                    ("x-webhook-signature", "YW55"),
                ],
                b"{}".to_vec(),
            )
            .await
            .status(),
        StatusCode::INTERNAL_SERVER_ERROR,
        "abacate missing secret must 500"
    );
    assert_eq!(
        nosecret_client
            .post_raw(
                "/webhooks/billing/polar",
                &[
                    ("webhook-id", "msg_ns"),
                    ("webhook-timestamp", &ts.to_string()),
                    ("webhook-signature", "v1,YW55"),
                ],
                b"{}".to_vec(),
            )
            .await
            .status(),
        StatusCode::INTERNAL_SERVER_ERROR,
        "polar missing secret must 500"
    );
    assert_eq!(
        nosecret_client
            .post_raw(
                "/webhooks/billing/woovi",
                &[("x-openpix-signature", "YW55")],
                b"{}".to_vec(),
            )
            .await
            .status(),
        StatusCode::INTERNAL_SERVER_ERROR,
        "woovi missing HMAC secret must 500"
    );
    nosecret_server.stop().await;

    assert_eq!(
        scalar_i64(&app, "admin", "SELECT count(*) FROM billing_webhook_events").await,
        0,
        "missing-secret rejections must persist 0 webhook events"
    );

    // ---- 3. Idempotent duplicate replay (3x POST) across ALL 4 providers ----
    let stripe_rep_sub = "sub_stripe_rep_1";
    let stripe_rep_evt = "evt_stripe_rep_1";
    stripe_mock.set(
        "GET",
        &format!("/v1/subscriptions/{stripe_rep_sub}"),
        stripe_sub_mock_body(stripe_rep_sub, &account_id, "cus_stripe_rep", ts),
    );
    let stripe_rep_body = stripe_event(
        stripe_rep_evt,
        "customer.subscription.updated",
        false,
        ts,
        &json!({ "id": stripe_rep_sub, "status": "active", "customer": "cus_stripe_rep" }),
    );
    let stripe_rep_sig = stripe_sig_header(STRIPE_WEBHOOK_SECRET, ts, &stripe_rep_body);

    let ab_rep_pay = "chk_ab_rep_1";
    let ab_rep_evt = "evt_ab_rep_1";
    seed_abacate_pending_payment(&app, &account_id, "cus_ab_rep", ab_rep_pay, "pro").await;
    abacate_mock.set(
        "GET",
        &format!("/v2/checkouts/get?id={ab_rep_pay}"),
        abacate_pay_mock_body(ab_rep_pay, &account_id, "cus_ab_rep", ts),
    );
    let ab_rep_body = abacate_event(
        Some(ab_rep_evt),
        "checkout.paid",
        true,
        &json!({ "id": ab_rep_pay, "status": "PAID", "customerId": "cus_ab_rep", "updatedAt": rfc3339(ts) }),
    );
    let ab_rep_sig = abacate_signature(ABACATE_WEBHOOK_PUBLIC_KEY, &ab_rep_body);

    let polar_rep_sub = "sub_polar_rep_1";
    let polar_rep_evt = "msg_polar_rep_1";
    polar_mock.set(
        "GET",
        &format!("/v1/subscriptions/{polar_rep_sub}"),
        polar_sub_mock_body(polar_rep_sub, &account_id, "cus_polar_rep", ts),
    );
    let polar_rep_body = serde_json::to_vec(&json!({
        "type": "subscription.active",
        "data": { "id": polar_rep_sub, "status": "active", "customer_id": "cus_polar_rep" }
    }))
    .expect("polar rep body");
    let polar_rep_sig = polar_signature(POLAR_WEBHOOK_SECRET, polar_rep_evt, ts, &polar_rep_body);

    let woovi_rep_sub = "sub_woovi_rep_1";
    let woovi_rep_evt = "evt_woovi_rep_1";
    woovi_mock.set(
        "GET",
        &format!("/api/v1/subscriptions/{woovi_rep_sub}"),
        woovi_sub_mock_body(woovi_rep_sub, &account_id, "cus_woovi_rep"),
    );
    let woovi_rep_body = serde_json::to_vec(&json!({
        "event": "PIX_AUTOMATIC_APPROVED",
        "eventId": woovi_rep_evt,
        "subscription": { "id": woovi_rep_sub, "status": "ACTIVE", "pixRecurring": { "status": "ACTIVE" } }
    }))
    .expect("woovi rep body");
    let woovi_rep_sig = hmac_sha256_base64(WOOVI_WEBHOOK_HMAC_SECRET, &woovi_rep_body);

    type ReplayCase<'a> = (
        &'a str,
        &'a str,
        Vec<(&'a str, &'a str)>,
        Vec<u8>,
        &'a StatusMockApi,
        &'a str,
        &'a str,
    );
    let ts_str = ts.to_string();
    let replay_cases: Vec<ReplayCase<'_>> = vec![
        (
            "stripe",
            "/webhooks/billing/stripe",
            vec![("stripe-signature", stripe_rep_sig.as_str())],
            stripe_rep_body,
            &stripe_mock,
            stripe_rep_sub,
            stripe_rep_evt,
        ),
        (
            "abacate_pay",
            "/webhooks/billing/abacate-pay",
            vec![
                ("x-webhook-secret", ABACATE_WEBHOOK_SECRET),
                ("x-webhook-signature", ab_rep_sig.as_str()),
            ],
            ab_rep_body,
            &abacate_mock,
            ab_rep_pay,
            ab_rep_evt,
        ),
        (
            "polar",
            "/webhooks/billing/polar",
            vec![
                ("webhook-id", polar_rep_evt),
                ("webhook-timestamp", ts_str.as_str()),
                ("webhook-signature", polar_rep_sig.as_str()),
            ],
            polar_rep_body,
            &polar_mock,
            polar_rep_sub,
            polar_rep_evt,
        ),
        (
            "woovi",
            "/webhooks/billing/woovi",
            vec![("x-openpix-signature", woovi_rep_sig.as_str())],
            woovi_rep_body,
            &woovi_mock,
            woovi_rep_sub,
            woovi_rep_evt,
        ),
    ];

    for (provider, path, headers, body, mock, entity_id, event_id) in replay_cases {
        for attempt in 0..3 {
            let resp = client.post_raw(path, &headers, body.clone()).await;
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            assert_eq!(status, StatusCode::OK, "{provider} replay #{attempt}: {text}");
            let expected_dup = attempt > 0;
            assert_eq!(
                json_body(&text)["duplicate"],
                expected_dup,
                "{provider} replay #{attempt} duplicate flag: {text}"
            );
        }
        let (_, evt_status, evt_attempts, evt_err) = webhook_event_row(&app, provider, event_id).await;
        assert_eq!(evt_status, "processed", "{provider} replay event status");
        assert_eq!(evt_attempts, 1, "{provider} replay event attempts");
        assert!(evt_err.is_none(), "{provider} replay event error must be NULL");
        assert_eq!(
            mock.count_requests_containing(entity_id),
            1,
            "{provider} reconcile endpoint must be hit exactly once on 3x delivery"
        );
    }

    assert_eq!(
        scalar_i64(&app, "admin", "SELECT count(*) FROM billing_subscriptions").await,
        3,
        "expected 3 subscriptions (stripe, polar, woovi)"
    );
    assert_eq!(
        scalar_i64(&app, "admin", "SELECT count(*) FROM billing_payments").await,
        1,
        "expected 1 payment (abacate_pay)"
    );
    let rep_entitlements = scalar_i64(
        &app,
        "admin",
        &format!(
            "SELECT count(*) FROM account_entitlements \
             WHERE account_id = '{account_id}'::uuid AND feature_key = 'pro.feature' AND revoked_at IS NULL"
        ),
    )
    .await;
    assert_eq!(
        rep_entitlements, 4,
        "expected exactly 4 non-duplicate pro.feature entitlements (1 per provider)"
    );

    // ---- 4. Transient 503 failure -> failed row -> atomic HTTP retry (P4-F1 fix) -> no-op replay ----
    let stripe_rt_sub = "sub_stripe_retry_1";
    let stripe_rt_evt = "evt_stripe_retry_1";
    stripe_mock.set_with_status(
        "GET",
        &format!("/v1/subscriptions/{stripe_rt_sub}"),
        AxumStatusCode::SERVICE_UNAVAILABLE,
        json!({ "error": { "message": "upstream unavailable" } }),
    );
    let stripe_rt_body = stripe_event(
        stripe_rt_evt,
        "customer.subscription.updated",
        false,
        ts,
        &json!({ "id": stripe_rt_sub, "status": "active", "customer": "cus_stripe_rep" }),
    );
    let stripe_rt_sig = stripe_sig_header(STRIPE_WEBHOOK_SECRET, ts, &stripe_rt_body);

    let ab_rt_pay = "chk_ab_retry_1";
    let ab_rt_evt = "evt_ab_retry_1";
    abacate_mock.set_with_status(
        "GET",
        &format!("/v2/checkouts/get?id={ab_rt_pay}"),
        AxumStatusCode::SERVICE_UNAVAILABLE,
        json!({ "error": "upstream unavailable" }),
    );
    let ab_rt_body = abacate_event(
        Some(ab_rt_evt),
        "checkout.paid",
        true,
        &json!({ "id": ab_rt_pay, "status": "PAID", "customerId": "cus_ab_rep", "updatedAt": rfc3339(ts) }),
    );
    let ab_rt_sig = abacate_signature(ABACATE_WEBHOOK_PUBLIC_KEY, &ab_rt_body);

    let polar_rt_sub = "sub_polar_retry_1";
    let polar_rt_evt = "msg_polar_retry_1";
    polar_mock.set_with_status(
        "GET",
        &format!("/v1/subscriptions/{polar_rt_sub}"),
        AxumStatusCode::SERVICE_UNAVAILABLE,
        json!({ "detail": "upstream unavailable" }),
    );
    let polar_rt_body = serde_json::to_vec(&json!({
        "type": "subscription.active",
        "data": { "id": polar_rt_sub, "status": "active", "customer_id": "cus_polar_rep" }
    }))
    .expect("polar rt body");
    let polar_rt_sig = polar_signature(POLAR_WEBHOOK_SECRET, polar_rt_evt, ts, &polar_rt_body);

    let woovi_rt_sub = "sub_woovi_retry_1";
    let woovi_rt_evt = "evt_woovi_retry_1";
    woovi_mock.set_with_status(
        "GET",
        &format!("/api/v1/subscriptions/{woovi_rt_sub}"),
        AxumStatusCode::SERVICE_UNAVAILABLE,
        json!({ "error": "upstream unavailable" }),
    );
    let woovi_rt_body = serde_json::to_vec(&json!({
        "event": "PIX_AUTOMATIC_APPROVED",
        "eventId": woovi_rt_evt,
        "subscription": { "id": woovi_rt_sub, "status": "ACTIVE", "pixRecurring": { "status": "ACTIVE" } }
    }))
    .expect("woovi rt body");
    let woovi_rt_sig = hmac_sha256_base64(WOOVI_WEBHOOK_HMAC_SECRET, &woovi_rt_body);

    let retry_requests = [
        (
            "stripe",
            "/webhooks/billing/stripe",
            vec![("stripe-signature", stripe_rt_sig.as_str())],
            stripe_rt_body.clone(),
            stripe_rt_evt,
            stripe_rt_sub,
        ),
        (
            "abacate_pay",
            "/webhooks/billing/abacate-pay",
            vec![
                ("x-webhook-secret", ABACATE_WEBHOOK_SECRET),
                ("x-webhook-signature", ab_rt_sig.as_str()),
            ],
            ab_rt_body.clone(),
            ab_rt_evt,
            ab_rt_pay,
        ),
        (
            "polar",
            "/webhooks/billing/polar",
            vec![
                ("webhook-id", polar_rt_evt),
                ("webhook-timestamp", ts_str.as_str()),
                ("webhook-signature", polar_rt_sig.as_str()),
            ],
            polar_rt_body.clone(),
            polar_rt_evt,
            polar_rt_sub,
        ),
        (
            "woovi",
            "/webhooks/billing/woovi",
            vec![("x-openpix-signature", woovi_rt_sig.as_str())],
            woovi_rt_body.clone(),
            woovi_rt_evt,
            woovi_rt_sub,
        ),
    ];

    // Pass 1: upstream mock 503 -> HTTP 502, DB status='failed', attempts=1, error IS NOT NULL.
    let mut failed_event_ids: Vec<(&str, Uuid, &str)> = Vec::new();
    for (provider, path, headers, body, event_id, entity_id) in &retry_requests {
        let resp = client.post_raw(path, headers, body.clone()).await;
        assert_eq!(
            resp.status(),
            StatusCode::BAD_GATEWAY,
            "{provider} pass 1 transient 503 must return 502"
        );
        let (evt_uuid, evt_status, evt_attempts, evt_err) =
            webhook_event_row(&app, provider, event_id).await;
        assert_eq!(evt_status, "failed", "{provider} pass 1 failed row status");
        assert_eq!(evt_attempts, 1, "{provider} pass 1 failed row attempts");
        assert!(
            evt_err.is_some(),
            "{provider} pass 1 failed row error must be non-null"
        );
        failed_event_ids.push((provider, evt_uuid, entity_id));
    }

    // Zero new subscriptions, payments, or entitlements from Pass 1 503 failures.
    assert_eq!(
        scalar_i64(&app, "admin", "SELECT count(*) FROM billing_subscriptions").await,
        3,
        "pass 1 503 failure must create 0 new subscriptions"
    );
    assert_eq!(
        scalar_i64(&app, "admin", "SELECT count(*) FROM billing_payments").await,
        1,
        "pass 1 503 failure must create 0 new payments"
    );
    assert_eq!(
        scalar_i64(
            &app,
            "admin",
            &format!(
                "SELECT count(*) FROM account_entitlements \
                 WHERE account_id = '{account_id}'::uuid AND revoked_at IS NULL"
            ),
        )
        .await,
        4,
        "pass 1 503 failure must create 0 new entitlements"
    );

    // Pass 2: HTTP retry while upstream mock is STILL 503 -> HTTP 502, stays 'failed', attempts=2.
    for (idx, (provider, path, headers, body, event_id, _entity_id)) in
        retry_requests.iter().enumerate()
    {
        let resp = client.post_raw(path, headers, body.clone()).await;
        assert_eq!(
            resp.status(),
            StatusCode::BAD_GATEWAY,
            "{provider} pass 2 retry while still 503 must return 502"
        );
        let (evt_uuid, evt_status, evt_attempts, evt_err) =
            webhook_event_row(&app, provider, event_id).await;
        assert_eq!(
            evt_uuid, failed_event_ids[idx].1,
            "{provider} pass 2 must reuse original event row uuid"
        );
        assert_eq!(evt_status, "failed", "{provider} pass 2 row must stay failed");
        assert_eq!(evt_attempts, 2, "{provider} pass 2 attempts must increment to 2");
        assert!(
            evt_err.is_some(),
            "{provider} pass 2 failed row error must stay non-null"
        );
    }

    assert_eq!(
        scalar_i64(&app, "admin", "SELECT count(*) FROM billing_subscriptions").await,
        3,
        "pass 2 503 retry must create 0 new subscriptions"
    );
    assert_eq!(
        scalar_i64(&app, "admin", "SELECT count(*) FROM billing_payments").await,
        1,
        "pass 2 503 retry must create 0 new payments"
    );
    assert_eq!(
        scalar_i64(
            &app,
            "admin",
            &format!(
                "SELECT count(*) FROM account_entitlements \
                 WHERE account_id = '{account_id}'::uuid AND revoked_at IS NULL"
            ),
        )
        .await,
        4,
        "pass 2 503 retry must create 0 new entitlements"
    );

    // Restore all 4 mocks to 200 OK and seed AbacatePay pending payment before Pass 3.
    stripe_mock.set(
        "GET",
        &format!("/v1/subscriptions/{stripe_rt_sub}"),
        stripe_sub_mock_body(stripe_rt_sub, &account_id, "cus_stripe_rep", ts),
    );
    abacate_mock.set(
        "GET",
        &format!("/v2/checkouts/get?id={ab_rt_pay}"),
        abacate_pay_mock_body(ab_rt_pay, &account_id, "cus_ab_rep", ts),
    );
    polar_mock.set(
        "GET",
        &format!("/v1/subscriptions/{polar_rt_sub}"),
        polar_sub_mock_body(polar_rt_sub, &account_id, "cus_polar_rep", ts),
    );
    woovi_mock.set(
        "GET",
        &format!("/api/v1/subscriptions/{woovi_rt_sub}"),
        woovi_sub_mock_body(woovi_rt_sub, &account_id, "cus_woovi_rep"),
    );
    seed_abacate_pending_payment(&app, &account_id, "cus_ab_rep", ab_rt_pay, "pro").await;

    // Pass 3: HTTP retry after upstream recovers -> HTTP 200, duplicate=false, original eventId,
    // DB status='processed', attempts=3, error IS NULL.
    for (idx, (provider, path, headers, body, event_id, _entity_id)) in
        retry_requests.iter().enumerate()
    {
        let resp = client.post_raw(path, headers, body.clone()).await;
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        let json = json_body(&text);
        let expected_uuid = failed_event_ids[idx].1;
        assert_eq!(status, StatusCode::OK, "{provider} pass 3 HTTP retry: {text}");
        assert_eq!(json["ok"], true, "{provider} pass 3 ok flag: {text}");
        assert_eq!(
            json["duplicate"], false,
            "{provider} pass 3 duplicate flag must be false: {text}"
        );
        assert_eq!(
            json["eventId"].as_str(),
            Some(expected_uuid.to_string().as_str()),
            "{provider} pass 3 eventId must match original failed row uuid: {text}"
        );

        let (evt_uuid, evt_status, evt_attempts, evt_err) =
            webhook_event_row(&app, provider, event_id).await;
        assert_eq!(evt_uuid, expected_uuid, "{provider} pass 3 event uuid");
        assert_eq!(
            evt_status, "processed",
            "{provider} pass 3 retry status must be processed"
        );
        assert_eq!(evt_attempts, 3, "{provider} pass 3 retry attempts must be 3");
        assert!(evt_err.is_none(), "{provider} pass 3 retry error must be NULL");
    }

    assert_eq!(
        scalar_i64(&app, "admin", "SELECT count(*) FROM billing_subscriptions").await,
        6,
        "expected 6 subscriptions total after pass 3 HTTP retry"
    );
    assert_eq!(
        scalar_i64(
            &app,
            "admin",
            "SELECT count(*) FROM billing_payments WHERE status = 'succeeded'",
        )
        .await,
        2,
        "expected 2 paid payments total after pass 3 HTTP retry"
    );
    let total_entitlements = scalar_i64(
        &app,
        "admin",
        &format!(
            "SELECT count(*) FROM account_entitlements \
             WHERE account_id = '{account_id}'::uuid AND feature_key = 'pro.feature' AND revoked_at IS NULL"
        ),
    )
    .await;
    assert_eq!(
        total_entitlements, 8,
        "expected 8 active pro.feature entitlements (4 replay + 4 retry)"
    );

    // Pass 4: subsequent HTTP replay on already processed rows -> duplicate=true, eventId=null,
    // 0 extra mock hits, attempts unchanged (3).
    for (provider, path, headers, body, event_id, entity_id) in &retry_requests {
        let hits_before = match *provider {
            "stripe" => stripe_mock.count_requests_containing(entity_id),
            "abacate_pay" => abacate_mock.count_requests_containing(entity_id),
            "polar" => polar_mock.count_requests_containing(entity_id),
            "woovi" => woovi_mock.count_requests_containing(entity_id),
            _ => unreachable!(),
        };
        let resp = client.post_raw(path, headers, body.clone()).await;
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        let json = json_body(&text);
        assert_eq!(status, StatusCode::OK, "{provider} pass 4 HTTP replay: {text}");
        assert_eq!(json["ok"], true, "{provider} pass 4 ok flag: {text}");
        assert_eq!(
            json["duplicate"], true,
            "{provider} pass 4 duplicate flag must be true: {text}"
        );
        assert!(
            json["eventId"].is_null(),
            "{provider} pass 4 eventId must be null: {text}"
        );
        let hits_after = match *provider {
            "stripe" => stripe_mock.count_requests_containing(entity_id),
            "abacate_pay" => abacate_mock.count_requests_containing(entity_id),
            "polar" => polar_mock.count_requests_containing(entity_id),
            "woovi" => woovi_mock.count_requests_containing(entity_id),
            _ => unreachable!(),
        };
        assert_eq!(
            hits_after, hits_before,
            "{provider} pass 4 HTTP replay must not re-fetch provider"
        );
        let (_, evt_status, evt_attempts, evt_err) =
            webhook_event_row(&app, provider, event_id).await;
        assert_eq!(evt_status, "processed", "{provider} pass 4 status");
        assert_eq!(
            evt_attempts, 3,
            "{provider} pass 4 replay must leave attempts at 3"
        );
        assert!(evt_err.is_none(), "{provider} pass 4 error must remain NULL");
    }

    // Pass 5: direct BillingService::reconcile_webhook_event(evt_uuid) under app_user on already
    // processed rows -> Ok(()), 0 extra mock hits, attempts unchanged (3).
    let billing_svc = build_reconcile_service(
        &stripe_mock.base_url,
        &abacate_mock.base_url,
        &polar_mock.base_url,
        &woovi_mock.base_url,
    );
    let app_user = db_app_as_app_user(db_name);
    for (provider, evt_uuid, entity_id) in &failed_event_ids {
        let event_id = match *provider {
            "stripe" => stripe_rt_evt,
            "abacate_pay" => ab_rt_evt,
            "polar" => polar_rt_evt,
            "woovi" => woovi_rt_evt,
            _ => unreachable!(),
        };
        let hits_before = match *provider {
            "stripe" => stripe_mock.count_requests_containing(entity_id),
            "abacate_pay" => abacate_mock.count_requests_containing(entity_id),
            "polar" => polar_mock.count_requests_containing(entity_id),
            "woovi" => woovi_mock.count_requests_containing(entity_id),
            _ => unreachable!(),
        };
        let svc = &billing_svc;
        let id = *evt_uuid;
        app_user
            .scope(async move || svc.reconcile_webhook_event(id).await)
            .await
            .unwrap_or_else(|e| panic!("{provider} pass 5 direct reconcile no-op failed: {e}"));
        let hits_after = match *provider {
            "stripe" => stripe_mock.count_requests_containing(entity_id),
            "abacate_pay" => abacate_mock.count_requests_containing(entity_id),
            "polar" => polar_mock.count_requests_containing(entity_id),
            "woovi" => woovi_mock.count_requests_containing(entity_id),
            _ => unreachable!(),
        };
        assert_eq!(
            hits_after, hits_before,
            "{provider} pass 5 direct reconcile on processed event must not re-fetch provider"
        );
        let (_, evt_status, evt_attempts, evt_err) =
            webhook_event_row(&app, provider, event_id).await;
        assert_eq!(evt_status, "processed", "{provider} pass 5 status");
        assert_eq!(
            evt_attempts, 3,
            "{provider} pass 5 direct reconcile on processed row must preserve attempts at 3"
        );
        assert!(evt_err.is_none(), "{provider} pass 5 error must remain NULL");
    }

    println!(
        "PROOF phase4_rep_01_webhooks_4_providers: forgery_401=all4 expired_401=stripe+polar env_mismatch_401=all4 missing_secret_500=all4 replay_3x_single_reconcile=all4 transient_503_to_502_failed=all4 http_retry_503_attempts2=all4 http_retry_200_processed_attempts3=all4 processed_replay_noop=all4 direct_reconcile_attempts_preserved3=all4 entitlements={total_entitlements}"
    );

    stripe_mock.stop().await;
    abacate_mock.stop().await;
    polar_mock.stop().await;
    woovi_mock.stop().await;
    server.stop().await;
}

// ---------------------------------------------------------------------------
// Test 2: Storage privacy, signed URLs, traversal, MIME/size cap, DSAR RLS
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_p4_rep_02_storage_privacy_signed_urls_traversal_size_cap_and_dsar_isolation() {
    let _guard = E2E_LOCK.lock().await;
    let app_handle = phase4_rep_app().await;
    let db_name = "kit_p4_rep_02";
    prepare_database(db_name).await;

    let migrate_envs = [
        ("BILLING_PII_KEY", BILLING_PII_KEY),
        ("BILLING_PII_HASH_KEY", BILLING_PII_HASH_KEY),
    ];
    run_app_migrate(
        &app_handle.binary,
        &app_handle.app_dir,
        db_name,
        &migrate_envs,
    );

    let storage_tmp = tempfile::tempdir().expect("storage tempdir");
    let storage_root = storage_tmp.path().to_path_buf();
    let max_bytes_str = STORAGE_MAX_UPLOAD_BYTES.to_string();

    let mut envs = base_envs(db_name);
    envs.extend([
        (
            "STORAGE_LOCAL_ROOT",
            storage_root.to_str().expect("utf-8 storage root").to_owned(),
        ),
        (
            "STORAGE_LOCAL_BASE_URL",
            format!("http://127.0.0.1:{PHASE4_REP_PORT}"),
        ),
        ("STORAGE_MAX_UPLOAD_BYTES", max_bytes_str),
    ]);
    let (server, alice) = boot_server(app_handle, PHASE4_REP_PORT, &envs).await;
    let bob = HttpClient::new(server.base_url.clone());
    let anon = HttpClient::new(server.base_url.clone());

    let _alice_user = register_user(&alice, "Alice Storage", "alice.p4@example.test", "Password123!").await;
    let alice_account_id = create_tenant(&alice, "Alice Tenant").await;
    let _bob_user = register_user(&bob, "Bob Storage", "bob.p4@example.test", "Password123!").await;
    let bob_account_id = create_tenant(&bob, "Bob Tenant").await;

    // ---- 1. Alice uploads docs/secret-report.txt -> 201 + file on disk ----
    let secret_payload = b"top-secret phase4 tenant A report";
    let upload = alice
        .post_json(
            "/storage/objects",
            json!({
                "key": "docs/secret-report.txt",
                "contentBase64": BASE64_STANDARD.encode(secret_payload),
                "contentType": "text/plain",
                "originalFilename": "secret-report.txt"
            }),
        )
        .await;
    let upload_status = upload.status();
    let upload_text = upload.text().await.unwrap_or_default();
    assert_eq!(upload_status, StatusCode::CREATED, "alice upload: {upload_text}");
    let object_id = json_body(&upload_text)["object"]["id"]
        .as_str()
        .expect("object id")
        .to_owned();

    let disk_path = storage_root
        .join("tenants")
        .join(&alice_account_id)
        .join("docs/secret-report.txt");
    assert!(disk_path.exists(), "uploaded blob must exist at {}", disk_path.display());

    let app_admin = db_app(db_name);
    let app_user = db_app_as_app_user(db_name);
    assert_eq!(
        scalar_i64(&app_admin, "admin", "SELECT count(*) FROM storage_objects").await,
        1
    );

    // ---- 2. Cross-tenant denial (Bob) ----
    let bob_list = bob.get("/storage/objects").await.json::<Value>().await.expect("bob list");
    assert_eq!(bob_list["objects"].as_array().map(Vec::len), Some(0));
    let bob_prefix = bob
        .get("/storage/objects?prefix=docs")
        .await
        .json::<Value>()
        .await
        .expect("bob prefix list");
    assert_eq!(bob_prefix["objects"].as_array().map(Vec::len), Some(0));
    assert_eq!(
        bob.post_json(
            "/storage/objects/signed-download",
            json!({ "key": "docs/secret-report.txt" }),
        )
        .await
        .status(),
        StatusCode::NOT_FOUND,
        "bob signed-download of alice key must 404"
    );
    assert_eq!(
        bob.request(
            Method::DELETE,
            "/storage/objects",
            &[],
            Some(json!({ "key": "docs/secret-report.txt" })),
            true,
        )
        .await
        .status(),
        StatusCode::NOT_FOUND,
        "bob DELETE /storage/objects by key must 404"
    );
    assert_eq!(
        bob.delete(&format!("/storage/objects/{object_id}"))
            .await
            .status(),
        StatusCode::NOT_FOUND,
        "bob DELETE /storage/objects/{{id}} must 404"
    );

    let bob_account = bob_account_id.parse::<AccountId>().expect("bob account id");
    let bob_storage_rows = app_user
        .scope(async move || -> laravel::Result<i64> {
            with_tenant_tx(bob_account, async move |tx| {
                Ok(db::query!(tx, "SELECT count(*) FROM storage_objects")
                    .scalar::<i64>()
                    .await?
                    .unwrap_or(-1))
            })
            .await
        })
        .await
        .expect("bob storage RLS query");
    assert_eq!(bob_storage_rows, 0, "app_user RLS must hide Alice storage_objects from Bob");

    // ---- 3. Signed URL tampering & expiry ----
    let signed_resp = alice
        .post_json(
            "/storage/objects/signed-download",
            json!({ "key": "docs/secret-report.txt" }),
        )
        .await;
    assert_eq!(signed_resp.status(), StatusCode::OK);
    let signed_url = signed_resp.json::<Value>().await.expect("signed json")["url"]
        .as_str()
        .expect("signed url")
        .to_owned();
    let signed_path = signed_path_from_url(&signed_url);

    let ok_fetch = anon.get(&signed_path).await;
    assert_eq!(ok_fetch.status(), StatusCode::OK);
    assert_eq!(
        ok_fetch
            .headers()
            .get("cache-control")
            .and_then(|v| v.to_str().ok()),
        Some("private, no-store")
    );
    assert_eq!(
        ok_fetch
            .headers()
            .get("x-content-type-options")
            .and_then(|v| v.to_str().ok()),
        Some("nosniff")
    );
    assert_eq!(ok_fetch.bytes().await.unwrap().as_ref(), secret_payload);

    assert_eq!(
        anon.get(&replace_query_param(&signed_path, "sig", "deadbeef"))
            .await
            .status(),
        StatusCode::FORBIDDEN,
        "tampered sig must 403"
    );
    assert_eq!(
        anon.get(&replace_query_param(&signed_path, "expires", "9999999999"))
            .await
            .status(),
        StatusCode::FORBIDDEN,
        "tampered expires must 403"
    );
    assert_eq!(
        anon.get(&replace_query_param(&signed_path, "key", "other.txt"))
            .await
            .status(),
        StatusCode::FORBIDDEN,
        "tampered key must 403"
    );
    assert_eq!(
        anon.request(Method::PUT, &signed_path, &[], None, false)
            .await
            .status(),
        StatusCode::FORBIDDEN,
        "wrong HTTP method PUT on GET-signed URL must 403"
    );

    let local_driver = LocalStorageDriver::new(LocalStorageConfig::new(
        &storage_root,
        STORAGE_LOCAL_SIGNING_SECRET,
        format!("http://127.0.0.1:{PHASE4_REP_PORT}"),
    ))
    .expect("local storage driver");
    let expired_url = local_driver
        .sign_at(
            &format!("tenants/{alice_account_id}/docs/secret-report.txt"),
            &SignedUrlOptions::new(SignedUrlMethod::Get, 5).expect("signed opts"),
            now_sec() - 10,
        )
        .expect("mint expired signed url");
    assert_eq!(
        anon.get(&signed_path_from_url(&expired_url)).await.status(),
        StatusCode::FORBIDDEN,
        "expired signed URL must 403"
    );

    // ---- 4. Path traversal rejection (400) ----
    let traversal_keys = [
        "../escape.txt",
        "nested/../../escape.txt",
        "/etc/passwd",
        r"foo\bar.txt",
        r"..\escape.txt",
        ".laravel-storage-tmp",
    ];
    for bad_key in traversal_keys {
        assert_eq!(
            alice
                .post_json(
                    "/storage/objects",
                    json!({
                        "key": bad_key,
                        "contentBase64": BASE64_STANDARD.encode(b"bad"),
                        "contentType": "text/plain"
                    }),
                )
                .await
                .status(),
            StatusCode::BAD_REQUEST,
            "POST /storage/objects must 400 on traversal key {bad_key:?}"
        );
        assert_eq!(
            alice
                .post_json("/storage/objects/signed-download", json!({ "key": bad_key }))
                .await
                .status(),
            StatusCode::BAD_REQUEST,
            "POST /storage/objects/signed-download must 400 on traversal key {bad_key:?}"
        );
        assert_eq!(
            alice
                .post_json(
                    "/storage/objects/signed-upload",
                    json!({ "key": bad_key, "contentType": "text/plain" }),
                )
                .await
                .status(),
            StatusCode::BAD_REQUEST,
            "POST /storage/objects/signed-upload must 400 on traversal key {bad_key:?}"
        );
        assert_eq!(
            alice
                .request(
                    Method::DELETE,
                    "/storage/objects",
                    &[],
                    Some(json!({ "key": bad_key })),
                    true,
                )
                .await
                .status(),
            StatusCode::BAD_REQUEST,
            "DELETE /storage/objects must 400 on traversal key {bad_key:?}"
        );
    }
    assert_eq!(
        anon.get("/storage/signed?key=../../etc/passwd&method=GET&expires=9999999999&sig=deadbeef")
            .await
            .status(),
        StatusCode::BAD_REQUEST,
        "GET /storage/signed traversal key must 400"
    );
    assert_eq!(
        scalar_i64(&app_admin, "admin", "SELECT count(*) FROM storage_objects").await,
        1,
        "traversal attempts must persist 0 extra rows"
    );
    assert!(!storage_root.join("escape.txt").exists());
    assert!(!storage_root.join("tenants/escape.txt").exists());

    // ---- 5. Active MIME hardening & upload size cap ----
    let svg_resp = alice
        .post_json(
            "/storage/objects",
            json!({
                "key": "docs/badge.svg",
                "contentBase64": BASE64_STANDARD.encode(b"<svg xmlns='http://www.w3.org/2000/svg'/>"),
                "contentType": "image/svg+xml",
                "originalFilename": "badge.svg"
            }),
        )
        .await;
    assert_eq!(svg_resp.status(), StatusCode::CREATED, "svg upload");
    let svg_signed = alice
        .post_json(
            "/storage/objects/signed-download",
            json!({ "key": "docs/badge.svg" }),
        )
        .await
        .json::<Value>()
        .await
        .expect("svg signed json")["url"]
        .as_str()
        .expect("svg signed url")
        .to_owned();
    let svg_fetch = anon.get(&signed_path_from_url(&svg_signed)).await;
    assert_eq!(svg_fetch.status(), StatusCode::OK);
    assert_eq!(
        svg_fetch
            .headers()
            .get("content-disposition")
            .and_then(|v| v.to_str().ok()),
        Some("attachment"),
        "active MIME image/svg+xml must force attachment"
    );
    assert_eq!(
        svg_fetch
            .headers()
            .get("x-content-type-options")
            .and_then(|v| v.to_str().ok()),
        Some("nosniff")
    );

    let oversize = vec![b'x'; (STORAGE_MAX_UPLOAD_BYTES as usize) + 1];
    assert_eq!(
        alice
            .post_json(
                "/storage/objects",
                json!({
                    "key": "docs/too-big.bin",
                    "contentBase64": BASE64_STANDARD.encode(&oversize),
                    "contentType": "application/octet-stream"
                }),
            )
            .await
            .status(),
        StatusCode::PAYLOAD_TOO_LARGE,
        "upload > STORAGE_MAX_UPLOAD_BYTES must return 413"
    );
    assert!(
        !storage_root
            .join("tenants")
            .join(&alice_account_id)
            .join("docs/too-big.bin")
            .exists(),
        "oversized upload must not write blob to disk"
    );
    assert_eq!(
        scalar_i64(
            &app_admin,
            "admin",
            "SELECT count(*) FROM storage_objects WHERE object_key = 'docs/too-big.bin'",
        )
        .await,
        0,
        "oversized upload must not insert DB row"
    );

    // ---- 6. Clean deletion ----
    assert_eq!(
        alice
            .delete(&format!("/storage/objects/{object_id}"))
            .await
            .status(),
        StatusCode::NO_CONTENT,
        "alice DELETE /storage/objects/{{id}} must 204"
    );
    assert_eq!(
        scalar_i64(
            &app_admin,
            "admin",
            "SELECT count(*) FROM storage_objects WHERE object_key = 'docs/secret-report.txt'",
        )
        .await,
        0
    );
    assert!(!disk_path.exists(), "deleted blob must be removed from disk");
    assert_eq!(
        anon.get(&signed_path).await.status(),
        StatusCode::NOT_FOUND,
        "previously valid signed URL must return 404 after delete"
    );

    // ---- 7. Privacy DSAR / export / erasure cross-tenant isolation ----
    let consent_resp = alice
        .post_json(
            "/settings/privacy/consents",
            json!({ "purpose": "marketing", "policy_version": "2026-01" }),
        )
        .await;
    assert_eq!(consent_resp.status(), StatusCode::OK, "alice record consent");

    let export_resp = alice.post_empty("/settings/privacy/exports").await;
    let export_status = export_resp.status();
    let export_text = export_resp.text().await.unwrap_or_default();
    assert!(export_status.is_success(), "alice export: {export_text}");
    let export_id = json_body(&export_text)["export"]["id"]
        .as_str()
        .expect("alice export id")
        .to_owned();

    let alice_consents = alice
        .get("/settings/privacy/consents")
        .await
        .json::<Value>()
        .await
        .expect("alice consents");
    assert_eq!(alice_consents["consents"].as_array().map(Vec::len), Some(1));
    let alice_exports = alice
        .get("/settings/privacy/exports")
        .await
        .json::<Value>()
        .await
        .expect("alice exports");
    assert_eq!(alice_exports["exports"].as_array().map(Vec::len), Some(1));

    let bob_consents = bob
        .get("/settings/privacy/consents")
        .await
        .json::<Value>()
        .await
        .expect("bob consents");
    assert_eq!(bob_consents["consents"].as_array().map(Vec::len), Some(0));
    let bob_exports = bob
        .get("/settings/privacy/exports")
        .await
        .json::<Value>()
        .await
        .expect("bob exports");
    assert_eq!(bob_exports["exports"].as_array().map(Vec::len), Some(0));

    // Cross-tenant export download URL denial
    let bob_dl_status = bob
        .post_empty(&format!("/settings/privacy/exports/{export_id}/download-url"))
        .await
        .status();
    assert_eq!(
        bob_dl_status,
        StatusCode::NOT_FOUND,
        "bob requesting download-url for alice export must return 404"
    );

    // Direct app_user RLS checks for Bob across all 3 privacy tables
    for table in [
        "privacy_consents",
        "privacy_export_requests",
        "privacy_deletion_requests",
    ] {
        let table_owned = table.to_owned();
        let rows = app_user
            .scope(async move || -> laravel::Result<i64> {
                with_tenant_tx(bob_account, async move |tx| {
                    Ok(tx
                        .query(AssertSqlSafe(format!("SELECT count(*) FROM {table_owned}")))
                        .scalar::<i64>()
                        .await?
                        .unwrap_or(-1))
                })
                .await
            })
            .await
            .expect("bob privacy RLS query");
        assert_eq!(rows, 0, "app_user RLS must hide Alice rows in {table} from Bob");
    }

    println!(
        "PROOF phase4_rep_02_storage_dsar_privacy: cross_tenant_storage=denied signed_url=private_nosniff_tamper_403_expired_403 traversal_400=6keys_plus_signed active_mime_svg=attachment_nosniff oversize_413=blocked delete_204_404=clean dsar_rls_bob_zero=consents+exports+deletions bob_export_download=404"
    );

    server.stop().await;
}
