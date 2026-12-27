<script lang="ts">
  import { useChartI18n } from '@/lib/i18n-charts';
  import type { SegmentedShareItem } from '@/types/charts';
  import EChart from './EChart.svelte';
  import {
    buildTooltipStyle,
    escapeHtml,
    formatSharePct,
    useChartTheme,
    withAlpha,
    type EChartsOption,
  } from './echarts-setup';

  interface SegmentModel {
    item: SegmentedShareItem;
    sharePct: number;
    shareLabel: string;
    valueLabel: string;
    showValueInLegend: boolean;
    color: string;
    displayColor: string;
    isSelected: boolean;
    isDimmed: boolean;
  }

  interface Props {
    items: SegmentedShareItem[];
    ariaLabel: string;
    formatValue?: (value: number) => string;
    emptyLabel?: string;
    clickable?: boolean;
    selectedId?: string | null;
    onSelect?: (item: SegmentedShareItem) => void;
  }

  let {
    items,
    ariaLabel,
    formatValue = undefined,
    emptyLabel = undefined,
    clickable = false,
    selectedId = null,
    onSelect = undefined,
  }: Props = $props();

  const theme = useChartTheme();
  const chartI18n = useChartI18n();
  const tc = chartI18n.tc;
  const formatNumber = chartI18n.formatNumber;

  const positiveSorted: SegmentedShareItem[] = $derived(
    items
      .filter((item) => Number.isFinite(item.value) && item.value > 0)
      .slice()
      .sort((a, b) => b.value - a.value),
  );

  const totalValue: number = $derived(
    positiveSorted.reduce((acc, item) => acc + item.value, 0),
  );

  const isEmpty: boolean = $derived(
    items.length === 0 || positiveSorted.length === 0 || totalValue <= 0,
  );

  function buildCategoryPalette(): readonly string[] {
    const t = theme.value;
    const violet = t.isDark ? '#c084fc' : '#7c3aed';
    const teal = t.isDark ? '#2dd4bf' : '#0f766e';
    const slate = t.isDark ? '#94a3b8' : '#64748b';

    switch (t.preset) {
      case 'amber':
        return [t.primary, t.info, t.money, violet, slate];
      case 'emerald':
        return [t.primary, t.info, t.warning, violet, slate];
      case 'rose':
        return [t.primary, t.info, t.money, t.warning, slate];
      case 'zinc':
        return [t.primary, t.info, t.money, t.warning, violet];
      case 'default':
      default:
        return [t.primary, t.money, t.warning, teal, slate];
    }
  }

  const hasSelection = $derived(Boolean(selectedId && selectedId.trim() !== ''));

  const segments: SegmentModel[] = $derived.by(() => {
    const t = theme.value;
    const total = totalValue;
    if (total <= 0) {
      return [];
    }

    const palette = buildCategoryPalette();
    const selectionActive = hasSelection;
    const belowThreshold = tc('charts.share.belowThreshold');

    return positiveSorted.map((item, index) => {
      const sharePct =
        item.sharePct !== undefined && Number.isFinite(item.sharePct)
          ? Math.max(0, item.sharePct)
          : (item.value / total) * 100;
      const color = palette[index % palette.length] ?? t.primary;
      const isSelected = selectionActive && selectedId === item.id;
      const isDimmed = selectionActive && !isSelected;
      const displayColor = isDimmed ? withAlpha(color, 0.35) : color;
      const showValueInLegend =
        Boolean(formatValue) || item.formattedValue !== undefined;
      const valueLabel =
        item.formattedValue ??
        (formatValue ? formatValue(item.value) : formatNumber(item.value));

      return {
        item,
        sharePct,
        shareLabel: formatSharePct(sharePct, belowThreshold),
        valueLabel,
        showValueInLegend,
        color,
        displayColor,
        isSelected,
        isDimmed,
      };
    });
  });

  const fullAriaLabel = $derived.by(() => {
    if (segments.length === 0) {
      return ariaLabel;
    }
    const breakdown = segments
      .map((seg) => `${seg.item.label} ${seg.shareLabel}`)
      .join(', ');
    return `${ariaLabel}: ${breakdown}`;
  });

  const chartOption: EChartsOption = $derived.by(() => {
    const t = theme.value;
    const shareSum = segments.reduce((acc, seg) => acc + seg.sharePct, 0);
    const axisMax = Math.max(100, shareSum);

    return {
      grid: { top: 8, bottom: 8, left: 2, right: 2 },
      xAxis: {
        type: 'value',
        min: 0,
        max: axisMax,
        show: false,
      },
      yAxis: {
        type: 'category',
        data: ['share'],
        show: false,
      },
      tooltip: {
        ...buildTooltipStyle(t),
        trigger: 'item',
        formatter: (params: unknown) => {
          const segmentIndex =
            params &&
            typeof params === 'object' &&
            'seriesIndex' in params &&
            typeof params.seriesIndex === 'number'
              ? params.seriesIndex
              : -1;
          const seg = segments[segmentIndex];
          if (!seg) {
            return '';
          }
          return [
            `<div style="display:flex;align-items:center;gap:6px;font-weight:600;color:${escapeHtml(t.tooltipText)};">`,
            `<span style="display:inline-block;width:8px;height:8px;border-radius:9999px;background:${escapeHtml(seg.color)};flex-shrink:0;"></span>`,
            `<span>${escapeHtml(seg.item.label)}</span>`,
            `</div>`,
            `<div style="margin-top:4px;display:flex;align-items:baseline;justify-content:space-between;gap:16px;font-variant-numeric:tabular-nums;">`,
            `<span style="font-weight:600;color:${escapeHtml(t.tooltipText)};">${escapeHtml(seg.valueLabel)}</span>`,
            `<span style="color:${escapeHtml(t.tooltipMuted)};">${escapeHtml(tc('charts.share.ofTotal', { share: seg.shareLabel }))}</span>`,
            `</div>`,
          ].join('');
        },
      },
      series: segments.map((seg) => ({
        name: seg.item.label,
        type: 'bar' as const,
        stack: 'share',
        barWidth: 12,
        cursor: clickable ? 'pointer' : 'default',
        data: [seg.sharePct],
        itemStyle: {
          color: seg.displayColor,
          borderRadius: 6,
          borderColor: t.card,
          borderWidth: 2,
        },
        emphasis: {
          itemStyle: {
            borderColor: t.card,
            borderWidth: 2,
          },
        },
      })),
    };
  });

  function handleChartClick(params: unknown): void {
    if (!clickable) {
      return;
    }
    const segmentIndex =
      params &&
      typeof params === 'object' &&
      'seriesIndex' in params &&
      typeof params.seriesIndex === 'number'
        ? params.seriesIndex
        : -1;
    const seg = segments[segmentIndex];
    if (seg) {
      onSelect?.(seg.item);
    }
  }
</script>

{#if isEmpty}
  <div
    class="flex min-h-20 items-center justify-center rounded-lg border border-dashed border-border px-4 py-6 text-center text-sm text-muted-foreground"
  >
    {emptyLabel ?? tc('charts.empty.noData')}
  </div>
{:else}
  <div class="grid min-w-0 gap-2">
    <EChart
      option={chartOption}
      ariaLabel={fullAriaLabel}
      height="40px"
      interactive={false}
      {clickable}
      onChartClick={handleChartClick}
    />

    <div class="flex min-w-0 flex-wrap items-center gap-x-4 gap-y-2 text-xs">
      {#each segments as seg (seg.item.id)}
        {#if clickable}
          <button
            type="button"
            aria-pressed={seg.isSelected}
            class={[
              'inline-flex min-h-8 items-center gap-1.5 rounded-md px-2 py-1 text-left transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring',
              seg.isSelected
                ? 'bg-muted/70 text-foreground ring-1 ring-inset ring-border'
                : seg.isDimmed
                  ? 'text-muted-foreground opacity-65 hover:bg-muted/40 hover:opacity-100'
                  : 'text-foreground hover:bg-muted/50',
            ]}
            onclick={() => onSelect?.(seg.item)}
          >
            <span
              class="size-2.5 shrink-0 rounded-full"
              style="background-color: {seg.displayColor}"
              aria-hidden="true"
            ></span>
            <span class="font-medium">{seg.item.label}</span>
            {#if seg.showValueInLegend}
              <span class="tabular-nums text-foreground">{seg.valueLabel}</span>
            {/if}
            <span class="tabular-nums text-muted-foreground">{seg.shareLabel}</span>
          </button>
        {:else}
          <span
            class={[
              'inline-flex min-h-6 items-center gap-1.5',
              seg.isDimmed ? 'text-muted-foreground opacity-65' : 'text-foreground',
            ]}
          >
            <span
              class="size-2.5 shrink-0 rounded-full"
              style="background-color: {seg.displayColor}"
              aria-hidden="true"
            ></span>
            <span class="font-medium">{seg.item.label}</span>
            {#if seg.showValueInLegend}
              <span class="tabular-nums text-foreground">{seg.valueLabel}</span>
            {/if}
            <span class="tabular-nums text-muted-foreground">{seg.shareLabel}</span>
          </span>
        {/if}
      {/each}
    </div>
  </div>
{/if}
