<script setup lang="ts">
import { computed, ref, type Component } from 'vue';
import { Head, Link, useForm } from '@inertiajs/vue3';
import {
  Ban,
  CalendarClock,
  CircleAlert,
  CircleCheck,
  CircleDashed,
  CreditCard,
  ExternalLink,
  Gift,
  PauseCircle,
  TriangleAlert,
  XCircle,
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
import Table from '@/components/ui/Table.vue';
import AppLayout from '@/layouts/AppLayout.vue';
import { useI18n } from '@/composables/useI18n';
import type {
  BillingEntitlementDto,
  BillingInterval,
  BillingSubscriptionPageProps,
  EntitlementSourceType,
  PaymentMethodKind,
  SubscriptionStatus,
} from '@/types/pages';

type BadgeVariant = 'default' | 'secondary' | 'destructive' | 'outline' | 'success' | 'warning' | 'info';

interface StatusAppearance {
  icon: Component;
  variant: BadgeVariant;
  label: string;
}

const STATUS_APPEARANCE: Record<SubscriptionStatus, StatusAppearance> = {
  incomplete: { icon: CircleDashed, variant: 'outline', label: 'Incomplete' },
  awaiting_mandate: { icon: CalendarClock, variant: 'warning', label: 'Awaiting mandate' },
  trialing: { icon: Gift, variant: 'info', label: 'Trial' },
  active: { icon: CircleCheck, variant: 'success', label: 'Active' },
  past_due: { icon: TriangleAlert, variant: 'destructive', label: 'Past due' },
  paused: { icon: PauseCircle, variant: 'warning', label: 'Paused' },
  canceled: { icon: Ban, variant: 'outline', label: 'Canceled' },
  expired: { icon: XCircle, variant: 'destructive', label: 'Expired' },
};

const PAYMENT_METHOD_LABELS: Record<PaymentMethodKind, string> = {
  card: 'Card',
  pix_automatico: 'Pix Automático',
  pix_manual: 'Pix',
  boleto: 'Boleto',
  other: 'Other',
};

const SOURCE_TYPE_LABELS: Record<EntitlementSourceType, string> = {
  subscription: 'Subscription',
  one_time_payment: 'One-time payment',
  manual_grant: 'Manual grant',
  free_tier: 'Free tier',
};

const props = defineProps<BillingSubscriptionPageProps>();
const { t, formatDate, formatMoney } = useI18n();

const cancelForm = useForm({});
const portalForm = useForm({});
const cancelOpen = ref(false);

const subscription = computed(() => props.subscription ?? null);
const hasCustomerPortal = computed(() => Boolean(props.providerCapabilities?.customerPortal));
const canCancelAtPeriodEnd = computed(() => Boolean(props.providerCapabilities?.cancelAtPeriodEnd));
const canCancel = computed(
  () => canCancelAtPeriodEnd.value && subscription.value !== null && !subscription.value.cancelAtPeriodEnd,
);

function intervalLabel(interval: BillingInterval): string {
  return t(`billing.interval.${interval}`);
}

function confirmCancel(): void {
  cancelForm.post('/billing/subscription/cancel', {
    preserveScroll: true,
    onSuccess: () => {
      cancelOpen.value = false;
    },
  });
}

function openCustomerPortal(): void {
  portalForm.post('/billing/portal', { preserveScroll: true });
}

function entitlementSourceLabel(source: EntitlementSourceType): string {
  return SOURCE_TYPE_LABELS[source];
}

function entitlementState(entitlement: BillingEntitlementDto): 'revoked' | 'expired' | 'active' {
  if (entitlement.revokedAt !== null) {
    return 'revoked';
  }
  if (entitlement.expiresAt !== null && new Date(entitlement.expiresAt).getTime() < Date.now()) {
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

      <Alert v-if="props.status" variant="info" role="status">
        <CircleAlert class="mt-0.5 size-5 shrink-0 text-info" aria-hidden="true" />
        <AlertDescription class="text-foreground/90">{{ props.status }}</AlertDescription>
      </Alert>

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
            {{ subscription.provider }} · {{ subscription.environment }}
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
