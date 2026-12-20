<script setup lang="ts">
import { computed } from 'vue';
import { Link, useForm } from '@inertiajs/vue3';
import { CircleAlert, Loader2, Mail, TriangleAlert } from 'lucide-vue-next';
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
import { useI18n } from '@/composables/useI18n';
import type { MagicLinkConfirmPageProps } from '@/types/pages';

const props = defineProps<MagicLinkConfirmPageProps>();

const { t, formatDate } = useI18n();

const form = useForm({ token: props.token });

const missingToken = computed(() => props.token.trim() === '');
const formattedExpiry = computed(() =>
  formatDate(props.expiresAt, { dateStyle: 'medium', timeStyle: 'short' }),
);
const expired = computed(() => {
  const iso = props.expiresAt;
  if (iso === null || iso === undefined || iso.trim() === '') {
    return false;
  }
  const timestamp = Date.parse(iso);
  return Number.isFinite(timestamp) && timestamp <= Date.now();
});
const canConfirm = computed(() => !missingToken.value && !expired.value);
const accountLabel = computed(() => {
  const email = props.email?.trim() ?? '';
  return email === '' ? 'your account' : email;
});

const inlineLinkClass =
  'inline-flex min-h-10 items-center rounded-sm text-sm font-medium text-primary underline-offset-4 hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background';

function confirmSignIn(): void {
  if (!canConfirm.value) {
    return;
  }
  form.post(props.confirmAction, { preserveScroll: true });
}
</script>

<template>
  <AuthLayout>
    <Card>
      <CardHeader>
        <h1 class="text-xl font-semibold leading-none tracking-tight text-foreground">
          {{ t('auth.magicLinkTitle') }}
        </h1>
        <CardDescription>
          {{ t('auth.magicLinkDescription', { email: accountLabel }) }}
        </CardDescription>
      </CardHeader>

      <CardContent class="grid gap-4">
        <Alert v-if="missingToken" variant="destructive" role="alert">
          <CircleAlert class="mt-0.5 size-5 shrink-0 text-destructive" aria-hidden="true" />
          <div class="grid gap-1">
            <AlertTitle>This sign-in link is incomplete</AlertTitle>
            <AlertDescription class="text-foreground/90">
              The sign-in link is missing its token. Request a new link from the sign-in page.
            </AlertDescription>
          </div>
        </Alert>

        <Alert v-else-if="expired" variant="warning" role="alert">
          <TriangleAlert class="mt-0.5 size-5 shrink-0 text-warning" aria-hidden="true" />
          <div class="grid gap-1">
            <AlertTitle>This sign-in link has expired</AlertTitle>
            <AlertDescription class="text-foreground/90">
              Request a new link from the sign-in page to continue.
              <template v-if="formattedExpiry">
                {{ t('auth.magicLinkExpires', { date: formattedExpiry }) }}
              </template>
            </AlertDescription>
          </div>
        </Alert>

        <dl
          v-if="!missingToken && (props.email || formattedExpiry)"
          class="grid gap-2 rounded-lg border border-border bg-muted/30 p-4 text-sm"
        >
          <div
            v-if="props.email"
            class="flex flex-wrap items-center justify-between gap-2"
          >
            <dt class="text-muted-foreground">{{ t('auth.email') }}</dt>
            <dd class="break-all font-medium text-foreground">{{ props.email }}</dd>
          </div>
          <div
            v-if="formattedExpiry"
            class="flex flex-wrap items-center justify-between gap-2"
          >
            <dt class="text-muted-foreground">Expires</dt>
            <dd class="font-medium tabular-nums text-foreground">{{ formattedExpiry }}</dd>
          </div>
        </dl>

        <form v-if="canConfirm" class="grid gap-3" @submit.prevent="confirmSignIn">
          <input type="hidden" name="token" :value="form.token" />
          <Button type="submit" class="w-full" :disabled="form.processing">
            <Loader2
              v-if="form.processing"
              class="size-4 animate-spin"
              aria-hidden="true"
            />
            <Mail v-else class="size-4" aria-hidden="true" />
            {{ t('auth.magicLinkConfirm') }}
          </Button>
          <p
            v-if="form.errors.token"
            id="magic-link-token-error"
            role="alert"
            class="text-sm font-medium text-destructive"
          >
            {{ form.errors.token }}
          </p>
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
