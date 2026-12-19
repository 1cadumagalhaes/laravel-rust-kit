//! `KitCoreServiceProvider`: the foundation every kit module composes.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use laravel::container::{Container, Registrar};
use laravel::foundation::{Providers, ServiceProvider};

use crate::registries::{
    ModuleRegistry, ModuleRegistryExt, NavigationRegistry, NavigationRegistryExt,
    PageContractRegistry, PageContractRegistryExt, PermissionRegistry, PermissionRegistryExt,
};
use crate::types::SharedProps;

/// Process-wide count of `KitCoreServiceProvider` boots.
///
/// Because every test builds its own application, the process-wide count only answers "was this
/// provider booted at least once?" reliably. [`KitCoreBootState`] holds the authoritative,
/// per-application count.
static PROCESS_BOOT_COUNT: AtomicUsize = AtomicUsize::new(0);

/// How many times `KitCoreServiceProvider` has booted in this process.
#[must_use]
pub fn kit_core_boot_count() -> usize {
    PROCESS_BOOT_COUNT.load(Ordering::SeqCst)
}

/// The per-application boot counter of `KitCoreServiceProvider`.
///
/// It is registered in the container by `KitCoreServiceProvider::register`, so it is built once
/// per application and never shared across applications. Tests use it instead of the
/// process-wide counter so they can run in parallel.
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

    pub(crate) fn increment(&self) {
        self.0.fetch_add(1, Ordering::SeqCst);
    }
}

/// The foundation provider, composed by every kit module through
/// [`ServiceProvider::providers`].
///
/// Two modules may both add it. `Providers::expand` keeps one instance per provider type, so
/// `register` and `boot` run once, and the modules still see the same registries.
pub struct KitCoreServiceProvider;

impl ServiceProvider for KitCoreServiceProvider {
    fn providers(&self, _providers: &mut Providers) {}

    fn register(&self, app: &mut Registrar) {
        app.instance(KitCoreBootState::default());

        // Touch each builder so the registries are bound even when no module registers into them.
        app.modules();
        app.navigation();
        app.permissions();
        app.page_contracts();
    }

    async fn boot(&self, app: &Container) -> laravel::Result<()> {
        if let Ok(state) = app.resolve::<KitCoreBootState>().await {
            state.increment();
        }
        PROCESS_BOOT_COUNT.fetch_add(1, Ordering::SeqCst);

        let modules = app.resolve::<ModuleRegistry>().await?;
        modules.validate()?;

        // Resolve the rest so a module that registered into a builder the container never bound
        // fails here, at boot, rather than on the first request.
        let _navigation = app.resolve::<NavigationRegistry>().await?;
        let _permissions = app.resolve::<PermissionRegistry>().await?;
        let _page_contracts = app.resolve::<PageContractRegistry>().await?;

        Ok(())
    }
}

/// Build the props shared with every page from the registries.
#[must_use]
pub fn shared_props(
    app_name: &str,
    auth: Option<crate::types::AuthUserProps>,
    navigation: Vec<crate::types::NavItem>,
    installed_modules: Vec<String>,
) -> SharedProps {
    SharedProps {
        app_name: app_name.to_owned(),
        auth,
        navigation,
        installed_modules,
    }
}
