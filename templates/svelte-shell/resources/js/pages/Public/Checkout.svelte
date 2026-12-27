<script lang="ts">
  import { tick, untrack } from 'svelte';
  import { Link, router } from '@inertiajs/svelte';
  import {
    Check,
    CheckCircle2,
    CircleAlert,
    LoaderCircle,
    Lock,
    ShieldCheck,
    UserPlus,
  } from '@lucide/svelte';
  import CheckoutAmountControl from '@/components/checkout/CheckoutAmountControl.svelte';
  import CheckoutReceipt, {
    type PixReceiptOutcome,
  } from '@/components/checkout/CheckoutReceipt.svelte';
  import CheckoutVitrine from '@/components/checkout/CheckoutVitrine.svelte';
  import Alert from '@/components/ui/Alert.svelte';
  import AlertDescription from '@/components/ui/AlertDescription.svelte';
  import AlertTitle from '@/components/ui/AlertTitle.svelte';
  import Badge from '@/components/ui/Badge.svelte';
  import Button from '@/components/ui/Button.svelte';
  import Input from '@/components/ui/Input.svelte';
  import Label from '@/components/ui/Label.svelte';
  import Select from '@/components/ui/Select.svelte';
  import Separator from '@/components/ui/Separator.svelte';
  import type { SelectOption } from '@/components/ui/types';
  import PublicLayout from '@/layouts/PublicLayout.svelte';
  import { minorUnitExponent, registerMessages } from '@/lib/i18n';
  import { checkoutEnMessages, checkoutPtBrMessages } from '@/lib/i18n-checkout';
  import { useI18n } from '@/lib/i18n.svelte';
  import { useShell } from '@/lib/shell.svelte';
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

  registerMessages('en', { ...checkoutEnMessages });
  registerMessages('pt-BR', { ...checkoutPtBrMessages });

  let {
    plans,
    defaultCurrency,
    providers,
    grant,
  }: PublicCheckoutPageProps = $props();

  const shell = useShell();
  const i18n = useI18n();
  const t = i18n.t;
  const formatMoney = i18n.formatMoney;

  const displayAppName = $derived(shell.props.appName?.trim() || 'App');

  function providerLabel(id: BillingProviderId): string {
    switch (id) {
      case 'stripe':
        return t('public.checkout.providerStripe');
      case 'polar':
        return t('public.checkout.providerPolar');
      case 'abacate_pay':
        return t('public.checkout.providerAbacatePay');
      case 'woovi':
        return t('public.checkout.providerWoovi');
      default:
        return id;
    }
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
      case 'other':
      default:
        return t('billing.common.other');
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
      const parts = new Intl.NumberFormat(i18n.locale.locale, {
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
    if (trimmed.startsWith('/')) {
      return isSafeLocalPath(trimmed);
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

  /* ------------------------------------------------------------------------ */
  /* State A — Thank-you / Grant view                                         */
  /* ------------------------------------------------------------------------ */

  const grantStatusMeta = $derived.by<{
    variant: 'success' | 'warning' | 'destructive' | 'secondary';
    label: string;
    subtitle: string;
  }>(() => {
    const status = grant?.status ?? '';
    switch (status) {
      case 'granted':
        return {
          variant: 'success',
          label: t('public.checkout.grantStatusGranted'),
          subtitle: t('public.checkout.grantNoticeFree'),
        };
      case 'paid':
        return {
          variant: 'success',
          label: t('public.checkout.grantStatusPaid'),
          subtitle: t('public.checkout.grantNoticePaid'),
        };
      case 'pending':
        return {
          variant: 'warning',
          label: t('public.checkout.grantStatusPending'),
          subtitle: t('public.checkout.grantNoticePending'),
        };
      case 'failed':
        return {
          variant: 'destructive',
          label: t('public.checkout.grantStatusFailed'),
          subtitle: t('public.checkout.grantNoticeFailed'),
        };
      default:
        return {
          variant: 'secondary',
          label: status,
          subtitle: t('public.checkout.grantSubtitle'),
        };
    }
  });

  let lastTrackedGrantKey: string | null = null;

  $effect(() => {
    if (!grant) {
      lastTrackedGrantKey = null;
      return;
    }
    const key = `${grant.leadId}:${grant.status}`;
    if (key === lastTrackedGrantKey) {
      return;
    }
    lastTrackedGrantKey = key;
    trackEvent('checkout_public_completed', {
      mode: grant.amountMinor > 0 ? 'paid' : 'free',
      status: grant.status,
    });
  });

  /* ------------------------------------------------------------------------ */
  /* State B — Guest checkout state                                           */
  /* ------------------------------------------------------------------------ */

  const initialPlan = untrack(() => plans.find((plan) => hasActivePrice(plan)) ?? plans[0] ?? null);

  let selectedPlanId = $state<string>(untrack(() => initialPlan?.id ?? ''));
  let selectedPriceId = $state<string>(
    untrack(() => (initialPlan ? (primaryPriceFor(initialPlan)?.id ?? '') : '')),
  );
  let selectedProviderValue = $state<string>('');
  let selectedPaymentMethod = $state<string>('');
  let pwywAmountInput = $state<string>('');
  let email = $state<string>('');
  let name = $state<string>('');
  let marketingConsent = $state<boolean>(false);

  let emailDirty = $state(false);
  let amountDirty = $state(false);
  let submitAttempted = $state(false);
  let submitting = $state(false);
  let submitError = $state<string | null>(null);
  let pixOutcome = $state<PixReceiptOutcome | null>(null);
  let optionalNameExpanded = $state(false);

  const selectedPlan = $derived<PublicCheckoutPlanDto | null>(
    plans.find((plan) => plan.id === selectedPlanId) ?? null,
  );

  const availablePrices = $derived.by<PlanPriceDto[]>(() => {
    if (!selectedPlan) {
      return [];
    }
    const active = activePricesFor(selectedPlan);
    return active.length > 0 ? active : selectedPlan.prices;
  });

  const selectedPrice = $derived<PlanPriceDto | null>(
    availablePrices.find((price) => price.id === selectedPriceId) ?? availablePrices[0] ?? null,
  );

  const priceOptions = $derived<SelectOption[]>(
    availablePrices.map((price) => ({
      value: price.id,
      label: `${price.amount.currency} · ${formatMoney(price.amount)} · ${providerLabel(price.provider)} (${price.environment})`,
    })),
  );

  const isPwyw = $derived(selectedPrice?.pricingMode === 'pay_what_you_want');

  const activeCurrency = $derived(
    selectedPrice?.amount.currency ?? defaultCurrency ?? 'USD',
  );

  const pricingModeLabel = $derived(
    isPwyw ? t('public.checkout.pricingModePwyw') : t('public.checkout.pricingModeFixed'),
  );

  const formattedZero = $derived(formatMoney({ minorUnits: 0, currency: activeCurrency }));

  const minPayableFloor = $derived(activeCurrency.trim().toUpperCase() === 'BRL' ? 100 : 50);

  const parsedPwywMinor = $derived.by<number | null>(() => {
    if (!isPwyw) {
      return null;
    }
    return parseDecimalToMinor(pwywAmountInput, activeCurrency);
  });

  const effectiveAmountMinor = $derived.by<number | null>(() => {
    if (!selectedPrice) {
      return null;
    }
    if (isPwyw) {
      return parsedPwywMinor;
    }
    return selectedPrice.amount.minorUnits;
  });

  const formattedTotal = $derived.by(() => {
    if (effectiveAmountMinor === null) {
      return '';
    }
    return formatMoney({
      minorUnits: effectiveAmountMinor,
      currency: activeCurrency,
    });
  });

  const isFreeAccess = $derived(
    isPwyw &&
      selectedPrice !== null &&
      selectedPrice.minAmountMinor === 0 &&
      parsedPwywMinor === 0,
  );

  const showOptionalName = $derived(
    !isFreeAccess || optionalNameExpanded || name.trim() !== '',
  );

  $effect(() => {
    if (!isFreeAccess) {
      optionalNameExpanded = true;
    }
  });

  function expandOptionalName(): void {
    optionalNameExpanded = true;
    void tick().then(() => {
      document.getElementById('public-checkout-name')?.focus();
    });
  }

  const canSwitchToFree = $derived(
    isPwyw && selectedPrice !== null && selectedPrice.minAmountMinor === 0,
  );

  const isPaid = $derived(effectiveAmountMinor !== null && effectiveAmountMinor > 0);

  const pwywPresets = $derived.by<number[]>(() => {
    const price = selectedPrice;
    if (!price || price.pricingMode !== 'pay_what_you_want') {
      return [];
    }
    const suggested = price.amount.minorUnits;
    const floor = minPayableFloor;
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

  function formatPricePill(price: PlanPriceDto): string {
    return `${price.amount.currency.toUpperCase()} · ${formatMoney(price.amount)}`;
  }

  function formatPriceMeta(price: PlanPriceDto): string {
    return providerLabel(price.provider);
  }

  function presetLabel(minorUnits: number): string {
    const amount = formatMoney({ minorUnits, currency: activeCurrency });
    if (minorUnits === 0) {
      return t('public.checkout.v2.amountFreeShort');
    }
    if (
      selectedPrice &&
      minorUnits === selectedPrice.amount.minorUnits &&
      minorUnits > 0
    ) {
      return `${amount} · ${t('public.checkout.presetSuggested')}`;
    }
    return amount;
  }

  const amountHint = $derived.by(() => {
    const price = selectedPrice;
    if (!price || !isPwyw) {
      return '';
    }
    const minFormatted = formatMoney({
      minorUnits: price.minAmountMinor,
      currency: activeCurrency,
    });
    if (price.maxAmountMinor !== null) {
      const maxFormatted = formatMoney({
        minorUnits: price.maxAmountMinor,
        currency: activeCurrency,
      });
      return t('public.checkout.amountRangeWithMax', {
        min: minFormatted,
        max: maxFormatted,
      });
    }
    return t('public.checkout.amountRangeNoMax', { min: minFormatted });
  });

  const rawAmountError = $derived.by<string | null>(() => {
    const price = selectedPrice;
    if (!price || !isPwyw) {
      return null;
    }
    const parsed = parsedPwywMinor;
    if (parsed === null) {
      return t('public.checkout.validationInvalidAmount');
    }
    const currency = activeCurrency;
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
    const floor = minPayableFloor;
    if (parsed >= 1 && parsed < floor) {
      return t('public.checkout.validationBelowFloor', {
        floor: formatMoney({ minorUnits: floor, currency }),
        free: t('public.checkout.presetFree'),
      });
    }
    return null;
  });

  const amountError = $derived(amountDirty || submitAttempted ? rawAmountError : null);

  const rawEmailError = $derived.by<string | null>(() => {
    const trimmed = email.trim();
    if (trimmed === '') {
      return t('public.checkout.validationEmailRequired');
    }
    if (!isValidEmail(trimmed)) {
      return t('public.checkout.validationEmailInvalid');
    }
    return null;
  });

  const emailError = $derived(emailDirty || submitAttempted ? rawEmailError : null);

  const providerOptions = $derived<SelectOption[]>(
    providers.map((entry) => ({
      value: providerKey(entry),
      label: `${providerLabel(entry.provider)} · ${entry.environment}`,
    })),
  );

  const selectedProvider = $derived<ProviderCapabilityDto | null>(
    providers.find((entry) => providerKey(entry) === selectedProviderValue) ?? null,
  );

  const paymentMethodOptions = $derived.by<SelectOption[]>(() => {
    if (!selectedProvider) {
      return [];
    }
    return supportedMethods(selectedProvider.capabilities).map((kind) => ({
      value: kind,
      label: paymentMethodLabel(kind),
    }));
  });

  const providerError = $derived.by<string | null>(() => {
    if (!submitAttempted || !isPaid || providers.length === 0) {
      return null;
    }
    return selectedProvider === null ? t('public.checkout.noProvidersNotice') : null;
  });

  const paymentMethodError = $derived.by<string | null>(() => {
    if (
      !submitAttempted ||
      !isPaid ||
      providers.length === 0 ||
      paymentMethodOptions.length === 0
    ) {
      return null;
    }
    return selectedPaymentMethod === '' ? t('billing.plans.paymentMethodPlaceholder') : null;
  });

  const submitDisabled = $derived(
    submitting || !selectedPlan || !selectedPrice || (isPaid && providers.length === 0),
  );

  const submitCtaLabel = $derived.by(() => {
    if (submitting) {
      return t('public.checkout.submitting');
    }
    if (isFreeAccess) {
      return t('public.checkout.v2.submitFree');
    }
    if (formattedTotal && effectiveAmountMinor !== null && effectiveAmountMinor > 0) {
      return t('public.checkout.v2.submitPaidWithAmount', { amount: formattedTotal });
    }
    return t('public.checkout.submitPaid');
  });

  const amountDescribedBy = $derived.by(() => {
    const ids = ['public-checkout-amount-hint'];
    if (amountError) {
      ids.unshift('public-checkout-amount-error');
    }
    return ids.join(' ');
  });

  function syncProviderForPrice(price: PlanPriceDto | null): void {
    if (providers.length === 0) {
      selectedProviderValue = '';
      return;
    }
    const exactMatch = price
      ? providers.find(
          (entry) =>
            entry.provider === price.provider && entry.environment === price.environment,
        )
      : undefined;
    const providerMatch = price
      ? providers.find((entry) => entry.provider === price.provider)
      : undefined;
    const chosen = exactMatch ?? providerMatch ?? providers[0];
    selectedProviderValue = chosen ? providerKey(chosen) : '';
  }

  function syncAmountInputForPrice(price: PlanPriceDto | null): void {
    if (price && price.pricingMode === 'pay_what_you_want') {
      pwywAmountInput = formatMinorToInput(
        price.amount.minorUnits,
        price.amount.currency,
        i18n.locale.locale,
      );
    } else {
      pwywAmountInput = '';
    }
    amountDirty = false;
  }

  $effect(() => {
    const price = selectedPrice;
    untrack(() => {
      syncProviderForPrice(price);
      syncAmountInputForPrice(price);
    });
  });

  $effect(() => {
    const options = paymentMethodOptions;
    untrack(() => {
      if (options.length === 0) {
        selectedPaymentMethod = '';
        return;
      }
      if (!options.some((option) => option.value === selectedPaymentMethod)) {
        selectedPaymentMethod = options[0]?.value ?? '';
      }
    });
  });

  function handleLocaleChange(newLocale: string): void {
    if (isPwyw && selectedPrice && parsedPwywMinor !== null) {
      pwywAmountInput = formatMinorToInput(parsedPwywMinor, activeCurrency, newLocale);
    }
  }

  function selectPlan(plan: PublicCheckoutPlanDto): void {
    selectedPlanId = plan.id;
    const nextPrice = primaryPriceFor(plan);
    selectedPriceId = nextPrice?.id ?? '';
    submitError = null;
    pixOutcome = null;
  }

  function selectPreset(minorUnits: number): void {
    pwywAmountInput = formatMinorToInput(minorUnits, activeCurrency, i18n.locale.locale);
    amountDirty = true;
    submitError = null;
  }

  function focusFirstInvalidField(): void {
    void tick().then(() => {
      if (isPwyw && rawAmountError) {
        document.getElementById('public-checkout-amount')?.focus();
        return;
      }
      if (isPaid && providers.length > 1 && selectedProvider === null) {
        document.getElementById('public-checkout-provider')?.focus();
        return;
      }
      if (isPaid && paymentMethodOptions.length > 0 && selectedPaymentMethod === '') {
        document.getElementById('public-checkout-payment-method')?.focus();
        return;
      }
      if (rawEmailError) {
        document.getElementById('public-checkout-email')?.focus();
      }
    });
  }

  async function submitCheckout(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    if (submitting) {
      return;
    }
    submitAttempted = true;
    emailDirty = true;
    amountDirty = true;
    submitError = null;

    if (!selectedPlan || !selectedPrice) {
      submitError = t('public.checkout.validationSelectPlan');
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
    if (paid) {
      if (providers.length === 0) {
        submitError = t('public.checkout.noProvidersNotice');
        return;
      }
      if (selectedProvider === null) {
        focusFirstInvalidField();
        return;
      }
      if (paymentMethodOptions.length > 0 && selectedPaymentMethod === '') {
        focusFirstInvalidField();
        return;
      }
    }

    if (rawEmailError !== null) {
      focusFirstInvalidField();
      return;
    }

    const trimmedName = name.trim();
    const payload: Record<string, unknown> = {
      email: email.trim(),
      ...(trimmedName !== '' ? { name: trimmedName } : {}),
      priceId: selectedPrice.id,
      planCode: selectedPlan.planCode,
      amountMinor,
      ...(paid
        ? {
            provider: selectedProvider?.provider,
            environment: selectedProvider?.environment,
            ...(selectedPaymentMethod !== ''
              ? { paymentMethod: selectedPaymentMethod }
              : {}),
          }
        : {}),
      marketingConsent,
    };

    submitting = true;
    trackEvent('checkout_public_started', {
      mode: paid ? 'paid' : 'free',
      currency: activeCurrency,
      amount_minor: amountMinor,
      interval: selectedPrice.interval,
      provider: paid ? (selectedProvider?.provider ?? null) : null,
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
        submitError =
          response.status === 429
            ? t('public.checkout.errorRateLimit')
            : extractErrorMessage(body, t('public.checkout.errorGeneric'));
        return;
      }

      if (typeof body !== 'object' || body === null) {
        submitError = t('public.checkout.errorGeneric');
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
        pixOutcome = {
          leadId: typeof record.leadId === 'string' ? record.leadId : '',
          status: typeof record.status === 'string' ? record.status : 'pending',
          thanksUrl: isSafeLocalPath(thanksUrl) ? thanksUrl.trim() : null,
          qrCode: qrCode.trim(),
          amountFormatted: formattedTotal || undefined,
        };
        return;
      }

      if (isSafeLocalPath(thanksUrl)) {
        router.visit(thanksUrl.trim());
        return;
      }

      submitError = t('public.checkout.errorGeneric');
    } catch {
      submitError = t('public.checkout.errorGeneric');
    } finally {
      submitting = false;
    }
  }

  const primaryLinkClass =
    'inline-flex min-h-11 items-center justify-center gap-2 rounded-lg bg-primary px-4 py-2 text-sm font-medium text-primary-foreground transition-colors hover:bg-primary/90 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background sm:min-h-10';
  const outlineLinkClass =
    'inline-flex min-h-11 items-center justify-center gap-2 rounded-lg border border-input bg-background px-4 py-2 text-sm font-medium text-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background sm:min-h-10';
</script>

<svelte:head>
  <title>
    {grant !== null ? t('public.checkout.grantTitle') : t('public.checkout.title')}
  </title>
</svelte:head>

<PublicLayout maxWidth="6xl" checkoutMode={true} onLocaleChange={handleLocaleChange}>
  <!-- State A: Thank-you / Grant view -->
  {#if grant !== null}
    <CheckoutReceipt {grant} {grantStatusMeta} {providerLabel} />
  {:else}
    <!-- State B: Guest PWYW / One-time checkout -->
    <div class="grid gap-6">
      <div class="grid gap-1.5">
        <h1 class="text-2xl font-semibold tracking-tight text-foreground sm:text-3xl">
          {t('public.checkout.title')}
        </h1>
        <p class="max-w-2xl text-sm text-muted-foreground sm:text-base">
          {t('public.checkout.description')}
        </p>
      </div>

      <!-- Empty plans state -->
      {#if plans.length === 0}
        <section class="grid max-w-xl gap-4 rounded-xl border border-border/80 bg-card p-6">
          <div class="grid gap-1.5">
            <h2 class="text-lg font-semibold text-foreground">
              {t('public.checkout.noPlansTitle')}
            </h2>
            <p class="text-sm text-muted-foreground">
              {t('public.checkout.noPlansDescription')}
            </p>
          </div>
          <div class="flex flex-wrap gap-3">
            <Link href="/contact" class={outlineLinkClass}>
              {t('footer.contact')}
            </Link>
            <Link href="/" class={primaryLinkClass}>
              {t('public.checkout.backToHome')}
            </Link>
          </div>
        </section>
      {:else if pixOutcome !== null}
        <!-- Inline PIX QR code outcome -->
        <CheckoutReceipt
          pix={pixOutcome}
          {providerLabel}
          onBackToCheckout={() => {
            pixOutcome = null;
          }}
        />
      {:else}
        <!-- Split Vitrine + Balcão checkout form -->
        <form class="grid gap-6" novalidate onsubmit={(e) => void submitCheckout(e)}>
          <!-- Multi-plan selector (no numbered step headings) -->
          {#if plans.length > 1}
            <div
              role="group"
              aria-label={t('public.checkout.v2.planSelectorLabel')}
              class="grid gap-3 sm:grid-cols-2 lg:grid-cols-3"
            >
              {#each plans as plan (plan.id)}
                {const isSelected = $derived(selectedPlanId === plan.id)}
                {const planPrice = $derived(primaryPriceFor(plan))}
                <button
                  type="button"
                  aria-pressed={isSelected}
                  class={cn(
                    'flex flex-col justify-between gap-3 rounded-xl border p-4 text-start transition-[border-color,background-color] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background',
                    isSelected
                      ? 'border-primary bg-primary/5'
                      : 'border-border/80 bg-card hover:border-primary/50',
                  )}
                  onclick={() => selectPlan(plan)}
                >
                  <div class="grid gap-2">
                    <div class="flex flex-wrap items-start justify-between gap-2">
                      <span class="text-sm font-semibold text-foreground">{plan.name}</span>
                      {#if planPrice}
                        <Badge
                          variant={planPrice.pricingMode === 'pay_what_you_want'
                            ? 'info'
                            : 'secondary'}
                        >
                          {planPrice.pricingMode === 'pay_what_you_want'
                            ? t('public.checkout.pricingModePwyw')
                            : t('public.checkout.pricingModeFixed')}
                        </Badge>
                      {/if}
                    </div>
                    {#if planPrice}
                      <p class="text-lg font-semibold tabular-nums text-foreground">
                        {formatMoney(planPrice.amount)}
                      </p>
                    {/if}
                    {#if plan.description}
                      <p class="line-clamp-2 text-xs text-muted-foreground">
                        {plan.description}
                      </p>
                    {/if}
                  </div>

                  <div class="flex items-center justify-between border-t border-border/60 pt-2.5">
                    <span
                      class={cn(
                        'text-xs font-medium',
                        isSelected ? 'text-primary' : 'text-muted-foreground',
                      )}
                    >
                      {isSelected
                        ? t('public.checkout.selectedPlan')
                        : t('public.checkout.selectPlan')}
                    </span>
                    {#if isSelected}
                      <CheckCircle2 class="size-4 text-primary" aria-hidden="true" />
                    {:else}
                      <Check class="size-4 text-transparent" aria-hidden="true" />
                    {/if}
                  </div>
                </button>
              {/each}
            </div>
          {/if}

          <!-- Asymmetric 5/7 split: Vitrine (left) + Conversion Corridor (right) -->
          {#if selectedPlan && selectedPrice}
            <div class="grid gap-5 lg:grid-cols-12 lg:items-start lg:gap-8">
              <div class="lg:col-span-5">
                <CheckoutVitrine
                  plan={selectedPlan}
                  price={selectedPrice}
                  currency={activeCurrency}
                  {effectiveAmountMinor}
                  appName={displayAppName}
                  {pricingModeLabel}
                  {formattedZero}
                  {formattedTotal}
                />
              </div>

              <section
                aria-label={t('public.checkout.v2.detailsHeading')}
                class="grid gap-6 rounded-xl border border-border/80 bg-card p-5 sm:p-7 lg:col-span-7"
              >
                {#if submitError}
                  <Alert variant="destructive" role="alert">
                    <CircleAlert
                      class="mt-0.5 size-5 shrink-0 text-destructive"
                      aria-hidden="true"
                    />
                    <AlertDescription class="text-foreground/90">
                      {submitError}
                    </AlertDescription>
                  </Alert>
                {/if}

                <CheckoutAmountControl
                  bind:amountInput={pwywAmountInput}
                  prices={availablePrices}
                  {selectedPriceId}
                  {priceOptions}
                  {isPwyw}
                  {activeCurrency}
                  currencySymbol={currencyPrefix(activeCurrency)}
                  fixedAmountFormatted={formatMoney(selectedPrice.amount)}
                  {pricingModeLabel}
                  presets={pwywPresets}
                  {parsedPwywMinor}
                  {amountHint}
                  {amountError}
                  {amountDescribedBy}
                  {formatPricePill}
                  {formatPriceMeta}
                  formatPresetLabel={presetLabel}
                  onSelectPriceId={(id) => {
                    selectedPriceId = id;
                  }}
                  onSelectPreset={selectPreset}
                  onBlurAmount={() => {
                    amountDirty = true;
                  }}
                />

                <!-- Smart Free vs Paid state -->
                {#if isFreeAccess}
                  <Alert variant="success" role="status" aria-live="polite">
                    <ShieldCheck
                      class="mt-0.5 size-5 shrink-0 text-success"
                      aria-hidden="true"
                    />
                    <div class="grid gap-0.5">
                      <AlertTitle>{t('public.checkout.freeCalloutTitle')}</AlertTitle>
                      <AlertDescription class="text-foreground/90">
                        {t('public.checkout.v2.freeAccessNotice')}
                      </AlertDescription>
                    </div>
                  </Alert>
                {:else if isPaid}
                  {#if providers.length === 0}
                    <Alert variant="warning" role="alert">
                      <CircleAlert
                        class="mt-0.5 size-5 shrink-0 text-warning"
                        aria-hidden="true"
                      />
                      <div class="grid gap-3">
                        <div class="grid gap-1">
                          <AlertTitle>{t('public.checkout.v2.noProvidersTitle')}</AlertTitle>
                          <AlertDescription class="text-foreground/90">
                            {t('public.checkout.noProvidersNotice')}
                          </AlertDescription>
                        </div>
                        {#if canSwitchToFree}
                          <div>
                            <Button
                              type="button"
                              variant="outline"
                              size="sm"
                              class="min-h-11 border-warning/50 bg-background text-foreground hover:bg-warning/10 sm:min-h-10"
                              onclick={() => selectPreset(0)}
                            >
                              {t('public.checkout.v2.noProvidersActionFree', {
                                amount: formattedZero,
                              })}
                            </Button>
                          </div>
                        {/if}
                      </div>
                    </Alert>
                  {:else}
                    <div class="grid gap-4">
                      <!-- Provider selection: pills for <=5, <select> for >5 -->
                      {#if providers.length > 1}
                        <div class="grid gap-2">
                          {#if providers.length <= 5}
                            <span class="text-sm font-medium leading-none text-foreground">
                              {t('public.checkout.providerHeading')}
                            </span>
                            <div
                              id="public-checkout-provider"
                              role="group"
                              tabindex="-1"
                              aria-label={t('public.checkout.providerHeading')}
                              class="flex flex-wrap gap-2 focus-visible:outline-none"
                            >
                              {#each providerOptions as option (option.value)}
                                {const isSelected = $derived(selectedProviderValue === option.value)}
                                <button
                                  type="button"
                                  aria-pressed={isSelected}
                                  class={cn(
                                    'inline-flex min-h-11 items-center justify-center rounded-lg border px-3.5 text-sm font-medium transition-[border-color,background-color,color] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background sm:min-h-10',
                                    isSelected
                                      ? 'border-primary bg-primary text-primary-foreground'
                                      : 'border-border bg-background text-foreground hover:border-primary/50 hover:bg-muted/50',
                                  )}
                                  onclick={() => {
                                    selectedProviderValue = String(option.value);
                                  }}
                                >
                                  {option.label}
                                </button>
                              {/each}
                            </div>
                          {:else}
                            <Label for="public-checkout-provider">
                              {t('public.checkout.providerHeading')}
                            </Label>
                            <Select
                              id="public-checkout-provider"
                              bind:value={selectedProviderValue}
                              options={providerOptions}
                              aria-invalid={providerError ? 'true' : undefined}
                              aria-describedby={providerError
                                ? 'public-checkout-provider-error'
                                : undefined}
                            />
                          {/if}
                          {#if providerError}
                            <p
                              id="public-checkout-provider-error"
                              role="alert"
                              class="flex items-center gap-1.5 text-sm font-medium text-destructive"
                            >
                              <CircleAlert class="size-4 shrink-0" aria-hidden="true" />
                              <span>{providerError}</span>
                            </p>
                          {/if}
                        </div>
                      {/if}

                      <!-- Payment method selection: pills for <=5, <select> for >5 -->
                      {#if paymentMethodOptions.length > 0}
                        <div class="grid gap-2">
                          {#if paymentMethodOptions.length <= 5}
                            <span class="text-sm font-medium leading-none text-foreground">
                              {t('billing.plans.paymentMethodLabel')}
                            </span>
                            <div
                              id="public-checkout-payment-method"
                              role="group"
                              tabindex="-1"
                              aria-label={t('billing.plans.paymentMethodLabel')}
                              class="flex flex-wrap gap-2 focus-visible:outline-none"
                            >
                              {#each paymentMethodOptions as option (option.value)}
                                {const isSelected = $derived(selectedPaymentMethod === option.value)}
                                <button
                                  type="button"
                                  aria-pressed={isSelected}
                                  class={cn(
                                    'inline-flex min-h-11 items-center justify-center rounded-lg border px-3.5 text-sm font-medium transition-[border-color,background-color,color] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background sm:min-h-10',
                                    isSelected
                                      ? 'border-primary bg-primary text-primary-foreground'
                                      : 'border-border bg-background text-foreground hover:border-primary/50 hover:bg-muted/50',
                                  )}
                                  onclick={() => {
                                    selectedPaymentMethod = String(option.value);
                                  }}
                                >
                                  {option.label}
                                </button>
                              {/each}
                            </div>
                          {:else}
                            <Label for="public-checkout-payment-method">
                              {t('billing.plans.paymentMethodLabel')}
                            </Label>
                            <Select
                              id="public-checkout-payment-method"
                              bind:value={selectedPaymentMethod}
                              options={paymentMethodOptions}
                              aria-invalid={paymentMethodError ? 'true' : undefined}
                              aria-describedby={paymentMethodError
                                ? 'public-checkout-payment-method-error'
                                : undefined}
                            />
                          {/if}
                          {#if paymentMethodError}
                            <p
                              id="public-checkout-payment-method-error"
                              role="alert"
                              class="flex items-center gap-1.5 text-sm font-medium text-destructive"
                            >
                              <CircleAlert class="size-4 shrink-0" aria-hidden="true" />
                              <span>{paymentMethodError}</span>
                            </p>
                          {/if}
                        </div>
                      {/if}
                    </div>
                  {/if}
                {/if}

                <Separator />

                <!-- Minimal customer details -->
                <div class="grid gap-4">
                  <div class="grid gap-1">
                    <h2 class="text-base font-semibold tracking-tight text-foreground">
                      {t('public.checkout.v2.detailsHeading')}
                    </h2>
                    <p class="text-xs text-muted-foreground">
                      {t('public.checkout.v2.detailsHint')}
                    </p>
                  </div>

                  <div class={cn('grid gap-4', showOptionalName && 'sm:grid-cols-2')}>
                    <div class="grid gap-2">
                      <Label for="public-checkout-email">
                        {t('public.checkout.emailLabel')}
                      </Label>
                      <Input
                        id="public-checkout-email"
                        bind:value={email}
                        type="email"
                        inputmode="email"
                        autocomplete="email"
                        name="email"
                        required
                        class="min-h-11 shadow-none sm:min-h-10"
                        placeholder={t('public.checkout.emailPlaceholder')}
                        aria-invalid={emailError ? 'true' : undefined}
                        aria-describedby={emailError ? 'public-checkout-email-error' : undefined}
                        onblur={() => {
                          emailDirty = true;
                        }}
                      />
                      {#if emailError}
                        <p
                          id="public-checkout-email-error"
                          role="alert"
                          class="flex items-center gap-1.5 text-sm font-medium text-destructive"
                        >
                          <CircleAlert class="size-4 shrink-0" aria-hidden="true" />
                          <span>{emailError}</span>
                        </p>
                      {/if}
                    </div>

                    {#if showOptionalName}
                      <div class="grid gap-2">
                        <Label for="public-checkout-name">
                          {t('public.checkout.nameLabel')}
                        </Label>
                        <Input
                          id="public-checkout-name"
                          bind:value={name}
                          type="text"
                          autocomplete="name"
                          name="name"
                          class="min-h-11 shadow-none sm:min-h-10"
                          placeholder={t('public.checkout.namePlaceholder')}
                        />
                      </div>
                    {/if}
                  </div>

                  {#if !showOptionalName}
                    <div>
                      <button
                        type="button"
                        class="inline-flex min-h-11 items-center gap-1.5 rounded-md px-2 text-sm font-medium text-muted-foreground transition-colors hover:bg-muted/60 hover:text-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background sm:min-h-10"
                        onclick={expandOptionalName}
                      >
                        <UserPlus class="size-4 shrink-0" aria-hidden="true" />
                        <span>{t('public.checkout.v2.addOptionalName')}</span>
                      </button>
                    </div>
                  {/if}

                  <label
                    for="public-checkout-marketing"
                    class="flex min-h-11 w-fit cursor-pointer items-center gap-2.5 text-sm text-foreground sm:min-h-10"
                  >
                    <input
                      id="public-checkout-marketing"
                      bind:checked={marketingConsent}
                      type="checkbox"
                      name="marketingConsent"
                      class="size-4 shrink-0 rounded border-input accent-primary"
                    />
                    <span>{t('public.checkout.marketingConsentLabel')}</span>
                  </label>
                </div>

                <!-- Flat full-width primary CTA -->
                <div class="grid gap-3 pt-1">
                  <Button
                    type="submit"
                    size="lg"
                    disabled={submitDisabled}
                    class="min-h-12 w-full rounded-lg text-base font-semibold tabular-nums"
                  >
                    {#if submitting}
                      <LoaderCircle class="size-4 animate-spin" aria-hidden="true" />
                    {/if}
                    <span>{submitCtaLabel}</span>
                  </Button>

                  <p
                    class="flex flex-wrap items-center justify-center gap-1.5 text-center text-xs text-muted-foreground"
                  >
                    <Lock class="size-3.5 shrink-0" aria-hidden="true" />
                    <span>
                      {isFreeAccess
                        ? t('public.checkout.v2.ctaClickTriggerFree', { amount: formattedZero })
                        : t('public.checkout.v2.ctaClickTriggerPaid')}
                    </span>
                  </p>
                </div>
              </section>
            </div>
          {/if}
        </form>
      {/if}
    </div>
  {/if}
</PublicLayout>
