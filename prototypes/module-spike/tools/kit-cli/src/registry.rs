/// Static catalog of installable modules for the spike.
///
/// `MODULES` is kept sorted by `id` so `available_module_ids()` and all
/// generated plans are deterministic.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModuleSpec {
    pub id: &'static str,
    pub crate_name: &'static str,
    pub crate_path: &'static str,
    pub provider: Option<&'static str>,
    pub depends_on: &'static [&'static str],
    pub scaffolds: &'static [&'static str],
}

pub const MODULES: &[ModuleSpec] = &[
    ModuleSpec {
        id: "bookmarks",
        crate_name: "kit-mod-bookmarks",
        crate_path: "../crates/kit-mod-bookmarks",
        provider: Some("kit_mod_bookmarks::BookmarksServiceProvider"),
        depends_on: &[],
        scaffolds: &[
            "frontend/src/Pages/Bookmarks/Index.vue",
            "src/policies/bookmarks.rs",
        ],
    },
    ModuleSpec {
        id: "bookmarks-digest",
        crate_name: "kit-mod-bookmarks-digest",
        crate_path: "../crates/kit-mod-bookmarks-digest",
        provider: Some("kit_mod_bookmarks_digest::BookmarksDigestServiceProvider"),
        depends_on: &["bookmarks"],
        scaffolds: &["src/policies/bookmarks_digest.rs"],
    },
    ModuleSpec {
        id: "notes",
        crate_name: "kit-mod-notes",
        crate_path: "../crates/kit-mod-notes",
        provider: Some("kit_mod_notes::NotesServiceProvider"),
        depends_on: &[],
        scaffolds: &[
            "frontend/src/Pages/Notes/Index.vue",
            "src/policies/notes.rs",
        ],
    },
];

pub fn find_module(id: &str) -> Option<&'static ModuleSpec> {
    MODULES.iter().find(|module| module.id == id)
}

/// All known module ids, sorted alphabetically.
pub fn available_module_ids() -> Vec<String> {
    let mut ids: Vec<String> = MODULES.iter().map(|module| module.id.to_string()).collect();
    ids.sort();
    ids
}

/// Embedded scaffold template for a module-relative file path.
pub fn scaffold_template(module_id: &str, rel_path: &str) -> Option<&'static str> {
    match (module_id, rel_path) {
        ("notes", "frontend/src/Pages/Notes/Index.vue") => Some(include_str!(
            "../templates/modules/notes/frontend/src/Pages/Notes/Index.vue"
        )),
        ("notes", "src/policies/notes.rs") => Some(include_str!(
            "../templates/modules/notes/src/policies/notes.rs"
        )),
        ("bookmarks", "frontend/src/Pages/Bookmarks/Index.vue") => Some(include_str!(
            "../templates/modules/bookmarks/frontend/src/Pages/Bookmarks/Index.vue"
        )),
        ("bookmarks", "src/policies/bookmarks.rs") => Some(include_str!(
            "../templates/modules/bookmarks/src/policies/bookmarks.rs"
        )),
        ("bookmarks-digest", "src/policies/bookmarks_digest.rs") => Some(include_str!(
            "../templates/modules/bookmarks-digest/src/policies/bookmarks_digest.rs"
        )),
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
}
