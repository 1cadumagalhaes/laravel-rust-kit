use serde::Serialize;
use serde_json::{Map, Value, json};
use thiserror::Error;

/// A managed file whose on-disk state blocks an upgrade.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ManagedFileConflict {
    pub path: String,
    pub expected: String,
    pub actual: String,
    /// `modified`, `missing`, or `untracked`.
    pub reason: String,
}

/// All failure modes of `kit-cli`.
///
/// Every variant maps to a stable `code` in the JSON error payload so callers
/// (and tests) can branch on the error class without parsing prose.
#[derive(Debug, Error)]
pub enum KitError {
    #[error("manifest not found at `{path}`")]
    ManifestNotFound { path: String },

    #[error("invalid manifest: {message}")]
    InvalidManifest { message: String },

    #[error("unsupported manifest schemaVersion {found} (expected 1)")]
    UnsupportedSchemaVersion { found: u32 },

    #[error("unknown module `{module}`; available modules: {}", .available.join(", "))]
    UnknownModule {
        module: String,
        available: Vec<String>,
    },

    #[error("module `{module}` is already installed")]
    AlreadyInstalled { module: String },

    #[error("module `{module}` requires missing dependencies: {}", .missing.join(", "))]
    MissingDependencies {
        module: String,
        missing: Vec<String>,
    },

    #[error(
        "managed file `{path}` was modified: expected sha256 {expected}, actual {actual}. \
         Reconcile manually: move custom providers to `src/modules/mod.rs` (or custom policies \
         to `src/policies/mod.rs`) and restore the generated `{path}`, then retry."
    )]
    CustomizedManagedFile {
        path: String,
        expected: String,
        actual: String,
    },

    #[error("scaffold file conflict; refusing to overwrite existing file(s): {}", .paths.join(", "))]
    FileConflict { paths: Vec<String> },

    #[error("Cargo.toml already declares dependency `{crate_name}`")]
    CargoDependencyConflict { crate_name: String },

    #[error("Cargo.toml error: {message}")]
    CargoToml { message: String },

    #[error("managed file `{path}` is not listed in manifest.managedFiles")]
    MissingManagedFile { path: String },

    #[error("no embedded template for `{module}` scaffold `{path}`")]
    MissingTemplate { module: String, path: String },

    #[error("target directory `{path}` is not empty")]
    TargetNotEmpty { path: String },

    #[error("invalid option: {message}")]
    InvalidOption { message: String },

    #[error("lock file `{path}` is already held by another kit-cli process")]
    LockContended { path: String },

    #[error("failed to export TypeScript types: {message}")]
    ExportError { message: String },

    #[error("I/O error at `{path}`: {message}")]
    Io { path: String, message: String },

    #[error(
        "upgrade blocked by {} conflicting managed file(s): {}. Re-run with `--overwrite-conflicts` to back up and overwrite them, or reconcile manually.",
        .conflicts.len(),
        .conflicts.iter().map(|c| c.path.as_str()).collect::<Vec<_>>().join(", ")
    )]
    UpgradeConflict { conflicts: Vec<ManagedFileConflict> },
}

impl KitError {
    /// Stable machine-readable error code (matches the variant name).
    #[must_use]
    pub fn code(&self) -> &'static str {
        match self {
            KitError::ManifestNotFound { .. } => "ManifestNotFound",
            KitError::InvalidManifest { .. } => "InvalidManifest",
            KitError::UnsupportedSchemaVersion { .. } => "UnsupportedSchemaVersion",
            KitError::UnknownModule { .. } => "UnknownModule",
            KitError::AlreadyInstalled { .. } => "AlreadyInstalled",
            KitError::MissingDependencies { .. } => "MissingDependencies",
            KitError::CustomizedManagedFile { .. } => "CustomizedManagedFile",
            KitError::FileConflict { .. } => "FileConflict",
            KitError::CargoDependencyConflict { .. } => "CargoDependencyConflict",
            KitError::CargoToml { .. } => "CargoToml",
            KitError::MissingManagedFile { .. } => "MissingManagedFile",
            KitError::MissingTemplate { .. } => "MissingTemplate",
            KitError::TargetNotEmpty { .. } => "TargetNotEmpty",
            KitError::InvalidOption { .. } => "InvalidOption",
            KitError::LockContended { .. } => "LockContended",
            KitError::ExportError { .. } => "ExportError",
            KitError::Io { .. } => "Io",
            KitError::UpgradeConflict { .. } => "UpgradeConflict",
        }
    }

    /// Structured error payload for `--json` mode.
    #[must_use]
    pub fn to_json(&self) -> Value {
        let mut error = Map::new();
        error.insert("code".to_owned(), json!(self.code()));
        error.insert("message".to_owned(), json!(self.to_string()));

        match self {
            KitError::ManifestNotFound { path }
            | KitError::MissingManagedFile { path }
            | KitError::TargetNotEmpty { path }
            | KitError::LockContended { path } => {
                error.insert("path".to_owned(), json!(path));
            }
            KitError::InvalidManifest { message }
            | KitError::CargoToml { message }
            | KitError::InvalidOption { message }
            | KitError::ExportError { message } => {
                error.insert("detail".to_owned(), json!(message));
            }
            KitError::UnsupportedSchemaVersion { found } => {
                error.insert("found".to_owned(), json!(found));
                error.insert("expected".to_owned(), json!(1));
            }
            KitError::UnknownModule { module, available } => {
                error.insert("module".to_owned(), json!(module));
                error.insert("available".to_owned(), json!(available));
            }
            KitError::AlreadyInstalled { module } => {
                error.insert("module".to_owned(), json!(module));
            }
            KitError::MissingDependencies { module, missing } => {
                error.insert("module".to_owned(), json!(module));
                error.insert("missing".to_owned(), json!(missing));
            }
            KitError::CustomizedManagedFile {
                path,
                expected,
                actual,
            } => {
                error.insert("path".to_owned(), json!(path));
                error.insert("expected".to_owned(), json!(expected));
                error.insert("actual".to_owned(), json!(actual));
            }
            KitError::FileConflict { paths } => {
                error.insert("paths".to_owned(), json!(paths));
            }
            KitError::CargoDependencyConflict { crate_name } => {
                error.insert("crateName".to_owned(), json!(crate_name));
            }
            KitError::MissingTemplate { module, path } => {
                error.insert("module".to_owned(), json!(module));
                error.insert("path".to_owned(), json!(path));
            }
            KitError::Io { path, message } => {
                error.insert("path".to_owned(), json!(path));
                error.insert("detail".to_owned(), json!(message));
            }
            KitError::UpgradeConflict { conflicts } => {
                error.insert("conflicts".to_owned(), json!(conflicts));
            }
        }

        json!({ "ok": false, "error": Value::Object(error) })
    }
}
