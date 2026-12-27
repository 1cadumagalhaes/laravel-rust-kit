<script setup lang="ts">
import { Loader2, Mail, RotateCcw, Save, Send } from 'lucide-vue-next';
import Badge from '@/components/ui/Badge.vue';
import Button from '@/components/ui/Button.vue';
import Label from '@/components/ui/Label.vue';
import Switch from '@/components/ui/Switch.vue';
import { useI18n } from '@/composables/useI18n';
import type { TemplateSelectorItem, TemplateStatusKind } from './types';

const props = defineProps<{
  templates: TemplateSelectorItem[];
  selectedKey: string;
  supportedLocales: string[];
  selectedLocale: string;
  enabled: boolean;
  canManage: boolean;
  dirty: boolean;
  saving: boolean;
  activeDriverLabel: string;
}>();

const emit = defineEmits<{
  'select-key': [key: string];
  'select-locale': [locale: string];
  'update:enabled': [value: boolean];
  discard: [];
  save: [];
  'open-test': [];
}>();

const { t } = useI18n();

function statusDotClass(status: TemplateStatusKind): string {
  switch (status) {
    case 'custom':
      return 'bg-info';
    case 'disabled':
      return 'bg-warning';
    case 'default':
    default:
      return 'bg-muted-foreground/50';
  }
}

function formatLocaleLabel(loc: string): string {
  if (loc.toLowerCase() === 'en') {
    return 'EN';
  }
  if (loc.toLowerCase() === 'pt-br') {
    return 'PT-BR';
  }
  return loc.toUpperCase();
}
</script>

<template>
  <header
    class="rounded-xl border border-border bg-card shadow-[var(--shadow-card)]"
  >
    <!-- Primary Command Row -->
    <div
      class="flex flex-col gap-3 border-b border-border px-4 py-3 lg:flex-row lg:items-center lg:justify-between"
    >
      <div class="flex min-w-0 flex-wrap items-center gap-2.5">
        <div class="flex items-center gap-2">
          <Mail class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" />
          <h1 class="text-base font-semibold tracking-tight text-foreground sm:text-lg">
            {{ t('admin.mail.title') }}
          </h1>
        </div>

        <Badge variant="outline" class="px-2 py-0.5 text-[11px] font-medium text-muted-foreground">
          {{ t('admin.mail.driverLabel') }}: {{ props.activeDriverLabel }}
        </Badge>

        <Badge
          v-if="props.dirty"
          variant="warning"
          role="status"
          class="gap-1.5 px-2 py-0.5 text-[11px] font-medium"
        >
          <span class="size-1.5 rounded-full bg-current" aria-hidden="true" />
          {{ t('admin.mail.studio.dirtyBadge') }}
        </Badge>
        <Badge
          v-else
          variant="secondary"
          role="status"
          class="px-2 py-0.5 text-[11px] font-medium text-muted-foreground"
        >
          {{ t('admin.mail.studio.savedBadge') }}
        </Badge>
      </div>

      <div class="flex flex-wrap items-center gap-2">
        <div
          class="flex items-center gap-2 rounded-lg border border-border bg-background px-2.5 py-0.5"
          :title="t('admin.mail.enabledHint')"
        >
          <Label
            for="mail-studio-enabled"
            class="cursor-pointer whitespace-nowrap text-xs font-medium text-foreground"
          >
            {{
              props.enabled
                ? t('admin.mail.studio.enabledShort')
                : t('admin.mail.studio.enabledDisabledShort')
            }}
          </Label>
          <Switch
            id="mail-studio-enabled"
            :model-value="props.enabled"
            :disabled="!props.canManage"
            :aria-label="t('admin.mail.enabledLabel')"
            @update:model-value="emit('update:enabled', $event)"
          />
        </div>

        <Button
          v-if="props.canManage"
          variant="outline"
          size="sm"
          class="min-h-9"
          :disabled="!props.dirty || props.saving"
          :title="t('admin.mail.studio.discardHint')"
          @click="emit('discard')"
        >
          <RotateCcw class="size-3.5" aria-hidden="true" />
          {{ t('admin.mail.studio.discardButton') }}
        </Button>

        <Button
          v-if="props.canManage"
          variant="outline"
          size="sm"
          class="min-h-9"
          @click="emit('open-test')"
        >
          <Send class="size-3.5" aria-hidden="true" />
          {{ t('admin.mail.studio.openTestButton') }}
        </Button>

        <Button
          v-if="props.canManage"
          size="sm"
          class="min-h-9"
          :disabled="props.saving"
          :title="t('admin.mail.studio.saveShortcutHint')"
          @click="emit('save')"
        >
          <Loader2 v-if="props.saving" class="size-3.5 animate-spin" aria-hidden="true" />
          <Save v-else class="size-3.5" aria-hidden="true" />
          {{ props.saving ? t('admin.mail.saving') : t('admin.mail.saveButton') }}
        </Button>
      </div>
    </div>

    <!-- Template & Locale Switcher Row -->
    <div
      class="flex flex-col gap-3 px-4 py-2.5 lg:flex-row lg:items-center lg:justify-between"
    >
      <div
        role="group"
        :aria-label="t('admin.mail.studio.templatesAria')"
        class="flex min-w-0 flex-wrap items-center gap-1.5 px-0.5 py-0.5 lg:flex-nowrap lg:overflow-x-auto"
      >
        <button
          v-for="item in props.templates"
          :key="item.key"
          type="button"
          :aria-pressed="props.selectedKey === item.key"
          :title="`${item.label} — ${item.statusLabel}`"
          :class="[
            'inline-flex min-h-9 shrink-0 items-center gap-1.5 rounded-lg border px-2.5 py-1.5 text-xs font-medium transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background',
            props.selectedKey === item.key
              ? 'border-primary/40 bg-primary/10 text-foreground shadow-sm'
              : 'border-transparent bg-muted/60 text-muted-foreground hover:border-border hover:bg-accent/60 hover:text-foreground',
          ]"
          @click="emit('select-key', item.key)"
        >
          <span
            :class="['size-2 shrink-0 rounded-full', statusDotClass(item.status)]"
            aria-hidden="true"
          />
          <span class="whitespace-nowrap">{{ item.label }}</span>
          <span class="sr-only">({{ item.statusLabel }})</span>
        </button>
      </div>

      <div class="flex shrink-0 flex-wrap items-center gap-3">
        <!-- Status dot legend -->
        <div
          class="hidden items-center gap-3 text-[11px] text-muted-foreground 2xl:flex"
          aria-hidden="true"
        >
          <span class="inline-flex items-center gap-1.5">
            <span class="size-1.5 rounded-full bg-info" />
            {{ t('admin.mail.studio.statusCustom') }}
          </span>
          <span class="inline-flex items-center gap-1.5">
            <span class="size-1.5 rounded-full bg-muted-foreground/50" />
            {{ t('admin.mail.studio.statusDefault') }}
          </span>
          <span class="inline-flex items-center gap-1.5">
            <span class="size-1.5 rounded-full bg-warning" />
            {{ t('admin.mail.studio.statusDisabled') }}
          </span>
        </div>

        <!-- Locale Segmented Toggle -->
        <div
          role="group"
          :aria-label="t('admin.mail.localeLabel')"
          class="inline-flex items-center gap-0.5 rounded-lg bg-muted p-0.5"
        >
          <button
            v-for="loc in props.supportedLocales"
            :key="loc"
            type="button"
            :aria-pressed="props.selectedLocale === loc"
            :class="[
              'inline-flex min-h-8 items-center justify-center rounded-md px-2.5 py-1 text-xs font-semibold tracking-wide transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background',
              props.selectedLocale === loc
                ? 'bg-background text-foreground shadow-sm'
                : 'text-muted-foreground hover:text-foreground',
            ]"
            @click="emit('select-locale', loc)"
          >
            {{ formatLocaleLabel(loc) }}
          </button>
        </div>
      </div>
    </div>
  </header>
</template>
