<script setup lang="ts">
import { computed } from 'vue';
import { router } from '@inertiajs/vue3';
import { ChevronDown, CircleAlert } from 'lucide-vue-next';
import Button from '@/components/ui/Button.vue';
import DropdownMenu from '@/components/ui/DropdownMenu.vue';
import Separator from '@/components/ui/Separator.vue';
import type { DropdownMenuAction } from '@/components/ui/types';
import { useI18n } from '@/composables/useI18n';
import { useShell } from '@/composables/useShell';
import { useTheme } from '@/composables/useTheme';

const props = withDefaults(
  defineProps<{
    profileUrl?: string;
    securityUrl?: string;
    appearanceUrl?: string;
    logoutUrl?: string;
    class?: string;
  }>(),
  {
    profileUrl: '/settings/profile',
    securityUrl: '/settings/security',
    appearanceUrl: '/settings/appearance',
    logoutUrl: '/auth/logout',
    class: undefined,
  },
);

const { user } = useShell();
const { t } = useI18n();
const { resolvedTheme, toggleTheme } = useTheme();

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

const themeLabel = computed(() =>
  resolvedTheme.value === 'dark' ? t('common.theme.dark') : t('common.theme.light'),
);

const actions = computed<DropdownMenuAction[]>(() => [
  { id: 'profile', label: t('user.profile'), href: props.profileUrl },
  { id: 'security', label: t('user.security'), href: props.securityUrl },
  { id: 'appearance', label: t('user.appearance'), href: props.appearanceUrl },
  {
    id: 'theme',
    label: t('common.theme.toggle'),
    description: themeLabel.value,
    separatorBefore: true,
  },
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
  if (action.id === 'theme') {
    toggleTheme();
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
    align="end"
    :content-class="props.class"
    @select="onSelect"
  >
    <template #trigger>
      <Button variant="ghost" class="gap-2 px-2" :aria-label="t('user.menuLabel')">
        <span
          class="flex size-8 shrink-0 items-center justify-center rounded-full bg-secondary text-sm font-semibold text-secondary-foreground"
          aria-hidden="true"
        >
          {{ initials }}
        </span>
        <span class="hidden max-w-40 truncate text-sm font-medium sm:inline">{{ user.name }}</span>
        <ChevronDown class="size-4 shrink-0 opacity-70" aria-hidden="true" />
      </Button>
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
