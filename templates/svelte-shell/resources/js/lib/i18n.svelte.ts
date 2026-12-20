import { useShell } from '@/lib/shell.svelte';
import {
  formatDate as formatDateValue,
  formatMoney as formatMoneyValue,
  formatNumber as formatNumberValue,
  translate,
} from '@/lib/i18n';
import type { LocaleDto, Money } from '@/types/generated';

/**
 * Translation and formatting bound to the shell's resolved locale contract
 * (`locale`, `fallbackLocale` and `timezone`).
 */
export function useI18n() {
  const shell = useShell();

  function readLocale(): LocaleDto {
    return shell.props.locale;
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
    t,
    formatDate,
    formatNumber,
    formatMoney,
  };
}
