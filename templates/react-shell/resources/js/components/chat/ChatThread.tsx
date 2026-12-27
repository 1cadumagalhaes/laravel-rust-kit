import { useEffect, useMemo, useRef, useState } from 'react';
import { ArrowDown, CircleAlert, LifeBuoy, Loader2, Sparkles, X } from 'lucide-react';
import { Alert, AlertDescription, Button } from '@/components/ui';
import { useChatI18n } from '@/lib/i18n-chat';
import { cn } from '@/lib/utils';
import type { ChatMessageDto, ChatMode, ChatSuggestionDto } from '@/types/chat';
import { ChatMessage, type ChatMessageFeedbackPayload } from './ChatMessage';

const NEAR_BOTTOM_THRESHOLD_PX = 80;

export interface ChatThreadProps {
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
  onFeedback?: (payload: ChatMessageFeedbackPayload) => void;
  onRetry?: () => void;
  onDismissError?: () => void;
}

/**
 * Scrollable chat transcript of a single conversation: loading skeletons,
 * mode-aware empty state with suggestion chips, live streaming bubble,
 * auto-scroll with scroll-to-bottom pill, and an inline error banner.
 */
export function ChatThread({
  messages,
  mode,
  suggestions,
  responderName,
  isLoading = false,
  isStreaming = false,
  streamingStatus = null,
  streamingContent = '',
  error = null,
  canRetry = false,
  feedbackPendingId = null,
  compact = false,
  onSelectSuggestion,
  onFeedback,
  onRetry,
  onDismissError,
}: ChatThreadProps) {
  const { t } = useChatI18n();

  const scrollRef = useRef<HTMLDivElement | null>(null);
  const [isNearBottom, setIsNearBottom] = useState(true);

  const conversationKey = messages[0]?.conversationId ?? null;
  const lastMessageId = messages[messages.length - 1]?.id ?? null;

  const showEmptyState =
    !isLoading && messages.length === 0 && !isStreaming && streamingContent === '';

  const resolvedStreamingStatus =
    streamingStatus?.trim() ||
    (mode === 'support'
      ? t('chat.thread.streamingSupport')
      : t('chat.thread.streamingDefault'));

  const syntheticStreamingMessage = useMemo<ChatMessageDto>(
    () => ({
      id: 'temp-streaming',
      conversationId: conversationKey ?? '',
      role: 'assistant',
      content: streamingContent,
      metadata: { mode },
      createdAt: '',
    }),
    [conversationKey, mode, streamingContent],
  );

  const showScrollButton = !isNearBottom && (messages.length > 0 || isStreaming);

  function scrollToBottom(behavior: ScrollBehavior = 'auto'): void {
    const el = scrollRef.current;
    if (el === null) {
      return;
    }
    el.scrollTo({ top: el.scrollHeight, behavior });
    setIsNearBottom(true);
  }

  function handleScroll(): void {
    const el = scrollRef.current;
    if (el === null) {
      return;
    }
    const distanceFromBottom = el.scrollHeight - el.scrollTop - el.clientHeight;
    setIsNearBottom(distanceFromBottom <= NEAR_BOTTOM_THRESHOLD_PX);
  }

  // Follow new messages and streamed text while the reader stays near the bottom.
  useEffect(() => {
    if (!isNearBottom) {
      return;
    }
    scrollToBottom('auto');
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [messages.length, lastMessageId, streamingContent]);

  const previousConversationKey = useRef<string | null>(conversationKey);
  const previousLoading = useRef<boolean>(isLoading);

  // Reset to the bottom when the conversation changes or a load finishes.
  useEffect(() => {
    const switchedConversation = previousConversationKey.current !== conversationKey;
    const finishedLoading = previousLoading.current && !isLoading;
    previousConversationKey.current = conversationKey;
    previousLoading.current = isLoading;
    if (!switchedConversation && !finishedLoading) {
      return;
    }
    setIsNearBottom(true);
    scrollToBottom('auto');
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [conversationKey, isLoading]);

  const previousStreaming = useRef<boolean>(isStreaming);

  useEffect(() => {
    const started = isStreaming && !previousStreaming.current;
    previousStreaming.current = isStreaming;
    if (started && isNearBottom) {
      scrollToBottom('auto');
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [isStreaming]);

  useEffect(() => {
    scrollToBottom('auto');
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  return (
    <div className="relative flex min-h-0 min-w-0 flex-1 flex-col bg-background">
      <div className="relative flex min-h-0 min-w-0 flex-1 flex-col">
        <div
          ref={scrollRef}
          role="log"
          tabIndex={0}
          aria-label={t('chat.thread.regionLabel')}
          aria-relevant="additions text"
          className={cn(
            'flex min-h-0 min-w-0 flex-1 flex-col overflow-y-auto overscroll-contain focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-inset',
            compact ? 'gap-3 p-3' : 'gap-4 p-4 sm:p-6',
          )}
          onScroll={handleScroll}
        >
          {isLoading ? (
            <div role="status" aria-live="polite" className="flex flex-col gap-4 py-4">
              <div className="flex items-center justify-center gap-2 text-sm text-muted-foreground">
                <Loader2 className="size-4 animate-spin motion-reduce:animate-none" aria-hidden="true" />
                <span>{t('chat.thread.loading')}</span>
              </div>
              <div
                className="h-16 w-3/4 rounded-2xl border border-border/60 bg-muted/60 animate-pulse motion-reduce:animate-none"
                aria-hidden="true"
              />
              <div
                className="ms-auto h-12 w-1/2 rounded-2xl border border-border/60 bg-muted/60 animate-pulse motion-reduce:animate-none"
                aria-hidden="true"
              />
            </div>
          ) : showEmptyState ? (
            <div className="flex flex-1 flex-col items-center justify-center px-2 py-8 text-center">
              <div
                className={cn(
                  'mb-4 flex size-12 items-center justify-center rounded-2xl border border-border/80',
                  mode === 'support' ? 'bg-info/10 text-info' : 'bg-primary/10 text-primary',
                )}
                aria-hidden="true"
              >
                {mode === 'support' ? (
                  <LifeBuoy className="size-6" />
                ) : (
                  <Sparkles className="size-6" />
                )}
              </div>

              <h2 className="text-base font-semibold tracking-tight text-foreground sm:text-lg">
                {mode === 'support'
                  ? t('chat.thread.emptySupportTitle')
                  : t('chat.thread.emptyAssistantTitle')}
              </h2>
              <p className="mt-1.5 max-w-md text-sm leading-relaxed text-muted-foreground">
                {mode === 'support'
                  ? t('chat.thread.emptySupportDesc')
                  : t('chat.thread.emptyAssistantDesc')}
              </p>

              {suggestions.length > 0 ? (
                <div
                  role="group"
                  aria-label={t('chat.thread.suggestionsLabel')}
                  className="mt-6 flex w-full max-w-xl flex-wrap justify-center gap-2"
                >
                  {suggestions.map((suggestion) => (
                    <button
                      key={suggestion.id}
                      type="button"
                      className="inline-flex min-h-10 max-w-full items-center rounded-lg border border-border bg-card px-3.5 py-2 text-start text-sm font-medium text-foreground shadow-2xs transition-colors hover:border-primary/40 hover:bg-accent/60 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background break-words"
                      onClick={() => {
                        onSelectSuggestion?.(suggestion.prompt);
                      }}
                    >
                      <span className="min-w-0 break-words">{suggestion.label}</span>
                    </button>
                  ))}
                </div>
              ) : null}
            </div>
          ) : (
            <>
              {messages.map((message) => (
                <ChatMessage
                  key={message.id}
                  message={message}
                  responderName={responderName}
                  compact={compact}
                  feedbackPending={feedbackPendingId === message.id}
                  onFeedback={onFeedback}
                />
              ))}

              {isStreaming ? (
                <>
                  <div role="status" aria-live="polite" className="flex min-w-0 items-center">
                    <span className="inline-flex max-w-full items-center gap-2 rounded-full border border-border bg-surface-subtle px-3 py-1.5 text-xs font-medium text-muted-foreground">
                      <Loader2
                        className="size-3.5 shrink-0 animate-spin text-primary motion-reduce:animate-none"
                        aria-hidden="true"
                      />
                      <span className="min-w-0 break-words">{resolvedStreamingStatus}</span>
                    </span>
                  </div>

                  {streamingContent !== '' ? (
                    <div aria-live="off">
                      <ChatMessage
                        message={syntheticStreamingMessage}
                        responderName={responderName}
                        compact={compact}
                        isStreaming
                      />
                    </div>
                  ) : null}
                </>
              ) : null}
            </>
          )}
        </div>

        {showScrollButton ? (
          <div className="pointer-events-none absolute inset-x-0 bottom-3 flex justify-center px-3">
            <button
              type="button"
              className="pointer-events-auto inline-flex min-h-10 items-center gap-1.5 rounded-full border border-border bg-popover px-3.5 py-2 text-xs font-medium text-popover-foreground shadow-md transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
              aria-label={t('chat.thread.scrollToBottom')}
              onClick={() => {
                scrollToBottom('smooth');
              }}
            >
              <ArrowDown className="size-3.5 shrink-0" aria-hidden="true" />
              <span className={compact ? 'sr-only' : ''}>{t('chat.thread.scrollToBottom')}</span>
            </button>
          </div>
        ) : null}
      </div>

      {error ? (
        <div className={cn('shrink-0', compact ? 'px-2.5 pb-2' : 'px-4 pb-3 sm:px-6')}>
          <Alert variant="destructive" role="alert" className="flex-wrap items-start gap-2 p-3">
            <CircleAlert className="mt-0.5 size-4 shrink-0 text-destructive" aria-hidden="true" />
            <AlertDescription className="min-w-0 flex-1 basis-[12rem] text-xs text-foreground break-words sm:text-sm">
              {error}
            </AlertDescription>
            <div className="ms-auto flex shrink-0 items-center gap-1.5">
              {canRetry ? (
                <Button
                  type="button"
                  variant="outline"
                  size="sm"
                  className="min-h-10"
                  onClick={() => {
                    onRetry?.();
                  }}
                >
                  {t('chat.thread.retry')}
                </Button>
              ) : null}
              <Button
                type="button"
                variant="ghost"
                size="icon"
                className="min-h-10 min-w-10"
                aria-label={t('chat.thread.dismissError')}
                onClick={() => {
                  onDismissError?.();
                }}
              >
                <X className="size-4" aria-hidden="true" />
              </Button>
            </div>
          </Alert>
        </div>
      ) : null}
    </div>
  );
}

export default ChatThread;
