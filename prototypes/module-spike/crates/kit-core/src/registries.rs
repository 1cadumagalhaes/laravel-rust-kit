//! Registries a module contributes to: modules, navigation, permissions, and page contracts.
//!
//! Each registry is a [`Registrar::builder`] type, so modules extend it during
//! [`ServiceProvider::register`](laravel::foundation::ServiceProvider::register) without the
//! application knowing about the module. The extension traits below are the public surface a
//! module crate uses.

use std::collections::HashSet;

use laravel::container::Registrar;
use laravel::http::StatusCode;

use crate::actor::ActorContext;
use crate::types::NavItem;

/// A module installed in the application.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModuleDescriptor {
    /// Module identifier, unique across the application.
    pub id: String,
    /// Version of the reusable crate that provides the module.
    pub version: String,
    /// Identifiers of modules this one needs at boot.
    pub depends_on: Vec<String>,
}

impl ModuleDescriptor {
    /// Declare a module.
    #[must_use]
    pub fn new(
        id: impl Into<String>,
        version: impl Into<String>,
        depends_on: impl IntoIterator<Item = impl Into<String>>,
    ) -> Self {
        Self {
            id: id.into(),
            version: version.into(),
            depends_on: depends_on.into_iter().map(Into::into).collect(),
        }
    }
}

/// The modules installed in the application.
#[derive(Debug, Clone, Default)]
pub struct ModuleRegistry {
    modules: Vec<ModuleDescriptor>,
}

impl ModuleRegistry {
    /// Add a module.
    pub fn register(&mut self, module: ModuleDescriptor) -> &mut Self {
        self.modules.push(module);
        self
    }

    /// The registered modules, in registration order.
    #[must_use]
    pub fn modules(&self) -> &[ModuleDescriptor] {
        &self.modules
    }

    /// The registered module identifiers, in registration order.
    #[must_use]
    pub fn ids(&self) -> Vec<String> {
        self.modules
            .iter()
            .map(|module| module.id.clone())
            .collect()
    }

    /// Reject duplicate identifiers and dependencies on modules that are not installed.
    ///
    /// This runs from [`KitCoreServiceProvider::boot`](crate::KitCoreServiceProvider), so a
    /// broken module graph stops the application before it serves a request.
    ///
    /// # Errors
    ///
    /// Returns an error naming the duplicate module or the missing dependency.
    pub fn validate(&self) -> laravel::Result<()> {
        let mut seen = HashSet::new();
        for module in &self.modules {
            if !seen.insert(module.id.as_str()) {
                return Err(laravel::abort_with(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    format!("duplicate module id `{}`", module.id),
                ));
            }
        }

        for module in &self.modules {
            for dependency in &module.depends_on {
                if !seen.contains(dependency.as_str()) {
                    return Err(laravel::abort_with(
                        StatusCode::INTERNAL_SERVER_ERROR,
                        format!(
                            "module `{}` depends on missing module `{dependency}`",
                            module.id
                        ),
                    ));
                }
            }
        }

        Ok(())
    }
}

/// Navigation entries contributed by modules.
#[derive(Debug, Clone, Default)]
pub struct NavigationRegistry {
    items: Vec<NavItem>,
}

impl NavigationRegistry {
    /// Add a navigation entry.
    pub fn register(&mut self, item: NavItem) -> &mut Self {
        self.items.push(item);
        self
    }

    /// Every registered entry, in registration order.
    #[must_use]
    pub fn all(&self) -> &[NavItem] {
        &self.items
    }

    /// The entries `actor` may see, sorted by `order` and then by `id`.
    #[must_use]
    pub fn visible_for(&self, actor: &ActorContext) -> Vec<NavItem> {
        let mut visible: Vec<NavItem> = self
            .items
            .iter()
            .filter(|item| match &item.required_permission {
                Some(permission) => actor.has_permission(permission),
                None => true,
            })
            .cloned()
            .collect();

        visible.sort_by(|left, right| {
            left.order
                .cmp(&right.order)
                .then_with(|| left.id.cmp(&right.id))
        });

        visible
    }
}

/// A permission a module declares.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PermissionDef {
    /// The key an actor holds, such as `notes.view`.
    pub key: String,
    /// The module that owns the permission.
    pub module_id: String,
    /// What the permission allows, for documentation and admin screens.
    pub description: String,
}

impl PermissionDef {
    /// Declare a permission.
    #[must_use]
    pub fn new(
        key: impl Into<String>,
        module_id: impl Into<String>,
        description: impl Into<String>,
    ) -> Self {
        Self {
            key: key.into(),
            module_id: module_id.into(),
            description: description.into(),
        }
    }
}

/// The permissions declared by the installed modules.
#[derive(Debug, Clone, Default)]
pub struct PermissionRegistry {
    permissions: Vec<PermissionDef>,
}

impl PermissionRegistry {
    /// Declare a permission.
    pub fn register(&mut self, permission: PermissionDef) -> &mut Self {
        self.permissions.push(permission);
        self
    }

    /// Every declared permission, in registration order.
    #[must_use]
    pub fn all(&self) -> &[PermissionDef] {
        &self.permissions
    }

    /// Whether a permission key is declared.
    #[must_use]
    pub fn contains(&self, key: &str) -> bool {
        self.permissions
            .iter()
            .any(|permission| permission.key == key)
    }
}

/// A page component a module renders, and the Rust type that provides its props.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageContractDef {
    /// Inertia component name, such as `Notes/Index`.
    pub component: String,
    /// The TypeScript-facing Rust prop type, such as `NotesIndexProps`.
    pub rust_type: String,
    /// The module that owns the page.
    pub module_id: String,
}

impl PageContractDef {
    /// Declare a page contract.
    #[must_use]
    pub fn new(
        component: impl Into<String>,
        rust_type: impl Into<String>,
        module_id: impl Into<String>,
    ) -> Self {
        Self {
            component: component.into(),
            rust_type: rust_type.into(),
            module_id: module_id.into(),
        }
    }
}

/// The page contracts declared by the installed modules.
#[derive(Debug, Clone, Default)]
pub struct PageContractRegistry {
    contracts: Vec<PageContractDef>,
}

impl PageContractRegistry {
    /// Declare a page contract.
    pub fn register(&mut self, contract: PageContractDef) -> &mut Self {
        self.contracts.push(contract);
        self
    }

    /// Every declared contract, in registration order.
    #[must_use]
    pub fn all(&self) -> &[PageContractDef] {
        &self.contracts
    }

    /// The contract for a component name, if one is declared.
    #[must_use]
    pub fn component(&self, component: &str) -> Option<&PageContractDef> {
        self.contracts
            .iter()
            .find(|contract| contract.component == component)
    }
}

/// `Registrar` extension that exposes the [`ModuleRegistry`] builder.
pub trait ModuleRegistryExt {
    /// The module registry collected during `register`.
    fn modules(&mut self) -> &mut ModuleRegistry;
}

impl ModuleRegistryExt for Registrar {
    fn modules(&mut self) -> &mut ModuleRegistry {
        self.builder::<ModuleRegistry>()
    }
}

/// `Registrar` extension that exposes the [`NavigationRegistry`] builder.
pub trait NavigationRegistryExt {
    /// The navigation registry collected during `register`.
    fn navigation(&mut self) -> &mut NavigationRegistry;
}

impl NavigationRegistryExt for Registrar {
    fn navigation(&mut self) -> &mut NavigationRegistry {
        self.builder::<NavigationRegistry>()
    }
}

/// `Registrar` extension that exposes the [`PermissionRegistry`] builder.
pub trait PermissionRegistryExt {
    /// The permission registry collected during `register`.
    fn permissions(&mut self) -> &mut PermissionRegistry;
}

impl PermissionRegistryExt for Registrar {
    fn permissions(&mut self) -> &mut PermissionRegistry {
        self.builder::<PermissionRegistry>()
    }
}

/// `Registrar` extension that exposes the [`PageContractRegistry`] builder.
pub trait PageContractRegistryExt {
    /// The page contract registry collected during `register`.
    fn page_contracts(&mut self) -> &mut PageContractRegistry;
}

impl PageContractRegistryExt for Registrar {
    fn page_contracts(&mut self) -> &mut PageContractRegistry {
        self.builder::<PageContractRegistry>()
    }
}
