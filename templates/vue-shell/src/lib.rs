//! `app`: the source-owned shell around the kit's reusable module crates.
//!
//! Everything under `src/` is owned and edited by the developer, except the two
//! generated files: `src/modules/registered.rs` lists the installed module
//! providers and `src/policies/registered.rs` lists their policies. Both are
//! rewritten by `kit-cli add`.

pub mod app;
pub mod config;
pub mod http;
pub mod modules;
pub mod policies;
pub mod routes;
pub mod testing;

pub use app::{configure, create};
