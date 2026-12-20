<script lang="ts">
  import { Link, useForm } from '@inertiajs/svelte';
  import { CircleCheck, Info, LoaderCircle } from '@lucide/svelte';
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
  import Separator from '@/components/ui/Separator.svelte';
  import { useI18n } from '@/lib/i18n.svelte';
  import { useShell } from '@/lib/shell.svelte';
  import type { RegisterPageProps } from '@/types/auth';
  import type { AccountMode } from '@/types/generated';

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

  const ACCOUNT_MODE_NOTES: Record<AccountMode, string> = {
    personal_only: 'This application uses personal accounts.',
    organizations_only: 'This application uses organization accounts.',
    both: 'Personal and organization accounts are supported.',
  };

  const accountModeNote = $derived(ACCOUNT_MODE_NOTES[shell.props.accountMode]);
  const providerLinkClass =
    'inline-flex min-h-10 w-full items-center justify-center gap-2 whitespace-nowrap rounded-md border border-input bg-background px-4 py-2 text-sm font-medium text-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background';
  const inlineLinkClass =
    'inline-flex min-h-10 items-center rounded-sm text-sm font-medium text-primary underline-offset-4 hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background';

  function socialRedirectHref(providerId: string): string {
    return `/auth/social/${encodeURIComponent(providerId)}/redirect`;
  }

  function submit(): void {
    form.post('/register', { preserveScroll: true });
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
            aria-invalid={form.errors.name ? 'true' : undefined}
            aria-describedby={form.errors.name ? 'register-name-error' : undefined}
          />
          {#if form.errors.name}
            <p id="register-name-error" role="alert" class="text-sm font-medium text-destructive">
              {form.errors.name}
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
            aria-invalid={form.errors.email ? 'true' : undefined}
            aria-describedby={form.errors.email ? 'register-email-error' : undefined}
          />
          {#if form.errors.email}
            <p id="register-email-error" role="alert" class="text-sm font-medium text-destructive">
              {form.errors.email}
            </p>
          {/if}
        </div>

        <div class="grid gap-2">
          <label for="register-password" class="text-sm font-medium leading-none text-foreground">
            {t('auth.password')}
          </label>
          <Input
            id="register-password"
            bind:value={form.password}
            type="password"
            autocomplete="new-password"
            name="password"
            required
            aria-invalid={form.errors.password ? 'true' : undefined}
            aria-describedby={form.errors.password ? 'register-password-error' : undefined}
          />
          {#if form.errors.password}
            <p
              id="register-password-error"
              role="alert"
              class="text-sm font-medium text-destructive"
            >
              {form.errors.password}
            </p>
          {/if}
        </div>

        <div class="grid gap-2">
          <label
            for="register-password-confirmation"
            class="text-sm font-medium leading-none text-foreground"
          >
            {t('auth.confirmPassword')}
          </label>
          <Input
            id="register-password-confirmation"
            bind:value={form.password_confirmation}
            type="password"
            autocomplete="new-password"
            name="password_confirmation"
            required
            aria-invalid={form.errors.password_confirmation ? 'true' : undefined}
            aria-describedby={form.errors.password_confirmation
              ? 'register-password-confirmation-error'
              : undefined}
          />
          {#if form.errors.password_confirmation}
            <p
              id="register-password-confirmation-error"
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
              {t('auth.continueWith', { provider: provider.label })}
            </a>
          {/each}
        </div>
      {/if}

      {#if emailVerificationRequired}
        <p class="flex items-start gap-2 text-sm text-muted-foreground">
          <Info class="mt-0.5 size-4 shrink-0 text-info" aria-hidden="true" />
          <span>You will need to verify your e-mail address after signing up.</span>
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
