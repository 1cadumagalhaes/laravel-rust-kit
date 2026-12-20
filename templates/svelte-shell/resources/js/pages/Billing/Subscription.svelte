<script lang="ts">
  import { Link, router } from '@inertiajs/svelte';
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
  import Table from '@/components/ui/Table.svelte';
  import AppLayout from '@/layouts/AppLayout.svelte';
  import { useI18n } from '@/lib/i18n.svelte';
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

  type BadgeVariant =
    | 'default'
    | 'secondary'
    | 'destructive'
    | 'outline'
    | 'success'
    | 'warning'
    | 'info';

  interface StatusAppearance {
    icon: LucideIcon;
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

  interface EntitlementRow {
    entitlement: EntitlementDto;
    active: boolean;
    label: string;
    icon: LucideIcon;
  }

  let { subscriptions, providers, entitlements }: BillingOverviewPageProps = $props();

  const i18n = useI18n();
  const t = i18n.t;
  const formatDate = i18n.formatDate;
  const formatMoney = i18n.formatMoney;

  let cancelProcessing = $state(false);
  let cancelError = $state<string | null>(null);
  let portalProcessing = $state(false);
  let portalError = $state<string | null>(null);
  let cancelOpen = $state(false);
  let cancelAtPeriodEndChoice = $state(true);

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

  const subscription = $derived<SubscriptionDto | null>(
    subscriptions.find((sub) => ACTIVE_SUBSCRIPTION_STATUSES.has(sub.status)) ??
      subscriptions[0] ??
      null,
  );

  const subscriptionAppearance = $derived<StatusAppearance>(
    subscription ? STATUS_APPEARANCE[subscription.status] : STATUS_APPEARANCE.incomplete,
  );

  const providerCapabilities = $derived.by<ProviderCapabilities | null>(() => {
    const current = subscription;
    if (!current) {
      return null;
    }
    return (
      providers.find(
        (entry) =>
          entry.provider === current.provider && entry.environment === current.environment,
      )?.capabilities ?? null
    );
  });

  const hasCustomerPortal = $derived(Boolean(providerCapabilities?.customerPortal));
  const canCancelAtPeriodEnd = $derived(Boolean(providerCapabilities?.cancelAtPeriodEnd));
  const canCancel = $derived(
    subscription !== null &&
      ACTIVE_SUBSCRIPTION_STATUSES.has(subscription.status) &&
      !subscription.cancelAtPeriodEnd,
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
    cancelError = null;
    cancelAtPeriodEndChoice = canCancelAtPeriodEnd;
    cancelOpen = true;
  }

  async function confirmCancel(): Promise<void> {
    const current = subscription;
    if (!current || cancelProcessing) {
      return;
    }
    cancelError = null;
    cancelProcessing = true;
    try {
      const response = await fetch('/billing/subscription/cancel', {
        method: 'POST',
        headers: csrfHeaders(),
        credentials: 'same-origin',
        body: JSON.stringify({
          provider: current.provider,
          environment: current.environment,
          providerSubscriptionId: current.providerSubscriptionId,
          atPeriodEnd: canCancelAtPeriodEnd ? cancelAtPeriodEndChoice : false,
        }),
      });
      const payload: unknown = await response.json().catch(() => null);
      if (!response.ok) {
        cancelError = extractErrorMessage(payload, t('billing.subscription.cancelError'));
        return;
      }
      cancelOpen = false;
      router.reload();
    } catch {
      cancelError = t('billing.subscription.cancelError');
    } finally {
      cancelProcessing = false;
    }
  }

  async function openCustomerPortal(): Promise<void> {
    const current = subscription;
    if (!current || portalProcessing) {
      return;
    }
    portalError = null;
    portalProcessing = true;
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
        portalError = extractErrorMessage(payload, t('billing.subscription.portalError'));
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
        portalError = t('billing.subscription.portalError');
        return;
      }
      window.location.assign(targetUrl);
    } catch {
      portalError = t('billing.subscription.portalError');
    } finally {
      portalProcessing = false;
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

  const entitlementRows = $derived<EntitlementRow[]>(
    entitlements.map((entitlement) => {
      const state = entitlementState(entitlement);
      return {
        entitlement,
        active: state === 'active',
        label: entitlementStateLabel(state),
        icon: state === 'active' ? CircleCheck : Ban,
      };
    }),
  );
</script>

<svelte:head>
  <title>{t('billing.subscription.title')}</title>
</svelte:head>

<AppLayout>
  <div class="flex flex-col gap-6">
    <header class="flex flex-col gap-3 sm:flex-row sm:items-start sm:justify-between">
      <div class="grid gap-1">
        <h1 class="text-2xl font-semibold tracking-tight">
          {t('billing.subscription.title')}
        </h1>
        <p class="text-sm text-muted-foreground">{t('billing.subscription.description')}</p>
      </div>

      <Link
        href="/billing/plans"
        class="inline-flex min-h-10 items-center justify-center gap-2 rounded-md border border-input bg-background px-4 text-sm font-medium text-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
      >
        <CreditCard class="size-4" aria-hidden="true" />
        {t('nav.plans')}
      </Link>
    </header>

    {#if !subscription}
      <Card>
        <CardHeader>
          <CardTitle as="h2">{t('billing.subscription.noActiveTitle')}</CardTitle>
          <CardDescription>
            {t('billing.subscription.noActiveDescription')}
          </CardDescription>
        </CardHeader>
        <CardFooter>
          <Link
            href="/billing/plans"
            class="inline-flex min-h-10 items-center justify-center gap-2 rounded-md bg-primary px-4 text-sm font-medium text-primary-foreground transition-colors hover:bg-primary/90 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
          >
            {t('nav.plans')}
          </Link>
        </CardFooter>
      </Card>
    {:else}
      <Card>
        <CardHeader>
          <div class="flex flex-wrap items-center gap-2">
            <CardTitle as="h2">
              {subscription.planKey ?? t('billing.subscription.defaultName')}
            </CardTitle>
            <Badge variant={subscriptionAppearance.variant}>
              <subscriptionAppearance.icon class="size-3.5 shrink-0" aria-hidden="true" />
              {statusLabel(subscription.status)}
            </Badge>
            {#if subscription.cancelAtPeriodEnd}
              <Badge variant="warning">
                <CalendarClock class="size-3.5 shrink-0" aria-hidden="true" />
                {t('billing.subscription.endsAtPeriodEnd')}
              </Badge>
            {/if}
          </div>
          <CardDescription>
            {providerLabel(subscription.provider)} · {subscription.environment}
          </CardDescription>
        </CardHeader>

        <CardContent class="grid gap-6">
          <div class="flex flex-wrap items-baseline gap-2">
            <p class="text-2xl font-semibold tabular-nums">{formatMoney(subscription.amount)}</p>
            <p class="text-sm text-muted-foreground">{intervalLabel(subscription.interval)}</p>
            <p class="text-sm text-muted-foreground">
              · {paymentMethodLabel(subscription.paymentMethodKind)}
            </p>
          </div>

          <dl class="grid gap-3 text-sm sm:grid-cols-2">
            <div class="grid gap-0.5">
              <dt class="text-muted-foreground">{t('billing.subscription.startDate')}</dt>
              <dd class="tabular-nums">
                {formatDate(subscription.currentPeriodStart) || '—'}
              </dd>
            </div>
            <div class="grid gap-0.5">
              <dt class="text-muted-foreground">{t('billing.subscription.currentPeriodEnd')}</dt>
              <dd class="tabular-nums">{formatDate(subscription.currentPeriodEnd) || '—'}</dd>
            </div>
            <div class="grid gap-0.5">
              <dt class="text-muted-foreground">{t('billing.subscription.trialEnds')}</dt>
              <dd class="tabular-nums">{formatDate(subscription.trialEndsAt) || '—'}</dd>
            </div>
            <div class="grid gap-0.5">
              <dt class="text-muted-foreground">{t('billing.subscription.canceledAt')}</dt>
              <dd class="tabular-nums">{formatDate(subscription.canceledAt) || '—'}</dd>
            </div>
          </dl>
        </CardContent>

        <CardFooter>
          {#if hasCustomerPortal}
            <Button
              variant="outline"
              disabled={portalProcessing}
              onclick={() => {
                void openCustomerPortal();
              }}
            >
              <ExternalLink class="size-4" aria-hidden="true" />
              {t('billing.subscription.customerPortal')}
            </Button>
          {/if}

          {#if canCancel}
            <Button variant="destructive" disabled={cancelProcessing} onclick={openCancelDialog}>
              {canCancelAtPeriodEnd
                ? t('billing.subscription.cancelAction')
                : t('billing.subscription.cancelImmediatelyAction')}
            </Button>
          {/if}

          {#if !hasCustomerPortal && !canCancel}
            <p class="text-sm text-muted-foreground">
              {t('billing.subscription.noSelfService')}
            </p>
          {/if}
          {#if portalError}
            <p class="text-sm font-medium text-destructive" role="alert">
              {portalError}
            </p>
          {/if}
        </CardFooter>
      </Card>
    {/if}

    <Card>
      <CardHeader>
        <CardTitle as="h2">{t('billing.subscription.entitlementsTitle')}</CardTitle>
        <CardDescription>
          {t('billing.subscription.entitlementsDescription')}
        </CardDescription>
      </CardHeader>

      <CardContent class="grid gap-3">
        {#if entitlements.length === 0}
          <p class="text-sm text-muted-foreground">
            {t('common.empty')}
          </p>
        {:else}
          <Table caption={t('billing.subscription.entitlementsCaption')}>
            <thead>
              <tr>
                <th scope="col">{t('billing.subscription.colFeature')}</th>
                <th scope="col">{t('billing.subscription.colSource')}</th>
                <th scope="col">{t('billing.subscription.colGranted')}</th>
                <th scope="col">{t('billing.subscription.colExpires')}</th>
                <th scope="col">{t('billing.subscription.colRevoked')}</th>
              </tr>
            </thead>
            <tbody>
              {#each entitlementRows as row (row.entitlement.id)}
                <tr>
                  <td class="font-medium">
                    <span class="flex flex-wrap items-center gap-2">
                      <span class="font-mono">{row.entitlement.featureKey}</span>
                      <Badge variant={row.active ? 'success' : 'outline'}>
                        <row.icon class="size-3.5 shrink-0" aria-hidden="true" />
                        {row.label}
                      </Badge>
                    </span>
                  </td>
                  <td>{entitlementSourceLabel(row.entitlement.sourceType)}</td>
                  <td class="whitespace-nowrap tabular-nums">
                    {formatDate(row.entitlement.grantedAt) || '—'}
                  </td>
                  <td class="whitespace-nowrap tabular-nums">
                    {formatDate(row.entitlement.expiresAt) || '—'}
                  </td>
                  <td class="whitespace-nowrap tabular-nums">
                    {formatDate(row.entitlement.revokedAt) || '—'}
                  </td>
                </tr>
              {/each}
            </tbody>
          </Table>
        {/if}
      </CardContent>
    </Card>

    <Dialog
      bind:open={cancelOpen}
      title={canCancelAtPeriodEnd && cancelAtPeriodEndChoice
        ? t('billing.subscription.cancelDialogTitle')
        : t('billing.subscription.cancelImmediateTitle')}
      description={canCancelAtPeriodEnd && cancelAtPeriodEndChoice
        ? t('billing.subscription.cancelPeriodEndDescription')
        : t('billing.subscription.cancelImmediateDescription')}
      closeLabel={t('app.close')}
    >
      <div class="grid gap-4">
        {#if canCancelAtPeriodEnd}
          <fieldset class="grid gap-2">
            <legend class="text-sm font-medium text-foreground">
              {t('billing.subscription.cancelTimingLegend')}
            </legend>
            <label
              class="flex cursor-pointer items-start gap-2.5 rounded-lg border border-border p-3 text-sm"
            >
              <input
                type="radio"
                name="cancel_timing"
                value={true}
                bind:group={cancelAtPeriodEndChoice}
                class="mt-0.5 size-4 accent-primary"
              />
              <span class="grid gap-0.5">
                <span class="font-medium text-foreground">
                  {t('billing.subscription.cancelAtPeriodEndOption')}
                </span>
                <span class="text-xs text-muted-foreground">
                  {#if subscription && subscription.currentPeriodEnd}
                    {t('billing.subscription.accessContinuesUntil', {
                      date: formatDate(subscription.currentPeriodEnd),
                    })}
                  {:else}
                    {t('billing.subscription.cancelPeriodEndDescription')}
                  {/if}
                </span>
              </span>
            </label>
            <label
              class="flex cursor-pointer items-start gap-2.5 rounded-lg border border-border p-3 text-sm"
            >
              <input
                type="radio"
                name="cancel_timing"
                value={false}
                bind:group={cancelAtPeriodEndChoice}
                class="mt-0.5 size-4 accent-destructive"
              />
              <span class="grid gap-0.5">
                <span class="font-medium text-foreground">
                  {t('billing.subscription.cancelImmediatelyOption')}
                </span>
                <span class="text-xs text-muted-foreground">
                  {t('billing.subscription.cancelImmediateDescription')}
                </span>
              </span>
            </label>
          </fieldset>
        {/if}

        {#if !canCancelAtPeriodEnd || !cancelAtPeriodEndChoice}
          <div role="alert">
            <Alert variant="warning">
              <TriangleAlert class="mt-0.5 size-4 shrink-0 text-warning" aria-hidden="true" />
              <AlertDescription>
                {t('billing.subscription.cancelImmediateWarning')}
              </AlertDescription>
            </Alert>
          </div>
        {/if}

        {#if cancelError}
          <p class="text-sm font-medium text-destructive" role="alert">
            {cancelError}
          </p>
        {/if}
      </div>
      {#snippet footer()}
        <Button
          variant="outline"
          onclick={() => {
            cancelOpen = false;
          }}
        >
          {t('common.cancel')}
        </Button>
        <Button
          variant="destructive"
          disabled={cancelProcessing}
          onclick={() => {
            void confirmCancel();
          }}
        >
          {canCancelAtPeriodEnd && cancelAtPeriodEndChoice
            ? t('billing.subscription.cancelAction')
            : t('billing.subscription.cancelImmediatelyAction')}
        </Button>
      {/snippet}
    </Dialog>
  </div>
</AppLayout>
