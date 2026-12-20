//! `NotificationsServiceProvider` and [`NotificationsConfig`].

use std::sync::Arc;

use kit_core::extensions::PrivacyRegistryExt;
use kit_core::inertia::{InertiaPage, NavItemDto};
use kit_core::provider::KitCoreServiceProvider;
use kit_core::registries::{
    ModuleDescriptor, ModuleRegistryExt, NavigationRegistryExt, PageContractDef,
    PageContractRegistryExt, PermissionDef, PermissionRegistryExt,
};
use laravel::config::{Config, Env};
use laravel::container::{Container, Registrar};
use laravel::foundation::{Providers, ServiceProvider};
use serde::{Deserialize, Serialize};

use crate::channels::ExternalNotificationChannelRegistry;
use crate::dto::{NotificationsIndexPageProps, NotificationsPreferencesPageProps};
use crate::hooks::NotificationsPrivacyHook;
use crate::service::NotificationsService;

/// Canonical module identifier.
pub const MODULE_ID: &str = "notifications";
/// Permission required to view notifications and preferences.
pub const PERMISSION_READ: &str = "notifications.read";
/// Permission required to mark notifications read and update preferences.
pub const PERMISSION_MANAGE: &str = "notifications.manage";
/// Default route prefix for notification pages.
pub const DEFAULT_ROUTE_PREFIX: &str = "/notifications";
/// Default page size for notification lists.
pub const DEFAULT_PAGE_SIZE: u32 = 20;
/// Maximum page size for notification lists.
pub const MAX_PAGE_SIZE: u32 = 100;

#[cfg(feature = "postgres")]
laravel::db::migrations!(pub fn migrations = "database/migrations");

/// A configured notification category.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NotificationCategoryDef {
    /// Category key (matching `^[a-z][a-z0-9_.-]{0,63}$`).
    pub key: String,
    /// Human-readable label.
    pub label: String,
    /// Optional description shown in preferences UI.
    pub description: Option<String>,
    /// Whether the in-app channel defaults to enabled for this category.
    pub default_in_app: bool,
}

impl NotificationCategoryDef {
    /// Construct a category definition.
    #[must_use]
    pub fn new(
        key: impl Into<String>,
        label: impl Into<String>,
        description: Option<String>,
        default_in_app: bool,
    ) -> Self {
        Self {
            key: key.into(),
            label: label.into(),
            description,
            default_in_app,
        }
    }
}

/// Configuration section for the notifications module.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NotificationsConfig {
    /// Route prefix for notification Inertia routes.
    pub route_prefix: String,
    /// Default page size when no `limit` query parameter is sent.
    pub default_page_size: u32,
    /// Maximum accepted page size.
    pub max_page_size: u32,
    /// Whether created notifications are published to Reverb.
    pub broadcast_enabled: bool,
    /// UI catalog metadata for notification categories.
    ///
    /// Dispatch and preference writes validate category slugs against the
    /// canonical slug regex (`^[a-z][a-z0-9_.-]{0,63}$`) instead of requiring
    /// membership in this list; this catalog only supplies labels, descriptions,
    /// and UI defaults.
    pub categories: Vec<NotificationCategoryDef>,
}

impl Default for NotificationsConfig {
    fn default() -> Self {
        Self {
            route_prefix: DEFAULT_ROUTE_PREFIX.to_owned(),
            default_page_size: DEFAULT_PAGE_SIZE,
            max_page_size: MAX_PAGE_SIZE,
            broadcast_enabled: true,
            categories: vec![
                NotificationCategoryDef::new(
                    "system",
                    "System",
                    Some("Product and maintenance announcements.".to_owned()),
                    true,
                ),
                NotificationCategoryDef::new(
                    "account.security",
                    "Account security",
                    Some("Sign-in and security activity alerts.".to_owned()),
                    true,
                ),
                NotificationCategoryDef::new(
                    "billing",
                    "Billing",
                    Some("Invoices, payment, and subscription updates.".to_owned()),
                    true,
                ),
            ],
        }
    }
}

impl NotificationsConfig {
    /// Effective list page size for a requested limit.
    #[must_use]
    pub fn effective_page_size(&self, requested: Option<u32>) -> u32 {
        let max = self.max_page_size.max(1);
        requested.unwrap_or(self.default_page_size).clamp(1, max)
    }

    /// Find a configured category by key.
    #[must_use]
    pub fn category(&self, key: &str) -> Option<&NotificationCategoryDef> {
        self.categories.iter().find(|category| category.key == key)
    }
}

/// The `kit-notifications` service provider.
#[derive(Debug, Clone, Copy, Default)]
pub struct NotificationsServiceProvider;

impl ServiceProvider for NotificationsServiceProvider {
    fn providers(&self, providers: &mut Providers) {
        providers.add(KitCoreServiceProvider);
    }

    fn config(&self, config: &mut Config, _env: &Env) {
        config.set(NotificationsConfig::default());
    }

    fn register(&self, app: &mut Registrar) {
        let notifications_config = app.config().section::<NotificationsConfig>().clone();
        let route_prefix = notifications_config.route_prefix.clone();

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
            "View in-app notifications and notification preferences",
        ));
        app.permissions().register(PermissionDef::new(
            PERMISSION_MANAGE,
            MODULE_ID,
            "Mark notifications read and manage notification preferences",
        ));
        app.navigation().register(NavItemDto::new(
            MODULE_ID,
            MODULE_ID,
            "Notifications",
            route_prefix,
            "bell",
            Some(PERMISSION_READ.to_owned()),
            30,
        ));
        app.page_contracts().register(PageContractDef::new(
            NotificationsIndexPageProps::COMPONENT,
            "NotificationsIndexPageProps",
            MODULE_ID,
        ));
        app.page_contracts().register(PageContractDef::new(
            NotificationsPreferencesPageProps::COMPONENT,
            "NotificationsPreferencesPageProps",
            MODULE_ID,
        ));

        app.privacy()
            .register(Arc::new(NotificationsPrivacyHook::new()));
        app.instance(notifications_config.clone());
        let registry = ExternalNotificationChannelRegistry::new();
        app.instance(registry.clone());
        app.instance(NotificationsService::new(notifications_config, registry));
    }

    async fn boot(&self, app: &Container) -> laravel::Result<()> {
        let _config = app.resolve::<NotificationsConfig>().await?;
        let _service = app.resolve::<NotificationsService>().await?;
        let _registry = app.resolve::<ExternalNotificationChannelRegistry>().await?;
        Ok(())
    }
}
