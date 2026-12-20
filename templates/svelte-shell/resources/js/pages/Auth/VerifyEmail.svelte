<script lang="ts">
  import { Link, useForm } from '@inertiajs/svelte';
  import { CircleAlert, CircleCheck, LoaderCircle, LogOut, Mail } from '@lucide/svelte';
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
  import { useI18n } from '@/lib/i18n.svelte';
  import type { VerifyEmailPageProps } from '@/types/auth';

  let { verified = false, status = null }: VerifyEmailPageProps = $props();

  const i18n = useI18n();
  const t = i18n.t;

  const resendForm = useForm({});
  const logoutForm = useForm({});

  const inlineLinkClass =
    'inline-flex min-h-10 items-center justify-center gap-2 whitespace-nowrap rounded-md bg-primary px-4 py-2 text-sm font-medium text-primary-foreground transition-colors hover:bg-primary/90 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background';

  function resendVerification(): void {
    resendForm.post('/email/verification-notification', { preserveScroll: true });
  }

  function logout(): void {
    logoutForm.post('/logout');
  }
</script>

<AuthLayout>
  <Card>
    <CardHeader>
      <h1 class="text-xl font-semibold leading-none tracking-tight text-foreground">
        {t('auth.verifyEmailTitle')}
      </h1>
      <CardDescription>{t('auth.verifyEmailDescription')}</CardDescription>
    </CardHeader>

    <CardContent class="grid gap-4">
      {#if verified}
        <div role="status" aria-live="polite">
          <Alert variant="success">
            <CircleCheck class="mt-0.5 size-5 shrink-0 text-success" aria-hidden="true" />
            <div class="grid gap-1">
              <AlertTitle>E-mail verified</AlertTitle>
              <AlertDescription class="text-foreground/90">
                Your e-mail address is confirmed. You can continue to your dashboard.
              </AlertDescription>
            </div>
          </Alert>
        </div>
      {/if}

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

      {#if resendForm.hasErrors}
        <div role="alert">
          <Alert variant="destructive">
            <CircleAlert class="mt-0.5 size-5 shrink-0 text-destructive" aria-hidden="true" />
            <div class="grid gap-1">
              <AlertTitle>{t('flash.error')}</AlertTitle>
              <AlertDescription class="text-foreground/90">
                We could not resend the verification e-mail. Please try again.
              </AlertDescription>
            </div>
          </Alert>
        </div>
      {/if}

      {#if !verified}
        <div class="grid gap-2">
          <form onsubmit={(event) => { event.preventDefault(); resendVerification(); }}>
            <Button type="submit" variant="outline" class="w-full" disabled={resendForm.processing}>
              {#if resendForm.processing}
                <LoaderCircle class="size-4 animate-spin" aria-hidden="true" />
              {:else}
                <Mail class="size-4" aria-hidden="true" />
              {/if}
              {t('auth.resendVerification')}
            </Button>
          </form>
        </div>
      {/if}

      <div class="grid gap-2">
        {#if verified}
          <Link href="/dashboard" class={inlineLinkClass}>
            {t('nav.dashboard')}
          </Link>
        {/if}
        <form onsubmit={(event) => { event.preventDefault(); logout(); }}>
          <Button type="submit" variant="outline" class="w-full" disabled={logoutForm.processing}>
            {#if logoutForm.processing}
              <LoaderCircle class="size-4 animate-spin" aria-hidden="true" />
            {:else}
              <LogOut class="size-4" aria-hidden="true" />
            {/if}
            {t('auth.logout')}
          </Button>
        </form>
      </div>
    </CardContent>

    {#if !verified && status !== undefined && status !== null}
      <CardFooter class="justify-center">
        <p class="text-center text-sm text-muted-foreground">
          {t('auth.verificationSent')}
        </p>
      </CardFooter>
    {/if}
  </Card>
</AuthLayout>
