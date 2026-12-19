use serde_json::{Map, Value, json};
use thiserror::Error;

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
    MissingDependencies { module: String, missing: Vec<String> },

    #[error(
        "managed file `{path}` was modified: expected sha256 {expected}, actual {actual}. \
         Reconcile manually: move custom providers to `src/modules/mod.rs` and restore the \
         generated block in `{path}`, then retry."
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

    #[error("I/O error at `{path}`: {message}")]
    Io { path: String, message: String },
}

impl KitError {
    /// Stable machine-readable error code (matches the variant name).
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
            KitError::Io { .. } => "Io",
        }
    }

    /// Structured error payload for `--json` mode.
    pub fn to_json(&self) -> Value {
        let mut error = Map::new();
        error.insert("code".to_string(), json!(self.code()));
        error.insert("message".to_string(), json!(self.to_string()));

        match self {
            KitError::ManifestNotFound { path }
            | KitError::MissingManagedFile { path } => {
                error.insert("path".to_string(), json!(path));
            }
            KitError::InvalidManifest { message } | KitError::CargoToml { message } => {
                error.insert("detail".to_string(), json!(message));
            }
            KitError::UnsupportedSchemaVersion { found } => {
                error.insert("found".to_string(), json!(found));
                error.insert("expected".to_string(), json!(1));
            }
            KitError::UnknownModule { module, available } => {
                error.insert("module".to_string(), json!(module));
                error.insert("available".to_string(), json!(available));
            }
            KitError::AlreadyInstalled { module } => {
                error.insert("module".to_string(), json!(module));
            }
            KitError::MissingDependencies { module, missing } => {
                error.insert("module".to_string(), json!(module));
                error.insert("missing".to_string(), json!(missing));
            }
            KitError::CustomizedManagedFile {
                path,
                expected,
                actual,
            } => {
                error.insert("path".to_string(), json!(path));
                error.insert("expected".to_string(), json!(expected));
                error.insert("actual".to_string(), json!(actual));
            }
            KitError::FileConflict { paths } => {
                error.insert("paths".to_string(), json!(paths));
            }
            KitError::CargoDependencyConflict { crate_name } => {
                error.insert("crateName".to_string(), json!(crate_name));
            }
            KitError::MissingTemplate { module, path } => {
                error.insert("module".to_string(), json!(module));
                error.insert("path".to_string(), json!(path));
            }
            KitError::Io { path, message } => {
                error.insert("path".to_string(), json!(path));
                error.insert("detail".to_string(), json!(message));
            }
        }

        json!({ "ok": false, "error": Value::Object(error) })
    }
}
