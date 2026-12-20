<script setup lang="ts">
import { computed, ref } from 'vue';
import { Head, router, useForm } from '@inertiajs/vue3';
import {
  ChevronLeft,
  ChevronRight,
  CreditCard,
  ReceiptText,
  Search,
  StickyNote,
  TriangleAlert,
} from 'lucide-vue-next';
import Alert from '@/components/ui/Alert.vue';
import AlertDescription from '@/components/ui/AlertDescription.vue';
import Badge from '@/components/ui/Badge.vue';
import Button from '@/components/ui/Button.vue';
import Card from '@/components/ui/Card.vue';
import CardContent from '@/components/ui/CardContent.vue';
import CardDescription from '@/components/ui/CardDescription.vue';
import CardHeader from '@/components/ui/CardHeader.vue';
import CardTitle from '@/components/ui/CardTitle.vue';
import Dialog from '@/components/ui/Dialog.vue';
import Input from '@/components/ui/Input.vue';
import Label from '@/components/ui/Label.vue';
import Select from '@/components/ui/Select.vue';
import Table from '@/components/ui/Table.vue';
import type { SelectOption } from '@/components/ui';
import AppLayout from '@/layouts/AppLayout.vue';
import '@/lib/i18n-admin';
import { useI18n } from '@/composables/useI18n';
import { useShell } from '@/composables/useShell';
import type { AdminBillingPageProps, PaginationMeta } from '@/types/admin';

type BadgeVariant = 'default' | 'secondary' | 'destructive' | 'outline' | 'success' | 'warning' | 'info';

const PROVIDER_IDS = ['stripe', 'polar', 'abacate_pay', 'woovi'] as const;
const ALL_PROVIDERS = '__all__';

const props = defineProps<AdminBillingPageProps>();
const { t, formatDate, formatMoney, formatNumber } = useI18n();
const { hasPermission } = useShell();

const statusInput = ref<string>(props.statusFilter ?? '');
const providerFilter = ref<string>(props.providerFilter ?? ALL_PROVIDERS);

const noteOpen = ref(false);
const noteError = ref('');
const noteForm = useForm({ accountId: '', subject: '', note: '' });

const canManage = computed(() => hasPermission('admin.billing.manage'));
const noteComplete = computed(
  () =>
    noteForm.accountId.trim() !== '' &&
    noteForm.subject.trim() !== '' &&
    noteForm.note.trim() !== '',
);

const providerOptions = computed<SelectOption[]>(() => [
  { value: ALL_PROVIDERS, label: t('admin.filter.allProviders') },
  ...PROVIDER_IDS.map((id) => ({ value: id, label: providerLabel(id) })),
]);

const currentPage = computed(() => props.subscriptionsPagination.page);
const maxTotalPages = computed(() =>
  Math.max(props.subscriptionsPagination.totalPages, props.paymentsPagination.totalPages),
);
const hasPrev = computed(() => currentPage.value > 1);
const hasNext = computed(() => currentPage.value < maxTotalPages.value);

function providerLabel(provider: string): string {
  if ((PROVIDER_IDS as readonly string[]).includes(provider)) {
    return t(`admin.provider.${provider}`);
  }
  return provider;
}

function environmentLabel(environment: string): string {
  const key = `admin.environment.${environment}`;
  const label = t(key);
  return label === key ? environment : label;
}

function statusLabel(status: string): string {
  const key = `admin.status.${status}`;
  const label = t(key);
  return label === key ? status.replace(/_/g, ' ') : label;
}

function statusVariant(status: string): BadgeVariant {
  if (['active', 'succeeded', 'paid', 'completed'].includes(status)) {
    return 'success';
  }
  if (['trialing', 'processing', 'running'].includes(status)) {
    return 'info';
  }
  if (
    [
      'past_due',
      'awaiting_mandate',
      'pending',
      'refund_pending',
      'partially_refunded',
      'paused',
    ].includes(status)
  ) {
    return 'warning';
  }
  if (['failed', 'disputed', 'expired', 'incomplete', 'canceled'].includes(status)) {
    return 'destructive';
  }
  return 'outline';
}

function paymentKindLabel(kind: string): string {
  const key = `admin.billing.paymentKind.${kind}`;
  const label = t(key);
  return label === key ? kind.replace(/_/g, ' ') : label;
}

function paymentMethodLabel(kind: string): string {
  const key = `admin.billing.paymentMethod.${kind}`;
  const label = t(key);
  return label === key ? kind.replace(/_/g, ' ') : label;
}

function intervalLabel(interval: string): string {
  const key = `billing.interval.${interval}`;
  const label = t(key);
  return label === key ? interval.replace(/_/g, ' ') : label;
}

function money(amountMinor: number, currency: string): string {
  return formatMoney({ minorUnits: amountMinor, currency });
}

function rangeStart(meta: PaginationMeta): number {
  return meta.total === 0 ? 0 : (meta.page - 1) * meta.perPage + 1;
}

function rangeEnd(meta: PaginationMeta): number {
  return meta.total === 0 ? 0 : Math.min(meta.page * meta.perPage, meta.total);
}

function appliedQuery(page: number): Record<string, string> {
  const query: Record<string, string> = {};
  const status = (props.statusFilter ?? '').trim();
  if (status !== '') {
    query.status = status;
  }
  const provider = (props.providerFilter ?? '').trim();
  if (provider !== '') {
    query.provider = provider;
  }
  if (page > 1) {
    query.page = String(page);
  }
  return query;
}

function applyFilters(): void {
  const query: Record<string, string> = {};
  const status = statusInput.value.trim();
  if (status !== '') {
    query.status = status;
  }
  if (providerFilter.value !== ALL_PROVIDERS) {
    query.provider = providerFilter.value;
  }
  router.get('/admin/billing', query, { preserveScroll: true, preserveState: true });
}

function resetFilters(): void {
  statusInput.value = '';
  providerFilter.value = ALL_PROVIDERS;
  router.get('/admin/billing', {}, { preserveScroll: true, preserveState: true });
}

function goToPage(page: number): void {
  if (page < 1 || page > maxTotalPages.value) {
    return;
  }
  router.get('/admin/billing', appliedQuery(page), { preserveScroll: true, preserveState: true });
}

function openNoteDialog(): void {
  noteError.value = '';
  noteForm.clearErrors();
  noteForm.reset();
  noteOpen.value = true;
}

function submitNote(): void {
  noteError.value = '';
  if (!noteComplete.value) {
    noteError.value = t('admin.billing.noteInvalid');
    return;
  }
  noteForm
    .transform((data) => ({
      accountId: data.accountId.trim(),
      subject: data.subject.trim(),
      note: data.note.trim(),
    }))
    .post('/admin/billing/audit-note', {
      preserveScroll: true,
      onSuccess: () => {
        noteOpen.value = false;
        noteForm.reset();
      },
      onError: () => {
        noteError.value = t('admin.error');
      },
    });
}
</script>

<template>
  <AppLayout>
    <Head :title="t('admin.billing.title')" />

    <div class="flex flex-col gap-6">
      <header class="flex flex-col gap-3 sm:flex-row sm:items-start sm:justify-between">
        <div class="grid gap-1">
          <h1 class="text-2xl font-semibold tracking-tight">{{ t('admin.billing.title') }}</h1>
          <p class="text-sm text-muted-foreground">{{ t('admin.billing.description') }}</p>
        </div>
        <Button v-if="canManage" variant="outline" @click="openNoteDialog">
          <StickyNote class="size-4" aria-hidden="true" />
          {{ t('admin.actions.recordNote') }}
        </Button>
      </header>

      <Alert v-if="!props.available" variant="warning" role="status">
        <TriangleAlert class="mt-0.5 size-5 shrink-0 text-warning" aria-hidden="true" />
        <AlertDescription class="text-foreground/90">
          {{ t('admin.billing.unavailable') }}
        </AlertDescription>
      </Alert>

      <Card v-if="props.available">
        <CardHeader>
          <CardTitle as="h2">{{ t('admin.filter.heading') }}</CardTitle>
        </CardHeader>
        <CardContent>
          <form
            class="flex flex-col gap-4 sm:flex-row sm:flex-wrap sm:items-end"
            novalidate
            @submit.prevent="applyFilters"
          >
            <div class="grid min-w-0 flex-1 gap-2 sm:min-w-64">
              <Label for="billing-status">{{ t('admin.filter.status') }}</Label>
              <Input
                id="billing-status"
                v-model="statusInput"
                type="text"
                name="status"
                :placeholder="t('admin.filter.statusPlaceholder')"
                autocomplete="off"
              />
            </div>

            <div class="grid gap-2 sm:w-52">
              <Label for="billing-provider">{{ t('admin.filter.provider') }}</Label>
              <Select
                id="billing-provider"
                v-model="providerFilter"
                name="provider"
                :options="providerOptions"
                :aria-label="t('admin.filter.provider')"
              />
            </div>

            <div class="flex flex-wrap items-center gap-2">
              <Button type="submit">
                <Search class="size-4" aria-hidden="true" />
                {{ t('common.search') }}
              </Button>
              <Button variant="outline" @click="resetFilters">
                {{ t('admin.actions.reset') }}
              </Button>
            </div>
          </form>
        </CardContent>
      </Card>

      <template v-if="props.available">
        <Card>
          <CardHeader class="flex flex-col gap-3 sm:flex-row sm:items-start sm:justify-between">
            <div class="grid gap-1.5">
              <CardTitle as="h2">{{ t('admin.billing.subscriptions') }}</CardTitle>
              <CardDescription class="tabular-nums">
                {{
                  t('admin.billing.subscriptionsDescription', {
                    total: formatNumber(props.subscriptionsPagination.total),
                  })
                }}
              </CardDescription>
            </div>
            <Badge v-if="props.providerFilter" variant="secondary">
              <CreditCard class="size-3.5 shrink-0" aria-hidden="true" />
              {{ providerLabel(props.providerFilter) }}
            </Badge>
          </CardHeader>

          <CardContent class="grid gap-4">
            <div
              v-if="props.subscriptions.length === 0"
              class="flex flex-col items-center gap-2 rounded-lg border border-dashed border-border px-6 py-10 text-center"
            >
              <CreditCard class="size-6 text-muted-foreground" aria-hidden="true" />
              <p class="text-sm font-medium">{{ t('admin.billing.emptySubscriptions') }}</p>
              <p class="text-sm text-muted-foreground">{{ t('admin.billing.emptyHint') }}</p>
            </div>

            <Table v-else :caption="t('admin.billing.captionSubscriptions')">
              <thead>
                <tr>
                  <th scope="col">{{ t('admin.billing.subscription') }}</th>
                  <th scope="col">{{ t('admin.billing.account') }}</th>
                  <th scope="col">{{ t('admin.billing.provider') }}</th>
                  <th scope="col">{{ t('admin.billing.environment') }}</th>
                  <th scope="col">{{ t('admin.billing.plan') }}</th>
                  <th scope="col">{{ t('admin.billing.status') }}</th>
                  <th scope="col">
                    <span class="block text-end">{{ t('admin.billing.amount') }}</span>
                  </th>
                  <th scope="col">{{ t('admin.billing.interval') }}</th>
                  <th scope="col">{{ t('admin.billing.paymentMethod') }}</th>
                  <th scope="col">{{ t('admin.billing.periodEnd') }}</th>
                  <th scope="col">{{ t('admin.billing.cancelAtEnd') }}</th>
                  <th scope="col">{{ t('admin.billing.createdAt') }}</th>
                </tr>
              </thead>
              <tbody>
                <tr v-for="subscription in props.subscriptions" :key="subscription.id">
                  <td>
                    <code class="font-mono text-xs">{{ subscription.providerSubscriptionId }}</code>
                  </td>
                  <td>
                    <code class="break-all font-mono text-xs">{{ subscription.accountId }}</code>
                  </td>
                  <td>{{ providerLabel(subscription.provider) }}</td>
                  <td>
                    <Badge
                      :variant="subscription.environment === 'live' ? 'secondary' : 'outline'"
                    >
                      {{ environmentLabel(subscription.environment) }}
                    </Badge>
                  </td>
                  <td>
                    <code v-if="subscription.planKey" class="font-mono text-xs">
                      {{ subscription.planKey }}
                    </code>
                    <span v-else class="text-muted-foreground">{{ t('admin.dash') }}</span>
                  </td>
                  <td>
                    <Badge :variant="statusVariant(subscription.status)">
                      {{ statusLabel(subscription.status) }}
                    </Badge>
                  </td>
                  <td class="whitespace-nowrap text-end tabular-nums">
                    {{ money(subscription.amountMinor, subscription.currency) }}
                  </td>
                  <td>{{ intervalLabel(subscription.billingInterval) }}</td>
                  <td>{{ paymentMethodLabel(subscription.paymentMethodKind) }}</td>
                  <td class="whitespace-nowrap tabular-nums">
                    {{ formatDate(subscription.currentPeriodEnd) || t('admin.dash') }}
                  </td>
                  <td>
                    {{
                      subscription.cancelAtPeriodEnd
                        ? t('admin.billing.cancelsYes')
                        : t('admin.billing.cancelsNo')
                    }}
                  </td>
                  <td class="whitespace-nowrap tabular-nums">
                    {{ formatDate(subscription.createdAt) || t('admin.dash') }}
                  </td>
                </tr>
              </tbody>
            </Table>

            <nav
              v-if="props.subscriptionsPagination.total > 0"
              class="flex flex-wrap items-center justify-between gap-3"
              :aria-label="t('admin.pagination.label')"
            >
              <p class="text-sm text-muted-foreground tabular-nums">
                {{
                  t('admin.pagination.range', {
                    from: formatNumber(rangeStart(props.subscriptionsPagination)),
                    to: formatNumber(rangeEnd(props.subscriptionsPagination)),
                    total: formatNumber(props.subscriptionsPagination.total),
                  })
                }}
              </p>
              <div class="flex items-center gap-2">
                <Button
                  variant="outline"
                  size="sm"
                  :disabled="!hasPrev"
                  :aria-label="t('admin.pagination.previous')"
                  @click="goToPage(currentPage - 1)"
                >
                  <ChevronLeft class="size-4" aria-hidden="true" />
                  {{ t('common.previous') }}
                </Button>
                <span class="text-sm text-muted-foreground tabular-nums">
                  {{
                    t('common.pageOf', {
                      current: currentPage,
                      last: maxTotalPages,
                    })
                  }}
                </span>
                <Button
                  variant="outline"
                  size="sm"
                  :disabled="!hasNext"
                  :aria-label="t('admin.pagination.next')"
                  @click="goToPage(currentPage + 1)"
                >
                  {{ t('common.next') }}
                  <ChevronRight class="size-4" aria-hidden="true" />
                </Button>
              </div>
            </nav>
          </CardContent>
        </Card>

        <Card>
          <CardHeader class="flex flex-col gap-3 sm:flex-row sm:items-start sm:justify-between">
            <div class="grid gap-1.5">
              <CardTitle as="h2">{{ t('admin.billing.payments') }}</CardTitle>
              <CardDescription class="tabular-nums">
                {{
                  t('admin.billing.paymentsDescription', {
                    total: formatNumber(props.paymentsPagination.total),
                  })
                }}
              </CardDescription>
            </div>
            <Badge v-if="props.statusFilter" variant="secondary">{{ props.statusFilter }}</Badge>
          </CardHeader>

          <CardContent class="grid gap-4">
            <div
              v-if="props.payments.length === 0"
              class="flex flex-col items-center gap-2 rounded-lg border border-dashed border-border px-6 py-10 text-center"
            >
              <ReceiptText class="size-6 text-muted-foreground" aria-hidden="true" />
              <p class="text-sm font-medium">{{ t('admin.billing.emptyPayments') }}</p>
              <p class="text-sm text-muted-foreground">{{ t('admin.billing.emptyHint') }}</p>
            </div>

            <Table v-else :caption="t('admin.billing.captionPayments')">
              <thead>
                <tr>
                  <th scope="col">{{ t('admin.billing.payment') }}</th>
                  <th scope="col">{{ t('admin.billing.account') }}</th>
                  <th scope="col">{{ t('admin.billing.provider') }}</th>
                  <th scope="col">{{ t('admin.billing.environment') }}</th>
                  <th scope="col">{{ t('admin.billing.kind') }}</th>
                  <th scope="col">{{ t('admin.billing.status') }}</th>
                  <th scope="col">
                    <span class="block text-end">{{ t('admin.billing.amount') }}</span>
                  </th>
                  <th scope="col">
                    <span class="block text-end">{{ t('admin.billing.refunded') }}</span>
                  </th>
                  <th scope="col">{{ t('admin.billing.paidAt') }}</th>
                  <th scope="col">{{ t('admin.billing.createdAt') }}</th>
                </tr>
              </thead>
              <tbody>
                <tr v-for="payment in props.payments" :key="payment.id">
                  <td>
                    <code class="font-mono text-xs">{{ payment.providerPaymentId }}</code>
                  </td>
                  <td>
                    <code class="break-all font-mono text-xs">{{ payment.accountId }}</code>
                  </td>
                  <td>{{ providerLabel(payment.provider) }}</td>
                  <td>
                    <Badge :variant="payment.environment === 'live' ? 'secondary' : 'outline'">
                      {{ environmentLabel(payment.environment) }}
                    </Badge>
                  </td>
                  <td>{{ paymentKindLabel(payment.kind) }}</td>
                  <td>
                    <Badge :variant="statusVariant(payment.status)">
                      {{ statusLabel(payment.status) }}
                    </Badge>
                  </td>
                  <td class="whitespace-nowrap text-end tabular-nums">
                    {{ money(payment.amountMinor, payment.currency) }}
                  </td>
                  <td class="whitespace-nowrap text-end tabular-nums">
                    {{ money(payment.refundedMinor, payment.currency) }}
                  </td>
                  <td class="whitespace-nowrap tabular-nums">
                    {{ formatDate(payment.paidAt) || t('admin.dash') }}
                  </td>
                  <td class="whitespace-nowrap tabular-nums">
                    {{ formatDate(payment.createdAt) || t('admin.dash') }}
                  </td>
                </tr>
              </tbody>
            </Table>

            <nav
              v-if="props.paymentsPagination.total > 0"
              class="flex flex-wrap items-center justify-between gap-3"
              :aria-label="t('admin.pagination.label')"
            >
              <p class="text-sm text-muted-foreground tabular-nums">
                {{
                  t('admin.pagination.range', {
                    from: formatNumber(rangeStart(props.paymentsPagination)),
                    to: formatNumber(rangeEnd(props.paymentsPagination)),
                    total: formatNumber(props.paymentsPagination.total),
                  })
                }}
              </p>
              <div class="flex items-center gap-2">
                <Button
                  variant="outline"
                  size="sm"
                  :disabled="!hasPrev"
                  :aria-label="t('admin.pagination.previous')"
                  @click="goToPage(currentPage - 1)"
                >
                  <ChevronLeft class="size-4" aria-hidden="true" />
                  {{ t('common.previous') }}
                </Button>
                <span class="text-sm text-muted-foreground tabular-nums">
                  {{
                    t('common.pageOf', {
                      current: currentPage,
                      last: maxTotalPages,
                    })
                  }}
                </span>
                <Button
                  variant="outline"
                  size="sm"
                  :disabled="!hasNext"
                  :aria-label="t('admin.pagination.next')"
                  @click="goToPage(currentPage + 1)"
                >
                  {{ t('common.next') }}
                  <ChevronRight class="size-4" aria-hidden="true" />
                </Button>
              </div>
            </nav>
          </CardContent>
        </Card>
      </template>

      <Dialog
        v-model:open="noteOpen"
        :title="t('admin.billing.noteTitle')"
        :description="t('admin.billing.noteDescription')"
      >
        <form class="grid gap-4" novalidate @submit.prevent="submitNote">
          <div class="grid gap-2">
            <Label for="billing-note-account">{{ t('admin.billing.noteAccountId') }}</Label>
            <Input
              id="billing-note-account"
              v-model="noteForm.accountId"
              type="text"
              name="accountId"
              class="font-mono"
              :placeholder="t('admin.billing.noteAccountIdPlaceholder')"
              autocomplete="off"
              spellcheck="false"
              required
            />
          </div>
          <div class="grid gap-2">
            <Label for="billing-note-subject">{{ t('admin.billing.noteSubject') }}</Label>
            <Input
              id="billing-note-subject"
              v-model="noteForm.subject"
              type="text"
              name="subject"
              :placeholder="t('admin.billing.noteSubjectPlaceholder')"
              required
            />
          </div>
          <div class="grid gap-2">
            <Label for="billing-note-note">{{ t('admin.billing.noteNote') }}</Label>
            <textarea
              id="billing-note-note"
              v-model="noteForm.note"
              name="note"
              rows="4"
              required
              :placeholder="t('admin.billing.notePlaceholder')"
              class="flex min-h-24 w-full rounded-md border border-input bg-background px-3 py-2 text-base text-foreground shadow-sm transition-colors placeholder:text-muted-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background disabled:cursor-not-allowed disabled:opacity-50 md:text-sm"
            />
          </div>
          <p v-if="noteError" class="text-sm font-medium text-destructive" role="alert">
            {{ noteError }}
          </p>
        </form>
        <template #footer>
          <Button variant="outline" @click="noteOpen = false">{{ t('common.cancel') }}</Button>
          <Button :disabled="noteForm.processing" @click="submitNote">
            {{ noteForm.processing ? t('admin.working') : t('admin.billing.noteSubmit') }}
          </Button>
        </template>
      </Dialog>
    </div>
  </AppLayout>
</template>
