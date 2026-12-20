<script setup lang="ts">
import { computed, nextTick, reactive, ref } from 'vue';
import { Link, useForm } from '@inertiajs/vue3';
import { Check, Circle, CircleAlert, CircleCheck, Loader2, Lock } from 'lucide-vue-next';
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
import PasswordInput from '@/components/ui/PasswordInput.vue';
import { useI18n } from '@/composables/useI18n';
import { evaluatePasswordStrength, isValidEmail } from '@/lib/validation';
import type { ResetPasswordPageProps } from '@/types/auth';

const props = defineProps<ResetPasswordPageProps>();

const { t } = useI18n();

const form = useForm({
  token: props.token,
  email: props.email,
  password: '',
  password_confirmation: '',
});

const dirty = reactive({
  email: false,
  password: false,
  password_confirmation: false,
});
const submitAttempted = ref(false);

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
    emailError.value !== null ||
    passwordError.value !== null ||
    confirmPasswordError.value !== null,
);

const emailDescribedBy = computed(() => {
  if (form.errors.email) {
    return 'reset-password-email-server-error';
  }
  if (emailError.value) {
    return 'reset-password-email-error';
  }
  if (dirty.email && emailValid.value) {
    return 'reset-password-email-valid';
  }
  return 'reset-password-email-hint';
});
const passwordDescribedBy = computed(() => {
  const ids: string[] = [];
  if (form.errors.password) {
    ids.push('reset-password-password-server-error');
  } else if (passwordError.value) {
    ids.push('reset-password-password-error');
  }
  if (showPasswordStrength.value) {
    ids.push('reset-password-password-strength');
  }
  return ids.length > 0 ? ids.join(' ') : undefined;
});
const confirmDescribedBy = computed(() => {
  if (form.errors.password_confirmation) {
    return 'reset-password-confirmation-server-error';
  }
  if (confirmMatchState.value !== 'idle') {
    return 'reset-password-confirmation-match';
  }
  if (confirmPasswordError.value) {
    return 'reset-password-confirmation-error';
  }
  return undefined;
});

const inlineLinkClass =
  'inline-flex min-h-10 items-center rounded-sm text-sm font-medium text-primary underline-offset-4 hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background';

function focusFirstInvalidField(): void {
  void nextTick(() => {
    if (form.errors.email || emailError.value) {
      document.getElementById('reset-password-email')?.focus();
      return;
    }
    if (form.errors.password || passwordError.value) {
      document.getElementById('reset-password-password')?.focus();
      return;
    }
    if (
      form.errors.password_confirmation ||
      confirmMatchState.value === 'mismatch' ||
      confirmPasswordError.value
    ) {
      document.getElementById('reset-password-confirmation')?.focus();
    }
  });
}

function submit(): void {
  submitAttempted.value = true;
  dirty.email = true;
  dirty.password = true;
  dirty.password_confirmation = true;
  if (hasClientErrors.value) {
    focusFirstInvalidField();
    return;
  }
  form.post('/reset-password', {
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
          {{ t('auth.resetPasswordTitle') }}
        </h1>
        <CardDescription>{{ t('auth.resetPasswordDescription') }}</CardDescription>
      </CardHeader>

      <CardContent class="grid gap-4">
        <Alert v-if="props.status" variant="success" role="status" aria-live="polite">
          <CircleCheck class="mt-0.5 size-5 shrink-0 text-success" aria-hidden="true" />
          <div class="grid gap-1">
            <AlertTitle>{{ t('auth.status') }}</AlertTitle>
            <AlertDescription class="text-foreground/90">{{ props.status }}</AlertDescription>
          </div>
        </Alert>

        <Alert v-if="form.errors.token" variant="destructive" role="alert">
          <CircleAlert class="mt-0.5 size-5 shrink-0 text-destructive" aria-hidden="true" />
          <div class="grid gap-1">
            <AlertTitle>{{ t('auth.resetLinkProblemTitle') }}</AlertTitle>
            <AlertDescription class="text-foreground/90">{{ form.errors.token }}</AlertDescription>
          </div>
        </Alert>

        <form class="grid gap-4" novalidate @submit.prevent="submit">
          <Alert v-if="submitAttempted && hasClientErrors" variant="destructive" role="alert">
            <CircleAlert class="mt-0.5 size-5 shrink-0 text-destructive" aria-hidden="true" />
            <AlertDescription class="text-foreground/90">
              {{ t('validation.fixErrors') }}
            </AlertDescription>
          </Alert>

          <input type="hidden" name="token" :value="form.token" />

          <div class="grid gap-2">
            <label
              for="reset-password-email"
              class="text-sm font-medium leading-none text-foreground"
            >
              {{ t('auth.email') }}
            </label>
            <Input
              id="reset-password-email"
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
              id="reset-password-email-server-error"
              role="alert"
              class="flex items-center gap-1.5 text-sm font-medium text-destructive"
            >
              <CircleAlert class="size-4 shrink-0" aria-hidden="true" />
              <span>{{ form.errors.email }}</span>
            </p>
            <p
              v-else-if="emailError"
              id="reset-password-email-error"
              role="alert"
              class="flex items-center gap-1.5 text-sm font-medium text-destructive"
            >
              <CircleAlert class="size-4 shrink-0" aria-hidden="true" />
              <span>{{ emailError }}</span>
            </p>
            <p
              v-else-if="dirty.email && emailValid"
              id="reset-password-email-valid"
              aria-live="polite"
              class="flex items-center gap-1.5 text-sm font-medium text-success"
            >
              <CircleCheck class="size-4 shrink-0" aria-hidden="true" />
              <span>{{ t('validation.emailValid') }}</span>
            </p>
            <p v-else id="reset-password-email-hint" class="text-xs text-muted-foreground">
              {{ t('validation.emailFormatHint') }}
            </p>
          </div>

          <div class="grid gap-2">
            <label
              for="reset-password-password"
              class="text-sm font-medium leading-none text-foreground"
            >
              {{ t('auth.newPassword') }}
            </label>
            <PasswordInput
              id="reset-password-password"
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
              id="reset-password-password-server-error"
              role="alert"
              class="flex items-center gap-1.5 text-sm font-medium text-destructive"
            >
              <CircleAlert class="size-4 shrink-0" aria-hidden="true" />
              <span>{{ form.errors.password }}</span>
            </p>
            <p
              v-else-if="passwordError"
              id="reset-password-password-error"
              role="alert"
              class="flex items-center gap-1.5 text-sm font-medium text-destructive"
            >
              <CircleAlert class="size-4 shrink-0" aria-hidden="true" />
              <span>{{ passwordError }}</span>
            </p>
            <div
              v-if="showPasswordStrength"
              id="reset-password-password-strength"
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
                  <Circle v-else class="size-3.5 shrink-0 text-muted-foreground" aria-hidden="true" />
                  <span>{{ rule.label }}</span>
                </li>
              </ul>
            </div>
          </div>

          <div class="grid gap-2">
            <label
              for="reset-password-confirmation"
              class="text-sm font-medium leading-none text-foreground"
            >
              {{ t('auth.confirmPassword') }}
            </label>
            <PasswordInput
              id="reset-password-confirmation"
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
              id="reset-password-confirmation-server-error"
              role="alert"
              class="flex items-center gap-1.5 text-sm font-medium text-destructive"
            >
              <CircleAlert class="size-4 shrink-0" aria-hidden="true" />
              <span>{{ form.errors.password_confirmation }}</span>
            </p>
            <p
              v-if="confirmMatchState !== 'idle' && !form.errors.password_confirmation"
              id="reset-password-confirmation-match"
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
              id="reset-password-confirmation-error"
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
            <Lock v-else class="size-4" aria-hidden="true" />
            {{ t('auth.resetPassword') }}
          </Button>
        </form>
      </CardContent>

      <CardFooter v-if="props.canLogin" class="justify-center">
        <Link href="/login" :class="inlineLinkClass">
          {{ t('auth.backToSignIn') }}
        </Link>
      </CardFooter>
    </Card>
  </AuthLayout>
</template>
