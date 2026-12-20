<script setup lang="ts">
import { computed, reactive, ref, type Component } from 'vue';
import { Head, Link, router } from '@inertiajs/vue3';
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
} from 'lucide-vue-next';
import Alert from '@/components/ui/Alert.vue';
import AlertDescription from '@/components/ui/AlertDescription.vue';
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
import AppLayout from '@/layouts/AppLayout.vue';
import { useI18n } from '@/composables/useI18n';
import { useShell } from '@/composables/useShell';
import { csrfHeaders, extractErrorMessage } from '@/lib/webauthn';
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
  icon: Component;
}

interface PlanCard {
  plan: PlanDto;
  price: PlanPriceDto | null;
}

const CAPABILITY_FLAGS: CapabilityFlag[] = [
  { flag: 'recurringCard', labelKey: 'billing.capability.recurringCard', icon: Repeat },
  { flag: 'pixOneTime', labelKey: 'billing.capability.pixOneTime', icon: QrCode },
  { flag: 'pixAutomatico', labelKey: 'billing.capability.pixAutomatico', icon: CreditCard },
  { flag: 'pixManualRebilling', labelKey: 'billing.capability.pixManualRebilling', icon: RefreshCw },
  { flag: 'freeTrials', labelKey: 'billing.capability.freeTrials', icon: Gift },
  { flag: 'customerPortal', labelKey: 'billing.capability.customerPortal', icon: ExternalLink },
  { flag: 'partialRefunds', labelKey: 'billing.capability.partialRefunds', icon: Undo2 },
  { flag: 'cancelAtPeriodEnd', labelKey: 'billing.capability.cancelAtPeriodEnd', icon: CalendarClock },
  { flag: 'isMerchantOfRecord', labelKey: 'billing.capability.isMerchantOfRecord', icon: Building2 },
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
const { t, formatMoney } = useI18n();
const { activeFlags, activeExperiments } = useShell();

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

/**
 * Price used for display. Falls back to any active price when no provider is
 * selected, so the plans grid still renders readable pricing on a deployment
 * without billing adapters.
 */
function priceFor(plan: PlanDto): PlanPriceDto | null {
  const provider = selectedProvider.value;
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

const activePlans = computed(() =>
  [...props.plans]
    .filter((plan) => plan.active)
    .sort((left, right) => left.sortOrder - right.sortOrder),
);

const planCards = computed<PlanCard[]>(() =>
  activePlans.value.map((plan) => ({ plan, price: priceFor(plan) })),
);

function intervalLabel(interval: BillingIntervalDto): string {
  return t(`billing.interval.${interval}`);
}

function isCurrentPlan(plan: PlanDto): boolean {
  return currentSubscription.value !== null && currentSubscription.value.planKey === plan.planKey;
}

/** Pro plan (or the first paid plan) that carries the A/B tested CTA copy. */
const experimentPlanKey = computed<string | null>(() => {
  const paid = activePlans.value.filter((plan) => !plan.isFree);
  const pro = paid.find((plan) => plan.planKey.toLowerCase().includes('pro'));
  return (pro ?? paid[0])?.planKey ?? null;
});

const checkoutEnabled = computed(() => props.providers.length > 0);

function checkoutButtonLabel(plan: PlanDto): string {
  if (isCurrentPlan(plan)) {
    return t('billing.common.currentPlan');
  }
  if (!checkoutEnabled.value) {
    return t('billing.plans.checkoutDisabledNoProvider');
  }
  return ctaLabel(plan);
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

const selectedPrice = computed<PlanPriceDto | null>(() =>
  selectedPlan.value ? priceFor(selectedPlan.value) : null,
);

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
  if (!provider || !price) {
    return;
  }
  /** Only the experiment plan may be attributed to `pricing_cta_copy`. */
  if (plan.planKey === experimentPlanKey.value) {
    trackCheckoutStarted();
  }
  const baseUrl =
    typeof window !== 'undefined' ? window.location.origin : '';
  selectedPlan.value = plan;
  checkoutError.value = null;
  checkoutForm.planKey = plan.planKey;
  checkoutForm.provider = provider.provider;
  checkoutForm.environment = provider.environment;
  checkoutForm.providerPriceId = price.providerPriceId;
  checkoutForm.interval = price.interval;
  checkoutForm.amount = {
    minorUnits: price.amount.minorUnits,
    currency: price.amount.currency,
  };
  checkoutForm.paymentMethod = selectedMethods.value[0] ?? '';
  checkoutForm.successUrl = `${baseUrl}/billing/subscription`;
  checkoutForm.cancelUrl = `${baseUrl}/billing/plans`;
  checkoutForm.payer = {
    email: '',
    name: '',
    taxId: '',
    taxIdType: collectsPayerTaxFields.value ? 'cpf' : null,
    phone: '',
    zipCode: null,
    country: props.merchantCountry,
  };
  checkoutOpen.value = true;
}

async function submitCheckout(): Promise<void> {
  if (checkoutProcessing.value) {
    return;
  }
  checkoutError.value = null;
  checkoutProcessing.value = true;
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
      checkoutError.value = extractErrorMessage(payload, t('billing.plans.checkoutError'));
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
  <AppLayout>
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

      <Alert v-if="props.providers.length === 0" variant="warning" role="status">
        <CircleAlert class="mt-0.5 size-5 shrink-0 text-warning" aria-hidden="true" />
        <AlertDescription class="text-foreground/90">
          {{ t('billing.plans.noProviderNotice') }}
        </AlertDescription>
      </Alert>

      <Card v-if="props.providers.length > 0">
        <CardHeader>
          <CardTitle as="h2">{{ t('billing.common.provider') }}</CardTitle>
          <CardDescription>
            {{ t('billing.plans.providerDescription', { country: props.merchantCountry }) }}
          </CardDescription>
        </CardHeader>

        <CardContent class="grid gap-6">
          <div class="grid gap-2 sm:max-w-sm">
            <Label for="billing-provider">{{ t('billing.plans.selectProviderLabel') }}</Label>
            <Select
              id="billing-provider"
              v-model="selectedProviderValue"
              name="provider"
              :options="providerOptions"
              :placeholder="t('billing.plans.selectProviderPlaceholder')"
            />
          </div>

          <div v-if="selectedProvider && capabilities" class="grid gap-3">
            <div class="flex flex-wrap items-center gap-2">
              <Badge variant="secondary">
                <Building2 class="size-3.5 shrink-0" aria-hidden="true" />
                {{ selectedProvider.environment }}
              </Badge>
              <Badge v-if="capabilities.isMerchantOfRecord" variant="info">
                <Building2 class="size-3.5 shrink-0" aria-hidden="true" />
                {{ t('billing.provider.merchantOfRecord') }}
              </Badge>
              <Badge variant="outline">
                <ShieldCheck class="size-3.5 shrink-0" aria-hidden="true" />
                {{ taxIdPolicyLabel(taxIdPolicy) }}
              </Badge>
              <Badge :variant="selectedMethods.length > 0 ? 'info' : 'destructive'">
                <CreditCard class="size-3.5 shrink-0" aria-hidden="true" />
                {{ t('billing.plans.paymentMethodsCount', { count: selectedMethods.length }) }}
              </Badge>
            </div>

            <Alert
              v-if="selectedProvider.provider === 'polar' && capabilities.isMerchantOfRecord"
              variant="info"
              role="note"
            >
              <Building2 class="mt-0.5 size-4 shrink-0 text-info" aria-hidden="true" />
              <AlertDescription>
                {{ t('billing.provider.polarBrazilNote') }}
              </AlertDescription>
            </Alert>

            <ul class="flex flex-wrap gap-2">
              <li v-for="entry in CAPABILITY_FLAGS" :key="entry.flag">
                <Badge :variant="capabilities[entry.flag] ? 'success' : 'outline'">
                  <component
                    :is="capabilities[entry.flag] ? CheckCircle2 : MinusCircle"
                    class="size-3.5 shrink-0"
                    aria-hidden="true"
                  />
                  <component :is="entry.icon" class="size-3.5 shrink-0" aria-hidden="true" />
                  <span>
                    {{ capabilities[entry.flag] ? '' : `${t('billing.capability.noPrefix')} ` }}{{ t(entry.labelKey) }}
                  </span>
                </Badge>
              </li>
            </ul>
          </div>
        </CardContent>
      </Card>

      <section class="grid gap-4" aria-labelledby="billing-plans-heading">
        <div class="flex flex-wrap items-center gap-2">
          <h2 id="billing-plans-heading" class="text-lg font-semibold tracking-tight">
            {{ t('nav.plans') }}
          </h2>
          <Badge v-if="pixAutoEnabled" variant="info">{{ t('billing.plans.pixAutoBadge') }}</Badge>
          <Badge v-if="pricingVariant" variant="secondary">
            {{ t('billing.plans.experimentBadge', { variant: pricingVariant }) }}
          </Badge>
        </div>

        <p v-if="activePlans.length === 0" class="text-sm text-muted-foreground">
          {{ t('common.empty') }}
        </p>

        <div v-else class="grid gap-4 md:grid-cols-2 xl:grid-cols-3">
          <Card v-for="card in planCards" :key="card.plan.id">
            <CardHeader>
              <div class="flex flex-wrap items-center gap-2">
                <CardTitle as="h3">{{ card.plan.name }}</CardTitle>
                <Badge v-if="isCurrentPlan(card.plan)" variant="success">
                  <CheckCircle2 class="size-3.5 shrink-0" aria-hidden="true" />
                  {{ t('billing.common.currentPlan') }}
                </Badge>
              </div>
              <CardDescription>{{ card.plan.description ?? '' }}</CardDescription>
            </CardHeader>

            <CardContent class="grid gap-4">
              <div class="grid gap-1">
                <p v-if="card.price" class="flex flex-wrap items-baseline gap-2">
                  <span class="text-2xl font-semibold tabular-nums">
                    {{ formatMoney(card.price.amount) }}
                  </span>
                  <span class="text-sm text-muted-foreground">
                    {{ intervalLabel(card.price.interval) }}
                  </span>
                </p>
                <p v-else-if="card.plan.isFree" class="text-2xl font-semibold tabular-nums">
                  {{ t('billing.common.free') }}
                </p>
                <p v-else class="text-sm text-muted-foreground">
                  {{ t('billing.plans.notAvailableFromProvider') }}
                </p>
              </div>

              <ul v-if="card.plan.features.length > 0" class="grid gap-2">
                <li
                  v-for="feature in card.plan.features"
                  :key="feature"
                  class="flex items-start gap-2 text-sm"
                >
                  <CheckCircle2 class="mt-0.5 size-4 shrink-0 text-success" aria-hidden="true" />
                  <span>{{ feature }}</span>
                </li>
              </ul>
            </CardContent>

            <CardFooter class="flex-col items-stretch gap-2">
              <Button
                v-if="card.price && !card.plan.isFree"
                :disabled="!canCheckout || isCurrentPlan(card.plan)"
                @click="openCheckout(card.plan)"
              >
                {{ checkoutButtonLabel(card.plan) }}
                <span class="sr-only">{{ card.plan.name }}</span>
              </Button>
              <Button v-else-if="card.plan.isFree" variant="outline" disabled>
                {{ t('billing.common.included') }}
              </Button>
              <Button v-else variant="outline" disabled>
                {{ t('billing.common.unavailable') }}
              </Button>
              <p
                v-if="!card.plan.isFree && !canCheckout"
                class="text-xs text-muted-foreground"
              >
                {{ t('billing.plans.noProviderCheckoutHint') }}
              </p>
            </CardFooter>
          </Card>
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
              <span v-if="selectedPrice" class="ms-2 tabular-nums">
                {{ formatMoney(selectedPrice.amount) }} · {{ intervalLabel(selectedPrice.interval) }}
              </span>
            </p>
          </div>

          <div class="grid gap-2">
            <Label for="checkout-payment-method">{{ t('billing.plans.paymentMethodLabel') }}</Label>
            <Select
              id="checkout-payment-method"
              v-model="checkoutForm.paymentMethod"
              name="payment_method"
              :options="paymentMethodOptions"
              :placeholder="t('billing.plans.paymentMethodPlaceholder')"
              :disabled="checkoutProcessing || paymentMethodOptions.length === 0"
            />
          </div>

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
              required
            />
          </div>

          <div class="grid gap-2">
            <Label for="checkout-name">{{ t('billing.plans.nameOptional') }}</Label>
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

          <fieldset v-if="collectsPayerTaxFields" class="grid gap-4 rounded-lg border border-border p-4">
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
                <Label for="checkout-tax-id-type">{{ t('billing.plans.taxIdTypeLabel') }}</Label>
                <Select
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

          <div class="flex flex-wrap justify-end gap-2">
            <Button variant="outline" @click="checkoutOpen = false">{{ t('common.cancel') }}</Button>
            <Button
              type="submit"
              :disabled="checkoutProcessing || !canCheckout || checkoutForm.paymentMethod === ''"
            >
              {{ t('billing.plans.continueToPayment') }}
            </Button>
          </div>
        </form>
      </Dialog>
    </div>
  </AppLayout>
</template>
