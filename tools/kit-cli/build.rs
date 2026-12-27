use std::env;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

const TEMPLATE_SLICES: &[(&str, &str, &str, bool)] = &[
    (
        "VUE_SHELL_FILES",
        "../../templates/vue-shell",
        "/// Embedded `templates/vue-shell` files sorted by relative path.\n",
        false,
    ),
    (
        "REACT_SHELL_FILES",
        "../../templates/react-shell",
        "/// Embedded `templates/react-shell` files sorted by relative path.\n",
        false,
    ),
    (
        "SVELTE_SHELL_FILES",
        "../../templates/svelte-shell",
        "/// Embedded `templates/svelte-shell` files sorted by relative path.\n",
        false,
    ),
    (
        "LANDING_FILES",
        "../../templates/landing",
        "/// Embedded `templates/landing` files sorted by relative path.\n",
        true,
    ),
];

fn should_skip(rel_path: &str, name: &str, is_dir: bool, skip_landing_extras: bool) -> bool {
    if is_dir {
        matches!(name, "node_modules" | "dist" | "target" | ".git")
            || rel_path == "public/build"
            || rel_path.starts_with("public/build/")
            || (skip_landing_extras && (rel_path == "originals" || rel_path.starts_with("originals/")))
    } else {
        skip_landing_extras && name.ends_with(".test.mjs")
    }
}

fn collect_files(
    root: &Path,
    dir: &Path,
    skip_landing_extras: bool,
    out: &mut Vec<(String, PathBuf)>,
) {
    println!("cargo:rerun-if-changed={}", dir.display());
    let mut entries: Vec<_> = fs::read_dir(dir)
        .unwrap_or_else(|err| panic!("failed to read template dir `{}`: {err}", dir.display()))
        .map(|entry| entry.expect("directory entry"))
        .collect();
    entries.sort_by_key(|entry| entry.file_name());

    for entry in entries {
        let path = entry.path();
        let file_type = entry
            .file_type()
            .unwrap_or_else(|err| panic!("failed to inspect `{}`: {err}", path.display()));
        if file_type.is_symlink() {
            panic!(
                "refusing to follow symlink inside template dir: `{}`",
                path.display()
            );
        }
        let rel = path
            .strip_prefix(root)
            .expect("path is under template root")
            .to_str()
            .unwrap_or_else(|| panic!("non-UTF-8 template path: `{}`", path.display()))
            .replace('\\', "/");
        let name = entry
            .file_name()
            .into_string()
            .unwrap_or_else(|_| panic!("non-UTF-8 template filename under `{}`", dir.display()));
        let is_dir = file_type.is_dir();

        if should_skip(&rel, &name, is_dir, skip_landing_extras) {
            continue;
        }

        if is_dir {
            collect_files(root, &path, skip_landing_extras, out);
        } else if file_type.is_file() {
            let canonical_file = fs::canonicalize(&path)
                .unwrap_or_else(|err| panic!("failed to canonicalize `{}`: {err}", path.display()));
            assert!(
                canonical_file.starts_with(root),
                "template file escapes root: `{}`",
                canonical_file.display()
            );
            println!("cargo:rerun-if-changed={}", canonical_file.display());
            out.push((rel, canonical_file));
        }
    }
}

fn emit_embedded_slice(
    code: &mut String,
    doc: &str,
    const_name: &str,
    rel_dir: &str,
    skip_landing_extras: bool,
    manifest_dir: &Path,
) {
    let template_dir = manifest_dir.join(rel_dir);
    println!("cargo:rerun-if-changed={rel_dir}");

    let mut files = Vec::new();
    if template_dir.is_dir() {
        let canonical = fs::canonicalize(&template_dir).unwrap_or(template_dir);
        collect_files(&canonical, &canonical, skip_landing_extras, &mut files);
        files.sort_by(|a, b| a.0.cmp(&b.0));
    }

    code.push_str(doc);
    writeln!(code, "pub const {const_name}: &[(&str, &[u8])] = &[").expect("write to String");
    for (rel, abs) in &files {
        let abs_str = abs
            .to_str()
            .unwrap_or_else(|| panic!("non-UTF-8 template path: `{}`", abs.display()));
        writeln!(code, "    ({rel:?}, include_bytes!({abs_str:?})),").expect("write to String");
    }
    code.push_str("];\n");
}

fn main() {
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    let out_file = out_dir.join("embedded_templates.rs");

    let mut code = String::new();
    for (const_name, rel_dir, doc, skip_landing_extras) in TEMPLATE_SLICES {
        emit_embedded_slice(
            &mut code,
            doc,
            const_name,
            rel_dir,
            *skip_landing_extras,
            &manifest_dir,
        );
    }

    fs::write(&out_file, code)
        .unwrap_or_else(|err| panic!("failed to write `{}`: {err}", out_file.display()));
}
