<script lang="ts">
  import { useForm } from '@inertiajs/svelte';
  import { CircleAlert, CircleCheck, Loader2, Mail, Save, TriangleAlert } from '@lucide/svelte';
  import { tick } from 'svelte';
  import SettingsLayout from '@/layouts/SettingsLayout.svelte';
  import Alert from '@/components/ui/Alert.svelte';
  import AlertDescription from '@/components/ui/AlertDescription.svelte';
  import AlertTitle from '@/components/ui/AlertTitle.svelte';
  import Badge from '@/components/ui/Badge.svelte';
  import Button from '@/components/ui/Button.svelte';
  import Card from '@/components/ui/Card.svelte';
  import CardContent from '@/components/ui/CardContent.svelte';
  import CardHeader from '@/components/ui/CardHeader.svelte';
  import CardTitle from '@/components/ui/CardTitle.svelte';
  import Input from '@/components/ui/Input.svelte';
  import { useI18n } from '@/lib/i18n.svelte';
  import { isValidEmail } from '@/lib/validation';
  import type { ProfileSettingsPageProps } from '@/types/pages';

  let {
    user,
    canChangeEmail,
    status = null,
  }: ProfileSettingsPageProps = $props();

  const i18n = useI18n();
  const t = i18n.t;
  const formatDate = i18n.formatDate;

  // svelte-ignore state_referenced_locally
  const form = useForm({
    name: user.name,
    email: user.email,
  });
  const resendForm = useForm({});

  let dirty = $state({ name: false, email: false });
  let submitAttempted = $state(false);

  const emailUnverified = $derived(user.emailVerifiedAt === null);
  const verifiedLabel = $derived(formatDate(user.emailVerifiedAt));

  const nameError = $derived.by<string | null>(() => {
    if (!dirty.name && !submitAttempted) {
      return null;
    }
    return form.name.trim() === '' ? t('validation.nameRequired') : null;
  });

  const emailValid = $derived(
    canChangeEmail && form.email.trim() !== '' && isValidEmail(form.email),
  );
  const emailError = $derived.by<string | null>(() => {
    if (!canChangeEmail) {
      return null;
    }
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

  const hasClientErrors = $derived(nameError !== null || emailError !== null);

  const nameDescribedBy = $derived.by<string | undefined>(() => {
    if (form.errors.name) {
      return 'profile-name-server-error';
    }
    if (nameError) {
      return 'profile-name-error';
    }
    return undefined;
  });

  const emailDescribedBy = $derived.by<string | undefined>(() => {
    const ids: string[] = [];
    if (!canChangeEmail) {
      ids.push('profile-email-hint');
    }
    if (form.errors.email) {
      ids.push('profile-email-server-error');
    } else if (emailError) {
      ids.push('profile-email-error');
    } else if (canChangeEmail && dirty.email && emailValid) {
      ids.push('profile-email-valid');
    } else if (canChangeEmail) {
      ids.push('profile-email-format-hint');
    }
    return ids.length > 0 ? ids.join(' ') : undefined;
  });

  function focusFirstInvalidField(): void {
    if (form.errors.name || nameError) {
      document.getElementById('profile-name')?.focus();
      return;
    }
    if (canChangeEmail && (form.errors.email || emailError)) {
      document.getElementById('profile-email')?.focus();
    }
  }

  function save(): void {
    submitAttempted = true;
    dirty.name = true;
    if (canChangeEmail) {
      dirty.email = true;
    }
    if (hasClientErrors) {
      void tick().then(() => focusFirstInvalidField());
      return;
    }
    form.post('/settings/profile', {
      preserveScroll: true,
      onError: () => {
        void tick().then(() => focusFirstInvalidField());
      },
    });
  }

  function resendVerification(): void {
    resendForm.post('/email/verification-notification', { preserveScroll: true });
  }
</script>

<svelte:head>
  <title>{t('settings.profile.title')}</title>
</svelte:head>

<SettingsLayout>
  <div class="grid gap-6">
    <header class="grid gap-1">
      <h1 class="text-2xl font-semibold tracking-tight text-foreground">
        {t('settings.profile.title')}
      </h1>
      <p class="text-sm text-muted-foreground">{t('settings.profile.description')}</p>
    </header>

    {#if status}
      <div role="status" aria-live="polite">
        <Alert variant="success">
          <CircleCheck class="mt-0.5 size-5 shrink-0 text-success" aria-hidden="true" />
          <div class="grid gap-1">
            <AlertTitle>{t('flash.success')}</AlertTitle>
            <AlertDescription class="text-foreground/90">{status}</AlertDescription>
          </div>
        </Alert>
      </div>
    {/if}

    {#if emailUnverified}
      <div role="status">
        <Alert variant="warning">
          <TriangleAlert class="mt-0.5 size-5 shrink-0 text-warning" aria-hidden="true" />
          <div class="grid flex-1 gap-3">
            <div class="grid gap-1">
              <AlertTitle>{t('user.emailUnverified')}</AlertTitle>
              <AlertDescription class="text-foreground/90">
                {t('settings.profile.verifyEmailDescription')}
              </AlertDescription>
            </div>
            <div>
              <Button
                variant="outline"
                type="button"
                disabled={resendForm.processing}
                onclick={resendVerification}
              >
                {#if resendForm.processing}
                  <Loader2 class="size-4 animate-spin" aria-hidden="true" />
                {:else}
                  <Mail class="size-4" aria-hidden="true" />
                {/if}
                {t('auth.resendVerification')}
              </Button>
            </div>
          </div>
        </Alert>
      </div>
    {/if}

    <Card>
      <CardHeader>
        <CardTitle as="h2" class="text-lg">
          {t('settings.profile.accountDetails')}
        </CardTitle>
      </CardHeader>
      <CardContent>
        <form
          class="grid gap-4"
          novalidate
          onsubmit={(event) => {
            event.preventDefault();
            save();
          }}
        >
          {#if submitAttempted && hasClientErrors}
            <Alert variant="destructive" role="alert">
              <CircleAlert class="mt-0.5 size-5 shrink-0 text-destructive" aria-hidden="true" />
              <AlertDescription class="text-foreground/90">
                {t('validation.fixErrors')}
              </AlertDescription>
            </Alert>
          {/if}

          <div class="grid gap-2">
            <label for="profile-name" class="text-sm font-medium leading-none text-foreground">
              {t('auth.name')}
            </label>
            <Input
              id="profile-name"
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
                id="profile-name-server-error"
                role="alert"
                class="flex items-center gap-1.5 text-sm font-medium text-destructive"
              >
                <CircleAlert class="size-4 shrink-0" aria-hidden="true" />
                <span>{form.errors.name}</span>
              </p>
            {:else if nameError}
              <p
                id="profile-name-error"
                role="alert"
                class="flex items-center gap-1.5 text-sm font-medium text-destructive"
              >
                <CircleAlert class="size-4 shrink-0" aria-hidden="true" />
                <span>{nameError}</span>
              </p>
            {/if}
          </div>

          <div class="grid gap-2">
            <label for="profile-email" class="text-sm font-medium leading-none text-foreground">
              {t('auth.email')}
            </label>
            <Input
              id="profile-email"
              bind:value={form.email}
              type="email"
              inputmode="email"
              autocomplete="email"
              name="email"
              disabled={!canChangeEmail}
              aria-invalid={form.errors.email || emailError ? 'true' : undefined}
              aria-describedby={emailDescribedBy}
              oninput={() => form.clearErrors('email')}
              onblur={() => (dirty.email = true)}
            />
            {#if !canChangeEmail}
              <p id="profile-email-hint" class="text-sm text-muted-foreground">
                {t('settings.profile.emailDisabledHint')}
              </p>
            {/if}
            {#if form.errors.email}
              <p
                id="profile-email-server-error"
                role="alert"
                class="flex items-center gap-1.5 text-sm font-medium text-destructive"
              >
                <CircleAlert class="size-4 shrink-0" aria-hidden="true" />
                <span>{form.errors.email}</span>
              </p>
            {:else if emailError}
              <p
                id="profile-email-error"
                role="alert"
                class="flex items-center gap-1.5 text-sm font-medium text-destructive"
              >
                <CircleAlert class="size-4 shrink-0" aria-hidden="true" />
                <span>{emailError}</span>
              </p>
            {:else if canChangeEmail && dirty.email && emailValid}
              <p
                id="profile-email-valid"
                aria-live="polite"
                class="flex items-center gap-1.5 text-sm font-medium text-success"
              >
                <CircleCheck class="size-4 shrink-0" aria-hidden="true" />
                <span>{t('validation.emailValid')}</span>
              </p>
            {:else if canChangeEmail}
              <p id="profile-email-format-hint" class="text-xs text-muted-foreground">
                {t('validation.emailFormatHint')}
              </p>
            {/if}
          </div>

          <div class="flex flex-wrap items-center gap-2 text-sm">
            <Badge variant={emailUnverified ? 'warning' : 'success'}>
              {#if emailUnverified}
                <CircleAlert class="size-3" aria-hidden="true" />
              {:else}
                <CircleCheck class="size-3" aria-hidden="true" />
              {/if}
              {emailUnverified ? t('user.emailUnverified') : t('settings.profile.emailVerified')}
            </Badge>
            {#if verifiedLabel}
              <span class="text-muted-foreground tabular-nums">
                {verifiedLabel}
              </span>
            {/if}
          </div>

          <div class="flex justify-end">
            <Button type="submit" disabled={form.processing}>
              {#if form.processing}
                <Loader2 class="size-4 animate-spin" aria-hidden="true" />
              {:else}
                <Save class="size-4" aria-hidden="true" />
              {/if}
              {t('common.save')}
            </Button>
          </div>
        </form>
      </CardContent>
    </Card>
  </div>
</SettingsLayout>
