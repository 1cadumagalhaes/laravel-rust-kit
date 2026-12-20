<script lang="ts">
  import {
    CircleCheck,
    CircleX,
    Clock,
    LoaderCircle,
    ReceiptText,
    TriangleAlert,
    Undo2,
    XCircle,
  } from '@lucide/svelte';
  import type { LucideIcon } from '@lucide/svelte';
  import Badge from '@/components/ui/Badge.svelte';
  import Card from '@/components/ui/Card.svelte';
  import CardContent from '@/components/ui/CardContent.svelte';
  import CardDescription from '@/components/ui/CardDescription.svelte';
  import CardHeader from '@/components/ui/CardHeader.svelte';
  import CardTitle from '@/components/ui/CardTitle.svelte';
  import Table from '@/components/ui/Table.svelte';
  import AppLayout from '@/layouts/AppLayout.svelte';
  import { useI18n } from '@/lib/i18n.svelte';
  import type {
    BillingOverviewPageProps,
    BillingProviderId,
    PaymentDto,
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

  interface PaymentRow {
    payment: PaymentDto;
    variant: BadgeVariant;
    icon: LucideIcon;
    label: string;
  }

  let { payments, merchantCountry, defaultEnvironment }: BillingOverviewPageProps = $props();

  const i18n = useI18n();
  const t = i18n.t;
  const formatDate = i18n.formatDate;
  const formatMoney = i18n.formatMoney;

  function providerLabel(id: BillingProviderId): string {
    return PROVIDER_LABELS[id] ?? id;
  }

  const paymentRows = $derived<PaymentRow[]>(
    payments.map((payment) => {
      const appearance = STATUS_APPEARANCE[payment.status];
      return {
        payment,
        variant: appearance.variant,
        icon: appearance.icon,
        label: appearance.label,
      };
    }),
  );
</script>

<svelte:head>
  <title>{t('billing.payments.title')}</title>
</svelte:head>

<AppLayout>
  <div class="flex flex-col gap-6">
    <header class="grid gap-1">
      <h1 class="text-2xl font-semibold tracking-tight">{t('billing.payments.title')}</h1>
      <p class="text-sm text-muted-foreground">{t('billing.payments.description')}</p>
    </header>

    <Card>
      <CardHeader>
        <CardTitle as="h2">Payment history</CardTitle>
        <CardDescription>
          <span class="tabular-nums">{payments.length}</span>
          payments recorded for this account ({merchantCountry} ·
          {defaultEnvironment}).
        </CardDescription>
      </CardHeader>

      <CardContent class="grid gap-4">
        {#if payments.length === 0}
          <div
            class="flex flex-col items-center gap-2 rounded-lg border border-dashed border-border px-6 py-10 text-center"
          >
            <ReceiptText class="size-6 text-muted-foreground" aria-hidden="true" />
            <p class="text-sm font-medium">No payments yet</p>
            <p class="text-sm text-muted-foreground">
              Completed and pending payments appear here once a checkout starts.
            </p>
          </div>
        {:else}
          <Table caption="Payment history">
            <thead>
              <tr>
                <th scope="col">Payment</th>
                <th scope="col">{t('billing.payments.provider')}</th>
                <th scope="col">Kind</th>
                <th scope="col">Status</th>
                <th scope="col"><span class="block text-end">Amount</span></th>
                <th scope="col"><span class="block text-end">Refunded</span></th>
                <th scope="col">Paid</th>
                <th scope="col">Expires</th>
              </tr>
            </thead>
            <tbody>
              {#each paymentRows as row (row.payment.id)}
                <tr>
                  <td class="font-mono text-xs tabular-nums sm:text-sm">
                    {row.payment.providerPaymentId}
                  </td>
                  <td class="whitespace-nowrap">
                    <span class="font-medium">{providerLabel(row.payment.provider)}</span>
                  </td>
                  <td>{KIND_LABELS[row.payment.kind]}</td>
                  <td>
                    <Badge variant={row.variant}>
                      <row.icon class="size-3.5 shrink-0" aria-hidden="true" />
                      {row.label}
                    </Badge>
                  </td>
                  <td class="whitespace-nowrap tabular-nums">
                    <span class="block text-end">{formatMoney(row.payment.amount)}</span>
                  </td>
                  <td class="whitespace-nowrap tabular-nums">
                    <span class="block text-end">{formatMoney(row.payment.refundedAmount)}</span>
                  </td>
                  <td class="whitespace-nowrap tabular-nums">
                    {formatDate(row.payment.paidAt) || '—'}
                  </td>
                  <td class="whitespace-nowrap tabular-nums">
                    {formatDate(row.payment.expiresAt) || '—'}
                  </td>
                </tr>
              {/each}
            </tbody>
          </Table>
        {/if}
      </CardContent>
    </Card>
  </div>
</AppLayout>
