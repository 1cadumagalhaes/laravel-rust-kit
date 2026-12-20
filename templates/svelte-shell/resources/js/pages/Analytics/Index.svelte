<script lang="ts">
  import { router } from '@inertiajs/svelte';
  import { Download } from '@lucide/svelte';
  import AppLayout from '@/layouts/AppLayout.svelte';
  import AreaLineChart from '@/components/charts/AreaLineChart.svelte';
  import BarBreakdownChart from '@/components/charts/BarBreakdownChart.svelte';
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
  import { useI18n } from '@/lib/i18n.svelte';
  import { cn } from '@/lib/utils';
  import type { AnalyticsPageProps } from '@/types/pages';

  type TimeseriesMetric = 'revenueMinor' | 'activeUsers' | 'conversions';

  let {
    filters,
    kpis,
    timeseries,
    funnel,
    byProvider,
    cohorts,
    experiments,
  }: AnalyticsPageProps = $props();

  const i18n = useI18n();
  const t = i18n.t;
  const formatMoney = i18n.formatMoney;
  const formatNumber = i18n.formatNumber;

  let activeMetric = $state<TimeseriesMetric>('revenueMinor');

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

  function updateFilters(patch: Partial<AnalyticsPageProps['filters']>): void {
    const next = {
      range: patch.range ?? filters.range,
      provider: patch.provider ?? filters.provider,
      granularity: patch.granularity ?? filters.granularity,
    };
    router.get('/analytics', next, { preserveState: true, preserveScroll: true });
  }

  function formatMoneyValue(minorUnits: number): string {
    return formatMoney({ minorUnits, currency: kpis.currency });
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

  const kpiCards = $derived([
    { label: t('analytics.kpi.mrr'), value: formatMoneyValue(kpis.mrrMinor) },
    { label: t('analytics.kpi.arpu'), value: formatMoneyValue(kpis.arpuMinor) },
    { label: t('analytics.kpi.churnRate'), value: formatPct(kpis.churnRatePct) },
    { label: t('analytics.kpi.conversionRate'), value: formatPct(kpis.conversionRatePct) },
    { label: t('analytics.kpi.activeUsers'), value: formatNumber(kpis.activeUsers) },
    { label: t('analytics.kpi.netRevenue'), value: formatMoneyValue(kpis.netRevenueMinor) },
  ]);

  const timeseriesData = $derived(
    timeseries.map((point) => ({
      label: point.label,
      value: point[activeMetric],
    })),
  );

  const timeseriesFormat = $derived(
    activeMetric === 'revenueMinor'
      ? formatMoneyValue
      : (value: number) => formatNumber(value),
  );

  const activeMetricLabel = $derived(
    metricTabs.find((tab) => tab.id === activeMetric)?.label ?? '',
  );

  const providerChartData = $derived(
    byProvider.map((entry) => ({
      label: providerLabel(entry.provider),
      value: entry.revenueMinor,
      meta: `${formatPct(entry.sharePct)} · ${formatNumber(entry.paymentsCount)}`,
    })),
  );

  const maxFunnelCount = $derived.by(() => {
    let max = 0;
    for (const step of funnel) {
      if (step.count > max) {
        max = step.count;
      }
    }
    return max > 0 ? max : 1;
  });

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
    <header class="flex flex-col gap-3 sm:flex-row sm:items-start sm:justify-between">
      <div class="grid min-w-0 gap-1">
        <h1 class="text-2xl font-semibold tracking-tight text-foreground">
          {t('analytics.title')}
        </h1>
        <p class="text-sm text-muted-foreground">{t('analytics.description')}</p>
      </div>

      <Button type="button" variant="outline" onclick={exportCsv}>
        <Download class="size-4 shrink-0" aria-hidden="true" />
        {t('analytics.exportCsv')}
      </Button>
    </header>

    <Card class="min-w-0">
      <CardContent class="grid min-w-0 gap-4 p-4 sm:grid-cols-3">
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
      </CardContent>
    </Card>

    <section class="grid min-w-0 gap-4 sm:grid-cols-2 lg:grid-cols-3">
      {#each kpiCards as kpi (kpi.label)}
        <Card class="min-w-0">
          <CardContent class="grid min-w-0 gap-1 p-5">
            <p class="text-xs font-medium text-muted-foreground">{kpi.label}</p>
            <p class="text-2xl font-semibold tracking-tight text-foreground tabular-nums">
              {kpi.value}
            </p>
          </CardContent>
        </Card>
      {/each}
    </section>

    <Card class="min-w-0">
      <CardHeader class="flex flex-col gap-3 sm:flex-row sm:items-start sm:justify-between">
        <div class="grid min-w-0 gap-1">
          <CardTitle as="h2" class="text-base">
            {t('analytics.charts.timeseriesTitle')}
          </CardTitle>
          <CardDescription>{t('analytics.charts.timeseriesDescription')}</CardDescription>
        </div>

        <div
          role="group"
          aria-label={t('analytics.charts.timeseriesTitle')}
          class="inline-flex flex-wrap rounded-lg border border-border bg-muted p-0.5"
        >
          {#each metricTabs as tab (tab.id)}
            <button
              type="button"
              aria-pressed={activeMetric === tab.id}
              class={cn(
                'min-h-10 rounded-md px-3 text-xs font-medium transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring',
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
        <AreaLineChart
          data={timeseriesData}
          ariaLabel={t('analytics.charts.timeseriesTitle')}
          formatValue={timeseriesFormat}
          emptyLabel={t('analytics.empty')}
          valueLabel={activeMetricLabel}
        />
      </CardContent>
    </Card>

    <div class="grid min-w-0 gap-4 lg:grid-cols-2">
      <Card class="min-w-0">
        <CardHeader>
          <CardTitle as="h2" class="text-base">{t('analytics.funnel.title')}</CardTitle>
          <CardDescription>{t('analytics.funnel.description')}</CardDescription>
        </CardHeader>
        <CardContent class="min-w-0">
          {#if funnel.length === 0}
            <p
              class="rounded-lg border border-dashed border-border px-4 py-10 text-center text-sm text-muted-foreground"
            >
              {t('analytics.funnel.empty')}
            </p>
          {:else}
            <ul class="grid min-w-0 gap-3.5">
              {#each funnel as step (step.step)}
                <li class="grid min-w-0 gap-1.5">
                  <div class="flex flex-wrap items-baseline justify-between gap-2 text-sm">
                    <span class="font-medium text-foreground">{funnelStepLabel(step.step)}</span>
                    <span class="flex items-baseline gap-2 tabular-nums">
                      <span class="font-semibold text-foreground">{formatNumber(step.count)}</span>
                      <span class="text-xs text-muted-foreground">
                        {step.ratePct.toFixed(1)}{t('analytics.funnel.conversionSuffix')}
                      </span>
                    </span>
                  </div>
                  <div class="h-2.5 w-full overflow-hidden rounded-full bg-muted" aria-hidden="true">
                    <div
                      class="h-full rounded-full bg-primary transition-[width] duration-300 ease-out"
                      style="width: {Math.min(100, Math.max(2, (step.count / maxFunnelCount) * 100))}%"
                    ></div>
                  </div>
                </li>
              {/each}
            </ul>
          {/if}
        </CardContent>
      </Card>

      <Card class="min-w-0">
        <CardHeader>
          <CardTitle as="h2" class="text-base">{t('analytics.charts.providerTitle')}</CardTitle>
          <CardDescription>{t('analytics.charts.providerDescription')}</CardDescription>
        </CardHeader>
        <CardContent class="min-w-0">
          <BarBreakdownChart
            data={providerChartData}
            ariaLabel={t('analytics.charts.providerTitle')}
            formatValue={formatMoneyValue}
            emptyLabel={t('analytics.empty')}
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
                  <td class="text-end tabular-nums">{formatPct(entry.sharePct)}</td>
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
        <CardDescription>{t('analytics.cohorts.description')}</CardDescription>
      </CardHeader>
      <CardContent class="min-w-0">
        {#if cohorts.length === 0}
          <p
            class="rounded-lg border border-dashed border-border px-4 py-10 text-center text-sm text-muted-foreground"
          >
            {t('analytics.cohorts.empty')}
          </p>
        {:else}
          <Table caption={t('analytics.cohorts.caption')}>
            <thead>
              <tr>
                <th scope="col">{t('analytics.cohorts.colCohort')}</th>
                <th scope="col" class="text-end">{t('analytics.cohorts.colSize')}</th>
                <th scope="col" class="text-end">{t('analytics.cohorts.w1')}</th>
                <th scope="col" class="text-end">{t('analytics.cohorts.w2')}</th>
                <th scope="col" class="text-end">{t('analytics.cohorts.w3')}</th>
                <th scope="col" class="text-end">{t('analytics.cohorts.w4')}</th>
              </tr>
            </thead>
            <tbody>
              {#each cohorts as cohort (cohort.cohort)}
                <tr>
                  <td class="font-medium text-foreground tabular-nums">{cohort.cohort}</td>
                  <td class="text-end tabular-nums">{formatNumber(cohort.size)}</td>
                  <td
                    class="text-end font-medium text-foreground tabular-nums"
                    style="background-color: {cohortTint(cohort.w1)}"
                  >
                    {formatPct(cohort.w1)}
                  </td>
                  <td
                    class="text-end font-medium text-foreground tabular-nums"
                    style="background-color: {cohortTint(cohort.w2)}"
                  >
                    {formatPct(cohort.w2)}
                  </td>
                  <td
                    class="text-end font-medium text-foreground tabular-nums"
                    style="background-color: {cohortTint(cohort.w3)}"
                  >
                    {formatPct(cohort.w3)}
                  </td>
                  <td
                    class="text-end font-medium text-foreground tabular-nums"
                    style="background-color: {cohortTint(cohort.w4)}"
                  >
                    {formatPct(cohort.w4)}
                  </td>
                </tr>
              {/each}
            </tbody>
          </Table>
        {/if}
      </CardContent>
    </Card>

    <section class="grid min-w-0 gap-4">
      <div class="grid min-w-0 gap-1">
        <h2 class="text-lg font-semibold tracking-tight text-foreground">
          {t('analytics.experiments.title')}
        </h2>
        <p class="text-sm text-muted-foreground">{t('analytics.experiments.description')}</p>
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
            {const statusMeta = $derived(experimentStatusMeta(experiment.status))}
            <Card class="min-w-0">
              <CardHeader class="flex flex-col gap-2 sm:flex-row sm:items-start sm:justify-between">
                <div class="grid min-w-0 gap-1">
                  <div class="flex flex-wrap items-center gap-2">
                    <CardTitle as="h3" class="text-base">{experiment.name}</CardTitle>
                    <Badge variant={statusMeta.variant}>
                      {statusMeta.label}
                    </Badge>
                  </div>
                  <CardDescription>
                    <code class="text-xs">{experiment.experimentKey}</code>
                  </CardDescription>
                </div>
                <p class="text-xs text-muted-foreground tabular-nums">
                  {t('analytics.experiments.exposures')}:
                  <span class="font-semibold text-foreground">
                    {formatNumber(experiment.totalExposures)}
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
                      <tr>
                        <td>
                          <div class="grid gap-1">
                            <span class="font-medium text-foreground">
                              {variant.label || variant.key}
                            </span>
                            <div
                              class="h-1.5 w-full max-w-44 overflow-hidden rounded-full bg-muted"
                              aria-hidden="true"
                            >
                              <div
                                class="h-full rounded-full bg-primary transition-[width] duration-300 ease-out"
                                style="width: {Math.min(100, Math.max(0, (variant.conversionRatePct / variantMaxRate(experiment.variants)) * 100))}%"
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
