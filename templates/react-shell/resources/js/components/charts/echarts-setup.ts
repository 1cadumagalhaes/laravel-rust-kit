/**
 * Tree-shaken ECharts 6 foundation, live CSS theme resolver, and formatting
 * helpers for dashboard and analytics charts.
 *
 * Canvas 2D cannot parse `var(...)` or `color-mix(...)`, so every color is
 * resolved from `getComputedStyle(document.documentElement)` to a concrete
 * color string and converted with `withAlpha`.
 */
import { useSyncExternalStore } from 'react';
import * as echarts from 'echarts/core';
import type { ComposeOption } from 'echarts/core';
import { CanvasRenderer } from 'echarts/renderers';
import {
  BarChart,
  HeatmapChart,
  LineChart,
  type BarSeriesOption,
  type HeatmapSeriesOption,
  type LineSeriesOption,
} from 'echarts/charts';
import {
  GridComponent,
  MarkAreaComponent,
  MarkLineComponent,
  TooltipComponent,
  VisualMapComponent,
  type GridComponentOption,
  type MarkAreaComponentOption,
  type MarkLineComponentOption,
  type TooltipComponentOption,
  type VisualMapComponentOption,
} from 'echarts/components';
import { isThemePreset } from '@/hooks/useTheme';
import { minorUnitExponent } from '@/lib/i18n';
import type {
  ChartEntityTone,
  ChartThemeTokens,
  DeltaBadgeModel,
  DeltaDirection,
} from '@/types/charts';
import type { ThemePreset } from '@/types/pages';

echarts.use([
  CanvasRenderer,
  LineChart,
  BarChart,
  HeatmapChart,
  GridComponent,
  TooltipComponent,
  VisualMapComponent,
  MarkLineComponent,
  MarkAreaComponent,
]);

export { echarts };

export type EChartsOption = ComposeOption<
  | LineSeriesOption
  | BarSeriesOption
  | HeatmapSeriesOption
  | GridComponentOption
  | TooltipComponentOption
  | VisualMapComponentOption
  | MarkLineComponentOption
  | MarkAreaComponentOption
>;

const FALLBACK_FONT_FAMILY =
  "'Instrument Sans', ui-sans-serif, system-ui, sans-serif";

const LIGHT_FALLBACKS = {
  background: '#f8fafc',
  foreground: '#0f172a',
  card: '#ffffff',
  primary: '#3730a3',
  primaryForeground: '#ffffff',
  muted: '#f1f5f9',
  mutedForeground: '#475569',
  destructive: '#b91c1c',
  success: '#166534',
  warning: '#92400e',
  info: '#1e40af',
  border: '#d4dce7',
  tooltipBg: '#181e2a',
  tooltipBorder: '#2c3649',
  tooltipText: '#f8fafc',
  tooltipMuted: '#cbd5e1',
} as const;

const DARK_FALLBACKS = {
  background: '#0b1120',
  foreground: '#f1f5f9',
  card: '#101829',
  primary: '#818cf8',
  primaryForeground: '#0b1120',
  muted: '#172136',
  mutedForeground: '#cbd5e1',
  destructive: '#f87171',
  success: '#4ade80',
  warning: '#fbbf24',
  info: '#93c5fd',
  border: '#24304a',
  tooltipBg: '#1e293b',
  tooltipBorder: '#334155',
  tooltipText: '#f8fafc',
  tooltipMuted: '#cbd5e1',
} as const;

function detectIsDark(): boolean {
  if (typeof document === 'undefined') {
    return false;
  }
  const root = document.documentElement;
  if (root.classList.contains('dark')) {
    return true;
  }
  if (root.classList.contains('light')) {
    return false;
  }
  if (typeof window !== 'undefined' && typeof window.matchMedia === 'function') {
    return window.matchMedia('(prefers-color-scheme: dark)').matches;
  }
  return false;
}

function readCssColor(
  styles: CSSStyleDeclaration | null,
  name: string,
  fallback: string,
): string {
  if (!styles) {
    return fallback;
  }
  const raw = styles.getPropertyValue(name).trim();
  if (!raw || raw.startsWith('var(') || raw.startsWith('color-mix(')) {
    return fallback;
  }
  return raw;
}

function clampAlpha(alpha: number): number {
  if (!Number.isFinite(alpha)) {
    return 1;
  }
  if (alpha < 0) {
    return 0;
  }
  if (alpha > 1) {
    return 1;
  }
  return Number(alpha.toFixed(4));
}

function clampByte(value: number): number {
  if (!Number.isFinite(value)) {
    return 0;
  }
  return Math.max(0, Math.min(255, Math.round(value)));
}

/**
 * Convert `#rgb`, `#rgba`, `#rrggbb`, `#rrggbbaa`, `rgb(...)`, or `rgba(...)`
 * into Canvas-safe `rgba(r, g, b, alpha)`.
 */
export function withAlpha(color: string, alpha: number): string {
  const a = clampAlpha(alpha);
  const trimmed = color.trim();

  if (trimmed.startsWith('#')) {
    const hex = trimmed.slice(1);
    if (hex.length === 3 || hex.length === 4) {
      const r = Number.parseInt(`${hex[0] ?? '0'}${hex[0] ?? '0'}`, 16);
      const g = Number.parseInt(`${hex[1] ?? '0'}${hex[1] ?? '0'}`, 16);
      const b = Number.parseInt(`${hex[2] ?? '0'}${hex[2] ?? '0'}`, 16);
      if (Number.isFinite(r) && Number.isFinite(g) && Number.isFinite(b)) {
        return `rgba(${r}, ${g}, ${b}, ${a})`;
      }
    } else if (hex.length === 6 || hex.length === 8) {
      const r = Number.parseInt(hex.slice(0, 2), 16);
      const g = Number.parseInt(hex.slice(2, 4), 16);
      const b = Number.parseInt(hex.slice(4, 6), 16);
      if (Number.isFinite(r) && Number.isFinite(g) && Number.isFinite(b)) {
        return `rgba(${r}, ${g}, ${b}, ${a})`;
      }
    }
  }

  const rgbMatch = trimmed.match(
    /^rgba?\(\s*([\d.]+)(?:\s*,\s*|\s+)([\d.]+)(?:\s*,\s*|\s+)([\d.]+)(?:\s*(?:,|\/)\s*[\d.]+%?)?\s*\)$/i,
  );
  if (rgbMatch) {
    const r = clampByte(Number(rgbMatch[1]));
    const g = clampByte(Number(rgbMatch[2]));
    const b = clampByte(Number(rgbMatch[3]));
    return `rgba(${r}, ${g}, ${b}, ${a})`;
  }

  if (trimmed.startsWith('var(') || trimmed.startsWith('color-mix(')) {
    return `rgba(100, 116, 139, ${a})`;
  }

  return trimmed;
}

/**
 * Resolve live CSS custom properties into concrete Canvas-safe theme tokens.
 * Safe to invoke during SSR (returns `default` light fallbacks).
 */
export function resolveChartTheme(): ChartThemeTokens {
  const isDark = detectIsDark();
  const base = isDark ? DARK_FALLBACKS : LIGHT_FALLBACKS;
  const isClient = typeof document !== 'undefined' && typeof window !== 'undefined';
  const root = isClient ? document.documentElement : null;
  const styles =
    root && typeof window.getComputedStyle === 'function'
      ? window.getComputedStyle(root)
      : null;

  const rawPreset = root?.dataset.theme;
  const preset: ThemePreset = isThemePreset(rawPreset) ? rawPreset : 'default';

  const primary = readCssColor(styles, '--primary', base.primary);
  const primaryForeground = readCssColor(
    styles,
    '--primary-foreground',
    base.primaryForeground,
  );
  const foreground = readCssColor(styles, '--foreground', base.foreground);
  const mutedForeground = readCssColor(
    styles,
    '--muted-foreground',
    base.mutedForeground,
  );
  const border = readCssColor(styles, '--border', base.border);
  const card = readCssColor(styles, '--card', base.card);
  const muted = readCssColor(styles, '--muted', base.muted);
  const destructive = readCssColor(styles, '--destructive', base.destructive);
  const background = readCssColor(styles, '--background', base.background);
  const success = readCssColor(styles, '--success', base.success);
  const warning = readCssColor(styles, '--warning', base.warning);
  const info = readCssColor(styles, '--info', base.info);

  let fontFamily = FALLBACK_FONT_FAMILY;
  const chartFont = styles?.getPropertyValue('--font-chart').trim() ?? '';
  if (chartFont && !chartFont.startsWith('var(')) {
    fontFamily = chartFont;
  } else if (isClient && typeof window.getComputedStyle === 'function') {
    const bodyEl = document.body ?? root;
    if (bodyEl) {
      const computed = window.getComputedStyle(bodyEl).fontFamily.trim();
      if (computed) {
        fontFamily = computed;
      }
    }
  }

  return {
    isDark,
    preset,
    primary,
    primaryForeground,
    foreground,
    mutedForeground,
    border,
    card,
    muted,
    destructive,
    background,
    success,
    warning,
    info,
    money: success,
    accent: primary,
    neutral: mutedForeground,
    tooltipBg: base.tooltipBg,
    tooltipBorder: base.tooltipBorder,
    tooltipText: base.tooltipText,
    tooltipMuted: base.tooltipMuted,
    gridLine: withAlpha(border, isDark ? 0.55 : 0.7),
    fontFamily,
  };
}

/** Map a semantic chart entity tone to its concrete theme color. */
export function resolveEntityColor(
  theme: ChartThemeTokens,
  tone: ChartEntityTone,
): string {
  switch (tone) {
    case 'money':
      return theme.money;
    case 'neutral':
      return theme.neutral;
    case 'accent':
    default:
      return theme.accent;
  }
}

/* -------------------------------------------------------------------------- */
/* Ref-counted theme store                                                    */
/* -------------------------------------------------------------------------- */

/**
 * Stable server snapshot. `useSyncExternalStore` requires the server snapshot
 * to keep the same identity across calls, so it is resolved once per module.
 */
const SERVER_THEME: ChartThemeTokens = resolveChartTheme();

let currentTheme: ChartThemeTokens = SERVER_THEME;

const themeListeners = new Set<() => void>();
let themeObserver: MutationObserver | null = null;
let colorSchemeMedia: MediaQueryList | null = null;
let themeAttached = false;

/**
 * Field-by-field comparison of two token sets. React 19 re-renders whenever the
 * snapshot identity changes, so a resolver that returns a fresh object per call
 * would loop forever; only a real token change may replace the snapshot.
 */
export function tokensEqual(a: ChartThemeTokens, b: ChartThemeTokens): boolean {
  return (
    a.isDark === b.isDark &&
    a.preset === b.preset &&
    a.primary === b.primary &&
    a.primaryForeground === b.primaryForeground &&
    a.foreground === b.foreground &&
    a.mutedForeground === b.mutedForeground &&
    a.border === b.border &&
    a.card === b.card &&
    a.muted === b.muted &&
    a.destructive === b.destructive &&
    a.background === b.background &&
    a.success === b.success &&
    a.warning === b.warning &&
    a.info === b.info &&
    a.money === b.money &&
    a.accent === b.accent &&
    a.neutral === b.neutral &&
    a.tooltipBg === b.tooltipBg &&
    a.tooltipBorder === b.tooltipBorder &&
    a.tooltipText === b.tooltipText &&
    a.tooltipMuted === b.tooltipMuted &&
    a.gridLine === b.gridLine &&
    a.fontFamily === b.fontFamily
  );
}

function refreshSharedTheme(): void {
  const next = resolveChartTheme();
  if (tokensEqual(currentTheme, next)) {
    return;
  }
  currentTheme = next;
  for (const listener of themeListeners) {
    listener();
  }
}

function attachThemeListeners(): void {
  if (typeof document === 'undefined' || typeof window === 'undefined') {
    return;
  }
  refreshSharedTheme();
  if (!themeObserver && typeof MutationObserver !== 'undefined') {
    themeObserver = new MutationObserver(() => {
      refreshSharedTheme();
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
  if (!colorSchemeMedia && typeof window.matchMedia === 'function') {
    colorSchemeMedia = window.matchMedia('(prefers-color-scheme: dark)');
    colorSchemeMedia.addEventListener('change', refreshSharedTheme);
  }
}

function detachThemeListeners(): void {
  if (themeObserver) {
    themeObserver.disconnect();
    themeObserver = null;
  }
  if (colorSchemeMedia) {
    colorSchemeMedia.removeEventListener('change', refreshSharedTheme);
    colorSchemeMedia = null;
  }
}

function subscribeTheme(listener: () => void): () => void {
  themeListeners.add(listener);
  if (!themeAttached) {
    themeAttached = true;
    attachThemeListeners();
  }
  return () => {
    themeListeners.delete(listener);
    if (themeListeners.size === 0) {
      themeAttached = false;
      detachThemeListeners();
    }
  };
}

function getThemeSnapshot(): ChartThemeTokens {
  return currentTheme;
}

function getThemeServerSnapshot(): ChartThemeTokens {
  return SERVER_THEME;
}

/**
 * Subscribe to live chart theme tokens. Observes `class` plus every Theme
 * Studio `data-*` axis (`theme`, `font`, `radius`, `border`, `shadow`,
 * `sidebar`) on `<html>` and OS color-scheme changes while at least one chart
 * is mounted. Returns the tokens directly (no `.value`); identical token sets
 * keep their previous identity so charts do not re-render needlessly.
 */
export function useChartTheme(): ChartThemeTokens {
  return useSyncExternalStore(
    subscribeTheme,
    getThemeSnapshot,
    getThemeServerSnapshot,
  );
}

/* -------------------------------------------------------------------------- */
/* Tooltip & XSS hygiene                                                      */
/* -------------------------------------------------------------------------- */

const HTML_ESCAPE_MAP: Readonly<Record<string, string>> = {
  '&': '&amp;',
  '<': '&lt;',
  '>': '&gt;',
  '"': '&quot;',
  "'": '&#39;',
};

/** Escape untrusted text before inserting into an ECharts HTML tooltip. */
export function escapeHtml(raw: string): string {
  return String(raw).replace(/[&<>"']/g, (ch) => HTML_ESCAPE_MAP[ch] ?? ch);
}

/** Shared dark tooltip styling for every chart on the page. */
export function buildTooltipStyle(theme: ChartThemeTokens) {
  return {
    backgroundColor: theme.tooltipBg,
    borderColor: theme.tooltipBorder,
    borderWidth: 1,
    padding: [8, 12] as [number, number],
    textStyle: {
      color: theme.tooltipText,
      fontFamily: theme.fontFamily,
      fontSize: 12,
    },
    extraCssText:
      'border-radius: 10px; box-shadow: 0 10px 25px -5px rgb(0 0 0 / 0.25);',
    confine: true,
  };
}

/* -------------------------------------------------------------------------- */
/* Motion preference                                                          */
/* -------------------------------------------------------------------------- */

/** SSR-safe check for `prefers-reduced-motion: reduce`. */
export function prefersReducedMotion(): boolean {
  if (typeof window === 'undefined' || typeof window.matchMedia !== 'function') {
    return false;
  }
  return window.matchMedia('(prefers-reduced-motion: reduce)').matches;
}

/* -------------------------------------------------------------------------- */
/* Scale & formatting helpers                                                 */
/* -------------------------------------------------------------------------- */

function roundNice(value: number): number {
  if (value === 0) {
    return 0;
  }
  const abs = Math.abs(value);
  if (abs >= 1) {
    return Number(value.toFixed(6));
  }
  return Number(value.toPrecision(10));
}

function niceStep(roughStep: number): number {
  if (!Number.isFinite(roughStep) || roughStep <= 0) {
    return 1;
  }
  const exponent = Math.floor(Math.log10(roughStep));
  const magnitude = 10 ** exponent;
  const fraction = roughStep / magnitude;
  let multiplier = 10;
  if (fraction <= 1) {
    multiplier = 1;
  } else if (fraction <= 2) {
    multiplier = 2;
  } else if (fraction <= 2.5) {
    multiplier = 2.5;
  } else if (fraction <= 5) {
    multiplier = 5;
  }
  return roundNice(multiplier * magnitude);
}

/**
 * Compute intuitive 1 / 2 / 2.5 / 5 × 10^n axis bounds and interval.
 * Empty or all-zero series fall back to `minCeiling` (default `4`).
 */
export function computeNiceScale(
  values: number[],
  opts?: {
    min?: number;
    splitNumber?: number;
    fixedMax?: number;
    minCeiling?: number;
  },
): { min: number; max: number; interval: number } {
  const min = opts?.min !== undefined && Number.isFinite(opts.min) ? opts.min : 0;
  const splitNumber = Math.max(1, Math.round(opts?.splitNumber ?? 4));

  if (
    opts?.fixedMax !== undefined &&
    Number.isFinite(opts.fixedMax) &&
    opts.fixedMax > min
  ) {
    const fixedMax = roundNice(opts.fixedMax);
    return {
      min,
      max: fixedMax,
      interval: roundNice((fixedMax - min) / splitNumber),
    };
  }

  let rawMax = min;
  let hasDataAboveMin = false;
  for (const value of values) {
    if (Number.isFinite(value) && value > rawMax) {
      rawMax = value;
      hasDataAboveMin = true;
    }
  }

  const ceiling =
    opts?.minCeiling !== undefined &&
    Number.isFinite(opts.minCeiling) &&
    opts.minCeiling > 0
      ? opts.minCeiling
      : 4;

  if (!hasDataAboveMin) {
    const max = roundNice(min + ceiling);
    return {
      min,
      max,
      interval: roundNice(ceiling / splitNumber),
    };
  }

  const effectiveMax = Math.max(rawMax, min + (opts?.minCeiling ?? 0));
  const roughStep = (effectiveMax - min) / splitNumber;
  const interval = niceStep(roughStep);
  const max = roundNice(min + interval * splitNumber);

  return { min, max, interval };
}

function formatScaledValue(value: number, locale?: string): string {
  const abs = Math.abs(value);
  const fractionDigits =
    abs < 10 && Math.abs(value - Math.round(value)) >= 0.05 ? 1 : 0;
  try {
    return new Intl.NumberFormat(locale, {
      minimumFractionDigits: 0,
      maximumFractionDigits: fractionDigits,
    }).format(value);
  } catch {
    return fractionDigits === 0
      ? String(Math.round(value))
      : value.toFixed(fractionDigits);
  }
}

/** Format counts cleanly for axes and compact chips (`0`, `42`, `1k`, `1.2k`, `1.2M`). */
export function formatCompactCount(value: number, locale?: string): string {
  if (!Number.isFinite(value)) {
    return '0';
  }
  const sign = value < 0 ? '-' : '';
  const abs = Math.abs(value);

  if (abs < 1_000) {
    const rounded = Math.round(abs);
    if (rounded >= 1_000) {
      return `${sign}${formatScaledValue(rounded / 1_000, locale)}k`;
    }
    try {
      return `${sign}${new Intl.NumberFormat(locale, {
        maximumFractionDigits: 0,
      }).format(rounded)}`;
    } catch {
      return `${sign}${rounded}`;
    }
  }

  if (abs < 1_000_000) {
    const scaled = abs / 1_000;
    if (scaled >= 999.95) {
      return `${sign}${formatScaledValue(abs / 1_000_000, locale)}M`;
    }
    return `${sign}${formatScaledValue(scaled, locale)}k`;
  }

  if (abs < 1_000_000_000) {
    const scaled = abs / 1_000_000;
    if (scaled >= 999.95) {
      return `${sign}${formatScaledValue(abs / 1_000_000_000, locale)}B`;
    }
    return `${sign}${formatScaledValue(scaled, locale)}M`;
  }

  return `${sign}${formatScaledValue(abs / 1_000_000_000, locale)}B`;
}

/**
 * Format integer minor units as a compact axis currency label (`R$ 0`, `R$ 4k`,
 * `$1.2M`), using the repository's currency minor-unit exponent table.
 */
export function formatCompactMoney(
  minorUnits: number,
  currency: string,
  locale?: string,
): string {
  const code = currency.trim().toUpperCase();
  const safeMinor = Number.isFinite(minorUnits) ? minorUnits : 0;
  const exponent = minorUnitExponent(code);
  const major = safeMinor / 10 ** exponent;
  const sign = major < 0 ? '-' : '';
  const compactNumber = formatCompactCount(Math.abs(major), locale);

  try {
    const parts = new Intl.NumberFormat(locale, {
      style: 'currency',
      currency: code,
      minimumFractionDigits: 0,
      maximumFractionDigits: 0,
    }).formatToParts(0);

    const symbolIdx = parts.findIndex((part) => part.type === 'currency');
    const integerIdx = parts.findIndex((part) => part.type === 'integer');
    const symbol = symbolIdx >= 0 ? (parts[symbolIdx]?.value ?? code) : code;

    if (symbolIdx >= 0 && integerIdx >= 0 && symbolIdx < integerIdx) {
      const between = parts
        .slice(symbolIdx + 1, integerIdx)
        .map((part) => part.value)
        .join('');
      return `${sign}${symbol}${between}${compactNumber}`;
    }

    if (symbolIdx >= 0 && integerIdx >= 0 && symbolIdx > integerIdx) {
      const between = parts
        .slice(integerIdx + 1, symbolIdx)
        .map((part) => part.value)
        .join('');
      return `${sign}${compactNumber}${between}${symbol}`;
    }

    return `${sign}${symbol} ${compactNumber}`;
  } catch {
    return `${sign}${compactNumber} ${code}`;
  }
}

/** Format share percentages with a `<0.1%` floor for tiny non-zero shares. */
export function formatSharePct(
  sharePct: number,
  belowThresholdLabel?: string,
): string {
  if (!Number.isFinite(sharePct) || sharePct <= 0) {
    return '0%';
  }
  if (sharePct < 0.1) {
    return belowThresholdLabel ?? '<0.1%';
  }
  return `${sharePct.toFixed(1)}%`;
}

/**
 * Compute an honest comparison delta badge.
 * Suppresses misleading large percentages on bases smaller than `minBase`
 * (default `5`), rendering a neutral `was <prev>` badge instead.
 */
export function computeDeltaBadge(input: {
  current: number;
  previous: number | null | undefined;
  polarity?: DeltaDirection;
  minBase?: number;
  formatPrevious?: (prev: number) => string;
  wasLabel?: (formattedPrev: string) => string;
  flatLabel?: string;
  over999Label?: string;
}): DeltaBadgeModel {
  const { current, previous } = input;
  if (
    previous === null ||
    previous === undefined ||
    !Number.isFinite(previous) ||
    !Number.isFinite(current)
  ) {
    return {
      kind: 'none',
      tone: 'neutral',
      trend: 'flat',
      symbol: '',
      label: '',
      pct: null,
      previousFormatted: '',
    };
  }

  const prevFmt = input.formatPrevious
    ? input.formatPrevious(previous)
    : String(previous);
  const minBase = input.minBase ?? 5;

  if (Math.abs(previous) < minBase) {
    if (current === 0 && previous === 0) {
      return {
        kind: 'flat',
        tone: 'neutral',
        trend: 'flat',
        symbol: '±',
        label: input.flatLabel ?? '±0%',
        pct: 0,
        previousFormatted: prevFmt,
      };
    }
    return {
      kind: 'small-base',
      tone: 'neutral',
      trend: 'flat',
      symbol: '',
      label: input.wasLabel ? input.wasLabel(prevFmt) : `was ${prevFmt}`,
      pct: null,
      previousFormatted: prevFmt,
    };
  }

  const pct = ((current - previous) / Math.abs(previous)) * 100;
  if (Math.abs(pct) < 0.05) {
    return {
      kind: 'flat',
      tone: 'neutral',
      trend: 'flat',
      symbol: '±',
      label: input.flatLabel ?? '±0%',
      pct: 0,
      previousFormatted: prevFmt,
    };
  }

  const trend: 'up' | 'down' = pct > 0 ? 'up' : 'down';
  const symbol: '▲' | '▼' = pct > 0 ? '▲' : '▼';

  let label: string;
  if (pct > 999) {
    label = input.over999Label ?? '10×+';
  } else if (pct < -99) {
    label = '▼ 99%';
  } else {
    const absPct = Math.abs(pct);
    const digits = absPct >= 10 ? 0 : 1;
    label = `${symbol} ${absPct.toFixed(digits)}%`;
  }

  const polarity: DeltaDirection = input.polarity ?? 'higher-is-better';
  let tone: 'positive' | 'negative' | 'neutral';
  if (polarity === 'neutral') {
    tone = 'neutral';
  } else if (polarity === 'lower-is-better') {
    tone = pct > 0 ? 'negative' : 'positive';
  } else {
    tone = pct > 0 ? 'positive' : 'negative';
  }

  return {
    kind: 'delta',
    tone,
    trend,
    symbol,
    label,
    pct,
    previousFormatted: prevFmt,
  };
}
