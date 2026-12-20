import { useEffect, useRef, useState } from 'react';
import { Link, useForm } from '@inertiajs/react';
import { CircleAlert, CircleCheck, Loader2, Mail } from 'lucide-react';
import {
  Alert,
  AlertDescription,
  AlertTitle,
  Button,
  Card,
  CardContent,
  CardDescription,
  CardFooter,
  CardHeader,
  Input,
  Label,
} from '@/components/ui';
import { useI18n } from '@/hooks/useI18n';
import AuthLayout from '@/layouts/AuthLayout';
import { isValidEmail } from '@/lib/validation';
import type { ForgotPasswordPageProps } from '@/types/auth';

const inlineLinkClass =
  'inline-flex min-h-10 items-center rounded-sm text-sm font-medium text-primary underline-offset-4 hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background';

export default function ForgotPassword({ canLogin, status }: ForgotPasswordPageProps) {
  const { t } = useI18n();

  const form = useForm({ email: '' });
  const [emailDirty, setEmailDirty] = useState(false);
  const [submitAttempted, setSubmitAttempted] = useState(false);
  const shouldFocusError = useRef(false);

  useEffect(() => {
    if (!shouldFocusError.current) {
      return;
    }
    shouldFocusError.current = false;
    if (form.errors.email) {
      document.getElementById('forgot-password-email')?.focus();
    }
  }, [form.errors]);

  const emailValid = form.data.email.trim() !== '' && isValidEmail(form.data.email);
  const emailError: string | null = (() => {
    if (!emailDirty && !submitAttempted) {
      return null;
    }
    if (form.data.email.trim() === '') {
      return t('validation.emailRequired');
    }
    if (!isValidEmail(form.data.email)) {
      return t('validation.emailInvalid');
    }
    return null;
  })();

  const emailDescribedBy = (() => {
    if (form.errors.email) {
      return 'forgot-password-email-server-error';
    }
    if (emailError) {
      return 'forgot-password-email-error';
    }
    if (emailDirty && emailValid) {
      return 'forgot-password-email-valid';
    }
    return 'forgot-password-email-hint';
  })();

  function submit(): void {
    setSubmitAttempted(true);
    setEmailDirty(true);
    if (form.data.email.trim() === '' || !isValidEmail(form.data.email)) {
      document.getElementById('forgot-password-email')?.focus();
      return;
    }
    form.post('/forgot-password', {
      preserveScroll: true,
      onError: () => {
        shouldFocusError.current = true;
      },
    });
  }

  return (
    <AuthLayout>
      <Card>
        <CardHeader>
          <h1 className="text-xl font-semibold leading-none tracking-tight text-foreground">
            {t('auth.forgotPasswordTitle')}
          </h1>
          <CardDescription>{t('auth.forgotPasswordDescription')}</CardDescription>
        </CardHeader>

        <CardContent className="grid gap-4">
          {status ? (
            <Alert variant="success" role="status" aria-live="polite">
              <CircleCheck className="mt-0.5 size-5 shrink-0 text-success" aria-hidden="true" />
              <div className="grid gap-1">
                <AlertTitle>{t('auth.status')}</AlertTitle>
                <AlertDescription className="text-foreground/90">{status}</AlertDescription>
              </div>
            </Alert>
          ) : null}

          <form
            className="grid gap-4"
            noValidate
            onSubmit={(event) => {
              event.preventDefault();
              submit();
            }}
          >
            {submitAttempted && emailError ? (
              <Alert variant="destructive" role="alert">
                <CircleAlert className="mt-0.5 size-5 shrink-0 text-destructive" aria-hidden="true" />
                <AlertDescription className="text-foreground/90">
                  {t('validation.fixErrors')}
                </AlertDescription>
              </Alert>
            ) : null}

            <div className="grid gap-2">
              <Label htmlFor="forgot-password-email">{t('auth.email')}</Label>
              <Input
                id="forgot-password-email"
                type="email"
                inputMode="email"
                autoComplete="email"
                name="email"
                required
                value={form.data.email}
                aria-invalid={form.errors.email || emailError ? 'true' : undefined}
                aria-describedby={emailDescribedBy}
                onBlur={() => setEmailDirty(true)}
                onChange={(event) => {
                  form.setData('email', event.target.value);
                  if (form.errors.email) {
                    form.clearErrors('email');
                  }
                }}
              />
              {form.errors.email ? (
                <p
                  id="forgot-password-email-server-error"
                  role="alert"
                  className="flex items-center gap-1.5 text-sm font-medium text-destructive"
                >
                  <CircleAlert className="size-4 shrink-0" aria-hidden="true" />
                  <span>{form.errors.email}</span>
                </p>
              ) : emailError ? (
                <p
                  id="forgot-password-email-error"
                  role="alert"
                  className="flex items-center gap-1.5 text-sm font-medium text-destructive"
                >
                  <CircleAlert className="size-4 shrink-0" aria-hidden="true" />
                  <span>{emailError}</span>
                </p>
              ) : emailDirty && emailValid ? (
                <p
                  id="forgot-password-email-valid"
                  aria-live="polite"
                  className="flex items-center gap-1.5 text-sm font-medium text-success"
                >
                  <CircleCheck className="size-4 shrink-0" aria-hidden="true" />
                  <span>{t('validation.emailValid')}</span>
                </p>
              ) : (
                <p id="forgot-password-email-hint" className="text-xs text-muted-foreground">
                  {t('validation.emailFormatHint')}
                </p>
              )}
            </div>

            <Button type="submit" className="w-full" disabled={form.processing}>
              {form.processing ? (
                <Loader2 className="size-4 animate-spin" aria-hidden="true" />
              ) : (
                <Mail className="size-4" aria-hidden="true" />
              )}
              {t('auth.emailPasswordResetLink')}
            </Button>
          </form>
        </CardContent>

        {canLogin ? (
          <CardFooter className="justify-center">
            <Link href="/login" className={inlineLinkClass}>
              {t('auth.backToSignIn')}
            </Link>
          </CardFooter>
        ) : null}
      </Card>
    </AuthLayout>
  );
}
