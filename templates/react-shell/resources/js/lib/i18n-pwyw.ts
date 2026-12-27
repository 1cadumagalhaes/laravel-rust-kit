import { useCallback, useMemo } from 'react';
import { useShell } from '@/hooks/useShell';
import type { LocaleDto } from '@/types/generated';

/**
 * Self-contained English catalog for Pay What You Want (PWYW) billing UI.
 *
 * Kept separate from `lib/i18n.ts` so PWYW copy evolves independently.
 */
export const pwywEnMessages: Readonly<Record<string, string>> = {
  'billing.pwyw.badge': 'Pay what you want',
  'billing.pwyw.unlockedBadge': 'Unlocked',
  'billing.pwyw.suggestedFrom': 'Suggested · from {min}',
  'billing.pwyw.chooseAmountCta': 'Choose your price',
  'billing.pwyw.amountLabel': 'Your price',
  'billing.pwyw.amountRangeWithMax': 'Minimum {min} · maximum {max}.',
  'billing.pwyw.amountRangeNoMax': 'Minimum {min} · no maximum.',
  'billing.pwyw.presetGroupLabel': 'Suggested amounts',
  'billing.pwyw.presetFree': 'Free',
  'billing.pwyw.presetSuggested': 'Suggested',
  'billing.pwyw.validation.invalid': 'Enter a valid amount using digits and a decimal separator.',
  'billing.pwyw.validation.belowMin': 'Enter at least {min}.',
  'billing.pwyw.validation.aboveMax': 'Enter at most {max}.',
  'billing.pwyw.validation.belowFloor':
    'Paid amounts must be at least {floor} (or enter 0 for free access).',
  'billing.pwyw.freeCalloutTitle': 'Instant free access',
  'billing.pwyw.freeCalloutBody':
    'Your access will be unlocked immediately at no cost — no credit card or tax ID required.',
  'billing.pwyw.emailOptionalHint':
    'Optional for free access — defaults to your account e-mail.',
  'billing.pwyw.nameOptional': 'Name (optional)',
  'billing.pwyw.submitFree': 'Get free access (0)',
  'billing.pwyw.submitPaid': 'Pay {amount}',
  'billing.pwyw.successBannerTitle': 'Access unlocked for free',
  'billing.pwyw.successBannerDescription': '{plan} is now unlocked at no cost ({amount}).',
  'billing.pwyw.successBannerDescriptionNoPlan':
    'Your access is now unlocked at no cost ({amount}).',
  'billing.pwyw.successBannerPaymentsLink': 'View payments',
  'billing.pwyw.successBannerOverviewLink': 'Go to billing overview',
  'billing.pwyw.successBannerDismiss': 'Dismiss free access confirmation',
};

/**
 * Self-contained Brazilian Portuguese catalog for Pay What You Want (PWYW)
 * billing UI.
 */
export const pwywPtBrMessages: Readonly<Record<string, string>> = {
  'billing.pwyw.badge': 'Pague quanto quiser',
  'billing.pwyw.unlockedBadge': 'Desbloqueado',
  'billing.pwyw.suggestedFrom': 'Sugerido · a partir de {min}',
  'billing.pwyw.chooseAmountCta': 'Escolher valor',
  'billing.pwyw.amountLabel': 'Seu valor',
  'billing.pwyw.amountRangeWithMax': 'Mínimo {min} · máximo {max}.',
  'billing.pwyw.amountRangeNoMax': 'Mínimo {min} · sem limite máximo.',
  'billing.pwyw.presetGroupLabel': 'Valores sugeridos',
  'billing.pwyw.presetFree': 'Grátis',
  'billing.pwyw.presetSuggested': 'Sugerido',
  'billing.pwyw.validation.invalid':
    'Informe um valor válido usando dígitos e separador decimal.',
  'billing.pwyw.validation.belowMin': 'Informe pelo menos {min}.',
  'billing.pwyw.validation.aboveMax': 'Informe no máximo {max}.',
  'billing.pwyw.validation.belowFloor':
    'Valores pagos devem ser de pelo menos {floor} (ou informe 0 para acesso gratuito).',
  'billing.pwyw.freeCalloutTitle': 'Acesso gratuito imediato',
  'billing.pwyw.freeCalloutBody':
    'Seu acesso será liberado na hora, sem custo — sem precisar de cartão ou CPF/CNPJ.',
  'billing.pwyw.emailOptionalHint':
    'Opcional para acesso gratuito — usa o e-mail da sua conta por padrão.',
  'billing.pwyw.nameOptional': 'Nome (opcional)',
  'billing.pwyw.submitFree': 'Liberar acesso gratuito (0)',
  'billing.pwyw.submitPaid': 'Pagar {amount}',
  'billing.pwyw.successBannerTitle': 'Acesso gratuito liberado',
  'billing.pwyw.successBannerDescription': '{plan} já está desbloqueado sem custo ({amount}).',
  'billing.pwyw.successBannerDescriptionNoPlan':
    'Seu acesso já está desbloqueado sem custo ({amount}).',
  'billing.pwyw.successBannerPaymentsLink': 'Ver pagamentos',
  'billing.pwyw.successBannerOverviewLink': 'Ir para visão geral de cobrança',
  'billing.pwyw.successBannerDismiss': 'Dispensar confirmação de acesso gratuito',
};

function normalizeLocaleTag(locale: string): string {
  return locale.trim().replace(/_/g, '-').toLowerCase();
}

function primarySubtag(tag: string): string {
  return tag.split('-')[0] ?? tag;
}

function lookupPwywMessage(locale: string, key: string): string | undefined {
  const tag = normalizeLocaleTag(locale);
  if (tag === '') {
    return undefined;
  }
  if (tag === 'pt-br' || tag === 'pt') {
    return pwywPtBrMessages[key];
  }
  if (tag === 'en') {
    return pwywEnMessages[key];
  }
  const base = primarySubtag(tag);
  if (base === 'pt') {
    return pwywPtBrMessages[key];
  }
  if (base === 'en') {
    return pwywEnMessages[key];
  }
  return undefined;
}

function interpolate(template: string, params?: Record<string, string | number>): string {
  if (!params) {
    return template;
  }
  return template.replace(/\{(\w+)\}/g, (match, token: string) => {
    const value = params[token];
    return value === undefined ? match : String(value);
  });
}

/**
 * Translate a PWYW `key` for `localeDto`, falling back to its fallback locale,
 * then `en`, and finally to the key itself. `{name}` placeholders are filled
 * from `params`.
 */
export function translatePwyw(
  localeDto: Pick<LocaleDto, 'locale' | 'fallbackLocale'>,
  key: string,
  params?: Record<string, string | number>,
): string {
  const template =
    lookupPwywMessage(localeDto.locale, key) ??
    lookupPwywMessage(localeDto.fallbackLocale, key) ??
    pwywEnMessages[key] ??
    key;
  return interpolate(template, params);
}

/**
 * Translation helper bound to the shell's resolved locale contract.
 */
export function usePwywI18n() {
  const { shell } = useShell();
  const locale: LocaleDto = shell.locale;

  const tPwyw = useCallback(
    (key: string, params?: Record<string, string | number>): string =>
      translatePwyw(locale, key, params),
    [locale],
  );

  return useMemo(() => ({ tPwyw }), [tPwyw]);
}
