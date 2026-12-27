import { useCallback, useEffect, useMemo, useSyncExternalStore } from 'react';
import { usePage } from '@inertiajs/react';
import { csrfHeaders } from '@/lib/webauthn';
import type { NavItemDto, ShellProps } from '@/types/generated';
import type { LiveNotificationToastDto, TelemetryPublicDto } from '@/types/pages';

/**
 * Shell props plus the optional v1.1/v1.3 telemetry and runtime fields.
 *
 * Kept local on purpose: `types/generated/ShellProps.ts` is generated from
 * `kit-core` and must never be edited by hand.
 */
export type ExtendedShellProps = ShellProps & {
  unreadNotificationsCount?: number;
  activeFlags?: Record<string, boolean>;
  activeExperiments?: Record<string, string>;
  canSimulateNotifications?: boolean;
  registrationEnabled?: boolean;
  telemetry?: TelemetryPublicDto | null;
};

/** Window event emitted whenever the unread badge or toast baseline changes. */
export const NOTIFICATION_UPDATED_EVENT = 'kit:notification-updated';

/** Interval between unread-count polls while the tab is visible. */
const UNREAD_POLL_INTERVAL_MS = 5000;

/** Default delay for the delayed "test notification" simulator button. */
const TEST_NOTIFICATION_DEFAULT_DELAY_MS = 3000;

/** Optional payload accepted by the test-notification endpoints. */
export interface TestNotificationPayload {
  category?: string;
  kind?: string;
}

/** Detail carried by the `kit:notification-updated` window event. */
export interface NotificationUpdatedDetail {
  unreadCount?: number;
  latest?: LiveNotificationToastDto | null;
}

/* -------------------------------------------------------------------------- */
/* Module-level singleton store shared by every `useShell()` caller            */
/* -------------------------------------------------------------------------- */

interface ShellNotificationSnapshot {
  liveUnreadCount: number | null;
  activeToast: LiveNotificationToastDto | null;
}

const SERVER_SNAPSHOT: ShellNotificationSnapshot = {
  liveUnreadCount: null,
  activeToast: null,
};

let currentSnapshot: ShellNotificationSnapshot = SERVER_SNAPSHOT;
const storeListeners = new Set<() => void>();

/** Id of the newest notification already known to this tab. */
let lastSeenLatestId: string | null = null;

/** Whether the baseline poll already ran (suppresses toasts on first load). */
let hasSeededLatest = false;

/** Latest auth presence synced from Inertia page props. */
let currentAuthPresent = false;
let lastSyncedAuthPresent: boolean | null = null;
let lastSyncedUnreadProp: number | null | undefined = undefined;

let subscriberCount = 0;
let authEpoch = 0;
let pollTimer: number | null = null;
let pollInFlight = false;
let listenersAttached = false;

function setSnapshot(partial: Partial<ShellNotificationSnapshot>): void {
  const nextUnread =
    partial.liveUnreadCount !== undefined
      ? partial.liveUnreadCount
      : currentSnapshot.liveUnreadCount;
  const nextToast =
    partial.activeToast !== undefined
      ? partial.activeToast
      : currentSnapshot.activeToast;

  if (
    Object.is(nextUnread, currentSnapshot.liveUnreadCount) &&
    Object.is(nextToast, currentSnapshot.activeToast)
  ) {
    return;
  }

  currentSnapshot = {
    liveUnreadCount: nextUnread,
    activeToast: nextToast,
  };

  for (const listener of storeListeners) {
    listener();
  }
}

function subscribeStore(listener: () => void): () => void {
  storeListeners.add(listener);
  return () => {
    storeListeners.delete(listener);
  };
}

function getSnapshot(): ShellNotificationSnapshot {
  return currentSnapshot;
}

function getServerSnapshot(): ShellNotificationSnapshot {
  return SERVER_SNAPSHOT;
}

function hasWindow(): boolean {
  return typeof window !== 'undefined';
}

function hasDocument(): boolean {
  return typeof document !== 'undefined';
}

function isVisible(): boolean {
  return !hasDocument() || document.visibilityState === 'visible';
}

/** Polling only runs for signed-in actors while the tab is visible. */
function shouldPoll(): boolean {
  return currentAuthPresent && isVisible();
}

function normalizeToast(raw: unknown): LiveNotificationToastDto | null {
  if (raw === null || typeof raw !== 'object') {
    return null;
  }

  const record = raw as Record<string, unknown>;
  const id = typeof record.id === 'string' ? record.id.trim() : '';

  if (id === '') {
    return null;
  }

  const actionUrl = record.actionUrl ?? record.action_url;
  const createdAt = record.createdAt ?? record.created_at;
  const category = record.category;

  return {
    id,
    title: typeof record.title === 'string' ? record.title : '',
    body: typeof record.body === 'string' ? record.body : '',
    category: typeof category === 'string' && category !== '' ? category : null,
    actionUrl: typeof actionUrl === 'string' && actionUrl !== '' ? actionUrl : null,
    createdAt: typeof createdAt === 'string' && createdAt !== '' ? createdAt : null,
  };
}

/**
 * Record a newly delivered notification. The first poll only seeds the
 * baseline so a fresh page load never replays a stale toast.
 */
function ingestLatest(latest: LiveNotificationToastDto, seedOnly: boolean): void {
  if (seedOnly && !hasSeededLatest) {
    lastSeenLatestId = latest.id;
    hasSeededLatest = true;
    return;
  }

  hasSeededLatest = true;

  if (latest.id !== lastSeenLatestId) {
    lastSeenLatestId = latest.id;
    setSnapshot({ activeToast: latest });
  }
}

/** Apply a poll, event, or test-notification payload defensively. */
function applyNotificationPayload(
  payload: unknown,
  seedOnly: boolean,
): LiveNotificationToastDto | null {
  if (payload === null || typeof payload !== 'object') {
    return null;
  }

  const record = payload as Record<string, unknown>;
  const count = record.unreadCount ?? record.unread_count;

  if (typeof count === 'number' && Number.isFinite(count)) {
    setSnapshot({ liveUnreadCount: count });
  }

  const latest = normalizeToast(record.latest ?? record.notification);

  if (latest !== null) {
    ingestLatest(latest, seedOnly);
  }

  return latest;
}

async function requestUnreadSnapshot(): Promise<void> {
  if (!hasWindow() || pollInFlight) {
    return;
  }

  pollInFlight = true;
  const epoch = authEpoch;

  try {
    const response = await fetch('/notifications/unread-count', {
      method: 'GET',
      credentials: 'same-origin',
      headers: { Accept: 'application/json' },
    });

    if (!response.ok) {
      return;
    }

    const payload = await response.json();

    /** Discard responses that arrive after the actor signed out or rolled over. */
    if (epoch !== authEpoch || lastSyncedAuthPresent === false) {
      return;
    }

    applyNotificationPayload(payload, true);

    /**
     * A successful seed marks the baseline even when the account has no
     * notifications yet, so the very first real one still pops a toast.
     */
    hasSeededLatest = true;
  } catch {
    /* Transient network failures keep the previous badge value. */
  } finally {
    pollInFlight = false;
  }
}

/** Fetch the unread badge immediately (used after test notifications). */
export async function refreshUnreadNotifications(): Promise<void> {
  await requestUnreadSnapshot();
}

function handleVisibilityChange(): void {
  if (isVisible() && shouldPoll()) {
    void requestUnreadSnapshot();
  }
}

function handleNotificationUpdated(event?: Event): void {
  const detail = (event as CustomEvent<NotificationUpdatedDetail> | undefined)?.detail;

  /** A caller that already delivered a fresh count needs no extra round-trip. */
  if (
    detail !== undefined &&
    typeof detail.unreadCount === 'number' &&
    Number.isFinite(detail.unreadCount)
  ) {
    return;
  }

  if (shouldPoll()) {
    void requestUnreadSnapshot();
  }
}

function attachListeners(): void {
  if (listenersAttached || !hasWindow()) {
    return;
  }

  if (hasDocument()) {
    document.addEventListener('visibilitychange', handleVisibilityChange);
  }

  window.addEventListener(NOTIFICATION_UPDATED_EVENT, handleNotificationUpdated);
  listenersAttached = true;
}

function detachListeners(): void {
  if (!listenersAttached || !hasWindow()) {
    return;
  }

  if (hasDocument()) {
    document.removeEventListener('visibilitychange', handleVisibilityChange);
  }

  window.removeEventListener(NOTIFICATION_UPDATED_EVENT, handleNotificationUpdated);
  listenersAttached = false;
}

function startPolling(): void {
  if (!hasWindow() || pollTimer !== null) {
    return;
  }

  attachListeners();
  pollTimer = window.setInterval(() => {
    if (shouldPoll()) {
      void requestUnreadSnapshot();
    }
  }, UNREAD_POLL_INTERVAL_MS);

  if (shouldPoll()) {
    void requestUnreadSnapshot();
  }
}

function stopPolling(): void {
  if (pollTimer !== null && hasWindow()) {
    window.clearInterval(pollTimer);
  }

  pollTimer = null;
  detachListeners();
}

function acquireShellSubscription(): void {
  subscriberCount += 1;

  if (subscriberCount === 1 && currentAuthPresent) {
    startPolling();
  }
}

function releaseShellSubscription(): void {
  subscriberCount = Math.max(0, subscriberCount - 1);

  if (subscriberCount === 0) {
    stopPolling();
  }
}

function dismissToastState(): void {
  setSnapshot({ activeToast: null });
}

/**
 * Publish a live notification update to the whole tab.
 *
 * Updates the shared badge and toast state, then dispatches
 * `kit:notification-updated` so every mounted consumer reacts.
 */
export function emitNotificationUpdated(detail: NotificationUpdatedDetail = {}): void {
  if (typeof detail.unreadCount === 'number' && Number.isFinite(detail.unreadCount)) {
    setSnapshot({ liveUnreadCount: detail.unreadCount });
  }

  const latest = detail.latest ? normalizeToast(detail.latest) : null;

  if (latest !== null) {
    ingestLatest(latest, false);
  }

  if (hasWindow()) {
    window.dispatchEvent(
      new CustomEvent<NotificationUpdatedDetail>(NOTIFICATION_UPDATED_EVENT, { detail }),
    );
  }
}

/**
 * Ask the server to create a test notification right now.
 *
 * Returns the created toast DTO when the response carries one; rejects so the
 * caller can surface an error state.
 */
export async function triggerTestNotification(
  payload: TestNotificationPayload,
): Promise<LiveNotificationToastDto | null> {
  if (!hasWindow()) {
    return null;
  }

  const epoch = authEpoch;
  const response = await fetch('/notifications/test', {
    method: 'POST',
    credentials: 'same-origin',
    headers: csrfHeaders(),
    body: JSON.stringify(payload),
  });

  if (!response.ok) {
    throw new Error(`Test notification failed with status ${response.status}`);
  }

  let body: unknown = null;

  try {
    body = await response.json();
  } catch {
    body = null;
  }

  /** Discard responses that arrive after the actor signed out or rolled over. */
  if (epoch !== authEpoch || lastSyncedAuthPresent === false) {
    return null;
  }

  const record =
    body !== null && typeof body === 'object' ? (body as Record<string, unknown>) : null;
  const rawCount = record?.unreadCount ?? record?.unread_count;
  const bodyUnreadCount =
    typeof rawCount === 'number' && Number.isFinite(rawCount) ? rawCount : undefined;

  const latest = applyNotificationPayload(body, false);

  /**
   * Publish the `POST` response itself. When it already carries the unread
   * count, attached listeners skip their own `GET /notifications/unread-count`.
   */
  const detail: NotificationUpdatedDetail = {};

  if (bodyUnreadCount !== undefined) {
    detail.unreadCount = bodyUnreadCount;
  }

  if (latest !== null) {
    detail.latest = latest;
  }

  emitNotificationUpdated(detail);

  if (!listenersAttached) {
    void refreshUnreadNotifications();
  }

  return latest;
}

/**
 * Schedule a test notification after `delayMs`.
 *
 * The timer lives at module level, so it survives route changes and component
 * unmounts. Returns the timer id, or `0` outside the browser.
 */
export function scheduleTestNotification(
  payload: TestNotificationPayload,
  delayMs = TEST_NOTIFICATION_DEFAULT_DELAY_MS,
): number {
  if (!hasWindow()) {
    return 0;
  }

  return window.setTimeout(() => {
    void triggerTestNotification(payload).catch(() => undefined);
  }, delayMs);
}

/**
 * Typed access to the shared shell props every Inertia response carries.
 *
 * Must be called from a React component so the active Inertia page is
 * available. Every caller shares one polling interval, one set of window
 * listeners, and one toast.
 */
export function useShell() {
  const page = usePage<ExtendedShellProps>();
  const snapshot = useSyncExternalStore(subscribeStore, getSnapshot, getServerSnapshot);

  const shell = page.props;
  const isAuthenticated = shell.auth != null;
  const propUnreadCount =
    typeof shell.unreadNotificationsCount === 'number' &&
    Number.isFinite(shell.unreadNotificationsCount)
      ? shell.unreadNotificationsCount
      : null;

  useEffect(() => {
    const wasAuthenticated = lastSyncedAuthPresent;
    currentAuthPresent = isAuthenticated;
    lastSyncedAuthPresent = isAuthenticated;

    if (!isAuthenticated) {
      if (wasAuthenticated !== false) {
        authEpoch += 1;
        lastSeenLatestId = null;
        hasSeededLatest = false;
        lastSyncedUnreadProp = undefined;
        setSnapshot({ liveUnreadCount: null, activeToast: null });
      }

      if (subscriberCount > 0) {
        stopPolling();
      }
      return;
    }

    if (subscriberCount > 0) {
      startPolling();
    }
  }, [isAuthenticated]);

  useEffect(() => {
    if (!isAuthenticated) {
      return;
    }

    if (propUnreadCount !== lastSyncedUnreadProp) {
      lastSyncedUnreadProp = propUnreadCount;
      setSnapshot({ liveUnreadCount: propUnreadCount });
    }
  }, [isAuthenticated, propUnreadCount]);

  useEffect(() => {
    acquireShellSubscription();
    return () => {
      releaseShellSubscription();
    };
  }, []);

  const dismissToast = useCallback(() => {
    dismissToastState();
  }, []);

  return useMemo(() => {
    const user = shell.auth;
    const activeAccount = shell.activeAccount;
    const accounts = shell.accounts;

    /** Organization and invitation UI is hidden in `personal_only` mode. */
    const showAccountSwitcher = shell.accountMode !== 'personal_only';

    /** Navigation entries in ascending `order`, ties broken by `id`. */
    const sortedNavigation: NavItemDto[] = [...(shell.navigation ?? [])].sort(
      (left, right) => left.order - right.order || left.id.localeCompare(right.id),
    );

    /** Platform admin navigation entries, kept strictly separate from `navigation`. */
    const adminNavigation: NavItemDto[] = [...(shell.adminNavigation ?? [])].sort(
      (left, right) => left.order - right.order || left.id.localeCompare(right.id),
    );

    const flash = shell.flash;

    /** Live unread badge: polled count first, page prop as the fallback. */
    const unreadNotificationsCount: number =
      snapshot.liveUnreadCount ?? shell.unreadNotificationsCount ?? 0;

    /** Feature flags resolved for the signed-in actor. */
    const activeFlags: Record<string, boolean> = shell.activeFlags ?? {};

    /** Experiment variant assignments for the signed-in actor. */
    const activeExperiments: Record<string, string> = shell.activeExperiments ?? {};

    /** Whether the actor may trigger the notification simulator. */
    const canSimulateNotifications = Boolean(shell.canSimulateNotifications);

    /** Whether self-service account registration is enabled on this deployment. */
    const registrationEnabled = shell.registrationEnabled !== false;

    /** Consent-gated public telemetry configuration shared by the server. */
    const telemetry: TelemetryPublicDto | null = shell.telemetry ?? null;

    function hasPermission(key: string): boolean {
      const permissions = shell.auth?.permissions ?? [];
      return permissions.some((held) => held === key || held === '*');
    }

    function hasModule(id: string): boolean {
      return (shell.installedModules ?? []).includes(id);
    }

    return {
      page,
      shell,
      user,
      activeAccount,
      accounts,
      showAccountSwitcher,
      sortedNavigation,
      adminNavigation,
      flash,
      unreadNotificationsCount,
      activeFlags,
      activeExperiments,
      canSimulateNotifications,
      registrationEnabled,
      telemetry,
      activeToast: snapshot.activeToast,
      dismissToast,
      refreshUnreadNotifications,
      hasPermission,
      hasModule,
    };
  }, [page, shell, snapshot, dismissToast]);
}
