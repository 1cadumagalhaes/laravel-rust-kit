import { useRef, useState, type KeyboardEvent } from 'react';
import {
  Bold,
  Check,
  ChevronDown,
  ChevronRight,
  Code,
  Heading1,
  Heading2,
  Italic,
  Link2,
  List,
  Minus,
  MousePointerClick,
  Quote,
  RotateCcw,
  TriangleAlert,
  Undo2,
  type LucideIcon,
} from 'lucide-react';
import {
  Alert,
  AlertDescription,
  AlertTitle,
  Badge,
  Button,
  Input,
  Label,
} from '@/components/ui';
import { useI18n } from '@/hooks/useI18n';
import { cn } from '@/lib/utils';
import {
  countWords,
  formatVariableToken,
  type StudioActiveField,
  type ToolbarAction,
} from './types';

export interface EmailComposerPaneProps {
  subject: string;
  body: string;
  onSubjectChange: (value: string) => void;
  onBodyChange: (value: string) => void;
  maxSubjectLength: number;
  maxBodyLength: number;
  canManage: boolean;
  allowedVariables: string[];
  unknownVariables: string[];
  sampleVariables: Record<string, string>;
  activeField: StudioActiveField;
  canUndo: boolean;
  onFocusField: (field: StudioActiveField) => void;
  onBeforeActionEdit: () => void;
  onUndo: () => void;
  onUpdateSampleVariable: (key: string, value: string) => void;
  onResetSampleVariables: () => void;
}

const SYNTAX_HINTS = ['# H1', '**bold**', '[button:Label](url)', '> quote', '---'];

export function EmailComposerPane({
  subject,
  body,
  onSubjectChange,
  onBodyChange,
  maxSubjectLength,
  maxBodyLength,
  canManage,
  allowedVariables,
  unknownVariables,
  sampleVariables,
  activeField,
  canUndo,
  onFocusField,
  onBeforeActionEdit,
  onUndo,
  onUpdateSampleVariable,
  onResetSampleVariables,
}: EmailComposerPaneProps) {
  const { t, formatNumber } = useI18n();
  const subjectInputRef = useRef<HTMLInputElement | null>(null);
  const bodyTextareaRef = useRef<HTMLTextAreaElement | null>(null);
  const [sampleDrawerOpen, setSampleDrawerOpen] = useState(false);

  const bodyWordCount = countWords(body);
  const activeFieldLabel =
    activeField === 'subject'
      ? t('admin.mail.studio.fieldSubject')
      : t('admin.mail.studio.fieldBody');

  function isVariableUsed(varName: string): boolean {
    const token = formatVariableToken(varName);
    return subject.includes(token) || body.includes(token);
  }

  function formatUnknownVars(vars: string[]): string {
    return vars.map((name) => formatVariableToken(name)).join(', ');
  }

  function insertIntoActiveField(text: string): void {
    if (!canManage) {
      return;
    }

    if (activeField === 'subject') {
      const el = subjectInputRef.current;
      const start = el?.selectionStart ?? subject.length;
      const end = el?.selectionEnd ?? subject.length;
      const next = `${subject.slice(0, start)}${text}${subject.slice(end)}`;
      if (next.length > maxSubjectLength) {
        return;
      }
      onBeforeActionEdit();
      onSubjectChange(next);
      const cursor = start + text.length;
      requestAnimationFrame(() => {
        el?.focus();
        el?.setSelectionRange(cursor, cursor);
      });
      return;
    }

    const el = bodyTextareaRef.current;
    const start = el?.selectionStart ?? body.length;
    const end = el?.selectionEnd ?? body.length;
    const next = `${body.slice(0, start)}${text}${body.slice(end)}`;
    if (next.length > maxBodyLength) {
      return;
    }
    onBeforeActionEdit();
    onBodyChange(next);
    const cursor = start + text.length;
    requestAnimationFrame(() => {
      el?.focus();
      el?.setSelectionRange(cursor, cursor);
    });
  }

  function applyBodyMutation(
    compute: (
      value: string,
      start: number,
      end: number,
    ) => { value: string; selStart: number; selEnd: number } | null,
  ): void {
    if (!canManage) {
      return;
    }
    const el = bodyTextareaRef.current;
    const start = el?.selectionStart ?? body.length;
    const end = el?.selectionEnd ?? body.length;
    const result = compute(body, start, end);
    if (!result || result.value.length > maxBodyLength) {
      return;
    }
    onBeforeActionEdit();
    onFocusField('body');
    onBodyChange(result.value);
    requestAnimationFrame(() => {
      el?.focus();
      el?.setSelectionRange(result.selStart, result.selEnd);
    });
  }

  function wrapSelection(prefix: string, suffix: string, placeholder: string): void {
    applyBodyMutation((value, start, end) => {
      const selected = value.slice(start, end);
      const inner = selected !== '' ? selected : placeholder;
      const inserted = `${prefix}${inner}${suffix}`;
      const next = `${value.slice(0, start)}${inserted}${value.slice(end)}`;
      const selStart = start + prefix.length;
      const selEnd = selStart + inner.length;
      return { value: next, selStart, selEnd };
    });
  }

  function prefixCurrentLines(prefix: string, placeholder: string): void {
    applyBodyMutation((value, start, end) => {
      const lineStart = value.lastIndexOf('\n', Math.max(0, start - 1)) + 1;
      const nextNewline = value.indexOf('\n', end);
      const lineEnd = nextNewline === -1 ? value.length : nextNewline;
      const segment = value.slice(lineStart, lineEnd);

      const prefixed =
        segment === ''
          ? `${prefix}${placeholder}`
          : segment
              .split('\n')
              .map((line) => (line.startsWith(prefix) ? line : `${prefix}${line}`))
              .join('\n');

      const next = `${value.slice(0, lineStart)}${prefixed}${value.slice(lineEnd)}`;
      if (segment === '') {
        return {
          value: next,
          selStart: lineStart + prefix.length,
          selEnd: lineStart + prefixed.length,
        };
      }
      return {
        value: next,
        selStart: lineStart,
        selEnd: lineStart + prefixed.length,
      };
    });
  }

  function insertBlock(snippet: string): void {
    applyBodyMutation((value, start, end) => {
      const before = value.slice(0, start);
      const after = value.slice(end);
      const needsLeadingNl = before.length > 0 && !before.endsWith('\n');
      const normalizedBefore = needsLeadingNl ? `${before}\n` : before;
      const next = `${normalizedBefore}${snippet}${after}`;
      const cursor = normalizedBefore.length + snippet.length;
      return { value: next, selStart: cursor, selEnd: cursor };
    });
  }

  function runToolbarAction(action: ToolbarAction): void {
    if (!canManage) {
      return;
    }

    switch (action) {
      case 'h1':
        prefixCurrentLines('# ', t('admin.mail.studio.defaultHeadingText'));
        break;
      case 'h2':
        prefixCurrentLines('## ', t('admin.mail.studio.defaultHeadingText'));
        break;
      case 'bold':
        wrapSelection('**', '**', t('admin.mail.studio.defaultBoldText'));
        break;
      case 'italic':
        wrapSelection('*', '*', t('admin.mail.studio.defaultItalicText'));
        break;
      case 'code':
        wrapSelection('`', '`', t('admin.mail.studio.defaultCodeText'));
        break;
      case 'list':
        prefixCurrentLines('- ', t('admin.mail.studio.defaultListItem'));
        break;
      case 'quote':
        prefixCurrentLines('> ', t('admin.mail.studio.defaultQuoteText'));
        break;
      case 'divider':
        insertBlock('\n---\n');
        break;
      case 'link': {
        const placeholder = t('admin.mail.studio.defaultLinkText');
        applyBodyMutation((value, start, end) => {
          const selected = value.slice(start, end) || placeholder;
          const url = 'https://';
          const inserted = `[${selected}](${url})`;
          const next = `${value.slice(0, start)}${inserted}${value.slice(end)}`;
          const urlStart = start + selected.length + 3;
          return { value: next, selStart: urlStart, selEnd: urlStart + url.length };
        });
        break;
      }
      case 'button': {
        const ctaLabel = t('admin.mail.studio.defaultButtonText');
        const urlToken = formatVariableToken('action_url');
        insertBlock(`\n[button:${ctaLabel}](${urlToken})\n`);
        break;
      }
      case 'undo':
        onUndo();
        break;
    }
  }

  function onBodyKeydown(event: KeyboardEvent<HTMLTextAreaElement>): void {
    if (!canManage) {
      return;
    }
    const mod = event.ctrlKey || event.metaKey;
    if (!mod) {
      return;
    }
    const key = event.key.toLowerCase();
    if (key === 'b') {
      event.preventDefault();
      runToolbarAction('bold');
    } else if (key === 'i') {
      event.preventDefault();
      runToolbarAction('italic');
    } else if (key === 'k') {
      event.preventDefault();
      runToolbarAction('link');
    } else if (key === 'z' && !event.shiftKey && canUndo) {
      event.preventDefault();
      onUndo();
    }
  }

  const toolbarButtons: Array<{
    action: Exclude<ToolbarAction, 'undo'>;
    label: string;
    icon: LucideIcon;
  }> = [
    { action: 'h1', label: t('admin.mail.studio.tool.h1'), icon: Heading1 },
    { action: 'h2', label: t('admin.mail.studio.tool.h2'), icon: Heading2 },
    { action: 'bold', label: t('admin.mail.studio.tool.bold'), icon: Bold },
    { action: 'italic', label: t('admin.mail.studio.tool.italic'), icon: Italic },
    { action: 'code', label: t('admin.mail.studio.tool.code'), icon: Code },
    { action: 'list', label: t('admin.mail.studio.tool.list'), icon: List },
    { action: 'quote', label: t('admin.mail.studio.tool.quote'), icon: Quote },
    { action: 'divider', label: t('admin.mail.studio.tool.divider'), icon: Minus },
    { action: 'link', label: t('admin.mail.studio.tool.link'), icon: Link2 },
    { action: 'button', label: t('admin.mail.studio.tool.button'), icon: MousePointerClick },
  ];

  return (
    <section
      className="flex h-full min-w-0 flex-1 flex-col gap-5 rounded-xl border border-border bg-card p-5 shadow-[var(--shadow-card)]"
      aria-label={t('admin.mail.editorTitle')}
    >
      {/* Subject field */}
      <div className="grid gap-1.5">
        <div className="flex items-center justify-between gap-2">
          <Label
            htmlFor="mail-subject"
            className="text-xs font-semibold uppercase tracking-wide text-muted-foreground"
          >
            {t('admin.mail.subjectLabel')}
          </Label>
          <span className="text-xs text-muted-foreground tabular-nums">
            {formatNumber(subject.length)} / {formatNumber(maxSubjectLength)}
          </span>
        </div>
        <Input
          ref={subjectInputRef}
          id="mail-subject"
          value={subject}
          type="text"
          maxLength={maxSubjectLength}
          disabled={!canManage}
          placeholder={t('admin.mail.studio.subjectPlaceholder')}
          autoComplete="off"
          onChange={(event) => onSubjectChange(event.target.value)}
          onFocus={() => onFocusField('subject')}
        />
      </div>

      {/* Unknown variables warning banner */}
      {unknownVariables.length > 0 ? (
        <Alert variant="warning" role="alert">
          <TriangleAlert className="mt-0.5 size-4 shrink-0 text-warning" aria-hidden="true" />
          <div className="grid gap-0.5">
            <AlertTitle className="text-xs font-semibold">
              {t('admin.mail.previewUnknownVarsTitle')}
            </AlertTitle>
            <AlertDescription className="text-xs text-foreground/90">
              {t('admin.mail.previewUnknownVarsBody', {
                vars: formatUnknownVars(unknownVariables),
              })}
            </AlertDescription>
          </div>
        </Alert>
      ) : null}

      {/* Variable Chips Strip */}
      {allowedVariables.length > 0 ? (
        <div className="grid gap-2 rounded-lg border border-border bg-muted/35 p-3">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <span className="text-xs font-medium text-foreground">
              {t('admin.mail.variablesLabel')}
            </span>
            <Badge
              variant="outline"
              className="px-2 py-0.5 text-[11px] font-normal text-muted-foreground"
            >
              {t('admin.mail.studio.activeFieldLabel', { field: activeFieldLabel })}
            </Badge>
          </div>
          <div className="flex flex-wrap gap-1.5">
            {allowedVariables.map((varName) => {
              const token = formatVariableToken(varName);
              const used = isVariableUsed(varName);
              return (
                <button
                  key={varName}
                  type="button"
                  disabled={!canManage}
                  aria-label={
                    used
                      ? t('admin.mail.studio.variableUsedLabel', { name: token })
                      : t('admin.mail.studio.variableInsertLabel', {
                          name: token,
                          field: activeFieldLabel,
                        })
                  }
                  className={cn(
                    'inline-flex min-h-8 items-center gap-1.5 rounded-md border px-2.5 py-1 font-mono text-xs transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background disabled:cursor-not-allowed disabled:opacity-50',
                    used
                      ? 'border-success/40 bg-success/10 text-foreground hover:bg-success/15'
                      : 'border-border bg-background text-foreground hover:bg-accent hover:text-accent-foreground',
                  )}
                  onClick={() => insertIntoActiveField(token)}
                >
                  {used ? (
                    <Check className="size-3 shrink-0 text-success" aria-hidden="true" />
                  ) : (
                    <span
                      className="size-1.5 shrink-0 rounded-full bg-muted-foreground/45"
                      aria-hidden="true"
                    />
                  )}
                  <span>{token}</span>
                </button>
              );
            })}
          </div>
        </div>
      ) : null}

      {/* Markdown Composer (Toolbar + Textarea + Footer Stats/Hints) */}
      <div className="flex flex-1 flex-col gap-1.5">
        <div className="flex items-center justify-between gap-2">
          <Label
            htmlFor="mail-body"
            className="text-xs font-semibold uppercase tracking-wide text-muted-foreground"
          >
            {t('admin.mail.bodyLabel')}
          </Label>
          <span className="text-xs text-muted-foreground tabular-nums">
            {t('admin.mail.studio.charAndWordCount', {
              chars: formatNumber(body.length),
              words: formatNumber(bodyWordCount),
            })}
          </span>
        </div>

        <div className="flex flex-1 flex-col overflow-hidden rounded-lg border border-input bg-background focus-within:ring-2 focus-within:ring-ring focus-within:ring-offset-2 focus-within:ring-offset-background">
          {/* Rich Formatting Toolbar */}
          <div
            role="toolbar"
            aria-label={t('admin.mail.studio.toolbarLabel')}
            className="flex flex-wrap items-center gap-0.5 border-b border-border bg-muted/40 px-1.5 py-1.5"
          >
            {toolbarButtons.map((item) => {
              const Icon = item.icon;
              return (
                <button
                  key={item.action}
                  type="button"
                  disabled={!canManage}
                  aria-label={item.label}
                  title={item.label}
                  className="inline-flex min-h-9 min-w-9 items-center justify-center rounded-md text-muted-foreground transition-colors hover:bg-accent hover:text-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring disabled:cursor-not-allowed disabled:opacity-40"
                  onClick={() => runToolbarAction(item.action)}
                >
                  <Icon className="size-4" aria-hidden="true" />
                </button>
              );
            })}

            <span className="mx-1 h-5 w-px bg-border" aria-hidden="true" />

            <button
              type="button"
              disabled={!canManage || !canUndo}
              aria-label={t('admin.mail.studio.tool.undo')}
              title={t('admin.mail.studio.tool.undo')}
              className="inline-flex min-h-9 min-w-9 items-center justify-center rounded-md text-muted-foreground transition-colors hover:bg-accent hover:text-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring disabled:cursor-not-allowed disabled:opacity-40"
              onClick={() => runToolbarAction('undo')}
            >
              <Undo2 className="size-4" aria-hidden="true" />
            </button>
          </div>

          {/* Body Textarea */}
          <textarea
            ref={bodyTextareaRef}
            id="mail-body"
            value={body}
            rows={14}
            maxLength={maxBodyLength}
            disabled={!canManage}
            placeholder={t('admin.mail.studio.bodyPlaceholder')}
            className="block min-h-[360px] w-full flex-1 resize-y border-0 bg-transparent px-3.5 py-3 font-mono text-sm leading-relaxed text-foreground placeholder:text-muted-foreground focus:outline-none disabled:cursor-not-allowed disabled:opacity-60"
            onChange={(event) => onBodyChange(event.target.value)}
            onFocus={() => onFocusField('body')}
            onKeyDown={onBodyKeydown}
          />

          {/* Syntax Hint Bar */}
          <div
            className="flex flex-wrap items-center gap-x-3 gap-y-1 border-t border-border bg-muted/30 px-3 py-1.5"
            aria-label={t('admin.mail.studio.syntaxHintLabel')}
          >
            {SYNTAX_HINTS.map((hint) => (
              <code key={hint} className="font-mono text-[11px] text-muted-foreground">
                {hint}
              </code>
            ))}
          </div>
        </div>
      </div>

      {/* Collapsible Sample Data (Variables) Drawer */}
      <div className="rounded-lg border border-border bg-muted/20">
        <button
          type="button"
          aria-expanded={sampleDrawerOpen}
          aria-controls="mail-sample-variables-panel"
          className="flex min-h-10 w-full items-center justify-between gap-2 px-3 py-2 text-start text-xs font-medium text-foreground transition-colors hover:bg-accent/40 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-inset"
          onClick={() => setSampleDrawerOpen((prev) => !prev)}
        >
          <span className="inline-flex items-center gap-1.5">
            {sampleDrawerOpen ? (
              <ChevronDown className="size-4 shrink-0 text-muted-foreground" aria-hidden="true" />
            ) : (
              <ChevronRight className="size-4 shrink-0 text-muted-foreground" aria-hidden="true" />
            )}
            <span>{t('admin.mail.studio.sampleDataHeading')}</span>
          </span>
          <span className="text-[11px] font-normal text-muted-foreground tabular-nums">
            {t('admin.mail.studio.sampleDataCount', {
              count: formatNumber(allowedVariables.length),
            })}
          </span>
        </button>

        {sampleDrawerOpen ? (
          <div
            id="mail-sample-variables-panel"
            className="grid gap-3 border-t border-border px-3 py-3"
          >
            <div className="flex flex-wrap items-center justify-between gap-2">
              <p className="text-xs text-muted-foreground">
                {t('admin.mail.studio.sampleDataHint')}
              </p>
              {allowedVariables.length > 0 ? (
                <Button
                  variant="ghost"
                  size="sm"
                  className="min-h-8 px-2 text-xs"
                  onClick={onResetSampleVariables}
                >
                  <RotateCcw className="size-3" aria-hidden="true" />
                  {t('admin.mail.studio.sampleDataReset')}
                </Button>
              ) : null}
            </div>

            {allowedVariables.length === 0 ? (
              <p className="text-xs text-muted-foreground">
                {t('admin.mail.studio.sampleDataEmpty')}
              </p>
            ) : (
              <div className="grid gap-2.5 sm:grid-cols-2">
                {allowedVariables.map((varName) => (
                  <div key={varName} className="grid gap-1">
                    <Label
                      htmlFor={`mail-sample-${varName}`}
                      className="font-mono text-[11px] text-muted-foreground"
                    >
                      {varName}
                    </Label>
                    <Input
                      id={`mail-sample-${varName}`}
                      type="text"
                      className="h-9 text-xs"
                      value={sampleVariables[varName] ?? ''}
                      autoComplete="off"
                      onChange={(event) => onUpdateSampleVariable(varName, event.target.value)}
                    />
                  </div>
                ))}
              </div>
            )}
          </div>
        ) : null}
      </div>
    </section>
  );
}

export default EmailComposerPane;
