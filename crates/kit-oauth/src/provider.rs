//! `OAuthServiceProvider` and [`OAuthConfig`].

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
use serde::{Deserialize, Serialize};

use crate::adapter::OAuthProviderRegistry;
use crate::dto::ConnectionsSettingsPageProps;
use crate::hooks::{OAuthAuditHook, OAuthPrivacyHook};

/// Canonical module identifier.
pub const MODULE_ID: &str = "oauth";
/// Permission required to view connections.
pub const PERMISSION_READ: &str = "integrations.read";
/// Permission required to connect, refresh, or revoke accounts.
pub const PERMISSION_MANAGE: &str = "integrations.manage";
/// Default path of the connections settings page.
pub const DEFAULT_ROUTE_PREFIX: &str = "/settings/connections";
/// Default path prefix of the OAuth callback routes.
pub const DEFAULT_CALLBACK_BASE_PATH: &str = "/oauth/connections";
/// Default authorization-state lifetime (10 minutes).
pub const DEFAULT_STATE_TTL_SECS: u64 = 600;

#[cfg(feature = "postgres")]
laravel::db::migrations!(pub fn migrations = "database/migrations");

/// Configuration section for the OAuth module.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OAuthConfig {
    /// Path of the connections settings page.
    pub route_prefix: String,
    /// Path prefix of the OAuth callback routes.
    pub callback_base_path: String,
    /// Authorization-state lifetime before expiry.
    pub state_ttl_secs: u64,
    /// Absolute origins allowed as OAuth redirect targets.
    ///
    /// Fail-closed: a redirect URI is rejected with
    /// `InvalidRedirectUri`/`InvalidInput` unless its origin exactly matches one
    /// of these entries. An empty list therefore allows **no** redirect URI, so
    /// every deployment must configure its own origins explicitly.
    pub allowed_redirect_origins: Vec<String>,
}

impl Default for OAuthConfig {
    fn default() -> Self {
        Self {
            route_prefix: DEFAULT_ROUTE_PREFIX.to_owned(),
            callback_base_path: DEFAULT_CALLBACK_BASE_PATH.to_owned(),
            state_ttl_secs: DEFAULT_STATE_TTL_SECS,
            allowed_redirect_origins: Vec::new(),
        }
    }
}

impl OAuthConfig {
    /// The state lifetime clamped to the safe `60..=900` second window.
    #[must_use]
    pub fn clamped_state_ttl_secs(&self) -> u64 {
        self.state_ttl_secs.clamp(60, 900)
    }
}

/// The `kit-oauth` service provider.
///
/// Composes [`KitCoreServiceProvider`] and registers migrations, the module
/// descriptor, permissions, navigation, the page contract, the audit and
/// privacy hooks, [`OAuthProviderRegistry`], and [`OAuthConfig`].
///
/// [`OAuthConnectionService`](crate::OAuthConnectionService) is **not** bound
/// here: it needs the encryption keyring loaded from environment secrets (see
/// [`build_keyring_from_env`](crate::build_keyring_from_env)) and the host's
/// provider adapters. Host applications bind it before serving routes
/// registered by [`register_web_routes`](crate::register_web_routes).
#[derive(Debug, Clone, Copy, Default)]
pub struct OAuthServiceProvider;

impl ServiceProvider for OAuthServiceProvider {
    fn providers(&self, providers: &mut Providers) {
        providers.add(KitCoreServiceProvider);
    }

    fn config(&self, config: &mut Config, _env: &Env) {
        config.set(OAuthConfig::default());
    }

    fn register(&self, app: &mut Registrar) {
        let oauth_config = app.config().section::<OAuthConfig>().clone();
        let route_prefix = oauth_config.route_prefix.clone();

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
            "View connected external accounts",
        ));
        app.permissions().register(PermissionDef::new(
            PERMISSION_MANAGE,
            MODULE_ID,
            "Connect, refresh, and revoke external accounts",
        ));
        app.navigation().register(NavItemDto::new(
            "oauth.connections",
            MODULE_ID,
            "Connections",
            route_prefix,
            "link",
            Some(PERMISSION_READ.to_owned()),
            120,
        ));
        app.page_contracts().register(PageContractDef::new(
            ConnectionsSettingsPageProps::COMPONENT,
            "ConnectionsSettingsPageProps",
            MODULE_ID,
        ));

        app.audit().register(Arc::new(OAuthAuditHook::new()));
        app.privacy().register(Arc::new(OAuthPrivacyHook::new()));
        app.instance(OAuthProviderRegistry::new());
        app.instance(oauth_config);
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
    use laravel::Application;
    use serde_json::json;

    use super::*;

    #[tokio::test]
    async fn provider_boots_registers_contracts_and_deduplicates_kit_core() {
        let app = Application::configure()
            .replace_env(Env::default())
            .with_providers(|providers| {
                providers.add(OAuthServiceProvider);
                providers.add(KitCoreServiceProvider);
            })
            .create();

        app.boot().await.expect("oauth provider boots");

        let boot_state = app.resolve::<KitCoreBootState>().await;
        assert_eq!(boot_state.count(), 1);

        let modules = app.resolve::<ModuleRegistry>().await;
        assert!(modules.contains(MODULE_ID));
        assert_eq!(
            modules.ids(),
            vec![MODULE_ID.to_owned()],
            "kit-core must not be registered twice"
        );

        let perms = app.resolve::<PermissionRegistry>().await;
        assert!(perms.contains(PERMISSION_READ));
        assert!(perms.contains(PERMISSION_MANAGE));

        let nav = app.resolve::<NavigationRegistry>().await;
        assert!(nav.visible_for(&ActorContext::anonymous()).is_empty());
        let reader = ActorContext::authenticated(UserId::new(), "Ada", "ada@example.test")
            .with_permissions([PERMISSION_READ]);
        let visible = nav.visible_for(&reader);
        assert_eq!(visible.len(), 1);
        assert_eq!(visible[0].id, "oauth.connections");
        assert_eq!(visible[0].module_id, MODULE_ID);
        assert_eq!(visible[0].href, DEFAULT_ROUTE_PREFIX);
        assert_eq!(visible[0].icon, "link");
        assert_eq!(visible[0].order, 120);
        assert_eq!(
            visible[0].required_permission.as_deref(),
            Some(PERMISSION_READ)
        );

        let pages = app.resolve::<PageContractRegistry>().await;
        let contract = pages
            .component("Settings/Connections")
            .expect("connections contract");
        assert_eq!(contract.rust_type, "ConnectionsSettingsPageProps");
        assert_eq!(contract.module_id, MODULE_ID);

        let audit = app.resolve::<AuditRegistry>().await;
        assert_eq!(audit.hooks()[0].name(), MODULE_ID);
        let event = AuditEvent::new("oauth.test", json!({ "ok": true }));
        audit.dispatch(&event).await.expect("audit dispatch");

        let privacy = app.resolve::<PrivacyRegistry>().await;
        assert_eq!(privacy.hooks()[0].module_id(), MODULE_ID);

        let registry = app.resolve::<OAuthProviderRegistry>().await;
        assert!(registry.is_empty());

        let config = app.resolve::<OAuthConfig>().await;
        assert_eq!(config.route_prefix, DEFAULT_ROUTE_PREFIX);
        assert_eq!(config.callback_base_path, DEFAULT_CALLBACK_BASE_PATH);
        assert_eq!(config.state_ttl_secs, DEFAULT_STATE_TTL_SECS);
        assert!(config.allowed_redirect_origins.is_empty());
        assert_eq!(config.clamped_state_ttl_secs(), 600);
        assert_eq!(
            OAuthConfig {
                state_ttl_secs: 5,
                ..OAuthConfig::default()
            }
            .clamped_state_ttl_secs(),
            60
        );
        assert_eq!(
            OAuthConfig {
                state_ttl_secs: 100_000,
                ..OAuthConfig::default()
            }
            .clamped_state_ttl_secs(),
            900
        );
    }

    #[tokio::test]
    async fn oauth_audit_hook_records_events() {
        let hook = OAuthAuditHook::new();
        let event = AuditEvent::new(
            "oauth.connection.connected",
            json!({ "provider": "github" }),
        );
        kit_core::extensions::AuditHook::record(&hook, &event)
            .await
            .expect("record");
        assert_eq!(hook.recorded(), vec![event]);
    }
}
