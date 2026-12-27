<script setup lang="ts">
import { computed, onUnmounted, ref } from 'vue';
import { Link } from '@inertiajs/vue3';
import {
  ArrowUpRight,
  Check,
  Copy,
  LifeBuoy,
  Sparkles,
  ThumbsDown,
  ThumbsUp,
} from 'lucide-vue-next';
import { useChatI18n } from '@/lib/i18n-chat';
import { cn } from '@/lib/utils';
import type { ChatFeedbackRating, ChatMessageDto, ChatMode } from '@/types/chat';
import { isSafeInternalHref, parseMarkdown, type MarkdownBlock } from './markdown';

const COPY_FEEDBACK_MS = 1800;

const props = withDefaults(
  defineProps<{
    message: ChatMessageDto;
    responderName?: string;
    isStreaming?: boolean;
    feedbackPending?: boolean;
    compact?: boolean;
  }>(),
  {
    responderName: undefined,
    isStreaming: false,
    feedbackPending: false,
    compact: false,
  },
);

const emit = defineEmits<{
  (event: 'feedback', payload: { messageId: string; rating: ChatFeedbackRating }): void;
}>();

const { t, formatDate } = useChatI18n();

const copiedMessage = ref(false);
const copiedCodeIndex = ref<number | null>(null);
let copyMessageTimer: ReturnType<typeof setTimeout> | null = null;
let copyCodeTimer: ReturnType<typeof setTimeout> | null = null;
let isUnmounted = false;

const messageMode = computed<ChatMode>(() =>
  props.message.metadata.mode === 'support' ? 'support' : 'assistant',
);

const displayResponderName = computed(() => {
  const custom = props.responderName?.trim();
  if (custom) {
    return custom;
  }
  return messageMode.value === 'support'
    ? t('chat.modes.support')
    : t('chat.modes.assistant');
});

const ticketRef = computed(() => {
  const value = props.message.metadata.ticketRef?.trim();
  return value && value.length > 0 ? value : null;
});

const formattedTime = computed(() =>
  props.isStreaming ? '' : formatDate(props.message.createdAt),
);

const blocks = computed<MarkdownBlock[]>(() =>
  props.message.role === 'assistant' ? parseMarkdown(props.message.content) : [],
);

const sources = computed(() =>
  (props.message.metadata.sources ?? []).map((item) => item.trim()).filter((item) => item.length > 0),
);

const safeActionLinks = computed(() => {
  const rawLinks = props.message.metadata.actionLinks ?? [];
  const valid: Array<{ label: string; href: string }> = [];
  for (const link of rawLinks) {
    const safeHref = isSafeInternalHref(link.href);
    const label = link.label.trim();
    if (safeHref !== null && label.length > 0) {
      valid.push({ label, href: safeHref });
    }
  }
  return valid;
});

const isOptimistic = computed(() => props.message.id.startsWith('temp-'));

const currentFeedback = computed<ChatFeedbackRating>(() => props.message.metadata.feedback ?? null);

const showFooter = computed(() => !props.isStreaming && props.message.role === 'assistant');

const showCopyMessageButton = computed(() => props.message.content.trim().length > 0);

const showFeedbackButtons = computed(() => !isOptimistic.value);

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

async function copyMessage(): Promise<void> {
  const ok = await writeClipboard(props.message.content);
  if (isUnmounted) {
    return;
  }
  if (!ok) {
    return;
  }
  copiedMessage.value = true;
  if (copyMessageTimer !== null) {
    clearTimeout(copyMessageTimer);
  }
  copyMessageTimer = setTimeout(() => {
    copiedMessage.value = false;
    copyMessageTimer = null;
  }, COPY_FEEDBACK_MS);
}

async function copyCode(content: string, index: number): Promise<void> {
  const ok = await writeClipboard(content);
  if (isUnmounted) {
    return;
  }
  if (!ok) {
    return;
  }
  copiedCodeIndex.value = index;
  if (copyCodeTimer !== null) {
    clearTimeout(copyCodeTimer);
  }
  copyCodeTimer = setTimeout(() => {
    copiedCodeIndex.value = null;
    copyCodeTimer = null;
  }, COPY_FEEDBACK_MS);
}

function submitFeedback(rating: 'up' | 'down'): void {
  if (props.feedbackPending || isOptimistic.value) {
    return;
  }
  emit('feedback', { messageId: props.message.id, rating });
}

onUnmounted(() => {
  isUnmounted = true;
  if (copyMessageTimer !== null) {
    clearTimeout(copyMessageTimer);
    copyMessageTimer = null;
  }
  if (copyCodeTimer !== null) {
    clearTimeout(copyCodeTimer);
    copyCodeTimer = null;
  }
});
</script>

<template>
  <!-- System message -->
  <div v-if="props.message.role === 'system'" class="flex min-w-0 justify-center px-2">
    <p
      class="max-w-full rounded-full border border-border/70 bg-muted px-3 py-1 text-center text-xs text-muted-foreground break-words"
    >
      <span class="sr-only">{{ t('chat.message.system') }}: </span>{{ props.message.content }}
    </p>
  </div>

  <!-- User message -->
  <article
    v-else-if="props.message.role === 'user'"
    class="flex min-w-0 flex-col items-end gap-1"
  >
    <div class="flex max-w-full items-center gap-2 px-1 text-[11px] text-muted-foreground">
      <span class="font-medium">{{ t('chat.message.you') }}</span>
      <time
        v-if="formattedTime"
        :datetime="props.message.createdAt"
        class="tabular-nums"
      >
        {{ formattedTime }}
      </time>
    </div>
    <div
      :class="
        cn(
          'min-w-0 rounded-2xl rounded-tr-sm border border-primary/20 bg-primary/10 text-foreground',
          props.compact ? 'max-w-[92%] px-3 py-2' : 'max-w-[85%] px-4 py-2.5 sm:max-w-[75%]',
        )
      "
    >
      <p class="whitespace-pre-wrap text-sm leading-relaxed break-words">
        {{ props.message.content }}
      </p>
    </div>
  </article>

  <!-- Assistant / Support message -->
  <article
    v-else
    class="flex min-w-0 items-start gap-2.5"
  >
    <div
      :class="
        cn(
          'mt-0.5 flex size-8 shrink-0 items-center justify-center rounded-lg border border-border/70',
          messageMode === 'support'
            ? 'bg-info/10 text-info'
            : 'bg-primary/10 text-primary',
        )
      "
      aria-hidden="true"
    >
      <LifeBuoy v-if="messageMode === 'support'" class="size-4" />
      <Sparkles v-else class="size-4" />
    </div>

    <div
      :class="
        cn(
          'min-w-0 rounded-2xl rounded-tl-sm border border-border/80 bg-card text-card-foreground shadow-2xs',
          props.compact
            ? 'flex-1 px-3 py-2.5'
            : 'max-w-[calc(100%-2.75rem)] px-4 py-3 sm:max-w-[86%]',
        )
      "
    >
      <!-- Header -->
      <header class="mb-2 flex min-w-0 flex-wrap items-center gap-x-2 gap-y-1">
        <span class="truncate text-xs font-semibold text-foreground">
          {{ displayResponderName }}
        </span>
        <span
          v-if="ticketRef"
          class="inline-flex items-center rounded-md border border-border bg-surface-subtle px-1.5 py-0.5 font-mono text-[11px] font-medium leading-none text-foreground tabular-nums"
        >
          {{ t('chat.message.ticketLabel', { ref: ticketRef }) }}
        </span>
        <time
          v-if="formattedTime"
          :datetime="props.message.createdAt"
          class="text-[11px] text-muted-foreground tabular-nums"
        >
          {{ formattedTime }}
        </time>
      </header>

      <!-- Safe Markdown body -->
      <div class="min-w-0 space-y-2.5">
        <template v-for="(block, blockIndex) in blocks" :key="blockIndex">
          <!-- Paragraph -->
          <p v-if="block.type === 'paragraph'" class="text-sm leading-relaxed break-words">
            <template v-for="(inline, inlineIndex) in block.inlines" :key="inlineIndex">
              <br v-if="inline.type === 'break'" />
              <strong v-else-if="inline.type === 'bold'" class="font-semibold">{{ inline.text }}</strong>
              <code
                v-else-if="inline.type === 'code'"
                class="rounded bg-muted px-1.5 py-0.5 font-mono text-[0.85em] text-foreground break-words"
              >{{ inline.text }}</code>
              <template v-else>{{ inline.text }}</template>
            </template>
          </p>

          <!-- Headings -->
          <h3
            v-else-if="block.type === 'heading' && block.level === 1"
            class="text-base font-semibold tracking-tight text-foreground break-words"
          >
            <template v-for="(inline, inlineIndex) in block.inlines" :key="inlineIndex">
              <br v-if="inline.type === 'break'" />
              <strong v-else-if="inline.type === 'bold'" class="font-semibold">{{ inline.text }}</strong>
              <code
                v-else-if="inline.type === 'code'"
                class="rounded bg-muted px-1.5 py-0.5 font-mono text-[0.85em] text-foreground break-words"
              >{{ inline.text }}</code>
              <template v-else>{{ inline.text }}</template>
            </template>
          </h3>

          <h4
            v-else-if="block.type === 'heading' && block.level === 2"
            class="text-sm font-semibold tracking-tight text-foreground break-words"
          >
            <template v-for="(inline, inlineIndex) in block.inlines" :key="inlineIndex">
              <br v-if="inline.type === 'break'" />
              <strong v-else-if="inline.type === 'bold'" class="font-semibold">{{ inline.text }}</strong>
              <code
                v-else-if="inline.type === 'code'"
                class="rounded bg-muted px-1.5 py-0.5 font-mono text-[0.85em] text-foreground break-words"
              >{{ inline.text }}</code>
              <template v-else>{{ inline.text }}</template>
            </template>
          </h4>

          <h5
            v-else-if="block.type === 'heading'"
            class="text-sm font-medium text-foreground break-words"
          >
            <template v-for="(inline, inlineIndex) in block.inlines" :key="inlineIndex">
              <br v-if="inline.type === 'break'" />
              <strong v-else-if="inline.type === 'bold'" class="font-semibold">{{ inline.text }}</strong>
              <code
                v-else-if="inline.type === 'code'"
                class="rounded bg-muted px-1.5 py-0.5 font-mono text-[0.85em] text-foreground break-words"
              >{{ inline.text }}</code>
              <template v-else>{{ inline.text }}</template>
            </template>
          </h5>

          <!-- Unordered list -->
          <ul
            v-else-if="block.type === 'unordered-list'"
            class="list-disc space-y-1 pl-5 text-sm leading-relaxed"
          >
            <li
              v-for="(item, itemIndex) in block.items"
              :key="itemIndex"
              class="break-words"
            >
              <template v-for="(inline, inlineIndex) in item" :key="inlineIndex">
                <br v-if="inline.type === 'break'" />
                <strong v-else-if="inline.type === 'bold'" class="font-semibold">{{ inline.text }}</strong>
                <code
                  v-else-if="inline.type === 'code'"
                  class="rounded bg-muted px-1.5 py-0.5 font-mono text-[0.85em] text-foreground break-words"
                >{{ inline.text }}</code>
                <template v-else>{{ inline.text }}</template>
              </template>
            </li>
          </ul>

          <!-- Ordered list -->
          <ol
            v-else-if="block.type === 'ordered-list'"
            :start="block.start"
            class="list-decimal space-y-1 pl-5 text-sm leading-relaxed tabular-nums"
          >
            <li
              v-for="(item, itemIndex) in block.items"
              :key="itemIndex"
              class="break-words"
            >
              <template v-for="(inline, inlineIndex) in item" :key="inlineIndex">
                <br v-if="inline.type === 'break'" />
                <strong v-else-if="inline.type === 'bold'" class="font-semibold">{{ inline.text }}</strong>
                <code
                  v-else-if="inline.type === 'code'"
                  class="rounded bg-muted px-1.5 py-0.5 font-mono text-[0.85em] text-foreground break-words"
                >{{ inline.text }}</code>
                <template v-else>{{ inline.text }}</template>
              </template>
            </li>
          </ol>

          <!-- Fenced code block -->
          <div
            v-else-if="block.type === 'code'"
            class="max-w-full min-w-0 rounded-lg border border-border bg-surface-subtle"
          >
            <div class="flex items-center justify-between gap-2 border-b border-border/80 px-3 py-1">
              <span class="min-w-0 truncate font-mono text-xs text-muted-foreground">
                {{ block.language || t('chat.message.codeBlock') }}
              </span>
              <button
                type="button"
                class="inline-flex min-h-10 min-w-10 shrink-0 items-center justify-center gap-1.5 rounded-md px-2 text-xs font-medium text-muted-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-surface-subtle"
                :aria-label="
                  copiedCodeIndex === blockIndex
                    ? t('chat.message.codeCopied')
                    : t('chat.message.copyCode')
                "
                @click="copyCode(block.content, blockIndex)"
              >
                <Check
                  v-if="copiedCodeIndex === blockIndex"
                  class="size-3.5 text-success"
                  aria-hidden="true"
                />
                <Copy v-else class="size-3.5" aria-hidden="true" />
                <span v-if="!props.compact" class="hidden sm:inline">
                  {{
                    copiedCodeIndex === blockIndex
                      ? t('chat.message.codeCopied')
                      : t('chat.message.copyCode')
                  }}
                </span>
              </button>
            </div>
            <pre class="overflow-x-auto p-3 text-xs leading-relaxed text-foreground"><code class="font-mono">{{ block.content }}</code></pre>
          </div>
        </template>

        <!-- Streaming cursor -->
        <span
          v-if="props.isStreaming"
          class="inline-block h-4 w-1.5 rounded-xs bg-primary/80 align-middle animate-pulse motion-reduce:animate-none"
          aria-hidden="true"
        />
      </div>

      <!-- Sources -->
      <div
        v-if="showFooter && sources.length > 0"
        class="mt-3 flex min-w-0 flex-wrap items-center gap-1.5 border-t border-border/60 pt-2.5"
      >
        <span class="me-1 text-[11px] font-semibold text-muted-foreground">
          {{ t('chat.message.sourcesLabel') }}:
        </span>
        <span
          v-for="(source, sourceIndex) in sources"
          :key="`${source}-${sourceIndex}`"
          class="max-w-full rounded-md border border-border/70 bg-muted px-2 py-0.5 text-xs text-muted-foreground break-words"
        >
          {{ source }}
        </span>
      </div>

      <!-- Safe internal action links -->
      <div
        v-if="showFooter && safeActionLinks.length > 0"
        class="mt-3 flex min-w-0 flex-wrap items-center gap-2 border-t border-border/60 pt-2.5"
      >
        <span class="sr-only">{{ t('chat.message.actionsLabel') }}</span>
        <Link
          v-for="(link, linkIndex) in safeActionLinks"
          :key="`${link.href}-${linkIndex}`"
          :href="link.href"
          class="inline-flex min-h-10 max-w-full items-center gap-1.5 rounded-md border border-border bg-background px-3 py-1.5 text-xs font-medium text-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-card break-words"
        >
          <span class="min-w-0 break-words">{{ link.label }}</span>
          <ArrowUpRight class="size-3.5 shrink-0 text-muted-foreground" aria-hidden="true" />
        </Link>
      </div>

      <!-- Message actions -->
      <div
        v-if="showFooter && (showCopyMessageButton || showFeedbackButtons)"
        class="mt-2.5 flex flex-wrap items-center gap-1 border-t border-border/60 pt-2"
      >
        <button
          v-if="showCopyMessageButton"
          type="button"
          class="inline-flex min-h-10 min-w-10 items-center justify-center gap-1.5 rounded-md px-2.5 text-xs font-medium text-muted-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-card"
          :aria-label="copiedMessage ? t('chat.message.copied') : t('chat.message.copy')"
          @click="copyMessage"
        >
          <Check v-if="copiedMessage" class="size-3.5 text-success" aria-hidden="true" />
          <Copy v-else class="size-3.5" aria-hidden="true" />
          <span v-if="!props.compact">
            {{ copiedMessage ? t('chat.message.copied') : t('chat.message.copy') }}
          </span>
        </button>

        <template v-if="showFeedbackButtons">
          <button
            type="button"
            :disabled="props.feedbackPending"
            :aria-pressed="currentFeedback === 'up'"
            :aria-label="t('chat.message.feedbackUp')"
            :class="
              cn(
                'inline-flex min-h-10 min-w-10 items-center justify-center rounded-md border transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-card disabled:pointer-events-none disabled:opacity-50',
                currentFeedback === 'up'
                  ? 'border-primary/30 bg-primary/10 text-primary'
                  : 'border-transparent text-muted-foreground hover:bg-accent hover:text-accent-foreground',
              )
            "
            @click="submitFeedback('up')"
          >
            <ThumbsUp class="size-3.5" aria-hidden="true" />
          </button>

          <button
            type="button"
            :disabled="props.feedbackPending"
            :aria-pressed="currentFeedback === 'down'"
            :aria-label="t('chat.message.feedbackDown')"
            :class="
              cn(
                'inline-flex min-h-10 min-w-10 items-center justify-center rounded-md border transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-card disabled:pointer-events-none disabled:opacity-50',
                currentFeedback === 'down'
                  ? 'border-destructive/30 bg-destructive/10 text-destructive'
                  : 'border-transparent text-muted-foreground hover:bg-accent hover:text-accent-foreground',
              )
            "
            @click="submitFeedback('down')"
          >
            <ThumbsDown class="size-3.5" aria-hidden="true" />
          </button>
        </template>
      </div>
    </div>
  </article>
</template>
