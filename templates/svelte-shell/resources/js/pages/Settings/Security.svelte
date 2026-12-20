<script lang="ts">
  import { router, useForm } from '@inertiajs/svelte';
  import {
    Check,
    Circle,
    CircleAlert,
    CircleCheck,
    KeyRound,
    Link2,
    Loader2,
    Lock,
    LogOut,
    RefreshCw,
    ShieldCheck,
    ShieldOff,
    Trash2,
    TriangleAlert,
    Unlink,
  } from '@lucide/svelte';
  import { tick } from 'svelte';
  import SettingsLayout from '@/layouts/SettingsLayout.svelte';
  import SocialProviderIcon, {
    canonicalProviderLabel,
  } from '@/components/auth/SocialProviderIcon.svelte';
  import Alert from '@/components/ui/Alert.svelte';
  import AlertDescription from '@/components/ui/AlertDescription.svelte';
  import AlertTitle from '@/components/ui/AlertTitle.svelte';
  import Badge from '@/components/ui/Badge.svelte';
  import Button from '@/components/ui/Button.svelte';
  import Card from '@/components/ui/Card.svelte';
  import CardContent from '@/components/ui/CardContent.svelte';
  import CardDescription from '@/components/ui/CardDescription.svelte';
  import CardHeader from '@/components/ui/CardHeader.svelte';
  import CardTitle from '@/components/ui/CardTitle.svelte';
  import Dialog from '@/components/ui/Dialog.svelte';
  import Input from '@/components/ui/Input.svelte';
  import PasswordInput from '@/components/ui/PasswordInput.svelte';
  import Table from '@/components/ui/Table.svelte';
  import { useI18n } from '@/lib/i18n.svelte';
  import { evaluatePasswordStrength } from '@/lib/validation';
  import {
    csrfHeaders,
    extractErrorMessage,
    isWebAuthnSupported,
    serializeRegistrationCredential,
    toCreationOptions,
  } from '@/lib/webauthn';
  import type { PasskeyDto, SecuritySettingsPageProps } from '@/types/auth';

  interface TotpSetupPayload {
    secret: string;
    otpauthUrl: string;
    qrCodeSvg: string;
    recoveryCodes: string[];
  }

  let {
    emailVerified,
    totpEnabled,
    totpConfirmed,
    recoveryCodesRemaining,
    passkeys,
    sessions,
    socialProviders,
    linkedSocialProviders,
    status,
  }: SecuritySettingsPageProps = $props();

  const i18n = useI18n();
  const t = i18n.t;
  const formatDate = i18n.formatDate;

  const passwordForm = useForm({
    current_password: '',
    password: '',
    password_confirmation: '',
  });
  let passwordDirty = $state({
    current_password: false,
    password: false,
    password_confirmation: false,
  });
  let passwordSubmitAttempted = $state(false);
  let passkeyName = $state('');
  let totpConfirmCode = $state('');
  let totpConfirmError = $state<string | null>(null);

  let totpSetup = $state<TotpSetupPayload | null>(null);
  let freshRecoveryCodes = $state<string[]>([]);
  let totpBusy = $state(false);
  let totpError = $state<string | null>(null);
  let disableTotpError = $state<string | null>(null);

  let passkeyBusy = $state(false);
  let passkeyError = $state<string | null>(null);
  let removePasskeyOpen = $state(false);
  let passkeyToRemove = $state<PasskeyDto | null>(null);
  let removePasskeyBusy = $state(false);

  let disableTotpOpen = $state(false);

  let revokingSessionId = $state<string | null>(null);
  let revokingOthers = $state(false);
  let sessionError = $state<string | null>(null);

  let unlinkingProviderId = $state<string | null>(null);
  let socialError = $state<string | null>(null);

  let actionStatus = $state<string | null>(null);

  const totpQrDataUrl = $derived.by<string | null>(() => {
    const svg = totpSetup?.qrCodeSvg;
    if (!svg) {
      return null;
    }
    return `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`;
  });
  const totpNeedsConfirmation = $derived(
    (totpEnabled && !totpConfirmed) || totpSetup !== null,
  );
  const totpActive = $derived(totpEnabled && totpConfirmed);
  const totpStatusLabel = $derived.by<string>(() => {
    if (totpActive) {
      return t('settings.security.totp.statusEnabled');
    }
    if (totpNeedsConfirmation) {
      return t('settings.security.totp.statusPending');
    }
    return t('settings.security.totp.statusDisabled');
  });
  const removePasskeyDescription = $derived(
    t('settings.security.passkeys.removeDescription', {
      name: passkeyToRemove?.name ?? t('settings.security.passkeys.thisPasskey'),
    }),
  );
  const bannerStatus = $derived(actionStatus ?? status);

  const currentPasswordError = $derived.by<string | null>(() => {
    if (!passwordDirty.current_password && !passwordSubmitAttempted) {
      return null;
    }
    return passwordForm.current_password.length === 0
      ? t('validation.currentPasswordRequired')
      : null;
  });
  const passwordStrength = $derived(evaluatePasswordStrength(passwordForm.password));
  const showPasswordStrength = $derived(passwordForm.password.length > 0);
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
  const newPasswordError = $derived.by<string | null>(() => {
    if (!passwordDirty.password && !passwordSubmitAttempted) {
      return null;
    }
    return passwordForm.password.length === 0 ? t('validation.passwordRequired') : null;
  });
  const confirmMatchState = $derived.by<'idle' | 'match' | 'mismatch'>(() => {
    if (passwordForm.password_confirmation.length === 0) {
      return 'idle';
    }
    return passwordForm.password_confirmation === passwordForm.password ? 'match' : 'mismatch';
  });
  const confirmPasswordError = $derived.by<string | null>(() => {
    if (!passwordDirty.password_confirmation && !passwordSubmitAttempted) {
      return null;
    }
    if (passwordForm.password_confirmation.length === 0) {
      return t('validation.confirmPasswordRequired');
    }
    if (passwordForm.password_confirmation !== passwordForm.password) {
      return t('validation.passwordMismatch');
    }
    return null;
  });
  const hasPasswordClientErrors = $derived(
    currentPasswordError !== null ||
      newPasswordError !== null ||
      confirmPasswordError !== null,
  );
  const currentPasswordDescribedBy = $derived.by<string | undefined>(() => {
    if (passwordForm.errors.current_password) {
      return 'security-current-password-server-error';
    }
    if (currentPasswordError) {
      return 'security-current-password-error';
    }
    return undefined;
  });
  const newPasswordDescribedBy = $derived.by<string | undefined>(() => {
    const ids: string[] = [];
    if (passwordForm.errors.password) {
      ids.push('security-password-server-error');
    } else if (newPasswordError) {
      ids.push('security-password-error');
    }
    if (showPasswordStrength) {
      ids.push('security-password-strength');
    }
    return ids.length > 0 ? ids.join(' ') : undefined;
  });
  const confirmPasswordDescribedBy = $derived.by<string | undefined>(() => {
    if (passwordForm.errors.password_confirmation) {
      return 'security-password-confirmation-server-error';
    }
    if (confirmMatchState !== 'idle') {
      return 'security-password-confirmation-match';
    }
    if (confirmPasswordError) {
      return 'security-password-confirmation-error';
    }
    return undefined;
  });

  function focusById(id: string): void {
    void tick().then(() => {
      document.getElementById(id)?.focus();
    });
  }

  function focusFirstPasswordError(): void {
    if (passwordForm.errors.current_password || currentPasswordError) {
      focusById('security-current-password');
      return;
    }
    if (passwordForm.errors.password || newPasswordError) {
      focusById('security-password');
      return;
    }
    if (
      passwordForm.errors.password_confirmation ||
      confirmMatchState === 'mismatch' ||
      confirmPasswordError
    ) {
      focusById('security-password-confirmation');
    }
  }

  function formattedDate(iso: string | null): string {
    const formatted = formatDate(iso);
    return formatted === '' ? '—' : formatted;
  }

  function isSocialLinked(providerId: string): boolean {
    return linkedSocialProviders.includes(providerId);
  }

  function socialRedirectHref(providerId: string): string {
    return `/auth/social/${encodeURIComponent(providerId)}/redirect`;
  }

  function savePassword(): void {
    passwordSubmitAttempted = true;
    passwordDirty.current_password = true;
    passwordDirty.password = true;
    passwordDirty.password_confirmation = true;
    if (hasPasswordClientErrors) {
      focusFirstPasswordError();
      return;
    }
    passwordForm.put('/user/password', {
      preserveScroll: true,
      onSuccess: () => {
        passwordForm.reset();
        passwordDirty.current_password = false;
        passwordDirty.password = false;
        passwordDirty.password_confirmation = false;
        passwordSubmitAttempted = false;
      },
      onError: () => focusFirstPasswordError(),
    });
  }

  function openDisableTotpDialog(): void {
    disableTotpError = null;
    disableTotpOpen = true;
  }

  async function beginTotpSetup(): Promise<void> {
    totpError = null;
    totpConfirmError = null;
    actionStatus = null;
    totpBusy = true;
    try {
      const response = await fetch('/user/two-factor-authentication', {
        method: 'POST',
        credentials: 'same-origin',
        headers: csrfHeaders(),
        body: JSON.stringify({}),
      });
      const payload: unknown = await response.json().catch(() => null);
      if (!response.ok || typeof payload !== 'object' || payload === null) {
        totpError = extractErrorMessage(
          payload,
          t('settings.security.errors.startTotp'),
        );
        return;
      }
      const record = payload as Record<string, unknown>;
      const setup: TotpSetupPayload = {
        secret: typeof record.secret === 'string' ? record.secret : '',
        otpauthUrl: typeof record.otpauthUrl === 'string' ? record.otpauthUrl : '',
        qrCodeSvg: typeof record.qrCodeSvg === 'string' ? record.qrCodeSvg : '',
        recoveryCodes: Array.isArray(record.recoveryCodes)
          ? record.recoveryCodes.filter((code): code is string => typeof code === 'string')
          : [],
      };
      totpSetup = setup;
      freshRecoveryCodes = setup.recoveryCodes;
      router.reload();
    } catch (error) {
      totpError =
        error instanceof Error ? error.message : t('settings.security.errors.startTotp');
    } finally {
      totpBusy = false;
    }
  }

  async function confirmTotp(): Promise<void> {
    totpConfirmError = null;
    totpError = null;
    actionStatus = null;
    if (totpConfirmCode.trim() === '') {
      totpConfirmError = t('settings.security.errors.totpCodeRequired');
      focusById('totp-confirm-code');
      return;
    }
    totpBusy = true;
    try {
      const response = await fetch('/user/confirmed-two-factor-authentication', {
        method: 'POST',
        credentials: 'same-origin',
        headers: csrfHeaders(),
        body: JSON.stringify({ code: totpConfirmCode }),
      });
      const payload: unknown = await response.json().catch(() => null);
      if (!response.ok) {
        totpConfirmError = extractErrorMessage(
          payload,
          t('settings.security.errors.invalidCode'),
        );
        focusById('totp-confirm-code');
        return;
      }
      totpConfirmCode = '';
      totpSetup = null;
      actionStatus = t('settings.security.status.totpEnabled');
      router.reload();
    } catch (error) {
      totpError =
        error instanceof Error ? error.message : t('settings.security.errors.confirmTotp');
    } finally {
      totpBusy = false;
    }
  }

  async function disableTotp(): Promise<void> {
    disableTotpError = null;
    totpError = null;
    actionStatus = null;
    totpBusy = true;
    try {
      const response = await fetch('/user/two-factor-authentication', {
        method: 'DELETE',
        credentials: 'same-origin',
        headers: csrfHeaders(),
      });
      const payload: unknown = await response.json().catch(() => null);
      if (!response.ok) {
        disableTotpError = extractErrorMessage(
          payload,
          t('settings.security.errors.disableTotp'),
        );
        focusById('disable-totp-error');
        return;
      }
      totpSetup = null;
      freshRecoveryCodes = [];
      disableTotpOpen = false;
      actionStatus = t('settings.security.status.totpDisabled');
      router.reload();
    } catch (error) {
      disableTotpError =
        error instanceof Error ? error.message : t('settings.security.errors.disableTotp');
      focusById('disable-totp-error');
    } finally {
      totpBusy = false;
    }
  }

  async function regenerateRecoveryCodes(): Promise<void> {
    totpError = null;
    actionStatus = null;
    totpBusy = true;
    try {
      const response = await fetch('/user/two-factor-recovery-codes', {
        method: 'POST',
        credentials: 'same-origin',
        headers: csrfHeaders(),
        body: JSON.stringify({}),
      });
      const payload: unknown = await response.json().catch(() => null);
      if (!response.ok || typeof payload !== 'object' || payload === null) {
        totpError = extractErrorMessage(
          payload,
          t('settings.security.errors.regenerateRecoveryCodes'),
        );
        return;
      }
      const record = payload as Record<string, unknown>;
      freshRecoveryCodes = Array.isArray(record.recoveryCodes)
        ? record.recoveryCodes.filter((code): code is string => typeof code === 'string')
        : [];
      actionStatus = t('settings.security.status.recoveryCodesRegenerated');
      router.reload();
    } catch (error) {
      totpError =
        error instanceof Error
          ? error.message
          : t('settings.security.errors.regenerateRecoveryCodes');
    } finally {
      totpBusy = false;
    }
  }

  async function registerPasskey(): Promise<void> {
    passkeyError = null;
    actionStatus = null;
    const trimmedName = passkeyName.trim();
    if (trimmedName === '') {
      passkeyError = t('settings.security.errors.passkeyNameRequired');
      focusById('passkey-name');
      return;
    }
    if (!isWebAuthnSupported()) {
      passkeyError = t('settings.security.errors.passkeysUnsupported');
      return;
    }

    passkeyBusy = true;
    try {
      const optionsResponse = await fetch('/user/passkeys/options', {
        method: 'POST',
        credentials: 'same-origin',
        headers: csrfHeaders(),
        body: JSON.stringify({}),
      });
      const optionsPayload: unknown = await optionsResponse.json().catch(() => null);
      if (!optionsResponse.ok) {
        passkeyError = extractErrorMessage(
          optionsPayload,
          t('settings.security.errors.startPasskey'),
        );
        return;
      }

      const credential = await navigator.credentials.create({
        publicKey: toCreationOptions(optionsPayload),
      });
      if (!(credential instanceof PublicKeyCredential)) {
        passkeyError = t('settings.security.errors.passkeyCanceled');
        return;
      }

      const storeResponse = await fetch('/user/passkeys', {
        method: 'POST',
        credentials: 'same-origin',
        headers: csrfHeaders(),
        body: JSON.stringify({
          name: trimmedName,
          credential: serializeRegistrationCredential(credential),
        }),
      });
      const storePayload: unknown = await storeResponse.json().catch(() => null);
      if (!storeResponse.ok) {
        passkeyError = extractErrorMessage(
          storePayload,
          t('settings.security.errors.registerPasskey'),
        );
        return;
      }

      passkeyName = '';
      actionStatus = t('settings.security.status.passkeyRegistered');
      router.reload();
    } catch (error) {
      passkeyError =
        error instanceof Error ? error.message : t('settings.security.errors.passkeyFailed');
    } finally {
      passkeyBusy = false;
    }
  }

  function openRemovePasskey(passkey: PasskeyDto): void {
    passkeyToRemove = passkey;
    removePasskeyOpen = true;
  }

  function closeRemovePasskey(): void {
    removePasskeyOpen = false;
    passkeyToRemove = null;
  }

  async function confirmRemovePasskey(): Promise<void> {
    const passkey = passkeyToRemove;
    if (!passkey) {
      return;
    }
    passkeyError = null;
    removePasskeyBusy = true;
    try {
      const response = await fetch(`/user/passkeys/${encodeURIComponent(passkey.id)}`, {
        method: 'DELETE',
        credentials: 'same-origin',
        headers: csrfHeaders(),
      });
      if (!response.ok) {
        const payload: unknown = await response.json().catch(() => null);
        passkeyError = extractErrorMessage(
          payload,
          t('settings.security.errors.removePasskey'),
        );
        return;
      }
      closeRemovePasskey();
      actionStatus = t('settings.security.status.passkeyRemoved');
      router.reload();
    } catch (error) {
      passkeyError =
        error instanceof Error ? error.message : t('settings.security.errors.removePasskey');
    } finally {
      removePasskeyBusy = false;
    }
  }

  async function revokeSession(sessionId: string): Promise<void> {
    sessionError = null;
    revokingSessionId = sessionId;
    try {
      const response = await fetch(`/user/sessions/${encodeURIComponent(sessionId)}`, {
        method: 'DELETE',
        credentials: 'same-origin',
        headers: csrfHeaders(),
      });
      if (!response.ok) {
        const payload: unknown = await response.json().catch(() => null);
        sessionError = extractErrorMessage(
          payload,
          t('settings.security.errors.revokeSession'),
        );
        return;
      }
      actionStatus = t('settings.security.status.sessionRevoked');
      router.reload();
    } catch (error) {
      sessionError =
        error instanceof Error ? error.message : t('settings.security.errors.revokeSession');
    } finally {
      revokingSessionId = null;
    }
  }

  async function revokeOtherSessions(): Promise<void> {
    sessionError = null;
    revokingOthers = true;
    try {
      const response = await fetch('/user/sessions', {
        method: 'DELETE',
        credentials: 'same-origin',
        headers: csrfHeaders(),
      });
      if (!response.ok) {
        const payload: unknown = await response.json().catch(() => null);
        sessionError = extractErrorMessage(
          payload,
          t('settings.security.errors.revokeOtherSessions'),
        );
        return;
      }
      actionStatus = t('settings.security.status.otherSessionsRevoked');
      router.reload();
    } catch (error) {
      sessionError =
        error instanceof Error
          ? error.message
          : t('settings.security.errors.revokeOtherSessions');
    } finally {
      revokingOthers = false;
    }
  }

  async function unlinkSocialProvider(providerId: string): Promise<void> {
    socialError = null;
    unlinkingProviderId = providerId;
    try {
      const response = await fetch(`/user/social/${encodeURIComponent(providerId)}`, {
        method: 'DELETE',
        credentials: 'same-origin',
        headers: csrfHeaders(),
      });
      if (!response.ok) {
        const payload: unknown = await response.json().catch(() => null);
        socialError = extractErrorMessage(
          payload,
          t('settings.security.errors.unlinkProvider'),
        );
        return;
      }
      actionStatus = t('settings.security.status.socialDisconnected');
      router.reload();
    } catch (error) {
      socialError =
        error instanceof Error ? error.message : t('settings.security.errors.unlinkProvider');
    } finally {
      unlinkingProviderId = null;
    }
  }
</script>

<svelte:head>
  <title>{t('settings.security.title')}</title>
</svelte:head>

<SettingsLayout>
  <div class="grid gap-6">
    <header class="flex flex-wrap items-start justify-between gap-3">
      <div class="grid gap-1">
        <h1 class="text-2xl font-semibold tracking-tight text-foreground">
          {t('settings.security.title')}
        </h1>
        <p class="text-sm text-muted-foreground">{t('settings.security.description')}</p>
      </div>
      <Badge variant={emailVerified ? 'success' : 'warning'}>
        {#if emailVerified}
          <CircleCheck class="size-3" aria-hidden="true" />
        {:else}
          <TriangleAlert class="size-3" aria-hidden="true" />
        {/if}
        {emailVerified ? t('settings.profile.emailVerified') : t('user.emailUnverified')}
      </Badge>
    </header>

    {#if bannerStatus}
      <div role="status" aria-live="polite">
        <Alert variant="success">
          <CircleCheck class="mt-0.5 size-5 shrink-0 text-success" aria-hidden="true" />
          <div class="grid gap-1">
            <AlertTitle>{t('flash.success')}</AlertTitle>
            <AlertDescription class="text-foreground/90">{bannerStatus}</AlertDescription>
          </div>
        </Alert>
      </div>
    {/if}

    <Card>
      <CardHeader>
        <CardTitle as="h2" class="text-lg">
          {t('settings.security.password.title')}
        </CardTitle>
        <CardDescription>
          {t('settings.security.password.description')}
        </CardDescription>
      </CardHeader>
      <CardContent>
        <form
          class="grid gap-4"
          novalidate
          onsubmit={(event) => {
            event.preventDefault();
            savePassword();
          }}
        >
          {#if passwordSubmitAttempted && hasPasswordClientErrors}
            <Alert variant="destructive" role="alert">
              <CircleAlert class="mt-0.5 size-5 shrink-0 text-destructive" aria-hidden="true" />
              <AlertDescription class="text-foreground/90">
                {t('validation.fixErrors')}
              </AlertDescription>
            </Alert>
          {/if}

          <div class="grid gap-2">
            <label
              for="security-current-password"
              class="text-sm font-medium leading-none text-foreground"
            >
              {t('settings.security.password.current')}
            </label>
            <div
              oninput={() => passwordForm.clearErrors('current_password')}
              onfocusout={() => (passwordDirty.current_password = true)}
            >
              <PasswordInput
                id="security-current-password"
                bind:value={passwordForm.current_password}
                autocomplete="current-password"
                name="current_password"
                required
                aria-invalid={passwordForm.errors.current_password || currentPasswordError
                  ? 'true'
                  : undefined}
                aria-describedby={currentPasswordDescribedBy}
              />
            </div>
            {#if passwordForm.errors.current_password}
              <p
                id="security-current-password-server-error"
                role="alert"
                class="flex items-center gap-1.5 text-sm font-medium text-destructive"
              >
                <CircleAlert class="size-4 shrink-0" aria-hidden="true" />
                <span>{passwordForm.errors.current_password}</span>
              </p>
            {:else if currentPasswordError}
              <p
                id="security-current-password-error"
                role="alert"
                class="flex items-center gap-1.5 text-sm font-medium text-destructive"
              >
                <CircleAlert class="size-4 shrink-0" aria-hidden="true" />
                <span>{currentPasswordError}</span>
              </p>
            {/if}
          </div>

          <div class="grid gap-2">
            <label
              for="security-password"
              class="text-sm font-medium leading-none text-foreground"
            >
              {t('auth.newPassword')}
            </label>
            <div
              oninput={() => passwordForm.clearErrors('password')}
              onfocusout={() => (passwordDirty.password = true)}
            >
              <PasswordInput
                id="security-password"
                bind:value={passwordForm.password}
                autocomplete="new-password"
                name="password"
                required
                aria-invalid={passwordForm.errors.password || newPasswordError
                  ? 'true'
                  : undefined}
                aria-describedby={newPasswordDescribedBy}
              />
            </div>
            {#if passwordForm.errors.password}
              <p
                id="security-password-server-error"
                role="alert"
                class="flex items-center gap-1.5 text-sm font-medium text-destructive"
              >
                <CircleAlert class="size-4 shrink-0" aria-hidden="true" />
                <span>{passwordForm.errors.password}</span>
              </p>
            {:else if newPasswordError}
              <p
                id="security-password-error"
                role="alert"
                class="flex items-center gap-1.5 text-sm font-medium text-destructive"
              >
                <CircleAlert class="size-4 shrink-0" aria-hidden="true" />
                <span>{newPasswordError}</span>
              </p>
            {/if}
            {#if showPasswordStrength}
              <div id="security-password-strength" class="grid gap-2 pt-1">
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
                        <Circle
                          class="size-3.5 shrink-0 text-muted-foreground"
                          aria-hidden="true"
                        />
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
              for="security-password-confirmation"
              class="text-sm font-medium leading-none text-foreground"
            >
              {t('auth.confirmPassword')}
            </label>
            <div
              oninput={() => passwordForm.clearErrors('password_confirmation')}
              onfocusout={() => (passwordDirty.password_confirmation = true)}
            >
              <PasswordInput
                id="security-password-confirmation"
                bind:value={passwordForm.password_confirmation}
                autocomplete="new-password"
                name="password_confirmation"
                required
                aria-invalid={passwordForm.errors.password_confirmation ||
                confirmMatchState === 'mismatch' ||
                confirmPasswordError
                  ? 'true'
                  : undefined}
                aria-describedby={confirmPasswordDescribedBy}
              />
            </div>
            {#if passwordForm.errors.password_confirmation}
              <p
                id="security-password-confirmation-server-error"
                role="alert"
                class="flex items-center gap-1.5 text-sm font-medium text-destructive"
              >
                <CircleAlert class="size-4 shrink-0" aria-hidden="true" />
                <span>{passwordForm.errors.password_confirmation}</span>
              </p>
            {/if}
            {#if confirmMatchState !== 'idle' && !passwordForm.errors.password_confirmation}
              <p
                id="security-password-confirmation-match"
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
            {:else if confirmPasswordError && !passwordForm.errors.password_confirmation}
              <p
                id="security-password-confirmation-error"
                role="alert"
                class="flex items-center gap-1.5 text-sm font-medium text-destructive"
              >
                <CircleAlert class="size-4 shrink-0" aria-hidden="true" />
                <span>{confirmPasswordError}</span>
              </p>
            {/if}
          </div>

          <div class="flex justify-end">
            <Button type="submit" disabled={passwordForm.processing}>
              {#if passwordForm.processing}
                <Loader2 class="size-4 animate-spin" aria-hidden="true" />
              {:else}
                <Lock class="size-4" aria-hidden="true" />
              {/if}
              {t('settings.security.password.submit')}
            </Button>
          </div>
        </form>
      </CardContent>
    </Card>

    <Card>
      <CardHeader>
        <div class="flex flex-wrap items-start justify-between gap-3">
          <div class="grid gap-1.5">
            <CardTitle as="h2" class="text-lg">
              {t('settings.security.totp.title')}
            </CardTitle>
            <CardDescription>
              {t('settings.security.totp.description')}
            </CardDescription>
          </div>
          <Badge
            variant={totpActive ? 'success' : totpNeedsConfirmation ? 'warning' : 'secondary'}
          >
            {#if totpActive}
              <CircleCheck class="size-3" aria-hidden="true" />
            {:else if totpNeedsConfirmation}
              <TriangleAlert class="size-3" aria-hidden="true" />
            {:else}
              <ShieldOff class="size-3" aria-hidden="true" />
            {/if}
            {totpStatusLabel}
          </Badge>
        </div>
      </CardHeader>
      <CardContent class="grid gap-5">
        {#if totpError}
          <div role="alert">
            <Alert variant="destructive">
              <CircleAlert class="mt-0.5 size-5 shrink-0 text-destructive" aria-hidden="true" />
              <AlertDescription class="text-foreground/90">{totpError}</AlertDescription>
            </Alert>
          </div>
        {/if}

        {#if freshRecoveryCodes.length > 0}
          <div role="status">
            <Alert variant="warning">
              <TriangleAlert class="mt-0.5 size-5 shrink-0 text-warning" aria-hidden="true" />
              <div class="grid gap-2">
                <div class="grid gap-1">
                  <AlertTitle>{t('settings.security.recoveryCodes.title')}</AlertTitle>
                  <AlertDescription class="text-foreground/90">
                    {t('settings.security.recoveryCodes.description')}
                  </AlertDescription>
                </div>
                <ul class="grid gap-2 sm:grid-cols-2">
                  {#each freshRecoveryCodes as code (code)}
                    <li>
                      <code
                        class="block rounded-md border border-border bg-background px-3 py-2 font-mono text-sm tabular-nums text-foreground"
                      >
                        {code}
                      </code>
                    </li>
                  {/each}
                </ul>
              </div>
            </Alert>
          </div>
        {/if}

        {#if !totpActive}
          {#if totpSetup}
            <div
              class="grid gap-4 rounded-lg border border-border bg-muted/30 p-4 sm:grid-cols-[auto_minmax(0,1fr)]"
            >
              {#if totpQrDataUrl}
                <img
                  src={totpQrDataUrl}
                  alt={t('settings.security.totp.qrAlt')}
                  class="size-40 rounded-md border border-border bg-white p-2"
                />
              {/if}
              <div class="grid gap-2 text-sm">
                <p class="font-medium text-foreground">
                  {t('settings.security.totp.scan')}
                </p>
                <code
                  class="w-fit break-all rounded-md border border-border bg-background px-2 py-1 font-mono text-xs text-foreground"
                >
                  {totpSetup.secret}
                </code>
              </div>
            </div>
          {:else}
            <p class="text-sm text-muted-foreground">
              {t('settings.security.totp.startHint')}
            </p>
          {/if}

          <div class="flex flex-wrap items-center gap-2">
            <Button
              variant="outline"
              type="button"
              disabled={totpBusy}
              onclick={beginTotpSetup}
            >
              {#if totpBusy}
                <Loader2 class="size-4 animate-spin" aria-hidden="true" />
              {:else}
                <ShieldCheck class="size-4" aria-hidden="true" />
              {/if}
              {totpNeedsConfirmation
                ? t('settings.security.totp.restart')
                : t('settings.security.totp.start')}
            </Button>
            {#if totpNeedsConfirmation}
              <Button
                variant="ghost"
                type="button"
                disabled={totpBusy}
                onclick={openDisableTotpDialog}
              >
                {t('settings.security.totp.cancelSetup')}
              </Button>
            {/if}
          </div>

          {#if totpSetup}
            <form
              class="grid gap-4 border-t border-border pt-5"
              novalidate
              onsubmit={(event) => {
                event.preventDefault();
                void confirmTotp();
              }}
            >
              <div class="grid gap-2 sm:max-w-xs">
                <label
                  for="totp-confirm-code"
                  class="text-sm font-medium leading-none text-foreground"
                >
                  {t('settings.security.totp.codeLabel')}
                </label>
                <Input
                  id="totp-confirm-code"
                  bind:value={totpConfirmCode}
                  type="text"
                  inputmode="numeric"
                  autocomplete="one-time-code"
                  pattern="[0-9]{6}"
                  maxlength={6}
                  name="code"
                  required
                  class="tabular-nums"
                  aria-invalid={totpConfirmError ? 'true' : undefined}
                  aria-describedby={totpConfirmError ? 'totp-confirm-code-error' : undefined}
                  oninput={() => {
                    totpConfirmError = null;
                  }}
                />
                {#if totpConfirmError}
                  <p
                    id="totp-confirm-code-error"
                    role="alert"
                    class="text-sm font-medium text-destructive"
                  >
                    {totpConfirmError}
                  </p>
                {/if}
              </div>
              <div>
                <Button type="submit" disabled={totpBusy}>
                  {#if totpBusy}
                    <Loader2 class="size-4 animate-spin" aria-hidden="true" />
                  {/if}
                  {t('settings.security.totp.confirm')}
                </Button>
              </div>
            </form>
          {/if}
        {:else}
          <p class="text-sm text-muted-foreground">
            {t('settings.security.recoveryCodes.remaining')}
            <span class="font-medium tabular-nums text-foreground">
              {recoveryCodesRemaining}
            </span>
          </p>
          <div class="flex flex-wrap items-center gap-2">
            <Button
              variant="outline"
              type="button"
              disabled={totpBusy}
              onclick={regenerateRecoveryCodes}
            >
              {#if totpBusy}
                <Loader2 class="size-4 animate-spin" aria-hidden="true" />
              {:else}
                <RefreshCw class="size-4" aria-hidden="true" />
              {/if}
              {t('settings.security.recoveryCodes.regenerate')}
            </Button>
            <Button variant="destructive" type="button" onclick={openDisableTotpDialog}>
              <ShieldOff class="size-4" aria-hidden="true" />
              {t('settings.security.totp.disable')}
            </Button>
          </div>
        {/if}
      </CardContent>
    </Card>

    <Card>
      <CardHeader>
        <CardTitle as="h2" class="text-lg">
          {t('settings.security.passkeys.title')}
        </CardTitle>
        <CardDescription>
          {t('settings.security.passkeys.description')}
        </CardDescription>
      </CardHeader>
      <CardContent class="grid gap-5">
        {#if passkeyError}
          <div id="passkey-error" role="alert">
            <Alert variant="destructive">
              <CircleAlert class="mt-0.5 size-5 shrink-0 text-destructive" aria-hidden="true" />
              <AlertDescription class="text-foreground/90">{passkeyError}</AlertDescription>
            </Alert>
          </div>
        {/if}

        {#if passkeys.length === 0}
          <div
            class="rounded-lg border border-dashed border-border p-4 text-sm text-muted-foreground"
          >
            {t('settings.security.passkeys.empty')}
          </div>
        {:else}
          <ul class="grid gap-3">
            {#each passkeys as passkey (passkey.id)}
              <li
                class="flex flex-wrap items-start justify-between gap-3 rounded-lg border border-border p-4"
              >
                <div class="grid min-w-0 gap-1">
                  <div class="flex flex-wrap items-center gap-2">
                    <KeyRound class="size-4 shrink-0 text-primary" aria-hidden="true" />
                    <p class="break-words font-medium text-foreground">{passkey.name}</p>
                  </div>
                  <p class="text-sm text-muted-foreground">
                    {t('settings.security.passkeys.added')}
                    <span class="tabular-nums">{formattedDate(passkey.createdAt)}</span>
                    {#if passkey.lastUsedAt}
                      · {t('settings.security.passkeys.lastUsed')}
                      <span class="tabular-nums">{formattedDate(passkey.lastUsedAt)}</span>
                    {/if}
                  </p>
                </div>
                <Button variant="outline" type="button" onclick={() => openRemovePasskey(passkey)}>
                  <Trash2 class="size-4" aria-hidden="true" />
                  {t('common.remove')}
                </Button>
              </li>
            {/each}
          </ul>
        {/if}

        <form
          class="grid gap-4 border-t border-border pt-5"
          novalidate
          onsubmit={(event) => {
            event.preventDefault();
            void registerPasskey();
          }}
        >
          <div class="grid gap-2 sm:max-w-sm">
            <label
              for="passkey-name"
              class="text-sm font-medium leading-none text-foreground"
            >
              {t('settings.security.passkeys.nameLabel')}
            </label>
            <Input
              id="passkey-name"
              bind:value={passkeyName}
              type="text"
              autocomplete="off"
              name="name"
              placeholder={t('settings.security.passkeys.namePlaceholder')}
              aria-invalid={passkeyError ? 'true' : undefined}
              aria-describedby={passkeyError ? 'passkey-error' : undefined}
              required
            />
          </div>
          <div>
            <Button type="submit" disabled={passkeyBusy}>
              {#if passkeyBusy}
                <Loader2 class="size-4 animate-spin" aria-hidden="true" />
              {:else}
                <KeyRound class="size-4" aria-hidden="true" />
              {/if}
              {t('settings.security.passkeys.register')}
            </Button>
          </div>
        </form>
      </CardContent>
    </Card>

    {#if socialProviders.length > 0}
      <Card>
        <CardHeader>
          <CardTitle as="h2" class="text-lg">
            {t('settings.security.social.title')}
          </CardTitle>
          <CardDescription>
            {t('settings.security.social.description')}
          </CardDescription>
        </CardHeader>
        <CardContent class="grid gap-3">
          {#if socialError}
            <div role="alert">
              <Alert variant="destructive">
                <CircleAlert class="mt-0.5 size-5 shrink-0 text-destructive" aria-hidden="true" />
                <AlertDescription class="text-foreground/90">{socialError}</AlertDescription>
              </Alert>
            </div>
          {/if}

          <ul class="grid gap-3">
            {#each socialProviders as provider (provider.id)}
              <li
                class="flex flex-wrap items-center justify-between gap-3 rounded-lg border border-border p-4"
              >
                <div class="flex flex-wrap items-center gap-2">
                  <SocialProviderIcon providerId={provider.id} />
                  <span class="font-medium text-foreground">
                    {canonicalProviderLabel(provider.id, provider.label)}
                  </span>
                  {#if isSocialLinked(provider.id)}
                    <Badge variant="success">
                      <CircleCheck class="size-3" aria-hidden="true" />
                      {t('settings.security.social.connected')}
                    </Badge>
                  {:else}
                    <Badge variant="outline">
                      {t('settings.security.social.notConnected')}
                    </Badge>
                  {/if}
                </div>
                {#if isSocialLinked(provider.id)}
                  <Button
                    variant="outline"
                    type="button"
                    disabled={unlinkingProviderId === provider.id}
                    onclick={() => void unlinkSocialProvider(provider.id)}
                  >
                    {#if unlinkingProviderId === provider.id}
                      <Loader2 class="size-4 animate-spin" aria-hidden="true" />
                    {:else}
                      <Unlink class="size-4" aria-hidden="true" />
                    {/if}
                    {t('settings.security.social.disconnect')}
                  </Button>
                {:else}
                  <a
                    href={socialRedirectHref(provider.id)}
                    class="inline-flex min-h-10 items-center justify-center gap-2 rounded-md border border-input bg-background px-4 py-2 text-sm font-medium text-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
                  >
                    <Link2 class="size-4" aria-hidden="true" />
                    {t('settings.security.social.connect')}
                  </a>
                {/if}
              </li>
            {/each}
          </ul>
        </CardContent>
      </Card>
    {/if}

    <Card>
      <CardHeader>
        <div class="flex flex-wrap items-start justify-between gap-3">
          <div class="grid gap-1.5">
            <CardTitle as="h2" class="text-lg">
              {t('settings.security.sessions.title')}
            </CardTitle>
            <CardDescription>
              {t('settings.security.sessions.description')}
            </CardDescription>
          </div>
          {#if sessions.length > 1}
            <Button
              variant="outline"
              type="button"
              disabled={revokingOthers}
              onclick={revokeOtherSessions}
            >
              {#if revokingOthers}
                <Loader2 class="size-4 animate-spin" aria-hidden="true" />
              {:else}
                <LogOut class="size-4" aria-hidden="true" />
              {/if}
              {t('settings.security.sessions.revokeOthers')}
            </Button>
          {/if}
        </div>
      </CardHeader>
      <CardContent class="grid gap-3">
        {#if sessionError}
          <div role="alert">
            <Alert variant="destructive">
              <CircleAlert class="mt-0.5 size-5 shrink-0 text-destructive" aria-hidden="true" />
              <AlertDescription class="text-foreground/90">{sessionError}</AlertDescription>
            </Alert>
          </div>
        {/if}

        <Table caption={t('settings.security.sessions.title')} tableClass="min-w-[40rem]">
          <thead>
            <tr>
              <th scope="col">{t('settings.security.sessions.ipAddress')}</th>
              <th scope="col">{t('settings.security.sessions.device')}</th>
              <th scope="col">{t('settings.security.sessions.lastActive')}</th>
              <th scope="col"><span class="sr-only">{t('common.actions')}</span></th>
            </tr>
          </thead>
          <tbody>
            {#each sessions as session (session.id)}
              <tr>
                <td class="whitespace-nowrap tabular-nums">{session.ipAddress ?? '—'}</td>
                <td class="max-w-[16rem] break-words">
                  <div class="grid gap-1">
                    <span>
                      {session.userAgent ?? t('settings.security.sessions.unknownDevice')}
                    </span>
                    {#if session.isCurrent}
                      <Badge variant="success" class="w-fit">
                        <CircleCheck class="size-3" aria-hidden="true" />
                        {t('settings.security.sessions.current')}
                      </Badge>
                    {/if}
                  </div>
                </td>
                <td class="whitespace-nowrap tabular-nums">
                  {formattedDate(session.lastActivity)}
                </td>
                <td class="text-end">
                  {#if !session.isCurrent}
                    <Button
                      variant="outline"
                      type="button"
                      disabled={revokingSessionId === session.id}
                      onclick={() => void revokeSession(session.id)}
                    >
                      {#if revokingSessionId === session.id}
                        <Loader2 class="size-4 animate-spin" aria-hidden="true" />
                      {:else}
                        <Trash2 class="size-4" aria-hidden="true" />
                      {/if}
                      {t('settings.security.sessions.revoke')}
                    </Button>
                  {:else}
                    <span class="text-xs text-muted-foreground">
                      {t('settings.security.sessions.thisDevice')}
                    </span>
                  {/if}
                </td>
              </tr>
            {/each}
          </tbody>
        </Table>
      </CardContent>
    </Card>

    <Dialog
      bind:open={disableTotpOpen}
      title={t('settings.security.totp.disableDialogTitle')}
      description={t('settings.security.totp.disableDialogDescription')}
      closeLabel={t('app.close')}
    >
      <div class="grid gap-3">
        <p class="text-sm text-muted-foreground">
          {t('settings.security.totp.disableDialogBody')}
        </p>
        {#if disableTotpError}
          <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
          <div
            id="disable-totp-error"
            tabindex={-1}
            role="alert"
            class="focus-visible:outline-none"
          >
            <Alert variant="destructive">
              <CircleAlert class="mt-0.5 size-5 shrink-0 text-destructive" aria-hidden="true" />
              <AlertDescription class="text-foreground/90">
                {disableTotpError}
              </AlertDescription>
            </Alert>
          </div>
        {/if}
      </div>
      {#snippet footer()}
        <Button variant="outline" type="button" onclick={() => (disableTotpOpen = false)}>
          {t('common.cancel')}
        </Button>
        <Button variant="destructive" type="button" disabled={totpBusy} onclick={disableTotp}>
          {#if totpBusy}
            <Loader2 class="size-4 animate-spin" aria-hidden="true" />
          {/if}
          {t('settings.security.totp.disableConfirm')}
        </Button>
      {/snippet}
    </Dialog>

    <Dialog
      bind:open={removePasskeyOpen}
      title={t('settings.security.passkeys.removeDialogTitle')}
      description={removePasskeyDescription}
      closeLabel={t('app.close')}
    >
      <p class="text-sm text-muted-foreground">
        {t('settings.security.passkeys.removeDialogBody')}
      </p>
      {#snippet footer()}
        <Button variant="outline" type="button" onclick={closeRemovePasskey}>
          {t('common.cancel')}
        </Button>
        <Button
          variant="destructive"
          type="button"
          disabled={removePasskeyBusy}
          onclick={confirmRemovePasskey}
        >
          {#if removePasskeyBusy}
            <Loader2 class="size-4 animate-spin" aria-hidden="true" />
          {:else}
            <Trash2 class="size-4" aria-hidden="true" />
          {/if}
          {t('settings.security.passkeys.removeDialogConfirm')}
        </Button>
      {/snippet}
    </Dialog>
  </div>
</SettingsLayout>
