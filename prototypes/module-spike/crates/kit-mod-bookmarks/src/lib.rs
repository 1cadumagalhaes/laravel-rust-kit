//! `kit-mod-bookmarks`: a reusable bookmarks module for `laravel-rust 0.4` applications.
//!
//! The crate owns everything that belongs to bookmarks: its Postgres migration, its service, its
//! routes, its permissions, its navigation entry, its page contract, and the TypeScript contract
//! of its DTOs. The application only adds [`BookmarksServiceProvider`] to its generated module
//! list.
//!
//! ```ignore
//! use laravel::Application;
//!
//! let app = Application::configure()
//!     .with_providers(|providers| {
//!         providers.add(kit_mod_bookmarks::BookmarksServiceProvider);
//!     })
//!     .create();
//! ```

mod config;
mod exports;
mod provider;
mod service;
mod types;

pub use config::BookmarksConfig;
pub use exports::export_bookmarks_types;
pub use provider::{BookmarksServiceProvider, PERMISSION_CREATE, PERMISSION_VIEW, migrations};
pub use service::BookmarksService;
pub use types::{BookmarkDto, BookmarksIndexProps, CreateBookmark};
