<script setup lang="ts">
import { computed } from 'vue';
import type { ChartEntityTone } from '@/types/charts';
import EChart from './EChart.vue';
import {
  echarts,
  resolveEntityColor,
  useChartTheme,
  withAlpha,
  type EChartsOption,
} from './echarts-setup';

const props = withDefaults(
  defineProps<{
    data: number[];
    ariaLabel: string;
    selected?: boolean;
    tone?: ChartEntityTone;
    height?: string;
  }>(),
  {
    selected: false,
    tone: 'accent',
    height: '32px',
  },
);

const theme = useChartTheme();

const chartOption = computed<EChartsOption>(() => {
  const t = theme.value;
  const baseHue = props.selected
    ? resolveEntityColor(t, props.tone)
    : t.mutedForeground;
  const strokeColor = props.selected ? baseHue : withAlpha(baseHue, 0.65);

  let lastFiniteIdx = -1;
  let minVal = Infinity;
  let maxVal = -Infinity;

  for (let i = 0; i < props.data.length; i += 1) {
    const v = props.data[i];
    if (typeof v === 'number' && Number.isFinite(v)) {
      lastFiniteIdx = i;
      if (v < minVal) {
        minVal = v;
      }
      if (v > maxVal) {
        maxVal = v;
      }
    }
  }

  let yMin = 0;
  let yMax = 1;
  if (lastFiniteIdx >= 0) {
    if (minVal === 0 && maxVal === 0) {
      yMin = 0;
      yMax = 1;
    } else if (minVal === maxVal) {
      if (maxVal > 0) {
        yMin = 0;
        yMax = maxVal * 1.4;
      } else {
        yMin = minVal * 1.4;
        yMax = 0;
      }
    } else {
      const span = maxVal - minVal;
      yMin = minVal >= 0 ? Math.max(0, minVal - span * 0.15) : minVal - span * 0.15;
      yMax = maxVal + span * 0.15;
    }
  }

  const areaGradient = new echarts.graphic.LinearGradient(0, 0, 0, 1, [
    { offset: 0, color: withAlpha(baseHue, props.selected ? 0.14 : 0.06) },
    { offset: 1, color: withAlpha(baseHue, 0) },
  ]);

  const seriesData = props.data.map((value, idx) => ({
    value: Number.isFinite(value) ? value : null,
    symbol: idx === lastFiniteIdx ? 'circle' : 'none',
    symbolSize: 5,
    itemStyle: {
      color: strokeColor,
    },
  }));

  return {
    backgroundColor: 'transparent',
    grid: {
      top: 4,
      right: 6,
      bottom: 4,
      left: 2,
    },
    tooltip: { show: false },
    xAxis: {
      type: 'category',
      show: false,
      boundaryGap: false,
      data: props.data.map((_, idx) => idx),
    },
    yAxis: {
      type: 'value',
      show: false,
      min: yMin,
      max: yMax,
    },
    series: [
      {
        type: 'line',
        data: seriesData,
        smooth: false,
        showSymbol: true,
        silent: true,
        lineStyle: {
          color: strokeColor,
          width: 1.5,
        },
        areaStyle: {
          color: areaGradient,
        },
      },
    ],
  };
});
</script>

<template>
  <div
    v-if="props.data.length === 0"
    class="flex w-full items-center"
    :style="{ height: props.height }"
    role="img"
    :aria-label="props.ariaLabel"
  >
    <div class="h-px w-full bg-border" />
  </div>

  <EChart
    v-else
    :option="chartOption"
    :ariaLabel="props.ariaLabel"
    :height="props.height"
    :interactive="false"
  />
</template>
