<script setup lang="ts">
import { computed, ref, type Component } from 'vue';
import { Head, Link, router } from '@inertiajs/vue3';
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
import { csrfHeaders, extractErrorMessage } from '@/lib/webauthn';
import type {
  BillingIntervalDto,
  BillingOverviewPageProps,
  BillingProviderId,
  EntitlementDto,
  EntitlementSourceTypeDto,
  PaymentMethodKindDto,
  ProviderCapabilities,
  SubscriptionDto,
  SubscriptionStatusDto,
} from '@/types/billing';

const PROVIDER_LABELS: Record<BillingProviderId, string> = {
  stripe: 'Stripe',
  polar: 'Polar.sh',
  abacate_pay: 'AbacatePay',
  woovi: 'Woovi',
};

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

const cancelProcessing = ref(false);
const cancelError = ref<string | null>(null);
const portalProcessing = ref(false);
const portalError = ref<string | null>(null);
const cancelOpen = ref(false);
const cancelAtPeriodEndChoice = ref(true);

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
    subscription.value !== null &&
    ACTIVE_SUBSCRIPTION_STATUSES.has(subscription.value.status) &&
    !subscription.value.cancelAtPeriodEnd,
);

function providerLabel(id: BillingProviderId): string {
  return PROVIDER_LABELS[id] ?? id;
}

function intervalLabel(interval: BillingIntervalDto): string {
  return t(`billing.interval.${interval}`);
}

function openCancelDialog(): void {
  cancelError.value = null;
  cancelAtPeriodEndChoice.value = canCancelAtPeriodEnd.value;
  cancelOpen.value = true;
}

async function confirmCancel(): Promise<void> {
  const current = subscription.value;
  if (!current || cancelProcessing.value) {
    return;
  }
  cancelError.value = null;
  cancelProcessing.value = true;
  try {
    const response = await fetch('/billing/subscription/cancel', {
      method: 'POST',
      headers: csrfHeaders(),
      credentials: 'same-origin',
      body: JSON.stringify({
        provider: current.provider,
        environment: current.environment,
        providerSubscriptionId: current.providerSubscriptionId,
        atPeriodEnd: canCancelAtPeriodEnd.value ? cancelAtPeriodEndChoice.value : false,
      }),
    });
    const payload: unknown = await response.json().catch(() => null);
    if (!response.ok) {
      cancelError.value = extractErrorMessage(payload, t('billing.subscription.cancelError'));
      return;
    }
    cancelOpen.value = false;
    router.reload();
  } catch {
    cancelError.value = t('billing.subscription.cancelError');
  } finally {
    cancelProcessing.value = false;
  }
}

async function openCustomerPortal(): Promise<void> {
  const current = subscription.value;
  if (!current || portalProcessing.value) {
    return;
  }
  portalError.value = null;
  portalProcessing.value = true;
  try {
    const returnUrl =
      typeof window !== 'undefined' ? window.location.href : '/billing/subscription';
    const response = await fetch('/billing/portal', {
      method: 'POST',
      headers: csrfHeaders(),
      credentials: 'same-origin',
      body: JSON.stringify({
        provider: current.provider,
        environment: current.environment,
        returnUrl,
      }),
    });
    const payload: unknown = await response.json().catch(() => null);
    if (!response.ok) {
      portalError.value = extractErrorMessage(payload, t('billing.subscription.portalError'));
      return;
    }
    const rawUrl =
      typeof payload === 'object' &&
      payload !== null &&
      typeof (payload as { url?: unknown }).url === 'string'
        ? (payload as { url: string }).url.trim()
        : '';
    const targetUrl = safeRedirectUrl(rawUrl);
    if (!targetUrl) {
      portalError.value = t('billing.subscription.portalError');
      return;
    }
    window.location.assign(targetUrl);
  } catch {
    portalError.value = t('billing.subscription.portalError');
  } finally {
    portalProcessing.value = false;
  }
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
            :disabled="portalProcessing"
            @click="openCustomerPortal"
          >
            <ExternalLink class="size-4" aria-hidden="true" />
            Customer portal
          </Button>

          <Button
            v-if="canCancel"
            variant="destructive"
            :disabled="cancelProcessing"
            @click="openCancelDialog"
          >
            {{
              canCancelAtPeriodEnd
                ? t('billing.subscription.cancelAction')
                : t('billing.subscription.cancelImmediatelyAction')
            }}
          </Button>

          <p
            v-if="!hasCustomerPortal && !canCancel"
            class="text-sm text-muted-foreground"
          >
            This provider does not offer self-service cancellation or a customer portal. Contact
            support to change the subscription.
          </p>
          <p
            v-if="portalError"
            class="text-sm font-medium text-destructive"
            role="alert"
          >
            {{ portalError }}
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
        :title="
          canCancelAtPeriodEnd && cancelAtPeriodEndChoice
            ? t('billing.subscription.cancelDialogTitle')
            : t('billing.subscription.cancelImmediateTitle')
        "
        :description="
          canCancelAtPeriodEnd && cancelAtPeriodEndChoice
            ? t('billing.subscription.cancelPeriodEndDescription')
            : t('billing.subscription.cancelImmediateDescription')
        "
        :close-label="t('app.close')"
      >
        <div class="grid gap-4">
          <fieldset v-if="canCancelAtPeriodEnd" class="grid gap-2">
            <legend class="text-sm font-medium text-foreground">
              {{ t('billing.subscription.cancelTimingLegend') }}
            </legend>
            <label
              class="flex cursor-pointer items-start gap-2.5 rounded-lg border border-border p-3 text-sm"
            >
              <input
                v-model="cancelAtPeriodEndChoice"
                type="radio"
                name="cancel_timing"
                :value="true"
                class="mt-0.5 size-4 accent-primary"
              />
              <span class="grid gap-0.5">
                <span class="font-medium text-foreground">
                  {{ t('billing.subscription.cancelAtPeriodEndOption') }}
                </span>
                <span class="text-xs text-muted-foreground">
                  <template v-if="subscription && subscription.currentPeriodEnd">
                    {{
                      t('billing.subscription.accessContinuesUntil', {
                        date: formatDate(subscription.currentPeriodEnd),
                      })
                    }}
                  </template>
                  <template v-else>
                    {{ t('billing.subscription.cancelPeriodEndDescription') }}
                  </template>
                </span>
              </span>
            </label>
            <label
              class="flex cursor-pointer items-start gap-2.5 rounded-lg border border-border p-3 text-sm"
            >
              <input
                v-model="cancelAtPeriodEndChoice"
                type="radio"
                name="cancel_timing"
                :value="false"
                class="mt-0.5 size-4 accent-destructive"
              />
              <span class="grid gap-0.5">
                <span class="font-medium text-foreground">
                  {{ t('billing.subscription.cancelImmediatelyOption') }}
                </span>
                <span class="text-xs text-muted-foreground">
                  {{ t('billing.subscription.cancelImmediateDescription') }}
                </span>
              </span>
            </label>
          </fieldset>

          <Alert v-if="!canCancelAtPeriodEnd || !cancelAtPeriodEndChoice" variant="warning" role="alert">
            <TriangleAlert class="mt-0.5 size-4 shrink-0 text-warning" aria-hidden="true" />
            <AlertDescription>
              {{ t('billing.subscription.cancelImmediateWarning') }}
            </AlertDescription>
          </Alert>

          <p v-if="cancelError" class="text-sm font-medium text-destructive" role="alert">
            {{ cancelError }}
          </p>
        </div>
        <template #footer>
          <Button variant="outline" @click="cancelOpen = false">{{ t('common.cancel') }}</Button>
          <Button variant="destructive" :disabled="cancelProcessing" @click="confirmCancel">
            {{
              canCancelAtPeriodEnd && cancelAtPeriodEndChoice
                ? t('billing.subscription.cancelAction')
                : t('billing.subscription.cancelImmediatelyAction')
            }}
          </Button>
        </template>
      </Dialog>
    </div>
  </AppLayout>
</template>
