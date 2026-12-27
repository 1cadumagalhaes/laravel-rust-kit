<script setup lang="ts">
import { computed, nextTick, ref, watch } from 'vue';
import { Head, Link, router } from '@inertiajs/vue3';
import {
  ArrowLeft,
  Check,
  CheckCircle2,
  CircleAlert,
  Clock,
  Copy,
  Loader2,
  QrCode,
  ShieldCheck,
} from 'lucide-vue-next';
import PublicLayout from '@/layouts/PublicLayout.vue';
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
import Input from '@/components/ui/Input.vue';
import Label from '@/components/ui/Label.vue';
import Select from '@/components/ui/Select.vue';
import Separator from '@/components/ui/Separator.vue';
import type { SelectOption } from '@/components/ui';
import { useI18n } from '@/composables/useI18n';
import { minorUnitExponent } from '@/lib/i18n';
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

interface PixOutcome {
  leadId: string;
  status: string;
  thanksUrl: string | null;
  qrCode: string;
}

const props = defineProps<PublicCheckoutPageProps>();
const { t, formatMoney, formatDate, locale } = useI18n();

function providerLabel(id: BillingProviderId): string {
  switch (id) {
    case 'stripe':
      return t('billing.provider.stripe');
    case 'polar':
      return t('billing.provider.polar');
    case 'abacate_pay':
      return t('billing.provider.abacate_pay');
    case 'woovi':
      return t('billing.provider.woovi');
    default:
      return id;
  }
}

function paymentMethodLabel(kind: PaymentMethodKindDto): string {
  switch (kind) {
    case 'card':
      return t('public.checkout.paymentMethod.card');
    case 'pix_automatico':
      return t('public.checkout.paymentMethod.pix_automatico');
    case 'pix_manual':
      return t('public.checkout.paymentMethod.pix_manual');
    case 'boleto':
      return t('public.checkout.paymentMethod.boleto');
    case 'other':
      return t('public.checkout.paymentMethod.other');
    default:
      return kind;
  }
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

function isSafeLocalPath(raw: unknown): raw is string {
  if (typeof raw !== 'string') {
    return false;
  }
  const trimmed = raw.trim();
  if (
    trimmed === '' ||
    !trimmed.startsWith('/') ||
    trimmed.startsWith('//') ||
    trimmed.includes('\\') ||
    /[\u0000-\u001f\u007f]/.test(trimmed)
  ) {
    return false;
  }
  return true;
}

function isSafeExternalOrLocalUrl(raw: unknown): raw is string {
  if (typeof raw !== 'string') {
    return false;
  }
  const trimmed = raw.trim();
  if (trimmed === '' || trimmed.includes('\\') || /[\u0000-\u001f\u007f]/.test(trimmed)) {
    return false;
  }
  if (isSafeLocalPath(trimmed)) {
    return true;
  }
  if (trimmed.startsWith('//')) {
    return false;
  }
  try {
    const parsed = new URL(trimmed);
    return parsed.protocol === 'https:' || parsed.protocol === 'http:';
  } catch {
    return false;
  }
}

function hasActivePrice(plan: PublicCheckoutPlanDto): boolean {
  return plan.prices.some((price) => price.active);
}

function activePricesFor(plan: PublicCheckoutPlanDto): PlanPriceDto[] {
  return plan.prices.filter((price) => price.active);
}

function primaryPriceFor(plan: PublicCheckoutPlanDto): PlanPriceDto | null {
  return activePricesFor(plan)[0] ?? plan.prices[0] ?? null;
}

/* -------------------------------------------------------------------------- */
/* State A — Thank-you / Grant view                                           */
/* -------------------------------------------------------------------------- */

const grantStatusMeta = computed<{
  variant: 'success' | 'warning' | 'destructive' | 'secondary';
  label: string;
  subtitle: string;
}>(() => {
  const status = props.grant?.status ?? '';
  switch (status) {
    case 'granted':
      return {
        variant: 'success',
        label: t('public.checkout.thanks.status.granted'),
        subtitle: t('public.checkout.thanks.subtitleGranted'),
      };
    case 'paid':
      return {
        variant: 'success',
        label: t('public.checkout.thanks.status.paid'),
        subtitle: t('public.checkout.thanks.subtitlePaid'),
      };
    case 'pending':
      return {
        variant: 'warning',
        label: t('public.checkout.thanks.status.pending'),
        subtitle: t('public.checkout.thanks.subtitlePending'),
      };
    case 'failed':
      return {
        variant: 'destructive',
        label: t('public.checkout.thanks.status.failed'),
        subtitle: t('public.checkout.thanks.subtitleFailed'),
      };
    default:
      return {
        variant: 'secondary',
        label: status,
        subtitle: t('public.checkout.thanks.subtitlePending'),
      };
  }
});

/* -------------------------------------------------------------------------- */
/* State B — Guest checkout state                                             */
/* -------------------------------------------------------------------------- */

const initialPlan =
  props.plans.find((plan) => hasActivePrice(plan)) ?? props.plans[0] ?? null;

const selectedPlanId = ref<string>(initialPlan?.id ?? '');
const selectedPriceId = ref<string>(
  initialPlan ? (primaryPriceFor(initialPlan)?.id ?? '') : '',
);
const selectedProviderValue = ref<string>('');
const selectedPaymentMethod = ref<string>('');
const pwywAmountInput = ref<string>('');
const email = ref<string>('');
const name = ref<string>('');
const marketingConsent = ref<boolean>(false);

const emailDirty = ref(false);
const amountDirty = ref(false);
const submitAttempted = ref(false);
const submitting = ref(false);
const submitError = ref<string | null>(null);
const pixOutcome = ref<PixOutcome | null>(null);
const pixCopied = ref(false);

const selectedPlan = computed<PublicCheckoutPlanDto | null>(
  () => props.plans.find((plan) => plan.id === selectedPlanId.value) ?? null,
);

const availablePrices = computed<PlanPriceDto[]>(() => {
  if (!selectedPlan.value) {
    return [];
  }
  const active = activePricesFor(selectedPlan.value);
  return active.length > 0 ? active : selectedPlan.value.prices;
});

const selectedPrice = computed<PlanPriceDto | null>(
  () =>
    availablePrices.value.find((price) => price.id === selectedPriceId.value) ??
    availablePrices.value[0] ??
    null,
);

const priceOptions = computed<SelectOption[]>(() =>
  availablePrices.value.map((price) => ({
    value: price.id,
    label: `${formatMoney(price.amount)} · ${providerLabel(price.provider)} (${price.environment})`,
  })),
);

const isPwyw = computed<boolean>(
  () => selectedPrice.value?.pricingMode === 'pay_what_you_want',
);

const activeCurrency = computed<string>(
  () => selectedPrice.value?.amount.currency ?? props.defaultCurrency ?? 'USD',
);

const minPayableFloor = computed<number>(() =>
  activeCurrency.value.trim().toUpperCase() === 'BRL' ? 100 : 50,
);

const parsedPwywMinor = computed<number | null>(() => {
  if (!isPwyw.value) {
    return null;
  }
  return parseDecimalToMinor(pwywAmountInput.value, activeCurrency.value);
});

const effectiveAmountMinor = computed<number | null>(() => {
  if (!selectedPrice.value) {
    return null;
  }
  if (isPwyw.value) {
    return parsedPwywMinor.value;
  }
  return selectedPrice.value.amount.minorUnits;
});

const isFreeAccess = computed<boolean>(
  () =>
    isPwyw.value &&
    selectedPrice.value !== null &&
    selectedPrice.value.minAmountMinor === 0 &&
    parsedPwywMinor.value === 0,
);

const isPaid = computed<boolean>(
  () => effectiveAmountMinor.value !== null && effectiveAmountMinor.value > 0,
);

const pwywPresets = computed<number[]>(() => {
  const price = selectedPrice.value;
  if (!price || price.pricingMode !== 'pay_what_you_want') {
    return [];
  }
  const suggested = price.amount.minorUnits;
  const floor = minPayableFloor.value;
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

function presetLabel(minorUnits: number): string {
  const amount = formatMoney({ minorUnits, currency: activeCurrency.value });
  if (minorUnits === 0) {
    return t('public.checkout.presetFree', { amount });
  }
  if (
    selectedPrice.value &&
    minorUnits === selectedPrice.value.amount.minorUnits &&
    minorUnits > 0
  ) {
    return t('public.checkout.presetSuggested', { amount });
  }
  return amount;
}

const amountHint = computed<string>(() => {
  const price = selectedPrice.value;
  if (!price || !isPwyw.value) {
    return '';
  }
  const minFormatted = formatMoney({
    minorUnits: price.minAmountMinor,
    currency: activeCurrency.value,
  });
  if (price.maxAmountMinor !== null) {
    const maxFormatted = formatMoney({
      minorUnits: price.maxAmountMinor,
      currency: activeCurrency.value,
    });
    return t('public.checkout.amountHintMinMax', {
      min: minFormatted,
      max: maxFormatted,
    });
  }
  return t('public.checkout.amountHintMin', { min: minFormatted });
});

const rawAmountError = computed<string | null>(() => {
  const price = selectedPrice.value;
  if (!price || !isPwyw.value) {
    return null;
  }
  const parsed = parsedPwywMinor.value;
  if (parsed === null) {
    return t('public.checkout.validation.amountInvalid');
  }
  const currency = activeCurrency.value;
  if (parsed < price.minAmountMinor) {
    return t('public.checkout.validation.amountBelowMin', {
      min: formatMoney({ minorUnits: price.minAmountMinor, currency }),
    });
  }
  if (price.maxAmountMinor !== null && parsed > price.maxAmountMinor) {
    return t('public.checkout.validation.amountAboveMax', {
      max: formatMoney({ minorUnits: price.maxAmountMinor, currency }),
    });
  }
  const floor = minPayableFloor.value;
  if (parsed >= 1 && parsed < floor) {
    return t('public.checkout.validation.amountBelowFloor', {
      min: formatMoney({ minorUnits: floor, currency }),
    });
  }
  return null;
});

const amountError = computed<string | null>(() =>
  amountDirty.value || submitAttempted.value ? rawAmountError.value : null,
);

const rawEmailError = computed<string | null>(() => {
  const trimmed = email.value.trim();
  if (trimmed === '') {
    return t('public.checkout.validation.emailRequired');
  }
  if (!isValidEmail(trimmed)) {
    return t('public.checkout.validation.emailInvalid');
  }
  return null;
});

const emailError = computed<string | null>(() =>
  emailDirty.value || submitAttempted.value ? rawEmailError.value : null,
);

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

const paymentMethodOptions = computed<SelectOption[]>(() => {
  const provider = selectedProvider.value;
  if (!provider) {
    return [];
  }
  return supportedMethods(provider.capabilities).map((kind) => ({
    value: kind,
    label: paymentMethodLabel(kind),
  }));
});

const providerError = computed<string | null>(() => {
  if (!submitAttempted.value || !isPaid.value || props.providers.length === 0) {
    return null;
  }
  return selectedProvider.value === null
    ? t('public.checkout.validation.providerRequired')
    : null;
});

const paymentMethodError = computed<string | null>(() => {
  if (
    !submitAttempted.value ||
    !isPaid.value ||
    props.providers.length === 0 ||
    paymentMethodOptions.value.length === 0
  ) {
    return null;
  }
  return selectedPaymentMethod.value === ''
    ? t('public.checkout.validation.paymentMethodRequired')
    : null;
});

const submitDisabled = computed<boolean>(() => {
  if (submitting.value || !selectedPlan.value || !selectedPrice.value) {
    return true;
  }
  if (isPaid.value && props.providers.length === 0) {
    return true;
  }
  return false;
});

const amountDescribedBy = computed<string>(() => {
  const ids = ['public-checkout-amount-hint'];
  if (amountError.value) {
    ids.unshift('public-checkout-amount-error');
  }
  return ids.join(' ');
});

function syncProviderForPrice(price: PlanPriceDto | null): void {
  if (props.providers.length === 0) {
    selectedProviderValue.value = '';
    return;
  }
  const exactMatch = price
    ? props.providers.find(
        (entry) =>
          entry.provider === price.provider && entry.environment === price.environment,
      )
    : undefined;
  const providerMatch = price
    ? props.providers.find((entry) => entry.provider === price.provider)
    : undefined;
  const chosen = exactMatch ?? providerMatch ?? props.providers[0];
  selectedProviderValue.value = chosen ? providerKey(chosen) : '';
}

function syncAmountInputForPrice(price: PlanPriceDto | null): void {
  if (price && price.pricingMode === 'pay_what_you_want') {
    pwywAmountInput.value = formatMinorToInput(
      price.amount.minorUnits,
      price.amount.currency,
      locale.value.locale,
    );
  } else {
    pwywAmountInput.value = '';
  }
  amountDirty.value = false;
}

watch(
  selectedPrice,
  (price) => {
    syncProviderForPrice(price);
    syncAmountInputForPrice(price);
  },
  { immediate: true },
);

watch(
  paymentMethodOptions,
  (options) => {
    if (options.length === 0) {
      selectedPaymentMethod.value = '';
      return;
    }
    if (!options.some((option) => option.value === selectedPaymentMethod.value)) {
      selectedPaymentMethod.value = options[0]?.value ?? '';
    }
  },
  { immediate: true },
);

watch(
  () => locale.value.locale,
  (newLocale) => {
    if (isPwyw.value && selectedPrice.value && parsedPwywMinor.value !== null) {
      pwywAmountInput.value = formatMinorToInput(
        parsedPwywMinor.value,
        activeCurrency.value,
        newLocale,
      );
    }
  },
);

function selectPlan(plan: PublicCheckoutPlanDto): void {
  selectedPlanId.value = plan.id;
  const nextPrice = primaryPriceFor(plan);
  selectedPriceId.value = nextPrice?.id ?? '';
  submitError.value = null;
  pixOutcome.value = null;
  pixCopied.value = false;
}

function selectPreset(minorUnits: number): void {
  pwywAmountInput.value = formatMinorToInput(
    minorUnits,
    activeCurrency.value,
    locale.value.locale,
  );
  amountDirty.value = true;
  submitError.value = null;
}

function focusFirstInvalidField(): void {
  void nextTick(() => {
    if (isPwyw.value && rawAmountError.value) {
      document.getElementById('public-checkout-amount')?.focus();
      return;
    }
    if (isPaid.value && props.providers.length > 1 && selectedProvider.value === null) {
      document.getElementById('public-checkout-provider')?.focus();
      return;
    }
    if (
      isPaid.value &&
      paymentMethodOptions.value.length > 0 &&
      selectedPaymentMethod.value === ''
    ) {
      document.getElementById('public-checkout-payment-method')?.focus();
      return;
    }
    if (rawEmailError.value) {
      document.getElementById('public-checkout-email')?.focus();
    }
  });
}

async function copyPixCode(): Promise<void> {
  if (!pixOutcome.value?.qrCode) {
    return;
  }
  try {
    await navigator.clipboard.writeText(pixOutcome.value.qrCode);
    pixCopied.value = true;
  } catch {
    pixCopied.value = false;
  }
}

async function submitCheckout(): Promise<void> {
  if (submitting.value) {
    return;
  }
  submitAttempted.value = true;
  emailDirty.value = true;
  amountDirty.value = true;
  submitError.value = null;

  if (!selectedPlan.value || !selectedPrice.value) {
    submitError.value = t('public.checkout.validation.planRequired');
    return;
  }

  if (isPwyw.value && rawAmountError.value !== null) {
    focusFirstInvalidField();
    return;
  }

  const amountMinor = effectiveAmountMinor.value;
  if (amountMinor === null) {
    focusFirstInvalidField();
    return;
  }

  const paid = amountMinor > 0;
  if (paid) {
    if (props.providers.length === 0) {
      submitError.value = t('public.checkout.noProviders');
      return;
    }
    if (selectedProvider.value === null) {
      focusFirstInvalidField();
      return;
    }
    if (paymentMethodOptions.value.length > 0 && selectedPaymentMethod.value === '') {
      focusFirstInvalidField();
      return;
    }
  }

  if (rawEmailError.value !== null) {
    focusFirstInvalidField();
    return;
  }

  const trimmedName = name.value.trim();
  const payload: Record<string, unknown> = {
    email: email.value.trim(),
    ...(trimmedName !== '' ? { name: trimmedName } : {}),
    priceId: selectedPrice.value.id,
    planCode: selectedPlan.value.planCode,
    amountMinor,
    ...(paid
      ? {
          provider: selectedProvider.value?.provider,
          environment: selectedProvider.value?.environment,
          ...(selectedPaymentMethod.value !== ''
            ? { paymentMethod: selectedPaymentMethod.value }
            : {}),
        }
      : {}),
    marketingConsent: marketingConsent.value,
  };

  submitting.value = true;
  try {
    const response = await fetch('/checkout/public', {
      method: 'POST',
      credentials: 'same-origin',
      headers: csrfHeaders(),
      body: JSON.stringify(payload),
    });
    const body: unknown = await response.json().catch(() => null);
    if (!response.ok) {
      submitError.value = extractErrorMessage(body, t('public.checkout.errorGeneric'));
      return;
    }

    if (typeof body !== 'object' || body === null) {
      submitError.value = t('public.checkout.errorGeneric');
      return;
    }

    const record = body as Record<string, unknown>;
    const checkoutUrl = record.checkoutUrl;
    const qrCode = record.qrCode;
    const thanksUrl = record.thanksUrl;

    if (isSafeExternalOrLocalUrl(checkoutUrl)) {
      window.location.assign(checkoutUrl.trim());
      return;
    }

    if (typeof qrCode === 'string' && qrCode.trim() !== '') {
      pixOutcome.value = {
        leadId: typeof record.leadId === 'string' ? record.leadId : '',
        status: typeof record.status === 'string' ? record.status : 'pending',
        thanksUrl: isSafeLocalPath(thanksUrl) ? thanksUrl.trim() : null,
        qrCode: qrCode.trim(),
      };
      pixCopied.value = false;
      return;
    }

    if (isSafeLocalPath(thanksUrl)) {
      router.visit(thanksUrl.trim());
      return;
    }

    submitError.value = t('public.checkout.errorGeneric');
  } catch {
    submitError.value = t('public.checkout.errorGeneric');
  } finally {
    submitting.value = false;
  }
}

const primaryLinkClass =
  'inline-flex min-h-10 items-center justify-center gap-2 rounded-md bg-primary px-4 py-2 text-sm font-medium text-primary-foreground transition-colors hover:bg-primary/90 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background';
const outlineLinkClass =
  'inline-flex min-h-10 items-center justify-center gap-2 rounded-md border border-input bg-background px-4 py-2 text-sm font-medium text-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background';
</script>

<template>
  <PublicLayout max-width="4xl">
    <Head
      :title="
        props.grant !== null
          ? t('public.checkout.thanks.title')
          : t('public.checkout.title')
      "
    />

    <!-- State A: Thank-you / Grant view -->
    <div v-if="props.grant !== null" class="mx-auto grid max-w-2xl gap-6">
      <div class="grid gap-2">
        <div class="flex flex-wrap items-center gap-3">
          <h1 class="text-2xl font-semibold tracking-tight text-foreground sm:text-3xl">
            {{ t('public.checkout.thanks.title') }}
          </h1>
          <Badge :variant="grantStatusMeta.variant">
            <CheckCircle2
              v-if="props.grant.status === 'granted' || props.grant.status === 'paid'"
              class="size-3.5"
              aria-hidden="true"
            />
            <Clock
              v-else-if="props.grant.status === 'pending'"
              class="size-3.5"
              aria-hidden="true"
            />
            <CircleAlert
              v-else-if="props.grant.status === 'failed'"
              class="size-3.5"
              aria-hidden="true"
            />
            <span>{{ grantStatusMeta.label }}</span>
          </Badge>
        </div>
        <p class="text-sm text-muted-foreground sm:text-base">
          {{ grantStatusMeta.subtitle }}
        </p>
      </div>

      <Card>
        <CardContent class="grid gap-4 pt-6">
          <dl class="grid gap-3 text-sm">
            <div class="flex flex-wrap items-baseline justify-between gap-2">
              <dt class="text-muted-foreground">{{ t('public.checkout.thanks.leadId') }}</dt>
              <dd class="font-mono text-xs text-foreground break-all">
                {{ props.grant.leadId }}
              </dd>
            </div>
            <Separator />
            <div class="flex flex-wrap items-baseline justify-between gap-2">
              <dt class="text-muted-foreground">{{ t('public.checkout.thanks.email') }}</dt>
              <dd class="font-medium text-foreground break-all">{{ props.grant.email }}</dd>
            </div>
            <div
              v-if="props.grant.name"
              class="flex flex-wrap items-baseline justify-between gap-2"
            >
              <dt class="text-muted-foreground">{{ t('public.checkout.thanks.name') }}</dt>
              <dd class="font-medium text-foreground">{{ props.grant.name }}</dd>
            </div>
            <Separator />
            <div class="flex flex-wrap items-baseline justify-between gap-2">
              <dt class="text-muted-foreground">{{ t('public.checkout.thanks.plan') }}</dt>
              <dd class="font-medium text-foreground">{{ props.grant.planCode }}</dd>
            </div>
            <div class="flex flex-wrap items-baseline justify-between gap-2">
              <dt class="text-muted-foreground">{{ t('public.checkout.thanks.amount') }}</dt>
              <dd class="font-semibold tabular-nums text-foreground">
                {{
                  formatMoney({
                    minorUnits: props.grant.amountMinor,
                    currency: props.grant.currency,
                  })
                }}
              </dd>
            </div>
            <div class="flex flex-wrap items-baseline justify-between gap-2">
              <dt class="text-muted-foreground">
                {{ t('public.checkout.thanks.pricingMode') }}
              </dt>
              <dd>
                <Badge variant="secondary">
                  {{
                    props.grant.pricingMode === 'pay_what_you_want'
                      ? t('public.checkout.pwywBadge')
                      : t('public.checkout.oneTimeBadge')
                  }}
                </Badge>
              </dd>
            </div>
            <div
              v-if="props.grant.provider"
              class="flex flex-wrap items-baseline justify-between gap-2"
            >
              <dt class="text-muted-foreground">
                {{ t('public.checkout.thanks.provider') }}
              </dt>
              <dd class="font-medium text-foreground">
                {{ providerLabel(props.grant.provider) }}
              </dd>
            </div>
            <Separator />
            <div class="flex flex-wrap items-baseline justify-between gap-2">
              <dt class="text-muted-foreground">
                {{ t('public.checkout.thanks.marketingConsent') }}
              </dt>
              <dd class="text-foreground">
                {{
                  props.grant.marketingConsent
                    ? t('public.checkout.thanks.consentYes')
                    : t('public.checkout.thanks.consentNo')
                }}
              </dd>
            </div>
            <div class="flex flex-wrap items-baseline justify-between gap-2">
              <dt class="text-muted-foreground">
                {{ t('public.checkout.thanks.createdAt') }}
              </dt>
              <dd class="tabular-nums text-foreground">
                {{ formatDate(props.grant.createdAt) }}
              </dd>
            </div>
          </dl>
        </CardContent>
        <CardFooter class="flex flex-wrap gap-3">
          <Link href="/checkout/public" :class="outlineLinkClass">
            <ArrowLeft class="size-4" aria-hidden="true" />
            <span>{{ t('public.checkout.thanks.backToCheckout') }}</span>
          </Link>
          <Link href="/" :class="primaryLinkClass">
            {{ t('public.checkout.thanks.backHome') }}
          </Link>
        </CardFooter>
      </Card>
    </div>

    <!-- State B: Guest PWYW / One-time checkout -->
    <div v-else class="grid gap-6">
      <div class="grid gap-2">
        <h1 class="text-2xl font-semibold tracking-tight text-foreground sm:text-3xl">
          {{ t('public.checkout.title') }}
        </h1>
        <p class="text-sm text-muted-foreground sm:text-base">
          {{ t('public.checkout.subtitle') }}
        </p>
      </div>

      <!-- Empty plans state -->
      <Card v-if="props.plans.length === 0">
        <CardHeader>
          <CardTitle>{{ t('public.checkout.emptyTitle') }}</CardTitle>
          <CardDescription>{{ t('public.checkout.emptyDescription') }}</CardDescription>
        </CardHeader>
        <CardFooter class="flex flex-wrap gap-3">
          <Link href="/contact" :class="outlineLinkClass">
            {{ t('public.layout.contact') }}
          </Link>
          <Link href="/" :class="primaryLinkClass">
            {{ t('public.checkout.thanks.backHome') }}
          </Link>
        </CardFooter>
      </Card>

      <!-- Inline PIX QR code outcome -->
      <Card v-else-if="pixOutcome !== null" class="mx-auto w-full max-w-xl">
        <CardHeader>
          <div class="flex items-center gap-2">
            <QrCode class="size-5 text-primary" aria-hidden="true" />
            <CardTitle>{{ t('public.checkout.pixTitle') }}</CardTitle>
          </div>
          <CardDescription>{{ t('public.checkout.pixDescription') }}</CardDescription>
        </CardHeader>
        <CardContent class="grid gap-4">
          <pre
            class="overflow-x-auto whitespace-pre-wrap break-all rounded-md border border-border bg-muted/50 p-3 font-mono text-xs text-foreground"
          >{{ pixOutcome.qrCode }}</pre>
          <div class="flex flex-wrap items-center gap-3">
            <Button type="button" variant="outline" @click="copyPixCode">
              <Check v-if="pixCopied" class="size-4 text-success" aria-hidden="true" />
              <Copy v-else class="size-4" aria-hidden="true" />
              <span>{{
                pixCopied ? t('public.checkout.pixCopied') : t('public.checkout.pixCopy')
              }}</span>
            </Button>
            <Link
              v-if="pixOutcome.thanksUrl"
              :href="pixOutcome.thanksUrl"
              :class="primaryLinkClass"
            >
              {{ t('public.checkout.pixCheckStatus') }}
            </Link>
          </div>
        </CardContent>
      </Card>

      <!-- Main checkout form -->
      <form v-else class="grid gap-6" novalidate @submit.prevent="submitCheckout">
        <!-- Step 1: Plan selection -->
        <section class="grid gap-3" aria-labelledby="public-checkout-step-plan">
          <h2
            id="public-checkout-step-plan"
            class="text-base font-semibold tracking-tight text-foreground"
          >
            {{ t('public.checkout.stepPlan') }}
          </h2>

          <div class="grid gap-4 sm:grid-cols-2">
            <button
              v-for="plan in props.plans"
              :key="plan.id"
              type="button"
              :aria-pressed="selectedPlanId === plan.id"
              :class="
                cn(
                  'group flex flex-col justify-between gap-4 rounded-xl border p-5 text-start transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background',
                  selectedPlanId === plan.id
                    ? 'border-primary bg-primary/5 shadow-sm'
                    : 'border-border bg-card hover:border-primary/50',
                )
              "
              @click="selectPlan(plan)"
            >
              <div class="grid gap-3">
                <div class="flex flex-wrap items-start justify-between gap-2">
                  <div class="grid gap-1">
                    <span class="text-base font-semibold text-foreground">
                      {{ plan.name }}
                    </span>
                    <span
                      v-if="plan.description"
                      class="text-sm text-muted-foreground"
                    >
                      {{ plan.description }}
                    </span>
                  </div>
                  <Badge
                    v-if="primaryPriceFor(plan)"
                    :variant="
                      primaryPriceFor(plan)?.pricingMode === 'pay_what_you_want'
                        ? 'info'
                        : 'secondary'
                    "
                  >
                    {{
                      primaryPriceFor(plan)?.pricingMode === 'pay_what_you_want'
                        ? t('public.checkout.pwywBadge')
                        : t('public.checkout.oneTimeBadge')
                    }}
                  </Badge>
                </div>

                <p
                  v-if="primaryPriceFor(plan)"
                  class="text-2xl font-semibold tabular-nums text-foreground"
                >
                  {{ formatMoney(primaryPriceFor(plan)!.amount) }}
                </p>

                <ul v-if="plan.features.length > 0" class="grid gap-1.5 text-sm text-muted-foreground">
                  <li
                    v-for="feature in plan.features"
                    :key="feature"
                    class="flex items-start gap-2"
                  >
                    <Check
                      class="mt-0.5 size-4 shrink-0 text-success"
                      aria-hidden="true"
                    />
                    <span>{{ feature }}</span>
                  </li>
                </ul>
              </div>

              <div class="flex items-center justify-between border-t border-border/60 pt-3">
                <span
                  :class="
                    cn(
                      'text-xs font-semibold',
                      selectedPlanId === plan.id
                        ? 'text-primary'
                        : 'text-muted-foreground group-hover:text-foreground',
                    )
                  "
                >
                  {{
                    selectedPlanId === plan.id
                      ? t('public.checkout.selectedPlan')
                      : t('public.checkout.choosePlan')
                  }}
                </span>
                <CheckCircle2
                  v-if="selectedPlanId === plan.id"
                  class="size-4 text-primary"
                  aria-hidden="true"
                />
              </div>
            </button>
          </div>

          <!-- Multiple active prices selector -->
          <div v-if="priceOptions.length > 1" class="grid max-w-md gap-2 pt-1">
            <Label for="public-checkout-price">{{ t('public.checkout.amountLabel') }}</Label>
            <Select
              id="public-checkout-price"
              v-model="selectedPriceId"
              :options="priceOptions"
            />
          </div>
        </section>

        <!-- Step 2: Amount, payment & customer details -->
        <Card v-if="selectedPlan && selectedPrice">
          <CardHeader>
            <CardTitle>{{ t('public.checkout.stepDetails') }}</CardTitle>
            <CardDescription>
              {{ selectedPlan.name }} ·
              <span class="tabular-nums">{{ formatMoney(selectedPrice.amount) }}</span>
            </CardDescription>
          </CardHeader>

          <CardContent class="grid gap-5">
            <Alert v-if="submitError" variant="destructive" role="alert">
              <CircleAlert
                class="mt-0.5 size-5 shrink-0 text-destructive"
                aria-hidden="true"
              />
              <AlertDescription class="text-foreground/90">
                {{ submitError }}
              </AlertDescription>
            </Alert>

            <!-- PWYW amount controls -->
            <div v-if="isPwyw" class="grid gap-3">
              <div
                v-if="pwywPresets.length > 0"
                class="grid gap-2"
              >
                <span class="text-sm font-medium leading-none text-foreground">
                  {{ t('public.checkout.presetGroupLabel') }}
                </span>
                <div
                  role="group"
                  :aria-label="t('public.checkout.presetGroupLabel')"
                  class="flex flex-wrap gap-2"
                >
                  <button
                    v-for="preset in pwywPresets"
                    :key="preset"
                    type="button"
                    :aria-pressed="parsedPwywMinor === preset"
                    :class="
                      cn(
                        'inline-flex min-h-9 items-center justify-center rounded-md border px-3 text-sm font-medium tabular-nums transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background',
                        parsedPwywMinor === preset
                          ? 'border-primary bg-primary text-primary-foreground'
                          : 'border-input bg-background text-foreground hover:bg-accent hover:text-accent-foreground',
                      )
                    "
                    @click="selectPreset(preset)"
                  >
                    {{ presetLabel(preset) }}
                  </button>
                </div>
              </div>

              <div class="grid max-w-xs gap-2">
                <Label for="public-checkout-amount">
                  {{ t('public.checkout.amountLabel') }}
                </Label>
                <div class="relative">
                  <span
                    class="pointer-events-none absolute inset-y-0 start-3 flex items-center text-sm text-muted-foreground"
                    aria-hidden="true"
                  >
                    {{ currencyPrefix(activeCurrency) }}
                  </span>
                  <Input
                    id="public-checkout-amount"
                    v-model="pwywAmountInput"
                    type="text"
                    inputmode="decimal"
                    class="ps-11 tabular-nums"
                    :aria-invalid="amountError ? 'true' : undefined"
                    :aria-describedby="amountDescribedBy"
                    @blur="amountDirty = true"
                  />
                </div>
                <p
                  v-if="amountError"
                  id="public-checkout-amount-error"
                  role="alert"
                  class="flex items-center gap-1.5 text-sm font-medium text-destructive"
                >
                  <CircleAlert class="size-4 shrink-0" aria-hidden="true" />
                  <span>{{ amountError }}</span>
                </p>
                <p id="public-checkout-amount-hint" class="text-xs text-muted-foreground">
                  {{ amountHint }}
                </p>
              </div>
            </div>

            <!-- Free access callout -->
            <Alert v-if="isFreeAccess" variant="success" role="status" aria-live="polite">
              <ShieldCheck
                class="mt-0.5 size-5 shrink-0 text-success"
                aria-hidden="true"
              />
              <div class="grid gap-1">
                <AlertTitle>{{ t('public.checkout.freeCalloutTitle') }}</AlertTitle>
                <AlertDescription class="text-foreground/90">
                  {{ t('public.checkout.freeCalloutBody') }}
                </AlertDescription>
              </div>
            </Alert>

            <!-- Provider and payment method (paid checkouts only) -->
            <template v-else-if="isPaid">
              <Alert
                v-if="props.providers.length === 0"
                variant="warning"
                role="alert"
              >
                <CircleAlert
                  class="mt-0.5 size-5 shrink-0 text-warning"
                  aria-hidden="true"
                />
                <AlertDescription class="text-foreground/90">
                  {{ t('public.checkout.noProviders') }}
                </AlertDescription>
              </Alert>

              <div v-else class="grid gap-4 sm:grid-cols-2">
                <div v-if="props.providers.length > 1" class="grid gap-2">
                  <Label for="public-checkout-provider">
                    {{ t('public.checkout.providerLabel') }}
                  </Label>
                  <Select
                    id="public-checkout-provider"
                    v-model="selectedProviderValue"
                    :options="providerOptions"
                    :aria-invalid="providerError ? 'true' : undefined"
                    :aria-describedby="
                      providerError ? 'public-checkout-provider-error' : undefined
                    "
                  />
                  <p
                    v-if="providerError"
                    id="public-checkout-provider-error"
                    role="alert"
                    class="flex items-center gap-1.5 text-sm font-medium text-destructive"
                  >
                    <CircleAlert class="size-4 shrink-0" aria-hidden="true" />
                    <span>{{ providerError }}</span>
                  </p>
                </div>

                <div v-if="paymentMethodOptions.length > 0" class="grid gap-2">
                  <Label for="public-checkout-payment-method">
                    {{ t('public.checkout.paymentMethodLabel') }}
                  </Label>
                  <Select
                    id="public-checkout-payment-method"
                    v-model="selectedPaymentMethod"
                    :options="paymentMethodOptions"
                    :aria-invalid="paymentMethodError ? 'true' : undefined"
                    :aria-describedby="
                      paymentMethodError
                        ? 'public-checkout-payment-method-error'
                        : undefined
                    "
                  />
                  <p
                    v-if="paymentMethodError"
                    id="public-checkout-payment-method-error"
                    role="alert"
                    class="flex items-center gap-1.5 text-sm font-medium text-destructive"
                  >
                    <CircleAlert class="size-4 shrink-0" aria-hidden="true" />
                    <span>{{ paymentMethodError }}</span>
                  </p>
                </div>
              </div>
            </template>

            <Separator />

            <!-- Customer details -->
            <div class="grid gap-4 sm:grid-cols-2">
              <div class="grid gap-2">
                <Label for="public-checkout-email">
                  {{ t('public.checkout.emailLabel') }}
                </Label>
                <Input
                  id="public-checkout-email"
                  v-model="email"
                  type="email"
                  inputmode="email"
                  autocomplete="email"
                  name="email"
                  required
                  :placeholder="t('public.checkout.emailPlaceholder')"
                  :aria-invalid="emailError ? 'true' : undefined"
                  :aria-describedby="
                    emailError ? 'public-checkout-email-error' : undefined
                  "
                  @blur="emailDirty = true"
                />
                <p
                  v-if="emailError"
                  id="public-checkout-email-error"
                  role="alert"
                  class="flex items-center gap-1.5 text-sm font-medium text-destructive"
                >
                  <CircleAlert class="size-4 shrink-0" aria-hidden="true" />
                  <span>{{ emailError }}</span>
                </p>
              </div>

              <div class="grid gap-2">
                <Label for="public-checkout-name">
                  {{ t('public.checkout.nameLabel') }}
                </Label>
                <Input
                  id="public-checkout-name"
                  v-model="name"
                  type="text"
                  autocomplete="name"
                  name="name"
                  :placeholder="t('public.checkout.namePlaceholder')"
                />
              </div>
            </div>

            <label
              for="public-checkout-marketing"
              class="flex min-h-10 w-fit cursor-pointer items-center gap-2 text-sm text-foreground"
            >
              <input
                id="public-checkout-marketing"
                v-model="marketingConsent"
                type="checkbox"
                name="marketingConsent"
                class="size-4 rounded border-input accent-primary"
              />
              <span>{{ t('public.checkout.marketingConsent') }}</span>
            </label>
          </CardContent>

          <CardFooter class="flex flex-wrap items-center justify-between gap-3">
            <p class="text-sm text-muted-foreground tabular-nums">
              {{
                effectiveAmountMinor !== null
                  ? formatMoney({
                      minorUnits: effectiveAmountMinor,
                      currency: activeCurrency,
                    })
                  : ''
              }}
            </p>
            <Button type="submit" size="lg" :disabled="submitDisabled">
              <Loader2
                v-if="submitting"
                class="size-4 animate-spin"
                aria-hidden="true"
              />
              <span>
                {{
                  submitting
                    ? t('public.checkout.submitting')
                    : isFreeAccess
                      ? t('public.checkout.submitFree')
                      : t('public.checkout.submitPaid')
                }}
              </span>
            </Button>
          </CardFooter>
        </Card>
      </form>
    </div>
  </PublicLayout>
</template>
