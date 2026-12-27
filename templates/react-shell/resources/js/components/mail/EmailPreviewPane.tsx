import { useEffect, useRef, useState } from 'react';
import {
  Check,
  Code2,
  Copy,
  Eye,
  FileText,
  Loader2,
  Mail,
  Monitor,
  RefreshCw,
  Smartphone,
  TriangleAlert,
} from 'lucide-react';
import { Alert, AlertDescription, Button } from '@/components/ui';
import { useI18n } from '@/hooks/useI18n';
import { cn } from '@/lib/utils';
import type { EmailTemplatePreviewDto } from '@/types/admin';
import type { PreviewMode, PreviewStatus, PreviewViewport } from './types';

export interface EmailPreviewPaneProps {
  preview: EmailTemplatePreviewDto | null;
  status: PreviewStatus;
  errorMessage: string;
  fallbackSubject: string;
  sampleVariables: Record<string, string>;
  onRefresh: () => void;
}

export function EmailPreviewPane({
  preview,
  status,
  errorMessage,
  fallbackSubject,
  sampleVariables,
  onRefresh,
}: EmailPreviewPaneProps) {
  const { t } = useI18n();
  const [viewport, setViewport] = useState<PreviewViewport>('desktop');
  const [mode, setMode] = useState<PreviewMode>('visual');
  const [copiedTarget, setCopiedTarget] = useState<'text' | 'source' | null>(null);
  const [copyError, setCopyError] = useState(false);
  const copyResetTimerRef = useRef<number | null>(null);

  useEffect(() => {
    return () => {
      if (copyResetTimerRef.current !== null) {
        window.clearTimeout(copyResetTimerRef.current);
      }
    };
  }, []);

  const envelopeFrom = sampleVariables.support_email?.trim() || 'support@example.test';
  const envelopeTo = sampleVariables.user_name?.trim() || 'recipient@example.test';
  const envelopeSubject =
    preview?.subject && preview.subject.trim() !== ''
      ? preview.subject
      : fallbackSubject || '—';

  const statusMeta = (() => {
    switch (status) {
      case 'loading':
        return {
          label: t('admin.mail.studio.previewStatusLoading'),
          dotClass: 'bg-info',
          pillClass: 'border-info/30 bg-info/10 text-foreground',
        };
      case 'live':
        return {
          label: t('admin.mail.studio.previewStatusLive'),
          dotClass: 'bg-success',
          pillClass: 'border-success/30 bg-success/10 text-foreground',
        };
      case 'error':
        return {
          label: t('admin.mail.studio.previewStatusError'),
          dotClass: 'bg-destructive',
          pillClass: 'border-destructive/30 bg-destructive/10 text-foreground',
        };
      case 'idle':
      default:
        return {
          label: t('admin.mail.studio.previewStatusIdle'),
          dotClass: 'bg-muted-foreground/50',
          pillClass: 'border-border bg-muted text-muted-foreground',
        };
    }
  })();

  const modeTabs = [
    { id: 'visual' as const, label: t('admin.mail.studio.modeVisual'), icon: Eye },
    { id: 'text' as const, label: t('admin.mail.studio.modeText'), icon: FileText },
    { id: 'source' as const, label: t('admin.mail.studio.modeSource'), icon: Code2 },
  ];

  async function copyOutput(target: 'text' | 'source', content: string): Promise<void> {
    setCopyError(false);
    try {
      if (typeof navigator !== 'undefined' && navigator.clipboard?.writeText) {
        await navigator.clipboard.writeText(content);
      } else {
        throw new Error('clipboard unavailable');
      }
      setCopiedTarget(target);
      if (copyResetTimerRef.current !== null) {
        window.clearTimeout(copyResetTimerRef.current);
      }
      copyResetTimerRef.current = window.setTimeout(() => {
        setCopiedTarget(null);
      }, 2000);
    } catch {
      setCopyError(true);
    }
  }

  return (
    <section
      className="@container flex h-full min-w-0 flex-1 flex-col overflow-hidden rounded-xl border border-border bg-card shadow-[var(--shadow-card)]"
      aria-label={t('admin.mail.previewTitle')}
    >
      {/* Preview Controls Bar */}
      <div className="flex flex-wrap items-center justify-between gap-2 border-b border-border bg-muted/35 px-3 py-2.5 @[620px]:flex-nowrap">
        {/* Output Mode Segmented Tabs */}
        <div
          role="tablist"
          aria-label={t('admin.mail.studio.modeLabel')}
          className="inline-flex shrink-0 flex-wrap items-center gap-0.5 rounded-lg bg-muted p-0.5 @[620px]:flex-nowrap"
        >
          {modeTabs.map((tab) => {
            const Icon = tab.icon;
            const selected = mode === tab.id;
            return (
              <button
                key={tab.id}
                id={`mail-preview-tab-${tab.id}`}
                type="button"
                role="tab"
                aria-selected={selected}
                aria-controls={`mail-preview-panel-${tab.id}`}
                className={cn(
                  'inline-flex min-h-8 items-center gap-1.5 whitespace-nowrap rounded-md px-2.5 py-1 text-xs font-medium transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background',
                  selected
                    ? 'bg-background text-foreground shadow-sm'
                    : 'text-muted-foreground hover:text-foreground',
                )}
                onClick={() => setMode(tab.id)}
              >
                <Icon className="size-3.5 shrink-0" aria-hidden="true" />
                <span className="whitespace-nowrap">{tab.label}</span>
              </button>
            );
          })}
        </div>

        {/* Status Pill + Viewport Switcher + Manual Refresh */}
        <div className="flex shrink-0 flex-wrap items-center gap-2 @[620px]:flex-nowrap">
          <span
            role="status"
            className={cn(
              'inline-flex items-center gap-1.5 whitespace-nowrap rounded-full border px-2.5 py-1 text-[11px] font-medium leading-none',
              statusMeta.pillClass,
            )}
          >
            {status === 'loading' ? (
              <Loader2 className="size-3 animate-spin" aria-hidden="true" />
            ) : (
              <span
                className={cn('size-1.5 rounded-full', statusMeta.dotClass)}
                aria-hidden="true"
              />
            )}
            {statusMeta.label}
          </span>

          {mode === 'visual' ? (
            <div
              role="group"
              aria-label={t('admin.mail.studio.viewportLabel')}
              className="inline-flex items-center gap-0.5 rounded-lg bg-muted p-0.5"
            >
              <button
                type="button"
                aria-pressed={viewport === 'desktop'}
                aria-label={t('admin.mail.studio.viewportDesktop')}
                title={t('admin.mail.studio.viewportDesktop')}
                className={cn(
                  'inline-flex min-h-8 min-w-8 items-center justify-center rounded-md transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring',
                  viewport === 'desktop'
                    ? 'bg-background text-foreground shadow-sm'
                    : 'text-muted-foreground hover:text-foreground',
                )}
                onClick={() => setViewport('desktop')}
              >
                <Monitor className="size-3.5" aria-hidden="true" />
              </button>
              <button
                type="button"
                aria-pressed={viewport === 'mobile'}
                aria-label={t('admin.mail.studio.viewportMobileHint')}
                title={t('admin.mail.studio.viewportMobileHint')}
                className={cn(
                  'inline-flex min-h-8 min-w-8 items-center justify-center rounded-md transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring',
                  viewport === 'mobile'
                    ? 'bg-background text-foreground shadow-sm'
                    : 'text-muted-foreground hover:text-foreground',
                )}
                onClick={() => setViewport('mobile')}
              >
                <Smartphone className="size-3.5" aria-hidden="true" />
              </button>
            </div>
          ) : null}

          <button
            type="button"
            aria-label={t('admin.mail.studio.previewRefresh')}
            title={t('admin.mail.studio.previewRefresh')}
            disabled={status === 'loading'}
            className="inline-flex min-h-9 min-w-9 items-center justify-center rounded-md border border-border bg-background text-muted-foreground transition-colors hover:bg-accent hover:text-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring disabled:cursor-not-allowed disabled:opacity-50"
            onClick={onRefresh}
          >
            <RefreshCw
              className={cn('size-3.5', status === 'loading' && 'animate-spin')}
              aria-hidden="true"
            />
          </button>
        </div>
      </div>

      {/* Email Client Envelope Header */}
      <div className="grid gap-1.5 border-b border-border bg-background px-4 py-3">
        <div className="flex items-baseline gap-2 text-xs">
          <span className="w-12 shrink-0 text-muted-foreground">
            {t('admin.mail.studio.envelopeFrom')}
          </span>
          <span className="truncate font-mono text-foreground">{envelopeFrom}</span>
        </div>
        <div className="flex items-baseline gap-2 text-xs">
          <span className="w-12 shrink-0 text-muted-foreground">
            {t('admin.mail.studio.envelopeTo')}
          </span>
          <span className="truncate text-foreground">{envelopeTo}</span>
        </div>
        <div className="flex items-baseline gap-2 pt-0.5 text-xs">
          <span className="w-12 shrink-0 text-muted-foreground">
            {t('admin.mail.studio.envelopeSubject')}
          </span>
          <p className="min-w-0 break-words text-sm font-semibold text-foreground">
            {envelopeSubject}
          </p>
        </div>
      </div>

      {/* Error Notice */}
      {errorMessage ? (
        <div className="px-4 pt-3">
          <Alert variant="destructive" role="alert">
            <TriangleAlert className="mt-0.5 size-4 shrink-0 text-destructive" aria-hidden="true" />
            <AlertDescription className="text-xs text-foreground/90">
              {errorMessage}
            </AlertDescription>
          </Alert>
        </div>
      ) : null}

      {/* Preview Body Area */}
      <div className="flex flex-1 flex-col bg-muted/35 p-3 sm:p-5">
        {!preview && status === 'loading' ? (
          <div className="flex min-h-[600px] flex-1 flex-col items-center justify-center gap-2 rounded-lg border border-dashed border-border bg-background px-6 text-center">
            <Loader2 className="size-6 animate-spin text-muted-foreground" aria-hidden="true" />
            <p className="text-sm text-muted-foreground">
              {t('admin.mail.studio.previewLoadingOverlay')}
            </p>
          </div>
        ) : !preview ? (
          <div className="flex min-h-[600px] flex-1 flex-col items-center justify-center gap-2 rounded-lg border border-dashed border-border bg-background px-6 text-center">
            <Mail className="size-6 text-muted-foreground" aria-hidden="true" />
            <p className="text-sm text-muted-foreground">{t('admin.mail.previewEmpty')}</p>
          </div>
        ) : (
          <>
            {/* Visual (HTML) iframe */}
            <div
              id="mail-preview-panel-visual"
              role="tabpanel"
              aria-labelledby="mail-preview-tab-visual"
              className={cn('flex-1 flex-col', mode === 'visual' ? 'flex' : 'hidden')}
            >
              <div
                className={cn(
                  'flex flex-1 flex-col overflow-hidden bg-white transition-[max-width] duration-200',
                  viewport === 'mobile'
                    ? 'mx-auto w-[375px] max-w-full rounded-2xl border-2 border-border shadow-md'
                    : 'mx-auto w-full rounded-lg border border-border shadow-sm',
                )}
              >
                <iframe
                  sandbox=""
                  srcDoc={preview.html}
                  title={t('admin.mail.previewFrameTitle')}
                  className="block min-h-[600px] w-full flex-1 border-0 bg-white"
                />
              </div>
            </div>

            {/* Plain Text */}
            <div
              id="mail-preview-panel-text"
              role="tabpanel"
              aria-labelledby="mail-preview-tab-text"
              className={cn('flex-1 flex-col gap-2', mode === 'text' ? 'flex' : 'hidden')}
            >
              <div className="flex items-center justify-between gap-2">
                <span className="text-xs font-medium text-muted-foreground">
                  {t('admin.mail.previewTabText')}
                </span>
                <Button
                  variant="outline"
                  size="sm"
                  className="min-h-8 px-2.5 text-xs"
                  onClick={() => {
                    void copyOutput('text', preview.text);
                  }}
                >
                  {copiedTarget === 'text' ? (
                    <Check className="size-3.5 text-success" aria-hidden="true" />
                  ) : (
                    <Copy className="size-3.5" aria-hidden="true" />
                  )}
                  {copiedTarget === 'text'
                    ? t('admin.mail.studio.copied')
                    : t('admin.mail.studio.copyText')}
                </Button>
              </div>
              {copyError ? (
                <p className="text-xs text-destructive" role="alert">
                  {t('admin.mail.studio.copyError')}
                </p>
              ) : null}
              {preview.text ? (
                <pre
                  className="min-h-[560px] flex-1 overflow-auto whitespace-pre-wrap break-words rounded-lg border border-border bg-background p-4 font-mono text-xs leading-relaxed text-foreground"
                  tabIndex={0}
                >
                  {preview.text}
                </pre>
              ) : (
                <p className="rounded-lg border border-dashed border-border bg-background p-6 text-center text-xs text-muted-foreground">
                  {t('admin.mail.studio.textEmpty')}
                </p>
              )}
            </div>

            {/* HTML Source */}
            <div
              id="mail-preview-panel-source"
              role="tabpanel"
              aria-labelledby="mail-preview-tab-source"
              className={cn('flex-1 flex-col gap-2', mode === 'source' ? 'flex' : 'hidden')}
            >
              <div className="flex items-center justify-between gap-2">
                <span className="text-xs font-medium text-muted-foreground">
                  {t('admin.mail.studio.modeSource')}
                </span>
                <Button
                  variant="outline"
                  size="sm"
                  className="min-h-8 px-2.5 text-xs"
                  onClick={() => {
                    void copyOutput('source', preview.html);
                  }}
                >
                  {copiedTarget === 'source' ? (
                    <Check className="size-3.5 text-success" aria-hidden="true" />
                  ) : (
                    <Copy className="size-3.5" aria-hidden="true" />
                  )}
                  {copiedTarget === 'source'
                    ? t('admin.mail.studio.copied')
                    : t('admin.mail.studio.copyHtml')}
                </Button>
              </div>
              {copyError ? (
                <p className="text-xs text-destructive" role="alert">
                  {t('admin.mail.studio.copyError')}
                </p>
              ) : null}
              {preview.html ? (
                <pre
                  className="min-h-[560px] flex-1 overflow-auto whitespace-pre-wrap break-words rounded-lg border border-border bg-background p-4 font-mono text-xs leading-relaxed text-foreground"
                  tabIndex={0}
                >
                  {preview.html}
                </pre>
              ) : (
                <p className="rounded-lg border border-dashed border-border bg-background p-6 text-center text-xs text-muted-foreground">
                  {t('admin.mail.studio.sourceEmpty')}
                </p>
              )}
            </div>
          </>
        )}
      </div>
    </section>
  );
}

export default EmailPreviewPane;
