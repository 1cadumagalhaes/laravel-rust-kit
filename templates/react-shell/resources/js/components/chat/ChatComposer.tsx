import { useEffect, useId, useImperativeHandle, useRef, useState, type Ref } from 'react';
import { ArrowUp, Square } from 'lucide-react';
import { Button } from '@/components/ui';
import { useChatI18n } from '@/lib/i18n-chat';
import { cn } from '@/lib/utils';
import type { ChatMode } from '@/types/chat';

const MAX_TEXTAREA_HEIGHT_PX = 160;

/** Imperative handle exposed for focus restoration after thread actions. */
export interface ChatComposerHandle {
  focus: () => void;
}

export interface ChatComposerProps {
  /** Controlled draft. When omitted the composer keeps its own state. */
  value?: string;
  onChange?: (value: string) => void;
  mode: ChatMode;
  isStreaming?: boolean;
  disabled?: boolean;
  maxLength?: number;
  compact?: boolean;
  onSend: (content: string) => void;
  onStop?: () => void;
  ref?: Ref<ChatComposerHandle>;
}

/**
 * Auto-growing chat composer: Enter sends, Shift+Enter inserts a newline, and
 * over-limit drafts block submission with an inline alert plus live counter.
 */
export function ChatComposer({
  value,
  onChange,
  mode,
  isStreaming = false,
  disabled = false,
  maxLength = 4000,
  compact = false,
  onSend,
  onStop,
  ref,
}: ChatComposerProps) {
  const { t } = useChatI18n();

  const inputId = useId();
  const hintId = `${inputId}-hint`;
  const errorId = `${inputId}-error`;

  const textareaRef = useRef<HTMLTextAreaElement | null>(null);
  const [internalDraft, setInternalDraft] = useState<string>(value ?? '');

  const draft = value !== undefined ? value : internalDraft;
  const length = draft.length;
  const trimmed = draft.trim();
  const isTooLong = length > maxLength;
  const showCounter = length >= Math.floor(maxLength * 0.75);
  const canSend = trimmed.length > 0 && !isTooLong && !isStreaming && !disabled;

  const placeholder =
    mode === 'support'
      ? t('chat.composer.placeholderSupport')
      : t('chat.composer.placeholderAssistant');

  const describedBy = isTooLong ? `${errorId} ${hintId}` : hintId;

  useImperativeHandle(ref, () => ({
    focus: () => {
      textareaRef.current?.focus();
    },
  }), []);

  useEffect(() => {
    const el = textareaRef.current;
    if (!el) {
      return;
    }
    el.style.height = 'auto';
    el.style.height = `${Math.min(el.scrollHeight, MAX_TEXTAREA_HEIGHT_PX)}px`;
  }, [draft]);

  function updateDraft(next: string): void {
    setInternalDraft(next);
    onChange?.(next);
  }

  function handleSend(): void {
    if (!canSend) {
      return;
    }
    const content = trimmed;
    updateDraft('');
    onSend(content);
    textareaRef.current?.focus();
  }

  return (
    <form
      className={cn(
        'min-w-0 shrink-0 border-t border-border bg-card',
        compact ? 'p-2.5' : 'p-3 sm:p-4',
      )}
      onSubmit={(event) => {
        event.preventDefault();
        handleSend();
      }}
    >
      <div
        className={cn(
          'flex min-w-0 items-end gap-2 rounded-xl border bg-background px-3 py-2 transition-colors has-[textarea:focus-visible]:ring-2 has-[textarea:focus-visible]:ring-ring has-[textarea:focus-visible]:ring-offset-2 has-[textarea:focus-visible]:ring-offset-card',
          isTooLong ? 'border-destructive' : 'border-input',
        )}
      >
        <label htmlFor={inputId} className="sr-only">
          {t('chat.composer.label')}
        </label>

        <textarea
          id={inputId}
          ref={textareaRef}
          value={draft}
          rows={1}
          disabled={disabled}
          placeholder={placeholder}
          aria-invalid={isTooLong ? true : undefined}
          aria-describedby={describedBy}
          className="max-h-40 min-h-10 min-w-0 flex-1 resize-none overflow-y-auto bg-transparent py-2 text-base leading-relaxed text-foreground placeholder:text-muted-foreground focus-visible:outline-none disabled:cursor-not-allowed disabled:opacity-50 md:text-sm"
          onChange={(event) => {
            updateDraft(event.target.value);
          }}
          onKeyDown={(event) => {
            if (event.key === 'Enter' && !event.shiftKey && !event.nativeEvent.isComposing) {
              event.preventDefault();
              handleSend();
            }
          }}
        />

        {isStreaming ? (
          <Button
            type="button"
            variant="outline"
            size={compact ? 'icon' : 'sm'}
            className="min-h-10 min-w-10 shrink-0"
            aria-label={t('chat.composer.stop')}
            onClick={() => {
              onStop?.();
            }}
          >
            <Square className="size-3.5 fill-current" aria-hidden="true" />
            {compact ? null : <span>{t('chat.composer.stopShort')}</span>}
          </Button>
        ) : (
          <Button
            type="submit"
            size="icon"
            className="min-h-10 min-w-10 shrink-0"
            disabled={!canSend}
            aria-label={t('chat.composer.send')}
          >
            <ArrowUp className="size-4" aria-hidden="true" />
          </Button>
        )}
      </div>

      <div
        className={cn(
          'mt-1.5 flex min-w-0 flex-wrap items-center justify-between gap-2 px-1',
          compact && !isTooLong && !showCounter && 'mt-0 h-0 overflow-hidden',
        )}
      >
        <div className="min-w-0 flex-1">
          {isTooLong ? (
            <p
              id={errorId}
              role="alert"
              className="text-xs font-medium text-destructive break-words"
            >
              {t('chat.composer.tooLong', { max: maxLength })}
            </p>
          ) : null}
          <p
            id={hintId}
            className={compact || isTooLong ? 'sr-only' : 'text-xs text-muted-foreground'}
          >
            {t('chat.composer.hint')}
          </p>
        </div>

        {showCounter ? (
          <span
            className={cn(
              'shrink-0 text-xs tabular-nums',
              isTooLong ? 'font-medium text-destructive' : 'text-muted-foreground',
            )}
          >
            {t('chat.composer.charCount', { count: length, max: maxLength })}
          </span>
        ) : null}
      </div>
    </form>
  );
}

export default ChatComposer;
