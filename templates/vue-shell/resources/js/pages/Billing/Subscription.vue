<script setup lang="ts">
import { computed, ref, type Component } from 'vue';
import { Head, Link, useForm } from '@inertiajs/vue3';
import {
  Ban,
  CalendarClock,
  CircleCheck,
  CircleDashed,
  CreditCard,
  ExternalLink,
  Gift,
  PauseCircle,
  TriangleAlert,
  XCircle,
} from 'lucide-vue-next';
import Badge from '@/components/ui/Badge.vue';
import Button from '@/components/ui/Button.vue';
import Card from '@/components/ui/Card.vue';
import CardContent from '@/components/ui/CardContent.vue';
import CardDescription from '@/components/ui/CardDescription.vue';
import CardFooter from '@/components/ui/CardFooter.vue';
import CardHeader from '@/components/ui/CardHeader.vue';
import CardTitle from '@/components/ui/CardTitle.vue';
import Dialog from '@/components/ui/Dialog.vue';
import Table from '@/components/ui/Table.vue';
import AppLayout from '@/layouts/AppLayout.vue';
import { useI18n } from '@/composables/useI18n';
import type {
  BillingIntervalDto,
  BillingOverviewPageProps,
  EntitlementDto,
  EntitlementSourceTypeDto,
  PaymentMethodKindDto,
  ProviderCapabilities,
  SubscriptionDto,
  SubscriptionStatusDto,
} from '@/types/billing';

type BadgeVariant = 'default' | 'secondary' | 'destructive' | 'outline' | 'success' | 'warning' | 'info';

interface StatusAppearance {
  icon: Component;
  variant: BadgeVariant;
  label: string;
}

const STATUS_APPEARANCE: Record<SubscriptionStatusDto, StatusAppearance> = {
  incomplete: { icon: CircleDashed, variant: 'outline', label: 'Incomplete' },
  awaiting_mandate: { icon: CalendarClock, variant: 'warning', label: 'Awaiting mandate' },
  trialing: { icon: Gift, variant: 'info', label: 'Trial' },
  active: { icon: CircleCheck, variant: 'success', label: 'Active' },
  past_due: { icon: TriangleAlert, variant: 'destructive', label: 'Past due' },
  paused: { icon: PauseCircle, variant: 'warning', label: 'Paused' },
  canceled: { icon: Ban, variant: 'outline', label: 'Canceled' },
  expired: { icon: XCircle, variant: 'destructive', label: 'Expired' },
};

const PAYMENT_METHOD_LABELS: Record<PaymentMethodKindDto, string> = {
  card: 'Card',
  pix_automatico: 'Pix Automático',
  pix_manual: 'Pix',
  boleto: 'Boleto',
  other: 'Other',
};

const SOURCE_TYPE_LABELS: Record<EntitlementSourceTypeDto, string> = {
  subscription: 'Subscription',
  one_time_payment: 'One-time payment',
  manual_grant: 'Manual grant',
  free_tier: 'Free tier',
};

const ACTIVE_SUBSCRIPTION_STATUSES = new Set<SubscriptionStatusDto>([
  'active',
  'trialing',
  'past_due',
  'awaiting_mandate',
  'paused',
]);

const props = defineProps<BillingOverviewPageProps>();
const { t, formatDate, formatMoney } = useI18n();

const cancelForm = useForm({
  provider: '',
  environment: '',
  providerSubscriptionId: '',
  atPeriodEnd: true,
});
const portalForm = useForm({
  provider: '',
  environment: '',
  returnUrl: '',
});
const cancelOpen = ref(false);

const subscription = computed<SubscriptionDto | null>(() => {
  const preferred = props.subscriptions.find((sub) =>
    ACTIVE_SUBSCRIPTION_STATUSES.has(sub.status),
  );
  return preferred ?? props.subscriptions[0] ?? null;
});

const providerCapabilities = computed<ProviderCapabilities | null>(() => {
  const current = subscription.value;
  if (!current) {
    return null;
  }
  return (
    props.providers.find(
      (entry) =>
        entry.provider === current.provider && entry.environment === current.environment,
    )?.capabilities ?? null
  );
});

const hasCustomerPortal = computed(() => Boolean(providerCapabilities.value?.customerPortal));
const canCancelAtPeriodEnd = computed(() =>
  Boolean(providerCapabilities.value?.cancelAtPeriodEnd),
);
const canCancel = computed(
  () =>
    canCancelAtPeriodEnd.value &&
    subscription.value !== null &&
    !subscription.value.cancelAtPeriodEnd,
);

function providerLabel(id: string): string {
  return id
    .split('_')
    .filter((part) => part.length > 0)
    .map((part) => part.charAt(0).toUpperCase() + part.slice(1))
    .join(' ');
}

function intervalLabel(interval: BillingIntervalDto): string {
  return t(`billing.interval.${interval}`);
}

function confirmCancel(): void {
  const current = subscription.value;
  if (!current) {
    return;
  }
  cancelForm.provider = current.provider;
  cancelForm.environment = current.environment;
  cancelForm.providerSubscriptionId = current.providerSubscriptionId;
  cancelForm.atPeriodEnd = true;
  cancelForm.post('/billing/subscription/cancel', {
    preserveScroll: true,
    onSuccess: () => {
      cancelOpen.value = false;
    },
  });
}

function openCustomerPortal(): void {
  const current = subscription.value;
  if (!current) {
    return;
  }
  portalForm.provider = current.provider;
  portalForm.environment = current.environment;
  portalForm.returnUrl =
    typeof window !== 'undefined' ? window.location.href : '/billing/subscription';
  portalForm.post('/billing/portal', { preserveScroll: true });
}

function entitlementSourceLabel(source: EntitlementSourceTypeDto): string {
  return SOURCE_TYPE_LABELS[source];
}

function entitlementState(entitlement: EntitlementDto): 'revoked' | 'expired' | 'active' {
  if (entitlement.revokedAt !== null) {
    return 'revoked';
  }
  if (!entitlement.active) {
    return 'expired';
  }
  return 'active';
}
</script>

<template>
  <AppLayout>
    <Head :title="t('billing.subscription.title')" />

    <div class="flex flex-col gap-6">
      <header class="flex flex-col gap-3 sm:flex-row sm:items-start sm:justify-between">
        <div class="grid gap-1">
          <h1 class="text-2xl font-semibold tracking-tight">
            {{ t('billing.subscription.title') }}
          </h1>
          <p class="text-sm text-muted-foreground">{{ t('billing.subscription.description') }}</p>
        </div>

        <Link
          href="/billing/plans"
          class="inline-flex min-h-10 items-center justify-center gap-2 rounded-md border border-input bg-background px-4 text-sm font-medium text-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
        >
          <CreditCard class="size-4" aria-hidden="true" />
          {{ t('nav.plans') }}
        </Link>
      </header>

      <Card v-if="!subscription">
        <CardHeader>
          <CardTitle as="h2">No active subscription</CardTitle>
          <CardDescription>
            This account is not subscribed to a paid plan. Browse the available plans to start one.
          </CardDescription>
        </CardHeader>
        <CardFooter>
          <Link
            href="/billing/plans"
            class="inline-flex min-h-10 items-center justify-center gap-2 rounded-md bg-primary px-4 text-sm font-medium text-primary-foreground transition-colors hover:bg-primary/90 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
          >
            {{ t('nav.plans') }}
          </Link>
        </CardFooter>
      </Card>

      <Card v-else>
        <CardHeader>
          <div class="flex flex-wrap items-center gap-2">
            <CardTitle as="h2">{{ subscription.planKey ?? 'Subscription' }}</CardTitle>
            <Badge :variant="STATUS_APPEARANCE[subscription.status].variant">
              <component
                :is="STATUS_APPEARANCE[subscription.status].icon"
                class="size-3.5 shrink-0"
                aria-hidden="true"
              />
              {{ STATUS_APPEARANCE[subscription.status].label }}
            </Badge>
            <Badge v-if="subscription.cancelAtPeriodEnd" variant="warning">
              <CalendarClock class="size-3.5 shrink-0" aria-hidden="true" />
              Ends at period end
            </Badge>
          </div>
          <CardDescription>
            {{ providerLabel(subscription.provider) }} · {{ subscription.environment }}
          </CardDescription>
        </CardHeader>

        <CardContent class="grid gap-6">
          <div class="flex flex-wrap items-baseline gap-2">
            <p class="text-2xl font-semibold tabular-nums">{{ formatMoney(subscription.amount) }}</p>
            <p class="text-sm text-muted-foreground">{{ intervalLabel(subscription.interval) }}</p>
            <p class="text-sm text-muted-foreground">
              · {{ PAYMENT_METHOD_LABELS[subscription.paymentMethodKind] }}
            </p>
          </div>

          <dl class="grid gap-3 text-sm sm:grid-cols-2">
            <div class="grid gap-0.5">
              <dt class="text-muted-foreground">{{ t('billing.subscription.title') }} start</dt>
              <dd class="tabular-nums">
                {{ formatDate(subscription.currentPeriodStart) || '—' }}
              </dd>
            </div>
            <div class="grid gap-0.5">
              <dt class="text-muted-foreground">Current period end</dt>
              <dd class="tabular-nums">{{ formatDate(subscription.currentPeriodEnd) || '—' }}</dd>
            </div>
            <div class="grid gap-0.5">
              <dt class="text-muted-foreground">Trial ends</dt>
              <dd class="tabular-nums">{{ formatDate(subscription.trialEndsAt) || '—' }}</dd>
            </div>
            <div class="grid gap-0.5">
              <dt class="text-muted-foreground">Canceled at</dt>
              <dd class="tabular-nums">{{ formatDate(subscription.canceledAt) || '—' }}</dd>
            </div>
          </dl>
        </CardContent>

        <CardFooter>
          <Button
            v-if="hasCustomerPortal"
            variant="outline"
            :disabled="portalForm.processing"
            @click="openCustomerPortal"
          >
            <ExternalLink class="size-4" aria-hidden="true" />
            Customer portal
          </Button>

          <Button
            v-if="canCancel"
            variant="destructive"
            :disabled="cancelForm.processing"
            @click="cancelOpen = true"
          >
            Cancel subscription
          </Button>

          <p
            v-if="!hasCustomerPortal && !canCancel"
            class="text-sm text-muted-foreground"
          >
            This provider does not offer self-service cancellation or a customer portal. Contact
            support to change the subscription.
          </p>
          <p
            v-if="portalForm.hasErrors"
            class="text-sm font-medium text-destructive"
            role="alert"
          >
            The customer portal is unavailable right now. Try again later.
          </p>
        </CardFooter>
      </Card>

      <Card>
        <CardHeader>
          <CardTitle as="h2">Entitlements</CardTitle>
          <CardDescription>
            What this account is entitled to use. Entitlements come from verified billing state and
            are independent of roles and permissions.
          </CardDescription>
        </CardHeader>

        <CardContent class="grid gap-3">
          <p v-if="props.entitlements.length === 0" class="text-sm text-muted-foreground">
            {{ t('common.empty') }}
          </p>

          <Table v-else caption="Account entitlements">
            <thead>
              <tr>
                <th scope="col">Feature</th>
                <th scope="col">Source</th>
                <th scope="col">Granted</th>
                <th scope="col">Expires</th>
                <th scope="col">Revoked</th>
              </tr>
            </thead>
            <tbody>
              <tr v-for="entitlement in props.entitlements" :key="entitlement.id">
                <td class="font-medium">
                  <span class="flex flex-wrap items-center gap-2">
                    <span class="font-mono">{{ entitlement.featureKey }}</span>
                    <Badge :variant="entitlementState(entitlement) === 'active' ? 'success' : 'outline'">
                      <component
                        :is="entitlementState(entitlement) === 'active' ? CircleCheck : Ban"
                        class="size-3.5 shrink-0"
                        aria-hidden="true"
                      />
                      {{ entitlementState(entitlement) === 'active' ? 'Active' : entitlementState(entitlement) === 'revoked' ? 'Revoked' : 'Expired' }}
                    </Badge>
                  </span>
                </td>
                <td>{{ entitlementSourceLabel(entitlement.sourceType) }}</td>
                <td class="whitespace-nowrap tabular-nums">
                  {{ formatDate(entitlement.grantedAt) || '—' }}
                </td>
                <td class="whitespace-nowrap tabular-nums">
                  {{ formatDate(entitlement.expiresAt) || '—' }}
                </td>
                <td class="whitespace-nowrap tabular-nums">
                  {{ formatDate(entitlement.revokedAt) || '—' }}
                </td>
              </tr>
            </tbody>
          </Table>
        </CardContent>
      </Card>

      <Dialog
        v-model:open="cancelOpen"
        title="Cancel subscription"
        description="The subscription stays active until the end of the current billing period."
      >
        <p class="text-sm text-muted-foreground">
          <template v-if="subscription && subscription.currentPeriodEnd">
            Access continues until
            <span class="tabular-nums">{{ formatDate(subscription.currentPeriodEnd) }}</span
            >. You can resubscribe later from the plans page.
          </template>
          <template v-else>
            Access continues until the end of the current billing period. You can resubscribe later
            from the plans page.
          </template>
        </p>
        <p v-if="cancelForm.hasErrors" class="text-sm font-medium text-destructive" role="alert">
          The subscription could not be canceled. Try again.
        </p>
        <template #footer>
          <Button variant="outline" @click="cancelOpen = false">{{ t('common.cancel') }}</Button>
          <Button variant="destructive" :disabled="cancelForm.processing" @click="confirmCancel">
            Cancel subscription
          </Button>
        </template>
      </Dialog>
    </div>
  </AppLayout>
</template>
