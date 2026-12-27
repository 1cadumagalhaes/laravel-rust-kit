import { computed, effectScope, getCurrentInstance, onMounted, onUnmounted, ref, shallowRef, watch } from 'vue';
import { usePage } from '@inertiajs/vue3';
import type { NavItemDto, ShellProps } from '@/types/generated';
import type { LiveNotificationToastDto, TelemetryPublicDto } from '@/types/pages';
import { csrfHeaders } from '@/lib/webauthn';

/**
 * Shell props plus the optional v1.1/v1.3 runtime fields.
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

const boundPage = shallowRef<ReturnType<typeof usePage<ExtendedShellProps>> | null>(null);

const shellState = computed<ExtendedShellProps>(
  () => (boundPage.value?.props ?? ({} as ExtendedShellProps)) as ExtendedShellProps,
);

let watchersInitialized = false;

/** Authoritative unread count once a poll or live event has synced it. */
const liveUnreadCount = ref<number | null>(null);

/** Toast currently visible in the live notification region. */
const activeToast = ref<LiveNotificationToastDto | null>(null);

/** Id of the newest notification already known to this tab. */
const lastSeenLatestId = ref<string | null>(null);

/** Whether the baseline poll already ran (suppresses toasts on first load). */
const hasSeededLatest = ref(false);

let subscriberCount = 0;
let pollTimer: number | null = null;
let pollInFlight = false;
let listenersAttached = false;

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
  return shellState.value.auth != null && isVisible();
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
  if (seedOnly && !hasSeededLatest.value) {
    lastSeenLatestId.value = latest.id;
    hasSeededLatest.value = true;
    return;
  }

  hasSeededLatest.value = true;

  if (latest.id !== lastSeenLatestId.value) {
    lastSeenLatestId.value = latest.id;
    activeToast.value = latest;
  }
}

/** Apply a poll, event, or test-notification payload defensively. */
function applyNotificationPayload(payload: unknown, seedOnly: boolean): LiveNotificationToastDto | null {
  if (payload === null || typeof payload !== 'object') {
    return null;
  }

  const record = payload as Record<string, unknown>;
  const count = record.unreadCount ?? record.unread_count;

  if (typeof count === 'number' && Number.isFinite(count)) {
    liveUnreadCount.value = count;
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

  try {
    const response = await fetch('/notifications/unread-count', {
      method: 'GET',
      credentials: 'same-origin',
      headers: { Accept: 'application/json' },
    });

    if (!response.ok) {
      return;
    }

    applyNotificationPayload(await response.json(), true);

    /**
     * A successful seed marks the baseline even when the account has no
     * notifications yet, so the very first real one still pops a toast.
     */
    hasSeededLatest.value = true;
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

  if (subscriberCount === 1) {
    startPolling();
  }
}

function releaseShellSubscription(): void {
  subscriberCount = Math.max(0, subscriberCount - 1);

  if (subscriberCount === 0) {
    stopPolling();
  }
}

function ensureShellWatchers(): void {
  if (watchersInitialized) {
    return;
  }

  watchersInitialized = true;
  const scope = effectScope(true);

  scope.run(() => {
    /** Keep the live badge in sync with the props of the latest Inertia page. */
    watch(
      () => shellState.value.unreadNotificationsCount,
      (value) => {
        liveUnreadCount.value = typeof value === 'number' && Number.isFinite(value) ? value : null;
      },
      { immediate: true },
    );

    /** Signing out clears every piece of live notification state. */
    watch(
      () => shellState.value.auth,
      (user) => {
        if (user == null) {
          liveUnreadCount.value = null;
          lastSeenLatestId.value = null;
          hasSeededLatest.value = false;
          activeToast.value = null;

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
      },
    );
  });
}

/**
 * Publish a live notification update to the whole tab.
 *
 * Updates the shared badge and toast state, then dispatches
 * `kit:notification-updated` so every mounted consumer reacts.
 */
export function emitNotificationUpdated(detail: NotificationUpdatedDetail = {}): void {
  if (typeof detail.unreadCount === 'number' && Number.isFinite(detail.unreadCount)) {
    liveUnreadCount.value = detail.unreadCount;
  }

  const latest = detail.latest ? normalizeToast(detail.latest) : null;

  if (latest !== null) {
    ingestLatest(latest, false);
  }

  if (hasWindow()) {
    window.dispatchEvent(new CustomEvent<NotificationUpdatedDetail>(NOTIFICATION_UPDATED_EVENT, { detail }));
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
 * Must be called from a component setup (or another composable) so the active
 * Inertia page is available. Every caller shares one polling interval, one set
 * of window listeners, and one toast.
 */
export function useShell() {
  const page = usePage<ExtendedShellProps>();
  boundPage.value = page;
  ensureShellWatchers();

  const instance = getCurrentInstance();

  if (instance !== null) {
    onMounted(acquireShellSubscription);
    onUnmounted(releaseShellSubscription);
  }

  const shell = computed<ExtendedShellProps>(
    () => (page.props ?? ({} as ExtendedShellProps)) as ExtendedShellProps,
  );

  const user = computed(() => shell.value.auth);
  const activeAccount = computed(() => shell.value.activeAccount);
  const accounts = computed(() => shell.value.accounts);

  /** Organization and invitation UI is hidden in `personal_only` mode. */
  const showAccountSwitcher = computed(() => shell.value.accountMode !== 'personal_only');

  /** Navigation entries in ascending `order`, ties broken by `id`. */
  const sortedNavigation = computed<NavItemDto[]>(() =>
    [...(shell.value.navigation ?? [])].sort(
      (left, right) => left.order - right.order || left.id.localeCompare(right.id),
    ),
  );

  /** Platform admin navigation entries, kept strictly separate from `navigation`. */
  const adminNavigation = computed<NavItemDto[]>(() =>
    [...(shell.value.adminNavigation ?? [])].sort(
      (left, right) => left.order - right.order || left.id.localeCompare(right.id),
    ),
  );

  const flash = computed(() => shell.value.flash);

  /** Live unread badge: polled count first, page prop as the fallback. */
  const unreadNotificationsCount = computed<number>(
    () => liveUnreadCount.value ?? shell.value.unreadNotificationsCount ?? 0,
  );

  /** Feature flags resolved for the signed-in actor. */
  const activeFlags = computed<Record<string, boolean>>(() => shell.value.activeFlags ?? {});

  /** Experiment variant assignments for the signed-in actor. */
  const activeExperiments = computed<Record<string, string>>(() => shell.value.activeExperiments ?? {});

  /** Whether the actor may trigger the notification simulator. */
  const canSimulateNotifications = computed<boolean>(() => Boolean(shell.value.canSimulateNotifications));

  /** Whether self-service registration is currently enabled. */
  const registrationEnabled = computed<boolean>(() => shell.value.registrationEnabled ?? true);

  /** Public telemetry configuration (consent-gated before loading anything). */
  const telemetry = computed<TelemetryPublicDto | null>(() => shell.value.telemetry ?? null);

  function dismissToast(): void {
    activeToast.value = null;
  }

  function hasPermission(key: string): boolean {
    const permissions = shell.value.auth?.permissions ?? [];
    return permissions.some((held) => held === key || held === '*');
  }

  function hasModule(id: string): boolean {
    return (shell.value.installedModules ?? []).includes(id);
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
    activeToast,
    dismissToast,
    refreshUnreadNotifications,
    hasPermission,
    hasModule,
  };
}
