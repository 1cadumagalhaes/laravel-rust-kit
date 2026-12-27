<script lang="ts">
  import { untrack } from 'svelte';
  import type { ECharts } from 'echarts/core';
  import {
    echarts,
    prefersReducedMotion,
    type EChartsOption,
  } from './echarts-setup';

  interface Props {
    option: EChartsOption;
    ariaLabel: string;
    height?: string;
    interactive?: boolean;
    pointCount?: number;
    describePoint?: (index: number) => string;
    seriesIndex?: number;
    clickable?: boolean;
    observeTheme?: boolean;
    onChartClick?: (params: unknown) => void;
    onActiveIndexChange?: (index: number | null) => void;
  }

  let {
    option,
    ariaLabel,
    height = '260px',
    interactive = true,
    pointCount = 0,
    describePoint = undefined,
    seriesIndex = 0,
    clickable = false,
    observeTheme = false,
    onChartClick = undefined,
    onActiveIndexChange = undefined,
  }: Props = $props();

  /** Attributes a Theme Studio change can toggle on `<html>`. */
  const THEME_ATTRIBUTES = [
    'class',
    'data-theme',
    'data-font',
    'data-radius',
    'data-border',
    'data-shadow',
    'data-sidebar',
  ];

  let containerEl: HTMLDivElement | null = $state(null);
  let activeIndex: number | null = $state(null);
  let liveAnnouncement: string = $state('');

  /** ECharts owns its own render loop; keep it out of the reactive graph. */
  let chartInstance: ECharts | null = null;
  let resizeObserver: ResizeObserver | null = null;
  let reducedMotionQuery: MediaQueryList | null = null;
  let resizeRafId: number | null = null;

  const isKeyboardNavigable = $derived(interactive && pointCount > 0);

  function cancelResizeRaf(): void {
    if (resizeRafId !== null && typeof window !== 'undefined') {
      window.cancelAnimationFrame(resizeRafId);
      resizeRafId = null;
    }
  }

  function applyOption(): void {
    const instance = chartInstance;
    if (!instance || instance.isDisposed()) {
      return;
    }
    instance.setOption(
      {
        ...option,
        animation: !prefersReducedMotion(),
      },
      { notMerge: true, lazyUpdate: false },
    );
  }

  function ensureChartInitialized(): boolean {
    if (chartInstance && !chartInstance.isDisposed()) {
      return true;
    }
    const el = containerEl;
    if (!el) {
      return false;
    }
    const rect = el.getBoundingClientRect();
    if (rect.width <= 0 || rect.height <= 0) {
      return false;
    }
    const instance = echarts.init(el, undefined, { renderer: 'canvas' });
    instance.on('click', (params: unknown) => {
      onChartClick?.(params);
    });
    chartInstance = instance;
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
      const el = containerEl;
      if (!el) {
        return;
      }
      const rect = el.getBoundingClientRect();
      if (rect.width <= 0 || rect.height <= 0) {
        return;
      }
      if (!chartInstance || chartInstance.isDisposed()) {
        ensureChartInitialized();
        return;
      }
      chartInstance.resize();
    });
  }

  function setActiveIndex(next: number | null): void {
    const instance = chartInstance;
    if (next === null) {
      if (activeIndex !== null) {
        activeIndex = null;
        liveAnnouncement = '';
        if (instance && !instance.isDisposed()) {
          instance.dispatchAction({ type: 'hideTip' });
        }
        onActiveIndexChange?.(null);
      }
      return;
    }

    const maxIndex = pointCount - 1;
    if (maxIndex < 0) {
      return;
    }
    const clamped = Math.max(0, Math.min(maxIndex, next));
    activeIndex = clamped;
    if (instance && !instance.isDisposed()) {
      instance.dispatchAction({
        type: 'showTip',
        seriesIndex,
        dataIndex: clamped,
      });
    }
    liveAnnouncement = describePoint ? describePoint(clamped) : '';
    onActiveIndexChange?.(clamped);
  }

  function handleKeydown(event: KeyboardEvent): void {
    if (!isKeyboardNavigable) {
      return;
    }
    const count = pointCount;
    switch (event.key) {
      case 'ArrowRight': {
        event.preventDefault();
        const next =
          activeIndex === null ? 0 : Math.min(count - 1, activeIndex + 1);
        setActiveIndex(next);
        break;
      }
      case 'ArrowLeft': {
        event.preventDefault();
        const next =
          activeIndex === null ? count - 1 : Math.max(0, activeIndex - 1);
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
        if (activeIndex !== null) {
          event.preventDefault();
          setActiveIndex(null);
        }
        break;
      }
      case 'Enter':
      case ' ': {
        if (clickable && activeIndex !== null) {
          event.preventDefault();
          onChartClick?.({
            dataIndex: activeIndex,
            seriesIndex,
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

  /** Create the instance once the container exists, then track `option`. */
  $effect(() => {
    void option;
    untrack(() => {
      if (!containerEl) {
        return;
      }
      if (chartInstance && !chartInstance.isDisposed()) {
        applyOption();
      } else {
        ensureChartInitialized();
      }
    });
  });

  /** A shrinking series must never leave the roving index out of range. */
  $effect(() => {
    const count = pointCount;
    untrack(() => {
      if (activeIndex !== null && activeIndex >= count) {
        setActiveIndex(null);
      }
    });
  });

  /** Size and motion listeners live exactly as long as the container. */
  $effect(() => {
    const el = containerEl;
    if (!el || typeof window === 'undefined') {
      return;
    }

    /**
     * The first draw and listener wiring must not depend on `option`, or every
     * data change would tear the canvas down and rebuild it.
     */
    untrack(() => {
      ensureChartInitialized();
    });

    if (typeof ResizeObserver !== 'undefined') {
      resizeObserver = new ResizeObserver((entries) => {
        const entry = entries[0];
        if (!entry) {
          return;
        }
        const { width, height: entryHeight } = entry.contentRect;
        if (width <= 0 || entryHeight <= 0) {
          return;
        }
        scheduleResize();
      });
      resizeObserver.observe(el);
    }

    if (typeof window.matchMedia === 'function') {
      reducedMotionQuery = window.matchMedia('(prefers-reduced-motion: reduce)');
      reducedMotionQuery.addEventListener('change', applyOption);
    }

    return () => {
      cancelResizeRaf();
      if (resizeObserver) {
        resizeObserver.disconnect();
        resizeObserver = null;
      }
      if (reducedMotionQuery) {
        reducedMotionQuery.removeEventListener('change', applyOption);
        reducedMotionQuery = null;
      }
      const instance = chartInstance;
      if (instance && !instance.isDisposed()) {
        instance.dispose();
      }
      chartInstance = null;
    };
  });

  /** Observe root theme attributes without tearing down the chart instance. */
  $effect(() => {
    if (
      !containerEl ||
      !observeTheme ||
      typeof window === 'undefined' ||
      typeof MutationObserver === 'undefined'
    ) {
      return;
    }
    const observer = new MutationObserver(() => {
      applyOption();
    });
    observer.observe(document.documentElement, {
      attributes: true,
      attributeFilter: THEME_ATTRIBUTES,
    });
    return () => {
      observer.disconnect();
    };
  });
</script>

<div class="relative w-full min-w-0 touch-pan-y" style="height: {height}">
  <!--
    Canvas has no accessible tree, so the wrapper names the chart with
    `role="img"` and the keyboard roving target below moves the highlight
    between points while announcing each one politely.
  -->
  <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
  <div
    bind:this={containerEl}
    class="h-full w-full rounded-lg outline-none focus-visible:ring-2 focus-visible:ring-ring"
    role="img"
    aria-label={ariaLabel}
    tabindex={isKeyboardNavigable ? 0 : undefined}
    onkeydown={handleKeydown}
    onblur={handleBlur}
  ></div>
  <span class="sr-only" aria-live="polite">{liveAnnouncement}</span>
</div>
