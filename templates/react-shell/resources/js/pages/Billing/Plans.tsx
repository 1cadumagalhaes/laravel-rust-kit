import { useEffect, useMemo, useState } from 'react';
import { Head, Link, router } from '@inertiajs/react';
import { CalendarClock, CheckCircle2, CircleAlert, Lock, X } from 'lucide-react';
import { BillingSubNav } from '@/components/billing/BillingSubNav';
import {
  Alert,
  AlertDescription,
  AlertTitle,
  Badge,
  Button,
  Card,
  CardContent,
  CardDescription,
  CardFooter,
  CardHeader,
  CardTitle,
  Dialog,
  Input,
  Label,
  Select,
  type SelectOption,
} from '@/components/ui';
import AppLayout from '@/layouts/AppLayout';
import { useI18n } from '@/hooks/useI18n';
import { useShell } from '@/hooks/useShell';
import { minorUnitExponent } from '@/lib/i18n';
import { usePwywI18n } from '@/lib/i18n-pwyw';
import { trackEvent } from '@/lib/telemetry';
import { cn } from '@/lib/utils';
import { csrfHeaders, extractErrorMessage } from '@/lib/webauthn';
import type {
  BillingEnvironment,
  BillingIntervalDto,
  BillingOverviewPageProps,
  BillingProviderId,
  PaymentMethodKindDto,
  PlanDto,
  PlanPriceDto,
  ProviderCapabilities,
  ProviderCapabilityDto,
  SubscriptionDto,
  TaxIdPolicy,
} from '@/types/billing';

type TaxIdType = 'cpf' | 'cnpj';
type BillingIntervalFilter = 'all' | BillingIntervalDto;

interface PlanCard {
  plan: PlanDto;
  price: PlanPriceDto | null;
}

interface CheckoutPayer {
  email: string;
  name: string | null;
  taxId: string | null;
  taxIdType: TaxIdType | null;
  phone: string | null;
  zipCode: string | null;
  country: string | null;
}

interface CheckoutFormState {
  planKey: string;
  provider: BillingProviderId | '';
  environment: BillingEnvironment | '';
  providerPriceId: string;
  interval: BillingIntervalDto;
  amount: { minorUnits: number; currency: string };
  paymentMethod: PaymentMethodKindDto | '';
  successUrl: string;
  cancelUrl: string;
  payer: CheckoutPayer;
}

interface PwywSuccessBanner {
  planName: string;
  formattedAmount: string;
}

const INTERVAL_ORDER: readonly BillingIntervalDto[] = [
  'monthly',
  'annually',
  'quarterly',
  'semiannually',
  'weekly',
  'one_time',
];

const PAYMENT_METHOD_KEYS: Record<PaymentMethodKindDto, string> = {
  card: 'billing.common.card',
  pix_automatico: 'billing.common.pixAutomatico',
  pix_manual: 'billing.common.pixManual',
  boleto: 'billing.common.boleto',
  other: 'billing.common.other',
};

const ACTIVE_SUBSCRIPTION_STATUSES = new Set<string>([
  'active',
  'trialing',
  'past_due',
  'awaiting_mandate',
  'paused',
]);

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

function providerKey(entry: ProviderCapabilityDto): string {
  return `${entry.provider}:${entry.environment}`;
}

function resolveDefaultInterval(intervals: readonly BillingIntervalDto[]): BillingIntervalFilter {
  if (intervals.includes('monthly') && intervals.includes('annually')) {
    return 'annually';
  }
  if (intervals.includes('one_time') && intervals.some((interval) => interval !== 'one_time')) {
    return 'all';
  }
  return intervals[0] ?? 'all';
}

function featureEmphasisClass(index: number, total: number): string {
  if (index === 0 || (total > 1 && index === total - 1)) {
    return 'font-medium text-foreground';
  }
  return 'text-muted-foreground';
}

function safeRedirectUrl(raw: string): string | null {
  const trimmed = raw.trim();
  if (trimmed === '' || trimmed.includes('\\') || trimmed.startsWith('//')) {
    return null;
  }
  try {
    const origin = typeof window !== 'undefined' ? window.location.origin : 'http://localhost';
    const parsed = new URL(trimmed, origin);
    if (parsed.protocol === 'http:' || parsed.protocol === 'https:') {
      return parsed.toString();
    }
  } catch {
    return null;
  }
  return null;
}

function readUrlFromPayload(payload: unknown): string {
  if (
    typeof payload === 'object' &&
    payload !== null &&
    typeof (payload as { url?: unknown }).url === 'string'
  ) {
    return (payload as { url: string }).url.trim();
  }
  return '';
}

function readRawStatus(payload: unknown): string {
  if (typeof payload !== 'object' || payload === null) {
    return '';
  }
  const record = payload as { raw_status?: unknown; rawStatus?: unknown };
  const raw = record.raw_status ?? record.rawStatus;
  return typeof raw === 'string' ? raw : '';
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

const EMPTY_CHECKOUT_FORM: CheckoutFormState = {
  planKey: '',
  provider: '',
  environment: '',
  providerPriceId: '',
  interval: 'monthly',
  amount: { minorUnits: 0, currency: 'USD' },
  paymentMethod: '',
  successUrl: '',
  cancelUrl: '',
  payer: {
    email: '',
    name: '',
    taxId: '',
    taxIdType: 'cpf',
    phone: '',
    zipCode: null,
    country: '',
  },
};

export function BillingPlans(props: BillingOverviewPageProps) {
  const { t, formatMoney, locale } = useI18n();
  const { tPwyw } = usePwywI18n();
  const { activeFlags, activeExperiments, user } = useShell();

  function providerLabel(id: BillingProviderId): string {
    const key = `billing.provider.${id}`;
    const label = t(key);
    return label === key ? id : label;
  }

  function providerPillLabel(entry: ProviderCapabilityDto): string {
    const sameProviderCount = props.providers.filter(
      (item) => item.provider === entry.provider,
    ).length;
    const name = providerLabel(entry.provider);
    return sameProviderCount > 1 ? `${name} · ${entry.environment}` : name;
  }

  function paymentMethodLabel(kind: PaymentMethodKindDto): string {
    return t(PAYMENT_METHOD_KEYS[kind]);
  }

  const taxIdTypeOptions: SelectOption[] = [
    { value: 'cpf', label: t('billing.taxIdType.cpf') },
    { value: 'cnpj', label: t('billing.taxIdType.cnpj') },
  ];

  const currentSubscription: SubscriptionDto | null =
    props.subscriptions.find((sub) => ACTIVE_SUBSCRIPTION_STATUSES.has(sub.status)) ??
    props.subscriptions[0] ??
    null;

  const [selectedProviderValue, setSelectedProviderValue] = useState<string>(() => {
    if (currentSubscription) {
      const match = props.providers.find(
        (entry) =>
          entry.provider === currentSubscription.provider &&
          entry.environment === currentSubscription.environment,
      );
      if (match) {
        return providerKey(match);
      }
    }
    const envMatch = props.providers.find(
      (entry) => entry.environment === props.defaultEnvironment,
    );
    const first = envMatch ?? props.providers[0];
    return first ? providerKey(first) : '';
  });

  const providerOptions: SelectOption[] = props.providers.map((entry) => ({
    value: providerKey(entry),
    label: `${providerLabel(entry.provider)} · ${entry.environment}`,
  }));

  const selectedProvider: ProviderCapabilityDto | null =
    props.providers.find((entry) => providerKey(entry) === selectedProviderValue) ?? null;

  const capabilities: ProviderCapabilities | null = selectedProvider?.capabilities ?? null;
  const taxIdPolicy: TaxIdPolicy = selectedProvider?.pixTaxIdPolicy ?? 'prohibited';
  const collectsPayerTaxFields = taxIdPolicy !== 'prohibited';
  const requiresPayerTaxFields = taxIdPolicy === 'required';

  const selectedMethods: PaymentMethodKindDto[] = capabilities
    ? supportedMethods(capabilities)
    : [];

  const paymentMethodOptions: SelectOption[] = selectedMethods.map((method) => ({
    value: method,
    label: paymentMethodLabel(method),
  }));

  const canCheckout = selectedProvider !== null && paymentMethodOptions.length > 0;
  const pixAutoEnabled = activeFlags['billing.pix_auto'] === true;
  const pricingVariant: string | null = activeExperiments['pricing_cta_copy'] ?? null;

  const activePlans: PlanDto[] = useMemo(
    () =>
      [...props.plans]
        .filter((plan) => plan.active)
        .sort((left, right) => left.sortOrder - right.sortOrder),
    [props.plans],
  );

  function activePricesForPlan(plan: PlanDto): PlanPriceDto[] {
    if (!selectedProvider) {
      return plan.prices.filter((price) => price.active);
    }
    return plan.prices.filter(
      (price) =>
        price.active &&
        price.provider === selectedProvider.provider &&
        price.environment === selectedProvider.environment,
    );
  }

  const availableIntervals = useMemo<BillingIntervalDto[]>(() => {
    const present = new Set<BillingIntervalDto>();
    for (const plan of activePlans) {
      const prices = !selectedProvider
        ? plan.prices.filter((price) => price.active)
        : plan.prices.filter(
            (price) =>
              price.active &&
              price.provider === selectedProvider.provider &&
              price.environment === selectedProvider.environment,
          );
      for (const price of prices) {
        present.add(price.interval);
      }
    }
    return INTERVAL_ORDER.filter((interval) => present.has(interval));
  }, [activePlans, selectedProvider]);

  const hasRecurringAndOneTime =
    availableIntervals.includes('one_time') &&
    availableIntervals.some((interval) => interval !== 'one_time');

  const [selectedInterval, setSelectedInterval] = useState<BillingIntervalFilter>(() =>
    resolveDefaultInterval(availableIntervals),
  );

  useEffect(() => {
    if (selectedInterval === 'all') {
      if (!hasRecurringAndOneTime) {
        setSelectedInterval(resolveDefaultInterval(availableIntervals));
      }
      return;
    }
    if (!availableIntervals.includes(selectedInterval)) {
      setSelectedInterval(resolveDefaultInterval(availableIntervals));
    }
  }, [availableIntervals, hasRecurringAndOneTime, selectedInterval]);

  const intervalToggleOptions: BillingIntervalFilter[] =
    availableIntervals.length <= 1
      ? []
      : hasRecurringAndOneTime
        ? [...availableIntervals, 'all']
        : [...availableIntervals];

  const yearlySavingsPct: number | null = (() => {
    let maxSavings = 0;
    for (const plan of activePlans) {
      const prices = activePricesForPlan(plan);
      const monthlyPrices = prices.filter(
        (price) => price.interval === 'monthly' && price.amount.minorUnits > 0,
      );
      const yearlyPrices = prices.filter(
        (price) => price.interval === 'annually' && price.amount.minorUnits >= 0,
      );
      for (const monthly of monthlyPrices) {
        const matchingYearly = yearlyPrices.find(
          (yearly) => yearly.amount.currency === monthly.amount.currency,
        );
        if (!matchingYearly) {
          continue;
        }
        const baseline = monthly.amount.minorUnits * 12;
        if (baseline <= 0 || matchingYearly.amount.minorUnits >= baseline) {
          continue;
        }
        const pct = Math.round(((baseline - matchingYearly.amount.minorUnits) / baseline) * 100);
        if (pct > maxSavings && pct < 100) {
          maxSavings = pct;
        }
      }
    }
    return maxSavings > 0 ? maxSavings : null;
  })();

  function priceFor(plan: PlanDto): PlanPriceDto | null {
    if (!selectedProvider) {
      const active = plan.prices.filter((price) => price.active);
      const pool = active.length > 0 ? active : plan.prices;
      if (selectedInterval !== 'all') {
        const exact = pool.find((price) => price.interval === selectedInterval);
        if (exact) {
          return exact;
        }
      }
      return pool[0] ?? null;
    }
    const matching = activePricesForPlan(plan);
    if (matching.length === 0) {
      return null;
    }
    if (selectedInterval !== 'all') {
      const exact = matching.find((price) => price.interval === selectedInterval);
      if (exact) {
        return exact;
      }
    }
    return matching[0] ?? null;
  }

  const planCards: PlanCard[] = activePlans.map((plan) => ({ plan, price: priceFor(plan) }));
  const paidPlanCards = planCards.filter((card) => !card.plan.isFree);
  const freePlanCards = planCards.filter((card) => card.plan.isFree);
  const showFreeStrip = paidPlanCards.length > 0 && freePlanCards.length > 0;
  const displayedMainPlanCards = showFreeStrip ? paidPlanCards : planCards;

  const experimentPlanKey: string | null = (() => {
    const paid = activePlans.filter((plan) => !plan.isFree);
    const pro = paid.find((plan) => plan.planKey.toLowerCase().includes('pro'));
    return (pro ?? paid[0])?.planKey ?? null;
  })();

  const featuredPlanKey: string | null = (() => {
    if (paidPlanCards.length === 0) {
      return null;
    }
    if (pricingVariant !== null && experimentPlanKey !== null) {
      if (paidPlanCards.some((card) => card.plan.planKey === experimentPlanKey)) {
        return experimentPlanKey;
      }
    }
    if (paidPlanCards.length >= 3) {
      return paidPlanCards[Math.floor(paidPlanCards.length / 2)]?.plan.planKey ?? null;
    }
    const pro = paidPlanCards.find((card) => card.plan.planKey.toLowerCase().includes('pro'));
    if (pro) {
      return pro.plan.planKey;
    }
    const byValue = [...paidPlanCards].sort(
      (left, right) =>
        (right.price?.amount.minorUnits ?? -1) - (left.price?.amount.minorUnits ?? -1),
    );
    return byValue[0]?.plan.planKey ?? null;
  })();

  function isFeaturedPlan(plan: PlanDto): boolean {
    return featuredPlanKey !== null && plan.planKey === featuredPlanKey;
  }

  function intervalToggleLabel(option: BillingIntervalFilter): string {
    return t(`billing.rcd.interval.${option}`);
  }

  function intervalLabel(interval: BillingIntervalDto): string {
    return t(`billing.interval.${interval}`);
  }

  function isCurrentPlan(plan: PlanDto): boolean {
    return currentSubscription !== null && currentSubscription.planKey === plan.planKey;
  }

  function isUnlockedPlan(plan: PlanDto): boolean {
    if (plan.features.length === 0) {
      return false;
    }
    const now = Date.now();
    return plan.features.every((feature) =>
      props.entitlements.some(
        (entry) =>
          entry.featureKey === feature &&
          entry.active &&
          !entry.revokedAt &&
          (entry.expiresAt === null || Date.parse(entry.expiresAt) > now),
      ),
    );
  }

  function isUnlockedOneTimePlan(card: PlanCard): boolean {
    const isOneTime = card.price
      ? card.price.interval === 'one_time'
      : card.plan.prices.some((price) => price.interval === 'one_time');
    return isOneTime && isUnlockedPlan(card.plan);
  }

  function isPwywPrice(price: PlanPriceDto | null): price is PlanPriceDto {
    return price !== null && price.pricingMode === 'pay_what_you_want';
  }

  function isZeroEligiblePwyw(price: PlanPriceDto | null): boolean {
    return isPwywPrice(price) && price.minAmountMinor === 0;
  }

  function canOpenCard(card: PlanCard): boolean {
    if (!card.price || card.plan.isFree) {
      return false;
    }
    if (canCheckout) {
      return true;
    }
    return isZeroEligiblePwyw(card.price);
  }

  const checkoutEnabled = props.providers.length > 0;

  function ctaLabel(plan: PlanDto): string {
    if (isCurrentPlan(plan)) {
      return t('billing.common.currentPlan');
    }
    if (pricingVariant !== null && plan.planKey === experimentPlanKey) {
      if (pricingVariant === 'control') {
        return t('billing.plans.ctaControl');
      }
      if (pricingVariant === 'variant_a') {
        return t('billing.plans.ctaVariantA');
      }
    }
    return t('billing.plans.choosePlan');
  }

  function checkoutButtonLabel(card: PlanCard): string {
    if (isPwywPrice(card.price) && canOpenCard(card)) {
      return tPwyw('billing.pwyw.chooseAmountCta');
    }
    if (isCurrentPlan(card.plan)) {
      return t('billing.common.currentPlan');
    }
    if (!checkoutEnabled) {
      return t('billing.plans.checkoutDisabledNoProvider');
    }
    return ctaLabel(card.plan);
  }

  function trackCheckoutStarted(): void {
    if (pricingVariant === null) {
      return;
    }
    void fetch('/experiments/pricing_cta_copy/outcome', {
      method: 'POST',
      credentials: 'same-origin',
      headers: csrfHeaders(),
      body: JSON.stringify({ outcomeKey: 'checkout_started' }),
    }).catch(() => undefined);
  }

  const [checkoutOpen, setCheckoutOpen] = useState(false);
  const [checkoutProcessing, setCheckoutProcessing] = useState(false);
  const [checkoutError, setCheckoutError] = useState<string | null>(null);
  const [selectedPlan, setSelectedPlan] = useState<PlanDto | null>(null);
  const [checkoutForm, setCheckoutForm] = useState<CheckoutFormState>(EMPTY_CHECKOUT_FORM);
  const [pwywAmountInput, setPwywAmountInput] = useState('');
  const [payerFieldsExpanded, setPayerFieldsExpanded] = useState(true);
  const [pwywSuccessBanner, setPwywSuccessBanner] = useState<PwywSuccessBanner | null>(null);

  const selectedPrice: PlanPriceDto | null = selectedPlan ? priceFor(selectedPlan) : null;
  const isSelectedPwyw = isPwywPrice(selectedPrice);
  const pwywCurrency = selectedPrice?.amount.currency ?? checkoutForm.amount.currency;
  const pwywMinPayableFloor = pwywCurrency.trim().toUpperCase() === 'BRL' ? 100 : 50;

  const parsedPwywMinor: number | null = isSelectedPwyw
    ? parseDecimalToMinor(pwywAmountInput, pwywCurrency)
    : null;

  const pwywValidationError: string | null = (() => {
    const price = selectedPrice;
    if (!isPwywPrice(price)) {
      return null;
    }
    if (parsedPwywMinor === null) {
      return tPwyw('billing.pwyw.validation.invalid');
    }
    const currency = price.amount.currency;
    if (parsedPwywMinor < price.minAmountMinor) {
      return tPwyw('billing.pwyw.validation.belowMin', {
        min: formatMoney({ minorUnits: price.minAmountMinor, currency }),
      });
    }
    if (price.maxAmountMinor !== null && parsedPwywMinor > price.maxAmountMinor) {
      return tPwyw('billing.pwyw.validation.aboveMax', {
        max: formatMoney({ minorUnits: price.maxAmountMinor, currency }),
      });
    }
    if (parsedPwywMinor >= 1 && parsedPwywMinor < pwywMinPayableFloor) {
      return tPwyw('billing.pwyw.validation.belowFloor', {
        floor: formatMoney({ minorUnits: pwywMinPayableFloor, currency }),
      });
    }
    return null;
  })();

  const isZeroPwywSelected =
    isPwywPrice(selectedPrice) && selectedPrice.minAmountMinor === 0 && parsedPwywMinor === 0;

  const pwywPresets: number[] = (() => {
    const price = selectedPrice;
    if (!isPwywPrice(price)) {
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
      if (candidate >= 1 && candidate < pwywMinPayableFloor) {
        continue;
      }
      if (seen.has(candidate)) {
        continue;
      }
      seen.add(candidate);
      filtered.push(candidate);
    }
    return filtered.sort((left, right) => left - right);
  })();

  const canSubmitCheckout: boolean = (() => {
    if (checkoutProcessing) {
      return false;
    }
    if (isSelectedPwyw) {
      if (pwywValidationError !== null || parsedPwywMinor === null) {
        return false;
      }
      if (isZeroPwywSelected) {
        return true;
      }
      return canCheckout && checkoutForm.paymentMethod !== '';
    }
    return canCheckout && checkoutForm.paymentMethod !== '';
  })();

  const submitButtonLabel: string = isZeroPwywSelected
    ? tPwyw('billing.pwyw.submitFree')
    : isSelectedPwyw && parsedPwywMinor !== null && pwywValidationError === null
      ? tPwyw('billing.pwyw.submitPaid', {
          amount: formatMoney({ minorUnits: parsedPwywMinor, currency: pwywCurrency }),
        })
      : t('billing.plans.continueToPayment');

  function updateForm(patch: Partial<CheckoutFormState>): void {
    setCheckoutForm((previous) => ({ ...previous, ...patch }));
  }

  function updatePayer(patch: Partial<CheckoutPayer>): void {
    setCheckoutForm((previous) => ({
      ...previous,
      payer: { ...previous.payer, ...patch },
    }));
  }

  function setTaxIdType(value: string): void {
    if (value === 'cpf' || value === 'cnpj') {
      updatePayer({ taxIdType: value });
    }
  }

  function selectPwywPreset(minorUnits: number): void {
    if (!selectedPrice) {
      return;
    }
    setPwywAmountInput(
      formatMinorToInput(minorUnits, selectedPrice.amount.currency, locale.locale),
    );
    updateForm({ amount: { minorUnits, currency: selectedPrice.amount.currency } });
    setCheckoutError(null);
  }

  function openCheckout(plan: PlanDto): void {
    const provider = selectedProvider;
    const price = priceFor(plan);
    if (!price || (!provider && !isZeroEligiblePwyw(price))) {
      return;
    }
    if (plan.planKey === experimentPlanKey) {
      trackCheckoutStarted();
    }
    const baseUrl = typeof window !== 'undefined' ? window.location.origin : '';
    const prefilledEmail = (user?.email ?? '').trim();
    const hasValidPrefilledEmail = prefilledEmail !== '' && prefilledEmail.includes('@');
    setSelectedPlan(plan);
    setCheckoutError(null);
    setPayerFieldsExpanded(!hasValidPrefilledEmail);
    setCheckoutForm({
      planKey: plan.planKey,
      provider: provider?.provider ?? price.provider,
      environment: provider?.environment ?? price.environment,
      providerPriceId: price.providerPriceId,
      interval: price.interval,
      amount: {
        minorUnits: price.amount.minorUnits,
        currency: price.amount.currency,
      },
      paymentMethod: selectedMethods[0] ?? '',
      successUrl: `${baseUrl}/billing/subscription`,
      cancelUrl: `${baseUrl}/billing/plans`,
      payer: {
        email: prefilledEmail,
        name: '',
        taxId: '',
        taxIdType: collectsPayerTaxFields ? 'cpf' : null,
        phone: '',
        zipCode: null,
        country: props.merchantCountry,
      },
    });
    setPwywAmountInput(
      isPwywPrice(price)
        ? formatMinorToInput(price.amount.minorUnits, price.amount.currency, locale.locale)
        : '',
    );
    trackEvent('billing_plan_checkout_opened', {
      plan_key: plan.planKey,
      interval: price.interval,
      is_pwyw: isPwywPrice(price),
    });
    setCheckoutOpen(true);
  }

  async function submitCheckout(): Promise<void> {
    if (checkoutProcessing) {
      return;
    }
    if (isSelectedPwyw && (pwywValidationError !== null || parsedPwywMinor === null)) {
      return;
    }
    const zeroPwyw = isZeroPwywSelected;
    if (!zeroPwyw) {
      const email = checkoutForm.payer.email.trim();
      if (email === '' || !email.includes('@')) {
        setPayerFieldsExpanded(true);
      }
    }
    const amountMinorUnits =
      isSelectedPwyw && parsedPwywMinor !== null
        ? parsedPwywMinor
        : checkoutForm.amount.minorUnits;
    setCheckoutError(null);
    setCheckoutProcessing(true);
    trackEvent('billing_checkout_submitted', {
      plan_key: checkoutForm.planKey,
      interval: checkoutForm.interval,
      mode: zeroPwyw || amountMinorUnits === 0 ? 'free' : 'paid',
      currency: checkoutForm.amount.currency,
      amount_minor: amountMinorUnits,
      provider: checkoutForm.provider,
    });
    try {
      const response = await fetch('/billing/checkout', {
        method: 'POST',
        headers: csrfHeaders(),
        credentials: 'same-origin',
        body: JSON.stringify({
          planKey: checkoutForm.planKey,
          provider: checkoutForm.provider,
          environment: checkoutForm.environment,
          providerPriceId: checkoutForm.providerPriceId,
          interval: checkoutForm.interval,
          amount: {
            minorUnits: amountMinorUnits,
            currency: checkoutForm.amount.currency,
          },
          paymentMethod: zeroPwyw ? 'other' : checkoutForm.paymentMethod,
          successUrl: checkoutForm.successUrl,
          cancelUrl: checkoutForm.cancelUrl,
          payer: {
            email: checkoutForm.payer.email,
            name: checkoutForm.payer.name,
            taxId: zeroPwyw ? null : checkoutForm.payer.taxId,
            taxIdType: zeroPwyw ? null : checkoutForm.payer.taxIdType,
            phone: zeroPwyw ? null : checkoutForm.payer.phone,
            zipCode: checkoutForm.payer.zipCode,
            country: checkoutForm.payer.country,
          },
        }),
      });
      const payload: unknown = await response.json().catch(() => null);
      if (!response.ok) {
        setCheckoutError(extractErrorMessage(payload, t('billing.plans.checkoutError')));
        return;
      }
      if (readRawStatus(payload) === 'pwyw_zero') {
        setCheckoutOpen(false);
        setPwywSuccessBanner({
          planName: selectedPlan?.name ?? '',
          formattedAmount: formatMoney({
            minorUnits: 0,
            currency: checkoutForm.amount.currency,
          }),
        });
        router.reload();
        return;
      }
      const rawUrl = readUrlFromPayload(payload);
      if (rawUrl !== '') {
        const targetUrl = safeRedirectUrl(rawUrl);
        if (!targetUrl) {
          setCheckoutError(t('billing.plans.checkoutError'));
          return;
        }
        window.location.assign(targetUrl);
        return;
      }
      setCheckoutOpen(false);
      router.reload();
    } catch {
      setCheckoutError(t('billing.plans.checkoutError'));
    } finally {
      setCheckoutProcessing(false);
    }
  }

  return (
    <AppLayout maxWidth="6xl">
      <Head title={t('billing.plans.title')} />

      <div className="flex flex-col gap-6">
        <header className="flex flex-col gap-3 sm:flex-row sm:items-start sm:justify-between">
          <div className="grid gap-1">
            <h1 className="text-2xl font-semibold tracking-tight">{t('billing.plans.title')}</h1>
            <p className="text-sm text-muted-foreground">{t('billing.plans.description')}</p>
          </div>

          {currentSubscription ? (
            <Link
              href="/billing/subscription"
              className="inline-flex min-h-10 items-center justify-center gap-2 rounded-md border border-input bg-background px-4 text-sm font-medium text-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
            >
              <CalendarClock className="size-4" aria-hidden="true" />
              {t('nav.subscription')}
            </Link>
          ) : null}
        </header>

        <BillingSubNav />

        {pwywSuccessBanner ? (
          <Alert variant="success" role="status" className="items-start">
            <CheckCircle2 className="mt-0.5 size-5 shrink-0 text-success" aria-hidden="true" />
            <div className="grid flex-1 gap-2">
              <AlertTitle>{tPwyw('billing.pwyw.successBannerTitle')}</AlertTitle>
              <AlertDescription className="text-foreground/90">
                {pwywSuccessBanner.planName
                  ? tPwyw('billing.pwyw.successBannerDescription', {
                      plan: pwywSuccessBanner.planName,
                      amount: pwywSuccessBanner.formattedAmount,
                    })
                  : tPwyw('billing.pwyw.successBannerDescriptionNoPlan', {
                      amount: pwywSuccessBanner.formattedAmount,
                    })}
              </AlertDescription>
              <div className="flex flex-wrap gap-2 pt-1">
                <Link
                  href="/billing/payments"
                  className="inline-flex min-h-10 items-center justify-center rounded-md border border-input bg-background px-3 text-sm font-medium text-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
                >
                  {tPwyw('billing.pwyw.successBannerPaymentsLink')}
                </Link>
                <Link
                  href="/billing"
                  className="inline-flex min-h-10 items-center justify-center rounded-md border border-input bg-background px-3 text-sm font-medium text-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
                >
                  {tPwyw('billing.pwyw.successBannerOverviewLink')}
                </Link>
              </div>
            </div>
            <Button
              variant="ghost"
              size="icon"
              className="shrink-0"
              aria-label={tPwyw('billing.pwyw.successBannerDismiss')}
              onClick={() => setPwywSuccessBanner(null)}
            >
              <X className="size-4" aria-hidden="true" />
            </Button>
          </Alert>
        ) : null}

        {props.providers.length === 0 ? (
          <Alert variant="warning" role="status">
            <CircleAlert className="mt-0.5 size-5 shrink-0 text-warning" aria-hidden="true" />
            <AlertDescription className="text-foreground/90">
              {t('billing.plans.noProviderNotice')}
            </AlertDescription>
          </Alert>
        ) : null}

        <section className="grid gap-4" aria-labelledby="billing-plans-heading">
          <div className="flex flex-wrap items-center justify-between gap-3">
            <div className="flex flex-wrap items-center gap-2">
              <h2 id="billing-plans-heading" className="text-lg font-semibold tracking-tight">
                {t('nav.plans')}
              </h2>
              {pixAutoEnabled ? (
                <Badge variant="info">{t('billing.plans.pixAutoBadge')}</Badge>
              ) : null}
              {pricingVariant !== null ? (
                <Badge variant="secondary">
                  {t('billing.plans.experimentBadge', { variant: pricingVariant })}
                </Badge>
              ) : null}
            </div>

            {intervalToggleOptions.length > 0 || props.providers.length > 1 ? (
              <div
                role="region"
                aria-label={t('billing.rcd.controlsAria')}
                className="flex flex-wrap items-center gap-2"
              >
                {intervalToggleOptions.length > 0 ? (
                  <div
                    role="group"
                    aria-label={t('billing.rcd.intervalGroupAria')}
                    className="inline-flex flex-wrap items-center gap-1 rounded-lg border border-border bg-muted/40 p-1"
                  >
                    {intervalToggleOptions.map((option) => (
                      <button
                        key={option}
                        type="button"
                        aria-pressed={selectedInterval === option}
                        className={cn(
                          'inline-flex min-h-10 items-center gap-1.5 whitespace-nowrap rounded-md px-3 text-sm font-medium transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background',
                          selectedInterval === option
                            ? 'bg-background font-semibold text-foreground'
                            : 'text-muted-foreground hover:text-foreground',
                        )}
                        onClick={() => setSelectedInterval(option)}
                      >
                        <span>{intervalToggleLabel(option)}</span>
                        {option === 'annually' && yearlySavingsPct !== null ? (
                          <Badge variant="success" className="tabular-nums">
                            {t('billing.rcd.saveBadge', { pct: yearlySavingsPct })}
                          </Badge>
                        ) : null}
                      </button>
                    ))}
                  </div>
                ) : null}

                {props.providers.length > 1 && props.providers.length <= 5 ? (
                  <div
                    role="group"
                    aria-label={t('billing.rcd.providerGroupAria')}
                    className="inline-flex flex-wrap items-center gap-1 rounded-lg border border-border bg-muted/40 p-1"
                  >
                    {props.providers.map((entry) => {
                      const key = providerKey(entry);
                      return (
                        <button
                          key={key}
                          type="button"
                          aria-pressed={selectedProviderValue === key}
                          className={cn(
                            'inline-flex min-h-10 items-center whitespace-nowrap rounded-md px-3 text-sm font-medium transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background',
                            selectedProviderValue === key
                              ? 'bg-background font-semibold text-foreground'
                              : 'text-muted-foreground hover:text-foreground',
                          )}
                          onClick={() => setSelectedProviderValue(key)}
                        >
                          {providerPillLabel(entry)}
                        </button>
                      );
                    })}
                  </div>
                ) : props.providers.length > 5 ? (
                  <div className="min-w-44">
                    <Label htmlFor="billing-provider" className="sr-only">
                      {t('billing.plans.selectProviderLabel')}
                    </Label>
                    <Select
                      id="billing-provider"
                      value={selectedProviderValue}
                      onValueChange={setSelectedProviderValue}
                      name="provider"
                      options={providerOptions}
                      placeholder={t('billing.plans.selectProviderPlaceholder')}
                    />
                  </div>
                ) : null}
              </div>
            ) : null}
          </div>

          {activePlans.length === 0 ? (
            <p className="text-sm text-muted-foreground">{t('common.empty')}</p>
          ) : (
            <>
              <div className="grid gap-4 md:grid-cols-2 xl:grid-cols-3">
                {displayedMainPlanCards.map((card) => {
                  const featured = isFeaturedPlan(card.plan);
                  return (
                    <Card
                      key={card.plan.id}
                      className={cn(
                        'flex min-w-0 flex-col',
                        featured && 'border-primary shadow-none ring-1 ring-primary/20',
                      )}
                    >
                      <CardHeader>
                        <div className="flex flex-wrap items-center gap-2">
                          <CardTitle as="h3">{card.plan.name}</CardTitle>
                          {featured ? (
                            <Badge variant="default">{t('billing.rcd.mostPopular')}</Badge>
                          ) : null}
                          {isCurrentPlan(card.plan) ? (
                            <Badge variant="success">
                              <CheckCircle2 className="size-3.5 shrink-0" aria-hidden="true" />
                              {t('billing.common.currentPlan')}
                            </Badge>
                          ) : null}
                          {isUnlockedOneTimePlan(card) ? (
                            <Badge variant="success">
                              <CheckCircle2 className="size-3.5 shrink-0" aria-hidden="true" />
                              {tPwyw('billing.pwyw.unlockedBadge')}
                            </Badge>
                          ) : null}
                          {isPwywPrice(card.price) ? (
                            <Badge variant="info">{tPwyw('billing.pwyw.badge')}</Badge>
                          ) : null}
                        </div>
                        <CardDescription>{card.plan.description ?? ''}</CardDescription>
                      </CardHeader>

                      <CardContent className="grid flex-1 gap-4">
                        <div className="grid gap-1">
                          {card.price ? (
                            <>
                              <p className="flex flex-wrap items-baseline gap-2">
                                <span className="text-2xl font-semibold tabular-nums">
                                  {formatMoney(card.price.amount)}
                                </span>
                                <span className="text-sm text-muted-foreground">
                                  {intervalLabel(card.price.interval)}
                                </span>
                              </p>
                              {isPwywPrice(card.price) ? (
                                <p className="text-xs text-muted-foreground tabular-nums">
                                  {tPwyw('billing.pwyw.suggestedFrom', {
                                    min: formatMoney({
                                      minorUnits: card.price.minAmountMinor,
                                      currency: card.price.amount.currency,
                                    }),
                                  })}
                                </p>
                              ) : null}
                            </>
                          ) : card.plan.isFree ? (
                            <p className="text-2xl font-semibold tabular-nums">
                              {t('billing.common.free')}
                            </p>
                          ) : (
                            <p className="text-sm text-muted-foreground">
                              {t('billing.plans.notAvailableFromProvider')}
                            </p>
                          )}
                        </div>

                        {card.plan.features.length > 0 ? (
                          <ul className="grid gap-2">
                            {card.plan.features.map((feature, featureIndex) => {
                              const emphasized =
                                featureIndex === 0 ||
                                (card.plan.features.length > 1 &&
                                  featureIndex === card.plan.features.length - 1);
                              return (
                                <li
                                  key={feature}
                                  className={cn(
                                    'flex items-start gap-2 text-sm',
                                    featureEmphasisClass(featureIndex, card.plan.features.length),
                                  )}
                                >
                                  <CheckCircle2
                                    className={cn(
                                      'mt-0.5 size-4 shrink-0',
                                      emphasized ? 'text-success' : 'text-muted-foreground',
                                    )}
                                    aria-hidden="true"
                                  />
                                  <span>{feature}</span>
                                </li>
                              );
                            })}
                          </ul>
                        ) : null}
                      </CardContent>

                      <CardFooter className="mt-auto flex-col items-stretch gap-2">
                        {card.price && !card.plan.isFree ? (
                          <Button
                            className="h-auto min-h-10 w-full whitespace-normal py-2 text-center leading-snug"
                            variant={featured ? 'default' : 'outline'}
                            disabled={
                              !canOpenCard(card) ||
                              (!isPwywPrice(card.price) && isCurrentPlan(card.plan))
                            }
                            onClick={() => openCheckout(card.plan)}
                          >
                            {checkoutButtonLabel(card)}
                            <span className="sr-only">{card.plan.name}</span>
                          </Button>
                        ) : card.plan.isFree ? (
                          <Button
                            className="h-auto min-h-10 w-full whitespace-normal py-2 text-center leading-snug"
                            variant="outline"
                            disabled
                          >
                            {t('billing.common.included')}
                          </Button>
                        ) : (
                          <Button
                            className="h-auto min-h-10 w-full whitespace-normal py-2 text-center leading-snug"
                            variant="outline"
                            disabled
                          >
                            {t('billing.common.unavailable')}
                          </Button>
                        )}
                        {!card.plan.isFree && !canCheckout && !isZeroEligiblePwyw(card.price) ? (
                          <p className="text-xs text-muted-foreground">
                            {t('billing.plans.noProviderCheckoutHint')}
                          </p>
                        ) : null}
                      </CardFooter>
                    </Card>
                  );
                })}
              </div>

              {showFreeStrip ? (
                <div className="grid gap-3 rounded-xl border border-border bg-muted/30 p-4 sm:p-5">
                  <div className="grid gap-0.5">
                    <h3 className="text-sm font-semibold text-foreground">
                      {t('billing.rcd.freeStripHeading')}
                    </h3>
                    <p className="text-xs text-muted-foreground">
                      {t('billing.rcd.freeStripDescription')}
                    </p>
                  </div>

                  {freePlanCards.map((card) => (
                    <div
                      key={card.plan.id}
                      className="flex flex-col gap-3 border-t border-border pt-3 sm:flex-row sm:items-center sm:justify-between"
                    >
                      <div className="grid gap-1">
                        <div className="flex flex-wrap items-center gap-2">
                          <p className="text-sm font-semibold text-foreground">{card.plan.name}</p>
                          <Badge variant="outline">{t('billing.common.free')}</Badge>
                          {isCurrentPlan(card.plan) ? (
                            <Badge variant="success">
                              <CheckCircle2 className="size-3.5 shrink-0" aria-hidden="true" />
                              {t('billing.common.currentPlan')}
                            </Badge>
                          ) : null}
                        </div>
                        {card.plan.description ? (
                          <p className="text-xs text-muted-foreground">{card.plan.description}</p>
                        ) : null}
                        {card.plan.features.length > 0 ? (
                          <p className="text-xs text-muted-foreground">
                            {card.plan.features.join(' · ')}
                          </p>
                        ) : null}
                      </div>
                      <Button variant="outline" disabled className="shrink-0 sm:self-center">
                        {t('billing.common.included')}
                      </Button>
                    </div>
                  ))}
                </div>
              ) : null}
            </>
          )}

          {props.providers.length > 0 ? (
            <div className="flex justify-start">
              <Link
                href="/billing"
                className="inline-flex min-h-10 items-center rounded-sm text-xs font-medium text-muted-foreground underline-offset-4 transition-colors hover:text-foreground hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
              >
                {t('billing.rcd.providerTechnicalLink')}
              </Link>
            </div>
          ) : null}
        </section>

        <Dialog
          open={checkoutOpen}
          onOpenChange={setCheckoutOpen}
          title={
            selectedPlan
              ? t('billing.plans.checkoutTitle', { plan: selectedPlan.name })
              : t('billing.plans.checkoutTitleDefault')
          }
          description={t('billing.plans.checkoutDescription')}
        >
          <form
            className="grid gap-4"
            noValidate
            onSubmit={(event) => {
              event.preventDefault();
              void submitCheckout();
            }}
          >
            {selectedPlan ? (
              <div className="rounded-lg border border-border p-3 text-sm">
                <p className="font-medium">{selectedPlan.name}</p>
                <p className="text-muted-foreground">
                  {selectedProvider ? (
                    <span className="tabular-nums">
                      {providerLabel(selectedProvider.provider)}
                    </span>
                  ) : selectedPrice ? (
                    <span className="tabular-nums">{providerLabel(selectedPrice.provider)}</span>
                  ) : null}
                  {selectedPrice ? (
                    <span className="ms-2 tabular-nums">
                      {formatMoney(
                        isSelectedPwyw &&
                          parsedPwywMinor !== null &&
                          pwywValidationError === null
                          ? {
                              minorUnits: parsedPwywMinor,
                              currency: selectedPrice.amount.currency,
                            }
                          : selectedPrice.amount,
                      )}{' '}
                      · {intervalLabel(selectedPrice.interval)}
                    </span>
                  ) : null}
                </p>
              </div>
            ) : null}

            {isSelectedPwyw && selectedPrice ? (
              <div className="grid gap-3">
                {pwywPresets.length > 0 ? (
                  <div
                    role="group"
                    aria-label={tPwyw('billing.pwyw.presetGroupLabel')}
                    className="flex flex-wrap gap-2"
                  >
                    {pwywPresets.map((preset) => (
                      <button
                        key={preset}
                        type="button"
                        aria-pressed={parsedPwywMinor === preset}
                        disabled={checkoutProcessing}
                        className={cn(
                          'inline-flex min-h-10 items-center gap-1.5 rounded-md border px-3 text-sm font-medium tabular-nums transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background disabled:pointer-events-none disabled:opacity-50',
                          parsedPwywMinor === preset
                            ? 'border-primary bg-primary text-primary-foreground'
                            : 'border-input bg-background text-foreground hover:bg-accent hover:text-accent-foreground',
                        )}
                        onClick={() => selectPwywPreset(preset)}
                      >
                        <span>
                          {preset === 0
                            ? tPwyw('billing.pwyw.presetFree')
                            : formatMoney({
                                minorUnits: preset,
                                currency: selectedPrice.amount.currency,
                              })}
                        </span>
                        {preset === selectedPrice.amount.minorUnits && preset !== 0 ? (
                          <span className="text-xs font-normal opacity-80">
                            · {tPwyw('billing.pwyw.presetSuggested')}
                          </span>
                        ) : null}
                      </button>
                    ))}
                  </div>
                ) : null}

                <div className="grid gap-2">
                  <Label htmlFor="checkout-pwyw-amount">{tPwyw('billing.pwyw.amountLabel')}</Label>
                  <div className="flex min-h-10 items-center rounded-md border border-input bg-background shadow-sm focus-within:ring-2 focus-within:ring-ring focus-within:ring-offset-2 focus-within:ring-offset-background has-[[aria-invalid=true]]:border-destructive">
                    <span
                      aria-hidden="true"
                      className="select-none border-e border-input px-3 text-sm font-medium text-muted-foreground"
                    >
                      {currencyPrefix(selectedPrice.amount.currency, locale.locale)}
                    </span>
                    <Input
                      id="checkout-pwyw-amount"
                      value={pwywAmountInput}
                      onChange={(event) => setPwywAmountInput(event.target.value)}
                      type="text"
                      name="pwyw_amount"
                      inputMode="decimal"
                      autoComplete="off"
                      spellCheck={false}
                      className="border-0 bg-transparent tabular-nums shadow-none focus-visible:ring-0 focus-visible:ring-offset-0"
                      aria-invalid={pwywValidationError !== null ? 'true' : undefined}
                      aria-describedby={
                        pwywValidationError !== null
                          ? 'checkout-pwyw-range checkout-pwyw-error'
                          : 'checkout-pwyw-range'
                      }
                      disabled={checkoutProcessing}
                    />
                  </div>
                  <p id="checkout-pwyw-range" className="text-xs text-muted-foreground tabular-nums">
                    {selectedPrice.maxAmountMinor !== null
                      ? tPwyw('billing.pwyw.amountRangeWithMax', {
                          min: formatMoney({
                            minorUnits: selectedPrice.minAmountMinor,
                            currency: selectedPrice.amount.currency,
                          }),
                          max: formatMoney({
                            minorUnits: selectedPrice.maxAmountMinor,
                            currency: selectedPrice.amount.currency,
                          }),
                        })
                      : tPwyw('billing.pwyw.amountRangeNoMax', {
                          min: formatMoney({
                            minorUnits: selectedPrice.minAmountMinor,
                            currency: selectedPrice.amount.currency,
                          }),
                        })}
                  </p>
                  {pwywValidationError ? (
                    <p
                      id="checkout-pwyw-error"
                      className="text-sm font-medium text-destructive"
                      role="alert"
                    >
                      {pwywValidationError}
                    </p>
                  ) : null}
                </div>
              </div>
            ) : null}

            {isZeroPwywSelected ? (
              <Alert variant="success" role="status">
                <CheckCircle2 className="mt-0.5 size-4 shrink-0 text-success" aria-hidden="true" />
                <div className="grid gap-1">
                  <AlertTitle>{tPwyw('billing.pwyw.freeCalloutTitle')}</AlertTitle>
                  <AlertDescription className="text-foreground/90">
                    {tPwyw('billing.pwyw.freeCalloutBody')}
                  </AlertDescription>
                </div>
              </Alert>
            ) : (
              <div className="grid gap-2">
                <Label
                  htmlFor={paymentMethodOptions.length > 5 ? 'checkout-payment-method' : undefined}
                >
                  {t('billing.plans.paymentMethodLabel')}
                </Label>
                {paymentMethodOptions.length > 0 && paymentMethodOptions.length <= 5 ? (
                  <div
                    role="group"
                    aria-label={t('billing.rcd.paymentMethodGroupAria')}
                    className="flex flex-wrap gap-2"
                  >
                    {paymentMethodOptions.map((option) => (
                      <button
                        key={option.value}
                        type="button"
                        aria-pressed={checkoutForm.paymentMethod === option.value}
                        disabled={checkoutProcessing}
                        className={cn(
                          'inline-flex min-h-10 items-center rounded-md border px-3 text-sm font-medium transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background disabled:pointer-events-none disabled:opacity-50',
                          checkoutForm.paymentMethod === option.value
                            ? 'border-primary bg-primary text-primary-foreground'
                            : 'border-input bg-background text-foreground hover:bg-accent hover:text-accent-foreground',
                        )}
                        onClick={() =>
                          updateForm({ paymentMethod: option.value as PaymentMethodKindDto })
                        }
                      >
                        {option.label}
                      </button>
                    ))}
                  </div>
                ) : (
                  <Select
                    id="checkout-payment-method"
                    value={checkoutForm.paymentMethod}
                    onValueChange={(value) =>
                      updateForm({ paymentMethod: value as PaymentMethodKindDto | '' })
                    }
                    name="payment_method"
                    options={paymentMethodOptions}
                    placeholder={t('billing.plans.paymentMethodPlaceholder')}
                    disabled={checkoutProcessing || paymentMethodOptions.length === 0}
                  />
                )}
              </div>
            )}

            {!payerFieldsExpanded && checkoutForm.payer.email.trim() !== '' ? (
              <div className="flex items-center justify-between gap-2 rounded-lg border border-border bg-muted/30 px-3 py-2 text-sm">
                <p className="min-w-0 truncate text-foreground">
                  {t('billing.rcd.checkoutPayerSummary', { email: checkoutForm.payer.email })}
                </p>
                <Button
                  type="button"
                  variant="ghost"
                  size="sm"
                  className="shrink-0"
                  onClick={() => setPayerFieldsExpanded(true)}
                >
                  {t('billing.rcd.checkoutPayerEdit')}
                </Button>
              </div>
            ) : (
              <>
                <div className="grid gap-2">
                  <Label htmlFor="checkout-email">{t('auth.email')}</Label>
                  <Input
                    id="checkout-email"
                    value={checkoutForm.payer.email}
                    onChange={(event) => updatePayer({ email: event.target.value })}
                    type="email"
                    name="email"
                    inputMode="email"
                    autoComplete="email"
                    autoCapitalize="none"
                    spellCheck={false}
                    required={!isZeroPwywSelected}
                    aria-describedby={
                      isZeroPwywSelected ? 'checkout-email-optional-hint' : undefined
                    }
                  />
                  {isZeroPwywSelected ? (
                    <p id="checkout-email-optional-hint" className="text-xs text-muted-foreground">
                      {tPwyw('billing.pwyw.emailOptionalHint')}
                    </p>
                  ) : null}
                </div>

                <div className="grid gap-2">
                  <Label htmlFor="checkout-name">
                    {isZeroPwywSelected
                      ? tPwyw('billing.pwyw.nameOptional')
                      : t('billing.plans.nameOptional')}
                  </Label>
                  <Input
                    id="checkout-name"
                    value={checkoutForm.payer.name ?? ''}
                    onChange={(event) => updatePayer({ name: event.target.value })}
                    name="name"
                    autoComplete="name"
                  />
                </div>
              </>
            )}

            {collectsPayerTaxFields && !isZeroPwywSelected ? (
              <fieldset className="grid gap-4 rounded-lg border border-border p-4">
                <legend className="px-1 text-sm font-medium">
                  {t('billing.plans.taxDetailsLegend')}
                  {requiresPayerTaxFields ? <span className="text-destructive">*</span> : null}
                </legend>
                <p id="checkout-tax-hint" className="text-sm text-muted-foreground">
                  {requiresPayerTaxFields
                    ? t('billing.plans.taxDetailsRequiredHint')
                    : t('billing.plans.taxDetailsOptionalHint')}
                </p>

                <div className="grid gap-4 sm:grid-cols-2">
                  <div className="grid gap-2">
                    <Label
                      htmlFor={taxIdTypeOptions.length > 5 ? 'checkout-tax-id-type' : undefined}
                    >
                      {t('billing.plans.taxIdTypeLabel')}
                    </Label>
                    {taxIdTypeOptions.length <= 5 ? (
                      <div
                        role="group"
                        aria-label={t('billing.rcd.taxIdTypeGroupAria')}
                        className="flex flex-wrap gap-2"
                      >
                        {taxIdTypeOptions.map((option) => (
                          <button
                            key={option.value}
                            type="button"
                            aria-pressed={(checkoutForm.payer.taxIdType ?? 'cpf') === option.value}
                            disabled={checkoutProcessing}
                            className={cn(
                              'inline-flex min-h-10 items-center rounded-md border px-3 text-sm font-medium transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background disabled:pointer-events-none disabled:opacity-50',
                              (checkoutForm.payer.taxIdType ?? 'cpf') === option.value
                                ? 'border-primary bg-primary text-primary-foreground'
                                : 'border-input bg-background text-foreground hover:bg-accent hover:text-accent-foreground',
                            )}
                            onClick={() => setTaxIdType(option.value)}
                          >
                            {option.label}
                          </button>
                        ))}
                      </div>
                    ) : (
                      <Select
                        id="checkout-tax-id-type"
                        value={checkoutForm.payer.taxIdType ?? 'cpf'}
                        onValueChange={setTaxIdType}
                        name="tax_id_type"
                        options={taxIdTypeOptions}
                        disabled={checkoutProcessing}
                      />
                    )}
                  </div>

                  <div className="grid gap-2">
                    <Label htmlFor="checkout-tax-id">{t('billing.plans.taxIdLabel')}</Label>
                    <Input
                      id="checkout-tax-id"
                      value={checkoutForm.payer.taxId ?? ''}
                      onChange={(event) => updatePayer({ taxId: event.target.value })}
                      name="tax_id"
                      inputMode="numeric"
                      autoComplete="off"
                      spellCheck={false}
                      className="font-mono tabular-nums"
                      required={requiresPayerTaxFields}
                    />
                  </div>

                  <div className="grid gap-2">
                    <Label htmlFor="checkout-phone">{t('billing.plans.phoneLabel')}</Label>
                    <Input
                      id="checkout-phone"
                      value={checkoutForm.payer.phone ?? ''}
                      onChange={(event) => updatePayer({ phone: event.target.value })}
                      type="tel"
                      name="phone"
                      inputMode="tel"
                      autoComplete="tel"
                      required={requiresPayerTaxFields}
                    />
                  </div>

                  <div className="grid gap-2">
                    <Label htmlFor="checkout-country">{t('billing.plans.countryLabel')}</Label>
                    <Input
                      id="checkout-country"
                      value={checkoutForm.payer.country ?? ''}
                      onChange={(event) => updatePayer({ country: event.target.value })}
                      name="country"
                      autoComplete="country"
                      autoCapitalize="characters"
                      className="uppercase tabular-nums"
                      required={requiresPayerTaxFields}
                    />
                  </div>
                </div>
              </fieldset>
            ) : null}

            {checkoutError ? (
              <p className="text-sm font-medium text-destructive" role="alert">
                {checkoutError}
              </p>
            ) : null}

            <div className="grid gap-2">
              <div className="flex flex-wrap justify-end gap-2">
                <Button variant="outline" onClick={() => setCheckoutOpen(false)}>
                  {t('common.cancel')}
                </Button>
                <Button type="submit" disabled={!canSubmitCheckout}>
                  {submitButtonLabel}
                </Button>
              </div>
              <p className="flex items-center justify-end gap-1.5 text-xs text-muted-foreground">
                <Lock className="size-3.5 shrink-0" aria-hidden="true" />
                <span>
                  {isZeroPwywSelected
                    ? t('billing.rcd.ctaClickTriggerFree')
                    : t('billing.rcd.ctaClickTriggerPaid')}
                </span>
              </p>
            </div>
          </form>
        </Dialog>
      </div>
    </AppLayout>
  );
}

export default BillingPlans;
