//! HTTP route registration and handlers for `kit-api`.

use kit_core::i18n::IsoDateTime;
use kit_core::inertia::render_page;
use kit_core::tenancy::{ActorContext, TenantContext};
use laravel::container::Inject;
use laravel::http::{IntoResponse, Json, Request, Response, StatusCode};
use laravel::routing::{Params, Router};
use serde_json::{Map, Value, json};

use crate::dto::{ApiKeyDto, ApiKeysPageProps, ApiScopeOptionDto, CreatedApiKeyResponseDto};
use crate::key::{ApiKeyEnvironment, ApiKeyId};
use crate::openapi::OpenApiRegistry;
use crate::provider::{PERMISSION_MANAGE, PERMISSION_READ};
use crate::service::ApiConfig;
use crate::service::{ApiKeyService, CreateApiKeyInput};
use crate::ApiError;

/// Register the settings web routes for API key management.
///
/// Host applications MUST mount these routes behind authentication, CSRF
/// protection, and tenant-resolution middleware that insert matching
/// [`ActorContext`] and [`TenantContext`] extensions. Handlers fail closed when
/// either extension is missing, unauthenticated, or points at a different
/// account or user.
pub fn register_web_routes(route: &mut Router) {
    route.get("/settings/api-keys", show_api_keys);
    route.post("/settings/api-keys", store_api_key);
    route.delete("/settings/api-keys/{id}", revoke_api_key);
}

/// Register public API documentation routes.
pub fn register_api_routes(route: &mut Router) {
    route.get("/api/openapi.json", show_openapi_document);
}

async fn show_api_keys(
    service: Inject<ApiKeyService>,
    config: Inject<ApiConfig>,
    request: Request,
) -> Response {
    let actor = match require_actor_and_tenant(&request, PERMISSION_READ) {
        Ok(actor) => actor,
        Err(response) => return response,
    };

    match service.list_keys(&actor).await {
        Ok(records) => {
            let keys: Vec<ApiKeyDto> = records.iter().map(ApiKeyDto::from).collect();
            let available_scopes: Vec<ApiScopeOptionDto> = actor
                .permissions
                .iter()
                .filter(|permission| permission.as_str() != "*")
                .map(|scope| ApiScopeOptionDto {
                    scope: scope.clone(),
                    label: scope_label(scope),
                })
                .collect();
            let props = ApiKeysPageProps {
                keys,
                available_scopes,
                environments: vec![ApiKeyEnvironment::Live, ApiKeyEnvironment::Test],
                default_environment: config.default_environment,
                can_manage: actor.has_permission(PERMISSION_MANAGE),
                default_rate_limit_per_minute: config.rate_limit.default_key_limit,
                max_rate_limit_per_minute: config.rate_limit.max_key_limit,
            };
            render_page(props).into_response()
        }
        Err(error) => api_error_response(&error),
    }
}

async fn store_api_key(
    service: Inject<ApiKeyService>,
    config: Inject<ApiConfig>,
    request: Request,
) -> Response {
    let actor = match require_actor_and_tenant(&request, PERMISSION_MANAGE) {
        Ok(actor) => actor,
        Err(response) => return response,
    };
    let input = match parse_body_map(&request) {
        Ok(map) => map,
        Err(response) => return response,
    };
    let create_input = match parse_create_input(&input, config.default_environment) {
        Ok(input) => input,
        Err(message) => return error_json(StatusCode::BAD_REQUEST, message),
    };

    match service.create_key(&actor, create_input).await {
        Ok(created) => {
            let dto = CreatedApiKeyResponseDto {
                api_key: ApiKeyDto::from(&created.api_key),
                plaintext_key: created.plaintext_key.expose_secret().to_owned(),
            };
            Json(dto)
                .into_response()
                .with_status(StatusCode::CREATED)
        }
        Err(error) => api_error_response(&error),
    }
}

async fn revoke_api_key(
    service: Inject<ApiKeyService>,
    params: Params<String>,
    request: Request,
) -> Response {
    let actor = match require_actor_and_tenant(&request, PERMISSION_MANAGE) {
        Ok(actor) => actor,
        Err(response) => return response,
    };
    let key_id = match ApiKeyId::parse(params.0.trim()) {
        Ok(id) => id,
        Err(_) => return error_json(StatusCode::BAD_REQUEST, "invalid api key id"),
    };

    match service.revoke_key(&actor, key_id).await {
        Ok(record) => {
            if is_inertia_request(&request) {
                inertia_redirect("/settings/api-keys")
            } else {
                Json(json!({ "apiKey": ApiKeyDto::from(&record) })).into_response()
            }
        }
        Err(error) => api_error_response(&error),
    }
}

async fn show_openapi_document(registry: Inject<OpenApiRegistry>) -> Response {
    let document = registry.document();
    Json(document)
        .into_response()
        .with_status(StatusCode::OK)
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn require_actor_and_tenant(request: &Request, permission: &str) -> Result<ActorContext, Response> {
    let Some(actor) = request.extension::<ActorContext>() else {
        return Err(error_json(StatusCode::UNAUTHORIZED, "authentication required"));
    };
    if !actor.is_authenticated() {
        return Err(error_json(StatusCode::UNAUTHORIZED, "authentication required"));
    }
    let Some(tenant) = request.extension::<TenantContext>() else {
        return Err(error_json(StatusCode::FORBIDDEN, "tenant context required"));
    };
    let Some(account_id) = actor.active_account_id else {
        return Err(error_json(StatusCode::FORBIDDEN, "tenant context required"));
    };
    let Some(user_id) = actor.user_id else {
        return Err(error_json(StatusCode::FORBIDDEN, "tenant context required"));
    };
    if tenant.account_id != account_id || tenant.user_id != user_id {
        return Err(error_json(StatusCode::FORBIDDEN, "tenant context mismatch"));
    }
    if !actor.has_permission(permission) {
        return Err(error_json(StatusCode::FORBIDDEN, "forbidden"));
    }
    Ok(actor.clone())
}

fn is_inertia_request(request: &Request) -> bool {
    request.header("x-inertia").is_some()
}

fn inertia_redirect(location: &str) -> Response {
    laravel::http::Redirect::to(location)
        .status(StatusCode::SEE_OTHER)
        .into_response()
}

fn scope_label(scope: &str) -> String {
    let mut label = String::with_capacity(scope.len());
    for (index, part) in scope.split('.').enumerate() {
        if index > 0 {
            label.push(' ');
        }
        let mut chars = part.chars();
        if let Some(first) = chars.next() {
            label.extend(first.to_uppercase());
            label.extend(chars);
        }
    }
    label
}

fn error_json(status: StatusCode, message: &'static str) -> Response {
    (status, Json(json!({ "error": message }))).into_response()
}

fn api_error_response(error: &ApiError) -> Response {
    let status = match error {
        ApiError::Validation(_) | ApiError::Parse(_) | ApiError::Crypto(_) => StatusCode::BAD_REQUEST,
        ApiError::Unauthorized(_) => StatusCode::UNAUTHORIZED,
        ApiError::Forbidden(_) => StatusCode::FORBIDDEN,
        ApiError::NotFound(_) => StatusCode::NOT_FOUND,
        ApiError::Conflict(_) => StatusCode::CONFLICT,
        ApiError::RateLimited(_) => StatusCode::TOO_MANY_REQUESTS,
        ApiError::Database(_) | ApiError::Internal(_) => StatusCode::INTERNAL_SERVER_ERROR,
    };
    let message = match error {
        ApiError::Validation(_) | ApiError::Parse(_) | ApiError::Crypto(_) => "invalid request",
        ApiError::Unauthorized(_) => "unauthorized",
        ApiError::Forbidden(_) => "forbidden",
        ApiError::NotFound(_) => "not found",
        ApiError::Conflict(_) => "conflict",
        ApiError::RateLimited(_) => "rate limit exceeded",
        ApiError::Database(_) | ApiError::Internal(_) => "internal server error",
    };
    error_json(status, message)
}

fn parse_body_map(request: &Request) -> Result<Map<String, Value>, Response> {
    request
        .parse::<Map<String, Value>>()
        .map_err(|_| error_json(StatusCode::BAD_REQUEST, "invalid request body"))
}

fn lookup<'a>(input: &'a Map<String, Value>, keys: &[&str]) -> Option<&'a Value> {
    keys.iter().find_map(|key| input.get(*key))
}

fn parse_create_input(
    input: &Map<String, Value>,
    default_environment: ApiKeyEnvironment,
) -> Result<CreateApiKeyInput, &'static str> {
    let name = lookup(input, &["name"])
        .and_then(Value::as_str)
        .ok_or("name is required")?
        .to_owned();

    let environment = match lookup(input, &["environment"]) {
        None | Some(Value::Null) => default_environment,
        Some(Value::String(raw)) => raw
            .parse::<ApiKeyEnvironment>()
            .map_err(|_| "invalid environment")?,
        Some(_) => return Err("invalid environment"),
    };

    let scopes = match lookup(input, &["scopes"]) {
        Some(Value::Array(items)) => {
            let mut scopes = Vec::with_capacity(items.len());
            for item in items {
                let Some(scope) = item.as_str() else {
                    return Err("scopes must be strings");
                };
                scopes.push(scope.to_owned());
            }
            scopes
        }
        _ => return Err("scopes must be a non-empty array"),
    };

    let rate_limit_per_minute = match lookup(
        input,
        &["rateLimitPerMinute", "rate_limit_per_minute"],
    ) {
        None | Some(Value::Null) => None,
        Some(value) => {
            let number = value.as_u64().ok_or("invalid rate_limit_per_minute")?;
            let number = u32::try_from(number).map_err(|_| "invalid rate_limit_per_minute")?;
            Some(number)
        }
    };

    let expires_at = match lookup(input, &["expiresAt", "expires_at"]) {
        None | Some(Value::Null) => None,
        Some(Value::String(raw)) => Some(
            IsoDateTime::parse_rfc3339(raw.trim()).map_err(|_| "invalid expires_at")?,
        ),
        Some(_) => return Err("invalid expires_at"),
    };

    Ok(CreateApiKeyInput {
        name,
        environment,
        scopes,
        rate_limit_per_minute,
        expires_at,
    })
}
