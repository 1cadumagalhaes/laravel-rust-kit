<script setup lang="ts">
import { computed } from 'vue';
import { router } from '@inertiajs/vue3';
import { Building2, ChevronDown, User } from 'lucide-vue-next';
import Button from '@/components/ui/Button.vue';
import DropdownMenu from '@/components/ui/DropdownMenu.vue';
import type { DropdownMenuAction } from '@/components/ui/types';
import { useI18n } from '@/composables/useI18n';
import { useShell } from '@/composables/useShell';
import type { AccountRole } from '@/types/generated';

const props = withDefaults(
  defineProps<{
    /** POST endpoint that switches the active account for this session. */
    switchUrl?: string;
    class?: string;
  }>(),
  {
    switchUrl: '/account/switch',
    class: undefined,
  },
);

const { accounts, activeAccount, showAccountSwitcher } = useShell();
const { t } = useI18n();

function roleLabel(role: AccountRole): string {
  switch (role) {
    case 'owner':
      return t('org.role.owner');
    case 'admin':
      return t('org.role.admin');
    case 'member':
      return t('org.role.member');
    default:
      return role;
  }
}

function kindLabel(kind: 'personal' | 'organization'): string {
  return kind === 'organization' ? t('account.organization') : t('account.personal');
}

const items = computed<DropdownMenuAction[]>(() =>
  accounts.value.map((account) => {
    const isCurrent = account.id === activeAccount.value?.id;
    const meta = `${kindLabel(account.kind)} · ${roleLabel(account.role)}`;
    return {
      id: account.id,
      label: account.name,
      description: isCurrent ? `${t('account.current')} · ${meta}` : meta,
      disabled: isCurrent,
    };
  }),
);

function switchAccount(id: string): void {
  if (id === activeAccount.value?.id) {
    return;
  }
  router.post(props.switchUrl, { accountId: id }, { preserveScroll: true });
}
</script>

<template>
  <DropdownMenu
    v-if="showAccountSwitcher && activeAccount"
    :items="items"
    :label="t('account.switcherLabel')"
    align="end"
    @select="switchAccount"
  >
    <template #trigger>
      <Button
        variant="outline"
        class="max-w-60 justify-between gap-2 px-3"
        :aria-label="t('account.switcherLabel')"
      >
        <component
          :is="activeAccount.kind === 'organization' ? Building2 : User"
          class="size-4 shrink-0"
          aria-hidden="true"
        />
        <span class="truncate text-sm font-medium">{{ activeAccount.name }}</span>
        <ChevronDown class="size-4 shrink-0 opacity-70" aria-hidden="true" />
      </Button>
    </template>
  </DropdownMenu>
</template>
