<script setup lang="ts">
import { computed, nextTick, ref, useId, watch, type ComponentPublicInstance } from 'vue';
import {
  LifeBuoy,
  Loader2,
  MoreHorizontal,
  Pencil,
  Pin,
  PinOff,
  Plus,
  Search,
  Sparkles,
  Trash2,
  X,
} from 'lucide-vue-next';
import { stripMarkdownPreview } from './markdown';
import { Badge, Button, Dialog, DropdownMenu, Input, type DropdownMenuAction } from '@/components/ui';
import { useChatI18n } from '@/lib/i18n-chat';
import { cn } from '@/lib/utils';
import type { ChatConversationDto } from '@/types/chat';

const props = withDefaults(
  defineProps<{
    conversations: ChatConversationDto[];
    activeConversationId?: string | null;
    loading?: boolean;
    busyConversationId?: string | null;
  }>(),
  {
    activeConversationId: null,
    loading: false,
    busyConversationId: null,
  },
);

const emit = defineEmits<{
  (event: 'select', id: string): void;
  (event: 'create'): void;
  (event: 'rename', payload: { id: string; title: string }): void;
  (event: 'toggle-pin', id: string): void;
  (event: 'delete', id: string): void;
}>();

const { t } = useChatI18n();

const searchId = useId();
const renameInputId = useId();
const searchQuery = ref('');
const editingId = ref<string | null>(null);
const editingTitle = ref('');
const searchWrapperEl = ref<HTMLElement | null>(null);
const renameInputEl = ref<HTMLInputElement | null>(null);

const deleteDialogOpen = ref(false);
const deleteTargetId = ref<string | null>(null);

const deleteTarget = computed<ChatConversationDto | null>(() =>
  deleteTargetId.value === null
    ? null
    : (props.conversations.find((c) => c.id === deleteTargetId.value) ?? null),
);

const normalizedQuery = computed(() => searchQuery.value.trim().toLowerCase());

const filteredConversations = computed(() => {
  const query = normalizedQuery.value;
  if (!query) {
    return props.conversations;
  }
  return props.conversations.filter((conv) => {
    const title = conv.title.toLowerCase();
    const preview = conversationPreview(conv).toLowerCase();
    return title.includes(query) || preview.includes(query);
  });
});

const pinnedConversations = computed(() =>
  filteredConversations.value.filter((conv) => conv.pinned),
);

const recentConversations = computed(() =>
  filteredConversations.value.filter((conv) => !conv.pinned),
);

const sections = computed(() =>
  [
    {
      key: 'pinned',
      label: t('chat.sidebar.pinned'),
      items: pinnedConversations.value,
    },
    {
      key: 'recent',
      label: t('chat.sidebar.recent'),
      items: recentConversations.value,
    },
  ].filter((section) => section.items.length > 0),
);

const deleteTargetTitle = computed(() => {
  const target = deleteTarget.value;
  if (!target) {
    return '';
  }
  return target.title.trim() || t('chat.sidebar.untitled');
});

function setRenameInputRef(instance: Element | ComponentPublicInstance | null): void {
  if (instance instanceof HTMLInputElement) {
    renameInputEl.value = instance;
    return;
  }
  if (instance && '$el' in instance && instance.$el instanceof HTMLInputElement) {
    renameInputEl.value = instance.$el;
    return;
  }
  renameInputEl.value = null;
}

function conversationTitle(conv: ChatConversationDto): string {
  return conv.title.trim() || t('chat.sidebar.untitled');
}

function conversationPreview(conv: ChatConversationDto): string {
  return stripMarkdownPreview(conv.lastMessagePreview ?? '');
}

function isActive(id: string): boolean {
  return props.activeConversationId === id;
}

function isBusy(id: string): boolean {
  return props.busyConversationId === id;
}

function resetSearch(): void {
  searchQuery.value = '';
  void nextTick(() => searchWrapperEl.value?.querySelector('input')?.focus());
}

function handleSelect(id: string): void {
  if (!isBusy(id)) {
    emit('select', id);
  }
}

function menuItemsFor(conv: ChatConversationDto): DropdownMenuAction[] {
  const disabled = isBusy(conv.id);
  return [
    {
      id: 'pin',
      label: conv.pinned ? t('chat.sidebar.unpin') : t('chat.sidebar.pin'),
      disabled,
    },
    {
      id: 'rename',
      label: t('chat.sidebar.rename'),
      disabled,
    },
    {
      id: 'delete',
      label: t('chat.sidebar.delete'),
      destructive: true,
      separatorBefore: true,
      disabled,
    },
  ];
}

function startRename(conv: ChatConversationDto): void {
  editingId.value = conv.id;
  editingTitle.value = conv.title;
  nextTick(() => {
    renameInputEl.value?.focus();
    renameInputEl.value?.select();
  });
}

function cancelRename(): void {
  editingId.value = null;
  editingTitle.value = '';
}

function submitRename(conv: ChatConversationDto): void {
  if (isBusy(conv.id)) {
    return;
  }
  const trimmed = editingTitle.value.trim();
  if (!trimmed) {
    renameInputEl.value?.focus();
    return;
  }
  cancelRename();
  if (trimmed !== conv.title.trim()) {
    emit('rename', { id: conv.id, title: trimmed });
  }
}

function openDeleteDialog(conv: ChatConversationDto): void {
  deleteTargetId.value = conv.id;
  deleteDialogOpen.value = true;
}

function closeDeleteDialog(): void {
  deleteDialogOpen.value = false;
  deleteTargetId.value = null;
}

function confirmDelete(): void {
  const target = deleteTarget.value;
  if (!target || isBusy(target.id)) {
    return;
  }
  closeDeleteDialog();
  emit('delete', target.id);
}

function handleMenuSelect(conv: ChatConversationDto, actionId: string): void {
  if (isBusy(conv.id)) {
    return;
  }
  if (actionId === 'pin') {
    emit('toggle-pin', conv.id);
  } else if (actionId === 'rename') {
    startRename(conv);
  } else if (actionId === 'delete') {
    openDeleteDialog(conv);
  }
}

watch(
  () => props.conversations,
  (list) => {
    if (editingId.value && !list.some((conv) => conv.id === editingId.value)) {
      cancelRename();
    }
    if (deleteTargetId.value !== null && deleteTarget.value === null) {
      closeDeleteDialog();
    }
  },
);

watch(deleteDialogOpen, (isOpen) => {
  if (!isOpen) {
    deleteTargetId.value = null;
  }
});
</script>

<template>
  <aside
    class="flex min-h-0 min-w-0 flex-1 flex-col bg-sidebar text-sidebar-foreground"
    :aria-label="t('chat.sidebar.title')"
  >
    <!-- Header -->
    <div class="flex shrink-0 items-center justify-between gap-2 border-b border-sidebar-border px-3 py-3">
      <h2 class="min-w-0 truncate text-sm font-semibold tracking-tight text-sidebar-foreground">
        {{ t('chat.sidebar.title') }}
      </h2>
      <Button
        type="button"
        size="sm"
        class="min-h-10 shrink-0"
        @click="emit('create')"
      >
        <Plus class="size-4" aria-hidden="true" />
        <span>{{ t('chat.sidebar.newConversation') }}</span>
      </Button>
    </div>

    <!-- Search -->
    <div class="shrink-0 border-b border-sidebar-border/80 p-3">
      <label :for="searchId" class="sr-only">
        {{ t('chat.sidebar.searchLabel') }}
      </label>
      <div ref="searchWrapperEl" class="relative flex min-w-0 items-center">
        <Search
          class="pointer-events-none absolute start-3 size-4 text-muted-foreground"
          aria-hidden="true"
        />
        <Input
          :id="searchId"
          v-model="searchQuery"
          type="text"
          :placeholder="t('chat.sidebar.searchPlaceholder')"
          class="ps-9 pe-10"
        />
        <button
          v-if="searchQuery.length > 0"
          type="button"
          class="absolute end-0 inline-flex min-h-10 min-w-10 items-center justify-center rounded-md text-muted-foreground transition-colors hover:bg-sidebar-accent hover:text-sidebar-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-sidebar"
          :aria-label="t('chat.sidebar.clearSearch')"
          @click="resetSearch"
        >
          <X class="size-4" aria-hidden="true" />
        </button>
      </div>
    </div>

    <!-- List area -->
    <div class="min-h-0 flex-1 overflow-y-auto overscroll-contain p-2">
      <!-- Loading -->
      <div
        v-if="props.loading && props.conversations.length === 0"
        role="status"
        aria-live="polite"
        class="flex items-center justify-center gap-2 px-3 py-8 text-sm text-muted-foreground"
      >
        <Loader2 class="size-4 animate-spin motion-reduce:animate-none" aria-hidden="true" />
        <span>{{ t('chat.sidebar.loading') }}</span>
      </div>

      <!-- Empty -->
      <div
        v-else-if="props.conversations.length === 0"
        class="flex flex-col items-center gap-1.5 px-4 py-8 text-center"
      >
        <p class="text-sm font-medium text-sidebar-foreground">
          {{ t('chat.sidebar.empty') }}
        </p>
        <p class="text-xs leading-relaxed text-muted-foreground">
          {{ t('chat.sidebar.emptyHint') }}
        </p>
      </div>

      <!-- No search matches -->
      <div
        v-else-if="filteredConversations.length === 0"
        class="flex flex-col items-center gap-3 px-4 py-8 text-center"
      >
        <p class="text-sm text-muted-foreground">
          {{ t('chat.sidebar.noMatches') }}
        </p>
        <Button
          type="button"
          variant="outline"
          size="sm"
          class="min-h-10"
          @click="resetSearch"
        >
          {{ t('chat.sidebar.resetSearch') }}
        </Button>
      </div>

      <!-- Sections -->
      <div v-else class="space-y-4">
        <section
          v-for="section in sections"
          :key="section.key"
          class="space-y-1"
        >
          <h3 class="px-2 pt-1 text-[11px] font-semibold uppercase tracking-wider text-muted-foreground">
            {{ section.label }}
          </h3>

          <ul class="space-y-1">
            <li
              v-for="conv in section.items"
              :key="conv.id"
              :class="
                cn(
                  'flex min-w-0 items-start gap-0.5 rounded-lg border transition-colors',
                  isActive(conv.id)
                    ? 'border-primary/30 bg-primary/10'
                    : 'border-transparent hover:bg-sidebar-accent/70',
                )
              "
            >
              <!-- Inline rename form -->
              <form
                v-if="editingId === conv.id"
                class="flex min-w-0 flex-1 flex-col gap-2 p-2"
                @submit.prevent="submitRename(conv)"
                @keydown.escape.stop="cancelRename"
              >
                <label :for="renameInputId" class="sr-only">
                  {{ t('chat.sidebar.renameLabel') }}
                </label>
                <Input
                  :id="renameInputId"
                  :ref="setRenameInputRef"
                  v-model="editingTitle"
                  type="text"
                  :disabled="isBusy(conv.id)"
                  class="min-w-0"
                  @keydown.escape.prevent.stop="cancelRename"
                />
                <div class="flex flex-wrap items-center justify-end gap-1.5">
                  <Button
                    type="button"
                    variant="ghost"
                    size="sm"
                    class="min-h-10"
                    @click="cancelRename"
                  >
                    {{ t('chat.sidebar.cancelRename') }}
                  </Button>
                  <Button
                    type="submit"
                    size="sm"
                    class="min-h-10"
                    :disabled="isBusy(conv.id) || editingTitle.trim().length === 0"
                  >
                    {{ t('chat.sidebar.saveRename') }}
                  </Button>
                </div>
              </form>

              <!-- Standard conversation row (button + sibling menu trigger) -->
              <template v-else>
                <button
                  type="button"
                  :disabled="isBusy(conv.id)"
                  :aria-current="isActive(conv.id) ? 'true' : undefined"
                  class="flex min-h-10 min-w-0 flex-1 flex-col items-start gap-1 rounded-lg p-2.5 text-start transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-inset disabled:pointer-events-none disabled:opacity-60"
                  @click="handleSelect(conv.id)"
                >
                  <div class="flex w-full min-w-0 items-center gap-1.5">
                    <Pin
                      v-if="conv.pinned"
                      class="size-3.5 shrink-0 text-primary"
                      aria-hidden="true"
                    />
                    <span class="min-w-0 flex-1 truncate text-sm font-medium text-sidebar-foreground">
                      {{ conversationTitle(conv) }}
                    </span>
                  </div>

                  <p
                    v-if="conversationPreview(conv)"
                    class="w-full truncate text-xs text-muted-foreground"
                  >
                    {{ conversationPreview(conv) }}
                  </p>

                  <div class="flex w-full min-w-0 flex-wrap items-center gap-x-2 gap-y-1 pt-0.5">
                    <Badge variant="secondary" class="shrink-0 font-medium">
                      <LifeBuoy v-if="conv.mode === 'support'" class="size-3" aria-hidden="true" />
                      <Sparkles v-else class="size-3" aria-hidden="true" />
                      <span>
                        {{
                          conv.mode === 'support'
                            ? t('chat.modes.supportShort')
                            : t('chat.modes.assistantShort')
                        }}
                      </span>
                    </Badge>
                    <span class="text-[11px] text-muted-foreground tabular-nums">
                      {{
                        conv.messageCount === 1
                          ? t('chat.sidebar.messageCountOne', { count: conv.messageCount })
                          : t('chat.sidebar.messageCount', { count: conv.messageCount })
                      }}
                    </span>
                  </div>
                </button>

                <DropdownMenu
                  :items="menuItemsFor(conv)"
                  align="end"
                  @select="handleMenuSelect(conv, $event)"
                >
                  <template #trigger>
                    <Button
                      type="button"
                      variant="ghost"
                      size="icon"
                      class="m-1 min-h-10 min-w-10 shrink-0 text-muted-foreground"
                      :disabled="isBusy(conv.id)"
                      :aria-label="t('chat.sidebar.actionsLabel')"
                    >
                      <Loader2
                        v-if="isBusy(conv.id)"
                        class="size-4 animate-spin motion-reduce:animate-none"
                        aria-hidden="true"
                      />
                      <MoreHorizontal v-else class="size-4" aria-hidden="true" />
                    </Button>
                  </template>

                  <template #item="{ item }">
                    <PinOff
                      v-if="item.id === 'pin' && conv.pinned"
                      class="size-4 shrink-0"
                      aria-hidden="true"
                    />
                    <Pin
                      v-else-if="item.id === 'pin'"
                      class="size-4 shrink-0"
                      aria-hidden="true"
                    />
                    <Pencil
                      v-else-if="item.id === 'rename'"
                      class="size-4 shrink-0"
                      aria-hidden="true"
                    />
                    <Trash2
                      v-else-if="item.id === 'delete'"
                      class="size-4 shrink-0"
                      aria-hidden="true"
                    />
                    <span class="truncate font-medium">{{ item.label }}</span>
                  </template>
                </DropdownMenu>
              </template>
            </li>
          </ul>
        </section>
      </div>
    </div>

    <!-- Delete confirmation dialog -->
    <Dialog
      v-model:open="deleteDialogOpen"
      :title="t('chat.sidebar.deleteTitle')"
      :description="t('chat.sidebar.deleteDescription', { title: deleteTargetTitle })"
      :close-label="t('chat.sidebar.cancelDelete')"
    >
      <template #footer>
        <Button
          type="button"
          variant="outline"
          class="min-h-10"
          @click="closeDeleteDialog"
        >
          {{ t('chat.sidebar.cancelDelete') }}
        </Button>
        <Button
          type="button"
          variant="destructive"
          class="min-h-10"
          :disabled="deleteTarget !== null && isBusy(deleteTarget.id)"
          @click="confirmDelete"
        >
          {{ t('chat.sidebar.confirmDelete') }}
        </Button>
      </template>
    </Dialog>
  </aside>
</template>
