<script lang="ts">
  import { Link } from '@inertiajs/svelte';
  import { Moon, Sun } from '@lucide/svelte';
  import type { Snippet } from 'svelte';
  import ConsentBanner from '@/components/privacy/ConsentBanner.svelte';
  import FlashBanner from '@/components/shell/FlashBanner.svelte';
  import PublicFooter from '@/components/shell/PublicFooter.svelte';
  import Button from '@/components/ui/Button.svelte';
  import { useI18n } from '@/lib/i18n.svelte';
  import { useShell } from '@/lib/shell.svelte';
  import { useTheme } from '@/lib/theme.svelte';

  interface Props {
    children?: Snippet;
  }

  let { children }: Props = $props();

  const shell = useShell();
  const i18n = useI18n();
  const theme = useTheme();
  const t = i18n.t;

  const brandInitial = $derived.by(() => {
    const letter = shell.props.appName.trim().charAt(0);
    return letter === '' ? 'K' : letter.toUpperCase();
  });

  const themeToggleLabel = $derived(
    theme.resolvedTheme === 'dark' ? t('common.theme.light') : t('common.theme.dark'),
  );
</script>

<div class="flex min-h-dvh flex-col bg-background text-foreground">
  <a class="skip-link" href="#main-content">{t('app.skipToContent')}</a>

  <header class="flex items-center justify-between gap-3 px-4 py-4 sm:px-6">
    <Link
      href="/"
      class="inline-flex min-h-10 items-center gap-2 rounded-md px-1 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
    >
      <span
        class="flex size-9 items-center justify-center rounded-lg bg-primary text-base font-semibold text-primary-foreground"
        aria-hidden="true"
      >
        {brandInitial}
      </span>
      <span class="text-base font-semibold tracking-tight">{shell.props.appName}</span>
    </Link>

    <Button
      variant="ghost"
      size="icon"
      aria-label={t('common.theme.toggle')}
      title={themeToggleLabel}
      onclick={() => theme.toggleTheme()}
    >
      {#if theme.resolvedTheme === 'dark'}
        <Moon class="size-5" aria-hidden="true" />
      {:else}
        <Sun class="size-5" aria-hidden="true" />
      {/if}
    </Button>
  </header>

  <FlashBanner class="mx-4 mb-2 sm:mx-auto sm:w-full sm:max-w-md" />

  <main
    id="main-content"
    tabindex="-1"
    class="flex flex-1 items-start justify-center px-4 pb-12 pt-2 focus-visible:outline-none sm:items-center sm:px-6 sm:pt-6"
  >
    <div class="w-full max-w-md">
      {@render children?.()}
    </div>
  </main>

  <PublicFooter />
</div>

<ConsentBanner />
