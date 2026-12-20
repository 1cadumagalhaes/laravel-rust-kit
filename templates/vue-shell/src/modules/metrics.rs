//! Live dashboard and analytics metrics queries.
//!
//! Only guaranteed template dependencies are used (`kit-core`, `laravel::db`,
//! `serde`, `serde_json`, `tracing`, `uuid`). Tenant-scoped tables run inside
//! `kit_core::tenancy::with_tenant_tx` so row-level security stays fail-closed.
//! Global `kit-flags` tables run on the default connection. Errors are logged at
//! `debug` level and degrade to zeroes/empty arrays so pages never return 500.

use std::collections::BTreeMap;

use kit_core::tenancy::{AccountId, ActorContext, with_tenant_tx};
use laravel::db;
use serde::Deserialize;
use serde_json::{Value, json};

/// Which optional kit modules are compiled into the generated application.
#[derive(Debug, Clone, Copy, Default)]
pub struct InstalledMetricsCapabilities {
    /// `kit-tenancy` is installed (`account_memberships`).
    pub tenancy: bool,
    /// `kit-billing` is installed (`billing_subscriptions`, `billing_payments`).
    pub billing: bool,
    /// `kit-storage` is installed (`storage_objects`).
    pub storage: bool,
    /// `kit-notifications` is installed.
    pub notifications: bool,
    /// `kit-api` is installed (`api_keys`).
    pub api: bool,
    /// `kit-flags` is installed (`experiments`, `experiment_exposures`, `experiment_outcomes`).
    pub flags: bool,
}

#[derive(Debug, Clone, db::FromRow)]
struct ProjectCountsRow {
    active_projects: i64,
    total_projects: i64,
}

#[derive(Debug, Clone, db::FromRow)]
struct RecentProjectRow {
    id: String,
    name: String,
    status: String,
    updated_at: String,
}

#[derive(Debug, Clone, db::FromRow)]
struct StorageStatsRow {
    objects_count: i64,
    total_bytes: i64,
}

#[derive(Debug, Clone, db::FromRow)]
struct MrrCurrencyRow {
    mrr_minor: i64,
    currency: String,
}

#[derive(Debug, Clone, db::FromRow)]
struct RevenueSeriesRow {
    label: String,
    revenue_minor: i64,
    events: i64,
}

#[derive(Debug, Clone, db::FromRow)]
struct ProviderBreakdownRow {
    provider: String,
    revenue_minor: i64,
    payments_count: i64,
    refunded_count: i64,
}

#[derive(Debug, Clone, db::FromRow)]
struct ChurnRow {
    canceled_count: i64,
    total_count: i64,
}

#[derive(Debug, Clone, db::FromRow)]
struct TimeseriesRow {
    label: String,
    revenue_minor: i64,
}

#[derive(Debug, Clone, db::FromRow)]
struct CohortRow {
    cohort: String,
    size: i64,
    w1_count: i64,
    w2_count: i64,
    w3_count: i64,
    w4_count: i64,
}

#[derive(Debug, Clone, db::FromRow)]
struct FlagStatsRow {
    active_experiments: i64,
    unique_exposed: i64,
    repeat_exposed: i64,
    unique_converted: i64,
}

#[derive(Debug, Clone, db::FromRow)]
struct ExperimentRow {
    id: String,
    experiment_key: String,
    name: String,
    status: String,
    variants: String,
}

#[derive(Debug, Clone, db::FromRow)]
struct VariantCountRow {
    experiment_id: String,
    variant_key: String,
    count: i64,
}

#[derive(Debug, Clone, Deserialize)]
struct VariantDef {
    key: String,
    #[serde(default)]
    label: Option<String>,
}

fn round1(value: f64) -> f64 {
    if value.is_finite() {
        (value * 10.0).round() / 10.0
    } else {
        0.0
    }
}

fn pct(numerator: i64, denominator: i64) -> f64 {
    if denominator <= 0 {
        0.0
    } else {
        round1((numerator as f64 / denominator as f64) * 100.0).clamp(0.0, 100.0)
    }
}

fn normalize_dashboard_range(range: &str) -> (&'static str, i32) {
    match range.trim() {
        "7d" => ("7d", 7),
        "90d" => ("90d", 90),
        _ => ("30d", 30),
    }
}

fn normalize_analytics_range(range: &str) -> (&'static str, i32) {
    match range.trim() {
        "7d" => ("7d", 7),
        "90d" => ("90d", 90),
        "12m" => ("12m", 365),
        _ => ("30d", 30),
    }
}

fn normalize_provider(provider: &str) -> &'static str {
    match provider.trim() {
        "stripe" => "stripe",
        "woovi" => "woovi",
        "polar" => "polar",
        "abacate_pay" => "abacate_pay",
        _ => "all",
    }
}

fn normalize_granularity(granularity: &str) -> &'static str {
    match granularity.trim() {
        "weekly" => "weekly",
        _ => "daily",
    }
}

/// Returns the total number of projects visible to `actor`'s active account.
pub async fn projects_count_for_actor(actor: &ActorContext) -> i64 {
    let Some(account_id) = actor.active_account_id else {
        return 0;
    };
    let account_uuid = account_id.as_uuid();
    match with_tenant_tx(account_id, async move |tx| {
        db::query!(
            tx,
            "SELECT COUNT(*)::bigint FROM projects WHERE account_id = {account_uuid}"
        )
        .scalar::<i64>()
        .await
    })
    .await
    {
        Ok(Some(count)) => count.max(0),
        Ok(None) => 0,
        Err(error) => {
            tracing::debug!(error = %error, "metrics: projects_count_for_actor failed");
            0
        }
    }
}

/// Builds the camelCase metrics payload for the signed-in dashboard page.
pub async fn dashboard_metrics_json(
    actor: &ActorContext,
    range: &str,
    caps: InstalledMetricsCapabilities,
    unread_notifications: i64,
) -> Value {
    let (range_key, days) = normalize_dashboard_range(range);
    let offset_days = (days - 1).max(0);

    let (active_projects, total_projects, recent_projects) =
        if let Some(account_id) = actor.active_account_id {
            fetch_projects_summary(account_id).await
        } else {
            (0, 0, Vec::new())
        };

    let members_count = match (caps.tenancy, actor.active_account_id) {
        (true, Some(account_id)) => fetch_members_count(account_id).await,
        _ => 0,
    };

    let (storage_objects_count, storage_bytes) = match (caps.storage, actor.active_account_id) {
        (true, Some(account_id)) => fetch_storage_stats(account_id).await,
        _ => (0, 0),
    };

    let api_keys_count = match (caps.api, actor.active_account_id) {
        (true, Some(account_id)) => fetch_api_keys_count(account_id).await,
        _ => 0,
    };

    let (mrr_minor, currency, revenue_series, provider_breakdown) =
        match (caps.billing, actor.active_account_id) {
            (true, Some(account_id)) => {
                let (mrr, curr) = fetch_mrr_and_currency(account_id, "").await;
                let series = fetch_revenue_series(account_id, offset_days).await;
                let providers = fetch_provider_breakdown(account_id, days, "").await;
                let total_rev: i64 = providers.iter().map(|row| row.revenue_minor).sum();
                let breakdown = providers
                    .into_iter()
                    .map(|row| {
                        json!({
                            "provider": row.provider,
                            "revenueMinor": row.revenue_minor,
                            "sharePct": pct(row.revenue_minor, total_rev),
                            "paymentsCount": row.payments_count,
                        })
                    })
                    .collect::<Vec<Value>>();
                (mrr, curr, series, breakdown)
            }
            _ => (0, "USD".to_owned(), Vec::new(), Vec::new()),
        };

    let feature_flag_stats = if caps.flags && actor.is_authenticated() {
        fetch_flag_stats().await
    } else {
        json!({
            "cohortRetentionPct": 0.0,
            "conversionRatePct": 0.0,
            "activeExperiments": 0,
        })
    };

    let unread = if caps.notifications {
        unread_notifications.max(0)
    } else {
        0
    };

    json!({
        "range": range_key,
        "activeProjects": active_projects,
        "totalProjects": total_projects,
        "membersCount": members_count,
        "storageObjectsCount": storage_objects_count,
        "storageBytes": storage_bytes,
        "unreadNotifications": unread,
        "apiKeysCount": api_keys_count,
        "mrrMinor": mrr_minor,
        "currency": currency,
        "revenueSeries": revenue_series,
        "providerBreakdown": provider_breakdown,
        "recentProjects": recent_projects,
        "featureFlagStats": feature_flag_stats,
    })
}

/// Builds the camelCase props payload for the `Analytics/Index` Inertia page.
pub async fn analytics_props_json(
    actor: &ActorContext,
    range: &str,
    provider: &str,
    granularity: &str,
    caps: InstalledMetricsCapabilities,
) -> Value {
    let (range_key, days) = normalize_analytics_range(range);
    let provider_key = normalize_provider(provider);
    let granularity_key = normalize_granularity(granularity);
    let provider_filter = if provider_key == "all" {
        ""
    } else {
        provider_key
    };
    let offset_days = (days - 1).max(0);

    let (mrr_minor, currency) = match (caps.billing, actor.active_account_id) {
        (true, Some(account_id)) => fetch_mrr_and_currency(account_id, provider_filter).await,
        _ => (0, "USD".to_owned()),
    };

    let (net_revenue_minor, by_provider_rows) = match (caps.billing, actor.active_account_id) {
        (true, Some(account_id)) => {
            let rows = fetch_provider_breakdown(account_id, days, provider_filter).await;
            let net: i64 = rows.iter().map(|row| row.revenue_minor).sum();
            (net, rows)
        }
        _ => (0, Vec::new()),
    };

    let churn_rate_pct = match (caps.billing, actor.active_account_id) {
        (true, Some(account_id)) => fetch_churn_rate_pct(account_id, provider_filter).await,
        _ => 0.0,
    };

    let active_users = match (caps.tenancy, actor.active_account_id) {
        (true, Some(account_id)) => fetch_members_count(account_id).await,
        _ => 0,
    };

    let arpu_minor = if active_users > 0 {
        mrr_minor / active_users
    } else {
        0
    };

    let flag_stats_raw = if caps.flags && actor.is_authenticated() {
        fetch_flag_stats_raw().await
    } else {
        FlagStatsRow {
            active_experiments: 0,
            unique_exposed: 0,
            repeat_exposed: 0,
            unique_converted: 0,
        }
    };
    let conversion_rate_pct = pct(
        flag_stats_raw.unique_converted,
        flag_stats_raw.unique_exposed,
    );

    let timeseries = match (caps.billing, actor.active_account_id) {
        (true, Some(account_id)) => {
            fetch_analytics_timeseries(account_id, offset_days, provider_filter, granularity_key)
                .await
        }
        _ => Vec::new(),
    };

    let total_projects = if let Some(account_id) = actor.active_account_id {
        fetch_projects_summary(account_id).await.1
    } else {
        0
    };

    let total_rev: i64 = by_provider_rows.iter().map(|row| row.revenue_minor).sum();
    let total_payments: i64 = by_provider_rows.iter().map(|row| row.payments_count).sum();

    let by_provider = by_provider_rows
        .into_iter()
        .map(|row| {
            json!({
                "provider": row.provider,
                "revenueMinor": row.revenue_minor,
                "paymentsCount": row.payments_count,
                "refundRatePct": pct(row.refunded_count, row.payments_count),
                "sharePct": pct(row.revenue_minor, total_rev),
            })
        })
        .collect::<Vec<Value>>();

    let funnel_base = active_users
        .max(total_projects)
        .max(flag_stats_raw.unique_exposed)
        .max(total_payments);
    let funnel = vec![
        json!({
            "step": "Members",
            "count": active_users,
            "ratePct": pct(active_users, funnel_base),
        }),
        json!({
            "step": "Projects",
            "count": total_projects,
            "ratePct": pct(total_projects, funnel_base),
        }),
        json!({
            "step": "Exposed",
            "count": flag_stats_raw.unique_exposed,
            "ratePct": pct(flag_stats_raw.unique_exposed, funnel_base),
        }),
        json!({
            "step": "Converted",
            "count": flag_stats_raw.unique_converted,
            "ratePct": pct(flag_stats_raw.unique_converted, funnel_base),
        }),
    ];

    let cohorts = match (caps.tenancy, actor.active_account_id) {
        (true, Some(account_id)) => fetch_cohorts(account_id).await,
        _ => Vec::new(),
    };

    let experiments = if caps.flags && actor.is_authenticated() {
        fetch_experiments_summary().await
    } else {
        Vec::new()
    };

    json!({
        "filters": {
            "range": range_key,
            "provider": provider_key,
            "granularity": granularity_key,
        },
        "kpis": {
            "mrrMinor": mrr_minor,
            "arpuMinor": arpu_minor,
            "churnRatePct": churn_rate_pct,
            "conversionRatePct": conversion_rate_pct,
            "activeUsers": active_users,
            "netRevenueMinor": net_revenue_minor,
            "currency": currency,
        },
        "timeseries": timeseries,
        "funnel": funnel,
        "byProvider": by_provider,
        "cohorts": cohorts,
        "experiments": experiments,
    })
}

async fn fetch_projects_summary(account_id: AccountId) -> (i64, i64, Vec<Value>) {
    let account_uuid = account_id.as_uuid();
    let counts = match with_tenant_tx(account_id, async move |tx| {
        db::query!(
            tx,
            "SELECT COUNT(*) FILTER (WHERE status = 'active')::bigint AS active_projects, \
                    COUNT(*)::bigint AS total_projects \
             FROM projects \
             WHERE account_id = {account_uuid}"
        )
        .select_one_as::<ProjectCountsRow>()
        .await
    })
    .await
    {
        Ok(Some(row)) => (row.active_projects.max(0), row.total_projects.max(0)),
        Ok(None) => (0, 0),
        Err(error) => {
            tracing::debug!(error = %error, "metrics: projects count query failed");
            (0, 0)
        }
    };

    let recent_rows = match with_tenant_tx(account_id, async move |tx| {
        db::query!(
            tx,
            "SELECT id::text AS id, name, status, \
                    to_char(updated_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') AS updated_at \
             FROM projects \
             WHERE account_id = {account_uuid} \
             ORDER BY updated_at DESC, id DESC \
             LIMIT 5"
        )
        .select_as::<RecentProjectRow>()
        .await
    })
    .await
    {
        Ok(rows) => rows,
        Err(error) => {
            tracing::debug!(error = %error, "metrics: recent projects query failed");
            Vec::new()
        }
    };

    let recent = recent_rows
        .into_iter()
        .map(|row| {
            json!({
                "id": row.id,
                "name": row.name,
                "status": row.status,
                "updatedAt": row.updated_at,
            })
        })
        .collect();

    (counts.0, counts.1, recent)
}

async fn fetch_members_count(account_id: AccountId) -> i64 {
    let account_uuid = account_id.as_uuid();
    match with_tenant_tx(account_id, async move |tx| {
        db::query!(
            tx,
            "SELECT COUNT(DISTINCT user_id)::bigint \
             FROM account_memberships \
             WHERE account_id = {account_uuid}"
        )
        .scalar::<i64>()
        .await
    })
    .await
    {
        Ok(Some(count)) => count.max(0),
        Ok(None) => 0,
        Err(error) => {
            tracing::debug!(error = %error, "metrics: account_memberships query failed");
            0
        }
    }
}

async fn fetch_storage_stats(account_id: AccountId) -> (i64, i64) {
    let account_uuid = account_id.as_uuid();
    match with_tenant_tx(account_id, async move |tx| {
        db::query!(
            tx,
            "SELECT COUNT(*)::bigint AS objects_count, \
                    COALESCE(SUM(size_bytes), 0)::bigint AS total_bytes \
             FROM storage_objects \
             WHERE account_id = {account_uuid}"
        )
        .select_one_as::<StorageStatsRow>()
        .await
    })
    .await
    {
        Ok(Some(row)) => (row.objects_count.max(0), row.total_bytes.max(0)),
        Ok(None) => (0, 0),
        Err(error) => {
            tracing::debug!(error = %error, "metrics: storage_objects query failed");
            (0, 0)
        }
    }
}

async fn fetch_api_keys_count(account_id: AccountId) -> i64 {
    let account_uuid = account_id.as_uuid();
    match with_tenant_tx(account_id, async move |tx| {
        db::query!(
            tx,
            "SELECT COUNT(*)::bigint \
             FROM api_keys \
             WHERE account_id = {account_uuid} AND revoked_at IS NULL"
        )
        .scalar::<i64>()
        .await
    })
    .await
    {
        Ok(Some(count)) => count.max(0),
        Ok(None) => 0,
        Err(error) => {
            tracing::debug!(error = %error, "metrics: api_keys query failed");
            0
        }
    }
}

async fn fetch_mrr_and_currency(account_id: AccountId, provider_filter: &str) -> (i64, String) {
    let account_uuid = account_id.as_uuid();
    let provider_owned = provider_filter.to_owned();
    let row = match with_tenant_tx(account_id, async move |tx| {
        db::query!(
            tx,
            "SELECT COALESCE(SUM( \
                CASE interval \
                    WHEN 'annually' THEN amount_minor / 12 \
                    WHEN 'semiannually' THEN amount_minor / 6 \
                    WHEN 'quarterly' THEN amount_minor / 3 \
                    WHEN 'weekly' THEN amount_minor * 4 \
                    WHEN 'monthly' THEN amount_minor \
                    ELSE 0 \
                END \
             ), 0)::bigint AS mrr_minor, \
             COALESCE(( \
                SELECT btrim(currency) \
                FROM billing_subscriptions \
                WHERE account_id = {account_uuid} \
                  AND status IN ('active', 'trialing') \
                  AND ({provider_owned} = '' OR provider = {provider_owned}) \
                ORDER BY updated_at DESC, id DESC \
                LIMIT 1 \
             ), ( \
                SELECT btrim(currency) \
                FROM billing_payments \
                WHERE account_id = {account_uuid} \
                  AND kind <> 'refund' \
                  AND status IN ('succeeded', 'partially_refunded', 'refunded') \
                  AND ({provider_owned} = '' OR provider = {provider_owned}) \
                ORDER BY COALESCE(paid_at, created_at) DESC, id DESC \
                LIMIT 1 \
             ), 'USD') AS currency \
             FROM billing_subscriptions \
             WHERE account_id = {account_uuid} \
               AND status IN ('active', 'trialing') \
               AND ({provider_owned} = '' OR provider = {provider_owned})"
        )
        .select_one_as::<MrrCurrencyRow>()
        .await
    })
    .await
    {
        Ok(Some(row)) => row,
        Ok(None) => MrrCurrencyRow {
            mrr_minor: 0,
            currency: "USD".to_owned(),
        },
        Err(error) => {
            tracing::debug!(error = %error, "metrics: billing_subscriptions MRR query failed");
            MrrCurrencyRow {
                mrr_minor: 0,
                currency: "USD".to_owned(),
            }
        }
    };

    let currency = if row.currency.trim().is_empty() {
        "USD".to_owned()
    } else {
        row.currency.trim().to_owned()
    };
    (row.mrr_minor.max(0), currency)
}

async fn fetch_revenue_series(account_id: AccountId, offset_days: i32) -> Vec<Value> {
    let account_uuid = account_id.as_uuid();
    let rows = match with_tenant_tx(account_id, async move |tx| {
        db::query!(
            tx,
            "WITH days AS ( \
                SELECT generate_series( \
                    date_trunc('day', now() AT TIME ZONE 'UTC') - make_interval(days => {offset_days}), \
                    date_trunc('day', now() AT TIME ZONE 'UTC'), \
                    interval '1 day' \
                )::date AS bucket_day \
             ), \
             agg AS ( \
                SELECT (COALESCE(paid_at, created_at) AT TIME ZONE 'UTC')::date AS bucket_day, \
                       COALESCE(SUM(amount_minor - refunded_minor), 0)::bigint AS revenue_minor, \
                       COUNT(*)::bigint AS events \
                FROM billing_payments \
                WHERE account_id = {account_uuid} \
                  AND kind <> 'refund' \
                  AND status IN ('succeeded', 'partially_refunded', 'refunded') \
                  AND COALESCE(paid_at, created_at) >= \
                      (date_trunc('day', now() AT TIME ZONE 'UTC') AT TIME ZONE 'UTC') - make_interval(days => {offset_days}) \
                GROUP BY 1 \
             ) \
             SELECT to_char(days.bucket_day, 'YYYY-MM-DD') AS label, \
                    COALESCE(agg.revenue_minor, 0)::bigint AS revenue_minor, \
                    COALESCE(agg.events, 0)::bigint AS events \
             FROM days \
             LEFT JOIN agg ON agg.bucket_day = days.bucket_day \
             ORDER BY days.bucket_day ASC"
        )
        .select_as::<RevenueSeriesRow>()
        .await
    })
    .await
    {
        Ok(rows) => rows,
        Err(error) => {
            tracing::debug!(error = %error, "metrics: revenue_series query failed");
            Vec::new()
        }
    };

    rows.into_iter()
        .map(|row| {
            json!({
                "label": row.label,
                "revenueMinor": row.revenue_minor,
                "events": row.events,
            })
        })
        .collect()
}

async fn fetch_provider_breakdown(
    account_id: AccountId,
    days: i32,
    provider_filter: &str,
) -> Vec<ProviderBreakdownRow> {
    let account_uuid = account_id.as_uuid();
    let provider_owned = provider_filter.to_owned();
    match with_tenant_tx(account_id, async move |tx| {
        db::query!(
            tx,
            "SELECT provider, \
                    COALESCE(SUM(CASE \
                        WHEN status IN ('succeeded', 'partially_refunded', 'refunded') \
                        THEN amount_minor - refunded_minor \
                        ELSE 0 \
                    END), 0)::bigint AS revenue_minor, \
                    COUNT(*) FILTER (WHERE status IN ('succeeded', 'partially_refunded', 'refunded'))::bigint AS payments_count, \
                    COUNT(*) FILTER (WHERE status IN ('partially_refunded', 'refunded'))::bigint AS refunded_count \
             FROM billing_payments \
             WHERE account_id = {account_uuid} \
               AND kind <> 'refund' \
               AND COALESCE(paid_at, created_at) >= now() - make_interval(days => {days}) \
               AND ({provider_owned} = '' OR provider = {provider_owned}) \
             GROUP BY provider \
             ORDER BY revenue_minor DESC, provider ASC"
        )
        .select_as::<ProviderBreakdownRow>()
        .await
    })
    .await
    {
        Ok(rows) => rows,
        Err(error) => {
            tracing::debug!(error = %error, "metrics: provider_breakdown query failed");
            Vec::new()
        }
    }
}

async fn fetch_churn_rate_pct(account_id: AccountId, provider_filter: &str) -> f64 {
    let account_uuid = account_id.as_uuid();
    let provider_owned = provider_filter.to_owned();
    match with_tenant_tx(account_id, async move |tx| {
        db::query!(
            tx,
            "SELECT COUNT(*) FILTER (WHERE status = 'canceled')::bigint AS canceled_count, \
                    COUNT(*) FILTER (WHERE status <> 'incomplete')::bigint AS total_count \
             FROM billing_subscriptions \
             WHERE account_id = {account_uuid} \
               AND ({provider_owned} = '' OR provider = {provider_owned})"
        )
        .select_one_as::<ChurnRow>()
        .await
    })
    .await
    {
        Ok(Some(row)) => pct(row.canceled_count, row.total_count),
        Ok(None) => 0.0,
        Err(error) => {
            tracing::debug!(error = %error, "metrics: churn query failed");
            0.0
        }
    }
}

async fn fetch_analytics_timeseries(
    account_id: AccountId,
    offset_days: i32,
    provider_filter: &str,
    granularity: &str,
) -> Vec<Value> {
    let account_uuid = account_id.as_uuid();
    let provider_owned = provider_filter.to_owned();
    let result = if granularity == "weekly" {
        with_tenant_tx(account_id, async move |tx| {
            db::query!(
                tx,
                "WITH buckets AS ( \
                    SELECT generate_series( \
                        date_trunc('week', (now() AT TIME ZONE 'UTC') - make_interval(days => {offset_days})), \
                        date_trunc('week', now() AT TIME ZONE 'UTC'), \
                        interval '1 week' \
                    )::date AS bucket_day \
                 ), \
                 agg AS ( \
                    SELECT date_trunc('week', COALESCE(paid_at, created_at) AT TIME ZONE 'UTC')::date AS bucket_day, \
                           COALESCE(SUM(CASE \
                               WHEN status IN ('succeeded', 'partially_refunded', 'refunded') \
                               THEN amount_minor - refunded_minor \
                               ELSE 0 \
                           END), 0)::bigint AS revenue_minor \
                    FROM billing_payments \
                    WHERE account_id = {account_uuid} \
                      AND kind <> 'refund' \
                      AND ({provider_owned} = '' OR provider = {provider_owned}) \
                      AND COALESCE(paid_at, created_at) >= \
                          (date_trunc('week', (now() AT TIME ZONE 'UTC') - make_interval(days => {offset_days})) AT TIME ZONE 'UTC') \
                    GROUP BY 1 \
                 ) \
                 SELECT to_char(buckets.bucket_day, 'YYYY-MM-DD') AS label, \
                        COALESCE(agg.revenue_minor, 0)::bigint AS revenue_minor \
                 FROM buckets \
                 LEFT JOIN agg ON agg.bucket_day = buckets.bucket_day \
                 ORDER BY buckets.bucket_day ASC"
            )
            .select_as::<TimeseriesRow>()
            .await
        })
        .await
    } else {
        with_tenant_tx(account_id, async move |tx| {
            db::query!(
                tx,
                "WITH buckets AS ( \
                    SELECT generate_series( \
                        date_trunc('day', now() AT TIME ZONE 'UTC') - make_interval(days => {offset_days}), \
                        date_trunc('day', now() AT TIME ZONE 'UTC'), \
                        interval '1 day' \
                    )::date AS bucket_day \
                 ), \
                 agg AS ( \
                    SELECT (COALESCE(paid_at, created_at) AT TIME ZONE 'UTC')::date AS bucket_day, \
                           COALESCE(SUM(CASE \
                               WHEN status IN ('succeeded', 'partially_refunded', 'refunded') \
                               THEN amount_minor - refunded_minor \
                               ELSE 0 \
                           END), 0)::bigint AS revenue_minor \
                    FROM billing_payments \
                    WHERE account_id = {account_uuid} \
                      AND kind <> 'refund' \
                      AND ({provider_owned} = '' OR provider = {provider_owned}) \
                      AND COALESCE(paid_at, created_at) >= \
                          (date_trunc('day', now() AT TIME ZONE 'UTC') AT TIME ZONE 'UTC') - make_interval(days => {offset_days}) \
                    GROUP BY 1 \
                 ) \
                 SELECT to_char(buckets.bucket_day, 'YYYY-MM-DD') AS label, \
                        COALESCE(agg.revenue_minor, 0)::bigint AS revenue_minor \
                 FROM buckets \
                 LEFT JOIN agg ON agg.bucket_day = buckets.bucket_day \
                 ORDER BY buckets.bucket_day ASC"
            )
            .select_as::<TimeseriesRow>()
            .await
        })
        .await
    };

    match result {
        Ok(rows) => rows
            .into_iter()
            .map(|row| {
                json!({
                    "label": row.label,
                    "revenueMinor": row.revenue_minor,
                    "activeUsers": 0,
                    "conversions": 0,
                })
            })
            .collect(),
        Err(error) => {
            tracing::debug!(error = %error, "metrics: analytics timeseries query failed");
            Vec::new()
        }
    }
}

async fn fetch_cohorts(account_id: AccountId) -> Vec<Value> {
    let account_uuid = account_id.as_uuid();
    let rows = match with_tenant_tx(account_id, async move |tx| {
        db::query!(
            tx,
            "SELECT to_char(date_trunc('week', created_at AT TIME ZONE 'UTC'), 'YYYY-MM-DD') AS cohort, \
                    COUNT(DISTINCT user_id)::bigint AS size, \
                    COUNT(DISTINCT user_id) FILTER (WHERE updated_at >= created_at + interval '7 days')::bigint AS w1_count, \
                    COUNT(DISTINCT user_id) FILTER (WHERE updated_at >= created_at + interval '14 days')::bigint AS w2_count, \
                    COUNT(DISTINCT user_id) FILTER (WHERE updated_at >= created_at + interval '21 days')::bigint AS w3_count, \
                    COUNT(DISTINCT user_id) FILTER (WHERE updated_at >= created_at + interval '28 days')::bigint AS w4_count \
             FROM account_memberships \
             WHERE account_id = {account_uuid} \
               AND created_at >= now() - interval '8 weeks' \
             GROUP BY 1 \
             ORDER BY 1 ASC"
        )
        .select_as::<CohortRow>()
        .await
    })
    .await
    {
        Ok(rows) => rows,
        Err(error) => {
            tracing::debug!(error = %error, "metrics: cohorts query failed");
            Vec::new()
        }
    };

    rows.into_iter()
        .map(|row| {
            json!({
                "cohort": row.cohort,
                "size": row.size.max(0),
                "w1": pct(row.w1_count, row.size),
                "w2": pct(row.w2_count, row.size),
                "w3": pct(row.w3_count, row.size),
                "w4": pct(row.w4_count, row.size),
            })
        })
        .collect()
}

async fn fetch_flag_stats_raw() -> FlagStatsRow {
    match db::query!(
        "SELECT (SELECT COUNT(*)::bigint FROM experiments WHERE status = 'running') AS active_experiments, \
                (SELECT COUNT(DISTINCT (experiment_id, subject_type, subject_key))::bigint FROM experiment_exposures) AS unique_exposed, \
                (SELECT COUNT(DISTINCT (experiment_id, subject_type, subject_key))::bigint FROM experiment_exposures WHERE exposure_count > 1) AS repeat_exposed, \
                (SELECT COUNT(DISTINCT (experiment_id, subject_type, subject_key))::bigint FROM experiment_outcomes) AS unique_converted"
    )
    .select_one_as::<FlagStatsRow>()
    .await
    {
        Ok(Some(row)) => row,
        Ok(None) => FlagStatsRow {
            active_experiments: 0,
            unique_exposed: 0,
            repeat_exposed: 0,
            unique_converted: 0,
        },
        Err(error) => {
            tracing::debug!(error = %error, "metrics: flag stats query failed");
            FlagStatsRow {
                active_experiments: 0,
                unique_exposed: 0,
                repeat_exposed: 0,
                unique_converted: 0,
            }
        }
    }
}

async fn fetch_flag_stats() -> Value {
    let row = fetch_flag_stats_raw().await;
    json!({
        "cohortRetentionPct": pct(row.repeat_exposed, row.unique_exposed),
        "conversionRatePct": pct(row.unique_converted, row.unique_exposed),
        "activeExperiments": row.active_experiments.max(0),
    })
}

async fn fetch_experiments_summary() -> Vec<Value> {
    let experiments = match db::query!(
        "SELECT id::text AS id, experiment_key, name, status, variants::text AS variants \
         FROM experiments \
         ORDER BY experiment_key ASC"
    )
    .select_as::<ExperimentRow>()
    .await
    {
        Ok(rows) => rows,
        Err(error) => {
            tracing::debug!(error = %error, "metrics: experiments list query failed");
            return Vec::new();
        }
    };

    let exposure_rows = match db::query!(
        "SELECT experiment_id::text AS experiment_id, variant_key, COUNT(*)::bigint AS count \
         FROM experiment_exposures \
         GROUP BY 1, 2"
    )
    .select_as::<VariantCountRow>()
    .await
    {
        Ok(rows) => rows,
        Err(error) => {
            tracing::debug!(error = %error, "metrics: experiment_exposures query failed");
            Vec::new()
        }
    };

    let outcome_rows = match db::query!(
        "SELECT experiment_id::text AS experiment_id, variant_key, \
                COUNT(DISTINCT (subject_type, subject_key))::bigint AS count \
         FROM experiment_outcomes \
         GROUP BY 1, 2"
    )
    .select_as::<VariantCountRow>()
    .await
    {
        Ok(rows) => rows,
        Err(error) => {
            tracing::debug!(error = %error, "metrics: experiment_outcomes query failed");
            Vec::new()
        }
    };

    let mut exposures: BTreeMap<(String, String), i64> = BTreeMap::new();
    for row in exposure_rows {
        exposures.insert((row.experiment_id, row.variant_key), row.count.max(0));
    }
    let mut outcomes: BTreeMap<(String, String), i64> = BTreeMap::new();
    for row in outcome_rows {
        outcomes.insert((row.experiment_id, row.variant_key), row.count.max(0));
    }

    experiments
        .into_iter()
        .map(|exp| {
            let defs: Vec<VariantDef> = serde_json::from_str(&exp.variants).unwrap_or_default();
            let mut total_exposures = 0_i64;
            let variants = defs
                .into_iter()
                .map(|def| {
                    let key_pair = (exp.id.clone(), def.key.clone());
                    let exp_count = exposures.get(&key_pair).copied().unwrap_or(0);
                    let conv_count = outcomes.get(&key_pair).copied().unwrap_or(0);
                    total_exposures += exp_count;
                    let label = def
                        .label
                        .filter(|value| !value.trim().is_empty())
                        .unwrap_or_else(|| def.key.clone());
                    json!({
                        "key": def.key,
                        "label": label,
                        "exposures": exp_count,
                        "conversions": conv_count,
                        "conversionRatePct": pct(conv_count, exp_count),
                    })
                })
                .collect::<Vec<Value>>();

            json!({
                "experimentKey": exp.experiment_key,
                "name": exp.name,
                "status": exp.status,
                "totalExposures": total_exposures,
                "variants": variants,
            })
        })
        .collect()
}
