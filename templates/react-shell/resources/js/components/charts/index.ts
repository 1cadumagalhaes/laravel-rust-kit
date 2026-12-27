export { EChart } from './EChart';
export type { EChartProps } from './EChart';

export { TimeSeriesChart } from './TimeSeriesChart';
export type { TimeSeriesChartProps } from './TimeSeriesChart';

export { RankedBarChart } from './RankedBarChart';
export type { RankedBarChartProps } from './RankedBarChart';

export { SparklineChart } from './SparklineChart';
export type { SparklineChartProps } from './SparklineChart';

export { BulletChart } from './BulletChart';
export type { BulletChartProps } from './BulletChart';

export { CohortHeatmapChart } from './CohortHeatmapChart';
export type { CohortHeatmapChartProps } from './CohortHeatmapChart';

export { SegmentedShareBar } from './SegmentedShareBar';
export type { SegmentedShareBarProps } from './SegmentedShareBar';

export { AreaLineChart } from './AreaLineChart';
export type { AreaLineChartProps, AreaLinePoint } from './AreaLineChart';

export { BarBreakdownChart } from './BarBreakdownChart';
export type { BarBreakdownChartProps, BarBreakdownItem } from './BarBreakdownChart';

export {
  buildTooltipStyle,
  computeDeltaBadge,
  computeNiceScale,
  echarts,
  escapeHtml,
  formatCompactCount,
  formatCompactMoney,
  formatSharePct,
  prefersReducedMotion,
  resolveChartTheme,
  resolveEntityColor,
  tokensEqual,
  useChartTheme,
  withAlpha,
  type EChartsOption,
} from './echarts-setup';

export type {
  BulletItem,
  ChartEntityTone,
  ChartThemeTokens,
  CohortRowDatum,
  DeltaBadgeModel,
  DeltaDirection,
  RankedBarItem,
  SegmentedShareItem,
  TimeSeriesPoint,
} from '@/types/charts';
