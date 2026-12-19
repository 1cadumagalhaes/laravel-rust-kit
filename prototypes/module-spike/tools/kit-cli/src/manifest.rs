use std::collections::BTreeMap;
use std::path::{Component, Path};

use serde::{Deserialize, Serialize};

use crate::errors::KitError;

pub const MANIFEST_SCHEMA_VERSION: u32 = 1;

/// Reject absolute paths, `.`/`..`, and platform prefixes in manifest entries.
fn validate_relative_path(raw: &str, field: &str) -> Result<(), KitError> {
    if raw.is_empty() {
        return Err(KitError::InvalidManifest {
            message: format!("empty path in {field}"),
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

/// `.kit/manifest.json` — the kit-owned record of what was generated/installed.
///
/// `BTreeMap` is used for both maps so serialization order is deterministic.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Manifest {
    pub schema_version: u32,
    pub kit_version: String,
    pub frontend: String,
    pub installed_modules: Vec<String>,
    pub managed_files: BTreeMap<String, String>,
    pub scaffold_files: BTreeMap<String, Vec<String>>,
}

impl Manifest {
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
    pub fn render_json(&self) -> Result<String, KitError> {
        let mut rendered =
            serde_json::to_string_pretty(self).map_err(|err| KitError::InvalidManifest {
                message: format!("cannot serialize manifest: {err}"),
            })?;
        rendered.push('\n');
        Ok(rendered)
    }
}
