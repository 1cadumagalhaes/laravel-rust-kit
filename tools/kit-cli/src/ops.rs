use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use serde::Serialize;
use sha2::{Digest, Sha256};
use toml_edit::{DocumentMut, InlineTable, Item, Table, TableLike, Value};

use crate::errors::KitError;
use crate::manifest::{MANIFEST_SCHEMA_VERSION, Manifest, validate_app_slug, validate_relative_path};
use crate::registry::{ModuleSpec, available_module_ids, find_module, scaffold_template};

pub const KIT_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const MODULES_REGISTERED_RS: &str = "src/modules/registered.rs";
pub const POLICIES_REGISTERED_RS: &str = "src/policies/registered.rs";
pub const MANIFEST_JSON: &str = ".kit/manifest.json";
pub const LOCK_FILE: &str = ".kit/.lock";
pub const CARGO_TOML: &str = "Cargo.toml";
pub const KIT_CONFIG_RS: &str = "src/config/kit.rs";

const SMTP_CONFIG_MARKER: &str = "// {{KIT_SMTP_CONFIG}}";
const SMTP_PROVIDER_MARKER: &str = "// {{KIT_SMTP_PROVIDER}}";

static TMP_COUNTER: AtomicU64 = AtomicU64::new(0);

#[must_use]
pub fn sha256_hex(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

/// Normalize and validate `--account-mode`.
///
/// # Errors
///
/// Returns [`KitError::InvalidOption`] for unsupported account modes.
pub fn parse_account_mode(raw: &str) -> Result<&'static str, KitError> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "personal" | "personal_only" => Ok("personal_only"),
        "organizations" | "organizations_only" => Ok("organizations_only"),
        "both" => Ok("both"),
        other => Err(KitError::InvalidOption {
            message: format!(
                "unsupported account mode `{other}` (expected: personal, organizations, or both)"
            ),
        }),
    }
}

/// Normalize and validate `--mail-driver`.
///
/// # Errors
///
/// Returns [`KitError::InvalidOption`] for unsupported mail drivers.
pub fn parse_mail_driver(raw: &str) -> Result<&'static str, KitError> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "log" => Ok("log"),
        "smtp" => Ok("smtp"),
        "resend" => Ok("resend"),
        "ses" => Ok("ses"),
        other => Err(KitError::InvalidOption {
            message: format!(
                "unsupported mail driver `{other}` (expected: log, smtp, resend, or ses)"
            ),
        }),
    }
}

/// Validate `--frontend`.
///
/// # Errors
///
/// Returns [`KitError::InvalidOption`] for non-Vue frontends, noting Phase 3
/// support for React and Svelte.
pub fn parse_frontend(raw: &str) -> Result<&'static str, KitError> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "vue" => Ok("vue"),
        "react" | "svelte" => Err(KitError::InvalidOption {
            message: format!(
                "frontend `{}` is planned for Phase 3; Phase 1 supports `vue`",
                raw.trim()
            ),
        }),
        other => Err(KitError::InvalidOption {
            message: format!(
                "unsupported frontend `{other}`; Phase 1 supports `vue` (react/svelte planned for Phase 3)"
            ),
        }),
    }
}

/// Parse, normalize, and validate comma-separated billing providers.
///
/// # Errors
///
/// Returns [`KitError::InvalidOption`] for Phase 2 or unknown providers.
pub fn parse_billing_providers(raw: &str) -> Result<Vec<String>, KitError> {
    let mut out = BTreeSet::new();
    for item in raw.split(',') {
        let token = item.trim().to_ascii_lowercase();
        if token.is_empty() {
            continue;
        }
        match token.as_str() {
            "stripe" => {
                out.insert("stripe".to_owned());
            }
            "abacatepay" | "abacate_pay" => {
                out.insert("abacate_pay".to_owned());
            }
            "polar" => {
                return Err(KitError::InvalidOption {
                    message: "billing provider `polar` is a Phase 2 provider; note that Polar.sh payouts exclude Brazil".to_owned(),
                });
            }
            "woovi" => {
                return Err(KitError::InvalidOption {
                    message: "billing provider `woovi` is a Phase 2 provider".to_owned(),
                });
            }
            other => {
                return Err(KitError::InvalidOption {
                    message: format!(
                        "unsupported billing provider `{other}` (Phase 1 supports: stripe, abacate_pay)"
                    ),
                });
            }
        }
    }
    Ok(out.into_iter().collect())
}

/// Parse and validate a comma-separated list of module ids, checking that every
/// required dependency is also present in the selection.
///
/// # Errors
///
/// Returns [`KitError::UnknownModule`] if any id is not registered, or
/// [`KitError::MissingDependencies`] if a selected module depends on one that
/// was not selected.
pub fn parse_modules(raw: &str) -> Result<Vec<String>, KitError> {
    let mut selected = BTreeSet::new();
    for item in raw.split(',') {
        let token = item.trim();
        if token.is_empty() {
            continue;
        }
        if find_module(token).is_none() {
            return Err(KitError::UnknownModule {
                module: token.to_owned(),
                available: available_module_ids(),
            });
        }
        selected.insert(token.to_owned());
    }
    validate_selected_dependencies(&selected)?;
    Ok(selected.into_iter().collect())
}

fn validate_selected_dependencies(selected: &BTreeSet<String>) -> Result<(), KitError> {
    for module_id in selected {
        let spec = find_module(module_id).ok_or_else(|| KitError::UnknownModule {
            module: module_id.clone(),
            available: available_module_ids(),
        })?;
        let mut missing: Vec<String> = spec
            .depends_on
            .iter()
            .filter(|dep| !selected.contains(**dep))
            .map(|dep| (*dep).to_owned())
            .collect();
        missing.sort();
        if !missing.is_empty() {
            return Err(KitError::MissingDependencies {
                module: module_id.clone(),
                missing,
            });
        }
    }
    Ok(())
}

/// Derive a valid lowercase `app_slug` from an app name or directory basename.
///
/// # Errors
///
/// Returns [`KitError::InvalidOption`] if the derived slug is empty or does not
/// start with a lowercase ASCII letter.
pub fn derive_app_slug(name: &str) -> Result<String, KitError> {
    let mut slug = String::with_capacity(name.len());
    let mut prev_dash = false;
    for ch in name.trim().chars() {
        let lower = ch.to_ascii_lowercase();
        if lower.is_ascii_lowercase() || lower.is_ascii_digit() || lower == '_' {
            slug.push(lower);
            prev_dash = false;
        } else if !slug.is_empty() && !prev_dash {
            slug.push('-');
            prev_dash = true;
        }
    }
    let slug = slug.trim_matches(|c| c == '-' || c == '_').to_owned();
    validate_app_slug(&slug)?;
    Ok(slug)
}

/// Deterministic body of `src/modules/registered.rs`.
///
/// One `providers.add(...)` line per installed module, sorted alphabetically by
/// module id.
///
/// # Errors
///
/// Returns [`KitError::InvalidManifest`] if any installed module id is unknown.
pub fn render_modules_registered(installed_modules: &[String]) -> Result<String, KitError> {
    let mut entries: Vec<(&str, &str)> = Vec::new();
    for module_id in installed_modules {
        let spec = find_module(module_id).ok_or_else(|| KitError::InvalidManifest {
            message: format!("installed module `{module_id}` is not in the kit registry"),
        })?;
        entries.push((module_id.as_str(), spec.provider));
    }
    entries.sort_by(|a, b| a.0.cmp(b.0));

    let mut out = String::new();
    out.push_str("// @generated by kit-cli — DO NOT EDIT MANUALLY.\n");
    out.push_str("// Put custom application providers in `src/modules/mod.rs` instead.\n");
    out.push('\n');
    out.push_str("use laravel::foundation::{Providers, ServiceProvider};\n");
    out.push('\n');
    out.push_str("pub struct RegisteredModulesProvider;\n");
    out.push('\n');
    let providers_param = if entries.is_empty() {
        "_providers"
    } else {
        "providers"
    };
    out.push_str("impl ServiceProvider for RegisteredModulesProvider {\n");
    out.push_str(&format!(
        "    fn providers(&self, {providers_param}: &mut Providers) {{\n"
    ));
    for (_module_id, provider) in &entries {
        out.push_str(&format!("        providers.add({provider});\n"));
    }
    out.push_str("    }\n");
    out.push_str("}\n");
    Ok(out)
}

/// Deterministic body of `src/policies/registered.rs`.
///
/// Because `src/policies/registered.rs` is declared as `pub mod registered;`
/// inside `src/policies/mod.rs`, in Rust 2024 `#[path = "<mod>.rs"]` resolves
/// directly to `src/policies/<mod>.rs` (verified empirically with `rustc`).
///
/// # Errors
///
/// Returns [`KitError::InvalidManifest`] if any installed module id is unknown.
pub fn render_policies_registered(installed_modules: &[String]) -> Result<String, KitError> {
    let mut entries: Vec<(&str, &str)> = Vec::new();
    for module_id in installed_modules {
        let spec = find_module(module_id).ok_or_else(|| KitError::InvalidManifest {
            message: format!("installed module `{module_id}` is not in the kit registry"),
        })?;
        entries.push((module_id.as_str(), spec.policy_mod));
    }
    entries.sort_by(|a, b| a.0.cmp(b.0));

    let mut out = String::new();
    out.push_str("// @generated by kit-cli — DO NOT EDIT MANUALLY.\n");
    out.push_str("// Put custom application policies in `src/policies/mod.rs` instead.\n");
    if !entries.is_empty() {
        out.push('\n');
    }
    for (_module_id, policy_mod) in &entries {
        out.push_str(&format!(
            "#[path = \"{policy_mod}.rs\"]\npub mod {policy_mod};\n"
        ));
    }
    Ok(out)
}

fn render_kit_config(
    app_name: &str,
    account_mode: &str,
    mail_driver: &str,
    billing_providers: &[String],
) -> String {
    let account_mode_expr = match account_mode {
        "personal_only" => "AccountMode::PersonalOnly",
        "organizations_only" => "AccountMode::OrganizationsOnly",
        _ => "AccountMode::Both",
    };
    let mail_driver_expr = match mail_driver {
        "smtp" => "AuthMailDriver::Smtp",
        "resend" => "AuthMailDriver::Resend",
        "ses" => "AuthMailDriver::Ses",
        _ => "AuthMailDriver::Log",
    };
    let billing_entries = if billing_providers.is_empty() {
        String::new()
    } else {
        billing_providers
            .iter()
            .map(|p| match p.as_str() {
                "abacate_pay" => "BillingProviderId::AbacatePay",
                "stripe" => "BillingProviderId::Stripe",
                other => unreachable!("validated billing provider `{other}`"),
            })
            .collect::<Vec<_>>()
            .join(", ")
    };

    format!(
        "//! Kit-managed product metadata.\n\
         //!\n\
         //! `kit-cli new` renders this file from the answers given at generation time.\n\
         //! Do not read these values from the environment: they are compiled in\n\
         //! so a deployment cannot silently disagree with the generated code about the\n\
         //! account mode or the billing providers.\n\
         \n\
         use kit_core::billing::BillingProviderId;\n\
         use kit_core::mail::AuthMailDriver;\n\
         use kit_core::tenancy::AccountMode;\n\
         \n\
         /// The application's display name.\n\
         pub const APP_NAME: &str = {app_name:?};\n\
         \n\
         /// The account shapes this application allows.\n\
         pub const ACCOUNT_MODE: AccountMode = {account_mode_expr};\n\
         \n\
         /// The driver transactional auth mail goes through.\n\
         pub const MAIL_DRIVER: AuthMailDriver = {mail_driver_expr};\n\
         \n\
         /// The billing providers compiled into this application.\n\
         pub const BILLING_PROVIDERS: &[BillingProviderId] = &[{billing_entries}];\n\
         \n\
         /// The locale served when the request names none.\n\
         pub const DEFAULT_LOCALE: &str = \"en\";\n\
         \n\
         /// The timezone used to render dates when the request names none.\n\
         pub const DEFAULT_TIMEZONE: &str = \"UTC\";\n"
    )
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewOptions {
    pub name: Option<String>,
    pub account_mode: String,
    pub modules: Vec<String>,
    pub billing_providers: Vec<String>,
    pub mail_driver: String,
    pub frontend: String,
    pub kit_path: Option<PathBuf>,
    pub dry_run: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NewPlan {
    pub ok: bool,
    pub dry_run: bool,
    pub applied: bool,
    pub target_dir: String,
    pub app_name: String,
    pub app_slug: String,
    pub frontend: String,
    pub account_mode: String,
    pub mail_driver: String,
    pub billing_providers: Vec<String>,
    pub installed_modules: Vec<String>,
    pub files_to_create: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CargoDependencyPlan {
    pub crate_name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub crate_path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub crate_version: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AddPlan {
    pub ok: bool,
    pub dry_run: bool,
    pub applied: bool,
    pub module: String,
    pub installed_modules: Vec<String>,
    pub dependencies_satisfied: Vec<String>,
    pub cargo_dependency: CargoDependencyPlan,
    pub files_to_create: Vec<String>,
    pub files_to_update: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ManagedFileStatus {
    pub expected: String,
    pub actual: String,
    pub clean: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StatusReport {
    pub schema_version: u32,
    pub kit_version: String,
    pub app_name: String,
    pub app_slug: String,
    pub frontend: String,
    pub account_mode: String,
    pub mail_driver: String,
    pub billing_providers: Vec<String>,
    pub installed_modules: Vec<String>,
    pub managed_files_clean: bool,
    pub managed_files: BTreeMap<String, ManagedFileStatus>,
    pub available_modules: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportTypesReport {
    pub ok: bool,
    pub out_dir: String,
    pub files: Vec<String>,
}

struct FileCreate {
    rel: String,
    bytes: Vec<u8>,
}

struct FileUpdate {
    rel: String,
    old: Vec<u8>,
    new: Vec<u8>,
}

struct PreparedAdd {
    plan: AddPlan,
    creates: Vec<FileCreate>,
    updates: Vec<FileUpdate>,
}

#[derive(Debug, Clone)]
enum DepSpec {
    Path(String),
    Version(String),
}

impl DepSpec {
    fn to_inline_toml(&self) -> String {
        match self {
            DepSpec::Path(path) => format!("{{ path = {path:?} }}"),
            DepSpec::Version(version) => format!("{{ version = {version:?} }}"),
        }
    }

    fn to_inline_table(&self) -> InlineTable {
        let mut inline = InlineTable::new();
        match self {
            DepSpec::Path(path) => {
                inline.insert("path", Value::from(path.as_str()));
            }
            DepSpec::Version(version) => {
                inline.insert("version", Value::from(version.as_str()));
            }
        }
        inline
    }

    fn into_plan(self, crate_name: &str) -> CargoDependencyPlan {
        match self {
            DepSpec::Path(path) => CargoDependencyPlan {
                crate_name: crate_name.to_owned(),
                crate_path: Some(path),
                crate_version: None,
            },
            DepSpec::Version(version) => CargoDependencyPlan {
                crate_name: crate_name.to_owned(),
                crate_path: None,
                crate_version: Some(version),
            },
        }
    }
}

fn crate_dep_spec(kit_path: Option<&Path>, crate_rel_path: &str) -> DepSpec {
    if let Some(base) = kit_path {
        let normalized = base.to_string_lossy().replace('\\', "/");
        let trimmed = normalized.trim_end_matches('/');
        if trimmed.is_empty() {
            DepSpec::Path(crate_rel_path.to_owned())
        } else {
            DepSpec::Path(format!("{trimmed}/{crate_rel_path}"))
        }
    } else {
        DepSpec::Version("0.1.0".to_owned())
    }
}

fn resolve_module_dep_from_cargo(doc: &DocumentMut, spec: &ModuleSpec) -> Result<DepSpec, KitError> {
    if let Some(deps) = doc.get("dependencies").and_then(Item::as_table_like) {
        let entry = deps.get("kit-core").or_else(|| {
            deps.iter().find_map(|(_, item)| {
                let table = item.as_table_like()?;
                (table.get("package").and_then(Item::as_str) == Some("kit-core")).then_some(item)
            })
        });

        if let Some(kit_core_item) = entry {
            if let Some(version) = kit_core_item.as_str() {
                return Ok(DepSpec::Version(version.to_owned()));
            }
            if let Some(kit_core) = kit_core_item.as_table_like() {
                if kit_core.contains_key("git") || kit_core.contains_key("workspace") {
                    return Err(KitError::CargoToml {
                        message: "cannot infer module dependency source from git/workspace `kit-core` dependency; use a path or version `kit-core` dependency or declare the module crate manually".to_owned(),
                    });
                }
                if let Some(path) = kit_core.get("path").and_then(Item::as_str) {
                    let normalized = path.replace('\\', "/");
                    let trimmed = normalized.trim_end_matches('/');
                    if let Some(prefix) = trimmed.strip_suffix("/crates/kit-core") {
                        return Ok(DepSpec::Path(format!("{prefix}/{}", spec.crate_rel_path)));
                    }
                    if trimmed == "crates/kit-core" {
                        return Ok(DepSpec::Path(spec.crate_rel_path.to_owned()));
                    }
                    return Err(KitError::CargoToml {
                        message: format!(
                            "cannot infer sibling module path from `kit-core` path `{path}` (expected to end with `crates/kit-core`)"
                        ),
                    });
                }
                if let Some(version) = kit_core.get("version").and_then(Item::as_str) {
                    return Ok(DepSpec::Version(version.to_owned()));
                }
                return Err(KitError::CargoToml {
                    message: "cannot infer module dependency source from `kit-core` table without `path` or `version`".to_owned(),
                });
            }
        }
    }
    Ok(DepSpec::Path(format!("../{}", spec.crate_rel_path)))
}

/// Scaffold a new application from the embedded `templates/vue-shell` files.
///
/// # Errors
///
/// Returns [`KitError::MissingTemplate`] when templates were not embedded at
/// build time, or any validation / filesystem error from [`new_with_templates`].
pub fn new_app(target_dir: &Path, opts: &NewOptions) -> Result<NewPlan, KitError> {
    new_with_templates(target_dir, opts, crate::VUE_SHELL_FILES)
}

/// Scaffold a new application from an explicit slice of `(rel_path, bytes)`
/// template entries.
///
/// Exposed so unit and integration tests can exercise full scaffolding,
/// filtering, and marker substitution even when `templates/vue-shell` is not
/// yet present in the worktree.
///
/// # Errors
///
/// Returns validation errors for bad options/dependencies,
/// [`KitError::TargetNotEmpty`] when a non-empty target directory is given
/// without `dry_run`, [`KitError::MissingTemplate`] if `template_files` is
/// empty, [`KitError::LockContended`] if locked, or [`KitError::Io`] on write
/// failures.
pub fn new_with_templates(
    target_dir: &Path,
    opts: &NewOptions,
    template_files: &[(&str, &[u8])],
) -> Result<NewPlan, KitError> {
    let frontend = parse_frontend(&opts.frontend)?;
    let account_mode = parse_account_mode(&opts.account_mode)?;
    let mail_driver = parse_mail_driver(&opts.mail_driver)?;

    let mut modules_set = BTreeSet::new();
    for module_id in &opts.modules {
        let id = module_id.trim();
        if id.is_empty() {
            continue;
        }
        if find_module(id).is_none() {
            return Err(KitError::UnknownModule {
                module: id.to_owned(),
                available: available_module_ids(),
            });
        }
        modules_set.insert(id.to_owned());
    }
    validate_selected_dependencies(&modules_set)?;

    let billing_providers = if opts.billing_providers.is_empty() {
        Vec::new()
    } else {
        parse_billing_providers(&opts.billing_providers.join(","))?
    };

    if !billing_providers.is_empty() && !modules_set.contains("billing") {
        return Err(KitError::InvalidOption {
            message: "--billing-providers requires the `billing` module to be selected".to_owned(),
        });
    }

    if template_files.is_empty() {
        return Err(KitError::MissingTemplate {
            module: "vue-shell".to_owned(),
            path: "templates/vue-shell (no template files were embedded at build time)".to_owned(),
        });
    }

    if target_dir.exists() {
        if !target_dir.is_dir() {
            return Err(KitError::TargetNotEmpty {
                path: target_dir.display().to_string(),
            });
        }
        let is_empty = fs::read_dir(target_dir)
            .map_err(|err| KitError::Io {
                path: target_dir.display().to_string(),
                message: err.to_string(),
            })?
            .next()
            .is_none();
        if !is_empty {
            return Err(KitError::TargetNotEmpty {
                path: target_dir.display().to_string(),
            });
        }
    }

    let app_name = opts.name.clone().unwrap_or_else(|| {
        target_dir
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("kit-app")
            .to_owned()
    });
    let app_slug = derive_app_slug(&app_name)?;

    let installed_modules: Vec<String> = modules_set.iter().cloned().collect();
    let has_tenancy = modules_set.contains("tenancy");
    let has_billing = modules_set.contains("billing");
    let omit_organizations = account_mode == "personal_only" && !has_tenancy;
    let omit_billing = !has_billing;

    let kit_path = opts.kit_path.as_deref();
    let kit_core_dep = crate_dep_spec(kit_path, "crates/kit-core");

    let mut extra_deps_lines = Vec::new();
    if mail_driver == "smtp" {
        let smtp_dep = crate_dep_spec(kit_path, "crates/kit-mail-smtp");
        extra_deps_lines.push(format!("kit-mail-smtp = {}", smtp_dep.to_inline_toml()));
    }
    for module_id in &installed_modules {
        let spec = find_module(module_id).expect("validated module id");
        let dep = crate_dep_spec(kit_path, spec.crate_rel_path);
        extra_deps_lines.push(format!("{} = {}", spec.crate_name, dep.to_inline_toml()));
    }
    extra_deps_lines.sort();
    let extra_deps = extra_deps_lines.join("\n");

    let mut staged: BTreeMap<String, Vec<u8>> = BTreeMap::new();

    for (raw_rel, raw_bytes) in template_files {
        let rel = raw_rel.replace('\\', "/");
        let rel = rel.strip_prefix("./").unwrap_or(&rel);
        validate_relative_path(rel, "templates/vue-shell")?;

        if omit_organizations && rel.starts_with("resources/js/pages/Organizations/") {
            continue;
        }
        if omit_billing && rel.starts_with("resources/js/pages/Billing/") {
            continue;
        }

        if rel == "Cargo.toml.tmpl" {
            let text = std::str::from_utf8(raw_bytes).map_err(|err| KitError::InvalidOption {
                message: format!("template `{rel}` is not valid UTF-8: {err}"),
            })?;
            let rendered = render_cargo_template(text, &app_slug, &kit_core_dep, &extra_deps, "");
            staged.insert(CARGO_TOML.to_owned(), rendered.into_bytes());
        } else if rel == "src/app.rs" && mail_driver == "smtp" {
            let text = std::str::from_utf8(raw_bytes).map_err(|err| KitError::InvalidOption {
                message: format!("template `{rel}` is not valid UTF-8: {err}"),
            })?;
            staged.insert(rel.to_owned(), activate_smtp_markers(text).into_bytes());
        } else if rel == "Dockerfile" {
            let text = std::str::from_utf8(raw_bytes).map_err(|err| KitError::InvalidOption {
                message: format!("template `{rel}` is not valid UTF-8: {err}"),
            })?;
            staged.insert(rel.to_owned(), text.replace("kit-app", &app_slug).into_bytes());
        } else {
            staged.insert(rel.to_owned(), raw_bytes.to_vec());
        }
    }

    let kit_config = render_kit_config(&app_name, account_mode, mail_driver, &billing_providers);
    staged.insert(KIT_CONFIG_RS.to_owned(), kit_config.into_bytes());

    let modules_registered = render_modules_registered(&installed_modules)?;
    let policies_registered = render_policies_registered(&installed_modules)?;
    staged.insert(
        MODULES_REGISTERED_RS.to_owned(),
        modules_registered.as_bytes().to_vec(),
    );
    staged.insert(
        POLICIES_REGISTERED_RS.to_owned(),
        policies_registered.as_bytes().to_vec(),
    );

    let mut scaffold_files = BTreeMap::new();
    for module_id in &installed_modules {
        let spec = find_module(module_id).expect("validated module id");
        let mut mod_scaffolds: Vec<String> = spec.scaffolds.iter().map(|s| (*s).to_owned()).collect();
        mod_scaffolds.sort();
        for rel in &mod_scaffolds {
            let template =
                scaffold_template(module_id, rel).ok_or_else(|| KitError::MissingTemplate {
                    module: module_id.clone(),
                    path: rel.clone(),
                })?;
            staged.insert(rel.clone(), template.as_bytes().to_vec());
        }
        scaffold_files.insert(module_id.clone(), mod_scaffolds);
    }

    let mut managed_files = BTreeMap::new();
    managed_files.insert(
        MODULES_REGISTERED_RS.to_owned(),
        sha256_hex(modules_registered.as_bytes()),
    );
    managed_files.insert(
        POLICIES_REGISTERED_RS.to_owned(),
        sha256_hex(policies_registered.as_bytes()),
    );

    let manifest = Manifest {
        schema_version: MANIFEST_SCHEMA_VERSION,
        kit_version: KIT_VERSION.to_owned(),
        app_name: app_name.clone(),
        app_slug: app_slug.clone(),
        frontend: frontend.to_owned(),
        account_mode: account_mode.to_owned(),
        mail_driver: mail_driver.to_owned(),
        billing_providers: billing_providers.clone(),
        installed_modules: installed_modules.clone(),
        managed_files,
        scaffold_files,
    };
    let manifest_json = manifest.render_json()?;
    staged.insert(MANIFEST_JSON.to_owned(), manifest_json.into_bytes());

    let files_to_create: Vec<String> = staged.keys().cloned().collect();

    if !opts.dry_run {
        let target_existed = target_dir.exists();
        let mut created_dirs: Vec<PathBuf> = Vec::new();
        let mut created_files: Vec<PathBuf> = Vec::new();

        if !target_existed {
            fs::create_dir_all(target_dir).map_err(|err| KitError::Io {
                path: target_dir.display().to_string(),
                message: err.to_string(),
            })?;
            created_dirs.push(target_dir.to_path_buf());
        }
        let kit_dir = target_dir.join(".kit");
        if !kit_dir.exists() {
            fs::create_dir(&kit_dir).map_err(|err| KitError::Io {
                path: ".kit".to_owned(),
                message: err.to_string(),
            })?;
            created_dirs.push(kit_dir);
        }

        let lock = acquire_exclusive_lock(target_dir)?;
        let write_result: Result<(), KitError> = (|| {
            for (rel, bytes) in staged.iter().filter(|(rel, _)| rel.as_str() != MANIFEST_JSON) {
                let target = target_dir.join(rel);
                ensure_parent_dirs(target_dir, &target, &mut created_dirs).map_err(|err| {
                    KitError::Io {
                        path: rel.clone(),
                        message: err.to_string(),
                    }
                })?;
                write_atomic(&target, bytes).map_err(|err| KitError::Io {
                    path: rel.clone(),
                    message: err.to_string(),
                })?;
                created_files.push(target);
            }

            let manifest_bytes = staged.get(MANIFEST_JSON).expect("manifest staged");
            let manifest_target = target_dir.join(MANIFEST_JSON);
            write_atomic(&manifest_target, manifest_bytes).map_err(|err| KitError::Io {
                path: MANIFEST_JSON.to_owned(),
                message: err.to_string(),
            })?;
            created_files.push(manifest_target);
            Ok(())
        })();
        drop(lock);

        if let Err(err) = write_result {
            for path in created_files.iter().rev() {
                let _ = fs::remove_file(path);
            }
            let _ = fs::remove_file(target_dir.join(LOCK_FILE));
            for dir in created_dirs.iter().rev() {
                let _ = fs::remove_dir(dir);
            }
            return Err(err);
        }
    }

    Ok(NewPlan {
        ok: true,
        dry_run: opts.dry_run,
        applied: !opts.dry_run,
        target_dir: target_dir.display().to_string(),
        app_name,
        app_slug,
        frontend: frontend.to_owned(),
        account_mode: account_mode.to_owned(),
        mail_driver: mail_driver.to_owned(),
        billing_providers,
        installed_modules,
        files_to_create,
    })
}

fn render_cargo_template(
    template: &str,
    app_slug: &str,
    kit_core_dep: &DepSpec,
    extra_deps: &str,
    extra_features: &str,
) -> String {
    let kit_core_toml = kit_core_dep.to_inline_toml();
    let mut out = String::with_capacity(template.len() + extra_deps.len() + 64);
    for chunk in template.split_inclusive('\n') {
        let (line, ending) = match chunk.strip_suffix('\n') {
            Some(l) => (l, "\n"),
            None => (chunk, ""),
        };
        if line.trim_start().starts_with('#') {
            out.push_str(chunk);
            continue;
        }
        if line.trim() == "{{EXTRA_DEPS}}" && extra_deps.is_empty() {
            continue;
        }
        if line.trim() == "{{EXTRA_FEATURES}}" && extra_features.is_empty() {
            continue;
        }
        let rendered = line
            .replace("{{APP_SLUG}}", app_slug)
            .replace("{{KIT_CORE_DEP}}", &kit_core_toml)
            .replace("{{EXTRA_DEPS}}", extra_deps)
            .replace("{{EXTRA_FEATURES}}", extra_features);
        out.push_str(&rendered);
        out.push_str(ending);
    }
    out
}

fn activate_smtp_markers(src: &str) -> String {
    let mut out = String::with_capacity(src.len() + 512);
    for chunk in src.split_inclusive('\n') {
        let (line, ending) = match chunk.strip_suffix('\n') {
            Some(l) => (l, "\n"),
            None => (chunk, ""),
        };
        let trimmed = line.trim();
        let indent_len = line.len() - line.trim_start().len();
        let indent = &line[..indent_len];

        if trimmed == SMTP_CONFIG_MARKER {
            let block = [
                "let smtp_tls = match std::env::var(\"SMTP_TLS\")",
                "    .ok()",
                "    .map(|v| v.trim().to_ascii_lowercase())",
                "    .as_deref()",
                "{",
                "    Some(\"none\") => kit_mail_smtp::SmtpTlsMode::None,",
                "    Some(\"implicit_tls\") => kit_mail_smtp::SmtpTlsMode::ImplicitTls,",
                "    Some(\"starttls\") => kit_mail_smtp::SmtpTlsMode::StartTls,",
                "    _ => kit_mail_smtp::SmtpTlsMode::StartTls,",
                "};",
                "let mut smtp = kit_mail_smtp::SmtpConfig::new(",
                "    std::env::var(\"SMTP_HOST\").unwrap_or_else(|_| \"127.0.0.1\".to_owned()),",
                "    std::env::var(\"SMTP_PORT\")",
                "        .ok()",
                "        .and_then(|value| value.parse().ok())",
                "        .unwrap_or(587),",
                ")",
                ".tls(smtp_tls)",
                ".from(",
                "    std::env::var(\"MAIL_FROM_ADDRESS\").unwrap_or_else(|_| \"noreply@example.com\".to_owned()),",
                "    std::env::var(\"MAIL_FROM_NAME\").unwrap_or_else(|_| \"Kit App\".to_owned()),",
                ");",
                "if let Ok(username) = std::env::var(\"SMTP_USERNAME\")",
                "    && !username.trim().is_empty()",
                "{",
                "    let password = std::env::var(\"SMTP_PASSWORD\").unwrap_or_default();",
                "    smtp = smtp.credentials(username, password);",
                "}",
                "if let Ok(ehlo) = std::env::var(\"SMTP_EHLO_NAME\")",
                "    && !ehlo.trim().is_empty()",
                "{",
                "    smtp = smtp.ehlo_name(ehlo);",
                "}",
                "config.mail.add_mailer(\"smtp\", kit_mail_smtp::mailer_config(smtp.clone()));",
                "smtp.apply_default_from(&mut config.mail);",
            ];
            for b in block {
                out.push_str(indent);
                out.push_str(b);
                out.push('\n');
            }
        } else if trimmed == SMTP_PROVIDER_MARKER {
            out.push_str(indent);
            out.push_str("providers.add(kit_mail_smtp::KitMailSmtpServiceProvider);");
            out.push_str(ending);
        } else {
            out.push_str(chunk);
        }
    }
    out
}

fn acquire_exclusive_lock(app_dir: &Path) -> Result<File, KitError> {
    let lock_path = app_dir.join(LOCK_FILE);
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(&lock_path)
        .map_err(|err| KitError::Io {
            path: LOCK_FILE.to_owned(),
            message: err.to_string(),
        })?;
    match file.try_lock() {
        Ok(()) => Ok(file),
        Err(TryLockError::WouldBlock) => Err(KitError::LockContended {
            path: LOCK_FILE.to_owned(),
        }),
        Err(TryLockError::Error(err)) => Err(KitError::Io {
            path: LOCK_FILE.to_owned(),
            message: err.to_string(),
        }),
    }
}

fn load_manifest(app_dir: &Path) -> Result<(String, Manifest), KitError> {
    let path = app_dir.join(MANIFEST_JSON);
    let raw = match fs::read_to_string(&path) {
        Ok(raw) => raw,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            return Err(KitError::ManifestNotFound {
                path: MANIFEST_JSON.to_owned(),
            });
        }
        Err(err) => {
            return Err(KitError::Io {
                path: MANIFEST_JSON.to_owned(),
                message: err.to_string(),
            });
        }
    };
    let manifest = Manifest::parse(&raw)?;
    Ok((raw, manifest))
}

/// Pre-flight validate everything, build all new file contents in memory, then
/// (unless `dry_run`) acquire `.kit/.lock` and commit atomically with rollback
/// on failure.
///
/// # Errors
///
/// Returns lock contention, manifest, integrity, dependency, scaffold conflict,
/// Cargo conflict, or I/O errors without leaving partial mutations on disk.
pub fn add(app_dir: &Path, module_id: &str, dry_run: bool) -> Result<AddPlan, KitError> {
    let _lock = if !dry_run && app_dir.join(".kit").is_dir() {
        Some(acquire_exclusive_lock(app_dir)?)
    } else {
        None
    };
    let mut prepared = prepare_add(app_dir, module_id)?;
    if !dry_run {
        apply_changes(app_dir, &prepared.creates, &prepared.updates)?;
    }
    prepared.plan.dry_run = dry_run;
    prepared.plan.applied = !dry_run;
    Ok(prepared.plan)
}

fn prepare_add(app_dir: &Path, module_id: &str) -> Result<PreparedAdd, KitError> {
    // 1. Manifest exists, parses, schemaVersion == 1, paths/fields valid.
    let (manifest_raw, manifest) = load_manifest(app_dir)?;

    // 2. Known module.
    let spec = find_module(module_id).ok_or_else(|| KitError::UnknownModule {
        module: module_id.to_owned(),
        available: available_module_ids(),
    })?;

    // 3. Not already installed.
    if manifest.installed_modules.iter().any(|m| m == module_id) {
        return Err(KitError::AlreadyInstalled {
            module: module_id.to_owned(),
        });
    }

    // 4. Dependencies present.
    let mut missing: Vec<String> = spec
        .depends_on
        .iter()
        .filter(|dep| !manifest.installed_modules.iter().any(|m| m == **dep))
        .map(|dep| (*dep).to_owned())
        .collect();
    missing.sort();
    if !missing.is_empty() {
        return Err(KitError::MissingDependencies {
            module: module_id.to_owned(),
            missing,
        });
    }

    // 5. Managed-file integrity for every entry in manifest.managedFiles.
    let mut old_modules_registered: Option<Vec<u8>> = None;
    let mut old_policies_registered: Option<Vec<u8>> = None;
    for (rel_path, expected_sha) in &manifest.managed_files {
        let path = app_dir.join(rel_path);
        match fs::read(&path) {
            Ok(bytes) => {
                let actual = sha256_hex(&bytes);
                if !actual.eq_ignore_ascii_case(expected_sha) {
                    return Err(KitError::CustomizedManagedFile {
                        path: rel_path.clone(),
                        expected: expected_sha.clone(),
                        actual,
                    });
                }
                if rel_path == MODULES_REGISTERED_RS {
                    old_modules_registered = Some(bytes);
                } else if rel_path == POLICIES_REGISTERED_RS {
                    old_policies_registered = Some(bytes);
                }
            }
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                return Err(KitError::CustomizedManagedFile {
                    path: rel_path.clone(),
                    expected: expected_sha.clone(),
                    actual: "missing".to_owned(),
                });
            }
            Err(err) => {
                return Err(KitError::Io {
                    path: rel_path.clone(),
                    message: err.to_string(),
                });
            }
        }
    }

    // 6. Scaffold conflicts: report every existing target path.
    let mut conflicts: Vec<String> = spec
        .scaffolds
        .iter()
        .filter(|rel| app_dir.join(rel).exists())
        .map(|rel| (*rel).to_owned())
        .collect();
    conflicts.sort();
    if !conflicts.is_empty() {
        return Err(KitError::FileConflict { paths: conflicts });
    }

    // 7. Cargo.toml parses and does not already declare the crate anywhere.
    let cargo_path = app_dir.join(CARGO_TOML);
    let cargo_raw = fs::read_to_string(&cargo_path).map_err(|err| KitError::CargoToml {
        message: format!("cannot read Cargo.toml: {err}"),
    })?;
    let cargo_doc = parse_cargo(&cargo_raw)?;
    if cargo_has_dependency(&cargo_doc, spec.crate_name) {
        return Err(KitError::CargoDependencyConflict {
            crate_name: spec.crate_name.to_owned(),
        });
    }

    // 8. Both managed registration files must be listed in manifest.managedFiles.
    let old_modules_registered =
        old_modules_registered.ok_or_else(|| KitError::MissingManagedFile {
            path: MODULES_REGISTERED_RS.to_owned(),
        })?;
    let old_policies_registered =
        old_policies_registered.ok_or_else(|| KitError::MissingManagedFile {
            path: POLICIES_REGISTERED_RS.to_owned(),
        })?;

    // Compose the new state entirely in memory.
    let mut new_manifest = manifest;
    new_manifest.installed_modules.push(module_id.to_owned());
    new_manifest.installed_modules.sort();
    new_manifest.installed_modules.dedup();
    for files in new_manifest.scaffold_files.values_mut() {
        files.sort();
    }

    let new_modules_registered = render_modules_registered(&new_manifest.installed_modules)?;
    let new_policies_registered = render_policies_registered(&new_manifest.installed_modules)?;
    new_manifest.managed_files.insert(
        MODULES_REGISTERED_RS.to_owned(),
        sha256_hex(new_modules_registered.as_bytes()),
    );
    new_manifest.managed_files.insert(
        POLICIES_REGISTERED_RS.to_owned(),
        sha256_hex(new_policies_registered.as_bytes()),
    );

    let mut scaffolds: Vec<String> = spec.scaffolds.iter().map(|rel| (*rel).to_owned()).collect();
    scaffolds.sort();
    new_manifest
        .scaffold_files
        .insert(module_id.to_owned(), scaffolds.clone());

    let new_manifest_json = new_manifest.render_json()?;
    let dep_spec = resolve_module_dep_from_cargo(&cargo_doc, spec)?;
    let new_cargo = add_cargo_dependency(&cargo_raw, spec.crate_name, &dep_spec)?;

    let mut creates = Vec::new();
    for rel in &scaffolds {
        let template =
            scaffold_template(module_id, rel).ok_or_else(|| KitError::MissingTemplate {
                module: module_id.to_owned(),
                path: rel.clone(),
            })?;
        creates.push(FileCreate {
            rel: rel.clone(),
            bytes: template.as_bytes().to_vec(),
        });
    }
    creates.sort_by(|a, b| a.rel.cmp(&b.rel));

    let updates = vec![
        FileUpdate {
            rel: CARGO_TOML.to_owned(),
            old: cargo_raw.into_bytes(),
            new: new_cargo.into_bytes(),
        },
        FileUpdate {
            rel: MODULES_REGISTERED_RS.to_owned(),
            old: old_modules_registered,
            new: new_modules_registered.into_bytes(),
        },
        FileUpdate {
            rel: POLICIES_REGISTERED_RS.to_owned(),
            old: old_policies_registered,
            new: new_policies_registered.into_bytes(),
        },
        FileUpdate {
            rel: MANIFEST_JSON.to_owned(),
            old: manifest_raw.into_bytes(),
            new: new_manifest_json.into_bytes(),
        },
    ];

    let mut files_to_update: Vec<String> = updates.iter().map(|u| u.rel.clone()).collect();
    files_to_update.sort();

    let mut dependencies_satisfied: Vec<String> = spec
        .depends_on
        .iter()
        .map(|dep| (*dep).to_owned())
        .collect();
    dependencies_satisfied.sort();

    let plan = AddPlan {
        ok: true,
        dry_run: false,
        applied: false,
        module: module_id.to_owned(),
        installed_modules: new_manifest.installed_modules.clone(),
        dependencies_satisfied,
        cargo_dependency: dep_spec.into_plan(spec.crate_name),
        files_to_create: scaffolds,
        files_to_update,
    };

    Ok(PreparedAdd {
        plan,
        creates,
        updates,
    })
}

/// Report installed modules and managed-file integrity. Read-only.
///
/// # Errors
///
/// Returns [`KitError::ManifestNotFound`], [`KitError::InvalidManifest`],
/// [`KitError::UnsupportedSchemaVersion`], or [`KitError::Io`].
pub fn status(app_dir: &Path) -> Result<StatusReport, KitError> {
    let (_raw, manifest) = load_manifest(app_dir)?;

    let mut managed_files = BTreeMap::new();
    let mut managed_files_clean = true;
    for (rel_path, expected) in &manifest.managed_files {
        let actual = match fs::read(app_dir.join(rel_path)) {
            Ok(bytes) => sha256_hex(&bytes),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => "missing".to_owned(),
            Err(err) => {
                return Err(KitError::Io {
                    path: rel_path.clone(),
                    message: err.to_string(),
                });
            }
        };
        let clean = actual.eq_ignore_ascii_case(expected);
        if !clean {
            managed_files_clean = false;
        }
        managed_files.insert(
            rel_path.clone(),
            ManagedFileStatus {
                expected: expected.clone(),
                actual,
                clean,
            },
        );
    }

    let mut installed_modules = manifest.installed_modules.clone();
    installed_modules.sort();

    Ok(StatusReport {
        schema_version: manifest.schema_version,
        kit_version: manifest.kit_version,
        app_name: manifest.app_name,
        app_slug: manifest.app_slug,
        frontend: manifest.frontend,
        account_mode: manifest.account_mode,
        mail_driver: manifest.mail_driver,
        billing_providers: manifest.billing_providers,
        installed_modules,
        managed_files_clean,
        managed_files,
        available_modules: available_module_ids(),
    })
}

/// Export all shared `kit-core` TypeScript DTOs into `out_dir`.
///
/// # Errors
///
/// Returns [`KitError::ExportError`] if exporting fails.
pub fn export_types(out_dir: &Path) -> Result<ExportTypesReport, KitError> {
    let files = kit_core::export_core_types(out_dir).map_err(|err| KitError::ExportError {
        message: err.to_string(),
    })?;
    Ok(ExportTypesReport {
        ok: true,
        out_dir: out_dir.display().to_string(),
        files,
    })
}

fn parse_cargo(raw: &str) -> Result<DocumentMut, KitError> {
    raw.parse::<DocumentMut>()
        .map_err(|err| KitError::CargoToml {
            message: err.to_string(),
        })
}

fn table_has_dependency(table: &dyn TableLike, crate_name: &str) -> bool {
    for (key, item) in table.iter() {
        if key == crate_name {
            return true;
        }
        if let Some(dep_table) = item.as_table_like()
            && dep_table.get("package").and_then(Item::as_str) == Some(crate_name)
        {
            return true;
        }
    }
    false
}

fn cargo_has_dependency(doc: &DocumentMut, crate_name: &str) -> bool {
    const DEP_SECTIONS: &[&str] = &["dependencies", "dev-dependencies", "build-dependencies"];

    for section in DEP_SECTIONS {
        if let Some(table) = doc.get(section).and_then(Item::as_table_like)
            && table_has_dependency(table, crate_name)
        {
            return true;
        }
    }

    if let Some(targets) = doc.get("target").and_then(Item::as_table_like) {
        for (_cfg, target_item) in targets.iter() {
            if let Some(target_table) = target_item.as_table_like() {
                for section in DEP_SECTIONS {
                    if let Some(table) = target_table.get(section).and_then(Item::as_table_like)
                        && table_has_dependency(table, crate_name)
                    {
                        return true;
                    }
                }
            }
        }
    }

    false
}

/// Insert `<crate_name> = { path = "..." }` (or `{ version = "..." }`) under
/// `[dependencies]` while preserving existing comments, formatting, ordering,
/// and dependencies.
fn add_cargo_dependency(raw: &str, crate_name: &str, dep: &DepSpec) -> Result<String, KitError> {
    let mut doc = parse_cargo(raw)?;
    let dependencies = doc.entry("dependencies").or_insert_with(|| {
        let mut table = Table::new();
        table.set_implicit(false);
        Item::Table(table)
    });
    let table = dependencies
        .as_table_mut()
        .ok_or_else(|| KitError::CargoToml {
            message: "`dependencies` in Cargo.toml is not a table".to_owned(),
        })?;

    table.insert(crate_name, Item::Value(Value::InlineTable(dep.to_inline_table())));
    Ok(doc.to_string())
}

/// Apply all writes transactionally: on any failure, undo in reverse order.
fn apply_changes(
    app_dir: &Path,
    creates: &[FileCreate],
    updates: &[FileUpdate],
) -> Result<(), KitError> {
    let mut created_files: Vec<PathBuf> = Vec::new();
    let mut created_dirs: Vec<PathBuf> = Vec::new();
    let mut applied_updates: Vec<(PathBuf, Vec<u8>)> = Vec::new();

    let outcome: Result<(), KitError> = (|| {
        // Non-manifest updates first, manifest last.
        for update in updates.iter().filter(|u| u.rel != MANIFEST_JSON) {
            let target = app_dir.join(&update.rel);
            write_atomic(&target, &update.new).map_err(|err| KitError::Io {
                path: update.rel.clone(),
                message: err.to_string(),
            })?;
            applied_updates.push((target, update.old.clone()));
        }

        for create in creates {
            let target = app_dir.join(&create.rel);
            ensure_parent_dirs(app_dir, &target, &mut created_dirs).map_err(|err| {
                KitError::Io {
                    path: create.rel.clone(),
                    message: err.to_string(),
                }
            })?;
            create_new_atomic(&target, &create.bytes).map_err(|err| {
                if err.kind() == std::io::ErrorKind::AlreadyExists {
                    KitError::FileConflict {
                        paths: vec![create.rel.clone()],
                    }
                } else {
                    KitError::Io {
                        path: create.rel.clone(),
                        message: err.to_string(),
                    }
                }
            })?;
            created_files.push(target);
        }

        for update in updates.iter().filter(|u| u.rel == MANIFEST_JSON) {
            let target = app_dir.join(&update.rel);
            write_atomic(&target, &update.new).map_err(|err| KitError::Io {
                path: update.rel.clone(),
                message: err.to_string(),
            })?;
            applied_updates.push((target, update.old.clone()));
        }

        Ok(())
    })();

    if let Err(err) = outcome {
        for path in created_files.iter().rev() {
            let _ = fs::remove_file(path);
        }
        for (path, old_bytes) in applied_updates.iter().rev() {
            let _ = write_atomic(path, old_bytes);
        }
        for dir in created_dirs.iter().rev() {
            let _ = fs::remove_dir(dir);
        }
        return Err(err);
    }
    Ok(())
}

fn temp_path_for(target: &Path) -> PathBuf {
    let parent = target.parent().unwrap_or_else(|| Path::new("."));
    let file_name = target
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("file");
    let seq = TMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    parent.join(format!(
        ".{file_name}.kit-cli-tmp-{}-{seq}",
        std::process::id()
    ))
}

fn sync_parent_dir(target: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        let Some(parent) = target.parent() else {
            return Ok(());
        };
        let dir = if parent.as_os_str().is_empty() {
            Path::new(".")
        } else {
            parent
        };
        File::open(dir)?.sync_all()
    }
    #[cfg(not(unix))]
    {
        let _ = target;
        Ok(())
    }
}

fn stage_temp(target: &Path, bytes: &[u8]) -> std::io::Result<PathBuf> {
    let tmp = temp_path_for(target);
    let _ = fs::remove_file(&tmp);
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&tmp)?;
    if let Err(err) = file.write_all(bytes).and_then(|()| file.sync_all()) {
        let _ = fs::remove_file(&tmp);
        return Err(err);
    }
    if let Ok(metadata) = fs::metadata(target) {
        let _ = fs::set_permissions(&tmp, metadata.permissions());
    }
    Ok(tmp)
}

fn write_atomic(target: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let tmp = stage_temp(target, bytes)?;
    if let Err(err) = fs::rename(&tmp, target) {
        let _ = fs::remove_file(&tmp);
        return Err(err);
    }
    sync_parent_dir(target)
}

/// Create a brand-new file atomically; never overwrites an existing path.
fn create_new_atomic(target: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if target.exists() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::AlreadyExists,
            "target file already exists",
        ));
    }
    let tmp = stage_temp(target, bytes)?;
    match fs::hard_link(&tmp, target) {
        Ok(()) => {
            let _ = fs::remove_file(&tmp);
            sync_parent_dir(target)
        }
        Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => {
            let _ = fs::remove_file(&tmp);
            Err(err)
        }
        Err(_) => {
            // Hard links unsupported on this filesystem; fall back to create_new.
            let result = OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(target)
                .and_then(|mut file| {
                    if let Err(err) = file.write_all(bytes).and_then(|()| file.sync_all()) {
                        drop(file);
                        let _ = fs::remove_file(target);
                        let _ = sync_parent_dir(target);
                        return Err(err);
                    }
                    Ok(())
                });
            let _ = fs::remove_file(&tmp);
            result?;
            sync_parent_dir(target)
        }
    }
}

fn ensure_parent_dirs(
    app_dir: &Path,
    target: &Path,
    created_dirs: &mut Vec<PathBuf>,
) -> std::io::Result<()> {
    let Some(parent) = target.parent() else {
        return Ok(());
    };
    let Ok(rel_parent) = parent.strip_prefix(app_dir) else {
        fs::create_dir_all(parent)?;
        return Ok(());
    };
    let mut current = app_dir.to_path_buf();
    for component in rel_parent.components() {
        current.push(component);
        if !current.exists() {
            fs::create_dir(&current)?;
            created_dirs.push(current.clone());
        }
    }
    Ok(())
}
