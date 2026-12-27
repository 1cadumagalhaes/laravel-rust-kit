<script lang="ts">
  import { onMount, untrack } from 'svelte';
  import { router } from '@inertiajs/svelte';
  import { CheckCircle2, Info, TriangleAlert } from '@lucide/svelte';
  import {
    buildDefaultSampleVariables,
    EmailComposerPane,
    EmailPreviewPane,
    EmailTemplateSelector,
    EmailTestSendPanel,
    type EditorSnapshot,
    type PreviewStatus,
    type StudioActiveField,
    type StudioPane,
    type TemplateSelectorItem,
    type TemplateStatusKind,
  } from '@/components/mail';
  import Alert from '@/components/ui/Alert.svelte';
  import AlertDescription from '@/components/ui/AlertDescription.svelte';
  import AppLayout from '@/layouts/AppLayout.svelte';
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

  const MAX_SUBJECT_LENGTH = 200;
  const MAX_BODY_LENGTH = 32768;
  const PREVIEW_DEBOUNCE_MS = 400;
  const MAX_UNDO_HISTORY = 50;

  let {
    templates,
    supportedKeys,
    supportedLocales,
    mailDriver = null,
  }: Props = $props();

  const shell = useShell();
  const i18n = useI18n();
  const t = i18n.t;

  const canManage = $derived(shell.hasPermission('admin.mail.manage'));
  const activeDriverLabel = $derived(
    mailDriver?.trim() || t('admin.mail.activeDriverConfigured'),
  );

  let templatesList = $state<EmailTemplateDto[]>(untrack(() => [...templates]));

  $effect(() => {
    templatesList = [...templates];
  });

  let selectedKey = $state<string>(
    untrack(() => supportedKeys[0] ?? templates[0]?.templateKey ?? 'welcome'),
  );
  let selectedLocale = $state<string>(
    untrack(() => supportedLocales[0] ?? templates[0]?.locale ?? 'en'),
  );

  function findTemplate(key: string, loc: string): EmailTemplateDto | undefined {
    return templatesList.find(
      (entry) => entry.templateKey === key && entry.locale === loc,
    );
  }

  const currentTemplate = $derived<EmailTemplateDto | null>(
    findTemplate(selectedKey, selectedLocale) ?? null,
  );

  const allowedVariables = $derived<string[]>(
    currentTemplate?.allowedVariables ?? [],
  );

  const initialTemplate = untrack(() => findTemplate(selectedKey, selectedLocale));
  let subjectInput = $state<string>(initialTemplate?.subject ?? '');
  let bodyInput = $state<string>(initialTemplate?.bodyMarkdown ?? '');
  let enabledInput = $state<boolean>(initialTemplate?.enabled ?? true);

  let activeField = $state<StudioActiveField>('body');
  let activePane = $state<StudioPane>('composer');

  // Sample variables cached per template+locale so switching keeps edits
  let sampleVarsCache = $state<Record<string, Record<string, string>>>({});

  function cacheKey(key: string, loc: string): string {
    return `${key}::${loc}`;
  }

  function ensureSampleVariables(key: string, loc: string): Record<string, string> {
    const id = cacheKey(key, loc);
    if (!sampleVarsCache[id]) {
      const entry = findTemplate(key, loc);
      sampleVarsCache = {
        ...sampleVarsCache,
        [id]: buildDefaultSampleVariables(entry?.allowedVariables ?? [], loc),
      };
    }
    return sampleVarsCache[id] ?? {};
  }

  const activeSampleVariables = $derived<Record<string, string>>(
    sampleVarsCache[cacheKey(selectedKey, selectedLocale)] ??
      buildDefaultSampleVariables(allowedVariables, selectedLocale),
  );

  function updateSampleVariable(varName: string, value: string): void {
    const id = cacheKey(selectedKey, selectedLocale);
    const current = ensureSampleVariables(selectedKey, selectedLocale);
    sampleVarsCache = {
      ...sampleVarsCache,
      [id]: {
        ...current,
        [varName]: value,
      },
    };
    schedulePreview();
  }

  function resetSampleVariables(): void {
    const id = cacheKey(selectedKey, selectedLocale);
    sampleVarsCache = {
      ...sampleVarsCache,
      [id]: buildDefaultSampleVariables(allowedVariables, selectedLocale),
    };
    schedulePreview(true);
  }

  // Local undo stack for composer snapshots
  let undoStack = $state<EditorSnapshot[]>([]);
  let lastSnapshotAt = 0;
  let lastObservedSnapshot: EditorSnapshot = {
    subject: untrack(() => subjectInput),
    body: untrack(() => bodyInput),
  };
  let suppressUndoWatch = false;
  let suppressPreviewWatch = false;

  function pushUndoSnapshot(snap: EditorSnapshot, force = false): void {
    const now = Date.now();
    if (!force && now - lastSnapshotAt < 600) {
      return;
    }
    const top = undoStack[undoStack.length - 1];
    if (top && top.subject === snap.subject && top.body === snap.body) {
      return;
    }
    const next = [...undoStack, snap];
    if (next.length > MAX_UNDO_HISTORY) {
      next.shift();
    }
    undoStack = next;
    lastSnapshotAt = now;
  }

  function recordActionSnapshot(): void {
    pushUndoSnapshot({ subject: subjectInput, body: bodyInput }, true);
    suppressUndoWatch = true;
  }

  function applyTextWithoutUndo(
    nextSubject: string,
    nextBody: string,
    skipPreview = false,
  ): void {
    if (nextSubject !== subjectInput || nextBody !== bodyInput) {
      suppressUndoWatch = true;
      suppressPreviewWatch = skipPreview;
      subjectInput = nextSubject;
      bodyInput = nextBody;
      lastObservedSnapshot = { subject: nextSubject, body: nextBody };
    }
  }

  function undoEdit(): void {
    if (undoStack.length === 0) {
      return;
    }
    const nextStack = [...undoStack];
    const snap = nextStack.pop();
    undoStack = nextStack;
    if (!snap) {
      return;
    }
    applyTextWithoutUndo(snap.subject, snap.body);
    lastSnapshotAt = 0;
    schedulePreview();
  }

  const dirty = $derived.by(() => {
    const entry = currentTemplate;
    if (!entry) {
      return false;
    }
    return (
      subjectInput !== entry.subject ||
      bodyInput !== entry.bodyMarkdown ||
      enabledInput !== entry.enabled
    );
  });

  let preview = $state<EmailTemplatePreviewDto | null>(null);
  let previewStatus = $state<PreviewStatus>('idle');
  let previewError = $state('');

  let saving = $state(false);
  let saveStatus = $state('');
  let errorMessage = $state('');

  let testDialogOpen = $state(false);
  let testRecipient = $state(untrack(() => shell.user?.email ?? ''));
  let sendingTest = $state(false);
  let testResult = $state<SendTestEmailResultDto | null>(null);
  let testError = $state('');

  function templateLabel(key: string): string {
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

  function templateStatus(entry: EmailTemplateDto | undefined): {
    status: TemplateStatusKind;
    label: string;
  } {
    if (entry?.isCustom && !entry.enabled) {
      return { status: 'disabled', label: t('admin.mail.studio.statusDisabled') };
    }
    if (entry?.isCustom) {
      return { status: 'custom', label: t('admin.mail.studio.statusCustom') };
    }
    return { status: 'default', label: t('admin.mail.studio.statusDefault') };
  }

  const selectorItems = $derived<TemplateSelectorItem[]>(
    supportedKeys.map((key) => {
      const entry = findTemplate(key, selectedLocale);
      const meta = templateStatus(entry);
      return {
        key,
        label: templateLabel(key),
        status: meta.status,
        statusLabel: meta.label,
      };
    }),
  );

  // Preview debounce + AbortController + sequence guard
  let previewTimer: ReturnType<typeof setTimeout> | null = null;
  let previewAbort: AbortController | null = null;
  let previewSeq = 0;

  function cancelPendingPreview(): void {
    if (previewTimer !== null) {
      clearTimeout(previewTimer);
      previewTimer = null;
    }
    if (previewAbort !== null) {
      previewAbort.abort();
      previewAbort = null;
    }
  }

  async function runPreview(): Promise<void> {
    if (previewTimer !== null) {
      clearTimeout(previewTimer);
      previewTimer = null;
    }
    if (previewAbort !== null) {
      previewAbort.abort();
    }
    const controller = new AbortController();
    previewAbort = controller;
    const seq = ++previewSeq;

    previewStatus = 'loading';
    previewError = '';

    try {
      const response = await fetch('/admin/mail/preview', {
        method: 'POST',
        credentials: 'same-origin',
        headers: csrfHeaders(),
        signal: controller.signal,
        body: JSON.stringify({
          templateKey: selectedKey,
          locale: selectedLocale,
          subject: subjectInput,
          bodyMarkdown: bodyInput,
          variables: activeSampleVariables,
        }),
      });

      if (seq !== previewSeq) {
        return;
      }

      let payload: unknown = null;
      try {
        payload = await response.json();
      } catch {
        payload = null;
      }

      if (seq !== previewSeq) {
        return;
      }

      if (!response.ok || payload === null || typeof payload !== 'object') {
        previewStatus = 'error';
        previewError = extractErrorMessage(payload, t('admin.mail.previewError'));
        return;
      }

      preview = payload as EmailTemplatePreviewDto;
      previewStatus = 'live';
    } catch (error) {
      if (error instanceof DOMException && error.name === 'AbortError') {
        return;
      }
      if (seq !== previewSeq) {
        return;
      }
      previewStatus = 'error';
      previewError = t('admin.mail.previewError');
    } finally {
      if (previewAbort === controller) {
        previewAbort = null;
      }
    }
  }

  function schedulePreview(immediate = false): void {
    if (previewTimer !== null) {
      clearTimeout(previewTimer);
      previewTimer = null;
    }
    if (immediate) {
      void runPreview();
      return;
    }
    previewTimer = setTimeout(() => {
      previewTimer = null;
      void runPreview();
    }, PREVIEW_DEBOUNCE_MS);
  }

  $effect(() => {
    const nextSubject = subjectInput;
    const nextBody = bodyInput;
    const prev = lastObservedSnapshot;
    if (nextSubject === prev.subject && nextBody === prev.body) {
      return;
    }
    lastObservedSnapshot = { subject: nextSubject, body: nextBody };
    untrack(() => {
      if (suppressUndoWatch) {
        suppressUndoWatch = false;
      } else {
        pushUndoSnapshot(prev, false);
      }
      if (suppressPreviewWatch) {
        suppressPreviewWatch = false;
        return;
      }
      schedulePreview();
    });
  });

  function loadTemplateIntoEditor(key: string, loc: string): void {
    cancelPendingPreview();
    const entry = findTemplate(key, loc);
    applyTextWithoutUndo(entry?.subject ?? '', entry?.bodyMarkdown ?? '', true);
    enabledInput = entry?.enabled ?? true;
    undoStack = [];
    lastSnapshotAt = 0;
    preview = null;
    previewError = '';
    saveStatus = '';
    errorMessage = '';
    testResult = null;
    testError = '';
    ensureSampleVariables(key, loc);
    schedulePreview(true);
  }

  function selectKey(key: string): void {
    if (key === selectedKey) {
      return;
    }
    selectedKey = key;
    loadTemplateIntoEditor(key, selectedLocale);
  }

  function selectLocale(loc: string): void {
    if (loc === selectedLocale) {
      return;
    }
    selectedLocale = loc;
    loadTemplateIntoEditor(selectedKey, loc);
  }

  function discardChanges(): void {
    const entry = currentTemplate;
    if (!entry) {
      return;
    }
    applyTextWithoutUndo(entry.subject, entry.bodyMarkdown, true);
    enabledInput = entry.enabled;
    undoStack = [];
    lastSnapshotAt = 0;
    saveStatus = '';
    errorMessage = '';
    schedulePreview(true);
  }

  function openTestDialog(): void {
    testResult = null;
    testError = '';
    testDialogOpen = true;
  }

  async function saveTemplate(): Promise<void> {
    if (!canManage || saving) {
      return;
    }
    saving = true;
    errorMessage = '';
    saveStatus = '';
    try {
      const response = await fetch('/admin/mail/templates', {
        method: 'PUT',
        credentials: 'same-origin',
        headers: csrfHeaders(),
        body: JSON.stringify({
          templateKey: selectedKey,
          locale: selectedLocale,
          subject: subjectInput,
          bodyMarkdown: bodyInput,
          enabled: enabledInput,
        }),
      });
      let payload: unknown = null;
      try {
        payload = await response.json();
      } catch {
        payload = null;
      }
      if (!response.ok) {
        errorMessage = extractErrorMessage(payload, t('admin.mail.saveError'));
        return;
      }
      const record =
        payload !== null && typeof payload === 'object'
          ? (payload as { ok?: boolean; template?: EmailTemplateDto })
          : null;
      if (record?.template) {
        const updated = record.template;
        const idx = templatesList.findIndex(
          (entry) =>
            entry.templateKey === updated.templateKey && entry.locale === updated.locale,
        );
        if (idx >= 0) {
          const next = [...templatesList];
          next[idx] = updated;
          templatesList = next;
        } else {
          templatesList = [...templatesList, updated];
        }
        if (
          updated.templateKey === selectedKey &&
          updated.locale === selectedLocale
        ) {
          applyTextWithoutUndo(updated.subject, updated.bodyMarkdown, true);
          enabledInput = updated.enabled;
        }
      }
      saveStatus = t('admin.mail.saved');
      router.reload({
        only: ['templates'],
      });
    } catch {
      errorMessage = t('admin.mail.saveError');
    } finally {
      saving = false;
    }
  }

  async function sendTestEmail(): Promise<void> {
    if (!canManage || sendingTest) {
      return;
    }
    testResult = null;
    testError = '';
    const to = testRecipient.trim();
    if (!isValidEmail(to)) {
      testError = t('admin.mail.testEmailInvalid');
      return;
    }
    sendingTest = true;
    try {
      const response = await fetch('/admin/mail/test', {
        method: 'POST',
        credentials: 'same-origin',
        headers: csrfHeaders(),
        body: JSON.stringify({
          to,
          templateKey: selectedKey,
          locale: selectedLocale,
          subject: subjectInput,
          bodyMarkdown: bodyInput,
          variables: activeSampleVariables,
        }),
      });
      let payload: unknown = null;
      try {
        payload = await response.json();
      } catch {
        payload = null;
      }
      if (!response.ok) {
        testError = extractErrorMessage(payload, t('admin.mail.testError'));
        return;
      }
      const record =
        payload !== null && typeof payload === 'object'
          ? (payload as { ok?: boolean; result?: SendTestEmailResultDto })
          : null;
      if (record?.result) {
        testResult = record.result;
      } else {
        testResult = {
          to,
          templateKey: selectedKey,
          locale: selectedLocale,
          subject: subjectInput,
          messageId: null,
        };
      }
    } catch {
      testError = t('admin.mail.testError');
    } finally {
      sendingTest = false;
    }
  }

  function onGlobalKeydown(event: KeyboardEvent): void {
    if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === 's') {
      if (canManage && !saving) {
        event.preventDefault();
        void saveTemplate();
      }
    }
  }

  onMount(() => {
    ensureSampleVariables(selectedKey, selectedLocale);
    void runPreview();
    window.addEventListener('keydown', onGlobalKeydown);

    return () => {
      cancelPendingPreview();
      window.removeEventListener('keydown', onGlobalKeydown);
    };
  });
</script>

<svelte:head>
  <title>{t('admin.mail.title')}</title>
</svelte:head>

<AppLayout maxWidth="full">
  <div class="flex flex-col gap-5">
    <!-- Read-only notice -->
    {#if !canManage}
      <Alert variant="info" role="status">
        <Info class="mt-0.5 size-4 shrink-0 text-info" aria-hidden="true" />
        <AlertDescription class="text-sm text-foreground/90">
          {t('admin.mail.editorDescription')}
        </AlertDescription>
      </Alert>
    {/if}

    <!-- Top Studio Command Bar -->
    <EmailTemplateSelector
      templates={selectorItems}
      {selectedKey}
      {supportedLocales}
      {selectedLocale}
      enabled={enabledInput}
      {canManage}
      {dirty}
      {saving}
      {activeDriverLabel}
      onSelectKey={selectKey}
      onSelectLocale={selectLocale}
      onUpdateEnabled={(value) => {
        enabledInput = value;
      }}
      onDiscard={discardChanges}
      onSave={() => {
        void saveTemplate();
      }}
      onOpenTest={openTestDialog}
    />

    <!-- Save / Error Banners -->
    {#if errorMessage}
      <Alert variant="destructive" role="alert">
        <TriangleAlert class="mt-0.5 size-4 shrink-0 text-destructive" aria-hidden="true" />
        <AlertDescription class="text-sm text-foreground/90">{errorMessage}</AlertDescription>
      </Alert>
    {/if}

    {#if saveStatus}
      <Alert variant="success" role="status">
        <CheckCircle2 class="mt-0.5 size-4 shrink-0 text-success" aria-hidden="true" />
        <AlertDescription class="text-sm text-foreground/90">{saveStatus}</AlertDescription>
      </Alert>
    {/if}

    <!-- Narrow viewport (<xl) pane switch -->
    <div
      role="tablist"
      aria-label={t('admin.mail.studio.paneSwitchLabel')}
      class="inline-flex w-full items-center gap-1 rounded-lg bg-muted p-1 xl:hidden"
    >
      <button
        id="mail-studio-tab-composer"
        type="button"
        role="tab"
        aria-selected={activePane === 'composer'}
        aria-controls="mail-studio-pane-composer"
        class="inline-flex min-h-9 flex-1 items-center justify-center rounded-md px-3 py-1.5 text-sm font-medium transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring {activePane === 'composer'
          ? 'bg-background text-foreground shadow-sm'
          : 'text-muted-foreground hover:text-foreground'}"
        onclick={() => {
          activePane = 'composer';
        }}
      >
        {t('admin.mail.studio.paneComposer')}
      </button>
      <button
        id="mail-studio-tab-preview"
        type="button"
        role="tab"
        aria-selected={activePane === 'preview'}
        aria-controls="mail-studio-pane-preview"
        class="inline-flex min-h-9 flex-1 items-center justify-center rounded-md px-3 py-1.5 text-sm font-medium transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring {activePane === 'preview'
          ? 'bg-background text-foreground shadow-sm'
          : 'text-muted-foreground hover:text-foreground'}"
        onclick={() => {
          activePane = 'preview';
        }}
      >
        {t('admin.mail.studio.panePreview')}
      </button>
    </div>

    <!-- Split Studio Workspace -->
    <div class="grid items-stretch gap-5 xl:grid-cols-12">
      <div
        id="mail-studio-pane-composer"
        class="min-w-0 xl:col-span-6 xl:flex xl:flex-col {activePane === 'composer'
          ? 'flex flex-col'
          : 'hidden'}"
      >
        <EmailComposerPane
          bind:subject={subjectInput}
          bind:body={bodyInput}
          maxSubjectLength={MAX_SUBJECT_LENGTH}
          maxBodyLength={MAX_BODY_LENGTH}
          {canManage}
          {allowedVariables}
          unknownVariables={preview?.unknownVariables ?? []}
          sampleVariables={activeSampleVariables}
          {activeField}
          canUndo={undoStack.length > 0}
          onFocusField={(field) => {
            activeField = field;
          }}
          onBeforeActionEdit={recordActionSnapshot}
          onUndo={undoEdit}
          onUpdateSampleVariable={updateSampleVariable}
          onResetSampleVariables={resetSampleVariables}
        />
      </div>

      <div
        id="mail-studio-pane-preview"
        class="min-w-0 xl:col-span-6 xl:flex xl:flex-col {activePane === 'preview'
          ? 'flex flex-col'
          : 'hidden'}"
      >
        <EmailPreviewPane
          {preview}
          status={previewStatus}
          errorMessage={previewError}
          fallbackSubject={subjectInput}
          sampleVariables={activeSampleVariables}
          templateKey={selectedKey}
          onRefresh={() => {
            void runPreview();
          }}
        />
      </div>
    </div>

    <!-- Test Email Dialog -->
    {#if canManage}
      <EmailTestSendPanel
        bind:open={testDialogOpen}
        bind:recipient={testRecipient}
        {activeDriverLabel}
        templateLabel={templateLabel(selectedKey)}
        {selectedLocale}
        {dirty}
        sending={sendingTest}
        {testResult}
        {testError}
        onSend={() => {
          void sendTestEmail();
        }}
      />
    {/if}
  </div>
</AppLayout>
