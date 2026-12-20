use std::path::PathBuf;

use clap::{Parser, Subcommand};
use kit_cli::errors::KitError;
use kit_cli::ops::{self, AddPlan, ExportTypesReport, NewOptions, NewPlan, StatusReport};

/// Atomic scaffolding, additive module installer, and type exporter for `laravel-rust-kit`.
#[derive(Debug, Parser)]
#[command(name = "kit-cli", version, about)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Debug, Subcommand)]
enum Commands {
    /// Scaffold a new application from the embedded shell templates (`vue`, `react`, or `svelte`).
    New {
        /// Target directory for the new application.
        dir: PathBuf,
        /// Display name for the application (defaults to directory basename).
        #[arg(long)]
        name: Option<String>,
        /// Account mode (`personal`, `organizations`, or `both`).
        #[arg(long, default_value = "both")]
        account_mode: String,
        /// Comma-separated module ids to pre-install (admin, api, auth, billing, flags, mcp, notifications, oauth, privacy, storage, tenancy).
        #[arg(long, value_delimiter = ',')]
        modules: Vec<String>,
        /// Comma-separated billing providers (`stripe`, `abacate_pay`, `polar`, `woovi`).
        #[arg(long, value_delimiter = ',')]
        billing_providers: Vec<String>,
        /// Default transactional mail driver (`log`, `smtp`, `resend`, or `ses`).
        #[arg(long, default_value = "log")]
        mail_driver: String,
        /// Frontend stack (`vue`, `react`, or `svelte`).
        #[arg(long, default_value = "vue")]
        frontend: String,
        /// Path to a local `laravel-rust-kit` repo root containing `crates/*`.
        #[arg(long)]
        kit_path: Option<PathBuf>,
        /// Compute and print the plan without writing anything.
        #[arg(long)]
        dry_run: bool,
        /// Emit machine-readable JSON.
        #[arg(long)]
        json: bool,
    },
    /// Add a module to a generated application (validates everything first).
    Add {
        /// Module id to install.
        module: String,
        /// Path to the generated application directory.
        #[arg(long)]
        app: PathBuf,
        /// Comma-separated billing providers (`stripe`, `abacate_pay`, `polar`, `woovi`) when adding `billing`.
        #[arg(long, value_delimiter = ',')]
        billing_providers: Option<Vec<String>>,
        /// Compute and print the plan without writing anything.
        #[arg(long)]
        dry_run: bool,
        /// Emit machine-readable JSON.
        #[arg(long)]
        json: bool,
    },
    /// Report installed modules and managed-file integrity.
    Status {
        /// Path to the generated application directory.
        #[arg(long)]
        app: PathBuf,
        /// Emit machine-readable JSON.
        #[arg(long)]
        json: bool,
    },
    /// Export TypeScript DTOs from `kit-core` and all first-party modules into a directory.
    ExportTypes {
        /// Output directory for generated `.ts` files and `index.ts`.
        #[arg(long)]
        out: PathBuf,
        /// Emit machine-readable JSON.
        #[arg(long)]
        json: bool,
    },
}

fn main() {
    let cli = Cli::parse();
    let (json, result) = match &cli.command {
        Commands::New {
            dir,
            name,
            account_mode,
            modules,
            billing_providers,
            mail_driver,
            frontend,
            kit_path,
            dry_run,
            json,
        } => {
            let opts = NewOptions {
                name: name.clone(),
                account_mode: account_mode.clone(),
                modules: modules.clone(),
                billing_providers: billing_providers.clone(),
                mail_driver: mail_driver.clone(),
                frontend: frontend.clone(),
                kit_path: kit_path.clone(),
                dry_run: *dry_run,
            };
            (
                *json,
                ops::new_app(dir, &opts).map(|plan| {
                    if *json {
                        render_json(&plan)
                    } else {
                        render_new_human(&plan)
                    }
                }),
            )
        }
        Commands::Add {
            module,
            app,
            billing_providers,
            dry_run,
            json,
        } => (
            *json,
            ops::add_with_billing_providers(
                app,
                module,
                *dry_run,
                billing_providers.as_deref(),
            )
            .map(|plan| {
                if *json {
                    render_json(&plan)
                } else {
                    render_add_human(&plan)
                }
            }),
        ),
        Commands::Status { app, json } => (
            *json,
            ops::status(app).map(|report| {
                if *json {
                    render_json(&report)
                } else {
                    render_status_human(&report)
                }
            }),
        ),
        Commands::ExportTypes { out, json } => (
            *json,
            ops::export_types(out).map(|report| {
                if *json {
                    render_json(&report)
                } else {
                    render_export_human(&report)
                }
            }),
        ),
    };

    match result {
        Ok(text) => print!("{text}"),
        Err(err) => {
            if json {
                eprintln!("{}", render_error_json(&err));
            } else {
                eprintln!("error: {err}");
            }
            std::process::exit(1);
        }
    }
}

fn render_json<T: serde::Serialize>(value: &T) -> String {
    let mut out = serde_json::to_string_pretty(value).expect("value is serializable");
    out.push('\n');
    out
}

fn render_error_json(err: &KitError) -> String {
    let mut out = serde_json::to_string_pretty(&err.to_json()).expect("error is serializable");
    out.push('\n');
    out
}

fn render_new_human(plan: &NewPlan) -> String {
    let mut out = String::new();
    if plan.dry_run {
        out.push_str(&format!(
            "Dry run: would scaffold `{}` at {}\n",
            plan.app_name, plan.target_dir
        ));
    } else {
        out.push_str(&format!(
            "Scaffolded `{}` at {}\n",
            plan.app_name, plan.target_dir
        ));
    }
    out.push_str(&format!("  app slug: {}\n", plan.app_slug));
    out.push_str(&format!("  frontend: {}\n", plan.frontend));
    out.push_str(&format!("  account mode: {}\n", plan.account_mode));
    out.push_str(&format!("  mail driver: {}\n", plan.mail_driver));
    if !plan.billing_providers.is_empty() {
        out.push_str(&format!(
            "  billing providers: {}\n",
            plan.billing_providers.join(", ")
        ));
    }
    if !plan.installed_modules.is_empty() {
        out.push_str(&format!(
            "  installed modules: {}\n",
            plan.installed_modules.join(", ")
        ));
    }
    for path in &plan.files_to_create {
        out.push_str(&format!("  create  {path}\n"));
    }
    out
}

fn render_add_human(plan: &AddPlan) -> String {
    let mut out = String::new();
    if plan.dry_run {
        out.push_str(&format!("Dry run: would add module `{}`\n", plan.module));
    } else {
        out.push_str(&format!("Added module `{}`\n", plan.module));
    }
    out.push_str(&format!(
        "  installed modules: {}\n",
        plan.installed_modules.join(", ")
    ));
    if !plan.dependencies_satisfied.is_empty() {
        out.push_str(&format!(
            "  dependencies satisfied: {}\n",
            plan.dependencies_satisfied.join(", ")
        ));
    }
    if let Some(crate_path) = &plan.cargo_dependency.crate_path {
        out.push_str(&format!(
            "  cargo dependency: {} = {{ path = \"{crate_path}\" }}\n",
            plan.cargo_dependency.crate_name
        ));
    } else if let Some(crate_version) = &plan.cargo_dependency.crate_version {
        out.push_str(&format!(
            "  cargo dependency: {} = {{ version = \"{crate_version}\" }}\n",
            plan.cargo_dependency.crate_name
        ));
    }
    for path in &plan.files_to_create {
        out.push_str(&format!("  create  {path}\n"));
    }
    for path in &plan.files_to_update {
        out.push_str(&format!("  update  {path}\n"));
    }
    out
}

fn render_status_human(report: &StatusReport) -> String {
    let mut out = String::new();
    out.push_str(&format!(
        "app: {} ({}), kitVersion: {}, frontend: {}, accountMode: {}, mailDriver: {}\n",
        report.app_name,
        report.app_slug,
        report.kit_version,
        report.frontend,
        report.account_mode,
        report.mail_driver
    ));
    if !report.billing_providers.is_empty() {
        out.push_str(&format!(
            "billing providers: {}\n",
            report.billing_providers.join(", ")
        ));
    }
    out.push_str(&format!(
        "installed modules: {}\n",
        report.installed_modules.join(", ")
    ));
    out.push_str(&format!(
        "managed files clean: {}\n",
        report.managed_files_clean
    ));
    for (path, status) in &report.managed_files {
        out.push_str(&format!(
            "  {} {path}\n",
            if status.clean { "ok" } else { "MODIFIED" }
        ));
    }
    out
}

fn render_export_human(report: &ExportTypesReport) -> String {
    let mut out = String::new();
    out.push_str(&format!(
        "Exported {} TypeScript file(s) to {}\n",
        report.files.len(),
        report.out_dir
    ));
    for file in &report.files {
        out.push_str(&format!("  {file}\n"));
    }
    out
}
