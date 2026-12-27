<script setup lang="ts">
import { computed, nextTick, ref } from 'vue';
import { router, useForm } from '@inertiajs/vue3';
import { Building2, Check, ChevronsUpDown, Loader2, Plus, User } from 'lucide-vue-next';
import Button from '@/components/ui/Button.vue';
import Dialog from '@/components/ui/Dialog.vue';
import DropdownMenu from '@/components/ui/DropdownMenu.vue';
import Input from '@/components/ui/Input.vue';
import type { DropdownMenuAction } from '@/components/ui/types';
import { useI18n } from '@/composables/useI18n';
import { useShell } from '@/composables/useShell';
import type { AccountRole, ActiveAccountDto } from '@/types/generated';

const CREATE_ORGANIZATION_ID = '__create_organization__';

const props = withDefaults(
  defineProps<{
    /** POST endpoint that switches the active workspace for this session. */
    switchUrl?: string;
    /** POST endpoint that creates a new organization workspace. */
    createUrl?: string;
    /** Render compact icon-only trigger for collapsed desktop sidebar rail. */
    collapsed?: boolean;
    class?: string;
  }>(),
  {
    switchUrl: '/account/switch',
    createUrl: '/organizations',
    collapsed: false,
    class: undefined,
  },
);

const { accounts, activeAccount, shell, showAccountSwitcher } = useShell();
const { t } = useI18n();

const createOpen = ref(false);
const createForm = useForm({
  name: '',
  slug: '',
});

const canCreateOrganization = computed(() => shell.value.accountMode !== 'personal_only');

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
  return kind === 'organization' ? t('workspace.organization') : t('workspace.personal');
}

function workspaceInitials(name: string): string {
  const parts = name
    .trim()
    .split(/\s+/)
    .filter((part) => part.length > 0);
  const letters = parts.slice(0, 2).map((part) => part.charAt(0).toUpperCase());
  return letters.length > 0 ? letters.join('') : 'W';
}

const accountById = computed<Map<string, ActiveAccountDto>>(() => {
  const map = new Map<string, ActiveAccountDto>();
  for (const account of accounts.value) {
    map.set(account.id, account);
  }
  return map;
});

const items = computed<DropdownMenuAction[]>(() => {
  const entries: DropdownMenuAction[] = accounts.value.map((account) => {
    const isCurrent = account.id === activeAccount.value?.id;
    const meta = `${kindLabel(account.kind)} · ${roleLabel(account.role)}`;
    return {
      id: account.id,
      label: account.name,
      description: isCurrent ? `${t('workspace.current')} · ${meta}` : meta,
      disabled: isCurrent,
    };
  });

  if (canCreateOrganization.value) {
    entries.push({
      id: CREATE_ORGANIZATION_ID,
      label: t('workspace.createOrganization'),
      separatorBefore: true,
    });
  }

  return entries;
});

function onSelect(id: string): void {
  if (id === CREATE_ORGANIZATION_ID) {
    createForm.clearErrors();
    createOpen.value = true;
    void nextTick(() => {
      document.getElementById('create-org-name')?.focus();
    });
    return;
  }
  if (id === activeAccount.value?.id) {
    return;
  }
  router.post(props.switchUrl, { accountId: id }, { preserveScroll: true });
}

function closeCreateModal(): void {
  createOpen.value = false;
  createForm.clearErrors();
}

function focusFirstInvalidField(): void {
  if (createForm.errors.name) {
    document.getElementById('create-org-name')?.focus();
    return;
  }
  if (createForm.errors.slug) {
    document.getElementById('create-org-slug')?.focus();
  }
}

function submitCreateOrganization(): void {
  if (createForm.name.trim() === '') {
    createForm.setError('name', t('workspace.orgNameRequired'));
    focusFirstInvalidField();
    return;
  }
  createForm.clearErrors();
  createForm.post(props.createUrl, {
    preserveScroll: true,
    onSuccess: () => {
      createOpen.value = false;
      createForm.reset();
    },
    onError: () => {
      focusFirstInvalidField();
    },
  });
}
</script>

<template>
  <div v-if="showAccountSwitcher && activeAccount" :class="props.class">
    <DropdownMenu
      :items="items"
      :label="t('workspace.switchLabel')"
      :side="props.collapsed ? 'right' : 'bottom'"
      align="start"
      content-class="min-w-64"
      @select="onSelect"
    >
      <template #trigger>
        <button
          type="button"
          :class="
            props.collapsed
              ? 'mx-auto flex size-10 shrink-0 items-center justify-center rounded-lg border border-sidebar-border/80 bg-background/60 transition-colors hover:bg-sidebar-accent/70 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring'
              : 'flex min-h-10 w-full min-w-0 items-center gap-2.5 rounded-lg border border-sidebar-border/80 bg-background/60 px-2.5 py-1.5 text-start transition-colors hover:bg-sidebar-accent/70 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring'
          "
          :title="props.collapsed ? activeAccount.name : undefined"
          :aria-label="t('workspace.switcherAria', { name: activeAccount.name })"
        >
          <span
            :class="[
              'flex size-7 shrink-0 items-center justify-center rounded-md border text-[11px] font-semibold leading-none',
              activeAccount.kind === 'organization'
                ? 'border-primary/25 bg-primary/10 text-primary'
                : 'border-sidebar-border bg-sidebar-accent text-sidebar-accent-foreground',
            ]"
            aria-hidden="true"
          >
            {{ workspaceInitials(activeAccount.name) }}
          </span>
          <span
            v-if="!props.collapsed"
            class="min-w-0 flex-1 truncate text-sm font-semibold text-sidebar-foreground"
          >
            {{ activeAccount.name }}
          </span>
          <ChevronsUpDown
            v-if="!props.collapsed"
            class="size-4 shrink-0 text-muted-foreground"
            aria-hidden="true"
          />
        </button>
      </template>

      <template #item="{ item }">
        <div
          v-if="item.id === CREATE_ORGANIZATION_ID"
          class="flex w-full items-center gap-2.5 text-primary"
        >
          <span
            class="flex size-7 shrink-0 items-center justify-center rounded-md border border-dashed border-primary/50 bg-primary/10"
            aria-hidden="true"
          >
            <Plus class="size-4" aria-hidden="true" />
          </span>
          <span class="truncate font-medium">{{ item.label }}</span>
        </div>
        <div v-else class="flex w-full min-w-0 items-center gap-2.5">
          <span
            :class="[
              'flex size-7 shrink-0 items-center justify-center rounded-md border text-xs font-semibold leading-none',
              accountById.get(item.id)?.kind === 'organization'
                ? 'border-primary/25 bg-primary/10 text-primary'
                : 'border-border bg-secondary text-secondary-foreground',
            ]"
            aria-hidden="true"
          >
            <Building2
              v-if="accountById.get(item.id)?.kind === 'organization'"
              class="size-3.5"
              aria-hidden="true"
            />
            <User v-else class="size-3.5" aria-hidden="true" />
          </span>
          <span class="flex min-w-0 flex-1 flex-col">
            <span class="truncate text-sm font-medium text-foreground">{{ item.label }}</span>
            <span v-if="item.description" class="truncate text-xs text-muted-foreground">
              {{ item.description }}
            </span>
          </span>
          <Check
            v-if="item.id === activeAccount.id"
            class="size-4 shrink-0 text-primary"
            aria-hidden="true"
          />
        </div>
      </template>
    </DropdownMenu>

    <Dialog
      v-if="canCreateOrganization"
      v-model:open="createOpen"
      :title="t('workspace.createOrgTitle')"
      :description="t('workspace.createOrgDescription')"
      :close-label="t('app.close')"
    >
      <form
        id="create-organization-form"
        class="grid gap-4"
        novalidate
        @submit.prevent="submitCreateOrganization"
      >
        <div class="grid gap-2">
          <label for="create-org-name" class="text-sm font-medium leading-none text-foreground">
            {{ t('workspace.orgName') }}
          </label>
          <Input
            id="create-org-name"
            v-model="createForm.name"
            name="name"
            type="text"
            autocomplete="organization"
            :placeholder="t('workspace.orgNamePlaceholder')"
            :aria-invalid="createForm.errors.name ? 'true' : undefined"
            :aria-describedby="createForm.errors.name ? 'create-org-name-error' : undefined"
          />
          <p
            v-if="createForm.errors.name"
            id="create-org-name-error"
            role="alert"
            class="text-sm font-medium text-destructive"
          >
            {{ createForm.errors.name }}
          </p>
        </div>

        <div class="grid gap-2">
          <label for="create-org-slug" class="text-sm font-medium leading-none text-foreground">
            {{ t('workspace.orgSlug') }}
          </label>
          <Input
            id="create-org-slug"
            v-model="createForm.slug"
            name="slug"
            type="text"
            :placeholder="t('workspace.orgSlugPlaceholder')"
            :aria-invalid="createForm.errors.slug ? 'true' : undefined"
            :aria-describedby="
              createForm.errors.slug ? 'create-org-slug-error' : 'create-org-slug-hint'
            "
          />
          <p
            v-if="createForm.errors.slug"
            id="create-org-slug-error"
            role="alert"
            class="text-sm font-medium text-destructive"
          >
            {{ createForm.errors.slug }}
          </p>
          <p v-else id="create-org-slug-hint" class="text-xs text-muted-foreground">
            {{ t('workspace.orgSlugHint') }}
          </p>
        </div>
      </form>

      <template #footer>
        <Button variant="outline" :disabled="createForm.processing" @click="closeCreateModal">
          {{ t('common.cancel') }}
        </Button>
        <Button
          type="submit"
          form="create-organization-form"
          :disabled="createForm.processing"
        >
          <Loader2
            v-if="createForm.processing"
            class="size-4 animate-spin"
            aria-hidden="true"
          />
          {{ t('workspace.orgSubmit') }}
        </Button>
      </template>
    </Dialog>
  </div>
</template>
