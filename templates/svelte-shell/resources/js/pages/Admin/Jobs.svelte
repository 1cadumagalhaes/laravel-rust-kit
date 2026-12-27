<script lang="ts">
  import { untrack } from 'svelte';
  import { router } from '@inertiajs/svelte';
  import {
    ChevronLeft,
    ChevronRight,
    CircleAlert,
    CircleCheck,
    Eye,
    Inbox,
    ListChecks,
    LoaderCircle,
    RotateCw,
    Search,
    ServerCrash,
    TriangleAlert,
  } from '@lucide/svelte';
  import AppLayout from '@/layouts/AppLayout.svelte';
  import Alert from '@/components/ui/Alert.svelte';
  import AlertDescription from '@/components/ui/AlertDescription.svelte';
  import Badge from '@/components/ui/Badge.svelte';
  import Button from '@/components/ui/Button.svelte';
  import Card from '@/components/ui/Card.svelte';
  import CardContent from '@/components/ui/CardContent.svelte';
  import CardDescription from '@/components/ui/CardDescription.svelte';
  import CardHeader from '@/components/ui/CardHeader.svelte';
  import CardTitle from '@/components/ui/CardTitle.svelte';
  import Dialog from '@/components/ui/Dialog.svelte';
  import Input from '@/components/ui/Input.svelte';
  import Label from '@/components/ui/Label.svelte';
  import Table from '@/components/ui/Table.svelte';
  import Tabs from '@/components/ui/Tabs.svelte';
  import type { TabItem } from '@/components/ui/types';
  import { useI18n } from '@/lib/i18n.svelte';
  import { csrfHeaders, extractErrorMessage } from '@/lib/webauthn';
  import type {
    AdminFailedJobDto,
    AdminJobsPageProps,
    PaginationMeta,
  } from '@/types/admin';

  let {
    jobsAvailable,
    failedJobsAvailable,
    jobs,
    failedJobs,
    jobsPagination,
    failedJobsPagination,
    queueFilter: appliedQueueFilter,
    canRetry,
  }: AdminJobsPageProps = $props();
  const i18n = useI18n();
  const t = i18n.t;
  const formatDate = i18n.formatDate;
  const formatNumber = i18n.formatNumber;

  let activeTab = $state<string>('queued');
  let queueInput = $state<string>(untrack(() => appliedQueueFilter ?? ''));
  let errorOpen = $state(false);
  let errorJob = $state<AdminFailedJobDto | null>(null);
  let retryDialogOpen = $state(false);
  let retryTarget = $state<AdminFailedJobDto | null>(null);
  let retryingJobId = $state<string | null>(null);
  let retryFeedback = $state<{ variant: 'success' | 'destructive'; message: string } | null>(null);

  const tabs = $derived<TabItem[]>([
    {
      value: 'queued',
      label: t('admin.jobs.tabs.queued', {
        count: formatNumber(jobsPagination.total),
      }),
    },
    {
      value: 'failed',
      label: t('admin.jobs.tabs.failed', {
        count: formatNumber(failedJobsPagination.total),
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
    const queue = (appliedQueueFilter ?? '').trim();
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
    const queue = queueInput.trim();
    if (queue !== '') {
      query.queue = queue;
    }
    router.get('/admin/jobs', query, { preserveScroll: true, preserveState: true });
  }

  function resetQueue(): void {
    queueInput = '';
    router.get('/admin/jobs', {}, { preserveScroll: true, preserveState: true });
  }

  function goToPage(page: number, totalPages: number): void {
    if (page < 1 || page > totalPages) {
      return;
    }
    router.get('/admin/jobs', appliedQuery(page), { preserveScroll: true, preserveState: true });
  }

  function openError(job: AdminFailedJobDto): void {
    errorJob = job;
    errorOpen = true;
  }

  function requestRetry(job: AdminFailedJobDto): void {
    retryTarget = job;
    retryDialogOpen = true;
  }

  async function confirmRetry(): Promise<void> {
    if (!retryTarget || retryingJobId !== null) {
      return;
    }
    const target = retryTarget;
    retryingJobId = target.jobId;
    retryFeedback = null;
    try {
      const response = await fetch(`/admin/jobs/${encodeURIComponent(target.jobId)}/retry`, {
        method: 'POST',
        credentials: 'same-origin',
        headers: csrfHeaders(),
        body: JSON.stringify({}),
      });
      const payload: unknown = await response.json().catch(() => null);
      if (!response.ok) {
        retryFeedback = {
          variant: 'destructive',
          message: extractErrorMessage(payload, t('admin.jobs.retryError')),
        };
        retryDialogOpen = false;
        return;
      }
      retryFeedback = {
        variant: 'success',
        message: t('admin.jobs.retrySuccess', { jobId: target.jobId }),
      };
      retryDialogOpen = false;
      retryTarget = null;
      router.reload({
        only: ['jobs', 'failedJobs', 'jobsPagination', 'failedJobsPagination'],
        preserveScroll: true,
      });
    } catch {
      retryFeedback = {
        variant: 'destructive',
        message: t('admin.jobs.retryError'),
      };
      retryDialogOpen = false;
    } finally {
      retryingJobId = null;
    }
  }
</script>

<svelte:head>
  <title>{t('admin.jobs.title')}</title>
</svelte:head>

<AppLayout>
  <div class="flex flex-col gap-6">
    <header class="grid gap-1">
      <h1 class="text-2xl font-semibold tracking-tight">{t('admin.jobs.title')}</h1>
      <p class="text-sm text-muted-foreground">{t('admin.jobs.description')}</p>
    </header>

    <Card>
      <CardHeader>
        <CardTitle as="h2">{t('admin.filter.heading')}</CardTitle>
      </CardHeader>
      <CardContent>
        <form
          class="flex flex-col gap-4 sm:flex-row sm:flex-wrap sm:items-end"
          novalidate
          onsubmit={(event) => {
            event.preventDefault();
            applyQueue();
          }}
        >
          <div class="grid min-w-0 flex-1 gap-2 sm:min-w-64">
            <Label for="jobs-queue">{t('admin.filter.queue')}</Label>
            <Input
              id="jobs-queue"
              bind:value={queueInput}
              type="text"
              name="queue"
              placeholder={t('admin.filter.queuePlaceholder')}
              autocomplete="off"
              spellcheck="false"
            />
          </div>
          <div class="flex flex-wrap items-center gap-2">
            <Button type="submit">
              <Search class="size-4" aria-hidden="true" />
              {t('admin.actions.apply')}
            </Button>
            <Button variant="outline" onclick={resetQueue}>
              {t('admin.actions.reset')}
            </Button>
          </div>
        </form>
      </CardContent>
    </Card>

    <Tabs bind:value={activeTab} tabs={tabs}>
      {#snippet panel(tab)}
        {#if tab === 'queued'}
          {#if !jobsAvailable}
            <div role="status">
              <Alert variant="warning">
                <TriangleAlert class="mt-0.5 size-5 shrink-0 text-warning" aria-hidden="true" />
                <AlertDescription class="text-foreground/90">
                  {t('admin.jobs.jobsUnavailable')}
                </AlertDescription>
              </Alert>
            </div>
          {:else}
            <Card>
              <CardHeader>
                <CardTitle as="h2" class="flex items-center gap-2">
                  <ListChecks class="size-4 text-muted-foreground" aria-hidden="true" />
                  {t('admin.jobs.captionQueued')}
                </CardTitle>
                <CardDescription class="tabular-nums">
                  {t('admin.pagination.total', { total: formatNumber(jobsPagination.total) })}
                </CardDescription>
              </CardHeader>

              <CardContent class="grid gap-4">
                {#if jobs.length === 0}
                  <div
                    class="flex flex-col items-center gap-2 rounded-lg border border-dashed border-border px-6 py-10 text-center"
                  >
                    <Inbox class="size-6 text-muted-foreground" aria-hidden="true" />
                    <p class="text-sm font-medium">{t('admin.jobs.emptyQueued')}</p>
                  </div>
                {:else}
                  <Table caption={t('admin.jobs.captionQueued')}>
                    <thead>
                      <tr>
                        <th scope="col">{t('admin.jobs.jobId')}</th>
                        <th scope="col">{t('admin.jobs.queue')}</th>
                        <th scope="col">
                          <span class="block text-end">{t('admin.jobs.attempts')}</span>
                        </th>
                        <th scope="col">{t('admin.jobs.reservedAt')}</th>
                        <th scope="col">{t('admin.jobs.availableAt')}</th>
                        <th scope="col">{t('admin.jobs.createdAt')}</th>
                      </tr>
                    </thead>
                    <tbody>
                      {#each jobs as job (job.id)}
                        <tr>
                          <td class="whitespace-nowrap font-mono text-xs tabular-nums">#{job.id}</td>
                          <td>
                            <Badge variant="outline">{job.queue}</Badge>
                          </td>
                          <td class="text-end tabular-nums">{formatNumber(job.attempts)}</td>
                          <td class="whitespace-nowrap tabular-nums">
                            {formatDate(job.reservedAt) || t('admin.dash')}
                          </td>
                          <td class="whitespace-nowrap tabular-nums">
                            {formatDate(job.availableAt) || t('admin.dash')}
                          </td>
                          <td class="whitespace-nowrap tabular-nums">
                            {formatDate(job.createdAt) || t('admin.dash')}
                          </td>
                        </tr>
                      {/each}
                    </tbody>
                  </Table>
                {/if}

                {#if jobsPagination.total > 0}
                  <nav
                    class="flex flex-wrap items-center justify-between gap-3"
                    aria-label={t('admin.pagination.label')}
                  >
                    <p class="text-sm text-muted-foreground tabular-nums">
                      {t('admin.pagination.range', {
                        from: formatNumber(rangeStart(jobsPagination)),
                        to: formatNumber(rangeEnd(jobsPagination)),
                        total: formatNumber(jobsPagination.total),
                      })}
                    </p>
                    <div class="flex items-center gap-2">
                      <Button
                        variant="outline"
                        size="sm"
                        disabled={jobsPagination.page <= 1}
                        aria-label={t('admin.pagination.previous')}
                        onclick={() => goToPage(jobsPagination.page - 1, jobsPagination.totalPages)}
                      >
                        <ChevronLeft class="size-4" aria-hidden="true" />
                        {t('common.previous')}
                      </Button>
                      <span class="text-sm text-muted-foreground tabular-nums">
                        {t('common.pageOf', {
                          current: jobsPagination.page,
                          last: jobsPagination.totalPages,
                        })}
                      </span>
                      <Button
                        variant="outline"
                        size="sm"
                        disabled={jobsPagination.page >= jobsPagination.totalPages}
                        aria-label={t('admin.pagination.next')}
                        onclick={() => goToPage(jobsPagination.page + 1, jobsPagination.totalPages)}
                      >
                        {t('common.next')}
                        <ChevronRight class="size-4" aria-hidden="true" />
                      </Button>
                    </div>
                  </nav>
                {/if}
              </CardContent>
            </Card>
          {/if}
        {:else if tab === 'failed'}
          {#if !failedJobsAvailable}
            <div role="status">
              <Alert variant="warning">
                <TriangleAlert class="mt-0.5 size-5 shrink-0 text-warning" aria-hidden="true" />
                <AlertDescription class="text-foreground/90">
                  {t('admin.jobs.failedUnavailable')}
                </AlertDescription>
              </Alert>
            </div>
          {:else}
            <Card>
              <CardHeader>
                <CardTitle as="h2" class="flex items-center gap-2">
                  <ServerCrash class="size-4 text-muted-foreground" aria-hidden="true" />
                  {t('admin.jobs.captionFailed')}
                </CardTitle>
                <CardDescription class="tabular-nums">
                  {t('admin.pagination.total', {
                    total: formatNumber(failedJobsPagination.total),
                  })}
                </CardDescription>
              </CardHeader>

              <CardContent class="grid gap-4">
                {#if retryFeedback}
                  <Alert
                    variant={retryFeedback.variant}
                    role={retryFeedback.variant === 'destructive' ? 'alert' : 'status'}
                  >
                    {#if retryFeedback.variant === 'success'}
                      <CircleCheck
                        class="mt-0.5 size-5 shrink-0 text-success"
                        aria-hidden="true"
                      />
                    {:else}
                      <CircleAlert
                        class="mt-0.5 size-5 shrink-0 text-destructive"
                        aria-hidden="true"
                      />
                    {/if}
                    <AlertDescription class="text-foreground/90">
                      {retryFeedback.message}
                    </AlertDescription>
                  </Alert>
                {/if}
                {#if failedJobs.length === 0}
                  <div
                    class="flex flex-col items-center gap-2 rounded-lg border border-dashed border-border px-6 py-10 text-center"
                  >
                    <Inbox class="size-6 text-muted-foreground" aria-hidden="true" />
                    <p class="text-sm font-medium">{t('admin.jobs.emptyFailed')}</p>
                  </div>
                {:else}
                  <Table caption={t('admin.jobs.captionFailed')}>
                    <thead>
                      <tr>
                        <th scope="col">{t('admin.jobs.jobId')}</th>
                        <th scope="col">{t('admin.jobs.failedJobId')}</th>
                        <th scope="col">{t('admin.jobs.connection')}</th>
                        <th scope="col">{t('admin.jobs.queue')}</th>
                        <th scope="col">{t('admin.jobs.errorSummary')}</th>
                        <th scope="col">{t('admin.jobs.failedAt')}</th>
                        {#if canRetry}
                          <th scope="col">
                            <span class="sr-only">{t('admin.jobs.actions')}</span>
                          </th>
                        {/if}
                      </tr>
                    </thead>
                    <tbody>
                      {#each failedJobs as job (job.id)}
                        <tr>
                          <td class="whitespace-nowrap font-mono text-xs tabular-nums">#{job.id}</td>
                          <td>
                            <code class="break-all font-mono text-xs">{job.jobId}</code>
                          </td>
                          <td>{job.connection}</td>
                          <td>
                            <Badge variant="outline">{job.queue}</Badge>
                          </td>
                          <td>
                            {#if job.errorSummary}
                              <div class="flex flex-col items-start gap-1">
                                <p
                                  class="line-clamp-2 max-w-md whitespace-pre-wrap break-words text-xs text-muted-foreground"
                                >
                                  {job.errorSummary}
                                </p>
                                <Button variant="outline" size="sm" onclick={() => openError(job)}>
                                  <Eye class="size-4" aria-hidden="true" />
                                  {t('admin.jobs.viewError')}
                                  <span class="sr-only">{job.jobId}</span>
                                </Button>
                              </div>
                            {:else}
                              <span class="text-muted-foreground">{t('admin.dash')}</span>
                            {/if}
                          </td>
                          <td class="whitespace-nowrap tabular-nums">
                            {formatDate(job.failedAt) || t('admin.dash')}
                          </td>
                          {#if canRetry}
                            <td class="whitespace-nowrap">
                              <Button
                                variant="outline"
                                size="sm"
                                disabled={retryingJobId !== null}
                                onclick={() => requestRetry(job)}
                              >
                                {#if retryingJobId === job.jobId}
                                  <LoaderCircle class="size-4 animate-spin" aria-hidden="true" />
                                  {t('admin.jobs.retrying')}
                                {:else}
                                  <RotateCw class="size-4" aria-hidden="true" />
                                  {t('admin.jobs.retry')}
                                {/if}
                                <span class="sr-only">{job.jobId}</span>
                              </Button>
                            </td>
                          {/if}
                        </tr>
                      {/each}
                    </tbody>
                  </Table>
                {/if}

                {#if failedJobsPagination.total > 0}
                  <nav
                    class="flex flex-wrap items-center justify-between gap-3"
                    aria-label={t('admin.pagination.label')}
                  >
                    <p class="text-sm text-muted-foreground tabular-nums">
                      {t('admin.pagination.range', {
                        from: formatNumber(rangeStart(failedJobsPagination)),
                        to: formatNumber(rangeEnd(failedJobsPagination)),
                        total: formatNumber(failedJobsPagination.total),
                      })}
                    </p>
                    <div class="flex items-center gap-2">
                      <Button
                        variant="outline"
                        size="sm"
                        disabled={failedJobsPagination.page <= 1}
                        aria-label={t('admin.pagination.previous')}
                        onclick={() =>
                          goToPage(
                            failedJobsPagination.page - 1,
                            failedJobsPagination.totalPages,
                          )}
                      >
                        <ChevronLeft class="size-4" aria-hidden="true" />
                        {t('common.previous')}
                      </Button>
                      <span class="text-sm text-muted-foreground tabular-nums">
                        {t('common.pageOf', {
                          current: failedJobsPagination.page,
                          last: failedJobsPagination.totalPages,
                        })}
                      </span>
                      <Button
                        variant="outline"
                        size="sm"
                        disabled={failedJobsPagination.page >= failedJobsPagination.totalPages}
                        aria-label={t('admin.pagination.next')}
                        onclick={() =>
                          goToPage(
                            failedJobsPagination.page + 1,
                            failedJobsPagination.totalPages,
                          )}
                      >
                        {t('common.next')}
                        <ChevronRight class="size-4" aria-hidden="true" />
                      </Button>
                    </div>
                  </nav>
                {/if}
              </CardContent>
            </Card>
          {/if}
        {/if}
      {/snippet}
    </Tabs>

    <Dialog bind:open={errorOpen} title={t('admin.jobs.errorTitle')}>
      <div class="grid gap-3">
        <p class="text-sm text-muted-foreground">
          {errorJob
            ? t('admin.jobs.errorDescription', { jobId: errorJob.jobId })
            : ''}
        </p>
        {#if errorJob && errorJob.errorSummary}
          <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
          <pre
            class="max-h-96 overflow-auto whitespace-pre-wrap break-words rounded-md border border-border bg-muted p-3 font-mono text-xs"
            tabindex="0"
          >{errorJob.errorSummary}</pre>
        {:else}
          <p class="text-sm text-muted-foreground">
            {t('admin.jobs.errorEmpty')}
          </p>
        {/if}
      </div>
      {#snippet footer()}
        <Button variant="outline" onclick={() => (errorOpen = false)}>{t('admin.close')}</Button>
      {/snippet}
    </Dialog>

    <Dialog bind:open={retryDialogOpen} title={t('admin.jobs.retryConfirmTitle')}>
      <p class="text-sm text-muted-foreground">
        {retryTarget
          ? t('admin.jobs.retryConfirmDescription', {
              jobId: retryTarget.jobId,
              queue: retryTarget.queue,
            })
          : ''}
      </p>
      {#snippet footer()}
        <Button
          variant="outline"
          disabled={retryingJobId !== null}
          onclick={() => (retryDialogOpen = false)}
        >
          {t('admin.actions.cancel')}
        </Button>
        <Button
          disabled={retryingJobId !== null || retryTarget === null}
          onclick={() => void confirmRetry()}
        >
          {#if retryingJobId !== null}
            <LoaderCircle class="size-4 animate-spin" aria-hidden="true" />
            {t('admin.jobs.retrying')}
          {:else}
            <RotateCw class="size-4" aria-hidden="true" />
            {t('admin.jobs.retryConfirmAction')}
          {/if}
        </Button>
      {/snippet}
    </Dialog>
  </div>
</AppLayout>
