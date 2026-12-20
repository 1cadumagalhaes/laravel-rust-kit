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
  import type { MagicLinkPageProps } from '@/types/auth';

  let { mode, confirmUrl = null, csrfToken = null, status = null }: MagicLinkPageProps =
    $props();

  const i18n = useI18n();
  const t = i18n.t;

  const requestForm = useForm({ email: '' });

  const isConfirmMode = $derived(mode === 'confirm');
  const confirmTarget = $derived.by(() => {
    const value = (confirmUrl ?? '').trim();
    return value === '' ? null : value;
  });

  const inlineLinkClass =
    'inline-flex min-h-10 items-center rounded-sm text-sm font-medium text-primary underline-offset-4 hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background';

  function requestMagicLink(): void {
    requestForm.post('/auth/magic-link', {
      preserveScroll: true,
      onSuccess: () => {
        requestForm.reset('email');
      },
    });
  }
</script>

<AuthLayout>
  <Card>
    <CardHeader>
      <h1 class="text-xl font-semibold leading-none tracking-tight text-foreground">
        {isConfirmMode ? t('auth.magicLinkTitle') : t('auth.emailMagicLink')}
      </h1>
      <CardDescription>
        {isConfirmMode
          ? t('auth.magicLinkConfirmDescription')
          : 'Enter your e-mail address and we will send you a one-time sign-in link.'}
      </CardDescription>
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

      {#if isConfirmMode}
        {#if !confirmTarget}
          <div role="alert">
            <Alert variant="destructive">
              <CircleAlert class="mt-0.5 size-5 shrink-0 text-destructive" aria-hidden="true" />
              <div class="grid gap-1">
                <AlertTitle>This sign-in link is incomplete</AlertTitle>
                <AlertDescription class="text-foreground/90">
                  The confirmation target is missing. Request a new link from the sign-in page.
                </AlertDescription>
              </div>
            </Alert>
          </div>
        {:else}
          <!-- GET-safe confirmation: zero writes on mount or GET; user must submit explicitly. -->
          <form method="post" action={confirmTarget} class="grid gap-3">
            {#if csrfToken}
              <input type="hidden" name="_token" value={csrfToken} />
            {/if}
            <Button type="submit" class="w-full">
              <Mail class="size-4" aria-hidden="true" />
              {t('auth.magicLinkConfirm')}
            </Button>
          </form>
        {/if}
      {:else}
        <form
          class="grid gap-4"
          novalidate
          onsubmit={(event) => { event.preventDefault(); requestMagicLink(); }}
        >
          <div class="grid gap-2">
            <label
              for="magic-link-request-email"
              class="text-sm font-medium leading-none text-foreground"
            >
              {t('auth.email')}
            </label>
            <Input
              id="magic-link-request-email"
              bind:value={requestForm.email}
              type="email"
              inputmode="email"
              autocomplete="email"
              name="email"
              required
              aria-invalid={requestForm.errors.email ? 'true' : undefined}
              aria-describedby={requestForm.errors.email
                ? 'magic-link-request-email-error'
                : undefined}
            />
            {#if requestForm.errors.email}
              <p
                id="magic-link-request-email-error"
                role="alert"
                class="text-sm font-medium text-destructive"
              >
                {requestForm.errors.email}
              </p>
            {/if}
          </div>

          <Button type="submit" class="w-full" disabled={requestForm.processing}>
            {#if requestForm.processing}
              <LoaderCircle class="size-4 animate-spin" aria-hidden="true" />
            {:else}
              <Mail class="size-4" aria-hidden="true" />
            {/if}
            {t('auth.emailMagicLink')}
          </Button>
        </form>
      {/if}
    </CardContent>

    <CardFooter class="justify-center">
      <Link href="/login" class={inlineLinkClass}>
        {t('auth.backToSignIn')}
      </Link>
    </CardFooter>
  </Card>
</AuthLayout>
