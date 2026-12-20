import { computed } from 'vue';
import { useShell } from '@/composables/useShell';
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
  const { shell } = useShell();
  const locale = computed<LocaleDto>(() => shell.value.locale);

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

  return { locale, t, formatDate, formatNumber, formatMoney };
}
