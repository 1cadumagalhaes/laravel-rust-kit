import { useState } from 'react';
import { Head, Link, router } from '@inertiajs/react';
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
} from 'lucide-react';
import type { LucideIcon } from 'lucide-react';
import {
  Alert,
  AlertDescription,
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
} from '@/components/ui';
import type { SelectOption } from '@/components/ui';
import AppLayout from '@/layouts/AppLayout';
import { useI18n } from '@/hooks/useI18n';
import { useShell } from '@/hooks/useShell';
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

const CAPABILITY_FLAGS: CapabilityFlag[] = [
  { flag: 'recurringCard', labelKey: 'billing.capability.recurringCard', icon: Repeat },
  { flag: 'pixOneTime', labelKey: 'billing.capability.pixOneTime', icon: QrCode },
  { flag: 'pixAutomatico', labelKey: 'billing.capability.pixAutomatico', icon: CreditCard },
  { flag: 'pixManualRebilling', labelKey: 'billing.capability.pixManualRebilling', icon: RefreshCw },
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
  const { t, formatMoney } = useI18n();
  const { activeFlags, activeExperiments } = useShell();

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

  const [checkoutOpen, setCheckoutOpen] = useState(false);
  const [checkoutProcessing, setCheckoutProcessing] = useState(false);
  const [checkoutError, setCheckoutError] = useState<string | null>(null);
  const [selectedPlan, setSelectedPlan] = useState<PlanDto | null>(null);
  const [checkoutForm, setCheckoutForm] = useState<CheckoutFormState>(EMPTY_CHECKOUT_FORM);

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

  const activePlans: PlanDto[] = [...props.plans]
    .filter((plan) => plan.active)
    .sort((left, right) => left.sortOrder - right.sortOrder);

  const planCards: PlanCard[] = activePlans.map((plan) => ({ plan, price: priceFor(plan) }));

  const selectedPrice: PlanPriceDto | null = selectedPlan ? priceFor(selectedPlan) : null;

  function intervalLabel(interval: BillingIntervalDto): string {
    return t(`billing.interval.${interval}`);
  }

  function isCurrentPlan(plan: PlanDto): boolean {
    return currentSubscription !== null && currentSubscription.planKey === plan.planKey;
  }

  /** Pro plan (or the first paid plan) that carries the A/B tested CTA copy. */
  const experimentPlanKey: string | null = (() => {
    const paid = activePlans.filter((plan) => !plan.isFree);
    const pro = paid.find((plan) => plan.planKey.toLowerCase().includes('pro'));
    return (pro ?? paid[0])?.planKey ?? null;
  })();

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
    setSelectedPlan(plan);
    setCheckoutError(null);
    setCheckoutForm({
      planKey: plan.planKey,
      provider: provider.provider,
      environment: provider.environment,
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
        email: '',
        name: '',
        taxId: '',
        taxIdType: collectsPayerTaxFields ? 'cpf' : null,
        phone: '',
        zipCode: null,
        country: props.merchantCountry,
      },
    });
    setCheckoutOpen(true);
  }

  async function submitCheckout(): Promise<void> {
    if (checkoutProcessing) {
      return;
    }
    setCheckoutError(null);
    setCheckoutProcessing(true);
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
        setCheckoutError(extractErrorMessage(payload, t('billing.plans.checkoutError')));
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
    <AppLayout>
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

        {props.providers.length === 0 ? (
          <Alert variant="warning" role="status">
            <CircleAlert className="mt-0.5 size-5 shrink-0 text-warning" aria-hidden="true" />
            <AlertDescription className="text-foreground/90">
              {t('billing.plans.noProviderNotice')}
            </AlertDescription>
          </Alert>
        ) : null}

        {props.providers.length > 0 ? (
          <Card>
            <CardHeader>
              <CardTitle as="h2">{t('billing.common.provider')}</CardTitle>
              <CardDescription>
                {t('billing.plans.providerDescription', { country: props.merchantCountry })}
              </CardDescription>
            </CardHeader>

            <CardContent className="grid gap-6">
              <div className="grid gap-2 sm:max-w-sm">
                <Label htmlFor="billing-provider">{t('billing.plans.selectProviderLabel')}</Label>
                <Select
                  id="billing-provider"
                  value={selectedProviderValue}
                  onValueChange={setSelectedProviderValue}
                  name="provider"
                  options={providerOptions}
                  placeholder={t('billing.plans.selectProviderPlaceholder')}
                />
              </div>

              {selectedProvider && capabilities ? (
                <div className="grid gap-3">
                  <div className="flex flex-wrap items-center gap-2">
                    <Badge variant="secondary">
                      <Building2 className="size-3.5 shrink-0" aria-hidden="true" />
                      {selectedProvider.environment}
                    </Badge>
                    {capabilities.isMerchantOfRecord ? (
                      <Badge variant="info">
                        <Building2 className="size-3.5 shrink-0" aria-hidden="true" />
                        {t('billing.provider.merchantOfRecord')}
                      </Badge>
                    ) : null}
                    <Badge variant="outline">
                      <ShieldCheck className="size-3.5 shrink-0" aria-hidden="true" />
                      {taxIdPolicyLabel(taxIdPolicy)}
                    </Badge>
                    <Badge variant={selectedMethods.length > 0 ? 'info' : 'destructive'}>
                      <CreditCard className="size-3.5 shrink-0" aria-hidden="true" />
                      {t('billing.plans.paymentMethodsCount', {
                        count: selectedMethods.length,
                      })}
                    </Badge>
                  </div>

                  {selectedProvider.provider === 'polar' && capabilities.isMerchantOfRecord ? (
                    <Alert variant="info" role="note">
                      <Building2 className="mt-0.5 size-4 shrink-0 text-info" aria-hidden="true" />
                      <AlertDescription>
                        {t('billing.provider.polarBrazilNote')}
                      </AlertDescription>
                    </Alert>
                  ) : null}

                  <ul className="flex flex-wrap gap-2">
                    {CAPABILITY_FLAGS.map((entry) => {
                      const supported = capabilities[entry.flag];
                      const FlagIcon = entry.icon;
                      return (
                        <li key={entry.flag}>
                          <Badge variant={supported ? 'success' : 'outline'}>
                            {supported ? (
                              <CheckCircle2 className="size-3.5 shrink-0" aria-hidden="true" />
                            ) : (
                              <MinusCircle className="size-3.5 shrink-0" aria-hidden="true" />
                            )}
                            <FlagIcon className="size-3.5 shrink-0" aria-hidden="true" />
                            <span>
                              {supported ? '' : `${t('billing.capability.noPrefix')} `}
                              {t(entry.labelKey)}
                            </span>
                          </Badge>
                        </li>
                      );
                    })}
                  </ul>
                </div>
              ) : null}
            </CardContent>
          </Card>
        ) : null}

        <section className="grid gap-4" aria-labelledby="billing-plans-heading">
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

          {activePlans.length === 0 ? (
            <p className="text-sm text-muted-foreground">{t('common.empty')}</p>
          ) : (
            <div className="grid gap-4 md:grid-cols-2 xl:grid-cols-3">
              {planCards.map((card) => (
                <Card key={card.plan.id}>
                  <CardHeader>
                    <div className="flex flex-wrap items-center gap-2">
                      <CardTitle as="h3">{card.plan.name}</CardTitle>
                      {isCurrentPlan(card.plan) ? (
                        <Badge variant="success">
                          <CheckCircle2 className="size-3.5 shrink-0" aria-hidden="true" />
                          {t('billing.common.currentPlan')}
                        </Badge>
                      ) : null}
                    </div>
                    <CardDescription>{card.plan.description ?? ''}</CardDescription>
                  </CardHeader>

                  <CardContent className="grid gap-4">
                    <div className="grid gap-1">
                      {card.price ? (
                        <p className="flex flex-wrap items-baseline gap-2">
                          <span className="text-2xl font-semibold tabular-nums">
                            {formatMoney(card.price.amount)}
                          </span>
                          <span className="text-sm text-muted-foreground">
                            {intervalLabel(card.price.interval)}
                          </span>
                        </p>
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
                        {card.plan.features.map((feature) => (
                          <li key={feature} className="flex items-start gap-2 text-sm">
                            <CheckCircle2
                              className="mt-0.5 size-4 shrink-0 text-success"
                              aria-hidden="true"
                            />
                            <span>{feature}</span>
                          </li>
                        ))}
                      </ul>
                    ) : null}
                  </CardContent>

                  <CardFooter className="flex-col items-stretch gap-2">
                    {card.price && !card.plan.isFree ? (
                      <Button
                        disabled={!canCheckout || isCurrentPlan(card.plan)}
                        onClick={() => openCheckout(card.plan)}
                      >
                        {checkoutButtonLabel(card.plan)}
                        <span className="sr-only">{card.plan.name}</span>
                      </Button>
                    ) : card.plan.isFree ? (
                      <Button variant="outline" disabled>
                        {t('billing.common.included')}
                      </Button>
                    ) : (
                      <Button variant="outline" disabled>
                        {t('billing.common.unavailable')}
                      </Button>
                    )}
                    {!card.plan.isFree && !canCheckout ? (
                      <p className="text-xs text-muted-foreground">
                        {t('billing.plans.noProviderCheckoutHint')}
                      </p>
                    ) : null}
                  </CardFooter>
                </Card>
              ))}
            </div>
          )}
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
                  ) : null}
                  {selectedPrice ? (
                    <span className="ms-2 tabular-nums">
                      {formatMoney(selectedPrice.amount)} ·{' '}
                      {intervalLabel(selectedPrice.interval)}
                    </span>
                  ) : null}
                </p>
              </div>
            ) : null}

            <div className="grid gap-2">
              <Label htmlFor="checkout-payment-method">
                {t('billing.plans.paymentMethodLabel')}
              </Label>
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
            </div>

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
                required
              />
            </div>

            <div className="grid gap-2">
              <Label htmlFor="checkout-name">{t('billing.plans.nameOptional')}</Label>
              <Input
                id="checkout-name"
                value={checkoutForm.payer.name ?? ''}
                onChange={(event) => updatePayer({ name: event.target.value })}
                name="name"
                autoComplete="name"
              />
            </div>

            {collectsPayerTaxFields ? (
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
                    <Label htmlFor="checkout-tax-id-type">{t('billing.plans.taxIdTypeLabel')}</Label>
                    <Select
                      id="checkout-tax-id-type"
                      value={checkoutForm.payer.taxIdType ?? 'cpf'}
                      onValueChange={setTaxIdType}
                      name="tax_id_type"
                      options={taxIdTypeOptions}
                      disabled={checkoutProcessing}
                    />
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

            <div className="flex flex-wrap justify-end gap-2">
              <Button variant="outline" onClick={() => setCheckoutOpen(false)}>
                {t('common.cancel')}
              </Button>
              <Button
                type="submit"
                disabled={
                  checkoutProcessing || !canCheckout || checkoutForm.paymentMethod === ''
                }
              >
                {t('billing.plans.continueToPayment')}
              </Button>
            </div>
          </form>
        </Dialog>
      </div>
    </AppLayout>
  );
}

export default BillingPlans;
