<script setup lang="ts">
import { computed, ref, type CSSProperties } from 'vue';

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

const SVG_WIDTH = 640;
const SVG_HEIGHT = 240;
const PAD_LEFT = 64;
const PAD_RIGHT = 18;
const PAD_TOP = 20;
const PAD_BOTTOM = 36;
const PLOT_WIDTH = SVG_WIDTH - PAD_LEFT - PAD_RIGHT;
const PLOT_HEIGHT = SVG_HEIGHT - PAD_TOP - PAD_BOTTOM;

const svgEl = ref<SVGSVGElement | null>(null);
const activeIndex = ref<number | null>(null);

const hasSecondary = computed(
  () => props.data.some((point) => typeof point.secondary === 'number' && Number.isFinite(point.secondary)),
);

const maxPrimary = computed(() => {
  let max = 0;
  for (const point of props.data) {
    if (Number.isFinite(point.value) && point.value > max) {
      max = point.value;
    }
  }
  return max > 0 ? max * 1.12 : 1;
});

const maxSecondary = computed(() => {
  let max = 0;
  for (const point of props.data) {
    if (typeof point.secondary === 'number' && Number.isFinite(point.secondary) && point.secondary > max) {
      max = point.secondary;
    }
  }
  return max > 0 ? max * 1.15 : 1;
});

function formatVal(value: number): string {
  if (props.formatValue) {
    return props.formatValue(value);
  }
  return new Intl.NumberFormat().format(value);
}

function formatAxisTick(value: number): string {
  if (props.formatValue) {
    const formatted = props.formatValue(Math.round(value));
    if (formatted.length <= 12) {
      return formatted;
    }
  }
  const abs = Math.abs(value);
  if (abs >= 1_000_000) {
    return `${(value / 1_000_000).toFixed(1)}M`;
  }
  if (abs >= 1_000) {
    return `${(value / 1_000).toFixed(1)}k`;
  }
  return String(Math.round(value));
}

function xFor(index: number): number {
  const count = props.data.length;
  if (count <= 1) {
    return PAD_LEFT + PLOT_WIDTH / 2;
  }
  return PAD_LEFT + (index / (count - 1)) * PLOT_WIDTH;
}

function yPrimaryFor(value: number): number {
  const safe = Number.isFinite(value) ? Math.max(0, value) : 0;
  const ratio = safe / maxPrimary.value;
  return PAD_TOP + PLOT_HEIGHT - ratio * PLOT_HEIGHT;
}

function ySecondaryFor(value: number): number {
  const safe = Number.isFinite(value) ? Math.max(0, value) : 0;
  const ratio = safe / maxSecondary.value;
  return PAD_TOP + PLOT_HEIGHT - ratio * PLOT_HEIGHT;
}

const plottedPoints = computed(() =>
  props.data.map((point, index) => ({
    ...point,
    index,
    x: xFor(index),
    y: yPrimaryFor(point.value),
    ySecondary:
      typeof point.secondary === 'number' && Number.isFinite(point.secondary)
        ? ySecondaryFor(point.secondary)
        : null,
  })),
);

const linePath = computed(() => {
  if (plottedPoints.value.length === 0) {
    return '';
  }
  return plottedPoints.value
    .map((pt, idx) => `${idx === 0 ? 'M' : 'L'} ${pt.x.toFixed(2)} ${pt.y.toFixed(2)}`)
    .join(' ');
});

const areaPath = computed(() => {
  const pts = plottedPoints.value;
  if (pts.length === 0) {
    return '';
  }
  const baseY = (PAD_TOP + PLOT_HEIGHT).toFixed(2);
  if (pts.length === 1) {
    const only = pts[0]!;
    return `M ${(only.x - 16).toFixed(2)} ${baseY} L ${(only.x - 16).toFixed(2)} ${only.y.toFixed(2)} L ${(only.x + 16).toFixed(2)} ${only.y.toFixed(2)} L ${(only.x + 16).toFixed(2)} ${baseY} Z`;
  }
  const first = pts[0]!;
  const last = pts[pts.length - 1]!;
  return `${linePath.value} L ${last.x.toFixed(2)} ${baseY} L ${first.x.toFixed(2)} ${baseY} Z`;
});

const secondaryPath = computed(() => {
  const pts = plottedPoints.value.filter((pt) => pt.ySecondary !== null);
  if (pts.length < 2) {
    return '';
  }
  return pts
    .map((pt, idx) => `${idx === 0 ? 'M' : 'L'} ${pt.x.toFixed(2)} ${(pt.ySecondary as number).toFixed(2)}`)
    .join(' ');
});

const yTicks = computed(() => {
  const steps = 3;
  return Array.from({ length: steps + 1 }, (_, step) => {
    const ratio = step / steps;
    const value = maxPrimary.value * (1 - ratio);
    const y = PAD_TOP + ratio * PLOT_HEIGHT;
    return { value, y, label: formatAxisTick(value) };
  });
});

const xTickIndices = computed<number[]>(() => {
  const count = props.data.length;
  if (count === 0) {
    return [];
  }
  if (count <= 6) {
    return props.data.map((_, i) => i);
  }
  const maxTicks = 5;
  const indices = new Set<number>([0, count - 1]);
  for (let i = 1; i < maxTicks; i += 1) {
    indices.add(Math.round((i / maxTicks) * (count - 1)));
  }
  return [...indices].sort((a, b) => a - b);
});

const activePoint = computed(() => {
  if (activeIndex.value === null) {
    return null;
  }
  return plottedPoints.value[activeIndex.value] ?? null;
});

/** Text announced by the polite live region during keyboard navigation. */
const activeAnnouncement = computed(() => {
  const pt = activePoint.value;
  if (!pt) {
    return '';
  }
  const parts = [`${pt.label}: ${formatVal(pt.value)}`];
  if (typeof pt.secondary === 'number' && Number.isFinite(pt.secondary)) {
    const formatted = new Intl.NumberFormat().format(pt.secondary);
    parts.push(`${props.secondaryLabel ?? ''} ${formatted}`.trim());
  }
  return parts.join(', ');
});

const tooltipStyle = computed<CSSProperties>(() => {
  const pt = activePoint.value;
  if (!pt) {
    return {};
  }
  const leftPct = (pt.x / SVG_WIDTH) * 100;
  const topPct = (pt.y / SVG_HEIGHT) * 100;
  const clampedLeft = Math.min(82, Math.max(18, leftPct));
  return {
    left: `${clampedLeft.toFixed(2)}%`,
    top: `${Math.max(6, topPct - 8).toFixed(2)}%`,
    transform: 'translate(-50%, -100%)',
  };
});

function updateIndexFromClientX(clientX: number): void {
  if (!svgEl.value || plottedPoints.value.length === 0) {
    return;
  }
  const rect = svgEl.value.getBoundingClientRect();
  if (rect.width <= 0) {
    return;
  }
  const svgX = ((clientX - rect.left) / rect.width) * SVG_WIDTH;
  let nearest = 0;
  let bestDist = Infinity;
  for (const pt of plottedPoints.value) {
    const dist = Math.abs(pt.x - svgX);
    if (dist < bestDist) {
      bestDist = dist;
      nearest = pt.index;
    }
  }
  activeIndex.value = nearest;
}

function onPointerMove(event: PointerEvent): void {
  updateIndexFromClientX(event.clientX);
}

function onPointerLeave(): void {
  activeIndex.value = null;
}

function onFocus(): void {
  if (props.data.length > 0 && activeIndex.value === null) {
    activeIndex.value = props.data.length - 1;
  }
}

function onBlur(): void {
  activeIndex.value = null;
}

function onKeydown(event: KeyboardEvent): void {
  const count = props.data.length;
  if (count === 0) {
    return;
  }
  if (event.key === 'ArrowRight') {
    event.preventDefault();
    activeIndex.value = activeIndex.value === null ? 0 : Math.min(count - 1, activeIndex.value + 1);
  } else if (event.key === 'ArrowLeft') {
    event.preventDefault();
    activeIndex.value =
      activeIndex.value === null ? count - 1 : Math.max(0, activeIndex.value - 1);
  } else if (event.key === 'Home') {
    event.preventDefault();
    activeIndex.value = 0;
  } else if (event.key === 'End') {
    event.preventDefault();
    activeIndex.value = count - 1;
  } else if (event.key === 'Escape') {
    activeIndex.value = null;
  }
}
</script>

<template>
  <div v-if="props.data.length === 0" class="flex min-h-48 items-center justify-center rounded-lg border border-dashed border-border px-4 py-10 text-center text-sm text-muted-foreground">
    {{ props.emptyLabel ?? '—' }}
  </div>

  <div v-else class="grid gap-3">
    <div
      class="relative rounded-lg focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
      tabindex="0"
      role="group"
      @focus="onFocus"
      @blur="onBlur"
      @keydown="onKeydown"
    >
      <svg
        ref="svgEl"
        :viewBox="`0 0 ${SVG_WIDTH} ${SVG_HEIGHT}`"
        role="img"
        :aria-label="props.ariaLabel"
        class="h-auto w-full touch-pan-y select-none overflow-visible"
        @pointermove="onPointerMove"
        @pointerleave="onPointerLeave"
      >
        <g aria-hidden="true">
          <template v-for="tick in yTicks" :key="tick.y">
            <line
              :x1="PAD_LEFT"
              :y1="tick.y"
              :x2="SVG_WIDTH - PAD_RIGHT"
              :y2="tick.y"
              stroke="var(--border)"
              stroke-width="1"
              stroke-dasharray="4 4"
            />
            <text
              :x="PAD_LEFT - 10"
              :y="tick.y + 4"
              text-anchor="end"
              fill="var(--muted-foreground)"
              font-size="11"
              style="font-variant-numeric: tabular-nums"
            >
              {{ tick.label }}
            </text>
          </template>

          <line
            :x1="PAD_LEFT"
            :y1="PAD_TOP + PLOT_HEIGHT"
            :x2="SVG_WIDTH - PAD_RIGHT"
            :y2="PAD_TOP + PLOT_HEIGHT"
            stroke="var(--border)"
            stroke-width="1"
          />

          <path
            :d="areaPath"
            :style="{ fill: 'color-mix(in srgb, var(--primary) 18%, transparent)' }"
          />

          <path
            v-if="secondaryPath"
            :d="secondaryPath"
            fill="none"
            stroke="var(--muted-foreground)"
            stroke-width="1.5"
            stroke-dasharray="4 4"
            stroke-opacity="0.7"
            stroke-linejoin="round"
            stroke-linecap="round"
          />

          <path
            :d="linePath"
            fill="none"
            stroke="var(--primary)"
            stroke-width="2.25"
            stroke-linejoin="round"
            stroke-linecap="round"
          />

          <circle
            v-for="pt in plottedPoints"
            :key="`dot-${pt.index}`"
            :cx="pt.x"
            :cy="pt.y"
            :r="activeIndex === pt.index ? 5 : plottedPoints.length <= 16 ? 2.75 : 0"
            fill="var(--primary)"
            stroke="var(--card)"
            :stroke-width="activeIndex === pt.index ? 2 : 1.5"
          />

          <line
            v-if="activePoint"
            :x1="activePoint.x"
            :y1="PAD_TOP"
            :x2="activePoint.x"
            :y2="PAD_TOP + PLOT_HEIGHT"
            stroke="var(--primary)"
            stroke-width="1"
            stroke-dasharray="3 3"
            stroke-opacity="0.6"
          />

          <circle
            v-if="activePoint && activePoint.ySecondary !== null"
            :cx="activePoint.x"
            :cy="activePoint.ySecondary"
            r="3.5"
            fill="var(--muted-foreground)"
            stroke="var(--card)"
            stroke-width="1.5"
          />

          <text
            v-for="idx in xTickIndices"
            :key="`xlabel-${idx}`"
            :x="xFor(idx)"
            :y="SVG_HEIGHT - 12"
            :text-anchor="idx === 0 ? 'start' : idx === props.data.length - 1 ? 'end' : 'middle'"
            fill="var(--muted-foreground)"
            font-size="11"
            style="font-variant-numeric: tabular-nums"
          >
            {{ props.data[idx]?.label }}
          </text>
        </g>
      </svg>

      <div
        v-if="activePoint"
        class="pointer-events-none absolute z-10 min-w-32 rounded-lg border border-border bg-popover px-3 py-2 text-xs text-popover-foreground shadow-md"
        :style="tooltipStyle"
      >
        <p class="font-semibold text-foreground">{{ activePoint.label }}</p>
        <p class="mt-1 flex items-center justify-between gap-3">
          <span class="flex items-center gap-1.5 text-muted-foreground">
            <span class="size-2 shrink-0 rounded-full bg-primary" aria-hidden="true" />
            {{ props.valueLabel ?? '' }}
          </span>
          <span class="font-semibold text-foreground tabular-nums">
            {{ formatVal(activePoint.value) }}
          </span>
        </p>
        <p
          v-if="typeof activePoint.secondary === 'number' && props.secondaryLabel"
          class="mt-0.5 flex items-center justify-between gap-3"
        >
          <span class="flex items-center gap-1.5 text-muted-foreground">
            <span class="size-2 shrink-0 rounded-full bg-muted-foreground/70" aria-hidden="true" />
            {{ props.secondaryLabel }}
          </span>
          <span class="font-medium text-foreground tabular-nums">
            {{ new Intl.NumberFormat().format(activePoint.secondary) }}
          </span>
        </p>
      </div>

      <p class="sr-only" aria-live="polite">{{ activeAnnouncement }}</p>
    </div>

    <div
      v-if="props.valueLabel || (hasSecondary && props.secondaryLabel)"
      class="flex flex-wrap items-center gap-4 text-xs text-muted-foreground"
    >
      <span v-if="props.valueLabel" class="inline-flex items-center gap-1.5">
        <span class="h-0.5 w-3 rounded-full bg-primary" aria-hidden="true" />
        {{ props.valueLabel }}
      </span>
      <span v-if="hasSecondary && props.secondaryLabel" class="inline-flex items-center gap-1.5">
        <span class="h-0 w-3 border-t-2 border-dashed border-muted-foreground/70" aria-hidden="true" />
        {{ props.secondaryLabel }}
      </span>
    </div>
  </div>
</template>
