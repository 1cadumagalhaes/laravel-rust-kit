<script setup lang="ts">
import { computed, nextTick, reactive, ref } from 'vue';
import { Head, Link, useForm } from '@inertiajs/vue3';
import { Activity, ArrowLeft, CircleAlert, Loader2, Mail } from 'lucide-vue-next';
import PublicLayout from '@/layouts/PublicLayout.vue';
import Alert from '@/components/ui/Alert.vue';
import AlertDescription from '@/components/ui/AlertDescription.vue';
import Button from '@/components/ui/Button.vue';
import Card from '@/components/ui/Card.vue';
import CardContent from '@/components/ui/CardContent.vue';
import CardHeader from '@/components/ui/CardHeader.vue';
import CardTitle from '@/components/ui/CardTitle.vue';
import Input from '@/components/ui/Input.vue';
import Label from '@/components/ui/Label.vue';
import Separator from '@/components/ui/Separator.vue';
import { useI18n } from '@/composables/useI18n';
import { isValidEmail } from '@/lib/validation';
import { trackEvent } from '@/lib/telemetry';
import type { ContactPageProps } from '@/types/pages';

const NAME_MIN_LEN = 2;
const SUBJECT_MIN_LEN = 3;

const props = defineProps<ContactPageProps>();
const { t } = useI18n();

const form = useForm({
  name: '',
  email: '',
  subject: '',
  message: '',
  website: '',
});

const dirty = reactive({
  name: false,
  email: false,
  subject: false,
  message: false,
});
const submitAttempted = ref(false);

const honeypotId = computed(() => `contact-${props.honeypotField}`);

const formError = computed<string | undefined>(
  () => (form.errors as Record<string, string | undefined>).form,
);

const safeMailtoHref = computed<string | null>(() => {
  const email = props.contactEmail.trim();
  if (
    email === '' ||
    /[\s\u0000-\u001f\u007f]/.test(email) ||
    !isValidEmail(email)
  ) {
    return null;
  }
  return `mailto:${email}`;
});

function charCount(value: string): number {
  return Array.from(value).length;
}

const nameCount = computed(() => charCount(form.name));
const subjectCount = computed(() => charCount(form.subject));
const messageCount = computed(() => charCount(form.message));

const rawNameError = computed<string | null>(() => {
  const len = charCount(form.name.trim());
  if (len < NAME_MIN_LEN || len > props.limits.nameMax) {
    return t('public.contact.validation.name', { max: props.limits.nameMax });
  }
  return null;
});

const rawEmailError = computed<string | null>(() => {
  const trimmed = form.email.trim();
  if (trimmed === '' || trimmed.length > props.limits.emailMax || !isValidEmail(trimmed)) {
    return t('public.contact.validation.email');
  }
  return null;
});

const rawSubjectError = computed<string | null>(() => {
  const len = charCount(form.subject.trim());
  if (len < SUBJECT_MIN_LEN || len > props.limits.subjectMax) {
    return t('public.contact.validation.subject', { max: props.limits.subjectMax });
  }
  return null;
});

const rawMessageError = computed<string | null>(() => {
  const len = charCount(form.message.trim());
  if (len < props.limits.messageMin || len > props.limits.messageMax) {
    return t('public.contact.validation.message', {
      min: props.limits.messageMin,
      max: props.limits.messageMax,
    });
  }
  return null;
});

const nameError = computed<string | null>(() =>
  dirty.name || submitAttempted.value ? rawNameError.value : null,
);
const emailError = computed<string | null>(() =>
  dirty.email || submitAttempted.value ? rawEmailError.value : null,
);
const subjectError = computed<string | null>(() =>
  dirty.subject || submitAttempted.value ? rawSubjectError.value : null,
);
const messageError = computed<string | null>(() =>
  dirty.message || submitAttempted.value ? rawMessageError.value : null,
);

const hasClientErrors = computed(
  () =>
    rawNameError.value !== null ||
    rawEmailError.value !== null ||
    rawSubjectError.value !== null ||
    rawMessageError.value !== null,
);

const nameDescribedBy = computed<string>(() => {
  const ids = ['contact-name-counter'];
  if (form.errors.name) {
    ids.unshift('contact-name-server-error');
  } else if (nameError.value) {
    ids.unshift('contact-name-error');
  }
  return ids.join(' ');
});

const emailDescribedBy = computed<string | undefined>(() => {
  if (form.errors.email) {
    return 'contact-email-server-error';
  }
  if (emailError.value) {
    return 'contact-email-error';
  }
  return undefined;
});

const subjectDescribedBy = computed<string>(() => {
  const ids = ['contact-subject-counter'];
  if (form.errors.subject) {
    ids.unshift('contact-subject-server-error');
  } else if (subjectError.value) {
    ids.unshift('contact-subject-error');
  }
  return ids.join(' ');
});

const messageDescribedBy = computed<string>(() => {
  const ids = ['contact-message-hint', 'contact-message-counter'];
  if (form.errors.message) {
    ids.unshift('contact-message-server-error');
  } else if (messageError.value) {
    ids.unshift('contact-message-error');
  }
  return ids.join(' ');
});

function focusFirstError(): void {
  void nextTick(() => {
    if (form.errors.name || rawNameError.value) {
      document.getElementById('contact-name')?.focus();
      return;
    }
    if (form.errors.email || rawEmailError.value) {
      document.getElementById('contact-email')?.focus();
      return;
    }
    if (form.errors.subject || rawSubjectError.value) {
      document.getElementById('contact-subject')?.focus();
      return;
    }
    if (form.errors.message || rawMessageError.value) {
      document.getElementById('contact-message')?.focus();
    }
  });
}

function submit(): void {
  submitAttempted.value = true;
  dirty.name = true;
  dirty.email = true;
  dirty.subject = true;
  dirty.message = true;

  if (hasClientErrors.value) {
    focusFirstError();
    return;
  }

  trackEvent('contact_form_submitted', { source: 'public_contact' });

  form
    .transform((data) => ({
      name: data.name,
      email: data.email,
      subject: data.subject,
      message: data.message,
      [props.honeypotField]: data.website,
    }))
    .post('/contact', {
      preserveScroll: true,
      onSuccess: () => {
        if (Object.keys(form.errors).length === 0) {
          form.reset();
          submitAttempted.value = false;
          dirty.name = false;
          dirty.email = false;
          dirty.subject = false;
          dirty.message = false;
        }
      },
      onError: () => {
        focusFirstError();
      },
    });
}

const infoLinkClass =
  'inline-flex min-h-9 items-center gap-2 rounded-sm text-sm font-medium text-primary underline-offset-4 hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background';
</script>

<template>
  <PublicLayout :app-name="props.appName" max-width="4xl">
    <Head :title="t('public.contact.title')" />

    <div class="grid gap-6">
      <div class="grid gap-2">
        <h1 class="text-2xl font-semibold tracking-tight text-foreground sm:text-3xl">
          {{ t('public.contact.title') }}
        </h1>
        <p class="text-sm text-muted-foreground sm:text-base">
          {{ t('public.contact.subtitle') }}
        </p>
      </div>

      <div class="grid gap-6 lg:grid-cols-3">
        <Card class="lg:col-span-2">
          <CardContent class="pt-6">
            <form class="grid gap-4" novalidate @submit.prevent="submit">
              <Alert v-if="formError" variant="destructive" role="alert">
                <CircleAlert
                  class="mt-0.5 size-5 shrink-0 text-destructive"
                  aria-hidden="true"
                />
                <AlertDescription class="text-foreground/90">
                  {{ formError }}
                </AlertDescription>
              </Alert>

              <Alert
                v-else-if="submitAttempted && hasClientErrors"
                variant="destructive"
                role="alert"
              >
                <CircleAlert
                  class="mt-0.5 size-5 shrink-0 text-destructive"
                  aria-hidden="true"
                />
                <AlertDescription class="text-foreground/90">
                  {{ t('public.contact.validation.fixErrors') }}
                </AlertDescription>
              </Alert>

              <!-- Silent anti-spam honeypot -->
              <div class="sr-only" aria-hidden="true">
                <Label :for="honeypotId">{{ t('public.contact.honeypotLabel') }}</Label>
                <input
                  :id="honeypotId"
                  v-model="form.website"
                  :name="props.honeypotField"
                  type="text"
                  tabindex="-1"
                  autocomplete="off"
                  aria-hidden="true"
                />
              </div>

              <div class="grid gap-4 sm:grid-cols-2">
                <div class="grid gap-2">
                  <div class="flex items-center justify-between gap-2">
                    <Label for="contact-name">{{ t('public.contact.nameLabel') }}</Label>
                    <span
                      id="contact-name-counter"
                      class="text-xs tabular-nums text-muted-foreground"
                    >
                      {{
                        t('public.contact.charCounter', {
                          current: nameCount,
                          max: props.limits.nameMax,
                        })
                      }}
                    </span>
                  </div>
                  <Input
                    id="contact-name"
                    v-model="form.name"
                    type="text"
                    name="name"
                    autocomplete="name"
                    required
                    :maxlength="props.limits.nameMax"
                    :placeholder="t('public.contact.namePlaceholder')"
                    :aria-invalid="form.errors.name || nameError ? 'true' : undefined"
                    :aria-describedby="nameDescribedBy"
                    @blur="dirty.name = true"
                  />
                  <p
                    v-if="form.errors.name"
                    id="contact-name-server-error"
                    role="alert"
                    class="flex items-center gap-1.5 text-sm font-medium text-destructive"
                  >
                    <CircleAlert class="size-4 shrink-0" aria-hidden="true" />
                    <span>{{ form.errors.name }}</span>
                  </p>
                  <p
                    v-else-if="nameError"
                    id="contact-name-error"
                    role="alert"
                    class="flex items-center gap-1.5 text-sm font-medium text-destructive"
                  >
                    <CircleAlert class="size-4 shrink-0" aria-hidden="true" />
                    <span>{{ nameError }}</span>
                  </p>
                </div>

                <div class="grid gap-2">
                  <Label for="contact-email">{{ t('public.contact.emailLabel') }}</Label>
                  <Input
                    id="contact-email"
                    v-model="form.email"
                    type="email"
                    name="email"
                    inputmode="email"
                    autocomplete="email"
                    required
                    :maxlength="props.limits.emailMax"
                    :placeholder="t('public.contact.emailPlaceholder')"
                    :aria-invalid="form.errors.email || emailError ? 'true' : undefined"
                    :aria-describedby="emailDescribedBy"
                    @blur="dirty.email = true"
                  />
                  <p
                    v-if="form.errors.email"
                    id="contact-email-server-error"
                    role="alert"
                    class="flex items-center gap-1.5 text-sm font-medium text-destructive"
                  >
                    <CircleAlert class="size-4 shrink-0" aria-hidden="true" />
                    <span>{{ form.errors.email }}</span>
                  </p>
                  <p
                    v-else-if="emailError"
                    id="contact-email-error"
                    role="alert"
                    class="flex items-center gap-1.5 text-sm font-medium text-destructive"
                  >
                    <CircleAlert class="size-4 shrink-0" aria-hidden="true" />
                    <span>{{ emailError }}</span>
                  </p>
                </div>
              </div>

              <div class="grid gap-2">
                <div class="flex items-center justify-between gap-2">
                  <Label for="contact-subject">{{ t('public.contact.subjectLabel') }}</Label>
                  <span
                    id="contact-subject-counter"
                    class="text-xs tabular-nums text-muted-foreground"
                  >
                    {{
                      t('public.contact.charCounter', {
                        current: subjectCount,
                        max: props.limits.subjectMax,
                      })
                    }}
                  </span>
                </div>
                <Input
                  id="contact-subject"
                  v-model="form.subject"
                  type="text"
                  name="subject"
                  required
                  :maxlength="props.limits.subjectMax"
                  :placeholder="t('public.contact.subjectPlaceholder')"
                  :aria-invalid="form.errors.subject || subjectError ? 'true' : undefined"
                  :aria-describedby="subjectDescribedBy"
                  @blur="dirty.subject = true"
                />
                <p
                  v-if="form.errors.subject"
                  id="contact-subject-server-error"
                  role="alert"
                  class="flex items-center gap-1.5 text-sm font-medium text-destructive"
                >
                  <CircleAlert class="size-4 shrink-0" aria-hidden="true" />
                  <span>{{ form.errors.subject }}</span>
                </p>
                <p
                  v-else-if="subjectError"
                  id="contact-subject-error"
                  role="alert"
                  class="flex items-center gap-1.5 text-sm font-medium text-destructive"
                >
                  <CircleAlert class="size-4 shrink-0" aria-hidden="true" />
                  <span>{{ subjectError }}</span>
                </p>
              </div>

              <div class="grid gap-2">
                <div class="flex items-center justify-between gap-2">
                  <Label for="contact-message">{{ t('public.contact.messageLabel') }}</Label>
                  <span
                    id="contact-message-counter"
                    class="text-xs tabular-nums text-muted-foreground"
                  >
                    {{
                      t('public.contact.charCounter', {
                        current: messageCount,
                        max: props.limits.messageMax,
                      })
                    }}
                  </span>
                </div>
                <textarea
                  id="contact-message"
                  v-model="form.message"
                  name="message"
                  rows="6"
                  required
                  :maxlength="props.limits.messageMax"
                  :placeholder="t('public.contact.messagePlaceholder')"
                  :aria-invalid="form.errors.message || messageError ? 'true' : undefined"
                  :aria-describedby="messageDescribedBy"
                  class="flex min-h-32 w-full rounded-md border border-input bg-background px-3 py-2 text-base text-foreground shadow-sm transition-colors placeholder:text-muted-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background disabled:cursor-not-allowed disabled:opacity-50 aria-[invalid=true]:border-destructive md:text-sm"
                  @blur="dirty.message = true"
                />
                <p
                  v-if="form.errors.message"
                  id="contact-message-server-error"
                  role="alert"
                  class="flex items-center gap-1.5 text-sm font-medium text-destructive"
                >
                  <CircleAlert class="size-4 shrink-0" aria-hidden="true" />
                  <span>{{ form.errors.message }}</span>
                </p>
                <p
                  v-else-if="messageError"
                  id="contact-message-error"
                  role="alert"
                  class="flex items-center gap-1.5 text-sm font-medium text-destructive"
                >
                  <CircleAlert class="size-4 shrink-0" aria-hidden="true" />
                  <span>{{ messageError }}</span>
                </p>
                <p id="contact-message-hint" class="text-xs text-muted-foreground">
                  {{ t('public.contact.messageMinHint', { min: props.limits.messageMin }) }}
                </p>
              </div>

              <div class="flex flex-wrap justify-end gap-3 pt-2">
                <Button type="submit" :disabled="form.processing">
                  <Loader2
                    v-if="form.processing"
                    class="size-4 animate-spin"
                    aria-hidden="true"
                  />
                  <span>
                    {{
                      form.processing
                        ? t('public.contact.submitting')
                        : t('public.contact.submit')
                    }}
                  </span>
                </Button>
              </div>
            </form>
          </CardContent>
        </Card>

        <aside class="grid content-start gap-4">
          <Card>
            <CardHeader>
              <CardTitle class="text-base">
                {{ t('public.contact.directHeading') }}
              </CardTitle>
            </CardHeader>
            <CardContent class="grid gap-4 text-sm">
              <p class="leading-relaxed text-muted-foreground">
                {{ props.supportNotice }}
              </p>

              <div v-if="safeMailtoHref" class="grid gap-1">
                <span class="text-xs font-medium uppercase tracking-wide text-muted-foreground">
                  {{ t('public.contact.directLabel') }}
                </span>
                <a :href="safeMailtoHref" :class="infoLinkClass">
                  <Mail class="size-4 shrink-0" aria-hidden="true" />
                  <span class="break-all">{{ props.contactEmail }}</span>
                </a>
              </div>

              <Separator />

              <div class="grid gap-1">
                <Link href="/status" :class="infoLinkClass">
                  <Activity class="size-4 shrink-0" aria-hidden="true" />
                  <span>{{ t('public.contact.checkStatus') }}</span>
                </Link>
                <Link href="/" :class="infoLinkClass">
                  <ArrowLeft class="size-4 shrink-0" aria-hidden="true" />
                  <span>{{ t('public.contact.backHome') }}</span>
                </Link>
              </div>
            </CardContent>
          </Card>
        </aside>
      </div>
    </div>
  </PublicLayout>
</template>
