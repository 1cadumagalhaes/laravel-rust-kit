<script lang="ts">
  import { untrack } from 'svelte';
  import { router } from '@inertiajs/svelte';
  import { Braces, ChevronLeft, ChevronRight, ScrollText, Search } from '@lucide/svelte';
  import AppLayout from '@/layouts/AppLayout.svelte';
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
  import { useI18n } from '@/lib/i18n.svelte';
  import type { AdminAuditPageProps, AuditEventDto } from '@/types/admin';

  const UUID_PATTERN = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i;

  let { events, pagination, filters }: AdminAuditPageProps = $props();
  const i18n = useI18n();
  const t = i18n.t;
  const formatDate = i18n.formatDate;
  const formatNumber = i18n.formatNumber;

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

  let action = $state<string>(untrack(() => filters.action ?? ''));
  let actorId = $state<string>(untrack(() => filters.actorId ?? ''));
  let accountId = $state<string>(untrack(() => filters.accountId ?? ''));
  let from = $state<string>(untrack(() => toDatetimeLocal(filters.from)));
  let to = $state<string>(untrack(() => toDatetimeLocal(filters.to)));
  let filterError = $state('');

  let metadataOpen = $state(false);
  let metadataEvent = $state<AuditEventDto | null>(null);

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
    filterError = '';
    const actionValue = action.trim();
    const actor = actorId.trim();
    const account = accountId.trim();
    if ((actor !== '' && !isUuid(actor)) || (account !== '' && !isUuid(account))) {
      filterError = t('admin.filter.invalidUuid');
      return;
    }
    const fromRaw = from.trim();
    const toRaw = to.trim();
    const fromIso = toIso(fromRaw);
    const toIsoValue = toIso(toRaw);
    if ((fromRaw !== '' && fromIso === null) || (toRaw !== '' && toIsoValue === null)) {
      filterError = t('admin.filter.invalidRange');
      return;
    }
    if (fromIso !== null && toIsoValue !== null && Date.parse(fromIso) > Date.parse(toIsoValue)) {
      filterError = t('admin.filter.invalidRange');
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
    if (filters.targetType) {
      query.targetType = filters.targetType;
    }
    if (filters.targetId) {
      query.targetId = filters.targetId;
    }
    router.get('/admin/audit', query, { preserveScroll: true, preserveState: true });
  }

  function resetFilters(): void {
    action = '';
    actorId = '';
    accountId = '';
    from = '';
    to = '';
    filterError = '';
    router.get('/admin/audit', {}, { preserveScroll: true, preserveState: true });
  }

  function goToPage(page: number): void {
    if (page < 1 || page > pagination.totalPages) {
      return;
    }
    router.get('/admin/audit', appliedQuery(page), { preserveScroll: true, preserveState: true });
  }

  function openMetadata(event: AuditEventDto): void {
    metadataEvent = event;
    metadataOpen = true;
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

<svelte:head>
  <title>{t('admin.audit.title')}</title>
</svelte:head>

<AppLayout>
  <div class="flex flex-col gap-6">
    <header class="grid gap-1">
      <h1 class="text-2xl font-semibold tracking-tight">{t('admin.audit.title')}</h1>
      <p class="text-sm text-muted-foreground">{t('admin.audit.description')}</p>
    </header>

    <Card>
      <CardHeader>
        <CardTitle as="h2">{t('admin.filter.heading')}</CardTitle>
      </CardHeader>
      <CardContent class="grid gap-3">
        <form
          class="grid gap-4"
          novalidate
          onsubmit={(event) => {
            event.preventDefault();
            applyFilters();
          }}
        >
          <div class="grid gap-4 sm:grid-cols-2 lg:grid-cols-4">
            <div class="grid gap-2 sm:col-span-2">
              <Label for="audit-action">{t('admin.filter.action')}</Label>
              <Input
                id="audit-action"
                bind:value={action}
                type="text"
                name="action"
                class="font-mono"
                placeholder={t('admin.filter.actionPlaceholder')}
                autocomplete="off"
                spellcheck="false"
              />
            </div>
            <div class="grid gap-2">
              <Label for="audit-actor">{t('admin.filter.actorId')}</Label>
              <Input
                id="audit-actor"
                bind:value={actorId}
                type="text"
                name="actorId"
                class="font-mono"
                placeholder={t('admin.filter.uuidPlaceholder')}
                autocomplete="off"
                spellcheck="false"
              />
            </div>
            <div class="grid gap-2">
              <Label for="audit-account">{t('admin.filter.accountId')}</Label>
              <Input
                id="audit-account"
                bind:value={accountId}
                type="text"
                name="accountId"
                class="font-mono"
                placeholder={t('admin.filter.uuidPlaceholder')}
                autocomplete="off"
                spellcheck="false"
              />
            </div>
            <div class="grid gap-2">
              <Label for="audit-from">{t('admin.filter.from')}</Label>
              <Input id="audit-from" bind:value={from} type="datetime-local" name="from" />
            </div>
            <div class="grid gap-2">
              <Label for="audit-to">{t('admin.filter.to')}</Label>
              <Input id="audit-to" bind:value={to} type="datetime-local" name="to" />
            </div>
          </div>

          {#if filterError}
            <p class="text-sm font-medium text-destructive" role="alert">
              {filterError}
            </p>
          {/if}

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
          <CardTitle as="h2">{t('admin.audit.caption')}</CardTitle>
          <CardDescription class="tabular-nums">
            {t('admin.pagination.total', { total: formatNumber(pagination.total) })}
          </CardDescription>
        </div>
      </CardHeader>

      <CardContent class="grid gap-4">
        {#if events.length === 0}
          <div
            class="flex flex-col items-center gap-2 rounded-lg border border-dashed border-border px-6 py-10 text-center"
          >
            <ScrollText class="size-6 text-muted-foreground" aria-hidden="true" />
            <p class="text-sm font-medium">{t('admin.audit.empty')}</p>
          </div>
        {:else}
          <Table caption={t('admin.audit.caption')}>
            <thead>
              <tr>
                <th scope="col">{t('admin.audit.occurredAt')}</th>
                <th scope="col">{t('admin.audit.action')}</th>
                <th scope="col">{t('admin.audit.actor')}</th>
                <th scope="col">{t('admin.audit.account')}</th>
                <th scope="col">{t('admin.audit.target')}</th>
                <th scope="col"><span class="sr-only">{t('admin.audit.metadata')}</span></th>
              </tr>
            </thead>
            <tbody>
              {#each events as event (event.id)}
                <tr>
                  <td class="whitespace-nowrap tabular-nums">
                    {formatDate(event.occurredAt) || t('admin.dash')}
                  </td>
                  <td>
                    <code class="break-all font-mono text-xs">{event.action}</code>
                  </td>
                  <td>
                    {#if event.actorId}
                      <code class="break-all font-mono text-xs">
                        {event.actorId}
                      </code>
                    {:else}
                      <span class="text-muted-foreground">{t('admin.dash')}</span>
                    {/if}
                  </td>
                  <td>
                    {#if event.accountId}
                      <code class="break-all font-mono text-xs">
                        {event.accountId}
                      </code>
                    {:else}
                      <span class="text-muted-foreground">{t('admin.dash')}</span>
                    {/if}
                  </td>
                  <td>
                    {#if event.targetType || event.targetId}
                      <span class="flex flex-col gap-0.5">
                        {#if event.targetType}
                          <span class="text-xs text-muted-foreground">
                            {event.targetType}
                          </span>
                        {/if}
                        {#if event.targetId}
                          <code class="break-all font-mono text-xs">
                            {event.targetId}
                          </code>
                        {/if}
                      </span>
                    {:else}
                      <span class="text-muted-foreground">{t('admin.dash')}</span>
                    {/if}
                  </td>
                  <td class="text-end">
                    <Button variant="outline" size="sm" onclick={() => openMetadata(event)}>
                      <Braces class="size-4" aria-hidden="true" />
                      {t('admin.audit.viewMetadata')}
                      <span class="sr-only">{event.action}</span>
                    </Button>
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

    <Dialog bind:open={metadataOpen} title={t('admin.audit.metadataTitle')}>
      <div class="grid gap-3">
        <p class="text-sm text-muted-foreground">
          {t('admin.audit.metadataDescription', {
            action: metadataEvent?.action ?? '',
          })}
        </p>
        {#if metadataEvent && hasMetadata(metadataEvent)}
          <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
          <pre
            class="max-h-96 overflow-auto whitespace-pre-wrap break-words rounded-md border border-border bg-muted p-3 font-mono text-xs"
            tabindex="0"
            aria-label={t('admin.audit.metadataCaption')}
          >{prettyMetadata(metadataEvent)}</pre>
        {:else}
          <p class="text-sm text-muted-foreground">
            {t('admin.audit.metadataEmpty')}
          </p>
        {/if}
      </div>
      {#snippet footer()}
        <Button variant="outline" onclick={() => (metadataOpen = false)}>{t('admin.close')}</Button>
      {/snippet}
    </Dialog>
  </div>
</AppLayout>
