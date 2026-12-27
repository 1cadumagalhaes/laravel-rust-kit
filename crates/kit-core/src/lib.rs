//! Core kernel contracts for `laravel-rust-kit`.
//!
//! `kit-core` holds the shared, runtime-agnostic contracts that host
//! applications and first-party module crates build on:
//!
//! - [`provider`] — the `KitCoreServiceProvider` and boot counters;
//! - [`registries`] — module dependency validation, navigation, permissions,
//!   and Inertia page contracts;
//! - [`extensions`] — audit and privacy extension points;
//! - [`i18n`] — locale/timezone context and the RFC 3339 `IsoDateTime`;
//! - [`tenancy`] — account/user identifiers, account modes, actor context,
//!   PostgreSQL RLS transactions, tenant-scoped cache, and Reverb channels;
//! - [`controls`] — distinct entitlement, authorization, release, and
//!   experiment contracts;
//! - [`billing`] — provider-neutral billing capability matrix, money, DTOs,
//!   webhook verification, and dedup keys;
//! - [`mail`] — transactional auth mail contracts over `laravel::mail`;
//! - [`mail_postmark`] — the `postmark` mail transport and its driver;
//! - [`storage`] — tenant-scoped storage driver abstraction and key safety;
//! - [`inertia`] — shared Inertia shell DTOs;
//! - [`exports`] — deterministic TypeScript type export.

#![forbid(unsafe_code)]

pub mod billing;
pub mod controls;
pub mod exports;
pub mod extensions;
pub mod i18n;
pub mod inertia;
pub mod mail;
pub mod mail_postmark;
pub mod provider;
pub mod registries;
pub mod storage;
pub mod tenancy;

pub use billing::*;
pub use controls::*;
pub use exports::*;
pub use extensions::*;
pub use i18n::*;
pub use inertia::*;
pub use mail::*;
pub use mail_postmark::*;
pub use provider::*;
pub use registries::*;
pub use storage::*;
pub use tenancy::*;
