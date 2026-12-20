import { useState } from 'react';
import { Head, router, useForm } from '@inertiajs/react';
import {
  ArrowLeft,
  ArrowRight,
  Building2,
  Check,
  CircleCheck,
  FolderPlus,
  Loader2,
  Mail,
  Monitor,
  Moon,
  Palette,
  Sun,
  UserRound,
  type LucideIcon,
} from 'lucide-react';
import {
  Alert,
  AlertDescription,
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
  RadioGroup,
  RadioGroupItem,
  Select,
  type SelectOption,
} from '@/components/ui';
import { useI18n } from '@/hooks/useI18n';
import { useShell } from '@/hooks/useShell';
import { isThemePreset, useTheme, type ThemePresetMeta } from '@/hooks/useTheme';
import AppLayout from '@/layouts/AppLayout';
import { cn } from '@/lib/utils';
import type { OnboardingPageProps, ThemePreference, ThemePreset } from '@/types/pages';

const STEP_STORAGE_KEY = 'react-shell:onboarding-step';
const COMPLETED_STORAGE_KEY = 'react-shell:onboarding-completed';
const TOTAL_STEPS = 4;

const SELECT_CLASS =
  'flex min-h-10 w-full rounded-md border border-input bg-background px-3 py-2 text-base text-foreground shadow-sm transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background disabled:cursor-not-allowed disabled:opacity-50 aria-[invalid=true]:border-destructive md:text-sm';

interface StepMeta {
  id: number;
  title: string;
  description: string;
  icon: LucideIcon;
}

interface ThemeOption {
  value: ThemePreference;
  label: string;
  icon: LucideIcon;
}

function readStoredStep(): number {
  if (typeof window === 'undefined' || typeof window.sessionStorage === 'undefined') {
    return 1;
  }
  try {
    const raw = window.sessionStorage.getItem(STEP_STORAGE_KEY);
    const parsed = raw ? Number.parseInt(raw, 10) : 1;
    return Number.isFinite(parsed) && parsed >= 1 && parsed <= TOTAL_STEPS ? parsed : 1;
  } catch {
    return 1;
  }
}

function writeStoredStep(next: number): void {
  if (typeof window === 'undefined' || typeof window.sessionStorage === 'undefined') {
    return;
  }
  try {
    window.sessionStorage.setItem(STEP_STORAGE_KEY, String(next));
  } catch {
    /* Storage can be blocked in private contexts. */
  }
}

function markOnboardingCompleted(): void {
  if (typeof window === 'undefined' || typeof window.localStorage === 'undefined') {
    return;
  }
  try {
    window.localStorage.setItem(COMPLETED_STORAGE_KEY, 'true');
  } catch {
    /* Storage can be blocked in private contexts. */
  }
}

function localeLabel(code: string): string {
  try {
    const displayNames = new Intl.DisplayNames([code], { type: 'language' });
    const label = displayNames.of(code);
    if (label) {
      return label.charAt(0).toUpperCase() + label.slice(1);
    }
  } catch {
    /* Fall back to raw locale tag. */
  }
  return code;
}

export default function Onboarding(props: OnboardingPageProps) {
  const { t } = useI18n();
  const { accounts, shell } = useShell();
  const { theme, preset, presets, resolvedTheme, setTheme, setPreset } = useTheme();

  const [currentStep, setCurrentStep] = useState<number>(() => readStoredStep());
  const [profileSaved, setProfileSaved] = useState(false);
  const [appearanceSaved, setAppearanceSaved] = useState(false);
  const [projectSaved, setProjectSaved] = useState(false);
  const [inviteSaved, setInviteSaved] = useState(false);

  function goToStep(step: number): void {
    const clamped = Math.min(TOTAL_STEPS, Math.max(1, step));
    setCurrentStep(clamped);
    writeStoredStep(clamped);
  }

  const initialLocale = props.availableLocales.includes(shell.locale.locale)
    ? shell.locale.locale
    : (props.availableLocales[0] ?? shell.locale.locale);

  const initialTimezone = props.availableTimezones.includes(shell.locale.timezone)
    ? shell.locale.timezone
    : (props.availableTimezones[0] ?? shell.locale.timezone);

  const profileForm = useForm({
    name: props.user.name,
    email: props.user.email,
  });

  const [selectedLocale, setSelectedLocale] = useState(initialLocale);
  const [selectedTimezone, setSelectedTimezone] = useState(initialTimezone);

  const orgForm = useForm({
    name: '',
    slug: '',
  });

  const appearanceForm = useForm({
    theme: theme as ThemePreference,
    themePreset: (isThemePreset(preset) ? preset : 'default') as ThemePreset,
    locale: initialLocale,
    timezone: initialTimezone,
  });

  const projectForm = useForm({
    name: '',
    description: '',
  });

  const inviteForm = useForm({
    email: '',
    role: 'member',
  });

  const steps: StepMeta[] = [
    {
      id: 1,
      title: t('onboarding.steps.profileTitle'),
      description: t('onboarding.steps.profileDescription'),
      icon: UserRound,
    },
    {
      id: 2,
      title: t('onboarding.steps.workspaceTitle'),
      description: t('onboarding.steps.workspaceDescription'),
      icon: Building2,
    },
    {
      id: 3,
      title: t('onboarding.steps.appearanceTitle'),
      description: t('onboarding.steps.appearanceDescription'),
      icon: Palette,
    },
    {
      id: 4,
      title: t('onboarding.steps.projectTitle'),
      description: t('onboarding.steps.projectDescription'),
      icon: FolderPlus,
    },
  ];

  const activeStepMeta = steps[currentStep - 1] ?? steps[0]!;
  const ActiveStepIcon = activeStepMeta.icon;

  const orgCount = Math.max(
    props.hasOrganization ? 1 : 0,
    accounts.filter((account) => account.kind === 'organization').length,
  );

  const themeOptions: ThemeOption[] = [
    { value: 'light', label: t('common.theme.light'), icon: Sun },
    { value: 'dark', label: t('common.theme.dark'), icon: Moon },
    { value: 'system', label: t('common.theme.system'), icon: Monitor },
  ];

  const inviteRoleOptions: SelectOption[] = [
    { value: 'admin', label: t('org.role.admin') },
    { value: 'member', label: t('org.role.member') },
  ];

  function swatchesFor(entry: ThemePresetMeta) {
    return resolvedTheme === 'dark' ? entry.dark : entry.light;
  }

  function chooseTheme(value: string): void {
    if (value === 'light' || value === 'dark' || value === 'system') {
      appearanceForm.setData('theme', value);
      setTheme(value);
    }
  }

  function choosePreset(value: string): void {
    if (isThemePreset(value)) {
      appearanceForm.setData('themePreset', value);
      setPreset(value);
    }
  }

  function saveProfileAndContinue(): void {
    setProfileSaved(false);
    appearanceForm.setData((data) => ({
      ...data,
      locale: selectedLocale,
      timezone: selectedTimezone,
    }));
    profileForm.post('/settings/profile', {
      preserveScroll: true,
      preserveState: true,
      onSuccess: () => {
        setProfileSaved(true);
        goToStep(2);
      },
    });
  }

  function createOrganization(): void {
    orgForm.post('/organizations', {
      preserveScroll: true,
      preserveState: true,
      onSuccess: () => {
        orgForm.reset();
        goToStep(3);
      },
    });
  }

  function saveAppearanceAndContinue(): void {
    setAppearanceSaved(false);
    const nextPreset: ThemePreset = isThemePreset(preset) ? preset : 'default';
    const payload = {
      theme: theme as ThemePreference,
      themePreset: nextPreset,
      locale: selectedLocale,
      timezone: selectedTimezone,
    };
    appearanceForm.setData((data) => ({
      ...data,
      ...payload,
    }));
    appearanceForm.transform(() => payload);
    setTheme(theme);
    setPreset(nextPreset);
    appearanceForm.post('/settings/appearance', {
      preserveScroll: true,
      preserveState: true,
      onSuccess: () => {
        setAppearanceSaved(true);
        goToStep(4);
      },
    });
  }

  function createProject(): void {
    setProjectSaved(false);
    projectForm.post('/projects', {
      preserveScroll: true,
      preserveState: true,
      onSuccess: () => {
        setProjectSaved(true);
        projectForm.reset();
      },
    });
  }

  function sendInvite(): void {
    setInviteSaved(false);
    inviteForm.post('/organizations/invitations', {
      preserveScroll: true,
      preserveState: true,
      onSuccess: () => {
        setInviteSaved(true);
        inviteForm.reset('email');
      },
    });
  }

  function finishOnboarding(): void {
    markOnboardingCompleted();
    writeStoredStep(1);
    router.visit('/dashboard');
  }

  return (
    <AppLayout>
      <Head title={t('onboarding.title')} />

      <div className="mx-auto grid w-full max-w-3xl gap-6">
        <header className="grid gap-2">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <h1 className="text-2xl font-semibold tracking-tight text-foreground">
              {t('onboarding.title')}
            </h1>
            <Badge variant="secondary" className="tabular-nums">
              {t('onboarding.stepOf', { current: currentStep, total: TOTAL_STEPS })}
            </Badge>
          </div>
          <p className="text-sm text-muted-foreground">{t('onboarding.description')}</p>
        </header>

        <nav aria-label={t('onboarding.title')}>
          <ol className="grid grid-cols-2 gap-2 sm:grid-cols-4">
            {steps.map((step) => {
              const done = currentStep > step.id;
              return (
                <li key={step.id}>
                  <button
                    type="button"
                    aria-current={currentStep === step.id ? 'step' : undefined}
                    className={cn(
                      'flex min-h-12 w-full items-center gap-2 rounded-lg border px-3 py-2 text-start text-xs font-medium transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring',
                      currentStep === step.id
                        ? 'border-primary bg-primary/10 text-foreground'
                        : done
                          ? 'border-success/40 bg-card text-foreground hover:bg-accent/40'
                          : 'border-border bg-card text-muted-foreground hover:bg-accent/40',
                    )}
                    onClick={() => goToStep(step.id)}
                  >
                    <span
                      className={cn(
                        'flex size-6 shrink-0 items-center justify-center rounded-full text-[11px] font-semibold tabular-nums',
                        currentStep === step.id
                          ? 'bg-primary text-primary-foreground'
                          : done
                            ? 'bg-success text-success-foreground'
                            : 'bg-muted text-muted-foreground',
                      )}
                      aria-hidden="true"
                    >
                      {done ? <Check className="size-3.5" /> : <span>{step.id}</span>}
                    </span>
                    <span className="truncate">{step.title}</span>
                  </button>
                </li>
              );
            })}
          </ol>
        </nav>

        <Card>
          <CardHeader>
            <div className="flex items-center gap-2">
              <span
                className="flex size-8 shrink-0 items-center justify-center rounded-lg bg-primary/10 text-primary"
                aria-hidden="true"
              >
                <ActiveStepIcon className="size-4" />
              </span>
              <div className="grid gap-0.5">
                <CardTitle as="h2" className="text-lg">
                  {activeStepMeta.title}
                </CardTitle>
                <CardDescription>{activeStepMeta.description}</CardDescription>
              </div>
            </div>
          </CardHeader>

          {/* Step 1: Profile & Locale */}
          {currentStep === 1 ? (
            <form
              noValidate
              onSubmit={(event) => {
                event.preventDefault();
                saveProfileAndContinue();
              }}
            >
              <CardContent className="grid gap-4">
                {profileSaved ? (
                  <Alert variant="success" role="status" aria-live="polite">
                    <CircleCheck
                      className="mt-0.5 size-4 shrink-0 text-success"
                      aria-hidden="true"
                    />
                    <AlertDescription>{t('onboarding.profile.saved')}</AlertDescription>
                  </Alert>
                ) : null}

                <div className="grid gap-1.5">
                  <Label htmlFor="onboarding-name">{t('onboarding.profile.nameLabel')}</Label>
                  <Input
                    id="onboarding-name"
                    value={profileForm.data.name}
                    onChange={(event) => profileForm.setData('name', event.target.value)}
                    type="text"
                    autoComplete="name"
                    required
                    aria-invalid={profileForm.errors.name ? 'true' : undefined}
                    aria-describedby={
                      profileForm.errors.name ? 'onboarding-name-error' : undefined
                    }
                  />
                  {profileForm.errors.name ? (
                    <p
                      id="onboarding-name-error"
                      role="alert"
                      className="text-xs font-medium text-destructive"
                    >
                      {profileForm.errors.name}
                    </p>
                  ) : null}
                </div>

                <div className="grid gap-1.5">
                  <Label htmlFor="onboarding-email">{t('onboarding.profile.emailLabel')}</Label>
                  <Input
                    id="onboarding-email"
                    value={profileForm.data.email}
                    type="email"
                    disabled
                    onChange={() => undefined}
                  />
                </div>

                <div className="grid gap-4 sm:grid-cols-2">
                  <div className="grid gap-1.5">
                    <Label htmlFor="onboarding-locale">
                      {t('onboarding.profile.localeLabel')}
                    </Label>
                    <select
                      id="onboarding-locale"
                      className={SELECT_CLASS}
                      value={selectedLocale}
                      onChange={(event) => setSelectedLocale(event.target.value)}
                    >
                      {props.availableLocales.map((code) => (
                        <option key={code} value={code}>
                          {localeLabel(code)}
                        </option>
                      ))}
                    </select>
                  </div>

                  <div className="grid gap-1.5">
                    <Label htmlFor="onboarding-timezone">
                      {t('onboarding.profile.timezoneLabel')}
                    </Label>
                    <select
                      id="onboarding-timezone"
                      className={SELECT_CLASS}
                      value={selectedTimezone}
                      onChange={(event) => setSelectedTimezone(event.target.value)}
                    >
                      {props.availableTimezones.map((zone) => (
                        <option key={zone} value={zone}>
                          {zone}
                        </option>
                      ))}
                    </select>
                  </div>
                </div>
              </CardContent>

              <CardFooter className="flex flex-wrap items-center justify-between gap-2 pt-2">
                <Button type="button" variant="ghost" onClick={() => goToStep(2)}>
                  {t('onboarding.skip')}
                </Button>
                <Button type="submit" disabled={profileForm.processing}>
                  {profileForm.processing ? (
                    <Loader2 className="size-4 shrink-0 animate-spin" aria-hidden="true" />
                  ) : null}
                  {t('onboarding.saveAndContinue')}
                  <ArrowRight className="size-4 shrink-0" aria-hidden="true" />
                </Button>
              </CardFooter>
            </form>
          ) : currentStep === 2 ? (
            <>
              <CardContent className="grid gap-4">
                {props.hasOrganization ? (
                  <Alert variant="info" role="status">
                    <AlertDescription>
                      {t('onboarding.workspace.hasOrgNotice', { count: orgCount })}
                    </AlertDescription>
                  </Alert>
                ) : null}

                {props.canCreateOrganization ? (
                  <form
                    className="grid gap-4"
                    noValidate
                    onSubmit={(event) => {
                      event.preventDefault();
                      createOrganization();
                    }}
                  >
                    <div className="grid gap-1.5">
                      <Label htmlFor="onboarding-org-name">
                        {t('onboarding.workspace.orgNameLabel')}
                      </Label>
                      <Input
                        id="onboarding-org-name"
                        value={orgForm.data.name}
                        onChange={(event) => orgForm.setData('name', event.target.value)}
                        type="text"
                        placeholder={t('onboarding.workspace.orgNamePlaceholder')}
                        aria-invalid={orgForm.errors.name ? 'true' : undefined}
                        aria-describedby={
                          orgForm.errors.name ? 'onboarding-org-name-error' : undefined
                        }
                      />
                      {orgForm.errors.name ? (
                        <p
                          id="onboarding-org-name-error"
                          role="alert"
                          className="text-xs font-medium text-destructive"
                        >
                          {orgForm.errors.name}
                        </p>
                      ) : null}
                    </div>

                    <div className="grid gap-1.5">
                      <Label htmlFor="onboarding-org-slug">
                        {t('onboarding.workspace.orgSlugLabel')}
                      </Label>
                      <Input
                        id="onboarding-org-slug"
                        value={orgForm.data.slug}
                        onChange={(event) => orgForm.setData('slug', event.target.value)}
                        type="text"
                        placeholder={t('onboarding.workspace.orgSlugPlaceholder')}
                        aria-invalid={orgForm.errors.slug ? 'true' : undefined}
                        aria-describedby={
                          orgForm.errors.slug ? 'onboarding-org-slug-error' : undefined
                        }
                      />
                      {orgForm.errors.slug ? (
                        <p
                          id="onboarding-org-slug-error"
                          role="alert"
                          className="text-xs font-medium text-destructive"
                        >
                          {orgForm.errors.slug}
                        </p>
                      ) : null}
                    </div>

                    <div>
                      <Button
                        type="submit"
                        disabled={orgForm.processing || orgForm.data.name.trim() === ''}
                      >
                        {orgForm.processing ? (
                          <Loader2
                            className="size-4 shrink-0 animate-spin"
                            aria-hidden="true"
                          />
                        ) : (
                          <Building2 className="size-4 shrink-0" aria-hidden="true" />
                        )}
                        {t('onboarding.workspace.createOrg')}
                      </Button>
                    </div>
                  </form>
                ) : (
                  <div className="grid gap-2 rounded-lg border border-border bg-muted/30 p-4 text-sm text-muted-foreground">
                    <p>{t('onboarding.workspace.personalHint')}</p>
                    <p className="text-xs">{t('onboarding.workspace.skipHint')}</p>
                  </div>
                )}

                {props.canCreateOrganization ? (
                  <p className="text-xs text-muted-foreground">
                    {t('onboarding.workspace.skipHint')}
                  </p>
                ) : null}
              </CardContent>

              <CardFooter className="flex flex-wrap items-center justify-between gap-2 pt-2">
                <Button type="button" variant="outline" onClick={() => goToStep(1)}>
                  <ArrowLeft className="size-4 shrink-0" aria-hidden="true" />
                  {t('onboarding.back')}
                </Button>
                <div className="flex flex-wrap items-center gap-2">
                  <Button type="button" variant="ghost" onClick={() => goToStep(3)}>
                    {t('onboarding.skip')}
                  </Button>
                  <Button type="button" onClick={() => goToStep(3)}>
                    {t('onboarding.next')}
                    <ArrowRight className="size-4 shrink-0" aria-hidden="true" />
                  </Button>
                </div>
              </CardFooter>
            </>
          ) : currentStep === 3 ? (
            <form
              noValidate
              onSubmit={(event) => {
                event.preventDefault();
                saveAppearanceAndContinue();
              }}
            >
              <CardContent className="grid gap-5">
                {appearanceSaved ? (
                  <Alert variant="success" role="status" aria-live="polite">
                    <CircleCheck
                      className="mt-0.5 size-4 shrink-0 text-success"
                      aria-hidden="true"
                    />
                    <AlertDescription>{t('onboarding.appearance.saved')}</AlertDescription>
                  </Alert>
                ) : null}

                <div className="grid gap-2">
                  <p className="text-sm font-medium text-foreground">
                    {t('onboarding.appearance.modeLabel')}
                  </p>
                  <RadioGroup
                    value={theme}
                    aria-label={t('onboarding.appearance.modeLabel')}
                    className="grid gap-2 sm:grid-cols-3"
                    onValueChange={chooseTheme}
                  >
                    {themeOptions.map((option) => {
                      const OptionIcon = option.icon;
                      const selected = theme === option.value;
                      return (
                        <label
                          key={option.value}
                          className={cn(
                            'inline-flex min-h-10 cursor-pointer items-center gap-2 rounded-md border px-3 py-2 text-start text-sm font-medium transition-colors focus-within:outline-none focus-within:ring-2 focus-within:ring-ring',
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
                </div>

                <div className="grid gap-2">
                  <p className="text-sm font-medium text-foreground">
                    {t('onboarding.appearance.presetLabel')}
                  </p>
                  <RadioGroup
                    value={preset}
                    aria-label={t('onboarding.appearance.presetLabel')}
                    className="grid grid-cols-2 gap-2.5 sm:grid-cols-5"
                    onValueChange={choosePreset}
                  >
                    {presets.map((entry) => {
                      const swatches = swatchesFor(entry);
                      const selected = preset === entry.id;
                      return (
                        <label
                          key={entry.id}
                          className={cn(
                            'relative flex min-h-16 cursor-pointer flex-col justify-between gap-2 rounded-xl border p-2.5 text-start transition-colors focus-within:outline-none focus-within:ring-2 focus-within:ring-ring',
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
                          <div className="flex items-center gap-1" aria-hidden="true">
                            <span
                              className="size-4 rounded-full border border-border/50"
                              style={{ backgroundColor: swatches.primary }}
                            />
                            <span
                              className="size-4 rounded-full border border-border/50"
                              style={{ backgroundColor: swatches.sidebar }}
                            />
                            <span
                              className="size-4 rounded-full border border-border/50"
                              style={{ backgroundColor: swatches.background }}
                            />
                          </div>
                          <span className="text-xs font-semibold text-foreground">
                            {t(entry.labelKey)}
                          </span>
                          {selected ? (
                            <span
                              className="absolute end-2 top-2 flex size-4 items-center justify-center rounded-full bg-primary text-primary-foreground"
                              aria-hidden="true"
                            >
                              <Check className="size-2.5" />
                            </span>
                          ) : null}
                        </label>
                      );
                    })}
                  </RadioGroup>
                </div>
              </CardContent>

              <CardFooter className="flex flex-wrap items-center justify-between gap-2 pt-2">
                <Button type="button" variant="outline" onClick={() => goToStep(2)}>
                  <ArrowLeft className="size-4 shrink-0" aria-hidden="true" />
                  {t('onboarding.back')}
                </Button>
                <div className="flex flex-wrap items-center gap-2">
                  <Button type="button" variant="ghost" onClick={() => goToStep(4)}>
                    {t('onboarding.skip')}
                  </Button>
                  <Button type="submit" disabled={appearanceForm.processing}>
                    {appearanceForm.processing ? (
                      <Loader2 className="size-4 shrink-0 animate-spin" aria-hidden="true" />
                    ) : null}
                    {t('onboarding.appearance.saveAppearance')}
                    <ArrowRight className="size-4 shrink-0" aria-hidden="true" />
                  </Button>
                </div>
              </CardFooter>
            </form>
          ) : (
            <>
              <CardContent className="grid gap-6">
                {props.projectsCount > 0 ? (
                  <Alert variant="info" role="status">
                    <AlertDescription>
                      {t('onboarding.project.projectCountHint', { count: props.projectsCount })}
                    </AlertDescription>
                  </Alert>
                ) : null}

                {projectSaved ? (
                  <Alert variant="success" role="status" aria-live="polite">
                    <CircleCheck
                      className="mt-0.5 size-4 shrink-0 text-success"
                      aria-hidden="true"
                    />
                    <AlertDescription>{t('onboarding.project.projectCreated')}</AlertDescription>
                  </Alert>
                ) : null}

                {props.canCreateProjects ? (
                  <form
                    className="grid gap-4"
                    noValidate
                    onSubmit={(event) => {
                      event.preventDefault();
                      createProject();
                    }}
                  >
                    <div className="grid gap-1.5">
                      <Label htmlFor="onboarding-project-name">
                        {t('onboarding.project.projectNameLabel')}
                      </Label>
                      <Input
                        id="onboarding-project-name"
                        value={projectForm.data.name}
                        onChange={(event) => projectForm.setData('name', event.target.value)}
                        type="text"
                        placeholder={t('onboarding.project.projectNamePlaceholder')}
                        aria-invalid={projectForm.errors.name ? 'true' : undefined}
                        aria-describedby={
                          projectForm.errors.name
                            ? 'onboarding-project-name-error'
                            : undefined
                        }
                      />
                      {projectForm.errors.name ? (
                        <p
                          id="onboarding-project-name-error"
                          role="alert"
                          className="text-xs font-medium text-destructive"
                        >
                          {projectForm.errors.name}
                        </p>
                      ) : null}
                    </div>

                    <div className="grid gap-1.5">
                      <Label htmlFor="onboarding-project-desc">
                        {t('onboarding.project.projectDescLabel')}
                      </Label>
                      <Input
                        id="onboarding-project-desc"
                        value={projectForm.data.description}
                        onChange={(event) =>
                          projectForm.setData('description', event.target.value)
                        }
                        type="text"
                        placeholder={t('onboarding.project.projectDescPlaceholder')}
                      />
                    </div>

                    <div>
                      <Button
                        type="submit"
                        disabled={
                          projectForm.processing || projectForm.data.name.trim() === ''
                        }
                      >
                        {projectForm.processing ? (
                          <Loader2
                            className="size-4 shrink-0 animate-spin"
                            aria-hidden="true"
                          />
                        ) : (
                          <FolderPlus className="size-4 shrink-0" aria-hidden="true" />
                        )}
                        {t('onboarding.project.createProject')}
                      </Button>
                    </div>
                  </form>
                ) : null}

                <div className="grid gap-3 border-t border-border pt-5">
                  <div className="flex items-center gap-2">
                    <Mail className="size-4 shrink-0 text-muted-foreground" aria-hidden="true" />
                    <h3 className="text-sm font-semibold text-foreground">
                      {t('onboarding.project.inviteTitle')}
                    </h3>
                  </div>

                  {inviteSaved ? (
                    <Alert variant="success" role="status" aria-live="polite">
                      <AlertDescription>{t('onboarding.project.inviteSent')}</AlertDescription>
                    </Alert>
                  ) : null}

                  {props.canInviteMembers ? (
                    <form
                      className="grid gap-3 sm:grid-cols-[1fr_10rem_auto] sm:items-end"
                      noValidate
                      onSubmit={(event) => {
                        event.preventDefault();
                        sendInvite();
                      }}
                    >
                      <div className="grid gap-1.5">
                        <Label htmlFor="onboarding-invite-email">
                          {t('onboarding.project.inviteEmailLabel')}
                        </Label>
                        <Input
                          id="onboarding-invite-email"
                          value={inviteForm.data.email}
                          onChange={(event) =>
                            inviteForm.setData('email', event.target.value)
                          }
                          type="email"
                          inputMode="email"
                          aria-invalid={inviteForm.errors.email ? 'true' : undefined}
                          aria-describedby={
                            inviteForm.errors.email
                              ? 'onboarding-invite-email-error'
                              : undefined
                          }
                        />
                        {inviteForm.errors.email ? (
                          <p
                            id="onboarding-invite-email-error"
                            role="alert"
                            className="text-xs font-medium text-destructive"
                          >
                            {inviteForm.errors.email}
                          </p>
                        ) : null}
                      </div>

                      <div className="grid gap-1.5">
                        <Label htmlFor="onboarding-invite-role">
                          {t('onboarding.project.inviteRoleLabel')}
                        </Label>
                        <Select
                          id="onboarding-invite-role"
                          value={inviteForm.data.role}
                          onValueChange={(value) => inviteForm.setData('role', value)}
                          options={inviteRoleOptions}
                        />
                      </div>

                      <Button
                        type="submit"
                        variant="outline"
                        disabled={
                          inviteForm.processing || inviteForm.data.email.trim() === ''
                        }
                      >
                        {inviteForm.processing ? (
                          <Loader2
                            className="size-4 shrink-0 animate-spin"
                            aria-hidden="true"
                          />
                        ) : null}
                        {t('onboarding.project.sendInvite')}
                      </Button>
                    </form>
                  ) : (
                    <p className="rounded-lg border border-dashed border-border px-3 py-2.5 text-xs text-muted-foreground">
                      {t('onboarding.project.inviteDisabledHint')}
                    </p>
                  )}
                </div>
              </CardContent>

              <CardFooter className="flex flex-wrap items-center justify-between gap-2 pt-2">
                <Button type="button" variant="outline" onClick={() => goToStep(3)}>
                  <ArrowLeft className="size-4 shrink-0" aria-hidden="true" />
                  {t('onboarding.back')}
                </Button>
                <Button type="button" onClick={finishOnboarding}>
                  <Check className="size-4 shrink-0" aria-hidden="true" />
                  {t('onboarding.finish')}
                </Button>
              </CardFooter>
            </>
          )}
        </Card>
      </div>
    </AppLayout>
  );
}
