import { usePage } from '@inertiajs/svelte';
import { untrack } from 'svelte';
import type {
  ActiveAccountDto,
  AuthUserDto,
  FlashMessageDto,
  NavItemDto,
  ShellProps,
} from '@/types/generated';
import type { LiveNotificationToastDto, TelemetryPublicDto } from '@/types/pages';
import { csrfHeaders } from '@/lib/webauthn';

/**
 * Shell props plus the optional v1.1 telemetry fields.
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
/* Module-level singleton state shared by every `useShell()` caller            */
/* -------------------------------------------------------------------------- */

type ShellPage = ReturnType<typeof usePage>;

const EMPTY_PROPS = {} as ExtendedShellProps;

/**
 * Latest Inertia page seen by any `useShell()` caller. Inertia keeps one
 * `$state` page object for the tab and mutates it in place on navigation, so a
 * plain module reference stays reactive without proxying it a second time.
 */
let boundPage: ShellPage | null = null;

/** Authoritative unread count once a poll or live event has synced it. */
let liveUnreadCount = $state<number | null>(null);

/** Toast currently visible in the live notification region. */
let activeToast = $state<LiveNotificationToastDto | null>(null);

/** Id of the newest notification already known to this tab. */
let lastSeenLatestId = $state<string | null>(null);

/** Whether the baseline poll already ran (suppresses toasts on first load). */
let hasSeededLatest = $state(false);

let subscriberCount = 0;
let authEpoch = 0;
let lastSyncedUnreadProp: number | null | undefined = undefined;
let pollTimer: ReturnType<typeof setInterval> | null = null;
let pollInFlight = false;
let listenersAttached = false;

/** Reactive read of the shared shell props (safe to call anywhere). */
function readShellProps(): ExtendedShellProps {
  return (boundPage?.props ?? EMPTY_PROPS) as ExtendedShellProps;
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
  return readShellProps().auth != null && isVisible();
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
    activeToast = latest;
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
    liveUnreadCount = count;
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

    /** Discard responses that arrive after sign-out or session rollover. */
    if (epoch !== authEpoch || readShellProps().auth == null) {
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
  pollTimer = setInterval(() => {
    if (shouldPoll()) {
      void requestUnreadSnapshot();
    }
  }, UNREAD_POLL_INTERVAL_MS);

  if (shouldPoll()) {
    void requestUnreadSnapshot();
  }
}

function stopPolling(): void {
  if (pollTimer !== null) {
    clearInterval(pollTimer);
  }

  pollTimer = null;
  detachListeners();
}

function acquireShellSubscription(page: ShellPage): void {
  boundPage = page;
  subscriberCount += 1;

  if (subscriberCount === 1) {
    startPolling();
  }
}

function releaseShellSubscription(): void {
  subscriberCount = Math.max(0, subscriberCount - 1);

  if (subscriberCount === 0) {
    stopPolling();
    boundPage = null;
  }
}

/**
 * Publish a live notification update to the whole tab.
 *
 * Updates the shared badge and toast state, then dispatches
 * `kit:notification-updated` so every mounted consumer reacts.
 */
export function emitNotificationUpdated(detail: NotificationUpdatedDetail = {}): void {
  if (typeof detail.unreadCount === 'number' && Number.isFinite(detail.unreadCount)) {
    liveUnreadCount = detail.unreadCount;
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

  /** Discard responses that arrive after sign-out or session rollover. */
  if (epoch !== authEpoch || readShellProps().auth == null) {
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

/** Clear every piece of live notification state (used on sign-out). */
function clearNotificationState(): void {
  authEpoch += 1;
  lastSyncedUnreadProp = undefined;
  liveUnreadCount = null;
  lastSeenLatestId = null;
  hasSeededLatest = false;
  activeToast = null;
}

/**
 * Typed access to the shared shell props every Inertia response carries.
 *
 * Must be called during component initialisation so the `$effect`s below get a
 * live owner. Every caller shares one polling interval, one set of window
 * listeners, and one toast.
 */
export function useShell() {
  const page = usePage();

  function readLocalProps(): ExtendedShellProps {
    return (page.props ?? EMPTY_PROPS) as ExtendedShellProps;
  }

  /** Ref-count the shared poller so the last unmount stops every timer. */
  $effect(() => {
    acquireShellSubscription(page);
    return () => {
      releaseShellSubscription();
    };
  });

  /** Keep the live badge in sync only when the server prop actually changes. */
  $effect(() => {
    const fromProps = readLocalProps().unreadNotificationsCount;
    const next = typeof fromProps === 'number' && Number.isFinite(fromProps) ? fromProps : null;

    untrack(() => {
      if (readLocalProps().auth == null) {
        return;
      }
      if (next !== lastSyncedUnreadProp) {
        lastSyncedUnreadProp = next;
        liveUnreadCount = next;
      }
    });
  });

  /** Signing out clears every piece of live notification state. */
  $effect(() => {
    const user = readLocalProps().auth;

    if (user == null) {
      untrack(clearNotificationState);

      /** Signed out: no interval may keep ticking for an absent actor. */
      if (subscriberCount > 0) {
        stopPolling();
      }

      return;
    }

    /** Signed in again: resume polling for the still-mounted shell. */
    if (subscriberCount > 0) {
      startPolling();
    }
  });

  function dismissToast(): void {
    activeToast = null;
  }

  function sortedNavigation(): NavItemDto[] {
    return [...(readLocalProps().navigation ?? [])].sort(
      (left, right) => left.order - right.order || left.id.localeCompare(right.id),
    );
  }

  /** Platform admin navigation entries, kept strictly separate from `navigation`. */
  function adminNavigation(): NavItemDto[] {
    return [...(readLocalProps().adminNavigation ?? [])].sort(
      (left, right) => left.order - right.order || left.id.localeCompare(right.id),
    );
  }

  function hasPermission(key: string): boolean {
    const permissions = readLocalProps().auth?.permissions ?? [];
    return permissions.some((held) => held === key || held === '*');
  }

  function hasModule(id: string): boolean {
    return (readLocalProps().installedModules ?? []).includes(id);
  }

  return {
    page,
    get props(): ExtendedShellProps {
      return readLocalProps();
    },
    get url(): string {
      return page.url || '/';
    },
    get user(): AuthUserDto | null {
      return readLocalProps().auth;
    },
    get activeAccount(): ActiveAccountDto | null {
      return readLocalProps().activeAccount;
    },
    get accounts(): ActiveAccountDto[] {
      return readLocalProps().accounts;
    },
    /** Organization and invitation UI is hidden in `personal_only` mode. */
    get showAccountSwitcher(): boolean {
      return readLocalProps().accountMode !== 'personal_only';
    },
    /** Navigation entries in ascending `order`, ties broken by `id`. */
    get sortedNavigation(): NavItemDto[] {
      return sortedNavigation();
    },
    get adminNavigation(): NavItemDto[] {
      return adminNavigation();
    },
    get flash(): FlashMessageDto | null {
      return readLocalProps().flash;
    },
    /** Live unread badge: polled count first, page prop as the fallback. */
    get unreadNotificationsCount(): number {
      return liveUnreadCount ?? readLocalProps().unreadNotificationsCount ?? 0;
    },
    /** Feature flags resolved for the signed-in actor. */
    get activeFlags(): Record<string, boolean> {
      return readLocalProps().activeFlags ?? {};
    },
    /** Experiment variant assignments for the signed-in actor. */
    get activeExperiments(): Record<string, string> {
      return readLocalProps().activeExperiments ?? {};
    },
    /** Whether the actor may trigger the notification simulator. */
    get canSimulateNotifications(): boolean {
      return Boolean(readLocalProps().canSimulateNotifications);
    },
    /** Whether self-service registration is enabled in this deployment. */
    get registrationEnabled(): boolean {
      return readLocalProps().registrationEnabled ?? true;
    },
    /** Public telemetry config (only populated when enabled/consented). */
    get telemetry(): TelemetryPublicDto | null {
      return readLocalProps().telemetry ?? null;
    },
    /** Toast currently shown by the live notification region. */
    get activeToast(): LiveNotificationToastDto | null {
      return activeToast;
    },
    dismissToast,
    refreshUnreadNotifications,
    hasPermission,
    hasModule,
  };
}
