<script setup lang="ts">
import { computed, watch, type Component } from 'vue';
import { Head, useForm } from '@inertiajs/vue3';
import { RadioGroupItem, RadioGroupRoot } from 'reka-ui';
import {
  Check,
  CircleCheck,
  Globe,
  Loader2,
  Monitor,
  Moon,
  Sun,
} from 'lucide-vue-next';
import SettingsLayout from '@/layouts/SettingsLayout.vue';
import Alert from '@/components/ui/Alert.vue';
import AlertDescription from '@/components/ui/AlertDescription.vue';
import AlertTitle from '@/components/ui/AlertTitle.vue';
import Button from '@/components/ui/Button.vue';
import Card from '@/components/ui/Card.vue';
import CardContent from '@/components/ui/CardContent.vue';
import CardDescription from '@/components/ui/CardDescription.vue';
import CardFooter from '@/components/ui/CardFooter.vue';
import CardHeader from '@/components/ui/CardHeader.vue';
import CardTitle from '@/components/ui/CardTitle.vue';
import { useI18n } from '@/composables/useI18n';
import { useShell } from '@/composables/useShell';
import {
  hydrateThemeFromServer,
  isThemePreset,
  useTheme,
  type ThemePresetMeta,
} from '@/composables/useTheme';
import {
  formatDate as formatDateWithLocale,
  formatMoney as formatMoneyWithLocale,
  formatNumber as formatNumberWithLocale,
} from '@/lib/i18n';
import type { LocaleDto, Money } from '@/types/generated';
import type { AppearanceSettingsPageProps, ThemePreference, ThemePreset } from '@/types/pages';

interface ThemeOption {
  value: ThemePreference;
  label: string;
  icon: Component;
}

const props = defineProps<AppearanceSettingsPageProps>();

const { shell } = useShell();
const { t, locale, formatDate, formatNumber, formatMoney } = useI18n();
const { theme, preset, presets, resolvedTheme, setTheme, setPreset } = useTheme();

const statusMessage = computed(() =>
  props.status?.trim().toLowerCase() === 'appearance preferences updated.'
    ? t('settings.appearance.updated')
    : props.status,
);

hydrateThemeFromServer(props.currentTheme, props.currentThemePreset);

const initialLocale = props.availableLocales.includes(shell.value.locale.locale)
  ? shell.value.locale.locale
  : (props.availableLocales[0] ?? shell.value.locale.locale);
const initialTimezone = props.availableTimezones.includes(shell.value.locale.timezone)
  ? shell.value.locale.timezone
  : (props.availableTimezones[0] ?? shell.value.locale.timezone);
const initialPreset: ThemePreset = isThemePreset(preset.value) ? preset.value : 'default';

const form = useForm({
  theme: theme.value,
  themePreset: initialPreset,
  locale: initialLocale,
  timezone: initialTimezone,
});

watch([theme, preset], ([nextTheme, nextPreset]) => {
  form.theme = nextTheme;
  form.themePreset = nextPreset;
});

const themeOptions = computed<ThemeOption[]>(() => [
  { value: 'light', label: t('common.theme.light'), icon: Sun },
  { value: 'dark', label: t('common.theme.dark'), icon: Moon },
  { value: 'system', label: t('common.theme.system'), icon: Monitor },
]);

const resolvedThemeLabel = computed(() =>
  resolvedTheme.value === 'dark' ? t('common.theme.dark') : t('common.theme.light'),
);

const localeOptions = computed<string[]>(() => {
  const values = [...props.availableLocales];
  if (form.locale !== '' && !values.includes(form.locale)) {
    values.push(form.locale);
  }
  return values;
});

const timezoneOptions = computed<string[]>(() => {
  const values = [...props.availableTimezones];
  if (form.timezone !== '' && !values.includes(form.timezone)) {
    values.push(form.timezone);
  }
  return values;
});

const PREVIEW_DATE = '2026-12-19T14:30:00Z';
const PREVIEW_NUMBER = 1234567.89;
const PREVIEW_MONEY: Money = { minorUnits: 123456, currency: 'BRL' };

const previewLocale = computed<LocaleDto>(() => ({
  locale: form.locale === '' ? locale.value.locale : form.locale,
  fallbackLocale: locale.value.fallbackLocale,
  timezone: form.timezone === '' ? locale.value.timezone : form.timezone,
  availableLocales: props.availableLocales,
}));
const usingSavedFormatting = computed(
  () =>
    form.locale === locale.value.locale && form.timezone === locale.value.timezone,
);
const previewDate = computed(() => {
  const options: Intl.DateTimeFormatOptions = {
    dateStyle: 'medium',
    timeStyle: 'short',
    timeZone: previewLocale.value.timezone,
  };
  return usingSavedFormatting.value
    ? formatDate(PREVIEW_DATE, options)
    : formatDateWithLocale(PREVIEW_DATE, previewLocale.value, options);
});
const previewNumber = computed(() =>
  usingSavedFormatting.value
    ? formatNumber(PREVIEW_NUMBER)
    : formatNumberWithLocale(PREVIEW_NUMBER, previewLocale.value),
);
const previewMoney = computed(() =>
  usingSavedFormatting.value
    ? formatMoney(PREVIEW_MONEY)
    : formatMoneyWithLocale(PREVIEW_MONEY, previewLocale.value),
);

const selectClass =
  'flex min-h-10 w-full rounded-md border border-input bg-background px-3 py-2 text-base text-foreground shadow-sm transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background disabled:cursor-not-allowed disabled:opacity-50 aria-[invalid=true]:border-destructive md:text-sm';

function swatchesFor(entry: ThemePresetMeta) {
  return resolvedTheme.value === 'dark' ? entry.dark : entry.light;
}

function localeLabel(code: string): string {
  try {
    const displayNames = new Intl.DisplayNames([code], { type: 'language' });
    const label = displayNames.of(code);
    if (label !== undefined && label !== '') {
      return label.charAt(0).toUpperCase() + label.slice(1);
    }
  } catch {
    // Fall through to the raw locale tag when Intl.DisplayNames is unavailable.
  }
  return code;
}

function chooseTheme(value: ThemePreference): void {
  form.theme = value;
  setTheme(value);
}

function onThemeChange(value: unknown): void {
  if (value === 'light' || value === 'dark' || value === 'system') {
    chooseTheme(value);
  }
}

function choosePreset(value: ThemePreset): void {
  form.themePreset = value;
  setPreset(value);
}

function onPresetChange(value: unknown): void {
  if (typeof value === 'string' && isThemePreset(value)) {
    choosePreset(value);
  }
}

function save(): void {
  setTheme(form.theme);
  setPreset(form.themePreset);
  form.post('/settings/appearance', { preserveScroll: true });
}
</script>

<template>
  <SettingsLayout>
    <Head :title="t('settings.appearance.title')" />
    <div class="grid gap-6">
      <header class="grid gap-1">
        <h1 class="text-2xl font-semibold tracking-tight text-foreground">
          {{ t('settings.appearance.title') }}
        </h1>
        <p class="text-sm text-muted-foreground">
          {{ t('settings.appearance.description') }}
        </p>
      </header>

      <Alert v-if="statusMessage" variant="success" role="status" aria-live="polite">
        <CircleCheck class="mt-0.5 size-5 shrink-0 text-success" aria-hidden="true" />
        <div class="grid gap-1">
          <AlertTitle>{{ t('flash.success') }}</AlertTitle>
          <AlertDescription class="text-foreground/90">{{ statusMessage }}</AlertDescription>
        </div>
      </Alert>

      <Card>
        <CardHeader>
          <CardTitle as="h2" class="text-lg">{{ t('theme.preset.modeLabel') }}</CardTitle>
          <CardDescription>{{ t('theme.preset.modeDescription') }}</CardDescription>
        </CardHeader>
        <CardContent class="grid gap-4">
          <RadioGroupRoot
            :model-value="theme"
            :aria-label="t('theme.preset.modeLabel')"
            class="grid gap-2 sm:grid-cols-3"
            @update:model-value="onThemeChange"
          >
            <RadioGroupItem
              v-for="option in themeOptions"
              :key="option.value"
              :value="option.value"
              :class="[
                'inline-flex min-h-10 items-center gap-2 rounded-md border px-3 py-2 text-start text-sm font-medium transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background',
                theme === option.value
                  ? 'border-primary bg-primary/10 text-foreground'
                  : 'border-input bg-background text-foreground hover:bg-accent hover:text-accent-foreground',
              ]"
            >
              <component :is="option.icon" class="size-4 shrink-0" aria-hidden="true" />
              <span>{{ option.label }}</span>
              <Check
                v-if="theme === option.value"
                class="ms-auto size-4 shrink-0"
                aria-hidden="true"
              />
            </RadioGroupItem>
          </RadioGroupRoot>
          <p
            v-if="theme === 'system'"
            class="flex items-center gap-2 text-sm text-muted-foreground"
          >
            <component
              :is="resolvedTheme === 'dark' ? Moon : Sun"
              class="size-4 shrink-0"
              aria-hidden="true"
            />
            <span>{{ t('common.theme.current', { theme: resolvedThemeLabel }) }}</span>
          </p>
        </CardContent>
      </Card>

      <Card>
        <CardHeader>
          <CardTitle as="h2" class="text-lg">{{ t('theme.preset.title') }}</CardTitle>
          <CardDescription>{{ t('theme.preset.description') }}</CardDescription>
        </CardHeader>
        <CardContent>
          <div class="preset-preview-container">
            <RadioGroupRoot
              :model-value="preset"
              :aria-label="t('theme.preset.title')"
              class="preset-preview-grid"
              @update:model-value="onPresetChange"
            >
              <RadioGroupItem
                v-for="entry in presets"
                :key="entry.id"
                :value="entry.id"
                :aria-label="t(entry.labelKey)"
                :class="[
                  'group relative flex min-h-10 flex-col overflow-hidden rounded-xl border text-start transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background',
                  preset === entry.id
                    ? 'border-primary ring-1 ring-primary'
                    : 'border-border hover:border-input',
                ]"
              >
                <span
                  class="block p-2"
                  :style="{ backgroundColor: swatchesFor(entry).background }"
                  aria-hidden="true"
                >
                  <span
                    class="flex h-24 overflow-hidden rounded-lg border"
                    :style="{
                      borderColor: swatchesFor(entry).sidebarBorder,
                      backgroundColor: swatchesFor(entry).background,
                    }"
                  >
                    <span
                      class="flex w-12 shrink-0 flex-col gap-1 border-e p-1.5"
                      :style="{
                        backgroundColor: swatchesFor(entry).sidebar,
                        borderColor: swatchesFor(entry).sidebarBorder,
                      }"
                    >
                      <span
                        class="h-2.5 w-7 rounded-sm"
                        :style="{ backgroundColor: swatchesFor(entry).primary }"
                      />
                      <span
                        class="mt-1 h-2 w-8 rounded-sm"
                        :style="{ backgroundColor: swatchesFor(entry).sidebarAccent }"
                      />
                      <span class="flex items-center gap-1">
                        <span
                          class="size-1.5 shrink-0 rounded-full"
                          :style="{ backgroundColor: swatchesFor(entry).primary }"
                        />
                        <span
                          class="h-1.5 w-4 rounded-sm"
                          :style="{
                            backgroundColor: swatchesFor(entry).mutedForeground,
                            opacity: 0.7,
                          }"
                        />
                      </span>
                      <span
                        class="h-1.5 w-5 rounded-sm"
                        :style="{
                          backgroundColor: swatchesFor(entry).mutedForeground,
                          opacity: 0.4,
                        }"
                      />
                    </span>
                    <span class="flex min-w-0 flex-1 flex-col gap-1.5 p-1.5">
                      <span
                        class="h-1.5 w-9 rounded-sm"
                        :style="{
                          backgroundColor: swatchesFor(entry).foreground,
                          opacity: 0.7,
                        }"
                      />
                      <span
                        class="flex flex-1 flex-col gap-1 rounded-md border p-1.5"
                        :style="{
                          backgroundColor: swatchesFor(entry).card,
                          borderColor: swatchesFor(entry).sidebarBorder,
                        }"
                      >
                        <span
                          class="h-1.5 w-7 rounded-sm"
                          :style="{
                            backgroundColor: swatchesFor(entry).foreground,
                            opacity: 0.45,
                          }"
                        />
                        <span
                          class="h-2 w-9 rounded-sm"
                          :style="{ backgroundColor: swatchesFor(entry).primary }"
                        />
                        <span
                          class="mt-auto h-1.5 w-10 rounded-sm"
                          :style="{
                            backgroundColor: swatchesFor(entry).mutedForeground,
                            opacity: 0.35,
                          }"
                        />
                      </span>
                    </span>
                  </span>
                </span>
                <span class="flex items-start gap-2 border-t border-border p-2.5">
                  <span class="grid min-w-0 flex-1 gap-0.5">
                    <span class="text-sm font-semibold leading-tight text-foreground">
                      {{ t(entry.labelKey) }}
                    </span>
                    <span class="text-xs leading-snug text-muted-foreground">
                      {{ t(entry.descriptionKey) }}
                    </span>
                  </span>
                </span>
                <span
                  v-if="preset === entry.id"
                  class="absolute end-3 top-3 flex size-5 items-center justify-center rounded-full bg-primary text-primary-foreground shadow-sm"
                >
                  <Check class="size-3" aria-hidden="true" />
                </span>
              </RadioGroupItem>
            </RadioGroupRoot>
          </div>
        </CardContent>
      </Card>

      <form class="grid gap-6" novalidate @submit.prevent="save">
        <Card>
          <CardHeader>
            <CardTitle as="h2" class="text-lg">{{ t('settings.appearance.localeSection') }}</CardTitle>
            <CardDescription>{{ t('settings.appearance.localeDescription') }}</CardDescription>
          </CardHeader>
          <CardContent class="grid gap-4">
            <div class="grid gap-2">
              <label
                for="appearance-locale"
                class="text-sm font-medium leading-none text-foreground"
              >
                {{ t('settings.appearance.language') }}
              </label>
              <select
                id="appearance-locale"
                v-model="form.locale"
                name="locale"
                :class="selectClass"
                :aria-invalid="form.errors.locale ? 'true' : undefined"
                :aria-describedby="
                  form.errors.locale ? 'appearance-locale-error' : undefined
                "
              >
                <option v-for="code in localeOptions" :key="code" :value="code">
                  {{ localeLabel(code) }}
                </option>
              </select>
              <p
                v-if="form.errors.locale"
                id="appearance-locale-error"
                role="alert"
                class="text-sm font-medium text-destructive"
              >
                {{ form.errors.locale }}
              </p>
            </div>

            <div class="grid gap-2">
              <label
                for="appearance-timezone"
                class="text-sm font-medium leading-none text-foreground"
              >
                {{ t('settings.appearance.timezone') }}
              </label>
              <select
                id="appearance-timezone"
                v-model="form.timezone"
                name="timezone"
                :class="selectClass"
                :aria-invalid="form.errors.timezone ? 'true' : undefined"
                :aria-describedby="
                  form.errors.timezone ? 'appearance-timezone-error' : undefined
                "
              >
                <option v-for="zone in timezoneOptions" :key="zone" :value="zone">
                  {{ zone }}
                </option>
              </select>
              <p
                v-if="form.errors.timezone"
                id="appearance-timezone-error"
                role="alert"
                class="text-sm font-medium text-destructive"
              >
                {{ form.errors.timezone }}
              </p>
            </div>
          </CardContent>
          <CardFooter class="justify-end">
            <Button type="submit" :disabled="form.processing">
              <Loader2
                v-if="form.processing"
                class="size-4 animate-spin"
                aria-hidden="true"
              />
              {{ t('common.save') }}
            </Button>
          </CardFooter>
        </Card>
      </form>

      <Card>
        <CardHeader>
          <CardTitle as="h2" class="text-lg">{{ t('settings.appearance.previewTitle') }}</CardTitle>
          <CardDescription>{{ t('settings.appearance.previewDescription') }}</CardDescription>
        </CardHeader>
        <CardContent class="grid gap-3">
          <dl class="grid gap-3 text-sm sm:grid-cols-3">
            <div class="grid gap-1 rounded-lg border border-border bg-surface-subtle p-3">
              <dt class="text-muted-foreground">{{ t('settings.appearance.previewDate') }}</dt>
              <dd class="font-medium tabular-nums text-foreground">{{ previewDate }}</dd>
            </div>
            <div class="grid gap-1 rounded-lg border border-border bg-surface-subtle p-3">
              <dt class="text-muted-foreground">{{ t('settings.appearance.previewNumber') }}</dt>
              <dd class="font-medium tabular-nums text-foreground">{{ previewNumber }}</dd>
            </div>
            <div class="grid gap-1 rounded-lg border border-border bg-surface-subtle p-3">
              <dt class="text-muted-foreground">{{ t('settings.appearance.previewCurrency') }}</dt>
              <dd class="font-medium tabular-nums text-foreground">{{ previewMoney }}</dd>
            </div>
          </dl>
          <p class="flex flex-wrap items-center gap-1 text-xs text-muted-foreground">
            <Globe class="size-3 shrink-0" aria-hidden="true" />
            <span>{{ previewLocale.locale }} · {{ previewLocale.timezone }}</span>
          </p>
        </CardContent>
      </Card>
    </div>
  </SettingsLayout>
</template>
