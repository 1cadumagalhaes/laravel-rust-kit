import { computed, ref } from 'vue';
import { useShell } from '@/composables/useShell';
import {
  formatDate as formatDateValue,
  formatMoney as formatMoneyValue,
  formatNumber as formatNumberValue,
  isRtlLocale,
  translate,
} from '@/lib/i18n';
import type { LocaleDto, Money } from '@/types/generated';

const LOCALE_OVERRIDE_STORAGE_KEY = 'lrk-locale-override';

const DEFAULT_LOCALE_DTO: LocaleDto = {
  locale: 'en',
  fallbackLocale: 'en',
  timezone: 'UTC',
  availableLocales: ['en', 'pt-BR'],
};

const localeOverride = ref<string | null>(null);
let localeOverrideSeeded = false;

function applyDocumentLocale(tag: string): void {
  if (typeof document === 'undefined') {
    return;
  }
  document.documentElement.lang = tag;
  document.documentElement.dir = isRtlLocale(tag) ? 'rtl' : 'ltr';
}

function ensureLocaleOverrideSeeded(): void {
  if (localeOverrideSeeded || typeof window === 'undefined') {
    return;
  }
  localeOverrideSeeded = true;
  try {
    const stored = window.localStorage.getItem(LOCALE_OVERRIDE_STORAGE_KEY)?.trim() ?? '';
    if (stored !== '') {
      localeOverride.value = stored;
      applyDocumentLocale(stored);
    }
  } catch {
    /* Storage may be unavailable in restricted browser contexts. */
  }
}

/**
 * Translation and formatting bound to the shell's resolved locale contract
 * (`locale`, `fallbackLocale` and `timezone`), with an optional client-side
 * override persisted in `localStorage`.
 */
export function useI18n() {
  ensureLocaleOverrideSeeded();
  const { shell } = useShell();

  const locale = computed<LocaleDto>(() => {
    const base = shell.value.locale ?? DEFAULT_LOCALE_DTO;
    const active = localeOverride.value ?? base.locale;
    return active === base.locale ? base : { ...base, locale: active };
  });

  function setLocaleOverride(tag: string): void {
    const trimmed = tag.trim();
    if (trimmed === '') {
      return;
    }
    localeOverride.value = trimmed;
    if (typeof window !== 'undefined') {
      try {
        window.localStorage.setItem(LOCALE_OVERRIDE_STORAGE_KEY, trimmed);
      } catch {
        /* Storage may be unavailable in restricted browser contexts. */
      }
    }
    applyDocumentLocale(trimmed);
  }

  function t(key: string, params?: Record<string, string | number>): string {
    return translate(locale.value, key, params);
  }

  function formatDate(
    iso: string | null | undefined,
    options?: Intl.DateTimeFormatOptions,
  ): string {
    return formatDateValue(iso, locale.value, options);
  }

  function formatNumber(value: number, options?: Intl.NumberFormatOptions): string {
    return formatNumberValue(value, locale.value, options);
  }

  function formatMoney(money: Money, options?: Intl.NumberFormatOptions): string {
    return formatMoneyValue(money, locale.value, options);
  }

  return { locale, t, formatDate, formatNumber, formatMoney, setLocaleOverride };
}
