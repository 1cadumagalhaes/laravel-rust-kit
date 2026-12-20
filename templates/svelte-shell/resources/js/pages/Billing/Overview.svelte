<script lang="ts">
  import { Link } from '@inertiajs/svelte';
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
  } from '@lucide/svelte';
  import type { LucideIcon } from '@lucide/svelte';
  import Alert from '@/components/ui/Alert.svelte';
  import AlertDescription from '@/components/ui/AlertDescription.svelte';
  import Badge from '@/components/ui/Badge.svelte';
  import Card from '@/components/ui/Card.svelte';
  import CardContent from '@/components/ui/CardContent.svelte';
  import CardDescription from '@/components/ui/CardDescription.svelte';
  import CardHeader from '@/components/ui/CardHeader.svelte';
  import CardTitle from '@/components/ui/CardTitle.svelte';
  import AppLayout from '@/layouts/AppLayout.svelte';
  import { useI18n } from '@/lib/i18n.svelte';
  import type {
    BillingOverviewPageProps,
    BillingProviderId,
    ProviderCapabilities,
    SubscriptionDto,
    SubscriptionStatusDto,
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
    icon: LucideIcon;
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

  const PROVIDER_LABELS: Record<BillingProviderId, string> = {
    stripe: 'Stripe',
    polar: 'Polar.sh',
    abacate_pay: 'AbacatePay',
    woovi: 'Woovi',
  };

  const TAX_ID_POLICY_LABELS: Record<TaxIdPolicy, string> = {
    required: 'Tax ID required',
    optional: 'Tax ID optional',
    prohibited: 'Tax ID not accepted',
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
    payments,
    entitlements,
    providers,
    merchantCountry,
    defaultEnvironment,
  }: BillingOverviewPageProps = $props();

  const i18n = useI18n();
  const t = i18n.t;
  const formatMoney = i18n.formatMoney;

  function providerLabel(id: BillingProviderId): string {
    return PROVIDER_LABELS[id] ?? id;
  }

  const activePlansCount = $derived(plans.filter((plan) => plan.active).length);
  const activeEntitlementsCount = $derived(
    entitlements.filter((entitlement) => entitlement.active).length,
  );
  const primarySubscription = $derived<SubscriptionDto | null>(
    subscriptions.find((sub) => ACTIVE_SUBSCRIPTION_STATUSES.has(sub.status)) ??
      subscriptions[0] ??
      null,
  );
</script>

<svelte:head>
  <title>{t('billing.overview.title')}</title>
</svelte:head>

<AppLayout>
  <div class="flex flex-col gap-6">
    <header class="flex flex-col gap-3 sm:flex-row sm:items-start sm:justify-between">
      <div class="grid gap-1">
        <h1 class="text-2xl font-semibold tracking-tight">{t('billing.overview.title')}</h1>
        <p class="text-sm text-muted-foreground">{t('billing.overview.description')}</p>
      </div>
      <div class="flex flex-wrap items-center gap-2">
        <Badge variant="outline">
          <Building2 class="size-3.5 shrink-0" aria-hidden="true" />
          {merchantCountry}
        </Badge>
        <Badge variant="secondary">{defaultEnvironment}</Badge>
      </div>
    </header>

    {#if providers.length === 0}
      <div role="status">
        <Alert variant="warning">
          <CircleAlert class="mt-0.5 size-5 shrink-0 text-warning" aria-hidden="true" />
          <AlertDescription class="text-foreground/90">
            No billing provider is configured for this application.
          </AlertDescription>
        </Alert>
      </div>
    {/if}

    <section class="grid gap-4 sm:grid-cols-2 lg:grid-cols-4" aria-label="Billing summary">
      <Card>
        <CardHeader>
          <CardDescription>{t('nav.plans')}</CardDescription>
          <CardTitle as="h2" class="text-2xl tabular-nums">{activePlansCount}</CardTitle>
        </CardHeader>
        <CardContent>
          <Link
            href="/billing/plans"
            class="text-sm font-medium text-primary underline-offset-4 hover:underline"
          >
            View plans
          </Link>
        </CardContent>
      </Card>

      <Card>
        <CardHeader>
          <CardDescription>{t('nav.subscription')}</CardDescription>
          <CardTitle as="h2" class="text-2xl tabular-nums">
            {primarySubscription ? primarySubscription.status : 'None'}
          </CardTitle>
        </CardHeader>
        <CardContent>
          {#if primarySubscription}
            <p class="mb-1 text-sm text-muted-foreground tabular-nums">
              {formatMoney(primarySubscription.amount)}
            </p>
          {/if}
          <Link
            href="/billing/subscription"
            class="text-sm font-medium text-primary underline-offset-4 hover:underline"
          >
            Manage subscription
          </Link>
        </CardContent>
      </Card>

      <Card>
        <CardHeader>
          <CardDescription>Active entitlements</CardDescription>
          <CardTitle as="h2" class="text-2xl tabular-nums">
            {activeEntitlementsCount}
          </CardTitle>
        </CardHeader>
        <CardContent>
          <Link
            href="/billing/subscription"
            class="text-sm font-medium text-primary underline-offset-4 hover:underline"
          >
            Inspect entitlements
          </Link>
        </CardContent>
      </Card>

      <Card>
        <CardHeader>
          <CardDescription>{t('nav.payments')}</CardDescription>
          <CardTitle as="h2" class="text-2xl tabular-nums">{payments.length}</CardTitle>
        </CardHeader>
        <CardContent>
          <Link
            href="/billing/payments"
            class="text-sm font-medium text-primary underline-offset-4 hover:underline"
          >
            View payments
          </Link>
        </CardContent>
      </Card>
    </section>

    {#if providers.length > 0}
      <Card>
        <CardHeader>
          <CardTitle as="h2">Configured providers</CardTitle>
          <CardDescription>
            Capabilities reported by active billing adapters in this deployment.
          </CardDescription>
        </CardHeader>
        <CardContent class="grid gap-4">
          {#each providers as entry (`${entry.provider}:${entry.environment}`)}
            <div class="grid gap-3 rounded-lg border border-border p-4">
              <div class="flex flex-wrap items-center gap-2">
                <h3 class="font-semibold text-foreground">{providerLabel(entry.provider)}</h3>
                <Badge variant="secondary">{entry.environment}</Badge>
                {#if entry.capabilities.isMerchantOfRecord}
                  <Badge variant="info">
                    <Building2 class="size-3.5 shrink-0" aria-hidden="true" />
                    {t('billing.provider.merchantOfRecord')}
                  </Badge>
                {/if}
                <Badge variant="outline">
                  <ShieldCheck class="size-3.5 shrink-0" aria-hidden="true" />
                  {TAX_ID_POLICY_LABELS[entry.pixTaxIdPolicy]}
                </Badge>
              </div>
              {#if entry.provider === 'polar' && entry.capabilities.isMerchantOfRecord}
                <p class="text-xs text-muted-foreground">
                  {t('billing.provider.polarBrazilNote')}
                </p>
              {/if}
              <ul class="flex flex-wrap gap-2">
                {#each CAPABILITY_FLAGS as flag (flag.flag)}
                  <li>
                    <Badge variant={entry.capabilities[flag.flag] ? 'success' : 'outline'}>
                      {#if entry.capabilities[flag.flag]}
                        <CheckCircle2 class="size-3.5 shrink-0" aria-hidden="true" />
                      {:else}
                        <MinusCircle class="size-3.5 shrink-0" aria-hidden="true" />
                      {/if}
                      <flag.icon class="size-3.5 shrink-0" aria-hidden="true" />
                      <span>
                        {entry.capabilities[flag.flag]
                          ? ''
                          : `${t('billing.capability.noPrefix')} `}{t(flag.labelKey)}
                      </span>
                    </Badge>
                  </li>
                {/each}
              </ul>
            </div>
          {/each}
        </CardContent>
      </Card>
    {:else}
      <Card>
        <CardContent class="flex flex-col items-center gap-2 px-6 py-10 text-center">
          <ReceiptText class="size-6 text-muted-foreground" aria-hidden="true" />
          <p class="text-sm font-medium">No payment adapters active</p>
        </CardContent>
      </Card>
    {/if}
  </div>
</AppLayout>
