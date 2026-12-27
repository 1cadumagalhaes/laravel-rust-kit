<script lang="ts">
  import { Link, useForm } from '@inertiajs/svelte';
  import { CircleAlert, CircleCheck, KeyRound, LoaderCircle, Mail } from '@lucide/svelte';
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
  import { isValidEmail } from '@/lib/validation';
  import {
    csrfHeaders,
    extractErrorMessage,
    isWebAuthnSupported,
    serializeAssertionCredential,
    toRequestOptions,
  } from '@/lib/webauthn';
  import type { LoginPageProps } from '@/types/auth';

  let {
    canRegister,
    canResetPassword,
    canMagicLink,
    canPasskey,
    socialProviders = [],
    status = null,
  }: LoginPageProps = $props();

  const shell = useShell();
  const i18n = useI18n();
  const t = i18n.t;
  const showRegistration = $derived(canRegister && shell.registrationEnabled);

  const form = useForm({
    email: '',
    password: '',
    remember: false,
  });
  const magicForm = useForm({ email: '' });

  let dirty = $state({ email: false, password: false, magicEmail: false });
  let submitAttempted = $state(false);
  let magicSubmitAttempted = $state(false);

  let passkeyProcessing = $state(false);
  let passkeyError = $state<string | null>(null);
  let showMagicLink = $state(false);
  let magicLinkSent = $state(false);

  const hasAlternatives = $derived(socialProviders.length > 0 || canPasskey || canMagicLink);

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
  const passwordError = $derived.by<string | null>(() => {
    if (!dirty.password && !submitAttempted) {
      return null;
    }
    if (form.password.length === 0) {
      return t('validation.passwordRequired');
    }
    return null;
  });
  const magicEmailValid = $derived(
    magicForm.email.trim() !== '' && isValidEmail(magicForm.email),
  );
  const magicEmailError = $derived.by<string | null>(() => {
    if (!dirty.magicEmail && !magicSubmitAttempted) {
      return null;
    }
    if (magicForm.email.trim() === '') {
      return t('validation.emailRequired');
    }
    if (!isValidEmail(magicForm.email)) {
      return t('validation.emailInvalid');
    }
    return null;
  });

  const hasClientErrors = $derived(emailError !== null || passwordError !== null);

  const emailDescribedBy = $derived.by<string>(() => {
    const ids: string[] = [];
    if (form.errors.email) {
      ids.push('login-email-server-error');
    } else if (emailError) {
      ids.push('login-email-error');
    } else if (dirty.email && emailValid) {
      ids.push('login-email-valid');
    } else {
      ids.push('login-email-hint');
    }
    return ids.join(' ');
  });

  const passwordDescribedBy = $derived.by<string | undefined>(() => {
    const ids: string[] = [];
    if (form.errors.password) {
      ids.push('login-password-server-error');
    } else if (passwordError) {
      ids.push('login-password-error');
    }
    return ids.length > 0 ? ids.join(' ') : undefined;
  });

  const magicEmailDescribedBy = $derived.by<string>(() => {
    if (magicForm.errors.email) {
      return 'magic-link-email-server-error';
    }
    if (magicEmailError) {
      return 'magic-link-email-error';
    }
    if (dirty.magicEmail && magicEmailValid) {
      return 'magic-link-email-valid';
    }
    return 'magic-link-email-hint';
  });

  const providerLinkClass =
    'inline-flex min-h-10 w-full items-center justify-center gap-2 whitespace-nowrap rounded-md border border-input bg-background px-4 py-2 text-sm font-medium text-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background';
  const inlineLinkClass =
    'inline-flex min-h-10 items-center rounded-sm text-sm font-medium text-primary underline-offset-4 hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background';

  function focusFirstLoginError(): void {
    if (form.errors.email || emailError) {
      document.getElementById('login-email')?.focus();
      return;
    }
    if (form.errors.password || passwordError) {
      document.getElementById('login-password')?.focus();
    }
  }

  function socialRedirectHref(providerId: string): string {
    return `/auth/social/${encodeURIComponent(providerId)}/redirect`;
  }

  function safeRedirectTarget(raw: unknown): string {
    const fallback = '/dashboard';
    if (typeof raw !== 'string') {
      return fallback;
    }
    const trimmed = raw.trim();
    if (
      trimmed === '' ||
      trimmed.startsWith('//') ||
      !trimmed.startsWith('/') ||
      trimmed.includes('\\')
    ) {
      return fallback;
    }
    try {
      const resolved = new URL(trimmed, window.location.origin);
      return resolved.origin === window.location.origin ? trimmed : fallback;
    } catch {
      return fallback;
    }
  }

  function submit(): void {
    submitAttempted = true;
    dirty.email = true;
    dirty.password = true;
    if (emailError || passwordError) {
      focusFirstLoginError();
      return;
    }
    trackEvent('auth_login_submitted', { method: 'password' });
    form.post('/login', {
      preserveScroll: true,
      onError: () => focusFirstLoginError(),
    });
  }

  async function signInWithPasskey(): Promise<void> {
    passkeyError = null;
    if (!isWebAuthnSupported()) {
      passkeyError = t('auth.passkeyUnsupported');
      return;
    }

    passkeyProcessing = true;
    trackEvent('auth_login_submitted', { method: 'passkey' });
    try {
      const optionsResponse = await fetch('/passkeys/login/options', {
        method: 'POST',
        credentials: 'same-origin',
        headers: csrfHeaders(),
        body: JSON.stringify({}),
      });
      const optionsPayload: unknown = await optionsResponse.json().catch(() => null);
      if (!optionsResponse.ok) {
        passkeyError = extractErrorMessage(optionsPayload, t('auth.passkeyStartError'));
        return;
      }

      const credential = await navigator.credentials.get({
        publicKey: toRequestOptions(optionsPayload),
      });
      if (!(credential instanceof PublicKeyCredential)) {
        passkeyError = t('auth.passkeyCanceled');
        return;
      }

      const verifyResponse = await fetch('/passkeys/login', {
        method: 'POST',
        credentials: 'same-origin',
        headers: csrfHeaders(),
        body: JSON.stringify(serializeAssertionCredential(credential)),
      });
      const verifyPayload: unknown = await verifyResponse.json().catch(() => null);
      if (!verifyResponse.ok) {
        passkeyError = extractErrorMessage(verifyPayload, t('auth.passkeyFailed'));
        return;
      }

      const payloadRedirect =
        typeof verifyPayload === 'object' &&
        verifyPayload !== null &&
        typeof (verifyPayload as Record<string, unknown>).redirect === 'string'
          ? (verifyPayload as Record<string, unknown>).redirect
          : null;
      window.location.assign(safeRedirectTarget(payloadRedirect));
    } catch (error) {
      passkeyError = error instanceof Error && error.message ? error.message : t('auth.passkeyFailed');
    } finally {
      passkeyProcessing = false;
    }
  }

  function toggleMagicLink(): void {
    showMagicLink = !showMagicLink;
    if (showMagicLink && magicForm.email === '') {
      magicForm.email = form.email;
    }
    if (!showMagicLink) {
      magicLinkSent = false;
      magicSubmitAttempted = false;
    }
  }

  function requestMagicLink(): void {
    magicSubmitAttempted = true;
    dirty.magicEmail = true;
    if (magicEmailError) {
      document.getElementById('magic-link-email')?.focus();
      return;
    }
    trackEvent('auth_login_submitted', { method: 'magic_link' });
    magicForm.post('/auth/magic-link', {
      preserveScroll: true,
      onSuccess: () => {
        magicLinkSent = true;
      },
      onError: () => {
        document.getElementById('magic-link-email')?.focus();
      },
    });
  }
</script>

<AuthLayout>
  <Card>
    <CardHeader>
      <h1 class="text-xl font-semibold leading-none tracking-tight text-foreground">
        {t('auth.signInTitle')}
      </h1>
      <CardDescription>{t('auth.signInDescription')}</CardDescription>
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
          <label for="login-email" class="text-sm font-medium leading-none text-foreground">
            {t('auth.email')}
          </label>
          <Input
            id="login-email"
            bind:value={form.email}
            type="email"
            inputmode="email"
            autocomplete="username"
            name="email"
            required
            aria-invalid={form.errors.email || emailError ? 'true' : undefined}
            aria-describedby={emailDescribedBy}
            oninput={() => form.clearErrors('email')}
            onblur={() => (dirty.email = true)}
          />
          {#if form.errors.email}
            <p
              id="login-email-server-error"
              role="alert"
              class="flex items-center gap-1.5 text-sm font-medium text-destructive"
            >
              <CircleAlert class="size-4 shrink-0" aria-hidden="true" />
              <span>{form.errors.email}</span>
            </p>
          {:else if emailError}
            <p
              id="login-email-error"
              role="alert"
              class="flex items-center gap-1.5 text-sm font-medium text-destructive"
            >
              <CircleAlert class="size-4 shrink-0" aria-hidden="true" />
              <span>{emailError}</span>
            </p>
          {:else if dirty.email && emailValid}
            <p
              id="login-email-valid"
              aria-live="polite"
              class="flex items-center gap-1.5 text-sm font-medium text-success"
            >
              <CircleCheck class="size-4 shrink-0" aria-hidden="true" />
              <span>{t('validation.emailValid')}</span>
            </p>
          {:else}
            <p id="login-email-hint" class="text-xs text-muted-foreground">
              {t('validation.emailFormatHint')}
            </p>
          {/if}
        </div>

        <div class="grid gap-2">
          <div class="flex flex-wrap items-center justify-between gap-2">
            <label for="login-password" class="text-sm font-medium leading-none text-foreground">
              {t('auth.password')}
            </label>
            {#if canResetPassword}
              <Link href="/forgot-password" class={inlineLinkClass}>
                {t('auth.forgotPassword')}
              </Link>
            {/if}
          </div>
          <div
            oninput={() => form.clearErrors('password')}
            onfocusout={() => (dirty.password = true)}
          >
            <PasswordInput
              id="login-password"
              bind:value={form.password}
              autocomplete="current-password"
              name="password"
              required
              aria-invalid={form.errors.password || passwordError ? 'true' : undefined}
              aria-describedby={passwordDescribedBy}
            />
          </div>
          {#if form.errors.password}
            <p
              id="login-password-server-error"
              role="alert"
              class="flex items-center gap-1.5 text-sm font-medium text-destructive"
            >
              <CircleAlert class="size-4 shrink-0" aria-hidden="true" />
              <span>{form.errors.password}</span>
            </p>
          {:else if passwordError}
            <p
              id="login-password-error"
              role="alert"
              class="flex items-center gap-1.5 text-sm font-medium text-destructive"
            >
              <CircleAlert class="size-4 shrink-0" aria-hidden="true" />
              <span>{passwordError}</span>
            </p>
          {/if}
        </div>

        <label
          for="login-remember"
          class="flex min-h-10 w-fit cursor-pointer items-center gap-2 text-sm text-foreground"
        >
          <input
            id="login-remember"
            bind:checked={form.remember}
            type="checkbox"
            name="remember"
            class="size-4 rounded border-input accent-primary"
          />
          <span>{t('auth.rememberMe')}</span>
        </label>

        <Button type="submit" class="w-full" disabled={form.processing}>
          {#if form.processing}
            <LoaderCircle class="size-4 animate-spin" aria-hidden="true" />
          {/if}
          {t('auth.signIn')}
        </Button>
      </form>

      {#if hasAlternatives}
        <div class="flex items-center gap-3">
          <Separator class="flex-1" />
          <span class="text-xs font-medium uppercase tracking-wide text-muted-foreground">
            {t('auth.orContinueWith')}
          </span>
          <Separator class="flex-1" />
        </div>

        <div class="grid gap-2">
          {#each socialProviders as provider (provider.id)}
            <a
              href={socialRedirectHref(provider.id)}
              class={providerLinkClass}
              onclick={() =>
                trackEvent('auth_login_submitted', {
                  method: 'social',
                  provider: provider.id,
                })}
            >
              <SocialProviderIcon providerId={provider.id} />
              <span>
                {t('auth.continueWith', {
                  provider: canonicalProviderLabel(provider.id, provider.label),
                })}
              </span>
            </a>
          {/each}

          {#if canPasskey}
            <Button
              variant="outline"
              type="button"
              disabled={passkeyProcessing}
              onclick={signInWithPasskey}
            >
              {#if passkeyProcessing}
                <LoaderCircle class="size-4 animate-spin" aria-hidden="true" />
              {:else}
                <KeyRound class="size-4" aria-hidden="true" />
              {/if}
              {t('auth.signInWithPasskey')}
            </Button>
            {#if passkeyError}
              <div role="alert">
                <Alert variant="destructive">
                  <CircleAlert
                    class="mt-0.5 size-5 shrink-0 text-destructive"
                    aria-hidden="true"
                  />
                  <AlertDescription class="text-foreground/90">{passkeyError}</AlertDescription>
                </Alert>
              </div>
            {/if}
          {/if}

          {#if canMagicLink}
            <Button
              variant="outline"
              type="button"
              aria-expanded={showMagicLink}
              aria-controls="magic-link-form"
              onclick={toggleMagicLink}
            >
              <Mail class="size-4" aria-hidden="true" />
              {t('auth.emailMagicLink')}
            </Button>

            {#if showMagicLink}
              <form
                id="magic-link-form"
                class="grid gap-3 rounded-lg border border-border bg-muted/30 p-4"
                novalidate
                onsubmit={(event) => { event.preventDefault(); requestMagicLink(); }}
              >
                <div class="grid gap-2">
                  <label
                    for="magic-link-email"
                    class="text-sm font-medium leading-none text-foreground"
                  >
                    {t('auth.email')}
                  </label>
                  <Input
                    id="magic-link-email"
                    bind:value={magicForm.email}
                    type="email"
                    inputmode="email"
                    autocomplete="email"
                    name="email"
                    required
                    aria-invalid={magicForm.errors.email || magicEmailError ? 'true' : undefined}
                    aria-describedby={magicEmailDescribedBy}
                    onblur={() => (dirty.magicEmail = true)}
                  />
                  {#if magicForm.errors.email}
                    <p
                      id="magic-link-email-server-error"
                      role="alert"
                      class="flex items-center gap-1.5 text-sm font-medium text-destructive"
                    >
                      <CircleAlert class="size-4 shrink-0" aria-hidden="true" />
                      <span>{magicForm.errors.email}</span>
                    </p>
                  {:else if magicEmailError}
                    <p
                      id="magic-link-email-error"
                      role="alert"
                      class="flex items-center gap-1.5 text-sm font-medium text-destructive"
                    >
                      <CircleAlert class="size-4 shrink-0" aria-hidden="true" />
                      <span>{magicEmailError}</span>
                    </p>
                  {:else if dirty.magicEmail && magicEmailValid}
                    <p
                      id="magic-link-email-valid"
                      aria-live="polite"
                      class="flex items-center gap-1.5 text-sm font-medium text-success"
                    >
                      <CircleCheck class="size-4 shrink-0" aria-hidden="true" />
                      <span>{t('validation.emailValid')}</span>
                    </p>
                  {:else}
                    <p id="magic-link-email-hint" class="text-xs text-muted-foreground">
                      {t('validation.emailFormatHint')}
                    </p>
                  {/if}
                </div>
                <Button type="submit" disabled={magicForm.processing}>
                  {#if magicForm.processing}
                    <LoaderCircle class="size-4 animate-spin" aria-hidden="true" />
                  {/if}
                  {t('auth.emailMagicLink')}
                </Button>
                {#if magicLinkSent}
                  <div role="status" aria-live="polite">
                    <Alert variant="success">
                      <CircleCheck
                        class="mt-0.5 size-5 shrink-0 text-success"
                        aria-hidden="true"
                      />
                      <AlertDescription class="text-foreground/90">
                        {t('auth.magicLinkSentNotice')}
                      </AlertDescription>
                    </Alert>
                  </div>
                {/if}
              </form>
            {/if}
          {/if}
        </div>
      {/if}
    </CardContent>

    {#if showRegistration}
      <CardFooter class="flex-wrap justify-center gap-1 text-sm">
        <span class="text-muted-foreground">{t('auth.noAccount')}</span>
        <Link href="/register" class={inlineLinkClass}>
          {t('auth.register')}
        </Link>
      </CardFooter>
    {/if}
  </Card>
</AuthLayout>
