<script lang="ts">
  import { Link, useForm } from '@inertiajs/svelte';
  import { CircleAlert, CircleCheck, LoaderCircle, Lock } from '@lucide/svelte';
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

  const inlineLinkClass =
    'inline-flex min-h-10 items-center rounded-sm text-sm font-medium text-primary underline-offset-4 hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background';

  function submit(): void {
    form.post('/reset-password', { preserveScroll: true });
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
              <AlertTitle>Reset link problem</AlertTitle>
              <AlertDescription class="text-foreground/90">{form.errors.token}</AlertDescription>
            </div>
          </Alert>
        </div>
      {/if}

      <form class="grid gap-4" novalidate onsubmit={(event) => { event.preventDefault(); submit(); }}>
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
            aria-invalid={form.errors.email ? 'true' : undefined}
            aria-describedby={form.errors.email ? 'reset-password-email-error' : undefined}
          />
          {#if form.errors.email}
            <p
              id="reset-password-email-error"
              role="alert"
              class="text-sm font-medium text-destructive"
            >
              {form.errors.email}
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
          <Input
            id="reset-password-password"
            bind:value={form.password}
            type="password"
            autocomplete="new-password"
            name="password"
            required
            aria-invalid={form.errors.password ? 'true' : undefined}
            aria-describedby={form.errors.password ? 'reset-password-password-error' : undefined}
          />
          {#if form.errors.password}
            <p
              id="reset-password-password-error"
              role="alert"
              class="text-sm font-medium text-destructive"
            >
              {form.errors.password}
            </p>
          {/if}
        </div>

        <div class="grid gap-2">
          <label
            for="reset-password-confirmation"
            class="text-sm font-medium leading-none text-foreground"
          >
            {t('auth.confirmPassword')}
          </label>
          <Input
            id="reset-password-confirmation"
            bind:value={form.password_confirmation}
            type="password"
            autocomplete="new-password"
            name="password_confirmation"
            required
            aria-invalid={form.errors.password_confirmation ? 'true' : undefined}
            aria-describedby={form.errors.password_confirmation
              ? 'reset-password-confirmation-error'
              : undefined}
          />
          {#if form.errors.password_confirmation}
            <p
              id="reset-password-confirmation-error"
              role="alert"
              class="text-sm font-medium text-destructive"
            >
              {form.errors.password_confirmation}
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
