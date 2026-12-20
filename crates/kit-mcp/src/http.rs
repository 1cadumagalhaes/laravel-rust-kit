//! Streamable HTTP transport: origin checks, body limits, auth extraction, and
//! route registration.

use kit_api::{ApiKeyAuthContext, AuthenticateApiKey};
use kit_core::tenancy::{ActorContext, TenantContext};
use laravel::axum::body::Body;
use laravel::container::Inject;
use laravel::http::{Json, Request, Response, StatusCode};
use laravel::routing::Router;

use crate::protocol::{
    FORBIDDEN, INVALID_REQUEST, JsonRpcId, JsonRpcRequest, JsonRpcResponse, PARSE_ERROR, UNAUTHORIZED,
};
use crate::registry::McpCallContext;
use crate::server::{McpDispatchResult, McpServer};

/// Realm advertised in the `WWW-Authenticate` challenge.
pub const AUTH_REALM: &str = "mcp";

/// Validate the `Origin` header of an MCP request.
///
/// A missing header is allowed: command-line and non-browser agent clients do
/// not send one. A *present* header must match one of `allowed_origins`
/// exactly after normalization (lowercase scheme and host, default port
/// removed). There is no loopback bypass — `localhost`, `127.0.0.1`, and
/// `[::1]` are matched like any other origin — and wildcard entries are never
/// honoured, so an empty allowlist rejects every browser-originated request.
///
/// # Errors
///
/// Returns a static reason string when the origin is blank, malformed,
/// contains userinfo, a path, a query, or a fragment is not `http`/`https`, or
/// fails to match the allowlist. The string is for server-side diagnostics; the
/// transport returns a generic JSON-RPC error to the client.
pub fn validate_origin(origin: Option<&str>, allowed_origins: &[String]) -> Result<(), &'static str> {
    let Some(origin) = origin else {
        return Ok(());
    };
    let normalized = normalize_origin(origin)?;

    let mut allowed = false;
    for entry in allowed_origins {
        if entry.contains('*') {
            continue;
        }
        if let Ok(entry) = normalize_origin(entry)
            && entry == normalized
        {
            allowed = true;
            break;
        }
    }

    if allowed {
        Ok(())
    } else {
        Err("origin is not allowed")
    }
}

/// Normalize an origin into `scheme://host[:port]`.
///
/// # Errors
///
/// Returns a static reason string for a blank origin, whitespace or control
/// characters, a wildcard, a non-`http`/`https` scheme, userinfo, a path,
/// query, fragment, an invalid port, or an empty host.
pub fn normalize_origin(origin: &str) -> Result<String, &'static str> {
    let trimmed = origin.trim();
    if trimmed.is_empty() {
        return Err("empty origin is not allowed");
    }
    if trimmed
        .chars()
        .any(|character| character.is_whitespace() || character.is_control())
    {
        return Err("origin contains whitespace or control characters");
    }
    if trimmed.contains('*') {
        return Err("wildcard origins are not allowed");
    }
    if trimmed.contains('@') {
        return Err("origin must not contain userinfo");
    }
    if trimmed.contains(['/', '?', '#'])
        && !trimmed
            .split_once("://")
            .is_some_and(|(_, rest)| !rest.contains(['/', '?', '#']))
    {
        return Err("origin must not contain a path, query, or fragment");
    }

    let Some((scheme, authority)) = trimmed.split_once("://") else {
        return Err("origin must start with http:// or https://");
    };
    let scheme = scheme.to_ascii_lowercase();
    if scheme != "http" && scheme != "https" {
        return Err("origin scheme must be http or https");
    }
    if authority.is_empty() {
        return Err("origin must include a host");
    }

    let (host, port) = if let Some(rest) = authority.strip_prefix('[') {
        let Some((host, after)) = rest.split_once(']') else {
            return Err("invalid IPv6 origin");
        };
        let port = match after {
            "" => None,
            other => match other.strip_prefix(':') {
                Some(port) => Some(port),
                None => return Err("invalid IPv6 origin"),
            },
        };
        (format!("[{host}]"), port)
    } else if let Some((host, port)) = authority.rsplit_once(':') {
        if host.contains(':') {
            return Err("invalid origin host");
        }
        (host.to_owned(), Some(port))
    } else {
        (authority.to_owned(), None)
    };

    if host.is_empty() || host == "[]" {
        return Err("origin must include a host");
    }

    let port = match port {
        None => None,
        Some(port) => {
            if port.is_empty() || !port.bytes().all(|byte| byte.is_ascii_digit()) {
                return Err("invalid origin port");
            }
            let port: u16 = port.parse().map_err(|_| "invalid origin port")?;
            if port == 0 {
                return Err("invalid origin port");
            }
            Some(port)
        }
    };

    let default_port = (scheme == "http" && port == Some(80)) || (scheme == "https" && port == Some(443));
    let host = host.to_ascii_lowercase();
    match port {
        Some(port) if !default_port => Ok(format!("{scheme}://{host}:{port}")),
        _ => Ok(format!("{scheme}://{host}")),
    }
}

/// Handle a `POST` to the MCP endpoint.
///
/// The checks run in this order: origin, bearer-authentication extensions,
/// body size, JSON-RPC framing, then dispatch.
pub async fn handle_mcp_post(server: &McpServer, mut request: Request) -> Response {
    let origin = request.header("origin").map(ToOwned::to_owned);
    let origin_check = validate_origin(origin.as_deref(), &server.config().allowed_origins);
    if let Err(reason) = origin_check {
        tracing::warn!(target: "kit_mcp", %reason, "mcp request rejected: origin");
        return jsonrpc_error(StatusCode::FORBIDDEN, FORBIDDEN, "origin not allowed");
    }

    let Some(ctx) = call_context(&request) else {
        return unauthorized();
    };

    if request.content().is_none()
        && let Err(error) = request.load_input().await
    {
        tracing::info!(target: "kit_mcp", %error, "mcp request body could not be read");
        return jsonrpc_error(StatusCode::BAD_REQUEST, PARSE_ERROR, "invalid JSON-RPC payload");
    }
    let Some(body) = request.content() else {
        return jsonrpc_error(StatusCode::BAD_REQUEST, PARSE_ERROR, "invalid JSON-RPC payload");
    };
    if body.len() > server.config().max_body_bytes {
        return jsonrpc_error(
            StatusCode::PAYLOAD_TOO_LARGE,
            INVALID_REQUEST,
            "request body is too large",
        );
    }

    let request: JsonRpcRequest = match serde_json::from_slice(body) {
        Ok(request) => request,
        Err(_) => {
            return jsonrpc_error(
                StatusCode::BAD_REQUEST,
                PARSE_ERROR,
                "invalid JSON-RPC payload",
            );
        }
    };

    let dispatch = server.handle_request(&ctx, request).await;
    into_response(dispatch)
}

/// Answer a non-`POST` method on the MCP endpoint.
pub fn handle_mcp_method_not_allowed() -> Response {
    let mut response = jsonrpc_error(
        StatusCode::METHOD_NOT_ALLOWED,
        INVALID_REQUEST,
        "method not allowed",
    );
    if let Ok(value) = "POST".parse() {
        response.headers_mut().insert("allow", value);
    }
    response
}

/// Register the MCP endpoint on `route`, protected by bearer authentication.
pub fn register_mcp_routes(route: &mut Router, auth: AuthenticateApiKey, endpoint_path: &str) {
    route.post(endpoint_path, mcp_post).middleware(auth);
    route.get(endpoint_path, || async { handle_mcp_method_not_allowed() });
    route.delete(endpoint_path, || async { handle_mcp_method_not_allowed() });
}

/// Register the MCP endpoint on the default `/mcp` path.
pub fn register_mcp_routes_default(route: &mut Router, auth: AuthenticateApiKey) {
    register_mcp_routes(route, auth, crate::config::DEFAULT_ENDPOINT_PATH);
}

async fn mcp_post(server: Inject<McpServer>, request: Request) -> Response {
    handle_mcp_post(&server, request).await
}

/// Build the call context from the extensions bearer authentication attached.
///
/// A context that is missing, unauthenticated, or bound to a different account
/// than the API key is refused: session state can never widen an MCP call.
fn call_context(request: &Request) -> Option<McpCallContext> {
    let api_key = request.extension::<ApiKeyAuthContext>()?.clone();
    let tenant = request.extension::<TenantContext>()?.clone();
    let actor = request.extension::<ActorContext>()?.clone();

    if actor.user_id.is_none() || tenant.account_id != api_key.account_id {
        return None;
    }

    Some(McpCallContext {
        actor,
        tenant,
        api_key,
    })
}

fn into_response(dispatch: McpDispatchResult) -> Response {
    match dispatch.body {
        Some(body) => Response::new(Json(body)).with_status(dispatch.status),
        None => empty_response(dispatch.status),
    }
}

fn empty_response(status: StatusCode) -> Response {
    Response::from_http(
        http::Response::builder()
            .status(status)
            .body(Body::empty())
            .unwrap_or_default(),
    )
}

fn jsonrpc_error(status: StatusCode, code: i32, message: &str) -> Response {
    let body = JsonRpcResponse::error(JsonRpcId::Null, code, message, None);
    Response::new(Json(body)).with_status(status)
}

fn unauthorized() -> Response {
    let mut response = jsonrpc_error(
        StatusCode::UNAUTHORIZED,
        UNAUTHORIZED,
        "invalid api key",
    );
    if let Ok(value) = format!("Bearer realm=\"{AUTH_REALM}\"").parse() {
        response.headers_mut().insert("www-authenticate", value);
    }
    response
}

/// Serialize a dispatch result without a transport, for tests and embedders.
#[must_use]
pub fn dispatch_body(dispatch: &McpDispatchResult) -> Option<serde_json::Value> {
    dispatch
        .body
        .as_ref()
        .and_then(|body| serde_json::to_value(body).ok())
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::sync::Arc;

    use kit_api::{ApiKeyAuthContext, ApiKeyEnvironment, ApiKeyId};
    use kit_core::tenancy::{AccountId, AccountKind, AccountRole, ActorContext, TenantContext, UserId};
    use serde_json::{Value, json};

    use super::*;
    use crate::config::McpConfig;
    use crate::registry::McpRegistry;
    use crate::registry::tests::{TEST_SCOPE, TestTool};

    const APP_ORIGIN: &str = "https://app.example.test";
    const PING: &str = r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#;

    fn allowed(entries: impl IntoIterator<Item = impl Into<String>>) -> Vec<String> {
        entries.into_iter().map(Into::into).collect()
    }

    #[test]
    fn missing_origin_is_allowed() {
        assert!(validate_origin(None, &[]).is_ok());
        assert!(validate_origin(None, &allowed([APP_ORIGIN])).is_ok());
    }

    #[test]
    fn blank_and_malformed_origins_are_rejected() {
        for origin in ["", "   ", "\t", "app.example.test", "ftp://app.example.test"] {
            assert!(
                validate_origin(Some(origin), &allowed([APP_ORIGIN])).is_err(),
                "expected rejection for {origin:?}"
            );
        }
        for origin in [
            "https://app.example.test/path",
            "https://app.example.test?x=1",
            "https://app.example.test#frag",
            "https://user:pass@app.example.test",
            "https://app.example.test:notaport",
            "https://app.example.test:0",
            "https://",
            "://app.example.test",
        ] {
            assert!(
                validate_origin(Some(origin), &allowed([APP_ORIGIN])).is_err(),
                "expected rejection for {origin:?}"
            );
        }
    }

    #[test]
    fn loopback_is_never_bypassed() {
        for origin in [
            "http://localhost:3000",
            "http://127.0.0.1:8080",
            "http://[::1]:3000",
        ] {
            assert!(
                validate_origin(Some(origin), &[]).is_err(),
                "empty allowlist must reject {origin:?}"
            );
            assert!(
                validate_origin(Some(origin), &allowed([APP_ORIGIN])).is_err(),
                "non-matching allowlist must reject {origin:?}"
            );
        }
        // Loopback is matched only when an operator lists it explicitly.
        assert!(
            validate_origin(Some("http://localhost:3000"), &allowed(["http://localhost:3000"]))
                .is_ok()
        );
    }

    #[test]
    fn wildcards_are_ignored() {
        assert!(
            validate_origin(Some("https://evil.example.test"), &allowed(["*"])).is_err()
        );
        assert!(
            validate_origin(
                Some("https://evil.example.test"),
                &allowed(["https://*.example.test"])
            )
            .is_err()
        );
    }

    #[test]
    fn exact_normalized_match_is_required() {
        let origins = allowed([APP_ORIGIN, "http://localhost:3000"]);
        assert!(validate_origin(Some(APP_ORIGIN), &origins).is_ok());
        assert!(validate_origin(Some("HTTPS://APP.EXAMPLE.TEST"), &origins).is_ok());
        assert!(validate_origin(Some("http://localhost:3000"), &origins).is_ok());
        // Scheme, host, and port are part of the origin.
        assert!(validate_origin(Some("http://app.example.test"), &origins).is_err());
        assert!(validate_origin(Some("https://app.example.test:8443"), &origins).is_err());
    }

    #[test]
    fn default_ports_are_normalized_away() {
        assert_eq!(
            normalize_origin("https://app.example.test:443").expect("valid"),
            APP_ORIGIN
        );
        assert_eq!(
            normalize_origin("http://app.example.test:80").expect("valid"),
            "http://app.example.test"
        );
        assert_eq!(
            normalize_origin("https://app.example.test:8443").expect("valid"),
            "https://app.example.test:8443"
        );
        assert!(
            validate_origin(
                Some("https://app.example.test:443"),
                &allowed([APP_ORIGIN])
            )
            .is_ok()
        );
        assert!(
            validate_origin(
                Some(APP_ORIGIN),
                &allowed(["https://APP.example.test:443"])
            )
            .is_ok()
        );
        assert_eq!(
            normalize_origin("http://[::1]:3000").expect("valid"),
            "http://[::1]:3000"
        );
        assert_eq!(
            normalize_origin("http://[::1]:80").expect("valid"),
            "http://[::1]"
        );
    }

    fn insert_api_key(request: &mut Request, account_id: AccountId, user_id: UserId) {
        request.extensions_mut().insert(ApiKeyAuthContext {
            api_key_id: ApiKeyId::new(),
            account_id,
            created_by_user_id: user_id,
            key_prefix: "kit_live_ab".to_owned(),
            environment: ApiKeyEnvironment::Live,
            scopes: BTreeSet::from([TEST_SCOPE.to_owned()]),
            effective_permissions: BTreeSet::from([TEST_SCOPE.to_owned()]),
            rate_limit_per_minute: None,
        });
    }

    fn insert_tenant(request: &mut Request, account_id: AccountId, user_id: UserId) {
        request.extensions_mut().insert(TenantContext {
            account_id,
            user_id,
            role: AccountRole::Owner,
        });
        request.extensions_mut().insert(
            ActorContext::authenticated(user_id, "Ada", "ada@example.test")
                .with_active_account(account_id, AccountKind::Organization, AccountRole::Owner)
                .with_permissions([TEST_SCOPE]),
        );
    }

    fn base_request(headers: &[(&str, &str)], body: &str) -> Request {
        let mut builder = http::Request::builder().method("POST").uri("/mcp");
        for (name, value) in headers {
            builder = builder.header(*name, *value);
        }
        Request::from_http(
            builder
                .body(Body::from(body.to_owned()))
                .expect("valid http request"),
        )
    }

    fn authenticated_request(headers: &[(&str, &str)], body: &str) -> Request {
        let mut request = base_request(headers, body);
        let account_id = AccountId::new();
        let user_id = UserId::new();
        insert_tenant(&mut request, account_id, user_id);
        insert_api_key(&mut request, account_id, user_id);
        request
    }

    fn anonymous_request(headers: &[(&str, &str)], body: &str) -> Request {
        let mut request = base_request(headers, body);
        let account_id = AccountId::new();
        let user_id = UserId::new();
        insert_tenant(&mut request, account_id, user_id);
        request
    }

    fn mismatched_tenant_request(headers: &[(&str, &str)], body: &str) -> Request {
        let mut request = base_request(headers, body);
        let user_id = UserId::new();
        insert_tenant(&mut request, AccountId::new(), user_id);
        insert_api_key(&mut request, AccountId::new(), user_id);
        request
    }

    fn server() -> McpServer {
        let mut registry = McpRegistry::new();
        registry
            .register_tool(Arc::new(TestTool::new("search")))
            .expect("registers tool");
        McpServer::new(
            McpConfig::default().with_allowed_origins([APP_ORIGIN]),
            registry,
        )
    }

    async fn response_parts(response: Response) -> (StatusCode, http::HeaderMap, Option<Value>) {
        let (parts, body) = response.into_http().into_parts();
        let bytes = laravel::axum::body::to_bytes(body, 1_048_576)
            .await
            .unwrap_or_default();
        let json = if bytes.is_empty() {
            None
        } else {
            serde_json::from_slice(&bytes).ok()
        };
        (parts.status, parts.headers, json)
    }

    #[tokio::test]
    async fn missing_authentication_is_unauthorized() {
        let request = anonymous_request(&[("origin", APP_ORIGIN)], PING);
        let (status, headers, body) = response_parts(handle_mcp_post(&server(), request).await).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        let challenge = headers
            .get("www-authenticate")
            .and_then(|value| value.to_str().ok())
            .unwrap_or_default()
            .to_owned();
        assert!(challenge.contains("Bearer realm=\"mcp\""), "{challenge}");
        assert_eq!(body.expect("body")["error"]["code"], UNAUTHORIZED);
    }

    #[tokio::test]
    async fn a_tenant_from_another_account_is_unauthorized() {
        let request = mismatched_tenant_request(&[("origin", APP_ORIGIN)], PING);
        let (status, _, _) = response_parts(handle_mcp_post(&server(), request).await).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn a_disallowed_origin_is_forbidden() {
        let request = authenticated_request(&[("origin", "http://localhost:3000")], PING);
        let (status, _, body) = response_parts(handle_mcp_post(&server(), request).await).await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        let body = body.expect("body");
        assert_eq!(body["error"]["code"], FORBIDDEN);
        assert_eq!(body["error"]["message"], "origin not allowed");
    }

    #[tokio::test]
    async fn an_oversized_body_is_rejected() {
        let mut registry = McpRegistry::new();
        registry
            .register_tool(Arc::new(TestTool::new("search")))
            .expect("registers");
        let server = McpServer::new(
            McpConfig::default()
                .with_allowed_origins([APP_ORIGIN])
                .with_max_body_bytes(16),
            registry,
        );
        let request = authenticated_request(&[], PING);
        let (status, _, body) = response_parts(handle_mcp_post(&server, request).await).await;
        assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);
        assert_eq!(body.expect("body")["error"]["code"], INVALID_REQUEST);
    }

    #[tokio::test]
    async fn a_parse_error_is_bad_request() {
        let request = authenticated_request(&[], "{not json");
        let (status, _, body) = response_parts(handle_mcp_post(&server(), request).await).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(body.expect("body")["error"]["code"], PARSE_ERROR);
    }

    #[tokio::test]
    async fn a_request_is_dispatched() {
        let request = authenticated_request(&[("origin", APP_ORIGIN)], PING);
        let (status, _, body) = response_parts(handle_mcp_post(&server(), request).await).await;
        assert_eq!(status, StatusCode::OK);
        let body = body.expect("body");
        assert_eq!(body["id"], 1);
        assert_eq!(body["result"], json!({}));
    }

    #[tokio::test]
    async fn a_notification_is_accepted_with_an_empty_body() {
        let request = authenticated_request(
            &[],
            r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
        );
        let (status, _, body) = response_parts(handle_mcp_post(&server(), request).await).await;
        assert_eq!(status, StatusCode::ACCEPTED);
        assert!(body.is_none());
    }

    #[tokio::test]
    async fn non_post_methods_are_method_not_allowed() {
        let (status, headers, body) = response_parts(handle_mcp_method_not_allowed()).await;
        assert_eq!(status, StatusCode::METHOD_NOT_ALLOWED);
        assert_eq!(
            headers.get("allow").and_then(|value| value.to_str().ok()),
            Some("POST")
        );
        assert_eq!(body.expect("body")["error"]["code"], INVALID_REQUEST);
    }

    #[test]
    fn call_context_requires_every_authenticated_extension() {
        let mut request = authenticated_request(&[], PING);
        assert!(call_context(&request).is_some());

        request.extensions_mut().remove::<ApiKeyAuthContext>();
        assert!(call_context(&request).is_none());

        let mut request = authenticated_request(&[], PING);
        request.extensions_mut().remove::<TenantContext>();
        assert!(call_context(&request).is_none());

        let mut request = authenticated_request(&[], PING);
        request.extensions_mut().remove::<ActorContext>();
        assert!(call_context(&request).is_none());
    }

    #[test]
    fn dispatch_body_serializes_the_json_rpc_envelope() {
        let dispatch = McpDispatchResult {
            status: StatusCode::OK,
            body: Some(JsonRpcResponse::error(
                JsonRpcId::Number(1),
                FORBIDDEN,
                "forbidden",
                None,
            )),
        };
        let body = dispatch_body(&dispatch).expect("body");
        assert_eq!(body["jsonrpc"], "2.0");
        assert_eq!(body["error"]["code"], FORBIDDEN);
        assert!(dispatch_body(&McpDispatchResult::accepted()).is_none());
    }
}
