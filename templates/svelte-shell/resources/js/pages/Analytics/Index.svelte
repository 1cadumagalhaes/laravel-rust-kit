<script lang="ts">
  import { router } from '@inertiajs/svelte';
  import { Download, X } from '@lucide/svelte';
  import AppLayout from '@/layouts/AppLayout.svelte';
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
  import Badge from '@/components/ui/Badge.svelte';
  import Button from '@/components/ui/Button.svelte';
  import Card from '@/components/ui/Card.svelte';
  import CardContent from '@/components/ui/CardContent.svelte';
  import CardDescription from '@/components/ui/CardDescription.svelte';
  import CardHeader from '@/components/ui/CardHeader.svelte';
  import CardTitle from '@/components/ui/CardTitle.svelte';
  import Label from '@/components/ui/Label.svelte';
  import Select from '@/components/ui/Select.svelte';
  import Table from '@/components/ui/Table.svelte';
  import type { SelectOption } from '@/components/ui';
  import { minorUnitExponent } from '@/lib/i18n';
  import { useChartI18n } from '@/lib/i18n-charts';
  import { useI18n } from '@/lib/i18n.svelte';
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

  let {
    dataAsOf = null,
    filters,
    kpis,
    previousKpis = null,
    timeseries,
    previousTimeseries = null,
    funnel,
    byProvider,
    cohorts,
    experiments,
  }: AnalyticsPageV12Props = $props();

  const i18n = useI18n();
  const t = i18n.t;
  const formatDate = i18n.formatDate;
  const formatMoney = i18n.formatMoney;
  const formatNumber = i18n.formatNumber;

  const chartI18n = useChartI18n();
  const tc = chartI18n.tc;

  let activeMetric: TimeseriesMetric = $state('revenueMinor');

  const rangeOptions = $derived<SelectOption[]>([
    { value: '7d', label: t('analytics.filters.range7d') },
    { value: '30d', label: t('analytics.filters.range30d') },
    { value: '90d', label: t('analytics.filters.range90d') },
    { value: '12m', label: t('analytics.filters.range12m') },
  ]);

  const providerOptions = $derived<SelectOption[]>([
    { value: 'all', label: t('analytics.filters.allProviders') },
    { value: 'stripe', label: 'Stripe' },
    { value: 'woovi', label: 'Woovi' },
    { value: 'polar', label: 'Polar' },
    { value: 'abacate_pay', label: 'AbacatePay' },
  ]);

  const granularityOptions = $derived<SelectOption[]>([
    { value: 'daily', label: t('analytics.filters.daily') },
    { value: 'weekly', label: t('analytics.filters.weekly') },
  ]);

  const metricTabs = $derived<{ id: TimeseriesMetric; label: string }[]>([
    { id: 'revenueMinor', label: t('analytics.charts.metricRevenue') },
    { id: 'activeUsers', label: t('analytics.charts.metricUsers') },
    { id: 'conversions', label: t('analytics.charts.metricConversions') },
  ]);

  const formattedDataAsOfTime = $derived(
    dataAsOf ? formatDate(dataAsOf, { hour: '2-digit', minute: '2-digit' }) : '',
  );

  const formattedDataAsOfFull = $derived(dataAsOf ? formatDate(dataAsOf) : '');

  const freshnessLabel = $derived(
    formattedDataAsOfTime !== ''
      ? tc('charts.freshness.updatedAt', { time: formattedDataAsOfTime })
      : tc('charts.freshness.updatedNow'),
  );

  const freshnessTooltip = $derived(
    formattedDataAsOfFull !== ''
      ? tc('charts.freshness.dataAsOfTooltip', { time: formattedDataAsOfFull })
      : undefined,
  );

  const moneyMinBase = $derived(5 * 10 ** minorUnitExponent(kpis.currency));

  const hasActiveFilters = $derived(
    filters.provider !== DEFAULT_FILTERS.provider ||
      filters.range !== DEFAULT_FILTERS.range ||
      filters.granularity !== DEFAULT_FILTERS.granularity,
  );

  const selectedProviderId = $derived<string | null>(
    filters.provider === 'all' ? null : filters.provider,
  );

  const activeRangeLabel = $derived(
    rangeOptions.find((option) => option.value === filters.range)?.label ?? filters.range,
  );

  const activeGranularityLabel = $derived(
    granularityOptions.find((option) => option.value === filters.granularity)?.label ??
      filters.granularity,
  );

  function updateFilters(patch: Partial<AnalyticsPageV12Props['filters']>): void {
    const next = {
      range: patch.range ?? filters.range,
      provider: patch.provider ?? filters.provider,
      granularity: patch.granularity ?? filters.granularity,
    };
    router.get('/analytics', next, { preserveState: true, preserveScroll: true });
  }

  function resetFilters(): void {
    updateFilters(DEFAULT_FILTERS);
  }

  function toggleProviderFilter(item: { id: string }): void {
    updateFilters({ provider: item.id === filters.provider ? 'all' : item.id });
  }

  function formatMoneyValue(minorUnits: number): string {
    return formatMoney({ minorUnits, currency: kpis.currency });
  }

  function formatPct(value: number): string {
    if (!Number.isFinite(value)) {
      return '—';
    }
    return `${formatNumber(value, { minimumFractionDigits: 1, maximumFractionDigits: 1 })}%`;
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

  const kpiCards = $derived.by<KpiTileItem[]>(() => {
    const prev = previousKpis;
    const minMoney = moneyMinBase;
    return [
      {
        key: 'mrr',
        label: t('analytics.kpi.mrr'),
        value: formatMoneyValue(kpis.mrrMinor),
        tooltip: tc('charts.analytics.kpi.mrrTooltip'),
        delta: buildDelta({
          current: kpis.mrrMinor,
          previous: prev?.mrrMinor,
          polarity: 'higher-is-better',
          minBase: minMoney,
          formatPrevious: formatMoneyValue,
        }),
      },
      {
        key: 'arpu',
        label: t('analytics.kpi.arpu'),
        value: formatMoneyValue(kpis.arpuMinor),
        tooltip: tc('charts.analytics.kpi.arpuTooltip'),
        delta: buildDelta({
          current: kpis.arpuMinor,
          previous: prev?.arpuMinor,
          polarity: 'higher-is-better',
          minBase: minMoney,
          formatPrevious: formatMoneyValue,
        }),
      },
      {
        key: 'churnRate',
        label: t('analytics.kpi.churnRate'),
        value: formatPct(kpis.churnRatePct),
        tooltip: tc('charts.analytics.kpi.churnTooltip'),
        directionCue: tc('charts.delta.lowerIsBetter'),
        delta: buildDelta({
          current: kpis.churnRatePct,
          previous: prev?.churnRatePct,
          polarity: 'lower-is-better',
          minBase: 1,
          formatPrevious: formatPct,
        }),
      },
      {
        key: 'conversionRate',
        label: t('analytics.kpi.conversionRate'),
        value: formatPct(kpis.conversionRatePct),
        tooltip: tc('charts.analytics.kpi.conversionTooltip'),
        delta: buildDelta({
          current: kpis.conversionRatePct,
          previous: prev?.conversionRatePct,
          polarity: 'higher-is-better',
          minBase: 1,
          formatPrevious: formatPct,
        }),
      },
      {
        key: 'activeUsers',
        label: t('analytics.kpi.activeUsers'),
        value: formatNumber(kpis.activeUsers),
        tooltip: tc('charts.analytics.kpi.activeUsersTooltip'),
        delta: buildDelta({
          current: kpis.activeUsers,
          previous: prev?.activeUsers,
          polarity: 'higher-is-better',
          minBase: 5,
          formatPrevious: (v) => formatNumber(v),
        }),
      },
      {
        key: 'netRevenue',
        label: t('analytics.kpi.netRevenue'),
        value: formatMoneyValue(kpis.netRevenueMinor),
        tooltip: tc('charts.analytics.kpi.netRevenueTooltip'),
        delta: buildDelta({
          current: kpis.netRevenueMinor,
          previous: prev?.netRevenueMinor,
          polarity: 'higher-is-better',
          minBase: minMoney,
          formatPrevious: formatMoneyValue,
        }),
      },
    ];
  });

  const timeseriesData = $derived<TimeSeriesPoint[]>(
    timeseries.map((point) => ({
      label: point.label,
      value: point[activeMetric],
    })),
  );

  const previousTimeseriesData = $derived.by<TimeSeriesPoint[] | undefined>(() => {
    if (!previousTimeseries || previousTimeseries.length === 0) {
      return undefined;
    }
    return previousTimeseries.map((point) => ({
      label: point.label,
      value: point[activeMetric],
    }));
  });

  const timeseriesFormat = $derived<(value: number) => string>(
    activeMetric === 'revenueMinor'
      ? formatMoneyValue
      : (value: number) => formatNumber(value),
  );

  const timeseriesAxisTick = $derived<(value: number) => string>(
    activeMetric === 'revenueMinor'
      ? (value: number) => formatCompactMoney(value, kpis.currency, chartI18n.locale.locale)
      : (value: number) => formatCompactCount(value, chartI18n.locale.locale),
  );

  const activeMetricLabel = $derived(
    metricTabs.find((tab) => tab.id === activeMetric)?.label ?? '',
  );

  const funnelItems = $derived<RankedBarItem[]>(
    funnel.map((step) => ({
      id: step.step,
      label: funnelStepLabel(step.step),
      value: step.count,
      meta: tc('charts.analytics.funnelStepRate', { rate: formatPct(step.ratePct) }),
    })),
  );

  const providerShareItems = $derived<SegmentedShareItem[]>(
    byProvider.map((entry) => ({
      id: entry.provider,
      label: providerLabel(entry.provider),
      value: entry.revenueMinor,
      sharePct: entry.sharePct,
      formattedValue: formatMoneyValue(entry.revenueMinor),
      count: entry.paymentsCount,
    })),
  );

  const providerBarItems = $derived<RankedBarItem[]>(
    byProvider.map((entry) => ({
      id: entry.provider,
      label: providerLabel(entry.provider),
      value: entry.revenueMinor,
      sharePct: entry.sharePct,
      count: entry.paymentsCount,
    })),
  );

  const weekLabels = $derived<[string, string, string, string]>([
    t('analytics.cohorts.w1'),
    t('analytics.cohorts.w2'),
    t('analytics.cohorts.w3'),
    t('analytics.cohorts.w4'),
  ]);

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

  const experimentReadouts = $derived.by<Record<string, ExperimentReadout>>(() => {
    const result: Record<string, ExperimentReadout> = {};
    for (const experiment of experiments) {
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
          ((top.conversionRatePct - runnerUp.conversionRatePct) /
            runnerUp.conversionRatePct) *
          100;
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
  });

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
    const formulaSafe =
      typeof raw === 'string' && /^[=+\-@\t\r]/.test(str) ? `'${str}` : str;
    if (/[",\r\n]/.test(formulaSafe)) {
      return `"${formulaSafe.replace(/"/g, '""')}"`;
    }
    return formulaSafe;
  }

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

    for (const point of timeseries) {
      rows.push(
        [
          'timeseries',
          point.label,
          point.revenueMinor,
          kpis.currency,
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

    for (const entry of byProvider) {
      rows.push(
        [
          'provider',
          entry.provider,
          entry.revenueMinor,
          kpis.currency,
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
    const safeRange = filters.range.replace(/[^a-zA-Z0-9_-]/g, '');
    const safeProvider = filters.provider.replace(/[^a-zA-Z0-9_-]/g, '');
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
</script>

<svelte:head>
  <title>{t('analytics.title')}</title>
</svelte:head>

<AppLayout>
  <div class="grid min-w-0 gap-6">
    <header class="flex min-w-0 flex-col gap-3 sm:flex-row sm:items-start sm:justify-between">
      <div class="grid min-w-0 gap-1">
        <h1 class="text-2xl font-semibold tracking-tight text-foreground">
          {t('analytics.title')}
        </h1>
        <p class="text-sm text-muted-foreground">{t('analytics.description')}</p>
      </div>

      <div class="flex min-w-0 flex-wrap items-center gap-2">
        <span
          class="inline-flex min-h-9 items-center gap-2 rounded-full border border-border bg-card px-3 text-xs font-medium text-muted-foreground tabular-nums"
          title={freshnessTooltip}
        >
          <span class="size-2 shrink-0 rounded-full bg-success" aria-hidden="true"></span>
          <span class="truncate">{freshnessLabel}</span>
        </span>

        <Button type="button" variant="outline" onclick={exportCsv}>
          <Download class="size-4 shrink-0" aria-hidden="true" />
          {t('analytics.exportCsv')}
        </Button>
      </div>
    </header>

    <Card class="min-w-0">
      <CardContent class="grid min-w-0 gap-4 p-4">
        <div class="grid min-w-0 gap-4 sm:grid-cols-3">
          <div class="grid min-w-0 gap-1.5">
            <Label for="analytics-range">{t('analytics.filters.range')}</Label>
            <Select
              id="analytics-range"
              value={filters.range}
              options={rangeOptions}
              onValueChange={(value) => value && updateFilters({ range: value })}
            />
          </div>

          <div class="grid min-w-0 gap-1.5">
            <Label for="analytics-provider">{t('analytics.filters.provider')}</Label>
            <Select
              id="analytics-provider"
              value={filters.provider}
              options={providerOptions}
              onValueChange={(value) => value && updateFilters({ provider: value })}
            />
          </div>

          <div class="grid min-w-0 gap-1.5">
            <Label for="analytics-granularity">{t('analytics.filters.granularity')}</Label>
            <Select
              id="analytics-granularity"
              value={filters.granularity}
              options={granularityOptions}
              onValueChange={(value) => value && updateFilters({ granularity: value })}
            />
          </div>
        </div>

        <div
          class="flex min-w-0 flex-wrap items-center justify-between gap-2 border-t border-border/60 pt-3"
        >
          <p class="min-w-0 text-xs text-muted-foreground">
            <span class="font-medium text-foreground">
              {t('analytics.filters.allProviders')}:
            </span>
            {tc('charts.analytics.allProvidersDefinition')}
          </p>

          {#if hasActiveFilters}
            <div class="flex min-w-0 flex-wrap items-center gap-2 text-xs">
              <span class="text-muted-foreground">{tc('charts.analytics.activeFilters')}:</span>

              {#if filters.range !== DEFAULT_FILTERS.range}
                <button
                  type="button"
                  class="inline-flex min-h-6 items-center gap-1 rounded-md border border-border bg-muted/60 px-2 py-0.5 font-medium text-foreground transition-colors hover:bg-muted focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
                  aria-label="{t('common.remove')}: {activeRangeLabel}"
                  onclick={() => updateFilters({ range: DEFAULT_FILTERS.range })}
                >
                  <span>{activeRangeLabel}</span>
                  <X class="size-3 shrink-0" aria-hidden="true" />
                </button>
              {/if}

              {#if filters.provider !== DEFAULT_FILTERS.provider}
                <button
                  type="button"
                  class="inline-flex min-h-6 items-center gap-1 rounded-md border border-border bg-muted/60 px-2 py-0.5 font-medium text-foreground transition-colors hover:bg-muted focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
                  aria-label={tc('charts.analytics.clearProvider')}
                  onclick={() => updateFilters({ provider: 'all' })}
                >
                  <span>{providerLabel(filters.provider)}</span>
                  <X class="size-3 shrink-0" aria-hidden="true" />
                </button>
              {/if}

              {#if filters.granularity !== DEFAULT_FILTERS.granularity}
                <button
                  type="button"
                  class="inline-flex min-h-6 items-center gap-1 rounded-md border border-border bg-muted/60 px-2 py-0.5 font-medium text-foreground transition-colors hover:bg-muted focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
                  aria-label="{t('common.remove')}: {activeGranularityLabel}"
                  onclick={() => updateFilters({ granularity: DEFAULT_FILTERS.granularity })}
                >
                  <span>{activeGranularityLabel}</span>
                  <X class="size-3 shrink-0" aria-hidden="true" />
                </button>
              {/if}

              <button
                type="button"
                class="font-medium text-primary underline-offset-4 hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
                onclick={resetFilters}
              >
                {tc('charts.analytics.resetFilters')}
              </button>
            </div>
          {/if}
        </div>
      </CardContent>
    </Card>

    <section class="grid min-w-0 gap-3 sm:grid-cols-2 lg:grid-cols-3">
      {#each kpiCards as kpi (kpi.key)}
        <Card class="min-w-0">
          <CardContent class="grid min-w-0 gap-1.5 p-4">
            <div class="flex min-w-0 items-baseline justify-between gap-2">
              <p class="min-w-0 truncate text-xs font-medium text-muted-foreground">
                <span title={kpi.tooltip}>{kpi.label}</span>
              </p>
              {#if kpi.directionCue}
                <span class="shrink-0 text-[11px] font-normal text-muted-foreground">
                  {kpi.directionCue}
                </span>
              {/if}
            </div>

            <p class="text-2xl font-semibold tracking-tight text-foreground tabular-nums">
              {kpi.value}
            </p>

            {#if kpi.delta.kind !== 'none'}
              <div class="flex min-w-0 flex-wrap items-center gap-1.5 pt-0.5">
                <span
                  class={cn(
                    'inline-flex items-center rounded px-1.5 py-0.5 text-xs font-medium leading-none tabular-nums',
                    deltaToneClass(kpi.delta.tone),
                  )}
                >
                  {kpi.delta.label}
                </span>
                <span class="text-xs text-muted-foreground">
                  {tc('charts.baseline.vsPrevPeriod')}
                </span>
              </div>
            {/if}
          </CardContent>
        </Card>
      {/each}
    </section>

    <Card class="min-w-0">
      <CardHeader
        class="flex min-w-0 flex-col gap-3 sm:flex-row sm:items-center sm:justify-between"
      >
        <CardTitle as="h2" class="min-w-0 text-base">
          {t('analytics.charts.timeseriesTitle')}
        </CardTitle>

        <div
          role="group"
          aria-label={t('analytics.charts.timeseriesTitle')}
          class="grid w-full min-w-0 grid-cols-3 rounded-lg border border-border bg-muted p-0.5 sm:inline-flex sm:w-auto"
        >
          {#each metricTabs as tab (tab.id)}
            <button
              type="button"
              aria-pressed={activeMetric === tab.id}
              class={cn(
                'min-h-9 min-w-0 truncate rounded-md px-2.5 text-xs font-medium transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring',
                activeMetric === tab.id
                  ? 'bg-background text-foreground shadow-sm'
                  : 'text-muted-foreground hover:text-foreground',
              )}
              onclick={() => (activeMetric = tab.id)}
            >
              {tab.label}
            </button>
          {/each}
        </div>
      </CardHeader>
      <CardContent class="min-w-0">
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

    <div class="grid min-w-0 gap-4 lg:grid-cols-2">
      <Card class="min-w-0">
        <CardHeader>
          <CardTitle as="h2" class="text-base">{t('analytics.funnel.title')}</CardTitle>
        </CardHeader>
        <CardContent class="min-w-0">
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

      <Card class="min-w-0">
        <CardHeader>
          <CardTitle as="h2" class="text-base">
            {t('analytics.charts.providerTitle')}
          </CardTitle>
        </CardHeader>
        <CardContent class="grid min-w-0 gap-5">
          <div class="grid min-w-0 gap-2">
            <p class="text-xs font-medium text-muted-foreground">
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

    <Card class="min-w-0">
      <CardHeader>
        <CardTitle as="h2" class="text-base">{t('analytics.providers.tableTitle')}</CardTitle>
      </CardHeader>
      <CardContent class="min-w-0">
        {#if byProvider.length === 0}
          <p
            class="rounded-lg border border-dashed border-border px-4 py-10 text-center text-sm text-muted-foreground"
          >
            {t('analytics.empty')}
          </p>
        {:else}
          <Table caption={t('analytics.providers.caption')}>
            <thead>
              <tr>
                <th scope="col">{t('analytics.providers.colProvider')}</th>
                <th scope="col" class="text-end">{t('analytics.providers.colRevenue')}</th>
                <th scope="col" class="text-end">{t('analytics.providers.colPayments')}</th>
                <th scope="col" class="text-end">{t('analytics.providers.colRefundRate')}</th>
                <th scope="col" class="text-end">{t('analytics.providers.colShare')}</th>
              </tr>
            </thead>
            <tbody>
              {#each byProvider as entry (entry.provider)}
                <tr>
                  <td class="font-medium text-foreground">{providerLabel(entry.provider)}</td>
                  <td class="text-end tabular-nums">{formatMoneyValue(entry.revenueMinor)}</td>
                  <td class="text-end tabular-nums">{formatNumber(entry.paymentsCount)}</td>
                  <td class="text-end tabular-nums">{formatPct(entry.refundRatePct)}</td>
                  <td class="text-end tabular-nums">
                    {formatSharePct(entry.sharePct, tc('charts.share.belowThreshold'))}
                  </td>
                </tr>
              {/each}
            </tbody>
          </Table>
        {/if}
      </CardContent>
    </Card>

    <Card class="min-w-0">
      <CardHeader>
        <CardTitle as="h2" class="text-base">{t('analytics.cohorts.title')}</CardTitle>
      </CardHeader>
      <CardContent class="min-w-0">
        <CohortHeatmapChart
          {cohorts}
          {weekLabels}
          emptyLabel={t('analytics.cohorts.empty')}
          ariaLabel={t('analytics.cohorts.title')}
        />
      </CardContent>
    </Card>

    <section class="grid min-w-0 gap-4">
      <div class="grid min-w-0 gap-1">
        <h2 class="text-lg font-semibold tracking-tight text-foreground">
          {t('analytics.experiments.title')}
        </h2>
      </div>

      {#if experiments.length === 0}
        <p
          class="rounded-lg border border-dashed border-border bg-card px-4 py-10 text-center text-sm text-muted-foreground"
        >
          {t('analytics.experiments.empty')}
        </p>
      {:else}
        <div class="grid min-w-0 gap-4">
          {#each experiments as experiment (experiment.experimentKey)}
            {const readout = $derived(experimentReadouts[experiment.experimentKey])}
            {const statusMeta = $derived(experimentStatusMeta(experiment.status))}
            <Card class="min-w-0">
              <CardHeader
                class="flex min-w-0 flex-col gap-2 sm:flex-row sm:items-start sm:justify-between"
              >
                <div class="grid min-w-0 gap-1">
                  <div class="flex min-w-0 flex-wrap items-center gap-2">
                    <CardTitle as="h3" class="text-base">{experiment.name}</CardTitle>
                    <Badge variant={statusMeta.variant}>{statusMeta.label}</Badge>
                    {#if readout?.kind === 'small-sample'}
                      <Badge variant="outline">
                        {tc('charts.analytics.experiment.smallSample')}
                      </Badge>
                    {/if}
                  </div>
                  <CardDescription>
                    <code class="break-all text-xs">{experiment.experimentKey}</code>
                  </CardDescription>
                </div>
                <p class="shrink-0 text-xs text-muted-foreground tabular-nums">
                  {t('analytics.experiments.exposures')}:
                  <span class="font-semibold text-foreground">
                    {Number.isFinite(experiment.totalExposures)
                      ? formatNumber(experiment.totalExposures)
                      : '—'}
                  </span>
                </p>
              </CardHeader>

              <CardContent class="min-w-0">
                <Table>
                  <thead>
                    <tr>
                      <th scope="col">{t('analytics.experiments.colVariant')}</th>
                      <th scope="col" class="text-end">
                        {t('analytics.experiments.colExposures')}
                      </th>
                      <th scope="col" class="text-end">
                        {t('analytics.experiments.colConversions')}
                      </th>
                      <th scope="col" class="text-end">{t('analytics.experiments.colRate')}</th>
                    </tr>
                  </thead>
                  <tbody>
                    {#each experiment.variants as variant (variant.key)}
                      {const isWinner = $derived(
                        readout?.kind === 'winner' && readout.winnerKey === variant.key,
                      )}
                      <tr>
                        <td class="min-w-0">
                          <div class="grid min-w-0 gap-1">
                            <div class="flex min-w-0 flex-wrap items-center gap-1.5">
                              <span class="font-medium text-foreground">
                                {variant.label || variant.key}
                              </span>
                              {#if isWinner}
                                <Badge variant="success">
                                  {tc('charts.analytics.experiment.winner')}
                                </Badge>
                                {#if readout?.liftLabel}
                                  <span
                                    class="text-xs font-medium text-success tabular-nums"
                                  >
                                    {readout.liftLabel}
                                  </span>
                                {/if}
                              {/if}
                            </div>
                            <div
                              class="h-1.5 w-full max-w-44 overflow-hidden rounded-full bg-muted"
                              aria-hidden="true"
                            >
                              <div
                                class="h-full rounded-full bg-primary transition-[width] duration-300 ease-out"
                                style="width: {variantBarWidth(
                                  variant.conversionRatePct,
                                  experiment.variants,
                                )}"
                              ></div>
                            </div>
                          </div>
                        </td>
                        <td class="text-end tabular-nums">{formatNumber(variant.exposures)}</td>
                        <td class="text-end tabular-nums">{formatNumber(variant.conversions)}</td>
                        <td class="text-end font-semibold text-foreground tabular-nums">
                          {formatPct(variant.conversionRatePct)}
                        </td>
                      </tr>
                    {/each}
                  </tbody>
                </Table>
              </CardContent>
            </Card>
          {/each}
        </div>
      {/if}
    </section>
  </div>
</AppLayout>
