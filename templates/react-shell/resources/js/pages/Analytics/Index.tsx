import { useState } from 'react';
import { Head, router } from '@inertiajs/react';
import { Download, X } from 'lucide-react';
import {
  CohortHeatmapChart,
  RankedBarChart,
  SegmentedShareBar,
  TimeSeriesChart,
  computeDeltaBadge,
  formatCompactCount,
  formatCompactMoney,
  formatSharePct,
} from '@/components/charts';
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
import { useI18n } from '@/hooks/useI18n';
import AppLayout from '@/layouts/AppLayout';
import { minorUnitExponent } from '@/lib/i18n';
import { useChartI18n } from '@/lib/i18n-charts';
import { cn } from '@/lib/utils';
import type {
  AnalyticsPageV12Props,
  DeltaBadgeModel,
  RankedBarItem,
  SegmentedShareItem,
  TimeSeriesPoint,
} from '@/types/charts';

type TimeseriesMetric = 'revenueMinor' | 'activeUsers' | 'conversions';

interface KpiTileItem {
  key: string;
  label: string;
  value: string;
  tooltip: string;
  directionCue?: string;
  delta: DeltaBadgeModel;
}

interface ExperimentReadout {
  kind: 'small-sample' | 'winner' | 'none';
  winnerKey?: string;
  liftLabel?: string;
}

const DEFAULT_FILTERS: AnalyticsPageV12Props['filters'] = {
  range: '30d',
  provider: 'all',
  granularity: 'daily',
};

const SMALL_SAMPLE_EXPOSURE_THRESHOLD = 100;
const MIN_VARIANT_EXPOSURE_THRESHOLD = 10;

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

function deltaToneClass(tone: DeltaBadgeModel['tone']): string {
  switch (tone) {
    case 'positive':
      return 'bg-success/10 text-success';
    case 'negative':
      return 'bg-destructive/10 text-destructive';
    case 'neutral':
    default:
      return 'bg-muted text-muted-foreground';
  }
}

function variantMaxRate(
  variants: AnalyticsPageV12Props['experiments'][number]['variants'],
): number {
  let max = 0;
  for (const variant of variants) {
    if (Number.isFinite(variant.conversionRatePct) && variant.conversionRatePct > max) {
      max = variant.conversionRatePct;
    }
  }
  return max > 0 ? max : 1;
}

function variantBarWidth(
  ratePct: number,
  variants: AnalyticsPageV12Props['experiments'][number]['variants'],
): string {
  if (!Number.isFinite(ratePct) || ratePct <= 0) {
    return '0%';
  }
  const ratio = (ratePct / variantMaxRate(variants)) * 100;
  if (!Number.isFinite(ratio)) {
    return '0%';
  }
  return `${Math.min(100, Math.max(0, ratio))}%`;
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

export default function Analytics(props: AnalyticsPageV12Props) {
  const { locale, t, formatDate, formatMoney, formatNumber } = useI18n();
  const { tc } = useChartI18n();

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

  const metricTabs: { id: TimeseriesMetric; label: string }[] = [
    { id: 'revenueMinor', label: t('analytics.charts.metricRevenue') },
    { id: 'activeUsers', label: t('analytics.charts.metricUsers') },
    { id: 'conversions', label: t('analytics.charts.metricConversions') },
  ];

  const formattedDataAsOfTime = props.dataAsOf
    ? formatDate(props.dataAsOf, { hour: '2-digit', minute: '2-digit' })
    : '';

  const formattedDataAsOfFull = props.dataAsOf ? formatDate(props.dataAsOf) : '';

  const freshnessLabel =
    formattedDataAsOfTime !== ''
      ? tc('charts.freshness.updatedAt', { time: formattedDataAsOfTime })
      : tc('charts.freshness.updatedNow');

  const freshnessTooltip =
    formattedDataAsOfFull !== ''
      ? tc('charts.freshness.dataAsOfTooltip', { time: formattedDataAsOfFull })
      : undefined;

  const moneyMinBase = 5 * 10 ** minorUnitExponent(props.kpis.currency);

  const hasActiveFilters =
    props.filters.provider !== DEFAULT_FILTERS.provider ||
    props.filters.range !== DEFAULT_FILTERS.range ||
    props.filters.granularity !== DEFAULT_FILTERS.granularity;

  const selectedProviderId: string | null =
    props.filters.provider === 'all' ? null : props.filters.provider;

  const activeRangeLabel =
    rangeOptions.find((option) => option.value === props.filters.range)?.label ??
    props.filters.range;

  const activeGranularityLabel =
    granularityOptions.find((option) => option.value === props.filters.granularity)?.label ??
    props.filters.granularity;

  function updateFilters(patch: Partial<AnalyticsPageV12Props['filters']>): void {
    const next = {
      range: patch.range ?? props.filters.range,
      provider: patch.provider ?? props.filters.provider,
      granularity: patch.granularity ?? props.filters.granularity,
    };
    router.get('/analytics', next, { preserveState: true, preserveScroll: true });
  }

  function resetFilters(): void {
    updateFilters(DEFAULT_FILTERS);
  }

  function toggleProviderFilter(item: { id: string }): void {
    updateFilters({ provider: item.id === props.filters.provider ? 'all' : item.id });
  }

  function formatMoneyValue(minorUnits: number): string {
    return formatMoney({ minorUnits, currency: props.kpis.currency });
  }

  function formatPct(value: number): string {
    if (!Number.isFinite(value)) {
      return '—';
    }
    return `${formatNumber(value, { minimumFractionDigits: 1, maximumFractionDigits: 1 })}%`;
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

  function buildDelta(input: {
    current: number;
    previous: number | null | undefined;
    polarity: 'higher-is-better' | 'lower-is-better' | 'neutral';
    minBase: number;
    formatPrevious: (prev: number) => string;
  }): DeltaBadgeModel {
    return computeDeltaBadge({
      current: input.current,
      previous: input.previous,
      polarity: input.polarity,
      minBase: input.minBase,
      formatPrevious: input.formatPrevious,
      wasLabel: (formattedPrev) => tc('charts.delta.was', { value: formattedPrev }),
      flatLabel: tc('charts.delta.flat'),
      over999Label: tc('charts.delta.over999'),
    });
  }

  const prev = props.previousKpis;

  const kpiCards: KpiTileItem[] = [
    {
      key: 'mrr',
      label: t('analytics.kpi.mrr'),
      value: formatMoneyValue(props.kpis.mrrMinor),
      tooltip: tc('charts.analytics.kpi.mrrTooltip'),
      delta: buildDelta({
        current: props.kpis.mrrMinor,
        previous: prev?.mrrMinor,
        polarity: 'higher-is-better',
        minBase: moneyMinBase,
        formatPrevious: formatMoneyValue,
      }),
    },
    {
      key: 'arpu',
      label: t('analytics.kpi.arpu'),
      value: formatMoneyValue(props.kpis.arpuMinor),
      tooltip: tc('charts.analytics.kpi.arpuTooltip'),
      delta: buildDelta({
        current: props.kpis.arpuMinor,
        previous: prev?.arpuMinor,
        polarity: 'higher-is-better',
        minBase: moneyMinBase,
        formatPrevious: formatMoneyValue,
      }),
    },
    {
      key: 'churnRate',
      label: t('analytics.kpi.churnRate'),
      value: formatPct(props.kpis.churnRatePct),
      tooltip: tc('charts.analytics.kpi.churnTooltip'),
      directionCue: tc('charts.delta.lowerIsBetter'),
      delta: buildDelta({
        current: props.kpis.churnRatePct,
        previous: prev?.churnRatePct,
        polarity: 'lower-is-better',
        minBase: 1,
        formatPrevious: formatPct,
      }),
    },
    {
      key: 'conversionRate',
      label: t('analytics.kpi.conversionRate'),
      value: formatPct(props.kpis.conversionRatePct),
      tooltip: tc('charts.analytics.kpi.conversionTooltip'),
      delta: buildDelta({
        current: props.kpis.conversionRatePct,
        previous: prev?.conversionRatePct,
        polarity: 'higher-is-better',
        minBase: 1,
        formatPrevious: formatPct,
      }),
    },
    {
      key: 'activeUsers',
      label: t('analytics.kpi.activeUsers'),
      value: formatNumber(props.kpis.activeUsers),
      tooltip: tc('charts.analytics.kpi.activeUsersTooltip'),
      delta: buildDelta({
        current: props.kpis.activeUsers,
        previous: prev?.activeUsers,
        polarity: 'higher-is-better',
        minBase: 5,
        formatPrevious: (v) => formatNumber(v),
      }),
    },
    {
      key: 'netRevenue',
      label: t('analytics.kpi.netRevenue'),
      value: formatMoneyValue(props.kpis.netRevenueMinor),
      tooltip: tc('charts.analytics.kpi.netRevenueTooltip'),
      delta: buildDelta({
        current: props.kpis.netRevenueMinor,
        previous: prev?.netRevenueMinor,
        polarity: 'higher-is-better',
        minBase: moneyMinBase,
        formatPrevious: formatMoneyValue,
      }),
    },
  ];

  const timeseriesData: TimeSeriesPoint[] = props.timeseries.map((point) => ({
    label: point.label,
    value: point[activeMetric],
  }));

  const previousTimeseriesData: TimeSeriesPoint[] | undefined =
    props.previousTimeseries && props.previousTimeseries.length > 0
      ? props.previousTimeseries.map((point) => ({
          label: point.label,
          value: point[activeMetric],
        }))
      : undefined;

  const timeseriesFormat = (value: number): string =>
    activeMetric === 'revenueMinor' ? formatMoneyValue(value) : formatNumber(value);

  const timeseriesAxisTick = (value: number): string =>
    activeMetric === 'revenueMinor'
      ? formatCompactMoney(value, props.kpis.currency, locale.locale)
      : formatCompactCount(value, locale.locale);

  const activeMetricLabel = metricTabs.find((tab) => tab.id === activeMetric)?.label ?? '';

  const funnelItems: RankedBarItem[] = props.funnel.map((step) => ({
    id: step.step,
    label: funnelStepLabel(step.step),
    value: step.count,
    meta: tc('charts.analytics.funnelStepRate', { rate: formatPct(step.ratePct) }),
  }));

  const providerShareItems: SegmentedShareItem[] = props.byProvider.map((entry) => ({
    id: entry.provider,
    label: providerLabel(entry.provider),
    value: entry.revenueMinor,
    sharePct: entry.sharePct,
    formattedValue: formatMoneyValue(entry.revenueMinor),
    count: entry.paymentsCount,
  }));

  const providerBarItems: RankedBarItem[] = props.byProvider.map((entry) => ({
    id: entry.provider,
    label: providerLabel(entry.provider),
    value: entry.revenueMinor,
    sharePct: entry.sharePct,
    count: entry.paymentsCount,
  }));

  const weekLabels: [string, string, string, string] = [
    t('analytics.cohorts.w1'),
    t('analytics.cohorts.w2'),
    t('analytics.cohorts.w3'),
    t('analytics.cohorts.w4'),
  ];

  function experimentStatusMeta(status: string): {
    label: string;
    variant: 'default' | 'secondary' | 'outline' | 'success' | 'warning';
  } {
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

  const experimentReadouts: Record<string, ExperimentReadout> = (() => {
    const result: Record<string, ExperimentReadout> = {};
    for (const experiment of props.experiments) {
      if (
        !Number.isFinite(experiment.totalExposures) ||
        experiment.totalExposures < SMALL_SAMPLE_EXPOSURE_THRESHOLD
      ) {
        result[experiment.experimentKey] = { kind: 'small-sample' };
        continue;
      }

      const eligible = experiment.variants
        .filter(
          (variant) =>
            Number.isFinite(variant.exposures) &&
            variant.exposures >= MIN_VARIANT_EXPOSURE_THRESHOLD &&
            Number.isFinite(variant.conversionRatePct),
        )
        .slice()
        .sort((a, b) => b.conversionRatePct - a.conversionRatePct);

      if (eligible.length < 2) {
        result[experiment.experimentKey] = {
          kind: experiment.variants.length >= 2 ? 'small-sample' : 'none',
        };
        continue;
      }

      const top = eligible[0];
      const runnerUp = eligible[1];
      if (!top || !runnerUp || top.conversionRatePct <= runnerUp.conversionRatePct) {
        result[experiment.experimentKey] = { kind: 'none' };
        continue;
      }

      let liftLabel: string | undefined;
      if (runnerUp.conversionRatePct > 0) {
        const liftPct =
          ((top.conversionRatePct - runnerUp.conversionRatePct) / runnerUp.conversionRatePct) * 100;
        if (Number.isFinite(liftPct) && liftPct > 0) {
          const digits = liftPct >= 10 ? 0 : 1;
          const formattedLift =
            liftPct > 999
              ? tc('charts.delta.over999')
              : `+${formatNumber(liftPct, {
                  minimumFractionDigits: digits,
                  maximumFractionDigits: digits,
                })}%`;
          liftLabel = tc('charts.analytics.experiment.lift', { lift: formattedLift });
        }
      }

      result[experiment.experimentKey] = {
        kind: 'winner',
        winnerKey: top.key,
        liftLabel,
      };
    }
    return result;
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
          Number.isFinite(entry.refundRatePct) ? entry.refundRatePct.toFixed(2) : '',
          Number.isFinite(entry.sharePct) ? entry.sharePct.toFixed(2) : '',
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
    link.setAttribute('download', `analytics-${safeRange || 'range'}-${safeProvider || 'all'}.csv`);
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
        <header className="flex min-w-0 flex-col gap-3 sm:flex-row sm:items-start sm:justify-between">
          <div className="grid min-w-0 gap-1">
            <h1 className="text-2xl font-semibold tracking-tight text-foreground">
              {t('analytics.title')}
            </h1>
            <p className="text-sm text-muted-foreground">{t('analytics.description')}</p>
          </div>

          <div className="flex min-w-0 flex-wrap items-center gap-2">
            <span
              className="inline-flex min-h-9 items-center gap-2 rounded-full border border-border bg-card px-3 text-xs font-medium text-muted-foreground tabular-nums"
              title={freshnessTooltip}
            >
              <span className="size-2 shrink-0 rounded-full bg-success" aria-hidden="true" />
              <span className="truncate">{freshnessLabel}</span>
            </span>

            <Button type="button" variant="outline" onClick={exportCsv}>
              <Download className="size-4 shrink-0" aria-hidden="true" />
              {t('analytics.exportCsv')}
            </Button>
          </div>
        </header>

        <Card className="min-w-0">
          <CardContent className="grid min-w-0 gap-4 p-4">
            <div className="grid min-w-0 gap-4 sm:grid-cols-3">
              <div className="grid min-w-0 gap-1.5">
                <Label htmlFor="analytics-range">{t('analytics.filters.range')}</Label>
                <Select
                  id="analytics-range"
                  value={props.filters.range}
                  options={rangeOptions}
                  onValueChange={(value) => {
                    if (value) {
                      updateFilters({ range: value });
                    }
                  }}
                />
              </div>

              <div className="grid min-w-0 gap-1.5">
                <Label htmlFor="analytics-provider">{t('analytics.filters.provider')}</Label>
                <Select
                  id="analytics-provider"
                  value={props.filters.provider}
                  options={providerOptions}
                  onValueChange={(value) => {
                    if (value) {
                      updateFilters({ provider: value });
                    }
                  }}
                />
              </div>

              <div className="grid min-w-0 gap-1.5">
                <Label htmlFor="analytics-granularity">{t('analytics.filters.granularity')}</Label>
                <Select
                  id="analytics-granularity"
                  value={props.filters.granularity}
                  options={granularityOptions}
                  onValueChange={(value) => {
                    if (value) {
                      updateFilters({ granularity: value });
                    }
                  }}
                />
              </div>
            </div>

            <div className="flex min-w-0 flex-wrap items-center justify-between gap-2 border-t border-border/60 pt-3">
              <p className="min-w-0 text-xs text-muted-foreground">
                <span className="font-medium text-foreground">
                  {t('analytics.filters.allProviders')}:
                </span>{' '}
                {tc('charts.analytics.allProvidersDefinition')}
              </p>

              {hasActiveFilters ? (
                <div className="flex min-w-0 flex-wrap items-center gap-2 text-xs">
                  <span className="text-muted-foreground">
                    {tc('charts.analytics.activeFilters')}:
                  </span>

                  {props.filters.range !== DEFAULT_FILTERS.range ? (
                    <button
                      type="button"
                      className="inline-flex min-h-6 items-center gap-1 rounded-md border border-border bg-muted/60 px-2 py-0.5 font-medium text-foreground transition-colors hover:bg-muted focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
                      aria-label={`${t('common.remove')}: ${activeRangeLabel}`}
                      onClick={() => updateFilters({ range: DEFAULT_FILTERS.range })}
                    >
                      <span>{activeRangeLabel}</span>
                      <X className="size-3 shrink-0" aria-hidden="true" />
                    </button>
                  ) : null}

                  {props.filters.provider !== DEFAULT_FILTERS.provider ? (
                    <button
                      type="button"
                      className="inline-flex min-h-6 items-center gap-1 rounded-md border border-border bg-muted/60 px-2 py-0.5 font-medium text-foreground transition-colors hover:bg-muted focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
                      aria-label={tc('charts.analytics.clearProvider')}
                      onClick={() => updateFilters({ provider: 'all' })}
                    >
                      <span>{providerLabel(props.filters.provider)}</span>
                      <X className="size-3 shrink-0" aria-hidden="true" />
                    </button>
                  ) : null}

                  {props.filters.granularity !== DEFAULT_FILTERS.granularity ? (
                    <button
                      type="button"
                      className="inline-flex min-h-6 items-center gap-1 rounded-md border border-border bg-muted/60 px-2 py-0.5 font-medium text-foreground transition-colors hover:bg-muted focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
                      aria-label={`${t('common.remove')}: ${activeGranularityLabel}`}
                      onClick={() => updateFilters({ granularity: DEFAULT_FILTERS.granularity })}
                    >
                      <span>{activeGranularityLabel}</span>
                      <X className="size-3 shrink-0" aria-hidden="true" />
                    </button>
                  ) : null}

                  <button
                    type="button"
                    className="font-medium text-primary underline-offset-4 hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
                    onClick={resetFilters}
                  >
                    {tc('charts.analytics.resetFilters')}
                  </button>
                </div>
              ) : null}
            </div>
          </CardContent>
        </Card>

        <section className="grid min-w-0 gap-3 sm:grid-cols-2 lg:grid-cols-3">
          {kpiCards.map((kpi) => (
            <Card key={kpi.key} className="min-w-0" title={kpi.tooltip}>
              <CardContent className="grid min-w-0 gap-1.5 p-4">
                <div className="flex min-w-0 items-baseline justify-between gap-2">
                  <p className="min-w-0 truncate text-xs font-medium text-muted-foreground">
                    {kpi.label}
                  </p>
                  {kpi.directionCue ? (
                    <span className="shrink-0 text-[11px] font-normal text-muted-foreground">
                      {kpi.directionCue}
                    </span>
                  ) : null}
                </div>

                <p className="text-2xl font-semibold tracking-tight text-foreground tabular-nums">
                  {kpi.value}
                </p>

                {kpi.delta.kind !== 'none' ? (
                  <div className="flex min-w-0 flex-wrap items-center gap-1.5 pt-0.5">
                    <span
                      className={cn(
                        'inline-flex items-center rounded px-1.5 py-0.5 text-xs font-medium leading-none tabular-nums',
                        deltaToneClass(kpi.delta.tone),
                      )}
                    >
                      {kpi.delta.label}
                    </span>
                    <span className="text-xs text-muted-foreground">
                      {tc('charts.baseline.vsPrevPeriod')}
                    </span>
                  </div>
                ) : null}
              </CardContent>
            </Card>
          ))}
        </section>

        <Card className="min-w-0">
          <CardHeader className="flex min-w-0 flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
            <CardTitle as="h2" className="min-w-0 text-base">
              {t('analytics.charts.timeseriesTitle')}
            </CardTitle>

            <div
              role="group"
              aria-label={t('analytics.charts.timeseriesTitle')}
              className="grid w-full min-w-0 grid-cols-3 rounded-lg border border-border bg-muted p-0.5 sm:inline-flex sm:w-auto"
            >
              {metricTabs.map((tab) => (
                <button
                  key={tab.id}
                  type="button"
                  aria-pressed={activeMetric === tab.id}
                  className={cn(
                    'min-h-9 min-w-0 truncate rounded-md px-2.5 text-xs font-medium transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring',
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
            <TimeSeriesChart
              data={timeseriesData}
              previousData={previousTimeseriesData}
              tone={activeMetric === 'revenueMinor' ? 'money' : 'accent'}
              yMinCeiling={activeMetric === 'revenueMinor' ? 400 : 4}
              formatValue={timeseriesFormat}
              formatAxisTick={timeseriesAxisTick}
              seriesLabel={activeMetricLabel}
              previousLabel={tc('charts.series.previousPeriod')}
              emptyLabel={t('analytics.empty')}
              ariaLabel={t('analytics.charts.timeseriesTitle')}
            />
          </CardContent>
        </Card>

        <div className="grid min-w-0 gap-4 lg:grid-cols-2">
          <Card className="min-w-0">
            <CardHeader>
              <CardTitle as="h2" className="text-base">
                {t('analytics.funnel.title')}
              </CardTitle>
            </CardHeader>
            <CardContent className="min-w-0">
              <RankedBarChart
                items={funnelItems}
                preserveOrder={true}
                showShare={false}
                formatValue={(v) => formatNumber(v)}
                emptyLabel={t('analytics.funnel.empty')}
                ariaLabel={t('analytics.funnel.title')}
              />
            </CardContent>
          </Card>

          <Card className="min-w-0">
            <CardHeader>
              <CardTitle as="h2" className="text-base">
                {t('analytics.charts.providerTitle')}
              </CardTitle>
            </CardHeader>
            <CardContent className="grid min-w-0 gap-5">
              <div className="grid min-w-0 gap-2">
                <p className="text-xs font-medium text-muted-foreground">
                  {tc('charts.analytics.shareTitle')}
                </p>
                <SegmentedShareBar
                  items={providerShareItems}
                  formatValue={formatMoneyValue}
                  clickable={true}
                  selectedId={selectedProviderId}
                  emptyLabel={t('analytics.empty')}
                  ariaLabel={tc('charts.analytics.shareTitle')}
                  onSelect={toggleProviderFilter}
                />
              </div>

              <RankedBarChart
                items={providerBarItems}
                tone="money"
                formatValue={formatMoneyValue}
                clickable={true}
                selectedId={selectedProviderId}
                emptyLabel={t('analytics.empty')}
                ariaLabel={t('analytics.charts.providerTitle')}
                onSelect={toggleProviderFilter}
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
                      <td className="text-end tabular-nums">
                        {formatPct(entry.refundRatePct)}
                      </td>
                      <td className="text-end tabular-nums">
                        {formatSharePct(entry.sharePct, tc('charts.share.belowThreshold'))}
                      </td>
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
          </CardHeader>
          <CardContent className="min-w-0">
            <CohortHeatmapChart
              cohorts={props.cohorts}
              weekLabels={weekLabels}
              emptyLabel={t('analytics.cohorts.empty')}
              ariaLabel={t('analytics.cohorts.title')}
            />
          </CardContent>
        </Card>

        <section className="grid min-w-0 gap-4">
          <div className="grid min-w-0 gap-1">
            <h2 className="text-lg font-semibold tracking-tight text-foreground">
              {t('analytics.experiments.title')}
            </h2>
          </div>

          {props.experiments.length === 0 ? (
            <p className="rounded-lg border border-dashed border-border bg-card px-4 py-10 text-center text-sm text-muted-foreground">
              {t('analytics.experiments.empty')}
            </p>
          ) : (
            <div className="grid min-w-0 gap-4">
              {props.experiments.map((experiment) => {
                const statusMeta = experimentStatusMeta(experiment.status);
                const readout = experimentReadouts[experiment.experimentKey];
                return (
                  <Card key={experiment.experimentKey} className="min-w-0">
                    <CardHeader className="flex min-w-0 flex-col gap-2 sm:flex-row sm:items-start sm:justify-between">
                      <div className="grid min-w-0 gap-1">
                        <div className="flex min-w-0 flex-wrap items-center gap-2">
                          <CardTitle as="h3" className="text-base">
                            {experiment.name}
                          </CardTitle>
                          <Badge variant={statusMeta.variant}>{statusMeta.label}</Badge>
                          {readout?.kind === 'small-sample' ? (
                            <Badge variant="outline">
                              {tc('charts.analytics.experiment.smallSample')}
                            </Badge>
                          ) : null}
                        </div>
                        <CardDescription>
                          <code className="break-all text-xs">{experiment.experimentKey}</code>
                        </CardDescription>
                      </div>
                      <p className="shrink-0 text-xs text-muted-foreground tabular-nums">
                        {t('analytics.experiments.exposures')}:{' '}
                        <span className="font-semibold text-foreground">
                          {Number.isFinite(experiment.totalExposures)
                            ? formatNumber(experiment.totalExposures)
                            : '—'}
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
                          {experiment.variants.map((variant) => {
                            const isWinner =
                              readout?.kind === 'winner' && readout.winnerKey === variant.key;
                            return (
                              <tr key={variant.key}>
                                <td className="min-w-0">
                                  <div className="grid min-w-0 gap-1">
                                    <div className="flex min-w-0 flex-wrap items-center gap-1.5">
                                      <span className="font-medium text-foreground">
                                        {variant.label || variant.key}
                                      </span>
                                      {isWinner ? (
                                        <Badge variant="success">
                                          {tc('charts.analytics.experiment.winner')}
                                        </Badge>
                                      ) : null}
                                      {isWinner && readout.liftLabel ? (
                                        <span className="text-xs font-medium text-success tabular-nums">
                                          {readout.liftLabel}
                                        </span>
                                      ) : null}
                                    </div>
                                    <div
                                      className="h-1.5 w-full max-w-44 overflow-hidden rounded-full bg-muted"
                                      aria-hidden="true"
                                    >
                                      <div
                                        className="h-full rounded-full bg-primary transition-[width] duration-300 ease-out"
                                        style={{
                                          width: variantBarWidth(
                                            variant.conversionRatePct,
                                            experiment.variants,
                                          ),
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
                            );
                          })}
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
