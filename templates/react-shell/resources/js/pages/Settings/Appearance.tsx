import { useEffect, useState } from 'react';
import { Head, useForm } from '@inertiajs/react';
import * as RadioGroupPrimitive from '@radix-ui/react-radio-group';
import type { LucideIcon } from 'lucide-react';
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
} from 'lucide-react';
import {
  Alert,
  AlertDescription,
  AlertTitle,
  Badge,
  Button,
  Card,
  CardContent,
  CardDescription,
  CardFooter,
  CardHeader,
  CardTitle,
  Input,
  Label,
} from '@/components/ui';
import { useI18n } from '@/hooks/useI18n';
import { useShell } from '@/hooks/useShell';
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
} from '@/hooks/useTheme';
import {
  formatDate as formatDateWithLocale,
  formatMoney as formatMoneyWithLocale,
  formatNumber as formatNumberWithLocale,
} from '@/lib/i18n';
import { useThemeI18n } from '@/lib/i18n-theme';
import { cn } from '@/lib/utils';
import SettingsLayout from '@/layouts/SettingsLayout';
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
  ThemeStyle,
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

interface AppearanceFormData {
  theme: ThemePreference;
  themePreset: ThemePreset;
  themeStyle: ThemeStyle | null;
  themeRadius: ThemeRadius;
  themeShadow: ThemeShadow;
  themeBorder: ThemeBorder;
  themeFont: ThemeFont;
  themeDensity: ThemeDensity;
  themeSidebar: ThemeSidebar;
  themeIconStroke: ThemeIconStroke;
  locale: string;
  timezone: string;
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

const MODE_OPTIONS: readonly { value: ThemePreference; icon: LucideIcon }[] = [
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

const RADIUS_OPTIONS = axisOptions<ThemeRadius>('themeStudio.radius', [
  'sharp',
  'compact',
  'default',
  'soft',
  'pill',
]);
const SHADOW_OPTIONS = axisOptions<ThemeShadow>('themeStudio.shadow', [
  'flat',
  'subtle',
  'elevated',
  'brutal',
]);
const BORDER_OPTIONS = axisOptions<ThemeBorder>('themeStudio.border', [
  'subtle',
  'crisp',
  'strong',
]);
const FONT_OPTIONS = axisOptions<ThemeFont>('themeStudio.font', [
  'instrument',
  'editorial',
  'system',
  'mono',
]);
const DENSITY_OPTIONS = axisOptions<ThemeDensity>('themeStudio.density', [
  'compact',
  'comfortable',
  'spacious',
]);
const SIDEBAR_OPTIONS = axisOptions<ThemeSidebar>('themeStudio.sidebar', [
  'tinted',
  'canvas',
  'inverted',
]);
const ICON_STROKE_OPTIONS = axisOptions<ThemeIconStroke>('themeStudio.iconStroke', [
  'thin',
  'regular',
  'bold',
]);

const THEME_ERROR_FIELDS = [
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

const PREVIEW_DATE = '2026-12-19T14:30:00Z';
const PREVIEW_NUMBER = 1234567.89;
const PREVIEW_MONEY: Money = { minorUnits: 123456, currency: 'BRL' };

const OPTION_BASE_CLASS =
  'inline-flex min-h-10 items-center gap-2 rounded-md border px-2.5 py-2 text-start text-sm font-medium transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background';

const SELECT_CLASS =
  'flex min-h-10 w-full rounded-md border border-input bg-background px-3 py-2 text-base text-foreground shadow-sm transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background disabled:cursor-not-allowed disabled:opacity-50 aria-[invalid=true]:border-destructive md:text-sm';

function optionClass(active: boolean): string {
  return cn(
    OPTION_BASE_CLASS,
    active
      ? 'border-primary bg-primary/10 text-foreground'
      : 'border-input bg-background text-foreground hover:bg-accent hover:text-accent-foreground',
  );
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

export default function Appearance(props: AppearanceSettingsPageProps) {
  const { shell } = useShell();
  const { t, locale, formatDate, formatNumber, formatMoney } = useI18n();
  const { tTheme } = useThemeI18n();

  useEffect(() => {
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
  }, [
    props.currentTheme,
    props.currentThemePreset,
    props.currentThemeStyle,
    props.currentThemeRadius,
    props.currentThemeShadow,
    props.currentThemeBorder,
    props.currentThemeFont,
    props.currentThemeDensity,
    props.currentThemeSidebar,
    props.currentThemeIconStroke,
  ]);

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

  // Backend strings are already localized; only the English source string needs
  // mapping. Anything else (e.g. pt-BR) passes through untouched.
  const statusMessage =
    props.status?.trim().toLowerCase() === 'appearance preferences updated.'
      ? t('settings.appearance.updated')
      : props.status;

  const initialLocale = props.availableLocales.includes(shell.locale.locale)
    ? shell.locale.locale
    : (props.availableLocales[0] ?? shell.locale.locale);
  const initialTimezone = props.availableTimezones.includes(shell.locale.timezone)
    ? shell.locale.timezone
    : (props.availableTimezones[0] ?? shell.locale.timezone);

  const form = useForm<AppearanceFormData>({
    theme,
    themePreset: isThemePreset(preset) ? preset : 'default',
    themeStyle: stylePack,
    themeRadius: radius,
    themeShadow: shadow,
    themeBorder: border,
    themeFont: font,
    themeDensity: density,
    themeSidebar: sidebar,
    themeIconStroke: iconStroke,
    locale: initialLocale,
    timezone: initialTimezone,
  });

  useEffect(() => {
    const nextPreset: ThemePreset = isThemePreset(preset) ? preset : 'default';
    form.setData((previous: AppearanceFormData) => {
      if (
        previous.theme === theme &&
        previous.themePreset === nextPreset &&
        previous.themeStyle === stylePack &&
        previous.themeRadius === radius &&
        previous.themeShadow === shadow &&
        previous.themeBorder === border &&
        previous.themeFont === font &&
        previous.themeDensity === density &&
        previous.themeSidebar === sidebar &&
        previous.themeIconStroke === iconStroke
      ) {
        return previous;
      }
      return {
        ...previous,
        theme,
        themePreset: nextPreset,
        themeStyle: stylePack,
        themeRadius: radius,
        themeShadow: shadow,
        themeBorder: border,
        themeFont: font,
        themeDensity: density,
        themeSidebar: sidebar,
        themeIconStroke: iconStroke,
      };
    });
  }, [theme, preset, stylePack, radius, shadow, border, font, density, sidebar, iconStroke]);

  const [previewWorkspace, setPreviewWorkspace] = useState<string>('');

  const resolvedThemeLabel =
    resolvedTheme === 'dark' ? t('common.theme.dark') : t('common.theme.light');

  const activePack =
    stylePack === null ? undefined : stylePacks.find((entry) => entry.id === stylePack);
  const activePackLabel = activePack
    ? tTheme(activePack.nameKey)
    : tTheme('themeStudio.packs.customBadge');

  const previewSummary = tTheme('themeStudio.preview.activeSummary', {
    pack: activePackLabel,
    mode: resolvedThemeLabel,
  });

  const errorMap = form.errors as Record<string, string | undefined>;
  const themeErrorMessages: string[] = [];
  for (const field of THEME_ERROR_FIELDS) {
    const message = errorMap[field];
    if (typeof message === 'string' && message !== '') {
      themeErrorMessages.push(message);
    }
  }

  function modeLabel(value: ThemePreference): string {
    return t(`common.theme.${value}`);
  }

  function swatchesFor(entry: ThemePresetMeta) {
    return resolvedTheme === 'dark' ? entry.dark : entry.light;
  }

  function presetMetaFor(id: ThemePreset): ThemePresetMeta {
    return presets.find((entry) => entry.id === id) ?? activePresetMeta;
  }

  function borderSwatch(axis: ThemeBorder): string {
    if (axis === 'strong') {
      return '2px solid var(--foreground)';
    }
    if (axis === 'crisp') {
      return `1px solid ${resolvedTheme === 'dark' ? CRISP_BORDER_DARK : CRISP_BORDER_LIGHT}`;
    }
    return '1px solid var(--border)';
  }

  function sidebarSwatch(axis: ThemeSidebar): string {
    if (axis === 'inverted') {
      return invertedSidebarSwatchFor(preset);
    }
    return axis === 'canvas' ? 'var(--background)' : 'var(--sidebar-accent)';
  }

  function packChrome(pack: ThemeStylePackMeta): PackChrome {
    const sw = swatchesFor(presetMetaFor(pack.axes.preset));
    const inverted = pack.invertedSidebar;
    const dark = resolvedTheme === 'dark';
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

  const packCards: PackCard[] = stylePacks.map((pack) => ({
    id: pack.id,
    nameKey: pack.nameKey,
    descriptionKey: pack.descriptionKey,
    traitsKeys: pack.traitsKeys,
    chrome: packChrome(pack),
  }));

  function onModeChange(value: string): void {
    if (value === 'light' || value === 'dark' || value === 'system') {
      setTheme(value);
    }
  }

  function onStylePackChange(value: string): void {
    if (isThemeStyle(value)) {
      applyStylePack(value);
    }
  }

  function onPresetChange(value: string): void {
    if (isThemePreset(value)) {
      setPreset(value);
    }
  }

  function onRadiusChange(value: string): void {
    if (isThemeRadius(value)) {
      setRadius(value);
    }
  }

  function onShadowChange(value: string): void {
    if (isThemeShadow(value)) {
      setShadow(value);
    }
  }

  function onBorderChange(value: string): void {
    if (isThemeBorder(value)) {
      setBorder(value);
    }
  }

  function onFontChange(value: string): void {
    if (isThemeFont(value)) {
      setFont(value);
    }
  }

  function onDensityChange(value: string): void {
    if (isThemeDensity(value)) {
      setDensity(value);
    }
  }

  function onSidebarChange(value: string): void {
    if (isThemeSidebar(value)) {
      setSidebar(value);
    }
  }

  function onIconStrokeChange(value: string): void {
    if (isThemeIconStroke(value)) {
      setIconStroke(value);
    }
  }

  function fillPreviewSample(): void {
    setPreviewWorkspace(tTheme('themeStudio.preview.workspace'));
  }

  function clearPreviewSample(): void {
    setPreviewWorkspace('');
  }

  const localeOptions = [...props.availableLocales];
  if (form.data.locale !== '' && !localeOptions.includes(form.data.locale)) {
    localeOptions.push(form.data.locale);
  }
  const timezoneOptions = [...props.availableTimezones];
  if (form.data.timezone !== '' && !timezoneOptions.includes(form.data.timezone)) {
    timezoneOptions.push(form.data.timezone);
  }

  const previewLocale: LocaleDto = {
    locale: form.data.locale === '' ? locale.locale : form.data.locale,
    fallbackLocale: locale.fallbackLocale,
    timezone: form.data.timezone === '' ? locale.timezone : form.data.timezone,
    availableLocales: props.availableLocales,
  };
  const usingSavedFormatting =
    form.data.locale === locale.locale && form.data.timezone === locale.timezone;
  const previewDateOptions: Intl.DateTimeFormatOptions = {
    dateStyle: 'medium',
    timeStyle: 'short',
    timeZone: previewLocale.timezone,
  };
  const previewDate = usingSavedFormatting
    ? formatDate(PREVIEW_DATE, previewDateOptions)
    : formatDateWithLocale(PREVIEW_DATE, previewLocale, previewDateOptions);
  const previewNumber = usingSavedFormatting
    ? formatNumber(PREVIEW_NUMBER)
    : formatNumberWithLocale(PREVIEW_NUMBER, previewLocale);
  const previewMoney = usingSavedFormatting
    ? formatMoney(PREVIEW_MONEY)
    : formatMoneyWithLocale(PREVIEW_MONEY, previewLocale);

  function save(): void {
    // `@inertiajs/react`'s `setData` is async; transform immediately before posting
    // so every live axis and explicit `themeStyle: ThemeStyle | null` are sent.
    form.transform((data) => ({
      ...data,
      theme,
      themePreset: preset,
      themeStyle: stylePack,
      themeRadius: radius,
      themeShadow: shadow,
      themeBorder: border,
      themeFont: font,
      themeDensity: density,
      themeSidebar: sidebar,
      themeIconStroke: iconStroke,
    }));
    form.post('/settings/appearance', { preserveScroll: true });
  }

  const ResolvedThemeIcon = resolvedTheme === 'dark' ? Moon : Sun;

  return (
    <SettingsLayout>
      <Head title={t('settings.appearance.title')} />
      <div className="grid gap-6">
        <header className="grid gap-1">
          <h1 className="text-2xl font-semibold tracking-tight text-foreground">
            {t('settings.appearance.title')}
          </h1>
          <p className="text-sm text-muted-foreground">{t('settings.appearance.description')}</p>
        </header>

        {statusMessage ? (
          <Alert variant="success" role="status" aria-live="polite">
            <CircleCheck className="mt-0.5 size-5 shrink-0 text-success" aria-hidden="true" />
            <div className="grid gap-1">
              <AlertTitle>{t('flash.success')}</AlertTitle>
              <AlertDescription className="text-foreground/90">{statusMessage}</AlertDescription>
            </div>
          </Alert>
        ) : null}

        <Card>
          <CardHeader>
            <div className="flex flex-wrap items-start justify-between gap-3">
              <div className="grid min-w-0 gap-1">
                <CardTitle as="h2" className="text-lg">
                  {tTheme('themeStudio.packs.title')}
                </CardTitle>
                <CardDescription>{tTheme('themeStudio.packs.description')}</CardDescription>
              </div>
              <div className="flex flex-wrap items-center gap-2">
                <Badge variant="secondary" className="kit-badge">
                  {activePackLabel}
                </Badge>
                <Button
                  type="button"
                  variant="outline"
                  size="sm"
                  className="min-h-10"
                  disabled={isDefaultStyle}
                  onClick={resetThemeDefaults}
                >
                  <RotateCcw className="size-4 shrink-0" aria-hidden="true" />
                  {tTheme('themeStudio.packs.reset')}
                </Button>
              </div>
            </div>
          </CardHeader>
          <CardContent>
            <div className="style-pack-container">
              <RadioGroupPrimitive.Root
                value={stylePack ?? ''}
                aria-label={tTheme('themeStudio.packs.title')}
                className="style-pack-grid"
                onValueChange={onStylePackChange}
              >
                {packCards.map((card) => (
                  <RadioGroupPrimitive.Item
                    key={card.id}
                    value={card.id}
                    aria-label={tTheme(card.nameKey)}
                    className={cn(
                      'group relative flex min-h-10 flex-col overflow-hidden rounded-xl border text-start transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background',
                      stylePack === card.id
                        ? 'border-primary ring-1 ring-primary'
                        : 'border-border hover:border-input',
                    )}
                  >
                    <span
                      className="block"
                      style={{ backgroundColor: card.chrome.surface, padding: card.chrome.framePad }}
                      aria-hidden="true"
                    >
                      <span
                        className="flex overflow-hidden"
                        style={{
                          borderRadius: card.chrome.radius,
                          border: card.chrome.frameBorder,
                          backgroundColor: card.chrome.surface,
                        }}
                      >
                        <span
                          className="flex shrink-0 flex-col"
                          style={{
                            width: '32%',
                            backgroundColor: card.chrome.sidebarBackground,
                            borderInlineEnd: `1px solid ${card.chrome.sidebarBorder}`,
                            padding: card.chrome.pad,
                            gap: card.chrome.gap,
                          }}
                        >
                          <span
                            className="block"
                            style={{
                              height: '5px',
                              width: '74%',
                              borderRadius: '3px',
                              backgroundColor: card.chrome.primary,
                            }}
                          />
                          <span
                            className="block"
                            style={{
                              height: '5px',
                              width: '92%',
                              borderRadius: '3px',
                              backgroundColor: card.chrome.sidebarAccent,
                            }}
                          />
                          <span
                            className="block"
                            style={{
                              height: '4px',
                              width: '62%',
                              borderRadius: '3px',
                              backgroundColor: card.chrome.mutedForeground,
                              opacity: 0.55,
                            }}
                          />
                          <span
                            className="block"
                            style={{
                              height: '4px',
                              width: '78%',
                              borderRadius: '3px',
                              backgroundColor: card.chrome.mutedForeground,
                              opacity: 0.35,
                            }}
                          />
                        </span>
                        <span
                          className="flex min-w-0 flex-1 flex-col"
                          style={{ padding: card.chrome.pad, gap: card.chrome.gap }}
                        >
                          <span className="flex items-center justify-between gap-1">
                            <span
                              className="block"
                              style={{
                                height: '4px',
                                width: '42%',
                                borderRadius: '3px',
                                backgroundColor: card.chrome.foreground,
                                opacity: 0.6,
                              }}
                            />
                            <span className="flex items-center gap-1">
                              <span
                                style={{
                                  fontFamily: card.chrome.fontFamily,
                                  fontWeight: card.chrome.fontWeight,
                                  fontSize: '10px',
                                  lineHeight: '1',
                                  color: card.chrome.foreground,
                                }}
                              >
                                Aa
                              </span>
                              <Sparkles
                                size={12}
                                strokeWidth={card.chrome.iconStroke}
                                style={{
                                  strokeWidth: String(card.chrome.iconStroke),
                                  color: card.chrome.primary,
                                }}
                              />
                            </span>
                          </span>
                          <span
                            className="flex min-h-[44px] min-w-0 flex-col"
                            style={{
                              backgroundColor: card.chrome.cardBackground,
                              border: card.chrome.cardBorder,
                              boxShadow: card.chrome.cardShadow,
                              borderRadius: card.chrome.radius,
                              padding: card.chrome.pad,
                              gap: card.chrome.gap,
                            }}
                          >
                            <span
                              className="block"
                              style={{
                                height: '3px',
                                width: '52%',
                                borderRadius: '2px',
                                backgroundColor: card.chrome.mutedForeground,
                              }}
                            />
                            <span
                              className="block"
                              style={{
                                height: '8px',
                                width: '66%',
                                borderRadius: '2px',
                                backgroundColor: card.chrome.foreground,
                                opacity: 0.8,
                              }}
                            />
                            <span className="mt-auto flex items-center gap-1">
                              <span
                                className="block"
                                style={{
                                  height: '9px',
                                  width: '34px',
                                  borderRadius: card.chrome.radius,
                                  backgroundColor: card.chrome.primary,
                                }}
                              />
                              <span
                                className="block"
                                style={{
                                  height: '9px',
                                  width: '22px',
                                  borderRadius: card.chrome.radius,
                                  border: card.chrome.cardBorder,
                                  backgroundColor: 'transparent',
                                }}
                              />
                            </span>
                          </span>
                        </span>
                      </span>
                    </span>
                    <span className="flex min-w-0 flex-col gap-1 border-t border-border p-2.5">
                      <span
                        className="min-w-0 text-sm leading-tight text-foreground"
                        style={{
                          fontFamily: card.chrome.fontFamily,
                          fontWeight: card.chrome.fontWeight,
                        }}
                      >
                        {tTheme(card.nameKey)}
                      </span>
                      <span className="min-w-0 text-xs leading-snug text-muted-foreground">
                        {tTheme(card.descriptionKey)}
                      </span>
                      <span className="mt-1 flex flex-wrap gap-1">
                        {card.traitsKeys.map((traitKey) => (
                          <span
                            key={traitKey}
                            className="rounded-full border border-border bg-muted/50 px-2 py-0.5 text-[11px] leading-tight text-muted-foreground"
                          >
                            {tTheme(traitKey)}
                          </span>
                        ))}
                      </span>
                    </span>
                    {stylePack === card.id ? (
                      <span className="absolute end-2 top-2 flex size-5 items-center justify-center rounded-full bg-primary text-primary-foreground shadow-sm">
                        <Check className="size-3" aria-hidden="true" />
                        <span className="sr-only">{tTheme('themeStudio.packs.activeBadge')}</span>
                      </span>
                    ) : null}
                  </RadioGroupPrimitive.Item>
                ))}
              </RadioGroupPrimitive.Root>
            </div>
          </CardContent>
        </Card>

        <Card>
          <CardHeader>
            <div className="flex flex-wrap items-start justify-between gap-3">
              <div className="grid min-w-0 gap-1">
                <CardTitle as="h2" className="text-lg">
                  {tTheme('themeStudio.preview.title')}
                </CardTitle>
                <CardDescription>{tTheme('themeStudio.preview.description')}</CardDescription>
              </div>
              <Badge variant="outline" className="kit-badge">
                {previewSummary}
              </Badge>
            </div>
          </CardHeader>
          <CardContent>
            <div className="kit-surface-bordered overflow-hidden rounded-xl border border-border bg-background">
              <div className="grid md:grid-cols-[11.5rem_minmax(0,1fr)]">
                <div className="kit-sidebar-preview flex flex-col gap-2 border-b border-sidebar-border bg-sidebar p-3 text-sidebar-foreground md:border-b-0 md:border-e">
                  <span className="inline-flex w-fit max-w-full items-center gap-2 rounded-md bg-primary px-2 py-1 text-xs font-semibold text-primary-foreground">
                    <Sparkles className="size-3.5 shrink-0" aria-hidden="true" />
                    <span className="min-w-0 truncate">
                      {tTheme('themeStudio.preview.workspace')}
                    </span>
                  </span>
                  <div className="grid gap-1">
                    <div className="flex items-center gap-2 rounded-md bg-sidebar-accent px-2 py-1.5 text-sm font-medium text-sidebar-accent-foreground">
                      <LayoutDashboard className="size-4 shrink-0 text-primary" aria-hidden="true" />
                      <span className="min-w-0 truncate">
                        {tTheme('themeStudio.preview.navDashboard')}
                      </span>
                    </div>
                    <div className="flex items-center gap-2 rounded-md px-2 py-1.5 text-sm font-medium text-muted-foreground">
                      <BarChart3 className="size-4 shrink-0" aria-hidden="true" />
                      <span className="min-w-0 truncate">
                        {tTheme('themeStudio.preview.navAnalytics')}
                      </span>
                    </div>
                    <div className="flex items-center gap-2 rounded-md px-2 py-1.5 text-sm font-medium text-muted-foreground">
                      <SettingsIcon className="size-4 shrink-0" aria-hidden="true" />
                      <span className="min-w-0 truncate">
                        {tTheme('themeStudio.preview.navSettings')}
                      </span>
                    </div>
                  </div>
                </div>
                <div className="kit-density-stack grid min-w-0 gap-4 p-4">
                  <div className="flex flex-wrap items-center justify-between gap-2">
                    <h3 className="min-w-0 text-lg font-semibold text-foreground">
                      {tTheme('themeStudio.preview.workspace')}
                    </h3>
                    <Badge variant="success" className="kit-badge">
                      {tTheme('themeStudio.preview.statusActive')}
                    </Badge>
                  </div>
                  <Card className="min-w-0">
                    <CardHeader className="flex flex-row flex-wrap items-start justify-between gap-2">
                      <div className="grid min-w-0 gap-1">
                        <CardDescription>{tTheme('themeStudio.preview.kpiLabel')}</CardDescription>
                        <CardTitle as="p" className="text-2xl tabular-nums">
                          {tTheme('themeStudio.preview.kpiValue')}
                        </CardTitle>
                      </div>
                      <span className="inline-flex items-center gap-1 rounded-full bg-success/15 px-2 py-1 text-xs font-semibold tabular-nums text-success">
                        <TrendingUp className="size-3.5 shrink-0" aria-hidden="true" />
                        {tTheme('themeStudio.preview.kpiDelta')}
                      </span>
                    </CardHeader>
                  </Card>
                  <div className="grid min-w-0 gap-2">
                    <Label htmlFor="theme-preview-workspace">
                      {tTheme('themeStudio.preview.inputLabel')}
                    </Label>
                    <Input
                      id="theme-preview-workspace"
                      value={previewWorkspace}
                      placeholder={tTheme('themeStudio.preview.inputPlaceholder')}
                      onChange={(event) => {
                        setPreviewWorkspace(event.target.value);
                      }}
                    />
                  </div>
                  <div className="flex flex-wrap gap-2">
                    <Button type="button" onClick={fillPreviewSample}>
                      <Plus className="size-4 shrink-0" aria-hidden="true" />
                      {tTheme('themeStudio.preview.primaryAction')}
                    </Button>
                    <Button type="button" variant="outline" onClick={clearPreviewSample}>
                      <RotateCcw className="size-4 shrink-0" aria-hidden="true" />
                      {tTheme('themeStudio.preview.secondaryAction')}
                    </Button>
                  </div>
                </div>
              </div>
            </div>
          </CardContent>
        </Card>

        <Card>
          <CardHeader>
            <CardTitle as="h2" className="text-lg">
              {tTheme('themeStudio.controls.title')}
            </CardTitle>
            <CardDescription>{tTheme('themeStudio.controls.description')}</CardDescription>
          </CardHeader>
          <CardContent className="grid gap-6">
            {themeErrorMessages.length > 0 ? (
              <div className="grid gap-1 text-sm font-medium text-destructive" role="alert">
                {themeErrorMessages.map((message) => (
                  <p key={message}>{message}</p>
                ))}
              </div>
            ) : null}

            <div className="grid gap-2">
              <p className="text-sm font-medium text-foreground">{t('theme.preset.modeLabel')}</p>
              <RadioGroupPrimitive.Root
                value={theme}
                aria-label={t('theme.preset.modeLabel')}
                className="flex flex-wrap gap-2"
                onValueChange={onModeChange}
              >
                {MODE_OPTIONS.map((option) => {
                  const OptionIcon = option.icon;
                  return (
                    <RadioGroupPrimitive.Item
                      key={option.value}
                      value={option.value}
                      className={optionClass(theme === option.value)}
                    >
                      <OptionIcon className="size-4 shrink-0" aria-hidden="true" />
                      <span>{modeLabel(option.value)}</span>
                      {theme === option.value ? (
                        <Check className="size-3.5 shrink-0" aria-hidden="true" />
                      ) : null}
                    </RadioGroupPrimitive.Item>
                  );
                })}
              </RadioGroupPrimitive.Root>
              {theme === 'system' ? (
                <p className="flex items-center gap-2 text-sm text-muted-foreground">
                  <ResolvedThemeIcon className="size-4 shrink-0" aria-hidden="true" />
                  <span>{t('common.theme.current', { theme: resolvedThemeLabel })}</span>
                </p>
              ) : null}
            </div>

            <div className="grid gap-2">
              <p className="text-sm font-medium text-foreground">
                {tTheme('themeStudio.controls.paletteLabel')}
              </p>
              <RadioGroupPrimitive.Root
                value={preset}
                aria-label={tTheme('themeStudio.controls.paletteLabel')}
                className="flex flex-wrap gap-2"
                onValueChange={onPresetChange}
              >
                {presets.map((entry) => (
                  <RadioGroupPrimitive.Item
                    key={entry.id}
                    value={entry.id}
                    aria-label={t(entry.labelKey)}
                    title={t(entry.descriptionKey)}
                    className={optionClass(preset === entry.id)}
                  >
                    <span className="flex shrink-0 items-center gap-1" aria-hidden="true">
                      <span
                        className="size-3.5 rounded-full border border-border"
                        style={{ backgroundColor: swatchesFor(entry).primary }}
                      />
                      <span
                        className="size-3.5 rounded-full border border-border"
                        style={{ backgroundColor: swatchesFor(entry).sidebar }}
                      />
                    </span>
                    <span>{t(entry.labelKey)}</span>
                    {preset === entry.id ? (
                      <Check className="size-3.5 shrink-0" aria-hidden="true" />
                    ) : null}
                  </RadioGroupPrimitive.Item>
                ))}
              </RadioGroupPrimitive.Root>
            </div>

            <div className="grid gap-2">
              <p className="text-sm font-medium text-foreground">
                {tTheme('themeStudio.controls.radiusLabel')}
              </p>
              <RadioGroupPrimitive.Root
                value={radius}
                aria-label={tTheme('themeStudio.controls.radiusLabel')}
                className="flex flex-wrap gap-2"
                onValueChange={onRadiusChange}
              >
                {RADIUS_OPTIONS.map((option) => (
                  <RadioGroupPrimitive.Item
                    key={option.value}
                    value={option.value}
                    title={tTheme(option.descriptionKey)}
                    className={optionClass(radius === option.value)}
                  >
                    <span
                      className="size-4 shrink-0 border border-border"
                      style={{ borderRadius: RADIUS_PX[option.value] }}
                      aria-hidden="true"
                    />
                    <span>{tTheme(option.labelKey)}</span>
                    {radius === option.value ? (
                      <Check className="size-3.5 shrink-0" aria-hidden="true" />
                    ) : null}
                  </RadioGroupPrimitive.Item>
                ))}
              </RadioGroupPrimitive.Root>
            </div>

            <div className="grid gap-2">
              <p className="text-sm font-medium text-foreground">
                {tTheme('themeStudio.controls.shadowLabel')}
              </p>
              <RadioGroupPrimitive.Root
                value={shadow}
                aria-label={tTheme('themeStudio.controls.shadowLabel')}
                className="flex flex-wrap gap-2"
                onValueChange={onShadowChange}
              >
                {SHADOW_OPTIONS.map((option) => (
                  <RadioGroupPrimitive.Item
                    key={option.value}
                    value={option.value}
                    title={tTheme(option.descriptionKey)}
                    className={optionClass(shadow === option.value)}
                  >
                    <span
                      className="size-4 shrink-0 rounded-sm border border-border bg-card"
                      style={{
                        boxShadow: shadowFor(
                          option.value,
                          'var(--foreground)',
                          resolvedTheme === 'dark',
                        ),
                      }}
                      aria-hidden="true"
                    />
                    <span>{tTheme(option.labelKey)}</span>
                    {shadow === option.value ? (
                      <Check className="size-3.5 shrink-0" aria-hidden="true" />
                    ) : null}
                  </RadioGroupPrimitive.Item>
                ))}
              </RadioGroupPrimitive.Root>
            </div>

            <div className="grid gap-2">
              <p className="text-sm font-medium text-foreground">
                {tTheme('themeStudio.controls.borderLabel')}
              </p>
              <RadioGroupPrimitive.Root
                value={border}
                aria-label={tTheme('themeStudio.controls.borderLabel')}
                className="flex flex-wrap gap-2"
                onValueChange={onBorderChange}
              >
                {BORDER_OPTIONS.map((option) => (
                  <RadioGroupPrimitive.Item
                    key={option.value}
                    value={option.value}
                    title={tTheme(option.descriptionKey)}
                    className={optionClass(border === option.value)}
                  >
                    <span
                      className="size-4 shrink-0 rounded-sm"
                      style={{ border: borderSwatch(option.value) }}
                      aria-hidden="true"
                    />
                    <span>{tTheme(option.labelKey)}</span>
                    {border === option.value ? (
                      <Check className="size-3.5 shrink-0" aria-hidden="true" />
                    ) : null}
                  </RadioGroupPrimitive.Item>
                ))}
              </RadioGroupPrimitive.Root>
            </div>

            <div className="grid gap-2">
              <p className="text-sm font-medium text-foreground">
                {tTheme('themeStudio.controls.fontLabel')}
              </p>
              <RadioGroupPrimitive.Root
                value={font}
                aria-label={tTheme('themeStudio.controls.fontLabel')}
                className="flex flex-wrap gap-2"
                onValueChange={onFontChange}
              >
                {FONT_OPTIONS.map((option) => (
                  <RadioGroupPrimitive.Item
                    key={option.value}
                    value={option.value}
                    title={tTheme(option.descriptionKey)}
                    className={optionClass(font === option.value)}
                  >
                    <span
                      className="shrink-0 text-sm leading-none"
                      style={{
                        fontFamily: FONT_TOKENS[option.value].family,
                        fontWeight: FONT_TOKENS[option.value].weight,
                      }}
                      aria-hidden="true"
                    >
                      Aa
                    </span>
                    <span>{tTheme(option.labelKey)}</span>
                    {font === option.value ? (
                      <Check className="size-3.5 shrink-0" aria-hidden="true" />
                    ) : null}
                  </RadioGroupPrimitive.Item>
                ))}
              </RadioGroupPrimitive.Root>
            </div>

            <div className="grid gap-2">
              <p className="text-sm font-medium text-foreground">
                {tTheme('themeStudio.controls.densityLabel')}
              </p>
              <RadioGroupPrimitive.Root
                value={density}
                aria-label={tTheme('themeStudio.controls.densityLabel')}
                className="flex flex-wrap gap-2"
                onValueChange={onDensityChange}
              >
                {DENSITY_OPTIONS.map((option) => (
                  <RadioGroupPrimitive.Item
                    key={option.value}
                    value={option.value}
                    title={tTheme(option.descriptionKey)}
                    className={optionClass(density === option.value)}
                  >
                    <span className="flex w-4 shrink-0 flex-col" aria-hidden="true">
                      {DENSITY_BARS[option.value].map((barHeight, index) => (
                        <span
                          key={index}
                          className="block w-full rounded-full bg-current"
                          style={{ height: barHeight, marginBottom: index === 2 ? '0' : '2px' }}
                        />
                      ))}
                    </span>
                    <span>{tTheme(option.labelKey)}</span>
                    {density === option.value ? (
                      <Check className="size-3.5 shrink-0" aria-hidden="true" />
                    ) : null}
                  </RadioGroupPrimitive.Item>
                ))}
              </RadioGroupPrimitive.Root>
            </div>

            <div className="grid gap-2">
              <p className="text-sm font-medium text-foreground">
                {tTheme('themeStudio.controls.sidebarLabel')}
              </p>
              <RadioGroupPrimitive.Root
                value={sidebar}
                aria-label={tTheme('themeStudio.controls.sidebarLabel')}
                className="flex flex-wrap gap-2"
                onValueChange={onSidebarChange}
              >
                {SIDEBAR_OPTIONS.map((option) => (
                  <RadioGroupPrimitive.Item
                    key={option.value}
                    value={option.value}
                    title={tTheme(option.descriptionKey)}
                    className={optionClass(sidebar === option.value)}
                  >
                    <span
                      className="flex h-4 w-5 shrink-0 overflow-hidden rounded-sm border border-border"
                      aria-hidden="true"
                    >
                      <span
                        className="block h-full w-1.5"
                        style={{ backgroundColor: sidebarSwatch(option.value) }}
                      />
                      <span className="block h-full flex-1 bg-background" />
                    </span>
                    <span>{tTheme(option.labelKey)}</span>
                    {sidebar === option.value ? (
                      <Check className="size-3.5 shrink-0" aria-hidden="true" />
                    ) : null}
                  </RadioGroupPrimitive.Item>
                ))}
              </RadioGroupPrimitive.Root>
            </div>

            <div className="grid gap-2">
              <p className="text-sm font-medium text-foreground">
                {tTheme('themeStudio.controls.iconStrokeLabel')}
              </p>
              <RadioGroupPrimitive.Root
                value={iconStroke}
                aria-label={tTheme('themeStudio.controls.iconStrokeLabel')}
                className="flex flex-wrap gap-2"
                onValueChange={onIconStrokeChange}
              >
                {ICON_STROKE_OPTIONS.map((option) => (
                  <RadioGroupPrimitive.Item
                    key={option.value}
                    value={option.value}
                    title={tTheme(option.descriptionKey)}
                    className={optionClass(iconStroke === option.value)}
                  >
                    <Sparkles
                      className="size-4 shrink-0"
                      strokeWidth={ICON_STROKE_PX[option.value]}
                      style={{ strokeWidth: String(ICON_STROKE_PX[option.value]) }}
                      aria-hidden="true"
                    />
                    <span>{tTheme(option.labelKey)}</span>
                    {iconStroke === option.value ? (
                      <Check className="size-3.5 shrink-0" aria-hidden="true" />
                    ) : null}
                  </RadioGroupPrimitive.Item>
                ))}
              </RadioGroupPrimitive.Root>
            </div>
          </CardContent>
          <CardFooter className="flex flex-wrap items-center justify-between gap-3">
            <Button
              type="button"
              variant="outline"
              disabled={isDefaultStyle}
              onClick={resetThemeDefaults}
            >
              <RotateCcw className="size-4 shrink-0" aria-hidden="true" />
              {tTheme('themeStudio.packs.reset')}
            </Button>
            <Button type="button" disabled={form.processing} onClick={save}>
              {form.processing ? (
                <Loader2 className="size-4 animate-spin" aria-hidden="true" />
              ) : null}
              {tTheme('themeStudio.saveThemeButton')}
            </Button>
          </CardFooter>
        </Card>

        <form
          className="grid gap-6"
          noValidate
          onSubmit={(event) => {
            event.preventDefault();
            save();
          }}
        >
          <Card>
            <CardHeader>
              <CardTitle as="h2" className="text-lg">
                {t('settings.appearance.localeSection')}
              </CardTitle>
              <CardDescription>{t('settings.appearance.localeDescription')}</CardDescription>
            </CardHeader>
            <CardContent className="grid gap-4">
              <div className="grid gap-2">
                <Label htmlFor="appearance-locale">{t('settings.appearance.language')}</Label>
                <select
                  id="appearance-locale"
                  name="locale"
                  className={SELECT_CLASS}
                  value={form.data.locale}
                  onChange={(event) => {
                    form.setData('locale', event.target.value);
                  }}
                  aria-invalid={form.errors.locale ? 'true' : undefined}
                  aria-describedby={form.errors.locale ? 'appearance-locale-error' : undefined}
                >
                  {localeOptions.map((code) => (
                    <option key={code} value={code}>
                      {localeLabel(code)}
                    </option>
                  ))}
                </select>
                {form.errors.locale ? (
                  <p
                    id="appearance-locale-error"
                    role="alert"
                    className="text-sm font-medium text-destructive"
                  >
                    {form.errors.locale}
                  </p>
                ) : null}
              </div>

              <div className="grid gap-2">
                <Label htmlFor="appearance-timezone">{t('settings.appearance.timezone')}</Label>
                <select
                  id="appearance-timezone"
                  name="timezone"
                  className={SELECT_CLASS}
                  value={form.data.timezone}
                  onChange={(event) => {
                    form.setData('timezone', event.target.value);
                  }}
                  aria-invalid={form.errors.timezone ? 'true' : undefined}
                  aria-describedby={
                    form.errors.timezone ? 'appearance-timezone-error' : undefined
                  }
                >
                  {timezoneOptions.map((zone) => (
                    <option key={zone} value={zone}>
                      {zone}
                    </option>
                  ))}
                </select>
                {form.errors.timezone ? (
                  <p
                    id="appearance-timezone-error"
                    role="alert"
                    className="text-sm font-medium text-destructive"
                  >
                    {form.errors.timezone}
                  </p>
                ) : null}
              </div>
            </CardContent>
            <CardFooter className="justify-end">
              <Button type="submit" disabled={form.processing}>
                {form.processing ? (
                  <Loader2 className="size-4 animate-spin" aria-hidden="true" />
                ) : null}
                {t('common.save')}
              </Button>
            </CardFooter>
          </Card>
        </form>

        <Card>
          <CardHeader>
            <CardTitle as="h2" className="text-lg">
              {t('settings.appearance.previewTitle')}
            </CardTitle>
            <CardDescription>{t('settings.appearance.previewDescription')}</CardDescription>
          </CardHeader>
          <CardContent className="grid gap-3">
            <dl className="grid gap-3 text-sm sm:grid-cols-3">
              <div className="grid gap-1 rounded-lg border border-border bg-surface-subtle p-3">
                <dt className="text-muted-foreground">{t('settings.appearance.previewDate')}</dt>
                <dd className="font-medium tabular-nums text-foreground">{previewDate}</dd>
              </div>
              <div className="grid gap-1 rounded-lg border border-border bg-surface-subtle p-3">
                <dt className="text-muted-foreground">{t('settings.appearance.previewNumber')}</dt>
                <dd className="font-medium tabular-nums text-foreground">{previewNumber}</dd>
              </div>
              <div className="grid gap-1 rounded-lg border border-border bg-surface-subtle p-3">
                <dt className="text-muted-foreground">
                  {t('settings.appearance.previewCurrency')}
                </dt>
                <dd className="font-medium tabular-nums text-foreground">{previewMoney}</dd>
              </div>
            </dl>
            <p className="flex flex-wrap items-center gap-1 text-xs text-muted-foreground">
              <Globe className="size-3 shrink-0" aria-hidden="true" />
              <span>
                {previewLocale.locale} · {previewLocale.timezone}
              </span>
            </p>
          </CardContent>
        </Card>
      </div>
    </SettingsLayout>
  );
}
