<script setup lang="ts">
import { computed, ref } from 'vue';
import { router, useForm } from '@inertiajs/vue3';
import {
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
import Table from '@/components/ui/Table.vue';
import { useI18n } from '@/composables/useI18n';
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
const passkeyName = ref('');
const totpConfirmCode = ref('');

const totpSetup = ref<TotpSetupPayload | null>(null);
const freshRecoveryCodes = ref<string[]>([]);
const totpBusy = ref(false);
const totpError = ref<string | null>(null);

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
    return 'Enabled';
  }
  if (totpNeedsConfirmation.value) {
    return 'Pending confirmation';
  }
  return 'Disabled';
});
const removePasskeyDescription = computed(() => {
  const name = passkeyToRemove.value?.name ?? 'this passkey';
  return `Removing “${name}” will immediately sign it out on every device where it is registered.`;
});
const bannerStatus = computed(() => actionStatus.value ?? props.status);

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
  passwordForm.put('/user/password', {
    preserveScroll: true,
    onSuccess: () => passwordForm.reset(),
  });
}

async function beginTotpSetup(): Promise<void> {
  totpError.value = null;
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
      totpError.value = extractErrorMessage(payload, 'Could not start two-factor setup.');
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
      error instanceof Error ? error.message : 'Could not start two-factor setup.';
  } finally {
    totpBusy.value = false;
  }
}

async function confirmTotp(): Promise<void> {
  totpError.value = null;
  actionStatus.value = null;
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
      totpError.value = extractErrorMessage(payload, 'Invalid confirmation code.');
      return;
    }
    totpConfirmCode.value = '';
    totpSetup.value = null;
    actionStatus.value = 'Two-factor authentication is enabled.';
    router.reload();
  } catch (error) {
    totpError.value =
      error instanceof Error ? error.message : 'Could not confirm two-factor authentication.';
  } finally {
    totpBusy.value = false;
  }
}

async function disableTotp(): Promise<void> {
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
      totpError.value = extractErrorMessage(payload, 'Could not disable two-factor authentication.');
      return;
    }
    totpSetup.value = null;
    freshRecoveryCodes.value = [];
    disableTotpOpen.value = false;
    actionStatus.value = 'Two-factor authentication has been disabled.';
    router.reload();
  } catch (error) {
    totpError.value =
      error instanceof Error ? error.message : 'Could not disable two-factor authentication.';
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
      totpError.value = extractErrorMessage(payload, 'Could not regenerate recovery codes.');
      return;
    }
    const record = payload as Record<string, unknown>;
    freshRecoveryCodes.value = Array.isArray(record.recoveryCodes)
      ? record.recoveryCodes.filter((code): code is string => typeof code === 'string')
      : [];
    actionStatus.value = 'Recovery codes regenerated.';
    router.reload();
  } catch (error) {
    totpError.value =
      error instanceof Error ? error.message : 'Could not regenerate recovery codes.';
  } finally {
    totpBusy.value = false;
  }
}

async function registerPasskey(): Promise<void> {
  passkeyError.value = null;
  actionStatus.value = null;
  const trimmedName = passkeyName.value.trim();
  if (trimmedName === '') {
    passkeyError.value = 'Please enter a name for this passkey.';
    return;
  }
  if (!isWebAuthnSupported()) {
    passkeyError.value = 'Passkeys are not supported in this browser.';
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
        'Could not start passkey registration.',
      );
      return;
    }

    const credential = await navigator.credentials.create({
      publicKey: toCreationOptions(optionsPayload),
    });
    if (!(credential instanceof PublicKeyCredential)) {
      passkeyError.value = 'Passkey registration was canceled.';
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
      passkeyError.value = extractErrorMessage(storePayload, 'Could not register passkey.');
      return;
    }

    passkeyName.value = '';
    actionStatus.value = 'Passkey registered.';
    router.reload();
  } catch (error) {
    passkeyError.value =
      error instanceof Error ? error.message : 'Passkey registration failed.';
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
      passkeyError.value = extractErrorMessage(payload, 'Could not remove passkey.');
      return;
    }
    closeRemovePasskey();
    actionStatus.value = 'Passkey removed.';
    router.reload();
  } catch (error) {
    passkeyError.value =
      error instanceof Error ? error.message : 'Could not remove passkey.';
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
      sessionError.value = extractErrorMessage(payload, 'Could not revoke session.');
      return;
    }
    actionStatus.value = 'Session revoked.';
    router.reload();
  } catch (error) {
    sessionError.value =
      error instanceof Error ? error.message : 'Could not revoke session.';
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
      sessionError.value = extractErrorMessage(payload, 'Could not revoke other sessions.');
      return;
    }
    actionStatus.value = 'Other sessions revoked.';
    router.reload();
  } catch (error) {
    sessionError.value =
      error instanceof Error ? error.message : 'Could not revoke other sessions.';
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
      socialError.value = extractErrorMessage(payload, 'Could not unlink provider.');
      return;
    }
    actionStatus.value = 'Social provider disconnected.';
    router.reload();
  } catch (error) {
    socialError.value =
      error instanceof Error ? error.message : 'Could not unlink provider.';
  } finally {
    unlinkingProviderId.value = null;
  }
}
</script>

<template>
  <SettingsLayout>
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
          {{ props.emailVerified ? 'E-mail verified' : t('user.emailUnverified') }}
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
          <CardTitle as="h2" class="text-lg">Update password</CardTitle>
          <CardDescription>Use a long, unique password you do not use on other sites.</CardDescription>
        </CardHeader>
        <CardContent>
          <form class="grid gap-4" novalidate @submit.prevent="savePassword">
            <div class="grid gap-2">
              <label
                for="security-current-password"
                class="text-sm font-medium leading-none text-foreground"
              >
                Current password
              </label>
              <Input
                id="security-current-password"
                v-model="passwordForm.current_password"
                type="password"
                autocomplete="current-password"
                name="current_password"
                required
                :aria-invalid="passwordForm.errors.current_password ? 'true' : undefined"
                :aria-describedby="
                  passwordForm.errors.current_password
                    ? 'security-current-password-error'
                    : undefined
                "
              />
              <p
                v-if="passwordForm.errors.current_password"
                id="security-current-password-error"
                role="alert"
                class="text-sm font-medium text-destructive"
              >
                {{ passwordForm.errors.current_password }}
              </p>
            </div>

            <div class="grid gap-2">
              <label
                for="security-password"
                class="text-sm font-medium leading-none text-foreground"
              >
                {{ t('auth.newPassword') }}
              </label>
              <Input
                id="security-password"
                v-model="passwordForm.password"
                type="password"
                autocomplete="new-password"
                name="password"
                required
                :aria-invalid="passwordForm.errors.password ? 'true' : undefined"
                :aria-describedby="
                  passwordForm.errors.password ? 'security-password-error' : undefined
                "
              />
              <p
                v-if="passwordForm.errors.password"
                id="security-password-error"
                role="alert"
                class="text-sm font-medium text-destructive"
              >
                {{ passwordForm.errors.password }}
              </p>
            </div>

            <div class="grid gap-2">
              <label
                for="security-password-confirmation"
                class="text-sm font-medium leading-none text-foreground"
              >
                {{ t('auth.confirmPassword') }}
              </label>
              <Input
                id="security-password-confirmation"
                v-model="passwordForm.password_confirmation"
                type="password"
                autocomplete="new-password"
                name="password_confirmation"
                required
                :aria-invalid="
                  passwordForm.errors.password_confirmation ? 'true' : undefined
                "
                :aria-describedby="
                  passwordForm.errors.password_confirmation
                    ? 'security-password-confirmation-error'
                    : undefined
                "
              />
              <p
                v-if="passwordForm.errors.password_confirmation"
                id="security-password-confirmation-error"
                role="alert"
                class="text-sm font-medium text-destructive"
              >
                {{ passwordForm.errors.password_confirmation }}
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
                Update password
              </Button>
            </div>
          </form>
        </CardContent>
      </Card>

      <Card>
        <CardHeader>
          <div class="flex flex-wrap items-start justify-between gap-3">
            <div class="grid gap-1.5">
              <CardTitle as="h2" class="text-lg">Two-factor authentication</CardTitle>
              <CardDescription>
                Require a time-based one-time code from an authenticator app when signing in.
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
                <AlertTitle>Recovery codes</AlertTitle>
                <AlertDescription class="text-foreground/90">
                  Store these recovery codes in a safe place. Each code works once and they will
                  not be shown again.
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
                alt="Authenticator setup QR code"
                class="size-40 rounded-md border border-border bg-white p-2"
              />
              <div class="grid gap-2 text-sm">
                <p class="font-medium text-foreground">Scan this QR code or enter the secret key:</p>
                <code
                  class="w-fit break-all rounded-md border border-border bg-background px-2 py-1 font-mono text-xs text-foreground"
                >
                  {{ totpSetup.secret }}
                </code>
              </div>
            </div>

            <p v-else class="text-sm text-muted-foreground">
              Start setup to generate a new secret, add it to your authenticator app, then confirm
              the 6-digit code below.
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
                {{ totpNeedsConfirmation ? 'Restart setup' : 'Start setup' }}
              </Button>
              <Button
                v-if="totpNeedsConfirmation"
                variant="ghost"
                type="button"
                :disabled="totpBusy"
                @click="disableTotpOpen = true"
              >
                Cancel setup
              </Button>
            </div>

            <form
              class="grid gap-4 border-t border-border pt-5"
              novalidate
              @submit.prevent="confirmTotp"
            >
              <div class="grid gap-2 sm:max-w-xs">
                <label
                  for="totp-confirm-code"
                  class="text-sm font-medium leading-none text-foreground"
                >
                  Confirmation code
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
                />
              </div>
              <div>
                <Button type="submit" :disabled="totpBusy">
                  <Loader2 v-if="totpBusy" class="size-4 animate-spin" aria-hidden="true" />
                  Confirm and enable
                </Button>
              </div>
            </form>
          </template>

          <template v-else>
            <p class="text-sm text-muted-foreground">
              Recovery codes remaining:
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
                Regenerate recovery codes
              </Button>
              <Button variant="destructive" type="button" @click="disableTotpOpen = true">
                <ShieldOff class="size-4" aria-hidden="true" />
                Disable two-factor authentication
              </Button>
            </div>
          </template>
        </CardContent>
      </Card>

      <Card>
        <CardHeader>
          <CardTitle as="h2" class="text-lg">Passkeys</CardTitle>
          <CardDescription>
            Sign in with a passkey stored on your device instead of a password.
          </CardDescription>
        </CardHeader>
        <CardContent class="grid gap-5">
          <Alert v-if="passkeyError" variant="destructive" role="alert">
            <CircleAlert class="mt-0.5 size-5 shrink-0 text-destructive" aria-hidden="true" />
            <AlertDescription class="text-foreground/90">{{ passkeyError }}</AlertDescription>
          </Alert>

          <div
            v-if="props.passkeys.length === 0"
            class="rounded-lg border border-dashed border-border p-4 text-sm text-muted-foreground"
          >
            No passkeys registered yet.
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
                  Added
                  <span class="tabular-nums">{{ formattedDate(passkey.createdAt) }}</span>
                  <template v-if="passkey.lastUsedAt">
                    · Last used
                    <span class="tabular-nums">{{ formattedDate(passkey.lastUsedAt) }}</span>
                  </template>
                </p>
              </div>
              <Button variant="outline" type="button" @click="openRemovePasskey(passkey)">
                <Trash2 class="size-4" aria-hidden="true" />
                Remove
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
                Passkey name
              </label>
              <Input
                id="passkey-name"
                v-model="passkeyName"
                type="text"
                autocomplete="off"
                name="name"
                placeholder="e.g. Work laptop"
                required
              />
            </div>
            <div>
              <Button type="submit" :disabled="passkeyBusy">
                <Loader2 v-if="passkeyBusy" class="size-4 animate-spin" aria-hidden="true" />
                <KeyRound v-else class="size-4" aria-hidden="true" />
                Register passkey
              </Button>
            </div>
          </form>
        </CardContent>
      </Card>

      <Card v-if="props.socialProviders.length > 0">
        <CardHeader>
          <CardTitle as="h2" class="text-lg">Connected social accounts</CardTitle>
          <CardDescription>
            Link or disconnect third-party sign-in providers for this account.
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
                <span class="font-medium text-foreground">{{ provider.label }}</span>
                <Badge v-if="isSocialLinked(provider.id)" variant="success">
                  <CircleCheck class="size-3" aria-hidden="true" />
                  Connected
                </Badge>
                <Badge v-else variant="outline">Not connected</Badge>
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
                Disconnect
              </Button>
              <a
                v-else
                :href="socialRedirectHref(provider.id)"
                class="inline-flex min-h-10 items-center justify-center gap-2 rounded-md border border-input bg-background px-4 py-2 text-sm font-medium text-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
              >
                <Link2 class="size-4" aria-hidden="true" />
                Connect
              </a>
            </li>
          </ul>
        </CardContent>
      </Card>

      <Card>
        <CardHeader>
          <div class="flex flex-wrap items-start justify-between gap-3">
            <div class="grid gap-1.5">
              <CardTitle as="h2" class="text-lg">Active sessions</CardTitle>
              <CardDescription>
                Devices currently signed in to your account. Revoke sessions you do not recognize.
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
              Revoke other sessions
            </Button>
          </div>
        </CardHeader>
        <CardContent class="grid gap-3">
          <Alert v-if="sessionError" variant="destructive" role="alert">
            <CircleAlert class="mt-0.5 size-5 shrink-0 text-destructive" aria-hidden="true" />
            <AlertDescription class="text-foreground/90">{{ sessionError }}</AlertDescription>
          </Alert>

          <Table caption="Active sessions" table-class="min-w-[40rem]">
            <thead>
              <tr>
                <th scope="col">IP address</th>
                <th scope="col">Device</th>
                <th scope="col">Last active</th>
                <th scope="col"><span class="sr-only">Actions</span></th>
              </tr>
            </thead>
            <tbody>
              <tr v-for="session in props.sessions" :key="session.id">
                <td class="whitespace-nowrap tabular-nums">{{ session.ipAddress ?? '—' }}</td>
                <td class="max-w-[16rem] break-words">
                  <div class="grid gap-1">
                    <span>{{ session.userAgent ?? 'Unknown device' }}</span>
                    <Badge v-if="session.isCurrent" variant="success" class="w-fit">
                      <CircleCheck class="size-3" aria-hidden="true" />
                      Current session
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
                    Revoke
                  </Button>
                  <span v-else class="text-xs text-muted-foreground">This device</span>
                </td>
              </tr>
            </tbody>
          </Table>
        </CardContent>
      </Card>

      <Dialog
        v-model:open="disableTotpOpen"
        title="Disable two-factor authentication"
        description="You will no longer be asked for a one-time code when signing in."
        :close-label="t('app.close')"
      >
        <p class="text-sm text-muted-foreground">
          Existing recovery codes will stop working immediately.
        </p>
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
            Disable
          </Button>
        </template>
      </Dialog>

      <Dialog
        v-model:open="removePasskeyOpen"
        title="Remove passkey"
        :description="removePasskeyDescription"
        :close-label="t('app.close')"
      >
        <p class="text-sm text-muted-foreground">
          You can register a new passkey later from this page.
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
            Remove passkey
          </Button>
        </template>
      </Dialog>
    </div>
  </SettingsLayout>
</template>
