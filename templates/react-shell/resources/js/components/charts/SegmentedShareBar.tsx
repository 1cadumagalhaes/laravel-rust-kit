/**
 * Single-strip share bar with a labelled legend and optional clickable
 * segment selection (provider share, traffic mix, and similar breakdowns).
 */
import { useCallback, useMemo } from 'react';
import { useChartI18n } from '@/lib/i18n-charts';
import type { ChartThemeTokens, SegmentedShareItem } from '@/types/charts';
import EChart from './EChart';
import {
  buildTooltipStyle,
  escapeHtml,
  formatSharePct,
  useChartTheme,
  withAlpha,
  type EChartsOption,
} from './echarts-setup';

export interface SegmentedShareBarProps {
  items: SegmentedShareItem[];
  ariaLabel: string;
  formatValue?: (value: number) => string;
  emptyLabel?: string;
  clickable?: boolean;
  selectedId?: string | null;
  onSelect?: (item: SegmentedShareItem) => void;
}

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

function buildCategoryPalette(t: ChartThemeTokens): readonly string[] {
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

function readSeriesIndex(params: unknown): number {
  if (
    params &&
    typeof params === 'object' &&
    'seriesIndex' in params &&
    typeof params.seriesIndex === 'number'
  ) {
    return params.seriesIndex;
  }
  return -1;
}

export function SegmentedShareBar({
  items,
  ariaLabel,
  formatValue,
  emptyLabel,
  clickable = false,
  selectedId = null,
  onSelect,
}: SegmentedShareBarProps) {
  const theme = useChartTheme();
  const { tc, formatNumber } = useChartI18n();

  const positiveSorted = useMemo<SegmentedShareItem[]>(
    () =>
      items
        .filter((item) => Number.isFinite(item.value) && item.value > 0)
        .slice()
        .sort((a, b) => b.value - a.value),
    [items],
  );

  const totalValue = useMemo<number>(
    () => positiveSorted.reduce((acc, item) => acc + item.value, 0),
    [positiveSorted],
  );

  const isEmpty = items.length === 0 || positiveSorted.length === 0 || totalValue <= 0;

  const hasSelection = Boolean(selectedId && selectedId.trim() !== '');

  const segments = useMemo<SegmentModel[]>(() => {
    const t = theme;
    const total = totalValue;
    if (total <= 0) {
      return [];
    }

    const palette = buildCategoryPalette(t);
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
  }, [
    theme,
    totalValue,
    positiveSorted,
    hasSelection,
    selectedId,
    formatValue,
    formatNumber,
    tc,
  ]);

  const fullAriaLabel = useMemo(() => {
    if (segments.length === 0) {
      return ariaLabel;
    }
    const breakdown = segments
      .map((seg) => `${seg.item.label} ${seg.shareLabel}`)
      .join(', ');
    return `${ariaLabel}: ${breakdown}`;
  }, [ariaLabel, segments]);

  const handleChartClick = useCallback(
    (params: unknown): void => {
      if (!clickable) {
        return;
      }
      const segment = segments[readSeriesIndex(params)];
      if (segment) {
        onSelect?.(segment.item);
      }
    },
    [clickable, segments, onSelect],
  );

  const chartOption = useMemo<EChartsOption>(() => {
    const t = theme;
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
          const seg = segments[readSeriesIndex(params)];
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
  }, [segments, theme, tc, clickable]);

  if (isEmpty) {
    return (
      <div className="flex min-h-20 items-center justify-center rounded-lg border border-dashed border-border px-4 py-6 text-center text-sm text-muted-foreground">
        {emptyLabel ?? tc('charts.empty.noData')}
      </div>
    );
  }

  return (
    <div className="grid min-w-0 gap-2">
      <EChart
        option={chartOption}
        ariaLabel={fullAriaLabel}
        height="40px"
        interactive={false}
        clickable={clickable}
        onChartClick={handleChartClick}
      />

      <div className="flex flex-wrap items-center gap-x-4 gap-y-2 text-xs">
        {segments.map((seg) => {
          const swatch = (
            <span
              className="size-2.5 shrink-0 rounded-full"
              style={{ backgroundColor: seg.displayColor }}
              aria-hidden="true"
            />
          );

          if (clickable) {
            const stateClass = seg.isSelected
              ? 'bg-muted/70 text-foreground ring-1 ring-inset ring-border'
              : seg.isDimmed
                ? 'text-muted-foreground opacity-65 hover:bg-muted/40 hover:opacity-100'
                : 'text-foreground hover:bg-muted/50';

            return (
              <button
                key={seg.item.id}
                type="button"
                aria-pressed={seg.isSelected}
                className={`inline-flex min-h-8 items-center gap-1.5 rounded-md px-2 py-1 text-left transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring ${stateClass}`}
                onClick={() => onSelect?.(seg.item)}
              >
                {swatch}
                <span className="font-medium">{seg.item.label}</span>
                {seg.showValueInLegend ? (
                  <span className="tabular-nums text-foreground">{seg.valueLabel}</span>
                ) : null}
                <span className="tabular-nums text-muted-foreground">
                  {seg.shareLabel}
                </span>
              </button>
            );
          }

          return (
            <span
              key={seg.item.id}
              className={
                seg.isDimmed
                  ? 'inline-flex min-h-6 items-center gap-1.5 text-muted-foreground opacity-65'
                  : 'inline-flex min-h-6 items-center gap-1.5 text-foreground'
              }
            >
              {swatch}
              <span className="font-medium">{seg.item.label}</span>
              {seg.showValueInLegend ? (
                <span className="tabular-nums text-foreground">{seg.valueLabel}</span>
              ) : null}
              <span className="tabular-nums text-muted-foreground">{seg.shareLabel}</span>
            </span>
          );
        })}
      </div>
    </div>
  );
}

export default SegmentedShareBar;
