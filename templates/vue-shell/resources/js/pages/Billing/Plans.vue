<script setup lang="ts">
import { computed, ref, type Component } from 'vue';
import { Head, Link, useForm } from '@inertiajs/vue3';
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
  Repeat,
  ShieldCheck,
  Sparkles,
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
import type { SelectOption } from '@/components/ui';
import type {
  BillingInterval,
  BillingPlanDto,
  BillingPlanPriceDto,
  BillingPlansPageProps,
  BillingProviderSummaryDto,
  PaymentMethodKind,
} from '@/types/pages';
import type { ProviderCapabilities, TaxIdPolicy } from '@/types/generated';

/** Brazilian tax identifier kinds collected for payers that require them. */
type TaxIdType = 'cpf' | 'cnpj';

interface CapabilityFlag {
  flag: keyof Pick<
    ProviderCapabilities,
    | 'recurringCard'
    | 'pixOneTime'
    | 'pixAutomatico'
    | 'freeTrials'
    | 'customerPortal'
    | 'cancelAtPeriodEnd'
    | 'isMerchantOfRecord'
  >;
  label: string;
  icon: Component;
}

interface PlanCard {
  plan: BillingPlanDto;
  price: BillingPlanPriceDto | null;
}

const CAPABILITY_FLAGS: CapabilityFlag[] = [
  { flag: 'recurringCard', label: 'Recurring card', icon: Repeat },
  { flag: 'pixOneTime', label: 'One-time Pix', icon: QrCode },
  { flag: 'pixAutomatico', label: 'Pix Automático', icon: CreditCard },
  { flag: 'freeTrials', label: 'Free trials', icon: Gift },
  { flag: 'customerPortal', label: 'Customer portal', icon: ExternalLink },
  { flag: 'cancelAtPeriodEnd', label: 'Cancel at period end', icon: CalendarClock },
  { flag: 'isMerchantOfRecord', label: 'Merchant of record', icon: Building2 },
];

const PAYMENT_METHOD_LABELS: Record<PaymentMethodKind, string> = {
  card: 'Card',
  pix_automatico: 'Pix Automático',
  pix_manual: 'Pix',
  boleto: 'Boleto',
  other: 'Other',
};

const TAX_ID_POLICY_LABELS: Record<TaxIdPolicy, string> = {
  required: 'Tax ID required',
  optional: 'Tax ID optional',
  prohibited: 'Tax ID not accepted',
};

const TAX_ID_TYPE_OPTIONS: SelectOption[] = [
  { value: 'cpf', label: 'CPF (individual)' },
  { value: 'cnpj', label: 'CNPJ (company)' },
];

const props = defineProps<BillingPlansPageProps>();
const { t, formatMoney } = useI18n();

/* Provider options are keyed by provider and environment so two environments
 * of the same adapter never collapse into one entry. */
function providerValue(provider: BillingProviderSummaryDto): string {
  return `${provider.id}:${provider.environment}`;
}

const initialProviderValue = (() => {
  const current = props.subscription;
  if (current) {
    const match = props.providers.find(
      (provider) => provider.id === current.provider && provider.environment === current.environment,
    );
    if (match) {
      return providerValue(match);
    }
  }
  const first = props.providers[0];
  return first ? providerValue(first) : '';
})();

const selectedProviderValue = ref(initialProviderValue);

const providerOptions = computed<SelectOption[]>(() =>
  props.providers.map((provider) => ({
    value: providerValue(provider),
    label: `${provider.displayName} · ${provider.environment}`,
  })),
);

const selectedProvider = computed<BillingProviderSummaryDto | null>(
  () => props.providers.find((provider) => providerValue(provider) === selectedProviderValue.value) ?? null,
);

const capabilities = computed<ProviderCapabilities | null>(
  () => selectedProvider.value?.capabilities ?? null,
);

const taxIdPolicy = computed<TaxIdPolicy>(
  () => selectedProvider.value?.taxIdPolicy ?? 'prohibited',
);

const collectsPayerTaxFields = computed(() => taxIdPolicy.value !== 'prohibited');
const requiresPayerTaxFields = computed(() => taxIdPolicy.value === 'required');

const paymentMethodOptions = computed<SelectOption[]>(() =>
  (selectedProvider.value?.supportedMethods ?? []).map((method) => ({
    value: method,
    label: PAYMENT_METHOD_LABELS[method],
  })),
);

const canCheckout = computed(
  () => selectedProvider.value !== null && paymentMethodOptions.value.length > 0,
);

function priceFor(plan: BillingPlanDto): BillingPlanPriceDto | null {
  const provider = selectedProvider.value;
  if (!provider) {
    return null;
  }
  return (
    plan.prices.find(
      (price) => price.provider === provider.id && price.environment === provider.environment,
    ) ?? null
  );
}

const planCards = computed<PlanCard[]>(() =>
  props.plans.map((plan) => ({ plan, price: priceFor(plan) })),
);

function intervalLabel(interval: BillingInterval): string {
  return t(`billing.interval.${interval}`);
}

function isCurrentPlan(plan: BillingPlanDto): boolean {
  return props.subscription !== null && props.subscription !== undefined && props.subscription.planKey === plan.key;
}

const checkoutOpen = ref(false);
const selectedPlan = ref<BillingPlanDto | null>(null);

const selectedPrice = computed<BillingPlanPriceDto | null>(() =>
  selectedPlan.value ? priceFor(selectedPlan.value) : null,
);

const checkoutForm = useForm({
  plan: '',
  provider: '',
  environment: '',
  paymentMethod: '',
  email: '',
  name: '',
  taxId: '',
  taxIdType: 'cpf' as TaxIdType,
  phone: '',
  country: '',
});

function setTaxIdType(value: string | undefined): void {
  if (value === 'cpf' || value === 'cnpj') {
    checkoutForm.taxIdType = value;
  }
}

function openCheckout(plan: BillingPlanDto): void {
  const provider = selectedProvider.value;
  if (!provider) {
    return;
  }
  selectedPlan.value = plan;
  checkoutForm.clearErrors();
  checkoutForm.plan = plan.key;
  checkoutForm.provider = provider.id;
  checkoutForm.environment = provider.environment;
  checkoutForm.paymentMethod = provider.supportedMethods[0] ?? '';
  checkoutForm.email = '';
  checkoutForm.name = '';
  checkoutForm.taxId = '';
  checkoutForm.taxIdType = 'cpf';
  checkoutForm.phone = '';
  checkoutForm.country = '';
  checkoutOpen.value = true;
}

function submitCheckout(): void {
  checkoutForm.post('/billing/checkout', {
    preserveScroll: true,
    onSuccess: () => {
      checkoutOpen.value = false;
    },
  });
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
          v-if="props.subscription"
          href="/billing/subscription"
          class="inline-flex min-h-10 items-center justify-center gap-2 rounded-md border border-input bg-background px-4 text-sm font-medium text-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
        >
          <CalendarClock class="size-4" aria-hidden="true" />
          {{ t('nav.subscription') }}
        </Link>
      </header>

      <Alert v-if="props.status" variant="info" role="status">
        <CircleAlert class="mt-0.5 size-5 shrink-0 text-info" aria-hidden="true" />
        <AlertDescription class="text-foreground/90">{{ props.status }}</AlertDescription>
      </Alert>

      <Alert v-if="props.providers.length === 0" variant="warning" role="status">
        <CircleAlert class="mt-0.5 size-5 shrink-0 text-warning" aria-hidden="true" />
        <AlertDescription class="text-foreground/90">
          No billing provider is configured for this application.
        </AlertDescription>
      </Alert>

      <template v-else>
        <Card>
          <CardHeader>
            <CardTitle as="h2">Provider</CardTitle>
            <CardDescription>
              Prices, payment methods and payer fields below follow the selected provider's declared
              capabilities.
            </CardDescription>
          </CardHeader>

          <CardContent class="grid gap-6">
            <div class="grid gap-2 sm:max-w-sm">
              <Label for="billing-provider">Billing provider</Label>
              <Select
                id="billing-provider"
                v-model="selectedProviderValue"
                name="provider"
                :options="providerOptions"
                placeholder="Select a provider"
              />
            </div>

            <div v-if="selectedProvider && capabilities" class="grid gap-3">
              <div class="flex flex-wrap items-center gap-2">
                <Badge variant="secondary">
                  <Building2 class="size-3.5 shrink-0" aria-hidden="true" />
                  {{ selectedProvider.environment }}
                </Badge>
                <Badge variant="outline">
                  <ShieldCheck class="size-3.5 shrink-0" aria-hidden="true" />
                  {{ TAX_ID_POLICY_LABELS[taxIdPolicy] }}
                </Badge>
                <Badge :variant="selectedProvider.supportedMethods.length > 0 ? 'info' : 'destructive'">
                  <CreditCard class="size-3.5 shrink-0" aria-hidden="true" />
                  <span class="tabular-nums">{{ selectedProvider.supportedMethods.length }}</span>
                  payment methods
                </Badge>
              </div>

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
                      {{ capabilities[entry.flag] ? '' : 'No ' }}{{ entry.label }}
                    </span>
                  </Badge>
                </li>
              </ul>
            </div>
          </CardContent>
        </Card>

        <section class="grid gap-4" aria-labelledby="billing-plans-heading">
          <h2 id="billing-plans-heading" class="text-lg font-semibold tracking-tight">
            {{ t('nav.plans') }}
          </h2>

          <p v-if="props.plans.length === 0" class="text-sm text-muted-foreground">
            {{ t('common.empty') }}
          </p>

          <div v-else class="grid gap-4 md:grid-cols-2 xl:grid-cols-3">
            <Card
              v-for="card in planCards"
              :key="card.plan.key"
              :class="card.plan.highlighted ? 'border-primary ring-1 ring-primary' : undefined"
            >
              <CardHeader>
                <div class="flex flex-wrap items-center gap-2">
                  <CardTitle as="h3">{{ card.plan.name }}</CardTitle>
                  <Badge v-if="card.plan.highlighted" variant="info">
                    <Sparkles class="size-3.5 shrink-0" aria-hidden="true" />
                    Recommended
                  </Badge>
                  <Badge v-if="isCurrentPlan(card.plan)" variant="success">
                    <CheckCircle2 class="size-3.5 shrink-0" aria-hidden="true" />
                    Current plan
                  </Badge>
                </div>
                <CardDescription>{{ card.plan.description }}</CardDescription>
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
                  <p v-else-if="card.plan.isFree" class="text-2xl font-semibold tabular-nums">Free</p>
                  <p v-else class="text-sm text-muted-foreground">
                    Not available from this provider.
                  </p>

                  <p
                    v-if="card.price && card.price.trialDays && capabilities && capabilities.freeTrials"
                    class="text-sm text-muted-foreground"
                  >
                    <span class="tabular-nums">{{ card.price.trialDays }}</span>-day free trial.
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

              <CardFooter>
                <Button
                  v-if="card.price && !card.plan.isFree"
                  :disabled="!canCheckout || isCurrentPlan(card.plan)"
                  @click="openCheckout(card.plan)"
                >
                  {{ isCurrentPlan(card.plan) ? 'Current plan' : 'Choose plan' }}
                  <span class="sr-only">{{ card.plan.name }}</span>
                </Button>
                <Button v-else-if="card.plan.isFree" variant="outline" disabled>Included</Button>
                <Button v-else variant="outline" disabled>Unavailable</Button>
              </CardFooter>
            </Card>
          </div>
        </section>
      </template>

      <Dialog
        v-model:open="checkoutOpen"
        :title="selectedPlan ? `Checkout: ${selectedPlan.name}` : 'Checkout'"
        description="Confirm the payment method and payer details for this plan."
      >
        <form class="grid gap-4" novalidate @submit.prevent="submitCheckout">
          <div v-if="selectedPlan" class="rounded-lg border border-border p-3 text-sm">
            <p class="font-medium">{{ selectedPlan.name }}</p>
            <p class="text-muted-foreground">
              <span v-if="selectedProvider" class="tabular-nums">{{ selectedProvider.displayName }}</span>
              <span v-if="selectedPrice" class="ms-2 tabular-nums">
                {{ formatMoney(selectedPrice.amount) }} · {{ intervalLabel(selectedPrice.interval) }}
              </span>
            </p>
          </div>

          <div class="grid gap-2">
            <Label for="checkout-payment-method">Payment method</Label>
            <Select
              id="checkout-payment-method"
              v-model="checkoutForm.paymentMethod"
              name="payment_method"
              :options="paymentMethodOptions"
              placeholder="Select a payment method"
              :aria-invalid="checkoutForm.errors.paymentMethod ? 'true' : undefined"
              :aria-describedby="checkoutForm.errors.paymentMethod ? 'checkout-payment-method-hint checkout-payment-method-error' : 'checkout-payment-method-hint'"
              :disabled="checkoutForm.processing || paymentMethodOptions.length === 0"
            />
            <p id="checkout-payment-method-hint" class="text-sm text-muted-foreground">
              Methods listed here are the ones this provider declares support for.
            </p>
            <p
              v-if="checkoutForm.errors.paymentMethod"
              id="checkout-payment-method-error"
              role="alert"
              class="text-sm font-medium text-destructive"
            >
              {{ checkoutForm.errors.paymentMethod }}
            </p>
          </div>

          <div class="grid gap-2">
            <Label for="checkout-email">{{ t('auth.email') }}</Label>
            <Input
              id="checkout-email"
              v-model="checkoutForm.email"
              type="email"
              name="email"
              inputmode="email"
              autocomplete="email"
              autocapitalize="none"
              spellcheck="false"
              required
              :aria-describedby="checkoutForm.errors.email ? 'checkout-email-hint checkout-email-error' : 'checkout-email-hint'"
              :aria-invalid="checkoutForm.errors.email ? 'true' : undefined"
            />
            <p id="checkout-email-hint" class="text-sm text-muted-foreground">
              The receipt is sent to this address.
            </p>
            <p
              v-if="checkoutForm.errors.email"
              id="checkout-email-error"
              role="alert"
              class="text-sm font-medium text-destructive"
            >
              {{ checkoutForm.errors.email }}
            </p>
          </div>

          <div class="grid gap-2">
            <Label for="checkout-name">{{ t('auth.name') }} (optional)</Label>
            <Input
              id="checkout-name"
              v-model="checkoutForm.name"
              name="name"
              autocomplete="name"
            />
          </div>

          <fieldset v-if="collectsPayerTaxFields" class="grid gap-4 rounded-lg border border-border p-4">
            <legend class="px-1 text-sm font-medium">
              Payer tax details
              <span v-if="requiresPayerTaxFields" class="text-destructive">*</span>
            </legend>
            <p id="checkout-tax-hint" class="text-sm text-muted-foreground">
              <template v-if="requiresPayerTaxFields">
                This provider requires a tax identifier and phone number for the selected payment
                method.
              </template>
              <template v-else>
                This provider accepts optional tax details. Leave them blank to skip.
              </template>
            </p>

            <div class="grid gap-4 sm:grid-cols-2">
              <div class="grid gap-2">
                <Label for="checkout-tax-id-type">Tax identifier type</Label>
                <Select
                  id="checkout-tax-id-type"
                  :model-value="checkoutForm.taxIdType"
                  name="tax_id_type"
                  :options="TAX_ID_TYPE_OPTIONS"
                  :disabled="checkoutForm.processing"
                  @update:model-value="setTaxIdType"
                />
              </div>

              <div class="grid gap-2">
                <Label for="checkout-tax-id">Tax identifier</Label>
                <Input
                  id="checkout-tax-id"
                  v-model="checkoutForm.taxId"
                  name="tax_id"
                  inputmode="numeric"
                  autocomplete="off"
                  spellcheck="false"
                  class="font-mono tabular-nums"
                  :required="requiresPayerTaxFields"
                  :aria-describedby="checkoutForm.errors.taxId ? 'checkout-tax-hint checkout-tax-id-error' : 'checkout-tax-hint'"
                  :aria-invalid="checkoutForm.errors.taxId ? 'true' : undefined"
                />
                <p
                  v-if="checkoutForm.errors.taxId"
                  id="checkout-tax-id-error"
                  role="alert"
                  class="text-sm font-medium text-destructive"
                >
                  {{ checkoutForm.errors.taxId }}
                </p>
              </div>

              <div class="grid gap-2">
                <Label for="checkout-phone">Phone</Label>
                <Input
                  id="checkout-phone"
                  v-model="checkoutForm.phone"
                  type="tel"
                  name="phone"
                  inputmode="tel"
                  autocomplete="tel"
                  :required="requiresPayerTaxFields"
                  :aria-describedby="checkoutForm.errors.phone ? 'checkout-tax-hint checkout-phone-error' : 'checkout-tax-hint'"
                  :aria-invalid="checkoutForm.errors.phone ? 'true' : undefined"
                />
                <p
                  v-if="checkoutForm.errors.phone"
                  id="checkout-phone-error"
                  role="alert"
                  class="text-sm font-medium text-destructive"
                >
                  {{ checkoutForm.errors.phone }}
                </p>
              </div>

              <div class="grid gap-2">
                <Label for="checkout-country">Country</Label>
                <Input
                  id="checkout-country"
                  v-model="checkoutForm.country"
                  name="country"
                  autocomplete="country"
                  autocapitalize="characters"
                  class="uppercase tabular-nums"
                  :required="requiresPayerTaxFields"
                  :aria-describedby="checkoutForm.errors.country ? 'checkout-tax-hint checkout-country-error' : 'checkout-tax-hint'"
                  :aria-invalid="checkoutForm.errors.country ? 'true' : undefined"
                />
                <p
                  v-if="checkoutForm.errors.country"
                  id="checkout-country-error"
                  role="alert"
                  class="text-sm font-medium text-destructive"
                >
                  {{ checkoutForm.errors.country }}
                </p>
              </div>
            </div>
          </fieldset>

          <p
            v-if="checkoutForm.errors.provider || checkoutForm.errors.plan"
            class="text-sm font-medium text-destructive"
            role="alert"
          >
            {{ checkoutForm.errors.provider || checkoutForm.errors.plan }}
          </p>

          <div class="flex flex-wrap justify-end gap-2">
            <Button variant="outline" @click="checkoutOpen = false">{{ t('common.cancel') }}</Button>
            <Button
              type="submit"
              :disabled="checkoutForm.processing || !canCheckout || checkoutForm.paymentMethod === ''"
            >
              Continue to payment
            </Button>
          </div>
        </form>
      </Dialog>
    </div>
  </AppLayout>
</template>
