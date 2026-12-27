import { Head, Link } from '@inertiajs/react';
import {
  CircleCheck,
  CircleX,
  Clock,
  LoaderCircle,
  ReceiptText,
  TriangleAlert,
  Undo2,
  XCircle,
} from 'lucide-react';
import type { LucideIcon } from 'lucide-react';
import {
  Badge,
  Card,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
  Table,
} from '@/components/ui';
import { BillingSubNav } from '@/components/billing/BillingSubNav';
import AppLayout from '@/layouts/AppLayout';
import { useI18n } from '@/hooks/useI18n';
import type {
  BillingOverviewPageProps,
  BillingProviderId,
  PaymentKindDto,
  PaymentStatusDto,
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

const STATUS_APPEARANCE: Record<PaymentStatusDto, StatusAppearance> = {
  pending: { icon: Clock, variant: 'warning' },
  processing: { icon: LoaderCircle, variant: 'info' },
  succeeded: { icon: CircleCheck, variant: 'success' },
  failed: { icon: CircleX, variant: 'destructive' },
  expired: { icon: XCircle, variant: 'outline' },
  refund_pending: { icon: Clock, variant: 'warning' },
  refunded: { icon: Undo2, variant: 'info' },
  partially_refunded: { icon: Undo2, variant: 'warning' },
  disputed: { icon: TriangleAlert, variant: 'destructive' },
};

export function BillingPayments(props: BillingOverviewPageProps) {
  const { t, formatDate, formatMoney } = useI18n();

  function statusLabel(status: PaymentStatusDto): string {
    return t(`billing.payments.status.${status}`);
  }

  function kindLabel(kind: PaymentKindDto): string {
    return t(`billing.payments.kind.${kind}`);
  }

  function providerLabel(id: BillingProviderId): string {
    const key = `billing.provider.${id}`;
    const label = t(key);
    return label === key ? id : label;
  }

  return (
    <AppLayout>
      <Head title={t('billing.payments.title')} />

      <div className="flex flex-col gap-6">
        <header className="grid gap-1">
          <h1 className="text-2xl font-semibold tracking-tight">{t('billing.payments.title')}</h1>
          <p className="text-sm text-muted-foreground">{t('billing.payments.description')}</p>
        </header>

        <BillingSubNav />

        <Card>
          <CardHeader>
            <CardTitle as="h2">{t('billing.payments.historyTitle')}</CardTitle>
            <CardDescription>
              {t('billing.payments.historyDescription', {
                count: props.payments.length,
                country: props.merchantCountry,
                env: props.defaultEnvironment,
              })}
            </CardDescription>
          </CardHeader>

          <CardContent className="grid gap-4">
            {props.payments.length === 0 ? (
              <div className="flex flex-col items-center gap-3 rounded-lg border border-dashed border-border px-6 py-10 text-center">
                <ReceiptText className="size-6 text-muted-foreground" aria-hidden="true" />
                <div className="grid gap-1">
                  <p className="text-sm font-medium">{t('billing.payments.emptyTitle')}</p>
                  <p className="text-sm text-muted-foreground">
                    {t('billing.payments.emptyDescription')}
                  </p>
                </div>
                <Link
                  href="/billing/plans"
                  className="mt-1 inline-flex min-h-10 items-center justify-center rounded-md bg-primary px-4 text-sm font-medium text-primary-foreground transition-colors hover:bg-primary/90 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
                >
                  {t('billing.rcd.paymentsEmptyCta')}
                </Link>
              </div>
            ) : (
              <Table caption={t('billing.payments.caption')}>
                <thead>
                  <tr>
                    <th scope="col">{t('billing.payments.colPayment')}</th>
                    <th scope="col">{t('billing.common.provider')}</th>
                    <th scope="col">{t('billing.payments.colKind')}</th>
                    <th scope="col">{t('billing.payments.colStatus')}</th>
                    <th scope="col">
                      <span className="block text-end">{t('billing.payments.colAmount')}</span>
                    </th>
                    <th scope="col">
                      <span className="block text-end">{t('billing.payments.colRefunded')}</span>
                    </th>
                    <th scope="col">{t('billing.payments.colPaid')}</th>
                    <th scope="col">{t('billing.payments.colExpires')}</th>
                  </tr>
                </thead>
                <tbody>
                  {props.payments.map((payment) => {
                    const appearance = STATUS_APPEARANCE[payment.status];
                    const StatusIcon = appearance.icon;
                    return (
                      <tr key={payment.id}>
                        <td className="font-mono text-xs tabular-nums sm:text-sm">
                          {payment.providerPaymentId}
                        </td>
                        <td className="whitespace-nowrap">
                          <span className="font-medium">{providerLabel(payment.provider)}</span>
                        </td>
                        <td>{kindLabel(payment.kind)}</td>
                        <td>
                          <Badge variant={appearance.variant}>
                            <StatusIcon className="size-3.5 shrink-0" aria-hidden="true" />
                            {statusLabel(payment.status)}
                          </Badge>
                        </td>
                        <td className="whitespace-nowrap tabular-nums">
                          <span className="block text-end">{formatMoney(payment.amount)}</span>
                        </td>
                        <td className="whitespace-nowrap tabular-nums">
                          <span className="block text-end">
                            {formatMoney(payment.refundedAmount)}
                          </span>
                        </td>
                        <td className="whitespace-nowrap tabular-nums">
                          {formatDate(payment.paidAt) || '—'}
                        </td>
                        <td className="whitespace-nowrap tabular-nums">
                          {formatDate(payment.expiresAt) || '—'}
                        </td>
                      </tr>
                    );
                  })}
                </tbody>
              </Table>
            )}
          </CardContent>
        </Card>
      </div>
    </AppLayout>
  );
}

export default BillingPayments;
