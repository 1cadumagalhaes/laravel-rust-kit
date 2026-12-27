<script lang="ts">
  import { AlertCircle, ArrowDown, LifeBuoy, Loader2, Sparkles, X } from '@lucide/svelte';
  import { onMount, tick, untrack } from 'svelte';
  import { Alert, AlertDescription, Button } from '@/components/ui';
  import { useChatI18n } from '@/lib/i18n-chat';
  import { cn } from '@/lib/utils';
  import type {
    ChatFeedbackRating,
    ChatMessageDto,
    ChatMode,
    ChatSuggestionDto,
  } from '@/types/chat';
  import ChatMessage from './ChatMessage.svelte';

  const NEAR_BOTTOM_THRESHOLD_PX = 80;

  interface Props {
    messages: ChatMessageDto[];
    mode: ChatMode;
    suggestions: ChatSuggestionDto[];
    responderName?: string;
    isLoading?: boolean;
    isStreaming?: boolean;
    streamingStatus?: string | null;
    streamingContent?: string;
    error?: string | null;
    canRetry?: boolean;
    feedbackPendingId?: string | null;
    compact?: boolean;
    onSelectSuggestion?: (prompt: string) => void;
    onFeedback?: (payload: { messageId: string; rating: ChatFeedbackRating }) => void;
    onRetry?: () => void;
    onDismissError?: () => void;
  }

  let {
    messages,
    mode,
    suggestions,
    responderName = undefined,
    isLoading = false,
    isStreaming = false,
    streamingStatus = null,
    streamingContent = '',
    error = null,
    canRetry = false,
    feedbackPendingId = null,
    compact = false,
    onSelectSuggestion = undefined,
    onFeedback = undefined,
    onRetry = undefined,
    onDismissError = undefined,
  }: Props = $props();

  const { t } = useChatI18n();

  let scrollEl = $state<HTMLDivElement | null>(null);
  let isNearBottom = $state(true);

  const conversationKey = $derived(messages[0]?.conversationId ?? null);

  const showEmptyState = $derived(
    !isLoading && messages.length === 0 && !isStreaming && !streamingContent,
  );

  const resolvedStreamingStatus = $derived(
    streamingStatus?.trim() ||
      (mode === 'support'
        ? t('chat.thread.streamingSupport')
        : t('chat.thread.streamingDefault')),
  );

  const syntheticStreamingMessage = $derived<ChatMessageDto>({
    id: 'temp-streaming',
    conversationId: messages[0]?.conversationId ?? '',
    role: 'assistant',
    content: streamingContent,
    metadata: { mode },
    createdAt: '',
  });

  const showScrollButton = $derived(!isNearBottom && (messages.length > 0 || isStreaming));

  function handleScroll(): void {
    const el = scrollEl;
    if (!el) {
      return;
    }
    const distanceFromBottom = el.scrollHeight - el.scrollTop - el.clientHeight;
    isNearBottom = distanceFromBottom <= NEAR_BOTTOM_THRESHOLD_PX;
  }

  function scrollToBottom(behavior: ScrollBehavior = 'auto'): void {
    const el = scrollEl;
    if (!el) {
      return;
    }
    el.scrollTo({ top: el.scrollHeight, behavior });
    isNearBottom = true;
  }

  let prevConversationKey: string | null = null;
  let prevLoading = false;
  let navInitialized = false;

  $effect(() => {
    void messages.length;
    void messages[messages.length - 1]?.id;
    void streamingContent;

    if (!untrack(() => isNearBottom)) {
      return;
    }
    void tick().then(() => {
      scrollToBottom('auto');
    });
  });

  $effect(() => {
    const nextKey = conversationKey;
    const nextLoading = isLoading;

    untrack(() => {
      if (!navInitialized) {
        navInitialized = true;
        prevConversationKey = nextKey;
        prevLoading = nextLoading;
        return;
      }

      const switchedConversation = nextKey !== prevConversationKey;
      const finishedLoading = prevLoading && !nextLoading;
      prevConversationKey = nextKey;
      prevLoading = nextLoading;

      if (!switchedConversation && !finishedLoading) {
        return;
      }

      isNearBottom = true;
      void tick().then(() => {
        scrollToBottom('auto');
      });
    });
  });

  $effect(() => {
    if (isStreaming && untrack(() => isNearBottom)) {
      void tick().then(() => {
        scrollToBottom('auto');
      });
    }
  });

  onMount(() => {
    void tick().then(() => {
      scrollToBottom('auto');
    });
  });
</script>

<div class="relative flex min-h-0 min-w-0 flex-1 flex-col bg-background">
  <div class="relative flex min-h-0 min-w-0 flex-1 flex-col">
    <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
    <div
      bind:this={scrollEl}
      role="log"
      tabindex={0}
      aria-label={t('chat.thread.regionLabel')}
      aria-relevant="additions text"
      class={cn(
        'flex min-h-0 min-w-0 flex-1 flex-col overflow-y-auto overscroll-contain focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-inset',
        compact ? 'gap-3 p-3' : 'gap-4 p-4 sm:p-6',
      )}
      onscroll={handleScroll}
    >
      {#if isLoading}
        <div role="status" aria-live="polite" class="flex flex-col gap-4 py-4">
          <div class="flex items-center justify-center gap-2 text-sm text-muted-foreground">
            <Loader2 class="size-4 animate-spin motion-reduce:animate-none" aria-hidden="true" />
            <span>{t('chat.thread.loading')}</span>
          </div>
          <div
            class="h-16 w-3/4 rounded-2xl border border-border/60 bg-muted/60 animate-pulse motion-reduce:animate-none"
            aria-hidden="true"
          ></div>
          <div
            class="ms-auto h-12 w-1/2 rounded-2xl border border-border/60 bg-muted/60 animate-pulse motion-reduce:animate-none"
            aria-hidden="true"
          ></div>
        </div>
      {:else if showEmptyState}
        <div class="flex flex-1 flex-col items-center justify-center px-2 py-8 text-center">
          <div
            class={cn(
              'mb-4 flex size-12 items-center justify-center rounded-2xl border border-border/80',
              mode === 'support' ? 'bg-info/10 text-info' : 'bg-primary/10 text-primary',
            )}
            aria-hidden="true"
          >
            {#if mode === 'support'}
              <LifeBuoy class="size-6" />
            {:else}
              <Sparkles class="size-6" />
            {/if}
          </div>

          <h2 class="text-base font-semibold tracking-tight text-foreground sm:text-lg">
            {mode === 'support'
              ? t('chat.thread.emptySupportTitle')
              : t('chat.thread.emptyAssistantTitle')}
          </h2>
          <p class="mt-1.5 max-w-md text-sm leading-relaxed text-muted-foreground">
            {mode === 'support'
              ? t('chat.thread.emptySupportDesc')
              : t('chat.thread.emptyAssistantDesc')}
          </p>

          {#if suggestions.length > 0}
            <div
              role="group"
              aria-label={t('chat.thread.suggestionsLabel')}
              class="mt-6 flex w-full max-w-xl flex-wrap justify-center gap-2"
            >
              {#each suggestions as suggestion (suggestion.id)}
                <button
                  type="button"
                  class="inline-flex min-h-10 max-w-full items-center rounded-lg border border-border bg-card px-3.5 py-2 text-start text-sm font-medium text-foreground shadow-2xs transition-colors hover:border-primary/40 hover:bg-accent/60 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background break-words"
                  onclick={() => onSelectSuggestion?.(suggestion.prompt)}
                >
                  <span class="min-w-0 break-words">{suggestion.label}</span>
                </button>
              {/each}
            </div>
          {/if}
        </div>
      {:else}
        {#each messages as message (message.id)}
          <ChatMessage
            {message}
            {responderName}
            {compact}
            feedbackPending={feedbackPendingId === message.id}
            {onFeedback}
          />
        {/each}

        {#if isStreaming}
          <div role="status" aria-live="polite" class="flex min-w-0 items-center">
            <span
              class="inline-flex max-w-full items-center gap-2 rounded-full border border-border bg-surface-subtle px-3 py-1.5 text-xs font-medium text-muted-foreground"
            >
              <Loader2
                class="size-3.5 shrink-0 animate-spin text-primary motion-reduce:animate-none"
                aria-hidden="true"
              />
              <span class="min-w-0 break-words">{resolvedStreamingStatus}</span>
            </span>
          </div>

          {#if streamingContent}
            <div aria-live="off">
              <ChatMessage
                message={syntheticStreamingMessage}
                {responderName}
                {compact}
                isStreaming={true}
              />
            </div>
          {/if}
        {/if}
      {/if}
    </div>

    {#if showScrollButton}
      <div class="pointer-events-none absolute inset-x-0 bottom-3 flex justify-center px-3">
        <button
          type="button"
          class="pointer-events-auto inline-flex min-h-10 items-center gap-1.5 rounded-full border border-border bg-popover px-3.5 py-2 text-xs font-medium text-popover-foreground shadow-md transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
          aria-label={t('chat.thread.scrollToBottom')}
          onclick={() => scrollToBottom('smooth')}
        >
          <ArrowDown class="size-3.5 shrink-0" aria-hidden="true" />
          <span class={compact ? 'sr-only' : ''}>
            {t('chat.thread.scrollToBottom')}
          </span>
        </button>
      </div>
    {/if}
  </div>

  {#if error}
    <div class={cn('shrink-0', compact ? 'px-2.5 pb-2' : 'px-4 pb-3 sm:px-6')}>
      <Alert variant="destructive" role="alert" class="flex-wrap items-start gap-2 p-3">
        <AlertCircle class="mt-0.5 size-4 shrink-0 text-destructive" aria-hidden="true" />
        <AlertDescription class="min-w-0 flex-1 basis-[12rem] text-xs text-foreground break-words sm:text-sm">
          {error}
        </AlertDescription>
        <div class="ms-auto flex shrink-0 items-center gap-1.5">
          {#if canRetry}
            <Button
              type="button"
              variant="outline"
              size="sm"
              class="min-h-10"
              onclick={() => onRetry?.()}
            >
              {t('chat.thread.retry')}
            </Button>
          {/if}
          <Button
            type="button"
            variant="ghost"
            size="icon"
            class="min-h-10 min-w-10"
            aria-label={t('chat.thread.dismissError')}
            onclick={() => onDismissError?.()}
          >
            <X class="size-4" aria-hidden="true" />
          </Button>
        </div>
      </Alert>
    </div>
  {/if}
</div>
