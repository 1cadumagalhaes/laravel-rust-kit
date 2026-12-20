import { useState } from 'react';
import { Head, Link, router } from '@inertiajs/react';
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
} from 'lucide-react';
import type { LucideIcon } from 'lucide-react';
import {
  Alert,
  AlertDescription,
  Badge,
  Button,
  Card,
  CardContent,
  CardDescription,
  CardFooter,
  CardHeader,
  CardTitle,
  Dialog,
  Table,
} from '@/components/ui';
import AppLayout from '@/layouts/AppLayout';
import { useI18n } from '@/hooks/useI18n';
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

const ACTIVE_SUBSCRIPTION_STATUSES = new Set<string>([
  'active',
  'trialing',
  'past_due',
  'awaiting_mandate',
  'paused',
]);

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

function readUrlFromPayload(payload: unknown): string {
  if (
    typeof payload === 'object' &&
    payload !== null &&
    typeof (payload as { url?: unknown }).url === 'string'
  ) {
    return (payload as { url: string }).url.trim();
  }
  return '';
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

export function BillingSubscription(props: BillingOverviewPageProps) {
  const { t, formatDate, formatMoney } = useI18n();

  function entitlementStateLabel(state: 'revoked' | 'expired' | 'active'): string {
    if (state === 'revoked') {
      return t('billing.subscription.stateRevoked');
    }
    if (state === 'expired') {
      return t('billing.subscription.stateExpired');
    }
    return t('billing.subscription.stateActive');
  }

  const [cancelProcessing, setCancelProcessing] = useState(false);
  const [cancelError, setCancelError] = useState<string | null>(null);
  const [portalProcessing, setPortalProcessing] = useState(false);
  const [portalError, setPortalError] = useState<string | null>(null);
  const [cancelOpen, setCancelOpen] = useState(false);
  const [cancelAtPeriodEndChoice, setCancelAtPeriodEndChoice] = useState(true);

  const subscription: SubscriptionDto | null =
    props.subscriptions.find((sub) => ACTIVE_SUBSCRIPTION_STATUSES.has(sub.status)) ??
    props.subscriptions[0] ??
    null;

  const providerCapabilities: ProviderCapabilities | null = subscription
    ? (props.providers.find(
        (entry) =>
          entry.provider === subscription.provider &&
          entry.environment === subscription.environment,
      )?.capabilities ?? null)
    : null;

  const hasCustomerPortal = Boolean(providerCapabilities?.customerPortal);
  const canCancelAtPeriodEnd = Boolean(providerCapabilities?.cancelAtPeriodEnd);
  const canCancel =
    subscription !== null &&
    ACTIVE_SUBSCRIPTION_STATUSES.has(subscription.status) &&
    !subscription.cancelAtPeriodEnd;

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

  function entitlementSourceLabel(source: EntitlementSourceTypeDto): string {
    return t(`billing.subscription.source.${source}`);
  }

  function openCancelDialog(): void {
    setCancelError(null);
    setCancelAtPeriodEndChoice(canCancelAtPeriodEnd);
    setCancelOpen(true);
  }

  async function confirmCancel(): Promise<void> {
    const current = subscription;
    if (!current || cancelProcessing) {
      return;
    }
    setCancelError(null);
    setCancelProcessing(true);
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
        setCancelError(extractErrorMessage(payload, t('billing.subscription.cancelError')));
        return;
      }
      setCancelOpen(false);
      router.reload();
    } catch {
      setCancelError(t('billing.subscription.cancelError'));
    } finally {
      setCancelProcessing(false);
    }
  }

  async function openCustomerPortal(): Promise<void> {
    const current = subscription;
    if (!current || portalProcessing) {
      return;
    }
    setPortalError(null);
    setPortalProcessing(true);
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
        setPortalError(extractErrorMessage(payload, t('billing.subscription.portalError')));
        return;
      }
      const targetUrl = safeRedirectUrl(readUrlFromPayload(payload));
      if (!targetUrl) {
        setPortalError(t('billing.subscription.portalError'));
        return;
      }
      window.location.assign(targetUrl);
    } catch {
      setPortalError(t('billing.subscription.portalError'));
    } finally {
      setPortalProcessing(false);
    }
  }

  const statusAppearance = subscription ? STATUS_APPEARANCE[subscription.status] : null;
  const StatusIcon = statusAppearance?.icon ?? CircleDashed;

  const cancelAtPeriodEndSelected = canCancelAtPeriodEnd && cancelAtPeriodEndChoice;

  return (
    <AppLayout>
      <Head title={t('billing.subscription.title')} />

      <div className="flex flex-col gap-6">
        <header className="flex flex-col gap-3 sm:flex-row sm:items-start sm:justify-between">
          <div className="grid gap-1">
            <h1 className="text-2xl font-semibold tracking-tight">
              {t('billing.subscription.title')}
            </h1>
            <p className="text-sm text-muted-foreground">
              {t('billing.subscription.description')}
            </p>
          </div>

          <Link
            href="/billing/plans"
            className="inline-flex min-h-10 items-center justify-center gap-2 rounded-md border border-input bg-background px-4 text-sm font-medium text-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
          >
            <CreditCard className="size-4" aria-hidden="true" />
            {t('nav.plans')}
          </Link>
        </header>

        {!subscription ? (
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
                className="inline-flex min-h-10 items-center justify-center gap-2 rounded-md bg-primary px-4 text-sm font-medium text-primary-foreground transition-colors hover:bg-primary/90 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
              >
                {t('nav.plans')}
              </Link>
            </CardFooter>
          </Card>
        ) : (
          <Card>
            <CardHeader>
              <div className="flex flex-wrap items-center gap-2">
                <CardTitle as="h2">
                  {subscription.planKey ?? t('billing.subscription.defaultName')}
                </CardTitle>
                <Badge variant={statusAppearance?.variant ?? 'outline'}>
                  <StatusIcon className="size-3.5 shrink-0" aria-hidden="true" />
                  {statusLabel(subscription.status)}
                </Badge>
                {subscription.cancelAtPeriodEnd ? (
                  <Badge variant="warning">
                    <CalendarClock className="size-3.5 shrink-0" aria-hidden="true" />
                    {t('billing.subscription.endsAtPeriodEnd')}
                  </Badge>
                ) : null}
              </div>
              <CardDescription>
                {`${providerLabel(subscription.provider)} · ${subscription.environment}`}
              </CardDescription>
            </CardHeader>

            <CardContent className="grid gap-6">
              <div className="flex flex-wrap items-baseline gap-2">
                <p className="text-2xl font-semibold tabular-nums">
                  {formatMoney(subscription.amount)}
                </p>
                <p className="text-sm text-muted-foreground">
                  {intervalLabel(subscription.interval)}
                </p>
                <p className="text-sm text-muted-foreground">
                  {`· ${paymentMethodLabel(subscription.paymentMethodKind)}`}
                </p>
              </div>

              <dl className="grid gap-3 text-sm sm:grid-cols-2">
                <div className="grid gap-0.5">
                  <dt className="text-muted-foreground">
                    {t('billing.subscription.startDate')}
                  </dt>
                  <dd className="tabular-nums">
                    {formatDate(subscription.currentPeriodStart) || '—'}
                  </dd>
                </div>
                <div className="grid gap-0.5">
                  <dt className="text-muted-foreground">
                    {t('billing.subscription.currentPeriodEnd')}
                  </dt>
                  <dd className="tabular-nums">
                    {formatDate(subscription.currentPeriodEnd) || '—'}
                  </dd>
                </div>
                <div className="grid gap-0.5">
                  <dt className="text-muted-foreground">
                    {t('billing.subscription.trialEnds')}
                  </dt>
                  <dd className="tabular-nums">{formatDate(subscription.trialEndsAt) || '—'}</dd>
                </div>
                <div className="grid gap-0.5">
                  <dt className="text-muted-foreground">
                    {t('billing.subscription.canceledAt')}
                  </dt>
                  <dd className="tabular-nums">{formatDate(subscription.canceledAt) || '—'}</dd>
                </div>
              </dl>
            </CardContent>

            <CardFooter>
              {hasCustomerPortal ? (
                <Button
                  variant="outline"
                  disabled={portalProcessing}
                  onClick={() => {
                    void openCustomerPortal();
                  }}
                >
                  <ExternalLink className="size-4" aria-hidden="true" />
                  {t('billing.subscription.customerPortal')}
                </Button>
              ) : null}

              {canCancel ? (
                <Button
                  variant="destructive"
                  disabled={cancelProcessing}
                  onClick={openCancelDialog}
                >
                  {canCancelAtPeriodEnd
                    ? t('billing.subscription.cancelAction')
                    : t('billing.subscription.cancelImmediatelyAction')}
                </Button>
              ) : null}

              {!hasCustomerPortal && !canCancel ? (
                <p className="text-sm text-muted-foreground">
                  {t('billing.subscription.noSelfService')}
                </p>
              ) : null}
              {portalError ? (
                <p className="text-sm font-medium text-destructive" role="alert">
                  {portalError}
                </p>
              ) : null}
            </CardFooter>
          </Card>
        )}

        <Card>
          <CardHeader>
            <CardTitle as="h2">{t('billing.subscription.entitlementsTitle')}</CardTitle>
            <CardDescription>
              {t('billing.subscription.entitlementsDescription')}
            </CardDescription>
          </CardHeader>

          <CardContent className="grid gap-3">
            {props.entitlements.length === 0 ? (
              <p className="text-sm text-muted-foreground">{t('common.empty')}</p>
            ) : (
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
                  {props.entitlements.map((entitlement) => {
                    const state = entitlementState(entitlement);
                    return (
                      <tr key={entitlement.id}>
                        <td className="font-medium">
                          <span className="flex flex-wrap items-center gap-2">
                            <span className="font-mono">{entitlement.featureKey}</span>
                            <Badge variant={state === 'active' ? 'success' : 'outline'}>
                              {state === 'active' ? (
                                <CircleCheck
                                  className="size-3.5 shrink-0"
                                  aria-hidden="true"
                                />
                              ) : (
                                <Ban className="size-3.5 shrink-0" aria-hidden="true" />
                              )}
                              {entitlementStateLabel(state)}
                            </Badge>
                          </span>
                        </td>
                        <td>{entitlementSourceLabel(entitlement.sourceType)}</td>
                        <td className="whitespace-nowrap tabular-nums">
                          {formatDate(entitlement.grantedAt) || '—'}
                        </td>
                        <td className="whitespace-nowrap tabular-nums">
                          {formatDate(entitlement.expiresAt) || '—'}
                        </td>
                        <td className="whitespace-nowrap tabular-nums">
                          {formatDate(entitlement.revokedAt) || '—'}
                        </td>
                      </tr>
                    );
                  })}
                </tbody>
              </Table>
            )}
          </CardContent>
        </Card>

        <Dialog
          open={cancelOpen}
          onOpenChange={setCancelOpen}
          title={
            cancelAtPeriodEndSelected
              ? t('billing.subscription.cancelDialogTitle')
              : t('billing.subscription.cancelImmediateTitle')
          }
          description={
            cancelAtPeriodEndSelected
              ? t('billing.subscription.cancelPeriodEndDescription')
              : t('billing.subscription.cancelImmediateDescription')
          }
          closeLabel={t('app.close')}
          footer={
            <>
              <Button variant="outline" onClick={() => setCancelOpen(false)}>
                {t('common.cancel')}
              </Button>
              <Button
                variant="destructive"
                disabled={cancelProcessing}
                onClick={() => {
                  void confirmCancel();
                }}
              >
                {cancelAtPeriodEndSelected
                  ? t('billing.subscription.cancelAction')
                  : t('billing.subscription.cancelImmediatelyAction')}
              </Button>
            </>
          }
        >
          <div className="grid gap-4">
            {canCancelAtPeriodEnd ? (
              <fieldset className="grid gap-2">
                <legend className="text-sm font-medium text-foreground">
                  {t('billing.subscription.cancelTimingLegend')}
                </legend>
                <label className="flex cursor-pointer items-start gap-2.5 rounded-lg border border-border p-3 text-sm">
                  <input
                    type="radio"
                    name="cancel_timing"
                    value="period_end"
                    checked={cancelAtPeriodEndChoice}
                    onChange={() => setCancelAtPeriodEndChoice(true)}
                    className="mt-0.5 size-4 accent-primary"
                  />
                  <span className="grid gap-0.5">
                    <span className="font-medium text-foreground">
                      {t('billing.subscription.cancelAtPeriodEndOption')}
                    </span>
                    <span className="text-xs text-muted-foreground">
                      {subscription && subscription.currentPeriodEnd ? (
                        t('billing.subscription.accessContinuesUntil', {
                          date: formatDate(subscription.currentPeriodEnd),
                        })
                      ) : (
                        t('billing.subscription.cancelPeriodEndDescription')
                      )}
                    </span>
                  </span>
                </label>
                <label className="flex cursor-pointer items-start gap-2.5 rounded-lg border border-border p-3 text-sm">
                  <input
                    type="radio"
                    name="cancel_timing"
                    value="immediate"
                    checked={!cancelAtPeriodEndChoice}
                    onChange={() => setCancelAtPeriodEndChoice(false)}
                    className="mt-0.5 size-4 accent-destructive"
                  />
                  <span className="grid gap-0.5">
                    <span className="font-medium text-foreground">
                      {t('billing.subscription.cancelImmediatelyOption')}
                    </span>
                    <span className="text-xs text-muted-foreground">
                      {t('billing.subscription.cancelImmediateDescription')}
                    </span>
                  </span>
                </label>
              </fieldset>
            ) : null}

            {!cancelAtPeriodEndSelected ? (
              <Alert variant="warning" role="alert">
                <TriangleAlert
                  className="mt-0.5 size-4 shrink-0 text-warning"
                  aria-hidden="true"
                />
                <AlertDescription>
                  {t('billing.subscription.cancelImmediateWarning')}
                </AlertDescription>
              </Alert>
            ) : null}

            {cancelError ? (
              <p className="text-sm font-medium text-destructive" role="alert">
                {cancelError}
              </p>
            ) : null}
          </div>
        </Dialog>
      </div>
    </AppLayout>
  );
}

export default BillingSubscription;
