import { useEffect, useRef, useState, type ReactNode } from 'react';
import { createPortal } from 'react-dom';
import { Link } from '@inertiajs/react';
import * as DialogPrimitive from '@radix-ui/react-dialog';
import {
  BarChart3,
  Bell,
  Building2,
  ChevronDown,
  CreditCard,
  Flag,
  FolderKanban,
  Gauge,
  Globe,
  HardDrive,
  Home,
  Inbox,
  KeyRound,
  LayoutDashboard,
  LayoutGrid,
  LifeBuoy,
  Link as LinkIcon,
  ListChecks,
  Mail,
  Menu,
  MessageSquare,
  Moon,
  Palette,
  PanelLeftClose,
  PanelLeftOpen,
  Receipt,
  ScrollText,
  Settings,
  ShieldCheck,
  Sparkles,
  Sun,
  User,
  Users,
  X,
  type LucideIcon,
} from 'lucide-react';
import AccountSwitcher from '@/components/shell/AccountSwitcher';
import UserMenu from '@/components/shell/UserMenu';
import { useI18n } from '@/hooks/useI18n';
import { useShell } from '@/hooks/useShell';
import { useTheme } from '@/hooks/useTheme';
import { translateChat } from '@/lib/i18n-chat';
import { cn } from '@/lib/utils';
import type { NavItemDto } from '@/types/generated';

const SIDEBAR_GROUPS_STORAGE_KEY = 'kit.sidebar.groups.v1';
const SIDEBAR_COLLAPSED_STORAGE_KEY = 'kit.sidebar.collapsed.v1';
const SIDEBAR_UPGRADE_DISMISSED_STORAGE_KEY = 'kit.sidebar.upgradeDismissed.v1';
const PAID_PLAN_STATUSES: ReadonlySet<string> = new Set(['active', 'trialing', 'past_due']);

type CollapsibleGroupId = 'workspace' | 'account' | 'admin';

const COLLAPSIBLE_GROUP_IDS: readonly CollapsibleGroupId[] = ['workspace', 'account', 'admin'];

const DEFAULT_GROUP_OPEN: Readonly<Record<CollapsibleGroupId, boolean>> = {
  workspace: true,
  account: false,
  admin: false,
};

const ICONS: Record<string, LucideIcon> = {
  home: Home,
  house: Home,
  dashboard: LayoutDashboard,
  'layout-dashboard': LayoutDashboard,
  settings: Settings,
  user: User,
  users: Users,
  shield: ShieldCheck,
  'shield-check': ShieldCheck,
  palette: Palette,
  building: Building2,
  'building-2': Building2,
  inbox: Inbox,
  mail: Mail,
  'credit-card': CreditCard,
  receipt: Receipt,
  payments: Receipt,
  key: KeyRound,
  'key-round': KeyRound,
  globe: Globe,
  bell: Bell,
  'hard-drive': HardDrive,
  link: LinkIcon,
  'folder-kanban': FolderKanban,
  'bar-chart-3': BarChart3,
  gauge: Gauge,
  flag: Flag,
  'scroll-text': ScrollText,
  'list-checks': ListChecks,
  chat: MessageSquare,
  'message-square': MessageSquare,
  'message-circle': MessageSquare,
  'life-buoy': LifeBuoy,
  support: LifeBuoy,
};

const FALLBACK_ICON: LucideIcon = LayoutGrid;

const KNOWN_LABELS_BY_PATH: Readonly<Record<string, string>> = {
  '/dashboard': 'nav.dashboard',
  '/analytics': 'nav.analytics',
  '/onboarding': 'nav.onboarding',
  '/projects': 'nav.projects',
  '/notifications': 'nav.notifications',
  '/storage': 'nav.storage',
  '/settings/profile': 'nav.profile',
  '/settings/security': 'nav.security',
  '/settings/appearance': 'nav.appearance',
  '/settings/privacy': 'nav.privacy',
  '/settings/connections': 'nav.connections',
  '/settings/api-keys': 'nav.apiKeys',
  '/organizations/settings': 'nav.workspaceSettings',
  '/settings/account': 'nav.workspaceSettings',
  '/organizations/members': 'nav.members',
  '/settings/members': 'nav.members',
  '/organizations/invitations': 'nav.invitations',
  '/billing': 'nav.billing',
  '/billing/plans': 'nav.plans',
  '/billing/subscription': 'nav.subscription',
  '/billing/payments': 'nav.payments',
  '/admin': 'nav.admin.overview',
  '/admin/users': 'nav.admin.users',
  '/admin/accounts': 'nav.admin.accounts',
  '/admin/billing': 'nav.admin.billing',
  '/admin/flags': 'nav.admin.flags',
  '/admin/audit': 'nav.admin.audit',
  '/admin/jobs': 'nav.admin.jobs',
  '/admin/leads': 'nav.admin.leads',
  '/admin/mail': 'nav.admin.mail',
};

const WORKSPACE_SETTINGS_PATHS: readonly string[] = ['/organizations/settings', '/settings/account'];
const MEMBERS_PATHS: readonly string[] = ['/organizations/members', '/settings/members'];

const CORE_DASHBOARD_RANK = 0;
const CORE_RANK_BY_PATH: Readonly<Record<string, number>> = {
  '/dashboard': CORE_DASHBOARD_RANK,
  '/analytics': 1,
  '/projects': 2,
  '/chat': 3,
  '/notifications': 4,
  '/onboarding': 6,
};
const CORE_UNCLASSIFIED_RANK = 5;

const WORKSPACE_RANK_BY_PATH: Readonly<Record<string, number>> = {
  '/storage': 0,
  '/organizations/members': 1,
  '/settings/members': 1,
  '/organizations/invitations': 2,
  '/billing': 3,
  '/organizations/settings': 4,
  '/settings/account': 4,
};

const ACCOUNT_PROFILE_RANK = 0;
const ACCOUNT_APPEARANCE_RANK = 1;
const ACCOUNT_SECURITY_RANK = 2;
const ACCOUNT_RANK_BY_PATH: Readonly<Record<string, number>> = {
  '/settings/profile': ACCOUNT_PROFILE_RANK,
  '/settings/appearance': ACCOUNT_APPEARANCE_RANK,
  '/settings/security': ACCOUNT_SECURITY_RANK,
  '/settings/connections': 3,
  '/settings/api-keys': 4,
  '/settings/privacy': 5,
};

const ADMIN_RANK_BY_PATH: Readonly<Record<string, number>> = {
  '/admin': 0,
  '/admin/users': 1,
  '/admin/accounts': 2,
  '/admin/billing': 3,
  '/admin/leads': 4,
  '/admin/mail': 5,
  '/admin/flags': 6,
  '/admin/jobs': 7,
  '/admin/audit': 8,
};
const ADMIN_UNCLASSIFIED_RANK = 9;

interface NavLinkItem {
  id: string;
  href: string;
  label: string;
  icon: LucideIcon;
}

interface CollapsibleNavGroup {
  id: CollapsibleGroupId;
  label: string;
  icon: LucideIcon;
  items: NavLinkItem[];
  hasActive: boolean;
}

interface RankedNavItem {
  rank: number;
  index: number;
  item: NavLinkItem;
}

function readStoredGroupOpen(): Record<CollapsibleGroupId, boolean> {
  const result: Record<CollapsibleGroupId, boolean> = { ...DEFAULT_GROUP_OPEN };
  if (typeof window === 'undefined') {
    return result;
  }
  try {
    const raw = window.localStorage.getItem(SIDEBAR_GROUPS_STORAGE_KEY);
    if (!raw) {
      return result;
    }
    const parsed: unknown = JSON.parse(raw);
    if (typeof parsed !== 'object' || parsed === null) {
      return result;
    }
    const record = parsed as Record<string, unknown>;
    for (const id of COLLAPSIBLE_GROUP_IDS) {
      if (typeof record[id] === 'boolean') {
        result[id] = record[id];
      }
    }
  } catch {
    /* Storage may be unavailable or malformed; keep defaults. */
  }
  return result;
}

function writeStoredGroupOpen(state: Record<CollapsibleGroupId, boolean>): void {
  if (typeof window === 'undefined') {
    return;
  }
  try {
    window.localStorage.setItem(SIDEBAR_GROUPS_STORAGE_KEY, JSON.stringify(state));
  } catch {
    /* Storage may be unavailable in restricted browser contexts. */
  }
}

function readStoredCollapsed(): boolean {
  if (typeof window === 'undefined') {
    return false;
  }
  try {
    const raw = window.localStorage.getItem(SIDEBAR_COLLAPSED_STORAGE_KEY);
    return raw === 'true' || raw === '1';
  } catch {
    return false;
  }
}

function writeStoredCollapsed(collapsed: boolean): void {
  if (typeof window === 'undefined') {
    return;
  }
  try {
    window.localStorage.setItem(SIDEBAR_COLLAPSED_STORAGE_KEY, String(collapsed));
  } catch {
    /* Storage may be unavailable in restricted browser contexts. */
  }
}

function readStoredUpgradeDismissed(): boolean {
  if (typeof window === 'undefined') {
    return false;
  }
  try {
    const raw = window.localStorage.getItem(SIDEBAR_UPGRADE_DISMISSED_STORAGE_KEY);
    return raw === 'true' || raw === '1';
  } catch {
    return false;
  }
}

function writeStoredUpgradeDismissed(dismissed: boolean): void {
  if (typeof window === 'undefined') {
    return;
  }
  try {
    window.localStorage.setItem(SIDEBAR_UPGRADE_DISMISSED_STORAGE_KEY, String(dismissed));
  } catch {
    /* Storage may be unavailable in restricted browser contexts. */
  }
}

function resolveIcon(name: string): LucideIcon {
  const key = name.trim().toLowerCase();
  return ICONS[key] ?? FALLBACK_ICON;
}

function normalizePath(rawUrl: string): string {
  const path = rawUrl.split('?')[0]?.split('#')[0] ?? '/';
  const trimmed = path.replace(/\/+$/, '');
  return trimmed === '' ? '/' : trimmed;
}

function extractQueryParam(rawUrl: string, key: string): string | null {
  const withoutHash = rawUrl.split('#')[0] ?? '';
  const queryIndex = withoutHash.indexOf('?');
  if (queryIndex === -1) {
    return null;
  }
  return new URLSearchParams(withoutHash.slice(queryIndex + 1)).get(key);
}

function isSupportHref(href: string): boolean {
  return normalizePath(href) === '/chat' && extractQueryParam(href, 'mode') === 'support';
}

function pathMatches(current: string, target: string): boolean {
  return current === target || (target !== '/' && current.startsWith(`${target}/`));
}

function workspaceRank(path: string): number | null {
  if (WORKSPACE_RANK_BY_PATH[path] !== undefined) {
    return WORKSPACE_RANK_BY_PATH[path];
  }
  if (pathMatches(path, '/billing')) {
    return 3.1;
  }
  if (pathMatches(path, '/storage')) {
    return 0.1;
  }
  if (pathMatches(path, '/organizations/invitations')) {
    return 2.1;
  }
  if (MEMBERS_PATHS.some((target) => pathMatches(path, target))) {
    return 1.1;
  }
  if (WORKSPACE_SETTINGS_PATHS.some((target) => pathMatches(path, target))) {
    return 4.1;
  }
  return null;
}

function accountRank(item: NavItemDto, path: string): number | null {
  if (ACCOUNT_RANK_BY_PATH[path] !== undefined) {
    return ACCOUNT_RANK_BY_PATH[path];
  }
  if (item.id.toLowerCase().includes('security') && path.startsWith('/settings/')) {
    return ACCOUNT_SECURITY_RANK;
  }
  return null;
}

function adminRank(path: string): number {
  if (ADMIN_RANK_BY_PATH[path] !== undefined) {
    return ADMIN_RANK_BY_PATH[path];
  }
  return ADMIN_UNCLASSIFIED_RANK;
}

function isEditableTarget(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) {
    return false;
  }
  const tag = target.tagName.toLowerCase();
  if (tag === 'input' || tag === 'textarea' || tag === 'select') {
    return true;
  }
  return (
    target.isContentEditable ||
    target.closest('[contenteditable="true"], [contenteditable=""]') !== null
  );
}

function navLinkClass(active: boolean, collapsed: boolean, quiet = false): string {
  if (collapsed) {
    return cn(
      'relative mx-auto flex size-10 shrink-0 items-center justify-center rounded-lg transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring',
      active
        ? 'bg-sidebar-accent font-semibold text-primary'
        : 'text-muted-foreground hover:bg-sidebar-accent/60 hover:text-sidebar-accent-foreground',
    );
  }
  return cn(
    'relative flex min-h-11 items-center gap-2.5 rounded-lg px-3 py-2 text-sm transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring md:min-h-10',
    active
      ? 'bg-sidebar-accent font-semibold text-sidebar-accent-foreground'
      : quiet
        ? 'font-medium text-muted-foreground/90 hover:bg-sidebar-accent/60 hover:text-sidebar-accent-foreground'
        : 'font-medium text-muted-foreground hover:bg-sidebar-accent/60 hover:text-sidebar-accent-foreground',
  );
}

function groupButtonClass(collapsed: boolean, isOpen: boolean, hasActive: boolean): string {
  if (collapsed) {
    return cn(
      'relative mx-auto flex size-10 shrink-0 items-center justify-center rounded-lg transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring',
      !isOpen && hasActive
        ? 'bg-sidebar-accent/70 text-primary'
        : 'text-muted-foreground hover:bg-sidebar-accent/60 hover:text-sidebar-accent-foreground',
    );
  }
  return 'flex min-h-11 w-full items-center gap-2 rounded-lg px-2.5 py-1.5 text-start text-xs font-medium text-muted-foreground transition-colors hover:bg-sidebar-accent/60 hover:text-sidebar-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring md:min-h-10';
}

interface RailTooltipProps {
  label: string;
  enabled: boolean;
  children: ReactNode;
}

/**
 * Lightweight zero-dependency Portal tooltip for the collapsed desktop rail,
 * keeping `package.json` unchanged without `@radix-ui/react-tooltip`.
 */
function RailTooltip({ label, enabled, children }: RailTooltipProps) {
  const triggerRef = useRef<HTMLSpanElement | null>(null);
  const timerRef = useRef<number | null>(null);
  const [coords, setCoords] = useState<{ top: number; left: number } | null>(null);

  function clearTimer(): void {
    if (timerRef.current !== null && typeof window !== 'undefined') {
      window.clearTimeout(timerRef.current);
      timerRef.current = null;
    }
  }

  function openTooltip(): void {
    if (!enabled || typeof window === 'undefined') {
      return;
    }
    clearTimer();
    timerRef.current = window.setTimeout(() => {
      timerRef.current = null;
      const rect = triggerRef.current?.getBoundingClientRect();
      if (!rect) {
        return;
      }
      setCoords({
        top: rect.top + rect.height / 2,
        left: rect.right + 8,
      });
    }, 150);
  }

  function closeTooltip(): void {
    clearTimer();
    setCoords(null);
  }

  useEffect(() => {
    if (!enabled) {
      closeTooltip();
    }
    return () => {
      clearTimer();
    };
  }, [enabled]);

  useEffect(() => {
    if (!coords) {
      return;
    }
    const handleDismiss = () => setCoords(null);
    const handleKey = (event: KeyboardEvent) => {
      if (event.key === 'Escape') {
        setCoords(null);
      }
    };
    window.addEventListener('scroll', handleDismiss, true);
    window.addEventListener('resize', handleDismiss);
    window.addEventListener('keydown', handleKey);
    return () => {
      window.removeEventListener('scroll', handleDismiss, true);
      window.removeEventListener('resize', handleDismiss);
      window.removeEventListener('keydown', handleKey);
    };
  }, [coords]);

  if (!enabled) {
    return <>{children}</>;
  }

  return (
    <span
      ref={triggerRef}
      className="flex w-full justify-center"
      onMouseEnter={openTooltip}
      onMouseLeave={closeTooltip}
      onFocus={openTooltip}
      onBlur={closeTooltip}
      onClick={closeTooltip}
    >
      {children}
      {coords && typeof document !== 'undefined'
        ? createPortal(
            <div
              role="tooltip"
              style={{
                position: 'fixed',
                top: `${coords.top}px`,
                left: `${coords.left}px`,
                transform: 'translateY(-50%)',
              }}
              className="pointer-events-none z-50 whitespace-nowrap rounded-md border border-border bg-popover px-2.5 py-1.5 text-xs font-medium text-popover-foreground shadow-sm"
            >
              {label}
            </div>,
            document.body,
          )
        : null}
    </span>
  );
}

export interface AppSidebarProps {
  className?: string;
}

export function AppSidebar({ className }: AppSidebarProps) {
  const {
    page,
    shell,
    user,
    activeAccount,
    showAccountSwitcher,
    sortedNavigation,
    adminNavigation,
    unreadNotificationsCount,
  } = useShell();
  const { t } = useI18n();
  const { resolvedTheme, toggleTheme } = useTheme();

  const notificationBadgeText =
    unreadNotificationsCount > 99 ? '99+' : String(unreadNotificationsCount);
  const compactNotificationBadgeText =
    unreadNotificationsCount > 9 ? '9+' : String(unreadNotificationsCount);

  const [mobileOpen, setMobileOpen] = useState(false);
  const menuButtonRef = useRef<HTMLButtonElement | null>(null);
  const [desktopCollapsed, setDesktopCollapsed] = useState<boolean>(() => readStoredCollapsed());
  const [upgradeDismissed, setUpgradeDismissed] = useState<boolean>(() =>
    readStoredUpgradeDismissed(),
  );
  const [groupOpen, setGroupOpen] = useState<Record<CollapsibleGroupId, boolean>>(() =>
    readStoredGroupOpen(),
  );

  function dismissUpgradeCue(): void {
    setUpgradeDismissed(true);
    writeStoredUpgradeDismissed(true);
  }

  function toggleDesktopCollapsed(): void {
    setDesktopCollapsed((prev) => {
      const next = !prev;
      writeStoredCollapsed(next);
      return next;
    });
  }

  function toggleGroup(id: CollapsibleGroupId): void {
    setGroupOpen((prev) => {
      const next = { ...prev, [id]: !prev[id] };
      writeStoredGroupOpen(next);
      return next;
    });
  }

  function groupPanelId(surfaceId: 'desktop' | 'mobile', groupId: CollapsibleGroupId): string {
    return `sidebar-group-${surfaceId}-${groupId}`;
  }

  function groupToggleAriaLabel(
    group: CollapsibleNavGroup,
    isOpen: boolean,
    collapsed: boolean,
  ): string {
    if (collapsed) {
      return t('sidebar.group.itemCount', { group: group.label, count: group.items.length });
    }
    return t(isOpen ? 'sidebar.group.collapse' : 'sidebar.group.expand', { group: group.label });
  }

  const brandHref = user ? '/dashboard' : '/';
  const brandLetter = shell.appName.trim().charAt(0);
  const brandInitial = brandLetter === '' ? 'K' : brandLetter.toUpperCase();

  function resolveItemLabel(item: NavItemDto): string {
    const path = normalizePath(item.href);
    if (path === '/chat') {
      const key =
        extractQueryParam(item.href, 'mode') === 'support'
          ? 'chat.supportNavLabel'
          : 'chat.navLabel';
      return translateChat(shell.locale, key) || item.label;
    }
    const labelKey = KNOWN_LABELS_BY_PATH[path];
    return labelKey ? t(labelKey) : item.label;
  }

  function toNavLinkItem(item: NavItemDto, idPrefix = ''): NavLinkItem {
    return {
      id: `${idPrefix}${item.id}`,
      href: item.href,
      label: resolveItemLabel(item),
      icon: resolveIcon(item.icon),
    };
  }

  const hasStandaloneInvitations = sortedNavigation.some((item) => {
    const path = normalizePath(item.href);
    const id = item.id.toLowerCase();
    return path.startsWith('/organizations/invitations') || id.includes('invitation');
  });

  const adminRootPath = ((): string => {
    if (adminNavigation.length === 0) {
      return '/admin';
    }
    const sorted = [...adminNavigation].sort((left, right) => {
      const leftPath = normalizePath(left.href);
      const rightPath = normalizePath(right.href);
      return leftPath.length - rightPath.length || left.order - right.order;
    });
    const root = sorted[0];
    return root ? normalizePath(root.href) : '/admin';
  })();

  function isActive(href: string): boolean {
    const current = normalizePath(page.url ?? '/');
    const target = normalizePath(href);
    if (target === '/chat') {
      if (!pathMatches(current, '/chat')) {
        return false;
      }
      const currentMode = extractQueryParam(page.url ?? '/', 'mode');
      const targetMode = extractQueryParam(href, 'mode');
      if (targetMode === 'support') {
        return currentMode === 'support';
      }
      return currentMode !== 'support';
    }
    if (target === '/billing') {
      return pathMatches(current, '/billing');
    }
    if (WORKSPACE_SETTINGS_PATHS.includes(target)) {
      return WORKSPACE_SETTINGS_PATHS.some((path) => pathMatches(current, path));
    }
    if (MEMBERS_PATHS.includes(target)) {
      if (MEMBERS_PATHS.some((path) => pathMatches(current, path))) {
        return true;
      }
      return !hasStandaloneInvitations && pathMatches(current, '/organizations/invitations');
    }
    if (target === adminRootPath) {
      return current === adminRootPath;
    }
    return pathMatches(current, target);
  }

  const partitionedNavigation = (() => {
    const core: RankedNavItem[] = [];
    const workspace: RankedNavItem[] = [];
    const account: RankedNavItem[] = [];
    const support: NavLinkItem[] = [];

    let hasDashboard = false;
    let hasProfile = false;
    let hasAppearance = false;

    sortedNavigation.forEach((entry, index) => {
      const path = normalizePath(entry.href);

      if (isSupportHref(entry.href)) {
        support.push(toNavLinkItem(entry));
        return;
      }

      const wsRank = workspaceRank(path);
      if (wsRank !== null) {
        workspace.push({ rank: wsRank, index, item: toNavLinkItem(entry) });
        return;
      }

      const accRank = accountRank(entry, path);
      if (accRank !== null) {
        if (path === '/settings/profile') {
          hasProfile = true;
        }
        if (path === '/settings/appearance') {
          hasAppearance = true;
        }
        account.push({ rank: accRank, index, item: toNavLinkItem(entry, 'settings-') });
        return;
      }

      const isDashboard = path === '/dashboard' || entry.id.toLowerCase() === 'dashboard';
      if (isDashboard) {
        hasDashboard = true;
      }
      const coreRank = isDashboard
        ? CORE_DASHBOARD_RANK
        : (CORE_RANK_BY_PATH[path] ?? CORE_UNCLASSIFIED_RANK);
      core.push({ rank: coreRank, index, item: toNavLinkItem(entry) });
    });

    if (!hasDashboard) {
      core.push({
        rank: CORE_DASHBOARD_RANK,
        index: -1,
        item: {
          id: 'dashboard',
          href: '/dashboard',
          label: t('nav.dashboard'),
          icon: LayoutDashboard,
        },
      });
    }

    if (user) {
      if (!hasProfile) {
        account.push({
          rank: ACCOUNT_PROFILE_RANK,
          index: -2,
          item: {
            id: 'settings-profile',
            href: '/settings/profile',
            label: t('nav.profile'),
            icon: User,
          },
        });
      }
      if (!hasAppearance) {
        account.push({
          rank: ACCOUNT_APPEARANCE_RANK,
          index: -1,
          item: {
            id: 'settings-appearance',
            href: '/settings/appearance',
            label: t('nav.appearance'),
            icon: Palette,
          },
        });
      }
    }

    const byRankThenOrder = (left: RankedNavItem, right: RankedNavItem): number =>
      left.rank - right.rank || left.index - right.index;

    return {
      core: core.sort(byRankThenOrder).map((entry) => entry.item),
      workspace: workspace.sort(byRankThenOrder).map((entry) => entry.item),
      account: account.sort(byRankThenOrder).map((entry) => entry.item),
      support,
    };
  })();

  const coreNavItems = partitionedNavigation.core;
  const supportNavItems = partitionedNavigation.support;

  const adminNavItems: NavLinkItem[] = adminNavigation
    .map((item, index) => ({
      rank: adminRank(normalizePath(item.href)),
      index,
      item: toNavLinkItem(item, 'admin-'),
    }))
    .sort((left, right) => left.rank - right.rank || left.index - right.index)
    .map((entry) => entry.item);

  const hasBillingModule =
    (shell.installedModules ?? []).includes('billing') ||
    sortedNavigation.some((i) => pathMatches(normalizePath(i.href), '/billing'));

  const hasPaidPlan = (() => {
    const propsRecord = (page.props ?? {}) as Record<string, unknown>;
    if (propsRecord.hasPaidPlan === true) {
      return true;
    }
    if (pathMatches(normalizePath(page.url ?? '/'), '/admin')) {
      return false;
    }
    const subscriptions = propsRecord.subscriptions;
    if (!Array.isArray(subscriptions)) {
      return false;
    }
    return subscriptions.some((entry) => {
      if (typeof entry !== 'object' || entry === null) {
        return false;
      }
      const status = (entry as Record<string, unknown>).status;
      return typeof status === 'string' && PAID_PLAN_STATUSES.has(status);
    });
  })();

  const isOnBillingRoute = pathMatches(normalizePath(page.url ?? '/'), '/billing');

  const showUpgradeCue =
    Boolean(user) &&
    hasBillingModule &&
    !hasPaidPlan &&
    !isOnBillingRoute &&
    !upgradeDismissed;

  const primaryCollapsibleGroups: CollapsibleNavGroup[] = [];
  if (partitionedNavigation.workspace.length > 0) {
    const items = partitionedNavigation.workspace;
    primaryCollapsibleGroups.push({
      id: 'workspace',
      label: t('sidebar.group.workspace'),
      icon: Building2,
      items,
      hasActive: items.some((item) => isActive(item.href)),
    });
  }
  if (partitionedNavigation.account.length > 0) {
    const items = partitionedNavigation.account;
    primaryCollapsibleGroups.push({
      id: 'account',
      label: t('sidebar.group.account'),
      icon: Settings,
      items,
      hasActive: items.some((item) => isActive(item.href)),
    });
  }

  const adminGroup: CollapsibleNavGroup | null =
    adminNavItems.length > 0
      ? {
          id: 'admin',
          label: t('sidebar.group.admin'),
          icon: ShieldCheck,
          items: adminNavItems,
          hasActive: adminNavItems.some((item) => isActive(item.href)),
        }
      : null;

  const workspaceHasActive =
    primaryCollapsibleGroups.find((g) => g.id === 'workspace')?.hasActive ?? false;
  const accountHasActive =
    primaryCollapsibleGroups.find((g) => g.id === 'account')?.hasActive ?? false;
  const adminHasActive = adminGroup?.hasActive ?? false;

  useEffect(() => {
    setMobileOpen(false);
    setGroupOpen((prev) => {
      const updates: Partial<Record<CollapsibleGroupId, boolean>> = {};
      if (workspaceHasActive && !prev.workspace) {
        updates.workspace = true;
      }
      if (accountHasActive && !prev.account) {
        updates.account = true;
      }
      if (adminHasActive && !prev.admin) {
        updates.admin = true;
      }
      return Object.keys(updates).length > 0 ? { ...prev, ...updates } : prev;
    });
  }, [page.url, workspaceHasActive, accountHasActive, adminHasActive]);

  useEffect(() => {
    function handleGlobalKeydown(event: KeyboardEvent): void {
      if (
        (event.metaKey || event.ctrlKey) &&
        !event.altKey &&
        !event.shiftKey &&
        (event.key === '\\' || event.code === 'Backslash')
      ) {
        if (isEditableTarget(event.target)) {
          return;
        }
        event.preventDefault();
        toggleDesktopCollapsed();
      }
    }

    window.addEventListener('keydown', handleGlobalKeydown);
    return () => {
      window.removeEventListener('keydown', handleGlobalKeydown);
    };
  }, []);

  function notificationLinkAriaLabel(item: NavLinkItem): string {
    if (normalizePath(item.href) === '/notifications' && unreadNotificationsCount > 0) {
      return `${item.label} (${notificationBadgeText})`;
    }
    return item.label;
  }

  function renderNavGroup(
    group: CollapsibleNavGroup,
    surfaceId: 'desktop' | 'mobile',
    collapsed: boolean,
  ) {
    const GroupIcon = group.icon;
    const isOpen = groupOpen[group.id];
    const itemCountLabel = t('sidebar.group.itemCount', {
      group: group.label,
      count: group.items.length,
    });

    return (
      <>
        <RailTooltip label={itemCountLabel} enabled={collapsed}>
          <button
            type="button"
            aria-expanded={isOpen}
            aria-controls={groupPanelId(surfaceId, group.id)}
            aria-label={groupToggleAriaLabel(group, isOpen, collapsed)}
            title={collapsed ? itemCountLabel : undefined}
            className={groupButtonClass(collapsed, isOpen, group.hasActive)}
            onClick={() => toggleGroup(group.id)}
          >
            <GroupIcon
              className={cn(
                'shrink-0',
                collapsed ? 'size-4' : 'size-3.5',
                !isOpen && group.hasActive ? 'text-primary' : '',
              )}
              aria-hidden="true"
            />
            {collapsed && !isOpen && group.hasActive ? (
              <span
                className="absolute end-1.5 top-1.5 size-1.5 rounded-full bg-primary"
                aria-hidden="true"
              />
            ) : null}
            {!collapsed ? (
              <>
                <span className="truncate">{group.label}</span>
                {!isOpen && group.hasActive ? (
                  <span className="size-1.5 shrink-0 rounded-full bg-primary" aria-hidden="true" />
                ) : null}
                <span className="ms-auto text-[11px] font-medium tabular-nums text-muted-foreground/80">
                  {group.items.length}
                </span>
                <ChevronDown
                  className={cn(
                    'size-3.5 shrink-0 transition-transform duration-150',
                    isOpen ? 'rotate-0' : '-rotate-90',
                  )}
                  aria-hidden="true"
                />
              </>
            ) : null}
          </button>
        </RailTooltip>

        {isOpen ? (
          <ul
            id={groupPanelId(surfaceId, group.id)}
            className={collapsed ? 'grid gap-1 pt-0.5' : 'grid gap-0.5'}
          >
            {group.items.map((item) => {
              const active = isActive(item.href);
              const ItemIcon = item.icon;
              return (
                <li key={item.id}>
                  <RailTooltip label={item.label} enabled={collapsed}>
                    <Link
                      href={item.href}
                      aria-current={active ? 'page' : undefined}
                      aria-label={collapsed ? item.label : undefined}
                      title={collapsed ? item.label : undefined}
                      className={navLinkClass(active, collapsed)}
                    >
                      {!collapsed && active ? (
                        <span
                          className="absolute inset-y-2.5 start-0.5 w-[2.5px] rounded-full bg-primary"
                          aria-hidden="true"
                        />
                      ) : null}
                      <ItemIcon
                        className={cn(
                          'size-4 shrink-0',
                          active ? 'text-primary' : 'text-muted-foreground',
                        )}
                        aria-hidden="true"
                      />
                      {!collapsed ? <span className="truncate">{item.label}</span> : null}
                    </Link>
                  </RailTooltip>
                </li>
              );
            })}
          </ul>
        ) : null}
      </>
    );
  }

  function renderSidebarBody(surfaceId: 'desktop' | 'mobile') {
    const collapsed = surfaceId === 'desktop' && desktopCollapsed;
    const isDesktop = surfaceId === 'desktop';

    return (
      <>
        <div
          className={
            collapsed
              ? 'flex flex-col items-center gap-1.5 px-2 pt-2.5 pb-1.5'
              : 'flex min-h-14 items-center justify-between gap-1.5 px-3 pt-2.5 pb-1.5'
          }
        >
          <RailTooltip label={shell.appName} enabled={collapsed}>
            <Link
              href={brandHref}
              aria-label={collapsed ? shell.appName : undefined}
              title={collapsed ? shell.appName : undefined}
              className={
                collapsed
                  ? 'mx-auto flex size-10 shrink-0 items-center justify-center rounded-lg transition-colors hover:bg-sidebar-accent/60 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring'
                  : 'inline-flex min-h-10 min-w-0 flex-1 items-center gap-2.5 rounded-lg px-1 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring'
              }
            >
              <span
                className="flex size-7 shrink-0 items-center justify-center rounded-lg bg-primary text-xs font-semibold text-primary-foreground shadow-2xs"
                aria-hidden="true"
              >
                {brandInitial}
              </span>
              {!collapsed ? (
                <span className="truncate text-sm font-semibold tracking-tight text-sidebar-foreground">
                  {shell.appName}
                </span>
              ) : null}
            </Link>
          </RailTooltip>

          {isDesktop && collapsed ? (
            <RailTooltip label={t('sidebar.expand')} enabled={true}>
              <button
                type="button"
                className="mx-auto inline-flex size-10 shrink-0 items-center justify-center rounded-lg text-muted-foreground transition-colors hover:bg-sidebar-accent/70 hover:text-sidebar-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
                aria-label={t('sidebar.expand')}
                aria-expanded={!desktopCollapsed}
                title={t('sidebar.expand')}
                onClick={toggleDesktopCollapsed}
              >
                <PanelLeftOpen className="size-4" aria-hidden="true" />
              </button>
            </RailTooltip>
          ) : (
            <div className="flex shrink-0 items-center gap-0.5">
              <button
                type="button"
                className="inline-flex size-10 shrink-0 items-center justify-center rounded-lg text-muted-foreground transition-colors hover:bg-sidebar-accent/70 hover:text-sidebar-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
                aria-label={t('common.theme.toggle')}
                title={resolvedTheme === 'dark' ? t('common.theme.light') : t('common.theme.dark')}
                onClick={toggleTheme}
              >
                {resolvedTheme === 'dark' ? (
                  <Sun className="size-4" aria-hidden="true" />
                ) : (
                  <Moon className="size-4" aria-hidden="true" />
                )}
              </button>
              {isDesktop ? (
                <button
                  type="button"
                  className="inline-flex size-10 shrink-0 items-center justify-center rounded-lg text-muted-foreground transition-colors hover:bg-sidebar-accent/70 hover:text-sidebar-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
                  aria-label={t('sidebar.collapse')}
                  aria-expanded={!desktopCollapsed}
                  title={t('sidebar.collapse')}
                  onClick={toggleDesktopCollapsed}
                >
                  <PanelLeftClose className="size-4" aria-hidden="true" />
                </button>
              ) : (
                <DialogPrimitive.Close
                  className="-me-0.5 inline-flex size-11 shrink-0 items-center justify-center rounded-lg text-muted-foreground transition-colors hover:bg-sidebar-accent/60 hover:text-sidebar-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
                  aria-label={t('app.closeNavigation')}
                >
                  <X className="size-4" aria-hidden="true" />
                </DialogPrimitive.Close>
              )}
            </div>
          )}
        </div>

        {showAccountSwitcher && activeAccount ? (
          <div className={collapsed ? 'px-2 pt-1 pb-2' : 'px-2.5 pt-1 pb-2'}>
            <AccountSwitcher collapsed={collapsed} />
          </div>
        ) : null}

        <div
          className={
            collapsed
              ? 'min-h-0 flex-1 overflow-y-auto overflow-x-hidden px-2 py-2'
              : 'min-h-0 flex-1 overflow-y-auto px-3 py-3'
          }
        >
          <nav aria-label={t('app.primaryNavigation')}>
            <div className={collapsed ? 'grid gap-2' : 'grid gap-3'}>
              <ul className={collapsed ? 'grid gap-1' : 'grid gap-0.5'}>
                {coreNavItems.map((item) => {
                  const active = isActive(item.href);
                  const ItemIcon = item.icon;
                  const ariaLabel = notificationLinkAriaLabel(item);
                  const isNotifications = normalizePath(item.href) === '/notifications';
                  return (
                    <li key={item.id}>
                      <RailTooltip label={ariaLabel} enabled={collapsed}>
                        <Link
                          href={item.href}
                          aria-current={active ? 'page' : undefined}
                          aria-label={collapsed ? ariaLabel : undefined}
                          title={collapsed ? ariaLabel : undefined}
                          className={navLinkClass(active, collapsed)}
                        >
                          {!collapsed && active ? (
                            <span
                              className="absolute inset-y-2.5 start-0.5 w-[2.5px] rounded-full bg-primary"
                              aria-hidden="true"
                            />
                          ) : null}
                          <ItemIcon
                            className={cn(
                              'size-4 shrink-0',
                              active ? 'text-primary' : 'text-muted-foreground',
                            )}
                            aria-hidden="true"
                          />
                          {!collapsed ? <span className="truncate">{item.label}</span> : null}
                          {!collapsed && isNotifications && unreadNotificationsCount > 0 ? (
                            <span className="ms-auto inline-flex min-w-5 items-center justify-center rounded-full bg-primary px-1.5 py-0.5 text-[11px] font-semibold leading-none text-primary-foreground tabular-nums">
                              {notificationBadgeText}
                            </span>
                          ) : collapsed && isNotifications && unreadNotificationsCount > 0 ? (
                            <span className="absolute end-0.5 top-0.5 inline-flex min-w-4 items-center justify-center rounded-full bg-primary px-1 text-[10px] font-semibold leading-4 text-primary-foreground tabular-nums">
                              {compactNotificationBadgeText}
                            </span>
                          ) : null}
                        </Link>
                      </RailTooltip>
                    </li>
                  );
                })}
              </ul>

              {primaryCollapsibleGroups.map((group) => (
                <div
                  key={group.id}
                  className={
                    collapsed
                      ? 'grid gap-1 border-t border-sidebar-border/70 pt-2'
                      : 'grid gap-1 border-t border-sidebar-border/60 pt-2'
                  }
                >
                  {renderNavGroup(group, surfaceId, collapsed)}
                </div>
              ))}
            </div>
          </nav>

          {adminGroup ? (
            <nav
              className={
                collapsed
                  ? 'mt-2 grid gap-1 border-t border-sidebar-border/70 pt-2'
                  : 'mt-3 grid gap-1 border-t border-sidebar-border/80 pt-2.5'
              }
              aria-label={t('nav.platformAdmin')}
              data-testid="platform-admin-nav"
            >
              {renderNavGroup(adminGroup, surfaceId, collapsed)}
            </nav>
          ) : null}
        </div>

        {collapsed ? (
          <>
            {showUpgradeCue ? (
              <div className="flex justify-center px-2 pb-2">
                <RailTooltip label={t('sidebar.upgrade.cta')} enabled={true}>
                  <Link
                    href="/billing/plans"
                    aria-label={t('sidebar.upgrade.cta')}
                    title={t('sidebar.upgrade.cta')}
                    className="mx-auto flex size-10 shrink-0 items-center justify-center rounded-lg border border-sidebar-border/90 bg-background/70 text-primary transition-colors hover:bg-sidebar-accent/70 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
                  >
                    <Sparkles className="size-4 shrink-0" aria-hidden="true" />
                  </Link>
                </RailTooltip>
              </div>
            ) : null}

            <div className="flex flex-col items-center gap-1.5 border-t border-sidebar-border/80 px-2 py-2.5">
              {supportNavItems.map((item) => {
                const active = isActive(item.href);
                const ItemIcon = item.icon;
                return (
                  <RailTooltip key={item.id} label={item.label} enabled={true}>
                    <Link
                      href={item.href}
                      aria-current={active ? 'page' : undefined}
                      aria-label={item.label}
                      title={item.label}
                      className={navLinkClass(active, true, true)}
                    >
                      <ItemIcon
                        className={cn(
                          'size-4 shrink-0',
                          active ? 'text-primary' : 'text-muted-foreground',
                        )}
                        aria-hidden="true"
                      />
                    </Link>
                  </RailTooltip>
                );
              })}

              <RailTooltip
                label={resolvedTheme === 'dark' ? t('common.theme.light') : t('common.theme.dark')}
                enabled={true}
              >
                <button
                  type="button"
                  className="mx-auto inline-flex size-10 shrink-0 items-center justify-center rounded-lg text-muted-foreground transition-colors hover:bg-sidebar-accent/70 hover:text-sidebar-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
                  aria-label={t('common.theme.toggle')}
                  title={resolvedTheme === 'dark' ? t('common.theme.light') : t('common.theme.dark')}
                  onClick={toggleTheme}
                >
                  {resolvedTheme === 'dark' ? (
                    <Sun className="size-4" aria-hidden="true" />
                  ) : (
                    <Moon className="size-4" aria-hidden="true" />
                  )}
                </button>
              </RailTooltip>

              {user ? <UserMenu collapsed={true} /> : null}
            </div>
          </>
        ) : (
          <>
            {showUpgradeCue ? (
              <div className="px-3 pb-2">
                <div className="rounded-lg border border-sidebar-border/90 bg-background/70 p-2.5">
                  <div className="flex items-start justify-between gap-2">
                    <div className="flex min-w-0 items-center gap-1.5 pt-0.5">
                      <Sparkles className="size-3.5 shrink-0 text-primary" aria-hidden="true" />
                      <p className="text-xs font-semibold leading-snug text-sidebar-foreground">
                        {t('sidebar.upgrade.title')}
                      </p>
                    </div>
                    <button
                      type="button"
                      className="-me-1.5 -mt-1.5 inline-flex size-8 shrink-0 items-center justify-center rounded-md text-muted-foreground transition-colors hover:bg-sidebar-accent/70 hover:text-sidebar-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
                      aria-label={t('sidebar.upgrade.dismiss')}
                      title={t('sidebar.upgrade.dismiss')}
                      onClick={dismissUpgradeCue}
                    >
                      <X className="size-3.5" aria-hidden="true" />
                    </button>
                  </div>
                  <p className="mt-1 text-[11px] leading-snug text-muted-foreground">
                    {t('sidebar.upgrade.description')}
                  </p>
                  <Link
                    href="/billing/plans"
                    className="mt-2.5 flex min-h-9 w-full items-center justify-center rounded-md bg-primary px-3 text-xs font-medium text-primary-foreground transition-colors hover:bg-primary/90 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
                  >
                    {t('sidebar.upgrade.cta')}
                  </Link>
                </div>
              </div>
            ) : null}

            {supportNavItems.length > 0 ? (
              <div className="px-3 pb-2">
                <ul className="grid gap-0.5">
                  {supportNavItems.map((item) => {
                    const active = isActive(item.href);
                    const ItemIcon = item.icon;
                    return (
                      <li key={item.id}>
                        <Link
                          href={item.href}
                          aria-current={active ? 'page' : undefined}
                          className={navLinkClass(active, false, true)}
                        >
                          {active ? (
                            <span
                              className="absolute inset-y-2.5 start-0.5 w-[2.5px] rounded-full bg-primary"
                              aria-hidden="true"
                            />
                          ) : null}
                          <ItemIcon
                            className={cn(
                              'size-4 shrink-0',
                              active ? 'text-primary' : 'text-muted-foreground',
                            )}
                            aria-hidden="true"
                          />
                          <span className="truncate">{item.label}</span>
                        </Link>
                      </li>
                    );
                  })}
                </ul>
              </div>
            ) : null}

            {user ? (
              <div className="border-t border-sidebar-border/80 p-2.5">
                <UserMenu />
              </div>
            ) : null}
          </>
        )}
      </>
    );
  }

  return (
    <>
      <div className="sticky top-0 z-20 flex min-h-14 items-center justify-between gap-3 border-b border-sidebar-border/80 bg-sidebar px-3 text-sidebar-foreground md:hidden">
        <Link
          href={brandHref}
          className="inline-flex min-h-11 min-w-0 items-center gap-2 rounded-lg px-1 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
        >
          <span
            className="flex size-7 shrink-0 items-center justify-center rounded-lg bg-primary text-xs font-semibold text-primary-foreground"
            aria-hidden="true"
          >
            {brandInitial}
          </span>
          <span className="truncate text-sm font-semibold tracking-tight text-sidebar-foreground">
            {shell.appName}
          </span>
        </Link>
        <button
          ref={menuButtonRef}
          type="button"
          className="inline-flex min-h-11 min-w-11 shrink-0 items-center justify-center rounded-lg text-sidebar-foreground transition-colors hover:bg-sidebar-accent/60 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
          aria-expanded={mobileOpen}
          aria-controls="app-sidebar"
          aria-haspopup="dialog"
          aria-label={t('app.toggleNavigation')}
          onClick={() => setMobileOpen(true)}
        >
          <Menu className="size-5" aria-hidden="true" />
        </button>
      </div>

      <aside
        className={cn(
          'hidden bg-sidebar text-sidebar-foreground md:sticky md:top-0 md:flex md:h-dvh md:shrink-0 md:flex-col md:transition-[width] md:duration-200 md:ease-out',
          desktopCollapsed ? 'md:w-[4.25rem]' : 'md:w-64',
          className,
        )}
      >
        {renderSidebarBody('desktop')}
      </aside>

      <DialogPrimitive.Root open={mobileOpen} onOpenChange={setMobileOpen}>
        <DialogPrimitive.Portal>
          <DialogPrimitive.Overlay className="fixed inset-0 z-50 bg-overlay" />
          <DialogPrimitive.Content
            id="app-sidebar"
            className="fixed inset-y-0 start-0 z-50 flex w-[min(18rem,86vw)] flex-col border-e border-sidebar-border bg-sidebar text-sidebar-foreground shadow-lg focus:outline-none"
            onCloseAutoFocus={(event) => {
              event.preventDefault();
              menuButtonRef.current?.focus();
            }}
          >
            <DialogPrimitive.Title className="sr-only">{shell.appName}</DialogPrimitive.Title>
            <DialogPrimitive.Description className="sr-only">
              {t('app.primaryNavigation')}
            </DialogPrimitive.Description>
            {renderSidebarBody('mobile')}
          </DialogPrimitive.Content>
        </DialogPrimitive.Portal>
      </DialogPrimitive.Root>
    </>
  );
}

export default AppSidebar;
