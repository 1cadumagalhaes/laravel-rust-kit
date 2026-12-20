<script lang="ts">
  import { Link, useForm } from '@inertiajs/svelte';
  import { CircleCheck, LoaderCircle, ShieldCheck } from '@lucide/svelte';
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
  import type { MfaChallengePageProps } from '@/types/auth';

  let { recoveryCodesEnabled = false, status = null }: MfaChallengePageProps = $props();

  const i18n = useI18n();
  const t = i18n.t;

  let recoveryMode = $state(false);

  const totpForm = useForm({ code: '' });
  const recoveryForm = useForm({ recovery_code: '' });

  const recoveryAllowed = $derived(recoveryCodesEnabled);

  const inlineLinkClass =
    'inline-flex min-h-10 items-center rounded-sm text-sm font-medium text-primary underline-offset-4 hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background';

  function submitTotp(): void {
    totpForm.post('/two-factor-challenge', { preserveScroll: true });
  }

  function submitRecovery(): void {
    recoveryForm.post('/two-factor-challenge', { preserveScroll: true });
  }

  function toggleRecoveryMode(): void {
    recoveryMode = !recoveryMode;
    totpForm.clearErrors();
    recoveryForm.clearErrors();
  }
</script>

<AuthLayout>
  <Card>
    <CardHeader>
      <h1 class="text-xl font-semibold leading-none tracking-tight text-foreground">
        {t('auth.mfaTitle')}
      </h1>
      <CardDescription>{t('auth.mfaDescription')}</CardDescription>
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

      {#if !recoveryMode}
        <form
          class="grid gap-4"
          novalidate
          onsubmit={(event) => { event.preventDefault(); submitTotp(); }}
        >
          <div class="grid gap-2">
            <label for="mfa-code" class="text-sm font-medium leading-none text-foreground">
              {t('auth.mfaCode')}
            </label>
            <Input
              id="mfa-code"
              bind:value={totpForm.code}
              type="text"
              inputmode="numeric"
              autocomplete="one-time-code"
              name="code"
              pattern="[0-9]{6}"
              maxlength={6}
              required
              class="text-center font-mono tracking-[0.35em] tabular-nums"
              aria-invalid={totpForm.errors.code ? 'true' : undefined}
              aria-describedby={totpForm.errors.code ? 'mfa-code-error' : undefined}
            />
            {#if totpForm.errors.code}
              <p id="mfa-code-error" role="alert" class="text-sm font-medium text-destructive">
                {totpForm.errors.code}
              </p>
            {/if}
          </div>

          <Button type="submit" class="w-full" disabled={totpForm.processing}>
            {#if totpForm.processing}
              <LoaderCircle class="size-4 animate-spin" aria-hidden="true" />
            {:else}
              <ShieldCheck class="size-4" aria-hidden="true" />
            {/if}
            {t('auth.mfaVerify')}
          </Button>
        </form>
      {:else}
        <form
          class="grid gap-4"
          novalidate
          onsubmit={(event) => { event.preventDefault(); submitRecovery(); }}
        >
          <div class="grid gap-2">
            <label
              for="mfa-recovery-code"
              class="text-sm font-medium leading-none text-foreground"
            >
              {t('auth.mfaRecoveryCodeLabel')}
            </label>
            <Input
              id="mfa-recovery-code"
              bind:value={recoveryForm.recovery_code}
              type="text"
              inputmode="text"
              autocomplete="off"
              name="recovery_code"
              spellcheck="false"
              required
              class="font-mono tabular-nums"
              aria-invalid={recoveryForm.errors.recovery_code ? 'true' : undefined}
              aria-describedby={recoveryForm.errors.recovery_code
                ? 'mfa-recovery-code-error'
                : undefined}
            />
            {#if recoveryForm.errors.recovery_code}
              <p
                id="mfa-recovery-code-error"
                role="alert"
                class="text-sm font-medium text-destructive"
              >
                {recoveryForm.errors.recovery_code}
              </p>
            {/if}
          </div>

          <Button type="submit" class="w-full" disabled={recoveryForm.processing}>
            {#if recoveryForm.processing}
              <LoaderCircle class="size-4 animate-spin" aria-hidden="true" />
            {:else}
              <ShieldCheck class="size-4" aria-hidden="true" />
            {/if}
            {t('auth.mfaVerify')}
          </Button>
        </form>
      {/if}

      {#if recoveryAllowed}
        <div class="flex justify-center">
          <Button variant="link" type="button" aria-pressed={recoveryMode} onclick={toggleRecoveryMode}>
            {recoveryMode ? t('auth.mfaUseAuthenticatorCode') : t('auth.mfaRecoveryCode')}
          </Button>
        </div>
      {/if}
    </CardContent>

    <CardFooter class="justify-center">
      <Link href="/login" class={inlineLinkClass}>
        {t('auth.backToSignIn')}
      </Link>
    </CardFooter>
  </Card>
</AuthLayout>
