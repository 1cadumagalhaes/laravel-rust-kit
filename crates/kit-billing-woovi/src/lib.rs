//! Thin, in-house, pure-Rust typed Woovi (OpenPix) billing adapter.
//!
//! Implements [`kit_core::billing::BillingProvider`] on top of `reqwest` with
//! rustls (no `native-tls`, no `openssl-sys`, no vendor SDK). It covers Pix
//! one-time charges (`POST /api/v1/charge`), scheduled and Pix Automático
//! subscriptions (`POST /api/v1/subscriptions`), refunds, reconciliation, and
//! webhook verification with either the RSA-SHA256 `x-webhook-signature` header
//! (the Woovi scheme, verified against configured or dynamically fetched public
//! keys) or the HMAC-SHA256 `x-openpix-signature` header.
//!
//! Payer tax identifiers, names, e-mails, and phone numbers are personal data:
//! every type here redacts them from `Debug`, every error message leaves them
//! out, and [`kit_core::billing::CanonicalPayment::provider_customer_id`] is
//! only ever populated from opaque provider identifiers — never from `taxID`.

#![forbid(unsafe_code)]

mod client;
mod config;
mod payer;
mod webhook;

pub use client::{MAX_SAFE_CENTAVOS, WooviBillingProvider};
pub use config::{
    DEFAULT_LIVE_API_BASE_URL, DEFAULT_PUBLIC_KEY_CACHE_TTL, DEFAULT_PUBLIC_KEY_REFRESH_COOLDOWN,
    DEFAULT_SANDBOX_API_BASE_URL, DEFAULT_TIMEOUT, WooviConfig,
};
pub use payer::{WooviCustomerInput, normalize_and_validate_phone, normalize_and_validate_tax_id};
pub use webhook::{
    OPENPIX_SIGNATURE_HEADER, WEBHOOK_SIGNATURE_HEADER, verify_woovi_webhook_hmac,
    verify_woovi_webhook_rsa,
};
