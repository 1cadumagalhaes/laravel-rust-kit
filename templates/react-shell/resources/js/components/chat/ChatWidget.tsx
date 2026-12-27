import { useEffect, useRef, useState } from 'react';
import { Link } from '@inertiajs/react';
import * as DialogPrimitive from '@radix-ui/react-dialog';
import {
  Check,
  History,
  LifeBuoy,
  Maximize2,
  MessageSquare,
  Sparkles,
  SquarePen,
  X,
} from 'lucide-react';
import { DropdownMenu } from '@/components/ui';
import type { DropdownMenuAction } from '@/components/ui';
import { useChat } from '@/hooks/useChat';
import { useShell } from '@/hooks/useShell';
import { useChatI18n } from '@/lib/i18n-chat';
import { cn } from '@/lib/utils';
import type { ChatMode } from '@/types/chat';
import { ChatComposer, type ChatComposerHandle } from './ChatComposer';
import { ChatThread } from './ChatThread';
import type { ChatMessageFeedbackPayload } from './ChatMessage';

function normalizeChatPath(url: string | null | undefined): string {
  const cleanPath = (url ?? '/').split('?')[0]?.split('#')[0] ?? '/';
  return cleanPath.replace(/\/+$/, '') || '/';
}

function modeButtonClass(active: boolean): string {
  return cn(
    'inline-flex min-h-10 flex-1 items-center justify-center gap-1.5 whitespace-nowrap rounded-md px-2.5 text-xs font-medium transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring disabled:pointer-events-none disabled:opacity-50',
    active ? 'bg-background text-foreground shadow-2xs' : 'text-muted-foreground hover:text-foreground',
  );
}

/**
 * Floating chat widget available on every authenticated page except `/chat`
 * itself: dialog panel with history switcher, mode toggle, thread and composer.
 */
export function ChatWidget() {
  const { page, user, activeToast } = useShell();
  const { t } = useChatI18n();
  const chat = useChat({ autoLoad: false });

  const [open, setOpen] = useState(false);
  const [draft, setDraft] = useState('');

  const triggerRef = useRef<HTMLButtonElement | null>(null);
  const composerRef = useRef<ChatComposerHandle | null>(null);

  const currentPath = normalizeChatPath(page.url);
  const isChatRoute = currentPath === '/chat' || currentPath.startsWith('/chat/');
  const shouldRender = Boolean(user) && !isChatRoute;

  useEffect(() => {
    setOpen(false);
  }, [page.url]);

  useEffect(() => {
    if (!shouldRender) {
      setOpen(false);
    }
  }, [shouldRender]);

  const wasOpenRef = useRef(false);

  useEffect(() => {
    const justOpened = open && !wasOpenRef.current;
    wasOpenRef.current = open;
    if (justOpened && shouldRender && !chat.hasLoadedRef.current && !chat.isLoadingConversations) {
      void chat.loadConversations();
    }
    // Fire on the open transition only, mirroring the Vue watcher; the flags are
    // re-read through refs so a failed load cannot retrigger itself in a loop.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open, shouldRender]);

  if (!shouldRender) {
    return null;
  }

  const conversationMenuItems: DropdownMenuAction[] = chat.sortedConversations
    .slice(0, 15)
    .map((conversation) => ({
      id: conversation.id,
      label: conversation.title.trim() || t('chat.sidebar.untitled'),
      description:
        conversation.mode === 'support'
          ? t('chat.modes.supportShort')
          : t('chat.modes.assistantShort'),
    }));

  function handleNewConversation(): void {
    setDraft('');
    chat.startNewConversation();
    composerRef.current?.focus();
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

  return (
    <>
      <button
        ref={triggerRef}
        type="button"
        className={cn(
          'fixed end-4 z-40 inline-flex min-h-12 min-w-12 items-center justify-center rounded-full bg-primary text-primary-foreground shadow-lg transition-[transform,bottom,background-color] duration-200 hover:bg-primary/90 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background sm:end-6',
          activeToast ? 'bottom-56' : 'bottom-4 sm:bottom-6',
        )}
        aria-label={t('chat.widget.open')}
        title={t('chat.widget.open')}
        aria-expanded={open}
        aria-haspopup="dialog"
        onClick={() => {
          setOpen(true);
        }}
      >
        <MessageSquare className="size-5" aria-hidden="true" />
      </button>

      <DialogPrimitive.Root open={open} onOpenChange={setOpen}>
        <DialogPrimitive.Portal>
          <DialogPrimitive.Overlay className="fixed inset-0 z-50 bg-overlay/25 sm:bg-transparent" />
          <DialogPrimitive.Content
            className="fixed inset-x-3 bottom-3 z-50 mx-auto flex h-[min(36rem,calc(100dvh-2rem))] w-[min(25rem,calc(100vw-1.5rem))] flex-col overflow-hidden rounded-2xl border border-border bg-card text-card-foreground shadow-2xl focus:outline-none sm:inset-x-auto sm:end-6 sm:bottom-6 sm:mx-0 sm:h-[min(36rem,calc(100dvh-5rem))]"
            onCloseAutoFocus={(event) => {
              if (!shouldRender) {
                return;
              }
              event.preventDefault();
              triggerRef.current?.focus();
            }}
          >
            <header className="border-b border-border bg-card px-3 py-2.5">
              <div className="flex items-center justify-between gap-2">
                <div className="min-w-0 flex-1">
                  <DialogPrimitive.Title className="truncate text-sm font-semibold text-foreground">
                    {t('chat.widget.title')}
                  </DialogPrimitive.Title>
                  <DialogPrimitive.Description className="sr-only">
                    {t('chat.widget.description')}
                  </DialogPrimitive.Description>
                </div>

                <div className="flex shrink-0 items-center gap-0.5">
                  {chat.sortedConversations.length > 0 ? (
                    <DropdownMenu
                      items={conversationMenuItems}
                      label={t('chat.sidebar.title')}
                      side="bottom"
                      align="end"
                      contentClassName="w-64 max-h-72 overflow-y-auto"
                      onSelect={(id) => {
                        void chat.selectConversation(id);
                      }}
                      renderItem={(item) => (
                        <div className="flex min-w-0 flex-1 items-center justify-between gap-2">
                          <div className="flex min-w-0 flex-col">
                            <span className="truncate font-medium">{item.label}</span>
                            {item.description ? (
                              <span className="truncate text-xs text-muted-foreground">
                                {item.description}
                              </span>
                            ) : null}
                          </div>
                          {item.id === chat.activeConversation?.id ? (
                            <Check className="size-4 shrink-0 text-primary" aria-hidden="true" />
                          ) : null}
                        </div>
                      )}
                      trigger={
                        <button
                          type="button"
                          className="inline-flex size-10 min-h-10 min-w-10 items-center justify-center rounded-lg text-muted-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
                          aria-label={t('chat.widget.conversationsMenu')}
                          title={t('chat.widget.conversationsMenu')}
                        >
                          <History className="size-4" aria-hidden="true" />
                        </button>
                      }
                    />
                  ) : null}

                  <button
                    type="button"
                    className="inline-flex size-10 min-h-10 min-w-10 items-center justify-center rounded-lg text-muted-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
                    aria-label={t('chat.sidebar.newConversation')}
                    title={t('chat.sidebar.newConversation')}
                    onClick={handleNewConversation}
                  >
                    <SquarePen className="size-4" aria-hidden="true" />
                  </button>

                  <Link
                    href="/chat"
                    className="inline-flex size-10 min-h-10 min-w-10 items-center justify-center rounded-lg text-muted-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
                    aria-label={t('chat.widget.openFullScreen')}
                    title={t('chat.widget.openFullScreen')}
                    onClick={() => {
                      setOpen(false);
                    }}
                  >
                    <Maximize2 className="size-4" aria-hidden="true" />
                  </Link>

                  <DialogPrimitive.Close
                    className="inline-flex size-10 min-h-10 min-w-10 items-center justify-center rounded-lg text-muted-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
                    aria-label={t('chat.widget.close')}
                    title={t('chat.widget.close')}
                  >
                    <X className="size-4" aria-hidden="true" />
                  </DialogPrimitive.Close>
                </div>
              </div>

              <div
                role="group"
                aria-label={t('chat.modes.label')}
                className="mt-2 flex items-center gap-0.5 rounded-lg border border-border/80 bg-surface-subtle p-0.5"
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
                  <span>{t('chat.modes.assistantShort')}</span>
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
                  <span>{t('chat.modes.supportShort')}</span>
                </button>
              </div>
            </header>

            <div className="flex min-h-0 min-w-0 flex-1 flex-col bg-background">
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
              compact
              onSend={handleSend}
              onStop={chat.stopStreaming}
            />
          </DialogPrimitive.Content>
        </DialogPrimitive.Portal>
      </DialogPrimitive.Root>
    </>
  );
}

export default ChatWidget;
