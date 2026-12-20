<script setup lang="ts">
import { computed, ref } from 'vue';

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

const activeIndex = ref<number | null>(null);

const maxValue = computed(() => {
  let max = 0;
  for (const item of props.data) {
    if (Number.isFinite(item.value) && item.value > max) {
      max = item.value;
    }
  }
  return max > 0 ? max : 1;
});

function formatVal(value: number): string {
  if (props.formatValue) {
    return props.formatValue(value);
  }
  return new Intl.NumberFormat().format(value);
}

function barWidthPct(value: number): number {
  const safe = Number.isFinite(value) ? Math.max(0, value) : 0;
  return Math.min(100, Math.max(0, (safe / maxValue.value) * 100));
}
</script>

<template>
  <div
    v-if="props.data.length === 0"
    class="flex min-h-48 items-center justify-center rounded-lg border border-dashed border-border px-4 py-10 text-center text-sm text-muted-foreground"
  >
    {{ props.emptyLabel ?? '—' }}
  </div>

  <div v-else role="region" :aria-label="props.ariaLabel" class="grid gap-3">
    <div
      v-for="(item, index) in props.data"
      :key="`${item.label}-${index}`"
      tabindex="0"
      :class="[
        'grid gap-1.5 rounded-lg border border-transparent px-2 py-1.5 transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring',
        activeIndex === index ? 'border-border bg-muted/50' : 'hover:bg-muted/30',
      ]"
      @mouseenter="activeIndex = index"
      @mouseleave="activeIndex = null"
      @focus="activeIndex = index"
      @blur="activeIndex = null"
    >
      <div class="flex flex-wrap items-baseline justify-between gap-2 text-sm">
        <span class="min-w-0 truncate font-medium text-foreground">{{ item.label }}</span>
        <span class="flex shrink-0 items-baseline gap-2 tabular-nums">
          <span class="font-semibold text-foreground">{{ formatVal(item.value) }}</span>
          <span v-if="item.meta" class="text-xs text-muted-foreground">{{ item.meta }}</span>
        </span>
      </div>

      <svg
        viewBox="0 0 100 8"
        preserveAspectRatio="none"
        role="img"
        :aria-label="`${item.label}: ${formatVal(item.value)}${item.meta ? ` (${item.meta})` : ''}`"
        class="h-2.5 w-full overflow-hidden rounded-full"
      >
        <rect x="0" y="0" width="100" height="8" rx="4" fill="var(--muted)" />
        <rect
          x="0"
          y="0"
          :width="barWidthPct(item.value)"
          height="8"
          rx="4"
          fill="var(--primary)"
          class="transition-[width] duration-300 ease-out"
        />
      </svg>
    </div>
  </div>
</template>
