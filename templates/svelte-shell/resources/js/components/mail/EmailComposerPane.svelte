<script lang="ts">
  import { tick } from 'svelte';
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
  } from '@lucide/svelte';
  import Alert from '@/components/ui/Alert.svelte';
  import AlertDescription from '@/components/ui/AlertDescription.svelte';
  import AlertTitle from '@/components/ui/AlertTitle.svelte';
  import Badge from '@/components/ui/Badge.svelte';
  import Button from '@/components/ui/Button.svelte';
  import Input from '@/components/ui/Input.svelte';
  import Label from '@/components/ui/Label.svelte';
  import { useI18n } from '@/lib/i18n.svelte';
  import {
    countWords,
    formatVariableToken,
    type StudioActiveField,
    type ToolbarAction,
  } from './types';

  interface Props {
    subject?: string;
    body?: string;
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

  let {
    subject = $bindable(''),
    body = $bindable(''),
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
  }: Props = $props();

  const i18n = useI18n();
  const t = i18n.t;
  const formatNumber = i18n.formatNumber;

  let subjectWrapperRef = $state<HTMLDivElement | null>(null);
  let bodyTextareaRef = $state<HTMLTextAreaElement | null>(null);
  let sampleDrawerOpen = $state(false);

  const bodyWordCount = $derived(countWords(body));

  const activeFieldLabel = $derived(
    activeField === 'subject'
      ? t('admin.mail.studio.fieldSubject')
      : t('admin.mail.studio.fieldBody'),
  );

  const syntaxHints = ['# H1', '**bold**', '[button:Label](url)', '> quote', '---'];

  function getSubjectInputEl(): HTMLInputElement | null {
    return subjectWrapperRef?.querySelector('input') ?? null;
  }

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
      const el = getSubjectInputEl();
      const start = el?.selectionStart ?? subject.length;
      const end = el?.selectionEnd ?? subject.length;
      const next = `${subject.slice(0, start)}${text}${subject.slice(end)}`;
      if (next.length > maxSubjectLength) {
        return;
      }
      onBeforeActionEdit();
      subject = next;
      const cursor = start + text.length;
      void tick().then(() => {
        el?.focus();
        el?.setSelectionRange(cursor, cursor);
      });
      return;
    }

    const el = bodyTextareaRef;
    const start = el?.selectionStart ?? body.length;
    const end = el?.selectionEnd ?? body.length;
    const next = `${body.slice(0, start)}${text}${body.slice(end)}`;
    if (next.length > maxBodyLength) {
      return;
    }
    onBeforeActionEdit();
    body = next;
    const cursor = start + text.length;
    void tick().then(() => {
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
    const el = bodyTextareaRef;
    const start = el?.selectionStart ?? body.length;
    const end = el?.selectionEnd ?? body.length;
    const result = compute(body, start, end);
    if (!result || result.value.length > maxBodyLength) {
      return;
    }
    onBeforeActionEdit();
    onFocusField('body');
    body = result.value;
    void tick().then(() => {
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

  function onBodyKeydown(event: KeyboardEvent): void {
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

  const toolbarButtons = $derived([
    {
      action: 'h1' as const,
      label: t('admin.mail.studio.tool.h1'),
      icon: Heading1,
      disabled: !canManage,
    },
    {
      action: 'h2' as const,
      label: t('admin.mail.studio.tool.h2'),
      icon: Heading2,
      disabled: !canManage,
    },
    {
      action: 'bold' as const,
      label: t('admin.mail.studio.tool.bold'),
      icon: Bold,
      disabled: !canManage,
    },
    {
      action: 'italic' as const,
      label: t('admin.mail.studio.tool.italic'),
      icon: Italic,
      disabled: !canManage,
    },
    {
      action: 'code' as const,
      label: t('admin.mail.studio.tool.code'),
      icon: Code,
      disabled: !canManage,
    },
    {
      action: 'list' as const,
      label: t('admin.mail.studio.tool.list'),
      icon: List,
      disabled: !canManage,
    },
    {
      action: 'quote' as const,
      label: t('admin.mail.studio.tool.quote'),
      icon: Quote,
      disabled: !canManage,
    },
    {
      action: 'divider' as const,
      label: t('admin.mail.studio.tool.divider'),
      icon: Minus,
      disabled: !canManage,
    },
    {
      action: 'link' as const,
      label: t('admin.mail.studio.tool.link'),
      icon: Link2,
      disabled: !canManage,
    },
    {
      action: 'button' as const,
      label: t('admin.mail.studio.tool.button'),
      icon: MousePointerClick,
      disabled: !canManage,
    },
  ]);
</script>

<section
  class="flex h-full min-w-0 flex-1 flex-col gap-5 rounded-xl border border-border bg-card p-5 shadow-[var(--shadow-card)]"
  aria-label={t('admin.mail.editorTitle')}
>
  <!-- Subject field -->
  <div bind:this={subjectWrapperRef} class="grid gap-1.5">
    <div class="flex items-center justify-between gap-2">
      <Label
        for="mail-subject"
        class="text-xs font-semibold uppercase tracking-wide text-muted-foreground"
      >
        {t('admin.mail.subjectLabel')}
      </Label>
      <span class="text-xs text-muted-foreground tabular-nums">
        {formatNumber(subject.length)} / {formatNumber(maxSubjectLength)}
      </span>
    </div>
    <Input
      id="mail-subject"
      bind:value={subject}
      type="text"
      maxlength={maxSubjectLength}
      disabled={!canManage}
      placeholder={t('admin.mail.studio.subjectPlaceholder')}
      autocomplete="off"
      onfocus={() => onFocusField('subject')}
    />
  </div>

  <!-- Unknown variables warning banner -->
  {#if unknownVariables.length > 0}
    <Alert variant="warning" role="alert">
      <TriangleAlert class="mt-0.5 size-4 shrink-0 text-warning" aria-hidden="true" />
      <div class="grid gap-0.5">
        <AlertTitle class="text-xs font-semibold">
          {t('admin.mail.unknownVarsTitle')}
        </AlertTitle>
        <AlertDescription class="text-xs text-foreground/90">
          {t('admin.mail.unknownVarsDescription', {
            vars: formatUnknownVars(unknownVariables),
          })}
        </AlertDescription>
      </div>
    </Alert>
  {/if}

  <!-- Variable Chips Strip -->
  {#if allowedVariables.length > 0}
    <div class="grid gap-2 rounded-lg border border-border bg-muted/35 p-3">
      <div class="flex flex-wrap items-center justify-between gap-2">
        <span class="text-xs font-medium text-foreground">
          {t('admin.mail.variablesLabel')}
        </span>
        <Badge
          variant="outline"
          class="px-2 py-0.5 text-[11px] font-normal text-muted-foreground"
        >
          {t('admin.mail.studio.activeFieldLabel', { field: activeFieldLabel })}
        </Badge>
      </div>
      <div class="flex flex-wrap gap-1.5">
        {#each allowedVariables as varName (varName)}
          {const used = $derived(isVariableUsed(varName))}
          {const token = $derived(formatVariableToken(varName))}
          <button
            type="button"
            disabled={!canManage}
            aria-label={used
              ? t('admin.mail.studio.variableUsedLabel', { name: token })
              : t('admin.mail.studio.variableInsertLabel', {
                  name: token,
                  field: activeFieldLabel,
                })}
            class="inline-flex min-h-8 items-center gap-1.5 rounded-md border px-2.5 py-1 font-mono text-xs transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background disabled:cursor-not-allowed disabled:opacity-50 {used
              ? 'border-success/40 bg-success/10 text-foreground hover:bg-success/15'
              : 'border-border bg-background text-foreground hover:bg-accent hover:text-accent-foreground'}"
            onclick={() => insertIntoActiveField(token)}
          >
            {#if used}
              <Check class="size-3 shrink-0 text-success" aria-hidden="true" />
            {:else}
              <span
                class="size-1.5 shrink-0 rounded-full bg-muted-foreground/45"
                aria-hidden="true"
              ></span>
            {/if}
            <span>{token}</span>
          </button>
        {/each}
      </div>
    </div>
  {/if}

  <!-- Markdown Composer (Toolbar + Textarea + Footer Stats/Hints) -->
  <div class="flex flex-1 flex-col gap-1.5">
    <div class="flex items-center justify-between gap-2">
      <Label
        for="mail-body"
        class="text-xs font-semibold uppercase tracking-wide text-muted-foreground"
      >
        {t('admin.mail.bodyLabel')}
      </Label>
      <span class="text-xs text-muted-foreground tabular-nums">
        {t('admin.mail.studio.charAndWordCount', {
          chars: formatNumber(body.length),
          words: formatNumber(bodyWordCount),
        })}
      </span>
    </div>

    <div
      class="flex flex-1 flex-col overflow-hidden rounded-lg border border-input bg-background focus-within:ring-2 focus-within:ring-ring focus-within:ring-offset-2 focus-within:ring-offset-background"
    >
      <!-- Rich Formatting Toolbar -->
      <div
        role="toolbar"
        aria-label={t('admin.mail.studio.toolbarLabel')}
        class="flex flex-wrap items-center gap-0.5 border-b border-border bg-muted/40 px-1.5 py-1.5"
      >
        {#each toolbarButtons as item (item.action)}
          <button
            type="button"
            disabled={item.disabled}
            aria-label={item.label}
            title={item.label}
            class="inline-flex min-h-9 min-w-9 items-center justify-center rounded-md text-muted-foreground transition-colors hover:bg-accent hover:text-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring disabled:cursor-not-allowed disabled:opacity-40"
            onclick={() => runToolbarAction(item.action)}
          >
            <item.icon class="size-4" aria-hidden="true" />
          </button>
        {/each}

        <span class="mx-1 h-5 w-px bg-border" aria-hidden="true"></span>

        <button
          type="button"
          disabled={!canManage || !canUndo}
          aria-label={t('admin.mail.studio.tool.undo')}
          title={t('admin.mail.studio.tool.undo')}
          class="inline-flex min-h-9 min-w-9 items-center justify-center rounded-md text-muted-foreground transition-colors hover:bg-accent hover:text-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring disabled:cursor-not-allowed disabled:opacity-40"
          onclick={() => runToolbarAction('undo')}
        >
          <Undo2 class="size-4" aria-hidden="true" />
        </button>
      </div>

      <!-- Body Textarea -->
      <textarea
        id="mail-body"
        bind:this={bodyTextareaRef}
        bind:value={body}
        rows={14}
        maxlength={maxBodyLength}
        disabled={!canManage}
        placeholder={t('admin.mail.studio.bodyPlaceholder')}
        class="block min-h-[360px] w-full flex-1 resize-y border-0 bg-transparent px-3.5 py-3 font-mono text-sm leading-relaxed text-foreground placeholder:text-muted-foreground focus:outline-none disabled:cursor-not-allowed disabled:opacity-60"
        onfocus={() => onFocusField('body')}
        onkeydown={onBodyKeydown}
      ></textarea>

      <!-- Syntax Hint Bar -->
      <div
        class="flex flex-wrap items-center gap-x-3 gap-y-1 border-t border-border bg-muted/30 px-3 py-1.5"
        aria-label={t('admin.mail.studio.syntaxHintLabel')}
      >
        {#each syntaxHints as hint (hint)}
          <code class="font-mono text-[11px] text-muted-foreground">{hint}</code>
        {/each}
      </div>
    </div>
  </div>

  <!-- Collapsible Sample Data (Variables) Drawer -->
  <div class="rounded-lg border border-border bg-muted/20">
    <button
      type="button"
      aria-expanded={sampleDrawerOpen}
      aria-controls="mail-sample-variables-panel"
      class="flex min-h-10 w-full items-center justify-between gap-2 px-3 py-2 text-start text-xs font-medium text-foreground transition-colors hover:bg-accent/40 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-inset"
      onclick={() => {
        sampleDrawerOpen = !sampleDrawerOpen;
      }}
    >
      <span class="inline-flex items-center gap-1.5">
        {#if sampleDrawerOpen}
          <ChevronDown class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" />
        {:else}
          <ChevronRight class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" />
        {/if}
        <span>{t('admin.mail.studio.sampleDataHeading')}</span>
      </span>
      <span class="text-[11px] font-normal text-muted-foreground tabular-nums">
        {t('admin.mail.studio.sampleDataCount', {
          count: formatNumber(allowedVariables.length),
        })}
      </span>
    </button>

    <div
      hidden={!sampleDrawerOpen}
      id="mail-sample-variables-panel"
      class="grid gap-3 border-t border-border px-3 py-3"
    >
      <div class="flex flex-wrap items-center justify-between gap-2">
        <p class="text-xs text-muted-foreground">
          {t('admin.mail.studio.sampleDataHint')}
        </p>
        {#if allowedVariables.length > 0}
          <Button
            variant="ghost"
            size="sm"
            class="min-h-8 px-2 text-xs"
            onclick={onResetSampleVariables}
          >
            <RotateCcw class="size-3" aria-hidden="true" />
            {t('admin.mail.studio.sampleDataReset')}
          </Button>
        {/if}
      </div>

      {#if allowedVariables.length === 0}
        <p class="text-xs text-muted-foreground">
          {t('admin.mail.studio.sampleDataEmpty')}
        </p>
      {:else}
        <div class="grid gap-2.5 sm:grid-cols-2">
          {#each allowedVariables as varName (varName)}
            <div class="grid gap-1">
              <Label
                for="mail-sample-{varName}"
                class="font-mono text-[11px] text-muted-foreground"
              >
                {varName}
              </Label>
              <Input
                id="mail-sample-{varName}"
                type="text"
                class="h-9 text-xs"
                value={sampleVariables[varName] ?? ''}
                autocomplete="off"
                oninput={(event) =>
                  onUpdateSampleVariable(varName, event.currentTarget.value)}
              />
            </div>
          {/each}
        </div>
      {/if}
    </div>
  </div>
</section>
