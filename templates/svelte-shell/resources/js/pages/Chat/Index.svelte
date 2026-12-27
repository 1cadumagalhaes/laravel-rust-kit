<script lang="ts">
  import ChatShell from '@/components/chat/ChatShell.svelte';
  import AppLayout from '@/layouts/AppLayout.svelte';
  import { useChatI18n } from '@/lib/i18n-chat';
  import type { ChatIndexPageProps } from '@/types/chat';

  let {
    conversations = [],
    activeConversation = null,
    messages = [],
    suggestions = [],
    defaultMode = 'assistant',
    responderName = '',
  }: ChatIndexPageProps = $props();

  const { t } = useChatI18n();
</script>

<svelte:head>
  <title>{t('chat.pageTitle')}</title>
</svelte:head>

<AppLayout>
  <ChatShell
    initialConversations={conversations}
    initialActiveConversation={activeConversation}
    initialMessages={messages}
    initialSuggestions={suggestions}
    {defaultMode}
    {responderName}
  />
</AppLayout>
