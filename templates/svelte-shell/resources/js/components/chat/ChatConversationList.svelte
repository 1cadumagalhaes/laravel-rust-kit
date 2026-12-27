<script lang="ts">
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
  } from '@lucide/svelte';
  import { tick, untrack } from 'svelte';
  import {
    Badge,
    Button,
    Dialog,
    DropdownMenu,
    Input,
    type DropdownMenuAction,
  } from '@/components/ui';
  import { useChatI18n } from '@/lib/i18n-chat';
  import { cn } from '@/lib/utils';
  import type { ChatConversationDto } from '@/types/chat';
  import { stripMarkdownPreview } from './markdown';

  interface Props {
    conversations: ChatConversationDto[];
    activeConversationId?: string | null;
    loading?: boolean;
    busyConversationId?: string | null;
    onSelect?: (id: string) => void;
    onCreate?: () => void;
    onRename?: (payload: { id: string; title: string }) => void;
    onTogglePin?: (id: string) => void;
    onDelete?: (id: string) => void;
  }

  let {
    conversations,
    activeConversationId = null,
    loading = false,
    busyConversationId = null,
    onSelect = undefined,
    onCreate = undefined,
    onRename = undefined,
    onTogglePin = undefined,
    onDelete = undefined,
  }: Props = $props();

  const { t } = useChatI18n();

  const searchId = $props.id();
  const renameInputId = `${searchId}-rename`;
  let searchQuery = $state('');
  let editingId = $state<string | null>(null);
  let editingTitle = $state('');
  let searchWrapperEl = $state<HTMLDivElement | null>(null);
  let renameWrapperEl = $state<HTMLDivElement | null>(null);

  let deleteDialogOpen = $state(false);
  let deleteTargetId = $state<string | null>(null);

  const deleteTarget = $derived<ChatConversationDto | null>(
    deleteTargetId === null
      ? null
      : (conversations.find((conv) => conv.id === deleteTargetId) ?? null),
  );

  const normalizedQuery = $derived(searchQuery.trim().toLowerCase());

  const filteredConversations = $derived.by(() => {
    const query = normalizedQuery;
    if (!query) {
      return conversations;
    }
    return conversations.filter((conv) => {
      const title = conv.title.toLowerCase();
      const preview = conversationPreview(conv).toLowerCase();
      return title.includes(query) || preview.includes(query);
    });
  });

  const pinnedConversations = $derived(filteredConversations.filter((conv) => conv.pinned));
  const recentConversations = $derived(filteredConversations.filter((conv) => !conv.pinned));

  const sections = $derived(
    [
      {
        key: 'pinned',
        label: t('chat.sidebar.pinned'),
        items: pinnedConversations,
      },
      {
        key: 'recent',
        label: t('chat.sidebar.recent'),
        items: recentConversations,
      },
    ].filter((section) => section.items.length > 0),
  );

  const deleteTargetTitle = $derived.by(() => {
    const target = deleteTarget;
    if (!target) {
      return '';
    }
    return target.title.trim() || t('chat.sidebar.untitled');
  });

  function conversationTitle(conv: ChatConversationDto): string {
    return conv.title.trim() || t('chat.sidebar.untitled');
  }

  function conversationPreview(conv: ChatConversationDto): string {
    return stripMarkdownPreview(conv.lastMessagePreview ?? '');
  }

  function isActive(id: string): boolean {
    return activeConversationId === id;
  }

  function isBusy(id: string): boolean {
    return busyConversationId === id;
  }

  function resetSearch(): void {
    searchQuery = '';
    void tick().then(() => searchWrapperEl?.querySelector('input')?.focus());
  }

  function handleSelect(id: string): void {
    if (!isBusy(id)) {
      onSelect?.(id);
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
    editingId = conv.id;
    editingTitle = conv.title;
    void tick().then(() => {
      const input = renameWrapperEl?.querySelector('input');
      input?.focus();
      input?.select();
    });
  }

  function cancelRename(): void {
    editingId = null;
    editingTitle = '';
  }

  function submitRename(conv: ChatConversationDto): void {
    if (isBusy(conv.id)) {
      return;
    }
    const trimmed = editingTitle.trim();
    if (!trimmed) {
      renameWrapperEl?.querySelector('input')?.focus();
      return;
    }
    cancelRename();
    if (trimmed !== conv.title.trim()) {
      onRename?.({ id: conv.id, title: trimmed });
    }
  }

  function handleRenameKeydown(event: KeyboardEvent): void {
    if (event.key === 'Escape') {
      event.preventDefault();
      event.stopPropagation();
      cancelRename();
    }
  }

  function openDeleteDialog(conv: ChatConversationDto): void {
    deleteTargetId = conv.id;
    deleteDialogOpen = true;
  }

  function closeDeleteDialog(): void {
    deleteDialogOpen = false;
    deleteTargetId = null;
  }

  function confirmDelete(): void {
    const target = deleteTarget;
    if (!target || isBusy(target.id)) {
      return;
    }
    closeDeleteDialog();
    onDelete?.(target.id);
  }

  function handleMenuSelect(conv: ChatConversationDto, actionId: string): void {
    if (isBusy(conv.id)) {
      return;
    }
    if (actionId === 'pin') {
      onTogglePin?.(conv.id);
    } else if (actionId === 'rename') {
      startRename(conv);
    } else if (actionId === 'delete') {
      openDeleteDialog(conv);
    }
  }

  $effect(() => {
    const list = conversations;
    untrack(() => {
      if (editingId !== null && !list.some((conv) => conv.id === editingId)) {
        cancelRename();
      }
      if (deleteTargetId !== null && !list.some((conv) => conv.id === deleteTargetId)) {
        closeDeleteDialog();
      }
    });
  });

  $effect(() => {
    if (!deleteDialogOpen && deleteTargetId !== null) {
      deleteTargetId = null;
    }
  });
</script>

<aside
  class="flex min-h-0 min-w-0 flex-1 flex-col bg-transparent text-foreground"
  aria-label={t('chat.sidebar.title')}
>
  <div class="flex shrink-0 items-center justify-between gap-2 border-b border-border px-3 py-3">
    <h2 class="min-w-0 truncate text-sm font-semibold tracking-tight text-foreground">
      {t('chat.sidebar.title')}
    </h2>
    <Button type="button" size="sm" class="min-h-10 shrink-0" onclick={() => onCreate?.()}>
      <Plus class="size-4" aria-hidden="true" />
      <span>{t('chat.sidebar.newConversation')}</span>
    </Button>
  </div>

  <div class="shrink-0 border-b border-border/80 p-3">
    <label for={searchId} class="sr-only">
      {t('chat.sidebar.searchLabel')}
    </label>
    <div bind:this={searchWrapperEl} class="relative flex min-w-0 items-center">
      <Search
        class="pointer-events-none absolute start-3 size-4 text-muted-foreground"
        aria-hidden="true"
      />
      <Input
        id={searchId}
        bind:value={searchQuery}
        type="text"
        placeholder={t('chat.sidebar.searchPlaceholder')}
        class="ps-9 pe-10"
      />
      {#if searchQuery.length > 0}
        <button
          type="button"
          class="absolute end-0 inline-flex min-h-10 min-w-10 items-center justify-center rounded-md text-muted-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-card"
          aria-label={t('chat.sidebar.clearSearch')}
          onclick={resetSearch}
        >
          <X class="size-4" aria-hidden="true" />
        </button>
      {/if}
    </div>
  </div>

  <div class="min-h-0 flex-1 overflow-y-auto overscroll-contain p-2">
    {#if loading && conversations.length === 0}
      <div
        role="status"
        aria-live="polite"
        class="flex items-center justify-center gap-2 px-3 py-8 text-sm text-muted-foreground"
      >
        <Loader2 class="size-4 animate-spin motion-reduce:animate-none" aria-hidden="true" />
        <span>{t('chat.sidebar.loading')}</span>
      </div>
    {:else if conversations.length === 0}
      <div class="flex flex-col items-center gap-1.5 px-4 py-8 text-center">
        <p class="text-sm font-medium text-foreground">
          {t('chat.sidebar.empty')}
        </p>
        <p class="text-xs leading-relaxed text-muted-foreground">
          {t('chat.sidebar.emptyHint')}
        </p>
      </div>
    {:else if filteredConversations.length === 0}
      <div class="flex flex-col items-center gap-3 px-4 py-8 text-center">
        <p class="text-sm text-muted-foreground">
          {t('chat.sidebar.noMatches')}
        </p>
        <Button type="button" variant="outline" size="sm" class="min-h-10" onclick={resetSearch}>
          {t('chat.sidebar.resetSearch')}
        </Button>
      </div>
    {:else}
      <div class="space-y-4">
        {#each sections as section (section.key)}
          <section class="space-y-1">
            <h3 class="px-2 pt-1 text-[11px] font-semibold uppercase tracking-wider text-muted-foreground">
              {section.label}
            </h3>

            <ul class="space-y-1">
              {#each section.items as conv (conv.id)}
                <li
                  class={cn(
                    'flex min-w-0 items-start gap-0.5 rounded-lg border transition-colors',
                    isActive(conv.id)
                      ? 'border-primary/30 bg-primary/10'
                      : 'border-transparent hover:bg-accent/70',
                  )}
                >
                  {#if editingId === conv.id}
                    <form
                      class="flex min-w-0 flex-1 flex-col gap-2 p-2"
                      onsubmit={(event) => {
                        event.preventDefault();
                        submitRename(conv);
                      }}
                    >
                      <label for={renameInputId} class="sr-only">
                        {t('chat.sidebar.renameLabel')}
                      </label>
                      <div bind:this={renameWrapperEl} class="min-w-0">
                        <Input
                          id={renameInputId}
                          bind:value={editingTitle}
                          type="text"
                          disabled={isBusy(conv.id)}
                          class="min-w-0"
                          onkeydown={handleRenameKeydown}
                        />
                      </div>
                      <div class="flex flex-wrap items-center justify-end gap-1.5">
                        <Button
                          type="button"
                          variant="ghost"
                          size="sm"
                          class="min-h-10"
                          onclick={cancelRename}
                        >
                          {t('chat.sidebar.cancelRename')}
                        </Button>
                        <Button
                          type="submit"
                          size="sm"
                          class="min-h-10"
                          disabled={isBusy(conv.id) || editingTitle.trim().length === 0}
                        >
                          {t('chat.sidebar.saveRename')}
                        </Button>
                      </div>
                    </form>
                  {:else}
                    <button
                      type="button"
                      disabled={isBusy(conv.id)}
                      aria-current={isActive(conv.id) ? 'true' : undefined}
                      class="flex min-h-10 min-w-0 flex-1 flex-col items-start gap-1 rounded-lg p-2.5 text-start transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-inset disabled:pointer-events-none disabled:opacity-60"
                      onclick={() => handleSelect(conv.id)}
                    >
                      <div class="flex w-full min-w-0 items-center gap-1.5">
                        {#if conv.pinned}
                          <Pin class="size-3.5 shrink-0 text-primary" aria-hidden="true" />
                        {/if}
                        <span class="min-w-0 flex-1 truncate text-sm font-medium text-foreground">
                          {conversationTitle(conv)}
                        </span>
                      </div>

                      {#if conversationPreview(conv)}
                        <p class="w-full truncate text-xs text-muted-foreground">
                          {conversationPreview(conv)}
                        </p>
                      {/if}

                      <div class="flex w-full min-w-0 flex-wrap items-center gap-x-2 gap-y-1 pt-0.5">
                        <Badge variant="secondary" class="shrink-0 font-medium">
                          {#if conv.mode === 'support'}
                            <LifeBuoy class="size-3" aria-hidden="true" />
                          {:else}
                            <Sparkles class="size-3" aria-hidden="true" />
                          {/if}
                          <span>
                            {conv.mode === 'support'
                              ? t('chat.modes.supportShort')
                              : t('chat.modes.assistantShort')}
                          </span>
                        </Badge>
                        <span class="text-[11px] text-muted-foreground tabular-nums">
                          {conv.messageCount === 1
                            ? t('chat.sidebar.messageCountOne', { count: conv.messageCount })
                            : t('chat.sidebar.messageCount', { count: conv.messageCount })}
                        </span>
                      </div>
                    </button>

                    <DropdownMenu
                      items={menuItemsFor(conv)}
                      align="end"
                      onSelect={(actionId) => handleMenuSelect(conv, actionId)}
                    >
                      {#snippet trigger({ props: triggerProps })}
                        <button
                          {...triggerProps}
                          type="button"
                          class="m-1 inline-flex size-10 min-h-10 min-w-10 shrink-0 items-center justify-center rounded-md text-muted-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background disabled:pointer-events-none disabled:opacity-50"
                          disabled={isBusy(conv.id)}
                          aria-label={t('chat.sidebar.actionsLabel')}
                        >
                          {#if isBusy(conv.id)}
                            <Loader2
                              class="size-4 animate-spin motion-reduce:animate-none"
                              aria-hidden="true"
                            />
                          {:else}
                            <MoreHorizontal class="size-4" aria-hidden="true" />
                          {/if}
                        </button>
                      {/snippet}

                      {#snippet item(action)}
                        {#if action.id === 'pin' && conv.pinned}
                          <PinOff class="size-4 shrink-0" aria-hidden="true" />
                        {:else if action.id === 'pin'}
                          <Pin class="size-4 shrink-0" aria-hidden="true" />
                        {:else if action.id === 'rename'}
                          <Pencil class="size-4 shrink-0" aria-hidden="true" />
                        {:else if action.id === 'delete'}
                          <Trash2 class="size-4 shrink-0" aria-hidden="true" />
                        {/if}
                        <span class="truncate font-medium">{action.label}</span>
                      {/snippet}
                    </DropdownMenu>
                  {/if}
                </li>
              {/each}
            </ul>
          </section>
        {/each}
      </div>
    {/if}
  </div>

  <Dialog
    bind:open={deleteDialogOpen}
    title={t('chat.sidebar.deleteTitle')}
    description={t('chat.sidebar.deleteDescription', { title: deleteTargetTitle })}
    closeLabel={t('chat.sidebar.cancelDelete')}
  >
    {#snippet footer()}
      <Button type="button" variant="outline" class="min-h-10" onclick={closeDeleteDialog}>
        {t('chat.sidebar.cancelDelete')}
      </Button>
      <Button
        type="button"
        variant="destructive"
        class="min-h-10"
        disabled={deleteTarget !== null && isBusy(deleteTarget.id)}
        onclick={confirmDelete}
      >
        {t('chat.sidebar.confirmDelete')}
      </Button>
    {/snippet}
  </Dialog>
</aside>
