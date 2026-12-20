//! `StorageServiceProvider` wiring module metadata, permissions, navigation, page contract,
//! privacy hooks, migrations, configuration, and the tenant-scoped service.

use std::sync::{Arc, Mutex, PoisonError};

use kit_core::extensions::{AuditRegistry, PrivacyRegistryExt};
use kit_core::inertia::{InertiaPage, NavItemDto};
use kit_core::provider::KitCoreServiceProvider;
use kit_core::registries::{
    ModuleDescriptor, ModuleRegistryExt, NavigationRegistryExt, PageContractDef,
    PageContractRegistryExt, PermissionDef, PermissionRegistryExt,
};
use laravel::config::{Config, Env};
use laravel::container::Registrar;
use laravel::foundation::{Providers, ServiceProvider};

use crate::config::{
    MODULE_ID, PERM_STORAGE_DELETE, PERM_STORAGE_READ, PERM_STORAGE_WRITE, StorageConfig,
    build_driver_from_env,
};
use crate::dto::StorageIndexPageProps;
use crate::shared::SharedStorageDriver;

#[cfg(feature = "postgres")]
use crate::service::{StoragePrivacyHook, StorageService};

#[cfg(feature = "postgres")]
laravel::db::migrations!(pub fn migrations = "database/migrations");

/// The `kit-storage` service provider.
#[derive(Clone, Default)]
pub struct StorageServiceProvider {
    ignore_migrations: bool,
    resolved_config: Arc<Mutex<Option<StorageConfig>>>,
    driver: Arc<Mutex<Option<SharedStorageDriver>>>,
    config_error: Arc<Mutex<Option<String>>>,
    driver_error: Arc<Mutex<Option<String>>>,
}

impl std::fmt::Debug for StorageServiceProvider {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StorageServiceProvider")
            .field("ignore_migrations", &self.ignore_migrations)
            .finish_non_exhaustive()
    }
}

impl StorageServiceProvider {
    /// Build a provider.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Do not register the storage migrations.
    #[must_use]
    pub fn ignore_migrations(mut self) -> Self {
        self.ignore_migrations = true;
        self
    }

    fn resolved_config(&self) -> StorageConfig {
        self.resolved_config
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
            .unwrap_or_default()
    }
}

fn lock_set<T>(slot: &Mutex<Option<T>>, value: Option<T>) {
    *slot.lock().unwrap_or_else(PoisonError::into_inner) = value;
}

fn lock_clone<T: Clone>(slot: &Mutex<Option<T>>) -> Option<T> {
    slot.lock().unwrap_or_else(PoisonError::into_inner).clone()
}

fn lock_string(slot: &Mutex<Option<String>>) -> Option<String> {
    slot.lock().unwrap_or_else(PoisonError::into_inner).clone()
}

const STORAGE_DRIVER_ENV_KEYS: [&str; 20] = [
    "STORAGE_DRIVER",
    "STORAGE_LOCAL_ROOT",
    "STORAGE_LOCAL_SIGNING_SECRET",
    "STORAGE_LOCAL_BASE_URL",
    "STORAGE_S3_BUCKET",
    "STORAGE_S3_REGION",
    "STORAGE_S3_ACCESS_KEY_ID",
    "STORAGE_S3_SECRET_ACCESS_KEY",
    "STORAGE_S3_PATH_STYLE",
    "STORAGE_S3_ENDPOINT",
    "STORAGE_S3_SESSION_TOKEN",
    "STORAGE_GCS_BUCKET",
    "STORAGE_GCS_ENDPOINT",
    "STORAGE_GCS_URL_STYLE",
    "STORAGE_GCS_SERVICE_ACCOUNT_JSON",
    "STORAGE_GCS_CLIENT_EMAIL",
    "STORAGE_GCS_PRIVATE_KEY",
    "STORAGE_GCS_PRIVATE_KEY_PEM",
    "STORAGE_GCS_BEARER_TOKEN",
    "STORAGE_GCS_ACCESS_TOKEN",
];

fn has_driver_env(env: &Env) -> bool {
    STORAGE_DRIVER_ENV_KEYS
        .iter()
        .any(|key| env.get::<String>(key).is_some())
}

impl ServiceProvider for StorageServiceProvider {
    fn providers(&self, providers: &mut Providers) {
        providers.add(KitCoreServiceProvider);
    }

    fn config(&self, config: &mut Config, env: &Env) {
        let (resolved, config_err) = match StorageConfig::from_env(env) {
            Ok(value) => (value, None),
            Err(error) => (StorageConfig::default(), Some(error.to_string())),
        };
        let driver = if has_driver_env(env) {
            match build_driver_from_env(env) {
                Ok(driver) => {
                    lock_set(&self.driver_error, None);
                    Some(driver)
                }
                Err(error) => {
                    lock_set(&self.driver_error, Some(error.to_string()));
                    None
                }
            }
        } else {
            lock_set(&self.driver_error, None);
            None
        };
        lock_set(&self.driver, driver);
        lock_set(&self.config_error, config_err);
        config.set(resolved.clone());
        lock_set(&self.resolved_config, Some(resolved));
    }

    fn register(&self, app: &mut Registrar) {
        let resolved = self.resolved_config();
        let route_prefix = resolved.route_prefix.clone();

        #[cfg(feature = "postgres")]
        if !self.ignore_migrations {
            app.migrations().add(migrations());
        }

        app.modules().register(ModuleDescriptor::new(
            MODULE_ID,
            env!("CARGO_PKG_VERSION"),
            [] as [&str; 0],
        ));
        app.permissions().register(PermissionDef::new(
            PERM_STORAGE_READ,
            MODULE_ID,
            "View storage objects and metadata",
        ));
        app.permissions().register(PermissionDef::new(
            PERM_STORAGE_WRITE,
            MODULE_ID,
            "Upload storage objects and mint signed upload URLs",
        ));
        app.permissions().register(PermissionDef::new(
            PERM_STORAGE_DELETE,
            MODULE_ID,
            "Delete storage objects",
        ));
        app.navigation().register(NavItemDto::new(
            MODULE_ID,
            MODULE_ID,
            "Storage",
            route_prefix,
            "hard-drive",
            Some(PERM_STORAGE_READ.to_owned()),
            50,
        ));
        app.page_contracts().register(PageContractDef::new(
            StorageIndexPageProps::COMPONENT,
            "StorageIndexPageProps",
            MODULE_ID,
        ));

        #[cfg(feature = "postgres")]
        app.privacy().register(Arc::new(StoragePrivacyHook::new()));

        app.instance(resolved);

        #[cfg(feature = "postgres")]
        {
            let driver_slot = Arc::clone(&self.driver);
            let driver_error_slot = Arc::clone(&self.driver_error);
            app.singleton(move |app| {
                let driver_slot = Arc::clone(&driver_slot);
                let driver_error_slot = Arc::clone(&driver_error_slot);
                async move {
                    let driver = lock_clone(&driver_slot).ok_or_else(|| {
                        let message = lock_string(&driver_error_slot).unwrap_or_else(|| {
                            "storage driver is not configured".to_owned()
                        });
                        laravel::Error::msg(message)
                    })?;
                    let config = app.resolve::<StorageConfig>().await?;
                    let mut service = StorageService::new(driver, (*config).clone());
                    if let Ok(audit) = app.resolve::<AuditRegistry>().await {
                        service = service.with_audit_registry((*audit).clone());
                    }
                    Ok(service)
                }
            });
        }
    }

    async fn boot(&self, app: &laravel::container::Container) -> laravel::Result<()> {
        if let Some(message) = lock_string(&self.config_error) {
            return Err(laravel::Error::msg(message));
        }
        if let Some(message) = lock_string(&self.driver_error) {
            return Err(laravel::Error::msg(message));
        }
        let _config = app.resolve::<StorageConfig>().await?;
        Ok(())
    }
}
