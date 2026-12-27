<script setup lang="ts">
import { computed, nextTick, onMounted, ref, useId, watch } from 'vue';
import { ArrowUp, Square } from 'lucide-vue-next';
import { Button } from '@/components/ui';
import { useChatI18n } from '@/lib/i18n-chat';
import { cn } from '@/lib/utils';
import type { ChatMode } from '@/types/chat';

const MAX_TEXTAREA_HEIGHT_PX = 160;

const props = withDefaults(
  defineProps<{
    modelValue?: string;
    mode: ChatMode;
    isStreaming?: boolean;
    disabled?: boolean;
    maxLength?: number;
    compact?: boolean;
  }>(),
  {
    modelValue: undefined,
    isStreaming: false,
    disabled: false,
    maxLength: 4000,
    compact: false,
  },
);

const emit = defineEmits<{
  (event: 'update:modelValue', value: string): void;
  (event: 'send', content: string): void;
  (event: 'stop'): void;
}>();

const { t } = useChatI18n();

const inputId = useId();
const hintId = `${inputId}-hint`;
const errorId = `${inputId}-error`;
const textareaRef = ref<HTMLTextAreaElement | null>(null);
const internalDraft = ref(props.modelValue ?? '');

const draft = computed<string>({
  get: () => (props.modelValue !== undefined ? props.modelValue : internalDraft.value),
  set: (value: string) => {
    internalDraft.value = value;
    emit('update:modelValue', value);
  },
});

const length = computed(() => draft.value.length);
const trimmed = computed(() => draft.value.trim());
const isTooLong = computed(() => length.value > props.maxLength);
const showCounter = computed(() => length.value >= Math.floor(props.maxLength * 0.75));
const canSend = computed(
  () => trimmed.value.length > 0 && !isTooLong.value && !props.isStreaming && !props.disabled,
);

const placeholder = computed(() =>
  props.mode === 'support'
    ? t('chat.composer.placeholderSupport')
    : t('chat.composer.placeholderAssistant'),
);

const describedBy = computed(() => (isTooLong.value ? `${errorId} ${hintId}` : hintId));

function resizeTextarea(): void {
  const el = textareaRef.value;
  if (!el) {
    return;
  }
  el.style.height = 'auto';
  el.style.height = `${Math.min(el.scrollHeight, MAX_TEXTAREA_HEIGHT_PX)}px`;
}

function handleInput(event: Event): void {
  const target = event.target;
  if (target instanceof HTMLTextAreaElement) {
    draft.value = target.value;
    resizeTextarea();
  }
}

function handleSend(): void {
  if (!canSend.value) {
    return;
  }
  const content = trimmed.value;
  draft.value = '';
  nextTick(() => {
    resizeTextarea();
  });
  emit('send', content);
}

function handleKeydown(event: KeyboardEvent): void {
  if (event.key === 'Enter' && !event.shiftKey && !event.isComposing) {
    event.preventDefault();
    handleSend();
  }
}

watch(
  () => props.modelValue,
  (nextValue) => {
    if (nextValue !== undefined && nextValue !== internalDraft.value) {
      internalDraft.value = nextValue;
    }
    nextTick(() => {
      resizeTextarea();
    });
  },
);

onMounted(() => {
  resizeTextarea();
});

defineExpose({
  focus: () => textareaRef.value?.focus(),
});
</script>

<template>
  <form
    class="min-w-0 shrink-0 border-t border-border bg-card"
    :class="props.compact ? 'p-2.5' : 'p-3 sm:p-4'"
    @submit.prevent="handleSend"
  >
    <div
      :class="
        cn(
          'flex min-w-0 items-end gap-2 rounded-xl border bg-background px-3 py-2 transition-colors has-[textarea:focus-visible]:ring-2 has-[textarea:focus-visible]:ring-ring has-[textarea:focus-visible]:ring-offset-2 has-[textarea:focus-visible]:ring-offset-card',
          isTooLong ? 'border-destructive' : 'border-input',
        )
      "
    >
      <label :for="inputId" class="sr-only">
        {{ t('chat.composer.label') }}
      </label>

      <textarea
        :id="inputId"
        ref="textareaRef"
        :value="draft"
        rows="1"
        :disabled="props.disabled"
        :placeholder="placeholder"
        :aria-invalid="isTooLong ? 'true' : undefined"
        :aria-describedby="describedBy"
        class="max-h-40 min-h-10 min-w-0 flex-1 resize-none overflow-y-auto bg-transparent py-2 text-base leading-relaxed text-foreground placeholder:text-muted-foreground focus-visible:outline-none disabled:cursor-not-allowed disabled:opacity-50 md:text-sm"
        @input="handleInput"
        @keydown="handleKeydown"
      />

      <Button
        v-if="props.isStreaming"
        type="button"
        variant="outline"
        :size="props.compact ? 'icon' : 'sm'"
        class="min-h-10 min-w-10 shrink-0"
        :aria-label="t('chat.composer.stop')"
        @click="emit('stop')"
      >
        <Square class="size-3.5 fill-current" aria-hidden="true" />
        <span v-if="!props.compact">{{ t('chat.composer.stopShort') }}</span>
      </Button>

      <Button
        v-else
        type="submit"
        size="icon"
        class="min-h-10 min-w-10 shrink-0"
        :disabled="!canSend"
        :aria-label="t('chat.composer.send')"
      >
        <ArrowUp class="size-4" aria-hidden="true" />
      </Button>
    </div>

    <div
      :class="
        cn(
          'mt-1.5 flex min-w-0 flex-wrap items-center justify-between gap-2 px-1',
          props.compact && !isTooLong && !showCounter && 'mt-0 h-0 overflow-hidden',
        )
      "
    >
      <div class="min-w-0 flex-1">
        <p
          v-if="isTooLong"
          :id="errorId"
          role="alert"
          class="text-xs font-medium text-destructive break-words"
        >
          {{ t('chat.composer.tooLong', { max: props.maxLength }) }}
        </p>
        <p
          :id="hintId"
          :class="props.compact || isTooLong ? 'sr-only' : 'text-xs text-muted-foreground'"
        >
          {{ t('chat.composer.hint') }}
        </p>
      </div>

      <span
        v-if="showCounter"
        :class="
          cn(
            'shrink-0 text-xs tabular-nums',
            isTooLong ? 'font-medium text-destructive' : 'text-muted-foreground',
          )
        "
      >
        {{ t('chat.composer.charCount', { count: length, max: props.maxLength }) }}
      </span>
    </div>
  </form>
</template>
