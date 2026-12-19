use std::path::PathBuf;

use clap::{Parser, Subcommand};
use kit_cli::errors::KitError;
use kit_cli::ops::{self, AddPlan, StatusReport};

/// Atomic, additive module installer for the laravel-rust-kit spike.
#[derive(Debug, Parser)]
#[command(name = "kit-cli", version, about)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Debug, Subcommand)]
enum Commands {
    /// Add a module to a generated application (validates everything first).
    Add {
        /// Module id to install.
        module: String,
        /// Path to the generated application directory.
        #[arg(long)]
        app: PathBuf,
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
}

fn main() {
    let cli = Cli::parse();
    let (json, result) = match &cli.command {
        Commands::Add {
            module,
            app,
            dry_run,
            json,
        } => (
            *json,
            ops::add(app, module, *dry_run).map(|plan| {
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
    out.push_str(&format!(
        "  cargo dependency: {} = {{ path = \"{}\" }}\n",
        plan.cargo_dependency.crate_name, plan.cargo_dependency.crate_path
    ));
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
        "kitVersion: {}, frontend: {}\n",
        report.kit_version, report.frontend
    ));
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
