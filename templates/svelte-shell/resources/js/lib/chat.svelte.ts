import { onMount } from 'svelte';
import { useChatI18n } from '@/lib/i18n-chat';
import type {
  ChatConversationDto,
  ChatConversationResponse,
  ChatConversationsResponse,
  ChatDeleteConversationResponse,
  ChatFeedbackRating,
  ChatFeedbackResponse,
  ChatMessageDto,
  ChatMessagesResponse,
  ChatMode,
  ChatSendDonePayload,
  ChatStatus,
  ChatSuggestionDto,
  CreateConversationPayload,
  SendMessagePayload,
  UpdateConversationPayload,
} from '@/types/chat';

export interface UseChatOptions {
  initialConversations?: ChatConversationDto[];
  initialActiveConversation?: ChatConversationDto | null;
  initialMessages?: ChatMessageDto[];
  initialSuggestions?: ChatSuggestionDto[];
  defaultMode?: ChatMode;
  responderName?: string;
  autoLoad?: boolean;
}

interface SseEvent {
  event: string;
  data: string;
}

function readCookie(name: string): string | null {
  if (typeof document === 'undefined' || !document.cookie) {
    return null;
  }
  const prefix = `${name}=`;
  const parts = document.cookie.split(';');
  for (const part of parts) {
    const trimmed = part.trim();
    if (trimmed.startsWith(prefix)) {
      const rawValue = trimmed.slice(prefix.length);
      try {
        return decodeURIComponent(rawValue);
      } catch {
        return rawValue;
      }
    }
  }
  return null;
}

function buildHeaders(accept: string, includeJsonContentType = false): Record<string, string> {
  const headers: Record<string, string> = {
    Accept: accept,
    'X-Requested-With': 'XMLHttpRequest',
  };

  if (includeJsonContentType) {
    headers['Content-Type'] = 'application/json';
  }

  const xsrfToken = readCookie('XSRF-TOKEN');
  if (xsrfToken !== null && xsrfToken.trim() !== '') {
    headers['X-XSRF-TOKEN'] = xsrfToken;
  }

  if (typeof document !== 'undefined') {
    const csrfMeta = document.querySelector('meta[name="csrf-token"]')?.getAttribute('content');
    if (csrfMeta && csrfMeta.trim() !== '') {
      headers['X-CSRF-TOKEN'] = csrfMeta;
    }
  }

  return headers;
}

function isAbortError(err: unknown): boolean {
  return err instanceof DOMException
    ? err.name === 'AbortError'
    : typeof err === 'object' && err !== null && (err as { name?: unknown }).name === 'AbortError';
}

function extractMessageFromUnknown(payload: unknown): string | null {
  if (typeof payload !== 'object' || payload === null) {
    return null;
  }
  const record = payload as Record<string, unknown>;
  if (typeof record.message === 'string' && record.message.trim() !== '') {
    return record.message;
  }
  if (typeof record.error === 'string' && record.error.trim() !== '') {
    return record.error;
  }
  return null;
}

async function readResponseError(response: Response, fallback: string): Promise<string> {
  try {
    const text = await response.text();
    if (text.trim() === '') {
      return fallback;
    }
    const parsed: unknown = JSON.parse(text);
    return extractMessageFromUnknown(parsed) ?? fallback;
  } catch {
    return fallback;
  }
}

function parseSseBlock(block: string): SseEvent | null {
  const lines = block.split('\n');
  let eventName = 'message';
  const dataLines: string[] = [];

  for (const line of lines) {
    if (line === '' || line.startsWith(':')) {
      continue;
    }
    const colon = line.indexOf(':');
    const field = colon === -1 ? line : line.slice(0, colon);
    const rawValue = colon === -1 ? '' : line.slice(colon + 1);
    const value = rawValue.startsWith(' ') ? rawValue.slice(1) : rawValue;

    if (field === 'event') {
      eventName = value;
    } else if (field === 'data') {
      dataLines.push(value);
    }
  }

  if (dataLines.length === 0) {
    return null;
  }

  return {
    event: eventName,
    data: dataLines.join('\n'),
  };
}

function normalizeChunkNewlines(
  input: string,
  isFinal: boolean,
): { ready: string; trailingCr: string } {
  const replaced = input.replace(/\r\n/g, '\n');
  if (!isFinal && replaced.endsWith('\r')) {
    return {
      ready: replaced.slice(0, -1).replace(/\r/g, '\n'),
      trailingCr: '\r',
    };
  }
  return {
    ready: replaced.replace(/\r/g, '\n'),
    trailingCr: '',
  };
}

function parseJsonSafe<T>(raw: string): T | null {
  try {
    return JSON.parse(raw) as T;
  } catch {
    return null;
  }
}

function compareTimestampDesc(left: string, right: string): number {
  const leftTime = Date.parse(left);
  const rightTime = Date.parse(right);
  if (Number.isNaN(leftTime) && Number.isNaN(rightTime)) {
    return right.localeCompare(left);
  }
  if (Number.isNaN(leftTime)) {
    return 1;
  }
  if (Number.isNaN(rightTime)) {
    return -1;
  }
  return rightTime - leftTime;
}

function createTempId(prefix: string): string {
  const random =
    typeof crypto !== 'undefined' && typeof crypto.randomUUID === 'function'
      ? crypto.randomUUID()
      : `${Date.now()}-${Math.random().toString(36).slice(2, 10)}`;
  return `${prefix}-${random}`;
}

/**
 * Svelte 5 rune-based state and SSE client for dual-mode chat (`assistant` + `support`).
 *
 * Must be called during component initialization so `onMount` registers auto-load
 * and unmount abort cleanup.
 */
export function useChat(options: UseChatOptions = {}) {
  const { t } = useChatI18n();

  let conversations = $state<ChatConversationDto[]>([...(options.initialConversations ?? [])]);
  let activeConversation = $state<ChatConversationDto | null>(
    options.initialActiveConversation ?? null,
  );
  let messages = $state<ChatMessageDto[]>([...(options.initialMessages ?? [])]);
  let suggestions = $state<ChatSuggestionDto[]>([...(options.initialSuggestions ?? [])]);
  let activeMode = $state<ChatMode>(
    options.initialActiveConversation?.mode ?? options.defaultMode ?? 'assistant',
  );
  const responderName = $state<string>(options.responderName ?? '');

  let isLoadingConversations = $state<boolean>(false);
  let isLoadingMessages = $state<boolean>(false);
  let isStreaming = $state<boolean>(false);
  let streamingStatus = $state<string>('');
  let streamingContent = $state<string>('');
  let busyConversationId = $state<string | null>(null);
  let feedbackPendingId = $state<string | null>(null);
  let error = $state<string | null>(null);
  let lastFailedPrompt = $state<string | null>(null);
  let hasLoaded = $state<boolean>(options.initialConversations !== undefined);

  let streamAbortController: AbortController | null = null;
  let selectAbortController: AbortController | null = null;
  let createAbortController: AbortController | null = null;
  let selectSequence = 0;
  let createSequence = 0;
  let streamSequence = 0;
  let isCreatingConversation = false;

  const sortedConversations = $derived.by<ChatConversationDto[]>(() =>
    [...conversations].sort((left, right) => {
      if (left.pinned !== right.pinned) {
        return left.pinned ? -1 : 1;
      }
      return compareTimestampDesc(left.updatedAt, right.updatedAt);
    }),
  );

  const filteredSuggestions = $derived.by<ChatSuggestionDto[]>(() => {
    const mode = activeMode;
    const matching = suggestions.filter((item) => item.mode === mode);
    if (matching.length > 0) {
      return matching;
    }
    return [
      {
        id: `fallback-${mode}-1`,
        mode,
        label: t(`chat.suggestions.${mode}1Label`),
        prompt: t(`chat.suggestions.${mode}1Prompt`),
      },
      {
        id: `fallback-${mode}-2`,
        mode,
        label: t(`chat.suggestions.${mode}2Label`),
        prompt: t(`chat.suggestions.${mode}2Prompt`),
      },
    ];
  });

  function clearError(): void {
    error = null;
  }

  function upsertConversation(conversation: ChatConversationDto): void {
    const index = conversations.findIndex((item) => item.id === conversation.id);
    if (index === -1) {
      conversations = [conversation, ...conversations];
    } else {
      const next = [...conversations];
      next[index] = conversation;
      conversations = next;
    }

    if (activeConversation?.id === conversation.id) {
      activeConversation = conversation;
    }
  }

  function upsertMessage(message: ChatMessageDto): void {
    const index = messages.findIndex((item) => item.id === message.id);
    if (index === -1) {
      messages = [...messages, message];
    } else {
      const next = [...messages];
      next[index] = message;
      messages = next;
    }
  }

  function replaceOptimisticUserMessage(tempId: string | null, realMessage: ChatMessageDto): void {
    const existingRealIndex = messages.findIndex((item) => item.id === realMessage.id);
    if (existingRealIndex !== -1) {
      messages = messages
        .map((item) => (item.id === realMessage.id ? realMessage : item))
        .filter((item) => tempId === null || item.id !== tempId);
      return;
    }

    if (tempId !== null) {
      const tempIndex = messages.findIndex((item) => item.id === tempId);
      if (tempIndex !== -1) {
        const next = [...messages];
        next[tempIndex] = realMessage;
        messages = next;
        return;
      }
    }

    messages = [...messages, realMessage];
  }

  function removeMessageById(id: string): void {
    messages = messages.filter((item) => item.id !== id);
  }

  function abortStream(): void {
    if (streamAbortController !== null) {
      streamAbortController.abort();
      streamAbortController = null;
    }
  }

  function abortSelection(): void {
    selectSequence += 1;
    if (selectAbortController !== null) {
      selectAbortController.abort();
      selectAbortController = null;
    }
    isLoadingMessages = false;
  }

  function abortCreation(): void {
    createSequence += 1;
    if (createAbortController !== null) {
      createAbortController.abort();
      createAbortController = null;
    }
    isCreatingConversation = false;
  }

  function resetStreamingState(conversationId?: string): void {
    streamSequence += 1;
    abortStream();
    isStreaming = false;
    streamingStatus = '';
    streamingContent = '';
    if (conversationId === undefined || busyConversationId === conversationId) {
      busyConversationId = null;
    }
  }

  function stopStreaming(): void {
    if (createAbortController !== null) {
      abortCreation();
      isStreaming = false;
      streamingStatus = '';
      streamingContent = '';
      return;
    }
    if (streamAbortController !== null) {
      streamAbortController.abort();
    }
  }

  async function loadConversations(): Promise<void> {
    isLoadingConversations = true;
    error = null;

    try {
      const response = await fetch('/chat/conversations', {
        method: 'GET',
        credentials: 'same-origin',
        headers: buildHeaders('application/json'),
      });

      if (!response.ok) {
        error = await readResponseError(response, t('chat.errors.loadConversations'));
        return;
      }

      const payload = (await response.json()) as ChatConversationsResponse;
      conversations = Array.isArray(payload.conversations) ? payload.conversations : [];
      suggestions = Array.isArray(payload.suggestions) ? payload.suggestions : [];
      hasLoaded = true;
    } catch {
      error = t('chat.errors.loadConversations');
    } finally {
      isLoadingConversations = false;
    }
  }

  async function createConversation(
    mode: ChatMode = activeMode,
    title?: string,
  ): Promise<ChatConversationDto | null> {
    abortSelection();
    abortCreation();
    const thisSelSeq = selectSequence;
    const thisCreateSeq = (createSequence += 1);
    const controller = new AbortController();
    createAbortController = controller;
    isCreatingConversation = true;
    error = null;
    const body: CreateConversationPayload =
      title !== undefined && title.trim() !== '' ? { mode, title: title.trim() } : { mode };

    try {
      const response = await fetch('/chat/conversations', {
        method: 'POST',
        credentials: 'same-origin',
        headers: buildHeaders('application/json', true),
        body: JSON.stringify(body),
        signal: controller.signal,
      });

      if (!response.ok) {
        if (thisCreateSeq === createSequence && thisSelSeq === selectSequence) {
          const errorMessage = await readResponseError(
            response,
            t('chat.errors.createConversation'),
          );
          if (thisCreateSeq === createSequence && thisSelSeq === selectSequence) {
            error = errorMessage;
          }
        }
        return null;
      }

      const payload = (await response.json()) as ChatConversationResponse;
      const created = payload.conversation;
      upsertConversation(created);
      if (thisCreateSeq === createSequence && thisSelSeq === selectSequence) {
        activeConversation = created;
        activeMode = created.mode;
        messages = [];
        lastFailedPrompt = null;
      }
      return created;
    } catch (err) {
      if (isAbortError(err) || controller.signal.aborted || thisCreateSeq !== createSequence) {
        return null;
      }
      if (thisSelSeq === selectSequence) {
        error = t('chat.errors.createConversation');
      }
      return null;
    } finally {
      if (createAbortController === controller) {
        createAbortController = null;
      }
      if (thisCreateSeq === createSequence) {
        isCreatingConversation = false;
      }
    }
  }

  function startNewConversation(mode?: ChatMode): void {
    abortCreation();
    abortSelection();
    resetStreamingState(activeConversation?.id);
    activeConversation = null;
    messages = [];
    error = null;
    lastFailedPrompt = null;
    if (mode !== undefined) {
      activeMode = mode;
    }
  }

  async function selectConversation(id: string): Promise<void> {
    abortCreation();
    abortSelection();
    if (isStreaming && activeConversation?.id !== id) {
      resetStreamingState(activeConversation?.id);
    }

    const requestSeq = (selectSequence += 1);
    const controller = new AbortController();
    selectAbortController = controller;

    isLoadingMessages = true;
    error = null;
    lastFailedPrompt = null;

    const existing = conversations.find((item) => item.id === id) ?? null;
    if (existing !== null) {
      activeConversation = existing;
      activeMode = existing.mode;
    }

    try {
      const response = await fetch(`/chat/conversations/${encodeURIComponent(id)}/messages`, {
        method: 'GET',
        credentials: 'same-origin',
        headers: buildHeaders('application/json'),
        signal: controller.signal,
      });

      if (requestSeq !== selectSequence) {
        return;
      }

      if (!response.ok) {
        error = await readResponseError(response, t('chat.errors.loadMessages'));
        return;
      }

      const payload = (await response.json()) as ChatMessagesResponse;
      if (requestSeq !== selectSequence) {
        return;
      }

      upsertConversation(payload.conversation);
      activeConversation = payload.conversation;
      activeMode = payload.conversation.mode;
      messages = Array.isArray(payload.messages) ? payload.messages : [];
    } catch (err) {
      if (isAbortError(err) || requestSeq !== selectSequence) {
        return;
      }
      error = t('chat.errors.loadMessages');
    } finally {
      if (requestSeq === selectSequence) {
        isLoadingMessages = false;
        selectAbortController = null;
      }
    }
  }

  async function patchConversation(
    id: string,
    patch: UpdateConversationPayload,
    onRollback: () => void,
  ): Promise<ChatConversationDto | null> {
    busyConversationId = id;
    error = null;

    try {
      const response = await fetch(`/chat/conversations/${encodeURIComponent(id)}`, {
        method: 'PATCH',
        credentials: 'same-origin',
        headers: buildHeaders('application/json', true),
        body: JSON.stringify(patch),
      });

      if (!response.ok) {
        onRollback();
        error = await readResponseError(response, t('chat.errors.updateConversation'));
        return null;
      }

      const payload = (await response.json()) as ChatConversationResponse;
      upsertConversation(payload.conversation);
      return payload.conversation;
    } catch {
      onRollback();
      error = t('chat.errors.updateConversation');
      return null;
    } finally {
      if (busyConversationId === id) {
        busyConversationId = null;
      }
    }
  }

  async function setMode(mode: ChatMode): Promise<void> {
    const previousMode = activeMode;
    activeMode = mode;

    const current = activeConversation;
    if (current === null || current.mode === mode || isStreaming) {
      return;
    }

    const previousConversation: ChatConversationDto = { ...current };
    upsertConversation({ ...current, mode });

    await patchConversation(current.id, { mode }, () => {
      if (activeConversation?.id === current.id) {
        activeMode = previousMode;
      }
      upsertConversation(previousConversation);
    });
  }

  async function renameConversation(id: string, title: string): Promise<void> {
    const trimmed = title.trim();
    if (trimmed === '') {
      return;
    }
    const existing = conversations.find((item) => item.id === id);
    if (!existing) {
      return;
    }

    const previous: ChatConversationDto = { ...existing };
    upsertConversation({ ...existing, title: trimmed });

    await patchConversation(id, { title: trimmed }, () => {
      upsertConversation(previous);
    });
  }

  async function togglePinConversation(id: string): Promise<void> {
    const existing = conversations.find((item) => item.id === id);
    if (!existing) {
      return;
    }

    const previous: ChatConversationDto = { ...existing };
    const nextPinned = !existing.pinned;
    upsertConversation({ ...existing, pinned: nextPinned });

    await patchConversation(id, { pinned: nextPinned }, () => {
      upsertConversation(previous);
    });
  }

  async function setConversationStatus(id: string, status: ChatStatus): Promise<void> {
    const existing = conversations.find((item) => item.id === id);
    if (!existing) {
      return;
    }

    const previous: ChatConversationDto = { ...existing };
    upsertConversation({ ...existing, status });

    await patchConversation(id, { status }, () => {
      upsertConversation(previous);
    });
  }

  async function deleteConversation(id: string): Promise<boolean> {
    error = null;

    if (activeConversation?.id === id) {
      abortCreation();
      abortSelection();
      resetStreamingState(id);
    }

    busyConversationId = id;

    try {
      const response = await fetch(`/chat/conversations/${encodeURIComponent(id)}`, {
        method: 'DELETE',
        credentials: 'same-origin',
        headers: buildHeaders('application/json'),
      });

      if (!response.ok) {
        error = await readResponseError(response, t('chat.errors.deleteConversation'));
        return false;
      }

      const payload = (await response.json()) as ChatDeleteConversationResponse;
      if (!payload.deleted) {
        error = t('chat.errors.deleteConversation');
        return false;
      }

      conversations = conversations.filter((item) => item.id !== id);
      if (activeConversation?.id === id) {
        activeConversation = null;
        messages = [];
        lastFailedPrompt = null;
      }
      return true;
    } catch {
      error = t('chat.errors.deleteConversation');
      return false;
    } finally {
      if (busyConversationId === id) {
        busyConversationId = null;
      }
    }
  }

  function applyDonePayload(payload: ChatSendDonePayload, tempUserId: string): void {
    upsertConversation(payload.conversation);
    replaceOptimisticUserMessage(tempUserId, payload.userMessage);
    upsertMessage(payload.assistantMessage);
    streamingContent = '';
    streamingStatus = '';
  }

  async function sendMessage(rawContent: string, modeOverride?: ChatMode): Promise<void> {
    const trimmed = rawContent.trim();
    if (trimmed === '' || isStreaming || isCreatingConversation) {
      return;
    }

    const effectiveMode = modeOverride ?? activeMode;
    error = null;
    lastFailedPrompt = null;

    let conversation = activeConversation;
    if (conversation === null) {
      isStreaming = true;
      streamingStatus =
        effectiveMode === 'support'
          ? t('chat.thread.streamingSupport')
          : t('chat.thread.streamingDefault');
      const creationPromise = createConversation(effectiveMode);
      const thisCreateSeq = createSequence;
      const created = await creationPromise;
      if (thisCreateSeq !== createSequence) {
        return;
      }
      if (created === null) {
        isStreaming = false;
        streamingStatus = '';
        lastFailedPrompt = trimmed;
        return;
      }
      if (activeConversation?.id !== created.id) {
        isStreaming = false;
        streamingStatus = '';
        return;
      }
      conversation = created;
    }

    const conversationId = conversation.id;
    const tempUserId = createTempId('temp-user');
    const optimisticUser: ChatMessageDto = {
      id: tempUserId,
      conversationId,
      role: 'user',
      content: trimmed,
      metadata: { mode: effectiveMode },
      createdAt: new Date().toISOString(),
    };

    abortStream();
    const thisStreamSeq = (streamSequence += 1);
    const controller = new AbortController();
    streamAbortController = controller;

    messages = [...messages, optimisticUser];
    isStreaming = true;
    busyConversationId = conversationId;
    streamingContent = '';
    streamingStatus =
      effectiveMode === 'support'
        ? t('chat.thread.streamingSupport')
        : t('chat.thread.streamingDefault');

    let userMessageConfirmed = false;
    let sawDoneEvent = false;
    let sawErrorEvent = false;

    const handleSseEvent = (sse: SseEvent): void => {
      if (thisStreamSeq !== streamSequence) {
        return;
      }
      if (sse.event === 'user_message') {
        const userMessage = parseJsonSafe<ChatMessageDto>(sse.data);
        if (userMessage !== null) {
          userMessageConfirmed = true;
          replaceOptimisticUserMessage(tempUserId, userMessage);
        }
        return;
      }

      if (sse.event === 'status') {
        const payload = parseJsonSafe<{ label?: unknown }>(sse.data);
        if (payload !== null && typeof payload.label === 'string') {
          streamingStatus = payload.label;
        }
        return;
      }

      if (sse.event === 'delta') {
        const payload = parseJsonSafe<{ content?: unknown }>(sse.data);
        if (payload !== null && typeof payload.content === 'string') {
          streamingContent += payload.content;
        }
        return;
      }

      if (sse.event === 'done') {
        const payload = parseJsonSafe<ChatSendDonePayload>(sse.data);
        if (payload !== null) {
          userMessageConfirmed = true;
          sawDoneEvent = true;
          applyDonePayload(payload, tempUserId);
        }
        return;
      }

      if (sse.event === 'error') {
        sawErrorEvent = true;
        const payload = parseJsonSafe<{ message?: unknown; error?: unknown }>(sse.data);
        const serverMessage = extractMessageFromUnknown(payload);
        error = serverMessage ?? t('chat.errors.sendMessage');
        lastFailedPrompt = trimmed;
        if (!userMessageConfirmed) {
          removeMessageById(tempUserId);
        }
        streamingStatus = '';
        streamingContent = '';
      }
    };

    try {
      const requestBody: SendMessagePayload = {
        content: trimmed,
        mode: effectiveMode,
      };

      const response = await fetch(
        `/chat/conversations/${encodeURIComponent(conversationId)}/messages`,
        {
          method: 'POST',
          credentials: 'same-origin',
          headers: buildHeaders('text/event-stream', true),
          body: JSON.stringify(requestBody),
          signal: controller.signal,
        },
      );

      if (thisStreamSeq !== streamSequence) {
        return;
      }

      if (!response.ok) {
        if (thisStreamSeq !== streamSequence) {
          return;
        }
        const errorMessage = await readResponseError(response, t('chat.errors.sendMessage'));
        if (thisStreamSeq !== streamSequence) {
          return;
        }
        if (!userMessageConfirmed) {
          removeMessageById(tempUserId);
        }
        lastFailedPrompt = trimmed;
        error = errorMessage;
        return;
      }

      const contentType = response.headers.get('content-type') ?? '';
      if (contentType.includes('text/event-stream') && response.body !== null) {
        const reader = response.body.getReader();
        const decoder = new TextDecoder('utf-8');
        let buffer = '';
        let trailingCr = '';

        while (true) {
          if (thisStreamSeq !== streamSequence) {
            await reader.cancel().catch(() => undefined);
            break;
          }
          const { done, value } = await reader.read();
          if (done || thisStreamSeq !== streamSequence) {
            if (!done) {
              await reader.cancel().catch(() => undefined);
            }
            break;
          }
          const decoded = decoder.decode(value, { stream: true });
          const normalized = normalizeChunkNewlines(trailingCr + decoded, false);
          trailingCr = normalized.trailingCr;
          buffer += normalized.ready;

          let separatorIndex = buffer.indexOf('\n\n');
          while (separatorIndex !== -1) {
            const rawBlock = buffer.slice(0, separatorIndex);
            buffer = buffer.slice(separatorIndex + 2);
            const sse = parseSseBlock(rawBlock);
            if (sse !== null) {
              handleSseEvent(sse);
            }
            if (sawErrorEvent || thisStreamSeq !== streamSequence) {
              break;
            }
            separatorIndex = buffer.indexOf('\n\n');
          }

          if (sawErrorEvent || thisStreamSeq !== streamSequence) {
            await reader.cancel().catch(() => undefined);
            break;
          }
        }

        if (!sawErrorEvent && thisStreamSeq === streamSequence) {
          const finalDecoded = decoder.decode();
          const finalNormalized = normalizeChunkNewlines(trailingCr + finalDecoded, true);
          buffer += finalNormalized.ready;

          const leftoverBlocks = buffer.split('\n\n');
          for (const rawBlock of leftoverBlocks) {
            if (rawBlock.trim() === '') {
              continue;
            }
            const sse = parseSseBlock(rawBlock);
            if (sse !== null) {
              handleSseEvent(sse);
            }
            if (sawErrorEvent || thisStreamSeq !== streamSequence) {
              break;
            }
          }
        }

        if (!sawDoneEvent && !sawErrorEvent && thisStreamSeq === streamSequence) {
          const partial = streamingContent;
          if (partial.trim() !== '') {
            upsertMessage({
              id: createTempId('temp-partial'),
              conversationId,
              role: 'assistant',
              content: partial,
              metadata: { mode: effectiveMode },
              createdAt: new Date().toISOString(),
            });
          } else if (!userMessageConfirmed) {
            removeMessageById(tempUserId);
            lastFailedPrompt = trimmed;
          } else {
            lastFailedPrompt = trimmed;
          }
          error = t('chat.errors.sendMessage');
        }
      } else {
        const payload = (await response.json()) as ChatSendDonePayload;
        if (thisStreamSeq !== streamSequence) {
          return;
        }
        userMessageConfirmed = true;
        applyDonePayload(payload, tempUserId);
      }
    } catch (err) {
      if (thisStreamSeq !== streamSequence) {
        return;
      }
      if (isAbortError(err) || controller.signal.aborted) {
        const partial = streamingContent;
        if (partial.trim() !== '') {
          upsertMessage({
            id: createTempId('temp-assistant'),
            conversationId,
            role: 'assistant',
            content: partial,
            metadata: { mode: effectiveMode },
            createdAt: new Date().toISOString(),
          });
        }
      } else {
        if (!userMessageConfirmed) {
          removeMessageById(tempUserId);
        }
        lastFailedPrompt = trimmed;
        error = t('chat.errors.sendMessage');
      }
    } finally {
      if (thisStreamSeq === streamSequence) {
        streamAbortController = null;
        isStreaming = false;
        streamingStatus = '';
        streamingContent = '';
        if (busyConversationId === conversationId) {
          busyConversationId = null;
        }
      }
    }
  }

  async function retryLastMessage(): Promise<void> {
    const prompt = lastFailedPrompt;
    if (prompt === null || prompt.trim() === '' || isStreaming || isCreatingConversation) {
      return;
    }
    error = null;
    await sendMessage(prompt);
  }

  async function submitFeedback(messageId: string, rating: ChatFeedbackRating): Promise<void> {
    if (messageId.startsWith('temp-') || feedbackPendingId !== null) {
      return;
    }

    const index = messages.findIndex((item) => item.id === messageId);
    if (index === -1) {
      return;
    }

    const current = messages[index];
    if (!current) {
      return;
    }

    const targetConversationId = activeConversation?.id;
    const previousRating: ChatFeedbackRating = current.metadata.feedback ?? null;
    const nextRating: ChatFeedbackRating =
      rating === null ? null : previousRating === rating ? null : rating;

    const optimistic: ChatMessageDto = {
      ...current,
      metadata: { ...current.metadata, feedback: nextRating },
    };

    const nextMessages = [...messages];
    nextMessages[index] = optimistic;
    messages = nextMessages;

    feedbackPendingId = messageId;
    error = null;

    try {
      const response = await fetch(`/chat/messages/${encodeURIComponent(messageId)}/feedback`, {
        method: 'POST',
        credentials: 'same-origin',
        headers: buildHeaders('application/json', true),
        body: JSON.stringify({ rating: nextRating }),
      });

      if (!response.ok) {
        if (activeConversation?.id === targetConversationId) {
          const rollback = [...messages];
          const rollbackIndex = rollback.findIndex((item) => item.id === messageId);
          if (rollbackIndex !== -1) {
            const rollbackTarget = rollback[rollbackIndex];
            if (rollbackTarget) {
              rollback[rollbackIndex] = {
                ...rollbackTarget,
                metadata: { ...rollbackTarget.metadata, feedback: previousRating },
              };
              messages = rollback;
            }
          }
        }
        const errorMessage = await readResponseError(response, t('chat.errors.feedback'));
        if (activeConversation?.id === targetConversationId) {
          error = errorMessage;
        }
        return;
      }

      const payload = (await response.json()) as ChatFeedbackResponse;
      if (
        activeConversation?.id === payload.message.conversationId &&
        messages.some((item) => item.id === payload.message.id)
      ) {
        upsertMessage(payload.message);
      }
    } catch {
      if (activeConversation?.id === targetConversationId) {
        const rollback = [...messages];
        const rollbackIndex = rollback.findIndex((item) => item.id === messageId);
        if (rollbackIndex !== -1) {
          const rollbackTarget = rollback[rollbackIndex];
          if (rollbackTarget) {
            rollback[rollbackIndex] = {
              ...rollbackTarget,
              metadata: { ...rollbackTarget.metadata, feedback: previousRating },
            };
            messages = rollback;
          }
        }
        error = t('chat.errors.feedback');
      }
    } finally {
      if (feedbackPendingId === messageId) {
        feedbackPendingId = null;
      }
    }
  }

  const shouldAutoLoad =
    options.autoLoad === true ||
    (options.autoLoad === undefined && options.initialConversations === undefined);

  onMount(() => {
    if (shouldAutoLoad) {
      void loadConversations();
    }

    return () => {
      abortCreation();
      abortStream();
      abortSelection();
    };
  });

  return {
    get conversations(): ChatConversationDto[] {
      return conversations;
    },
    set conversations(value: ChatConversationDto[]) {
      conversations = value;
    },
    get sortedConversations(): ChatConversationDto[] {
      return sortedConversations;
    },
    get activeConversation(): ChatConversationDto | null {
      return activeConversation;
    },
    set activeConversation(value: ChatConversationDto | null) {
      activeConversation = value;
    },
    get messages(): ChatMessageDto[] {
      return messages;
    },
    set messages(value: ChatMessageDto[]) {
      messages = value;
    },
    get suggestions(): ChatSuggestionDto[] {
      return suggestions;
    },
    set suggestions(value: ChatSuggestionDto[]) {
      suggestions = value;
    },
    get filteredSuggestions(): ChatSuggestionDto[] {
      return filteredSuggestions;
    },
    get activeMode(): ChatMode {
      return activeMode;
    },
    get responderName(): string {
      return responderName;
    },
    get isLoadingConversations(): boolean {
      return isLoadingConversations;
    },
    get isLoadingMessages(): boolean {
      return isLoadingMessages;
    },
    get isStreaming(): boolean {
      return isStreaming;
    },
    get streamingStatus(): string {
      return streamingStatus;
    },
    get streamingContent(): string {
      return streamingContent;
    },
    get busyConversationId(): string | null {
      return busyConversationId;
    },
    get feedbackPendingId(): string | null {
      return feedbackPendingId;
    },
    get error(): string | null {
      return error;
    },
    get lastFailedPrompt(): string | null {
      return lastFailedPrompt;
    },
    get hasLoaded(): boolean {
      return hasLoaded;
    },
    loadConversations,
    createConversation,
    startNewConversation,
    selectConversation,
    setMode,
    renameConversation,
    togglePinConversation,
    setConversationStatus,
    deleteConversation,
    sendMessage,
    retryLastMessage,
    stopStreaming,
    submitFeedback,
    clearError,
  };
}
