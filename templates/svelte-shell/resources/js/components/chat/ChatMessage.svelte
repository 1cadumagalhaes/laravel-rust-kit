<script lang="ts">
  import { Link } from '@inertiajs/svelte';
  import {
    ArrowUpRight,
    Check,
    Copy,
    LifeBuoy,
    Sparkles,
    ThumbsDown,
    ThumbsUp,
  } from '@lucide/svelte';
  import { onDestroy } from 'svelte';
  import { useChatI18n } from '@/lib/i18n-chat';
  import { cn } from '@/lib/utils';
  import type { ChatFeedbackRating, ChatMessageDto, ChatMode } from '@/types/chat';
  import {
    isSafeInternalHref,
    parseMarkdown,
    type MarkdownBlock,
    type MarkdownInline,
  } from './markdown';

  const COPY_FEEDBACK_MS = 1800;

  interface Props {
    message: ChatMessageDto;
    responderName?: string;
    isStreaming?: boolean;
    feedbackPending?: boolean;
    compact?: boolean;
    onFeedback?: (payload: { messageId: string; rating: ChatFeedbackRating }) => void;
  }

  let {
    message,
    responderName = undefined,
    isStreaming = false,
    feedbackPending = false,
    compact = false,
    onFeedback = undefined,
  }: Props = $props();

  const { t, formatDate } = useChatI18n();

  let copiedMessage = $state(false);
  let copiedCodeIndex = $state<number | null>(null);
  let copyMessageTimer: ReturnType<typeof setTimeout> | null = null;
  let copyCodeTimer: ReturnType<typeof setTimeout> | null = null;
  let isUnmounted = false;

  const messageMode = $derived<ChatMode>(
    message.metadata.mode === 'support' ? 'support' : 'assistant',
  );

  const displayResponderName = $derived.by(() => {
    const custom = responderName?.trim();
    if (custom) {
      return custom;
    }
    return messageMode === 'support'
      ? t('chat.modes.support')
      : t('chat.modes.assistant');
  });

  const ticketRef = $derived.by(() => {
    const value = message.metadata.ticketRef?.trim();
    return value && value.length > 0 ? value : null;
  });

  const formattedTime = $derived(isStreaming ? '' : formatDate(message.createdAt));

  const blocks = $derived<MarkdownBlock[]>(
    message.role === 'assistant' ? parseMarkdown(message.content) : [],
  );

  const sources = $derived(
    (message.metadata.sources ?? []).map((item) => item.trim()).filter((item) => item.length > 0),
  );

  const safeActionLinks = $derived.by(() => {
    const rawLinks = message.metadata.actionLinks ?? [];
    const valid: Array<{ label: string; href: string }> = [];
    for (const link of rawLinks) {
      const safeHref = isSafeInternalHref(link.href);
      const label = link.label.trim();
      if (safeHref !== null && label.length > 0) {
        valid.push({ label, href: safeHref });
      }
    }
    return valid;
  });

  const isOptimistic = $derived(message.id.startsWith('temp-'));
  const currentFeedback = $derived<ChatFeedbackRating>(message.metadata.feedback ?? null);
  const showFooter = $derived(!isStreaming && message.role === 'assistant');
  const showCopyMessageButton = $derived(message.content.trim().length > 0);
  const showFeedbackButtons = $derived(!isOptimistic);

  async function writeClipboard(text: string): Promise<boolean> {
    if (typeof navigator === 'undefined' || !navigator.clipboard?.writeText) {
      return false;
    }
    try {
      await navigator.clipboard.writeText(text);
      return true;
    } catch {
      return false;
    }
  }

  async function copyMessage(): Promise<void> {
    const ok = await writeClipboard(message.content);
    if (isUnmounted || !ok) {
      return;
    }
    copiedMessage = true;
    if (copyMessageTimer !== null) {
      clearTimeout(copyMessageTimer);
    }
    copyMessageTimer = setTimeout(() => {
      copiedMessage = false;
      copyMessageTimer = null;
    }, COPY_FEEDBACK_MS);
  }

  async function copyCode(content: string, index: number): Promise<void> {
    const ok = await writeClipboard(content);
    if (isUnmounted || !ok) {
      return;
    }
    copiedCodeIndex = index;
    if (copyCodeTimer !== null) {
      clearTimeout(copyCodeTimer);
    }
    copyCodeTimer = setTimeout(() => {
      copiedCodeIndex = null;
      copyCodeTimer = null;
    }, COPY_FEEDBACK_MS);
  }

  function handleFeedback(rating: 'up' | 'down'): void {
    if (feedbackPending || isOptimistic) {
      return;
    }
    onFeedback?.({ messageId: message.id, rating });
  }

  onDestroy(() => {
    isUnmounted = true;
    if (copyMessageTimer !== null) {
      clearTimeout(copyMessageTimer);
      copyMessageTimer = null;
    }
    if (copyCodeTimer !== null) {
      clearTimeout(copyCodeTimer);
      copyCodeTimer = null;
    }
  });
</script>

{#snippet renderInlines(inlines: MarkdownInline[])}
  {#each inlines as inline, inlineIndex (inlineIndex)}
    {#if inline.type === 'break'}
      <br />
    {:else if inline.type === 'bold'}
      <strong class="font-semibold">{inline.text}</strong>
    {:else if inline.type === 'code'}
      <code
        class="rounded bg-muted px-1.5 py-0.5 font-mono text-[0.85em] text-foreground break-words"
      >{inline.text}</code>
    {:else}
      {inline.text}
    {/if}
  {/each}
{/snippet}

{#if message.role === 'system'}
  <div class="flex min-w-0 justify-center px-2">
    <p
      class="max-w-full rounded-full border border-border/70 bg-muted px-3 py-1 text-center text-xs text-muted-foreground break-words"
    >
      <span class="sr-only">{t('chat.message.system')}: </span>{message.content}
    </p>
  </div>
{:else if message.role === 'user'}
  <article class="flex min-w-0 flex-col items-end gap-1">
    <div class="flex max-w-full items-center gap-2 px-1 text-[11px] text-muted-foreground">
      <span class="font-medium">{t('chat.message.you')}</span>
      {#if formattedTime}
        <time datetime={message.createdAt} class="tabular-nums">
          {formattedTime}
        </time>
      {/if}
    </div>
    <div
      class={cn(
        'min-w-0 rounded-2xl rounded-tr-sm border border-primary/20 bg-primary/10 text-foreground',
        compact ? 'max-w-[92%] px-3 py-2' : 'max-w-[85%] px-4 py-2.5 sm:max-w-[75%]',
      )}
    >
      <p class="whitespace-pre-wrap text-sm leading-relaxed break-words">
        {message.content}
      </p>
    </div>
  </article>
{:else}
  <article class="flex min-w-0 items-start gap-2.5">
    <div
      class={cn(
        'mt-0.5 flex size-8 shrink-0 items-center justify-center rounded-lg border border-border/70',
        messageMode === 'support' ? 'bg-info/10 text-info' : 'bg-primary/10 text-primary',
      )}
      aria-hidden="true"
    >
      {#if messageMode === 'support'}
        <LifeBuoy class="size-4" />
      {:else}
        <Sparkles class="size-4" />
      {/if}
    </div>

    <div
      class={cn(
        'min-w-0 rounded-2xl rounded-tl-sm border border-border/80 bg-card text-card-foreground shadow-2xs',
        compact
          ? 'flex-1 px-3 py-2.5'
          : 'max-w-[calc(100%-2.75rem)] px-4 py-3 sm:max-w-[86%]',
      )}
    >
      <header class="mb-2 flex min-w-0 flex-wrap items-center gap-x-2 gap-y-1">
        <span class="truncate text-xs font-semibold text-foreground">
          {displayResponderName}
        </span>
        {#if ticketRef}
          <span
            class="inline-flex items-center rounded-md border border-border bg-surface-subtle px-1.5 py-0.5 font-mono text-[11px] font-medium leading-none text-foreground tabular-nums"
          >
            {t('chat.message.ticketLabel', { ref: ticketRef })}
          </span>
        {/if}
        {#if formattedTime}
          <time datetime={message.createdAt} class="text-[11px] text-muted-foreground tabular-nums">
            {formattedTime}
          </time>
        {/if}
      </header>

      <div class="min-w-0 space-y-2.5">
        {#each blocks as block, blockIndex (blockIndex)}
          {#if block.type === 'paragraph'}
            <p class="text-sm leading-relaxed break-words">
              {@render renderInlines(block.inlines)}
            </p>
          {:else if block.type === 'heading' && block.level === 1}
            <h3 class="text-base font-semibold tracking-tight text-foreground break-words">
              {@render renderInlines(block.inlines)}
            </h3>
          {:else if block.type === 'heading' && block.level === 2}
            <h4 class="text-sm font-semibold tracking-tight text-foreground break-words">
              {@render renderInlines(block.inlines)}
            </h4>
          {:else if block.type === 'heading'}
            <h5 class="text-sm font-medium text-foreground break-words">
              {@render renderInlines(block.inlines)}
            </h5>
          {:else if block.type === 'unordered-list'}
            <ul class="list-disc space-y-1 pl-5 text-sm leading-relaxed">
              {#each block.items as item, itemIndex (itemIndex)}
                <li class="break-words">
                  {@render renderInlines(item)}
                </li>
              {/each}
            </ul>
          {:else if block.type === 'ordered-list'}
            <ol start={block.start} class="list-decimal space-y-1 pl-5 text-sm leading-relaxed tabular-nums">
              {#each block.items as item, itemIndex (itemIndex)}
                <li class="break-words">
                  {@render renderInlines(item)}
                </li>
              {/each}
            </ol>
          {:else if block.type === 'code'}
            <div class="max-w-full min-w-0 rounded-lg border border-border bg-surface-subtle">
              <div class="flex items-center justify-between gap-2 border-b border-border/80 px-3 py-1">
                <span class="min-w-0 truncate font-mono text-xs text-muted-foreground">
                  {block.language || t('chat.message.codeBlock')}
                </span>
                <button
                  type="button"
                  class="inline-flex min-h-10 min-w-10 shrink-0 items-center justify-center gap-1.5 rounded-md px-2 text-xs font-medium text-muted-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-surface-subtle"
                  aria-label={copiedCodeIndex === blockIndex
                    ? t('chat.message.codeCopied')
                    : t('chat.message.copyCode')}
                  onclick={() => void copyCode(block.content, blockIndex)}
                >
                  {#if copiedCodeIndex === blockIndex}
                    <Check class="size-3.5 text-success" aria-hidden="true" />
                  {:else}
                    <Copy class="size-3.5" aria-hidden="true" />
                  {/if}
                  {#if !compact}
                    <span class="hidden sm:inline">
                      {copiedCodeIndex === blockIndex
                        ? t('chat.message.codeCopied')
                        : t('chat.message.copyCode')}
                    </span>
                  {/if}
                </button>
              </div>
              <pre class="overflow-x-auto p-3 text-xs leading-relaxed text-foreground"><code class="font-mono">{block.content}</code></pre>
            </div>
          {/if}
        {/each}

        {#if isStreaming}
          <span
            class="inline-block h-4 w-1.5 rounded-xs bg-primary/80 align-middle animate-pulse motion-reduce:animate-none"
            aria-hidden="true"
          ></span>
        {/if}
      </div>

      {#if showFooter && sources.length > 0}
        <div class="mt-3 flex min-w-0 flex-wrap items-center gap-1.5 border-t border-border/60 pt-2.5">
          <span class="me-1 text-[11px] font-semibold text-muted-foreground">
            {t('chat.message.sourcesLabel')}:
          </span>
          {#each sources as source, sourceIndex (`${source}-${sourceIndex}`)}
            <span
              class="max-w-full rounded-md border border-border/70 bg-muted px-2 py-0.5 text-xs text-muted-foreground break-words"
            >
              {source}
            </span>
          {/each}
        </div>
      {/if}

      {#if showFooter && safeActionLinks.length > 0}
        <div class="mt-3 flex min-w-0 flex-wrap items-center gap-2 border-t border-border/60 pt-2.5">
          <span class="sr-only">{t('chat.message.actionsLabel')}</span>
          {#each safeActionLinks as link, linkIndex (`${link.href}-${linkIndex}`)}
            <Link
              href={link.href}
              class="inline-flex min-h-10 max-w-full items-center gap-1.5 rounded-md border border-border bg-background px-3 py-1.5 text-xs font-medium text-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-card break-words"
            >
              <span class="min-w-0 break-words">{link.label}</span>
              <ArrowUpRight class="size-3.5 shrink-0 text-muted-foreground" aria-hidden="true" />
            </Link>
          {/each}
        </div>
      {/if}

      {#if showFooter && (showCopyMessageButton || showFeedbackButtons)}
        <div class="mt-2.5 flex flex-wrap items-center gap-1 border-t border-border/60 pt-2">
          {#if showCopyMessageButton}
            <button
              type="button"
              class="inline-flex min-h-10 min-w-10 items-center justify-center gap-1.5 rounded-md px-2.5 text-xs font-medium text-muted-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-card"
              aria-label={copiedMessage ? t('chat.message.copied') : t('chat.message.copy')}
              onclick={() => void copyMessage()}
            >
              {#if copiedMessage}
                <Check class="size-3.5 text-success" aria-hidden="true" />
              {:else}
                <Copy class="size-3.5" aria-hidden="true" />
              {/if}
              {#if !compact}
                <span>
                  {copiedMessage ? t('chat.message.copied') : t('chat.message.copy')}
                </span>
              {/if}
            </button>
          {/if}

          {#if showFeedbackButtons}
            <button
              type="button"
              disabled={feedbackPending}
              aria-pressed={currentFeedback === 'up'}
              aria-label={t('chat.message.feedbackUp')}
              class={cn(
                'inline-flex min-h-10 min-w-10 items-center justify-center rounded-md border transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-card disabled:pointer-events-none disabled:opacity-50',
                currentFeedback === 'up'
                  ? 'border-primary/30 bg-primary/10 text-primary'
                  : 'border-transparent text-muted-foreground hover:bg-accent hover:text-accent-foreground',
              )}
              onclick={() => handleFeedback('up')}
            >
              <ThumbsUp class="size-3.5" aria-hidden="true" />
            </button>

            <button
              type="button"
              disabled={feedbackPending}
              aria-pressed={currentFeedback === 'down'}
              aria-label={t('chat.message.feedbackDown')}
              class={cn(
                'inline-flex min-h-10 min-w-10 items-center justify-center rounded-md border transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-card disabled:pointer-events-none disabled:opacity-50',
                currentFeedback === 'down'
                  ? 'border-destructive/30 bg-destructive/10 text-destructive'
                  : 'border-transparent text-muted-foreground hover:bg-accent hover:text-accent-foreground',
              )}
              onclick={() => handleFeedback('down')}
            >
              <ThumbsDown class="size-3.5" aria-hidden="true" />
            </button>
          {/if}
        </div>
      {/if}
    </div>
  </article>
{/if}
