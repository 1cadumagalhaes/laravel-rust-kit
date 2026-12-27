import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { Head, router } from '@inertiajs/react';
import { CheckCircle2, Info, TriangleAlert } from 'lucide-react';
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
import { Alert, AlertDescription } from '@/components/ui';
import AppLayout from '@/layouts/AppLayout';
import { useI18n } from '@/hooks/useI18n';
import { useShell } from '@/hooks/useShell';
import { cn } from '@/lib/utils';
import { isValidEmail } from '@/lib/validation';
import { csrfHeaders, extractErrorMessage } from '@/lib/webauthn';
import type {
  AdminMailPageProps,
  EmailTemplateDto,
  EmailTemplatePreviewDto,
  SendTestEmailResultDto,
} from '@/types/admin';

export type AdminMailProps = AdminMailPageProps & {
  mailDriver?: string | null;
};

const MAX_SUBJECT_LENGTH = 200;
const MAX_BODY_LENGTH = 32768;
const PREVIEW_DEBOUNCE_MS = 400;
const MAX_UNDO_HISTORY = 50;

const KNOWN_TEMPLATE_KEYS = new Set([
  'welcome',
  'verify_email',
  'password_reset',
  'magic_link',
  'pwyw_delivery',
]);

function cacheKey(key: string, loc: string): string {
  return `${key}::${loc}`;
}

function findTemplate(
  templates: EmailTemplateDto[],
  key: string,
  loc: string,
): EmailTemplateDto | undefined {
  return templates.find((entry) => entry.templateKey === key && entry.locale === loc);
}

export default function Mail(props: AdminMailProps) {
  const { t } = useI18n();
  const { hasPermission } = useShell();

  const canManage = hasPermission('admin.mail.manage');
  const activeDriverLabel = props.mailDriver?.trim() || t('admin.mail.driverConfigured');

  const supportedLocales = useMemo(
    () => (props.supportedLocales.length > 0 ? props.supportedLocales : ['en', 'pt-BR']),
    [props.supportedLocales],
  );

  const supportedKeys = useMemo(() => {
    if (props.supportedKeys.length > 0) {
      return props.supportedKeys;
    }
    return Array.from(new Set(props.templates.map((item) => item.templateKey)));
  }, [props.supportedKeys, props.templates]);

  const initialKey = supportedKeys[0] ?? props.templates[0]?.templateKey ?? 'welcome';
  const initialLocale = supportedLocales[0] ?? props.templates[0]?.locale ?? 'en';
  const initialTemplate = findTemplate(props.templates, initialKey, initialLocale);

  const [templatesList, setTemplatesList] = useState<EmailTemplateDto[]>(() => [...props.templates]);
  const [selectedKey, setSelectedKey] = useState<string>(initialKey);
  const [selectedLocale, setSelectedLocale] = useState<string>(initialLocale);
  const [subjectInput, setSubjectInput] = useState<string>(initialTemplate?.subject ?? '');
  const [bodyInput, setBodyInput] = useState<string>(initialTemplate?.bodyMarkdown ?? '');
  const [enabledInput, setEnabledInput] = useState<boolean>(initialTemplate?.enabled ?? true);

  const [activeField, setActiveField] = useState<StudioActiveField>('body');
  const [activePane, setActivePane] = useState<StudioPane>('composer');

  const [sampleVarsCache, setSampleVarsCache] = useState<Record<string, Record<string, string>>>(
    () => ({
      [cacheKey(initialKey, initialLocale)]: buildDefaultSampleVariables(
        initialTemplate?.allowedVariables ?? [],
        initialLocale,
      ),
    }),
  );

  const [undoCount, setUndoCount] = useState(0);
  const undoStackRef = useRef<EditorSnapshot[]>([]);
  const lastSnapshotAtRef = useRef(0);

  const [preview, setPreview] = useState<EmailTemplatePreviewDto | null>(null);
  const [previewStatus, setPreviewStatus] = useState<PreviewStatus>('idle');
  const [previewError, setPreviewError] = useState('');

  const [saving, setSaving] = useState(false);
  const [saveStatus, setSaveStatus] = useState('');
  const [errorMessage, setErrorMessage] = useState('');

  const [testDialogOpen, setTestDialogOpen] = useState(false);
  const [testRecipient, setTestRecipient] = useState('');
  const [sendingTest, setSendingTest] = useState(false);
  const [testResult, setTestResult] = useState<SendTestEmailResultDto | null>(null);
  const [testError, setTestError] = useState('');

  const previewTimerRef = useRef<number | null>(null);
  const previewAbortRef = useRef<AbortController | null>(null);
  const previewSeqRef = useRef(0);

  useEffect(() => {
    setTemplatesList([...props.templates]);
  }, [props.templates]);

  const currentTemplate = useMemo<EmailTemplateDto | null>(
    () => findTemplate(templatesList, selectedKey, selectedLocale) ?? null,
    [templatesList, selectedKey, selectedLocale],
  );

  const allowedVariables = useMemo<string[]>(
    () => currentTemplate?.allowedVariables ?? [],
    [currentTemplate],
  );

  const activeSampleVariables = useMemo<Record<string, string>>(() => {
    const id = cacheKey(selectedKey, selectedLocale);
    return sampleVarsCache[id] ?? buildDefaultSampleVariables(allowedVariables, selectedLocale);
  }, [sampleVarsCache, selectedKey, selectedLocale, allowedVariables]);

  const dirty =
    currentTemplate !== null &&
    (subjectInput !== currentTemplate.subject ||
      bodyInput !== currentTemplate.bodyMarkdown ||
      enabledInput !== currentTemplate.enabled);

  function templateLabel(key: string): string {
    return KNOWN_TEMPLATE_KEYS.has(key) ? t(`admin.mail.templateNames.${key}`) : key;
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

  const selectorItems: TemplateSelectorItem[] = supportedKeys.map((key) => {
    const entry = findTemplate(templatesList, key, selectedLocale);
    const meta = templateStatus(entry);
    return {
      key,
      label: templateLabel(key),
      status: meta.status,
      statusLabel: meta.label,
    };
  });

  const pushUndoSnapshot = useCallback((snap: EditorSnapshot, force = false): void => {
    const now = Date.now();
    if (!force && now - lastSnapshotAtRef.current < 600) {
      return;
    }
    const stack = undoStackRef.current;
    const top = stack[stack.length - 1];
    if (top && top.subject === snap.subject && top.body === snap.body) {
      return;
    }
    stack.push(snap);
    if (stack.length > MAX_UNDO_HISTORY) {
      stack.shift();
    }
    lastSnapshotAtRef.current = now;
    setUndoCount(stack.length);
  }, []);

  const recordActionSnapshot = useCallback((): void => {
    pushUndoSnapshot({ subject: subjectInput, body: bodyInput }, true);
  }, [pushUndoSnapshot, subjectInput, bodyInput]);

  const cancelPendingPreview = useCallback((): void => {
    if (previewTimerRef.current !== null) {
      window.clearTimeout(previewTimerRef.current);
      previewTimerRef.current = null;
    }
    if (previewAbortRef.current !== null) {
      previewAbortRef.current.abort();
      previewAbortRef.current = null;
    }
  }, []);

  const runPreviewWith = useCallback(
    async (
      key: string,
      loc: string,
      subject: string,
      bodyMarkdown: string,
      variables: Record<string, string>,
    ): Promise<void> => {
      if (previewTimerRef.current !== null) {
        window.clearTimeout(previewTimerRef.current);
        previewTimerRef.current = null;
      }
      if (previewAbortRef.current !== null) {
        previewAbortRef.current.abort();
      }
      const controller = new AbortController();
      previewAbortRef.current = controller;
      const seq = previewSeqRef.current + 1;
      previewSeqRef.current = seq;

      setPreviewStatus('loading');
      setPreviewError('');

      try {
        const response = await fetch('/admin/mail/preview', {
          method: 'POST',
          credentials: 'same-origin',
          headers: csrfHeaders(),
          signal: controller.signal,
          body: JSON.stringify({
            templateKey: key,
            locale: loc,
            subject,
            bodyMarkdown,
            variables,
          }),
        });

        if (seq !== previewSeqRef.current) {
          return;
        }

        const payload: unknown = await response.json().catch(() => null);
        if (seq !== previewSeqRef.current) {
          return;
        }

        if (!response.ok || payload === null || typeof payload !== 'object') {
          setPreviewStatus('error');
          setPreviewError(extractErrorMessage(payload, t('admin.mail.previewError')));
          return;
        }

        setPreview(payload as EmailTemplatePreviewDto);
        setPreviewStatus('live');
      } catch (error) {
        if (error instanceof DOMException && error.name === 'AbortError') {
          return;
        }
        if (seq !== previewSeqRef.current) {
          return;
        }
        setPreviewStatus('error');
        setPreviewError(t('admin.mail.previewError'));
      } finally {
        if (previewAbortRef.current === controller) {
          previewAbortRef.current = null;
        }
      }
    },
    [t],
  );

  const schedulePreview = useCallback(
    (
      key: string,
      loc: string,
      subject: string,
      bodyMarkdown: string,
      variables: Record<string, string>,
      immediate = false,
    ): void => {
      if (previewTimerRef.current !== null) {
        window.clearTimeout(previewTimerRef.current);
        previewTimerRef.current = null;
      }
      if (immediate) {
        void runPreviewWith(key, loc, subject, bodyMarkdown, variables);
        return;
      }
      previewTimerRef.current = window.setTimeout(() => {
        previewTimerRef.current = null;
        void runPreviewWith(key, loc, subject, bodyMarkdown, variables);
      }, PREVIEW_DEBOUNCE_MS);
    },
    [runPreviewWith],
  );

  function handleSubjectChange(next: string): void {
    pushUndoSnapshot({ subject: subjectInput, body: bodyInput }, false);
    setSubjectInput(next);
    schedulePreview(selectedKey, selectedLocale, next, bodyInput, activeSampleVariables);
  }

  function handleBodyChange(next: string): void {
    pushUndoSnapshot({ subject: subjectInput, body: bodyInput }, false);
    setBodyInput(next);
    schedulePreview(selectedKey, selectedLocale, subjectInput, next, activeSampleVariables);
  }

  function undoEdit(): void {
    const snap = undoStackRef.current.pop();
    if (!snap) {
      return;
    }
    setUndoCount(undoStackRef.current.length);
    lastSnapshotAtRef.current = 0;
    setSubjectInput(snap.subject);
    setBodyInput(snap.body);
    schedulePreview(selectedKey, selectedLocale, snap.subject, snap.body, activeSampleVariables);
  }

  function ensureSampleVariables(key: string, loc: string): Record<string, string> {
    const id = cacheKey(key, loc);
    const existing = sampleVarsCache[id];
    if (existing) {
      return existing;
    }
    const entry = findTemplate(templatesList, key, loc);
    const defaults = buildDefaultSampleVariables(entry?.allowedVariables ?? [], loc);
    setSampleVarsCache((prev) => ({ ...prev, [id]: defaults }));
    return defaults;
  }

  function updateSampleVariable(varName: string, value: string): void {
    const id = cacheKey(selectedKey, selectedLocale);
    const nextVars = { ...activeSampleVariables, [varName]: value };
    setSampleVarsCache((prev) => ({ ...prev, [id]: nextVars }));
    schedulePreview(selectedKey, selectedLocale, subjectInput, bodyInput, nextVars);
  }

  function resetSampleVariables(): void {
    const id = cacheKey(selectedKey, selectedLocale);
    const defaults = buildDefaultSampleVariables(allowedVariables, selectedLocale);
    setSampleVarsCache((prev) => ({ ...prev, [id]: defaults }));
    schedulePreview(selectedKey, selectedLocale, subjectInput, bodyInput, defaults, true);
  }

  function loadTemplateIntoEditor(key: string, loc: string): void {
    cancelPendingPreview();
    const entry = findTemplate(templatesList, key, loc);
    const nextSubject = entry?.subject ?? '';
    const nextBody = entry?.bodyMarkdown ?? '';
    setSubjectInput(nextSubject);
    setBodyInput(nextBody);
    setEnabledInput(entry?.enabled ?? true);
    undoStackRef.current = [];
    lastSnapshotAtRef.current = 0;
    setUndoCount(0);
    setPreview(null);
    setPreviewError('');
    setSaveStatus('');
    setErrorMessage('');
    setTestResult(null);
    setTestError('');
    const vars = ensureSampleVariables(key, loc);
    schedulePreview(key, loc, nextSubject, nextBody, vars, true);
  }

  function selectKey(key: string): void {
    if (key === selectedKey) {
      return;
    }
    setSelectedKey(key);
    loadTemplateIntoEditor(key, selectedLocale);
  }

  function selectLocale(loc: string): void {
    if (loc === selectedLocale) {
      return;
    }
    setSelectedLocale(loc);
    loadTemplateIntoEditor(selectedKey, loc);
  }

  function discardChanges(): void {
    if (!currentTemplate) {
      return;
    }
    setSubjectInput(currentTemplate.subject);
    setBodyInput(currentTemplate.bodyMarkdown);
    setEnabledInput(currentTemplate.enabled);
    undoStackRef.current = [];
    lastSnapshotAtRef.current = 0;
    setUndoCount(0);
    setSaveStatus('');
    setErrorMessage('');
    schedulePreview(
      selectedKey,
      selectedLocale,
      currentTemplate.subject,
      currentTemplate.bodyMarkdown,
      activeSampleVariables,
      true,
    );
  }

  const saveTemplate = useCallback(async (): Promise<void> => {
    if (!canManage || saving) {
      return;
    }
    setErrorMessage('');
    setSaveStatus('');

    if (subjectInput.trim() === '') {
      setErrorMessage(t('admin.mail.validationSubjectRequired'));
      return;
    }
    if (bodyInput.trim() === '') {
      setErrorMessage(t('admin.mail.validationBodyRequired'));
      return;
    }

    setSaving(true);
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
      const payload: unknown = await response.json().catch(() => null);
      if (!response.ok) {
        setErrorMessage(extractErrorMessage(payload, t('admin.mail.saveError')));
        return;
      }
      const record =
        payload !== null && typeof payload === 'object'
          ? (payload as { ok?: boolean; template?: EmailTemplateDto })
          : null;
      if (record?.template) {
        const updated = record.template;
        setTemplatesList((prev) => {
          const idx = prev.findIndex(
            (entry) =>
              entry.templateKey === updated.templateKey && entry.locale === updated.locale,
          );
          if (idx >= 0) {
            const copy = [...prev];
            copy[idx] = updated;
            return copy;
          }
          return [...prev, updated];
        });
        if (updated.templateKey === selectedKey && updated.locale === selectedLocale) {
          setSubjectInput(updated.subject);
          setBodyInput(updated.bodyMarkdown);
          setEnabledInput(updated.enabled);
        }
      }
      setSaveStatus(t('admin.mail.saveSuccess'));
      router.reload({
        only: ['templates'],
      });
    } catch {
      setErrorMessage(t('admin.mail.saveError'));
    } finally {
      setSaving(false);
    }
  }, [canManage, saving, selectedKey, selectedLocale, subjectInput, bodyInput, enabledInput, t]);

  async function sendTestEmail(): Promise<void> {
    if (!canManage || sendingTest) {
      return;
    }
    setTestResult(null);
    setTestError('');
    const to = testRecipient.trim();
    if (!isValidEmail(to)) {
      setTestError(t('admin.mail.testEmailInvalid'));
      return;
    }
    setSendingTest(true);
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
      const payload: unknown = await response.json().catch(() => null);
      if (!response.ok) {
        setTestError(extractErrorMessage(payload, t('admin.mail.testError')));
        return;
      }
      const record =
        payload !== null && typeof payload === 'object'
          ? (payload as { ok?: boolean; result?: SendTestEmailResultDto })
          : null;
      if (record?.result) {
        setTestResult(record.result);
      } else {
        setTestResult({
          to,
          templateKey: selectedKey,
          locale: selectedLocale,
          subject: subjectInput,
          messageId: null,
        });
      }
    } catch {
      setTestError(t('admin.mail.testError'));
    } finally {
      setSendingTest(false);
    }
  }

  // Initial preview render on mount.
  useEffect(() => {
    void runPreviewWith(
      initialKey,
      initialLocale,
      initialTemplate?.subject ?? '',
      initialTemplate?.bodyMarkdown ?? '',
      buildDefaultSampleVariables(initialTemplate?.allowedVariables ?? [], initialLocale),
    );
    return () => {
      cancelPendingPreview();
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  // Global Ctrl/Cmd+S shortcut.
  useEffect(() => {
    function onGlobalKeydown(event: KeyboardEvent): void {
      if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === 's') {
        if (canManage && !saving) {
          event.preventDefault();
          void saveTemplate();
        }
      }
    }
    window.addEventListener('keydown', onGlobalKeydown);
    return () => {
      window.removeEventListener('keydown', onGlobalKeydown);
    };
  }, [canManage, saving, saveTemplate]);

  return (
    <AppLayout maxWidth="full">
      <Head title={t('admin.mail.title')} />

      <div className="flex flex-col gap-5">
        {!canManage ? (
          <Alert variant="info" role="status">
            <Info className="mt-0.5 size-4 shrink-0 text-info" aria-hidden="true" />
            <AlertDescription className="text-sm text-foreground/90">
              {t('admin.mail.description')}
            </AlertDescription>
          </Alert>
        ) : null}

        <EmailTemplateSelector
          templates={selectorItems}
          selectedKey={selectedKey}
          supportedLocales={supportedLocales}
          selectedLocale={selectedLocale}
          enabled={enabledInput}
          canManage={canManage}
          dirty={dirty}
          saving={saving}
          activeDriverLabel={activeDriverLabel}
          onSelectKey={selectKey}
          onSelectLocale={selectLocale}
          onEnabledChange={setEnabledInput}
          onDiscard={discardChanges}
          onSave={() => {
            void saveTemplate();
          }}
          onOpenTest={() => {
            setTestResult(null);
            setTestError('');
            setTestDialogOpen(true);
          }}
        />

        {errorMessage ? (
          <Alert variant="destructive" role="alert">
            <TriangleAlert className="mt-0.5 size-4 shrink-0 text-destructive" aria-hidden="true" />
            <AlertDescription className="text-sm text-foreground/90">{errorMessage}</AlertDescription>
          </Alert>
        ) : null}

        {saveStatus ? (
          <Alert variant="success" role="status">
            <CheckCircle2 className="mt-0.5 size-4 shrink-0 text-success" aria-hidden="true" />
            <AlertDescription className="text-sm text-foreground/90">{saveStatus}</AlertDescription>
          </Alert>
        ) : null}

        {/* Narrow viewport (<xl) pane switch */}
        <div
          role="tablist"
          aria-label={t('admin.mail.studio.paneSwitchLabel')}
          className="inline-flex w-full items-center gap-1 rounded-lg bg-muted p-1 xl:hidden"
        >
          <button
            id="mail-studio-tab-composer"
            type="button"
            role="tab"
            aria-selected={activePane === 'composer'}
            aria-controls="mail-studio-pane-composer"
            className={cn(
              'inline-flex min-h-9 flex-1 items-center justify-center rounded-md px-3 py-1.5 text-sm font-medium transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring',
              activePane === 'composer'
                ? 'bg-background text-foreground shadow-sm'
                : 'text-muted-foreground hover:text-foreground',
            )}
            onClick={() => setActivePane('composer')}
          >
            {t('admin.mail.studio.paneComposer')}
          </button>
          <button
            id="mail-studio-tab-preview"
            type="button"
            role="tab"
            aria-selected={activePane === 'preview'}
            aria-controls="mail-studio-pane-preview"
            className={cn(
              'inline-flex min-h-9 flex-1 items-center justify-center rounded-md px-3 py-1.5 text-sm font-medium transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring',
              activePane === 'preview'
                ? 'bg-background text-foreground shadow-sm'
                : 'text-muted-foreground hover:text-foreground',
            )}
            onClick={() => setActivePane('preview')}
          >
            {t('admin.mail.studio.panePreview')}
          </button>
        </div>

        {/* Split Studio Workspace */}
        <div className="grid items-stretch gap-5 xl:grid-cols-12">
          <div
            id="mail-studio-pane-composer"
            className={cn(
              'min-w-0 xl:col-span-6 xl:flex xl:flex-col',
              activePane === 'composer' ? 'flex flex-col' : 'hidden',
            )}
          >
            <EmailComposerPane
              subject={subjectInput}
              body={bodyInput}
              onSubjectChange={handleSubjectChange}
              onBodyChange={handleBodyChange}
              maxSubjectLength={MAX_SUBJECT_LENGTH}
              maxBodyLength={MAX_BODY_LENGTH}
              canManage={canManage}
              allowedVariables={allowedVariables}
              unknownVariables={preview?.unknownVariables ?? []}
              sampleVariables={activeSampleVariables}
              activeField={activeField}
              canUndo={undoCount > 0}
              onFocusField={setActiveField}
              onBeforeActionEdit={recordActionSnapshot}
              onUndo={undoEdit}
              onUpdateSampleVariable={updateSampleVariable}
              onResetSampleVariables={resetSampleVariables}
            />
          </div>

          <div
            id="mail-studio-pane-preview"
            className={cn(
              'min-w-0 xl:col-span-6 xl:flex xl:flex-col',
              activePane === 'preview' ? 'flex flex-col' : 'hidden',
            )}
          >
            <EmailPreviewPane
              preview={preview}
              status={previewStatus}
              errorMessage={previewError}
              fallbackSubject={subjectInput}
              sampleVariables={activeSampleVariables}
              onRefresh={() => {
                void runPreviewWith(
                  selectedKey,
                  selectedLocale,
                  subjectInput,
                  bodyInput,
                  activeSampleVariables,
                );
              }}
            />
          </div>
        </div>

        {canManage ? (
          <EmailTestSendPanel
            open={testDialogOpen}
            onOpenChange={setTestDialogOpen}
            recipient={testRecipient}
            onRecipientChange={setTestRecipient}
            activeDriverLabel={activeDriverLabel}
            templateLabel={templateLabel(selectedKey)}
            selectedLocale={selectedLocale}
            dirty={dirty}
            sending={sendingTest}
            testResult={testResult}
            testError={testError}
            onSend={() => {
              void sendTestEmail();
            }}
          />
        ) : null}
      </div>
    </AppLayout>
  );
}
