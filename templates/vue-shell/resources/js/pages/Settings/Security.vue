<script setup lang="ts">
import { computed, ref } from 'vue';
import { useForm } from '@inertiajs/vue3';
import {
  CircleCheck,
  KeyRound,
  Loader2,
  Lock,
  LogOut,
  RefreshCw,
  ShieldCheck,
  ShieldOff,
  Trash2,
  TriangleAlert,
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
import type { PasskeyDto, SecuritySettingsPageProps } from '@/types/pages';

const props = defineProps<SecuritySettingsPageProps>();

const { t, formatDate } = useI18n();

const passwordForm = useForm({
  current_password: '',
  password: '',
  password_confirmation: '',
});
const setupTotpForm = useForm({});
const confirmTotpForm = useForm({ code: '' });
const disableTotpForm = useForm({});
const recoveryCodesForm = useForm({});
const passkeyForm = useForm({ name: '' });
const removePasskeyForm = useForm({});
const revokeOthersForm = useForm({});
const revokeSessionForm = useForm({});

const disableTotpOpen = ref(false);
const removePasskeyOpen = ref(false);
const passkeyToRemove = ref<PasskeyDto | null>(null);
const revokingSessionId = ref<string | null>(null);

const recoveryCodes = computed<string[]>(() => props.recoveryCodes ?? []);
const totpStatusLabel = computed(() => (props.totpEnabled ? 'Enabled' : 'Disabled'));
const removePasskeyDescription = computed(() => {
  const name = passkeyToRemove.value?.name ?? 'this passkey';
  return `Removing “${name}” will immediately sign it out on every device where it is registered.`;
});

function formattedDate(iso: string | null): string {
  const formatted = formatDate(iso);
  return formatted === '' ? '—' : formatted;
}

function savePassword(): void {
  passwordForm.post('/settings/security/password', {
    preserveScroll: true,
    onSuccess: () => passwordForm.reset(),
  });
}

function beginTotpSetup(): void {
  setupTotpForm.post('/settings/security/totp/setup', { preserveScroll: true });
}

function confirmTotp(): void {
  confirmTotpForm.post('/settings/security/totp/confirm', {
    preserveScroll: true,
    onSuccess: () => confirmTotpForm.reset(),
  });
}

function disableTotp(): void {
  disableTotpForm.post('/settings/security/totp/disable', {
    preserveScroll: true,
    onSuccess: () => {
      disableTotpOpen.value = false;
    },
  });
}

function regenerateRecoveryCodes(): void {
  recoveryCodesForm.post('/settings/security/totp/recovery-codes', { preserveScroll: true });
}

function registerPasskey(): void {
  passkeyForm.post('/settings/security/passkeys', {
    preserveScroll: true,
    onSuccess: () => passkeyForm.reset(),
  });
}

function openRemovePasskey(passkey: PasskeyDto): void {
  passkeyToRemove.value = passkey;
  removePasskeyOpen.value = true;
}

function closeRemovePasskey(): void {
  removePasskeyOpen.value = false;
  passkeyToRemove.value = null;
}

function confirmRemovePasskey(): void {
  const passkey = passkeyToRemove.value;
  if (!passkey) {
    return;
  }
  removePasskeyForm.delete(`/settings/security/passkeys/${encodeURIComponent(passkey.id)}`, {
    preserveScroll: true,
    onSuccess: () => closeRemovePasskey(),
  });
}

function revokeSession(sessionId: string): void {
  revokingSessionId.value = sessionId;
  revokeSessionForm.delete(`/settings/security/sessions/${encodeURIComponent(sessionId)}`, {
    preserveScroll: true,
    onFinish: () => {
      revokingSessionId.value = null;
    },
  });
}

function revokeOtherSessions(): void {
  revokeOthersForm.post('/settings/security/sessions/revoke-others', { preserveScroll: true });
}
</script>

<template>
  <SettingsLayout>
    <div class="grid gap-6">
      <header class="grid gap-1">
        <h1 class="text-2xl font-semibold tracking-tight text-foreground">
          {{ t('settings.security.title') }}
        </h1>
        <p class="text-sm text-muted-foreground">{{ t('settings.security.description') }}</p>
      </header>

      <Alert v-if="props.status" variant="success" role="status" aria-live="polite">
        <CircleCheck class="mt-0.5 size-5 shrink-0 text-success" aria-hidden="true" />
        <div class="grid gap-1">
          <AlertTitle>{{ t('flash.success') }}</AlertTitle>
          <AlertDescription class="text-foreground/90">{{ props.status }}</AlertDescription>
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
            <Badge :variant="props.totpEnabled ? 'success' : 'secondary'">
              <CircleCheck v-if="props.totpEnabled" class="size-3" aria-hidden="true" />
              <ShieldOff v-else class="size-3" aria-hidden="true" />
              {{ totpStatusLabel }}
            </Badge>
          </div>
        </CardHeader>
        <CardContent class="grid gap-5">
          <Alert v-if="recoveryCodes.length > 0" variant="warning" role="status">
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
                <li v-for="code in recoveryCodes" :key="code">
                  <code
                    class="block rounded-md border border-border bg-background px-3 py-2 font-mono text-sm tabular-nums text-foreground"
                  >
                    {{ code }}
                  </code>
                </li>
              </ul>
            </div>
          </Alert>

          <template v-if="!props.totpEnabled">
            <p class="text-sm text-muted-foreground">
              Start setup to generate a new secret, add it to your authenticator app, then confirm
              the 6-digit code below.
            </p>
            <div class="flex flex-wrap items-center gap-2">
              <Button
                variant="outline"
                type="button"
                :disabled="setupTotpForm.processing"
                @click="beginTotpSetup"
              >
                <Loader2
                  v-if="setupTotpForm.processing"
                  class="size-4 animate-spin"
                  aria-hidden="true"
                />
                <ShieldCheck v-else class="size-4" aria-hidden="true" />
                Start setup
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
                  v-model="confirmTotpForm.code"
                  type="text"
                  inputmode="numeric"
                  autocomplete="one-time-code"
                  pattern="[0-9]{6}"
                  maxlength="6"
                  name="code"
                  required
                  class="tabular-nums"
                  :aria-invalid="confirmTotpForm.errors.code ? 'true' : undefined"
                  :aria-describedby="
                    confirmTotpForm.errors.code ? 'totp-confirm-code-error' : undefined
                  "
                />
                <p
                  v-if="confirmTotpForm.errors.code"
                  id="totp-confirm-code-error"
                  role="alert"
                  class="text-sm font-medium text-destructive"
                >
                  {{ confirmTotpForm.errors.code }}
                </p>
              </div>
              <div>
                <Button type="submit" :disabled="confirmTotpForm.processing">
                  <Loader2
                    v-if="confirmTotpForm.processing"
                    class="size-4 animate-spin"
                    aria-hidden="true"
                  />
                  Confirm and enable
                </Button>
              </div>
            </form>
          </template>

          <template v-else>
            <div class="flex flex-wrap items-center gap-2">
              <Button
                variant="outline"
                type="button"
                :disabled="recoveryCodesForm.processing"
                @click="regenerateRecoveryCodes"
              >
                <Loader2
                  v-if="recoveryCodesForm.processing"
                  class="size-4 animate-spin"
                  aria-hidden="true"
                />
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
                v-model="passkeyForm.name"
                type="text"
                autocomplete="off"
                name="name"
                placeholder="e.g. Work laptop"
                required
                :aria-invalid="passkeyForm.errors.name ? 'true' : undefined"
                :aria-describedby="passkeyForm.errors.name ? 'passkey-name-error' : undefined"
              />
              <p
                v-if="passkeyForm.errors.name"
                id="passkey-name-error"
                role="alert"
                class="text-sm font-medium text-destructive"
              >
                {{ passkeyForm.errors.name }}
              </p>
            </div>
            <div>
              <Button type="submit" :disabled="passkeyForm.processing">
                <Loader2
                  v-if="passkeyForm.processing"
                  class="size-4 animate-spin"
                  aria-hidden="true"
                />
                <KeyRound v-else class="size-4" aria-hidden="true" />
                Register passkey
              </Button>
            </div>
          </form>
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
              :disabled="revokeOthersForm.processing"
              @click="revokeOtherSessions"
            >
              <Loader2
                v-if="revokeOthersForm.processing"
                class="size-4 animate-spin"
                aria-hidden="true"
              />
              <LogOut v-else class="size-4" aria-hidden="true" />
              Revoke other sessions
            </Button>
          </div>
        </CardHeader>
        <CardContent>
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
                  {{ formattedDate(session.lastActiveAt) }}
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
            :disabled="disableTotpForm.processing"
            @click="disableTotp"
          >
            <Loader2
              v-if="disableTotpForm.processing"
              class="size-4 animate-spin"
              aria-hidden="true"
            />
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
            :disabled="removePasskeyForm.processing"
            @click="confirmRemovePasskey"
          >
            <Loader2
              v-if="removePasskeyForm.processing"
              class="size-4 animate-spin"
              aria-hidden="true"
            />
            <Trash2 v-else class="size-4" aria-hidden="true" />
            Remove passkey
          </Button>
        </template>
      </Dialog>

    </div>
  </SettingsLayout>
</template>
