<script setup lang="ts">
import { computed } from 'vue';
import EChart from './EChart.vue';
import {
  buildTooltipStyle,
  escapeHtml,
  formatSharePct,
  useChartTheme,
  withAlpha,
  type EChartsOption,
} from './echarts-setup';
import { useChartI18n } from '@/lib/i18n-charts';
import type { SegmentedShareItem } from '@/types/charts';

const props = withDefaults(
  defineProps<{
    items: SegmentedShareItem[];
    ariaLabel: string;
    formatValue?: (value: number) => string;
    emptyLabel?: string;
    clickable?: boolean;
    selectedId?: string | null;
  }>(),
  {
    formatValue: undefined,
    emptyLabel: undefined,
    clickable: false,
    selectedId: null,
  },
);

const emit = defineEmits<{
  select: [item: SegmentedShareItem];
}>();

const theme = useChartTheme();
const { tc, formatNumber } = useChartI18n();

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

const positiveSorted = computed<SegmentedShareItem[]>(() =>
  props.items
    .filter((item) => Number.isFinite(item.value) && item.value > 0)
    .slice()
    .sort((a, b) => b.value - a.value),
);

const totalValue = computed<number>(() =>
  positiveSorted.value.reduce((acc, item) => acc + item.value, 0),
);

const isEmpty = computed<boolean>(
  () => props.items.length === 0 || positiveSorted.value.length === 0 || totalValue.value <= 0,
);

function buildCategoryPalette(): readonly string[] {
  const t = theme.value;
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

const hasSelection = computed(() => Boolean(props.selectedId && props.selectedId.trim() !== ''));

const segments = computed<SegmentModel[]>(() => {
  const t = theme.value;
  const total = totalValue.value;
  if (total <= 0) {
    return [];
  }

  const palette = buildCategoryPalette();
  const selectionActive = hasSelection.value;
  const belowThreshold = tc('charts.share.belowThreshold');

  return positiveSorted.value.map((item, index) => {
    const sharePct =
      item.sharePct !== undefined && Number.isFinite(item.sharePct)
        ? Math.max(0, item.sharePct)
        : (item.value / total) * 100;
    const color = palette[index % palette.length] ?? t.primary;
    const isSelected = selectionActive && props.selectedId === item.id;
    const isDimmed = selectionActive && !isSelected;
    const displayColor = isDimmed ? withAlpha(color, 0.35) : color;
    const showValueInLegend =
      Boolean(props.formatValue) || item.formattedValue !== undefined;
    const valueLabel =
      item.formattedValue ??
      (props.formatValue ? props.formatValue(item.value) : formatNumber(item.value));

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
});

const fullAriaLabel = computed(() => {
  if (segments.value.length === 0) {
    return props.ariaLabel;
  }
  const breakdown = segments.value
    .map((seg) => `${seg.item.label} ${seg.shareLabel}`)
    .join(', ');
  return `${props.ariaLabel}: ${breakdown}`;
});

const chartOption = computed<EChartsOption>(() => {
  const t = theme.value;
  const shareSum = segments.value.reduce((acc, seg) => acc + seg.sharePct, 0);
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
        const seriesIndex =
          params &&
          typeof params === 'object' &&
          'seriesIndex' in params &&
          typeof params.seriesIndex === 'number'
            ? params.seriesIndex
            : -1;
        const seg = segments.value[seriesIndex];
        if (!seg) {
          return '';
        }
        return [
          `<div style="display:flex;align-items:center;gap:6px;font-weight:600;color:${t.tooltipText};">`,
          `<span style="display:inline-block;width:8px;height:8px;border-radius:9999px;background:${seg.color};flex-shrink:0;"></span>`,
          `<span>${escapeHtml(seg.item.label)}</span>`,
          `</div>`,
          `<div style="margin-top:4px;display:flex;align-items:baseline;justify-content:space-between;gap:16px;font-variant-numeric:tabular-nums;">`,
          `<span style="font-weight:600;color:${t.tooltipText};">${escapeHtml(seg.valueLabel)}</span>`,
          `<span style="color:${t.tooltipMuted};">${escapeHtml(tc('charts.share.ofTotal', { share: seg.shareLabel }))}</span>`,
          `</div>`,
        ].join('');
      },
    },
    series: segments.value.map((seg) => ({
      name: seg.item.label,
      type: 'bar' as const,
      stack: 'share',
      barWidth: 12,
      cursor: props.clickable ? 'pointer' : 'default',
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
});

function handleChartClick(params: unknown): void {
  if (!props.clickable) {
    return;
  }
  const seriesIndex =
    params &&
    typeof params === 'object' &&
    'seriesIndex' in params &&
    typeof params.seriesIndex === 'number'
      ? params.seriesIndex
      : -1;
  const seg = segments.value[seriesIndex];
  if (seg) {
    emit('select', seg.item);
  }
}
</script>

<template>
  <div
    v-if="isEmpty"
    class="flex min-h-20 items-center justify-center rounded-lg border border-dashed border-border px-4 py-6 text-center text-sm text-muted-foreground"
  >
    {{ props.emptyLabel ?? tc('charts.empty.noData') }}
  </div>

  <div v-else class="grid min-w-0 gap-2">
    <EChart
      :option="chartOption"
      :ariaLabel="fullAriaLabel"
      height="40px"
      :interactive="false"
      :clickable="props.clickable"
      @chart-click="handleChartClick"
    />

    <div class="flex flex-wrap items-center gap-x-4 gap-y-2 text-xs">
      <template v-for="seg in segments" :key="seg.item.id">
        <button
          v-if="props.clickable"
          type="button"
          :aria-pressed="seg.isSelected"
          :class="[
            'inline-flex min-h-8 items-center gap-1.5 rounded-md px-2 py-1 text-left transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring',
            seg.isSelected
              ? 'bg-muted/70 text-foreground ring-1 ring-inset ring-border'
              : seg.isDimmed
                ? 'text-muted-foreground opacity-65 hover:bg-muted/40 hover:opacity-100'
                : 'text-foreground hover:bg-muted/50',
          ]"
          @click="emit('select', seg.item)"
        >
          <span
            class="size-2.5 shrink-0 rounded-full"
            :style="{ backgroundColor: seg.displayColor }"
            aria-hidden="true"
          />
          <span class="font-medium">{{ seg.item.label }}</span>
          <span v-if="seg.showValueInLegend" class="tabular-nums text-foreground">
            {{ seg.valueLabel }}
          </span>
          <span class="tabular-nums text-muted-foreground">{{ seg.shareLabel }}</span>
        </button>

        <span
          v-else
          :class="[
            'inline-flex min-h-6 items-center gap-1.5',
            seg.isDimmed ? 'text-muted-foreground opacity-65' : 'text-foreground',
          ]"
        >
          <span
            class="size-2.5 shrink-0 rounded-full"
            :style="{ backgroundColor: seg.displayColor }"
            aria-hidden="true"
          />
          <span class="font-medium">{{ seg.item.label }}</span>
          <span v-if="seg.showValueInLegend" class="tabular-nums text-foreground">
            {{ seg.valueLabel }}
          </span>
          <span class="tabular-nums text-muted-foreground">{{ seg.shareLabel }}</span>
        </span>
      </template>
    </div>
  </div>
</template>
