//! Tool and resource registry plus the per-call context handed to handlers.
//!
//! Only `kit-api`'s authenticated contexts reach a handler, so a tool never has
//! to re-derive who is calling: [`McpCallContext`] carries the API key, the
//! active tenant, and the actor exactly as bearer authentication resolved them.

use std::fmt;
use std::sync::Arc;

use async_trait::async_trait;
use kit_api::{ApiKeyAuthContext, validate_scopes};
use kit_core::tenancy::{ActorContext, TenantContext};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::McpError;

/// The authenticated caller of one MCP request.
#[derive(Debug, Clone)]
pub struct McpCallContext {
    /// Actor resolved from the API key owner's live permissions.
    pub actor: ActorContext,
    /// Active tenant bound by bearer authentication.
    pub tenant: TenantContext,
    /// The authenticated API key, including its declared scopes.
    pub api_key: ApiKeyAuthContext,
}

/// How a tool is advertised to clients.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct McpToolDescriptor {
    /// Tool name, unique within the registry.
    pub name: String,
    /// Human-readable description.
    pub description: String,
    /// JSON Schema describing the tool's `arguments` object.
    pub input_schema: Value,
    /// Scopes the caller must hold on its API key.
    pub required_scopes: Vec<String>,
    /// Optional feature entitlement the account must hold.
    pub required_entitlement: Option<String>,
}

/// One block of a tool result.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum McpContentBlock {
    /// Plain text content.
    Text {
        /// The text payload.
        text: String,
    },
    /// Structured JSON content.
    Json {
        /// The JSON payload.
        data: Value,
    },
}

impl McpContentBlock {
    /// Build a text block.
    #[must_use]
    pub fn text(text: impl Into<String>) -> Self {
        Self::Text { text: text.into() }
    }

    /// Build a structured JSON block.
    #[must_use]
    pub fn json(data: Value) -> Self {
        Self::Json { data }
    }
}

/// The result of a tool invocation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpToolOutput {
    /// Result content blocks.
    pub content: Vec<McpContentBlock>,
    /// Whether the result reports a tool-level failure.
    pub is_error: bool,
}

impl McpToolOutput {
    /// A successful result carrying `content`.
    #[must_use]
    pub fn success(content: Vec<McpContentBlock>) -> Self {
        Self {
            content,
            is_error: false,
        }
    }

    /// A tool-level failure result that keeps the JSON-RPC call successful.
    #[must_use]
    pub fn error(content: Vec<McpContentBlock>) -> Self {
        Self {
            content,
            is_error: true,
        }
    }

    /// Serialize the output for a `tools/call` result.
    #[must_use]
    pub fn to_json(&self) -> Value {
        serde_json::to_value(self).unwrap_or(Value::Null)
    }
}

/// A callable MCP tool.
#[async_trait]
pub trait McpTool: Send + Sync {
    /// The tool's advertised descriptor.
    fn descriptor(&self) -> McpToolDescriptor;

    /// Invoke the tool with already-validated arguments.
    ///
    /// # Errors
    ///
    /// Returns [`McpError`] when the tool refuses or fails. The dispatcher maps
    /// the variant onto a JSON-RPC code and never echoes the message to the
    /// client for internal failures.
    async fn call(&self, ctx: &McpCallContext, arguments: Value)
    -> Result<McpToolOutput, McpError>;
}

/// How a resource is advertised to clients.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct McpResourceDescriptor {
    /// Resource URI, unique within the registry.
    pub uri: String,
    /// Human-readable name.
    pub name: String,
    /// Human-readable description.
    pub description: String,
    /// Content media type.
    pub mime_type: String,
    /// Scopes the caller must hold on its API key.
    pub required_scopes: Vec<String>,
    /// Optional feature entitlement the account must hold.
    pub required_entitlement: Option<String>,
}

/// The content of a resource read.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpResourceContent {
    /// The resource URI that was read.
    pub uri: String,
    /// Content media type.
    pub mime_type: String,
    /// Text payload, for text media types.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// JSON payload, for structured media types.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub json: Option<Value>,
}

impl McpResourceContent {
    /// A text resource read.
    #[must_use]
    pub fn text(uri: impl Into<String>, mime_type: impl Into<String>, text: impl Into<String>) -> Self {
        Self {
            uri: uri.into(),
            mime_type: mime_type.into(),
            text: Some(text.into()),
            json: None,
        }
    }

    /// A structured resource read.
    #[must_use]
    pub fn json(uri: impl Into<String>, mime_type: impl Into<String>, json: Value) -> Self {
        Self {
            uri: uri.into(),
            mime_type: mime_type.into(),
            text: None,
            json: Some(json),
        }
    }

    /// Serialize the content for a `resources/read` result.
    #[must_use]
    pub fn to_json(&self) -> Value {
        serde_json::to_value(self).unwrap_or(Value::Null)
    }
}

/// A readable MCP resource.
#[async_trait]
pub trait McpResource: Send + Sync {
    /// The resource's advertised descriptor.
    fn descriptor(&self) -> McpResourceDescriptor;

    /// Read the resource for the authenticated caller.
    ///
    /// # Errors
    ///
    /// Returns [`McpError`] when the resource refuses or fails. The dispatcher
    /// maps the variant onto a JSON-RPC code.
    async fn read(&self, ctx: &McpCallContext) -> Result<McpResourceContent, McpError>;
}

/// The tools and resources an application exposes over MCP.
#[derive(Clone, Default)]
pub struct McpRegistry {
    tools: Vec<Arc<dyn McpTool>>,
    resources: Vec<Arc<dyn McpResource>>,
}

impl fmt::Debug for McpRegistry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let tools: Vec<String> = self
            .tools
            .iter()
            .map(|tool| tool.descriptor().name)
            .collect();
        let resources: Vec<String> = self
            .resources
            .iter()
            .map(|resource| resource.descriptor().uri)
            .collect();
        f.debug_struct("McpRegistry")
            .field("tools", &tools)
            .field("resources", &resources)
            .finish()
    }
}

impl McpRegistry {
    /// Build an empty registry.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Register a tool.
    ///
    /// # Errors
    ///
    /// Returns [`McpError::Validation`] when the tool name is blank, when the
    /// name is already registered, when `input_schema` is not an object schema,
    /// or when `required_scopes` is empty, contains `*`, or is malformed.
    pub fn register_tool(&mut self, tool: Arc<dyn McpTool>) -> Result<&mut Self, McpError> {
        let descriptor = tool.descriptor();
        let name = descriptor.name.as_str();
        if name.trim().is_empty() {
            return Err(McpError::Validation(
                "tool name must not be empty".to_owned(),
            ));
        }
        if name != name.trim() {
            return Err(McpError::Validation(
                "tool name must not have leading or trailing whitespace".to_owned(),
            ));
        }
        if self.tools.iter().any(|registered| registered.descriptor().name == name) {
            return Err(McpError::Validation(format!(
                "tool `{name}` is already registered"
            )));
        }
        if !is_object_schema(&descriptor.input_schema) {
            return Err(McpError::Validation(format!(
                "tool `{name}` input_schema must be a JSON object schema with type \"object\""
            )));
        }
        validate_scopes(&descriptor.required_scopes).map_err(|error| {
            McpError::Validation(format!("tool `{name}` has invalid required_scopes: {error}"))
        })?;
        self.tools.push(tool);
        Ok(self)
    }

    /// Register a resource.
    ///
    /// # Errors
    ///
    /// Returns [`McpError::Validation`] when the URI or name is blank, when the
    /// URI is already registered, or when `required_scopes` is empty, contains
    /// `*`, or is malformed.
    pub fn register_resource(
        &mut self,
        resource: Arc<dyn McpResource>,
    ) -> Result<&mut Self, McpError> {
        let descriptor = resource.descriptor();
        let uri = descriptor.uri.as_str();
        if uri.trim().is_empty() {
            return Err(McpError::Validation(
                "resource uri must not be empty".to_owned(),
            ));
        }
        if uri != uri.trim() {
            return Err(McpError::Validation(
                "resource uri must not have leading or trailing whitespace".to_owned(),
            ));
        }
        if descriptor.name.trim().is_empty() {
            return Err(McpError::Validation(format!(
                "resource `{uri}` name must not be empty"
            )));
        }
        if self
            .resources
            .iter()
            .any(|registered| registered.descriptor().uri == uri)
        {
            return Err(McpError::Validation(format!(
                "resource `{uri}` is already registered"
            )));
        }
        validate_scopes(&descriptor.required_scopes).map_err(|error| {
            McpError::Validation(format!("resource `{uri}` has invalid required_scopes: {error}"))
        })?;
        self.resources.push(resource);
        Ok(self)
    }

    /// Look up a tool by name.
    #[must_use]
    pub fn tool(&self, name: &str) -> Option<&Arc<dyn McpTool>> {
        self.tools
            .iter()
            .find(|tool| tool.descriptor().name == name)
    }

    /// Every registered tool, in registration order.
    #[must_use]
    pub fn tools(&self) -> &[Arc<dyn McpTool>] {
        &self.tools
    }

    /// Look up a resource by URI.
    #[must_use]
    pub fn resource(&self, uri: &str) -> Option<&Arc<dyn McpResource>> {
        self.resources
            .iter()
            .find(|resource| resource.descriptor().uri == uri)
    }

    /// Every registered resource, in registration order.
    #[must_use]
    pub fn resources(&self) -> &[Arc<dyn McpResource>] {
        &self.resources
    }
}

fn is_object_schema(schema: &Value) -> bool {
    let Some(schema) = schema.as_object() else {
        return false;
    };
    match schema.get("type") {
        Some(Value::String(name)) => name == "object",
        Some(Value::Array(names)) => names
            .iter()
            .any(|name| name.as_str() == Some("object")),
        _ => false,
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use async_trait::async_trait;
    use serde_json::json;

    pub(crate) const TEST_SCOPE: &str = "tools.read";

    pub(crate) struct TestTool {
        pub(crate) name: String,
        pub(crate) scopes: Vec<String>,
        pub(crate) entitlement: Option<String>,
        pub(crate) schema: Value,
        pub(crate) output: Result<McpToolOutput, McpError>,
        pub(crate) calls: std::sync::Arc<std::sync::atomic::AtomicUsize>,
    }

    impl TestTool {
        pub(crate) fn new(name: &str) -> Self {
            Self {
                name: name.to_owned(),
                scopes: vec![TEST_SCOPE.to_owned()],
                entitlement: None,
                schema: json!({
                    "type": "object",
                    "properties": { "query": { "type": "string" } },
                    "required": ["query"],
                    "additionalProperties": false,
                }),
                output: Ok(McpToolOutput::success(vec![McpContentBlock::text("ok")])),
                calls: std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0)),
            }
        }
    }

    #[async_trait]
    impl McpTool for TestTool {
        fn descriptor(&self) -> McpToolDescriptor {
            McpToolDescriptor {
                name: self.name.clone(),
                description: "test tool".to_owned(),
                input_schema: self.schema.clone(),
                required_scopes: self.scopes.clone(),
                required_entitlement: self.entitlement.clone(),
            }
        }

        async fn call(
            &self,
            _ctx: &McpCallContext,
            _arguments: Value,
        ) -> Result<McpToolOutput, McpError> {
            self.calls
                .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            self.output.clone()
        }
    }

    pub(crate) struct TestResource {
        pub(crate) uri: String,
        pub(crate) scopes: Vec<String>,
        pub(crate) entitlement: Option<String>,
    }

    impl TestResource {
        pub(crate) fn new(uri: &str) -> Self {
            Self {
                uri: uri.to_owned(),
                scopes: vec![TEST_SCOPE.to_owned()],
                entitlement: None,
            }
        }
    }

    #[async_trait]
    impl McpResource for TestResource {
        fn descriptor(&self) -> McpResourceDescriptor {
            McpResourceDescriptor {
                uri: self.uri.clone(),
                name: "test resource".to_owned(),
                description: "test resource".to_owned(),
                mime_type: "application/json".to_owned(),
                required_scopes: self.scopes.clone(),
                required_entitlement: self.entitlement.clone(),
            }
        }

        async fn read(&self, _ctx: &McpCallContext) -> Result<McpResourceContent, McpError> {
            Ok(McpResourceContent::json(
                self.uri.clone(),
                "application/json",
                json!({ "ok": true }),
            ))
        }
    }

    #[test]
    fn registry_advertises_registered_entries() {
        let mut registry = McpRegistry::new();
        registry
            .register_tool(Arc::new(TestTool::new("search")))
            .expect("registers tool");
        registry
            .register_resource(Arc::new(TestResource::new("kit://tenants")))
            .expect("registers resource");

        assert!(registry.tool("search").is_some());
        assert!(registry.resource("kit://tenants").is_some());
        assert_eq!(registry.tools().len(), 1);
        assert_eq!(registry.resources().len(), 1);
        let debug = format!("{registry:?}");
        assert!(debug.contains("search"), "{debug}");
        assert!(debug.contains("kit://tenants"), "{debug}");
    }

    #[test]
    fn registry_rejects_empty_scopes() {
        let mut tool = TestTool::new("search");
        tool.scopes = Vec::new();
        let mut registry = McpRegistry::new();
        assert!(registry.register_tool(Arc::new(tool)).is_err());

        let mut resource = TestResource::new("kit://tenants");
        resource.scopes = Vec::new();
        assert!(registry.register_resource(Arc::new(resource)).is_err());
    }

    #[test]
    fn registry_rejects_wildcard_and_malformed_scopes() {
        for scope in ["*", "", "nodots", "tools..read", "tools read"] {
            let mut tool = TestTool::new("search");
            tool.scopes = vec![scope.to_owned()];
            let mut registry = McpRegistry::new();
            assert!(
                registry.register_tool(Arc::new(tool)).is_err(),
                "expected rejection for scope {scope:?}"
            );

            let mut resource = TestResource::new("kit://tenants");
            resource.scopes = vec![scope.to_owned()];
            assert!(
                registry.register_resource(Arc::new(resource)).is_err(),
                "expected resource rejection for scope {scope:?}"
            );
        }
    }

    #[test]
    fn registry_rejects_duplicates_and_blank_identity() {
        let mut registry = McpRegistry::new();
        registry
            .register_tool(Arc::new(TestTool::new("search")))
            .expect("registers tool");
        assert!(registry.register_tool(Arc::new(TestTool::new("search"))).is_err());
        assert!(registry.register_tool(Arc::new(TestTool::new("   "))).is_err());

        registry
            .register_resource(Arc::new(TestResource::new("kit://tenants")))
            .expect("registers resource");
        assert!(
            registry
                .register_resource(Arc::new(TestResource::new("kit://tenants")))
                .is_err()
        );
        assert!(
            registry
                .register_resource(Arc::new(TestResource::new("  ")))
                .is_err()
        );
    }

    #[test]
    fn registry_rejects_non_object_input_schema() {
        let mut tool = TestTool::new("search");
        tool.schema = json!({ "type": "string" });
        let mut registry = McpRegistry::new();
        assert!(registry.register_tool(Arc::new(tool)).is_err());
    }

    #[test]
    fn content_blocks_serialize_with_protocol_shapes() {
        let output = McpToolOutput::success(vec![
            McpContentBlock::text("hello"),
            McpContentBlock::json(json!({ "a": 1 })),
        ]);
        let value = output.to_json();
        assert_eq!(value["content"][0]["type"], "text");
        assert_eq!(value["content"][0]["text"], "hello");
        assert_eq!(value["content"][1]["type"], "json");
        assert_eq!(value["content"][1]["data"]["a"], 1);
        assert_eq!(value["isError"], false);

        let resource = McpResourceContent::text("kit://x", "text/plain", "body");
        let value = resource.to_json();
        assert_eq!(value["uri"], "kit://x");
        assert_eq!(value["mimeType"], "text/plain");
        assert_eq!(value["text"], "body");
        assert!(value.get("json").is_none());
    }
}
