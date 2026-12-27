<script lang="ts">
  import { CheckCircle2, Info, LoaderCircle, Mail, Send, TriangleAlert } from '@lucide/svelte';
  import Alert from '@/components/ui/Alert.svelte';
  import AlertDescription from '@/components/ui/AlertDescription.svelte';
  import Badge from '@/components/ui/Badge.svelte';
  import Button from '@/components/ui/Button.svelte';
  import Dialog from '@/components/ui/Dialog.svelte';
  import Input from '@/components/ui/Input.svelte';
  import Label from '@/components/ui/Label.svelte';
  import { useI18n } from '@/lib/i18n.svelte';
  import type { SendTestEmailResultDto } from '@/types/admin';

  interface Props {
    open?: boolean;
    recipient?: string;
    activeDriverLabel: string;
    templateLabel: string;
    selectedLocale: string;
    dirty: boolean;
    sending: boolean;
    testResult: SendTestEmailResultDto | null;
    testError: string;
    onSend: () => void;
  }

  let {
    open = $bindable(false),
    recipient = $bindable(''),
    activeDriverLabel,
    templateLabel,
    selectedLocale,
    dirty,
    sending,
    testResult,
    testError,
    onSend,
  }: Props = $props();

  const i18n = useI18n();
  const t = i18n.t;
</script>

<Dialog
  bind:open
  title={t('admin.mail.studio.testDialogTitle')}
  description={t('admin.mail.studio.testDialogDescription')}
>
  <div class="grid gap-4">
    <div class="flex flex-wrap items-center gap-2">
      <Badge variant="outline" class="gap-1.5 px-2.5 py-1 text-xs font-medium">
        <Mail class="size-3.5 text-muted-foreground" aria-hidden="true" />
        {t('admin.mail.activeDriverLabel')}: {activeDriverLabel}
      </Badge>
      <Badge variant="secondary" class="px-2.5 py-1 text-xs font-medium">
        {t('admin.mail.studio.testTemplateMeta', {
          template: templateLabel,
          locale: selectedLocale,
        })}
      </Badge>
    </div>

    {#if dirty}
      <Alert variant="info" role="status">
        <Info class="mt-0.5 size-4 shrink-0 text-info" aria-hidden="true" />
        <AlertDescription class="text-xs text-foreground/90">
          {t('admin.mail.studio.testDraftNotice')}
        </AlertDescription>
      </Alert>
    {/if}

    {#if testError}
      <Alert id="mail-test-error" variant="destructive" role="alert">
        <TriangleAlert class="mt-0.5 size-4 shrink-0 text-destructive" aria-hidden="true" />
        <AlertDescription class="text-foreground/90">{testError}</AlertDescription>
      </Alert>
    {/if}

    {#if testResult}
      <Alert variant="success" role="status">
        <CheckCircle2 class="mt-0.5 size-4 shrink-0 text-success" aria-hidden="true" />
        <div class="grid gap-1">
          <AlertDescription class="text-foreground/90">
            {t('admin.mail.testSuccess', {
              to: testResult.to,
              subject: testResult.subject,
            })}
          </AlertDescription>
          {#if testResult.messageId && testResult.messageId.trim() !== ''}
            <p class="break-all font-mono text-xs text-muted-foreground">
              {t('admin.mail.testMessageId', { id: testResult.messageId })}
            </p>
          {/if}
        </div>
      </Alert>
    {/if}

    <form
      id="mail-studio-test-form"
      class="grid gap-2"
      novalidate
      onsubmit={(event) => {
        event.preventDefault();
        onSend();
      }}
    >
      <Label for="mail-test-to">{t('admin.mail.testEmailLabel')}</Label>
      <Input
        id="mail-test-to"
        bind:value={recipient}
        type="email"
        inputmode="email"
        name="to"
        placeholder={t('admin.mail.testEmailPlaceholder')}
        autocomplete="email"
        aria-invalid={testError ? 'true' : undefined}
        aria-describedby={testError ? 'mail-test-error' : undefined}
      />
    </form>
  </div>

  {#snippet footer()}
    <Button
      variant="outline"
      onclick={() => {
        open = false;
      }}
    >
      {t('admin.mail.studio.testCancel')}
    </Button>
    <Button type="submit" form="mail-studio-test-form" disabled={sending}>
      {#if sending}
        <LoaderCircle class="size-4 animate-spin" aria-hidden="true" />
      {:else}
        <Send class="size-4" aria-hidden="true" />
      {/if}
      {sending ? t('admin.mail.testSending') : t('admin.mail.testSend')}
    </Button>
  {/snippet}
</Dialog>
