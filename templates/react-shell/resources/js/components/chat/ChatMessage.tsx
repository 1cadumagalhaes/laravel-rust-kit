import { Fragment, useEffect, useMemo, useRef, useState } from 'react';
import { Link } from '@inertiajs/react';
import {
  ArrowUpRight,
  Check,
  Copy,
  LifeBuoy,
  Sparkles,
  ThumbsDown,
  ThumbsUp,
} from 'lucide-react';
import { useChatI18n } from '@/lib/i18n-chat';
import { cn } from '@/lib/utils';
import type { ChatFeedbackRating, ChatMessageDto, ChatMode } from '@/types/chat';
import { isSafeInternalHref, parseMarkdown, type MarkdownBlock, type MarkdownInline } from './markdown';

const COPY_FEEDBACK_MS = 1800;

export interface ChatMessageFeedbackPayload {
  messageId: string;
  rating: ChatFeedbackRating;
}

export interface ChatMessageProps {
  message: ChatMessageDto;
  responderName?: string;
  isStreaming?: boolean;
  feedbackPending?: boolean;
  compact?: boolean;
  onFeedback?: (payload: ChatMessageFeedbackPayload) => void;
}

function InlineNodes({ inlines }: { inlines: MarkdownInline[] }) {
  return (
    <>
      {inlines.map((inline, index) => {
        if (inline.type === 'break') {
          return <br key={index} />;
        }
        if (inline.type === 'bold') {
          return (
            <strong key={index} className="font-semibold">
              {inline.text}
            </strong>
          );
        }
        if (inline.type === 'code') {
          return (
            <code
              key={index}
              className="rounded bg-muted px-1.5 py-0.5 font-mono text-[0.85em] text-foreground break-words"
            >
              {inline.text}
            </code>
          );
        }
        return <Fragment key={index}>{inline.text}</Fragment>;
      })}
    </>
  );
}

interface MarkdownBodyProps {
  blocks: MarkdownBlock[];
  copiedCodeIndex: number | null;
  onCopyCode: (content: string, index: number) => void;
  compact: boolean;
  labels: { codeBlock: string; copyCode: string; codeCopied: string };
}

function MarkdownBody({
  blocks,
  copiedCodeIndex,
  onCopyCode,
  compact,
  labels,
}: MarkdownBodyProps) {
  return (
    <>
      {blocks.map((block, blockIndex) => {
        if (block.type === 'paragraph') {
          return (
            <p key={blockIndex} className="text-sm leading-relaxed break-words">
              <InlineNodes inlines={block.inlines} />
            </p>
          );
        }

        if (block.type === 'heading') {
          const headingClass =
            block.level === 1
              ? 'text-base font-semibold tracking-tight text-foreground break-words'
              : block.level === 2
                ? 'text-sm font-semibold tracking-tight text-foreground break-words'
                : 'text-sm font-medium text-foreground break-words';

          if (block.level === 1) {
            return (
              <h1 key={blockIndex} className={headingClass}>
                <InlineNodes inlines={block.inlines} />
              </h1>
            );
          }
          if (block.level === 2) {
            return (
              <h2 key={blockIndex} className={headingClass}>
                <InlineNodes inlines={block.inlines} />
              </h2>
            );
          }
          return (
            <h3 key={blockIndex} className={headingClass}>
              <InlineNodes inlines={block.inlines} />
            </h3>
          );
        }

        if (block.type === 'unordered-list') {
          return (
            <ul
              key={blockIndex}
              className="list-disc space-y-1 pl-5 text-sm leading-relaxed"
            >
              {block.items.map((item, itemIndex) => (
                <li key={itemIndex} className="break-words">
                  <InlineNodes inlines={item} />
                </li>
              ))}
            </ul>
          );
        }

        if (block.type === 'ordered-list') {
          return (
            <ol
              key={blockIndex}
              start={block.start}
              className="list-decimal space-y-1 pl-5 text-sm leading-relaxed tabular-nums"
            >
              {block.items.map((item, itemIndex) => (
                <li key={itemIndex} className="break-words">
                  <InlineNodes inlines={item} />
                </li>
              ))}
            </ol>
          );
        }

        const copied = copiedCodeIndex === blockIndex;
        return (
          <div
            key={blockIndex}
            className="max-w-full min-w-0 rounded-lg border border-border bg-surface-subtle"
          >
            <div className="flex items-center justify-between gap-2 border-b border-border/80 px-3 py-1">
              <span className="min-w-0 truncate font-mono text-xs text-muted-foreground">
                {block.language || labels.codeBlock}
              </span>
              <button
                type="button"
                className="inline-flex min-h-10 min-w-10 shrink-0 items-center justify-center gap-1.5 rounded-md px-2 text-xs font-medium text-muted-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-surface-subtle"
                aria-label={copied ? labels.codeCopied : labels.copyCode}
                onClick={() => {
                  onCopyCode(block.content, blockIndex);
                }}
              >
                {copied ? (
                  <Check className="size-3.5 text-success" aria-hidden="true" />
                ) : (
                  <Copy className="size-3.5" aria-hidden="true" />
                )}
                {compact ? null : (
                  <span className="hidden sm:inline">
                    {copied ? labels.codeCopied : labels.copyCode}
                  </span>
                )}
              </button>
            </div>
            <pre className="overflow-x-auto p-3 text-xs leading-relaxed text-foreground">
              <code className="font-mono">{block.content}</code>
            </pre>
          </div>
        );
      })}
    </>
  );
}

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

/**
 * Single chat message: safe Markdown body for assistant replies, plain text for
 * user/system turns, plus copy, source, action-link, ticket and feedback affordances.
 */
export function ChatMessage({
  message,
  responderName,
  isStreaming = false,
  feedbackPending = false,
  compact = false,
  onFeedback,
}: ChatMessageProps) {
  const { t, formatDate } = useChatI18n();

  const [copiedMessage, setCopiedMessage] = useState(false);
  const [copiedCodeIndex, setCopiedCodeIndex] = useState<number | null>(null);
  const copyMessageTimer = useRef<ReturnType<typeof setTimeout> | null>(null);
  const copyCodeTimer = useRef<ReturnType<typeof setTimeout> | null>(null);
  const isUnmounted = useRef(false);

  useEffect(() => {
    isUnmounted.current = false;
    return () => {
      isUnmounted.current = true;
      if (copyMessageTimer.current !== null) {
        clearTimeout(copyMessageTimer.current);
        copyMessageTimer.current = null;
      }
      if (copyCodeTimer.current !== null) {
        clearTimeout(copyCodeTimer.current);
        copyCodeTimer.current = null;
      }
    };
  }, []);

  const messageMode: ChatMode = message.metadata.mode === 'support' ? 'support' : 'assistant';

  const displayResponderName = useMemo(() => {
    const custom = responderName?.trim();
    if (custom) {
      return custom;
    }
    return messageMode === 'support' ? t('chat.modes.support') : t('chat.modes.assistant');
  }, [messageMode, responderName, t]);

  const ticketRefValue = message.metadata.ticketRef?.trim();
  const ticketRef = ticketRefValue && ticketRefValue.length > 0 ? ticketRefValue : null;

  const formattedTime = isStreaming ? '' : formatDate(message.createdAt);

  const blocks = useMemo<MarkdownBlock[]>(
    () => (message.role === 'assistant' ? parseMarkdown(message.content) : []),
    [message.content, message.role],
  );

  const sources = useMemo(
    () =>
      (message.metadata.sources ?? [])
        .map((item) => item.trim())
        .filter((item) => item.length > 0),
    [message.metadata.sources],
  );

  const safeActionLinks = useMemo(() => {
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
  }, [message.metadata.actionLinks]);

  const isOptimistic = message.id.startsWith('temp-');
  const currentFeedback: ChatFeedbackRating = message.metadata.feedback ?? null;
  const showFooter = !isStreaming && message.role === 'assistant';
  const showCopyMessageButton = message.content.trim().length > 0;
  const showFeedbackButtons = !isOptimistic;

  async function copyMessage(): Promise<void> {
    const ok = await writeClipboard(message.content);
    if (isUnmounted.current || !ok) {
      return;
    }
    setCopiedMessage(true);
    if (copyMessageTimer.current !== null) {
      clearTimeout(copyMessageTimer.current);
    }
    copyMessageTimer.current = setTimeout(() => {
      setCopiedMessage(false);
      copyMessageTimer.current = null;
    }, COPY_FEEDBACK_MS);
  }

  async function copyCode(content: string, index: number): Promise<void> {
    const ok = await writeClipboard(content);
    if (isUnmounted.current || !ok) {
      return;
    }
    setCopiedCodeIndex(index);
    if (copyCodeTimer.current !== null) {
      clearTimeout(copyCodeTimer.current);
    }
    copyCodeTimer.current = setTimeout(() => {
      setCopiedCodeIndex(null);
      copyCodeTimer.current = null;
    }, COPY_FEEDBACK_MS);
  }

  function submitFeedback(rating: 'up' | 'down'): void {
    if (feedbackPending || isOptimistic) {
      return;
    }
    onFeedback?.({ messageId: message.id, rating });
  }

  if (message.role === 'system') {
    return (
      <div className="flex min-w-0 justify-center px-2">
        <p className="max-w-full rounded-full border border-border/70 bg-muted px-3 py-1 text-center text-xs text-muted-foreground break-words">
          <span className="sr-only">{t('chat.message.system')}: </span>
          {message.content}
        </p>
      </div>
    );
  }

  if (message.role === 'user') {
    return (
      <article className="flex min-w-0 flex-col items-end gap-1">
        <div className="flex max-w-full items-center gap-2 px-1 text-[11px] text-muted-foreground">
          <span className="font-medium">{t('chat.message.you')}</span>
          {formattedTime ? (
            <time dateTime={message.createdAt} className="tabular-nums">
              {formattedTime}
            </time>
          ) : null}
        </div>
        <div
          className={cn(
            'min-w-0 rounded-2xl rounded-tr-sm border border-primary/20 bg-primary/10 text-foreground',
            compact ? 'max-w-[92%] px-3 py-2' : 'max-w-[85%] px-4 py-2.5 sm:max-w-[75%]',
          )}
        >
          <p className="whitespace-pre-wrap text-sm leading-relaxed break-words">
            {message.content}
          </p>
        </div>
      </article>
    );
  }

  return (
    <article className="flex min-w-0 items-start gap-2.5">
      <div
        className={cn(
          'mt-0.5 flex size-8 shrink-0 items-center justify-center rounded-lg border border-border/70',
          messageMode === 'support' ? 'bg-info/10 text-info' : 'bg-primary/10 text-primary',
        )}
        aria-hidden="true"
      >
        {messageMode === 'support' ? (
          <LifeBuoy className="size-4" />
        ) : (
          <Sparkles className="size-4" />
        )}
      </div>

      <div
        className={cn(
          'min-w-0 rounded-2xl rounded-tl-sm border border-border/80 bg-card text-card-foreground shadow-2xs',
          compact ? 'flex-1 px-3 py-2.5' : 'max-w-[calc(100%-2.75rem)] px-4 py-3 sm:max-w-[86%]',
        )}
      >
        <header className="mb-2 flex min-w-0 flex-wrap items-center gap-x-2 gap-y-1">
          <span className="truncate text-xs font-semibold text-foreground">
            {displayResponderName}
          </span>
          {ticketRef ? (
            <span className="inline-flex items-center rounded-md border border-border bg-surface-subtle px-1.5 py-0.5 font-mono text-[11px] font-medium leading-none text-foreground tabular-nums">
              {t('chat.message.ticketLabel', { ref: ticketRef })}
            </span>
          ) : null}
          {formattedTime ? (
            <time dateTime={message.createdAt} className="text-[11px] text-muted-foreground tabular-nums">
              {formattedTime}
            </time>
          ) : null}
        </header>

        <div className="min-w-0 space-y-2.5">
          <MarkdownBody
            blocks={blocks}
            copiedCodeIndex={copiedCodeIndex}
            onCopyCode={(content, index) => {
              void copyCode(content, index);
            }}
            compact={compact}
            labels={{
              codeBlock: t('chat.message.codeBlock'),
              copyCode: t('chat.message.copyCode'),
              codeCopied: t('chat.message.codeCopied'),
            }}
          />

          {isStreaming ? (
            <span
              className="inline-block h-4 w-1.5 rounded-xs bg-primary/80 align-middle animate-pulse motion-reduce:animate-none"
              aria-hidden="true"
            />
          ) : null}
        </div>

        {showFooter && sources.length > 0 ? (
          <div className="mt-3 flex min-w-0 flex-wrap items-center gap-1.5 border-t border-border/60 pt-2.5">
            <span className="me-1 text-[11px] font-semibold text-muted-foreground">
              {t('chat.message.sourcesLabel')}:
            </span>
            {sources.map((source, sourceIndex) => (
              <span
                key={`${source}-${sourceIndex}`}
                className="max-w-full rounded-md border border-border/70 bg-muted px-2 py-0.5 text-xs text-muted-foreground break-words"
              >
                {source}
              </span>
            ))}
          </div>
        ) : null}

        {showFooter && safeActionLinks.length > 0 ? (
          <div className="mt-3 flex min-w-0 flex-wrap items-center gap-2 border-t border-border/60 pt-2.5">
            <span className="sr-only">{t('chat.message.actionsLabel')}</span>
            {safeActionLinks.map((link, linkIndex) => (
              <Link
                key={`${link.href}-${linkIndex}`}
                href={link.href}
                className="inline-flex min-h-10 max-w-full items-center gap-1.5 rounded-md border border-border bg-background px-3 py-1.5 text-xs font-medium text-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-card break-words"
              >
                <span className="min-w-0 break-words">{link.label}</span>
                <ArrowUpRight className="size-3.5 shrink-0 text-muted-foreground" aria-hidden="true" />
              </Link>
            ))}
          </div>
        ) : null}

        {showFooter && (showCopyMessageButton || showFeedbackButtons) ? (
          <div className="mt-2.5 flex flex-wrap items-center gap-1 border-t border-border/60 pt-2">
            {showCopyMessageButton ? (
              <button
                type="button"
                className="inline-flex min-h-10 min-w-10 items-center justify-center gap-1.5 rounded-md px-2.5 text-xs font-medium text-muted-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-card"
                aria-label={copiedMessage ? t('chat.message.copied') : t('chat.message.copy')}
                onClick={() => {
                  void copyMessage();
                }}
              >
                {copiedMessage ? (
                  <Check className="size-3.5 text-success" aria-hidden="true" />
                ) : (
                  <Copy className="size-3.5" aria-hidden="true" />
                )}
                {compact ? null : (
                  <span>{copiedMessage ? t('chat.message.copied') : t('chat.message.copy')}</span>
                )}
              </button>
            ) : null}

            {showFeedbackButtons ? (
              <>
                <button
                  type="button"
                  disabled={feedbackPending}
                  aria-pressed={currentFeedback === 'up'}
                  aria-label={t('chat.message.feedbackUp')}
                  className={cn(
                    'inline-flex min-h-10 min-w-10 items-center justify-center rounded-md border transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-card disabled:pointer-events-none disabled:opacity-50',
                    currentFeedback === 'up'
                      ? 'border-primary/30 bg-primary/10 text-primary'
                      : 'border-transparent text-muted-foreground hover:bg-accent hover:text-accent-foreground',
                  )}
                  onClick={() => {
                    submitFeedback('up');
                  }}
                >
                  <ThumbsUp className="size-3.5" aria-hidden="true" />
                </button>

                <button
                  type="button"
                  disabled={feedbackPending}
                  aria-pressed={currentFeedback === 'down'}
                  aria-label={t('chat.message.feedbackDown')}
                  className={cn(
                    'inline-flex min-h-10 min-w-10 items-center justify-center rounded-md border transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-card disabled:pointer-events-none disabled:opacity-50',
                    currentFeedback === 'down'
                      ? 'border-destructive/30 bg-destructive/10 text-destructive'
                      : 'border-transparent text-muted-foreground hover:bg-accent hover:text-accent-foreground',
                  )}
                  onClick={() => {
                    submitFeedback('down');
                  }}
                >
                  <ThumbsDown className="size-3.5" aria-hidden="true" />
                </button>
              </>
            ) : null}
          </div>
        ) : null}
      </div>
    </article>
  );
}

export default ChatMessage;
