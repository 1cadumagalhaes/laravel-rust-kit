<script lang="ts">
  import { router, useForm } from '@inertiajs/svelte';
  import { Building2, Check, ChevronsUpDown, Loader2, Plus, User } from '@lucide/svelte';
  import { tick } from 'svelte';
  import Button from '@/components/ui/Button.svelte';
  import Dialog from '@/components/ui/Dialog.svelte';
  import DropdownMenu from '@/components/ui/DropdownMenu.svelte';
  import Input from '@/components/ui/Input.svelte';
  import type { DropdownMenuAction } from '@/components/ui/types';
  import { useI18n } from '@/lib/i18n.svelte';
  import { useShell } from '@/lib/shell.svelte';
  import { cn } from '@/lib/utils';
  import type { AccountRole, ActiveAccountDto } from '@/types/generated';

  const CREATE_ORGANIZATION_ID = '__create_organization__';

  interface Props {
    /** POST endpoint that switches the active workspace for this session. */
    switchUrl?: string;
    /** POST endpoint that creates a new organization workspace. */
    createUrl?: string;
    /** Render compact icon-only trigger for collapsed desktop sidebar rail. */
    collapsed?: boolean;
    class?: string;
  }

  let {
    switchUrl = '/account/switch',
    createUrl = '/organizations',
    collapsed = false,
    class: className = undefined,
  }: Props = $props();

  const shell = useShell();
  const i18n = useI18n();
  const t = i18n.t;

  const activeAccount = $derived(shell.activeAccount);
  const showAccountSwitcher = $derived(shell.showAccountSwitcher);
  const canCreateOrganization = $derived(shell.props.accountMode !== 'personal_only');

  let createOpen = $state(false);
  const createForm = useForm({
    name: '',
    slug: '',
  });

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

  const accountById = $derived.by<Map<string, ActiveAccountDto>>(() => {
    const map = new Map<string, ActiveAccountDto>();
    for (const account of shell.accounts) {
      map.set(account.id, account);
    }
    return map;
  });

  const items = $derived.by<DropdownMenuAction[]>(() => {
    const currentId = activeAccount?.id;
    const entries: DropdownMenuAction[] = shell.accounts.map((account) => {
      const isCurrent = account.id === currentId;
      const meta = `${kindLabel(account.kind)} · ${roleLabel(account.role)}`;
      return {
        id: account.id,
        label: account.name,
        description: isCurrent ? `${t('workspace.current')} · ${meta}` : meta,
        disabled: isCurrent,
      };
    });

    if (canCreateOrganization) {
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
      createOpen = true;
      void tick().then(() => {
        document.getElementById('create-org-name')?.focus();
      });
      return;
    }
    if (id === activeAccount?.id) {
      return;
    }
    router.post(switchUrl, { accountId: id }, { preserveScroll: true });
  }

  function closeCreateModal(): void {
    createOpen = false;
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
    createForm.post(createUrl, {
      preserveScroll: true,
      onSuccess: () => {
        createOpen = false;
        createForm.reset();
      },
      onError: () => {
        focusFirstInvalidField();
      },
    });
  }
</script>

{#if showAccountSwitcher && activeAccount}
  <div class={className}>
    <DropdownMenu
      items={items}
      label={t('workspace.switchLabel')}
      side={collapsed ? 'right' : 'bottom'}
      align="start"
      contentClass="min-w-64"
      onSelect={onSelect}
    >
      {#snippet trigger({ props })}
        <button
          {...props}
          type="button"
          class={collapsed
            ? 'mx-auto flex size-10 shrink-0 items-center justify-center rounded-lg border border-sidebar-border/80 bg-background/60 transition-colors hover:bg-sidebar-accent/70 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring'
            : 'flex min-h-10 w-full min-w-0 items-center gap-2.5 rounded-lg border border-sidebar-border/80 bg-background/60 px-2.5 py-1.5 text-start transition-colors hover:bg-sidebar-accent/70 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring'}
          title={collapsed ? activeAccount.name : undefined}
          aria-label={t('workspace.switcherAria', { name: activeAccount.name })}
        >
          <span
            class={cn(
              'flex size-7 shrink-0 items-center justify-center rounded-md border text-[11px] font-semibold leading-none',
              activeAccount.kind === 'organization'
                ? 'border-primary/25 bg-primary/10 text-primary'
                : 'border-sidebar-border bg-sidebar-accent text-sidebar-accent-foreground',
            )}
            aria-hidden="true"
          >
            {workspaceInitials(activeAccount.name)}
          </span>
          {#if !collapsed}
            <span class="min-w-0 flex-1 truncate text-sm font-semibold text-sidebar-foreground">
              {activeAccount.name}
            </span>
            <ChevronsUpDown class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" />
          {/if}
        </button>
      {/snippet}

      {#snippet item(action)}
        {#if action.id === CREATE_ORGANIZATION_ID}
          <div class="flex w-full items-center gap-2.5 text-primary">
            <span
              class="flex size-7 shrink-0 items-center justify-center rounded-md border border-dashed border-primary/50 bg-primary/10"
              aria-hidden="true"
            >
              <Plus class="size-4" aria-hidden="true" />
            </span>
            <span class="truncate font-medium">{action.label}</span>
          </div>
        {:else}
          <div class="flex w-full min-w-0 items-center gap-2.5">
            <span
              class={cn(
                'flex size-7 shrink-0 items-center justify-center rounded-md border text-xs font-semibold leading-none',
                accountById.get(action.id)?.kind === 'organization'
                  ? 'border-primary/25 bg-primary/10 text-primary'
                  : 'border-border bg-secondary text-secondary-foreground',
              )}
              aria-hidden="true"
            >
              {#if accountById.get(action.id)?.kind === 'organization'}
                <Building2 class="size-3.5" aria-hidden="true" />
              {:else}
                <User class="size-3.5" aria-hidden="true" />
              {/if}
            </span>
            <span class="flex min-w-0 flex-1 flex-col">
              <span class="truncate text-sm font-medium text-foreground">{action.label}</span>
              {#if action.description}
                <span class="truncate text-xs text-muted-foreground">
                  {action.description}
                </span>
              {/if}
            </span>
            {#if action.id === activeAccount.id}
              <Check class="size-4 shrink-0 text-primary" aria-hidden="true" />
            {/if}
          </div>
        {/if}
      {/snippet}
    </DropdownMenu>

    {#if canCreateOrganization}
      <Dialog
        bind:open={createOpen}
        title={t('workspace.createOrgTitle')}
        description={t('workspace.createOrgDescription')}
        closeLabel={t('app.close')}
      >
        <form
          id="create-organization-form"
          class="grid gap-4"
          novalidate
          onsubmit={(event) => {
            event.preventDefault();
            submitCreateOrganization();
          }}
        >
          <div class="grid gap-2">
            <label for="create-org-name" class="text-sm font-medium leading-none text-foreground">
              {t('workspace.orgName')}
            </label>
            <Input
              id="create-org-name"
              bind:value={createForm.name}
              name="name"
              type="text"
              autocomplete="organization"
              placeholder={t('workspace.orgNamePlaceholder')}
              aria-invalid={createForm.errors.name ? 'true' : undefined}
              aria-describedby={createForm.errors.name ? 'create-org-name-error' : undefined}
            />
            {#if createForm.errors.name}
              <p
                id="create-org-name-error"
                role="alert"
                class="text-sm font-medium text-destructive"
              >
                {createForm.errors.name}
              </p>
            {/if}
          </div>

          <div class="grid gap-2">
            <label for="create-org-slug" class="text-sm font-medium leading-none text-foreground">
              {t('workspace.orgSlug')}
            </label>
            <Input
              id="create-org-slug"
              bind:value={createForm.slug}
              name="slug"
              type="text"
              placeholder={t('workspace.orgSlugPlaceholder')}
              aria-invalid={createForm.errors.slug ? 'true' : undefined}
              aria-describedby={
                createForm.errors.slug ? 'create-org-slug-error' : 'create-org-slug-hint'
              }
            />
            {#if createForm.errors.slug}
              <p
                id="create-org-slug-error"
                role="alert"
                class="text-sm font-medium text-destructive"
              >
                {createForm.errors.slug}
              </p>
            {:else}
              <p id="create-org-slug-hint" class="text-xs text-muted-foreground">
                {t('workspace.orgSlugHint')}
              </p>
            {/if}
          </div>
        </form>

        {#snippet footer()}
          <Button variant="outline" disabled={createForm.processing} onclick={closeCreateModal}>
            {t('common.cancel')}
          </Button>
          <Button type="submit" form="create-organization-form" disabled={createForm.processing}>
            {#if createForm.processing}
              <Loader2 class="size-4 animate-spin" aria-hidden="true" />
            {/if}
            {t('workspace.orgSubmit')}
          </Button>
        {/snippet}
      </Dialog>
    {/if}
  </div>
{/if}
