//! Configuration for the MCP module.

use serde::{Deserialize, Serialize};

use crate::McpError;

/// Default Streamable HTTP endpoint path.
pub const DEFAULT_ENDPOINT_PATH: &str = "/mcp";
/// Default MCP server name advertised in `initialize`.
pub const DEFAULT_SERVER_NAME: &str = "laravel-rust-kit-mcp";
/// Default maximum accepted request body size (1 MiB).
pub const DEFAULT_MAX_BODY_BYTES: usize = 1_048_576;

/// MCP server configuration.
///
/// `allowed_origins` is empty by default: any request that carries an `Origin`
/// header is rejected until the operator lists the exact browser origins the
/// endpoint serves. There is no wildcard and no loopback bypass.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct McpConfig {
    /// Path the Streamable HTTP endpoint is registered on.
    pub endpoint_path: String,
    /// Server name advertised in `initialize`.
    pub server_name: String,
    /// Server version advertised in `initialize`.
    pub server_version: String,
    /// Exact browser origins allowed to call the endpoint.
    pub allowed_origins: Vec<String>,
    /// Maximum accepted request body size in bytes.
    pub max_body_bytes: usize,
    /// Permission required by MCP discovery and execution methods
    /// (`tools/list`, `tools/call`, `resources/list`, `resources/read`), when
    /// set. `initialize` and `ping` remain available to any authenticated API
    /// key.
    pub required_permission: Option<String>,
    /// Feature entitlement required by MCP discovery and execution methods
    /// (`tools/list`, `tools/call`, `resources/list`, `resources/read`), when
    /// set. `initialize` and `ping` remain available to any authenticated API
    /// key.
    pub required_entitlement: Option<String>,
}

impl Default for McpConfig {
    fn default() -> Self {
        Self {
            endpoint_path: DEFAULT_ENDPOINT_PATH.to_owned(),
            server_name: DEFAULT_SERVER_NAME.to_owned(),
            server_version: env!("CARGO_PKG_VERSION").to_owned(),
            allowed_origins: Vec::new(),
            max_body_bytes: DEFAULT_MAX_BODY_BYTES,
            required_permission: None,
            required_entitlement: None,
        }
    }
}

impl McpConfig {
    /// Build the default configuration.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Override the endpoint path.
    #[must_use]
    pub fn with_endpoint_path(mut self, endpoint_path: impl Into<String>) -> Self {
        self.endpoint_path = endpoint_path.into();
        self
    }

    /// Override the advertised server name.
    #[must_use]
    pub fn with_server_name(mut self, server_name: impl Into<String>) -> Self {
        self.server_name = server_name.into();
        self
    }

    /// Override the advertised server version.
    #[must_use]
    pub fn with_server_version(mut self, server_version: impl Into<String>) -> Self {
        self.server_version = server_version.into();
        self
    }

    /// Replace the exact browser origins allowed to call the endpoint.
    #[must_use]
    pub fn with_allowed_origins(
        mut self,
        allowed_origins: impl IntoIterator<Item = impl Into<String>>,
    ) -> Self {
        self.allowed_origins = allowed_origins.into_iter().map(Into::into).collect();
        self
    }

    /// Override the maximum accepted request body size.
    #[must_use]
    pub fn with_max_body_bytes(mut self, max_body_bytes: usize) -> Self {
        self.max_body_bytes = max_body_bytes;
        self
    }

    /// Require a permission on MCP discovery and execution methods
    /// (`tools/list`, `tools/call`, `resources/list`, `resources/read`);
    /// `initialize` and `ping` remain available to any authenticated API key.
    #[must_use]
    pub fn with_required_permission(mut self, permission: impl Into<String>) -> Self {
        self.required_permission = Some(permission.into());
        self
    }

    /// Require a feature entitlement on MCP discovery and execution methods
    /// (`tools/list`, `tools/call`, `resources/list`, `resources/read`);
    /// `initialize` and `ping` remain available to any authenticated API key.
    #[must_use]
    pub fn with_required_entitlement(mut self, entitlement: impl Into<String>) -> Self {
        self.required_entitlement = Some(entitlement.into());
        self
    }

    /// Validate the configuration.
    ///
    /// # Errors
    ///
    /// Returns [`McpError::Validation`] when the endpoint path is not an
    /// absolute path, when the server name or version is blank, when the body
    /// limit is zero, or when an allowed origin is malformed, blank, or a
    /// wildcard.
    pub fn validate(&self) -> Result<(), McpError> {
        if !self.endpoint_path.starts_with('/') {
            return Err(McpError::Validation(
                "endpoint_path must start with `/`".to_owned(),
            ));
        }
        if self.endpoint_path.trim().is_empty()
            || self
                .endpoint_path
                .chars()
                .any(|character| character.is_whitespace() || character.is_control())
        {
            return Err(McpError::Validation(
                "endpoint_path must be a non-empty path without whitespace".to_owned(),
            ));
        }
        if self.endpoint_path.contains(['?', '#']) {
            return Err(McpError::Validation(
                "endpoint_path must not contain a query or fragment".to_owned(),
            ));
        }
        if self.server_name.trim().is_empty() {
            return Err(McpError::Validation(
                "server_name must not be empty".to_owned(),
            ));
        }
        if self.server_version.trim().is_empty() {
            return Err(McpError::Validation(
                "server_version must not be empty".to_owned(),
            ));
        }
        if self.max_body_bytes == 0 {
            return Err(McpError::Validation(
                "max_body_bytes must be greater than zero".to_owned(),
            ));
        }
        for origin in &self.allowed_origins {
            validate_origin_entry(origin)?;
        }
        Ok(())
    }
}

fn validate_origin_entry(origin: &str) -> Result<(), McpError> {
    if origin.trim().is_empty() {
        return Err(McpError::Validation(
            "allowed_origins must not contain a blank origin".to_owned(),
        ));
    }
    if origin
        .chars()
        .any(|character| character.is_whitespace() || character.is_control())
    {
        return Err(McpError::Validation(
            "allowed_origins entries must not contain whitespace or control characters".to_owned(),
        ));
    }
    if origin.contains('*') {
        return Err(McpError::Validation(
            "allowed_origins entries must be exact origins; wildcards are not allowed".to_owned(),
        ));
    }
    if origin.contains('@') {
        return Err(McpError::Validation(
            "allowed_origins entries must not contain userinfo".to_owned(),
        ));
    }
    if origin.contains('\\') {
        return Err(McpError::Validation(
            "allowed_origins entries must not contain a backslash".to_owned(),
        ));
    }

    let lowercased = origin.to_ascii_lowercase();
    let Some(authority) = lowercased
        .strip_prefix("http://")
        .or_else(|| lowercased.strip_prefix("https://"))
    else {
        return Err(McpError::Validation(
            "allowed_origins entries must start with `http://` or `https://`".to_owned(),
        ));
    };
    if authority.contains(['/', '?', '#']) {
        return Err(McpError::Validation(
            "allowed_origins entries must be bare origins without a path, query, or fragment"
                .to_owned(),
        ));
    }

    let (host, port) = if let Some(inner) = authority.strip_prefix('[') {
        let Some((host, after)) = inner.split_once(']') else {
            return Err(McpError::Validation(
                "allowed_origins entry has an invalid IPv6 host".to_owned(),
            ));
        };
        let port = match after {
            "" => None,
            other => match other.strip_prefix(':') {
                Some(port) => Some(port),
                None => {
                    return Err(McpError::Validation(
                        "allowed_origins entry has an invalid IPv6 host".to_owned(),
                    ));
                }
            },
        };
        (format!("[{host}]"), port)
    } else if let Some((host, port)) = authority.rsplit_once(':') {
        if host.contains(':') {
            return Err(McpError::Validation(
                "allowed_origins entry has an invalid host".to_owned(),
            ));
        }
        (host.to_owned(), Some(port))
    } else {
        (authority.to_owned(), None)
    };

    if host.is_empty() || host == "[]" {
        return Err(McpError::Validation(
            "allowed_origins entries must include a host".to_owned(),
        ));
    }

    if let Some(port) = port {
        if port.is_empty() || !port.bytes().all(|byte| byte.is_ascii_digit()) {
            return Err(McpError::Validation(
                "allowed_origins entry has an invalid port".to_owned(),
            ));
        }
        match port.parse::<u16>() {
            Ok(port) if port > 0 => {}
            _ => {
                return Err(McpError::Validation(
                    "allowed_origins entry has an invalid port".to_owned(),
                ));
            }
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_deny_by_default() {
        let config = McpConfig::default();
        assert_eq!(config.endpoint_path, "/mcp");
        assert_eq!(config.server_name, "laravel-rust-kit-mcp");
        assert_eq!(config.server_version, env!("CARGO_PKG_VERSION"));
        assert!(config.allowed_origins.is_empty());
        assert_eq!(config.max_body_bytes, 1_048_576);
        assert_eq!(config.required_permission, None);
        assert_eq!(config.required_entitlement, None);
        assert!(config.validate().is_ok());
    }

    #[test]
    fn builders_replace_fields() {
        let config = McpConfig::new()
            .with_endpoint_path("/mcp/v1")
            .with_server_name("kit")
            .with_server_version("9.9.9")
            .with_allowed_origins(["https://app.example.test"])
            .with_max_body_bytes(2048)
            .with_required_permission("mcp.use")
            .with_required_entitlement("mcp");
        assert_eq!(config.endpoint_path, "/mcp/v1");
        assert_eq!(config.server_name, "kit");
        assert_eq!(config.server_version, "9.9.9");
        assert_eq!(config.allowed_origins, vec!["https://app.example.test"]);
        assert_eq!(config.max_body_bytes, 2048);
        assert_eq!(config.required_permission.as_deref(), Some("mcp.use"));
        assert_eq!(config.required_entitlement.as_deref(), Some("mcp"));
        assert!(config.validate().is_ok());
    }

    #[test]
    fn validate_rejects_structural_problems() {
        let cases = [
            McpConfig::new().with_endpoint_path("mcp"),
            McpConfig::new().with_endpoint_path(""),
            McpConfig::new().with_endpoint_path("/m cp"),
            McpConfig::new().with_endpoint_path("/mcp?x=1"),
            McpConfig::new().with_server_name("  "),
            McpConfig::new().with_server_version(""),
            McpConfig::new().with_max_body_bytes(0),
            McpConfig::new().with_allowed_origins([""]),
            McpConfig::new().with_allowed_origins(["https://app.example.test/app"]),
            McpConfig::new().with_allowed_origins(["https://app.example.test\t"]),
            McpConfig::new().with_allowed_origins(["*"]),
            McpConfig::new().with_allowed_origins(["https://*.example.test"]),
            McpConfig::new().with_allowed_origins(["ftp://app.example.test"]),
            McpConfig::new().with_allowed_origins(["app.example.test"]),
        ];
        for config in cases {
            assert!(
                config.validate().is_err(),
                "expected rejection for {config:?}"
            );
        }
    }

    #[test]
    fn config_round_trips_through_serde() {
        let config = McpConfig::new()
            .with_allowed_origins(["https://app.example.test"])
            .with_required_permission("mcp.use");
        let json = serde_json::to_value(&config).expect("serializes");
        let parsed: McpConfig = serde_json::from_value(json).expect("deserializes");
        assert_eq!(parsed, config);
    }
}
