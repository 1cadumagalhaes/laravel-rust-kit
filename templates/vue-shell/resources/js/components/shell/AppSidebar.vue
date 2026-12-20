<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref, watch, type Component } from 'vue';
import { Link } from '@inertiajs/vue3';
import {
  Bell,
  Building2,
  ClipboardList,
  CreditCard,
  Globe,
  Home,
  KeyRound,
  LayoutDashboard,
  LayoutGrid,
  Lock,
  Mail,
  Menu,
  Palette,
  Receipt,
  Settings,
  ShieldCheck,
  User,
  Users,
  X,
} from 'lucide-vue-next';
import Button from '@/components/ui/Button.vue';
import { useI18n } from '@/composables/useI18n';
import { useShell } from '@/composables/useShell';
import { cn } from '@/lib/utils';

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
  mail: Mail,
  'credit-card': CreditCard,
  receipt: Receipt,
  payments: Receipt,
  key: KeyRound,
  'key-round': KeyRound,
  globe: Globe,
  bell: Bell,
  lock: Lock,
  clipboard: ClipboardList,
};

const props = withDefaults(
  defineProps<{
    class?: string;
  }>(),
  { class: undefined },
);

const FALLBACK_ICON: Component = LayoutGrid;

const { page, shell, sortedNavigation } = useShell();
const { t } = useI18n();

const mobileOpen = ref(false);

function resolveIcon(name: string): Component {
  const key = name.trim().toLowerCase();
  return ICONS[key] ?? FALLBACK_ICON;
}

function normalizePath(rawUrl: string): string {
  const path = rawUrl.split('?')[0] ?? '/';
  const trimmed = path.replace(/\/+$/, '');
  return trimmed === '' ? '/' : trimmed;
}

function isActive(href: string): boolean {
  const current = normalizePath(page.url ?? '/');
  const target = normalizePath(href);
  return current === target || (target !== '/' && current.startsWith(`${target}/`));
}

function closeDrawer(): void {
  mobileOpen.value = false;
}

function onKeydown(event: KeyboardEvent): void {
  if (event.key === 'Escape' && mobileOpen.value) {
    closeDrawer();
  }
}

watch(
  () => page.url,
  () => {
    closeDrawer();
  },
);

onMounted(() => {
  window.addEventListener('keydown', onKeydown);
});

onBeforeUnmount(() => {
  window.removeEventListener('keydown', onKeydown);
});
</script>

<template>
  <div
    class="flex items-center justify-between gap-3 border-b border-border bg-card px-4 py-2 md:hidden"
  >
    <Link href="/" class="truncate text-base font-semibold tracking-tight text-foreground">
      {{ shell.appName }}
    </Link>
    <Button
      variant="outline"
      size="icon"
      :aria-expanded="mobileOpen"
      aria-controls="app-sidebar"
      :aria-label="mobileOpen ? t('app.closeNavigation') : t('app.toggleNavigation')"
      @click="mobileOpen = !mobileOpen"
    >
      <X v-if="mobileOpen" class="size-5" aria-hidden="true" />
      <Menu v-else class="size-5" aria-hidden="true" />
    </Button>
  </div>

  <div
    v-if="mobileOpen"
    class="fixed inset-0 z-30 bg-overlay md:hidden"
    aria-hidden="true"
    @click="closeDrawer"
  />

  <aside
    id="app-sidebar"
    :class="
      cn(
        'fixed inset-y-0 start-0 z-40 flex w-64 max-w-[85vw] flex-col border-e border-border bg-card transition-transform duration-200 md:static md:z-auto md:visible md:w-64 md:translate-x-0 md:shrink-0',
        mobileOpen ? 'visible translate-x-0' : 'invisible -translate-x-full rtl:translate-x-full',
        props.class,
      )
    "
  >
    <div class="flex min-h-16 items-center justify-between gap-2 border-b border-border px-4">
      <Link
        href="/"
        class="truncate rounded-md text-base font-semibold tracking-tight text-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
      >
        {{ shell.appName }}
      </Link>
      <Button
        variant="ghost"
        size="icon"
        class="md:hidden"
        :aria-label="t('app.closeNavigation')"
        @click="closeDrawer"
      >
        <X class="size-5" aria-hidden="true" />
      </Button>
    </div>

    <nav class="flex-1 overflow-y-auto px-3 py-4" :aria-label="t('app.primaryNavigation')">
      <ul class="grid gap-1">
        <li v-for="item in sortedNavigation" :key="item.id">
          <Link
            :href="item.href"
            :aria-current="isActive(item.href) ? 'page' : undefined"
            :class="
              cn(
                'flex min-h-10 items-center gap-3 rounded-md px-3 py-2 text-sm font-medium transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background',
                isActive(item.href)
                  ? 'bg-primary/10 text-primary'
                  : 'text-muted-foreground hover:bg-accent hover:text-accent-foreground',
              )
            "
          >
            <component :is="resolveIcon(item.icon)" class="size-4 shrink-0" aria-hidden="true" />
            <span class="truncate">{{ item.label }}</span>
          </Link>
        </li>
      </ul>
    </nav>
  </aside>
</template>
