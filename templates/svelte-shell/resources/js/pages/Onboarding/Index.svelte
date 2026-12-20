<script lang="ts">
  import { untrack } from 'svelte';
  import { router, useForm } from '@inertiajs/svelte';
  import { RadioGroup } from 'bits-ui';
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
  } from '@lucide/svelte';
  import type { LucideIcon } from '@lucide/svelte';
  import AppLayout from '@/layouts/AppLayout.svelte';
  import Alert from '@/components/ui/Alert.svelte';
  import AlertDescription from '@/components/ui/AlertDescription.svelte';
  import Badge from '@/components/ui/Badge.svelte';
  import Button from '@/components/ui/Button.svelte';
  import Card from '@/components/ui/Card.svelte';
  import CardContent from '@/components/ui/CardContent.svelte';
  import CardDescription from '@/components/ui/CardDescription.svelte';
  import CardFooter from '@/components/ui/CardFooter.svelte';
  import CardHeader from '@/components/ui/CardHeader.svelte';
  import CardTitle from '@/components/ui/CardTitle.svelte';
  import Input from '@/components/ui/Input.svelte';
  import Label from '@/components/ui/Label.svelte';
  import Select from '@/components/ui/Select.svelte';
  import type { SelectOption } from '@/components/ui';
  import { useI18n } from '@/lib/i18n.svelte';
  import { useShell } from '@/lib/shell.svelte';
  import { isThemePreset, useTheme, type ThemePresetMeta } from '@/lib/theme.svelte';
  import { cn } from '@/lib/utils';
  import type { OnboardingPageProps, ThemePreference, ThemePreset } from '@/types/pages';

  const STEP_STORAGE_KEY = 'svelte-shell:onboarding-step';
  const COMPLETED_STORAGE_KEY = 'svelte-shell:onboarding-completed';
  const TOTAL_STEPS = 4;

  let {
    user,
    availableLocales,
    availableTimezones,
    hasOrganization,
    projectsCount,
    canCreateOrganization,
    canInviteMembers,
    canCreateProjects,
  }: OnboardingPageProps = $props();

  const i18n = useI18n();
  const t = i18n.t;
  const shell = useShell();
  const themeState = useTheme();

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

  let currentStep = $state<number>(readStoredStep());
  let profileSaved = $state(false);
  let appearanceSaved = $state(false);
  let projectSaved = $state(false);
  let inviteSaved = $state(false);

  function goToStep(step: number): void {
    const clamped = Math.min(TOTAL_STEPS, Math.max(1, step));
    currentStep = clamped;
    writeStoredStep(clamped);
  }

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

  const profileForm = useForm({
    name: untrack(() => user.name),
    email: untrack(() => user.email),
  });

  let selectedLocale = $state(initialLocale);
  let selectedTimezone = $state(initialTimezone);

  const orgForm = useForm({
    name: '',
    slug: '',
  });

  const appearanceForm = useForm({
    theme: themeState.theme,
    themePreset: (isThemePreset(themeState.preset) ? themeState.preset : 'default') as ThemePreset,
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

  const selectClass =
    'flex min-h-10 w-full rounded-md border border-input bg-background px-3 py-2 text-base text-foreground shadow-sm transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background disabled:cursor-not-allowed disabled:opacity-50 aria-[invalid=true]:border-destructive md:text-sm';

  const steps = $derived<{ id: number; title: string; description: string; icon: LucideIcon }[]>([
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
  ]);

  const activeStepMeta = $derived(steps[currentStep - 1] ?? steps[0]!);
  const ActiveStepIcon = $derived(activeStepMeta.icon);

  const orgCount = $derived(
    Math.max(
      hasOrganization ? 1 : 0,
      shell.accounts.filter((account) => account.kind === 'organization').length,
    ),
  );

  const themeOptions = $derived<{ value: ThemePreference; label: string; icon: LucideIcon }[]>([
    { value: 'light', label: t('common.theme.light'), icon: Sun },
    { value: 'dark', label: t('common.theme.dark'), icon: Moon },
    { value: 'system', label: t('common.theme.system'), icon: Monitor },
  ]);

  const inviteRoleOptions = $derived<SelectOption[]>([
    { value: 'admin', label: t('org.role.admin') },
    { value: 'member', label: t('org.role.member') },
  ]);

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

  function swatchesFor(entry: ThemePresetMeta) {
    return themeState.resolvedTheme === 'dark' ? entry.dark : entry.light;
  }

  function chooseTheme(value: string): void {
    if (value === 'light' || value === 'dark' || value === 'system') {
      appearanceForm.theme = value;
      themeState.setTheme(value);
    }
  }

  function choosePreset(value: string): void {
    if (isThemePreset(value)) {
      appearanceForm.themePreset = value;
      themeState.setPreset(value);
    }
  }

  function saveProfileAndContinue(): void {
    profileSaved = false;
    appearanceForm.locale = selectedLocale;
    appearanceForm.timezone = selectedTimezone;
    profileForm.post('/settings/profile', {
      preserveScroll: true,
      preserveState: true,
      onSuccess: () => {
        profileSaved = true;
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
    appearanceSaved = false;
    appearanceForm.theme = themeState.theme;
    appearanceForm.themePreset = isThemePreset(themeState.preset) ? themeState.preset : 'default';
    appearanceForm.locale = selectedLocale;
    appearanceForm.timezone = selectedTimezone;
    themeState.setTheme(appearanceForm.theme);
    themeState.setPreset(appearanceForm.themePreset);
    appearanceForm.post('/settings/appearance', {
      preserveScroll: true,
      preserveState: true,
      onSuccess: () => {
        appearanceSaved = true;
        goToStep(4);
      },
    });
  }

  function createProject(): void {
    projectSaved = false;
    projectForm.post('/projects', {
      preserveScroll: true,
      preserveState: true,
      onSuccess: () => {
        projectSaved = true;
        projectForm.reset();
      },
    });
  }

  function sendInvite(): void {
    inviteSaved = false;
    inviteForm.post('/organizations/invitations', {
      preserveScroll: true,
      preserveState: true,
      onSuccess: () => {
        inviteSaved = true;
        inviteForm.reset('email');
      },
    });
  }

  function finishOnboarding(): void {
    markOnboardingCompleted();
    writeStoredStep(1);
    router.visit('/dashboard');
  }
</script>

<svelte:head>
  <title>{t('onboarding.title')}</title>
</svelte:head>

<AppLayout>
  <div class="mx-auto grid w-full max-w-3xl gap-6">
    <header class="grid gap-2">
      <div class="flex flex-wrap items-center justify-between gap-2">
        <h1 class="text-2xl font-semibold tracking-tight text-foreground">
          {t('onboarding.title')}
        </h1>
        <Badge variant="secondary" class="tabular-nums">
          {t('onboarding.stepOf', { current: currentStep, total: TOTAL_STEPS })}
        </Badge>
      </div>
      <p class="text-sm text-muted-foreground">{t('onboarding.description')}</p>
    </header>

    <nav aria-label={t('onboarding.title')}>
      <ol class="grid grid-cols-2 gap-2 sm:grid-cols-4">
        {#each steps as step (step.id)}
          <li>
            <button
              type="button"
              aria-current={currentStep === step.id ? 'step' : undefined}
              class={cn(
                'flex min-h-12 w-full items-center gap-2 rounded-lg border px-3 py-2 text-start text-xs font-medium transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring',
                currentStep === step.id
                  ? 'border-primary bg-primary/10 text-foreground'
                  : currentStep > step.id
                    ? 'border-success/40 bg-card text-foreground hover:bg-accent/40'
                    : 'border-border bg-card text-muted-foreground hover:bg-accent/40',
              )}
              onclick={() => goToStep(step.id)}
            >
              <span
                class={cn(
                  'flex size-6 shrink-0 items-center justify-center rounded-full text-[11px] font-semibold tabular-nums',
                  currentStep === step.id
                    ? 'bg-primary text-primary-foreground'
                    : currentStep > step.id
                      ? 'bg-success text-success-foreground'
                      : 'bg-muted text-muted-foreground',
                )}
                aria-hidden="true"
              >
                {#if currentStep > step.id}
                  <Check class="size-3.5" />
                {:else}
                  <span>{step.id}</span>
                {/if}
              </span>
              <span class="truncate">{step.title}</span>
            </button>
          </li>
        {/each}
      </ol>
    </nav>

    <Card>
      <CardHeader>
        <div class="flex items-center gap-2">
          <span
            class="flex size-8 shrink-0 items-center justify-center rounded-lg bg-primary/10 text-primary"
            aria-hidden="true"
          >
            <ActiveStepIcon class="size-4" />
          </span>
          <div class="grid gap-0.5">
            <CardTitle as="h2" class="text-lg">{activeStepMeta.title}</CardTitle>
            <CardDescription>{activeStepMeta.description}</CardDescription>
          </div>
        </div>
      </CardHeader>

      <!-- Step 1: Profile & Locale -->
      {#if currentStep === 1}
        <form
          novalidate
          onsubmit={(event) => {
            event.preventDefault();
            saveProfileAndContinue();
          }}
        >
          <CardContent class="grid gap-4">
            {#if profileSaved}
              <Alert variant="success" role="status" aria-live="polite">
                <CircleCheck class="mt-0.5 size-4 shrink-0 text-success" aria-hidden="true" />
                <AlertDescription>{t('onboarding.profile.saved')}</AlertDescription>
              </Alert>
            {/if}

            <div class="grid gap-1.5">
              <Label for="onboarding-name">{t('onboarding.profile.nameLabel')}</Label>
              <Input
                id="onboarding-name"
                bind:value={profileForm.name}
                type="text"
                autocomplete="name"
                required
                aria-invalid={profileForm.errors.name ? 'true' : undefined}
                aria-describedby={profileForm.errors.name ? 'onboarding-name-error' : undefined}
              />
              {#if profileForm.errors.name}
                <p
                  id="onboarding-name-error"
                  role="alert"
                  class="text-xs font-medium text-destructive"
                >
                  {profileForm.errors.name}
                </p>
              {/if}
            </div>

            <div class="grid gap-1.5">
              <Label for="onboarding-email">{t('onboarding.profile.emailLabel')}</Label>
              <Input id="onboarding-email" bind:value={profileForm.email} type="email" disabled />
            </div>

            <div class="grid gap-4 sm:grid-cols-2">
              <div class="grid gap-1.5">
                <Label for="onboarding-locale">{t('onboarding.profile.localeLabel')}</Label>
                <select id="onboarding-locale" bind:value={selectedLocale} class={selectClass}>
                  {#each availableLocales as code (code)}
                    <option value={code}>{localeLabel(code)}</option>
                  {/each}
                </select>
              </div>

              <div class="grid gap-1.5">
                <Label for="onboarding-timezone">{t('onboarding.profile.timezoneLabel')}</Label>
                <select id="onboarding-timezone" bind:value={selectedTimezone} class={selectClass}>
                  {#each availableTimezones as zone (zone)}
                    <option value={zone}>{zone}</option>
                  {/each}
                </select>
              </div>
            </div>
          </CardContent>

          <CardFooter class="flex flex-wrap items-center justify-between gap-2 pt-2">
            <Button type="button" variant="ghost" onclick={() => goToStep(2)}>
              {t('onboarding.skip')}
            </Button>
            <Button type="submit" disabled={profileForm.processing}>
              {#if profileForm.processing}
                <Loader2 class="size-4 shrink-0 animate-spin" aria-hidden="true" />
              {/if}
              {t('onboarding.saveAndContinue')}
              <ArrowRight class="size-4 shrink-0" aria-hidden="true" />
            </Button>
          </CardFooter>
        </form>
      {:else if currentStep === 2}
        <!-- Step 2: Workspace -->
        <CardContent class="grid gap-4">
          {#if hasOrganization}
            <Alert variant="info" role="status">
              <AlertDescription>
                {t('onboarding.workspace.hasOrgNotice', { count: orgCount })}
              </AlertDescription>
            </Alert>
          {/if}

          {#if canCreateOrganization}
            <form
              class="grid gap-4"
              novalidate
              onsubmit={(event) => {
                event.preventDefault();
                createOrganization();
              }}
            >
              <div class="grid gap-1.5">
                <Label for="onboarding-org-name">{t('onboarding.workspace.orgNameLabel')}</Label>
                <Input
                  id="onboarding-org-name"
                  bind:value={orgForm.name}
                  type="text"
                  placeholder={t('onboarding.workspace.orgNamePlaceholder')}
                  aria-invalid={orgForm.errors.name ? 'true' : undefined}
                  aria-describedby={orgForm.errors.name ? 'onboarding-org-name-error' : undefined}
                />
                {#if orgForm.errors.name}
                  <p
                    id="onboarding-org-name-error"
                    role="alert"
                    class="text-xs font-medium text-destructive"
                  >
                    {orgForm.errors.name}
                  </p>
                {/if}
              </div>

              <div class="grid gap-1.5">
                <Label for="onboarding-org-slug">{t('onboarding.workspace.orgSlugLabel')}</Label>
                <Input
                  id="onboarding-org-slug"
                  bind:value={orgForm.slug}
                  type="text"
                  placeholder={t('onboarding.workspace.orgSlugPlaceholder')}
                  aria-invalid={orgForm.errors.slug ? 'true' : undefined}
                  aria-describedby={orgForm.errors.slug ? 'onboarding-org-slug-error' : undefined}
                />
                {#if orgForm.errors.slug}
                  <p
                    id="onboarding-org-slug-error"
                    role="alert"
                    class="text-xs font-medium text-destructive"
                  >
                    {orgForm.errors.slug}
                  </p>
                {/if}
              </div>

              <div>
                <Button type="submit" disabled={orgForm.processing || orgForm.name.trim() === ''}>
                  {#if orgForm.processing}
                    <Loader2 class="size-4 shrink-0 animate-spin" aria-hidden="true" />
                  {:else}
                    <Building2 class="size-4 shrink-0" aria-hidden="true" />
                  {/if}
                  {t('onboarding.workspace.createOrg')}
                </Button>
              </div>
            </form>
          {:else}
            <div
              class="grid gap-2 rounded-lg border border-border bg-muted/30 p-4 text-sm text-muted-foreground"
            >
              <p>{t('onboarding.workspace.personalHint')}</p>
              <p class="text-xs">{t('onboarding.workspace.skipHint')}</p>
            </div>
          {/if}

          {#if canCreateOrganization}
            <p class="text-xs text-muted-foreground">
              {t('onboarding.workspace.skipHint')}
            </p>
          {/if}
        </CardContent>

        <CardFooter class="flex flex-wrap items-center justify-between gap-2 pt-2">
          <Button type="button" variant="outline" onclick={() => goToStep(1)}>
            <ArrowLeft class="size-4 shrink-0" aria-hidden="true" />
            {t('onboarding.back')}
          </Button>
          <div class="flex flex-wrap items-center gap-2">
            <Button type="button" variant="ghost" onclick={() => goToStep(3)}>
              {t('onboarding.skip')}
            </Button>
            <Button type="button" onclick={() => goToStep(3)}>
              {t('onboarding.next')}
              <ArrowRight class="size-4 shrink-0" aria-hidden="true" />
            </Button>
          </div>
        </CardFooter>
      {:else if currentStep === 3}
        <!-- Step 3: Appearance & Theme -->
        <form
          novalidate
          onsubmit={(event) => {
            event.preventDefault();
            saveAppearanceAndContinue();
          }}
        >
          <CardContent class="grid gap-5">
            {#if appearanceSaved}
              <Alert variant="success" role="status" aria-live="polite">
                <CircleCheck class="mt-0.5 size-4 shrink-0 text-success" aria-hidden="true" />
                <AlertDescription>{t('onboarding.appearance.saved')}</AlertDescription>
              </Alert>
            {/if}

            <div class="grid gap-2">
              <p class="text-sm font-medium text-foreground">
                {t('onboarding.appearance.modeLabel')}
              </p>
              <RadioGroup.Root
                value={themeState.theme}
                aria-label={t('onboarding.appearance.modeLabel')}
                class="grid gap-2 sm:grid-cols-3"
                onValueChange={chooseTheme}
              >
                {#each themeOptions as option (option.value)}
                  {const OptionIcon = $derived(option.icon)}
                  <RadioGroup.Item
                    value={option.value}
                    class={cn(
                      'inline-flex min-h-10 items-center gap-2 rounded-md border px-3 py-2 text-start text-sm font-medium transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring',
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
            </div>

            <div class="grid gap-2">
              <p class="text-sm font-medium text-foreground">
                {t('onboarding.appearance.presetLabel')}
              </p>
              <RadioGroup.Root
                value={themeState.preset}
                aria-label={t('onboarding.appearance.presetLabel')}
                class="grid grid-cols-2 gap-2.5 sm:grid-cols-5"
                onValueChange={choosePreset}
              >
                {#each themeState.presets as entry (entry.id)}
                  {const swatches = $derived(swatchesFor(entry))}
                  <RadioGroup.Item
                    value={entry.id}
                    aria-label={t(entry.labelKey)}
                    class={cn(
                      'relative flex min-h-16 flex-col justify-between gap-2 rounded-xl border p-2.5 text-start transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring',
                      themeState.preset === entry.id
                        ? 'border-primary ring-1 ring-primary'
                        : 'border-border hover:border-input',
                    )}
                  >
                    <div class="flex items-center gap-1" aria-hidden="true">
                      <span
                        class="size-4 rounded-full border border-border/50"
                        style="background-color: {swatches.primary}"
                      ></span>
                      <span
                        class="size-4 rounded-full border border-border/50"
                        style="background-color: {swatches.sidebar}"
                      ></span>
                      <span
                        class="size-4 rounded-full border border-border/50"
                        style="background-color: {swatches.background}"
                      ></span>
                    </div>
                    <span class="text-xs font-semibold text-foreground">
                      {t(entry.labelKey)}
                    </span>
                    {#if themeState.preset === entry.id}
                      <span
                        class="absolute end-2 top-2 flex size-4 items-center justify-center rounded-full bg-primary text-primary-foreground"
                        aria-hidden="true"
                      >
                        <Check class="size-2.5" />
                      </span>
                    {/if}
                  </RadioGroup.Item>
                {/each}
              </RadioGroup.Root>
            </div>
          </CardContent>

          <CardFooter class="flex flex-wrap items-center justify-between gap-2 pt-2">
            <Button type="button" variant="outline" onclick={() => goToStep(2)}>
              <ArrowLeft class="size-4 shrink-0" aria-hidden="true" />
              {t('onboarding.back')}
            </Button>
            <div class="flex flex-wrap items-center gap-2">
              <Button type="button" variant="ghost" onclick={() => goToStep(4)}>
                {t('onboarding.skip')}
              </Button>
              <Button type="submit" disabled={appearanceForm.processing}>
                {#if appearanceForm.processing}
                  <Loader2 class="size-4 shrink-0 animate-spin" aria-hidden="true" />
                {/if}
                {t('onboarding.appearance.saveAppearance')}
                <ArrowRight class="size-4 shrink-0" aria-hidden="true" />
              </Button>
            </div>
          </CardFooter>
        </form>
      {:else}
        <!-- Step 4: First Project & Invite -->
        <CardContent class="grid gap-6">
          {#if projectsCount > 0}
            <Alert variant="info" role="status">
              <AlertDescription>
                {t('onboarding.project.projectCountHint', { count: projectsCount })}
              </AlertDescription>
            </Alert>
          {/if}

          {#if projectSaved}
            <Alert variant="success" role="status" aria-live="polite">
              <CircleCheck class="mt-0.5 size-4 shrink-0 text-success" aria-hidden="true" />
              <AlertDescription>{t('onboarding.project.projectCreated')}</AlertDescription>
            </Alert>
          {/if}

          {#if canCreateProjects}
            <form
              class="grid gap-4"
              novalidate
              onsubmit={(event) => {
                event.preventDefault();
                createProject();
              }}
            >
              <div class="grid gap-1.5">
                <Label for="onboarding-project-name">
                  {t('onboarding.project.projectNameLabel')}
                </Label>
                <Input
                  id="onboarding-project-name"
                  bind:value={projectForm.name}
                  type="text"
                  placeholder={t('onboarding.project.projectNamePlaceholder')}
                  aria-invalid={projectForm.errors.name ? 'true' : undefined}
                  aria-describedby={projectForm.errors.name
                    ? 'onboarding-project-name-error'
                    : undefined}
                />
                {#if projectForm.errors.name}
                  <p
                    id="onboarding-project-name-error"
                    role="alert"
                    class="text-xs font-medium text-destructive"
                  >
                    {projectForm.errors.name}
                  </p>
                {/if}
              </div>

              <div class="grid gap-1.5">
                <Label for="onboarding-project-desc">
                  {t('onboarding.project.projectDescLabel')}
                </Label>
                <Input
                  id="onboarding-project-desc"
                  bind:value={projectForm.description}
                  type="text"
                  placeholder={t('onboarding.project.projectDescPlaceholder')}
                />
              </div>

              <div>
                <Button
                  type="submit"
                  disabled={projectForm.processing || projectForm.name.trim() === ''}
                >
                  {#if projectForm.processing}
                    <Loader2 class="size-4 shrink-0 animate-spin" aria-hidden="true" />
                  {:else}
                    <FolderPlus class="size-4 shrink-0" aria-hidden="true" />
                  {/if}
                  {t('onboarding.project.createProject')}
                </Button>
              </div>
            </form>
          {/if}

          <div class="grid gap-3 border-t border-border pt-5">
            <div class="flex items-center gap-2">
              <Mail class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" />
              <h3 class="text-sm font-semibold text-foreground">
                {t('onboarding.project.inviteTitle')}
              </h3>
            </div>

            {#if inviteSaved}
              <Alert variant="success" role="status" aria-live="polite">
                <AlertDescription>{t('onboarding.project.inviteSent')}</AlertDescription>
              </Alert>
            {/if}

            {#if canInviteMembers}
              <form
                class="grid gap-3 sm:grid-cols-[1fr_10rem_auto] sm:items-end"
                novalidate
                onsubmit={(event) => {
                  event.preventDefault();
                  sendInvite();
                }}
              >
                <div class="grid gap-1.5">
                  <Label for="onboarding-invite-email">
                    {t('onboarding.project.inviteEmailLabel')}
                  </Label>
                  <Input
                    id="onboarding-invite-email"
                    bind:value={inviteForm.email}
                    type="email"
                    inputmode="email"
                    aria-invalid={inviteForm.errors.email ? 'true' : undefined}
                    aria-describedby={inviteForm.errors.email
                      ? 'onboarding-invite-email-error'
                      : undefined}
                  />
                  {#if inviteForm.errors.email}
                    <p
                      id="onboarding-invite-email-error"
                      role="alert"
                      class="text-xs font-medium text-destructive"
                    >
                      {inviteForm.errors.email}
                    </p>
                  {/if}
                </div>

                <div class="grid gap-1.5">
                  <Label for="onboarding-invite-role">
                    {t('onboarding.project.inviteRoleLabel')}
                  </Label>
                  <Select
                    id="onboarding-invite-role"
                    bind:value={inviteForm.role}
                    options={inviteRoleOptions}
                  />
                </div>

                <Button
                  type="submit"
                  variant="outline"
                  disabled={inviteForm.processing || inviteForm.email.trim() === ''}
                >
                  {#if inviteForm.processing}
                    <Loader2 class="size-4 shrink-0 animate-spin" aria-hidden="true" />
                  {/if}
                  {t('onboarding.project.sendInvite')}
                </Button>
              </form>
            {:else}
              <p
                class="rounded-lg border border-dashed border-border px-3 py-2.5 text-xs text-muted-foreground"
              >
                {t('onboarding.project.inviteDisabledHint')}
              </p>
            {/if}
          </div>
        </CardContent>

        <CardFooter class="flex flex-wrap items-center justify-between gap-2 pt-2">
          <Button type="button" variant="outline" onclick={() => goToStep(3)}>
            <ArrowLeft class="size-4 shrink-0" aria-hidden="true" />
            {t('onboarding.back')}
          </Button>
          <Button type="button" onclick={finishOnboarding}>
            <Check class="size-4 shrink-0" aria-hidden="true" />
            {t('onboarding.finish')}
          </Button>
        </CardFooter>
      {/if}
    </Card>
  </div>
</AppLayout>
