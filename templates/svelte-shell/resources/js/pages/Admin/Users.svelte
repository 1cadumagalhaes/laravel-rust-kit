<script lang="ts">
  import { untrack } from 'svelte';
  import { Link, router } from '@inertiajs/svelte';
  import {
    CheckCircle2,
    ChevronLeft,
    ChevronRight,
    Search,
    ShieldBan,
    ShieldCheck,
    Users,
  } from '@lucide/svelte';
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
  import Switch from '@/components/ui/Switch.svelte';
  import Table from '@/components/ui/Table.svelte';
  import { useI18n } from '@/lib/i18n.svelte';
  import type { AdminUserDto, AdminUsersPageProps } from '@/types/admin';

  let {
    users,
    pagination,
    search: appliedSearch,
    adminOnly: appliedAdminOnly,
  }: AdminUsersPageProps = $props();
  const i18n = useI18n();
  const t = i18n.t;
  const formatDate = i18n.formatDate;
  const formatNumber = i18n.formatNumber;

  let search = $state<string>(untrack(() => appliedSearch ?? ''));
  let adminOnly = $state<boolean>(untrack(() => appliedAdminOnly));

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
    if (appliedAdminOnly) {
      query.adminOnly = 'true';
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
    if (adminOnly) {
      query.adminOnly = 'true';
    }
    router.get('/admin/users', query, { preserveScroll: true, preserveState: true });
  }

  function resetFilters(): void {
    search = '';
    adminOnly = false;
    router.get('/admin/users', {}, { preserveScroll: true, preserveState: true });
  }

  function goToPage(page: number): void {
    if (page < 1 || page > pagination.totalPages) {
      return;
    }
    router.get('/admin/users', appliedQuery(page), { preserveScroll: true, preserveState: true });
  }

  function userHref(user: AdminUserDto): string {
    return `/admin/users/${encodeURIComponent(user.id)}`;
  }
</script>

<svelte:head>
  <title>{t('admin.users.title')}</title>
</svelte:head>

<AppLayout>
  <div class="flex flex-col gap-6">
    <header class="grid gap-1">
      <h1 class="text-2xl font-semibold tracking-tight">{t('admin.users.title')}</h1>
      <p class="text-sm text-muted-foreground">{t('admin.users.description')}</p>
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
            <Label for="users-search">{t('admin.users.search')}</Label>
            <Input
              id="users-search"
              bind:value={search}
              type="search"
              name="search"
              placeholder={t('admin.users.searchPlaceholder')}
              autocomplete="off"
            />
          </div>

          <div class="flex items-center gap-3 pb-1">
            <Switch id="users-admin-only" bind:checked={adminOnly} />
            <Label for="users-admin-only">{t('admin.users.adminOnly')}</Label>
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
          <CardTitle as="h2">{t('admin.users.caption')}</CardTitle>
          <CardDescription class="tabular-nums">
            {t('admin.pagination.total', { total: formatNumber(pagination.total) })}
          </CardDescription>
        </div>
        {#if appliedAdminOnly}
          <Badge variant="secondary">
            <ShieldCheck class="size-3.5 shrink-0" aria-hidden="true" />
            {t('admin.users.adminOnlyBadge')}
          </Badge>
        {/if}
      </CardHeader>

      <CardContent class="grid gap-4">
        {#if users.length === 0}
          <div
            class="flex flex-col items-center gap-2 rounded-lg border border-dashed border-border px-6 py-10 text-center"
          >
            <Users class="size-6 text-muted-foreground" aria-hidden="true" />
            <p class="text-sm font-medium">{t('admin.users.empty')}</p>
            <p class="text-sm text-muted-foreground">{t('admin.users.emptyHint')}</p>
          </div>
        {:else}
          <Table caption={t('admin.users.caption')}>
            <thead>
              <tr>
                <th scope="col">{t('admin.users.name')}</th>
                <th scope="col">{t('admin.users.email')}</th>
                <th scope="col">{t('admin.users.platformAdmin')}</th>
                <th scope="col">
                  <span class="block text-end">{t('admin.users.accounts')}</span>
                </th>
                <th scope="col">{t('admin.users.createdAt')}</th>
                <th scope="col"><span class="sr-only">{t('common.actions')}</span></th>
              </tr>
            </thead>
            <tbody>
              {#each users as user (user.id)}
                <tr>
                  <td>
                    <div class="flex flex-wrap items-center gap-2">
                      <Link
                        href={userHref(user)}
                        class="font-medium text-primary underline-offset-4 hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
                      >
                        {user.name}
                      </Link>
                      {#if user.anonymizedAt}
                        <Badge variant="outline">
                          <ShieldBan class="size-3.5 shrink-0" aria-hidden="true" />
                          {t('admin.users.anonymized')}
                        </Badge>
                      {/if}
                    </div>
                  </td>
                  <td>
                    <div class="flex flex-wrap items-center gap-2">
                      <span class="break-all text-muted-foreground">{user.email}</span>
                      {#if user.emailVerifiedAt}
                        <span class="inline-flex" title={formatDate(user.emailVerifiedAt)}>
                          <Badge variant="success">
                            <CheckCircle2 class="size-3.5 shrink-0" aria-hidden="true" />
                            {t('admin.users.verified')}
                          </Badge>
                        </span>
                      {/if}
                    </div>
                  </td>
                  <td>
                    {#if user.isPlatformAdmin}
                      <Badge variant="secondary">
                        <ShieldCheck class="size-3.5 shrink-0" aria-hidden="true" />
                        {t('admin.users.platformAdmin')}
                      </Badge>
                    {:else}
                      <span class="text-muted-foreground">{t('admin.dash')}</span>
                    {/if}
                  </td>
                  <td class="text-end tabular-nums">{formatNumber(user.accountCount)}</td>
                  <td class="whitespace-nowrap tabular-nums">
                    {formatDate(user.createdAt) || t('admin.dash')}
                  </td>
                  <td class="text-end">
                    <Link
                      href={userHref(user)}
                      class="inline-flex min-h-10 items-center justify-center gap-2 whitespace-nowrap rounded-md border border-input bg-background px-3 py-1.5 text-sm font-medium text-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
                    >
                      {t('admin.actions.view')}
                      <span class="sr-only">{user.name}</span>
                    </Link>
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
