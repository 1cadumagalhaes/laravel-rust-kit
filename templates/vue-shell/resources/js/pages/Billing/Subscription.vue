<script setup lang="ts">
import { computed, ref, type Component } from 'vue';
import { Head, Link, router } from '@inertiajs/vue3';
import {
  ArrowRight,
  Ban,
  CalendarClock,
  CircleCheck,
  CircleDashed,
  CreditCard,
  ExternalLink,
  Gift,
  Lock,
  MessageSquare,
  PauseCircle,
  Repeat,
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
import BillingSubNav from '@/components/billing/BillingSubNav.vue';
import Label from '@/components/ui/Label.vue';
import AppLayout from '@/layouts/AppLayout.vue';
import { useI18n } from '@/composables/useI18n';
import { csrfHeaders, extractErrorMessage } from '@/lib/webauthn';
import { trackEvent } from '@/lib/telemetry';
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

type BadgeVariant = 'default' | 'secondary' | 'destructive' | 'outline' | 'success' | 'warning' | 'info';

interface StatusAppearance {
  icon: Component;
  variant: BadgeVariant;
}

const STATUS_APPEARANCE: Record<SubscriptionStatusDto, StatusAppearance> = {
  incomplete: { icon: CircleDashed, variant: 'outline' },
  awaiting_mandate: { icon: CalendarClock, variant: 'warning' },
  trialing: { icon: Gift, variant: 'info' },
  active: { icon: CircleCheck, variant: 'success' },
  past_due: { icon: TriangleAlert, variant: 'destructive' },
  paused: { icon: PauseCircle, variant: 'warning' },
  canceled: { icon: Ban, variant: 'outline' },
  expired: { icon: XCircle, variant: 'destructive' },
};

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

const props = defineProps<BillingOverviewPageProps>();
const { t, formatDate, formatMoney } = useI18n();

const CANCEL_REASON_MAX_LENGTH = 500;
const LOSS_PREVIEW_LIMIT = 6;

const cancelProcessing = ref(false);
const cancelError = ref<string | null>(null);
const portalProcessing = ref(false);
const portalError = ref<string | null>(null);
const cancelOpen = ref(false);
const cancelAtPeriodEndChoice = ref(true);
const cancelReason = ref('');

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

const activeEntitlements = computed<EntitlementDto[]>(() =>
  props.entitlements.filter((entitlement) => entitlementState(entitlement) === 'active'),
);

const visibleLostEntitlements = computed<EntitlementDto[]>(() =>
  activeEntitlements.value.slice(0, LOSS_PREVIEW_LIMIT),
);

const extraLostEntitlementsCount = computed(() =>
  Math.max(0, activeEntitlements.value.length - LOSS_PREVIEW_LIMIT),
);

const currentPlanName = computed(() => {
  const key = subscription.value?.planKey;
  if (!key) {
    return t('billing.subscription.defaultName');
  }
  return props.plans.find((plan) => plan.planKey === key)?.name ?? key;
});

const willCancelAtPeriodEnd = computed(
  () => canCancelAtPeriodEnd.value && cancelAtPeriodEndChoice.value,
);

function providerLabel(id: BillingProviderId): string {
  const key = `billing.provider.${id}`;
  const label = t(key);
  return label === key ? id : label;
}

function statusLabel(status: SubscriptionStatusDto): string {
  return t(`billing.subscription.status.${status}`);
}

function paymentMethodLabel(kind: PaymentMethodKindDto): string {
  return t(PAYMENT_METHOD_KEYS[kind]);
}

function intervalLabel(interval: BillingIntervalDto): string {
  return t(`billing.interval.${interval}`);
}

function openCancelDialog(): void {
  cancelError.value = null;
  cancelReason.value = '';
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
    const trimmedReason = cancelReason.value.trim().slice(0, CANCEL_REASON_MAX_LENGTH);
    const body: Record<string, unknown> = {
      provider: current.provider,
      environment: current.environment,
      providerSubscriptionId: current.providerSubscriptionId,
      atPeriodEnd: canCancelAtPeriodEnd.value ? cancelAtPeriodEndChoice.value : false,
    };
    if (trimmedReason !== '') {
      body.reason = trimmedReason;
    }
    const response = await fetch('/billing/subscription/cancel', {
      method: 'POST',
      headers: csrfHeaders(),
      credentials: 'same-origin',
      body: JSON.stringify(body),
    });
    const payload: unknown = await response.json().catch(() => null);
    if (!response.ok) {
      cancelError.value = extractErrorMessage(payload, t('billing.subscription.cancelError'));
      return;
    }
    trackEvent('billing_subscription_canceled', {
      plan_key: current.planKey ?? 'unknown',
      has_reason: trimmedReason !== '',
    });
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
  return t(`billing.subscription.source.${source}`);
}

function entitlementStateLabel(state: 'revoked' | 'expired' | 'active'): string {
  if (state === 'revoked') {
    return t('billing.subscription.stateRevoked');
  }
  if (state === 'expired') {
    return t('billing.subscription.stateExpired');
  }
  return t('billing.subscription.stateActive');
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

      <BillingSubNav />

      <Card v-if="!subscription">
        <CardHeader>
          <CardTitle as="h2">{{ t('billing.rcd.subscriptionEmptyTitle') }}</CardTitle>
          <CardDescription>
            {{ t('billing.rcd.subscriptionEmptyDescription') }}
          </CardDescription>
        </CardHeader>
        <CardFooter class="flex-col items-start gap-2">
          <Link
            href="/billing/plans"
            class="inline-flex min-h-10 items-center justify-center gap-2 rounded-md bg-primary px-4 text-sm font-medium text-primary-foreground transition-colors hover:bg-primary/90 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
          >
            {{ t('billing.rcd.subscriptionEmptyCta') }}
            <ArrowRight class="size-4" aria-hidden="true" />
          </Link>
          <p class="flex items-center gap-1.5 text-xs text-muted-foreground">
            <Lock class="size-3.5 shrink-0" aria-hidden="true" />
            <span>{{ t('billing.rcd.subscriptionEmptyTrigger') }}</span>
          </p>
        </CardFooter>
      </Card>

      <Card v-else>
        <CardHeader>
          <div class="flex flex-wrap items-center gap-2">
            <CardTitle as="h2">{{ subscription.planKey ?? t('billing.subscription.defaultName') }}</CardTitle>
            <Badge :variant="STATUS_APPEARANCE[subscription.status].variant">
              <component
                :is="STATUS_APPEARANCE[subscription.status].icon"
                class="size-3.5 shrink-0"
                aria-hidden="true"
              />
              {{ statusLabel(subscription.status) }}
            </Badge>
            <Badge v-if="subscription.cancelAtPeriodEnd" variant="warning">
              <CalendarClock class="size-3.5 shrink-0" aria-hidden="true" />
              {{ t('billing.subscription.endsAtPeriodEnd') }}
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
              · {{ paymentMethodLabel(subscription.paymentMethodKind) }}
            </p>
          </div>

          <dl class="grid gap-3 text-sm sm:grid-cols-2">
            <div class="grid gap-0.5">
              <dt class="text-muted-foreground">{{ t('billing.subscription.startDate') }}</dt>
              <dd class="tabular-nums">
                {{ formatDate(subscription.currentPeriodStart) || '—' }}
              </dd>
            </div>
            <div class="grid gap-0.5">
              <dt class="text-muted-foreground">{{ t('billing.subscription.currentPeriodEnd') }}</dt>
              <dd class="tabular-nums">{{ formatDate(subscription.currentPeriodEnd) || '—' }}</dd>
            </div>
            <div class="grid gap-0.5">
              <dt class="text-muted-foreground">{{ t('billing.subscription.trialEnds') }}</dt>
              <dd class="tabular-nums">{{ formatDate(subscription.trialEndsAt) || '—' }}</dd>
            </div>
            <div class="grid gap-0.5">
              <dt class="text-muted-foreground">{{ t('billing.subscription.canceledAt') }}</dt>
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
            {{ t('billing.subscription.customerPortal') }}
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
            {{ t('billing.subscription.noSelfService') }}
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
          <CardTitle as="h2">{{ t('billing.subscription.entitlementsTitle') }}</CardTitle>
          <CardDescription>
            {{ t('billing.subscription.entitlementsDescription') }}
          </CardDescription>
        </CardHeader>

        <CardContent class="grid gap-3">
          <p v-if="props.entitlements.length === 0" class="text-sm text-muted-foreground">
            {{ t('common.empty') }}
          </p>

          <Table v-else :caption="t('billing.subscription.entitlementsCaption')">
            <thead>
              <tr>
                <th scope="col">{{ t('billing.subscription.colFeature') }}</th>
                <th scope="col">{{ t('billing.subscription.colSource') }}</th>
                <th scope="col">{{ t('billing.subscription.colGranted') }}</th>
                <th scope="col">{{ t('billing.subscription.colExpires') }}</th>
                <th scope="col">{{ t('billing.subscription.colRevoked') }}</th>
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
                      {{ entitlementStateLabel(entitlementState(entitlement)) }}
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
          <div class="grid gap-2 rounded-lg border border-warning/40 bg-warning/5 p-3.5">
            <p class="flex items-center gap-2 text-sm font-semibold text-foreground">
              <TriangleAlert class="size-4 shrink-0 text-warning" aria-hidden="true" />
              {{ t('billing.rcd.cancelLossTitle') }}
            </p>
            <p class="text-xs text-foreground/90 tabular-nums">
              {{
                subscription && subscription.currentPeriodEnd
                  ? t('billing.rcd.cancelLossSummaryWithDate', {
                      plan: currentPlanName,
                      date: formatDate(subscription.currentPeriodEnd),
                      count: activeEntitlements.length,
                    })
                  : t('billing.rcd.cancelLossSummaryNoDate', {
                      plan: currentPlanName,
                      count: activeEntitlements.length,
                    })
              }}
            </p>
            <ul v-if="visibleLostEntitlements.length > 0" class="flex flex-wrap gap-1.5">
              <li
                v-for="item in visibleLostEntitlements"
                :key="item.id"
                class="rounded-md border border-border bg-background px-2 py-0.5 font-mono text-xs text-foreground"
              >
                {{ item.featureKey }}
              </li>
              <li
                v-if="extraLostEntitlementsCount > 0"
                class="rounded-md border border-border bg-background px-2 py-0.5 text-xs text-muted-foreground tabular-nums"
              >
                {{ t('billing.rcd.cancelLossMoreCount', { count: extraLostEntitlementsCount }) }}
              </li>
            </ul>
            <p class="text-xs text-muted-foreground">
              {{
                willCancelAtPeriodEnd && subscription && subscription.currentPeriodEnd
                  ? t('billing.rcd.cancelLossPeriodEndNote', {
                      date: formatDate(subscription.currentPeriodEnd),
                    })
                  : t('billing.rcd.cancelLossImmediateNote')
              }}
            </p>
          </div>

          <div class="grid gap-2.5 rounded-lg border border-border bg-muted/40 p-3.5">
            <div class="grid gap-0.5">
              <p class="text-sm font-semibold text-foreground">
                {{ t('billing.rcd.cancelAlternativesTitle') }}
              </p>
              <p class="text-xs text-muted-foreground">
                {{ t('billing.rcd.cancelAlternativesDescription') }}
              </p>
            </div>
            <div class="flex flex-wrap gap-2">
              <Link
                href="/billing/plans"
                class="inline-flex min-h-10 items-center justify-center gap-1.5 rounded-md border border-input bg-background px-3 text-sm font-medium text-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
                @click="cancelOpen = false"
              >
                <Repeat class="size-3.5 shrink-0" aria-hidden="true" />
                {{ t('billing.rcd.cancelAlternativeSwitchPlan') }}
              </Link>
              <Link
                href="/chat?mode=support"
                class="inline-flex min-h-10 items-center justify-center gap-1.5 rounded-md border border-input bg-background px-3 text-sm font-medium text-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
                @click="cancelOpen = false"
              >
                <MessageSquare class="size-3.5 shrink-0" aria-hidden="true" />
                {{ t('billing.rcd.cancelAlternativeSupport') }}
              </Link>
            </div>
          </div>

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

          <div class="grid gap-1.5">
            <Label for="cancel-reason">{{ t('billing.rcd.cancelReasonLabel') }}</Label>
            <textarea
              id="cancel-reason"
              v-model="cancelReason"
              name="reason"
              rows="3"
              :maxlength="CANCEL_REASON_MAX_LENGTH"
              :placeholder="t('billing.rcd.cancelReasonPlaceholder')"
              class="flex min-h-20 w-full rounded-md border border-input bg-background px-3 py-2 text-base text-foreground shadow-sm transition-colors placeholder:text-muted-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background disabled:cursor-not-allowed disabled:opacity-50 md:text-sm"
            />
            <p class="text-end text-xs text-muted-foreground tabular-nums">
              {{
                t('billing.rcd.cancelReasonCount', {
                  count: cancelReason.length,
                  max: CANCEL_REASON_MAX_LENGTH,
                })
              }}
            </p>
          </div>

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
