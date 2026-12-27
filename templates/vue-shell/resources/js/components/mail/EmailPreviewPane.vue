<script setup lang="ts">
import { computed, onBeforeUnmount, ref } from 'vue';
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
} from 'lucide-vue-next';
import Alert from '@/components/ui/Alert.vue';
import AlertDescription from '@/components/ui/AlertDescription.vue';
import Button from '@/components/ui/Button.vue';
import { useI18n } from '@/composables/useI18n';
import type { EmailTemplatePreviewDto } from '@/types/admin';
import type { PreviewMode, PreviewStatus, PreviewViewport } from './types';

const props = defineProps<{
  preview: EmailTemplatePreviewDto | null;
  status: PreviewStatus;
  errorMessage: string;
  fallbackSubject: string;
  sampleVariables: Record<string, string>;
}>();

const emit = defineEmits<{
  refresh: [];
}>();

const { t } = useI18n();

const viewport = ref<PreviewViewport>('desktop');
const mode = ref<PreviewMode>('visual');
const copiedTarget = ref<'text' | 'source' | null>(null);
const copyError = ref(false);
let copyResetTimer: ReturnType<typeof setTimeout> | null = null;

onBeforeUnmount(() => {
  if (copyResetTimer !== null) {
    clearTimeout(copyResetTimer);
  }
});

const envelopeFrom = computed(
  () => props.sampleVariables.support_email?.trim() || 'support@example.test',
);

const envelopeTo = computed(
  () => props.sampleVariables.user_name?.trim() || 'recipient@example.test',
);

const envelopeSubject = computed(() => {
  if (props.preview?.subject && props.preview.subject.trim() !== '') {
    return props.preview.subject;
  }
  return props.fallbackSubject || '—';
});

const statusMeta = computed(() => {
  switch (props.status) {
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
});

const modeTabs = computed(() => [
  { id: 'visual' as const, label: t('admin.mail.studio.modeVisual'), icon: Eye },
  { id: 'text' as const, label: t('admin.mail.studio.modeText'), icon: FileText },
  { id: 'source' as const, label: t('admin.mail.studio.modeSource'), icon: Code2 },
]);

async function copyOutput(target: 'text' | 'source', content: string): Promise<void> {
  copyError.value = false;
  try {
    if (typeof navigator !== 'undefined' && navigator.clipboard?.writeText) {
      await navigator.clipboard.writeText(content);
    } else {
      throw new Error('clipboard unavailable');
    }
    copiedTarget.value = target;
    if (copyResetTimer !== null) {
      clearTimeout(copyResetTimer);
    }
    copyResetTimer = setTimeout(() => {
      copiedTarget.value = null;
    }, 2000);
  } catch {
    copyError.value = true;
  }
}
</script>

<template>
  <section
    class="@container flex h-full min-w-0 flex-1 flex-col overflow-hidden rounded-xl border border-border bg-card shadow-[var(--shadow-card)]"
    :aria-label="t('admin.mail.previewHeading')"
  >
    <!-- Preview Controls Bar -->
    <div
      class="flex flex-wrap items-center justify-between gap-2 border-b border-border bg-muted/35 px-3 py-2.5 @[620px]:flex-nowrap"
    >
      <!-- Output Mode Segmented Tabs -->
      <div
        role="tablist"
        :aria-label="t('admin.mail.studio.modeLabel')"
        class="inline-flex shrink-0 flex-wrap items-center gap-0.5 rounded-lg bg-muted p-0.5 @[620px]:flex-nowrap"
      >
        <button
          v-for="tab in modeTabs"
          :id="`mail-preview-tab-${tab.id}`"
          :key="tab.id"
          type="button"
          role="tab"
          :aria-selected="mode === tab.id"
          :aria-controls="`mail-preview-panel-${tab.id}`"
          :class="[
            'inline-flex min-h-8 items-center gap-1.5 whitespace-nowrap rounded-md px-2.5 py-1 text-xs font-medium transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background',
            mode === tab.id
              ? 'bg-background text-foreground shadow-sm'
              : 'text-muted-foreground hover:text-foreground',
          ]"
          @click="mode = tab.id"
        >
          <component :is="tab.icon" class="size-3.5 shrink-0" aria-hidden="true" />
          <span class="whitespace-nowrap">{{ tab.label }}</span>
        </button>
      </div>

      <!-- Status Pill + Viewport Switcher + Manual Refresh -->
      <div class="flex shrink-0 flex-wrap items-center gap-2 @[620px]:flex-nowrap">
        <span
          role="status"
          :class="[
            'inline-flex items-center gap-1.5 whitespace-nowrap rounded-full border px-2.5 py-1 text-[11px] font-medium leading-none',
            statusMeta.pillClass,
          ]"
        >
          <Loader2
            v-if="props.status === 'loading'"
            class="size-3 animate-spin"
            aria-hidden="true"
          />
          <span
            v-else
            :class="['size-1.5 rounded-full', statusMeta.dotClass]"
            aria-hidden="true"
          />
          {{ statusMeta.label }}
        </span>

        <div
          v-if="mode === 'visual'"
          role="group"
          :aria-label="t('admin.mail.studio.viewportLabel')"
          class="inline-flex items-center gap-0.5 rounded-lg bg-muted p-0.5"
        >
          <button
            type="button"
            :aria-pressed="viewport === 'desktop'"
            :aria-label="t('admin.mail.studio.viewportDesktop')"
            :title="t('admin.mail.studio.viewportDesktop')"
            :class="[
              'inline-flex min-h-8 min-w-8 items-center justify-center rounded-md transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring',
              viewport === 'desktop'
                ? 'bg-background text-foreground shadow-sm'
                : 'text-muted-foreground hover:text-foreground',
            ]"
            @click="viewport = 'desktop'"
          >
            <Monitor class="size-3.5" aria-hidden="true" />
          </button>
          <button
            type="button"
            :aria-pressed="viewport === 'mobile'"
            :aria-label="t('admin.mail.studio.viewportMobileHint')"
            :title="t('admin.mail.studio.viewportMobileHint')"
            :class="[
              'inline-flex min-h-8 min-w-8 items-center justify-center rounded-md transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring',
              viewport === 'mobile'
                ? 'bg-background text-foreground shadow-sm'
                : 'text-muted-foreground hover:text-foreground',
            ]"
            @click="viewport = 'mobile'"
          >
            <Smartphone class="size-3.5" aria-hidden="true" />
          </button>
        </div>

        <button
          type="button"
          :aria-label="t('admin.mail.studio.previewRefresh')"
          :title="t('admin.mail.studio.previewRefresh')"
          :disabled="props.status === 'loading'"
          class="inline-flex min-h-9 min-w-9 items-center justify-center rounded-md border border-border bg-background text-muted-foreground transition-colors hover:bg-accent hover:text-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring disabled:cursor-not-allowed disabled:opacity-50"
          @click="emit('refresh')"
        >
          <RefreshCw
            :class="['size-3.5', props.status === 'loading' ? 'animate-spin' : '']"
            aria-hidden="true"
          />
        </button>
      </div>
    </div>

    <!-- Email Client Envelope Header -->
    <div class="grid gap-1.5 border-b border-border bg-background px-4 py-3">
      <div class="flex items-baseline gap-2 text-xs">
        <span class="w-12 shrink-0 text-muted-foreground">
          {{ t('admin.mail.studio.envelopeFrom') }}
        </span>
        <span class="truncate font-mono text-foreground">{{ envelopeFrom }}</span>
      </div>
      <div class="flex items-baseline gap-2 text-xs">
        <span class="w-12 shrink-0 text-muted-foreground">
          {{ t('admin.mail.studio.envelopeTo') }}
        </span>
        <span class="truncate text-foreground">{{ envelopeTo }}</span>
      </div>
      <div class="flex items-baseline gap-2 pt-0.5 text-xs">
        <span class="w-12 shrink-0 text-muted-foreground">
          {{ t('admin.mail.studio.envelopeSubject') }}
        </span>
        <p class="min-w-0 break-words text-sm font-semibold text-foreground">
          {{ envelopeSubject }}
        </p>
      </div>
    </div>

    <!-- Error Notice -->
    <div v-if="props.errorMessage" class="px-4 pt-3">
      <Alert variant="destructive" role="alert">
        <TriangleAlert class="mt-0.5 size-4 shrink-0 text-destructive" aria-hidden="true" />
        <AlertDescription class="text-xs text-foreground/90">
          {{ props.errorMessage }}
        </AlertDescription>
      </Alert>
    </div>

    <!-- Preview Body Area -->
    <div class="flex flex-1 flex-col bg-muted/35 p-3 sm:p-5">
      <div
        v-if="!props.preview && props.status === 'loading'"
        class="flex min-h-[600px] flex-1 flex-col items-center justify-center gap-2 rounded-lg border border-dashed border-border bg-background px-6 text-center"
      >
        <Loader2 class="size-6 animate-spin text-muted-foreground" aria-hidden="true" />
        <p class="text-sm text-muted-foreground">
          {{ t('admin.mail.studio.previewLoadingOverlay') }}
        </p>
      </div>

      <div
        v-else-if="!props.preview"
        class="flex min-h-[600px] flex-1 flex-col items-center justify-center gap-2 rounded-lg border border-dashed border-border bg-background px-6 text-center"
      >
        <Mail class="size-6 text-muted-foreground" aria-hidden="true" />
        <p class="text-sm text-muted-foreground">{{ t('admin.mail.previewEmpty') }}</p>
      </div>

      <template v-else>
        <!-- Visual (HTML) iframe -->
        <div
          v-show="mode === 'visual'"
          id="mail-preview-panel-visual"
          role="tabpanel"
          aria-labelledby="mail-preview-tab-visual"
          class="flex flex-1 flex-col"
        >
          <div
            :class="[
              'flex flex-1 flex-col overflow-hidden bg-white transition-[max-width] duration-200',
              viewport === 'mobile'
                ? 'mx-auto w-[375px] max-w-full rounded-2xl border-2 border-border shadow-md'
                : 'mx-auto w-full rounded-lg border border-border shadow-sm',
            ]"
          >
            <iframe
              sandbox=""
              :srcdoc="props.preview.html"
              :title="t('admin.mail.previewFrameTitle')"
              class="block min-h-[600px] w-full flex-1 border-0 bg-white"
            />
          </div>
        </div>

        <!-- Plain Text -->
        <div
          v-show="mode === 'text'"
          id="mail-preview-panel-text"
          role="tabpanel"
          aria-labelledby="mail-preview-tab-text"
          class="flex flex-1 flex-col gap-2"
        >
          <div class="flex items-center justify-between gap-2">
            <span class="text-xs font-medium text-muted-foreground">
              {{ t('admin.mail.previewTabText') }}
            </span>
            <Button
              variant="outline"
              size="sm"
              class="min-h-8 px-2.5 text-xs"
              @click="copyOutput('text', props.preview.text)"
            >
              <Check
                v-if="copiedTarget === 'text'"
                class="size-3.5 text-success"
                aria-hidden="true"
              />
              <Copy v-else class="size-3.5" aria-hidden="true" />
              {{
                copiedTarget === 'text'
                  ? t('admin.mail.studio.copied')
                  : t('admin.mail.studio.copyText')
              }}
            </Button>
          </div>
          <p v-if="copyError" class="text-xs text-destructive" role="alert">
            {{ t('admin.mail.studio.copyError') }}
          </p>
          <pre
            v-if="props.preview.text"
            class="min-h-[560px] flex-1 overflow-auto whitespace-pre-wrap break-words rounded-lg border border-border bg-background p-4 font-mono text-xs leading-relaxed text-foreground"
            tabindex="0"
          >{{ props.preview.text }}</pre>
          <p v-else class="rounded-lg border border-dashed border-border bg-background p-6 text-center text-xs text-muted-foreground">
            {{ t('admin.mail.studio.textEmpty') }}
          </p>
        </div>

        <!-- HTML Source -->
        <div
          v-show="mode === 'source'"
          id="mail-preview-panel-source"
          role="tabpanel"
          aria-labelledby="mail-preview-tab-source"
          class="flex flex-1 flex-col gap-2"
        >
          <div class="flex items-center justify-between gap-2">
            <span class="text-xs font-medium text-muted-foreground">
              {{ t('admin.mail.studio.modeSource') }}
            </span>
            <Button
              variant="outline"
              size="sm"
              class="min-h-8 px-2.5 text-xs"
              @click="copyOutput('source', props.preview.html)"
            >
              <Check
                v-if="copiedTarget === 'source'"
                class="size-3.5 text-success"
                aria-hidden="true"
              />
              <Copy v-else class="size-3.5" aria-hidden="true" />
              {{
                copiedTarget === 'source'
                  ? t('admin.mail.studio.copied')
                  : t('admin.mail.studio.copyHtml')
              }}
            </Button>
          </div>
          <p v-if="copyError" class="text-xs text-destructive" role="alert">
            {{ t('admin.mail.studio.copyError') }}
          </p>
          <pre
            v-if="props.preview.html"
            class="min-h-[560px] flex-1 overflow-auto whitespace-pre-wrap break-words rounded-lg border border-border bg-background p-4 font-mono text-xs leading-relaxed text-foreground"
            tabindex="0"
          >{{ props.preview.html }}</pre>
          <p v-else class="rounded-lg border border-dashed border-border bg-background p-6 text-center text-xs text-muted-foreground">
            {{ t('admin.mail.studio.sourceEmpty') }}
          </p>
        </div>
      </template>
    </div>
  </section>
</template>
