import { useEffect, useMemo, useRef, useState, type FormEvent } from 'react';
import { Head, Link, router } from '@inertiajs/react';
import {
  Check,
  CheckCircle2,
  CircleAlert,
  Loader2,
  Lock,
  ShieldCheck,
  UserPlus,
} from 'lucide-react';
import { CheckoutAmountControl } from '@/components/checkout/CheckoutAmountControl';
import {
  CheckoutReceipt,
  type GrantStatusMeta,
  type PixReceiptOutcome,
} from '@/components/checkout/CheckoutReceipt';
import { CheckoutVitrine } from '@/components/checkout/CheckoutVitrine';
import {
  Alert,
  AlertDescription,
  AlertTitle,
  Badge,
  Button,
  Input,
  Label,
  Select,
  Separator,
  type SelectOption,
} from '@/components/ui';
import { useI18n } from '@/hooks/useI18n';
import { useShell } from '@/hooks/useShell';
import PublicLayout from '@/layouts/PublicLayout';
import { minorUnitExponent } from '@/lib/i18n';
import { trackEvent } from '@/lib/telemetry';
import { cn } from '@/lib/utils';
import { isValidEmail } from '@/lib/validation';
import { csrfHeaders, extractErrorMessage } from '@/lib/webauthn';
import type {
  BillingProviderId,
  PaymentMethodKindDto,
  PlanPriceDto,
  ProviderCapabilities,
  ProviderCapabilityDto,
  PublicCheckoutPageProps,
  PublicCheckoutPlanDto,
} from '@/types/billing';

const MAX_GUEST_NAME_LENGTH = 120;
const BRL_MIN_PAID_MINOR = 100;
const DEFAULT_MIN_PAID_MINOR = 50;

const primaryLinkClass =
  'inline-flex min-h-11 items-center justify-center gap-2 rounded-lg bg-primary px-4 py-2 text-sm font-medium text-primary-foreground transition-colors hover:bg-primary/90 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background sm:min-h-10';
const outlineLinkClass =
  'inline-flex min-h-11 items-center justify-center gap-2 rounded-lg border border-input bg-background px-4 py-2 text-sm font-medium text-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background sm:min-h-10';

function hasControlChars(value: string): boolean {
  for (let i = 0; i < value.length; i += 1) {
    const code = value.charCodeAt(i);
    if (code <= 0x1f || code === 0x7f) {
      return true;
    }
  }
  return false;
}

function isSafeLocalPath(raw: unknown): raw is string {
  if (typeof raw !== 'string') {
    return false;
  }
  const trimmed = raw.trim();
  return (
    trimmed !== '' &&
    trimmed.startsWith('/') &&
    !trimmed.startsWith('//') &&
    !trimmed.includes('\\') &&
    !hasControlChars(trimmed)
  );
}

function isSafeExternalOrLocalUrl(raw: unknown): raw is string {
  if (typeof raw !== 'string') {
    return false;
  }
  const trimmed = raw.trim();
  if (trimmed === '' || trimmed.includes('\\') || hasControlChars(trimmed)) {
    return false;
  }
  if (trimmed.startsWith('/')) {
    return isSafeLocalPath(trimmed);
  }
  try {
    const parsed = new URL(trimmed);
    return (
      (parsed.protocol === 'https:' || parsed.protocol === 'http:') &&
      parsed.username === '' &&
      parsed.password === ''
    );
  } catch {
    return false;
  }
}

function decimalSeparatorForLocale(localeTag: string): string {
  try {
    const parts = new Intl.NumberFormat(localeTag).formatToParts(1.1);
    const decimal = parts.find((part) => part.type === 'decimal')?.value;
    if (decimal === ',' || decimal === '.') {
      return decimal;
    }
  } catch {
    // Fall back to primary subtag below.
  }
  return localeTag.trim().toLowerCase().startsWith('pt') ? ',' : '.';
}

function formatMinorToInput(minorUnits: number, currency: string, localeTag: string): string {
  const exponent = minorUnitExponent(currency);
  const safeMinor = Math.max(0, Math.trunc(minorUnits));
  if (exponent === 0) {
    return String(safeMinor);
  }
  const digits = String(safeMinor).padStart(exponent + 1, '0');
  const whole = digits.slice(0, digits.length - exponent);
  const frac = digits.slice(digits.length - exponent);
  return `${whole}${decimalSeparatorForLocale(localeTag)}${frac}`;
}

function currencyPrefix(currency: string, localeTag: string): string {
  const code = currency.trim().toUpperCase();
  try {
    const parts = new Intl.NumberFormat(localeTag, {
      style: 'currency',
      currency: code,
    }).formatToParts(0);
    const symbol = parts.find((part) => part.type === 'currency')?.value;
    if (symbol) {
      return symbol;
    }
  } catch {
    // Fall back to ISO currency code below.
  }
  return code;
}

function isValidThousandsGrouping(wholeRaw: string, thouSep: string): boolean {
  const groups = wholeRaw.split(thouSep);
  if (groups.length < 2) {
    return false;
  }
  if (!/^\d{1,3}$/.test(groups[0] ?? '')) {
    return false;
  }
  for (let index = 1; index < groups.length; index += 1) {
    if (!/^\d{3}$/.test(groups[index] ?? '')) {
      return false;
    }
  }
  return true;
}

/**
 * Parse a localized decimal amount into exact integer minor units using pure
 * string/BigInt arithmetic (no floating-point rounding drift).
 */
function parseDecimalToMinor(raw: string, currency: string): number | null {
  const code = currency.trim().toUpperCase();
  const escapedCode = code.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
  const cleaned = raw
    .trim()
    .replace(/^R\$\s*/i, '')
    .replace(/^US\$\s*/i, '')
    .replace(/^[$€£¥]\s*/, '')
    .replace(escapedCode ? new RegExp(`^${escapedCode}\\s*`, 'i') : /$^/, '')
    .trim();

  if (cleaned === '' || !/^[0-9.,]+$/.test(cleaned) || !/\d/.test(cleaned)) {
    return null;
  }

  const exponent = minorUnitExponent(code);
  const dotCount = (cleaned.match(/\./g) ?? []).length;
  const commaCount = (cleaned.match(/,/g) ?? []).length;

  let wholeDigits = '';
  let fracRaw = '';

  if (dotCount > 0 && commaCount > 0) {
    const lastDot = cleaned.lastIndexOf('.');
    const lastComma = cleaned.lastIndexOf(',');
    const decSep = lastDot > lastComma ? '.' : ',';
    const thouSep = decSep === '.' ? ',' : '.';
    const decCount = decSep === '.' ? dotCount : commaCount;
    if (decCount !== 1) {
      return null;
    }
    const splitIndex = cleaned.lastIndexOf(decSep);
    const wholeRaw = cleaned.slice(0, splitIndex);
    fracRaw = cleaned.slice(splitIndex + 1);
    if (fracRaw === '' || !/^\d+$/.test(fracRaw)) {
      return null;
    }
    if (wholeRaw !== '' && !/^\d+$/.test(wholeRaw)) {
      if (!isValidThousandsGrouping(wholeRaw, thouSep)) {
        return null;
      }
      wholeDigits = wholeRaw.split(thouSep).join('');
    } else {
      wholeDigits = wholeRaw;
    }
  } else if (dotCount > 0 || commaCount > 0) {
    const sep = dotCount > 0 ? '.' : ',';
    const sepCount = dotCount > 0 ? dotCount : commaCount;
    if (sepCount > 1) {
      if (!isValidThousandsGrouping(cleaned, sep)) {
        return null;
      }
      wholeDigits = cleaned.split(sep).join('');
      fracRaw = '';
    } else {
      const splitIndex = cleaned.indexOf(sep);
      const wholeRaw = cleaned.slice(0, splitIndex);
      fracRaw = cleaned.slice(splitIndex + 1);
      if (fracRaw === '' || !/^\d+$/.test(fracRaw)) {
        return null;
      }
      if (wholeRaw !== '' && !/^\d+$/.test(wholeRaw)) {
        return null;
      }
      wholeDigits = wholeRaw;
    }
  } else {
    wholeDigits = cleaned;
    fracRaw = '';
  }

  if (fracRaw.length > exponent) {
    return null;
  }

  const normalizedWhole = wholeDigits.replace(/^0+/, '') || '0';
  const paddedFrac = fracRaw.padEnd(exponent, '0');
  const combined = normalizedWhole + paddedFrac;

  let minorBig: bigint;
  try {
    minorBig = BigInt(combined === '' ? '0' : combined);
  } catch {
    return null;
  }

  if (minorBig < 0n || minorBig > BigInt(Number.MAX_SAFE_INTEGER)) {
    return null;
  }
  return Number(minorBig);
}

function hasActivePrice(plan: PublicCheckoutPlanDto): boolean {
  return plan.prices.some((price) => price.active);
}

function activePricesFor(plan: PublicCheckoutPlanDto): PlanPriceDto[] {
  const active = plan.prices.filter((price) => price.active);
  return active.length > 0 ? active : plan.prices;
}

function primaryPriceFor(plan: PublicCheckoutPlanDto): PlanPriceDto | null {
  return activePricesFor(plan)[0] ?? null;
}

function providerKey(entry: ProviderCapabilityDto): string {
  return `${entry.provider}:${entry.environment}`;
}

function isPixProvider(provider: BillingProviderId): boolean {
  return provider === 'abacate_pay' || provider === 'woovi';
}

function supportedMethods(capabilities: ProviderCapabilities): PaymentMethodKindDto[] {
  const methods: PaymentMethodKindDto[] = [];
  if (
    capabilities.recurringCard ||
    (capabilities.oneTimeCheckout && !capabilities.pixOneTime && !capabilities.pixAutomatico)
  ) {
    methods.push('card');
  }
  if (capabilities.pixAutomatico) {
    methods.push('pix_automatico');
  }
  if (capabilities.pixOneTime || capabilities.pixManualRebilling) {
    methods.push('pix_manual');
  }
  return methods;
}

export function Checkout(props: PublicCheckoutPageProps) {
  const { shell } = useShell();
  const { locale, t, formatMoney } = useI18n();

  const displayAppName = shell.appName?.trim() || 'App';

  function providerLabel(id: BillingProviderId): string {
    const key = `billing.provider.${id}`;
    const label = t(key);
    return label === key ? id : label;
  }

  function paymentMethodLabel(kind: PaymentMethodKindDto): string {
    switch (kind) {
      case 'card':
        return t('billing.common.card');
      case 'pix_automatico':
        return t('billing.common.pixAutomatico');
      case 'pix_manual':
        return t('billing.common.pixManual');
      case 'boleto':
        return t('billing.common.boleto');
      default:
        return t('billing.common.other');
    }
  }

  const initialPlan = props.plans.find((plan) => hasActivePrice(plan)) ?? props.plans[0] ?? null;
  const initialPrice = initialPlan ? primaryPriceFor(initialPlan) : null;

  const [selectedPlanId, setSelectedPlanId] = useState<string>(() => initialPlan?.id ?? '');
  const [selectedPriceId, setSelectedPriceId] = useState<string>(() => initialPrice?.id ?? '');
  const [selectedProviderValue, setSelectedProviderValue] = useState<string>(() => {
    if (props.providers.length === 0) {
      return '';
    }
    const exact = initialPrice
      ? props.providers.find(
          (entry) =>
            entry.provider === initialPrice.provider &&
            entry.environment === initialPrice.environment,
        )
      : undefined;
    const match = initialPrice
      ? props.providers.find((entry) => entry.provider === initialPrice.provider)
      : undefined;
    const chosen = exact ?? match ?? props.providers[0];
    return chosen ? providerKey(chosen) : '';
  });
  const [selectedPaymentMethod, setSelectedPaymentMethod] = useState<string>('');
  const [pwywAmountInput, setPwywAmountInput] = useState<string>(() => {
    if (!initialPrice || initialPrice.pricingMode !== 'pay_what_you_want') {
      return '';
    }
    return formatMinorToInput(
      initialPrice.amount.minorUnits,
      initialPrice.amount.currency,
      locale.locale,
    );
  });
  const [email, setEmail] = useState('');
  const [name, setName] = useState('');
  const [taxId, setTaxId] = useState('');
  const [phone, setPhone] = useState('');
  const [marketingConsent, setMarketingConsent] = useState(false);

  const [emailDirty, setEmailDirty] = useState(false);
  const [amountDirty, setAmountDirty] = useState(false);
  const [submitAttempted, setSubmitAttempted] = useState(false);
  const [submitting, setSubmitting] = useState(false);
  const [submitError, setSubmitError] = useState<string | null>(null);
  const [pixOutcome, setPixOutcome] = useState<PixReceiptOutcome | null>(null);
  const [optionalNameExpanded, setOptionalNameExpanded] = useState(false);
  const trackedGrantRef = useRef<string | null>(null);

  useEffect(() => {
    if (!props.grant) {
      return;
    }
    const key = `${props.grant.leadId}:${props.grant.status}`;
    if (trackedGrantRef.current === key) {
      return;
    }
    trackedGrantRef.current = key;
    trackEvent('checkout_public_completed', {
      mode: props.grant.amountMinor > 0 ? 'paid' : 'free',
      status: props.grant.status,
    });
  }, [props.grant]);

  const selectedPlan = useMemo<PublicCheckoutPlanDto | null>(
    () => props.plans.find((plan) => plan.id === selectedPlanId) ?? props.plans[0] ?? null,
    [props.plans, selectedPlanId],
  );

  const availablePrices = useMemo<PlanPriceDto[]>(
    () => (selectedPlan ? activePricesFor(selectedPlan) : []),
    [selectedPlan],
  );

  const selectedPrice = useMemo<PlanPriceDto | null>(
    () => availablePrices.find((price) => price.id === selectedPriceId) ?? availablePrices[0] ?? null,
    [availablePrices, selectedPriceId],
  );

  const isPwyw = selectedPrice?.pricingMode === 'pay_what_you_want';
  const activeCurrency = selectedPrice?.amount.currency ?? props.defaultCurrency ?? 'USD';
  const pricingModeLabel = isPwyw
    ? t('public.checkout.pricePwyw')
    : t('public.checkout.priceFixed');
  const formattedZero = formatMoney({ minorUnits: 0, currency: activeCurrency });
  const minPayableFloor =
    activeCurrency.trim().toUpperCase() === 'BRL' ? BRL_MIN_PAID_MINOR : DEFAULT_MIN_PAID_MINOR;

  const parsedPwywMinor = useMemo<number | null>(() => {
    if (!isPwyw) {
      return null;
    }
    return parseDecimalToMinor(pwywAmountInput, activeCurrency);
  }, [isPwyw, pwywAmountInput, activeCurrency]);

  const effectiveAmountMinor: number | null = !selectedPrice
    ? null
    : isPwyw
      ? parsedPwywMinor
      : selectedPrice.amount.minorUnits;

  const formattedTotal =
    effectiveAmountMinor === null
      ? ''
      : formatMoney({ minorUnits: effectiveAmountMinor, currency: activeCurrency });

  const isFreeAccess =
    isPwyw &&
    selectedPrice !== null &&
    selectedPrice.minAmountMinor === 0 &&
    parsedPwywMinor === 0;

  const showOptionalName = !isFreeAccess || optionalNameExpanded || name.trim() !== '';
  const canSwitchToFree =
    isPwyw && selectedPrice !== null && selectedPrice.minAmountMinor === 0;
  const isPaid = effectiveAmountMinor !== null && effectiveAmountMinor > 0;

  useEffect(() => {
    if (!isFreeAccess) {
      setOptionalNameExpanded(true);
    }
  }, [isFreeAccess]);

  // Sync provider when selected price changes.
  useEffect(() => {
    if (props.providers.length === 0) {
      setSelectedProviderValue('');
      return;
    }
    const exact = selectedPrice
      ? props.providers.find(
          (entry) =>
            entry.provider === selectedPrice.provider &&
            entry.environment === selectedPrice.environment,
        )
      : undefined;
    const match = selectedPrice
      ? props.providers.find((entry) => entry.provider === selectedPrice.provider)
      : undefined;
    const chosen = exact ?? match ?? props.providers[0];
    setSelectedProviderValue(chosen ? providerKey(chosen) : '');
  }, [selectedPrice, props.providers]);

  const selectedProvider = useMemo<ProviderCapabilityDto | null>(
    () => props.providers.find((entry) => providerKey(entry) === selectedProviderValue) ?? null,
    [props.providers, selectedProviderValue],
  );

  const paymentMethodOptions = useMemo<SelectOption[]>(() => {
    if (!selectedProvider) {
      return [];
    }
    return supportedMethods(selectedProvider.capabilities).map((kind) => ({
      value: kind,
      label: paymentMethodLabel(kind),
    }));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [selectedProvider, locale.locale]);

  useEffect(() => {
    if (paymentMethodOptions.length === 0) {
      setSelectedPaymentMethod('');
      return;
    }
    if (!paymentMethodOptions.some((option) => option.value === selectedPaymentMethod)) {
      setSelectedPaymentMethod(paymentMethodOptions[0]?.value ?? '');
    }
  }, [paymentMethodOptions, selectedPaymentMethod]);

  // Keep input formatted to current locale when locale changes.
  useEffect(() => {
    if (isPwyw && selectedPrice && parsedPwywMinor !== null) {
      setPwywAmountInput(formatMinorToInput(parsedPwywMinor, activeCurrency, locale.locale));
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [locale.locale]);

  const pwywPresets = useMemo<number[]>(() => {
    const price = selectedPrice;
    if (!price || price.pricingMode !== 'pay_what_you_want') {
      return [];
    }
    const suggested = price.amount.minorUnits;
    const raw =
      price.presetAmountsMinor.length > 0
        ? price.presetAmountsMinor
        : [0, Math.round(suggested / 2), suggested, suggested * 2];
    const seen = new Set<number>();
    const filtered: number[] = [];
    for (const candidate of raw) {
      if (!Number.isSafeInteger(candidate) || candidate < price.minAmountMinor) {
        continue;
      }
      if (price.maxAmountMinor !== null && candidate > price.maxAmountMinor) {
        continue;
      }
      if (candidate >= 1 && candidate < minPayableFloor) {
        continue;
      }
      if (seen.has(candidate)) {
        continue;
      }
      seen.add(candidate);
      filtered.push(candidate);
    }
    return filtered.sort((left, right) => left - right);
  }, [selectedPrice, minPayableFloor]);

  const priceOptions = useMemo<SelectOption[]>(
    () =>
      availablePrices.map((price) => ({
        value: price.id,
        label: `${price.amount.currency} · ${formatMoney(price.amount)} · ${providerLabel(price.provider)} (${price.environment})`,
      })),
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [availablePrices, formatMoney, locale.locale],
  );

  const providerOptions = useMemo<SelectOption[]>(
    () =>
      props.providers.map((entry) => ({
        value: providerKey(entry),
        label: `${providerLabel(entry.provider)} · ${entry.environment}`,
      })),
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [props.providers, locale.locale],
  );

  const amountHint = (() => {
    if (!selectedPrice || !isPwyw) {
      return '';
    }
    const minFormatted = formatMoney({
      minorUnits: selectedPrice.minAmountMinor,
      currency: activeCurrency,
    });
    if (selectedPrice.maxAmountMinor !== null) {
      const maxFormatted = formatMoney({
        minorUnits: selectedPrice.maxAmountMinor,
        currency: activeCurrency,
      });
      return t('public.checkout.amountRangeWithMax', {
        min: minFormatted,
        max: maxFormatted,
      });
    }
    return t('public.checkout.amountRangeNoMax', { min: minFormatted });
  })();

  const rawAmountError: string | null = (() => {
    if (!selectedPrice || !isPwyw) {
      return null;
    }
    if (parsedPwywMinor === null) {
      return t('public.checkout.validation.amountInvalid');
    }
    if (parsedPwywMinor < selectedPrice.minAmountMinor) {
      return t('public.checkout.validation.amountBelowMin', {
        min: formatMoney({ minorUnits: selectedPrice.minAmountMinor, currency: activeCurrency }),
      });
    }
    if (selectedPrice.maxAmountMinor !== null && parsedPwywMinor > selectedPrice.maxAmountMinor) {
      return t('public.checkout.validation.amountAboveMax', {
        max: formatMoney({ minorUnits: selectedPrice.maxAmountMinor, currency: activeCurrency }),
      });
    }
    if (parsedPwywMinor >= 1 && parsedPwywMinor < minPayableFloor) {
      return t('public.checkout.validation.amountBelowFloor', {
        floor: formatMoney({ minorUnits: minPayableFloor, currency: activeCurrency }),
      });
    }
    return null;
  })();

  const amountError = amountDirty || submitAttempted ? rawAmountError : null;

  const rawEmailError: string | null = (() => {
    const trimmed = email.trim();
    if (trimmed === '') {
      return t('public.checkout.validation.emailRequired');
    }
    if (!isValidEmail(trimmed)) {
      return t('public.checkout.validation.emailInvalid');
    }
    return null;
  })();

  const emailError = emailDirty || submitAttempted ? rawEmailError : null;

  const rawNameError: string | null =
    name.trim().length > MAX_GUEST_NAME_LENGTH
      ? t('public.checkout.validation.nameTooLong', { max: MAX_GUEST_NAME_LENGTH })
      : null;

  const showPayerSection =
    isPaid &&
    selectedProvider !== null &&
    isPixProvider(selectedProvider.provider) &&
    selectedProvider.capabilities !== undefined &&
    selectedProvider.pixTaxIdPolicy !== 'prohibited';

  const taxIdRequired =
    showPayerSection && selectedProvider?.pixTaxIdPolicy === 'required';

  const rawTaxIdError: string | null =
    taxIdRequired && taxId.trim() === '' ? t('billing.taxIdPolicy.required') : null;
  const taxIdError = submitAttempted ? rawTaxIdError : null;

  const submitDisabled =
    submitting || !selectedPlan || !selectedPrice || (isPaid && props.providers.length === 0);

  const submitCtaLabel = submitting
    ? t('public.checkout.submitting')
    : isFreeAccess
      ? t('public.checkout.v2.submitFree')
      : formattedTotal && effectiveAmountMinor !== null && effectiveAmountMinor > 0
        ? t('public.checkout.v2.submitPaidWithAmount', { amount: formattedTotal })
        : t('public.checkout.submitFree');

  const amountDescribedBy = amountError
    ? 'public-checkout-amount-error public-checkout-amount-hint'
    : 'public-checkout-amount-hint';

  const grantStatusMeta: GrantStatusMeta | null = props.grant
    ? (() => {
        const status = props.grant.status;
        const subtitle = t('public.checkout.thanks.description', { app: displayAppName });
        if (status === 'granted') {
          return {
            variant: 'success' as const,
            label: t('public.checkout.thanks.badge.granted'),
            subtitle,
          };
        }
        if (status === 'paid') {
          return {
            variant: 'success' as const,
            label: t('public.checkout.thanks.badge.paid'),
            subtitle,
          };
        }
        if (status === 'pending') {
          return {
            variant: 'warning' as const,
            label: t('public.checkout.thanks.badge.pending'),
            subtitle,
          };
        }
        if (status === 'failed') {
          return {
            variant: 'destructive' as const,
            label: t('public.checkout.thanks.badge.failed'),
            subtitle,
          };
        }
        return { variant: 'secondary' as const, label: status, subtitle };
      })()
    : null;

  function formatPricePill(price: PlanPriceDto): string {
    return `${price.amount.currency.toUpperCase()} · ${formatMoney(price.amount)}`;
  }

  function formatPriceMeta(price: PlanPriceDto): string {
    return providerLabel(price.provider);
  }

  function formatPresetLabel(minorUnits: number): string {
    const amount = formatMoney({ minorUnits, currency: activeCurrency });
    if (minorUnits === 0) {
      return t('public.checkout.v2.amountFreeShort');
    }
    if (selectedPrice && minorUnits === selectedPrice.amount.minorUnits && minorUnits > 0) {
      return t('public.checkout.presetSuggested', { amount });
    }
    return amount;
  }

  function syncAmountForPrice(price: PlanPriceDto | null): void {
    if (price && price.pricingMode === 'pay_what_you_want') {
      setPwywAmountInput(
        formatMinorToInput(price.amount.minorUnits, price.amount.currency, locale.locale),
      );
    } else {
      setPwywAmountInput('');
    }
    setAmountDirty(false);
  }

  function selectPlan(plan: PublicCheckoutPlanDto): void {
    setSelectedPlanId(plan.id);
    const nextPrice = primaryPriceFor(plan);
    setSelectedPriceId(nextPrice?.id ?? '');
    syncAmountForPrice(nextPrice);
    setSubmitError(null);
    setPixOutcome(null);
  }

  function selectPriceId(id: string): void {
    setSelectedPriceId(id);
    const nextPrice = availablePrices.find((price) => price.id === id) ?? null;
    syncAmountForPrice(nextPrice);
    setSubmitError(null);
  }

  function selectPreset(minorUnits: number): void {
    setPwywAmountInput(formatMinorToInput(minorUnits, activeCurrency, locale.locale));
    setAmountDirty(true);
    setSubmitError(null);
  }

  function expandOptionalName(): void {
    setOptionalNameExpanded(true);
    window.setTimeout(() => {
      document.getElementById('public-checkout-name')?.focus();
    }, 0);
  }

  function focusFirstInvalidField(): void {
    window.setTimeout(() => {
      if (isPwyw && rawAmountError) {
        document.getElementById('public-checkout-amount')?.focus();
        return;
      }
      if (rawEmailError) {
        document.getElementById('public-checkout-email')?.focus();
        return;
      }
      if (rawNameError) {
        document.getElementById('public-checkout-name')?.focus();
        return;
      }
      if (rawTaxIdError) {
        document.getElementById('public-checkout-tax-id')?.focus();
      }
    }, 0);
  }

  async function handleSubmit(event: FormEvent<HTMLFormElement>): Promise<void> {
    event.preventDefault();
    if (submitting) {
      return;
    }
    setSubmitAttempted(true);
    setEmailDirty(true);
    setAmountDirty(true);
    setSubmitError(null);

    if (!selectedPlan || !selectedPrice) {
      setSubmitError(t('public.checkout.validation.selectPrice'));
      return;
    }

    if (isPwyw && rawAmountError !== null) {
      focusFirstInvalidField();
      return;
    }

    const amountMinor = effectiveAmountMinor;
    if (amountMinor === null) {
      focusFirstInvalidField();
      return;
    }

    const paid = amountMinor > 0;
    if (paid && props.providers.length === 0) {
      setSubmitError(t('public.checkout.v2.noProvidersTitle'));
      return;
    }

    if (rawEmailError !== null || rawNameError !== null || rawTaxIdError !== null) {
      focusFirstInvalidField();
      return;
    }

    const trimmedEmail = email.trim();
    const trimmedName = name.trim();
    const trimmedTaxId = taxId.trim();
    const trimmedPhone = phone.trim();
    const payer =
      showPayerSection && (trimmedTaxId !== '' || trimmedPhone !== '')
        ? {
            email: trimmedEmail,
            ...(trimmedName !== '' ? { name: trimmedName } : {}),
            ...(trimmedTaxId !== '' ? { taxId: trimmedTaxId } : {}),
            ...(trimmedPhone !== '' ? { phone: trimmedPhone } : {}),
          }
        : undefined;

    const payload: Record<string, unknown> = {
      email: trimmedEmail,
      ...(trimmedName !== '' ? { name: trimmedName } : {}),
      priceId: selectedPrice.id,
      planCode: selectedPlan.planCode,
      amountMinor,
      ...(paid
        ? {
            provider: selectedProvider?.provider ?? selectedPrice.provider,
            environment: selectedProvider?.environment ?? selectedPrice.environment,
            ...(selectedPaymentMethod !== '' ? { paymentMethod: selectedPaymentMethod } : {}),
          }
        : {}),
      marketingConsent,
      ...(payer ? { payer } : {}),
    };

    setSubmitting(true);
    trackEvent('checkout_public_started', {
      mode: paid ? 'paid' : 'free',
      currency: activeCurrency,
      amount_minor: amountMinor,
      interval: selectedPrice.interval,
      provider: paid ? (selectedProvider?.provider ?? selectedPrice.provider) : undefined,
    });
    try {
      const response = await fetch('/checkout/public', {
        method: 'POST',
        credentials: 'same-origin',
        headers: csrfHeaders(),
        body: JSON.stringify(payload),
      });
      const body: unknown = await response.json().catch(() => null);
      if (!response.ok) {
        setSubmitError(extractErrorMessage(body, t('public.checkout.errorGeneric')));
        return;
      }

      if (typeof body !== 'object' || body === null) {
        setSubmitError(t('public.checkout.errorGeneric'));
        return;
      }

      const record = body as Record<string, unknown>;
      const checkoutUrl = record.checkoutUrl ?? record.checkout_url;
      const qrCode = record.qrCode ?? record.qr_code;
      const thanksUrl = record.thanksUrl ?? record.thanks_url;

      if (isSafeExternalOrLocalUrl(checkoutUrl)) {
        window.location.assign(checkoutUrl.trim());
        return;
      }

      if (typeof qrCode === 'string' && qrCode.trim() !== '') {
        setPixOutcome({
          leadId: typeof record.leadId === 'string' ? record.leadId : '',
          status: typeof record.status === 'string' ? record.status : 'pending',
          thanksUrl: isSafeLocalPath(thanksUrl) ? thanksUrl.trim() : null,
          qrCode: qrCode.trim(),
          amountFormatted: formattedTotal || undefined,
        });
        return;
      }

      if (isSafeLocalPath(thanksUrl)) {
        router.visit(thanksUrl.trim());
        return;
      }

      setSubmitError(t('public.checkout.errorGeneric'));
    } catch {
      setSubmitError(t('public.checkout.errorGeneric'));
    } finally {
      setSubmitting(false);
    }
  }

  return (
    <PublicLayout maxWidth="6xl" checkoutMode={true}>
      <Head
        title={
          props.grant !== null ? t('public.checkout.thanks.title') : t('public.checkout.title')
        }
      />

      {props.grant !== null ? (
        <CheckoutReceipt
          grant={props.grant}
          grantStatusMeta={grantStatusMeta}
          providerLabel={providerLabel}
          planName={
            props.plans.find((plan) => plan.planCode === props.grant?.planCode)?.name ??
            props.grant.planCode
          }
        />
      ) : (
        <div className="grid gap-6">
          <div className="grid gap-1.5">
            <h1 className="text-2xl font-semibold tracking-tight text-foreground sm:text-3xl">
              {t('public.checkout.title')}
            </h1>
            <p className="max-w-2xl text-sm text-muted-foreground sm:text-base">
              {t('public.checkout.description', { app: displayAppName })}
            </p>
          </div>

          {props.plans.length === 0 ? (
            <section className="grid max-w-xl gap-4 rounded-xl border border-border/80 bg-card p-6">
              <div className="grid gap-1.5">
                <h2 className="text-lg font-semibold text-foreground">
                  {t('public.checkout.noPlansTitle')}
                </h2>
                <p className="text-sm text-muted-foreground">
                  {t('public.checkout.noPlansDescription')}
                </p>
              </div>
              <div className="flex flex-wrap gap-3">
                <Link href="/contact" className={outlineLinkClass}>
                  {t('public.checkout.contactLink')}
                </Link>
                <Link href="/" className={primaryLinkClass}>
                  {t('public.checkout.thanks.backHome')}
                </Link>
              </div>
            </section>
          ) : pixOutcome !== null ? (
            <CheckoutReceipt
              pix={pixOutcome}
              providerLabel={providerLabel}
              onBackToCheckout={() => setPixOutcome(null)}
            />
          ) : (
            <form
              className="grid gap-6"
              noValidate
              onSubmit={(event) => {
                void handleSubmit(event);
              }}
            >
              {/* Multi-plan selector */}
              {props.plans.length > 1 ? (
                <div
                  role="group"
                  aria-label={t('public.checkout.v2.planSelectorLabel')}
                  className="grid gap-3 sm:grid-cols-2 lg:grid-cols-3"
                >
                  {props.plans.map((plan) => {
                    const selected = selectedPlanId === plan.id;
                    const primary = primaryPriceFor(plan);
                    return (
                      <button
                        key={plan.id}
                        type="button"
                        aria-pressed={selected}
                        className={cn(
                          'flex flex-col justify-between gap-3 rounded-xl border p-4 text-start transition-[border-color,background-color] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background',
                          selected
                            ? 'border-primary bg-primary/5'
                            : 'border-border/80 bg-card hover:border-primary/50',
                        )}
                        onClick={() => selectPlan(plan)}
                      >
                        <div className="grid gap-2">
                          <div className="flex flex-wrap items-start justify-between gap-2">
                            <span className="text-sm font-semibold text-foreground">
                              {plan.name}
                            </span>
                            {primary ? (
                              <Badge
                                variant={
                                  primary.pricingMode === 'pay_what_you_want' ? 'info' : 'secondary'
                                }
                              >
                                {primary.pricingMode === 'pay_what_you_want'
                                  ? t('public.checkout.pricePwyw')
                                  : t('public.checkout.priceFixed')}
                              </Badge>
                            ) : null}
                          </div>
                          {primary ? (
                            <p className="text-lg font-semibold tabular-nums text-foreground">
                              {formatMoney(primary.amount)}
                            </p>
                          ) : null}
                          {plan.description ? (
                            <p className="line-clamp-2 text-xs text-muted-foreground">
                              {plan.description}
                            </p>
                          ) : null}
                        </div>

                        <div className="flex items-center justify-between border-t border-border/60 pt-2.5">
                          <span
                            className={cn(
                              'text-xs font-medium',
                              selected ? 'text-primary' : 'text-muted-foreground',
                            )}
                          >
                            {selected
                              ? t('public.checkout.selectPlan')
                              : t('public.checkout.selectOption')}
                          </span>
                          {selected ? (
                            <CheckCircle2 className="size-4 text-primary" aria-hidden="true" />
                          ) : (
                            <Check className="size-4 text-transparent" aria-hidden="true" />
                          )}
                        </div>
                      </button>
                    );
                  })}
                </div>
              ) : null}

              {/* Asymmetric 5/7 split: Vitrine (left) + Conversion Corridor (right) */}
              {selectedPlan && selectedPrice ? (
                <div className="grid gap-5 lg:grid-cols-12 lg:items-start lg:gap-8">
                  <div className="lg:col-span-5">
                    <CheckoutVitrine
                      plan={selectedPlan}
                      price={selectedPrice}
                      currency={activeCurrency}
                      effectiveAmountMinor={effectiveAmountMinor}
                      appName={displayAppName}
                      pricingModeLabel={pricingModeLabel}
                      formattedZero={formattedZero}
                      formattedTotal={formattedTotal}
                    />
                  </div>

                  <section
                    aria-label={t('public.checkout.v2.detailsHeading')}
                    className="grid gap-6 rounded-xl border border-border/80 bg-card p-5 sm:p-7 lg:col-span-7"
                  >
                    {submitError ? (
                      <Alert variant="destructive" role="alert">
                        <CircleAlert
                          className="mt-0.5 size-5 shrink-0 text-destructive"
                          aria-hidden="true"
                        />
                        <AlertDescription className="text-foreground/90">
                          {submitError}
                        </AlertDescription>
                      </Alert>
                    ) : null}

                    <CheckoutAmountControl
                      value={pwywAmountInput}
                      onChange={setPwywAmountInput}
                      prices={availablePrices}
                      selectedPriceId={selectedPriceId}
                      onSelectPriceId={selectPriceId}
                      priceOptions={priceOptions}
                      isPwyw={isPwyw}
                      activeCurrency={activeCurrency}
                      currencySymbol={currencyPrefix(activeCurrency, locale.locale)}
                      fixedAmountFormatted={formatMoney(selectedPrice.amount)}
                      pricingModeLabel={pricingModeLabel}
                      presets={pwywPresets}
                      parsedPwywMinor={parsedPwywMinor}
                      amountHint={amountHint}
                      amountError={amountError}
                      amountDescribedBy={amountDescribedBy}
                      formatPricePill={formatPricePill}
                      formatPriceMeta={formatPriceMeta}
                      formatPresetLabel={formatPresetLabel}
                      onSelectPreset={selectPreset}
                      onBlurAmount={() => setAmountDirty(true)}
                    />

                    {/* Smart Free vs Paid state */}
                    {isFreeAccess ? (
                      <Alert variant="success" role="status" aria-live="polite">
                        <ShieldCheck
                          className="mt-0.5 size-5 shrink-0 text-success"
                          aria-hidden="true"
                        />
                        <div className="grid gap-0.5">
                          <AlertTitle>{t('public.checkout.freeCalloutTitle')}</AlertTitle>
                          <AlertDescription className="text-foreground/90">
                            {t('public.checkout.v2.freeAccessNotice')}
                          </AlertDescription>
                        </div>
                      </Alert>
                    ) : isPaid ? (
                      props.providers.length === 0 ? (
                        <Alert variant="warning" role="alert">
                          <CircleAlert
                            className="mt-0.5 size-5 shrink-0 text-warning"
                            aria-hidden="true"
                          />
                          <div className="grid gap-3">
                            <div className="grid gap-1">
                              <AlertTitle>{t('public.checkout.v2.noProvidersTitle')}</AlertTitle>
                              <AlertDescription className="text-foreground/90">
                                {t('public.checkout.noPlansDescription')}
                              </AlertDescription>
                            </div>
                            {canSwitchToFree ? (
                              <div>
                                <Button
                                  type="button"
                                  variant="outline"
                                  size="sm"
                                  className="min-h-11 border-warning/50 bg-background text-foreground hover:bg-warning/10 sm:min-h-10"
                                  onClick={() => selectPreset(0)}
                                >
                                  {t('public.checkout.v2.noProvidersActionFree', {
                                    amount: formattedZero,
                                  })}
                                </Button>
                              </div>
                            ) : null}
                          </div>
                        </Alert>
                      ) : (
                        <div className="grid gap-4">
                          {props.providers.length > 1 ? (
                            <div className="grid gap-2">
                              {props.providers.length <= 5 ? (
                                <>
                                  <span className="text-sm font-medium leading-none text-foreground">
                                    {t('billing.rcd.providerGroupAria')}
                                  </span>
                                  <div
                                    id="public-checkout-provider"
                                    role="group"
                                    tabIndex={-1}
                                    aria-label={t('billing.rcd.providerGroupAria')}
                                    className="flex flex-wrap gap-2 focus-visible:outline-none"
                                  >
                                    {providerOptions.map((option) => (
                                      <button
                                        key={option.value}
                                        type="button"
                                        aria-pressed={selectedProviderValue === option.value}
                                        className={cn(
                                          'inline-flex min-h-11 items-center justify-center rounded-lg border px-3.5 text-sm font-medium transition-[border-color,background-color,color] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background sm:min-h-10',
                                          selectedProviderValue === option.value
                                            ? 'border-primary bg-primary text-primary-foreground'
                                            : 'border-border bg-background text-foreground hover:border-primary/50 hover:bg-muted/50',
                                        )}
                                        onClick={() =>
                                          setSelectedProviderValue(String(option.value))
                                        }
                                      >
                                        {option.label}
                                      </button>
                                    ))}
                                  </div>
                                </>
                              ) : (
                                <>
                                  <Label htmlFor="public-checkout-provider">
                                    {t('billing.rcd.providerGroupAria')}
                                  </Label>
                                  <Select
                                    id="public-checkout-provider"
                                    value={selectedProviderValue}
                                    options={providerOptions}
                                    onValueChange={setSelectedProviderValue}
                                  />
                                </>
                              )}
                            </div>
                          ) : null}

                          {paymentMethodOptions.length > 0 ? (
                            <div className="grid gap-2">
                              {paymentMethodOptions.length <= 5 ? (
                                <>
                                  <span className="text-sm font-medium leading-none text-foreground">
                                    {t('billing.rcd.paymentMethodGroupAria')}
                                  </span>
                                  <div
                                    id="public-checkout-payment-method"
                                    role="group"
                                    tabIndex={-1}
                                    aria-label={t('billing.rcd.paymentMethodGroupAria')}
                                    className="flex flex-wrap gap-2 focus-visible:outline-none"
                                  >
                                    {paymentMethodOptions.map((option) => (
                                      <button
                                        key={option.value}
                                        type="button"
                                        aria-pressed={selectedPaymentMethod === option.value}
                                        className={cn(
                                          'inline-flex min-h-11 items-center justify-center rounded-lg border px-3.5 text-sm font-medium transition-[border-color,background-color,color] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background sm:min-h-10',
                                          selectedPaymentMethod === option.value
                                            ? 'border-primary bg-primary text-primary-foreground'
                                            : 'border-border bg-background text-foreground hover:border-primary/50 hover:bg-muted/50',
                                        )}
                                        onClick={() =>
                                          setSelectedPaymentMethod(String(option.value))
                                        }
                                      >
                                        {option.label}
                                      </button>
                                    ))}
                                  </div>
                                </>
                              ) : (
                                <>
                                  <Label htmlFor="public-checkout-payment-method">
                                    {t('billing.rcd.paymentMethodGroupAria')}
                                  </Label>
                                  <Select
                                    id="public-checkout-payment-method"
                                    value={selectedPaymentMethod}
                                    options={paymentMethodOptions}
                                    onValueChange={setSelectedPaymentMethod}
                                  />
                                </>
                              )}
                            </div>
                          ) : null}
                        </div>
                      )
                    ) : null}

                    <Separator />

                    {/* Minimal customer details */}
                    <div className="grid gap-4">
                      <div className="grid gap-1">
                        <h2 className="text-base font-semibold tracking-tight text-foreground">
                          {t('public.checkout.v2.detailsHeading')}
                        </h2>
                        <p className="text-xs text-muted-foreground">
                          {t('public.checkout.v2.detailsHint')}
                        </p>
                      </div>

                      <div className={cn('grid gap-4', showOptionalName && 'sm:grid-cols-2')}>
                        <div className="grid gap-2">
                          <Label htmlFor="public-checkout-email">
                            {t('public.checkout.emailLabel')}
                          </Label>
                          <Input
                            id="public-checkout-email"
                            value={email}
                            onChange={(event) => setEmail(event.target.value)}
                            type="email"
                            inputMode="email"
                            autoComplete="email"
                            name="email"
                            required
                            className="min-h-11 shadow-none sm:min-h-10"
                            placeholder={t('public.checkout.emailPlaceholder')}
                            aria-invalid={emailError ? 'true' : undefined}
                            aria-describedby={
                              emailError ? 'public-checkout-email-error' : undefined
                            }
                            onBlur={() => setEmailDirty(true)}
                          />
                          {emailError ? (
                            <p
                              id="public-checkout-email-error"
                              role="alert"
                              className="flex items-center gap-1.5 text-sm font-medium text-destructive"
                            >
                              <CircleAlert className="size-4 shrink-0" aria-hidden="true" />
                              <span>{emailError}</span>
                            </p>
                          ) : null}
                        </div>

                        {showOptionalName ? (
                          <div className="grid gap-2">
                            <Label htmlFor="public-checkout-name">
                              {t('public.checkout.nameLabel')}
                            </Label>
                            <Input
                              id="public-checkout-name"
                              value={name}
                              onChange={(event) => setName(event.target.value)}
                              type="text"
                              autoComplete="name"
                              name="name"
                              className="min-h-11 shadow-none sm:min-h-10"
                              placeholder={t('public.checkout.namePlaceholder')}
                              aria-invalid={rawNameError && submitAttempted ? 'true' : undefined}
                              aria-describedby={
                                rawNameError && submitAttempted
                                  ? 'public-checkout-name-error'
                                  : undefined
                              }
                            />
                            {rawNameError && submitAttempted ? (
                              <p
                                id="public-checkout-name-error"
                                role="alert"
                                className="text-sm font-medium text-destructive"
                              >
                                {rawNameError}
                              </p>
                            ) : null}
                          </div>
                        ) : null}
                      </div>

                      {!showOptionalName ? (
                        <div>
                          <button
                            type="button"
                            className="inline-flex min-h-11 items-center gap-1.5 rounded-md px-2 text-sm font-medium text-muted-foreground transition-colors hover:bg-muted/60 hover:text-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background sm:min-h-10"
                            onClick={expandOptionalName}
                          >
                            <UserPlus className="size-4 shrink-0" aria-hidden="true" />
                            <span>{t('public.checkout.v2.addOptionalName')}</span>
                          </button>
                        </div>
                      ) : null}

                      {showPayerSection ? (
                        <fieldset className="grid gap-4 rounded-lg border border-border/80 bg-muted/20 p-4">
                          <legend className="px-1 text-xs font-medium text-foreground">
                            {t('public.checkout.payerSectionHeading')}
                          </legend>
                          <div className="grid gap-4 sm:grid-cols-2">
                            <div className="grid gap-2">
                              <Label htmlFor="public-checkout-tax-id">
                                {t('public.checkout.taxIdLabel')}
                                {taxIdRequired ? ' *' : ''}
                              </Label>
                              <Input
                                id="public-checkout-tax-id"
                                value={taxId}
                                onChange={(event) => setTaxId(event.target.value)}
                                type="text"
                                inputMode="numeric"
                                name="taxId"
                                className="min-h-11 font-mono tabular-nums shadow-none sm:min-h-10"
                                placeholder={t('public.checkout.taxIdPlaceholder')}
                                required={taxIdRequired}
                                aria-invalid={taxIdError ? 'true' : undefined}
                                aria-describedby={
                                  taxIdError ? 'public-checkout-tax-id-error' : undefined
                                }
                              />
                              {taxIdError ? (
                                <p
                                  id="public-checkout-tax-id-error"
                                  role="alert"
                                  className="text-sm font-medium text-destructive"
                                >
                                  {taxIdError}
                                </p>
                              ) : null}
                            </div>

                            <div className="grid gap-2">
                              <Label htmlFor="public-checkout-phone">
                                {t('public.checkout.phoneLabel')}
                              </Label>
                              <Input
                                id="public-checkout-phone"
                                value={phone}
                                onChange={(event) => setPhone(event.target.value)}
                                type="tel"
                                inputMode="tel"
                                autoComplete="tel"
                                name="phone"
                                className="min-h-11 shadow-none sm:min-h-10"
                                placeholder={t('public.checkout.phonePlaceholder')}
                              />
                            </div>
                          </div>
                        </fieldset>
                      ) : null}

                      <label
                        htmlFor="public-checkout-marketing"
                        className="flex min-h-11 w-fit cursor-pointer items-center gap-2.5 text-sm text-foreground sm:min-h-10"
                      >
                        <input
                          id="public-checkout-marketing"
                          checked={marketingConsent}
                          onChange={(event) => setMarketingConsent(event.target.checked)}
                          type="checkbox"
                          name="marketingConsent"
                          className="size-4 shrink-0 rounded border-input accent-primary"
                        />
                        <span>{t('public.checkout.marketingConsent')}</span>
                      </label>
                    </div>

                    {/* Flat full-width primary CTA + Lock click trigger */}
                    <div className="grid gap-3 pt-1">
                      <Button
                        type="submit"
                        size="lg"
                        disabled={submitDisabled}
                        className="min-h-12 w-full rounded-lg text-base font-semibold tabular-nums"
                      >
                        {submitting ? (
                          <Loader2 className="size-4 animate-spin" aria-hidden="true" />
                        ) : null}
                        <span>{submitCtaLabel}</span>
                      </Button>

                      <p className="flex flex-wrap items-center justify-center gap-1.5 text-center text-xs text-muted-foreground">
                        <Lock className="size-3.5 shrink-0" aria-hidden="true" />
                        <span>
                          {isFreeAccess
                            ? t('public.checkout.v2.ctaClickTriggerFree', {
                                amount: formattedZero,
                              })
                            : t('public.checkout.v2.ctaClickTriggerPaid')}
                        </span>
                      </p>
                    </div>
                  </section>
                </div>
              ) : null}
            </form>
          )}
        </div>
      )}
    </PublicLayout>
  );
}

export default Checkout;
