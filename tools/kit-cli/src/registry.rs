use std::collections::BTreeSet;

/// Static catalog of installable first-party modules.
///
/// `MODULES` is kept sorted by `id` so `available_module_ids()` and all
/// generated plans are deterministic.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModuleSpec {
    pub id: &'static str,
    pub crate_name: &'static str,
    pub crate_rel_path: &'static str,
    pub provider: &'static str,
    pub depends_on: &'static [&'static str],
    pub policy_mod: &'static str,
    pub scaffolds: &'static [&'static str],
}

pub const MODULES: &[ModuleSpec] = &[
    ModuleSpec {
        id: "admin",
        crate_name: "kit-admin",
        crate_rel_path: "crates/kit-admin",
        provider: "kit_admin::AdminServiceProvider",
        depends_on: &["auth", "flags"],
        policy_mod: "admin",
        scaffolds: &["src/policies/admin.rs"],
    },
    ModuleSpec {
        id: "api",
        crate_name: "kit-api",
        crate_rel_path: "crates/kit-api",
        provider: "kit_api::ApiServiceProvider",
        depends_on: &["tenancy"],
        policy_mod: "api",
        scaffolds: &["src/policies/api.rs"],
    },
    ModuleSpec {
        id: "auth",
        crate_name: "kit-auth",
        crate_rel_path: "crates/kit-auth",
        provider: "kit_auth::AuthServiceProvider",
        depends_on: &[],
        policy_mod: "auth",
        scaffolds: &["src/policies/auth.rs"],
    },
    ModuleSpec {
        id: "billing",
        crate_name: "kit-billing",
        crate_rel_path: "crates/kit-billing",
        provider: "kit_billing::BillingServiceProvider",
        depends_on: &["tenancy"],
        policy_mod: "billing",
        scaffolds: &["src/policies/billing.rs"],
    },
    ModuleSpec {
        id: "flags",
        crate_name: "kit-flags",
        crate_rel_path: "crates/kit-flags",
        provider: "kit_flags::FlagsServiceProvider",
        depends_on: &["auth"],
        policy_mod: "flags",
        scaffolds: &["src/policies/flags.rs"],
    },
    ModuleSpec {
        id: "mcp",
        crate_name: "kit-mcp",
        crate_rel_path: "crates/kit-mcp",
        provider: "kit_mcp::McpServiceProvider",
        depends_on: &["api"],
        policy_mod: "mcp",
        scaffolds: &["src/policies/mcp.rs"],
    },
    ModuleSpec {
        id: "notifications",
        crate_name: "kit-notifications",
        crate_rel_path: "crates/kit-notifications",
        provider: "kit_notifications::NotificationsServiceProvider",
        depends_on: &["tenancy"],
        policy_mod: "notifications",
        scaffolds: &["src/policies/notifications.rs"],
    },
    ModuleSpec {
        id: "oauth",
        crate_name: "kit-oauth",
        crate_rel_path: "crates/kit-oauth",
        provider: "kit_oauth::OAuthServiceProvider",
        depends_on: &["tenancy"],
        policy_mod: "oauth",
        scaffolds: &["src/policies/oauth.rs"],
    },
    ModuleSpec {
        id: "privacy",
        crate_name: "kit-privacy",
        crate_rel_path: "crates/kit-privacy",
        provider: "kit_privacy::PrivacyServiceProvider",
        depends_on: &["storage"],
        policy_mod: "privacy",
        scaffolds: &["src/policies/privacy.rs"],
    },
    ModuleSpec {
        id: "storage",
        crate_name: "kit-storage",
        crate_rel_path: "crates/kit-storage",
        provider: "kit_storage::StorageServiceProvider",
        depends_on: &["auth"],
        policy_mod: "storage",
        scaffolds: &["src/policies/storage.rs"],
    },
    ModuleSpec {
        id: "tenancy",
        crate_name: "kit-tenancy",
        crate_rel_path: "crates/kit-tenancy",
        provider: "kit_tenancy::TenancyServiceProvider",
        depends_on: &["auth"],
        policy_mod: "tenancy",
        scaffolds: &["src/policies/tenancy.rs"],
    },
];

/// Preferred order for provider registration among modules that are ready at
/// the same dependency level. Anything not listed sorts after listed modules,
/// alphabetically.
const TOPOLOGICAL_PRIORITY: [&str; 11] = [
    "auth",
    "tenancy",
    "billing",
    "api",
    "mcp",
    "storage",
    "notifications",
    "privacy",
    "oauth",
    "flags",
    "admin",
];

fn topological_rank(id: &str) -> (usize, &str) {
    let rank = TOPOLOGICAL_PRIORITY
        .iter()
        .position(|candidate| *candidate == id)
        .unwrap_or(usize::MAX);
    (rank, id)
}

/// Deterministic dependency-first ordering of `selected` using Kahn's
/// algorithm, tie-broken by [`TOPOLOGICAL_PRIORITY`] then module id.
///
/// Unknown ids are ignored. The result is deterministic for any input slice.
#[must_use]
pub fn topological_module_order(selected: &[String]) -> Vec<String> {
    let mut remaining: BTreeSet<String> = selected
        .iter()
        .filter(|id| find_module(id).is_some())
        .cloned()
        .collect();
    let mut ordered = Vec::with_capacity(remaining.len());
    while !remaining.is_empty() {
        let next = remaining
            .iter()
            .filter(|id| {
                let spec = find_module(id).expect("filtered to registered modules");
                spec.depends_on
                    .iter()
                    .all(|dep| !remaining.contains(*dep))
            })
            .min_by(|a, b| topological_rank(a).cmp(&topological_rank(b)))
            .cloned();
        let Some(next) = next else {
            // A cycle cannot be produced by the static registry, but keep the
            // helper total and deterministic if one is ever introduced.
            ordered.extend(remaining);
            break;
        };
        remaining.remove(&next);
        ordered.push(next);
    }
    ordered
}

#[must_use]
pub fn find_module(id: &str) -> Option<&'static ModuleSpec> {
    MODULES.iter().find(|module| module.id == id)
}

/// All known module ids, sorted alphabetically.
#[must_use]
pub fn available_module_ids() -> Vec<String> {
    let mut ids: Vec<String> = MODULES.iter().map(|module| module.id.to_owned()).collect();
    ids.sort();
    ids
}

/// Embedded scaffold template for a module-relative file path.
#[must_use]
pub fn scaffold_template(module_id: &str, rel_path: &str) -> Option<&'static str> {
    match (module_id, rel_path) {
        ("admin", "src/policies/admin.rs") => Some(include_str!("../templates/policies/admin.rs")),
        ("api", "src/policies/api.rs") => Some(include_str!("../templates/policies/api.rs")),
        ("auth", "src/policies/auth.rs") => Some(include_str!("../templates/policies/auth.rs")),
        ("billing", "src/policies/billing.rs") => {
            Some(include_str!("../templates/policies/billing.rs"))
        }
        ("flags", "src/policies/flags.rs") => Some(include_str!("../templates/policies/flags.rs")),
        ("mcp", "src/policies/mcp.rs") => Some(include_str!("../templates/policies/mcp.rs")),
        ("notifications", "src/policies/notifications.rs") => {
            Some(include_str!("../templates/policies/notifications.rs"))
        }
        ("oauth", "src/policies/oauth.rs") => Some(include_str!("../templates/policies/oauth.rs")),
        ("privacy", "src/policies/privacy.rs") => {
            Some(include_str!("../templates/policies/privacy.rs"))
        }
        ("storage", "src/policies/storage.rs") => {
            Some(include_str!("../templates/policies/storage.rs"))
        }
        ("tenancy", "src/policies/tenancy.rs") => {
            Some(include_str!("../templates/policies/tenancy.rs"))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_registry_scaffold_has_an_embedded_template() {
        for module in MODULES {
            for rel in module.scaffolds {
                assert!(
                    scaffold_template(module.id, rel).is_some(),
                    "missing template for {}/{}",
                    module.id,
                    rel
                );
            }
        }
    }

    #[test]
    fn registry_ids_are_unique_and_sorted() {
        let ids = available_module_ids();
        let mut deduped = ids.clone();
        deduped.dedup();
        assert_eq!(ids, deduped);
        let mut sorted = ids.clone();
        sorted.sort();
        assert_eq!(ids, sorted);
        assert_eq!(ids.len(), 11);
        for module in MODULES {
            let mut scaffolds = module.scaffolds.to_vec();
            scaffolds.sort_unstable();
            assert_eq!(module.scaffolds, scaffolds.as_slice());
            let mut deps = module.depends_on.to_vec();
            deps.sort_unstable();
            assert_eq!(module.depends_on, deps.as_slice());
        }
    }

    #[test]
    fn policy_templates_use_permissions_and_crate_paths() {
        for module in MODULES {
            let src = scaffold_template(module.id, &format!("src/policies/{}.rs", module.policy_mod))
                .expect("policy template exists");
            assert!(
                src.contains("use crate::policies::{Decision, Policy};"),
                "{}: must import crate::policies::{{Decision, Policy}}",
                module.id
            );
            assert!(
                src.contains("use kit_core::ActorContext;"),
                "{}: must import kit_core::ActorContext",
                module.id
            );
            assert!(
                src.contains("actor.has_permission("),
                "{}: must check permissions",
                module.id
            );
            assert!(
                !src.contains("active_role"),
                "{}: must not match role labels",
                module.id
            );
        }
    }

    #[test]
    fn topological_order_is_dependency_first_and_deterministic() {
        let all: Vec<String> = available_module_ids()
            .into_iter()
            .rev()
            .collect();
        let ordered = topological_module_order(&all);
        assert_eq!(
            ordered,
            vec![
                "auth",
                "tenancy",
                "billing",
                "api",
                "mcp",
                "storage",
                "notifications",
                "privacy",
                "oauth",
                "flags",
                "admin",
            ]
        );
        assert_eq!(ordered, topological_module_order(&all));

        let partial = vec![
            "mcp".to_owned(),
            "storage".to_owned(),
            "api".to_owned(),
            "auth".to_owned(),
            "tenancy".to_owned(),
        ];
        assert_eq!(
            topological_module_order(&partial),
            vec!["auth", "tenancy", "api", "mcp", "storage"]
        );
        assert_eq!(
            topological_module_order(&["admin".to_owned()]),
            vec!["admin"]
        );
        assert!(topological_module_order(&["unknown".to_owned()]).is_empty());
    }
}
