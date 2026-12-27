import { useCallback, useMemo } from 'react';
import type { LocaleDto } from '@/types/generated';
import { useShell } from '@/hooks/useShell';
import { formatDate as formatShellDate } from '@/lib/i18n';

/**
 * Standalone English and Brazilian Portuguese message catalogs for the
 * dual-mode chat UI (`Assistente da Plataforma` + `Suporte do Workspace`).
 *
 * Kept independent from `lib/i18n.ts` to avoid editing the core shell catalog.
 */
export const chatEnMessages: Readonly<Record<string, string>> = {
  // Navigation & page shell
  'chat.navLabel': 'Chat',
  'chat.supportNavLabel': 'Support',
  'chat.pageTitle': 'Chat',
  'chat.pageDescription': 'Switch between the platform assistant and workspace support in one place.',

  // Modes
  'chat.modes.label': 'Chat mode',
  'chat.modes.assistant': 'Platform Assistant',
  'chat.modes.assistantShort': 'Assistant',
  'chat.modes.assistantDesc': 'Answers questions about your workspace, metrics, and platform features.',
  'chat.modes.support': 'Workspace Support',
  'chat.modes.supportShort': 'Support',
  'chat.modes.supportDesc': 'Helps troubleshoot billing, permissions, and account issues with ticket context.',

  // Sidebar
  'chat.sidebar.title': 'Conversations',
  'chat.sidebar.open': 'Open conversations menu',
  'chat.sidebar.close': 'Close conversations menu',
  'chat.sidebar.newConversation': 'New conversation',
  'chat.sidebar.searchLabel': 'Search conversations',
  'chat.sidebar.searchPlaceholder': 'Search conversations…',
  'chat.sidebar.clearSearch': 'Clear search',
  'chat.sidebar.pinned': 'Pinned',
  'chat.sidebar.recent': 'Recent',
  'chat.sidebar.empty': 'No conversations yet',
  'chat.sidebar.emptyHint': 'Start a new conversation to ask the assistant or contact support.',
  'chat.sidebar.noMatches': 'No conversations match your search.',
  'chat.sidebar.resetSearch': 'Reset search',
  'chat.sidebar.loading': 'Loading conversations…',
  'chat.sidebar.messageCountOne': '{count} message',
  'chat.sidebar.messageCount': '{count} messages',
  'chat.sidebar.actionsLabel': 'Conversation actions',
  'chat.sidebar.pin': 'Pin conversation',
  'chat.sidebar.unpin': 'Unpin conversation',
  'chat.sidebar.rename': 'Rename',
  'chat.sidebar.renameLabel': 'Conversation title',
  'chat.sidebar.saveRename': 'Save title',
  'chat.sidebar.cancelRename': 'Cancel rename',
  'chat.sidebar.delete': 'Delete',
  'chat.sidebar.deleteTitle': 'Delete conversation',
  'chat.sidebar.deleteDescription': 'Delete "{title}"? This action cannot be undone.',
  'chat.sidebar.confirmDelete': 'Delete conversation',
  'chat.sidebar.cancelDelete': 'Cancel',
  'chat.sidebar.untitled': 'Untitled conversation',

  // Thread
  'chat.thread.regionLabel': 'Chat messages',
  'chat.thread.loading': 'Loading messages…',
  'chat.thread.emptyAssistantTitle': 'How can the assistant help today?',
  'chat.thread.emptyAssistantDesc': 'Ask about your workspace setup, recent activity, or how to use platform features.',
  'chat.thread.emptySupportTitle': 'Need help from workspace support?',
  'chat.thread.emptySupportDesc': 'Describe an issue with billing, access, or configuration and we will guide you through it.',
  'chat.thread.suggestionsLabel': 'Suggested prompts',
  'chat.thread.streamingDefault': 'Checking workspace context…',
  'chat.thread.streamingSupport': 'Reviewing workspace support context…',
  'chat.thread.scrollToBottom': 'Scroll to latest message',
  'chat.thread.retry': 'Retry',
  'chat.thread.dismissError': 'Dismiss error',

  // Message
  'chat.message.you': 'You',
  'chat.message.system': 'System',
  'chat.message.copy': 'Copy message',
  'chat.message.copied': 'Copied',
  'chat.message.copyCode': 'Copy code',
  'chat.message.codeCopied': 'Code copied',
  'chat.message.codeBlock': 'Code snippet',
  'chat.message.feedbackUp': 'Mark response as helpful',
  'chat.message.feedbackDown': 'Mark response as not helpful',
  'chat.message.sourcesLabel': 'Sources',
  'chat.message.actionsLabel': 'Suggested actions',
  'chat.message.ticketLabel': 'Ticket {ref}',

  // Composer
  'chat.composer.label': 'Message',
  'chat.composer.placeholderAssistant': 'Ask the platform assistant…',
  'chat.composer.placeholderSupport': 'Describe your workspace support issue…',
  'chat.composer.send': 'Send message',
  'chat.composer.stop': 'Stop generating',
  'chat.composer.stopShort': 'Stop',
  'chat.composer.hint': 'Enter to send, Shift+Enter for a new line.',
  'chat.composer.charCount': '{count} / {max}',
  'chat.composer.tooLong': 'Messages cannot exceed {max} characters.',

  // Floating widget
  'chat.widget.open': 'Open chat',
  'chat.widget.close': 'Close chat',
  'chat.widget.title': 'Chat',
  'chat.widget.description': 'Quick access to the platform assistant and workspace support.',
  'chat.widget.openFullScreen': 'Open full screen',
  'chat.widget.conversationsMenu': 'Conversations menu',

  // Errors
  'chat.errors.loadConversations': 'Could not load conversations. Try again.',
  'chat.errors.loadMessages': 'Could not load messages for this conversation. Try again.',
  'chat.errors.createConversation': 'Could not start a new conversation. Try again.',
  'chat.errors.updateConversation': 'Could not update this conversation. Try again.',
  'chat.errors.deleteConversation': 'Could not delete this conversation. Try again.',
  'chat.errors.sendMessage': 'Could not send your message. Try again.',
  'chat.errors.feedback': 'Could not save your feedback. Try again.',

  // Default fallback suggestions
  'chat.suggestions.assistant1Label': 'Summarize workspace setup',
  'chat.suggestions.assistant1Prompt': 'Give me a quick summary of my current workspace setup and next recommended steps.',
  'chat.suggestions.assistant2Label': 'Explore key features',
  'chat.suggestions.assistant2Prompt': 'What platform features can help my team collaborate more effectively?',
  'chat.suggestions.support1Label': 'Review billing or invoices',
  'chat.suggestions.support1Prompt': 'Where can I review my workspace subscription, plan limits, and recent invoices?',
  'chat.suggestions.support2Label': 'Check member permissions',
  'chat.suggestions.support2Prompt': 'A teammate cannot access a workspace page. How should I check their role and permissions?',
};

export const chatPtBrMessages: Readonly<Record<string, string>> = {
  // Navigation & page shell
  'chat.navLabel': 'Chat',
  'chat.supportNavLabel': 'Suporte',
  'chat.pageTitle': 'Chat',
  'chat.pageDescription': 'Alterne entre o assistente da plataforma e o suporte do workspace em um só lugar.',

  // Modes
  'chat.modes.label': 'Modo do chat',
  'chat.modes.assistant': 'Assistente da Plataforma',
  'chat.modes.assistantShort': 'Assistente',
  'chat.modes.assistantDesc': 'Responde dúvidas sobre o seu workspace, métricas e recursos da plataforma.',
  'chat.modes.support': 'Suporte do Workspace',
  'chat.modes.supportShort': 'Suporte',
  'chat.modes.supportDesc': 'Ajuda a resolver problemas de cobrança, permissões e conta com contexto de chamado.',

  // Sidebar
  'chat.sidebar.title': 'Conversas',
  'chat.sidebar.open': 'Abrir menu de conversas',
  'chat.sidebar.close': 'Fechar menu de conversas',
  'chat.sidebar.newConversation': 'Nova conversa',
  'chat.sidebar.searchLabel': 'Buscar conversas',
  'chat.sidebar.searchPlaceholder': 'Buscar conversas…',
  'chat.sidebar.clearSearch': 'Limpar busca',
  'chat.sidebar.pinned': 'Fixadas',
  'chat.sidebar.recent': 'Recentes',
  'chat.sidebar.empty': 'Nenhuma conversa ainda',
  'chat.sidebar.emptyHint': 'Inicie uma nova conversa para falar com o assistente ou o suporte.',
  'chat.sidebar.noMatches': 'Nenhuma conversa encontrada para a busca.',
  'chat.sidebar.resetSearch': 'Limpar filtro',
  'chat.sidebar.loading': 'Carregando conversas…',
  'chat.sidebar.messageCountOne': '{count} mensagem',
  'chat.sidebar.messageCount': '{count} mensagens',
  'chat.sidebar.actionsLabel': 'Ações da conversa',
  'chat.sidebar.pin': 'Fixar conversa',
  'chat.sidebar.unpin': 'Desafixar conversa',
  'chat.sidebar.rename': 'Renomear',
  'chat.sidebar.renameLabel': 'Título da conversa',
  'chat.sidebar.saveRename': 'Salvar título',
  'chat.sidebar.cancelRename': 'Cancelar renomeação',
  'chat.sidebar.delete': 'Excluir',
  'chat.sidebar.deleteTitle': 'Excluir conversa',
  'chat.sidebar.deleteDescription': 'Excluir "{title}"? Esta ação não pode ser desfeita.',
  'chat.sidebar.confirmDelete': 'Excluir conversa',
  'chat.sidebar.cancelDelete': 'Cancelar',
  'chat.sidebar.untitled': 'Conversa sem título',

  // Thread
  'chat.thread.regionLabel': 'Mensagens do chat',
  'chat.thread.loading': 'Carregando mensagens…',
  'chat.thread.emptyAssistantTitle': 'Como o assistente pode ajudar você hoje?',
  'chat.thread.emptyAssistantDesc': 'Pergunte sobre a configuração do workspace, atividades recentes ou recursos da plataforma.',
  'chat.thread.emptySupportTitle': 'Precisa de ajuda do suporte do workspace?',
  'chat.thread.emptySupportDesc': 'Descreva um problema de cobrança, acesso ou configuração que ajudamos você a resolver.',
  'chat.thread.suggestionsLabel': 'Sugestões rápidas',
  'chat.thread.streamingDefault': 'Consultando contexto do workspace...',
  'chat.thread.streamingSupport': 'Verificando contexto de suporte do workspace...',
  'chat.thread.scrollToBottom': 'Ir para a mensagem mais recente',
  'chat.thread.retry': 'Tentar novamente',
  'chat.thread.dismissError': 'Dispensar erro',

  // Message
  'chat.message.you': 'Você',
  'chat.message.system': 'Sistema',
  'chat.message.copy': 'Copiar mensagem',
  'chat.message.copied': 'Copiado',
  'chat.message.copyCode': 'Copiar código',
  'chat.message.codeCopied': 'Código copiado',
  'chat.message.codeBlock': 'Trecho de código',
  'chat.message.feedbackUp': 'Marcar resposta como útil',
  'chat.message.feedbackDown': 'Marcar resposta como não útil',
  'chat.message.sourcesLabel': 'Fontes',
  'chat.message.actionsLabel': 'Ações sugeridas',
  'chat.message.ticketLabel': 'Chamado {ref}',

  // Composer
  'chat.composer.label': 'Mensagem',
  'chat.composer.placeholderAssistant': 'Pergunte ao assistente da plataforma…',
  'chat.composer.placeholderSupport': 'Descreva o problema do seu workspace…',
  'chat.composer.send': 'Enviar mensagem',
  'chat.composer.stop': 'Parar geração',
  'chat.composer.stopShort': 'Parar',
  'chat.composer.hint': 'Enter para enviar, Shift+Enter para nova linha.',
  'chat.composer.charCount': '{count} / {max}',
  'chat.composer.tooLong': 'As mensagens não podem ultrapassar {max} caracteres.',

  // Floating widget
  'chat.widget.open': 'Abrir chat',
  'chat.widget.close': 'Fechar chat',
  'chat.widget.title': 'Chat',
  'chat.widget.description': 'Acesso rápido ao assistente da plataforma e ao suporte do workspace.',
  'chat.widget.openFullScreen': 'Abrir tela cheia',
  'chat.widget.conversationsMenu': 'Menu de conversas',

  // Errors
  'chat.errors.loadConversations': 'Não foi possível carregar as conversas. Tente novamente.',
  'chat.errors.loadMessages': 'Não foi possível carregar as mensagens desta conversa. Tente novamente.',
  'chat.errors.createConversation': 'Não foi possível iniciar uma nova conversa. Tente novamente.',
  'chat.errors.updateConversation': 'Não foi possível atualizar esta conversa. Tente novamente.',
  'chat.errors.deleteConversation': 'Não foi possível excluir esta conversa. Tente novamente.',
  'chat.errors.sendMessage': 'Não foi possível enviar sua mensagem. Tente novamente.',
  'chat.errors.feedback': 'Não foi possível salvar sua avaliação. Tente novamente.',

  // Default fallback suggestions
  'chat.suggestions.assistant1Label': 'Resumir configuração do workspace',
  'chat.suggestions.assistant1Prompt': 'Faça um resumo rápido da configuração atual do meu workspace e dos próximos passos recomendados.',
  'chat.suggestions.assistant2Label': 'Explorar recursos principais',
  'chat.suggestions.assistant2Prompt': 'Quais recursos da plataforma ajudam minha equipe a colaborar melhor?',
  'chat.suggestions.support1Label': 'Revisar cobrança ou faturas',
  'chat.suggestions.support1Prompt': 'Onde posso revisar minha assinatura, os limites do plano e as faturas recentes do workspace?',
  'chat.suggestions.support2Label': 'Verificar permissões de membros',
  'chat.suggestions.support2Prompt': 'Uma pessoa da equipe não consegue acessar uma página do workspace. Como verifico o papel e as permissões dela?',
};

const FALLBACK_LOCALE: LocaleDto = {
  locale: 'en',
  fallbackLocale: 'en',
  timezone: 'UTC',
  availableLocales: ['en', 'pt-BR'],
};

const chatCatalogs: ReadonlyMap<string, Readonly<Record<string, string>>> = new Map([
  ['en', chatEnMessages],
  ['pt-br', chatPtBrMessages],
  ['pt', chatPtBrMessages],
]);

function normalizeLocaleTag(tag: string): string {
  return tag.trim().replace(/_/g, '-').toLowerCase();
}

function primarySubtag(normalizedTag: string): string {
  const dash = normalizedTag.indexOf('-');
  return dash === -1 ? normalizedTag : normalizedTag.slice(0, dash);
}

function lookupChatMessage(tag: string | null | undefined, key: string): string | undefined {
  if (!tag) {
    return undefined;
  }
  const normalized = normalizeLocaleTag(tag);
  if (normalized === '') {
    return undefined;
  }
  const exact = chatCatalogs.get(normalized)?.[key];
  if (exact !== undefined) {
    return exact;
  }
  const base = primarySubtag(normalized);
  if (base !== normalized) {
    return chatCatalogs.get(base)?.[key];
  }
  return undefined;
}

function interpolate(template: string, params?: Record<string, string | number>): string {
  if (!params) {
    return template;
  }
  return template.replace(/\{(\w+)\}/g, (match, token: string) => {
    const value = params[token];
    return value === undefined ? match : String(value);
  });
}

/**
 * Translate a chat catalog key using exact locale, primary subtag (`pt` ->
 * `pt-BR`), fallback locale, and finally English before returning the key.
 */
export function translateChat(
  locale: Pick<LocaleDto, 'locale' | 'fallbackLocale'> | string | null | undefined,
  key: string,
  params?: Record<string, string | number>,
): string {
  const activeLocale = typeof locale === 'string' ? locale : locale?.locale;
  const fallbackLocale = typeof locale === 'string' ? undefined : locale?.fallbackLocale;

  const template =
    lookupChatMessage(activeLocale, key) ??
    lookupChatMessage(fallbackLocale, key) ??
    chatEnMessages[key] ??
    key;

  return interpolate(template, params);
}

/**
 * Chat translation and date formatting bound to the current Inertia shell
 * locale, falling back to `FALLBACK_LOCALE` when the shell omits it.
 */
export function useChatI18n() {
  const { shell } = useShell();
  const locale: LocaleDto = shell.locale ?? FALLBACK_LOCALE;

  const t = useCallback(
    (key: string, params?: Record<string, string | number>): string =>
      translateChat(locale, key, params),
    [locale],
  );

  const formatDate = useCallback(
    (iso: string | null | undefined, options?: Intl.DateTimeFormatOptions): string =>
      formatShellDate(iso, locale, options),
    [locale],
  );

  return useMemo(() => ({ locale, t, formatDate }), [locale, t, formatDate]);
}
