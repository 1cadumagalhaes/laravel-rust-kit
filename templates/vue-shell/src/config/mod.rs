//! Typed config files.
//!
//! A module named after the section that it replaces, holding one
//! `#[config::section]` function. Sections without a file fall back to their
//! `from_env` defaults.

mod database;
pub mod kit;
pub mod telemetry;
