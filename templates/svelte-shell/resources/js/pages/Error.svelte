<script lang="ts">
  import { Link } from '@inertiajs/svelte';
  import {
    ArrowLeft,
    CircleAlert,
    Clock,
    FileQuestion,
    Gauge,
    Home,
    LayoutDashboard,
    Lock,
    LogIn,
    RefreshCw,
    ServerCrash,
    ShieldBan,
    Wrench,
  } from '@lucide/svelte';
  import type { LucideIcon } from '@lucide/svelte';
  import AppLayout from '@/layouts/AppLayout.svelte';
  import AuthLayout from '@/layouts/AuthLayout.svelte';
  import Button from '@/components/ui/Button.svelte';
  import { useI18n } from '@/lib/i18n.svelte';
  import { useShell } from '@/lib/shell.svelte';
  import type { ErrorPageProps } from '@/types/pages';

  interface ErrorMetadata {
    icon: LucideIcon;
    labelKey: string;
    titleKey: string;
    descriptionKey: string;
  }

  let { error = undefined, status = undefined }: ErrorPageProps = $props();

  const shell = useShell();
  const i18n = useI18n();
  const t = i18n.t;

  const statusCode = $derived(error?.status ?? status ?? 500);

  const metadata = $derived.by<ErrorMetadata>(() => {
    switch (statusCode) {
      case 401:
        return {
          icon: Lock,
          labelKey: 'error.401.label',
          titleKey: 'error.401.title',
          descriptionKey: 'error.401.description',
        };
      case 403:
        return {
          icon: ShieldBan,
          labelKey: 'error.403.label',
          titleKey: 'error.403.title',
          descriptionKey: 'error.403.description',
        };
      case 404:
        return {
          icon: FileQuestion,
          labelKey: 'error.404.label',
          titleKey: 'error.404.title',
          descriptionKey: 'error.404.description',
        };
      case 419:
        return {
          icon: Clock,
          labelKey: 'error.419.label',
          titleKey: 'error.419.title',
          descriptionKey: 'error.419.description',
        };
      case 429:
        return {
          icon: Gauge,
          labelKey: 'error.429.label',
          titleKey: 'error.429.title',
          descriptionKey: 'error.429.description',
        };
      case 500:
        return {
          icon: ServerCrash,
          labelKey: 'error.500.label',
          titleKey: 'error.500.title',
          descriptionKey: 'error.500.description',
        };
      case 503:
        return {
          icon: Wrench,
          labelKey: 'error.503.label',
          titleKey: 'error.503.title',
          descriptionKey: 'error.503.description',
        };
      default:
        return {
          icon: CircleAlert,
          labelKey: 'error.generic.label',
          titleKey: 'error.generic.title',
          descriptionKey: 'error.generic.description',
        };
    }
  });

  const StatusIcon = $derived(metadata.icon);
  const statusLabel = $derived(t(metadata.labelKey));
  const headline = $derived(t(metadata.titleKey));
  const description = $derived(t(metadata.descriptionKey));
  const requestedPath = $derived((shell.url || '/').split('?')[0] || '/');

  const primaryAction = $derived.by<'reload' | 'login' | 'dashboard' | 'home'>(() => {
    if (statusCode === 401 && !shell.user) {
      return 'login';
    }
    if (statusCode === 419 || statusCode === 429 || statusCode === 500 || statusCode === 503) {
      return 'reload';
    }
    if (shell.user) {
      return 'dashboard';
    }
    return statusCode === 403 ? 'login' : 'home';
  });

  const primaryLinkClass =
    'inline-flex min-h-10 items-center justify-center gap-2 whitespace-nowrap rounded-md bg-primary px-4 py-2 text-sm font-medium text-primary-foreground transition-colors hover:bg-primary/90 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background';

  function reloadPage(): void {
    if (typeof window !== 'undefined') {
      window.location.reload();
    }
  }

  function goBack(): void {
    if (typeof window === 'undefined') {
      return;
    }
    if (window.history.length > 1) {
      window.history.back();
    } else {
      window.location.assign(shell.user ? '/dashboard' : '/');
    }
  }
</script>

<svelte:head>
  <title>{statusCode} · {statusLabel}</title>
</svelte:head>

{#snippet content()}
  <div class={shell.user ? 'mx-auto max-w-lg py-10 sm:py-16' : 'py-4'}>
    <div class="grid justify-items-center gap-4 text-center">
      <p
        class="inline-flex items-center gap-1.5 text-xs font-medium tabular-nums text-muted-foreground"
      >
        <StatusIcon class="size-3.5 shrink-0" aria-hidden="true" />
        <span>{statusCode} · {statusLabel}</span>
      </p>

      <div class="grid gap-2">
        <h1 class="text-2xl font-semibold tracking-tight text-foreground">
          {headline}
        </h1>
        <p class="mx-auto max-w-md text-sm leading-relaxed text-muted-foreground">
          {description}
        </p>
      </div>

      <div class="mt-1 flex flex-wrap items-center justify-center gap-2.5">
        {#if primaryAction === 'reload'}
          <Button onclick={reloadPage}>
            <RefreshCw class="size-4" aria-hidden="true" />
            {t('error.reload')}
          </Button>
        {:else if primaryAction === 'login'}
          <Link href="/login" class={primaryLinkClass}>
            <LogIn class="size-4" aria-hidden="true" />
            {t('error.signIn')}
          </Link>
        {:else if primaryAction === 'dashboard'}
          <Link href="/dashboard" class={primaryLinkClass}>
            <LayoutDashboard class="size-4" aria-hidden="true" />
            {t('error.goToDashboard')}
          </Link>
        {:else}
          <Link href="/" class={primaryLinkClass}>
            <Home class="size-4" aria-hidden="true" />
            {t('error.goHome')}
          </Link>
        {/if}

        <Button variant="outline" onclick={goBack}>
          <ArrowLeft class="size-4" aria-hidden="true" />
          {t('error.goBack')}
        </Button>
      </div>

      <details
        class="mt-2 w-full max-w-md rounded-lg border border-border/60 bg-surface-subtle/50 px-3 py-2 text-start text-xs text-muted-foreground"
      >
        <summary
          class="cursor-pointer select-none rounded-sm py-0.5 font-medium focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
        >
          {t('error.details')}
        </summary>
        <p class="mt-2 text-[11px] font-medium text-muted-foreground">
          {t('error.requestedPath')}
        </p>
        <code class="mt-0.5 block break-all font-mono text-xs text-foreground">
          {requestedPath}
        </code>
      </details>
    </div>
  </div>
{/snippet}

{#if shell.user}
  <AppLayout>{@render content()}</AppLayout>
{:else}
  <AuthLayout>{@render content()}</AuthLayout>
{/if}
