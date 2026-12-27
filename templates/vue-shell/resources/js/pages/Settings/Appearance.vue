<script setup lang="ts">
import { computed, ref, watch, type Component } from 'vue';
import { Head, useForm } from '@inertiajs/vue3';
import { RadioGroupItem, RadioGroupRoot } from 'reka-ui';
import {
  BarChart3,
  Check,
  CircleCheck,
  Globe,
  LayoutDashboard,
  Loader2,
  Monitor,
  Moon,
  Plus,
  RotateCcw,
  Settings as SettingsIcon,
  Sparkles,
  Sun,
  TrendingUp,
} from 'lucide-vue-next';
import SettingsLayout from '@/layouts/SettingsLayout.vue';
import Alert from '@/components/ui/Alert.vue';
import AlertDescription from '@/components/ui/AlertDescription.vue';
import AlertTitle from '@/components/ui/AlertTitle.vue';
import Badge from '@/components/ui/Badge.vue';
import Button from '@/components/ui/Button.vue';
import Card from '@/components/ui/Card.vue';
import CardContent from '@/components/ui/CardContent.vue';
import CardDescription from '@/components/ui/CardDescription.vue';
import CardFooter from '@/components/ui/CardFooter.vue';
import CardHeader from '@/components/ui/CardHeader.vue';
import CardTitle from '@/components/ui/CardTitle.vue';
import Input from '@/components/ui/Input.vue';
import { useI18n } from '@/composables/useI18n';
import { useShell } from '@/composables/useShell';
import {
  hydrateThemeFromServer,
  invertedSidebarSwatchFor,
  isThemeBorder,
  isThemeDensity,
  isThemeFont,
  isThemeIconStroke,
  isThemePreset,
  isThemeRadius,
  isThemeShadow,
  isThemeSidebar,
  isThemeStyle,
  useTheme,
  type ThemePresetMeta,
  type ThemeStylePackMeta,
} from '@/composables/useTheme';
import {
  formatDate as formatDateWithLocale,
  formatMoney as formatMoneyWithLocale,
  formatNumber as formatNumberWithLocale,
} from '@/lib/i18n';
import { useThemeI18n } from '@/lib/i18n-theme';
import type { LocaleDto, Money } from '@/types/generated';
import type {
  AppearanceSettingsPageProps,
  ThemeBorder,
  ThemeDensity,
  ThemeFont,
  ThemeIconStroke,
  ThemePreference,
  ThemePreset,
  ThemeRadius,
  ThemeShadow,
  ThemeSidebar,
} from '@/types/pages';

interface AxisOption<T extends string> {
  value: T;
  labelKey: string;
  descriptionKey: string;
}

/** Chrome resolved per style pack so its mini workspace mirrors real tokens. */
interface PackChrome {
  radius: string;
  surface: string;
  frameBorder: string;
  sidebarBackground: string;
  sidebarBorder: string;
  sidebarAccent: string;
  sidebarForeground: string;
  mutedForeground: string;
  primary: string;
  foreground: string;
  cardBackground: string;
  cardBorder: string;
  cardShadow: string;
  fontFamily: string;
  fontWeight: string;
  pad: string;
  gap: string;
  framePad: string;
  iconStroke: number;
}

interface PackCard {
  id: string;
  nameKey: string;
  descriptionKey: string;
  traitsKeys: readonly [string, string];
  chrome: PackChrome;
}

const RADIUS_PX: Record<ThemeRadius, string> = {
  sharp: '0px',
  compact: '4px',
  default: '7px',
  soft: '11px',
  pill: '14px',
};

const FONT_TOKENS: Record<ThemeFont, { family: string; weight: string }> = {
  instrument: {
    family: "'Instrument Sans', ui-sans-serif, system-ui, sans-serif",
    weight: '600',
  },
  editorial: { family: "'Instrument Serif', ui-serif, Georgia, serif", weight: '400' },
  system: {
    family: 'ui-sans-serif, system-ui, -apple-system, sans-serif',
    weight: '600',
  },
  mono: {
    family: 'ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace',
    weight: '600',
  },
};

const DENSITY_SPACE: Record<ThemeDensity, { pad: string; gap: string; framePad: string }> = {
  compact: { pad: '6px', gap: '3px', framePad: '8px' },
  comfortable: { pad: '9px', gap: '5px', framePad: '10px' },
  spacious: { pad: '12px', gap: '7px', framePad: '12px' },
};

const DENSITY_BARS: Record<ThemeDensity, readonly string[]> = {
  compact: ['5px', '4px', '5px'],
  comfortable: ['5px', '6px', '5px'],
  spacious: ['5px', '8px', '5px'],
};

const ICON_STROKE_PX: Record<ThemeIconStroke, number> = {
  thin: 1.5,
  regular: 1.75,
  bold: 2.15,
};

const CRISP_BORDER_LIGHT = '#7c8ba1';
const CRISP_BORDER_DARK = '#64748b';

const props = defineProps<AppearanceSettingsPageProps>();

const { shell } = useShell();
const { t, locale, formatDate, formatNumber, formatMoney } = useI18n();
const { tTheme } = useThemeI18n();
const {
  theme,
  preset,
  presets,
  resolvedTheme,
  activePresetMeta,
  radius,
  shadow,
  border,
  font,
  density,
  sidebar,
  iconStroke,
  stylePack,
  stylePacks,
  isDefaultStyle,
  setTheme,
  setPreset,
  setRadius,
  setShadow,
  setBorder,
  setFont,
  setDensity,
  setSidebar,
  setIconStroke,
  applyStylePack,
  resetThemeDefaults,
} = useTheme();

hydrateThemeFromServer(props.currentTheme, props.currentThemePreset, {
  style: props.currentThemeStyle,
  radius: props.currentThemeRadius,
  shadow: props.currentThemeShadow,
  border: props.currentThemeBorder,
  font: props.currentThemeFont,
  density: props.currentThemeDensity,
  sidebar: props.currentThemeSidebar,
  iconStroke: props.currentThemeIconStroke,
});

// Backend strings are already localized; only the English source string needs
// mapping. Anything else (e.g. pt-BR) passes through untouched.
const statusMessage = computed(() =>
  props.status?.trim().toLowerCase() === 'appearance preferences updated.'
    ? t('settings.appearance.updated')
    : props.status,
);

const initialLocale = props.availableLocales.includes(shell.value.locale.locale)
  ? shell.value.locale.locale
  : (props.availableLocales[0] ?? shell.value.locale.locale);
const initialTimezone = props.availableTimezones.includes(shell.value.locale.timezone)
  ? shell.value.locale.timezone
  : (props.availableTimezones[0] ?? shell.value.locale.timezone);

const form = useForm({
  theme: theme.value,
  themePreset: isThemePreset(preset.value) ? preset.value : 'default',
  themeStyle: stylePack.value,
  themeRadius: radius.value,
  themeShadow: shadow.value,
  themeBorder: border.value,
  themeFont: font.value,
  themeDensity: density.value,
  themeSidebar: sidebar.value,
  themeIconStroke: iconStroke.value,
  locale: initialLocale,
  timezone: initialTimezone,
});

watch(
  [theme, preset, stylePack, radius, shadow, border, font, density, sidebar, iconStroke],
  ([
    nextTheme,
    nextPreset,
    nextStyle,
    nextRadius,
    nextShadow,
    nextBorder,
    nextFont,
    nextDensity,
    nextSidebar,
    nextIconStroke,
  ]) => {
    form.theme = nextTheme;
    form.themePreset = nextPreset;
    form.themeStyle = nextStyle;
    form.themeRadius = nextRadius;
    form.themeShadow = nextShadow;
    form.themeBorder = nextBorder;
    form.themeFont = nextFont;
    form.themeDensity = nextDensity;
    form.themeSidebar = nextSidebar;
    form.themeIconStroke = nextIconStroke;
  },
);

const modeOptions: readonly { value: ThemePreference; icon: Component }[] = [
  { value: 'light', icon: Sun },
  { value: 'dark', icon: Moon },
  { value: 'system', icon: Monitor },
];

function axisOptions<T extends string>(prefix: string, values: readonly T[]): AxisOption<T>[] {
  return values.map((value) => ({
    value,
    labelKey: `${prefix}.${value}`,
    descriptionKey: `${prefix}.${value}.desc`,
  }));
}

const radiusOptions = axisOptions<ThemeRadius>('themeStudio.radius', [
  'sharp',
  'compact',
  'default',
  'soft',
  'pill',
]);
const shadowOptions = axisOptions<ThemeShadow>('themeStudio.shadow', [
  'flat',
  'subtle',
  'elevated',
  'brutal',
]);
const borderOptions = axisOptions<ThemeBorder>('themeStudio.border', [
  'subtle',
  'crisp',
  'strong',
]);
const fontOptions = axisOptions<ThemeFont>('themeStudio.font', [
  'instrument',
  'editorial',
  'system',
  'mono',
]);
const densityOptions = axisOptions<ThemeDensity>('themeStudio.density', [
  'compact',
  'comfortable',
  'spacious',
]);
const sidebarOptions = axisOptions<ThemeSidebar>('themeStudio.sidebar', [
  'tinted',
  'canvas',
  'inverted',
]);
const iconStrokeOptions = axisOptions<ThemeIconStroke>('themeStudio.iconStroke', [
  'thin',
  'regular',
  'bold',
]);

const resolvedThemeLabel = computed(() =>
  resolvedTheme.value === 'dark' ? t('common.theme.dark') : t('common.theme.light'),
);

const activePackLabel = computed<string>(() => {
  const id = stylePack.value;
  const pack = id === null ? undefined : stylePacks.find((entry) => entry.id === id);
  return pack ? tTheme(pack.nameKey) : tTheme('themeStudio.packs.customBadge');
});

const previewSummary = computed<string>(() =>
  tTheme('themeStudio.preview.activeSummary', {
    pack: activePackLabel.value,
    mode: resolvedThemeLabel.value,
  }),
);

const themeErrorMessages = computed<string[]>(() => {
  const errors = form.errors as unknown as Record<string, string | undefined>;
  const fields = [
    'theme',
    'themePreset',
    'themeStyle',
    'themeRadius',
    'themeShadow',
    'themeBorder',
    'themeFont',
    'themeDensity',
    'themeSidebar',
    'themeIconStroke',
  ] as const;
  const messages: string[] = [];
  for (const field of fields) {
    const message = errors[field];
    if (typeof message === 'string' && message !== '') {
      messages.push(message);
    }
  }
  return messages;
});

function modeLabel(value: ThemePreference): string {
  return t(`common.theme.${value}`);
}

function swatchesFor(entry: ThemePresetMeta) {
  return resolvedTheme.value === 'dark' ? entry.dark : entry.light;
}

function presetMetaFor(id: ThemePreset): ThemePresetMeta {
  return presets.find((entry) => entry.id === id) ?? activePresetMeta.value;
}

function shadowFor(axis: ThemeShadow, ink: string, dark: boolean): string {
  switch (axis) {
    case 'flat':
      return 'none';
    case 'subtle':
      return dark ? '0 1px 2px 0 rgb(0 0 0 / 0.4)' : '0 1px 2px 0 rgb(15 23 42 / 0.08)';
    case 'elevated':
      return dark
        ? '0 10px 20px -8px rgb(0 0 0 / 0.62), 0 2px 5px -1px rgb(0 0 0 / 0.45)'
        : '0 8px 18px -6px rgb(15 23 42 / 0.22), 0 2px 5px -1px rgb(15 23 42 / 0.1)';
    case 'brutal':
      return `3px 3px 0 0 ${ink}`;
  }
}

function paintBorder(axis: ThemeBorder, subtleColor: string, ink: string, dark: boolean): string {
  if (axis === 'strong') {
    return `2px solid ${ink}`;
  }
  if (axis === 'crisp') {
    return `1px solid ${dark ? CRISP_BORDER_DARK : CRISP_BORDER_LIGHT}`;
  }
  return `1px solid ${subtleColor}`;
}

function borderSwatch(axis: ThemeBorder): string {
  if (axis === 'strong') {
    return '2px solid var(--foreground)';
  }
  if (axis === 'crisp') {
    return `1px solid ${resolvedTheme.value === 'dark' ? CRISP_BORDER_DARK : CRISP_BORDER_LIGHT}`;
  }
  return '1px solid var(--border)';
}

function sidebarSwatch(axis: ThemeSidebar): string {
  if (axis === 'inverted') {
    return invertedSidebarSwatchFor(preset.value);
  }
  return axis === 'canvas' ? 'var(--background)' : 'var(--sidebar-accent)';
}

function packChrome(pack: ThemeStylePackMeta): PackChrome {
  const sw = swatchesFor(presetMetaFor(pack.axes.preset));
  const inverted = pack.invertedSidebar;
  const dark = resolvedTheme.value === 'dark';
  const polarity = pack.axes.sidebar;
  const sidebarTokens =
    polarity === 'inverted'
      ? {
          background: inverted.sidebar,
          border: inverted.sidebarBorder,
          accent: inverted.sidebarAccent,
          foreground: inverted.sidebarForeground,
          muted: inverted.mutedForeground,
          primary: inverted.primary,
        }
      : polarity === 'canvas'
        ? {
            background: sw.background,
            border: sw.sidebarBorder,
            accent: sw.sidebarAccent,
            foreground: sw.foreground,
            muted: sw.mutedForeground,
            primary: sw.primary,
          }
        : {
            background: sw.sidebar,
            border: sw.sidebarBorder,
            accent: sw.sidebarAccent,
            foreground: sw.foreground,
            muted: sw.mutedForeground,
            primary: sw.primary,
          };
  const typography = FONT_TOKENS[pack.axes.font];
  const space = DENSITY_SPACE[pack.axes.density];
  return {
    radius: RADIUS_PX[pack.axes.radius],
    surface: sw.background,
    frameBorder: paintBorder(pack.axes.border, sw.sidebarBorder, sw.foreground, dark),
    sidebarBackground: sidebarTokens.background,
    sidebarBorder: sidebarTokens.border,
    sidebarAccent: sidebarTokens.accent,
    sidebarForeground: sidebarTokens.foreground,
    mutedForeground: sidebarTokens.muted,
    primary: sidebarTokens.primary,
    foreground: sw.foreground,
    cardBackground: sw.card,
    cardBorder: paintBorder(pack.axes.border, sw.sidebarBorder, sw.foreground, dark),
    cardShadow: shadowFor(pack.axes.shadow, sw.foreground, dark),
    fontFamily: typography.family,
    fontWeight: typography.weight,
    pad: space.pad,
    gap: space.gap,
    framePad: space.framePad,
    iconStroke: ICON_STROKE_PX[pack.axes.iconStroke],
  };
}

const packCards = computed<PackCard[]>(() =>
  stylePacks.map((pack) => ({
    id: pack.id,
    nameKey: pack.nameKey,
    descriptionKey: pack.descriptionKey,
    traitsKeys: pack.traitsKeys,
    chrome: packChrome(pack),
  })),
);

const optionBaseClass =
  'inline-flex min-h-10 items-center gap-2 rounded-md border px-2.5 py-2 text-start text-sm font-medium transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background';

function optionClass(active: boolean): string[] {
  return [
    optionBaseClass,
    active
      ? 'border-primary bg-primary/10 text-foreground'
      : 'border-input bg-background text-foreground hover:bg-accent hover:text-accent-foreground',
  ];
}

function onModeChange(value: unknown): void {
  if (value === 'light' || value === 'dark' || value === 'system') {
    setTheme(value);
  }
}

function onStylePackChange(value: unknown): void {
  if (typeof value === 'string' && isThemeStyle(value)) {
    applyStylePack(value);
  }
}

function onPresetChange(value: unknown): void {
  if (typeof value === 'string' && isThemePreset(value)) {
    setPreset(value);
  }
}

function onRadiusChange(value: unknown): void {
  if (typeof value === 'string' && isThemeRadius(value)) {
    setRadius(value);
  }
}

function onShadowChange(value: unknown): void {
  if (typeof value === 'string' && isThemeShadow(value)) {
    setShadow(value);
  }
}

function onBorderChange(value: unknown): void {
  if (typeof value === 'string' && isThemeBorder(value)) {
    setBorder(value);
  }
}

function onFontChange(value: unknown): void {
  if (typeof value === 'string' && isThemeFont(value)) {
    setFont(value);
  }
}

function onDensityChange(value: unknown): void {
  if (typeof value === 'string' && isThemeDensity(value)) {
    setDensity(value);
  }
}

function onSidebarChange(value: unknown): void {
  if (typeof value === 'string' && isThemeSidebar(value)) {
    setSidebar(value);
  }
}

function onIconStrokeChange(value: unknown): void {
  if (typeof value === 'string' && isThemeIconStroke(value)) {
    setIconStroke(value);
  }
}

const previewWorkspace = ref<string>('');

function fillPreviewSample(): void {
  previewWorkspace.value = tTheme('themeStudio.preview.workspace');
}

function clearPreviewSample(): void {
  previewWorkspace.value = '';
}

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
  () => form.locale === locale.value.locale && form.timezone === locale.value.timezone,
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

function save(): void {
  // Every control already applied itself live; mirror that state onto the payload.
  form.theme = theme.value;
  form.themePreset = preset.value;
  form.themeStyle = stylePack.value;
  form.themeRadius = radius.value;
  form.themeShadow = shadow.value;
  form.themeBorder = border.value;
  form.themeFont = font.value;
  form.themeDensity = density.value;
  form.themeSidebar = sidebar.value;
  form.themeIconStroke = iconStroke.value;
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
          <div class="flex flex-wrap items-start justify-between gap-3">
            <div class="grid min-w-0 gap-1">
              <CardTitle as="h2" class="text-lg">
                {{ tTheme('themeStudio.packs.title') }}
              </CardTitle>
              <CardDescription>{{ tTheme('themeStudio.packs.description') }}</CardDescription>
            </div>
            <div class="flex flex-wrap items-center gap-2">
              <Badge variant="secondary" class="kit-badge">{{ activePackLabel }}</Badge>
              <Button
                type="button"
                variant="outline"
                size="sm"
                class="min-h-10"
                :disabled="isDefaultStyle"
                @click="resetThemeDefaults"
              >
                <RotateCcw class="size-4 shrink-0" aria-hidden="true" />
                {{ tTheme('themeStudio.packs.reset') }}
              </Button>
            </div>
          </div>
        </CardHeader>
        <CardContent>
          <div class="style-pack-container">
            <RadioGroupRoot
              :model-value="stylePack ?? ''"
              :aria-label="tTheme('themeStudio.packs.title')"
              class="style-pack-grid"
              @update:model-value="onStylePackChange"
            >
              <RadioGroupItem
                v-for="card in packCards"
                :key="card.id"
                :value="card.id"
                :aria-label="tTheme(card.nameKey)"
                :class="[
                  'group relative flex min-h-10 flex-col overflow-hidden rounded-xl border text-start transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background',
                  stylePack === card.id
                    ? 'border-primary ring-1 ring-primary'
                    : 'border-border hover:border-input',
                ]"
              >
                <span
                  class="block"
                  :style="{ backgroundColor: card.chrome.surface, padding: card.chrome.framePad }"
                  aria-hidden="true"
                >
                  <span
                    class="flex overflow-hidden"
                    :style="{
                      borderRadius: card.chrome.radius,
                      border: card.chrome.frameBorder,
                      backgroundColor: card.chrome.surface,
                    }"
                  >
                    <span
                      class="flex shrink-0 flex-col"
                      :style="{
                        width: '32%',
                        backgroundColor: card.chrome.sidebarBackground,
                        borderInlineEnd: `1px solid ${card.chrome.sidebarBorder}`,
                        padding: card.chrome.pad,
                        gap: card.chrome.gap,
                      }"
                    >
                      <span
                        class="block"
                        :style="{
                          height: '5px',
                          width: '74%',
                          borderRadius: '3px',
                          backgroundColor: card.chrome.primary,
                        }"
                      />
                      <span
                        class="block"
                        :style="{
                          height: '5px',
                          width: '92%',
                          borderRadius: '3px',
                          backgroundColor: card.chrome.sidebarAccent,
                        }"
                      />
                      <span
                        class="block"
                        :style="{
                          height: '4px',
                          width: '62%',
                          borderRadius: '3px',
                          backgroundColor: card.chrome.mutedForeground,
                          opacity: '0.55',
                        }"
                      />
                      <span
                        class="block"
                        :style="{
                          height: '4px',
                          width: '78%',
                          borderRadius: '3px',
                          backgroundColor: card.chrome.mutedForeground,
                          opacity: '0.35',
                        }"
                      />
                    </span>
                    <span
                      class="flex min-w-0 flex-1 flex-col"
                      :style="{ padding: card.chrome.pad, gap: card.chrome.gap }"
                    >
                      <span class="flex items-center justify-between gap-1">
                        <span
                          class="block"
                          :style="{
                            height: '4px',
                            width: '42%',
                            borderRadius: '3px',
                            backgroundColor: card.chrome.foreground,
                            opacity: '0.6',
                          }"
                        />
                        <span class="flex items-center gap-1">
                          <span
                            :style="{
                              fontFamily: card.chrome.fontFamily,
                              fontWeight: card.chrome.fontWeight,
                              fontSize: '10px',
                              lineHeight: '1',
                              color: card.chrome.foreground,
                            }"
                          >
                            Aa
                          </span>
                          <Sparkles
                            :size="12"
                            :stroke-width="card.chrome.iconStroke"
                            :style="{
                              strokeWidth: String(card.chrome.iconStroke),
                              color: card.chrome.primary,
                            }"
                          />
                        </span>
                      </span>
                      <span
                        class="flex min-h-[44px] min-w-0 flex-col"
                        :style="{
                          backgroundColor: card.chrome.cardBackground,
                          border: card.chrome.cardBorder,
                          boxShadow: card.chrome.cardShadow,
                          borderRadius: card.chrome.radius,
                          padding: card.chrome.pad,
                          gap: card.chrome.gap,
                        }"
                      >
                        <span
                          class="block"
                          :style="{
                            height: '3px',
                            width: '52%',
                            borderRadius: '2px',
                            backgroundColor: card.chrome.mutedForeground,
                          }"
                        />
                        <span
                          class="block"
                          :style="{
                            height: '8px',
                            width: '66%',
                            borderRadius: '2px',
                            backgroundColor: card.chrome.foreground,
                            opacity: '0.8',
                          }"
                        />
                        <span class="mt-auto flex items-center gap-1">
                          <span
                            class="block"
                            :style="{
                              height: '9px',
                              width: '34px',
                              borderRadius: card.chrome.radius,
                              backgroundColor: card.chrome.primary,
                            }"
                          />
                          <span
                            class="block"
                            :style="{
                              height: '9px',
                              width: '22px',
                              borderRadius: card.chrome.radius,
                              border: card.chrome.cardBorder,
                              backgroundColor: 'transparent',
                            }"
                          />
                        </span>
                      </span>
                    </span>
                  </span>
                </span>
                <span class="flex min-w-0 flex-col gap-1 border-t border-border p-2.5">
                  <span
                    class="min-w-0 text-sm leading-tight text-foreground"
                    :style="{
                      fontFamily: card.chrome.fontFamily,
                      fontWeight: card.chrome.fontWeight,
                    }"
                  >
                    {{ tTheme(card.nameKey) }}
                  </span>
                  <span class="min-w-0 text-xs leading-snug text-muted-foreground">
                    {{ tTheme(card.descriptionKey) }}
                  </span>
                  <span class="mt-1 flex flex-wrap gap-1">
                    <span
                      v-for="traitKey in card.traitsKeys"
                      :key="traitKey"
                      class="rounded-full border border-border bg-muted/50 px-2 py-0.5 text-[11px] leading-tight text-muted-foreground"
                    >
                      {{ tTheme(traitKey) }}
                    </span>
                  </span>
                </span>
                <span
                  v-if="stylePack === card.id"
                  class="absolute end-2 top-2 flex size-5 items-center justify-center rounded-full bg-primary text-primary-foreground shadow-sm"
                >
                  <Check class="size-3" aria-hidden="true" />
                  <span class="sr-only">{{ tTheme('themeStudio.packs.activeBadge') }}</span>
                </span>
              </RadioGroupItem>
            </RadioGroupRoot>
          </div>
        </CardContent>
      </Card>

      <Card>
        <CardHeader>
          <div class="flex flex-wrap items-start justify-between gap-3">
            <div class="grid min-w-0 gap-1">
              <CardTitle as="h2" class="text-lg">
                {{ tTheme('themeStudio.preview.title') }}
              </CardTitle>
              <CardDescription>{{ tTheme('themeStudio.preview.description') }}</CardDescription>
            </div>
            <Badge variant="outline" class="kit-badge">{{ previewSummary }}</Badge>
          </div>
        </CardHeader>
        <CardContent>
          <div class="kit-surface-bordered overflow-hidden rounded-xl border border-border bg-background">
            <div class="grid md:grid-cols-[11.5rem_minmax(0,1fr)]">
              <div
                class="kit-sidebar-preview flex flex-col gap-2 border-b border-sidebar-border bg-sidebar p-3 text-sidebar-foreground md:border-b-0 md:border-e"
              >
                <span
                  class="inline-flex w-fit max-w-full items-center gap-2 rounded-md bg-primary px-2 py-1 text-xs font-semibold text-primary-foreground"
                >
                  <Sparkles class="size-3.5 shrink-0" aria-hidden="true" />
                  <span class="min-w-0 truncate">
                    {{ tTheme('themeStudio.preview.workspace') }}
                  </span>
                </span>
                <div class="grid gap-1">
                  <div
                    class="flex items-center gap-2 rounded-md bg-sidebar-accent px-2 py-1.5 text-sm font-medium text-sidebar-accent-foreground"
                  >
                    <LayoutDashboard class="size-4 shrink-0 text-primary" aria-hidden="true" />
                    <span class="min-w-0 truncate">
                      {{ tTheme('themeStudio.preview.navDashboard') }}
                    </span>
                  </div>
                  <div
                    class="flex items-center gap-2 rounded-md px-2 py-1.5 text-sm font-medium text-muted-foreground"
                  >
                    <BarChart3 class="size-4 shrink-0" aria-hidden="true" />
                    <span class="min-w-0 truncate">
                      {{ tTheme('themeStudio.preview.navAnalytics') }}
                    </span>
                  </div>
                  <div
                    class="flex items-center gap-2 rounded-md px-2 py-1.5 text-sm font-medium text-muted-foreground"
                  >
                    <SettingsIcon class="size-4 shrink-0" aria-hidden="true" />
                    <span class="min-w-0 truncate">
                      {{ tTheme('themeStudio.preview.navSettings') }}
                    </span>
                  </div>
                </div>
              </div>
              <div class="kit-density-stack grid min-w-0 gap-4 p-4">
                <div class="flex flex-wrap items-center justify-between gap-2">
                  <h3 class="min-w-0 text-lg font-semibold text-foreground">
                    {{ tTheme('themeStudio.preview.workspace') }}
                  </h3>
                  <Badge variant="success" class="kit-badge">
                    {{ tTheme('themeStudio.preview.statusActive') }}
                  </Badge>
                </div>
                <Card class="min-w-0">
                  <CardHeader class="flex flex-row flex-wrap items-start justify-between gap-2">
                    <div class="grid min-w-0 gap-1">
                      <CardDescription>{{ tTheme('themeStudio.preview.kpiLabel') }}</CardDescription>
                      <CardTitle as="p" class="text-2xl tabular-nums">
                        {{ tTheme('themeStudio.preview.kpiValue') }}
                      </CardTitle>
                    </div>
                    <span
                      class="inline-flex items-center gap-1 rounded-full bg-success/15 px-2 py-1 text-xs font-semibold tabular-nums text-success"
                    >
                      <TrendingUp class="size-3.5 shrink-0" aria-hidden="true" />
                      {{ tTheme('themeStudio.preview.kpiDelta') }}
                    </span>
                  </CardHeader>
                </Card>
                <div class="grid min-w-0 gap-2">
                  <label
                    for="theme-preview-workspace"
                    class="text-sm font-medium leading-none text-foreground"
                  >
                    {{ tTheme('themeStudio.preview.inputLabel') }}
                  </label>
                  <Input
                    id="theme-preview-workspace"
                    v-model="previewWorkspace"
                    :placeholder="tTheme('themeStudio.preview.inputPlaceholder')"
                  />
                </div>
                <div class="flex flex-wrap gap-2">
                  <Button type="button" @click="fillPreviewSample">
                    <Plus class="size-4 shrink-0" aria-hidden="true" />
                    {{ tTheme('themeStudio.preview.primaryAction') }}
                  </Button>
                  <Button type="button" variant="outline" @click="clearPreviewSample">
                    <RotateCcw class="size-4 shrink-0" aria-hidden="true" />
                    {{ tTheme('themeStudio.preview.secondaryAction') }}
                  </Button>
                </div>
              </div>
            </div>
          </div>
        </CardContent>
      </Card>

      <Card>
        <CardHeader>
          <CardTitle as="h2" class="text-lg">{{ tTheme('themeStudio.controls.title') }}</CardTitle>
          <CardDescription>{{ tTheme('themeStudio.controls.description') }}</CardDescription>
        </CardHeader>
        <CardContent class="grid gap-6">
          <div
            v-if="themeErrorMessages.length > 0"
            class="grid gap-1 text-sm font-medium text-destructive"
            role="alert"
          >
            <p v-for="message in themeErrorMessages" :key="message">{{ message }}</p>
          </div>

          <div class="grid gap-2">
            <p class="text-sm font-medium text-foreground">{{ t('theme.preset.modeLabel') }}</p>
            <RadioGroupRoot
              :model-value="theme"
              :aria-label="t('theme.preset.modeLabel')"
              class="flex flex-wrap gap-2"
              @update:model-value="onModeChange"
            >
              <RadioGroupItem
                v-for="option in modeOptions"
                :key="option.value"
                :value="option.value"
                :class="optionClass(theme === option.value)"
              >
                <component :is="option.icon" class="size-4 shrink-0" aria-hidden="true" />
                <span>{{ modeLabel(option.value) }}</span>
                <Check
                  v-if="theme === option.value"
                  class="size-3.5 shrink-0"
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
          </div>

          <div class="grid gap-2">
            <p class="text-sm font-medium text-foreground">
              {{ tTheme('themeStudio.controls.paletteLabel') }}
            </p>
            <RadioGroupRoot
              :model-value="preset"
              :aria-label="tTheme('themeStudio.controls.paletteLabel')"
              class="flex flex-wrap gap-2"
              @update:model-value="onPresetChange"
            >
              <RadioGroupItem
                v-for="entry in presets"
                :key="entry.id"
                :value="entry.id"
                :aria-label="t(entry.labelKey)"
                :title="t(entry.descriptionKey)"
                :class="optionClass(preset === entry.id)"
              >
                <span class="flex shrink-0 items-center gap-1" aria-hidden="true">
                  <span
                    class="size-3.5 rounded-full border border-border"
                    :style="{ backgroundColor: swatchesFor(entry).primary }"
                  />
                  <span
                    class="size-3.5 rounded-full border border-border"
                    :style="{ backgroundColor: swatchesFor(entry).sidebar }"
                  />
                </span>
                <span>{{ t(entry.labelKey) }}</span>
                <Check v-if="preset === entry.id" class="size-3.5 shrink-0" aria-hidden="true" />
              </RadioGroupItem>
            </RadioGroupRoot>
          </div>

          <div class="grid gap-2">
            <p class="text-sm font-medium text-foreground">
              {{ tTheme('themeStudio.controls.radiusLabel') }}
            </p>
            <RadioGroupRoot
              :model-value="radius"
              :aria-label="tTheme('themeStudio.controls.radiusLabel')"
              class="flex flex-wrap gap-2"
              @update:model-value="onRadiusChange"
            >
              <RadioGroupItem
                v-for="option in radiusOptions"
                :key="option.value"
                :value="option.value"
                :title="tTheme(option.descriptionKey)"
                :class="optionClass(radius === option.value)"
              >
                <span
                  class="size-4 shrink-0 border border-border"
                  :style="{ borderRadius: RADIUS_PX[option.value] }"
                  aria-hidden="true"
                />
                <span>{{ tTheme(option.labelKey) }}</span>
                <Check v-if="radius === option.value" class="size-3.5 shrink-0" aria-hidden="true" />
              </RadioGroupItem>
            </RadioGroupRoot>
          </div>

          <div class="grid gap-2">
            <p class="text-sm font-medium text-foreground">
              {{ tTheme('themeStudio.controls.shadowLabel') }}
            </p>
            <RadioGroupRoot
              :model-value="shadow"
              :aria-label="tTheme('themeStudio.controls.shadowLabel')"
              class="flex flex-wrap gap-2"
              @update:model-value="onShadowChange"
            >
              <RadioGroupItem
                v-for="option in shadowOptions"
                :key="option.value"
                :value="option.value"
                :title="tTheme(option.descriptionKey)"
                :class="optionClass(shadow === option.value)"
              >
                <span
                  class="size-4 shrink-0 rounded-sm border border-border bg-card"
                  :style="{
                    boxShadow: shadowFor(
                      option.value,
                      'var(--foreground)',
                      resolvedTheme === 'dark',
                    ),
                  }"
                  aria-hidden="true"
                />
                <span>{{ tTheme(option.labelKey) }}</span>
                <Check v-if="shadow === option.value" class="size-3.5 shrink-0" aria-hidden="true" />
              </RadioGroupItem>
            </RadioGroupRoot>
          </div>

          <div class="grid gap-2">
            <p class="text-sm font-medium text-foreground">
              {{ tTheme('themeStudio.controls.borderLabel') }}
            </p>
            <RadioGroupRoot
              :model-value="border"
              :aria-label="tTheme('themeStudio.controls.borderLabel')"
              class="flex flex-wrap gap-2"
              @update:model-value="onBorderChange"
            >
              <RadioGroupItem
                v-for="option in borderOptions"
                :key="option.value"
                :value="option.value"
                :title="tTheme(option.descriptionKey)"
                :class="optionClass(border === option.value)"
              >
                <span
                  class="size-4 shrink-0 rounded-sm"
                  :style="{ border: borderSwatch(option.value) }"
                  aria-hidden="true"
                />
                <span>{{ tTheme(option.labelKey) }}</span>
                <Check v-if="border === option.value" class="size-3.5 shrink-0" aria-hidden="true" />
              </RadioGroupItem>
            </RadioGroupRoot>
          </div>

          <div class="grid gap-2">
            <p class="text-sm font-medium text-foreground">
              {{ tTheme('themeStudio.controls.fontLabel') }}
            </p>
            <RadioGroupRoot
              :model-value="font"
              :aria-label="tTheme('themeStudio.controls.fontLabel')"
              class="flex flex-wrap gap-2"
              @update:model-value="onFontChange"
            >
              <RadioGroupItem
                v-for="option in fontOptions"
                :key="option.value"
                :value="option.value"
                :title="tTheme(option.descriptionKey)"
                :class="optionClass(font === option.value)"
              >
                <span
                  class="shrink-0 text-sm leading-none"
                  :style="{
                    fontFamily: FONT_TOKENS[option.value].family,
                    fontWeight: FONT_TOKENS[option.value].weight,
                  }"
                  aria-hidden="true"
                >
                  Aa
                </span>
                <span>{{ tTheme(option.labelKey) }}</span>
                <Check v-if="font === option.value" class="size-3.5 shrink-0" aria-hidden="true" />
              </RadioGroupItem>
            </RadioGroupRoot>
          </div>

          <div class="grid gap-2">
            <p class="text-sm font-medium text-foreground">
              {{ tTheme('themeStudio.controls.densityLabel') }}
            </p>
            <RadioGroupRoot
              :model-value="density"
              :aria-label="tTheme('themeStudio.controls.densityLabel')"
              class="flex flex-wrap gap-2"
              @update:model-value="onDensityChange"
            >
              <RadioGroupItem
                v-for="option in densityOptions"
                :key="option.value"
                :value="option.value"
                :title="tTheme(option.descriptionKey)"
                :class="optionClass(density === option.value)"
              >
                <span class="flex w-4 shrink-0 flex-col" aria-hidden="true">
                  <span
                    v-for="(barHeight, index) in DENSITY_BARS[option.value]"
                    :key="index"
                    class="block w-full rounded-full bg-current"
                    :style="{ height: barHeight, marginBottom: index === 2 ? '0' : '2px' }"
                  />
                </span>
                <span>{{ tTheme(option.labelKey) }}</span>
                <Check
                  v-if="density === option.value"
                  class="size-3.5 shrink-0"
                  aria-hidden="true"
                />
              </RadioGroupItem>
            </RadioGroupRoot>
          </div>

          <div class="grid gap-2">
            <p class="text-sm font-medium text-foreground">
              {{ tTheme('themeStudio.controls.sidebarLabel') }}
            </p>
            <RadioGroupRoot
              :model-value="sidebar"
              :aria-label="tTheme('themeStudio.controls.sidebarLabel')"
              class="flex flex-wrap gap-2"
              @update:model-value="onSidebarChange"
            >
              <RadioGroupItem
                v-for="option in sidebarOptions"
                :key="option.value"
                :value="option.value"
                :title="tTheme(option.descriptionKey)"
                :class="optionClass(sidebar === option.value)"
              >
                <span
                  class="flex h-4 w-5 shrink-0 overflow-hidden rounded-sm border border-border"
                  aria-hidden="true"
                >
                  <span
                    class="block h-full w-1.5"
                    :style="{ backgroundColor: sidebarSwatch(option.value) }"
                  />
                  <span class="block h-full flex-1 bg-background" />
                </span>
                <span>{{ tTheme(option.labelKey) }}</span>
                <Check
                  v-if="sidebar === option.value"
                  class="size-3.5 shrink-0"
                  aria-hidden="true"
                />
              </RadioGroupItem>
            </RadioGroupRoot>
          </div>

          <div class="grid gap-2">
            <p class="text-sm font-medium text-foreground">
              {{ tTheme('themeStudio.controls.iconStrokeLabel') }}
            </p>
            <RadioGroupRoot
              :model-value="iconStroke"
              :aria-label="tTheme('themeStudio.controls.iconStrokeLabel')"
              class="flex flex-wrap gap-2"
              @update:model-value="onIconStrokeChange"
            >
              <RadioGroupItem
                v-for="option in iconStrokeOptions"
                :key="option.value"
                :value="option.value"
                :title="tTheme(option.descriptionKey)"
                :class="optionClass(iconStroke === option.value)"
              >
                <Sparkles
                  class="size-4 shrink-0"
                  :stroke-width="ICON_STROKE_PX[option.value]"
                  :style="{ strokeWidth: String(ICON_STROKE_PX[option.value]) }"
                  aria-hidden="true"
                />
                <span>{{ tTheme(option.labelKey) }}</span>
                <Check
                  v-if="iconStroke === option.value"
                  class="size-3.5 shrink-0"
                  aria-hidden="true"
                />
              </RadioGroupItem>
            </RadioGroupRoot>
          </div>
        </CardContent>
        <CardFooter class="flex flex-wrap items-center justify-between gap-3">
          <Button
            type="button"
            variant="outline"
            :disabled="isDefaultStyle"
            @click="resetThemeDefaults"
          >
            <RotateCcw class="size-4 shrink-0" aria-hidden="true" />
            {{ tTheme('themeStudio.packs.reset') }}
          </Button>
          <Button type="button" :disabled="form.processing" @click="save">
            <Loader2 v-if="form.processing" class="size-4 animate-spin" aria-hidden="true" />
            {{ tTheme('themeStudio.saveThemeButton') }}
          </Button>
        </CardFooter>
      </Card>

      <form class="grid gap-6" novalidate @submit.prevent="save">
        <Card>
          <CardHeader>
            <CardTitle as="h2" class="text-lg">{{
              t('settings.appearance.localeSection')
            }}</CardTitle>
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
                :aria-describedby="form.errors.locale ? 'appearance-locale-error' : undefined"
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
                :aria-describedby="form.errors.timezone ? 'appearance-timezone-error' : undefined"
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
              <Loader2 v-if="form.processing" class="size-4 animate-spin" aria-hidden="true" />
              {{ t('common.save') }}
            </Button>
          </CardFooter>
        </Card>
      </form>

      <Card>
        <CardHeader>
          <CardTitle as="h2" class="text-lg">{{
            t('settings.appearance.previewTitle')
          }}</CardTitle>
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
