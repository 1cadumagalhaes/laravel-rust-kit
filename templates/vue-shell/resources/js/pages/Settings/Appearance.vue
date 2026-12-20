<script setup lang="ts">
import { computed, type Component } from 'vue';
import { useForm } from '@inertiajs/vue3';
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
import { useTheme } from '@/composables/useTheme';
import {
  formatDate as formatDateWithLocale,
  formatMoney as formatMoneyWithLocale,
  formatNumber as formatNumberWithLocale,
} from '@/lib/i18n';
import type { LocaleDto, Money } from '@/types/generated';
import type { AppearanceSettingsPageProps, ThemePreference } from '@/types/pages';

interface ThemeOption {
  value: ThemePreference;
  label: string;
  icon: Component;
}

const props = defineProps<AppearanceSettingsPageProps>();

const { shell } = useShell();
const { t, locale, formatDate, formatNumber, formatMoney } = useI18n();
const { theme, resolvedTheme, setTheme } = useTheme();

const initialLocale = props.availableLocales.includes(shell.value.locale.locale)
  ? shell.value.locale.locale
  : (props.availableLocales[0] ?? shell.value.locale.locale);
const initialTimezone = props.availableTimezones.includes(shell.value.locale.timezone)
  ? shell.value.locale.timezone
  : (props.availableTimezones[0] ?? shell.value.locale.timezone);

const form = useForm({
  theme: props.currentTheme ?? theme.value,
  locale: initialLocale,
  timezone: initialTimezone,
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

function chooseTheme(value: ThemePreference): void {
  form.theme = value;
  setTheme(value);
}

function save(): void {
  setTheme(form.theme);
  form.post('/settings/appearance', { preserveScroll: true });
}
</script>

<template>
  <SettingsLayout>
    <div class="grid gap-6">
      <header class="grid gap-1">
        <h1 class="text-2xl font-semibold tracking-tight text-foreground">
          {{ t('settings.appearance.title') }}
        </h1>
        <p class="text-sm text-muted-foreground">
          {{ t('settings.appearance.description') }}
        </p>
      </header>

      <Alert v-if="props.status" variant="success" role="status" aria-live="polite">
        <CircleCheck class="mt-0.5 size-5 shrink-0 text-success" aria-hidden="true" />
        <div class="grid gap-1">
          <AlertTitle>{{ t('flash.success') }}</AlertTitle>
          <AlertDescription class="text-foreground/90">{{ props.status }}</AlertDescription>
        </div>
      </Alert>

      <Card>
        <CardHeader>
          <CardTitle as="h2" class="text-lg">{{ t('settings.appearance.theme') }}</CardTitle>
          <CardDescription>
            Choose a light, dark, or system-following theme. Changes apply immediately.
          </CardDescription>
        </CardHeader>
        <CardContent class="grid gap-4">
          <div
            role="group"
            :aria-label="t('settings.appearance.theme')"
            class="grid gap-2 sm:grid-cols-3"
          >
            <button
              v-for="option in themeOptions"
              :key="option.value"
              type="button"
              :aria-pressed="theme === option.value"
              :class="[
                'inline-flex min-h-10 items-center gap-2 rounded-md border px-3 py-2 text-sm font-medium transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background',
                theme === option.value
                  ? 'border-primary bg-primary/10 text-foreground'
                  : 'border-input bg-background text-foreground hover:bg-accent hover:text-accent-foreground',
              ]"
              @click="chooseTheme(option.value)"
            >
              <component :is="option.icon" class="size-4" aria-hidden="true" />
              <span>{{ option.label }}</span>
              <Check
                v-if="theme === option.value"
                class="ms-auto size-4"
                aria-hidden="true"
              />
            </button>
          </div>
          <p class="flex items-center gap-2 text-sm text-muted-foreground">
            <component
              :is="resolvedTheme === 'dark' ? Moon : Sun"
              class="size-4 shrink-0"
              aria-hidden="true"
            />
            <span>{{ t('common.theme.current', { theme: resolvedThemeLabel }) }}</span>
          </p>
        </CardContent>
      </Card>

      <form class="grid gap-6" novalidate @submit.prevent="save">
        <Card>
          <CardHeader>
            <CardTitle as="h2" class="text-lg">Locale and timezone</CardTitle>
            <CardDescription>
              These settings control how dates, numbers, and currency are formatted.
            </CardDescription>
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
                  {{ code }}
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
          <CardTitle as="h2" class="text-lg">Preview</CardTitle>
          <CardDescription>Sample formatting for the active locale and timezone.</CardDescription>
        </CardHeader>
        <CardContent class="grid gap-3">
          <dl class="grid gap-3 text-sm sm:grid-cols-3">
            <div class="grid gap-1 rounded-lg border border-border bg-muted/30 p-3">
              <dt class="text-muted-foreground">Date</dt>
              <dd class="font-medium tabular-nums text-foreground">{{ previewDate }}</dd>
            </div>
            <div class="grid gap-1 rounded-lg border border-border bg-muted/30 p-3">
              <dt class="text-muted-foreground">Number</dt>
              <dd class="font-medium tabular-nums text-foreground">{{ previewNumber }}</dd>
            </div>
            <div class="grid gap-1 rounded-lg border border-border bg-muted/30 p-3">
              <dt class="text-muted-foreground">Currency</dt>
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
