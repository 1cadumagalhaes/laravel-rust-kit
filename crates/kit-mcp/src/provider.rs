//! `McpServiceProvider` and module registration constants.

use kit_api::openapi::{ApiRouteSpec, HttpMethod, OpenApiResponseSpec};
use kit_api::{ApiServiceProvider, OpenApiRegistry, OpenApiRegistryExt};
use kit_core::provider::KitCoreServiceProvider;
use kit_core::registries::{ModuleDescriptor, ModuleRegistryExt};
use laravel::config::{Config, Env};
use laravel::container::{Container, Registrar};
use laravel::foundation::{Providers, ServiceProvider};
use serde_json::json;

use crate::config::McpConfig;
use crate::McpError;

/// Canonical module identifier.
pub const MODULE_ID: &str = "mcp";

/// The `kit-mcp` service provider.
///
/// Composes [`KitCoreServiceProvider`] and [`ApiServiceProvider`], registers the
/// module descriptor, the [`McpConfig`] section, an empty
/// [`McpRegistry`](crate::registry::McpRegistry), and the Streamable HTTP route
/// in the shared OpenAPI registry.
#[derive(Debug, Clone, Copy, Default)]
pub struct McpServiceProvider;

impl ServiceProvider for McpServiceProvider {
    fn providers(&self, providers: &mut Providers) {
        providers.add(KitCoreServiceProvider);
        providers.add(ApiServiceProvider);
    }

    fn config(&self, config: &mut Config, _env: &Env) {
        config.set(McpConfig::default());
    }

    fn register(&self, app: &mut Registrar) {
        let mcp_config = app.config().section::<McpConfig>().clone();

        app.modules().register(ModuleDescriptor::new(
            MODULE_ID,
            env!("CARGO_PKG_VERSION"),
            ["api"],
        ));

        #[cfg(feature = "postgres")]
        {
            app.instance(crate::registry::McpRegistry::new());
        }

        app.openapi().register(mcp_route_spec(&mcp_config.endpoint_path));
        app.instance(mcp_config);
    }

    async fn boot(&self, app: &Container) -> laravel::Result<()> {
        let mcp_config = app.config().section::<McpConfig>().clone();
        mcp_config.validate().map_err(McpError::into_laravel)?;

        let _openapi = app.resolve::<OpenApiRegistry>().await?;
        #[cfg(feature = "postgres")]
        let _registry = app.resolve::<crate::registry::McpRegistry>().await?;

        Ok(())
    }
}

/// The OpenAPI description of the MCP endpoint.
fn mcp_route_spec(endpoint_path: &str) -> ApiRouteSpec {
    ApiRouteSpec::new(HttpMethod::Post, endpoint_path)
        .with_operation_id("mcpEndpoint")
        .with_summary("MCP Streamable HTTP endpoint")
        .with_description(
            "JSON-RPC 2.0 over Streamable HTTP. Bearer API key required; a present `Origin` header must match the configured allowlist exactly.",
        )
        .with_tag(MODULE_ID)
        .with_auth(true)
        .with_response(OpenApiResponseSpec::json(
            200,
            "JSON-RPC response",
            json!({ "type": "object" }),
        ))
        .with_response(OpenApiResponseSpec::empty(202, "Notification accepted"))
        .with_response(OpenApiResponseSpec::json(
            400,
            "Invalid JSON-RPC request or params",
            json!({ "type": "object" }),
        ))
        .with_response(OpenApiResponseSpec::json(
            401,
            "Missing or invalid API key",
            json!({ "type": "object" }),
        ))
        .with_response(OpenApiResponseSpec::json(
            403,
            "Origin, scope, permission, or entitlement denied",
            json!({ "type": "object" }),
        ))
        .with_response(OpenApiResponseSpec::json(
            405,
            "Method not allowed",
            json!({ "type": "object" }),
        ))
        .with_response(OpenApiResponseSpec::json(
            413,
            "Request body too large",
            json!({ "type": "object" }),
        ))
        .with_response(OpenApiResponseSpec::json(
            429,
            "Rate limit exceeded",
            json!({ "type": "object" }),
        ))
}

#[cfg(test)]
mod tests {
    use kit_core::provider::KitCoreBootState;
    use kit_core::registries::ModuleRegistry;
    use laravel::Application;

    use super::*;

    #[tokio::test]
    async fn provider_boots_and_registers_the_module_and_route() {
        let app = Application::configure()
            .replace_env(Env::default())
            .with_providers(|providers| {
                providers.add(McpServiceProvider);
                providers.add(ApiServiceProvider);
                providers.add(KitCoreServiceProvider);
            })
            .create();

        app.boot().await.expect("mcp provider boots");

        let boot_state = app.resolve::<KitCoreBootState>().await;
        assert_eq!(boot_state.count(), 1);

        let modules = app.resolve::<ModuleRegistry>().await;
        assert!(modules.contains(MODULE_ID));
        assert!(modules.contains("api"));
        let descriptor = modules
            .modules()
            .iter()
            .find(|module| module.id == MODULE_ID)
            .expect("mcp module");
        assert_eq!(descriptor.version, env!("CARGO_PKG_VERSION"));
        assert_eq!(descriptor.depends_on, vec!["api".to_owned()]);

        let config = app.resolve::<McpConfig>().await;
        assert_eq!(config.endpoint_path, "/mcp");
        assert!(config.allowed_origins.is_empty());

        #[cfg(feature = "postgres")]
        {
            let registry = app.resolve::<crate::registry::McpRegistry>().await;
            assert!(registry.tools().is_empty());
            assert!(registry.resources().is_empty());
        }

        let openapi = app.resolve::<OpenApiRegistry>().await;
        let document = openapi.document();
        assert_eq!(document["openapi"], "3.1.0");
        let operation = &document["paths"]["/mcp"]["post"];
        assert_eq!(operation["operationId"], "mcpEndpoint");
        assert!(operation["security"].is_array(), "{operation}");
        for status in ["200", "202", "400", "401", "403", "405", "413", "429"] {
            assert!(
                operation["responses"].get(status).is_some(),
                "missing documented status {status}"
            );
        }
    }

    #[test]
    fn route_spec_documents_the_configured_path() {
        let spec = mcp_route_spec("/mcp/v1");
        assert_eq!(spec.path, "/mcp/v1");
        assert!(spec.requires_auth);
        assert_eq!(spec.method, HttpMethod::Post);
    }
}
