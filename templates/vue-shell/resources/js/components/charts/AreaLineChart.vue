<script setup lang="ts">
import { computed } from 'vue';
import type { TimeSeriesPoint } from '@/types/charts';
import TimeSeriesChart from './TimeSeriesChart.vue';

export interface AreaLinePoint {
  label: string;
  value: number;
  secondary?: number;
}

const props = withDefaults(
  defineProps<{
    data: AreaLinePoint[];
    ariaLabel: string;
    formatValue?: (value: number) => string;
    emptyLabel?: string;
    valueLabel?: string;
    secondaryLabel?: string;
  }>(),
  {
    formatValue: undefined,
    emptyLabel: undefined,
    valueLabel: undefined,
    secondaryLabel: undefined,
  },
);

const seriesData = computed<TimeSeriesPoint[]>(() =>
  props.data.map((point) => ({
    label: point.label,
    value: point.value,
  })),
);

const secondaryValues = computed<(number | undefined)[] | undefined>(() => {
  const hasAny = props.data.some(
    (point) =>
      typeof point.secondary === 'number' && Number.isFinite(point.secondary),
  );
  if (!hasAny) {
    return undefined;
  }
  return props.data.map((point) => point.secondary);
});
</script>

<template>
  <TimeSeriesChart
    :data="seriesData"
    :ariaLabel="props.ariaLabel"
    :series-label="props.valueLabel"
    :format-value="props.formatValue"
    :empty-label="props.emptyLabel"
    :secondary-values="secondaryValues"
    :secondary-label="props.secondaryLabel"
  />
</template>
