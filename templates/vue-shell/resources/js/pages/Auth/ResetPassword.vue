<script setup lang="ts">
import { Link, useForm } from '@inertiajs/vue3';
import { CircleAlert, CircleCheck, Loader2, Lock } from 'lucide-vue-next';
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
import CardTitle from '@/components/ui/CardTitle.vue';
import Input from '@/components/ui/Input.vue';
import { useI18n } from '@/composables/useI18n';
import type { ResetPasswordPageProps } from '@/types/pages';

const props = defineProps<ResetPasswordPageProps>();

const { t } = useI18n();

const form = useForm({
  token: props.token,
  email: props.email,
  password: '',
  password_confirmation: '',
});

const inlineLinkClass =
  'inline-flex min-h-10 items-center rounded-sm text-sm font-medium text-primary underline-offset-4 hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background';

function submit(): void {
  form.post('/reset-password', { preserveScroll: true });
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
            <AlertTitle>Reset link problem</AlertTitle>
            <AlertDescription class="text-foreground/90">{{ form.errors.token }}</AlertDescription>
          </div>
        </Alert>

        <form class="grid gap-4" novalidate @submit.prevent="submit">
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
              :aria-invalid="form.errors.email ? 'true' : undefined"
              :aria-describedby="form.errors.email ? 'reset-password-email-error' : undefined"
            />
            <p
              v-if="form.errors.email"
              id="reset-password-email-error"
              role="alert"
              class="text-sm font-medium text-destructive"
            >
              {{ form.errors.email }}
            </p>
          </div>

          <div class="grid gap-2">
            <label
              for="reset-password-password"
              class="text-sm font-medium leading-none text-foreground"
            >
              {{ t('auth.newPassword') }}
            </label>
            <Input
              id="reset-password-password"
              v-model="form.password"
              type="password"
              autocomplete="new-password"
              name="password"
              required
              :aria-invalid="form.errors.password ? 'true' : undefined"
              :aria-describedby="
                form.errors.password ? 'reset-password-password-error' : undefined
              "
            />
            <p
              v-if="form.errors.password"
              id="reset-password-password-error"
              role="alert"
              class="text-sm font-medium text-destructive"
            >
              {{ form.errors.password }}
            </p>
          </div>

          <div class="grid gap-2">
            <label
              for="reset-password-confirmation"
              class="text-sm font-medium leading-none text-foreground"
            >
              {{ t('auth.confirmPassword') }}
            </label>
            <Input
              id="reset-password-confirmation"
              v-model="form.password_confirmation"
              type="password"
              autocomplete="new-password"
              name="password_confirmation"
              required
              :aria-invalid="form.errors.password_confirmation ? 'true' : undefined"
              :aria-describedby="
                form.errors.password_confirmation
                  ? 'reset-password-confirmation-error'
                  : undefined
              "
            />
            <p
              v-if="form.errors.password_confirmation"
              id="reset-password-confirmation-error"
              role="alert"
              class="text-sm font-medium text-destructive"
            >
              {{ form.errors.password_confirmation }}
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
