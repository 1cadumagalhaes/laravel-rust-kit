<script setup lang="ts">
import { Link, useForm } from '@inertiajs/vue3';
import { CircleAlert, CircleCheck, Loader2, LogOut, Mail } from 'lucide-vue-next';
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
import { useI18n } from '@/composables/useI18n';
import type { VerifyEmailPageProps } from '@/types/auth';

const props = defineProps<VerifyEmailPageProps>();

const { t } = useI18n();

const resendForm = useForm({});
const logoutForm = useForm({});

const inlineLinkClass =
  'inline-flex min-h-10 items-center justify-center gap-2 whitespace-nowrap rounded-md bg-primary px-4 py-2 text-sm font-medium text-primary-foreground transition-colors hover:bg-primary/90 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background';

function resendVerification(): void {
  resendForm.post('/email/verification-notification', { preserveScroll: true });
}

function logout(): void {
  logoutForm.post('/logout');
}
</script>

<template>
  <AuthLayout>
    <Card>
      <CardHeader>
        <h1 class="text-xl font-semibold leading-none tracking-tight text-foreground">
          {{ t('auth.verifyEmailTitle') }}
        </h1>
        <CardDescription>{{ t('auth.verifyEmailDescription') }}</CardDescription>
      </CardHeader>

      <CardContent class="grid gap-4">
        <Alert v-if="props.verified" variant="success" role="status" aria-live="polite">
          <CircleCheck class="mt-0.5 size-5 shrink-0 text-success" aria-hidden="true" />
          <div class="grid gap-1">
            <AlertTitle>E-mail verified</AlertTitle>
            <AlertDescription class="text-foreground/90">
              Your e-mail address is confirmed. You can continue to your dashboard.
            </AlertDescription>
          </div>
        </Alert>

        <Alert v-if="props.status" variant="success" role="status" aria-live="polite">
          <CircleCheck class="mt-0.5 size-5 shrink-0 text-success" aria-hidden="true" />
          <div class="grid gap-1">
            <AlertTitle>{{ t('auth.status') }}</AlertTitle>
            <AlertDescription class="text-foreground/90">{{ props.status }}</AlertDescription>
          </div>
        </Alert>

        <Alert v-if="resendForm.hasErrors" variant="destructive" role="alert">
          <CircleAlert class="mt-0.5 size-5 shrink-0 text-destructive" aria-hidden="true" />
          <div class="grid gap-1">
            <AlertTitle>{{ t('flash.error') }}</AlertTitle>
            <AlertDescription class="text-foreground/90">
              We could not resend the verification e-mail. Please try again.
            </AlertDescription>
          </div>
        </Alert>

        <div v-if="!props.verified" class="grid gap-2">
          <form @submit.prevent="resendVerification">
            <Button
              type="submit"
              variant="outline"
              class="w-full"
              :disabled="resendForm.processing"
            >
              <Loader2
                v-if="resendForm.processing"
                class="size-4 animate-spin"
                aria-hidden="true"
              />
              <Mail v-else class="size-4" aria-hidden="true" />
              {{ t('auth.resendVerification') }}
            </Button>
          </form>
        </div>

        <div class="grid gap-2">
          <Link v-if="props.verified" href="/dashboard" :class="inlineLinkClass">
            {{ t('nav.dashboard') }}
          </Link>
          <form @submit.prevent="logout">
            <Button
              type="submit"
              variant="outline"
              class="w-full"
              :disabled="logoutForm.processing"
            >
              <Loader2
                v-if="logoutForm.processing"
                class="size-4 animate-spin"
                aria-hidden="true"
              />
              <LogOut v-else class="size-4" aria-hidden="true" />
              {{ t('auth.logout') }}
            </Button>
          </form>
        </div>
      </CardContent>

      <CardFooter
        v-if="!props.verified && props.status !== undefined && props.status !== null"
        class="justify-center"
      >
        <p class="text-center text-sm text-muted-foreground">
          {{ t('auth.verificationSent') }}
        </p>
      </CardFooter>
    </Card>
  </AuthLayout>
</template>
