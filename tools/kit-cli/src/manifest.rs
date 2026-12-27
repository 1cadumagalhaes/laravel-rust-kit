use std::collections::BTreeMap;
use std::path::{Component, Path};

use serde::{Deserialize, Serialize};

use crate::errors::KitError;

pub const MANIFEST_SCHEMA_VERSION: u32 = 1;

pub const VALID_ACCOUNT_MODES: &[&str] = &["personal_only", "organizations_only", "both"];
pub const VALID_FRONTENDS: &[&str] = &["vue", "react", "svelte"];
pub const VALID_MAIL_DRIVERS: &[&str] = &["log", "smtp", "resend", "ses", "postmark"];

/// Reject empty paths, backslashes, absolute paths, `.`/`..`, and platform prefixes.
///
/// # Errors
///
/// Returns [`KitError::InvalidManifest`] when `raw` is not a strictly relative
/// forward-slash path containing only normal components.
pub fn validate_relative_path(raw: &str, field: &str) -> Result<(), KitError> {
    if raw.is_empty() {
        return Err(KitError::InvalidManifest {
            message: format!("empty path in {field}"),
        });
    }
    if raw.contains('\\') {
        return Err(KitError::InvalidManifest {
            message: format!("unsafe path `{raw}` in {field}: backslashes are not allowed"),
        });
    }
    let path = Path::new(raw);
    let mut saw_normal = false;
    for component in path.components() {
        match component {
            Component::Normal(_) => saw_normal = true,
            _ => {
                return Err(KitError::InvalidManifest {
                    message: format!(
                        "unsafe path `{raw}` in {field}: must be strictly relative without `.`, `..`, or prefixes"
                    ),
                });
            }
        }
    }
    if !saw_normal {
        return Err(KitError::InvalidManifest {
            message: format!("unsafe path `{raw}` in {field}"),
        });
    }
    Ok(())
}

/// Validate an application slug (non-empty lowercase ASCII alphanumeric + `-`/`_`,
/// starting with a lowercase ASCII letter).
///
/// # Errors
///
/// Returns [`KitError::InvalidOption`] when `slug` violates the naming rules.
pub fn validate_app_slug(slug: &str) -> Result<(), KitError> {
    let mut chars = slug.bytes();
    let Some(first) = chars.next() else {
        return Err(KitError::InvalidOption {
            message: "appSlug must not be empty".to_owned(),
        });
    };
    if !first.is_ascii_lowercase() {
        return Err(KitError::InvalidOption {
            message: format!(
                "invalid appSlug `{slug}`: must start with a lowercase ASCII letter (a-z)"
            ),
        });
    }
    for byte in chars {
        if !(byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-' || byte == b'_') {
            return Err(KitError::InvalidOption {
                message: format!(
                    "invalid appSlug `{slug}`: only lowercase ASCII letters, digits, `-`, and `_` are allowed"
                ),
            });
        }
    }
    Ok(())
}

/// `.kit/manifest.json` — the kit-owned record of what was generated/installed.
///
/// `BTreeMap` is used for both maps so serialization order is deterministic.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Manifest {
    pub schema_version: u32,
    pub kit_version: String,
    pub app_name: String,
    pub app_slug: String,
    pub frontend: String,
    pub account_mode: String,
    pub mail_driver: String,
    pub billing_providers: Vec<String>,
    pub installed_modules: Vec<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub landing: bool,
    pub managed_files: BTreeMap<String, String>,
    pub scaffold_files: BTreeMap<String, Vec<String>>,
}

impl Manifest {
    /// Parse and validate `.kit/manifest.json`.
    ///
    /// # Errors
    ///
    /// Returns [`KitError::InvalidManifest`] for malformed JSON, invalid
    /// `appSlug`/`frontend`/`accountMode`/`mailDriver`, or unsafe paths, and
    /// [`KitError::UnsupportedSchemaVersion`] when `schemaVersion != 1`.
    pub fn parse(raw: &str) -> Result<Self, KitError> {
        let manifest: Manifest =
            serde_json::from_str(raw).map_err(|err| KitError::InvalidManifest {
                message: format!("cannot parse .kit/manifest.json: {err}"),
            })?;
        if manifest.schema_version != MANIFEST_SCHEMA_VERSION {
            return Err(KitError::UnsupportedSchemaVersion {
                found: manifest.schema_version,
            });
        }
        validate_app_slug(&manifest.app_slug).map_err(|err| KitError::InvalidManifest {
            message: err.to_string(),
        })?;
        if !VALID_ACCOUNT_MODES.contains(&manifest.account_mode.as_str()) {
            return Err(KitError::InvalidManifest {
                message: format!(
                    "invalid accountMode `{}` (expected one of: {})",
                    manifest.account_mode,
                    VALID_ACCOUNT_MODES.join(", ")
                ),
            });
        }
        if !VALID_MAIL_DRIVERS.contains(&manifest.mail_driver.as_str()) {
            return Err(KitError::InvalidManifest {
                message: format!(
                    "invalid mailDriver `{}` (expected one of: {})",
                    manifest.mail_driver,
                    VALID_MAIL_DRIVERS.join(", ")
                ),
            });
        }
        if !VALID_FRONTENDS.contains(&manifest.frontend.as_str()) {
            return Err(KitError::InvalidManifest {
                message: format!(
                    "invalid frontend `{}` (expected one of: {})",
                    manifest.frontend,
                    VALID_FRONTENDS.join(", ")
                ),
            });
        }
        for rel_path in manifest.managed_files.keys() {
            validate_relative_path(rel_path, "managedFiles")?;
        }
        for (module, files) in &manifest.scaffold_files {
            let field = format!("scaffoldFiles.{module}");
            for rel_path in files {
                validate_relative_path(rel_path, &field)?;
            }
        }
        Ok(manifest)
    }

    /// Deterministic pretty JSON with a trailing newline.
    ///
    /// # Errors
    ///
    /// Returns [`KitError::InvalidManifest`] if serialization fails.
    pub fn render_json(&self) -> Result<String, KitError> {
        let mut rendered =
            serde_json::to_string_pretty(self).map_err(|err| KitError::InvalidManifest {
                message: format!("cannot serialize manifest: {err}"),
            })?;
        rendered.push('\n');
        Ok(rendered)
    }
}
