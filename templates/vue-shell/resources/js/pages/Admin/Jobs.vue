<script setup lang="ts">
import { computed, ref } from 'vue';
import { Head, router } from '@inertiajs/vue3';
import {
  CheckCircle2,
  ChevronLeft,
  ChevronRight,
  Eye,
  Inbox,
  ListChecks,
  Loader2,
  RotateCcw,
  Search,
  ServerCrash,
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
import Table from '@/components/ui/Table.vue';
import Tabs from '@/components/ui/Tabs.vue';
import type { TabItem } from '@/components/ui';
import AppLayout from '@/layouts/AppLayout.vue';
import { useI18n } from '@/composables/useI18n';
import { csrfHeaders, extractErrorMessage } from '@/lib/webauthn';
import type {
  AdminFailedJobDto,
  AdminJobsPageProps,
  PaginationMeta,
} from '@/types/admin';

const props = defineProps<AdminJobsPageProps>();
const { t, formatDate, formatNumber } = useI18n();

const activeTab = ref<string>('queued');
const queueInput = ref<string>(props.queueFilter ?? '');
const errorOpen = ref(false);
const errorJob = ref<AdminFailedJobDto | null>(null);
const retryDialogOpen = ref(false);
const pendingRetryJob = ref<AdminFailedJobDto | null>(null);
const retryingJobId = ref<string | null>(null);
const retrySuccess = ref('');
const retryError = ref('');

const tabs = computed<TabItem[]>(() => [
  {
    value: 'queued',
    label: t('admin.jobs.tabs.queued', {
      count: formatNumber(props.jobsPagination.total),
    }),
  },
  {
    value: 'failed',
    label: t('admin.jobs.tabs.failed', {
      count: formatNumber(props.failedJobsPagination.total),
    }),
  },
]);

function rangeStart(meta: PaginationMeta): number {
  return meta.total === 0 ? 0 : (meta.page - 1) * meta.perPage + 1;
}

function rangeEnd(meta: PaginationMeta): number {
  return meta.total === 0 ? 0 : Math.min(meta.page * meta.perPage, meta.total);
}

function appliedQuery(page: number): Record<string, string> {
  const query: Record<string, string> = {};
  const queue = (props.queueFilter ?? '').trim();
  if (queue !== '') {
    query.queue = queue;
  }
  if (page > 1) {
    query.page = String(page);
  }
  return query;
}

function applyQueue(): void {
  const query: Record<string, string> = {};
  const queue = queueInput.value.trim();
  if (queue !== '') {
    query.queue = queue;
  }
  router.get('/admin/jobs', query, { preserveScroll: true, preserveState: true });
}

function resetQueue(): void {
  queueInput.value = '';
  router.get('/admin/jobs', {}, { preserveScroll: true, preserveState: true });
}

function goToPage(page: number, totalPages: number): void {
  if (page < 1 || page > totalPages) {
    return;
  }
  router.get('/admin/jobs', appliedQuery(page), { preserveScroll: true, preserveState: true });
}

function openError(job: AdminFailedJobDto): void {
  errorJob.value = job;
  errorOpen.value = true;
}

function openRetryDialog(job: AdminFailedJobDto): void {
  retrySuccess.value = '';
  retryError.value = '';
  pendingRetryJob.value = job;
  retryDialogOpen.value = true;
}

async function confirmRetry(): Promise<void> {
  const job = pendingRetryJob.value;
  if (!job || retryingJobId.value !== null) {
    return;
  }
  retryingJobId.value = job.jobId;
  retrySuccess.value = '';
  retryError.value = '';
  try {
    const response = await fetch(`/admin/jobs/${encodeURIComponent(job.jobId)}/retry`, {
      method: 'POST',
      credentials: 'same-origin',
      headers: csrfHeaders(),
      body: JSON.stringify({}),
    });
    let payload: unknown = null;
    try {
      payload = await response.json();
    } catch {
      payload = null;
    }
    if (!response.ok) {
      retryError.value = extractErrorMessage(
        payload,
        t('admin.jobs.retryError', { jobId: job.jobId }),
      );
      retryDialogOpen.value = false;
      return;
    }
    retryDialogOpen.value = false;
    pendingRetryJob.value = null;
    retrySuccess.value = t('admin.jobs.retrySuccess', { jobId: job.jobId });
    router.reload({
      only: ['jobs', 'failedJobs', 'jobsPagination', 'failedJobsPagination'],
      preserveScroll: true,
      preserveState: true,
    });
  } catch {
    retryError.value = t('admin.jobs.retryError', { jobId: job.jobId });
    retryDialogOpen.value = false;
  } finally {
    retryingJobId.value = null;
  }
}
</script>

<template>
  <AppLayout>
    <Head :title="t('admin.jobs.title')" />

    <div class="flex flex-col gap-6">
      <header class="grid gap-1">
        <h1 class="text-2xl font-semibold tracking-tight">{{ t('admin.jobs.title') }}</h1>
        <p class="text-sm text-muted-foreground">{{ t('admin.jobs.description') }}</p>
      </header>

      <Card>
        <CardHeader>
          <CardTitle as="h2">{{ t('admin.filter.heading') }}</CardTitle>
        </CardHeader>
        <CardContent>
          <form
            class="flex flex-col gap-4 sm:flex-row sm:flex-wrap sm:items-end"
            novalidate
            @submit.prevent="applyQueue"
          >
            <div class="grid min-w-0 flex-1 gap-2 sm:min-w-64">
              <Label for="jobs-queue">{{ t('admin.filter.queue') }}</Label>
              <Input
                id="jobs-queue"
                v-model="queueInput"
                type="text"
                name="queue"
                :placeholder="t('admin.filter.queuePlaceholder')"
                autocomplete="off"
                spellcheck="false"
              />
            </div>
            <div class="flex flex-wrap items-center gap-2">
              <Button type="submit">
                <Search class="size-4" aria-hidden="true" />
                {{ t('admin.actions.apply') }}
              </Button>
              <Button variant="outline" @click="resetQueue">
                {{ t('admin.actions.reset') }}
              </Button>
            </div>
          </form>
        </CardContent>
      </Card>

      <Tabs v-model="activeTab" :tabs="tabs">
        <template #tab-queued>
          <Alert v-if="!props.jobsAvailable" variant="warning" role="status">
            <TriangleAlert class="mt-0.5 size-5 shrink-0 text-warning" aria-hidden="true" />
            <AlertDescription class="text-foreground/90">
              {{ t('admin.jobs.jobsUnavailable') }}
            </AlertDescription>
          </Alert>

          <Card v-else>
            <CardHeader>
              <CardTitle as="h2" class="flex items-center gap-2">
                <ListChecks class="size-4 text-muted-foreground" aria-hidden="true" />
                {{ t('admin.jobs.captionQueued') }}
              </CardTitle>
              <CardDescription class="tabular-nums">
                {{ t('admin.pagination.total', { total: formatNumber(props.jobsPagination.total) }) }}
              </CardDescription>
            </CardHeader>

            <CardContent class="grid gap-4">
              <div
                v-if="props.jobs.length === 0"
                class="flex flex-col items-center gap-2 rounded-lg border border-dashed border-border px-6 py-10 text-center"
              >
                <Inbox class="size-6 text-muted-foreground" aria-hidden="true" />
                <p class="text-sm font-medium">{{ t('admin.jobs.emptyQueued') }}</p>
              </div>

              <Table v-else :caption="t('admin.jobs.captionQueued')">
                <thead>
                  <tr>
                    <th scope="col">{{ t('admin.jobs.jobId') }}</th>
                    <th scope="col">{{ t('admin.jobs.queue') }}</th>
                    <th scope="col">
                      <span class="block text-end">{{ t('admin.jobs.attempts') }}</span>
                    </th>
                    <th scope="col">{{ t('admin.jobs.reservedAt') }}</th>
                    <th scope="col">{{ t('admin.jobs.availableAt') }}</th>
                    <th scope="col">{{ t('admin.jobs.createdAt') }}</th>
                  </tr>
                </thead>
                <tbody>
                  <tr v-for="job in props.jobs" :key="job.id">
                    <td class="whitespace-nowrap font-mono text-xs tabular-nums">#{{ job.id }}</td>
                    <td>
                      <Badge variant="outline">{{ job.queue }}</Badge>
                    </td>
                    <td class="text-end tabular-nums">{{ formatNumber(job.attempts) }}</td>
                    <td class="whitespace-nowrap tabular-nums">
                      {{ formatDate(job.reservedAt) || t('admin.dash') }}
                    </td>
                    <td class="whitespace-nowrap tabular-nums">
                      {{ formatDate(job.availableAt) || t('admin.dash') }}
                    </td>
                    <td class="whitespace-nowrap tabular-nums">
                      {{ formatDate(job.createdAt) || t('admin.dash') }}
                    </td>
                  </tr>
                </tbody>
              </Table>

              <nav
                v-if="props.jobsPagination.total > 0"
                class="flex flex-wrap items-center justify-between gap-3"
                :aria-label="t('admin.pagination.label')"
              >
                <p class="text-sm text-muted-foreground tabular-nums">
                  {{
                    t('admin.pagination.range', {
                      from: formatNumber(rangeStart(props.jobsPagination)),
                      to: formatNumber(rangeEnd(props.jobsPagination)),
                      total: formatNumber(props.jobsPagination.total),
                    })
                  }}
                </p>
                <div class="flex items-center gap-2">
                  <Button
                    variant="outline"
                    size="sm"
                    :disabled="props.jobsPagination.page <= 1"
                    :aria-label="t('admin.pagination.previous')"
                    @click="goToPage(props.jobsPagination.page - 1, props.jobsPagination.totalPages)"
                  >
                    <ChevronLeft class="size-4" aria-hidden="true" />
                    {{ t('common.previous') }}
                  </Button>
                  <span class="text-sm text-muted-foreground tabular-nums">
                    {{
                      t('common.pageOf', {
                        current: props.jobsPagination.page,
                        last: props.jobsPagination.totalPages,
                      })
                    }}
                  </span>
                  <Button
                    variant="outline"
                    size="sm"
                    :disabled="props.jobsPagination.page >= props.jobsPagination.totalPages"
                    :aria-label="t('admin.pagination.next')"
                    @click="goToPage(props.jobsPagination.page + 1, props.jobsPagination.totalPages)"
                  >
                    {{ t('common.next') }}
                    <ChevronRight class="size-4" aria-hidden="true" />
                  </Button>
                </div>
              </nav>
            </CardContent>
          </Card>
        </template>

        <template #tab-failed>
          <Alert v-if="!props.failedJobsAvailable" variant="warning" role="status">
            <TriangleAlert class="mt-0.5 size-5 shrink-0 text-warning" aria-hidden="true" />
            <AlertDescription class="text-foreground/90">
              {{ t('admin.jobs.failedUnavailable') }}
            </AlertDescription>
          </Alert>

          <Card v-else>
            <CardHeader>
              <CardTitle as="h2" class="flex items-center gap-2">
                <ServerCrash class="size-4 text-muted-foreground" aria-hidden="true" />
                {{ t('admin.jobs.captionFailed') }}
              </CardTitle>
              <CardDescription class="tabular-nums">
                {{
                  t('admin.pagination.total', {
                    total: formatNumber(props.failedJobsPagination.total),
                  })
                }}
              </CardDescription>
            </CardHeader>

            <CardContent class="grid gap-4">
              <Alert v-if="retrySuccess" variant="success" role="status">
                <CheckCircle2 class="mt-0.5 size-5 shrink-0 text-success" aria-hidden="true" />
                <AlertDescription class="text-foreground/90">{{ retrySuccess }}</AlertDescription>
              </Alert>

              <Alert v-if="retryError" variant="destructive" role="alert">
                <TriangleAlert class="mt-0.5 size-5 shrink-0 text-destructive" aria-hidden="true" />
                <AlertDescription class="text-foreground/90">{{ retryError }}</AlertDescription>
              </Alert>

              <div
                v-if="props.failedJobs.length === 0"
                class="flex flex-col items-center gap-2 rounded-lg border border-dashed border-border px-6 py-10 text-center"
              >
                <Inbox class="size-6 text-muted-foreground" aria-hidden="true" />
                <p class="text-sm font-medium">{{ t('admin.jobs.emptyFailed') }}</p>
              </div>

              <Table v-else :caption="t('admin.jobs.captionFailed')">
                <thead>
                  <tr>
                    <th scope="col">{{ t('admin.jobs.jobId') }}</th>
                    <th scope="col">{{ t('admin.jobs.failedJobId') }}</th>
                    <th scope="col">{{ t('admin.jobs.connection') }}</th>
                    <th scope="col">{{ t('admin.jobs.queue') }}</th>
                    <th scope="col">{{ t('admin.jobs.errorSummary') }}</th>
                    <th scope="col">{{ t('admin.jobs.failedAt') }}</th>
                    <th v-if="props.canRetry" scope="col">{{ t('admin.jobs.colActions') }}</th>
                  </tr>
                </thead>
                <tbody>
                  <tr v-for="job in props.failedJobs" :key="job.id">
                    <td class="whitespace-nowrap font-mono text-xs tabular-nums">#{{ job.id }}</td>
                    <td>
                      <code class="break-all font-mono text-xs">{{ job.jobId }}</code>
                    </td>
                    <td>{{ job.connection }}</td>
                    <td>
                      <Badge variant="outline">{{ job.queue }}</Badge>
                    </td>
                    <td>
                      <div v-if="job.errorSummary" class="flex flex-col items-start gap-1">
                        <p
                          class="line-clamp-2 max-w-md whitespace-pre-wrap break-words text-xs text-muted-foreground"
                        >
                          {{ job.errorSummary }}
                        </p>
                        <Button variant="outline" size="sm" @click="openError(job)">
                          <Eye class="size-4" aria-hidden="true" />
                          {{ t('admin.jobs.viewError') }}
                          <span class="sr-only">{{ job.jobId }}</span>
                        </Button>
                      </div>
                      <span v-else class="text-muted-foreground">{{ t('admin.dash') }}</span>
                    </td>
                    <td class="whitespace-nowrap tabular-nums">
                      {{ formatDate(job.failedAt) || t('admin.dash') }}
                    </td>
                    <td v-if="props.canRetry" class="whitespace-nowrap">
                      <Button
                        variant="outline"
                        size="sm"
                        :disabled="retryingJobId !== null"
                        @click="openRetryDialog(job)"
                      >
                        <Loader2
                          v-if="retryingJobId === job.jobId"
                          class="size-4 animate-spin"
                          aria-hidden="true"
                        />
                        <RotateCcw v-else class="size-4" aria-hidden="true" />
                        {{
                          retryingJobId === job.jobId
                            ? t('admin.jobs.retrying')
                            : t('admin.jobs.retry')
                        }}
                        <span class="sr-only">{{ job.jobId }}</span>
                      </Button>
                    </td>
                  </tr>
                </tbody>
              </Table>

              <nav
                v-if="props.failedJobsPagination.total > 0"
                class="flex flex-wrap items-center justify-between gap-3"
                :aria-label="t('admin.pagination.label')"
              >
                <p class="text-sm text-muted-foreground tabular-nums">
                  {{
                    t('admin.pagination.range', {
                      from: formatNumber(rangeStart(props.failedJobsPagination)),
                      to: formatNumber(rangeEnd(props.failedJobsPagination)),
                      total: formatNumber(props.failedJobsPagination.total),
                    })
                  }}
                </p>
                <div class="flex items-center gap-2">
                  <Button
                    variant="outline"
                    size="sm"
                    :disabled="props.failedJobsPagination.page <= 1"
                    :aria-label="t('admin.pagination.previous')"
                    @click="
                      goToPage(
                        props.failedJobsPagination.page - 1,
                        props.failedJobsPagination.totalPages,
                      )
                    "
                  >
                    <ChevronLeft class="size-4" aria-hidden="true" />
                    {{ t('common.previous') }}
                  </Button>
                  <span class="text-sm text-muted-foreground tabular-nums">
                    {{
                      t('common.pageOf', {
                        current: props.failedJobsPagination.page,
                        last: props.failedJobsPagination.totalPages,
                      })
                    }}
                  </span>
                  <Button
                    variant="outline"
                    size="sm"
                    :disabled="
                      props.failedJobsPagination.page >= props.failedJobsPagination.totalPages
                    "
                    :aria-label="t('admin.pagination.next')"
                    @click="
                      goToPage(
                        props.failedJobsPagination.page + 1,
                        props.failedJobsPagination.totalPages,
                      )
                    "
                  >
                    {{ t('common.next') }}
                    <ChevronRight class="size-4" aria-hidden="true" />
                  </Button>
                </div>
              </nav>
            </CardContent>
          </Card>
        </template>
      </Tabs>

      <Dialog v-model:open="errorOpen" :title="t('admin.jobs.errorTitle')">
        <div class="grid gap-3">
          <p class="text-sm text-muted-foreground">
            {{
              errorJob
                ? t('admin.jobs.errorDescription', { jobId: errorJob.jobId })
                : ''
            }}
          </p>
          <pre
            v-if="errorJob && errorJob.errorSummary"
            class="max-h-96 overflow-auto whitespace-pre-wrap break-words rounded-md border border-border bg-muted p-3 font-mono text-xs"
            tabindex="0"
          >{{ errorJob.errorSummary }}</pre>
          <p v-else class="text-sm text-muted-foreground">
            {{ t('admin.jobs.errorEmpty') }}
          </p>
        </div>
        <template #footer>
          <Button variant="outline" @click="errorOpen = false">{{ t('admin.close') }}</Button>
        </template>
      </Dialog>

      <Dialog v-model:open="retryDialogOpen" :title="t('admin.jobs.retryTitle')">
        <p class="text-sm text-muted-foreground">
          {{
            pendingRetryJob
              ? t('admin.jobs.retryDescription', {
                  jobId: pendingRetryJob.jobId,
                  queue: pendingRetryJob.queue,
                })
              : ''
          }}
        </p>
        <template #footer>
          <Button
            variant="outline"
            :disabled="retryingJobId !== null"
            @click="retryDialogOpen = false"
          >
            {{ t('admin.actions.cancel') }}
          </Button>
          <Button :disabled="retryingJobId !== null" @click="confirmRetry">
            <Loader2 v-if="retryingJobId !== null" class="size-4 animate-spin" aria-hidden="true" />
            <RotateCcw v-else class="size-4" aria-hidden="true" />
            {{ retryingJobId !== null ? t('admin.jobs.retrying') : t('admin.jobs.retryConfirm') }}
          </Button>
        </template>
      </Dialog>
    </div>
  </AppLayout>
</template>
