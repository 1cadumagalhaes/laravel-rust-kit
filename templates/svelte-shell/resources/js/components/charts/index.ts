export { default as EChart } from './EChart.svelte';
export { default as TimeSeriesChart } from './TimeSeriesChart.svelte';
export { default as RankedBarChart } from './RankedBarChart.svelte';
export { default as SparklineChart } from './SparklineChart.svelte';
export { default as BulletChart } from './BulletChart.svelte';
export { default as CohortHeatmapChart } from './CohortHeatmapChart.svelte';
export { default as SegmentedShareBar } from './SegmentedShareBar.svelte';
export { default as AreaLineChart } from './AreaLineChart.svelte';
export { default as BarBreakdownChart } from './BarBreakdownChart.svelte';

export type { AreaLinePoint } from './AreaLineChart.svelte';
export type { BarBreakdownItem } from './BarBreakdownChart.svelte';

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
  useChartTheme,
  withAlpha,
} from './echarts-setup';
export type { EChartsOption } from './echarts-setup';
