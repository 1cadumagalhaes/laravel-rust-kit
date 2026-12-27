/**
 * Line + area trend chart with an optional dashed previous-period series,
 * partial-period tail, secondary value tooltip row and keyboard point walk.
 */
import { useCallback, useMemo } from 'react';
import { useChartI18n } from '@/lib/i18n-charts';
import type {
  ChartEntityTone,
  DeltaDirection,
  TimeSeriesPoint,
} from '@/types/charts';
import EChart from './EChart';
import {
  buildTooltipStyle,
  computeDeltaBadge,
  computeNiceScale,
  echarts,
  escapeHtml,
  formatCompactCount,
  resolveEntityColor,
  useChartTheme,
  withAlpha,
  type EChartsOption,
} from './echarts-setup';

export interface TimeSeriesChartProps {
  data: TimeSeriesPoint[];
  previousData?: TimeSeriesPoint[];
  ariaLabel: string;
  seriesLabel?: string;
  previousLabel?: string;
  tone?: ChartEntityTone;
  formatValue?: (value: number) => string;
  formatAxisTick?: (value: number) => string;
  emptyLabel?: string;
  height?: string;
  yMinCeiling?: number;
  polarity?: DeltaDirection;
  deltaMinBase?: number;
  secondaryValues?: (number | undefined)[];
  secondaryLabel?: string;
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

function shouldShowXLabel(index: number, count: number): boolean {
  if (count <= 7) {
    return true;
  }
  if (index === 0 || index === count - 1) {
    return true;
  }
  const step = Math.ceil((count - 1) / 5);
  return index % step === 0 && count - 1 - index >= Math.ceil(step * 0.5);
}

function buildDeltaColor(
  tone: 'positive' | 'negative' | 'neutral',
  muted: string,
): string {
  if (tone === 'positive') {
    return '#4ade80';
  }
  if (tone === 'negative') {
    return '#f87171';
  }
  return muted;
}

export function TimeSeriesChart({
  data,
  previousData,
  ariaLabel,
  seriesLabel,
  previousLabel,
  tone = 'accent',
  formatValue,
  formatAxisTick,
  emptyLabel,
  height = '260px',
  yMinCeiling = 4,
  polarity = 'higher-is-better',
  deltaMinBase = 5,
  secondaryValues,
  secondaryLabel,
}: TimeSeriesChartProps) {
  const theme = useChartTheme();
  const { locale, tc, formatNumber } = useChartI18n();

  const formatVal = useCallback(
    (value: number): string =>
      formatValue ? formatValue(value) : formatNumber(value),
    [formatValue, formatNumber],
  );

  const formatTick = useCallback(
    (value: number): string =>
      formatAxisTick
        ? formatAxisTick(value)
        : formatCompactCount(value, locale.locale),
    [formatAxisTick, locale.locale],
  );

  const hasPrevious = useMemo(
    () =>
      Array.isArray(previousData) &&
      previousData.some((point) => Number.isFinite(point.value)),
    [previousData],
  );

  const hasPartialTail = useMemo(() => {
    if (data.length < 2) {
      return false;
    }
    return data[data.length - 1]?.partial === true;
  }, [data]);

  const entityColor = useMemo(() => resolveEntityColor(theme, tone), [theme, tone]);

  const resolvedSeriesLabel = seriesLabel ?? tc('charts.series.thisPeriod');
  const resolvedPreviousLabel = previousLabel ?? tc('charts.series.previousPeriod');

  /**
   * Series index passed to `EChart` for keyboard `showTip`. When a partial tail
   * splits the solid series with a trailing `null`, an invisible full-length
   * anchor sits at index 0 so `showTip` resolves coordinates at the last point.
   */
  const activeSeriesIndex = hasPartialTail ? 0 : hasPrevious ? 1 : 0;

  const describePoint = useCallback(
    (index: number): string => {
      const pt = data[index];
      if (!pt) {
        return '';
      }
      const valueText = Number.isFinite(pt.value) ? formatVal(pt.value) : '—';
      const prevPt = previousData?.[index];
      const baseText =
        prevPt && Number.isFinite(prevPt.value)
          ? tc('charts.a11y.pointWithPrev', {
              label: pt.label,
              value: valueText,
              previous: formatVal(prevPt.value),
            })
          : tc('charts.a11y.pointSummary', {
              label: pt.label,
              value: valueText,
            });

      const parts = [baseText];
      if (pt.partial) {
        parts.push(tc('charts.series.partialPeriod'));
      }
      const secondary = secondaryValues?.[index];
      if (typeof secondary === 'number' && Number.isFinite(secondary)) {
        const labelPrefix = secondaryLabel ? `${secondaryLabel}: ` : '';
        parts.push(`${labelPrefix}${formatNumber(secondary)}`);
      }
      return parts.join(', ');
    },
    [data, previousData, secondaryValues, secondaryLabel, formatVal, formatNumber, tc],
  );

  const chartOption = useMemo<EChartsOption>(() => {
    const t = theme;
    const hue = entityColor;
    const count = data.length;
    const labels = data.map((pt) => pt.label);
    const lastIdx = count - 1;

    const scaleValues: number[] = [];
    for (const pt of data) {
      if (Number.isFinite(pt.value)) {
        scaleValues.push(pt.value);
      }
    }
    if (previousData) {
      for (const pt of previousData) {
        if (Number.isFinite(pt.value)) {
          scaleValues.push(pt.value);
        }
      }
    }

    const yScale = computeNiceScale(scaleValues, {
      min: 0,
      splitNumber: 4,
      minCeiling: yMinCeiling,
    });

    const areaGradient = new echarts.graphic.LinearGradient(0, 0, 0, 1, [
      { offset: 0, color: withAlpha(hue, 0.16) },
      { offset: 1, color: withAlpha(hue, 0) },
    ]);

    const solidData: (number | null)[] = data.map((pt, idx) => {
      if (!Number.isFinite(pt.value)) {
        return null;
      }
      if (hasPartialTail && idx === lastIdx) {
        return null;
      }
      return pt.value;
    });

    const series: NonNullable<EChartsOption['series']> = [];

    if (hasPartialTail) {
      series.push({
        name: '__anchor',
        type: 'line',
        data: data.map((pt) => (Number.isFinite(pt.value) ? pt.value : null)),
        smooth: false,
        showSymbol: false,
        symbol: 'none',
        lineStyle: { opacity: 0, width: 0 },
        itemStyle: { opacity: 0 },
        emphasis: { disabled: true },
        silent: true,
        tooltip: { show: false },
        z: 0,
      });
    }

    if (hasPrevious) {
      const prevColor = withAlpha(t.mutedForeground, 0.65);
      series.push({
        name: resolvedPreviousLabel,
        type: 'line',
        data: data.map((_, idx) => {
          const value = previousData?.[idx]?.value;
          return typeof value === 'number' && Number.isFinite(value) ? value : null;
        }),
        smooth: false,
        showSymbol: false,
        symbol: 'circle',
        symbolSize: 5,
        lineStyle: {
          color: prevColor,
          width: 1.5,
          type: 'dashed',
        },
        itemStyle: {
          color: prevColor,
          borderColor: t.card,
          borderWidth: 1.5,
        },
        z: 1,
      });
    }

    series.push({
      name: resolvedSeriesLabel,
      type: 'line',
      data: solidData,
      smooth: false,
      showSymbol: count === 1,
      symbol: 'circle',
      symbolSize: 6,
      lineStyle: {
        color: hue,
        width: 2,
      },
      itemStyle: {
        color: hue,
        borderColor: t.card,
        borderWidth: 2,
      },
      areaStyle: {
        color: areaGradient,
      },
      z: 2,
    });

    if (hasPartialTail) {
      const tailData: (number | null)[] = data.map((pt, idx) => {
        if (idx === lastIdx - 1 || idx === lastIdx) {
          return Number.isFinite(pt.value) ? pt.value : null;
        }
        return null;
      });
      series.push({
        name: resolvedSeriesLabel,
        type: 'line',
        data: tailData,
        smooth: false,
        showSymbol: false,
        symbol: 'circle',
        symbolSize: 6,
        lineStyle: {
          color: hue,
          width: 2,
          type: 'dashed',
        },
        itemStyle: {
          color: hue,
          borderColor: t.card,
          borderWidth: 2,
        },
        z: 3,
      });
    }

    return {
      backgroundColor: 'transparent',
      grid: {
        top: 12,
        right: 12,
        bottom: 28,
        left: 8,
        outerBoundsMode: 'same',
        outerBoundsContain: 'axisLabel',
      },
      tooltip: {
        ...buildTooltipStyle(t),
        trigger: 'axis',
        axisPointer: {
          type: 'line',
          lineStyle: {
            type: 'dashed',
            width: 1,
            color: withAlpha(hue, 0.55),
          },
        },
        formatter: (params: unknown) => {
          const idx = extractDataIndex(params);
          if (idx === null) {
            return '';
          }
          const pt = data[idx];
          if (!pt) {
            return '';
          }

          const hasCurrentValue = Number.isFinite(pt.value);
          const safeValue = escapeHtml(hasCurrentValue ? formatVal(pt.value) : '—');
          const safeLabel = escapeHtml(pt.label);
          const partialSuffix = pt.partial
            ? ` · ${escapeHtml(tc('charts.series.partialPeriod'))}`
            : '';

          const lines: string[] = [
            `<div style="font-size:15px;font-weight:600;line-height:1.25;font-variant-numeric:tabular-nums;color:${escapeHtml(t.tooltipText)}">${safeValue}</div>`,
            `<div style="margin-top:2px;font-size:11px;color:${escapeHtml(t.tooltipMuted)}">${safeLabel}${partialSuffix}</div>`,
          ];

          const prevPt = previousData?.[idx];
          if (prevPt && Number.isFinite(prevPt.value)) {
            const badge = hasCurrentValue
              ? computeDeltaBadge({
                  current: pt.value,
                  previous: prevPt.value,
                  polarity: pt.partial ? 'neutral' : polarity,
                  minBase: deltaMinBase,
                  formatPrevious: formatVal,
                  wasLabel: (formattedPrev) =>
                    tc('charts.delta.was', { value: formattedPrev }),
                  flatLabel: tc('charts.delta.flat'),
                  over999Label: tc('charts.delta.over999'),
                })
              : null;
            const prevLabelText = escapeHtml(resolvedPreviousLabel);
            const prevValueText = escapeHtml(formatVal(prevPt.value));
            const deltaHtml =
              badge && badge.kind !== 'none' && badge.label
                ? `<span style="margin-left:6px;font-weight:600;color:${escapeHtml(buildDeltaColor(badge.tone, t.tooltipMuted))}">${escapeHtml(badge.label)}</span>`
                : '';
            lines.push(
              `<div style="margin-top:6px;padding-top:6px;border-top:1px solid ${escapeHtml(t.tooltipBorder)};display:flex;align-items:baseline;justify-content:space-between;gap:12px;font-size:11px;font-variant-numeric:tabular-nums">` +
                `<span style="color:${escapeHtml(t.tooltipMuted)}">${prevLabelText}</span>` +
                `<span style="color:${escapeHtml(t.tooltipText)}">${prevValueText}${deltaHtml}</span>` +
                `</div>`,
            );
          }

          const secondary = secondaryValues?.[idx];
          if (typeof secondary === 'number' && Number.isFinite(secondary)) {
            const secLabel = secondaryLabel ? escapeHtml(secondaryLabel) : '';
            const secValue = escapeHtml(formatNumber(secondary));
            const separator =
              prevPt && Number.isFinite(prevPt.value)
                ? 'margin-top:4px;'
                : `margin-top:6px;padding-top:6px;border-top:1px solid ${escapeHtml(t.tooltipBorder)};`;
            lines.push(
              `<div style="${separator}display:flex;align-items:baseline;justify-content:space-between;gap:12px;font-size:11px;font-variant-numeric:tabular-nums">` +
                `<span style="color:${escapeHtml(t.tooltipMuted)}">${secLabel}</span>` +
                `<span style="color:${escapeHtml(t.tooltipText)};font-weight:500">${secValue}</span>` +
                `</div>`,
            );
          }

          return lines.join('');
        },
      },
      xAxis: {
        type: 'category',
        boundaryGap: false,
        data: labels,
        axisLine: {
          show: true,
          lineStyle: {
            color: t.border,
            width: 1,
          },
        },
        axisTick: { show: false },
        axisLabel: {
          hideOverlap: true,
          fontSize: 11,
          color: t.mutedForeground,
          fontFamily: t.fontFamily,
          margin: 10,
          interval: (index: number) => shouldShowXLabel(index, count),
        },
      },
      yAxis: {
        type: 'value',
        min: yScale.min,
        max: yScale.max,
        interval: yScale.interval,
        axisLine: { show: false },
        axisTick: { show: false },
        splitLine: {
          show: true,
          lineStyle: {
            type: 'dashed',
            color: t.gridLine,
            width: 1,
          },
        },
        axisLabel: {
          fontSize: 11,
          color: t.mutedForeground,
          fontFamily: t.fontFamily,
          margin: 10,
          formatter: (value: number) => formatTick(value),
        },
      },
      series,
    };
  }, [
    data,
    previousData,
    hasPrevious,
    hasPartialTail,
    entityColor,
    theme,
    resolvedSeriesLabel,
    resolvedPreviousLabel,
    yMinCeiling,
    polarity,
    deltaMinBase,
    secondaryValues,
    secondaryLabel,
    formatVal,
    formatTick,
    formatNumber,
    tc,
  ]);

  if (data.length === 0) {
    return (
      <div className="flex min-h-48 items-center justify-center rounded-lg border border-dashed border-border px-4 py-10 text-center text-sm text-muted-foreground">
        {emptyLabel ?? tc('charts.empty.noData')}
      </div>
    );
  }

  return (
    <div className="grid min-w-0 gap-2">
      <EChart
        option={chartOption}
        ariaLabel={ariaLabel}
        height={height}
        interactive={true}
        pointCount={data.length}
        describePoint={describePoint}
        seriesIndex={activeSeriesIndex}
      />

      {hasPrevious ? (
        <div className="flex flex-wrap items-center gap-4 px-1 text-xs text-muted-foreground">
          <span className="inline-flex items-center gap-1.5">
            <span
              className="h-0.5 w-3 rounded-full"
              style={{ backgroundColor: entityColor }}
              aria-hidden="true"
            />
            {resolvedSeriesLabel}
          </span>
          <span className="inline-flex items-center gap-1.5">
            <span
              className="h-0 w-3 border-t-[1.5px] border-dashed"
              style={{ borderColor: withAlpha(theme.mutedForeground, 0.65) }}
              aria-hidden="true"
            />
            {resolvedPreviousLabel}
          </span>
        </div>
      ) : null}
    </div>
  );
}

export default TimeSeriesChart;
