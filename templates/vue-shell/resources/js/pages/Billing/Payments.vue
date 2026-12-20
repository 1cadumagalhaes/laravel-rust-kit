<script setup lang="ts">
import { type Component } from 'vue';
import { Head } from '@inertiajs/vue3';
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
import AppLayout from '@/layouts/AppLayout.vue';
import { useI18n } from '@/composables/useI18n';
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

type BadgeVariant = 'default' | 'secondary' | 'destructive' | 'outline' | 'success' | 'warning' | 'info';

interface StatusAppearance {
  icon: Component;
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

const props = defineProps<BillingOverviewPageProps>();
const { t, formatDate, formatMoney } = useI18n();

function statusLabel(status: PaymentStatusDto): string {
  return STATUS_APPEARANCE[status].label;
}

function providerLabel(id: BillingProviderId): string {
  return PROVIDER_LABELS[id] ?? id;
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

      <Card>
        <CardHeader>
          <CardTitle as="h2">Payment history</CardTitle>
          <CardDescription>
            <span class="tabular-nums">{{ props.payments.length }}</span>
            payments recorded for this account ({{ props.merchantCountry }} ·
            {{ props.defaultEnvironment }}).
          </CardDescription>
        </CardHeader>

        <CardContent class="grid gap-4">
          <div
            v-if="props.payments.length === 0"
            class="flex flex-col items-center gap-2 rounded-lg border border-dashed border-border px-6 py-10 text-center"
          >
            <ReceiptText class="size-6 text-muted-foreground" aria-hidden="true" />
            <p class="text-sm font-medium">No payments yet</p>
            <p class="text-sm text-muted-foreground">
              Completed and pending payments appear here once a checkout starts.
            </p>
          </div>

          <Table v-else caption="Payment history">
            <thead>
              <tr>
                <th scope="col">Payment</th>
                <th scope="col">{{ t('billing.payments.provider') }}</th>
                <th scope="col">Kind</th>
                <th scope="col">Status</th>
                <th scope="col"><span class="block text-end">Amount</span></th>
                <th scope="col"><span class="block text-end">Refunded</span></th>
                <th scope="col">Paid</th>
                <th scope="col">Expires</th>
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
                <td>{{ KIND_LABELS[payment.kind] }}</td>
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
