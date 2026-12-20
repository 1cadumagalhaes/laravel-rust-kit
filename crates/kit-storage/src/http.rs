//! HTTP route handlers for the storage module.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64_STANDARD;
use kit_core::inertia::render_page;
use kit_core::storage::{SignedUrlMethod, StorageDriver, StorageError, normalize_object_path};
use kit_core::tenancy::{AccountId, ActorContext, TenantContext, UserId};
use laravel::container::Inject;
use laravel::http::{IntoResponse, Json, Request, Response, StatusCode};
use laravel::routing::{Params, Router};
use serde_json::{Map, Value, json};
use uuid::Uuid;

use crate::config::{
    PERM_STORAGE_DELETE, PERM_STORAGE_READ, PERM_STORAGE_WRITE,
};
use crate::encoding::percent_decode;
use crate::service::{StorageService, StorageServiceError};

/// Register authenticated storage web routes.
pub fn register_web_routes(route: &mut Router) {
    route.get("/storage", show_index);
    route.get("/storage/objects", list_objects);
    route.post("/storage/objects", upload_object);
    route.post("/storage/objects/signed-download", signed_download);
    route.post("/storage/objects/signed-upload", signed_upload);
    route.delete("/storage/objects", delete_by_key);
    route.delete("/storage/objects/{id}", delete_by_id);
}

/// Register public signed URL routes (mounted outside session auth/CSRF).
pub fn register_signed_routes(route: &mut Router) {
    route.get("/storage/signed", signed_get);
    route.put("/storage/signed", signed_put);
}

// ---------------------------------------------------------------------------
// Authenticated web handlers
// ---------------------------------------------------------------------------

async fn show_index(service: Inject<StorageService>, request: Request) -> Response {
    let (tenant, actor) = match require_access(&request, PERM_STORAGE_READ) {
        Ok(value) => value,
        Err(response) => return response,
    };
    match service.page_props(tenant.account_id, &actor).await {
        Ok(props) => render_page(props).into_response(),
        Err(error) => service_error_response(&error),
    }
}

async fn list_objects(service: Inject<StorageService>, request: Request) -> Response {
    let (tenant, _actor) = match require_access(&request, PERM_STORAGE_READ) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let prefix = query_param(request.uri().query(), "prefix").unwrap_or_default();
    let prefix = if prefix.is_empty() {
        None
    } else {
        Some(prefix)
    };
    match service.list_objects(tenant.account_id, prefix.as_deref()).await {
        Ok(objects) => Json(json!({ "objects": objects })).into_response(),
        Err(error) => service_error_response(&error),
    }
}

async fn upload_object(service: Inject<StorageService>, request: Request) -> Response {
    let (tenant, actor) = match require_access(&request, PERM_STORAGE_WRITE) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let actor_user_id = Some(tenant.user_id);

    let parsed = if let Some(key) = request.header("x-storage-key") {
        let key = key.trim().to_owned();
        if key.is_empty() {
            return error_json(StatusCode::BAD_REQUEST, "missing storage key");
        }
        let Some(body) = request.content().cloned() else {
            return error_json(StatusCode::BAD_REQUEST, "request body is required");
        };
        let content_type = request
            .header("x-storage-content-type")
            .or_else(|| request.header("content-type"))
            .map(str::to_owned);
        let filename = request
            .header("x-storage-original-filename")
            .map(str::to_owned);
        (key, body, content_type, filename)
    } else {
        let input = match parse_body_map(&request) {
            Ok(input) => input,
            Err(response) => return response,
        };
        let Some(key) = optional_non_empty(&input, &["key"]) else {
            return error_json(StatusCode::BAD_REQUEST, "key is required");
        };
        let Some(encoded) = optional_non_empty(&input, &["contentBase64", "content_base64"]) else {
            return error_json(StatusCode::BAD_REQUEST, "contentBase64 is required");
        };
        let max_encoded_len = (service.config().max_upload_bytes.saturating_add(2) / 3)
            .saturating_mul(4);
        if u64::try_from(encoded.len()).unwrap_or(u64::MAX) > max_encoded_len {
            return error_json(StatusCode::PAYLOAD_TOO_LARGE, "upload exceeds maximum size");
        }
        let Ok(body) = BASE64_STANDARD.decode(encoded.as_bytes()) else {
            return error_json(StatusCode::BAD_REQUEST, "contentBase64 is invalid");
        };
        let content_type = optional_non_empty(&input, &["contentType", "content_type"]);
        let filename = optional_non_empty(&input, &["originalFilename", "original_filename"]);
        (key, bytes::Bytes::from(body), content_type, filename)
    };

    let (key, body, content_type, filename) = parsed;
    match service
        .upload(
            tenant.account_id,
            actor_user_id,
            &key,
            body,
            content_type.as_deref(),
            filename.as_deref(),
        )
        .await
    {
        Ok(object) => {
            let _ = actor;
            (StatusCode::CREATED, Json(json!({ "object": object }))).into_response()
        }
        Err(error) => service_error_response(&error),
    }
}

async fn signed_download(service: Inject<StorageService>, request: Request) -> Response {
    let (tenant, _actor) = match require_access(&request, PERM_STORAGE_READ) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let input = match parse_body_map(&request) {
        Ok(input) => input,
        Err(response) => return response,
    };
    let Some(key) = optional_non_empty(&input, &["key"]) else {
        return error_json(StatusCode::BAD_REQUEST, "key is required");
    };
    let ttl = match optional_u64(&input, &["ttlSeconds", "ttl_seconds", "ttl"]) {
        Ok(value) => value,
        Err(response) => return response,
    };
    match service
        .signed_download_url(tenant.account_id, &key, ttl)
        .await
    {
        Ok(dto) => Json(dto)
            .into_response()
            .with_header("cache-control", "private, no-store"),
        Err(error) => service_error_response(&error),
    }
}

async fn signed_upload(service: Inject<StorageService>, request: Request) -> Response {
    let (tenant, _actor) = match require_access(&request, PERM_STORAGE_WRITE) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let input = match parse_body_map(&request) {
        Ok(input) => input,
        Err(response) => return response,
    };
    let Some(key) = optional_non_empty(&input, &["key"]) else {
        return error_json(StatusCode::BAD_REQUEST, "key is required");
    };
    let content_type = optional_non_empty(&input, &["contentType", "content_type"]);
    let ttl = match optional_u64(&input, &["ttlSeconds", "ttl_seconds", "ttl"]) {
        Ok(value) => value,
        Err(response) => return response,
    };
    match service
        .signed_upload_url_for(
            tenant.account_id,
            Some(tenant.user_id),
            &key,
            content_type.as_deref(),
            ttl,
        )
        .await
    {
        Ok(dto) => Json(dto)
            .into_response()
            .with_header("cache-control", "private, no-store"),
        Err(error) => service_error_response(&error),
    }
}

async fn delete_by_key(service: Inject<StorageService>, request: Request) -> Response {
    let (tenant, _actor) = match require_access(&request, PERM_STORAGE_DELETE) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let input = match parse_body_map(&request) {
        Ok(input) => input,
        Err(response) => return response,
    };
    let Some(key) = optional_non_empty(&input, &["key"]) else {
        return error_json(StatusCode::BAD_REQUEST, "key is required");
    };
    match service
        .delete_object(tenant.account_id, Some(tenant.user_id), &key)
        .await
    {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(error) => service_error_response(&error),
    }
}

async fn delete_by_id(
    service: Inject<StorageService>,
    params: Params<String>,
    request: Request,
) -> Response {
    let (tenant, _actor) = match require_access(&request, PERM_STORAGE_DELETE) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let Ok(id) = Uuid::parse_str(params.0.trim()) else {
        return error_json(StatusCode::BAD_REQUEST, "invalid object id");
    };
    match service
        .delete_object_by_id(tenant.account_id, Some(tenant.user_id), id)
        .await
    {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(error) => service_error_response(&error),
    }
}

// ---------------------------------------------------------------------------
// Signed URL handlers
// ---------------------------------------------------------------------------

async fn signed_get(service: Inject<StorageService>, request: Request) -> Response {
    let query = request.uri().query().unwrap_or("");
    let driver = match service.driver().local_driver() {
        Some(driver) => driver,
        None => return error_json(StatusCode::FORBIDDEN, "signed URLs are unavailable"),
    };
    let verified = match driver.verify_signed_url("GET", query, None) {
        Ok(verified) => verified,
        Err(error) => return signed_error_response(&error),
    };
    if verified.method != SignedUrlMethod::Get {
        return error_json(StatusCode::FORBIDDEN, "signed URL method mismatch");
    }
    let content_type = match driver.content_type(&verified.key).await {
        Ok(content_type) => content_type,
        Err(error) => return signed_error_response(&error),
    };
    match driver.get(&verified.key).await {
        Ok(body) => {
            let content_type = content_type.unwrap_or_else(|| "application/octet-stream".to_owned());
            let response = Response::new(body)
                .with_status(StatusCode::OK)
                .with_header("content-type", content_type.clone())
                .with_header("cache-control", "private, no-store")
                .with_header("x-content-type-options", "nosniff");
            if is_active_content_type(&content_type) {
                response.with_header("content-disposition", "attachment")
            } else {
                response
            }
        }
        Err(error) => signed_error_response(&error),
    }
}

async fn signed_put(service: Inject<StorageService>, request: Request) -> Response {
    let query = request.uri().query().unwrap_or("");
    let driver = match service.driver().local_driver() {
        Some(driver) => driver,
        None => return error_json(StatusCode::FORBIDDEN, "signed URLs are unavailable"),
    };
    let content_type = request.header("content-type").map(str::to_owned);
    let verified = match driver.verify_signed_url("PUT", query, content_type.as_deref()) {
        Ok(verified) => verified,
        Err(error) => return signed_error_response(&error),
    };
    if verified.method != SignedUrlMethod::Put {
        return error_json(StatusCode::FORBIDDEN, "signed URL method mismatch");
    }
    let Some(body) = request.content().cloned() else {
        return error_json(StatusCode::BAD_REQUEST, "request body is required");
    };
    let size = u64::try_from(body.len()).unwrap_or(u64::MAX);
    if size > service.config().max_upload_bytes {
        return error_json(StatusCode::PAYLOAD_TOO_LARGE, "upload exceeds maximum size");
    }
    let (account_id, object_key) = match parse_tenant_signed_key(&verified.key) {
        Ok(parsed) => parsed,
        Err(response) => return response,
    };
    let uploaded_by = match verified.uploader.as_deref() {
        Some(raw) => match Uuid::parse_str(raw) {
            Ok(user_id) => Some(UserId::from_uuid(user_id)),
            Err(_) => return error_json(StatusCode::FORBIDDEN, "signed URL uploader is invalid"),
        },
        None => None,
    };
    let existed = match driver.exists(&verified.key).await {
        Ok(existed) => existed,
        Err(error) => return signed_error_response(&error),
    };
    if let Err(error) = driver
        .put(&verified.key, body.clone(), content_type.as_deref())
        .await
    {
        return signed_error_response(&error);
    }
    match service
        .record_signed_upload(
            account_id,
            uploaded_by,
            &object_key,
            &body,
            content_type.as_deref(),
        )
        .await
    {
        Ok(_) => Response::new(StatusCode::NO_CONTENT)
            .with_header("cache-control", "private, no-store")
            .with_header("x-content-type-options", "nosniff"),
        Err(error) => {
            if !existed {
                let _ = driver.delete(&verified.key).await;
            }
            service_error_response(&error)
        }
    }
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn require_access(
    request: &Request,
    permission: &str,
) -> Result<(TenantContext, ActorContext), Response> {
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
    Ok((tenant.clone(), actor.clone()))
}

fn parse_body_map(request: &Request) -> Result<Map<String, Value>, Response> {
    request
        .parse::<Map<String, Value>>()
        .map_err(|_| error_json(StatusCode::BAD_REQUEST, "invalid request body"))
}

fn optional_non_empty(input: &Map<String, Value>, keys: &[&str]) -> Option<String> {
    keys.iter()
        .find_map(|key| input.get(*key))
        .filter(|value| !value.is_null())
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(ToOwned::to_owned)
}

fn optional_u64(input: &Map<String, Value>, keys: &[&str]) -> Result<Option<u64>, Response> {
    let Some(value) = keys
        .iter()
        .find_map(|key| input.get(*key))
        .filter(|value| !value.is_null())
    else {
        return Ok(None);
    };
    value
        .as_u64()
        .map(Some)
        .ok_or_else(|| error_json(StatusCode::BAD_REQUEST, "invalid ttlSeconds"))
}

fn query_param(query: Option<&str>, name: &str) -> Option<String> {
    let query = query?;
    for pair in query.split('&') {
        let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
        let Ok(decoded_key) = percent_decode(key) else {
            continue;
        };
        if decoded_key == name {
            return percent_decode(value).ok();
        }
    }
    None
}

fn parse_tenant_signed_key(key: &str) -> Result<(AccountId, String), Response> {
    let Some(rest) = key.strip_prefix("tenants/") else {
        return Err(error_json(
            StatusCode::FORBIDDEN,
            "signed URL key is not tenant scoped",
        ));
    };
    let Some((account_segment, object_key)) = rest.split_once('/') else {
        return Err(error_json(
            StatusCode::FORBIDDEN,
            "signed URL account is invalid",
        ));
    };
    let Ok(account_uuid) = Uuid::parse_str(account_segment) else {
        return Err(error_json(
            StatusCode::FORBIDDEN,
            "signed URL account is invalid",
        ));
    };
    if account_uuid.to_string() != account_segment {
        return Err(error_json(
            StatusCode::FORBIDDEN,
            "signed URL account is invalid",
        ));
    }
    let normalized = normalize_object_path(object_key, false).map_err(|_| {
        error_json(StatusCode::BAD_REQUEST, "invalid storage path")
    })?;
    if normalized != object_key {
        return Err(error_json(StatusCode::BAD_REQUEST, "invalid storage path"));
    }
    Ok((AccountId::from_uuid(account_uuid), normalized))
}

fn is_active_content_type(content_type: &str) -> bool {
    let essence = content_type
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    matches!(
        essence.as_str(),
        "text/html"
            | "application/xhtml+xml"
            | "image/svg+xml"
            | "text/javascript"
            | "application/javascript"
    )
}

fn error_json(status: StatusCode, message: &'static str) -> Response {
    (status, Json(json!({ "error": message }))).into_response()
}

fn service_error_response(error: &StorageServiceError) -> Response {
    let (status, message) = match error {
        StorageServiceError::UploadTooLarge { .. } => {
            (StatusCode::PAYLOAD_TOO_LARGE, "upload exceeds maximum size")
        }
        StorageServiceError::NotFound(_) => (StatusCode::NOT_FOUND, "storage object not found"),
        StorageServiceError::InvalidRequest(_) => (StatusCode::BAD_REQUEST, "invalid storage request"),
        StorageServiceError::Storage(StorageError::InvalidPath { .. }) => {
            (StatusCode::BAD_REQUEST, "invalid storage path")
        }
        StorageServiceError::Storage(StorageError::NotFound { .. }) => {
            (StatusCode::NOT_FOUND, "storage object not found")
        }
        StorageServiceError::Storage(StorageError::Unauthorized(_)) => {
            (StatusCode::FORBIDDEN, "forbidden")
        }
        StorageServiceError::Storage(StorageError::ExpirationOutOfRange { .. }) => {
            (StatusCode::BAD_REQUEST, "invalid signed URL expiry")
        }
        _ => (StatusCode::INTERNAL_SERVER_ERROR, "storage operation failed"),
    };
    error_json(status, message)
}

fn signed_error_response(error: &StorageError) -> Response {
    let (status, message) = match error {
        StorageError::NotFound { .. } => (StatusCode::NOT_FOUND, "storage object not found"),
        StorageError::InvalidPath { .. } => (StatusCode::BAD_REQUEST, "invalid signed URL"),
        StorageError::Unauthorized(_) => (StatusCode::FORBIDDEN, "forbidden"),
        StorageError::ExpirationOutOfRange { .. } => {
            (StatusCode::BAD_REQUEST, "invalid signed URL expiry")
        }
        _ => (StatusCode::INTERNAL_SERVER_ERROR, "storage operation failed"),
    };
    error_json(status, message)
}
