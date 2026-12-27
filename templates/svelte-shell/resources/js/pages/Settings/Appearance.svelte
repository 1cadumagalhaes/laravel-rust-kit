<script lang="ts">
  import { useForm } from '@inertiajs/svelte';
  import { RadioGroup } from 'bits-ui';
  import {
    Check,
    CircleCheck,
    Globe,
    Loader2,
    Monitor,
    Moon,
    Sun,
  } from '@lucide/svelte';
  import type { LucideIcon } from '@lucide/svelte';
  import SettingsLayout from '@/layouts/SettingsLayout.svelte';
  import Alert from '@/components/ui/Alert.svelte';
  import AlertDescription from '@/components/ui/AlertDescription.svelte';
  import AlertTitle from '@/components/ui/AlertTitle.svelte';
  import Button from '@/components/ui/Button.svelte';
  import Card from '@/components/ui/Card.svelte';
  import CardContent from '@/components/ui/CardContent.svelte';
  import CardDescription from '@/components/ui/CardDescription.svelte';
  import CardFooter from '@/components/ui/CardFooter.svelte';
  import CardHeader from '@/components/ui/CardHeader.svelte';
  import CardTitle from '@/components/ui/CardTitle.svelte';
  import { useI18n } from '@/lib/i18n.svelte';
  import { useShell } from '@/lib/shell.svelte';
  import {
    hydrateThemeFromServer,
    isThemePreset,
    useTheme,
    type ThemePresetMeta,
  } from '@/lib/theme.svelte';
  import {
    formatDate as formatDateWithLocale,
    formatMoney as formatMoneyWithLocale,
    formatNumber as formatNumberWithLocale,
  } from '@/lib/i18n';
  import { cn } from '@/lib/utils';
  import type { LocaleDto, Money } from '@/types/generated';
  import type { AppearanceSettingsPageProps, ThemePreference, ThemePreset } from '@/types/pages';

  interface ThemeOption {
    value: ThemePreference;
    label: string;
    icon: LucideIcon;
  }

  let {
    availableLocales,
    availableTimezones,
    currentTheme = null,
    currentThemePreset = null,
    status = null,
  }: AppearanceSettingsPageProps = $props();

  const shell = useShell();
  const i18n = useI18n();
  const t = i18n.t;
  const formatDate = i18n.formatDate;
  const formatNumber = i18n.formatNumber;
  const formatMoney = i18n.formatMoney;
  const statusMessage = $derived(
    status?.trim().toLowerCase() === 'appearance preferences updated.'
      ? t('settings.appearance.updated')
      : status,
  );
  const themeState = useTheme();

  // svelte-ignore state_referenced_locally
  hydrateThemeFromServer(currentTheme, currentThemePreset);

  // svelte-ignore state_referenced_locally
  const initialLocale = availableLocales.includes(shell.props.locale.locale)
    ? shell.props.locale.locale
    : (availableLocales[0] ?? shell.props.locale.locale);
  // svelte-ignore state_referenced_locally
  const initialTimezone = availableTimezones.includes(shell.props.locale.timezone)
    ? shell.props.locale.timezone
    : (availableTimezones[0] ?? shell.props.locale.timezone);
  const initialPreset: ThemePreset = isThemePreset(themeState.preset)
    ? themeState.preset
    : 'default';

  const form = useForm({
    theme: themeState.theme,
    themePreset: initialPreset,
    locale: initialLocale,
    timezone: initialTimezone,
  });

  $effect(() => {
    form.theme = themeState.theme;
    form.themePreset = themeState.preset;
  });

  const themeOptions = $derived.by<ThemeOption[]>(() => [
    { value: 'light', label: t('common.theme.light'), icon: Sun },
    { value: 'dark', label: t('common.theme.dark'), icon: Moon },
    { value: 'system', label: t('common.theme.system'), icon: Monitor },
  ]);

  const resolvedThemeLabel = $derived(
    themeState.resolvedTheme === 'dark' ? t('common.theme.dark') : t('common.theme.light'),
  );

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

  function swatchesFor(entry: ThemePresetMeta) {
    return themeState.resolvedTheme === 'dark' ? entry.dark : entry.light;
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
    themeState.setTheme(value);
  }

  function onThemeChange(value: string): void {
    if (value === 'light' || value === 'dark' || value === 'system') {
      chooseTheme(value);
    }
  }

  function choosePreset(value: ThemePreset): void {
    form.themePreset = value;
    themeState.setPreset(value);
  }

  function onPresetChange(value: string): void {
    if (isThemePreset(value)) {
      choosePreset(value);
    }
  }

  function save(): void {
    themeState.setTheme(form.theme);
    themeState.setPreset(form.themePreset);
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
        <CardTitle as="h2" class="text-lg">{t('theme.preset.modeLabel')}</CardTitle>
        <CardDescription>{t('theme.preset.modeDescription')}</CardDescription>
      </CardHeader>
      <CardContent class="grid gap-4">
        <RadioGroup.Root
          value={themeState.theme}
          aria-label={t('theme.preset.modeLabel')}
          class="grid gap-2 sm:grid-cols-3"
          onValueChange={onThemeChange}
        >
          {#each themeOptions as option (option.value)}
            {const OptionIcon = $derived(option.icon)}
            <RadioGroup.Item
              value={option.value}
              class={cn(
                'inline-flex min-h-10 items-center gap-2 rounded-md border px-3 py-2 text-start text-sm font-medium transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background',
                themeState.theme === option.value
                  ? 'border-primary bg-primary/10 text-foreground'
                  : 'border-input bg-background text-foreground hover:bg-accent hover:text-accent-foreground',
              )}
            >
              <OptionIcon class="size-4 shrink-0" aria-hidden="true" />
              <span>{option.label}</span>
              {#if themeState.theme === option.value}
                <Check class="ms-auto size-4 shrink-0" aria-hidden="true" />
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
      </CardContent>
    </Card>

    <Card>
      <CardHeader>
        <CardTitle as="h2" class="text-lg">{t('theme.preset.title')}</CardTitle>
        <CardDescription>{t('theme.preset.description')}</CardDescription>
      </CardHeader>
      <CardContent>
        <div class="preset-preview-container">
          <RadioGroup.Root
            value={themeState.preset}
            aria-label={t('theme.preset.title')}
            class="preset-preview-grid"
            onValueChange={onPresetChange}
          >
            {#each themeState.presets as entry (entry.id)}
              {const swatches = $derived(swatchesFor(entry))}
              <RadioGroup.Item
                value={entry.id}
                aria-label={t(entry.labelKey)}
                class={cn(
                  'group relative flex min-h-10 flex-col overflow-hidden rounded-xl border text-start transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background',
                  themeState.preset === entry.id
                    ? 'border-primary ring-1 ring-primary'
                    : 'border-border hover:border-input',
                )}
              >
                <span
                  class="block p-2"
                  style:background-color={swatches.background}
                  aria-hidden="true"
                >
                  <span
                    class="flex h-24 overflow-hidden rounded-lg border"
                    style:border-color={swatches.sidebarBorder}
                    style:background-color={swatches.background}
                  >
                    <span
                      class="flex w-12 shrink-0 flex-col gap-1 border-e p-1.5"
                      style:background-color={swatches.sidebar}
                      style:border-color={swatches.sidebarBorder}
                    >
                      <span
                        class="h-2.5 w-7 rounded-sm"
                        style:background-color={swatches.primary}
                      ></span>
                      <span
                        class="mt-1 h-2 w-8 rounded-sm"
                        style:background-color={swatches.sidebarAccent}
                      ></span>
                      <span class="flex items-center gap-1">
                        <span
                          class="size-1.5 shrink-0 rounded-full"
                          style:background-color={swatches.primary}
                        ></span>
                        <span
                          class="h-1.5 w-4 rounded-sm"
                          style:background-color={swatches.mutedForeground}
                          style:opacity={0.7}
                        ></span>
                      </span>
                      <span
                        class="h-1.5 w-5 rounded-sm"
                        style:background-color={swatches.mutedForeground}
                        style:opacity={0.4}
                      ></span>
                    </span>
                    <span class="flex min-w-0 flex-1 flex-col gap-1.5 p-1.5">
                      <span
                        class="h-1.5 w-9 rounded-sm"
                        style:background-color={swatches.foreground}
                        style:opacity={0.7}
                      ></span>
                      <span
                        class="flex flex-1 flex-col gap-1 rounded-md border p-1.5"
                        style:background-color={swatches.card}
                        style:border-color={swatches.sidebarBorder}
                      >
                        <span
                          class="h-1.5 w-7 rounded-sm"
                          style:background-color={swatches.foreground}
                          style:opacity={0.45}
                        ></span>
                        <span
                          class="h-2 w-9 rounded-sm"
                          style:background-color={swatches.primary}
                        ></span>
                        <span
                          class="mt-auto h-1.5 w-10 rounded-sm"
                          style:background-color={swatches.mutedForeground}
                          style:opacity={0.35}
                        ></span>
                      </span>
                    </span>
                  </span>
                </span>
                <span class="flex items-start gap-2 border-t border-border p-2.5">
                  <span class="grid min-w-0 flex-1 gap-0.5">
                    <span class="text-sm font-semibold leading-tight text-foreground">
                      {t(entry.labelKey)}
                    </span>
                    <span class="text-xs leading-snug text-muted-foreground">
                      {t(entry.descriptionKey)}
                    </span>
                  </span>
                </span>
                {#if themeState.preset === entry.id}
                  <span
                    class="absolute end-3 top-3 flex size-5 items-center justify-center rounded-full bg-primary text-primary-foreground shadow-sm"
                  >
                    <Check class="size-3" aria-hidden="true" />
                  </span>
                {/if}
              </RadioGroup.Item>
            {/each}
          </RadioGroup.Root>
        </div>
      </CardContent>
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
