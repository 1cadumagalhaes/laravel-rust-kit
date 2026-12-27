<script lang="ts">
import { registerMessages } from '@/lib/i18n';
import { sidebarEnMessages, sidebarPtBrMessages } from '@/lib/i18n-sidebar';

registerMessages('en', { ...sidebarEnMessages });
registerMessages('pt-BR', { ...sidebarPtBrMessages });
</script>

<script setup lang="ts">
import {
  computed,
  defineComponent,
  h,
  onMounted,
  onUnmounted,
  ref,
  watch,
  type Component,
  type PropType,
} from 'vue';
import { Link } from '@inertiajs/vue3';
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
} from 'lucide-vue-next';
import {
  DialogClose,
  DialogContent,
  DialogDescription,
  DialogOverlay,
  DialogPortal,
  DialogRoot,
  DialogTitle,
  TooltipContent,
  TooltipPortal,
  TooltipProvider,
  TooltipRoot,
  TooltipTrigger,
} from 'reka-ui';
import AccountSwitcher from '@/components/shell/AccountSwitcher.vue';
import UserMenu from '@/components/shell/UserMenu.vue';
import { useI18n } from '@/composables/useI18n';
import { useShell } from '@/composables/useShell';
import { useTheme } from '@/composables/useTheme';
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

const ICONS: Record<string, Component> = {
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
  icon: Component;
}

interface CollapsibleNavGroup {
  id: CollapsibleGroupId;
  label: string;
  icon: Component;
  items: NavLinkItem[];
  hasActive: boolean;
}

const props = withDefaults(
  defineProps<{
    class?: string;
  }>(),
  { class: undefined },
);

const FALLBACK_ICON: Component = LayoutGrid;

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

const notificationBadgeText = computed(() =>
  unreadNotificationsCount.value > 99 ? '99+' : String(unreadNotificationsCount.value),
);
const compactNotificationBadgeText = computed(() =>
  unreadNotificationsCount.value > 9 ? '9+' : String(unreadNotificationsCount.value),
);

const mobileOpen = ref(false);
const menuButton = ref<HTMLButtonElement | null>(null);
const desktopCollapsed = ref<boolean>(readStoredCollapsed());
const upgradeDismissed = ref<boolean>(readStoredUpgradeDismissed());
const groupOpen = ref<Record<CollapsibleGroupId, boolean>>(readStoredGroupOpen());

function dismissUpgradeCue(): void {
  upgradeDismissed.value = true;
  writeStoredUpgradeDismissed(true);
}

function isSurfaceCollapsed(surfaceId: string): boolean {
  return surfaceId === 'desktop' && desktopCollapsed.value;
}

function toggleDesktopCollapsed(): void {
  desktopCollapsed.value = !desktopCollapsed.value;
  writeStoredCollapsed(desktopCollapsed.value);
}

function toggleGroup(id: CollapsibleGroupId): void {
  groupOpen.value = { ...groupOpen.value, [id]: !groupOpen.value[id] };
  writeStoredGroupOpen(groupOpen.value);
}

function groupPanelId(surfaceId: string, groupId: CollapsibleGroupId): string {
  return `sidebar-group-${surfaceId}-${groupId}`;
}

function groupToggleAriaLabel(group: CollapsibleNavGroup, isOpen: boolean, collapsed: boolean): string {
  if (collapsed) {
    return t('sidebar.group.itemCount', { group: group.label, count: group.items.length });
  }
  return t(isOpen ? 'sidebar.group.collapse' : 'sidebar.group.expand', { group: group.label });
}

const brandHref = computed(() => (user.value ? '/dashboard' : '/'));

const brandInitial = computed(() => {
  const letter = shell.value.appName.trim().charAt(0);
  return letter === '' ? 'K' : letter.toUpperCase();
});

function resolveIcon(name: string): Component {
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

function resolveItemLabel(item: NavItemDto): string {
  const path = normalizePath(item.href);
  if (path === '/chat') {
    const key =
      extractQueryParam(item.href, 'mode') === 'support'
        ? 'chat.supportNavLabel'
        : 'chat.navLabel';
    return translateChat(shell.value.locale, key) || item.label;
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

const hasStandaloneInvitations = computed(() =>
  sortedNavigation.value.some((item) => {
    const path = normalizePath(item.href);
    const id = item.id.toLowerCase();
    return path.startsWith('/organizations/invitations') || id.includes('invitation');
  }),
);

const adminRootPath = computed<string>(() => {
  if (adminNavigation.value.length === 0) {
    return '/admin';
  }
  const sorted = [...adminNavigation.value].sort((left, right) => {
    const leftPath = normalizePath(left.href);
    const rightPath = normalizePath(right.href);
    return leftPath.length - rightPath.length || left.order - right.order;
  });
  const root = sorted[0];
  return root ? normalizePath(root.href) : '/admin';
});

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
    return !hasStandaloneInvitations.value && pathMatches(current, '/organizations/invitations');
  }
  if (target === adminRootPath.value) {
    return current === adminRootPath.value;
  }
  return pathMatches(current, target);
}

interface RankedNavItem {
  rank: number;
  index: number;
  item: NavLinkItem;
}

const partitionedNavigation = computed(() => {
  const core: RankedNavItem[] = [];
  const workspace: RankedNavItem[] = [];
  const account: RankedNavItem[] = [];
  const support: NavLinkItem[] = [];

  let hasDashboard = false;
  let hasProfile = false;
  let hasAppearance = false;

  sortedNavigation.value.forEach((entry, index) => {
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

  if (user.value) {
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
});

const coreNavItems = computed<NavLinkItem[]>(() => partitionedNavigation.value.core);
const supportNavItems = computed<NavLinkItem[]>(() => partitionedNavigation.value.support);

const adminNavItems = computed<NavLinkItem[]>(() => {
  const ranked: RankedNavItem[] = adminNavigation.value.map((item, index) => ({
    rank: adminRank(normalizePath(item.href)),
    index,
    item: toNavLinkItem(item, 'admin-'),
  }));
  ranked.sort((left, right) => left.rank - right.rank || left.index - right.index);
  return ranked.map((entry) => entry.item);
});

const hasBillingModule = computed(
  () =>
    (shell.value.installedModules ?? []).includes('billing') ||
    sortedNavigation.value.some((i) => pathMatches(normalizePath(i.href), '/billing')),
);

const hasPaidPlan = computed(() => {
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
});

const isOnBillingRoute = computed(() => pathMatches(normalizePath(page.url ?? '/'), '/billing'));

const showUpgradeCue = computed(
  () =>
    Boolean(user.value) &&
    hasBillingModule.value &&
    !hasPaidPlan.value &&
    !isOnBillingRoute.value &&
    !upgradeDismissed.value,
);

const primaryCollapsibleGroups = computed<CollapsibleNavGroup[]>(() => {
  const groups: CollapsibleNavGroup[] = [];
  if (partitionedNavigation.value.workspace.length > 0) {
    const items = partitionedNavigation.value.workspace;
    groups.push({
      id: 'workspace',
      label: t('sidebar.group.workspace'),
      icon: Building2,
      items,
      hasActive: items.some((item) => isActive(item.href)),
    });
  }
  if (partitionedNavigation.value.account.length > 0) {
    const items = partitionedNavigation.value.account;
    groups.push({
      id: 'account',
      label: t('sidebar.group.account'),
      icon: Settings,
      items,
      hasActive: items.some((item) => isActive(item.href)),
    });
  }
  return groups;
});

const adminGroup = computed<CollapsibleNavGroup | null>(() => {
  if (adminNavItems.value.length === 0) {
    return null;
  }
  return {
    id: 'admin',
    label: t('sidebar.group.admin'),
    icon: ShieldCheck,
    items: adminNavItems.value,
    hasActive: adminNavItems.value.some((item) => isActive(item.href)),
  };
});

function expandActiveGroup(): void {
  const allGroups: CollapsibleNavGroup[] = [...primaryCollapsibleGroups.value];
  if (adminGroup.value) {
    allGroups.push(adminGroup.value);
  }
  const updates: Partial<Record<CollapsibleGroupId, boolean>> = {};
  let changed = false;
  for (const group of allGroups) {
    if (group.hasActive && !groupOpen.value[group.id]) {
      updates[group.id] = true;
      changed = true;
    }
  }
  if (changed) {
    groupOpen.value = { ...groupOpen.value, ...updates };
  }
}

watch(
  () => page.url,
  () => {
    mobileOpen.value = false;
    expandActiveGroup();
  },
  { immediate: true },
);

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

onMounted(() => {
  if (typeof window !== 'undefined') {
    window.addEventListener('keydown', handleGlobalKeydown);
  }
});

onUnmounted(() => {
  if (typeof window !== 'undefined') {
    window.removeEventListener('keydown', handleGlobalKeydown);
  }
});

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

function notificationLinkAriaLabel(item: NavLinkItem): string {
  if (normalizePath(item.href) === '/notifications' && unreadNotificationsCount.value > 0) {
    return `${item.label} (${notificationBadgeText.value})`;
  }
  return item.label;
}

const RailTooltip = defineComponent({
  name: 'AppSidebarRailTooltip',
  props: {
    label: { type: String, required: true },
    enabled: { type: Boolean, default: false },
  },
  setup(tooltipProps, { slots }) {
    return () => {
      if (!tooltipProps.enabled) {
        return slots.default?.() ?? null;
      }
      return h(TooltipRoot, null, {
        default: () => [
          h(TooltipTrigger, { asChild: true }, { default: () => slots.default?.() }),
          h(TooltipPortal, null, {
            default: () =>
              h(
                TooltipContent,
                {
                  side: 'right',
                  sideOffset: 8,
                  class:
                    'z-50 rounded-md border border-border bg-popover px-2.5 py-1.5 text-xs font-medium text-popover-foreground shadow-sm',
                },
                { default: () => tooltipProps.label },
              ),
          }),
        ],
      });
    };
  },
});

const MobileDrawer = defineComponent({
  name: 'AppSidebarMobileDrawer',
  props: {
    open: { type: Boolean, default: false },
    contentId: { type: String, default: 'app-sidebar' },
    title: { type: String, default: '' },
    description: { type: String, default: '' },
    onUpdateOpen: {
      type: Function as PropType<(value: boolean) => void>,
      default: undefined,
    },
    onRestoreFocus: {
      type: Function as PropType<() => void>,
      default: undefined,
    },
  },
  setup(drawerProps, { slots }) {
    return () =>
      h(
        DialogRoot,
        {
          open: drawerProps.open,
          'onUpdate:open': (value: boolean) => drawerProps.onUpdateOpen?.(value),
        },
        () =>
          h(DialogPortal, null, () => [
            h(DialogOverlay, { class: 'fixed inset-0 z-50 bg-overlay' }),
            h(
              DialogContent,
              {
                id: drawerProps.contentId,
                class:
                  'fixed inset-y-0 start-0 z-50 flex w-[min(18rem,86vw)] flex-col border-e border-sidebar-border bg-sidebar text-sidebar-foreground shadow-lg focus:outline-none',
                onCloseAutoFocus: (event: Event) => {
                  if (drawerProps.onRestoreFocus) {
                    event.preventDefault();
                    drawerProps.onRestoreFocus();
                  }
                },
              },
              () => [
                h(DialogTitle, { class: 'sr-only' }, () => drawerProps.title),
                h(DialogDescription, { class: 'sr-only' }, () => drawerProps.description),
                slots.default?.(),
              ],
            ),
          ]),
      );
  },
});

const surfaces = computed<
  Array<{
    id: 'desktop' | 'mobile';
    component: string | Component;
    props: Record<string, unknown>;
  }>
>(() => [
  {
    id: 'desktop',
    component: 'aside',
    props: {
      class: cn(
        'hidden bg-sidebar text-sidebar-foreground md:sticky md:top-0 md:flex md:h-dvh md:shrink-0 md:flex-col md:transition-[width] md:duration-200 md:ease-out',
        desktopCollapsed.value ? 'md:w-[4.25rem]' : 'md:w-64',
        props.class,
      ),
    },
  },
  {
    id: 'mobile',
    component: MobileDrawer,
    props: {
      open: mobileOpen.value,
      contentId: 'app-sidebar',
      title: shell.value.appName,
      description: t('app.primaryNavigation'),
      onUpdateOpen: (value: boolean) => {
        mobileOpen.value = value;
      },
      onRestoreFocus: () => {
        menuButton.value?.focus();
      },
    },
  },
]);
</script>

<template>
  <TooltipProvider :delay-duration="150">
    <div
      class="sticky top-0 z-20 flex min-h-14 items-center justify-between gap-3 border-b border-sidebar-border/80 bg-sidebar px-3 text-sidebar-foreground md:hidden"
    >
      <Link
        :href="brandHref"
        class="inline-flex min-h-11 min-w-0 items-center gap-2 rounded-lg px-1 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
      >
        <span
          class="flex size-7 shrink-0 items-center justify-center rounded-lg bg-primary text-xs font-semibold text-primary-foreground"
          aria-hidden="true"
        >
          {{ brandInitial }}
        </span>
        <span class="truncate text-sm font-semibold tracking-tight text-sidebar-foreground">
          {{ shell.appName }}
        </span>
      </Link>
      <button
        ref="menuButton"
        type="button"
        class="inline-flex min-h-11 min-w-11 shrink-0 items-center justify-center rounded-lg text-sidebar-foreground transition-colors hover:bg-sidebar-accent/60 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
        :aria-expanded="mobileOpen"
        aria-controls="app-sidebar"
        aria-haspopup="dialog"
        :aria-label="t('app.toggleNavigation')"
        @click="mobileOpen = true"
      >
        <Menu class="size-5" aria-hidden="true" />
      </button>
    </div>

    <template v-for="surface in surfaces" :key="surface.id">
      <component :is="surface.component" v-bind="surface.props">
        <div
          :class="
            isSurfaceCollapsed(surface.id)
              ? 'flex flex-col items-center gap-1.5 px-2 pt-2.5 pb-1.5'
              : 'flex min-h-14 items-center justify-between gap-1.5 px-3 pt-2.5 pb-1.5'
          "
        >
          <RailTooltip :label="shell.appName" :enabled="isSurfaceCollapsed(surface.id)">
            <Link
              :href="brandHref"
              :aria-label="isSurfaceCollapsed(surface.id) ? shell.appName : undefined"
              :title="isSurfaceCollapsed(surface.id) ? shell.appName : undefined"
              :class="
                isSurfaceCollapsed(surface.id)
                  ? 'mx-auto flex size-10 shrink-0 items-center justify-center rounded-lg transition-colors hover:bg-sidebar-accent/60 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring'
                  : 'inline-flex min-h-10 min-w-0 flex-1 items-center gap-2.5 rounded-lg px-1 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring'
              "
            >
              <span
                class="flex size-7 shrink-0 items-center justify-center rounded-lg bg-primary text-xs font-semibold text-primary-foreground shadow-2xs"
                aria-hidden="true"
              >
                {{ brandInitial }}
              </span>
              <span
                v-if="!isSurfaceCollapsed(surface.id)"
                class="truncate text-sm font-semibold tracking-tight text-sidebar-foreground"
              >
                {{ shell.appName }}
              </span>
            </Link>
          </RailTooltip>

          <RailTooltip
            v-if="surface.id === 'desktop' && isSurfaceCollapsed(surface.id)"
            :label="t('sidebar.expand')"
            :enabled="true"
          >
            <button
              type="button"
              class="mx-auto inline-flex size-10 shrink-0 items-center justify-center rounded-lg text-muted-foreground transition-colors hover:bg-sidebar-accent/70 hover:text-sidebar-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
              :aria-label="t('sidebar.expand')"
              :aria-expanded="!desktopCollapsed"
              :title="t('sidebar.expand')"
              @click="toggleDesktopCollapsed"
            >
              <PanelLeftOpen class="size-4" aria-hidden="true" />
            </button>
          </RailTooltip>

          <div v-else class="flex shrink-0 items-center gap-0.5">
            <button
              type="button"
              class="inline-flex size-10 shrink-0 items-center justify-center rounded-lg text-muted-foreground transition-colors hover:bg-sidebar-accent/70 hover:text-sidebar-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
              :aria-label="t('common.theme.toggle')"
              :title="resolvedTheme === 'dark' ? t('common.theme.light') : t('common.theme.dark')"
              @click="toggleTheme"
            >
              <Sun v-if="resolvedTheme === 'dark'" class="size-4" aria-hidden="true" />
              <Moon v-else class="size-4" aria-hidden="true" />
            </button>
            <button
              v-if="surface.id === 'desktop'"
              type="button"
              class="inline-flex size-10 shrink-0 items-center justify-center rounded-lg text-muted-foreground transition-colors hover:bg-sidebar-accent/70 hover:text-sidebar-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
              :aria-label="t('sidebar.collapse')"
              :aria-expanded="!desktopCollapsed"
              :title="t('sidebar.collapse')"
              @click="toggleDesktopCollapsed"
            >
              <PanelLeftClose class="size-4" aria-hidden="true" />
            </button>
            <DialogClose
              v-if="surface.id === 'mobile'"
              class="-me-0.5 inline-flex size-11 shrink-0 items-center justify-center rounded-lg text-muted-foreground transition-colors hover:bg-sidebar-accent/60 hover:text-sidebar-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
              :aria-label="t('app.closeNavigation')"
            >
              <X class="size-4" aria-hidden="true" />
            </DialogClose>
          </div>
        </div>

        <div
          v-if="showAccountSwitcher && activeAccount"
          :class="isSurfaceCollapsed(surface.id) ? 'px-2 pt-1 pb-2' : 'px-2.5 pt-1 pb-2'"
        >
          <AccountSwitcher :collapsed="isSurfaceCollapsed(surface.id)" />
        </div>

        <div
          :class="
            isSurfaceCollapsed(surface.id)
              ? 'min-h-0 flex-1 overflow-y-auto overflow-x-hidden px-2 py-2'
              : 'min-h-0 flex-1 overflow-y-auto px-3 py-3'
          "
        >
          <nav :aria-label="t('app.primaryNavigation')">
            <div :class="isSurfaceCollapsed(surface.id) ? 'grid gap-2' : 'grid gap-3'">
              <!-- Group: core (pinned open, always visible, no collapse chrome) -->
              <ul :class="isSurfaceCollapsed(surface.id) ? 'grid gap-1' : 'grid gap-0.5'">
                <li v-for="item in coreNavItems" :key="item.id">
                  <RailTooltip
                    :label="notificationLinkAriaLabel(item)"
                    :enabled="isSurfaceCollapsed(surface.id)"
                  >
                    <Link
                      :href="item.href"
                      :aria-current="isActive(item.href) ? 'page' : undefined"
                      :aria-label="
                        isSurfaceCollapsed(surface.id) ? notificationLinkAriaLabel(item) : undefined
                      "
                      :title="
                        isSurfaceCollapsed(surface.id) ? notificationLinkAriaLabel(item) : undefined
                      "
                      :class="navLinkClass(isActive(item.href), isSurfaceCollapsed(surface.id))"
                    >
                      <span
                        v-if="!isSurfaceCollapsed(surface.id) && isActive(item.href)"
                        class="absolute inset-y-2.5 start-0.5 w-[2.5px] rounded-full bg-primary"
                        aria-hidden="true"
                      />
                      <component
                        :is="item.icon"
                        :class="
                          cn(
                            'size-4 shrink-0',
                            isActive(item.href) ? 'text-primary' : 'text-muted-foreground',
                          )
                        "
                        aria-hidden="true"
                      />
                      <span v-if="!isSurfaceCollapsed(surface.id)" class="truncate">
                        {{ item.label }}
                      </span>
                      <span
                        v-if="
                          !isSurfaceCollapsed(surface.id) &&
                          normalizePath(item.href) === '/notifications' &&
                          unreadNotificationsCount > 0
                        "
                        class="ms-auto inline-flex min-w-5 items-center justify-center rounded-full bg-primary px-1.5 py-0.5 text-[11px] font-semibold leading-none text-primary-foreground tabular-nums"
                      >
                        {{ notificationBadgeText }}
                      </span>
                      <span
                        v-else-if="
                          isSurfaceCollapsed(surface.id) &&
                          normalizePath(item.href) === '/notifications' &&
                          unreadNotificationsCount > 0
                        "
                        class="absolute end-0.5 top-0.5 inline-flex min-w-4 items-center justify-center rounded-full bg-primary px-1 text-[10px] font-semibold leading-4 text-primary-foreground tabular-nums"
                      >
                        {{ compactNotificationBadgeText }}
                      </span>
                    </Link>
                  </RailTooltip>
                </li>
              </ul>

              <!-- Collapsible groups: workspace, account -->
              <div
                v-for="group in primaryCollapsibleGroups"
                :key="group.id"
                :class="
                  isSurfaceCollapsed(surface.id)
                    ? 'grid gap-1 border-t border-sidebar-border/70 pt-2'
                    : 'grid gap-1 border-t border-sidebar-border/60 pt-2'
                "
              >
                <RailTooltip
                  :label="t('sidebar.group.itemCount', { group: group.label, count: group.items.length })"
                  :enabled="isSurfaceCollapsed(surface.id)"
                >
                  <button
                    type="button"
                    :aria-expanded="groupOpen[group.id]"
                    :aria-controls="groupPanelId(surface.id, group.id)"
                    :aria-label="
                      groupToggleAriaLabel(group, groupOpen[group.id], isSurfaceCollapsed(surface.id))
                    "
                    :title="
                      isSurfaceCollapsed(surface.id)
                        ? t('sidebar.group.itemCount', { group: group.label, count: group.items.length })
                        : undefined
                    "
                    :class="
                      groupButtonClass(
                        isSurfaceCollapsed(surface.id),
                        groupOpen[group.id],
                        group.hasActive,
                      )
                    "
                    @click="toggleGroup(group.id)"
                  >
                    <component
                      :is="group.icon"
                      :class="
                        cn(
                          'shrink-0',
                          isSurfaceCollapsed(surface.id) ? 'size-4' : 'size-3.5',
                          !groupOpen[group.id] && group.hasActive ? 'text-primary' : '',
                        )
                      "
                      aria-hidden="true"
                    />
                    <span
                      v-if="isSurfaceCollapsed(surface.id) && !groupOpen[group.id] && group.hasActive"
                      class="absolute end-1.5 top-1.5 size-1.5 rounded-full bg-primary"
                      aria-hidden="true"
                    />
                    <template v-if="!isSurfaceCollapsed(surface.id)">
                      <span class="truncate">{{ group.label }}</span>
                      <span
                        v-if="!groupOpen[group.id] && group.hasActive"
                        class="size-1.5 shrink-0 rounded-full bg-primary"
                        aria-hidden="true"
                      />
                      <span
                        class="ms-auto text-[11px] font-medium tabular-nums text-muted-foreground/80"
                      >
                        {{ group.items.length }}
                      </span>
                      <ChevronDown
                        :class="
                          cn(
                            'size-3.5 shrink-0 transition-transform duration-150',
                            groupOpen[group.id] ? 'rotate-0' : '-rotate-90',
                          )
                        "
                        aria-hidden="true"
                      />
                    </template>
                  </button>
                </RailTooltip>

                <ul
                  v-show="groupOpen[group.id]"
                  :id="groupPanelId(surface.id, group.id)"
                  :class="isSurfaceCollapsed(surface.id) ? 'grid gap-1 pt-0.5' : 'grid gap-0.5'"
                >
                  <li v-for="item in group.items" :key="item.id">
                    <RailTooltip :label="item.label" :enabled="isSurfaceCollapsed(surface.id)">
                      <Link
                        :href="item.href"
                        :aria-current="isActive(item.href) ? 'page' : undefined"
                        :aria-label="isSurfaceCollapsed(surface.id) ? item.label : undefined"
                        :title="isSurfaceCollapsed(surface.id) ? item.label : undefined"
                        :class="navLinkClass(isActive(item.href), isSurfaceCollapsed(surface.id))"
                      >
                        <span
                          v-if="!isSurfaceCollapsed(surface.id) && isActive(item.href)"
                          class="absolute inset-y-2.5 start-0.5 w-[2.5px] rounded-full bg-primary"
                          aria-hidden="true"
                        />
                        <component
                          :is="item.icon"
                          :class="
                            cn(
                              'size-4 shrink-0',
                              isActive(item.href) ? 'text-primary' : 'text-muted-foreground',
                            )
                          "
                          aria-hidden="true"
                        />
                        <span v-if="!isSurfaceCollapsed(surface.id)" class="truncate">
                          {{ item.label }}
                        </span>
                      </Link>
                    </RailTooltip>
                  </li>
                </ul>
              </div>
            </div>
          </nav>

          <!-- Group: admin (collapsible, preserve data-testid="platform-admin-nav") -->
          <nav
            v-if="adminGroup"
            :class="
              isSurfaceCollapsed(surface.id)
                ? 'mt-2 grid gap-1 border-t border-sidebar-border/70 pt-2'
                : 'mt-3 grid gap-1 border-t border-sidebar-border/80 pt-2.5'
            "
            :aria-label="t('nav.platformAdmin')"
            data-testid="platform-admin-nav"
          >
            <RailTooltip
              :label="
                t('sidebar.group.itemCount', {
                  group: adminGroup.label,
                  count: adminGroup.items.length,
                })
              "
              :enabled="isSurfaceCollapsed(surface.id)"
            >
              <button
                type="button"
                :aria-expanded="groupOpen.admin"
                :aria-controls="groupPanelId(surface.id, 'admin')"
                :aria-label="
                  groupToggleAriaLabel(
                    adminGroup,
                    groupOpen.admin,
                    isSurfaceCollapsed(surface.id),
                  )
                "
                :title="
                  isSurfaceCollapsed(surface.id)
                    ? t('sidebar.group.itemCount', {
                        group: adminGroup.label,
                        count: adminGroup.items.length,
                      })
                    : undefined
                "
                :class="
                  groupButtonClass(
                    isSurfaceCollapsed(surface.id),
                    groupOpen.admin,
                    adminGroup.hasActive,
                  )
                "
                @click="toggleGroup('admin')"
              >
                <component
                  :is="adminGroup.icon"
                  :class="
                    cn(
                      'shrink-0',
                      isSurfaceCollapsed(surface.id) ? 'size-4' : 'size-3.5',
                      !groupOpen.admin && adminGroup.hasActive ? 'text-primary' : '',
                    )
                  "
                  aria-hidden="true"
                />
                <span
                  v-if="isSurfaceCollapsed(surface.id) && !groupOpen.admin && adminGroup.hasActive"
                  class="absolute end-1.5 top-1.5 size-1.5 rounded-full bg-primary"
                  aria-hidden="true"
                />
                <template v-if="!isSurfaceCollapsed(surface.id)">
                  <span class="truncate">{{ adminGroup.label }}</span>
                  <span
                    v-if="!groupOpen.admin && adminGroup.hasActive"
                    class="size-1.5 shrink-0 rounded-full bg-primary"
                    aria-hidden="true"
                  />
                  <span
                    class="ms-auto text-[11px] font-medium tabular-nums text-muted-foreground/80"
                  >
                    {{ adminGroup.items.length }}
                  </span>
                  <ChevronDown
                    :class="
                      cn(
                        'size-3.5 shrink-0 transition-transform duration-150',
                        groupOpen.admin ? 'rotate-0' : '-rotate-90',
                      )
                    "
                    aria-hidden="true"
                  />
                </template>
              </button>
            </RailTooltip>

            <ul
              v-show="groupOpen.admin"
              :id="groupPanelId(surface.id, 'admin')"
              :class="isSurfaceCollapsed(surface.id) ? 'grid gap-1 pt-0.5' : 'grid gap-0.5'"
            >
              <li v-for="item in adminGroup.items" :key="item.id">
                <RailTooltip :label="item.label" :enabled="isSurfaceCollapsed(surface.id)">
                  <Link
                    :href="item.href"
                    :aria-current="isActive(item.href) ? 'page' : undefined"
                    :aria-label="isSurfaceCollapsed(surface.id) ? item.label : undefined"
                    :title="isSurfaceCollapsed(surface.id) ? item.label : undefined"
                    :class="navLinkClass(isActive(item.href), isSurfaceCollapsed(surface.id))"
                  >
                    <span
                      v-if="!isSurfaceCollapsed(surface.id) && isActive(item.href)"
                      class="absolute inset-y-2.5 start-0.5 w-[2.5px] rounded-full bg-primary"
                      aria-hidden="true"
                    />
                    <component
                      :is="item.icon"
                      :class="
                        cn(
                          'size-4 shrink-0',
                          isActive(item.href) ? 'text-primary' : 'text-muted-foreground',
                        )
                      "
                      aria-hidden="true"
                    />
                    <span v-if="!isSurfaceCollapsed(surface.id)" class="truncate">
                      {{ item.label }}
                    </span>
                  </Link>
                </RailTooltip>
              </li>
            </ul>
          </nav>
        </div>

        <!-- Pinned Support footer + UserMenu -->
        <template v-if="isSurfaceCollapsed(surface.id)">
          <div v-if="showUpgradeCue" class="flex justify-center px-2 pb-2">
            <RailTooltip :label="t('sidebar.upgrade.cta')" :enabled="true">
              <Link
                href="/billing/plans"
                :aria-label="t('sidebar.upgrade.cta')"
                :title="t('sidebar.upgrade.cta')"
                class="mx-auto flex size-10 shrink-0 items-center justify-center rounded-lg border border-sidebar-border/90 bg-background/70 text-primary transition-colors hover:bg-sidebar-accent/70 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
              >
                <Sparkles class="size-4 shrink-0" aria-hidden="true" />
              </Link>
            </RailTooltip>
          </div>

          <div
            class="flex flex-col items-center gap-1.5 border-t border-sidebar-border/80 px-2 py-2.5"
          >
            <RailTooltip
              v-for="item in supportNavItems"
              :key="item.id"
              :label="item.label"
              :enabled="true"
            >
              <Link
                :href="item.href"
                :aria-current="isActive(item.href) ? 'page' : undefined"
                :aria-label="item.label"
                :title="item.label"
                :class="navLinkClass(isActive(item.href), true, true)"
              >
                <component
                  :is="item.icon"
                  :class="
                    cn(
                      'size-4 shrink-0',
                      isActive(item.href) ? 'text-primary' : 'text-muted-foreground',
                    )
                  "
                  aria-hidden="true"
                />
              </Link>
            </RailTooltip>

            <RailTooltip
              :label="resolvedTheme === 'dark' ? t('common.theme.light') : t('common.theme.dark')"
              :enabled="true"
            >
              <button
                type="button"
                class="mx-auto inline-flex size-10 shrink-0 items-center justify-center rounded-lg text-muted-foreground transition-colors hover:bg-sidebar-accent/70 hover:text-sidebar-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
                :aria-label="t('common.theme.toggle')"
                :title="resolvedTheme === 'dark' ? t('common.theme.light') : t('common.theme.dark')"
                @click="toggleTheme"
              >
                <Sun v-if="resolvedTheme === 'dark'" class="size-4" aria-hidden="true" />
                <Moon v-else class="size-4" aria-hidden="true" />
              </button>
            </RailTooltip>

            <UserMenu v-if="user" :collapsed="true" />
          </div>
        </template>

        <template v-else>
          <div v-if="showUpgradeCue" class="px-3 pb-2">
            <div class="rounded-lg border border-sidebar-border/90 bg-background/70 p-2.5">
              <div class="flex items-start justify-between gap-2">
                <div class="flex min-w-0 items-center gap-1.5 pt-0.5">
                  <Sparkles class="size-3.5 shrink-0 text-primary" aria-hidden="true" />
                  <p class="text-xs font-semibold leading-snug text-sidebar-foreground">
                    {{ t('sidebar.upgrade.title') }}
                  </p>
                </div>
                <button
                  type="button"
                  class="-me-1.5 -mt-1.5 inline-flex size-8 shrink-0 items-center justify-center rounded-md text-muted-foreground transition-colors hover:bg-sidebar-accent/70 hover:text-sidebar-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
                  :aria-label="t('sidebar.upgrade.dismiss')"
                  :title="t('sidebar.upgrade.dismiss')"
                  @click="dismissUpgradeCue"
                >
                  <X class="size-3.5" aria-hidden="true" />
                </button>
              </div>
              <p class="mt-1 text-[11px] leading-snug text-muted-foreground">
                {{ t('sidebar.upgrade.description') }}
              </p>
              <Link
                href="/billing/plans"
                class="mt-2.5 flex min-h-9 w-full items-center justify-center rounded-md bg-primary px-3 text-xs font-medium text-primary-foreground transition-colors hover:bg-primary/90 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
              >
                {{ t('sidebar.upgrade.cta') }}
              </Link>
            </div>
          </div>

          <div v-if="supportNavItems.length > 0" class="px-3 pb-2">
            <ul class="grid gap-0.5">
              <li v-for="item in supportNavItems" :key="item.id">
                <Link
                  :href="item.href"
                  :aria-current="isActive(item.href) ? 'page' : undefined"
                  :class="navLinkClass(isActive(item.href), false, true)"
                >
                  <span
                    v-if="isActive(item.href)"
                    class="absolute inset-y-2.5 start-0.5 w-[2.5px] rounded-full bg-primary"
                    aria-hidden="true"
                  />
                  <component
                    :is="item.icon"
                    :class="
                      cn(
                        'size-4 shrink-0',
                        isActive(item.href) ? 'text-primary' : 'text-muted-foreground',
                      )
                    "
                    aria-hidden="true"
                  />
                  <span class="truncate">{{ item.label }}</span>
                </Link>
              </li>
            </ul>
          </div>

          <div v-if="user" class="border-t border-sidebar-border/80 p-2.5">
            <UserMenu />
          </div>
        </template>
      </component>
    </template>
  </TooltipProvider>
</template>
