<script lang="ts">
  import { router } from '@inertiajs/svelte';
  import { CircleAlert, MoreHorizontal } from '@lucide/svelte';
  import DropdownMenu from '@/components/ui/DropdownMenu.svelte';
  import Separator from '@/components/ui/Separator.svelte';
  import type { DropdownMenuAction } from '@/components/ui/types';
  import { useI18n } from '@/lib/i18n.svelte';
  import { useShell } from '@/lib/shell.svelte';

  interface Props {
    profileUrl?: string;
    securityUrl?: string;
    appearanceUrl?: string;
    logoutUrl?: string;
    /** Render compact circular avatar trigger for collapsed desktop sidebar rail. */
    collapsed?: boolean;
    class?: string;
  }

  let {
    profileUrl = '/settings/profile',
    securityUrl = '/settings/security',
    appearanceUrl = '/settings/appearance',
    logoutUrl = '/logout',
    collapsed = false,
    class: className = undefined,
  }: Props = $props();

  const shell = useShell();
  const i18n = useI18n();
  const t = i18n.t;

  const user = $derived(shell.user);

  const initials = $derived.by(() => {
    const name = user?.name.trim() ?? '';
    if (name !== '') {
      const parts = name.split(/\s+/).filter((part) => part.length > 0);
      const letters = parts.slice(0, 2).map((part) => part.charAt(0).toUpperCase());
      if (letters.length > 0) {
        return letters.join('');
      }
    }
    const email = user?.email.trim() ?? '';
    return email === '' ? '?' : email.slice(0, 2).toUpperCase();
  });

  const actions = $derived<DropdownMenuAction[]>([
    { id: 'profile', label: t('user.profile'), href: profileUrl },
    { id: 'security', label: t('user.security'), href: securityUrl },
    { id: 'appearance', label: t('user.appearance'), href: appearanceUrl },
    {
      id: 'logout',
      label: t('user.signOut'),
      method: 'post',
      href: logoutUrl,
      destructive: true,
      separatorBefore: true,
    },
  ]);

  function onSelect(id: string): void {
    const action = actions.find((entry) => entry.id === id);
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

{#if user}
  <DropdownMenu
    items={actions}
    side={collapsed ? 'right' : 'top'}
    align={collapsed ? 'end' : 'start'}
    contentClass={className}
    onSelect={onSelect}
  >
    {#snippet trigger({ props })}
      <button
        {...props}
        type="button"
        class={collapsed
          ? 'mx-auto flex size-10 shrink-0 items-center justify-center rounded-lg transition-colors hover:bg-sidebar-accent/70 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring'
          : 'flex min-h-11 w-full min-w-0 items-center gap-2.5 rounded-lg px-2 py-1.5 text-start transition-colors hover:bg-sidebar-accent/70 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring'}
        title={collapsed ? `${user.name} (${user.email})` : undefined}
        aria-label={t('user.menuLabel')}
      >
        <span
          class="flex size-8 shrink-0 items-center justify-center rounded-full border border-sidebar-border bg-sidebar-accent text-sm font-semibold text-sidebar-accent-foreground"
          aria-hidden="true"
        >
          {initials}
        </span>
        {#if !collapsed}
          <span class="flex min-w-0 flex-1 flex-col text-start leading-tight">
            <span class="truncate text-sm font-medium text-sidebar-foreground">
              {user.name}
            </span>
            <span class="truncate text-xs text-muted-foreground">
              {user.email}
            </span>
          </span>
          <MoreHorizontal class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" />
        {/if}
      </button>
    {/snippet}

    {#snippet header()}
      <div class="grid gap-0.5 px-2 py-2">
        <p class="truncate text-sm font-semibold text-foreground">{user.name}</p>
        <p class="truncate text-xs text-muted-foreground">{user.email}</p>
        {#if !user.emailVerifiedAt}
          <p class="flex items-center gap-1 truncate text-xs font-medium text-warning">
            <CircleAlert class="size-3 shrink-0" aria-hidden="true" />
            {t('user.emailUnverified')}
          </p>
        {/if}
      </div>
      <Separator class="my-1" />
    {/snippet}
  </DropdownMenu>
{/if}
