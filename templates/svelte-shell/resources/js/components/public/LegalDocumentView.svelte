<script lang="ts">
  import { Link, router } from '@inertiajs/svelte';
  import {
    Activity,
    ArrowUpRight,
    FileText,
    Mail,
    Scale,
    ShieldCheck,
  } from '@lucide/svelte';
  import PublicLayout from '@/layouts/PublicLayout.svelte';
  import Badge from '@/components/ui/Badge.svelte';
  import Button from '@/components/ui/Button.svelte';
  import Card from '@/components/ui/Card.svelte';
  import CardContent from '@/components/ui/CardContent.svelte';
  import CardDescription from '@/components/ui/CardDescription.svelte';
  import CardHeader from '@/components/ui/CardHeader.svelte';
  import CardTitle from '@/components/ui/CardTitle.svelte';
  import { useI18n } from '@/lib/i18n.svelte';
  import { openConsentBanner } from '@/lib/telemetry';
  import { isValidEmail } from '@/lib/validation';
  import type { LegalDocumentProps } from '@/types/pages';

  interface Props extends LegalDocumentProps {
    documentKind: 'terms' | 'privacy';
  }

  let {
    documentKind,
    title,
    subtitle,
    updatedAt,
    locale,
    meta,
    sections,
  }: Props = $props();

  const i18n = useI18n();
  const t = i18n.t;

  const CONTROL_OR_WHITESPACE_RE = /[\s\u0000-\u001F\u007F]/;

  function safeHttpUrl(raw: string): string | null {
    const trimmed = raw.trim();
    if (trimmed === '' || CONTROL_OR_WHITESPACE_RE.test(trimmed)) {
      return null;
    }
    try {
      const parsed = new URL(trimmed);
      if (parsed.protocol === 'http:' || parsed.protocol === 'https:') {
        return parsed.href;
      }
      return null;
    } catch {
      return null;
    }
  }

  function safeMailtoHref(raw: string): string | null {
    const trimmed = raw.trim();
    if (trimmed === '' || /[?#\s\u0000-\u001F\u007F]/.test(trimmed) || !isValidEmail(trimmed)) {
      return null;
    }
    return `mailto:${trimmed}`;
  }

  function handleLocaleChange(next: string): void {
    if (typeof window === 'undefined') {
      return;
    }
    router.visit(window.location.pathname + window.location.search, {
      headers: { 'Accept-Language': next },
      preserveScroll: true,
    });
  }

  const badgeLabel = $derived(
    documentKind === 'terms' ? t('public.legal.badgeTerms') : t('public.legal.badgePrivacy'),
  );
  const safeAppUrl = $derived(safeHttpUrl(meta.appUrl));
  const safeContactHref = $derived(safeMailtoHref(meta.contactEmail));
  const displayUpdatedAt = $derived(updatedAt.trim() !== '' ? updatedAt : meta.updatedAt);

  const siblingHref = $derived(documentKind === 'terms' ? '/privacy' : '/terms');
  const siblingLabel = $derived(
    documentKind === 'terms' ? t('public.legal.viewPrivacy') : t('public.legal.viewTerms'),
  );

  const tocLinkClass =
    'inline-flex min-h-9 w-full items-center rounded-md px-2.5 py-1.5 text-sm text-muted-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-card';
  const relatedLinkClass =
    'inline-flex min-h-10 items-center justify-between gap-2 rounded-md border border-border bg-background px-3 py-2 text-sm font-medium text-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-card';
  const metaLinkClass =
    'inline-flex items-center gap-1 rounded-sm font-medium text-primary underline-offset-4 hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-card';
</script>

<svelte:head>
  <title>{title} — {meta.appName}</title>
</svelte:head>

<PublicLayout maxWidth="5xl" onLocaleChange={handleLocaleChange}>
  <div class="grid gap-6 lg:gap-8">
    <header class="grid gap-3">
      <div class="flex flex-wrap items-center gap-2">
        <Badge variant="secondary" class="gap-1.5 px-2.5 py-1">
          {#if documentKind === 'terms'}
            <Scale class="size-3.5 shrink-0" aria-hidden="true" />
          {:else}
            <ShieldCheck class="size-3.5 shrink-0" aria-hidden="true" />
          {/if}
          <span>{badgeLabel}</span>
        </Badge>
      </div>
      <h1 class="text-3xl font-semibold tracking-tight text-foreground sm:text-4xl">
        {title}
      </h1>
      <p class="max-w-3xl text-base leading-relaxed text-muted-foreground">
        {subtitle}
      </p>
    </header>

    <Card>
      <CardContent class="p-5 sm:p-6">
        <dl class="grid gap-4 sm:grid-cols-2 lg:grid-cols-5">
          <div class="grid gap-1">
            <dt class="text-xs font-medium uppercase tracking-wide text-muted-foreground">
              {t('public.legal.operatorLabel')}
            </dt>
            <dd class="text-sm font-medium text-foreground">{meta.companyName}</dd>
          </div>

          <div class="grid gap-1">
            <dt class="text-xs font-medium uppercase tracking-wide text-muted-foreground">
              {t('public.legal.serviceLabel')}
            </dt>
            <dd class="text-sm font-medium text-foreground">{meta.appName}</dd>
          </div>

          <div class="grid gap-1">
            <dt class="text-xs font-medium uppercase tracking-wide text-muted-foreground">
              {t('public.legal.websiteLabel')}
            </dt>
            <dd class="min-w-0 text-sm text-foreground">
              {#if safeAppUrl}
                <a
                  href={safeAppUrl}
                  target="_blank"
                  rel="noopener noreferrer"
                  class="{metaLinkClass} max-w-full break-all"
                >
                  <span>{meta.appUrl}</span>
                  <ArrowUpRight class="size-3.5 shrink-0" aria-hidden="true" />
                </a>
              {:else}
                <span class="break-all font-medium">{meta.appUrl}</span>
              {/if}
            </dd>
          </div>

          <div class="grid gap-1">
            <dt class="text-xs font-medium uppercase tracking-wide text-muted-foreground">
              {t('public.legal.updatedLabel')}
            </dt>
            <dd class="text-sm font-medium text-foreground tabular-nums">
              {displayUpdatedAt}
            </dd>
          </div>

          <div class="grid gap-1">
            <dt class="text-xs font-medium uppercase tracking-wide text-muted-foreground">
              {t('public.legal.contactLabel')}
            </dt>
            <dd class="min-w-0 text-sm text-foreground">
              {#if safeContactHref}
                <a href={safeContactHref} class="{metaLinkClass} max-w-full break-all">
                  <span>{meta.contactEmail}</span>
                </a>
              {:else}
                <span class="break-all font-medium">{meta.contactEmail}</span>
              {/if}
            </dd>
          </div>
        </dl>
      </CardContent>
    </Card>

    <div class="grid gap-6 lg:grid-cols-[minmax(0,240px)_minmax(0,1fr)] lg:items-start">
      {#if sections.length > 0}
        <Card class="lg:sticky lg:top-6">
          <CardHeader class="p-4 pb-2">
            <CardTitle as="h2" class="text-sm font-semibold">
              {t('public.legal.tocHeading')}
            </CardTitle>
          </CardHeader>
          <CardContent class="p-3 pt-0">
            <nav aria-label={t('public.legal.tocHeading')}>
              <ul class="grid gap-0.5">
                {#each sections as section (section.id)}
                  <li>
                    <a href={`#section-${section.id}`} class={tocLinkClass}>
                      <span class="truncate">{section.heading}</span>
                    </a>
                  </li>
                {/each}
              </ul>
            </nav>
          </CardContent>
        </Card>
      {/if}

      <div class="grid min-w-0 gap-6">
        <article
          lang={locale.trim() !== '' ? locale : undefined}
          class="grid gap-4"
        >
          {#each sections as section (section.id)}
            <Card>
              <section
                id={`section-${section.id}`}
                aria-labelledby={`heading-${section.id}`}
                class="scroll-mt-6 p-6"
              >
                <h2
                  id={`heading-${section.id}`}
                  class="text-lg font-semibold leading-snug tracking-tight text-foreground sm:text-xl"
                >
                  {section.heading}
                </h2>
                <p class="mt-3 whitespace-pre-line text-sm leading-relaxed text-foreground/90 sm:text-base">
                  {section.body}
                </p>
              </section>
            </Card>
          {/each}
        </article>

        {#if documentKind === 'privacy'}
          <Card class="border-primary/30 bg-primary/5">
            <CardHeader>
              <CardTitle as="h2" class="flex items-center gap-2 text-base">
                <ShieldCheck class="size-5 shrink-0 text-primary" aria-hidden="true" />
                <span>{t('public.legal.manageConsent')}</span>
              </CardTitle>
              <CardDescription class="text-foreground/80">
                {t('public.legal.privacySettingsNote')}
              </CardDescription>
            </CardHeader>
            <CardContent>
              <Button
                variant="outline"
                type="button"
                class="min-h-10"
                onclick={() => openConsentBanner()}
              >
                <ShieldCheck class="size-4 shrink-0" aria-hidden="true" />
                <span>{t('public.legal.manageConsent')}</span>
              </Button>
            </CardContent>
          </Card>
        {/if}

        <Card>
          <CardHeader>
            <CardTitle as="h2" class="text-base">
              {t('public.legal.relatedHeading')}
            </CardTitle>
          </CardHeader>
          <CardContent class="grid gap-3 sm:grid-cols-3">
            <Link href={siblingHref} class={relatedLinkClass}>
              <span class="inline-flex items-center gap-2">
                <FileText class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" />
                <span>{siblingLabel}</span>
              </span>
              <ArrowUpRight class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" />
            </Link>

            <Link href="/contact" class={relatedLinkClass}>
              <span class="inline-flex items-center gap-2">
                <Mail class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" />
                <span>{t('public.legal.viewContact')}</span>
              </span>
              <ArrowUpRight class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" />
            </Link>

            <Link href="/status" class={relatedLinkClass}>
              <span class="inline-flex items-center gap-2">
                <Activity class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" />
                <span>{t('public.legal.viewStatus')}</span>
              </span>
              <ArrowUpRight class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" />
            </Link>
          </CardContent>
        </Card>
      </div>
    </div>
  </div>
</PublicLayout>
