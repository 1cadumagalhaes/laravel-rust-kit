<script lang="ts">
  import { untrack } from 'svelte';
  import { router, useForm } from '@inertiajs/svelte';
  import {
    ChevronLeft,
    ChevronRight,
    CreditCard,
    ReceiptText,
    Search,
    StickyNote,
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
  import Select from '@/components/ui/Select.svelte';
  import Table from '@/components/ui/Table.svelte';
  import type { SelectOption } from '@/components/ui/types';
  import { useI18n } from '@/lib/i18n.svelte';
  import { useShell } from '@/lib/shell.svelte';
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

  let {
    available,
    subscriptions,
    payments,
    subscriptionsPagination,
    paymentsPagination,
    statusFilter: appliedStatusFilter,
    providerFilter: appliedProviderFilter,
  }: AdminBillingPageProps = $props();
  const i18n = useI18n();
  const t = i18n.t;
  const formatDate = i18n.formatDate;
  const formatMoney = i18n.formatMoney;
  const formatNumber = i18n.formatNumber;
  const shell = useShell();

  let statusInput = $state<string>(untrack(() => appliedStatusFilter ?? ''));
  let providerFilter = $state<string>(untrack(() => appliedProviderFilter ?? ALL_PROVIDERS));

  let noteOpen = $state(false);
  let noteError = $state('');
  const noteForm = useForm({ accountId: '', subject: '', note: '' });

  const canManage = $derived(shell.hasPermission('admin.billing.manage'));
  const noteComplete = $derived(
    noteForm.accountId.trim() !== '' &&
      noteForm.subject.trim() !== '' &&
      noteForm.note.trim() !== '',
  );

  const providerOptions = $derived<SelectOption[]>([
    { value: ALL_PROVIDERS, label: t('admin.filter.allProviders') },
    ...PROVIDER_IDS.map((id) => ({ value: id, label: providerLabel(id) })),
  ]);

  const currentPage = $derived(subscriptionsPagination.page);
  const maxTotalPages = $derived(
    Math.max(subscriptionsPagination.totalPages, paymentsPagination.totalPages),
  );
  const hasPrev = $derived(currentPage > 1);
  const hasNext = $derived(currentPage < maxTotalPages);

  function providerLabel(provider: string): string {
    if ((PROVIDER_IDS as readonly string[]).includes(provider)) {
      return t(`admin.provider.${provider}`);
    }
    return provider;
  }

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

  function rangeStart(meta: PaginationMeta): number {
    return meta.total === 0 ? 0 : (meta.page - 1) * meta.perPage + 1;
  }

  function rangeEnd(meta: PaginationMeta): number {
    return meta.total === 0 ? 0 : Math.min(meta.page * meta.perPage, meta.total);
  }

  function appliedQuery(page: number): Record<string, string> {
    const query: Record<string, string> = {};
    const status = (appliedStatusFilter ?? '').trim();
    if (status !== '') {
      query.status = status;
    }
    const provider = (appliedProviderFilter ?? '').trim();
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
    statusInput = '';
    providerFilter = ALL_PROVIDERS;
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
    noteError = '';
    noteForm.clearErrors();
    noteForm.reset();
    noteOpen = true;
  }

  function submitNote(): void {
    noteError = '';
    if (!noteComplete) {
      noteError = t('admin.billing.noteInvalid');
      return;
    }
    noteForm
      .transform((data) => ({
        accountId: data.accountId.trim(),
        subject: data.subject.trim(),
        note: data.note.trim(),
      }))
      .post('/admin/billing/audit-note', {
        preserveScroll: true,
        onSuccess: () => {
          noteOpen = false;
          noteForm.reset();
        },
        onError: () => {
          noteError = t('admin.error');
        },
      });
  }
</script>

<svelte:head>
  <title>{t('admin.billing.title')}</title>
</svelte:head>

<AppLayout>
  <div class="flex flex-col gap-6">
    <header class="flex flex-col gap-3 sm:flex-row sm:items-start sm:justify-between">
      <div class="grid gap-1">
        <h1 class="text-2xl font-semibold tracking-tight">{t('admin.billing.title')}</h1>
        <p class="text-sm text-muted-foreground">{t('admin.billing.description')}</p>
      </div>
      {#if canManage}
        <Button variant="outline" onclick={openNoteDialog}>
          <StickyNote class="size-4" aria-hidden="true" />
          {t('admin.actions.recordNote')}
        </Button>
      {/if}
    </header>

    {#if !available}
      <div role="status">
        <Alert variant="warning">
          <TriangleAlert class="mt-0.5 size-5 shrink-0 text-warning" aria-hidden="true" />
          <AlertDescription class="text-foreground/90">
            {t('admin.billing.unavailable')}
          </AlertDescription>
        </Alert>
      </div>
    {/if}

    {#if available}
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
              <Label for="billing-status">{t('admin.filter.status')}</Label>
              <Input
                id="billing-status"
                bind:value={statusInput}
                type="text"
                name="status"
                placeholder={t('admin.filter.statusPlaceholder')}
                autocomplete="off"
              />
            </div>

            <div class="grid gap-2 sm:w-52">
              <Label for="billing-provider">{t('admin.filter.provider')}</Label>
              <Select
                id="billing-provider"
                bind:value={providerFilter}
                name="provider"
                options={providerOptions}
                ariaLabel={t('admin.filter.provider')}
              />
            </div>

            <div class="flex flex-wrap items-center gap-2">
              <Button type="submit">
                <Search class="size-4" aria-hidden="true" />
                {t('common.search')}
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
            <CardTitle as="h2">{t('admin.billing.subscriptions')}</CardTitle>
            <CardDescription class="tabular-nums">
              {t('admin.billing.subscriptionsDescription', {
                total: formatNumber(subscriptionsPagination.total),
              })}
            </CardDescription>
          </div>
          {#if appliedProviderFilter}
            <Badge variant="secondary">
              <CreditCard class="size-3.5 shrink-0" aria-hidden="true" />
              {providerLabel(appliedProviderFilter)}
            </Badge>
          {/if}
        </CardHeader>

        <CardContent class="grid gap-4">
          {#if subscriptions.length === 0}
            <div
              class="flex flex-col items-center gap-2 rounded-lg border border-dashed border-border px-6 py-10 text-center"
            >
              <CreditCard class="size-6 text-muted-foreground" aria-hidden="true" />
              <p class="text-sm font-medium">{t('admin.billing.emptySubscriptions')}</p>
              <p class="text-sm text-muted-foreground">{t('admin.billing.emptyHint')}</p>
            </div>
          {:else}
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
                    <span class="block text-end">{t('admin.billing.amount')}</span>
                  </th>
                  <th scope="col">{t('admin.billing.interval')}</th>
                  <th scope="col">{t('admin.billing.paymentMethod')}</th>
                  <th scope="col">{t('admin.billing.periodEnd')}</th>
                  <th scope="col">{t('admin.billing.cancelAtEnd')}</th>
                  <th scope="col">{t('admin.billing.createdAt')}</th>
                </tr>
              </thead>
              <tbody>
                {#each subscriptions as subscription (subscription.id)}
                  <tr>
                    <td>
                      <code class="font-mono text-xs">{subscription.providerSubscriptionId}</code>
                    </td>
                    <td>
                      <code class="break-all font-mono text-xs">{subscription.accountId}</code>
                    </td>
                    <td>{providerLabel(subscription.provider)}</td>
                    <td>
                      <Badge
                        variant={subscription.environment === 'live' ? 'secondary' : 'outline'}
                      >
                        {environmentLabel(subscription.environment)}
                      </Badge>
                    </td>
                    <td>
                      {#if subscription.planKey}
                        <code class="font-mono text-xs">
                          {subscription.planKey}
                        </code>
                      {:else}
                        <span class="text-muted-foreground">{t('admin.dash')}</span>
                      {/if}
                    </td>
                    <td>
                      <Badge variant={statusVariant(subscription.status)}>
                        {statusLabel(subscription.status)}
                      </Badge>
                    </td>
                    <td class="whitespace-nowrap text-end tabular-nums">
                      {money(subscription.amountMinor, subscription.currency)}
                    </td>
                    <td>{intervalLabel(subscription.billingInterval)}</td>
                    <td>{paymentMethodLabel(subscription.paymentMethodKind)}</td>
                    <td class="whitespace-nowrap tabular-nums">
                      {formatDate(subscription.currentPeriodEnd) || t('admin.dash')}
                    </td>
                    <td>
                      {subscription.cancelAtPeriodEnd
                        ? t('admin.billing.cancelsYes')
                        : t('admin.billing.cancelsNo')}
                    </td>
                    <td class="whitespace-nowrap tabular-nums">
                      {formatDate(subscription.createdAt) || t('admin.dash')}
                    </td>
                  </tr>
                {/each}
              </tbody>
            </Table>
          {/if}

          {#if subscriptionsPagination.total > 0}
            <nav
              class="flex flex-wrap items-center justify-between gap-3"
              aria-label={t('admin.pagination.label')}
            >
              <p class="text-sm text-muted-foreground tabular-nums">
                {t('admin.pagination.range', {
                  from: formatNumber(rangeStart(subscriptionsPagination)),
                  to: formatNumber(rangeEnd(subscriptionsPagination)),
                  total: formatNumber(subscriptionsPagination.total),
                })}
              </p>
              <div class="flex items-center gap-2">
                <Button
                  variant="outline"
                  size="sm"
                  disabled={!hasPrev}
                  aria-label={t('admin.pagination.previous')}
                  onclick={() => goToPage(currentPage - 1)}
                >
                  <ChevronLeft class="size-4" aria-hidden="true" />
                  {t('common.previous')}
                </Button>
                <span class="text-sm text-muted-foreground tabular-nums">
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
                  onclick={() => goToPage(currentPage + 1)}
                >
                  {t('common.next')}
                  <ChevronRight class="size-4" aria-hidden="true" />
                </Button>
              </div>
            </nav>
          {/if}
        </CardContent>
      </Card>

      <Card>
        <CardHeader class="flex flex-col gap-3 sm:flex-row sm:items-start sm:justify-between">
          <div class="grid gap-1.5">
            <CardTitle as="h2">{t('admin.billing.payments')}</CardTitle>
            <CardDescription class="tabular-nums">
              {t('admin.billing.paymentsDescription', {
                total: formatNumber(paymentsPagination.total),
              })}
            </CardDescription>
          </div>
          {#if appliedStatusFilter}
            <Badge variant="secondary">{appliedStatusFilter}</Badge>
          {/if}
        </CardHeader>

        <CardContent class="grid gap-4">
          {#if payments.length === 0}
            <div
              class="flex flex-col items-center gap-2 rounded-lg border border-dashed border-border px-6 py-10 text-center"
            >
              <ReceiptText class="size-6 text-muted-foreground" aria-hidden="true" />
              <p class="text-sm font-medium">{t('admin.billing.emptyPayments')}</p>
              <p class="text-sm text-muted-foreground">{t('admin.billing.emptyHint')}</p>
            </div>
          {:else}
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
                    <span class="block text-end">{t('admin.billing.amount')}</span>
                  </th>
                  <th scope="col">
                    <span class="block text-end">{t('admin.billing.refunded')}</span>
                  </th>
                  <th scope="col">{t('admin.billing.paidAt')}</th>
                  <th scope="col">{t('admin.billing.createdAt')}</th>
                </tr>
              </thead>
              <tbody>
                {#each payments as payment (payment.id)}
                  <tr>
                    <td>
                      <code class="font-mono text-xs">{payment.providerPaymentId}</code>
                    </td>
                    <td>
                      <code class="break-all font-mono text-xs">{payment.accountId}</code>
                    </td>
                    <td>{providerLabel(payment.provider)}</td>
                    <td>
                      <Badge variant={payment.environment === 'live' ? 'secondary' : 'outline'}>
                        {environmentLabel(payment.environment)}
                      </Badge>
                    </td>
                    <td>{paymentKindLabel(payment.kind)}</td>
                    <td>
                      <Badge variant={statusVariant(payment.status)}>
                        {statusLabel(payment.status)}
                      </Badge>
                    </td>
                    <td class="whitespace-nowrap text-end tabular-nums">
                      {money(payment.amountMinor, payment.currency)}
                    </td>
                    <td class="whitespace-nowrap text-end tabular-nums">
                      {money(payment.refundedMinor, payment.currency)}
                    </td>
                    <td class="whitespace-nowrap tabular-nums">
                      {formatDate(payment.paidAt) || t('admin.dash')}
                    </td>
                    <td class="whitespace-nowrap tabular-nums">
                      {formatDate(payment.createdAt) || t('admin.dash')}
                    </td>
                  </tr>
                {/each}
              </tbody>
            </Table>
          {/if}

          {#if paymentsPagination.total > 0}
            <nav
              class="flex flex-wrap items-center justify-between gap-3"
              aria-label={t('admin.pagination.label')}
            >
              <p class="text-sm text-muted-foreground tabular-nums">
                {t('admin.pagination.range', {
                  from: formatNumber(rangeStart(paymentsPagination)),
                  to: formatNumber(rangeEnd(paymentsPagination)),
                  total: formatNumber(paymentsPagination.total),
                })}
              </p>
              <div class="flex items-center gap-2">
                <Button
                  variant="outline"
                  size="sm"
                  disabled={!hasPrev}
                  aria-label={t('admin.pagination.previous')}
                  onclick={() => goToPage(currentPage - 1)}
                >
                  <ChevronLeft class="size-4" aria-hidden="true" />
                  {t('common.previous')}
                </Button>
                <span class="text-sm text-muted-foreground tabular-nums">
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
                  onclick={() => goToPage(currentPage + 1)}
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

    <Dialog
      bind:open={noteOpen}
      title={t('admin.billing.noteTitle')}
      description={t('admin.billing.noteDescription')}
    >
      <form
        class="grid gap-4"
        novalidate
        onsubmit={(event) => {
          event.preventDefault();
          submitNote();
        }}
      >
        <div class="grid gap-2">
          <Label for="billing-note-account">{t('admin.billing.noteAccountId')}</Label>
          <Input
            id="billing-note-account"
            bind:value={noteForm.accountId}
            type="text"
            name="accountId"
            class="font-mono"
            placeholder={t('admin.billing.noteAccountIdPlaceholder')}
            autocomplete="off"
            spellcheck="false"
            required
          />
        </div>
        <div class="grid gap-2">
          <Label for="billing-note-subject">{t('admin.billing.noteSubject')}</Label>
          <Input
            id="billing-note-subject"
            bind:value={noteForm.subject}
            type="text"
            name="subject"
            placeholder={t('admin.billing.noteSubjectPlaceholder')}
            required
          />
        </div>
        <div class="grid gap-2">
          <Label for="billing-note-note">{t('admin.billing.noteNote')}</Label>
          <textarea
            id="billing-note-note"
            bind:value={noteForm.note}
            name="note"
            rows="4"
            required
            placeholder={t('admin.billing.notePlaceholder')}
            class="flex min-h-24 w-full rounded-md border border-input bg-background px-3 py-2 text-base text-foreground shadow-sm transition-colors placeholder:text-muted-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background disabled:cursor-not-allowed disabled:opacity-50 md:text-sm"
          ></textarea>
        </div>
        {#if noteError}
          <p class="text-sm font-medium text-destructive" role="alert">
            {noteError}
          </p>
        {/if}
      </form>
      {#snippet footer()}
        <Button variant="outline" onclick={() => (noteOpen = false)}>{t('common.cancel')}</Button>
        <Button disabled={noteForm.processing} onclick={submitNote}>
          {noteForm.processing ? t('admin.working') : t('admin.billing.noteSubmit')}
        </Button>
      {/snippet}
    </Dialog>
  </div>
</AppLayout>
