import { useEffect, useState } from 'react';
import { Head, router } from '@inertiajs/react';
import { Braces, ChevronLeft, ChevronRight, ScrollText, Search } from 'lucide-react';
import {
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
} from '@/components/ui';
import AppLayout from '@/layouts/AppLayout';
import { useI18n } from '@/hooks/useI18n';
import type { AdminAuditPageProps, AuditEventDto } from '@/types/admin';

const UUID_PATTERN = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i;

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

export default function Audit(props: AdminAuditPageProps) {
  const { t, formatDate, formatNumber } = useI18n();

  const [action, setAction] = useState<string>(props.filters.action ?? '');
  const [actorId, setActorId] = useState<string>(props.filters.actorId ?? '');
  const [accountId, setAccountId] = useState<string>(props.filters.accountId ?? '');
  const [from, setFrom] = useState<string>(() => toDatetimeLocal(props.filters.from));
  const [to, setTo] = useState<string>(() => toDatetimeLocal(props.filters.to));
  const [filterError, setFilterError] = useState('');

  useEffect(() => {
    setAction(props.filters.action ?? '');
    setActorId(props.filters.actorId ?? '');
    setAccountId(props.filters.accountId ?? '');
    setFrom(toDatetimeLocal(props.filters.from));
    setTo(toDatetimeLocal(props.filters.to));
  }, [
    props.filters.action,
    props.filters.actorId,
    props.filters.accountId,
    props.filters.from,
    props.filters.to,
  ]);

  const [metadataOpen, setMetadataOpen] = useState(false);
  const [metadataEvent, setMetadataEvent] = useState<AuditEventDto | null>(null);

  const hasPrev = props.pagination.page > 1;
  const hasNext = props.pagination.page < props.pagination.totalPages;

  const rangeStart =
    props.pagination.total === 0
      ? 0
      : (props.pagination.page - 1) * props.pagination.perPage + 1;

  const rangeEnd =
    props.pagination.total === 0
      ? 0
      : Math.min(props.pagination.page * props.pagination.perPage, props.pagination.total);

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
    setFilterError('');
    const actionValue = action.trim();
    const actor = actorId.trim();
    const account = accountId.trim();
    if ((actor !== '' && !isUuid(actor)) || (account !== '' && !isUuid(account))) {
      setFilterError(t('admin.filter.invalidUuid'));
      return;
    }
    const fromRaw = from.trim();
    const toRaw = to.trim();
    const fromIso = toIso(fromRaw);
    const toIsoValue = toIso(toRaw);
    if ((fromRaw !== '' && fromIso === null) || (toRaw !== '' && toIsoValue === null)) {
      setFilterError(t('admin.filter.invalidRange'));
      return;
    }
    if (fromIso !== null && toIsoValue !== null && Date.parse(fromIso) > Date.parse(toIsoValue)) {
      setFilterError(t('admin.filter.invalidRange'));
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
    setAction('');
    setActorId('');
    setAccountId('');
    setFrom('');
    setTo('');
    setFilterError('');
    router.get('/admin/audit', {}, { preserveScroll: true, preserveState: true });
  }

  function goToPage(page: number): void {
    if (page < 1 || page > props.pagination.totalPages) {
      return;
    }
    router.get('/admin/audit', appliedQuery(page), { preserveScroll: true, preserveState: true });
  }

  function openMetadata(event: AuditEventDto): void {
    setMetadataEvent(event);
    setMetadataOpen(true);
  }

  function hasMetadata(event: AuditEventDto): boolean {
    return Object.keys(event.metadata).length > 0;
  }

  function prettyMetadata(event: AuditEventDto): string {
    try {
      return JSON.stringify(event.metadata, null, 2) ?? '{}';
    } catch {
      return '{}';
    }
  }

  return (
    <AppLayout>
      <Head title={t('admin.audit.title')} />

      <div className="flex flex-col gap-6">
        <header className="grid gap-1">
          <h1 className="text-2xl font-semibold tracking-tight">{t('admin.audit.title')}</h1>
          <p className="text-sm text-muted-foreground">{t('admin.audit.description')}</p>
        </header>

        <Card>
          <CardHeader>
            <CardTitle as="h2">{t('admin.filter.heading')}</CardTitle>
          </CardHeader>
          <CardContent className="grid gap-3">
            <form
              className="grid gap-4"
              noValidate
              onSubmit={(event) => {
                event.preventDefault();
                applyFilters();
              }}
            >
              <div className="grid gap-4 sm:grid-cols-2 lg:grid-cols-4">
                <div className="grid gap-2 sm:col-span-2">
                  <Label htmlFor="audit-action">{t('admin.filter.action')}</Label>
                  <Input
                    id="audit-action"
                    value={action}
                    onChange={(event) => setAction(event.target.value)}
                    type="text"
                    name="action"
                    className="font-mono"
                    placeholder={t('admin.filter.actionPlaceholder')}
                    autoComplete="off"
                    spellCheck={false}
                  />
                </div>
                <div className="grid gap-2">
                  <Label htmlFor="audit-actor">{t('admin.filter.actorId')}</Label>
                  <Input
                    id="audit-actor"
                    value={actorId}
                    onChange={(event) => setActorId(event.target.value)}
                    type="text"
                    name="actorId"
                    className="font-mono"
                    placeholder={t('admin.filter.uuidPlaceholder')}
                    autoComplete="off"
                    spellCheck={false}
                  />
                </div>
                <div className="grid gap-2">
                  <Label htmlFor="audit-account">{t('admin.filter.accountId')}</Label>
                  <Input
                    id="audit-account"
                    value={accountId}
                    onChange={(event) => setAccountId(event.target.value)}
                    type="text"
                    name="accountId"
                    className="font-mono"
                    placeholder={t('admin.filter.uuidPlaceholder')}
                    autoComplete="off"
                    spellCheck={false}
                  />
                </div>
                <div className="grid gap-2">
                  <Label htmlFor="audit-from">{t('admin.filter.from')}</Label>
                  <Input
                    id="audit-from"
                    value={from}
                    onChange={(event) => setFrom(event.target.value)}
                    type="datetime-local"
                    name="from"
                  />
                </div>
                <div className="grid gap-2">
                  <Label htmlFor="audit-to">{t('admin.filter.to')}</Label>
                  <Input
                    id="audit-to"
                    value={to}
                    onChange={(event) => setTo(event.target.value)}
                    type="datetime-local"
                    name="to"
                  />
                </div>
              </div>

              {filterError ? (
                <p className="text-sm font-medium text-destructive" role="alert">
                  {filterError}
                </p>
              ) : null}

              <div className="flex flex-wrap items-center gap-2">
                <Button type="submit">
                  <Search className="size-4" aria-hidden="true" />
                  {t('admin.actions.apply')}
                </Button>
                <Button variant="outline" onClick={resetFilters}>
                  {t('admin.actions.reset')}
                </Button>
              </div>
            </form>
          </CardContent>
        </Card>

        <Card>
          <CardHeader className="flex flex-col gap-3 sm:flex-row sm:items-start sm:justify-between">
            <div className="grid gap-1.5">
              <CardTitle as="h2">{t('admin.audit.caption')}</CardTitle>
              <CardDescription className="tabular-nums">
                {t('admin.pagination.total', { total: formatNumber(props.pagination.total) })}
              </CardDescription>
            </div>
          </CardHeader>

          <CardContent className="grid gap-4">
            {props.events.length === 0 ? (
              <div className="flex flex-col items-center gap-2 rounded-lg border border-dashed border-border px-6 py-10 text-center">
                <ScrollText className="size-6 text-muted-foreground" aria-hidden="true" />
                <p className="text-sm font-medium">{t('admin.audit.empty')}</p>
              </div>
            ) : (
              <Table caption={t('admin.audit.caption')}>
                <thead>
                  <tr>
                    <th scope="col">{t('admin.audit.occurredAt')}</th>
                    <th scope="col">{t('admin.audit.action')}</th>
                    <th scope="col">{t('admin.audit.actor')}</th>
                    <th scope="col">{t('admin.audit.account')}</th>
                    <th scope="col">{t('admin.audit.target')}</th>
                    <th scope="col">
                      <span className="sr-only">{t('admin.audit.metadata')}</span>
                    </th>
                  </tr>
                </thead>
                <tbody>
                  {props.events.map((event) => (
                    <tr key={event.id}>
                      <td className="whitespace-nowrap tabular-nums">
                        {formatDate(event.occurredAt) || t('admin.dash')}
                      </td>
                      <td>
                        <code className="break-all font-mono text-xs">{event.action}</code>
                      </td>
                      <td>
                        {event.actorId ? (
                          <code className="break-all font-mono text-xs">{event.actorId}</code>
                        ) : (
                          <span className="text-muted-foreground">{t('admin.dash')}</span>
                        )}
                      </td>
                      <td>
                        {event.accountId ? (
                          <code className="break-all font-mono text-xs">{event.accountId}</code>
                        ) : (
                          <span className="text-muted-foreground">{t('admin.dash')}</span>
                        )}
                      </td>
                      <td>
                        {event.targetType || event.targetId ? (
                          <span className="flex flex-col gap-0.5">
                            {event.targetType ? (
                              <span className="text-xs text-muted-foreground">
                                {event.targetType}
                              </span>
                            ) : null}
                            {event.targetId ? (
                              <code className="break-all font-mono text-xs">
                                {event.targetId}
                              </code>
                            ) : null}
                          </span>
                        ) : (
                          <span className="text-muted-foreground">{t('admin.dash')}</span>
                        )}
                      </td>
                      <td className="text-end">
                        <Button variant="outline" size="sm" onClick={() => openMetadata(event)}>
                          <Braces className="size-4" aria-hidden="true" />
                          {t('admin.audit.viewMetadata')}
                          <span className="sr-only">{event.action}</span>
                        </Button>
                      </td>
                    </tr>
                  ))}
                </tbody>
              </Table>
            )}

            {props.pagination.total > 0 ? (
              <nav
                className="flex flex-wrap items-center justify-between gap-3"
                aria-label={t('admin.pagination.label')}
              >
                <p className="text-sm text-muted-foreground tabular-nums">
                  {t('admin.pagination.range', {
                    from: formatNumber(rangeStart),
                    to: formatNumber(rangeEnd),
                    total: formatNumber(props.pagination.total),
                  })}
                </p>
                <div className="flex items-center gap-2">
                  <Button
                    variant="outline"
                    size="sm"
                    disabled={!hasPrev}
                    aria-label={t('admin.pagination.previous')}
                    onClick={() => goToPage(props.pagination.page - 1)}
                  >
                    <ChevronLeft className="size-4" aria-hidden="true" />
                    {t('common.previous')}
                  </Button>
                  <span className="text-sm text-muted-foreground tabular-nums">
                    {t('common.pageOf', {
                      current: props.pagination.page,
                      last: props.pagination.totalPages,
                    })}
                  </span>
                  <Button
                    variant="outline"
                    size="sm"
                    disabled={!hasNext}
                    aria-label={t('admin.pagination.next')}
                    onClick={() => goToPage(props.pagination.page + 1)}
                  >
                    {t('common.next')}
                    <ChevronRight className="size-4" aria-hidden="true" />
                  </Button>
                </div>
              </nav>
            ) : null}
          </CardContent>
        </Card>

        <Dialog
          open={metadataOpen}
          onOpenChange={setMetadataOpen}
          title={t('admin.audit.metadataTitle')}
          footer={
            <Button variant="outline" onClick={() => setMetadataOpen(false)}>
              {t('admin.close')}
            </Button>
          }
        >
          <div className="grid gap-3">
            <p className="text-sm text-muted-foreground">
              {t('admin.audit.metadataDescription', {
                action: metadataEvent?.action ?? '',
              })}
            </p>
            {metadataEvent && hasMetadata(metadataEvent) ? (
              <pre
                className="max-h-96 overflow-auto whitespace-pre-wrap break-words rounded-md border border-border bg-muted p-3 font-mono text-xs"
                tabIndex={0}
                aria-label={t('admin.audit.metadataCaption')}
              >
                {prettyMetadata(metadataEvent)}
              </pre>
            ) : (
              <p className="text-sm text-muted-foreground">
                {t('admin.audit.metadataEmpty')}
              </p>
            )}
          </div>
        </Dialog>
      </div>
    </AppLayout>
  );
}
