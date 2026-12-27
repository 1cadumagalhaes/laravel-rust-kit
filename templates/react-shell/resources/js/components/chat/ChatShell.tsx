import { useEffect, useRef, useState } from 'react';
import * as DialogPrimitive from '@radix-ui/react-dialog';
import { LifeBuoy, PanelRight, Plus, Sparkles, X } from 'lucide-react';
import { useChat } from '@/hooks/useChat';
import { useShell } from '@/hooks/useShell';
import { useChatI18n } from '@/lib/i18n-chat';
import { cn } from '@/lib/utils';
import type {
  ChatConversationDto,
  ChatMessageDto,
  ChatMode,
  ChatSuggestionDto,
} from '@/types/chat';
import { ChatComposer, type ChatComposerHandle } from './ChatComposer';
import { ChatConversationList, type ChatRenamePayload } from './ChatConversationList';
import { ChatThread } from './ChatThread';
import type { ChatMessageFeedbackPayload } from './ChatMessage';

export interface ChatShellProps {
  initialConversations?: ChatConversationDto[];
  initialActiveConversation?: ChatConversationDto | null;
  initialMessages?: ChatMessageDto[];
  initialSuggestions?: ChatSuggestionDto[];
  defaultMode?: ChatMode;
  responderName?: string;
  className?: string;
}

/**
 * Read an explicit chat mode from the page URL (`?mode=support`), ignoring any
 * other value so the URL can never select an unknown mode.
 */
export function parseChatModeFromUrl(url: string | null | undefined): ChatMode | null {
  if (typeof url !== 'string' || url === '') {
    return null;
  }
  const queryIndex = url.indexOf('?');
  if (queryIndex === -1) {
    return null;
  }
  const rawQuery = url.slice(queryIndex + 1).split('#')[0] ?? '';
  const mode = new URLSearchParams(rawQuery).get('mode');
  if (mode === 'support' || mode === 'assistant') {
    return mode;
  }
  return null;
}

function modeButtonClass(active: boolean): string {
  return cn(
    'inline-flex min-h-10 items-center justify-center gap-1.5 whitespace-nowrap rounded-md px-2.5 text-xs font-medium transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring disabled:pointer-events-none disabled:opacity-50 sm:px-3 sm:text-sm',
    active ? 'bg-background text-foreground shadow-2xs' : 'text-muted-foreground hover:text-foreground',
  );
}

/**
 * Full-page dual-mode chat shell: desktop conversation rail on the right,
 * matching right-side drawer on mobile, mode switcher, thread and composer.
 */
export function ChatShell({
  initialConversations,
  initialActiveConversation,
  initialMessages,
  initialSuggestions,
  defaultMode,
  responderName,
  className,
}: ChatShellProps) {
  const { t } = useChatI18n();
  const { page } = useShell();

  const urlMode = parseChatModeFromUrl(page.url);
  const resolvedDefaultMode: ChatMode = urlMode ?? defaultMode ?? 'assistant';

  const chat = useChat({
    ...(initialConversations !== undefined ? { initialConversations } : {}),
    ...(initialActiveConversation !== undefined ? { initialActiveConversation } : {}),
    ...(initialMessages !== undefined ? { initialMessages } : {}),
    ...(initialSuggestions !== undefined ? { initialSuggestions } : {}),
    defaultMode: resolvedDefaultMode,
    ...(responderName !== undefined ? { responderName } : {}),
  });

  const [draft, setDraft] = useState('');
  const [drawerOpen, setDrawerOpen] = useState(false);
  const [desktopRailOpen, setDesktopRailOpen] = useState(true);

  const drawerTriggerRef = useRef<HTMLButtonElement | null>(null);
  const composerRef = useRef<ChatComposerHandle | null>(null);

  const syncRef = useRef<{
    mode: ChatMode;
    activeId: string | null;
    activeProp: ChatConversationDto | null;
    conversationsProp: ChatConversationDto[] | undefined;
  }>({
    mode: resolvedDefaultMode,
    activeId: initialActiveConversation?.id ?? null,
    activeProp: initialActiveConversation ?? null,
    conversationsProp: initialConversations,
  });

  useEffect(() => {
    const previous = syncRef.current;
    const nextActive = initialActiveConversation ?? null;
    const nextId = nextActive?.id ?? null;
    const modeChanged = resolvedDefaultMode !== previous.mode;
    const activeIdChanged = nextId !== previous.activeId;
    const resolvedMode: ChatMode = nextActive?.mode ?? resolvedDefaultMode;
    const incomingPropsChanged =
      nextActive !== previous.activeProp || initialConversations !== previous.conversationsProp;
    const localDiffersFromIncoming =
      incomingPropsChanged &&
      ((chat.activeConversation?.id ?? null) !== nextId || chat.activeMode !== resolvedMode);

    if (!modeChanged && !activeIdChanged && !localDiffersFromIncoming) {
      return;
    }

    syncRef.current = {
      mode: resolvedDefaultMode,
      activeId: nextId,
      activeProp: nextActive,
      conversationsProp: initialConversations,
    };

    setDrawerOpen(false);
    setDraft('');

    if (initialConversations !== undefined) {
      chat.setConversations([...initialConversations]);
    }
    if (initialSuggestions !== undefined) {
      chat.setSuggestions([...initialSuggestions]);
    }

    // Synchronously aborts any in-flight stream/selection/creation and resets errors & mode.
    // Never `setMode` here: that would PATCH the old conversation's mode on the server.
    chat.startNewConversation(resolvedMode);

    if (nextActive !== null) {
      chat.setActiveConversation(nextActive);
      if (initialMessages !== undefined) {
        chat.setMessages([...initialMessages]);
      } else {
        void chat.selectConversation(nextActive.id);
      }
    }
    // Prop-driven reset only; chat mutators are ref-stable and intentionally omitted.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [resolvedDefaultMode, initialActiveConversation, initialConversations, initialSuggestions, initialMessages]);

  const activeTitle = (() => {
    const current = chat.activeConversation;
    if (current === null) {
      return '';
    }
    return current.title.trim() || t('chat.sidebar.untitled');
  })();

  function handleSelectConversation(id: string): void {
    setDrawerOpen(false);
    void chat.selectConversation(id);
  }

  function handleNewConversation(): void {
    setDrawerOpen(false);
    setDraft('');
    chat.startNewConversation();
    composerRef.current?.focus();
  }

  function handleRename(payload: ChatRenamePayload): void {
    void chat.renameConversation(payload.id, payload.title);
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
    setDraft('');
    void chat.sendMessage(trimmed);
  }

  function handleFeedback(payload: ChatMessageFeedbackPayload): void {
    void chat.submitFeedback(payload.messageId, payload.rating);
  }

  const conversationList = (
    <ChatConversationList
      conversations={chat.sortedConversations}
      activeConversationId={chat.activeConversation?.id ?? null}
      loading={chat.isLoadingConversations}
      busyConversationId={chat.busyConversationId}
      onSelect={handleSelectConversation}
      onCreate={handleNewConversation}
      onRename={handleRename}
      onTogglePin={(id) => {
        void chat.togglePinConversation(id);
      }}
      onDelete={(id) => {
        void chat.deleteConversation(id);
      }}
    />
  );

  return (
    <section
      className={cn(
        'kit-card flex h-[calc(100dvh-7.5rem)] min-h-[28rem] w-full min-w-0 overflow-hidden rounded-xl bg-card text-card-foreground md:h-[calc(100dvh-4.5rem)]',
        className,
      )}
      aria-label={t('chat.pageTitle')}
    >
      <div className="flex min-h-0 min-w-0 flex-1 flex-col bg-background">
        <header className="flex min-w-0 flex-wrap items-center justify-between gap-2 border-b border-border bg-card px-3 py-2.5 sm:px-4">
          <div className="flex min-w-0 flex-1 items-center gap-2 sm:gap-3">
            <div
              role="group"
              aria-label={t('chat.modes.label')}
              className="inline-flex min-w-0 shrink-0 items-center gap-0.5 rounded-lg border border-border/80 bg-surface-subtle p-0.5"
            >
              <button
                type="button"
                aria-pressed={chat.activeMode === 'assistant'}
                disabled={chat.isStreaming}
                className={modeButtonClass(chat.activeMode === 'assistant')}
                onClick={() => {
                  handleModeChange('assistant');
                }}
              >
                <Sparkles className="size-3.5 shrink-0" aria-hidden="true" />
                <span className="sm:hidden">{t('chat.modes.assistantShort')}</span>
                <span className="hidden sm:inline">{t('chat.modes.assistant')}</span>
              </button>
              <button
                type="button"
                aria-pressed={chat.activeMode === 'support'}
                disabled={chat.isStreaming}
                className={modeButtonClass(chat.activeMode === 'support')}
                onClick={() => {
                  handleModeChange('support');
                }}
              >
                <LifeBuoy className="size-3.5 shrink-0" aria-hidden="true" />
                <span className="sm:hidden">{t('chat.modes.supportShort')}</span>
                <span className="hidden sm:inline">{t('chat.modes.support')}</span>
              </button>
            </div>

            {activeTitle !== '' ? (
              <p
                className="hidden min-w-0 truncate text-sm font-medium text-muted-foreground sm:block"
                title={activeTitle}
              >
                {activeTitle}
              </p>
            ) : null}
          </div>

          <div className="flex shrink-0 items-center gap-1">
            <button
              type="button"
              className={cn(
                'inline-flex min-h-10 min-w-10 shrink-0 items-center justify-center rounded-lg text-muted-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring',
                desktopRailOpen ? 'lg:hidden' : '',
              )}
              aria-label={t('chat.sidebar.newConversation')}
              title={t('chat.sidebar.newConversation')}
              onClick={handleNewConversation}
            >
              <Plus className="size-5" aria-hidden="true" />
            </button>

            <button
              ref={drawerTriggerRef}
              type="button"
              className="inline-flex min-h-10 min-w-10 shrink-0 items-center justify-center rounded-lg text-muted-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring lg:hidden"
              aria-label={drawerOpen ? t('chat.sidebar.close') : t('chat.sidebar.open')}
              title={drawerOpen ? t('chat.sidebar.close') : t('chat.sidebar.open')}
              aria-haspopup="dialog"
              aria-controls="chat-conversations-drawer"
              aria-expanded={drawerOpen}
              onClick={() => {
                setDrawerOpen(true);
              }}
            >
              <PanelRight className="size-5" aria-hidden="true" />
            </button>

            <button
              type="button"
              aria-label={desktopRailOpen ? t('chat.sidebar.close') : t('chat.sidebar.open')}
              title={desktopRailOpen ? t('chat.sidebar.close') : t('chat.sidebar.open')}
              aria-controls="chat-conversations-rail"
              aria-expanded={desktopRailOpen}
              className={cn(
                'hidden min-h-10 min-w-10 shrink-0 items-center justify-center rounded-lg transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring lg:inline-flex',
                desktopRailOpen
                  ? 'bg-accent/60 text-accent-foreground hover:bg-accent'
                  : 'text-muted-foreground hover:bg-accent hover:text-accent-foreground',
              )}
              onClick={() => {
                setDesktopRailOpen((open) => !open);
              }}
            >
              <PanelRight className="size-5" aria-hidden="true" />
            </button>
          </div>
        </header>

        <div className="flex min-h-0 min-w-0 flex-1 flex-col">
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
            onRetry={() => {
              void chat.retryLastMessage();
            }}
            onDismissError={chat.clearError}
          />
        </div>

        <ChatComposer
          ref={composerRef}
          value={draft}
          onChange={setDraft}
          mode={chat.activeMode}
          isStreaming={chat.isStreaming}
          onSend={handleSend}
          onStop={chat.stopStreaming}
        />
      </div>

      {desktopRailOpen ? (
        <div
          id="chat-conversations-rail"
          className="hidden lg:flex lg:w-72 lg:shrink-0 lg:flex-col lg:border-s lg:border-border lg:bg-surface-subtle/50"
        >
          {conversationList}
        </div>
      ) : null}

      <DialogPrimitive.Root open={drawerOpen} onOpenChange={setDrawerOpen}>
        <DialogPrimitive.Portal>
          <DialogPrimitive.Overlay className="fixed inset-0 z-50 bg-overlay lg:hidden" />
          <DialogPrimitive.Content
            id="chat-conversations-drawer"
            className="fixed inset-y-0 end-0 z-50 flex w-[min(20rem,88vw)] flex-col border-s border-border bg-card text-card-foreground shadow-lg focus:outline-none lg:hidden"
            onCloseAutoFocus={(event) => {
              event.preventDefault();
              drawerTriggerRef.current?.focus();
            }}
          >
            <div className="flex min-h-14 items-center justify-between gap-2 border-b border-border px-3 py-2">
              <DialogPrimitive.Title className="truncate text-sm font-semibold text-foreground">
                {t('chat.sidebar.title')}
              </DialogPrimitive.Title>
              <DialogPrimitive.Description className="sr-only">
                {t('chat.pageDescription')}
              </DialogPrimitive.Description>
              <DialogPrimitive.Close
                className="inline-flex size-10 min-h-10 min-w-10 shrink-0 items-center justify-center rounded-lg text-muted-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
                aria-label={t('chat.sidebar.close')}
              >
                <X className="size-4" aria-hidden="true" />
              </DialogPrimitive.Close>
            </div>

            <div className="flex min-h-0 flex-1 flex-col overflow-hidden">{conversationList}</div>
          </DialogPrimitive.Content>
        </DialogPrimitive.Portal>
      </DialogPrimitive.Root>
    </section>
  );
}

export default ChatShell;
