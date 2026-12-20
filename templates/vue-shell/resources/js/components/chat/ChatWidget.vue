<script setup lang="ts">
import { computed, ref, watch } from 'vue';
import { Link } from '@inertiajs/vue3';
import {
  Check,
  History,
  LifeBuoy,
  Maximize2,
  MessageSquare,
  Sparkles,
  SquarePen,
  X,
} from 'lucide-vue-next';
import {
  DialogClose,
  DialogContent,
  DialogDescription,
  DialogOverlay,
  DialogPortal,
  DialogRoot,
  DialogTitle,
} from 'reka-ui';
import DropdownMenu from '@/components/ui/DropdownMenu.vue';
import type { DropdownMenuAction } from '@/components/ui/types';
import ChatComposer from './ChatComposer.vue';
import ChatThread from './ChatThread.vue';
import { useChat } from '@/composables/useChat';
import { useShell } from '@/composables/useShell';
import { useChatI18n } from '@/lib/i18n-chat';
import { cn } from '@/lib/utils';
import type { ChatFeedbackRating, ChatMode } from '@/types/chat';

const { page, user, activeToast } = useShell();
const { t } = useChatI18n();
const chat = useChat({ autoLoad: false });

const open = ref(false);
const draft = ref('');
const triggerButton = ref<HTMLButtonElement | null>(null);
const composerRef = ref<InstanceType<typeof ChatComposer> | null>(null);

const isChatRoute = computed(() => {
  const cleanPath = (page.url ?? '/').split('?')[0]?.split('#')[0] ?? '/';
  const normalized = cleanPath.replace(/\/+$/, '') || '/';
  return normalized === '/chat' || normalized.startsWith('/chat/');
});

const shouldRender = computed(() => Boolean(user.value) && !isChatRoute.value);

const conversationMenuItems = computed<DropdownMenuAction[]>(() =>
  chat.sortedConversations.value.slice(0, 15).map((conversation) => ({
    id: conversation.id,
    label: conversation.title.trim() || t('chat.sidebar.untitled'),
    description:
      conversation.mode === 'support'
        ? t('chat.modes.supportShort')
        : t('chat.modes.assistantShort'),
  })),
);

watch(
  () => page.url,
  () => {
    open.value = false;
  },
);

watch(shouldRender, (visible) => {
  if (!visible) {
    open.value = false;
  }
});

watch(open, (isOpen) => {
  if (isOpen && shouldRender.value && !chat.hasLoaded.value && !chat.isLoadingConversations.value) {
    void chat.loadConversations();
  }
});

function handleSelectConversation(id: string): void {
  void chat.selectConversation(id);
}

function handleNewConversation(): void {
  draft.value = '';
  chat.startNewConversation();
  composerRef.value?.focus();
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

function handleCloseAutoFocus(event: Event): void {
  if (!shouldRender.value) {
    return;
  }
  event.preventDefault();
  triggerButton.value?.focus();
}

function modeButtonClass(active: boolean): string {
  return cn(
    'inline-flex min-h-9 flex-1 items-center justify-center gap-1.5 whitespace-nowrap rounded-md px-2.5 text-xs font-medium transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring disabled:pointer-events-none disabled:opacity-50',
    active
      ? 'bg-background text-foreground shadow-2xs'
      : 'text-muted-foreground hover:text-foreground',
  );
}
</script>

<template>
  <template v-if="shouldRender">
    <button
      ref="triggerButton"
      type="button"
      :class="
        cn(
          'fixed end-4 z-40 inline-flex min-h-12 min-w-12 items-center justify-center rounded-full bg-primary text-primary-foreground shadow-lg transition-[transform,bottom,background-color] duration-200 hover:bg-primary/90 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background sm:end-6',
          activeToast ? 'bottom-40 sm:bottom-44' : 'bottom-4 sm:bottom-6',
        )
      "
      :aria-label="t('chat.widget.open')"
      :title="t('chat.widget.open')"
      :aria-expanded="open"
      aria-haspopup="dialog"
      @click="open = true"
    >
      <MessageSquare class="size-5" aria-hidden="true" />
    </button>

    <DialogRoot v-model:open="open">
      <DialogPortal>
        <DialogOverlay class="fixed inset-0 z-50 bg-overlay/25 sm:bg-transparent" />
        <DialogContent
          class="fixed inset-x-3 bottom-3 z-50 mx-auto flex h-[min(36rem,calc(100dvh-2rem))] w-[min(25rem,calc(100vw-1.5rem))] flex-col overflow-hidden rounded-2xl border border-border bg-card text-card-foreground shadow-2xl focus:outline-none sm:inset-x-auto sm:end-6 sm:bottom-6 sm:mx-0 sm:h-[min(36rem,calc(100dvh-5rem))]"
          @close-auto-focus="handleCloseAutoFocus"
        >
          <header class="border-b border-border bg-card px-3 py-2.5">
            <div class="flex items-center justify-between gap-2">
              <div class="min-w-0 flex-1">
                <DialogTitle class="truncate text-sm font-semibold text-foreground">
                  {{ t('chat.widget.title') }}
                </DialogTitle>
                <DialogDescription class="sr-only">
                  {{ t('chat.widget.description') }}
                </DialogDescription>
              </div>

              <div class="flex shrink-0 items-center gap-0.5">
                <DropdownMenu
                  v-if="chat.sortedConversations.value.length > 0"
                  :items="conversationMenuItems"
                  :label="t('chat.sidebar.title')"
                  side="bottom"
                  align="end"
                  content-class="w-64 max-h-72 overflow-y-auto"
                  @select="handleSelectConversation"
                >
                  <template #trigger>
                    <button
                      type="button"
                      class="inline-flex size-10 min-h-10 min-w-10 items-center justify-center rounded-lg text-muted-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
                      :aria-label="t('chat.widget.conversationsMenu')"
                      :title="t('chat.widget.conversationsMenu')"
                    >
                      <History class="size-4" aria-hidden="true" />
                    </button>
                  </template>
                  <template #item="{ item }">
                    <div class="flex min-w-0 flex-1 items-center justify-between gap-2">
                      <div class="flex min-w-0 flex-col">
                        <span class="truncate font-medium">{{ item.label }}</span>
                        <span
                          v-if="item.description"
                          class="truncate text-xs text-muted-foreground"
                        >
                          {{ item.description }}
                        </span>
                      </div>
                      <Check
                        v-if="item.id === chat.activeConversation.value?.id"
                        class="size-4 shrink-0 text-primary"
                        aria-hidden="true"
                      />
                    </div>
                  </template>
                </DropdownMenu>

                <button
                  type="button"
                  class="inline-flex size-10 min-h-10 min-w-10 items-center justify-center rounded-lg text-muted-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
                  :aria-label="t('chat.sidebar.newConversation')"
                  :title="t('chat.sidebar.newConversation')"
                  @click="handleNewConversation"
                >
                  <SquarePen class="size-4" aria-hidden="true" />
                </button>

                <Link
                  href="/chat"
                  class="inline-flex size-10 min-h-10 min-w-10 items-center justify-center rounded-lg text-muted-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
                  :aria-label="t('chat.widget.openFullScreen')"
                  :title="t('chat.widget.openFullScreen')"
                  @click="open = false"
                >
                  <Maximize2 class="size-4" aria-hidden="true" />
                </Link>

                <DialogClose
                  class="inline-flex size-10 min-h-10 min-w-10 items-center justify-center rounded-lg text-muted-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
                  :aria-label="t('chat.widget.close')"
                  :title="t('chat.widget.close')"
                >
                  <X class="size-4" aria-hidden="true" />
                </DialogClose>
              </div>
            </div>

            <div
              role="group"
              :aria-label="t('chat.modes.label')"
              class="mt-2 flex items-center gap-0.5 rounded-lg border border-border/80 bg-surface-subtle p-0.5"
            >
              <button
                type="button"
                :aria-pressed="chat.activeMode.value === 'assistant'"
                :disabled="chat.isStreaming.value"
                :class="modeButtonClass(chat.activeMode.value === 'assistant')"
                @click="handleModeChange('assistant')"
              >
                <Sparkles class="size-3.5 shrink-0" aria-hidden="true" />
                <span>{{ t('chat.modes.assistantShort') }}</span>
              </button>
              <button
                type="button"
                :aria-pressed="chat.activeMode.value === 'support'"
                :disabled="chat.isStreaming.value"
                :class="modeButtonClass(chat.activeMode.value === 'support')"
                @click="handleModeChange('support')"
              >
                <LifeBuoy class="size-3.5 shrink-0" aria-hidden="true" />
                <span>{{ t('chat.modes.supportShort') }}</span>
              </button>
            </div>
          </header>

          <div class="flex min-h-0 min-w-0 flex-1 flex-col bg-background">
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
              compact
              @select-suggestion="handleSend"
              @feedback="handleFeedback"
              @retry="chat.retryLastMessage"
              @dismiss-error="chat.clearError"
            />
          </div>

          <div class="border-t border-border bg-card p-2.5">
            <ChatComposer
              ref="composerRef"
              v-model="draft"
              :mode="chat.activeMode.value"
              :is-streaming="chat.isStreaming.value"
              compact
              @send="handleSend"
              @stop="chat.stopStreaming"
            />
          </div>
        </DialogContent>
      </DialogPortal>
    </DialogRoot>
  </template>
</template>
