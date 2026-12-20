//! Thin, in-house, pure-Rust typed Stripe billing adapter.
//!
//! [`StripeBillingProvider`] implements
//! [`kit_core::billing::BillingProvider`] over plain `reqwest` + `rustls`
//! with:
//!
//! - a pinned `Stripe-Version` header ([`PINNED_STRIPE_VERSION`]);
//! - fail-closed HMAC-SHA256 webhook verification ([`verify_stripe_webhook_at`]);
//! - deterministic form-pair flattening and path-segment percent-encoding
//!   ([`flatten_form_pairs`], [`encode_path_segment`]);
//! - integer minor-unit money end to end, rejecting amounts outside the
//!   JavaScript-safe integer range;
//! - secret-redacting `Debug` implementations.
//!
//! No `laravel-cashier`, `icu_*`, `printpdf`, `native-tls`, or `openssl-sys`
//! dependency is pulled in.

#![forbid(unsafe_code)]

mod client;
mod config;
mod form;
mod webhook;

pub use client::{MAX_SAFE_MINOR_UNITS, StripeBillingProvider};
pub use config::{
    DEFAULT_API_BASE_URL, DEFAULT_TIMEOUT, DEFAULT_WEBHOOK_TOLERANCE_SECS, PINNED_STRIPE_VERSION,
    StripeConfig,
};
pub use form::{
    FormValue, encode_form_body, encode_path_segment, encode_path_segment_checked,
    flatten_form_pairs, flatten_json_object, validate_path_segment,
};
pub use webhook::verify_stripe_webhook_at;
