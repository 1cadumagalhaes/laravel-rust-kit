import { useEffect, useRef, useState } from 'react';
import { Head, Link, router } from '@inertiajs/react';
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
  Label,
  Select,
  Tabs,
} from '@/components/ui';
import type { SelectOption, TabItem } from '@/components/ui';
import AppLayout from '@/layouts/AppLayout';
import { useI18n } from '@/hooks/useI18n';
import {
  emitNotificationUpdated,
  scheduleTestNotification,
  triggerTestNotification,
  useShell,
} from '@/hooks/useShell';
import type { NotificationsIndexPageProps } from '@/types/notifications';

const ALL_CATEGORIES = '__all__';

interface InitialQuery {
  tab: string;
  category: string;
}

function parseQuery(search: string): InitialQuery {
  const params = new URLSearchParams(search);
  const unreadOnly = params.get('unread_only') ?? params.get('unreadOnly');
  const category = params.get('category');
  return {
    tab: unreadOnly === '1' || unreadOnly === 'true' ? 'unread' : 'all',
    category: category && category.trim() !== '' ? category : ALL_CATEGORIES,
  };
}

function readInitialQuery(): InitialQuery {
  if (typeof window === 'undefined') {
    return { tab: 'all', category: ALL_CATEGORIES };
  }
  return parseQuery(window.location.search);
}

function queryFromUrl(url: string): InitialQuery {
  const queryIndex = url.indexOf('?');
  return parseQuery(queryIndex === -1 ? '' : url.slice(queryIndex + 1));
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

export function NotificationsIndex(props: NotificationsIndexPageProps) {
  const { t, formatDate } = useI18n();
  const { page, canSimulateNotifications } = useShell();

  const [simCategory, setSimCategory] = useState('system');
  const [simKind, setSimKind] = useState('info');
  const [simSending, setSimSending] = useState(false);
  const [simScheduled, setSimScheduled] = useState(false);
  const [simFeedback, setSimFeedback] = useState<{
    type: 'success' | 'error';
    message: string;
  } | null>(null);
  const simScheduledTimer = useRef<number | null>(null);

  const simCategoryOptions: SelectOption[] = [
    { value: 'system', label: t('notifications.simulator.category.system') },
    { value: 'billing', label: t('notifications.simulator.category.billing') },
    { value: 'security', label: t('notifications.simulator.category.security') },
    { value: 'team', label: t('notifications.simulator.category.team') },
  ];

  const simKindOptions: SelectOption[] = [
    { value: 'info', label: t('notifications.simulator.kind.info') },
    { value: 'success', label: t('notifications.simulator.kind.success') },
    { value: 'warning', label: t('notifications.simulator.kind.warning') },
    { value: 'billing', label: t('notifications.simulator.kind.billing') },
  ];

  const [initial] = useState<InitialQuery>(readInitialQuery);
  const [activeTab, setActiveTab] = useState(initial.tab);
  const [selectedCategory, setSelectedCategory] = useState(initial.category);

  useEffect(() => {
    const next = queryFromUrl(page.url);
    setActiveTab(next.tab);
    setSelectedCategory(next.category);
  }, [page.url]);

  const [pendingId, setPendingId] = useState<string | null>(null);
  const [markingAll, setMarkingAll] = useState(false);
  const [actionError, setActionError] = useState<string | null>(null);

  const filterTabs: TabItem[] = [
    { value: 'all', label: t('notifications.filters.all') },
    {
      value: 'unread',
      label: t('notifications.filters.unreadWithCount', { count: props.meta.unreadCount }),
    },
  ];

  const categoryOptions: SelectOption[] = [
    { value: ALL_CATEGORIES, label: t('notifications.filters.allCategories') },
    ...props.categories.map((category) => ({
      value: category.key,
      label: category.label,
    })),
  ];

  const categoryLabelByKey: Record<string, string> = {};
  for (const category of props.categories) {
    categoryLabelByKey[category.key] = category.label;
  }

  function buildQuery(extra?: {
    cursor?: string | null;
    tab?: string;
    category?: string;
  }): Record<string, string> {
    const tab = extra?.tab ?? activeTab;
    const category = extra?.category ?? selectedCategory;
    const query: Record<string, string> = {};
    if (tab === 'unread') {
      query.unread_only = 'true';
    }
    if (category !== ALL_CATEGORIES) {
      query.category = category;
    }
    if (extra?.cursor) {
      query.cursor = extra.cursor;
    }
    return query;
  }

  function applyFilters(cursor?: string | null): void {
    setActionError(null);
    router.get('/notifications', buildQuery({ cursor }), {
      preserveState: true,
      preserveScroll: true,
    });
  }

  function onTabChange(value: string): void {
    if (value !== 'all' && value !== 'unread') {
      return;
    }
    setActiveTab(value);
    setActionError(null);
    router.get('/notifications', buildQuery({ cursor: null, tab: value }), {
      preserveState: true,
      preserveScroll: true,
    });
  }

  function onCategoryChange(value: string): void {
    if (!value) {
      return;
    }
    setSelectedCategory(value);
    setActionError(null);
    router.get('/notifications', buildQuery({ cursor: null, category: value }), {
      preserveState: true,
      preserveScroll: true,
    });
  }

  function clearScheduledHint(): void {
    if (simScheduledTimer.current !== null && typeof window !== 'undefined') {
      window.clearTimeout(simScheduledTimer.current);
    }

    simScheduledTimer.current = null;
    setSimScheduled(false);
  }

  function scheduleHintClear(): void {
    if (typeof window === 'undefined') {
      return;
    }

    if (simScheduledTimer.current !== null) {
      window.clearTimeout(simScheduledTimer.current);
    }

    simScheduledTimer.current = window.setTimeout(() => {
      simScheduledTimer.current = null;
      setSimScheduled(false);
    }, 3500);
  }

  /**
   * The scheduled toast is still created by the module-level timer; only the UI
   * hint needs to expire, otherwise it would stay on screen forever.
   */
  useEffect(() => clearScheduledHint, []);

  async function sendTestNow(): Promise<void> {
    if (simSending) {
      return;
    }
    setSimSending(true);
    setSimFeedback(null);
    clearScheduledHint();
    try {
      await triggerTestNotification({ category: simCategory, kind: simKind });
      setSimFeedback({ type: 'success', message: t('notifications.simulator.sentSuccess') });
      applyFilters();
    } catch {
      setSimFeedback({ type: 'error', message: t('notifications.simulator.sendError') });
    } finally {
      setSimSending(false);
    }
  }

  function sendTestDelayed(): void {
    setSimFeedback(null);
    scheduleTestNotification({ category: simCategory, kind: simKind }, 3000);
    setSimScheduled(true);
    scheduleHintClear();
  }

  function markAsRead(id: string): void {
    if (!props.canManage) {
      return;
    }
    setActionError(null);
    setPendingId(id);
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
          setActionError(t('notifications.errors.markRead'));
        },
        onFinish: () => {
          setPendingId(null);
        },
      },
    );
  }

  function markAllRead(): void {
    if (!props.canManage || props.meta.unreadCount === 0) {
      return;
    }
    setActionError(null);
    setMarkingAll(true);
    const payload: Record<string, string> =
      selectedCategory !== ALL_CATEGORIES ? { category: selectedCategory } : {};
    router.post('/notifications/read-all', payload, {
      preserveScroll: true,
      onSuccess: () => {
        emitNotificationUpdated();
        applyFilters();
      },
      onError: () => {
        setActionError(t('notifications.errors.markAllRead'));
      },
      onFinish: () => {
        setMarkingAll(false);
      },
    });
  }

  return (
    <AppLayout>
      <Head title={t('notifications.title')} />

      <div className="flex flex-col gap-6">
        <header className="flex flex-col gap-3 sm:flex-row sm:items-start sm:justify-between">
          <div className="grid gap-1">
            <div className="flex flex-wrap items-center gap-2">
              <h1 className="text-2xl font-semibold tracking-tight">{t('notifications.title')}</h1>
              <Badge
                variant={props.meta.unreadCount > 0 ? 'default' : 'secondary'}
                className="tabular-nums"
              >
                {t('notifications.unreadBadge', { count: props.meta.unreadCount })}
              </Badge>
            </div>
            <p className="text-sm text-muted-foreground">{t('notifications.description')}</p>
          </div>

          <div className="flex flex-wrap items-center gap-2">
            {props.canManage ? (
              <Button
                variant="outline"
                disabled={markingAll || props.meta.unreadCount === 0}
                onClick={markAllRead}
              >
                <CheckCheck className="size-4 shrink-0" aria-hidden="true" />
                {t('notifications.actions.markAllRead')}
              </Button>
            ) : null}
            <Link
              href="/notifications/preferences"
              className="inline-flex min-h-10 items-center justify-center gap-2 rounded-md border border-input bg-background px-4 text-sm font-medium text-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
            >
              <SlidersHorizontal className="size-4 shrink-0" aria-hidden="true" />
              {t('notifications.preferences.title')}
            </Link>
          </div>
        </header>

        {actionError ? (
          <Alert variant="destructive" role="alert">
            <AlertDescription>{actionError}</AlertDescription>
          </Alert>
        ) : null}

        {canSimulateNotifications ? (
          <Card className="border-primary/30 bg-primary/5">
            <CardHeader>
              <CardTitle as="h2">{t('notifications.simulator.title')}</CardTitle>
              <CardDescription>{t('notifications.simulator.description')}</CardDescription>
            </CardHeader>
            <CardContent className="grid gap-4">
              <div className="grid gap-3 sm:grid-cols-2 lg:max-w-lg">
                <div className="grid gap-1.5">
                  <Label htmlFor="sim-category">
                    {t('notifications.simulator.categoryLabel')}
                  </Label>
                  <Select
                    id="sim-category"
                    value={simCategory}
                    onValueChange={setSimCategory}
                    options={simCategoryOptions}
                  />
                </div>
                <div className="grid gap-1.5">
                  <Label htmlFor="sim-kind">{t('notifications.simulator.kindLabel')}</Label>
                  <Select
                    id="sim-kind"
                    value={simKind}
                    onValueChange={setSimKind}
                    options={simKindOptions}
                  />
                </div>
              </div>

              <div className="flex flex-wrap items-center gap-2">
                <Button
                  type="button"
                  disabled={simSending}
                  onClick={() => {
                    void sendTestNow();
                  }}
                >
                  {simSending ? (
                    <Loader2 className="size-4 shrink-0 animate-spin" aria-hidden="true" />
                  ) : (
                    <Send className="size-4 shrink-0" aria-hidden="true" />
                  )}
                  {simSending
                    ? t('notifications.simulator.sending')
                    : t('notifications.simulator.sendNow')}
                </Button>
                <Button type="button" variant="outline" onClick={sendTestDelayed}>
                  <Clock className="size-4 shrink-0" aria-hidden="true" />
                  {t('notifications.simulator.sendDelayed')}
                </Button>
              </div>

              {simScheduled ? (
                <p
                  role="status"
                  aria-live="polite"
                  className="text-xs font-medium text-foreground"
                >
                  {t('notifications.simulator.scheduledHint')}
                </p>
              ) : null}

              {simFeedback ? (
                <Alert
                  variant={simFeedback.type === 'success' ? 'success' : 'destructive'}
                  role="status"
                  aria-live="polite"
                >
                  <AlertDescription>{simFeedback.message}</AlertDescription>
                </Alert>
              ) : null}
            </CardContent>
          </Card>
        ) : null}

        <div className="flex flex-col gap-3 sm:flex-row sm:items-end sm:justify-between">
          <Tabs value={activeTab} onValueChange={onTabChange} tabs={filterTabs} />

          {props.categories.length > 0 ? (
            <div className="grid gap-1.5 sm:w-60">
              <Label htmlFor="notifications-category">{t('notifications.filters.category')}</Label>
              <Select
                id="notifications-category"
                value={selectedCategory}
                onValueChange={onCategoryChange}
                options={categoryOptions}
              />
            </div>
          ) : null}
        </div>

        <Card>
          <CardHeader>
            <CardTitle as="h2">{t('notifications.list.title')}</CardTitle>
            <CardDescription className="tabular-nums">
              {t('notifications.list.showing', { count: props.notifications.length })}
            </CardDescription>
          </CardHeader>

          <CardContent className="grid gap-4">
            {props.notifications.length === 0 ? (
              <div className="flex flex-col items-center gap-2 rounded-lg border border-dashed border-border px-6 py-12 text-center">
                <Bell className="size-6 text-muted-foreground" aria-hidden="true" />
                <p className="text-sm font-medium text-foreground">
                  {t('notifications.empty.title')}
                </p>
                <p className="text-sm text-muted-foreground">
                  {t('notifications.empty.description')}
                </p>
              </div>
            ) : (
              <ul className="grid gap-3">
                {props.notifications.map((item) => {
                  const actionUrl = safeActionUrl(item.actionUrl);
                  return (
                    <li
                      key={item.id}
                      className={[
                        'flex flex-col gap-3 rounded-lg border p-4 transition-colors sm:flex-row sm:items-start sm:justify-between',
                        item.readAt === null
                          ? 'border-l-4 border-l-primary border-border bg-primary/5'
                          : 'border-border bg-card/60',
                      ].join(' ')}
                    >
                      <div className="grid min-w-0 gap-1.5">
                        <div className="flex flex-wrap items-center gap-2">
                          {item.readAt === null ? (
                            <span className="size-2 shrink-0 rounded-full bg-primary motion-safe:animate-pulse">
                              <span className="sr-only">{t('notifications.status.unread')}</span>
                            </span>
                          ) : null}
                          <h3
                            className={
                              item.readAt === null
                                ? 'text-sm font-semibold text-foreground'
                                : 'text-sm font-medium text-muted-foreground'
                            }
                          >
                            {item.title}
                          </h3>
                          <Badge variant="outline">
                            {categoryLabelByKey[item.category] ?? item.category}
                          </Badge>
                        </div>
                        <p className="text-sm text-muted-foreground">{item.body}</p>
                        <div className="flex flex-wrap items-center gap-3 text-xs text-muted-foreground">
                          <span className="tabular-nums">{formatDate(item.createdAt) || '—'}</span>
                          {actionUrl ? (
                            isExternalUrl(actionUrl) ? (
                              <a
                                href={actionUrl}
                                target="_blank"
                                rel="noopener noreferrer"
                                className="inline-flex items-center gap-1 font-medium text-primary underline-offset-4 hover:underline"
                              >
                                {t('notifications.actions.openLink')}
                                <ExternalLink className="size-3.5" aria-hidden="true" />
                              </a>
                            ) : (
                              <Link
                                href={actionUrl}
                                className="inline-flex items-center gap-1 font-medium text-primary underline-offset-4 hover:underline"
                              >
                                {t('notifications.actions.openLink')}
                                <ChevronRight className="size-3.5" aria-hidden="true" />
                              </Link>
                            )
                          ) : null}
                        </div>
                      </div>

                      {props.canManage && item.readAt === null ? (
                        <div className="shrink-0">
                          <Button
                            variant="outline"
                            size="sm"
                            disabled={pendingId === item.id}
                            onClick={() => markAsRead(item.id)}
                          >
                            <Check className="size-4 shrink-0" aria-hidden="true" />
                            {t('notifications.actions.markRead')}
                          </Button>
                        </div>
                      ) : item.readAt !== null ? (
                        <Badge variant="secondary" className="shrink-0">
                          {t('notifications.status.read')}
                        </Badge>
                      ) : null}
                    </li>
                  );
                })}
              </ul>
            )}

            {props.meta.hasMore && props.meta.nextCursor ? (
              <div className="flex justify-end pt-2">
                <Button variant="outline" onClick={() => applyFilters(props.meta.nextCursor)}>
                  {t('notifications.actions.loadMore')}
                  <ChevronRight className="size-4 shrink-0" aria-hidden="true" />
                </Button>
              </div>
            ) : null}
          </CardContent>
        </Card>
      </div>
    </AppLayout>
  );
}

export default NotificationsIndex;
