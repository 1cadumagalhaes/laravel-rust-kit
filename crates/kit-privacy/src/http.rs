//! Authenticated privacy routes for `kit-privacy`.
//!
//! # Container prerequisite
//!
//! [`PrivacyServiceProvider`](crate::PrivacyServiceProvider) does **not** bind
//! [`PrivacyService`] automatically: building it requires a storage driver, a
//! sole-owner guard, and the audit/privacy registries of the host application.
//! Hosts must bind `PrivacyService` into the container before serving routes
//! registered by [`register_web_routes`].
//!
//! # Middleware placement
//!
//! Mount these routes behind authentication, CSRF, and tenant resolution
//! middleware that inserts [`ActorContext`] and [`TenantContext`] into request
//! extensions. Every handler answers `401` without an authenticated actor,
//! `403` without a tenant context, and `403` when the exact permission is
//! missing.

use kit_core::inertia::render_page;
use kit_core::tenancy::{AccountId, ActorContext, TenantContext, UserId};
use laravel::container::Inject;
use laravel::http::{IntoResponse, Json, Request, Response, StatusCode};
use laravel::routing::{Params, Router};
use serde_json::{Map, Value, json};
use uuid::Uuid;

use crate::config::{
    PERM_PRIVACY_CONSENT, PERM_PRIVACY_DELETE, PERM_PRIVACY_EXPORT, PERM_PRIVACY_READ,
};
use crate::dto::{PrivacyDeletionModeDto, PrivacyDeletionScopeDto};
use crate::error::PrivacyServiceError;
use crate::service::{PrivacyService, RecordConsentInput};

/// Register the authenticated, tenant-scoped privacy routes.
///
/// | Method | Path | Permission |
/// | --- | --- | --- |
/// | `GET` | `/settings/privacy` | `privacy.read` |
/// | `GET` | `/settings/privacy/exports` | `privacy.read` |
/// | `POST` | `/settings/privacy/exports` | `privacy.export` |
/// | `POST` | `/settings/privacy/exports/{id}/download-url` | `privacy.export` |
/// | `GET` | `/settings/privacy/deletions` | `privacy.read` |
/// | `POST` | `/settings/privacy/deletions` | `privacy.delete` |
/// | `GET` | `/settings/privacy/consents` | `privacy.read` |
/// | `POST` | `/settings/privacy/consents` | `privacy.consent` |
/// | `POST` | `/settings/privacy/consents/withdraw` | `privacy.consent` |
/// | `DELETE` | `/settings/privacy/consents/{purpose}` | `privacy.consent` |
pub fn register_web_routes(route: &mut Router) {
    route.get("/settings/privacy", show_settings);
    route.get("/settings/privacy/exports", list_exports);
    route.post("/settings/privacy/exports", create_export);
    route.post(
        "/settings/privacy/exports/{id}/download-url",
        issue_export_download_url,
    );
    route.get("/settings/privacy/deletions", list_deletions);
    route.post("/settings/privacy/deletions", create_deletion);
    route.get("/settings/privacy/consents", list_consents);
    route.post("/settings/privacy/consents", create_consent);
    route.post("/settings/privacy/consents/withdraw", withdraw_consent);
    route.delete(
        "/settings/privacy/consents/{purpose}",
        withdraw_consent_by_purpose,
    );
}

// ---------------------------------------------------------------------------
// Handlers
// ---------------------------------------------------------------------------

async fn show_settings(service: Inject<PrivacyService>, request: Request) -> Response {
    let (actor, tenant) = match require_actor_and_tenant(&request, PERM_PRIVACY_READ) {
        Ok(context) => context,
        Err(response) => return response,
    };

    match service.page_props(tenant.account_id, &actor).await {
        Ok(props) => render_page(props).into_response(),
        Err(err) => privacy_error_response(&err),
    }
}

async fn list_exports(service: Inject<PrivacyService>, request: Request) -> Response {
    let (actor, tenant) = match require_actor_and_tenant(&request, PERM_PRIVACY_READ) {
        Ok(context) => context,
        Err(response) => return response,
    };
    let Some(user_id) = actor.user_id else {
        return error_json(StatusCode::UNAUTHORIZED, "authentication required");
    };

    match service.list_exports(tenant.account_id, user_id).await {
        Ok(exports) => Json(json!({ "exports": exports })).into_response(),
        Err(err) => privacy_error_response(&err),
    }
}

async fn create_export(service: Inject<PrivacyService>, request: Request) -> Response {
    let (actor, tenant) = match require_actor_and_tenant(&request, PERM_PRIVACY_EXPORT) {
        Ok(context) => context,
        Err(response) => return response,
    };
    let Some(user_id) = actor.user_id else {
        return error_json(StatusCode::UNAUTHORIZED, "authentication required");
    };
    let input = match parse_body_map(&request) {
        Ok(map) => map,
        Err(response) => return response,
    };
    let scope = match optional_scope(&input) {
        Ok(scope) => scope,
        Err(message) => return error_json(StatusCode::BAD_REQUEST, message),
    };

    match service
        .request_export(tenant.account_id, user_id, scope)
        .await
    {
        Ok(completed) => export_completed_response(&completed),
        Err(err) => privacy_error_response(&err),
    }
}

async fn issue_export_download_url(
    service: Inject<PrivacyService>,
    params: Params<String>,
    request: Request,
) -> Response {
    let (actor, tenant) = match require_actor_and_tenant(&request, PERM_PRIVACY_EXPORT) {
        Ok(context) => context,
        Err(response) => return response,
    };
    let Some(user_id) = actor.user_id else {
        return error_json(StatusCode::UNAUTHORIZED, "authentication required");
    };
    let request_id = match Uuid::parse_str(params.0.trim()) {
        Ok(id) => id,
        Err(_) => return error_json(StatusCode::BAD_REQUEST, "invalid export id"),
    };

    match service
        .issue_export_download_url(tenant.account_id, user_id, request_id)
        .await
    {
        Ok(completed) => export_completed_response(&completed),
        Err(err) => privacy_error_response(&err),
    }
}

async fn list_deletions(service: Inject<PrivacyService>, request: Request) -> Response {
    let (actor, tenant) = match require_actor_and_tenant(&request, PERM_PRIVACY_READ) {
        Ok(context) => context,
        Err(response) => return response,
    };
    let Some(user_id) = actor.user_id else {
        return error_json(StatusCode::UNAUTHORIZED, "authentication required");
    };

    match service.list_deletions(tenant.account_id, user_id).await {
        Ok(deletions) => Json(json!({ "deletions": deletions })).into_response(),
        Err(err) => privacy_error_response(&err),
    }
}

async fn create_deletion(service: Inject<PrivacyService>, request: Request) -> Response {
    let (actor, tenant) = match require_actor_and_tenant(&request, PERM_PRIVACY_DELETE) {
        Ok(context) => context,
        Err(response) => return response,
    };
    let Some(user_id) = actor.user_id else {
        return error_json(StatusCode::UNAUTHORIZED, "authentication required");
    };
    let input = match parse_body_map(&request) {
        Ok(map) => map,
        Err(response) => return response,
    };
    let mode = match required_deletion_mode(&input) {
        Ok(mode) => mode,
        Err(message) => return error_json(StatusCode::BAD_REQUEST, message),
    };
    let scope = match required_deletion_scope(&input) {
        Ok(scope) => scope,
        Err(message) => return error_json(StatusCode::BAD_REQUEST, message),
    };
    let reason = input
        .get("reason")
        .and_then(Value::as_str)
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty());

    match service
        .request_deletion(tenant.account_id, user_id, mode, scope, reason)
        .await
    {
        Ok(request) => Json(json!({ "deletion": request })).into_response(),
        Err(PrivacyServiceError::SoleOwnerBlocked(blocks)) => (
            StatusCode::CONFLICT,
            Json(json!({
                "error": "deletion blocked: the user is the sole owner of an organization with active members",
                "blocks": blocks,
            })),
        )
            .into_response(),
        Err(err) => privacy_error_response(&err),
    }
}

async fn list_consents(service: Inject<PrivacyService>, request: Request) -> Response {
    let (actor, tenant) = match require_actor_and_tenant(&request, PERM_PRIVACY_READ) {
        Ok(context) => context,
        Err(response) => return response,
    };
    let Some(user_id) = actor.user_id else {
        return error_json(StatusCode::UNAUTHORIZED, "authentication required");
    };

    match service.list_consents(tenant.account_id, user_id).await {
        Ok(consents) => Json(json!({ "consents": consents })).into_response(),
        Err(err) => privacy_error_response(&err),
    }
}

async fn create_consent(service: Inject<PrivacyService>, request: Request) -> Response {
    let (actor, tenant) = match require_actor_and_tenant(&request, PERM_PRIVACY_CONSENT) {
        Ok(context) => context,
        Err(response) => return response,
    };
    let Some(user_id) = actor.user_id else {
        return error_json(StatusCode::UNAUTHORIZED, "authentication required");
    };
    let input = match parse_body_map(&request) {
        Ok(map) => map,
        Err(response) => return response,
    };
    let consent = match parse_consent_input(&input, &request) {
        Ok(input) => input,
        Err(message) => return error_json(StatusCode::BAD_REQUEST, message),
    };

    match service.record_consent(tenant.account_id, user_id, consent).await {
        Ok(consent) => Json(json!({ "consent": consent })).into_response(),
        Err(err) => privacy_error_response(&err),
    }
}

async fn withdraw_consent(service: Inject<PrivacyService>, request: Request) -> Response {
    let (actor, tenant) = match require_actor_and_tenant(&request, PERM_PRIVACY_CONSENT) {
        Ok(context) => context,
        Err(response) => return response,
    };
    let Some(user_id) = actor.user_id else {
        return error_json(StatusCode::UNAUTHORIZED, "authentication required");
    };
    let input = match parse_body_map(&request) {
        Ok(map) => map,
        Err(response) => return response,
    };
    let Some(purpose) = input.get("purpose").and_then(Value::as_str) else {
        return error_json(StatusCode::BAD_REQUEST, "missing purpose");
    };

    withdraw(&service, tenant.account_id, user_id, purpose).await
}

async fn withdraw_consent_by_purpose(
    service: Inject<PrivacyService>,
    params: Params<String>,
    request: Request,
) -> Response {
    let (actor, tenant) = match require_actor_and_tenant(&request, PERM_PRIVACY_CONSENT) {
        Ok(context) => context,
        Err(response) => return response,
    };
    let Some(user_id) = actor.user_id else {
        return error_json(StatusCode::UNAUTHORIZED, "authentication required");
    };

    withdraw(&service, tenant.account_id, user_id, params.0.trim()).await
}

async fn withdraw(
    service: &PrivacyService,
    account_id: AccountId,
    user_id: UserId,
    purpose: &str,
) -> Response {
    match service.withdraw_consent(account_id, user_id, purpose).await {
        Ok(consent) => Json(json!({ "consent": consent })).into_response(),
        Err(err) => privacy_error_response(&err),
    }
}

// ---------------------------------------------------------------------------
// Helpers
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

fn export_completed_response(completed: &crate::service::CompletedExport) -> Response {
    Json(json!({
        "export": completed.request,
        "downloadUrl": completed.download_url,
        "downloadExpiresAt": completed.download_expires_at,
    }))
    .into_response()
    .with_header("cache-control", "private, no-store")
}

fn error_json(status: StatusCode, message: &'static str) -> Response {
    (status, Json(json!({ "error": message }))).into_response()
}

fn privacy_error_response(err: &PrivacyServiceError) -> Response {
    match err {
        PrivacyServiceError::InvalidInput(_) => {
            error_json(StatusCode::BAD_REQUEST, "invalid privacy request")
        }
        PrivacyServiceError::NotFound(_) => {
            error_json(StatusCode::NOT_FOUND, "privacy record not found")
        }
        PrivacyServiceError::Forbidden(_) => error_json(StatusCode::FORBIDDEN, "forbidden"),
        PrivacyServiceError::Conflict(_) => {
            error_json(StatusCode::CONFLICT, "privacy operation conflict")
        }
        PrivacyServiceError::ExportExpired(_) => {
            error_json(StatusCode::GONE, "privacy export has expired")
        }
        PrivacyServiceError::SoleOwnerBlocked(_) => error_json(
            StatusCode::CONFLICT,
            "deletion blocked: the user is the sole owner of an organization with active members",
        ),
        PrivacyServiceError::Hook(_)
        | PrivacyServiceError::Storage(_)
        | PrivacyServiceError::Audit(_)
        | PrivacyServiceError::Database(_)
        | PrivacyServiceError::Config(_) => {
            error_json(StatusCode::INTERNAL_SERVER_ERROR, "privacy operation failed")
        }
    }
}

fn parse_body_map(request: &Request) -> Result<Map<String, Value>, Response> {
    request
        .parse::<Map<String, Value>>()
        .map_err(|_| error_json(StatusCode::BAD_REQUEST, "invalid request body"))
}

fn first_string<'a>(input: &'a Map<String, Value>, keys: &[&str]) -> Option<&'a str> {
    keys.iter()
        .find_map(|key| input.get(*key).and_then(Value::as_str))
        .map(str::trim)
        .filter(|value| !value.is_empty())
}

fn optional_scope(input: &Map<String, Value>) -> Result<bool, &'static str> {
    match first_string(input, &["scope"]) {
        None => Ok(true),
        Some("account") => Ok(true),
        Some("global") => Ok(false),
        Some(_) => Err("invalid scope"),
    }
}

fn required_deletion_mode(input: &Map<String, Value>) -> Result<PrivacyDeletionModeDto, &'static str> {
    match first_string(input, &["mode"]) {
        None => Ok(PrivacyDeletionModeDto::Delete),
        Some("delete") => Ok(PrivacyDeletionModeDto::Delete),
        Some("anonymize") => Ok(PrivacyDeletionModeDto::Anonymize),
        Some(_) => Err("invalid mode"),
    }
}

fn required_deletion_scope(
    input: &Map<String, Value>,
) -> Result<PrivacyDeletionScopeDto, &'static str> {
    match first_string(input, &["scope"]) {
        None => Ok(PrivacyDeletionScopeDto::Account),
        Some("account") => Ok(PrivacyDeletionScopeDto::Account),
        Some("global") => Ok(PrivacyDeletionScopeDto::Global),
        Some(_) => Err("invalid scope"),
    }
}

fn parse_consent_input(
    input: &Map<String, Value>,
    request: &Request,
) -> Result<RecordConsentInput, &'static str> {
    let purpose = first_string(input, &["purpose"]).ok_or("missing purpose")?;
    let policy_version = first_string(input, &["policy_version", "policyVersion"])
        .ok_or("missing policy_version")?;
    let metadata = match input.get("metadata") {
        None | Some(Value::Null) => json!({}),
        Some(value) if value.is_object() => value.clone(),
        Some(_) => return Err("invalid metadata"),
    };
    let user_agent = request
        .header("user-agent")
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(ToOwned::to_owned);
    Ok(RecordConsentInput {
        purpose: purpose.to_owned(),
        policy_version: policy_version.to_owned(),
        source: first_string(input, &["source"]).map(ToOwned::to_owned),
        ip_address: Some(request.ip().to_string()),
        user_agent,
        metadata,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn map(value: &Value) -> Map<String, Value> {
        value.as_object().cloned().expect("object")
    }

    #[test]
    fn scope_defaults_to_account_and_rejects_unknown_values() {
        assert_eq!(optional_scope(&map(&json!({}))), Ok(true));
        assert_eq!(optional_scope(&map(&json!({ "scope": "account" }))), Ok(true));
        assert_eq!(optional_scope(&map(&json!({ "scope": "global" }))), Ok(false));
        assert_eq!(optional_scope(&map(&json!({ "scope": "everything" }))), Err("invalid scope"));
        assert_eq!(
            required_deletion_scope(&map(&json!({ "scope": "global" }))),
            Ok(PrivacyDeletionScopeDto::Global)
        );
        assert_eq!(
            required_deletion_scope(&map(&json!({ "scope": "account" }))),
            Ok(PrivacyDeletionScopeDto::Account)
        );
    }

    #[test]
    fn deletion_mode_defaults_to_delete() {
        assert_eq!(
            required_deletion_mode(&map(&json!({}))),
            Ok(PrivacyDeletionModeDto::Delete)
        );
        assert_eq!(
            required_deletion_mode(&map(&json!({ "mode": "anonymize" }))),
            Ok(PrivacyDeletionModeDto::Anonymize)
        );
        assert!(required_deletion_mode(&map(&json!({ "mode": "drop" }))).is_err());
    }

    fn test_request(user_agent: Option<&str>) -> Request {
        let mut builder = http::Request::builder().uri("/settings/privacy/consents");
        if let Some(user_agent) = user_agent {
            builder = builder.header("user-agent", user_agent);
        }
        Request::from_http(
            builder
                .body(laravel::axum::body::Body::empty())
                .expect("test request"),
        )
    }

    #[test]
    fn consent_input_uses_request_metadata_and_ignores_body_spoofing() {
        let request = test_request(Some("KitTest/2.0"));
        let parsed = parse_consent_input(
            &map(&json!({
                "purpose": "marketing_email",
                "policyVersion": "2026-12-20",
                "source": "signup",
                "ipAddress": "203.0.113.7",
                "user_agent": "Spoofed/1.0",
                "metadata": { "channel": "web" }
            })),
            &request,
        )
        .expect("valid consent input");
        assert_eq!(parsed.purpose, "marketing_email");
        assert_eq!(parsed.policy_version, "2026-12-20");
        assert_eq!(parsed.source.as_deref(), Some("signup"));
        assert_eq!(parsed.ip_address.as_deref(), Some("0.0.0.0"));
        assert_eq!(parsed.user_agent.as_deref(), Some("KitTest/2.0"));
        assert_eq!(parsed.metadata["channel"], json!("web"));

        let no_agent = parse_consent_input(
            &map(&json!({ "purpose": "x", "policy_version": "v1" })),
            &test_request(None),
        )
        .expect("minimal consent input");
        assert_eq!(no_agent.user_agent, None);

        assert!(
            parse_consent_input(&map(&json!({ "purpose": "x" })), &test_request(None)).is_err()
        );
        assert!(parse_consent_input(
            &map(&json!({
                "purpose": "x",
                "policy_version": "v1",
                "metadata": "nope"
            })),
            &test_request(None)
        )
        .is_err());
    }

    #[test]
    fn error_mapping_never_leaks_internal_messages() {
        let cases = [
            (
                PrivacyServiceError::Database("SELECT secret_token FROM privacy".to_owned()),
                StatusCode::INTERNAL_SERVER_ERROR,
            ),
            (
                PrivacyServiceError::Config("PRIVACY_ALLOW_SELF_DELETION=maybe".to_owned()),
                StatusCode::INTERNAL_SERVER_ERROR,
            ),
            (
                PrivacyServiceError::InvalidInput("secret-input".to_owned()),
                StatusCode::BAD_REQUEST,
            ),
            (
                PrivacyServiceError::NotFound("secret-id".to_owned()),
                StatusCode::NOT_FOUND,
            ),
            (
                PrivacyServiceError::Forbidden("secret-reason".to_owned()),
                StatusCode::FORBIDDEN,
            ),
            (
                PrivacyServiceError::ExportExpired("secret-export".to_owned()),
                StatusCode::GONE,
            ),
        ];
        for (error, expected) in cases {
            let response = privacy_error_response(&error);
            assert_eq!(response.status(), expected, "{error:?}");
        }
    }
}
