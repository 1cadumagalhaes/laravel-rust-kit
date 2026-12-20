<script lang="ts">
  import { Link, useForm } from '@inertiajs/svelte';
  import { Check, Circle, CircleAlert, CircleCheck, LoaderCircle, Lock } from '@lucide/svelte';
  import AuthLayout from '@/layouts/AuthLayout.svelte';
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
  import { useI18n } from '@/lib/i18n.svelte';
  import { evaluatePasswordStrength, isValidEmail } from '@/lib/validation';
  import type { ResetPasswordPageProps } from '@/types/auth';

  const props: ResetPasswordPageProps = $props();

  const i18n = useI18n();
  const t = i18n.t;

  /** Seeds the form once from the one-time reset link; later edits live in `form`. */
  function initialFormData() {
    return {
      token: props.token,
      email: props.email,
      password: '',
      password_confirmation: '',
    };
  }

  const form = useForm(initialFormData());

  let dirty = $state({ email: false, password: false, password_confirmation: false });
  let submitAttempted = $state(false);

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
    emailError !== null || passwordError !== null || confirmPasswordError !== null,
  );

  const emailDescribedBy = $derived.by<string>(() => {
    if (form.errors.email) {
      return 'reset-password-email-server-error';
    }
    if (emailError) {
      return 'reset-password-email-error';
    }
    if (dirty.email && emailValid) {
      return 'reset-password-email-valid';
    }
    return 'reset-password-email-hint';
  });
  const passwordDescribedBy = $derived.by<string | undefined>(() => {
    const ids: string[] = [];
    if (form.errors.password) {
      ids.push('reset-password-password-server-error');
    } else if (passwordError) {
      ids.push('reset-password-password-error');
    }
    if (showPasswordStrength) {
      ids.push('reset-password-password-strength');
    }
    return ids.length > 0 ? ids.join(' ') : undefined;
  });
  const confirmDescribedBy = $derived.by<string | undefined>(() => {
    if (form.errors.password_confirmation) {
      return 'reset-password-confirmation-server-error';
    }
    if (confirmMatchState !== 'idle') {
      return 'reset-password-confirmation-match';
    }
    if (confirmPasswordError) {
      return 'reset-password-confirmation-error';
    }
    return undefined;
  });

  const inlineLinkClass =
    'inline-flex min-h-10 items-center rounded-sm text-sm font-medium text-primary underline-offset-4 hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background';

  function focusFirstInvalidField(): void {
    if (form.errors.email || emailError) {
      document.getElementById('reset-password-email')?.focus();
      return;
    }
    if (form.errors.password || passwordError) {
      document.getElementById('reset-password-password')?.focus();
      return;
    }
    if (
      form.errors.password_confirmation ||
      confirmMatchState === 'mismatch' ||
      confirmPasswordError
    ) {
      document.getElementById('reset-password-confirmation')?.focus();
    }
  }

  function submit(): void {
    submitAttempted = true;
    dirty.email = true;
    dirty.password = true;
    dirty.password_confirmation = true;
    if (hasClientErrors) {
      focusFirstInvalidField();
      return;
    }
    form.post('/reset-password', {
      preserveScroll: true,
      onError: () => focusFirstInvalidField(),
    });
  }
</script>

<AuthLayout>
  <Card>
    <CardHeader>
      <h1 class="text-xl font-semibold leading-none tracking-tight text-foreground">
        {t('auth.resetPasswordTitle')}
      </h1>
      <CardDescription>{t('auth.resetPasswordDescription')}</CardDescription>
    </CardHeader>

    <CardContent class="grid gap-4">
      {#if props.status}
        <div role="status" aria-live="polite">
          <Alert variant="success">
            <CircleCheck class="mt-0.5 size-5 shrink-0 text-success" aria-hidden="true" />
            <div class="grid gap-1">
              <AlertTitle>{t('auth.status')}</AlertTitle>
              <AlertDescription class="text-foreground/90">{props.status}</AlertDescription>
            </div>
          </Alert>
        </div>
      {/if}

      {#if form.errors.token}
        <div role="alert">
          <Alert variant="destructive">
            <CircleAlert class="mt-0.5 size-5 shrink-0 text-destructive" aria-hidden="true" />
            <div class="grid gap-1">
              <AlertTitle>{t('auth.resetLinkProblemTitle')}</AlertTitle>
              <AlertDescription class="text-foreground/90">{form.errors.token}</AlertDescription>
            </div>
          </Alert>
        </div>
      {/if}

      <form class="grid gap-4" novalidate onsubmit={(event) => { event.preventDefault(); submit(); }}>
        {#if submitAttempted && hasClientErrors}
          <Alert variant="destructive" role="alert">
            <CircleAlert class="mt-0.5 size-5 shrink-0 text-destructive" aria-hidden="true" />
            <AlertDescription class="text-foreground/90">
              {t('validation.fixErrors')}
            </AlertDescription>
          </Alert>
        {/if}

        <input type="hidden" name="token" value={form.token} />

        <div class="grid gap-2">
          <label
            for="reset-password-email"
            class="text-sm font-medium leading-none text-foreground"
          >
            {t('auth.email')}
          </label>
          <Input
            id="reset-password-email"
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
              id="reset-password-email-server-error"
              role="alert"
              class="flex items-center gap-1.5 text-sm font-medium text-destructive"
            >
              <CircleAlert class="size-4 shrink-0" aria-hidden="true" />
              <span>{form.errors.email}</span>
            </p>
          {:else if emailError}
            <p
              id="reset-password-email-error"
              role="alert"
              class="flex items-center gap-1.5 text-sm font-medium text-destructive"
            >
              <CircleAlert class="size-4 shrink-0" aria-hidden="true" />
              <span>{emailError}</span>
            </p>
          {:else if dirty.email && emailValid}
            <p
              id="reset-password-email-valid"
              aria-live="polite"
              class="flex items-center gap-1.5 text-sm font-medium text-success"
            >
              <CircleCheck class="size-4 shrink-0" aria-hidden="true" />
              <span>{t('validation.emailValid')}</span>
            </p>
          {:else}
            <p id="reset-password-email-hint" class="text-xs text-muted-foreground">
              {t('validation.emailFormatHint')}
            </p>
          {/if}
        </div>

        <div class="grid gap-2">
          <label
            for="reset-password-password"
            class="text-sm font-medium leading-none text-foreground"
          >
            {t('auth.newPassword')}
          </label>
          <div
            oninput={() => form.clearErrors('password')}
            onfocusout={() => (dirty.password = true)}
          >
            <PasswordInput
              id="reset-password-password"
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
              id="reset-password-password-server-error"
              role="alert"
              class="flex items-center gap-1.5 text-sm font-medium text-destructive"
            >
              <CircleAlert class="size-4 shrink-0" aria-hidden="true" />
              <span>{form.errors.password}</span>
            </p>
          {:else if passwordError}
            <p
              id="reset-password-password-error"
              role="alert"
              class="flex items-center gap-1.5 text-sm font-medium text-destructive"
            >
              <CircleAlert class="size-4 shrink-0" aria-hidden="true" />
              <span>{passwordError}</span>
            </p>
          {/if}
          {#if showPasswordStrength}
            <div id="reset-password-password-strength" class="grid gap-2 pt-1">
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
            for="reset-password-confirmation"
            class="text-sm font-medium leading-none text-foreground"
          >
            {t('auth.confirmPassword')}
          </label>
          <div
            oninput={() => form.clearErrors('password_confirmation')}
            onfocusout={() => (dirty.password_confirmation = true)}
          >
            <PasswordInput
              id="reset-password-confirmation"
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
              id="reset-password-confirmation-server-error"
              role="alert"
              class="flex items-center gap-1.5 text-sm font-medium text-destructive"
            >
              <CircleAlert class="size-4 shrink-0" aria-hidden="true" />
              <span>{form.errors.password_confirmation}</span>
            </p>
          {/if}
          {#if confirmMatchState !== 'idle' && !form.errors.password_confirmation}
            <p
              id="reset-password-confirmation-match"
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
              id="reset-password-confirmation-error"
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
          {:else}
            <Lock class="size-4" aria-hidden="true" />
          {/if}
          {t('auth.resetPassword')}
        </Button>
      </form>
    </CardContent>

    {#if props.canLogin}
      <CardFooter class="justify-center">
        <Link href="/login" class={inlineLinkClass}>
          {t('auth.backToSignIn')}
        </Link>
      </CardFooter>
    {/if}
  </Card>
</AuthLayout>
