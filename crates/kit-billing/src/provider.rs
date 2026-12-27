//! `BillingServiceProvider` and [`BillingConfig`].

use std::sync::Arc;

use kit_core::billing::{BillingEnvironment, CountryCode};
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

use crate::dto::{BillingOverviewPageProps, PublicCheckoutPageProps};
use crate::hooks::{BillingAuditHook, BillingPrivacyHook};
use crate::registry::BillingProviderRegistry;

#[cfg(feature = "postgres")]
use crate::entitlements::PostgresEntitlementChecker;

/// Canonical module identifier.
pub const MODULE_ID: &str = "billing";
/// Permission required to view billing state and navigation.
pub const PERMISSION_READ: &str = "billing.read";
/// Permission required to manage plans, subscriptions, and refunds.
pub const PERMISSION_MANAGE: &str = "billing.manage";
/// Default grace period for `PastDue` subscriptions (7 days, covering Pix Automático).
pub const DEFAULT_GRACE_PERIOD_SECS: u64 = 7 * 86_400;
/// Default route prefix for billing pages.
pub const DEFAULT_ROUTE_PREFIX: &str = "/billing";

#[cfg(feature = "postgres")]
laravel::db::migrations!(pub fn migrations = "database/migrations");

/// Configuration section for the billing module.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BillingConfig {
    /// Default billing environment (`sandbox` or `live`).
    pub default_environment: BillingEnvironment,
    /// Merchant ISO-3166-1 alpha-2 country code.
    pub merchant_country: CountryCode,
    /// Grace period in seconds for `PastDue` subscriptions before revoking entitlements.
    pub grace_period_secs: u64,
    /// Route prefix for billing Inertia routes.
    pub route_prefix: String,
}

impl Default for BillingConfig {
    fn default() -> Self {
        Self {
            default_environment: BillingEnvironment::Sandbox,
            merchant_country: CountryCode::BR,
            grace_period_secs: DEFAULT_GRACE_PERIOD_SECS,
            route_prefix: DEFAULT_ROUTE_PREFIX.to_owned(),
        }
    }
}

/// The `kit-billing` service provider.
///
/// Composes [`KitCoreServiceProvider`] and registers migrations, module
/// descriptor, permissions, navigation, page contract, audit/privacy hooks,
/// [`BillingProviderRegistry`], [`PostgresEntitlementChecker`], and
/// [`BillingConfig`].
#[derive(Debug, Clone, Copy, Default)]
pub struct BillingServiceProvider;

impl ServiceProvider for BillingServiceProvider {
    fn providers(&self, providers: &mut Providers) {
        providers.add(KitCoreServiceProvider);
    }

    fn config(&self, config: &mut Config, _env: &Env) {
        config.set(BillingConfig::default());
    }

    fn register(&self, app: &mut Registrar) {
        let billing_config = app.config().section::<BillingConfig>().clone();
        let route_prefix = billing_config.route_prefix.clone();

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
            "View billing plans, subscriptions, payments, and entitlements",
        ));
        app.permissions().register(PermissionDef::new(
            PERMISSION_MANAGE,
            MODULE_ID,
            "Manage billing subscriptions, checkout, refunds, and entitlements",
        ));
        app.navigation().register(NavItemDto::new(
            MODULE_ID,
            MODULE_ID,
            "Billing",
            route_prefix,
            "credit-card",
            Some(PERMISSION_READ.to_owned()),
            40,
        ));
        app.page_contracts().register(PageContractDef::new(
            BillingOverviewPageProps::COMPONENT,
            "BillingOverviewPageProps",
            MODULE_ID,
        ));
        app.page_contracts().register(PageContractDef::new(
            PublicCheckoutPageProps::COMPONENT,
            "PublicCheckoutPageProps",
            MODULE_ID,
        ));

        app.audit().register(Arc::new(BillingAuditHook::new()));
        app.privacy().register(Arc::new(BillingPrivacyHook::new()));
        app.instance(BillingProviderRegistry::new());
        app.instance(billing_config);

        #[cfg(feature = "postgres")]
        app.instance(PostgresEntitlementChecker::new());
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
                providers.add(BillingServiceProvider);
                providers.add(KitCoreServiceProvider);
            })
            .create();

        app.boot().await.expect("billing provider boots");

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
        assert_eq!(visible[0].id, "billing");
        assert_eq!(visible[0].order, 40);
        assert_eq!(
            visible[0].required_permission.as_deref(),
            Some(PERMISSION_READ)
        );

        let pages = app.resolve::<PageContractRegistry>().await;
        let contract = pages
            .component("Billing/Overview")
            .expect("billing overview contract");
        assert_eq!(contract.rust_type, "BillingOverviewPageProps");
        assert_eq!(contract.module_id, MODULE_ID);
        let public_contract = pages
            .component("Public/Checkout")
            .expect("public checkout contract");
        assert_eq!(public_contract.rust_type, "PublicCheckoutPageProps");
        assert_eq!(public_contract.module_id, MODULE_ID);

        let audit = app.resolve::<AuditRegistry>().await;
        assert_eq!(audit.hooks().len(), 1);
        assert_eq!(audit.hooks()[0].name(), MODULE_ID);
        let event = AuditEvent::new("billing.test", json!({ "ok": true }));
        audit.dispatch(&event).await.expect("audit dispatch");

        let privacy = app.resolve::<PrivacyRegistry>().await;
        assert_eq!(privacy.hooks().len(), 1);
        assert_eq!(privacy.hooks()[0].module_id(), MODULE_ID);

        let registry = app.resolve::<BillingProviderRegistry>().await;
        assert!(registry.all().is_empty());

        let config = app.resolve::<BillingConfig>().await;
        assert_eq!(config.default_environment, BillingEnvironment::Sandbox);
        assert_eq!(config.merchant_country, CountryCode::BR);
        assert_eq!(config.grace_period_secs, DEFAULT_GRACE_PERIOD_SECS);
        assert_eq!(config.route_prefix, DEFAULT_ROUTE_PREFIX);

        #[cfg(feature = "postgres")]
        {
            let _checker = app.resolve::<PostgresEntitlementChecker>().await;
        }
    }

    #[tokio::test]
    async fn billing_audit_hook_records_events() {
        let hook = BillingAuditHook::new();
        let event = AuditEvent::new("billing.subscription.updated", json!({ "plan": "pro" }));
        kit_core::extensions::AuditHook::record(&hook, &event)
            .await
            .expect("record");
        let recorded = hook.recorded();
        assert_eq!(recorded.len(), 1);
        assert_eq!(recorded[0], event);
    }
}
