<script lang="ts">
  import { untrack } from 'svelte';
  import { Link, router } from '@inertiajs/svelte';
  import {
    CalendarClock,
    CheckCircle2,
    CircleAlert,
    Lock,
    X,
  } from '@lucide/svelte';
  import BillingSubNav from '@/components/billing/BillingSubNav.svelte';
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
  import Dialog from '@/components/ui/Dialog.svelte';
  import Input from '@/components/ui/Input.svelte';
  import Label from '@/components/ui/Label.svelte';
  import Select from '@/components/ui/Select.svelte';
  import type { SelectOption } from '@/components/ui/types';
  import AppLayout from '@/layouts/AppLayout.svelte';
  import { minorUnitExponent } from '@/lib/i18n';
  import { usePwywI18n } from '@/lib/i18n-pwyw';
  import { useI18n } from '@/lib/i18n.svelte';
  import { useShell } from '@/lib/shell.svelte';
  import { trackEvent } from '@/lib/telemetry';
  import { csrfHeaders, extractErrorMessage } from '@/lib/webauthn';
  import type {
    BillingIntervalDto,
    BillingOverviewPageProps,
    BillingProviderId,
    Money,
    PaymentMethodKindDto,
    PlanDto,
    PlanPriceDto,
    ProviderCapabilities,
    ProviderCapabilityDto,
    SubscriptionDto,
    SubscriptionStatusDto,
    TaxIdPolicy,
  } from '@/types/billing';

  type TaxIdType = 'cpf' | 'cnpj';
  type BillingIntervalFilter = 'all' | BillingIntervalDto;

  interface PlanCard {
    plan: PlanDto;
    price: PlanPriceDto | null;
  }

  interface PayerFormState {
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
    provider: string;
    environment: string;
    providerPriceId: string;
    interval: BillingIntervalDto;
    amount: Money;
    paymentMethod: PaymentMethodKindDto | '';
    successUrl: string;
    cancelUrl: string;
    payer: PayerFormState;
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

  const ACTIVE_SUBSCRIPTION_STATUSES = new Set<SubscriptionStatusDto>([
    'active',
    'trialing',
    'past_due',
    'awaiting_mandate',
    'paused',
  ]);

  let {
    plans,
    subscriptions,
    entitlements,
    providers,
    merchantCountry,
    defaultEnvironment,
  }: BillingOverviewPageProps = $props();

  const i18n = useI18n();
  const t = i18n.t;
  const formatMoney = i18n.formatMoney;
  const tPwyw = usePwywI18n().tPwyw;
  const shell = useShell();

  const taxIdTypeOptions = $derived<SelectOption[]>([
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

  const currentSubscription = $derived<SubscriptionDto | null>(
    subscriptions.find((sub) => ACTIVE_SUBSCRIPTION_STATUSES.has(sub.status)) ??
      subscriptions[0] ??
      null,
  );

  function computeInitialProviderValue(): string {
    const current =
      subscriptions.find((sub) => ACTIVE_SUBSCRIPTION_STATUSES.has(sub.status)) ??
      subscriptions[0] ??
      null;
    if (current) {
      const match = providers.find(
        (entry) =>
          entry.provider === current.provider && entry.environment === current.environment,
      );
      if (match) {
        return providerKey(match);
      }
    }
    const envMatch = providers.find((entry) => entry.environment === defaultEnvironment);
    const first = envMatch ?? providers[0];
    return first ? providerKey(first) : '';
  }

  let selectedProviderValue = $state(untrack(() => computeInitialProviderValue()));

  $effect(() => {
    if (providers.length === 0) {
      if (selectedProviderValue !== '') {
        selectedProviderValue = '';
      }
      return;
    }
    if (!providers.some((entry) => providerKey(entry) === selectedProviderValue)) {
      selectedProviderValue = computeInitialProviderValue();
    }
  });

  const providerOptions = $derived<SelectOption[]>(
    providers.map((entry) => ({
      value: providerKey(entry),
      label: `${providerLabel(entry.provider)} · ${entry.environment}`,
    })),
  );

  const selectedProvider = $derived<ProviderCapabilityDto | null>(
    providers.find((entry) => providerKey(entry) === selectedProviderValue) ?? null,
  );

  const capabilities = $derived<ProviderCapabilities | null>(
    selectedProvider?.capabilities ?? null,
  );

  const taxIdPolicy = $derived<TaxIdPolicy>(selectedProvider?.pixTaxIdPolicy ?? 'prohibited');

  const collectsPayerTaxFields = $derived(taxIdPolicy !== 'prohibited');
  const requiresPayerTaxFields = $derived(taxIdPolicy === 'required');

  const selectedMethods = $derived<PaymentMethodKindDto[]>(
    capabilities ? supportedMethods(capabilities) : [],
  );

  const paymentMethodOptions = $derived<SelectOption[]>(
    selectedMethods.map((method) => ({
      value: method,
      label: paymentMethodLabel(method),
    })),
  );

  const canCheckout = $derived(
    selectedProvider !== null && paymentMethodOptions.length > 0,
  );

  const pixAutoEnabled = $derived(shell.activeFlags['billing.pix_auto'] === true);

  const pricingVariant = $derived<string | null>(
    shell.activeExperiments['pricing_cta_copy'] ?? null,
  );

  const activePlans = $derived(
    [...plans].filter((plan) => plan.active).sort((left, right) => left.sortOrder - right.sortOrder),
  );

  function activePricesForPlan(plan: PlanDto): PlanPriceDto[] {
    const provider = selectedProvider;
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

  const availableIntervals = $derived.by<BillingIntervalDto[]>(() => {
    const present = new Set<BillingIntervalDto>();
    for (const plan of activePlans) {
      for (const price of activePricesForPlan(plan)) {
        present.add(price.interval);
      }
    }
    return INTERVAL_ORDER.filter((interval) => present.has(interval));
  });

  const hasRecurringAndOneTime = $derived(
    availableIntervals.includes('one_time') &&
      availableIntervals.some((interval) => interval !== 'one_time'),
  );

  function resolveDefaultInterval(intervals: readonly BillingIntervalDto[]): BillingIntervalFilter {
    if (intervals.includes('monthly') && intervals.includes('annually')) {
      return 'annually';
    }
    if (intervals.includes('one_time') && intervals.some((interval) => interval !== 'one_time')) {
      return 'all';
    }
    return intervals[0] ?? 'all';
  }

  let selectedInterval = $state<BillingIntervalFilter>(
    untrack(() => resolveDefaultInterval(availableIntervals)),
  );

  $effect(() => {
    const intervals = availableIntervals;
    untrack(() => {
      if (selectedInterval === 'all') {
        if (
          !intervals.includes('one_time') ||
          !intervals.some((interval) => interval !== 'one_time')
        ) {
          selectedInterval = resolveDefaultInterval(intervals);
        }
        return;
      }
      if (!intervals.includes(selectedInterval)) {
        selectedInterval = resolveDefaultInterval(intervals);
      }
    });
  });

  const intervalToggleOptions = $derived.by<BillingIntervalFilter[]>(() => {
    if (availableIntervals.length <= 1) {
      return [];
    }
    return hasRecurringAndOneTime ? [...availableIntervals, 'all'] : [...availableIntervals];
  });

  const yearlySavingsPct = $derived.by<number | null>(() => {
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
  });

  function providerPillLabel(entry: ProviderCapabilityDto): string {
    const sameProviderCount = providers.filter((item) => item.provider === entry.provider).length;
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
    const provider = selectedProvider;
    if (!provider) {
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

  const planCards = $derived<PlanCard[]>(
    activePlans.map((plan) => ({ plan, price: priceFor(plan) })),
  );

  const paidPlanCards = $derived<PlanCard[]>(planCards.filter((card) => !card.plan.isFree));
  const freePlanCards = $derived<PlanCard[]>(planCards.filter((card) => card.plan.isFree));
  const showFreeStrip = $derived(paidPlanCards.length > 0 && freePlanCards.length > 0);
  const displayedMainPlanCards = $derived<PlanCard[]>(showFreeStrip ? paidPlanCards : planCards);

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
    return currentSubscription !== null && currentSubscription.planKey === plan.planKey;
  }

  function isUnlockedPlan(plan: PlanDto): boolean {
    if (plan.features.length === 0) {
      return false;
    }
    const now = Date.now();
    return plan.features.every((feature) =>
      entitlements.some(
        (entry) =>
          entry.featureKey === feature &&
          entry.active &&
          !entry.revokedAt &&
          (entry.expiresAt === null || Date.parse(entry.expiresAt) > now),
      ),
    );
  }

  /** The `Unlocked` badge is scoped strictly to one-time plans. */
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

  /** Pro plan (or the first paid plan) that carries the A/B tested CTA copy. */
  const experimentPlanKey = $derived.by<string | null>(() => {
    const paid = activePlans.filter((plan) => !plan.isFree);
    const pro = paid.find((plan) => plan.planKey.toLowerCase().includes('pro'));
    return (pro ?? paid[0])?.planKey ?? null;
  });

  /**
   * Good-Better-Best featured plan: aligns with `experimentPlanKey` when an
   * experiment is active, picks the middle paid plan when `>=3` paid plans exist,
   * otherwise prefers `pro` or the highest-value non-free plan.
   */
  const featuredPlanKey = $derived.by<string | null>(() => {
    const paid = paidPlanCards;
    if (paid.length === 0) {
      return null;
    }
    if (pricingVariant !== null && experimentPlanKey !== null) {
      if (paid.some((card) => card.plan.planKey === experimentPlanKey)) {
        return experimentPlanKey;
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
    return featuredPlanKey !== null && plan.planKey === featuredPlanKey;
  }

  const checkoutEnabled = $derived(providers.length > 0);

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

  let checkoutOpen = $state(false);
  let checkoutProcessing = $state(false);
  let checkoutError = $state<string | null>(null);
  let selectedPlan = $state<PlanDto | null>(null);
  let pwywAmountInput = $state('');
  let payerFieldsExpanded = $state(true);
  let pwywSuccessBanner = $state<{ planName: string; formattedAmount: string } | null>(null);

  const selectedPrice = $derived<PlanPriceDto | null>(
    selectedPlan ? priceFor(selectedPlan) : null,
  );

  const isSelectedPwyw = $derived(isPwywPrice(selectedPrice));

  let checkoutForm = $state<CheckoutFormState>({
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
  });

  const pwywCurrency = $derived(selectedPrice?.amount.currency ?? checkoutForm.amount.currency);

  /** Smallest payable card amount per currency; anything below it must be $0. */
  const pwywMinPayableFloor = $derived(
    pwywCurrency.trim().toUpperCase() === 'BRL' ? 100 : 50,
  );

  const parsedPwywMinor = $derived<number | null>(
    isSelectedPwyw ? parseDecimalToMinor(pwywAmountInput, pwywCurrency) : null,
  );

  $effect(() => {
    const parsed = parsedPwywMinor;
    if (parsed !== null && isSelectedPwyw) {
      checkoutForm.amount.minorUnits = parsed;
    }
  });

  const pwywValidationError = $derived.by<string | null>(() => {
    const price = selectedPrice;
    if (!isPwywPrice(price)) {
      return null;
    }
    const parsed = parsedPwywMinor;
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
    const floor = pwywMinPayableFloor;
    if (parsed >= 1 && parsed < floor) {
      return tPwyw('billing.pwyw.validation.belowFloor', {
        floor: formatMoney({ minorUnits: floor, currency }),
      });
    }
    return null;
  });

  const isZeroPwywSelected = $derived.by<boolean>(() => {
    const price = selectedPrice;
    return isPwywPrice(price) && price.minAmountMinor === 0 && parsedPwywMinor === 0;
  });

  const pwywPresets = $derived.by<number[]>(() => {
    const price = selectedPrice;
    if (!isPwywPrice(price)) {
      return [];
    }
    const suggested = price.amount.minorUnits;
    const floor = pwywMinPayableFloor;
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
      // Card processors reject sub-floor charges, so never offer them.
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

  const canSubmitCheckout = $derived.by<boolean>(() => {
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
  });

  const submitButtonLabel = $derived.by<string>(() => {
    if (isZeroPwywSelected) {
      return tPwyw('billing.pwyw.submitFree');
    }
    if (isSelectedPwyw && parsedPwywMinor !== null && pwywValidationError === null) {
      return tPwyw('billing.pwyw.submitPaid', {
        amount: formatMoney({ minorUnits: parsedPwywMinor, currency: pwywCurrency }),
      });
    }
    return t('billing.plans.continueToPayment');
  });

  function presetButtonClass(minorUnits: number): string {
    return parsedPwywMinor === minorUnits
      ? 'border-primary bg-primary text-primary-foreground'
      : 'border-input bg-background text-foreground hover:bg-accent hover:text-accent-foreground';
  }

  function selectPwywPreset(minorUnits: number): void {
    const price = selectedPrice;
    if (!price) {
      return;
    }
    pwywAmountInput = formatMinorToInput(minorUnits, price.amount.currency, i18n.locale.locale);
    checkoutForm.amount.minorUnits = minorUnits;
    checkoutError = null;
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

  function setPaymentMethod(value: string): void {
    if (
      value === '' ||
      value === 'card' ||
      value === 'pix_automatico' ||
      value === 'pix_manual' ||
      value === 'boleto' ||
      value === 'other'
    ) {
      checkoutForm.paymentMethod = value;
    }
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
    trackEvent('billing_plan_checkout_opened', {
      plan_key: plan.planKey,
      interval: price.interval,
      is_pwyw: isPwywPrice(price),
    });
    const baseUrl = typeof window !== 'undefined' ? window.location.origin : '';
    selectedPlan = plan;
    checkoutError = null;
    checkoutForm.planKey = plan.planKey;
    checkoutForm.provider = provider?.provider ?? price.provider;
    checkoutForm.environment = provider?.environment ?? price.environment;
    checkoutForm.providerPriceId = price.providerPriceId;
    checkoutForm.interval = price.interval;
    checkoutForm.amount = {
      minorUnits: price.amount.minorUnits,
      currency: price.amount.currency,
    };
    checkoutForm.paymentMethod = selectedMethods[0] ?? '';
    checkoutForm.successUrl = `${baseUrl}/billing/subscription`;
    checkoutForm.cancelUrl = `${baseUrl}/billing/plans`;
    const prefilledEmail = (shell.user?.email ?? '').trim();
    const hasValidPrefilledEmail = prefilledEmail !== '' && prefilledEmail.includes('@');
    payerFieldsExpanded = !hasValidPrefilledEmail;
    checkoutForm.payer = {
      email: prefilledEmail,
      name: '',
      taxId: '',
      taxIdType: collectsPayerTaxFields ? 'cpf' : null,
      phone: '',
      zipCode: null,
      country: merchantCountry,
    };
    pwywAmountInput = isPwywPrice(price)
      ? formatMinorToInput(price.amount.minorUnits, price.amount.currency, i18n.locale.locale)
      : '';
    checkoutOpen = true;
  }

  function handleCheckoutSubmit(event: SubmitEvent): void {
    event.preventDefault();
    void submitCheckout();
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
        payerFieldsExpanded = true;
      }
    }
    const amountMinorUnits =
      isSelectedPwyw && parsedPwywMinor !== null
        ? parsedPwywMinor
        : checkoutForm.amount.minorUnits;
    checkoutError = null;
    checkoutProcessing = true;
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
        checkoutError = extractErrorMessage(payload, t('billing.plans.checkoutError'));
        return;
      }
      // Check `pwyw_zero` BEFORE `url` because zero-amount responses echo `success_url`.
      const rawStatus =
        typeof payload === 'object' && payload !== null
          ? ((payload as { raw_status?: unknown; rawStatus?: unknown }).raw_status ??
            (payload as { rawStatus?: unknown }).rawStatus)
          : undefined;
      if (rawStatus === 'pwyw_zero') {
        const planName = selectedPlan?.name ?? '';
        const formattedAmount = formatMoney({
          minorUnits: 0,
          currency: checkoutForm.amount.currency,
        });
        checkoutOpen = false;
        pwywSuccessBanner = { planName, formattedAmount };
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
          checkoutError = t('billing.plans.checkoutError');
          return;
        }
        window.location.assign(targetUrl);
        return;
      }
      checkoutOpen = false;
      router.reload();
    } catch {
      checkoutError = t('billing.plans.checkoutError');
    } finally {
      checkoutProcessing = false;
    }
  }
</script>

<svelte:head>
  <title>{t('billing.plans.title')}</title>
</svelte:head>

<AppLayout maxWidth="6xl">
  <div class="flex min-w-0 flex-col gap-6">
    <header class="flex flex-col gap-3 sm:flex-row sm:items-start sm:justify-between">
      <div class="grid gap-1">
        <h1 class="text-2xl font-semibold tracking-tight">{t('billing.plans.title')}</h1>
        <p class="text-sm text-muted-foreground">{t('billing.plans.description')}</p>
      </div>

      {#if currentSubscription}
        <Link
          href="/billing/subscription"
          class="inline-flex min-h-10 items-center justify-center gap-2 rounded-md border border-input bg-background px-4 text-sm font-medium text-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
        >
          <CalendarClock class="size-4" aria-hidden="true" />
          {t('nav.subscription')}
        </Link>
      {/if}
    </header>

    <BillingSubNav />

    {#if pwywSuccessBanner}
      <div role="status">
        <Alert variant="success" class="items-start">
          <CheckCircle2 class="mt-0.5 size-5 shrink-0 text-success" aria-hidden="true" />
          <div class="grid flex-1 gap-2">
            <AlertTitle>{tPwyw('billing.pwyw.successBannerTitle')}</AlertTitle>
            <AlertDescription class="text-foreground/90">
              {pwywSuccessBanner.planName
                ? tPwyw('billing.pwyw.successBannerDescription', {
                    plan: pwywSuccessBanner.planName,
                    amount: pwywSuccessBanner.formattedAmount,
                  })
                : tPwyw('billing.pwyw.successBannerDescriptionNoPlan', {
                    amount: pwywSuccessBanner.formattedAmount,
                  })}
            </AlertDescription>
            <div class="flex flex-wrap gap-2 pt-1">
              <Link
                href="/billing/payments"
                class="inline-flex min-h-10 items-center justify-center rounded-md border border-input bg-background px-3 text-sm font-medium text-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
              >
                {tPwyw('billing.pwyw.successBannerPaymentsLink')}
              </Link>
              <Link
                href="/billing"
                class="inline-flex min-h-10 items-center justify-center rounded-md border border-input bg-background px-3 text-sm font-medium text-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
              >
                {tPwyw('billing.pwyw.successBannerOverviewLink')}
              </Link>
            </div>
          </div>
          <Button
            variant="ghost"
            size="icon"
            class="shrink-0"
            aria-label={tPwyw('billing.pwyw.successBannerDismiss')}
            onclick={() => {
              pwywSuccessBanner = null;
            }}
          >
            <X class="size-4" aria-hidden="true" />
          </Button>
        </Alert>
      </div>
    {/if}

    {#if providers.length === 0}
      <div role="status">
        <Alert variant="warning">
          <CircleAlert class="mt-0.5 size-5 shrink-0 text-warning" aria-hidden="true" />
          <AlertDescription class="text-foreground/90">
            {t('billing.plans.noProviderNotice')}
          </AlertDescription>
        </Alert>
      </div>
    {/if}

    <section class="grid gap-4" aria-labelledby="billing-plans-heading">
      <div class="flex flex-wrap items-center justify-between gap-3">
        <div class="flex flex-wrap items-center gap-2">
          <h2 id="billing-plans-heading" class="text-lg font-semibold tracking-tight">
            {t('nav.plans')}
          </h2>
          {#if pixAutoEnabled}
            <Badge variant="info">{t('billing.plans.pixAutoBadge')}</Badge>
          {/if}
          {#if pricingVariant}
            <Badge variant="secondary">
              {t('billing.plans.experimentBadge', { variant: pricingVariant })}
            </Badge>
          {/if}
        </div>

        {#if intervalToggleOptions.length > 0 || providers.length > 1}
          <div
            role="region"
            aria-label={t('billing.rcd.controlsAria')}
            class="flex flex-wrap items-center gap-2"
          >
            {#if intervalToggleOptions.length > 0}
              <div
                role="group"
                aria-label={t('billing.rcd.intervalGroupAria')}
                class="inline-flex flex-wrap items-center gap-1 rounded-lg border border-border bg-muted/40 p-1"
              >
                {#each intervalToggleOptions as option (option)}
                  <button
                    type="button"
                    aria-pressed={selectedInterval === option}
                    class="inline-flex min-h-10 items-center gap-1.5 whitespace-nowrap rounded-md px-3 text-sm font-medium transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background {selectedInterval === option
                      ? 'bg-background font-semibold text-foreground'
                      : 'text-muted-foreground hover:text-foreground'}"
                    onclick={() => {
                      selectedInterval = option;
                    }}
                  >
                    <span>{intervalToggleLabel(option)}</span>
                    {#if option === 'annually' && yearlySavingsPct !== null}
                      <Badge variant="success" class="tabular-nums">
                        {t('billing.rcd.saveBadge', { pct: yearlySavingsPct })}
                      </Badge>
                    {/if}
                  </button>
                {/each}
              </div>
            {/if}

            {#if providers.length > 1 && providers.length <= 5}
              <div
                role="group"
                aria-label={t('billing.rcd.providerGroupAria')}
                class="inline-flex flex-wrap items-center gap-1 rounded-lg border border-border bg-muted/40 p-1"
              >
                {#each providers as entry (providerKey(entry))}
                  {const key = $derived(providerKey(entry))}
                  <button
                    type="button"
                    aria-pressed={selectedProviderValue === key}
                    class="inline-flex min-h-10 items-center whitespace-nowrap rounded-md px-3 text-sm font-medium transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background {selectedProviderValue === key
                      ? 'bg-background font-semibold text-foreground'
                      : 'text-muted-foreground hover:text-foreground'}"
                    onclick={() => {
                      selectedProviderValue = key;
                    }}
                  >
                    {providerPillLabel(entry)}
                  </button>
                {/each}
              </div>
            {:else if providers.length > 5}
              <div class="min-w-44">
                <Label for="billing-provider" class="sr-only">
                  {t('billing.plans.selectProviderLabel')}
                </Label>
                <Select
                  id="billing-provider"
                  bind:value={selectedProviderValue}
                  name="provider"
                  options={providerOptions}
                  placeholder={t('billing.plans.selectProviderPlaceholder')}
                />
              </div>
            {/if}
          </div>
        {/if}
      </div>

      {#if activePlans.length === 0}
        <p class="text-sm text-muted-foreground">
          {t('common.empty')}
        </p>
      {:else}
        <div class="grid gap-4 md:grid-cols-2 xl:grid-cols-3">
          {#each displayedMainPlanCards as card (card.plan.id)}
            {const featured = $derived(isFeaturedPlan(card.plan))}
            <Card
              class="flex min-w-0 flex-col {featured
                ? 'border-primary shadow-none ring-1 ring-primary/20'
                : ''}"
            >
              <CardHeader>
                <div class="flex flex-wrap items-center gap-2">
                  <CardTitle as="h3">{card.plan.name}</CardTitle>
                  {#if featured}
                    <Badge variant="default">
                      {t('billing.rcd.mostPopular')}
                    </Badge>
                  {/if}
                  {#if isCurrentPlan(card.plan)}
                    <Badge variant="success">
                      <CheckCircle2 class="size-3.5 shrink-0" aria-hidden="true" />
                      {t('billing.common.currentPlan')}
                    </Badge>
                  {/if}
                  {#if isUnlockedOneTimePlan(card)}
                    <Badge variant="success">
                      <CheckCircle2 class="size-3.5 shrink-0" aria-hidden="true" />
                      {tPwyw('billing.pwyw.unlockedBadge')}
                    </Badge>
                  {/if}
                  {#if isPwywPrice(card.price)}
                    <Badge variant="info">{tPwyw('billing.pwyw.badge')}</Badge>
                  {/if}
                </div>
                <CardDescription>{card.plan.description ?? ''}</CardDescription>
              </CardHeader>

              <CardContent class="grid flex-1 gap-4">
                <div class="grid gap-1">
                  {#if card.price}
                    <p class="flex flex-wrap items-baseline gap-2">
                      <span class="text-2xl font-semibold tabular-nums">
                        {formatMoney(card.price.amount)}
                      </span>
                      <span class="text-sm text-muted-foreground">
                        {intervalLabel(card.price.interval)}
                      </span>
                    </p>
                    {#if isPwywPrice(card.price)}
                      <p class="text-xs text-muted-foreground tabular-nums">
                        {tPwyw('billing.pwyw.suggestedFrom', {
                          min: formatMoney({
                            minorUnits: card.price.minAmountMinor,
                            currency: card.price.amount.currency,
                          }),
                        })}
                      </p>
                    {/if}
                  {:else if card.plan.isFree}
                    <p class="text-2xl font-semibold tabular-nums">
                      {t('billing.common.free')}
                    </p>
                  {:else}
                    <p class="text-sm text-muted-foreground">
                      {t('billing.plans.notAvailableFromProvider')}
                    </p>
                  {/if}
                </div>

                {#if card.plan.features.length > 0}
                  <ul class="grid gap-2">
                    {#each card.plan.features as feature, featureIndex (feature)}
                      <li
                        class="flex items-start gap-2 text-sm {featureEmphasisClass(
                          featureIndex,
                          card.plan.features.length,
                        )}"
                      >
                        <CheckCircle2
                          class="mt-0.5 size-4 shrink-0 {featureIndex === 0 ||
                          (card.plan.features.length > 1 &&
                            featureIndex === card.plan.features.length - 1)
                            ? 'text-success'
                            : 'text-muted-foreground'}"
                          aria-hidden="true"
                        />
                        <span>{feature}</span>
                      </li>
                    {/each}
                  </ul>
                {/if}
              </CardContent>

              <CardFooter class="mt-auto flex-col items-stretch gap-2">
                {#if card.price && !card.plan.isFree}
                  <Button
                    class="h-auto min-h-10 w-full whitespace-normal py-2 text-center leading-snug"
                    variant={featured ? 'default' : 'outline'}
                    disabled={!canOpenCard(card) ||
                      (!isPwywPrice(card.price) && isCurrentPlan(card.plan))}
                    onclick={() => openCheckout(card.plan)}
                  >
                    {checkoutButtonLabel(card)}
                    <span class="sr-only">{card.plan.name}</span>
                  </Button>
                {:else if card.plan.isFree}
                  <Button
                    class="h-auto min-h-10 w-full whitespace-normal py-2 text-center leading-snug"
                    variant="outline"
                    disabled
                  >
                    {t('billing.common.included')}
                  </Button>
                {:else}
                  <Button
                    class="h-auto min-h-10 w-full whitespace-normal py-2 text-center leading-snug"
                    variant="outline"
                    disabled
                  >
                    {t('billing.common.unavailable')}
                  </Button>
                {/if}
                {#if !card.plan.isFree && !canCheckout && !isZeroEligiblePwyw(card.price)}
                  <p class="text-xs text-muted-foreground">
                    {t('billing.plans.noProviderCheckoutHint')}
                  </p>
                {/if}
              </CardFooter>
            </Card>
          {/each}
        </div>

        {#if showFreeStrip}
          <div class="grid gap-3 rounded-xl border border-border bg-muted/30 p-4 sm:p-5">
            <div class="grid gap-0.5">
              <h3 class="text-sm font-semibold text-foreground">
                {t('billing.rcd.freeStripHeading')}
              </h3>
              <p class="text-xs text-muted-foreground">
                {t('billing.rcd.freeStripDescription')}
              </p>
            </div>

            {#each freePlanCards as card (card.plan.id)}
              <div
                class="flex flex-col gap-3 border-t border-border pt-3 sm:flex-row sm:items-center sm:justify-between"
              >
                <div class="grid gap-1">
                  <div class="flex flex-wrap items-center gap-2">
                    <p class="text-sm font-semibold text-foreground">{card.plan.name}</p>
                    <Badge variant="outline">{t('billing.common.free')}</Badge>
                    {#if isCurrentPlan(card.plan)}
                      <Badge variant="success">
                        <CheckCircle2 class="size-3.5 shrink-0" aria-hidden="true" />
                        {t('billing.common.currentPlan')}
                      </Badge>
                    {/if}
                  </div>
                  {#if card.plan.description}
                    <p class="text-xs text-muted-foreground">
                      {card.plan.description}
                    </p>
                  {/if}
                  {#if card.plan.features.length > 0}
                    <p class="text-xs text-muted-foreground">
                      {card.plan.features.join(' · ')}
                    </p>
                  {/if}
                </div>
                <Button variant="outline" disabled class="shrink-0 sm:self-center">
                  {t('billing.common.included')}
                </Button>
              </div>
            {/each}
          </div>
        {/if}
      {/if}

      {#if providers.length > 0}
        <div class="flex justify-start">
          <Link
            href="/billing"
            class="inline-flex min-h-10 items-center rounded-sm text-xs font-medium text-muted-foreground underline-offset-4 transition-colors hover:text-foreground hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
          >
            {t('billing.rcd.providerTechnicalLink')}
          </Link>
        </div>
      {/if}
    </section>

    <Dialog
      bind:open={checkoutOpen}
      title={selectedPlan
        ? t('billing.plans.checkoutTitle', { plan: selectedPlan.name })
        : t('billing.plans.checkoutTitleDefault')}
      description={t('billing.plans.checkoutDescription')}
    >
      <form class="grid gap-4" novalidate onsubmit={handleCheckoutSubmit}>
        {#if selectedPlan}
          <div class="rounded-lg border border-border p-3 text-sm">
            <p class="font-medium">{selectedPlan.name}</p>
            <p class="text-muted-foreground">
              {#if selectedProvider}
                <span class="tabular-nums">
                  {providerLabel(selectedProvider.provider)}
                </span>
              {:else if selectedPrice}
                <span class="tabular-nums">
                  {providerLabel(selectedPrice.provider)}
                </span>
              {/if}
              {#if selectedPrice}
                <span class="ms-2 tabular-nums">
                  {formatMoney(
                    isSelectedPwyw && parsedPwywMinor !== null && pwywValidationError === null
                      ? { minorUnits: parsedPwywMinor, currency: selectedPrice.amount.currency }
                      : selectedPrice.amount,
                  )}
                  · {intervalLabel(selectedPrice.interval)}
                </span>
              {/if}
            </p>
          </div>
        {/if}

        {#if isSelectedPwyw && selectedPrice}
          <div class="grid gap-3">
            {#if pwywPresets.length > 0}
              <div
                role="group"
                aria-label={tPwyw('billing.pwyw.presetGroupLabel')}
                class="flex flex-wrap gap-2"
              >
                {#each pwywPresets as preset (preset)}
                  <button
                    type="button"
                    aria-pressed={parsedPwywMinor === preset}
                    disabled={checkoutProcessing}
                    class="inline-flex min-h-10 items-center gap-1.5 rounded-md border px-3 text-sm font-medium tabular-nums transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background disabled:pointer-events-none disabled:opacity-50 {presetButtonClass(
                      preset,
                    )}"
                    onclick={() => selectPwywPreset(preset)}
                  >
                    <span>
                      {preset === 0
                        ? tPwyw('billing.pwyw.presetFree')
                        : formatMoney({
                            minorUnits: preset,
                            currency: selectedPrice.amount.currency,
                          })}
                    </span>
                    {#if preset === selectedPrice.amount.minorUnits && preset !== 0}
                      <span class="text-xs font-normal opacity-80">
                        · {tPwyw('billing.pwyw.presetSuggested')}
                      </span>
                    {/if}
                  </button>
                {/each}
              </div>
            {/if}

            <div class="grid gap-2">
              <Label for="checkout-pwyw-amount">{tPwyw('billing.pwyw.amountLabel')}</Label>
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
                  id="checkout-pwyw-amount"
                  bind:value={pwywAmountInput}
                  type="text"
                  name="pwyw_amount"
                  inputmode="decimal"
                  autocomplete="off"
                  spellcheck="false"
                  class="border-0 bg-transparent tabular-nums shadow-none focus-visible:ring-0 focus-visible:ring-offset-0"
                  aria-invalid={pwywValidationError !== null ? 'true' : undefined}
                  aria-describedby={pwywValidationError !== null
                    ? 'checkout-pwyw-range checkout-pwyw-error'
                    : 'checkout-pwyw-range'}
                  disabled={checkoutProcessing}
                />
              </div>
              <p id="checkout-pwyw-range" class="text-xs text-muted-foreground tabular-nums">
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
              {#if pwywValidationError}
                <p
                  id="checkout-pwyw-error"
                  class="text-sm font-medium text-destructive"
                  role="alert"
                >
                  {pwywValidationError}
                </p>
              {/if}
            </div>
          </div>
        {/if}

        {#if isZeroPwywSelected}
          <div role="status">
            <Alert variant="success">
              <CheckCircle2 class="mt-0.5 size-4 shrink-0 text-success" aria-hidden="true" />
              <div class="grid gap-1">
                <AlertTitle>{tPwyw('billing.pwyw.freeCalloutTitle')}</AlertTitle>
                <AlertDescription class="text-foreground/90">
                  {tPwyw('billing.pwyw.freeCalloutBody')}
                </AlertDescription>
              </div>
            </Alert>
          </div>
        {/if}

        {#if !isZeroPwywSelected}
          <div class="grid gap-2">
            <Label for={paymentMethodOptions.length > 5 ? 'checkout-payment-method' : undefined}>
              {t('billing.plans.paymentMethodLabel')}
            </Label>
            {#if paymentMethodOptions.length > 0 && paymentMethodOptions.length <= 5}
              <div
                role="group"
                aria-label={t('billing.rcd.paymentMethodGroupAria')}
                class="flex flex-wrap gap-2"
              >
                {#each paymentMethodOptions as option (option.value)}
                  <button
                    type="button"
                    aria-pressed={checkoutForm.paymentMethod === option.value}
                    disabled={checkoutProcessing}
                    class="inline-flex min-h-10 items-center rounded-md border px-3 text-sm font-medium transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background disabled:pointer-events-none disabled:opacity-50 {checkoutForm.paymentMethod === option.value
                      ? 'border-primary bg-primary text-primary-foreground'
                      : 'border-input bg-background text-foreground hover:bg-accent hover:text-accent-foreground'}"
                    onclick={() => setPaymentMethod(option.value)}
                  >
                    {option.label}
                  </button>
                {/each}
              </div>
            {:else}
              <Select
                id="checkout-payment-method"
                value={checkoutForm.paymentMethod}
                onValueChange={setPaymentMethod}
                name="payment_method"
                options={paymentMethodOptions}
                placeholder={t('billing.plans.paymentMethodPlaceholder')}
                disabled={checkoutProcessing || paymentMethodOptions.length === 0}
              />
            {/if}
          </div>
        {/if}

        {#if !payerFieldsExpanded && checkoutForm.payer.email.trim() !== ''}
          <div
            class="flex items-center justify-between gap-2 rounded-lg border border-border bg-muted/30 px-3 py-2 text-sm"
          >
            <p class="min-w-0 truncate text-foreground">
              {t('billing.rcd.checkoutPayerSummary', { email: checkoutForm.payer.email })}
            </p>
            <Button
              type="button"
              variant="ghost"
              size="sm"
              class="shrink-0"
              onclick={() => {
                payerFieldsExpanded = true;
              }}
            >
              {t('billing.rcd.checkoutPayerEdit')}
            </Button>
          </div>
        {:else}
          <div class="grid gap-2">
            <Label for="checkout-email">{t('auth.email')}</Label>
            <Input
              id="checkout-email"
              bind:value={checkoutForm.payer.email}
              type="email"
              name="email"
              inputmode="email"
              autocomplete="email"
              autocapitalize="none"
              spellcheck="false"
              required={!isZeroPwywSelected}
              aria-describedby={isZeroPwywSelected ? 'checkout-email-optional-hint' : undefined}
            />
            {#if isZeroPwywSelected}
              <p id="checkout-email-optional-hint" class="text-xs text-muted-foreground">
                {tPwyw('billing.pwyw.emailOptionalHint')}
              </p>
            {/if}
          </div>

          <div class="grid gap-2">
            <Label for="checkout-name">
              {isZeroPwywSelected
                ? tPwyw('billing.pwyw.nameOptional')
                : t('billing.plans.nameOptional')}
            </Label>
            <Input
              id="checkout-name"
              value={checkoutForm.payer.name ?? ''}
              name="name"
              autocomplete="name"
              oninput={(event) => {
                checkoutForm.payer.name = event.currentTarget.value;
              }}
            />
          </div>
        {/if}

        {#if collectsPayerTaxFields && !isZeroPwywSelected}
          <fieldset class="grid gap-4 rounded-lg border border-border p-4">
            <legend class="px-1 text-sm font-medium">
              {t('billing.plans.taxDetailsLegend')}
              {#if requiresPayerTaxFields}
                <span class="text-destructive">*</span>
              {/if}
            </legend>
            <p id="checkout-tax-hint" class="text-sm text-muted-foreground">
              {requiresPayerTaxFields
                ? t('billing.plans.taxDetailsRequiredHint')
                : t('billing.plans.taxDetailsOptionalHint')}
            </p>

            <div class="grid gap-4 sm:grid-cols-2">
              <div class="grid gap-2">
                <Label for={taxIdTypeOptions.length > 5 ? 'checkout-tax-id-type' : undefined}>
                  {t('billing.plans.taxIdTypeLabel')}
                </Label>
                {#if taxIdTypeOptions.length <= 5}
                  <div
                    role="group"
                    aria-label={t('billing.rcd.taxIdTypeGroupAria')}
                    class="flex flex-wrap gap-2"
                  >
                    {#each taxIdTypeOptions as option (option.value)}
                      <button
                        type="button"
                        aria-pressed={(checkoutForm.payer.taxIdType ?? 'cpf') === option.value}
                        disabled={checkoutProcessing}
                        class="inline-flex min-h-10 items-center rounded-md border px-3 text-sm font-medium transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background disabled:pointer-events-none disabled:opacity-50 {(checkoutForm.payer.taxIdType ?? 'cpf') === option.value
                          ? 'border-primary bg-primary text-primary-foreground'
                          : 'border-input bg-background text-foreground hover:bg-accent hover:text-accent-foreground'}"
                        onclick={() => setTaxIdType(option.value)}
                      >
                        {option.label}
                      </button>
                    {/each}
                  </div>
                {:else}
                  <Select
                    id="checkout-tax-id-type"
                    value={checkoutForm.payer.taxIdType ?? 'cpf'}
                    name="tax_id_type"
                    options={taxIdTypeOptions}
                    disabled={checkoutProcessing}
                    aria-describedby="checkout-tax-hint"
                    onValueChange={setTaxIdType}
                  />
                {/if}
              </div>

              <div class="grid gap-2">
                <Label for="checkout-tax-id">{t('billing.plans.taxIdLabel')}</Label>
                <Input
                  id="checkout-tax-id"
                  value={checkoutForm.payer.taxId ?? ''}
                  name="tax_id"
                  inputmode="numeric"
                  autocomplete="off"
                  spellcheck="false"
                  class="font-mono tabular-nums"
                  aria-describedby="checkout-tax-hint"
                  required={requiresPayerTaxFields}
                  oninput={(event) => {
                    checkoutForm.payer.taxId = event.currentTarget.value;
                  }}
                />
              </div>

              <div class="grid gap-2">
                <Label for="checkout-phone">{t('billing.plans.phoneLabel')}</Label>
                <Input
                  id="checkout-phone"
                  value={checkoutForm.payer.phone ?? ''}
                  type="tel"
                  name="phone"
                  inputmode="tel"
                  autocomplete="tel"
                  aria-describedby="checkout-tax-hint"
                  required={requiresPayerTaxFields}
                  oninput={(event) => {
                    checkoutForm.payer.phone = event.currentTarget.value;
                  }}
                />
              </div>

              <div class="grid gap-2">
                <Label for="checkout-country">{t('billing.plans.countryLabel')}</Label>
                <Input
                  id="checkout-country"
                  value={checkoutForm.payer.country ?? ''}
                  name="country"
                  autocomplete="country"
                  autocapitalize="characters"
                  class="uppercase tabular-nums"
                  aria-describedby="checkout-tax-hint"
                  required={requiresPayerTaxFields}
                  oninput={(event) => {
                    checkoutForm.payer.country = event.currentTarget.value;
                  }}
                />
              </div>
            </div>
          </fieldset>
        {/if}

        {#if checkoutError}
          <p class="text-sm font-medium text-destructive" role="alert">
            {checkoutError}
          </p>
        {/if}

        <div class="grid gap-2">
          <div class="flex flex-wrap justify-end gap-2">
            <Button
              variant="outline"
              onclick={() => {
                checkoutOpen = false;
              }}
            >
              {t('common.cancel')}
            </Button>
            <Button type="submit" disabled={!canSubmitCheckout}>
              {submitButtonLabel}
            </Button>
          </div>
          <p class="flex items-center justify-end gap-1.5 text-xs text-muted-foreground">
            <Lock class="size-3.5 shrink-0" aria-hidden="true" />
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
