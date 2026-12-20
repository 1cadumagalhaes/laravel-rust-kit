<script lang="ts">
  import { untrack } from 'svelte';
  import { Link, router } from '@inertiajs/svelte';
  import {
    Building2,
    CalendarClock,
    CheckCircle2,
    CircleAlert,
    CreditCard,
    ExternalLink,
    Gift,
    MinusCircle,
    QrCode,
    RefreshCw,
    Repeat,
    ShieldCheck,
    Undo2,
  } from '@lucide/svelte';
  import type { LucideIcon } from '@lucide/svelte';
  import Alert from '@/components/ui/Alert.svelte';
  import AlertDescription from '@/components/ui/AlertDescription.svelte';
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
  import type { SelectOption } from '@/components/ui';
  import AppLayout from '@/layouts/AppLayout.svelte';
  import { useI18n } from '@/lib/i18n.svelte';
  import { useShell } from '@/lib/shell.svelte';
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

  interface CapabilityFlag {
    flag: keyof Pick<
      ProviderCapabilities,
      | 'recurringCard'
      | 'pixOneTime'
      | 'pixAutomatico'
      | 'pixManualRebilling'
      | 'freeTrials'
      | 'customerPortal'
      | 'partialRefunds'
      | 'cancelAtPeriodEnd'
      | 'isMerchantOfRecord'
    >;
    labelKey: string;
    icon: LucideIcon;
  }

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

  const CAPABILITY_FLAGS: CapabilityFlag[] = [
    { flag: 'recurringCard', labelKey: 'billing.capability.recurringCard', icon: Repeat },
    { flag: 'pixOneTime', labelKey: 'billing.capability.pixOneTime', icon: QrCode },
    { flag: 'pixAutomatico', labelKey: 'billing.capability.pixAutomatico', icon: CreditCard },
    {
      flag: 'pixManualRebilling',
      labelKey: 'billing.capability.pixManualRebilling',
      icon: RefreshCw,
    },
    { flag: 'freeTrials', labelKey: 'billing.capability.freeTrials', icon: Gift },
    { flag: 'customerPortal', labelKey: 'billing.capability.customerPortal', icon: ExternalLink },
    { flag: 'partialRefunds', labelKey: 'billing.capability.partialRefunds', icon: Undo2 },
    {
      flag: 'cancelAtPeriodEnd',
      labelKey: 'billing.capability.cancelAtPeriodEnd',
      icon: CalendarClock,
    },
    {
      flag: 'isMerchantOfRecord',
      labelKey: 'billing.capability.isMerchantOfRecord',
      icon: Building2,
    },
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
    providers,
    merchantCountry,
    defaultEnvironment,
  }: BillingOverviewPageProps = $props();

  const i18n = useI18n();
  const t = i18n.t;
  const formatMoney = i18n.formatMoney;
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

  function taxIdPolicyLabel(policy: TaxIdPolicy): string {
    return t(`billing.taxIdPolicy.${policy}`);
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

  /**
   * Price used for display. Falls back to any active price when no provider is
   * selected, so the plans grid still renders readable pricing on a deployment
   * without billing adapters.
   */
  function priceFor(plan: PlanDto): PlanPriceDto | null {
    const provider = selectedProvider;
    if (!provider) {
      return plan.prices.find((price) => price.active) ?? plan.prices[0] ?? null;
    }
    return (
      plan.prices.find(
        (price) =>
          price.active &&
          price.provider === provider.provider &&
          price.environment === provider.environment,
      ) ?? null
    );
  }

  const activePlans = $derived(
    [...plans].filter((plan) => plan.active).sort((left, right) => left.sortOrder - right.sortOrder),
  );

  const planCards = $derived<PlanCard[]>(
    activePlans.map((plan) => ({ plan, price: priceFor(plan) })),
  );

  function intervalLabel(interval: BillingIntervalDto): string {
    return t(`billing.interval.${interval}`);
  }

  function isCurrentPlan(plan: PlanDto): boolean {
    return currentSubscription !== null && currentSubscription.planKey === plan.planKey;
  }

  /** Pro plan (or the first paid plan) that carries the A/B tested CTA copy. */
  const experimentPlanKey = $derived.by<string | null>(() => {
    const paid = activePlans.filter((plan) => !plan.isFree);
    const pro = paid.find((plan) => plan.planKey.toLowerCase().includes('pro'));
    return (pro ?? paid[0])?.planKey ?? null;
  });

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

  function checkoutButtonLabel(plan: PlanDto): string {
    if (isCurrentPlan(plan)) {
      return t('billing.common.currentPlan');
    }
    if (!checkoutEnabled) {
      return t('billing.plans.checkoutDisabledNoProvider');
    }
    return ctaLabel(plan);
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

  const selectedPrice = $derived<PlanPriceDto | null>(
    selectedPlan ? priceFor(selectedPlan) : null,
  );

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
    if (!provider || !price) {
      return;
    }
    /** Only the experiment plan may be attributed to `pricing_cta_copy`. */
    if (plan.planKey === experimentPlanKey) {
      trackCheckoutStarted();
    }
    const baseUrl = typeof window !== 'undefined' ? window.location.origin : '';
    selectedPlan = plan;
    checkoutError = null;
    checkoutForm.planKey = plan.planKey;
    checkoutForm.provider = provider.provider;
    checkoutForm.environment = provider.environment;
    checkoutForm.providerPriceId = price.providerPriceId;
    checkoutForm.interval = price.interval;
    checkoutForm.amount = {
      minorUnits: price.amount.minorUnits,
      currency: price.amount.currency,
    };
    checkoutForm.paymentMethod = selectedMethods[0] ?? '';
    checkoutForm.successUrl = `${baseUrl}/billing/subscription`;
    checkoutForm.cancelUrl = `${baseUrl}/billing/plans`;
    checkoutForm.payer = {
      email: '',
      name: '',
      taxId: '',
      taxIdType: collectsPayerTaxFields ? 'cpf' : null,
      phone: '',
      zipCode: null,
      country: merchantCountry,
    };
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
    checkoutError = null;
    checkoutProcessing = true;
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
            minorUnits: checkoutForm.amount.minorUnits,
            currency: checkoutForm.amount.currency,
          },
          paymentMethod: checkoutForm.paymentMethod,
          successUrl: checkoutForm.successUrl,
          cancelUrl: checkoutForm.cancelUrl,
          payer: {
            email: checkoutForm.payer.email,
            name: checkoutForm.payer.name,
            taxId: checkoutForm.payer.taxId,
            taxIdType: checkoutForm.payer.taxIdType,
            phone: checkoutForm.payer.phone,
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

<AppLayout>
  <div class="flex flex-col gap-6">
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

    {#if providers.length === 0}
      <div role="status">
        <Alert variant="warning">
          <CircleAlert class="mt-0.5 size-5 shrink-0 text-warning" aria-hidden="true" />
          <AlertDescription class="text-foreground/90">
            {t('billing.plans.noProviderNotice')}
          </AlertDescription>
        </Alert>
      </div>
    {:else}
      <Card>
        <CardHeader>
          <CardTitle as="h2">{t('billing.common.provider')}</CardTitle>
          <CardDescription>
            {t('billing.plans.providerDescription', { country: merchantCountry })}
          </CardDescription>
        </CardHeader>

        <CardContent class="grid gap-6">
          <div class="grid gap-2 sm:max-w-sm">
            <Label for="billing-provider">{t('billing.plans.selectProviderLabel')}</Label>
            <Select
              id="billing-provider"
              bind:value={selectedProviderValue}
              name="provider"
              options={providerOptions}
              placeholder={t('billing.plans.selectProviderPlaceholder')}
            />
          </div>

          {#if selectedProvider && capabilities}
            <div class="grid gap-3">
              <div class="flex flex-wrap items-center gap-2">
                <Badge variant="secondary">
                  <Building2 class="size-3.5 shrink-0" aria-hidden="true" />
                  {selectedProvider.environment}
                </Badge>
                {#if capabilities.isMerchantOfRecord}
                  <Badge variant="info">
                    <Building2 class="size-3.5 shrink-0" aria-hidden="true" />
                    {t('billing.provider.merchantOfRecord')}
                  </Badge>
                {/if}
                <Badge variant="outline">
                  <ShieldCheck class="size-3.5 shrink-0" aria-hidden="true" />
                  {taxIdPolicyLabel(taxIdPolicy)}
                </Badge>
                <Badge variant={selectedMethods.length > 0 ? 'info' : 'destructive'}>
                  <CreditCard class="size-3.5 shrink-0" aria-hidden="true" />
                  {t('billing.plans.paymentMethodsCount', { count: selectedMethods.length })}
                </Badge>
              </div>

              {#if selectedProvider.provider === 'polar' && capabilities.isMerchantOfRecord}
                <div role="note">
                  <Alert variant="info">
                    <Building2 class="mt-0.5 size-4 shrink-0 text-info" aria-hidden="true" />
                    <AlertDescription>
                      {t('billing.provider.polarBrazilNote')}
                    </AlertDescription>
                  </Alert>
                </div>
              {/if}

              <ul class="flex flex-wrap gap-2">
                {#each CAPABILITY_FLAGS as entry (entry.flag)}
                  <li>
                    <Badge variant={capabilities[entry.flag] ? 'success' : 'outline'}>
                      {#if capabilities[entry.flag]}
                        <CheckCircle2 class="size-3.5 shrink-0" aria-hidden="true" />
                      {:else}
                        <MinusCircle class="size-3.5 shrink-0" aria-hidden="true" />
                      {/if}
                      <entry.icon class="size-3.5 shrink-0" aria-hidden="true" />
                      <span>
                        {capabilities[entry.flag]
                          ? ''
                          : `${t('billing.capability.noPrefix')} `}{t(entry.labelKey)}
                      </span>
                    </Badge>
                  </li>
                {/each}
              </ul>
            </div>
          {/if}
        </CardContent>
      </Card>
    {/if}

    <section class="grid gap-4" aria-labelledby="billing-plans-heading">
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

      {#if activePlans.length === 0}
        <p class="text-sm text-muted-foreground">
          {t('common.empty')}
        </p>
      {:else}
        <div class="grid gap-4 md:grid-cols-2 xl:grid-cols-3">
          {#each planCards as card (card.plan.id)}
            <Card>
              <CardHeader>
                <div class="flex flex-wrap items-center gap-2">
                  <CardTitle as="h3">{card.plan.name}</CardTitle>
                  {#if isCurrentPlan(card.plan)}
                    <Badge variant="success">
                      <CheckCircle2 class="size-3.5 shrink-0" aria-hidden="true" />
                      {t('billing.common.currentPlan')}
                    </Badge>
                  {/if}
                </div>
                <CardDescription>{card.plan.description ?? ''}</CardDescription>
              </CardHeader>

              <CardContent class="grid gap-4">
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
                    {#each card.plan.features as feature (feature)}
                      <li class="flex items-start gap-2 text-sm">
                        <CheckCircle2
                          class="mt-0.5 size-4 shrink-0 text-success"
                          aria-hidden="true"
                        />
                        <span>{feature}</span>
                      </li>
                    {/each}
                  </ul>
                {/if}
              </CardContent>

              <CardFooter class="flex-col items-stretch gap-2">
                {#if card.price && !card.plan.isFree}
                  <Button
                    disabled={!canCheckout || isCurrentPlan(card.plan)}
                    onclick={() => openCheckout(card.plan)}
                  >
                    {checkoutButtonLabel(card.plan)}
                    <span class="sr-only">{card.plan.name}</span>
                  </Button>
                {:else if card.plan.isFree}
                  <Button variant="outline" disabled>{t('billing.common.included')}</Button>
                {:else}
                  <Button variant="outline" disabled>{t('billing.common.unavailable')}</Button>
                {/if}
                {#if !card.plan.isFree && !canCheckout}
                  <p class="text-xs text-muted-foreground">
                    {t('billing.plans.noProviderCheckoutHint')}
                  </p>
                {/if}
              </CardFooter>
            </Card>
          {/each}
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
              {/if}
              {#if selectedPrice}
                <span class="ms-2 tabular-nums">
                  {formatMoney(selectedPrice.amount)} · {intervalLabel(selectedPrice.interval)}
                </span>
              {/if}
            </p>
          </div>
        {/if}

        <div class="grid gap-2">
          <Label for="checkout-payment-method">{t('billing.plans.paymentMethodLabel')}</Label>
          <Select
            id="checkout-payment-method"
            value={checkoutForm.paymentMethod}
            onValueChange={setPaymentMethod}
            name="payment_method"
            options={paymentMethodOptions}
            placeholder={t('billing.plans.paymentMethodPlaceholder')}
            disabled={checkoutProcessing || paymentMethodOptions.length === 0}
          />
        </div>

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
            required
          />
        </div>

        <div class="grid gap-2">
          <Label for="checkout-name">{t('billing.plans.nameOptional')}</Label>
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

        {#if collectsPayerTaxFields}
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
                <Label for="checkout-tax-id-type">{t('billing.plans.taxIdTypeLabel')}</Label>
                <Select
                  id="checkout-tax-id-type"
                  value={checkoutForm.payer.taxIdType ?? 'cpf'}
                  name="tax_id_type"
                  options={taxIdTypeOptions}
                  disabled={checkoutProcessing}
                  aria-describedby="checkout-tax-hint"
                  onValueChange={setTaxIdType}
                />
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

        <div class="flex flex-wrap justify-end gap-2">
          <Button
            variant="outline"
            onclick={() => {
              checkoutOpen = false;
            }}
          >
            {t('common.cancel')}
          </Button>
          <Button
            type="submit"
            disabled={checkoutProcessing || !canCheckout || checkoutForm.paymentMethod === ''}
          >
            {t('billing.plans.continueToPayment')}
          </Button>
        </div>
      </form>
    </Dialog>
  </div>
</AppLayout>
