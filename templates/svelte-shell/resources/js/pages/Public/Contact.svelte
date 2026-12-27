<script lang="ts">
  import { useForm } from '@inertiajs/svelte';
  import {
    CircleAlert,
    CircleCheck,
    LoaderCircle,
    Mail,
    Send,
    ShieldCheck,
  } from '@lucide/svelte';
  import PublicLayout from '@/layouts/PublicLayout.svelte';
  import Alert from '@/components/ui/Alert.svelte';
  import AlertDescription from '@/components/ui/AlertDescription.svelte';
  import AlertTitle from '@/components/ui/AlertTitle.svelte';
  import Badge from '@/components/ui/Badge.svelte';
  import Button from '@/components/ui/Button.svelte';
  import Card from '@/components/ui/Card.svelte';
  import CardContent from '@/components/ui/CardContent.svelte';
  import CardDescription from '@/components/ui/CardDescription.svelte';
  import CardHeader from '@/components/ui/CardHeader.svelte';
  import CardTitle from '@/components/ui/CardTitle.svelte';
  import Input from '@/components/ui/Input.svelte';
  import { useI18n } from '@/lib/i18n.svelte';
  import { useShell } from '@/lib/shell.svelte';
  import { trackEvent } from '@/lib/telemetry';
  import { isValidEmail } from '@/lib/validation';
  import type { ContactPageProps } from '@/types/pages';

  let {
    appName,
    contactEmail,
    supportNotice,
    honeypotField,
    limits,
  }: ContactPageProps = $props();

  const i18n = useI18n();
  const shell = useShell();
  const t = i18n.t;

  const form = useForm({
    name: '',
    email: '',
    subject: '',
    message: '',
    website: '',
  });

  let dirty = $state({
    name: false,
    email: false,
    subject: false,
    message: false,
  });
  let submitAttempted = $state(false);
  let submitted = $state(false);

  const trapFieldName = $derived(honeypotField.trim() || 'website');

  const safeContactHref = $derived.by<string | null>(() => {
    const trimmed = contactEmail.trim();
    if (trimmed === '' || /[?#\s\u0000-\u001F\u007F]/.test(trimmed) || !isValidEmail(trimmed)) {
      return null;
    }
    return `mailto:${trimmed}`;
  });

  const nameCount = $derived(form.name.trim().length);
  const subjectCount = $derived(form.subject.trim().length);
  const messageCount = $derived(form.message.trim().length);

  const nameError = $derived.by<string | null>(() => {
    if (!dirty.name && !submitAttempted) {
      return null;
    }
    if (nameCount < 2 || nameCount > limits.nameMax) {
      return t('public.contact.validationNameLength', { max: limits.nameMax });
    }
    return null;
  });

  const emailError = $derived.by<string | null>(() => {
    if (!dirty.email && !submitAttempted) {
      return null;
    }
    const trimmed = form.email.trim();
    if (trimmed === '' || !isValidEmail(trimmed) || trimmed.length > limits.emailMax) {
      return t('public.contact.validationEmailInvalid');
    }
    return null;
  });

  const subjectError = $derived.by<string | null>(() => {
    if (!dirty.subject && !submitAttempted) {
      return null;
    }
    if (subjectCount < 3 || subjectCount > limits.subjectMax) {
      return t('public.contact.validationSubjectLength', { max: limits.subjectMax });
    }
    return null;
  });

  const messageError = $derived.by<string | null>(() => {
    if (!dirty.message && !submitAttempted) {
      return null;
    }
    if (messageCount < limits.messageMin || messageCount > limits.messageMax) {
      return t('public.contact.validationMessageLength', {
        min: limits.messageMin,
        max: limits.messageMax,
      });
    }
    return null;
  });

  const serverFormError = $derived(
    (form.errors as Record<string, string | undefined>).form ?? null,
  );

  const hasClientErrors = $derived(
    nameError !== null ||
      emailError !== null ||
      subjectError !== null ||
      messageError !== null,
  );

  const nameDescribedBy = $derived.by<string>(() => {
    if (form.errors.name) {
      return 'contact-name-server-error contact-name-count';
    }
    if (nameError) {
      return 'contact-name-error contact-name-count';
    }
    return 'contact-name-count';
  });

  const emailDescribedBy = $derived.by<string | undefined>(() => {
    if (form.errors.email) {
      return 'contact-email-server-error';
    }
    if (emailError) {
      return 'contact-email-error';
    }
    return undefined;
  });

  const subjectDescribedBy = $derived.by<string>(() => {
    if (form.errors.subject) {
      return 'contact-subject-server-error contact-subject-count';
    }
    if (subjectError) {
      return 'contact-subject-error contact-subject-count';
    }
    return 'contact-subject-count';
  });

  const messageDescribedBy = $derived.by<string>(() => {
    const ids: string[] = [];
    if (form.errors.message) {
      ids.push('contact-message-server-error');
    } else if (messageError) {
      ids.push('contact-message-error');
    }
    ids.push('contact-message-hint', 'contact-message-count');
    return ids.join(' ');
  });

  const textareaClass =
    'flex min-h-32 w-full resize-y rounded-md border border-input bg-background px-3 py-2 text-base text-foreground shadow-sm transition-colors placeholder:text-muted-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background disabled:cursor-not-allowed disabled:opacity-50 aria-[invalid=true]:border-destructive md:text-sm';

  const mailLinkClass =
    'inline-flex min-h-10 items-center gap-2 rounded-sm text-sm font-medium text-primary underline-offset-4 hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-card';

  function focusFirstInvalidField(): void {
    if (form.errors.name || nameError) {
      document.getElementById('contact-name')?.focus();
      return;
    }
    if (form.errors.email || emailError) {
      document.getElementById('contact-email')?.focus();
      return;
    }
    if (form.errors.subject || subjectError) {
      document.getElementById('contact-subject')?.focus();
      return;
    }
    if (form.errors.message || messageError) {
      document.getElementById('contact-message')?.focus();
    }
  }

  function clearFieldState(field: 'name' | 'email' | 'subject' | 'message'): void {
    submitted = false;
    form.clearErrors(field);
  }

  function submit(): void {
    submitAttempted = true;
    submitted = false;
    dirty.name = true;
    dirty.email = true;
    dirty.subject = true;
    dirty.message = true;

    if (hasClientErrors) {
      focusFirstInvalidField();
      return;
    }

    const trapName = honeypotField.trim();
    trackEvent('contact_form_submitted', { source: 'public_contact' });
    form
      .transform((data) => {
        if (trapName !== '' && trapName !== 'website') {
          return { ...data, [trapName]: data.website };
        }
        return data;
      })
      .post('/contact', {
        preserveScroll: true,
        onSuccess: () => {
          form.reset();
          dirty.name = false;
          dirty.email = false;
          dirty.subject = false;
          dirty.message = false;
          submitAttempted = false;
          submitted = true;
        },
        onError: () => {
          focusFirstInvalidField();
        },
      });
  }
</script>

<svelte:head>
  <title>{t('public.contact.title')} — {appName}</title>
</svelte:head>

<PublicLayout maxWidth="3xl">
  <div class="grid gap-6">
    <header class="grid gap-3">
      <div>
        <Badge variant="secondary" class="gap-1.5 px-2.5 py-1">
          <Mail class="size-3.5 shrink-0" aria-hidden="true" />
          <span>{t('public.contact.badge')}</span>
        </Badge>
      </div>
      <h1 class="text-3xl font-semibold tracking-tight text-foreground sm:text-4xl">
        {t('public.contact.title')}
      </h1>
      <p class="text-base leading-relaxed text-muted-foreground">
        {t('public.contact.subtitle')}
      </p>
      {#if supportNotice.trim() !== ''}
        <p class="text-sm leading-relaxed text-muted-foreground">
          {supportNotice}
        </p>
      {/if}
    </header>

    <Card>
      <CardHeader>
        <CardTitle as="h2" class="text-xl">
          {t('public.contact.formTitle')}
        </CardTitle>
        <CardDescription>
          {t('public.contact.formDescription')}
        </CardDescription>
      </CardHeader>

      <CardContent class="grid gap-5">
        {#if submitted && shell.flash?.level !== 'success'}
          <div role="status" aria-live="polite">
            <Alert variant="success">
              <CircleCheck class="mt-0.5 size-5 shrink-0 text-success" aria-hidden="true" />
              <div class="grid gap-1">
                <AlertTitle>{t('public.contact.successTitle')}</AlertTitle>
                <AlertDescription class="text-foreground/90">
                  {t('public.contact.successFallback')}
                </AlertDescription>
              </div>
            </Alert>
          </div>
        {/if}

        <form
          class="grid gap-4"
          novalidate
          onsubmit={(event) => {
            event.preventDefault();
            submit();
          }}
        >
          {#if serverFormError}
            <Alert variant="destructive" role="alert">
              <CircleAlert class="mt-0.5 size-5 shrink-0 text-destructive" aria-hidden="true" />
              <AlertDescription class="text-foreground/90">
                {serverFormError}
              </AlertDescription>
            </Alert>
          {:else if submitAttempted && hasClientErrors}
            <Alert variant="destructive" role="alert">
              <CircleAlert class="mt-0.5 size-5 shrink-0 text-destructive" aria-hidden="true" />
              <AlertDescription class="text-foreground/90">
                {t('public.contact.fixErrors')}
              </AlertDescription>
            </Alert>
          {/if}

          <div class="sr-only pointer-events-none" aria-hidden="true">
            <label for="contact-website">{t('public.contact.websiteTrapLabel')}</label>
            <input
              id="contact-website"
              type="text"
              name={trapFieldName}
              bind:value={form.website}
              tabindex={-1}
              autocomplete="off"
              aria-hidden="true"
            />
          </div>

          <div class="grid gap-4 sm:grid-cols-2">
            <div class="grid gap-2">
              <div class="flex items-baseline justify-between gap-2">
                <label for="contact-name" class="text-sm font-medium leading-none text-foreground">
                  {t('public.contact.nameLabel')}
                </label>
                <span
                  id="contact-name-count"
                  class="text-xs text-muted-foreground tabular-nums"
                >
                  {t('public.contact.charCount', { count: nameCount, max: limits.nameMax })}
                </span>
              </div>
              <Input
                id="contact-name"
                bind:value={form.name}
                type="text"
                name="name"
                autocomplete="name"
                placeholder={t('public.contact.namePlaceholder')}
                maxlength={limits.nameMax}
                required
                aria-invalid={form.errors.name || nameError ? 'true' : undefined}
                aria-describedby={nameDescribedBy}
                oninput={() => clearFieldState('name')}
                onblur={() => (dirty.name = true)}
              />
              {#if form.errors.name}
                <p
                  id="contact-name-server-error"
                  role="alert"
                  class="flex items-center gap-1.5 text-sm font-medium text-destructive"
                >
                  <CircleAlert class="size-4 shrink-0" aria-hidden="true" />
                  <span>{form.errors.name}</span>
                </p>
              {:else if nameError}
                <p
                  id="contact-name-error"
                  role="alert"
                  class="flex items-center gap-1.5 text-sm font-medium text-destructive"
                >
                  <CircleAlert class="size-4 shrink-0" aria-hidden="true" />
                  <span>{nameError}</span>
                </p>
              {/if}
            </div>

            <div class="grid gap-2">
              <label for="contact-email" class="text-sm font-medium leading-none text-foreground">
                {t('public.contact.emailLabel')}
              </label>
              <Input
                id="contact-email"
                bind:value={form.email}
                type="email"
                inputmode="email"
                name="email"
                autocomplete="email"
                placeholder={t('public.contact.emailPlaceholder')}
                maxlength={limits.emailMax}
                required
                aria-invalid={form.errors.email || emailError ? 'true' : undefined}
                aria-describedby={emailDescribedBy}
                oninput={() => clearFieldState('email')}
                onblur={() => (dirty.email = true)}
              />
              {#if form.errors.email}
                <p
                  id="contact-email-server-error"
                  role="alert"
                  class="flex items-center gap-1.5 text-sm font-medium text-destructive"
                >
                  <CircleAlert class="size-4 shrink-0" aria-hidden="true" />
                  <span>{form.errors.email}</span>
                </p>
              {:else if emailError}
                <p
                  id="contact-email-error"
                  role="alert"
                  class="flex items-center gap-1.5 text-sm font-medium text-destructive"
                >
                  <CircleAlert class="size-4 shrink-0" aria-hidden="true" />
                  <span>{emailError}</span>
                </p>
              {/if}
            </div>
          </div>

          <div class="grid gap-2">
            <div class="flex items-baseline justify-between gap-2">
              <label for="contact-subject" class="text-sm font-medium leading-none text-foreground">
                {t('public.contact.subjectLabel')}
              </label>
              <span
                id="contact-subject-count"
                class="text-xs text-muted-foreground tabular-nums"
              >
                {t('public.contact.charCount', { count: subjectCount, max: limits.subjectMax })}
              </span>
            </div>
            <Input
              id="contact-subject"
              bind:value={form.subject}
              type="text"
              name="subject"
              placeholder={t('public.contact.subjectPlaceholder')}
              maxlength={limits.subjectMax}
              required
              aria-invalid={form.errors.subject || subjectError ? 'true' : undefined}
              aria-describedby={subjectDescribedBy}
              oninput={() => clearFieldState('subject')}
              onblur={() => (dirty.subject = true)}
            />
            {#if form.errors.subject}
              <p
                id="contact-subject-server-error"
                role="alert"
                class="flex items-center gap-1.5 text-sm font-medium text-destructive"
              >
                <CircleAlert class="size-4 shrink-0" aria-hidden="true" />
                <span>{form.errors.subject}</span>
              </p>
            {:else if subjectError}
              <p
                id="contact-subject-error"
                role="alert"
                class="flex items-center gap-1.5 text-sm font-medium text-destructive"
              >
                <CircleAlert class="size-4 shrink-0" aria-hidden="true" />
                <span>{subjectError}</span>
              </p>
            {/if}
          </div>

          <div class="grid gap-2">
            <div class="flex items-baseline justify-between gap-2">
              <label for="contact-message" class="text-sm font-medium leading-none text-foreground">
                {t('public.contact.messageLabel')}
              </label>
              <span
                id="contact-message-count"
                class="text-xs text-muted-foreground tabular-nums"
              >
                {t('public.contact.charCount', { count: messageCount, max: limits.messageMax })}
              </span>
            </div>
            <textarea
              id="contact-message"
              bind:value={form.message}
              name="message"
              rows={6}
              placeholder={t('public.contact.messagePlaceholder')}
              maxlength={limits.messageMax}
              required
              class={textareaClass}
              aria-invalid={form.errors.message || messageError ? 'true' : undefined}
              aria-describedby={messageDescribedBy}
              oninput={() => clearFieldState('message')}
              onblur={() => (dirty.message = true)}
            ></textarea>
            <p id="contact-message-hint" class="text-xs text-muted-foreground">
              {t('public.contact.messageMinHint', { min: limits.messageMin })}
            </p>
            {#if form.errors.message}
              <p
                id="contact-message-server-error"
                role="alert"
                class="flex items-center gap-1.5 text-sm font-medium text-destructive"
              >
                <CircleAlert class="size-4 shrink-0" aria-hidden="true" />
                <span>{form.errors.message}</span>
              </p>
            {:else if messageError}
              <p
                id="contact-message-error"
                role="alert"
                class="flex items-center gap-1.5 text-sm font-medium text-destructive"
              >
                <CircleAlert class="size-4 shrink-0" aria-hidden="true" />
                <span>{messageError}</span>
              </p>
            {/if}
          </div>

          <p class="flex items-start gap-2 text-xs leading-relaxed text-muted-foreground">
            <ShieldCheck class="mt-0.5 size-4 shrink-0 text-muted-foreground" aria-hidden="true" />
            <span>{t('public.contact.privacyHint')}</span>
          </p>

          <div class="flex flex-wrap items-center justify-between gap-3 pt-1">
            <p class="text-xs text-muted-foreground">
              {t('public.contact.responseNotice')}
            </p>
            <Button type="submit" class="min-h-10 w-full sm:w-auto" disabled={form.processing}>
              {#if form.processing}
                <LoaderCircle class="size-4 animate-spin" aria-hidden="true" />
                <span>{t('public.contact.submitting')}</span>
              {:else}
                <Send class="size-4" aria-hidden="true" />
                <span>{t('public.contact.submit')}</span>
              {/if}
            </Button>
          </div>
        </form>
      </CardContent>
    </Card>

    <Card>
      <CardHeader>
        <CardTitle as="h2" class="text-base">
          {t('public.contact.directEmailTitle')}
        </CardTitle>
        <CardDescription>
          {t('public.contact.directEmailHint')}
        </CardDescription>
      </CardHeader>
      <CardContent>
        {#if safeContactHref}
          <a href={safeContactHref} class="{mailLinkClass} break-all">
            <Mail class="size-4 shrink-0" aria-hidden="true" />
            <span>{contactEmail}</span>
          </a>
        {:else}
          <p class="flex items-center gap-2 break-all text-sm font-medium text-foreground">
            <Mail class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" />
            <span>{contactEmail}</span>
          </p>
        {/if}
      </CardContent>
    </Card>
  </div>
</PublicLayout>
