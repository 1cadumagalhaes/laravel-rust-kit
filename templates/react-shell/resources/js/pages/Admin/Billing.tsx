import { useEffect, useState } from 'react';
import { Head, router, useForm } from '@inertiajs/react';
import {
  ChevronLeft,
  ChevronRight,
  CreditCard,
  ReceiptText,
  Search,
  StickyNote,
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
  Select,
  Table,
  type SelectOption,
} from '@/components/ui';
import AppLayout from '@/layouts/AppLayout';
import { useI18n } from '@/hooks/useI18n';
import { useShell } from '@/hooks/useShell';
import type { AdminBillingPageProps, PaginationMeta } from '@/types/admin';

type BadgeVariant =
  | 'default'
  | 'secondary'
  | 'destructive'
  | 'outline'
  | 'success'
  | 'warning'
  | 'info';

const PROVIDER_IDS = ['stripe', 'polar', 'abacate_pay', 'woovi'] as const;
const ALL_PROVIDERS = '__all__';

function rangeStart(meta: PaginationMeta): number {
  return meta.total === 0 ? 0 : (meta.page - 1) * meta.perPage + 1;
}

function rangeEnd(meta: PaginationMeta): number {
  return meta.total === 0 ? 0 : Math.min(meta.page * meta.perPage, meta.total);
}

export default function Billing(props: AdminBillingPageProps) {
  const { t, formatDate, formatMoney, formatNumber } = useI18n();
  const { hasPermission } = useShell();

  const [statusInput, setStatusInput] = useState<string>(props.statusFilter ?? '');
  const [providerFilter, setProviderFilter] = useState<string>(
    props.providerFilter ?? ALL_PROVIDERS,
  );

  useEffect(() => {
    setStatusInput(props.statusFilter ?? '');
  }, [props.statusFilter]);

  useEffect(() => {
    setProviderFilter(props.providerFilter ?? ALL_PROVIDERS);
  }, [props.providerFilter]);

  const [noteOpen, setNoteOpen] = useState(false);
  const [noteError, setNoteError] = useState('');
  const noteForm = useForm({ accountId: '', subject: '', note: '' });

  const canManage = hasPermission('admin.billing.manage');
  const noteComplete =
    noteForm.data.accountId.trim() !== '' &&
    noteForm.data.subject.trim() !== '' &&
    noteForm.data.note.trim() !== '';

  function providerLabel(provider: string): string {
    if ((PROVIDER_IDS as readonly string[]).includes(provider)) {
      return t(`admin.provider.${provider}`);
    }
    return provider;
  }

  const providerOptions: SelectOption[] = [
    { value: ALL_PROVIDERS, label: t('admin.filter.allProviders') },
    ...PROVIDER_IDS.map((id) => ({ value: id, label: providerLabel(id) })),
  ];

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

  const currentPage = props.subscriptionsPagination.page;
  const maxTotalPages = Math.max(
    props.subscriptionsPagination.totalPages,
    props.paymentsPagination.totalPages,
  );
  const hasPrev = currentPage > 1;
  const hasNext = currentPage < maxTotalPages;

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
    const status = statusInput.trim();
    if (status !== '') {
      query.status = status;
    }
    if (providerFilter !== ALL_PROVIDERS) {
      query.provider = providerFilter;
    }
    router.get('/admin/billing', query, { preserveScroll: true, preserveState: true });
  }

  function resetFilters(): void {
    setStatusInput('');
    setProviderFilter(ALL_PROVIDERS);
    router.get('/admin/billing', {}, { preserveScroll: true, preserveState: true });
  }

  function goToPage(page: number): void {
    if (page < 1 || page > maxTotalPages) {
      return;
    }
    router.get('/admin/billing', appliedQuery(page), {
      preserveScroll: true,
      preserveState: true,
    });
  }

  function openNoteDialog(): void {
    setNoteError('');
    noteForm.clearErrors();
    noteForm.reset();
    setNoteOpen(true);
  }

  function submitNote(): void {
    setNoteError('');
    if (!noteComplete) {
      setNoteError(t('admin.billing.noteInvalid'));
      return;
    }
    noteForm.transform((data) => ({
      accountId: data.accountId.trim(),
      subject: data.subject.trim(),
      note: data.note.trim(),
    }));
    noteForm.post('/admin/billing/audit-note', {
      preserveScroll: true,
      onSuccess: () => {
        setNoteOpen(false);
        noteForm.reset();
      },
      onError: () => {
        setNoteError(t('admin.error'));
      },
    });
  }

  return (
    <AppLayout>
      <Head title={t('admin.billing.title')} />

      <div className="flex flex-col gap-6">
        <header className="flex flex-col gap-3 sm:flex-row sm:items-start sm:justify-between">
          <div className="grid gap-1">
            <h1 className="text-2xl font-semibold tracking-tight">{t('admin.billing.title')}</h1>
            <p className="text-sm text-muted-foreground">{t('admin.billing.description')}</p>
          </div>
          {canManage ? (
            <Button variant="outline" onClick={openNoteDialog}>
              <StickyNote className="size-4" aria-hidden="true" />
              {t('admin.actions.recordNote')}
            </Button>
          ) : null}
        </header>

        {!props.available ? (
          <Alert variant="warning" role="status">
            <TriangleAlert className="mt-0.5 size-5 shrink-0 text-warning" aria-hidden="true" />
            <AlertDescription className="text-foreground/90">
              {t('admin.billing.unavailable')}
            </AlertDescription>
          </Alert>
        ) : null}

        {props.available ? (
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
                  applyFilters();
                }}
              >
                <div className="grid min-w-0 flex-1 gap-2 sm:min-w-64">
                  <Label htmlFor="billing-status">{t('admin.filter.status')}</Label>
                  <Input
                    id="billing-status"
                    value={statusInput}
                    onChange={(event) => setStatusInput(event.target.value)}
                    type="text"
                    name="status"
                    placeholder={t('admin.filter.statusPlaceholder')}
                    autoComplete="off"
                  />
                </div>

                <div className="grid gap-2 sm:w-52">
                  <Label htmlFor="billing-provider">{t('admin.filter.provider')}</Label>
                  <Select
                    id="billing-provider"
                    value={providerFilter}
                    onValueChange={setProviderFilter}
                    name="provider"
                    options={providerOptions}
                    ariaLabel={t('admin.filter.provider')}
                  />
                </div>

                <div className="flex flex-wrap items-center gap-2">
                  <Button type="submit">
                    <Search className="size-4" aria-hidden="true" />
                    {t('common.search')}
                  </Button>
                  <Button variant="outline" onClick={resetFilters}>
                    {t('admin.actions.reset')}
                  </Button>
                </div>
              </form>
            </CardContent>
          </Card>
        ) : null}

        {props.available ? (
          <>
            <Card>
              <CardHeader className="flex flex-col gap-3 sm:flex-row sm:items-start sm:justify-between">
                <div className="grid gap-1.5">
                  <CardTitle as="h2">{t('admin.billing.subscriptions')}</CardTitle>
                  <CardDescription className="tabular-nums">
                    {t('admin.billing.subscriptionsDescription', {
                      total: formatNumber(props.subscriptionsPagination.total),
                    })}
                  </CardDescription>
                </div>
                {props.providerFilter ? (
                  <Badge variant="secondary">
                    <CreditCard className="size-3.5 shrink-0" aria-hidden="true" />
                    {providerLabel(props.providerFilter)}
                  </Badge>
                ) : null}
              </CardHeader>

              <CardContent className="grid gap-4">
                {props.subscriptions.length === 0 ? (
                  <div className="flex flex-col items-center gap-2 rounded-lg border border-dashed border-border px-6 py-10 text-center">
                    <CreditCard className="size-6 text-muted-foreground" aria-hidden="true" />
                    <p className="text-sm font-medium">
                      {t('admin.billing.emptySubscriptions')}
                    </p>
                    <p className="text-sm text-muted-foreground">
                      {t('admin.billing.emptyHint')}
                    </p>
                  </div>
                ) : (
                  <Table caption={t('admin.billing.captionSubscriptions')}>
                    <thead>
                      <tr>
                        <th scope="col">{t('admin.billing.subscription')}</th>
                        <th scope="col">{t('admin.billing.account')}</th>
                        <th scope="col">{t('admin.billing.provider')}</th>
                        <th scope="col">{t('admin.billing.environment')}</th>
                        <th scope="col">{t('admin.billing.plan')}</th>
                        <th scope="col">{t('admin.billing.status')}</th>
                        <th scope="col">
                          <span className="block text-end">{t('admin.billing.amount')}</span>
                        </th>
                        <th scope="col">{t('admin.billing.interval')}</th>
                        <th scope="col">{t('admin.billing.paymentMethod')}</th>
                        <th scope="col">{t('admin.billing.periodEnd')}</th>
                        <th scope="col">{t('admin.billing.cancelAtEnd')}</th>
                        <th scope="col">{t('admin.billing.createdAt')}</th>
                      </tr>
                    </thead>
                    <tbody>
                      {props.subscriptions.map((subscription) => (
                        <tr key={subscription.id}>
                          <td>
                            <code className="font-mono text-xs">
                              {subscription.providerSubscriptionId}
                            </code>
                          </td>
                          <td>
                            <code className="break-all font-mono text-xs">
                              {subscription.accountId}
                            </code>
                          </td>
                          <td>{providerLabel(subscription.provider)}</td>
                          <td>
                            <Badge
                              variant={
                                subscription.environment === 'live' ? 'secondary' : 'outline'
                              }
                            >
                              {environmentLabel(subscription.environment)}
                            </Badge>
                          </td>
                          <td>
                            {subscription.planKey ? (
                              <code className="font-mono text-xs">{subscription.planKey}</code>
                            ) : (
                              <span className="text-muted-foreground">{t('admin.dash')}</span>
                            )}
                          </td>
                          <td>
                            <Badge variant={statusVariant(subscription.status)}>
                              {statusLabel(subscription.status)}
                            </Badge>
                          </td>
                          <td className="whitespace-nowrap text-end tabular-nums">
                            {money(subscription.amountMinor, subscription.currency)}
                          </td>
                          <td>{intervalLabel(subscription.billingInterval)}</td>
                          <td>{paymentMethodLabel(subscription.paymentMethodKind)}</td>
                          <td className="whitespace-nowrap tabular-nums">
                            {formatDate(subscription.currentPeriodEnd) || t('admin.dash')}
                          </td>
                          <td>
                            {subscription.cancelAtPeriodEnd
                              ? t('admin.billing.cancelsYes')
                              : t('admin.billing.cancelsNo')}
                          </td>
                          <td className="whitespace-nowrap tabular-nums">
                            {formatDate(subscription.createdAt) || t('admin.dash')}
                          </td>
                        </tr>
                      ))}
                    </tbody>
                  </Table>
                )}

                {props.subscriptionsPagination.total > 0 ? (
                  <nav
                    className="flex flex-wrap items-center justify-between gap-3"
                    aria-label={t('admin.pagination.label')}
                  >
                    <p className="text-sm text-muted-foreground tabular-nums">
                      {t('admin.pagination.range', {
                        from: formatNumber(rangeStart(props.subscriptionsPagination)),
                        to: formatNumber(rangeEnd(props.subscriptionsPagination)),
                        total: formatNumber(props.subscriptionsPagination.total),
                      })}
                    </p>
                    <div className="flex items-center gap-2">
                      <Button
                        variant="outline"
                        size="sm"
                        disabled={!hasPrev}
                        aria-label={t('admin.pagination.previous')}
                        onClick={() => goToPage(currentPage - 1)}
                      >
                        <ChevronLeft className="size-4" aria-hidden="true" />
                        {t('common.previous')}
                      </Button>
                      <span className="text-sm text-muted-foreground tabular-nums">
                        {t('common.pageOf', {
                          current: currentPage,
                          last: maxTotalPages,
                        })}
                      </span>
                      <Button
                        variant="outline"
                        size="sm"
                        disabled={!hasNext}
                        aria-label={t('admin.pagination.next')}
                        onClick={() => goToPage(currentPage + 1)}
                      >
                        {t('common.next')}
                        <ChevronRight className="size-4" aria-hidden="true" />
                      </Button>
                    </div>
                  </nav>
                ) : null}
              </CardContent>
            </Card>

            <Card>
              <CardHeader className="flex flex-col gap-3 sm:flex-row sm:items-start sm:justify-between">
                <div className="grid gap-1.5">
                  <CardTitle as="h2">{t('admin.billing.payments')}</CardTitle>
                  <CardDescription className="tabular-nums">
                    {t('admin.billing.paymentsDescription', {
                      total: formatNumber(props.paymentsPagination.total),
                    })}
                  </CardDescription>
                </div>
                {props.statusFilter ? (
                  <Badge variant="secondary">{props.statusFilter}</Badge>
                ) : null}
              </CardHeader>

              <CardContent className="grid gap-4">
                {props.payments.length === 0 ? (
                  <div className="flex flex-col items-center gap-2 rounded-lg border border-dashed border-border px-6 py-10 text-center">
                    <ReceiptText className="size-6 text-muted-foreground" aria-hidden="true" />
                    <p className="text-sm font-medium">{t('admin.billing.emptyPayments')}</p>
                    <p className="text-sm text-muted-foreground">
                      {t('admin.billing.emptyHint')}
                    </p>
                  </div>
                ) : (
                  <Table caption={t('admin.billing.captionPayments')}>
                    <thead>
                      <tr>
                        <th scope="col">{t('admin.billing.payment')}</th>
                        <th scope="col">{t('admin.billing.account')}</th>
                        <th scope="col">{t('admin.billing.provider')}</th>
                        <th scope="col">{t('admin.billing.environment')}</th>
                        <th scope="col">{t('admin.billing.kind')}</th>
                        <th scope="col">{t('admin.billing.status')}</th>
                        <th scope="col">
                          <span className="block text-end">{t('admin.billing.amount')}</span>
                        </th>
                        <th scope="col">
                          <span className="block text-end">{t('admin.billing.refunded')}</span>
                        </th>
                        <th scope="col">{t('admin.billing.paidAt')}</th>
                        <th scope="col">{t('admin.billing.createdAt')}</th>
                      </tr>
                    </thead>
                    <tbody>
                      {props.payments.map((payment) => (
                        <tr key={payment.id}>
                          <td>
                            <code className="font-mono text-xs">{payment.providerPaymentId}</code>
                          </td>
                          <td>
                            <code className="break-all font-mono text-xs">
                              {payment.accountId}
                            </code>
                          </td>
                          <td>{providerLabel(payment.provider)}</td>
                          <td>
                            <Badge
                              variant={payment.environment === 'live' ? 'secondary' : 'outline'}
                            >
                              {environmentLabel(payment.environment)}
                            </Badge>
                          </td>
                          <td>{paymentKindLabel(payment.kind)}</td>
                          <td>
                            <Badge variant={statusVariant(payment.status)}>
                              {statusLabel(payment.status)}
                            </Badge>
                          </td>
                          <td className="whitespace-nowrap text-end tabular-nums">
                            {money(payment.amountMinor, payment.currency)}
                          </td>
                          <td className="whitespace-nowrap text-end tabular-nums">
                            {money(payment.refundedMinor, payment.currency)}
                          </td>
                          <td className="whitespace-nowrap tabular-nums">
                            {formatDate(payment.paidAt) || t('admin.dash')}
                          </td>
                          <td className="whitespace-nowrap tabular-nums">
                            {formatDate(payment.createdAt) || t('admin.dash')}
                          </td>
                        </tr>
                      ))}
                    </tbody>
                  </Table>
                )}

                {props.paymentsPagination.total > 0 ? (
                  <nav
                    className="flex flex-wrap items-center justify-between gap-3"
                    aria-label={t('admin.pagination.label')}
                  >
                    <p className="text-sm text-muted-foreground tabular-nums">
                      {t('admin.pagination.range', {
                        from: formatNumber(rangeStart(props.paymentsPagination)),
                        to: formatNumber(rangeEnd(props.paymentsPagination)),
                        total: formatNumber(props.paymentsPagination.total),
                      })}
                    </p>
                    <div className="flex items-center gap-2">
                      <Button
                        variant="outline"
                        size="sm"
                        disabled={!hasPrev}
                        aria-label={t('admin.pagination.previous')}
                        onClick={() => goToPage(currentPage - 1)}
                      >
                        <ChevronLeft className="size-4" aria-hidden="true" />
                        {t('common.previous')}
                      </Button>
                      <span className="text-sm text-muted-foreground tabular-nums">
                        {t('common.pageOf', {
                          current: currentPage,
                          last: maxTotalPages,
                        })}
                      </span>
                      <Button
                        variant="outline"
                        size="sm"
                        disabled={!hasNext}
                        aria-label={t('admin.pagination.next')}
                        onClick={() => goToPage(currentPage + 1)}
                      >
                        {t('common.next')}
                        <ChevronRight className="size-4" aria-hidden="true" />
                      </Button>
                    </div>
                  </nav>
                ) : null}
              </CardContent>
            </Card>
          </>
        ) : null}

        <Dialog
          open={noteOpen}
          onOpenChange={setNoteOpen}
          title={t('admin.billing.noteTitle')}
          description={t('admin.billing.noteDescription')}
          footer={
            <>
              <Button variant="outline" onClick={() => setNoteOpen(false)}>
                {t('common.cancel')}
              </Button>
              <Button disabled={noteForm.processing} onClick={submitNote}>
                {noteForm.processing ? t('admin.working') : t('admin.billing.noteSubmit')}
              </Button>
            </>
          }
        >
          <form
            className="grid gap-4"
            noValidate
            onSubmit={(event) => {
              event.preventDefault();
              submitNote();
            }}
          >
            <div className="grid gap-2">
              <Label htmlFor="billing-note-account">{t('admin.billing.noteAccountId')}</Label>
              <Input
                id="billing-note-account"
                value={noteForm.data.accountId}
                onChange={(event) => noteForm.setData('accountId', event.target.value)}
                type="text"
                name="accountId"
                className="font-mono"
                placeholder={t('admin.billing.noteAccountIdPlaceholder')}
                autoComplete="off"
                spellCheck={false}
                required
              />
            </div>
            <div className="grid gap-2">
              <Label htmlFor="billing-note-subject">{t('admin.billing.noteSubject')}</Label>
              <Input
                id="billing-note-subject"
                value={noteForm.data.subject}
                onChange={(event) => noteForm.setData('subject', event.target.value)}
                type="text"
                name="subject"
                placeholder={t('admin.billing.noteSubjectPlaceholder')}
                required
              />
            </div>
            <div className="grid gap-2">
              <Label htmlFor="billing-note-note">{t('admin.billing.noteNote')}</Label>
              <textarea
                id="billing-note-note"
                value={noteForm.data.note}
                onChange={(event) => noteForm.setData('note', event.target.value)}
                name="note"
                rows={4}
                required
                placeholder={t('admin.billing.notePlaceholder')}
                className="flex min-h-24 w-full rounded-md border border-input bg-background px-3 py-2 text-base text-foreground shadow-sm transition-colors placeholder:text-muted-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background disabled:cursor-not-allowed disabled:opacity-50 md:text-sm"
              />
            </div>
            {noteError ? (
              <p className="text-sm font-medium text-destructive" role="alert">
                {noteError}
              </p>
            ) : null}
          </form>
        </Dialog>
      </div>
    </AppLayout>
  );
}
