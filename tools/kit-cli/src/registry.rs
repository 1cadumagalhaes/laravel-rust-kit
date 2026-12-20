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
        id: "tenancy",
        crate_name: "kit-tenancy",
        crate_rel_path: "crates/kit-tenancy",
        provider: "kit_tenancy::TenancyServiceProvider",
        depends_on: &["auth"],
        policy_mod: "tenancy",
        scaffolds: &["src/policies/tenancy.rs"],
    },
];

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
        ("auth", "src/policies/auth.rs") => Some(include_str!("../templates/policies/auth.rs")),
        ("billing", "src/policies/billing.rs") => {
            Some(include_str!("../templates/policies/billing.rs"))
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
        for module in MODULES {
            let mut scaffolds = module.scaffolds.to_vec();
            scaffolds.sort_unstable();
            assert_eq!(module.scaffolds, scaffolds.as_slice());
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
}
