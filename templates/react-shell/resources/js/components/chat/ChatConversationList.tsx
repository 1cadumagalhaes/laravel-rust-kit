import { useEffect, useId, useMemo, useRef, useState } from 'react';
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
} from 'lucide-react';
import { Badge, Button, Dialog, DropdownMenu, Input } from '@/components/ui';
import type { DropdownMenuAction } from '@/components/ui';
import { useChatI18n } from '@/lib/i18n-chat';
import { cn } from '@/lib/utils';
import type { ChatConversationDto } from '@/types/chat';
import { stripMarkdownPreview } from './markdown';

export interface ChatRenamePayload {
  id: string;
  title: string;
}

export interface ChatConversationListProps {
  conversations: ChatConversationDto[];
  activeConversationId?: string | null;
  loading?: boolean;
  busyConversationId?: string | null;
  onSelect: (id: string) => void;
  onCreate: () => void;
  onRename: (payload: ChatRenamePayload) => void;
  onTogglePin: (id: string) => void;
  onDelete: (id: string) => void;
}

function conversationPreview(conversation: ChatConversationDto): string {
  return stripMarkdownPreview(conversation.lastMessagePreview ?? '');
}

/**
 * Conversation rail: searchable Pinned/Recent groups, plain-text previews,
 * inline rename with busy/Escape guards, pin/delete actions and confirmation.
 */
export function ChatConversationList({
  conversations,
  activeConversationId = null,
  loading = false,
  busyConversationId = null,
  onSelect,
  onCreate,
  onRename,
  onTogglePin,
  onDelete,
}: ChatConversationListProps) {
  const { t } = useChatI18n();

  const searchId = useId();
  const renameInputId = useId();

  const [searchQuery, setSearchQuery] = useState('');
  const [editingId, setEditingId] = useState<string | null>(null);
  const [editingTitle, setEditingTitle] = useState('');
  const [deleteDialogOpen, setDeleteDialogOpen] = useState(false);
  const [deleteTargetId, setDeleteTargetId] = useState<string | null>(null);

  const searchInputRef = useRef<HTMLInputElement | null>(null);
  const renameInputRef = useRef<HTMLInputElement | null>(null);

  const normalizedQuery = searchQuery.trim().toLowerCase();

  const filteredConversations = useMemo(() => {
    if (normalizedQuery === '') {
      return conversations;
    }
    return conversations.filter((conversation) => {
      const title = conversation.title.toLowerCase();
      const preview = conversationPreview(conversation).toLowerCase();
      return title.includes(normalizedQuery) || preview.includes(normalizedQuery);
    });
  }, [conversations, normalizedQuery]);

  const sections = useMemo(
    () =>
      [
        {
          key: 'pinned',
          label: t('chat.sidebar.pinned'),
          items: filteredConversations.filter((conversation) => conversation.pinned),
        },
        {
          key: 'recent',
          label: t('chat.sidebar.recent'),
          items: filteredConversations.filter((conversation) => !conversation.pinned),
        },
      ].filter((section) => section.items.length > 0),
    [filteredConversations, t],
  );

  const deleteTarget =
    deleteTargetId === null
      ? null
      : (conversations.find((conversation) => conversation.id === deleteTargetId) ?? null);

  const deleteTargetTitle =
    deleteTarget === null ? '' : deleteTarget.title.trim() || t('chat.sidebar.untitled');

  useEffect(() => {
    if (editingId !== null && !conversations.some((conversation) => conversation.id === editingId)) {
      setEditingId(null);
      setEditingTitle('');
    }
    if (deleteTargetId !== null && deleteTarget === null) {
      setDeleteDialogOpen(false);
      setDeleteTargetId(null);
    }
  }, [conversations, deleteTargetId, deleteTarget, editingId]);

  useEffect(() => {
    if (editingId === null) {
      return;
    }
    const input = renameInputRef.current;
    if (input === null) {
      return;
    }
    input.focus();
    input.select();
  }, [editingId]);

  function isBusy(id: string): boolean {
    return busyConversationId === id;
  }

  function conversationTitle(conversation: ChatConversationDto): string {
    return conversation.title.trim() || t('chat.sidebar.untitled');
  }

  function resetSearch(): void {
    setSearchQuery('');
    searchInputRef.current?.focus();
  }

  function startRename(conversation: ChatConversationDto): void {
    setEditingId(conversation.id);
    setEditingTitle(conversation.title);
  }

  function cancelRename(): void {
    setEditingId(null);
    setEditingTitle('');
  }

  function submitRename(conversation: ChatConversationDto): void {
    if (isBusy(conversation.id)) {
      return;
    }
    const trimmed = editingTitle.trim();
    if (trimmed === '') {
      renameInputRef.current?.focus();
      return;
    }
    cancelRename();
    if (trimmed !== conversation.title.trim()) {
      onRename({ id: conversation.id, title: trimmed });
    }
  }

  function closeDeleteDialog(): void {
    setDeleteDialogOpen(false);
    setDeleteTargetId(null);
  }

  function confirmDelete(): void {
    if (deleteTarget === null || isBusy(deleteTarget.id)) {
      return;
    }
    const targetId = deleteTarget.id;
    closeDeleteDialog();
    onDelete(targetId);
  }

  function menuItemsFor(conversation: ChatConversationDto): DropdownMenuAction[] {
    const disabled = isBusy(conversation.id);
    return [
      {
        id: 'pin',
        label: conversation.pinned ? t('chat.sidebar.unpin') : t('chat.sidebar.pin'),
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

  function handleMenuSelect(conversation: ChatConversationDto, actionId: string): void {
    if (isBusy(conversation.id)) {
      return;
    }
    if (actionId === 'pin') {
      onTogglePin(conversation.id);
      return;
    }
    if (actionId === 'rename') {
      startRename(conversation);
      return;
    }
    if (actionId === 'delete') {
      setDeleteTargetId(conversation.id);
      setDeleteDialogOpen(true);
    }
  }

  return (
    <aside
      className="flex min-h-0 min-w-0 flex-1 flex-col bg-transparent text-foreground"
      aria-label={t('chat.sidebar.title')}
    >
      <div className="flex shrink-0 items-center justify-between gap-2 border-b border-border px-3 py-3">
        <h2 className="min-w-0 truncate text-sm font-semibold tracking-tight text-foreground">
          {t('chat.sidebar.title')}
        </h2>
        <Button type="button" size="sm" className="min-h-10 shrink-0" onClick={onCreate}>
          <Plus className="size-4" aria-hidden="true" />
          <span>{t('chat.sidebar.newConversation')}</span>
        </Button>
      </div>

      <div className="shrink-0 border-b border-border/80 p-3">
        <label htmlFor={searchId} className="sr-only">
          {t('chat.sidebar.searchLabel')}
        </label>
        <div className="relative flex min-w-0 items-center">
          <Search
            className="pointer-events-none absolute start-3 size-4 text-muted-foreground"
            aria-hidden="true"
          />
          <Input
            id={searchId}
            ref={searchInputRef}
            type="text"
            value={searchQuery}
            placeholder={t('chat.sidebar.searchPlaceholder')}
            className="ps-9 pe-10"
            onChange={(event) => {
              setSearchQuery(event.target.value);
            }}
          />
          {searchQuery.length > 0 ? (
            <button
              type="button"
              className="absolute end-0 inline-flex min-h-10 min-w-10 items-center justify-center rounded-md text-muted-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-card"
              aria-label={t('chat.sidebar.clearSearch')}
              onClick={resetSearch}
            >
              <X className="size-4" aria-hidden="true" />
            </button>
          ) : null}
        </div>
      </div>

      <div className="min-h-0 flex-1 overflow-y-auto overscroll-contain p-2">
        {loading && conversations.length === 0 ? (
          <div
            role="status"
            aria-live="polite"
            className="flex items-center justify-center gap-2 px-3 py-8 text-sm text-muted-foreground"
          >
            <Loader2 className="size-4 animate-spin motion-reduce:animate-none" aria-hidden="true" />
            <span>{t('chat.sidebar.loading')}</span>
          </div>
        ) : conversations.length === 0 ? (
          <div className="flex flex-col items-center gap-1.5 px-4 py-8 text-center">
            <p className="text-sm font-medium text-foreground">{t('chat.sidebar.empty')}</p>
            <p className="text-xs leading-relaxed text-muted-foreground">
              {t('chat.sidebar.emptyHint')}
            </p>
          </div>
        ) : filteredConversations.length === 0 ? (
          <div className="flex flex-col items-center gap-3 px-4 py-8 text-center">
            <p className="text-sm text-muted-foreground">{t('chat.sidebar.noMatches')}</p>
            <Button type="button" variant="outline" size="sm" className="min-h-10" onClick={resetSearch}>
              {t('chat.sidebar.resetSearch')}
            </Button>
          </div>
        ) : (
          <div className="space-y-4">
            {sections.map((section) => (
              <section key={section.key} className="space-y-1">
                <h3 className="px-2 pt-1 text-[11px] font-semibold uppercase tracking-wider text-muted-foreground">
                  {section.label}
                </h3>

                <ul className="space-y-1">
                  {section.items.map((conversation) => (
                    <li
                      key={conversation.id}
                      className={cn(
                        'flex min-w-0 items-start gap-0.5 rounded-lg border transition-colors',
                        activeConversationId === conversation.id
                          ? 'border-primary/30 bg-primary/10'
                          : 'border-transparent hover:bg-accent/70',
                      )}
                    >
                      {editingId === conversation.id ? (
                        <form
                          className="flex min-w-0 flex-1 flex-col gap-2 p-2"
                          onSubmit={(event) => {
                            event.preventDefault();
                            submitRename(conversation);
                          }}
                          onKeyDown={(event) => {
                            if (event.key === 'Escape') {
                              event.stopPropagation();
                              event.preventDefault();
                              cancelRename();
                            }
                          }}
                        >
                          <label htmlFor={renameInputId} className="sr-only">
                            {t('chat.sidebar.renameLabel')}
                          </label>
                          <Input
                            id={renameInputId}
                            ref={renameInputRef}
                            type="text"
                            value={editingTitle}
                            disabled={isBusy(conversation.id)}
                            className="min-w-0"
                            onChange={(event) => {
                              setEditingTitle(event.target.value);
                            }}
                          />
                          <div className="flex flex-wrap items-center justify-end gap-1.5">
                            <Button
                              type="button"
                              variant="ghost"
                              size="sm"
                              className="min-h-10"
                              onClick={cancelRename}
                            >
                              {t('chat.sidebar.cancelRename')}
                            </Button>
                            <Button
                              type="submit"
                              size="sm"
                              className="min-h-10"
                              disabled={isBusy(conversation.id) || editingTitle.trim().length === 0}
                            >
                              {t('chat.sidebar.saveRename')}
                            </Button>
                          </div>
                        </form>
                      ) : (
                        <>
                          <button
                            type="button"
                            disabled={isBusy(conversation.id)}
                            aria-current={activeConversationId === conversation.id ? 'true' : undefined}
                            className="flex min-h-10 min-w-0 flex-1 flex-col items-start gap-1 rounded-lg p-2.5 text-start transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-inset disabled:pointer-events-none disabled:opacity-60"
                            onClick={() => {
                              if (!isBusy(conversation.id)) {
                                onSelect(conversation.id);
                              }
                            }}
                          >
                            <div className="flex w-full min-w-0 items-center gap-1.5">
                              {conversation.pinned ? (
                                <Pin className="size-3.5 shrink-0 text-primary" aria-hidden="true" />
                              ) : null}
                              <span className="min-w-0 flex-1 truncate text-sm font-medium text-foreground">
                                {conversationTitle(conversation)}
                              </span>
                            </div>

                            {conversationPreview(conversation) !== '' ? (
                              <p className="w-full truncate text-xs text-muted-foreground">
                                {conversationPreview(conversation)}
                              </p>
                            ) : null}

                            <div className="flex w-full min-w-0 flex-wrap items-center gap-x-2 gap-y-1 pt-0.5">
                              <Badge variant="secondary" className="shrink-0 font-medium">
                                {conversation.mode === 'support' ? (
                                  <LifeBuoy className="size-3" aria-hidden="true" />
                                ) : (
                                  <Sparkles className="size-3" aria-hidden="true" />
                                )}
                                <span>
                                  {conversation.mode === 'support'
                                    ? t('chat.modes.supportShort')
                                    : t('chat.modes.assistantShort')}
                                </span>
                              </Badge>
                              <span className="text-[11px] text-muted-foreground tabular-nums">
                                {conversation.messageCount === 1
                                  ? t('chat.sidebar.messageCountOne', {
                                      count: conversation.messageCount,
                                    })
                                  : t('chat.sidebar.messageCount', {
                                      count: conversation.messageCount,
                                    })}
                              </span>
                            </div>
                          </button>

                          <DropdownMenu
                            items={menuItemsFor(conversation)}
                            align="end"
                            side="bottom"
                            onSelect={(actionId) => {
                              handleMenuSelect(conversation, actionId);
                            }}
                            renderItem={(item) => (
                              <>
                                {item.id === 'pin' ? (
                                  conversation.pinned ? (
                                    <PinOff className="size-4 shrink-0" aria-hidden="true" />
                                  ) : (
                                    <Pin className="size-4 shrink-0" aria-hidden="true" />
                                  )
                                ) : null}
                                {item.id === 'rename' ? (
                                  <Pencil className="size-4 shrink-0" aria-hidden="true" />
                                ) : null}
                                {item.id === 'delete' ? (
                                  <Trash2 className="size-4 shrink-0" aria-hidden="true" />
                                ) : null}
                                <span className="truncate font-medium">{item.label}</span>
                              </>
                            )}
                            trigger={
                              <Button
                                type="button"
                                variant="ghost"
                                size="icon"
                                className="m-1 min-h-10 min-w-10 shrink-0 text-muted-foreground"
                                disabled={isBusy(conversation.id)}
                                aria-label={t('chat.sidebar.actionsLabel')}
                              >
                                {isBusy(conversation.id) ? (
                                  <Loader2
                                    className="size-4 animate-spin motion-reduce:animate-none"
                                    aria-hidden="true"
                                  />
                                ) : (
                                  <MoreHorizontal className="size-4" aria-hidden="true" />
                                )}
                              </Button>
                            }
                          />
                        </>
                      )}
                    </li>
                  ))}
                </ul>
              </section>
            ))}
          </div>
        )}
      </div>

      <Dialog
        open={deleteDialogOpen}
        onOpenChange={(open) => {
          if (!open) {
            closeDeleteDialog();
          }
        }}
        title={t('chat.sidebar.deleteTitle')}
        description={t('chat.sidebar.deleteDescription', { title: deleteTargetTitle })}
        closeLabel={t('chat.sidebar.cancelDelete')}
        footer={
          <>
            <Button type="button" variant="outline" className="min-h-10" onClick={closeDeleteDialog}>
              {t('chat.sidebar.cancelDelete')}
            </Button>
            <Button
              type="button"
              variant="destructive"
              className="min-h-10"
              disabled={deleteTarget !== null && isBusy(deleteTarget.id)}
              onClick={confirmDelete}
            >
              {t('chat.sidebar.confirmDelete')}
            </Button>
          </>
        }
      />
    </aside>
  );
}

export default ChatConversationList;
