<script lang="ts">
  import { Link, router } from '@inertiajs/svelte';
  import {
    Activity,
    CheckCircle2,
    Database,
    ExternalLink,
    Mail,
    RefreshCw,
    Server,
    TriangleAlert,
    Zap,
  } from '@lucide/svelte';
  import type { LucideIcon } from '@lucide/svelte';
  import PublicLayout from '@/layouts/PublicLayout.svelte';
  import Badge from '@/components/ui/Badge.svelte';
  import Button from '@/components/ui/Button.svelte';
  import Card from '@/components/ui/Card.svelte';
  import CardContent from '@/components/ui/CardContent.svelte';
  import CardDescription from '@/components/ui/CardDescription.svelte';
  import CardHeader from '@/components/ui/CardHeader.svelte';
  import CardTitle from '@/components/ui/CardTitle.svelte';
  import { useI18n } from '@/lib/i18n.svelte';
  import { cn } from '@/lib/utils';
  import type {
    ComponentHealthStatus,
    StatusComponentDto,
    StatusPageProps,
  } from '@/types/pages';

  let { appName, overall, checkedAt, components }: StatusPageProps = $props();

  const i18n = useI18n();
  const t = i18n.t;

  const KNOWN_COMPONENT_KEYS: ReadonlySet<string> = new Set([
    'app',
    'database',
    'cache',
    'mail',
  ]);

  let refreshing = $state(false);

  const isOperational = $derived(overall === 'operational');
  const formattedCheckedAt = $derived(i18n.formatDate(checkedAt) || checkedAt);

  function componentIcon(key: string): LucideIcon {
    switch (key) {
      case 'app':
        return Server;
      case 'database':
        return Database;
      case 'cache':
        return Zap;
      case 'mail':
        return Mail;
      default:
        return Activity;
    }
  }

  function componentLabel(component: StatusComponentDto): string {
    if (KNOWN_COMPONENT_KEYS.has(component.key)) {
      return t(`public.status.component.${component.key}.label`);
    }
    return component.label;
  }

  function componentStatusLabel(component: StatusComponentDto): string {
    if (KNOWN_COMPONENT_KEYS.has(component.key)) {
      return t(`public.status.component.${component.key}.${component.status}`);
    }
    return statusFallbackLabel(component.status);
  }

  function componentSummary(component: StatusComponentDto): string {
    if (KNOWN_COMPONENT_KEYS.has(component.key)) {
      return t(`public.status.component.${component.key}.${component.status}`);
    }
    return component.summary;
  }

  function statusFallbackLabel(status: ComponentHealthStatus): string {
    return status === 'operational'
      ? t('public.status.badgeOperational')
      : t('public.status.badgeDegraded');
  }

  function refreshStatus(): void {
    if (refreshing) {
      return;
    }
    refreshing = true;
    router.reload({
      only: ['overall', 'checkedAt', 'components'],
      preserveScroll: true,
      onFinish: () => {
        refreshing = false;
      },
    });
  }

  const secondaryLinkClass =
    'inline-flex min-h-10 items-center justify-center gap-2 whitespace-nowrap rounded-md border border-input bg-background px-4 py-2 text-sm font-medium text-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-card';
  const primaryLinkClass =
    'inline-flex min-h-10 items-center justify-center gap-2 whitespace-nowrap rounded-md bg-primary px-4 py-2 text-sm font-medium text-primary-foreground transition-colors hover:bg-primary/90 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-card';
</script>

<svelte:head>
  <title>{t('public.status.title')} — {appName}</title>
</svelte:head>

<PublicLayout maxWidth="5xl">
  <div class="grid gap-6">
    <header class="grid gap-2">
      <h1 class="text-3xl font-semibold tracking-tight text-foreground sm:text-4xl">
        {t('public.status.title')}
      </h1>
      <p class="text-base leading-relaxed text-muted-foreground">
        {t('public.status.subtitle')}
      </p>
    </header>

    <Card class={cn(isOperational ? 'border-success/40' : 'border-warning/50')}>
      <CardHeader class="gap-4 sm:flex-row sm:items-start sm:justify-between">
        <div class="grid gap-2">
          <div class="flex flex-wrap items-center gap-2">
            <Badge variant={isOperational ? 'success' : 'warning'} class="gap-1.5 px-2.5 py-1">
              {#if isOperational}
                <CheckCircle2 class="size-3.5 shrink-0" aria-hidden="true" />
                <span>{t('public.status.badgeOperational')}</span>
              {:else}
                <TriangleAlert class="size-3.5 shrink-0" aria-hidden="true" />
                <span>{t('public.status.badgeDegraded')}</span>
              {/if}
            </Badge>
            <span class="text-xs font-medium text-muted-foreground">{appName}</span>
          </div>

          <CardTitle as="h2" class="text-2xl leading-tight">
            {isOperational
              ? t('public.status.headlineOperational')
              : t('public.status.headlineDegraded')}
          </CardTitle>

          <CardDescription class="text-sm text-foreground/85">
            {isOperational
              ? t('public.status.summaryOperational')
              : t('public.status.summaryDegraded')}
          </CardDescription>
        </div>

        <div class="flex flex-wrap items-center gap-2 sm:shrink-0">
          <Button
            variant="outline"
            type="button"
            class="min-h-10"
            disabled={refreshing}
            onclick={refreshStatus}
          >
            <RefreshCw
              class={cn('size-4 shrink-0', refreshing && 'animate-spin')}
              aria-hidden="true"
            />
            <span>{refreshing ? t('public.status.refreshing') : t('public.status.refresh')}</span>
          </Button>

          <a
            href="/status?format=json"
            target="_blank"
            rel="noopener noreferrer"
            class={secondaryLinkClass}
          >
            <span>{t('public.status.viewJson')}</span>
            <ExternalLink class="size-4 shrink-0" aria-hidden="true" />
          </a>
        </div>
      </CardHeader>

      <CardContent class="border-t border-border/60 pt-4">
        <p class="text-xs text-muted-foreground">
          {t('public.status.checkedAtLabel')}:
          <span class="ms-1 font-medium text-foreground tabular-nums">
            {formattedCheckedAt}
          </span>
        </p>
      </CardContent>
    </Card>

    <section aria-labelledby="status-components-heading" class="grid gap-4">
      <h2
        id="status-components-heading"
        class="text-lg font-semibold tracking-tight text-foreground"
      >
        {t('public.status.componentsHeading')}
      </h2>

      <div class="grid gap-4 sm:grid-cols-2">
        {#each components as component (component.key)}
          {@const Icon = componentIcon(component.key)}
          {@const healthy = component.status === 'operational'}
          <Card>
            <CardHeader class="flex-row items-start justify-between gap-3 pb-3">
              <div class="flex min-w-0 items-center gap-3">
                <span
                  class={cn(
                    'flex size-10 shrink-0 items-center justify-center rounded-lg border',
                    healthy
                      ? 'border-success/30 bg-success/10 text-success'
                      : 'border-warning/40 bg-warning/10 text-warning',
                  )}
                  aria-hidden="true"
                >
                  <Icon class="size-5" />
                </span>
                <CardTitle as="h3" class="truncate text-base">
                  {componentLabel(component)}
                </CardTitle>
              </div>

              <Badge variant={healthy ? 'success' : 'warning'} class="shrink-0 gap-1 px-2 py-1">
                {#if healthy}
                  <CheckCircle2 class="size-3.5 shrink-0" aria-hidden="true" />
                {:else}
                  <TriangleAlert class="size-3.5 shrink-0" aria-hidden="true" />
                {/if}
                <span>{componentStatusLabel(component)}</span>
              </Badge>
            </CardHeader>

            <CardContent>
              <p class="text-sm leading-relaxed text-muted-foreground">
                {componentSummary(component)}
              </p>
            </CardContent>
          </Card>
        {/each}
      </div>
    </section>

    <Card>
      <CardHeader class="gap-4 sm:flex-row sm:items-center sm:justify-between">
        <div class="grid gap-1">
          <CardTitle as="h2" class="text-base">
            {t('public.status.supportTitle')}
          </CardTitle>
          <CardDescription>
            {t('public.status.supportDescription')}
          </CardDescription>
        </div>

        <Link href="/contact" class={cn(primaryLinkClass, 'sm:shrink-0')}>
          <Mail class="size-4 shrink-0" aria-hidden="true" />
          <span>{t('public.status.supportCta')}</span>
        </Link>
      </CardHeader>
    </Card>
  </div>
</PublicLayout>
