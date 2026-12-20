<script setup lang="ts">
import { computed, ref } from 'vue';
import { Head, router } from '@inertiajs/vue3';
import { Building2, ChevronLeft, ChevronRight, Search } from 'lucide-vue-next';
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
import '@/lib/i18n-admin';
import { useI18n } from '@/composables/useI18n';
import type { AdminAccountsPageProps } from '@/types/admin';

const ALL_KINDS = '__all__';

const props = defineProps<AdminAccountsPageProps>();
const { t, formatDate, formatNumber } = useI18n();

const search = ref<string>(props.search ?? '');
const kindFilter = ref<string>(props.kind ?? ALL_KINDS);

const kindOptions = computed<SelectOption[]>(() => [
  { value: ALL_KINDS, label: t('admin.filter.allKinds') },
  { value: 'personal', label: t('admin.kind.personal') },
  { value: 'organization', label: t('admin.kind.organization') },
]);

const hasPrev = computed(() => props.pagination.page > 1);
const hasNext = computed(() => props.pagination.page < props.pagination.totalPages);

const rangeStart = computed(() => {
  if (props.pagination.total === 0) {
    return 0;
  }
  return (props.pagination.page - 1) * props.pagination.perPage + 1;
});

const rangeEnd = computed(() => {
  if (props.pagination.total === 0) {
    return 0;
  }
  return Math.min(props.pagination.page * props.pagination.perPage, props.pagination.total);
});

function appliedQuery(page: number): Record<string, string> {
  const query: Record<string, string> = {};
  const term = (props.search ?? '').trim();
  if (term !== '') {
    query.search = term;
  }
  if (props.kind !== null && props.kind !== '') {
    query.kind = props.kind;
  }
  if (page > 1) {
    query.page = String(page);
  }
  return query;
}

function applyFilters(): void {
  const query: Record<string, string> = {};
  const term = search.value.trim();
  if (term !== '') {
    query.search = term;
  }
  if (kindFilter.value !== ALL_KINDS) {
    query.kind = kindFilter.value;
  }
  router.get('/admin/accounts', query, { preserveScroll: true, preserveState: true });
}

function resetFilters(): void {
  search.value = '';
  kindFilter.value = ALL_KINDS;
  router.get('/admin/accounts', {}, { preserveScroll: true, preserveState: true });
}

function goToPage(page: number): void {
  if (page < 1 || page > props.pagination.totalPages) {
    return;
  }
  router.get('/admin/accounts', appliedQuery(page), { preserveScroll: true, preserveState: true });
}

function kindLabel(kind: string): string {
  if (kind === 'personal' || kind === 'organization') {
    return t(`admin.kind.${kind}`);
  }
  return kind;
}

function kindVariant(kind: string): 'secondary' | 'outline' {
  return kind === 'organization' ? 'secondary' : 'outline';
}
</script>

<template>
  <AppLayout>
    <Head :title="t('admin.accounts.title')" />

    <div class="flex flex-col gap-6">
      <header class="grid gap-1">
        <h1 class="text-2xl font-semibold tracking-tight">{{ t('admin.accounts.title') }}</h1>
        <p class="text-sm text-muted-foreground">{{ t('admin.accounts.description') }}</p>
      </header>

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
              <Label for="accounts-search">{{ t('admin.accounts.search') }}</Label>
              <Input
                id="accounts-search"
                v-model="search"
                type="search"
                name="search"
                :placeholder="t('admin.accounts.searchPlaceholder')"
                autocomplete="off"
              />
            </div>

            <div class="grid gap-2 sm:w-52">
              <Label for="accounts-kind">{{ t('admin.accounts.kind') }}</Label>
              <Select
                id="accounts-kind"
                v-model="kindFilter"
                name="kind"
                :options="kindOptions"
                :aria-label="t('admin.accounts.kind')"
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

      <Card>
        <CardHeader class="flex flex-col gap-3 sm:flex-row sm:items-start sm:justify-between">
          <div class="grid gap-1.5">
            <CardTitle as="h2">{{ t('admin.accounts.caption') }}</CardTitle>
            <CardDescription class="tabular-nums">
              {{ t('admin.pagination.total', { total: formatNumber(props.pagination.total) }) }}
            </CardDescription>
          </div>
          <Badge v-if="props.kind" variant="secondary">
            <Building2 class="size-3.5 shrink-0" aria-hidden="true" />
            {{ kindLabel(props.kind) }}
          </Badge>
        </CardHeader>

        <CardContent class="grid gap-4">
          <div
            v-if="props.accounts.length === 0"
            class="flex flex-col items-center gap-2 rounded-lg border border-dashed border-border px-6 py-10 text-center"
          >
            <Building2 class="size-6 text-muted-foreground" aria-hidden="true" />
            <p class="text-sm font-medium">{{ t('admin.accounts.empty') }}</p>
            <p class="text-sm text-muted-foreground">{{ t('admin.accounts.emptyHint') }}</p>
          </div>

          <Table v-else :caption="t('admin.accounts.caption')">
            <thead>
              <tr>
                <th scope="col">{{ t('admin.accounts.name') }}</th>
                <th scope="col">{{ t('admin.accounts.slug') }}</th>
                <th scope="col">{{ t('admin.accounts.kind') }}</th>
                <th scope="col">{{ t('admin.accounts.owner') }}</th>
                <th scope="col">
                  <span class="block text-end">{{ t('admin.accounts.members') }}</span>
                </th>
                <th scope="col">{{ t('admin.accounts.createdAt') }}</th>
              </tr>
            </thead>
            <tbody>
              <tr v-for="account in props.accounts" :key="account.id">
                <td class="font-medium">{{ account.name }}</td>
                <td>
                  <code class="font-mono text-xs">{{ account.slug }}</code>
                </td>
                <td>
                  <Badge :variant="kindVariant(account.kind)">{{ kindLabel(account.kind) }}</Badge>
                </td>
                <td>
                  <span v-if="account.ownerEmail" class="break-all text-muted-foreground">
                    {{ account.ownerEmail }}
                  </span>
                  <span v-else class="text-muted-foreground">{{ t('admin.dash') }}</span>
                </td>
                <td class="text-end tabular-nums">{{ formatNumber(account.memberCount) }}</td>
                <td class="whitespace-nowrap tabular-nums">
                  {{ formatDate(account.createdAt) || t('admin.dash') }}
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
                  from: formatNumber(rangeStart),
                  to: formatNumber(rangeEnd),
                  total: formatNumber(props.pagination.total),
                })
              }}
            </p>
            <div class="flex items-center gap-2">
              <Button
                variant="outline"
                size="sm"
                :disabled="!hasPrev"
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
                :disabled="!hasNext"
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
    </div>
  </AppLayout>
</template>
