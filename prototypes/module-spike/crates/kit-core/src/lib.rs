//! `kit-core`: the versioned foundation that every kit module composes.
//!
//! The crate owns the contracts that are shared across modules and the application shell:
//!
//! - [`ModuleRegistry`], [`NavigationRegistry`], [`PermissionRegistry`], and
//!   [`PageContractRegistry`], each extended through a [`Registrar`](laravel::container::Registrar)
//!   extension trait.
//! - [`ActorContext`], which reads the request actor and enforces permissions.
//! - [`SharedProps`], [`AuthUserProps`], and [`NavItem`], the TypeScript contract of the shell.
//! - [`InertiaPage`] and [`render_page`], which tie a props type to its component name.
//!
//! A module crate depends on `kit-core`, adds [`KitCoreServiceProvider`] from its own
//! `providers()` hook, and registers into the builders from `register()`. The application never
//! names the module: it adds a generated `RegisteredModulesProvider` that adds the module
//! providers, and `Providers::expand` deduplicates the foundation it shares.

mod actor;
mod exports;
mod inertia;
mod provider;
mod registries;
mod types;

pub use actor::{
    ACTOR_EMAIL_HEADER, ACTOR_ID_HEADER, ACTOR_NAME_HEADER, ACTOR_PERMISSIONS_HEADER, ActorContext,
};
pub use exports::export_core_types;
pub use inertia::{InertiaPage, render_page};
pub use provider::{KitCoreBootState, KitCoreServiceProvider, kit_core_boot_count, shared_props};
pub use registries::{
    ModuleDescriptor, ModuleRegistry, ModuleRegistryExt, NavigationRegistry, NavigationRegistryExt,
    PageContractDef, PageContractRegistry, PageContractRegistryExt, PermissionDef,
    PermissionRegistry, PermissionRegistryExt,
};
pub use types::{AuthUserProps, NavItem, SharedProps};
