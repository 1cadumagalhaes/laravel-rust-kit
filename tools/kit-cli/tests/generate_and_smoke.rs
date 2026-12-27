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

    // Brazilian Portuguese ships with the shell and reaches the runtime image.
    let pt_br = fs::read_to_string(app_dir.join("lang/pt_BR.json"))
        .expect("read lang/pt_BR.json");
    assert!(
        pt_br.contains("\"Appearance preferences updated.\""),
        "lang/pt_BR.json must translate the auth statuses: {pt_br}"
    );
    let dockerfile = fs::read_to_string(app_dir.join("Dockerfile")).expect("read Dockerfile");
    assert!(
        dockerfile.contains("COPY lang ./lang"),
        "Dockerfile must copy lang/ into the runtime image: {dockerfile}"
    );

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

const ALL_PAGE_PATHS: &[&str] = &[
    "Admin/Accounts",
    "Admin/Audit",
    "Admin/Billing",
    "Admin/Dashboard",
    "Admin/Flags",
    "Admin/Jobs",
    "Admin/Leads",
    "Admin/Mail",
    "Admin/UserDetail",
    "Admin/Users",
    "Analytics/Index",
    "Auth/ForgotPassword",
    "Auth/Login",
    "Auth/MagicLink",
    "Auth/MagicLinkConfirm",
    "Auth/MfaChallenge",
    "Auth/Register",
    "Auth/ResetPassword",
    "Auth/VerifyEmail",
    "Billing/Overview",
    "Billing/Payments",
    "Billing/Plans",
    "Billing/Subscription",
    "Chat/Index",
    "Dashboard",
    "Error",
    "Notifications/Index",
    "Notifications/Preferences",
    "Onboarding/Index",
    "Organizations/Invitations",
    "Organizations/Members",
    "Organizations/Settings",
    "Projects/Index",
    "Public/Checkout",
    "Public/Contact",
    "Public/Privacy",
    "Public/Status",
    "Public/Terms",
    "Settings/ApiKeys",
    "Settings/Appearance",
    "Settings/Connections",
    "Settings/Privacy",
    "Settings/Profile",
    "Settings/Security",
    "Storage/Index",
    "Welcome",
];

fn collect_app_files(root: &Path, dir: &Path, out: &mut Vec<String>) {
    let mut entries: Vec<_> = fs::read_dir(dir)
        .unwrap_or_else(|err| panic!("failed to read {}: {err}", dir.display()))
        .map(|entry| entry.expect("directory entry"))
        .collect();
    entries.sort_by_key(|entry| entry.path());
    for entry in entries {
        let path = entry.path();
        let rel = path
            .strip_prefix(root)
            .expect("path under app root")
            .to_string_lossy()
            .replace('\\', "/");
        if path.is_dir() {
            let skip = rel == "target"
                || rel.starts_with("target/")
                || rel == "node_modules"
                || rel.starts_with("node_modules/")
                || rel == "public/build"
                || rel.starts_with("public/build/");
            if skip {
                continue;
            }
            collect_app_files(root, &path, out);
        } else {
            out.push(rel);
        }
    }
}

fn package_name_matches_token(name: &str, token: &str) -> bool {
    // Match package-name word components so `@vue/reactivity` does not trip
    // the `react` token while `react-dom`, `@types/react`, and `@vue/shared`
    // still match their ecosystems.
    if name == token
        || name.starts_with(&format!("{token}/"))
        || name.starts_with(&format!("{token}-"))
    {
        return true;
    }
    for component in name.split(['/', '-']) {
        let trimmed = component.trim_start_matches('@');
        let without_digits = trimmed.trim_end_matches(|ch: char| ch.is_ascii_digit());
        if trimmed == token || without_digits == token {
            return true;
        }
    }
    false
}

fn strip_override_version_suffix(spec: &str) -> &str {
    // Preserve a leading scope `@` (e.g. `@vue/shared@3.5.0` -> `@vue/shared`),
    // while stripping version selectors from unscoped names (`react@^19` -> `react`).
    let search_from = usize::from(spec.starts_with('@'));
    spec[search_from..]
        .find('@')
        .map_or(spec, |idx| &spec[..search_from + idx])
}

fn collect_override_dependency_names(
    map: &serde_json::Map<String, Value>,
    out: &mut Vec<String>,
) {
    for (key, value) in map {
        if key != "." {
            out.push(strip_override_version_suffix(key).to_owned());
        }
        if let Some(nested) = value.as_object() {
            collect_override_dependency_names(nested, out);
        }
    }
}

fn package_json_dependency_names(package_json: &Value) -> Vec<String> {
    let mut names = Vec::new();
    for section in [
        "dependencies",
        "devDependencies",
        "peerDependencies",
        "optionalDependencies",
    ] {
        if let Some(map) = package_json.get(section).and_then(Value::as_object) {
            names.extend(map.keys().cloned());
        }
    }
    // `overrides` nests arbitrary depth, and npm allows `pkg@range` keys and
    // `.` self-entries whose values are themselves override maps.
    if let Some(map) = package_json.get("overrides").and_then(Value::as_object) {
        collect_override_dependency_names(map, &mut names);
    }
    names
}

fn package_lock_names(lock_json: &Value) -> Vec<String> {
    let mut names = Vec::new();
    if let Some(packages) = lock_json.get("packages").and_then(Value::as_object) {
        for (key, entry) in packages {
            if !key.is_empty() {
                names.push(key.rsplit("node_modules/").next().unwrap_or(key).to_owned());
            }
            // Resolution entries also carry peer/optional edges that never appear
            // as their own `packages` keys when they are unmet or dev-only.
            for section in ["dependencies", "peerDependencies", "optionalDependencies"] {
                if let Some(map) = entry.get(section).and_then(Value::as_object) {
                    names.extend(map.keys().cloned());
                }
            }
        }
    }
    if let Some(dependencies) = lock_json.get("dependencies").and_then(Value::as_object) {
        names.extend(dependencies.keys().cloned());
    }
    names
}

fn assert_dependencies_avoid(
    label: &str,
    source: &str,
    names: &[String],
    forbidden: &[&str],
) {
    for name in names {
        for token in forbidden {
            assert!(
                !package_name_matches_token(name, token),
                "{label}: {source} contains forbidden `{token}` package `{name}`"
            );
        }
    }
}

#[test]
fn package_json_dependency_names_walks_nested_overrides() {
    let package_json: Value = serde_json::json!({
        "dependencies": { "vue": "^3.5.0" },
        "devDependencies": { "vite": "^7.0.0" },
        "peerDependencies": { "laravel-vite-plugin": "^1.0.0" },
        "optionalDependencies": { "fsevents": "^2.3.0" },
        "overrides": {
            "react@^19.0.0": "19.0.0",
            "@vue/shared@3.5.0": "3.5.0",
            "foo": {
                ".": { "nested@1.2.3": "1.2.3" },
                "bar": {
                    ".": "2.0.0",
                    "@vue/reactivity@3.5.0": "3.5.0",
                    "baz": { "qux@0.1.0": "0.1.0" }
                }
            }
        }
    });
    let names = package_json_dependency_names(&package_json);

    for expected in [
        "vue",
        "vite",
        "laravel-vite-plugin",
        "fsevents",
        "react",
        "@vue/shared",
        "foo",
        "bar",
        "@vue/reactivity",
        "baz",
        "qux",
        "nested",
    ] {
        assert!(
            names.iter().any(|name| name == expected),
            "missing `{expected}` in {names:?}"
        );
    }
    assert!(
        !names.iter().any(|name| name == "."),
        "`.` override keys must not become dependency names: {names:?}"
    );
    assert!(
        !names.iter().any(|name| name.contains('^')),
        "override keys must lose their version range: {names:?}"
    );
    for raw in [
        "react@^19.0.0",
        "@vue/shared@3.5.0",
        "@vue/reactivity@3.5.0",
        "nested@1.2.3",
        "qux@0.1.0",
    ] {
        assert!(
            !names.iter().any(|name| name == raw),
            "versioned override key `{raw}` must be stripped: {names:?}"
        );
    }

    // `@vue/reactivity` shares the `react` prefix but is a different package.
    assert!(names.iter().any(|name| package_name_matches_token(name, "react")));
    assert!(!package_name_matches_token("@vue/reactivity", "react"));
    assert!(!package_name_matches_token("@vue/shared", "react"));

    let caught = std::panic::catch_unwind(|| {
        assert_dependencies_avoid("nested-override", "package.json", &names, &["react"]);
    });
    assert!(
        caught.is_err(),
        "assert_dependencies_avoid must flag the nested `react` override: {names:?}"
    );
}

fn assert_package_slug(app_dir: &Path, expected_slug: &str) {
    let package_json: Value = serde_json::from_str(
        &fs::read_to_string(app_dir.join("package.json")).expect("read package.json"),
    )
    .expect("parse package.json");
    assert_eq!(package_json["name"], expected_slug);
    let lock_json: Value = serde_json::from_str(
        &fs::read_to_string(app_dir.join("package-lock.json")).expect("read package-lock.json"),
    )
    .expect("parse package-lock.json");
    assert_eq!(lock_json["name"], expected_slug);
    assert_eq!(lock_json["packages"][""]["name"], expected_slug);
}

fn assert_pages_present(app_dir: &Path, frontend: &str) {
    let ext = match frontend {
        "vue" => "vue",
        "react" => "tsx",
        "svelte" => "svelte",
        other => panic!("unexpected frontend `{other}`"),
    };
    for page in ALL_PAGE_PATHS {
        let path = app_dir.join(format!("resources/js/pages/{page}.{ext}"));
        assert!(
            path.is_file(),
            "{frontend}: missing page {}",
            path.display()
        );
    }
    let mut files = Vec::new();
    collect_app_files(app_dir, app_dir, &mut files);
    let page_files: Vec<&String> = files
        .iter()
        .filter(|rel| rel.starts_with("resources/js/pages/"))
        .collect();
    assert_eq!(
        page_files.len(),
        ALL_PAGE_PATHS.len(),
        "{frontend}: expected exactly {} page files, got {page_files:?}",
        ALL_PAGE_PATHS.len()
    );
    let suffix = format!(".{ext}");
    for rel in page_files {
        assert!(
            rel.ends_with(&suffix),
            "{frontend}: page with wrong extension: {rel}"
        );
    }
}

fn assert_chat_contract(app_dir: &Path, frontend: &str) {
    let ext = match frontend {
        "vue" => "vue",
        "react" => "tsx",
        "svelte" => "svelte",
        other => panic!("unexpected frontend `{other}`"),
    };
    assert!(
        ALL_PAGE_PATHS.contains(&"Chat/Index"),
        "ALL_PAGE_PATHS must list Chat/Index"
    );
    let page = format!("resources/js/pages/Chat/Index.{ext}");
    assert!(
        app_dir.join(&page).is_file(),
        "{frontend}: missing `{page}`"
    );

    let package_json: Value = serde_json::from_str(
        &fs::read_to_string(app_dir.join("package.json")).expect("read package.json"),
    )
    .expect("parse package.json");
    let echarts = package_json["dependencies"]["echarts"]
        .as_str()
        .unwrap_or_else(|| {
            panic!("{frontend}: package.json must depend on echarts: {package_json}")
        });
    assert!(
        echarts.starts_with("^6."),
        "{frontend}: echarts must pin ^6.x, got `{echarts}`"
    );
    let lock_json: Value = serde_json::from_str(
        &fs::read_to_string(app_dir.join("package-lock.json")).expect("read package-lock.json"),
    )
    .expect("parse package-lock.json");
    assert!(
        package_lock_names(&lock_json)
            .iter()
            .any(|name| name == "echarts"),
        "{frontend}: package-lock.json must lock echarts"
    );

    // The Rust shell is shared by all three frontends, so chat must be wired
    // unconditionally instead of behind a `FRONTEND == "vue"` gate.
    for (rel, needle) in [
        (
            "src/modules/product.rs",
            "providers.add(crate::modules::chat::ChatServiceProvider);",
        ),
        (
            "src/routes/web.rs",
            "crate::modules::chat::register_web_routes(route);",
        ),
    ] {
        let source = fs::read_to_string(app_dir.join(rel))
            .unwrap_or_else(|err| panic!("{frontend}: read {rel}: {err}"));
        assert!(
            source.contains(needle),
            "{frontend}: {rel} must contain `{needle}`: {source}"
        );
        assert!(
            !source.contains("FRONTEND == \"vue\""),
            "{frontend}: {rel} must not gate chat on `FRONTEND == \"vue\"`: {source}"
        );
    }
    let chat_module = fs::read_to_string(app_dir.join("src/modules/chat.rs"))
        .expect("read src/modules/chat.rs");
    for needle in [
        "pub const COMPONENT_INDEX: &str = \"Chat/Index\";",
        "pub const ROUTE_PREFIX: &str = \"/chat\";",
        "pub fn register_web_routes",
    ] {
        assert!(
            chat_module.contains(needle),
            "{frontend}: src/modules/chat.rs must contain `{needle}`"
        );
    }

    // `FRONTEND` stays behind as product metadata on every shell.
    let kit_config =
        fs::read_to_string(app_dir.join("src/config/kit.rs")).expect("read src/config/kit.rs");
    let expected = format!("pub const FRONTEND: &str = \"{frontend}\";");
    assert!(
        kit_config.contains(&expected),
        "{frontend}: src/config/kit.rs must keep `{expected}`: {kit_config}"
    );
}

fn assert_no_cross_frontend_contamination(app_dir: &Path, frontend: &str) {
    let mut files = Vec::new();
    collect_app_files(app_dir, app_dir, &mut files);

    let forbidden_extensions: &[&str] = match frontend {
        "react" => &[".vue", ".svelte"],
        "svelte" => &[".vue", ".tsx"],
        "vue" => &[".tsx", ".svelte"],
        other => panic!("unexpected frontend `{other}`"),
    };
    for file in &files {
        for ext in forbidden_extensions {
            assert!(
                !file.ends_with(ext),
                "{frontend}: cross-frontend file `{file}`"
            );
        }
    }

    let package_json: Value = serde_json::from_str(
        &fs::read_to_string(app_dir.join("package.json")).expect("read package.json"),
    )
    .expect("parse package.json");
    let lock_json: Value = serde_json::from_str(
        &fs::read_to_string(app_dir.join("package-lock.json")).expect("read package-lock.json"),
    )
    .expect("parse package-lock.json");

    let forbidden_dependencies: &[&str] = match frontend {
        "react" => &["vue", "reka-ui", "svelte", "bits-ui"],
        "svelte" => &["vue", "reka-ui", "react", "@radix-ui"],
        "vue" => &["react", "@radix-ui", "svelte", "bits-ui"],
        other => panic!("unexpected frontend `{other}`"),
    };
    assert_dependencies_avoid(
        frontend,
        "package.json",
        &package_json_dependency_names(&package_json),
        forbidden_dependencies,
    );
    assert_dependencies_avoid(
        frontend,
        "package-lock.json",
        &package_lock_names(&lock_json),
        forbidden_dependencies,
    );

    let app_html = fs::read_to_string(app_dir.join("resources/views/app.html"))
        .expect("read resources/views/app.html");
    match frontend {
        "react" => assert!(
            app_html.contains("resources/js/app.tsx"),
            "react app.html must reference resources/js/app.tsx: {app_html}"
        ),
        "vue" | "svelte" => assert!(
            app_html.contains("resources/js/app.ts"),
            "{frontend} app.html must reference resources/js/app.ts: {app_html}"
        ),
        other => panic!("unexpected frontend `{other}`"),
    }
    // React Fast Refresh is the only frontend that needs the dev preamble.
    if frontend == "react" {
        assert!(
            app_html.contains("vite_react_refresh()"),
            "react app.html must call vite_react_refresh(): {app_html}"
        );
    } else {
        assert!(
            !app_html.contains("vite_react_refresh()"),
            "{frontend} app.html must not call vite_react_refresh(): {app_html}"
        );
    }

    // Debug-only CSP nonce keeps the Vite dev / Fast Refresh inline scripts alive
    // without loosening production's `script-src 'self'`.
    let security_headers =
        fs::read_to_string(app_dir.join("src/http/middleware/security_headers.rs"))
            .expect("read src/http/middleware/security_headers.rs");
    let script_src_start = security_headers
        .find("let script_src = if is_debug {")
        .unwrap_or_else(|| {
            panic!(
                "{frontend}: security_headers.rs must declare `let script_src = if is_debug {{`: \
                 {security_headers}"
            )
        });
    let style_src_start = script_src_start
        + security_headers[script_src_start..]
            .find("let style_src")
            .unwrap_or_else(|| {
                panic!(
                    "{frontend}: `let style_src` must follow `let script_src`: {security_headers}"
                )
            });
    let script_src_block = &security_headers[script_src_start..style_src_start];
    let mut branches = script_src_block.splitn(3, "} else {");
    let debug_branch = branches.next().expect("script_src debug branch");
    let prod_branch = branches.next().unwrap_or_else(|| {
        panic!(
            "{frontend}: `let script_src` must branch on `}} else {{`: {script_src_block}"
        )
    });
    assert!(
        branches.next().is_none(),
        "{frontend}: `let script_src` must contain exactly one `}} else {{`: {script_src_block}"
    );

    // Debug: generate the nonce, register it, then stamp it on the inline scripts.
    let random_pos = debug_branch
        .find("laravel::str::random(32)")
        .unwrap_or_else(|| {
            panic!("{frontend}: debug `script_src` must generate the nonce: {debug_branch}")
        });
    let use_nonce_pos = debug_branch
        .find("laravel::view::use_csp_nonce(&nonce)")
        .unwrap_or_else(|| {
            panic!("{frontend}: debug `script_src` must register the nonce: {debug_branch}")
        });
    let format_nonce_pos = debug_branch
        .find("'nonce-{nonce}'")
        .unwrap_or_else(|| {
            panic!("{frontend}: debug `script_src` must stamp the nonce: {debug_branch}")
        });
    assert!(
        random_pos < use_nonce_pos && use_nonce_pos < format_nonce_pos,
        "{frontend}: debug `script_src` must run random -> use_csp_nonce -> format: {debug_branch}"
    );

    // Production: `'self'` only, never a nonce and never `'unsafe-inline'`.
    assert!(
        prod_branch.contains("'self'"),
        "{frontend}: production `script_src` must allow `'self'`: {prod_branch}"
    );
    for needle in [
        "use_csp_nonce",
        "'nonce-",
        "'unsafe-inline'",
        "'unsafe-eval'",
        "127.0.0.1:5174",
    ] {
        assert!(
            !prod_branch.contains(needle),
            "{frontend}: production `script_src` must not contain `{needle}`: {prod_branch}"
        );
    }

    // Exactly one nonce call site, and it must run before the response is built.
    assert_eq!(
        security_headers
            .matches("laravel::view::use_csp_nonce(")
            .count(),
        1,
        "{frontend}: `use_csp_nonce` must be called exactly once: {security_headers}"
    );
    let use_nonce_pos = security_headers
        .find("laravel::view::use_csp_nonce(")
        .expect("use_csp_nonce position");
    let next_run_pos = security_headers
        .find("next.run(request)")
        .unwrap_or_else(|| panic!("{frontend}: security_headers.rs must call `next.run`: {security_headers}"));
    assert!(
        use_nonce_pos < next_run_pos,
        "{frontend}: `use_csp_nonce` must run before `next.run(request)`"
    );
    assert!(
        app_dir.join(".gitignore").is_file(),
        "{frontend}: missing .gitignore"
    );
    if frontend == "svelte" {
        assert!(
            app_dir.join("svelte.config.js").is_file(),
            "svelte: missing svelte.config.js"
        );
        let dockerfile = fs::read_to_string(app_dir.join("Dockerfile")).expect("read Dockerfile");
        assert!(
            dockerfile.contains("svelte.config.js"),
            "svelte: Dockerfile must copy svelte.config.js: {dockerfile}"
        );
    }
}

fn maybe_run_npm_check(app_dir: &Path, label: &str) {
    if std::env::var("KIT_CLI_RUN_NPM").as_deref() != Ok("1") {
        return;
    }
    let start = Instant::now();
    let ci = Command::new("npm")
        .args(["ci", "--no-audit", "--no-fund"])
        .current_dir(app_dir)
        .output()
        .expect("execute npm ci");
    assert!(
        ci.status.success(),
        "npm ci failed for {label}\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&ci.stdout),
        String::from_utf8_lossy(&ci.stderr)
    );
    let check = Command::new("npm")
        .args(["run", "check"])
        .current_dir(app_dir)
        .output()
        .expect("execute npm run check");
    let elapsed = start.elapsed();
    eprintln!(
        "[smoke] npm ci + npm run check ({label}) finished in {:.2}s (status={})",
        elapsed.as_secs_f64(),
        check.status
    );
    assert!(
        check.status.success(),
        "npm run check failed for {label}\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&check.stdout),
        String::from_utf8_lossy(&check.stderr)
    );
}

#[test]
fn smoke_6_matrix_lean_all_three_frontends() {
    let root = workspace_root();
    let target_dir = shared_target_dir(&root);
    let tmp = tempfile::tempdir().expect("tempdir");

    for frontend in ["vue", "react", "svelte"] {
        let ext = match frontend {
            "vue" => "vue",
            "react" => "tsx",
            _ => "svelte",
        };

        // 1. Personal-only lean app: auth only, log mail.
        let personal_name = format!("lean-{frontend}-personal");
        let personal_dir = tmp.path().join(&personal_name);
        let personal_json = stdout_json(&run_cli(&[
            "new",
            personal_dir.to_str().unwrap(),
            "--name",
            &personal_name,
            "--frontend",
            frontend,
            "--account-mode",
            "personal",
            "--modules",
            "auth",
            "--mail-driver",
            "log",
            "--kit-path",
            root.to_str().unwrap(),
            "--json",
        ]));
        assert_eq!(personal_json["ok"], true);
        assert_eq!(personal_json["frontend"], frontend);
        assert_eq!(personal_json["accountMode"], "personal_only");
        assert_eq!(personal_json["appSlug"], personal_name);

        assert!(personal_dir
            .join(format!("resources/js/pages/Auth/Login.{ext}"))
            .is_file());
        assert!(personal_dir
            .join(format!("resources/js/pages/Settings/Security.{ext}"))
            .is_file());
        assert!(personal_dir.join("resources/js/types/auth.ts").is_file());
        assert!(personal_dir
            .join("resources/js/types/generated/auth.ts")
            .is_file());
        assert!(personal_dir
            .join("resources/js/types/generated/LoginPageProps.ts")
            .is_file());

        let omitted_pages = vec![
            format!("resources/js/pages/Organizations/Members.{ext}"),
            format!("resources/js/pages/Billing/Overview.{ext}"),
            format!("resources/js/pages/Storage/Index.{ext}"),
            format!("resources/js/pages/Notifications/Index.{ext}"),
            format!("resources/js/pages/Settings/Privacy.{ext}"),
            format!("resources/js/pages/Settings/Connections.{ext}"),
            format!("resources/js/pages/Settings/ApiKeys.{ext}"),
            format!("resources/js/pages/Admin/Dashboard.{ext}"),
        ];
        for rel in &omitted_pages {
            assert!(
                !personal_dir.join(rel).exists(),
                "{personal_name}: expected `{rel}` to be absent"
            );
        }
        for rel in [
            "resources/js/types/tenancy.ts",
            "resources/js/types/billing.ts",
            "resources/js/types/storage.ts",
            "resources/js/types/privacy.ts",
            "resources/js/types/notifications.ts",
            "resources/js/types/oauth.ts",
            "resources/js/types/api.ts",
            "resources/js/types/flags.ts",
            "resources/js/types/admin.ts",
            "resources/js/types/generated/tenancy.ts",
            "resources/js/types/generated/BillingIntervalDto.ts",
            "resources/js/types/generated/StorageObjectDto.ts",
            "resources/js/types/generated/FeatureFlagDto.ts",
            "resources/js/types/generated/AccountSettingsPageProps.ts",
        ] {
            assert!(
                !personal_dir.join(rel).exists(),
                "{personal_name}: expected `{rel}` to be absent"
            );
        }
        assert_no_cross_frontend_contamination(&personal_dir, frontend);
        assert_chat_contract(&personal_dir, frontend);
        assert_package_slug(&personal_dir, &personal_name);
        let status = stdout_json(&run_cli(&[
            "status",
            "--app",
            personal_dir.to_str().unwrap(),
            "--json",
        ]));
        assert_eq!(status["managedFilesClean"], true);
        assert_eq!(status["frontend"], frontend);
        assert_eq!(status["accountMode"], "personal_only");
        assert_eq!(status["installedModules"], serde_json::json!(["auth"]));
        cargo_check_all_targets(
            &personal_dir.join("Cargo.toml"),
            &target_dir,
            &personal_name,
        );
        maybe_run_npm_check(&personal_dir, &personal_name);

        // 2. Organizations-only app: auth + tenancy, Organizations pages present.
        let orgs_name = format!("lean-{frontend}-orgs");
        let orgs_dir = tmp.path().join(&orgs_name);
        let orgs_json = stdout_json(&run_cli(&[
            "new",
            orgs_dir.to_str().unwrap(),
            "--name",
            &orgs_name,
            "--frontend",
            frontend,
            "--account-mode",
            "organizations",
            "--modules",
            "auth,tenancy",
            "--mail-driver",
            "log",
            "--kit-path",
            root.to_str().unwrap(),
            "--json",
        ]));
        assert_eq!(orgs_json["ok"], true);
        assert_eq!(orgs_json["frontend"], frontend);
        assert_eq!(orgs_json["accountMode"], "organizations_only");
        assert_eq!(orgs_json["appSlug"], orgs_name);
        for page in ["Invitations", "Members", "Settings"] {
            assert!(
                orgs_dir
                    .join(format!("resources/js/pages/Organizations/{page}.{ext}"))
                    .is_file(),
                "{orgs_name}: missing Organizations/{page}.{ext}"
            );
        }
        assert!(orgs_dir.join("resources/js/types/tenancy.ts").is_file());
        assert!(orgs_dir
            .join("resources/js/types/generated/tenancy.ts")
            .is_file());
        assert!(orgs_dir
            .join("resources/js/types/generated/AccountSettingsPageProps.ts")
            .is_file());
        let omitted_org_pages = vec![
            format!("resources/js/pages/Billing/Overview.{ext}"),
            format!("resources/js/pages/Storage/Index.{ext}"),
            format!("resources/js/pages/Notifications/Index.{ext}"),
            format!("resources/js/pages/Settings/Privacy.{ext}"),
            format!("resources/js/pages/Settings/Connections.{ext}"),
            format!("resources/js/pages/Settings/ApiKeys.{ext}"),
            format!("resources/js/pages/Admin/Dashboard.{ext}"),
        ];
        for rel in &omitted_org_pages {
            assert!(
                !orgs_dir.join(rel).exists(),
                "{orgs_name}: expected `{rel}` to be absent"
            );
        }
        for rel in [
            "resources/js/types/billing.ts",
            "resources/js/types/storage.ts",
            "resources/js/types/flags.ts",
            "resources/js/types/admin.ts",
            "resources/js/types/generated/BillingIntervalDto.ts",
            "resources/js/types/generated/StorageObjectDto.ts",
            "resources/js/types/generated/FeatureFlagDto.ts",
        ] {
            assert!(
                !orgs_dir.join(rel).exists(),
                "{orgs_name}: expected `{rel}` to be absent"
            );
        }
        assert_no_cross_frontend_contamination(&orgs_dir, frontend);
        assert_chat_contract(&orgs_dir, frontend);
        assert_package_slug(&orgs_dir, &orgs_name);
        let orgs_status = stdout_json(&run_cli(&[
            "status",
            "--app",
            orgs_dir.to_str().unwrap(),
            "--json",
        ]));
        assert_eq!(orgs_status["managedFilesClean"], true);
        assert_eq!(orgs_status["frontend"], frontend);
        assert_eq!(orgs_status["accountMode"], "organizations_only");
        assert_eq!(
            orgs_status["installedModules"],
            serde_json::json!(["auth", "tenancy"])
        );
        cargo_check_all_targets(&orgs_dir.join("Cargo.toml"), &target_dir, &orgs_name);
        maybe_run_npm_check(&orgs_dir, &orgs_name);
    }
}

#[test]
fn smoke_7_matrix_incremental_add_all_three_frontends() {
    let root = workspace_root();
    let target_dir = shared_target_dir(&root);
    let tmp = tempfile::tempdir().expect("tempdir");

    for frontend in ["vue", "react", "svelte"] {
        let app_name = format!("incremental-{frontend}");
        let app_dir = tmp.path().join(&app_name);
        let app = app_dir.to_str().unwrap();

        let json = stdout_json(&run_cli(&[
            "new",
            app,
            "--name",
            &app_name,
            "--frontend",
            frontend,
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
        assert_eq!(json["ok"], true, "{frontend}: new failed: {json}");

        let custom_files: &[(&str, &str)] = &[
            ("src/modules/mod.rs", "\n// CUSTOM_MARKER: modules/mod.rs\n"),
            (
                "src/modules/product.rs",
                "\n// CUSTOM_MARKER: modules/product.rs\n",
            ),
            ("src/policies/mod.rs", "\n// CUSTOM_MARKER: policies/mod.rs\n"),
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
            let mut content = fs::read_to_string(&path)
                .unwrap_or_else(|err| panic!("{frontend}: read {rel}: {err}"));
            content.push_str(marker);
            let bytes = content.into_bytes();
            fs::write(&path, &bytes).expect("write customized file");
            before.push((*rel, bytes.clone(), sha256_hex(&bytes)));
        }

        let err = stderr_json(&run_cli(&["add", "admin", "--app", app, "--json"]));
        assert_eq!(
            err["error"]["code"], "MissingDependencies",
            "{frontend}: admin before flags: {err}"
        );
        assert_eq!(err["error"]["missing"], serde_json::json!(["flags"]));

        let tenancy = stdout_json(&run_cli(&["add", "tenancy", "--app", app, "--json"]));
        assert_eq!(tenancy["ok"], true, "{frontend}: add tenancy: {tenancy}");
        let billing = stdout_json(&run_cli(&[
            "add",
            "billing",
            "--app",
            app,
            "--billing-providers",
            "stripe,woovi",
            "--json",
        ]));
        assert_eq!(billing["ok"], true, "{frontend}: add billing: {billing}");
        for module in [
            "storage",
            "privacy",
            "notifications",
            "oauth",
            "api",
            "mcp",
            "flags",
            "admin",
        ] {
            let plan = stdout_json(&run_cli(&["add", module, "--app", app, "--json"]));
            assert_eq!(plan["ok"], true, "{frontend}: add {module}: {plan}");
        }

        for (rel, expected_bytes, expected_sha) in &before {
            let actual_bytes = fs::read(app_dir.join(rel))
                .unwrap_or_else(|err| panic!("{frontend}: read {rel} after adds: {err}"));
            let actual_sha = sha256_hex(&actual_bytes);
            assert_eq!(
                &actual_bytes, expected_bytes,
                "{frontend}: customized {rel} bytes changed"
            );
            assert_eq!(
                &actual_sha, expected_sha,
                "{frontend}: customized {rel} SHA-256 changed"
            );
        }

        assert_no_cross_frontend_contamination(&app_dir, frontend);
        assert_pages_present(&app_dir, frontend);
        assert_chat_contract(&app_dir, frontend);
        assert_package_slug(&app_dir, &app_name);

        let status = stdout_json(&run_cli(&["status", "--app", app, "--json"]));
        assert_eq!(status["managedFilesClean"], true);
        assert_eq!(status["frontend"], frontend);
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
        cargo_check_all_targets(&app_dir.join("Cargo.toml"), &target_dir, &app_name);
        maybe_run_npm_check(&app_dir, &app_name);
    }
}

#[test]
fn smoke_8_matrix_full_saas_all_three_frontends() {
    let root = workspace_root();
    let target_dir = shared_target_dir(&root);
    let tmp = tempfile::tempdir().expect("tempdir");

    for frontend in ["vue", "react", "svelte"] {
        let app_name = format!("full-saas-{frontend}");
        let app_dir = tmp.path().join(&app_name);
        let app = app_dir.to_str().unwrap();

        let json = stdout_json(&run_cli(&[
            "new",
            app,
            "--name",
            &app_name,
            "--frontend",
            frontend,
            "--account-mode",
            "both",
            "--modules",
            "admin,api,auth,billing,flags,mcp,notifications,oauth,privacy,storage,tenancy",
            "--billing-providers",
            "stripe,abacate_pay,polar,woovi",
            "--mail-driver",
            "smtp",
            "--kit-path",
            root.to_str().unwrap(),
            "--json",
        ]));
        assert_eq!(json["ok"], true, "{frontend}: new failed: {json}");
        assert_eq!(json["frontend"], frontend);
        assert_eq!(
            json["billingProviders"],
            serde_json::json!(["abacate_pay", "polar", "stripe", "woovi"])
        );

        assert_pages_present(&app_dir, frontend);
        assert_chat_contract(&app_dir, frontend);
        let generated_dir = app_dir.join("resources/js/types/generated");
        let mut generated_ts = 0usize;
        for entry in fs::read_dir(&generated_dir).expect("read generated types") {
            let path = entry.expect("generated entry").path();
            if path.extension().and_then(|ext| ext.to_str()) == Some("ts") {
                generated_ts += 1;
            }
        }
        // Every shell ships the same generated TS surface; 136 mirrors
        // `templates/*/resources/js/types/generated/*.ts`.
        assert_eq!(generated_ts, 136, "{frontend}: generated DTO count");
        for required in [
            "index.ts",
            "admin.ts",
            "api.ts",
            "auth.ts",
            "billing.ts",
            "flags.ts",
            "notifications.ts",
            "oauth.ts",
            "privacy.ts",
            "storage.ts",
            "tenancy.ts",
        ] {
            assert!(
                generated_dir.join(required).is_file(),
                "{frontend}: missing generated `{required}`"
            );
        }
        assert_no_cross_frontend_contamination(&app_dir, frontend);
        assert_package_slug(&app_dir, &app_name);

        let status = stdout_json(&run_cli(&["status", "--app", app, "--json"]));
        assert_eq!(status["managedFilesClean"], true);
        assert_eq!(status["frontend"], frontend);
        assert_eq!(status["accountMode"], "both");
        cargo_check_all_targets(&app_dir.join("Cargo.toml"), &target_dir, &app_name);
        maybe_run_npm_check(&app_dir, &app_name);
    }
}

#[test]
fn landing_opt_in_default_off_unchanged() {
    let root = workspace_root();
    let tmp = tempfile::tempdir().expect("tempdir");
    let app_dir = tmp.path().join("no-landing-app");
    let plan = stdout_json(&run_cli(&[
        "new",
        app_dir.to_str().unwrap(),
        "--name",
        "no-landing-app",
        "--frontend",
        "vue",
        "--account-mode",
        "both",
        "--modules",
        "auth",
        "--kit-path",
        root.to_str().unwrap(),
        "--json",
    ]));
    assert_eq!(plan["ok"], true);
    assert_eq!(plan["landing"], false);

    let manifest: Value =
        serde_json::from_str(&fs::read_to_string(app_dir.join(".kit/manifest.json")).unwrap())
            .expect("parse manifest");
    assert!(
        manifest.get("landing").is_none(),
        "default manifest must omit `landing`: {manifest}"
    );
    assert!(!app_dir.join("landing").exists());
    assert!(!app_dir.join("public/landing").exists());
    assert!(!app_dir.join("src/config/landing.rs").exists());
    assert!(!app_dir.join("docs/landing.md").exists());

    let pkg: Value =
        serde_json::from_str(&fs::read_to_string(app_dir.join("package.json")).unwrap())
            .expect("parse package.json");
    assert_eq!(pkg["scripts"]["build"], "vite build");
    assert!(pkg["scripts"].get("build:landing").is_none());
    assert!(pkg["scripts"].get("build:landing:showcase").is_none());

    let dockerfile = fs::read_to_string(app_dir.join("Dockerfile")).unwrap();
    assert!(!dockerfile.contains("COPY landing ./landing"));
    assert!(!dockerfile.contains("/app/public/landing"));

    let app_html = fs::read_to_string(app_dir.join("resources/views/app.html")).unwrap();
    assert!(app_html.contains("<html lang=\"en\">"));
    assert!(!app_html.contains("lp_root_attrs"));
    assert!(!app_html.contains("/landing/assets/theme.css"));
    assert!(!app_html.contains("/landing/assets/theme-init.js"));

    let welcome = fs::read_to_string(app_dir.join("src/http/handlers/welcome.rs")).unwrap();
    assert!(welcome.contains("inertia::render("));
    assert!(welcome.contains("\"Welcome\""));
    assert!(!welcome.contains("landing::landing_html"));

    let status = stdout_json(&run_cli(&[
        "status",
        "--app",
        app_dir.to_str().unwrap(),
        "--json",
    ]));
    assert_eq!(status["landing"], false);

    let doctor = stdout_json(&run_cli(&[
        "doctor",
        "--app",
        app_dir.to_str().unwrap(),
        "--json",
    ]));
    let checks = doctor["checks"].as_array().expect("doctor checks array");
    assert!(
        !checks.iter().any(|check| check["id"] == "landing_page"),
        "doctor must omit landing_page check when landing is disabled"
    );
}

#[test]
fn landing_opt_in_all_three_frontends() {
    let root = workspace_root();
    let target_dir = shared_target_dir(&root);
    let examples_root = root.join("target/landing-examples");
    fs::create_dir_all(&examples_root).expect("create target/landing-examples");

    for frontend in ["vue", "react", "svelte"] {
        let app_name = format!("landing-{frontend}");
        let app_dir = examples_root.join(&app_name);
        if app_dir.exists() {
            fs::remove_dir_all(&app_dir).expect("remove previous landing example");
        }

        let app_arg = app_dir.to_str().unwrap();
        let plan = stdout_json(&run_cli(&[
            "new",
            app_arg,
            "--name",
            &app_name,
            "--frontend",
            frontend,
            "--account-mode",
            "both",
            "--modules",
            "auth,tenancy",
            "--landing",
            "--kit-path",
            root.to_str().unwrap(),
            "--json",
        ]));
        assert_eq!(plan["ok"], true);
        assert_eq!(plan["frontend"], frontend);
        assert_eq!(plan["landing"], true);

        let manifest: Value =
            serde_json::from_str(&fs::read_to_string(app_dir.join(".kit/manifest.json")).unwrap())
                .expect("parse manifest");
        assert_eq!(manifest["landing"], true);

        // Standalone landing sources embedded with no Node execution during generation.
        for rel in [
            "landing/build.mjs",
            "landing/content.default.mjs",
            "landing/lib/html.mjs",
            "landing/lib/render.mjs",
            "landing/lib/showcase.mjs",
            "landing/lib/validate.mjs",
            "landing/src/favicon.svg",
            "landing/src/landing.css",
            "landing/src/landing.js",
            "landing/src/showcase.css",
            "landing/src/showcase.js",
            "landing/src/theme-init.js",
            "landing/src/theme.css",
            "landing/types.d.ts",
            "landing/README.md",
            "docs/landing.md",
        ] {
            assert!(
                app_dir.join(rel).is_file(),
                "{frontend}: missing `{rel}`"
            );
        }
        assert!(
            !app_dir.join("public/landing").exists(),
            "{frontend}: kit new must not run Node or pre-emit public/landing"
        );
        assert!(
            !app_dir.join("landing/originals").exists(),
            "{frontend}: kit new must exclude landing/originals"
        );
        assert!(
            !app_dir.join("landing/landing.test.mjs").exists(),
            "{frontend}: kit new must exclude landing/landing.test.mjs"
        );

        let pkg: Value =
            serde_json::from_str(&fs::read_to_string(app_dir.join("package.json")).unwrap())
                .expect("parse package.json");
        assert_eq!(
            pkg["scripts"]["build:landing"],
            "node landing/build.mjs public/landing --asset-base /landing/"
        );
        assert_eq!(
            pkg["scripts"]["build:landing:showcase"],
            "node landing/build.mjs public/landing --asset-base /landing/ --showcase"
        );
        assert_eq!(pkg["scripts"]["build"], "npm run build:landing && vite build");

        let dockerfile = fs::read_to_string(app_dir.join("Dockerfile")).unwrap();
        let copy_landing_pos = dockerfile
            .find("COPY landing ./landing")
            .expect("Dockerfile copies landing/");
        let run_build_pos = dockerfile
            .find("RUN npm run build")
            .expect("Dockerfile runs npm run build");
        assert!(copy_landing_pos < run_build_pos);
        assert!(dockerfile.contains("COPY --from=frontend /app/public/landing /app/public/landing"));

        let gitignore = fs::read_to_string(app_dir.join(".gitignore")).unwrap();
        assert!(gitignore.lines().any(|line| line.trim() == "/public/landing/"));
        let dockerignore = fs::read_to_string(app_dir.join(".dockerignore")).unwrap();
        assert!(dockerignore.lines().any(|line| line.trim() == "public/landing/"));

        let app_html = fs::read_to_string(app_dir.join("resources/views/app.html")).unwrap();
        assert!(app_html.contains("<html lang=\"en\"{{ lp_root_attrs }}>"));
        let theme_css_pos = app_html
            .find("<link rel=\"stylesheet\" href=\"/landing/assets/theme.css\">")
            .expect("app.html loads generated /landing/assets/theme.css");
        let theme_init_pos = app_html
            .find("<script src=\"/landing/assets/theme-init.js\"></script>")
            .expect("app.html loads generated /landing/assets/theme-init.js");
        let vite_pos = app_html.find("{{ vite").expect("app.html calls vite");
        assert!(theme_css_pos < vite_pos);
        assert!(theme_init_pos < vite_pos);

        let landing_doc = fs::read_to_string(app_dir.join("docs/landing.md")).unwrap();
        assert!(landing_doc.contains("lrk-landing:scheme"));
        assert!(landing_doc.contains("/landing/assets/theme-init.js"));

        let theme_helper_rel = match frontend {
            "vue" => "resources/js/composables/useTheme.ts",
            "react" => "resources/js/hooks/useTheme.ts",
            "svelte" => "resources/js/lib/theme.svelte.ts",
            other => panic!("unexpected frontend {other}"),
        };
        let theme_helper = fs::read_to_string(app_dir.join(theme_helper_rel)).unwrap();
        assert!(theme_helper.contains("lrk-landing:scheme"));
        assert!(theme_helper.contains("data-lp-theme"));
        assert!(theme_helper.contains("data-default-scheme"));

        // Single source of truth: no duplicate LP theme setting in kit.rs.
        let kit_cfg = fs::read_to_string(app_dir.join("src/config/kit.rs")).unwrap();
        assert!(!kit_cfg.contains("LP_THEME"));
        assert!(!kit_cfg.contains("data-lp-theme"));
        assert!(!kit_cfg.contains("data-default-scheme"));
        assert!(!kit_cfg.to_ascii_lowercase().contains("theme"));

        let config_mod = fs::read_to_string(app_dir.join("src/config/mod.rs")).unwrap();
        assert!(config_mod.contains("pub mod landing;"));
        assert!(app_dir.join("src/config/landing.rs").is_file());

        let welcome = fs::read_to_string(app_dir.join("src/http/handlers/welcome.rs")).unwrap();
        assert!(welcome.contains("x-inertia-location"));
        assert!(welcome.contains("landing::landing_html()"));
        assert!(welcome.contains("SERVICE_UNAVAILABLE"));

        let inertia_mw =
            fs::read_to_string(app_dir.join("src/http/middleware/handle_inertia_requests.rs"))
                .unwrap();
        assert!(inertia_mw.contains("fn root_view("));
        assert!(inertia_mw.contains("lp_root_attrs"));

        assert_no_cross_frontend_contamination(&app_dir, frontend);
        assert_chat_contract(&app_dir, frontend);
        assert_package_slug(&app_dir, &app_name);

        let status = stdout_json(&run_cli(&["status", "--app", app_arg, "--json"]));
        assert_eq!(status["managedFilesClean"], true);
        assert_eq!(status["frontend"], frontend);
        assert_eq!(status["landing"], true);

        let status_text_out = run_cli(&["status", "--app", app_arg]);
        assert!(
            status_text_out.status.success(),
            "status text failed for {frontend}"
        );
        assert!(
            String::from_utf8_lossy(&status_text_out.stdout).contains("landing: enabled"),
            "{frontend}: status text output must include `landing: enabled`"
        );

        let doctor = stdout_json(&run_cli(&["doctor", "--app", app_arg, "--json"]));
        let landing_check = doctor["checks"]
            .as_array()
            .expect("doctor checks array")
            .iter()
            .find(|check| check["id"] == "landing_page")
            .expect("doctor includes landing_page check");
        assert_eq!(landing_check["status"], "warn");
        assert!(
            landing_check["message"]
                .as_str()
                .unwrap_or_default()
                .contains("npm run build"),
            "{frontend}: landing_page warning must hint `npm run build`"
        );

        cargo_check_all_targets(&app_dir.join("Cargo.toml"), &target_dir, &app_name);
        maybe_run_npm_check(&app_dir, &app_name);
    }

    // Run the generated landing config parser unit tests on the Vue example.
    let vue_manifest = examples_root.join("landing-vue/Cargo.toml");
    let test_out = Command::new("cargo")
        .args([
            "test",
            "--manifest-path",
            vue_manifest.to_str().unwrap(),
            "--lib",
            "config::landing",
        ])
        .env("CARGO_TARGET_DIR", &target_dir)
        .output()
        .expect("run generated landing unit tests");
    assert!(
        test_out.status.success(),
        "generated landing unit tests failed\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&test_out.stdout),
        String::from_utf8_lossy(&test_out.stderr)
    );
}

#[test]
fn new_help_lists_postmark_and_landing_modes() {
    let out = run_cli(&["new", "--help"]);
    assert!(
        out.status.success(),
        "kit-cli new --help failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let help = String::from_utf8_lossy(&out.stdout);
    assert!(help.contains("postmark"), "missing postmark in help:\n{help}");
    assert!(
        help.contains("--landing-mode"),
        "missing --landing-mode in help:\n{help}"
    );
    for mode in ["waitlist", "lead", "sale", "pwyw"] {
        assert!(help.contains(mode), "missing mode `{mode}` in help:\n{help}");
    }
}

#[test]
fn new_with_landing_mode_pwyw_sets_script_flag_and_requires_landing() {
    let root = workspace_root();
    let dir = tempfile::tempdir().expect("tempdir");

    let rejected = run_cli(&[
        "new",
        dir.path().join("no-landing").to_str().unwrap(),
        "--landing-mode",
        "pwyw",
        "--kit-path",
        root.to_str().unwrap(),
        "--json",
    ]);
    assert!(
        !rejected.status.success(),
        "--landing-mode without --landing must fail"
    );
    let err_json: Value =
        serde_json::from_slice(&rejected.stderr).expect("parse error json");
    assert_eq!(err_json["error"]["code"], "InvalidOption");
    assert!(
        err_json["error"]["message"]
            .as_str()
            .unwrap_or_default()
            .contains("--landing-mode requires --landing"),
        "{err_json}"
    );

    let app_dir = dir.path().join("pwyw-landing");
    let json = stdout_json(&run_cli(&[
        "new",
        app_dir.to_str().unwrap(),
        "--frontend",
        "vue",
        "--landing",
        "--landing-mode",
        "pwyw",
        "--kit-path",
        root.to_str().unwrap(),
        "--json",
    ]));
    assert_eq!(json["ok"], true, "{json}");
    let pkg: Value =
        serde_json::from_str(&fs::read_to_string(app_dir.join("package.json")).unwrap())
            .expect("parse package.json");
    assert_eq!(
        pkg["scripts"]["build:landing"],
        "node landing/build.mjs public/landing --asset-base /landing/ --mode pwyw"
    );
    let registered = fs::read_to_string(app_dir.join(MODULES_REGISTERED_RS))
        .expect("read registered.rs");
    assert!(
        !registered.contains("register_public_billing_routes"),
        "lean app without billing must omit register_public_billing_routes:\n{registered}"
    );
}
