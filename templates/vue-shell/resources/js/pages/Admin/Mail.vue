<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue';
import { Head, router } from '@inertiajs/vue3';
import { CheckCircle2, Info, TriangleAlert } from 'lucide-vue-next';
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
import Alert from '@/components/ui/Alert.vue';
import AlertDescription from '@/components/ui/AlertDescription.vue';
import AppLayout from '@/layouts/AppLayout.vue';
import { useI18n } from '@/composables/useI18n';
import { useShell } from '@/composables/useShell';
import { isValidEmail } from '@/lib/validation';
import { csrfHeaders, extractErrorMessage } from '@/lib/webauthn';
import type {
  AdminMailPageProps,
  EmailTemplateDto,
  EmailTemplatePreviewDto,
  SendTestEmailResultDto,
} from '@/types/admin';

const MAX_SUBJECT_LENGTH = 200;
const MAX_BODY_LENGTH = 32768;
const PREVIEW_DEBOUNCE_MS = 400;
const MAX_UNDO_HISTORY = 50;

const props = defineProps<AdminMailPageProps & { mailDriver?: string | null }>();
const { t } = useI18n();
const { hasPermission } = useShell();

const canManage = computed(() => hasPermission('admin.mail.manage'));
const activeDriverLabel = computed(
  () => props.mailDriver?.trim() || t('admin.mail.driverDefault'),
);

const templatesList = ref<EmailTemplateDto[]>([...props.templates]);

watch(
  () => props.templates,
  (next) => {
    templatesList.value = [...next];
  },
);

const selectedKey = ref<string>(
  props.supportedKeys[0] ?? props.templates[0]?.templateKey ?? 'welcome',
);
const selectedLocale = ref<string>(
  props.supportedLocales[0] ?? props.templates[0]?.locale ?? 'en',
);

function findTemplate(key: string, loc: string): EmailTemplateDto | undefined {
  return templatesList.value.find(
    (entry) => entry.templateKey === key && entry.locale === loc,
  );
}

const currentTemplate = computed<EmailTemplateDto | null>(
  () => findTemplate(selectedKey.value, selectedLocale.value) ?? null,
);

const allowedVariables = computed<string[]>(
  () => currentTemplate.value?.allowedVariables ?? [],
);

const initialTemplate = findTemplate(selectedKey.value, selectedLocale.value);
const subjectInput = ref<string>(initialTemplate?.subject ?? '');
const bodyInput = ref<string>(initialTemplate?.bodyMarkdown ?? '');
const enabledInput = ref<boolean>(initialTemplate?.enabled ?? true);

const activeField = ref<StudioActiveField>('body');
const activePane = ref<StudioPane>('composer');

// Sample variables cached per template+locale so switching keeps edits
const sampleVarsCache = ref<Record<string, Record<string, string>>>({});

function cacheKey(key: string, loc: string): string {
  return `${key}::${loc}`;
}

function ensureSampleVariables(key: string, loc: string): Record<string, string> {
  const id = cacheKey(key, loc);
  if (!sampleVarsCache.value[id]) {
    const entry = findTemplate(key, loc);
    sampleVarsCache.value[id] = buildDefaultSampleVariables(
      entry?.allowedVariables ?? [],
      loc,
    );
  }
  return sampleVarsCache.value[id];
}

const activeSampleVariables = computed<Record<string, string>>(() =>
  ensureSampleVariables(selectedKey.value, selectedLocale.value),
);

function updateSampleVariable(varName: string, value: string): void {
  const id = cacheKey(selectedKey.value, selectedLocale.value);
  const current = ensureSampleVariables(selectedKey.value, selectedLocale.value);
  sampleVarsCache.value[id] = {
    ...current,
    [varName]: value,
  };
  schedulePreview();
}

function resetSampleVariables(): void {
  const id = cacheKey(selectedKey.value, selectedLocale.value);
  sampleVarsCache.value[id] = buildDefaultSampleVariables(
    allowedVariables.value,
    selectedLocale.value,
  );
  schedulePreview(true);
}

// Local undo stack for composer snapshots
const undoStack = ref<EditorSnapshot[]>([]);
let lastSnapshotAt = 0;
let suppressUndoWatch = false;
let suppressPreviewWatch = false;

function pushUndoSnapshot(snap: EditorSnapshot, force = false): void {
  const now = Date.now();
  if (!force && now - lastSnapshotAt < 600) {
    return;
  }
  const top = undoStack.value[undoStack.value.length - 1];
  if (top && top.subject === snap.subject && top.body === snap.body) {
    return;
  }
  undoStack.value.push(snap);
  if (undoStack.value.length > MAX_UNDO_HISTORY) {
    undoStack.value.shift();
  }
  lastSnapshotAt = now;
}

function recordActionSnapshot(): void {
  pushUndoSnapshot(
    { subject: subjectInput.value, body: bodyInput.value },
    true,
  );
  suppressUndoWatch = true;
}

function applyTextWithoutUndo(
  nextSubject: string,
  nextBody: string,
  skipPreview = false,
): void {
  if (nextSubject !== subjectInput.value || nextBody !== bodyInput.value) {
    suppressUndoWatch = true;
    suppressPreviewWatch = skipPreview;
    subjectInput.value = nextSubject;
    bodyInput.value = nextBody;
  }
}

function undoEdit(): void {
  const snap = undoStack.value.pop();
  if (!snap) {
    return;
  }
  applyTextWithoutUndo(snap.subject, snap.body);
  lastSnapshotAt = 0;
  schedulePreview();
}

const dirty = computed(() => {
  const entry = currentTemplate.value;
  if (!entry) {
    return false;
  }
  return (
    subjectInput.value !== entry.subject ||
    bodyInput.value !== entry.bodyMarkdown ||
    enabledInput.value !== entry.enabled
  );
});

const preview = ref<EmailTemplatePreviewDto | null>(null);
const previewStatus = ref<PreviewStatus>('idle');
const previewError = ref('');

const saving = ref(false);
const saveStatus = ref('');
const errorMessage = ref('');

const testDialogOpen = ref(false);
const testRecipient = ref('');
const sendingTest = ref(false);
const testResult = ref<SendTestEmailResultDto | null>(null);
const testError = ref('');

function templateLabel(key: string): string {
  switch (key) {
    case 'welcome':
      return t('admin.mail.template.welcome');
    case 'verify_email':
      return t('admin.mail.template.verify_email');
    case 'password_reset':
      return t('admin.mail.template.password_reset');
    case 'magic_link':
      return t('admin.mail.template.magic_link');
    case 'pwyw_delivery':
      return t('admin.mail.template.pwyw_delivery');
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

const selectorItems = computed<TemplateSelectorItem[]>(() =>
  props.supportedKeys.map((key) => {
    const entry = findTemplate(key, selectedLocale.value);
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

  previewStatus.value = 'loading';
  previewError.value = '';

  try {
    const response = await fetch('/admin/mail/preview', {
      method: 'POST',
      credentials: 'same-origin',
      headers: csrfHeaders(),
      signal: controller.signal,
      body: JSON.stringify({
        templateKey: selectedKey.value,
        locale: selectedLocale.value,
        subject: subjectInput.value,
        bodyMarkdown: bodyInput.value,
        variables: activeSampleVariables.value,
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
      previewStatus.value = 'error';
      previewError.value = extractErrorMessage(payload, t('admin.mail.errorPreview'));
      return;
    }

    preview.value = payload as EmailTemplatePreviewDto;
    previewStatus.value = 'live';
  } catch (error) {
    if (error instanceof DOMException && error.name === 'AbortError') {
      return;
    }
    if (seq !== previewSeq) {
      return;
    }
    previewStatus.value = 'error';
    previewError.value = t('admin.mail.errorPreview');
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

watch([subjectInput, bodyInput], (_next, prev) => {
  if (suppressUndoWatch) {
    suppressUndoWatch = false;
  } else {
    pushUndoSnapshot({ subject: prev[0], body: prev[1] }, false);
  }
  if (suppressPreviewWatch) {
    suppressPreviewWatch = false;
    return;
  }
  schedulePreview();
});

function loadTemplateIntoEditor(key: string, loc: string): void {
  cancelPendingPreview();
  const entry = findTemplate(key, loc);
  applyTextWithoutUndo(entry?.subject ?? '', entry?.bodyMarkdown ?? '', true);
  enabledInput.value = entry?.enabled ?? true;
  undoStack.value = [];
  lastSnapshotAt = 0;
  preview.value = null;
  previewError.value = '';
  saveStatus.value = '';
  errorMessage.value = '';
  testResult.value = null;
  testError.value = '';
  ensureSampleVariables(key, loc);
  schedulePreview(true);
}

function selectKey(key: string): void {
  if (key === selectedKey.value) {
    return;
  }
  selectedKey.value = key;
  loadTemplateIntoEditor(key, selectedLocale.value);
}

function selectLocale(loc: string): void {
  if (loc === selectedLocale.value) {
    return;
  }
  selectedLocale.value = loc;
  loadTemplateIntoEditor(selectedKey.value, loc);
}

function discardChanges(): void {
  const entry = currentTemplate.value;
  if (!entry) {
    return;
  }
  applyTextWithoutUndo(entry.subject, entry.bodyMarkdown, true);
  enabledInput.value = entry.enabled;
  undoStack.value = [];
  lastSnapshotAt = 0;
  saveStatus.value = '';
  errorMessage.value = '';
  schedulePreview(true);
}

function openTestDialog(): void {
  testResult.value = null;
  testError.value = '';
  testDialogOpen.value = true;
}

async function saveTemplate(): Promise<void> {
  if (!canManage.value || saving.value) {
    return;
  }
  saving.value = true;
  errorMessage.value = '';
  saveStatus.value = '';
  try {
    const response = await fetch('/admin/mail/templates', {
      method: 'PUT',
      credentials: 'same-origin',
      headers: csrfHeaders(),
      body: JSON.stringify({
        templateKey: selectedKey.value,
        locale: selectedLocale.value,
        subject: subjectInput.value,
        bodyMarkdown: bodyInput.value,
        enabled: enabledInput.value,
      }),
    });
    let payload: unknown = null;
    try {
      payload = await response.json();
    } catch {
      payload = null;
    }
    if (!response.ok) {
      errorMessage.value = extractErrorMessage(payload, t('admin.mail.errorSave'));
      return;
    }
    const record =
      payload !== null && typeof payload === 'object'
        ? (payload as { ok?: boolean; template?: EmailTemplateDto })
        : null;
    if (record?.template) {
      const updated = record.template;
      const idx = templatesList.value.findIndex(
        (entry) =>
          entry.templateKey === updated.templateKey && entry.locale === updated.locale,
      );
      if (idx >= 0) {
        templatesList.value[idx] = updated;
      } else {
        templatesList.value.push(updated);
      }
      if (
        updated.templateKey === selectedKey.value &&
        updated.locale === selectedLocale.value
      ) {
        applyTextWithoutUndo(updated.subject, updated.bodyMarkdown, true);
        enabledInput.value = updated.enabled;
      }
    }
    saveStatus.value = t('admin.mail.savedSuccess');
    router.reload({
      only: ['templates'],
    });
  } catch {
    errorMessage.value = t('admin.mail.errorSave');
  } finally {
    saving.value = false;
  }
}

async function sendTestEmail(): Promise<void> {
  if (!canManage.value || sendingTest.value) {
    return;
  }
  testResult.value = null;
  testError.value = '';
  const to = testRecipient.value.trim();
  if (!isValidEmail(to)) {
    testError.value = t('admin.mail.testEmailInvalid');
    return;
  }
  sendingTest.value = true;
  try {
    const response = await fetch('/admin/mail/test', {
      method: 'POST',
      credentials: 'same-origin',
      headers: csrfHeaders(),
      body: JSON.stringify({
        to,
        templateKey: selectedKey.value,
        locale: selectedLocale.value,
        subject: subjectInput.value,
        bodyMarkdown: bodyInput.value,
        variables: activeSampleVariables.value,
      }),
    });
    let payload: unknown = null;
    try {
      payload = await response.json();
    } catch {
      payload = null;
    }
    if (!response.ok) {
      testError.value = extractErrorMessage(payload, t('admin.mail.testError'));
      return;
    }
    const record =
      payload !== null && typeof payload === 'object'
        ? (payload as { ok?: boolean; result?: SendTestEmailResultDto })
        : null;
    if (record?.result) {
      testResult.value = record.result;
    } else {
      testResult.value = {
        to,
        templateKey: selectedKey.value,
        locale: selectedLocale.value,
        subject: subjectInput.value,
        messageId: null,
      };
    }
  } catch {
    testError.value = t('admin.mail.testError');
  } finally {
    sendingTest.value = false;
  }
}

function onGlobalKeydown(event: KeyboardEvent): void {
  if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === 's') {
    if (canManage.value && !saving.value) {
      event.preventDefault();
      void saveTemplate();
    }
  }
}

onMounted(() => {
  ensureSampleVariables(selectedKey.value, selectedLocale.value);
  void runPreview();
  window.addEventListener('keydown', onGlobalKeydown);
});

onBeforeUnmount(() => {
  cancelPendingPreview();
  window.removeEventListener('keydown', onGlobalKeydown);
});
</script>

<template>
  <AppLayout max-width="full">
    <Head :title="t('admin.mail.title')" />

    <div class="flex flex-col gap-5">
      <!-- Read-only notice -->
      <Alert v-if="!canManage" variant="info" role="status">
        <Info class="mt-0.5 size-4 shrink-0 text-info" aria-hidden="true" />
        <AlertDescription class="text-sm text-foreground/90">
          {{ t('admin.mail.readOnlyNotice') }}
        </AlertDescription>
      </Alert>

      <!-- Top Studio Command Bar -->
      <EmailTemplateSelector
        :templates="selectorItems"
        :selected-key="selectedKey"
        :supported-locales="props.supportedLocales"
        :selected-locale="selectedLocale"
        :enabled="enabledInput"
        :can-manage="canManage"
        :dirty="dirty"
        :saving="saving"
        :active-driver-label="activeDriverLabel"
        @select-key="selectKey"
        @select-locale="selectLocale"
        @update:enabled="enabledInput = $event"
        @discard="discardChanges"
        @save="saveTemplate"
        @open-test="openTestDialog"
      />

      <!-- Save / Error Banners -->
      <Alert v-if="errorMessage" variant="destructive" role="alert">
        <TriangleAlert class="mt-0.5 size-4 shrink-0 text-destructive" aria-hidden="true" />
        <AlertDescription class="text-sm text-foreground/90">{{ errorMessage }}</AlertDescription>
      </Alert>

      <Alert v-if="saveStatus" variant="success" role="status">
        <CheckCircle2 class="mt-0.5 size-4 shrink-0 text-success" aria-hidden="true" />
        <AlertDescription class="text-sm text-foreground/90">{{ saveStatus }}</AlertDescription>
      </Alert>

      <!-- Narrow viewport (<xl) pane switch -->
      <div
        role="tablist"
        :aria-label="t('admin.mail.studio.paneSwitchLabel')"
        class="inline-flex w-full items-center gap-1 rounded-lg bg-muted p-1 xl:hidden"
      >
        <button
          id="mail-studio-tab-composer"
          type="button"
          role="tab"
          :aria-selected="activePane === 'composer'"
          aria-controls="mail-studio-pane-composer"
          :class="[
            'inline-flex min-h-9 flex-1 items-center justify-center rounded-md px-3 py-1.5 text-sm font-medium transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring',
            activePane === 'composer'
              ? 'bg-background text-foreground shadow-sm'
              : 'text-muted-foreground hover:text-foreground',
          ]"
          @click="activePane = 'composer'"
        >
          {{ t('admin.mail.studio.paneComposer') }}
        </button>
        <button
          id="mail-studio-tab-preview"
          type="button"
          role="tab"
          :aria-selected="activePane === 'preview'"
          aria-controls="mail-studio-pane-preview"
          :class="[
            'inline-flex min-h-9 flex-1 items-center justify-center rounded-md px-3 py-1.5 text-sm font-medium transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring',
            activePane === 'preview'
              ? 'bg-background text-foreground shadow-sm'
              : 'text-muted-foreground hover:text-foreground',
          ]"
          @click="activePane = 'preview'"
        >
          {{ t('admin.mail.studio.panePreview') }}
        </button>
      </div>

      <!-- Split Studio Workspace -->
      <div class="grid items-stretch gap-5 xl:grid-cols-12">
        <div
          id="mail-studio-pane-composer"
          :class="[
            'min-w-0 xl:col-span-6 xl:flex xl:flex-col',
            activePane === 'composer' ? 'flex flex-col' : 'hidden',
          ]"
        >
          <EmailComposerPane
            v-model:subject="subjectInput"
            v-model:body="bodyInput"
            :max-subject-length="MAX_SUBJECT_LENGTH"
            :max-body-length="MAX_BODY_LENGTH"
            :can-manage="canManage"
            :allowed-variables="allowedVariables"
            :unknown-variables="preview?.unknownVariables ?? []"
            :sample-variables="activeSampleVariables"
            :active-field="activeField"
            :can-undo="undoStack.length > 0"
            @focus-field="activeField = $event"
            @before-action-edit="recordActionSnapshot"
            @undo="undoEdit"
            @update-sample-variable="updateSampleVariable"
            @reset-sample-variables="resetSampleVariables"
          />
        </div>

        <div
          id="mail-studio-pane-preview"
          :class="[
            'min-w-0 xl:col-span-6 xl:flex xl:flex-col',
            activePane === 'preview' ? 'flex flex-col' : 'hidden',
          ]"
        >
          <EmailPreviewPane
            :preview="preview"
            :status="previewStatus"
            :error-message="previewError"
            :fallback-subject="subjectInput"
            :sample-variables="activeSampleVariables"
            @refresh="runPreview"
          />
        </div>
      </div>

      <!-- Test Email Dialog -->
      <EmailTestSendPanel
        v-if="canManage"
        v-model:open="testDialogOpen"
        v-model:recipient="testRecipient"
        :active-driver-label="activeDriverLabel"
        :template-label="templateLabel(selectedKey)"
        :selected-locale="selectedLocale"
        :dirty="dirty"
        :sending="sendingTest"
        :test-result="testResult"
        :test-error="testError"
        @send="sendTestEmail"
      />
    </div>
  </AppLayout>
</template>
