<script lang="ts">
  import { Link } from '@inertiajs/svelte';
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
  import BillingSubNav from '@/components/billing/BillingSubNav.svelte';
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

  const paymentRows = $derived<PaymentRow[]>(
    payments.map((payment) => {
      const appearance = STATUS_APPEARANCE[payment.status];
      return {
        payment,
        variant: appearance.variant,
        icon: appearance.icon,
        label: statusLabel(payment.status),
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

    <BillingSubNav />

    <Card>
      <CardHeader>
        <CardTitle as="h2">{t('billing.payments.historyTitle')}</CardTitle>
        <CardDescription>
          {t('billing.payments.historyDescription', {
            count: payments.length,
            country: merchantCountry,
            env: defaultEnvironment,
          })}
        </CardDescription>
      </CardHeader>

      <CardContent class="grid gap-4">
        {#if payments.length === 0}
          <div
            class="flex flex-col items-center gap-3 rounded-lg border border-dashed border-border px-6 py-10 text-center"
          >
            <ReceiptText class="size-6 text-muted-foreground" aria-hidden="true" />
            <div class="grid gap-1">
              <p class="text-sm font-medium">{t('billing.payments.emptyTitle')}</p>
              <p class="text-sm text-muted-foreground">
                {t('billing.payments.emptyDescription')}
              </p>
            </div>
            <Link
              href="/billing/plans"
              class="mt-1 inline-flex min-h-10 items-center justify-center rounded-md bg-primary px-4 text-sm font-medium text-primary-foreground transition-colors hover:bg-primary/90 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
            >
              {t('billing.rcd.paymentsEmptyCta')}
            </Link>
          </div>
        {:else}
          <Table caption={t('billing.payments.caption')}>
            <thead>
              <tr>
                <th scope="col">{t('billing.payments.colPayment')}</th>
                <th scope="col">{t('billing.common.provider')}</th>
                <th scope="col">{t('billing.payments.colKind')}</th>
                <th scope="col">{t('billing.payments.colStatus')}</th>
                <th scope="col"><span class="block text-end">{t('billing.payments.colAmount')}</span></th>
                <th scope="col"><span class="block text-end">{t('billing.payments.colRefunded')}</span></th>
                <th scope="col">{t('billing.payments.colPaid')}</th>
                <th scope="col">{t('billing.payments.colExpires')}</th>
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
                  <td>{kindLabel(row.payment.kind)}</td>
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
