<script setup lang="ts">
import { computed } from 'vue';
import { router } from '@inertiajs/vue3';
import { CircleAlert, MoreHorizontal } from 'lucide-vue-next';
import DropdownMenu from '@/components/ui/DropdownMenu.vue';
import Separator from '@/components/ui/Separator.vue';
import type { DropdownMenuAction } from '@/components/ui/types';
import { useI18n } from '@/composables/useI18n';
import { useShell } from '@/composables/useShell';

const props = withDefaults(
  defineProps<{
    profileUrl?: string;
    securityUrl?: string;
    appearanceUrl?: string;
    logoutUrl?: string;
    /** Render compact circular avatar trigger for collapsed desktop sidebar rail. */
    collapsed?: boolean;
    class?: string;
  }>(),
  {
    profileUrl: '/settings/profile',
    securityUrl: '/settings/security',
    appearanceUrl: '/settings/appearance',
    logoutUrl: '/logout',
    collapsed: false,
    class: undefined,
  },
);

const { user } = useShell();
const { t } = useI18n();

const initials = computed(() => {
  const name = user.value?.name.trim() ?? '';
  if (name !== '') {
    const parts = name.split(/\s+/).filter((part) => part.length > 0);
    const letters = parts.slice(0, 2).map((part) => part.charAt(0).toUpperCase());
    if (letters.length > 0) {
      return letters.join('');
    }
  }
  const email = user.value?.email.trim() ?? '';
  return email === '' ? '?' : email.slice(0, 2).toUpperCase();
});

const actions = computed<DropdownMenuAction[]>(() => [
  { id: 'profile', label: t('user.profile'), href: props.profileUrl },
  { id: 'security', label: t('user.security'), href: props.securityUrl },
  { id: 'appearance', label: t('user.appearance'), href: props.appearanceUrl },
  {
    id: 'logout',
    label: t('user.signOut'),
    method: 'post',
    href: props.logoutUrl,
    destructive: true,
    separatorBefore: true,
  },
]);

function onSelect(id: string): void {
  const action = actions.value.find((entry) => entry.id === id);
  if (!action) {
    return;
  }
  if (action.href === undefined) {
    return;
  }
  if (action.method === 'post') {
    router.post(action.href);
    return;
  }
  router.visit(action.href);
}
</script>

<template>
  <DropdownMenu
    v-if="user"
    :items="actions"
    :side="props.collapsed ? 'right' : 'top'"
    :align="props.collapsed ? 'end' : 'start'"
    :content-class="props.class"
    @select="onSelect"
  >
    <template #trigger>
      <button
        type="button"
        :class="
          props.collapsed
            ? 'mx-auto flex size-10 shrink-0 items-center justify-center rounded-lg transition-colors hover:bg-sidebar-accent/70 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring'
            : 'flex min-h-11 w-full min-w-0 items-center gap-2.5 rounded-lg px-2 py-1.5 text-start transition-colors hover:bg-sidebar-accent/70 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring'
        "
        :title="props.collapsed ? `${user.name} (${user.email})` : undefined"
        :aria-label="t('user.menuLabel')"
      >
        <span
          class="flex size-8 shrink-0 items-center justify-center rounded-full border border-sidebar-border bg-sidebar-accent text-sm font-semibold text-sidebar-accent-foreground"
          aria-hidden="true"
        >
          {{ initials }}
        </span>
        <span
          v-if="!props.collapsed"
          class="flex min-w-0 flex-1 flex-col text-start leading-tight"
        >
          <span class="truncate text-sm font-medium text-sidebar-foreground">
            {{ user.name }}
          </span>
          <span class="truncate text-xs text-muted-foreground">
            {{ user.email }}
          </span>
        </span>
        <MoreHorizontal
          v-if="!props.collapsed"
          class="size-4 shrink-0 text-muted-foreground"
          aria-hidden="true"
        />
      </button>
    </template>

    <template #header>
      <div class="grid gap-0.5 px-2 py-2">
        <p class="truncate text-sm font-semibold text-foreground">{{ user.name }}</p>
        <p class="truncate text-xs text-muted-foreground">{{ user.email }}</p>
        <p
          v-if="!user.emailVerifiedAt"
          class="flex items-center gap-1 truncate text-xs font-medium text-warning"
        >
          <CircleAlert class="size-3 shrink-0" aria-hidden="true" />
          {{ t('user.emailUnverified') }}
        </p>
      </div>
      <Separator class="my-1" />
    </template>
  </DropdownMenu>
</template>
