import { Head } from '@inertiajs/react';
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
import AppLayout from '@/layouts/AppLayout';
import { useI18n } from '@/hooks/useI18n';
import type {
  BillingOverviewPageProps,
  BillingProviderId,
  PaymentKindDto,
  PaymentStatusDto,
} from '@/types/billing';

const PROVIDER_LABELS: Record<BillingProviderId, string> = {
  stripe: 'Stripe',
  polar: 'Polar.sh',
  abacate_pay: 'AbacatePay',
  woovi: 'Woovi',
};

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
  label: string;
}

const STATUS_APPEARANCE: Record<PaymentStatusDto, StatusAppearance> = {
  pending: { icon: Clock, variant: 'warning', label: 'Pending' },
  processing: { icon: LoaderCircle, variant: 'info', label: 'Processing' },
  succeeded: { icon: CircleCheck, variant: 'success', label: 'Succeeded' },
  failed: { icon: CircleX, variant: 'destructive', label: 'Failed' },
  expired: { icon: XCircle, variant: 'outline', label: 'Expired' },
  refund_pending: { icon: Clock, variant: 'warning', label: 'Refund pending' },
  refunded: { icon: Undo2, variant: 'info', label: 'Refunded' },
  partially_refunded: { icon: Undo2, variant: 'warning', label: 'Partially refunded' },
  disputed: { icon: TriangleAlert, variant: 'destructive', label: 'Disputed' },
};

const KIND_LABELS: Record<PaymentKindDto, string> = {
  one_time: 'One-time',
  subscription_cycle: 'Subscription cycle',
  refund: 'Refund',
};

function providerLabel(id: BillingProviderId): string {
  return PROVIDER_LABELS[id] ?? id;
}

export function BillingPayments(props: BillingOverviewPageProps) {
  const { t, formatDate, formatMoney } = useI18n();

  return (
    <AppLayout>
      <Head title={t('billing.payments.title')} />

      <div className="flex flex-col gap-6">
        <header className="grid gap-1">
          <h1 className="text-2xl font-semibold tracking-tight">{t('billing.payments.title')}</h1>
          <p className="text-sm text-muted-foreground">{t('billing.payments.description')}</p>
        </header>

        <Card>
          <CardHeader>
            <CardTitle as="h2">Payment history</CardTitle>
            <CardDescription>
              <span className="tabular-nums">{props.payments.length}</span>
              {` payments recorded for this account (${props.merchantCountry} · ${props.defaultEnvironment}).`}
            </CardDescription>
          </CardHeader>

          <CardContent className="grid gap-4">
            {props.payments.length === 0 ? (
              <div className="flex flex-col items-center gap-2 rounded-lg border border-dashed border-border px-6 py-10 text-center">
                <ReceiptText className="size-6 text-muted-foreground" aria-hidden="true" />
                <p className="text-sm font-medium">No payments yet</p>
                <p className="text-sm text-muted-foreground">
                  Completed and pending payments appear here once a checkout starts.
                </p>
              </div>
            ) : (
              <Table caption="Payment history">
                <thead>
                  <tr>
                    <th scope="col">Payment</th>
                    <th scope="col">{t('billing.payments.provider')}</th>
                    <th scope="col">Kind</th>
                    <th scope="col">Status</th>
                    <th scope="col">
                      <span className="block text-end">Amount</span>
                    </th>
                    <th scope="col">
                      <span className="block text-end">Refunded</span>
                    </th>
                    <th scope="col">Paid</th>
                    <th scope="col">Expires</th>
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
                        <td>{KIND_LABELS[payment.kind]}</td>
                        <td>
                          <Badge variant={appearance.variant}>
                            <StatusIcon className="size-3.5 shrink-0" aria-hidden="true" />
                            {appearance.label}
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
