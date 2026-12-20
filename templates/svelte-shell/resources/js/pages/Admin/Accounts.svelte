<script lang="ts">
  import { untrack } from 'svelte';
  import { router } from '@inertiajs/svelte';
  import { Building2, ChevronLeft, ChevronRight, Search } from '@lucide/svelte';
  import AppLayout from '@/layouts/AppLayout.svelte';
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
  import type { AdminAccountsPageProps } from '@/types/admin';

  const ALL_KINDS = '__all__';

  let {
    accounts,
    pagination,
    search: appliedSearch,
    kind: appliedKind,
  }: AdminAccountsPageProps = $props();
  const i18n = useI18n();
  const t = i18n.t;
  const formatDate = i18n.formatDate;
  const formatNumber = i18n.formatNumber;

  let search = $state<string>(untrack(() => appliedSearch ?? ''));
  let kindFilter = $state<string>(untrack(() => appliedKind ?? ALL_KINDS));

  const kindOptions = $derived<SelectOption[]>([
    { value: ALL_KINDS, label: t('admin.filter.allKinds') },
    { value: 'personal', label: t('admin.kind.personal') },
    { value: 'organization', label: t('admin.kind.organization') },
  ]);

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
    if (appliedKind !== null && appliedKind !== '') {
      query.kind = appliedKind;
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
    if (kindFilter !== ALL_KINDS) {
      query.kind = kindFilter;
    }
    router.get('/admin/accounts', query, { preserveScroll: true, preserveState: true });
  }

  function resetFilters(): void {
    search = '';
    kindFilter = ALL_KINDS;
    router.get('/admin/accounts', {}, { preserveScroll: true, preserveState: true });
  }

  function goToPage(page: number): void {
    if (page < 1 || page > pagination.totalPages) {
      return;
    }
    router.get('/admin/accounts', appliedQuery(page), {
      preserveScroll: true,
      preserveState: true,
    });
  }

  function kindLabel(kind: string): string {
    if (kind === 'personal' || kind === 'organization') {
      return t(`admin.kind.${kind}`);
    }
    return kind;
  }

  function kindVariant(kind: string): 'secondary' | 'outline' {
    return kind === 'organization' ? 'secondary' : 'outline';
  }
</script>

<svelte:head>
  <title>{t('admin.accounts.title')}</title>
</svelte:head>

<AppLayout>
  <div class="flex flex-col gap-6">
    <header class="grid gap-1">
      <h1 class="text-2xl font-semibold tracking-tight">{t('admin.accounts.title')}</h1>
      <p class="text-sm text-muted-foreground">{t('admin.accounts.description')}</p>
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
            applyFilters();
          }}
        >
          <div class="grid min-w-0 flex-1 gap-2 sm:min-w-64">
            <Label for="accounts-search">{t('admin.accounts.search')}</Label>
            <Input
              id="accounts-search"
              bind:value={search}
              type="search"
              name="search"
              placeholder={t('admin.accounts.searchPlaceholder')}
              autocomplete="off"
            />
          </div>

          <div class="grid gap-2 sm:w-52">
            <Label for="accounts-kind">{t('admin.accounts.kind')}</Label>
            <Select
              id="accounts-kind"
              bind:value={kindFilter}
              name="kind"
              options={kindOptions}
              ariaLabel={t('admin.accounts.kind')}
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
          <CardTitle as="h2">{t('admin.accounts.caption')}</CardTitle>
          <CardDescription class="tabular-nums">
            {t('admin.pagination.total', { total: formatNumber(pagination.total) })}
          </CardDescription>
        </div>
        {#if appliedKind}
          <Badge variant="secondary">
            <Building2 class="size-3.5 shrink-0" aria-hidden="true" />
            {kindLabel(appliedKind)}
          </Badge>
        {/if}
      </CardHeader>

      <CardContent class="grid gap-4">
        {#if accounts.length === 0}
          <div
            class="flex flex-col items-center gap-2 rounded-lg border border-dashed border-border px-6 py-10 text-center"
          >
            <Building2 class="size-6 text-muted-foreground" aria-hidden="true" />
            <p class="text-sm font-medium">{t('admin.accounts.empty')}</p>
            <p class="text-sm text-muted-foreground">{t('admin.accounts.emptyHint')}</p>
          </div>
        {:else}
          <Table caption={t('admin.accounts.caption')}>
            <thead>
              <tr>
                <th scope="col">{t('admin.accounts.name')}</th>
                <th scope="col">{t('admin.accounts.slug')}</th>
                <th scope="col">{t('admin.accounts.kind')}</th>
                <th scope="col">{t('admin.accounts.owner')}</th>
                <th scope="col">
                  <span class="block text-end">{t('admin.accounts.members')}</span>
                </th>
                <th scope="col">{t('admin.accounts.createdAt')}</th>
              </tr>
            </thead>
            <tbody>
              {#each accounts as account (account.id)}
                <tr>
                  <td class="font-medium">{account.name}</td>
                  <td>
                    <code class="font-mono text-xs">{account.slug}</code>
                  </td>
                  <td>
                    <Badge variant={kindVariant(account.kind)}>{kindLabel(account.kind)}</Badge>
                  </td>
                  <td>
                    {#if account.ownerEmail}
                      <span class="break-all text-muted-foreground">
                        {account.ownerEmail}
                      </span>
                    {:else}
                      <span class="text-muted-foreground">{t('admin.dash')}</span>
                    {/if}
                  </td>
                  <td class="text-end tabular-nums">{formatNumber(account.memberCount)}</td>
                  <td class="whitespace-nowrap tabular-nums">
                    {formatDate(account.createdAt) || t('admin.dash')}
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
  </div>
</AppLayout>
