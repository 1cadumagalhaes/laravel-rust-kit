//! Atomic scaffolding, additive module installation, status, and TypeScript
//! type export CLI for `laravel-rust-kit`.

mod embedded_templates {
    include!(concat!(env!("OUT_DIR"), "/embedded_templates.rs"));
}

pub use embedded_templates::VUE_SHELL_FILES;

pub mod errors;
pub mod manifest;
pub mod ops;
pub mod registry;
