<script setup lang="ts">
import { computed, nextTick, ref } from 'vue';
import { Link, useForm } from '@inertiajs/vue3';
import { CircleAlert, CircleCheck, Loader2, Mail } from 'lucide-vue-next';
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
import { useI18n } from '@/composables/useI18n';
import { isValidEmail } from '@/lib/validation';
import type { ForgotPasswordPageProps } from '@/types/auth';

const props = defineProps<ForgotPasswordPageProps>();

const { t } = useI18n();

const form = useForm({ email: '' });
const emailDirty = ref(false);
const submitAttempted = ref(false);

const emailValid = computed(() => form.email.trim() !== '' && isValidEmail(form.email));
const emailError = computed<string | null>(() => {
  if (!emailDirty.value && !submitAttempted.value) {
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
const emailDescribedBy = computed(() => {
  if (form.errors.email) {
    return 'forgot-password-email-server-error';
  }
  if (emailError.value) {
    return 'forgot-password-email-error';
  }
  if (emailDirty.value && emailValid.value) {
    return 'forgot-password-email-valid';
  }
  return 'forgot-password-email-hint';
});

const inlineLinkClass =
  'inline-flex min-h-10 items-center rounded-sm text-sm font-medium text-primary underline-offset-4 hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background';

function submit(): void {
  submitAttempted.value = true;
  emailDirty.value = true;
  if (emailError.value) {
    void nextTick(() => document.getElementById('forgot-password-email')?.focus());
    return;
  }
  form.post('/forgot-password', {
    preserveScroll: true,
    onError: () => {
      void nextTick(() => document.getElementById('forgot-password-email')?.focus());
    },
  });
}
</script>

<template>
  <AuthLayout>
    <Card>
      <CardHeader>
        <h1 class="text-xl font-semibold leading-none tracking-tight text-foreground">
          {{ t('auth.forgotPasswordTitle') }}
        </h1>
        <CardDescription>{{ t('auth.forgotPasswordDescription') }}</CardDescription>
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
          <Alert v-if="submitAttempted && emailError" variant="destructive" role="alert">
            <CircleAlert class="mt-0.5 size-5 shrink-0 text-destructive" aria-hidden="true" />
            <AlertDescription class="text-foreground/90">
              {{ t('validation.fixErrors') }}
            </AlertDescription>
          </Alert>

          <div class="grid gap-2">
            <label
              for="forgot-password-email"
              class="text-sm font-medium leading-none text-foreground"
            >
              {{ t('auth.email') }}
            </label>
            <Input
              id="forgot-password-email"
              v-model="form.email"
              type="email"
              inputmode="email"
              autocomplete="email"
              name="email"
              required
              :aria-invalid="form.errors.email || emailError ? 'true' : undefined"
              :aria-describedby="emailDescribedBy"
              @blur="emailDirty = true"
            />
            <p
              v-if="form.errors.email"
              id="forgot-password-email-server-error"
              role="alert"
              class="flex items-center gap-1.5 text-sm font-medium text-destructive"
            >
              <CircleAlert class="size-4 shrink-0" aria-hidden="true" />
              <span>{{ form.errors.email }}</span>
            </p>
            <p
              v-else-if="emailError"
              id="forgot-password-email-error"
              role="alert"
              class="flex items-center gap-1.5 text-sm font-medium text-destructive"
            >
              <CircleAlert class="size-4 shrink-0" aria-hidden="true" />
              <span>{{ emailError }}</span>
            </p>
            <p
              v-else-if="emailDirty && emailValid"
              id="forgot-password-email-valid"
              aria-live="polite"
              class="flex items-center gap-1.5 text-sm font-medium text-success"
            >
              <CircleCheck class="size-4 shrink-0" aria-hidden="true" />
              <span>{{ t('validation.emailValid') }}</span>
            </p>
            <p v-else id="forgot-password-email-hint" class="text-xs text-muted-foreground">
              {{ t('validation.emailFormatHint') }}
            </p>
          </div>

          <Button type="submit" class="w-full" :disabled="form.processing">
            <Loader2
              v-if="form.processing"
              class="size-4 animate-spin"
              aria-hidden="true"
            />
            <Mail v-else class="size-4" aria-hidden="true" />
            {{ t('auth.emailPasswordResetLink') }}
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
