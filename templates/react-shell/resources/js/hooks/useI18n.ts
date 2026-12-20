import { useCallback, useMemo } from 'react';
import { useShell } from '@/hooks/useShell';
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
  const locale: LocaleDto = shell.locale;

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

  return useMemo(
    () => ({ locale, t, formatDate, formatNumber, formatMoney }),
    [locale, t, formatDate, formatNumber, formatMoney],
  );
}
