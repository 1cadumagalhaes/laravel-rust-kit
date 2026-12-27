<script lang="ts">
  import { Link } from '@inertiajs/svelte';
  import { Lock, Moon, Sun } from '@lucide/svelte';
  import type { Snippet } from 'svelte';
  import ConsentBanner from '@/components/privacy/ConsentBanner.svelte';
  import FlashBanner from '@/components/shell/FlashBanner.svelte';
  import PublicFooter from '@/components/shell/PublicFooter.svelte';
  import PullToRefresh from '@/components/shell/PullToRefresh.svelte';
  import Button from '@/components/ui/Button.svelte';
  import { setLocaleOverride, useI18n } from '@/lib/i18n.svelte';
  import { useShell } from '@/lib/shell.svelte';
  import { useTheme } from '@/lib/theme.svelte';
  import { cn } from '@/lib/utils';

  type PublicMaxWidth = 'md' | '3xl' | '5xl' | '6xl';

  interface Props {
    children?: Snippet;
    maxWidth?: PublicMaxWidth;
    showAuthActions?: boolean;
    checkoutMode?: boolean;
    onLocaleChange?: (locale: string) => void;
  }

  let {
    children,
    maxWidth = '5xl',
    showAuthActions = true,
    checkoutMode = false,
    onLocaleChange = undefined,
  }: Props = $props();

  function selectLocale(next: string): void {
    setLocaleOverride(next);
    onLocaleChange?.(next);
  }

  const shell = useShell();
  const i18n = useI18n();
  const theme = useTheme();
  const t = i18n.t;

  const brandInitial = $derived.by(() => {
    const letter = shell.props.appName.trim().charAt(0);
    return letter === '' ? 'K' : letter.toUpperCase();
  });

  const isPtBr = $derived(i18n.locale.locale.toLowerCase().startsWith('pt'));

  const themeToggleLabel = $derived(
    theme.resolvedTheme === 'dark' ? t('common.theme.light') : t('common.theme.dark'),
  );

  const containerMaxClass = $derived(
    maxWidth === 'md'
      ? 'max-w-md'
      : maxWidth === '3xl'
        ? 'max-w-3xl'
        : maxWidth === '6xl'
          ? 'max-w-6xl'
          : 'max-w-5xl',
  );

  const primaryActionClass =
    'inline-flex min-h-10 items-center justify-center rounded-md bg-primary px-3.5 py-2 text-sm font-medium text-primary-foreground transition-colors hover:bg-primary/90 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background';
  const ghostActionClass =
    'inline-flex min-h-10 items-center justify-center rounded-md px-3 py-2 text-sm font-medium text-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background';
</script>

<div class="flex min-h-dvh flex-col bg-background text-foreground">
  <PullToRefresh />
  <a class="skip-link" href="#main-content">{t('app.skipToContent')}</a>

  <header class="border-b border-border/60 bg-background/95 px-4 py-3 backdrop-blur sm:px-6">
    <div class={cn('mx-auto flex w-full flex-wrap items-center justify-between gap-3', containerMaxClass)}>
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

      <nav
        aria-label={t('public.layout.navigationLabel')}
        class="flex flex-wrap items-center gap-2"
      >
        {#if checkoutMode}
          <span
            class="inline-flex min-h-8 items-center gap-1.5 rounded-full border border-border/80 bg-muted/50 px-2.5 text-xs font-medium text-muted-foreground"
          >
            <Lock class="size-3.5 shrink-0 text-success" aria-hidden="true" />
            <span>{t('public.checkout.v2.secureHeaderBadge')}</span>
          </span>
        {/if}

        <div
          role="group"
          aria-label={t('public.layout.localeLabel')}
          class="inline-flex items-center rounded-md border border-border bg-muted/40 p-0.5"
        >
          <button
            type="button"
            aria-pressed={!isPtBr}
            class={cn(
              'inline-flex min-h-9 items-center justify-center rounded-sm px-2.5 text-xs font-medium transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring',
              !isPtBr
                ? 'bg-background text-foreground shadow-xs'
                : 'text-muted-foreground hover:text-foreground',
            )}
            onclick={() => selectLocale('en')}
          >
            {t('public.layout.localeEn')}
          </button>
          <button
            type="button"
            aria-pressed={isPtBr}
            class={cn(
              'inline-flex min-h-9 items-center justify-center rounded-sm px-2.5 text-xs font-medium transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring',
              isPtBr
                ? 'bg-background text-foreground shadow-xs'
                : 'text-muted-foreground hover:text-foreground',
            )}
            onclick={() => selectLocale('pt-BR')}
          >
            {t('public.layout.localePtBr')}
          </button>
        </div>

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

        {#if showAuthActions && !checkoutMode}
          {#if shell.user !== null}
            <Link href="/dashboard" class={primaryActionClass}>
              {t('public.layout.dashboard')}
            </Link>
          {:else}
            <Link href="/login" class={ghostActionClass}>
              {t('public.layout.signIn')}
            </Link>
            {#if shell.registrationEnabled}
              <Link href="/register" class={primaryActionClass}>
                {t('public.layout.register')}
              </Link>
            {/if}
          {/if}
        {/if}
      </nav>
    </div>
  </header>

  <FlashBanner class={cn('mx-4 mt-4 sm:mx-auto sm:w-full', containerMaxClass)} />

  <main
    id="main-content"
    tabindex="-1"
    class="flex-1 px-4 py-8 focus-visible:outline-none sm:px-6 sm:py-10"
  >
    <div class={cn('mx-auto w-full', containerMaxClass)}>
      {@render children?.()}
    </div>
  </main>

  <PublicFooter {checkoutMode} {maxWidth} />
</div>

<ConsentBanner />
