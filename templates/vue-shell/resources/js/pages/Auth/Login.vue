<script setup lang="ts">
import { computed, nextTick, reactive, ref } from 'vue';
import { Link, useForm } from '@inertiajs/vue3';
import { CircleAlert, CircleCheck, KeyRound, Loader2, Mail } from 'lucide-vue-next';
import AuthLayout from '@/layouts/AuthLayout.vue';
import SocialProviderIcon, {
  canonicalProviderLabel,
} from '@/components/auth/SocialProviderIcon.vue';
import Alert from '@/components/ui/Alert.vue';
import AlertDescription from '@/components/ui/AlertDescription.vue';
import AlertTitle from '@/components/ui/AlertTitle.vue';
import Button from '@/components/ui/Button.vue';
import Card from '@/components/ui/Card.vue';
import CardContent from '@/components/ui/CardContent.vue';
import CardDescription from '@/components/ui/CardDescription.vue';
import CardFooter from '@/components/ui/CardFooter.vue';
import CardHeader from '@/components/ui/CardHeader.vue';
import Input from '@/components/ui/Input.vue';
import PasswordInput from '@/components/ui/PasswordInput.vue';
import Separator from '@/components/ui/Separator.vue';
import { useI18n } from '@/composables/useI18n';
import { useShell } from '@/composables/useShell';
import { isValidEmail } from '@/lib/validation';
import { trackEvent } from '@/lib/telemetry';
import {
  csrfHeaders,
  extractErrorMessage,
  isWebAuthnSupported,
  serializeAssertionCredential,
  toRequestOptions,
} from '@/lib/webauthn';
import type { LoginPageProps } from '@/types/auth';

const props = defineProps<LoginPageProps>();

const { t } = useI18n();
const { registrationEnabled } = useShell();

const form = useForm({
  email: '',
  password: '',
  remember: false,
});
const magicForm = useForm({ email: '' });

const dirty = reactive({
  email: false,
  password: false,
  magicEmail: false,
});
const submitAttempted = ref(false);
const magicSubmitAttempted = ref(false);

const passkeyProcessing = ref(false);
const passkeyError = ref<string | null>(null);
const showMagicLink = ref(false);
const magicLinkSent = ref(false);

const hasAlternatives = computed(
  () => props.socialProviders.length > 0 || props.canPasskey || props.canMagicLink,
);

const emailValid = computed(() => form.email.trim() !== '' && isValidEmail(form.email));
const emailError = computed<string | null>(() => {
  if (!dirty.email && !submitAttempted.value) {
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
const passwordError = computed<string | null>(() => {
  if (!dirty.password && !submitAttempted.value) {
    return null;
  }
  if (form.password.length === 0) {
    return t('validation.passwordRequired');
  }
  return null;
});
const magicEmailValid = computed(
  () => magicForm.email.trim() !== '' && isValidEmail(magicForm.email),
);
const magicEmailError = computed<string | null>(() => {
  if (!dirty.magicEmail && !magicSubmitAttempted.value) {
    return null;
  }
  if (magicForm.email.trim() === '') {
    return t('validation.emailRequired');
  }
  if (!isValidEmail(magicForm.email)) {
    return t('validation.emailInvalid');
  }
  return null;
});

const hasClientErrors = computed(() => emailError.value !== null || passwordError.value !== null);

const emailDescribedBy = computed(() => {
  const ids: string[] = [];
  if (form.errors.email) {
    ids.push('login-email-server-error');
  } else if (emailError.value) {
    ids.push('login-email-error');
  } else if (dirty.email && emailValid.value) {
    ids.push('login-email-valid');
  } else {
    ids.push('login-email-hint');
  }
  return ids.join(' ');
});

const passwordDescribedBy = computed(() => {
  const ids: string[] = [];
  if (form.errors.password) {
    ids.push('login-password-server-error');
  } else if (passwordError.value) {
    ids.push('login-password-error');
  }
  return ids.length > 0 ? ids.join(' ') : undefined;
});

const magicEmailDescribedBy = computed(() => {
  if (magicForm.errors.email) {
    return 'magic-link-email-server-error';
  }
  if (magicEmailError.value) {
    return 'magic-link-email-error';
  }
  if (dirty.magicEmail && magicEmailValid.value) {
    return 'magic-link-email-valid';
  }
  return 'magic-link-email-hint';
});

const providerLinkClass =
  'inline-flex min-h-10 w-full items-center justify-center gap-2 whitespace-nowrap rounded-md border border-input bg-background px-4 py-2 text-sm font-medium text-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background';
const inlineLinkClass =
  'inline-flex min-h-10 items-center rounded-sm text-sm font-medium text-primary underline-offset-4 hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background';

function focusFirstLoginError(): void {
  void nextTick(() => {
    if (form.errors.email || emailError.value) {
      document.getElementById('login-email')?.focus();
      return;
    }
    if (form.errors.password || passwordError.value) {
      document.getElementById('login-password')?.focus();
    }
  });
}

function socialRedirectHref(providerId: string): string {
  return `/auth/social/${encodeURIComponent(providerId)}/redirect`;
}

function submit(): void {
  submitAttempted.value = true;
  dirty.email = true;
  dirty.password = true;
  if (emailError.value || passwordError.value) {
    focusFirstLoginError();
    return;
  }
  trackEvent('auth_login_submitted', { method: 'password' });
  form.post('/login', {
    preserveScroll: true,
    onError: () => focusFirstLoginError(),
  });
}

async function signInWithPasskey(): Promise<void> {
  passkeyError.value = null;
  if (!isWebAuthnSupported()) {
    passkeyError.value = t('auth.passkeyUnsupported');
    return;
  }

  passkeyProcessing.value = true;
  trackEvent('auth_login_submitted', { method: 'passkey' });
  try {
    const optionsResponse = await fetch('/passkeys/login/options', {
      method: 'POST',
      credentials: 'same-origin',
      headers: csrfHeaders(),
      body: JSON.stringify({}),
    });
    const optionsPayload: unknown = await optionsResponse.json().catch(() => null);
    if (!optionsResponse.ok) {
      passkeyError.value = extractErrorMessage(
        optionsPayload,
        t('auth.passkeyStartError'),
      );
      return;
    }

    const credential = await navigator.credentials.get({
      publicKey: toRequestOptions(optionsPayload),
    });
    if (!(credential instanceof PublicKeyCredential)) {
      passkeyError.value = t('auth.passkeyCanceled');
      return;
    }

    const verifyResponse = await fetch('/passkeys/login', {
      method: 'POST',
      credentials: 'same-origin',
      headers: csrfHeaders(),
      body: JSON.stringify(serializeAssertionCredential(credential)),
    });
    const verifyPayload: unknown = await verifyResponse.json().catch(() => null);
    if (!verifyResponse.ok) {
      passkeyError.value = extractErrorMessage(verifyPayload, t('auth.passkeyFailed'));
      return;
    }

    const redirect =
      typeof verifyPayload === 'object' &&
      verifyPayload !== null &&
      typeof (verifyPayload as Record<string, unknown>).redirect === 'string'
        ? ((verifyPayload as Record<string, unknown>).redirect as string)
        : '/dashboard';
    window.location.assign(redirect);
  } catch (error) {
    passkeyError.value =
      error instanceof Error && error.message ? error.message : t('auth.passkeyFailed');
  } finally {
    passkeyProcessing.value = false;
  }
}

function toggleMagicLink(): void {
  showMagicLink.value = !showMagicLink.value;
  if (showMagicLink.value && magicForm.email === '') {
    magicForm.email = form.email;
  }
  if (!showMagicLink.value) {
    magicLinkSent.value = false;
    magicSubmitAttempted.value = false;
  }
}

function requestMagicLink(): void {
  magicSubmitAttempted.value = true;
  dirty.magicEmail = true;
  if (magicEmailError.value) {
    void nextTick(() => document.getElementById('magic-link-email')?.focus());
    return;
  }
  trackEvent('auth_login_submitted', { method: 'magic_link' });
  magicForm.post('/auth/magic-link', {
    preserveScroll: true,
    onSuccess: () => {
      magicLinkSent.value = true;
    },
    onError: () => {
      void nextTick(() => document.getElementById('magic-link-email')?.focus());
    },
  });
}
</script>

<template>
  <AuthLayout>
    <Card>
      <CardHeader>
        <h1 class="text-xl font-semibold leading-none tracking-tight text-foreground">
          {{ t('auth.signInTitle') }}
        </h1>
        <CardDescription>{{ t('auth.signInDescription') }}</CardDescription>
      </CardHeader>

      <CardContent class="grid gap-4">
        <Alert v-if="props.status" variant="success" role="status" aria-live="polite">
          <CircleCheck class="mt-0.5 size-5 shrink-0 text-success" aria-hidden="true" />
          <div class="grid gap-1">
            <AlertTitle>{{ t('auth.status') }}</AlertTitle>
            <AlertDescription class="text-foreground/90">{{ props.status }}</AlertDescription>
          </div>
        </Alert>

        <form class="grid gap-4" novalidate @submit.prevent="submit">
          <Alert v-if="submitAttempted && hasClientErrors" variant="destructive" role="alert">
            <CircleAlert class="mt-0.5 size-5 shrink-0 text-destructive" aria-hidden="true" />
            <AlertDescription class="text-foreground/90">
              {{ t('validation.fixErrors') }}
            </AlertDescription>
          </Alert>

          <div class="grid gap-2">
            <label for="login-email" class="text-sm font-medium leading-none text-foreground">
              {{ t('auth.email') }}
            </label>
            <Input
              id="login-email"
              v-model="form.email"
              type="email"
              inputmode="email"
              autocomplete="username"
              name="email"
              required
              :aria-invalid="form.errors.email || emailError ? 'true' : undefined"
              :aria-describedby="emailDescribedBy"
              @blur="dirty.email = true"
            />
            <p
              v-if="form.errors.email"
              id="login-email-server-error"
              role="alert"
              class="flex items-center gap-1.5 text-sm font-medium text-destructive"
            >
              <CircleAlert class="size-4 shrink-0" aria-hidden="true" />
              <span>{{ form.errors.email }}</span>
            </p>
            <p
              v-else-if="emailError"
              id="login-email-error"
              role="alert"
              class="flex items-center gap-1.5 text-sm font-medium text-destructive"
            >
              <CircleAlert class="size-4 shrink-0" aria-hidden="true" />
              <span>{{ emailError }}</span>
            </p>
            <p
              v-else-if="dirty.email && emailValid"
              id="login-email-valid"
              aria-live="polite"
              class="flex items-center gap-1.5 text-sm font-medium text-success"
            >
              <CircleCheck class="size-4 shrink-0" aria-hidden="true" />
              <span>{{ t('validation.emailValid') }}</span>
            </p>
            <p v-else id="login-email-hint" class="text-xs text-muted-foreground">
              {{ t('validation.emailFormatHint') }}
            </p>
          </div>

          <div class="grid gap-2">
            <div class="flex flex-wrap items-center justify-between gap-2">
              <label
                for="login-password"
                class="text-sm font-medium leading-none text-foreground"
              >
                {{ t('auth.password') }}
              </label>
              <Link
                v-if="props.canResetPassword"
                href="/forgot-password"
                :class="inlineLinkClass"
              >
                {{ t('auth.forgotPassword') }}
              </Link>
            </div>
            <PasswordInput
              id="login-password"
              v-model="form.password"
              autocomplete="current-password"
              name="password"
              required
              :aria-invalid="form.errors.password || passwordError ? 'true' : undefined"
              :aria-describedby="passwordDescribedBy"
              @blur="dirty.password = true"
            />
            <p
              v-if="form.errors.password"
              id="login-password-server-error"
              role="alert"
              class="flex items-center gap-1.5 text-sm font-medium text-destructive"
            >
              <CircleAlert class="size-4 shrink-0" aria-hidden="true" />
              <span>{{ form.errors.password }}</span>
            </p>
            <p
              v-else-if="passwordError"
              id="login-password-error"
              role="alert"
              class="flex items-center gap-1.5 text-sm font-medium text-destructive"
            >
              <CircleAlert class="size-4 shrink-0" aria-hidden="true" />
              <span>{{ passwordError }}</span>
            </p>
          </div>

          <label
            for="login-remember"
            class="flex min-h-10 w-fit cursor-pointer items-center gap-2 text-sm text-foreground"
          >
            <input
              id="login-remember"
              v-model="form.remember"
              type="checkbox"
              name="remember"
              class="size-4 rounded border-input accent-primary"
            />
            <span>{{ t('auth.rememberMe') }}</span>
          </label>

          <Button type="submit" class="w-full" :disabled="form.processing">
            <Loader2
              v-if="form.processing"
              class="size-4 animate-spin"
              aria-hidden="true"
            />
            {{ t('auth.signIn') }}
          </Button>
        </form>

        <template v-if="hasAlternatives">
          <div class="flex items-center gap-3">
            <Separator class="flex-1" />
            <span class="text-xs font-medium uppercase tracking-wide text-muted-foreground">
              {{ t('auth.orContinueWith') }}
            </span>
            <Separator class="flex-1" />
          </div>

          <div class="grid gap-2">
            <a
              v-for="provider in props.socialProviders"
              :key="provider.id"
              :href="socialRedirectHref(provider.id)"
              :class="providerLinkClass"
              @click="trackEvent('auth_login_submitted', { method: 'social', provider: provider.id })"
            >
              <SocialProviderIcon :provider-id="provider.id" />
              <span>
                {{
                  t('auth.continueWith', {
                    provider: canonicalProviderLabel(provider.id, provider.label),
                  })
                }}
              </span>
            </a>

            <template v-if="props.canPasskey">
              <Button
                variant="outline"
                type="button"
                :disabled="passkeyProcessing"
                @click="signInWithPasskey"
              >
                <Loader2
                  v-if="passkeyProcessing"
                  class="size-4 animate-spin"
                  aria-hidden="true"
                />
                <KeyRound v-else class="size-4" aria-hidden="true" />
                {{ t('auth.signInWithPasskey') }}
              </Button>
              <Alert v-if="passkeyError" variant="destructive" role="alert">
                <CircleAlert class="mt-0.5 size-5 shrink-0 text-destructive" aria-hidden="true" />
                <AlertDescription class="text-foreground/90">{{ passkeyError }}</AlertDescription>
              </Alert>
            </template>

            <template v-if="props.canMagicLink">
              <Button
                variant="outline"
                type="button"
                :aria-expanded="showMagicLink"
                aria-controls="magic-link-form"
                @click="toggleMagicLink"
              >
                <Mail class="size-4" aria-hidden="true" />
                {{ t('auth.emailMagicLink') }}
              </Button>

              <form
                v-if="showMagicLink"
                id="magic-link-form"
                class="grid gap-3 rounded-lg border border-border bg-muted/30 p-4"
                novalidate
                @submit.prevent="requestMagicLink"
              >
                <div class="grid gap-2">
                  <label
                    for="magic-link-email"
                    class="text-sm font-medium leading-none text-foreground"
                  >
                    {{ t('auth.email') }}
                  </label>
                  <Input
                    id="magic-link-email"
                    v-model="magicForm.email"
                    type="email"
                    inputmode="email"
                    autocomplete="email"
                    name="email"
                    required
                    :aria-invalid="magicForm.errors.email || magicEmailError ? 'true' : undefined"
                    :aria-describedby="magicEmailDescribedBy"
                    @blur="dirty.magicEmail = true"
                  />
                  <p
                    v-if="magicForm.errors.email"
                    id="magic-link-email-server-error"
                    role="alert"
                    class="flex items-center gap-1.5 text-sm font-medium text-destructive"
                  >
                    <CircleAlert class="size-4 shrink-0" aria-hidden="true" />
                    <span>{{ magicForm.errors.email }}</span>
                  </p>
                  <p
                    v-else-if="magicEmailError"
                    id="magic-link-email-error"
                    role="alert"
                    class="flex items-center gap-1.5 text-sm font-medium text-destructive"
                  >
                    <CircleAlert class="size-4 shrink-0" aria-hidden="true" />
                    <span>{{ magicEmailError }}</span>
                  </p>
                  <p
                    v-else-if="dirty.magicEmail && magicEmailValid"
                    id="magic-link-email-valid"
                    aria-live="polite"
                    class="flex items-center gap-1.5 text-sm font-medium text-success"
                  >
                    <CircleCheck class="size-4 shrink-0" aria-hidden="true" />
                    <span>{{ t('validation.emailValid') }}</span>
                  </p>
                  <p v-else id="magic-link-email-hint" class="text-xs text-muted-foreground">
                    {{ t('validation.emailFormatHint') }}
                  </p>
                </div>
                <Button type="submit" :disabled="magicForm.processing">
                  <Loader2
                    v-if="magicForm.processing"
                    class="size-4 animate-spin"
                    aria-hidden="true"
                  />
                  {{ t('auth.emailMagicLink') }}
                </Button>
                <Alert v-if="magicLinkSent" variant="success" role="status" aria-live="polite">
                  <CircleCheck class="mt-0.5 size-5 shrink-0 text-success" aria-hidden="true" />
                  <AlertDescription class="text-foreground/90">
                    {{ t('auth.magicLinkSentNotice') }}
                  </AlertDescription>
                </Alert>
              </form>
            </template>
          </div>
        </template>
      </CardContent>

      <CardFooter v-if="props.canRegister && registrationEnabled" class="flex-wrap justify-center gap-1 text-sm">
        <span class="text-muted-foreground">{{ t('auth.noAccount') }}</span>
        <Link href="/register" :class="inlineLinkClass">
          {{ t('auth.register') }}
        </Link>
      </CardFooter>
    </Card>
  </AuthLayout>
</template>
