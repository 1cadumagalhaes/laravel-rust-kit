import { useEffect, useMemo, useState } from 'react';
import { Head, router } from '@inertiajs/react';
import {
  ChevronLeft,
  ChevronRight,
  CircleDollarSign,
  Download,
  Gift,
  Inbox,
  Search,
  ShoppingBag,
  TriangleAlert,
  Users,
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
  Input,
  Label,
  Select,
  Table,
  type SelectOption,
} from '@/components/ui';
import AppLayout from '@/layouts/AppLayout';
import { useI18n } from '@/hooks/useI18n';
import type { AdminLeadsPageProps, PaginationMeta } from '@/types/admin';

const EXPORT_LINK_CLASS =
  'inline-flex min-h-10 items-center justify-center gap-2 rounded-md border border-input bg-background px-4 text-sm font-medium text-foreground shadow-sm transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background';

const KNOWN_STATUSES = new Set(['pending', 'granted', 'paid', 'failed']);
const KNOWN_PROVIDERS = new Set(['stripe', 'polar', 'abacate_pay', 'woovi']);
const KNOWN_PRICING_MODES = new Set(['fixed', 'pay_what_you_want']);

function rangeStart(meta: PaginationMeta): number {
  return meta.total === 0 ? 0 : (meta.page - 1) * meta.perPage + 1;
}

function rangeEnd(meta: PaginationMeta): number {
  return meta.total === 0 ? 0 : Math.min(meta.page * meta.perPage, meta.total);
}

function statusBadgeVariant(status: string): 'success' | 'warning' | 'destructive' | 'outline' {
  switch (status) {
    case 'paid':
    case 'granted':
      return 'success';
    case 'pending':
      return 'warning';
    case 'failed':
      return 'destructive';
    default:
      return 'outline';
  }
}

export default function Leads(props: AdminLeadsPageProps) {
  const { t, formatDate, formatMoney, formatNumber } = useI18n();

  const [searchInput, setSearchInput] = useState<string>(props.search ?? '');
  const [statusInput, setStatusInput] = useState<string>(props.statusFilter ?? '');

  useEffect(() => {
    setSearchInput(props.search ?? '');
  }, [props.search]);

  useEffect(() => {
    setStatusInput(props.statusFilter ?? '');
  }, [props.statusFilter]);

  const statusOptions: SelectOption[] = useMemo(
    () => [
      { value: '', label: t('admin.leads.allStatuses') },
      { value: 'pending', label: t('admin.status.pending') },
      { value: 'granted', label: t('admin.status.granted') },
      { value: 'paid', label: t('admin.status.paid') },
      { value: 'failed', label: t('admin.status.failed') },
    ],
    [t],
  );

  const exportHref = useMemo(() => {
    const params = new URLSearchParams();
    const q = (props.search ?? '').trim();
    const status = (props.statusFilter ?? '').trim();
    if (q !== '') {
      params.set('q', q);
    }
    if (status !== '') {
      params.set('status', status);
    }
    const qs = params.toString();
    return qs === '' ? '/admin/leads/export.csv' : `/admin/leads/export.csv?${qs}`;
  }, [props.search, props.statusFilter]);

  const revenueCurrency = useMemo(() => {
    const firstPaid = props.leads.find(
      (lead) => lead.status === 'paid' && lead.currency.trim() !== '',
    );
    if (firstPaid) {
      return firstPaid.currency;
    }
    const firstLead = props.leads[0];
    if (firstLead && firstLead.currency.trim() !== '') {
      return firstLead.currency;
    }
    return 'USD';
  }, [props.leads]);

  function appliedQuery(page: number): Record<string, string> {
    const query: Record<string, string> = {};
    const q = (props.search ?? '').trim();
    const status = (props.statusFilter ?? '').trim();
    if (q !== '') {
      query.q = q;
    }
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
    const q = searchInput.trim();
    const status = statusInput.trim();
    if (q !== '') {
      query.q = q;
    }
    if (status !== '') {
      query.status = status;
    }
    router.get('/admin/leads', query, { preserveScroll: true, preserveState: true });
  }

  function resetFilters(): void {
    setSearchInput('');
    setStatusInput('');
    router.get('/admin/leads', {}, { preserveScroll: true, preserveState: true });
  }

  function goToPage(page: number): void {
    if (page < 1 || page > props.pagination.totalPages) {
      return;
    }
    router.get('/admin/leads', appliedQuery(page), { preserveScroll: true, preserveState: true });
  }

  function renderStatusLabel(status: string): string {
    return KNOWN_STATUSES.has(status) ? t(`admin.status.${status}`) : status;
  }

  function renderProviderLabel(provider: string | null): string {
    if (!provider || provider.trim() === '') {
      return t('admin.dash');
    }
    return KNOWN_PROVIDERS.has(provider) ? t(`admin.provider.${provider}`) : provider;
  }

  function renderPricingModeLabel(mode: string): string {
    return KNOWN_PRICING_MODES.has(mode) ? t(`admin.leads.pricingMode.${mode}`) : mode;
  }

  return (
    <AppLayout>
      <Head title={t('admin.leads.title')} />

      <div className="flex flex-col gap-6">
        <header className="flex flex-col gap-3 sm:flex-row sm:items-start sm:justify-between">
          <div className="grid gap-1">
            <h1 className="text-2xl font-semibold tracking-tight">{t('admin.leads.title')}</h1>
            <p className="text-sm text-muted-foreground">{t('admin.leads.description')}</p>
          </div>
          {props.available && props.canExport ? (
            <a href={exportHref} className={EXPORT_LINK_CLASS}>
              <Download className="size-4" aria-hidden="true" />
              {t('admin.leads.exportCsv')}
            </a>
          ) : null}
        </header>

        {!props.available ? (
          <Alert variant="warning" role="status">
            <TriangleAlert className="mt-0.5 size-5 shrink-0 text-warning" aria-hidden="true" />
            <AlertDescription className="text-foreground/90">
              {t('admin.leads.unavailable')}
            </AlertDescription>
          </Alert>
        ) : (
          <>
            <section
              className="grid gap-4 sm:grid-cols-2 lg:grid-cols-4"
              aria-label={t('admin.leads.title')}
            >
              <Card>
                <CardHeader className="gap-2">
                  <CardDescription className="flex items-center gap-2">
                    <Users className="size-4 shrink-0" aria-hidden="true" />
                    {t('admin.leads.kpi.total')}
                  </CardDescription>
                  <CardTitle as="h2" className="text-2xl tabular-nums">
                    {formatNumber(props.totalLeads)}
                  </CardTitle>
                </CardHeader>
              </Card>

              <Card>
                <CardHeader className="gap-2">
                  <CardDescription className="flex items-center gap-2">
                    <Gift className="size-4 shrink-0" aria-hidden="true" />
                    {t('admin.leads.kpi.granted')}
                  </CardDescription>
                  <CardTitle as="h2" className="text-2xl tabular-nums">
                    {formatNumber(props.grantedCount)}
                  </CardTitle>
                </CardHeader>
              </Card>

              <Card>
                <CardHeader className="gap-2">
                  <CardDescription className="flex items-center gap-2">
                    <ShoppingBag className="size-4 shrink-0" aria-hidden="true" />
                    {t('admin.leads.kpi.paid')}
                  </CardDescription>
                  <CardTitle as="h2" className="text-2xl tabular-nums">
                    {formatNumber(props.paidCount)}
                  </CardTitle>
                </CardHeader>
              </Card>

              <Card>
                <CardHeader className="gap-2">
                  <CardDescription className="flex items-center gap-2">
                    <CircleDollarSign className="size-4 shrink-0" aria-hidden="true" />
                    {t('admin.leads.kpi.revenue')}
                  </CardDescription>
                  <CardTitle as="h2" className="text-2xl tabular-nums">
                    {formatMoney({
                      minorUnits: props.totalRevenueMinor,
                      currency: revenueCurrency,
                    })}
                  </CardTitle>
                </CardHeader>
              </Card>
            </section>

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
                    <Label htmlFor="leads-search">{t('admin.leads.searchLabel')}</Label>
                    <Input
                      id="leads-search"
                      name="q"
                      type="text"
                      value={searchInput}
                      onChange={(event) => setSearchInput(event.target.value)}
                      placeholder={t('admin.leads.searchPlaceholder')}
                      autoComplete="off"
                    />
                  </div>
                  <div className="grid min-w-0 gap-2 sm:w-56">
                    <Label htmlFor="leads-status">{t('admin.leads.statusLabel')}</Label>
                    <Select
                      id="leads-status"
                      name="status"
                      value={statusInput}
                      onValueChange={setStatusInput}
                      options={statusOptions}
                    />
                  </div>
                  <div className="flex flex-wrap items-center gap-2">
                    <Button type="submit">
                      <Search className="size-4" aria-hidden="true" />
                      {t('admin.actions.apply')}
                    </Button>
                    <Button type="button" variant="outline" onClick={resetFilters}>
                      {t('admin.actions.reset')}
                    </Button>
                  </div>
                </form>
              </CardContent>
            </Card>

            <Card>
              <CardHeader>
                <CardTitle as="h2" className="flex items-center gap-2">
                  <Inbox className="size-4 text-muted-foreground" aria-hidden="true" />
                  {t('admin.leads.caption')}
                </CardTitle>
                <CardDescription className="tabular-nums">
                  {t('admin.pagination.total', {
                    total: formatNumber(props.pagination.total),
                  })}
                </CardDescription>
              </CardHeader>

              <CardContent className="grid gap-4">
                {props.leads.length === 0 ? (
                  <div className="flex flex-col items-center gap-2 rounded-lg border border-dashed border-border px-6 py-10 text-center">
                    <Inbox className="size-6 text-muted-foreground" aria-hidden="true" />
                    <p className="text-sm font-medium">{t('admin.leads.empty')}</p>
                    <p className="text-sm text-muted-foreground">{t('admin.leads.emptyHint')}</p>
                  </div>
                ) : (
                  <Table caption={t('admin.leads.caption')}>
                    <thead>
                      <tr>
                        <th scope="col">{t('admin.leads.columns.lead')}</th>
                        <th scope="col">{t('admin.leads.columns.plan')}</th>
                        <th scope="col">
                          <span className="block text-end">{t('admin.leads.columns.amount')}</span>
                        </th>
                        <th scope="col">{t('admin.leads.columns.status')}</th>
                        <th scope="col">{t('admin.leads.columns.provider')}</th>
                        <th scope="col">{t('admin.leads.columns.marketing')}</th>
                        <th scope="col">{t('admin.leads.columns.createdAt')}</th>
                      </tr>
                    </thead>
                    <tbody>
                      {props.leads.map((lead) => (
                        <tr key={lead.id}>
                          <td>
                            <div className="flex flex-col gap-0.5">
                              <span className="font-medium text-foreground">{lead.email}</span>
                              {lead.name ? (
                                <span className="text-xs text-muted-foreground">{lead.name}</span>
                              ) : null}
                            </div>
                          </td>
                          <td>
                            <div className="flex flex-col items-start gap-1">
                              <code className="font-mono text-xs">{lead.planCode}</code>
                              <Badge variant="outline">
                                {renderPricingModeLabel(lead.pricingMode)}
                              </Badge>
                            </div>
                          </td>
                          <td className="whitespace-nowrap text-end tabular-nums">
                            {lead.amountMinor === 0
                              ? t('admin.leads.freeAmount')
                              : formatMoney({
                                  minorUnits: lead.amountMinor,
                                  currency: lead.currency,
                                })}
                          </td>
                          <td>
                            <Badge variant={statusBadgeVariant(lead.status)}>
                              {renderStatusLabel(lead.status)}
                            </Badge>
                          </td>
                          <td className="whitespace-nowrap">
                            {renderProviderLabel(lead.provider)}
                          </td>
                          <td>
                            <Badge variant={lead.marketingConsent ? 'success' : 'secondary'}>
                              {lead.marketingConsent
                                ? t('admin.leads.marketingYes')
                                : t('admin.leads.marketingNo')}
                            </Badge>
                          </td>
                          <td className="whitespace-nowrap tabular-nums">
                            {formatDate(lead.createdAt) || t('admin.dash')}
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
                        from: formatNumber(rangeStart(props.pagination)),
                        to: formatNumber(rangeEnd(props.pagination)),
                        total: formatNumber(props.pagination.total),
                      })}
                    </p>
                    <div className="flex items-center gap-2">
                      <Button
                        variant="outline"
                        size="sm"
                        disabled={props.pagination.page <= 1}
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
                        disabled={props.pagination.page >= props.pagination.totalPages}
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
          </>
        )}
      </div>
    </AppLayout>
  );
}
