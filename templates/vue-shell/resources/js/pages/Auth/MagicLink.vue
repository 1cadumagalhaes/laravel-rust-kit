<script setup lang="ts">
import { computed } from 'vue';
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
import type { MagicLinkPageProps } from '@/types/auth';

const props = defineProps<MagicLinkPageProps>();

const { t } = useI18n();

const requestForm = useForm({ email: '' });

const isConfirmMode = computed(() => props.mode === 'confirm');
const confirmUrl = computed(() => {
  const value = props.confirmUrl?.trim() ?? '';
  return value === '' ? null : value;
});

const inlineLinkClass =
  'inline-flex min-h-10 items-center rounded-sm text-sm font-medium text-primary underline-offset-4 hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background';

function requestMagicLink(): void {
  requestForm.post('/auth/magic-link', {
    preserveScroll: true,
    onSuccess: () => {
      requestForm.reset('email');
    },
  });
}
</script>

<template>
  <AuthLayout>
    <Card>
      <CardHeader>
        <h1 class="text-xl font-semibold leading-none tracking-tight text-foreground">
          {{ isConfirmMode ? t('auth.magicLinkTitle') : t('auth.emailMagicLink') }}
        </h1>
        <CardDescription>
          {{
            isConfirmMode
              ? t('auth.magicLinkDescription', { email: 'your account' })
              : 'Enter your e-mail address and we will send you a one-time sign-in link.'
          }}
        </CardDescription>
      </CardHeader>

      <CardContent class="grid gap-4">
        <Alert v-if="props.status" variant="success" role="status" aria-live="polite">
          <CircleCheck class="mt-0.5 size-5 shrink-0 text-success" aria-hidden="true" />
          <div class="grid gap-1">
            <AlertTitle>{{ t('auth.status') }}</AlertTitle>
            <AlertDescription class="text-foreground/90">{{ props.status }}</AlertDescription>
          </div>
        </Alert>

        <template v-if="isConfirmMode">
          <Alert v-if="!confirmUrl" variant="destructive" role="alert">
            <CircleAlert class="mt-0.5 size-5 shrink-0 text-destructive" aria-hidden="true" />
            <div class="grid gap-1">
              <AlertTitle>This sign-in link is incomplete</AlertTitle>
              <AlertDescription class="text-foreground/90">
                The confirmation target is missing. Request a new link from the sign-in page.
              </AlertDescription>
            </div>
          </Alert>

          <!-- GET-safe confirmation: zero writes on mount or GET; user must submit explicitly. -->
          <form v-else method="post" :action="confirmUrl" class="grid gap-3">
            <input
              v-if="props.csrfToken"
              type="hidden"
              name="_token"
              :value="props.csrfToken"
            />
            <Button type="submit" class="w-full">
              <Mail class="size-4" aria-hidden="true" />
              {{ t('auth.magicLinkConfirm') }}
            </Button>
          </form>
        </template>

        <form v-else class="grid gap-4" novalidate @submit.prevent="requestMagicLink">
          <div class="grid gap-2">
            <label
              for="magic-link-request-email"
              class="text-sm font-medium leading-none text-foreground"
            >
              {{ t('auth.email') }}
            </label>
            <Input
              id="magic-link-request-email"
              v-model="requestForm.email"
              type="email"
              inputmode="email"
              autocomplete="email"
              name="email"
              required
              :aria-invalid="requestForm.errors.email ? 'true' : undefined"
              :aria-describedby="
                requestForm.errors.email ? 'magic-link-request-email-error' : undefined
              "
            />
            <p
              v-if="requestForm.errors.email"
              id="magic-link-request-email-error"
              role="alert"
              class="text-sm font-medium text-destructive"
            >
              {{ requestForm.errors.email }}
            </p>
          </div>

          <Button type="submit" class="w-full" :disabled="requestForm.processing">
            <Loader2
              v-if="requestForm.processing"
              class="size-4 animate-spin"
              aria-hidden="true"
            />
            <Mail v-else class="size-4" aria-hidden="true" />
            {{ t('auth.emailMagicLink') }}
          </Button>
        </form>
      </CardContent>

      <CardFooter class="justify-center">
        <Link href="/login" :class="inlineLinkClass">
          {{ t('auth.backToSignIn') }}
        </Link>
      </CardFooter>
    </Card>
  </AuthLayout>
</template>
