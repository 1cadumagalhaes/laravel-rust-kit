export { default as EChart } from './EChart.vue';
export { default as TimeSeriesChart } from './TimeSeriesChart.vue';
export { default as RankedBarChart } from './RankedBarChart.vue';
export { default as SparklineChart } from './SparklineChart.vue';
export { default as BulletChart } from './BulletChart.vue';
export { default as CohortHeatmapChart } from './CohortHeatmapChart.vue';
export { default as SegmentedShareBar } from './SegmentedShareBar.vue';
export { default as AreaLineChart, type AreaLinePoint } from './AreaLineChart.vue';
export { default as BarBreakdownChart, type BarBreakdownItem } from './BarBreakdownChart.vue';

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
  type EChartsOption,
} from './echarts-setup';
