<script lang="ts">
  import { untrack } from 'svelte';
  import { router } from '@inertiajs/svelte';
  import {
    CircleAlert,
    CircleCheck,
    Eye,
    LoaderCircle,
    Mail,
    RotateCcw,
    Save,
    Send,
    TriangleAlert,
  } from '@lucide/svelte';
  import AppLayout from '@/layouts/AppLayout.svelte';
  import Alert from '@/components/ui/Alert.svelte';
  import AlertDescription from '@/components/ui/AlertDescription.svelte';
  import AlertTitle from '@/components/ui/AlertTitle.svelte';
  import Badge from '@/components/ui/Badge.svelte';
  import Button from '@/components/ui/Button.svelte';
  import Card from '@/components/ui/Card.svelte';
  import CardContent from '@/components/ui/CardContent.svelte';
  import CardDescription from '@/components/ui/CardDescription.svelte';
  import CardHeader from '@/components/ui/CardHeader.svelte';
  import CardTitle from '@/components/ui/CardTitle.svelte';
  import Input from '@/components/ui/Input.svelte';
  import Label from '@/components/ui/Label.svelte';
  import Switch from '@/components/ui/Switch.svelte';
  import Tabs from '@/components/ui/Tabs.svelte';
  import type { TabItem } from '@/components/ui/types';
  import { useI18n } from '@/lib/i18n.svelte';
  import { useShell } from '@/lib/shell.svelte';
  import { isValidEmail } from '@/lib/validation';
  import { csrfHeaders, extractErrorMessage } from '@/lib/webauthn';
  import type {
    AdminMailPageProps,
    EmailTemplateDto,
    EmailTemplatePreviewDto,
    SendTestEmailResultDto,
  } from '@/types/admin';

  type Props = AdminMailPageProps & { mailDriver?: string | null };

  const SUBJECT_MAX_LENGTH = 200;
  const BODY_MAX_LENGTH = 32768;
  const FALLBACK_KEYS = [
    'welcome',
    'verify_email',
    'password_reset',
    'magic_link',
    'pwyw_delivery',
  ] as const;
  const FALLBACK_LOCALES = ['en', 'pt-BR'] as const;

  let {
    templates,
    supportedKeys,
    supportedLocales,
    mailDriver = null,
  }: Props = $props();

  const shell = useShell();
  const i18n = useI18n();
  const t = i18n.t;
  const formatDate = i18n.formatDate;

  const keys = $derived<string[]>(
    supportedKeys.length > 0 ? supportedKeys : [...FALLBACK_KEYS],
  );
  const locales = $derived<string[]>(
    supportedLocales.length > 0 ? supportedLocales : [...FALLBACK_LOCALES],
  );

  let localTemplates = $state<EmailTemplateDto[]>(untrack(() => [...templates]));
  $effect(() => {
    localTemplates = [...templates];
  });

  let selectedKey = $state<string>(untrack(() => supportedKeys[0] ?? FALLBACK_KEYS[0]));
  let selectedLocale = $state<string>(
    untrack(() => supportedLocales[0] ?? FALLBACK_LOCALES[0]),
  );

  const initialTemplate = untrack(
    () =>
      templates.find(
        (item) => item.templateKey === selectedKey && item.locale === selectedLocale,
      ) ?? null,
  );

  let subject = $state<string>(initialTemplate?.subject ?? '');
  let bodyMarkdown = $state<string>(initialTemplate?.bodyMarkdown ?? '');
  let enabled = $state<boolean>(initialTemplate?.enabled ?? true);

  let bodyTextarea = $state<HTMLTextAreaElement | null>(null);
  let textareaInteracted = false;

  let saving = $state(false);
  let saveFeedback = $state<{ variant: 'success' | 'destructive'; message: string } | null>(null);

  let preview = $state<EmailTemplatePreviewDto | null>(null);
  let previewLoading = $state(false);
  let previewError = $state<string | null>(null);
  let previewTab = $state<string>('html');
  let previewSeq = 0;

  let testTo = $state<string>(untrack(() => shell.user?.email ?? ''));
  let testSending = $state(false);
  let testFeedback = $state<{
    variant: 'success' | 'destructive';
    message: string;
    messageId: string | null;
  } | null>(null);

  const currentTemplate = $derived<EmailTemplateDto | null>(
    localTemplates.find(
      (item) => item.templateKey === selectedKey && item.locale === selectedLocale,
    ) ?? null,
  );

  const previewTabs = $derived<TabItem[]>([
    { value: 'html', label: t('admin.mail.previewTabHtml') },
    { value: 'text', label: t('admin.mail.previewTabText') },
  ]);

  const driverBadgeText = $derived(
    mailDriver && mailDriver.trim() !== ''
      ? `${t('admin.mail.activeDriverLabel')}: ${mailDriver}`
      : t('admin.mail.activeDriverConfigured'),
  );

  function isRecord(value: unknown): value is Record<string, unknown> {
    return typeof value === 'object' && value !== null;
  }

  function isEmailTemplateDto(value: unknown): value is EmailTemplateDto {
    if (!isRecord(value)) {
      return false;
    }
    return (
      typeof value.templateKey === 'string' &&
      typeof value.locale === 'string' &&
      typeof value.subject === 'string' &&
      typeof value.bodyMarkdown === 'string' &&
      typeof value.enabled === 'boolean' &&
      typeof value.isCustom === 'boolean' &&
      Array.isArray(value.allowedVariables)
    );
  }

  function isPreviewDto(value: unknown): value is EmailTemplatePreviewDto {
    if (!isRecord(value)) {
      return false;
    }
    return (
      typeof value.templateKey === 'string' &&
      typeof value.locale === 'string' &&
      typeof value.subject === 'string' &&
      typeof value.html === 'string' &&
      typeof value.text === 'string' &&
      Array.isArray(value.allowedVariables) &&
      Array.isArray(value.unknownVariables)
    );
  }

  function extractTestResult(payload: unknown): SendTestEmailResultDto | null {
    if (!isRecord(payload) || !isRecord(payload.result)) {
      return null;
    }
    const result = payload.result;
    if (
      typeof result.to === 'string' &&
      typeof result.templateKey === 'string' &&
      typeof result.locale === 'string' &&
      typeof result.subject === 'string'
    ) {
      return {
        to: result.to,
        templateKey: result.templateKey,
        locale: result.locale,
        subject: result.subject,
        messageId: typeof result.messageId === 'string' ? result.messageId : null,
      };
    }
    return null;
  }

  function templateKeyLabel(key: string): string {
    switch (key) {
      case 'welcome':
        return t('admin.mail.key.welcome');
      case 'verify_email':
        return t('admin.mail.key.verify_email');
      case 'password_reset':
        return t('admin.mail.key.password_reset');
      case 'magic_link':
        return t('admin.mail.key.magic_link');
      case 'pwyw_delivery':
        return t('admin.mail.key.pwyw_delivery');
      default:
        return key;
    }
  }

  function localeDisplayLabel(locale: string): string {
    if (locale === 'en') {
      return t('admin.mail.localeEn');
    }
    if (locale === 'pt-BR') {
      return t('admin.mail.localePtBr');
    }
    return locale;
  }

  function findTemplate(key: string, locale: string): EmailTemplateDto | null {
    return (
      localTemplates.find((item) => item.templateKey === key && item.locale === locale) ?? null
    );
  }

  function switchSelection(nextKey: string, nextLocale: string): void {
    if (nextKey === selectedKey && nextLocale === selectedLocale) {
      return;
    }
    selectedKey = nextKey;
    selectedLocale = nextLocale;
    textareaInteracted = false;
    const tpl = findTemplate(nextKey, nextLocale);
    subject = tpl?.subject ?? '';
    bodyMarkdown = tpl?.bodyMarkdown ?? '';
    enabled = tpl?.enabled ?? true;
    saveFeedback = null;
    previewError = null;
    testFeedback = null;
    void runPreview({
      templateKey: nextKey,
      locale: nextLocale,
      subject: tpl?.subject ?? '',
      bodyMarkdown: tpl?.bodyMarkdown ?? '',
    });
  }

  function resetToSaved(): void {
    const tpl = currentTemplate;
    subject = tpl?.subject ?? '';
    bodyMarkdown = tpl?.bodyMarkdown ?? '';
    enabled = tpl?.enabled ?? true;
    saveFeedback = null;
    textareaInteracted = false;
  }

  function insertVariable(variable: string): void {
    const token = `{{${variable}}}`;
    const el = bodyTextarea;
    if (el && textareaInteracted) {
      const start = el.selectionStart ?? bodyMarkdown.length;
      const end = el.selectionEnd ?? bodyMarkdown.length;
      const nextValue = `${bodyMarkdown.slice(0, start)}${token}${bodyMarkdown.slice(end)}`;
      bodyMarkdown = nextValue;
      const caret = start + token.length;
      requestAnimationFrame(() => {
        el.focus();
        el.setSelectionRange(caret, caret);
      });
      return;
    }
    bodyMarkdown = `${bodyMarkdown}${token}`;
    if (el) {
      const caret = bodyMarkdown.length;
      textareaInteracted = true;
      requestAnimationFrame(() => {
        el.focus();
        el.setSelectionRange(caret, caret);
      });
    }
  }

  async function runPreview(override?: {
    templateKey: string;
    locale: string;
    subject: string;
    bodyMarkdown: string;
  }): Promise<void> {
    const seq = ++previewSeq;
    previewLoading = true;
    previewError = null;
    const payloadBody = override ?? {
      templateKey: selectedKey,
      locale: selectedLocale,
      subject,
      bodyMarkdown,
    };
    try {
      const response = await fetch('/admin/mail/preview', {
        method: 'POST',
        credentials: 'same-origin',
        headers: csrfHeaders(),
        body: JSON.stringify(payloadBody),
      });
      const payload: unknown = await response.json().catch(() => null);
      if (seq !== previewSeq) {
        return;
      }
      if (!response.ok) {
        previewError = extractErrorMessage(payload, t('admin.mail.previewError'));
        return;
      }
      if (isPreviewDto(payload)) {
        preview = payload;
      } else {
        previewError = t('admin.mail.previewError');
      }
    } catch {
      if (seq !== previewSeq) {
        return;
      }
      previewError = t('admin.mail.previewError');
    } finally {
      if (seq === previewSeq) {
        previewLoading = false;
      }
    }
  }

  function upsertLocalTemplate(updated: EmailTemplateDto): void {
    const index = localTemplates.findIndex(
      (item) =>
        item.templateKey === updated.templateKey && item.locale === updated.locale,
    );
    if (index >= 0) {
      const next = [...localTemplates];
      next[index] = updated;
      localTemplates = next;
    } else {
      localTemplates = [...localTemplates, updated];
    }
  }

  let subjectInvalid = $state(false);
  let bodyInvalid = $state(false);

  async function saveTemplate(): Promise<void> {
    saveFeedback = null;
    subjectInvalid = false;
    bodyInvalid = false;
    if (subject.trim() === '') {
      subjectInvalid = true;
      saveFeedback = {
        variant: 'destructive',
        message: t('admin.mail.validationSubjectRequired'),
      };
      document.getElementById('mail-subject')?.focus();
      return;
    }
    if (bodyMarkdown.trim() === '') {
      bodyInvalid = true;
      saveFeedback = {
        variant: 'destructive',
        message: t('admin.mail.validationBodyRequired'),
      };
      document.getElementById('mail-body')?.focus();
      return;
    }

    saving = true;
    try {
      const response = await fetch('/admin/mail/templates', {
        method: 'PUT',
        credentials: 'same-origin',
        headers: csrfHeaders(),
        body: JSON.stringify({
          templateKey: selectedKey,
          locale: selectedLocale,
          subject,
          bodyMarkdown,
          enabled,
        }),
      });
      const payload: unknown = await response.json().catch(() => null);
      if (!response.ok) {
        saveFeedback = {
          variant: 'destructive',
          message: extractErrorMessage(payload, t('admin.mail.saveError')),
        };
        return;
      }
      const saved =
        isRecord(payload) && isEmailTemplateDto(payload.template)
          ? payload.template
          : null;
      if (saved) {
        upsertLocalTemplate(saved);
        subject = saved.subject;
        bodyMarkdown = saved.bodyMarkdown;
        enabled = saved.enabled;
      }
      saveFeedback = { variant: 'success', message: t('admin.mail.saved') };
      router.reload({ only: ['templates'] });
    } catch {
      saveFeedback = { variant: 'destructive', message: t('admin.mail.saveError') };
    } finally {
      saving = false;
    }
  }

  async function sendTestEmail(): Promise<void> {
    testFeedback = null;
    if (!isValidEmail(testTo)) {
      testFeedback = {
        variant: 'destructive',
        message: t('admin.mail.testEmailInvalid'),
        messageId: null,
      };
      return;
    }

    testSending = true;
    try {
      const response = await fetch('/admin/mail/test', {
        method: 'POST',
        credentials: 'same-origin',
        headers: csrfHeaders(),
        body: JSON.stringify({
          to: testTo.trim(),
          templateKey: selectedKey,
          locale: selectedLocale,
          subject,
          bodyMarkdown,
        }),
      });
      const payload: unknown = await response.json().catch(() => null);
      if (!response.ok) {
        testFeedback = {
          variant: 'destructive',
          message: extractErrorMessage(payload, t('admin.mail.testError')),
          messageId: null,
        };
        return;
      }
      const result = extractTestResult(payload);
      if (result) {
        testFeedback = {
          variant: 'success',
          message: t('admin.mail.testSuccess', {
            to: result.to,
            subject: result.subject,
          }),
          messageId: result.messageId,
        };
      } else {
        testFeedback = {
          variant: 'success',
          message: t('admin.mail.testSuccess', {
            to: testTo.trim(),
            subject,
          }),
          messageId: null,
        };
      }
    } catch {
      testFeedback = {
        variant: 'destructive',
        message: t('admin.mail.testError'),
        messageId: null,
      };
    } finally {
      testSending = false;
    }
  }

  let initialPreviewRequested = false;
  $effect(() => {
    if (initialPreviewRequested) {
      return;
    }
    initialPreviewRequested = true;
    const key = selectedKey;
    const locale = selectedLocale;
    const draftSubject = subject;
    const draftBody = bodyMarkdown;
    untrack(() => {
      void runPreview({
        templateKey: key,
        locale,
        subject: draftSubject,
        bodyMarkdown: draftBody,
      });
    });
  });
</script>

<svelte:head>
  <title>{t('admin.mail.title')}</title>
</svelte:head>

<AppLayout>
  <div class="flex flex-col gap-6">
    <header class="flex flex-col gap-3 sm:flex-row sm:items-start sm:justify-between">
      <div class="grid gap-1">
        <h1 class="text-2xl font-semibold tracking-tight">{t('admin.mail.title')}</h1>
        <p class="text-sm text-muted-foreground">{t('admin.mail.description')}</p>
      </div>
      <Badge variant="secondary" class="w-fit shrink-0 py-1">
        <Mail class="size-3.5 shrink-0" aria-hidden="true" />
        {driverBadgeText}
      </Badge>
    </header>

    <div class="grid gap-6 lg:grid-cols-[18rem_minmax(0,1fr)] lg:items-start">
      <Card>
        <CardHeader class="gap-3">
          <CardTitle as="h2">{t('admin.mail.templatesHeading')}</CardTitle>
          <div class="grid gap-2">
            <span class="text-xs font-medium text-muted-foreground">
              {t('admin.mail.localeLabel')}
            </span>
            <div
              class="inline-flex w-full rounded-lg bg-muted p-1"
              role="group"
              aria-label={t('admin.mail.localeLabel')}
            >
              {#each locales as locale (locale)}
                <button
                  type="button"
                  aria-pressed={selectedLocale === locale}
                  aria-label={localeDisplayLabel(locale)}
                  onclick={() => switchSelection(selectedKey, locale)}
                  class="inline-flex min-h-9 flex-1 items-center justify-center rounded-md px-3 py-1.5 text-xs font-semibold transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background {selectedLocale === locale
                    ? 'bg-background text-foreground shadow-sm'
                    : 'text-muted-foreground hover:text-foreground'}"
                >
                  {locale.toUpperCase()}
                </button>
              {/each}
            </div>
          </div>
        </CardHeader>
        <CardContent class="grid gap-1.5">
          {#each keys as key (key)}
            {const entry = $derived(findTemplate(key, selectedLocale))}
            {const isSelected = $derived(selectedKey === key)}
            <button
              type="button"
              aria-current={isSelected ? 'true' : undefined}
              onclick={() => switchSelection(key, selectedLocale)}
              class="flex w-full items-start justify-between gap-2 rounded-lg border px-3 py-2.5 text-start transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background {isSelected
                ? 'border-primary/40 bg-accent text-accent-foreground'
                : 'border-transparent hover:bg-muted'}"
            >
              <div class="grid min-w-0 gap-0.5">
                <span class="truncate text-sm font-medium">{templateKeyLabel(key)}</span>
                <code class="truncate font-mono text-xs text-muted-foreground">{key}</code>
              </div>
              <Badge
                variant={entry?.isCustom ? 'default' : 'outline'}
                class="shrink-0"
              >
                {entry?.isCustom ? t('admin.mail.badgeCustom') : t('admin.mail.badgeDefault')}
              </Badge>
            </button>
          {/each}
        </CardContent>
      </Card>

      <div class="grid min-w-0 gap-6">
        <Card>
          <CardHeader class="flex flex-col gap-3 sm:flex-row sm:items-start sm:justify-between">
            <div class="grid gap-1.5">
              <div class="flex flex-wrap items-center gap-2">
                <CardTitle as="h2">{templateKeyLabel(selectedKey)}</CardTitle>
                <Badge variant={currentTemplate?.isCustom ? 'default' : 'outline'}>
                  {currentTemplate?.isCustom
                    ? t('admin.mail.badgeCustom')
                    : t('admin.mail.badgeDefault')}
                </Badge>
                {#if currentTemplate && !currentTemplate.enabled}
                  <Badge variant="secondary">{t('admin.mail.badgeDisabled')}</Badge>
                {/if}
              </div>
              <CardDescription>{t('admin.mail.editorDescription')}</CardDescription>
            </div>
            {#if currentTemplate?.updatedAt}
              <p class="shrink-0 text-xs text-muted-foreground tabular-nums">
                {t('admin.mail.lastUpdated', {
                  date: formatDate(currentTemplate.updatedAt),
                })}
              </p>
            {/if}
          </CardHeader>

          <CardContent class="grid gap-5">
            <div
              class="flex flex-wrap items-center justify-between gap-4 rounded-lg border border-border bg-muted/40 p-4"
            >
              <div class="grid gap-1">
                <Label for="mail-template-enabled">{t('admin.mail.enabledLabel')}</Label>
                <p class="text-xs text-muted-foreground">{t('admin.mail.enabledHint')}</p>
              </div>
              <Switch
                id="mail-template-enabled"
                bind:checked={enabled}
                ariaLabel={t('admin.mail.enabledLabel')}
              />
            </div>

            <div class="grid gap-2">
              <div class="flex items-center justify-between gap-2">
                <Label for="mail-subject">{t('admin.mail.subjectLabel')}</Label>
                <span id="mail-subject-counter" class="text-xs text-muted-foreground tabular-nums">
                  {t('admin.mail.subjectCounter', {
                    count: subject.length,
                    max: SUBJECT_MAX_LENGTH,
                  })}
                </span>
              </div>
              <Input
                id="mail-subject"
                bind:value={subject}
                type="text"
                maxlength={SUBJECT_MAX_LENGTH}
                placeholder={t('admin.mail.subjectPlaceholder')}
                aria-invalid={subjectInvalid ? 'true' : undefined}
                aria-describedby="mail-subject-counter"
                oninput={() => (subjectInvalid = false)}
              />
            </div>

            {#if currentTemplate && currentTemplate.allowedVariables.length > 0}
              <div class="grid gap-2">
                <div class="grid gap-0.5">
                  <span class="text-sm font-medium">{t('admin.mail.variablesLabel')}</span>
                  <p class="text-xs text-muted-foreground">{t('admin.mail.variablesHint')}</p>
                </div>
                <div class="flex flex-wrap gap-2">
                  {#each currentTemplate.allowedVariables as variable (variable)}
                    <button
                      type="button"
                      aria-label={t('admin.mail.insertVariableAria', { name: variable })}
                      onclick={() => insertVariable(variable)}
                      class="inline-flex min-h-8 items-center rounded-md border border-border bg-muted/60 px-2.5 py-1 font-mono text-xs text-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
                    >
                      {`{{${variable}}}`}
                    </button>
                  {/each}
                </div>
              </div>
            {/if}

            <div class="grid gap-2">
              <div class="flex items-center justify-between gap-2">
                <Label for="mail-body">{t('admin.mail.bodyLabel')}</Label>
                <span id="mail-body-counter" class="text-xs text-muted-foreground tabular-nums">
                  {t('admin.mail.bodyCounter', {
                    count: bodyMarkdown.length,
                    max: BODY_MAX_LENGTH,
                  })}
                </span>
              </div>
              <textarea
                id="mail-body"
                bind:this={bodyTextarea}
                bind:value={bodyMarkdown}
                rows={12}
                maxlength={BODY_MAX_LENGTH}
                placeholder={t('admin.mail.bodyPlaceholder')}
                aria-invalid={bodyInvalid ? 'true' : undefined}
                aria-describedby="mail-body-counter"
                oninput={() => (bodyInvalid = false)}
                onfocus={() => (textareaInteracted = true)}
                onclick={() => (textareaInteracted = true)}
                onkeyup={() => (textareaInteracted = true)}
                onselect={() => (textareaInteracted = true)}
                class="flex min-h-48 w-full rounded-md border border-input bg-background px-3 py-2 font-mono text-sm text-foreground shadow-sm transition-colors placeholder:text-muted-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background disabled:cursor-not-allowed disabled:opacity-50 aria-[invalid=true]:border-destructive"
              ></textarea>
            </div>

            {#if saveFeedback}
              <Alert
                variant={saveFeedback.variant}
                role={saveFeedback.variant === 'destructive' ? 'alert' : 'status'}
              >
                {#if saveFeedback.variant === 'success'}
                  <CircleCheck class="mt-0.5 size-5 shrink-0 text-success" aria-hidden="true" />
                {:else}
                  <CircleAlert class="mt-0.5 size-5 shrink-0 text-destructive" aria-hidden="true" />
                {/if}
                <AlertDescription class="text-foreground/90">
                  {saveFeedback.message}
                </AlertDescription>
              </Alert>
            {/if}

            <div class="flex flex-wrap items-center gap-2">
              <Button
                variant="outline"
                disabled={previewLoading}
                onclick={() => void runPreview()}
              >
                {#if previewLoading}
                  <LoaderCircle class="size-4 animate-spin" aria-hidden="true" />
                  {t('admin.mail.previewing')}
                {:else}
                  <Eye class="size-4" aria-hidden="true" />
                  {t('admin.mail.previewButton')}
                {/if}
              </Button>
              <Button disabled={saving} onclick={() => void saveTemplate()}>
                {#if saving}
                  <LoaderCircle class="size-4 animate-spin" aria-hidden="true" />
                  {t('admin.mail.saving')}
                {:else}
                  <Save class="size-4" aria-hidden="true" />
                  {t('admin.mail.save')}
                {/if}
              </Button>
              <Button variant="ghost" disabled={saving} onclick={resetToSaved}>
                <RotateCcw class="size-4" aria-hidden="true" />
                {t('admin.mail.resetToSaved')}
              </Button>
            </div>
          </CardContent>
        </Card>

        <Card>
          <CardHeader class="flex flex-col gap-2 sm:flex-row sm:items-center sm:justify-between">
            <CardTitle as="h2">{t('admin.mail.previewHeading')}</CardTitle>
            {#if previewLoading}
              <span class="inline-flex items-center gap-1.5 text-xs text-muted-foreground">
                <LoaderCircle class="size-3.5 animate-spin" aria-hidden="true" />
                {t('admin.mail.previewing')}
              </span>
            {/if}
          </CardHeader>

          <CardContent class="grid gap-4">
            {#if previewError}
              <Alert variant="destructive" role="alert">
                <CircleAlert class="mt-0.5 size-5 shrink-0 text-destructive" aria-hidden="true" />
                <AlertDescription class="text-foreground/90">{previewError}</AlertDescription>
              </Alert>
            {/if}

            {#if preview && preview.unknownVariables.length > 0}
              <Alert variant="warning" role="status">
                <TriangleAlert class="mt-0.5 size-5 shrink-0 text-warning" aria-hidden="true" />
                <div class="grid gap-1">
                  <AlertTitle>{t('admin.mail.unknownVarsTitle')}</AlertTitle>
                  <AlertDescription class="text-foreground/90">
                    {t('admin.mail.unknownVarsDescription', {
                      vars: preview.unknownVariables.join(', '),
                    })}
                  </AlertDescription>
                </div>
              </Alert>
            {/if}

            {#if preview}
              <div class="grid gap-1 rounded-md border border-border bg-muted/40 px-3 py-2">
                <span class="text-xs font-medium text-muted-foreground">
                  {t('admin.mail.previewSubjectLabel')}
                </span>
                <p class="break-words text-sm font-medium">{preview.subject}</p>
              </div>

              <Tabs bind:value={previewTab} tabs={previewTabs}>
                {#snippet panel(tab)}
                  {#if tab === 'html' && preview}
                    <iframe
                      sandbox=""
                      srcdoc={preview.html}
                      title={t('admin.mail.previewIframeTitle', { template: selectedKey })}
                      class="h-96 w-full rounded-md border border-border bg-white"
                    ></iframe>
                  {:else if preview}
                    <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
                    <pre
                      class="max-h-96 overflow-auto whitespace-pre-wrap break-words rounded-md border border-border bg-muted p-4 font-mono text-xs"
                      tabindex="0"
                    >{preview.text}</pre>
                  {/if}
                {/snippet}
              </Tabs>
            {:else if !previewLoading && !previewError}
              <p class="text-sm text-muted-foreground">{t('admin.mail.previewEmpty')}</p>
            {/if}
          </CardContent>
        </Card>

        <Card>
          <CardHeader>
            <CardTitle as="h2">{t('admin.mail.testHeading')}</CardTitle>
            <CardDescription>{t('admin.mail.testDescription')}</CardDescription>
          </CardHeader>
          <CardContent class="grid gap-4">
            <form
              class="flex flex-col gap-3 sm:flex-row sm:items-end"
              novalidate
              onsubmit={(event) => {
                event.preventDefault();
                void sendTestEmail();
              }}
            >
              <div class="grid min-w-0 flex-1 gap-2">
                <Label for="mail-test-to">{t('admin.mail.testEmailLabel')}</Label>
                <Input
                  id="mail-test-to"
                  bind:value={testTo}
                  type="email"
                  inputmode="email"
                  autocomplete="email"
                  placeholder={t('admin.mail.testEmailPlaceholder')}
                />
              </div>
              <Button type="submit" disabled={testSending}>
                {#if testSending}
                  <LoaderCircle class="size-4 animate-spin" aria-hidden="true" />
                  {t('admin.mail.testSending')}
                {:else}
                  <Send class="size-4" aria-hidden="true" />
                  {t('admin.mail.testSend')}
                {/if}
              </Button>
            </form>

            {#if testFeedback}
              <Alert
                variant={testFeedback.variant}
                role={testFeedback.variant === 'destructive' ? 'alert' : 'status'}
              >
                {#if testFeedback.variant === 'success'}
                  <CircleCheck class="mt-0.5 size-5 shrink-0 text-success" aria-hidden="true" />
                {:else}
                  <CircleAlert class="mt-0.5 size-5 shrink-0 text-destructive" aria-hidden="true" />
                {/if}
                <div class="grid gap-1">
                  <AlertDescription class="text-foreground/90">
                    {testFeedback.message}
                  </AlertDescription>
                  {#if testFeedback.messageId}
                    <p class="font-mono text-xs text-muted-foreground">
                      {t('admin.mail.testMessageId', { id: testFeedback.messageId })}
                    </p>
                  {/if}
                </div>
              </Alert>
            {/if}
          </CardContent>
        </Card>
      </div>
    </div>
  </div>
</AppLayout>
