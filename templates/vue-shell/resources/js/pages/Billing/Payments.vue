<script setup lang="ts">
import { type Component } from 'vue';
import { Head, Link } from '@inertiajs/vue3';
import {
  CircleCheck,
  CircleX,
  Clock,
  LoaderCircle,
  ReceiptText,
  TriangleAlert,
  Undo2,
  XCircle,
} from 'lucide-vue-next';
import Badge from '@/components/ui/Badge.vue';
import Card from '@/components/ui/Card.vue';
import CardContent from '@/components/ui/CardContent.vue';
import CardDescription from '@/components/ui/CardDescription.vue';
import CardHeader from '@/components/ui/CardHeader.vue';
import CardTitle from '@/components/ui/CardTitle.vue';
import Table from '@/components/ui/Table.vue';
import BillingSubNav from '@/components/billing/BillingSubNav.vue';
import AppLayout from '@/layouts/AppLayout.vue';
import { useI18n } from '@/composables/useI18n';
import type {
  BillingOverviewPageProps,
  BillingProviderId,
  PaymentKindDto,
  PaymentStatusDto,
} from '@/types/billing';

type BadgeVariant = 'default' | 'secondary' | 'destructive' | 'outline' | 'success' | 'warning' | 'info';

interface StatusAppearance {
  icon: Component;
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

const props = defineProps<BillingOverviewPageProps>();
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
</script>

<template>
  <AppLayout>
    <Head :title="t('billing.payments.title')" />

    <div class="flex flex-col gap-6">
      <header class="grid gap-1">
        <h1 class="text-2xl font-semibold tracking-tight">{{ t('billing.payments.title') }}</h1>
        <p class="text-sm text-muted-foreground">{{ t('billing.payments.description') }}</p>
      </header>

      <BillingSubNav />

      <Card>
        <CardHeader>
          <CardTitle as="h2">{{ t('billing.payments.historyTitle') }}</CardTitle>
          <CardDescription>
            {{
              t('billing.payments.historyDescription', {
                count: props.payments.length,
                country: props.merchantCountry,
                env: props.defaultEnvironment,
              })
            }}
          </CardDescription>
        </CardHeader>

        <CardContent class="grid gap-4">
          <div
            v-if="props.payments.length === 0"
            class="flex flex-col items-center gap-3 rounded-lg border border-dashed border-border px-6 py-10 text-center"
          >
            <ReceiptText class="size-6 text-muted-foreground" aria-hidden="true" />
            <div class="grid gap-1">
              <p class="text-sm font-medium">{{ t('billing.payments.emptyTitle') }}</p>
              <p class="text-sm text-muted-foreground">
                {{ t('billing.payments.emptyDescription') }}
              </p>
            </div>
            <Link
              href="/billing/plans"
              class="mt-1 inline-flex min-h-10 items-center justify-center rounded-md bg-primary px-4 text-sm font-medium text-primary-foreground transition-colors hover:bg-primary/90 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
            >
              {{ t('billing.rcd.paymentsEmptyCta') }}
            </Link>
          </div>

          <Table v-else :caption="t('billing.payments.caption')">
            <thead>
              <tr>
                <th scope="col">{{ t('billing.payments.colPayment') }}</th>
                <th scope="col">{{ t('billing.common.provider') }}</th>
                <th scope="col">{{ t('billing.payments.colKind') }}</th>
                <th scope="col">{{ t('billing.payments.colStatus') }}</th>
                <th scope="col"><span class="block text-end">{{ t('billing.payments.colAmount') }}</span></th>
                <th scope="col"><span class="block text-end">{{ t('billing.payments.colRefunded') }}</span></th>
                <th scope="col">{{ t('billing.payments.colPaid') }}</th>
                <th scope="col">{{ t('billing.payments.colExpires') }}</th>
              </tr>
            </thead>
            <tbody>
              <tr v-for="payment in props.payments" :key="payment.id">
                <td class="font-mono text-xs tabular-nums sm:text-sm">
                  {{ payment.providerPaymentId }}
                </td>
                <td class="whitespace-nowrap">
                  <span class="font-medium">{{ providerLabel(payment.provider) }}</span>
                </td>
                <td>{{ kindLabel(payment.kind) }}</td>
                <td>
                  <Badge :variant="STATUS_APPEARANCE[payment.status].variant">
                    <component
                      :is="STATUS_APPEARANCE[payment.status].icon"
                      class="size-3.5 shrink-0"
                      aria-hidden="true"
                    />
                    {{ statusLabel(payment.status) }}
                  </Badge>
                </td>
                <td class="whitespace-nowrap tabular-nums">
                  <span class="block text-end">{{ formatMoney(payment.amount) }}</span>
                </td>
                <td class="whitespace-nowrap tabular-nums">
                  <span class="block text-end">{{ formatMoney(payment.refundedAmount) }}</span>
                </td>
                <td class="whitespace-nowrap tabular-nums">{{ formatDate(payment.paidAt) || '—' }}</td>
                <td class="whitespace-nowrap tabular-nums">
                  {{ formatDate(payment.expiresAt) || '—' }}
                </td>
              </tr>
            </tbody>
          </Table>
        </CardContent>
      </Card>
    </div>
  </AppLayout>
</template>
