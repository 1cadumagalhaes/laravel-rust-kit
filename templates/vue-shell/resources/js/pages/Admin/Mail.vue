<script setup lang="ts">
import { computed, nextTick, ref, watch } from 'vue';
import { Head, router } from '@inertiajs/vue3';
import {
  CheckCircle2,
  Eye,
  Info,
  Loader2,
  Mail,
  Save,
  Send,
  TriangleAlert,
} from 'lucide-vue-next';
import Alert from '@/components/ui/Alert.vue';
import AlertDescription from '@/components/ui/AlertDescription.vue';
import AlertTitle from '@/components/ui/AlertTitle.vue';
import Badge from '@/components/ui/Badge.vue';
import Button from '@/components/ui/Button.vue';
import Card from '@/components/ui/Card.vue';
import CardContent from '@/components/ui/CardContent.vue';
import CardDescription from '@/components/ui/CardDescription.vue';
import CardHeader from '@/components/ui/CardHeader.vue';
import CardTitle from '@/components/ui/CardTitle.vue';
import Input from '@/components/ui/Input.vue';
import Label from '@/components/ui/Label.vue';
import Switch from '@/components/ui/Switch.vue';
import Tabs from '@/components/ui/Tabs.vue';
import type { TabItem } from '@/components/ui';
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

const props = defineProps<AdminMailPageProps & { mailDriver?: string | null }>();
const { t, formatNumber } = useI18n();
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

const initialTemplate = findTemplate(selectedKey.value, selectedLocale.value);
const subjectInput = ref<string>(initialTemplate?.subject ?? '');
const bodyInput = ref<string>(initialTemplate?.bodyMarkdown ?? '');
const enabledInput = ref<boolean>(initialTemplate?.enabled ?? true);
const bodyTextarea = ref<HTMLTextAreaElement | null>(null);

const preview = ref<EmailTemplatePreviewDto | null>(null);
const previewTab = ref<string>('html');
const previewing = ref(false);
const saving = ref(false);
const saveStatus = ref('');
const errorMessage = ref('');

const testRecipient = ref('');
const sendingTest = ref(false);
const testResult = ref<SendTestEmailResultDto | null>(null);
const testError = ref('');

const previewTabs = computed<TabItem[]>(() => [
  { value: 'html', label: t('admin.mail.previewTabHtml') },
  { value: 'text', label: t('admin.mail.previewTabText') },
]);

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

function loadTemplateIntoEditor(key: string, loc: string): void {
  const entry = findTemplate(key, loc);
  subjectInput.value = entry?.subject ?? '';
  bodyInput.value = entry?.bodyMarkdown ?? '';
  enabledInput.value = entry?.enabled ?? true;
  preview.value = null;
  saveStatus.value = '';
  errorMessage.value = '';
  testResult.value = null;
  testError.value = '';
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

function insertVariable(varName: string): void {
  const token = `{{${varName}}}`;
  const el = bodyTextarea.value;
  if (!el) {
    bodyInput.value = `${bodyInput.value}${token}`;
    return;
  }
  const start = el.selectionStart ?? bodyInput.value.length;
  const end = el.selectionEnd ?? bodyInput.value.length;
  const next = `${bodyInput.value.slice(0, start)}${token}${bodyInput.value.slice(end)}`;
  if (next.length > MAX_BODY_LENGTH) {
    return;
  }
  bodyInput.value = next;
  const cursor = start + token.length;
  void nextTick(() => {
    el.focus();
    el.setSelectionRange(cursor, cursor);
  });
}

function formatUnknownVars(vars: string[]): string {
  return vars.map((name) => `{{${name}}}`).join(', ');
}

async function runPreview(): Promise<void> {
  if (previewing.value) {
    return;
  }
  previewing.value = true;
  errorMessage.value = '';
  saveStatus.value = '';
  try {
    const response = await fetch('/admin/mail/preview', {
      method: 'POST',
      credentials: 'same-origin',
      headers: csrfHeaders(),
      body: JSON.stringify({
        templateKey: selectedKey.value,
        locale: selectedLocale.value,
        subject: subjectInput.value,
        bodyMarkdown: bodyInput.value,
      }),
    });
    let payload: unknown = null;
    try {
      payload = await response.json();
    } catch {
      payload = null;
    }
    if (!response.ok || payload === null || typeof payload !== 'object') {
      errorMessage.value = extractErrorMessage(payload, t('admin.mail.errorPreview'));
      return;
    }
    preview.value = payload as EmailTemplatePreviewDto;
  } catch {
    errorMessage.value = t('admin.mail.errorPreview');
  } finally {
    previewing.value = false;
  }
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
        subjectInput.value = updated.subject;
        bodyInput.value = updated.bodyMarkdown;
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
</script>

<template>
  <AppLayout>
    <Head :title="t('admin.mail.title')" />

    <div class="flex flex-col gap-6">
      <header class="flex flex-col gap-3 sm:flex-row sm:items-start sm:justify-between">
        <div class="grid gap-1">
          <h1 class="text-2xl font-semibold tracking-tight">{{ t('admin.mail.title') }}</h1>
          <p class="text-sm text-muted-foreground">{{ t('admin.mail.description') }}</p>
        </div>
        <Badge variant="outline" class="w-fit px-3 py-1.5 text-xs font-medium">
          <Mail class="size-3.5 text-muted-foreground" aria-hidden="true" />
          {{ t('admin.mail.driverLabel') }}: {{ activeDriverLabel }}
        </Badge>
      </header>

      <Alert v-if="!canManage" variant="info" role="status">
        <Info class="mt-0.5 size-5 shrink-0 text-info" aria-hidden="true" />
        <AlertDescription class="text-foreground/90">
          {{ t('admin.mail.readOnlyNotice') }}
        </AlertDescription>
      </Alert>

      <Card>
        <CardHeader class="flex flex-col gap-4 sm:flex-row sm:items-center sm:justify-between">
          <CardTitle as="h2">{{ t('admin.mail.templatesHeading') }}</CardTitle>
          <div class="flex items-center gap-2">
            <span class="text-sm text-muted-foreground">{{ t('admin.mail.localeLabel') }}</span>
            <div
              role="group"
              :aria-label="t('admin.mail.localeLabel')"
              class="inline-flex items-center gap-1 rounded-lg bg-muted p-1"
            >
              <button
                v-for="loc in props.supportedLocales"
                :key="loc"
                type="button"
                :aria-pressed="selectedLocale === loc"
                :class="[
                  'inline-flex min-h-9 items-center justify-center rounded-md px-3 py-1.5 text-sm font-medium transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background',
                  selectedLocale === loc
                    ? 'bg-background text-foreground shadow-sm'
                    : 'text-muted-foreground hover:text-foreground',
                ]"
                @click="selectLocale(loc)"
              >
                {{ loc }}
              </button>
            </div>
          </div>
        </CardHeader>
        <CardContent>
          <div class="grid gap-2 sm:grid-cols-2 lg:grid-cols-5">
            <button
              v-for="key in props.supportedKeys"
              :key="key"
              type="button"
              :aria-pressed="selectedKey === key"
              :class="[
                'flex flex-col items-start gap-2 rounded-lg border p-3 text-start transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background',
                selectedKey === key
                  ? 'border-primary bg-primary/5 text-foreground'
                  : 'border-border bg-card text-foreground hover:bg-accent/50',
              ]"
              @click="selectKey(key)"
            >
              <span class="text-sm font-medium">{{ templateLabel(key) }}</span>
              <div class="flex flex-wrap items-center gap-1.5">
                <template v-if="findTemplate(key, selectedLocale)?.isCustom">
                  <Badge variant="info">{{ t('admin.mail.badgeCustom') }}</Badge>
                  <Badge
                    v-if="!findTemplate(key, selectedLocale)?.enabled"
                    variant="secondary"
                  >
                    {{ t('admin.mail.badgeDisabled') }}
                  </Badge>
                </template>
                <Badge v-else variant="outline">{{ t('admin.mail.badgeDefault') }}</Badge>
              </div>
            </button>
          </div>
        </CardContent>
      </Card>

      <div class="grid gap-6 xl:grid-cols-2">
        <Card>
          <CardHeader>
            <CardTitle as="h2">{{ t('admin.mail.editorHeading') }}</CardTitle>
            <CardDescription class="flex flex-wrap items-center gap-2">
              <span class="font-medium text-foreground">{{ templateLabel(selectedKey) }}</span>
              <code class="font-mono text-xs">{{ selectedKey }}</code>
              <Badge variant="outline">{{ selectedLocale }}</Badge>
            </CardDescription>
          </CardHeader>

          <CardContent class="grid gap-5">
            <Alert v-if="errorMessage" variant="destructive" role="alert">
              <TriangleAlert class="mt-0.5 size-5 shrink-0 text-destructive" aria-hidden="true" />
              <AlertDescription class="text-foreground/90">{{ errorMessage }}</AlertDescription>
            </Alert>

            <Alert v-if="saveStatus" variant="success" role="status">
              <CheckCircle2 class="mt-0.5 size-5 shrink-0 text-success" aria-hidden="true" />
              <AlertDescription class="text-foreground/90">{{ saveStatus }}</AlertDescription>
            </Alert>

            <div class="grid gap-2">
              <div class="flex items-center justify-between gap-2">
                <Label for="mail-subject">{{ t('admin.mail.subjectLabel') }}</Label>
                <span class="text-xs text-muted-foreground tabular-nums">
                  {{ formatNumber(subjectInput.length) }} / {{ formatNumber(MAX_SUBJECT_LENGTH) }}
                </span>
              </div>
              <Input
                id="mail-subject"
                v-model="subjectInput"
                type="text"
                :maxlength="MAX_SUBJECT_LENGTH"
                :disabled="!canManage"
                autocomplete="off"
              />
            </div>

            <div class="flex items-center justify-between gap-4 rounded-lg border border-border p-3">
              <div class="grid gap-0.5">
                <Label for="mail-enabled">{{ t('admin.mail.enabledLabel') }}</Label>
                <p class="text-xs text-muted-foreground">{{ t('admin.mail.enabledHint') }}</p>
              </div>
              <Switch id="mail-enabled" v-model="enabledInput" :disabled="!canManage" />
            </div>

            <div
              v-if="currentTemplate && currentTemplate.allowedVariables.length > 0"
              class="grid gap-2"
            >
              <div class="grid gap-0.5">
                <p class="text-sm font-medium">{{ t('admin.mail.variablesHeading') }}</p>
                <p class="text-xs text-muted-foreground">{{ t('admin.mail.variablesHint') }}</p>
              </div>
              <div class="flex flex-wrap gap-2">
                <button
                  v-for="varName in currentTemplate.allowedVariables"
                  :key="varName"
                  type="button"
                  :disabled="!canManage"
                  class="inline-flex items-center rounded-md border border-border bg-muted px-2.5 py-1 font-mono text-xs text-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background disabled:cursor-not-allowed disabled:opacity-50"
                  @click="insertVariable(varName)"
                >
                  {{ '{{' + varName + '}}' }}
                </button>
              </div>
            </div>

            <div class="grid gap-2">
              <div class="flex items-center justify-between gap-2">
                <Label for="mail-body">{{ t('admin.mail.bodyLabel') }}</Label>
                <span class="text-xs text-muted-foreground tabular-nums">
                  {{ t('admin.mail.charCount', { count: formatNumber(bodyInput.length) }) }}
                </span>
              </div>
              <textarea
                id="mail-body"
                ref="bodyTextarea"
                v-model="bodyInput"
                rows="12"
                :maxlength="MAX_BODY_LENGTH"
                :disabled="!canManage"
                class="flex min-h-64 w-full rounded-md border border-input bg-background px-3 py-2 font-mono text-sm text-foreground shadow-sm transition-colors placeholder:text-muted-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background disabled:cursor-not-allowed disabled:opacity-50"
              />
            </div>

            <div class="flex flex-wrap items-center gap-2">
              <Button
                variant="outline"
                :disabled="previewing || saving"
                @click="runPreview"
              >
                <Loader2 v-if="previewing" class="size-4 animate-spin" aria-hidden="true" />
                <Eye v-else class="size-4" aria-hidden="true" />
                {{ previewing ? t('admin.mail.previewing') : t('admin.mail.previewButton') }}
              </Button>
              <Button
                v-if="canManage"
                :disabled="saving || previewing"
                @click="saveTemplate"
              >
                <Loader2 v-if="saving" class="size-4 animate-spin" aria-hidden="true" />
                <Save v-else class="size-4" aria-hidden="true" />
                {{ saving ? t('admin.mail.saving') : t('admin.mail.saveButton') }}
              </Button>
            </div>
          </CardContent>
        </Card>

        <Card>
          <CardHeader>
            <CardTitle as="h2">{{ t('admin.mail.previewHeading') }}</CardTitle>
          </CardHeader>

          <CardContent class="grid gap-4">
            <div
              v-if="!preview"
              class="flex min-h-64 flex-col items-center justify-center gap-2 rounded-lg border border-dashed border-border px-6 py-10 text-center"
            >
              <Mail class="size-6 text-muted-foreground" aria-hidden="true" />
              <p class="text-sm text-muted-foreground">{{ t('admin.mail.previewEmpty') }}</p>
            </div>

            <template v-else>
              <div class="grid gap-1 rounded-md border border-border bg-muted/50 px-3 py-2">
                <span class="text-xs font-medium text-muted-foreground">
                  {{ t('admin.mail.previewSubjectLabel') }}
                </span>
                <p class="text-sm font-medium">{{ preview.subject }}</p>
              </div>

              <Alert
                v-if="preview.unknownVariables.length > 0"
                variant="warning"
                role="alert"
              >
                <TriangleAlert class="mt-0.5 size-5 shrink-0 text-warning" aria-hidden="true" />
                <div class="grid gap-1">
                  <AlertTitle>{{ t('admin.mail.unknownVarsTitle') }}</AlertTitle>
                  <AlertDescription class="text-foreground/90">
                    {{
                      t('admin.mail.unknownVarsDescription', {
                        vars: formatUnknownVars(preview.unknownVariables),
                      })
                    }}
                  </AlertDescription>
                </div>
              </Alert>

              <Tabs v-model="previewTab" :tabs="previewTabs">
                <template #tab-html>
                  <iframe
                    sandbox=""
                    :srcdoc="preview.html"
                    :title="t('admin.mail.previewFrameTitle')"
                    class="h-96 w-full rounded-md border border-border bg-white"
                  />
                </template>
                <template #tab-text>
                  <pre
                    class="max-h-96 overflow-auto whitespace-pre-wrap break-words rounded-md border border-border bg-muted p-4 font-mono text-xs"
                    tabindex="0"
                  >{{ preview.text }}</pre>
                </template>
              </Tabs>
            </template>
          </CardContent>
        </Card>
      </div>

      <Card v-if="canManage">
        <CardHeader>
          <CardTitle as="h2">{{ t('admin.mail.testHeading') }}</CardTitle>
          <CardDescription>{{ t('admin.mail.testDescription') }}</CardDescription>
        </CardHeader>

        <CardContent class="grid gap-4">
          <Alert v-if="testError" id="mail-test-error" variant="destructive" role="alert">
            <TriangleAlert class="mt-0.5 size-5 shrink-0 text-destructive" aria-hidden="true" />
            <AlertDescription class="text-foreground/90">{{ testError }}</AlertDescription>
          </Alert>

          <Alert v-if="testResult" variant="success" role="status">
            <CheckCircle2 class="mt-0.5 size-5 shrink-0 text-success" aria-hidden="true" />
            <div class="grid gap-1">
              <AlertDescription class="text-foreground/90">
                {{
                  t('admin.mail.testSentSuccess', {
                    to: testResult.to,
                    subject: testResult.subject,
                  })
                }}
              </AlertDescription>
              <p
                v-if="testResult.messageId && testResult.messageId.trim() !== ''"
                class="font-mono text-xs text-muted-foreground"
              >
                {{ t('admin.mail.testMessageId', { id: testResult.messageId }) }}
              </p>
            </div>
          </Alert>

          <form
            class="flex flex-col gap-4 sm:flex-row sm:items-end"
            novalidate
            @submit.prevent="sendTestEmail"
          >
            <div class="grid min-w-0 flex-1 gap-2 sm:max-w-md">
              <Label for="mail-test-to">{{ t('admin.mail.testRecipientLabel') }}</Label>
              <Input
                id="mail-test-to"
                v-model="testRecipient"
                type="email"
                inputmode="email"
                name="to"
                :placeholder="t('admin.mail.testRecipientPlaceholder')"
                autocomplete="email"
                :aria-invalid="testError ? 'true' : undefined"
                :aria-describedby="testError ? 'mail-test-error' : undefined"
              />
            </div>
            <Button type="submit" :disabled="sendingTest">
              <Loader2 v-if="sendingTest" class="size-4 animate-spin" aria-hidden="true" />
              <Send v-else class="size-4" aria-hidden="true" />
              {{ sendingTest ? t('admin.mail.testSending') : t('admin.mail.testSendButton') }}
            </Button>
          </form>
        </CardContent>
      </Card>
    </div>
  </AppLayout>
</template>
