<script lang="ts">
  import { useChartI18n } from '@/lib/i18n-charts';
  import type { ChartEntityTone, RankedBarItem } from '@/types/charts';
  import EChart from './EChart.svelte';
  import {
    buildTooltipStyle,
    computeNiceScale,
    escapeHtml,
    formatSharePct,
    resolveEntityColor,
    useChartTheme,
    withAlpha,
    type EChartsOption,
  } from './echarts-setup';

  interface NormalizedRow {
    item: RankedBarItem;
    value: number;
    sharePct: number;
    shareLabel: string;
    formattedValue: string;
  }

  interface Props {
    items: RankedBarItem[];
    ariaLabel: string;
    tone?: ChartEntityTone;
    formatValue?: (value: number) => string;
    emptyLabel?: string;
    clickable?: boolean;
    selectedId?: string | null;
    preserveOrder?: boolean;
    showShare?: boolean;
    maxRows?: number;
    onSelect?: (item: RankedBarItem) => void;
  }

  let {
    items,
    ariaLabel,
    tone = 'accent',
    formatValue = undefined,
    emptyLabel = undefined,
    clickable = false,
    selectedId = null,
    preserveOrder = false,
    showShare = true,
    maxRows = 8,
    onSelect = undefined,
  }: Props = $props();

  const theme = useChartTheme();
  const chartI18n = useChartI18n();
  const tc = chartI18n.tc;
  const formatNumber = chartI18n.formatNumber;

  function formatVal(value: number): string {
    if (formatValue) {
      return formatValue(value);
    }
    return formatNumber(value);
  }

  function truncateLabel(raw: string, maxChars: number): string {
    const chars = Array.from(raw);
    if (chars.length <= maxChars) {
      return raw;
    }
    return `${chars.slice(0, Math.max(1, maxChars - 1)).join('').trimEnd()}…`;
  }

  function sanitizeRichText(text: string): string {
    return text.replace(/[{}|]/g, '');
  }

  function extractDataIndex(params: unknown): number | null {
    const first = Array.isArray(params) ? params[0] : params;
    if (typeof first === 'object' && first !== null && 'dataIndex' in first) {
      const raw = (first as { dataIndex: unknown }).dataIndex;
      if (typeof raw === 'number' && Number.isInteger(raw) && raw >= 0) {
        return raw;
      }
    }
    return null;
  }

  const rows: NormalizedRow[] = $derived.by(() => {
    if (items.length === 0) {
      return [];
    }

    let totalPositive = 0;
    for (const item of items) {
      if (Number.isFinite(item.value) && item.value > 0) {
        totalPositive += item.value;
      }
    }

    const ordered = preserveOrder
      ? [...items]
      : [...items].sort((a, b) => {
          const av = Number.isFinite(a.value) ? a.value : 0;
          const bv = Number.isFinite(b.value) ? b.value : 0;
          if (bv !== av) {
            return bv - av;
          }
          return a.label.localeCompare(b.label, chartI18n.locale.locale);
        });

    const limit = Math.max(1, Math.floor(maxRows));
    const belowThreshold = tc('charts.share.belowThreshold');

    return ordered.slice(0, limit).map((item) => {
      const safeValue = Number.isFinite(item.value) ? Math.max(0, item.value) : 0;
      const sharePct =
        item.sharePct !== undefined && Number.isFinite(item.sharePct)
          ? Math.max(0, item.sharePct)
          : totalPositive > 0
            ? (safeValue / totalPositive) * 100
            : 0;
      return {
        item,
        value: safeValue,
        sharePct,
        shareLabel: formatSharePct(sharePct, belowThreshold),
        formattedValue: formatVal(safeValue),
      };
    });
  });

  const chartHeight = $derived(`${Math.max(112, rows.length * 42 + 12)}px`);

  const entityColor = $derived(resolveEntityColor(theme.value, tone));

  function describeRow(index: number): string {
    const row = rows[index];
    if (!row) {
      return '';
    }
    const parts = [
      tc('charts.a11y.pointSummary', {
        label: row.item.label,
        value: row.formattedValue,
      }),
    ];
    if (showShare) {
      parts.push(tc('charts.share.ofTotal', { share: row.shareLabel }));
    }
    if (row.item.meta) {
      parts.push(row.item.meta);
    }
    return parts.join(', ');
  }

  function handleChartClick(params: unknown): void {
    if (!clickable) {
      return;
    }
    const idx = extractDataIndex(params);
    if (idx === null) {
      return;
    }
    const row = rows[idx];
    if (row) {
      onSelect?.(row.item);
    }
  }

  const chartOption: EChartsOption = $derived.by(() => {
    const t = theme.value;
    const hue = entityColor;
    const hasSelection = selectedId !== null && selectedId !== '';

    const xScale = computeNiceScale(
      rows.map((row) => row.value),
      { min: 0, splitNumber: 4, minCeiling: 1 },
    );

    const leftLabels = rows.map((row) => row.item.label);
    const rightLabels = rows.map((row) => row.item.id);

    return {
      backgroundColor: 'transparent',
      grid: {
        outerBoundsMode: 'same',
        outerBoundsContain: 'axisLabel',
        left: 4,
        right: 8,
        top: 6,
        bottom: 6,
      },
      tooltip: {
        ...buildTooltipStyle(t),
        trigger: 'axis',
        axisPointer: {
          type: 'shadow',
          shadowStyle: {
            color: withAlpha(t.mutedForeground, 0.08),
          },
        },
        formatter: (params: unknown) => {
          const idx = extractDataIndex(params);
          if (idx === null) {
            return '';
          }
          const row = rows[idx];
          if (!row) {
            return '';
          }

          const safeValue = escapeHtml(row.formattedValue);
          const safeLabel = escapeHtml(row.item.label);
          const lines: string[] = [
            `<div style="font-size:15px;font-weight:600;line-height:1.25;font-variant-numeric:tabular-nums;color:${escapeHtml(t.tooltipText)}">${safeValue}</div>`,
            `<div style="margin-top:2px;font-size:11px;color:${escapeHtml(t.tooltipMuted)}">${safeLabel}</div>`,
          ];

          const details: string[] = [];
          if (showShare) {
            details.push(tc('charts.share.ofTotal', { share: row.shareLabel }));
          }
          if (row.item.meta) {
            details.push(row.item.meta);
          }
          if (details.length > 0) {
            lines.push(
              `<div style="margin-top:6px;padding-top:6px;border-top:1px solid ${escapeHtml(t.tooltipBorder)};font-size:11px;font-variant-numeric:tabular-nums;color:${escapeHtml(t.tooltipMuted)}">${escapeHtml(details.join(' · '))}</div>`,
            );
          }

          return lines.join('');
        },
      },
      xAxis: {
        type: 'value',
        min: 0,
        max: xScale.max,
        show: false,
      },
      yAxis: [
        {
          type: 'category',
          inverse: true,
          data: leftLabels,
          axisLine: { show: false },
          axisTick: { show: false },
          splitLine: { show: false },
          axisLabel: {
            color: t.foreground,
            fontSize: 12,
            fontWeight: 500,
            fontFamily: t.fontFamily,
            margin: 10,
            formatter: (value: string) => truncateLabel(value, 14),
          },
        },
        {
          type: 'category',
          position: 'right',
          inverse: true,
          data: rightLabels,
          axisLine: { show: false },
          axisTick: { show: false },
          splitLine: { show: false },
          axisLabel: {
            fontFamily: t.fontFamily,
            fontSize: 12,
            margin: 10,
            formatter: (_value: string, index: number) => {
              const row = rows[index];
              if (!row) {
                return '';
              }
              const val = sanitizeRichText(row.formattedValue);
              if (showShare) {
                const share = sanitizeRichText(row.shareLabel);
                return `{val|${val}}{sep| · }{share|${share}}`;
              }
              return `{val|${val}}`;
            },
            rich: {
              val: {
                color: t.foreground,
                fontSize: 12,
                fontWeight: 600,
                fontFamily: t.fontFamily,
              },
              sep: {
                color: t.mutedForeground,
                fontSize: 11,
                fontFamily: t.fontFamily,
              },
              share: {
                color: t.mutedForeground,
                fontSize: 11,
                fontWeight: 400,
                fontFamily: t.fontFamily,
              },
            },
          },
        },
      ],
      series: [
        {
          type: 'bar',
          yAxisIndex: 0,
          barWidth: 10,
          cursor: clickable ? 'pointer' : 'default',
          showBackground: true,
          backgroundStyle: {
            color: withAlpha(t.border, 0.45),
            borderRadius: 5,
          },
          data: rows.map((row) => {
            const isSelected = hasSelection && row.item.id === selectedId;
            const color = hasSelection && !isSelected ? withAlpha(hue, 0.45) : hue;
            return {
              value: row.value,
              itemStyle: {
                color,
                borderRadius: [0, 5, 5, 0],
              },
            };
          }),
        },
      ],
    };
  });
</script>

{#if items.length === 0}
  <div
    class="flex min-h-40 items-center justify-center rounded-lg border border-dashed border-border px-4 py-10 text-center text-sm text-muted-foreground"
  >
    {emptyLabel ?? tc('charts.empty.noData')}
  </div>
{:else}
  <div class={clickable ? 'min-w-0 cursor-pointer' : 'min-w-0'}>
    <EChart
      option={chartOption}
      {ariaLabel}
      height={chartHeight}
      interactive={true}
      {clickable}
      pointCount={rows.length}
      describePoint={describeRow}
      onChartClick={handleChartClick}
    />
  </div>
{/if}
