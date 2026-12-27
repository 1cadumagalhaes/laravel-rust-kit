use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;
use serde_json::json;
use sha2::{Digest, Sha256};
use toml_edit::{DocumentMut, InlineTable, Item, Table, TableLike, Value};

use crate::errors::KitError;
use crate::landing::{stage_landing_integration_with_mode, validate_landing_mode};

pub use crate::errors::ManagedFileConflict;
use crate::manifest::{MANIFEST_SCHEMA_VERSION, Manifest, validate_app_slug, validate_relative_path};
use crate::registry::{ModuleSpec, available_module_ids, find_module, scaffold_template};
use crate::{REACT_SHELL_FILES, SVELTE_SHELL_FILES, VUE_SHELL_FILES};

pub const KIT_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const MODULES_REGISTERED_RS: &str = "src/modules/registered.rs";
pub const POLICIES_REGISTERED_RS: &str = "src/policies/registered.rs";
pub const MANIFEST_JSON: &str = ".kit/manifest.json";
pub const LOCK_FILE: &str = ".kit/.lock";
pub const CARGO_TOML: &str = "Cargo.toml";
pub const KIT_CONFIG_RS: &str = "src/config/kit.rs";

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
        "postmark" => Ok("postmark"),
        other => Err(KitError::InvalidOption {
            message: format!(
                "unsupported mail driver `{other}` (expected: log, smtp, resend, ses, or postmark)"
            ),
        }),
    }
}

/// Validate `--frontend`.
///
/// # Errors
///
/// Returns [`KitError::InvalidOption`] for any frontend other than `vue`,
/// `react`, or `svelte`.
pub fn parse_frontend(raw: &str) -> Result<&'static str, KitError> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "vue" => Ok("vue"),
        "react" => Ok("react"),
        "svelte" => Ok("svelte"),
        other => Err(KitError::InvalidOption {
            message: format!(
                "unsupported frontend `{other}` (expected: vue, react, or svelte)"
            ),
        }),
    }
}

/// Page file extension for a normalized frontend id.
///
/// # Errors
///
/// Returns [`KitError::InvalidOption`] for an unsupported frontend id.
pub fn frontend_page_extension(frontend: &str) -> Result<&'static str, KitError> {
    match frontend {
        "vue" => Ok(".vue"),
        "react" => Ok(".tsx"),
        "svelte" => Ok(".svelte"),
        other => Err(KitError::InvalidOption {
            message: format!(
                "unsupported frontend `{other}` (expected: vue, react, or svelte)"
            ),
        }),
    }
}

/// Embedded shell directory name for a normalized frontend id.
///
/// # Errors
///
/// Returns [`KitError::InvalidOption`] for an unsupported frontend id.
pub fn frontend_shell_name(frontend: &str) -> Result<&'static str, KitError> {
    match frontend {
        "vue" => Ok("vue-shell"),
        "react" => Ok("react-shell"),
        "svelte" => Ok("svelte-shell"),
        other => Err(KitError::InvalidOption {
            message: format!(
                "unsupported frontend `{other}` (expected: vue, react, or svelte)"
            ),
        }),
    }
}

/// Embedded overlay slice for a normalized frontend id.
///
/// # Errors
///
/// Returns [`KitError::InvalidOption`] for an unsupported frontend id.
pub fn frontend_overlay_files(
    frontend: &str,
) -> Result<&'static [(&'static str, &'static [u8])], KitError> {
    match frontend {
        "vue" => Ok(VUE_SHELL_FILES),
        "react" => Ok(REACT_SHELL_FILES),
        "svelte" => Ok(SVELTE_SHELL_FILES),
        other => Err(KitError::InvalidOption {
            message: format!(
                "unsupported frontend `{other}` (expected: vue, react, or svelte)"
            ),
        }),
    }
}

/// Paths that belong to the Vue shell overlay and must be dropped from the
/// base template when assembling a React or Svelte application template.
#[must_use]
pub fn is_vue_frontend_only_path(rel: &str) -> bool {
    matches!(
        rel,
        "package.json"
            | "package-lock.json"
            | "tsconfig.json"
            | "vite.config.ts"
            | "components.json"
            | ".npmrc"
            | "resources/views/app.html"
            | "resources/css/app.css"
    ) || rel.starts_with("resources/js/")
}

/// Assemble the embedded template slice for a normalized frontend id.
///
/// The Vue shell is the shared base (Rust sources, Dockerfile, compose,
/// database, public assets, vendor, CI, dotfiles). React and Svelte reuse the
/// non-frontend base files and overlay their own frontend assets.
///
/// # Errors
///
/// Returns [`KitError::MissingTemplate`] when no templates were embedded at
/// build time, or [`KitError::InvalidOption`] for an unsupported frontend id.
pub fn embedded_templates_for_frontend(
    frontend: &str,
) -> Result<Vec<(&'static str, &'static [u8])>, KitError> {
    if VUE_SHELL_FILES.is_empty() {
        return Err(KitError::MissingTemplate {
            module: "vue-shell".to_owned(),
            path: "templates/vue-shell (no template files were embedded at build time)".to_owned(),
        });
    }
    if frontend == "vue" {
        return Ok(VUE_SHELL_FILES.to_vec());
    }
    let overlay = frontend_overlay_files(frontend)?;
    if overlay.is_empty() {
        return Err(KitError::MissingTemplate {
            module: frontend_shell_name(frontend)?.to_owned(),
            path: format!(
                "templates/{frontend}-shell (no template files were embedded at build time)"
            ),
        });
    }
    let mut merged: BTreeMap<&'static str, &'static [u8]> = BTreeMap::new();
    for (rel, bytes) in VUE_SHELL_FILES {
        if !is_vue_frontend_only_path(rel) {
            merged.insert(*rel, *bytes);
        }
    }
    for (rel, bytes) in overlay {
        merged.insert(*rel, *bytes);
    }
    Ok(merged.into_iter().collect())
}

/// Look up `rel` in the selected frontend's own overlay slice only.
#[must_use]
pub fn embedded_frontend_bytes(frontend: &str, rel: &str) -> Option<&'static [u8]> {
    frontend_overlay_files(frontend)
        .ok()?
        .iter()
        .find(|(template_rel, _)| *template_rel == rel)
        .map(|(_, bytes)| *bytes)
}

/// Parse, normalize, and validate comma-separated billing providers.
///
/// # Errors
///
/// Returns [`KitError::InvalidOption`] for unknown providers.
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
                out.insert("polar".to_owned());
            }
            "woovi" => {
                out.insert("woovi".to_owned());
            }
            other => {
                return Err(KitError::InvalidOption {
                    message: format!(
                        "unsupported billing provider `{other}` (expected: stripe, abacate_pay, polar, or woovi)"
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
/// Wires the installed module providers, the cross-module role catalog,
/// billing adapters, environment-backed app configuration, the auth/tenant
/// middleware bridge, route registration, and TypeScript type exports. The
/// generated code compiles with zero warnings for every module combination.
///
/// # Errors
///
/// Returns [`KitError::InvalidManifest`] if any installed module id is unknown.
pub fn render_modules_registered(
    installed_modules: &[String],
    billing_providers: &[String],
    mail_driver: &str,
) -> Result<String, KitError> {
    for module_id in installed_modules {
        if find_module(module_id).is_none() {
            return Err(KitError::InvalidManifest {
                message: format!("installed module `{module_id}` is not in the kit registry"),
            });
        }
    }

    let has_auth = installed_modules.iter().any(|m| m == "auth");
    let has_tenancy = installed_modules.iter().any(|m| m == "tenancy");
    let has_billing = installed_modules.iter().any(|m| m == "billing");
    let has_api = installed_modules.iter().any(|m| m == "api");
    let has_mcp = installed_modules.iter().any(|m| m == "mcp");
    let has_storage = installed_modules.iter().any(|m| m == "storage");
    let has_notifications = installed_modules.iter().any(|m| m == "notifications");
    let has_privacy = installed_modules.iter().any(|m| m == "privacy");
    let has_oauth = installed_modules.iter().any(|m| m == "oauth");
    let has_flags = installed_modules.iter().any(|m| m == "flags");
    let has_admin = installed_modules.iter().any(|m| m == "admin");
    let smtp = mail_driver == "smtp";
    let postmark = mail_driver == "postmark";
    let stripe_enabled = has_billing && billing_providers.iter().any(|p| p == "stripe");
    let abacate_enabled = has_billing && billing_providers.iter().any(|p| p == "abacate_pay");
    let polar_enabled = has_billing && billing_providers.iter().any(|p| p == "polar");
    let woovi_enabled = has_billing && billing_providers.iter().any(|p| p == "woovi");
    let has_config_work = smtp || postmark;
    // `AppBillingAdaptersProvider::config`, `AppOAuthProvider::config`,
    // `AppMcpProvider::config`, `AppSmtpConfigProvider::config`, and
    // `configure_app` (for `smtp` and `postmark`) use `env_string`.
    let has_env_string = smtp || postmark || has_billing || has_oauth || has_mcp;
    let has_provider_adds = has_auth
        || has_tenancy
        || has_billing
        || has_api
        || has_mcp
        || has_storage
        || has_notifications
        || has_privacy
        || has_oauth
        || has_flags
        || has_admin
        || smtp
        || postmark;

    let mut out = String::new();
    out.push_str("// @generated by kit-cli — DO NOT EDIT MANUALLY.\n");
    out.push_str("// Put custom application providers in `src/modules/mod.rs` instead.\n\n");
    out.push_str("use laravel::foundation::{Providers, ServiceProvider};\n\n");
    out.push_str("/// The installed modules.\n");
    out.push_str("#[derive(Debug, Default, Clone, Copy)]\n");
    out.push_str("pub struct RegisteredModulesProvider;\n\n");
    out.push_str("impl ServiceProvider for RegisteredModulesProvider {\n");
    let providers_param = if has_provider_adds {
        "providers"
    } else {
        "_providers"
    };
    out.push_str(&format!(
        "    fn providers(&self, {providers_param}: &mut Providers) {{\n"
    ));
    if has_auth {
        out.push_str("        providers.add(kit_auth::AuthServiceProvider::from_env());\n");
    }
    if has_tenancy {
        out.push_str("        providers.add(kit_tenancy::TenancyServiceProvider::new(tenancy_config()));\n");
    }
    if has_billing {
        out.push_str("        providers.add(kit_billing::BillingServiceProvider);\n");
        out.push_str("        providers.add(AppBillingAdaptersProvider::default());\n");
    }
    if has_api {
        out.push_str("        providers.add(kit_api::ApiServiceProvider);\n");
        out.push_str("        providers.add(AppApiProvider);\n");
    }
    if has_mcp {
        out.push_str("        providers.add(kit_mcp::McpServiceProvider);\n");
        out.push_str("        providers.add(AppMcpProvider::default());\n");
    }
    if has_storage {
        out.push_str("        providers.add(kit_storage::StorageServiceProvider::new());\n");
    }
    if has_notifications {
        out.push_str("        providers.add(kit_notifications::NotificationsServiceProvider);\n");
        out.push_str("        providers.add(AppNotificationsProvider);\n");
    }
    if has_privacy {
        out.push_str("        providers.add(kit_privacy::PrivacyServiceProvider::new());\n");
        out.push_str("        providers.add(AppPrivacyProvider);\n");
    }
    if has_oauth {
        out.push_str("        providers.add(kit_oauth::OAuthServiceProvider);\n");
        out.push_str("        providers.add(AppOAuthProvider::default());\n");
    }
    if has_flags {
        out.push_str("        providers.add(kit_flags::FlagsServiceProvider::new());\n");
    }
    if has_admin {
        out.push_str("        providers.add(kit_admin::AdminServiceProvider::new());\n");
    }
    if smtp {
        out.push_str("        providers.add(kit_mail_smtp::KitMailSmtpServiceProvider);\n");
        out.push_str("        providers.add(AppSmtpConfigProvider::default());\n");
    }
    if postmark {
        out.push_str(
            "        providers.add(kit_core::mail_postmark::KitMailPostmarkServiceProvider);\n",
        );
    }
    out.push_str("    }\n}\n");

    if has_env_string {
        out.push_str("\nfn env_string(env: &laravel::config::Env, key: &str) -> Option<String> {\n");
        out.push_str("    env.get::<String>(key)\n");
        out.push_str("        .map(|value| value.trim().to_owned())\n");
        out.push_str("        .filter(|value| !value.is_empty())\n");
        out.push_str("}\n");
    }

    if has_tenancy {
        out.push_str("\nfn tenancy_config() -> kit_tenancy::TenancyConfig {\n");
        let has_catalog_extensions = has_auth
            || has_billing
            || has_storage
            || has_privacy
            || has_notifications
            || has_oauth
            || has_api;
        let mut_decl = if has_catalog_extensions { "mut " } else { "" };
        out.push_str(&format!(
            "    let {mut_decl}owner: Vec<String> = kit_tenancy::TENANCY_PERMISSIONS\n"
        ));
        out.push_str("        .iter()\n");
        out.push_str("        .map(|permission| (*permission).to_owned())\n");
        out.push_str("        .collect();\n");
        out.push_str(&format!(
            "    let {mut_decl}admin: Vec<String> = kit_tenancy::TENANCY_PERMISSIONS\n"
        ));
        out.push_str("        .iter()\n");
        out.push_str("        .copied()\n");
        out.push_str("        .filter(|permission| *permission != kit_tenancy::PERM_ACCOUNT_DELETE)\n");
        out.push_str("        .map(str::to_owned)\n");
        out.push_str("        .collect();\n");
        out.push_str(&format!("    let {mut_decl}member: Vec<String> = vec![\n"));
        out.push_str("        kit_tenancy::PERM_ACCOUNT_READ.to_owned(),\n");
        out.push_str("        kit_tenancy::PERM_MEMBERS_READ.to_owned(),\n");
        out.push_str("    ];\n");
        if has_auth {
            out.push_str("    let auth_permissions: Vec<String> = kit_auth::auth_permissions()\n");
            out.push_str("        .into_iter()\n");
            out.push_str("        .map(|permission| permission.key)\n");
            out.push_str("        .collect();\n");
            out.push_str("    owner.extend(auth_permissions.iter().cloned());\n");
            out.push_str("    admin.extend(auth_permissions.iter().cloned());\n");
            out.push_str("    member.extend(auth_permissions);\n");
        }
        if has_billing {
            out.push_str("    let billing_permissions = [\n");
            out.push_str("        kit_billing::PERMISSION_READ.to_owned(),\n");
            out.push_str("        kit_billing::PERMISSION_MANAGE.to_owned(),\n");
            out.push_str("    ];\n");
            out.push_str("    owner.extend(billing_permissions.iter().cloned());\n");
            out.push_str("    admin.extend(billing_permissions.iter().cloned());\n");
            out.push_str("    member.push(kit_billing::PERMISSION_READ.to_owned());\n");
        }
        if has_storage {
            out.push_str("    let storage_permissions = [\n");
            out.push_str("        kit_storage::PERM_STORAGE_READ.to_owned(),\n");
            out.push_str("        kit_storage::PERM_STORAGE_WRITE.to_owned(),\n");
            out.push_str("        kit_storage::PERM_STORAGE_DELETE.to_owned(),\n");
            out.push_str("    ];\n");
            out.push_str("    owner.extend(storage_permissions.iter().cloned());\n");
            out.push_str("    admin.extend(storage_permissions.iter().cloned());\n");
            out.push_str("    member.push(kit_storage::PERM_STORAGE_READ.to_owned());\n");
            out.push_str("    member.push(kit_storage::PERM_STORAGE_WRITE.to_owned());\n");
        }
        if has_privacy {
            out.push_str("    let privacy_permissions: Vec<String> = kit_privacy::PRIVACY_PERMISSIONS\n");
            out.push_str("        .iter()\n");
            out.push_str("        .map(|permission| (*permission).to_owned())\n");
            out.push_str("        .collect();\n");
            out.push_str("    owner.extend(privacy_permissions.iter().cloned());\n");
            out.push_str("    admin.extend(privacy_permissions.iter().cloned());\n");
            out.push_str("    member.extend(privacy_permissions);\n");
        }
        if has_notifications {
            out.push_str("    let notification_permissions = [\n");
            out.push_str("        kit_notifications::PERMISSION_READ.to_owned(),\n");
            out.push_str("        kit_notifications::PERMISSION_MANAGE.to_owned(),\n");
            out.push_str("    ];\n");
            out.push_str("    owner.extend(notification_permissions.iter().cloned());\n");
            out.push_str("    admin.extend(notification_permissions.iter().cloned());\n");
            out.push_str("    member.extend(notification_permissions);\n");
        }
        if has_oauth {
            out.push_str("    let oauth_permissions = [\n");
            out.push_str("        kit_oauth::PERMISSION_READ.to_owned(),\n");
            out.push_str("        kit_oauth::PERMISSION_MANAGE.to_owned(),\n");
            out.push_str("    ];\n");
            out.push_str("    owner.extend(oauth_permissions.iter().cloned());\n");
            out.push_str("    admin.extend(oauth_permissions.iter().cloned());\n");
            out.push_str("    member.push(kit_oauth::PERMISSION_READ.to_owned());\n");
        }
        if has_api {
            out.push_str("    let api_permissions = [\n");
            out.push_str("        kit_api::PERMISSION_READ.to_owned(),\n");
            out.push_str("        kit_api::PERMISSION_MANAGE.to_owned(),\n");
            out.push_str("    ];\n");
            out.push_str("    owner.extend(api_permissions.iter().cloned());\n");
            out.push_str("    admin.extend(api_permissions.iter().cloned());\n");
            out.push_str("    member.push(kit_api::PERMISSION_READ.to_owned());\n");
        }
        out.push_str("    let catalog = kit_tenancy::RoleCatalog::default()\n");
        out.push_str("        .with_role(\"owner\", owner)\n");
        out.push_str("        .with_role(\"admin\", admin)\n");
        out.push_str("        .with_role(\"member\", member);\n");
        out.push_str("    kit_tenancy::TenancyConfig::default()\n");
        out.push_str("        .with_account_mode(crate::config::kit::ACCOUNT_MODE)\n");
        out.push_str("        .with_role_catalog(catalog)\n");
        out.push_str("}\n");
    }

    if has_billing {
        out.push_str("\n#[derive(Debug, Clone, Default)]\n");
        out.push_str("pub struct AppBillingAdaptersProvider {\n");
        out.push_str("    prepared: std::sync::Arc<std::sync::Mutex<Option<PreparedBillingAdapters>>>,\n");
        out.push_str("    errors: std::sync::Arc<std::sync::Mutex<Vec<String>>>,\n");
        out.push_str("}\n\n");
        out.push_str("#[derive(Debug, Clone, Default)]\n");
        out.push_str("struct PreparedBillingAdapters {\n");
        out.push_str("    cipher: Option<kit_billing::BillingPiiCipher>,\n");
        if stripe_enabled {
            out.push_str("    stripe: Option<kit_billing_stripe::StripeConfig>,\n");
        }
        if abacate_enabled {
            out.push_str("    abacate_pay: Option<kit_billing_abacatepay::AbacatePayConfig>,\n");
        }
        if polar_enabled {
            out.push_str("    polar: Option<kit_billing_polar::PolarConfig>,\n");
        }
        if woovi_enabled {
            out.push_str("    woovi: Option<kit_billing_woovi::WooviConfig>,\n");
        }
        out.push_str("}\n\n");
        out.push_str("impl AppBillingAdaptersProvider {\n");
        out.push_str("    fn record_error(&self, error: String) {\n");
        out.push_str("        match self.errors.lock() {\n");
        out.push_str("            Ok(mut errors) => errors.push(error),\n");
        out.push_str("            Err(poison) => poison.into_inner().push(error),\n");
        out.push_str("        }\n");
        out.push_str("    }\n");
        out.push_str("}\n\n");
    out.push_str("impl ServiceProvider for AppBillingAdaptersProvider {\n");
    out.push_str("    fn config(&self, config: &mut laravel::config::Config, env: &laravel::config::Env) {\n");
    out.push_str("        let defaults = kit_billing::BillingConfig::default();\n");
    out.push_str("        let environment = match env_string(env, \"BILLING_ENVIRONMENT\") {\n");
    out.push_str("            Some(raw) => match raw\n");
    out.push_str("                .to_ascii_lowercase()\n");
    out.push_str("                .parse::<kit_core::billing::BillingEnvironment>()\n");
    out.push_str("            {\n");
    out.push_str("                Ok(environment) => environment,\n");
    out.push_str("                Err(error) => {\n");
    out.push_str("                    self.record_error(format!(\n");
    out.push_str("                        \"invalid BILLING_ENVIRONMENT `{raw}`: {error}\"\n");
    out.push_str("                    ));\n");
    out.push_str("                    defaults.default_environment\n");
    out.push_str("                }\n");
    out.push_str("            },\n");
    out.push_str("            None => defaults.default_environment,\n");
    out.push_str("        };\n");
    out.push_str("        let merchant_country = match env_string(env, \"BILLING_MERCHANT_COUNTRY\") {\n");
    out.push_str("            Some(raw) => match raw\n");
    out.push_str("                .to_ascii_uppercase()\n");
    out.push_str("                .parse::<kit_core::billing::CountryCode>()\n");
    out.push_str("            {\n");
    out.push_str("                Ok(country) => country,\n");
    out.push_str("                Err(error) => {\n");
    out.push_str("                    self.record_error(format!(\n");
    out.push_str("                        \"invalid BILLING_MERCHANT_COUNTRY `{raw}`: {error}\"\n");
    out.push_str("                    ));\n");
    out.push_str("                    defaults.merchant_country\n");
    out.push_str("                }\n");
    out.push_str("            },\n");
    out.push_str("            None => defaults.merchant_country,\n");
    out.push_str("        };\n");
    out.push_str("        let mut billing = config\n");
    out.push_str("            .section::<kit_billing::BillingConfig>()\n");
    out.push_str("            .clone();\n");
    out.push_str("        billing.default_environment = environment;\n");
    out.push_str("        billing.merchant_country = merchant_country;\n");
    out.push_str("        config.set(billing);\n");
        out.push_str("        let cipher = match kit_billing::http::build_cipher_from_env(env) {\n");
        out.push_str("            Ok(cipher) => cipher,\n");
        out.push_str("            Err(error) => {\n");
        out.push_str("                self.record_error(format!(\"invalid billing PII configuration: {error}\"));\n");
        out.push_str("                None\n");
        out.push_str("            }\n");
        out.push_str("        };\n");
        if stripe_enabled {
            out.push_str("        let stripe = match env_string(env, \"STRIPE_API_KEY\") {\n");
            out.push_str("            Some(api_key) => {\n");
            out.push_str("                let webhook_secret =\n");
            out.push_str("                    env_string(env, \"STRIPE_WEBHOOK_SECRET\").unwrap_or_default();\n");
            out.push_str("                let mut stripe = kit_billing_stripe::StripeConfig::new(\n");
            out.push_str("                    api_key,\n");
            out.push_str("                    webhook_secret,\n");
            out.push_str("                    environment,\n");
            out.push_str("                )\n");
            out.push_str("                .with_merchant_country(merchant_country);\n");
            out.push_str("                if let Some(api_base_url) = env_string(env, \"STRIPE_API_BASE_URL\") {\n");
            out.push_str("                    stripe = stripe.with_api_base_url(api_base_url);\n");
            out.push_str("                }\n");
            out.push_str("                Some(stripe)\n");
            out.push_str("            }\n");
            out.push_str("            None => {\n");
            out.push_str("                if env_string(env, \"STRIPE_WEBHOOK_SECRET\").is_some() {\n");
            out.push_str("                    self.record_error(\n");
            out.push_str("                        \"STRIPE_WEBHOOK_SECRET is set but STRIPE_API_KEY is missing\"\n");
            out.push_str("                            .to_owned(),\n");
            out.push_str("                    );\n");
            out.push_str("                }\n");
            out.push_str("                None\n");
            out.push_str("            }\n");
            out.push_str("        };\n");
        }
        if abacate_enabled {
            out.push_str("        let abacate_pay = match env_string(env, \"ABACATEPAY_API_KEY\") {\n");
            out.push_str("            Some(api_key) => {\n");
            out.push_str("                let webhook_secret =\n");
            out.push_str("                    env_string(env, \"ABACATEPAY_WEBHOOK_SECRET\").unwrap_or_default();\n");
            out.push_str("                let webhook_public_key =\n");
            out.push_str("                    env_string(env, \"ABACATEPAY_WEBHOOK_PUBLIC_KEY\").unwrap_or_default();\n");
            out.push_str("                let mut abacate_pay = kit_billing_abacatepay::AbacatePayConfig::new(\n");
            out.push_str("                    api_key,\n");
            out.push_str("                    environment,\n");
            out.push_str("                )\n");
            out.push_str("                .webhook_secret(webhook_secret)\n");
            out.push_str("                .webhook_public_key(webhook_public_key);\n");
            out.push_str("                if let Some(api_base_url) =\n");
            out.push_str("                    env_string(env, \"ABACATEPAY_API_BASE_URL\")\n");
            out.push_str("                {\n");
            out.push_str("                    abacate_pay = abacate_pay.api_base_url(api_base_url);\n");
            out.push_str("                }\n");
            out.push_str("                Some(abacate_pay)\n");
            out.push_str("            }\n");
            out.push_str("            None => {\n");
            out.push_str("                if env_string(env, \"ABACATEPAY_WEBHOOK_SECRET\").is_some()\n");
            out.push_str("                    || env_string(env, \"ABACATEPAY_WEBHOOK_PUBLIC_KEY\").is_some()\n");
            out.push_str("                {\n");
            out.push_str("                    self.record_error(\n");
            out.push_str("                        \"ABACATEPAY webhook configuration is set but ABACATEPAY_API_KEY is missing\"\n");
            out.push_str("                            .to_owned(),\n");
            out.push_str("                    );\n");
            out.push_str("                }\n");
            out.push_str("                None\n");
            out.push_str("            }\n");
            out.push_str("        };\n");
        }
        if polar_enabled {
            out.push_str("        let polar = match env_string(env, \"POLAR_ACCESS_TOKEN\") {\n");
            out.push_str("            Some(access_token) => {\n");
            out.push_str("                let webhook_secret =\n");
            out.push_str("                    env_string(env, \"POLAR_WEBHOOK_SECRET\").unwrap_or_default();\n");
            out.push_str("                let mut polar = kit_billing_polar::PolarConfig::new(\n");
            out.push_str("                    access_token,\n");
            out.push_str("                    webhook_secret,\n");
            out.push_str("                    environment,\n");
            out.push_str("                );\n");
            out.push_str("                if let Some(api_base_url) = env_string(env, \"POLAR_API_BASE_URL\") {\n");
            out.push_str("                    polar = polar.with_api_base_url(api_base_url);\n");
            out.push_str("                }\n");
            out.push_str("                if let Some(raw) = env_string(env, \"POLAR_WEBHOOK_TOLERANCE_SECS\") {\n");
            out.push_str("                    match raw.trim().parse::<i64>() {\n");
            out.push_str("                        Ok(secs) => polar = polar.with_webhook_tolerance_secs(secs),\n");
            out.push_str("                        Err(error) => self.record_error(format!(\n");
            out.push_str("                            \"invalid POLAR_WEBHOOK_TOLERANCE_SECS `{raw}`: {error}\"\n");
            out.push_str("                        )),\n");
            out.push_str("                    }\n");
            out.push_str("                }\n");
            out.push_str("                if let Some(raw) = env_string(env, \"POLAR_ALLOW_LEGACY_UTF8_WEBHOOK_SECRET\") {\n");
            out.push_str("                    match raw.trim().to_ascii_lowercase().as_str() {\n");
            out.push_str("                        \"1\" | \"true\" | \"yes\" | \"on\" => {\n");
            out.push_str("                            polar = polar.with_legacy_utf8_webhook_secret();\n");
            out.push_str("                        }\n");
            out.push_str("                        \"0\" | \"false\" | \"no\" | \"off\" => {}\n");
            out.push_str("                        _ => self.record_error(format!(\n");
            out.push_str("                            \"invalid POLAR_ALLOW_LEGACY_UTF8_WEBHOOK_SECRET `{raw}` (expected true or false)\"\n");
            out.push_str("                        )),\n");
            out.push_str("                    }\n");
            out.push_str("                }\n");
            out.push_str("                Some(polar)\n");
            out.push_str("            }\n");
            out.push_str("            None => {\n");
            out.push_str("                if env_string(env, \"POLAR_WEBHOOK_SECRET\").is_some() {\n");
            out.push_str("                    self.record_error(\n");
            out.push_str("                        \"POLAR_WEBHOOK_SECRET is set but POLAR_ACCESS_TOKEN is missing\"\n");
            out.push_str("                            .to_owned(),\n");
            out.push_str("                    );\n");
            out.push_str("                }\n");
            out.push_str("                None\n");
            out.push_str("            }\n");
            out.push_str("        };\n");
        }
        if woovi_enabled {
            out.push_str("        let woovi = match env_string(env, \"WOOVI_APP_ID\") {\n");
            out.push_str("            Some(app_id) => {\n");
            out.push_str("                let mut woovi = kit_billing_woovi::WooviConfig::new(app_id, environment);\n");
            out.push_str("                if let Some(raw) = env_string(env, \"WOOVI_WEBHOOK_PUBLIC_KEYS_PEM\") {\n");
            out.push_str("                    let keys = raw\n");
            out.push_str("                        .split(\"||\")\n");
            out.push_str("                        .map(|pem| pem.trim().replace(\"\\\\n\", \"\\n\"))\n");
            out.push_str("                        .filter(|pem| !pem.is_empty())\n");
            out.push_str("                        .collect::<Vec<String>>();\n");
            out.push_str("                    woovi = woovi.webhook_public_keys_pem(keys);\n");
            out.push_str("                }\n");
            out.push_str("                if let Some(secret) = env_string(env, \"WOOVI_WEBHOOK_HMAC_SECRET\") {\n");
            out.push_str("                    woovi = woovi.webhook_hmac_secret(secret);\n");
            out.push_str("                }\n");
            out.push_str("                if let Some(header) = env_string(env, \"WOOVI_WEBHOOK_AUTH_HEADER\") {\n");
            out.push_str("                    woovi = woovi.webhook_auth_header(header);\n");
            out.push_str("                }\n");
            out.push_str("                if let Some(api_base_url) = env_string(env, \"WOOVI_API_BASE_URL\") {\n");
            out.push_str("                    woovi = woovi.api_base_url(api_base_url);\n");
            out.push_str("                }\n");
            out.push_str("                if let Some(raw) = env_string(env, \"WOOVI_PUBLIC_KEY_REFRESH_COOLDOWN_SECS\") {\n");
            out.push_str("                    match raw.trim().parse::<u64>() {\n");
            out.push_str("                        Ok(secs) => {\n");
            out.push_str("                            woovi = woovi.public_key_refresh_cooldown(std::time::Duration::from_secs(secs));\n");
            out.push_str("                        }\n");
            out.push_str("                        Err(error) => self.record_error(format!(\n");
            out.push_str("                            \"invalid WOOVI_PUBLIC_KEY_REFRESH_COOLDOWN_SECS `{raw}`: {error}\"\n");
            out.push_str("                        )),\n");
            out.push_str("                    }\n");
            out.push_str("                }\n");
            out.push_str("                if let Some(raw) = env_string(env, \"WOOVI_ENSURE_SAME_TAX_ID\") {\n");
            out.push_str("                    match raw.trim().to_ascii_lowercase().as_str() {\n");
            out.push_str("                        \"1\" | \"true\" | \"yes\" | \"on\" => {\n");
            out.push_str("                            woovi = woovi.ensure_same_tax_id(true);\n");
            out.push_str("                        }\n");
            out.push_str("                        \"0\" | \"false\" | \"no\" | \"off\" | \"\" => {}\n");
            out.push_str("                        _ => self.record_error(format!(\n");
            out.push_str("                            \"invalid WOOVI_ENSURE_SAME_TAX_ID `{raw}` (expected true or false)\"\n");
            out.push_str("                        )),\n");
            out.push_str("                    }\n");
            out.push_str("                }\n");
            out.push_str("                Some(woovi)\n");
            out.push_str("            }\n");
            out.push_str("            None => {\n");
            out.push_str("                if env_string(env, \"WOOVI_WEBHOOK_HMAC_SECRET\").is_some()\n");
            out.push_str("                    || env_string(env, \"WOOVI_WEBHOOK_AUTH_HEADER\").is_some()\n");
            out.push_str("                    || env_string(env, \"WOOVI_WEBHOOK_PUBLIC_KEYS_PEM\").is_some()\n");
            out.push_str("                {\n");
            out.push_str("                    self.record_error(\n");
            out.push_str("                        \"Woovi webhook configuration is set but WOOVI_APP_ID is missing\"\n");
            out.push_str("                            .to_owned(),\n");
            out.push_str("                    );\n");
            out.push_str("                }\n");
            out.push_str("                None\n");
            out.push_str("            }\n");
            out.push_str("        };\n");
        }
        out.push_str("        let prepared = PreparedBillingAdapters {\n");
        out.push_str("            cipher,\n");
        if stripe_enabled {
            out.push_str("            stripe,\n");
        }
        if abacate_enabled {
            out.push_str("            abacate_pay,\n");
        }
        if polar_enabled {
            out.push_str("            polar,\n");
        }
        if woovi_enabled {
            out.push_str("            woovi,\n");
        }
        out.push_str("        };\n");
        out.push_str("        match self.prepared.lock() {\n");
        out.push_str("            Ok(mut slot) => *slot = Some(prepared),\n");
        out.push_str("            Err(poison) => *poison.into_inner() = Some(prepared),\n");
        out.push_str("        }\n");
        out.push_str("    }\n\n");
        out.push_str("    fn register(&self, app: &mut laravel::container::Registrar) {\n");
        out.push_str("        let prepared = match self.prepared.lock() {\n");
        out.push_str("            Ok(guard) => guard.clone().unwrap_or_default(),\n");
        out.push_str("            Err(poison) => poison.into_inner().clone().unwrap_or_default(),\n");
        out.push_str("        };\n");
        let registry_mut = if stripe_enabled || abacate_enabled || polar_enabled || woovi_enabled {
            "mut "
        } else {
            ""
        };
        out.push_str(&format!(
            "        let {registry_mut}registry = kit_billing::BillingProviderRegistry::new();\n"
        ));
        if stripe_enabled {
            out.push_str("        if let Some(config) = prepared.stripe.clone() {\n");
            out.push_str("            match kit_billing_stripe::StripeBillingProvider::new(config) {\n");
            out.push_str("                Ok(provider) => {\n");
            out.push_str("                    registry.register(std::sync::Arc::new(provider));\n");
            out.push_str("                }\n");
            out.push_str("                Err(error) => self.record_error(format!(\n");
            out.push_str("                    \"Stripe billing provider configuration is invalid: {error}\"\n");
            out.push_str("                )),\n");
            out.push_str("            }\n");
            out.push_str("        }\n");
        }
        if abacate_enabled {
            out.push_str("        if let Some(config) = prepared.abacate_pay.clone() {\n");
            out.push_str("            match kit_billing_abacatepay::AbacatePayBillingProvider::new(config) {\n");
            out.push_str("                Ok(provider) => {\n");
            out.push_str("                    registry.register(std::sync::Arc::new(provider));\n");
            out.push_str("                }\n");
            out.push_str("                Err(error) => self.record_error(format!(\n");
            out.push_str("                    \"AbacatePay billing provider configuration is invalid: {error}\"\n");
            out.push_str("                )),\n");
            out.push_str("            }\n");
            out.push_str("        }\n");
        }
        if polar_enabled {
            out.push_str("        if let Some(config) = prepared.polar.clone() {\n");
            out.push_str("            match kit_billing_polar::PolarBillingProvider::new(config) {\n");
            out.push_str("                Ok(provider) => {\n");
            out.push_str("                    registry.register(std::sync::Arc::new(provider));\n");
            out.push_str("                }\n");
            out.push_str("                Err(error) => self.record_error(format!(\n");
            out.push_str("                    \"Polar billing provider configuration is invalid: {error}\"\n");
            out.push_str("                )),\n");
            out.push_str("            }\n");
            out.push_str("        }\n");
        }
        if woovi_enabled {
            out.push_str("        if let Some(config) = prepared.woovi.clone() {\n");
            out.push_str("            match kit_billing_woovi::WooviBillingProvider::new(config) {\n");
            out.push_str("                Ok(provider) => {\n");
            out.push_str("                    registry.register(std::sync::Arc::new(provider));\n");
            out.push_str("                }\n");
            out.push_str("                Err(error) => self.record_error(format!(\n");
            out.push_str("                    \"Woovi billing provider configuration is invalid: {error}\"\n");
            out.push_str("                )),\n");
            out.push_str("            }\n");
            out.push_str("        }\n");
        }
        out.push_str("        app.instance(registry.clone());\n");
        out.push_str("        if let Some(cipher) = prepared.cipher.clone() {\n");
        out.push_str("            let billing_config = app\n");
        out.push_str("                .config()\n");
        out.push_str("                .section::<kit_billing::BillingConfig>()\n");
        out.push_str("                .clone();\n");
        out.push_str("            let service = kit_billing::BillingService::new(\n");
        out.push_str("                registry,\n");
        out.push_str("                std::sync::Arc::new(cipher),\n");
        out.push_str("                billing_config,\n");
        out.push_str("            );\n");
        out.push_str("            app.instance(service);\n");
        out.push_str("        }\n");
        out.push_str("    }\n\n");
        out.push_str("    async fn boot(&self, _app: &laravel::container::Container) -> laravel::Result<()> {\n");
        out.push_str("        let errors = match self.errors.lock() {\n");
        out.push_str("            Ok(guard) => guard.clone(),\n");
        out.push_str("            Err(poison) => poison.into_inner().clone(),\n");
        out.push_str("        };\n");
        out.push_str("        if errors.is_empty() {\n");
        out.push_str("            Ok(())\n");
        out.push_str("        } else {\n");
        out.push_str("            Err(laravel::Error::msg(errors.join(\"; \")))\n");
        out.push_str("        }\n");
        out.push_str("    }\n");
        out.push_str("}\n");
    }

    if has_auth {
        out.push_str("\npub fn configure_auth(\n");
        out.push_str("    auth: &mut laravel::auth::AuthConfig,\n");
        out.push_str("    _config: &laravel::config::Config,\n");
        out.push_str(") {\n");
        out.push_str("    auth.session::<kit_auth::AuthUserProvider>();\n");
        out.push_str("    auth.discover(\"kit_auth\");\n");
        out.push_str("}\n");
    } else {
        out.push_str("\npub fn configure_auth(\n");
        out.push_str("    _auth: &mut laravel::auth::AuthConfig,\n");
        out.push_str("    _config: &laravel::config::Config,\n");
        out.push_str(") {}\n");
    }

    if has_privacy {
        out.push_str("\n#[derive(Debug, Clone, Copy, Default)]\n");
        out.push_str("pub struct AppPrivacyProvider;\n\n");
        out.push_str("impl ServiceProvider for AppPrivacyProvider {\n");
        out.push_str("    fn register(&self, app: &mut laravel::container::Registrar) {\n");
        out.push_str("        app.singleton(|app: laravel::container::Container| async move {\n");
        out.push_str("            let storage = app.resolve::<kit_storage::StorageService>().await?;\n");
        out.push_str("            let privacy_registry = app\n");
        out.push_str("                .resolve::<kit_core::extensions::PrivacyRegistry>()\n");
        out.push_str("                .await?;\n");
        out.push_str("            let audit_registry = app\n");
        out.push_str("                .resolve::<kit_core::extensions::AuditRegistry>()\n");
        out.push_str("                .await?;\n");
        out.push_str("            let config = app.resolve::<kit_privacy::PrivacyConfig>().await?;\n");
        out.push_str("            let storage = kit_privacy::PrivacyStorage::new(storage.driver().clone());\n");
        out.push_str("            let sole_owner_guard: std::sync::Arc<dyn kit_privacy::SoleOwnerGuard> =\n");
        if has_tenancy {
            out.push_str("                std::sync::Arc::new(kit_privacy::PostgresSoleOwnerGuard::new());\n");
        } else {
            out.push_str("                std::sync::Arc::new(kit_privacy::NoopSoleOwnerGuard);\n");
        }
        out.push_str("            Ok(kit_privacy::PrivacyService::new(\n");
        out.push_str("                (*privacy_registry).clone(),\n");
        out.push_str("                (*audit_registry).clone(),\n");
        out.push_str("                storage,\n");
        out.push_str("                sole_owner_guard,\n");
        out.push_str("                (*config).clone(),\n");
        out.push_str("            ))\n");
        out.push_str("        });\n");
        out.push_str("    }\n");
        out.push_str("}\n");
    }

    if has_notifications {
        out.push_str("\n#[derive(Debug, Clone, Copy, Default)]\n");
        out.push_str("pub struct AppNotificationsProvider;\n\n");
        out.push_str("impl ServiceProvider for AppNotificationsProvider {\n");
        out.push_str("    fn register(&self, app: &mut laravel::container::Registrar) {\n");
        out.push_str("        app.instance(kit_notifications::ChannelAuthorizerService::new(\n");
        out.push_str("            std::sync::Arc::new(kit_notifications::PostgresMembershipAuthorizer),\n");
        out.push_str("        ));\n");
        out.push_str("    }\n");
        out.push_str("}\n");
    }

    if has_oauth {
        out.push_str("\n#[derive(Debug, Clone, Default)]\n");
        out.push_str("pub struct AppOAuthProvider {\n");
        out.push_str("    keyring: std::sync::Arc<\n");
        out.push_str("        std::sync::Mutex<Option<std::sync::Arc<kit_oauth::OAuthTokenKeyring>>>,\n");
        out.push_str("    >,\n");
        out.push_str("    errors: std::sync::Arc<std::sync::Mutex<Vec<String>>>,\n");
        out.push_str("}\n\n");
        out.push_str("impl AppOAuthProvider {\n");
        out.push_str("    fn record_error(&self, error: String) {\n");
        out.push_str("        match self.errors.lock() {\n");
        out.push_str("            Ok(mut errors) => errors.push(error),\n");
        out.push_str("            Err(poison) => poison.into_inner().push(error),\n");
        out.push_str("        }\n");
        out.push_str("    }\n");
        out.push_str("}\n\n");
        out.push_str("impl ServiceProvider for AppOAuthProvider {\n");
        out.push_str("    fn config(&self, config: &mut laravel::config::Config, env: &laravel::config::Env) {\n");
        out.push_str("        let mut oauth = config.section::<kit_oauth::OAuthConfig>().clone();\n");
        out.push_str("        oauth.allowed_redirect_origins = env_string(env, \"OAUTH_ALLOWED_REDIRECT_ORIGINS\")\n");
        out.push_str("            .map(|raw| {\n");
        out.push_str("                raw.split(',')\n");
        out.push_str("                    .map(|origin| origin.trim().to_owned())\n");
        out.push_str("                    .filter(|origin| !origin.is_empty())\n");
        out.push_str("                    .collect::<Vec<String>>()\n");
        out.push_str("            })\n");
        out.push_str("            .unwrap_or_default();\n");
        out.push_str("        config.set(oauth);\n");
        out.push_str("        let keyring = match kit_oauth::build_keyring_from_env(env) {\n");
        out.push_str("            Ok(keyring) => keyring.map(std::sync::Arc::new),\n");
        out.push_str("            Err(error) => {\n");
        out.push_str("                self.record_error(format!(\n");
        out.push_str("                    \"invalid OAuth encryption key configuration: {error}\"\n");
        out.push_str("                ));\n");
        out.push_str("                None\n");
        out.push_str("            }\n");
        out.push_str("        };\n");
        out.push_str("        if keyring.is_none()\n");
        out.push_str("            && env_string(env, \"APP_ENV\")\n");
        out.push_str("                .is_some_and(|value| value.eq_ignore_ascii_case(\"production\"))\n");
        out.push_str("        {\n");
        out.push_str("            self.record_error(\n");
        out.push_str("                \"OAUTH_ENCRYPTION_KEY is required when APP_ENV=production\".to_owned(),\n");
        out.push_str("            );\n");
        out.push_str("        }\n");
        out.push_str("        match self.keyring.lock() {\n");
        out.push_str("            Ok(mut slot) => *slot = keyring,\n");
        out.push_str("            Err(poison) => *poison.into_inner() = keyring,\n");
        out.push_str("        }\n");
        out.push_str("    }\n\n");
        out.push_str("    fn register(&self, app: &mut laravel::container::Registrar) {\n");
        out.push_str("        let keyring = std::sync::Arc::clone(&self.keyring);\n");
        out.push_str("        app.singleton(move |app: laravel::container::Container| {\n");
        out.push_str("            let keyring = std::sync::Arc::clone(&keyring);\n");
        out.push_str("            async move {\n");
        out.push_str("                let keyring = match keyring.lock() {\n");
        out.push_str("                    Ok(guard) => guard.clone(),\n");
        out.push_str("                    Err(poison) => poison.into_inner().clone(),\n");
        out.push_str("                }\n");
        out.push_str("                .ok_or_else(|| {\n");
        out.push_str("                    laravel::Error::msg(\n");
        out.push_str("                        \"OAuth encryption keyring is not configured (set OAUTH_ENCRYPTION_KEY)\",\n");
        out.push_str("                    )\n");
        out.push_str("                })?;\n");
        out.push_str("                let registry = app.resolve::<kit_oauth::OAuthProviderRegistry>().await?;\n");
        out.push_str("                let config = app.resolve::<kit_oauth::OAuthConfig>().await?;\n");
        out.push_str("                let audit = app.resolve::<kit_core::extensions::AuditRegistry>().await?;\n");
        out.push_str("                Ok(kit_oauth::OAuthConnectionService::new(\n");
        out.push_str("                    (*registry).clone(),\n");
        out.push_str("                    keyring,\n");
        out.push_str("                    (*config).clone(),\n");
        out.push_str("                )\n");
        out.push_str("                .with_audit(audit))\n");
        out.push_str("            }\n");
        out.push_str("        });\n");
        out.push_str("    }\n\n");
        out.push_str("    async fn boot(&self, _app: &laravel::container::Container) -> laravel::Result<()> {\n");
        out.push_str("        let errors = match self.errors.lock() {\n");
        out.push_str("            Ok(guard) => guard.clone(),\n");
        out.push_str("            Err(poison) => poison.into_inner().clone(),\n");
        out.push_str("        };\n");
        out.push_str("        if errors.is_empty() {\n");
        out.push_str("            Ok(())\n");
        out.push_str("        } else {\n");
        out.push_str("            Err(laravel::Error::msg(errors.join(\"; \")))\n");
        out.push_str("        }\n");
        out.push_str("    }\n");
        out.push_str("}\n");
    }

    if has_api {
        out.push_str("\n#[derive(Debug, Clone, Copy, Default)]\n");
        out.push_str("pub struct AppApiProvider;\n\n");
        out.push_str("impl ServiceProvider for AppApiProvider {\n");
        out.push_str("    fn register(&self, app: &mut laravel::container::Registrar) {\n");
        out.push_str("        app.singleton(|app: laravel::container::Container| async move {\n");
        out.push_str("            let config = app.resolve::<kit_api::ApiConfig>().await?;\n");
        out.push_str("            let mut service = kit_api::ApiKeyService::new(\n");
        out.push_str("                (*config).clone(),\n");
        out.push_str("                std::sync::Arc::new(kit_api::PostgresAccountPrincipalResolver::new(\"web\")),\n");
        out.push_str("                std::sync::Arc::new(kit_api::PostgresRateLimiter::new(\n");
        out.push_str("                    config.rate_limit.clone(),\n");
        out.push_str("                )),\n");
        out.push_str("            );\n");
        out.push_str("            if let Ok(audit) = app.resolve::<kit_core::extensions::AuditRegistry>().await {\n");
        out.push_str("                service = service.with_audit_registry((*audit).clone());\n");
        out.push_str("            }\n");
        out.push_str("            Ok(service)\n");
        out.push_str("        });\n");
        out.push_str("    }\n");
        out.push_str("}\n");
    }

    if has_mcp {
        out.push_str("\n#[derive(Debug, Clone, Default)]\n");
        out.push_str("pub struct AppMcpProvider {\n");
        out.push_str("    errors: std::sync::Arc<std::sync::Mutex<Vec<String>>>,\n");
        out.push_str("}\n\n");
        out.push_str("impl AppMcpProvider {\n");
        out.push_str("    fn record_error(&self, error: String) {\n");
        out.push_str("        match self.errors.lock() {\n");
        out.push_str("            Ok(mut errors) => errors.push(error),\n");
        out.push_str("            Err(poison) => poison.into_inner().push(error),\n");
        out.push_str("        }\n");
        out.push_str("    }\n");
        out.push_str("}\n\n");
        out.push_str("impl ServiceProvider for AppMcpProvider {\n");
        out.push_str("    fn config(&self, config: &mut laravel::config::Config, env: &laravel::config::Env) {\n");
        out.push_str("        let mut mcp = config.section::<kit_mcp::McpConfig>().clone();\n");
        out.push_str("        if let Some(raw) = env_string(env, \"MCP_ALLOWED_ORIGINS\") {\n");
        out.push_str("            mcp.allowed_origins = raw\n");
        out.push_str("                .split(',')\n");
        out.push_str("                .map(|origin| origin.trim().to_owned())\n");
        out.push_str("                .filter(|origin| !origin.is_empty())\n");
        out.push_str("                .collect();\n");
        out.push_str("        }\n");
        out.push_str("        if let Some(raw) = env_string(env, \"MCP_MAX_BODY_BYTES\") {\n");
        out.push_str("            match raw.trim().parse::<usize>() {\n");
        out.push_str("                Ok(max_body_bytes) => mcp.max_body_bytes = max_body_bytes,\n");
        out.push_str("                Err(error) => self.record_error(format!(\n");
        out.push_str("                    \"invalid MCP_MAX_BODY_BYTES `{raw}`: {error}\"\n");
        out.push_str("                )),\n");
        out.push_str("            }\n");
        out.push_str("        }\n");
        out.push_str("        if let Err(error) = mcp.validate() {\n");
        out.push_str("            self.record_error(format!(\"invalid MCP configuration: {error}\"));\n");
        out.push_str("        }\n");
        out.push_str("        config.set(mcp);\n");
        out.push_str("    }\n\n");
        out.push_str("    fn register(&self, app: &mut laravel::container::Registrar) {\n");
        out.push_str("        app.singleton(|app: laravel::container::Container| async move {\n");
        out.push_str("            let config = app.resolve::<kit_mcp::McpConfig>().await?;\n");
        out.push_str("            let registry = app.resolve::<kit_mcp::McpRegistry>().await?;\n");
        out.push_str("            let audit = app.resolve::<kit_core::extensions::AuditRegistry>().await?;\n");
        out.push_str("            let server = kit_mcp::McpServer::new((*config).clone(), (*registry).clone())\n");
        out.push_str("                .with_audit_registry((*audit).clone());\n");
        if has_billing {
            out.push_str("            let server = server.with_entitlements(std::sync::Arc::new(\n");
            out.push_str("                kit_billing::PostgresEntitlementChecker::new(),\n");
            out.push_str("            ));\n");
        }
        out.push_str("            Ok(server)\n");
        out.push_str("        });\n");
        out.push_str("    }\n\n");
        out.push_str("    async fn boot(&self, _app: &laravel::container::Container) -> laravel::Result<()> {\n");
        out.push_str("        let errors = match self.errors.lock() {\n");
        out.push_str("            Ok(guard) => guard.clone(),\n");
        out.push_str("            Err(poison) => poison.into_inner().clone(),\n");
        out.push_str("        };\n");
        out.push_str("        if errors.is_empty() {\n");
        out.push_str("            Ok(())\n");
        out.push_str("        } else {\n");
        out.push_str("            Err(laravel::Error::msg(errors.join(\"; \")))\n");
        out.push_str("        }\n");
        out.push_str("    }\n");
        out.push_str("}\n");
    }

    if smtp {
        out.push_str("\n#[derive(Debug, Clone, Default)]\n");
        out.push_str("pub struct AppSmtpConfigProvider {\n");
        out.push_str("    errors: std::sync::Arc<std::sync::Mutex<Vec<String>>>,\n");
        out.push_str("}\n\n");
        out.push_str("impl AppSmtpConfigProvider {\n");
        out.push_str("    fn record_error(&self, error: String) {\n");
        out.push_str("        match self.errors.lock() {\n");
        out.push_str("            Ok(mut errors) => errors.push(error),\n");
        out.push_str("            Err(poison) => poison.into_inner().push(error),\n");
        out.push_str("        }\n");
        out.push_str("    }\n");
        out.push_str("}\n\n");
        out.push_str("impl ServiceProvider for AppSmtpConfigProvider {\n");
        out.push_str("    fn config(&self, _config: &mut laravel::config::Config, env: &laravel::config::Env) {\n");
        out.push_str("        if let Some(raw) = env_string(env, \"SMTP_TLS\") {\n");
        out.push_str("            let normalized = raw.to_ascii_lowercase();\n");
        out.push_str("            if !matches!(normalized.as_str(), \"starttls\" | \"implicit_tls\" | \"none\") {\n");
        out.push_str("                self.record_error(format!(\n");
        out.push_str("                    \"invalid SMTP_TLS `{raw}` (expected starttls, implicit_tls, or none)\"\n");
        out.push_str("                ));\n");
        out.push_str("            }\n");
        out.push_str("        }\n");
        out.push_str("    }\n\n");
        out.push_str("    async fn boot(&self, _app: &laravel::container::Container) -> laravel::Result<()> {\n");
        out.push_str("        let errors = match self.errors.lock() {\n");
        out.push_str("            Ok(guard) => guard.clone(),\n");
        out.push_str("            Err(poison) => poison.into_inner().clone(),\n");
        out.push_str("        };\n");
        out.push_str("        if errors.is_empty() {\n");
        out.push_str("            Ok(())\n");
        out.push_str("        } else {\n");
        out.push_str("            Err(laravel::Error::msg(errors.join(\"; \")))\n");
        out.push_str("        }\n");
        out.push_str("    }\n");
        out.push_str("}\n");
    }

    out.push_str("\npub fn configure_app(\n");
    if has_config_work {
        out.push_str("    config: &mut laravel::config::Config,\n");
        out.push_str("    env: &laravel::config::Env,\n");
    } else {
        out.push_str("    _config: &mut laravel::config::Config,\n");
        out.push_str("    _env: &laravel::config::Env,\n");
    }
    out.push_str(") {\n");
    if smtp {
        out.push_str("    let smtp_tls = match env_string(env, \"SMTP_TLS\")\n");
        out.push_str("        .map(|value| value.to_ascii_lowercase())\n");
        out.push_str("        .as_deref()\n");
        out.push_str("    {\n");
        out.push_str("        None | Some(\"starttls\") => kit_mail_smtp::SmtpTlsMode::StartTls,\n");
        out.push_str("        Some(\"none\") => kit_mail_smtp::SmtpTlsMode::None,\n");
        out.push_str("        Some(\"implicit_tls\") => kit_mail_smtp::SmtpTlsMode::ImplicitTls,\n");
        out.push_str("        Some(other) => {\n");
        out.push_str("            tracing::error!(\"invalid SMTP_TLS `{other}` (expected starttls, implicit_tls, or none)\");\n");
        out.push_str("            kit_mail_smtp::SmtpTlsMode::StartTls\n");
        out.push_str("        }\n");
        out.push_str("    };\n");
        out.push_str("    let smtp_host = env_string(env, \"SMTP_HOST\").unwrap_or_else(|| \"127.0.0.1\".to_owned());\n");
        out.push_str("    let smtp_port = env.get::<u16>(\"SMTP_PORT\").unwrap_or(587);\n");
        out.push_str("    let from_address = env_string(env, \"MAIL_FROM_ADDRESS\")\n");
        out.push_str("        .unwrap_or_else(|| \"auth@example.test\".to_owned());\n");
        out.push_str("    let from_name = env_string(env, \"MAIL_FROM_NAME\")\n");
        out.push_str("        .or_else(|| env_string(env, \"APP_NAME\"))\n");
        out.push_str("        .unwrap_or_else(|| \"Laravel Rust Kit\".to_owned());\n");
        out.push_str("    let mut smtp = kit_mail_smtp::SmtpConfig::new(smtp_host, smtp_port)\n");
        out.push_str("        .tls(smtp_tls)\n");
        out.push_str("        .from(from_address, from_name);\n");
        out.push_str("    if let Some(username) = env_string(env, \"SMTP_USERNAME\") {\n");
        out.push_str("        let password = env.get::<String>(\"SMTP_PASSWORD\").unwrap_or_default();\n");
        out.push_str("        smtp = smtp.credentials(username, password);\n");
        out.push_str("    }\n");
        out.push_str("    if let Some(ehlo_name) = env_string(env, \"SMTP_EHLO_NAME\") {\n");
        out.push_str("        smtp = smtp.ehlo_name(ehlo_name);\n");
        out.push_str("    }\n");
        out.push_str("    config\n");
        out.push_str("        .mail\n");
        out.push_str("        .add_mailer(\"smtp\", kit_mail_smtp::mailer_config(smtp.clone()));\n");
        out.push_str("    smtp.apply_default_from(&mut config.mail);\n");
    }
    if postmark {
        out.push_str("    match env_string(env, \"POSTMARK_TOKEN\") {\n");
        out.push_str("        Some(server_token) => {\n");
        out.push_str("            let mut postmark =\n");
        out.push_str("                kit_core::mail_postmark::PostmarkConfig::new(server_token);\n");
        out.push_str("            if let Some(message_stream) = env_string(env, \"POSTMARK_MESSAGE_STREAM\") {\n");
        out.push_str("                postmark = postmark.with_message_stream(message_stream);\n");
        out.push_str("            }\n");
        out.push_str("            if let Some(base_url) = env_string(env, \"POSTMARK_BASE_URL\") {\n");
        out.push_str("                postmark = postmark.with_base_url(base_url);\n");
        out.push_str("            }\n");
        out.push_str("            match postmark.validate() {\n");
        out.push_str("                Ok(()) => {\n");
        out.push_str("                    config.mail.add_mailer(\n");
        out.push_str("                        kit_core::mail_postmark::POSTMARK_DRIVER_NAME,\n");
        out.push_str("                        kit_core::mail_postmark::postmark_mailer_config(postmark),\n");
        out.push_str("                    );\n");
        out.push_str("                }\n");
        out.push_str("                Err(error) => tracing::error!(\"invalid Postmark mail configuration: {error}\"),\n");
        out.push_str("            }\n");
        out.push_str("        }\n");
        out.push_str("        None => tracing::error!(\"POSTMARK_TOKEN is not set, so the `postmark` mailer is not configured\"),\n");
        out.push_str("    }\n");
    }
    out.push_str("}\n");

    if has_auth && has_tenancy {
        out.push_str("\n#[laravel::http::middleware]\n");
        out.push_str("pub async fn bridge_auth_middleware(\n");
        out.push_str("    mut request: laravel::http::Request,\n");
        out.push_str("    next: laravel::http::Next,\n");
        out.push_str(") -> laravel::Result<laravel::http::Response> {\n");
        out.push_str("    if let Some(user) = request.user::<kit_auth::AuthUser>().await? {\n");
        out.push_str("        let authenticated = kit_tenancy::AuthenticatedUser::new(\n");
        out.push_str("            user.id,\n");
        out.push_str("            user.name.clone(),\n");
        out.push_str("            user.email.clone(),\n");
        out.push_str("        )\n");
        out.push_str("        .with_email_verified_at(user.email_verified_at)\n");
        out.push_str("        .with_locale(kit_core::LocaleContext::new(\n");
        out.push_str("            user.locale.clone(),\n");
        out.push_str("            crate::config::kit::DEFAULT_LOCALE,\n");
        out.push_str("            user.timezone.clone(),\n");
        out.push_str("        ));\n");
        out.push_str("        let authenticated = if user.is_platform_admin {\n");
        out.push_str("            authenticated.with_platform_admin()\n");
        out.push_str("        } else {\n");
        out.push_str("            authenticated\n");
        out.push_str("        };\n");
        out.push_str("        let _ = kit_tenancy::http::attach_tenant_context(&mut request, authenticated).await?;\n");
        if has_admin || has_flags {
            out.push_str("        if user.is_platform_admin {\n");
            out.push_str("            if let Some(mut actor) = request\n");
            out.push_str("                .extension::<kit_core::ActorContext>()\n");
            out.push_str("                .cloned()\n");
            out.push_str("            {\n");
            if has_admin {
                out.push_str("                actor.permissions.extend(\n");
                out.push_str("                    kit_admin::ALL_ADMIN_PERMISSIONS\n");
                out.push_str("                        .iter()\n");
                out.push_str("                        .map(|permission| (*permission).to_owned()),\n");
                out.push_str("                );\n");
            }
            if has_flags {
                out.push_str("                actor.permissions.extend([\n");
                out.push_str("                    kit_flags::PERMISSION_READ.to_owned(),\n");
                out.push_str("                    kit_flags::PERMISSION_MANAGE.to_owned(),\n");
                out.push_str("                ]);\n");
            }
            out.push_str("                let _ = request.extensions_mut().insert(actor);\n");
            out.push_str("            }\n");
            out.push_str("        }\n");
        }
        out.push_str("    }\n");
        out.push_str("    Ok(next.run(request).await)\n");
        out.push_str("}\n");
    } else if has_auth {
        out.push_str("\n#[laravel::http::middleware]\n");
        out.push_str("pub async fn bridge_auth_middleware(\n");
        out.push_str("    mut request: laravel::http::Request,\n");
        out.push_str("    next: laravel::http::Next,\n");
        out.push_str(") -> laravel::Result<laravel::http::Response> {\n");
        out.push_str("    if let Some(user) = request.user::<kit_auth::AuthUser>().await? {\n");
        if has_admin || has_flags {
            out.push_str("        let mut actor = user.to_actor_context();\n");
            out.push_str("        if user.is_platform_admin {\n");
            if has_admin {
                out.push_str("            actor.permissions.extend(\n");
                out.push_str("                kit_admin::ALL_ADMIN_PERMISSIONS\n");
                out.push_str("                    .iter()\n");
                out.push_str("                    .map(|permission| (*permission).to_owned()),\n");
                out.push_str("            );\n");
            }
            if has_flags {
                out.push_str("            actor.permissions.extend([\n");
                out.push_str("                kit_flags::PERMISSION_READ.to_owned(),\n");
                out.push_str("                kit_flags::PERMISSION_MANAGE.to_owned(),\n");
                out.push_str("            ]);\n");
            }
            out.push_str("        }\n");
            out.push_str("        let _ = request.extensions_mut().insert(actor);\n");
        } else {
            out.push_str("        let _ = request.extensions_mut().insert(user.to_actor_context());\n");
        }
        out.push_str("    }\n");
        out.push_str("    Ok(next.run(request).await)\n");
        out.push_str("}\n");
    } else {
        out.push_str("\n#[laravel::http::middleware]\n");
        out.push_str("pub async fn bridge_auth_middleware(\n");
        out.push_str("    request: laravel::http::Request,\n");
        out.push_str("    next: laravel::http::Next,\n");
        out.push_str(") -> laravel::Result<laravel::http::Response> {\n");
        out.push_str("    Ok(next.run(request).await)\n");
        out.push_str("}\n");
    }

    if has_tenancy {
        out.push_str("\npub async fn list_actor_accounts(\n");
        out.push_str("    actor: &kit_core::ActorContext,\n");
        out.push_str(") -> Vec<kit_core::ActiveAccountDto> {\n");
        out.push_str("    let Some(user_id) = actor.user_id else {\n");
        out.push_str("        return Vec::new();\n");
        out.push_str("    };\n");
        out.push_str("    match laravel::resolve::<kit_tenancy::TenancyService>().await {\n");
        out.push_str("        Ok(service) => service\n");
        out.push_str("            .list_user_accounts(user_id)\n");
        out.push_str("            .await\n");
        out.push_str("            .unwrap_or_default(),\n");
        out.push_str("        Err(_) => Vec::new(),\n");
        out.push_str("    }\n");
        out.push_str("}\n");
    } else {
        out.push_str("\npub async fn list_actor_accounts(\n");
        out.push_str("    _actor: &kit_core::ActorContext,\n");
        out.push_str(") -> Vec<kit_core::ActiveAccountDto> {\n");
        out.push_str("    Vec::new()\n");
        out.push_str("}\n");
    }

    out.push_str("\npub fn admin_navigation(\n");
    if has_admin {
        out.push_str("    actor: &kit_core::ActorContext,\n");
    } else {
        out.push_str("    _actor: &kit_core::ActorContext,\n");
    }
    out.push_str(") -> Vec<kit_core::NavItemDto> {\n");
    if has_admin {
        out.push_str("    kit_admin::admin_navigation_for(actor, kit_admin::DEFAULT_ROUTE_PREFIX)\n");
    } else {
        out.push_str("    Vec::new()\n");
    }
    out.push_str("}\n");

    out.push_str("\npub fn registration_enabled() -> bool {\n");
    if has_auth {
        out.push_str("    laravel::config()\n");
        out.push_str("        .get::<kit_auth::AuthConfig>()\n");
        out.push_str("        .is_none_or(|config| config.registration_enabled)\n");
    } else {
        out.push_str("    true\n");
    }
    out.push_str("}\n");

    let web_has_routes = has_tenancy
        || has_billing
        || has_storage
        || has_privacy
        || has_notifications
        || has_oauth
        || has_api
        || has_flags
        || has_admin;
    let web_route_param = if web_has_routes { "route" } else { "_route" };
    out.push_str("\npub fn register_web_routes(\n");
    out.push_str(&format!(
        "    {web_route_param}: &mut laravel::routing::Router,\n"
    ));
    out.push_str(") {\n");
    if has_tenancy {
        out.push_str("    kit_tenancy::http::register_web_routes(route);\n");
    }
    if has_billing {
        out.push_str("    kit_billing::http::register_web_routes(route);\n");
        out.push_str("    kit_billing::register_public_billing_routes(route);\n");
    }
    if has_storage {
        out.push_str("    kit_storage::http::register_web_routes(route);\n");
    }
    if has_privacy {
        out.push_str("    kit_privacy::register_web_routes(route);\n");
    }
    if has_notifications {
        out.push_str("    kit_notifications::register_web_routes(route);\n");
        out.push_str("    let mut channels = laravel::broadcast::Channels::default();\n");
        out.push_str("    kit_notifications::register_broadcast_channels(&mut channels);\n");
        out.push_str("    route.post(\"/broadcasting/auth\", channels);\n");
    }
    if has_oauth {
        out.push_str("    kit_oauth::register_web_routes(route);\n");
    }
    if has_api {
        out.push_str("    kit_api::register_web_routes(route);\n");
    }
    if has_flags {
        out.push_str("    kit_flags::register_api_routes(route);\n");
    }
    if has_admin {
        out.push_str("    kit_admin::register_admin_routes(route);\n");
    }
    out.push_str("}\n");

    let public_has_routes = has_billing || has_storage || has_api || has_mcp;
    let public_route_param = if public_has_routes { "route" } else { "_route" };
    out.push_str("\npub fn register_public_routes(\n");
    out.push_str(&format!(
        "    {public_route_param}: &mut laravel::routing::Router,\n"
    ));
    out.push_str(") {\n");
    if has_billing {
        out.push_str("    kit_billing::http::register_webhook_routes(route);\n");
    }
    if has_storage {
        out.push_str("    kit_storage::http::register_signed_routes(route);\n");
    }
    if has_api {
        out.push_str("    kit_api::register_api_routes(route);\n");
    }
    if has_mcp {
        out.push_str("    let api_service = kit_api::ApiKeyService::new(\n");
        out.push_str("        kit_api::ApiConfig::default(),\n");
        out.push_str("        std::sync::Arc::new(kit_api::PostgresAccountPrincipalResolver::new(\"web\")),\n");
        out.push_str("        std::sync::Arc::new(kit_api::PostgresRateLimiter::new(\n");
        out.push_str("            kit_api::RateLimitConfig::default(),\n");
        out.push_str("        )),\n");
        out.push_str("    );\n");
        out.push_str("    kit_mcp::http::register_mcp_routes_default(\n");
        out.push_str("        route,\n");
        out.push_str("        kit_api::AuthenticateApiKey::new(api_service).with_realm(\"mcp\"),\n");
        out.push_str("    );\n");
    }
    out.push_str("}\n");

    let notif_actor_param = if has_notifications { "actor" } else { "_actor" };
    out.push_str("\npub async fn unread_notifications_count(\n");
    out.push_str(&format!(
        "    {notif_actor_param}: &kit_core::ActorContext,\n"
    ));
    out.push_str(") -> i64 {\n");
    if has_notifications {
        out.push_str("    let (Some(account_id), Some(user_id)) = (actor.active_account_id, actor.user_id) else {\n");
        out.push_str("        return 0;\n");
        out.push_str("    };\n");
        out.push_str("    match laravel::resolve::<kit_notifications::NotificationsService>().await {\n");
        out.push_str("        Ok(service) => service\n");
        out.push_str("            .unread_count(account_id, user_id)\n");
        out.push_str("            .await\n");
        out.push_str("            .map(i64::from)\n");
        out.push_str("            .unwrap_or(0),\n");
        out.push_str("        Err(_) => 0,\n");
        out.push_str("    }\n");
    } else {
        out.push_str("    0\n");
    }
    out.push_str("}\n");

    let flags_actor_param = if has_flags { "actor" } else { "_actor" };
    out.push_str("\npub async fn evaluated_flags_and_experiments(\n");
    out.push_str(&format!(
        "    {flags_actor_param}: &kit_core::ActorContext,\n"
    ));
    out.push_str(") -> (\n");
    out.push_str("    std::collections::BTreeMap<String, bool>,\n");
    out.push_str("    std::collections::BTreeMap<String, String>,\n");
    out.push_str(") {\n");
    if has_flags {
        out.push_str("    let mut active_flags = std::collections::BTreeMap::new();\n");
        out.push_str("    let mut active_experiments = std::collections::BTreeMap::new();\n");
        out.push_str("    if !actor.is_authenticated() {\n");
        out.push_str("        return (active_flags, active_experiments);\n");
        out.push_str("    }\n");
        out.push_str("    let Ok(service) = laravel::resolve::<kit_flags::FlagsService>().await else {\n");
        out.push_str("        return (active_flags, active_experiments);\n");
        out.push_str("    };\n");
        out.push_str("    if let Ok(flags) = service.list_flags().await {\n");
        out.push_str("        for flag in flags {\n");
        out.push_str("            if let Ok(enabled) = service\n");
        out.push_str("                .evaluate_for_context(&flag.flag_key, actor.user_id, actor.active_account_id)\n");
        out.push_str("                .await\n");
        out.push_str("            {\n");
        out.push_str("                active_flags.insert(flag.flag_key, enabled);\n");
        out.push_str("            }\n");
        out.push_str("        }\n");
        out.push_str("    }\n");
        out.push_str("    let subject = actor\n");
        out.push_str("        .user_id\n");
        out.push_str("        .map(kit_core::controls::ExperimentSubject::User)\n");
        out.push_str("        .or_else(|| {\n");
        out.push_str("            actor\n");
        out.push_str("                .active_account_id\n");
        out.push_str("                .map(kit_core::controls::ExperimentSubject::Account)\n");
        out.push_str("        });\n");
        out.push_str("    if let Some(subject) = subject\n");
        out.push_str("        && let Ok(experiments) = service.list_experiments().await\n");
        out.push_str("    {\n");
        out.push_str("        for experiment in experiments {\n");
        out.push_str("            if experiment.status != kit_flags::ExperimentStatus::Running {\n");
        out.push_str("                continue;\n");
        out.push_str("            }\n");
        out.push_str("            if let Ok(Some(assignment)) = kit_core::controls::ExperimentAssigner::assign(\n");
        out.push_str("                &*service,\n");
        out.push_str("                &experiment.experiment_key,\n");
        out.push_str("                &subject,\n");
        out.push_str("            )\n");
        out.push_str("            .await\n");
        out.push_str("            {\n");
        out.push_str("                let _ = kit_core::controls::ExperimentAssigner::record_exposure(\n");
        out.push_str("                    &*service,\n");
        out.push_str("                    &assignment,\n");
        out.push_str("                )\n");
        out.push_str("                .await;\n");
        out.push_str("                active_experiments.insert(experiment.experiment_key, assignment.variant);\n");
        out.push_str("            }\n");
        out.push_str("        }\n");
        out.push_str("    }\n");
        out.push_str("    (active_flags, active_experiments)\n");
    } else {
        out.push_str("    (\n");
        out.push_str("        std::collections::BTreeMap::new(),\n");
        out.push_str("        std::collections::BTreeMap::new(),\n");
        out.push_str("    )\n");
    }
    out.push_str("}\n");

    out.push_str("\npub async fn dashboard_metrics_json(\n");
    out.push_str("    actor: &kit_core::ActorContext,\n");
    out.push_str("    range: &str,\n");
    out.push_str(") -> serde_json::Value {\n");
    out.push_str("    crate::modules::metrics::dashboard_metrics_json(\n");
    out.push_str("        actor,\n");
    out.push_str("        range,\n");
    out.push_str("        crate::modules::metrics::InstalledMetricsCapabilities {\n");
    out.push_str(&format!("            tenancy: {has_tenancy},\n"));
    out.push_str(&format!("            billing: {has_billing},\n"));
    out.push_str(&format!("            storage: {has_storage},\n"));
    out.push_str(&format!("            notifications: {has_notifications},\n"));
    out.push_str(&format!("            api: {has_api},\n"));
    out.push_str(&format!("            flags: {has_flags},\n"));
    out.push_str("        },\n");
    out.push_str("        unread_notifications_count(actor).await,\n");
    out.push_str("    )\n");
    out.push_str("    .await\n");
    out.push_str("}\n");

    out.push_str("\npub async fn analytics_props_json(\n");
    out.push_str("    actor: &kit_core::ActorContext,\n");
    out.push_str("    range: &str,\n");
    out.push_str("    provider: &str,\n");
    out.push_str("    granularity: &str,\n");
    out.push_str(") -> serde_json::Value {\n");
    out.push_str("    crate::modules::metrics::analytics_props_json(\n");
    out.push_str("        actor,\n");
    out.push_str("        range,\n");
    out.push_str("        provider,\n");
    out.push_str("        granularity,\n");
    out.push_str("        crate::modules::metrics::InstalledMetricsCapabilities {\n");
    out.push_str(&format!("            tenancy: {has_tenancy},\n"));
    out.push_str(&format!("            billing: {has_billing},\n"));
    out.push_str(&format!("            storage: {has_storage},\n"));
    out.push_str(&format!("            notifications: {has_notifications},\n"));
    out.push_str(&format!("            api: {has_api},\n"));
    out.push_str(&format!("            flags: {has_flags},\n"));
    out.push_str("        },\n");
    out.push_str("    )\n");
    out.push_str("    .await\n");
    out.push_str("}\n");

    let exp_actor_param = if has_flags { "actor" } else { "_actor" };
    let exp_key_param = if has_flags {
        "experiment_key"
    } else {
        "_experiment_key"
    };
    let out_key_param = if has_flags {
        "outcome_key"
    } else {
        "_outcome_key"
    };
    out.push_str("\npub async fn record_demo_experiment_outcome(\n");
    out.push_str(&format!(
        "    {exp_actor_param}: &kit_core::ActorContext,\n"
    ));
    out.push_str(&format!("    {exp_key_param}: &str,\n"));
    out.push_str(&format!("    {out_key_param}: &str,\n"));
    out.push_str(") -> bool {\n");
    if has_flags {
        out.push_str("    if !actor.is_authenticated() {\n");
        out.push_str("        return false;\n");
        out.push_str("    }\n");
        out.push_str("    let Some(subject) = actor\n");
        out.push_str("        .user_id\n");
        out.push_str("        .map(kit_core::controls::ExperimentSubject::User)\n");
        out.push_str("        .or_else(|| {\n");
        out.push_str("            actor\n");
        out.push_str("                .active_account_id\n");
        out.push_str("                .map(kit_core::controls::ExperimentSubject::Account)\n");
        out.push_str("        })\n");
        out.push_str("    else {\n");
        out.push_str("        return false;\n");
        out.push_str("    };\n");
        out.push_str("    let Ok(service) = laravel::resolve::<kit_flags::FlagsService>().await else {\n");
        out.push_str("        return false;\n");
        out.push_str("    };\n");
        out.push_str("    let Ok(Some(assignment)) = kit_core::controls::ExperimentAssigner::assign(\n");
        out.push_str("        &*service,\n");
        out.push_str("        experiment_key,\n");
        out.push_str("        &subject,\n");
        out.push_str("    )\n");
        out.push_str("    .await\n");
        out.push_str("    else {\n");
        out.push_str("        return false;\n");
        out.push_str("    };\n");
        out.push_str("    let _ = kit_core::controls::ExperimentAssigner::record_exposure(\n");
        out.push_str("        &*service,\n");
        out.push_str("        &assignment,\n");
        out.push_str("    )\n");
        out.push_str("    .await;\n");
        out.push_str("    let outcome = kit_core::controls::ExperimentOutcome {\n");
        out.push_str("        experiment_key: experiment_key.to_owned(),\n");
        out.push_str("        variant: assignment.variant,\n");
        out.push_str("        subject,\n");
        out.push_str("        outcome_key: outcome_key.to_owned(),\n");
        out.push_str("        value: None,\n");
        out.push_str("    };\n");
        out.push_str("    service\n");
        out.push_str("        .record_outcome_idempotent(&outcome, None)\n");
        out.push_str("        .await\n");
        out.push_str("        .unwrap_or(false)\n");
    } else {
        out.push_str("    false\n");
    }
    out.push_str("}\n");

    let has_module_exports = has_auth
        || has_tenancy
        || has_billing
        || has_storage
        || has_privacy
        || has_notifications
        || has_oauth
        || has_api
        || has_flags
        || has_admin;
    let mut_decl = if has_module_exports { "mut " } else { "" };
    out.push_str("\npub fn export_module_types(\n");
    out.push_str("    out_dir: &std::path::Path,\n");
    out.push_str(") -> Result<Vec<String>, kit_core::ExportError> {\n");
    out.push_str(&format!(
        "    let {mut_decl}files = kit_core::export_core_types(out_dir)?;\n"
    ));
    if has_auth {
        out.push_str("    files.extend(kit_auth::export_auth_types(out_dir)?);\n");
    }
    if has_tenancy {
        out.push_str("    files.extend(kit_tenancy::export_tenancy_types(out_dir)?);\n");
    }
    if has_billing {
        out.push_str("    files.extend(kit_billing::export_billing_types(out_dir)?);\n");
    }
    if has_storage {
        out.push_str("    files.extend(kit_storage::export_storage_types(out_dir)?);\n");
    }
    if has_privacy {
        out.push_str("    files.extend(kit_privacy::export_privacy_types(out_dir)?);\n");
    }
    if has_notifications {
        out.push_str("    files.extend(kit_notifications::export_notifications_types(out_dir)?);\n");
    }
    if has_oauth {
        out.push_str("    files.extend(kit_oauth::export_oauth_types(out_dir)?);\n");
    }
    if has_api {
        out.push_str("    files.extend(kit_api::export_api_types(out_dir)?);\n");
    }
    if has_flags {
        out.push_str("    files.extend(kit_flags::export_flags_types(out_dir)?);\n");
    }
    if has_admin {
        out.push_str("    files.extend(kit_admin::export_admin_types(out_dir)?);\n");
    }
    if has_module_exports {
        out.push_str("    files.sort();\n");
        out.push_str("    files.dedup();\n");
    }
    out.push_str("    Ok(files)\n");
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
    frontend: &str,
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
        "postmark" => "AuthMailDriver::Postmark",
        _ => "AuthMailDriver::Log",
    };
    let billing_entries = if billing_providers.is_empty() {
        String::new()
    } else {
        billing_providers
            .iter()
            .map(|p| match p.as_str() {
                "abacate_pay" => "BillingProviderId::AbacatePay",
                "polar" => "BillingProviderId::Polar",
                "stripe" => "BillingProviderId::Stripe",
                "woovi" => "BillingProviderId::Woovi",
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
         /// The frontend shell compiled into this application (`vue`, `react`, or `svelte`).\n\
         pub const FRONTEND: &str = {frontend:?};\n\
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
    pub landing: bool,
    pub landing_mode: Option<String>,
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
    pub landing: bool,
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
    pub landing: bool,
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
    resolve_crate_dep_from_cargo(doc, spec.crate_rel_path)
}

fn resolve_crate_dep_from_cargo(doc: &DocumentMut, crate_rel_path: &str) -> Result<DepSpec, KitError> {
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
                        return Ok(DepSpec::Path(format!("{prefix}/{crate_rel_path}")));
                    }
                    if trimmed == "crates/kit-core" {
                        return Ok(DepSpec::Path(crate_rel_path.to_owned()));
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
    Ok(DepSpec::Path(format!("../{crate_rel_path}")))
}

/// Crate name and workspace-relative path for each supported billing provider.
fn billing_provider_crate(provider: &str) -> Option<(&'static str, &'static str)> {
    match provider {
        "abacate_pay" => Some(("kit-billing-abacatepay", "crates/kit-billing-abacatepay")),
        "polar" => Some(("kit-billing-polar", "crates/kit-billing-polar")),
        "stripe" => Some(("kit-billing-stripe", "crates/kit-billing-stripe")),
        "woovi" => Some(("kit-billing-woovi", "crates/kit-billing-woovi")),
        _ => None,
    }
}

/// TypeScript DTO files owned by a module and its generated barrel name.
///
/// `admin` returns only [`kit_admin::ADMIN_OWNED_TYPE_FILES`] so its backfill
/// stays disjoint from the `kit-flags` DTOs already scaffolded by `flags`.
/// [`generated_type_files_for`] additionally includes
/// [`kit_admin::ADMIN_TYPE_FILES`] so an admin build always has the nine flags
/// DTOs its props reference.
fn module_type_files(module_id: &str) -> Option<(&'static [&'static str], &'static str)> {
    match module_id {
        "admin" => Some((&kit_admin::ADMIN_OWNED_TYPE_FILES[..], "admin.ts")),
        "api" => Some((&kit_api::API_TYPE_FILES[..], "api.ts")),
        "auth" => Some((&kit_auth::AUTH_TYPE_FILES[..], "auth.ts")),
        "billing" => Some((&kit_billing::BILLING_TYPE_FILES[..], "billing.ts")),
        "flags" => Some((&kit_flags::FLAGS_TYPE_FILES[..], "flags.ts")),
        "notifications" => Some((
            &kit_notifications::NOTIFICATIONS_TYPE_FILES[..],
            "notifications.ts",
        )),
        "oauth" => Some((&kit_oauth::OAUTH_TYPE_FILES[..], "oauth.ts")),
        "privacy" => Some((&kit_privacy::PRIVACY_TYPE_FILES[..], "privacy.ts")),
        "storage" => Some((&kit_storage::STORAGE_TYPE_FILES[..], "storage.ts")),
        "tenancy" => Some((&kit_tenancy::TENANCY_TYPE_FILES[..], "tenancy.ts")),
        _ => None,
    }
}

fn is_module_page(rel: &str, module_id: &str, frontend: &str) -> bool {
    let Ok(ext) = frontend_page_extension(frontend) else {
        return false;
    };
    match module_id {
        "admin" => rel.starts_with("resources/js/pages/Admin/") && rel.ends_with(ext),
        "api" => rel == format!("resources/js/pages/Settings/ApiKeys{ext}"),
        "auth" => {
            (rel.starts_with("resources/js/pages/Auth/") && rel.ends_with(ext))
                || rel == format!("resources/js/pages/Settings/Security{ext}")
        }
        "billing" => {
            (rel.starts_with("resources/js/pages/Billing/")
                || rel == format!("resources/js/pages/Public/Checkout{ext}"))
                && rel.ends_with(ext)
        }
        "notifications" => {
            rel.starts_with("resources/js/pages/Notifications/") && rel.ends_with(ext)
        }
        "oauth" => rel == format!("resources/js/pages/Settings/Connections{ext}"),
        "privacy" => rel == format!("resources/js/pages/Settings/Privacy{ext}"),
        "storage" => rel.starts_with("resources/js/pages/Storage/") && rel.ends_with(ext),
        "tenancy" => rel.starts_with("resources/js/pages/Organizations/") && rel.ends_with(ext),
        _ => false,
    }
}

/// Generated TypeScript filenames required for a set of installed modules.
fn generated_type_files_for(installed_modules: &[String]) -> BTreeSet<String> {
    let mut files: BTreeSet<String> = kit_core::CORE_TYPE_FILES
        .iter()
        .map(|file| (*file).to_owned())
        .collect();
    files.insert("index.ts".to_owned());
    for module_id in installed_modules {
        if let Some((type_files, barrel)) = module_type_files(module_id) {
            files.insert(barrel.to_owned());
            files.extend(type_files.iter().map(|file| (*file).to_owned()));
        }
        if module_id == "admin" {
            files.extend(
                kit_admin::ADMIN_TYPE_FILES
                    .iter()
                    .map(|file| (*file).to_owned()),
            );
        }
    }
    files
}

/// Files scaffolded when adding a module: its policy template plus any embedded
/// frontend pages, top-level type barrel, and generated TypeScript DTOs that
/// belong to the module. Matching against the selected frontend's embedded
/// overlay keeps this correct for every frontend and after later waves add more
/// assets.
fn module_scaffold_files(
    module_id: &str,
    frontend: &str,
    account_mode: &str,
) -> Result<Vec<String>, KitError> {
    let spec = find_module(module_id).ok_or_else(|| KitError::UnknownModule {
        module: module_id.to_owned(),
        available: available_module_ids(),
    })?;
    let mut files: Vec<String> = spec.scaffolds.iter().map(|rel| (*rel).to_owned()).collect();
    let type_spec = module_type_files(module_id);
    let barrel_path = type_spec.map(|(_, barrel)| format!("resources/js/types/{barrel}"));
    for (rel, _) in frontend_overlay_files(frontend)? {
        let rel_str = *rel;
        let include_generated = type_spec.is_some_and(|(type_files, barrel)| {
            rel_str
                .strip_prefix("resources/js/types/generated/")
                .is_some_and(|file| {
                    (file == barrel || type_files.contains(&file))
                        && !kit_core::CORE_TYPE_FILES.contains(&file)
                })
        });
        let include_barrel = barrel_path.as_deref() == Some(rel_str);
        let skip_personal_only_org_pages = module_id == "tenancy"
            && account_mode == "personal_only"
            && rel_str.starts_with("resources/js/pages/Organizations/");
        let include_page = !skip_personal_only_org_pages
            && is_module_page(rel_str, module_id, frontend);
        if include_generated || include_barrel || include_page {
            files.push(rel_str.to_owned());
        }
    }
    files.sort();
    files.dedup();
    Ok(files)
}

/// Scaffold a new application from the embedded shell templates for the
/// selected frontend.
///
/// # Errors
///
/// Returns [`KitError::InvalidOption`] for an unsupported frontend,
/// [`KitError::MissingTemplate`] when templates were not embedded at build
/// time, or any validation / filesystem error from [`new_with_templates`].
pub fn new_app(target_dir: &Path, opts: &NewOptions) -> Result<NewPlan, KitError> {
    let frontend = parse_frontend(&opts.frontend)?;
    let templates = embedded_templates_for_frontend(frontend)?;
    new_with_templates(target_dir, opts, &templates)
}

/// Point `.env.example`'s `MAIL_MAILER` at `postmark` and document its keys.
///
/// The Postmark block goes right after the sender line (`MAIL_FROM_NAME`) or
/// else after the SMTP block (`SMTP_EHLO_NAME`), so the file keeps its
/// mail-settings grouping.
fn render_postmark_env_example(text: &str) -> String {
    let has_postmark_token = text.lines().any(|line| {
        line.trim_end_matches('\r')
            .starts_with("POSTMARK_TOKEN=")
    });
    let mut out = String::with_capacity(text.len() + 256);
    let mut driver_replaced = false;
    let mut block_written = has_postmark_token;
    for line in text.split_inclusive('\n') {
        let trimmed = line.trim_end_matches(['\n', '\r']);
        if !driver_replaced && trimmed == "MAIL_MAILER=log" {
            out.push_str("MAIL_MAILER=postmark\n");
            driver_replaced = true;
            continue;
        }
        out.push_str(line);
        let anchors = trimmed.starts_with("MAIL_FROM_NAME=") || trimmed == "SMTP_EHLO_NAME=";
        if !block_written && anchors {
            out.push_str("\n# Postmark (kit-core). `POSTMARK_TOKEN` is required; one token per stream.\n");
            out.push_str("POSTMARK_TOKEN=\n");
            out.push_str("POSTMARK_MESSAGE_STREAM=outbound\n");
            out.push_str("# POSTMARK_BASE_URL=https://api.postmarkapp.com\n");
            block_written = true;
        }
    }
    if !block_written {
        if !out.is_empty() && !out.ends_with('\n') {
            out.push('\n');
        }
        out.push_str("\n# Postmark (kit-core). `POSTMARK_TOKEN` is required; one token per stream.\n");
        out.push_str("POSTMARK_TOKEN=\n");
        out.push_str("POSTMARK_MESSAGE_STREAM=outbound\n");
        out.push_str("# POSTMARK_BASE_URL=https://api.postmarkapp.com\n");
    }
    out
}

/// Scaffold a new application from an explicit slice of `(rel_path, bytes)`
/// template entries.
///
/// Exposed so unit and integration tests can exercise full scaffolding,
/// filtering, and marker substitution even when `templates/vue-shell` is not
/// yet present in the worktree.
///
/// Callers must pass a `template_files` slice that matches `opts.frontend`, as
/// [`new_app`] does with [`embedded_templates_for_frontend`], which performs
/// the base/overlay template merging. A mismatched slice is not rejected here
/// because tests pass synthetic minimal slices. Inside `new_with_templates`,
/// `opts.frontend` controls module-page extension filtering,
/// `Dockerfile`/`package*.json` patching, and manifest stamping, while
/// generated TypeScript DTO filtering depends on the selected
/// `installed_modules`.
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
    let validated_landing_mode = match opts.landing_mode {
        Some(ref raw) => {
            if !opts.landing {
                return Err(KitError::InvalidOption {
                    message: "--landing-mode requires --landing to be enabled".to_owned(),
                });
            }
            Some(validate_landing_mode(raw)?)
        }
        None => None,
    };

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

    let shell_name = frontend_shell_name(frontend)?;
    if template_files.is_empty() {
        return Err(KitError::MissingTemplate {
            module: shell_name.to_owned(),
            path: format!(
                "templates/{frontend}-shell (no template files were embedded at build time)"
            ),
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
    let has_auth = modules_set.contains("auth");
    let has_tenancy = modules_set.contains("tenancy");
    let has_billing = modules_set.contains("billing");
    let has_storage = modules_set.contains("storage");
    let has_privacy = modules_set.contains("privacy");
    let has_notifications = modules_set.contains("notifications");
    let has_oauth = modules_set.contains("oauth");
    let has_api = modules_set.contains("api");
    let has_flags = modules_set.contains("flags");
    let has_admin = modules_set.contains("admin");
    let keep_type_files = generated_type_files_for(&installed_modules);

    let omitted_asset = |rel: &str| -> bool {
        let page_modules: [(&str, bool); 9] = [
            ("auth", has_auth),
            ("tenancy", has_tenancy && account_mode != "personal_only"),
            ("billing", has_billing),
            ("storage", has_storage),
            ("privacy", has_privacy),
            ("notifications", has_notifications),
            ("oauth", has_oauth),
            ("api", has_api),
            ("admin", has_admin),
        ];
        if page_modules
            .iter()
            .any(|(module_id, enabled)| !enabled && is_module_page(rel, module_id, frontend))
        {
            return true;
        }
        match rel {
            "resources/js/types/auth.ts" => !has_auth,
            "resources/js/types/tenancy.ts" => !has_tenancy,
            "resources/js/types/billing.ts" => !has_billing,
            "resources/js/types/storage.ts" => !has_storage,
            "resources/js/types/privacy.ts" => !has_privacy,
            "resources/js/types/notifications.ts" => !has_notifications,
            "resources/js/types/oauth.ts" => !has_oauth,
            "resources/js/types/api.ts" => !has_api,
            "resources/js/types/flags.ts" => !has_flags,
            "resources/js/types/admin.ts" => !has_admin,
            _ => false,
        }
    };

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
    if has_billing {
        for provider in &billing_providers {
            let (crate_name, crate_rel_path) =
                billing_provider_crate(provider).expect("validated billing provider");
            let dep = crate_dep_spec(kit_path, crate_rel_path);
            extra_deps_lines.push(format!("{crate_name} = {}", dep.to_inline_toml()));
        }
    }
    extra_deps_lines.sort();
    let extra_deps = extra_deps_lines.join("\n");

    let mut staged: BTreeMap<String, Vec<u8>> = BTreeMap::new();

    for (raw_rel, raw_bytes) in template_files {
        let rel = raw_rel.replace('\\', "/");
        let rel = rel.strip_prefix("./").unwrap_or(&rel);
        validate_relative_path(rel, &format!("templates/{frontend}-shell"))?;

        if omitted_asset(rel) {
            continue;
        }
        if let Some(type_file) = rel.strip_prefix("resources/js/types/generated/")
            && !keep_type_files.contains(type_file)
        {
            continue;
        }

        if rel == "Cargo.toml.tmpl" {
            let text = std::str::from_utf8(raw_bytes).map_err(|err| KitError::InvalidOption {
                message: format!("template `{rel}` is not valid UTF-8: {err}"),
            })?;
            let rendered = render_cargo_template(text, &app_slug, &kit_core_dep, &extra_deps, "");
            staged.insert(CARGO_TOML.to_owned(), rendered.into_bytes());
        } else if rel == "Dockerfile" {
            let text = std::str::from_utf8(raw_bytes).map_err(|err| KitError::InvalidOption {
                message: format!("template `{rel}` is not valid UTF-8: {err}"),
            })?;
            let mut rendered = text.replace("kit-app", &app_slug);
            if frontend == "svelte" {
                rendered = rendered.replace(
                    "COPY tsconfig.json vite.config.ts components.json ./",
                    "COPY tsconfig.json vite.config.ts components.json svelte.config.js ./",
                );
            }
            staged.insert(rel.to_owned(), rendered.into_bytes());
        } else if rel == "package.json" || rel == "package-lock.json" {
            let text = std::str::from_utf8(raw_bytes).map_err(|err| KitError::InvalidOption {
                message: format!("template `{rel}` is not valid UTF-8: {err}"),
            })?;
            let rendered = text.replace(
                &format!("\"name\": \"{shell_name}\""),
                &format!("\"name\": \"{app_slug}\""),
            );
            staged.insert(rel.to_owned(), rendered.into_bytes());
        } else if rel == ".env.example" && mail_driver == "postmark" {
            let text = std::str::from_utf8(raw_bytes).map_err(|err| KitError::InvalidOption {
                message: format!("template `{rel}` is not valid UTF-8: {err}"),
            })?;
            staged.insert(
                rel.to_owned(),
                render_postmark_env_example(text).into_bytes(),
            );
        } else {
            staged.insert(rel.to_owned(), raw_bytes.to_vec());
        }
    }

    let kit_config = render_kit_config(
        &app_name,
        frontend,
        account_mode,
        mail_driver,
        &billing_providers,
    );
    staged.insert(KIT_CONFIG_RS.to_owned(), kit_config.into_bytes());

    let modules_registered =
        render_modules_registered(&installed_modules, &billing_providers, mail_driver)?;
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
        let mut mod_scaffolds: Vec<String> =
            spec.scaffolds.iter().map(|s| (*s).to_owned()).collect();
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
    for (rel, bytes) in &staged {
        if rel.starts_with("resources/js/types/generated/") && rel.ends_with(".ts") {
            managed_files.insert(rel.clone(), sha256_hex(bytes));
        }
    }

    if opts.landing {
        stage_landing_integration_with_mode(&mut staged, validated_landing_mode)?;
    }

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
        landing: opts.landing,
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
        landing: opts.landing,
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
    add_with_billing_providers(app_dir, module_id, dry_run, None)
}

/// Add a module, optionally selecting billing providers when adding `billing`.
///
/// # Errors
///
/// Returns lock contention, manifest, integrity, dependency, option, scaffold
/// conflict, Cargo conflict, or I/O errors without leaving partial mutations.
pub fn add_with_billing_providers(
    app_dir: &Path,
    module_id: &str,
    dry_run: bool,
    billing_providers: Option<&[String]>,
) -> Result<AddPlan, KitError> {
    let _lock = if !dry_run && app_dir.join(".kit").is_dir() {
        Some(acquire_exclusive_lock(app_dir)?)
    } else {
        None
    };
    let mut prepared = prepare_add(app_dir, module_id, billing_providers)?;
    if !dry_run {
        apply_changes(app_dir, &prepared.creates, &prepared.updates)?;
    }
    prepared.plan.dry_run = dry_run;
    prepared.plan.applied = !dry_run;
    Ok(prepared.plan)
}

fn prepare_add(
    app_dir: &Path,
    module_id: &str,
    billing_providers: Option<&[String]>,
) -> Result<PreparedAdd, KitError> {
    // 1. Manifest exists, parses, schemaVersion == 1, paths/fields valid.
    let (manifest_raw, manifest) = load_manifest(app_dir)?;

    // 2. Known module.
    let spec = find_module(module_id).ok_or_else(|| KitError::UnknownModule {
        module: module_id.to_owned(),
        available: available_module_ids(),
    })?;

    // 2.5. Billing provider selection (only valid for the billing module).
    let selected_billing_providers = if module_id == "billing" {
        let raw = match billing_providers {
            Some(values) => values.join(","),
            None => "stripe,abacate_pay".to_owned(),
        };
        parse_billing_providers(&raw)?
    } else {
        if billing_providers.is_some() {
            return Err(KitError::InvalidOption {
                message: "--billing-providers is only valid when adding the `billing` module"
                    .to_owned(),
            });
        }
        Vec::new()
    };
    let provider_crates: Vec<(&'static str, &'static str)> = if module_id == "billing" {
        selected_billing_providers
            .iter()
            .map(|provider| {
                billing_provider_crate(provider).expect("validated billing provider")
            })
            .collect()
    } else {
        Vec::new()
    };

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
    let module_scaffolds =
        module_scaffold_files(module_id, &manifest.frontend, &manifest.account_mode)?;
    let mut conflicts: Vec<String> = module_scaffolds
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
    for (provider_crate, _) in &provider_crates {
        if cargo_has_dependency(&cargo_doc, provider_crate) {
            return Err(KitError::CargoDependencyConflict {
                crate_name: (*provider_crate).to_owned(),
            });
        }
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
    if module_id == "billing" {
        new_manifest.billing_providers = selected_billing_providers;
    }
    for files in new_manifest.scaffold_files.values_mut() {
        files.sort();
    }

    let new_modules_registered = render_modules_registered(
        &new_manifest.installed_modules,
        &new_manifest.billing_providers,
        &new_manifest.mail_driver,
    )?;
    let new_policies_registered = render_policies_registered(&new_manifest.installed_modules)?;
    new_manifest.managed_files.insert(
        MODULES_REGISTERED_RS.to_owned(),
        sha256_hex(new_modules_registered.as_bytes()),
    );
    new_manifest.managed_files.insert(
        POLICIES_REGISTERED_RS.to_owned(),
        sha256_hex(new_policies_registered.as_bytes()),
    );

    let scaffolds = module_scaffolds;
    new_manifest
        .scaffold_files
        .insert(module_id.to_owned(), scaffolds.clone());

    let dep_spec = resolve_module_dep_from_cargo(&cargo_doc, spec)?;
    let mut new_cargo = add_cargo_dependency(&cargo_raw, spec.crate_name, &dep_spec)?;
    for (provider_crate, crate_rel_path) in &provider_crates {
        let provider_dep = resolve_crate_dep_from_cargo(&cargo_doc, crate_rel_path)?;
        new_cargo = add_cargo_dependency(&new_cargo, provider_crate, &provider_dep)?;
    }

    let mut creates = Vec::new();
    for rel in &scaffolds {
        let bytes = if let Some(template) = scaffold_template(module_id, rel) {
            template.as_bytes().to_vec()
        } else if let Some(bytes) = embedded_frontend_bytes(&new_manifest.frontend, rel) {
            bytes.to_vec()
        } else {
            return Err(KitError::MissingTemplate {
                module: module_id.to_owned(),
                path: rel.clone(),
            });
        };
        creates.push(FileCreate {
            rel: rel.clone(),
            bytes,
        });
    }
    creates.sort_by(|a, b| a.rel.cmp(&b.rel));

    for create in &creates {
        if create
            .rel
            .starts_with("resources/js/types/generated/")
            && create.rel.ends_with(".ts")
        {
            new_manifest
                .managed_files
                .insert(create.rel.clone(), sha256_hex(&create.bytes));
        }
    }
    let new_manifest_json = new_manifest.render_json()?;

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
        landing: manifest.landing,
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
    let export_error = |err: kit_core::ExportError| KitError::ExportError {
        message: err.to_string(),
    };
    let mut files = kit_core::export_core_types(out_dir).map_err(export_error)?;
    files.extend(kit_auth::export_auth_types(out_dir).map_err(export_error)?);
    files.extend(kit_tenancy::export_tenancy_types(out_dir).map_err(export_error)?);
    files.extend(kit_billing::export_billing_types(out_dir).map_err(export_error)?);
    files.extend(kit_storage::export_storage_types(out_dir).map_err(export_error)?);
    files.extend(kit_privacy::export_privacy_types(out_dir).map_err(export_error)?);
    files.extend(kit_notifications::export_notifications_types(out_dir).map_err(export_error)?);
    files.extend(kit_oauth::export_oauth_types(out_dir).map_err(export_error)?);
    files.extend(kit_api::export_api_types(out_dir).map_err(export_error)?);
    files.extend(kit_flags::export_flags_types(out_dir).map_err(export_error)?);
    files.extend(kit_admin::export_admin_types(out_dir).map_err(export_error)?);
    files.sort();
    files.dedup();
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
///
/// New files (including upgrade backups) are created first so a backup is
/// always on disk before any conflicting managed file is overwritten; then
/// non-manifest updates are written; `MANIFEST_JSON` is updated last.
fn apply_changes(
    app_dir: &Path,
    creates: &[FileCreate],
    updates: &[FileUpdate],
) -> Result<(), KitError> {
    let mut created_files: Vec<PathBuf> = Vec::new();
    let mut created_dirs: Vec<PathBuf> = Vec::new();
    let mut applied_updates: Vec<(PathBuf, Vec<u8>)> = Vec::new();

    let outcome: Result<(), KitError> = (|| {
        for create in creates {
            let target = app_dir.join(&create.rel);
            reject_symlink_path(app_dir, &target).map_err(|err| KitError::Io {
                path: create.rel.clone(),
                message: err.to_string(),
            })?;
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

        // Non-manifest updates after creates, manifest last.
        for update in updates.iter().filter(|u| u.rel != MANIFEST_JSON) {
            let target = app_dir.join(&update.rel);
            reject_symlink_path(app_dir, &target).map_err(|err| KitError::Io {
                path: update.rel.clone(),
                message: err.to_string(),
            })?;
            write_atomic(&target, &update.new).map_err(|err| KitError::Io {
                path: update.rel.clone(),
                message: err.to_string(),
            })?;
            applied_updates.push((target, update.old.clone()));
        }

        for update in updates.iter().filter(|u| u.rel == MANIFEST_JSON) {
            let target = app_dir.join(&update.rel);
            reject_symlink_path(app_dir, &target).map_err(|err| KitError::Io {
                path: update.rel.clone(),
                message: err.to_string(),
            })?;
            write_atomic(&target, &update.new).map_err(|err| KitError::Io {
                path: update.rel.clone(),
                message: err.to_string(),
            })?;
            applied_updates.push((target, update.old.clone()));
        }

        Ok(())
    })();

    if let Err(err) = outcome {
        let mut restore_failed = false;
        for (path, old_bytes) in applied_updates.iter().rev() {
            if write_atomic(path, old_bytes).is_err() {
                restore_failed = true;
            }
        }
        if !restore_failed {
            for path in created_files.iter().rev() {
                let _ = fs::remove_file(path);
            }
            for dir in created_dirs.iter().rev() {
                let _ = fs::remove_dir(dir);
            }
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

fn reject_symlink_path(app_dir: &Path, target: &Path) -> std::io::Result<()> {
    let relative = target.strip_prefix(app_dir).map_err(|_| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            format!(
                "target `{}` is not under app directory `{}`",
                target.display(),
                app_dir.display()
            ),
        )
    })?;
    let mut current = app_dir.to_path_buf();
    for component in relative.components() {
        current.push(component);
        match fs::symlink_metadata(&current) {
            Ok(meta) if meta.file_type().is_symlink() => {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::InvalidInput,
                    format!("refusing to traverse symlink `{}`", current.display()),
                ));
            }
            Ok(_) => {}
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
            Err(err) => return Err(err),
        }
    }
    Ok(())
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
        match fs::symlink_metadata(&current) {
            Ok(meta) if meta.file_type().is_symlink() => {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::InvalidInput,
                    format!("refusing to traverse symlink `{}`", current.display()),
                ));
            }
            Ok(meta) if !meta.is_dir() => {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::AlreadyExists,
                    format!("path `{}` exists and is not a directory", current.display()),
                ));
            }
            Ok(_) => {}
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                fs::create_dir(&current)?;
                created_dirs.push(current.clone());
            }
            Err(err) => return Err(err),
        }
    }
    Ok(())
}

struct TempExportDir {
    path: PathBuf,
}

impl TempExportDir {
    fn new() -> Result<Self, KitError> {
        let base = std::env::temp_dir();
        loop {
            let seq = TMP_COUNTER.fetch_add(1, Ordering::Relaxed);
            let path = base.join(format!("kit-cli-types-{}-{seq}", std::process::id()));
            match fs::create_dir(&path) {
                Ok(()) => return Ok(Self { path }),
                Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(err) => {
                    return Err(KitError::Io {
                        path: path.display().to_string(),
                        message: err.to_string(),
                    });
                }
            }
        }
    }
}

impl Drop for TempExportDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn render_generated_types(
    installed_modules: &[String],
) -> Result<BTreeMap<String, Vec<u8>>, KitError> {
    let dir = TempExportDir::new()?;
    kit_core::export_core_types(&dir.path).map_err(|err| KitError::ExportError {
        message: err.to_string(),
    })?;
    let sorted_modules: BTreeSet<&str> =
        installed_modules.iter().map(String::as_str).collect();
    for module_id in sorted_modules {
        match module_id {
            "auth" => {
                kit_auth::export_auth_types(&dir.path).map_err(|err| KitError::ExportError {
                    message: err.to_string(),
                })?;
            }
            "tenancy" => {
                kit_tenancy::export_tenancy_types(&dir.path).map_err(|err| {
                    KitError::ExportError {
                        message: err.to_string(),
                    }
                })?;
            }
            "billing" => {
                kit_billing::export_billing_types(&dir.path).map_err(|err| {
                    KitError::ExportError {
                        message: err.to_string(),
                    }
                })?;
            }
            "storage" => {
                kit_storage::export_storage_types(&dir.path).map_err(|err| {
                    KitError::ExportError {
                        message: err.to_string(),
                    }
                })?;
            }
            "privacy" => {
                kit_privacy::export_privacy_types(&dir.path).map_err(|err| {
                    KitError::ExportError {
                        message: err.to_string(),
                    }
                })?;
            }
            "notifications" => {
                kit_notifications::export_notifications_types(&dir.path).map_err(|err| {
                    KitError::ExportError {
                        message: err.to_string(),
                    }
                })?;
            }
            "oauth" => {
                kit_oauth::export_oauth_types(&dir.path).map_err(|err| KitError::ExportError {
                    message: err.to_string(),
                })?;
            }
            "api" => {
                kit_api::export_api_types(&dir.path).map_err(|err| KitError::ExportError {
                    message: err.to_string(),
                })?;
            }
            "flags" => {
                kit_flags::export_flags_types(&dir.path).map_err(|err| KitError::ExportError {
                    message: err.to_string(),
                })?;
            }
            "admin" => {
                kit_admin::export_admin_types(&dir.path).map_err(|err| KitError::ExportError {
                    message: err.to_string(),
                })?;
            }
            _ => {}
        }
    }

    let mut entries: Vec<fs::DirEntry> = fs::read_dir(&dir.path)
        .map_err(|err| KitError::Io {
            path: dir.path.display().to_string(),
            message: err.to_string(),
        })?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|err| KitError::Io {
            path: dir.path.display().to_string(),
            message: err.to_string(),
        })?;
    entries.sort_by_key(fs::DirEntry::file_name);

    let mut files = BTreeMap::new();
    for entry in entries {
        let entry_path = entry.path();
        let file_type = entry.file_type().map_err(|err| KitError::Io {
            path: entry_path.display().to_string(),
            message: err.to_string(),
        })?;
        let file_name = entry.file_name();
        let Some(name) = file_name.to_str() else {
            return Err(KitError::ExportError {
                message: "exported a non-UTF-8 generated TypeScript filename".to_owned(),
            });
        };
        if !file_type.is_file() || !name.ends_with(".ts") {
            return Err(KitError::ExportError {
                message: format!("unexpected non-`.ts` export entry `{name}`"),
            });
        }
        let bytes = fs::read(&entry_path).map_err(|err| KitError::Io {
            path: entry_path.display().to_string(),
            message: err.to_string(),
        })?;
        files.insert(
            format!("resources/js/types/generated/{name}"),
            bytes,
        );
    }
    Ok(files)
}

fn validate_billing_providers(
    providers: &[String],
    modules_set: &BTreeSet<String>,
) -> Result<Vec<String>, KitError> {
    let mut seen = BTreeSet::new();
    for provider in providers {
        if !matches!(
            provider.as_str(),
            "stripe" | "abacate_pay" | "polar" | "woovi"
        ) {
            return Err(KitError::InvalidManifest {
                message: format!(
                    "invalid billing provider `{provider}` in manifest.billingProviders"
                ),
            });
        }
        if !seen.insert(provider.clone()) {
            return Err(KitError::InvalidManifest {
                message: format!(
                    "duplicate billing provider `{provider}` in manifest.billingProviders"
                ),
            });
        }
    }
    if !seen.is_empty() && !modules_set.contains("billing") {
        return Err(KitError::InvalidManifest {
            message: "manifest.billingProviders is non-empty but the `billing` module is not installed"
                .to_owned(),
        });
    }
    Ok(seen.into_iter().collect())
}

fn validate_manifest_modules_and_billing(
    manifest: &Manifest,
    check_dep_closure: bool,
) -> Result<(Vec<String>, Vec<String>), KitError> {
    let mut modules_set = BTreeSet::new();
    for module_id in &manifest.installed_modules {
        if find_module(module_id).is_none() {
            return Err(KitError::UnknownModule {
                module: module_id.clone(),
                available: available_module_ids(),
            });
        }
        modules_set.insert(module_id.clone());
    }
    if check_dep_closure {
        validate_selected_dependencies(&modules_set)?;
    }
    let billing_providers = validate_billing_providers(&manifest.billing_providers, &modules_set)?;
    Ok((modules_set.into_iter().collect(), billing_providers))
}

fn expected_user_scaffolds(
    installed_modules: &[String],
    frontend: &str,
    account_mode: &str,
) -> Result<Vec<(String, String)>, KitError> {
    let overlay = frontend_overlay_files(frontend)?;
    let mut out = Vec::new();
    for module_id in installed_modules {
        let spec = find_module(module_id).ok_or_else(|| KitError::UnknownModule {
            module: module_id.clone(),
            available: available_module_ids(),
        })?;
        for rel in spec.scaffolds {
            out.push((module_id.clone(), (*rel).to_owned()));
        }
        for (rel, _) in overlay {
            let rel_str = *rel;
            let skip_personal_only_orgs = module_id == "tenancy"
                && account_mode == "personal_only"
                && rel_str.starts_with("resources/js/pages/Organizations/");
            if !skip_personal_only_orgs && is_module_page(rel_str, module_id, frontend) {
                out.push((module_id.clone(), rel_str.to_owned()));
            }
        }
        if let Some((_, barrel)) = module_type_files(module_id) {
            let barrel_rel = format!("resources/js/types/{barrel}");
            if overlay
                .iter()
                .any(|(rel, _)| *rel == barrel_rel.as_str())
            {
                out.push((module_id.clone(), barrel_rel));
            }
        }
    }
    out.sort();
    out.dedup();
    Ok(out)
}

fn utc_timestamp_compact() -> String {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_secs());
    let days = i64::try_from(seconds / 86_400).unwrap_or(i64::MAX);
    let secs_of_day = seconds % 86_400;
    let hour = secs_of_day / 3_600;
    let minute = (secs_of_day % 3_600) / 60;
    let second = secs_of_day % 60;

    // Howard Hinnant's civil_from_days: days since 1970-01-01 -> Y/M/D.
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let year_base = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if month <= 2 { year_base + 1 } else { year_base };
    format!("{year:04}{month:02}{day:02}T{hour:02}{minute:02}{second:02}Z")
}

fn sanitize_version_for_backup(version: &str) -> String {
    let mut sanitized = String::with_capacity(version.len());
    for ch in version.chars() {
        if ch.is_ascii_alphanumeric() || matches!(ch, '.' | '-' | '_') {
            sanitized.push(ch);
        } else {
            sanitized.push('-');
        }
    }
    let trimmed = sanitized.trim_start_matches(['.', '-', '_']);
    if trimmed.is_empty() {
        "unknown".to_owned()
    } else {
        trimmed.to_owned()
    }
}

fn choose_backup_root_in(app_dir: &Path, base: &str) -> Result<String, KitError> {
    let mut suffix = 0u64;
    loop {
        let candidate = if suffix == 0 {
            base.to_owned()
        } else {
            format!("{base}-{suffix}")
        };
        validate_relative_path(&candidate, "backupRoot")?;
        match fs::symlink_metadata(app_dir.join(&candidate)) {
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(candidate),
            Ok(_) => {}
            Err(err) => {
                return Err(KitError::Io {
                    path: candidate,
                    message: err.to_string(),
                });
            }
        }
        suffix += 1;
    }
}

fn choose_backup_root_at(
    app_dir: &Path,
    timestamp: &str,
    prev_version: &str,
) -> Result<String, KitError> {
    let base = format!(
        ".kit/backups/{timestamp}-v{}",
        sanitize_version_for_backup(prev_version)
    );
    choose_backup_root_in(app_dir, &base)
}

fn choose_backup_root(app_dir: &Path, prev_version: &str) -> Result<String, KitError> {
    choose_backup_root_at(app_dir, &utc_timestamp_compact(), prev_version)
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct UpgradeOptions {
    pub dry_run: bool,
    pub overwrite_conflicts: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupEntry {
    pub original: String,
    pub backup: String,
    pub sha256: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScaffoldNotice {
    pub module: String,
    pub path: String,
    pub status: String,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpgradePlan {
    pub ok: bool,
    pub dry_run: bool,
    pub applied: bool,
    pub up_to_date: bool,
    pub overwrite_conflicts: bool,
    pub previous_kit_version: String,
    pub target_kit_version: String,
    pub frontend: String,
    pub installed_modules: Vec<String>,
    pub files_to_create: Vec<String>,
    pub files_to_update: Vec<String>,
    pub files_unchanged: Vec<String>,
    pub conflicts: Vec<ManagedFileConflict>,
    pub backups: Vec<BackupEntry>,
    pub scaffold_notices: Vec<ScaffoldNotice>,
}

/// Upgrade kit-managed files and generated TypeScript DTOs for a generated
/// application without touching user-owned code.
///
/// Non-dry-run upgrades acquire `.kit/.lock` (creating it if absent) whenever
/// `.kit/` exists; `--dry-run` and `doctor` never create `.kit/.lock`.
///
/// # Errors
///
/// Returns [`KitError::LockContended`] when `.kit/.lock` is held,
/// [`KitError::MissingManagedFile`] when the registration files are not
/// tracked, [`KitError::UpgradeConflict`] when managed files conflict and
/// `overwrite_conflicts` is false, or manifest/export/I/O errors.
pub fn upgrade(app_dir: &Path, opts: &UpgradeOptions) -> Result<UpgradePlan, KitError> {
    let _lock = if !opts.dry_run && app_dir.join(".kit").is_dir() {
        Some(acquire_exclusive_lock(app_dir)?)
    } else {
        None
    };

    let (manifest_raw, manifest) = load_manifest(app_dir)?;
    let (installed_modules, billing_providers) =
        validate_manifest_modules_and_billing(&manifest, true)?;
    for required in [MODULES_REGISTERED_RS, POLICIES_REGISTERED_RS] {
        if !manifest.managed_files.contains_key(required) {
            return Err(KitError::MissingManagedFile {
                path: required.to_owned(),
            });
        }
    }

    let modules_registered =
        render_modules_registered(&installed_modules, &billing_providers, &manifest.mail_driver)?;
    let policies_registered = render_policies_registered(&installed_modules)?;
    let mut desired_managed = render_generated_types(&installed_modules)?;
    desired_managed.insert(
        MODULES_REGISTERED_RS.to_owned(),
        modules_registered.into_bytes(),
    );
    desired_managed.insert(
        POLICIES_REGISTERED_RS.to_owned(),
        policies_registered.into_bytes(),
    );

    let mut conflicts: Vec<ManagedFileConflict> = Vec::new();
    let mut conflict_backups: BTreeMap<String, (Vec<u8>, String)> = BTreeMap::new();
    let mut managed_creates: Vec<FileCreate> = Vec::new();
    let mut managed_updates: Vec<FileUpdate> = Vec::new();
    let mut files_to_create: Vec<String> = Vec::new();
    let mut files_to_update: Vec<String> = Vec::new();
    let mut files_unchanged: Vec<String> = Vec::new();

    for (rel, new_bytes) in &desired_managed {
        match fs::read(app_dir.join(rel)) {
            Ok(disk_bytes) => {
                let actual_sha = sha256_hex(&disk_bytes);
                match manifest.managed_files.get(rel) {
                    Some(expected_sha) if actual_sha.eq_ignore_ascii_case(expected_sha) => {
                        if disk_bytes == *new_bytes {
                            files_unchanged.push(rel.clone());
                        } else {
                            files_to_update.push(rel.clone());
                            managed_updates.push(FileUpdate {
                                rel: rel.clone(),
                                old: disk_bytes,
                                new: new_bytes.clone(),
                            });
                        }
                    }
                    Some(expected_sha) => {
                        conflicts.push(ManagedFileConflict {
                            path: rel.clone(),
                            expected: expected_sha.clone(),
                            actual: actual_sha.clone(),
                            reason: "modified".to_owned(),
                        });
                        if disk_bytes == *new_bytes {
                            files_unchanged.push(rel.clone());
                        } else {
                            conflict_backups.insert(rel.clone(), (disk_bytes.clone(), actual_sha));
                            files_to_update.push(rel.clone());
                            managed_updates.push(FileUpdate {
                                rel: rel.clone(),
                                old: disk_bytes,
                                new: new_bytes.clone(),
                            });
                        }
                    }
                    None => {
                        if disk_bytes == *new_bytes {
                            files_unchanged.push(rel.clone());
                        } else {
                            conflicts.push(ManagedFileConflict {
                                path: rel.clone(),
                                expected: "untracked".to_owned(),
                                actual: actual_sha.clone(),
                                reason: "untracked".to_owned(),
                            });
                            conflict_backups.insert(rel.clone(), (disk_bytes.clone(), actual_sha));
                            files_to_update.push(rel.clone());
                            managed_updates.push(FileUpdate {
                                rel: rel.clone(),
                                old: disk_bytes,
                                new: new_bytes.clone(),
                            });
                        }
                    }
                }
            }
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                if let Some(expected_sha) = manifest.managed_files.get(rel) {
                    conflicts.push(ManagedFileConflict {
                        path: rel.clone(),
                        expected: expected_sha.clone(),
                        actual: "missing".to_owned(),
                        reason: "missing".to_owned(),
                    });
                }
                files_to_create.push(rel.clone());
                managed_creates.push(FileCreate {
                    rel: rel.clone(),
                    bytes: new_bytes.clone(),
                });
            }
            Err(err) => {
                return Err(KitError::Io {
                    path: rel.clone(),
                    message: err.to_string(),
                });
            }
        }
    }

    for (rel, expected_sha) in &manifest.managed_files {
        if desired_managed.contains_key(rel) {
            continue;
        }
        match fs::read(app_dir.join(rel)) {
            Ok(disk_bytes) => {
                let actual_sha = sha256_hex(&disk_bytes);
                if actual_sha.eq_ignore_ascii_case(expected_sha) {
                    continue;
                }
                return Err(KitError::InvalidManifest {
                    message: format!(
                        "manifest.managedFiles contains an unresolvable drifted entry `{rel}` \
                         (expected sha256 {expected_sha}, actual {actual_sha}) not generated by \
                         this kit-cli version; reconcile or remove it from `.kit/manifest.json` \
                         manually"
                    ),
                });
            }
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                return Err(KitError::InvalidManifest {
                    message: format!(
                        "manifest.managedFiles contains an unresolvable missing entry `{rel}` \
                         (expected sha256 {expected_sha}) not generated by this kit-cli version; \
                         reconcile or remove it from `.kit/manifest.json` manually"
                    ),
                });
            }
            Err(err) => {
                return Err(KitError::Io {
                    path: rel.clone(),
                    message: err.to_string(),
                });
            }
        }
    }

    conflicts.sort_by(|a, b| a.path.cmp(&b.path));
    if !conflicts.is_empty() && !opts.overwrite_conflicts {
        return Err(KitError::UpgradeConflict { conflicts });
    }

    let mut backup_creates: Vec<FileCreate> = Vec::new();
    let mut backups: Vec<BackupEntry> = Vec::new();
    if !conflict_backups.is_empty() && opts.overwrite_conflicts {
        let backup_root = choose_backup_root(app_dir, &manifest.kit_version)?;
        for (rel, (disk_bytes, actual_sha)) in &conflict_backups {
            let backup_rel = format!("{backup_root}/{rel}");
            validate_relative_path(&backup_rel, "backupFile")?;
            backup_creates.push(FileCreate {
                rel: backup_rel.clone(),
                bytes: disk_bytes.clone(),
            });
            backups.push(BackupEntry {
                original: rel.clone(),
                backup: backup_rel,
                sha256: actual_sha.clone(),
            });
        }
    }
    backups.sort_by(|a, b| a.original.cmp(&b.original));

    backup_creates.sort_by(|a, b| a.rel.cmp(&b.rel));
    managed_creates.sort_by(|a, b| a.rel.cmp(&b.rel));
    let mut creates = backup_creates;
    creates.extend(managed_creates);
    let mut updates = managed_updates;
    updates.sort_by(|a, b| a.rel.cmp(&b.rel));

    let mut scaffold_notices: Vec<ScaffoldNotice> = Vec::new();
    for (module, path) in expected_user_scaffolds(
        &installed_modules,
        &manifest.frontend,
        &manifest.account_mode,
    )? {
        if !app_dir.join(&path).is_file() {
            scaffold_notices.push(ScaffoldNotice {
                message: format!(
                    "optional/user-owned scaffold `{path}` for module `{module}` is missing; upgrade did not recreate it"
                ),
                module,
                path,
                status: "missing".to_owned(),
            });
        }
    }
    scaffold_notices.sort_by(|a, b| {
        (a.module.as_str(), a.path.as_str()).cmp(&(b.module.as_str(), b.path.as_str()))
    });

    let mut new_manifest = manifest.clone();
    new_manifest.kit_version = KIT_VERSION.to_owned();
    new_manifest.installed_modules = installed_modules.clone();
    new_manifest.billing_providers = billing_providers;
    for (rel, new_bytes) in &desired_managed {
        new_manifest
            .managed_files
            .insert(rel.clone(), sha256_hex(new_bytes));
    }
    for files in new_manifest.scaffold_files.values_mut() {
        files.sort();
    }
    let new_manifest_json = new_manifest.render_json()?;
    if new_manifest_json.as_bytes() != manifest_raw.as_bytes() {
        updates.push(FileUpdate {
            rel: MANIFEST_JSON.to_owned(),
            old: manifest_raw.into_bytes(),
            new: new_manifest_json.into_bytes(),
        });
        files_to_update.push(MANIFEST_JSON.to_owned());
    }

    files_to_create.sort();
    files_to_update.sort();
    files_unchanged.sort();

    let up_to_date = creates.is_empty() && updates.is_empty() && conflicts.is_empty();
    let applied = !opts.dry_run && (!creates.is_empty() || !updates.is_empty());
    if applied {
        apply_changes(app_dir, &creates, &updates)?;
    }

    Ok(UpgradePlan {
        ok: true,
        dry_run: opts.dry_run,
        applied,
        up_to_date,
        overwrite_conflicts: opts.overwrite_conflicts,
        previous_kit_version: manifest.kit_version,
        target_kit_version: KIT_VERSION.to_owned(),
        frontend: manifest.frontend,
        installed_modules,
        files_to_create,
        files_to_update,
        files_unchanged,
        conflicts,
        backups,
        scaffold_notices,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum DoctorStatus {
    Ok,
    Warn,
    Error,
    Skipped,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DoctorCheck {
    pub id: String,
    pub status: DoctorStatus,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub details: Option<serde_json::Value>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DoctorReport {
    pub ok: bool,
    pub healthy: bool,
    pub app_dir: String,
    pub kit_version: Option<String>,
    pub cli_kit_version: String,
    pub frontend: Option<String>,
    pub installed_modules: Vec<String>,
    pub error_count: usize,
    pub warning_count: usize,
    pub checks: Vec<DoctorCheck>,
}

fn doctor_skipped(id: &str, reason: &str) -> DoctorCheck {
    DoctorCheck {
        id: id.to_owned(),
        status: DoctorStatus::Skipped,
        message: format!("skipped: {reason}"),
        details: None,
    }
}

/// Run read-only diagnostics on a generated application.
///
/// Never creates `.kit` or `.kit/.lock` and never modifies any file.
#[must_use]
pub fn doctor(app_dir: &Path) -> DoctorReport {
    let mut checks: Vec<DoctorCheck> = Vec::new();
    let mut kit_version: Option<String> = None;
    let mut frontend: Option<String> = None;
    let mut installed_modules: Vec<String> = Vec::new();
    let mut billing_providers: Vec<String> = Vec::new();
    let mut manifest_opt: Option<Manifest> = None;
    let mut modules_known = false;
    let mut billing_valid = false;

    match load_manifest(app_dir) {
        Ok((_raw, manifest)) => {
            kit_version = Some(manifest.kit_version.clone());
            frontend = Some(manifest.frontend.clone());
            let mut sorted_modules = manifest.installed_modules.clone();
            sorted_modules.sort();
            sorted_modules.dedup();
            installed_modules = sorted_modules;

            modules_known = manifest
                .installed_modules
                .iter()
                .all(|module_id| find_module(module_id).is_some());
            if modules_known {
                let modules_set: BTreeSet<String> =
                    manifest.installed_modules.iter().cloned().collect();
                billing_valid =
                    validate_billing_providers(&manifest.billing_providers, &modules_set).is_ok();
            }

            match validate_manifest_modules_and_billing(&manifest, false) {
                Ok((modules, providers)) => {
                    installed_modules = modules;
                    billing_providers = providers;
                    checks.push(DoctorCheck {
                        id: "manifest_valid".to_owned(),
                        status: DoctorStatus::Ok,
                        message: "manifest is valid".to_owned(),
                        details: None,
                    });
                }
                Err(err) => {
                    checks.push(DoctorCheck {
                        id: "manifest_valid".to_owned(),
                        status: DoctorStatus::Error,
                        message: err.to_string(),
                        details: Some(json!({ "code": err.code() })),
                    });
                }
            }
            manifest_opt = Some(manifest);
        }
        Err(err) => {
            checks.push(DoctorCheck {
                id: "manifest_valid".to_owned(),
                status: DoctorStatus::Error,
                message: format!("manifest unavailable: {err}"),
                details: Some(json!({ "code": err.code() })),
            });
        }
    }

    if let Some(manifest) = manifest_opt.as_ref().filter(|_| modules_known) {
        let modules_set: BTreeSet<String> = manifest.installed_modules.iter().cloned().collect();
        match validate_selected_dependencies(&modules_set) {
            Ok(()) => checks.push(DoctorCheck {
                id: "module_dependencies".to_owned(),
                status: DoctorStatus::Ok,
                message: "module dependencies are satisfied".to_owned(),
                details: None,
            }),
            Err(err) => {
                let details = match &err {
                    KitError::MissingDependencies { module, missing } => {
                        json!({ "module": module, "missing": missing })
                    }
                    _ => json!({ "code": err.code(), "message": err.to_string() }),
                };
                checks.push(DoctorCheck {
                    id: "module_dependencies".to_owned(),
                    status: DoctorStatus::Error,
                    message: err.to_string(),
                    details: Some(details),
                });
            }
        }
    } else {
        checks.push(doctor_skipped(
            "module_dependencies",
            "manifest is missing or has unknown modules",
        ));
    }

    if let Some(manifest) = manifest_opt
        .as_ref()
        .filter(|_| modules_known && billing_valid)
    {
        let mut issues: Vec<serde_json::Value> = Vec::new();
        let mut unhealthy_paths: BTreeSet<String> = BTreeSet::new();

        for required in [MODULES_REGISTERED_RS, POLICIES_REGISTERED_RS] {
            if !manifest.managed_files.contains_key(required) {
                issues.push(json!({ "path": required, "issue": "notListed" }));
            }
        }
        for (rel_path, expected_sha) in &manifest.managed_files {
            match fs::read(app_dir.join(rel_path)) {
                Ok(bytes) => {
                    let actual = sha256_hex(&bytes);
                    if !actual.eq_ignore_ascii_case(expected_sha) {
                        issues.push(json!({
                            "path": rel_path,
                            "issue": "modified",
                            "expected": expected_sha,
                            "actual": actual
                        }));
                        unhealthy_paths.insert(rel_path.clone());
                    }
                }
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                    issues.push(json!({
                        "path": rel_path,
                        "issue": "missing",
                        "expected": expected_sha,
                        "actual": "missing"
                    }));
                    unhealthy_paths.insert(rel_path.clone());
                }
                Err(err) => {
                    issues.push(json!({
                        "path": rel_path,
                        "issue": "ioError",
                        "message": err.to_string()
                    }));
                    unhealthy_paths.insert(rel_path.clone());
                }
            }
        }

        let live_registered = [
            (
                MODULES_REGISTERED_RS,
                render_modules_registered(
                    &installed_modules,
                    &billing_providers,
                    &manifest.mail_driver,
                ),
            ),
            (
                POLICIES_REGISTERED_RS,
                render_policies_registered(&installed_modules),
            ),
        ];
        for (rel_path, rendered) in live_registered {
            match rendered {
                Ok(rendered) => {
                    if unhealthy_paths.contains(rel_path) {
                        continue;
                    }
                    let rendered_bytes = rendered.as_bytes();
                    match fs::read(app_dir.join(rel_path)) {
                        Ok(disk_bytes) => {
                            if disk_bytes != rendered_bytes {
                                issues.push(json!({
                                    "path": rel_path,
                                    "issue": "outdated",
                                    "expected": sha256_hex(rendered_bytes),
                                    "actual": sha256_hex(&disk_bytes)
                                }));
                            }
                        }
                        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                            if !manifest.managed_files.contains_key(rel_path) {
                                issues.push(json!({
                                    "path": rel_path,
                                    "issue": "missing",
                                    "actual": "missing"
                                }));
                            }
                        }
                        Err(err) => {
                            issues.push(json!({
                                "path": rel_path,
                                "issue": "ioError",
                                "message": err.to_string()
                            }));
                        }
                    }
                }
                Err(err) => issues.push(json!({
                    "path": rel_path,
                    "issue": "renderError",
                    "message": err.to_string()
                })),
            }
        }

        if issues.is_empty() {
            checks.push(DoctorCheck {
                id: "managed_files_integrity".to_owned(),
                status: DoctorStatus::Ok,
                message: "managed files are intact".to_owned(),
                details: None,
            });
        } else {
            checks.push(DoctorCheck {
                id: "managed_files_integrity".to_owned(),
                status: DoctorStatus::Error,
                message: format!("{} managed-file issue(s) detected", issues.len()),
                details: Some(serde_json::Value::Array(issues)),
            });
        }
    } else {
        checks.push(doctor_skipped(
            "managed_files_integrity",
            "manifest is missing, has unknown modules, or has invalid billing providers",
        ));
    }

    if let Some(manifest) = manifest_opt.as_ref().filter(|_| modules_known) {
        match expected_user_scaffolds(
            &installed_modules,
            &manifest.frontend,
            &manifest.account_mode,
        ) {
            Ok(scaffolds) => {
                let missing: Vec<serde_json::Value> = scaffolds
                    .iter()
                    .filter(|(_, path)| !app_dir.join(path).is_file())
                    .map(|(module, path)| json!({ "module": module, "path": path }))
                    .collect();
                if missing.is_empty() {
                    checks.push(DoctorCheck {
                        id: "scaffolds_present".to_owned(),
                        status: DoctorStatus::Ok,
                        message: "user-owned scaffolds are present".to_owned(),
                        details: None,
                    });
                } else {
                    checks.push(DoctorCheck {
                        id: "scaffolds_present".to_owned(),
                        status: DoctorStatus::Error,
                        message: format!("{} user-owned scaffold(s) missing", missing.len()),
                        details: Some(serde_json::Value::Array(missing)),
                    });
                }
            }
            Err(err) => checks.push(DoctorCheck {
                id: "scaffolds_present".to_owned(),
                status: DoctorStatus::Error,
                message: err.to_string(),
                details: None,
            }),
        }
    } else {
        checks.push(doctor_skipped(
            "scaffolds_present",
            "manifest is missing or has unknown modules",
        ));
    }

    if manifest_opt.as_ref().is_some_and(|_| modules_known) {
        let manifest = manifest_opt.as_ref().expect("checked above");
        match render_generated_types(&installed_modules) {
            Ok(generated) => {
                let mut issues: Vec<serde_json::Value> = Vec::new();
                for (rel, live_bytes) in &generated {
                    let live_sha = sha256_hex(live_bytes);
                    match fs::read(app_dir.join(rel)) {
                        Ok(disk_bytes) => {
                            if disk_bytes != *live_bytes {
                                issues.push(json!({
                                    "path": rel,
                                    "issue": "drifted",
                                    "expected": live_sha,
                                    "actual": sha256_hex(&disk_bytes)
                                }));
                            }
                        }
                        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                            issues.push(json!({ "path": rel, "issue": "missing" }));
                        }
                        Err(err) => {
                            issues.push(json!({
                                "path": rel,
                                "issue": "ioError",
                                "message": err.to_string()
                            }));
                        }
                    }
                    match manifest.managed_files.get(rel) {
                        Some(tracked_sha) => {
                            if !tracked_sha.eq_ignore_ascii_case(&live_sha) {
                                issues.push(json!({
                                    "path": rel,
                                    "issue": "manifestDrifted",
                                    "expected": live_sha,
                                    "actual": tracked_sha
                                }));
                            }
                        }
                        None => {
                            issues.push(json!({ "path": rel, "issue": "untracked" }));
                        }
                    }
                }
                if issues.is_empty() {
                    checks.push(DoctorCheck {
                        id: "generated_types_sync".to_owned(),
                        status: DoctorStatus::Ok,
                        message: "generated TypeScript types are in sync".to_owned(),
                        details: None,
                    });
                } else {
                    checks.push(DoctorCheck {
                        id: "generated_types_sync".to_owned(),
                        status: DoctorStatus::Error,
                        message: format!("{} generated-type issue(s) detected", issues.len()),
                        details: Some(serde_json::Value::Array(issues)),
                    });
                }
            }
            Err(err) => checks.push(DoctorCheck {
                id: "generated_types_sync".to_owned(),
                status: DoctorStatus::Error,
                message: err.to_string(),
                details: None,
            }),
        }
    } else {
        checks.push(doctor_skipped(
            "generated_types_sync",
            "manifest is missing or has unknown modules",
        ));
    }

    let env_example_present = app_dir.join(".env.example").is_file();
    checks.push(DoctorCheck {
        id: "env_example_present".to_owned(),
        status: if env_example_present {
            DoctorStatus::Ok
        } else {
            DoctorStatus::Error
        },
        message: if env_example_present {
            ".env.example is present".to_owned()
        } else {
            ".env.example is missing".to_owned()
        },
        details: None,
    });

    if manifest_opt.as_ref().is_some_and(|manifest| manifest.landing) {
        let build_script_present = app_dir.join("landing/build.mjs").is_file();
        let index_html_present = app_dir.join("public/landing/index.html").is_file();
        let (status, message) = if !build_script_present {
            (
                DoctorStatus::Error,
                "landing/build.mjs is missing".to_owned(),
            )
        } else if !index_html_present {
            (
                DoctorStatus::Warn,
                "landing/build.mjs is present, but public/landing/index.html has not been built yet (run `npm run build`)"
                    .to_owned(),
            )
        } else {
            (
                DoctorStatus::Ok,
                "landing/build.mjs and public/landing/index.html are present".to_owned(),
            )
        };
        checks.push(DoctorCheck {
            id: "landing_page".to_owned(),
            status,
            message,
            details: Some(json!({
                "buildScriptPresent": build_script_present,
                "indexHtmlPresent": index_html_present,
            })),
        });
    }

    let error_count = checks
        .iter()
        .filter(|check| check.status == DoctorStatus::Error)
        .count();
    let warning_count = checks
        .iter()
        .filter(|check| check.status == DoctorStatus::Warn)
        .count();
    let healthy = error_count == 0;

    DoctorReport {
        ok: healthy,
        healthy,
        app_dir: app_dir.display().to_string(),
        kit_version,
        cli_kit_version: KIT_VERSION.to_owned(),
        frontend,
        installed_modules,
        error_count,
        warning_count,
        checks,
    }
}

#[cfg(test)]
mod tests {
    use super::{
        choose_backup_root_at, fs, reject_symlink_path, sanitize_version_for_backup,
    };

    #[test]
    fn sanitize_version_for_backup_strips_path_traversal() {
        assert_eq!(sanitize_version_for_backup("../../0.1.0"), "0.1.0");
        assert_eq!(sanitize_version_for_backup(".../.."), "unknown");
    }

    #[test]
    fn choose_backup_root_in_suffixes_existing_directory() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let app = tmp.path();
        let base = ".kit/backups/20260101T000000Z-v0.1.0";
        fs::create_dir_all(app.join(base)).expect("create existing backup root");
        assert_eq!(
            choose_backup_root_at(app, "20260101T000000Z", "../../0.1.0")
                .expect("choose backup root"),
            format!("{base}-1")
        );
        fs::create_dir_all(app.join(format!("{base}-1"))).expect("create suffixed backup root");
        assert_eq!(
            choose_backup_root_at(app, "20260101T000000Z", "../../0.1.0")
                .expect("choose backup root"),
            format!("{base}-2")
        );
    }

    #[cfg(unix)]
    #[test]
    fn choose_backup_root_in_suffixes_dangling_symlink() {
        use std::os::unix::fs::symlink;

        let tmp = tempfile::tempdir().expect("tempdir");
        let app = tmp.path();
        let base = ".kit/backups/20260101T000000Z-v0.1.0";
        fs::create_dir_all(app.join(".kit/backups")).expect("create backup parent");
        symlink("missing-target", app.join(base)).expect("create dangling symlink");
        assert_eq!(
            choose_backup_root_at(app, "20260101T000000Z", "../../0.1.0")
                .expect("choose backup root"),
            format!("{base}-1")
        );
    }

    #[test]
    fn reject_symlink_path_accepts_regular_and_missing_paths() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let app = tmp.path();
        fs::create_dir_all(app.join("sub")).expect("create sub dir");
        fs::write(app.join("sub/file.txt"), b"ok").expect("write file");
        reject_symlink_path(app, &app.join("sub/file.txt")).expect("regular file is allowed");
        reject_symlink_path(app, &app.join("sub/new.txt")).expect("missing file is allowed");
        reject_symlink_path(app, &app.join(".kit/backups/root/file.ts"))
            .expect("missing parents are allowed");
    }

    #[cfg(unix)]
    #[test]
    fn reject_symlink_path_rejects_intermediate_and_final_symlinks() {
        use std::os::unix::fs::symlink;

        let tmp = tempfile::tempdir().expect("tempdir");
        let app = tmp.path();
        fs::create_dir_all(app.join("real")).expect("create real dir");
        fs::write(app.join("real/file.txt"), b"ok").expect("write real file");
        symlink("real", app.join("link-dir")).expect("create dir symlink");
        symlink("real/file.txt", app.join("link-file")).expect("create file symlink");
        symlink("missing-target", app.join("dangling")).expect("create dangling symlink");

        for rel in ["link-dir/file.txt", "link-file", "dangling"] {
            let err = reject_symlink_path(app, &app.join(rel))
                .expect_err("symlink path must be rejected");
            assert_eq!(err.kind(), std::io::ErrorKind::InvalidInput, "path `{rel}`");
        }
    }
}
