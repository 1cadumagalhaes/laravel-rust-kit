//! Storage configuration, permission/audit constants, and environment-driven driver wiring.

use std::path::PathBuf;
use std::sync::Arc;

use kit_core::storage::{MAX_SIGNED_URL_SECONDS, StorageError, StorageResult};
use laravel::config::{Config, Env};
use serde::{Deserialize, Serialize};

use crate::gcs::{
    GcsAuth, GcsConfig, GcsStorageDriver, GcsUrlStyle, ServiceAccountRsaSigner,
};
use crate::local::{LocalStorageConfig, LocalStorageDriver};
use crate::s3::{S3Config, S3StorageDriver};
use crate::shared::{SharedStorageDriver, StorageDriverKind};

/// Canonical module identifier.
pub const MODULE_ID: &str = "storage";
/// Permission required to read objects and view the storage page.
pub const PERM_STORAGE_READ: &str = "storage.read";
/// Permission required to upload objects and mint upload URLs.
pub const PERM_STORAGE_WRITE: &str = "storage.write";
/// Permission required to delete objects.
pub const PERM_STORAGE_DELETE: &str = "storage.delete";
/// All permissions the storage module registers.
pub const STORAGE_PERMISSIONS: [&str; 3] =
    [PERM_STORAGE_READ, PERM_STORAGE_WRITE, PERM_STORAGE_DELETE];
/// Audit action emitted when an object is uploaded.
pub const AUDIT_OBJECT_UPLOADED: &str = "storage.object.uploaded";
/// Audit action emitted when an object is deleted.
pub const AUDIT_OBJECT_DELETED: &str = "storage.object.deleted";
/// Default signed URL lifetime in seconds.
pub const DEFAULT_SIGNED_URL_TTL_SECS: u64 = 900;
/// Default maximum upload size (10 MiB).
pub const DEFAULT_MAX_UPLOAD_BYTES: u64 = 10 * 1024 * 1024;
/// Default route prefix.
pub const DEFAULT_ROUTE_PREFIX: &str = "/storage";

/// Storage module configuration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StorageConfig {
    /// Active storage driver kind.
    pub driver: StorageDriverKind,
    /// Default signed URL lifetime in seconds.
    pub default_signed_url_ttl_secs: u64,
    /// Maximum accepted upload size in bytes.
    pub max_upload_bytes: u64,
    /// Route prefix for storage pages and endpoints.
    pub route_prefix: String,
}

impl Default for StorageConfig {
    fn default() -> Self {
        Self {
            driver: StorageDriverKind::Local,
            default_signed_url_ttl_secs: DEFAULT_SIGNED_URL_TTL_SECS,
            max_upload_bytes: DEFAULT_MAX_UPLOAD_BYTES,
            route_prefix: DEFAULT_ROUTE_PREFIX.to_owned(),
        }
    }
}

impl StorageConfig {
    /// Read the storage configuration from environment variables, failing closed on unknown
    /// drivers or malformed numbers.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError::Config`] for an unknown `STORAGE_DRIVER`, out-of-range TTL, zero
    /// upload cap, malformed numeric values, or a route prefix that does not start with `/`.
    pub fn from_env(env: &Env) -> StorageResult<Self> {
        let driver = match env_str(env, "STORAGE_DRIVER") {
            Some(raw) => raw.parse::<StorageDriverKind>()?,
            None => StorageDriverKind::Local,
        };
        let default_signed_url_ttl_secs = match env_str(env, "STORAGE_SIGNED_URL_TTL_SECS") {
            Some(raw) => parse_u64(env, "STORAGE_SIGNED_URL_TTL_SECS", &raw)?,
            None => DEFAULT_SIGNED_URL_TTL_SECS,
        };
        if default_signed_url_ttl_secs == 0 || default_signed_url_ttl_secs > MAX_SIGNED_URL_SECONDS {
            return Err(StorageError::Config(format!(
                "STORAGE_SIGNED_URL_TTL_SECS must be between 1 and {MAX_SIGNED_URL_SECONDS}"
            )));
        }
        let max_upload_bytes = match env_str(env, "STORAGE_MAX_UPLOAD_BYTES") {
            Some(raw) => parse_u64(env, "STORAGE_MAX_UPLOAD_BYTES", &raw)?,
            None => DEFAULT_MAX_UPLOAD_BYTES,
        };
        if max_upload_bytes == 0 {
            return Err(StorageError::Config(
                "STORAGE_MAX_UPLOAD_BYTES must be greater than zero".to_owned(),
            ));
        }
        let route_prefix = env_str(env, "STORAGE_ROUTE_PREFIX")
            .unwrap_or_else(|| DEFAULT_ROUTE_PREFIX.to_owned());
        if !route_prefix.starts_with('/') || route_prefix.contains(char::is_whitespace) {
            return Err(StorageError::Config(format!(
                "STORAGE_ROUTE_PREFIX `{route_prefix}` must start with `/` and contain no whitespace"
            )));
        }
        Ok(Self {
            driver,
            default_signed_url_ttl_secs,
            max_upload_bytes,
            route_prefix: route_prefix.trim_end_matches('/').to_owned(),
        })
    }
}

/// Build the configured storage driver from `STORAGE_*` environment variables.
///
/// # Errors
///
/// Fails when required driver settings are missing, the driver is `custom`, or a number/boolean
/// /style value is malformed.
pub fn build_driver_from_env(env: &Env) -> StorageResult<SharedStorageDriver> {
    let config = StorageConfig::from_env(env)?;
    match config.driver {
        StorageDriverKind::Local => {
            let root = env_str(env, "STORAGE_LOCAL_ROOT")
                .unwrap_or_else(|| "storage/app/private".to_owned());
            let signing_secret = env_str(env, "STORAGE_LOCAL_SIGNING_SECRET").ok_or_else(|| {
                StorageError::Config(
                    "STORAGE_LOCAL_SIGNING_SECRET is required for the local storage driver"
                        .to_owned(),
                )
            })?;
            if signing_secret.len() < 32 {
                return Err(StorageError::Config(
                    "STORAGE_LOCAL_SIGNING_SECRET must be at least 32 bytes".to_owned(),
                ));
            }
            let base_url = env_str(env, "STORAGE_LOCAL_BASE_URL")
                .or_else(|| env_str(env, "APP_URL"))
                .unwrap_or_else(|| "http://localhost".to_owned());
            let driver = LocalStorageDriver::new(LocalStorageConfig {
                root: PathBuf::from(root),
                signing_secret,
                base_url,
            })?;
            Ok(SharedStorageDriver::from_local(driver))
        }
        StorageDriverKind::S3 => {
            let bucket = required(env, "STORAGE_S3_BUCKET")?;
            let region =
                env_str(env, "STORAGE_S3_REGION").unwrap_or_else(|| "us-east-1".to_owned());
            let access_key_id = required(env, "STORAGE_S3_ACCESS_KEY_ID")?;
            let secret_access_key = required(env, "STORAGE_S3_SECRET_ACCESS_KEY")?;
            let path_style = match env_str(env, "STORAGE_S3_PATH_STYLE") {
                Some(raw) => parse_bool(env, "STORAGE_S3_PATH_STYLE", &raw)?,
                None => false,
            };
            let mut s3 = S3Config::new(bucket, region, access_key_id, secret_access_key)
                .with_path_style(path_style);
            if let Some(endpoint) = env_str(env, "STORAGE_S3_ENDPOINT") {
                s3 = s3.with_endpoint(endpoint);
            }
            if let Some(token) = env_str(env, "STORAGE_S3_SESSION_TOKEN") {
                s3 = s3.with_session_token(token);
            }
            Ok(SharedStorageDriver::new(S3StorageDriver::new(s3)?))
        }
        StorageDriverKind::Gcs => {
            let bucket = required(env, "STORAGE_GCS_BUCKET")?;
            let endpoint = env_str(env, "STORAGE_GCS_ENDPOINT")
                .unwrap_or_else(|| "https://storage.googleapis.com".to_owned());
            let url_style = match env_str(env, "STORAGE_GCS_URL_STYLE") {
                Some(raw) => match raw.trim().to_ascii_lowercase().as_str() {
                    "path_style" | "path-style" | "path" => GcsUrlStyle::PathStyle,
                    "virtual_hosted_style" | "virtual-hosted-style" | "virtual" => {
                        GcsUrlStyle::VirtualHostedStyle
                    }
                    "custom_endpoint" | "custom-endpoint" | "custom" => {
                        GcsUrlStyle::CustomEndpoint(endpoint.clone())
                    }
                    other => {
                        return Err(StorageError::Config(format!(
                            "unknown STORAGE_GCS_URL_STYLE `{other}`"
                        )));
                    }
                },
                None => GcsUrlStyle::PathStyle,
            };
            let signer: Option<Arc<dyn crate::gcs::GcsUrlSigner>> =
                if let Some(json) = env_str(env, "STORAGE_GCS_SERVICE_ACCOUNT_JSON") {
                    let document = if json.trim_start().starts_with('{') {
                        json
                    } else {
                        std::fs::read_to_string(&json).map_err(|err| {
                            StorageError::Config(format!(
                                "failed to read STORAGE_GCS_SERVICE_ACCOUNT_JSON file: {err}"
                            ))
                        })?
                    };
                    Some(Arc::new(ServiceAccountRsaSigner::from_service_account_json(
                        &document,
                    )?))
                } else if let Some(email) = env_str(env, "STORAGE_GCS_CLIENT_EMAIL") {
                    let pem = env_str(env, "STORAGE_GCS_PRIVATE_KEY")
                        .or_else(|| env_str(env, "STORAGE_GCS_PRIVATE_KEY_PEM"))
                        .ok_or_else(|| {
                            StorageError::Config(
                                "STORAGE_GCS_PRIVATE_KEY is required when STORAGE_GCS_CLIENT_EMAIL is set"
                                    .to_owned(),
                            )
                        })?;
                    let pem = pem.replace("\\n", "\n");
                    Some(Arc::new(ServiceAccountRsaSigner::from_pem(email, &pem)?))
                } else {
                    None
                };
            let auth = if let Some(token) = env_str(env, "STORAGE_GCS_BEARER_TOKEN")
                .or_else(|| env_str(env, "STORAGE_GCS_ACCESS_TOKEN"))
            {
                GcsAuth::Bearer(token)
            } else {
                GcsAuth::Anonymous
            };
            let mut gcs = GcsConfig::new(bucket)
                .endpoint(endpoint)
                .url_style(url_style);
            gcs.auth = auth;
            gcs.signer = signer;
            Ok(SharedStorageDriver::new(GcsStorageDriver::new(gcs)?))
        }
        StorageDriverKind::Custom => Err(StorageError::Config(
            "the custom storage driver must be supplied programmatically".to_owned(),
        )),
    }
}

/// Read a non-empty environment string.
fn env_str(env: &Env, key: &str) -> Option<String> {
    env.get::<String>(key)
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
}

fn required(env: &Env, key: &str) -> StorageResult<String> {
    env_str(env, key)
        .ok_or_else(|| StorageError::Config(format!("`{key}` is required")))
}

fn parse_u64(env: &Env, key: &str, raw: &str) -> StorageResult<u64> {
    let _ = env;
    raw.parse::<u64>().map_err(|_| {
        StorageError::Config(format!("`{key}` is set to `{raw}`, which is not a valid integer"))
    })
}

fn parse_bool(env: &Env, key: &str, raw: &str) -> StorageResult<bool> {
    let _ = env;
    match raw.trim().to_ascii_lowercase().as_str() {
        "1" | "true" | "yes" | "on" => Ok(true),
        "0" | "false" | "no" | "off" => Ok(false),
        _ => Err(StorageError::Config(format!(
            "`{key}` is set to `{raw}`, which is not a valid boolean"
        ))),
    }
}

/// Read [`StorageConfig`] from the application config container, falling back to defaults.
#[must_use]
pub fn configured_storage(config: &Config) -> StorageConfig {
    config.section::<StorageConfig>().clone()
}
