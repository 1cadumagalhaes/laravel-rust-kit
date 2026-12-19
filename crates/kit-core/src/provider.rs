//! `KitCoreServiceProvider`: the foundation every kit module composes.
//!
//! Modules add this provider from their own `providers()` hook. `Providers::expand`
//! keeps a single instance per provider type, so registering it from two modules
//! still binds the registries and boots the foundation once per application.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use laravel::container::{Container, Registrar};
use laravel::foundation::{Providers, ServiceProvider};

use crate::extensions::{AuditRegistry, AuditRegistryExt, PrivacyRegistry, PrivacyRegistryExt};
use crate::registries::{
    ModuleRegistry, ModuleRegistryExt, NavigationRegistry, NavigationRegistryExt,
    PageContractRegistry, PageContractRegistryExt, PermissionRegistry, PermissionRegistryExt,
};

/// Process-wide count of `KitCoreServiceProvider` boots.
///
/// Because every test builds its own application and tests run in parallel,
/// [`KitCoreBootState`] is the authoritative per-application count. The
/// process-wide count only answers "did this provider boot at least once?".
static PROCESS_BOOT_COUNT: AtomicUsize = AtomicUsize::new(0);

/// How many times `KitCoreServiceProvider` has booted in this process.
#[must_use]
pub fn kit_core_boot_count() -> usize {
    PROCESS_BOOT_COUNT.load(Ordering::SeqCst)
}

/// The per-application boot counter of `KitCoreServiceProvider`.
///
/// Registered in the container by [`KitCoreServiceProvider::register`], so it
/// is built once per application and never shared across applications.
#[derive(Debug, Clone, Default)]
pub struct KitCoreBootState(Arc<AtomicUsize>);

impl KitCoreBootState {
    /// How many times the provider booted for this application.
    #[must_use]
    pub fn count(&self) -> usize {
        self.0.load(Ordering::SeqCst)
    }

    /// Reset this application's counter.
    pub fn reset(&self) {
        self.0.store(0, Ordering::SeqCst);
    }

    fn increment(&self) {
        self.0.fetch_add(1, Ordering::SeqCst);
    }
}

/// The foundation provider, composed by every kit module through
/// [`ServiceProvider::providers`].
#[derive(Debug, Default, Clone, Copy)]
pub struct KitCoreServiceProvider;

impl ServiceProvider for KitCoreServiceProvider {
    fn providers(&self, _providers: &mut Providers) {}

    fn register(&self, app: &mut Registrar) {
        app.instance(KitCoreBootState::default());

        // Touch every builder so registries are bound even when no module
        // registers into them.
        app.modules();
        app.navigation();
        app.permissions();
        app.page_contracts();
        app.audit();
        app.privacy();
    }

    async fn boot(&self, app: &Container) -> laravel::Result<()> {
        if let Ok(state) = app.resolve::<KitCoreBootState>().await {
            state.increment();
        }
        PROCESS_BOOT_COUNT.fetch_add(1, Ordering::SeqCst);

        let modules = app.resolve::<ModuleRegistry>().await?;
        modules.validate()?;

        // Resolve the rest so a missing container binding fails at boot rather
        // than on the first request.
        let _navigation = app.resolve::<NavigationRegistry>().await?;
        let _permissions = app.resolve::<PermissionRegistry>().await?;
        let _page_contracts = app.resolve::<PageContractRegistry>().await?;
        let _audit = app.resolve::<AuditRegistry>().await?;
        let _privacy = app.resolve::<PrivacyRegistry>().await?;

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use laravel::Application;
    use laravel::config::Env;

    use super::*;

    struct FirstModuleProvider;

    impl ServiceProvider for FirstModuleProvider {
        fn providers(&self, providers: &mut Providers) {
            providers.add(KitCoreServiceProvider);
        }
    }

    struct SecondModuleProvider;

    impl ServiceProvider for SecondModuleProvider {
        fn providers(&self, providers: &mut Providers) {
            providers.add(KitCoreServiceProvider);
        }
    }

    #[tokio::test]
    async fn nested_kit_core_providers_boot_once_per_application() {
        let app = Application::configure()
            .replace_env(Env::default())
            .with_providers(|providers| {
                providers.add(FirstModuleProvider);
                providers.add(SecondModuleProvider);
            })
            .create();

        let before = kit_core_boot_count();
        app.boot().await.expect("the application boots");

        let names: Vec<&'static str> = app.providers().names().collect();
        let kit_core_entries = names
            .iter()
            .filter(|name| name.ends_with("KitCoreServiceProvider"))
            .count();
        assert_eq!(
            kit_core_entries, 1,
            "Providers::expand must deduplicate nested providers by TypeId: {names:?}"
        );

        let state = app.resolve::<KitCoreBootState>().await;
        assert_eq!(state.count(), 1, "the foundation boots once per application");
        assert!(kit_core_boot_count() > before);

        state.reset();
        assert_eq!(state.count(), 0);
    }

    #[tokio::test]
    async fn boot_rejects_a_module_dependency_cycle() {
        use crate::registries::ModuleDescriptor;

        struct CyclicProvider;

        impl ServiceProvider for CyclicProvider {
            fn providers(&self, providers: &mut Providers) {
                providers.add(KitCoreServiceProvider);
            }

            fn register(&self, app: &mut Registrar) {
                app.modules()
                    .register(ModuleDescriptor::new("a", "0.1.0", ["b"]))
                    .register(ModuleDescriptor::new("b", "0.1.0", ["a"]));
            }
        }

        let app = Application::configure()
            .replace_env(Env::default())
            .with_providers(|providers| {
                providers.add(CyclicProvider);
            })
            .create();

        let error = app.boot().await.expect_err("cycles fail boot");
        let message = error.to_string();
        assert!(message.contains("cycle"), "{message}");
    }
}
