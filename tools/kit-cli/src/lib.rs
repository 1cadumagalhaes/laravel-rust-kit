//! Atomic scaffolding, additive module installation, status, and TypeScript
//! type export CLI for `laravel-rust-kit`.

#![forbid(unsafe_code)]

mod embedded_templates {
    include!(concat!(env!("OUT_DIR"), "/embedded_templates.rs"));
}

pub use embedded_templates::{
    LANDING_FILES, REACT_SHELL_FILES, SVELTE_SHELL_FILES, VUE_SHELL_FILES,
};

pub mod errors;
pub mod landing;
pub mod manifest;
pub mod ops;
pub mod registry;
