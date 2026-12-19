//! Registries a module contributes to: modules, navigation, permissions, and page contracts.
//!
//! Each registry is a [`Registrar::builder`] type, so modules extend it during
//! [`ServiceProvider::register`](laravel::foundation::ServiceProvider::register)
//! without the application knowing about the module.

use std::collections::{HashMap, HashSet};

use laravel::container::Registrar;
use laravel::http::StatusCode;

use crate::inertia::NavItemDto;
use crate::tenancy::ActorContext;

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

    /// Whether a module with `id` is registered.
    #[must_use]
    pub fn contains(&self, id: &str) -> bool {
        self.modules.iter().any(|module| module.id == id)
    }

    /// Validate module identifiers, declared dependencies, and dependency acyclicity.
    ///
    /// This runs from [`KitCoreServiceProvider::boot`](crate::KitCoreServiceProvider),
    /// so a broken module graph stops the application before it serves a request.
    ///
    /// # Errors
    ///
    /// Returns an error when a module id is duplicated, a dependency is not
    /// installed, or the dependency graph contains a cycle (including a direct
    /// self-dependency).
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

        let mut index_by_id: HashMap<&str, usize> = HashMap::with_capacity(self.modules.len());
        for (index, module) in self.modules.iter().enumerate() {
            index_by_id.insert(module.id.as_str(), index);
        }

        for module in &self.modules {
            for dependency in &module.depends_on {
                if !index_by_id.contains_key(dependency.as_str()) {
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

        let mut state = vec![0_u8; self.modules.len()];
        let mut path = Vec::new();
        for index in 0..self.modules.len() {
            if state[index] == 0 {
                visit_module(
                    index,
                    &self.modules,
                    &index_by_id,
                    &mut state,
                    &mut path,
                )?;
            }
        }

        Ok(())
    }
}

fn visit_module<'a>(
    index: usize,
    modules: &'a [ModuleDescriptor],
    index_by_id: &HashMap<&'a str, usize>,
    state: &mut [u8],
    path: &mut Vec<&'a str>,
) -> laravel::Result<()> {
    match state[index] {
        2 => return Ok(()),
        1 => {
            let id = modules[index].id.as_str();
            let start = path.iter().position(|entry| *entry == id).unwrap_or(0);
            let mut cycle: Vec<&str> = path[start..].to_vec();
            cycle.push(id);
            return Err(laravel::abort_with(
                StatusCode::INTERNAL_SERVER_ERROR,
                format!(
                    "module dependency cycle detected: {}",
                    cycle.join(" -> ")
                ),
            ));
        }
        _ => {}
    }

    state[index] = 1;
    path.push(modules[index].id.as_str());

    for dependency in &modules[index].depends_on {
        if let Some(&dependency_index) = index_by_id.get(dependency.as_str()) {
            visit_module(dependency_index, modules, index_by_id, state, path)?;
        }
    }

    path.pop();
    state[index] = 2;
    Ok(())
}

/// Navigation entries contributed by modules.
#[derive(Debug, Clone, Default)]
pub struct NavigationRegistry {
    items: Vec<NavItemDto>,
}

impl NavigationRegistry {
    /// Add a navigation entry.
    pub fn register(&mut self, item: NavItemDto) -> &mut Self {
        self.items.push(item);
        self
    }

    /// Every registered entry, in registration order.
    #[must_use]
    pub fn all(&self) -> &[NavItemDto] {
        &self.items
    }

    /// The entries `actor` may see, sorted by `order` and then by `id`.
    #[must_use]
    pub fn visible_for(&self, actor: &ActorContext) -> Vec<NavItemDto> {
        let mut visible: Vec<NavItemDto> = self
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

    /// The permissions declared by `module_id`, in registration order.
    #[must_use]
    pub fn for_module(&self, module_id: &str) -> Vec<PermissionDef> {
        self.permissions
            .iter()
            .filter(|permission| permission.module_id == module_id)
            .cloned()
            .collect()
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

/// `Registrar` extension exposing the [`ModuleRegistry`] builder.
pub trait ModuleRegistryExt {
    /// The module registry collected during `register`.
    fn modules(&mut self) -> &mut ModuleRegistry;
}

impl ModuleRegistryExt for Registrar {
    fn modules(&mut self) -> &mut ModuleRegistry {
        self.builder::<ModuleRegistry>()
    }
}

/// `Registrar` extension exposing the [`NavigationRegistry`] builder.
pub trait NavigationRegistryExt {
    /// The navigation registry collected during `register`.
    fn navigation(&mut self) -> &mut NavigationRegistry;
}

impl NavigationRegistryExt for Registrar {
    fn navigation(&mut self) -> &mut NavigationRegistry {
        self.builder::<NavigationRegistry>()
    }
}

/// `Registrar` extension exposing the [`PermissionRegistry`] builder.
pub trait PermissionRegistryExt {
    /// The permission registry collected during `register`.
    fn permissions(&mut self) -> &mut PermissionRegistry;
}

impl PermissionRegistryExt for Registrar {
    fn permissions(&mut self) -> &mut PermissionRegistry {
        self.builder::<PermissionRegistry>()
    }
}

/// `Registrar` extension exposing the [`PageContractRegistry`] builder.
pub trait PageContractRegistryExt {
    /// The page contract registry collected during `register`.
    fn page_contracts(&mut self) -> &mut PageContractRegistry;
}

impl PageContractRegistryExt for Registrar {
    fn page_contracts(&mut self) -> &mut PageContractRegistry {
        self.builder::<PageContractRegistry>()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tenancy::{ActorContext, UserId};

    fn module(id: &str, depends_on: &[&str]) -> ModuleDescriptor {
        ModuleDescriptor::new(id, "0.1.0", depends_on.iter().copied())
    }

    #[test]
    fn module_registry_accepts_valid_dag_and_reports_ids() {
        let mut registry = ModuleRegistry::default();
        registry
            .register(module("c", &["b"]))
            .register(module("b", &["a"]))
            .register(module("a", &[]));
        assert_eq!(registry.ids(), vec!["c", "b", "a"]);
        assert!(registry.contains("b"));
        assert!(!registry.contains("missing"));
        assert_eq!(registry.modules().len(), 3);
        assert!(registry.validate().is_ok());
    }

    #[test]
    fn module_registry_accepts_a_diamond_dag() {
        // d -> [b, c], b -> [a], c -> [a]: `a` is reached twice through
        // different paths but is not a cycle, so boot must accept it.
        let mut registry = ModuleRegistry::default();
        registry
            .register(module("d", &["b", "c"]))
            .register(module("b", &["a"]))
            .register(module("c", &["a"]))
            .register(module("a", &[]));
        assert!(registry.validate().is_ok());
        assert_eq!(registry.ids(), vec!["d", "b", "c", "a"]);
    }

    #[test]
    fn module_registry_rejects_a_prefix_that_enters_a_cycle() {
        // d -> a -> b -> a: the acyclic prefix must not hide the cycle behind it.
        let mut registry = ModuleRegistry::default();
        registry
            .register(module("d", &["a"]))
            .register(module("a", &["b"]))
            .register(module("b", &["a"]));
        let error = registry.validate().unwrap_err().to_string();
        assert!(error.contains("cycle"), "{error}");
        assert!(error.contains("a -> b -> a"), "{error}");
        assert!(
            !error.contains("d -> a"),
            "the acyclic prefix is not part of the reported cycle: {error}"
        );
    }

    #[test]
    fn module_registry_rejects_duplicates_missing_dependencies_and_cycles() {
        let mut duplicate = ModuleRegistry::default();
        duplicate.register(module("a", &[])).register(module("a", &[]));
        let error = duplicate.validate().unwrap_err().to_string();
        assert!(error.contains("duplicate"), "{error}");
        assert!(error.contains('a'), "{error}");

        let mut missing = ModuleRegistry::default();
        missing.register(module("a", &["missing-mod"]));
        let error = missing.validate().unwrap_err().to_string();
        assert!(error.contains("missing-mod"), "{error}");

        let mut self_cycle = ModuleRegistry::default();
        self_cycle.register(module("a", &["a"]));
        let error = self_cycle.validate().unwrap_err().to_string();
        assert!(error.contains("a -> a"), "{error}");

        let mut two_cycle = ModuleRegistry::default();
        two_cycle
            .register(module("a", &["b"]))
            .register(module("b", &["a"]));
        let error = two_cycle.validate().unwrap_err().to_string();
        assert!(
            error.contains("a -> b -> a") || error.contains("b -> a -> b"),
            "{error}"
        );

        let mut three_cycle = ModuleRegistry::default();
        three_cycle
            .register(module("a", &["b"]))
            .register(module("b", &["c"]))
            .register(module("c", &["a"]));
        let error = three_cycle.validate().unwrap_err().to_string();
        assert!(
            error.contains("a -> b -> c -> a")
                || error.contains("b -> c -> a -> b")
                || error.contains("c -> a -> b -> c"),
            "{error}"
        );
    }

    #[test]
    fn navigation_filters_by_permission_and_sorts_by_order_then_id() {
        let actor = ActorContext::authenticated(UserId::new(), "Ada", "ada@example.test")
            .with_permissions(["notes.view"]);
        let mut navigation = NavigationRegistry::default();
        navigation
            .register(NavItemDto::new("b", "mod", "B", "/b", "b-icon", None, 20))
            .register(NavItemDto::new(
                "a",
                "mod",
                "A",
                "/a",
                "a-icon",
                Some("notes.view".to_owned()),
                20,
            ))
            .register(NavItemDto::new(
                "secret",
                "mod",
                "Secret",
                "/secret",
                "lock",
                Some("admin.view".to_owned()),
                1,
            ))
            .register(NavItemDto::new("first", "mod", "First", "/first", "home", None, 10));
        assert_eq!(navigation.all().len(), 4);

        let visible = navigation.visible_for(&actor);
        let ids: Vec<&str> = visible.iter().map(|item| item.id.as_str()).collect();
        assert_eq!(ids, vec!["first", "a", "b"]);

        let anonymous = ActorContext::anonymous();
        let anonymous_visible = navigation.visible_for(&anonymous);
        let ids: Vec<&str> = anonymous_visible
            .iter()
            .map(|item| item.id.as_str())
            .collect();
        assert_eq!(ids, vec!["first", "b"]);
    }

    #[test]
    fn permission_registry_filters_by_module() {
        let mut permissions = PermissionRegistry::default();
        permissions
            .register(PermissionDef::new("notes.view", "notes", "View notes"))
            .register(PermissionDef::new("notes.create", "notes", "Create notes"))
            .register(PermissionDef::new("billing.manage", "billing", "Manage billing"));
        assert_eq!(permissions.all().len(), 3);
        assert!(permissions.contains("notes.view"));
        assert!(!permissions.contains("missing"));
        let notes = permissions.for_module("notes");
        assert_eq!(notes.len(), 2);
        assert_eq!(notes[0], PermissionDef::new("notes.view", "notes", "View notes"));
        assert_eq!(notes[1], PermissionDef::new("notes.create", "notes", "Create notes"));
        assert!(permissions.for_module("missing").is_empty());
    }

    #[test]
    fn page_contract_registry_looks_up_component() {
        let mut contracts = PageContractRegistry::default();
        contracts
            .register(PageContractDef::new("Notes/Index", "NotesIndexProps", "notes"))
            .register(PageContractDef::new("Notes/Edit", "NotesEditProps", "notes"));
        assert_eq!(contracts.all().len(), 2);
        let found = contracts.component("Notes/Index").unwrap();
        assert_eq!(found.rust_type, "NotesIndexProps");
        assert_eq!(found.module_id, "notes");
        assert!(contracts.component("Missing/Page").is_none());
    }
}
