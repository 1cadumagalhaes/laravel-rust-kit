<script setup lang="ts">
import { CheckCircle2, Info, Loader2, Mail, Send, TriangleAlert } from 'lucide-vue-next';
import Alert from '@/components/ui/Alert.vue';
import AlertDescription from '@/components/ui/AlertDescription.vue';
import Badge from '@/components/ui/Badge.vue';
import Button from '@/components/ui/Button.vue';
import Dialog from '@/components/ui/Dialog.vue';
import Input from '@/components/ui/Input.vue';
import Label from '@/components/ui/Label.vue';
import { useI18n } from '@/composables/useI18n';
import type { SendTestEmailResultDto } from '@/types/admin';

const open = defineModel<boolean>('open', { default: false });
const recipient = defineModel<string>('recipient', { default: '' });

const props = defineProps<{
  activeDriverLabel: string;
  templateLabel: string;
  selectedLocale: string;
  dirty: boolean;
  sending: boolean;
  testResult: SendTestEmailResultDto | null;
  testError: string;
}>();

const emit = defineEmits<{
  send: [];
}>();

const { t } = useI18n();
</script>

<template>
  <Dialog
    v-model:open="open"
    :title="t('admin.mail.studio.testDialogTitle')"
    :description="t('admin.mail.studio.testDialogDescription')"
  >
    <div class="grid gap-4">
      <div class="flex flex-wrap items-center gap-2">
        <Badge variant="outline" class="gap-1.5 px-2.5 py-1 text-xs font-medium">
          <Mail class="size-3.5 text-muted-foreground" aria-hidden="true" />
          {{ t('admin.mail.driverLabel') }}: {{ props.activeDriverLabel }}
        </Badge>
        <Badge variant="secondary" class="px-2.5 py-1 text-xs font-medium">
          {{
            t('admin.mail.studio.testTemplateMeta', {
              template: props.templateLabel,
              locale: props.selectedLocale,
            })
          }}
        </Badge>
      </div>

      <Alert v-if="props.dirty" variant="info" role="status">
        <Info class="mt-0.5 size-4 shrink-0 text-info" aria-hidden="true" />
        <AlertDescription class="text-xs text-foreground/90">
          {{ t('admin.mail.studio.testDraftNotice') }}
        </AlertDescription>
      </Alert>

      <Alert v-if="props.testError" id="mail-test-error" variant="destructive" role="alert">
        <TriangleAlert class="mt-0.5 size-4 shrink-0 text-destructive" aria-hidden="true" />
        <AlertDescription class="text-foreground/90">{{ props.testError }}</AlertDescription>
      </Alert>

      <Alert v-if="props.testResult" variant="success" role="status">
        <CheckCircle2 class="mt-0.5 size-4 shrink-0 text-success" aria-hidden="true" />
        <div class="grid gap-1">
          <AlertDescription class="text-foreground/90">
            {{
              t('admin.mail.testSentSuccess', {
                to: props.testResult.to,
                subject: props.testResult.subject,
              })
            }}
          </AlertDescription>
          <p
            v-if="props.testResult.messageId && props.testResult.messageId.trim() !== ''"
            class="break-all font-mono text-xs text-muted-foreground"
          >
            {{ t('admin.mail.testMessageId', { id: props.testResult.messageId }) }}
          </p>
        </div>
      </Alert>

      <form
        id="mail-studio-test-form"
        class="grid gap-2"
        novalidate
        @submit.prevent="emit('send')"
      >
        <Label for="mail-test-to">{{ t('admin.mail.testRecipientLabel') }}</Label>
        <Input
          id="mail-test-to"
          v-model="recipient"
          type="email"
          inputmode="email"
          name="to"
          :placeholder="t('admin.mail.testRecipientPlaceholder')"
          autocomplete="email"
          :aria-invalid="props.testError ? 'true' : undefined"
          :aria-describedby="props.testError ? 'mail-test-error' : undefined"
        />
      </form>
    </div>

    <template #footer>
      <Button variant="outline" @click="open = false">
        {{ t('admin.mail.studio.testCancel') }}
      </Button>
      <Button type="submit" form="mail-studio-test-form" :disabled="props.sending">
        <Loader2 v-if="props.sending" class="size-4 animate-spin" aria-hidden="true" />
        <Send v-else class="size-4" aria-hidden="true" />
        {{ props.sending ? t('admin.mail.testSending') : t('admin.mail.testSendButton') }}
      </Button>
    </template>
  </Dialog>
</template>
