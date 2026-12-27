//! `AdminServiceProvider`, [`AdminConfig`], and admin navigation.

use std::sync::Arc;

use kit_core::extensions::AuditRegistryExt;
use kit_core::inertia::{InertiaPage, NavItemDto};
use kit_core::provider::KitCoreServiceProvider;
use kit_core::registries::{
    ModuleDescriptor, ModuleRegistryExt, PageContractDef, PageContractRegistryExt, PermissionDef,
    PermissionRegistryExt,
};
use kit_core::tenancy::ActorContext;
use kit_flags::FlagsServiceProvider;
use laravel::config::{Config, Env};
use laravel::container::Registrar;
use laravel::foundation::{Providers, ServiceProvider};
use serde::{Deserialize, Serialize};

use crate::authz::{
    ALL_ADMIN_PERMISSIONS, MODULE_ID, PERM_ACCOUNTS_READ, PERM_ADMIN_ACCESS, PERM_AUDIT_READ,
    PERM_BILLING_MANAGE, PERM_BILLING_READ, PERM_FLAGS_MANAGE, PERM_FLAGS_READ, PERM_JOBS_MANAGE,
    PERM_JOBS_READ, PERM_LEADS_EXPORT, PERM_LEADS_READ, PERM_MAIL_MANAGE, PERM_MAIL_READ,
    PERM_USERS_MANAGE, PERM_USERS_READ,
};
use crate::dto::{
    AdminAccountsPageProps, AdminAuditPageProps, AdminBillingPageProps, AdminDashboardPageProps,
    AdminFlagsPageProps, AdminJobsPageProps, AdminLeadsPageProps, AdminUserDetailPageProps,
    AdminUsersPageProps,
};
use crate::mail_templates::AdminMailPageProps;

/// Default route prefix for the administration pages.
pub const DEFAULT_ROUTE_PREFIX: &str = "/admin";

/// Normalize a route prefix into a safe, absolute path.
///
/// Whitespace is trimmed, leading slashes and backslashes are collapsed to a
/// single `/`, trailing slashes are removed, and an empty or `/` prefix becomes
/// [`DEFAULT_ROUTE_PREFIX`]. A protocol-relative value such as `//evil.com` or
/// `/\\evil.com` therefore can never escape into a URL whose path is not an
/// absolute local path: every `Location` header and navigation `href` built from
/// it stays on this origin.
#[must_use]
pub fn normalize_prefix(prefix: &str) -> String {
    let trimmed = prefix.trim();
    let path = trimmed.trim_start_matches(['/', '\\']);
    let path = path.trim_end_matches('/');
    // Repeated leading separators collapse, and any interior `//` is preserved
    // as-is only after the leading run, which keeps the path local.
    if path.is_empty() {
        return DEFAULT_ROUTE_PREFIX.to_owned();
    }
    format!("/{path}")
}

/// Navigation entry identifiers, in canonical order.
pub const ADMIN_NAV_IDS: [&str; 9] = [
    "admin.dashboard",
    "admin.users",
    "admin.accounts",
    "admin.billing",
    "admin.flags",
    "admin.audit",
    "admin.jobs",
    "admin.leads",
    "admin.mail",
];

/// Configuration section for the admin module.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdminConfig {
    /// Route prefix for the administration pages.
    pub route_prefix: String,
}

impl Default for AdminConfig {
    fn default() -> Self {
        Self {
            route_prefix: DEFAULT_ROUTE_PREFIX.to_owned(),
        }
    }
}

/// The navigation entries a platform administrator may see.
///
/// Returns an empty vector unless `actor` is an authenticated platform
/// administrator, then filters each entry by its `admin.*` permission, so an
/// organization owner holding `*` still receives nothing.
#[must_use]
pub fn admin_navigation_for(actor: &ActorContext, prefix: &str) -> Vec<NavItemDto> {
    if !actor.is_authenticated() || !actor.is_platform_admin {
        return Vec::new();
    }
    navigation_items(prefix)
        .into_iter()
        .filter(|item| match &item.required_permission {
            Some(permission) => actor.has_permission(permission),
            None => true,
        })
        .collect()
}

fn navigation_items(prefix: &str) -> Vec<NavItemDto> {
    let base = normalize_prefix(prefix);
    vec![
        NavItemDto::new(
            ADMIN_NAV_IDS[0],
            MODULE_ID,
            "Dashboard",
            base.clone(),
            "gauge",
            Some(PERM_ADMIN_ACCESS.to_owned()),
            100,
        ),
        NavItemDto::new(
            ADMIN_NAV_IDS[1],
            MODULE_ID,
            "Users",
            format!("{base}/users"),
            "users",
            Some(PERM_USERS_READ.to_owned()),
            101,
        ),
        NavItemDto::new(
            ADMIN_NAV_IDS[2],
            MODULE_ID,
            "Accounts",
            format!("{base}/accounts"),
            "building",
            Some(PERM_ACCOUNTS_READ.to_owned()),
            102,
        ),
        NavItemDto::new(
            ADMIN_NAV_IDS[3],
            MODULE_ID,
            "Billing",
            format!("{base}/billing"),
            "credit-card",
            Some(PERM_BILLING_READ.to_owned()),
            103,
        ),
        NavItemDto::new(
            ADMIN_NAV_IDS[4],
            MODULE_ID,
            "Flags",
            format!("{base}/flags"),
            "flag",
            Some(PERM_FLAGS_READ.to_owned()),
            104,
        ),
        NavItemDto::new(
            ADMIN_NAV_IDS[5],
            MODULE_ID,
            "Audit",
            format!("{base}/audit"),
            "scroll-text",
            Some(PERM_AUDIT_READ.to_owned()),
            105,
        ),
        NavItemDto::new(
            ADMIN_NAV_IDS[6],
            MODULE_ID,
            "Jobs",
            format!("{base}/jobs"),
            "list-checks",
            Some(PERM_JOBS_READ.to_owned()),
            106,
        ),
        NavItemDto::new(
            ADMIN_NAV_IDS[7],
            MODULE_ID,
            "Leads",
            format!("{base}/leads"),
            "inbox",
            Some(PERM_LEADS_READ.to_owned()),
            107,
        ),
        NavItemDto::new(
            ADMIN_NAV_IDS[8],
            MODULE_ID,
            "Mail",
            format!("{base}/mail"),
            "mail",
            Some(PERM_MAIL_READ.to_owned()),
            108,
        ),
    ]
}

fn permission_description(permission: &str) -> &'static str {
    match permission {
        PERM_ADMIN_ACCESS => "Open the platform administration area",
        PERM_USERS_READ => "List and read platform users",
        PERM_USERS_MANAGE => "Change user-level platform state",
        PERM_ACCOUNTS_READ => "List and read accounts across tenants",
        PERM_BILLING_READ => "Read subscription and payment overviews",
        PERM_BILLING_MANAGE => "Record platform-administrator billing notes",
        PERM_FLAGS_READ => "Read feature flags and experiment results",
        PERM_FLAGS_MANAGE => "Create, update, and delete flags, rules, and experiments",
        PERM_AUDIT_READ => "Read the append-only platform audit log",
        PERM_JOBS_READ => "Read queued and failed jobs",
        PERM_JOBS_MANAGE => "Retry retained failed jobs",
        PERM_LEADS_READ => "Read public PWYW checkout leads",
        PERM_LEADS_EXPORT => "Export public PWYW checkout leads as CSV",
        PERM_MAIL_READ => "Read and preview platform email templates",
        PERM_MAIL_MANAGE => "Update email templates and send test emails",
        _ => "Platform administration",
    }
}

fn page_contracts() -> [PageContractDef; 10] {
    [
        PageContractDef::new(
            AdminDashboardPageProps::COMPONENT,
            "AdminDashboardPageProps",
            MODULE_ID,
        ),
        PageContractDef::new(
            AdminUsersPageProps::COMPONENT,
            "AdminUsersPageProps",
            MODULE_ID,
        ),
        PageContractDef::new(
            AdminUserDetailPageProps::COMPONENT,
            "AdminUserDetailPageProps",
            MODULE_ID,
        ),
        PageContractDef::new(
            AdminAccountsPageProps::COMPONENT,
            "AdminAccountsPageProps",
            MODULE_ID,
        ),
        PageContractDef::new(
            AdminBillingPageProps::COMPONENT,
            "AdminBillingPageProps",
            MODULE_ID,
        ),
        PageContractDef::new(
            AdminFlagsPageProps::COMPONENT,
            "AdminFlagsPageProps",
            MODULE_ID,
        ),
        PageContractDef::new(
            AdminAuditPageProps::COMPONENT,
            "AdminAuditPageProps",
            MODULE_ID,
        ),
        PageContractDef::new(
            AdminJobsPageProps::COMPONENT,
            "AdminJobsPageProps",
            MODULE_ID,
        ),
        PageContractDef::new(
            AdminLeadsPageProps::COMPONENT,
            "AdminLeadsPageProps",
            MODULE_ID,
        ),
        PageContractDef::new(
            AdminMailPageProps::COMPONENT,
            "AdminMailPageProps",
            MODULE_ID,
        ),
    ]
}

/// The `kit-admin` service provider.
///
/// Composes [`KitCoreServiceProvider`] and [`FlagsServiceProvider`] so a host
/// that installs only this provider also gets the flags schema. Registers
/// migrations, the module descriptor (`admin` depends on `flags`), the fifteen
/// `admin.*` permissions, ten page contracts,
/// [`PostgresAuditHook`](crate::audit::PostgresAuditHook), [`AdminConfig`], and
/// a singleton [`AdminService`](crate::service::AdminService).
///
/// The `admin.*` navigation entries are deliberately **not** registered in the
/// shared [`NavigationRegistry`](kit_core::registries::NavigationRegistry):
/// that registry filters by permission alone, so an organization owner holding
/// the `*` wildcard would see platform administration links. Platform admin
/// navigation is served exclusively by [`admin_navigation_for`], which also
/// requires `actor.is_platform_admin`.
#[derive(Debug, Clone, Default)]
pub struct AdminServiceProvider {
    ignore_migrations: bool,
}

impl AdminServiceProvider {
    /// Create a provider with default settings.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Skip registering the embedded migrations.
    #[must_use]
    pub fn ignore_migrations(mut self) -> Self {
        self.ignore_migrations = true;
        self
    }
}

impl ServiceProvider for AdminServiceProvider {
    fn providers(&self, providers: &mut Providers) {
        providers.add(KitCoreServiceProvider);
        // Flags migrations come along; `Providers::expand` deduplicates by
        // `TypeId`, so registering both providers still runs them once.
        providers.add(FlagsServiceProvider::new());
    }

    fn config(&self, config: &mut Config, _env: &Env) {
        config.set(AdminConfig::default());
    }

    fn register(&self, app: &mut Registrar) {
        let admin_config = app.config().section::<AdminConfig>().clone();

        if !self.ignore_migrations {
            app.migrations().add(crate::migrations());
        }

        app.modules().register(ModuleDescriptor::new(
            MODULE_ID,
            env!("CARGO_PKG_VERSION"),
            ["flags"],
        ));

        for permission in ALL_ADMIN_PERMISSIONS {
            app.permissions().register(PermissionDef::new(
                permission,
                MODULE_ID,
                permission_description(permission),
            ));
        }

        // `NavigationRegistry::visible_for` filters by permission only, so
        // registering `admin.*` items here would expose them to any tenant
        // owner holding `*`. Platform admin navigation is served exclusively
        // by `admin_navigation_for`, which also checks `is_platform_admin`.

        for contract in page_contracts() {
            app.page_contracts().register(contract);
        }

        {
            let registry = app.audit();
            registry.register(Arc::new(crate::audit::PostgresAuditHook::new()));
        }

        app.instance(admin_config);

        // Resolve the audit registry lazily, so hooks registered by providers
        // that run after this one are still dispatched.
        app.singleton(|app: laravel::container::Container| async move {
            let audit = app.resolve::<kit_core::extensions::AuditRegistry>().await?;
            Ok(crate::service::AdminService::new(
                kit_flags::FlagsService::new(),
                Some((*audit).clone()),
            ))
        });
    }
}

#[cfg(test)]
mod tests {
    use kit_core::provider::KitCoreBootState;
    use kit_core::registries::{
        ModuleRegistry, NavigationRegistry, PageContractRegistry, PermissionRegistry,
    };
    use kit_core::tenancy::{AccountId, AccountKind, AccountRole, UserId};
    use laravel::Application;

    use super::*;
    use crate::service::AdminService;

    fn platform_actor(permissions: &[&str]) -> ActorContext {
        ActorContext::authenticated(UserId::new(), "Ada", "ada@example.test")
            .with_permissions(permissions.iter().copied())
            .with_platform_admin()
    }

    #[tokio::test]
    async fn provider_registers_module_permissions_navigation_pages_and_service() {
        let app = Application::configure()
            .replace_env(Env::default())
            .with_providers(|providers| {
                providers.add(AdminServiceProvider::new());
                providers.add(KitCoreServiceProvider);
            })
            .create();

        app.boot().await.expect("admin provider boots");

        let boot_state = app.resolve::<KitCoreBootState>().await;
        assert_eq!(boot_state.count(), 1, "KitCoreServiceProvider must boot once");

        let modules = app.resolve::<ModuleRegistry>().await;
        assert!(modules.contains(MODULE_ID));
        let module = modules
            .modules()
            .iter()
            .find(|module| module.id == MODULE_ID)
            .expect("admin module registered");
        assert_eq!(module.depends_on, vec!["flags".to_owned()]);
        assert!(modules.contains("flags"), "flags module comes along");

        let permissions = app.resolve::<PermissionRegistry>().await;
        let mut registered: Vec<String> = permissions
            .for_module(MODULE_ID)
            .into_iter()
            .map(|permission| permission.key)
            .collect();
        registered.sort();
        let mut expected: Vec<String> = ALL_ADMIN_PERMISSIONS
            .iter()
            .map(|permission| (*permission).to_owned())
            .collect();
        expected.sort();
        assert_eq!(registered, expected);

        let navigation = app.resolve::<NavigationRegistry>().await;
        let leaked: Vec<&str> = navigation
            .all()
            .iter()
            .map(|item| item.id.as_str())
            .filter(|id| ADMIN_NAV_IDS.contains(id))
            .collect();
        assert!(
            leaked.is_empty(),
            "admin items must never enter the shared NavigationRegistry: {leaked:?}"
        );
        assert!(
            navigation.visible_for(&platform_actor(&ALL_ADMIN_PERMISSIONS)).is_empty(),
            "a platform admin's admin links come from admin_navigation_for, not the registry"
        );

        let pages = app.resolve::<PageContractRegistry>().await;
        assert_eq!(pages.all().len(), 10);
        assert_eq!(
            pages
                .component("Admin/Dashboard")
                .map(|contract| contract.rust_type.as_str()),
            Some("AdminDashboardPageProps")
        );
        assert_eq!(
            pages
                .component("Admin/Leads")
                .map(|contract| contract.rust_type.as_str()),
            Some("AdminLeadsPageProps")
        );
        assert_eq!(
            pages
                .component("Admin/Mail")
                .map(|contract| contract.rust_type.as_str()),
            Some("AdminMailPageProps")
        );

        let config = app.resolve::<AdminConfig>().await;
        assert_eq!(config.route_prefix, DEFAULT_ROUTE_PREFIX);

        let _service = app.resolve::<AdminService>().await;
    }

    #[test]
    fn navigation_is_empty_for_anonymous_members_and_tenant_owners() {
        assert!(admin_navigation_for(&ActorContext::anonymous(), "/admin").is_empty());

        let member = ActorContext::authenticated(UserId::new(), "Ada", "ada@example.test")
            .with_permissions(["*"]);
        assert!(admin_navigation_for(&member, "/admin").is_empty());

        let owner = ActorContext::authenticated(UserId::new(), "Ada", "ada@example.test")
            .with_permissions(["*", PERM_ADMIN_ACCESS, PERM_USERS_READ])
            .with_active_account(
                AccountId::new(),
                AccountKind::Organization,
                AccountRole::Owner,
            );
        assert!(admin_navigation_for(&owner, "/admin").is_empty());

        // The same wildcard owner sees nothing in the shared registry either,
        // because the admin provider registers no entries there at all.
        let registry = NavigationRegistry::default();
        assert!(registry.visible_for(&owner).is_empty());
    }

    #[test]
    fn navigation_filters_platform_admin_entries_by_permission() {
        let all = platform_actor(&ALL_ADMIN_PERMISSIONS);
        let items = admin_navigation_for(&all, "/admin");
        assert_eq!(items.len(), 9);
        assert_eq!(items[0].id, "admin.dashboard");
        assert_eq!(items[0].href, "/admin");
        assert_eq!(items[1].href, "/admin/users");
        assert_eq!(items[7].id, "admin.leads");
        assert_eq!(items[7].href, "/admin/leads");
        assert_eq!(items[8].id, "admin.mail");
        assert_eq!(items[8].href, "/admin/mail");

        let subset = platform_actor(&[PERM_ADMIN_ACCESS, PERM_FLAGS_MANAGE]);
        let items = admin_navigation_for(&subset, "/platform");
        let ids: Vec<&str> = items.iter().map(|item| item.id.as_str()).collect();
        assert_eq!(ids, vec!["admin.dashboard"]);
        assert_eq!(items[0].href, "/platform");

        let flags_only = platform_actor(&[PERM_FLAGS_READ]);
        let ids: Vec<String> = admin_navigation_for(&flags_only, "/admin")
            .into_iter()
            .map(|item| item.id)
            .collect();
        assert_eq!(ids, vec!["admin.flags".to_owned()]);

        let leads_only = platform_actor(&[PERM_LEADS_READ]);
        let ids: Vec<String> = admin_navigation_for(&leads_only, "/admin")
            .into_iter()
            .map(|item| item.id)
            .collect();
        assert_eq!(ids, vec!["admin.leads".to_owned()]);

        let mail_only = platform_actor(&[PERM_MAIL_READ]);
        let ids: Vec<String> = admin_navigation_for(&mail_only, "/admin")
            .into_iter()
            .map(|item| item.id)
            .collect();
        assert_eq!(ids, vec!["admin.mail".to_owned()]);

        assert!(
            admin_navigation_for(&platform_actor(&[PERM_LEADS_EXPORT]), "/admin").is_empty(),
            "leads.export alone must not expose the leads page"
        );
        assert!(
            admin_navigation_for(&platform_actor(&[PERM_MAIL_MANAGE]), "/admin").is_empty(),
            "mail.manage alone must not expose the mail page"
        );
    }

    #[test]
    fn navigation_href_is_never_empty() {
        let all = platform_actor(&ALL_ADMIN_PERMISSIONS);
        for prefix in ["", "/", "   ", "admin", "/admin/", "//evil.com"] {
            let items = admin_navigation_for(&all, prefix);
            assert_eq!(items.len(), 9, "{prefix:?}");
            for item in &items {
                assert!(item.href.starts_with('/'), "{prefix:?} -> {}", item.href);
                assert!(!item.href.starts_with("//"), "{prefix:?} -> {}", item.href);
                assert_ne!(item.href, "/", "{prefix:?}");
            }
        }
        assert_eq!(
            admin_navigation_for(&all, "  ")[0].href,
            DEFAULT_ROUTE_PREFIX.to_owned()
        );
    }

    #[test]
    fn normalize_prefix_keeps_every_path_local() {
        assert_eq!(normalize_prefix("/admin/"), "/admin");
        assert_eq!(normalize_prefix("admin"), "/admin");
        assert_eq!(normalize_prefix("  "), "/admin");
        assert_eq!(normalize_prefix(""), "/admin");
        assert_eq!(normalize_prefix("/"), "/admin");
        assert_eq!(normalize_prefix("/platform"), "/platform");
        assert_eq!(normalize_prefix("//evil.com"), "/evil.com");
        assert_eq!(normalize_prefix("/\\evil.com"), "/evil.com");
        assert_eq!(normalize_prefix("\\evil.com"), "/evil.com");
        for hostile in ["//evil.com", "/\\evil.com", "\\\\evil.com", "  //evil.com//"] {
            let normalized = normalize_prefix(hostile);
            assert!(normalized.starts_with('/'), "{hostile} -> {normalized}");
            assert!(!normalized.starts_with("//"), "{hostile} -> {normalized}");
        }
    }

    #[test]
    fn page_contracts_are_all_owned_by_the_admin_module() {
        for contract in page_contracts() {
            assert_eq!(contract.module_id, MODULE_ID);
            assert!(contract.component.starts_with("Admin/"));
        }
    }
}
