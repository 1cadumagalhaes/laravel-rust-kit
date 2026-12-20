//! JSON-RPC dispatch for the MCP Streamable HTTP endpoint.

use std::fmt;
use std::sync::Arc;
use std::time::Instant;

use kit_core::controls::{ActorPermissionAuthorizer, Authorizer, ControlError, EntitlementChecker};use kit_core::extensions::{AuditEvent, AuditRegistry};
use laravel::http::StatusCode;
use serde_json::{Map, Value, json};

use crate::config::McpConfig;
use crate::protocol::{
    DEFAULT_PROTOCOL_VERSION, FORBIDDEN, INTERNAL_ERROR, INVALID_PARAMS, INVALID_REQUEST,
    JsonRpcId, JsonRpcRequest, JsonRpcResponse, METHOD_NOT_FOUND, SUPPORTED_PROTOCOL_VERSIONS,
    UNAUTHORIZED,
};
use crate::registry::{McpCallContext, McpRegistry};
use crate::schema::validate_arguments;
use crate::McpError;

/// The HTTP shape of one dispatched JSON-RPC message.
#[derive(Debug, Clone, PartialEq)]
pub struct McpDispatchResult {
    /// HTTP status the transport should return.
    pub status: StatusCode,
    /// JSON-RPC response body, absent for notifications.
    pub body: Option<JsonRpcResponse>,
}

impl McpDispatchResult {
    /// An accepted notification: no body, no further work.
    #[must_use]
    pub fn accepted() -> Self {
        Self {
            status: StatusCode::ACCEPTED,
            body: None,
        }
    }

    fn success(id: JsonRpcId, result: Value) -> Self {
        Self {
            status: StatusCode::OK,
            body: Some(JsonRpcResponse::success(id, result)),
        }
    }

    fn error(status: StatusCode, id: JsonRpcId, code: i32, message: impl Into<String>) -> Self {
        Self {
            status,
            body: Some(JsonRpcResponse::error(id, code, message, None)),
        }
    }
}

/// Why an access check refused a call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct AccessDenial {
    /// Machine-readable audit reason.
    reason: &'static str,
    /// Whether the failure was a backend error rather than a decision.
    internal: bool,
}

impl AccessDenial {
    const fn denied(reason: &'static str) -> Self {
        Self {
            reason,
            internal: false,
        }
    }

    const fn failed(reason: &'static str) -> Self {
        Self {
            reason,
            internal: true,
        }
    }
}

/// The MCP JSON-RPC dispatcher.
///
/// The server owns the registry and the control-plane backends. It performs no
/// I/O of its own beyond those backends: the transport lives in
/// [`crate::http`].
#[derive(Clone)]
pub struct McpServer {
    config: McpConfig,
    registry: McpRegistry,
    authorizer: Arc<dyn Authorizer>,
    entitlements: Option<Arc<dyn EntitlementChecker>>,
    audit: Option<AuditRegistry>,
}

impl fmt::Debug for McpServer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("McpServer")
            .field("config", &self.config)
            .field("registry", &self.registry)
            .field("authorizer", &"dyn Authorizer")
            .field("has_entitlements", &self.entitlements.is_some())
            .field(
                "audit_hooks",
                &self.audit.as_ref().map(|audit| audit.hooks().len()),
            )
            .finish()
    }
}

impl McpServer {
    /// Build a server with the default permission authorizer and no
    /// entitlement checker or audit sink.
    #[must_use]
    pub fn new(config: McpConfig, registry: McpRegistry) -> Self {
        Self {
            config,
            registry,
            authorizer: Arc::new(ActorPermissionAuthorizer),
            entitlements: None,
            audit: None,
        }
    }

    /// Replace the permission authorizer.
    #[must_use]
    pub fn with_authorizer(mut self, authorizer: Arc<dyn Authorizer>) -> Self {
        self.authorizer = authorizer;
        self
    }

    /// Set the entitlement checker consulted for entitlement-gated entries.
    #[must_use]
    pub fn with_entitlements(mut self, entitlements: Arc<dyn EntitlementChecker>) -> Self {
        self.entitlements = Some(entitlements);
        self
    }

    /// Attach the audit registry that receives MCP audit events.
    #[must_use]
    pub fn with_audit_registry(mut self, audit: AuditRegistry) -> Self {
        self.audit = Some(audit);
        self
    }

    /// The server configuration.
    #[must_use]
    pub fn config(&self) -> &McpConfig {
        &self.config
    }

    /// The registered tools and resources.
    #[must_use]
    pub fn registry(&self) -> &McpRegistry {
        &self.registry
    }

    /// Dispatch one JSON-RPC message.
    ///
    /// Notifications are acknowledged with `202 Accepted` and no body. Every
    /// response is a JSON-RPC response whose HTTP status matches the failure
    /// class: `200` for a served call, `400` for a malformed envelope or
    /// params, `403` for a scope, permission, or entitlement denial, and `500`
    /// for a backend failure.
    pub async fn handle_request(
        &self,
        ctx: &McpCallContext,
        req: JsonRpcRequest,
    ) -> McpDispatchResult {
        let JsonRpcRequest {
            jsonrpc,
            id,
            method,
            params,
        } = req;

        if jsonrpc != "2.0" || method.trim().is_empty() {
            return McpDispatchResult::error(
                StatusCode::BAD_REQUEST,
                id.unwrap_or(JsonRpcId::Null),
                INVALID_REQUEST,
                "invalid JSON-RPC request",
            );
        }

        let Some(id) = id else {
            // A notification never produces a response, whatever its method.
            return McpDispatchResult::accepted();
        };

        match method.as_str() {
            "initialize" => self.initialize(id, params.as_ref()),
            "ping" => McpDispatchResult::success(id, json!({})),
            "tools/list" => match self.server_gate(ctx).await {
                Some(denial) => self.denial_result(id, denial),
                None => self.tools_list(ctx, id).await,
            },
            "tools/call" => match self.server_gate(ctx).await {
                Some(denial) => self.denial_result(id, denial),
                None => self.tools_call(ctx, id, params).await,
            },
            "resources/list" => match self.server_gate(ctx).await {
                Some(denial) => self.denial_result(id, denial),
                None => self.resources_list(ctx, id).await,
            },
            "resources/read" => match self.server_gate(ctx).await {
                Some(denial) => self.denial_result(id, denial),
                None => self.resources_read(ctx, id, params).await,
            },
            _ => McpDispatchResult::error(
                StatusCode::OK,
                id,
                METHOD_NOT_FOUND,
                "method not found",
            ),
        }
    }

    fn initialize(&self, id: JsonRpcId, params: Option<&Value>) -> McpDispatchResult {
        let requested = params
            .and_then(|params| params.get("protocolVersion"))
            .and_then(Value::as_str);
        let negotiated = match requested {
            Some(version) if SUPPORTED_PROTOCOL_VERSIONS.contains(&version) => version,
            _ => DEFAULT_PROTOCOL_VERSION,
        };
        McpDispatchResult::success(
            id,
            json!({
                "protocolVersion": negotiated,
                "capabilities": { "tools": {}, "resources": {} },
                "serverInfo": {
                    "name": self.config.server_name,
                    "version": self.config.server_version,
                },
            }),
        )
    }

    /// Apply the server-wide permission and entitlement requirement.
    async fn server_gate(&self, ctx: &McpCallContext) -> Option<AccessDenial> {
        let scopes: Vec<&str> = self
            .config
            .required_permission
            .iter()
            .map(String::as_str)
            .collect();
        self.evaluate_access(ctx, &scopes, self.config.required_entitlement.as_deref())
            .await
    }

    /// Whether every scope passes and the optional entitlement is held.
    ///
    /// A missing entitlement checker while an entitlement is required fails
    /// closed.
    async fn evaluate_access(
        &self,
        ctx: &McpCallContext,
        scopes: &[&str],
        entitlement: Option<&str>,
    ) -> Option<AccessDenial> {
        for scope in scopes {
            match self.authorizer.authorize(&ctx.actor, scope).await {
                Ok(()) => {}
                Err(ControlError::Forbidden(_)) => {
                    return Some(AccessDenial::denied("missing_scope"));
                }
                Err(ControlError::Backend(_)) => {
                    return Some(AccessDenial::failed("authorization_error"));
                }
            }
        }

        let feature_key = entitlement?;
        let Some(checker) = &self.entitlements else {
            return Some(AccessDenial::denied("missing_entitlement"));
        };
        match checker
            .has_entitlement(ctx.tenant.account_id, feature_key)
            .await
        {
            Ok(true) => None,
            Ok(false) => Some(AccessDenial::denied("missing_entitlement")),
            Err(_) => Some(AccessDenial::failed("entitlement_error")),
        }
    }

    fn denial_result(&self, id: JsonRpcId, denial: AccessDenial) -> McpDispatchResult {
        if denial.internal {
            return McpDispatchResult::error(
                StatusCode::INTERNAL_SERVER_ERROR,
                id,
                INTERNAL_ERROR,
                "internal error",
            );
        }
        McpDispatchResult::error(StatusCode::FORBIDDEN, id, FORBIDDEN, "forbidden")
    }

    async fn tools_list(&self, ctx: &McpCallContext, id: JsonRpcId) -> McpDispatchResult {
        let mut advertised = Vec::new();
        for tool in self.registry.tools() {
            let descriptor = tool.descriptor();
            let scopes: Vec<&str> = descriptor
                .required_scopes
                .iter()
                .map(String::as_str)
                .collect();
            if let Some(denial) = self
                .evaluate_access(ctx, &scopes, descriptor.required_entitlement.as_deref())
                .await
            {
                if denial.internal {
                    return self.denial_result(id, denial);
                }
                continue;
            }
            advertised.push(json!({
                "name": descriptor.name,
                "description": descriptor.description,
                "inputSchema": descriptor.input_schema,
            }));
        }
        McpDispatchResult::success(id, json!({ "tools": advertised }))
    }

    async fn resources_list(&self, ctx: &McpCallContext, id: JsonRpcId) -> McpDispatchResult {
        let mut advertised = Vec::new();
        for resource in self.registry.resources() {
            let descriptor = resource.descriptor();
            let scopes: Vec<&str> = descriptor
                .required_scopes
                .iter()
                .map(String::as_str)
                .collect();
            if let Some(denial) = self
                .evaluate_access(ctx, &scopes, descriptor.required_entitlement.as_deref())
                .await
            {
                if denial.internal {
                    return self.denial_result(id, denial);
                }
                continue;
            }
            advertised.push(json!({
                "uri": descriptor.uri,
                "name": descriptor.name,
                "description": descriptor.description,
                "mimeType": descriptor.mime_type,
            }));
        }
        McpDispatchResult::success(id, json!({ "resources": advertised }))
    }

    async fn tools_call(
        &self,
        ctx: &McpCallContext,
        id: JsonRpcId,
        params: Option<Value>,
    ) -> McpDispatchResult {
        let Some(params) = params.as_ref().and_then(Value::as_object) else {
            return McpDispatchResult::error(
                StatusCode::BAD_REQUEST,
                id,
                INVALID_PARAMS,
                "params must be an object",
            );
        };
        let Some(name) = params.get("name").and_then(Value::as_str).map(str::trim) else {
            return McpDispatchResult::error(
                StatusCode::BAD_REQUEST,
                id,
                INVALID_PARAMS,
                "params.name must be a string",
            );
        };
        if name.is_empty() {
            return McpDispatchResult::error(
                StatusCode::BAD_REQUEST,
                id,
                INVALID_PARAMS,
                "params.name must not be empty",
            );
        }
        let arguments = match params.get("arguments") {
            None | Some(Value::Null) => json!({}),
            Some(value @ Value::Object(_)) => value.clone(),
            Some(_) => {
                return McpDispatchResult::error(
                    StatusCode::BAD_REQUEST,
                    id,
                    INVALID_PARAMS,
                    "params.arguments must be an object",
                );
            }
        };

        let Some(tool) = self.registry.tool(name).cloned() else {
            return McpDispatchResult::error(
                StatusCode::OK,
                id,
                INVALID_PARAMS,
                "tool not found",
            );
        };
        let descriptor = tool.descriptor();

        let scopes: Vec<&str> = descriptor
            .required_scopes
            .iter()
            .map(String::as_str)
            .collect();
        if let Some(denial) = self
            .evaluate_access(ctx, &scopes, descriptor.required_entitlement.as_deref())
            .await
        {
            self.record_audit(
                ctx,
                "mcp.tool.denied",
                "mcp_tool",
                &descriptor.name,
                json!({
                    "tool": descriptor.name,
                    "keyId": ctx.api_key.api_key_id.to_string(),
                    "keyPrefix": ctx.api_key.key_prefix,
                    "reason": denial.reason,
                }),
            )
            .await;
            return self.denial_result(id, denial);
        }

        if validate_arguments(&descriptor.input_schema, &arguments).is_err() {
            tracing::info!(
                target: "kit_mcp",
                tool = descriptor.name.as_str(),
                reason = "invalid_arguments",
                "mcp tool arguments rejected"
            );
            self.record_audit(
                ctx,
                "mcp.tool.failed",
                "mcp_tool",
                &descriptor.name,
                json!({
                    "tool": descriptor.name,
                    "keyId": ctx.api_key.api_key_id.to_string(),
                    "keyPrefix": ctx.api_key.key_prefix,
                    "reason": "invalid_arguments",
                }),
            )
            .await;
            return McpDispatchResult::error(
                StatusCode::BAD_REQUEST,
                id,
                INVALID_PARAMS,
                "invalid arguments",
            );
        }

        let started = Instant::now();
        let outcome = tool.call(ctx, arguments).await;
        let duration_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);

        match outcome {
            Ok(output) => {
                self.record_audit(
                    ctx,
                    "mcp.tool.called",
                    "mcp_tool",
                    &descriptor.name,
                    json!({
                        "tool": descriptor.name,
                        "keyId": ctx.api_key.api_key_id.to_string(),
                        "keyPrefix": ctx.api_key.key_prefix,
                        "isError": output.is_error,
                        "durationMs": duration_ms,
                    }),
                )
                .await;
                McpDispatchResult::success(id, output.to_json())
            }
            Err(error) => {
                self.record_audit(
                    ctx,
                    "mcp.tool.failed",
                    "mcp_tool",
                    &descriptor.name,
                    json!({
                        "tool": descriptor.name,
                        "keyId": ctx.api_key.api_key_id.to_string(),
                        "keyPrefix": ctx.api_key.key_prefix,
                        "reason": "tool_error",
                        "durationMs": duration_ms,
                    }),
                )
                .await;
                self.tool_error_result(id, &error)
            }
        }
    }

    async fn resources_read(
        &self,
        ctx: &McpCallContext,
        id: JsonRpcId,
        params: Option<Value>,
    ) -> McpDispatchResult {
        let Some(params) = params.as_ref().and_then(Value::as_object) else {
            return McpDispatchResult::error(
                StatusCode::BAD_REQUEST,
                id,
                INVALID_PARAMS,
                "params must be an object",
            );
        };
        let Some(uri) = params.get("uri").and_then(Value::as_str).map(str::trim) else {
            return McpDispatchResult::error(
                StatusCode::BAD_REQUEST,
                id,
                INVALID_PARAMS,
                "params.uri must be a string",
            );
        };
        if uri.is_empty() {
            return McpDispatchResult::error(
                StatusCode::BAD_REQUEST,
                id,
                INVALID_PARAMS,
                "params.uri must not be empty",
            );
        }

        let Some(resource) = self.registry.resource(uri).cloned() else {
            return McpDispatchResult::error(
                StatusCode::OK,
                id,
                INVALID_PARAMS,
                "resource not found",
            );
        };
        let descriptor = resource.descriptor();

        let scopes: Vec<&str> = descriptor
            .required_scopes
            .iter()
            .map(String::as_str)
            .collect();
        if let Some(denial) = self
            .evaluate_access(ctx, &scopes, descriptor.required_entitlement.as_deref())
            .await
        {
            self.record_audit(
                ctx,
                "mcp.resource.denied",
                "mcp_resource",
                &descriptor.uri,
                json!({
                    "uri": descriptor.uri,
                    "keyId": ctx.api_key.api_key_id.to_string(),
                    "keyPrefix": ctx.api_key.key_prefix,
                    "reason": denial.reason,
                }),
            )
            .await;
            return self.denial_result(id, denial);
        }

        let started = Instant::now();
        let outcome = resource.read(ctx).await;
        let duration_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);

        match outcome {
            Ok(content) => {
                self.record_audit(
                    ctx,
                    "mcp.resource.read",
                    "mcp_resource",
                    &descriptor.uri,
                    json!({
                        "uri": descriptor.uri,
                        "keyId": ctx.api_key.api_key_id.to_string(),
                        "keyPrefix": ctx.api_key.key_prefix,
                        "durationMs": duration_ms,
                    }),
                )
                .await;
                McpDispatchResult::success(id, json!({ "contents": [content.to_json()] }))
            }
            Err(error) => {
                self.record_audit(
                    ctx,
                    "mcp.resource.failed",
                    "mcp_resource",
                    &descriptor.uri,
                    json!({
                        "uri": descriptor.uri,
                        "keyId": ctx.api_key.api_key_id.to_string(),
                        "keyPrefix": ctx.api_key.key_prefix,
                        "reason": "resource_error",
                        "durationMs": duration_ms,
                    }),
                )
                .await;
                self.tool_error_result(id, &error)
            }
        }
    }

    /// Map a handler error onto a status and JSON-RPC code without echoing the
    /// handler's diagnostic message to the client.
    fn tool_error_result(&self, id: JsonRpcId, error: &McpError) -> McpDispatchResult {
        tracing::error!(target: "kit_mcp", error = %error, "mcp handler failed");
        let (status, code, message) = match error {
            McpError::Forbidden(_) => (StatusCode::FORBIDDEN, FORBIDDEN, "forbidden"),
            McpError::Validation(_) => (StatusCode::BAD_REQUEST, INVALID_PARAMS, "invalid arguments"),
            McpError::NotFound(_) => (StatusCode::NOT_FOUND, INVALID_PARAMS, "not found"),
            McpError::Unauthorized(_) => (StatusCode::UNAUTHORIZED, UNAUTHORIZED, "unauthorized"),
            McpError::Internal(_) => (
                StatusCode::INTERNAL_SERVER_ERROR,
                INTERNAL_ERROR,
                "internal error",
            ),
        };
        McpDispatchResult::error(status, id, code, message)
    }

    /// Record an audit event. Metadata is built by the caller and never
    /// contains raw tool arguments or credentials.
    async fn record_audit(
        &self,
        ctx: &McpCallContext,
        action: &str,
        target_type: &str,
        target_id: &str,
        metadata: Value,
    ) {
        let Some(audit) = &self.audit else {
            return;
        };
        let mut event = AuditEvent::new(action, metadata);
        event.account_id = Some(ctx.tenant.account_id);
        event.actor_id = ctx.actor.user_id;
        event.target_type = Some(target_type.to_owned());
        event.target_id = Some(target_id.to_owned());
        if let Err(error) = audit.dispatch(&event).await {
            tracing::warn!(target: "kit_mcp", action, error = %error, "mcp audit dispatch failed");
        }
    }
}

/// Convenience: build the `params` object of a `tools/call` request.
#[must_use]
pub fn tool_call_params(name: &str, arguments: Value) -> Map<String, Value> {
    let mut params = Map::new();
    params.insert("name".to_owned(), Value::String(name.to_owned()));
    params.insert("arguments".to_owned(), arguments);
    params
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::sync::Arc;
    use std::sync::Mutex;
    use std::sync::atomic::Ordering;

    use async_trait::async_trait;
    use kit_api::{ApiKeyAuthContext, ApiKeyEnvironment, ApiKeyId};
    use kit_core::controls::{Authorizer, ControlError, EntitlementChecker};
    use kit_core::extensions::{AuditError, AuditHook, AuditRegistry};
    use kit_core::tenancy::{
        AccountId, AccountKind, AccountRole, ActorContext, TenantContext, UserId,
    };
    use serde_json::json;

    use super::*;
    use crate::registry::tests::{TEST_SCOPE, TestResource, TestTool};
    use crate::registry::{McpContentBlock, McpToolOutput};

    fn call_context() -> McpCallContext {
        let account_id = AccountId::new();
        let user_id = UserId::new();
        let actor = ActorContext::authenticated(user_id, "Ada", "ada@example.test")
            .with_active_account(account_id, AccountKind::Organization, AccountRole::Owner)
            .with_permissions([TEST_SCOPE]);
        McpCallContext {
            actor,
            tenant: TenantContext {
                account_id,
                user_id,
                role: AccountRole::Owner,
            },
            api_key: ApiKeyAuthContext {
                api_key_id: ApiKeyId::new(),
                account_id,
                created_by_user_id: user_id,
                key_prefix: "kit_live_ab".to_owned(),
                environment: ApiKeyEnvironment::Live,
                scopes: BTreeSet::from([TEST_SCOPE.to_owned()]),
                effective_permissions: BTreeSet::from([TEST_SCOPE.to_owned()]),
                rate_limit_per_minute: None,
            },
        }
    }

    struct NeverEntitled;

    #[async_trait]
    impl EntitlementChecker for NeverEntitled {
        async fn has_entitlement(
            &self,
            _account_id: AccountId,
            _feature_key: &str,
        ) -> Result<bool, ControlError> {
            Ok(false)
        }

        async fn active_entitlements(
            &self,
            _account_id: AccountId,
        ) -> Result<Vec<String>, ControlError> {
            Ok(Vec::new())
        }
    }

    struct AlwaysEntitled;

    #[async_trait]
    impl EntitlementChecker for AlwaysEntitled {
        async fn has_entitlement(
            &self,
            _account_id: AccountId,
            _feature_key: &str,
        ) -> Result<bool, ControlError> {
            Ok(true)
        }

        async fn active_entitlements(
            &self,
            _account_id: AccountId,
        ) -> Result<Vec<String>, ControlError> {
            Ok(vec!["mcp".to_owned()])
        }
    }

    struct FailingAuthorizer;

    #[async_trait]
    impl Authorizer for FailingAuthorizer {
        async fn can(
            &self,
            _actor: &ActorContext,
            _permission: &str,
        ) -> Result<bool, ControlError> {
            Err(ControlError::Backend("backend down".to_owned()))
        }
    }

    #[derive(Clone, Default)]
    struct RecordingHook {
        events: Arc<Mutex<Vec<AuditEvent>>>,
    }

    impl RecordingHook {
        fn events(&self) -> Vec<AuditEvent> {
            self.events.lock().expect("audit lock").clone()
        }
    }

    #[async_trait]
    impl AuditHook for RecordingHook {
        fn name(&self) -> &'static str {
            "mcp-test"
        }

        async fn record(&self, event: &AuditEvent) -> Result<(), AuditError> {
            self.events.lock().expect("audit lock").push(event.clone());
            Ok(())
        }
    }

    fn request(method: &str, params: Option<Value>) -> JsonRpcRequest {
        JsonRpcRequest {
            jsonrpc: "2.0".to_owned(),
            id: Some(JsonRpcId::Number(1)),
            method: method.to_owned(),
            params,
        }
    }

    fn server_with_registry(registry: McpRegistry) -> McpServer {
        McpServer::new(McpConfig::default(), registry)
    }

    #[tokio::test]
    async fn initialize_negotiates_a_supported_version_and_falls_back() {
        let server = server_with_registry(McpRegistry::new());
        let ctx = call_context();

        let supported = server
            .handle_request(
                &ctx,
                request("initialize", Some(json!({ "protocolVersion": "2025-03-26" }))),
            )
            .await;
        assert_eq!(supported.status, StatusCode::OK);
        let body = supported.body.expect("body");
        let result = body.result.expect("result");
        assert_eq!(result["protocolVersion"], "2025-03-26");
        assert_eq!(result["capabilities"]["tools"], json!({}));
        assert_eq!(result["capabilities"]["resources"], json!({}));
        assert_eq!(result["serverInfo"]["name"], "laravel-rust-kit-mcp");

        let unsupported = server
            .handle_request(
                &ctx,
                request("initialize", Some(json!({ "protocolVersion": "1999-01-01" }))),
            )
            .await;
        let result = unsupported.body.expect("body").result.expect("result");
        assert_eq!(result["protocolVersion"], DEFAULT_PROTOCOL_VERSION);

        let missing = server
            .handle_request(&ctx, request("initialize", None))
            .await;
        let result = missing.body.expect("body").result.expect("result");
        assert_eq!(result["protocolVersion"], DEFAULT_PROTOCOL_VERSION);
    }

    #[tokio::test]
    async fn ping_returns_an_empty_object() {
        let server = server_with_registry(McpRegistry::new());
        let dispatch = server
            .handle_request(&call_context(), request("ping", None))
            .await;
        assert_eq!(dispatch.status, StatusCode::OK);
        assert_eq!(dispatch.body.expect("body").result, Some(json!({})));
    }

    #[tokio::test]
    async fn notifications_are_accepted_without_a_body() {
        let registry = McpRegistry::new();
        let server = server_with_registry(registry);
        let notification = JsonRpcRequest {
            jsonrpc: "2.0".to_owned(),
            id: None,
            method: "notifications/initialized".to_owned(),
            params: None,
        };
        let dispatch = server.handle_request(&call_context(), notification).await;
        assert_eq!(dispatch.status, StatusCode::ACCEPTED);
        assert!(dispatch.body.is_none());
    }

    #[tokio::test]
    async fn invalid_envelopes_are_bad_requests() {
        let server = server_with_registry(McpRegistry::new());
        let ctx = call_context();

        let wrong_version = JsonRpcRequest {
            jsonrpc: "1.0".to_owned(),
            id: Some(JsonRpcId::Number(1)),
            method: "ping".to_owned(),
            params: None,
        };
        let dispatch = server.handle_request(&ctx, wrong_version).await;
        assert_eq!(dispatch.status, StatusCode::BAD_REQUEST);
        assert_eq!(
            dispatch.body.expect("body").error_code(),
            Some(INVALID_REQUEST)
        );
    }

    fn registry_with_two_tools() -> McpRegistry {
        let mut registry = McpRegistry::new();
        registry
            .register_tool(Arc::new(TestTool::new("search")))
            .expect("registers search");
        let mut gated = TestTool::new("gated");
        gated.entitlement = Some("mcp".to_owned());
        registry
            .register_tool(Arc::new(gated))
            .expect("registers gated");
        registry
    }

    #[tokio::test]
    async fn tools_list_filters_by_scope_and_entitlement() {
        let ctx = call_context();

        let entitled = server_with_registry(registry_with_two_tools())
            .with_entitlements(Arc::new(AlwaysEntitled));
        let dispatch = entitled
            .handle_request(&ctx, request("tools/list", None))
            .await;
        assert_eq!(dispatch.status, StatusCode::OK);
        let result = dispatch.body.expect("body").result.expect("result");
        assert_eq!(result["tools"].as_array().expect("tools").len(), 2);

        let unentitled = server_with_registry(registry_with_two_tools())
            .with_entitlements(Arc::new(NeverEntitled));
        let dispatch = unentitled
            .handle_request(&ctx, request("tools/list", None))
            .await;
        let result = dispatch.body.expect("body").result.expect("result");
        let tools = result["tools"].as_array().expect("tools");
        assert_eq!(tools.len(), 1);
        assert_eq!(tools[0]["name"], "search");
        assert!(tools[0]["inputSchema"]["type"] == "object");
    }

    #[tokio::test]
    async fn tools_list_fails_closed_without_an_entitlement_checker() {
        let dispatch = server_with_registry(registry_with_two_tools())
            .handle_request(&call_context(), request("tools/list", None))
            .await;
        let result = dispatch.body.expect("body").result.expect("result");
        let tools = result["tools"].as_array().expect("tools");
        assert_eq!(tools.len(), 1);
        assert_eq!(tools[0]["name"], "search");
    }

    #[tokio::test]
    async fn tools_list_skips_entries_whose_scope_the_actor_lacks() {
        let ctx = call_context();
        let mut registry = McpRegistry::new();
        let mut tool = TestTool::new("search");
        tool.scopes = vec!["tools.write".to_owned()];
        registry.register_tool(Arc::new(tool)).expect("registers");
        let dispatch = server_with_registry(registry)
            .handle_request(&ctx, request("tools/list", None))
            .await;
        let result = dispatch.body.expect("body").result.expect("result");
        assert_eq!(result["tools"].as_array().expect("tools").len(), 0);
    }

    #[tokio::test]
    async fn tools_call_invokes_the_tool_and_audits_without_arguments() {
        let hook = RecordingHook::default();
        let mut audit = AuditRegistry::default();
        audit.register(Arc::new(hook.clone()));
        let mut registry = McpRegistry::new();
        let tool = Arc::new(TestTool::new("search"));
        registry.register_tool(tool.clone()).expect("registers");
        let server = server_with_registry(registry).with_audit_registry(audit);
        let ctx = call_context();

        let dispatch = server
            .handle_request(
                &ctx,
                request(
                    "tools/call",
                    Some(json!({ "name": "search", "arguments": { "query": "secret-hunter" } })),
                ),
            )
            .await;
        assert_eq!(dispatch.status, StatusCode::OK);
        let result = dispatch.body.expect("body").result.expect("result");
        assert_eq!(result["content"][0]["text"], "ok");
        assert_eq!(result["isError"], false);
        assert_eq!(tool.calls.load(Ordering::SeqCst), 1);

        let events = hook.events();
        assert_eq!(events.len(), 1);
        let event = &events[0];
        assert_eq!(event.action, "mcp.tool.called");
        assert_eq!(event.target_type.as_deref(), Some("mcp_tool"));
        assert_eq!(event.target_id.as_deref(), Some("search"));
        assert_eq!(event.account_id, Some(ctx.tenant.account_id));
        assert_eq!(event.metadata["tool"], "search");
        assert_eq!(event.metadata["keyPrefix"], "kit_live_ab");
        assert_eq!(event.metadata["isError"], false);
        assert!(event.metadata["durationMs"].is_u64());
        // No raw arguments, secrets, or hashes in the audit metadata.
        let rendered = event.metadata.to_string();
        assert!(!rendered.contains("secret-hunter"), "{rendered}");
        assert!(!rendered.contains("Bearer"), "{rendered}");
        assert!(!rendered.to_lowercase().contains("hash"), "{rendered}");
    }

    #[tokio::test]
    async fn tools_call_denies_a_missing_scope_with_403_and_audit() {
        let hook = RecordingHook::default();
        let mut audit = AuditRegistry::default();
        audit.register(Arc::new(hook.clone()));
        let mut registry = McpRegistry::new();
        let mut tool = TestTool::new("search");
        tool.scopes = vec!["tools.write".to_owned()];
        let tool = Arc::new(tool);
        registry.register_tool(tool.clone()).expect("registers");
        let server = server_with_registry(registry).with_audit_registry(audit);

        let dispatch = server
            .handle_request(
                &call_context(),
                request(
                    "tools/call",
                    Some(json!({ "name": "search", "arguments": { "query": "x" } })),
                ),
            )
            .await;
        assert_eq!(dispatch.status, StatusCode::FORBIDDEN);
        assert_eq!(dispatch.body.expect("body").error_code(), Some(FORBIDDEN));
        assert_eq!(tool.calls.load(Ordering::SeqCst), 0);

        let events = hook.events();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].action, "mcp.tool.denied");
        assert_eq!(events[0].metadata["reason"], "missing_scope");
    }

    #[tokio::test]
    async fn tools_call_denies_a_missing_entitlement_with_403_and_audit() {
        let hook = RecordingHook::default();
        let mut audit = AuditRegistry::default();
        audit.register(Arc::new(hook.clone()));
        let mut registry = McpRegistry::new();
        let mut tool = TestTool::new("search");
        tool.entitlement = Some("mcp".to_owned());
        let tool = Arc::new(tool);
        registry.register_tool(tool.clone()).expect("registers");
        let server = server_with_registry(registry)
            .with_entitlements(Arc::new(NeverEntitled))
            .with_audit_registry(audit);

        let dispatch = server
            .handle_request(
                &call_context(),
                request(
                    "tools/call",
                    Some(json!({ "name": "search", "arguments": { "query": "x" } })),
                ),
            )
            .await;
        assert_eq!(dispatch.status, StatusCode::FORBIDDEN);
        assert_eq!(tool.calls.load(Ordering::SeqCst), 0);
        assert_eq!(hook.events()[0].action, "mcp.tool.denied");
        assert_eq!(hook.events()[0].metadata["reason"], "missing_entitlement");
    }

    #[tokio::test]
    async fn tools_call_denies_entitlement_when_no_checker_is_configured() {
        let mut registry = McpRegistry::new();
        let mut tool = TestTool::new("search");
        tool.entitlement = Some("mcp".to_owned());
        registry.register_tool(Arc::new(tool)).expect("registers");
        let dispatch = server_with_registry(registry)
            .handle_request(
                &call_context(),
                request(
                    "tools/call",
                    Some(json!({ "name": "search", "arguments": { "query": "x" } })),
                ),
            )
            .await;
        assert_eq!(dispatch.status, StatusCode::FORBIDDEN);
        assert_eq!(dispatch.body.expect("body").error_code(), Some(FORBIDDEN));
    }

    #[tokio::test]
    async fn tools_call_rejects_invalid_arguments_before_invoking() {
        let hook = RecordingHook::default();
        let mut audit = AuditRegistry::default();
        audit.register(Arc::new(hook.clone()));
        let mut registry = McpRegistry::new();
        let tool = Arc::new(TestTool::new("search"));
        registry.register_tool(tool.clone()).expect("registers");
        let server = server_with_registry(registry).with_audit_registry(audit);

        let dispatch = server
            .handle_request(
                &call_context(),
                request(
                    "tools/call",
                    Some(json!({ "name": "search", "arguments": { "query": 7 } })),
                ),
            )
            .await;
        assert_eq!(dispatch.status, StatusCode::BAD_REQUEST);
        let body = dispatch.body.expect("body");
        assert_eq!(body.error_code(), Some(INVALID_PARAMS));
        assert_eq!(body.error.expect("error").message, "invalid arguments");
        assert_eq!(tool.calls.load(Ordering::SeqCst), 0);
        assert_eq!(hook.events()[0].metadata["reason"], "invalid_arguments");
    }

    #[tokio::test]
    async fn tools_call_reports_an_unknown_tool() {
        let dispatch = server_with_registry(McpRegistry::new())
            .handle_request(
                &call_context(),
                request("tools/call", Some(json!({ "name": "missing" }))),
            )
            .await;
        assert_eq!(dispatch.status, StatusCode::OK);
        let body = dispatch.body.expect("body");
        assert_eq!(body.error_code(), Some(INVALID_PARAMS));
        assert_eq!(body.error.expect("error").message, "tool not found");
    }

    #[tokio::test]
    async fn tools_call_rejects_malformed_params() {
        let server = server_with_registry(McpRegistry::new());
        let ctx = call_context();

        for params in [
            None,
            Some(json!([])),
            Some(json!({ "name": 7 })),
            Some(json!({ "name": "  " })),
            Some(json!({ "name": "search", "arguments": 7 })),
        ] {
            let dispatch = server
                .handle_request(&ctx, request("tools/call", params.clone()))
                .await;
            assert_eq!(dispatch.status, StatusCode::BAD_REQUEST, "{params:?}");
            assert_eq!(
                dispatch.body.expect("body").error_code(),
                Some(INVALID_PARAMS),
                "{params:?}"
            );
        }
    }

    #[tokio::test]
    async fn tool_errors_map_to_generic_responses() {
        let mut registry = McpRegistry::new();
        let mut tool = TestTool::new("search");
        tool.output = Err(McpError::Internal("database password leaked".to_owned()));
        registry.register_tool(Arc::new(tool)).expect("registers");
        let dispatch = server_with_registry(registry)
            .handle_request(
                &call_context(),
                request(
                    "tools/call",
                    Some(json!({ "name": "search", "arguments": { "query": "x" } })),
                ),
            )
            .await;
        assert_eq!(dispatch.status, StatusCode::INTERNAL_SERVER_ERROR);
        let body = dispatch.body.expect("body");
        let error = body.error.expect("error");
        assert_eq!(error.code, INTERNAL_ERROR);
        assert_eq!(error.message, "internal error");
        assert!(error.data.is_none());

        let mut forbidden_registry = McpRegistry::new();
        let mut forbidden = TestTool::new("search");
        forbidden.output = Err(McpError::Forbidden("tenant mismatch".to_owned()));
        forbidden_registry
            .register_tool(Arc::new(forbidden))
            .expect("registers");
        let dispatch = server_with_registry(forbidden_registry)
            .handle_request(
                &call_context(),
                request(
                    "tools/call",
                    Some(json!({ "name": "search", "arguments": { "query": "x" } })),
                ),
            )
            .await;
        assert_eq!(dispatch.status, StatusCode::FORBIDDEN);
        assert_eq!(dispatch.body.expect("body").error_code(), Some(FORBIDDEN));
    }

    #[tokio::test]
    async fn tool_level_errors_stay_json_rpc_successes() {
        let mut registry = McpRegistry::new();
        let mut tool = TestTool::new("search");
        tool.output = Ok(McpToolOutput::error(vec![McpContentBlock::text(
            "nothing found",
        )]));
        registry.register_tool(Arc::new(tool)).expect("registers");
        let dispatch = server_with_registry(registry)
            .handle_request(
                &call_context(),
                request(
                    "tools/call",
                    Some(json!({ "name": "search", "arguments": { "query": "x" } })),
                ),
            )
            .await;
        assert_eq!(dispatch.status, StatusCode::OK);
        let result = dispatch.body.expect("body").result.expect("result");
        assert_eq!(result["isError"], true);
    }

    #[tokio::test]
    async fn backend_authorizer_failures_are_internal_errors() {
        let server = server_with_registry(registry_with_two_tools())
            .with_authorizer(Arc::new(FailingAuthorizer));
        let dispatch = server
            .handle_request(&call_context(), request("tools/list", None))
            .await;
        assert_eq!(dispatch.status, StatusCode::INTERNAL_SERVER_ERROR);
        assert_eq!(
            dispatch.body.expect("body").error_code(),
            Some(INTERNAL_ERROR)
        );
    }

    #[tokio::test]
    async fn server_level_permission_and_entitlement_gate_every_method() {
        let mut registry = McpRegistry::new();
        registry
            .register_tool(Arc::new(TestTool::new("search")))
            .expect("registers");

        let permission_gated = McpServer::new(
            McpConfig::default().with_required_permission("mcp.use"),
            registry.clone(),
        );
        let dispatch = permission_gated
            .handle_request(&call_context(), request("tools/list", None))
            .await;
        assert_eq!(dispatch.status, StatusCode::FORBIDDEN);

        let allowed = McpServer::new(
            McpConfig::default().with_required_permission(TEST_SCOPE),
            registry.clone(),
        );
        let dispatch = allowed
            .handle_request(&call_context(), request("tools/list", None))
            .await;
        assert_eq!(dispatch.status, StatusCode::OK);

        let entitlement_gated =
            McpServer::new(McpConfig::default().with_required_entitlement("mcp"), registry);
        let dispatch = entitlement_gated
            .handle_request(&call_context(), request("tools/list", None))
            .await;
        assert_eq!(dispatch.status, StatusCode::FORBIDDEN);

        let entitled = McpServer::new(McpConfig::default().with_required_entitlement("mcp"), {
            let mut registry = McpRegistry::new();
            registry
                .register_tool(Arc::new(TestTool::new("search")))
                .expect("registers");
            registry
        })
        .with_entitlements(Arc::new(AlwaysEntitled));
        let dispatch = entitled
            .handle_request(&call_context(), request("tools/list", None))
            .await;
        assert_eq!(dispatch.status, StatusCode::OK);
    }

    #[tokio::test]
    async fn resources_are_filtered_and_read_with_audit() {
        let hook = RecordingHook::default();
        let mut audit = AuditRegistry::default();
        audit.register(Arc::new(hook.clone()));
        let mut registry = McpRegistry::new();
        registry
            .register_resource(Arc::new(TestResource::new("kit://tenants")))
            .expect("registers");
        let server = server_with_registry(registry).with_audit_registry(audit);
        let ctx = call_context();

        let list = server
            .handle_request(&ctx, request("resources/list", None))
            .await;
        let result = list.body.expect("body").result.expect("result");
        let resources = result["resources"].as_array().expect("resources");
        assert_eq!(resources.len(), 1);
        assert_eq!(resources[0]["uri"], "kit://tenants");
        assert_eq!(resources[0]["mimeType"], "application/json");

        let read = server
            .handle_request(&ctx, request("resources/read", Some(json!({ "uri": "kit://tenants" }))))
            .await;
        assert_eq!(read.status, StatusCode::OK);
        let result = read.body.expect("body").result.expect("result");
        assert_eq!(result["contents"][0]["uri"], "kit://tenants");
        assert_eq!(result["contents"][0]["json"]["ok"], true);
        assert_eq!(hook.events()[0].action, "mcp.resource.read");
    }

    #[tokio::test]
    async fn resources_read_denies_missing_scope_and_unknown_uri() {
        let mut registry = McpRegistry::new();
        let mut resource = TestResource::new("kit://tenants");
        resource.scopes = vec!["tools.write".to_owned()];
        registry.register_resource(Arc::new(resource)).expect("registers");
        let server = server_with_registry(registry);

        let denied = server
            .handle_request(
                &call_context(),
                request("resources/read", Some(json!({ "uri": "kit://tenants" }))),
            )
            .await;
        assert_eq!(denied.status, StatusCode::FORBIDDEN);

        let unknown = server
            .handle_request(
                &call_context(),
                request("resources/read", Some(json!({ "uri": "kit://nope" }))),
            )
            .await;
        assert_eq!(unknown.status, StatusCode::OK);
        assert_eq!(
            unknown.body.expect("body").error_code(),
            Some(INVALID_PARAMS)
        );
    }

    #[tokio::test]
    async fn unknown_methods_are_method_not_found() {
        let dispatch = server_with_registry(McpRegistry::new())
            .handle_request(&call_context(), request("prompts/list", None))
            .await;
        assert_eq!(dispatch.status, StatusCode::OK);
        let body = dispatch.body.expect("body");
        assert_eq!(body.error_code(), Some(METHOD_NOT_FOUND));
        assert_eq!(body.error.expect("error").message, "method not found");
    }

    #[test]
    fn tool_call_params_helper_builds_the_wire_shape() {
        let params = tool_call_params("search", json!({ "query": "x" }));
        assert_eq!(params["name"], "search");
        assert_eq!(params["arguments"]["query"], "x");
    }

    #[test]
    fn debug_output_lists_configuration_without_secret_state() {
        let server = server_with_registry(registry_with_two_tools());
        let debug = format!("{server:?}");
        assert!(debug.contains("McpServer"), "{debug}");
        assert!(debug.contains("search"), "{debug}");
        assert!(!debug.to_lowercase().contains("token"), "{debug}");
    }
}
