//! Storage drivers (`local`, S3-compatible AWS SigV4, Google Cloud Storage V4)
//! and PostgreSQL 17 tenant-scoped storage metadata for `laravel-rust-kit`.

#![forbid(unsafe_code)]

pub mod config;
pub mod dto;
pub mod encoding;
pub mod exports;
pub mod gcs;
pub mod http;
pub mod local;
#[cfg(feature = "postgres")]
pub mod provider;
pub mod s3;
#[cfg(feature = "postgres")]
pub mod service;
pub mod shared;

pub use config::{
    AUDIT_OBJECT_DELETED, AUDIT_OBJECT_UPLOADED, MODULE_ID, PERM_STORAGE_DELETE,
    PERM_STORAGE_READ, PERM_STORAGE_WRITE, STORAGE_PERMISSIONS, StorageConfig,
    build_driver_from_env,
};
pub use dto::{
    SignedUrlDto, StorageDriverKindDto, StorageIndexPageProps, StorageObjectDto,
};
pub use exports::{STORAGE_TYPE_FILES, export_storage_types};
pub use shared::{SharedStorageDriver, StorageDriverKind};

#[cfg(feature = "postgres")]
pub use provider::{StorageServiceProvider, migrations};
#[cfg(feature = "postgres")]
pub use service::{StoragePrivacyHook, StorageService, StorageServiceError};
