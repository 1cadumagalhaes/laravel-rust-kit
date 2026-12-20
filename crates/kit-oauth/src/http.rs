//! Authenticated HTTP routes for the connections settings page and OAuth
//! callbacks.
//!
//! # Container prerequisite
//!
//! [`OAuthServiceProvider`](crate::OAuthServiceProvider) does not bind
//! [`OAuthConnectionService`] because it needs an
//! [`OAuthTokenKeyring`](crate::OAuthTokenKeyring) loaded from environment
//! secrets and the host's adapters. Host applications bind the service before
//! serving the routes registered here.
//!
//! # Middleware placement
//!
//! Mount these routes behind authentication, CSRF, and tenant-resolution
//! middleware that inserts [`ActorContext`] and [`TenantContext`]. Every
//! handler enforces [`ActorContext`] (401), [`TenantContext`] (403), and the
//! exact permission (403). No response ever contains a token, ciphertext, or
//! PKCE verifier.

use kit_core::inertia::render_page;
use kit_core::tenancy::{AccountId, ActorContext, TenantContext, UserId};
use laravel::container::Inject;
use laravel::http::{IntoResponse, Json, Request, Response, StatusCode};
use laravel::routing::{Params, Router};
use serde_json::{Map, Value, json};
use uuid::Uuid;

use crate::crypto::SecretString;
use crate::error::{OAuthError, OAuthProviderError};
use crate::provider::{PERMISSION_MANAGE, PERMISSION_READ};
use crate::service::OAuthConnectionService;

/// Register the authenticated connections and OAuth action routes.
pub fn register_web_routes(route: &mut Router) {
    route.get("/settings/connections", show_settings);
    route.get("/oauth/connections", list_connections);
    route.post("/oauth/connections/{provider}/authorize", authorize);
    route.get("/oauth/connections/{provider}/callback", callback);
    route.post("/oauth/connections/{id}/refresh", refresh);
    route.post("/oauth/connections/{id}/revoke", revoke);
    route.delete("/oauth/connections/{id}", revoke);
}

async fn show_settings(service: Inject<OAuthConnectionService>, request: Request) -> Response {
    let (account_id, _user_id, actor) = match require_context(&request, PERMISSION_READ) {
        Ok(context) => context,
        Err(response) => return response,
    };
    let can_manage = actor.has_permission(PERMISSION_MANAGE);
    match service.settings_page_props(account_id, can_manage).await {
        Ok(props) => render_page(props).into_response(),
        Err(error) => oauth_error_response(&error),
    }
}

async fn list_connections(service: Inject<OAuthConnectionService>, request: Request) -> Response {
    let (account_id, _user_id, actor) = match require_context(&request, PERMISSION_READ) {
        Ok(context) => context,
        Err(response) => return response,
    };
    let can_manage = actor.has_permission(PERMISSION_MANAGE);
    match service.settings_page_props(account_id, can_manage).await {
        Ok(props) => Json(json!({
            "providers": props.providers,
            "connections": props.connections,
        }))
        .into_response(),
        Err(error) => oauth_error_response(&error),
    }
}

async fn authorize(
    service: Inject<OAuthConnectionService>,
    params: Params<String>,
    request: Request,
) -> Response {
    let (account_id, user_id, _actor) = match require_context(&request, PERMISSION_MANAGE) {
        Ok(context) => context,
        Err(response) => return response,
    };
    let input = match parse_body_map(&request) {
        Ok(input) => input,
        Err(response) => return response,
    };
    let Some(redirect_uri) = optional_non_empty(&input, &["redirectUri", "redirect_uri"]) else {
        return error_json(StatusCode::UNPROCESSABLE_ENTITY, "redirect_uri is required");
    };
    let return_to = optional_non_empty(&input, &["returnTo", "return_to"]);
    let scopes = optional_string_list(&input, &["scopes"]);
    let provider = params.0.trim().to_owned();

    match service
        .start_authorization(
            account_id,
            user_id,
            &provider,
            &redirect_uri,
            return_to.as_deref(),
            scopes.as_deref(),
        )
        .await
    {
        Ok(start) => Json(json!({
            "authorizationUrl": start.authorization_url,
            "expiresAt": start.expires_at.to_string(),
        }))
        .into_response(),
        Err(error) => oauth_error_response(&error),
    }
}

async fn callback(
    service: Inject<OAuthConnectionService>,
    params: Params<String>,
    request: Request,
) -> Response {
    let (account_id, user_id, _actor) = match require_context(&request, PERMISSION_MANAGE) {
        Ok(context) => context,
        Err(response) => return response,
    };
    if query_param(&request, "error").is_some() {
        return error_json(StatusCode::BAD_REQUEST, "oauth authorization was denied");
    }
    let (Some(state), Some(code)) = (
        query_param(&request, "state"),
        query_param(&request, "code"),
    ) else {
        return error_json(StatusCode::BAD_REQUEST, "missing oauth state or code");
    };
    let provider = params.0.trim().to_owned();
    let code = SecretString::new(code);

    match service
        .complete_callback_outcome(account_id, user_id, &provider, &state, &code)
        .await
    {
        Ok(outcome) => {
            if is_inertia_request(&request) {
                // Honor the validated `return_to` persisted with the state, so
                // the browser lands where the flow started, defaulting to the
                // connections page.
                let location = outcome
                    .return_to
                    .as_deref()
                    .unwrap_or(service.config().route_prefix.as_str());
                inertia_redirect(location)
            } else {
                Json(json!({ "connection": outcome.connection })).into_response()
            }
        }
        Err(error) => oauth_error_response(&error),
    }
}

async fn refresh(
    service: Inject<OAuthConnectionService>,
    params: Params<String>,
    request: Request,
) -> Response {
    let (account_id, _user_id, _actor) = match require_context(&request, PERMISSION_MANAGE) {
        Ok(context) => context,
        Err(response) => return response,
    };
    let Some(connection_id) = parse_connection_id(&params) else {
        return error_json(StatusCode::UNPROCESSABLE_ENTITY, "invalid connection id");
    };

    match service.refresh_connection(account_id, connection_id).await {
        Ok(connection) => {
            if is_inertia_request(&request) {
                inertia_redirect(&service.config().route_prefix)
            } else {
                Json(json!({ "connection": connection })).into_response()
            }
        }
        Err(error) => oauth_error_response(&error),
    }
}

async fn revoke(
    service: Inject<OAuthConnectionService>,
    params: Params<String>,
    request: Request,
) -> Response {
    let (account_id, _user_id, _actor) = match require_context(&request, PERMISSION_MANAGE) {
        Ok(context) => context,
        Err(response) => return response,
    };
    let Some(connection_id) = parse_connection_id(&params) else {
        return error_json(StatusCode::UNPROCESSABLE_ENTITY, "invalid connection id");
    };

    match service.revoke_connection(account_id, connection_id).await {
        Ok(outcome) => {
            if is_inertia_request(&request) {
                inertia_redirect(&service.config().route_prefix)
            } else {
                Json(json!({
                    "connection": outcome.connection,
                    "remoteRevoked": outcome.remote_revoked,
                }))
                .into_response()
            }
        }
        Err(error) => oauth_error_response(&error),
    }
}

fn require_context(
    request: &Request,
    permission: &str,
) -> Result<(AccountId, UserId, ActorContext), Response> {
    let Some(actor) = request.extension::<ActorContext>().cloned() else {
        return Err(error_json(
            StatusCode::UNAUTHORIZED,
            "authentication required",
        ));
    };
    let Some(user_id) = actor.user_id else {
        return Err(error_json(
            StatusCode::UNAUTHORIZED,
            "authentication required",
        ));
    };
    let Some(tenant) = request.extension::<TenantContext>() else {
        return Err(error_json(StatusCode::FORBIDDEN, "tenant context required"));
    };
    if tenant.user_id != user_id {
        return Err(error_json(StatusCode::FORBIDDEN, "tenant context mismatch"));
    }
    // The tenant must be the account the actor actually selected, otherwise a
    // crafted tenant header could act on another account within the same user.
    if actor.active_account_id != Some(tenant.account_id) {
        return Err(error_json(StatusCode::FORBIDDEN, "tenant context mismatch"));
    }
    if !actor.has_permission(permission) {
        return Err(error_json(StatusCode::FORBIDDEN, "forbidden"));
    }
    Ok((tenant.account_id, user_id, actor))
}

fn oauth_error_response(error: &OAuthError) -> Response {
    let (status, message) = map_oauth_error(error);
    error_json(status, message)
}

fn map_oauth_error(error: &OAuthError) -> (StatusCode, &'static str) {
    match error {
        OAuthError::ProviderNotRegistered { .. } => (
            StatusCode::SERVICE_UNAVAILABLE,
            "oauth provider is not configured",
        ),
        OAuthError::Provider(OAuthProviderError::AuthorizationDenied) => {
            (StatusCode::BAD_REQUEST, "oauth authorization was denied")
        }
        OAuthError::Provider(_) => (StatusCode::BAD_GATEWAY, "oauth provider request failed"),
        OAuthError::InvalidRequest(_) => {
            (StatusCode::UNPROCESSABLE_ENTITY, "invalid oauth request")
        }
        OAuthError::InvalidRedirectUri => (
            StatusCode::UNPROCESSABLE_ENTITY,
            "invalid oauth redirect uri",
        ),
        OAuthError::InvalidReturnTo => (
            StatusCode::UNPROCESSABLE_ENTITY,
            "invalid oauth return path",
        ),
        OAuthError::NotFound(_, _) => (StatusCode::NOT_FOUND, "oauth connection not found"),
        OAuthError::InvalidState => (StatusCode::BAD_REQUEST, "invalid oauth state"),
        OAuthError::StateReplayed => (StatusCode::CONFLICT, "oauth state was already used"),
        OAuthError::StateExpired => (StatusCode::BAD_REQUEST, "oauth state has expired"),
        OAuthError::StateMismatch => (StatusCode::BAD_REQUEST, "oauth state does not match"),
        OAuthError::Revoked => (StatusCode::CONFLICT, "oauth connection is revoked"),
        OAuthError::Crypto(_) | OAuthError::Database(_) => {
            (StatusCode::INTERNAL_SERVER_ERROR, "internal oauth error")
        }
    }
}

fn is_inertia_request(request: &Request) -> bool {
    request.header("x-inertia").is_some()
}

fn inertia_redirect(location: &str) -> Response {
    laravel::http::Redirect::to(location)
        .status(StatusCode::SEE_OTHER)
        .into_response()
}

fn error_json(status: StatusCode, message: &'static str) -> Response {
    (status, Json(json!({ "error": message }))).into_response()
}

fn parse_connection_id(params: &Params<String>) -> Option<Uuid> {
    Uuid::parse_str(params.0.trim()).ok()
}

fn query_param(request: &Request, name: &str) -> Option<String> {
    let query = request.uri().query()?;
    url::form_urlencoded::parse(query.as_bytes())
        .find(|(key, _)| key == name)
        .map(|(_, value)| value.into_owned())
        .filter(|value| !value.is_empty())
}

fn parse_body_map(request: &Request) -> Result<Map<String, Value>, Response> {
    request
        .parse::<Map<String, Value>>()
        .map_err(|_| error_json(StatusCode::BAD_REQUEST, "invalid request body"))
}

fn optional_non_empty(input: &Map<String, Value>, keys: &[&str]) -> Option<String> {
    keys.iter()
        .find_map(|key| input.get(*key))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
}

fn optional_string_list(input: &Map<String, Value>, keys: &[&str]) -> Option<Vec<String>> {
    let value = keys.iter().find_map(|key| input.get(*key))?;
    let items = value.as_array()?;
    let scopes: Vec<String> = items
        .iter()
        .filter_map(Value::as_str)
        .map(str::trim)
        .filter(|scope| !scope.is_empty())
        .map(str::to_owned)
        .collect();
    if scopes.is_empty() {
        None
    } else {
        Some(scopes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_mapping_is_static_and_never_echoes_provider_text() {
        let cases = [
            (
                OAuthError::ProviderNotRegistered {
                    provider: "github".to_owned(),
                },
                StatusCode::SERVICE_UNAVAILABLE,
            ),
            (
                OAuthError::Provider(OAuthProviderError::AuthorizationDenied),
                StatusCode::BAD_REQUEST,
            ),
            (
                OAuthError::Provider(OAuthProviderError::Transport(
                    "secret-token-fragment".to_owned(),
                )),
                StatusCode::BAD_GATEWAY,
            ),
            (
                OAuthError::Provider(OAuthProviderError::InvalidGrant),
                StatusCode::BAD_GATEWAY,
            ),
            (
                OAuthError::InvalidRedirectUri,
                StatusCode::UNPROCESSABLE_ENTITY,
            ),
            (
                OAuthError::InvalidReturnTo,
                StatusCode::UNPROCESSABLE_ENTITY,
            ),
            (OAuthError::InvalidState, StatusCode::BAD_REQUEST),
            (OAuthError::StateReplayed, StatusCode::CONFLICT),
            (OAuthError::StateExpired, StatusCode::BAD_REQUEST),
            (OAuthError::StateMismatch, StatusCode::BAD_REQUEST),
            (OAuthError::Revoked, StatusCode::CONFLICT),
            (
                OAuthError::Database("SELECT access_token_encrypted".to_owned()),
                StatusCode::INTERNAL_SERVER_ERROR,
            ),
            (
                OAuthError::Crypto("key bytes and verifier".to_owned()),
                StatusCode::INTERNAL_SERVER_ERROR,
            ),
            (
                OAuthError::NotFound("oauth connection", "abc".to_owned()),
                StatusCode::NOT_FOUND,
            ),
        ];
        for (error, expected) in cases {
            let (status, message) = map_oauth_error(&error);
            assert_eq!(status, expected, "{error:?}");
            for leaked in [
                "secret-token-fragment",
                "SELECT access_token_encrypted",
                "key bytes and verifier",
            ] {
                assert!(!message.contains(leaked), "leaked `{leaked}` in {message}");
            }
        }
    }

    #[test]
    fn body_and_list_parsing_accept_camel_and_snake_case() {
        let map: Map<String, Value> = serde_json::from_value(json!({
            "redirectUri": " https://app.example.test/cb ",
            "returnTo": "/settings/connections",
            "scopes": [" read ", "", 7, "write"],
        }))
        .expect("json map");
        assert_eq!(
            optional_non_empty(&map, &["redirectUri", "redirect_uri"]).as_deref(),
            Some("https://app.example.test/cb")
        );
        assert_eq!(
            optional_non_empty(&map, &["returnTo", "return_to"]).as_deref(),
            Some("/settings/connections")
        );
        assert_eq!(
            optional_string_list(&map, &["scopes"]),
            Some(vec!["read".to_owned(), "write".to_owned()])
        );
        let empty: Map<String, Value> =
            serde_json::from_value(json!({ "scopes": [] })).expect("json map");
        assert_eq!(optional_string_list(&empty, &["scopes"]), None);
        assert_eq!(optional_non_empty(&empty, &["redirect_uri"]), None);
    }

    #[test]
    fn routes_register_without_panicking() {
        let mut router = Router::default();
        register_web_routes(&mut router);
    }
}
