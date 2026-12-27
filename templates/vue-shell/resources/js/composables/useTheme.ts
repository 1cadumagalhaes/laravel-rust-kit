import { computed, ref } from 'vue';
import type { Ref } from 'vue';
import type {
  ThemeBorder,
  ThemeDensity,
  ThemeFont,
  ThemeIconStroke,
  ThemePreference,
  ThemePreset,
  ThemeRadius,
  ThemeShadow,
  ThemeSidebar,
  ThemeStyle,
} from '@/types/pages';

export type { ThemePreference, ThemePreset } from '@/types/pages';
export type {
  ThemeBorder,
  ThemeDensity,
  ThemeFont,
  ThemeIconStroke,
  ThemeRadius,
  ThemeShadow,
  ThemeSidebar,
  ThemeStyle,
} from '@/types/pages';

export interface ThemePresetSwatches {
  primary: string;
  primaryForeground: string;
  sidebar: string;
  sidebarBorder: string;
  sidebarAccent: string;
  background: string;
  card: string;
  foreground: string;
  mutedForeground: string;
}

export interface ThemePresetMeta {
  id: ThemePreset;
  labelKey: string;
  descriptionKey: string;
  light: ThemePresetSwatches;
  dark: ThemePresetSwatches;
}

/** The eight Theme Studio axes, each mirrored onto `<html data-*>`. */
export interface ThemeAxes {
  preset: ThemePreset;
  radius: ThemeRadius;
  shadow: ThemeShadow;
  border: ThemeBorder;
  font: ThemeFont;
  density: ThemeDensity;
  sidebar: ThemeSidebar;
  iconStroke: ThemeIconStroke;
}

/** Swatches used to preview an inverted sidebar inside a style pack card. */
export interface ThemeStylePackInvertedSwatches {
  sidebar: string;
  sidebarForeground: string;
  sidebarBorder: string;
  sidebarAccent: string;
  mutedForeground: string;
  primary: string;
}

export interface ThemeStylePackMeta {
  id: ThemeStyle;
  nameKey: string;
  descriptionKey: string;
  traitsKeys: readonly [string, string];
  axes: ThemeAxes;
  invertedSidebar: ThemeStylePackInvertedSwatches;
}

/** Axis values a server session may echo back, plus the pack they came from. */
export interface ServerThemeAxes {
  style?: ThemeStyle | null;
  radius?: ThemeRadius | null;
  shadow?: ThemeShadow | null;
  border?: ThemeBorder | null;
  font?: ThemeFont | null;
  density?: ThemeDensity | null;
  sidebar?: ThemeSidebar | null;
  iconStroke?: ThemeIconStroke | null;
}

const DEFAULT_THEME_PRESET: ThemePresetMeta = {
  id: 'default',
  labelKey: 'theme.preset.default',
  descriptionKey: 'theme.preset.defaultDesc',
  light: {
    primary: '#3730a3',
    primaryForeground: '#ffffff',
    sidebar: '#f1f5f9',
    sidebarBorder: '#d4dce7',
    sidebarAccent: '#e2e8f0',
    background: '#f8fafc',
    card: '#ffffff',
    foreground: '#0f172a',
    mutedForeground: '#475569',
  },
  dark: {
    primary: '#818cf8',
    primaryForeground: '#0b1120',
    sidebar: '#080d1a',
    sidebarBorder: '#1e293b',
    sidebarAccent: '#172136',
    background: '#0b1120',
    card: '#101829',
    foreground: '#f1f5f9',
    mutedForeground: '#cbd5e1',
  },
};

export const THEME_PRESETS: readonly ThemePresetMeta[] = [
  DEFAULT_THEME_PRESET,
  {
    id: 'zinc',
    labelKey: 'theme.preset.zinc',
    descriptionKey: 'theme.preset.zincDesc',
    light: {
      primary: '#18181b',
      primaryForeground: '#fafafa',
      sidebar: '#f4f4f5',
      sidebarBorder: '#d4d4d8',
      sidebarAccent: '#e4e4e7',
      background: '#fafafa',
      card: '#ffffff',
      foreground: '#09090b',
      mutedForeground: '#52525b',
    },
    dark: {
      primary: '#fafafa',
      primaryForeground: '#09090b',
      sidebar: '#0c0c0e',
      sidebarBorder: '#27272a',
      sidebarAccent: '#27272a',
      background: '#09090b',
      card: '#111113',
      foreground: '#fafafa',
      mutedForeground: '#a1a1aa',
    },
  },
  {
    id: 'emerald',
    labelKey: 'theme.preset.emerald',
    descriptionKey: 'theme.preset.emeraldDesc',
    light: {
      primary: '#03694d',
      primaryForeground: '#ffffff',
      sidebar: '#edf5f1',
      sidebarBorder: '#c5dad0',
      sidebarAccent: '#d9eae1',
      background: '#f6faf8',
      card: '#ffffff',
      foreground: '#0c1f19',
      mutedForeground: '#3b574c',
    },
    dark: {
      primary: '#34d399',
      primaryForeground: '#062018',
      sidebar: '#050e0b',
      sidebarBorder: '#19362c',
      sidebarAccent: '#143026',
      background: '#07130f',
      card: '#0c1d17',
      foreground: '#ecf5f1',
      mutedForeground: '#b4cdc2',
    },
  },
  {
    id: 'amber',
    labelKey: 'theme.preset.amber',
    descriptionKey: 'theme.preset.amberDesc',
    light: {
      primary: '#9a4708',
      primaryForeground: '#ffffff',
      sidebar: '#f3efe8',
      sidebarBorder: '#d8d0c3',
      sidebarAccent: '#e7dfd2',
      background: '#faf9f7',
      card: '#ffffff',
      foreground: '#1c1917',
      mutedForeground: '#57534e',
    },
    dark: {
      primary: '#fbbf24',
      primaryForeground: '#1c1306',
      sidebar: '#0d0b09',
      sidebarBorder: '#2b241d',
      sidebarAccent: '#29221a',
      background: '#110f0c',
      card: '#1a1612',
      foreground: '#f5f2ed',
      mutedForeground: '#d6cec2',
    },
  },
  {
    id: 'rose',
    labelKey: 'theme.preset.rose',
    descriptionKey: 'theme.preset.roseDesc',
    light: {
      primary: '#be123c',
      primaryForeground: '#ffffff',
      sidebar: '#f5eff1',
      sidebarBorder: '#ddd0d5',
      sidebarAccent: '#eadde2',
      background: '#fbf9fa',
      card: '#ffffff',
      foreground: '#1c1317',
      mutedForeground: '#5b474f',
    },
    dark: {
      primary: '#fb7185',
      primaryForeground: '#240710',
      sidebar: '#0e090c',
      sidebarBorder: '#2e1e26',
      sidebarAccent: '#2e1d25',
      background: '#130c10',
      card: '#1c1217',
      foreground: '#f7eef2',
      mutedForeground: '#d9c4cd',
    },
  },
] as const;

/** Inverted-sidebar swatches, kept byte-identical to the `app.css` values. */
const INVERTED_DEFAULT: ThemeStylePackInvertedSwatches = {
  sidebar: '#0f172a',
  sidebarForeground: '#f1f5f9',
  sidebarBorder: '#1e293b',
  sidebarAccent: '#1e293b',
  mutedForeground: '#cbd5e1',
  primary: '#818cf8',
};

const INVERTED_ZINC: ThemeStylePackInvertedSwatches = {
  sidebar: '#09090b',
  sidebarForeground: '#fafafa',
  sidebarBorder: '#27272a',
  sidebarAccent: '#27272a',
  mutedForeground: '#a1a1aa',
  primary: '#fafafa',
};

const INVERTED_AMBER: ThemeStylePackInvertedSwatches = {
  sidebar: '#18130e',
  sidebarForeground: '#f5f2ed',
  sidebarBorder: '#332920',
  sidebarAccent: '#2b221a',
  mutedForeground: '#d6cec2',
  primary: '#fbbf24',
};

const INVERTED_EMERALD: ThemeStylePackInvertedSwatches = {
  sidebar: '#062018',
  sidebarForeground: '#ecf5f1',
  sidebarBorder: '#163a2e',
  sidebarAccent: '#113227',
  mutedForeground: '#b4cdc2',
  primary: '#34d399',
};

const INVERTED_ROSE: ThemeStylePackInvertedSwatches = {
  sidebar: '#1c1016',
  sidebarForeground: '#f7eef2',
  sidebarBorder: '#38202c',
  sidebarAccent: '#2f1b25',
  mutedForeground: '#d9c4cd',
  primary: '#fb7185',
};

/** Inverted sidebar background per preset, mirroring the `app.css` hexes. */
const INVERTED_SIDEBAR_BY_PRESET: Record<ThemePreset, string> = {
  default: INVERTED_DEFAULT.sidebar,
  zinc: INVERTED_ZINC.sidebar,
  emerald: INVERTED_EMERALD.sidebar,
  amber: INVERTED_AMBER.sidebar,
  rose: INVERTED_ROSE.sidebar,
};

/** Inverted sidebar background the given preset paints in the Studio preview. */
export function invertedSidebarSwatchFor(preset: ThemePreset): string {
  return INVERTED_SIDEBAR_BY_PRESET[preset] ?? INVERTED_DEFAULT.sidebar;
}

/** Curated one-click combinations of the eight Theme Studio axes. */
export const THEME_STYLE_PACKS: readonly ThemeStylePackMeta[] = [
  {
    id: 'default',
    nameKey: 'themeStudio.pack.default.name',
    descriptionKey: 'themeStudio.pack.default.desc',
    traitsKeys: ['themeStudio.pack.default.trait1', 'themeStudio.pack.default.trait2'],
    axes: {
      preset: 'default',
      radius: 'default',
      shadow: 'subtle',
      border: 'subtle',
      font: 'instrument',
      density: 'comfortable',
      sidebar: 'tinted',
      iconStroke: 'regular',
    },
    invertedSidebar: INVERTED_DEFAULT,
  },
  {
    id: 'precision',
    nameKey: 'themeStudio.pack.precision.name',
    descriptionKey: 'themeStudio.pack.precision.desc',
    traitsKeys: ['themeStudio.pack.precision.trait1', 'themeStudio.pack.precision.trait2'],
    axes: {
      preset: 'zinc',
      radius: 'compact',
      shadow: 'flat',
      border: 'crisp',
      font: 'mono',
      density: 'compact',
      sidebar: 'canvas',
      iconStroke: 'thin',
    },
    invertedSidebar: INVERTED_ZINC,
  },
  {
    id: 'editorial',
    nameKey: 'themeStudio.pack.editorial.name',
    descriptionKey: 'themeStudio.pack.editorial.desc',
    traitsKeys: ['themeStudio.pack.editorial.trait1', 'themeStudio.pack.editorial.trait2'],
    axes: {
      preset: 'amber',
      radius: 'sharp',
      shadow: 'flat',
      border: 'crisp',
      font: 'editorial',
      density: 'spacious',
      sidebar: 'canvas',
      iconStroke: 'thin',
    },
    invertedSidebar: INVERTED_AMBER,
  },
  {
    id: 'forest',
    nameKey: 'themeStudio.pack.forest.name',
    descriptionKey: 'themeStudio.pack.forest.desc',
    traitsKeys: ['themeStudio.pack.forest.trait1', 'themeStudio.pack.forest.trait2'],
    axes: {
      preset: 'emerald',
      radius: 'default',
      shadow: 'elevated',
      border: 'subtle',
      font: 'instrument',
      density: 'comfortable',
      sidebar: 'inverted',
      iconStroke: 'regular',
    },
    invertedSidebar: INVERTED_EMERALD,
  },
  {
    id: 'brutal',
    nameKey: 'themeStudio.pack.brutal.name',
    descriptionKey: 'themeStudio.pack.brutal.desc',
    traitsKeys: ['themeStudio.pack.brutal.trait1', 'themeStudio.pack.brutal.trait2'],
    axes: {
      preset: 'rose',
      radius: 'sharp',
      shadow: 'brutal',
      border: 'strong',
      font: 'mono',
      density: 'comfortable',
      sidebar: 'tinted',
      iconStroke: 'bold',
    },
    invertedSidebar: INVERTED_ROSE,
  },
  {
    id: 'soft',
    nameKey: 'themeStudio.pack.soft.name',
    descriptionKey: 'themeStudio.pack.soft.desc',
    traitsKeys: ['themeStudio.pack.soft.trait1', 'themeStudio.pack.soft.trait2'],
    axes: {
      preset: 'default',
      radius: 'pill',
      shadow: 'elevated',
      border: 'subtle',
      font: 'instrument',
      density: 'spacious',
      sidebar: 'tinted',
      iconStroke: 'regular',
    },
    invertedSidebar: INVERTED_DEFAULT,
  },
] as const;

const STORAGE_KEY = 'vue-shell:theme';
const STORAGE_PRESET_KEY = 'vue-shell:theme-preset';
const STORAGE_RADIUS_KEY = 'vue-shell:theme-radius';
const STORAGE_SHADOW_KEY = 'vue-shell:theme-shadow';
const STORAGE_BORDER_KEY = 'vue-shell:theme-border';
const STORAGE_FONT_KEY = 'vue-shell:theme-font';
const STORAGE_DENSITY_KEY = 'vue-shell:theme-density';
const STORAGE_SIDEBAR_KEY = 'vue-shell:theme-sidebar';
const STORAGE_ICON_STROKE_KEY = 'vue-shell:theme-icon-stroke';

/** Axis values applied when nothing is stored and no server choice exists. */
const DEFAULT_AXES: ThemeAxes = {
  preset: 'default',
  radius: 'default',
  shadow: 'subtle',
  border: 'subtle',
  font: 'instrument',
  density: 'comfortable',
  sidebar: 'tinted',
  iconStroke: 'regular',
};

/**
 * Shared with the standalone landing template (`templates/landing`), which
 * persists its scheme under this key. When the shell is mounted inside the
 * landing page (`<html data-lp-theme>`) both surfaces stay in sync.
 */
const LP_SCHEME_STORAGE_KEY = 'lrk-landing:scheme';

const preference = ref<ThemePreference>('system');
const presetState = ref<ThemePreset>(DEFAULT_AXES.preset);
const radiusState = ref<ThemeRadius>(DEFAULT_AXES.radius);
const shadowState = ref<ThemeShadow>(DEFAULT_AXES.shadow);
const borderState = ref<ThemeBorder>(DEFAULT_AXES.border);
const fontState = ref<ThemeFont>(DEFAULT_AXES.font);
const densityState = ref<ThemeDensity>(DEFAULT_AXES.density);
const sidebarState = ref<ThemeSidebar>(DEFAULT_AXES.sidebar);
const iconStrokeState = ref<ThemeIconStroke>(DEFAULT_AXES.iconStroke);
const systemPrefersDark = ref(false);
let mediaQuery: MediaQueryList | null = null;
let initialized = false;

function isThemePreference(value: string | null | undefined): value is ThemePreference {
  return value === 'light' || value === 'dark' || value === 'system';
}

export function isThemePreset(value: string | null | undefined): value is ThemePreset {
  return (
    value === 'default' ||
    value === 'zinc' ||
    value === 'emerald' ||
    value === 'amber' ||
    value === 'rose'
  );
}

export function isThemeStyle(value: string | null | undefined): value is ThemeStyle {
  return (
    value === 'default' ||
    value === 'precision' ||
    value === 'editorial' ||
    value === 'forest' ||
    value === 'brutal' ||
    value === 'soft'
  );
}

export function isThemeRadius(value: string | null | undefined): value is ThemeRadius {
  return (
    value === 'sharp' || value === 'compact' || value === 'default' || value === 'soft'
    || value === 'pill'
  );
}

export function isThemeShadow(value: string | null | undefined): value is ThemeShadow {
  return value === 'flat' || value === 'subtle' || value === 'elevated' || value === 'brutal';
}

export function isThemeBorder(value: string | null | undefined): value is ThemeBorder {
  return value === 'subtle' || value === 'crisp' || value === 'strong';
}

export function isThemeFont(value: string | null | undefined): value is ThemeFont {
  return value === 'instrument' || value === 'editorial' || value === 'system' || value === 'mono';
}

export function isThemeDensity(value: string | null | undefined): value is ThemeDensity {
  return value === 'compact' || value === 'comfortable' || value === 'spacious';
}

export function isThemeSidebar(value: string | null | undefined): value is ThemeSidebar {
  return value === 'tinted' || value === 'canvas' || value === 'inverted';
}

export function isThemeIconStroke(value: string | null | undefined): value is ThemeIconStroke {
  return value === 'thin' || value === 'regular' || value === 'bold';
}

function hasStorage(): boolean {
  return typeof window !== 'undefined' && typeof window.localStorage !== 'undefined';
}

function readStored<T extends string>(
  key: string,
  guard: (value: string | null | undefined) => value is T,
): T | null {
  if (!hasStorage()) {
    return null;
  }
  try {
    const stored = window.localStorage.getItem(key);
    return guard(stored) ? stored : null;
  } catch {
    return null;
  }
}

/**
 * The landing page is the only surface that opts into the `data-lp-theme`
 * attribute; elsewhere the shell owns the scheme outright.
 */
function isLandingEnabled(): boolean {
  if (typeof document === 'undefined') {
    return false;
  }
  return document.documentElement.hasAttribute('data-lp-theme');
}

/**
 * Scheme the embedding landing page declares, used only while the visitor has
 * no explicit local choice of their own.
 */
function readDefaultScheme(): ThemePreference {
  if (!isLandingEnabled() || typeof document === 'undefined') {
    return 'system';
  }
  const attr = document.documentElement.getAttribute('data-default-scheme');
  return isThemePreference(attr) ? attr : 'system';
}

function readStoredPreference(): ThemePreference {
  const fallback = readDefaultScheme();
  if (!hasStorage()) {
    return fallback;
  }
  try {
    if (isLandingEnabled()) {
      const shared = window.localStorage.getItem(LP_SCHEME_STORAGE_KEY);
      if (isThemePreference(shared)) {
        return shared;
      }
    }
    const stored = window.localStorage.getItem(STORAGE_KEY);
    return isThemePreference(stored) ? stored : fallback;
  } catch {
    return fallback;
  }
}

function writeStored(key: string, value: string): void {
  if (!hasStorage()) {
    return;
  }
  try {
    window.localStorage.setItem(key, value);
  } catch {
    // Storage can be blocked (private mode, quota); the in-memory choice still applies.
  }
}

function writeStoredPreference(value: ThemePreference): void {
  writeStored(STORAGE_KEY, value);
  if (isLandingEnabled()) {
    writeStored(LP_SCHEME_STORAGE_KEY, value);
  }
}

/** Whether an explicit, valid theme choice exists in localStorage. */
export function hasStoredTheme(): boolean {
  if (readStored(STORAGE_KEY, isThemePreference) !== null) {
    return true;
  }
  return isLandingEnabled() && readStored(LP_SCHEME_STORAGE_KEY, isThemePreference) !== null;
}

/** Whether an explicit, valid preset choice exists in localStorage. */
export function hasStoredPreset(): boolean {
  return readStored(STORAGE_PRESET_KEY, isThemePreset) !== null;
}

function resolveActiveTheme(): 'light' | 'dark' {
  if (preference.value === 'system') {
    return systemPrefersDark.value ? 'dark' : 'light';
  }
  return preference.value;
}

function syncThemeColorMeta(): void {
  if (typeof document === 'undefined') {
    return;
  }
  const presetMeta =
    THEME_PRESETS.find((entry) => entry.id === presetState.value) ?? DEFAULT_THEME_PRESET;
  const color = presetMeta[resolveActiveTheme()].background;
  document.documentElement.style.backgroundColor = color;

  const head = document.head;
  if (!head) {
    return;
  }
  const metas = Array.from(head.querySelectorAll('meta[name="theme-color"]'));
  const primary = metas[0] ?? document.createElement('meta');
  primary.setAttribute('name', 'theme-color');
  primary.setAttribute('content', color);
  primary.removeAttribute('media');
  if (!primary.parentNode) {
    head.appendChild(primary);
  }
  for (let i = 1; i < metas.length; i += 1) {
    metas[i]?.remove();
  }
}

function applyThemeToDocument(): void {
  if (typeof document === 'undefined') {
    return;
  }
  const root = document.documentElement;
  const resolved = resolveActiveTheme();
  root.classList.toggle('dark', resolved === 'dark');
  root.classList.toggle('light', resolved === 'light');
  root.style.colorScheme = resolved;
  syncThemeColorMeta();
}

function applyPresetToDocument(): void {
  if (typeof document === 'undefined') {
    return;
  }
  document.documentElement.dataset.theme = presetState.value;
  syncThemeColorMeta();
}

function applyStyleAxesToDocument(): void {
  if (typeof document === 'undefined') {
    return;
  }
  const dataset = document.documentElement.dataset;
  dataset.radius = radiusState.value;
  dataset.shadow = shadowState.value;
  dataset.border = borderState.value;
  dataset.font = fontState.value;
  dataset.density = densityState.value;
  dataset.sidebar = sidebarState.value;
  // `dataset.iconStroke` writes `data-icon-stroke`.
  dataset.iconStroke = iconStrokeState.value;
}

/**
 * Read the stored preferences, sync `.dark`/`.light` plus every `data-*` axis
 * on `<html>`, and follow system changes while the preference is `system`.
 * Safe to call repeatedly.
 */
export function initTheme(): void {
  if (initialized || typeof window === 'undefined') {
    return;
  }
  initialized = true;
  preference.value = readStoredPreference();
  presetState.value = readStored(STORAGE_PRESET_KEY, isThemePreset) ?? DEFAULT_AXES.preset;
  radiusState.value = readStored(STORAGE_RADIUS_KEY, isThemeRadius) ?? DEFAULT_AXES.radius;
  shadowState.value = readStored(STORAGE_SHADOW_KEY, isThemeShadow) ?? DEFAULT_AXES.shadow;
  borderState.value = readStored(STORAGE_BORDER_KEY, isThemeBorder) ?? DEFAULT_AXES.border;
  fontState.value = readStored(STORAGE_FONT_KEY, isThemeFont) ?? DEFAULT_AXES.font;
  densityState.value = readStored(STORAGE_DENSITY_KEY, isThemeDensity) ?? DEFAULT_AXES.density;
  sidebarState.value = readStored(STORAGE_SIDEBAR_KEY, isThemeSidebar) ?? DEFAULT_AXES.sidebar;
  iconStrokeState.value =
    readStored(STORAGE_ICON_STROKE_KEY, isThemeIconStroke) ?? DEFAULT_AXES.iconStroke;
  mediaQuery =
    typeof window.matchMedia === 'function'
      ? window.matchMedia('(prefers-color-scheme: dark)')
      : null;
  systemPrefersDark.value = mediaQuery?.matches ?? false;
  mediaQuery?.addEventListener('change', (event: MediaQueryListEvent) => {
    systemPrefersDark.value = event.matches;
    applyThemeToDocument();
  });
  applyThemeToDocument();
  applyPresetToDocument();
  applyStyleAxesToDocument();
}

function hydrateAxis<T extends string>(
  key: string,
  guard: (value: string | null | undefined) => value is T,
  explicit: T | null | undefined,
  fallback: T | undefined,
  target: Ref<T>,
): boolean {
  if (readStored(key, guard) !== null) {
    return false;
  }
  const next = explicit && guard(explicit) ? explicit : fallback;
  if (!next) {
    return false;
  }
  target.value = next;
  return true;
}

/**
 * Apply server-session theme values only when the visitor has no explicit
 * local choice stored. This keeps a quick choice in localStorage from being
 * overwritten by a stale session prop on mount.
 *
 * The optional third argument carries the Theme Studio axes; `style` names the
 * pack, whose axes act as the fallback for anything neither stored locally nor
 * explicitly supplied.
 */
export function hydrateThemeFromServer(
  serverTheme?: ThemePreference | null,
  serverPreset?: ThemePreset | null,
  serverAxes?: ServerThemeAxes | null,
): void {
  if (!initialized) {
    initTheme();
  }
  if (serverTheme && isThemePreference(serverTheme) && !hasStoredTheme()) {
    preference.value = serverTheme;
    applyThemeToDocument();
  }

  const pack =
    serverAxes?.style && isThemeStyle(serverAxes.style)
      ? THEME_STYLE_PACKS.find((entry) => entry.id === serverAxes.style)
      : undefined;

  if (readStored(STORAGE_PRESET_KEY, isThemePreset) === null) {
    const explicit = serverPreset && isThemePreset(serverPreset) ? serverPreset : null;
    const next = explicit ?? pack?.axes.preset;
    if (next) {
      presetState.value = next;
      applyPresetToDocument();
    }
  }

  let touched = false;
  touched =
    hydrateAxis(
      STORAGE_RADIUS_KEY,
      isThemeRadius,
      serverAxes?.radius,
      pack?.axes.radius,
      radiusState,
    ) || touched;
  touched =
    hydrateAxis(
      STORAGE_SHADOW_KEY,
      isThemeShadow,
      serverAxes?.shadow,
      pack?.axes.shadow,
      shadowState,
    ) || touched;
  touched =
    hydrateAxis(
      STORAGE_BORDER_KEY,
      isThemeBorder,
      serverAxes?.border,
      pack?.axes.border,
      borderState,
    ) || touched;
  touched =
    hydrateAxis(
      STORAGE_FONT_KEY,
      isThemeFont,
      serverAxes?.font,
      pack?.axes.font,
      fontState,
    ) || touched;
  touched =
    hydrateAxis(
      STORAGE_DENSITY_KEY,
      isThemeDensity,
      serverAxes?.density,
      pack?.axes.density,
      densityState,
    ) || touched;
  touched =
    hydrateAxis(
      STORAGE_SIDEBAR_KEY,
      isThemeSidebar,
      serverAxes?.sidebar,
      pack?.axes.sidebar,
      sidebarState,
    ) || touched;
  touched =
    hydrateAxis(
      STORAGE_ICON_STROKE_KEY,
      isThemeIconStroke,
      serverAxes?.iconStroke,
      pack?.axes.iconStroke,
      iconStrokeState,
    ) || touched;

  if (touched) {
    applyStyleAxesToDocument();
  }
}

/** Persist and apply a light/dark/system preference. */
export function setTheme(next: ThemePreference): void {
  preference.value = next;
  writeStoredPreference(next);
  applyThemeToDocument();
}

/** Persist and apply a curated color-theme preset. */
export function setPreset(next: ThemePreset): void {
  presetState.value = next;
  writeStored(STORAGE_PRESET_KEY, next);
  applyPresetToDocument();
}

export function setRadius(next: ThemeRadius): void {
  radiusState.value = next;
  writeStored(STORAGE_RADIUS_KEY, next);
  applyStyleAxesToDocument();
}

export function setShadow(next: ThemeShadow): void {
  shadowState.value = next;
  writeStored(STORAGE_SHADOW_KEY, next);
  applyStyleAxesToDocument();
}

export function setBorder(next: ThemeBorder): void {
  borderState.value = next;
  writeStored(STORAGE_BORDER_KEY, next);
  applyStyleAxesToDocument();
}

export function setFont(next: ThemeFont): void {
  fontState.value = next;
  writeStored(STORAGE_FONT_KEY, next);
  applyStyleAxesToDocument();
}

export function setDensity(next: ThemeDensity): void {
  densityState.value = next;
  writeStored(STORAGE_DENSITY_KEY, next);
  applyStyleAxesToDocument();
}

export function setSidebar(next: ThemeSidebar): void {
  sidebarState.value = next;
  writeStored(STORAGE_SIDEBAR_KEY, next);
  applyStyleAxesToDocument();
}

export function setIconStroke(next: ThemeIconStroke): void {
  iconStrokeState.value = next;
  writeStored(STORAGE_ICON_STROKE_KEY, next);
  applyStyleAxesToDocument();
}

/** Flip between light and dark based on the currently resolved theme. */
export function toggleTheme(): void {
  setTheme(resolveActiveTheme() === 'dark' ? 'light' : 'dark');
}

function axesOfPack(pack: ThemeStylePackMeta): ThemeAxes {
  return pack.axes;
}

function currentAxes(): ThemeAxes {
  return {
    preset: presetState.value,
    radius: radiusState.value,
    shadow: shadowState.value,
    border: borderState.value,
    font: fontState.value,
    density: densityState.value,
    sidebar: sidebarState.value,
    iconStroke: iconStrokeState.value,
  };
}

function matchesAxes(current: ThemeAxes, target: ThemeAxes): boolean {
  return (
    current.preset === target.preset &&
    current.radius === target.radius &&
    current.shadow === target.shadow &&
    current.border === target.border &&
    current.font === target.font &&
    current.density === target.density &&
    current.sidebar === target.sidebar &&
    current.iconStroke === target.iconStroke
  );
}

/** Apply every axis of a curated style pack in one step. */
export function applyStylePack(id: ThemeStyle): void {
  const pack = THEME_STYLE_PACKS.find((entry) => entry.id === id);
  if (!pack) {
    return;
  }
  const axes = axesOfPack(pack);
  presetState.value = axes.preset;
  radiusState.value = axes.radius;
  shadowState.value = axes.shadow;
  borderState.value = axes.border;
  fontState.value = axes.font;
  densityState.value = axes.density;
  sidebarState.value = axes.sidebar;
  iconStrokeState.value = axes.iconStroke;
  writeStored(STORAGE_PRESET_KEY, axes.preset);
  writeStored(STORAGE_RADIUS_KEY, axes.radius);
  writeStored(STORAGE_SHADOW_KEY, axes.shadow);
  writeStored(STORAGE_BORDER_KEY, axes.border);
  writeStored(STORAGE_FONT_KEY, axes.font);
  writeStored(STORAGE_DENSITY_KEY, axes.density);
  writeStored(STORAGE_SIDEBAR_KEY, axes.sidebar);
  writeStored(STORAGE_ICON_STROKE_KEY, axes.iconStroke);
  applyPresetToDocument();
  applyStyleAxesToDocument();
}

/**
 * Return every style axis to the `default` pack while leaving the
 * light/dark/system preference untouched.
 */
export function resetThemeDefaults(): void {
  applyStylePack('default');
}

/** Reactive access to the theme preference, preset and style axes. */
export function useTheme() {
  if (!initialized) {
    initTheme();
  }
  const theme = computed<ThemePreference>(() => preference.value);
  const preset = computed<ThemePreset>(() => presetState.value);
  const resolvedTheme = computed<'light' | 'dark'>(() => {
    if (preference.value === 'system') {
      return systemPrefersDark.value ? 'dark' : 'light';
    }
    return preference.value;
  });
  const activePresetMeta = computed<ThemePresetMeta>(
    () => THEME_PRESETS.find((entry) => entry.id === presetState.value) ?? DEFAULT_THEME_PRESET,
  );
  const isSystem = computed(() => preference.value === 'system');
  const radius = computed<ThemeRadius>(() => radiusState.value);
  const shadow = computed<ThemeShadow>(() => shadowState.value);
  const border = computed<ThemeBorder>(() => borderState.value);
  const font = computed<ThemeFont>(() => fontState.value);
  const density = computed<ThemeDensity>(() => densityState.value);
  const sidebar = computed<ThemeSidebar>(() => sidebarState.value);
  const iconStroke = computed<ThemeIconStroke>(() => iconStrokeState.value);
  const stylePack = computed<ThemeStyle | null>(() => {
    const current = currentAxes();
    const match = THEME_STYLE_PACKS.find((entry) => matchesAxes(current, entry.axes));
    return match ? match.id : null;
  });
  const isDefaultStyle = computed<boolean>(() => stylePack.value === 'default');
  return {
    theme,
    preset,
    resolvedTheme,
    activePresetMeta,
    isSystem,
    presets: THEME_PRESETS,
    radius,
    shadow,
    border,
    font,
    density,
    sidebar,
    iconStroke,
    stylePack,
    stylePacks: THEME_STYLE_PACKS,
    isDefaultStyle,
    setTheme,
    setPreset,
    setRadius,
    setShadow,
    setBorder,
    setFont,
    setDensity,
    setSidebar,
    setIconStroke,
    applyStylePack,
    resetThemeDefaults,
    toggleTheme,
    initTheme,
  };
}
