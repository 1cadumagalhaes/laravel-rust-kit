<script setup lang="ts">
import { computed, ref, watch } from 'vue';
import { Head, router } from '@inertiajs/vue3';
import {
  ChevronLeft,
  ChevronRight,
  Download,
  Inbox,
  Search,
  TriangleAlert,
  Users,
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
import Input from '@/components/ui/Input.vue';
import Label from '@/components/ui/Label.vue';
import Select from '@/components/ui/Select.vue';
import Table from '@/components/ui/Table.vue';
import type { SelectOption } from '@/components/ui';
import AppLayout from '@/layouts/AppLayout.vue';
import { useI18n } from '@/composables/useI18n';
import type { AdminLeadsPageProps, PaginationMeta } from '@/types/admin';

type BadgeVariant = 'default' | 'secondary' | 'destructive' | 'outline' | 'success' | 'warning' | 'info';

const ALL_STATUSES = '__all__';

const props = defineProps<AdminLeadsPageProps>();
const { t, formatDate, formatMoney, formatNumber } = useI18n();

const searchInput = ref<string>(props.search ?? '');
const statusInput = ref<string>(props.statusFilter ?? ALL_STATUSES);

watch(
  () => [props.search, props.statusFilter] as const,
  ([nextSearch, nextStatus]) => {
    searchInput.value = nextSearch ?? '';
    statusInput.value = nextStatus && nextStatus.trim() !== '' ? nextStatus : ALL_STATUSES;
  },
);

const statusOptions = computed<SelectOption[]>(() => [
  { value: ALL_STATUSES, label: t('admin.leads.filter.allStatuses') },
  { value: 'pending', label: t('admin.leads.status.pending') },
  { value: 'granted', label: t('admin.leads.status.granted') },
  { value: 'paid', label: t('admin.leads.status.paid') },
  { value: 'failed', label: t('admin.leads.status.failed') },
]);

const inferredCurrency = computed<string>(
  () =>
    props.leads.find((lead) => lead.status === 'paid')?.currency ??
    props.leads[0]?.currency ??
    'USD',
);

const exportHref = computed<string>(() => {
  const params = new URLSearchParams();
  const search = (props.search ?? '').trim();
  if (search !== '') {
    params.set('q', search);
  }
  const status = (props.statusFilter ?? '').trim();
  if (status !== '') {
    params.set('status', status);
  }
  const query = params.toString();
  return query === '' ? '/admin/leads/export.csv' : `/admin/leads/export.csv?${query}`;
});

function statusLabel(status: string): string {
  switch (status) {
    case 'pending':
      return t('admin.leads.status.pending');
    case 'granted':
      return t('admin.leads.status.granted');
    case 'paid':
      return t('admin.leads.status.paid');
    case 'failed':
      return t('admin.leads.status.failed');
    default:
      return status.replace(/_/g, ' ');
  }
}

function statusVariant(status: string): BadgeVariant {
  if (status === 'paid' || status === 'granted') {
    return 'success';
  }
  if (status === 'pending') {
    return 'warning';
  }
  if (status === 'failed') {
    return 'destructive';
  }
  return 'outline';
}

function pricingModeLabel(mode: string): string {
  switch (mode) {
    case 'fixed':
      return t('admin.leads.pricingMode.fixed');
    case 'pay_what_you_want':
      return t('admin.leads.pricingMode.pay_what_you_want');
    default:
      return mode.replace(/_/g, ' ');
  }
}

function providerLabel(provider: string | null): string {
  if (!provider || provider.trim() === '') {
    return t('admin.dash');
  }
  switch (provider) {
    case 'stripe':
      return t('admin.provider.stripe');
    case 'polar':
      return t('admin.provider.polar');
    case 'abacate_pay':
      return t('admin.provider.abacate_pay');
    case 'woovi':
      return t('admin.provider.woovi');
    default:
      return provider;
  }
}

function rangeStart(meta: PaginationMeta): number {
  return meta.total === 0 ? 0 : (meta.page - 1) * meta.perPage + 1;
}

function rangeEnd(meta: PaginationMeta): number {
  return meta.total === 0 ? 0 : Math.min(meta.page * meta.perPage, meta.total);
}

function appliedQuery(page: number): Record<string, string> {
  const query: Record<string, string> = {};
  const search = (props.search ?? '').trim();
  if (search !== '') {
    query.q = search;
  }
  const status = (props.statusFilter ?? '').trim();
  if (status !== '') {
    query.status = status;
  }
  if (page > 1) {
    query.page = String(page);
  }
  return query;
}

function applyFilters(): void {
  const query: Record<string, string> = {};
  const search = searchInput.value.trim();
  if (search !== '') {
    query.q = search;
  }
  if (statusInput.value !== ALL_STATUSES) {
    query.status = statusInput.value;
  }
  router.get('/admin/leads', query, { preserveScroll: true, preserveState: true });
}

function resetFilters(): void {
  searchInput.value = '';
  statusInput.value = ALL_STATUSES;
  router.get('/admin/leads', {}, { preserveScroll: true, preserveState: true });
}

function goToPage(page: number): void {
  if (page < 1 || page > props.pagination.totalPages) {
    return;
  }
  router.get('/admin/leads', appliedQuery(page), { preserveScroll: true, preserveState: true });
}
</script>

<template>
  <AppLayout>
    <Head :title="t('admin.leads.title')" />

    <div class="flex flex-col gap-6">
      <header class="flex flex-col gap-3 sm:flex-row sm:items-start sm:justify-between">
        <div class="grid gap-1">
          <h1 class="text-2xl font-semibold tracking-tight">{{ t('admin.leads.title') }}</h1>
          <p class="text-sm text-muted-foreground">{{ t('admin.leads.description') }}</p>
        </div>
        <a
          v-if="props.available && props.canExport"
          :href="exportHref"
          download="leads.csv"
          class="inline-flex min-h-10 items-center justify-center gap-2 whitespace-nowrap rounded-md border border-input bg-background px-4 py-2 text-sm font-medium text-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
        >
          <Download class="size-4" aria-hidden="true" />
          {{ t('admin.leads.exportCsv') }}
        </a>
      </header>

      <Alert v-if="!props.available" variant="warning" role="status">
        <TriangleAlert class="mt-0.5 size-5 shrink-0 text-warning" aria-hidden="true" />
        <AlertDescription class="text-foreground/90">
          {{ t('admin.leads.unavailable') }}
        </AlertDescription>
      </Alert>

      <template v-else>
        <div class="grid gap-4 sm:grid-cols-2 lg:grid-cols-4">
          <Card>
            <CardHeader class="pb-2">
              <CardDescription>{{ t('admin.leads.kpi.total') }}</CardDescription>
            </CardHeader>
            <CardContent>
              <p class="text-2xl font-semibold tracking-tight tabular-nums">
                {{ formatNumber(props.totalLeads) }}
              </p>
            </CardContent>
          </Card>

          <Card>
            <CardHeader class="pb-2">
              <CardDescription>{{ t('admin.leads.kpi.granted') }}</CardDescription>
            </CardHeader>
            <CardContent>
              <p class="text-2xl font-semibold tracking-tight tabular-nums">
                {{ formatNumber(props.grantedCount) }}
              </p>
            </CardContent>
          </Card>

          <Card>
            <CardHeader class="pb-2">
              <CardDescription>{{ t('admin.leads.kpi.paid') }}</CardDescription>
            </CardHeader>
            <CardContent>
              <p class="text-2xl font-semibold tracking-tight tabular-nums">
                {{ formatNumber(props.paidCount) }}
              </p>
            </CardContent>
          </Card>

          <Card>
            <CardHeader class="pb-2">
              <CardDescription>{{ t('admin.leads.kpi.revenue') }}</CardDescription>
            </CardHeader>
            <CardContent>
              <p class="text-2xl font-semibold tracking-tight tabular-nums">
                {{
                  formatMoney({
                    minorUnits: props.totalRevenueMinor,
                    currency: inferredCurrency,
                  })
                }}
              </p>
            </CardContent>
          </Card>
        </div>

        <Card>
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
                <Label for="leads-search">{{ t('admin.leads.filter.searchLabel') }}</Label>
                <Input
                  id="leads-search"
                  v-model="searchInput"
                  type="search"
                  name="q"
                  :placeholder="t('admin.leads.filter.searchPlaceholder')"
                  autocomplete="off"
                />
              </div>
              <div class="grid min-w-0 gap-2 sm:w-52">
                <Label for="leads-status">{{ t('admin.leads.filter.statusLabel') }}</Label>
                <Select
                  id="leads-status"
                  v-model="statusInput"
                  :options="statusOptions"
                  name="status"
                />
              </div>
              <div class="flex flex-wrap items-center gap-2">
                <Button type="submit">
                  <Search class="size-4" aria-hidden="true" />
                  {{ t('admin.actions.apply') }}
                </Button>
                <Button variant="outline" @click="resetFilters">
                  {{ t('admin.actions.reset') }}
                </Button>
              </div>
            </form>
          </CardContent>
        </Card>

        <Card>
          <CardHeader>
            <CardTitle as="h2" class="flex items-center gap-2">
              <Users class="size-4 text-muted-foreground" aria-hidden="true" />
              {{ t('admin.leads.caption') }}
            </CardTitle>
            <CardDescription class="tabular-nums">
              {{ t('admin.pagination.total', { total: formatNumber(props.pagination.total) }) }}
            </CardDescription>
          </CardHeader>

          <CardContent class="grid gap-4">
            <div
              v-if="props.leads.length === 0"
              class="flex flex-col items-center gap-2 rounded-lg border border-dashed border-border px-6 py-10 text-center"
            >
              <Inbox class="size-6 text-muted-foreground" aria-hidden="true" />
              <p class="text-sm font-medium">{{ t('admin.leads.empty') }}</p>
              <p class="text-sm text-muted-foreground">{{ t('admin.leads.emptyHint') }}</p>
            </div>

            <Table v-else :caption="t('admin.leads.caption')">
              <thead>
                <tr>
                  <th scope="col">{{ t('admin.leads.col.email') }}</th>
                  <th scope="col">{{ t('admin.leads.col.name') }}</th>
                  <th scope="col">{{ t('admin.leads.col.plan') }}</th>
                  <th scope="col">
                    <span class="block text-end">{{ t('admin.leads.col.amount') }}</span>
                  </th>
                  <th scope="col">{{ t('admin.leads.col.pricingMode') }}</th>
                  <th scope="col">{{ t('admin.leads.col.provider') }}</th>
                  <th scope="col">{{ t('admin.leads.col.status') }}</th>
                  <th scope="col">{{ t('admin.leads.col.marketing') }}</th>
                  <th scope="col">{{ t('admin.leads.col.createdAt') }}</th>
                </tr>
              </thead>
              <tbody>
                <tr v-for="lead in props.leads" :key="lead.id">
                  <td class="whitespace-nowrap font-medium">{{ lead.email }}</td>
                  <td class="whitespace-nowrap">
                    {{ lead.name && lead.name.trim() !== '' ? lead.name : t('admin.dash') }}
                  </td>
                  <td class="whitespace-nowrap font-mono text-xs">{{ lead.planCode }}</td>
                  <td class="whitespace-nowrap text-end tabular-nums">
                    {{
                      formatMoney({
                        minorUnits: lead.amountMinor,
                        currency: lead.currency,
                      })
                    }}
                  </td>
                  <td class="whitespace-nowrap">
                    <Badge variant="outline">{{ pricingModeLabel(lead.pricingMode) }}</Badge>
                  </td>
                  <td class="whitespace-nowrap">{{ providerLabel(lead.provider) }}</td>
                  <td class="whitespace-nowrap">
                    <Badge :variant="statusVariant(lead.status)">
                      {{ statusLabel(lead.status) }}
                    </Badge>
                  </td>
                  <td class="whitespace-nowrap">
                    <Badge :variant="lead.marketingConsent ? 'success' : 'secondary'">
                      {{
                        lead.marketingConsent
                          ? t('admin.leads.marketingYes')
                          : t('admin.leads.marketingNo')
                      }}
                    </Badge>
                  </td>
                  <td class="whitespace-nowrap tabular-nums">
                    {{ formatDate(lead.createdAt) || t('admin.dash') }}
                  </td>
                </tr>
              </tbody>
            </Table>

            <nav
              v-if="props.pagination.total > 0"
              class="flex flex-wrap items-center justify-between gap-3"
              :aria-label="t('admin.pagination.label')"
            >
              <p class="text-sm text-muted-foreground tabular-nums">
                {{
                  t('admin.pagination.range', {
                    from: formatNumber(rangeStart(props.pagination)),
                    to: formatNumber(rangeEnd(props.pagination)),
                    total: formatNumber(props.pagination.total),
                  })
                }}
              </p>
              <div class="flex items-center gap-2">
                <Button
                  variant="outline"
                  size="sm"
                  :disabled="props.pagination.page <= 1"
                  :aria-label="t('admin.pagination.previous')"
                  @click="goToPage(props.pagination.page - 1)"
                >
                  <ChevronLeft class="size-4" aria-hidden="true" />
                  {{ t('common.previous') }}
                </Button>
                <span class="text-sm text-muted-foreground tabular-nums">
                  {{
                    t('common.pageOf', {
                      current: props.pagination.page,
                      last: props.pagination.totalPages,
                    })
                  }}
                </span>
                <Button
                  variant="outline"
                  size="sm"
                  :disabled="props.pagination.page >= props.pagination.totalPages"
                  :aria-label="t('admin.pagination.next')"
                  @click="goToPage(props.pagination.page + 1)"
                >
                  {{ t('common.next') }}
                  <ChevronRight class="size-4" aria-hidden="true" />
                </Button>
              </div>
            </nav>
          </CardContent>
        </Card>
      </template>
    </div>
  </AppLayout>
</template>
