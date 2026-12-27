<script lang="ts">
  import { Link } from '@inertiajs/svelte';
  import { Bell, ChevronRight, ExternalLink, X } from '@lucide/svelte';
  import type { Snippet } from 'svelte';
  import ChatWidget from '@/components/chat/ChatWidget.svelte';
  import ConsentBanner from '@/components/privacy/ConsentBanner.svelte';
  import AppSidebar from '@/components/shell/AppSidebar.svelte';
  import FlashBanner from '@/components/shell/FlashBanner.svelte';
  import PullToRefresh from '@/components/shell/PullToRefresh.svelte';
  import { useI18n } from '@/lib/i18n.svelte';
  import { useShell } from '@/lib/shell.svelte';
  import { cn } from '@/lib/utils';

  type AppMaxWidth = '5xl' | '6xl' | '7xl' | 'full';

  const MAX_WIDTH_CLASS: Record<AppMaxWidth, string> = {
    '5xl': 'max-w-5xl',
    '6xl': 'max-w-6xl',
    '7xl': 'max-w-[1440px]',
    full: 'max-w-none',
  };

  interface Props {
    maxWidth?: AppMaxWidth;
    children?: Snippet;
  }

  let { maxWidth = '5xl', children }: Props = $props();

  const maxWidthClass = $derived(MAX_WIDTH_CLASS[maxWidth]);

  const i18n = useI18n();
  const t = i18n.t;
  const shell = useShell();

  /** A live toast must never stay on top of bottom-right content forever. */
  const TOAST_AUTO_DISMISS_MS = 8000;

  /** Restart the dismiss timer whenever a new toast replaces the current one. */
  $effect(() => {
    const toast = shell.activeToast;

    if (toast === null) {
      return;
    }

    const timer = setTimeout(() => {
      shell.dismissToast();
    }, TOAST_AUTO_DISMISS_MS);

    return () => {
      clearTimeout(timer);
    };
  });

  function safeToastUrl(raw: string | null | undefined): string {
    if (!raw) {
      return '/notifications';
    }
    const trimmed = raw.trim();
    if (
      trimmed === '' ||
      trimmed.includes('\\') ||
      trimmed.startsWith('//') ||
      (!trimmed.startsWith('/') &&
        !trimmed.startsWith('http://') &&
        !trimmed.startsWith('https://'))
    ) {
      return '/notifications';
    }
    try {
      const origin = typeof window !== 'undefined' ? window.location.origin : 'http://localhost';
      const parsed = new URL(trimmed, origin);
      if (parsed.protocol !== 'http:' && parsed.protocol !== 'https:') {
        return '/notifications';
      }
      if (trimmed.startsWith('/')) {
        return parsed.origin === origin
          ? `${parsed.pathname}${parsed.search}${parsed.hash}`
          : '/notifications';
      }
      if (parsed.origin === origin) {
        return `${parsed.pathname}${parsed.search}${parsed.hash}`;
      }
      return parsed.toString();
    } catch {
      return '/notifications';
    }
  }

  const toastHref = $derived(safeToastUrl(shell.activeToast?.actionUrl));
  const isExternalToastHref = $derived(
    toastHref.startsWith('http://') || toastHref.startsWith('https://'),
  );

  const showChatWidget = $derived.by(() => {
    if (!shell.user) {
      return false;
    }
    const cleanPath = shell.url.split('?')[0]?.split('#')[0] ?? '/';
    const normalized = cleanPath.replace(/\/+$/, '') || '/';
    return normalized !== '/chat' && !normalized.startsWith('/chat/');
  });
</script>

<div class="flex min-h-dvh flex-col bg-sidebar text-foreground md:flex-row">
  <a class="skip-link" href="#main-content">{t('app.skipToContent')}</a>

  <AppSidebar />

  <div class="flex min-w-0 flex-1 flex-col md:p-2 md:ps-0">
    <div
      class="flex min-h-0 flex-1 flex-col bg-background md:rounded-xl md:border md:border-sidebar-border/80 md:shadow-2xs"
    >
      <PullToRefresh />
      <FlashBanner class="mx-4 mt-4 sm:mx-6" />

      <main
        id="main-content"
        tabindex="-1"
        class="flex-1 px-4 py-6 focus-visible:outline-none sm:px-6 lg:px-8"
      >
        <div class={cn('mx-auto w-full', maxWidthClass)}>
          {@render children?.()}
        </div>
      </main>
    </div>
  </div>
</div>

{#if shell.activeToast}
  <div
    role="status"
    aria-live="polite"
    aria-label={t('notifications.toast.regionLabel')}
    class="fixed end-4 bottom-4 z-50 w-[min(24rem,calc(100vw-2rem))] rounded-xl border border-primary/30 bg-card p-4 text-card-foreground shadow-lg"
  >
    <div class="flex items-start gap-3">
      <span
        class="mt-0.5 flex size-8 shrink-0 items-center justify-center rounded-lg bg-primary/10 text-primary"
        aria-hidden="true"
      >
        <Bell class="size-4" />
      </span>

      <div class="grid min-w-0 flex-1 gap-1">
        <p class="text-sm font-semibold leading-snug text-foreground">
          {shell.activeToast.title || t('notifications.toast.newTitle')}
        </p>
        {#if shell.activeToast.body}
          <p class="line-clamp-2 text-xs leading-relaxed text-muted-foreground">
            {shell.activeToast.body}
          </p>
        {/if}
        <div class="pt-1">
          {#if isExternalToastHref}
            <a
              href={toastHref}
              target="_blank"
              rel="noopener noreferrer"
              class="inline-flex min-h-8 items-center gap-1 rounded text-xs font-medium text-primary underline-offset-4 hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
              onclick={() => shell.dismissToast()}
            >
              {t('notifications.toast.open')}
              <ExternalLink class="size-3.5" aria-hidden="true" />
            </a>
          {:else}
            <Link
              href={toastHref}
              class="inline-flex min-h-8 items-center gap-1 rounded text-xs font-medium text-primary underline-offset-4 hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
              onclick={() => shell.dismissToast()}
            >
              {t('notifications.toast.open')}
              <ChevronRight class="size-3.5" aria-hidden="true" />
            </Link>
          {/if}
        </div>
      </div>

      <button
        type="button"
        class="-me-1.5 -mt-1.5 inline-flex min-h-10 min-w-10 shrink-0 items-center justify-center rounded-lg text-muted-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
        aria-label={t('notifications.toast.dismiss')}
        onclick={() => shell.dismissToast()}
      >
        <X class="size-4" aria-hidden="true" />
      </button>
    </div>
  </div>
{/if}

{#if showChatWidget}
  <ChatWidget />
{/if}

<ConsentBanner />
