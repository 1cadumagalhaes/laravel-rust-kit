import { useState } from 'react';
import { Head, router } from '@inertiajs/react';
import { Download } from 'lucide-react';
import {
  Badge,
  Button,
  Card,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
  Label,
  Select,
  Table,
  type SelectOption,
} from '@/components/ui';
import { AreaLineChart, type AreaLinePoint } from '@/components/charts/AreaLineChart';
import { BarBreakdownChart, type BarBreakdownItem } from '@/components/charts/BarBreakdownChart';
import { useI18n } from '@/hooks/useI18n';
import AppLayout from '@/layouts/AppLayout';
import { cn } from '@/lib/utils';
import type { AnalyticsPageProps } from '@/types/pages';

type TimeseriesMetric = 'revenueMinor' | 'activeUsers' | 'conversions';
type BadgeVariant = 'default' | 'secondary' | 'outline' | 'success' | 'warning';

interface KpiCard {
  label: string;
  value: string;
}

interface MetricTab {
  id: TimeseriesMetric;
  label: string;
}

function formatPct(value: number): string {
  return `${Number.isFinite(value) ? value.toFixed(1) : '0.0'}%`;
}

function clampPct(value: number): number {
  if (!Number.isFinite(value)) {
    return 0;
  }
  return Math.min(100, Math.max(0, value));
}

function providerLabel(provider: string): string {
  switch (provider) {
    case 'stripe':
      return 'Stripe';
    case 'woovi':
      return 'Woovi';
    case 'polar':
      return 'Polar';
    case 'abacate_pay':
      return 'AbacatePay';
    default:
      return provider;
  }
}

function cohortTint(pct: number): string {
  const alpha = Math.round(clampPct(pct) * 0.35);
  return `color-mix(in srgb, var(--primary) ${alpha}%, transparent)`;
}

function variantMaxRate(
  variants: AnalyticsPageProps['experiments'][number]['variants'],
): number {
  let max = 0;
  for (const variant of variants) {
    if (variant.conversionRatePct > max) {
      max = variant.conversionRatePct;
    }
  }
  return max > 0 ? max : 1;
}

function csvEscape(raw: string | number): string {
  const str = String(raw);
  /** Only text cells are sanitized: numbers must keep their leading `-`. */
  const formulaSafe = typeof raw === 'string' && /^[=+\-@\t\r]/.test(str) ? `'${str}` : str;
  if (/[",\r\n]/.test(formulaSafe)) {
    return `"${formulaSafe.replace(/"/g, '""')}"`;
  }
  return formulaSafe;
}

export default function Analytics(props: AnalyticsPageProps) {
  const { t, formatMoney, formatNumber } = useI18n();

  const [activeMetric, setActiveMetric] = useState<TimeseriesMetric>('revenueMinor');

  const rangeOptions: SelectOption[] = [
    { value: '7d', label: t('analytics.filters.range7d') },
    { value: '30d', label: t('analytics.filters.range30d') },
    { value: '90d', label: t('analytics.filters.range90d') },
    { value: '12m', label: t('analytics.filters.range12m') },
  ];

  const providerOptions: SelectOption[] = [
    { value: 'all', label: t('analytics.filters.allProviders') },
    { value: 'stripe', label: 'Stripe' },
    { value: 'woovi', label: 'Woovi' },
    { value: 'polar', label: 'Polar' },
    { value: 'abacate_pay', label: 'AbacatePay' },
  ];

  const granularityOptions: SelectOption[] = [
    { value: 'daily', label: t('analytics.filters.daily') },
    { value: 'weekly', label: t('analytics.filters.weekly') },
  ];

  const metricTabs: MetricTab[] = [
    { id: 'revenueMinor', label: t('analytics.charts.metricRevenue') },
    { id: 'activeUsers', label: t('analytics.charts.metricUsers') },
    { id: 'conversions', label: t('analytics.charts.metricConversions') },
  ];

  function updateFilters(patch: Partial<AnalyticsPageProps['filters']>): void {
    const next = {
      range: patch.range ?? props.filters.range,
      provider: patch.provider ?? props.filters.provider,
      granularity: patch.granularity ?? props.filters.granularity,
    };
    router.get('/analytics', next, { preserveState: true, preserveScroll: true });
  }

  function formatMoneyValue(minorUnits: number): string {
    return formatMoney({ minorUnits, currency: props.kpis.currency });
  }

  function funnelStepLabel(raw: string): string {
    switch (raw.trim().toLowerCase()) {
      case 'members':
        return t('nav.members');
      case 'projects':
        return t('nav.projects');
      case 'exposed':
        return t('analytics.experiments.colExposures');
      case 'converted':
        return t('analytics.experiments.colConversions');
      default:
        return raw;
    }
  }

  function experimentStatusMeta(status: string): { label: string; variant: BadgeVariant } {
    switch (status) {
      case 'running':
        return { label: t('analytics.experiments.statusRunning'), variant: 'success' };
      case 'paused':
        return { label: t('analytics.experiments.statusPaused'), variant: 'warning' };
      case 'completed':
        return { label: t('analytics.experiments.statusCompleted'), variant: 'default' };
      case 'draft':
      default:
        return { label: t('analytics.experiments.statusDraft'), variant: 'outline' };
    }
  }

  const kpiCards: KpiCard[] = [
    { label: t('analytics.kpi.mrr'), value: formatMoneyValue(props.kpis.mrrMinor) },
    { label: t('analytics.kpi.arpu'), value: formatMoneyValue(props.kpis.arpuMinor) },
    { label: t('analytics.kpi.churnRate'), value: formatPct(props.kpis.churnRatePct) },
    { label: t('analytics.kpi.conversionRate'), value: formatPct(props.kpis.conversionRatePct) },
    { label: t('analytics.kpi.activeUsers'), value: formatNumber(props.kpis.activeUsers) },
    { label: t('analytics.kpi.netRevenue'), value: formatMoneyValue(props.kpis.netRevenueMinor) },
  ];

  const timeseriesData: AreaLinePoint[] = props.timeseries.map((point) => ({
    label: point.label,
    value: point[activeMetric],
  }));

  const timeseriesFormat = (value: number): string =>
    activeMetric === 'revenueMinor' ? formatMoneyValue(value) : formatNumber(value);

  const activeMetricLabel =
    metricTabs.find((tab) => tab.id === activeMetric)?.label ?? '';

  const providerChartData: BarBreakdownItem[] = props.byProvider.map((entry) => ({
    label: providerLabel(entry.provider),
    value: entry.revenueMinor,
    meta: `${formatPct(entry.sharePct)} · ${formatNumber(entry.paymentsCount)}`,
  }));

  const maxFunnelCount = (() => {
    let max = 0;
    for (const step of props.funnel) {
      if (step.count > max) {
        max = step.count;
      }
    }
    return max > 0 ? max : 1;
  })();

  function exportCsv(): void {
    if (typeof window === 'undefined' || typeof document === 'undefined') {
      return;
    }
    const rows: string[] = [
      [
        'section',
        'label',
        'revenue_minor',
        'currency',
        'active_users',
        'conversions',
        'payments',
        'refund_rate_pct',
        'share_pct',
      ]
        .map(csvEscape)
        .join(','),
    ];

    for (const point of props.timeseries) {
      rows.push(
        [
          'timeseries',
          point.label,
          point.revenueMinor,
          props.kpis.currency,
          point.activeUsers,
          point.conversions,
          '',
          '',
          '',
        ]
          .map(csvEscape)
          .join(','),
      );
    }

    for (const entry of props.byProvider) {
      rows.push(
        [
          'provider',
          entry.provider,
          entry.revenueMinor,
          props.kpis.currency,
          '',
          '',
          entry.paymentsCount,
          entry.refundRatePct.toFixed(2),
          entry.sharePct.toFixed(2),
        ]
          .map(csvEscape)
          .join(','),
      );
    }

    const csvContent = rows.join('\r\n');
    const blob = new Blob([csvContent], { type: 'text/csv;charset=utf-8;' });
    const url = URL.createObjectURL(blob);
    const link = document.createElement('a');
    const safeRange = props.filters.range.replace(/[^a-zA-Z0-9_-]/g, '');
    const safeProvider = props.filters.provider.replace(/[^a-zA-Z0-9_-]/g, '');
    link.href = url;
    link.setAttribute(
      'download',
      `analytics-${safeRange || 'range'}-${safeProvider || 'all'}.csv`,
    );
    document.body.appendChild(link);
    link.click();
    document.body.removeChild(link);
    /** Defer the revoke so Safari and Firefox do not abort the download. */
    window.setTimeout(() => URL.revokeObjectURL(url), 1000);
  }

  return (
    <AppLayout>
      <Head title={t('analytics.title')} />

      <div className="grid min-w-0 gap-6">
        <header className="flex flex-col gap-3 sm:flex-row sm:items-start sm:justify-between">
          <div className="grid min-w-0 gap-1">
            <h1 className="text-2xl font-semibold tracking-tight text-foreground">
              {t('analytics.title')}
            </h1>
            <p className="text-sm text-muted-foreground">{t('analytics.description')}</p>
          </div>

          <Button type="button" variant="outline" onClick={exportCsv}>
            <Download className="size-4 shrink-0" aria-hidden="true" />
            {t('analytics.exportCsv')}
          </Button>
        </header>

        <Card className="min-w-0">
          <CardContent className="grid min-w-0 gap-4 p-4 sm:grid-cols-3">
            <div className="grid min-w-0 gap-1.5">
              <Label htmlFor="analytics-range">{t('analytics.filters.range')}</Label>
              <Select
                id="analytics-range"
                value={props.filters.range}
                onValueChange={(value) => {
                  if (value) {
                    updateFilters({ range: value });
                  }
                }}
                options={rangeOptions}
              />
            </div>

            <div className="grid min-w-0 gap-1.5">
              <Label htmlFor="analytics-provider">{t('analytics.filters.provider')}</Label>
              <Select
                id="analytics-provider"
                value={props.filters.provider}
                onValueChange={(value) => {
                  if (value) {
                    updateFilters({ provider: value });
                  }
                }}
                options={providerOptions}
              />
            </div>

            <div className="grid min-w-0 gap-1.5">
              <Label htmlFor="analytics-granularity">{t('analytics.filters.granularity')}</Label>
              <Select
                id="analytics-granularity"
                value={props.filters.granularity}
                onValueChange={(value) => {
                  if (value) {
                    updateFilters({ granularity: value });
                  }
                }}
                options={granularityOptions}
              />
            </div>
          </CardContent>
        </Card>

        <section className="grid min-w-0 gap-4 sm:grid-cols-2 lg:grid-cols-3">
          {kpiCards.map((kpi) => (
            <Card key={kpi.label} className="min-w-0">
              <CardContent className="grid min-w-0 gap-1 p-5">
                <p className="text-xs font-medium text-muted-foreground">{kpi.label}</p>
                <p className="text-2xl font-semibold tracking-tight text-foreground tabular-nums">
                  {kpi.value}
                </p>
              </CardContent>
            </Card>
          ))}
        </section>

        <Card className="min-w-0">
          <CardHeader className="flex flex-col gap-3 sm:flex-row sm:items-start sm:justify-between">
            <div className="grid min-w-0 gap-1">
              <CardTitle as="h2" className="text-base">
                {t('analytics.charts.timeseriesTitle')}
              </CardTitle>
              <CardDescription>{t('analytics.charts.timeseriesDescription')}</CardDescription>
            </div>

            <div
              role="group"
              aria-label={t('analytics.charts.timeseriesTitle')}
              className="inline-flex flex-wrap rounded-lg border border-border bg-muted p-0.5"
            >
              {metricTabs.map((tab) => (
                <button
                  key={tab.id}
                  type="button"
                  aria-pressed={activeMetric === tab.id}
                  className={cn(
                    'min-h-10 rounded-md px-3 text-xs font-medium transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring',
                    activeMetric === tab.id
                      ? 'bg-background text-foreground shadow-sm'
                      : 'text-muted-foreground hover:text-foreground',
                  )}
                  onClick={() => setActiveMetric(tab.id)}
                >
                  {tab.label}
                </button>
              ))}
            </div>
          </CardHeader>
          <CardContent className="min-w-0">
            <AreaLineChart
              data={timeseriesData}
              ariaLabel={t('analytics.charts.timeseriesTitle')}
              formatValue={timeseriesFormat}
              emptyLabel={t('analytics.empty')}
              valueLabel={activeMetricLabel}
            />
          </CardContent>
        </Card>

        <div className="grid min-w-0 gap-4 lg:grid-cols-2">
          <Card className="min-w-0">
            <CardHeader>
              <CardTitle as="h2" className="text-base">
                {t('analytics.funnel.title')}
              </CardTitle>
              <CardDescription>{t('analytics.funnel.description')}</CardDescription>
            </CardHeader>
            <CardContent className="min-w-0">
              {props.funnel.length === 0 ? (
                <p className="rounded-lg border border-dashed border-border px-4 py-10 text-center text-sm text-muted-foreground">
                  {t('analytics.funnel.empty')}
                </p>
              ) : (
                <ul className="grid min-w-0 gap-3.5">
                  {props.funnel.map((step) => (
                    <li key={step.step} className="grid min-w-0 gap-1.5">
                      <div className="flex flex-wrap items-baseline justify-between gap-2 text-sm">
                        <span className="font-medium text-foreground">
                          {funnelStepLabel(step.step)}
                        </span>
                        <span className="flex items-baseline gap-2 tabular-nums">
                          <span className="font-semibold text-foreground">
                            {formatNumber(step.count)}
                          </span>
                          <span className="text-xs text-muted-foreground">
                            {step.ratePct.toFixed(1)}
                            {t('analytics.funnel.conversionSuffix')}
                          </span>
                        </span>
                      </div>
                      <div
                        className="h-2.5 w-full overflow-hidden rounded-full bg-muted"
                        aria-hidden="true"
                      >
                        <div
                          className="h-full rounded-full bg-primary transition-[width] duration-300 ease-out"
                          style={{
                            width: `${Math.min(100, Math.max(2, (step.count / maxFunnelCount) * 100))}%`,
                          }}
                        />
                      </div>
                    </li>
                  ))}
                </ul>
              )}
            </CardContent>
          </Card>

          <Card className="min-w-0">
            <CardHeader>
              <CardTitle as="h2" className="text-base">
                {t('analytics.charts.providerTitle')}
              </CardTitle>
              <CardDescription>{t('analytics.charts.providerDescription')}</CardDescription>
            </CardHeader>
            <CardContent className="min-w-0">
              <BarBreakdownChart
                data={providerChartData}
                ariaLabel={t('analytics.charts.providerTitle')}
                formatValue={formatMoneyValue}
                emptyLabel={t('analytics.empty')}
              />
            </CardContent>
          </Card>
        </div>

        <Card className="min-w-0">
          <CardHeader>
            <CardTitle as="h2" className="text-base">
              {t('analytics.providers.tableTitle')}
            </CardTitle>
          </CardHeader>
          <CardContent className="min-w-0">
            {props.byProvider.length === 0 ? (
              <p className="rounded-lg border border-dashed border-border px-4 py-10 text-center text-sm text-muted-foreground">
                {t('analytics.empty')}
              </p>
            ) : (
              <Table caption={t('analytics.providers.caption')}>
                <thead>
                  <tr>
                    <th scope="col">{t('analytics.providers.colProvider')}</th>
                    <th scope="col" className="text-end">
                      {t('analytics.providers.colRevenue')}
                    </th>
                    <th scope="col" className="text-end">
                      {t('analytics.providers.colPayments')}
                    </th>
                    <th scope="col" className="text-end">
                      {t('analytics.providers.colRefundRate')}
                    </th>
                    <th scope="col" className="text-end">
                      {t('analytics.providers.colShare')}
                    </th>
                  </tr>
                </thead>
                <tbody>
                  {props.byProvider.map((entry) => (
                    <tr key={entry.provider}>
                      <td className="font-medium text-foreground">
                        {providerLabel(entry.provider)}
                      </td>
                      <td className="text-end tabular-nums">
                        {formatMoneyValue(entry.revenueMinor)}
                      </td>
                      <td className="text-end tabular-nums">
                        {formatNumber(entry.paymentsCount)}
                      </td>
                      <td className="text-end tabular-nums">{formatPct(entry.refundRatePct)}</td>
                      <td className="text-end tabular-nums">{formatPct(entry.sharePct)}</td>
                    </tr>
                  ))}
                </tbody>
              </Table>
            )}
          </CardContent>
        </Card>

        <Card className="min-w-0">
          <CardHeader>
            <CardTitle as="h2" className="text-base">
              {t('analytics.cohorts.title')}
            </CardTitle>
            <CardDescription>{t('analytics.cohorts.description')}</CardDescription>
          </CardHeader>
          <CardContent className="min-w-0">
            {props.cohorts.length === 0 ? (
              <p className="rounded-lg border border-dashed border-border px-4 py-10 text-center text-sm text-muted-foreground">
                {t('analytics.cohorts.empty')}
              </p>
            ) : (
              <Table caption={t('analytics.cohorts.caption')}>
                <thead>
                  <tr>
                    <th scope="col">{t('analytics.cohorts.colCohort')}</th>
                    <th scope="col" className="text-end">
                      {t('analytics.cohorts.colSize')}
                    </th>
                    <th scope="col" className="text-end">
                      {t('analytics.cohorts.w1')}
                    </th>
                    <th scope="col" className="text-end">
                      {t('analytics.cohorts.w2')}
                    </th>
                    <th scope="col" className="text-end">
                      {t('analytics.cohorts.w3')}
                    </th>
                    <th scope="col" className="text-end">
                      {t('analytics.cohorts.w4')}
                    </th>
                  </tr>
                </thead>
                <tbody>
                  {props.cohorts.map((cohort) => (
                    <tr key={cohort.cohort}>
                      <td className="font-medium text-foreground tabular-nums">
                        {cohort.cohort}
                      </td>
                      <td className="text-end tabular-nums">{formatNumber(cohort.size)}</td>
                      <td
                        className="text-end font-medium text-foreground tabular-nums"
                        style={{ backgroundColor: cohortTint(cohort.w1) }}
                      >
                        {formatPct(cohort.w1)}
                      </td>
                      <td
                        className="text-end font-medium text-foreground tabular-nums"
                        style={{ backgroundColor: cohortTint(cohort.w2) }}
                      >
                        {formatPct(cohort.w2)}
                      </td>
                      <td
                        className="text-end font-medium text-foreground tabular-nums"
                        style={{ backgroundColor: cohortTint(cohort.w3) }}
                      >
                        {formatPct(cohort.w3)}
                      </td>
                      <td
                        className="text-end font-medium text-foreground tabular-nums"
                        style={{ backgroundColor: cohortTint(cohort.w4) }}
                      >
                        {formatPct(cohort.w4)}
                      </td>
                    </tr>
                  ))}
                </tbody>
              </Table>
            )}
          </CardContent>
        </Card>

        <section className="grid min-w-0 gap-4">
          <div className="grid min-w-0 gap-1">
            <h2 className="text-lg font-semibold tracking-tight text-foreground">
              {t('analytics.experiments.title')}
            </h2>
            <p className="text-sm text-muted-foreground">
              {t('analytics.experiments.description')}
            </p>
          </div>

          {props.experiments.length === 0 ? (
            <p className="rounded-lg border border-dashed border-border bg-card px-4 py-10 text-center text-sm text-muted-foreground">
              {t('analytics.experiments.empty')}
            </p>
          ) : (
            <div className="grid min-w-0 gap-4">
              {props.experiments.map((experiment) => {
                const meta = experimentStatusMeta(experiment.status);
                const maxRate = variantMaxRate(experiment.variants);
                return (
                  <Card key={experiment.experimentKey} className="min-w-0">
                    <CardHeader className="flex flex-col gap-2 sm:flex-row sm:items-start sm:justify-between">
                      <div className="grid min-w-0 gap-1">
                        <div className="flex flex-wrap items-center gap-2">
                          <CardTitle as="h3" className="text-base">
                            {experiment.name}
                          </CardTitle>
                          <Badge variant={meta.variant}>{meta.label}</Badge>
                        </div>
                        <CardDescription>
                          <code className="text-xs">{experiment.experimentKey}</code>
                        </CardDescription>
                      </div>
                      <p className="text-xs text-muted-foreground tabular-nums">
                        {t('analytics.experiments.exposures')}:{' '}
                        <span className="font-semibold text-foreground">
                          {formatNumber(experiment.totalExposures)}
                        </span>
                      </p>
                    </CardHeader>

                    <CardContent className="min-w-0">
                      <Table>
                        <thead>
                          <tr>
                            <th scope="col">{t('analytics.experiments.colVariant')}</th>
                            <th scope="col" className="text-end">
                              {t('analytics.experiments.colExposures')}
                            </th>
                            <th scope="col" className="text-end">
                              {t('analytics.experiments.colConversions')}
                            </th>
                            <th scope="col" className="text-end">
                              {t('analytics.experiments.colRate')}
                            </th>
                          </tr>
                        </thead>
                        <tbody>
                          {experiment.variants.map((variant) => (
                            <tr key={variant.key}>
                              <td>
                                <div className="grid gap-1">
                                  <span className="font-medium text-foreground">
                                    {variant.label || variant.key}
                                  </span>
                                  <div
                                    className="h-1.5 w-full max-w-44 overflow-hidden rounded-full bg-muted"
                                    aria-hidden="true"
                                  >
                                    <div
                                      className="h-full rounded-full bg-primary transition-[width] duration-300 ease-out"
                                      style={{
                                        width: `${Math.min(
                                          100,
                                          Math.max(
                                            0,
                                            (variant.conversionRatePct / maxRate) * 100,
                                          ),
                                        )}%`,
                                      }}
                                    />
                                  </div>
                                </div>
                              </td>
                              <td className="text-end tabular-nums">
                                {formatNumber(variant.exposures)}
                              </td>
                              <td className="text-end tabular-nums">
                                {formatNumber(variant.conversions)}
                              </td>
                              <td className="text-end font-semibold text-foreground tabular-nums">
                                {formatPct(variant.conversionRatePct)}
                              </td>
                            </tr>
                          ))}
                        </tbody>
                      </Table>
                    </CardContent>
                  </Card>
                );
              })}
            </div>
          )}
        </section>
      </div>
    </AppLayout>
  );
}
