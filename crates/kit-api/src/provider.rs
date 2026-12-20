//! `ApiServiceProvider`, [`ApiConfig`], and module registration constants.

use std::sync::Arc;

use kit_core::extensions::{AuditRegistryExt, PrivacyRegistryExt};
use kit_core::inertia::{InertiaPage, NavItemDto};
use kit_core::provider::KitCoreServiceProvider;
use kit_core::registries::{
    ModuleDescriptor, ModuleRegistryExt, NavigationRegistryExt, PageContractDef,
    PageContractRegistryExt, PermissionDef, PermissionRegistryExt,
};
use laravel::config::{Config, Env};
use laravel::container::Registrar;
use laravel::foundation::{Providers, ServiceProvider};

use crate::dto::ApiKeysPageProps;
use crate::hooks::{ApiAuditHook, ApiPrivacyHook};
use crate::openapi::{
    ApiRouteSpec, HttpMethod, OpenApiInfo, OpenApiRegistryExt, OpenApiResponseSpec,
};
use crate::service::ApiConfig;

/// Canonical module identifier.
pub const MODULE_ID: &str = "api";
/// Permission required to view API keys.
pub const PERMISSION_READ: &str = "api_keys.read";
/// Permission required to create and revoke API keys.
pub const PERMISSION_MANAGE: &str = "api_keys.manage";
/// Navigation item identifier.
pub const NAV_ITEM_ID: &str = "api.keys";
/// Settings route for API key management.
pub const NAV_HREF: &str = "/settings/api-keys";

#[cfg(feature = "postgres")]
laravel::db::migrations!(pub fn migrations = "database/migrations");

/// The `kit-api` service provider.
///
/// Composes [`KitCoreServiceProvider`] and registers migrations, module
/// descriptor, permissions, navigation, page contract, audit/privacy hooks,
/// [`OpenApiRegistry`], and [`ApiConfig`].
#[derive(Debug, Clone, Copy, Default)]
pub struct ApiServiceProvider;

impl ServiceProvider for ApiServiceProvider {
    fn providers(&self, providers: &mut Providers) {
        providers.add(KitCoreServiceProvider);
    }

    fn config(&self, config: &mut Config, _env: &Env) {
        config.set(ApiConfig::default());
    }

    fn register(&self, app: &mut Registrar) {
        let api_config = app.config().section::<ApiConfig>().clone();

        #[cfg(feature = "postgres")]
        app.migrations().add(migrations());

        app.modules().register(ModuleDescriptor::new(
            MODULE_ID,
            env!("CARGO_PKG_VERSION"),
            [] as [&str; 0],
        ));
        app.permissions().register(PermissionDef::new(
            PERMISSION_READ,
            MODULE_ID,
            "View API keys",
        ));
        app.permissions().register(PermissionDef::new(
            PERMISSION_MANAGE,
            MODULE_ID,
            "Create and revoke API keys",
        ));
        app.navigation().register(NavItemDto::new(
            NAV_ITEM_ID,
            MODULE_ID,
            "API Keys",
            NAV_HREF,
            "key",
            Some(PERMISSION_READ.to_owned()),
            55,
        ));
        app.page_contracts().register(PageContractDef::new(
            ApiKeysPageProps::COMPONENT,
            "ApiKeysPageProps",
            MODULE_ID,
        ));

        app.audit().register(Arc::new(ApiAuditHook::new()));
        app.privacy().register(Arc::new(ApiPrivacyHook::new()));

        let openapi = app.openapi();
        openapi.set_info(OpenApiInfo::new(
            api_config.api_title.clone(),
            api_config.api_version.clone(),
        ));
        openapi.register(
            ApiRouteSpec::new(HttpMethod::Get, "/api/openapi.json")
                .with_operation_id("openapiDocument")
                .with_summary("OpenAPI document")
                .with_response(OpenApiResponseSpec::json(
                    200,
                    "OpenAPI 3.1 document",
                    serde_json::json!({ "type": "object" }),
                )),
        );
        app.instance(api_config);
    }
}

#[cfg(test)]
mod tests {
    use kit_core::extensions::{AuditEvent, AuditRegistry, PrivacyRegistry};
    use kit_core::provider::KitCoreBootState;
    use kit_core::registries::{
        ModuleRegistry, NavigationRegistry, PageContractRegistry, PermissionRegistry,
    };
    use kit_core::tenancy::{ActorContext, UserId};

    use crate::key::ApiKeyEnvironment;
    use crate::openapi::OpenApiRegistry;
    use laravel::Application;
    use serde_json::json;

    use super::*;

    #[tokio::test]
    async fn provider_boots_registers_contracts_and_deduplicates_kit_core() {
        let app = Application::configure()
            .replace_env(Env::default())
            .with_providers(|providers| {
                providers.add(ApiServiceProvider);
                providers.add(KitCoreServiceProvider);
            })
            .create();

        app.boot().await.expect("api provider boots");

        let boot_state = app.resolve::<KitCoreBootState>().await;
        assert_eq!(boot_state.count(), 1);

        let modules = app.resolve::<ModuleRegistry>().await;
        assert!(modules.contains(MODULE_ID));

        let perms = app.resolve::<PermissionRegistry>().await;
        assert!(perms.contains(PERMISSION_READ));
        assert!(perms.contains(PERMISSION_MANAGE));

        let nav = app.resolve::<NavigationRegistry>().await;
        let anon = ActorContext::anonymous();
        assert!(nav.visible_for(&anon).is_empty());
        let reader = ActorContext::authenticated(UserId::new(), "Ada", "ada@example.test")
            .with_permissions([PERMISSION_READ]);
        let visible = nav.visible_for(&reader);
        assert_eq!(visible.len(), 1);
        assert_eq!(visible[0].id, NAV_ITEM_ID);
        assert_eq!(visible[0].module_id, MODULE_ID);
        assert_eq!(visible[0].href, NAV_HREF);
        assert_eq!(visible[0].icon, "key");
        assert_eq!(visible[0].order, 55);
        assert_eq!(
            visible[0].required_permission.as_deref(),
            Some(PERMISSION_READ)
        );

        let pages = app.resolve::<PageContractRegistry>().await;
        let contract = pages
            .component("Settings/ApiKeys")
            .expect("api keys page contract");
        assert_eq!(contract.rust_type, "ApiKeysPageProps");
        assert_eq!(contract.module_id, MODULE_ID);

        let audit = app.resolve::<AuditRegistry>().await;
        assert_eq!(audit.hooks().len(), 1);
        assert_eq!(audit.hooks()[0].name(), MODULE_ID);
        let event = AuditEvent::new("api_key.created", json!({ "keyId": "k1" }));
        audit.dispatch(&event).await.expect("audit dispatch");

        let privacy = app.resolve::<PrivacyRegistry>().await;
        assert_eq!(privacy.hooks().len(), 1);
        assert_eq!(privacy.hooks()[0].module_id(), MODULE_ID);

        let config = app.resolve::<ApiConfig>().await;
        assert_eq!(config.default_environment, ApiKeyEnvironment::Test);
        assert_eq!(config.permission_guard, "web");
        assert_eq!(config.api_title, "API");
        assert_eq!(config.api_version, "1.0.0");
        assert_eq!(config.last_used_throttle_secs, 60);
        assert_eq!(config.rate_limit.default_key_limit, 60);
        assert_eq!(config.rate_limit.max_key_limit, 600);
        assert_eq!(config.rate_limit.account_limit, 300);
        assert_eq!(config.rate_limit.window_secs, 60);

        let openapi = app.resolve::<OpenApiRegistry>().await;
        assert_eq!(openapi.routes().len(), 1);
        let document = openapi.document();
        assert_eq!(document["openapi"], "3.1.0");
        assert_eq!(document["info"]["title"], "API");
        assert_eq!(document["info"]["version"], "1.0.0");
        assert!(
            document["paths"]["/api/openapi.json"]["get"]
                .get("responses")
                .is_some()
        );
        assert!(
            document["paths"]["/api/openapi.json"]["get"]
                .get("security")
                .is_none()
        );
    }
}
