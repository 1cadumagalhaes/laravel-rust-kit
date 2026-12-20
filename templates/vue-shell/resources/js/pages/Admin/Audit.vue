<script setup lang="ts">
import { computed, ref } from 'vue';
import { Head, router } from '@inertiajs/vue3';
import { Braces, ChevronLeft, ChevronRight, ScrollText, Search } from 'lucide-vue-next';
import Button from '@/components/ui/Button.vue';
import Card from '@/components/ui/Card.vue';
import CardContent from '@/components/ui/CardContent.vue';
import CardDescription from '@/components/ui/CardDescription.vue';
import CardHeader from '@/components/ui/CardHeader.vue';
import CardTitle from '@/components/ui/CardTitle.vue';
import Dialog from '@/components/ui/Dialog.vue';
import Input from '@/components/ui/Input.vue';
import Label from '@/components/ui/Label.vue';
import Table from '@/components/ui/Table.vue';
import AppLayout from '@/layouts/AppLayout.vue';
import '@/lib/i18n-admin';
import { useI18n } from '@/composables/useI18n';
import type { AdminAuditPageProps, AuditEventDto } from '@/types/admin';

const UUID_PATTERN = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i;

const props = defineProps<AdminAuditPageProps>();
const { t, formatDate, formatNumber } = useI18n();

const action = ref<string>(props.filters.action ?? '');
const actorId = ref<string>(props.filters.actorId ?? '');
const accountId = ref<string>(props.filters.accountId ?? '');
const from = ref<string>(toDatetimeLocal(props.filters.from));
const to = ref<string>(toDatetimeLocal(props.filters.to));
const filterError = ref('');

const metadataOpen = ref(false);
const metadataEvent = ref<AuditEventDto | null>(null);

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

function toDatetimeLocal(iso: string | null): string {
  if (iso === null || iso === '') {
    return '';
  }
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) {
    return '';
  }
  const pad = (value: number): string => String(value).padStart(2, '0');
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}T${pad(date.getHours())}:${pad(date.getMinutes())}`;
}

function toIso(value: string): string | null {
  if (value.trim() === '') {
    return null;
  }
  const date = new Date(value);
  return Number.isNaN(date.getTime()) ? null : date.toISOString();
}

function isUuid(value: string): boolean {
  return UUID_PATTERN.test(value);
}

function appliedQuery(page: number): Record<string, string> {
  const query: Record<string, string> = {};
  const filters = props.filters;
  if (filters.action) {
    query.action = filters.action;
  }
  if (filters.actorId) {
    query.actorId = filters.actorId;
  }
  if (filters.accountId) {
    query.accountId = filters.accountId;
  }
  if (filters.targetType) {
    query.targetType = filters.targetType;
  }
  if (filters.targetId) {
    query.targetId = filters.targetId;
  }
  if (filters.from) {
    query.from = filters.from;
  }
  if (filters.to) {
    query.to = filters.to;
  }
  if (page > 1) {
    query.page = String(page);
  }
  return query;
}

function applyFilters(): void {
  filterError.value = '';
  const actionValue = action.value.trim();
  const actor = actorId.value.trim();
  const account = accountId.value.trim();
  if ((actor !== '' && !isUuid(actor)) || (account !== '' && !isUuid(account))) {
    filterError.value = t('admin.filter.invalidUuid');
    return;
  }
  const fromRaw = from.value.trim();
  const toRaw = to.value.trim();
  const fromIso = toIso(fromRaw);
  const toIsoValue = toIso(toRaw);
  if ((fromRaw !== '' && fromIso === null) || (toRaw !== '' && toIsoValue === null)) {
    filterError.value = t('admin.filter.invalidRange');
    return;
  }
  if (fromIso !== null && toIsoValue !== null && Date.parse(fromIso) > Date.parse(toIsoValue)) {
    filterError.value = t('admin.filter.invalidRange');
    return;
  }

  const query: Record<string, string> = {};
  if (actionValue !== '') {
    query.action = actionValue;
  }
  if (actor !== '') {
    query.actorId = actor;
  }
  if (account !== '') {
    query.accountId = account;
  }
  if (fromIso !== null) {
    query.from = fromIso;
  }
  if (toIsoValue !== null) {
    query.to = toIsoValue;
  }
  if (props.filters.targetType) {
    query.targetType = props.filters.targetType;
  }
  if (props.filters.targetId) {
    query.targetId = props.filters.targetId;
  }
  router.get('/admin/audit', query, { preserveScroll: true, preserveState: true });
}

function resetFilters(): void {
  action.value = '';
  actorId.value = '';
  accountId.value = '';
  from.value = '';
  to.value = '';
  filterError.value = '';
  router.get('/admin/audit', {}, { preserveScroll: true, preserveState: true });
}

function goToPage(page: number): void {
  if (page < 1 || page > props.pagination.totalPages) {
    return;
  }
  router.get('/admin/audit', appliedQuery(page), { preserveScroll: true, preserveState: true });
}

function openMetadata(event: AuditEventDto): void {
  metadataEvent.value = event;
  metadataOpen.value = true;
}

function hasMetadata(event: AuditEventDto): boolean {
  return Object.keys(event.metadata).length > 0;
}

function prettyMetadata(event: AuditEventDto): string {
  try {
    return JSON.stringify(event.metadata, null, 2);
  } catch {
    return '{}';
  }
}
</script>

<template>
  <AppLayout>
    <Head :title="t('admin.audit.title')" />

    <div class="flex flex-col gap-6">
      <header class="grid gap-1">
        <h1 class="text-2xl font-semibold tracking-tight">{{ t('admin.audit.title') }}</h1>
        <p class="text-sm text-muted-foreground">{{ t('admin.audit.description') }}</p>
      </header>

      <Card>
        <CardHeader>
          <CardTitle as="h2">{{ t('admin.filter.heading') }}</CardTitle>
        </CardHeader>
        <CardContent class="grid gap-3">
          <form class="grid gap-4" novalidate @submit.prevent="applyFilters">
            <div class="grid gap-4 sm:grid-cols-2 lg:grid-cols-4">
              <div class="grid gap-2 sm:col-span-2">
                <Label for="audit-action">{{ t('admin.filter.action') }}</Label>
                <Input
                  id="audit-action"
                  v-model="action"
                  type="text"
                  name="action"
                  class="font-mono"
                  :placeholder="t('admin.filter.actionPlaceholder')"
                  autocomplete="off"
                  spellcheck="false"
                />
              </div>
              <div class="grid gap-2">
                <Label for="audit-actor">{{ t('admin.filter.actorId') }}</Label>
                <Input
                  id="audit-actor"
                  v-model="actorId"
                  type="text"
                  name="actorId"
                  class="font-mono"
                  :placeholder="t('admin.filter.uuidPlaceholder')"
                  autocomplete="off"
                  spellcheck="false"
                />
              </div>
              <div class="grid gap-2">
                <Label for="audit-account">{{ t('admin.filter.accountId') }}</Label>
                <Input
                  id="audit-account"
                  v-model="accountId"
                  type="text"
                  name="accountId"
                  class="font-mono"
                  :placeholder="t('admin.filter.uuidPlaceholder')"
                  autocomplete="off"
                  spellcheck="false"
                />
              </div>
              <div class="grid gap-2">
                <Label for="audit-from">{{ t('admin.filter.from') }}</Label>
                <Input
                  id="audit-from"
                  v-model="from"
                  type="datetime-local"
                  name="from"
                />
              </div>
              <div class="grid gap-2">
                <Label for="audit-to">{{ t('admin.filter.to') }}</Label>
                <Input id="audit-to" v-model="to" type="datetime-local" name="to" />
              </div>
            </div>

            <p v-if="filterError" class="text-sm font-medium text-destructive" role="alert">
              {{ filterError }}
            </p>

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
        <CardHeader class="flex flex-col gap-3 sm:flex-row sm:items-start sm:justify-between">
          <div class="grid gap-1.5">
            <CardTitle as="h2">{{ t('admin.audit.caption') }}</CardTitle>
            <CardDescription class="tabular-nums">
              {{ t('admin.pagination.total', { total: formatNumber(props.pagination.total) }) }}
            </CardDescription>
          </div>
        </CardHeader>

        <CardContent class="grid gap-4">
          <div
            v-if="props.events.length === 0"
            class="flex flex-col items-center gap-2 rounded-lg border border-dashed border-border px-6 py-10 text-center"
          >
            <ScrollText class="size-6 text-muted-foreground" aria-hidden="true" />
            <p class="text-sm font-medium">{{ t('admin.audit.empty') }}</p>
          </div>

          <Table v-else :caption="t('admin.audit.caption')">
            <thead>
              <tr>
                <th scope="col">{{ t('admin.audit.occurredAt') }}</th>
                <th scope="col">{{ t('admin.audit.action') }}</th>
                <th scope="col">{{ t('admin.audit.actor') }}</th>
                <th scope="col">{{ t('admin.audit.account') }}</th>
                <th scope="col">{{ t('admin.audit.target') }}</th>
                <th scope="col"><span class="sr-only">{{ t('admin.audit.metadata') }}</span></th>
              </tr>
            </thead>
            <tbody>
              <tr v-for="event in props.events" :key="event.id">
                <td class="whitespace-nowrap tabular-nums">
                  {{ formatDate(event.occurredAt) || t('admin.dash') }}
                </td>
                <td>
                  <code class="break-all font-mono text-xs">{{ event.action }}</code>
                </td>
                <td>
                  <code v-if="event.actorId" class="break-all font-mono text-xs">
                    {{ event.actorId }}
                  </code>
                  <span v-else class="text-muted-foreground">{{ t('admin.dash') }}</span>
                </td>
                <td>
                  <code v-if="event.accountId" class="break-all font-mono text-xs">
                    {{ event.accountId }}
                  </code>
                  <span v-else class="text-muted-foreground">{{ t('admin.dash') }}</span>
                </td>
                <td>
                  <span v-if="event.targetType || event.targetId" class="flex flex-col gap-0.5">
                    <span v-if="event.targetType" class="text-xs text-muted-foreground">
                      {{ event.targetType }}
                    </span>
                    <code v-if="event.targetId" class="break-all font-mono text-xs">
                      {{ event.targetId }}
                    </code>
                  </span>
                  <span v-else class="text-muted-foreground">{{ t('admin.dash') }}</span>
                </td>
                <td class="text-end">
                  <Button variant="outline" size="sm" @click="openMetadata(event)">
                    <Braces class="size-4" aria-hidden="true" />
                    {{ t('admin.audit.viewMetadata') }}
                    <span class="sr-only">{{ event.action }}</span>
                  </Button>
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

      <Dialog v-model:open="metadataOpen" :title="t('admin.audit.metadataTitle')">
        <div class="grid gap-3">
          <p class="text-sm text-muted-foreground">
            {{
              t('admin.audit.metadataDescription', {
                action: metadataEvent?.action ?? '',
              })
            }}
          </p>
          <pre
            v-if="metadataEvent && hasMetadata(metadataEvent)"
            class="max-h-96 overflow-auto whitespace-pre-wrap break-words rounded-md border border-border bg-muted p-3 font-mono text-xs"
            tabindex="0"
            :aria-label="t('admin.audit.metadataCaption')"
          >{{ prettyMetadata(metadataEvent) }}</pre>
          <p v-else class="text-sm text-muted-foreground">
            {{ t('admin.audit.metadataEmpty') }}
          </p>
        </div>
        <template #footer>
          <Button variant="outline" @click="metadataOpen = false">{{ t('admin.close') }}</Button>
        </template>
      </Dialog>
    </div>
  </AppLayout>
</template>
