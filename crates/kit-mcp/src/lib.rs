//! Zero-AI-SDK Model Context Protocol (MCP) server for `laravel-rust-kit`.
//!
//! The crate implements the server side of MCP over the Streamable HTTP
//! transport (`POST /mcp`): JSON-RPC 2.0 framing, protocol version
//! negotiation, tool and resource discovery, tool invocation, and resource
//! reads. It deliberately ships **no** model, LLM, or agent SDK dependency:
//! the host application decides what to expose, and the agent runtime on the
//! other end of the wire speaks the protocol.
//!
//! Security posture:
//!
//! * Requests are authenticated by [`kit_api::AuthenticateApiKey`], so an MCP
//!   session is always the intersection of the key's declared scopes and the
//!   owning user's live permissions. Bearer sessions never inherit session
//!   permissions and never widen.
//! * A present `Origin` header must match [`config::McpConfig::allowed_origins`]
//!   exactly. There is no loopback bypass and no wildcard: an empty allowlist
//!   rejects every browser-originated request.
//! * Tool arguments are validated against the tool's JSON Schema before the
//!   handler runs.
//! * Audit metadata and HTTP error bodies never carry raw tool arguments,
//!   bearer tokens, key hashes, or personally identifying input.

#![forbid(unsafe_code)]

pub mod config;
#[cfg(feature = "postgres")]
pub mod http;
pub mod protocol;
pub mod provider;
#[cfg(feature = "postgres")]
pub mod registry;
pub mod schema;
#[cfg(feature = "postgres")]
pub mod server;

pub use config::McpConfig;
#[cfg(feature = "postgres")]
pub use http::{
    McpOriginMiddleware, handle_mcp_method_not_allowed, handle_mcp_post, register_mcp_routes,
    validate_origin, validate_origin_headers,
};
pub use protocol::{
    DEFAULT_PROTOCOL_VERSION, FORBIDDEN, INTERNAL_ERROR, INVALID_PARAMS, INVALID_REQUEST, JsonRpcError,
    JsonRpcId, JsonRpcRequest, JsonRpcResponse, METHOD_NOT_FOUND, PARSE_ERROR, RATE_LIMITED,
    SUPPORTED_PROTOCOL_VERSIONS, UNAUTHORIZED,
};
pub use provider::{MODULE_ID, McpServiceProvider};
#[cfg(feature = "postgres")]
pub use registry::{
    McpCallContext, McpContentBlock, McpRegistry, McpResource, McpResourceContent,
    McpResourceDescriptor, McpTool, McpToolDescriptor, McpToolOutput,
};
pub use schema::validate_arguments;
#[cfg(feature = "postgres")]
pub use server::{McpDispatchResult, McpServer};

/// Shared error type for the MCP module.
///
/// Messages are written for server-side diagnostics only. HTTP handlers map
/// them to generic JSON-RPC errors so database details, key material, and tool
/// internals never reach the client.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum McpError {
    /// Registered tool, resource, or request input failed validation.
    #[error("validation error: {0}")]
    Validation(String),
    /// Credentials are missing or unusable.
    #[error("unauthorized: {0}")]
    Unauthorized(String),
    /// The caller lacks a required scope, permission, or entitlement.
    #[error("forbidden: {0}")]
    Forbidden(String),
    /// The addressed tool or resource is not registered.
    #[error("not found: {0}")]
    NotFound(String),
    /// Unexpected internal failure.
    #[error("internal error: {0}")]
    Internal(String),
}

impl McpError {
    /// Convert the error into a framework error the application can return.
    ///
    /// # Errors
    ///
    /// Never fails: the conversion is total, and only produces a
    /// `laravel::Error` value.
    pub fn into_laravel(self) -> laravel::Error {
        laravel::abort_with(laravel::http::StatusCode::INTERNAL_SERVER_ERROR, self.to_string())
    }
}

impl From<kit_api::ApiError> for McpError {
    fn from(error: kit_api::ApiError) -> Self {
        match error {
            kit_api::ApiError::Validation(message) => Self::Validation(message),
            kit_api::ApiError::Parse(message) => Self::Validation(message),
            kit_api::ApiError::Unauthorized(message) => Self::Forbidden(message),
            kit_api::ApiError::Forbidden(message) => Self::Forbidden(message),
            kit_api::ApiError::NotFound(message) => Self::NotFound(message),
            kit_api::ApiError::Conflict(message) => Self::Validation(message),
            kit_api::ApiError::RateLimited(message)
            | kit_api::ApiError::Database(message)
            | kit_api::ApiError::Internal(message)
            | kit_api::ApiError::Crypto(message) => Self::Internal(message),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn errors_never_debug_secret_material() {
        let error = McpError::Forbidden("missing scope tools.read".to_owned());
        assert_eq!(error.to_string(), "forbidden: missing scope tools.read");
        assert_eq!(
            McpError::Validation("x".to_owned()),
            McpError::Validation("x".to_owned())
        );
    }

    #[test]
    fn api_error_conversion_preserves_variant_class() {
        let converted: McpError =
            kit_api::ApiError::Validation("wildcard scope is not allowed".to_owned()).into();
        assert_eq!(
            converted,
            McpError::Validation("wildcard scope is not allowed".to_owned())
        );
        let unauthorized: McpError = kit_api::ApiError::Unauthorized("bad key".to_owned()).into();
        assert!(matches!(unauthorized, McpError::Forbidden(_)));
        for error in [
            kit_api::ApiError::RateLimited("slow down".to_owned()),
            kit_api::ApiError::Database("connection lost".to_owned()),
            kit_api::ApiError::Internal("boom".to_owned()),
        ] {
            assert!(matches!(McpError::from(error), McpError::Internal(_)));
        }
    }
}
