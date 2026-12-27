//! TypeScript-exported admin DTOs, page props, and query filters.

use kit_core::i18n::IsoDateTime;
use kit_core::inertia::InertiaPage;
use kit_flags::{ExperimentDto, ExperimentResultsDto, FeatureFlagDto};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use ts_rs::TS;
use uuid::Uuid;

/// Default page size when a request omits `per_page`.
pub const DEFAULT_PER_PAGE: u32 = 25;
/// Maximum page size the admin pages honor.
pub const MAX_PER_PAGE: u32 = 100;

/// Pagination metadata shared by every list page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "PaginationMeta.ts")]
pub struct PaginationMeta {
    /// Current page, starting at 1.
    pub page: u32,
    /// Rows requested per page.
    pub per_page: u32,
    /// Total matching rows.
    #[ts(type = "number")]
    pub total: i64,
    /// Total number of pages for the current page size.
    pub total_pages: u32,
}

impl PaginationMeta {
    /// Build metadata for `total` rows.
    #[must_use]
    pub fn new(page: u32, per_page: u32, total: i64) -> Self {
        let total_pages = if total <= 0 {
            0
        } else {
            let pages = (total - 1) / i64::from(per_page) + 1;
            u32::try_from(pages).unwrap_or(u32::MAX)
        };
        Self {
            page,
            per_page,
            total,
            total_pages,
        }
    }
}

/// A clamped page/per-page pair.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "PaginationParams.ts")]
pub struct PaginationParams {
    /// Current page, never below 1.
    pub page: u32,
    /// Page size, clamped to `1..=100`.
    pub per_page: u32,
}

impl Default for PaginationParams {
    fn default() -> Self {
        Self {
            page: 1,
            per_page: DEFAULT_PER_PAGE,
        }
    }
}

impl PaginationParams {
    /// Clamp user-supplied values: `page >= 1`, `per_page` within `1..=100`
    /// (defaulting to 25).
    #[must_use]
    pub fn clamped(page: Option<u32>, per_page: Option<u32>) -> Self {
        Self {
            page: page.unwrap_or(1).max(1),
            per_page: per_page.unwrap_or(DEFAULT_PER_PAGE).clamp(1, MAX_PER_PAGE),
        }
    }

    /// The SQL `OFFSET` for this page.
    #[must_use]
    pub fn offset(self) -> i64 {
        i64::from(self.page.saturating_sub(1)) * i64::from(self.per_page)
    }

    /// The SQL `LIMIT` for this page.
    #[must_use]
    pub fn limit(self) -> i32 {
        i32::try_from(self.per_page).unwrap_or(i32::MAX)
    }

    /// The SQL `OFFSET` for this page, clamped to the `INTEGER` range the
    /// read helpers accept.
    #[must_use]
    pub fn offset_i32(self) -> i32 {
        i32::try_from(self.offset()).unwrap_or(i32::MAX)
    }

    /// Metadata for this page and `total` rows.
    #[must_use]
    pub fn meta(self, total: i64) -> PaginationMeta {
        PaginationMeta::new(self.page, self.per_page, total)
    }
}

/// Filter for the users list page.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export_to = "UsersFilter.ts")]
pub struct UsersFilter {
    /// Case-insensitive name/e-mail search.
    pub search: Option<String>,
    /// Only show platform administrators.
    pub admin_only: bool,
    /// Requested page.
    pub page: Option<u32>,
    /// Requested page size.
    pub per_page: Option<u32>,
}

impl UsersFilter {
    /// The clamped pagination for this filter.
    #[must_use]
    pub fn pagination(&self) -> PaginationParams {
        PaginationParams::clamped(self.page, self.per_page)
    }

    /// The trimmed search term, or `None` when blank.
    #[must_use]
    pub fn normalized_search(&self) -> Option<String> {
        self.search
            .as_deref()
            .map(str::trim)
            .filter(|term| !term.is_empty())
            .map(ToOwned::to_owned)
    }
}

/// Filter for the accounts list page.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export_to = "AccountsFilter.ts")]
pub struct AccountsFilter {
    /// Case-insensitive name/slug search.
    pub search: Option<String>,
    /// Only show this account kind (`personal` or `organization`).
    pub kind: Option<String>,
    /// Requested page.
    pub page: Option<u32>,
    /// Requested page size.
    pub per_page: Option<u32>,
}

impl AccountsFilter {
    /// The clamped pagination for this filter.
    #[must_use]
    pub fn pagination(&self) -> PaginationParams {
        PaginationParams::clamped(self.page, self.per_page)
    }

    /// The trimmed search term, or `None` when blank.
    #[must_use]
    pub fn normalized_search(&self) -> Option<String> {
        self.search
            .as_deref()
            .map(str::trim)
            .filter(|term| !term.is_empty())
            .map(ToOwned::to_owned)
    }

    /// The trimmed kind filter, or `None` when blank.
    #[must_use]
    pub fn normalized_kind(&self) -> Option<String> {
        self.kind
            .as_deref()
            .map(str::trim)
            .filter(|kind| !kind.is_empty())
            .map(ToOwned::to_owned)
    }
}

/// Filter for the billing overview page.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export_to = "BillingFilter.ts")]
pub struct BillingFilter {
    /// Subscription/payment status filter.
    pub status: Option<String>,
    /// Provider slug filter.
    pub provider: Option<String>,
    /// Requested page for both lists.
    pub page: Option<u32>,
    /// Requested page size for both lists.
    pub per_page: Option<u32>,
}

impl BillingFilter {
    /// The clamped pagination for this filter.
    #[must_use]
    pub fn pagination(&self) -> PaginationParams {
        PaginationParams::clamped(self.page, self.per_page)
    }

    /// The trimmed status filter, or `None` when blank.
    #[must_use]
    pub fn normalized_status(&self) -> Option<String> {
        self.status
            .as_deref()
            .map(str::trim)
            .filter(|status| !status.is_empty())
            .map(ToOwned::to_owned)
    }

    /// The trimmed provider filter, or `None` when blank.
    #[must_use]
    pub fn normalized_provider(&self) -> Option<String> {
        self.provider
            .as_deref()
            .map(str::trim)
            .filter(|provider| !provider.is_empty())
            .map(ToOwned::to_owned)
    }
}

/// Filter for the audit log page.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export_to = "AuditFilter.ts")]
pub struct AuditFilter {
    /// Exact action match.
    pub action: Option<String>,
    /// Actor user identifier.
    pub actor_id: Option<Uuid>,
    /// Account identifier.
    pub account_id: Option<Uuid>,
    /// Target type match.
    pub target_type: Option<String>,
    /// Target identifier match.
    pub target_id: Option<String>,
    /// Inclusive lower bound on `occurred_at`.
    pub from: Option<IsoDateTime>,
    /// Inclusive upper bound on `occurred_at`.
    pub to: Option<IsoDateTime>,
    /// Requested page.
    pub page: Option<u32>,
    /// Requested page size.
    pub per_page: Option<u32>,
}

impl AuditFilter {
    /// The clamped pagination for this filter.
    #[must_use]
    pub fn pagination(&self) -> PaginationParams {
        PaginationParams::clamped(self.page, self.per_page)
    }

    /// The filters echoed back to the page, without paging.
    #[must_use]
    pub fn to_dto(&self) -> AuditFilterDto {
        AuditFilterDto {
            action: self.action.clone(),
            actor_id: self.actor_id,
            account_id: self.account_id,
            target_type: self.target_type.clone(),
            target_id: self.target_id.clone(),
            from: self.from,
            to: self.to,
        }
    }
}

/// The audit filters echoed back to the page.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "AuditFilterDto.ts")]
pub struct AuditFilterDto {
    /// Exact action match.
    pub action: Option<String>,
    /// Actor user identifier.
    pub actor_id: Option<Uuid>,
    /// Account identifier.
    pub account_id: Option<Uuid>,
    /// Target type match.
    pub target_type: Option<String>,
    /// Target identifier match.
    pub target_id: Option<String>,
    /// Inclusive lower bound on `occurred_at`.
    pub from: Option<IsoDateTime>,
    /// Inclusive upper bound on `occurred_at`.
    pub to: Option<IsoDateTime>,
}

/// Filter for the jobs page.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export_to = "JobsFilter.ts")]
pub struct JobsFilter {
    /// Queue name filter.
    pub queue: Option<String>,
    /// Requested page.
    pub page: Option<u32>,
    /// Requested page size.
    pub per_page: Option<u32>,
}

impl JobsFilter {
    /// The clamped pagination for this filter.
    #[must_use]
    pub fn pagination(&self) -> PaginationParams {
        PaginationParams::clamped(self.page, self.per_page)
    }

    /// The trimmed queue filter, or `None` when blank.
    #[must_use]
    pub fn normalized_queue(&self) -> Option<String> {
        self.queue
            .as_deref()
            .map(str::trim)
            .filter(|queue| !queue.is_empty())
            .map(ToOwned::to_owned)
    }
}

/// Filter for the public PWYW checkout leads page.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export_to = "LeadsFilter.ts")]
pub struct LeadsFilter {
    /// Case-insensitive e-mail/name/plan search.
    pub search: Option<String>,
    /// Lead status filter (`pending`, `granted`, `paid`, or `failed`).
    pub status: Option<String>,
    /// Requested page.
    pub page: Option<u32>,
    /// Requested page size.
    pub per_page: Option<u32>,
}

impl LeadsFilter {
    /// The clamped pagination for this filter.
    #[must_use]
    pub fn pagination(&self) -> PaginationParams {
        PaginationParams::clamped(self.page, self.per_page)
    }

    /// The trimmed search term, or `None` when blank.
    #[must_use]
    pub fn normalized_search(&self) -> Option<String> {
        self.search
            .as_deref()
            .map(str::trim)
            .filter(|term| !term.is_empty())
            .map(ToOwned::to_owned)
    }

    /// The trimmed status filter, or `None` when blank.
    #[must_use]
    pub fn normalized_status(&self) -> Option<String> {
        self.status
            .as_deref()
            .map(str::trim)
            .filter(|status| !status.is_empty())
            .map(ToOwned::to_owned)
    }
}

/// One persisted audit event.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "AuditEventDto.ts")]
pub struct AuditEventDto {
    /// Event identifier (UUIDv7).
    pub id: Uuid,
    /// Account the event belongs to, when known.
    pub account_id: Option<Uuid>,
    /// Actor that caused the event, when known.
    pub actor_id: Option<Uuid>,
    /// Action name, such as `admin.flag.created`.
    pub action: String,
    /// Type of the affected entity.
    pub target_type: Option<String>,
    /// Identifier of the affected entity.
    pub target_id: Option<String>,
    /// Already-redacted structured metadata.
    #[ts(type = "Record<string, unknown>")]
    pub metadata: Value,
    /// When the event happened.
    pub occurred_at: IsoDateTime,
}

/// A user row on the users list page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "AdminUserDto.ts")]
pub struct AdminUserDto {
    /// User identifier.
    pub id: Uuid,
    /// Display name.
    pub name: String,
    /// E-mail address.
    pub email: String,
    /// When the e-mail address was verified.
    pub email_verified_at: Option<IsoDateTime>,
    /// Whether the user is a platform administrator.
    pub is_platform_admin: bool,
    /// When the user was anonymized.
    pub anonymized_at: Option<IsoDateTime>,
    /// Number of accounts the user belongs to.
    #[ts(type = "number")]
    pub account_count: i64,
    /// Creation timestamp.
    pub created_at: IsoDateTime,
}

/// A user row on the user detail page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "AdminUserDetailDto.ts")]
pub struct AdminUserDetailDto {
    /// User identifier.
    pub id: Uuid,
    /// Display name.
    pub name: String,
    /// E-mail address.
    pub email: String,
    /// When the e-mail address was verified.
    pub email_verified_at: Option<IsoDateTime>,
    /// Whether the user is a platform administrator.
    pub is_platform_admin: bool,
    /// When the user was anonymized.
    pub anonymized_at: Option<IsoDateTime>,
    /// Number of accounts the user belongs to.
    #[ts(type = "number")]
    pub account_count: i64,
    /// Preferred locale, when the auth module provides one.
    pub locale: Option<String>,
    /// Preferred timezone, when the auth module provides one.
    pub timezone: Option<String>,
    /// Creation timestamp.
    pub created_at: IsoDateTime,
    /// Last update timestamp, when the auth module provides one.
    pub updated_at: Option<IsoDateTime>,
}

/// An account row on the accounts list page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "AdminAccountDto.ts")]
pub struct AdminAccountDto {
    /// Account identifier.
    pub id: Uuid,
    /// `personal` or `organization`.
    pub kind: String,
    /// Display name.
    pub name: String,
    /// URL slug.
    pub slug: String,
    /// Owner user identifier.
    pub owner_user_id: Option<Uuid>,
    /// Owner e-mail address.
    pub owner_email: Option<String>,
    /// Number of memberships of this account.
    #[ts(type = "number")]
    pub member_count: i64,
    /// Creation timestamp.
    pub created_at: IsoDateTime,
}

/// A subscription row on the billing page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "AdminSubscriptionDto.ts")]
pub struct AdminSubscriptionDto {
    /// Subscription identifier.
    pub id: Uuid,
    /// Owning account identifier.
    pub account_id: Uuid,
    /// Provider slug.
    pub provider: String,
    /// `sandbox` or `live`.
    pub environment: String,
    /// Provider-side subscription identifier.
    pub provider_subscription_id: String,
    /// Plan key, when the subscription is attached to a catalog plan.
    pub plan_key: Option<String>,
    /// Subscription status.
    pub status: String,
    /// Payment method kind.
    pub payment_method_kind: String,
    /// Billing interval.
    pub billing_interval: String,
    /// Amount in minor units.
    #[ts(type = "number")]
    pub amount_minor: i64,
    /// ISO-4217 currency code.
    pub currency: String,
    /// End of the current billing period.
    pub current_period_end: Option<IsoDateTime>,
    /// Whether the subscription cancels at the end of the period.
    pub cancel_at_period_end: bool,
    /// Creation timestamp.
    pub created_at: IsoDateTime,
}

/// A payment row on the billing page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "AdminPaymentDto.ts")]
pub struct AdminPaymentDto {
    /// Payment identifier.
    pub id: Uuid,
    /// Owning account identifier.
    pub account_id: Uuid,
    /// Provider slug.
    pub provider: String,
    /// `sandbox` or `live`.
    pub environment: String,
    /// Provider-side payment identifier.
    pub provider_payment_id: String,
    /// `one_time`, `subscription_cycle`, or `refund`.
    pub kind: String,
    /// Payment status.
    pub status: String,
    /// Amount in minor units.
    #[ts(type = "number")]
    pub amount_minor: i64,
    /// Refunded amount in minor units.
    #[ts(type = "number")]
    pub refunded_minor: i64,
    /// ISO-4217 currency code.
    pub currency: String,
    /// When the payment was paid.
    pub paid_at: Option<IsoDateTime>,
    /// Creation timestamp.
    pub created_at: IsoDateTime,
}

/// A queued job row on the jobs page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "AdminJobDto.ts")]
pub struct AdminJobDto {
    /// Job identifier.
    #[ts(type = "number")]
    pub id: i64,
    /// Queue name.
    pub queue: String,
    /// Attempts made so far.
    pub attempts: i32,
    /// When the job was reserved by a worker.
    pub reserved_at: Option<IsoDateTime>,
    /// When the job becomes available.
    pub available_at: Option<IsoDateTime>,
    /// Creation timestamp.
    pub created_at: Option<IsoDateTime>,
}

/// A failed job row on the jobs page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "AdminFailedJobDto.ts")]
pub struct AdminFailedJobDto {
    /// Failed job identifier.
    #[ts(type = "number")]
    pub id: i64,
    /// Identifier of the original job.
    pub job_id: String,
    /// Connection name.
    pub connection: String,
    /// Queue name.
    pub queue: String,
    /// First 500 characters of the failure message.
    pub error_summary: Option<String>,
    /// When the job failed.
    pub failed_at: Option<IsoDateTime>,
}

/// Props for the `Admin/Dashboard` page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "AdminDashboardPageProps.ts")]
pub struct AdminDashboardPageProps {
    /// Total users.
    #[ts(type = "number")]
    pub users_count: i64,
    /// Total accounts.
    #[ts(type = "number")]
    pub accounts_count: i64,
    /// Subscriptions in the `active` state.
    #[ts(type = "number")]
    pub active_subscriptions_count: i64,
    /// Jobs waiting in the queue.
    #[ts(type = "number")]
    pub pending_jobs_count: i64,
    /// Failed jobs retained.
    #[ts(type = "number")]
    pub failed_jobs_count: i64,
    /// Persisted audit events.
    #[ts(type = "number")]
    pub audit_events_count: i64,
    /// Feature flags.
    #[ts(type = "number")]
    pub flags_count: i64,
    /// Experiments.
    #[ts(type = "number")]
    pub experiments_count: i64,
    /// Whether the billing module tables are installed.
    pub billing_available: bool,
    /// Whether the queue `jobs` table is installed.
    pub jobs_available: bool,
    /// Whether the queue `failed_jobs` table is installed.
    pub failed_jobs_available: bool,
    /// The most recent audit events.
    pub recent_audit_events: Vec<AuditEventDto>,
}

impl InertiaPage for AdminDashboardPageProps {
    const COMPONENT: &'static str = "Admin/Dashboard";
}

/// Props for the `Admin/Users` page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "AdminUsersPageProps.ts")]
pub struct AdminUsersPageProps {
    /// Users matching the filter.
    pub users: Vec<AdminUserDto>,
    /// Pagination metadata.
    pub pagination: PaginationMeta,
    /// The applied search term.
    pub search: Option<String>,
    /// Whether the list is restricted to platform administrators.
    pub admin_only: bool,
}

impl InertiaPage for AdminUsersPageProps {
    const COMPONENT: &'static str = "Admin/Users";
}

/// Props for the `Admin/UserDetail` page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "AdminUserDetailPageProps.ts")]
pub struct AdminUserDetailPageProps {
    /// The user.
    pub user: AdminUserDetailDto,
}

impl InertiaPage for AdminUserDetailPageProps {
    const COMPONENT: &'static str = "Admin/UserDetail";
}

/// Props for the `Admin/Accounts` page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "AdminAccountsPageProps.ts")]
pub struct AdminAccountsPageProps {
    /// Accounts matching the filter.
    pub accounts: Vec<AdminAccountDto>,
    /// Pagination metadata.
    pub pagination: PaginationMeta,
    /// The applied search term.
    pub search: Option<String>,
    /// The applied account kind filter.
    pub kind: Option<String>,
}

impl InertiaPage for AdminAccountsPageProps {
    const COMPONENT: &'static str = "Admin/Accounts";
}

/// Props for the `Admin/Billing` page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "AdminBillingPageProps.ts")]
pub struct AdminBillingPageProps {
    /// Whether the billing module tables are installed.
    pub available: bool,
    /// Subscriptions matching the filter.
    pub subscriptions: Vec<AdminSubscriptionDto>,
    /// Payments matching the filter.
    pub payments: Vec<AdminPaymentDto>,
    /// Pagination metadata for subscriptions.
    pub subscriptions_pagination: PaginationMeta,
    /// Pagination metadata for payments.
    pub payments_pagination: PaginationMeta,
    /// The applied status filter.
    pub status_filter: Option<String>,
    /// The applied provider filter.
    pub provider_filter: Option<String>,
}

impl InertiaPage for AdminBillingPageProps {
    const COMPONENT: &'static str = "Admin/Billing";
}

/// Props for the `Admin/Flags` page.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "AdminFlagsPageProps.ts")]
pub struct AdminFlagsPageProps {
    /// Every feature flag with its rules.
    pub flags: Vec<FeatureFlagDto>,
    /// Every experiment.
    pub experiments: Vec<ExperimentDto>,
    /// Results for every experiment that could be aggregated.
    pub results: Vec<ExperimentResultsDto>,
}

impl InertiaPage for AdminFlagsPageProps {
    const COMPONENT: &'static str = "Admin/Flags";
}

/// Result of evaluating a feature flag for an explicit or active subject.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FlagEvaluationDto {
    /// Feature flag key.
    pub flag_key: String,
    /// Final evaluated boolean value.
    pub enabled: bool,
    /// Human-readable evaluation reason.
    pub reason: String,
    /// Effective rollout percentage (`0..=100`).
    pub rollout_percentage: u8,
    /// Deterministic SHA-256 rollout bucket (`0..10_000`), or `None` when the flag does not exist.
    pub bucket: Option<u32>,
    /// Winning override rule scope (`"user"`, `"account"`, or `"global"`), or `None` for baseline.
    pub matched_rule_scope: Option<String>,
}

/// Props for the `Admin/Audit` page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "AdminAuditPageProps.ts")]
pub struct AdminAuditPageProps {
    /// Audit events matching the filter.
    pub events: Vec<AuditEventDto>,
    /// Pagination metadata.
    pub pagination: PaginationMeta,
    /// The applied filters.
    pub filters: AuditFilterDto,
}

impl InertiaPage for AdminAuditPageProps {
    const COMPONENT: &'static str = "Admin/Audit";
}

/// A public PWYW checkout lead row on the leads page.
///
/// Deliberately omits `download_token_hash` and `ip_hash`: neither may ever
/// leave the database, so they are not carried on any DTO.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "AdminLeadDto.ts")]
pub struct AdminLeadDto {
    /// Lead identifier.
    pub id: Uuid,
    /// E-mail address the checkout was started with.
    pub email: String,
    /// Optional display name.
    pub name: Option<String>,
    /// Plan key the lead is paying for.
    pub plan_code: String,
    /// Catalog price the lead chose, when the plan uses fixed pricing.
    pub price_id: Option<Uuid>,
    /// ISO-4217 currency code.
    pub currency: String,
    /// Amount in minor units.
    #[ts(type = "number")]
    pub amount_minor: i64,
    /// `fixed` or `pay_what_you_want`.
    pub pricing_mode: String,
    /// Provider slug, once a checkout was opened.
    pub provider: Option<String>,
    /// Provider-side checkout identifier.
    pub provider_checkout_id: Option<String>,
    /// `pending`, `granted`, `paid`, or `failed`.
    pub status: String,
    /// Whether the lead opted into marketing e-mail.
    pub marketing_consent: bool,
    /// Creation timestamp.
    pub created_at: IsoDateTime,
    /// Last update timestamp.
    pub updated_at: IsoDateTime,
}

/// Props for the `Admin/Leads` page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "AdminLeadsPageProps.ts")]
pub struct AdminLeadsPageProps {
    /// Whether the `billing_public_leads` table is installed.
    pub available: bool,
    /// Leads matching the filter.
    pub leads: Vec<AdminLeadDto>,
    /// Pagination metadata.
    pub pagination: PaginationMeta,
    /// The applied search term.
    pub search: Option<String>,
    /// The applied status filter.
    pub status_filter: Option<String>,
    /// Every lead, regardless of the filter.
    #[ts(type = "number")]
    pub total_leads: i64,
    /// Leads that received a download grant.
    #[ts(type = "number")]
    pub granted_count: i64,
    /// Leads whose payment settled.
    #[ts(type = "number")]
    pub paid_count: i64,
    /// Revenue of the paid leads, in minor units.
    #[ts(type = "number")]
    pub total_revenue_minor: i64,
    /// Whether the actor may download the CSV export.
    pub can_export: bool,
}

impl InertiaPage for AdminLeadsPageProps {
    const COMPONENT: &'static str = "Admin/Leads";
}

/// Props for the `Admin/Jobs` page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "AdminJobsPageProps.ts")]
pub struct AdminJobsPageProps {
    /// Whether the queue `jobs` table is installed.
    pub jobs_available: bool,
    /// Whether the queue `failed_jobs` table is installed.
    pub failed_jobs_available: bool,
    /// Queued jobs matching the filter.
    pub jobs: Vec<AdminJobDto>,
    /// Failed jobs matching the filter.
    pub failed_jobs: Vec<AdminFailedJobDto>,
    /// Pagination metadata for queued jobs.
    pub jobs_pagination: PaginationMeta,
    /// Pagination metadata for failed jobs.
    pub failed_jobs_pagination: PaginationMeta,
    /// The applied queue filter.
    pub queue_filter: Option<String>,
    /// Whether the actor may retry a failed job.
    pub can_retry: bool,
}

impl InertiaPage for AdminJobsPageProps {
    const COMPONENT: &'static str = "Admin/Jobs";
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pagination_clamps_page_and_per_page() {
        let params = PaginationParams::clamped(None, None);
        assert_eq!(params.page, 1);
        assert_eq!(params.per_page, DEFAULT_PER_PAGE);
        assert_eq!(params.offset(), 0);

        let clamped = PaginationParams::clamped(Some(0), Some(500));
        assert_eq!(clamped.page, 1);
        assert_eq!(clamped.per_page, MAX_PER_PAGE);

        let second = PaginationParams::clamped(Some(2), Some(10));
        assert_eq!(second.offset(), 10);
        assert_eq!(second.offset_i32(), 10);
        assert_eq!(second.limit(), 10);
    }

    #[test]
    fn pagination_meta_counts_pages() {
        let meta = PaginationMeta::new(1, 25, 0);
        assert_eq!(meta.total_pages, 0);
        assert_eq!(PaginationMeta::new(1, 25, 1).total_pages, 1);
        assert_eq!(PaginationMeta::new(1, 25, 26).total_pages, 2);
        assert_eq!(PaginationMeta::new(3, 10, 55).total_pages, 6);
    }

    #[test]
    fn filters_normalize_blank_values() {
        let users = UsersFilter {
            search: Some("   ".to_owned()),
            ..UsersFilter::default()
        };
        assert_eq!(users.normalized_search(), None);
        let accounts = AccountsFilter {
            kind: Some(" organization ".to_owned()),
            ..AccountsFilter::default()
        };
        assert_eq!(accounts.normalized_kind().as_deref(), Some("organization"));
        let jobs = JobsFilter {
            queue: Some("default".to_owned()),
            ..JobsFilter::default()
        };
        assert_eq!(jobs.normalized_queue().as_deref(), Some("default"));
    }

    #[test]
    fn every_page_declares_its_component() {
        assert_eq!(AdminDashboardPageProps::COMPONENT, "Admin/Dashboard");
        assert_eq!(AdminUsersPageProps::COMPONENT, "Admin/Users");
        assert_eq!(AdminUserDetailPageProps::COMPONENT, "Admin/UserDetail");
        assert_eq!(AdminAccountsPageProps::COMPONENT, "Admin/Accounts");
        assert_eq!(AdminBillingPageProps::COMPONENT, "Admin/Billing");
        assert_eq!(AdminFlagsPageProps::COMPONENT, "Admin/Flags");
        assert_eq!(AdminAuditPageProps::COMPONENT, "Admin/Audit");
        assert_eq!(AdminJobsPageProps::COMPONENT, "Admin/Jobs");
        assert_eq!(AdminLeadsPageProps::COMPONENT, "Admin/Leads");
    }

    #[test]
    fn leads_filter_normalizes_blank_values() {
        let leads = LeadsFilter {
            search: Some("  ".to_owned()),
            status: Some(" paid ".to_owned()),
            page: Some(0),
            per_page: Some(500),
        };
        assert_eq!(leads.normalized_search(), None);
        assert_eq!(leads.normalized_status().as_deref(), Some("paid"));
        assert_eq!(leads.pagination().page, 1);
        assert_eq!(leads.pagination().per_page, MAX_PER_PAGE);
        assert_eq!(LeadsFilter::default().normalized_status(), None);
    }
}
