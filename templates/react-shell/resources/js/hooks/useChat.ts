import { useEffect, useMemo, useRef, useState } from 'react';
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
import { useChatI18n } from '@/lib/i18n-chat';

export interface UseChatOptions {
  initialConversations?: ChatConversationDto[];
  initialActiveConversation?: ChatConversationDto | null;
  initialMessages?: ChatMessageDto[];
  initialSuggestions?: ChatSuggestionDto[];
  defaultMode?: ChatMode;
  responderName?: string;
  autoLoad?: boolean;
}

/** Setter shared by the hook's state cells (mirrors a React `useState` setter). */
export type ChatStateSetter<T> = (next: T | ((prev: T) => T)) => void;

interface SseEvent {
  event: string;
  data: string;
}

function resolveNext<T>(next: T | ((prev: T) => T), prev: T): T {
  return typeof next === 'function' ? (next as (prev: T) => T)(prev) : next;
}

/**
 * `useState` cell mirrored into a ref, so async/SSE loops always read the
 * latest committed value instead of a stale render closure.
 */
function useChatState<T>(
  initialValue: T,
): readonly [T, ChatStateSetter<T>, { current: T }] {
  const [value, setValue] = useState<T>(initialValue);
  const ref = useRef<T>(initialValue);

  const set = useRef<ChatStateSetter<T>>((next) => {
    const resolved = resolveNext(next, ref.current);
    ref.current = resolved;
    setValue(resolved);
  }).current;

  return useMemo(() => [value, set, ref] as const, [value, set, ref]);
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

function normalizeChunkNewlines(input: string, isFinal: boolean): { ready: string; trailingCr: string } {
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

function sortConversations(list: ChatConversationDto[]): ChatConversationDto[] {
  return [...list].sort((left, right) => {
    if (left.pinned !== right.pinned) {
      return left.pinned ? -1 : 1;
    }
    return compareTimestampDesc(left.updatedAt, right.updatedAt);
  });
}

/**
 * Dual-mode streaming chat store (`assistant` + `support`).
 *
 * Every value read inside an async/SSE callback lives in a ref, so no loop can
 * observe a stale render closure. In-flight requests are tracked by abort
 * controller plus monotonically increasing sequence counters, and the unmount
 * cleanup aborts every controller still alive.
 */
export function useChat(options: UseChatOptions = {}) {
  const { t } = useChatI18n();

  const [conversations, setConversations, conversationsRef] = useChatState<ChatConversationDto[]>(
    options.initialConversations !== undefined ? [...options.initialConversations] : [],
  );
  const [activeConversation, setActiveConversation, activeConversationRef] =
    useChatState<ChatConversationDto | null>(options.initialActiveConversation ?? null);
  const [messages, setMessages, messagesRef] = useChatState<ChatMessageDto[]>(
    options.initialMessages !== undefined ? [...options.initialMessages] : [],
  );
  const [suggestions, setSuggestions, suggestionsRef] = useChatState<ChatSuggestionDto[]>(
    options.initialSuggestions !== undefined ? [...options.initialSuggestions] : [],
  );
  const [activeMode, setActiveMode, activeModeRef] = useChatState<ChatMode>(
    options.initialActiveConversation?.mode ?? options.defaultMode ?? 'assistant',
  );

  const responderName = options.responderName ?? '';

  const [isLoadingConversations, setIsLoadingConversations] = useState<boolean>(false);
  const [isLoadingMessages, setIsLoadingMessages] = useState<boolean>(false);
  const [isStreaming, setIsStreaming, isStreamingRef] = useChatState<boolean>(false);
  const [streamingStatus, setStreamingStatus, streamingStatusRef] = useChatState<string>('');
  const [streamingContent, setStreamingContent, streamingContentRef] = useChatState<string>('');
  const [busyConversationId, setBusyConversationId, busyConversationIdRef] = useChatState<
    string | null
  >(null);
  const [feedbackPendingId, setFeedbackPendingId, feedbackPendingIdRef] = useChatState<string | null>(
    null,
  );
  const [error, setError, errorRef] = useChatState<string | null>(null);
  const [lastFailedPrompt, setLastFailedPrompt, lastFailedPromptRef] = useChatState<string | null>(
    null,
  );
  const [hasLoaded, setHasLoaded, hasLoadedRef] = useChatState<boolean>(
    options.initialConversations !== undefined,
  );

  const streamAbortControllerRef = useRef<AbortController | null>(null);
  const selectAbortControllerRef = useRef<AbortController | null>(null);
  const createAbortControllerRef = useRef<AbortController | null>(null);
  const selectSequenceRef = useRef<number>(0);
  const createSequenceRef = useRef<number>(0);
  const streamSequenceRef = useRef<number>(0);
  const isCreatingConversationRef = useRef<boolean>(false);
  const mountedRef = useRef<boolean>(true);

  const sortedConversations = useMemo<ChatConversationDto[]>(
    () => sortConversations(conversations),
    [conversations],
  );

  const filteredSuggestions = useMemo<ChatSuggestionDto[]>(() => {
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
  }, [activeMode, suggestions, t]);

  function setConversationError(next: string | null): void {
    setError(next);
  }

  function upsertConversation(conversation: ChatConversationDto): void {
    setConversations((prev) => {
      const index = prev.findIndex((item) => item.id === conversation.id);
      if (index === -1) {
        return [conversation, ...prev];
      }
      const next = [...prev];
      next[index] = conversation;
      return next;
    });

    if (activeConversationRef.current?.id === conversation.id) {
      setActiveConversation(conversation);
    }
  }

  function upsertMessage(message: ChatMessageDto): void {
    setMessages((prev) => {
      const index = prev.findIndex((item) => item.id === message.id);
      if (index === -1) {
        return [...prev, message];
      }
      const next = [...prev];
      next[index] = message;
      return next;
    });
  }

  function replaceOptimisticUserMessage(tempId: string | null, realMessage: ChatMessageDto): void {
    setMessages((prev) => {
      const existingRealIndex = prev.findIndex((item) => item.id === realMessage.id);
      if (existingRealIndex !== -1) {
        return prev
          .map((item) => (item.id === realMessage.id ? realMessage : item))
          .filter((item) => tempId === null || item.id !== tempId);
      }

      if (tempId !== null) {
        const tempIndex = prev.findIndex((item) => item.id === tempId);
        if (tempIndex !== -1) {
          const next = [...prev];
          next[tempIndex] = realMessage;
          return next;
        }
      }

      return [...prev, realMessage];
    });
  }

  function removeMessageById(id: string): void {
    setMessages((prev) => prev.filter((item) => item.id !== id));
  }

  function abortStream(): void {
    if (streamAbortControllerRef.current !== null) {
      streamAbortControllerRef.current.abort();
      streamAbortControllerRef.current = null;
    }
  }

  function abortSelection(): void {
    selectSequenceRef.current += 1;
    if (selectAbortControllerRef.current !== null) {
      selectAbortControllerRef.current.abort();
      selectAbortControllerRef.current = null;
    }
    setIsLoadingMessages(false);
  }

  function abortCreation(): void {
    createSequenceRef.current += 1;
    if (createAbortControllerRef.current !== null) {
      createAbortControllerRef.current.abort();
      createAbortControllerRef.current = null;
    }
    isCreatingConversationRef.current = false;
  }

  function resetStreamingState(conversationId?: string): void {
    streamSequenceRef.current += 1;
    abortStream();
    setIsStreaming(false);
    setStreamingStatus('');
    setStreamingContent('');
    if (conversationId === undefined || busyConversationIdRef.current === conversationId) {
      setBusyConversationId(null);
    }
  }

  function clearError(): void {
    setError(null);
  }

  function stopStreaming(): void {
    if (createAbortControllerRef.current !== null) {
      abortCreation();
      setIsStreaming(false);
      setStreamingStatus('');
      setStreamingContent('');
      return;
    }
    if (streamAbortControllerRef.current !== null) {
      streamAbortControllerRef.current.abort();
    }
  }

  async function loadConversations(): Promise<void> {
    setIsLoadingConversations(true);
    setError(null);

    try {
      const response = await fetch('/chat/conversations', {
        method: 'GET',
        credentials: 'same-origin',
        headers: buildHeaders('application/json'),
      });

      if (!mountedRef.current) {
        return;
      }

      if (!response.ok) {
        const message = await readResponseError(response, t('chat.errors.loadConversations'));
        if (mountedRef.current) {
          setError(message);
        }
        return;
      }

      const payload = (await response.json()) as ChatConversationsResponse;
      if (!mountedRef.current) {
        return;
      }
      setConversations(Array.isArray(payload.conversations) ? payload.conversations : []);
      setSuggestions(Array.isArray(payload.suggestions) ? payload.suggestions : []);
      setHasLoaded(true);
    } catch {
      if (mountedRef.current) {
        setError(t('chat.errors.loadConversations'));
      }
    } finally {
      if (mountedRef.current) {
        setIsLoadingConversations(false);
      }
    }
  }

  async function createConversation(
    mode: ChatMode = activeModeRef.current,
    title?: string,
  ): Promise<ChatConversationDto | null> {
    abortSelection();
    abortCreation();
    const thisSelSeq = selectSequenceRef.current;
    createSequenceRef.current += 1;
    const thisCreateSeq = createSequenceRef.current;
    const controller = new AbortController();
    createAbortControllerRef.current = controller;
    isCreatingConversationRef.current = true;
    setError(null);

    const body: CreateConversationPayload =
      title !== undefined && title.trim() !== ''
        ? { mode, title: title.trim() }
        : { mode };

    try {
      const response = await fetch('/chat/conversations', {
        method: 'POST',
        credentials: 'same-origin',
        headers: buildHeaders('application/json', true),
        body: JSON.stringify(body),
        signal: controller.signal,
      });

      if (!response.ok) {
        if (
          thisCreateSeq === createSequenceRef.current &&
          thisSelSeq === selectSequenceRef.current
        ) {
          const errorMessage = await readResponseError(
            response,
            t('chat.errors.createConversation'),
          );
          if (
            thisCreateSeq === createSequenceRef.current &&
            thisSelSeq === selectSequenceRef.current &&
            mountedRef.current
          ) {
            setError(errorMessage);
          }
        }
        return null;
      }

      const payload = (await response.json()) as ChatConversationResponse;
      const created = payload.conversation;
      upsertConversation(created);
      if (
        thisCreateSeq === createSequenceRef.current &&
        thisSelSeq === selectSequenceRef.current
      ) {
        setActiveConversation(created);
        setActiveMode(created.mode);
        setMessages([]);
        setLastFailedPrompt(null);
      }
      return created;
    } catch (err) {
      if (
        isAbortError(err) ||
        controller.signal.aborted ||
        thisCreateSeq !== createSequenceRef.current
      ) {
        return null;
      }
      if (thisSelSeq === selectSequenceRef.current && mountedRef.current) {
        setError(t('chat.errors.createConversation'));
      }
      return null;
    } finally {
      if (createAbortControllerRef.current === controller) {
        createAbortControllerRef.current = null;
      }
      if (thisCreateSeq === createSequenceRef.current) {
        isCreatingConversationRef.current = false;
      }
    }
  }

  function startNewConversation(mode?: ChatMode): void {
    abortCreation();
    abortSelection();
    resetStreamingState(activeConversationRef.current?.id);
    setActiveConversation(null);
    setMessages([]);
    setError(null);
    setLastFailedPrompt(null);
    if (mode !== undefined) {
      setActiveMode(mode);
    }
  }

  async function selectConversation(id: string): Promise<void> {
    abortCreation();
    abortSelection();
    if (isStreamingRef.current && activeConversationRef.current?.id !== id) {
      resetStreamingState(activeConversationRef.current?.id);
    }

    selectSequenceRef.current += 1;
    const requestSeq = selectSequenceRef.current;
    const controller = new AbortController();
    selectAbortControllerRef.current = controller;

    setIsLoadingMessages(true);
    setError(null);
    setLastFailedPrompt(null);

    const existing = conversationsRef.current.find((item) => item.id === id) ?? null;
    if (existing !== null) {
      setActiveConversation(existing);
      setActiveMode(existing.mode);
    }

    try {
      const response = await fetch(`/chat/conversations/${encodeURIComponent(id)}/messages`, {
        method: 'GET',
        credentials: 'same-origin',
        headers: buildHeaders('application/json'),
        signal: controller.signal,
      });

      if (requestSeq !== selectSequenceRef.current) {
        return;
      }

      if (!response.ok) {
        const message = await readResponseError(response, t('chat.errors.loadMessages'));
        if (requestSeq === selectSequenceRef.current && mountedRef.current) {
          setError(message);
        }
        return;
      }

      const payload = (await response.json()) as ChatMessagesResponse;
      if (requestSeq !== selectSequenceRef.current || !mountedRef.current) {
        return;
      }

      upsertConversation(payload.conversation);
      setActiveConversation(payload.conversation);
      setActiveMode(payload.conversation.mode);
      setMessages(Array.isArray(payload.messages) ? payload.messages : []);
    } catch (err) {
      if (isAbortError(err) || requestSeq !== selectSequenceRef.current) {
        return;
      }
      if (mountedRef.current) {
        setError(t('chat.errors.loadMessages'));
      }
    } finally {
      if (requestSeq === selectSequenceRef.current) {
        if (mountedRef.current) {
          setIsLoadingMessages(false);
        }
        selectAbortControllerRef.current = null;
      }
    }
  }

  async function patchConversation(
    id: string,
    patch: UpdateConversationPayload,
    onRollback: () => void,
  ): Promise<ChatConversationDto | null> {
    setBusyConversationId(id);
    setError(null);

    try {
      const response = await fetch(`/chat/conversations/${encodeURIComponent(id)}`, {
        method: 'PATCH',
        credentials: 'same-origin',
        headers: buildHeaders('application/json', true),
        body: JSON.stringify(patch),
      });

      if (!response.ok) {
        onRollback();
        const message = await readResponseError(response, t('chat.errors.updateConversation'));
        if (mountedRef.current) {
          setError(message);
        }
        return null;
      }

      const payload = (await response.json()) as ChatConversationResponse;
      upsertConversation(payload.conversation);
      return payload.conversation;
    } catch {
      onRollback();
      if (mountedRef.current) {
        setError(t('chat.errors.updateConversation'));
      }
      return null;
    } finally {
      if (mountedRef.current && busyConversationIdRef.current === id) {
        setBusyConversationId(null);
      }
    }
  }

  async function setMode(mode: ChatMode): Promise<void> {
    const previousMode = activeModeRef.current;
    setActiveMode(mode);

    const current = activeConversationRef.current;
    if (current === null || current.mode === mode || isStreamingRef.current) {
      return;
    }

    const previousConversation: ChatConversationDto = { ...current };
    upsertConversation({ ...current, mode });

    await patchConversation(current.id, { mode }, () => {
      if (activeConversationRef.current?.id === current.id) {
        setActiveMode(previousMode);
      }
      upsertConversation(previousConversation);
    });
  }

  async function renameConversation(id: string, title: string): Promise<void> {
    const trimmed = title.trim();
    if (trimmed === '') {
      return;
    }
    const existing = conversationsRef.current.find((item) => item.id === id);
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
    const existing = conversationsRef.current.find((item) => item.id === id);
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
    const existing = conversationsRef.current.find((item) => item.id === id);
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
    setError(null);

    if (activeConversationRef.current?.id === id) {
      abortCreation();
      abortSelection();
      resetStreamingState(id);
    }

    setBusyConversationId(id);

    try {
      const response = await fetch(`/chat/conversations/${encodeURIComponent(id)}`, {
        method: 'DELETE',
        credentials: 'same-origin',
        headers: buildHeaders('application/json'),
      });

      if (!response.ok) {
        const message = await readResponseError(response, t('chat.errors.deleteConversation'));
        if (mountedRef.current) {
          setError(message);
        }
        return false;
      }

      const payload = (await response.json()) as ChatDeleteConversationResponse;
      if (!payload.deleted) {
        if (mountedRef.current) {
          setError(t('chat.errors.deleteConversation'));
        }
        return false;
      }

      setConversations((prev) => prev.filter((item) => item.id !== id));
      if (activeConversationRef.current?.id === id) {
        setActiveConversation(null);
        setMessages([]);
        setLastFailedPrompt(null);
      }
      return true;
    } catch {
      if (mountedRef.current) {
        setError(t('chat.errors.deleteConversation'));
      }
      return false;
    } finally {
      if (mountedRef.current && busyConversationIdRef.current === id) {
        setBusyConversationId(null);
      }
    }
  }

  function applyDonePayload(payload: ChatSendDonePayload, tempUserId: string): void {
    upsertConversation(payload.conversation);
    replaceOptimisticUserMessage(tempUserId, payload.userMessage);
    upsertMessage(payload.assistantMessage);
    setStreamingContent('');
    setStreamingStatus('');
  }

  async function sendMessage(rawContent: string, modeOverride?: ChatMode): Promise<void> {
    const trimmed = rawContent.trim();
    if (trimmed === '' || isStreamingRef.current || isCreatingConversationRef.current) {
      return;
    }

    const effectiveMode = modeOverride ?? activeModeRef.current;
    setError(null);
    setLastFailedPrompt(null);

    let conversation = activeConversationRef.current;
    if (conversation === null) {
      setIsStreaming(true);
      setStreamingStatus(
        effectiveMode === 'support'
          ? t('chat.thread.streamingSupport')
          : t('chat.thread.streamingDefault'),
      );
      const creationPromise = createConversation(effectiveMode);
      const thisCreateSeq = createSequenceRef.current;
      const created = await creationPromise;
      if (thisCreateSeq !== createSequenceRef.current) {
        return;
      }
      if (created === null) {
        setIsStreaming(false);
        setStreamingStatus('');
        setLastFailedPrompt(trimmed);
        return;
      }
      if (activeConversationRef.current?.id !== created.id) {
        setIsStreaming(false);
        setStreamingStatus('');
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
    streamSequenceRef.current += 1;
    const thisStreamSeq = streamSequenceRef.current;
    const controller = new AbortController();
    streamAbortControllerRef.current = controller;

    setMessages((prev) => [...prev, optimisticUser]);
    setIsStreaming(true);
    setBusyConversationId(conversationId);
    setStreamingContent('');
    setStreamingStatus(
      effectiveMode === 'support'
        ? t('chat.thread.streamingSupport')
        : t('chat.thread.streamingDefault'),
    );

    let userMessageConfirmed = false;
    let sawDoneEvent = false;
    let sawErrorEvent = false;

    const handleSseEvent = (sse: SseEvent): void => {
      if (thisStreamSeq !== streamSequenceRef.current) {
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
          setStreamingStatus(payload.label);
        }
        return;
      }

      if (sse.event === 'delta') {
        const payload = parseJsonSafe<{ content?: unknown }>(sse.data);
        if (payload !== null && typeof payload.content === 'string') {
          const chunk = payload.content;
          setStreamingContent((prev) => prev + chunk);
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
        setError(serverMessage ?? t('chat.errors.sendMessage'));
        setLastFailedPrompt(trimmed);
        if (!userMessageConfirmed) {
          removeMessageById(tempUserId);
        }
        setStreamingStatus('');
        setStreamingContent('');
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

      if (thisStreamSeq !== streamSequenceRef.current) {
        return;
      }

      if (!response.ok) {
        const errorMessage = await readResponseError(response, t('chat.errors.sendMessage'));
        if (thisStreamSeq !== streamSequenceRef.current) {
          return;
        }
        if (!userMessageConfirmed) {
          removeMessageById(tempUserId);
        }
        setLastFailedPrompt(trimmed);
        setError(errorMessage);
        return;
      }

      const contentType = response.headers.get('content-type') ?? '';
      if (contentType.includes('text/event-stream') && response.body !== null) {
        const reader = response.body.getReader();
        const decoder = new TextDecoder('utf-8');
        let buffer = '';
        let trailingCr = '';

        while (true) {
          if (thisStreamSeq !== streamSequenceRef.current) {
            await reader.cancel().catch(() => undefined);
            break;
          }
          const { done, value } = await reader.read();
          if (done || thisStreamSeq !== streamSequenceRef.current) {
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
            if (sawErrorEvent || thisStreamSeq !== streamSequenceRef.current) {
              break;
            }
            separatorIndex = buffer.indexOf('\n\n');
          }

          if (sawErrorEvent || thisStreamSeq !== streamSequenceRef.current) {
            await reader.cancel().catch(() => undefined);
            break;
          }
        }

        if (!sawErrorEvent && thisStreamSeq === streamSequenceRef.current) {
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
            if (sawErrorEvent || thisStreamSeq !== streamSequenceRef.current) {
              break;
            }
          }
        }

        if (!sawDoneEvent && !sawErrorEvent && thisStreamSeq === streamSequenceRef.current) {
          const partial = streamingContentRef.current;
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
            setLastFailedPrompt(trimmed);
          } else {
            setLastFailedPrompt(trimmed);
          }
          setError(t('chat.errors.sendMessage'));
        }
      } else {
        const payload = (await response.json()) as ChatSendDonePayload;
        if (thisStreamSeq !== streamSequenceRef.current) {
          return;
        }
        userMessageConfirmed = true;
        applyDonePayload(payload, tempUserId);
      }
    } catch (err) {
      if (thisStreamSeq !== streamSequenceRef.current) {
        return;
      }
      if (isAbortError(err) || controller.signal.aborted) {
        const partial = streamingContentRef.current;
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
        setLastFailedPrompt(trimmed);
        setError(t('chat.errors.sendMessage'));
      }
    } finally {
      if (thisStreamSeq === streamSequenceRef.current) {
        streamAbortControllerRef.current = null;
        setIsStreaming(false);
        setStreamingStatus('');
        setStreamingContent('');
        if (busyConversationIdRef.current === conversationId) {
          setBusyConversationId(null);
        }
      }
    }
  }

  async function retryLastMessage(): Promise<void> {
    const prompt = lastFailedPromptRef.current;
    if (
      prompt === null ||
      prompt.trim() === '' ||
      isStreamingRef.current ||
      isCreatingConversationRef.current
    ) {
      return;
    }
    setError(null);
    await sendMessage(prompt);
  }

  async function submitFeedback(messageId: string, rating: ChatFeedbackRating): Promise<void> {
    if (messageId.startsWith('temp-') || feedbackPendingIdRef.current !== null) {
      return;
    }

    const current = messagesRef.current.find((item) => item.id === messageId);
    if (current === undefined) {
      return;
    }

    const targetConversationId = activeConversationRef.current?.id;
    const previousRating: ChatFeedbackRating = current.metadata.feedback ?? null;
    const nextRating: ChatFeedbackRating =
      rating === null ? null : previousRating === rating ? null : rating;

    const rollbackRating = (): void => {
      if (activeConversationRef.current?.id !== targetConversationId) {
        return;
      }
      setMessages((prev) => {
        const index = prev.findIndex((item) => item.id === messageId);
        if (index === -1) {
          return prev;
        }
        const target = prev[index];
        if (target === undefined) {
          return prev;
        }
        const next = [...prev];
        next[index] = {
          ...target,
          metadata: { ...target.metadata, feedback: previousRating },
        };
        return next;
      });
    };

    setMessages((prev) => {
      const index = prev.findIndex((item) => item.id === messageId);
      if (index === -1) {
        return prev;
      }
      const target = prev[index];
      if (target === undefined) {
        return prev;
      }
      const next = [...prev];
      next[index] = {
        ...target,
        metadata: { ...target.metadata, feedback: nextRating },
      };
      return next;
    });

    setFeedbackPendingId(messageId);
    setError(null);

    try {
      const response = await fetch(`/chat/messages/${encodeURIComponent(messageId)}/feedback`, {
        method: 'POST',
        credentials: 'same-origin',
        headers: buildHeaders('application/json', true),
        body: JSON.stringify({ rating: nextRating }),
      });

      if (!response.ok) {
        rollbackRating();
        const errorMessage = await readResponseError(response, t('chat.errors.feedback'));
        if (
          activeConversationRef.current?.id === targetConversationId &&
          mountedRef.current
        ) {
          setError(errorMessage);
        }
        return;
      }

      const payload = (await response.json()) as ChatFeedbackResponse;
      if (
        activeConversationRef.current?.id === payload.message.conversationId &&
        messagesRef.current.some((item) => item.id === payload.message.id)
      ) {
        upsertMessage(payload.message);
      }
    } catch {
      rollbackRating();
      if (
        activeConversationRef.current?.id === targetConversationId &&
        mountedRef.current
      ) {
        setError(t('chat.errors.feedback'));
      }
    } finally {
      setFeedbackPendingId((prev) => (prev === messageId ? null : prev));
    }
  }

  const shouldAutoLoad =
    options.autoLoad === true ||
    (options.autoLoad === undefined && options.initialConversations === undefined);

  useEffect(() => {
    mountedRef.current = true;

    if (shouldAutoLoad) {
      void loadConversations();
    }

    return () => {
      mountedRef.current = false;
      streamSequenceRef.current += 1;
      abortCreation();
      abortStream();
      abortSelection();
    };
    // Mount-only lifecycle: every function above reads refs, never render values.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  return {
    conversations,
    sortedConversations,
    activeConversation,
    activeConversationRef,
    messages,
    suggestions,
    suggestionsRef,
    filteredSuggestions,
    activeMode,
    responderName,
    isLoadingConversations,
    isLoadingMessages,
    isStreaming,
    streamingStatus,
    streamingStatusRef,
    streamingContent,
    busyConversationId,
    feedbackPendingId,
    feedbackPendingIdRef,
    error,
    errorRef,
    lastFailedPrompt,
    hasLoaded,
    hasLoadedRef,
    setConversations,
    setSuggestions,
    setMessages,
    setActiveConversation,
    setActiveMode,
    setConversationError,
    loadConversations,
    createConversation,
    startNewConversation,
    selectConversation,
    setMode,
    renameConversation,
    togglePinConversation,
    setConversationStatus,
    /** Rename/pin/status updates with optimistic rollback (alias of `patchConversation`). */
    updateConversation: patchConversation,
    deleteConversation,
    sendMessage,
    retryLastMessage,
    stopStreaming,
    submitFeedback,
    clearError,
  };
}

export type UseChatReturn = ReturnType<typeof useChat>;
