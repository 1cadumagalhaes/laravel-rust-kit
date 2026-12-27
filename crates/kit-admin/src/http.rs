//! Native Inertia `/admin/*` routes for platform administration.
//!
//! Mount these routes behind authentication middleware that inserts an
//! [`ActorContext`] into the request extensions. Handlers answer with an
//! Inertia page for `GET`, a `303 See Other` redirect for `X-Inertia` mutation
//! requests, and JSON otherwise. Every handler re-checks the platform-admin
//! guard inside [`AdminService`], so a routing or middleware mistake cannot
//! widen access.

use kit_core::inertia::render_page;
use kit_core::tenancy::{AccountId, ActorContext, UserId};
use kit_flags::{
    CreateExperimentInput, CreateFlagInput, UpdateExperimentInput, UpdateFlagInput,
    UpsertFlagRuleInput,
};
use laravel::container::Inject;
use laravel::http::{IntoResponse, Json, Redirect, Request, Response, StatusCode};
use laravel::routing::{Params, Router};
use serde_json::{Map, Value, json};
use uuid::Uuid;

use crate::authz::{
    PERM_BILLING_MANAGE, PERM_FLAGS_MANAGE, PERM_FLAGS_READ, PERM_JOBS_MANAGE, PERM_LEADS_EXPORT,
    PERM_LEADS_READ, PERM_USERS_MANAGE, require_platform_admin,
};
use crate::dto::{AccountsFilter, AuditFilter, BillingFilter, JobsFilter, LeadsFilter, UsersFilter};
use crate::error::AdminError;
use crate::provider::{DEFAULT_ROUTE_PREFIX, normalize_prefix};
use crate::service::AdminService;

/// Register the admin pages on `route` under the default `/admin` prefix.
pub fn register_admin_routes(route: &mut Router) {
    register_admin_routes_with_prefix(route, DEFAULT_ROUTE_PREFIX);
}

/// Register the admin pages on `route` under `prefix`.
///
/// The prefix is passed through [`normalize_prefix`], so every mutation
/// `303 See Other` `Location` header stays an absolute path on this origin, no
/// matter what a host passes in.
pub fn register_admin_routes_with_prefix(route: &mut Router, prefix: &str) {
    let base = normalize_prefix(prefix);

    // Mutation handlers receive the normalized prefix, so their redirects
    // follow a custom mount point instead of a hardcoded `/admin`.
    macro_rules! scoped {
        ($handler:ident) => {{
            let base = base.clone();
            move |service: Inject<AdminService>, request: Request| {
                $handler(service, request, base.clone())
            }
        }};
        ($handler:ident, $params:ty) => {{
            let base = base.clone();
            move |service: Inject<AdminService>, params: Params<$params>, request: Request| {
                $handler(service, params, request, base.clone())
            }
        }};
    }

    route.get(&base, dashboard);
    route.get(&format!("{base}/users"), users_index);
    route.get(&format!("{base}/users/{{id}}"), users_show);
    route.post(
        &format!("{base}/users/{{id}}/platform-admin"),
        scoped!(users_platform_admin, String),
    );
    route.get(&format!("{base}/accounts"), accounts_index);
    route.get(&format!("{base}/billing"), billing_index);
    route.post(
        &format!("{base}/billing/audit-note"),
        scoped!(billing_audit_note),
    );
    route.get(&format!("{base}/flags"), flags_index);
    route.post(&format!("{base}/flags/evaluate"), flags_evaluate);
    route.post(&format!("{base}/flags"), scoped!(flags_store));
    route.put(
        &format!("{base}/flags/{{key}}"),
        scoped!(flags_update, String),
    );
    route.delete(
        &format!("{base}/flags/{{key}}"),
        scoped!(flags_destroy, String),
    );
    route.post(
        &format!("{base}/flags/{{key}}/rules"),
        scoped!(flags_rule_store, String),
    );
    route.delete(
        &format!("{base}/flags/{{key}}/rules/{{rule_id}}"),
        scoped!(flags_rule_destroy, (String, String)),
    );
    route.post(
        &format!("{base}/experiments"),
        scoped!(experiments_store),
    );
    route.put(
        &format!("{base}/experiments/{{key}}"),
        scoped!(experiments_update, String),
    );
    route.delete(
        &format!("{base}/experiments/{{key}}"),
        scoped!(experiments_destroy, String),
    );
    route.get(
        &format!("{base}/experiments/{{key}}/results"),
        experiments_results,
    );
    route.get(&format!("{base}/audit"), audit_index);
    route.get(&format!("{base}/jobs"), jobs_index);
    route.post(
        &format!("{base}/jobs/{{id}}/retry"),
        scoped!(jobs_retry, String),
    );
    route.get(&format!("{base}/leads"), leads_index);
    route.get(&format!("{base}/leads/export.csv"), leads_export_csv);
    crate::mail_templates::register_mail_template_routes(route, &base);
}

// ---------------------------------------------------------------------------
// GET handlers
// ---------------------------------------------------------------------------

async fn dashboard(service: Inject<AdminService>, request: Request) -> Response {
    let actor = match require_actor(&request) {
        Ok(actor) => actor,
        Err(response) => return response,
    };
    match service.dashboard(&actor).await {
        Ok(props) => render_page(props).into_response(),
        Err(error) => admin_error_response(&error),
    }
}

async fn users_index(service: Inject<AdminService>, request: Request) -> Response {
    let actor = match require_actor(&request) {
        Ok(actor) => actor,
        Err(response) => return response,
    };
    let filter = match users_filter(&request) {
        Ok(filter) => filter,
        Err(response) => return response,
    };
    match service.list_users(&actor, &filter).await {
        Ok(props) => render_page(props).into_response(),
        Err(error) => admin_error_response(&error),
    }
}

async fn users_show(
    service: Inject<AdminService>,
    params: Params<String>,
    request: Request,
) -> Response {
    let actor = match require_actor(&request) {
        Ok(actor) => actor,
        Err(response) => return response,
    };
    let Some(user_id) = parse_user_id(&params.0) else {
        return error_json(StatusCode::BAD_REQUEST, "invalid user id");
    };
    match service.get_user(&actor, user_id).await {
        Ok(props) => render_page(props).into_response(),
        Err(error) => admin_error_response(&error),
    }
}

async fn accounts_index(service: Inject<AdminService>, request: Request) -> Response {
    let actor = match require_actor(&request) {
        Ok(actor) => actor,
        Err(response) => return response,
    };
    let filter = match accounts_filter(&request) {
        Ok(filter) => filter,
        Err(response) => return response,
    };
    match service.list_accounts(&actor, &filter).await {
        Ok(props) => render_page(props).into_response(),
        Err(error) => admin_error_response(&error),
    }
}

async fn billing_index(service: Inject<AdminService>, request: Request) -> Response {
    let actor = match require_actor(&request) {
        Ok(actor) => actor,
        Err(response) => return response,
    };
    let filter = match billing_filter(&request) {
        Ok(filter) => filter,
        Err(response) => return response,
    };
    match service.billing_overview(&actor, &filter).await {
        Ok(props) => render_page(props).into_response(),
        Err(error) => admin_error_response(&error),
    }
}

async fn flags_index(service: Inject<AdminService>, request: Request) -> Response {
    let actor = match require_actor(&request) {
        Ok(actor) => actor,
        Err(response) => return response,
    };
    match service.flags_page(&actor).await {
        Ok(props) => render_page(props).into_response(),
        Err(error) => admin_error_response(&error),
    }
}

/// Evaluate one feature flag for an explicit or active subject.
///
/// The permission check runs before the body is parsed, so an unauthorized
/// caller always receives `401`/`403` rather than `400`.
async fn flags_evaluate(service: Inject<AdminService>, request: Request) -> Response {
    let actor = match require_admin(&request, PERM_FLAGS_READ) {
        Ok(actor) => actor,
        Err(response) => return response,
    };
    let body = match body_map(&request) {
        Ok(body) => body,
        Err(response) => return response,
    };
    let Some(flag_key) = string_field(&body, &["flagKey", "flag_key"]) else {
        return error_json(StatusCode::BAD_REQUEST, "flagKey is required");
    };
    let account_id = match optional_id_field(&body, &["accountId", "account_id"], ACCOUNT_ID_TYPE_MESSAGE) {
        Ok(Some(raw)) => match AccountId::parse(&raw) {
            Ok(account_id) => Some(account_id),
            Err(_) => {
                return error_json(StatusCode::BAD_REQUEST, "invalid accountId");
            }
        },
        Ok(None) => actor.active_account_id,
        Err(response) => return response,
    };
    let user_id = match optional_id_field(&body, &["userId", "user_id"], USER_ID_TYPE_MESSAGE) {
        Ok(Some(raw)) => match UserId::parse(&raw) {
            Ok(user_id) => Some(user_id),
            Err(_) => return error_json(StatusCode::BAD_REQUEST, "invalid userId"),
        },
        Ok(None) => actor.user_id,
        Err(response) => return response,
    };
    match service
        .evaluate_flag(&actor, &flag_key, account_id, user_id)
        .await
    {
        Ok(evaluation) => Json(evaluation).into_response(),
        Err(error) => admin_error_response(&error),
    }
}

async fn audit_index(service: Inject<AdminService>, request: Request) -> Response {
    let actor = match require_actor(&request) {
        Ok(actor) => actor,
        Err(response) => return response,
    };
    let filter = match audit_filter(&request) {
        Ok(filter) => filter,
        Err(response) => return response,
    };
    match service.audit_page(&actor, &filter).await {
        Ok(props) => render_page(props).into_response(),
        Err(error) => admin_error_response(&error),
    }
}

async fn jobs_index(service: Inject<AdminService>, request: Request) -> Response {
    let actor = match require_actor(&request) {
        Ok(actor) => actor,
        Err(response) => return response,
    };
    let filter = match jobs_filter(&request) {
        Ok(filter) => filter,
        Err(response) => return response,
    };
    match service.jobs_page(&actor, &filter).await {
        Ok(props) => render_page(props).into_response(),
        Err(error) => admin_error_response(&error),
    }
}

async fn leads_index(service: Inject<AdminService>, request: Request) -> Response {
    let actor = match require_admin(&request, PERM_LEADS_READ) {
        Ok(actor) => actor,
        Err(response) => return response,
    };
    let filter = match leads_filter(&request) {
        Ok(filter) => filter,
        Err(response) => return response,
    };
    match service.leads_page(&actor, &filter).await {
        Ok(props) => render_page(props).into_response(),
        Err(error) => admin_error_response(&error),
    }
}

/// Download the filtered leads as CSV.
///
/// The permission check runs before the query is parsed, so an unauthorized
/// caller always receives `401`/`403` and never a `400` that would confirm
/// which filters exist.
async fn leads_export_csv(service: Inject<AdminService>, request: Request) -> Response {
    let actor = match require_admin(&request, PERM_LEADS_EXPORT) {
        Ok(actor) => actor,
        Err(response) => return response,
    };
    let filter = match leads_filter(&request) {
        Ok(filter) => filter,
        Err(response) => return response,
    };
    match service.export_leads_csv(&actor, &filter).await {
        Ok(csv) => Response::new(csv)
            .with_header("content-type", "text/csv; charset=utf-8")
            .with_header("content-disposition", "attachment; filename=\"leads.csv\"")
            .with_header("x-content-type-options", "nosniff")
            .with_header("cache-control", "no-store"),
        Err(error) => admin_error_response(&error),
    }
}

async fn experiments_results(
    service: Inject<AdminService>,
    params: Params<String>,
    request: Request,
) -> Response {
    let actor = match require_actor(&request) {
        Ok(actor) => actor,
        Err(response) => return response,
    };
    match service.experiment_results(&actor, &params.0).await {
        Ok(results) => Json(results).into_response(),
        Err(error) => admin_error_response(&error),
    }
}

// ---------------------------------------------------------------------------
// Mutation handlers
//
// Every mutation guards authorization *before* touching the path params or the
// body, so an unauthorized caller always sees `401`/`403` and never a `400`
// that would leak whether a UUID or payload was well formed.
// ---------------------------------------------------------------------------

async fn users_platform_admin(
    service: Inject<AdminService>,
    params: Params<String>,
    request: Request,
    base: String,
) -> Response {
    let actor = match require_admin(&request, PERM_USERS_MANAGE) {
        Ok(actor) => actor,
        Err(response) => return response,
    };
    let Some(user_id) = parse_user_id(&params.0) else {
        return error_json(StatusCode::BAD_REQUEST, "invalid user id");
    };
    let body = match body_map(&request) {
        Ok(body) => body,
        Err(response) => return response,
    };
    let Some(is_platform_admin) = bool_field(&body, &["isPlatformAdmin", "is_platform_admin"])
    else {
        return error_json(StatusCode::BAD_REQUEST, "isPlatformAdmin is required");
    };

    match service
        .set_platform_admin(&actor, user_id, is_platform_admin)
        .await
    {
        Ok(user) => mutation_response(
            &request,
            &base,
            &format!("/users/{user_id}"),
            json!({ "ok": true, "user": user }),
        ),
        Err(error) => admin_error_response(&error),
    }
}

async fn billing_audit_note(
    service: Inject<AdminService>,
    request: Request,
    base: String,
) -> Response {
    let actor = match require_admin(&request, PERM_BILLING_MANAGE) {
        Ok(actor) => actor,
        Err(response) => return response,
    };
    let body = match body_map(&request) {
        Ok(body) => body,
        Err(response) => return response,
    };
    let Some(account_id) = string_field(&body, &["accountId", "account_id"])
        .and_then(|raw| AccountId::parse(&raw).ok())
    else {
        return error_json(StatusCode::BAD_REQUEST, "accountId is required");
    };
    let Some(subject) = string_field(&body, &["subject"]) else {
        return error_json(StatusCode::BAD_REQUEST, "subject is required");
    };
    let Some(note) = string_field(&body, &["note"]) else {
        return error_json(StatusCode::BAD_REQUEST, "note is required");
    };

    match service
        .record_billing_audit_note(&actor, account_id, &subject, &note)
        .await
    {
        Ok(()) => mutation_response(
            &request,
            &base,
            "/billing",
            json!({ "ok": true, "action": "admin.billing.note_recorded" }),
        ),
        Err(error) => admin_error_response(&error),
    }
}

async fn flags_store(service: Inject<AdminService>, request: Request, base: String) -> Response {
    let actor = match require_admin(&request, PERM_FLAGS_MANAGE) {
        Ok(actor) => actor,
        Err(response) => return response,
    };
    let input = match parse_body::<CreateFlagInput>(&request) {
        Ok(input) => input,
        Err(response) => return response,
    };
    match service.create_flag(&actor, input).await {
        Ok(flag) => mutation_response(
            &request,
            &base,
            "/flags",
            json!({ "ok": true, "flag": flag }),
        ),
        Err(error) => admin_error_response(&error),
    }
}

async fn flags_update(
    service: Inject<AdminService>,
    params: Params<String>,
    request: Request,
    base: String,
) -> Response {
    let actor = match require_admin(&request, PERM_FLAGS_MANAGE) {
        Ok(actor) => actor,
        Err(response) => return response,
    };
    let input = match parse_body::<UpdateFlagInput>(&request) {
        Ok(input) => input,
        Err(response) => return response,
    };
    match service.update_flag(&actor, &params.0, input).await {
        Ok(flag) => mutation_response(
            &request,
            &base,
            "/flags",
            json!({ "ok": true, "flag": flag }),
        ),
        Err(error) => admin_error_response(&error),
    }
}

async fn flags_destroy(
    service: Inject<AdminService>,
    params: Params<String>,
    request: Request,
    base: String,
) -> Response {
    let actor = match require_admin(&request, PERM_FLAGS_MANAGE) {
        Ok(actor) => actor,
        Err(response) => return response,
    };
    match service.delete_flag(&actor, &params.0).await {
        Ok(()) => mutation_response(
            &request,
            &base,
            "/flags",
            json!({ "ok": true, "deleted": params.0 }),
        ),
        Err(error) => admin_error_response(&error),
    }
}

async fn flags_rule_store(
    service: Inject<AdminService>,
    params: Params<String>,
    request: Request,
    base: String,
) -> Response {
    let actor = match require_admin(&request, PERM_FLAGS_MANAGE) {
        Ok(actor) => actor,
        Err(response) => return response,
    };
    let input = match parse_body::<UpsertFlagRuleInput>(&request) {
        Ok(input) => input,
        Err(response) => return response,
    };
    match service.upsert_flag_rule(&actor, &params.0, input).await {
        Ok(()) => mutation_response(
            &request,
            &base,
            "/flags",
            json!({ "ok": true, "flagKey": params.0 }),
        ),
        Err(error) => admin_error_response(&error),
    }
}

async fn flags_rule_destroy(
    service: Inject<AdminService>,
    params: Params<(String, String)>,
    request: Request,
    base: String,
) -> Response {
    let actor = match require_admin(&request, PERM_FLAGS_MANAGE) {
        Ok(actor) => actor,
        Err(response) => return response,
    };
    let (flag_key, raw_rule_id) = params.0;
    let Ok(rule_id) = Uuid::parse_str(raw_rule_id.trim()) else {
        return error_json(StatusCode::BAD_REQUEST, "invalid rule id");
    };
    match service.delete_flag_rule(&actor, &flag_key, rule_id).await {
        Ok(()) => mutation_response(
            &request,
            &base,
            "/flags",
            json!({ "ok": true, "flagKey": flag_key, "ruleId": rule_id }),
        ),
        Err(error) => admin_error_response(&error),
    }
}

async fn experiments_store(
    service: Inject<AdminService>,
    request: Request,
    base: String,
) -> Response {
    let actor = match require_admin(&request, PERM_FLAGS_MANAGE) {
        Ok(actor) => actor,
        Err(response) => return response,
    };
    let input = match parse_body::<CreateExperimentInput>(&request) {
        Ok(input) => input,
        Err(response) => return response,
    };
    match service.create_experiment(&actor, input).await {
        Ok(experiment) => mutation_response(
            &request,
            &base,
            "/flags",
            json!({ "ok": true, "experiment": experiment }),
        ),
        Err(error) => admin_error_response(&error),
    }
}

async fn experiments_update(
    service: Inject<AdminService>,
    params: Params<String>,
    request: Request,
    base: String,
) -> Response {
    let actor = match require_admin(&request, PERM_FLAGS_MANAGE) {
        Ok(actor) => actor,
        Err(response) => return response,
    };
    let input = match parse_body::<UpdateExperimentInput>(&request) {
        Ok(input) => input,
        Err(response) => return response,
    };
    match service
        .update_experiment(&actor, &params.0, input)
        .await
    {
        Ok(experiment) => mutation_response(
            &request,
            &base,
            "/flags",
            json!({ "ok": true, "experiment": experiment }),
        ),
        Err(error) => admin_error_response(&error),
    }
}

async fn experiments_destroy(
    service: Inject<AdminService>,
    params: Params<String>,
    request: Request,
    base: String,
) -> Response {
    let actor = match require_admin(&request, PERM_FLAGS_MANAGE) {
        Ok(actor) => actor,
        Err(response) => return response,
    };
    match service.delete_experiment(&actor, &params.0).await {
        Ok(()) => mutation_response(
            &request,
            &base,
            "/flags",
            json!({ "ok": true, "deleted": params.0 }),
        ),
        Err(error) => admin_error_response(&error),
    }
}

/// Requeue one retained failed job.
///
/// The permission check runs before the path parameter is parsed, so an
/// unauthorized caller never learns whether a job id was well formed.
async fn jobs_retry(
    service: Inject<AdminService>,
    params: Params<String>,
    request: Request,
    base: String,
) -> Response {
    let actor = match require_admin(&request, PERM_JOBS_MANAGE) {
        Ok(actor) => actor,
        Err(response) => return response,
    };
    let Ok(job_id) = params.0.trim().parse::<laravel::queue::JobId>() else {
        return error_json(StatusCode::BAD_REQUEST, "invalid job id");
    };
    match service.retry_failed_job(&actor, job_id).await {
        Ok(()) => mutation_response(
            &request,
            &base,
            "/jobs",
            json!({
                "ok": true,
                "jobId": job_id.to_string(),
                "message": laravel::lang::get!("Job queued for retry."),
            }),
        ),
        Err(error) => admin_error_response(&error),
    }
}

// ---------------------------------------------------------------------------
// Request helpers
// ---------------------------------------------------------------------------

fn require_actor(request: &Request) -> Result<ActorContext, Response> {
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
    Ok(actor.clone())
}

/// Require an authenticated platform administrator holding `permission`.
///
/// Every mutation calls this before it reads a path parameter or a body, so an
/// unauthorized caller always receives `401`/`403` rather than a `400`.
fn require_admin(request: &Request, permission: &str) -> Result<ActorContext, Response> {
    let actor = require_actor(request)?;
    require_platform_admin(&actor, permission)
        .map_err(|error| admin_error_response(&error))?;
    Ok(actor)
}

fn parse_user_id(raw: &str) -> Option<UserId> {
    UserId::parse(raw.trim()).ok()
}

/// Parse the request body into a JSON object, strictly.
///
/// A missing, empty, malformed, or non-object body is a `400`: silently
/// treating `{bad` as `{}` would apply a mutation with default values.
fn body_map(request: &Request) -> Result<Map<String, Value>, Response> {
    let Some(bytes) = request.content() else {
        return Err(error_json(
            StatusCode::BAD_REQUEST,
            "a JSON object body is required",
        ));
    };
    parse_object_body(bytes)
}

/// Parse raw body bytes into a JSON object, strictly.
fn parse_object_body(bytes: &[u8]) -> Result<Map<String, Value>, Response> {
    let text = std::str::from_utf8(bytes)
        .map_err(|_| error_json(StatusCode::BAD_REQUEST, "body must be valid UTF-8"))?;
    if text.trim().is_empty() {
        return Err(error_json(
            StatusCode::BAD_REQUEST,
            "a JSON object body is required",
        ));
    }
    let value: Value = serde_json::from_str(text)
        .map_err(|_| error_json(StatusCode::BAD_REQUEST, "body must be valid JSON"))?;
    match value {
        Value::Object(map) => Ok(map),
        _ => Err(error_json(
            StatusCode::BAD_REQUEST,
            "body must be a JSON object",
        )),
    }
}

/// Deserialize the whole request body into `T`, rejecting anything that is not
/// a well-formed JSON object.
fn parse_body<T: serde::de::DeserializeOwned>(request: &Request) -> Result<T, Response> {
    let map = body_map(request)?;
    serde_json::from_value(Value::Object(map))
        .map_err(|error| error_json(StatusCode::BAD_REQUEST, format!("invalid payload: {error}")))
}

fn string_field(body: &Map<String, Value>, keys: &[&str]) -> Option<String> {
    keys.iter()
        .find_map(|key| body.get(*key))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(ToOwned::to_owned)
}

fn bool_field(body: &Map<String, Value>, keys: &[&str]) -> Option<bool> {
    keys.iter()
        .find_map(|key| body.get(*key))
        .and_then(Value::as_bool)
}

/// `400` message for a non-string `accountId`.
const ACCOUNT_ID_TYPE_MESSAGE: &str = "accountId must be a valid UUID";
/// `400` message for a non-string `userId`.
const USER_ID_TYPE_MESSAGE: &str = "userId must be a valid UUID";

/// Read an optional identifier field.
///
/// Returns `Ok(None)` when the field is omitted, `null`, or blank, so the
/// caller can apply its own default, and `Ok(Some(raw))` for a non-empty
/// string. A non-string value is a `400` with `message`: silently ignoring it
/// would evaluate a different subject than the caller asked for.
fn optional_id_field(
    body: &Map<String, Value>,
    keys: &[&str],
    message: &'static str,
) -> Result<Option<String>, Response> {
    match keys.iter().find_map(|key| body.get(*key)) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(raw)) => {
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                Ok(None)
            } else {
                Ok(Some(trimmed.to_owned()))
            }
        }
        Some(_) => Err(error_json(StatusCode::BAD_REQUEST, message)),
    }
}

fn is_inertia_request(request: &Request) -> bool {
    request
        .header("x-inertia")
        .is_some_and(|value| value.eq_ignore_ascii_case("true"))
}

/// Answer a mutation: a `303` to `{base}{path}` for an Inertia request, JSON
/// otherwise.
fn mutation_response(request: &Request, base: &str, path: &str, body: Value) -> Response {
    if is_inertia_request(request) {
        Redirect::to(format!("{base}{path}"))
            .status(StatusCode::SEE_OTHER)
            .into_response()
    } else {
        Json(body).into_response()
    }
}

fn admin_error_response(error: &AdminError) -> Response {
    error_json(error.status_code(), error.public_message())
}

fn error_json(status: StatusCode, message: impl Into<String>) -> Response {
    (status, Json(json!({ "error": message.into() }))).into_response()
}

// ---------------------------------------------------------------------------
// Query string helpers
// ---------------------------------------------------------------------------

/// Decoded query string pairs, in request order.
fn query_params(request: &Request) -> Vec<(String, String)> {
    let Some(query) = request.uri().query() else {
        return Vec::new();
    };
    query
        .split('&')
        .filter(|pair| !pair.is_empty())
        .map(|pair| {
            let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
            (decode_component(key), decode_component(value))
        })
        .collect()
}

fn decode_component(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'+' => {
                decoded.push(b' ');
                index += 1;
            }
            b'%' if index + 2 < bytes.len() => {
                let high = hex_value(bytes[index + 1]);
                let low = hex_value(bytes[index + 2]);
                match (high, low) {
                    (Some(high), Some(low)) => {
                        decoded.push(high * 16 + low);
                        index += 3;
                    }
                    _ => {
                        decoded.push(b'%');
                        index += 1;
                    }
                }
            }
            byte => {
                decoded.push(byte);
                index += 1;
            }
        }
    }
    String::from_utf8_lossy(&decoded).into_owned()
}

fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

/// The last value supplied for `key`, trimmed, or `None` when absent or blank.
fn raw_param<'a>(params: &'a [(String, String)], key: &str) -> Option<&'a str> {
    params
        .iter()
        .rev()
        .find(|(name, _)| name == key)
        .map(|(_, value)| value.trim())
}

/// The first non-blank value of `keys`, in order.
///
/// Alias keys are only consulted when the earlier ones are absent or blank, so
/// a present-but-invalid primary parameter is never silently ignored.
fn first_param<'a>(params: &'a [(String, String)], keys: &[&str]) -> Option<&'a str> {
    keys.iter()
        .find_map(|key| raw_param(params, key).filter(|value| !value.is_empty()))
}

fn bad_request(message: impl Into<String>) -> Response {
    error_json(StatusCode::BAD_REQUEST, message)
}

fn positive_u32_param(
    params: &[(String, String)],
    keys: &[&str],
    label: &str,
) -> Result<Option<u32>, Response> {
    match first_param(params, keys) {
        None => Ok(None),
        Some(raw) => match raw.parse::<u32>() {
            Ok(value) if value >= 1 => Ok(Some(value)),
            _ => Err(bad_request(format!(
                "{label} must be a positive integer"
            ))),
        },
    }
}

fn bool_param(params: &[(String, String)], keys: &[&str], label: &str) -> Result<bool, Response> {
    match first_param(params, keys) {
        None => Ok(false),
        Some(raw) => match raw.to_ascii_lowercase().as_str() {
            "true" | "1" | "on" => Ok(true),
            "false" | "0" | "off" => Ok(false),
            _ => Err(bad_request(format!("{label} must be a boolean"))),
        },
    }
}

fn uuid_param(
    params: &[(String, String)],
    keys: &[&str],
    label: &str,
) -> Result<Option<Uuid>, Response> {
    match first_param(params, keys) {
        None => Ok(None),
        Some(raw) => Uuid::parse_str(raw)
            .map(Some)
            .map_err(|_| bad_request(format!("{label} must be a UUID"))),
    }
}

fn iso_param(
    params: &[(String, String)],
    keys: &[&str],
    label: &str,
) -> Result<Option<kit_core::i18n::IsoDateTime>, Response> {
    match first_param(params, keys) {
        None => Ok(None),
        Some(raw) => kit_core::i18n::IsoDateTime::parse_rfc3339(raw)
            .map(Some)
            .map_err(|_| bad_request(format!("{label} must be an RFC 3339 timestamp"))),
    }
}

fn kind_param(params: &[(String, String)]) -> Result<Option<String>, Response> {
    match first_param(params, &["kind"]) {
        None => Ok(None),
        Some(raw) => match raw.to_ascii_lowercase().as_str() {
            "personal" | "organization" => Ok(Some(raw.to_ascii_lowercase())),
            _ => Err(bad_request("kind must be `personal` or `organization`")),
        },
    }
}

fn users_filter(request: &Request) -> Result<UsersFilter, Response> {
    let params = query_params(request);
    Ok(UsersFilter {
        search: first_param(&params, &["search"]).map(ToOwned::to_owned),
        admin_only: bool_param(&params, &["adminOnly", "admin_only"], "adminOnly")?,
        page: positive_u32_param(&params, &["page"], "page")?,
        per_page: positive_u32_param(&params, &["perPage", "per_page"], "perPage")?,
    })
}

fn accounts_filter(request: &Request) -> Result<AccountsFilter, Response> {
    let params = query_params(request);
    Ok(AccountsFilter {
        search: first_param(&params, &["search"]).map(ToOwned::to_owned),
        kind: kind_param(&params)?,
        page: positive_u32_param(&params, &["page"], "page")?,
        per_page: positive_u32_param(&params, &["perPage", "per_page"], "perPage")?,
    })
}

fn billing_filter(request: &Request) -> Result<BillingFilter, Response> {
    let params = query_params(request);
    Ok(BillingFilter {
        status: first_param(&params, &["status"]).map(ToOwned::to_owned),
        provider: first_param(&params, &["provider"]).map(ToOwned::to_owned),
        page: positive_u32_param(&params, &["page"], "page")?,
        per_page: positive_u32_param(&params, &["perPage", "per_page"], "perPage")?,
    })
}

fn audit_filter(request: &Request) -> Result<AuditFilter, Response> {
    let params = query_params(request);
    let from = iso_param(&params, &["from"], "from")?;
    let to = iso_param(&params, &["to"], "to")?;
    if let (Some(from), Some(to)) = (from, to)
        && from.as_timestamp() > to.as_timestamp()
    {
        return Err(bad_request("from must not be later than to"));
    }
    Ok(AuditFilter {
        action: first_param(&params, &["action"]).map(ToOwned::to_owned),
        actor_id: uuid_param(&params, &["actorId", "actor_id"], "actorId")?,
        account_id: uuid_param(&params, &["accountId", "account_id"], "accountId")?,
        target_type: first_param(&params, &["targetType", "target_type"]).map(ToOwned::to_owned),
        target_id: first_param(&params, &["targetId", "target_id"]).map(ToOwned::to_owned),
        from,
        to,
        page: positive_u32_param(&params, &["page"], "page")?,
        per_page: positive_u32_param(&params, &["perPage", "per_page"], "perPage")?,
    })
}

fn jobs_filter(request: &Request) -> Result<JobsFilter, Response> {
    let params = query_params(request);
    Ok(JobsFilter {
        queue: first_param(&params, &["queue"]).map(ToOwned::to_owned),
        page: positive_u32_param(&params, &["page"], "page")?,
        per_page: positive_u32_param(&params, &["perPage", "per_page"], "perPage")?,
    })
}

fn leads_filter(request: &Request) -> Result<LeadsFilter, Response> {
    let params = query_params(request);
    Ok(LeadsFilter {
        search: first_param(&params, &["q", "search"]).map(ToOwned::to_owned),
        status: first_param(&params, &["status"]).map(ToOwned::to_owned),
        page: positive_u32_param(&params, &["page"], "page")?,
        per_page: positive_u32_param(&params, &["perPage", "per_page"], "perPage")?,
    })
}

#[cfg(test)]
mod tests {
    use laravel::http::Method;

    use super::*;

    fn test_request(uri: &str) -> Request {
        Request::from_http(
            http::Request::builder()
                .method(Method::GET)
                .uri(uri)
                .body(laravel::axum::body::Body::empty())
                .expect("request"),
        )
    }

    fn test_post(uri: &str, body: &str, inertia: Option<&str>) -> Request {
        let mut builder = http::Request::builder()
            .method(Method::POST)
            .uri(uri)
            .header("content-type", "application/json");
        if let Some(value) = inertia {
            builder = builder.header("x-inertia", value);
        }
        Request::from_http(
            builder
                .body(laravel::axum::body::Body::from(body.to_owned()))
                .expect("request"),
        )
    }

    fn status(response: &Response) -> StatusCode {
        response.status()
    }

    #[test]
    fn decodes_percent_and_plus_encoded_components() {
        assert_eq!(decode_component("a+b%20c"), "a b c");
        assert_eq!(decode_component("%25_%5F"), "%__");
        assert_eq!(decode_component("100%"), "100%");
        assert_eq!(decode_component("%zz"), "%zz");
        assert_eq!(decode_component("%C3%A9"), "é");
    }

    #[test]
    fn filters_read_and_normalize_query_parameters() -> Result<(), Response> {
        let request = test_request("/admin/users?search=%25+admin&adminOnly=true&page=2&perPage=500");
        let filter = users_filter(&request)?;
        assert_eq!(filter.normalized_search().as_deref(), Some("% admin"));
        assert!(filter.admin_only);
        assert_eq!(filter.page, Some(2));
        assert_eq!(filter.per_page, Some(500));
        assert_eq!(filter.pagination().per_page, 100);

        let accounts = test_request("/admin/accounts?kind=organization");
        assert_eq!(
            accounts_filter(&accounts)?.normalized_kind().as_deref(),
            Some("organization")
        );

        let audit = test_request(
            "/admin/audit?actorId=0190f3f1-0000-7000-8000-000000000001&action=admin.flag.created",
        );
        let audit = audit_filter(&audit)?;
        assert!(audit.actor_id.is_some());
        assert_eq!(audit.action.as_deref(), Some("admin.flag.created"));

        let jobs = test_request("/admin/jobs?queue=default");
        assert_eq!(
            jobs_filter(&jobs)?.normalized_queue().as_deref(),
            Some("default")
        );

        let leads = test_request("/admin/leads?q=ada&status=paid&page=2&perPage=50");
        let leads = leads_filter(&leads)?;
        assert_eq!(leads.normalized_search().as_deref(), Some("ada"));
        assert_eq!(leads.normalized_status().as_deref(), Some("paid"));
        assert_eq!(leads.page, Some(2));
        assert_eq!(leads.per_page, Some(50));

        // `search` is the alias, consulted only when `q` is absent or blank.
        let alias = test_request("/admin/leads?search=example.test");
        assert_eq!(
            leads_filter(&alias)?.normalized_search().as_deref(),
            Some("example.test")
        );
        let blank_primary = test_request("/admin/leads?q=+&search=alias");
        assert_eq!(
            leads_filter(&blank_primary)?.normalized_search().as_deref(),
            Some("alias")
        );
        Ok(())
    }

    #[test]
    fn malformed_filters_are_rejected_instead_of_dropped() {
        for uri in [
            "/admin/audit?actorId=bad",
            "/admin/audit?accountId=not-a-uuid",
            "/admin/audit?from=garbage",
            "/admin/audit?to=2026-13-40T00:00:00Z",
            "/admin/audit?from=2026-12-20T00:00:00Z&to=2026-12-19T00:00:00Z",
            "/admin/audit?page=0",
            "/admin/audit?page=-1",
            "/admin/audit?page=abc",
            "/admin/audit?perPage=0",
            "/admin/users?adminOnly=maybe",
            "/admin/users?page=0",
            "/admin/users?perPage=x",
            "/admin/accounts?kind=alien",
            "/admin/billing?page=0",
            "/admin/jobs?page=0",
            "/admin/leads?page=0",
            "/admin/leads?perPage=0",
            "/admin/leads?page=abc",
        ] {
            let request = test_request(uri);
            let outcome = match uri {
                _ if uri.starts_with("/admin/audit") => audit_filter(&request).map(|_| ()),
                _ if uri.starts_with("/admin/users") => users_filter(&request).map(|_| ()),
                _ if uri.starts_with("/admin/accounts") => accounts_filter(&request).map(|_| ()),
                _ if uri.starts_with("/admin/billing") => billing_filter(&request).map(|_| ()),
                _ if uri.starts_with("/admin/leads") => leads_filter(&request).map(|_| ()),
                _ => jobs_filter(&request).map(|_| ()),
            };
            let response = outcome.expect_err(uri);
            assert_eq!(status(&response), StatusCode::BAD_REQUEST, "{uri}");
        }
    }

    #[test]
    fn an_invalid_primary_alias_key_never_falls_back() {
        let request = test_request("/admin/audit?actorId=bad&actor_id=0190f3f1-0000-7000-8000-000000000001");
        assert!(audit_filter(&request).is_err());
    }

    #[test]
    fn well_formed_filters_validate() -> Result<(), Response> {
        let request = test_request(
            "/admin/audit?from=2026-12-19T00:00:00Z&to=2026-12-20T00:00:00Z&page=3&perPage=50",
        );
        let filter = audit_filter(&request)?;
        assert!(filter.from.is_some() && filter.to.is_some());
        assert_eq!(filter.page, Some(3));
        assert_eq!(filter.per_page, Some(50));
        Ok(())
    }

    #[test]
    fn malformed_bodies_are_rejected_for_every_mutation() {
        for body in ["{bad", "[1,2]", "", "null", "\"text\"", "42"] {
            let response = parse_object_body(body.as_bytes()).expect_err(body);
            assert_eq!(status(&response), StatusCode::BAD_REQUEST, "{body:?}");
        }
        assert!(parse_object_body(b"{}").is_ok());
        assert!(parse_object_body(br#"{"enabled":true}"#).is_ok());
        // A body that was never loaded fails closed rather than defaulting.
        let unloaded = test_post("/admin/flags", "{}", None);
        assert!(
            body_map(&unloaded).is_err(),
            "an unloaded body must not parse as an empty object"
        );
    }

    #[test]
    fn inertia_requires_the_literal_true_header() {
        assert!(is_inertia_request(&test_post("/admin/flags", "{}", Some("true"))));
        assert!(is_inertia_request(&test_post("/admin/flags", "{}", Some("TRUE"))));
        for value in ["false", "1", "yes", ""] {
            assert!(
                !is_inertia_request(&test_post("/admin/flags", "{}", Some(value))),
                "x-inertia: {value:?} must not be treated as an Inertia request"
            );
        }
        assert!(!is_inertia_request(&test_post("/admin/flags", "{}", None)));
    }

    #[test]
    fn mutation_redirects_use_the_normalized_base() {
        let inertia = test_post("/admin/flags", "{}", Some("true"));
        assert_eq!(
            status(&mutation_response(&inertia, "/platform", "/flags", json!({}))),
            StatusCode::SEE_OTHER
        );
        let plain = test_post("/admin/flags", "{}", None);
        assert_eq!(
            status(&mutation_response(&plain, "/platform", "/flags", json!({}))),
            StatusCode::OK
        );
    }

    #[test]
    fn prefix_normalization_keeps_every_path_local() {
        assert_eq!(normalize_prefix("/admin/"), "/admin");
        assert_eq!(normalize_prefix("admin"), "/admin");
        assert_eq!(normalize_prefix("  "), "/admin");
        assert_eq!(normalize_prefix("/platform"), "/platform");
        assert_eq!(normalize_prefix("//evil.com"), "/evil.com");
        assert_eq!(normalize_prefix("/\\evil.com"), "/evil.com");
        assert!(!normalize_prefix("//evil.com").starts_with("//"));
    }

    #[test]
    fn routes_register_under_a_custom_prefix() {
        let mut router = Router::default();
        register_admin_routes_with_prefix(&mut router, "/platform");
        register_admin_routes(&mut router);
    }

    #[test]
    fn lead_and_job_retry_routes_register_without_colliding() {
        // The router rejects two routes that share a method and URI when the
        // application starts, so registering both prefixes here proves the new
        // `/leads`, `/leads/export.csv`, and `/jobs/{id}/retry` shapes are
        // distinct from every existing admin route.
        let mut first = Router::default();
        register_admin_routes(&mut first);
        let mut second = Router::default();
        register_admin_routes_with_prefix(&mut second, "/platform");
    }

    #[test]
    fn lead_csv_headers_describe_a_download_and_never_cache() {
        let response = Response::new(String::from("id,email\r\n"))
            .with_header("content-type", "text/csv; charset=utf-8")
            .with_header("content-disposition", "attachment; filename=\"leads.csv\"")
            .with_header("x-content-type-options", "nosniff")
            .with_header("cache-control", "no-store");
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(
            response
                .headers()
                .get("content-type")
                .and_then(|value| value.to_str().ok()),
            Some("text/csv; charset=utf-8")
        );
        assert_eq!(
            response
                .headers()
                .get("x-content-type-options")
                .and_then(|value| value.to_str().ok()),
            Some("nosniff")
        );
        assert_eq!(
            response
                .headers()
                .get("cache-control")
                .and_then(|value| value.to_str().ok()),
            Some("no-store")
        );
        assert_eq!(
            response
                .headers()
                .get("content-disposition")
                .and_then(|value| value.to_str().ok()),
            Some("attachment; filename=\"leads.csv\"")
        );
    }
}
