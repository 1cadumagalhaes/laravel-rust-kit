//! A Google Cloud Storage driver prototype for `laravel-rust 0.4.0`.
//!
//! `laravel-rust 0.4.0` storage is a closed set: `laravel::storage::Disk` wraps a
//! `pub(crate)` backend enum with only `Local`, `S3` (behind the `s3` feature) and
//! `LaravelCloud` variants, and `StorageManager` has no `extend` hook. There is no public
//! trait to implement, so a GCS driver cannot be plugged into `laravel::storage::disk(..)`.
//! This crate therefore provides:
//!
//! * [`StorageDriver`] — the object-store contract a GCS driver implements.
//! * [`GcsDriver`] — a driver over the GCS JSON API (create/read/metadata/list/delete).
//! * [`TenantScopedDisk`] — a decorator that pins every key under `tenants/{account_id}/`
//!   and rejects path traversal.
//! * [`v4`] — a complete `GOOG4-RSA-SHA256` V4 signed URL generator with a pluggable
//!   [`UrlSigner`] (local service-account RSA key, or keyless IAM `signBlob`).
//! * [`GcsStorageServiceProvider`] — a Laravel service provider that binds the driver in the
//!   container next to the framework's own disks.
//!
//! See `COMPARISON.md` for the measured three-way comparison that motivates this shape.
//!
//! ```no_run
//! # async fn example() -> Result<(), gcs_storage::GcsError> {
//! use gcs_storage::{GcsConfig, GcsDriver, StorageDriver, TenantScopedDisk};
//!
//! let driver = GcsDriver::new(GcsConfig::new("my-bucket").anonymous())?;
//! let disk = TenantScopedDisk::new("0192f0c4-...", driver)?;
//!
//! disk.put("avatars/bob.png", bytes::Bytes::from_static(b"png"), Some("image/png")).await?;
//! assert!(disk.exists("avatars/bob.png").await?);
//! # Ok(()) }
//! ```

#![deny(missing_docs)]

pub mod auth;
pub mod driver;
pub mod error;
pub mod path;
pub mod provider;
pub mod signer;
pub mod tenant;
pub mod v4;

pub use auth::{AccessTokenSource, StaticToken};
pub use driver::{ByteStream, GcsAuth, GcsConfig, GcsDriver, ObjectMetadata, StorageDriver};
pub use error::{GcsError, Result};
pub use path::{normalize_object_path, tenant_key, tenant_prefix, validate_account_id};
pub use provider::GcsStorageServiceProvider;
pub use signer::{
    IamSignBlobSigner, ReqwestSignBlobTransport, ServiceAccountRsaSigner, SignBlobRequest,
    SignBlobTransport, UrlSigner,
};
pub use tenant::TenantScopedDisk;
pub use v4::{SignedMethod, SignedUrlRequest, UrlStyle, V4Prepared};
