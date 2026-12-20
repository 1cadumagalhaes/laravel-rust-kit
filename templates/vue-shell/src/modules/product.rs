//! Product-specific providers.
//!
//! `kit-core` owns the registries every module writes into (modules, navigation,
//! permissions, page contracts, audit, privacy), so it is added here from the
//! application rather than by each module: nested provider registration
//! deduplicates by type, so the kit core boots exactly once.

use kit_core::KitCoreServiceProvider;
use kit_core::inertia::NavItemDto;
use kit_core::registries::NavigationRegistryExt;
use laravel::container::Registrar;
use laravel::foundation::{Providers, ServiceProvider};

/// The application's own providers.
#[derive(Debug, Default, Clone, Copy)]
pub struct AppProductServiceProvider;

impl ServiceProvider for AppProductServiceProvider {
    fn providers(&self, providers: &mut Providers) {
        providers.add(KitCoreServiceProvider);
        if crate::config::kit::FRONTEND == "vue" {
            providers.add(crate::modules::chat::ChatServiceProvider);
        }
        providers.add(crate::modules::projects::ProjectsServiceProvider);
    }

    fn register(&self, app: &mut Registrar) {
        app.navigation().register(NavItemDto::new(
            "analytics",
            "product",
            "Analytics",
            "/analytics",
            "bar-chart-3",
            None,
            10,
        ));
    }
}
