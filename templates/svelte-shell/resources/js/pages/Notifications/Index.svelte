<script lang="ts">
  import { onDestroy } from 'svelte';
  import { Link, router } from '@inertiajs/svelte';
  import {
    Bell,
    Check,
    CheckCheck,
    ChevronRight,
    Clock,
    ExternalLink,
    Loader2,
    Send,
    SlidersHorizontal,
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
  import Label from '@/components/ui/Label.svelte';
  import Select from '@/components/ui/Select.svelte';
  import Tabs from '@/components/ui/Tabs.svelte';
  import type { SelectOption, TabItem } from '@/components/ui';
  import { useI18n } from '@/lib/i18n.svelte';
  import {
    emitNotificationUpdated,
    scheduleTestNotification,
    triggerTestNotification,
    useShell,
  } from '@/lib/shell.svelte';
  import { cn } from '@/lib/utils';
  import type { NotificationsIndexPageProps } from '@/types/notifications';

  let { notifications, meta, categories, canManage }: NotificationsIndexPageProps = $props();

  const i18n = useI18n();
  const t = i18n.t;
  const formatDate = i18n.formatDate;
  const shell = useShell();

  let simCategory = $state('system');
  let simKind = $state('info');
  let simSending = $state(false);
  let simScheduled = $state(false);
  let simScheduledTimer: number | null = null;
  let simFeedback = $state<{ type: 'success' | 'error'; message: string } | null>(null);

  const simCategoryOptions = $derived<SelectOption[]>([
    { value: 'system', label: t('notifications.simulator.category.system') },
    { value: 'billing', label: t('notifications.simulator.category.billing') },
    { value: 'security', label: t('notifications.simulator.category.security') },
    { value: 'team', label: t('notifications.simulator.category.team') },
  ]);

  const simKindOptions = $derived<SelectOption[]>([
    { value: 'info', label: t('notifications.simulator.kind.info') },
    { value: 'success', label: t('notifications.simulator.kind.success') },
    { value: 'warning', label: t('notifications.simulator.kind.warning') },
    { value: 'billing', label: t('notifications.simulator.kind.billing') },
  ]);

  /**
   * The scheduled toast is still created by the module-level timer; only the UI
   * hint needs to expire, otherwise it would stay on screen forever.
   */
  function clearScheduledHint(): void {
    if (simScheduledTimer !== null && typeof window !== 'undefined') {
      window.clearTimeout(simScheduledTimer);
    }
    simScheduledTimer = null;
    simScheduled = false;
  }

  function scheduleHintClear(): void {
    if (typeof window === 'undefined') {
      return;
    }
    if (simScheduledTimer !== null) {
      window.clearTimeout(simScheduledTimer);
    }
    simScheduledTimer = window.setTimeout(() => {
      simScheduledTimer = null;
      simScheduled = false;
    }, 3500);
  }

  onDestroy(clearScheduledHint);

  async function sendTestNow(): Promise<void> {
    if (simSending) {
      return;
    }
    simSending = true;
    simFeedback = null;
    clearScheduledHint();
    try {
      await triggerTestNotification({ category: simCategory, kind: simKind });
      simFeedback = { type: 'success', message: t('notifications.simulator.sentSuccess') };
      applyFilters();
    } catch {
      simFeedback = { type: 'error', message: t('notifications.simulator.sendError') };
    } finally {
      simSending = false;
    }
  }

  function sendTestDelayed(): void {
    simFeedback = null;
    scheduleTestNotification({ category: simCategory, kind: simKind }, 3000);
    simScheduled = true;
    scheduleHintClear();
  }

  const ALL_CATEGORIES = '__all__';

  function readInitialQuery(): { tab: string; category: string } {
    if (typeof window === 'undefined') {
      return { tab: 'all', category: ALL_CATEGORIES };
    }
    const params = new URLSearchParams(window.location.search);
    const unreadOnly = params.get('unread_only') ?? params.get('unreadOnly');
    const category = params.get('category');
    return {
      tab: unreadOnly === '1' || unreadOnly === 'true' ? 'unread' : 'all',
      category: category && category.trim() !== '' ? category : ALL_CATEGORIES,
    };
  }

  const initial = readInitialQuery();
  let activeTab = $state(initial.tab);
  let selectedCategory = $state(initial.category);
  let pendingId = $state<string | null>(null);
  let markingAll = $state(false);
  let actionError = $state<string | null>(null);

  const filterTabs = $derived<TabItem[]>([
    { value: 'all', label: t('notifications.filters.all') },
    {
      value: 'unread',
      label: t('notifications.filters.unreadWithCount', { count: meta.unreadCount }),
    },
  ]);

  const categoryOptions = $derived<SelectOption[]>([
    { value: ALL_CATEGORIES, label: t('notifications.filters.allCategories') },
    ...categories.map((category) => ({
      value: category.key,
      label: category.label,
    })),
  ]);

  const categoryLabelByKey = $derived<Record<string, string>>(
    Object.fromEntries(categories.map((category) => [category.key, category.label])),
  );

  function buildQuery(extra?: { cursor?: string | null }): Record<string, string> {
    const query: Record<string, string> = {};
    if (activeTab === 'unread') {
      query.unread_only = 'true';
    }
    if (selectedCategory !== ALL_CATEGORIES) {
      query.category = selectedCategory;
    }
    if (extra?.cursor) {
      query.cursor = extra.cursor;
    }
    return query;
  }

  function applyFilters(cursor?: string | null): void {
    actionError = null;
    router.get('/notifications', buildQuery({ cursor }), {
      preserveState: true,
      preserveScroll: true,
    });
  }

  function onTabChange(value: string): void {
    if (value !== 'all' && value !== 'unread') {
      return;
    }
    activeTab = value;
    applyFilters(null);
  }

  function onCategoryChange(value: string): void {
    if (!value) {
      return;
    }
    selectedCategory = value;
    applyFilters(null);
  }

  function markAsRead(id: string): void {
    if (!canManage) {
      return;
    }
    actionError = null;
    pendingId = id;
    router.post(
      `/notifications/${encodeURIComponent(id)}/read`,
      {},
      {
        preserveScroll: true,
        onSuccess: () => {
          emitNotificationUpdated();
          applyFilters();
        },
        onError: () => {
          actionError = t('notifications.errors.markRead');
        },
        onFinish: () => {
          pendingId = null;
        },
      },
    );
  }

  function markAllRead(): void {
    if (!canManage || meta.unreadCount === 0) {
      return;
    }
    actionError = null;
    markingAll = true;
    const payload = selectedCategory !== ALL_CATEGORIES ? { category: selectedCategory } : {};
    router.post('/notifications/read-all', payload, {
      preserveScroll: true,
      onSuccess: () => {
        emitNotificationUpdated();
        applyFilters();
      },
      onError: () => {
        actionError = t('notifications.errors.markAllRead');
      },
      onFinish: () => {
        markingAll = false;
      },
    });
  }

  function safeActionUrl(raw: string | null): string | null {
    if (!raw) {
      return null;
    }
    const trimmed = raw.trim();
    if (trimmed === '' || trimmed.includes('\\') || trimmed.startsWith('//')) {
      return null;
    }
    try {
      const origin = typeof window !== 'undefined' ? window.location.origin : 'http://localhost';
      const parsed = new URL(trimmed, origin);
      if (parsed.protocol !== 'http:' && parsed.protocol !== 'https:') {
        return null;
      }
      if (trimmed.startsWith('/')) {
        return parsed.origin === origin
          ? `${parsed.pathname}${parsed.search}${parsed.hash}`
          : null;
      }
      if (parsed.origin === origin && !/^[a-zA-Z][a-zA-Z0-9+.-]*:/.test(trimmed)) {
        return `${parsed.pathname}${parsed.search}${parsed.hash}`;
      }
      return parsed.toString();
    } catch {
      return null;
    }
  }

  function isExternalUrl(url: string): boolean {
    return url.startsWith('http://') || url.startsWith('https://');
  }
</script>

{#snippet actionLink(url: string | null)}
  {#if url}
    {#if isExternalUrl(url)}
      <a
        href={url}
        target="_blank"
        rel="noopener noreferrer"
        class="inline-flex items-center gap-1 font-medium text-primary underline-offset-4 hover:underline"
      >
        {t('notifications.actions.openLink')}
        <ExternalLink class="size-3.5" aria-hidden="true" />
      </a>
    {:else}
      <Link
        href={url}
        class="inline-flex items-center gap-1 font-medium text-primary underline-offset-4 hover:underline"
      >
        {t('notifications.actions.openLink')}
        <ChevronRight class="size-3.5" aria-hidden="true" />
      </Link>
    {/if}
  {/if}
{/snippet}

<svelte:head>
  <title>{t('notifications.title')}</title>
</svelte:head>

<AppLayout>
  <div class="flex flex-col gap-6">
    <header class="flex flex-col gap-3 sm:flex-row sm:items-start sm:justify-between">
      <div class="grid gap-1">
        <div class="flex flex-wrap items-center gap-2">
          <h1 class="text-2xl font-semibold tracking-tight">{t('notifications.title')}</h1>
          <Badge variant={meta.unreadCount > 0 ? 'default' : 'secondary'} class="tabular-nums">
            {t('notifications.unreadBadge', { count: meta.unreadCount })}
          </Badge>
        </div>
        <p class="text-sm text-muted-foreground">{t('notifications.description')}</p>
      </div>

      <div class="flex flex-wrap items-center gap-2">
        {#if canManage}
          <Button
            variant="outline"
            disabled={markingAll || meta.unreadCount === 0}
            onclick={markAllRead}
          >
            <CheckCheck class="size-4 shrink-0" aria-hidden="true" />
            {t('notifications.actions.markAllRead')}
          </Button>
        {/if}
        <Link
          href="/notifications/preferences"
          class="inline-flex min-h-10 items-center justify-center gap-2 rounded-md border border-input bg-background px-4 text-sm font-medium text-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
        >
          <SlidersHorizontal class="size-4 shrink-0" aria-hidden="true" />
          {t('notifications.preferences.title')}
        </Link>
      </div>
    </header>

    {#if actionError}
      <div role="alert">
        <Alert variant="destructive">
          <AlertDescription>{actionError}</AlertDescription>
        </Alert>
      </div>
    {/if}

    {#if shell.canSimulateNotifications}
      <Card class="border-primary/30 bg-primary/5">
        <CardHeader>
          <CardTitle as="h2">{t('notifications.simulator.title')}</CardTitle>
          <CardDescription>{t('notifications.simulator.description')}</CardDescription>
        </CardHeader>
        <CardContent class="grid gap-4">
          <div class="grid gap-3 sm:grid-cols-2 lg:max-w-lg">
            <div class="grid gap-1.5">
              <Label for="sim-category">{t('notifications.simulator.categoryLabel')}</Label>
              <Select id="sim-category" bind:value={simCategory} options={simCategoryOptions} />
            </div>
            <div class="grid gap-1.5">
              <Label for="sim-kind">{t('notifications.simulator.kindLabel')}</Label>
              <Select id="sim-kind" bind:value={simKind} options={simKindOptions} />
            </div>
          </div>

          <div class="flex flex-wrap items-center gap-2">
            <Button
              type="button"
              disabled={simSending}
              onclick={() => {
                void sendTestNow();
              }}
            >
              {#if simSending}
                <Loader2 class="size-4 shrink-0 animate-spin" aria-hidden="true" />
              {:else}
                <Send class="size-4 shrink-0" aria-hidden="true" />
              {/if}
              {simSending
                ? t('notifications.simulator.sending')
                : t('notifications.simulator.sendNow')}
            </Button>
            <Button type="button" variant="outline" onclick={sendTestDelayed}>
              <Clock class="size-4 shrink-0" aria-hidden="true" />
              {t('notifications.simulator.sendDelayed')}
            </Button>
          </div>

          {#if simScheduled}
            <p role="status" aria-live="polite" class="text-xs font-medium text-foreground">
              {t('notifications.simulator.scheduledHint')}
            </p>
          {/if}

          {#if simFeedback}
            <Alert
              variant={simFeedback.type === 'success' ? 'success' : 'destructive'}
              role="status"
              aria-live="polite"
            >
              <AlertDescription>{simFeedback.message}</AlertDescription>
            </Alert>
          {/if}
        </CardContent>
      </Card>
    {/if}

    <div class="flex flex-col gap-3 sm:flex-row sm:items-end sm:justify-between">
      <Tabs value={activeTab} tabs={filterTabs} onValueChange={onTabChange} />

      {#if categories.length > 0}
        <div class="grid gap-1.5 sm:w-60">
          <Label for="notifications-category">{t('notifications.filters.category')}</Label>
          <Select
            id="notifications-category"
            value={selectedCategory}
            options={categoryOptions}
            onValueChange={onCategoryChange}
          />
        </div>
      {/if}
    </div>

    <Card>
      <CardHeader>
        <CardTitle as="h2">{t('notifications.list.title')}</CardTitle>
        <CardDescription class="tabular-nums">
          {t('notifications.list.showing', { count: notifications.length })}
        </CardDescription>
      </CardHeader>

      <CardContent class="grid gap-4">
        {#if notifications.length === 0}
          <div
            class="flex flex-col items-center gap-2 rounded-lg border border-dashed border-border px-6 py-12 text-center"
          >
            <Bell class="size-6 text-muted-foreground" aria-hidden="true" />
            <p class="text-sm font-medium text-foreground">{t('notifications.empty.title')}</p>
            <p class="text-sm text-muted-foreground">{t('notifications.empty.description')}</p>
          </div>
        {:else}
          <ul class="grid gap-3">
            {#each notifications as item (item.id)}
              <li
                class={cn(
                  'flex flex-col gap-3 rounded-lg border p-4 transition-colors sm:flex-row sm:items-start sm:justify-between',
                  item.readAt === null
                    ? 'border-l-4 border-l-primary border-border bg-primary/5'
                    : 'border-border bg-card/60',
                )}
              >
                <div class="grid min-w-0 gap-1.5">
                  <div class="flex flex-wrap items-center gap-2">
                    {#if item.readAt === null}
                      <span
                        class="size-2 shrink-0 rounded-full bg-primary motion-safe:animate-pulse"
                      >
                        <span class="sr-only">{t('notifications.status.unread')}</span>
                      </span>
                    {/if}
                    <h3
                      class={item.readAt === null
                        ? 'text-sm font-semibold text-foreground'
                        : 'text-sm font-medium text-muted-foreground'}
                    >
                      {item.title}
                    </h3>
                    <Badge variant="outline">
                      {categoryLabelByKey[item.category] ?? item.category}
                    </Badge>
                  </div>
                  <p class="text-sm text-muted-foreground">{item.body}</p>
                  <div class="flex flex-wrap items-center gap-3 text-xs text-muted-foreground">
                    <span class="tabular-nums">{formatDate(item.createdAt) || '—'}</span>
                    {@render actionLink(safeActionUrl(item.actionUrl))}
                  </div>
                </div>

                {#if canManage && item.readAt === null}
                  <div class="shrink-0">
                    <Button
                      variant="outline"
                      size="sm"
                      disabled={pendingId === item.id}
                      onclick={() => markAsRead(item.id)}
                    >
                      <Check class="size-4 shrink-0" aria-hidden="true" />
                      {t('notifications.actions.markRead')}
                    </Button>
                  </div>
                {:else if item.readAt !== null}
                  <Badge variant="secondary" class="shrink-0">
                    {t('notifications.status.read')}
                  </Badge>
                {/if}
              </li>
            {/each}
          </ul>
        {/if}

        {#if meta.hasMore && meta.nextCursor}
          <div class="flex justify-end pt-2">
            <Button variant="outline" onclick={() => applyFilters(meta.nextCursor)}>
              {t('notifications.actions.loadMore')}
              <ChevronRight class="size-4 shrink-0" aria-hidden="true" />
            </Button>
          </div>
        {/if}
      </CardContent>
    </Card>
  </div>
</AppLayout>
