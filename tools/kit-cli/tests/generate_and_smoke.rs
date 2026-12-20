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
        root.to_str().unwrap(),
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
    assert!(
        app_rs.contains("crate::modules::registered::configure_app"),
        "{app_rs}"
    );
    assert!(
        !app_rs.contains("KitMailSmtpServiceProvider"),
        "module providers belong in registered.rs: {app_rs}"
    );

    let modules_reg =
        fs::read_to_string(app_dir.join(MODULES_REGISTERED_RS)).expect("read modules/registered");
    assert!(
        modules_reg.contains("kit_mail_smtp::KitMailSmtpServiceProvider"),
        "{modules_reg}"
    );
    assert!(modules_reg.contains("SMTP_TLS"), "{modules_reg}");
    assert!(
        modules_reg.contains("providers.add(AppSmtpConfigProvider::default());"),
        "{modules_reg}"
    );
    assert!(
        modules_reg.contains("Some(\"none\") => kit_mail_smtp::SmtpTlsMode::None"),
        "{modules_reg}"
    );
    assert!(
        modules_reg.contains("Some(\"implicit_tls\") => kit_mail_smtp::SmtpTlsMode::ImplicitTls"),
        "{modules_reg}"
    );
    assert!(
        modules_reg.contains("None | Some(\"starttls\") => kit_mail_smtp::SmtpTlsMode::StartTls")
            && modules_reg.contains("invalid SMTP_TLS"),
        "{modules_reg}"
    );
    assert!(
        modules_reg.contains("kit_billing_stripe::StripeConfig::new"),
        "{modules_reg}"
    );
    assert!(
        modules_reg.contains("kit_billing_abacatepay::AbacatePayConfig::new"),
        "{modules_reg}"
    );
    let auth_pos = modules_reg.find("kit_auth::AuthServiceProvider").unwrap();
    let tenancy_pos = modules_reg
        .find("kit_tenancy::TenancyServiceProvider")
        .unwrap();
    let billing_pos = modules_reg
        .find("kit_billing::BillingServiceProvider")
        .unwrap();
    assert!(
        auth_pos < tenancy_pos && tenancy_pos < billing_pos,
        "providers must be in dependency order:\n{modules_reg}"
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
        root.to_str().unwrap(),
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
    let tenancy_pos = modules_reg
        .find("kit_tenancy::TenancyServiceProvider")
        .unwrap();
    let billing_pos = modules_reg
        .find("kit_billing::BillingServiceProvider")
        .unwrap();
    assert!(
        auth_pos < tenancy_pos && tenancy_pos < billing_pos,
        "providers must be in dependency order:\n{modules_reg}"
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

fn stderr_json(output: &Output) -> Value {
    assert!(
        !output.status.success(),
        "expected failure, stdout: {}",
        String::from_utf8_lossy(&output.stdout)
    );
    serde_json::from_slice(&output.stderr).expect("stderr must be valid JSON")
}

#[test]
fn smoke_4_full_phase2_all_modules_and_4_billing_providers() {
    let root = workspace_root();
    let target_dir = shared_target_dir(&root);
    let tmp = tempfile::tempdir().expect("tempdir");
    let app_dir = tmp.path().join("full-phase2-app");

    let out = run_cli(&[
        "new",
        app_dir.to_str().unwrap(),
        "--name",
        "Full Phase 2",
        "--account-mode",
        "both",
        "--modules",
        "admin,api,auth,billing,flags,mcp,notifications,oauth,privacy,storage,tenancy",
        "--billing-providers",
        "stripe,abacatepay,polar,woovi",
        "--mail-driver",
        "smtp",
        "--kit-path",
        root.to_str().unwrap(),
        "--json",
    ]);
    let json = stdout_json(&out);
    assert_eq!(json["ok"], true);
    assert_eq!(
        json["installedModules"],
        serde_json::json!([
            "admin",
            "api",
            "auth",
            "billing",
            "flags",
            "mcp",
            "notifications",
            "oauth",
            "privacy",
            "storage",
            "tenancy"
        ])
    );
    assert_eq!(
        json["billingProviders"],
        serde_json::json!(["abacate_pay", "polar", "stripe", "woovi"])
    );

    let kit_cfg = fs::read_to_string(app_dir.join("src/config/kit.rs")).expect("read kit.rs");
    assert!(kit_cfg.contains("BillingProviderId::AbacatePay"), "{kit_cfg}");
    assert!(kit_cfg.contains("BillingProviderId::Polar"), "{kit_cfg}");
    assert!(kit_cfg.contains("BillingProviderId::Stripe"), "{kit_cfg}");
    assert!(kit_cfg.contains("BillingProviderId::Woovi"), "{kit_cfg}");
    assert!(
        kit_cfg.contains(
            "pub const BILLING_PROVIDERS: &[BillingProviderId] = &[BillingProviderId::AbacatePay, BillingProviderId::Polar, BillingProviderId::Stripe, BillingProviderId::Woovi];"
        ),
        "{kit_cfg}"
    );

    let cargo = fs::read_to_string(app_dir.join("Cargo.toml")).expect("read Cargo.toml");
    for crate_name in [
        "kit-admin",
        "kit-api",
        "kit-auth",
        "kit-billing",
        "kit-billing-abacatepay",
        "kit-billing-polar",
        "kit-billing-stripe",
        "kit-billing-woovi",
        "kit-flags",
        "kit-mail-smtp",
        "kit-mcp",
        "kit-notifications",
        "kit-oauth",
        "kit-privacy",
        "kit-storage",
        "kit-tenancy",
    ] {
        assert!(
            cargo.contains(crate_name),
            "Cargo.toml missing {crate_name}: {cargo}"
        );
    }

    let modules_reg =
        fs::read_to_string(app_dir.join(MODULES_REGISTERED_RS)).expect("read modules/registered");
    for needle in [
        "kit_auth::AuthServiceProvider::from_env()",
        "kit_tenancy::TenancyServiceProvider::new(tenancy_config())",
        "kit_billing::BillingServiceProvider",
        "kit_billing_polar::PolarConfig::new",
        "POLAR_ACCESS_TOKEN",
        "POLAR_WEBHOOK_SECRET",
        "POLAR_API_BASE_URL",
        "POLAR_WEBHOOK_TOLERANCE_SECS",
        "POLAR_ALLOW_LEGACY_UTF8_WEBHOOK_SECRET",
        "kit_billing_woovi::WooviConfig::new",
        "WOOVI_APP_ID",
        "WOOVI_WEBHOOK_PUBLIC_KEYS_PEM",
        "WOOVI_WEBHOOK_HMAC_SECRET",
        "WOOVI_WEBHOOK_AUTH_HEADER",
        "WOOVI_API_BASE_URL",
        "WOOVI_PUBLIC_KEY_REFRESH_COOLDOWN_SECS",
        "WOOVI_ENSURE_SAME_TAX_ID",
        "kit_api::ApiServiceProvider",
        "kit_mcp::McpServiceProvider",
        "kit_storage::StorageServiceProvider::new()",
        "kit_notifications::NotificationsServiceProvider",
        "kit_privacy::PrivacyServiceProvider::new()",
        "kit_oauth::OAuthServiceProvider",
        "kit_flags::FlagsServiceProvider::new()",
        "kit_admin::AdminServiceProvider::new()",
        "kit_mail_smtp::KitMailSmtpServiceProvider",
        "providers.add(AppSmtpConfigProvider::default());",
        "kit_privacy::PostgresSoleOwnerGuard::new()",
        "kit_mcp::http::register_mcp_routes_default",
        "kit_api::PostgresRateLimiter::new",
        "kit_api::PostgresAccountPrincipalResolver::new(\"web\")",
        "kit_billing::PostgresEntitlementChecker::new()",
        "kit_admin::ALL_ADMIN_PERMISSIONS",
        "kit_admin::admin_navigation_for(actor, kit_admin::DEFAULT_ROUTE_PREFIX)",
        "register_broadcast_channels",
        "\"/broadcasting/auth\"",
        "kit_flags::register_api_routes(route);",
        "kit_admin::register_admin_routes(route);",
        "kit_oauth::build_keyring_from_env",
        "OAUTH_ALLOWED_REDIRECT_ORIGINS",
        "MCP_ALLOWED_ORIGINS",
        "MCP_MAX_BODY_BYTES",
    ] {
        assert!(
            modules_reg.contains(needle),
            "registered.rs missing `{needle}`:\n{modules_reg}"
        );
    }
    assert!(
        !modules_reg.contains("InMemoryRateLimiter"),
        "generated app must use PostgresRateLimiter:\n{modules_reg}"
    );

    let status = stdout_json(&run_cli(&[
        "status",
        "--app",
        app_dir.to_str().unwrap(),
        "--json",
    ]));
    assert_eq!(status["managedFilesClean"], true);

    cargo_check_all_targets(&app_dir.join("Cargo.toml"), &target_dir, "full-phase2-app");
}

#[test]
fn smoke_5_incremental_add_phase2_modules() {
    let root = workspace_root();
    let target_dir = shared_target_dir(&root);
    let tmp = tempfile::tempdir().expect("tempdir");
    let app_dir = tmp.path().join("incremental-phase2-app");
    let app = app_dir.to_str().unwrap();

    let json = stdout_json(&run_cli(&[
        "new",
        app,
        "--name",
        "Incremental Phase 2",
        "--account-mode",
        "both",
        "--modules",
        "auth,tenancy",
        "--mail-driver",
        "log",
        "--kit-path",
        root.to_str().unwrap(),
        "--json",
    ]));
    assert_eq!(json["ok"], true);

    // Dependency enforcement before the prerequisite modules exist.
    let err = stderr_json(&run_cli(&[
        "add", "mcp", "--app", app, "--json",
    ]));
    assert_eq!(err["error"]["code"], "MissingDependencies");
    assert_eq!(err["error"]["missing"], serde_json::json!(["api"]));
    let err = stderr_json(&run_cli(&[
        "add", "privacy", "--app", app, "--json",
    ]));
    assert_eq!(err["error"]["code"], "MissingDependencies");
    assert_eq!(err["error"]["missing"], serde_json::json!(["storage"]));
    let err = stderr_json(&run_cli(&[
        "add", "admin", "--app", app, "--json",
    ]));
    assert_eq!(err["error"]["code"], "MissingDependencies");
    assert_eq!(err["error"]["missing"], serde_json::json!(["flags"]));

    let billing = stdout_json(&run_cli(&[
        "add",
        "billing",
        "--app",
        app,
        "--billing-providers",
        "polar,woovi",
        "--json",
    ]));
    assert_eq!(billing["ok"], true);
    let billing_cargo = fs::read_to_string(app_dir.join("Cargo.toml")).unwrap();
    assert!(billing_cargo.contains("kit-billing-polar"), "{billing_cargo}");
    assert!(billing_cargo.contains("kit-billing-woovi"), "{billing_cargo}");
    assert!(!billing_cargo.contains("kit-billing-stripe"), "{billing_cargo}");
    assert!(!billing_cargo.contains("kit-billing-abacatepay"), "{billing_cargo}");

    for module in [
        "storage",
        "privacy",
        "notifications",
        "oauth",
        "api",
        "mcp",
        "flags",
    ] {
        let plan = stdout_json(&run_cli(&["add", module, "--app", app, "--json"]));
        assert_eq!(plan["ok"], true, "adding {module}: {plan}");
    }
    // `admin` backfills only its own DTOs, so it is conflict-free after `flags`.
    let admin = stdout_json(&run_cli(&["add", "admin", "--app", app, "--json"]));
    assert_eq!(admin["ok"], true, "adding admin: {admin}");
    let admin_files: Vec<&str> = admin["filesToCreate"]
        .as_array()
        .unwrap()
        .iter()
        .map(|value| value.as_str().unwrap())
        .collect();
    assert!(admin_files.contains(&"resources/js/types/generated/admin.ts"));
    assert!(admin_files.contains(&"resources/js/types/generated/AdminAccountDto.ts"));
    assert!(!admin_files.contains(&"resources/js/types/generated/FeatureFlagDto.ts"));

    let status = stdout_json(&run_cli(&["status", "--app", app, "--json"]));
    assert_eq!(status["managedFilesClean"], true);
    assert_eq!(
        status["installedModules"],
        serde_json::json!([
            "admin",
            "api",
            "auth",
            "billing",
            "flags",
            "mcp",
            "notifications",
            "oauth",
            "privacy",
            "storage",
            "tenancy"
        ])
    );

    let modules_reg =
        fs::read_to_string(app_dir.join(MODULES_REGISTERED_RS)).expect("read modules/registered");
    assert!(modules_reg.contains("kit_admin::AdminServiceProvider::new()"));
    assert!(modules_reg.contains("kit_admin::admin_navigation_for"));
    assert!(modules_reg.contains("kit_billing_polar::PolarConfig::new"));
    assert!(modules_reg.contains("kit_billing_woovi::WooviConfig::new"));
    assert!(!modules_reg.contains("Provisioning"));

    cargo_check_all_targets(&app_dir.join("Cargo.toml"), &target_dir, "incremental-phase2-app");
}
