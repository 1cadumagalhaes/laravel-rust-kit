<script lang="ts">
  import { untrack } from 'svelte';
  import { useForm } from '@inertiajs/svelte';
  import { RadioGroup } from 'bits-ui';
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
  } from '@lucide/svelte';
  import type { LucideIcon } from '@lucide/svelte';
  import SettingsLayout from '@/layouts/SettingsLayout.svelte';
  import Alert from '@/components/ui/Alert.svelte';
  import AlertDescription from '@/components/ui/AlertDescription.svelte';
  import AlertTitle from '@/components/ui/AlertTitle.svelte';
  import Badge from '@/components/ui/Badge.svelte';
  import Button from '@/components/ui/Button.svelte';
  import Card from '@/components/ui/Card.svelte';
  import CardContent from '@/components/ui/CardContent.svelte';
  import CardDescription from '@/components/ui/CardDescription.svelte';
  import CardFooter from '@/components/ui/CardFooter.svelte';
  import CardHeader from '@/components/ui/CardHeader.svelte';
  import CardTitle from '@/components/ui/CardTitle.svelte';
  import Input from '@/components/ui/Input.svelte';
  import { useI18n } from '@/lib/i18n.svelte';
  import { useShell } from '@/lib/shell.svelte';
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
  } from '@/lib/theme.svelte';
  import {
    formatDate as formatDateWithLocale,
    formatMoney as formatMoneyWithLocale,
    formatNumber as formatNumberWithLocale,
  } from '@/lib/i18n';
  import { useThemeI18n } from '@/lib/i18n-theme';
  import { cn } from '@/lib/utils';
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

  let {
    availableLocales,
    availableTimezones,
    currentTheme = null,
    currentThemePreset = null,
    currentThemeStyle = null,
    currentThemeRadius = null,
    currentThemeShadow = null,
    currentThemeBorder = null,
    currentThemeFont = null,
    currentThemeDensity = null,
    currentThemeSidebar = null,
    currentThemeIconStroke = null,
    status = null,
  }: AppearanceSettingsPageProps = $props();

  const shell = useShell();
  const i18n = useI18n();
  const t = i18n.t;
  const formatDate = i18n.formatDate;
  const formatNumber = i18n.formatNumber;
  const formatMoney = i18n.formatMoney;
  const { tTheme } = useThemeI18n();
  const themeState = useTheme();

  untrack(() =>
    hydrateThemeFromServer(currentTheme, currentThemePreset, {
      style: currentThemeStyle,
      radius: currentThemeRadius,
      shadow: currentThemeShadow,
      border: currentThemeBorder,
      font: currentThemeFont,
      density: currentThemeDensity,
      sidebar: currentThemeSidebar,
      iconStroke: currentThemeIconStroke,
    }),
  );

  // Backend strings are already localized; only the English source string needs
  // mapping. Anything else (e.g. pt-BR) passes through untouched.
  const statusMessage = $derived(
    status?.trim().toLowerCase() === 'appearance preferences updated.'
      ? t('settings.appearance.updated')
      : status,
  );

  const initialLocale = untrack(() =>
    availableLocales.includes(shell.props.locale.locale)
      ? shell.props.locale.locale
      : (availableLocales[0] ?? shell.props.locale.locale),
  );
  const initialTimezone = untrack(() =>
    availableTimezones.includes(shell.props.locale.timezone)
      ? shell.props.locale.timezone
      : (availableTimezones[0] ?? shell.props.locale.timezone),
  );
  const initialPreset: ThemePreset = isThemePreset(themeState.preset)
    ? themeState.preset
    : 'default';

  const form = useForm({
    theme: themeState.theme,
    themePreset: initialPreset,
    themeStyle: themeState.stylePack as ThemeStyle | null,
    themeRadius: themeState.radius,
    themeShadow: themeState.shadow,
    themeBorder: themeState.border,
    themeFont: themeState.font,
    themeDensity: themeState.density,
    themeSidebar: themeState.sidebar,
    themeIconStroke: themeState.iconStroke,
    locale: initialLocale,
    timezone: initialTimezone,
  });

  $effect(() => {
    form.theme = themeState.theme;
    form.themePreset = themeState.preset;
    form.themeStyle = themeState.stylePack;
    form.themeRadius = themeState.radius;
    form.themeShadow = themeState.shadow;
    form.themeBorder = themeState.border;
    form.themeFont = themeState.font;
    form.themeDensity = themeState.density;
    form.themeSidebar = themeState.sidebar;
    form.themeIconStroke = themeState.iconStroke;
  });

  const modeOptions: readonly { value: ThemePreference; icon: LucideIcon }[] = [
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

  const resolvedThemeLabel = $derived(
    themeState.resolvedTheme === 'dark' ? t('common.theme.dark') : t('common.theme.light'),
  );

  const activePackLabel = $derived.by<string>(() => {
    const id = themeState.stylePack;
    const pack = id === null ? undefined : themeState.stylePacks.find((entry) => entry.id === id);
    return pack ? tTheme(pack.nameKey) : tTheme('themeStudio.packs.customBadge');
  });

  const previewSummary = $derived<string>(
    tTheme('themeStudio.preview.activeSummary', {
      pack: activePackLabel,
      mode: resolvedThemeLabel,
    }),
  );

  const themeErrorMessages = $derived.by<string[]>(() => {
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
    return themeState.resolvedTheme === 'dark' ? entry.dark : entry.light;
  }

  function presetMetaFor(id: ThemePreset): ThemePresetMeta {
    return themeState.presets.find((entry) => entry.id === id) ?? themeState.activePresetMeta;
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
      return `1px solid ${themeState.resolvedTheme === 'dark' ? CRISP_BORDER_DARK : CRISP_BORDER_LIGHT}`;
    }
    return '1px solid var(--border)';
  }

  function sidebarSwatch(axis: ThemeSidebar): string {
    if (axis === 'inverted') {
      return invertedSidebarSwatchFor(themeState.preset);
    }
    return axis === 'canvas' ? 'var(--background)' : 'var(--sidebar-accent)';
  }

  function packChrome(pack: ThemeStylePackMeta): PackChrome {
    const sw = swatchesFor(presetMetaFor(pack.axes.preset));
    const inverted = pack.invertedSidebar;
    const dark = themeState.resolvedTheme === 'dark';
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

  const packCards = $derived.by<PackCard[]>(() =>
    themeState.stylePacks.map((pack) => ({
      id: pack.id,
      nameKey: pack.nameKey,
      descriptionKey: pack.descriptionKey,
      traitsKeys: pack.traitsKeys,
      chrome: packChrome(pack),
    })),
  );

  const optionBaseClass =
    'inline-flex min-h-10 items-center gap-2 rounded-md border px-2.5 py-2 text-start text-sm font-medium transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background';

  function optionClass(active: boolean): string {
    return cn(
      optionBaseClass,
      active
        ? 'border-primary bg-primary/10 text-foreground'
        : 'border-input bg-background text-foreground hover:bg-accent hover:text-accent-foreground',
    );
  }

  function onModeChange(value: string): void {
    if (value === 'light' || value === 'dark' || value === 'system') {
      themeState.setTheme(value);
    }
  }

  function onStylePackChange(value: string): void {
    if (isThemeStyle(value)) {
      themeState.applyStylePack(value);
    }
  }

  function onPresetChange(value: string): void {
    if (isThemePreset(value)) {
      themeState.setPreset(value);
    }
  }

  function onRadiusChange(value: string): void {
    if (isThemeRadius(value)) {
      themeState.setRadius(value);
    }
  }

  function onShadowChange(value: string): void {
    if (isThemeShadow(value)) {
      themeState.setShadow(value);
    }
  }

  function onBorderChange(value: string): void {
    if (isThemeBorder(value)) {
      themeState.setBorder(value);
    }
  }

  function onFontChange(value: string): void {
    if (isThemeFont(value)) {
      themeState.setFont(value);
    }
  }

  function onDensityChange(value: string): void {
    if (isThemeDensity(value)) {
      themeState.setDensity(value);
    }
  }

  function onSidebarChange(value: string): void {
    if (isThemeSidebar(value)) {
      themeState.setSidebar(value);
    }
  }

  function onIconStrokeChange(value: string): void {
    if (isThemeIconStroke(value)) {
      themeState.setIconStroke(value);
    }
  }

  let previewWorkspace = $state('');

  function fillPreviewSample(): void {
    previewWorkspace = tTheme('themeStudio.preview.workspace');
  }

  function clearPreviewSample(): void {
    previewWorkspace = '';
  }

  const localeOptions = $derived.by<string[]>(() => {
    const values = [...availableLocales];
    if (form.locale !== '' && !values.includes(form.locale)) {
      values.push(form.locale);
    }
    return values;
  });

  const timezoneOptions = $derived.by<string[]>(() => {
    const values = [...availableTimezones];
    if (form.timezone !== '' && !values.includes(form.timezone)) {
      values.push(form.timezone);
    }
    return values;
  });

  const PREVIEW_DATE = '2026-12-19T14:30:00Z';
  const PREVIEW_NUMBER = 1234567.89;
  const PREVIEW_MONEY: Money = { minorUnits: 123456, currency: 'BRL' };

  const previewLocale = $derived.by<LocaleDto>(() => {
    const saved = i18n.locale;
    return {
      locale: form.locale === '' ? saved.locale : form.locale,
      fallbackLocale: saved.fallbackLocale,
      timezone: form.timezone === '' ? saved.timezone : form.timezone,
      availableLocales,
    };
  });
  const usingSavedFormatting = $derived(
    form.locale === i18n.locale.locale && form.timezone === i18n.locale.timezone,
  );
  const previewDate = $derived.by<string>(() => {
    const options: Intl.DateTimeFormatOptions = {
      dateStyle: 'medium',
      timeStyle: 'short',
      timeZone: previewLocale.timezone,
    };
    return usingSavedFormatting
      ? formatDate(PREVIEW_DATE, options)
      : formatDateWithLocale(PREVIEW_DATE, previewLocale, options);
  });
  const previewNumber = $derived.by<string>(() =>
    usingSavedFormatting
      ? formatNumber(PREVIEW_NUMBER)
      : formatNumberWithLocale(PREVIEW_NUMBER, previewLocale),
  );
  const previewMoney = $derived.by<string>(() =>
    usingSavedFormatting
      ? formatMoney(PREVIEW_MONEY)
      : formatMoneyWithLocale(PREVIEW_MONEY, previewLocale),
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
    form.theme = themeState.theme;
    form.themePreset = themeState.preset;
    form.themeStyle = themeState.stylePack;
    form.themeRadius = themeState.radius;
    form.themeShadow = themeState.shadow;
    form.themeBorder = themeState.border;
    form.themeFont = themeState.font;
    form.themeDensity = themeState.density;
    form.themeSidebar = themeState.sidebar;
    form.themeIconStroke = themeState.iconStroke;
    form.post('/settings/appearance', { preserveScroll: true });
  }
</script>

<svelte:head>
  <title>{t('settings.appearance.title')}</title>
</svelte:head>

<SettingsLayout>
  <div class="grid gap-6">
    <header class="grid gap-1">
      <h1 class="text-2xl font-semibold tracking-tight text-foreground">
        {t('settings.appearance.title')}
      </h1>
      <p class="text-sm text-muted-foreground">
        {t('settings.appearance.description')}
      </p>
    </header>

    {#if statusMessage}
      <div role="status" aria-live="polite">
        <Alert variant="success">
          <CircleCheck class="mt-0.5 size-5 shrink-0 text-success" aria-hidden="true" />
          <div class="grid gap-1">
            <AlertTitle>{t('flash.success')}</AlertTitle>
            <AlertDescription class="text-foreground/90">{statusMessage}</AlertDescription>
          </div>
        </Alert>
      </div>
    {/if}

    <Card>
      <CardHeader>
        <div class="flex flex-wrap items-start justify-between gap-3">
          <div class="grid min-w-0 gap-1">
            <CardTitle as="h2" class="text-lg">
              {tTheme('themeStudio.packs.title')}
            </CardTitle>
            <CardDescription>{tTheme('themeStudio.packs.description')}</CardDescription>
          </div>
          <div class="flex flex-wrap items-center gap-2">
            <Badge variant="secondary" class="kit-badge">{activePackLabel}</Badge>
            <Button
              type="button"
              variant="outline"
              size="sm"
              class="min-h-10"
              disabled={themeState.isDefaultStyle}
              onclick={themeState.resetThemeDefaults}
            >
              <RotateCcw class="size-4 shrink-0" aria-hidden="true" />
              {tTheme('themeStudio.packs.reset')}
            </Button>
          </div>
        </div>
      </CardHeader>
      <CardContent>
        <div class="style-pack-container">
          <RadioGroup.Root
            value={themeState.stylePack ?? ''}
            aria-label={tTheme('themeStudio.packs.title')}
            class="style-pack-grid"
            onValueChange={onStylePackChange}
          >
            {#each packCards as card (card.id)}
              <RadioGroup.Item
                value={card.id}
                aria-label={tTheme(card.nameKey)}
                class={cn(
                  'group relative flex min-h-10 flex-col overflow-hidden rounded-xl border text-start transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background',
                  themeState.stylePack === card.id
                    ? 'border-primary ring-1 ring-primary'
                    : 'border-border hover:border-input',
                )}
              >
                <span
                  class="block"
                  style:background-color={card.chrome.surface}
                  style:padding={card.chrome.framePad}
                  aria-hidden="true"
                >
                  <span
                    class="flex overflow-hidden"
                    style:border-radius={card.chrome.radius}
                    style:border={card.chrome.frameBorder}
                    style:background-color={card.chrome.surface}
                  >
                    <span
                      class="flex shrink-0 flex-col"
                      style:width="32%"
                      style:background-color={card.chrome.sidebarBackground}
                      style:border-inline-end={`1px solid ${card.chrome.sidebarBorder}`}
                      style:padding={card.chrome.pad}
                      style:gap={card.chrome.gap}
                    >
                      <span
                        class="block"
                        style:height="5px"
                        style:width="74%"
                        style:border-radius="3px"
                        style:background-color={card.chrome.primary}
                      ></span>
                      <span
                        class="block"
                        style:height="5px"
                        style:width="92%"
                        style:border-radius="3px"
                        style:background-color={card.chrome.sidebarAccent}
                      ></span>
                      <span
                        class="block"
                        style:height="4px"
                        style:width="62%"
                        style:border-radius="3px"
                        style:background-color={card.chrome.mutedForeground}
                        style:opacity="0.55"
                      ></span>
                      <span
                        class="block"
                        style:height="4px"
                        style:width="78%"
                        style:border-radius="3px"
                        style:background-color={card.chrome.mutedForeground}
                        style:opacity="0.35"
                      ></span>
                    </span>
                    <span
                      class="flex min-w-0 flex-1 flex-col"
                      style:padding={card.chrome.pad}
                      style:gap={card.chrome.gap}
                    >
                      <span class="flex items-center justify-between gap-1">
                        <span
                          class="block"
                          style:height="4px"
                          style:width="42%"
                          style:border-radius="3px"
                          style:background-color={card.chrome.foreground}
                          style:opacity="0.6"
                        ></span>
                        <span class="flex items-center gap-1">
                          <span
                            style:font-family={card.chrome.fontFamily}
                            style:font-weight={card.chrome.fontWeight}
                            style:font-size="10px"
                            style:line-height="1"
                            style:color={card.chrome.foreground}
                          >
                            Aa
                          </span>
                          <Sparkles
                            size={12}
                            strokeWidth={card.chrome.iconStroke}
                            style={`stroke-width: ${card.chrome.iconStroke}; color: ${card.chrome.primary};`}
                          />
                        </span>
                      </span>
                      <span
                        class="flex min-h-[44px] min-w-0 flex-col"
                        style:background-color={card.chrome.cardBackground}
                        style:border={card.chrome.cardBorder}
                        style:box-shadow={card.chrome.cardShadow}
                        style:border-radius={card.chrome.radius}
                        style:padding={card.chrome.pad}
                        style:gap={card.chrome.gap}
                      >
                        <span
                          class="block"
                          style:height="3px"
                          style:width="52%"
                          style:border-radius="2px"
                          style:background-color={card.chrome.mutedForeground}
                        ></span>
                        <span
                          class="block"
                          style:height="8px"
                          style:width="66%"
                          style:border-radius="2px"
                          style:background-color={card.chrome.foreground}
                          style:opacity="0.8"
                        ></span>
                        <span class="mt-auto flex items-center gap-1">
                          <span
                            class="block"
                            style:height="9px"
                            style:width="34px"
                            style:border-radius={card.chrome.radius}
                            style:background-color={card.chrome.primary}
                          ></span>
                          <span
                            class="block"
                            style:height="9px"
                            style:width="22px"
                            style:border-radius={card.chrome.radius}
                            style:border={card.chrome.cardBorder}
                            style:background-color="transparent"
                          ></span>
                        </span>
                      </span>
                    </span>
                  </span>
                </span>
                <span class="flex min-w-0 flex-col gap-1 border-t border-border p-2.5">
                  <span
                    class="min-w-0 text-sm leading-tight text-foreground"
                    style:font-family={card.chrome.fontFamily}
                    style:font-weight={card.chrome.fontWeight}
                  >
                    {tTheme(card.nameKey)}
                  </span>
                  <span class="min-w-0 text-xs leading-snug text-muted-foreground">
                    {tTheme(card.descriptionKey)}
                  </span>
                  <span class="mt-1 flex flex-wrap gap-1">
                    {#each card.traitsKeys as traitKey (traitKey)}
                      <span
                        class="rounded-full border border-border bg-muted/50 px-2 py-0.5 text-[11px] leading-tight text-muted-foreground"
                      >
                        {tTheme(traitKey)}
                      </span>
                    {/each}
                  </span>
                </span>
                {#if themeState.stylePack === card.id}
                  <span
                    class="absolute end-2 top-2 flex size-5 items-center justify-center rounded-full bg-primary text-primary-foreground shadow-sm"
                  >
                    <Check class="size-3" aria-hidden="true" />
                    <span class="sr-only">{tTheme('themeStudio.packs.activeBadge')}</span>
                  </span>
                {/if}
              </RadioGroup.Item>
            {/each}
          </RadioGroup.Root>
        </div>
      </CardContent>
    </Card>

    <Card>
      <CardHeader>
        <div class="flex flex-wrap items-start justify-between gap-3">
          <div class="grid min-w-0 gap-1">
            <CardTitle as="h2" class="text-lg">
              {tTheme('themeStudio.preview.title')}
            </CardTitle>
            <CardDescription>{tTheme('themeStudio.preview.description')}</CardDescription>
          </div>
          <Badge variant="outline" class="kit-badge">{previewSummary}</Badge>
        </div>
      </CardHeader>
      <CardContent>
        <div
          class="kit-surface-bordered overflow-hidden rounded-xl border border-border bg-background"
        >
          <div class="grid md:grid-cols-[11.5rem_minmax(0,1fr)]">
            <div
              class="kit-sidebar-preview flex flex-col gap-2 border-b border-sidebar-border bg-sidebar p-3 text-sidebar-foreground md:border-b-0 md:border-e"
            >
              <span
                class="inline-flex w-fit max-w-full items-center gap-2 rounded-md bg-primary px-2 py-1 text-xs font-semibold text-primary-foreground"
              >
                <Sparkles class="size-3.5 shrink-0" aria-hidden="true" />
                <span class="min-w-0 truncate">
                  {tTheme('themeStudio.preview.workspace')}
                </span>
              </span>
              <div class="grid gap-1">
                <div
                  class="flex items-center gap-2 rounded-md bg-sidebar-accent px-2 py-1.5 text-sm font-medium text-sidebar-accent-foreground"
                >
                  <LayoutDashboard class="size-4 shrink-0 text-primary" aria-hidden="true" />
                  <span class="min-w-0 truncate">
                    {tTheme('themeStudio.preview.navDashboard')}
                  </span>
                </div>
                <div
                  class="flex items-center gap-2 rounded-md px-2 py-1.5 text-sm font-medium text-muted-foreground"
                >
                  <BarChart3 class="size-4 shrink-0" aria-hidden="true" />
                  <span class="min-w-0 truncate">
                    {tTheme('themeStudio.preview.navAnalytics')}
                  </span>
                </div>
                <div
                  class="flex items-center gap-2 rounded-md px-2 py-1.5 text-sm font-medium text-muted-foreground"
                >
                  <SettingsIcon class="size-4 shrink-0" aria-hidden="true" />
                  <span class="min-w-0 truncate">
                    {tTheme('themeStudio.preview.navSettings')}
                  </span>
                </div>
              </div>
            </div>
            <div class="kit-density-stack grid min-w-0 gap-4 p-4">
              <div class="flex flex-wrap items-center justify-between gap-2">
                <h3 class="min-w-0 text-lg font-semibold text-foreground">
                  {tTheme('themeStudio.preview.workspace')}
                </h3>
                <Badge variant="success" class="kit-badge">
                  {tTheme('themeStudio.preview.statusActive')}
                </Badge>
              </div>
              <Card class="min-w-0">
                <CardHeader class="flex flex-row flex-wrap items-start justify-between gap-2">
                  <div class="grid min-w-0 gap-1">
                    <CardDescription>{tTheme('themeStudio.preview.kpiLabel')}</CardDescription>
                    <CardTitle as="p" class="text-2xl tabular-nums">
                      {tTheme('themeStudio.preview.kpiValue')}
                    </CardTitle>
                  </div>
                  <span
                    class="inline-flex items-center gap-1 rounded-full bg-success/15 px-2 py-1 text-xs font-semibold tabular-nums text-success"
                  >
                    <TrendingUp class="size-3.5 shrink-0" aria-hidden="true" />
                    {tTheme('themeStudio.preview.kpiDelta')}
                  </span>
                </CardHeader>
              </Card>
              <div class="grid min-w-0 gap-2">
                <label
                  for="theme-preview-workspace"
                  class="text-sm font-medium leading-none text-foreground"
                >
                  {tTheme('themeStudio.preview.inputLabel')}
                </label>
                <Input
                  id="theme-preview-workspace"
                  bind:value={previewWorkspace}
                  placeholder={tTheme('themeStudio.preview.inputPlaceholder')}
                />
              </div>
              <div class="flex flex-wrap gap-2">
                <Button type="button" onclick={fillPreviewSample}>
                  <Plus class="size-4 shrink-0" aria-hidden="true" />
                  {tTheme('themeStudio.preview.primaryAction')}
                </Button>
                <Button type="button" variant="outline" onclick={clearPreviewSample}>
                  <RotateCcw class="size-4 shrink-0" aria-hidden="true" />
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
        <CardTitle as="h2" class="text-lg">{tTheme('themeStudio.controls.title')}</CardTitle>
        <CardDescription>{tTheme('themeStudio.controls.description')}</CardDescription>
      </CardHeader>
      <CardContent class="grid gap-6">
        {#if themeErrorMessages.length > 0}
          <div class="grid gap-1 text-sm font-medium text-destructive" role="alert">
            {#each themeErrorMessages as message (message)}
              <p>{message}</p>
            {/each}
          </div>
        {/if}

        <div class="grid gap-2">
          <p class="text-sm font-medium text-foreground">{t('theme.preset.modeLabel')}</p>
          <RadioGroup.Root
            value={themeState.theme}
            aria-label={t('theme.preset.modeLabel')}
            class="flex flex-wrap gap-2"
            onValueChange={onModeChange}
          >
            {#each modeOptions as option (option.value)}
              {const OptionIcon = $derived(option.icon)}
              <RadioGroup.Item
                value={option.value}
                class={optionClass(themeState.theme === option.value)}
              >
                <OptionIcon class="size-4 shrink-0" aria-hidden="true" />
                <span>{modeLabel(option.value)}</span>
                {#if themeState.theme === option.value}
                  <Check class="size-3.5 shrink-0" aria-hidden="true" />
                {/if}
              </RadioGroup.Item>
            {/each}
          </RadioGroup.Root>
          {#if themeState.theme === 'system'}
            {const ResolvedIcon = $derived(themeState.resolvedTheme === 'dark' ? Moon : Sun)}
            <p class="flex items-center gap-2 text-sm text-muted-foreground">
              <ResolvedIcon class="size-4 shrink-0" aria-hidden="true" />
              <span>{t('common.theme.current', { theme: resolvedThemeLabel })}</span>
            </p>
          {/if}
        </div>

        <div class="grid gap-2">
          <p class="text-sm font-medium text-foreground">
            {tTheme('themeStudio.controls.paletteLabel')}
          </p>
          <RadioGroup.Root
            value={themeState.preset}
            aria-label={tTheme('themeStudio.controls.paletteLabel')}
            class="flex flex-wrap gap-2"
            onValueChange={onPresetChange}
          >
            {#each themeState.presets as entry (entry.id)}
              <RadioGroup.Item
                value={entry.id}
                aria-label={t(entry.labelKey)}
                title={t(entry.descriptionKey)}
                class={optionClass(themeState.preset === entry.id)}
              >
                <span class="flex shrink-0 items-center gap-1" aria-hidden="true">
                  <span
                    class="size-3.5 rounded-full border border-border"
                    style:background-color={swatchesFor(entry).primary}
                  ></span>
                  <span
                    class="size-3.5 rounded-full border border-border"
                    style:background-color={swatchesFor(entry).sidebar}
                  ></span>
                </span>
                <span>{t(entry.labelKey)}</span>
                {#if themeState.preset === entry.id}
                  <Check class="size-3.5 shrink-0" aria-hidden="true" />
                {/if}
              </RadioGroup.Item>
            {/each}
          </RadioGroup.Root>
        </div>

        <div class="grid gap-2">
          <p class="text-sm font-medium text-foreground">
            {tTheme('themeStudio.controls.radiusLabel')}
          </p>
          <RadioGroup.Root
            value={themeState.radius}
            aria-label={tTheme('themeStudio.controls.radiusLabel')}
            class="flex flex-wrap gap-2"
            onValueChange={onRadiusChange}
          >
            {#each radiusOptions as option (option.value)}
              <RadioGroup.Item
                value={option.value}
                title={tTheme(option.descriptionKey)}
                class={optionClass(themeState.radius === option.value)}
              >
                <span
                  class="size-4 shrink-0 border border-border"
                  style:border-radius={RADIUS_PX[option.value]}
                  aria-hidden="true"
                ></span>
                <span>{tTheme(option.labelKey)}</span>
                {#if themeState.radius === option.value}
                  <Check class="size-3.5 shrink-0" aria-hidden="true" />
                {/if}
              </RadioGroup.Item>
            {/each}
          </RadioGroup.Root>
        </div>

        <div class="grid gap-2">
          <p class="text-sm font-medium text-foreground">
            {tTheme('themeStudio.controls.shadowLabel')}
          </p>
          <RadioGroup.Root
            value={themeState.shadow}
            aria-label={tTheme('themeStudio.controls.shadowLabel')}
            class="flex flex-wrap gap-2"
            onValueChange={onShadowChange}
          >
            {#each shadowOptions as option (option.value)}
              <RadioGroup.Item
                value={option.value}
                title={tTheme(option.descriptionKey)}
                class={optionClass(themeState.shadow === option.value)}
              >
                <span
                  class="size-4 shrink-0 rounded-sm border border-border bg-card"
                  style:box-shadow={shadowFor(
                    option.value,
                    'var(--foreground)',
                    themeState.resolvedTheme === 'dark',
                  )}
                  aria-hidden="true"
                ></span>
                <span>{tTheme(option.labelKey)}</span>
                {#if themeState.shadow === option.value}
                  <Check class="size-3.5 shrink-0" aria-hidden="true" />
                {/if}
              </RadioGroup.Item>
            {/each}
          </RadioGroup.Root>
        </div>

        <div class="grid gap-2">
          <p class="text-sm font-medium text-foreground">
            {tTheme('themeStudio.controls.borderLabel')}
          </p>
          <RadioGroup.Root
            value={themeState.border}
            aria-label={tTheme('themeStudio.controls.borderLabel')}
            class="flex flex-wrap gap-2"
            onValueChange={onBorderChange}
          >
            {#each borderOptions as option (option.value)}
              <RadioGroup.Item
                value={option.value}
                title={tTheme(option.descriptionKey)}
                class={optionClass(themeState.border === option.value)}
              >
                <span
                  class="size-4 shrink-0 rounded-sm"
                  style:border={borderSwatch(option.value)}
                  aria-hidden="true"
                ></span>
                <span>{tTheme(option.labelKey)}</span>
                {#if themeState.border === option.value}
                  <Check class="size-3.5 shrink-0" aria-hidden="true" />
                {/if}
              </RadioGroup.Item>
            {/each}
          </RadioGroup.Root>
        </div>

        <div class="grid gap-2">
          <p class="text-sm font-medium text-foreground">
            {tTheme('themeStudio.controls.fontLabel')}
          </p>
          <RadioGroup.Root
            value={themeState.font}
            aria-label={tTheme('themeStudio.controls.fontLabel')}
            class="flex flex-wrap gap-2"
            onValueChange={onFontChange}
          >
            {#each fontOptions as option (option.value)}
              <RadioGroup.Item
                value={option.value}
                title={tTheme(option.descriptionKey)}
                class={optionClass(themeState.font === option.value)}
              >
                <span
                  class="shrink-0 text-sm leading-none"
                  style:font-family={FONT_TOKENS[option.value].family}
                  style:font-weight={FONT_TOKENS[option.value].weight}
                  aria-hidden="true"
                >
                  Aa
                </span>
                <span>{tTheme(option.labelKey)}</span>
                {#if themeState.font === option.value}
                  <Check class="size-3.5 shrink-0" aria-hidden="true" />
                {/if}
              </RadioGroup.Item>
            {/each}
          </RadioGroup.Root>
        </div>

        <div class="grid gap-2">
          <p class="text-sm font-medium text-foreground">
            {tTheme('themeStudio.controls.densityLabel')}
          </p>
          <RadioGroup.Root
            value={themeState.density}
            aria-label={tTheme('themeStudio.controls.densityLabel')}
            class="flex flex-wrap gap-2"
            onValueChange={onDensityChange}
          >
            {#each densityOptions as option (option.value)}
              <RadioGroup.Item
                value={option.value}
                title={tTheme(option.descriptionKey)}
                class={optionClass(themeState.density === option.value)}
              >
                <span class="flex w-4 shrink-0 flex-col" aria-hidden="true">
                  {#each DENSITY_BARS[option.value] as barHeight, index (index)}
                    <span
                      class="block w-full rounded-full bg-current"
                      style:height={barHeight}
                      style:margin-bottom={index === 2 ? '0' : '2px'}
                    ></span>
                  {/each}
                </span>
                <span>{tTheme(option.labelKey)}</span>
                {#if themeState.density === option.value}
                  <Check class="size-3.5 shrink-0" aria-hidden="true" />
                {/if}
              </RadioGroup.Item>
            {/each}
          </RadioGroup.Root>
        </div>

        <div class="grid gap-2">
          <p class="text-sm font-medium text-foreground">
            {tTheme('themeStudio.controls.sidebarLabel')}
          </p>
          <RadioGroup.Root
            value={themeState.sidebar}
            aria-label={tTheme('themeStudio.controls.sidebarLabel')}
            class="flex flex-wrap gap-2"
            onValueChange={onSidebarChange}
          >
            {#each sidebarOptions as option (option.value)}
              <RadioGroup.Item
                value={option.value}
                title={tTheme(option.descriptionKey)}
                class={optionClass(themeState.sidebar === option.value)}
              >
                <span
                  class="flex h-4 w-5 shrink-0 overflow-hidden rounded-sm border border-border"
                  aria-hidden="true"
                >
                  <span
                    class="block h-full w-1.5"
                    style:background-color={sidebarSwatch(option.value)}
                  ></span>
                  <span class="block h-full flex-1 bg-background"></span>
                </span>
                <span>{tTheme(option.labelKey)}</span>
                {#if themeState.sidebar === option.value}
                  <Check class="size-3.5 shrink-0" aria-hidden="true" />
                {/if}
              </RadioGroup.Item>
            {/each}
          </RadioGroup.Root>
        </div>

        <div class="grid gap-2">
          <p class="text-sm font-medium text-foreground">
            {tTheme('themeStudio.controls.iconStrokeLabel')}
          </p>
          <RadioGroup.Root
            value={themeState.iconStroke}
            aria-label={tTheme('themeStudio.controls.iconStrokeLabel')}
            class="flex flex-wrap gap-2"
            onValueChange={onIconStrokeChange}
          >
            {#each iconStrokeOptions as option (option.value)}
              <RadioGroup.Item
                value={option.value}
                title={tTheme(option.descriptionKey)}
                class={optionClass(themeState.iconStroke === option.value)}
              >
                <Sparkles
                  class="size-4 shrink-0"
                  strokeWidth={ICON_STROKE_PX[option.value]}
                  style={`stroke-width: ${ICON_STROKE_PX[option.value]};`}
                  aria-hidden="true"
                />
                <span>{tTheme(option.labelKey)}</span>
                {#if themeState.iconStroke === option.value}
                  <Check class="size-3.5 shrink-0" aria-hidden="true" />
                {/if}
              </RadioGroup.Item>
            {/each}
          </RadioGroup.Root>
        </div>
      </CardContent>
      <CardFooter class="flex flex-wrap items-center justify-between gap-3">
        <Button
          type="button"
          variant="outline"
          disabled={themeState.isDefaultStyle}
          onclick={themeState.resetThemeDefaults}
        >
          <RotateCcw class="size-4 shrink-0" aria-hidden="true" />
          {tTheme('themeStudio.packs.reset')}
        </Button>
        <Button type="button" disabled={form.processing} onclick={save}>
          {#if form.processing}
            <Loader2 class="size-4 animate-spin" aria-hidden="true" />
          {/if}
          {tTheme('themeStudio.saveThemeButton')}
        </Button>
      </CardFooter>
    </Card>

    <form
      class="grid gap-6"
      novalidate
      onsubmit={(event) => {
        event.preventDefault();
        save();
      }}
    >
      <Card>
        <CardHeader>
          <CardTitle as="h2" class="text-lg">
            {t('settings.appearance.localeSection')}
          </CardTitle>
          <CardDescription>{t('settings.appearance.localeDescription')}</CardDescription>
        </CardHeader>
        <CardContent class="grid gap-4">
          <div class="grid gap-2">
            <label
              for="appearance-locale"
              class="text-sm font-medium leading-none text-foreground"
            >
              {t('settings.appearance.language')}
            </label>
            <select
              id="appearance-locale"
              bind:value={form.locale}
              name="locale"
              class={selectClass}
              aria-invalid={form.errors.locale ? 'true' : undefined}
              aria-describedby={form.errors.locale ? 'appearance-locale-error' : undefined}
            >
              {#each localeOptions as code (code)}
                <option value={code}>
                  {localeLabel(code)}
                </option>
              {/each}
            </select>
            {#if form.errors.locale}
              <p
                id="appearance-locale-error"
                role="alert"
                class="text-sm font-medium text-destructive"
              >
                {form.errors.locale}
              </p>
            {/if}
          </div>

          <div class="grid gap-2">
            <label
              for="appearance-timezone"
              class="text-sm font-medium leading-none text-foreground"
            >
              {t('settings.appearance.timezone')}
            </label>
            <select
              id="appearance-timezone"
              bind:value={form.timezone}
              name="timezone"
              class={selectClass}
              aria-invalid={form.errors.timezone ? 'true' : undefined}
              aria-describedby={form.errors.timezone ? 'appearance-timezone-error' : undefined}
            >
              {#each timezoneOptions as zone (zone)}
                <option value={zone}>
                  {zone}
                </option>
              {/each}
            </select>
            {#if form.errors.timezone}
              <p
                id="appearance-timezone-error"
                role="alert"
                class="text-sm font-medium text-destructive"
              >
                {form.errors.timezone}
              </p>
            {/if}
          </div>
        </CardContent>
        <CardFooter class="justify-end">
          <Button type="submit" disabled={form.processing}>
            {#if form.processing}
              <Loader2 class="size-4 animate-spin" aria-hidden="true" />
            {/if}
            {t('common.save')}
          </Button>
        </CardFooter>
      </Card>
    </form>

    <Card>
      <CardHeader>
        <CardTitle as="h2" class="text-lg">{t('settings.appearance.previewTitle')}</CardTitle>
        <CardDescription>{t('settings.appearance.previewDescription')}</CardDescription>
      </CardHeader>
      <CardContent class="grid gap-3">
        <dl class="grid gap-3 text-sm sm:grid-cols-3">
          <div class="grid gap-1 rounded-lg border border-border bg-surface-subtle p-3">
            <dt class="text-muted-foreground">{t('settings.appearance.previewDate')}</dt>
            <dd class="font-medium tabular-nums text-foreground">{previewDate}</dd>
          </div>
          <div class="grid gap-1 rounded-lg border border-border bg-surface-subtle p-3">
            <dt class="text-muted-foreground">{t('settings.appearance.previewNumber')}</dt>
            <dd class="font-medium tabular-nums text-foreground">{previewNumber}</dd>
          </div>
          <div class="grid gap-1 rounded-lg border border-border bg-surface-subtle p-3">
            <dt class="text-muted-foreground">{t('settings.appearance.previewCurrency')}</dt>
            <dd class="font-medium tabular-nums text-foreground">{previewMoney}</dd>
          </div>
        </dl>
        <p class="flex flex-wrap items-center gap-1 text-xs text-muted-foreground">
          <Globe class="size-3 shrink-0" aria-hidden="true" />
          <span>{previewLocale.locale} · {previewLocale.timezone}</span>
        </p>
      </CardContent>
    </Card>
  </div>
</SettingsLayout>
