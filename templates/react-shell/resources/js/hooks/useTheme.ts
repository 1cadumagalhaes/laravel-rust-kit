import { useEffect, useSyncExternalStore } from 'react';
import type { ThemePreference, ThemePreset } from '@/types/pages';

export type { ThemePreference, ThemePreset } from '@/types/pages';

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

const STORAGE_KEY = 'react-shell:theme';
const STORAGE_PRESET_KEY = 'react-shell:theme-preset';
const LP_SCHEME_STORAGE_KEY = 'lrk-landing:scheme';

interface ThemeSnapshot {
  theme: ThemePreference;
  preset: ThemePreset;
  systemPrefersDark: boolean;
}

let snapshot: ThemeSnapshot = {
  theme: 'system',
  preset: 'default',
  systemPrefersDark: false,
};
const listeners = new Set<() => void>();
let mediaQuery: MediaQueryList | null = null;
let initialized = false;

function subscribe(listener: () => void): () => void {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}

function getSnapshot(): ThemeSnapshot {
  return snapshot;
}

function emit(): void {
  for (const listener of listeners) {
    listener();
  }
}

function updateSnapshot(patch: Partial<ThemeSnapshot>): void {
  const next: ThemeSnapshot = { ...snapshot, ...patch };
  if (
    next.theme === snapshot.theme &&
    next.preset === snapshot.preset &&
    next.systemPrefersDark === snapshot.systemPrefersDark
  ) {
    return;
  }
  snapshot = next;
  emit();
}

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

function hasStorage(): boolean {
  return typeof window !== 'undefined' && typeof window.localStorage !== 'undefined';
}

function isLandingEnabled(): boolean {
  if (typeof document === 'undefined') {
    return false;
  }
  const root = document.documentElement;
  return root.hasAttribute('data-lp-theme') || root.hasAttribute('data-default-scheme');
}

function readDefaultScheme(): ThemePreference {
  if (typeof document === 'undefined') {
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

function writeStoredPreference(value: ThemePreference): void {
  if (!hasStorage()) {
    return;
  }
  try {
    if (isLandingEnabled()) {
      window.localStorage.setItem(LP_SCHEME_STORAGE_KEY, value);
    }
    window.localStorage.setItem(STORAGE_KEY, value);
  } catch {
    // Storage can be blocked (private mode, quota); the in-memory choice still applies.
  }
}

function readStoredPreset(): ThemePreset {
  if (!hasStorage()) {
    return 'default';
  }
  try {
    const stored = window.localStorage.getItem(STORAGE_PRESET_KEY);
    return isThemePreset(stored) ? stored : 'default';
  } catch {
    return 'default';
  }
}

function writeStoredPreset(value: ThemePreset): void {
  if (!hasStorage()) {
    return;
  }
  try {
    window.localStorage.setItem(STORAGE_PRESET_KEY, value);
  } catch {
    // Storage can be blocked (private mode, quota); the in-memory choice still applies.
  }
}

/** Whether an explicit, valid theme choice exists in localStorage. */
export function hasStoredTheme(): boolean {
  if (!hasStorage()) {
    return false;
  }
  try {
    if (
      isLandingEnabled() &&
      isThemePreference(window.localStorage.getItem(LP_SCHEME_STORAGE_KEY))
    ) {
      return true;
    }
    return isThemePreference(window.localStorage.getItem(STORAGE_KEY));
  } catch {
    return false;
  }
}

/** Whether an explicit, valid preset choice exists in localStorage. */
export function hasStoredPreset(): boolean {
  if (!hasStorage()) {
    return false;
  }
  try {
    return isThemePreset(window.localStorage.getItem(STORAGE_PRESET_KEY));
  } catch {
    return false;
  }
}

function resolveActiveTheme(): 'light' | 'dark' {
  if (snapshot.theme === 'system') {
    return snapshot.systemPrefersDark ? 'dark' : 'light';
  }
  return snapshot.theme;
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
}

function applyPresetToDocument(): void {
  if (typeof document === 'undefined') {
    return;
  }
  document.documentElement.dataset.theme = snapshot.preset;
}

/**
 * Read the stored preferences, sync `.dark`/`.light` and `data-theme` on
 * `<html>`, and follow system changes while the preference is `system`. Safe
 * to call repeatedly.
 */
export function initTheme(): void {
  if (initialized || typeof window === 'undefined') {
    return;
  }
  initialized = true;
  const initialTheme = readStoredPreference();
  const initialPreset = readStoredPreset();
  mediaQuery =
    typeof window.matchMedia === 'function'
      ? window.matchMedia('(prefers-color-scheme: dark)')
      : null;
  const initialSystemPrefersDark = mediaQuery?.matches ?? false;
  updateSnapshot({
    theme: initialTheme,
    preset: initialPreset,
    systemPrefersDark: initialSystemPrefersDark,
  });
  mediaQuery?.addEventListener('change', (event: MediaQueryListEvent) => {
    updateSnapshot({ systemPrefersDark: event.matches });
    applyThemeToDocument();
  });
  applyThemeToDocument();
  applyPresetToDocument();
}

/**
 * Apply server-session theme values only when the visitor has no explicit
 * local choice stored. This keeps a quick choice in localStorage from being
 * overwritten by a stale session prop on mount.
 */
export function hydrateThemeFromServer(
  serverTheme?: ThemePreference | null,
  serverPreset?: ThemePreset | null,
): void {
  if (!initialized) {
    initTheme();
  }
  if (serverTheme && isThemePreference(serverTheme) && !hasStoredTheme()) {
    updateSnapshot({ theme: serverTheme });
    applyThemeToDocument();
  }
  if (serverPreset && isThemePreset(serverPreset) && !hasStoredPreset()) {
    updateSnapshot({ preset: serverPreset });
    applyPresetToDocument();
  }
}

/** Persist and apply a light/dark/system preference. */
export function setTheme(next: ThemePreference): void {
  updateSnapshot({ theme: next });
  writeStoredPreference(next);
  applyThemeToDocument();
}

/** Persist and apply a curated color-theme preset. */
export function setPreset(next: ThemePreset): void {
  updateSnapshot({ preset: next });
  writeStoredPreset(next);
  applyPresetToDocument();
}

/** Flip between light and dark based on the currently resolved theme. */
export function toggleTheme(): void {
  setTheme(resolveActiveTheme() === 'dark' ? 'light' : 'dark');
}

/** Reactive access to the theme preference and preset shared across the shell. */
export function useTheme() {
  useEffect(() => {
    initTheme();
  }, []);
  const state = useSyncExternalStore(subscribe, getSnapshot, getSnapshot);
  const { theme, preset, systemPrefersDark } = state;
  const resolvedTheme: 'light' | 'dark' =
    theme === 'system' ? (systemPrefersDark ? 'dark' : 'light') : theme;
  const activePresetMeta: ThemePresetMeta =
    THEME_PRESETS.find((entry) => entry.id === preset) ?? DEFAULT_THEME_PRESET;
  const isSystem = theme === 'system';
  return {
    theme,
    preset,
    resolvedTheme,
    activePresetMeta,
    isSystem,
    presets: THEME_PRESETS,
    setTheme,
    setPreset,
    toggleTheme,
    initTheme,
  };
}
