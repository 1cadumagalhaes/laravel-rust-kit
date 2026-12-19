//! A Laravel service provider that binds the GCS driver next to the framework's own disks.
//!
//! `laravel-rust 0.4.0` gives no way to add a backend to `laravel::storage`, so the driver is a
//! container service instead of a disk. It coexists with `laravel::storage::disk("local")` and
//! the `s3` feature: those keep serving their callers unchanged while GCS-backed code resolves
//! the driver from the container.

use std::sync::Arc;

use laravel::container::{Container, Registrar};
use laravel::foundation::ServiceProvider;

use crate::driver::{GcsConfig, GcsDriver};
use crate::tenant::TenantScopedDisk;

/// Registers [`GcsDriver`] as a singleton so handlers can inject it.
///
/// ```no_run
/// use laravel::Application;
/// use gcs_storage::{GcsConfig, GcsStorageServiceProvider};
///
/// let app = Application::configure()
///     .with_providers(|providers| {
///         providers.add(GcsStorageServiceProvider::new(
///             GcsConfig::new("my-bucket").anonymous(),
///         ));
///     })
///     .create();
/// let _ = app;
/// ```
#[derive(Debug, Clone)]
pub struct GcsStorageServiceProvider {
    config: GcsConfig,
}

impl GcsStorageServiceProvider {
    /// Builds the provider for one bucket configuration.
    #[must_use]
    pub fn new(config: GcsConfig) -> Self {
        Self { config }
    }
}

impl ServiceProvider for GcsStorageServiceProvider {
    fn register(&self, app: &mut Registrar) {
        let config = self.config.clone();
        app.singleton::<GcsDriver, _, _>(move |_container: Container| {
            let config = config.clone();
            async move { GcsDriver::new(config).map_err(laravel::Error::from) }
        });
    }
}

/// Builds the per-request disk for one tenant from the shared driver.
///
/// Registered by the application when it needs a scoped disk; call it from a handler with the
/// account id resolved from the authenticated user, never from a request parameter the caller
/// controls.
///
/// # Errors
///
/// Fails on the same invalid account ids [`TenantScopedDisk::new`] rejects.
pub async fn tenant_disk(
    app: &Container,
    account_id: &str,
) -> laravel::Result<TenantScopedDisk<Arc<GcsDriver>>> {
    let driver = app.resolve::<GcsDriver>().await?;
    // `GcsError` derives `laravel::errors::Status`, so the blanket `From` maps it with its
    // status: an invalid account id stays a `500`, as `laravel::storage::InvalidPath` would.
    Ok(TenantScopedDisk::new(account_id, driver)?)
}
