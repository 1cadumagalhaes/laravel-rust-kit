<script setup lang="ts">
import { computed, type Component } from 'vue';
import { Head, Link } from '@inertiajs/vue3';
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
  ReceiptText,
  RefreshCw,
  Repeat,
  ShieldCheck,
  Undo2,
} from 'lucide-vue-next';
import Alert from '@/components/ui/Alert.vue';
import AlertDescription from '@/components/ui/AlertDescription.vue';
import Badge from '@/components/ui/Badge.vue';
import Card from '@/components/ui/Card.vue';
import CardContent from '@/components/ui/CardContent.vue';
import CardDescription from '@/components/ui/CardDescription.vue';
import CardHeader from '@/components/ui/CardHeader.vue';
import CardTitle from '@/components/ui/CardTitle.vue';
import BillingSubNav from '@/components/billing/BillingSubNav.vue';
import AppLayout from '@/layouts/AppLayout.vue';
import { useI18n } from '@/composables/useI18n';
import type {
  BillingOverviewPageProps,
  BillingProviderId,
  ProviderCapabilities,
  SubscriptionDto,
  TaxIdPolicy,
} from '@/types/billing';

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

const ACTIVE_SUBSCRIPTION_STATUSES = new Set([
  'active',
  'trialing',
  'past_due',
  'awaiting_mandate',
  'paused',
]);

const props = defineProps<BillingOverviewPageProps>();
const { t, formatMoney } = useI18n();

function providerLabel(id: BillingProviderId): string {
  const key = `billing.provider.${id}`;
  const label = t(key);
  return label === key ? id : label;
}

function taxIdPolicyLabel(policy: TaxIdPolicy): string {
  return t(`billing.taxIdPolicy.${policy}`);
}

function subscriptionStatusLabel(status: string): string {
  const key = `billing.subscription.status.${status}`;
  const label = t(key);
  return label === key ? status.replace(/_/g, ' ') : label;
}

const activePlansCount = computed(() => props.plans.filter((plan) => plan.active).length);
const activeEntitlementsCount = computed(
  () => props.entitlements.filter((entitlement) => entitlement.active).length,
);
const primarySubscription = computed<SubscriptionDto | null>(() => {
  const preferred = props.subscriptions.find((sub) =>
    ACTIVE_SUBSCRIPTION_STATUSES.has(sub.status),
  );
  return preferred ?? props.subscriptions[0] ?? null;
});
</script>

<template>
  <AppLayout>
    <Head :title="t('billing.overview.title')" />

    <div class="flex flex-col gap-6">
      <header class="flex flex-col gap-3 sm:flex-row sm:items-start sm:justify-between">
        <div class="grid gap-1">
          <h1 class="text-2xl font-semibold tracking-tight">{{ t('billing.overview.title') }}</h1>
          <p class="text-sm text-muted-foreground">{{ t('billing.overview.description') }}</p>
        </div>
        <div class="flex flex-wrap items-center gap-2">
          <Badge variant="outline">
            <Building2 class="size-3.5 shrink-0" aria-hidden="true" />
            {{ props.merchantCountry }}
          </Badge>
          <Badge variant="secondary">{{ props.defaultEnvironment }}</Badge>
        </div>
      </header>

      <BillingSubNav />

      <Alert v-if="props.providers.length === 0" variant="warning" role="status">
        <CircleAlert class="mt-0.5 size-5 shrink-0 text-warning" aria-hidden="true" />
        <AlertDescription class="text-foreground/90">
          {{ t('billing.overview.noProvider') }}
        </AlertDescription>
      </Alert>

      <section class="grid gap-4 sm:grid-cols-2 lg:grid-cols-4" :aria-label="t('billing.overview.summaryAria')">
        <Card>
          <CardHeader>
            <CardDescription>{{ t('nav.plans') }}</CardDescription>
            <CardTitle as="h2" class="text-2xl tabular-nums">{{ activePlansCount }}</CardTitle>
          </CardHeader>
          <CardContent>
            <Link
              href="/billing/plans"
              class="inline-flex min-h-10 items-center rounded-sm text-sm font-medium text-primary underline-offset-4 hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
            >
              {{ t('billing.overview.viewPlans') }}
            </Link>
          </CardContent>
        </Card>

        <Card>
          <CardHeader>
            <CardDescription>{{ t('nav.subscription') }}</CardDescription>
            <CardTitle as="h2" class="text-2xl tabular-nums">
              {{ primarySubscription ? subscriptionStatusLabel(primarySubscription.status) : t('billing.common.none') }}
            </CardTitle>
          </CardHeader>
          <CardContent>
            <p v-if="primarySubscription" class="mb-1 text-sm text-muted-foreground tabular-nums">
              {{ formatMoney(primarySubscription.amount) }}
            </p>
            <Link
              href="/billing/subscription"
              class="inline-flex min-h-10 items-center rounded-sm text-sm font-medium text-primary underline-offset-4 hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
            >
              {{ t('billing.overview.manageSubscription') }}
            </Link>
          </CardContent>
        </Card>

        <Card>
          <CardHeader>
            <CardDescription>{{ t('billing.overview.activeEntitlements') }}</CardDescription>
            <CardTitle as="h2" class="text-2xl tabular-nums">
              {{ activeEntitlementsCount }}
            </CardTitle>
          </CardHeader>
          <CardContent>
            <Link
              href="/billing/subscription"
              class="inline-flex min-h-10 items-center rounded-sm text-sm font-medium text-primary underline-offset-4 hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
            >
              {{ t('billing.overview.inspectEntitlements') }}
            </Link>
          </CardContent>
        </Card>

        <Card>
          <CardHeader>
            <CardDescription>{{ t('nav.payments') }}</CardDescription>
            <CardTitle as="h2" class="text-2xl tabular-nums">{{ props.payments.length }}</CardTitle>
          </CardHeader>
          <CardContent>
            <Link
              href="/billing/payments"
              class="inline-flex min-h-10 items-center rounded-sm text-sm font-medium text-primary underline-offset-4 hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
            >
              {{ t('billing.overview.viewPayments') }}
            </Link>
          </CardContent>
        </Card>
      </section>

      <Card v-if="props.providers.length > 0">
        <CardHeader>
          <CardTitle as="h2">{{ t('billing.overview.configuredProviders') }}</CardTitle>
          <CardDescription>
            {{ t('billing.overview.configuredProvidersDescription') }}
          </CardDescription>
        </CardHeader>
        <CardContent class="grid gap-4">
          <div
            v-for="entry in props.providers"
            :key="`${entry.provider}:${entry.environment}`"
            class="grid gap-3 rounded-lg border border-border p-4"
          >
            <div class="flex flex-wrap items-center gap-2">
              <h3 class="font-semibold text-foreground">{{ providerLabel(entry.provider) }}</h3>
              <Badge variant="secondary">{{ entry.environment }}</Badge>
              <Badge v-if="entry.capabilities.isMerchantOfRecord" variant="info">
                <Building2 class="size-3.5 shrink-0" aria-hidden="true" />
                {{ t('billing.provider.merchantOfRecord') }}
              </Badge>
              <Badge variant="outline">
                <ShieldCheck class="size-3.5 shrink-0" aria-hidden="true" />
                {{ taxIdPolicyLabel(entry.pixTaxIdPolicy) }}
              </Badge>
            </div>
            <p
              v-if="entry.provider === 'polar' && entry.capabilities.isMerchantOfRecord"
              class="text-xs text-muted-foreground"
            >
              {{ t('billing.provider.polarBrazilNote') }}
            </p>
            <ul class="flex flex-wrap gap-2">
              <li v-for="flag in CAPABILITY_FLAGS" :key="flag.flag">
                <Badge :variant="entry.capabilities[flag.flag] ? 'success' : 'outline'">
                  <component
                    :is="entry.capabilities[flag.flag] ? CheckCircle2 : MinusCircle"
                    class="size-3.5 shrink-0"
                    aria-hidden="true"
                  />
                  <component :is="flag.icon" class="size-3.5 shrink-0" aria-hidden="true" />
                  <span>{{ entry.capabilities[flag.flag] ? '' : `${t('billing.capability.noPrefix')} ` }}{{ t(flag.labelKey) }}</span>
                </Badge>
              </li>
            </ul>
          </div>
        </CardContent>
      </Card>

      <Card v-else>
        <CardContent class="flex flex-col items-center gap-2 px-6 py-10 text-center">
          <ReceiptText class="size-6 text-muted-foreground" aria-hidden="true" />
          <p class="text-sm font-medium">{{ t('billing.overview.noAdaptersActive') }}</p>
        </CardContent>
      </Card>
    </div>
  </AppLayout>
</template>
