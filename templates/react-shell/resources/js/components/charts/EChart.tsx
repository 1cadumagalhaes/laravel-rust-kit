/**
 * Mount-once ECharts canvas wrapper with resize, theme, reduced-motion and
 * keyboard point navigation.
 *
 * ECharts initializes exactly once per mount; prop changes never rebuild the
 * instance, they flow through `setOption` from refs so callbacks stay fresh
 * without re-initializing the canvas.
 */
import {
  useCallback,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
  type KeyboardEvent,
} from 'react';
import { echarts, prefersReducedMotion, type EChartsOption } from './echarts-setup';

export interface EChartProps {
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

const THEME_ATTRIBUTES = [
  'class',
  'data-theme',
  'data-font',
  'data-radius',
  'data-border',
  'data-shadow',
  'data-sidebar',
];

type ChartInstance = ReturnType<typeof echarts.init>;

export function EChart({
  option,
  ariaLabel,
  height = '260px',
  interactive = true,
  pointCount = 0,
  describePoint,
  seriesIndex = 0,
  clickable = false,
  observeTheme = false,
  onChartClick,
  onActiveIndexChange,
}: EChartProps) {
  const containerRef = useRef<HTMLDivElement | null>(null);
  const chartRef = useRef<ChartInstance | null>(null);
  const activeIndexRef = useRef<number | null>(null);
  const appliedOptionRef = useRef<EChartsOption | null>(null);
  const resizeRafRef = useRef<number | null>(null);
  const [liveAnnouncement, setLiveAnnouncement] = useState('');

  // Latest props for observer and event callbacks; synced in useLayoutEffect so
  // concurrent renders never expose uncommitted values to observers.
  const latest = useRef({
    option,
    describePoint,
    onChartClick,
    onActiveIndexChange,
    pointCount,
    seriesIndex,
    clickable,
  });
  useLayoutEffect(() => {
    latest.current = {
      option,
      describePoint,
      onChartClick,
      onActiveIndexChange,
      pointCount,
      seriesIndex,
      clickable,
    };
  });

  const isKeyboardNavigable = interactive && pointCount > 0;

  const applyOption = useCallback((): void => {
    const instance = chartRef.current;
    if (!instance || instance.isDisposed()) {
      return;
    }
    const next = latest.current.option;
    appliedOptionRef.current = next;
    instance.setOption(
      {
        ...next,
        animation: !prefersReducedMotion(),
      },
      { notMerge: true, lazyUpdate: false },
    );
  }, []);

  const ensureChartInitialized = useCallback((): boolean => {
    const existing = chartRef.current;
    if (existing && !existing.isDisposed()) {
      return true;
    }
    const el = containerRef.current;
    if (!el) {
      return false;
    }
    const rect = el.getBoundingClientRect();
    if (rect.width <= 0 || rect.height <= 0) {
      return false;
    }
    const instance = echarts.init(el, undefined, { renderer: 'canvas' });
    instance.on('click', (params: unknown) => {
      latest.current.onChartClick?.(params);
    });
    chartRef.current = instance;
    applyOption();
    return true;
  }, [applyOption]);

  const cancelResizeRaf = useCallback((): void => {
    if (resizeRafRef.current !== null && typeof window !== 'undefined') {
      window.cancelAnimationFrame(resizeRafRef.current);
      resizeRafRef.current = null;
    }
  }, []);

  const scheduleResize = useCallback((): void => {
    cancelResizeRaf();
    if (typeof window === 'undefined') {
      return;
    }
    resizeRafRef.current = window.requestAnimationFrame(() => {
      resizeRafRef.current = null;
      const el = containerRef.current;
      if (!el) {
        return;
      }
      const rect = el.getBoundingClientRect();
      if (rect.width <= 0 || rect.height <= 0) {
        return;
      }
      const instance = chartRef.current;
      if (!instance || instance.isDisposed()) {
        ensureChartInitialized();
        return;
      }
      instance.resize();
    });
  }, [cancelResizeRaf, ensureChartInitialized]);

  const setActiveIndex = useCallback((next: number | null): void => {
    const instance = chartRef.current;

    if (next === null) {
      if (activeIndexRef.current !== null) {
        activeIndexRef.current = null;
        setLiveAnnouncement('');
        if (instance && !instance.isDisposed()) {
          instance.dispatchAction({ type: 'hideTip' });
        }
        latest.current.onActiveIndexChange?.(null);
      }
      return;
    }

    const maxIndex = latest.current.pointCount - 1;
    if (maxIndex < 0) {
      return;
    }
    const clamped = Math.max(0, Math.min(maxIndex, next));
    activeIndexRef.current = clamped;
    if (instance && !instance.isDisposed()) {
      instance.dispatchAction({
        type: 'showTip',
        seriesIndex: latest.current.seriesIndex,
        dataIndex: clamped,
      });
    }
    const describe = latest.current.describePoint;
    setLiveAnnouncement(describe ? describe(clamped) : '');
    latest.current.onActiveIndexChange?.(clamped);
  }, []);

  // Initialize once per mount, then observe container size, theme attributes
  // and the reduced-motion preference.
  useEffect(() => {
    const el = containerRef.current;
    if (!el || typeof window === 'undefined') {
      return undefined;
    }

    ensureChartInitialized();

    let resizeObserver: ResizeObserver | null = null;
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

    let themeObserver: MutationObserver | null = null;
    if (observeTheme && typeof MutationObserver !== 'undefined') {
      themeObserver = new MutationObserver(() => {
        applyOption();
      });
      themeObserver.observe(document.documentElement, {
        attributes: true,
        attributeFilter: THEME_ATTRIBUTES,
      });
    }

    let reducedMotionQuery: MediaQueryList | null = null;
    if (typeof window.matchMedia === 'function') {
      reducedMotionQuery = window.matchMedia('(prefers-reduced-motion: reduce)');
      reducedMotionQuery.addEventListener('change', applyOption);
    }

    return () => {
      cancelResizeRaf();
      if (resizeObserver) {
        resizeObserver.disconnect();
      }
      if (themeObserver) {
        themeObserver.disconnect();
      }
      if (reducedMotionQuery) {
        reducedMotionQuery.removeEventListener('change', applyOption);
      }
      const instance = chartRef.current;
      if (instance && !instance.isDisposed()) {
        instance.dispose();
      }
      chartRef.current = null;
      appliedOptionRef.current = null;
    };
  }, [applyOption, cancelResizeRaf, ensureChartInitialized, observeTheme, scheduleResize]);

  useEffect(() => {
    if (appliedOptionRef.current === option) {
      return;
    }
    const instance = chartRef.current;
    if (instance && !instance.isDisposed()) {
      applyOption();
      return;
    }
    ensureChartInitialized();
  }, [option, applyOption, ensureChartInitialized]);

  useEffect(() => {
    const current = activeIndexRef.current;
    if (current !== null && current >= pointCount) {
      setActiveIndex(null);
    }
  }, [pointCount, setActiveIndex]);

  const handleKeydown = (event: KeyboardEvent<HTMLDivElement>): void => {
    if (!isKeyboardNavigable) {
      return;
    }
    const count = pointCount;
    const current = activeIndexRef.current;

    switch (event.key) {
      case 'ArrowRight': {
        event.preventDefault();
        setActiveIndex(current === null ? 0 : Math.min(count - 1, current + 1));
        break;
      }
      case 'ArrowLeft': {
        event.preventDefault();
        setActiveIndex(current === null ? count - 1 : Math.max(0, current - 1));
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
        if (current !== null) {
          event.preventDefault();
          setActiveIndex(null);
        }
        break;
      }
      case 'Enter':
      case ' ': {
        if (clickable && current !== null) {
          event.preventDefault();
          onChartClick?.({ dataIndex: current, seriesIndex });
        }
        break;
      }
      default:
        break;
    }
  };

  const handleBlur = (): void => {
    setActiveIndex(null);
  };

  return (
    <div className="relative w-full min-w-0 touch-pan-y" style={{ height }}>
      <div
        ref={containerRef}
        className="h-full w-full rounded-lg outline-none focus-visible:ring-2 focus-visible:ring-ring"
        role="img"
        aria-label={ariaLabel}
        tabIndex={isKeyboardNavigable ? 0 : undefined}
        onKeyDown={handleKeydown}
        onBlur={handleBlur}
      />
      <span className="sr-only" aria-live="polite">
        {liveAnnouncement}
      </span>
    </div>
  );
}

export default EChart;
