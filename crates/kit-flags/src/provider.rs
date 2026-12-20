//! `FlagsServiceProvider` and [`FlagsConfig`].

use kit_core::provider::KitCoreServiceProvider;
use kit_core::registries::{ModuleDescriptor, ModuleRegistryExt, PermissionDef, PermissionRegistryExt};
use laravel::config::{Config, Env};
use laravel::container::Registrar;
use laravel::foundation::{Providers, ServiceProvider};
use serde::{Deserialize, Serialize};

#[cfg(feature = "postgres")]
use crate::service::FlagsService;

/// Canonical module identifier.
pub const MODULE_ID: &str = "flags";
/// Permission required to read and evaluate flags and experiments.
pub const PERMISSION_READ: &str = "flags.read";
/// Permission required to manage flags, experiments, exposures, and outcomes.
pub const PERMISSION_MANAGE: &str = "flags.manage";
/// Default route prefix for flags API routes.
pub const DEFAULT_ROUTE_PREFIX: &str = "/api";

/// Configuration section for the flags module.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FlagsConfig {
    /// Route prefix for flags API routes.
    pub route_prefix: String,
}

impl Default for FlagsConfig {
    fn default() -> Self {
        Self {
            route_prefix: DEFAULT_ROUTE_PREFIX.to_owned(),
        }
    }
}

/// The `kit-flags` service provider.
///
/// Composes [`KitCoreServiceProvider`] and registers migrations, module
/// descriptor, permissions, [`FlagsConfig`], and [`FlagsService`].
#[derive(Debug, Clone, Default)]
pub struct FlagsServiceProvider {
    ignore_migrations: bool,
}

impl FlagsServiceProvider {
    /// Create a provider with default settings.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Skip registering the embedded migrations (useful when a host owns
    /// migration ordering or has applied the schema already).
    #[must_use]
    pub fn ignore_migrations(mut self) -> Self {
        self.ignore_migrations = true;
        self
    }
}

impl ServiceProvider for FlagsServiceProvider {
    fn providers(&self, providers: &mut Providers) {
        providers.add(KitCoreServiceProvider);
    }

    fn config(&self, config: &mut Config, _env: &Env) {
        config.set(FlagsConfig::default());
    }

    fn register(&self, app: &mut Registrar) {
        let flags_config = app.config().section::<FlagsConfig>().clone();

        #[cfg(feature = "postgres")]
        if !self.ignore_migrations {
            app.migrations().add(crate::migrations());
        }

        app.modules().register(ModuleDescriptor::new(
            MODULE_ID,
            env!("CARGO_PKG_VERSION"),
            [] as [&str; 0],
        ));
        app.permissions().register(PermissionDef::new(
            PERMISSION_READ,
            MODULE_ID,
            "Evaluate feature flags and experiment assignments",
        ));
        app.permissions().register(PermissionDef::new(
            PERMISSION_MANAGE,
            MODULE_ID,
            "Manage feature flags, experiments, exposures, and outcomes",
        ));

        app.instance(flags_config);

        #[cfg(feature = "postgres")]
        app.instance(FlagsService::new());
    }
}

#[cfg(test)]
mod tests {
    use kit_core::provider::KitCoreBootState;
    use kit_core::registries::{ModuleRegistry, PermissionRegistry};
    use laravel::Application;

    use super::*;

    #[tokio::test]
    async fn provider_registers_module_permissions_config_and_service() {
        let app = Application::configure()
            .replace_env(Env::default())
            .with_providers(|providers| {
                providers.add(FlagsServiceProvider::new());
                providers.add(KitCoreServiceProvider);
            })
            .create();

        app.boot().await.expect("flags provider boots");

        let boot_state = app.resolve::<KitCoreBootState>().await;
        assert_eq!(boot_state.count(), 1);

        let modules = app.resolve::<ModuleRegistry>().await;
        assert!(modules.contains(MODULE_ID));

        let perms = app.resolve::<PermissionRegistry>().await;
        assert!(perms.contains(PERMISSION_READ));
        assert!(perms.contains(PERMISSION_MANAGE));

        let config = app.resolve::<FlagsConfig>().await;
        assert_eq!(config.route_prefix, "/api");

        let _service = app.resolve::<FlagsService>().await;
    }
}
