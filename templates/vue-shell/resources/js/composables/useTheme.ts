import { computed, ref } from 'vue';
import type { ThemePreference } from '@/types/pages';

export type { ThemePreference } from '@/types/pages';

const STORAGE_KEY = 'vue-shell:theme';

const preference = ref<ThemePreference>('system');
const systemPrefersDark = ref(false);
let mediaQuery: MediaQueryList | null = null;
let initialized = false;

function isThemePreference(value: string | null): value is ThemePreference {
  return value === 'light' || value === 'dark' || value === 'system';
}

function hasStorage(): boolean {
  return typeof window !== 'undefined' && typeof window.localStorage !== 'undefined';
}

function readStoredPreference(): ThemePreference {
  if (!hasStorage()) {
    return 'system';
  }
  try {
    const stored = window.localStorage.getItem(STORAGE_KEY);
    return isThemePreference(stored) ? stored : 'system';
  } catch {
    return 'system';
  }
}

function writeStoredPreference(value: ThemePreference): void {
  if (!hasStorage()) {
    return;
  }
  try {
    window.localStorage.setItem(STORAGE_KEY, value);
  } catch {
    // Storage can be blocked (private mode, quota); the in-memory choice still applies.
  }
}

function resolveActiveTheme(): 'light' | 'dark' {
  if (preference.value === 'system') {
    return systemPrefersDark.value ? 'dark' : 'light';
  }
  return preference.value;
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

/**
 * Read the stored preference, sync `.dark`/`.light` on `<html>`, and follow
 * system changes while the preference is `system`. Safe to call repeatedly.
 */
export function initTheme(): void {
  if (initialized || typeof window === 'undefined') {
    return;
  }
  initialized = true;
  preference.value = readStoredPreference();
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
}

/** Persist and apply a theme preference. */
export function setTheme(next: ThemePreference): void {
  preference.value = next;
  writeStoredPreference(next);
  applyThemeToDocument();
}

/** Flip between light and dark based on the currently resolved theme. */
export function toggleTheme(): void {
  setTheme(resolveActiveTheme() === 'dark' ? 'light' : 'dark');
}

/** Reactive access to the theme preference shared across the shell. */
export function useTheme() {
  if (!initialized) {
    initTheme();
  }
  const theme = computed<ThemePreference>(() => preference.value);
  const resolvedTheme = computed<'light' | 'dark'>(() => {
    if (preference.value === 'system') {
      return systemPrefersDark.value ? 'dark' : 'light';
    }
    return preference.value;
  });
  const isSystem = computed(() => preference.value === 'system');
  return {
    theme,
    resolvedTheme,
    isSystem,
    setTheme,
    toggleTheme,
    initTheme,
  };
}
