<script lang="ts">
  import { ArrowUp, Square } from '@lucide/svelte';
  import { onMount, tick } from 'svelte';
  import { Button } from '@/components/ui';
  import { useChatI18n } from '@/lib/i18n-chat';
  import { cn } from '@/lib/utils';
  import type { ChatMode } from '@/types/chat';

  const MAX_TEXTAREA_HEIGHT_PX = 160;

  interface Props {
    value?: string;
    mode: ChatMode;
    isStreaming?: boolean;
    disabled?: boolean;
    maxLength?: number;
    compact?: boolean;
    onSend?: (content: string) => void;
    onStop?: () => void;
  }

  let {
    value = $bindable(''),
    mode,
    isStreaming = false,
    disabled = false,
    maxLength = 4000,
    compact = false,
    onSend = undefined,
    onStop = undefined,
  }: Props = $props();

  const { t } = useChatI18n();

  const inputId = $props.id();
  const hintId = `${inputId}-hint`;
  const errorId = `${inputId}-error`;
  let textareaRef = $state<HTMLTextAreaElement | null>(null);

  const length = $derived(value.length);
  const trimmed = $derived(value.trim());
  const isTooLong = $derived(length > maxLength);
  const showCounter = $derived(length >= Math.floor(maxLength * 0.75));
  const canSend = $derived(trimmed.length > 0 && !isTooLong && !isStreaming && !disabled);

  const placeholder = $derived(
    mode === 'support'
      ? t('chat.composer.placeholderSupport')
      : t('chat.composer.placeholderAssistant'),
  );

  const describedBy = $derived(isTooLong ? `${errorId} ${hintId}` : hintId);

  function resizeTextarea(): void {
    const el = textareaRef;
    if (!el) {
      return;
    }
    el.style.height = 'auto';
    el.style.height = `${Math.min(el.scrollHeight, MAX_TEXTAREA_HEIGHT_PX)}px`;
  }

  function handleInput(event: Event): void {
    const target = event.currentTarget;
    if (target instanceof HTMLTextAreaElement) {
      value = target.value;
      resizeTextarea();
    }
  }

  function handleSend(): void {
    if (!canSend) {
      return;
    }
    const content = trimmed;
    value = '';
    void tick().then(() => {
      resizeTextarea();
    });
    onSend?.(content);
  }

  function handleSubmit(event: SubmitEvent): void {
    event.preventDefault();
    handleSend();
  }

  function handleKeydown(event: KeyboardEvent): void {
    if (event.key === 'Enter' && !event.shiftKey && !event.isComposing) {
      event.preventDefault();
      handleSend();
    }
  }

  $effect(() => {
    void value;
    void tick().then(() => {
      resizeTextarea();
    });
  });

  onMount(() => {
    resizeTextarea();
  });

  export function focus(): void {
    textareaRef?.focus();
  }
</script>

<form
  class={cn('min-w-0 shrink-0 border-t border-border bg-card', compact ? 'p-2.5' : 'p-3 sm:p-4')}
  onsubmit={handleSubmit}
>
  <div
    class={cn(
      'flex min-w-0 items-end gap-2 rounded-xl border bg-background px-3 py-2 transition-colors has-[textarea:focus-visible]:ring-2 has-[textarea:focus-visible]:ring-ring has-[textarea:focus-visible]:ring-offset-2 has-[textarea:focus-visible]:ring-offset-card',
      isTooLong ? 'border-destructive' : 'border-input',
    )}
  >
    <label for={inputId} class="sr-only">
      {t('chat.composer.label')}
    </label>

    <textarea
      id={inputId}
      bind:this={textareaRef}
      {value}
      rows={1}
      {disabled}
      {placeholder}
      aria-invalid={isTooLong ? 'true' : undefined}
      aria-describedby={describedBy}
      class="max-h-40 min-h-10 min-w-0 flex-1 resize-none overflow-y-auto bg-transparent py-2 text-base leading-relaxed text-foreground placeholder:text-muted-foreground focus-visible:outline-none disabled:cursor-not-allowed disabled:opacity-50 md:text-sm"
      oninput={handleInput}
      onkeydown={handleKeydown}
    ></textarea>

    {#if isStreaming}
      <Button
        type="button"
        variant="outline"
        size={compact ? 'icon' : 'sm'}
        class="min-h-10 min-w-10 shrink-0"
        aria-label={t('chat.composer.stop')}
        onclick={() => onStop?.()}
      >
        <Square class="size-3.5 fill-current" aria-hidden="true" />
        {#if !compact}
          <span>{t('chat.composer.stopShort')}</span>
        {/if}
      </Button>
    {:else}
      <Button
        type="submit"
        size="icon"
        class="min-h-10 min-w-10 shrink-0"
        disabled={!canSend}
        aria-label={t('chat.composer.send')}
      >
        <ArrowUp class="size-4" aria-hidden="true" />
      </Button>
    {/if}
  </div>

  <div
    class={cn(
      'mt-1.5 flex min-w-0 flex-wrap items-center justify-between gap-2 px-1',
      compact && !isTooLong && !showCounter && 'mt-0 h-0 overflow-hidden',
    )}
  >
    <div class="min-w-0 flex-1">
      {#if isTooLong}
        <p id={errorId} role="alert" class="text-xs font-medium text-destructive break-words">
          {t('chat.composer.tooLong', { max: maxLength })}
        </p>
      {/if}
      <p id={hintId} class={compact || isTooLong ? 'sr-only' : 'text-xs text-muted-foreground'}>
        {t('chat.composer.hint')}
      </p>
    </div>

    {#if showCounter}
      <span
        class={cn(
          'shrink-0 text-xs tabular-nums',
          isTooLong ? 'font-medium text-destructive' : 'text-muted-foreground',
        )}
      >
        {t('chat.composer.charCount', { count: length, max: maxLength })}
      </span>
    {/if}
  </div>
</form>
