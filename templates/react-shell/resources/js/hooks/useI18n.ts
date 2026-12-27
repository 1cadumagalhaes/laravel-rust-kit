import { useCallback, useEffect, useMemo, useSyncExternalStore } from 'react';
import { router } from '@inertiajs/react';
import { useShell } from '@/hooks/useShell';
import {
  formatDate as formatDateValue,
  formatMoney as formatMoneyValue,
  formatNumber as formatNumberValue,
  isRtlLocale,
  translate,
} from '@/lib/i18n';
import type { LocaleDto, Money } from '@/types/generated';

const LOCALE_STORAGE_KEY = 'lrk-locale';

const localeListeners = new Set<() => void>();
let localeOverrideInitialized = false;
let cachedLocaleOverride: string | null = null;

function readStoredLocaleOverride(): string | null {
  if (typeof window === 'undefined' || typeof window.localStorage === 'undefined') {
    return null;
  }
  try {
    const raw = window.localStorage.getItem(LOCALE_STORAGE_KEY);
    if (typeof raw !== 'string') {
      return null;
    }
    const trimmed = raw.trim();
    return trimmed === '' ? null : trimmed;
  } catch {
    return null;
  }
}

function subscribeLocaleOverride(listener: () => void): () => void {
  localeListeners.add(listener);
  return () => {
    localeListeners.delete(listener);
  };
}

function getLocaleOverrideSnapshot(): string | null {
  if (!localeOverrideInitialized && typeof window !== 'undefined') {
    localeOverrideInitialized = true;
    cachedLocaleOverride = readStoredLocaleOverride();
  }
  return cachedLocaleOverride;
}

function getServerLocaleOverrideSnapshot(): string | null {
  return null;
}

/**
 * Persist (or clear) a client-side locale override and notify every mounted
 * `useI18n()` consumer. Safe during SSR and when `localStorage` is unavailable.
 */
export function setClientLocaleOverride(nextLocale: string | null): void {
  const normalized = nextLocale === null ? null : nextLocale.trim() || null;
  localeOverrideInitialized = true;

  if (typeof window !== 'undefined' && typeof window.localStorage !== 'undefined') {
    try {
      if (normalized === null) {
        window.localStorage.removeItem(LOCALE_STORAGE_KEY);
      } else {
        window.localStorage.setItem(LOCALE_STORAGE_KEY, normalized);
      }
    } catch {
      /* Storage may be unavailable (private mode or quota); keep in-memory state. */
    }
  }

  if (cachedLocaleOverride === normalized) {
    return;
  }

  cachedLocaleOverride = normalized;
  for (const listener of localeListeners) {
    listener();
  }
}

/**
 * Translation and formatting bound to the shell's resolved locale contract
 * (`locale`, `fallbackLocale` and `timezone`), with reactive client-side
 * override support.
 */
export function useI18n() {
  const { shell } = useShell();
  const override = useSyncExternalStore(
    subscribeLocaleOverride,
    getLocaleOverrideSnapshot,
    getServerLocaleOverrideSnapshot,
  );

  const locale: LocaleDto = useMemo(
    () => (override !== null ? { ...shell.locale, locale: override } : shell.locale),
    [override, shell.locale],
  );

  useEffect(() => {
    if (override === null || typeof document === 'undefined') {
      return;
    }
    const root = document.documentElement;
    root.lang = locale.locale;
    root.dir = isRtlLocale(locale.locale) ? 'rtl' : 'ltr';
  }, [override, locale.locale]);

  const t = useCallback(
    (key: string, params?: Record<string, string | number>): string =>
      translate(locale, key, params),
    [locale],
  );

  const formatDate = useCallback(
    (iso: string | null | undefined, options?: Intl.DateTimeFormatOptions): string =>
      formatDateValue(iso, locale, options),
    [locale],
  );

  const formatNumber = useCallback(
    (value: number, options?: Intl.NumberFormatOptions): string =>
      formatNumberValue(value, locale, options),
    [locale],
  );

  const formatMoney = useCallback(
    (money: Money, options?: Intl.NumberFormatOptions): string =>
      formatMoneyValue(money, locale, options),
    [locale],
  );

  const setLocale = useCallback((nextLocale: string): void => {
    const trimmed = nextLocale.trim();
    if (trimmed === '') {
      return;
    }
    setClientLocaleOverride(trimmed);
    router.reload({
      headers: { 'Accept-Language': trimmed },
    });
  }, []);

  return useMemo(
    () => ({ locale, t, formatDate, formatNumber, formatMoney, setLocale }),
    [locale, t, formatDate, formatNumber, formatMoney, setLocale],
  );
}
