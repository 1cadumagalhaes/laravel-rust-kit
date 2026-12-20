<script lang="ts">
  import { Link, useForm } from '@inertiajs/svelte';
  import { CircleAlert, CircleCheck, LoaderCircle, Mail } from '@lucide/svelte';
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
  import { useI18n } from '@/lib/i18n.svelte';
  import { isValidEmail } from '@/lib/validation';
  import type { ForgotPasswordPageProps } from '@/types/auth';

  let { canLogin, status = null }: ForgotPasswordPageProps = $props();

  const i18n = useI18n();
  const t = i18n.t;

  const form = useForm({ email: '' });

  let emailDirty = $state(false);
  let submitAttempted = $state(false);

  const emailValid = $derived(form.email.trim() !== '' && isValidEmail(form.email));
  const emailError = $derived.by<string | null>(() => {
    if (!emailDirty && !submitAttempted) {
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
  const emailDescribedBy = $derived.by<string>(() => {
    if (form.errors.email) {
      return 'forgot-password-email-server-error';
    }
    if (emailError) {
      return 'forgot-password-email-error';
    }
    if (emailDirty && emailValid) {
      return 'forgot-password-email-valid';
    }
    return 'forgot-password-email-hint';
  });

  const inlineLinkClass =
    'inline-flex min-h-10 items-center rounded-sm text-sm font-medium text-primary underline-offset-4 hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background';

  function focusEmail(): void {
    document.getElementById('forgot-password-email')?.focus();
  }

  function submit(): void {
    submitAttempted = true;
    emailDirty = true;
    if (emailError) {
      focusEmail();
      return;
    }
    form.post('/forgot-password', {
      preserveScroll: true,
      onError: () => focusEmail(),
    });
  }
</script>

<AuthLayout>
  <Card>
    <CardHeader>
      <h1 class="text-xl font-semibold leading-none tracking-tight text-foreground">
        {t('auth.forgotPasswordTitle')}
      </h1>
      <CardDescription>{t('auth.forgotPasswordDescription')}</CardDescription>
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
        {#if submitAttempted && emailError}
          <Alert variant="destructive" role="alert">
            <CircleAlert class="mt-0.5 size-5 shrink-0 text-destructive" aria-hidden="true" />
            <AlertDescription class="text-foreground/90">
              {t('validation.fixErrors')}
            </AlertDescription>
          </Alert>
        {/if}

        <div class="grid gap-2">
          <label
            for="forgot-password-email"
            class="text-sm font-medium leading-none text-foreground"
          >
            {t('auth.email')}
          </label>
          <Input
            id="forgot-password-email"
            bind:value={form.email}
            type="email"
            inputmode="email"
            autocomplete="email"
            name="email"
            required
            aria-invalid={form.errors.email || emailError ? 'true' : undefined}
            aria-describedby={emailDescribedBy}
            oninput={() => form.clearErrors('email')}
            onblur={() => (emailDirty = true)}
          />
          {#if form.errors.email}
            <p
              id="forgot-password-email-server-error"
              role="alert"
              class="flex items-center gap-1.5 text-sm font-medium text-destructive"
            >
              <CircleAlert class="size-4 shrink-0" aria-hidden="true" />
              <span>{form.errors.email}</span>
            </p>
          {:else if emailError}
            <p
              id="forgot-password-email-error"
              role="alert"
              class="flex items-center gap-1.5 text-sm font-medium text-destructive"
            >
              <CircleAlert class="size-4 shrink-0" aria-hidden="true" />
              <span>{emailError}</span>
            </p>
          {:else if emailDirty && emailValid}
            <p
              id="forgot-password-email-valid"
              aria-live="polite"
              class="flex items-center gap-1.5 text-sm font-medium text-success"
            >
              <CircleCheck class="size-4 shrink-0" aria-hidden="true" />
              <span>{t('validation.emailValid')}</span>
            </p>
          {:else}
            <p id="forgot-password-email-hint" class="text-xs text-muted-foreground">
              {t('validation.emailFormatHint')}
            </p>
          {/if}
        </div>

        <Button type="submit" class="w-full" disabled={form.processing}>
          {#if form.processing}
            <LoaderCircle class="size-4 animate-spin" aria-hidden="true" />
          {:else}
            <Mail class="size-4" aria-hidden="true" />
          {/if}
          {t('auth.emailPasswordResetLink')}
        </Button>
      </form>
    </CardContent>

    {#if canLogin}
      <CardFooter class="justify-center">
        <Link href="/login" class={inlineLinkClass}>
          {t('auth.backToSignIn')}
        </Link>
      </CardFooter>
    {/if}
  </Card>
</AuthLayout>
