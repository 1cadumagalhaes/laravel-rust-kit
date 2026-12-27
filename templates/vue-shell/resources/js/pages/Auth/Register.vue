<script setup lang="ts">
import { computed, nextTick, reactive, ref } from 'vue';
import { Link, useForm } from '@inertiajs/vue3';
import { Check, Circle, CircleAlert, CircleCheck, Info, Loader2 } from 'lucide-vue-next';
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
import { evaluatePasswordStrength, isValidEmail } from '@/lib/validation';
import { trackEvent } from '@/lib/telemetry';
import type { RegisterPageProps } from '@/types/auth';

const props = defineProps<RegisterPageProps>();

const { t } = useI18n();
const { shell } = useShell();

const form = useForm({
  name: '',
  email: '',
  password: '',
  password_confirmation: '',
});

const dirty = reactive({
  name: false,
  email: false,
  password: false,
  password_confirmation: false,
});
const submitAttempted = ref(false);

const accountModeNote = computed(() => t(`auth.accountModeNote.${shell.value.accountMode}`));

const nameError = computed<string | null>(() => {
  if (!dirty.name && !submitAttempted.value) {
    return null;
  }
  return form.name.trim() === '' ? t('validation.nameRequired') : null;
});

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

const passwordStrength = computed(() => evaluatePasswordStrength(form.password));
const showPasswordStrength = computed(() => form.password.length > 0);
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
const passwordError = computed<string | null>(() => {
  if (!dirty.password && !submitAttempted.value) {
    return null;
  }
  return form.password.length === 0 ? t('validation.passwordRequired') : null;
});

const confirmMatchState = computed<'idle' | 'match' | 'mismatch'>(() => {
  if (form.password_confirmation.length === 0) {
    return 'idle';
  }
  return form.password_confirmation === form.password ? 'match' : 'mismatch';
});
const confirmPasswordError = computed<string | null>(() => {
  if (!dirty.password_confirmation && !submitAttempted.value) {
    return null;
  }
  if (form.password_confirmation.length === 0) {
    return t('validation.confirmPasswordRequired');
  }
  if (form.password_confirmation !== form.password) {
    return t('validation.passwordMismatch');
  }
  return null;
});

const hasClientErrors = computed(
  () =>
    nameError.value !== null ||
    emailError.value !== null ||
    passwordError.value !== null ||
    confirmPasswordError.value !== null,
);

const nameDescribedBy = computed(() => {
  if (form.errors.name) {
    return 'register-name-server-error';
  }
  if (nameError.value) {
    return 'register-name-error';
  }
  return undefined;
});
const emailDescribedBy = computed(() => {
  if (form.errors.email) {
    return 'register-email-server-error';
  }
  if (emailError.value) {
    return 'register-email-error';
  }
  if (dirty.email && emailValid.value) {
    return 'register-email-valid';
  }
  return 'register-email-hint';
});
const passwordDescribedBy = computed(() => {
  const ids: string[] = [];
  if (form.errors.password) {
    ids.push('register-password-server-error');
  } else if (passwordError.value) {
    ids.push('register-password-error');
  }
  if (showPasswordStrength.value) {
    ids.push('register-password-strength');
  }
  return ids.length > 0 ? ids.join(' ') : undefined;
});
const confirmDescribedBy = computed(() => {
  if (form.errors.password_confirmation) {
    return 'register-password-confirmation-server-error';
  }
  if (confirmMatchState.value !== 'idle') {
    return 'register-password-confirmation-match';
  }
  if (confirmPasswordError.value) {
    return 'register-password-confirmation-error';
  }
  return undefined;
});

const providerLinkClass =
  'inline-flex min-h-10 w-full items-center justify-center gap-2 whitespace-nowrap rounded-md border border-input bg-background px-4 py-2 text-sm font-medium text-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background';
const inlineLinkClass =
  'inline-flex min-h-10 items-center rounded-sm text-sm font-medium text-primary underline-offset-4 hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background';

function focusFirstInvalidField(): void {
  void nextTick(() => {
    if (form.errors.name || nameError.value) {
      document.getElementById('register-name')?.focus();
      return;
    }
    if (form.errors.email || emailError.value) {
      document.getElementById('register-email')?.focus();
      return;
    }
    if (form.errors.password || passwordError.value) {
      document.getElementById('register-password')?.focus();
      return;
    }
    if (
      form.errors.password_confirmation ||
      confirmMatchState.value === 'mismatch' ||
      confirmPasswordError.value
    ) {
      document.getElementById('register-password-confirmation')?.focus();
    }
  });
}

function socialRedirectHref(providerId: string): string {
  return `/auth/social/${encodeURIComponent(providerId)}/redirect`;
}

function submit(): void {
  submitAttempted.value = true;
  dirty.name = true;
  dirty.email = true;
  dirty.password = true;
  dirty.password_confirmation = true;
  if (hasClientErrors.value) {
    focusFirstInvalidField();
    return;
  }
  trackEvent('auth_signup_submitted', { method: 'password' });
  form.post('/register', {
    preserveScroll: true,
    onError: () => focusFirstInvalidField(),
  });
}
</script>

<template>
  <AuthLayout>
    <Card>
      <CardHeader>
        <h1 class="text-xl font-semibold leading-none tracking-tight text-foreground">
          {{ t('auth.registerTitle') }}
        </h1>
        <CardDescription>{{ t('auth.registerDescription') }}</CardDescription>
      </CardHeader>

      <CardContent class="grid gap-4">
        <Alert v-if="props.status" variant="success" role="status" aria-live="polite">
          <CircleCheck class="mt-0.5 size-5 shrink-0 text-success" aria-hidden="true" />
          <div class="grid gap-1">
            <AlertTitle>{{ t('auth.status') }}</AlertTitle>
            <AlertDescription class="text-foreground/90">{{ props.status }}</AlertDescription>
          </div>
        </Alert>

        <p class="flex items-start gap-2 text-sm text-muted-foreground">
          <Info class="mt-0.5 size-4 shrink-0 text-info" aria-hidden="true" />
          <span>{{ accountModeNote }}</span>
        </p>

        <form class="grid gap-4" novalidate @submit.prevent="submit">
          <Alert v-if="submitAttempted && hasClientErrors" variant="destructive" role="alert">
            <CircleAlert class="mt-0.5 size-5 shrink-0 text-destructive" aria-hidden="true" />
            <AlertDescription class="text-foreground/90">
              {{ t('validation.fixErrors') }}
            </AlertDescription>
          </Alert>

          <div class="grid gap-2">
            <label for="register-name" class="text-sm font-medium leading-none text-foreground">
              {{ t('auth.name') }}
            </label>
            <Input
              id="register-name"
              v-model="form.name"
              type="text"
              autocomplete="name"
              name="name"
              required
              :aria-invalid="form.errors.name || nameError ? 'true' : undefined"
              :aria-describedby="nameDescribedBy"
              @blur="dirty.name = true"
            />
            <p
              v-if="form.errors.name"
              id="register-name-server-error"
              role="alert"
              class="flex items-center gap-1.5 text-sm font-medium text-destructive"
            >
              <CircleAlert class="size-4 shrink-0" aria-hidden="true" />
              <span>{{ form.errors.name }}</span>
            </p>
            <p
              v-else-if="nameError"
              id="register-name-error"
              role="alert"
              class="flex items-center gap-1.5 text-sm font-medium text-destructive"
            >
              <CircleAlert class="size-4 shrink-0" aria-hidden="true" />
              <span>{{ nameError }}</span>
            </p>
          </div>

          <div class="grid gap-2">
            <label for="register-email" class="text-sm font-medium leading-none text-foreground">
              {{ t('auth.email') }}
            </label>
            <Input
              id="register-email"
              v-model="form.email"
              type="email"
              inputmode="email"
              autocomplete="email"
              name="email"
              required
              :aria-invalid="form.errors.email || emailError ? 'true' : undefined"
              :aria-describedby="emailDescribedBy"
              @blur="dirty.email = true"
            />
            <p
              v-if="form.errors.email"
              id="register-email-server-error"
              role="alert"
              class="flex items-center gap-1.5 text-sm font-medium text-destructive"
            >
              <CircleAlert class="size-4 shrink-0" aria-hidden="true" />
              <span>{{ form.errors.email }}</span>
            </p>
            <p
              v-else-if="emailError"
              id="register-email-error"
              role="alert"
              class="flex items-center gap-1.5 text-sm font-medium text-destructive"
            >
              <CircleAlert class="size-4 shrink-0" aria-hidden="true" />
              <span>{{ emailError }}</span>
            </p>
            <p
              v-else-if="dirty.email && emailValid"
              id="register-email-valid"
              aria-live="polite"
              class="flex items-center gap-1.5 text-sm font-medium text-success"
            >
              <CircleCheck class="size-4 shrink-0" aria-hidden="true" />
              <span>{{ t('validation.emailValid') }}</span>
            </p>
            <p v-else id="register-email-hint" class="text-xs text-muted-foreground">
              {{ t('validation.emailFormatHint') }}
            </p>
          </div>

          <div class="grid gap-2">
            <label for="register-password" class="text-sm font-medium leading-none text-foreground">
              {{ t('auth.password') }}
            </label>
            <PasswordInput
              id="register-password"
              v-model="form.password"
              autocomplete="new-password"
              name="password"
              required
              :aria-invalid="form.errors.password || passwordError ? 'true' : undefined"
              :aria-describedby="passwordDescribedBy"
              @blur="dirty.password = true"
            />
            <p
              v-if="form.errors.password"
              id="register-password-server-error"
              role="alert"
              class="flex items-center gap-1.5 text-sm font-medium text-destructive"
            >
              <CircleAlert class="size-4 shrink-0" aria-hidden="true" />
              <span>{{ form.errors.password }}</span>
            </p>
            <p
              v-else-if="passwordError"
              id="register-password-error"
              role="alert"
              class="flex items-center gap-1.5 text-sm font-medium text-destructive"
            >
              <CircleAlert class="size-4 shrink-0" aria-hidden="true" />
              <span>{{ passwordError }}</span>
            </p>
            <div v-if="showPasswordStrength" id="register-password-strength" class="grid gap-2 pt-1">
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
                  <Circle v-else class="size-3.5 shrink-0 text-muted-foreground" aria-hidden="true" />
                  <span>{{ rule.label }}</span>
                </li>
              </ul>
            </div>
          </div>

          <div class="grid gap-2">
            <label
              for="register-password-confirmation"
              class="text-sm font-medium leading-none text-foreground"
            >
              {{ t('auth.confirmPassword') }}
            </label>
            <PasswordInput
              id="register-password-confirmation"
              v-model="form.password_confirmation"
              autocomplete="new-password"
              name="password_confirmation"
              required
              :aria-invalid="
                form.errors.password_confirmation ||
                confirmMatchState === 'mismatch' ||
                confirmPasswordError
                  ? 'true'
                  : undefined
              "
              :aria-describedby="confirmDescribedBy"
              @blur="dirty.password_confirmation = true"
            />
            <p
              v-if="form.errors.password_confirmation"
              id="register-password-confirmation-server-error"
              role="alert"
              class="flex items-center gap-1.5 text-sm font-medium text-destructive"
            >
              <CircleAlert class="size-4 shrink-0" aria-hidden="true" />
              <span>{{ form.errors.password_confirmation }}</span>
            </p>
            <p
              v-if="confirmMatchState !== 'idle' && !form.errors.password_confirmation"
              id="register-password-confirmation-match"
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
              v-else-if="confirmPasswordError && !form.errors.password_confirmation"
              id="register-password-confirmation-error"
              role="alert"
              class="flex items-center gap-1.5 text-sm font-medium text-destructive"
            >
              <CircleAlert class="size-4 shrink-0" aria-hidden="true" />
              <span>{{ confirmPasswordError }}</span>
            </p>
          </div>

          <Button type="submit" class="w-full" :disabled="form.processing">
            <Loader2
              v-if="form.processing"
              class="size-4 animate-spin"
              aria-hidden="true"
            />
            {{ t('auth.register') }}
          </Button>
        </form>

        <template v-if="props.socialProviders.length > 0">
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
              <SocialProviderIcon :provider-id="provider.id" />
              <span>
                {{
                  t('auth.continueWith', {
                    provider: canonicalProviderLabel(provider.id, provider.label),
                  })
                }}
              </span>
            </a>
          </div>
        </template>

        <p
          v-if="props.emailVerificationRequired"
          class="flex items-start gap-2 text-sm text-muted-foreground"
        >
          <Info class="mt-0.5 size-4 shrink-0 text-info" aria-hidden="true" />
          <span>{{ t('auth.emailVerificationRequiredNote') }}</span>
        </p>
      </CardContent>

      <CardFooter class="flex-wrap justify-center gap-1 text-sm">
        <span class="text-muted-foreground">{{ t('auth.haveAccount') }}</span>
        <Link href="/login" :class="inlineLinkClass">
          {{ t('auth.signIn') }}
        </Link>
      </CardFooter>
    </Card>
  </AuthLayout>
</template>
