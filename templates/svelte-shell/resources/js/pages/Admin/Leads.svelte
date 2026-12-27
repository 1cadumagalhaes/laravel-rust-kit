<script lang="ts">
  import { untrack } from 'svelte';
  import { router } from '@inertiajs/svelte';
  import {
    ChevronLeft,
    ChevronRight,
    CircleCheck,
    CircleX,
    Clock,
    Download,
    Gift,
    Inbox,
    Search,
    TriangleAlert,
  } from '@lucide/svelte';
  import type { LucideIcon } from '@lucide/svelte';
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
  import Input from '@/components/ui/Input.svelte';
  import Label from '@/components/ui/Label.svelte';
  import Select from '@/components/ui/Select.svelte';
  import Table from '@/components/ui/Table.svelte';
  import type { SelectOption } from '@/components/ui/types';
  import { useI18n } from '@/lib/i18n.svelte';
  import type { AdminLeadsPageProps } from '@/types/admin';

  type BadgeVariant =
    | 'default'
    | 'secondary'
    | 'destructive'
    | 'outline'
    | 'success'
    | 'warning'
    | 'info';

  const ALL_STATUSES = '__all__';
  const LEAD_STATUSES = ['pending', 'granted', 'paid', 'failed'] as const;
  const PROVIDER_IDS = ['stripe', 'polar', 'abacate_pay', 'woovi'] as const;

  let {
    available,
    leads,
    pagination,
    search: appliedSearch,
    statusFilter: appliedStatusFilter,
    totalLeads,
    grantedCount,
    paidCount,
    totalRevenueMinor,
    canExport,
  }: AdminLeadsPageProps = $props();

  const i18n = useI18n();
  const t = i18n.t;
  const formatDate = i18n.formatDate;
  const formatMoney = i18n.formatMoney;
  const formatNumber = i18n.formatNumber;

  let search = $state<string>(untrack(() => appliedSearch ?? ''));
  let statusFilter = $state<string>(untrack(() => appliedStatusFilter ?? ALL_STATUSES));

  const statusOptions = $derived<SelectOption[]>([
    { value: ALL_STATUSES, label: t('admin.leads.filter.allStatuses') },
    ...LEAD_STATUSES.map((status) => ({
      value: status,
      label: t(`admin.leads.status.${status}`),
    })),
  ]);

  const revenueCurrency = $derived.by(() => {
    const paidLead = leads.find((lead) => lead.status === 'paid' && lead.currency.trim() !== '');
    if (paidLead) {
      return paidLead.currency;
    }
    const firstLead = leads[0];
    if (firstLead && firstLead.currency.trim() !== '') {
      return firstLead.currency;
    }
    return 'USD';
  });

  const exportHref = $derived.by(() => {
    const params = new URLSearchParams();
    const term = (appliedSearch ?? '').trim();
    if (term !== '') {
      params.set('search', term);
    }
    const status = (appliedStatusFilter ?? '').trim();
    if (status !== '') {
      params.set('status', status);
    }
    const qs = params.toString();
    return qs === '' ? '/admin/leads/export.csv' : `/admin/leads/export.csv?${qs}`;
  });

  const hasPrev = $derived(pagination.page > 1);
  const hasNext = $derived(pagination.page < pagination.totalPages);

  const rangeStart = $derived.by(() => {
    if (pagination.total === 0) {
      return 0;
    }
    return (pagination.page - 1) * pagination.perPage + 1;
  });

  const rangeEnd = $derived.by(() => {
    if (pagination.total === 0) {
      return 0;
    }
    return Math.min(pagination.page * pagination.perPage, pagination.total);
  });

  function appliedQuery(page: number): Record<string, string> {
    const query: Record<string, string> = {};
    const term = (appliedSearch ?? '').trim();
    if (term !== '') {
      query.search = term;
    }
    const status = (appliedStatusFilter ?? '').trim();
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
    const term = search.trim();
    if (term !== '') {
      query.search = term;
    }
    if (statusFilter !== ALL_STATUSES) {
      query.status = statusFilter;
    }
    router.get('/admin/leads', query, { preserveScroll: true, preserveState: true });
  }

  function resetFilters(): void {
    search = '';
    statusFilter = ALL_STATUSES;
    router.get('/admin/leads', {}, { preserveScroll: true, preserveState: true });
  }

  function goToPage(page: number): void {
    if (page < 1 || page > pagination.totalPages) {
      return;
    }
    router.get('/admin/leads', appliedQuery(page), {
      preserveScroll: true,
      preserveState: true,
    });
  }

  function statusMeta(status: string): { label: string; variant: BadgeVariant; icon: LucideIcon | null } {
    switch (status) {
      case 'pending':
        return { label: t('admin.leads.status.pending'), variant: 'warning', icon: Clock };
      case 'granted':
        return { label: t('admin.leads.status.granted'), variant: 'info', icon: Gift };
      case 'paid':
        return { label: t('admin.leads.status.paid'), variant: 'success', icon: CircleCheck };
      case 'failed':
        return { label: t('admin.leads.status.failed'), variant: 'destructive', icon: CircleX };
      default:
        return { label: status, variant: 'outline', icon: null };
    }
  }

  function providerLabel(provider: string | null): string {
    if (!provider) {
      return t('admin.dash');
    }
    if ((PROVIDER_IDS as readonly string[]).includes(provider)) {
      return t(`admin.provider.${provider}`);
    }
    return provider;
  }

  function pricingModeLabel(mode: string): string {
    return mode === 'pay_what_you_want' ? t('admin.leads.mode.pwyw') : t('admin.leads.mode.fixed');
  }
</script>

<svelte:head>
  <title>{t('admin.leads.title')}</title>
</svelte:head>

<AppLayout>
  <div class="flex flex-col gap-6">
    <header class="flex flex-col gap-3 sm:flex-row sm:items-start sm:justify-between">
      <div class="grid gap-1">
        <h1 class="text-2xl font-semibold tracking-tight">{t('admin.leads.title')}</h1>
        <p class="text-sm text-muted-foreground">{t('admin.leads.description')}</p>
      </div>
      {#if available && canExport}
        <a
          href={exportHref}
          class="inline-flex min-h-10 shrink-0 items-center justify-center gap-2 whitespace-nowrap rounded-md border border-input bg-background px-4 py-2 text-sm font-medium text-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
        >
          <Download class="size-4" aria-hidden="true" />
          {t('admin.leads.exportCsv')}
        </a>
      {/if}
    </header>

    {#if !available}
      <div role="status">
        <Alert variant="warning">
          <TriangleAlert class="mt-0.5 size-5 shrink-0 text-warning" aria-hidden="true" />
          <AlertDescription class="text-foreground/90">
            {t('admin.leads.unavailable')}
          </AlertDescription>
        </Alert>
      </div>
    {:else}
      <section class="grid gap-4 sm:grid-cols-2 lg:grid-cols-4" aria-label={t('admin.leads.title')}>
        <Card>
          <CardHeader class="pb-2">
            <CardDescription>{t('admin.leads.kpi.total')}</CardDescription>
            <CardTitle as="p" class="text-2xl tabular-nums">
              {formatNumber(totalLeads)}
            </CardTitle>
          </CardHeader>
        </Card>

        <Card>
          <CardHeader class="pb-2">
            <CardDescription>{t('admin.leads.kpi.granted')}</CardDescription>
            <CardTitle as="p" class="text-2xl tabular-nums">
              {formatNumber(grantedCount)}
            </CardTitle>
          </CardHeader>
        </Card>

        <Card>
          <CardHeader class="pb-2">
            <CardDescription>{t('admin.leads.kpi.paid')}</CardDescription>
            <CardTitle as="p" class="text-2xl tabular-nums">
              {formatNumber(paidCount)}
            </CardTitle>
          </CardHeader>
        </Card>

        <Card>
          <CardHeader class="pb-2">
            <CardDescription>{t('admin.leads.kpi.revenue')}</CardDescription>
            <CardTitle as="p" class="text-2xl tabular-nums">
              {formatMoney({ minorUnits: totalRevenueMinor, currency: revenueCurrency })}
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
            class="flex flex-col gap-4 sm:flex-row sm:flex-wrap sm:items-end"
            novalidate
            onsubmit={(event) => {
              event.preventDefault();
              applyFilters();
            }}
          >
            <div class="grid min-w-0 flex-1 gap-2 sm:min-w-64">
              <Label for="leads-search">{t('admin.leads.filter.search')}</Label>
              <Input
                id="leads-search"
                bind:value={search}
                type="search"
                name="search"
                placeholder={t('admin.leads.filter.searchPlaceholder')}
                autocomplete="off"
              />
            </div>

            <div class="grid gap-2 sm:w-52">
              <Label for="leads-status">{t('admin.leads.filter.status')}</Label>
              <Select
                id="leads-status"
                bind:value={statusFilter}
                options={statusOptions}
              />
            </div>

            <div class="flex flex-wrap items-center gap-2">
              <Button type="submit">
                <Search class="size-4" aria-hidden="true" />
                {t('admin.actions.apply')}
              </Button>
              <Button variant="outline" onclick={resetFilters}>
                {t('admin.actions.reset')}
              </Button>
            </div>
          </form>
        </CardContent>
      </Card>

      <Card>
        <CardHeader class="flex flex-col gap-3 sm:flex-row sm:items-start sm:justify-between">
          <div class="grid gap-1.5">
            <CardTitle as="h2">{t('admin.leads.caption')}</CardTitle>
            <CardDescription class="tabular-nums">
              {t('admin.pagination.total', { total: formatNumber(pagination.total) })}
            </CardDescription>
          </div>
          {#if appliedStatusFilter}
            {const activeMeta = $derived(statusMeta(appliedStatusFilter))}
            {const ActiveIcon = $derived(activeMeta.icon)}
            <Badge variant={activeMeta.variant}>
              {#if ActiveIcon}
                <ActiveIcon class="size-3.5 shrink-0" aria-hidden="true" />
              {/if}
              {activeMeta.label}
            </Badge>
          {/if}
        </CardHeader>

        <CardContent class="grid gap-4">
          {#if leads.length === 0}
            <div
              class="flex flex-col items-center gap-2 rounded-lg border border-dashed border-border px-6 py-10 text-center"
            >
              <Inbox class="size-6 text-muted-foreground" aria-hidden="true" />
              <p class="text-sm font-medium">{t('admin.leads.empty')}</p>
              <p class="text-sm text-muted-foreground">{t('admin.leads.emptyHint')}</p>
            </div>
          {:else}
            <Table caption={t('admin.leads.caption')}>
              <thead>
                <tr>
                  <th scope="col">
                    {t('admin.leads.columns.email')} / {t('admin.leads.columns.name')}
                  </th>
                  <th scope="col">{t('admin.leads.columns.plan')}</th>
                  <th scope="col">{t('admin.leads.columns.amount')}</th>
                  <th scope="col">{t('admin.leads.columns.provider')}</th>
                  <th scope="col">{t('admin.leads.columns.status')}</th>
                  <th scope="col">{t('admin.leads.columns.marketing')}</th>
                  <th scope="col">{t('admin.leads.columns.createdAt')}</th>
                </tr>
              </thead>
              <tbody>
                {#each leads as lead (lead.id)}
                  {const meta = $derived(statusMeta(lead.status))}
                  {const StatusIcon = $derived(meta.icon)}
                  <tr>
                    <td>
                      <div class="grid gap-0.5">
                        <span class="break-all font-medium">{lead.email}</span>
                        {#if lead.name}
                          <span class="text-xs text-muted-foreground">{lead.name}</span>
                        {/if}
                      </div>
                    </td>
                    <td>
                      <code class="font-mono text-xs">{lead.planCode}</code>
                    </td>
                    <td class="whitespace-nowrap">
                      <div class="flex flex-wrap items-center gap-2">
                        <span class="tabular-nums">
                          {formatMoney({ minorUnits: lead.amountMinor, currency: lead.currency })}
                        </span>
                        <Badge variant="outline">{pricingModeLabel(lead.pricingMode)}</Badge>
                      </div>
                    </td>
                    <td class="whitespace-nowrap">
                      {#if lead.provider}
                        {providerLabel(lead.provider)}
                      {:else}
                        <span class="text-muted-foreground">{t('admin.dash')}</span>
                      {/if}
                    </td>
                    <td class="whitespace-nowrap">
                      <Badge variant={meta.variant}>
                        {#if StatusIcon}
                          <StatusIcon class="size-3.5 shrink-0" aria-hidden="true" />
                        {/if}
                        {meta.label}
                      </Badge>
                    </td>
                    <td class="whitespace-nowrap">
                      <Badge variant={lead.marketingConsent ? 'secondary' : 'outline'}>
                        {lead.marketingConsent
                          ? t('admin.leads.marketing.yes')
                          : t('admin.leads.marketing.no')}
                      </Badge>
                    </td>
                    <td class="whitespace-nowrap tabular-nums">
                      {formatDate(lead.createdAt) || t('admin.dash')}
                    </td>
                  </tr>
                {/each}
              </tbody>
            </Table>
          {/if}

          {#if pagination.total > 0}
            <nav
              class="flex flex-wrap items-center justify-between gap-3"
              aria-label={t('admin.pagination.label')}
            >
              <p class="text-sm text-muted-foreground tabular-nums">
                {t('admin.pagination.range', {
                  from: formatNumber(rangeStart),
                  to: formatNumber(rangeEnd),
                  total: formatNumber(pagination.total),
                })}
              </p>
              <div class="flex items-center gap-2">
                <Button
                  variant="outline"
                  size="sm"
                  disabled={!hasPrev}
                  aria-label={t('admin.pagination.previous')}
                  onclick={() => goToPage(pagination.page - 1)}
                >
                  <ChevronLeft class="size-4" aria-hidden="true" />
                  {t('common.previous')}
                </Button>
                <span class="text-sm text-muted-foreground tabular-nums">
                  {t('common.pageOf', {
                    current: pagination.page,
                    last: pagination.totalPages,
                  })}
                </span>
                <Button
                  variant="outline"
                  size="sm"
                  disabled={!hasNext}
                  aria-label={t('admin.pagination.next')}
                  onclick={() => goToPage(pagination.page + 1)}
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
  </div>
</AppLayout>
