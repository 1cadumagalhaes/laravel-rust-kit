//! Thin, in-house, pure-Rust typed Polar.sh billing adapter.
//!
//! [`PolarBillingProvider`] implements
//! [`kit_core::billing::BillingProvider`] over plain `reqwest` + `rustls`
//! with:
//!
//! - a live/sandbox base URL selected from the configured environment;
//! - fail-closed Standard Webhooks HMAC-SHA256 verification
//!   ([`verify_polar_webhook_at`]);
//! - integer minor-unit money end to end, rejecting amounts outside the
//!   JavaScript-safe integer range;
//! - RFC 3986 path-segment validation and percent-encoding;
//! - secret-redacting `Debug` implementations.
//!
//! No `laravel-cashier`, `icu_*`, `printpdf`, `native-tls`, or `openssl-sys`
//! dependency is pulled in.

#![forbid(unsafe_code)]

mod client;
mod config;
mod webhook;

pub use client::{MAX_SAFE_MINOR_UNITS, PolarBillingProvider};
pub use config::{
    DEFAULT_LIVE_API_BASE_URL, DEFAULT_SANDBOX_API_BASE_URL, DEFAULT_TIMEOUT,
    DEFAULT_WEBHOOK_TOLERANCE_SECS, PolarConfig,
};
pub use webhook::{
    WEBHOOK_ID_HEADER, WEBHOOK_SIGNATURE_HEADER, WEBHOOK_TIMESTAMP_HEADER, verify_polar_webhook_at,
};
