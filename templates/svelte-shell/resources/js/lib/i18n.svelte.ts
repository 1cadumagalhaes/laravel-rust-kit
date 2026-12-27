import { useShell } from '@/lib/shell.svelte';
import {
  formatDate as formatDateValue,
  formatMoney as formatMoneyValue,
  formatNumber as formatNumberValue,
  translate,
} from '@/lib/i18n';
import type { LocaleDto, Money } from '@/types/generated';

let localeOverride = $state<string | null>(null);

/** Override the active UI locale tag in this tab (used by public pages). */
export function setLocaleOverride(next: string | null): void {
  const normalized = next?.trim() || null;
  localeOverride = normalized;
  if (normalized !== null && typeof document !== 'undefined') {
    document.documentElement.lang = normalized;
  }
}

/** Return the active client-side locale override, if any. */
export function getLocaleOverride(): string | null {
  return localeOverride;
}

/**
 * Translation and formatting bound to the shell's resolved locale contract
 * (`locale`, `fallbackLocale` and `timezone`).
 */
export function useI18n() {
  const shell = useShell();

  function readLocale(): LocaleDto {
    const base = shell.props.locale;
    return localeOverride ? { ...base, locale: localeOverride } : base;
  }

  function t(key: string, params?: Record<string, string | number>): string {
    return translate(readLocale(), key, params);
  }

  function formatDate(
    iso: string | null | undefined,
    options?: Intl.DateTimeFormatOptions,
  ): string {
    return formatDateValue(iso, readLocale(), options);
  }

  function formatNumber(value: number, options?: Intl.NumberFormatOptions): string {
    return formatNumberValue(value, readLocale(), options);
  }

  function formatMoney(money: Money, options?: Intl.NumberFormatOptions): string {
    return formatMoneyValue(money, readLocale(), options);
  }

  return {
    get locale(): LocaleDto {
      return readLocale();
    },
    get localeOverride(): string | null {
      return localeOverride;
    },
    setLocale: setLocaleOverride,
    t,
    formatDate,
    formatNumber,
    formatMoney,
  };
}
