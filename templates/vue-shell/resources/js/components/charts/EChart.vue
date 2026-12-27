<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, shallowRef, watch } from 'vue';
import {
  echarts,
  prefersReducedMotion,
  type EChartsOption,
} from './echarts-setup';

const props = withDefaults(
  defineProps<{
    option: EChartsOption;
    ariaLabel: string;
    height?: string;
    interactive?: boolean;
    pointCount?: number;
    describePoint?: (index: number) => string;
    seriesIndex?: number;
    clickable?: boolean;
    observeTheme?: boolean;
  }>(),
  {
    height: '260px',
    interactive: true,
    pointCount: 0,
    describePoint: undefined,
    seriesIndex: 0,
    clickable: false,
    observeTheme: false,
  },
);

const emit = defineEmits<{
  chartClick: [params: unknown];
  activeIndexChange: [index: number | null];
}>();

const containerEl = ref<HTMLDivElement | null>(null);
const chartInstance = shallowRef<echarts.ECharts | null>(null);
const activeIndex = ref<number | null>(null);
const liveAnnouncement = ref('');

let resizeObserver: ResizeObserver | null = null;
let themeObserver: MutationObserver | null = null;
let reducedMotionQuery: MediaQueryList | null = null;
let resizeRafId: number | null = null;

const isKeyboardNavigable = computed(
  () => props.interactive && props.pointCount > 0,
);

function cancelResizeRaf(): void {
  if (resizeRafId !== null && typeof window !== 'undefined') {
    window.cancelAnimationFrame(resizeRafId);
    resizeRafId = null;
  }
}

function applyOption(): void {
  const instance = chartInstance.value;
  if (!instance || instance.isDisposed()) {
    return;
  }
  instance.setOption(
    {
      ...props.option,
      animation: !prefersReducedMotion(),
    },
    { notMerge: true, lazyUpdate: false },
  );
}

function ensureChartInitialized(): boolean {
  if (chartInstance.value && !chartInstance.value.isDisposed()) {
    return true;
  }
  const el = containerEl.value;
  if (!el) {
    return false;
  }
  const rect = el.getBoundingClientRect();
  if (rect.width <= 0 || rect.height <= 0) {
    return false;
  }
  const instance = echarts.init(el, undefined, { renderer: 'canvas' });
  instance.on('click', (params: unknown) => {
    emit('chartClick', params);
  });
  chartInstance.value = instance;
  applyOption();
  return true;
}

function scheduleResize(): void {
  cancelResizeRaf();
  if (typeof window === 'undefined') {
    return;
  }
  resizeRafId = window.requestAnimationFrame(() => {
    resizeRafId = null;
    const el = containerEl.value;
    if (!el) {
      return;
    }
    const rect = el.getBoundingClientRect();
    if (rect.width <= 0 || rect.height <= 0) {
      return;
    }
    if (!chartInstance.value || chartInstance.value.isDisposed()) {
      ensureChartInitialized();
      return;
    }
    chartInstance.value.resize();
  });
}

function setActiveIndex(next: number | null): void {
  const instance = chartInstance.value;
  if (next === null) {
    if (activeIndex.value !== null) {
      activeIndex.value = null;
      liveAnnouncement.value = '';
      if (instance && !instance.isDisposed()) {
        instance.dispatchAction({ type: 'hideTip' });
      }
      emit('activeIndexChange', null);
    }
    return;
  }

  const maxIndex = props.pointCount - 1;
  if (maxIndex < 0) {
    return;
  }
  const clamped = Math.max(0, Math.min(maxIndex, next));
  activeIndex.value = clamped;
  if (instance && !instance.isDisposed()) {
    instance.dispatchAction({
      type: 'showTip',
      seriesIndex: props.seriesIndex,
      dataIndex: clamped,
    });
  }
  liveAnnouncement.value = props.describePoint ? props.describePoint(clamped) : '';
  emit('activeIndexChange', clamped);
}

function handleKeydown(event: KeyboardEvent): void {
  if (!isKeyboardNavigable.value) {
    return;
  }
  const count = props.pointCount;
  switch (event.key) {
    case 'ArrowRight': {
      event.preventDefault();
      const next =
        activeIndex.value === null ? 0 : Math.min(count - 1, activeIndex.value + 1);
      setActiveIndex(next);
      break;
    }
    case 'ArrowLeft': {
      event.preventDefault();
      const next =
        activeIndex.value === null
          ? count - 1
          : Math.max(0, activeIndex.value - 1);
      setActiveIndex(next);
      break;
    }
    case 'Home': {
      event.preventDefault();
      setActiveIndex(0);
      break;
    }
    case 'End': {
      event.preventDefault();
      setActiveIndex(count - 1);
      break;
    }
    case 'Escape': {
      if (activeIndex.value !== null) {
        event.preventDefault();
        setActiveIndex(null);
      }
      break;
    }
    case 'Enter':
    case ' ': {
      if (props.clickable && activeIndex.value !== null) {
        event.preventDefault();
        emit('chartClick', {
          dataIndex: activeIndex.value,
          seriesIndex: props.seriesIndex,
        });
      }
      break;
    }
    default:
      break;
  }
}

function handleBlur(): void {
  setActiveIndex(null);
}

watch(
  () => props.option,
  () => {
    if (chartInstance.value && !chartInstance.value.isDisposed()) {
      applyOption();
    } else {
      ensureChartInitialized();
    }
  },
);

watch(
  () => props.pointCount,
  (count) => {
    if (activeIndex.value !== null && activeIndex.value >= count) {
      setActiveIndex(null);
    }
  },
);

onMounted(() => {
  const el = containerEl.value;
  if (!el || typeof window === 'undefined') {
    return;
  }

  ensureChartInitialized();

  if (typeof ResizeObserver !== 'undefined') {
    resizeObserver = new ResizeObserver((entries) => {
      const entry = entries[0];
      if (!entry) {
        return;
      }
      const { width, height } = entry.contentRect;
      if (width <= 0 || height <= 0) {
        return;
      }
      scheduleResize();
    });
    resizeObserver.observe(el);
  }

  if (props.observeTheme && typeof MutationObserver !== 'undefined') {
    themeObserver = new MutationObserver(() => {
      applyOption();
    });
    themeObserver.observe(document.documentElement, {
      attributes: true,
      attributeFilter: [
        'class',
        'data-theme',
        'data-font',
        'data-radius',
        'data-border',
        'data-shadow',
        'data-sidebar',
      ],
    });
  }

  if (typeof window.matchMedia === 'function') {
    reducedMotionQuery = window.matchMedia('(prefers-reduced-motion: reduce)');
    reducedMotionQuery.addEventListener('change', applyOption);
  }
});

onBeforeUnmount(() => {
  cancelResizeRaf();
  if (resizeObserver) {
    resizeObserver.disconnect();
    resizeObserver = null;
  }
  if (themeObserver) {
    themeObserver.disconnect();
    themeObserver = null;
  }
  if (reducedMotionQuery) {
    reducedMotionQuery.removeEventListener('change', applyOption);
    reducedMotionQuery = null;
  }
  const instance = chartInstance.value;
  if (instance && !instance.isDisposed()) {
    instance.dispose();
  }
  chartInstance.value = null;
});
</script>

<template>
  <div
    class="relative w-full min-w-0 touch-pan-y"
    :style="{ height: props.height }"
  >
    <div
      ref="containerEl"
      class="h-full w-full rounded-lg outline-none focus-visible:ring-2 focus-visible:ring-ring"
      role="img"
      :aria-label="props.ariaLabel"
      :tabindex="isKeyboardNavigable ? 0 : undefined"
      @keydown="handleKeydown"
      @blur="handleBlur"
    />
    <span class="sr-only" aria-live="polite">{{ liveAnnouncement }}</span>
  </div>
</template>
