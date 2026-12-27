<script setup lang="ts">
import { computed, reactive, ref, watch } from 'vue';
import { Head, Link, router } from '@inertiajs/vue3';
import {
  CalendarClock,
  CheckCircle2,
  CircleAlert,
  Lock,
  X,
} from 'lucide-vue-next';
import Alert from '@/components/ui/Alert.vue';
import AlertDescription from '@/components/ui/AlertDescription.vue';
import AlertTitle from '@/components/ui/AlertTitle.vue';
import Badge from '@/components/ui/Badge.vue';
import Button from '@/components/ui/Button.vue';
import Card from '@/components/ui/Card.vue';
import CardContent from '@/components/ui/CardContent.vue';
import CardDescription from '@/components/ui/CardDescription.vue';
import CardFooter from '@/components/ui/CardFooter.vue';
import CardHeader from '@/components/ui/CardHeader.vue';
import CardTitle from '@/components/ui/CardTitle.vue';
import Dialog from '@/components/ui/Dialog.vue';
import Input from '@/components/ui/Input.vue';
import Label from '@/components/ui/Label.vue';
import Select from '@/components/ui/Select.vue';
import BillingSubNav from '@/components/billing/BillingSubNav.vue';
import AppLayout from '@/layouts/AppLayout.vue';
import { useI18n } from '@/composables/useI18n';
import { useShell } from '@/composables/useShell';
import { minorUnitExponent } from '@/lib/i18n';
import { usePwywI18n } from '@/lib/i18n-pwyw';
import { csrfHeaders, extractErrorMessage } from '@/lib/webauthn';
import { trackEvent } from '@/lib/telemetry';
import type { SelectOption } from '@/components/ui';
import type {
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

const ACTIVE_SUBSCRIPTION_STATUSES = new Set([
  'active',
  'trialing',
  'past_due',
  'awaiting_mandate',
  'paused',
]);

const props = defineProps<BillingOverviewPageProps>();
const { t, formatMoney, locale } = useI18n();
const { tPwyw } = usePwywI18n();
const { activeFlags, activeExperiments, user } = useShell();

const taxIdTypeOptions = computed<SelectOption[]>(() => [
  { value: 'cpf', label: t('billing.taxIdType.cpf') },
  { value: 'cnpj', label: t('billing.taxIdType.cnpj') },
]);

function providerLabel(id: BillingProviderId): string {
  const key = `billing.provider.${id}`;
  const label = t(key);
  return label === key ? id : label;
}

function paymentMethodLabel(kind: PaymentMethodKindDto): string {
  return t(PAYMENT_METHOD_KEYS[kind]);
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

function providerKey(entry: ProviderCapabilityDto): string {
  return `${entry.provider}:${entry.environment}`;
}

const currentSubscription = computed<SubscriptionDto | null>(() => {
  const active = props.subscriptions.find((sub) =>
    ACTIVE_SUBSCRIPTION_STATUSES.has(sub.status),
  );
  return active ?? props.subscriptions[0] ?? null;
});

const initialProviderValue = (() => {
  const current = currentSubscription.value;
  if (current) {
    const match = props.providers.find(
      (entry) => entry.provider === current.provider && entry.environment === current.environment,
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
})();

const selectedProviderValue = ref(initialProviderValue);

const providerOptions = computed<SelectOption[]>(() =>
  props.providers.map((entry) => ({
    value: providerKey(entry),
    label: `${providerLabel(entry.provider)} · ${entry.environment}`,
  })),
);

const selectedProvider = computed<ProviderCapabilityDto | null>(
  () =>
    props.providers.find((entry) => providerKey(entry) === selectedProviderValue.value) ??
    null,
);

const capabilities = computed<ProviderCapabilities | null>(
  () => selectedProvider.value?.capabilities ?? null,
);

const taxIdPolicy = computed<TaxIdPolicy>(
  () => selectedProvider.value?.pixTaxIdPolicy ?? 'prohibited',
);

const collectsPayerTaxFields = computed(() => taxIdPolicy.value !== 'prohibited');
const requiresPayerTaxFields = computed(() => taxIdPolicy.value === 'required');

const selectedMethods = computed<PaymentMethodKindDto[]>(() =>
  capabilities.value ? supportedMethods(capabilities.value) : [],
);

const paymentMethodOptions = computed<SelectOption[]>(() =>
  selectedMethods.value.map((method) => ({
    value: method,
    label: paymentMethodLabel(method),
  })),
);

const canCheckout = computed(
  () => selectedProvider.value !== null && paymentMethodOptions.value.length > 0,
);

const pixAutoEnabled = computed(() => activeFlags.value['billing.pix_auto'] === true);

const pricingVariant = computed<string | null>(
  () => activeExperiments.value['pricing_cta_copy'] ?? null,
);

const activePlans = computed(() =>
  [...props.plans]
    .filter((plan) => plan.active)
    .sort((left, right) => left.sortOrder - right.sortOrder),
);

function activePricesForPlan(plan: PlanDto): PlanPriceDto[] {
  const provider = selectedProvider.value;
  if (!provider) {
    return plan.prices.filter((price) => price.active);
  }
  return plan.prices.filter(
    (price) =>
      price.active &&
      price.provider === provider.provider &&
      price.environment === provider.environment,
  );
}

const availableIntervals = computed<BillingIntervalDto[]>(() => {
  const present = new Set<BillingIntervalDto>();
  for (const plan of activePlans.value) {
    for (const price of activePricesForPlan(plan)) {
      present.add(price.interval);
    }
  }
  return INTERVAL_ORDER.filter((interval) => present.has(interval));
});

const hasRecurringAndOneTime = computed(() => {
  const hasOneTime = availableIntervals.value.includes('one_time');
  const hasRecurring = availableIntervals.value.some((interval) => interval !== 'one_time');
  return hasOneTime && hasRecurring;
});

function resolveDefaultInterval(intervals: readonly BillingIntervalDto[]): BillingIntervalFilter {
  if (intervals.includes('monthly') && intervals.includes('annually')) {
    return 'annually';
  }
  if (intervals.includes('one_time') && intervals.some((interval) => interval !== 'one_time')) {
    return 'all';
  }
  return intervals[0] ?? 'all';
}

const selectedInterval = ref<BillingIntervalFilter>(
  resolveDefaultInterval(availableIntervals.value),
);

watch(availableIntervals, (intervals) => {
  if (selectedInterval.value === 'all') {
    if (!intervals.includes('one_time') || !intervals.some((interval) => interval !== 'one_time')) {
      selectedInterval.value = resolveDefaultInterval(intervals);
    }
    return;
  }
  if (!intervals.includes(selectedInterval.value)) {
    selectedInterval.value = resolveDefaultInterval(intervals);
  }
});

const intervalToggleOptions = computed<BillingIntervalFilter[]>(() => {
  if (availableIntervals.value.length <= 1) {
    return [];
  }
  return hasRecurringAndOneTime.value
    ? [...availableIntervals.value, 'all']
    : [...availableIntervals.value];
});

const yearlySavingsPct = computed<number | null>(() => {
  let maxSavings = 0;
  for (const plan of activePlans.value) {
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
});

function providerPillLabel(entry: ProviderCapabilityDto): string {
  const sameProviderCount = props.providers.filter(
    (item) => item.provider === entry.provider,
  ).length;
  const name = providerLabel(entry.provider);
  return sameProviderCount > 1 ? `${name} · ${entry.environment}` : name;
}

/**
 * Price used for display and checkout. Respects the selected billing cycle,
 * falls back gracefully to a plan's available price (e.g., one-time PWYW) so
 * no plan disappears, and falls back to any active price when no provider is
 * configured.
 */
function priceFor(plan: PlanDto): PlanPriceDto | null {
  const provider = selectedProvider.value;
  if (!provider) {
    const active = plan.prices.filter((price) => price.active);
    const pool = active.length > 0 ? active : plan.prices;
    if (selectedInterval.value !== 'all') {
      const exact = pool.find((price) => price.interval === selectedInterval.value);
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
  if (selectedInterval.value !== 'all') {
    const exact = matching.find((price) => price.interval === selectedInterval.value);
    if (exact) {
      return exact;
    }
  }
  return matching[0] ?? null;
}

const planCards = computed<PlanCard[]>(() =>
  activePlans.value.map((plan) => ({ plan, price: priceFor(plan) })),
);

const paidPlanCards = computed<PlanCard[]>(() =>
  planCards.value.filter((card) => !card.plan.isFree),
);

const freePlanCards = computed<PlanCard[]>(() =>
  planCards.value.filter((card) => card.plan.isFree),
);

const showFreeStrip = computed(
  () => paidPlanCards.value.length > 0 && freePlanCards.value.length > 0,
);

const displayedMainPlanCards = computed<PlanCard[]>(() =>
  showFreeStrip.value ? paidPlanCards.value : planCards.value,
);

function featureEmphasisClass(index: number, total: number): string {
  if (index === 0 || (total > 1 && index === total - 1)) {
    return 'font-medium text-foreground';
  }
  return 'text-muted-foreground';
}

function intervalToggleLabel(option: BillingIntervalFilter): string {
  return t(`billing.rcd.interval.${option}`);
}

function intervalLabel(interval: BillingIntervalDto): string {
  return t(`billing.interval.${interval}`);
}

function isCurrentPlan(plan: PlanDto): boolean {
  return currentSubscription.value !== null && currentSubscription.value.planKey === plan.planKey;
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
    : card.plan.prices.some((p) => p.interval === 'one_time');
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
  if (canCheckout.value) {
    return true;
  }
  return isZeroEligiblePwyw(card.price);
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

function currencyPrefix(currency: string): string {
  const code = currency.trim().toUpperCase();
  try {
    const parts = new Intl.NumberFormat(locale.value.locale, {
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

/** Pro plan (or the first paid plan) that carries the A/B tested CTA copy. */
const experimentPlanKey = computed<string | null>(() => {
  const paid = activePlans.value.filter((plan) => !plan.isFree);
  const pro = paid.find((plan) => plan.planKey.toLowerCase().includes('pro'));
  return (pro ?? paid[0])?.planKey ?? null;
});

/**
 * Good-Better-Best featured plan: aligns with `experimentPlanKey` when an
 * experiment is active, picks the middle paid plan when `>=3` paid plans exist,
 * otherwise prefers `pro` or the highest-value non-free plan.
 */
const featuredPlanKey = computed<string | null>(() => {
  const paid = paidPlanCards.value;
  if (paid.length === 0) {
    return null;
  }
  if (pricingVariant.value !== null && experimentPlanKey.value !== null) {
    if (paid.some((card) => card.plan.planKey === experimentPlanKey.value)) {
      return experimentPlanKey.value;
    }
  }
  if (paid.length >= 3) {
    return paid[Math.floor(paid.length / 2)]?.plan.planKey ?? null;
  }
  const pro = paid.find((card) => card.plan.planKey.toLowerCase().includes('pro'));
  if (pro) {
    return pro.plan.planKey;
  }
  const byValue = [...paid].sort(
    (left, right) => (right.price?.amount.minorUnits ?? -1) - (left.price?.amount.minorUnits ?? -1),
  );
  return byValue[0]?.plan.planKey ?? null;
});

function isFeaturedPlan(plan: PlanDto): boolean {
  return featuredPlanKey.value !== null && plan.planKey === featuredPlanKey.value;
}

const checkoutEnabled = computed(() => props.providers.length > 0);

function checkoutButtonLabel(card: PlanCard): string {
  if (isPwywPrice(card.price) && canOpenCard(card)) {
    return tPwyw('billing.pwyw.chooseAmountCta');
  }
  if (isCurrentPlan(card.plan)) {
    return t('billing.common.currentPlan');
  }
  if (!checkoutEnabled.value) {
    return t('billing.plans.checkoutDisabledNoProvider');
  }
  return ctaLabel(card.plan);
}

function ctaLabel(plan: PlanDto): string {
  if (isCurrentPlan(plan)) {
    return t('billing.common.currentPlan');
  }
  if (pricingVariant.value !== null && plan.planKey === experimentPlanKey.value) {
    if (pricingVariant.value === 'control') {
      return t('billing.plans.ctaControl');
    }
    if (pricingVariant.value === 'variant_a') {
      return t('billing.plans.ctaVariantA');
    }
  }
  return t('billing.plans.choosePlan');
}

function trackCheckoutStarted(): void {
  if (pricingVariant.value === null) {
    return;
  }
  void fetch('/experiments/pricing_cta_copy/outcome', {
    method: 'POST',
    credentials: 'same-origin',
    headers: csrfHeaders(),
    body: JSON.stringify({ outcomeKey: 'checkout_started' }),
  }).catch(() => undefined);
}

const checkoutOpen = ref(false);
const checkoutProcessing = ref(false);
const checkoutError = ref<string | null>(null);
const selectedPlan = ref<PlanDto | null>(null);
const pwywAmountInput = ref('');
const payerFieldsExpanded = ref(true);
const pwywSuccessBanner = ref<{ planName: string; formattedAmount: string } | null>(null);

const selectedPrice = computed<PlanPriceDto | null>(() =>
  selectedPlan.value ? priceFor(selectedPlan.value) : null,
);

const isSelectedPwyw = computed(() => isPwywPrice(selectedPrice.value));

const checkoutForm = reactive({
  planKey: '',
  provider: '',
  environment: '',
  providerPriceId: '',
  interval: 'monthly' as BillingIntervalDto,
  amount: { minorUnits: 0, currency: 'USD' },
  paymentMethod: '' as PaymentMethodKindDto | '',
  successUrl: '',
  cancelUrl: '',
  payer: {
    email: '',
    name: '' as string | null,
    taxId: '' as string | null,
    taxIdType: 'cpf' as TaxIdType | null,
    phone: '' as string | null,
    zipCode: null as string | null,
    country: '' as string | null,
  },
});

const pwywCurrency = computed(
  () => selectedPrice.value?.amount.currency ?? checkoutForm.amount.currency,
);

const pwywMinPayableFloor = computed(() =>
  pwywCurrency.value.trim().toUpperCase() === 'BRL' ? 100 : 50,
);

const parsedPwywMinor = computed<number | null>(() => {
  if (!isSelectedPwyw.value) {
    return null;
  }
  return parseDecimalToMinor(pwywAmountInput.value, pwywCurrency.value);
});

watch(parsedPwywMinor, (value) => {
  if (value !== null && isSelectedPwyw.value) {
    checkoutForm.amount.minorUnits = value;
  }
});

const pwywValidationError = computed<string | null>(() => {
  const price = selectedPrice.value;
  if (!isPwywPrice(price)) {
    return null;
  }
  const parsed = parsedPwywMinor.value;
  if (parsed === null) {
    return tPwyw('billing.pwyw.validation.invalid');
  }
  const currency = price.amount.currency;
  if (parsed < price.minAmountMinor) {
    return tPwyw('billing.pwyw.validation.belowMin', {
      min: formatMoney({ minorUnits: price.minAmountMinor, currency }),
    });
  }
  if (price.maxAmountMinor !== null && parsed > price.maxAmountMinor) {
    return tPwyw('billing.pwyw.validation.aboveMax', {
      max: formatMoney({ minorUnits: price.maxAmountMinor, currency }),
    });
  }
  const floor = pwywMinPayableFloor.value;
  if (parsed >= 1 && parsed < floor) {
    return tPwyw('billing.pwyw.validation.belowFloor', {
      floor: formatMoney({ minorUnits: floor, currency }),
    });
  }
  return null;
});

const isZeroPwywSelected = computed<boolean>(() => {
  const price = selectedPrice.value;
  return isPwywPrice(price) && price.minAmountMinor === 0 && parsedPwywMinor.value === 0;
});

const pwywPresets = computed<number[]>(() => {
  const price = selectedPrice.value;
  if (!isPwywPrice(price)) {
    return [];
  }
  const suggested = price.amount.minorUnits;
  const floor = pwywMinPayableFloor.value;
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
    if (candidate >= 1 && candidate < floor) {
      continue;
    }
    if (seen.has(candidate)) {
      continue;
    }
    seen.add(candidate);
    filtered.push(candidate);
  }
  return filtered.sort((left, right) => left - right);
});

const canSubmitCheckout = computed<boolean>(() => {
  if (checkoutProcessing.value) {
    return false;
  }
  if (isSelectedPwyw.value) {
    if (pwywValidationError.value !== null || parsedPwywMinor.value === null) {
      return false;
    }
    if (isZeroPwywSelected.value) {
      return true;
    }
    return canCheckout.value && checkoutForm.paymentMethod !== '';
  }
  return canCheckout.value && checkoutForm.paymentMethod !== '';
});

const submitButtonLabel = computed<string>(() => {
  if (isZeroPwywSelected.value) {
    return tPwyw('billing.pwyw.submitFree');
  }
  if (isSelectedPwyw.value && parsedPwywMinor.value !== null && pwywValidationError.value === null) {
    return tPwyw('billing.pwyw.submitPaid', {
      amount: formatMoney({ minorUnits: parsedPwywMinor.value, currency: pwywCurrency.value }),
    });
  }
  return t('billing.plans.continueToPayment');
});

function selectPwywPreset(minorUnits: number): void {
  if (!selectedPrice.value) {
    return;
  }
  pwywAmountInput.value = formatMinorToInput(
    minorUnits,
    selectedPrice.value.amount.currency,
    locale.value.locale,
  );
  checkoutForm.amount.minorUnits = minorUnits;
  checkoutError.value = null;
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

function setTaxIdType(value: string | undefined): void {
  if (value === 'cpf' || value === 'cnpj') {
    checkoutForm.payer.taxIdType = value;
  }
}

function openCheckout(plan: PlanDto): void {
  const provider = selectedProvider.value;
  const price = priceFor(plan);
  if (!price || (!provider && !isZeroEligiblePwyw(price))) {
    return;
  }
  trackEvent('billing_plan_checkout_opened', {
    plan_key: plan.planKey,
    interval: price.interval,
    is_pwyw: isPwywPrice(price),
  });
  /** Only the experiment plan may be attributed to `pricing_cta_copy`. */
  if (plan.planKey === experimentPlanKey.value) {
    trackCheckoutStarted();
  }
  const baseUrl =
    typeof window !== 'undefined' ? window.location.origin : '';
  selectedPlan.value = plan;
  checkoutError.value = null;
  checkoutForm.planKey = plan.planKey;
  checkoutForm.provider = provider?.provider ?? price.provider;
  checkoutForm.environment = provider?.environment ?? price.environment;
  checkoutForm.providerPriceId = price.providerPriceId;
  checkoutForm.interval = price.interval;
  checkoutForm.amount = {
    minorUnits: price.amount.minorUnits,
    currency: price.amount.currency,
  };
  checkoutForm.paymentMethod = selectedMethods.value[0] ?? '';
  checkoutForm.successUrl = `${baseUrl}/billing/subscription`;
  checkoutForm.cancelUrl = `${baseUrl}/billing/plans`;
  const prefilledEmail = (user.value?.email ?? '').trim();
  const hasValidPrefilledEmail = prefilledEmail !== '' && prefilledEmail.includes('@');
  payerFieldsExpanded.value = !hasValidPrefilledEmail;
  checkoutForm.payer = {
    email: prefilledEmail,
    name: '',
    taxId: '',
    taxIdType: collectsPayerTaxFields.value ? 'cpf' : null,
    phone: '',
    zipCode: null,
    country: props.merchantCountry,
  };
  pwywAmountInput.value = isPwywPrice(price)
    ? formatMinorToInput(price.amount.minorUnits, price.amount.currency, locale.value.locale)
    : '';
  checkoutOpen.value = true;
}

async function submitCheckout(): Promise<void> {
  if (checkoutProcessing.value) {
    return;
  }
  if (isSelectedPwyw.value && (pwywValidationError.value !== null || parsedPwywMinor.value === null)) {
    return;
  }
  const zeroPwyw = isZeroPwywSelected.value;
  if (!zeroPwyw) {
    const email = checkoutForm.payer.email.trim();
    if (email === '' || !email.includes('@')) {
      payerFieldsExpanded.value = true;
    }
  }
  const amountMinorUnits =
    isSelectedPwyw.value && parsedPwywMinor.value !== null
      ? parsedPwywMinor.value
      : checkoutForm.amount.minorUnits;
  checkoutError.value = null;
  checkoutProcessing.value = true;
  trackEvent('billing_checkout_submitted', {
    plan_key: checkoutForm.planKey,
    interval: checkoutForm.interval,
    mode: zeroPwyw || amountMinorUnits === 0 ? 'free' : 'paid',
    currency: checkoutForm.amount.currency,
    amount_minor: amountMinorUnits,
    provider: zeroPwyw ? undefined : checkoutForm.provider,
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
      checkoutError.value = extractErrorMessage(payload, t('billing.plans.checkoutError'));
      return;
    }
    // Check `pwyw_zero` BEFORE `url` because zero-amount responses echo `success_url`.
    const rawStatus =
      typeof payload === 'object' && payload !== null
        ? ((payload as { raw_status?: unknown; rawStatus?: unknown }).raw_status ??
          (payload as { rawStatus?: unknown }).rawStatus)
        : undefined;
    if (rawStatus === 'pwyw_zero') {
      const planName = selectedPlan.value?.name ?? '';
      const formattedAmount = formatMoney({
        minorUnits: 0,
        currency: checkoutForm.amount.currency,
      });
      checkoutOpen.value = false;
      pwywSuccessBanner.value = { planName, formattedAmount };
      router.reload();
      return;
    }
    const rawUrl =
      typeof payload === 'object' &&
      payload !== null &&
      typeof (payload as { url?: unknown }).url === 'string'
        ? (payload as { url: string }).url.trim()
        : '';
    if (rawUrl !== '') {
      const targetUrl = safeRedirectUrl(rawUrl);
      if (!targetUrl) {
        checkoutError.value = t('billing.plans.checkoutError');
        return;
      }
      window.location.assign(targetUrl);
      return;
    }
    checkoutOpen.value = false;
    router.reload();
  } catch {
    checkoutError.value = t('billing.plans.checkoutError');
  } finally {
    checkoutProcessing.value = false;
  }
}
</script>

<template>
  <AppLayout max-width="6xl">
    <Head :title="t('billing.plans.title')" />

    <div class="flex flex-col gap-6">
      <header class="flex flex-col gap-3 sm:flex-row sm:items-start sm:justify-between">
        <div class="grid gap-1">
          <h1 class="text-2xl font-semibold tracking-tight">{{ t('billing.plans.title') }}</h1>
          <p class="text-sm text-muted-foreground">{{ t('billing.plans.description') }}</p>
        </div>

        <Link
          v-if="currentSubscription"
          href="/billing/subscription"
          class="inline-flex min-h-10 items-center justify-center gap-2 rounded-md border border-input bg-background px-4 text-sm font-medium text-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
        >
          <CalendarClock class="size-4" aria-hidden="true" />
          {{ t('nav.subscription') }}
        </Link>
      </header>

      <BillingSubNav />

      <Alert v-if="pwywSuccessBanner" variant="success" role="status" class="items-start">
        <CheckCircle2 class="mt-0.5 size-5 shrink-0 text-success" aria-hidden="true" />
        <div class="grid flex-1 gap-2">
          <AlertTitle>{{ tPwyw('billing.pwyw.successBannerTitle') }}</AlertTitle>
          <AlertDescription class="text-foreground/90">
            {{
              pwywSuccessBanner.planName
                ? tPwyw('billing.pwyw.successBannerDescription', {
                    plan: pwywSuccessBanner.planName,
                    amount: pwywSuccessBanner.formattedAmount,
                  })
                : tPwyw('billing.pwyw.successBannerDescriptionNoPlan', {
                    amount: pwywSuccessBanner.formattedAmount,
                  })
            }}
          </AlertDescription>
          <div class="flex flex-wrap gap-2 pt-1">
            <Link
              href="/billing/payments"
              class="inline-flex min-h-10 items-center justify-center rounded-md border border-input bg-background px-3 text-sm font-medium text-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
            >
              {{ tPwyw('billing.pwyw.successBannerPaymentsLink') }}
            </Link>
            <Link
              href="/billing"
              class="inline-flex min-h-10 items-center justify-center rounded-md border border-input bg-background px-3 text-sm font-medium text-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
            >
              {{ tPwyw('billing.pwyw.successBannerOverviewLink') }}
            </Link>
          </div>
        </div>
        <Button
          variant="ghost"
          size="icon"
          class="shrink-0"
          :aria-label="tPwyw('billing.pwyw.successBannerDismiss')"
          @click="pwywSuccessBanner = null"
        >
          <X class="size-4" aria-hidden="true" />
        </Button>
      </Alert>

      <Alert v-if="props.providers.length === 0" variant="warning" role="status">
        <CircleAlert class="mt-0.5 size-5 shrink-0 text-warning" aria-hidden="true" />
        <AlertDescription class="text-foreground/90">
          {{ t('billing.plans.noProviderNotice') }}
        </AlertDescription>
      </Alert>

      <section class="grid gap-4" aria-labelledby="billing-plans-heading">
        <div class="flex flex-wrap items-center justify-between gap-3">
          <div class="flex flex-wrap items-center gap-2">
            <h2 id="billing-plans-heading" class="text-lg font-semibold tracking-tight">
              {{ t('nav.plans') }}
            </h2>
            <Badge v-if="pixAutoEnabled" variant="info">{{ t('billing.plans.pixAutoBadge') }}</Badge>
            <Badge v-if="pricingVariant" variant="secondary">
              {{ t('billing.plans.experimentBadge', { variant: pricingVariant }) }}
            </Badge>
          </div>

          <div
            v-if="intervalToggleOptions.length > 0 || props.providers.length > 1"
            role="region"
            :aria-label="t('billing.rcd.controlsAria')"
            class="flex flex-wrap items-center gap-2"
          >
            <div
              v-if="intervalToggleOptions.length > 0"
              role="group"
              :aria-label="t('billing.rcd.intervalGroupAria')"
              class="inline-flex flex-wrap items-center gap-1 rounded-lg border border-border bg-muted/40 p-1"
            >
              <button
                v-for="option in intervalToggleOptions"
                :key="option"
                type="button"
                :aria-pressed="selectedInterval === option"
                class="inline-flex min-h-10 items-center gap-1.5 whitespace-nowrap rounded-md px-3 text-sm font-medium transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
                :class="
                  selectedInterval === option
                    ? 'bg-background font-semibold text-foreground'
                    : 'text-muted-foreground hover:text-foreground'
                "
                @click="selectedInterval = option"
              >
                <span>{{ intervalToggleLabel(option) }}</span>
                <Badge
                  v-if="option === 'annually' && yearlySavingsPct !== null"
                  variant="success"
                  class="tabular-nums"
                >
                  {{ t('billing.rcd.saveBadge', { pct: yearlySavingsPct }) }}
                </Badge>
              </button>
            </div>

            <div
              v-if="props.providers.length > 1 && props.providers.length <= 5"
              role="group"
              :aria-label="t('billing.rcd.providerGroupAria')"
              class="inline-flex flex-wrap items-center gap-1 rounded-lg border border-border bg-muted/40 p-1"
            >
              <button
                v-for="entry in props.providers"
                :key="providerKey(entry)"
                type="button"
                :aria-pressed="selectedProviderValue === providerKey(entry)"
                class="inline-flex min-h-10 items-center whitespace-nowrap rounded-md px-3 text-sm font-medium transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
                :class="
                  selectedProviderValue === providerKey(entry)
                    ? 'bg-background font-semibold text-foreground'
                    : 'text-muted-foreground hover:text-foreground'
                "
                @click="selectedProviderValue = providerKey(entry)"
              >
                {{ providerPillLabel(entry) }}
              </button>
            </div>

            <div v-else-if="props.providers.length > 5" class="min-w-44">
              <Label for="billing-provider" class="sr-only">
                {{ t('billing.plans.selectProviderLabel') }}
              </Label>
              <Select
                id="billing-provider"
                v-model="selectedProviderValue"
                name="provider"
                :options="providerOptions"
                :placeholder="t('billing.plans.selectProviderPlaceholder')"
              />
            </div>
          </div>
        </div>

        <p v-if="activePlans.length === 0" class="text-sm text-muted-foreground">
          {{ t('common.empty') }}
        </p>

        <template v-else>
          <div class="grid gap-4 md:grid-cols-2 xl:grid-cols-3">
            <Card
              v-for="card in displayedMainPlanCards"
              :key="card.plan.id"
              class="flex min-w-0 flex-col"
              :class="
                isFeaturedPlan(card.plan)
                  ? 'border-primary shadow-none ring-1 ring-primary/20'
                  : undefined
              "
            >
              <CardHeader>
                <div class="flex flex-wrap items-center gap-2">
                  <CardTitle as="h3">{{ card.plan.name }}</CardTitle>
                  <Badge v-if="isFeaturedPlan(card.plan)" variant="default">
                    {{ t('billing.rcd.mostPopular') }}
                  </Badge>
                  <Badge v-if="isCurrentPlan(card.plan)" variant="success">
                    <CheckCircle2 class="size-3.5 shrink-0" aria-hidden="true" />
                    {{ t('billing.common.currentPlan') }}
                  </Badge>
                  <Badge v-if="isUnlockedOneTimePlan(card)" variant="success">
                    <CheckCircle2 class="size-3.5 shrink-0" aria-hidden="true" />
                    {{ tPwyw('billing.pwyw.unlockedBadge') }}
                  </Badge>
                  <Badge v-if="isPwywPrice(card.price)" variant="info">
                    {{ tPwyw('billing.pwyw.badge') }}
                  </Badge>
                </div>
                <CardDescription>{{ card.plan.description ?? '' }}</CardDescription>
              </CardHeader>

              <CardContent class="grid flex-1 gap-4">
                <div class="grid gap-1">
                  <template v-if="card.price">
                    <p class="flex flex-wrap items-baseline gap-2">
                      <span class="text-2xl font-semibold tabular-nums">
                        {{ formatMoney(card.price.amount) }}
                      </span>
                      <span class="text-sm text-muted-foreground">
                        {{ intervalLabel(card.price.interval) }}
                      </span>
                    </p>
                    <p
                      v-if="isPwywPrice(card.price)"
                      class="text-xs text-muted-foreground tabular-nums"
                    >
                      {{
                        tPwyw('billing.pwyw.suggestedFrom', {
                          min: formatMoney({
                            minorUnits: card.price.minAmountMinor,
                            currency: card.price.amount.currency,
                          }),
                        })
                      }}
                    </p>
                  </template>
                  <p v-else-if="card.plan.isFree" class="text-2xl font-semibold tabular-nums">
                    {{ t('billing.common.free') }}
                  </p>
                  <p v-else class="text-sm text-muted-foreground">
                    {{ t('billing.plans.notAvailableFromProvider') }}
                  </p>
                </div>

                <ul v-if="card.plan.features.length > 0" class="grid gap-2">
                  <li
                    v-for="(feature, featureIndex) in card.plan.features"
                    :key="feature"
                    class="flex items-start gap-2 text-sm"
                    :class="featureEmphasisClass(featureIndex, card.plan.features.length)"
                  >
                    <CheckCircle2
                      class="mt-0.5 size-4 shrink-0"
                      :class="
                        featureIndex === 0 ||
                        (card.plan.features.length > 1 &&
                          featureIndex === card.plan.features.length - 1)
                          ? 'text-success'
                          : 'text-muted-foreground'
                      "
                      aria-hidden="true"
                    />
                    <span>{{ feature }}</span>
                  </li>
                </ul>
              </CardContent>

              <CardFooter class="mt-auto flex-col items-stretch gap-2">
                <Button
                  v-if="card.price && !card.plan.isFree"
                  class="h-auto min-h-10 w-full whitespace-normal py-2 text-center leading-snug"
                  :variant="isFeaturedPlan(card.plan) ? 'default' : 'outline'"
                  :disabled="!canOpenCard(card) || (!isPwywPrice(card.price) && isCurrentPlan(card.plan))"
                  @click="openCheckout(card.plan)"
                >
                  {{ checkoutButtonLabel(card) }}
                  <span class="sr-only">{{ card.plan.name }}</span>
                </Button>
                <Button
                  v-else-if="card.plan.isFree"
                  class="h-auto min-h-10 w-full whitespace-normal py-2 text-center leading-snug"
                  variant="outline"
                  disabled
                >
                  {{ t('billing.common.included') }}
                </Button>
                <Button
                  v-else
                  class="h-auto min-h-10 w-full whitespace-normal py-2 text-center leading-snug"
                  variant="outline"
                  disabled
                >
                  {{ t('billing.common.unavailable') }}
                </Button>
                <p
                  v-if="!card.plan.isFree && !canCheckout && !isZeroEligiblePwyw(card.price)"
                  class="text-xs text-muted-foreground"
                >
                  {{ t('billing.plans.noProviderCheckoutHint') }}
                </p>
              </CardFooter>
            </Card>
          </div>

          <div
            v-if="showFreeStrip"
            class="grid gap-3 rounded-xl border border-border bg-muted/30 p-4 sm:p-5"
          >
            <div class="grid gap-0.5">
              <h3 class="text-sm font-semibold text-foreground">
                {{ t('billing.rcd.freeStripHeading') }}
              </h3>
              <p class="text-xs text-muted-foreground">
                {{ t('billing.rcd.freeStripDescription') }}
              </p>
            </div>

            <div
              v-for="card in freePlanCards"
              :key="card.plan.id"
              class="flex flex-col gap-3 border-t border-border pt-3 sm:flex-row sm:items-center sm:justify-between"
            >
              <div class="grid gap-1">
                <div class="flex flex-wrap items-center gap-2">
                  <p class="text-sm font-semibold text-foreground">{{ card.plan.name }}</p>
                  <Badge variant="outline">{{ t('billing.common.free') }}</Badge>
                  <Badge v-if="isCurrentPlan(card.plan)" variant="success">
                    <CheckCircle2 class="size-3.5 shrink-0" aria-hidden="true" />
                    {{ t('billing.common.currentPlan') }}
                  </Badge>
                </div>
                <p v-if="card.plan.description" class="text-xs text-muted-foreground">
                  {{ card.plan.description }}
                </p>
                <p v-if="card.plan.features.length > 0" class="text-xs text-muted-foreground">
                  {{ card.plan.features.join(' · ') }}
                </p>
              </div>
              <Button variant="outline" disabled class="shrink-0 sm:self-center">
                {{ t('billing.common.included') }}
              </Button>
            </div>
          </div>
        </template>

        <div v-if="props.providers.length > 0" class="flex justify-start">
          <Link
            href="/billing"
            class="inline-flex min-h-10 items-center rounded-sm text-xs font-medium text-muted-foreground underline-offset-4 transition-colors hover:text-foreground hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
          >
            {{ t('billing.rcd.providerTechnicalLink') }}
          </Link>
        </div>
      </section>

      <Dialog
        v-model:open="checkoutOpen"
        :title="
          selectedPlan
            ? t('billing.plans.checkoutTitle', { plan: selectedPlan.name })
            : t('billing.plans.checkoutTitleDefault')
        "
        :description="t('billing.plans.checkoutDescription')"
      >
        <form class="grid gap-4" novalidate @submit.prevent="submitCheckout">
          <div v-if="selectedPlan" class="rounded-lg border border-border p-3 text-sm">
            <p class="font-medium">{{ selectedPlan.name }}</p>
            <p class="text-muted-foreground">
              <span v-if="selectedProvider" class="tabular-nums">
                {{ providerLabel(selectedProvider.provider) }}
              </span>
              <span v-else-if="selectedPrice" class="tabular-nums">
                {{ providerLabel(selectedPrice.provider) }}
              </span>
              <span v-if="selectedPrice" class="ms-2 tabular-nums">
                {{
                  formatMoney(
                    isSelectedPwyw && parsedPwywMinor !== null && pwywValidationError === null
                      ? { minorUnits: parsedPwywMinor, currency: selectedPrice.amount.currency }
                      : selectedPrice.amount,
                  )
                }}
                · {{ intervalLabel(selectedPrice.interval) }}
              </span>
            </p>
          </div>

          <div v-if="isSelectedPwyw && selectedPrice" class="grid gap-3">
            <div
              v-if="pwywPresets.length > 0"
              role="group"
              :aria-label="tPwyw('billing.pwyw.presetGroupLabel')"
              class="flex flex-wrap gap-2"
            >
              <button
                v-for="preset in pwywPresets"
                :key="preset"
                type="button"
                :aria-pressed="parsedPwywMinor === preset"
                :disabled="checkoutProcessing"
                class="inline-flex min-h-10 items-center gap-1.5 rounded-md border px-3 text-sm font-medium tabular-nums transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background disabled:pointer-events-none disabled:opacity-50"
                :class="
                  parsedPwywMinor === preset
                    ? 'border-primary bg-primary text-primary-foreground'
                    : 'border-input bg-background text-foreground hover:bg-accent hover:text-accent-foreground'
                "
                @click="selectPwywPreset(preset)"
              >
                <span>
                  {{
                    preset === 0
                      ? tPwyw('billing.pwyw.presetFree')
                      : formatMoney({ minorUnits: preset, currency: selectedPrice.amount.currency })
                  }}
                </span>
                <span
                  v-if="preset === selectedPrice.amount.minorUnits && preset !== 0"
                  class="text-xs font-normal opacity-80"
                >
                  · {{ tPwyw('billing.pwyw.presetSuggested') }}
                </span>
              </button>
            </div>

            <div class="grid gap-2">
              <Label for="checkout-pwyw-amount">{{ tPwyw('billing.pwyw.amountLabel') }}</Label>
              <div
                class="flex min-h-10 items-center rounded-md border border-input bg-background shadow-sm focus-within:ring-2 focus-within:ring-ring focus-within:ring-offset-2 focus-within:ring-offset-background has-[[aria-invalid=true]]:border-destructive"
              >
                <span
                  aria-hidden="true"
                  class="select-none border-e border-input px-3 text-sm font-medium text-muted-foreground"
                >
                  {{ currencyPrefix(selectedPrice.amount.currency) }}
                </span>
                <Input
                  id="checkout-pwyw-amount"
                  v-model="pwywAmountInput"
                  type="text"
                  name="pwyw_amount"
                  inputmode="decimal"
                  autocomplete="off"
                  spellcheck="false"
                  class="border-0 bg-transparent shadow-none tabular-nums focus-visible:ring-0 focus-visible:ring-offset-0"
                  :aria-invalid="pwywValidationError !== null ? 'true' : undefined"
                  :aria-describedby="
                    pwywValidationError !== null
                      ? 'checkout-pwyw-range checkout-pwyw-error'
                      : 'checkout-pwyw-range'
                  "
                  :disabled="checkoutProcessing"
                />
              </div>
              <p id="checkout-pwyw-range" class="text-xs text-muted-foreground tabular-nums">
                {{
                  selectedPrice.maxAmountMinor !== null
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
                      })
                }}
              </p>
              <p
                v-if="pwywValidationError"
                id="checkout-pwyw-error"
                class="text-sm font-medium text-destructive"
                role="alert"
              >
                {{ pwywValidationError }}
              </p>
            </div>
          </div>

          <Alert v-if="isZeroPwywSelected" variant="success" role="status">
            <CheckCircle2 class="mt-0.5 size-4 shrink-0 text-success" aria-hidden="true" />
            <div class="grid gap-1">
              <AlertTitle>{{ tPwyw('billing.pwyw.freeCalloutTitle') }}</AlertTitle>
              <AlertDescription class="text-foreground/90">
                {{ tPwyw('billing.pwyw.freeCalloutBody') }}
              </AlertDescription>
            </div>
          </Alert>

          <div v-if="!isZeroPwywSelected" class="grid gap-2">
            <Label :for="paymentMethodOptions.length > 5 ? 'checkout-payment-method' : undefined">
              {{ t('billing.plans.paymentMethodLabel') }}
            </Label>
            <div
              v-if="paymentMethodOptions.length > 0 && paymentMethodOptions.length <= 5"
              role="group"
              :aria-label="t('billing.rcd.paymentMethodGroupAria')"
              class="flex flex-wrap gap-2"
            >
              <button
                v-for="option in paymentMethodOptions"
                :key="option.value"
                type="button"
                :aria-pressed="checkoutForm.paymentMethod === option.value"
                :disabled="checkoutProcessing"
                class="inline-flex min-h-10 items-center rounded-md border px-3 text-sm font-medium transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background disabled:pointer-events-none disabled:opacity-50"
                :class="
                  checkoutForm.paymentMethod === option.value
                    ? 'border-primary bg-primary text-primary-foreground'
                    : 'border-input bg-background text-foreground hover:bg-accent hover:text-accent-foreground'
                "
                @click="checkoutForm.paymentMethod = option.value as PaymentMethodKindDto"
              >
                {{ option.label }}
              </button>
            </div>
            <Select
              v-else
              id="checkout-payment-method"
              v-model="checkoutForm.paymentMethod"
              name="payment_method"
              :options="paymentMethodOptions"
              :placeholder="t('billing.plans.paymentMethodPlaceholder')"
              :disabled="checkoutProcessing || paymentMethodOptions.length === 0"
            />
          </div>

          <div
            v-if="!payerFieldsExpanded && checkoutForm.payer.email.trim() !== ''"
            class="flex items-center justify-between gap-2 rounded-lg border border-border bg-muted/30 px-3 py-2 text-sm"
          >
            <p class="min-w-0 truncate text-foreground">
              {{ t('billing.rcd.checkoutPayerSummary', { email: checkoutForm.payer.email }) }}
            </p>
            <Button
              type="button"
              variant="ghost"
              size="sm"
              class="shrink-0"
              @click="payerFieldsExpanded = true"
            >
              {{ t('billing.rcd.checkoutPayerEdit') }}
            </Button>
          </div>

          <template v-else>
            <div class="grid gap-2">
              <Label for="checkout-email">{{ t('auth.email') }}</Label>
              <Input
                id="checkout-email"
                v-model="checkoutForm.payer.email"
                type="email"
                name="email"
                inputmode="email"
                autocomplete="email"
                autocapitalize="none"
                spellcheck="false"
                :required="!isZeroPwywSelected"
                :aria-describedby="isZeroPwywSelected ? 'checkout-email-optional-hint' : undefined"
              />
              <p
                v-if="isZeroPwywSelected"
                id="checkout-email-optional-hint"
                class="text-xs text-muted-foreground"
              >
                {{ tPwyw('billing.pwyw.emailOptionalHint') }}
              </p>
            </div>

            <div class="grid gap-2">
              <Label for="checkout-name">{{ isZeroPwywSelected ? tPwyw('billing.pwyw.nameOptional') : t('billing.plans.nameOptional') }}</Label>
              <Input
                id="checkout-name"
                :model-value="checkoutForm.payer.name ?? ''"
                name="name"
                autocomplete="name"
                @update:model-value="
                  (value) => {
                    checkoutForm.payer.name = String(value);
                  }
                "
              />
            </div>
          </template>

          <fieldset
            v-if="collectsPayerTaxFields && !isZeroPwywSelected"
            class="grid gap-4 rounded-lg border border-border p-4"
          >
            <legend class="px-1 text-sm font-medium">
              {{ t('billing.plans.taxDetailsLegend') }}
              <span v-if="requiresPayerTaxFields" class="text-destructive">*</span>
            </legend>
            <p id="checkout-tax-hint" class="text-sm text-muted-foreground">
              {{
                requiresPayerTaxFields
                  ? t('billing.plans.taxDetailsRequiredHint')
                  : t('billing.plans.taxDetailsOptionalHint')
              }}
            </p>

            <div class="grid gap-4 sm:grid-cols-2">
              <div class="grid gap-2">
                <Label :for="taxIdTypeOptions.length > 5 ? 'checkout-tax-id-type' : undefined">
                  {{ t('billing.plans.taxIdTypeLabel') }}
                </Label>
                <div
                  v-if="taxIdTypeOptions.length <= 5"
                  role="group"
                  :aria-label="t('billing.rcd.taxIdTypeGroupAria')"
                  class="flex flex-wrap gap-2"
                >
                  <button
                    v-for="option in taxIdTypeOptions"
                    :key="option.value"
                    type="button"
                    :aria-pressed="(checkoutForm.payer.taxIdType ?? 'cpf') === option.value"
                    :disabled="checkoutProcessing"
                    class="inline-flex min-h-10 items-center rounded-md border px-3 text-sm font-medium transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background disabled:pointer-events-none disabled:opacity-50"
                    :class="
                      (checkoutForm.payer.taxIdType ?? 'cpf') === option.value
                        ? 'border-primary bg-primary text-primary-foreground'
                        : 'border-input bg-background text-foreground hover:bg-accent hover:text-accent-foreground'
                    "
                    @click="setTaxIdType(option.value)"
                  >
                    {{ option.label }}
                  </button>
                </div>
                <Select
                  v-else
                  id="checkout-tax-id-type"
                  :model-value="checkoutForm.payer.taxIdType ?? 'cpf'"
                  name="tax_id_type"
                  :options="taxIdTypeOptions"
                  :disabled="checkoutProcessing"
                  @update:model-value="setTaxIdType"
                />
              </div>

              <div class="grid gap-2">
                <Label for="checkout-tax-id">{{ t('billing.plans.taxIdLabel') }}</Label>
                <Input
                  id="checkout-tax-id"
                  :model-value="checkoutForm.payer.taxId ?? ''"
                  name="tax_id"
                  inputmode="numeric"
                  autocomplete="off"
                  spellcheck="false"
                  class="font-mono tabular-nums"
                  :required="requiresPayerTaxFields"
                  @update:model-value="
                    (value) => {
                      checkoutForm.payer.taxId = String(value);
                    }
                  "
                />
              </div>

              <div class="grid gap-2">
                <Label for="checkout-phone">{{ t('billing.plans.phoneLabel') }}</Label>
                <Input
                  id="checkout-phone"
                  :model-value="checkoutForm.payer.phone ?? ''"
                  type="tel"
                  name="phone"
                  inputmode="tel"
                  autocomplete="tel"
                  :required="requiresPayerTaxFields"
                  @update:model-value="
                    (value) => {
                      checkoutForm.payer.phone = String(value);
                    }
                  "
                />
              </div>

              <div class="grid gap-2">
                <Label for="checkout-country">{{ t('billing.plans.countryLabel') }}</Label>
                <Input
                  id="checkout-country"
                  :model-value="checkoutForm.payer.country ?? ''"
                  name="country"
                  autocomplete="country"
                  autocapitalize="characters"
                  class="uppercase tabular-nums"
                  :required="requiresPayerTaxFields"
                  @update:model-value="
                    (value) => {
                      checkoutForm.payer.country = String(value);
                    }
                  "
                />
              </div>
            </div>
          </fieldset>

          <p
            v-if="checkoutError"
            class="text-sm font-medium text-destructive"
            role="alert"
          >
            {{ checkoutError }}
          </p>

          <div class="grid gap-2">
            <div class="flex flex-wrap justify-end gap-2">
              <Button variant="outline" @click="checkoutOpen = false">{{ t('common.cancel') }}</Button>
              <Button
                type="submit"
                :disabled="!canSubmitCheckout"
              >
                {{ submitButtonLabel }}
              </Button>
            </div>
            <p class="flex items-center justify-end gap-1.5 text-xs text-muted-foreground">
              <Lock class="size-3.5 shrink-0" aria-hidden="true" />
              <span>
                {{
                  isZeroPwywSelected
                    ? t('billing.rcd.ctaClickTriggerFree')
                    : t('billing.rcd.ctaClickTriggerPaid')
                }}
              </span>
            </p>
          </div>
        </form>
      </Dialog>
    </div>
  </AppLayout>
</template>
