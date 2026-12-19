//! `app`: the source-owned shell around the kit's reusable module crates.
//!
//! Everything under `src/` is owned and edited by the developer. The only generated file is
//! `src/modules/registered.rs`, and it lists module providers and nothing else.

pub mod app;
pub mod modules;
pub mod policies;
pub mod testing;

pub use app::configure;
