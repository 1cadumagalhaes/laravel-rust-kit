import { useEffect, useState } from 'react';
import { Head, router } from '@inertiajs/react';
import {
  CheckCircle2,
  ChevronLeft,
  ChevronRight,
  Eye,
  Inbox,
  ListChecks,
  RefreshCw,
  RotateCcw,
  Search,
  ServerCrash,
  TriangleAlert,
} from 'lucide-react';
import {
  Alert,
  AlertDescription,
  Badge,
  Button,
  Card,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
  Dialog,
  Input,
  Label,
  Table,
  Tabs,
  type TabItem,
} from '@/components/ui';
import AppLayout from '@/layouts/AppLayout';
import { useI18n } from '@/hooks/useI18n';
import { csrfHeaders, extractErrorMessage } from '@/lib/webauthn';
import type {
  AdminFailedJobDto,
  AdminJobsPageProps,
  PaginationMeta,
} from '@/types/admin';

function rangeStart(meta: PaginationMeta): number {
  return meta.total === 0 ? 0 : (meta.page - 1) * meta.perPage + 1;
}

function rangeEnd(meta: PaginationMeta): number {
  return meta.total === 0 ? 0 : Math.min(meta.page * meta.perPage, meta.total);
}

export default function Jobs(props: AdminJobsPageProps) {
  const { t, formatDate, formatNumber } = useI18n();

  const [activeTab, setActiveTab] = useState<string>('queued');
  const [queueInput, setQueueInput] = useState<string>(props.queueFilter ?? '');

  useEffect(() => {
    setQueueInput(props.queueFilter ?? '');
  }, [props.queueFilter]);

  const [errorOpen, setErrorOpen] = useState(false);
  const [errorJob, setErrorJob] = useState<AdminFailedJobDto | null>(null);
  const [confirmRetryJob, setConfirmRetryJob] = useState<AdminFailedJobDto | null>(null);
  const [retryingJobId, setRetryingJobId] = useState<string | null>(null);
  const [retrySuccess, setRetrySuccess] = useState<string>('');
  const [retryError, setRetryError] = useState<string>('');

  const tabs: TabItem[] = [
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
  ];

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
    const queue = queueInput.trim();
    if (queue !== '') {
      query.queue = queue;
    }
    router.get('/admin/jobs', query, { preserveScroll: true, preserveState: true });
  }

  function resetQueue(): void {
    setQueueInput('');
    router.get('/admin/jobs', {}, { preserveScroll: true, preserveState: true });
  }

  function goToPage(page: number, totalPages: number): void {
    if (page < 1 || page > totalPages) {
      return;
    }
    router.get('/admin/jobs', appliedQuery(page), { preserveScroll: true, preserveState: true });
  }

  function openError(job: AdminFailedJobDto): void {
    setErrorJob(job);
    setErrorOpen(true);
  }

  async function confirmRetry(): Promise<void> {
    if (!confirmRetryJob) {
      return;
    }
    const job = confirmRetryJob;
    setConfirmRetryJob(null);
    setRetryingJobId(job.jobId);
    setRetrySuccess('');
    setRetryError('');
    try {
      const response = await fetch(`/admin/jobs/${encodeURIComponent(job.jobId)}/retry`, {
        method: 'POST',
        credentials: 'same-origin',
        headers: csrfHeaders(),
      });
      const payload: unknown = await response.json().catch(() => null);
      if (!response.ok) {
        setRetryError(extractErrorMessage(payload, t('admin.jobs.retryError')));
        return;
      }
      setRetrySuccess(t('admin.jobs.retrySuccess'));
      router.reload();
    } catch {
      setRetryError(t('admin.jobs.retryError'));
    } finally {
      setRetryingJobId(null);
    }
  }

  const queuedPanel = (
    <>
      {!props.jobsAvailable ? (
        <Alert variant="warning" role="status">
          <TriangleAlert className="mt-0.5 size-5 shrink-0 text-warning" aria-hidden="true" />
          <AlertDescription className="text-foreground/90">
            {t('admin.jobs.jobsUnavailable')}
          </AlertDescription>
        </Alert>
      ) : (
        <Card>
          <CardHeader>
            <CardTitle as="h2" className="flex items-center gap-2">
              <ListChecks className="size-4 text-muted-foreground" aria-hidden="true" />
              {t('admin.jobs.captionQueued')}
            </CardTitle>
            <CardDescription className="tabular-nums">
              {t('admin.pagination.total', { total: formatNumber(props.jobsPagination.total) })}
            </CardDescription>
          </CardHeader>

          <CardContent className="grid gap-4">
            {props.jobs.length === 0 ? (
              <div className="flex flex-col items-center gap-2 rounded-lg border border-dashed border-border px-6 py-10 text-center">
                <Inbox className="size-6 text-muted-foreground" aria-hidden="true" />
                <p className="text-sm font-medium">{t('admin.jobs.emptyQueued')}</p>
              </div>
            ) : (
              <Table caption={t('admin.jobs.captionQueued')}>
                <thead>
                  <tr>
                    <th scope="col">{t('admin.jobs.jobId')}</th>
                    <th scope="col">{t('admin.jobs.queue')}</th>
                    <th scope="col">
                      <span className="block text-end">{t('admin.jobs.attempts')}</span>
                    </th>
                    <th scope="col">{t('admin.jobs.reservedAt')}</th>
                    <th scope="col">{t('admin.jobs.availableAt')}</th>
                    <th scope="col">{t('admin.jobs.createdAt')}</th>
                  </tr>
                </thead>
                <tbody>
                  {props.jobs.map((job) => (
                    <tr key={job.id}>
                      <td className="whitespace-nowrap font-mono text-xs tabular-nums">
                        #{job.id}
                      </td>
                      <td>
                        <Badge variant="outline">{job.queue}</Badge>
                      </td>
                      <td className="text-end tabular-nums">{formatNumber(job.attempts)}</td>
                      <td className="whitespace-nowrap tabular-nums">
                        {formatDate(job.reservedAt) || t('admin.dash')}
                      </td>
                      <td className="whitespace-nowrap tabular-nums">
                        {formatDate(job.availableAt) || t('admin.dash')}
                      </td>
                      <td className="whitespace-nowrap tabular-nums">
                        {formatDate(job.createdAt) || t('admin.dash')}
                      </td>
                    </tr>
                  ))}
                </tbody>
              </Table>
            )}

            {props.jobsPagination.total > 0 ? (
              <nav
                className="flex flex-wrap items-center justify-between gap-3"
                aria-label={t('admin.pagination.label')}
              >
                <p className="text-sm text-muted-foreground tabular-nums">
                  {t('admin.pagination.range', {
                    from: formatNumber(rangeStart(props.jobsPagination)),
                    to: formatNumber(rangeEnd(props.jobsPagination)),
                    total: formatNumber(props.jobsPagination.total),
                  })}
                </p>
                <div className="flex items-center gap-2">
                  <Button
                    variant="outline"
                    size="sm"
                    disabled={props.jobsPagination.page <= 1}
                    aria-label={t('admin.pagination.previous')}
                    onClick={() =>
                      goToPage(props.jobsPagination.page - 1, props.jobsPagination.totalPages)
                    }
                  >
                    <ChevronLeft className="size-4" aria-hidden="true" />
                    {t('common.previous')}
                  </Button>
                  <span className="text-sm text-muted-foreground tabular-nums">
                    {t('common.pageOf', {
                      current: props.jobsPagination.page,
                      last: props.jobsPagination.totalPages,
                    })}
                  </span>
                  <Button
                    variant="outline"
                    size="sm"
                    disabled={props.jobsPagination.page >= props.jobsPagination.totalPages}
                    aria-label={t('admin.pagination.next')}
                    onClick={() =>
                      goToPage(props.jobsPagination.page + 1, props.jobsPagination.totalPages)
                    }
                  >
                    {t('common.next')}
                    <ChevronRight className="size-4" aria-hidden="true" />
                  </Button>
                </div>
              </nav>
            ) : null}
          </CardContent>
        </Card>
      )}
    </>
  );

  const failedPanel = (
    <>
      {!props.failedJobsAvailable ? (
        <Alert variant="warning" role="status">
          <TriangleAlert className="mt-0.5 size-5 shrink-0 text-warning" aria-hidden="true" />
          <AlertDescription className="text-foreground/90">
            {t('admin.jobs.failedUnavailable')}
          </AlertDescription>
        </Alert>
      ) : (
        <Card>
          <CardHeader>
            <CardTitle as="h2" className="flex items-center gap-2">
              <ServerCrash className="size-4 text-muted-foreground" aria-hidden="true" />
              {t('admin.jobs.captionFailed')}
            </CardTitle>
            <CardDescription className="tabular-nums">
              {t('admin.pagination.total', {
                total: formatNumber(props.failedJobsPagination.total),
              })}
            </CardDescription>
          </CardHeader>

          <CardContent className="grid gap-4">
            {props.failedJobs.length === 0 ? (
              <div className="flex flex-col items-center gap-2 rounded-lg border border-dashed border-border px-6 py-10 text-center">
                <Inbox className="size-6 text-muted-foreground" aria-hidden="true" />
                <p className="text-sm font-medium">{t('admin.jobs.emptyFailed')}</p>
              </div>
            ) : (
              <Table caption={t('admin.jobs.captionFailed')}>
                <thead>
                  <tr>
                    <th scope="col">{t('admin.jobs.jobId')}</th>
                    <th scope="col">{t('admin.jobs.failedJobId')}</th>
                    <th scope="col">{t('admin.jobs.connection')}</th>
                    <th scope="col">{t('admin.jobs.queue')}</th>
                    <th scope="col">{t('admin.jobs.errorSummary')}</th>
                    <th scope="col">{t('admin.jobs.failedAt')}</th>
                    {props.canRetry ? (
                      <th scope="col">{t('admin.jobs.actions')}</th>
                    ) : null}
                  </tr>
                </thead>
                <tbody>
                  {props.failedJobs.map((job) => {
                    const isRetrying = retryingJobId === job.jobId;
                    return (
                      <tr key={job.id}>
                        <td className="whitespace-nowrap font-mono text-xs tabular-nums">
                          #{job.id}
                        </td>
                        <td>
                          <code className="break-all font-mono text-xs">{job.jobId}</code>
                        </td>
                        <td>{job.connection}</td>
                        <td>
                          <Badge variant="outline">{job.queue}</Badge>
                        </td>
                        <td>
                          {job.errorSummary ? (
                            <div className="flex flex-col items-start gap-1">
                              <p className="line-clamp-2 max-w-md whitespace-pre-wrap break-words text-xs text-muted-foreground">
                                {job.errorSummary}
                              </p>
                              <Button variant="outline" size="sm" onClick={() => openError(job)}>
                                <Eye className="size-4" aria-hidden="true" />
                                {t('admin.jobs.viewError')}
                                <span className="sr-only">{job.jobId}</span>
                              </Button>
                            </div>
                          ) : (
                            <span className="text-muted-foreground">{t('admin.dash')}</span>
                          )}
                        </td>
                        <td className="whitespace-nowrap tabular-nums">
                          {formatDate(job.failedAt) || t('admin.dash')}
                        </td>
                        {props.canRetry ? (
                          <td className="whitespace-nowrap">
                            <Button
                              variant="outline"
                              size="sm"
                              disabled={isRetrying || retryingJobId !== null}
                              onClick={() => setConfirmRetryJob(job)}
                            >
                              {isRetrying ? (
                                <RefreshCw className="size-4 animate-spin" aria-hidden="true" />
                              ) : (
                                <RotateCcw className="size-4" aria-hidden="true" />
                              )}
                              {isRetrying ? t('admin.jobs.retrying') : t('admin.jobs.retry')}
                              <span className="sr-only">{job.jobId}</span>
                            </Button>
                          </td>
                        ) : null}
                      </tr>
                    );
                  })}
                </tbody>
              </Table>
            )}

            {props.failedJobsPagination.total > 0 ? (
              <nav
                className="flex flex-wrap items-center justify-between gap-3"
                aria-label={t('admin.pagination.label')}
              >
                <p className="text-sm text-muted-foreground tabular-nums">
                  {t('admin.pagination.range', {
                    from: formatNumber(rangeStart(props.failedJobsPagination)),
                    to: formatNumber(rangeEnd(props.failedJobsPagination)),
                    total: formatNumber(props.failedJobsPagination.total),
                  })}
                </p>
                <div className="flex items-center gap-2">
                  <Button
                    variant="outline"
                    size="sm"
                    disabled={props.failedJobsPagination.page <= 1}
                    aria-label={t('admin.pagination.previous')}
                    onClick={() =>
                      goToPage(
                        props.failedJobsPagination.page - 1,
                        props.failedJobsPagination.totalPages,
                      )
                    }
                  >
                    <ChevronLeft className="size-4" aria-hidden="true" />
                    {t('common.previous')}
                  </Button>
                  <span className="text-sm text-muted-foreground tabular-nums">
                    {t('common.pageOf', {
                      current: props.failedJobsPagination.page,
                      last: props.failedJobsPagination.totalPages,
                    })}
                  </span>
                  <Button
                    variant="outline"
                    size="sm"
                    disabled={
                      props.failedJobsPagination.page >= props.failedJobsPagination.totalPages
                    }
                    aria-label={t('admin.pagination.next')}
                    onClick={() =>
                      goToPage(
                        props.failedJobsPagination.page + 1,
                        props.failedJobsPagination.totalPages,
                      )
                    }
                  >
                    {t('common.next')}
                    <ChevronRight className="size-4" aria-hidden="true" />
                  </Button>
                </div>
              </nav>
            ) : null}
          </CardContent>
        </Card>
      )}
    </>
  );

  return (
    <AppLayout>
      <Head title={t('admin.jobs.title')} />

      <div className="flex flex-col gap-6">
        <header className="grid gap-1">
          <h1 className="text-2xl font-semibold tracking-tight">{t('admin.jobs.title')}</h1>
          <p className="text-sm text-muted-foreground">{t('admin.jobs.description')}</p>
        </header>

        {retrySuccess ? (
          <Alert variant="success" role="status">
            <CheckCircle2 className="mt-0.5 size-5 shrink-0 text-success" aria-hidden="true" />
            <AlertDescription className="text-foreground/90">{retrySuccess}</AlertDescription>
          </Alert>
        ) : null}

        {retryError ? (
          <Alert variant="destructive" role="alert">
            <TriangleAlert
              className="mt-0.5 size-5 shrink-0 text-destructive"
              aria-hidden="true"
            />
            <AlertDescription className="text-foreground/90">{retryError}</AlertDescription>
          </Alert>
        ) : null}

        <Card>
          <CardHeader>
            <CardTitle as="h2">{t('admin.filter.heading')}</CardTitle>
          </CardHeader>
          <CardContent>
            <form
              className="flex flex-col gap-4 sm:flex-row sm:flex-wrap sm:items-end"
              noValidate
              onSubmit={(event) => {
                event.preventDefault();
                applyQueue();
              }}
            >
              <div className="grid min-w-0 flex-1 gap-2 sm:min-w-64">
                <Label htmlFor="jobs-queue">{t('admin.filter.queue')}</Label>
                <Input
                  id="jobs-queue"
                  value={queueInput}
                  onChange={(event) => setQueueInput(event.target.value)}
                  type="text"
                  name="queue"
                  placeholder={t('admin.filter.queuePlaceholder')}
                  autoComplete="off"
                  spellCheck={false}
                />
              </div>
              <div className="flex flex-wrap items-center gap-2">
                <Button type="submit">
                  <Search className="size-4" aria-hidden="true" />
                  {t('admin.actions.apply')}
                </Button>
                <Button variant="outline" onClick={resetQueue}>
                  {t('admin.actions.reset')}
                </Button>
              </div>
            </form>
          </CardContent>
        </Card>

        <Tabs
          value={activeTab}
          onValueChange={setActiveTab}
          tabs={tabs}
          panels={{ queued: queuedPanel, failed: failedPanel }}
        />

        <Dialog
          open={errorOpen}
          onOpenChange={setErrorOpen}
          title={t('admin.jobs.errorTitle')}
          footer={
            <Button variant="outline" onClick={() => setErrorOpen(false)}>
              {t('admin.close')}
            </Button>
          }
        >
          <div className="grid gap-3">
            <p className="text-sm text-muted-foreground">
              {errorJob ? t('admin.jobs.errorDescription', { jobId: errorJob.jobId }) : ''}
            </p>
            {errorJob && errorJob.errorSummary ? (
              <pre
                className="max-h-96 overflow-auto whitespace-pre-wrap break-words rounded-md border border-border bg-muted p-3 font-mono text-xs"
                tabIndex={0}
              >
                {errorJob.errorSummary}
              </pre>
            ) : (
              <p className="text-sm text-muted-foreground">{t('admin.jobs.errorEmpty')}</p>
            )}
          </div>
        </Dialog>

        <Dialog
          open={confirmRetryJob !== null}
          onOpenChange={(open) => {
            if (!open) {
              setConfirmRetryJob(null);
            }
          }}
          title={t('admin.jobs.retryConfirmTitle')}
          footer={
            <>
              <Button variant="outline" onClick={() => setConfirmRetryJob(null)}>
                {t('admin.actions.cancel')}
              </Button>
              <Button disabled={retryingJobId !== null} onClick={() => void confirmRetry()}>
                {t('admin.jobs.retryConfirmAction')}
              </Button>
            </>
          }
        >
          <p className="text-sm text-muted-foreground">
            {confirmRetryJob
              ? t('admin.jobs.retryConfirmBody', {
                  jobId: confirmRetryJob.jobId,
                  queue: confirmRetryJob.queue,
                })
              : ''}
          </p>
        </Dialog>
      </div>
    </AppLayout>
  );
}
