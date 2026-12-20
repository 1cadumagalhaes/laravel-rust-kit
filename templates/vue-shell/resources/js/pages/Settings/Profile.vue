<script setup lang="ts">
import { computed, nextTick, reactive, ref } from 'vue';
import { Head, useForm } from '@inertiajs/vue3';
import {
  CircleAlert,
  CircleCheck,
  Loader2,
  Mail,
  Save,
  TriangleAlert,
} from 'lucide-vue-next';
import SettingsLayout from '@/layouts/SettingsLayout.vue';
import Alert from '@/components/ui/Alert.vue';
import AlertDescription from '@/components/ui/AlertDescription.vue';
import AlertTitle from '@/components/ui/AlertTitle.vue';
import Badge from '@/components/ui/Badge.vue';
import Button from '@/components/ui/Button.vue';
import Card from '@/components/ui/Card.vue';
import CardContent from '@/components/ui/CardContent.vue';
import CardHeader from '@/components/ui/CardHeader.vue';
import CardTitle from '@/components/ui/CardTitle.vue';
import Input from '@/components/ui/Input.vue';
import { useI18n } from '@/composables/useI18n';
import { isValidEmail } from '@/lib/validation';
import type { ProfileSettingsPageProps } from '@/types/pages';

const props = defineProps<ProfileSettingsPageProps>();

const { t, formatDate } = useI18n();

const form = useForm({
  name: props.user.name,
  email: props.user.email,
});
const resendForm = useForm({});

const dirty = reactive({
  name: false,
  email: false,
});
const submitAttempted = ref(false);

const emailUnverified = computed(() => props.user.emailVerifiedAt === null);
const verifiedLabel = computed(() => formatDate(props.user.emailVerifiedAt));

const nameError = computed<string | null>(() => {
  if (!dirty.name && !submitAttempted.value) {
    return null;
  }
  return form.name.trim() === '' ? t('validation.nameRequired') : null;
});

const emailValid = computed(
  () => props.canChangeEmail && form.email.trim() !== '' && isValidEmail(form.email),
);
const emailError = computed<string | null>(() => {
  if (!props.canChangeEmail) {
    return null;
  }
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

const hasClientErrors = computed(() => nameError.value !== null || emailError.value !== null);

const nameDescribedBy = computed(() => {
  if (form.errors.name) {
    return 'profile-name-server-error';
  }
  if (nameError.value) {
    return 'profile-name-error';
  }
  return undefined;
});

const emailDescribedBy = computed(() => {
  const ids: string[] = [];
  if (!props.canChangeEmail) {
    ids.push('profile-email-hint');
  }
  if (form.errors.email) {
    ids.push('profile-email-server-error');
  } else if (emailError.value) {
    ids.push('profile-email-error');
  } else if (props.canChangeEmail && dirty.email && emailValid.value) {
    ids.push('profile-email-valid');
  } else if (props.canChangeEmail) {
    ids.push('profile-email-format-hint');
  }
  return ids.length > 0 ? ids.join(' ') : undefined;
});

function focusFirstInvalidField(): void {
  if (form.errors.name || nameError.value) {
    document.getElementById('profile-name')?.focus();
    return;
  }
  if (props.canChangeEmail && (form.errors.email || emailError.value)) {
    document.getElementById('profile-email')?.focus();
  }
}

function save(): void {
  submitAttempted.value = true;
  dirty.name = true;
  if (props.canChangeEmail) {
    dirty.email = true;
  }
  if (hasClientErrors.value) {
    void nextTick(() => focusFirstInvalidField());
    return;
  }
  form.post('/settings/profile', {
    preserveScroll: true,
    onError: () => {
      void nextTick(() => focusFirstInvalidField());
    },
  });
}

function resendVerification(): void {
  resendForm.post('/email/verification-notification', { preserveScroll: true });
}
</script>

<template>
  <SettingsLayout>
    <Head :title="t('settings.profile.title')" />
    <div class="grid gap-6">
      <header class="grid gap-1">
        <h1 class="text-2xl font-semibold tracking-tight text-foreground">
          {{ t('settings.profile.title') }}
        </h1>
        <p class="text-sm text-muted-foreground">{{ t('settings.profile.description') }}</p>
      </header>

      <Alert v-if="props.status" variant="success" role="status" aria-live="polite">
        <CircleCheck class="mt-0.5 size-5 shrink-0 text-success" aria-hidden="true" />
        <div class="grid gap-1">
          <AlertTitle>{{ t('flash.success') }}</AlertTitle>
          <AlertDescription class="text-foreground/90">{{ props.status }}</AlertDescription>
        </div>
      </Alert>

      <Alert v-if="emailUnverified" variant="warning" role="status">
        <TriangleAlert class="mt-0.5 size-5 shrink-0 text-warning" aria-hidden="true" />
        <div class="grid flex-1 gap-3">
          <div class="grid gap-1">
            <AlertTitle>{{ t('user.emailUnverified') }}</AlertTitle>
            <AlertDescription class="text-foreground/90">
              {{ t('settings.profile.verifyEmailDescription') }}
            </AlertDescription>
          </div>
          <div>
            <Button
              variant="outline"
              type="button"
              :disabled="resendForm.processing"
              @click="resendVerification"
            >
              <Loader2
                v-if="resendForm.processing"
                class="size-4 animate-spin"
                aria-hidden="true"
              />
              <Mail v-else class="size-4" aria-hidden="true" />
              {{ t('auth.resendVerification') }}
            </Button>
          </div>
        </div>
      </Alert>

      <Card>
        <CardHeader>
          <CardTitle as="h2" class="text-lg">
            {{ t('settings.profile.accountDetails') }}
          </CardTitle>
        </CardHeader>
        <CardContent>
          <form class="grid gap-4" novalidate @submit.prevent="save">
            <Alert v-if="submitAttempted && hasClientErrors" variant="destructive" role="alert">
              <CircleAlert class="mt-0.5 size-5 shrink-0 text-destructive" aria-hidden="true" />
              <AlertDescription class="text-foreground/90">
                {{ t('validation.fixErrors') }}
              </AlertDescription>
            </Alert>

            <div class="grid gap-2">
              <label
                for="profile-name"
                class="text-sm font-medium leading-none text-foreground"
              >
                {{ t('auth.name') }}
              </label>
              <Input
                id="profile-name"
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
                id="profile-name-server-error"
                role="alert"
                class="flex items-center gap-1.5 text-sm font-medium text-destructive"
              >
                <CircleAlert class="size-4 shrink-0" aria-hidden="true" />
                <span>{{ form.errors.name }}</span>
              </p>
              <p
                v-else-if="nameError"
                id="profile-name-error"
                role="alert"
                class="flex items-center gap-1.5 text-sm font-medium text-destructive"
              >
                <CircleAlert class="size-4 shrink-0" aria-hidden="true" />
                <span>{{ nameError }}</span>
              </p>
            </div>

            <div class="grid gap-2">
              <label
                for="profile-email"
                class="text-sm font-medium leading-none text-foreground"
              >
                {{ t('auth.email') }}
              </label>
              <Input
                id="profile-email"
                v-model="form.email"
                type="email"
                inputmode="email"
                autocomplete="email"
                name="email"
                :disabled="!props.canChangeEmail"
                :aria-invalid="form.errors.email || emailError ? 'true' : undefined"
                :aria-describedby="emailDescribedBy"
                @blur="dirty.email = true"
              />
              <p
                v-if="!props.canChangeEmail"
                id="profile-email-hint"
                class="text-sm text-muted-foreground"
              >
                {{ t('settings.profile.emailDisabledHint') }}
              </p>
              <p
                v-if="form.errors.email"
                id="profile-email-server-error"
                role="alert"
                class="flex items-center gap-1.5 text-sm font-medium text-destructive"
              >
                <CircleAlert class="size-4 shrink-0" aria-hidden="true" />
                <span>{{ form.errors.email }}</span>
              </p>
              <p
                v-else-if="emailError"
                id="profile-email-error"
                role="alert"
                class="flex items-center gap-1.5 text-sm font-medium text-destructive"
              >
                <CircleAlert class="size-4 shrink-0" aria-hidden="true" />
                <span>{{ emailError }}</span>
              </p>
              <p
                v-else-if="props.canChangeEmail && dirty.email && emailValid"
                id="profile-email-valid"
                aria-live="polite"
                class="flex items-center gap-1.5 text-sm font-medium text-success"
              >
                <CircleCheck class="size-4 shrink-0" aria-hidden="true" />
                <span>{{ t('validation.emailValid') }}</span>
              </p>
              <p
                v-else-if="props.canChangeEmail"
                id="profile-email-format-hint"
                class="text-xs text-muted-foreground"
              >
                {{ t('validation.emailFormatHint') }}
              </p>
            </div>

            <div class="flex flex-wrap items-center gap-2 text-sm">
              <Badge :variant="emailUnverified ? 'warning' : 'success'">
                <CircleAlert
                  v-if="emailUnverified"
                  class="size-3"
                  aria-hidden="true"
                />
                <CircleCheck v-else class="size-3" aria-hidden="true" />
                {{ emailUnverified ? t('user.emailUnverified') : t('settings.profile.emailVerified') }}
              </Badge>
              <span v-if="verifiedLabel" class="text-muted-foreground tabular-nums">
                {{ verifiedLabel }}
              </span>
            </div>

            <div class="flex justify-end">
              <Button type="submit" :disabled="form.processing">
                <Loader2
                  v-if="form.processing"
                  class="size-4 animate-spin"
                  aria-hidden="true"
                />
                <Save v-else class="size-4" aria-hidden="true" />
                {{ t('common.save') }}
              </Button>
            </div>
          </form>
        </CardContent>
      </Card>
    </div>
  </SettingsLayout>
</template>
