<script setup lang="ts">
import { computed } from 'vue';
import type { RankedBarItem } from '@/types/charts';
import RankedBarChart from './RankedBarChart.vue';

export interface BarBreakdownItem {
  label: string;
  value: number;
  meta?: string;
}

const props = withDefaults(
  defineProps<{
    data: BarBreakdownItem[];
    ariaLabel: string;
    formatValue?: (value: number) => string;
    emptyLabel?: string;
  }>(),
  {
    formatValue: undefined,
    emptyLabel: undefined,
  },
);

const rankedItems = computed<RankedBarItem[]>(() =>
  props.data.map((item, index) => ({
    id: `${item.label}-${index}`,
    label: item.label,
    value: item.value,
    meta: item.meta,
  })),
);
</script>

<template>
  <RankedBarChart
    :items="rankedItems"
    :ariaLabel="props.ariaLabel"
    :format-value="props.formatValue"
    :empty-label="props.emptyLabel"
    :max-rows="Math.max(8, rankedItems.length)"
  />
</template>
