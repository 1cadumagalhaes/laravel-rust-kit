import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { Head } from '@inertiajs/react';
import {
  CheckCircle2,
  Eye,
  Mail as MailIcon,
  RefreshCw,
  Save,
  Send,
  TriangleAlert,
} from 'lucide-react';
import {
  Alert,
  AlertDescription,
  AlertTitle,
  Badge,
  Button,
  Card,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
  Input,
  Label,
  Switch,
  Tabs,
  type TabItem,
} from '@/components/ui';
import AppLayout from '@/layouts/AppLayout';
import { useI18n } from '@/hooks/useI18n';
import { isValidEmail } from '@/lib/validation';
import { csrfHeaders, extractErrorMessage } from '@/lib/webauthn';
import { cn } from '@/lib/utils';
import type {
  AdminMailPageProps,
  EmailTemplateDto,
  EmailTemplatePreviewDto,
  SendTestEmailResultDto,
} from '@/types/admin';

export type AdminMailProps = AdminMailPageProps & {
  mailDriver?: string | null;
};

const KNOWN_TEMPLATE_KEYS = new Set([
  'welcome',
  'verify_email',
  'password_reset',
  'magic_link',
  'pwyw_delivery',
]);

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null;
}

function parseTemplateDto(value: unknown): EmailTemplateDto | null {
  if (!isRecord(value)) {
    return null;
  }
  if (
    typeof value.templateKey !== 'string' ||
    typeof value.locale !== 'string' ||
    typeof value.subject !== 'string' ||
    typeof value.bodyMarkdown !== 'string' ||
    typeof value.enabled !== 'boolean' ||
    typeof value.isCustom !== 'boolean' ||
    !Array.isArray(value.allowedVariables)
  ) {
    return null;
  }
  return {
    id: typeof value.id === 'string' ? value.id : null,
    templateKey: value.templateKey,
    locale: value.locale,
    subject: value.subject,
    bodyMarkdown: value.bodyMarkdown,
    enabled: value.enabled,
    isCustom: value.isCustom,
    allowedVariables: value.allowedVariables.filter((item): item is string => typeof item === 'string'),
    updatedBy: typeof value.updatedBy === 'string' ? value.updatedBy : null,
    updatedAt: typeof value.updatedAt === 'string' ? value.updatedAt : null,
  };
}

function parsePreviewDto(value: unknown): EmailTemplatePreviewDto | null {
  if (!isRecord(value)) {
    return null;
  }
  if (
    typeof value.templateKey !== 'string' ||
    typeof value.locale !== 'string' ||
    typeof value.subject !== 'string' ||
    typeof value.html !== 'string' ||
    typeof value.text !== 'string' ||
    !Array.isArray(value.allowedVariables) ||
    !Array.isArray(value.unknownVariables)
  ) {
    return null;
  }
  return {
    templateKey: value.templateKey,
    locale: value.locale,
    subject: value.subject,
    html: value.html,
    text: value.text,
    allowedVariables: value.allowedVariables.filter((item): item is string => typeof item === 'string'),
    unknownVariables: value.unknownVariables.filter((item): item is string => typeof item === 'string'),
  };
}

function parseTestEmailResult(value: unknown): SendTestEmailResultDto | null {
  if (!isRecord(value) || value.ok !== true || !isRecord(value.result)) {
    return null;
  }
  const result = value.result;
  if (
    typeof result.to !== 'string' ||
    typeof result.templateKey !== 'string' ||
    typeof result.locale !== 'string' ||
    typeof result.subject !== 'string'
  ) {
    return null;
  }
  return {
    to: result.to,
    templateKey: result.templateKey,
    locale: result.locale,
    subject: result.subject,
    messageId: typeof result.messageId === 'string' ? result.messageId : null,
  };
}

function findTemplate(
  templates: EmailTemplateDto[],
  templateKey: string,
  locale: string,
): EmailTemplateDto | undefined {
  return templates.find((item) => item.templateKey === templateKey && item.locale === locale);
}

export default function Mail(props: AdminMailProps) {
  const { t, formatDate } = useI18n();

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

  const initialLocale = supportedLocales[0] ?? 'en';
  const initialKey = supportedKeys[0] ?? props.templates[0]?.templateKey ?? '';
  const initialTemplate = findTemplate(props.templates, initialKey, initialLocale);

  const [templates, setTemplates] = useState<EmailTemplateDto[]>(props.templates);
  const [selectedLocale, setSelectedLocale] = useState<string>(initialLocale);
  const [selectedKey, setSelectedKey] = useState<string>(initialKey);

  const [subject, setSubject] = useState<string>(initialTemplate?.subject ?? '');
  const [bodyMarkdown, setBodyMarkdown] = useState<string>(initialTemplate?.bodyMarkdown ?? '');
  const [enabled, setEnabled] = useState<boolean>(initialTemplate?.enabled ?? true);

  const [saving, setSaving] = useState(false);
  const [saveSuccess, setSaveSuccess] = useState<string>('');
  const [saveError, setSaveError] = useState<string>('');

  const [preview, setPreview] = useState<EmailTemplatePreviewDto | null>(null);
  const [previewLoading, setPreviewLoading] = useState(false);
  const [previewError, setPreviewError] = useState<string>('');
  const [previewTab, setPreviewTab] = useState<string>('html');

  const [testRecipient, setTestRecipient] = useState<string>('');
  const [testSending, setTestSending] = useState(false);
  const [testSuccess, setTestSuccess] = useState<string>('');
  const [testError, setTestError] = useState<string>('');

  const subjectRef = useRef<HTMLInputElement>(null);
  const bodyRef = useRef<HTMLTextAreaElement>(null);
  const lastFocusedFieldRef = useRef<'subject' | 'body'>('body');
  const previewSeqRef = useRef(0);
  const skipNextDebounceRef = useRef(false);

  useEffect(() => {
    setTemplates(props.templates);
  }, [props.templates]);

  const selectedTemplate = useMemo(
    () => findTemplate(templates, selectedKey, selectedLocale),
    [templates, selectedKey, selectedLocale],
  );

  const activeDriverLabel =
    props.mailDriver && props.mailDriver.trim() !== ''
      ? props.mailDriver
      : t('admin.mail.driverConfigured');

  const loadPreview = useCallback(
    async (
      templateKey: string,
      locale: string,
      nextSubject: string,
      nextBodyMarkdown: string,
    ): Promise<void> => {
      if (templateKey === '') {
        return;
      }
      const seq = previewSeqRef.current + 1;
      previewSeqRef.current = seq;
      setPreviewLoading(true);
      setPreviewError('');
      try {
        const response = await fetch('/admin/mail/preview', {
          method: 'POST',
          credentials: 'same-origin',
          headers: csrfHeaders(),
          body: JSON.stringify({
            templateKey,
            locale,
            subject: nextSubject,
            bodyMarkdown: nextBodyMarkdown,
          }),
        });
        const payload: unknown = await response.json().catch(() => null);
        if (previewSeqRef.current !== seq) {
          return;
        }
        if (!response.ok) {
          setPreviewError(extractErrorMessage(payload, t('admin.mail.previewError')));
          return;
        }
        const parsed = parsePreviewDto(payload);
        if (!parsed) {
          setPreviewError(t('admin.mail.previewError'));
          return;
        }
        setPreview(parsed);
      } catch {
        if (previewSeqRef.current === seq) {
          setPreviewError(t('admin.mail.previewError'));
        }
      } finally {
        if (previewSeqRef.current === seq) {
          setPreviewLoading(false);
        }
      }
    },
    [t],
  );

  // Sync editor values and load an immediate preview when selection changes.
  useEffect(() => {
    if (selectedKey === '') {
      return;
    }
    const match = findTemplate(templates, selectedKey, selectedLocale);
    const nextSubject = match?.subject ?? '';
    const nextBody = match?.bodyMarkdown ?? '';
    const nextEnabled = match?.enabled ?? true;
    if (nextSubject !== subject || nextBody !== bodyMarkdown) {
      skipNextDebounceRef.current = true;
    }
    setSubject(nextSubject);
    setBodyMarkdown(nextBody);
    setEnabled(nextEnabled);
    setSaveSuccess('');
    setSaveError('');
    setTestSuccess('');
    setTestError('');
    void loadPreview(selectedKey, selectedLocale, nextSubject, nextBody);
    // Only re-run when the user switches template key or locale.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [selectedKey, selectedLocale]);

  // Debounce live preview updates while editing subject or body.
  useEffect(() => {
    if (selectedKey === '') {
      return;
    }
    if (skipNextDebounceRef.current) {
      skipNextDebounceRef.current = false;
      return;
    }
    const timer = window.setTimeout(() => {
      void loadPreview(selectedKey, selectedLocale, subject, bodyMarkdown);
    }, 350);
    return () => {
      window.clearTimeout(timer);
    };
  }, [subject, bodyMarkdown, selectedKey, selectedLocale, loadPreview]);

  function localeLabel(locale: string): string {
    if (locale === 'en') {
      return t('admin.mail.localeEn');
    }
    if (locale === 'pt-BR') {
      return t('admin.mail.localePtBr');
    }
    return locale;
  }

  function templateName(key: string): string {
    return KNOWN_TEMPLATE_KEYS.has(key) ? t(`admin.mail.templateNames.${key}`) : key;
  }

  function insertVariable(variable: string): void {
    const token = `{{${variable}}}`;
    const target = lastFocusedFieldRef.current;

    if (target === 'subject') {
      const input = subjectRef.current;
      const start = input?.selectionStart ?? subject.length;
      const end = input?.selectionEnd ?? start;
      const nextValue = `${subject.slice(0, start)}${token}${subject.slice(end)}`;
      setSubject(nextValue);
      requestAnimationFrame(() => {
        const el = subjectRef.current;
        if (el) {
          el.focus();
          const cursor = start + token.length;
          el.setSelectionRange(cursor, cursor);
        }
      });
      return;
    }

    const textarea = bodyRef.current;
    const start = textarea?.selectionStart ?? bodyMarkdown.length;
    const end = textarea?.selectionEnd ?? start;
    const nextValue = `${bodyMarkdown.slice(0, start)}${token}${bodyMarkdown.slice(end)}`;
    setBodyMarkdown(nextValue);
    requestAnimationFrame(() => {
      const el = bodyRef.current;
      if (el) {
        el.focus();
        const cursor = start + token.length;
        el.setSelectionRange(cursor, cursor);
      }
    });
  }

  async function handleSave(): Promise<void> {
    if (!selectedKey) {
      return;
    }
    setSaveSuccess('');
    setSaveError('');

    if (subject.trim() === '') {
      setSaveError(t('admin.mail.validationSubjectRequired'));
      subjectRef.current?.focus();
      return;
    }
    if (bodyMarkdown.trim() === '') {
      setSaveError(t('admin.mail.validationBodyRequired'));
      bodyRef.current?.focus();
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
          subject,
          bodyMarkdown,
          enabled,
        }),
      });
      const payload: unknown = await response.json().catch(() => null);
      if (!response.ok) {
        setSaveError(extractErrorMessage(payload, t('admin.mail.saveError')));
        return;
      }
      const savedTemplate =
        isRecord(payload) && 'template' in payload ? parseTemplateDto(payload.template) : null;
      if (savedTemplate) {
        setTemplates((prev) => {
          const idx = prev.findIndex(
            (item) =>
              item.templateKey === savedTemplate.templateKey &&
              item.locale === savedTemplate.locale,
          );
          if (idx === -1) {
            return [...prev, savedTemplate];
          }
          const copy = [...prev];
          copy[idx] = savedTemplate;
          return copy;
        });
      }
      setSaveSuccess(t('admin.mail.saveSuccess'));
    } catch {
      setSaveError(t('admin.mail.saveError'));
    } finally {
      setSaving(false);
    }
  }

  async function handleSendTest(): Promise<void> {
    if (!selectedKey) {
      return;
    }
    setTestSuccess('');
    setTestError('');

    const recipient = testRecipient.trim();
    if (!isValidEmail(recipient)) {
      setTestError(t('admin.mail.testEmailInvalid'));
      return;
    }

    setTestSending(true);
    try {
      const response = await fetch('/admin/mail/test', {
        method: 'POST',
        credentials: 'same-origin',
        headers: csrfHeaders(),
        body: JSON.stringify({
          to: recipient,
          templateKey: selectedKey,
          locale: selectedLocale,
          subject,
          bodyMarkdown,
        }),
      });
      const payload: unknown = await response.json().catch(() => null);
      if (!response.ok) {
        setTestError(extractErrorMessage(payload, t('admin.mail.testError')));
        return;
      }
      const result = parseTestEmailResult(payload);
      if (!result) {
        setTestError(t('admin.mail.testError'));
        return;
      }
      setTestSuccess(
        result.messageId
          ? t('admin.mail.testSuccessWithId', { to: result.to, id: result.messageId })
          : t('admin.mail.testSuccess', { to: result.to }),
      );
    } catch {
      setTestError(t('admin.mail.testError'));
    } finally {
      setTestSending(false);
    }
  }

  const previewTabs: TabItem[] = [
    { value: 'html', label: t('admin.mail.previewTabHtml') },
    { value: 'text', label: t('admin.mail.previewTabText') },
  ];

  const htmlPanel = preview ? (
    <iframe
      sandbox=""
      srcDoc={preview.html}
      title={t('admin.mail.previewFrameTitle')}
      className="min-h-80 w-full rounded-md border border-border bg-white"
    />
  ) : null;

  const textPanel = preview ? (
    <pre className="max-h-96 overflow-auto whitespace-pre-wrap break-words rounded-md border border-border bg-muted p-4 font-mono text-xs">
      {preview.text}
    </pre>
  ) : null;

  return (
    <AppLayout>
      <Head title={t('admin.mail.title')} />

      <div className="flex flex-col gap-6">
        <header className="flex flex-col gap-3 sm:flex-row sm:items-start sm:justify-between">
          <div className="grid gap-1">
            <h1 className="text-2xl font-semibold tracking-tight">{t('admin.mail.title')}</h1>
            <p className="text-sm text-muted-foreground">{t('admin.mail.description')}</p>
          </div>
          <Badge variant="outline" className="w-fit gap-1.5 px-3 py-1.5 text-xs font-medium">
            <MailIcon className="size-3.5 text-muted-foreground" aria-hidden="true" />
            <span className="text-muted-foreground">{t('admin.mail.activeDriver')}:</span>
            <code className="font-mono text-foreground">{activeDriverLabel}</code>
          </Badge>
        </header>

        <div className="grid gap-6 lg:grid-cols-12">
          <Card className="lg:col-span-4">
            <CardHeader className="gap-3">
              <CardTitle as="h2">{t('admin.mail.templatesHeading')}</CardTitle>
              <div className="grid gap-2">
                <span className="text-xs font-medium text-muted-foreground">
                  {t('admin.mail.localeLabel')}
                </span>
                <div className="flex flex-wrap gap-2" role="group" aria-label={t('admin.mail.localeLabel')}>
                  {supportedLocales.map((loc) => (
                    <Button
                      key={loc}
                      type="button"
                      size="sm"
                      variant={selectedLocale === loc ? 'default' : 'outline'}
                      aria-pressed={selectedLocale === loc}
                      onClick={() => setSelectedLocale(loc)}
                    >
                      {localeLabel(loc)}
                    </Button>
                  ))}
                </div>
              </div>
            </CardHeader>
            <CardContent>
              <ul className="grid gap-2">
                {supportedKeys.map((key) => {
                  const item = findTemplate(templates, key, selectedLocale);
                  const isSelected = key === selectedKey;
                  const isCustom = item?.isCustom ?? false;
                  const isDisabled = isCustom && !(item?.enabled ?? true);

                  return (
                    <li key={key}>
                      <button
                        type="button"
                        aria-current={isSelected ? 'true' : undefined}
                        onClick={() => setSelectedKey(key)}
                        className={cn(
                          'flex w-full flex-col gap-2 rounded-lg border p-3 text-start transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background',
                          isSelected
                            ? 'border-primary bg-primary/5'
                            : 'border-border bg-card hover:bg-accent/50',
                        )}
                      >
                        <div className="flex items-start justify-between gap-2">
                          <span className="text-sm font-medium text-foreground">
                            {templateName(key)}
                          </span>
                          <div className="flex shrink-0 flex-wrap justify-end gap-1">
                            <Badge variant={isCustom ? 'info' : 'secondary'}>
                              {isCustom ? t('admin.mail.badgeCustom') : t('admin.mail.badgeDefault')}
                            </Badge>
                            {isDisabled ? (
                              <Badge variant="warning">{t('admin.mail.badgeDisabled')}</Badge>
                            ) : null}
                          </div>
                        </div>
                        <code className="font-mono text-xs text-muted-foreground">{key}</code>
                      </button>
                    </li>
                  );
                })}
              </ul>
            </CardContent>
          </Card>

          <div className="flex flex-col gap-6 lg:col-span-8">
            <Card>
              <CardHeader>
                <div className="flex flex-wrap items-start justify-between gap-2">
                  <div className="grid gap-1">
                    <CardTitle as="h2">{t('admin.mail.editorTitle')}</CardTitle>
                    <CardDescription>{t('admin.mail.editorDescription')}</CardDescription>
                  </div>
                  {selectedTemplate?.updatedAt ? (
                    <span className="text-xs text-muted-foreground tabular-nums">
                      {t('admin.mail.updatedAtLabel', {
                        date: formatDate(selectedTemplate.updatedAt),
                      })}
                    </span>
                  ) : null}
                </div>
              </CardHeader>
              <CardContent className="grid gap-5">
                {!selectedTemplate ? (
                  <p className="text-sm text-muted-foreground">
                    {t('admin.mail.noTemplateSelected')}
                  </p>
                ) : (
                  <>
                    {saveSuccess ? (
                      <Alert variant="success" role="status">
                        <CheckCircle2
                          className="mt-0.5 size-5 shrink-0 text-success"
                          aria-hidden="true"
                        />
                        <AlertDescription className="text-foreground/90">
                          {saveSuccess}
                        </AlertDescription>
                      </Alert>
                    ) : null}
                    {saveError ? (
                      <Alert variant="destructive" role="alert">
                        <TriangleAlert
                          className="mt-0.5 size-5 shrink-0 text-destructive"
                          aria-hidden="true"
                        />
                        <AlertDescription className="text-foreground/90">
                          {saveError}
                        </AlertDescription>
                      </Alert>
                    ) : null}

                    <div className="flex items-start justify-between gap-4 rounded-lg border border-border bg-muted/30 p-4">
                      <div className="grid gap-1">
                        <Label htmlFor="mail-template-enabled">
                          {t('admin.mail.enabledLabel')}
                        </Label>
                        <p className="text-xs text-muted-foreground">
                          {t('admin.mail.enabledHint')}
                        </p>
                      </div>
                      <Switch
                        id="mail-template-enabled"
                        checked={enabled}
                        onCheckedChange={setEnabled}
                      />
                    </div>

                    {selectedTemplate.allowedVariables.length > 0 ? (
                      <div className="grid gap-2">
                        <div className="grid gap-0.5">
                          <span className="text-sm font-medium text-foreground">
                            {t('admin.mail.variablesLabel')}
                          </span>
                          <p className="text-xs text-muted-foreground">
                            {t('admin.mail.variablesHint')}
                          </p>
                        </div>
                        <div className="flex flex-wrap gap-2">
                          {selectedTemplate.allowedVariables.map((variable) => (
                            <button
                              key={variable}
                              type="button"
                              aria-label={t('admin.mail.insertVariableAria', { variable })}
                              onClick={() => insertVariable(variable)}
                              className="inline-flex min-h-8 items-center rounded-md border border-border bg-secondary px-2.5 py-1 font-mono text-xs text-secondary-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
                            >
                              {`{{${variable}}}`}
                            </button>
                          ))}
                        </div>
                      </div>
                    ) : null}

                    <form
                      className="grid gap-4"
                      noValidate
                      onSubmit={(event) => {
                        event.preventDefault();
                        void handleSave();
                      }}
                    >
                      <div className="grid gap-2">
                        <Label htmlFor="mail-template-subject">{t('admin.mail.subjectLabel')}</Label>
                        <Input
                          ref={subjectRef}
                          id="mail-template-subject"
                          type="text"
                          maxLength={200}
                          value={subject}
                          onChange={(event) => setSubject(event.target.value)}
                          onFocus={() => {
                            lastFocusedFieldRef.current = 'subject';
                          }}
                          placeholder={t('admin.mail.subjectPlaceholder')}
                        />
                      </div>

                      <div className="grid gap-2">
                        <Label htmlFor="mail-template-body">{t('admin.mail.bodyLabel')}</Label>
                        <textarea
                          ref={bodyRef}
                          id="mail-template-body"
                          maxLength={32768}
                          value={bodyMarkdown}
                          onChange={(event) => setBodyMarkdown(event.target.value)}
                          onFocus={() => {
                            lastFocusedFieldRef.current = 'body';
                          }}
                          placeholder={t('admin.mail.bodyPlaceholder')}
                          className="min-h-56 w-full rounded-md border border-input bg-background px-3 py-2 font-mono text-sm text-foreground shadow-sm transition-colors placeholder:text-muted-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background disabled:cursor-not-allowed disabled:opacity-50"
                        />
                      </div>

                      <div className="flex flex-wrap items-center gap-2">
                        <Button type="submit" disabled={saving}>
                          {saving ? (
                            <RefreshCw className="size-4 animate-spin" aria-hidden="true" />
                          ) : (
                            <Save className="size-4" aria-hidden="true" />
                          )}
                          {saving ? t('admin.mail.saving') : t('admin.mail.saveAction')}
                        </Button>
                        <Button
                          type="button"
                          variant="outline"
                          disabled={previewLoading}
                          onClick={() => {
                            void loadPreview(selectedKey, selectedLocale, subject, bodyMarkdown);
                          }}
                        >
                          <RefreshCw
                            className={cn('size-4', previewLoading && 'animate-spin')}
                            aria-hidden="true"
                          />
                          {t('admin.mail.previewRefresh')}
                        </Button>
                      </div>
                    </form>
                  </>
                )}
              </CardContent>
            </Card>

            <Card>
              <CardHeader className="flex flex-col gap-3 sm:flex-row sm:items-start sm:justify-between">
                <div className="grid gap-1">
                  <CardTitle as="h2" className="flex items-center gap-2">
                    <Eye className="size-4 text-muted-foreground" aria-hidden="true" />
                    {t('admin.mail.previewTitle')}
                  </CardTitle>
                  <CardDescription>{t('admin.mail.previewDescription')}</CardDescription>
                </div>
                <Button
                  type="button"
                  variant="outline"
                  size="sm"
                  disabled={previewLoading || selectedKey === ''}
                  onClick={() => {
                    void loadPreview(selectedKey, selectedLocale, subject, bodyMarkdown);
                  }}
                >
                  <RefreshCw
                    className={cn('size-4', previewLoading && 'animate-spin')}
                    aria-hidden="true"
                  />
                  {t('admin.mail.previewRefresh')}
                </Button>
              </CardHeader>
              <CardContent className="grid gap-4">
                {previewError ? (
                  <Alert variant="destructive" role="alert">
                    <TriangleAlert
                      className="mt-0.5 size-5 shrink-0 text-destructive"
                      aria-hidden="true"
                    />
                    <AlertDescription className="text-foreground/90">
                      {previewError}
                    </AlertDescription>
                  </Alert>
                ) : null}

                {preview && preview.unknownVariables.length > 0 ? (
                  <Alert variant="warning" role="status">
                    <TriangleAlert
                      className="mt-0.5 size-5 shrink-0 text-warning"
                      aria-hidden="true"
                    />
                    <div className="grid gap-1">
                      <AlertTitle>{t('admin.mail.previewUnknownVarsTitle')}</AlertTitle>
                      <AlertDescription className="text-foreground/90">
                        {t('admin.mail.previewUnknownVarsBody', {
                          vars: preview.unknownVariables.join(', '),
                        })}
                      </AlertDescription>
                    </div>
                  </Alert>
                ) : null}

                {previewLoading && !preview ? (
                  <p className="text-sm text-muted-foreground">{t('admin.mail.previewLoading')}</p>
                ) : preview ? (
                  <>
                    <div className="grid gap-1 rounded-md border border-border bg-muted/40 px-3 py-2">
                      <span className="text-xs font-medium text-muted-foreground">
                        {t('admin.mail.previewSubjectLabel')}
                      </span>
                      <p className="text-sm font-medium text-foreground">{preview.subject}</p>
                    </div>
                    <Tabs
                      value={previewTab}
                      onValueChange={setPreviewTab}
                      tabs={previewTabs}
                      panels={{ html: htmlPanel, text: textPanel }}
                    />
                  </>
                ) : (
                  <p className="text-sm text-muted-foreground">{t('admin.mail.previewEmpty')}</p>
                )}
              </CardContent>
            </Card>

            <Card>
              <CardHeader>
                <CardTitle as="h2" className="flex items-center gap-2">
                  <Send className="size-4 text-muted-foreground" aria-hidden="true" />
                  {t('admin.mail.testTitle')}
                </CardTitle>
                <CardDescription>{t('admin.mail.testDescription')}</CardDescription>
              </CardHeader>
              <CardContent className="grid gap-4">
                {testSuccess ? (
                  <Alert variant="success" role="status">
                    <CheckCircle2
                      className="mt-0.5 size-5 shrink-0 text-success"
                      aria-hidden="true"
                    />
                    <AlertDescription className="text-foreground/90">{testSuccess}</AlertDescription>
                  </Alert>
                ) : null}
                {testError ? (
                  <Alert variant="destructive" role="alert">
                    <TriangleAlert
                      className="mt-0.5 size-5 shrink-0 text-destructive"
                      aria-hidden="true"
                    />
                    <AlertDescription className="text-foreground/90">{testError}</AlertDescription>
                  </Alert>
                ) : null}

                <form
                  className="flex flex-col gap-3 sm:flex-row sm:items-end"
                  noValidate
                  onSubmit={(event) => {
                    event.preventDefault();
                    void handleSendTest();
                  }}
                >
                  <div className="grid min-w-0 flex-1 gap-2">
                    <Label htmlFor="mail-test-recipient">
                      {t('admin.mail.testRecipientLabel')}
                    </Label>
                    <Input
                      id="mail-test-recipient"
                      type="email"
                      value={testRecipient}
                      onChange={(event) => setTestRecipient(event.target.value)}
                      placeholder={t('admin.mail.testRecipientPlaceholder')}
                      autoComplete="email"
                    />
                  </div>
                  <Button type="submit" disabled={testSending || selectedKey === ''}>
                    {testSending ? (
                      <RefreshCw className="size-4 animate-spin" aria-hidden="true" />
                    ) : (
                      <Send className="size-4" aria-hidden="true" />
                    )}
                    {testSending ? t('admin.mail.testSending') : t('admin.mail.testSendAction')}
                  </Button>
                </form>
              </CardContent>
            </Card>
          </div>
        </div>
      </div>
    </AppLayout>
  );
}
