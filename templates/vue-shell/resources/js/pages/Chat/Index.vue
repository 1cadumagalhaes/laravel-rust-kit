<script setup lang="ts">
import { Head } from '@inertiajs/vue3';
import ChatShell from '@/components/chat/ChatShell.vue';
import AppLayout from '@/layouts/AppLayout.vue';
import { useChatI18n } from '@/lib/i18n-chat';
import type { ChatIndexPageProps } from '@/types/chat';

const props = defineProps<ChatIndexPageProps>();
const { t } = useChatI18n();
</script>

<template>
  <Head :title="t('chat.pageTitle')" />

  <AppLayout>
    <ChatShell
      :initial-conversations="props.conversations ?? []"
      :initial-active-conversation="props.activeConversation ?? null"
      :initial-messages="props.messages ?? []"
      :initial-suggestions="props.suggestions ?? []"
      :default-mode="props.defaultMode ?? 'assistant'"
      :responder-name="props.responderName ?? ''"
    />
  </AppLayout>
</template>
