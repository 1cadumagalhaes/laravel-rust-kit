<script lang="ts">
  import { LifeBuoy, PanelRight, Plus, Sparkles, X } from '@lucide/svelte';
  import { Dialog } from 'bits-ui';
  import { untrack } from 'svelte';
  import { useChat, type UseChatOptions } from '@/lib/chat.svelte';
  import { useChatI18n } from '@/lib/i18n-chat';
  import { cn } from '@/lib/utils';
  import type {
    ChatConversationDto,
    ChatFeedbackRating,
    ChatMessageDto,
    ChatMode,
    ChatSuggestionDto,
  } from '@/types/chat';
  import ChatComposer from './ChatComposer.svelte';
  import ChatConversationList from './ChatConversationList.svelte';
  import ChatThread from './ChatThread.svelte';

  interface Props {
    initialConversations?: ChatConversationDto[];
    initialActiveConversation?: ChatConversationDto | null;
    initialMessages?: ChatMessageDto[];
    initialSuggestions?: ChatSuggestionDto[];
    defaultMode?: ChatMode;
    responderName?: string;
    class?: string;
  }

  let {
    initialConversations = undefined,
    initialActiveConversation = undefined,
    initialMessages = undefined,
    initialSuggestions = undefined,
    defaultMode = undefined,
    responderName = undefined,
    class: className = undefined,
  }: Props = $props();

  const { t } = useChatI18n();

  const chatOptions: UseChatOptions = untrack(() => {
    const opts: UseChatOptions = {};
    if (initialConversations !== undefined) {
      opts.initialConversations = initialConversations;
    }
    if (initialActiveConversation !== undefined) {
      opts.initialActiveConversation = initialActiveConversation;
    }
    if (initialMessages !== undefined) {
      opts.initialMessages = initialMessages;
    }
    if (initialSuggestions !== undefined) {
      opts.initialSuggestions = initialSuggestions;
    }
    if (defaultMode !== undefined) {
      opts.defaultMode = defaultMode;
    }
    if (responderName !== undefined) {
      opts.responderName = responderName;
    }
    return opts;
  });

  const chat = useChat(chatOptions);

  let draft = $state('');
  let drawerOpen = $state(false);
  let desktopRailOpen = $state(true);
  let drawerTrigger = $state<HTMLButtonElement | null>(null);
  let composerRef = $state<{ focus: () => void } | null>(null);

  let syncedInitialized = false;
  let prevDefaultMode: ChatMode | undefined = undefined;
  let prevActiveConversation: ChatConversationDto | null | undefined = undefined;

  $effect(() => {
    const nextMode = defaultMode;
    const nextActive = initialActiveConversation;

    untrack(() => {
      if (!syncedInitialized) {
        syncedInitialized = true;
        prevDefaultMode = nextMode;
        prevActiveConversation = nextActive;
        return;
      }

      const modeChanged = nextMode !== prevDefaultMode;
      const activeIdChanged = (nextActive?.id ?? null) !== (prevActiveConversation?.id ?? null);
      const resolvedMode: ChatMode = nextActive?.mode ?? nextMode ?? 'assistant';
      const localDiffersFromIncoming =
        nextActive !== prevActiveConversation &&
        ((chat.activeConversation?.id ?? null) !== (nextActive?.id ?? null) ||
          chat.activeMode !== resolvedMode);

      prevDefaultMode = nextMode;
      prevActiveConversation = nextActive;

      if (!modeChanged && !activeIdChanged && !localDiffersFromIncoming) {
        return;
      }

      drawerOpen = false;
      draft = '';

      if (initialConversations !== undefined) {
        chat.conversations = [...initialConversations];
      }
      if (initialSuggestions !== undefined) {
        chat.suggestions = [...initialSuggestions];
      }

      // Synchronously aborts any in-flight stream/selection/creation and resets errors & mode
      // (do NOT call chat.setMode, which would PATCH the old conversation's mode on the server!)
      chat.startNewConversation(resolvedMode);

      if (nextActive) {
        chat.activeConversation = nextActive;
        if (initialMessages !== undefined) {
          chat.messages = [...initialMessages];
        } else {
          void chat.selectConversation(nextActive.id);
        }
      }
    });
  });

  const activeTitle = $derived.by(() => {
    const current = chat.activeConversation;
    if (!current) {
      return '';
    }
    return current.title.trim() || t('chat.sidebar.untitled');
  });

  function handleSelectConversation(id: string): void {
    drawerOpen = false;
    void chat.selectConversation(id);
  }

  function handleNewConversation(): void {
    drawerOpen = false;
    draft = '';
    chat.startNewConversation();
    composerRef?.focus();
  }

  function handleRename(payload: { id: string; title: string }): void {
    void chat.renameConversation(payload.id, payload.title);
  }

  function handleTogglePin(id: string): void {
    void chat.togglePinConversation(id);
  }

  function handleDelete(id: string): void {
    void chat.deleteConversation(id);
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

  function handleDrawerCloseAutoFocus(event: Event): void {
    event.preventDefault();
    drawerTrigger?.focus();
  }

  function modeButtonClass(active: boolean): string {
    return cn(
      'inline-flex min-h-10 items-center justify-center gap-1.5 whitespace-nowrap rounded-md px-2.5 text-xs font-medium transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring disabled:pointer-events-none disabled:opacity-50 sm:px-3 sm:text-sm',
      active
        ? 'bg-background text-foreground shadow-2xs'
        : 'text-muted-foreground hover:text-foreground',
    );
  }
</script>

<section
  class={cn(
    'kit-card flex h-[calc(100dvh-7.5rem)] min-h-[28rem] w-full min-w-0 overflow-hidden rounded-xl bg-card text-card-foreground md:h-[calc(100dvh-4.5rem)]',
    className,
  )}
  aria-label={t('chat.pageTitle')}
>
  <div class="flex min-h-0 min-w-0 flex-1 flex-col bg-background">
    <header
      class="flex min-w-0 flex-wrap items-center justify-between gap-2 border-b border-border bg-card px-3 py-2.5 sm:px-4"
    >
      <div class="flex min-w-0 flex-1 items-center gap-2 sm:gap-3">
        <div
          role="group"
          aria-label={t('chat.modes.label')}
          class="inline-flex min-w-0 shrink-0 items-center gap-0.5 rounded-lg border border-border/80 bg-surface-subtle p-0.5"
        >
          <button
            type="button"
            aria-pressed={chat.activeMode === 'assistant'}
            disabled={chat.isStreaming}
            class={modeButtonClass(chat.activeMode === 'assistant')}
            onclick={() => handleModeChange('assistant')}
          >
            <Sparkles class="size-3.5 shrink-0" aria-hidden="true" />
            <span class="sm:hidden">{t('chat.modes.assistantShort')}</span>
            <span class="hidden sm:inline">{t('chat.modes.assistant')}</span>
          </button>
          <button
            type="button"
            aria-pressed={chat.activeMode === 'support'}
            disabled={chat.isStreaming}
            class={modeButtonClass(chat.activeMode === 'support')}
            onclick={() => handleModeChange('support')}
          >
            <LifeBuoy class="size-3.5 shrink-0" aria-hidden="true" />
            <span class="sm:hidden">{t('chat.modes.supportShort')}</span>
            <span class="hidden sm:inline">{t('chat.modes.support')}</span>
          </button>
        </div>

        {#if activeTitle}
          <p
            class="hidden min-w-0 truncate text-sm font-medium text-muted-foreground sm:block"
            title={activeTitle}
          >
            {activeTitle}
          </p>
        {/if}
      </div>

      <div class="flex shrink-0 items-center gap-1">
        <button
          type="button"
          class={cn(
            'inline-flex min-h-10 min-w-10 shrink-0 items-center justify-center rounded-lg text-muted-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring',
            desktopRailOpen ? 'lg:hidden' : '',
          )}
          aria-label={t('chat.sidebar.newConversation')}
          title={t('chat.sidebar.newConversation')}
          onclick={handleNewConversation}
        >
          <Plus class="size-5" aria-hidden="true" />
        </button>

        <button
          bind:this={drawerTrigger}
          type="button"
          class="inline-flex min-h-10 min-w-10 shrink-0 items-center justify-center rounded-lg text-muted-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring lg:hidden"
          aria-label={drawerOpen ? t('chat.sidebar.close') : t('chat.sidebar.open')}
          title={drawerOpen ? t('chat.sidebar.close') : t('chat.sidebar.open')}
          aria-haspopup="dialog"
          aria-controls="chat-conversations-drawer"
          aria-expanded={drawerOpen}
          onclick={() => {
            drawerOpen = true;
          }}
        >
          <PanelRight class="size-5" aria-hidden="true" />
        </button>

        <button
          type="button"
          aria-label={desktopRailOpen ? t('chat.sidebar.close') : t('chat.sidebar.open')}
          title={desktopRailOpen ? t('chat.sidebar.close') : t('chat.sidebar.open')}
          aria-controls="chat-conversations-rail"
          aria-expanded={desktopRailOpen}
          class={cn(
            'hidden min-h-10 min-w-10 shrink-0 items-center justify-center rounded-lg transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring lg:inline-flex',
            desktopRailOpen
              ? 'bg-accent/60 text-accent-foreground hover:bg-accent'
              : 'text-muted-foreground hover:bg-accent hover:text-accent-foreground',
          )}
          onclick={() => {
            desktopRailOpen = !desktopRailOpen;
          }}
        >
          <PanelRight class="size-5" aria-hidden="true" />
        </button>
      </div>
    </header>

    <div class="flex min-h-0 min-w-0 flex-1 flex-col">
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
      onSend={handleSend}
      onStop={chat.stopStreaming}
    />
  </div>

  {#if desktopRailOpen}
    <div
      id="chat-conversations-rail"
      class="hidden lg:flex lg:w-72 lg:shrink-0 lg:flex-col lg:border-s lg:border-border lg:bg-surface-subtle/50"
    >
      <ChatConversationList
        conversations={chat.sortedConversations}
        activeConversationId={chat.activeConversation?.id ?? null}
        loading={chat.isLoadingConversations}
        busyConversationId={chat.busyConversationId}
        onSelect={handleSelectConversation}
        onCreate={handleNewConversation}
        onRename={handleRename}
        onTogglePin={handleTogglePin}
        onDelete={handleDelete}
      />
    </div>
  {/if}

  <Dialog.Root bind:open={drawerOpen}>
    <Dialog.Portal>
      <Dialog.Overlay class="fixed inset-0 z-50 bg-overlay lg:hidden" />
      <Dialog.Content
        id="chat-conversations-drawer"
        class="fixed inset-y-0 end-0 z-50 flex w-[min(20rem,88vw)] flex-col border-s border-border bg-card text-card-foreground shadow-lg focus:outline-none lg:hidden"
        onCloseAutoFocus={handleDrawerCloseAutoFocus}
      >
        <div class="flex min-h-14 items-center justify-between gap-2 border-b border-border px-3 py-2">
          <Dialog.Title class="truncate text-sm font-semibold text-foreground">
            {t('chat.sidebar.title')}
          </Dialog.Title>
          <Dialog.Description class="sr-only">
            {t('chat.pageDescription')}
          </Dialog.Description>
          <Dialog.Close
            class="inline-flex size-10 min-h-10 min-w-10 shrink-0 items-center justify-center rounded-lg text-muted-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
            aria-label={t('chat.sidebar.close')}
          >
            <X class="size-4" aria-hidden="true" />
          </Dialog.Close>
        </div>

        <div class="flex min-h-0 flex-1 flex-col overflow-hidden">
          <ChatConversationList
            conversations={chat.sortedConversations}
            activeConversationId={chat.activeConversation?.id ?? null}
            loading={chat.isLoadingConversations}
            busyConversationId={chat.busyConversationId}
            onSelect={handleSelectConversation}
            onCreate={handleNewConversation}
            onRename={handleRename}
            onTogglePin={handleTogglePin}
            onDelete={handleDelete}
          />
        </div>
      </Dialog.Content>
    </Dialog.Portal>
  </Dialog.Root>
</section>
