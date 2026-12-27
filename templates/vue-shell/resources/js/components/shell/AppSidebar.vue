<script setup lang="ts">
import { computed, defineComponent, h, ref, watch, type Component, type PropType } from 'vue';
import { Link } from '@inertiajs/vue3';
import {
  BarChart3,
  Bell,
  Building2,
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
  Receipt,
  ScrollText,
  Settings,
  ShieldCheck,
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
} from 'reka-ui';
import AccountSwitcher from '@/components/shell/AccountSwitcher.vue';
import UserMenu from '@/components/shell/UserMenu.vue';
import { useI18n } from '@/composables/useI18n';
import { useShell } from '@/composables/useShell';
import { useTheme } from '@/composables/useTheme';
import { translateChat } from '@/lib/i18n-chat';
import { cn } from '@/lib/utils';
import type { NavItemDto } from '@/types/generated';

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

const PERSONAL_SETTINGS_PATHS: readonly string[] = [
  '/settings/profile',
  '/settings/security',
  '/settings/appearance',
  '/settings/privacy',
  '/settings/connections',
  '/settings/api-keys',
];
const EXTRA_SETTINGS_PATHS: readonly string[] = [
  '/settings/privacy',
  '/settings/connections',
  '/settings/api-keys',
];
const WORKSPACE_SETTINGS_PATHS: readonly string[] = ['/organizations/settings', '/settings/account'];
const MEMBERS_PATHS: readonly string[] = ['/organizations/members', '/settings/members'];

interface NavLinkItem {
  id: string;
  href: string;
  label: string;
  icon: Component;
}

interface NavSection {
  id: string;
  label?: string;
  items: NavLinkItem[];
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

const notificationBadgeText = computed(() =>
  unreadNotificationsCount.value > 99 ? '99+' : String(unreadNotificationsCount.value),
);

const mobileOpen = ref(false);
const menuButton = ref<HTMLButtonElement | null>(null);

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

function pathMatches(current: string, target: string): boolean {
  return current === target || (target !== '/' && current.startsWith(`${target}/`));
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

function navLinkClass(active: boolean): string {
  return cn(
    'relative flex min-h-11 items-center gap-2.5 rounded-lg px-3 py-2 text-sm transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring md:min-h-10',
    active
      ? 'bg-sidebar-accent font-semibold text-sidebar-accent-foreground'
      : 'font-medium text-muted-foreground hover:bg-sidebar-accent/60 hover:text-sidebar-accent-foreground',
  );
}

const primaryNav = computed<NavLinkItem[]>(() => {
  const items: NavLinkItem[] = [];
  const navigation = sortedNavigation.value;
  const dashboardItem = navigation.find(
    (item) => normalizePath(item.href) === '/dashboard' || item.id.toLowerCase() === 'dashboard',
  );

  if (dashboardItem) {
    items.push({
      id: dashboardItem.id,
      href: dashboardItem.href,
      label: resolveItemLabel(dashboardItem),
      icon: resolveIcon(dashboardItem.icon),
    });
  } else {
    items.push({
      id: 'dashboard',
      href: '/dashboard',
      label: t('nav.dashboard'),
      icon: LayoutDashboard,
    });
  }

  for (const item of navigation) {
    if (dashboardItem && item.id === dashboardItem.id) {
      continue;
    }
    if (
      !dashboardItem &&
      (normalizePath(item.href) === '/dashboard' || item.id.toLowerCase() === 'dashboard')
    ) {
      continue;
    }
    const path = normalizePath(item.href);
    if (PERSONAL_SETTINGS_PATHS.includes(path) || path === '/settings') {
      continue;
    }
    items.push({
      id: item.id,
      href: item.href,
      label: resolveItemLabel(item),
      icon: resolveIcon(item.icon),
    });
  }

  return items;
});

const settingsNav = computed<NavLinkItem[]>(() => {
  if (!user.value) {
    return [];
  }
  const items: NavLinkItem[] = [
    {
      id: 'settings-profile',
      href: '/settings/profile',
      label: t('nav.profile'),
      icon: User,
    },
  ];
  const securityItem = sortedNavigation.value.find(
    (item) =>
      normalizePath(item.href) === '/settings/security' ||
      item.id.toLowerCase().includes('security'),
  );
  if (securityItem) {
    items.push({
      id: 'settings-security',
      href: securityItem.href,
      label: resolveItemLabel(securityItem),
      icon: resolveIcon(securityItem.icon),
    });
  }
  items.push({
    id: 'settings-appearance',
    href: '/settings/appearance',
    label: t('nav.appearance'),
    icon: Palette,
  });
  for (const extraPath of EXTRA_SETTINGS_PATHS) {
    const match = sortedNavigation.value.find(
      (item) => normalizePath(item.href) === extraPath,
    );
    if (match) {
      items.push({
        id: `settings-${match.id}`,
        href: match.href,
        label: resolveItemLabel(match),
        icon: resolveIcon(match.icon),
      });
    }
  }
  return items;
});

const adminNavItems = computed<NavLinkItem[]>(() =>
  adminNavigation.value.map((item) => ({
    id: `admin-${item.id}`,
    href: item.href,
    label: resolveItemLabel(item),
    icon: resolveIcon(item.icon),
  })),
);

const navSections = computed<NavSection[]>(() => {
  const sections: NavSection[] = [{ id: 'primary', items: primaryNav.value }];
  if (settingsNav.value.length > 0) {
    sections.push({ id: 'settings', label: t('nav.settings'), items: settingsNav.value });
  }
  return sections;
});

watch(
  () => page.url,
  () => {
    mobileOpen.value = false;
  },
);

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
    id: string;
    component: string | Component;
    props: Record<string, unknown>;
  }>
>(() => [
  {
    id: 'desktop',
    component: 'aside',
    props: {
      class: cn(
        'hidden bg-sidebar text-sidebar-foreground md:sticky md:top-0 md:flex md:h-dvh md:w-64 md:shrink-0 md:flex-col',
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
      <div class="flex min-h-14 items-center justify-between gap-2 px-3 pt-2.5 pb-1.5">
        <Link
          :href="brandHref"
          class="inline-flex min-h-10 min-w-0 flex-1 items-center gap-2.5 rounded-lg px-1 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
        >
          <span
            class="flex size-7 shrink-0 items-center justify-center rounded-lg bg-primary text-xs font-semibold text-primary-foreground shadow-2xs"
            aria-hidden="true"
          >
            {{ brandInitial }}
          </span>
          <span class="truncate text-sm font-semibold tracking-tight text-sidebar-foreground">
            {{ shell.appName }}
          </span>
        </Link>
        <div class="flex shrink-0 items-center gap-1">
          <button
            type="button"
            class="inline-flex min-h-10 min-w-10 shrink-0 items-center justify-center rounded-lg text-muted-foreground transition-colors hover:bg-sidebar-accent/70 hover:text-sidebar-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring md:min-h-8 md:min-w-8"
            :aria-label="t('common.theme.toggle')"
            :title="resolvedTheme === 'dark' ? t('common.theme.light') : t('common.theme.dark')"
            @click="toggleTheme"
          >
            <Sun v-if="resolvedTheme === 'dark'" class="size-4" aria-hidden="true" />
            <Moon v-else class="size-4" aria-hidden="true" />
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

      <div v-if="showAccountSwitcher && activeAccount" class="px-2.5 pt-1 pb-2">
        <AccountSwitcher />
      </div>

      <div class="min-h-0 flex-1 overflow-y-auto px-3 py-3">
        <nav :aria-label="t('app.primaryNavigation')">
          <div class="grid gap-5">
            <div v-for="section in navSections" :key="section.id" class="grid gap-1">
              <p
                v-if="section.label"
                class="px-2.5 pb-1 text-xs font-medium text-muted-foreground"
              >
                {{ section.label }}
              </p>
              <ul class="grid gap-0.5">
                <li v-for="item in section.items" :key="item.id">
                  <Link
                    :href="item.href"
                    :aria-current="isActive(item.href) ? 'page' : undefined"
                    :class="navLinkClass(isActive(item.href))"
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
                    <span
                      v-if="normalizePath(item.href) === '/notifications' && unreadNotificationsCount > 0"
                      class="ms-auto inline-flex min-w-5 items-center justify-center rounded-full bg-primary px-1.5 py-0.5 text-[11px] font-semibold leading-none text-primary-foreground tabular-nums"
                    >
                      {{ notificationBadgeText }}
                    </span>
                  </Link>
                </li>
              </ul>
            </div>
          </div>
        </nav>

        <nav
          v-if="adminNavItems.length > 0"
          class="mt-5 grid gap-1 border-t border-sidebar-border/80 pt-4"
          :aria-label="t('nav.platformAdmin')"
          data-testid="platform-admin-nav"
        >
          <p class="flex items-center gap-1.5 px-2.5 pb-1 text-xs font-medium text-muted-foreground">
            <span
              class="inline-flex size-4 shrink-0 items-center justify-center rounded bg-muted text-muted-foreground"
              aria-hidden="true"
            >
              <ShieldCheck class="size-3" />
            </span>
            <span class="truncate">{{ t('nav.platformAdmin') }}</span>
          </p>
          <ul class="grid gap-0.5">
            <li v-for="item in adminNavItems" :key="item.id">
              <Link
                :href="item.href"
                :aria-current="isActive(item.href) ? 'page' : undefined"
                :class="navLinkClass(isActive(item.href))"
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
        </nav>
      </div>

      <div v-if="user" class="border-t border-sidebar-border/80 p-2.5">
        <UserMenu />
      </div>
    </component>
  </template>
</template>
