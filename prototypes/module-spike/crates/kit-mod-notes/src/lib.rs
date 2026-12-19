//! `kit-mod-notes`: a reusable notes module for `laravel-rust 0.4` applications.
//!
//! The crate owns everything that belongs to notes: its Postgres migration, its service, its
//! routes, its permissions, its navigation entry, its page contract, and the TypeScript contract
//! of its DTOs. The application only adds [`NotesServiceProvider`] to its generated module list.
//!
//! ```ignore
//! use laravel::Application;
//!
//! let app = Application::configure()
//!     .with_providers(|providers| {
//!         providers.add(kit_mod_notes::NotesServiceProvider);
//!     })
//!     .create();
//! ```

mod config;
mod exports;
mod provider;
mod service;
mod types;

pub use config::NotesConfig;
pub use exports::export_notes_types;
pub use provider::{NotesServiceProvider, PERMISSION_CREATE, PERMISSION_VIEW, migrations};
pub use service::NotesService;
pub use types::{CreateNote, NoteDto, NotesIndexProps};
