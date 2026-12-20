<script lang="ts">
  import { Link } from '@inertiajs/svelte';
  import type { Snippet } from 'svelte';
  import AppLayout from '@/layouts/AppLayout.svelte';
  import { useI18n } from '@/lib/i18n.svelte';
  import { useShell } from '@/lib/shell.svelte';
  import { cn } from '@/lib/utils';

  interface Props {
    children?: Snippet;
  }

  let { children }: Props = $props();

  const shell = useShell();
  const i18n = useI18n();
  const t = i18n.t;

  const EXTRA_SETTINGS_LINKS: ReadonlyArray<{ path: string; labelKey: string }> = [
    { path: '/settings/privacy', labelKey: 'nav.privacy' },
    { path: '/settings/connections', labelKey: 'nav.connections' },
    { path: '/settings/api-keys', labelKey: 'nav.apiKeys' },
  ];

  const links = $derived.by<Array<{ href: string; label: string }>>(() => {
    const items = [
      { href: '/settings/profile', label: t('nav.profile') },
      { href: '/settings/security', label: t('nav.security') },
      { href: '/settings/appearance', label: t('nav.appearance') },
    ];
    for (const extra of EXTRA_SETTINGS_LINKS) {
      const match = shell.sortedNavigation.find((item) => normalizePath(item.href) === extra.path);
      if (match) {
        items.push({ href: match.href, label: t(extra.labelKey) });
      }
    }
    return items;
  });

  function normalizePath(rawUrl: string): string {
    const path = rawUrl.split('?')[0] ?? '/';
    const trimmed = path.replace(/\/+$/, '');
    return trimmed === '' ? '/' : trimmed;
  }

  function isActive(href: string): boolean {
    const current = normalizePath(shell.url || '/');
    const target = normalizePath(href);
    return current === target || current.startsWith(`${target}/`);
  }
</script>

<AppLayout>
  <div class="mx-auto grid w-full max-w-4xl gap-6">
    <nav aria-label={t('app.settingsNavigation')} class="md:hidden">
      <ul class="flex flex-wrap gap-2">
        {#each links as link (link.href)}
          {const active = $derived(isActive(link.href))}
          <li>
            <Link
              href={link.href}
              aria-current={active ? 'page' : undefined}
              class={cn(
                'flex min-h-10 items-center rounded-full border px-3.5 py-2 text-sm font-medium transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background',
                active
                  ? 'border-primary/30 bg-primary/10 text-primary'
                  : 'border-border bg-background text-muted-foreground hover:bg-accent hover:text-accent-foreground',
              )}
            >
              {link.label}
            </Link>
          </li>
        {/each}
      </ul>
    </nav>

    <div class="min-w-0">
      {@render children?.()}
    </div>
  </div>
</AppLayout>
