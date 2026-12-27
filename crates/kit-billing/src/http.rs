//! Reusable HTTP route registration, fail-closed webhook handlers, and
//! environment-backed cipher construction for `kit-billing`.
//!
//! # Container prerequisite
//!
//! [`BillingServiceProvider`](crate::BillingServiceProvider) does **not** bind
//! [`BillingService`] automatically because constructing it requires a
//! [`BillingPiiCipher`] loaded from environment secrets (via
//! [`build_cipher_from_env`]) and host-registered provider adapters in
//! [`BillingProviderRegistry`](crate::BillingProviderRegistry). Host
//! applications must bind `BillingService` into the container before serving
//! routes registered by [`register_web_routes`] or [`register_webhook_routes`].
//!
//! # Middleware placement
//!
//! - Mount [`register_web_routes`] behind authentication, CSRF, and tenant
//!   resolution middleware that inserts [`ActorContext`] and [`TenantContext`]
//!   into request extensions.
//! - Mount [`register_webhook_routes`] **outside** CSRF middleware so
//!   providers can POST signed raw request bodies. Handlers read exact bytes
//!   via [`Request::content`] and never parse or re-serialize JSON prior to
//!   signature verification.

use std::collections::BTreeMap;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64_STANDARD;
use kit_core::billing::{
    BillingEnvironment, BillingError, BillingInterval, BillingProviderId,
    CancelSubscriptionRequest, CountryCode, CreateCheckoutRequest, CurrencyCode, Money,
    PayerMetadata, PaymentMethodKind, PortalRequest, WebhookError,
};
use kit_core::controls::EntitlementChecker;
use kit_core::inertia::render_page;
use kit_core::tenancy::{ActorContext, TenantContext};
use laravel::config::Env;
use laravel::container::Inject;
use laravel::http::{IntoResponse, Json, Redirect, Request, Response, StatusCode};
use laravel::rate_limit::{self, Limit};
use laravel::routing::Router;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value, json};

use crate::crypto::{BillingPiiCipher, CryptoError};
use crate::entitlements::PostgresEntitlementChecker;
use crate::provider::{BillingConfig, PERMISSION_MANAGE, PERMISSION_READ};
use crate::service::{BillingService, BillingServiceError, MAX_SAFE_MINOR_UNITS, PublicCheckoutInput};

/// Build a [`BillingPiiCipher`] from environment variables.
///
/// - `BILLING_PII_KEY`: base64-encoded 32-byte active AES-256-GCM key.
/// - `BILLING_PII_HASH_KEY`: base64-encoded 32-byte HMAC-SHA256 key.
/// - `BILLING_PII_KEY_ID`: optional key identifier (defaults to `"k1"`).
/// - `BILLING_PII_PREVIOUS_KEYS`: optional comma-separated `key_id:base64_key`
///   pairs kept for decrypting pre-rotation envelopes.
///
/// Returns `Ok(None)` when both `BILLING_PII_KEY` and `BILLING_PII_HASH_KEY`
/// are absent or empty. Fails closed when only one of the two keys is set or
/// when any key material is malformed.
///
/// # Errors
///
/// Returns [`CryptoError`] on partial configuration, invalid key id, key
/// reuse, or base64 material that does not decode to exactly 32 bytes.
pub fn build_cipher_from_env(env: &Env) -> Result<Option<BillingPiiCipher>, CryptoError> {
    let active_key = non_empty_env(env, "BILLING_PII_KEY");
    let hash_key = non_empty_env(env, "BILLING_PII_HASH_KEY");

    let (active_b64, hash_b64) = match (active_key, hash_key) {
        (None, None) => return Ok(None),
        (Some(_), None) => {
            return Err(CryptoError::InvalidKeyMaterial {
                label: "BILLING_PII_HASH_KEY",
            });
        }
        (None, Some(_)) => {
            return Err(CryptoError::InvalidKeyMaterial {
                label: "BILLING_PII_KEY",
            });
        }
        (Some(active), Some(hash)) => (active, hash),
    };

    let key_id = non_empty_env(env, "BILLING_PII_KEY_ID").unwrap_or_else(|| "k1".to_owned());
    let mut cipher = BillingPiiCipher::from_base64_key(key_id, &active_b64, &hash_b64)?;

    if let Some(previous_raw) = non_empty_env(env, "BILLING_PII_PREVIOUS_KEYS") {
        for entry in previous_raw.split(',') {
            let trimmed = entry.trim();
            if trimmed.is_empty() {
                continue;
            }
            let Some((prev_id, prev_b64)) = trimmed.split_once(':') else {
                return Err(CryptoError::InvalidKeyId(trimmed.to_owned()));
            };
            let prev_id = prev_id.trim();
            let prev_bytes = decode_key_32(prev_b64, "BILLING_PII_PREVIOUS_KEYS")?;
            cipher = cipher.with_previous_key(prev_id, prev_bytes)?;
        }
    }

    Ok(Some(cipher))
}

/// Register authenticated, tenant-scoped billing web and JSON action routes.
///
/// Every handler enforces [`ActorContext`] (401 when missing or
/// unauthenticated), [`TenantContext`] (403 when missing), and RBAC
/// permission (`billing.read` for read routes, `billing.manage` for mutation
/// routes; 403 when missing).
pub fn register_web_routes(route: &mut Router) {
    route.get("/billing", show_overview);
    route.get("/billing/plans", show_plans);
    route.get("/billing/subscription", show_subscription);
    route.get("/billing/payments", show_payments);
    route.get("/billing/entitlements", list_entitlements);
    route.post("/billing/checkout", create_checkout);
    route.post("/billing/subscription/cancel", cancel_subscription);
    route.post("/billing/portal", create_portal_session);
}

/// Register public raw-body billing webhook endpoints.
///
/// Mount these routes outside CSRF middleware. Exact request bytes are passed
/// untouched to [`BillingService::ingest_and_reconcile_webhook`].
pub fn register_webhook_routes(route: &mut Router) {
    route.post("/webhooks/billing/stripe", webhook_stripe);
    route.post("/webhooks/billing/abacate-pay", webhook_abacate_pay);
    route.post("/webhooks/billing/polar", webhook_polar);
    route.post("/webhooks/billing/woovi", webhook_woovi);
}

/// Register unauthenticated guest PWYW / one-time checkout routes.
pub fn register_public_billing_routes(route: &mut Router) {
    route.get("/checkout/public", show_public_checkout);
    route.post("/checkout/public", submit_public_checkout);
    route.get("/checkout/public/thanks/{token}", show_public_checkout_thanks);
}

// ---------------------------------------------------------------------------
// Public guest checkout handlers
// ---------------------------------------------------------------------------

async fn show_public_checkout(service: Inject<BillingService>) -> Response {
    match service.get_public_checkout_page(None).await {
        Ok(props) => render_page(props).into_response(),
        Err(err) => billing_error_response(&err),
    }
}

async fn submit_public_checkout(service: Inject<BillingService>, request: Request) -> Response {
    let rate_key = format!("public_checkout:{}", request.ip());
    match rate_limit::attempt(&rate_key, Limit::per_minute(10)).await {
        Ok(Ok(_)) => {}
        Ok(Err(_)) => {
            return error_json(StatusCode::TOO_MANY_REQUESTS, "too many checkout attempts");
        }
        Err(_) => {
            return error_json(StatusCode::INTERNAL_SERVER_ERROR, "rate limiter unavailable");
        }
    }

    let body = match parse_body_map(&request) {
        Ok(map) => map,
        Err(response) => return response,
    };

    let app_origin = resolve_public_app_origin(&request);
    let ip_address = Some(request.ip().to_string());
    let input = match parse_public_checkout_input(&body, ip_address, app_origin) {
        Ok(parsed) => parsed,
        Err(message) => return error_json(StatusCode::BAD_REQUEST, message),
    };

    let outcome = match service.create_public_checkout(input).await {
        Ok(outcome) => outcome,
        Err(err) => return billing_error_response(&err),
    };

    let is_inertia = request.header("x-inertia").is_some();
    let wants_pure_json = request.wants_json() && !is_inertia;
    if wants_pure_json {
        return Json(outcome).into_response();
    }

    match outcome.checkout_url.as_deref() {
        None => Redirect::to(outcome.thanks_url)
            .status(StatusCode::SEE_OTHER)
            .into_response(),
        Some(checkout_url) if is_inertia => Json(&outcome)
            .into_response()
            .with_status(StatusCode::CONFLICT)
            .with_header("X-Inertia-Location", checkout_url.to_owned()),
        Some(checkout_url) => Redirect::to(checkout_url.to_owned())
            .status(StatusCode::SEE_OTHER)
            .into_response(),
    }
}

async fn show_public_checkout_thanks(
    service: Inject<BillingService>,
    request: Request,
) -> Response {
    let token = request.route("token").unwrap_or_default().to_owned();
    let grant = match service.get_public_lead_by_token(&token).await {
        Ok(Some(grant)) => grant,
        Ok(None) => return error_json(StatusCode::NOT_FOUND, "not found"),
        Err(err) => return billing_error_response(&err),
    };

    match service.get_public_checkout_page(Some(grant)).await {
        Ok(props) => render_page(props).into_response(),
        Err(err) => billing_error_response(&err),
    }
}

// ---------------------------------------------------------------------------
// Authenticated web handlers
// ---------------------------------------------------------------------------

async fn show_overview(service: Inject<BillingService>, request: Request) -> Response {
    render_overview_page(&service, &request, None).await
}

async fn show_plans(service: Inject<BillingService>, request: Request) -> Response {
    render_overview_page(&service, &request, Some("Billing/Plans")).await
}

async fn show_subscription(service: Inject<BillingService>, request: Request) -> Response {
    render_overview_page(&service, &request, Some("Billing/Subscription")).await
}

async fn show_payments(service: Inject<BillingService>, request: Request) -> Response {
    render_overview_page(&service, &request, Some("Billing/Payments")).await
}

async fn render_overview_page(
    service: &BillingService,
    request: &Request,
    component: Option<&'static str>,
) -> Response {
    let (_actor, tenant) = match require_actor_and_tenant(request, PERMISSION_READ) {
        Ok(pair) => pair,
        Err(response) => return response,
    };

    match service.get_overview(tenant.account_id).await {
        Ok(props) => match component {
            None => render_page(props).into_response(),
            Some(name) => laravel::inertia::render(name, props).into_response(),
        },
        Err(err) => billing_error_response(&err),
    }
}

async fn list_entitlements(
    checker: Inject<PostgresEntitlementChecker>,
    request: Request,
) -> Response {
    let (_actor, tenant) = match require_actor_and_tenant(&request, PERMISSION_READ) {
        Ok(pair) => pair,
        Err(response) => return response,
    };

    match checker.active_entitlements(tenant.account_id).await {
        Ok(entitlements) => Json(json!({ "entitlements": entitlements })).into_response(),
        Err(_) => error_json(
            StatusCode::INTERNAL_SERVER_ERROR,
            "failed to load entitlements",
        ),
    }
}

async fn create_checkout(
    service: Inject<BillingService>,
    config: Inject<BillingConfig>,
    request: Request,
) -> Response {
    let (actor, tenant) = match require_actor_and_tenant(&request, PERMISSION_MANAGE) {
        Ok(pair) => pair,
        Err(response) => return response,
    };

    let input = match parse_body_map(&request) {
        Ok(map) => map,
        Err(response) => return response,
    };

    let (provider, environment, mut checkout_req) =
        match parse_checkout_request(&input, tenant.account_id, config.default_environment) {
            Ok(parsed) => parsed,
            Err(message) => return error_json(StatusCode::BAD_REQUEST, message),
        };

    if checkout_req.amount.minor_units == 0 {
        match checkout_req.payer {
            None => {
                checkout_req.payer = Some(PayerMetadata {
                    email: actor.email.clone(),
                    ..Default::default()
                });
            }
            Some(ref mut payer) if payer.email.trim().is_empty() => {
                payer.email = actor.email.clone();
            }
            Some(_) => {}
        }
    }

    match service
        .create_checkout(provider, environment, checkout_req)
        .await
    {
        Ok(session) => Json(session).into_response(),
        Err(err) => billing_error_response(&err),
    }
}

async fn cancel_subscription(
    service: Inject<BillingService>,
    config: Inject<BillingConfig>,
    request: Request,
) -> Response {
    let (_actor, tenant) = match require_actor_and_tenant(&request, PERMISSION_MANAGE) {
        Ok(pair) => pair,
        Err(response) => return response,
    };

    let input = match parse_body_map(&request) {
        Ok(map) => map,
        Err(response) => return response,
    };

    let (provider, environment, cancel_req) =
        match parse_cancel_request(&input, tenant.account_id, config.default_environment) {
            Ok(parsed) => parsed,
            Err(message) => return error_json(StatusCode::BAD_REQUEST, message),
        };

    match service
        .cancel_subscription(provider, environment, cancel_req)
        .await
    {
        Ok(subscription) => Json(subscription).into_response(),
        Err(err) => billing_error_response(&err),
    }
}

async fn create_portal_session(
    service: Inject<BillingService>,
    config: Inject<BillingConfig>,
    request: Request,
) -> Response {
    let (_actor, tenant) = match require_actor_and_tenant(&request, PERMISSION_MANAGE) {
        Ok(pair) => pair,
        Err(response) => return response,
    };

    let input = match parse_body_map(&request) {
        Ok(map) => map,
        Err(response) => return response,
    };

    let (provider, environment, requested_customer_id, return_url) =
        match parse_portal_request(&input, config.default_environment) {
            Ok(parsed) => parsed,
            Err(message) => return error_json(StatusCode::BAD_REQUEST, message),
        };

    let resolved_customer_id =
        match lookup_provider_customer_id(tenant.account_id, provider, environment).await {
            Ok(Some(customer_id)) => customer_id,
            Ok(None) => return error_json(StatusCode::NOT_FOUND, "billing customer not found"),
            Err(_) => {
                return error_json(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "internal billing error",
                );
            }
        };

    if let Some(requested) = requested_customer_id
        && requested != resolved_customer_id
    {
        return error_json(StatusCode::NOT_FOUND, "billing customer not found");
    }

    let portal_req = PortalRequest {
        account_id: tenant.account_id,
        provider_customer_id: resolved_customer_id,
        return_url,
    };

    match service
        .create_portal_session(provider, environment, portal_req)
        .await
    {
        Ok(session) => Json(session).into_response(),
        Err(err) => billing_error_response(&err),
    }
}

// ---------------------------------------------------------------------------
// Public raw-body webhook handlers
// ---------------------------------------------------------------------------

async fn webhook_stripe(
    service: Inject<BillingService>,
    config: Inject<BillingConfig>,
    request: Request,
) -> Response {
    handle_webhook(&service, &config, &request, BillingProviderId::Stripe).await
}

async fn webhook_abacate_pay(
    service: Inject<BillingService>,
    config: Inject<BillingConfig>,
    request: Request,
) -> Response {
    handle_webhook(&service, &config, &request, BillingProviderId::AbacatePay).await
}

async fn webhook_polar(
    service: Inject<BillingService>,
    config: Inject<BillingConfig>,
    request: Request,
) -> Response {
    handle_webhook(&service, &config, &request, BillingProviderId::Polar).await
}

async fn webhook_woovi(
    service: Inject<BillingService>,
    config: Inject<BillingConfig>,
    request: Request,
) -> Response {
    handle_webhook(&service, &config, &request, BillingProviderId::Woovi).await
}

async fn handle_webhook(
    service: &BillingService,
    config: &BillingConfig,
    request: &Request,
    provider_id: BillingProviderId,
) -> Response {
    let Some(raw_body) = request.content() else {
        return error_json(StatusCode::BAD_REQUEST, "missing raw request body");
    };
    let headers = request.headers().clone();

    match service
        .ingest_and_reconcile_webhook(
            provider_id,
            config.default_environment,
            &headers,
            raw_body.as_ref(),
        )
        .await
    {
        Ok(outcome) => Json(json!({
            "ok": true,
            "duplicate": outcome.duplicate,
            "eventId": outcome.event_id,
        }))
        .into_response(),
        Err(err) => billing_error_response(&err),
    }
}

// ---------------------------------------------------------------------------
// Auth, tenant, and error mapping helpers
// ---------------------------------------------------------------------------

fn require_actor_and_tenant(
    request: &Request,
    permission: &str,
) -> Result<(ActorContext, TenantContext), Response> {
    let Some(actor) = request.extension::<ActorContext>() else {
        return Err(error_json(
            StatusCode::UNAUTHORIZED,
            "authentication required",
        ));
    };
    if !actor.is_authenticated() {
        return Err(error_json(
            StatusCode::UNAUTHORIZED,
            "authentication required",
        ));
    }
    let Some(tenant) = request.extension::<TenantContext>() else {
        return Err(error_json(StatusCode::FORBIDDEN, "tenant context required"));
    };
    if !actor.has_permission(permission) {
        return Err(error_json(StatusCode::FORBIDDEN, "forbidden"));
    }
    Ok((actor.clone(), tenant.clone()))
}

fn error_json(status: StatusCode, message: &'static str) -> Response {
    (status, Json(json!({ "error": message }))).into_response()
}

fn billing_error_response(err: &BillingServiceError) -> Response {
    let (status, message) = map_billing_error_status(err);
    error_json(status, message)
}

fn map_webhook_error_status(err: &WebhookError) -> (StatusCode, &'static str) {
    match err {
        WebhookError::MissingSecret => (
            StatusCode::INTERNAL_SERVER_ERROR,
            "webhook verification is not configured",
        ),
        WebhookError::InvalidSignature => (StatusCode::UNAUTHORIZED, "invalid webhook signature"),
        WebhookError::ExpiredTimestamp => (StatusCode::UNAUTHORIZED, "expired webhook timestamp"),
        WebhookError::EnvironmentMismatch => {
            (StatusCode::UNAUTHORIZED, "webhook environment mismatch")
        }
        WebhookError::MalformedPayload(_) => (StatusCode::BAD_REQUEST, "malformed webhook payload"),
        WebhookError::VerificationUnavailable(_) => (
            StatusCode::SERVICE_UNAVAILABLE,
            "webhook verification unavailable",
        ),
    }
}

fn map_billing_error_status(err: &BillingServiceError) -> (StatusCode, &'static str) {
    match err {
        BillingServiceError::Webhook(w)
        | BillingServiceError::Provider(BillingError::Webhook(w)) => map_webhook_error_status(w),
        BillingServiceError::CrossTenantMismatch { .. } => {
            (StatusCode::CONFLICT, "cross-tenant account mismatch")
        }
        BillingServiceError::UnattributableEvent(_) => (
            StatusCode::UNPROCESSABLE_ENTITY,
            "unable to attribute billing event",
        ),
        BillingServiceError::ProviderNotRegistered { .. } => (
            StatusCode::SERVICE_UNAVAILABLE,
            "billing provider is not configured",
        ),
        BillingServiceError::InvalidRequest(_)
        | BillingServiceError::Provider(BillingError::InvalidRequest(_)) => {
            (StatusCode::BAD_REQUEST, "invalid billing request")
        }
        BillingServiceError::NotFound(_, _)
        | BillingServiceError::Provider(BillingError::NotFound(_)) => {
            (StatusCode::NOT_FOUND, "billing resource not found")
        }
        BillingServiceError::RefundExceedsRemaining { .. } => {
            (StatusCode::CONFLICT, "refund exceeds remaining balance")
        }
        BillingServiceError::Provider(BillingError::UnsupportedCapability(_)) => (
            StatusCode::UNPROCESSABLE_ENTITY,
            "unsupported billing capability",
        ),
        BillingServiceError::Provider(BillingError::RateLimited) => (
            StatusCode::TOO_MANY_REQUESTS,
            "billing provider rate limited",
        ),
        BillingServiceError::Provider(BillingError::Provider { .. }) => {
            (StatusCode::BAD_GATEWAY, "billing provider error")
        }
        BillingServiceError::Crypto(_) | BillingServiceError::Database(_) => {
            (StatusCode::INTERNAL_SERVER_ERROR, "internal billing error")
        }
    }
}

// ---------------------------------------------------------------------------
// Input parsing and validation helpers
// ---------------------------------------------------------------------------

fn parse_body_map(request: &Request) -> Result<Map<String, Value>, Response> {
    request
        .parse::<Map<String, Value>>()
        .map_err(|_| error_json(StatusCode::BAD_REQUEST, "invalid request body"))
}

fn parse_checkout_request(
    input: &Map<String, Value>,
    account_id: kit_core::tenancy::AccountId,
    default_env: BillingEnvironment,
) -> Result<(BillingProviderId, BillingEnvironment, CreateCheckoutRequest), &'static str> {
    let provider = required_enum::<BillingProviderId>(input, &["provider"], "invalid provider")?;
    let environment =
        optional_enum::<BillingEnvironment>(input, &["environment"], "invalid environment")?
            .unwrap_or(default_env);
    let plan_key = required_non_empty(input, &["plan_key", "planKey"], "missing plan_key")?;
    let provider_price_id = required_non_empty(
        input,
        &["provider_price_id", "providerPriceId"],
        "missing provider_price_id",
    )?;
    let interval = required_enum::<BillingInterval>(input, &["interval"], "invalid interval")?;
    let amount = parse_amount(input)?;
    let is_zero = amount.minor_units == 0;
    let payment_method = if is_zero {
        match first_value(input, &["payment_method", "paymentMethod"]) {
            None | Some(Value::Null) => PaymentMethodKind::Other,
            Some(Value::String(s)) if s.trim().is_empty() => PaymentMethodKind::Other,
            Some(_) => required_enum::<PaymentMethodKind>(
                input,
                &["payment_method", "paymentMethod"],
                "invalid payment_method",
            )?,
        }
    } else {
        required_enum::<PaymentMethodKind>(
            input,
            &["payment_method", "paymentMethod"],
            "invalid payment_method",
        )?
    };
    let success_url =
        required_http_url(input, &["success_url", "successUrl"], "invalid success_url")?;
    let cancel_url = required_http_url(input, &["cancel_url", "cancelUrl"], "invalid cancel_url")?;
    let trial_days = optional_u32(input, &["trial_days", "trialDays"], "invalid trial_days")?;
    let correlation_id = optional_non_empty(input, &["correlation_id", "correlationId"]);
    let payer = parse_optional_payer(input, is_zero)?;
    let metadata = parse_optional_metadata(input);

    Ok((
        provider,
        environment,
        CreateCheckoutRequest {
            account_id,
            plan_key,
            provider_price_id,
            interval,
            amount,
            payment_method,
            success_url,
            cancel_url,
            payer,
            trial_days,
            correlation_id,
            metadata,
        },
    ))
}

fn parse_cancel_request(
    input: &Map<String, Value>,
    account_id: kit_core::tenancy::AccountId,
    default_env: BillingEnvironment,
) -> Result<(BillingProviderId, BillingEnvironment, CancelSubscriptionRequest), &'static str> {
    let provider = required_enum::<BillingProviderId>(input, &["provider"], "invalid provider")?;
    let environment =
        optional_enum::<BillingEnvironment>(input, &["environment"], "invalid environment")?
            .unwrap_or(default_env);
    let provider_subscription_id = required_non_empty(
        input,
        &["provider_subscription_id", "providerSubscriptionId"],
        "missing provider_subscription_id",
    )?;
    let at_period_end = optional_bool(
        input,
        &["at_period_end", "atPeriodEnd"],
        "invalid at_period_end",
    )?
    .unwrap_or(true);

    Ok((
        provider,
        environment,
        CancelSubscriptionRequest {
            account_id,
            provider_subscription_id,
            at_period_end,
        },
    ))
}

async fn lookup_provider_customer_id(
    account_id: kit_core::tenancy::AccountId,
    provider: BillingProviderId,
    environment: BillingEnvironment,
) -> laravel::Result<Option<String>> {
    let account_uuid = account_id.as_uuid();
    let provider_slug = provider.as_str().to_owned();
    let env_slug = environment.as_str().to_owned();
    kit_core::tenancy::with_tenant_tx(account_id, async move |tx| {
        let customer_id = laravel::db::query!(
            tx,
            "SELECT provider_customer_id FROM billing_customers
             WHERE account_id = {account_uuid}
               AND provider = {provider_slug}
               AND environment = {env_slug}
             LIMIT 1"
        )
        .scalar::<String>()
        .await?;
        Ok(customer_id.filter(|id| !id.starts_with("pending_customer:")))
    })
    .await
}

fn parse_portal_request(
    input: &Map<String, Value>,
    default_env: BillingEnvironment,
) -> Result<(BillingProviderId, BillingEnvironment, Option<String>, String), &'static str> {
    let provider = required_enum::<BillingProviderId>(input, &["provider"], "invalid provider")?;
    let environment =
        optional_enum::<BillingEnvironment>(input, &["environment"], "invalid environment")?
            .unwrap_or(default_env);
    let provider_customer_id =
        optional_non_empty(input, &["provider_customer_id", "providerCustomerId"]);
    let return_url = required_http_url(input, &["return_url", "returnUrl"], "invalid return_url")?;

    Ok((provider, environment, provider_customer_id, return_url))
}

fn parse_public_checkout_input(
    input: &Map<String, Value>,
    ip_address: Option<String>,
    app_origin: String,
) -> Result<PublicCheckoutInput, &'static str> {
    let email = required_non_empty(input, &["email"], "invalid email")?;
    let name = optional_non_empty(input, &["name"]);
    let price_id = match optional_non_empty(input, &["priceId", "price_id"]) {
        Some(raw) => Some(uuid::Uuid::parse_str(&raw).map_err(|_| "invalid price_id")?),
        None => None,
    };
    let plan_code = optional_non_empty(input, &["planCode", "plan_code"]);
    if price_id.is_none() && plan_code.is_none() {
        return Err("price_id or plan_code is required");
    }
    let amount_minor = required_i64(input, &["amountMinor", "amount_minor"], "invalid amount")?;
    if !(0..=MAX_SAFE_MINOR_UNITS).contains(&amount_minor) {
        return Err("invalid amount");
    }
    let provider = optional_enum::<BillingProviderId>(input, &["provider"], "invalid provider")?;
    let environment =
        optional_enum::<BillingEnvironment>(input, &["environment"], "invalid environment")?;
    let payment_method = optional_enum::<PaymentMethodKind>(
        input,
        &["paymentMethod", "payment_method"],
        "invalid payment_method",
    )?;
    let marketing_consent = optional_bool(
        input,
        &["marketingConsent", "marketing_consent"],
        "invalid marketing_consent",
    )?
    .unwrap_or(false);
    let payer = parse_optional_payer(input, true)?;

    Ok(PublicCheckoutInput {
        email,
        name,
        price_id,
        plan_code,
        amount_minor,
        provider,
        environment,
        payment_method,
        marketing_consent,
        ip_address,
        payer,
        app_origin,
    })
}

fn resolve_public_app_origin(request: &Request) -> String {
    let app_config = laravel::config();
    resolve_public_app_origin_from(
        &app_config.app.url,
        request.uri().scheme_str(),
        request.header("host"),
    )
}

fn resolve_public_app_origin_from(
    configured_url: &str,
    scheme: Option<&str>,
    host: Option<&str>,
) -> String {
    let configured = configured_url.trim().trim_end_matches('/');
    if is_valid_http_origin(configured) {
        return configured.to_owned();
    }
    if let Some(host) = host.map(str::trim)
        && is_valid_host_header(host)
        && is_loopback_host(host)
    {
        let scheme = match scheme {
            Some("http") => "http",
            Some("https") => "https",
            _ => "http",
        };
        return format!("{scheme}://{host}");
    }
    "http://localhost".to_owned()
}

fn is_valid_http_origin(origin: &str) -> bool {
    let Some(rest) = origin
        .strip_prefix("https://")
        .or_else(|| origin.strip_prefix("http://"))
    else {
        return false;
    };
    !rest.is_empty()
        && !rest
            .chars()
            .any(|ch| ch.is_whitespace() || ch.is_control() || matches!(ch, '@' | '\\' | '?' | '#'))
}

fn is_valid_host_header(host: &str) -> bool {
    if host.is_empty() || host.len() > 255 {
        return false;
    }
    if !host
        .chars()
        .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '-' | ':' | '[' | ']'))
    {
        return false;
    }
    if let Some(rest) = host.strip_prefix('[') {
        let Some((_addr, after)) = rest.split_once(']') else {
            return false;
        };
        return after.is_empty()
            || after
                .strip_prefix(':')
                .is_some_and(|port| port.parse::<u16>().is_ok_and(|p| p > 0));
    }
    match host.split_once(':') {
        Some((hostname, port)) => {
            !hostname.is_empty()
                && !port.contains(':')
                && port.parse::<u16>().is_ok_and(|p| p > 0)
        }
        None => true,
    }
}

fn is_loopback_host(host: &str) -> bool {
    let hostname = if let Some(rest) = host.strip_prefix('[') {
        rest.split_once(']').map_or(host, |(addr, _)| addr)
    } else {
        host.split_once(':').map_or(host, |(addr, _)| addr)
    };
    matches!(hostname, "localhost" | "127.0.0.1" | "::1")
}

fn parse_amount(input: &Map<String, Value>) -> Result<Money, &'static str> {
    let (minor_units, currency) = match input.get("amount").and_then(Value::as_object) {
        Some(obj) => {
            let minor = required_i64(obj, &["minor_units", "minorUnits"], "invalid amount")?;
            let curr = required_enum::<CurrencyCode>(obj, &["currency"], "invalid currency")?;
            (minor, curr)
        }
        None => {
            let minor = required_i64(input, &["amount_minor", "amountMinor"], "invalid amount")?;
            let curr = required_enum::<CurrencyCode>(input, &["currency"], "invalid currency")?;
            (minor, curr)
        }
    };
    if !(0..=MAX_SAFE_MINOR_UNITS).contains(&minor_units) {
        return Err("invalid amount");
    }
    Ok(Money::new(minor_units, currency))
}

fn parse_optional_payer(
    input: &Map<String, Value>,
    allow_empty_email: bool,
) -> Result<Option<PayerMetadata>, &'static str> {
    let Some(value) = input.get("payer") else {
        return Ok(None);
    };
    if value.is_null() {
        return Ok(None);
    }
    let Some(obj) = value.as_object() else {
        return Err("invalid payer metadata");
    };
    let email = if allow_empty_email {
        optional_non_empty(obj, &["email"]).unwrap_or_default()
    } else {
        required_non_empty(obj, &["email"], "invalid payer email")?
    };
    let name = optional_non_empty(obj, &["name"]);
    let tax_id = optional_non_empty(obj, &["tax_id", "taxId"]);
    let tax_id_type = optional_non_empty(obj, &["tax_id_type", "taxIdType"]);
    let phone = optional_non_empty(obj, &["phone"]);
    let country = optional_enum::<CountryCode>(obj, &["country"], "invalid payer country")?;
    let mut extra = BTreeMap::new();
    if let Some(zip_code) = optional_non_empty(obj, &["zip_code", "zipCode"]) {
        extra.insert("zip_code".to_owned(), zip_code);
    }
    Ok(Some(PayerMetadata {
        email,
        name,
        tax_id,
        tax_id_type,
        phone,
        country,
        extra,
    }))
}

fn parse_optional_metadata(input: &Map<String, Value>) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    if let Some(obj) = input.get("metadata").and_then(Value::as_object) {
        for (key, value) in obj {
            if key.eq_ignore_ascii_case("pricing_mode")
                || key.eq_ignore_ascii_case("suggested_amount_minor")
                || key.eq_ignore_ascii_case("public_lead_id")
            {
                continue;
            }
            if let Some(s) = value.as_str() {
                out.insert(key.clone(), s.to_owned());
            }
        }
    }
    out
}

fn first_value<'a>(input: &'a Map<String, Value>, keys: &[&str]) -> Option<&'a Value> {
    keys.iter()
        .find_map(|key| input.get(*key))
        .filter(|value| !value.is_null())
}

fn required_non_empty(
    input: &Map<String, Value>,
    keys: &[&str],
    err: &'static str,
) -> Result<String, &'static str> {
    optional_non_empty(input, keys).ok_or(err)
}

fn optional_non_empty(input: &Map<String, Value>, keys: &[&str]) -> Option<String> {
    first_value(input, keys)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
}

fn required_http_url(
    input: &Map<String, Value>,
    keys: &[&str],
    err: &'static str,
) -> Result<String, &'static str> {
    let url = required_non_empty(input, keys, err)?;
    if url.starts_with("https://") || url.starts_with("http://") {
        Ok(url)
    } else {
        Err(err)
    }
}

fn required_enum<T: DeserializeOwned>(
    input: &Map<String, Value>,
    keys: &[&str],
    err: &'static str,
) -> Result<T, &'static str> {
    let Some(value) = first_value(input, keys) else {
        return Err(err);
    };
    serde_json::from_value(value.clone()).map_err(|_| err)
}

fn optional_enum<T: DeserializeOwned>(
    input: &Map<String, Value>,
    keys: &[&str],
    err: &'static str,
) -> Result<Option<T>, &'static str> {
    let Some(value) = first_value(input, keys) else {
        return Ok(None);
    };
    if let Some(s) = value.as_str()
        && s.trim().is_empty()
    {
        return Ok(None);
    }
    serde_json::from_value(value.clone()).map(Some).map_err(|_| err)
}

fn required_i64(
    input: &Map<String, Value>,
    keys: &[&str],
    err: &'static str,
) -> Result<i64, &'static str> {
    let Some(value) = first_value(input, keys) else {
        return Err(err);
    };
    match value {
        Value::Number(num) => num.as_i64().ok_or(err),
        Value::String(s) => s.trim().parse::<i64>().map_err(|_| err),
        _ => Err(err),
    }
}

fn optional_u32(
    input: &Map<String, Value>,
    keys: &[&str],
    err: &'static str,
) -> Result<Option<u32>, &'static str> {
    let Some(value) = first_value(input, keys) else {
        return Ok(None);
    };
    match value {
        Value::Number(num) => {
            let v = num.as_u64().ok_or(err)?;
            u32::try_from(v).map(Some).map_err(|_| err)
        }
        Value::String(s) => {
            let trimmed = s.trim();
            if trimmed.is_empty() {
                Ok(None)
            } else {
                trimmed.parse::<u32>().map(Some).map_err(|_| err)
            }
        }
        _ => Err(err),
    }
}

fn optional_bool(
    input: &Map<String, Value>,
    keys: &[&str],
    err: &'static str,
) -> Result<Option<bool>, &'static str> {
    let Some(value) = first_value(input, keys) else {
        return Ok(None);
    };
    match value {
        Value::Bool(b) => Ok(Some(*b)),
        Value::String(s) => match s.trim().to_ascii_lowercase().as_str() {
            "" => Ok(None),
            "true" | "1" | "on" | "yes" => Ok(Some(true)),
            "false" | "0" | "off" | "no" => Ok(Some(false)),
            _ => Err(err),
        },
        _ => Err(err),
    }
}

fn non_empty_env(env: &Env, key: &str) -> Option<String> {
    env.get::<String>(key)
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
}

fn decode_key_32(encoded: &str, label: &'static str) -> Result<[u8; 32], CryptoError> {
    let decoded = BASE64_STANDARD
        .decode(encoded.trim())
        .map_err(|_| CryptoError::InvalidKeyMaterial { label })?;
    decoded
        .try_into()
        .map_err(|_| CryptoError::InvalidKeyMaterial { label })
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use async_trait::async_trait;
    use kit_core::billing::{
        BillingProvider, BillingWebhookEvent, CanonicalPayment, CanonicalSubscription,
        CheckoutSession, ProviderCapabilities, TaxIdPolicy,
    };
    use kit_core::tenancy::AccountId;
    use laravel::Application;
    use laravel::testing::MakesHttpRequests;

    use super::*;
    use crate::provider::BillingServiceProvider;
    use crate::registry::BillingProviderRegistry;

    struct DispatchProbeProvider {
        id: BillingProviderId,
        environment: BillingEnvironment,
        error: WebhookError,
        calls: Arc<AtomicUsize>,
    }

    #[async_trait]
    impl BillingProvider for DispatchProbeProvider {
        fn id(&self) -> BillingProviderId {
            self.id
        }

        fn environment(&self) -> BillingEnvironment {
            self.environment
        }

        fn capabilities(&self) -> ProviderCapabilities {
            ProviderCapabilities {
                one_time_checkout: false,
                hosted_checkout: false,
                embedded_or_qr_checkout: false,
                recurring_card: false,
                pix_one_time: false,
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
            _headers: &http::HeaderMap,
            _raw_body: &[u8],
        ) -> Result<BillingWebhookEvent, WebhookError> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            Err(self.error.clone())
        }

        async fn reconcile_payment(
            &self,
            _provider_payment_id: &str,
        ) -> Result<CanonicalPayment, BillingError> {
            Err(BillingError::UnsupportedCapability("probe"))
        }

        async fn reconcile_subscription(
            &self,
            _provider_subscription_id: &str,
        ) -> Result<CanonicalSubscription, BillingError> {
            Err(BillingError::UnsupportedCapability("probe"))
        }
    }

    fn probe_app(polar_calls: Arc<AtomicUsize>, woovi_calls: Arc<AtomicUsize>) -> Application {
        let mut registry = BillingProviderRegistry::new();
        registry.register(Arc::new(DispatchProbeProvider {
            id: BillingProviderId::Polar,
            environment: BillingEnvironment::Sandbox,
            error: WebhookError::ExpiredTimestamp,
            calls: polar_calls,
        }));
        registry.register(Arc::new(DispatchProbeProvider {
            id: BillingProviderId::Woovi,
            environment: BillingEnvironment::Sandbox,
            error: WebhookError::MalformedPayload("woovi probe".to_owned()),
            calls: woovi_calls,
        }));
        let cipher =
            Arc::new(BillingPiiCipher::new("k1", [0x11; 32], [0x22; 32]).expect("probe cipher"));
        let service = BillingService::new(registry, cipher, BillingConfig::default());

        Application::configure()
            .replace_env(Env::default())
            .with_providers(|providers| {
                providers.add(BillingServiceProvider);
            })
            .with_services(move |services| {
                services.instance(service);
            })
            .with_routing(|routing, _| {
                routing.routes(register_webhook_routes);
            })
            .create()
    }

    #[tokio::test]
    async fn webhook_routes_dispatch_polar_and_woovi_providers() {
        let polar_calls = Arc::new(AtomicUsize::new(0));
        let woovi_calls = Arc::new(AtomicUsize::new(0));
        let app = probe_app(Arc::clone(&polar_calls), Arc::clone(&woovi_calls));

        let polar_response = app
            .post("/webhooks/billing/polar")
            .header("content-type", "application/json")
            .body(r#"{"probe":"polar"}"#)
            .await;
        assert_eq!(
            polar_response.status().as_u16(),
            401,
            "Polar route must dispatch to the Polar provider"
        );
        assert_eq!(polar_calls.load(Ordering::SeqCst), 1);
        assert_eq!(woovi_calls.load(Ordering::SeqCst), 0);

        let woovi_response = app
            .post("/webhooks/billing/woovi")
            .header("content-type", "application/json")
            .body(r#"{"probe":"woovi"}"#)
            .await;
        assert_eq!(
            woovi_response.status().as_u16(),
            400,
            "Woovi route must dispatch to the Woovi provider"
        );
        assert_eq!(polar_calls.load(Ordering::SeqCst), 1);
        assert_eq!(woovi_calls.load(Ordering::SeqCst), 1);
    }

    fn env_from_pairs(pairs: &[(&str, &str)]) -> Env {
        Env::from_iter(pairs.iter().copied())
    }

    fn key_b64(byte: u8) -> String {
        BASE64_STANDARD.encode([byte; 32])
    }

    #[test]
    fn build_cipher_from_env_returns_none_when_keys_absent() {
        let env = Env::default();
        assert!(build_cipher_from_env(&env).unwrap().is_none());

        let empty = env_from_pairs(&[("BILLING_PII_KEY", "  "), ("BILLING_PII_HASH_KEY", "")]);
        assert!(build_cipher_from_env(&empty).unwrap().is_none());
    }

    #[test]
    fn build_cipher_from_env_fails_closed_on_partial_config() {
        let only_active = env_from_pairs(&[("BILLING_PII_KEY", &key_b64(0x11))]);
        assert_eq!(
            build_cipher_from_env(&only_active).unwrap_err(),
            CryptoError::InvalidKeyMaterial {
                label: "BILLING_PII_HASH_KEY"
            }
        );

        let only_hash = env_from_pairs(&[("BILLING_PII_HASH_KEY", &key_b64(0x22))]);
        assert_eq!(
            build_cipher_from_env(&only_hash).unwrap_err(),
            CryptoError::InvalidKeyMaterial {
                label: "BILLING_PII_KEY"
            }
        );
    }

    #[test]
    fn build_cipher_from_env_supports_default_key_id_and_previous_keys_roundtrip() {
        let old_env = env_from_pairs(&[
            ("BILLING_PII_KEY", &key_b64(0x11)),
            ("BILLING_PII_HASH_KEY", &key_b64(0x33)),
        ]);
        let old_cipher = build_cipher_from_env(&old_env)
            .unwrap()
            .expect("cipher configured");
        assert_eq!(old_cipher.active_key_id(), "k1");
        let envelope_k1 = old_cipher.encrypt(b"123.456.789-09").unwrap();

        let prev_spec = format!("k1:{}, ,", key_b64(0x11));
        let rotated_env = env_from_pairs(&[
            ("BILLING_PII_KEY_ID", "k2"),
            ("BILLING_PII_KEY", &key_b64(0x22)),
            ("BILLING_PII_HASH_KEY", &key_b64(0x33)),
            ("BILLING_PII_PREVIOUS_KEYS", &prev_spec),
        ]);
        let rotated = build_cipher_from_env(&rotated_env)
            .unwrap()
            .expect("rotated cipher configured");
        assert_eq!(rotated.active_key_id(), "k2");
        assert_eq!(rotated.decrypt(&envelope_k1).unwrap(), b"123.456.789-09");

        let envelope_k2 = rotated.encrypt(b"ada@example.test").unwrap();
        assert!(envelope_k2.starts_with(b"v1:k2:"));
        assert_eq!(rotated.decrypt(&envelope_k2).unwrap(), b"ada@example.test");
    }

    #[test]
    fn build_cipher_from_env_rejects_malformed_previous_keys() {
        let bad_sep = env_from_pairs(&[
            ("BILLING_PII_KEY", &key_b64(0x11)),
            ("BILLING_PII_HASH_KEY", &key_b64(0x33)),
            ("BILLING_PII_PREVIOUS_KEYS", "missing-separator"),
        ]);
        assert!(matches!(
            build_cipher_from_env(&bad_sep).unwrap_err(),
            CryptoError::InvalidKeyId(_)
        ));

        let bad_len = env_from_pairs(&[
            ("BILLING_PII_KEY", &key_b64(0x11)),
            ("BILLING_PII_HASH_KEY", &key_b64(0x33)),
            ("BILLING_PII_PREVIOUS_KEYS", "old:AAAA"),
        ]);
        assert_eq!(
            build_cipher_from_env(&bad_len).unwrap_err(),
            CryptoError::InvalidKeyMaterial {
                label: "BILLING_PII_PREVIOUS_KEYS"
            }
        );
    }

    #[test]
    fn webhook_and_billing_error_status_mapping_is_fail_closed_and_redacted() {
        let cases = [
            (
                BillingServiceError::Webhook(WebhookError::MissingSecret),
                StatusCode::INTERNAL_SERVER_ERROR,
            ),
            (
                BillingServiceError::Webhook(WebhookError::InvalidSignature),
                StatusCode::UNAUTHORIZED,
            ),
            (
                BillingServiceError::Webhook(WebhookError::ExpiredTimestamp),
                StatusCode::UNAUTHORIZED,
            ),
            (
                BillingServiceError::Webhook(WebhookError::EnvironmentMismatch),
                StatusCode::UNAUTHORIZED,
            ),
            (
                BillingServiceError::Webhook(WebhookError::MalformedPayload(
                    "secret-payload-fragment".to_owned(),
                )),
                StatusCode::BAD_REQUEST,
            ),
            (
                BillingServiceError::Webhook(WebhookError::VerificationUnavailable(
                    "secret-key-hint".to_owned(),
                )),
                StatusCode::SERVICE_UNAVAILABLE,
            ),
            (
                BillingServiceError::CrossTenantMismatch {
                    resolved: AccountId::new(),
                    canonical: AccountId::new(),
                },
                StatusCode::CONFLICT,
            ),
            (
                BillingServiceError::UnattributableEvent("evt_secret".to_owned()),
                StatusCode::UNPROCESSABLE_ENTITY,
            ),
            (
                BillingServiceError::ProviderNotRegistered {
                    provider: BillingProviderId::Stripe,
                    environment: BillingEnvironment::Sandbox,
                },
                StatusCode::SERVICE_UNAVAILABLE,
            ),
            (
                BillingServiceError::InvalidRequest("bad param".to_owned()),
                StatusCode::BAD_REQUEST,
            ),
            (
                BillingServiceError::Database("SELECT secret_token FROM billing".to_owned()),
                StatusCode::INTERNAL_SERVER_ERROR,
            ),
            (
                BillingServiceError::Crypto("key bytes".to_owned()),
                StatusCode::INTERNAL_SERVER_ERROR,
            ),
        ];

        for (err, expected_status) in cases {
            let (status, message) = map_billing_error_status(&err);
            assert_eq!(status, expected_status, "error: {err:?}");
            for leaked in [
                "secret-payload-fragment",
                "secret-key-hint",
                "evt_secret",
                "SELECT secret_token",
                "key bytes",
            ] {
                assert!(!message.contains(leaked), "leaked `{leaked}` in {message}");
            }
        }
    }

    #[test]
    fn parse_checkout_cancel_and_portal_accept_json_and_form_shapes() {
        let account_id = AccountId::new();
        let checkout_map: Map<String, Value> = serde_json::from_value(json!({
            "provider": "stripe",
            "planKey": "pro",
            "providerPriceId": "price_123",
            "interval": "monthly",
            "amountMinor": "4900",
            "currency": "BRL",
            "paymentMethod": "card",
            "successUrl": "https://app.example.test/billing/ok",
            "cancelUrl": "https://app.example.test/billing/cancel",
            "payer": {
                "email": "ada@example.test",
                "country": "BR",
                "zipCode": "01001-000"
            }
        }))
        .unwrap();
        let (provider, env, req) =
            parse_checkout_request(&checkout_map, account_id, BillingEnvironment::Sandbox).unwrap();
        assert_eq!(provider, BillingProviderId::Stripe);
        assert_eq!(env, BillingEnvironment::Sandbox);
        assert_eq!(req.amount, Money::new(4900, CurrencyCode::BRL));
        assert_eq!(
            req.payer.unwrap().extra.get("zip_code").map(String::as_str),
            Some("01001-000")
        );

        let cancel_map: Map<String, Value> = serde_json::from_value(json!({
            "provider": "stripe",
            "environment": "live",
            "provider_subscription_id": "sub_123",
            "at_period_end": "false"
        }))
        .unwrap();
        let (c_prov, c_env, c_req) =
            parse_cancel_request(&cancel_map, account_id, BillingEnvironment::Sandbox).unwrap();
        assert_eq!(c_prov, BillingProviderId::Stripe);
        assert_eq!(c_env, BillingEnvironment::Live);
        assert!(!c_req.at_period_end);

        let portal_map: Map<String, Value> = serde_json::from_value(json!({
            "provider": "stripe",
            "provider_customer_id": "cus_123",
            "return_url": "https://app.example.test/billing"
        }))
        .unwrap();
        let (p_prov, p_env, p_customer, p_return) =
            parse_portal_request(&portal_map, BillingEnvironment::Sandbox).unwrap();
        assert_eq!(p_prov, BillingProviderId::Stripe);
        assert_eq!(p_env, BillingEnvironment::Sandbox);
        assert_eq!(p_customer.as_deref(), Some("cus_123"));
        assert_eq!(p_return, "https://app.example.test/billing");

        let portal_omitted_map: Map<String, Value> = serde_json::from_value(json!({
            "provider": "stripe",
            "returnUrl": "https://app.example.test/billing"
        }))
        .unwrap();
        let (p_prov, p_env, p_customer, p_return) =
            parse_portal_request(&portal_omitted_map, BillingEnvironment::Sandbox).unwrap();
        assert_eq!(p_prov, BillingProviderId::Stripe);
        assert_eq!(p_env, BillingEnvironment::Sandbox);
        assert_eq!(p_customer, None);
        assert_eq!(p_return, "https://app.example.test/billing");
    }

    #[test]
    fn parse_checkout_pwyw_zero_and_nonzero_validation() {
        let account_id = AccountId::new();

        // Zero amount with omitted paymentMethod and omitted payer defaults to Other + None.
        let zero_omitted: Map<String, Value> = serde_json::from_value(json!({
            "provider": "stripe",
            "planKey": "ebook",
            "providerPriceId": "price_ebook_pwyw",
            "interval": "one_time",
            "amountMinor": 0,
            "currency": "BRL",
            "successUrl": "https://app.example.test/billing/ok",
            "cancelUrl": "https://app.example.test/billing/cancel"
        }))
        .unwrap();
        let (_, _, req) =
            parse_checkout_request(&zero_omitted, account_id, BillingEnvironment::Sandbox).unwrap();
        assert_eq!(req.amount, Money::new(0, CurrencyCode::BRL));
        assert_eq!(req.payment_method, PaymentMethodKind::Other);
        assert!(req.payer.is_none());

        // Zero amount with empty/whitespace paymentMethod and empty payer email is accepted.
        let zero_empty: Map<String, Value> = serde_json::from_value(json!({
            "provider": "stripe",
            "planKey": "ebook",
            "providerPriceId": "price_ebook_pwyw",
            "interval": "one_time",
            "amount": { "minorUnits": 0, "currency": "BRL" },
            "paymentMethod": "   ",
            "successUrl": "https://app.example.test/billing/ok",
            "cancelUrl": "https://app.example.test/billing/cancel",
            "payer": { "email": "  ", "name": "Ada" }
        }))
        .unwrap();
        let (_, _, req) =
            parse_checkout_request(&zero_empty, account_id, BillingEnvironment::Sandbox).unwrap();
        assert_eq!(req.payment_method, PaymentMethodKind::Other);
        let payer = req.payer.unwrap();
        assert_eq!(payer.email, "");
        assert_eq!(payer.name.as_deref(), Some("Ada"));

        // Zero amount with null paymentMethod also defaults to Other.
        let zero_null: Map<String, Value> = serde_json::from_value(json!({
            "provider": "stripe",
            "planKey": "ebook",
            "providerPriceId": "price_ebook_pwyw",
            "interval": "one_time",
            "amountMinor": 0,
            "currency": "BRL",
            "paymentMethod": null,
            "successUrl": "https://app.example.test/billing/ok",
            "cancelUrl": "https://app.example.test/billing/cancel"
        }))
        .unwrap();
        let (_, _, req) =
            parse_checkout_request(&zero_null, account_id, BillingEnvironment::Sandbox).unwrap();
        assert_eq!(req.payment_method, PaymentMethodKind::Other);

        // Zero amount with explicit paymentMethod still validates and preserves it.
        let zero_card: Map<String, Value> = serde_json::from_value(json!({
            "provider": "stripe",
            "planKey": "ebook",
            "providerPriceId": "price_ebook_pwyw",
            "interval": "one_time",
            "amountMinor": 0,
            "currency": "BRL",
            "paymentMethod": "card",
            "successUrl": "https://app.example.test/billing/ok",
            "cancelUrl": "https://app.example.test/billing/cancel"
        }))
        .unwrap();
        let (_, _, req) =
            parse_checkout_request(&zero_card, account_id, BillingEnvironment::Sandbox).unwrap();
        assert_eq!(req.payment_method, PaymentMethodKind::Card);

        // Negative amount rejected.
        let negative: Map<String, Value> = serde_json::from_value(json!({
            "provider": "stripe",
            "planKey": "ebook",
            "providerPriceId": "price_ebook_pwyw",
            "interval": "one_time",
            "amountMinor": -1,
            "currency": "BRL",
            "paymentMethod": "card",
            "successUrl": "https://app.example.test/billing/ok",
            "cancelUrl": "https://app.example.test/billing/cancel"
        }))
        .unwrap();
        assert_eq!(
            parse_checkout_request(&negative, account_id, BillingEnvironment::Sandbox).unwrap_err(),
            "invalid amount"
        );

        // Non-zero amount still rejects missing paymentMethod and empty payer email.
        let nonzero_no_method: Map<String, Value> = serde_json::from_value(json!({
            "provider": "stripe",
            "planKey": "ebook",
            "providerPriceId": "price_ebook_pwyw",
            "interval": "one_time",
            "amountMinor": 1500,
            "currency": "BRL",
            "successUrl": "https://app.example.test/billing/ok",
            "cancelUrl": "https://app.example.test/billing/cancel"
        }))
        .unwrap();
        assert_eq!(
            parse_checkout_request(&nonzero_no_method, account_id, BillingEnvironment::Sandbox)
                .unwrap_err(),
            "invalid payment_method"
        );

        let nonzero_empty_email: Map<String, Value> = serde_json::from_value(json!({
            "provider": "stripe",
            "planKey": "ebook",
            "providerPriceId": "price_ebook_pwyw",
            "interval": "one_time",
            "amountMinor": 1500,
            "currency": "BRL",
            "paymentMethod": "card",
            "successUrl": "https://app.example.test/billing/ok",
            "cancelUrl": "https://app.example.test/billing/cancel",
            "payer": { "email": "" }
        }))
        .unwrap();
        assert_eq!(
            parse_checkout_request(&nonzero_empty_email, account_id, BillingEnvironment::Sandbox)
                .unwrap_err(),
            "invalid payer email"
        );

        // Reserved PWYW and public-lead metadata keys cannot be spoofed via client HTTP payload.
        let spoofed_meta: Map<String, Value> = serde_json::from_value(json!({
            "provider": "stripe",
            "planKey": "pro",
            "providerPriceId": "price_pro_fixed",
            "interval": "monthly",
            "amountMinor": 4900,
            "currency": "BRL",
            "paymentMethod": "card",
            "successUrl": "https://app.example.test/billing/ok",
            "cancelUrl": "https://app.example.test/billing/cancel",
            "metadata": {
                "pricing_mode": "pay_what_you_want",
                "suggested_amount_minor": "1",
                "public_lead_id": "01950000-0000-7000-8000-000000000001",
                "Public_Lead_Id": "01950000-0000-7000-8000-000000000002",
                "utm_source": "landing"
            }
        }))
        .unwrap();
        let (_, _, spoofed_req) =
            parse_checkout_request(&spoofed_meta, account_id, BillingEnvironment::Sandbox).unwrap();
        assert!(!spoofed_req.metadata.contains_key("pricing_mode"));
        assert!(!spoofed_req.metadata.contains_key("suggested_amount_minor"));
        assert!(!spoofed_req.metadata.contains_key("public_lead_id"));
        assert!(!spoofed_req.metadata.contains_key("Public_Lead_Id"));
        assert_eq!(
            spoofed_req.metadata.get("utm_source").map(String::as_str),
            Some("landing")
        );
    }

    #[tokio::test]
    async fn public_billing_routes_register_and_validate_origin_hosts() {
        let cipher =
            Arc::new(BillingPiiCipher::new("k1", [0x11; 32], [0x22; 32]).expect("probe cipher"));
        let service = BillingService::new(
            BillingProviderRegistry::new(),
            cipher,
            BillingConfig::default(),
        );
        let public_app = Application::configure()
            .replace_env(Env::default())
            .with_providers(|providers| {
                providers.add(BillingServiceProvider);
            })
            .with_services(move |services| {
                services.instance(service);
            })
            .with_routing(|routing, _| {
                routing.routes(register_public_billing_routes);
            })
            .create();
        let oversized_token = "a".repeat(260);
        let res = public_app
            .get(format!("/checkout/public/thanks/{oversized_token}"))
            .await;
        assert_eq!(res.status().as_u16(), 404);

        // When app.url is unset/invalid, non-loopback Host headers must be rejected.
        assert_eq!(
            resolve_public_app_origin_from("", None, Some("attacker.example.test")),
            "http://localhost"
        );
        assert_eq!(
            resolve_public_app_origin_from("", Some("https"), Some("attacker.example.test:443")),
            "http://localhost"
        );
        assert_eq!(
            resolve_public_app_origin_from("invalid", None, Some("evil.test/path")),
            "http://localhost"
        );
        assert_eq!(
            resolve_public_app_origin_from("", None, Some("127.0.0.1:8080")),
            "http://127.0.0.1:8080"
        );
        assert_eq!(
            resolve_public_app_origin_from("", None, Some("localhost:3000")),
            "http://localhost:3000"
        );
        assert_eq!(
            resolve_public_app_origin_from("", Some("https"), Some("[::1]:8443")),
            "https://[::1]:8443"
        );
        assert_eq!(
            resolve_public_app_origin_from(
                "https://app.example.test/",
                Some("http"),
                Some("attacker.example.test"),
            ),
            "https://app.example.test"
        );

        assert!(is_valid_http_origin("https://app.example.test"));
        assert!(is_valid_http_origin("http://127.0.0.1:8080"));
        assert!(!is_valid_http_origin("javascript:alert(1)"));
        assert!(!is_valid_http_origin("https://evil.test@good.test"));
        assert!(!is_valid_http_origin("https://app.example.test\r\nInjected"));

        assert!(is_valid_host_header("localhost:3000"));
        assert!(is_valid_host_header("[::1]:8080"));
        assert!(!is_valid_host_header("evil.test/path"));
        assert!(!is_valid_host_header("user@evil.test"));
        assert!(!is_valid_host_header("localhost:0"));
        assert!(is_loopback_host("127.0.0.1:55455"));
        assert!(is_loopback_host("[::1]:3000"));
        assert!(!is_loopback_host("app.example.test"));
    }

    #[test]
    fn parse_public_checkout_input_accepts_camel_and_snake_case() {
        let price_id = uuid::Uuid::nil();
        let body: Map<String, Value> = serde_json::from_value(json!({
            "email": "guest@example.test",
            "name": "Guest",
            "priceId": price_id.to_string(),
            "planCode": "supporter",
            "amountMinor": 0,
            "marketingConsent": true
        }))
        .unwrap();
        let parsed = parse_public_checkout_input(
            &body,
            Some("127.0.0.1".to_owned()),
            "http://localhost".to_owned(),
        )
        .unwrap();
        assert_eq!(parsed.email, "guest@example.test");
        assert_eq!(parsed.name.as_deref(), Some("Guest"));
        assert_eq!(parsed.price_id, Some(price_id));
        assert_eq!(parsed.plan_code.as_deref(), Some("supporter"));
        assert_eq!(parsed.amount_minor, 0);
        assert!(parsed.marketing_consent);

        let missing_target: Map<String, Value> = serde_json::from_value(json!({
            "email": "guest@example.test",
            "amountMinor": 0
        }))
        .unwrap();
        assert_eq!(
            parse_public_checkout_input(&missing_target, None, "http://localhost".to_owned())
                .unwrap_err(),
            "price_id or plan_code is required"
        );
    }
}
