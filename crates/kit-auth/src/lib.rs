//! Native authentication for `laravel-rust-kit`.
//!
//! `kit-auth` implements email/password auth, magic links, WebAuthn passkeys,
//! TOTP multi-factor authentication, social login, session management, and
//! privacy hooks on `laravel-rust =0.4.0` without wrapping Fortify. Every user
//! and passkey identifier is a UUIDv7; `i64` auth ids are never used.

#![forbid(unsafe_code)]

pub mod audit;
pub mod config;
pub mod dto;
pub mod error;
pub mod magic_link;
pub mod mail;
pub mod passkeys;
pub mod password;
pub mod permissions;
pub mod privacy;
pub mod provider;
pub mod sessions;
pub mod social;
pub mod totp;
pub mod user;

pub use audit::*;
pub use config::*;
pub use dto::*;
pub use error::*;
pub use magic_link::*;
pub use mail::*;
pub use passkeys::*;
pub use password::*;
pub use permissions::*;
pub use privacy::*;
pub use provider::*;
pub use sessions::*;
pub use social::*;
pub use totp::*;
pub use user::*;

laravel::db::migrations!(pub fn migrations = "database/migrations");
