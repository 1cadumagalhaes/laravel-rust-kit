<script setup lang="ts">
import { computed, nextTick, ref } from 'vue';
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
} from 'lucide-vue-next';
import Alert from '@/components/ui/Alert.vue';
import AlertDescription from '@/components/ui/AlertDescription.vue';
import AlertTitle from '@/components/ui/AlertTitle.vue';
import Badge from '@/components/ui/Badge.vue';
import Button from '@/components/ui/Button.vue';
import Input from '@/components/ui/Input.vue';
import Label from '@/components/ui/Label.vue';
import { useI18n } from '@/composables/useI18n';
import {
  countWords,
  formatVariableToken,
  type StudioActiveField,
  type ToolbarAction,
} from './types';

const subject = defineModel<string>('subject', { default: '' });
const body = defineModel<string>('body', { default: '' });

const props = defineProps<{
  maxSubjectLength: number;
  maxBodyLength: number;
  canManage: boolean;
  allowedVariables: string[];
  unknownVariables: string[];
  sampleVariables: Record<string, string>;
  activeField: StudioActiveField;
  canUndo: boolean;
}>();

const emit = defineEmits<{
  'focus-field': [field: StudioActiveField];
  'before-action-edit': [];
  undo: [];
  'update-sample-variable': [key: string, value: string];
  'reset-sample-variables': [];
}>();

const { t, formatNumber } = useI18n();

const subjectWrapperRef = ref<HTMLElement | null>(null);
const bodyTextareaRef = ref<HTMLTextAreaElement | null>(null);
const sampleDrawerOpen = ref(false);

const bodyWordCount = computed(() => countWords(body.value));

const activeFieldLabel = computed(() =>
  props.activeField === 'subject'
    ? t('admin.mail.studio.fieldSubject')
    : t('admin.mail.studio.fieldBody'),
);

const syntaxHints = computed(() => [
  '# H1',
  '**bold**',
  '[button:Label](url)',
  '> quote',
  '---',
]);

function getSubjectInputEl(): HTMLInputElement | null {
  return subjectWrapperRef.value?.querySelector('input') ?? null;
}

function isVariableUsed(varName: string): boolean {
  const token = formatVariableToken(varName);
  return subject.value.includes(token) || body.value.includes(token);
}

function formatUnknownVars(vars: string[]): string {
  return vars.map((name) => formatVariableToken(name)).join(', ');
}

function insertIntoActiveField(text: string): void {
  if (!props.canManage) {
    return;
  }

  if (props.activeField === 'subject') {
    const el = getSubjectInputEl();
    const start = el?.selectionStart ?? subject.value.length;
    const end = el?.selectionEnd ?? subject.value.length;
    const next = `${subject.value.slice(0, start)}${text}${subject.value.slice(end)}`;
    if (next.length > props.maxSubjectLength) {
      return;
    }
    emit('before-action-edit');
    subject.value = next;
    const cursor = start + text.length;
    void nextTick(() => {
      el?.focus();
      el?.setSelectionRange(cursor, cursor);
    });
    return;
  }

  const el = bodyTextareaRef.value;
  const start = el?.selectionStart ?? body.value.length;
  const end = el?.selectionEnd ?? body.value.length;
  const next = `${body.value.slice(0, start)}${text}${body.value.slice(end)}`;
  if (next.length > props.maxBodyLength) {
    return;
  }
  emit('before-action-edit');
  body.value = next;
  const cursor = start + text.length;
  void nextTick(() => {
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
  if (!props.canManage) {
    return;
  }
  const el = bodyTextareaRef.value;
  const start = el?.selectionStart ?? body.value.length;
  const end = el?.selectionEnd ?? body.value.length;
  const result = compute(body.value, start, end);
  if (!result || result.value.length > props.maxBodyLength) {
    return;
  }
  emit('before-action-edit');
  emit('focus-field', 'body');
  body.value = result.value;
  void nextTick(() => {
    el?.focus();
    el?.setSelectionRange(result.selStart, result.selEnd);
  });
}

function wrapSelection(
  prefix: string,
  suffix: string,
  placeholder: string,
): void {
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
  if (!props.canManage) {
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
      emit('undo');
      break;
  }
}

function onBodyKeydown(event: KeyboardEvent): void {
  if (!props.canManage) {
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
  } else if (key === 'z' && !event.shiftKey && props.canUndo) {
    event.preventDefault();
    emit('undo');
  }
}

const toolbarButtons = computed(() => [
  {
    action: 'h1' as const,
    label: t('admin.mail.studio.tool.h1'),
    icon: Heading1,
    disabled: !props.canManage,
  },
  {
    action: 'h2' as const,
    label: t('admin.mail.studio.tool.h2'),
    icon: Heading2,
    disabled: !props.canManage,
  },
  {
    action: 'bold' as const,
    label: t('admin.mail.studio.tool.bold'),
    icon: Bold,
    disabled: !props.canManage,
  },
  {
    action: 'italic' as const,
    label: t('admin.mail.studio.tool.italic'),
    icon: Italic,
    disabled: !props.canManage,
  },
  {
    action: 'code' as const,
    label: t('admin.mail.studio.tool.code'),
    icon: Code,
    disabled: !props.canManage,
  },
  {
    action: 'list' as const,
    label: t('admin.mail.studio.tool.list'),
    icon: List,
    disabled: !props.canManage,
  },
  {
    action: 'quote' as const,
    label: t('admin.mail.studio.tool.quote'),
    icon: Quote,
    disabled: !props.canManage,
  },
  {
    action: 'divider' as const,
    label: t('admin.mail.studio.tool.divider'),
    icon: Minus,
    disabled: !props.canManage,
  },
  {
    action: 'link' as const,
    label: t('admin.mail.studio.tool.link'),
    icon: Link2,
    disabled: !props.canManage,
  },
  {
    action: 'button' as const,
    label: t('admin.mail.studio.tool.button'),
    icon: MousePointerClick,
    disabled: !props.canManage,
  },
]);
</script>

<template>
  <section
    class="flex h-full min-w-0 flex-1 flex-col gap-5 rounded-xl border border-border bg-card p-5 shadow-[var(--shadow-card)]"
    :aria-label="t('admin.mail.editorHeading')"
  >
    <!-- Subject field -->
    <div ref="subjectWrapperRef" class="grid gap-1.5">
      <div class="flex items-center justify-between gap-2">
        <Label for="mail-subject" class="text-xs font-semibold uppercase tracking-wide text-muted-foreground">
          {{ t('admin.mail.subjectLabel') }}
        </Label>
        <span class="text-xs text-muted-foreground tabular-nums">
          {{ formatNumber(subject.length) }} / {{ formatNumber(props.maxSubjectLength) }}
        </span>
      </div>
      <Input
        id="mail-subject"
        v-model="subject"
        type="text"
        :maxlength="props.maxSubjectLength"
        :disabled="!props.canManage"
        :placeholder="t('admin.mail.studio.subjectPlaceholder')"
        autocomplete="off"
        @focus="emit('focus-field', 'subject')"
      />
    </div>

    <!-- Unknown variables warning banner -->
    <Alert
      v-if="props.unknownVariables.length > 0"
      variant="warning"
      role="alert"
    >
      <TriangleAlert class="mt-0.5 size-4 shrink-0 text-warning" aria-hidden="true" />
      <div class="grid gap-0.5">
        <AlertTitle class="text-xs font-semibold">
          {{ t('admin.mail.unknownVarsTitle') }}
        </AlertTitle>
        <AlertDescription class="text-xs text-foreground/90">
          {{
            t('admin.mail.unknownVarsDescription', {
              vars: formatUnknownVars(props.unknownVariables),
            })
          }}
        </AlertDescription>
      </div>
    </Alert>

    <!-- Variable Chips Strip -->
    <div
      v-if="props.allowedVariables.length > 0"
      class="grid gap-2 rounded-lg border border-border bg-muted/35 p-3"
    >
      <div class="flex flex-wrap items-center justify-between gap-2">
        <span class="text-xs font-medium text-foreground">
          {{ t('admin.mail.variablesHeading') }}
        </span>
        <Badge variant="outline" class="px-2 py-0.5 text-[11px] font-normal text-muted-foreground">
          {{ t('admin.mail.studio.activeFieldLabel', { field: activeFieldLabel }) }}
        </Badge>
      </div>
      <div class="flex flex-wrap gap-1.5">
        <button
          v-for="varName in props.allowedVariables"
          :key="varName"
          type="button"
          :disabled="!props.canManage"
          :aria-label="
            isVariableUsed(varName)
              ? t('admin.mail.studio.variableUsedLabel', { name: formatVariableToken(varName) })
              : t('admin.mail.studio.variableInsertLabel', {
                  name: formatVariableToken(varName),
                  field: activeFieldLabel,
                })
          "
          :class="[
            'inline-flex min-h-8 items-center gap-1.5 rounded-md border px-2.5 py-1 font-mono text-xs transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background disabled:cursor-not-allowed disabled:opacity-50',
            isVariableUsed(varName)
              ? 'border-success/40 bg-success/10 text-foreground hover:bg-success/15'
              : 'border-border bg-background text-foreground hover:bg-accent hover:text-accent-foreground',
          ]"
          @click="insertIntoActiveField(formatVariableToken(varName))"
        >
          <Check
            v-if="isVariableUsed(varName)"
            class="size-3 shrink-0 text-success"
            aria-hidden="true"
          />
          <span
            v-else
            class="size-1.5 shrink-0 rounded-full bg-muted-foreground/45"
            aria-hidden="true"
          />
          <span v-text="formatVariableToken(varName)"></span>
        </button>
      </div>
    </div>

    <!-- Markdown Composer (Toolbar + Textarea + Footer Stats/Hints) -->
    <div class="flex flex-1 flex-col gap-1.5">
      <div class="flex items-center justify-between gap-2">
        <Label for="mail-body" class="text-xs font-semibold uppercase tracking-wide text-muted-foreground">
          {{ t('admin.mail.bodyLabel') }}
        </Label>
        <span class="text-xs text-muted-foreground tabular-nums">
          {{
            t('admin.mail.studio.charAndWordCount', {
              chars: formatNumber(body.length),
              words: formatNumber(bodyWordCount),
            })
          }}
        </span>
      </div>

      <div class="flex flex-1 flex-col overflow-hidden rounded-lg border border-input bg-background focus-within:ring-2 focus-within:ring-ring focus-within:ring-offset-2 focus-within:ring-offset-background">
        <!-- Rich Formatting Toolbar -->
        <div
          role="toolbar"
          :aria-label="t('admin.mail.studio.toolbarLabel')"
          class="flex flex-wrap items-center gap-0.5 border-b border-border bg-muted/40 px-1.5 py-1.5"
        >
          <button
            v-for="item in toolbarButtons"
            :key="item.action"
            type="button"
            :disabled="item.disabled"
            :aria-label="item.label"
            :title="item.label"
            class="inline-flex min-h-9 min-w-9 items-center justify-center rounded-md text-muted-foreground transition-colors hover:bg-accent hover:text-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring disabled:cursor-not-allowed disabled:opacity-40"
            @click="runToolbarAction(item.action)"
          >
            <component :is="item.icon" class="size-4" aria-hidden="true" />
          </button>

          <span class="mx-1 h-5 w-px bg-border" aria-hidden="true" />

          <button
            type="button"
            :disabled="!props.canManage || !props.canUndo"
            :aria-label="t('admin.mail.studio.tool.undo')"
            :title="t('admin.mail.studio.tool.undo')"
            class="inline-flex min-h-9 min-w-9 items-center justify-center rounded-md text-muted-foreground transition-colors hover:bg-accent hover:text-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring disabled:cursor-not-allowed disabled:opacity-40"
            @click="runToolbarAction('undo')"
          >
            <Undo2 class="size-4" aria-hidden="true" />
          </button>
        </div>

        <!-- Body Textarea -->
        <textarea
          id="mail-body"
          ref="bodyTextareaRef"
          v-model="body"
          rows="14"
          :maxlength="props.maxBodyLength"
          :disabled="!props.canManage"
          :placeholder="t('admin.mail.studio.bodyPlaceholder')"
          class="block min-h-[360px] w-full flex-1 resize-y border-0 bg-transparent px-3.5 py-3 font-mono text-sm leading-relaxed text-foreground placeholder:text-muted-foreground focus:outline-none disabled:cursor-not-allowed disabled:opacity-60"
          @focus="emit('focus-field', 'body')"
          @keydown="onBodyKeydown"
        />

        <!-- Syntax Hint Bar -->
        <div
          class="flex flex-wrap items-center gap-x-3 gap-y-1 border-t border-border bg-muted/30 px-3 py-1.5"
          :aria-label="t('admin.mail.studio.syntaxHintLabel')"
        >
          <code
            v-for="hint in syntaxHints"
            :key="hint"
            class="font-mono text-[11px] text-muted-foreground"
            v-text="hint"
          ></code>
        </div>
      </div>
    </div>

    <!-- Collapsible Sample Data (Variables) Drawer -->
    <div class="rounded-lg border border-border bg-muted/20">
      <button
        type="button"
        :aria-expanded="sampleDrawerOpen"
        aria-controls="mail-sample-variables-panel"
        class="flex min-h-10 w-full items-center justify-between gap-2 px-3 py-2 text-start text-xs font-medium text-foreground transition-colors hover:bg-accent/40 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-inset"
        @click="sampleDrawerOpen = !sampleDrawerOpen"
      >
        <span class="inline-flex items-center gap-1.5">
          <ChevronDown
            v-if="sampleDrawerOpen"
            class="size-4 shrink-0 text-muted-foreground"
            aria-hidden="true"
          />
          <ChevronRight
            v-else
            class="size-4 shrink-0 text-muted-foreground"
            aria-hidden="true"
          />
          <span>{{ t('admin.mail.studio.sampleDataHeading') }}</span>
        </span>
        <span class="text-[11px] font-normal text-muted-foreground tabular-nums">
          {{
            t('admin.mail.studio.sampleDataCount', {
              count: formatNumber(props.allowedVariables.length),
            })
          }}
        </span>
      </button>

      <div
        v-show="sampleDrawerOpen"
        id="mail-sample-variables-panel"
        class="grid gap-3 border-t border-border px-3 py-3"
      >
        <div class="flex flex-wrap items-center justify-between gap-2">
          <p class="text-xs text-muted-foreground">
            {{ t('admin.mail.studio.sampleDataHint') }}
          </p>
          <Button
            v-if="props.allowedVariables.length > 0"
            variant="ghost"
            size="sm"
            class="min-h-8 px-2 text-xs"
            @click="emit('reset-sample-variables')"
          >
            <RotateCcw class="size-3" aria-hidden="true" />
            {{ t('admin.mail.studio.sampleDataReset') }}
          </Button>
        </div>

        <p
          v-if="props.allowedVariables.length === 0"
          class="text-xs text-muted-foreground"
        >
          {{ t('admin.mail.studio.sampleDataEmpty') }}
        </p>

        <div v-else class="grid gap-2.5 sm:grid-cols-2">
          <div
            v-for="varName in props.allowedVariables"
            :key="varName"
            class="grid gap-1"
          >
            <Label
              :for="`mail-sample-${varName}`"
              class="font-mono text-[11px] text-muted-foreground"
            >
              {{ varName }}
            </Label>
            <Input
              :id="`mail-sample-${varName}`"
              type="text"
              class="h-9 text-xs"
              :model-value="props.sampleVariables[varName] ?? ''"
              autocomplete="off"
              @update:model-value="emit('update-sample-variable', varName, String($event))"
            />
          </div>
        </div>
      </div>
    </div>
  </section>
</template>
