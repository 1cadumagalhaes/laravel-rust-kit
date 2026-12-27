import { Head } from '@inertiajs/react';
import ChatShell from '@/components/chat/ChatShell';
import AppLayout from '@/layouts/AppLayout';
import { useChatI18n } from '@/lib/i18n-chat';
import type { ChatIndexPageProps } from '@/types/chat';

export default function ChatIndex(props: ChatIndexPageProps) {
  const { t } = useChatI18n();

  return (
    <>
      <Head title={t('chat.pageTitle')} />

      <AppLayout>
        <ChatShell
          initialConversations={props.conversations ?? []}
          initialActiveConversation={props.activeConversation ?? null}
          initialMessages={props.messages ?? []}
          initialSuggestions={props.suggestions ?? []}
          defaultMode={props.defaultMode ?? 'assistant'}
          responderName={props.responderName ?? ''}
        />
      </AppLayout>
    </>
  );
}
