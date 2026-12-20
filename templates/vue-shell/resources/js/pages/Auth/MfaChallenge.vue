<script setup lang="ts">
import { computed, ref } from 'vue';
import { Link, useForm } from '@inertiajs/vue3';
import { CircleCheck, Loader2, ShieldCheck } from 'lucide-vue-next';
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
import type { MfaChallengePageProps } from '@/types/pages';

const props = defineProps<MfaChallengePageProps>();

const { t } = useI18n();

const recoveryMode = ref(false);

const totpForm = useForm({ code: '' });
const recoveryForm = useForm({ recovery_code: '' });

const recoveryAllowed = computed(() => props.recoveryCodeEnabled !== false);
const signedInAs = computed(() => {
  const email = props.email?.trim() ?? '';
  return email === '' ? '' : email;
});

const inlineLinkClass =
  'inline-flex min-h-10 items-center rounded-sm text-sm font-medium text-primary underline-offset-4 hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background';

function submitTotp(): void {
  totpForm.post('/auth/mfa/challenge', { preserveScroll: true });
}

function submitRecovery(): void {
  recoveryForm.post('/auth/mfa/challenge', { preserveScroll: true });
}

function toggleRecoveryMode(): void {
  recoveryMode.value = !recoveryMode.value;
  totpForm.clearErrors();
  recoveryForm.clearErrors();
}
</script>

<template>
  <AuthLayout>
    <Card>
      <CardHeader>
        <h1 class="text-xl font-semibold leading-none tracking-tight text-foreground">
          {{ t('auth.mfaTitle') }}
        </h1>
        <CardDescription>{{ t('auth.mfaDescription') }}</CardDescription>
      </CardHeader>

      <CardContent class="grid gap-4">
        <Alert v-if="props.status" variant="success" role="status" aria-live="polite">
          <CircleCheck class="mt-0.5 size-5 shrink-0 text-success" aria-hidden="true" />
          <div class="grid gap-1">
            <AlertTitle>{{ t('auth.status') }}</AlertTitle>
            <AlertDescription class="text-foreground/90">{{ props.status }}</AlertDescription>
          </div>
        </Alert>

        <p v-if="signedInAs !== ''" class="text-sm text-muted-foreground">
          Signing in as <span class="font-medium text-foreground">{{ signedInAs }}</span>
        </p>

        <form
          v-if="!recoveryMode"
          class="grid gap-4"
          novalidate
          @submit.prevent="submitTotp"
        >
          <div class="grid gap-2">
            <label for="mfa-code" class="text-sm font-medium leading-none text-foreground">
              {{ t('auth.mfaCode') }}
            </label>
            <Input
              id="mfa-code"
              v-model="totpForm.code"
              type="text"
              inputmode="numeric"
              autocomplete="one-time-code"
              name="code"
              pattern="[0-9]{6}"
              maxlength="6"
              required
              class="text-center font-mono tracking-[0.35em] tabular-nums"
              :aria-invalid="totpForm.errors.code ? 'true' : undefined"
              :aria-describedby="totpForm.errors.code ? 'mfa-code-error' : undefined"
            />
            <p
              v-if="totpForm.errors.code"
              id="mfa-code-error"
              role="alert"
              class="text-sm font-medium text-destructive"
            >
              {{ totpForm.errors.code }}
            </p>
          </div>

          <Button type="submit" class="w-full" :disabled="totpForm.processing">
            <Loader2
              v-if="totpForm.processing"
              class="size-4 animate-spin"
              aria-hidden="true"
            />
            <ShieldCheck v-else class="size-4" aria-hidden="true" />
            {{ t('auth.mfaVerify') }}
          </Button>
        </form>

        <form v-else class="grid gap-4" novalidate @submit.prevent="submitRecovery">
          <div class="grid gap-2">
            <label
              for="mfa-recovery-code"
              class="text-sm font-medium leading-none text-foreground"
            >
              Recovery code
            </label>
            <Input
              id="mfa-recovery-code"
              v-model="recoveryForm.recovery_code"
              type="text"
              inputmode="text"
              autocomplete="off"
              name="recovery_code"
              spellcheck="false"
              required
              class="font-mono tabular-nums"
              :aria-invalid="recoveryForm.errors.recovery_code ? 'true' : undefined"
              :aria-describedby="
                recoveryForm.errors.recovery_code ? 'mfa-recovery-code-error' : undefined
              "
            />
            <p
              v-if="recoveryForm.errors.recovery_code"
              id="mfa-recovery-code-error"
              role="alert"
              class="text-sm font-medium text-destructive"
            >
              {{ recoveryForm.errors.recovery_code }}
            </p>
          </div>

          <Button type="submit" class="w-full" :disabled="recoveryForm.processing">
            <Loader2
              v-if="recoveryForm.processing"
              class="size-4 animate-spin"
              aria-hidden="true"
            />
            <ShieldCheck v-else class="size-4" aria-hidden="true" />
            {{ t('auth.mfaVerify') }}
          </Button>
        </form>

        <div v-if="recoveryAllowed" class="flex justify-center">
          <Button
            variant="link"
            type="button"
            :aria-pressed="recoveryMode"
            @click="toggleRecoveryMode"
          >
            {{ recoveryMode ? 'Use an authenticator code' : t('auth.mfaRecoveryCode') }}
          </Button>
        </div>
      </CardContent>

      <CardFooter class="justify-center">
        <Link href="/login" :class="inlineLinkClass">
          {{ t('auth.backToSignIn') }}
        </Link>
      </CardFooter>
    </Card>
  </AuthLayout>
</template>
