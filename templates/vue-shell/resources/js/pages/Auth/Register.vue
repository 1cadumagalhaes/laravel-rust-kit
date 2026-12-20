<script setup lang="ts">
import { computed } from 'vue';
import { Link, useForm } from '@inertiajs/vue3';
import { CircleCheck, Info, Loader2 } from 'lucide-vue-next';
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
import { useShell } from '@/composables/useShell';
import type { RegisterPageProps } from '@/types/auth';
import type { AccountMode } from '@/types/generated';

const props = defineProps<RegisterPageProps>();

const { t } = useI18n();
const { shell } = useShell();

const form = useForm({
  name: '',
  email: '',
  password: '',
  password_confirmation: '',
});

const ACCOUNT_MODE_NOTES: Record<AccountMode, string> = {
  personal_only: 'This application uses personal accounts.',
  organizations_only: 'This application uses organization accounts.',
  both: 'Personal and organization accounts are supported.',
};

const accountModeNote = computed(() => ACCOUNT_MODE_NOTES[shell.value.accountMode]);
const providerLinkClass =
  'inline-flex min-h-10 w-full items-center justify-center gap-2 whitespace-nowrap rounded-md border border-input bg-background px-4 py-2 text-sm font-medium text-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background';
const inlineLinkClass =
  'inline-flex min-h-10 items-center rounded-sm text-sm font-medium text-primary underline-offset-4 hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background';

function socialRedirectHref(providerId: string): string {
  return `/auth/social/${encodeURIComponent(providerId)}/redirect`;
}

function submit(): void {
  form.post('/register', { preserveScroll: true });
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
              :aria-invalid="form.errors.name ? 'true' : undefined"
              :aria-describedby="form.errors.name ? 'register-name-error' : undefined"
            />
            <p
              v-if="form.errors.name"
              id="register-name-error"
              role="alert"
              class="text-sm font-medium text-destructive"
            >
              {{ form.errors.name }}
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
              :aria-invalid="form.errors.email ? 'true' : undefined"
              :aria-describedby="form.errors.email ? 'register-email-error' : undefined"
            />
            <p
              v-if="form.errors.email"
              id="register-email-error"
              role="alert"
              class="text-sm font-medium text-destructive"
            >
              {{ form.errors.email }}
            </p>
          </div>

          <div class="grid gap-2">
            <label for="register-password" class="text-sm font-medium leading-none text-foreground">
              {{ t('auth.password') }}
            </label>
            <Input
              id="register-password"
              v-model="form.password"
              type="password"
              autocomplete="new-password"
              name="password"
              required
              :aria-invalid="form.errors.password ? 'true' : undefined"
              :aria-describedby="form.errors.password ? 'register-password-error' : undefined"
            />
            <p
              v-if="form.errors.password"
              id="register-password-error"
              role="alert"
              class="text-sm font-medium text-destructive"
            >
              {{ form.errors.password }}
            </p>
          </div>

          <div class="grid gap-2">
            <label
              for="register-password-confirmation"
              class="text-sm font-medium leading-none text-foreground"
            >
              {{ t('auth.confirmPassword') }}
            </label>
            <Input
              id="register-password-confirmation"
              v-model="form.password_confirmation"
              type="password"
              autocomplete="new-password"
              name="password_confirmation"
              required
              :aria-invalid="form.errors.password_confirmation ? 'true' : undefined"
              :aria-describedby="
                form.errors.password_confirmation
                  ? 'register-password-confirmation-error'
                  : undefined
              "
            />
            <p
              v-if="form.errors.password_confirmation"
              id="register-password-confirmation-error"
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
              {{ t('auth.continueWith', { provider: provider.label }) }}
            </a>
          </div>
        </template>

        <p
          v-if="props.emailVerificationRequired"
          class="flex items-start gap-2 text-sm text-muted-foreground"
        >
          <Info class="mt-0.5 size-4 shrink-0 text-info" aria-hidden="true" />
          <span>You will need to verify your e-mail address after signing up.</span>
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
