/**
 * Contract B (camelCase) DTOs and API payload types for the dual-mode
 * streaming chat feature (`assistant` + `support`).
 */

export type ChatMode = 'assistant' | 'support';

export type ChatStatus = 'open' | 'resolved' | 'archived';

export type ChatRole = 'user' | 'assistant' | 'system';

export type ChatFeedbackRating = 'up' | 'down' | null;

export interface ChatActionLinkDto {
  label: string;
  href: string;
}

export interface ChatMessageMetadataDto {
  mode?: ChatMode | null;
  sources?: string[];
  actionLinks?: ChatActionLinkDto[];
  ticketRef?: string | null;
  feedback?: ChatFeedbackRating;
}

export interface ChatConversationDto {
  id: string;
  accountId: string;
  userId: string;
  title: string;
  mode: ChatMode;
  status: ChatStatus;
  pinned: boolean;
  messageCount: number;
  lastMessagePreview?: string | null;
  createdAt: string;
  updatedAt: string;
}

export interface ChatMessageDto {
  id: string;
  conversationId: string;
  role: ChatRole;
  content: string;
  metadata: ChatMessageMetadataDto;
  createdAt: string;
}

export interface ChatSuggestionDto {
  id: string;
  mode: ChatMode;
  label: string;
  prompt: string;
}

export interface ChatIndexPageProps {
  conversations: ChatConversationDto[];
  activeConversation?: ChatConversationDto | null;
  messages: ChatMessageDto[];
  suggestions: ChatSuggestionDto[];
  defaultMode: ChatMode;
  responderName: string;
}

export interface CreateConversationPayload {
  mode: ChatMode;
  title?: string;
}

export interface UpdateConversationPayload {
  title?: string;
  pinned?: boolean;
  status?: ChatStatus;
  mode?: ChatMode;
}

export interface SendMessagePayload {
  content: string;
  mode?: ChatMode;
}

export interface ChatConversationsResponse {
  conversations: ChatConversationDto[];
  suggestions: ChatSuggestionDto[];
}

export interface ChatConversationResponse {
  conversation: ChatConversationDto;
}

export interface ChatMessagesResponse {
  conversation: ChatConversationDto;
  messages: ChatMessageDto[];
}

export interface ChatDeleteConversationResponse {
  deleted: boolean;
  id: string;
}

export interface ChatSendDonePayload {
  conversation: ChatConversationDto;
  userMessage: ChatMessageDto;
  assistantMessage: ChatMessageDto;
}

export interface ChatFeedbackResponse {
  message: ChatMessageDto;
}
