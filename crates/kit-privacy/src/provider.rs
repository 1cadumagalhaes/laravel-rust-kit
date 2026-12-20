//! `PrivacyServiceProvider` and module wiring.

use std::sync::{Arc, Mutex, PoisonError};

use kit_core::extensions::PrivacyRegistryExt;
use kit_core::InertiaPage;
use kit_core::inertia::NavItemDto;
use kit_core::provider::KitCoreServiceProvider;
use kit_core::registries::{
    ModuleDescriptor, ModuleRegistryExt, NavigationRegistryExt, PageContractDef,
    PageContractRegistryExt, PermissionDef, PermissionRegistryExt,
};
use laravel::config::{Config, Env};
use laravel::container::{Container, Registrar};
use laravel::foundation::{Providers, ServiceProvider};

use crate::config::{
    MODULE_ID, PERM_PRIVACY_CONSENT, PERM_PRIVACY_DELETE, PERM_PRIVACY_EXPORT, PERM_PRIVACY_READ,
    PrivacyConfig,
};
use crate::dto::PrivacySettingsPageProps;
#[cfg(feature = "postgres")]
use crate::service::PrivacyModuleHook;

/// Navigation entry id for the privacy settings page.
pub const NAV_PRIVACY_SETTINGS: &str = "privacy.settings";

#[cfg(feature = "postgres")]
laravel::db::migrations!(pub fn migrations = "database/migrations");

/// The `kit-privacy` service provider.
///
/// Composes [`KitCoreServiceProvider`] and registers migrations, the module
/// descriptor, the four privacy permissions, the navigation entry, the
/// `Settings/Privacy` page contract, [`PrivacyModuleHook`], and
/// [`PrivacyConfig`].
///
/// The provider deliberately does not bind
/// [`PrivacyService`](crate::PrivacyService): building it requires a storage
/// driver, a sole-owner guard, and the audit/privacy registries, which belong
/// to the host application.
#[derive(Debug, Clone, Default)]
pub struct PrivacyServiceProvider {
    config_error: Arc<Mutex<Option<String>>>,
    resolved_config: Arc<Mutex<Option<PrivacyConfig>>>,
}

impl PrivacyServiceProvider {
    /// Build a provider that reads `PRIVACY_*` settings from the environment.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    fn resolved_config(&self) -> PrivacyConfig {
        self.resolved_config
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
            .unwrap_or_default()
    }
}

impl ServiceProvider for PrivacyServiceProvider {
    fn providers(&self, providers: &mut Providers) {
        providers.add(KitCoreServiceProvider);
    }

    fn config(&self, config: &mut Config, env: &Env) {
        let (resolved, config_error) = match PrivacyConfig::from_env(env) {
            Ok(value) => (value, None),
            Err(error) => (PrivacyConfig::default(), Some(error.to_string())),
        };
        *self
            .config_error
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = config_error;
        *self
            .resolved_config
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(resolved.clone());
        config.set(resolved);
    }

    async fn boot(&self, _app: &Container) -> laravel::Result<()> {
        if let Some(message) = self
            .config_error
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
        {
            return Err(laravel::Error::msg(message));
        }
        Ok(())
    }

    fn register(&self, app: &mut Registrar) {
        let privacy_config = self.resolved_config();
        let route_prefix = privacy_config.route_prefix.clone();

        #[cfg(feature = "postgres")]
        app.migrations().add(migrations());

        app.modules().register(ModuleDescriptor::new(
            MODULE_ID,
            env!("CARGO_PKG_VERSION"),
            [] as [&str; 0],
        ));
        app.permissions().register(PermissionDef::new(
            PERM_PRIVACY_READ,
            MODULE_ID,
            "View privacy settings, export history, deletion history, and consents",
        ));
        app.permissions().register(PermissionDef::new(
            PERM_PRIVACY_EXPORT,
            MODULE_ID,
            "Request a data export and download it",
        ));
        app.permissions().register(PermissionDef::new(
            PERM_PRIVACY_DELETE,
            MODULE_ID,
            "Request account deletion or anonymization",
        ));
        app.permissions().register(PermissionDef::new(
            PERM_PRIVACY_CONSENT,
            MODULE_ID,
            "Grant and withdraw consent",
        ));
        app.navigation().register(NavItemDto::new(
            NAV_PRIVACY_SETTINGS,
            MODULE_ID,
            "Privacy",
            route_prefix,
            "shield-check",
            Some(PERM_PRIVACY_READ.to_owned()),
            120,
        ));
        app.page_contracts().register(PageContractDef::new(
            PrivacySettingsPageProps::COMPONENT,
            "PrivacySettingsPageProps",
            MODULE_ID,
        ));

        #[cfg(feature = "postgres")]
        app.privacy().register(Arc::new(PrivacyModuleHook::new()));
        app.instance(privacy_config);
    }
}

#[cfg(test)]
mod tests {
    #[cfg(feature = "postgres")]
    use kit_core::extensions::PrivacyRegistry;
    use kit_core::provider::KitCoreBootState;
    use kit_core::registries::{
        ModuleRegistry, NavigationRegistry, PageContractRegistry, PermissionRegistry,
    };
    use kit_core::tenancy::{ActorContext, UserId};
    use laravel::Application;

    use super::*;
    use crate::config::PRIVACY_PERMISSIONS;

    #[tokio::test]
    async fn provider_boots_registers_contracts_and_deduplicates_kit_core() {
        let app = Application::configure()
            .replace_env(Env::default())
            .with_providers(|providers| {
                providers.add(PrivacyServiceProvider::default());
                providers.add(KitCoreServiceProvider);
            })
            .create();

        app.boot().await.expect("privacy provider boots");

        let boot_state = app.resolve::<KitCoreBootState>().await;
        assert_eq!(boot_state.count(), 1);

        let modules = app.resolve::<ModuleRegistry>().await;
        assert!(modules.contains(MODULE_ID));

        let perms = app.resolve::<PermissionRegistry>().await;
        for permission in PRIVACY_PERMISSIONS {
            assert!(perms.contains(permission), "{permission}");
        }

        let nav = app.resolve::<NavigationRegistry>().await;
        let anon = ActorContext::anonymous();
        assert!(nav.visible_for(&anon).is_empty());
        let reader = ActorContext::authenticated(UserId::new(), "Ada", "ada@example.test")
            .with_permissions([PERM_PRIVACY_READ]);
        let visible = nav.visible_for(&reader);
        assert_eq!(visible.len(), 1);
        assert_eq!(visible[0].id, NAV_PRIVACY_SETTINGS);
        assert_eq!(visible[0].href, "/settings/privacy");
        assert_eq!(visible[0].icon, "shield-check");
        assert_eq!(visible[0].order, 120);
        assert_eq!(
            visible[0].required_permission.as_deref(),
            Some(PERM_PRIVACY_READ)
        );

        let pages = app.resolve::<PageContractRegistry>().await;
        let contract = pages
            .component(PrivacySettingsPageProps::COMPONENT)
            .expect("privacy settings contract");
        assert_eq!(contract.rust_type, "PrivacySettingsPageProps");
        assert_eq!(contract.module_id, MODULE_ID);

        #[cfg(feature = "postgres")]
        {
            let privacy = app.resolve::<PrivacyRegistry>().await;
            assert_eq!(privacy.hooks().len(), 1);
            assert_eq!(privacy.hooks()[0].module_id(), MODULE_ID);
        }

        let config = app.resolve::<PrivacyConfig>().await;
        assert_eq!(config.route_prefix, "/settings/privacy");
        assert!(config.allow_self_deletion);
    }

    #[tokio::test]
    async fn provider_reads_env_and_fails_boot_closed_on_invalid_config() {
        let app = Application::configure()
            .replace_env(Env::from_iter([
                ("PRIVACY_ROUTE_PREFIX", "/account/privacy"),
                ("PRIVACY_EXPORT_URL_TTL_SECS", "120"),
                ("PRIVACY_EXPORT_RETENTION_SECS", "600"),
                ("PRIVACY_ALLOW_SELF_DELETION", "false"),
            ]))
            .with_providers(|providers| {
                providers.add(PrivacyServiceProvider::default());
            })
            .create();
        app.boot().await.expect("valid env boots");
        let config = app.resolve::<PrivacyConfig>().await;
        assert_eq!(config.route_prefix, "/account/privacy");
        assert_eq!(config.export_url_ttl_secs, 120);
        assert_eq!(config.export_retention_secs, 600);
        assert!(!config.allow_self_deletion);

        let broken = Application::configure()
            .replace_env(Env::from_iter([("PRIVACY_ALLOW_SELF_DELETION", "maybe")]))
            .with_providers(|providers| {
                providers.add(PrivacyServiceProvider::default());
            })
            .create();
        let error = broken
            .boot()
            .await
            .expect_err("invalid config must fail closed");
        assert!(
            error.to_string().contains("PRIVACY_ALLOW_SELF_DELETION"),
            "{error}"
        );
    }
}
