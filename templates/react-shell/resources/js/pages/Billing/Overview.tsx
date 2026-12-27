import { Head, Link } from '@inertiajs/react';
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
} from 'lucide-react';
import type { LucideIcon } from 'lucide-react';
import {
  Alert,
  AlertDescription,
  Badge,
  Card,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
} from '@/components/ui';
import { BillingSubNav } from '@/components/billing/BillingSubNav';
import AppLayout from '@/layouts/AppLayout';
import { useI18n } from '@/hooks/useI18n';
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
  icon: LucideIcon;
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

const ACTIVE_SUBSCRIPTION_STATUSES = new Set<string>([
  'active',
  'trialing',
  'past_due',
  'awaiting_mandate',
  'paused',
]);

export function BillingOverview(props: BillingOverviewPageProps) {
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

  const activePlansCount = props.plans.filter((plan) => plan.active).length;
  const activeEntitlementsCount = props.entitlements.filter(
    (entitlement) => entitlement.active,
  ).length;
  const primarySubscription: SubscriptionDto | null =
    props.subscriptions.find((sub) => ACTIVE_SUBSCRIPTION_STATUSES.has(sub.status)) ??
    props.subscriptions[0] ??
    null;

  return (
    <AppLayout>
      <Head title={t('billing.overview.title')} />

      <div className="flex flex-col gap-6">
        <header className="flex flex-col gap-3 sm:flex-row sm:items-start sm:justify-between">
          <div className="grid gap-1">
            <h1 className="text-2xl font-semibold tracking-tight">
              {t('billing.overview.title')}
            </h1>
            <p className="text-sm text-muted-foreground">{t('billing.overview.description')}</p>
          </div>
          <div className="flex flex-wrap items-center gap-2">
            <Badge variant="outline">
              <Building2 className="size-3.5 shrink-0" aria-hidden="true" />
              {props.merchantCountry}
            </Badge>
            <Badge variant="secondary">{props.defaultEnvironment}</Badge>
          </div>
        </header>

        <BillingSubNav />

        {props.providers.length === 0 ? (
          <Alert variant="warning" role="status">
            <CircleAlert className="mt-0.5 size-5 shrink-0 text-warning" aria-hidden="true" />
            <AlertDescription className="text-foreground/90">
              {t('billing.overview.noProvider')}
            </AlertDescription>
          </Alert>
        ) : null}

        <section
          className="grid gap-4 sm:grid-cols-2 lg:grid-cols-4"
          aria-label={t('billing.overview.summaryAria')}
        >
          <Card>
            <CardHeader>
              <CardDescription>{t('nav.plans')}</CardDescription>
              <CardTitle as="h2" className="text-2xl tabular-nums">
                {activePlansCount}
              </CardTitle>
            </CardHeader>
            <CardContent>
              <Link
                href="/billing/plans"
                className="inline-flex min-h-10 items-center rounded-sm text-sm font-medium text-primary underline-offset-4 hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
              >
                {t('billing.overview.viewPlans')}
              </Link>
            </CardContent>
          </Card>

          <Card>
            <CardHeader>
              <CardDescription>{t('nav.subscription')}</CardDescription>
              <CardTitle as="h2" className="text-2xl tabular-nums">
                {primarySubscription
                  ? subscriptionStatusLabel(primarySubscription.status)
                  : t('billing.common.none')}
              </CardTitle>
            </CardHeader>
            <CardContent>
              {primarySubscription ? (
                <p className="mb-1 text-sm text-muted-foreground tabular-nums">
                  {formatMoney(primarySubscription.amount)}
                </p>
              ) : null}
              <Link
                href="/billing/subscription"
                className="inline-flex min-h-10 items-center rounded-sm text-sm font-medium text-primary underline-offset-4 hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
              >
                {t('billing.overview.manageSubscription')}
              </Link>
            </CardContent>
          </Card>

          <Card>
            <CardHeader>
              <CardDescription>{t('billing.overview.activeEntitlements')}</CardDescription>
              <CardTitle as="h2" className="text-2xl tabular-nums">
                {activeEntitlementsCount}
              </CardTitle>
            </CardHeader>
            <CardContent>
              <Link
                href="/billing/subscription"
                className="inline-flex min-h-10 items-center rounded-sm text-sm font-medium text-primary underline-offset-4 hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
              >
                {t('billing.overview.inspectEntitlements')}
              </Link>
            </CardContent>
          </Card>

          <Card>
            <CardHeader>
              <CardDescription>{t('nav.payments')}</CardDescription>
              <CardTitle as="h2" className="text-2xl tabular-nums">
                {props.payments.length}
              </CardTitle>
            </CardHeader>
            <CardContent>
              <Link
                href="/billing/payments"
                className="inline-flex min-h-10 items-center rounded-sm text-sm font-medium text-primary underline-offset-4 hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
              >
                {t('billing.overview.viewPayments')}
              </Link>
            </CardContent>
          </Card>
        </section>

        {props.providers.length > 0 ? (
          <Card>
            <CardHeader>
              <CardTitle as="h2">{t('billing.overview.configuredProviders')}</CardTitle>
              <CardDescription>
                {t('billing.overview.configuredProvidersDescription')}
              </CardDescription>
            </CardHeader>
            <CardContent className="grid gap-4">
              {props.providers.map((entry) => (
                <div
                  key={`${entry.provider}:${entry.environment}`}
                  className="grid gap-3 rounded-lg border border-border p-4"
                >
                  <div className="flex flex-wrap items-center gap-2">
                    <h3 className="font-semibold text-foreground">
                      {providerLabel(entry.provider)}
                    </h3>
                    <Badge variant="secondary">{entry.environment}</Badge>
                    {entry.capabilities.isMerchantOfRecord ? (
                      <Badge variant="info">
                        <Building2 className="size-3.5 shrink-0" aria-hidden="true" />
                        {t('billing.provider.merchantOfRecord')}
                      </Badge>
                    ) : null}
                    <Badge variant="outline">
                      <ShieldCheck className="size-3.5 shrink-0" aria-hidden="true" />
                      {taxIdPolicyLabel(entry.pixTaxIdPolicy)}
                    </Badge>
                  </div>
                  {entry.provider === 'polar' && entry.capabilities.isMerchantOfRecord ? (
                    <p className="text-xs text-muted-foreground">
                      {t('billing.provider.polarBrazilNote')}
                    </p>
                  ) : null}
                  <ul className="flex flex-wrap gap-2">
                    {CAPABILITY_FLAGS.map((flag) => {
                      const supported = entry.capabilities[flag.flag];
                      const FlagIcon = flag.icon;
                      return (
                        <li key={flag.flag}>
                          <Badge variant={supported ? 'success' : 'outline'}>
                            {supported ? (
                              <CheckCircle2 className="size-3.5 shrink-0" aria-hidden="true" />
                            ) : (
                              <MinusCircle className="size-3.5 shrink-0" aria-hidden="true" />
                            )}
                            <FlagIcon className="size-3.5 shrink-0" aria-hidden="true" />
                            <span>
                              {supported ? '' : `${t('billing.capability.noPrefix')} `}
                              {t(flag.labelKey)}
                            </span>
                          </Badge>
                        </li>
                      );
                    })}
                  </ul>
                </div>
              ))}
            </CardContent>
          </Card>
        ) : (
          <Card>
            <CardContent className="flex flex-col items-center gap-2 px-6 py-10 text-center">
              <ReceiptText className="size-6 text-muted-foreground" aria-hidden="true" />
              <p className="text-sm font-medium">{t('billing.overview.noAdaptersActive')}</p>
            </CardContent>
          </Card>
        )}
      </div>
    </AppLayout>
  );
}

export default BillingOverview;
