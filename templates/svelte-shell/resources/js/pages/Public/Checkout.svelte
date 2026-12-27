<script lang="ts">
  import { untrack } from 'svelte';
  import { Link, router } from '@inertiajs/svelte';
  import {
    ArrowLeft,
    Check,
    CheckCircle2,
    CircleAlert,
    CircleCheck,
    CircleX,
    Clock,
    Copy,
    CreditCard,
    Gift,
    LoaderCircle,
    QrCode,
    ShieldCheck,
  } from '@lucide/svelte';
  import type { LucideIcon } from '@lucide/svelte';
  import Alert from '@/components/ui/Alert.svelte';
  import AlertDescription from '@/components/ui/AlertDescription.svelte';
  import AlertTitle from '@/components/ui/AlertTitle.svelte';
  import Badge from '@/components/ui/Badge.svelte';
  import Button from '@/components/ui/Button.svelte';
  import Card from '@/components/ui/Card.svelte';
  import CardContent from '@/components/ui/CardContent.svelte';
  import CardDescription from '@/components/ui/CardDescription.svelte';
  import CardFooter from '@/components/ui/CardFooter.svelte';
  import CardHeader from '@/components/ui/CardHeader.svelte';
  import CardTitle from '@/components/ui/CardTitle.svelte';
  import Input from '@/components/ui/Input.svelte';
  import Label from '@/components/ui/Label.svelte';
  import Separator from '@/components/ui/Separator.svelte';
  import PublicLayout from '@/layouts/PublicLayout.svelte';
  import { minorUnitExponent } from '@/lib/i18n';
  import { useI18n } from '@/lib/i18n.svelte';
  import { useShell } from '@/lib/shell.svelte';
  import { cn } from '@/lib/utils';
  import { isValidEmail } from '@/lib/validation';
  import { csrfHeaders, extractErrorMessage } from '@/lib/webauthn';
  import type {
    BillingProviderId,
    PlanPriceDto,
    PricingModeDto,
    ProviderCapabilityDto,
    PublicCheckoutPageProps,
    PublicCheckoutPlanDto,
  } from '@/types/billing';

  interface PublicCheckoutOutcomePayload {
    leadId: string;
    status: string;
    thanksUrl: string;
    checkoutUrl: string | null;
    qrCode: string | null;
    provider: BillingProviderId | null;
  }

  interface QrPaymentState {
    leadId: string;
    code: string;
    thanksUrl: string | null;
    provider: BillingProviderId | null;
  }

  const PROVIDER_LABEL_KEYS: Record<BillingProviderId, string> = {
    stripe: 'public.checkout.providerStripe',
    polar: 'public.checkout.providerPolar',
    abacate_pay: 'public.checkout.providerAbacatePay',
    woovi: 'public.checkout.providerWoovi',
  };

  let {
    plans,
    defaultCurrency,
    availableProviders,
    providers,
    grant,
  }: PublicCheckoutPageProps = $props();

  const shell = useShell();
  const i18n = useI18n();
  const t = i18n.t;
  const formatMoney = i18n.formatMoney;
  const formatDate = i18n.formatDate;

  function decimalSeparatorForLocale(localeTag: string): string {
    try {
      const parts = new Intl.NumberFormat(localeTag).formatToParts(1.1);
      const decimal = parts.find((part) => part.type === 'decimal')?.value;
      if (decimal === ',' || decimal === '.') {
        return decimal;
      }
    } catch {
      // Fall back to the primary subtag below.
    }
    return localeTag.trim().toLowerCase().startsWith('pt') ? ',' : '.';
  }

  function formatMinorToInput(
    minorUnits: number,
    currency: string,
    localeTag: string,
  ): string {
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
      const parts = new Intl.NumberFormat(i18n.locale.locale, {
        style: 'currency',
        currency: code,
      }).formatToParts(0);
      const symbol = parts.find((part) => part.type === 'currency')?.value;
      if (symbol) {
        return symbol;
      }
    } catch {
      // Fall back to the ISO currency code below.
    }
    return code;
  }

  function isValidThousandsGrouping(wholeRaw: string, thousandSeparator: string): boolean {
    const groups = wholeRaw.split(thousandSeparator);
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
      const decimalSeparator = lastDot > lastComma ? '.' : ',';
      const thousandSeparator = decimalSeparator === '.' ? ',' : '.';
      const decimalCount = decimalSeparator === '.' ? dotCount : commaCount;
      if (decimalCount !== 1) {
        return null;
      }
      const splitIndex = cleaned.lastIndexOf(decimalSeparator);
      const wholeRaw = cleaned.slice(0, splitIndex);
      fracRaw = cleaned.slice(splitIndex + 1);
      if (fracRaw === '' || !/^\d+$/.test(fracRaw)) {
        return null;
      }
      if (wholeRaw !== '' && !/^\d+$/.test(wholeRaw)) {
        if (!isValidThousandsGrouping(wholeRaw, thousandSeparator)) {
          return null;
        }
        wholeDigits = wholeRaw.split(thousandSeparator).join('');
      } else {
        wholeDigits = wholeRaw;
      }
    } else if (dotCount > 0 || commaCount > 0) {
      const separator = dotCount > 0 ? '.' : ',';
      const separatorCount = dotCount > 0 ? dotCount : commaCount;
      if (separatorCount > 1) {
        if (!isValidThousandsGrouping(cleaned, separator)) {
          return null;
        }
        wholeDigits = cleaned.split(separator).join('');
        fracRaw = '';
      } else {
        const splitIndex = cleaned.indexOf(separator);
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

  function minPayableFloor(currency: string): number {
    return currency.trim().toUpperCase() === 'BRL' ? 100 : 50;
  }

  function pickInitialPrice(plan: PublicCheckoutPlanDto | null): PlanPriceDto | null {
    if (!plan) {
      return null;
    }
    return plan.prices.find((price) => price.active) ?? plan.prices[0] ?? null;
  }

  function initialAmountText(price: PlanPriceDto | null, localeTag: string): string {
    if (!price) {
      return '';
    }
    const suggested = price.amount.minorUnits > 0 ? price.amount.minorUnits : 0;
    return formatMinorToInput(suggested, price.amount.currency, localeTag);
  }

  function pickInitialProvider(
    price: PlanPriceDto | null,
    providerList: BillingProviderId[],
  ): BillingProviderId | null {
    if (price && providerList.includes(price.provider)) {
      return price.provider;
    }
    return providerList[0] ?? null;
  }

  function providerLabel(id: BillingProviderId): string {
    return t(PROVIDER_LABEL_KEYS[id]);
  }

  function pricingModeLabel(mode: PricingModeDto): string {
    return mode === 'pay_what_you_want'
      ? t('public.checkout.pricingModePwyw')
      : t('public.checkout.pricingModeFixed');
  }

  function isBillingProviderId(value: unknown): value is BillingProviderId {
    return (
      value === 'stripe' ||
      value === 'polar' ||
      value === 'abacate_pay' ||
      value === 'woovi'
    );
  }

  function safeExternalRedirectUrl(raw: string): string | null {
    const trimmed = raw.trim();
    if (trimmed === '' || trimmed.includes('\\')) {
      return null;
    }
    try {
      const parsed = new URL(trimmed);
      if (parsed.protocol === 'https:' || parsed.protocol === 'http:') {
        return parsed.toString();
      }
    } catch {
      return null;
    }
    return null;
  }

  function safeRelativeThanksUrl(raw: string | null | undefined): string | null {
    if (typeof raw !== 'string') {
      return null;
    }
    const trimmed = raw.trim();
    if (!trimmed.startsWith('/') || trimmed.startsWith('//') || trimmed.includes('\\')) {
      return null;
    }
    return trimmed;
  }

  function extractOutcome(payload: unknown): PublicCheckoutOutcomePayload | null {
    if (typeof payload !== 'object' || payload === null) {
      return null;
    }
    const record = payload as Record<string, unknown>;
    const leadId = typeof record.leadId === 'string' ? record.leadId : '';
    const status = typeof record.status === 'string' ? record.status : '';
    const thanksUrl = typeof record.thanksUrl === 'string' ? record.thanksUrl : '';
    const checkoutUrl =
      typeof record.checkoutUrl === 'string' && record.checkoutUrl.trim() !== ''
        ? record.checkoutUrl
        : null;
    const qrCode =
      typeof record.qrCode === 'string' && record.qrCode.trim() !== '' ? record.qrCode : null;
    const provider = isBillingProviderId(record.provider) ? record.provider : null;
    return { leadId, status, thanksUrl, checkoutUrl, qrCode, provider };
  }

  function grantStatusMeta(status: string): {
    badgeVariant: 'success' | 'warning' | 'destructive' | 'outline';
    alertVariant: 'success' | 'warning' | 'destructive' | 'default';
    icon: LucideIcon;
    label: string;
    notice: string;
  } {
    switch (status.trim().toLowerCase()) {
      case 'granted':
        return {
          badgeVariant: 'success',
          alertVariant: 'success',
          icon: CheckCircle2,
          label: t('public.checkout.grantStatusGranted'),
          notice: t('public.checkout.grantNoticeFree'),
        };
      case 'paid':
        return {
          badgeVariant: 'success',
          alertVariant: 'success',
          icon: CircleCheck,
          label: t('public.checkout.grantStatusPaid'),
          notice: t('public.checkout.grantNoticePaid'),
        };
      case 'pending':
        return {
          badgeVariant: 'warning',
          alertVariant: 'warning',
          icon: Clock,
          label: t('public.checkout.grantStatusPending'),
          notice: t('public.checkout.grantNoticePending'),
        };
      case 'failed':
        return {
          badgeVariant: 'destructive',
          alertVariant: 'destructive',
          icon: CircleX,
          label: t('public.checkout.grantStatusFailed'),
          notice: t('public.checkout.grantNoticeFailed'),
        };
      default:
        return {
          badgeVariant: 'outline',
          alertVariant: 'default',
          icon: CircleAlert,
          label: status,
          notice: t('public.checkout.grantSubtitle'),
        };
    }
  }

  function planDisplayName(planCode: string): string {
    const matched = plans.find((plan) => plan.planCode === planCode);
    return matched ? matched.name : planCode;
  }

  function focusElement(id: string): void {
    if (typeof document === 'undefined') {
      return;
    }
    const element = document.getElementById(id);
    if (element instanceof HTMLElement) {
      element.focus();
    }
  }

  const initialPlan = untrack(() => plans[0] ?? null);
  const initialPrice = untrack(() => pickInitialPrice(initialPlan));

  let selectedPlanCode = $state<string>(untrack(() => initialPlan?.planCode ?? ''));
  let selectedPriceId = $state<string>(untrack(() => initialPrice?.id ?? ''));
  let amountInput = $state<string>(
    untrack(() => initialAmountText(initialPrice, i18n.locale.locale)),
  );
  let selectedProvider = $state<BillingProviderId | null>(
    untrack(() => pickInitialProvider(initialPrice, availableProviders)),
  );
  let email = $state('');
  let name = $state('');
  let marketingConsent = $state(false);
  let amountTouched = $state(false);
  let emailTouched = $state(false);
  let submitAttempted = $state(false);
  let submitting = $state(false);
  let planError = $state<string | null>(null);
  let submitError = $state<string | null>(null);
  let qrOutcome = $state<QrPaymentState | null>(null);
  let qrCopied = $state(false);

  const providerCapabilitiesMap = $derived.by<Map<BillingProviderId, ProviderCapabilityDto>>(() => {
    const map = new Map<BillingProviderId, ProviderCapabilityDto>();
    for (const entry of providers) {
      if (!map.has(entry.provider)) {
        map.set(entry.provider, entry);
      }
    }
    return map;
  });

  const selectedPlan = $derived<PublicCheckoutPlanDto | null>(
    plans.find((plan) => plan.planCode === selectedPlanCode) ?? plans[0] ?? null,
  );

  const selectedPlanActivePrices = $derived<PlanPriceDto[]>(
    selectedPlan ? selectedPlan.prices.filter((price) => price.active) : [],
  );

  const selectedPrice = $derived<PlanPriceDto | null>(
    selectedPlan
      ? (selectedPlan.prices.find((price) => price.id === selectedPriceId) ??
          pickInitialPrice(selectedPlan))
      : null,
  );

  const activeCurrency = $derived<string>(
    selectedPrice?.amount.currency ?? defaultCurrency,
  );

  const isPwyw = $derived<boolean>(
    selectedPrice !== null && selectedPrice.pricingMode === 'pay_what_you_want',
  );

  const payableFloor = $derived<number>(minPayableFloor(activeCurrency));

  const parsedAmountMinor = $derived<number | null>(
    isPwyw ? parseDecimalToMinor(amountInput, activeCurrency) : null,
  );

  const pwywPresets = $derived.by<number[]>(() => {
    const price = selectedPrice;
    if (!price || price.pricingMode !== 'pay_what_you_want') {
      return [];
    }
    const floor = minPayableFloor(price.amount.currency);
    const candidates: number[] = [];
    if (price.minAmountMinor === 0) {
      candidates.push(0);
    }
    for (const preset of price.presetAmountsMinor) {
      candidates.push(preset);
    }
    candidates.push(price.amount.minorUnits);

    const seen = new Set<number>();
    const valid: number[] = [];
    for (const candidate of candidates) {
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
      valid.push(candidate);
    }
    return valid.sort((left, right) => left - right);
  });

  const amountRangeHint = $derived.by<string | null>(() => {
    const price = selectedPrice;
    if (!price || price.pricingMode !== 'pay_what_you_want') {
      return null;
    }
    const currency = price.amount.currency;
    const minFormatted =
      price.minAmountMinor === 0
        ? t('public.checkout.presetFree')
        : formatMoney({ minorUnits: price.minAmountMinor, currency });
    if (price.maxAmountMinor !== null) {
      return t('public.checkout.amountRangeWithMax', {
        min: minFormatted,
        max: formatMoney({ minorUnits: price.maxAmountMinor, currency }),
      });
    }
    return t('public.checkout.amountRangeNoMax', { min: minFormatted });
  });

  const amountError = $derived.by<string | null>(() => {
    const price = selectedPrice;
    if (!price || price.pricingMode !== 'pay_what_you_want') {
      return null;
    }
    const parsed = parsedAmountMinor;
    if (parsed === null) {
      return t('public.checkout.validationInvalidAmount');
    }
    const currency = price.amount.currency;
    if (parsed < price.minAmountMinor) {
      return t('public.checkout.validationBelowMin', {
        min: formatMoney({ minorUnits: price.minAmountMinor, currency }),
      });
    }
    if (price.maxAmountMinor !== null && parsed > price.maxAmountMinor) {
      return t('public.checkout.validationAboveMax', {
        max: formatMoney({ minorUnits: price.maxAmountMinor, currency }),
      });
    }
    const floor = minPayableFloor(currency);
    if (parsed >= 1 && parsed < floor) {
      return t('public.checkout.validationBelowFloor', {
        floor: formatMoney({ minorUnits: floor, currency }),
        free: t('public.checkout.presetFree'),
      });
    }
    return null;
  });

  const effectiveAmountMinor = $derived.by<number | null>(() => {
    const price = selectedPrice;
    if (!price) {
      return null;
    }
    if (price.pricingMode === 'fixed') {
      return price.amount.minorUnits;
    }
    return parsedAmountMinor;
  });

  const isFreeSelected = $derived<boolean>(
    selectedPrice !== null &&
      ((isPwyw && selectedPrice.minAmountMinor === 0 && parsedAmountMinor === 0) ||
        (selectedPrice.pricingMode === 'fixed' && selectedPrice.amount.minorUnits === 0)),
  );

  const isPaidAmount = $derived<boolean>(
    effectiveAmountMinor !== null && effectiveAmountMinor > 0,
  );

  const effectiveProvider = $derived<BillingProviderId | null>(
    selectedProvider !== null && availableProviders.includes(selectedProvider)
      ? selectedProvider
      : pickInitialProvider(selectedPrice, availableProviders),
  );

  const emailError = $derived.by<string | null>(() => {
    const trimmed = email.trim();
    if (trimmed === '') {
      return t('public.checkout.validationEmailRequired');
    }
    if (!isValidEmail(trimmed)) {
      return t('public.checkout.validationEmailInvalid');
    }
    return null;
  });

  const showAmountError = $derived((amountTouched || submitAttempted) && amountError !== null);
  const showEmailError = $derived((emailTouched || submitAttempted) && emailError !== null);

  const paidBlockedByProviders = $derived(isPaidAmount && availableProviders.length === 0);

  const submitLabel = $derived.by<string>(() => {
    if (submitting) {
      return t('public.checkout.submitting');
    }
    if (isFreeSelected) {
      return t('public.checkout.submitFree');
    }
    if (selectedPrice !== null && effectiveAmountMinor !== null && effectiveAmountMinor > 0) {
      if (selectedPrice.pricingMode === 'fixed' || amountError === null) {
        return t('public.checkout.submitFixed', {
          amount: formatMoney({ minorUnits: effectiveAmountMinor, currency: activeCurrency }),
        });
      }
    }
    return t('public.checkout.submitPaid');
  });

  function selectPlan(plan: PublicCheckoutPlanDto): void {
    const nextPrice = pickInitialPrice(plan);
    selectedPlanCode = plan.planCode;
    selectedPriceId = nextPrice?.id ?? '';
    amountInput = initialAmountText(nextPrice, i18n.locale.locale);
    selectedProvider = pickInitialProvider(nextPrice, availableProviders);
    planError = null;
    amountTouched = false;
    submitError = null;
    qrOutcome = null;
    qrCopied = false;
  }

  function selectPrice(price: PlanPriceDto): void {
    selectedPriceId = price.id;
    amountInput = initialAmountText(price, i18n.locale.locale);
    selectedProvider = pickInitialProvider(price, availableProviders);
    amountTouched = false;
    submitError = null;
    qrOutcome = null;
    qrCopied = false;
  }

  function selectPreset(minorUnits: number): void {
    const price = selectedPrice;
    if (!price) {
      return;
    }
    amountInput = formatMinorToInput(minorUnits, price.amount.currency, i18n.locale.locale);
    amountTouched = true;
    submitError = null;
  }

  function handleLocaleChange(nextLocale: string): void {
    const price = selectedPrice;
    if (!price || price.pricingMode !== 'pay_what_you_want') {
      return;
    }
    const parsed = parseDecimalToMinor(amountInput, price.amount.currency);
    if (parsed !== null) {
      amountInput = formatMinorToInput(parsed, price.amount.currency, nextLocale);
    }
  }

  function priceSummaryForPlan(plan: PublicCheckoutPlanDto): {
    label: string;
    mode: PricingModeDto;
  } | null {
    const price = pickInitialPrice(plan);
    if (!price) {
      return null;
    }
    const isFreeDefault =
      price.pricingMode === 'pay_what_you_want' &&
      price.minAmountMinor === 0 &&
      price.amount.minorUnits === 0;
    return {
      label: isFreeDefault ? t('public.checkout.presetFree') : formatMoney(price.amount),
      mode: price.pricingMode,
    };
  }

  function isPixOnlyProvider(id: BillingProviderId): boolean {
    const entry = providerCapabilitiesMap.get(id);
    if (!entry) {
      return id === 'abacate_pay' || id === 'woovi';
    }
    return entry.capabilities.pixOneTime && !entry.capabilities.recurringCard;
  }

  async function copyQrCode(): Promise<void> {
    if (!qrOutcome || typeof navigator === 'undefined' || !navigator.clipboard?.writeText) {
      return;
    }
    try {
      await navigator.clipboard.writeText(qrOutcome.code);
      qrCopied = true;
    } catch {
      qrCopied = false;
    }
  }

  async function handleSubmit(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    submitAttempted = true;
    submitError = null;
    planError = null;

    if (!selectedPlan || !selectedPrice) {
      planError = t('public.checkout.validationSelectPlan');
      focusElement('checkout-plans-section');
      return;
    }

    if (isPwyw && (amountError !== null || effectiveAmountMinor === null)) {
      amountTouched = true;
      focusElement('checkout-amount');
      return;
    }

    if (effectiveAmountMinor === null) {
      submitError = t('public.checkout.validationInvalidAmount');
      return;
    }

    if (emailError !== null) {
      emailTouched = true;
      focusElement('checkout-email');
      return;
    }

    if (effectiveAmountMinor > 0 && (availableProviders.length === 0 || effectiveProvider === null)) {
      submitError = t('public.checkout.noProvidersNotice');
      return;
    }

    const payload: Record<string, unknown> = {
      email: email.trim(),
      name: name.trim() === '' ? null : name.trim(),
      priceId: selectedPrice.id,
      planCode: selectedPlan.planCode,
      amountMinor: effectiveAmountMinor,
      marketingConsent,
    };
    if (effectiveAmountMinor > 0 && effectiveProvider !== null) {
      payload.provider = effectiveProvider;
    }

    let redirecting = false;
    submitting = true;

    try {
      const response = await fetch('/checkout/public', {
        method: 'POST',
        credentials: 'same-origin',
        headers: csrfHeaders(),
        body: JSON.stringify(payload),
      });

      let responseBody: unknown = null;
      try {
        responseBody = await response.json();
      } catch {
        responseBody = null;
      }

      if (!response.ok) {
        if (response.status === 429) {
          submitError = t('public.checkout.errorRateLimit');
        } else {
          submitError = extractErrorMessage(responseBody, t('public.checkout.errorGeneric'));
        }
        return;
      }

      const outcome = extractOutcome(responseBody);
      if (!outcome) {
        submitError = t('public.checkout.errorGeneric');
        return;
      }

      if (outcome.checkoutUrl !== null) {
        const safeUrl = safeExternalRedirectUrl(outcome.checkoutUrl);
        if (safeUrl === null) {
          submitError = t('public.checkout.errorRedirectUnsafe');
          return;
        }
        redirecting = true;
        window.location.assign(safeUrl);
        return;
      }

      if (outcome.qrCode !== null) {
        qrOutcome = {
          leadId: outcome.leadId,
          code: outcome.qrCode,
          thanksUrl: safeRelativeThanksUrl(outcome.thanksUrl),
          provider: outcome.provider,
        };
        qrCopied = false;
        return;
      }

      const thanksUrl = safeRelativeThanksUrl(outcome.thanksUrl);
      if (thanksUrl !== null) {
        redirecting = true;
        router.visit(thanksUrl);
        return;
      }

      submitError = t('public.checkout.errorGeneric');
    } catch {
      submitError = t('public.checkout.errorGeneric');
    } finally {
      if (!redirecting) {
        submitting = false;
      }
    }
  }

  const grantMeta = $derived(grant ? grantStatusMeta(grant.status) : null);

  const linkOutlineClass =
    'inline-flex min-h-10 items-center justify-center gap-2 rounded-md border border-input bg-background px-4 py-2 text-sm font-medium text-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background';
  const linkPrimaryClass =
    'inline-flex min-h-10 items-center justify-center gap-2 rounded-md bg-primary px-4 py-2 text-sm font-medium text-primary-foreground transition-colors hover:bg-primary/90 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background';
</script>

<svelte:head>
  <title>{t('public.checkout.title')} — {shell.props.appName}</title>
</svelte:head>

<PublicLayout maxWidth="5xl" onLocaleChange={handleLocaleChange}>
  <div class="space-y-8">
    {#if grant !== null && grantMeta !== null}
      {const StatusIcon = $derived(grantMeta.icon)}
      <div class="mx-auto max-w-3xl space-y-6">
        <div class="flex flex-wrap items-center justify-between gap-3">
          <div class="space-y-2">
            <Badge variant="secondary">{t('public.checkout.guestBadge')}</Badge>
            <h1 class="text-2xl font-semibold tracking-tight sm:text-3xl">
              {t('public.checkout.grantTitle')}
            </h1>
            <p class="text-sm text-muted-foreground sm:text-base">
              {t('public.checkout.grantSubtitle')}
            </p>
          </div>
          <Badge variant={grantMeta.badgeVariant} class="px-3 py-1.5 text-sm">
            <StatusIcon class="size-4 shrink-0" aria-hidden="true" />
            <span>{grantMeta.label}</span>
          </Badge>
        </div>

        <Alert variant={grantMeta.alertVariant} role="status">
          <StatusIcon class="mt-0.5 size-5 shrink-0" aria-hidden="true" />
          <div class="space-y-1">
            <AlertTitle>{grantMeta.label}</AlertTitle>
            <AlertDescription>{grantMeta.notice}</AlertDescription>
          </div>
        </Alert>

        <Card>
          <CardHeader>
            <CardTitle as="h2" class="text-lg">{t('public.checkout.grantTitle')}</CardTitle>
            <CardDescription>{t('public.checkout.grantSubtitle')}</CardDescription>
          </CardHeader>
          <CardContent>
            <dl class="divide-y divide-border text-sm">
              <div class="grid grid-cols-1 gap-1 py-3 sm:grid-cols-3 sm:gap-4">
                <dt class="font-medium text-muted-foreground">
                  {t('public.checkout.grantLeadId')}
                </dt>
                <dd class="font-mono text-xs break-all text-foreground sm:col-span-2">
                  {grant.leadId}
                </dd>
              </div>

              <div class="grid grid-cols-1 gap-1 py-3 sm:grid-cols-3 sm:gap-4">
                <dt class="font-medium text-muted-foreground">
                  {t('public.checkout.grantPlan')}
                </dt>
                <dd class="font-medium text-foreground sm:col-span-2">
                  {planDisplayName(grant.planCode)}
                </dd>
              </div>

              <div class="grid grid-cols-1 gap-1 py-3 sm:grid-cols-3 sm:gap-4">
                <dt class="font-medium text-muted-foreground">
                  {t('public.checkout.grantAmount')}
                </dt>
                <dd class="tabular-nums text-foreground sm:col-span-2">
                  {#if grant.amountMinor === 0}
                    <Badge variant="success">{t('public.checkout.presetFree')}</Badge>
                  {:else}
                    <span class="font-medium">
                      {formatMoney({ minorUnits: grant.amountMinor, currency: grant.currency })}
                    </span>
                  {/if}
                </dd>
              </div>

              <div class="grid grid-cols-1 gap-1 py-3 sm:grid-cols-3 sm:gap-4">
                <dt class="font-medium text-muted-foreground">
                  {t('public.checkout.grantMode')}
                </dt>
                <dd class="text-foreground sm:col-span-2">
                  {pricingModeLabel(grant.pricingMode)}
                </dd>
              </div>

              <div class="grid grid-cols-1 gap-1 py-3 sm:grid-cols-3 sm:gap-4">
                <dt class="font-medium text-muted-foreground">
                  {t('public.checkout.grantEmail')}
                </dt>
                <dd class="break-all text-foreground sm:col-span-2">{grant.email}</dd>
              </div>

              {#if grant.name !== null && grant.name.trim() !== ''}
                <div class="grid grid-cols-1 gap-1 py-3 sm:grid-cols-3 sm:gap-4">
                  <dt class="font-medium text-muted-foreground">
                    {t('public.checkout.grantName')}
                  </dt>
                  <dd class="text-foreground sm:col-span-2">{grant.name}</dd>
                </div>
              {/if}

              {#if grant.provider !== null}
                <div class="grid grid-cols-1 gap-1 py-3 sm:grid-cols-3 sm:gap-4">
                  <dt class="font-medium text-muted-foreground">
                    {t('public.checkout.grantProvider')}
                  </dt>
                  <dd class="text-foreground sm:col-span-2">
                    {providerLabel(grant.provider)}
                  </dd>
                </div>
              {/if}

              <div class="grid grid-cols-1 gap-1 py-3 sm:grid-cols-3 sm:gap-4">
                <dt class="font-medium text-muted-foreground">
                  {t('public.checkout.marketingConsentLabel')}
                </dt>
                <dd class="text-foreground sm:col-span-2">
                  {grant.marketingConsent
                    ? t('public.checkout.grantMarketingOptIn')
                    : t('public.checkout.grantMarketingOptOut')}
                </dd>
              </div>

              <div class="grid grid-cols-1 gap-1 py-3 sm:grid-cols-3 sm:gap-4">
                <dt class="font-medium text-muted-foreground">
                  {t('public.checkout.grantCreatedAt')}
                </dt>
                <dd class="tabular-nums text-foreground sm:col-span-2">
                  {formatDate(grant.createdAt)}
                </dd>
              </div>
            </dl>
          </CardContent>
          <CardFooter class="flex flex-wrap gap-3">
            <Link href="/checkout/public" class={linkPrimaryClass}>
              {t('public.checkout.grantNewCheckout')}
            </Link>
            <Link href="/" class={linkOutlineClass}>
              <ArrowLeft class="size-4 shrink-0" aria-hidden="true" />
              <span>{t('public.checkout.backToHome')}</span>
            </Link>
          </CardFooter>
        </Card>
      </div>
    {:else}
      <div class="flex flex-wrap items-end justify-between gap-4">
        <div class="space-y-2">
          <Badge variant="secondary">{t('public.checkout.guestBadge')}</Badge>
          <h1 class="text-2xl font-semibold tracking-tight sm:text-3xl">
            {t('public.checkout.title')}
          </h1>
          <p class="max-w-2xl text-sm text-muted-foreground sm:text-base">
            {t('public.checkout.description')}
          </p>
        </div>
        <Link href="/" class={linkOutlineClass}>
          <ArrowLeft class="size-4 shrink-0" aria-hidden="true" />
          <span>{t('public.checkout.backToHome')}</span>
        </Link>
      </div>

      {#if plans.length === 0}
        <Card class="mx-auto max-w-xl">
          <CardHeader>
            <CardTitle as="h2">{t('public.checkout.noPlansTitle')}</CardTitle>
            <CardDescription>{t('public.checkout.noPlansDescription')}</CardDescription>
          </CardHeader>
          <CardFooter>
            <Link href="/" class={linkOutlineClass}>
              <ArrowLeft class="size-4 shrink-0" aria-hidden="true" />
              <span>{t('public.checkout.backToHome')}</span>
            </Link>
          </CardFooter>
        </Card>
      {:else}
        <div class="grid gap-6 lg:grid-cols-12 lg:items-start">
          <section
            id="checkout-plans-section"
            tabindex="-1"
            aria-labelledby="checkout-plans-heading"
            class="space-y-4 lg:col-span-7"
          >
            <h2 id="checkout-plans-heading" class="text-lg font-semibold tracking-tight">
              {t('public.checkout.plansHeading')}
            </h2>

            {#if planError !== null}
              <Alert variant="destructive" role="alert">
                <CircleAlert class="mt-0.5 size-4 shrink-0" aria-hidden="true" />
                <AlertDescription>{planError}</AlertDescription>
              </Alert>
            {/if}

            <div class="grid gap-4 sm:grid-cols-2 lg:grid-cols-1">
              {#each plans as plan (plan.id)}
                {const isSelected = $derived(selectedPlan?.planCode === plan.planCode)}
                {const summary = $derived(priceSummaryForPlan(plan))}
                <button
                  type="button"
                  aria-pressed={isSelected}
                  onclick={() => selectPlan(plan)}
                  class={cn(
                    'flex min-h-10 w-full flex-col gap-4 rounded-xl border p-5 text-left transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background',
                    isSelected
                      ? 'border-primary bg-primary/5 ring-1 ring-primary'
                      : 'border-border bg-card hover:border-primary/50 hover:bg-accent/40',
                  )}
                >
                  <div class="flex w-full flex-wrap items-start justify-between gap-3">
                    <div class="space-y-1">
                      <div class="flex flex-wrap items-center gap-2">
                        <span class="text-base font-semibold text-foreground">{plan.name}</span>
                        {#if summary !== null}
                          <Badge variant="outline">{pricingModeLabel(summary.mode)}</Badge>
                        {/if}
                      </div>
                      {#if plan.description !== null && plan.description.trim() !== ''}
                        <p class="text-sm text-muted-foreground">{plan.description}</p>
                      {/if}
                    </div>

                    <div class="flex flex-col items-end gap-1.5">
                      {#if summary !== null}
                        <span class="text-lg font-semibold tabular-nums text-foreground">
                          {summary.label}
                        </span>
                      {/if}
                      <Badge variant={isSelected ? 'default' : 'secondary'}>
                        {#if isSelected}
                          <Check class="size-3.5 shrink-0" aria-hidden="true" />
                          <span>{t('public.checkout.selectedPlan')}</span>
                        {:else}
                          <span>{t('public.checkout.selectPlan')}</span>
                        {/if}
                      </Badge>
                    </div>
                  </div>

                  {#if plan.features.length > 0}
                    <div class="w-full space-y-2 border-t border-border/60 pt-3">
                      <p class="text-xs font-medium tracking-wide text-muted-foreground uppercase">
                        {t('public.checkout.includedFeatures')}
                      </p>
                      <ul class="grid gap-1.5 text-sm text-foreground sm:grid-cols-2">
                        {#each plan.features as feature (feature)}
                          <li class="flex items-start gap-2">
                            <Check
                              class="mt-0.5 size-4 shrink-0 text-primary"
                              aria-hidden="true"
                            />
                            <span>{feature}</span>
                          </li>
                        {/each}
                      </ul>
                    </div>
                  {/if}
                </button>
              {/each}
            </div>

            {#if selectedPlanActivePrices.length > 1}
              <div class="space-y-2 pt-2">
                <div
                  role="group"
                  aria-label={t('public.checkout.amountLabel')}
                  class="flex flex-wrap gap-2"
                >
                  {#each selectedPlanActivePrices as price (price.id)}
                    {const active = $derived(selectedPrice?.id === price.id)}
                    <button
                      type="button"
                      aria-pressed={active}
                      onclick={() => selectPrice(price)}
                      class={cn(
                        'inline-flex min-h-10 items-center gap-2 rounded-md border px-3 py-2 text-sm font-medium transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background',
                        active
                          ? 'border-primary bg-primary text-primary-foreground'
                          : 'border-input bg-background text-foreground hover:bg-accent hover:text-accent-foreground',
                      )}
                    >
                      <span class="tabular-nums">{formatMoney(price.amount)}</span>
                      <span class="opacity-80">·</span>
                      <span>{providerLabel(price.provider)}</span>
                      <span class="opacity-80">·</span>
                      <span>{pricingModeLabel(price.pricingMode)}</span>
                    </button>
                  {/each}
                </div>
              </div>
            {/if}
          </section>

          <div class="lg:col-span-5 lg:sticky lg:top-6">
            {#if qrOutcome !== null}
              <Card>
                <CardHeader>
                  <div class="flex items-center gap-2">
                    <QrCode class="size-5 shrink-0 text-primary" aria-hidden="true" />
                    <CardTitle as="h2">{t('public.checkout.qrTitle')}</CardTitle>
                  </div>
                  <CardDescription>{t('public.checkout.qrDescription')}</CardDescription>
                </CardHeader>
                <CardContent class="space-y-4">
                  <div class="rounded-lg border border-border bg-muted/50 p-3">
                    <pre
                      class="select-all break-all whitespace-pre-wrap font-mono text-xs text-foreground"
                    >{qrOutcome.code}</pre>
                  </div>

                  <div class="flex flex-wrap gap-2">
                    <Button variant="default" onclick={copyQrCode}>
                      {#if qrCopied}
                        <Check class="size-4 shrink-0" aria-hidden="true" />
                        <span>{t('public.checkout.qrCopied')}</span>
                      {:else}
                        <Copy class="size-4 shrink-0" aria-hidden="true" />
                        <span>{t('public.checkout.qrCopy')}</span>
                      {/if}
                    </Button>
                    {#if qrOutcome.thanksUrl !== null}
                      <Link href={qrOutcome.thanksUrl} class={linkOutlineClass}>
                        {t('public.checkout.qrViewConfirmation')}
                      </Link>
                    {/if}
                  </div>
                </CardContent>
                <CardFooter>
                  <p class="font-mono text-xs text-muted-foreground">
                    {t('public.checkout.grantLeadId')}: {qrOutcome.leadId}
                  </p>
                </CardFooter>
              </Card>
            {:else}
              <Card>
                <CardHeader>
                  <CardTitle as="h2">
                    {selectedPlan ? selectedPlan.name : t('public.checkout.title')}
                  </CardTitle>
                  {#if selectedPrice !== null}
                    <CardDescription>
                      {pricingModeLabel(selectedPrice.pricingMode)}
                    </CardDescription>
                  {/if}
                </CardHeader>

                <CardContent>
                  <form class="space-y-6" novalidate onsubmit={handleSubmit}>
                    {#if selectedPrice !== null}
                      {#if selectedPrice.pricingMode === 'pay_what_you_want'}
                        <div class="space-y-3">
                          <Label for="checkout-amount">
                            {t('public.checkout.amountLabel')}
                          </Label>

                          {#if pwywPresets.length > 0}
                            <div
                              role="group"
                              aria-label={t('public.checkout.presetGroupLabel')}
                              class="flex flex-wrap gap-2"
                            >
                              {#each pwywPresets as preset (preset)}
                                {const presetSelected = $derived(parsedAmountMinor === preset)}
                                {const isSuggested = $derived(
                                  preset > 0 && preset === selectedPrice.amount.minorUnits,
                                )}
                                <button
                                  type="button"
                                  aria-pressed={presetSelected}
                                  onclick={() => selectPreset(preset)}
                                  class={cn(
                                    'inline-flex min-h-10 items-center gap-1.5 rounded-md border px-3 py-1.5 text-sm font-medium tabular-nums transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background',
                                    presetSelected
                                      ? 'border-primary bg-primary text-primary-foreground'
                                      : 'border-input bg-background text-foreground hover:bg-accent hover:text-accent-foreground',
                                  )}
                                >
                                  <span>
                                    {preset === 0
                                      ? t('public.checkout.presetFree')
                                      : formatMoney({
                                          minorUnits: preset,
                                          currency: selectedPrice.amount.currency,
                                        })}
                                  </span>
                                  {#if isSuggested}
                                    <span
                                      class={cn(
                                        'text-xs font-normal',
                                        presetSelected
                                          ? 'text-primary-foreground/85'
                                          : 'text-muted-foreground',
                                      )}
                                    >
                                      ({t('public.checkout.presetSuggested')})
                                    </span>
                                  {/if}
                                </button>
                              {/each}
                            </div>
                          {/if}

                          <div
                            class="flex min-h-10 items-center rounded-md border border-input bg-background shadow-sm focus-within:ring-2 focus-within:ring-ring focus-within:ring-offset-2 focus-within:ring-offset-background has-[[aria-invalid=true]]:border-destructive"
                          >
                            <span
                              aria-hidden="true"
                              class="select-none border-e border-input px-3 text-sm font-medium text-muted-foreground"
                            >
                              {currencyPrefix(selectedPrice.amount.currency)}
                            </span>
                            <Input
                              id="checkout-amount"
                              type="text"
                              inputmode="decimal"
                              autocomplete="off"
                              spellcheck="false"
                              class="border-0 bg-transparent tabular-nums shadow-none focus-visible:ring-0 focus-visible:ring-offset-0"
                              bind:value={amountInput}
                              aria-invalid={showAmountError ? 'true' : undefined}
                              aria-describedby={showAmountError
                                ? 'checkout-amount-error checkout-amount-hint'
                                : 'checkout-amount-hint'}
                              oninput={() => {
                                submitError = null;
                              }}
                              onblur={() => {
                                amountTouched = true;
                              }}
                            />
                          </div>

                          <p
                            id="checkout-amount-hint"
                            class="text-xs text-muted-foreground tabular-nums"
                          >
                            {#if amountRangeHint !== null}
                              {amountRangeHint}
                            {/if}
                            {t('public.checkout.customAmountHint')}
                            {#if selectedPrice.minAmountMinor === 0 && payableFloor > 0}
                              ({formatMoney({
                                minorUnits: payableFloor,
                                currency: selectedPrice.amount.currency,
                              })}+)
                            {/if}
                          </p>

                          {#if showAmountError && amountError !== null}
                            <p
                              id="checkout-amount-error"
                              role="alert"
                              class="text-xs font-medium text-destructive"
                            >
                              {amountError}
                            </p>
                          {/if}

                          {#if isFreeSelected}
                            <Alert variant="success">
                              <Gift class="mt-0.5 size-4 shrink-0" aria-hidden="true" />
                              <div class="space-y-1">
                                <AlertTitle>{t('public.checkout.freeCalloutTitle')}</AlertTitle>
                                <AlertDescription>
                                  {t('public.checkout.freeCalloutBody')}
                                </AlertDescription>
                              </div>
                            </Alert>
                          {/if}
                        </div>
                      {:else}
                        <div class="flex items-center justify-between gap-4 rounded-lg border border-border bg-muted/40 p-4">
                          <span class="text-sm font-medium text-muted-foreground">
                            {t('public.checkout.fixedAmountLabel')}
                          </span>
                          <span class="text-xl font-semibold tabular-nums text-foreground">
                            {formatMoney(selectedPrice.amount)}
                          </span>
                        </div>
                      {/if}
                    {/if}

                    {#if isPaidAmount}
                      <div class="space-y-2">
                        <p class="text-sm font-medium text-foreground">
                          {t('public.checkout.providerHeading')}
                        </p>

                        {#if availableProviders.length === 0}
                          <Alert variant="warning">
                            <CircleAlert class="mt-0.5 size-4 shrink-0" aria-hidden="true" />
                            <AlertDescription>
                              {t('public.checkout.noProvidersNotice')}
                            </AlertDescription>
                          </Alert>
                        {:else if availableProviders.length > 1}
                          <div
                            role="group"
                            aria-label={t('public.checkout.providerHeading')}
                            class="grid grid-cols-2 gap-2"
                          >
                            {#each availableProviders as providerId (providerId)}
                              {const active = $derived(effectiveProvider === providerId)}
                              <button
                                type="button"
                                aria-pressed={active}
                                onclick={() => {
                                  selectedProvider = providerId;
                                  submitError = null;
                                }}
                                class={cn(
                                  'inline-flex min-h-10 items-center justify-center gap-2 rounded-md border px-3 py-2 text-sm font-medium transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background',
                                  active
                                    ? 'border-primary bg-primary text-primary-foreground'
                                    : 'border-input bg-background text-foreground hover:bg-accent hover:text-accent-foreground',
                                )}
                              >
                                {#if isPixOnlyProvider(providerId)}
                                  <QrCode class="size-4 shrink-0" aria-hidden="true" />
                                {:else}
                                  <CreditCard class="size-4 shrink-0" aria-hidden="true" />
                                {/if}
                                <span>{providerLabel(providerId)}</span>
                              </button>
                            {/each}
                          </div>
                        {:else if effectiveProvider !== null}
                          <div class="flex items-center gap-2 rounded-md border border-border bg-muted/40 px-3 py-2 text-sm text-foreground">
                            {#if isPixOnlyProvider(effectiveProvider)}
                              <QrCode class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" />
                            {:else}
                              <CreditCard class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" />
                            {/if}
                            <span>{providerLabel(effectiveProvider)}</span>
                          </div>
                        {/if}
                      </div>
                    {/if}

                    <Separator />

                    <div class="space-y-4">
                      <h3 class="text-sm font-semibold text-foreground">
                        {t('public.checkout.contactHeading')}
                      </h3>

                      <div class="space-y-1.5">
                        <Label for="checkout-email">{t('public.checkout.emailLabel')}</Label>
                        <Input
                          id="checkout-email"
                          type="email"
                          inputmode="email"
                          autocomplete="email"
                          required
                          placeholder={t('public.checkout.emailPlaceholder')}
                          bind:value={email}
                          aria-invalid={showEmailError ? 'true' : undefined}
                          aria-describedby={showEmailError
                            ? 'checkout-email-error checkout-email-hint'
                            : 'checkout-email-hint'}
                          oninput={() => {
                            submitError = null;
                          }}
                          onblur={() => {
                            emailTouched = true;
                          }}
                        />
                        <p id="checkout-email-hint" class="text-xs text-muted-foreground">
                          {t('public.checkout.emailHint')}
                        </p>
                        {#if showEmailError && emailError !== null}
                          <p
                            id="checkout-email-error"
                            role="alert"
                            class="text-xs font-medium text-destructive"
                          >
                            {emailError}
                          </p>
                        {/if}
                      </div>

                      <div class="space-y-1.5">
                        <Label for="checkout-name">{t('public.checkout.nameLabel')}</Label>
                        <Input
                          id="checkout-name"
                          type="text"
                          autocomplete="name"
                          placeholder={t('public.checkout.namePlaceholder')}
                          bind:value={name}
                        />
                      </div>

                      <label
                        for="checkout-marketing"
                        class="flex min-h-10 cursor-pointer items-start gap-3 rounded-md border border-border/70 p-3 transition-colors hover:bg-accent/40"
                      >
                        <input
                          id="checkout-marketing"
                          type="checkbox"
                          bind:checked={marketingConsent}
                          aria-describedby="checkout-marketing-hint"
                          class="mt-0.5 size-4 shrink-0 rounded border-input accent-primary focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
                        />
                        <span class="space-y-0.5 text-sm">
                          <span class="block font-medium text-foreground">
                            {t('public.checkout.marketingConsentLabel')}
                          </span>
                          <span
                            id="checkout-marketing-hint"
                            class="block text-xs text-muted-foreground"
                          >
                            {t('public.checkout.marketingConsentHint')}
                          </span>
                        </span>
                      </label>
                    </div>

                    {#if submitError !== null}
                      <Alert variant="destructive" role="alert">
                        <CircleAlert class="mt-0.5 size-4 shrink-0" aria-hidden="true" />
                        <AlertDescription>{submitError}</AlertDescription>
                      </Alert>
                    {/if}

                    <Button
                      type="submit"
                      size="lg"
                      class="w-full"
                      disabled={submitting || paidBlockedByProviders}
                    >
                      {#if submitting}
                        <LoaderCircle class="size-4 shrink-0 animate-spin" aria-hidden="true" />
                      {:else if isFreeSelected}
                        <Gift class="size-4 shrink-0" aria-hidden="true" />
                      {:else}
                        <ShieldCheck class="size-4 shrink-0" aria-hidden="true" />
                      {/if}
                      <span>{submitLabel}</span>
                    </Button>

                    <p class="text-center text-xs text-muted-foreground">
                      {t('public.checkout.privacyNote')}
                    </p>
                  </form>
                </CardContent>
              </Card>
            {/if}
          </div>
        </div>
      {/if}
    {/if}
  </div>
</PublicLayout>
