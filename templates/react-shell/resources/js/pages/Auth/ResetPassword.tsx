import { useEffect, useRef, useState } from 'react';
import { Link, useForm } from '@inertiajs/react';
import { Check, Circle, CircleAlert, CircleCheck, Loader2, Lock } from 'lucide-react';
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
  PasswordInput,
} from '@/components/ui';
import { useI18n } from '@/hooks/useI18n';
import AuthLayout from '@/layouts/AuthLayout';
import { evaluatePasswordStrength, isValidEmail } from '@/lib/validation';
import type { ResetPasswordPageProps } from '@/types/auth';

const inlineLinkClass =
  'inline-flex min-h-10 items-center rounded-sm text-sm font-medium text-primary underline-offset-4 hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background';

export default function ResetPassword({ token, email, canLogin, status }: ResetPasswordPageProps) {
  const { t } = useI18n();

  const form = useForm({
    token,
    email,
    password: '',
    password_confirmation: '',
  });

  const [dirty, setDirty] = useState({
    email: false,
    password: false,
    password_confirmation: false,
  });
  const [submitAttempted, setSubmitAttempted] = useState(false);
  const shouldFocusErrors = useRef(false);

  useEffect(() => {
    if (!shouldFocusErrors.current) {
      return;
    }
    shouldFocusErrors.current = false;
    if (form.errors.email) {
      document.getElementById('reset-password-email')?.focus();
      return;
    }
    if (form.errors.password) {
      document.getElementById('reset-password-password')?.focus();
      return;
    }
    if (form.errors.password_confirmation) {
      document.getElementById('reset-password-confirmation')?.focus();
    }
  }, [form.errors]);

  const emailValid = form.data.email.trim() !== '' && isValidEmail(form.data.email);
  const emailError: string | null = (() => {
    if (!dirty.email && !submitAttempted) {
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

  const passwordStrength = evaluatePasswordStrength(form.data.password);
  const showPasswordStrength = form.data.password.length > 0;
  const strengthSegmentClass = (() => {
    switch (passwordStrength.level) {
      case 'weak':
        return 'bg-destructive';
      case 'fair':
        return 'bg-warning';
      case 'good':
        return 'bg-info';
      case 'strong':
        return 'bg-success';
    }
  })();
  const strengthTextClass = (() => {
    switch (passwordStrength.level) {
      case 'weak':
        return 'text-destructive';
      case 'fair':
        return 'text-warning';
      case 'good':
        return 'text-info';
      case 'strong':
        return 'text-success';
    }
  })();
  const passwordRuleItems = [
    {
      key: 'minLength',
      met: passwordStrength.rules.minLength,
      label: t('validation.passwordRules.minLength'),
    },
    {
      key: 'uppercase',
      met: passwordStrength.rules.uppercase,
      label: t('validation.passwordRules.uppercase'),
    },
    {
      key: 'lowercase',
      met: passwordStrength.rules.lowercase,
      label: t('validation.passwordRules.lowercase'),
    },
    {
      key: 'numberOrSymbol',
      met: passwordStrength.rules.numberOrSymbol,
      label: t('validation.passwordRules.numberOrSymbol'),
    },
  ];
  const passwordError: string | null =
    (dirty.password || submitAttempted) && form.data.password.length === 0
      ? t('validation.passwordRequired')
      : null;

  const confirmMatchState: 'idle' | 'match' | 'mismatch' =
    form.data.password_confirmation.length === 0
      ? 'idle'
      : form.data.password_confirmation === form.data.password
        ? 'match'
        : 'mismatch';
  const confirmPasswordError: string | null = (() => {
    if (!dirty.password_confirmation && !submitAttempted) {
      return null;
    }
    if (form.data.password_confirmation.length === 0) {
      return t('validation.confirmPasswordRequired');
    }
    if (form.data.password_confirmation !== form.data.password) {
      return t('validation.passwordMismatch');
    }
    return null;
  })();

  const hasClientErrors =
    emailError !== null || passwordError !== null || confirmPasswordError !== null;

  const emailDescribedBy = (() => {
    if (form.errors.email) {
      return 'reset-password-email-server-error';
    }
    if (emailError) {
      return 'reset-password-email-error';
    }
    if (dirty.email && emailValid) {
      return 'reset-password-email-valid';
    }
    return 'reset-password-email-hint';
  })();
  const passwordDescribedBy = (() => {
    const ids: string[] = [];
    if (form.errors.password) {
      ids.push('reset-password-password-server-error');
    } else if (passwordError) {
      ids.push('reset-password-password-error');
    }
    if (showPasswordStrength) {
      ids.push('reset-password-password-strength');
    }
    return ids.length > 0 ? ids.join(' ') : undefined;
  })();
  const confirmDescribedBy = (() => {
    if (form.errors.password_confirmation) {
      return 'reset-password-confirmation-server-error';
    }
    if (confirmMatchState !== 'idle') {
      return 'reset-password-confirmation-match';
    }
    if (confirmPasswordError) {
      return 'reset-password-confirmation-error';
    }
    return undefined;
  })();

  function submit(): void {
    setSubmitAttempted(true);
    setDirty({
      email: true,
      password: true,
      password_confirmation: true,
    });
    if (form.data.email.trim() === '' || !isValidEmail(form.data.email)) {
      document.getElementById('reset-password-email')?.focus();
      return;
    }
    if (form.data.password.length === 0) {
      document.getElementById('reset-password-password')?.focus();
      return;
    }
    if (
      form.data.password_confirmation.length === 0 ||
      form.data.password_confirmation !== form.data.password
    ) {
      document.getElementById('reset-password-confirmation')?.focus();
      return;
    }
    form.post('/reset-password', {
      preserveScroll: true,
      onError: () => {
        shouldFocusErrors.current = true;
      },
    });
  }

  return (
    <AuthLayout>
      <Card>
        <CardHeader>
          <h1 className="text-xl font-semibold leading-none tracking-tight text-foreground">
            {t('auth.resetPasswordTitle')}
          </h1>
          <CardDescription>{t('auth.resetPasswordDescription')}</CardDescription>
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

          {form.errors.token ? (
            <Alert variant="destructive" role="alert">
              <CircleAlert
                className="mt-0.5 size-5 shrink-0 text-destructive"
                aria-hidden="true"
              />
              <div className="grid gap-1">
                <AlertTitle>{t('auth.resetLinkProblemTitle')}</AlertTitle>
                <AlertDescription className="text-foreground/90">
                  {form.errors.token}
                </AlertDescription>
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
            {submitAttempted && hasClientErrors ? (
              <Alert variant="destructive" role="alert">
                <CircleAlert className="mt-0.5 size-5 shrink-0 text-destructive" aria-hidden="true" />
                <AlertDescription className="text-foreground/90">
                  {t('validation.fixErrors')}
                </AlertDescription>
              </Alert>
            ) : null}

            <input type="hidden" name="token" value={form.data.token} readOnly />

            <div className="grid gap-2">
              <Label htmlFor="reset-password-email">{t('auth.email')}</Label>
              <Input
                id="reset-password-email"
                type="email"
                inputMode="email"
                autoComplete="email"
                name="email"
                required
                value={form.data.email}
                aria-invalid={form.errors.email || emailError ? 'true' : undefined}
                aria-describedby={emailDescribedBy}
                onBlur={() => {
                  setDirty((current) => ({ ...current, email: true }));
                }}
                onChange={(event) => {
                  form.setData('email', event.target.value);
                  if (form.errors.email) {
                    form.clearErrors('email');
                  }
                }}
              />
              {form.errors.email ? (
                <p
                  id="reset-password-email-server-error"
                  role="alert"
                  className="flex items-center gap-1.5 text-sm font-medium text-destructive"
                >
                  <CircleAlert className="size-4 shrink-0" aria-hidden="true" />
                  <span>{form.errors.email}</span>
                </p>
              ) : emailError ? (
                <p
                  id="reset-password-email-error"
                  role="alert"
                  className="flex items-center gap-1.5 text-sm font-medium text-destructive"
                >
                  <CircleAlert className="size-4 shrink-0" aria-hidden="true" />
                  <span>{emailError}</span>
                </p>
              ) : dirty.email && emailValid ? (
                <p
                  id="reset-password-email-valid"
                  aria-live="polite"
                  className="flex items-center gap-1.5 text-sm font-medium text-success"
                >
                  <CircleCheck className="size-4 shrink-0" aria-hidden="true" />
                  <span>{t('validation.emailValid')}</span>
                </p>
              ) : (
                <p id="reset-password-email-hint" className="text-xs text-muted-foreground">
                  {t('validation.emailFormatHint')}
                </p>
              )}
            </div>

            <div className="grid gap-2">
              <Label htmlFor="reset-password-password">{t('auth.newPassword')}</Label>
              <PasswordInput
                id="reset-password-password"
                autoComplete="new-password"
                name="password"
                required
                value={form.data.password}
                aria-invalid={form.errors.password || passwordError ? 'true' : undefined}
                aria-describedby={passwordDescribedBy}
                onBlur={() => {
                  setDirty((current) => ({ ...current, password: true }));
                }}
                onChange={(event) => {
                  form.setData('password', event.target.value);
                  if (form.errors.password) {
                    form.clearErrors('password');
                  }
                }}
              />
              {form.errors.password ? (
                <p
                  id="reset-password-password-server-error"
                  role="alert"
                  className="flex items-center gap-1.5 text-sm font-medium text-destructive"
                >
                  <CircleAlert className="size-4 shrink-0" aria-hidden="true" />
                  <span>{form.errors.password}</span>
                </p>
              ) : passwordError ? (
                <p
                  id="reset-password-password-error"
                  role="alert"
                  className="flex items-center gap-1.5 text-sm font-medium text-destructive"
                >
                  <CircleAlert className="size-4 shrink-0" aria-hidden="true" />
                  <span>{passwordError}</span>
                </p>
              ) : null}
              {showPasswordStrength ? (
                <div id="reset-password-password-strength" className="grid gap-2 pt-1">
                  <div className="flex items-center justify-between gap-2 text-xs">
                    <span className="text-muted-foreground">
                      {t('validation.passwordStrength.label')}
                    </span>
                    <span aria-live="polite" className={`font-medium ${strengthTextClass}`}>
                      {t(`validation.passwordStrength.${passwordStrength.level}`)}
                    </span>
                  </div>
                  <div className="grid grid-cols-4 gap-1.5" aria-hidden="true">
                    {[1, 2, 3, 4].map((segment) => (
                      <span
                        key={segment}
                        className={`h-1.5 rounded-full transition-colors ${
                          segment <= passwordStrength.score ? strengthSegmentClass : 'bg-muted'
                        }`}
                      />
                    ))}
                  </div>
                  <ul className="grid gap-1 text-xs sm:grid-cols-2">
                    {passwordRuleItems.map((rule) => (
                      <li
                        key={rule.key}
                        className={`flex items-center gap-1.5 ${
                          rule.met ? 'text-foreground' : 'text-muted-foreground'
                        }`}
                      >
                        {rule.met ? (
                          <Check className="size-3.5 shrink-0 text-success" aria-hidden="true" />
                        ) : (
                          <Circle
                            className="size-3.5 shrink-0 text-muted-foreground"
                            aria-hidden="true"
                          />
                        )}
                        <span>{rule.label}</span>
                      </li>
                    ))}
                  </ul>
                </div>
              ) : null}
            </div>

            <div className="grid gap-2">
              <Label htmlFor="reset-password-confirmation">{t('auth.confirmPassword')}</Label>
              <PasswordInput
                id="reset-password-confirmation"
                autoComplete="new-password"
                name="password_confirmation"
                required
                value={form.data.password_confirmation}
                aria-invalid={
                  form.errors.password_confirmation ||
                  confirmMatchState === 'mismatch' ||
                  confirmPasswordError
                    ? 'true'
                    : undefined
                }
                aria-describedby={confirmDescribedBy}
                onBlur={() => {
                  setDirty((current) => ({ ...current, password_confirmation: true }));
                }}
                onChange={(event) => {
                  form.setData('password_confirmation', event.target.value);
                  if (form.errors.password_confirmation) {
                    form.clearErrors('password_confirmation');
                  }
                }}
              />
              {form.errors.password_confirmation ? (
                <p
                  id="reset-password-confirmation-server-error"
                  role="alert"
                  className="flex items-center gap-1.5 text-sm font-medium text-destructive"
                >
                  <CircleAlert className="size-4 shrink-0" aria-hidden="true" />
                  <span>{form.errors.password_confirmation}</span>
                </p>
              ) : confirmMatchState !== 'idle' ? (
                <p
                  id="reset-password-confirmation-match"
                  aria-live="polite"
                  className={`flex items-center gap-1.5 text-sm font-medium ${
                    confirmMatchState === 'match' ? 'text-success' : 'text-destructive'
                  }`}
                >
                  {confirmMatchState === 'match' ? (
                    <CircleCheck className="size-4 shrink-0" aria-hidden="true" />
                  ) : (
                    <CircleAlert className="size-4 shrink-0" aria-hidden="true" />
                  )}
                  <span>
                    {confirmMatchState === 'match'
                      ? t('validation.passwordMatch')
                      : t('validation.passwordMismatch')}
                  </span>
                </p>
              ) : confirmPasswordError ? (
                <p
                  id="reset-password-confirmation-error"
                  role="alert"
                  className="flex items-center gap-1.5 text-sm font-medium text-destructive"
                >
                  <CircleAlert className="size-4 shrink-0" aria-hidden="true" />
                  <span>{confirmPasswordError}</span>
                </p>
              ) : null}
            </div>

            <Button type="submit" className="w-full" disabled={form.processing}>
              {form.processing ? (
                <Loader2 className="size-4 animate-spin" aria-hidden="true" />
              ) : (
                <Lock className="size-4" aria-hidden="true" />
              )}
              {t('auth.resetPassword')}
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
