<script lang="ts">
  import { onDestroy } from 'svelte';
  import {
    Check,
    Code2,
    Copy,
    Eye,
    FileText,
    LoaderCircle,
    Mail,
    Monitor,
    RefreshCw,
    Smartphone,
    TriangleAlert,
  } from '@lucide/svelte';
  import Alert from '@/components/ui/Alert.svelte';
  import AlertDescription from '@/components/ui/AlertDescription.svelte';
  import Button from '@/components/ui/Button.svelte';
  import { useI18n } from '@/lib/i18n.svelte';
  import type { EmailTemplatePreviewDto } from '@/types/admin';
  import type { PreviewMode, PreviewStatus, PreviewViewport } from './types';

  interface Props {
    preview: EmailTemplatePreviewDto | null;
    status: PreviewStatus;
    errorMessage: string;
    fallbackSubject: string;
    sampleVariables: Record<string, string>;
    templateKey: string;
    onRefresh: () => void;
  }

  let {
    preview,
    status,
    errorMessage,
    fallbackSubject,
    sampleVariables,
    templateKey,
    onRefresh,
  }: Props = $props();

  const i18n = useI18n();
  const t = i18n.t;

  let viewport = $state<PreviewViewport>('desktop');
  let mode = $state<PreviewMode>('visual');
  let copiedTarget = $state<'text' | 'source' | null>(null);
  let copyError = $state(false);
  let copyResetTimer: ReturnType<typeof setTimeout> | null = null;

  onDestroy(() => {
    if (copyResetTimer !== null) {
      clearTimeout(copyResetTimer);
    }
  });

  const envelopeFrom = $derived(
    sampleVariables.support_email?.trim() || 'support@example.test',
  );

  const envelopeTo = $derived(
    sampleVariables.user_name?.trim() || 'recipient@example.test',
  );

  const envelopeSubject = $derived.by(() => {
    if (preview?.subject && preview.subject.trim() !== '') {
      return preview.subject;
    }
    return fallbackSubject || '—';
  });

  const statusMeta = $derived.by(() => {
    switch (status) {
      case 'loading':
        return {
          label: t('admin.mail.studio.previewStatusLoading'),
          dotClass: 'bg-info',
          pillClass: 'border-info/30 bg-info/10 text-foreground',
        };
      case 'live':
        return {
          label: t('admin.mail.studio.previewStatusLive'),
          dotClass: 'bg-success',
          pillClass: 'border-success/30 bg-success/10 text-foreground',
        };
      case 'error':
        return {
          label: t('admin.mail.studio.previewStatusError'),
          dotClass: 'bg-destructive',
          pillClass: 'border-destructive/30 bg-destructive/10 text-foreground',
        };
      case 'idle':
      default:
        return {
          label: t('admin.mail.studio.previewStatusIdle'),
          dotClass: 'bg-muted-foreground/50',
          pillClass: 'border-border bg-muted text-muted-foreground',
        };
    }
  });

  const modeTabs = $derived([
    { id: 'visual' as const, label: t('admin.mail.studio.modeVisual'), icon: Eye },
    { id: 'text' as const, label: t('admin.mail.studio.modeText'), icon: FileText },
    { id: 'source' as const, label: t('admin.mail.studio.modeSource'), icon: Code2 },
  ]);

  async function copyOutput(target: 'text' | 'source', content: string): Promise<void> {
    copyError = false;
    try {
      if (typeof navigator !== 'undefined' && navigator.clipboard?.writeText) {
        await navigator.clipboard.writeText(content);
      } else {
        throw new Error('clipboard unavailable');
      }
      copiedTarget = target;
      if (copyResetTimer !== null) {
        clearTimeout(copyResetTimer);
      }
      copyResetTimer = setTimeout(() => {
        copiedTarget = null;
      }, 2000);
    } catch {
      copyError = true;
    }
  }
</script>

<section
  class="@container flex h-full min-w-0 flex-1 flex-col overflow-hidden rounded-xl border border-border bg-card shadow-[var(--shadow-card)]"
  aria-label={t('admin.mail.previewHeading')}
>
  <!-- Preview Controls Bar -->
  <div
    class="flex flex-wrap items-center justify-between gap-2 border-b border-border bg-muted/35 px-3 py-2.5 @[620px]:flex-nowrap"
  >
    <!-- Output Mode Segmented Tabs -->
    <div
      role="tablist"
      aria-label={t('admin.mail.studio.modeLabel')}
      class="inline-flex shrink-0 flex-wrap items-center gap-0.5 rounded-lg bg-muted p-0.5 @[620px]:flex-nowrap"
    >
      {#each modeTabs as tab (tab.id)}
        {const isSelected = $derived(mode === tab.id)}
        <button
          id="mail-preview-tab-{tab.id}"
          type="button"
          role="tab"
          aria-selected={isSelected}
          aria-controls="mail-preview-panel-{tab.id}"
          class="inline-flex min-h-8 items-center gap-1.5 whitespace-nowrap rounded-md px-2.5 py-1 text-xs font-medium transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background {isSelected
            ? 'bg-background text-foreground shadow-sm'
            : 'text-muted-foreground hover:text-foreground'}"
          onclick={() => {
            mode = tab.id;
          }}
        >
          <tab.icon class="size-3.5 shrink-0" aria-hidden="true" />
          <span class="whitespace-nowrap">{tab.label}</span>
        </button>
      {/each}
    </div>

    <!-- Status Pill + Viewport Switcher + Manual Refresh -->
    <div class="flex shrink-0 flex-wrap items-center gap-2 @[620px]:flex-nowrap">
      <span
        role="status"
        class="inline-flex items-center gap-1.5 whitespace-nowrap rounded-full border px-2.5 py-1 text-[11px] font-medium leading-none {statusMeta.pillClass}"
      >
        {#if status === 'loading'}
          <LoaderCircle class="size-3 animate-spin" aria-hidden="true" />
        {:else}
          <span class="size-1.5 rounded-full {statusMeta.dotClass}" aria-hidden="true"></span>
        {/if}
        {statusMeta.label}
      </span>

      {#if mode === 'visual'}
        <div
          role="group"
          aria-label={t('admin.mail.studio.viewportLabel')}
          class="inline-flex items-center gap-0.5 rounded-lg bg-muted p-0.5"
        >
          <button
            type="button"
            aria-pressed={viewport === 'desktop'}
            aria-label={t('admin.mail.studio.viewportDesktop')}
            title={t('admin.mail.studio.viewportDesktop')}
            class="inline-flex min-h-8 min-w-8 items-center justify-center rounded-md transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring {viewport === 'desktop'
              ? 'bg-background text-foreground shadow-sm'
              : 'text-muted-foreground hover:text-foreground'}"
            onclick={() => {
              viewport = 'desktop';
            }}
          >
            <Monitor class="size-3.5" aria-hidden="true" />
          </button>
          <button
            type="button"
            aria-pressed={viewport === 'mobile'}
            aria-label={t('admin.mail.studio.viewportMobileHint')}
            title={t('admin.mail.studio.viewportMobileHint')}
            class="inline-flex min-h-8 min-w-8 items-center justify-center rounded-md transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring {viewport === 'mobile'
              ? 'bg-background text-foreground shadow-sm'
              : 'text-muted-foreground hover:text-foreground'}"
            onclick={() => {
              viewport = 'mobile';
            }}
          >
            <Smartphone class="size-3.5" aria-hidden="true" />
          </button>
        </div>
      {/if}

      <button
        type="button"
        aria-label={t('admin.mail.studio.previewRefresh')}
        title={t('admin.mail.studio.previewRefresh')}
        disabled={status === 'loading'}
        class="inline-flex min-h-9 min-w-9 items-center justify-center rounded-md border border-border bg-background text-muted-foreground transition-colors hover:bg-accent hover:text-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring disabled:cursor-not-allowed disabled:opacity-50"
        onclick={onRefresh}
      >
        <RefreshCw
          class="size-3.5 {status === 'loading' ? 'animate-spin' : ''}"
          aria-hidden="true"
        />
      </button>
    </div>
  </div>

  <!-- Email Client Envelope Header -->
  <div class="grid gap-1.5 border-b border-border bg-background px-4 py-3">
    <div class="flex items-baseline gap-2 text-xs">
      <span class="w-12 shrink-0 text-muted-foreground">
        {t('admin.mail.studio.envelopeFrom')}
      </span>
      <span class="truncate font-mono text-foreground">{envelopeFrom}</span>
    </div>
    <div class="flex items-baseline gap-2 text-xs">
      <span class="w-12 shrink-0 text-muted-foreground">
        {t('admin.mail.studio.envelopeTo')}
      </span>
      <span class="truncate text-foreground">{envelopeTo}</span>
    </div>
    <div class="flex items-baseline gap-2 pt-0.5 text-xs">
      <span class="w-12 shrink-0 text-muted-foreground">
        {t('admin.mail.studio.envelopeSubject')}
      </span>
      <p class="min-w-0 break-words text-sm font-semibold text-foreground">
        {envelopeSubject}
      </p>
    </div>
  </div>

  <!-- Error Notice -->
  {#if errorMessage}
    <div class="px-4 pt-3">
      <Alert variant="destructive" role="alert">
        <TriangleAlert class="mt-0.5 size-4 shrink-0 text-destructive" aria-hidden="true" />
        <AlertDescription class="text-xs text-foreground/90">
          {errorMessage}
        </AlertDescription>
      </Alert>
    </div>
  {/if}

  <!-- Preview Body Area -->
  <div class="flex flex-1 flex-col bg-muted/35 p-3 sm:p-5">
    {#if !preview && status === 'loading'}
      <div
        class="flex min-h-[600px] flex-1 flex-col items-center justify-center gap-2 rounded-lg border border-dashed border-border bg-background px-6 text-center"
      >
        <LoaderCircle class="size-6 animate-spin text-muted-foreground" aria-hidden="true" />
        <p class="text-sm text-muted-foreground">
          {t('admin.mail.studio.previewLoadingOverlay')}
        </p>
      </div>
    {:else if !preview}
      <div
        class="flex min-h-[600px] flex-1 flex-col items-center justify-center gap-2 rounded-lg border border-dashed border-border bg-background px-6 text-center"
      >
        <Mail class="size-6 text-muted-foreground" aria-hidden="true" />
        <p class="text-sm text-muted-foreground">{t('admin.mail.previewEmpty')}</p>
      </div>
    {:else}
      <!-- Visual (HTML) iframe -->
      <div
        hidden={mode !== 'visual'}
        id="mail-preview-panel-visual"
        role="tabpanel"
        aria-labelledby="mail-preview-tab-visual"
        class={mode === 'visual' ? 'flex flex-1 flex-col' : 'hidden'}
      >
        <div
          class="flex flex-1 flex-col overflow-hidden bg-white transition-[max-width] duration-200 {viewport === 'mobile'
            ? 'mx-auto w-[375px] max-w-full rounded-2xl border-2 border-border shadow-md'
            : 'mx-auto w-full rounded-lg border border-border shadow-sm'}"
        >
          <iframe
            sandbox=""
            srcdoc={preview.html}
            title={t('admin.mail.previewIframeTitle', { template: templateKey })}
            class="block min-h-[600px] w-full flex-1 border-0 bg-white"
          ></iframe>
        </div>
      </div>

      <!-- Plain Text -->
      <div
        hidden={mode !== 'text'}
        id="mail-preview-panel-text"
        role="tabpanel"
        aria-labelledby="mail-preview-tab-text"
        class={mode === 'text' ? 'flex flex-1 flex-col gap-2' : 'hidden'}
      >
        <div class="flex items-center justify-between gap-2">
          <span class="text-xs font-medium text-muted-foreground">
            {t('admin.mail.previewTabText')}
          </span>
          <Button
            variant="outline"
            size="sm"
            class="min-h-8 px-2.5 text-xs"
            onclick={() => {
              void copyOutput('text', preview.text);
            }}
          >
            {#if copiedTarget === 'text'}
              <Check class="size-3.5 text-success" aria-hidden="true" />
            {:else}
              <Copy class="size-3.5" aria-hidden="true" />
            {/if}
            {copiedTarget === 'text'
              ? t('admin.mail.studio.copied')
              : t('admin.mail.studio.copyText')}
          </Button>
        </div>
        {#if copyError}
          <p class="text-xs text-destructive" role="alert">
            {t('admin.mail.studio.copyError')}
          </p>
        {/if}
        {#if preview.text}
          <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
          <pre
            class="min-h-[560px] flex-1 overflow-auto whitespace-pre-wrap break-words rounded-lg border border-border bg-background p-4 font-mono text-xs leading-relaxed text-foreground"
            tabindex="0"
          >{preview.text}</pre>
        {:else}
          <p
            class="rounded-lg border border-dashed border-border bg-background p-6 text-center text-xs text-muted-foreground"
          >
            {t('admin.mail.studio.textEmpty')}
          </p>
        {/if}
      </div>

      <!-- HTML Source -->
      <div
        hidden={mode !== 'source'}
        id="mail-preview-panel-source"
        role="tabpanel"
        aria-labelledby="mail-preview-tab-source"
        class={mode === 'source' ? 'flex flex-1 flex-col gap-2' : 'hidden'}
      >
        <div class="flex items-center justify-between gap-2">
          <span class="text-xs font-medium text-muted-foreground">
            {t('admin.mail.studio.modeSource')}
          </span>
          <Button
            variant="outline"
            size="sm"
            class="min-h-8 px-2.5 text-xs"
            onclick={() => {
              void copyOutput('source', preview.html);
            }}
          >
            {#if copiedTarget === 'source'}
              <Check class="size-3.5 text-success" aria-hidden="true" />
            {:else}
              <Copy class="size-3.5" aria-hidden="true" />
            {/if}
            {copiedTarget === 'source'
              ? t('admin.mail.studio.copied')
              : t('admin.mail.studio.copyHtml')}
          </Button>
        </div>
        {#if copyError}
          <p class="text-xs text-destructive" role="alert">
            {t('admin.mail.studio.copyError')}
          </p>
        {/if}
        {#if preview.html}
          <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
          <pre
            class="min-h-[560px] flex-1 overflow-auto whitespace-pre-wrap break-words rounded-lg border border-border bg-background p-4 font-mono text-xs leading-relaxed text-foreground"
            tabindex="0"
          >{preview.html}</pre>
        {:else}
          <p
            class="rounded-lg border border-dashed border-border bg-background p-6 text-center text-xs text-muted-foreground"
          >
            {t('admin.mail.studio.sourceEmpty')}
          </p>
        {/if}
      </div>
    {/if}
  </div>
</section>
