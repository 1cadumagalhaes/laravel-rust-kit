<script setup lang="ts">
import { computed, ref } from 'vue';
import { Head, Link, router } from '@inertiajs/vue3';
import {
  CheckCircle2,
  ChevronLeft,
  ChevronRight,
  Search,
  ShieldBan,
  ShieldCheck,
  Users,
} from 'lucide-vue-next';
import Badge from '@/components/ui/Badge.vue';
import Button from '@/components/ui/Button.vue';
import Card from '@/components/ui/Card.vue';
import CardContent from '@/components/ui/CardContent.vue';
import CardDescription from '@/components/ui/CardDescription.vue';
import CardHeader from '@/components/ui/CardHeader.vue';
import CardTitle from '@/components/ui/CardTitle.vue';
import Input from '@/components/ui/Input.vue';
import Label from '@/components/ui/Label.vue';
import Switch from '@/components/ui/Switch.vue';
import Table from '@/components/ui/Table.vue';
import AppLayout from '@/layouts/AppLayout.vue';
import '@/lib/i18n-admin';
import { useI18n } from '@/composables/useI18n';
import type { AdminUserDto, AdminUsersPageProps } from '@/types/admin';

const props = defineProps<AdminUsersPageProps>();
const { t, formatDate, formatNumber } = useI18n();

const search = ref<string>(props.search ?? '');
const adminOnly = ref<boolean>(props.adminOnly);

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
  if (props.adminOnly) {
    query.adminOnly = 'true';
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
  if (adminOnly.value) {
    query.adminOnly = 'true';
  }
  router.get('/admin/users', query, { preserveScroll: true, preserveState: true });
}

function resetFilters(): void {
  search.value = '';
  adminOnly.value = false;
  router.get('/admin/users', {}, { preserveScroll: true, preserveState: true });
}

function goToPage(page: number): void {
  if (page < 1 || page > props.pagination.totalPages) {
    return;
  }
  router.get('/admin/users', appliedQuery(page), { preserveScroll: true, preserveState: true });
}

function userHref(user: AdminUserDto): string {
  return `/admin/users/${encodeURIComponent(user.id)}`;
}
</script>

<template>
  <AppLayout>
    <Head :title="t('admin.users.title')" />

    <div class="flex flex-col gap-6">
      <header class="grid gap-1">
        <h1 class="text-2xl font-semibold tracking-tight">{{ t('admin.users.title') }}</h1>
        <p class="text-sm text-muted-foreground">{{ t('admin.users.description') }}</p>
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
              <Label for="users-search">{{ t('admin.users.search') }}</Label>
              <Input
                id="users-search"
                v-model="search"
                type="search"
                name="search"
                :placeholder="t('admin.users.searchPlaceholder')"
                autocomplete="off"
              />
            </div>

            <div class="flex items-center gap-3 pb-1">
              <Switch id="users-admin-only" v-model="adminOnly" />
              <Label for="users-admin-only">{{ t('admin.users.adminOnly') }}</Label>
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
            <CardTitle as="h2">{{ t('admin.users.caption') }}</CardTitle>
            <CardDescription class="tabular-nums">
              {{ t('admin.pagination.total', { total: formatNumber(props.pagination.total) }) }}
            </CardDescription>
          </div>
          <Badge v-if="props.adminOnly" variant="secondary">
            <ShieldCheck class="size-3.5 shrink-0" aria-hidden="true" />
            {{ t('admin.users.adminOnlyBadge') }}
          </Badge>
        </CardHeader>

        <CardContent class="grid gap-4">
          <div
            v-if="props.users.length === 0"
            class="flex flex-col items-center gap-2 rounded-lg border border-dashed border-border px-6 py-10 text-center"
          >
            <Users class="size-6 text-muted-foreground" aria-hidden="true" />
            <p class="text-sm font-medium">{{ t('admin.users.empty') }}</p>
            <p class="text-sm text-muted-foreground">{{ t('admin.users.emptyHint') }}</p>
          </div>

          <Table v-else :caption="t('admin.users.caption')">
            <thead>
              <tr>
                <th scope="col">{{ t('admin.users.name') }}</th>
                <th scope="col">{{ t('admin.users.email') }}</th>
                <th scope="col">{{ t('admin.users.platformAdmin') }}</th>
                <th scope="col">
                  <span class="block text-end">{{ t('admin.users.accounts') }}</span>
                </th>
                <th scope="col">{{ t('admin.users.createdAt') }}</th>
                <th scope="col"><span class="sr-only">{{ t('common.actions') }}</span></th>
              </tr>
            </thead>
            <tbody>
              <tr v-for="user in props.users" :key="user.id">
                <td>
                  <div class="flex flex-wrap items-center gap-2">
                    <Link
                      :href="userHref(user)"
                      class="font-medium text-primary underline-offset-4 hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
                    >
                      {{ user.name }}
                    </Link>
                    <Badge v-if="user.anonymizedAt" variant="outline">
                      <ShieldBan class="size-3.5 shrink-0" aria-hidden="true" />
                      {{ t('admin.users.anonymized') }}
                    </Badge>
                  </div>
                </td>
                <td>
                  <div class="flex flex-wrap items-center gap-2">
                    <span class="break-all text-muted-foreground">{{ user.email }}</span>
                    <Badge
                      v-if="user.emailVerifiedAt"
                      variant="success"
                      :title="formatDate(user.emailVerifiedAt)"
                    >
                      <CheckCircle2 class="size-3.5 shrink-0" aria-hidden="true" />
                      {{ t('admin.users.verified') }}
                    </Badge>
                  </div>
                </td>
                <td>
                  <Badge v-if="user.isPlatformAdmin" variant="secondary">
                    <ShieldCheck class="size-3.5 shrink-0" aria-hidden="true" />
                    {{ t('admin.users.platformAdmin') }}
                  </Badge>
                  <span v-else class="text-muted-foreground">{{ t('admin.dash') }}</span>
                </td>
                <td class="text-end tabular-nums">{{ formatNumber(user.accountCount) }}</td>
                <td class="whitespace-nowrap tabular-nums">
                  {{ formatDate(user.createdAt) || t('admin.dash') }}
                </td>
                <td class="text-end">
                  <Link
                    :href="userHref(user)"
                    class="inline-flex min-h-10 items-center justify-center gap-2 whitespace-nowrap rounded-md border border-input bg-background px-3 py-1.5 text-sm font-medium text-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
                  >
                    {{ t('admin.actions.view') }}
                    <span class="sr-only">{{ user.name }}</span>
                  </Link>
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
