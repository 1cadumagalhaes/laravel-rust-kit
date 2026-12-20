//! Thin, in-house, pure-Rust typed AbacatePay API v2 billing adapter.
//!
//! Implements [`kit_core::billing::BillingProvider`] on top of `reqwest` with
//! rustls (no `abacatepay-rust-sdk`, `native-tls`, or `openssl-sys`). Webhooks
//! verify both `X-Webhook-Secret` (origin) and `X-Webhook-Signature` (body
//! integrity), require `devMode` to match the configured environment, and
//! deduplicate manual redeliveries by canonical fields rather than the
//! provider event id.

#![forbid(unsafe_code)]

mod client;
mod config;
mod payer;
mod webhook;

pub use client::{AbacateEnvelope, AbacatePayBillingProvider};
pub use config::{AbacatePayConfig, DEFAULT_API_BASE_URL, DEFAULT_TIMEOUT};
pub use payer::{AbacateCustomerInput, normalize_and_validate_tax_id};
pub use webhook::{WEBHOOK_SECRET_HEADER, WEBHOOK_SIGNATURE_HEADER, verify_webhook};
