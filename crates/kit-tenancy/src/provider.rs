//! Service provider wiring tenancy configuration, RBAC, service, navigation,
//! page contracts, privacy hook, and audit hook into a `laravel-rust`
//! application.

use std::sync::{Arc, Mutex, PoisonError};

use kit_core::extensions::{AuditRegistry, AuditRegistryExt, PrivacyRegistryExt};
use kit_core::inertia::InertiaPage;
use kit_core::inertia::NavItemDto;
use kit_core::provider::KitCoreServiceProvider;
use kit_core::registries::{
    ModuleDescriptor, ModuleRegistryExt, NavigationRegistryExt, PageContractDef,
    PageContractRegistryExt, PermissionDef, PermissionRegistryExt,
};
use kit_core::tenancy::AccountMode;
use laravel::config::{Config, Env};
use laravel::container::{Container, Registrar};
use laravel::foundation::{Providers, ServiceProvider};

use crate::config::{
    MODULE_ID, PERM_ACCOUNT_READ, PERM_MEMBERS_READ, TENANCY_PERMISSIONS, TenancyConfig,
};
use crate::hooks::{TenancyAuditHook, TenancyPrivacyHook};
use crate::rbac::RbacService;
use crate::service::TenancyService;

/// Navigation identifier for the account settings page.
pub const NAV_ACCOUNT_SETTINGS: &str = "tenancy.account-settings";
/// Navigation identifier for the members page.
pub const NAV_MEMBERS: &str = "tenancy.members";

/// Registers the tenancy module with the application.
#[derive(Debug, Clone, Default)]
pub struct TenancyServiceProvider {
    config: TenancyConfig,
    ignore_migrations: bool,
    resolved_config: Arc<Mutex<Option<TenancyConfig>>>,
    config_error: Arc<Mutex<Option<String>>>,
}

impl TenancyServiceProvider {
    /// Build a provider from the full tenancy configuration.
    #[must_use]
    pub fn new(config: TenancyConfig) -> Self {
        Self {
            config,
            ignore_migrations: false,
            resolved_config: Arc::new(Mutex::new(None)),
            config_error: Arc::new(Mutex::new(None)),
        }
    }

    /// Build a provider whose account mode is set to `mode`.
    #[must_use]
    pub fn with_mode(mode: AccountMode) -> Self {
        Self::new(TenancyConfig::default().with_account_mode(mode))
    }

    /// Do not register the tenancy migrations with the application.
    #[must_use]
    pub const fn ignore_migrations(mut self) -> Self {
        self.ignore_migrations = true;
        self
    }

    fn resolved_config(&self) -> TenancyConfig {
        self.resolved_config
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
            .unwrap_or_else(|| self.config.clone())
    }
}

impl ServiceProvider for TenancyServiceProvider {
    fn providers(&self, providers: &mut Providers) {
        providers.add(KitCoreServiceProvider);
    }

    fn config(&self, config: &mut Config, env: &Env) {
        let is_production = env
            .get::<String>("APP_ENV")
            .is_some_and(|value| value.trim().eq_ignore_ascii_case("production"));
        let resolved = if self.config.accept_invitation_base_url == "http://localhost" {
            match env.get::<String>("APP_URL") {
                Some(url) if !url.trim().is_empty() => self
                    .config
                    .clone()
                    .with_accept_invitation_base_url(url.trim()),
                _ => self.config.clone(),
            }
        } else {
            self.config.clone()
        };
        let error = validate_provider_base_url(&resolved.accept_invitation_base_url, is_production)
            .err();
        *self
            .config_error
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = error;
        config.set(resolved.clone());
        *self
            .resolved_config
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(resolved);
    }

    fn register(&self, app: &mut Registrar) {
        let resolved = self.resolved_config();
        let config = resolved.clone();
        let guard = resolved.permission_guard.clone();
        let privacy_guard = resolved.permission_guard.clone();
        let account_mode = resolved.account_mode;

        #[cfg(feature = "postgres")]
        if !self.ignore_migrations {
            app.migrations().add(crate::migrations());
        }

        app.singleton(move |_app| {
            let config = config.clone();
            async move { Ok(config) }
        });
        app.singleton(move |_app| {
            let guard = guard.clone();
            async move { RbacService::new(guard).map_err(laravel::Error::from) }
        });
        app.singleton(|app| async move {
            let config = app.resolve::<TenancyConfig>().await?;
            let rbac = app.resolve::<RbacService>().await?;
            let mut service = TenancyService::new((*config).clone(), (*rbac).clone());
            if let Ok(audit) = app.resolve::<AuditRegistry>().await {
                service = service.with_audit_registry((*audit).clone());
            }
            Ok(service)
        });

        app.modules().register(ModuleDescriptor::new(
            MODULE_ID,
            env!("CARGO_PKG_VERSION"),
            Vec::<String>::new(),
        ));

        for permission in TENANCY_PERMISSIONS {
            app.permissions().register(PermissionDef::new(
                permission,
                MODULE_ID,
                format!("Tenancy permission `{permission}`"),
            ));
        }

        app.navigation().register(NavItemDto::new(
            NAV_ACCOUNT_SETTINGS,
            MODULE_ID,
            "Account settings",
            "/settings/account",
            "settings",
            Some(PERM_ACCOUNT_READ.to_owned()),
            100,
        ));
        if account_mode.allows_organizations() {
            app.navigation().register(NavItemDto::new(
                NAV_MEMBERS,
                MODULE_ID,
                "Members",
                "/settings/members",
                "users",
                Some(PERM_MEMBERS_READ.to_owned()),
                110,
            ));
        }

        app.page_contracts().register(PageContractDef::new(
            crate::dto::AccountSettingsPageProps::COMPONENT,
            "AccountSettingsPageProps",
            MODULE_ID,
        ));
        if account_mode.allows_organizations() {
            app.page_contracts().register(PageContractDef::new(
                crate::dto::MembersPageProps::COMPONENT,
                "MembersPageProps",
                MODULE_ID,
            ));
        }

        app.privacy().register(Arc::new(TenancyPrivacyHook::with_guard(privacy_guard)));
        app.audit().register(Arc::new(TenancyAuditHook));
    }

    async fn boot(&self, app: &Container) -> laravel::Result<()> {
        if let Some(message) = self
            .config_error
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
        {
            return Err(laravel::Error::msg(message));
        }
        let _config = app.resolve::<TenancyConfig>().await?;
        let _rbac = app.resolve::<RbacService>().await?;
        let _service = app.resolve::<TenancyService>().await?;
        Ok(())
    }
}

fn validate_provider_base_url(base_url: &str, is_production: bool) -> Result<(), String> {
    let has_supported_prefix = (base_url.starts_with('/') && !base_url.starts_with("//"))
        || base_url.starts_with("http://")
        || base_url.starts_with("https://");
    let has_unsafe_characters = base_url.chars().any(|ch| {
        ch.is_whitespace() || ch.is_control() || matches!(ch, '?' | '#')
    });
    if base_url.is_empty() || !has_supported_prefix || has_unsafe_characters {
        return Err(
            "accept_invitation_base_url must be a non-empty path or http(s) URL without whitespace, control characters, `?` or `#`"
                .to_owned(),
        );
    }
    if is_production {
        let lower = base_url.to_ascii_lowercase();
        let authority = lower
            .strip_prefix("https://")
            .or_else(|| lower.strip_prefix("http://"))
            .map(|rest| {
                rest.split(['/', '\\'])
                    .next()
                    .unwrap_or_default()
            });
        if authority.is_some_and(is_loopback_authority) {
            return Err(
                "APP_URL must be configured to a non-localhost URL when APP_ENV=production"
                    .to_owned(),
            );
        }
    }
    Ok(())
}

fn is_loopback_authority(authority: &str) -> bool {
    let host_port = authority
        .rsplit_once('@')
        .map_or(authority, |(_, host)| host);
    let bracketed_host = host_port.starts_with('[');
    let host = if bracketed_host {
        host_port
            .find(']')
            .map_or(host_port, |end| &host_port[..=end])
    } else {
        host_port
            .split_once(':')
            .map_or(host_port, |(host, _)| host)
    };
    let host = host.trim_end_matches('.');
    if host == "localhost" || host.ends_with(".localhost") {
        return true;
    }
    if bracketed_host {
        let inner = host
            .strip_prefix('[')
            .and_then(|rest| rest.strip_suffix(']'))
            .unwrap_or(host);
        return inner
            .parse::<std::net::IpAddr>()
            .is_ok_and(is_loopback_or_unspecified);
    }
    if let Ok(ip) = host.parse::<std::net::IpAddr>() {
        return is_loopback_or_unspecified(ip);
    }
    let octets: Vec<&str> = host.split('.').collect();
    (2..=4).contains(&octets.len())
        && octets[0] == "127"
        && octets
            .iter()
            .all(|octet| !octet.is_empty() && octet.bytes().all(|byte| byte.is_ascii_digit()))
}

fn is_loopback_or_unspecified(ip: std::net::IpAddr) -> bool {
    match ip {
        std::net::IpAddr::V4(v4) => v4.is_loopback() || v4.is_unspecified(),
        std::net::IpAddr::V6(v6) => {
            v6.is_loopback()
                || v6.is_unspecified()
                || v6
                    .to_ipv4_mapped()
                    .is_some_and(|v4| v4.is_loopback() || v4.is_unspecified())
        }
    }
}

#[cfg(test)]
mod tests {
    use kit_core::extensions::{AuditRegistry, PrivacyRegistry};
    use kit_core::provider::KitCoreBootState;
    use kit_core::registries::{
        ModuleRegistry, NavigationRegistry, PageContractRegistry, PermissionRegistry,
    };
    use laravel::Application;
    use laravel::config::Env;
    use laravel::foundation::Providers;

    use super::*;
    use crate::config::TENANCY_PERMISSIONS;

    struct OtherModuleProvider;

    impl ServiceProvider for OtherModuleProvider {
        fn providers(&self, providers: &mut Providers) {
            providers.add(KitCoreServiceProvider);
        }
    }

    #[test]
    fn validate_provider_base_url_rejects_loopback_hosts_in_production() {
        for base_url in [
            "http://localhost",
            "https://localhost",
            "https://localhost:8443/app",
            "http://127.0.0.1",
            "https://127.0.0.1:8080/invitations",
            "http://[::1]",
            "https://[::1]:8443/app",
            "https://sub.localhost",
            "https://127.0.0.2",
            "https://localhost.",
            "https://user@localhost/app",
            "https://localhost\\path",
            "https://[0:0:0:0:0:0:0:1]",
            "https://[0::1]",
            "https://[::ffff:127.0.0.1]",
            "https://0.0.0.0",
            "https://127.1",
        ] {
            let error = validate_provider_base_url(base_url, true)
                .expect_err("loopback URL must be rejected in production");
            assert!(
                error.contains("non-localhost"),
                "unexpected error for {base_url}: {error}"
            );
        }

        for base_url in [
            "https://app.example.com",
            "https://localhost.example.com",
            "https://127.example.com",
            "https://127.0.0.1.example.com",
            "https://128.0.0.1",
            "/invitations",
        ] {
            validate_provider_base_url(base_url, true)
                .unwrap_or_else(|error| panic!("{base_url} must be allowed: {error}"));
        }

        for base_url in [
            "http://localhost",
            "http://127.0.0.1",
            "http://[::1]:8443/app",
        ] {
            validate_provider_base_url(base_url, false).unwrap_or_else(|error| {
                panic!("{base_url} must be allowed outside production: {error}")
            });
        }
    }

    fn app_with(provider: TenancyServiceProvider) -> Application {
        Application::configure()
            .replace_env(Env::default())
            .with_providers(move |providers| {
                providers.add(provider);
                providers.add(OtherModuleProvider);
            })
            .create()
    }

    #[tokio::test]
    async fn kit_core_provider_boots_once_alongside_another_provider() {
        let app = app_with(TenancyServiceProvider::default());
        app.boot().await.expect("the application boots");

        let state = app.resolve::<KitCoreBootState>().await;
        assert_eq!(state.count(), 1, "KitCoreServiceProvider boots once");
    }

    #[tokio::test]
    async fn registers_module_permissions_hooks_and_page_contracts() {
        let app = app_with(TenancyServiceProvider::default());
        app.boot().await.expect("the application boots");

        let modules = app.resolve::<ModuleRegistry>().await;
        assert!(modules.contains(MODULE_ID));
        let module = modules
            .modules()
            .iter()
            .find(|module| module.id == MODULE_ID)
            .expect("tenancy module registered");
        assert!(module.depends_on.is_empty(), "{:?}", module.depends_on);

        let permissions = app.resolve::<PermissionRegistry>().await;
        assert_eq!(TENANCY_PERMISSIONS.len(), 8);
        for permission in TENANCY_PERMISSIONS {
            assert!(
                permissions.contains(permission),
                "missing permission `{permission}`"
            );
        }
        assert_eq!(permissions.for_module(MODULE_ID).len(), 8);

        let contracts = app.resolve::<PageContractRegistry>().await;
        assert!(contracts.component("Tenancy/AccountSettings").is_some());
        assert!(contracts.component("Tenancy/Members").is_some());

        let privacy = app.resolve::<PrivacyRegistry>().await;
        assert!(privacy
            .hooks()
            .iter()
            .any(|hook| hook.module_id() == MODULE_ID));

        let audit = app.resolve::<AuditRegistry>().await;
        assert!(audit
            .hooks()
            .iter()
            .any(|hook| hook.name() == MODULE_ID));

        let config = app.resolve::<TenancyConfig>().await;
        assert_eq!(config.account_mode, AccountMode::Both);
        let _rbac = app.resolve::<RbacService>().await;
        let service = app.resolve::<TenancyService>().await;
        assert_eq!(service.config().account_mode, AccountMode::Both);
        assert!(service.rbac().guard() == config.permission_guard);
    }

    #[tokio::test]
    async fn personal_only_omits_members_navigation_and_contract() {
        let app = app_with(TenancyServiceProvider::with_mode(AccountMode::PersonalOnly));
        app.boot().await.expect("the application boots");

        let navigation = app.resolve::<NavigationRegistry>().await;
        let ids: Vec<&str> = navigation.all().iter().map(|item| item.id.as_str()).collect();
        assert!(ids.contains(&NAV_ACCOUNT_SETTINGS), "{ids:?}");
        assert!(!ids.contains(&NAV_MEMBERS), "{ids:?}");

        let contracts = app.resolve::<PageContractRegistry>().await;
        assert!(contracts.component("Tenancy/AccountSettings").is_some());
        assert!(contracts.component("Tenancy/Members").is_none());
    }

    #[tokio::test]
    async fn organization_modes_include_members_navigation() {
        for mode in [AccountMode::OrganizationsOnly, AccountMode::Both] {
            let app = app_with(TenancyServiceProvider::with_mode(mode));
            app.boot().await.expect("the application boots");

            let navigation = app.resolve::<NavigationRegistry>().await;
            let ids: Vec<&str> = navigation.all().iter().map(|item| item.id.as_str()).collect();
            assert!(
                ids.contains(&NAV_ACCOUNT_SETTINGS),
                "{mode:?}: {ids:?}"
            );
            assert!(ids.contains(&NAV_MEMBERS), "{mode:?}: {ids:?}");

            let contracts = app.resolve::<PageContractRegistry>().await;
            assert!(contracts.component("Tenancy/AccountSettings").is_some());
            assert!(contracts.component("Tenancy/Members").is_some());
        }
    }

    #[tokio::test]
    async fn empty_permission_guard_fails_application_boot() {
        let provider = TenancyServiceProvider::new(
            TenancyConfig::default().with_permission_guard("   "),
        );
        let app = app_with(provider);
        let error = app.boot().await.expect_err("empty permission guard fails boot");
        let message = error.to_string();
        assert!(
            message.contains("guard"),
            "expected guard error, got: {message}"
        );
    }

    fn app_with_env(provider: TenancyServiceProvider, pairs: &[(&str, &str)]) -> Application {
        let env: Env = pairs.iter().copied().collect();
        Application::configure()
            .replace_env(env)
            .with_providers(move |providers| {
                providers.add(provider);
                providers.add(OtherModuleProvider);
            })
            .create()
    }

    #[tokio::test]
    async fn production_without_app_url_fails_boot() {
        let app = app_with_env(
            TenancyServiceProvider::default(),
            &[("APP_ENV", "production")],
        );
        let error = app
            .boot()
            .await
            .expect_err("production without APP_URL must fail boot");
        assert!(
            error.to_string().contains("non-localhost"),
            "unexpected error: {error}"
        );
    }

    #[tokio::test]
    async fn production_with_valid_app_url_boots() {
        let app = app_with_env(
            TenancyServiceProvider::default(),
            &[
                ("APP_ENV", "production"),
                ("APP_URL", "https://app.example.test"),
            ],
        );
        app.boot().await.expect("production with valid APP_URL boots");
        let config = app.resolve::<TenancyConfig>().await;
        assert_eq!(config.accept_invitation_base_url, "https://app.example.test");
    }

    #[tokio::test]
    async fn invalid_app_url_fails_boot() {
        let app = app_with_env(
            TenancyServiceProvider::default(),
            &[("APP_URL", "javascript:alert(1)")],
        );
        let error = app
            .boot()
            .await
            .expect_err("invalid APP_URL must fail boot");
        assert!(
            error.to_string().contains("accept_invitation_base_url"),
            "unexpected error: {error}"
        );
    }
}
