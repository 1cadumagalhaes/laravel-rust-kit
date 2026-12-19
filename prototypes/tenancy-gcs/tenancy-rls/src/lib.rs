//! Phase 0 P0-D Slice 1A: unified Account schema (UUIDv7), tenant context
//! propagation, and real PostgreSQL 17 row level security with `laravel-rust 0.4.0`.
//!
//! The crate is intentionally small and runnable: domain operations live in
//! [`domain`], tenant transaction helpers in [`db`], HTTP middleware in [`http`],
//! queued jobs in [`jobs`], cache key scoping in [`cache`], and Reverb channel
//! authorization in [`broadcast`].

pub mod broadcast;
pub mod cache;
pub mod db;
pub mod domain;
pub mod http;
pub mod jobs;
pub mod tenant;
