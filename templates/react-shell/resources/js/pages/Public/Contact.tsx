import { useState, type FormEvent } from 'react';
import { Head, useForm } from '@inertiajs/react';
import { AlertCircle, CheckCircle2, Mail, Send } from 'lucide-react';
import {
  Alert,
  AlertDescription,
  AlertTitle,
  Button,
  Card,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
  Input,
  Label,
} from '@/components/ui';
import { useI18n } from '@/hooks/useI18n';
import { PublicLayout } from '@/layouts/PublicLayout';
import { trackEvent } from '@/lib/telemetry';
import { isValidEmail } from '@/lib/validation';
import type { ContactPageProps } from '@/types/pages';

const NAME_MIN_LEN = 2;
const SUBJECT_MIN_LEN = 3;
const CONTROL_OR_WHITESPACE_RE = /[\u0000-\u0020\u007f]/;

type ContactField = 'name' | 'email' | 'subject' | 'message';
type ContactFormErrors = Partial<Record<ContactField, string>>;

function charCount(value: string): number {
  return Array.from(value).length;
}

function getSafeMailtoHref(raw: string): string | null {
  const trimmed = raw.trim();
  if (trimmed === '' || CONTROL_OR_WHITESPACE_RE.test(trimmed) || !isValidEmail(trimmed)) {
    return null;
  }
  return `mailto:${trimmed}`;
}

export default function Contact(props: ContactPageProps) {
  const { t } = useI18n();
  const [submitted, setSubmitted] = useState(false);
  const [clientErrors, setClientErrors] = useState<ContactFormErrors>({});

  const honeypotName = props.honeypotField || 'website';
  const limits = props.limits;
  const safeContactHref = getSafeMailtoHref(props.contactEmail);

  const form = useForm({
    name: '',
    email: '',
    subject: '',
    message: '',
    website: '',
  });

  const formLevelError = (form.errors as Record<string, string | undefined>).form;

  function validateField(field: ContactField, rawValue: string): string | undefined {
    const trimmed = rawValue.trim();
    const len = charCount(trimmed);

    switch (field) {
      case 'name':
        if (len < NAME_MIN_LEN || len > limits.nameMax) {
          return t('public.contact.validation.nameRange', {
            min: NAME_MIN_LEN,
            max: limits.nameMax,
          });
        }
        return undefined;
      case 'email':
        if (trimmed === '' || trimmed.length > limits.emailMax || !isValidEmail(trimmed)) {
          return t('public.contact.validation.emailInvalid');
        }
        return undefined;
      case 'subject':
        if (len < SUBJECT_MIN_LEN || len > limits.subjectMax) {
          return t('public.contact.validation.subjectRange', {
            min: SUBJECT_MIN_LEN,
            max: limits.subjectMax,
          });
        }
        return undefined;
      case 'message':
        if (len < limits.messageMin || len > limits.messageMax) {
          return t('public.contact.validation.messageRange', {
            min: limits.messageMin,
            max: limits.messageMax,
          });
        }
        return undefined;
    }
  }

  function handleFieldChange(field: ContactField, value: string): void {
    form.setData(field, value);
    if (form.errors[field] !== undefined) {
      form.clearErrors(field);
    }
    if (clientErrors[field] !== undefined) {
      setClientErrors((prev) => ({ ...prev, [field]: undefined }));
    }
  }

  function handleFieldBlur(field: ContactField): void {
    const error = validateField(field, form.data[field]);
    setClientErrors((prev) => ({ ...prev, [field]: error }));
  }

  function handleSubmit(event: FormEvent<HTMLFormElement>): void {
    event.preventDefault();

    const nextErrors: ContactFormErrors = {
      name: validateField('name', form.data.name),
      email: validateField('email', form.data.email),
      subject: validateField('subject', form.data.subject),
      message: validateField('message', form.data.message),
    };

    const hasErrors = Object.values(nextErrors).some((message) => message !== undefined);
    setClientErrors(nextErrors);
    if (hasErrors) {
      return;
    }

    if (honeypotName !== 'website') {
      form.transform((data) => ({
        ...data,
        [honeypotName]: data.website,
      }));
    } else {
      form.transform((data) => data);
    }

    trackEvent('contact_form_submitted', { source: 'public_contact' });
    form.post('/contact', {
      preserveScroll: true,
      onSuccess: () => {
        form.reset();
        form.clearErrors();
        setClientErrors({});
        setSubmitted(true);
      },
    });
  }

  const nameError = form.errors.name ?? clientErrors.name;
  const emailError = form.errors.email ?? clientErrors.email;
  const subjectError = form.errors.subject ?? clientErrors.subject;
  const messageError = form.errors.message ?? clientErrors.message;

  const nameCount = form.data.name.length;
  const subjectCount = form.data.subject.length;
  const messageCount = form.data.message.length;

  return (
    <PublicLayout appName={props.appName} maxWidth="4xl">
      <Head title={t('public.contact.title')} />

      <div className="space-y-8">
        <header className="space-y-2">
          <h1 className="text-3xl font-semibold tracking-tight text-foreground sm:text-4xl">
            {t('public.contact.title')}
          </h1>
          <p className="max-w-2xl text-base text-muted-foreground">
            {t('public.contact.description', { app: props.appName })}
          </p>
        </header>

        <div className="grid gap-6 lg:grid-cols-[minmax(0,2fr)_minmax(0,1fr)]">
          <Card>
            {submitted ? (
              <CardContent className="space-y-5 p-6">
                <Alert variant="success" role="status">
                  <CheckCircle2 className="mt-0.5 size-5 shrink-0 text-success" aria-hidden="true" />
                  <div className="space-y-1">
                    <AlertTitle>{t('public.contact.successTitle')}</AlertTitle>
                    <AlertDescription>{t('public.contact.successBody')}</AlertDescription>
                  </div>
                </Alert>

                <Button variant="outline" onClick={() => setSubmitted(false)}>
                  {t('public.contact.sendAnother')}
                </Button>
              </CardContent>
            ) : (
              <>
                <CardHeader>
                  <CardTitle as="h2">{t('public.contact.formTitle')}</CardTitle>
                  <CardDescription>{t('public.contact.formDescription')}</CardDescription>
                </CardHeader>

                <CardContent>
                  <form className="space-y-5" onSubmit={handleSubmit} noValidate>
                    {formLevelError && (
                      <Alert variant="destructive" role="alert">
                        <AlertCircle
                          className="mt-0.5 size-4 shrink-0 text-destructive"
                          aria-hidden="true"
                        />
                        <AlertDescription className="text-foreground">
                          {formLevelError}
                        </AlertDescription>
                      </Alert>
                    )}

                    <div className="sr-only" aria-hidden="true">
                      <label htmlFor={`contact-hp-${honeypotName}`}>{honeypotName}</label>
                      <input
                        id={`contact-hp-${honeypotName}`}
                        name={honeypotName}
                        type="text"
                        tabIndex={-1}
                        autoComplete="off"
                        aria-hidden="true"
                        value={form.data.website}
                        onChange={(e) => form.setData('website', e.target.value)}
                      />
                    </div>

                    <div className="grid gap-5 sm:grid-cols-2">
                      <div className="space-y-1.5">
                        <div className="flex items-baseline justify-between gap-2">
                          <Label htmlFor="contact-name">{t('public.contact.nameLabel')}</Label>
                          <span className="text-xs tabular-nums text-muted-foreground">
                            {t('public.contact.charCount', {
                              count: nameCount,
                              max: limits.nameMax,
                            })}
                          </span>
                        </div>
                        <Input
                          id="contact-name"
                          name="name"
                          type="text"
                          autoComplete="name"
                          maxLength={limits.nameMax}
                          placeholder={t('public.contact.namePlaceholder')}
                          value={form.data.name}
                          onChange={(e) => handleFieldChange('name', e.target.value)}
                          onBlur={() => handleFieldBlur('name')}
                          aria-invalid={nameError ? true : undefined}
                          aria-describedby={nameError ? 'contact-name-error' : undefined}
                          required
                        />
                        {nameError && (
                          <p
                            id="contact-name-error"
                            role="alert"
                            className="text-xs text-destructive"
                          >
                            {nameError}
                          </p>
                        )}
                      </div>

                      <div className="space-y-1.5">
                        <Label htmlFor="contact-email">{t('public.contact.emailLabel')}</Label>
                        <Input
                          id="contact-email"
                          name="email"
                          type="email"
                          autoComplete="email"
                          maxLength={limits.emailMax}
                          placeholder={t('public.contact.emailPlaceholder')}
                          value={form.data.email}
                          onChange={(e) => handleFieldChange('email', e.target.value)}
                          onBlur={() => handleFieldBlur('email')}
                          aria-invalid={emailError ? true : undefined}
                          aria-describedby={emailError ? 'contact-email-error' : undefined}
                          required
                        />
                        {emailError && (
                          <p
                            id="contact-email-error"
                            role="alert"
                            className="text-xs text-destructive"
                          >
                            {emailError}
                          </p>
                        )}
                      </div>
                    </div>

                    <div className="space-y-1.5">
                      <div className="flex items-baseline justify-between gap-2">
                        <Label htmlFor="contact-subject">{t('public.contact.subjectLabel')}</Label>
                        <span className="text-xs tabular-nums text-muted-foreground">
                          {t('public.contact.charCount', {
                            count: subjectCount,
                            max: limits.subjectMax,
                          })}
                        </span>
                      </div>
                      <Input
                        id="contact-subject"
                        name="subject"
                        type="text"
                        maxLength={limits.subjectMax}
                        placeholder={t('public.contact.subjectPlaceholder')}
                        value={form.data.subject}
                        onChange={(e) => handleFieldChange('subject', e.target.value)}
                        onBlur={() => handleFieldBlur('subject')}
                        aria-invalid={subjectError ? true : undefined}
                        aria-describedby={subjectError ? 'contact-subject-error' : undefined}
                        required
                      />
                      {subjectError && (
                        <p
                          id="contact-subject-error"
                          role="alert"
                          className="text-xs text-destructive"
                        >
                          {subjectError}
                        </p>
                      )}
                    </div>

                    <div className="space-y-1.5">
                      <div className="flex items-baseline justify-between gap-2">
                        <Label htmlFor="contact-message">{t('public.contact.messageLabel')}</Label>
                        <span className="text-xs tabular-nums text-muted-foreground">
                          {t('public.contact.charCount', {
                            count: messageCount,
                            max: limits.messageMax,
                          })}
                        </span>
                      </div>
                      <textarea
                        id="contact-message"
                        name="message"
                        rows={6}
                        maxLength={limits.messageMax}
                        placeholder={t('public.contact.messagePlaceholder')}
                        value={form.data.message}
                        onChange={(e) => handleFieldChange('message', e.target.value)}
                        onBlur={() => handleFieldBlur('message')}
                        aria-invalid={messageError ? true : undefined}
                        aria-describedby={
                          messageError
                            ? 'contact-message-hint contact-message-error'
                            : 'contact-message-hint'
                        }
                        required
                        className="flex min-h-36 w-full resize-y rounded-md border border-input bg-background px-3 py-2 text-base text-foreground shadow-sm transition-colors placeholder:text-muted-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background disabled:cursor-not-allowed disabled:opacity-50 aria-[invalid=true]:border-destructive md:text-sm"
                      />
                      <p id="contact-message-hint" className="text-xs text-muted-foreground">
                        {t('public.contact.messageHint', {
                          min: limits.messageMin,
                          max: limits.messageMax,
                        })}
                      </p>
                      {messageError && (
                        <p
                          id="contact-message-error"
                          role="alert"
                          className="text-xs text-destructive"
                        >
                          {messageError}
                        </p>
                      )}
                    </div>

                    <div className="flex justify-end">
                      <Button type="submit" disabled={form.processing}>
                        <Send className="size-4" aria-hidden="true" />
                        <span>
                          {form.processing
                            ? t('public.contact.submitting')
                            : t('public.contact.submit')}
                        </span>
                      </Button>
                    </div>
                  </form>
                </CardContent>
              </>
            )}
          </Card>

          <Card className="h-fit">
            <CardHeader>
              <CardTitle as="h2" className="flex items-center gap-2">
                <Mail className="size-4 text-primary" aria-hidden="true" />
                <span>{t('public.contact.directTitle')}</span>
              </CardTitle>
              <CardDescription>{t('public.contact.directDescription')}</CardDescription>
            </CardHeader>
            <CardContent className="space-y-4">
              <p className="text-sm leading-relaxed text-muted-foreground">
                {props.supportNotice}
              </p>

              <div className="space-y-1 rounded-lg border border-border bg-muted/30 p-3.5">
                <p className="text-xs font-medium text-muted-foreground">
                  {t('public.contact.directEmailLabel')}
                </p>
                {safeContactHref ? (
                  <a
                    href={safeContactHref}
                    className="block break-all text-sm font-medium text-primary underline-offset-4 hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
                  >
                    {props.contactEmail}
                  </a>
                ) : (
                  <p className="break-all text-sm font-medium text-foreground">
                    {props.contactEmail}
                  </p>
                )}
              </div>
            </CardContent>
          </Card>
        </div>
      </div>
    </PublicLayout>
  );
}
