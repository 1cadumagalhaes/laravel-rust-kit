<script setup lang="ts">
import { computed, ref } from 'vue';
import { LifeBuoy, PanelLeft, Plus, Sparkles, X } from 'lucide-vue-next';
import {
  DialogClose,
  DialogContent,
  DialogDescription,
  DialogOverlay,
  DialogPortal,
  DialogRoot,
  DialogTitle,
} from 'reka-ui';
import ChatComposer from './ChatComposer.vue';
import ChatConversationList from './ChatConversationList.vue';
import ChatThread from './ChatThread.vue';
import { useChat, type UseChatOptions } from '@/composables/useChat';
import { useChatI18n } from '@/lib/i18n-chat';
import { cn } from '@/lib/utils';
import type {
  ChatConversationDto,
  ChatFeedbackRating,
  ChatMessageDto,
  ChatMode,
  ChatSuggestionDto,
} from '@/types/chat';

const props = withDefaults(
  defineProps<{
    initialConversations?: ChatConversationDto[];
    initialActiveConversation?: ChatConversationDto | null;
    initialMessages?: ChatMessageDto[];
    initialSuggestions?: ChatSuggestionDto[];
    defaultMode?: ChatMode;
    responderName?: string;
    class?: string;
  }>(),
  {
    initialConversations: undefined,
    initialActiveConversation: undefined,
    initialMessages: undefined,
    initialSuggestions: undefined,
    defaultMode: undefined,
    responderName: undefined,
    class: undefined,
  },
);

const { t } = useChatI18n();

const chatOptions: UseChatOptions = {};
if (props.initialConversations !== undefined) {
  chatOptions.initialConversations = props.initialConversations;
}
if (props.initialActiveConversation !== undefined) {
  chatOptions.initialActiveConversation = props.initialActiveConversation;
}
if (props.initialMessages !== undefined) {
  chatOptions.initialMessages = props.initialMessages;
}
if (props.initialSuggestions !== undefined) {
  chatOptions.initialSuggestions = props.initialSuggestions;
}
if (props.defaultMode !== undefined) {
  chatOptions.defaultMode = props.defaultMode;
}
if (props.responderName !== undefined) {
  chatOptions.responderName = props.responderName;
}

const chat = useChat(chatOptions);

const draft = ref('');
const drawerOpen = ref(false);
const drawerTrigger = ref<HTMLButtonElement | null>(null);
const composerRef = ref<InstanceType<typeof ChatComposer> | null>(null);

const activeTitle = computed(() => {
  const current = chat.activeConversation.value;
  if (!current) {
    return '';
  }
  return current.title.trim() || t('chat.sidebar.untitled');
});

function handleSelectConversation(id: string): void {
  drawerOpen.value = false;
  void chat.selectConversation(id);
}

function handleNewConversation(): void {
  drawerOpen.value = false;
  draft.value = '';
  chat.startNewConversation();
  composerRef.value?.focus();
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
  if (chat.activeMode.value === mode || chat.isStreaming.value) {
    return;
  }
  void chat.setMode(mode);
}

function handleSend(content: string): void {
  const trimmed = content.trim();
  if (trimmed === '' || chat.isStreaming.value) {
    return;
  }
  draft.value = '';
  void chat.sendMessage(trimmed);
}

function handleFeedback(payload: { messageId: string; rating: ChatFeedbackRating }): void {
  void chat.submitFeedback(payload.messageId, payload.rating);
}

function handleDrawerCloseAutoFocus(event: Event): void {
  event.preventDefault();
  drawerTrigger.value?.focus();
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

<template>
  <section
    :class="
      cn(
        'flex h-[calc(100dvh-7.5rem)] min-h-[28rem] w-full min-w-0 overflow-hidden rounded-xl border border-border bg-card text-card-foreground shadow-2xs md:h-[calc(100dvh-4.5rem)]',
        props.class,
      )
    "
    :aria-label="t('chat.pageTitle')"
  >
    <aside
      class="hidden lg:flex lg:w-72 lg:shrink-0 lg:flex-col lg:border-e lg:border-border lg:bg-surface-subtle/50"
      :aria-label="t('chat.sidebar.title')"
    >
      <ChatConversationList
        :conversations="chat.sortedConversations.value"
        :active-conversation-id="chat.activeConversation.value?.id ?? null"
        :loading="chat.isLoadingConversations.value"
        :busy-conversation-id="chat.busyConversationId.value"
        @select="handleSelectConversation"
        @create="handleNewConversation"
        @rename="handleRename"
        @toggle-pin="handleTogglePin"
        @delete="handleDelete"
      />
    </aside>

    <DialogRoot v-model:open="drawerOpen">
      <DialogPortal>
        <DialogOverlay class="fixed inset-0 z-50 bg-overlay lg:hidden" />
        <DialogContent
          id="chat-conversations-drawer"
          class="fixed inset-y-0 start-0 z-50 flex w-[min(20rem,88vw)] flex-col border-e border-border bg-card text-card-foreground shadow-lg focus:outline-none lg:hidden"
          @close-auto-focus="handleDrawerCloseAutoFocus"
        >
          <div class="flex min-h-14 items-center justify-between gap-2 border-b border-border px-3 py-2">
            <DialogTitle class="truncate text-sm font-semibold text-foreground">
              {{ t('chat.sidebar.title') }}
            </DialogTitle>
            <DialogDescription class="sr-only">
              {{ t('chat.pageDescription') }}
            </DialogDescription>
            <DialogClose
              class="inline-flex size-10 min-h-10 min-w-10 shrink-0 items-center justify-center rounded-lg text-muted-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
              :aria-label="t('chat.sidebar.close')"
            >
              <X class="size-4" aria-hidden="true" />
            </DialogClose>
          </div>

          <div class="min-h-0 flex-1 overflow-hidden">
            <ChatConversationList
              :conversations="chat.sortedConversations.value"
              :active-conversation-id="chat.activeConversation.value?.id ?? null"
              :loading="chat.isLoadingConversations.value"
              :busy-conversation-id="chat.busyConversationId.value"
              @select="handleSelectConversation"
              @create="handleNewConversation"
              @rename="handleRename"
              @toggle-pin="handleTogglePin"
              @delete="handleDelete"
            />
          </div>
        </DialogContent>
      </DialogPortal>
    </DialogRoot>

    <div class="flex min-h-0 min-w-0 flex-1 flex-col bg-background">
      <header
        class="flex min-w-0 flex-wrap items-center justify-between gap-2 border-b border-border bg-card px-3 py-2.5 sm:px-4"
      >
        <div class="flex min-w-0 flex-1 items-center gap-2 sm:gap-3">
          <button
            ref="drawerTrigger"
            type="button"
            class="inline-flex min-h-10 min-w-10 shrink-0 items-center justify-center rounded-lg text-muted-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring lg:hidden"
            :aria-label="t('chat.sidebar.open')"
            aria-haspopup="dialog"
            aria-controls="chat-conversations-drawer"
            :aria-expanded="drawerOpen"
            @click="drawerOpen = true"
          >
            <PanelLeft class="size-5" aria-hidden="true" />
          </button>

          <div
            role="group"
            :aria-label="t('chat.modes.label')"
            class="inline-flex min-w-0 shrink-0 items-center gap-0.5 rounded-lg border border-border/80 bg-surface-subtle p-0.5"
          >
            <button
              type="button"
              :aria-pressed="chat.activeMode.value === 'assistant'"
              :disabled="chat.isStreaming.value"
              :class="modeButtonClass(chat.activeMode.value === 'assistant')"
              @click="handleModeChange('assistant')"
            >
              <Sparkles class="size-3.5 shrink-0" aria-hidden="true" />
              <span class="sm:hidden">{{ t('chat.modes.assistantShort') }}</span>
              <span class="hidden sm:inline">{{ t('chat.modes.assistant') }}</span>
            </button>
            <button
              type="button"
              :aria-pressed="chat.activeMode.value === 'support'"
              :disabled="chat.isStreaming.value"
              :class="modeButtonClass(chat.activeMode.value === 'support')"
              @click="handleModeChange('support')"
            >
              <LifeBuoy class="size-3.5 shrink-0" aria-hidden="true" />
              <span class="sm:hidden">{{ t('chat.modes.supportShort') }}</span>
              <span class="hidden sm:inline">{{ t('chat.modes.support') }}</span>
            </button>
          </div>

          <p
            v-if="activeTitle"
            class="hidden min-w-0 truncate text-sm font-medium text-muted-foreground sm:block"
            :title="activeTitle"
          >
            {{ activeTitle }}
          </p>
        </div>

        <button
          type="button"
          class="inline-flex min-h-10 min-w-10 shrink-0 items-center justify-center rounded-lg text-muted-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring lg:hidden"
          :aria-label="t('chat.sidebar.newConversation')"
          :title="t('chat.sidebar.newConversation')"
          @click="handleNewConversation"
        >
          <Plus class="size-5" aria-hidden="true" />
        </button>
      </header>

      <div class="flex min-h-0 min-w-0 flex-1 flex-col">
        <ChatThread
          :messages="chat.messages.value"
          :mode="chat.activeMode.value"
          :suggestions="chat.filteredSuggestions.value"
          :responder-name="chat.responderName.value"
          :is-loading="chat.isLoadingMessages.value"
          :is-streaming="chat.isStreaming.value"
          :streaming-status="chat.streamingStatus.value || null"
          :streaming-content="chat.streamingContent.value"
          :error="chat.error.value"
          :can-retry="Boolean(chat.lastFailedPrompt.value)"
          :feedback-pending-id="chat.feedbackPendingId.value"
          @select-suggestion="handleSend"
          @feedback="handleFeedback"
          @retry="chat.retryLastMessage"
          @dismiss-error="chat.clearError"
        />
      </div>

      <div class="border-t border-border bg-card p-3 sm:p-4">
        <ChatComposer
          ref="composerRef"
          v-model="draft"
          :mode="chat.activeMode.value"
          :is-streaming="chat.isStreaming.value"
          @send="handleSend"
          @stop="chat.stopStreaming"
        />
      </div>
    </div>
  </section>
</template>
