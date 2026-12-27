import { useEffect } from 'react';
import { Head, useForm } from '@inertiajs/react';
import type { LucideIcon } from 'lucide-react';
import { Check, CircleCheck, Globe, Loader2, Monitor, Moon, Sun } from 'lucide-react';
import {
  Alert,
  AlertDescription,
  AlertTitle,
  Button,
  Card,
  CardContent,
  CardDescription,
  CardFooter,
  CardHeader,
  CardTitle,
  Label,
  RadioGroup,
  RadioGroupItem,
} from '@/components/ui';
import { useI18n } from '@/hooks/useI18n';
import { useShell } from '@/hooks/useShell';
import {
  hydrateThemeFromServer,
  isThemePreset,
  useTheme,
  type ThemePresetMeta,
} from '@/hooks/useTheme';
import {
  formatDate as formatDateWithLocale,
  formatMoney as formatMoneyWithLocale,
  formatNumber as formatNumberWithLocale,
} from '@/lib/i18n';
import { cn } from '@/lib/utils';
import SettingsLayout from '@/layouts/SettingsLayout';
import type { LocaleDto, Money } from '@/types/generated';
import type {
  AppearanceSettingsPageProps,
  ThemePreference,
  ThemePreset,
} from '@/types/pages';

interface ThemeOption {
  value: ThemePreference;
  label: string;
  icon: LucideIcon;
}

interface AppearanceFormData {
  theme: ThemePreference;
  themePreset: ThemePreset;
  locale: string;
  timezone: string;
}

const PREVIEW_DATE = '2026-12-19T14:30:00Z';
const PREVIEW_NUMBER = 1234567.89;
const PREVIEW_MONEY: Money = { minorUnits: 123456, currency: 'BRL' };

const SELECT_CLASS =
  'flex min-h-10 w-full rounded-md border border-input bg-background px-3 py-2 text-base text-foreground shadow-sm transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background disabled:cursor-not-allowed disabled:opacity-50 aria-[invalid=true]:border-destructive md:text-sm';

export default function Appearance(props: AppearanceSettingsPageProps) {
  const { shell } = useShell();
  const { t, locale, formatDate, formatNumber, formatMoney } = useI18n();

  useEffect(() => {
    hydrateThemeFromServer(props.currentTheme, props.currentThemePreset);
  }, [props.currentTheme, props.currentThemePreset]);

  const { theme, preset, presets, resolvedTheme, setTheme, setPreset } = useTheme();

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
  const initialPreset: ThemePreset = isThemePreset(preset) ? preset : 'default';

  const form = useForm<AppearanceFormData>({
    theme,
    themePreset: initialPreset,
    locale: initialLocale,
    timezone: initialTimezone,
  });

  useEffect(() => {
    const nextPreset: ThemePreset = isThemePreset(preset) ? preset : 'default';
    form.setData((previous: AppearanceFormData) => {
      if (previous.theme === theme && previous.themePreset === nextPreset) {
        return previous;
      }
      return { ...previous, theme, themePreset: nextPreset };
    });
  }, [theme, preset]);

  const themeOptions: ThemeOption[] = [
    { value: 'light', label: t('common.theme.light'), icon: Sun },
    { value: 'dark', label: t('common.theme.dark'), icon: Moon },
    { value: 'system', label: t('common.theme.system'), icon: Monitor },
  ];

  const resolvedThemeLabel =
    resolvedTheme === 'dark' ? t('common.theme.dark') : t('common.theme.light');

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

  function swatchesFor(entry: ThemePresetMeta) {
    return resolvedTheme === 'dark' ? entry.dark : entry.light;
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
    form.setData('theme', value);
    setTheme(value);
  }

  function onThemeChange(value: string): void {
    if (value === 'light' || value === 'dark' || value === 'system') {
      chooseTheme(value);
    }
  }

  function choosePreset(value: ThemePreset): void {
    form.setData('themePreset', value);
    setPreset(value);
  }

  function onPresetChange(value: string): void {
    if (isThemePreset(value)) {
      choosePreset(value);
    }
  }

  function save(): void {
    setTheme(form.data.theme);
    setPreset(form.data.themePreset);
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
            <CardTitle as="h2" className="text-lg">
              {t('theme.preset.modeLabel')}
            </CardTitle>
            <CardDescription>{t('theme.preset.modeDescription')}</CardDescription>
          </CardHeader>
          <CardContent className="grid gap-4">
            <RadioGroup
              value={theme}
              aria-label={t('theme.preset.modeLabel')}
              className="grid gap-2 sm:grid-cols-3"
              onValueChange={onThemeChange}
            >
              {themeOptions.map((option) => {
                const OptionIcon = option.icon;
                const selected = theme === option.value;
                return (
                  <label
                    key={option.value}
                    className={cn(
                      'inline-flex min-h-10 cursor-pointer items-center gap-2 rounded-md border px-3 py-2 text-start text-sm font-medium transition-colors focus-within:outline-none focus-within:ring-2 focus-within:ring-ring focus-within:ring-offset-2 focus-within:ring-offset-background',
                      selected
                        ? 'border-primary bg-primary/10 text-foreground'
                        : 'border-input bg-background text-foreground hover:bg-accent hover:text-accent-foreground',
                    )}
                  >
                    <RadioGroupItem
                      value={option.value}
                      className="sr-only"
                      aria-label={option.label}
                    />
                    <OptionIcon className="size-4 shrink-0" aria-hidden="true" />
                    <span>{option.label}</span>
                    {selected ? (
                      <Check className="ms-auto size-4 shrink-0" aria-hidden="true" />
                    ) : null}
                  </label>
                );
              })}
            </RadioGroup>
            {theme === 'system' ? (
              <p className="flex items-center gap-2 text-sm text-muted-foreground">
                <ResolvedThemeIcon className="size-4 shrink-0" aria-hidden="true" />
                <span>{t('common.theme.current', { theme: resolvedThemeLabel })}</span>
              </p>
            ) : null}
          </CardContent>
        </Card>

        <Card>
          <CardHeader>
            <CardTitle as="h2" className="text-lg">
              {t('theme.preset.title')}
            </CardTitle>
            <CardDescription>{t('theme.preset.description')}</CardDescription>
          </CardHeader>
          <CardContent>
            <div className="preset-preview-container">
              <RadioGroup
                value={preset}
                aria-label={t('theme.preset.title')}
                className="preset-preview-grid"
                onValueChange={onPresetChange}
              >
                {presets.map((entry) => {
                  const swatches = swatchesFor(entry);
                  const selected = preset === entry.id;
                  return (
                    <label
                      key={entry.id}
                      className={cn(
                        'group relative flex min-h-10 cursor-pointer flex-col overflow-hidden rounded-xl border text-start transition-colors focus-within:outline-none focus-within:ring-2 focus-within:ring-ring focus-within:ring-offset-2 focus-within:ring-offset-background',
                        selected
                          ? 'border-primary ring-1 ring-primary'
                          : 'border-border hover:border-input',
                      )}
                    >
                      <RadioGroupItem
                        value={entry.id}
                        aria-label={t(entry.labelKey)}
                        className="sr-only"
                      />
                      <span
                        className="block p-2"
                        style={{ backgroundColor: swatches.background }}
                        aria-hidden="true"
                      >
                        <span
                          className="flex h-24 overflow-hidden rounded-lg border"
                          style={{
                            borderColor: swatches.sidebarBorder,
                            backgroundColor: swatches.background,
                          }}
                        >
                          <span
                            className="flex w-12 shrink-0 flex-col gap-1 border-e p-1.5"
                            style={{
                              backgroundColor: swatches.sidebar,
                              borderColor: swatches.sidebarBorder,
                            }}
                          >
                            <span
                              className="h-2.5 w-7 rounded-sm"
                              style={{ backgroundColor: swatches.primary }}
                            />
                            <span
                              className="mt-1 h-2 w-8 rounded-sm"
                              style={{ backgroundColor: swatches.sidebarAccent }}
                            />
                            <span className="flex items-center gap-1">
                              <span
                                className="size-1.5 shrink-0 rounded-full"
                                style={{ backgroundColor: swatches.primary }}
                              />
                              <span
                                className="h-1.5 w-4 rounded-sm"
                                style={{
                                  backgroundColor: swatches.mutedForeground,
                                  opacity: 0.7,
                                }}
                              />
                            </span>
                            <span
                              className="h-1.5 w-5 rounded-sm"
                              style={{
                                backgroundColor: swatches.mutedForeground,
                                opacity: 0.4,
                              }}
                            />
                          </span>
                          <span className="flex min-w-0 flex-1 flex-col gap-1.5 p-1.5">
                            <span
                              className="h-1.5 w-9 rounded-sm"
                              style={{
                                backgroundColor: swatches.foreground,
                                opacity: 0.7,
                              }}
                            />
                            <span
                              className="flex flex-1 flex-col gap-1 rounded-md border p-1.5"
                              style={{
                                backgroundColor: swatches.card,
                                borderColor: swatches.sidebarBorder,
                              }}
                            >
                              <span
                                className="h-1.5 w-7 rounded-sm"
                                style={{
                                  backgroundColor: swatches.foreground,
                                  opacity: 0.45,
                                }}
                              />
                              <span
                                className="h-2 w-9 rounded-sm"
                                style={{ backgroundColor: swatches.primary }}
                              />
                              <span
                                className="mt-auto h-1.5 w-10 rounded-sm"
                                style={{
                                  backgroundColor: swatches.mutedForeground,
                                  opacity: 0.35,
                                }}
                              />
                            </span>
                          </span>
                        </span>
                      </span>
                      <span className="flex items-start gap-2 border-t border-border p-2.5">
                        <span className="grid min-w-0 flex-1 gap-0.5">
                          <span className="text-sm font-semibold leading-tight text-foreground">
                            {t(entry.labelKey)}
                          </span>
                          <span className="text-xs leading-snug text-muted-foreground">
                            {t(entry.descriptionKey)}
                          </span>
                        </span>
                      </span>
                      {selected ? (
                        <span className="absolute end-3 top-3 flex size-5 items-center justify-center rounded-full bg-primary text-primary-foreground shadow-sm">
                          <Check className="size-3" aria-hidden="true" />
                        </span>
                      ) : null}
                    </label>
                  );
                })}
              </RadioGroup>
            </div>
          </CardContent>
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
