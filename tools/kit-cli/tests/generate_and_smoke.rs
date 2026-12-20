use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::Instant;

use kit_cli::ops::{MODULES_REGISTERED_RS, POLICIES_REGISTERED_RS, sha256_hex};
use serde_json::Value;

const KIT_CLI_BIN: &str = env!("CARGO_BIN_EXE_kit-cli");

fn workspace_root() -> PathBuf {
    fs::canonicalize(Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."))
        .expect("canonicalize workspace root")
}

fn shared_target_dir(root: &Path) -> PathBuf {
    root.join("target/kit-cli-smoke-cache")
}

fn run_cli(args: &[&str]) -> Output {
    Command::new(KIT_CLI_BIN)
        .args(args)
        .output()
        .expect("execute kit-cli")
}

fn stdout_json(output: &Output) -> Value {
    assert!(
        output.status.success(),
        "expected success, got {:?}\nstdout: {}\nstderr: {}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).expect("stdout must be valid JSON")
}

fn cargo_check_all_targets(manifest_path: &Path, target_dir: &Path, label: &str) {
    let start = Instant::now();
    let output = Command::new("cargo")
        .args([
            "check",
            "--manifest-path",
            manifest_path.to_str().expect("utf-8 manifest path"),
            "--all-targets",
        ])
        .env("CARGO_TARGET_DIR", target_dir)
        .env("RUSTFLAGS", "-D warnings")
        .output()
        .expect("execute cargo check");
    let elapsed = start.elapsed();
    eprintln!(
        "[smoke] cargo check ({label}) finished in {:.2}s (status={})",
        elapsed.as_secs_f64(),
        output.status
    );
    assert!(
        output.status.success(),
        "cargo check failed for {label}\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

#[cfg(unix)]
fn symlink_dir(src: &Path, dst: &Path) {
    std::os::unix::fs::symlink(src, dst).expect("symlink directory");
}

#[cfg(not(unix))]
fn symlink_dir(src: &Path, dst: &Path) {
    panic!(
        "mock-kit symlink helper requires unix (src={}, dst={})",
        src.display(),
        dst.display()
    );
}

fn create_stub_crate(crates_dir: &Path, name: &str, provider: &str) {
    let crate_dir = crates_dir.join(name);
    fs::create_dir_all(crate_dir.join("src")).expect("create stub src dir");
    fs::write(
        crate_dir.join("Cargo.toml"),
        format!(
            "[package]\n\
             name = \"{name}\"\n\
             version = \"0.1.0\"\n\
             edition = \"2024\"\n\
             \n\
             [dependencies]\n\
             laravel-rust = {{ version = \"=0.4.0\", default-features = false }}\n"
        ),
    )
    .expect("write stub Cargo.toml");
    fs::write(
        crate_dir.join("src/lib.rs"),
        format!(
            "use laravel::foundation::ServiceProvider;\n\
             \n\
             #[derive(Debug, Default, Clone, Copy)]\n\
             pub struct {provider};\n\
             \n\
             impl ServiceProvider for {provider} {{}}\n"
        ),
    )
    .expect("write stub src/lib.rs");
}

fn build_mock_kit(root: &Path, mock_kit: &Path) {
    let crates_dir = mock_kit.join("crates");
    fs::create_dir_all(&crates_dir).expect("create mock-kit crates dir");

    symlink_dir(&root.join("crates/kit-core"), &crates_dir.join("kit-core"));
    symlink_dir(
        &root.join("crates/kit-mail-smtp"),
        &crates_dir.join("kit-mail-smtp"),
    );

    create_stub_crate(&crates_dir, "kit-auth", "AuthServiceProvider");
    create_stub_crate(&crates_dir, "kit-tenancy", "TenancyServiceProvider");
    create_stub_crate(&crates_dir, "kit-billing", "BillingServiceProvider");

    let root_cargo = fs::read_to_string(root.join("Cargo.toml")).expect("read root Cargo.toml");
    // Reuse workspace metadata/dependencies/lints verbatim, swapping members to the
    // mock-kit crates and clearing excludes so symlinked kit-core/kit-mail-smtp resolve.
    let mut out = String::new();
    let mut skip_exclude = false;
    for line in root_cargo.lines() {
        if skip_exclude {
            if line.trim() == "]" {
                skip_exclude = false;
            }
            continue;
        }
        if line.starts_with("members = ") {
            out.push_str(
                "members = [\"crates/kit-core\", \"crates/kit-mail-smtp\", \"crates/kit-auth\", \"crates/kit-tenancy\", \"crates/kit-billing\"]\n",
            );
            continue;
        }
        if line.starts_with("exclude = [") {
            out.push_str("exclude = []\n");
            skip_exclude = !line.contains(']');
            continue;
        }
        out.push_str(line);
        out.push('\n');
    }
    fs::write(mock_kit.join("Cargo.toml"), out).expect("write mock-kit Cargo.toml");
}

#[test]
fn smoke_1_lean_internal_tool_personal_only_log_mail() {
    let root = workspace_root();
    let target_dir = shared_target_dir(&root);
    let tmp = tempfile::tempdir().expect("tempdir");
    let app_dir = tmp.path().join("lean-app");

    let out = run_cli(&[
        "new",
        app_dir.to_str().unwrap(),
        "--name",
        "Lean Tool",
        "--account-mode",
        "personal",
        "--mail-driver",
        "log",
        "--kit-path",
        root.to_str().unwrap(),
        "--json",
    ]);
    let json = stdout_json(&out);
    assert_eq!(json["ok"], true);
    assert_eq!(json["accountMode"], "personal_only");
    assert_eq!(json["mailDriver"], "log");

    let kit_cfg = fs::read_to_string(app_dir.join("src/config/kit.rs")).expect("read kit.rs");
    assert!(kit_cfg.contains("AccountMode::PersonalOnly"), "{kit_cfg}");
    assert!(kit_cfg.contains("AuthMailDriver::Log"), "{kit_cfg}");
    assert!(
        kit_cfg.contains("pub const BILLING_PROVIDERS: &[BillingProviderId] = &[];"),
        "{kit_cfg}"
    );

    assert!(!app_dir.join("resources/js/pages/Organizations").exists());
    assert!(!app_dir.join("resources/js/pages/Billing").exists());

    let status = stdout_json(&run_cli(&[
        "status",
        "--app",
        app_dir.to_str().unwrap(),
        "--json",
    ]));
    assert_eq!(status["managedFilesClean"], true);
    assert_eq!(
        status["managedFiles"][MODULES_REGISTERED_RS]["clean"],
        true
    );
    assert_eq!(
        status["managedFiles"][POLICIES_REGISTERED_RS]["clean"],
        true
    );

    cargo_check_all_targets(&app_dir.join("Cargo.toml"), &target_dir, "lean-app");
}

#[test]
fn smoke_2_full_saas_both_smtp_stripe_abacatepay() {
    let root = workspace_root();
    let target_dir = shared_target_dir(&root);
    let tmp = tempfile::tempdir().expect("tempdir");
    let mock_kit = tmp.path().join("mock-kit");
    build_mock_kit(&root, &mock_kit);
    let app_dir = tmp.path().join("saas-app");

    let out = run_cli(&[
        "new",
        app_dir.to_str().unwrap(),
        "--name",
        "Full SaaS",
        "--account-mode",
        "both",
        "--modules",
        "auth,tenancy,billing",
        "--billing-providers",
        "stripe,abacatepay",
        "--mail-driver",
        "smtp",
        "--kit-path",
        mock_kit.to_str().unwrap(),
        "--json",
    ]);
    let json = stdout_json(&out);
    assert_eq!(json["ok"], true);
    assert_eq!(json["accountMode"], "both");
    assert_eq!(json["mailDriver"], "smtp");

    let kit_cfg = fs::read_to_string(app_dir.join("src/config/kit.rs")).expect("read kit.rs");
    assert!(kit_cfg.contains("AccountMode::Both"), "{kit_cfg}");
    assert!(kit_cfg.contains("AuthMailDriver::Smtp"), "{kit_cfg}");
    assert!(kit_cfg.contains("BillingProviderId::AbacatePay"), "{kit_cfg}");
    assert!(kit_cfg.contains("BillingProviderId::Stripe"), "{kit_cfg}");

    let app_rs = fs::read_to_string(app_dir.join("src/app.rs")).expect("read src/app.rs");
    assert!(app_rs.contains("KitMailSmtpServiceProvider"), "{app_rs}");
    assert!(app_rs.contains("SMTP_TLS"), "{app_rs}");
    assert!(
        app_rs.contains("Some(\"none\") => kit_mail_smtp::SmtpTlsMode::None"),
        "{app_rs}"
    );
    assert!(
        app_rs.contains("Some(\"implicit_tls\") => kit_mail_smtp::SmtpTlsMode::ImplicitTls"),
        "{app_rs}"
    );
    assert!(
        app_rs.contains("_ => kit_mail_smtp::SmtpTlsMode::StartTls"),
        "{app_rs}"
    );

    let modules_reg =
        fs::read_to_string(app_dir.join(MODULES_REGISTERED_RS)).expect("read modules/registered");
    let auth_pos = modules_reg.find("kit_auth::AuthServiceProvider").unwrap();
    let billing_pos = modules_reg
        .find("kit_billing::BillingServiceProvider")
        .unwrap();
    let tenancy_pos = modules_reg
        .find("kit_tenancy::TenancyServiceProvider")
        .unwrap();
    assert!(
        auth_pos < billing_pos && billing_pos < tenancy_pos,
        "modules must be sorted alphabetically:\n{modules_reg}"
    );

    let policies_reg =
        fs::read_to_string(app_dir.join(POLICIES_REGISTERED_RS)).expect("read policies/registered");
    let p_auth = policies_reg
        .find("#[path = \"auth.rs\"]\npub mod auth;")
        .unwrap();
    let p_billing = policies_reg
        .find("#[path = \"billing.rs\"]\npub mod billing;")
        .unwrap();
    let p_tenancy = policies_reg
        .find("#[path = \"tenancy.rs\"]\npub mod tenancy;")
        .unwrap();
    assert!(
        p_auth < p_billing && p_billing < p_tenancy,
        "policies must be sorted alphabetically:\n{policies_reg}"
    );

    let status = stdout_json(&run_cli(&[
        "status",
        "--app",
        app_dir.to_str().unwrap(),
        "--json",
    ]));
    assert_eq!(status["managedFilesClean"], true);

    cargo_check_all_targets(&app_dir.join("Cargo.toml"), &target_dir, "saas-app");
}

#[test]
fn smoke_3_customized_app_add_preserves_files_byte_identical() {
    let root = workspace_root();
    let target_dir = shared_target_dir(&root);
    let tmp = tempfile::tempdir().expect("tempdir");
    let mock_kit = tmp.path().join("mock-kit");
    build_mock_kit(&root, &mock_kit);
    let app_dir = tmp.path().join("custom-app");

    let new_json = stdout_json(&run_cli(&[
        "new",
        app_dir.to_str().unwrap(),
        "--name",
        "Custom App",
        "--account-mode",
        "both",
        "--modules",
        "auth",
        "--mail-driver",
        "log",
        "--kit-path",
        mock_kit.to_str().unwrap(),
        "--json",
    ]));
    assert_eq!(new_json["ok"], true);

    let custom_files: &[(&str, &str)] = &[
        (
            "src/modules/mod.rs",
            "\n// CUSTOM_MARKER: modules/mod.rs\n",
        ),
        (
            "src/modules/product.rs",
            "\n// CUSTOM_MARKER: modules/product.rs\n",
        ),
        (
            "src/policies/mod.rs",
            "\n// CUSTOM_MARKER: policies/mod.rs\n",
        ),
        (
            "resources/css/app.css",
            "\n/* CUSTOM_MARKER: resources/css/app.css */\n",
        ),
        (
            "resources/js/lib/i18n.ts",
            "\n// CUSTOM_MARKER: resources/js/lib/i18n.ts\n",
        ),
    ];

    let mut before: Vec<(&str, Vec<u8>, String)> = Vec::new();
    for (rel, marker) in custom_files {
        let path = app_dir.join(rel);
        let mut content = fs::read_to_string(&path).expect("read customizable file");
        content.push_str(marker);
        let bytes = content.into_bytes();
        fs::write(&path, &bytes).expect("write customized file");
        before.push((*rel, bytes.clone(), sha256_hex(&bytes)));
    }

    let add_tenancy = stdout_json(&run_cli(&[
        "add",
        "tenancy",
        "--app",
        app_dir.to_str().unwrap(),
        "--json",
    ]));
    assert_eq!(add_tenancy["ok"], true);

    let add_billing = stdout_json(&run_cli(&[
        "add",
        "billing",
        "--app",
        app_dir.to_str().unwrap(),
        "--json",
    ]));
    assert_eq!(add_billing["ok"], true);

    for (rel, expected_bytes, expected_sha) in &before {
        let actual_bytes = fs::read(app_dir.join(rel)).expect("read file after add");
        let actual_sha = sha256_hex(&actual_bytes);
        assert_eq!(
            &actual_bytes, expected_bytes,
            "CUSTOM_FILES_BYTE_IDENTICAL failed for {rel}"
        );
        assert_eq!(
            &actual_sha, expected_sha,
            "SHA-256 mismatch for customized file {rel}"
        );
    }

    let modules_reg =
        fs::read_to_string(app_dir.join(MODULES_REGISTERED_RS)).expect("read modules/registered");
    let auth_pos = modules_reg.find("kit_auth::AuthServiceProvider").unwrap();
    let billing_pos = modules_reg
        .find("kit_billing::BillingServiceProvider")
        .unwrap();
    let tenancy_pos = modules_reg
        .find("kit_tenancy::TenancyServiceProvider")
        .unwrap();
    assert!(
        auth_pos < billing_pos && billing_pos < tenancy_pos,
        "modules must be sorted alphabetically:\n{modules_reg}"
    );

    let policies_reg =
        fs::read_to_string(app_dir.join(POLICIES_REGISTERED_RS)).expect("read policies/registered");
    let p_auth = policies_reg
        .find("#[path = \"auth.rs\"]\npub mod auth;")
        .unwrap();
    let p_billing = policies_reg
        .find("#[path = \"billing.rs\"]\npub mod billing;")
        .unwrap();
    let p_tenancy = policies_reg
        .find("#[path = \"tenancy.rs\"]\npub mod tenancy;")
        .unwrap();
    assert!(
        p_auth < p_billing && p_billing < p_tenancy,
        "policies must be sorted alphabetically:\n{policies_reg}"
    );

    let manifest_raw = fs::read_to_string(app_dir.join(".kit/manifest.json")).expect("manifest");
    let manifest: Value = serde_json::from_str(&manifest_raw).expect("parse manifest");
    assert_eq!(
        manifest["managedFiles"][MODULES_REGISTERED_RS].as_str(),
        Some(sha256_hex(modules_reg.as_bytes()).as_str())
    );
    assert_eq!(
        manifest["managedFiles"][POLICIES_REGISTERED_RS].as_str(),
        Some(sha256_hex(policies_reg.as_bytes()).as_str())
    );

    let status = stdout_json(&run_cli(&[
        "status",
        "--app",
        app_dir.to_str().unwrap(),
        "--json",
    ]));
    assert_eq!(status["managedFilesClean"], true);

    cargo_check_all_targets(&app_dir.join("Cargo.toml"), &target_dir, "custom-app");
}
