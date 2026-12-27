/**
 * Bullet rows: actual bar against a target/ceiling line with qualitative
 * range bands, rendered one compact chart per row inside a labelled list.
 */
import { useMemo } from 'react';
import { useChartI18n } from '@/lib/i18n-charts';
import type { BulletItem, ChartThemeTokens } from '@/types/charts';
import EChart from './EChart';
import {
  buildTooltipStyle,
  escapeHtml,
  useChartTheme,
  withAlpha,
  type EChartsOption,
} from './echarts-setup';

export interface BulletChartProps {
  items: BulletItem[];
  ariaLabel: string;
  emptyLabel?: string;
}

interface BulletRowModel {
  item: BulletItem;
  isLowerIsBetter: boolean;
  isOverCeiling: boolean;
  directionLabel: string;
  targetLabel: string;
  ariaText: string;
  option: EChartsOption;
}

type TranslateChart = (
  key: string,
  params?: Record<string, string | number>,
) => string;

function clampRange(value: number, max: number): number {
  if (!Number.isFinite(value)) {
    return 0;
  }
  return Math.max(0, Math.min(max, value));
}

function buildRowOption(
  item: BulletItem,
  theme: ChartThemeTokens,
  tc: TranslateChart,
): { isOverCeiling: boolean; option: EChartsOption } {
  const t = theme;
  const isLower = item.polarity === 'lower-is-better';
  const safeValue = Number.isFinite(item.value) ? Math.max(0, item.value) : 0;
  const safeTarget = Number.isFinite(item.target) ? Math.max(0, item.target) : 0;

  const rangeMax =
    item.ranges && Number.isFinite(item.ranges[2]) ? Math.max(0, item.ranges[2]) : 0;
  const explicitMax =
    item.max !== undefined && Number.isFinite(item.max) ? Math.max(0, item.max) : 0;
  const isAllZeroLower = isLower && safeTarget === 0 && safeValue === 0 && !item.ranges;
  const defaultMultiplier = isLower ? 1.8 : 1.2;
  const computedBase = Math.max(
    safeValue,
    safeTarget * defaultMultiplier,
    rangeMax,
    explicitMax,
  );
  const scaleMax =
    explicitMax > 0
      ? Math.max(explicitMax, safeValue, safeTarget)
      : isAllZeroLower
        ? 1
        : computedBase > 0
          ? computedBase
          : 1;

  let r1: number;
  let r2: number;
  if (item.ranges) {
    r1 = clampRange(item.ranges[0], scaleMax);
    r2 = Math.max(r1, clampRange(item.ranges[1], scaleMax));
  } else if (isLower) {
    if (safeTarget === 0 && safeValue === 0) {
      r1 = scaleMax * 0.5;
      r2 = scaleMax * 0.75;
    } else {
      r1 = clampRange(safeTarget, scaleMax);
      r2 = Math.max(r1, clampRange(safeTarget * 1.5, scaleMax));
    }
  } else {
    r1 = clampRange(safeTarget * 0.5, scaleMax);
    r2 = Math.max(r1, clampRange(safeTarget * 0.85, scaleMax));
  }

  const darkBand = withAlpha(t.foreground, t.isDark ? 0.28 : 0.22);
  const midBand = withAlpha(t.foreground, t.isDark ? 0.17 : 0.13);
  const lightBand = withAlpha(t.foreground, t.isDark ? 0.08 : 0.06);

  // Higher-is-better: poor (dark) -> satisfactory (mid) -> good (light).
  // Lower-is-better reverses order: good (light) -> watch (mid) -> poor (dark).
  const bandColors: readonly [string, string, string] = isLower
    ? [lightBand, midBand, darkBand]
    : [darkBand, midBand, lightBand];

  const isOverCeiling = isLower && safeValue > safeTarget;
  let barColor = t.primary;
  if (isOverCeiling) {
    if (t.preset === 'amber') {
      barColor = t.destructive;
    } else if (t.preset === 'rose') {
      barColor = t.warning;
    } else {
      barColor = safeValue > safeTarget * 1.5 ? t.destructive : t.warning;
    }
  }

  const targetCaption = isLower
    ? tc('charts.series.ceiling')
    : tc('charts.series.target');
  const actualCaption = tc('charts.series.actual');
  const pctText =
    safeTarget > 0 ? `${((safeValue / safeTarget) * 100).toFixed(0)}%` : '—';
  const safeTooltipText = escapeHtml(t.tooltipText);
  const safeTooltipMuted = escapeHtml(t.tooltipMuted);
  const safeBarColor = escapeHtml(barColor);

  const option: EChartsOption = {
    grid: { top: 4, bottom: 4, left: 2, right: 2 },
    xAxis: {
      type: 'value',
      min: 0,
      max: scaleMax,
      show: false,
    },
    yAxis: {
      type: 'category',
      data: [item.label],
      show: false,
    },
    tooltip: {
      ...buildTooltipStyle(t),
      trigger: 'axis',
      axisPointer: { type: 'none' },
      formatter: () => {
        const directionSuffix = isLower
          ? `<div style="margin-top:2px;font-size:11px;color:${safeTooltipMuted};">${escapeHtml(item.directionCue ?? tc('charts.delta.lowerIsBetter'))}</div>`
          : '';
        return [
          `<div style="font-weight:600;color:${safeTooltipText};">${escapeHtml(item.label)}</div>`,
          directionSuffix,
          `<div style="margin-top:4px;display:flex;align-items:baseline;justify-content:space-between;gap:16px;">`,
          `<span style="display:inline-flex;align-items:center;gap:6px;color:${safeTooltipMuted};">`,
          `<span style="display:inline-block;width:8px;height:8px;border-radius:9999px;background:${safeBarColor};flex-shrink:0;"></span>`,
          `${escapeHtml(actualCaption)}</span>`,
          `<span style="font-weight:600;font-variant-numeric:tabular-nums;color:${safeTooltipText};">${isOverCeiling ? '▲ ' : ''}${escapeHtml(item.formattedValue)}</span>`,
          `</div>`,
          `<div style="margin-top:2px;display:flex;align-items:baseline;justify-content:space-between;gap:16px;">`,
          `<span style="color:${safeTooltipMuted};">${escapeHtml(targetCaption)}</span>`,
          `<span style="font-variant-numeric:tabular-nums;color:${safeTooltipText};">${escapeHtml(item.formattedTarget)}</span>`,
          `</div>`,
          `<div style="margin-top:2px;display:flex;align-items:baseline;justify-content:space-between;gap:16px;">`,
          `<span style="color:${safeTooltipMuted};">%</span>`,
          `<span style="font-variant-numeric:tabular-nums;color:${safeTooltipMuted};">${escapeHtml(pctText)}</span>`,
          `</div>`,
        ].join('');
      },
    },
    series: [
      {
        name: item.label,
        type: 'bar',
        data: [safeValue],
        barWidth: 10,
        z: 3,
        itemStyle: {
          color: barColor,
          borderRadius: [0, 3, 3, 0],
        },
        markArea: {
          silent: true,
          animation: false,
          data: [
            [{ xAxis: 0, itemStyle: { color: bandColors[0] } }, { xAxis: r1 }],
            [{ xAxis: r1, itemStyle: { color: bandColors[1] } }, { xAxis: r2 }],
            [{ xAxis: r2, itemStyle: { color: bandColors[2] } }, { xAxis: scaleMax }],
          ],
        },
        markLine: {
          silent: true,
          animation: false,
          symbol: ['none', 'none'],
          label: { show: false },
          lineStyle: {
            type: 'solid',
            width: 2.5,
            color: t.foreground,
          },
          z: 4,
          data: [{ xAxis: safeTarget }],
        },
      },
    ],
  };

  return { isOverCeiling, option };
}

export function BulletChart({ items, ariaLabel, emptyLabel }: BulletChartProps) {
  const theme = useChartTheme();
  const { tc } = useChartI18n();

  const rows = useMemo<BulletRowModel[]>(
    () =>
      items.map((item) => {
        const isLowerIsBetter = item.polarity === 'lower-is-better';
        const directionLabel = isLowerIsBetter
          ? (item.directionCue ?? tc('charts.delta.lowerIsBetter'))
          : '';
        const targetLabel = isLowerIsBetter
          ? tc('charts.series.ceiling')
          : tc('charts.series.target');
        const baseAria = tc('charts.a11y.bullet', {
          label: item.label,
          value: item.formattedValue,
          target: item.formattedTarget,
        });
        const ariaText = isLowerIsBetter ? `${baseAria} (${directionLabel})` : baseAria;
        const { isOverCeiling, option } = buildRowOption(item, theme, tc);

        return {
          item,
          isLowerIsBetter,
          isOverCeiling,
          directionLabel,
          targetLabel,
          ariaText,
          option,
        };
      }),
    [items, theme, tc],
  );

  if (items.length === 0) {
    return (
      <div className="flex min-h-32 items-center justify-center rounded-lg border border-dashed border-border px-4 py-8 text-center text-sm text-muted-foreground">
        {emptyLabel ?? tc('charts.empty.noData')}
      </div>
    );
  }

  return (
    <div role="list" aria-label={ariaLabel} className="grid min-w-0 gap-4">
      {rows.map((row) => (
        <div key={row.item.id} role="listitem" className="grid min-w-0 gap-1.5">
          <div className="flex flex-wrap items-baseline justify-between gap-2 text-sm">
            <div className="flex min-w-0 flex-wrap items-baseline gap-x-2 gap-y-0.5">
              <span className="min-w-0 truncate font-medium text-foreground">
                {row.item.label}
              </span>
              {row.isLowerIsBetter ? (
                <span className="shrink-0 text-xs text-muted-foreground">
                  {row.directionLabel}
                </span>
              ) : null}
            </div>
            <div className="flex shrink-0 items-baseline gap-1.5 tabular-nums">
              <span className="font-semibold text-foreground">
                {row.isOverCeiling
                  ? `▲ ${row.item.formattedValue}`
                  : row.item.formattedValue}
              </span>
              <span className="text-xs text-muted-foreground">
                / {row.targetLabel} {row.item.formattedTarget}
              </span>
            </div>
          </div>

          <EChart
            option={row.option}
            ariaLabel={row.ariaText}
            height="36px"
            interactive={true}
            pointCount={1}
            describePoint={() => row.ariaText}
          />
        </div>
      ))}
    </div>
  );
}

export default BulletChart;
