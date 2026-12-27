<script lang="ts">
  import { Link } from '@inertiajs/svelte';
  import {
    Check,
    History,
    LifeBuoy,
    Maximize2,
    MessageSquare,
    Sparkles,
    SquarePen,
    X,
  } from '@lucide/svelte';
  import { Dialog } from 'bits-ui';
  import { untrack } from 'svelte';
  import DropdownMenu from '@/components/ui/DropdownMenu.svelte';
  import type { DropdownMenuAction } from '@/components/ui/types';
  import { useChat } from '@/lib/chat.svelte';
  import { useChatI18n } from '@/lib/i18n-chat';
  import { useShell } from '@/lib/shell.svelte';
  import { cn } from '@/lib/utils';
  import type { ChatFeedbackRating, ChatMode } from '@/types/chat';
  import ChatComposer from './ChatComposer.svelte';
  import ChatThread from './ChatThread.svelte';

  const shell = useShell();
  const { t } = useChatI18n();
  const chat = useChat({ autoLoad: false });

  let open = $state(false);
  let draft = $state('');
  let triggerButton = $state<HTMLButtonElement | null>(null);
  let composerRef = $state<{ focus: () => void } | null>(null);

  const isChatRoute = $derived.by(() => {
    const cleanPath = shell.url.split('?')[0]?.split('#')[0] ?? '/';
    const normalized = cleanPath.replace(/\/+$/, '') || '/';
    return normalized === '/chat' || normalized.startsWith('/chat/');
  });

  const shouldRender = $derived(Boolean(shell.user) && !isChatRoute);

  const conversationMenuItems = $derived<DropdownMenuAction[]>(
    chat.sortedConversations.slice(0, 15).map((conversation) => ({
      id: conversation.id,
      label: conversation.title.trim() || t('chat.sidebar.untitled'),
      description:
        conversation.mode === 'support'
          ? t('chat.modes.supportShort')
          : t('chat.modes.assistantShort'),
    })),
  );

  $effect(() => {
    void shell.url;
    untrack(() => {
      open = false;
    });
  });

  $effect(() => {
    if (!shouldRender) {
      untrack(() => {
        open = false;
      });
    }
  });

  $effect(() => {
    if (open) {
      untrack(() => {
        if (shouldRender && !chat.hasLoaded && !chat.isLoadingConversations) {
          void chat.loadConversations();
        }
      });
    }
  });

  function handleSelectConversation(id: string): void {
    void chat.selectConversation(id);
  }

  function handleNewConversation(): void {
    draft = '';
    chat.startNewConversation();
    composerRef?.focus();
  }

  function handleModeChange(mode: ChatMode): void {
    if (chat.activeMode === mode || chat.isStreaming) {
      return;
    }
    void chat.setMode(mode);
  }

  function handleSend(content: string): void {
    const trimmed = content.trim();
    if (trimmed === '' || chat.isStreaming) {
      return;
    }
    draft = '';
    void chat.sendMessage(trimmed);
  }

  function handleFeedback(payload: { messageId: string; rating: ChatFeedbackRating }): void {
    void chat.submitFeedback(payload.messageId, payload.rating);
  }

  function handleCloseAutoFocus(event: Event): void {
    if (!shouldRender) {
      return;
    }
    event.preventDefault();
    triggerButton?.focus();
  }

  function modeButtonClass(active: boolean): string {
    return cn(
      'inline-flex min-h-10 flex-1 items-center justify-center gap-1.5 whitespace-nowrap rounded-md px-2.5 text-xs font-medium transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring disabled:pointer-events-none disabled:opacity-50',
      active
        ? 'bg-background text-foreground shadow-2xs'
        : 'text-muted-foreground hover:text-foreground',
    );
  }
</script>

{#if shouldRender}
  <button
    bind:this={triggerButton}
    type="button"
    class={cn(
      'fixed end-4 z-40 inline-flex min-h-12 min-w-12 items-center justify-center rounded-full bg-primary text-primary-foreground shadow-lg transition-[transform,bottom,background-color] duration-200 hover:bg-primary/90 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background sm:end-6',
      shell.activeToast ? 'bottom-56' : 'bottom-4 sm:bottom-6',
    )}
    aria-label={t('chat.widget.open')}
    title={t('chat.widget.open')}
    aria-expanded={open}
    aria-haspopup="dialog"
    onclick={() => {
      open = true;
    }}
  >
    <MessageSquare class="size-5" aria-hidden="true" />
  </button>

  <Dialog.Root bind:open>
    <Dialog.Portal>
      <Dialog.Overlay class="fixed inset-0 z-50 bg-overlay/25 sm:bg-transparent" />
      <Dialog.Content
        class="fixed inset-x-3 bottom-3 z-50 mx-auto flex h-[min(36rem,calc(100dvh-2rem))] w-[min(25rem,calc(100vw-1.5rem))] flex-col overflow-hidden rounded-2xl border border-border bg-card text-card-foreground shadow-2xl focus:outline-none sm:inset-x-auto sm:end-6 sm:bottom-6 sm:mx-0 sm:h-[min(36rem,calc(100dvh-5rem))]"
        onCloseAutoFocus={handleCloseAutoFocus}
      >
        <header class="border-b border-border bg-card px-3 py-2.5">
          <div class="flex items-center justify-between gap-2">
            <div class="min-w-0 flex-1">
              <Dialog.Title class="truncate text-sm font-semibold text-foreground">
                {t('chat.widget.title')}
              </Dialog.Title>
              <Dialog.Description class="sr-only">
                {t('chat.widget.description')}
              </Dialog.Description>
            </div>

            <div class="flex shrink-0 items-center gap-0.5">
              {#if chat.sortedConversations.length > 0}
                <DropdownMenu
                  items={conversationMenuItems}
                  label={t('chat.sidebar.title')}
                  side="bottom"
                  align="end"
                  contentClass="w-64 max-h-72 overflow-y-auto"
                  onSelect={handleSelectConversation}
                >
                  {#snippet trigger({ props: triggerProps })}
                    <button
                      {...triggerProps}
                      type="button"
                      class="inline-flex size-10 min-h-10 min-w-10 items-center justify-center rounded-lg text-muted-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
                      aria-label={t('chat.widget.conversationsMenu')}
                      title={t('chat.widget.conversationsMenu')}
                    >
                      <History class="size-4" aria-hidden="true" />
                    </button>
                  {/snippet}

                  {#snippet item(action)}
                    <div class="flex min-w-0 flex-1 items-center justify-between gap-2">
                      <div class="flex min-w-0 flex-col">
                        <span class="truncate font-medium">{action.label}</span>
                        {#if action.description}
                          <span class="truncate text-xs text-muted-foreground">
                            {action.description}
                          </span>
                        {/if}
                      </div>
                      {#if action.id === chat.activeConversation?.id}
                        <Check class="size-4 shrink-0 text-primary" aria-hidden="true" />
                      {/if}
                    </div>
                  {/snippet}
                </DropdownMenu>
              {/if}

              <button
                type="button"
                class="inline-flex size-10 min-h-10 min-w-10 items-center justify-center rounded-lg text-muted-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
                aria-label={t('chat.sidebar.newConversation')}
                title={t('chat.sidebar.newConversation')}
                onclick={handleNewConversation}
              >
                <SquarePen class="size-4" aria-hidden="true" />
              </button>

              <Link
                href="/chat"
                class="inline-flex size-10 min-h-10 min-w-10 items-center justify-center rounded-lg text-muted-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
                aria-label={t('chat.widget.openFullScreen')}
                title={t('chat.widget.openFullScreen')}
                onclick={() => {
                  open = false;
                }}
              >
                <Maximize2 class="size-4" aria-hidden="true" />
              </Link>

              <Dialog.Close
                class="inline-flex size-10 min-h-10 min-w-10 items-center justify-center rounded-lg text-muted-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
                aria-label={t('chat.widget.close')}
                title={t('chat.widget.close')}
              >
                <X class="size-4" aria-hidden="true" />
              </Dialog.Close>
            </div>
          </div>

          <div
            role="group"
            aria-label={t('chat.modes.label')}
            class="mt-2 flex items-center gap-0.5 rounded-lg border border-border/80 bg-surface-subtle p-0.5"
          >
            <button
              type="button"
              aria-pressed={chat.activeMode === 'assistant'}
              disabled={chat.isStreaming}
              class={modeButtonClass(chat.activeMode === 'assistant')}
              onclick={() => handleModeChange('assistant')}
            >
              <Sparkles class="size-3.5 shrink-0" aria-hidden="true" />
              <span>{t('chat.modes.assistantShort')}</span>
            </button>
            <button
              type="button"
              aria-pressed={chat.activeMode === 'support'}
              disabled={chat.isStreaming}
              class={modeButtonClass(chat.activeMode === 'support')}
              onclick={() => handleModeChange('support')}
            >
              <LifeBuoy class="size-3.5 shrink-0" aria-hidden="true" />
              <span>{t('chat.modes.supportShort')}</span>
            </button>
          </div>
        </header>

        <div class="flex min-h-0 min-w-0 flex-1 flex-col bg-background">
          <ChatThread
            messages={chat.messages}
            mode={chat.activeMode}
            suggestions={chat.filteredSuggestions}
            responderName={chat.responderName}
            isLoading={chat.isLoadingMessages}
            isStreaming={chat.isStreaming}
            streamingStatus={chat.streamingStatus || null}
            streamingContent={chat.streamingContent}
            error={chat.error}
            canRetry={Boolean(chat.lastFailedPrompt)}
            feedbackPendingId={chat.feedbackPendingId}
            compact
            onSelectSuggestion={handleSend}
            onFeedback={handleFeedback}
            onRetry={() => void chat.retryLastMessage()}
            onDismissError={chat.clearError}
          />
        </div>

        <ChatComposer
          bind:this={composerRef}
          bind:value={draft}
          mode={chat.activeMode}
          isStreaming={chat.isStreaming}
          compact
          onSend={handleSend}
          onStop={chat.stopStreaming}
        />
      </Dialog.Content>
    </Dialog.Portal>
  </Dialog.Root>
{/if}
