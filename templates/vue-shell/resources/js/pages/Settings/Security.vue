<script setup lang="ts">
import { computed, nextTick, reactive, ref } from 'vue';
import { Head, router, useForm } from '@inertiajs/vue3';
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
} from 'lucide-vue-next';
import SettingsLayout from '@/layouts/SettingsLayout.vue';
import SocialProviderIcon, {
  canonicalProviderLabel,
} from '@/components/auth/SocialProviderIcon.vue';
import Alert from '@/components/ui/Alert.vue';
import AlertDescription from '@/components/ui/AlertDescription.vue';
import AlertTitle from '@/components/ui/AlertTitle.vue';
import Badge from '@/components/ui/Badge.vue';
import Button from '@/components/ui/Button.vue';
import Card from '@/components/ui/Card.vue';
import CardContent from '@/components/ui/CardContent.vue';
import CardDescription from '@/components/ui/CardDescription.vue';
import CardHeader from '@/components/ui/CardHeader.vue';
import CardTitle from '@/components/ui/CardTitle.vue';
import Dialog from '@/components/ui/Dialog.vue';
import Input from '@/components/ui/Input.vue';
import PasswordInput from '@/components/ui/PasswordInput.vue';
import Table from '@/components/ui/Table.vue';
import { useI18n } from '@/composables/useI18n';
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

const props = defineProps<SecuritySettingsPageProps>();

const { t, formatDate } = useI18n();

const passwordForm = useForm({
  current_password: '',
  password: '',
  password_confirmation: '',
});
const passwordDirty = reactive({
  current_password: false,
  password: false,
  password_confirmation: false,
});
const passwordSubmitAttempted = ref(false);
const passkeyName = ref('');
const totpConfirmCode = ref('');
const totpConfirmError = ref<string | null>(null);

const totpSetup = ref<TotpSetupPayload | null>(null);
const freshRecoveryCodes = ref<string[]>([]);
const totpBusy = ref(false);
const totpError = ref<string | null>(null);
const disableTotpError = ref<string | null>(null);

const passkeyBusy = ref(false);
const passkeyError = ref<string | null>(null);
const removePasskeyOpen = ref(false);
const passkeyToRemove = ref<PasskeyDto | null>(null);
const removePasskeyBusy = ref(false);

const disableTotpOpen = ref(false);

const revokingSessionId = ref<string | null>(null);
const revokingOthers = ref(false);
const sessionError = ref<string | null>(null);

const unlinkingProviderId = ref<string | null>(null);
const socialError = ref<string | null>(null);

const actionStatus = ref<string | null>(null);

const totpQrDataUrl = computed(() => {
  const svg = totpSetup.value?.qrCodeSvg;
  if (!svg) {
    return null;
  }
  return `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`;
});
const totpNeedsConfirmation = computed(
  () => (props.totpEnabled && !props.totpConfirmed) || totpSetup.value !== null,
);
const totpActive = computed(() => props.totpEnabled && props.totpConfirmed);
const totpStatusLabel = computed(() => {
  if (totpActive.value) {
    return t('settings.security.totp.statusEnabled');
  }
  if (totpNeedsConfirmation.value) {
    return t('settings.security.totp.statusPending');
  }
  return t('settings.security.totp.statusDisabled');
});
const removePasskeyDescription = computed(() =>
  t('settings.security.passkeys.removeDescription', {
    name: passkeyToRemove.value?.name ?? t('settings.security.passkeys.thisPasskey'),
  }),
);
const bannerStatus = computed(() => actionStatus.value ?? props.status);

function focusById(id: string): void {
  void nextTick(() => {
    document.getElementById(id)?.focus();
  });
}

const currentPasswordError = computed<string | null>(() => {
  if (!passwordDirty.current_password && !passwordSubmitAttempted.value) {
    return null;
  }
  return passwordForm.current_password.length === 0
    ? t('validation.currentPasswordRequired')
    : null;
});
const passwordStrength = computed(() => evaluatePasswordStrength(passwordForm.password));
const showPasswordStrength = computed(() => passwordForm.password.length > 0);
const strengthSegmentClass = computed(() => {
  switch (passwordStrength.value.level) {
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
const strengthTextClass = computed(() => {
  switch (passwordStrength.value.level) {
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
const passwordRuleItems = computed(() => [
  {
    key: 'minLength',
    met: passwordStrength.value.rules.minLength,
    label: t('validation.passwordRules.minLength'),
  },
  {
    key: 'uppercase',
    met: passwordStrength.value.rules.uppercase,
    label: t('validation.passwordRules.uppercase'),
  },
  {
    key: 'lowercase',
    met: passwordStrength.value.rules.lowercase,
    label: t('validation.passwordRules.lowercase'),
  },
  {
    key: 'numberOrSymbol',
    met: passwordStrength.value.rules.numberOrSymbol,
    label: t('validation.passwordRules.numberOrSymbol'),
  },
]);
const newPasswordError = computed<string | null>(() => {
  if (!passwordDirty.password && !passwordSubmitAttempted.value) {
    return null;
  }
  return passwordForm.password.length === 0 ? t('validation.passwordRequired') : null;
});
const confirmMatchState = computed<'idle' | 'match' | 'mismatch'>(() => {
  if (passwordForm.password_confirmation.length === 0) {
    return 'idle';
  }
  return passwordForm.password_confirmation === passwordForm.password ? 'match' : 'mismatch';
});
const confirmPasswordError = computed<string | null>(() => {
  if (!passwordDirty.password_confirmation && !passwordSubmitAttempted.value) {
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
const hasPasswordClientErrors = computed(
  () =>
    currentPasswordError.value !== null ||
    newPasswordError.value !== null ||
    confirmPasswordError.value !== null,
);
const currentPasswordDescribedBy = computed(() => {
  if (passwordForm.errors.current_password) {
    return 'security-current-password-server-error';
  }
  if (currentPasswordError.value) {
    return 'security-current-password-error';
  }
  return undefined;
});
const newPasswordDescribedBy = computed(() => {
  const ids: string[] = [];
  if (passwordForm.errors.password) {
    ids.push('security-password-server-error');
  } else if (newPasswordError.value) {
    ids.push('security-password-error');
  }
  if (showPasswordStrength.value) {
    ids.push('security-password-strength');
  }
  return ids.length > 0 ? ids.join(' ') : undefined;
});
const confirmPasswordDescribedBy = computed(() => {
  if (passwordForm.errors.password_confirmation) {
    return 'security-password-confirmation-server-error';
  }
  if (confirmMatchState.value !== 'idle') {
    return 'security-password-confirmation-match';
  }
  if (confirmPasswordError.value) {
    return 'security-password-confirmation-error';
  }
  return undefined;
});

function focusFirstPasswordError(): void {
  if (passwordForm.errors.current_password || currentPasswordError.value) {
    focusById('security-current-password');
    return;
  }
  if (passwordForm.errors.password || newPasswordError.value) {
    focusById('security-password');
    return;
  }
  if (
    passwordForm.errors.password_confirmation ||
    confirmMatchState.value === 'mismatch' ||
    confirmPasswordError.value
  ) {
    focusById('security-password-confirmation');
  }
}

function formattedDate(iso: string | null): string {
  const formatted = formatDate(iso);
  return formatted === '' ? '—' : formatted;
}

function isSocialLinked(providerId: string): boolean {
  return props.linkedSocialProviders.includes(providerId);
}

function socialRedirectHref(providerId: string): string {
  return `/auth/social/${encodeURIComponent(providerId)}/redirect`;
}

function savePassword(): void {
  passwordSubmitAttempted.value = true;
  passwordDirty.current_password = true;
  passwordDirty.password = true;
  passwordDirty.password_confirmation = true;
  if (hasPasswordClientErrors.value) {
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
      passwordSubmitAttempted.value = false;
    },
    onError: () => focusFirstPasswordError(),
  });
}

function openDisableTotpDialog(): void {
  disableTotpError.value = null;
  disableTotpOpen.value = true;
}

async function beginTotpSetup(): Promise<void> {
  totpError.value = null;
  totpConfirmError.value = null;
  actionStatus.value = null;
  totpBusy.value = true;
  try {
    const response = await fetch('/user/two-factor-authentication', {
      method: 'POST',
      credentials: 'same-origin',
      headers: csrfHeaders(),
      body: JSON.stringify({}),
    });
    const payload: unknown = await response.json().catch(() => null);
    if (!response.ok || typeof payload !== 'object' || payload === null) {
      totpError.value = extractErrorMessage(
        payload,
        t('settings.security.errors.startTotp'),
      );
      return;
    }
    const record = payload as Record<string, unknown>;
    totpSetup.value = {
      secret: typeof record.secret === 'string' ? record.secret : '',
      otpauthUrl: typeof record.otpauthUrl === 'string' ? record.otpauthUrl : '',
      qrCodeSvg: typeof record.qrCodeSvg === 'string' ? record.qrCodeSvg : '',
      recoveryCodes: Array.isArray(record.recoveryCodes)
        ? record.recoveryCodes.filter((code): code is string => typeof code === 'string')
        : [],
    };
    freshRecoveryCodes.value = totpSetup.value.recoveryCodes;
    router.reload();
  } catch (error) {
    totpError.value =
      error instanceof Error ? error.message : t('settings.security.errors.startTotp');
  } finally {
    totpBusy.value = false;
  }
}

async function confirmTotp(): Promise<void> {
  totpConfirmError.value = null;
  totpError.value = null;
  actionStatus.value = null;
  if (totpConfirmCode.value.trim() === '') {
    totpConfirmError.value = t('settings.security.errors.totpCodeRequired');
    focusById('totp-confirm-code');
    return;
  }
  totpBusy.value = true;
  try {
    const response = await fetch('/user/confirmed-two-factor-authentication', {
      method: 'POST',
      credentials: 'same-origin',
      headers: csrfHeaders(),
      body: JSON.stringify({ code: totpConfirmCode.value }),
    });
    const payload: unknown = await response.json().catch(() => null);
    if (!response.ok) {
      totpConfirmError.value = extractErrorMessage(
        payload,
        t('settings.security.errors.invalidCode'),
      );
      focusById('totp-confirm-code');
      return;
    }
    totpConfirmCode.value = '';
    totpSetup.value = null;
    actionStatus.value = t('settings.security.status.totpEnabled');
    router.reload();
  } catch (error) {
    totpError.value =
      error instanceof Error ? error.message : t('settings.security.errors.confirmTotp');
  } finally {
    totpBusy.value = false;
  }
}

async function disableTotp(): Promise<void> {
  disableTotpError.value = null;
  totpError.value = null;
  actionStatus.value = null;
  totpBusy.value = true;
  try {
    const response = await fetch('/user/two-factor-authentication', {
      method: 'DELETE',
      credentials: 'same-origin',
      headers: csrfHeaders(),
    });
    const payload: unknown = await response.json().catch(() => null);
    if (!response.ok) {
      disableTotpError.value = extractErrorMessage(
        payload,
        t('settings.security.errors.disableTotp'),
      );
      focusById('disable-totp-error');
      return;
    }
    totpSetup.value = null;
    freshRecoveryCodes.value = [];
    disableTotpOpen.value = false;
    actionStatus.value = t('settings.security.status.totpDisabled');
    router.reload();
  } catch (error) {
    disableTotpError.value =
      error instanceof Error ? error.message : t('settings.security.errors.disableTotp');
    focusById('disable-totp-error');
  } finally {
    totpBusy.value = false;
  }
}

async function regenerateRecoveryCodes(): Promise<void> {
  totpError.value = null;
  actionStatus.value = null;
  totpBusy.value = true;
  try {
    const response = await fetch('/user/two-factor-recovery-codes', {
      method: 'POST',
      credentials: 'same-origin',
      headers: csrfHeaders(),
      body: JSON.stringify({}),
    });
    const payload: unknown = await response.json().catch(() => null);
    if (!response.ok || typeof payload !== 'object' || payload === null) {
      totpError.value = extractErrorMessage(
        payload,
        t('settings.security.errors.regenerateRecoveryCodes'),
      );
      return;
    }
    const record = payload as Record<string, unknown>;
    freshRecoveryCodes.value = Array.isArray(record.recoveryCodes)
      ? record.recoveryCodes.filter((code): code is string => typeof code === 'string')
      : [];
    actionStatus.value = t('settings.security.status.recoveryCodesRegenerated');
    router.reload();
  } catch (error) {
    totpError.value =
      error instanceof Error
        ? error.message
        : t('settings.security.errors.regenerateRecoveryCodes');
  } finally {
    totpBusy.value = false;
  }
}

async function registerPasskey(): Promise<void> {
  passkeyError.value = null;
  actionStatus.value = null;
  const trimmedName = passkeyName.value.trim();
  if (trimmedName === '') {
    passkeyError.value = t('settings.security.errors.passkeyNameRequired');
    focusById('passkey-name');
    return;
  }
  if (!isWebAuthnSupported()) {
    passkeyError.value = t('settings.security.errors.passkeysUnsupported');
    return;
  }

  passkeyBusy.value = true;
  try {
    const optionsResponse = await fetch('/user/passkeys/options', {
      method: 'POST',
      credentials: 'same-origin',
      headers: csrfHeaders(),
      body: JSON.stringify({}),
    });
    const optionsPayload: unknown = await optionsResponse.json().catch(() => null);
    if (!optionsResponse.ok) {
      passkeyError.value = extractErrorMessage(
        optionsPayload,
        t('settings.security.errors.startPasskey'),
      );
      return;
    }

    const credential = await navigator.credentials.create({
      publicKey: toCreationOptions(optionsPayload),
    });
    if (!(credential instanceof PublicKeyCredential)) {
      passkeyError.value = t('settings.security.errors.passkeyCanceled');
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
      passkeyError.value = extractErrorMessage(
        storePayload,
        t('settings.security.errors.registerPasskey'),
      );
      return;
    }

    passkeyName.value = '';
    actionStatus.value = t('settings.security.status.passkeyRegistered');
    router.reload();
  } catch (error) {
    passkeyError.value =
      error instanceof Error ? error.message : t('settings.security.errors.passkeyFailed');
  } finally {
    passkeyBusy.value = false;
  }
}

function openRemovePasskey(passkey: PasskeyDto): void {
  passkeyToRemove.value = passkey;
  removePasskeyOpen.value = true;
}

function closeRemovePasskey(): void {
  removePasskeyOpen.value = false;
  passkeyToRemove.value = null;
}

async function confirmRemovePasskey(): Promise<void> {
  const passkey = passkeyToRemove.value;
  if (!passkey) {
    return;
  }
  passkeyError.value = null;
  removePasskeyBusy.value = true;
  try {
    const response = await fetch(`/user/passkeys/${encodeURIComponent(passkey.id)}`, {
      method: 'DELETE',
      credentials: 'same-origin',
      headers: csrfHeaders(),
    });
    if (!response.ok) {
      const payload: unknown = await response.json().catch(() => null);
      passkeyError.value = extractErrorMessage(
        payload,
        t('settings.security.errors.removePasskey'),
      );
      return;
    }
    closeRemovePasskey();
    actionStatus.value = t('settings.security.status.passkeyRemoved');
    router.reload();
  } catch (error) {
    passkeyError.value =
      error instanceof Error ? error.message : t('settings.security.errors.removePasskey');
  } finally {
    removePasskeyBusy.value = false;
  }
}

async function revokeSession(sessionId: string): Promise<void> {
  sessionError.value = null;
  revokingSessionId.value = sessionId;
  try {
    const response = await fetch(`/user/sessions/${encodeURIComponent(sessionId)}`, {
      method: 'DELETE',
      credentials: 'same-origin',
      headers: csrfHeaders(),
    });
    if (!response.ok) {
      const payload: unknown = await response.json().catch(() => null);
      sessionError.value = extractErrorMessage(
        payload,
        t('settings.security.errors.revokeSession'),
      );
      return;
    }
    actionStatus.value = t('settings.security.status.sessionRevoked');
    router.reload();
  } catch (error) {
    sessionError.value =
      error instanceof Error ? error.message : t('settings.security.errors.revokeSession');
  } finally {
    revokingSessionId.value = null;
  }
}

async function revokeOtherSessions(): Promise<void> {
  sessionError.value = null;
  revokingOthers.value = true;
  try {
    const response = await fetch('/user/sessions', {
      method: 'DELETE',
      credentials: 'same-origin',
      headers: csrfHeaders(),
    });
    if (!response.ok) {
      const payload: unknown = await response.json().catch(() => null);
      sessionError.value = extractErrorMessage(
        payload,
        t('settings.security.errors.revokeOtherSessions'),
      );
      return;
    }
    actionStatus.value = t('settings.security.status.otherSessionsRevoked');
    router.reload();
  } catch (error) {
    sessionError.value =
      error instanceof Error
        ? error.message
        : t('settings.security.errors.revokeOtherSessions');
  } finally {
    revokingOthers.value = false;
  }
}

async function unlinkSocialProvider(providerId: string): Promise<void> {
  socialError.value = null;
  unlinkingProviderId.value = providerId;
  try {
    const response = await fetch(`/user/social/${encodeURIComponent(providerId)}`, {
      method: 'DELETE',
      credentials: 'same-origin',
      headers: csrfHeaders(),
    });
    if (!response.ok) {
      const payload: unknown = await response.json().catch(() => null);
      socialError.value = extractErrorMessage(
        payload,
        t('settings.security.errors.unlinkProvider'),
      );
      return;
    }
    actionStatus.value = t('settings.security.status.socialDisconnected');
    router.reload();
  } catch (error) {
    socialError.value =
      error instanceof Error ? error.message : t('settings.security.errors.unlinkProvider');
  } finally {
    unlinkingProviderId.value = null;
  }
}
</script>

<template>
  <SettingsLayout>
    <Head :title="t('settings.security.title')" />
    <div class="grid gap-6">
      <header class="flex flex-wrap items-start justify-between gap-3">
        <div class="grid gap-1">
          <h1 class="text-2xl font-semibold tracking-tight text-foreground">
            {{ t('settings.security.title') }}
          </h1>
          <p class="text-sm text-muted-foreground">{{ t('settings.security.description') }}</p>
        </div>
        <Badge :variant="props.emailVerified ? 'success' : 'warning'">
          <CircleCheck v-if="props.emailVerified" class="size-3" aria-hidden="true" />
          <TriangleAlert v-else class="size-3" aria-hidden="true" />
          {{ props.emailVerified ? t('settings.profile.emailVerified') : t('user.emailUnverified') }}
        </Badge>
      </header>

      <Alert v-if="bannerStatus" variant="success" role="status" aria-live="polite">
        <CircleCheck class="mt-0.5 size-5 shrink-0 text-success" aria-hidden="true" />
        <div class="grid gap-1">
          <AlertTitle>{{ t('flash.success') }}</AlertTitle>
          <AlertDescription class="text-foreground/90">{{ bannerStatus }}</AlertDescription>
        </div>
      </Alert>

      <Card>
        <CardHeader>
          <CardTitle as="h2" class="text-lg">
            {{ t('settings.security.password.title') }}
          </CardTitle>
          <CardDescription>
            {{ t('settings.security.password.description') }}
          </CardDescription>
        </CardHeader>
        <CardContent>
          <form class="grid gap-4" novalidate @submit.prevent="savePassword">
            <Alert
              v-if="passwordSubmitAttempted && hasPasswordClientErrors"
              variant="destructive"
              role="alert"
            >
              <CircleAlert class="mt-0.5 size-5 shrink-0 text-destructive" aria-hidden="true" />
              <AlertDescription class="text-foreground/90">
                {{ t('validation.fixErrors') }}
              </AlertDescription>
            </Alert>

            <div class="grid gap-2">
              <label
                for="security-current-password"
                class="text-sm font-medium leading-none text-foreground"
              >
                {{ t('settings.security.password.current') }}
              </label>
              <PasswordInput
                id="security-current-password"
                v-model="passwordForm.current_password"
                autocomplete="current-password"
                name="current_password"
                required
                :aria-invalid="
                  passwordForm.errors.current_password || currentPasswordError
                    ? 'true'
                    : undefined
                "
                :aria-describedby="currentPasswordDescribedBy"
                @blur="passwordDirty.current_password = true"
              />
              <p
                v-if="passwordForm.errors.current_password"
                id="security-current-password-server-error"
                role="alert"
                class="flex items-center gap-1.5 text-sm font-medium text-destructive"
              >
                <CircleAlert class="size-4 shrink-0" aria-hidden="true" />
                <span>{{ passwordForm.errors.current_password }}</span>
              </p>
              <p
                v-else-if="currentPasswordError"
                id="security-current-password-error"
                role="alert"
                class="flex items-center gap-1.5 text-sm font-medium text-destructive"
              >
                <CircleAlert class="size-4 shrink-0" aria-hidden="true" />
                <span>{{ currentPasswordError }}</span>
              </p>
            </div>

            <div class="grid gap-2">
              <label
                for="security-password"
                class="text-sm font-medium leading-none text-foreground"
              >
                {{ t('auth.newPassword') }}
              </label>
              <PasswordInput
                id="security-password"
                v-model="passwordForm.password"
                autocomplete="new-password"
                name="password"
                required
                :aria-invalid="
                  passwordForm.errors.password || newPasswordError ? 'true' : undefined
                "
                :aria-describedby="newPasswordDescribedBy"
                @blur="passwordDirty.password = true"
              />
              <p
                v-if="passwordForm.errors.password"
                id="security-password-server-error"
                role="alert"
                class="flex items-center gap-1.5 text-sm font-medium text-destructive"
              >
                <CircleAlert class="size-4 shrink-0" aria-hidden="true" />
                <span>{{ passwordForm.errors.password }}</span>
              </p>
              <p
                v-else-if="newPasswordError"
                id="security-password-error"
                role="alert"
                class="flex items-center gap-1.5 text-sm font-medium text-destructive"
              >
                <CircleAlert class="size-4 shrink-0" aria-hidden="true" />
                <span>{{ newPasswordError }}</span>
              </p>
              <div
                v-if="showPasswordStrength"
                id="security-password-strength"
                class="grid gap-2 pt-1"
              >
                <div class="flex items-center justify-between gap-2 text-xs">
                  <span class="text-muted-foreground">
                    {{ t('validation.passwordStrength.label') }}
                  </span>
                  <span aria-live="polite" :class="['font-medium', strengthTextClass]">
                    {{ t(`validation.passwordStrength.${passwordStrength.level}`) }}
                  </span>
                </div>
                <div class="grid grid-cols-4 gap-1.5" aria-hidden="true">
                  <span
                    v-for="segment in 4"
                    :key="segment"
                    :class="[
                      'h-1.5 rounded-full transition-colors',
                      segment <= passwordStrength.score ? strengthSegmentClass : 'bg-muted',
                    ]"
                  />
                </div>
                <ul class="grid gap-1 text-xs sm:grid-cols-2">
                  <li
                    v-for="rule in passwordRuleItems"
                    :key="rule.key"
                    :class="[
                      'flex items-center gap-1.5',
                      rule.met ? 'text-foreground' : 'text-muted-foreground',
                    ]"
                  >
                    <Check
                      v-if="rule.met"
                      class="size-3.5 shrink-0 text-success"
                      aria-hidden="true"
                    />
                    <Circle
                      v-else
                      class="size-3.5 shrink-0 text-muted-foreground"
                      aria-hidden="true"
                    />
                    <span>{{ rule.label }}</span>
                  </li>
                </ul>
              </div>
            </div>

            <div class="grid gap-2">
              <label
                for="security-password-confirmation"
                class="text-sm font-medium leading-none text-foreground"
              >
                {{ t('auth.confirmPassword') }}
              </label>
              <PasswordInput
                id="security-password-confirmation"
                v-model="passwordForm.password_confirmation"
                autocomplete="new-password"
                name="password_confirmation"
                required
                :aria-invalid="
                  passwordForm.errors.password_confirmation ||
                  confirmMatchState === 'mismatch' ||
                  confirmPasswordError
                    ? 'true'
                    : undefined
                "
                :aria-describedby="confirmPasswordDescribedBy"
                @blur="passwordDirty.password_confirmation = true"
              />
              <p
                v-if="passwordForm.errors.password_confirmation"
                id="security-password-confirmation-server-error"
                role="alert"
                class="flex items-center gap-1.5 text-sm font-medium text-destructive"
              >
                <CircleAlert class="size-4 shrink-0" aria-hidden="true" />
                <span>{{ passwordForm.errors.password_confirmation }}</span>
              </p>
              <p
                v-if="confirmMatchState !== 'idle' && !passwordForm.errors.password_confirmation"
                id="security-password-confirmation-match"
                aria-live="polite"
                :class="[
                  'flex items-center gap-1.5 text-sm font-medium',
                  confirmMatchState === 'match' ? 'text-success' : 'text-destructive',
                ]"
              >
                <CircleCheck
                  v-if="confirmMatchState === 'match'"
                  class="size-4 shrink-0"
                  aria-hidden="true"
                />
                <CircleAlert v-else class="size-4 shrink-0" aria-hidden="true" />
                <span>
                  {{
                    confirmMatchState === 'match'
                      ? t('validation.passwordMatch')
                      : t('validation.passwordMismatch')
                  }}
                </span>
              </p>
              <p
                v-else-if="confirmPasswordError && !passwordForm.errors.password_confirmation"
                id="security-password-confirmation-error"
                role="alert"
                class="flex items-center gap-1.5 text-sm font-medium text-destructive"
              >
                <CircleAlert class="size-4 shrink-0" aria-hidden="true" />
                <span>{{ confirmPasswordError }}</span>
              </p>
            </div>

            <div class="flex justify-end">
              <Button type="submit" :disabled="passwordForm.processing">
                <Loader2
                  v-if="passwordForm.processing"
                  class="size-4 animate-spin"
                  aria-hidden="true"
                />
                <Lock v-else class="size-4" aria-hidden="true" />
                {{ t('settings.security.password.submit') }}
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
                {{ t('settings.security.totp.title') }}
              </CardTitle>
              <CardDescription>
                {{ t('settings.security.totp.description') }}
              </CardDescription>
            </div>
            <Badge
              :variant="totpActive ? 'success' : totpNeedsConfirmation ? 'warning' : 'secondary'"
            >
              <CircleCheck v-if="totpActive" class="size-3" aria-hidden="true" />
              <TriangleAlert v-else-if="totpNeedsConfirmation" class="size-3" aria-hidden="true" />
              <ShieldOff v-else class="size-3" aria-hidden="true" />
              {{ totpStatusLabel }}
            </Badge>
          </div>
        </CardHeader>
        <CardContent class="grid gap-5">
          <Alert v-if="totpError" variant="destructive" role="alert">
            <CircleAlert class="mt-0.5 size-5 shrink-0 text-destructive" aria-hidden="true" />
            <AlertDescription class="text-foreground/90">{{ totpError }}</AlertDescription>
          </Alert>

          <Alert v-if="freshRecoveryCodes.length > 0" variant="warning" role="status">
            <TriangleAlert class="mt-0.5 size-5 shrink-0 text-warning" aria-hidden="true" />
            <div class="grid gap-2">
              <div class="grid gap-1">
                <AlertTitle>{{ t('settings.security.recoveryCodes.title') }}</AlertTitle>
                <AlertDescription class="text-foreground/90">
                  {{ t('settings.security.recoveryCodes.description') }}
                </AlertDescription>
              </div>
              <ul class="grid gap-2 sm:grid-cols-2">
                <li v-for="code in freshRecoveryCodes" :key="code">
                  <code
                    class="block rounded-md border border-border bg-background px-3 py-2 font-mono text-sm tabular-nums text-foreground"
                  >
                    {{ code }}
                  </code>
                </li>
              </ul>
            </div>
          </Alert>

          <template v-if="!totpActive">
            <div
              v-if="totpSetup"
              class="grid gap-4 rounded-lg border border-border bg-muted/30 p-4 sm:grid-cols-[auto_minmax(0,1fr)]"
            >
              <img
                v-if="totpQrDataUrl"
                :src="totpQrDataUrl"
                :alt="t('settings.security.totp.qrAlt')"
                class="size-40 rounded-md border border-border bg-white p-2"
              />
              <div class="grid gap-2 text-sm">
                <p class="font-medium text-foreground">
                  {{ t('settings.security.totp.scan') }}
                </p>
                <code
                  class="w-fit break-all rounded-md border border-border bg-background px-2 py-1 font-mono text-xs text-foreground"
                >
                  {{ totpSetup.secret }}
                </code>
              </div>
            </div>

            <p v-else class="text-sm text-muted-foreground">
              {{ t('settings.security.totp.startHint') }}
            </p>

            <div class="flex flex-wrap items-center gap-2">
              <Button
                variant="outline"
                type="button"
                :disabled="totpBusy"
                @click="beginTotpSetup"
              >
                <Loader2 v-if="totpBusy" class="size-4 animate-spin" aria-hidden="true" />
                <ShieldCheck v-else class="size-4" aria-hidden="true" />
                {{ totpNeedsConfirmation ? t('settings.security.totp.restart') : t('settings.security.totp.start') }}
              </Button>
              <Button
                v-if="totpNeedsConfirmation"
                variant="ghost"
                type="button"
                :disabled="totpBusy"
                @click="openDisableTotpDialog"
              >
                {{ t('settings.security.totp.cancelSetup') }}
              </Button>
            </div>

            <form
              v-if="totpSetup"
              class="grid gap-4 border-t border-border pt-5"
              novalidate
              @submit.prevent="confirmTotp"
            >
              <div class="grid gap-2 sm:max-w-xs">
                <label
                  for="totp-confirm-code"
                  class="text-sm font-medium leading-none text-foreground"
                >
                  {{ t('settings.security.totp.codeLabel') }}
                </label>
                <Input
                  id="totp-confirm-code"
                  v-model="totpConfirmCode"
                  type="text"
                  inputmode="numeric"
                  autocomplete="one-time-code"
                  pattern="[0-9]{6}"
                  maxlength="6"
                  name="code"
                  required
                  class="tabular-nums"
                  :aria-invalid="totpConfirmError ? 'true' : undefined"
                  :aria-describedby="
                    totpConfirmError ? 'totp-confirm-code-error' : undefined
                  "
                  @update:model-value="totpConfirmError = null"
                />
                <p
                  v-if="totpConfirmError"
                  id="totp-confirm-code-error"
                  role="alert"
                  class="text-sm font-medium text-destructive"
                >
                  {{ totpConfirmError }}
                </p>
              </div>
              <div>
                <Button type="submit" :disabled="totpBusy">
                  <Loader2 v-if="totpBusy" class="size-4 animate-spin" aria-hidden="true" />
                  {{ t('settings.security.totp.confirm') }}
                </Button>
              </div>
            </form>
          </template>

          <template v-else>
            <p class="text-sm text-muted-foreground">
              {{ t('settings.security.recoveryCodes.remaining') }}
              <span class="font-medium tabular-nums text-foreground">
                {{ props.recoveryCodesRemaining }}
              </span>
            </p>
            <div class="flex flex-wrap items-center gap-2">
              <Button
                variant="outline"
                type="button"
                :disabled="totpBusy"
                @click="regenerateRecoveryCodes"
              >
                <Loader2 v-if="totpBusy" class="size-4 animate-spin" aria-hidden="true" />
                <RefreshCw v-else class="size-4" aria-hidden="true" />
                {{ t('settings.security.recoveryCodes.regenerate') }}
              </Button>
              <Button variant="destructive" type="button" @click="openDisableTotpDialog">
                <ShieldOff class="size-4" aria-hidden="true" />
                {{ t('settings.security.totp.disable') }}
              </Button>
            </div>
          </template>
        </CardContent>
      </Card>

      <Card>
        <CardHeader>
          <CardTitle as="h2" class="text-lg">
            {{ t('settings.security.passkeys.title') }}
          </CardTitle>
          <CardDescription>
            {{ t('settings.security.passkeys.description') }}
          </CardDescription>
        </CardHeader>
        <CardContent class="grid gap-5">
          <Alert v-if="passkeyError" id="passkey-error" variant="destructive" role="alert">
            <CircleAlert class="mt-0.5 size-5 shrink-0 text-destructive" aria-hidden="true" />
            <AlertDescription class="text-foreground/90">{{ passkeyError }}</AlertDescription>
          </Alert>

          <div
            v-if="props.passkeys.length === 0"
            class="rounded-lg border border-dashed border-border p-4 text-sm text-muted-foreground"
          >
            {{ t('settings.security.passkeys.empty') }}
          </div>
          <ul v-else class="grid gap-3">
            <li
              v-for="passkey in props.passkeys"
              :key="passkey.id"
              class="flex flex-wrap items-start justify-between gap-3 rounded-lg border border-border p-4"
            >
              <div class="grid min-w-0 gap-1">
                <div class="flex flex-wrap items-center gap-2">
                  <KeyRound class="size-4 shrink-0 text-primary" aria-hidden="true" />
                  <p class="break-words font-medium text-foreground">{{ passkey.name }}</p>
                </div>
                <p class="text-sm text-muted-foreground">
                  {{ t('settings.security.passkeys.added') }}
                  <span class="tabular-nums">{{ formattedDate(passkey.createdAt) }}</span>
                  <template v-if="passkey.lastUsedAt">
                    · {{ t('settings.security.passkeys.lastUsed') }}
                    <span class="tabular-nums">{{ formattedDate(passkey.lastUsedAt) }}</span>
                  </template>
                </p>
              </div>
              <Button variant="outline" type="button" @click="openRemovePasskey(passkey)">
                <Trash2 class="size-4" aria-hidden="true" />
                {{ t('common.remove') }}
              </Button>
            </li>
          </ul>

          <form
            class="grid gap-4 border-t border-border pt-5"
            novalidate
            @submit.prevent="registerPasskey"
          >
            <div class="grid gap-2 sm:max-w-sm">
              <label
                for="passkey-name"
                class="text-sm font-medium leading-none text-foreground"
              >
                {{ t('settings.security.passkeys.nameLabel') }}
              </label>
              <Input
                id="passkey-name"
                v-model="passkeyName"
                type="text"
                autocomplete="off"
                name="name"
                :placeholder="t('settings.security.passkeys.namePlaceholder')"
                :aria-invalid="passkeyError ? 'true' : undefined"
                :aria-describedby="passkeyError ? 'passkey-error' : undefined"
                required
              />
            </div>
            <div>
              <Button type="submit" :disabled="passkeyBusy">
                <Loader2 v-if="passkeyBusy" class="size-4 animate-spin" aria-hidden="true" />
                <KeyRound v-else class="size-4" aria-hidden="true" />
                {{ t('settings.security.passkeys.register') }}
              </Button>
            </div>
          </form>
        </CardContent>
      </Card>

      <Card v-if="props.socialProviders.length > 0">
        <CardHeader>
          <CardTitle as="h2" class="text-lg">
            {{ t('settings.security.social.title') }}
          </CardTitle>
          <CardDescription>
            {{ t('settings.security.social.description') }}
          </CardDescription>
        </CardHeader>
        <CardContent class="grid gap-3">
          <Alert v-if="socialError" variant="destructive" role="alert">
            <CircleAlert class="mt-0.5 size-5 shrink-0 text-destructive" aria-hidden="true" />
            <AlertDescription class="text-foreground/90">{{ socialError }}</AlertDescription>
          </Alert>

          <ul class="grid gap-3">
            <li
              v-for="provider in props.socialProviders"
              :key="provider.id"
              class="flex flex-wrap items-center justify-between gap-3 rounded-lg border border-border p-4"
            >
              <div class="flex flex-wrap items-center gap-2">
                <SocialProviderIcon :provider-id="provider.id" />
                <span class="font-medium text-foreground">
                  {{ canonicalProviderLabel(provider.id, provider.label) }}
                </span>
                <Badge v-if="isSocialLinked(provider.id)" variant="success">
                  <CircleCheck class="size-3" aria-hidden="true" />
                  {{ t('settings.security.social.connected') }}
                </Badge>
                <Badge v-else variant="outline">
                  {{ t('settings.security.social.notConnected') }}
                </Badge>
              </div>
              <Button
                v-if="isSocialLinked(provider.id)"
                variant="outline"
                type="button"
                :disabled="unlinkingProviderId === provider.id"
                @click="unlinkSocialProvider(provider.id)"
              >
                <Loader2
                  v-if="unlinkingProviderId === provider.id"
                  class="size-4 animate-spin"
                  aria-hidden="true"
                />
                <Unlink v-else class="size-4" aria-hidden="true" />
                {{ t('settings.security.social.disconnect') }}
              </Button>
              <a
                v-else
                :href="socialRedirectHref(provider.id)"
                class="inline-flex min-h-10 items-center justify-center gap-2 rounded-md border border-input bg-background px-4 py-2 text-sm font-medium text-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
              >
                <Link2 class="size-4" aria-hidden="true" />
                {{ t('settings.security.social.connect') }}
              </a>
            </li>
          </ul>
        </CardContent>
      </Card>

      <Card>
        <CardHeader>
          <div class="flex flex-wrap items-start justify-between gap-3">
            <div class="grid gap-1.5">
              <CardTitle as="h2" class="text-lg">
                {{ t('settings.security.sessions.title') }}
              </CardTitle>
              <CardDescription>
                {{ t('settings.security.sessions.description') }}
              </CardDescription>
            </div>
            <Button
              v-if="props.sessions.length > 1"
              variant="outline"
              type="button"
              :disabled="revokingOthers"
              @click="revokeOtherSessions"
            >
              <Loader2 v-if="revokingOthers" class="size-4 animate-spin" aria-hidden="true" />
              <LogOut v-else class="size-4" aria-hidden="true" />
              {{ t('settings.security.sessions.revokeOthers') }}
            </Button>
          </div>
        </CardHeader>
        <CardContent class="grid gap-3">
          <Alert v-if="sessionError" variant="destructive" role="alert">
            <CircleAlert class="mt-0.5 size-5 shrink-0 text-destructive" aria-hidden="true" />
            <AlertDescription class="text-foreground/90">{{ sessionError }}</AlertDescription>
          </Alert>

          <Table :caption="t('settings.security.sessions.title')" table-class="min-w-[40rem]">
            <thead>
              <tr>
                <th scope="col">{{ t('settings.security.sessions.ipAddress') }}</th>
                <th scope="col">{{ t('settings.security.sessions.device') }}</th>
                <th scope="col">{{ t('settings.security.sessions.lastActive') }}</th>
                <th scope="col"><span class="sr-only">{{ t('common.actions') }}</span></th>
              </tr>
            </thead>
            <tbody>
              <tr v-for="session in props.sessions" :key="session.id">
                <td class="whitespace-nowrap tabular-nums">{{ session.ipAddress ?? '—' }}</td>
                <td class="max-w-[16rem] break-words">
                  <div class="grid gap-1">
                    <span>{{ session.userAgent ?? t('settings.security.sessions.unknownDevice') }}</span>
                    <Badge v-if="session.isCurrent" variant="success" class="w-fit">
                      <CircleCheck class="size-3" aria-hidden="true" />
                      {{ t('settings.security.sessions.current') }}
                    </Badge>
                  </div>
                </td>
                <td class="whitespace-nowrap tabular-nums">
                  {{ formattedDate(session.lastActivity) }}
                </td>
                <td class="text-end">
                  <Button
                    v-if="!session.isCurrent"
                    variant="outline"
                    type="button"
                    :disabled="revokingSessionId === session.id"
                    @click="revokeSession(session.id)"
                  >
                    <Loader2
                      v-if="revokingSessionId === session.id"
                      class="size-4 animate-spin"
                      aria-hidden="true"
                    />
                    <Trash2 v-else class="size-4" aria-hidden="true" />
                    {{ t('settings.security.sessions.revoke') }}
                  </Button>
                  <span v-else class="text-xs text-muted-foreground">
                    {{ t('settings.security.sessions.thisDevice') }}
                  </span>
                </td>
              </tr>
            </tbody>
          </Table>
        </CardContent>
      </Card>

      <Dialog
        v-model:open="disableTotpOpen"
        :title="t('settings.security.totp.disableDialogTitle')"
        :description="t('settings.security.totp.disableDialogDescription')"
        :close-label="t('app.close')"
      >
        <div class="grid gap-3">
          <p class="text-sm text-muted-foreground">
            {{ t('settings.security.totp.disableDialogBody') }}
          </p>
          <Alert
            v-if="disableTotpError"
            id="disable-totp-error"
            tabindex="-1"
            variant="destructive"
            role="alert"
            class="focus-visible:outline-none"
          >
            <CircleAlert class="mt-0.5 size-5 shrink-0 text-destructive" aria-hidden="true" />
            <AlertDescription class="text-foreground/90">
              {{ disableTotpError }}
            </AlertDescription>
          </Alert>
        </div>
        <template #footer>
          <Button variant="outline" type="button" @click="disableTotpOpen = false">
            {{ t('common.cancel') }}
          </Button>
          <Button
            variant="destructive"
            type="button"
            :disabled="totpBusy"
            @click="disableTotp"
          >
            <Loader2 v-if="totpBusy" class="size-4 animate-spin" aria-hidden="true" />
            {{ t('settings.security.totp.disableConfirm') }}
          </Button>
        </template>
      </Dialog>

      <Dialog
        v-model:open="removePasskeyOpen"
        :title="t('settings.security.passkeys.removeDialogTitle')"
        :description="removePasskeyDescription"
        :close-label="t('app.close')"
      >
        <p class="text-sm text-muted-foreground">
          {{ t('settings.security.passkeys.removeDialogBody') }}
        </p>
        <template #footer>
          <Button variant="outline" type="button" @click="closeRemovePasskey">
            {{ t('common.cancel') }}
          </Button>
          <Button
            variant="destructive"
            type="button"
            :disabled="removePasskeyBusy"
            @click="confirmRemovePasskey"
          >
            <Loader2 v-if="removePasskeyBusy" class="size-4 animate-spin" aria-hidden="true" />
            <Trash2 v-else class="size-4" aria-hidden="true" />
            {{ t('settings.security.passkeys.removeDialogConfirm') }}
          </Button>
        </template>
      </Dialog>
    </div>
  </SettingsLayout>
</template>
