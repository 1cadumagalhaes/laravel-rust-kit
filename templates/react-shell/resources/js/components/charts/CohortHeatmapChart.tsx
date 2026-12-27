/**
 * Cohort retention heatmap (weeks across the top, cohorts down the side) with
 * a share-of-accounts legend, `<40%` emphasis and an explicit missing-week
 * sentinel that renders as a dashed empty cell.
 */
import { useMemo } from 'react';
import { useChartI18n } from '@/lib/i18n-charts';
import type { CohortRowDatum } from '@/types/charts';
import EChart from './EChart';
import {
  buildTooltipStyle,
  escapeHtml,
  useChartTheme,
  withAlpha,
  type EChartsOption,
} from './echarts-setup';

export interface CohortHeatmapChartProps {
  cohorts: CohortRowDatum[];
  ariaLabel: string;
  weekLabels?: [string, string, string, string];
  emptyLabel?: string;
}

const MISSING_SENTINEL = -1;
const DEFAULT_WEEKS: [string, string, string, string] = ['W1', 'W2', 'W3', 'W4'];

interface HeatmapCellMeta {
  cohort: string;
  size: number;
  week: string;
  colIndex: number;
  rowIndex: number;
  isMissing: boolean;
  rawValue: number;
  encodedValue: number;
}

export function CohortHeatmapChart({
  cohorts,
  ariaLabel,
  weekLabels,
  emptyLabel,
}: CohortHeatmapChartProps) {
  const theme = useChartTheme();
  const { tc, formatNumber } = useChartI18n();

  const weeksKey = weekLabels ? weekLabels.join('\u0001') : '';

  const resolvedWeeks = useMemo<[string, string, string, string]>(() => {
    if (!weeksKey) {
      return DEFAULT_WEEKS;
    }
    const parts = weeksKey.split('\u0001');
    return [
      parts[0] ?? 'W1',
      parts[1] ?? 'W2',
      parts[2] ?? 'W3',
      parts[3] ?? 'W4',
    ];
  }, [weeksKey]);

  const cells = useMemo<HeatmapCellMeta[]>(() => {
    const weeks = resolvedWeeks;
    const result: HeatmapCellMeta[] = [];

    cohorts.forEach((row, rowIndex) => {
      const rawWeeks: readonly (number | null | undefined)[] = [
        row.w1,
        row.w2,
        row.w3,
        row.w4,
      ];
      rawWeeks.forEach((raw, colIndex) => {
        const week = weeks[colIndex] ?? `W${colIndex + 1}`;
        const safeRaw =
          typeof raw === 'number' && Number.isFinite(raw) ? raw : null;
        const isMissing = safeRaw === null;
        const rawValue = safeRaw ?? MISSING_SENTINEL;
        const encodedValue =
          safeRaw === null ? MISSING_SENTINEL : Math.max(0, Math.min(100, safeRaw));
        result.push({
          cohort: row.cohort,
          size: row.size,
          week,
          colIndex,
          rowIndex,
          isMissing,
          rawValue,
          encodedValue,
        });
      });
    });

    return result;
  }, [cohorts, resolvedWeeks]);

  const chartHeight = `${Math.max(160, cohorts.length * 42 + 44)}px`;

  const lowTierHue = theme.preset === 'amber' ? theme.destructive : theme.warning;

  const legendSwatches = useMemo(() => {
    const t = theme;
    return {
      healthy: {
        backgroundColor: withAlpha(t.primary, t.isDark ? 0.12 : 0.08),
        borderColor: withAlpha(t.primary, t.isDark ? 0.25 : 0.18),
      },
      watch: {
        backgroundColor: withAlpha(t.primary, t.isDark ? 0.28 : 0.22),
        borderColor: withAlpha(t.primary, t.isDark ? 0.38 : 0.3),
      },
      low: {
        backgroundColor: withAlpha(lowTierHue, t.isDark ? 0.36 : 0.3),
        borderColor: withAlpha(lowTierHue, t.isDark ? 0.5 : 0.42),
      },
      missing: {
        backgroundColor: 'transparent',
        borderColor: withAlpha(t.mutedForeground, 0.45),
      },
    };
  }, [theme, lowTierHue]);

  const describeCell = useMemo(
    () => (index: number): string => {
      const cell = cells[index];
      if (!cell) {
        return '';
      }
      if (cell.isMissing) {
        return tc('charts.cohort.missingTooltip', {
          cohort: cell.cohort,
          week: cell.week,
        });
      }
      return tc('charts.cohort.cellTooltip', {
        cohort: cell.cohort,
        week: cell.week,
        value: formatCellPct(cell.encodedValue, formatNumber),
        size: tc('charts.cohort.sizeLabel', { count: formatNumber(cell.size) }),
      });
    },
    [cells, tc, formatNumber],
  );

  const chartOption = useMemo<EChartsOption>(() => {
    const t = theme;
    const hue = lowTierHue;
    const weeks = resolvedWeeks;
    const data = cells.map((cell) => {
      const isLow = !cell.isMissing && cell.encodedValue < 40;
      const text = cell.isMissing
        ? '—'
        : isLow
          ? `▲ ${formatCellLabel(cell.encodedValue, formatNumber)}`
          : formatCellLabel(cell.encodedValue, formatNumber);

      return {
        value: [cell.colIndex, cell.rowIndex, cell.encodedValue] as [
          number,
          number,
          number,
        ],
        itemStyle: cell.isMissing
          ? {
              borderRadius: 8,
              borderColor: withAlpha(t.mutedForeground, 0.45),
              borderWidth: 1.5,
              borderType: 'dashed' as const,
              color: 'transparent',
            }
          : {
              borderRadius: 8,
              borderColor: t.card,
              borderWidth: 4,
            },
        label: {
          show: true,
          formatter: () => text,
          color: cell.isMissing ? t.mutedForeground : t.foreground,
          fontFamily: t.fontFamily,
          fontSize: 12,
          fontWeight: isLow ? 700 : 500,
        },
      };
    });

    return {
      grid: {
        outerBoundsMode: 'same',
        outerBoundsContain: 'axisLabel',
        top: 28,
        right: 6,
        bottom: 6,
        left: 6,
      },
      xAxis: {
        type: 'category',
        position: 'top',
        data: [...weeks],
        axisLine: { show: false },
        axisTick: { show: false },
        axisLabel: {
          color: t.mutedForeground,
          fontFamily: t.fontFamily,
          fontSize: 11,
          fontWeight: 500,
          margin: 8,
        },
        splitArea: { show: false },
      },
      yAxis: {
        type: 'category',
        inverse: true,
        data: cohorts.map((row) => row.cohort),
        axisLine: { show: false },
        axisTick: { show: false },
        axisLabel: {
          color: t.foreground,
          fontFamily: t.fontFamily,
          fontSize: 11,
          fontWeight: 500,
          margin: 10,
        },
        splitArea: { show: false },
      },
      visualMap: {
        type: 'piecewise',
        show: false,
        dimension: 2,
        outOfRange: {
          color: 'transparent',
        },
        pieces: [
          { value: MISSING_SENTINEL, color: 'transparent' },
          {
            gte: 0,
            lt: 40,
            color: withAlpha(hue, t.isDark ? 0.36 : 0.3),
          },
          {
            gte: 40,
            lt: 70,
            color: withAlpha(t.primary, t.isDark ? 0.28 : 0.22),
          },
          {
            gte: 70,
            lte: 100,
            color: withAlpha(t.primary, t.isDark ? 0.12 : 0.08),
          },
        ],
      },
      tooltip: {
        ...buildTooltipStyle(t),
        trigger: 'item',
        formatter: (params: unknown) => {
          const dataIndex =
            params &&
            typeof params === 'object' &&
            'dataIndex' in params &&
            typeof params.dataIndex === 'number'
              ? params.dataIndex
              : -1;
          const cell = cells[dataIndex];
          if (!cell) {
            return '';
          }
          if (cell.isMissing) {
            const title = tc('charts.cohort.missingTooltip', {
              cohort: cell.cohort,
              week: cell.week,
            });
            return [
              `<div style="font-weight:600;color:${escapeHtml(t.tooltipText)};">${escapeHtml(title)}</div>`,
              `<div style="margin-top:2px;font-size:11px;color:${escapeHtml(t.tooltipMuted)};">${escapeHtml(tc('charts.empty.pendingWeek'))}</div>`,
            ].join('');
          }

          const isLow = cell.encodedValue < 40;
          const valueText = formatCellPct(cell.encodedValue, formatNumber);
          const summary = tc('charts.cohort.cellTooltip', {
            cohort: cell.cohort,
            week: cell.week,
            value: valueText,
            size: tc('charts.cohort.sizeLabel', { count: formatNumber(cell.size) }),
          });
          const cue = isLow ? '▲ ' : '';
          return `<div style="font-weight:${isLow ? 700 : 600};font-variant-numeric:tabular-nums;color:${escapeHtml(t.tooltipText)};">${cue}${escapeHtml(summary)}</div>`;
        },
      },
      series: [
        {
          name: ariaLabel,
          type: 'heatmap',
          data,
          emphasis: {
            itemStyle: {
              borderColor: t.foreground,
              borderWidth: 1.5,
            },
          },
        },
      ],
    };
  }, [cells, cohorts, resolvedWeeks, theme, lowTierHue, ariaLabel, tc, formatNumber]);

  if (cohorts.length === 0) {
    return (
      <div className="flex min-h-40 items-center justify-center rounded-lg border border-dashed border-border px-4 py-10 text-center text-sm text-muted-foreground">
        {emptyLabel ?? tc('charts.empty.noData')}
      </div>
    );
  }

  return (
    <div className="grid min-w-0 gap-2">
      <div className="hidden flex-wrap items-center gap-3 text-xs text-muted-foreground sm:flex">
        <span className="inline-flex items-center gap-1.5">
          <span
            className="size-3 shrink-0 rounded-sm border"
            style={legendSwatches.healthy}
            aria-hidden="true"
          />
          <span>{tc('charts.cohort.tierHealthy')}</span>
        </span>
        <span className="inline-flex items-center gap-1.5">
          <span
            className="size-3 shrink-0 rounded-sm border"
            style={legendSwatches.watch}
            aria-hidden="true"
          />
          <span>{tc('charts.cohort.tierWatch')}</span>
        </span>
        <span className="inline-flex items-center gap-1.5 font-medium text-foreground">
          <span
            className="inline-flex size-3 shrink-0 items-center justify-center rounded-sm border text-[8px] leading-none"
            style={legendSwatches.low}
            aria-hidden="true"
          >
            ▲
          </span>
          <span>{tc('charts.cohort.tierLow')}</span>
        </span>
        <span className="inline-flex items-center gap-1.5">
          <span
            className="inline-flex size-3 shrink-0 items-center justify-center rounded-sm border border-dashed text-[9px] leading-none"
            style={legendSwatches.missing}
            aria-hidden="true"
          >
            —
          </span>
          <span>{tc('charts.cohort.tierMissing')}</span>
        </span>
      </div>

      <EChart
        option={chartOption}
        ariaLabel={ariaLabel}
        height={chartHeight}
        interactive={true}
        pointCount={cells.length}
        describePoint={describeCell}
      />
    </div>
  );
}

type FormatNumber = (value: number, options?: Intl.NumberFormatOptions) => string;

function formatCellLabel(value: number, formatNumber: FormatNumber): string {
  const clamped = Math.max(0, Math.min(100, value));
  if ((clamped >= 39.5 && clamped < 40) || (clamped >= 69.5 && clamped < 70)) {
    const floored = Math.floor(clamped * 10) / 10;
    return `${formatNumber(floored, {
      minimumFractionDigits: 1,
      maximumFractionDigits: 1,
    })}%`;
  }
  return `${Math.round(clamped)}%`;
}

function formatCellPct(value: number, formatNumber: FormatNumber): string {
  const clamped = Math.max(0, Math.min(100, value));
  return `${formatNumber(clamped, {
    minimumFractionDigits: 1,
    maximumFractionDigits: 1,
  })}%`;
}

export default CohortHeatmapChart;
