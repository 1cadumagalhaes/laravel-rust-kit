//! JSON-RPC 2.0 framing and MCP protocol constants.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::McpError;

/// MCP protocol versions this server can negotiate, newest first.
pub const SUPPORTED_PROTOCOL_VERSIONS: [&str; 3] = ["2025-06-18", "2025-03-26", "2024-11-05"];

/// Protocol version used when the client asks for an unknown version.
pub const DEFAULT_PROTOCOL_VERSION: &str = "2025-06-18";

/// JSON-RPC 2.0 parse error.
pub const PARSE_ERROR: i32 = -32700;
/// JSON-RPC 2.0 invalid request error.
pub const INVALID_REQUEST: i32 = -32600;
/// JSON-RPC 2.0 unknown method error.
pub const METHOD_NOT_FOUND: i32 = -32601;
/// JSON-RPC 2.0 invalid params error.
pub const INVALID_PARAMS: i32 = -32602;
/// JSON-RPC 2.0 internal error.
pub const INTERNAL_ERROR: i32 = -32603;
/// Missing or unusable bearer credentials.
pub const UNAUTHORIZED: i32 = -32001;
/// Caller lacks the scope, permission, or entitlement the request needs.
pub const FORBIDDEN: i32 = -32003;
/// Caller exceeded its rate limit.
pub const RATE_LIMITED: i32 = -32029;

/// A JSON-RPC request identifier.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum JsonRpcId {
    /// A string identifier.
    String(String),
    /// An integer identifier.
    Number(i64),
    /// The JSON `null` identifier.
    Null,
}

impl JsonRpcId {
    /// Render the identifier without exposing any other request state.
    #[must_use]
    pub fn render(&self) -> String {
        match self {
            Self::String(value) => value.clone(),
            Self::Number(value) => value.to_string(),
            Self::Null => "null".to_owned(),
        }
    }
}

/// A JSON-RPC 2.0 request or notification.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct JsonRpcRequest {
    /// Protocol marker; must be `"2.0"`.
    pub jsonrpc: String,
    /// Request identifier. `None` marks a notification.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<JsonRpcId>,
    /// Method name, such as `tools/call`.
    pub method: String,
    /// Method parameters.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub params: Option<Value>,
}

impl JsonRpcRequest {
    /// Whether the request is a notification (no `id`, no response expected).
    #[must_use]
    pub fn is_notification(&self) -> bool {
        self.id.is_none()
    }

    /// Validate the JSON-RPC envelope.
    ///
    /// # Errors
    ///
    /// Returns [`McpError::Validation`] when `jsonrpc` is not exactly `"2.0"`
    /// or when the method name is empty.
    pub fn validate(&self) -> Result<(), McpError> {
        if self.jsonrpc != "2.0" {
            return Err(McpError::Validation(
                "jsonrpc must be \"2.0\"".to_owned(),
            ));
        }
        if self.method.trim().is_empty() {
            return Err(McpError::Validation("method must not be empty".to_owned()));
        }
        Ok(())
    }
}

/// A JSON-RPC 2.0 error object.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct JsonRpcError {
    /// Numeric error code.
    pub code: i32,
    /// Short, non-sensitive message.
    pub message: String,
    /// Optional additional data.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<Value>,
}

/// A JSON-RPC 2.0 response.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct JsonRpcResponse {
    /// Protocol marker, always `"2.0"`.
    pub jsonrpc: String,
    /// Identifier echoed from the request.
    pub id: JsonRpcId,
    /// Success payload.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    /// Error payload.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<JsonRpcError>,
}

impl JsonRpcResponse {
    /// Build a successful response.
    #[must_use]
    pub fn success(id: JsonRpcId, result: Value) -> Self {
        Self {
            jsonrpc: "2.0".to_owned(),
            id,
            result: Some(result),
            error: None,
        }
    }

    /// Build an error response.
    #[must_use]
    pub fn error(id: JsonRpcId, code: i32, message: impl Into<String>, data: Option<Value>) -> Self {
        Self {
            jsonrpc: "2.0".to_owned(),
            id,
            result: None,
            error: Some(JsonRpcError {
                code,
                message: message.into(),
                data,
            }),
        }
    }

    /// The error code, when the response is an error.
    #[must_use]
    pub fn error_code(&self) -> Option<i32> {
        self.error.as_ref().map(|error| error.code)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn identifiers_round_trip_through_untagged_serde() {
        for (raw, expected) in [
            (json!("abc"), JsonRpcId::String("abc".to_owned())),
            (json!(7), JsonRpcId::Number(7)),
            (json!(null), JsonRpcId::Null),
        ] {
            let parsed: JsonRpcId = serde_json::from_value(raw.clone()).expect("valid id");
            assert_eq!(parsed, expected);
            assert_eq!(serde_json::to_value(&parsed).expect("serializes"), raw);
        }
    }

    #[test]
    fn notification_is_the_absence_of_an_id() {
        let notification: JsonRpcRequest =
            serde_json::from_value(json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }))
                .expect("valid notification");
        assert!(notification.is_notification());
        assert!(notification.validate().is_ok());

        let request: JsonRpcRequest =
            serde_json::from_value(json!({ "jsonrpc": "2.0", "id": 1, "method": "ping" }))
                .expect("valid request");
        assert!(!request.is_notification());
    }

    #[test]
    fn envelope_validation_rejects_wrong_version_and_empty_method() {
        let wrong_version = JsonRpcRequest {
            jsonrpc: "1.0".to_owned(),
            id: Some(JsonRpcId::Number(1)),
            method: "ping".to_owned(),
            params: None,
        };
        assert!(wrong_version.validate().is_err());

        let empty_method = JsonRpcRequest {
            jsonrpc: "2.0".to_owned(),
            id: Some(JsonRpcId::Number(1)),
            method: "   ".to_owned(),
            params: None,
        };
        assert!(empty_method.validate().is_err());
    }

    #[test]
    fn responses_omit_the_unused_half_of_the_envelope() {
        let success = JsonRpcResponse::success(JsonRpcId::Number(1), json!({}));
        let value = serde_json::to_value(&success).expect("serializes");
        assert!(value.get("error").is_none());
        assert_eq!(value["jsonrpc"], "2.0");
        assert_eq!(success.error_code(), None);

        let error = JsonRpcResponse::error(JsonRpcId::Number(2), METHOD_NOT_FOUND, "unknown method", None);
        let value = serde_json::to_value(&error).expect("serializes");
        assert!(value.get("result").is_none());
        assert_eq!(error.error_code(), Some(METHOD_NOT_FOUND));
    }

    #[test]
    fn identifier_rendering_is_stable() {
        assert_eq!(JsonRpcId::Number(3).render(), "3");
        assert_eq!(JsonRpcId::Null.render(), "null");
        assert_eq!(JsonRpcId::String("a".to_owned()).render(), "a");
    }
}
