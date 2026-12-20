<script setup lang="ts">
import { computed, nextTick, onMounted, ref, watch } from 'vue';
import { AlertCircle, ArrowDown, LifeBuoy, Loader2, Sparkles, X } from 'lucide-vue-next';
import { Alert, AlertDescription, Button } from '@/components/ui';
import { useChatI18n } from '@/lib/i18n-chat';
import { cn } from '@/lib/utils';
import type {
  ChatFeedbackRating,
  ChatMessageDto,
  ChatMode,
  ChatSuggestionDto,
} from '@/types/chat';
import ChatMessage from './ChatMessage.vue';

const NEAR_BOTTOM_THRESHOLD_PX = 80;

const props = withDefaults(
  defineProps<{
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
  }>(),
  {
    responderName: undefined,
    isLoading: false,
    isStreaming: false,
    streamingStatus: null,
    streamingContent: '',
    error: null,
    canRetry: false,
    feedbackPendingId: null,
    compact: false,
  },
);

const emit = defineEmits<{
  (event: 'select-suggestion', prompt: string): void;
  (event: 'feedback', payload: { messageId: string; rating: ChatFeedbackRating }): void;
  (event: 'retry'): void;
  (event: 'dismiss-error'): void;
}>();

const { t } = useChatI18n();

const scrollEl = ref<HTMLDivElement | null>(null);
const isNearBottom = ref(true);

const conversationKey = computed(() => props.messages[0]?.conversationId ?? null);

const showEmptyState = computed(
  () =>
    !props.isLoading &&
    props.messages.length === 0 &&
    !props.isStreaming &&
    !props.streamingContent,
);

const resolvedStreamingStatus = computed(
  () =>
    props.streamingStatus?.trim() ||
    (props.mode === 'support'
      ? t('chat.thread.streamingSupport')
      : t('chat.thread.streamingDefault')),
);

const syntheticStreamingMessage = computed<ChatMessageDto>(() => ({
  id: 'temp-streaming',
  conversationId: props.messages[0]?.conversationId ?? '',
  role: 'assistant',
  content: props.streamingContent ?? '',
  metadata: { mode: props.mode },
  createdAt: '',
}));

const showScrollButton = computed(
  () => !isNearBottom.value && (props.messages.length > 0 || props.isStreaming),
);

function handleScroll(): void {
  const el = scrollEl.value;
  if (!el) {
    return;
  }
  const distanceFromBottom = el.scrollHeight - el.scrollTop - el.clientHeight;
  isNearBottom.value = distanceFromBottom <= NEAR_BOTTOM_THRESHOLD_PX;
}

function scrollToBottom(behavior: ScrollBehavior = 'auto'): void {
  const el = scrollEl.value;
  if (!el) {
    return;
  }
  el.scrollTo({ top: el.scrollHeight, behavior });
  isNearBottom.value = true;
}

watch(
  [
    () => props.messages.length,
    () => props.messages[props.messages.length - 1]?.id,
    () => props.streamingContent,
  ],
  () => {
    if (!isNearBottom.value) {
      return;
    }
    nextTick(() => {
      scrollToBottom('auto');
    });
  },
);

watch(
  [conversationKey, () => props.isLoading],
  ([nextKey, nextLoading], [prevKey, prevLoading]) => {
    const switchedConversation = nextKey !== prevKey;
    const finishedLoading = prevLoading === true && nextLoading === false;
    if (!switchedConversation && !finishedLoading) {
      return;
    }
    isNearBottom.value = true;
    void nextTick(() => {
      scrollToBottom('auto');
    });
  },
);

watch(
  () => props.isStreaming,
  (streaming) => {
    if (streaming && isNearBottom.value) {
      nextTick(() => {
        scrollToBottom('auto');
      });
    }
  },
);

onMounted(() => {
  nextTick(() => {
    scrollToBottom('auto');
  });
});
</script>

<template>
  <div class="relative flex min-h-0 min-w-0 flex-1 flex-col bg-background">
    <!-- Scrollable message area wrapper -->
    <div class="relative flex min-h-0 min-w-0 flex-1 flex-col">
      <div
        ref="scrollEl"
        role="log"
        tabindex="0"
        :aria-label="t('chat.thread.regionLabel')"
        aria-relevant="additions text"
        :class="
          cn(
            'flex min-h-0 min-w-0 flex-1 flex-col overflow-y-auto overscroll-contain focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-inset',
            props.compact ? 'gap-3 p-3' : 'gap-4 p-4 sm:p-6',
          )
        "
        @scroll.passive="handleScroll"
      >
        <!-- Loading state -->
        <div
          v-if="props.isLoading"
          role="status"
          aria-live="polite"
          class="flex flex-col gap-4 py-4"
        >
          <div class="flex items-center justify-center gap-2 text-sm text-muted-foreground">
            <Loader2 class="size-4 animate-spin motion-reduce:animate-none" aria-hidden="true" />
            <span>{{ t('chat.thread.loading') }}</span>
          </div>
          <div
            class="h-16 w-3/4 rounded-2xl border border-border/60 bg-muted/60 animate-pulse motion-reduce:animate-none"
            aria-hidden="true"
          />
          <div
            class="ms-auto h-12 w-1/2 rounded-2xl border border-border/60 bg-muted/60 animate-pulse motion-reduce:animate-none"
            aria-hidden="true"
          />
        </div>

        <!-- Mode-aware empty state -->
        <div
          v-else-if="showEmptyState"
          class="flex flex-1 flex-col items-center justify-center px-2 py-8 text-center"
        >
          <div
            :class="
              cn(
                'mb-4 flex size-12 items-center justify-center rounded-2xl border border-border/80',
                props.mode === 'support'
                  ? 'bg-info/10 text-info'
                  : 'bg-primary/10 text-primary',
              )
            "
            aria-hidden="true"
          >
            <LifeBuoy v-if="props.mode === 'support'" class="size-6" />
            <Sparkles v-else class="size-6" />
          </div>

          <h2 class="text-base font-semibold tracking-tight text-foreground sm:text-lg">
            {{
              props.mode === 'support'
                ? t('chat.thread.emptySupportTitle')
                : t('chat.thread.emptyAssistantTitle')
            }}
          </h2>
          <p class="mt-1.5 max-w-md text-sm leading-relaxed text-muted-foreground">
            {{
              props.mode === 'support'
                ? t('chat.thread.emptySupportDesc')
                : t('chat.thread.emptyAssistantDesc')
            }}
          </p>

          <div
            v-if="props.suggestions.length > 0"
            role="group"
            :aria-label="t('chat.thread.suggestionsLabel')"
            class="mt-6 flex w-full max-w-xl flex-wrap justify-center gap-2"
          >
            <button
              v-for="suggestion in props.suggestions"
              :key="suggestion.id"
              type="button"
              class="inline-flex min-h-10 max-w-full items-center rounded-lg border border-border bg-card px-3.5 py-2 text-start text-sm font-medium text-foreground shadow-2xs transition-colors hover:border-primary/40 hover:bg-accent/60 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background break-words"
              @click="emit('select-suggestion', suggestion.prompt)"
            >
              <span class="min-w-0 break-words">{{ suggestion.label }}</span>
            </button>
          </div>
        </div>

        <!-- Message list -->
        <template v-else>
          <ChatMessage
            v-for="message in props.messages"
            :key="message.id"
            :message="message"
            :responder-name="props.responderName"
            :compact="props.compact"
            :feedback-pending="props.feedbackPendingId === message.id"
            @feedback="emit('feedback', $event)"
          />

          <!-- Streaming status & synthetic message -->
          <template v-if="props.isStreaming">
            <div
              role="status"
              aria-live="polite"
              class="flex min-w-0 items-center"
            >
              <span
                class="inline-flex max-w-full items-center gap-2 rounded-full border border-border bg-surface-subtle px-3 py-1.5 text-xs font-medium text-muted-foreground"
              >
                <Loader2
                  class="size-3.5 shrink-0 animate-spin text-primary motion-reduce:animate-none"
                  aria-hidden="true"
                />
                <span class="min-w-0 break-words">{{ resolvedStreamingStatus }}</span>
              </span>
            </div>

            <div v-if="props.streamingContent" aria-live="off">
              <ChatMessage
                :message="syntheticStreamingMessage"
                :responder-name="props.responderName"
                :compact="props.compact"
                :is-streaming="true"
              />
            </div>
          </template>
        </template>
      </div>

      <!-- Floating scroll-to-bottom pill -->
      <div
        v-if="showScrollButton"
        class="pointer-events-none absolute inset-x-0 bottom-3 flex justify-center px-3"
      >
        <button
          type="button"
          class="pointer-events-auto inline-flex min-h-10 items-center gap-1.5 rounded-full border border-border bg-popover px-3.5 py-2 text-xs font-medium text-popover-foreground shadow-md transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
          :aria-label="t('chat.thread.scrollToBottom')"
          @click="scrollToBottom('smooth')"
        >
          <ArrowDown class="size-3.5 shrink-0" aria-hidden="true" />
          <span :class="props.compact ? 'sr-only' : ''">
            {{ t('chat.thread.scrollToBottom') }}
          </span>
        </button>
      </div>
    </div>

    <!-- Error banner -->
    <div
      v-if="props.error"
      :class="cn('shrink-0', props.compact ? 'px-2.5 pb-2' : 'px-4 pb-3 sm:px-6')"
    >
      <Alert variant="destructive" role="alert" class="flex-wrap items-start gap-2 p-3">
        <AlertCircle class="mt-0.5 size-4 shrink-0 text-destructive" aria-hidden="true" />
        <AlertDescription class="min-w-0 flex-1 basis-[12rem] text-xs text-foreground break-words sm:text-sm">
          {{ props.error }}
        </AlertDescription>
        <div class="ms-auto flex shrink-0 items-center gap-1.5">
          <Button
            v-if="props.canRetry"
            type="button"
            variant="outline"
            size="sm"
            class="min-h-10"
            @click="emit('retry')"
          >
            {{ t('chat.thread.retry') }}
          </Button>
          <Button
            type="button"
            variant="ghost"
            size="icon"
            class="min-h-10 min-w-10"
            :aria-label="t('chat.thread.dismissError')"
            @click="emit('dismiss-error')"
          >
            <X class="size-4" aria-hidden="true" />
          </Button>
        </div>
      </Alert>
    </div>
  </div>
</template>
