//! Deterministic TypeScript type export for `kit-admin` DTOs.
//!
//! Writes every admin DTO `.ts` file, the `kit-flags` types referenced by
//! [`AdminFlagsPageProps`], and an alphabetical, extensionless `admin.ts`
//! barrel (not `index.ts` and not `flags.ts`, so it coexists cleanly with
//! `export_core_types` and `export_flags_types` in one directory).

use std::fs;
use std::path::Path;

use kit_core::exports::ExportError;
use ts_rs::{Config, TS};

use crate::dto::{
    AccountsFilter, AdminAccountDto, AdminAccountsPageProps, AdminAuditPageProps,
    AdminBillingPageProps, AdminDashboardPageProps, AdminFailedJobDto, AdminFlagsPageProps,
    AdminJobDto, AdminJobsPageProps, AdminLeadDto, AdminLeadsPageProps, AdminPaymentDto,
    AdminSubscriptionDto, AdminUserDetailDto, AdminUserDetailPageProps, AdminUserDto,
    AdminUsersPageProps, AuditEventDto, AuditFilter, AuditFilterDto, BillingFilter, JobsFilter,
    LeadsFilter, PaginationMeta, PaginationParams, UsersFilter,
};
use crate::mail_templates::{
    AdminMailPageProps, EmailTemplateDto, EmailTemplatePreviewDto, SendTestEmailResultDto,
};

/// Admin-owned `.ts` files re-exported by the `admin.ts` barrel.
pub const ADMIN_OWNED_TYPE_FILES: [&str; 31] = [
    "AccountsFilter.ts",
    "AdminAccountDto.ts",
    "AdminAccountsPageProps.ts",
    "AdminAuditPageProps.ts",
    "AdminBillingPageProps.ts",
    "AdminDashboardPageProps.ts",
    "AdminFailedJobDto.ts",
    "AdminFlagsPageProps.ts",
    "AdminJobDto.ts",
    "AdminJobsPageProps.ts",
    "AdminLeadDto.ts",
    "AdminLeadsPageProps.ts",
    "AdminMailPageProps.ts",
    "AdminPaymentDto.ts",
    "AdminSubscriptionDto.ts",
    "AdminUserDetailDto.ts",
    "AdminUserDetailPageProps.ts",
    "AdminUserDto.ts",
    "AdminUsersPageProps.ts",
    "AuditEventDto.ts",
    "AuditFilter.ts",
    "AuditFilterDto.ts",
    "BillingFilter.ts",
    "EmailTemplateDto.ts",
    "EmailTemplatePreviewDto.ts",
    "JobsFilter.ts",
    "LeadsFilter.ts",
    "PaginationMeta.ts",
    "PaginationParams.ts",
    "SendTestEmailResultDto.ts",
    "UsersFilter.ts",
];

/// All `.ts` files exported by [`export_admin_types`], in alphabetical order.
///
/// Includes the `kit-flags` types [`AdminFlagsPageProps`] imports, so every
/// generated `import type` resolves inside the exported directory.
pub const ADMIN_TYPE_FILES: [&str; 40] = [
    "AccountsFilter.ts",
    "AdminAccountDto.ts",
    "AdminAccountsPageProps.ts",
    "AdminAuditPageProps.ts",
    "AdminBillingPageProps.ts",
    "AdminDashboardPageProps.ts",
    "AdminFailedJobDto.ts",
    "AdminFlagsPageProps.ts",
    "AdminJobDto.ts",
    "AdminJobsPageProps.ts",
    "AdminLeadDto.ts",
    "AdminLeadsPageProps.ts",
    "AdminMailPageProps.ts",
    "AdminPaymentDto.ts",
    "AdminSubscriptionDto.ts",
    "AdminUserDetailDto.ts",
    "AdminUserDetailPageProps.ts",
    "AdminUserDto.ts",
    "AdminUsersPageProps.ts",
    "AuditEventDto.ts",
    "AuditFilter.ts",
    "AuditFilterDto.ts",
    "BillingFilter.ts",
    "EmailTemplateDto.ts",
    "EmailTemplatePreviewDto.ts",
    "ExperimentDto.ts",
    "ExperimentResultsDto.ts",
    "ExperimentStatus.ts",
    "ExperimentVariant.ts",
    "FeatureFlagDto.ts",
    "FlagRuleDto.ts",
    "FlagScopeType.ts",
    "JobsFilter.ts",
    "LeadsFilter.ts",
    "OutcomeMetricsDto.ts",
    "PaginationMeta.ts",
    "PaginationParams.ts",
    "SendTestEmailResultDto.ts",
    "UsersFilter.ts",
    "VariantResultsDto.ts",
];

/// Export all `kit-admin` DTOs into `out_dir` and write an `admin.ts` barrel.
///
/// Returns the sorted list of filenames written, including `admin.ts`.
///
/// # Errors
///
/// Returns [`ExportError::Io`] when creating the directory or writing
/// `admin.ts` fails, or [`ExportError::Ts`] when `ts-rs` fails to render a
/// type.
pub fn export_admin_types(out_dir: &Path) -> Result<Vec<String>, ExportError> {
    fs::create_dir_all(out_dir)?;

    let config = Config::new().with_out_dir(out_dir);

    AccountsFilter::export(&config)?;
    AdminAccountDto::export(&config)?;
    AdminAccountsPageProps::export(&config)?;
    AdminAuditPageProps::export(&config)?;
    AdminBillingPageProps::export(&config)?;
    AdminDashboardPageProps::export(&config)?;
    AdminFailedJobDto::export(&config)?;
    AdminFlagsPageProps::export(&config)?;
    AdminJobDto::export(&config)?;
    AdminJobsPageProps::export(&config)?;
    AdminLeadDto::export(&config)?;
    AdminLeadsPageProps::export(&config)?;
    AdminMailPageProps::export(&config)?;
    AdminPaymentDto::export(&config)?;
    AdminSubscriptionDto::export(&config)?;
    AdminUserDetailDto::export(&config)?;
    AdminUserDetailPageProps::export(&config)?;
    AdminUserDto::export(&config)?;
    AdminUsersPageProps::export(&config)?;
    AuditEventDto::export(&config)?;
    AuditFilter::export(&config)?;
    AuditFilterDto::export(&config)?;
    BillingFilter::export(&config)?;
    EmailTemplateDto::export(&config)?;
    EmailTemplatePreviewDto::export(&config)?;

    // Referenced `kit-flags` types, written with identical bytes to
    // `export_flags_types`.
    kit_flags::ExperimentDto::export(&config)?;
    kit_flags::ExperimentResultsDto::export(&config)?;
    kit_flags::ExperimentStatus::export(&config)?;
    kit_flags::ExperimentVariant::export(&config)?;
    kit_flags::FeatureFlagDto::export(&config)?;
    kit_flags::FlagRuleDto::export(&config)?;
    kit_flags::FlagScopeType::export(&config)?;
    kit_flags::OutcomeMetricsDto::export(&config)?;
    kit_flags::VariantResultsDto::export(&config)?;

    JobsFilter::export(&config)?;
    LeadsFilter::export(&config)?;
    PaginationMeta::export(&config)?;
    PaginationParams::export(&config)?;
    SendTestEmailResultDto::export(&config)?;
    UsersFilter::export(&config)?;

    let mut barrel = String::from("// @generated by kit-admin — DO NOT EDIT MANUALLY.\n\n");
    for file in ADMIN_OWNED_TYPE_FILES {
        let type_name = file.strip_suffix(".ts").unwrap_or(file);
        barrel.push_str(&format!(
            "export type {{ {type_name} }} from './{type_name}';\n"
        ));
    }
    fs::write(out_dir.join("admin.ts"), barrel)?;

    let mut written: Vec<String> = ADMIN_TYPE_FILES
        .iter()
        .map(|file| (*file).to_owned())
        .collect();
    written.push("admin.ts".to_owned());
    written.sort();
    Ok(written)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use tempfile::TempDir;

    use super::*;
    use crate::mail_templates::MAIL_TEMPLATE_TYPE_FILES;

    fn snapshot(dir: &Path) -> BTreeMap<String, String> {
        let mut files = BTreeMap::new();
        for entry in fs::read_dir(dir).expect("read temp dir") {
            let entry = entry.expect("dir entry");
            let name = entry.file_name().to_string_lossy().into_owned();
            let content = fs::read_to_string(entry.path()).expect("read ts file");
            files.insert(name, content);
        }
        files
    }

    #[test]
    fn export_admin_types_is_deterministic_valid_and_bigint_free() {
        let first_dir = TempDir::new().expect("temp dir");
        let second_dir = TempDir::new().expect("temp dir");

        let first_written = export_admin_types(first_dir.path()).expect("first export");
        let second_written = export_admin_types(second_dir.path()).expect("second export");
        assert_eq!(first_written, second_written);
        assert_eq!(first_written.len(), ADMIN_TYPE_FILES.len() + 1);
        assert!(first_written.contains(&"admin.ts".to_owned()));
        assert!(!first_written.contains(&"index.ts".to_owned()));
        assert!(!first_written.contains(&"flags.ts".to_owned()));
        let mut sorted = first_written.clone();
        sorted.sort();
        assert_eq!(first_written, sorted);

        let first = snapshot(first_dir.path());
        let second = snapshot(second_dir.path());
        assert_eq!(first, second);
        assert_eq!(first.len(), ADMIN_TYPE_FILES.len() + 1);

        for (name, content) in &first {
            assert!(
                !content.contains("bigint"),
                "`bigint` found in {name}:\n{content}"
            );
            if name != "admin.ts" {
                for line in content
                    .lines()
                    .filter(|line| line.starts_with("import type {"))
                {
                    let target = line
                        .split("from \"./")
                        .nth(1)
                        .and_then(|rest| rest.split('"').next())
                        .expect("import target");
                    let target_file = format!("{target}.ts");
                    assert!(
                        ADMIN_TYPE_FILES.contains(&target_file.as_str()),
                        "{name} imports unexported {target}"
                    );
                }
            }
        }

        let barrel = &first["admin.ts"];
        assert!(barrel.starts_with("// @generated by kit-admin — DO NOT EDIT MANUALLY.\n"));
        assert!(!barrel.contains(".ts'"), "{barrel}");
        assert!(!barrel.contains(".ts\""), "{barrel}");
        assert_eq!(
            barrel.matches("export type {").count(),
            ADMIN_OWNED_TYPE_FILES.len()
        );
        let lines: Vec<&str> = barrel.lines().skip(2).collect();
        let mut sorted_lines = lines.clone();
        sorted_lines.sort_unstable();
        assert_eq!(lines, sorted_lines);
    }

    #[test]
    fn admin_page_props_use_numeric_counters_and_camel_case() {
        let dir = TempDir::new().expect("temp dir");
        export_admin_types(dir.path()).expect("export");

        let dashboard =
            fs::read_to_string(dir.path().join("AdminDashboardPageProps.ts")).expect("read");
        assert!(dashboard.contains("usersCount: number,"), "{dashboard}");
        assert!(
            dashboard.contains("recentAuditEvents: Array<AuditEventDto>,"),
            "{dashboard}"
        );
        assert!(
            dashboard.contains("import type { AuditEventDto } from \"./AuditEventDto\";"),
            "{dashboard}"
        );

        let users = fs::read_to_string(dir.path().join("AdminUserDto.ts")).expect("read");
        assert!(users.contains("accountCount: number,"), "{users}");
        assert!(users.contains("isPlatformAdmin: boolean,"), "{users}");

        let flags = fs::read_to_string(dir.path().join("AdminFlagsPageProps.ts")).expect("read");
        assert!(
            flags.contains("import type { FeatureFlagDto } from \"./FeatureFlagDto\";"),
            "{flags}"
        );
        assert!(
            flags.contains("import type { ExperimentResultsDto } from \"./ExperimentResultsDto\";"),
            "{flags}"
        );

        let audit = fs::read_to_string(dir.path().join("AuditEventDto.ts")).expect("read");
        assert!(
            audit.contains("metadata: Record<string, unknown>,"),
            "{audit}"
        );

        let jobs = fs::read_to_string(dir.path().join("AdminJobsPageProps.ts")).expect("read");
        assert!(jobs.contains("canRetry: boolean,"), "{jobs}");

        let leads = fs::read_to_string(dir.path().join("AdminLeadsPageProps.ts")).expect("read");
        assert!(leads.contains("totalRevenueMinor: number,"), "{leads}");
        assert!(leads.contains("canExport: boolean,"), "{leads}");
        assert!(leads.contains("statusFilter: string | null,"), "{leads}");

        let lead = fs::read_to_string(dir.path().join("AdminLeadDto.ts")).expect("read");
        assert!(lead.contains("amountMinor: number,"), "{lead}");
        assert!(!lead.contains("downloadTokenHash"), "{lead}");
        assert!(!lead.contains("ipHash"), "{lead}");

        let barrel = fs::read_to_string(dir.path().join("admin.ts")).expect("read admin.ts");
        for file in MAIL_TEMPLATE_TYPE_FILES {
            assert!(
                ADMIN_OWNED_TYPE_FILES.contains(&file),
                "missing {file} from ADMIN_OWNED_TYPE_FILES"
            );
            assert!(
                ADMIN_TYPE_FILES.contains(&file),
                "missing {file} from ADMIN_TYPE_FILES"
            );
            let type_name = file.strip_suffix(".ts").expect("ts suffix");
            assert!(
                barrel.contains(&format!("export type {{ {type_name} }} from './{type_name}';")),
                "missing {type_name} from admin.ts:\n{barrel}"
            );
            let content = fs::read_to_string(dir.path().join(file)).expect("read mail dto");
            assert!(
                !content.contains("bigint"),
                "`bigint` found in {file}:\n{content}"
            );
        }

        let mail_page =
            fs::read_to_string(dir.path().join("AdminMailPageProps.ts")).expect("read");
        assert!(mail_page.contains("supportedKeys: Array<string>,"), "{mail_page}");
        assert!(mail_page.contains("supportedLocales: Array<string>,"), "{mail_page}");
        let email_dto = fs::read_to_string(dir.path().join("EmailTemplateDto.ts")).expect("read");
        assert!(email_dto.contains("templateKey: string,"), "{email_dto}");
        assert!(email_dto.contains("bodyMarkdown: string,"), "{email_dto}");
        assert!(email_dto.contains("isCustom: boolean,"), "{email_dto}");
        let preview_dto =
            fs::read_to_string(dir.path().join("EmailTemplatePreviewDto.ts")).expect("read");
        assert!(preview_dto.contains("allowedVariables: Array<string>,"), "{preview_dto}");
        assert!(preview_dto.contains("unknownVariables: Array<string>,"), "{preview_dto}");
        let send_result =
            fs::read_to_string(dir.path().join("SendTestEmailResultDto.ts")).expect("read");
        assert!(send_result.contains("templateKey: string,"), "{send_result}");
        assert!(send_result.contains("messageId: string | null,"), "{send_result}");
    }

    #[test]
    fn export_admin_types_coexists_with_core_and_flags_exports() {
        let dir = TempDir::new().expect("temp dir");
        let admin_written = export_admin_types(dir.path()).expect("admin export");
        let flags_written = kit_flags::export_flags_types(dir.path()).expect("flags export");
        let core_written = kit_core::exports::export_core_types(dir.path()).expect("core export");

        for file in &admin_written {
            assert!(dir.path().join(file).exists(), "missing {file}");
        }
        for file in &flags_written {
            assert!(dir.path().join(file).exists(), "missing {file}");
        }
        for file in &core_written {
            assert!(dir.path().join(file).exists(), "missing {file}");
        }

        // The barrels coexist and are not overwritten by one another.
        let core_barrel =
            fs::read_to_string(dir.path().join("index.ts")).expect("read core index.ts");
        assert!(core_barrel.contains("export type { AuthUserDto }"), "{core_barrel}");
        let flags_barrel = fs::read_to_string(dir.path().join("flags.ts")).expect("read flags.ts");
        assert!(flags_barrel.contains("export type { FeatureFlagDto }"), "{flags_barrel}");
        let admin_barrel = fs::read_to_string(dir.path().join("admin.ts")).expect("read admin.ts");
        assert!(admin_barrel.contains("export type { AdminDashboardPageProps }"), "{admin_barrel}");
        assert!(!admin_barrel.contains("FeatureFlagDto"), "{admin_barrel}");
    }
}
