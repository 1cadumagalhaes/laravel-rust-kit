<script setup lang="ts">
import { computed, ref } from 'vue';
import { Link, useForm } from '@inertiajs/vue3';
import { CircleAlert, CircleCheck, KeyRound, Loader2, Mail } from 'lucide-vue-next';
import AuthLayout from '@/layouts/AuthLayout.vue';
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
import Separator from '@/components/ui/Separator.vue';
import { useI18n } from '@/composables/useI18n';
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

const form = useForm({
  email: '',
  password: '',
  remember: false,
});
const magicForm = useForm({ email: '' });

const passkeyProcessing = ref(false);
const passkeyError = ref<string | null>(null);
const showMagicLink = ref(false);
const magicLinkSent = ref(false);

const hasAlternatives = computed(
  () => props.socialProviders.length > 0 || props.canPasskey || props.canMagicLink,
);

const providerLinkClass =
  'inline-flex min-h-10 w-full items-center justify-center gap-2 whitespace-nowrap rounded-md border border-input bg-background px-4 py-2 text-sm font-medium text-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background';
const inlineLinkClass =
  'inline-flex min-h-10 items-center rounded-sm text-sm font-medium text-primary underline-offset-4 hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background';

function socialRedirectHref(providerId: string): string {
  return `/auth/social/${encodeURIComponent(providerId)}/redirect`;
}

function submit(): void {
  form.post('/login', { preserveScroll: true });
}

async function signInWithPasskey(): Promise<void> {
  passkeyError.value = null;
  if (!isWebAuthnSupported()) {
    passkeyError.value = 'Passkeys are not supported in this browser.';
    return;
  }

  passkeyProcessing.value = true;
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
        'Could not start passkey sign-in.',
      );
      return;
    }

    const credential = await navigator.credentials.get({
      publicKey: toRequestOptions(optionsPayload),
    });
    if (!(credential instanceof PublicKeyCredential)) {
      passkeyError.value = 'Passkey sign-in was canceled.';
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
      passkeyError.value = extractErrorMessage(
        verifyPayload,
        'Passkey sign-in failed. Please try again.',
      );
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
      error instanceof Error ? error.message : 'Passkey sign-in failed.';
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
  }
}

function requestMagicLink(): void {
  magicForm.post('/auth/magic-link', {
    preserveScroll: true,
    onSuccess: () => {
      magicLinkSent.value = true;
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
              :aria-invalid="form.errors.email ? 'true' : undefined"
              :aria-describedby="form.errors.email ? 'login-email-error' : undefined"
            />
            <p
              v-if="form.errors.email"
              id="login-email-error"
              role="alert"
              class="text-sm font-medium text-destructive"
            >
              {{ form.errors.email }}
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
            <Input
              id="login-password"
              v-model="form.password"
              type="password"
              autocomplete="current-password"
              name="password"
              required
              :aria-invalid="form.errors.password ? 'true' : undefined"
              :aria-describedby="form.errors.password ? 'login-password-error' : undefined"
            />
            <p
              v-if="form.errors.password"
              id="login-password-error"
              role="alert"
              class="text-sm font-medium text-destructive"
            >
              {{ form.errors.password }}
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
            >
              {{ t('auth.continueWith', { provider: provider.label }) }}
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
                    :aria-invalid="magicForm.errors.email ? 'true' : undefined"
                    :aria-describedby="
                      magicForm.errors.email ? 'magic-link-email-error' : undefined
                    "
                  />
                  <p
                    v-if="magicForm.errors.email"
                    id="magic-link-email-error"
                    role="alert"
                    class="text-sm font-medium text-destructive"
                  >
                    {{ magicForm.errors.email }}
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
                    If an account exists for that e-mail address, a sign-in link is on its way.
                  </AlertDescription>
                </Alert>
              </form>
            </template>
          </div>
        </template>
      </CardContent>

      <CardFooter v-if="props.canRegister" class="flex-wrap justify-center gap-1 text-sm">
        <span class="text-muted-foreground">{{ t('auth.noAccount') }}</span>
        <Link href="/register" :class="inlineLinkClass">
          {{ t('auth.register') }}
        </Link>
      </CardFooter>
    </Card>
  </AuthLayout>
</template>
