<script lang="ts">
  import { Link, useForm } from '@inertiajs/svelte';
  import { Check, Circle, CircleAlert, CircleCheck, Info, LoaderCircle } from '@lucide/svelte';
  import AuthLayout from '@/layouts/AuthLayout.svelte';
  import SocialProviderIcon, {
    canonicalProviderLabel,
  } from '@/components/auth/SocialProviderIcon.svelte';
  import Alert from '@/components/ui/Alert.svelte';
  import AlertDescription from '@/components/ui/AlertDescription.svelte';
  import AlertTitle from '@/components/ui/AlertTitle.svelte';
  import Button from '@/components/ui/Button.svelte';
  import Card from '@/components/ui/Card.svelte';
  import CardContent from '@/components/ui/CardContent.svelte';
  import CardDescription from '@/components/ui/CardDescription.svelte';
  import CardFooter from '@/components/ui/CardFooter.svelte';
  import CardHeader from '@/components/ui/CardHeader.svelte';
  import Input from '@/components/ui/Input.svelte';
  import PasswordInput from '@/components/ui/PasswordInput.svelte';
  import Separator from '@/components/ui/Separator.svelte';
  import { useI18n } from '@/lib/i18n.svelte';
  import { useShell } from '@/lib/shell.svelte';
  import { trackEvent } from '@/lib/telemetry';
  import { evaluatePasswordStrength, isValidEmail } from '@/lib/validation';
  import type { RegisterPageProps } from '@/types/auth';

  let {
    emailVerificationRequired = false,
    socialProviders = [],
    status = null,
  }: RegisterPageProps = $props();

  const i18n = useI18n();
  const t = i18n.t;
  const shell = useShell();

  const form = useForm({
    name: '',
    email: '',
    password: '',
    password_confirmation: '',
  });

  let dirty = $state({
    name: false,
    email: false,
    password: false,
    password_confirmation: false,
  });
  let submitAttempted = $state(false);

  const accountModeNote = $derived(t(`auth.accountModeNote.${shell.props.accountMode}`));

  const nameError = $derived.by<string | null>(() => {
    if (!dirty.name && !submitAttempted) {
      return null;
    }
    return form.name.trim() === '' ? t('validation.nameRequired') : null;
  });

  const emailValid = $derived(form.email.trim() !== '' && isValidEmail(form.email));
  const emailError = $derived.by<string | null>(() => {
    if (!dirty.email && !submitAttempted) {
      return null;
    }
    if (form.email.trim() === '') {
      return t('validation.emailRequired');
    }
    if (!isValidEmail(form.email)) {
      return t('validation.emailInvalid');
    }
    return null;
  });

  const passwordStrength = $derived(evaluatePasswordStrength(form.password));
  const showPasswordStrength = $derived(form.password.length > 0);
  const strengthSegmentClass = $derived.by<string>(() => {
    switch (passwordStrength.level) {
      case 'weak':
        return 'bg-destructive';
      case 'fair':
        return 'bg-warning';
      case 'good':
        return 'bg-info';
      case 'strong':
        return 'bg-success';
    }
  });
  const strengthTextClass = $derived.by<string>(() => {
    switch (passwordStrength.level) {
      case 'weak':
        return 'text-destructive';
      case 'fair':
        return 'text-warning';
      case 'good':
        return 'text-info';
      case 'strong':
        return 'text-success';
    }
  });
  const passwordRuleItems = $derived([
    {
      key: 'minLength',
      met: passwordStrength.rules.minLength,
      label: t('validation.passwordRules.minLength'),
    },
    {
      key: 'uppercase',
      met: passwordStrength.rules.uppercase,
      label: t('validation.passwordRules.uppercase'),
    },
    {
      key: 'lowercase',
      met: passwordStrength.rules.lowercase,
      label: t('validation.passwordRules.lowercase'),
    },
    {
      key: 'numberOrSymbol',
      met: passwordStrength.rules.numberOrSymbol,
      label: t('validation.passwordRules.numberOrSymbol'),
    },
  ]);
  const passwordError = $derived.by<string | null>(() => {
    if (!dirty.password && !submitAttempted) {
      return null;
    }
    return form.password.length === 0 ? t('validation.passwordRequired') : null;
  });

  const confirmMatchState = $derived.by<'idle' | 'match' | 'mismatch'>(() => {
    if (form.password_confirmation.length === 0) {
      return 'idle';
    }
    return form.password_confirmation === form.password ? 'match' : 'mismatch';
  });
  const confirmPasswordError = $derived.by<string | null>(() => {
    if (!dirty.password_confirmation && !submitAttempted) {
      return null;
    }
    if (form.password_confirmation.length === 0) {
      return t('validation.confirmPasswordRequired');
    }
    if (form.password_confirmation !== form.password) {
      return t('validation.passwordMismatch');
    }
    return null;
  });

  const hasClientErrors = $derived(
    nameError !== null ||
      emailError !== null ||
      passwordError !== null ||
      confirmPasswordError !== null,
  );

  const nameDescribedBy = $derived.by<string | undefined>(() => {
    if (form.errors.name) {
      return 'register-name-server-error';
    }
    if (nameError) {
      return 'register-name-error';
    }
    return undefined;
  });
  const emailDescribedBy = $derived.by<string>(() => {
    if (form.errors.email) {
      return 'register-email-server-error';
    }
    if (emailError) {
      return 'register-email-error';
    }
    if (dirty.email && emailValid) {
      return 'register-email-valid';
    }
    return 'register-email-hint';
  });
  const passwordDescribedBy = $derived.by<string | undefined>(() => {
    const ids: string[] = [];
    if (form.errors.password) {
      ids.push('register-password-server-error');
    } else if (passwordError) {
      ids.push('register-password-error');
    }
    if (showPasswordStrength) {
      ids.push('register-password-strength');
    }
    return ids.length > 0 ? ids.join(' ') : undefined;
  });
  const confirmDescribedBy = $derived.by<string | undefined>(() => {
    if (form.errors.password_confirmation) {
      return 'register-password-confirmation-server-error';
    }
    if (confirmMatchState !== 'idle') {
      return 'register-password-confirmation-match';
    }
    if (confirmPasswordError) {
      return 'register-password-confirmation-error';
    }
    return undefined;
  });

  const providerLinkClass =
    'inline-flex min-h-10 w-full items-center justify-center gap-2 whitespace-nowrap rounded-md border border-input bg-background px-4 py-2 text-sm font-medium text-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background';
  const inlineLinkClass =
    'inline-flex min-h-10 items-center rounded-sm text-sm font-medium text-primary underline-offset-4 hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background';

  function focusFirstInvalidField(): void {
    if (form.errors.name || nameError) {
      document.getElementById('register-name')?.focus();
      return;
    }
    if (form.errors.email || emailError) {
      document.getElementById('register-email')?.focus();
      return;
    }
    if (form.errors.password || passwordError) {
      document.getElementById('register-password')?.focus();
      return;
    }
    if (
      form.errors.password_confirmation ||
      confirmMatchState === 'mismatch' ||
      confirmPasswordError
    ) {
      document.getElementById('register-password-confirmation')?.focus();
    }
  }

  function socialRedirectHref(providerId: string): string {
    return `/auth/social/${encodeURIComponent(providerId)}/redirect`;
  }

  function submit(): void {
    submitAttempted = true;
    dirty.name = true;
    dirty.email = true;
    dirty.password = true;
    dirty.password_confirmation = true;
    if (hasClientErrors) {
      focusFirstInvalidField();
      return;
    }
    trackEvent('auth_signup_submitted', { method: 'password' });
    form.post('/register', {
      preserveScroll: true,
      onError: () => focusFirstInvalidField(),
    });
  }
</script>

<AuthLayout>
  <Card>
    <CardHeader>
      <h1 class="text-xl font-semibold leading-none tracking-tight text-foreground">
        {t('auth.registerTitle')}
      </h1>
      <CardDescription>{t('auth.registerDescription')}</CardDescription>
    </CardHeader>

    <CardContent class="grid gap-4">
      {#if status}
        <div role="status" aria-live="polite">
          <Alert variant="success">
            <CircleCheck class="mt-0.5 size-5 shrink-0 text-success" aria-hidden="true" />
            <div class="grid gap-1">
              <AlertTitle>{t('auth.status')}</AlertTitle>
              <AlertDescription class="text-foreground/90">{status}</AlertDescription>
            </div>
          </Alert>
        </div>
      {/if}

      <p class="flex items-start gap-2 text-sm text-muted-foreground">
        <Info class="mt-0.5 size-4 shrink-0 text-info" aria-hidden="true" />
        <span>{accountModeNote}</span>
      </p>

      <form class="grid gap-4" novalidate onsubmit={(event) => { event.preventDefault(); submit(); }}>
        {#if submitAttempted && hasClientErrors}
          <Alert variant="destructive" role="alert">
            <CircleAlert class="mt-0.5 size-5 shrink-0 text-destructive" aria-hidden="true" />
            <AlertDescription class="text-foreground/90">
              {t('validation.fixErrors')}
            </AlertDescription>
          </Alert>
        {/if}

        <div class="grid gap-2">
          <label for="register-name" class="text-sm font-medium leading-none text-foreground">
            {t('auth.name')}
          </label>
          <Input
            id="register-name"
            bind:value={form.name}
            type="text"
            autocomplete="name"
            name="name"
            required
            aria-invalid={form.errors.name || nameError ? 'true' : undefined}
            aria-describedby={nameDescribedBy}
            oninput={() => form.clearErrors('name')}
            onblur={() => (dirty.name = true)}
          />
          {#if form.errors.name}
            <p
              id="register-name-server-error"
              role="alert"
              class="flex items-center gap-1.5 text-sm font-medium text-destructive"
            >
              <CircleAlert class="size-4 shrink-0" aria-hidden="true" />
              <span>{form.errors.name}</span>
            </p>
          {:else if nameError}
            <p
              id="register-name-error"
              role="alert"
              class="flex items-center gap-1.5 text-sm font-medium text-destructive"
            >
              <CircleAlert class="size-4 shrink-0" aria-hidden="true" />
              <span>{nameError}</span>
            </p>
          {/if}
        </div>

        <div class="grid gap-2">
          <label for="register-email" class="text-sm font-medium leading-none text-foreground">
            {t('auth.email')}
          </label>
          <Input
            id="register-email"
            bind:value={form.email}
            type="email"
            inputmode="email"
            autocomplete="email"
            name="email"
            required
            aria-invalid={form.errors.email || emailError ? 'true' : undefined}
            aria-describedby={emailDescribedBy}
            oninput={() => form.clearErrors('email')}
            onblur={() => (dirty.email = true)}
          />
          {#if form.errors.email}
            <p
              id="register-email-server-error"
              role="alert"
              class="flex items-center gap-1.5 text-sm font-medium text-destructive"
            >
              <CircleAlert class="size-4 shrink-0" aria-hidden="true" />
              <span>{form.errors.email}</span>
            </p>
          {:else if emailError}
            <p
              id="register-email-error"
              role="alert"
              class="flex items-center gap-1.5 text-sm font-medium text-destructive"
            >
              <CircleAlert class="size-4 shrink-0" aria-hidden="true" />
              <span>{emailError}</span>
            </p>
          {:else if dirty.email && emailValid}
            <p
              id="register-email-valid"
              aria-live="polite"
              class="flex items-center gap-1.5 text-sm font-medium text-success"
            >
              <CircleCheck class="size-4 shrink-0" aria-hidden="true" />
              <span>{t('validation.emailValid')}</span>
            </p>
          {:else}
            <p id="register-email-hint" class="text-xs text-muted-foreground">
              {t('validation.emailFormatHint')}
            </p>
          {/if}
        </div>

        <div class="grid gap-2">
          <label for="register-password" class="text-sm font-medium leading-none text-foreground">
            {t('auth.password')}
          </label>
          <div
            oninput={() => form.clearErrors('password')}
            onfocusout={() => (dirty.password = true)}
          >
            <PasswordInput
              id="register-password"
              bind:value={form.password}
              autocomplete="new-password"
              name="password"
              required
              aria-invalid={form.errors.password || passwordError ? 'true' : undefined}
              aria-describedby={passwordDescribedBy}
            />
          </div>
          {#if form.errors.password}
            <p
              id="register-password-server-error"
              role="alert"
              class="flex items-center gap-1.5 text-sm font-medium text-destructive"
            >
              <CircleAlert class="size-4 shrink-0" aria-hidden="true" />
              <span>{form.errors.password}</span>
            </p>
          {:else if passwordError}
            <p
              id="register-password-error"
              role="alert"
              class="flex items-center gap-1.5 text-sm font-medium text-destructive"
            >
              <CircleAlert class="size-4 shrink-0" aria-hidden="true" />
              <span>{passwordError}</span>
            </p>
          {/if}
          {#if showPasswordStrength}
            <div id="register-password-strength" class="grid gap-2 pt-1">
              <div class="flex items-center justify-between gap-2 text-xs">
                <span class="text-muted-foreground">
                  {t('validation.passwordStrength.label')}
                </span>
                <span aria-live="polite" class="font-medium {strengthTextClass}">
                  {t(`validation.passwordStrength.${passwordStrength.level}`)}
                </span>
              </div>
              <div class="grid grid-cols-4 gap-1.5" aria-hidden="true">
                {#each Array.from({ length: 4 }, (_, index) => index + 1) as segment (segment)}
                  <span
                    class="h-1.5 rounded-full transition-colors {segment <= passwordStrength.score
                      ? strengthSegmentClass
                      : 'bg-muted'}"
                  ></span>
                {/each}
              </div>
              <ul class="grid gap-1 text-xs sm:grid-cols-2">
                {#each passwordRuleItems as rule (rule.key)}
                  <li
                    class="flex items-center gap-1.5 {rule.met
                      ? 'text-foreground'
                      : 'text-muted-foreground'}"
                  >
                    {#if rule.met}
                      <Check class="size-3.5 shrink-0 text-success" aria-hidden="true" />
                    {:else}
                      <Circle class="size-3.5 shrink-0 text-muted-foreground" aria-hidden="true" />
                    {/if}
                    <span>{rule.label}</span>
                  </li>
                {/each}
              </ul>
            </div>
          {/if}
        </div>

        <div class="grid gap-2">
          <label
            for="register-password-confirmation"
            class="text-sm font-medium leading-none text-foreground"
          >
            {t('auth.confirmPassword')}
          </label>
          <div
            oninput={() => form.clearErrors('password_confirmation')}
            onfocusout={() => (dirty.password_confirmation = true)}
          >
            <PasswordInput
              id="register-password-confirmation"
              bind:value={form.password_confirmation}
              autocomplete="new-password"
              name="password_confirmation"
              required
              aria-invalid={form.errors.password_confirmation ||
              confirmMatchState === 'mismatch' ||
              confirmPasswordError
                ? 'true'
                : undefined}
              aria-describedby={confirmDescribedBy}
            />
          </div>
          {#if form.errors.password_confirmation}
            <p
              id="register-password-confirmation-server-error"
              role="alert"
              class="flex items-center gap-1.5 text-sm font-medium text-destructive"
            >
              <CircleAlert class="size-4 shrink-0" aria-hidden="true" />
              <span>{form.errors.password_confirmation}</span>
            </p>
          {/if}
          {#if confirmMatchState !== 'idle' && !form.errors.password_confirmation}
            <p
              id="register-password-confirmation-match"
              aria-live="polite"
              class="flex items-center gap-1.5 text-sm font-medium {confirmMatchState === 'match'
                ? 'text-success'
                : 'text-destructive'}"
            >
              {#if confirmMatchState === 'match'}
                <CircleCheck class="size-4 shrink-0" aria-hidden="true" />
              {:else}
                <CircleAlert class="size-4 shrink-0" aria-hidden="true" />
              {/if}
              <span>
                {confirmMatchState === 'match'
                  ? t('validation.passwordMatch')
                  : t('validation.passwordMismatch')}
              </span>
            </p>
          {:else if confirmPasswordError && !form.errors.password_confirmation}
            <p
              id="register-password-confirmation-error"
              role="alert"
              class="flex items-center gap-1.5 text-sm font-medium text-destructive"
            >
              <CircleAlert class="size-4 shrink-0" aria-hidden="true" />
              <span>{confirmPasswordError}</span>
            </p>
          {/if}
        </div>

        <Button type="submit" class="w-full" disabled={form.processing}>
          {#if form.processing}
            <LoaderCircle class="size-4 animate-spin" aria-hidden="true" />
          {/if}
          {t('auth.register')}
        </Button>
      </form>

      {#if socialProviders.length > 0}
        <div class="flex items-center gap-3">
          <Separator class="flex-1" />
          <span class="text-xs font-medium uppercase tracking-wide text-muted-foreground">
            {t('auth.orContinueWith')}
          </span>
          <Separator class="flex-1" />
        </div>

        <div class="grid gap-2">
          {#each socialProviders as provider (provider.id)}
            <a href={socialRedirectHref(provider.id)} class={providerLinkClass}>
              <SocialProviderIcon providerId={provider.id} />
              <span>
                {t('auth.continueWith', {
                  provider: canonicalProviderLabel(provider.id, provider.label),
                })}
              </span>
            </a>
          {/each}
        </div>
      {/if}

      {#if emailVerificationRequired}
        <p class="flex items-start gap-2 text-sm text-muted-foreground">
          <Info class="mt-0.5 size-4 shrink-0 text-info" aria-hidden="true" />
          <span>{t('auth.emailVerificationRequiredNote')}</span>
        </p>
      {/if}
    </CardContent>

    <CardFooter class="flex-wrap justify-center gap-1 text-sm">
      <span class="text-muted-foreground">{t('auth.haveAccount')}</span>
      <Link href="/login" class={inlineLinkClass}>
        {t('auth.signIn')}
      </Link>
    </CardFooter>
  </Card>
</AuthLayout>
