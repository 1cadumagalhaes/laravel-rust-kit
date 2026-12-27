import { useEffect, useRef, useState } from 'react';
import { Link, useForm } from '@inertiajs/react';
import { Check, Circle, CircleAlert, CircleCheck, Info, Loader2 } from 'lucide-react';
import {
  SocialProviderIcon,
  canonicalProviderLabel,
} from '@/components/auth/SocialProviderIcon';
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
  Separator,
} from '@/components/ui';
import { useI18n } from '@/hooks/useI18n';
import { useShell } from '@/hooks/useShell';
import AuthLayout from '@/layouts/AuthLayout';
import { trackEvent } from '@/lib/telemetry';
import { evaluatePasswordStrength, isValidEmail } from '@/lib/validation';
import type { RegisterPageProps } from '@/types/auth';

const providerLinkClass =
  'inline-flex min-h-10 w-full items-center justify-center gap-2 whitespace-nowrap rounded-md border border-input bg-background px-4 py-2 text-sm font-medium text-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background';

const inlineLinkClass =
  'inline-flex min-h-10 items-center rounded-sm text-sm font-medium text-primary underline-offset-4 hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background';

function socialRedirectHref(providerId: string): string {
  return `/auth/social/${encodeURIComponent(providerId)}/redirect`;
}

export default function Register({
  emailVerificationRequired,
  socialProviders,
  status,
}: RegisterPageProps) {
  const { t } = useI18n();
  const { shell } = useShell();

  const form = useForm({
    name: '',
    email: '',
    password: '',
    password_confirmation: '',
  });

  const [dirty, setDirty] = useState({
    name: false,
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
    if (form.errors.name) {
      document.getElementById('register-name')?.focus();
      return;
    }
    if (form.errors.email) {
      document.getElementById('register-email')?.focus();
      return;
    }
    if (form.errors.password) {
      document.getElementById('register-password')?.focus();
      return;
    }
    if (form.errors.password_confirmation) {
      document.getElementById('register-password-confirmation')?.focus();
    }
  }, [form.errors]);

  const accountModeNote = t(`auth.accountModeNote.${shell.accountMode}`);

  const nameError: string | null =
    (dirty.name || submitAttempted) && form.data.name.trim() === ''
      ? t('validation.nameRequired')
      : null;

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
    nameError !== null ||
    emailError !== null ||
    passwordError !== null ||
    confirmPasswordError !== null;

  const nameDescribedBy = (() => {
    if (form.errors.name) {
      return 'register-name-server-error';
    }
    if (nameError) {
      return 'register-name-error';
    }
    return undefined;
  })();
  const emailDescribedBy = (() => {
    if (form.errors.email) {
      return 'register-email-server-error';
    }
    if (emailError) {
      return 'register-email-error';
    }
    if (dirty.email && emailValid) {
      return 'register-email-valid';
    }
    return 'register-email-hint';
  })();
  const passwordDescribedBy = (() => {
    const ids: string[] = [];
    if (form.errors.password) {
      ids.push('register-password-server-error');
    } else if (passwordError) {
      ids.push('register-password-error');
    }
    if (showPasswordStrength) {
      ids.push('register-password-strength');
    }
    return ids.length > 0 ? ids.join(' ') : undefined;
  })();
  const confirmDescribedBy = (() => {
    if (form.errors.password_confirmation) {
      return 'register-password-confirmation-server-error';
    }
    if (confirmMatchState !== 'idle') {
      return 'register-password-confirmation-match';
    }
    if (confirmPasswordError) {
      return 'register-password-confirmation-error';
    }
    return undefined;
  })();

  function submit(): void {
    setSubmitAttempted(true);
    setDirty({
      name: true,
      email: true,
      password: true,
      password_confirmation: true,
    });
    if (form.data.name.trim() === '') {
      document.getElementById('register-name')?.focus();
      return;
    }
    if (form.data.email.trim() === '' || !isValidEmail(form.data.email)) {
      document.getElementById('register-email')?.focus();
      return;
    }
    if (form.data.password.length === 0) {
      document.getElementById('register-password')?.focus();
      return;
    }
    if (
      form.data.password_confirmation.length === 0 ||
      form.data.password_confirmation !== form.data.password
    ) {
      document.getElementById('register-password-confirmation')?.focus();
      return;
    }
    trackEvent('auth_signup_submitted', { method: 'password' });
    form.post('/register', {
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
            {t('auth.registerTitle')}
          </h1>
          <CardDescription>{t('auth.registerDescription')}</CardDescription>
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

          <p className="flex items-start gap-2 text-sm text-muted-foreground">
            <Info className="mt-0.5 size-4 shrink-0 text-info" aria-hidden="true" />
            <span>{accountModeNote}</span>
          </p>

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

            <div className="grid gap-2">
              <Label htmlFor="register-name">{t('auth.name')}</Label>
              <Input
                id="register-name"
                type="text"
                autoComplete="name"
                name="name"
                required
                value={form.data.name}
                aria-invalid={form.errors.name || nameError ? 'true' : undefined}
                aria-describedby={nameDescribedBy}
                onBlur={() => {
                  setDirty((current) => ({ ...current, name: true }));
                }}
                onChange={(event) => {
                  form.setData('name', event.target.value);
                  if (form.errors.name) {
                    form.clearErrors('name');
                  }
                }}
              />
              {form.errors.name ? (
                <p
                  id="register-name-server-error"
                  role="alert"
                  className="flex items-center gap-1.5 text-sm font-medium text-destructive"
                >
                  <CircleAlert className="size-4 shrink-0" aria-hidden="true" />
                  <span>{form.errors.name}</span>
                </p>
              ) : nameError ? (
                <p
                  id="register-name-error"
                  role="alert"
                  className="flex items-center gap-1.5 text-sm font-medium text-destructive"
                >
                  <CircleAlert className="size-4 shrink-0" aria-hidden="true" />
                  <span>{nameError}</span>
                </p>
              ) : null}
            </div>

            <div className="grid gap-2">
              <Label htmlFor="register-email">{t('auth.email')}</Label>
              <Input
                id="register-email"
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
                  id="register-email-server-error"
                  role="alert"
                  className="flex items-center gap-1.5 text-sm font-medium text-destructive"
                >
                  <CircleAlert className="size-4 shrink-0" aria-hidden="true" />
                  <span>{form.errors.email}</span>
                </p>
              ) : emailError ? (
                <p
                  id="register-email-error"
                  role="alert"
                  className="flex items-center gap-1.5 text-sm font-medium text-destructive"
                >
                  <CircleAlert className="size-4 shrink-0" aria-hidden="true" />
                  <span>{emailError}</span>
                </p>
              ) : dirty.email && emailValid ? (
                <p
                  id="register-email-valid"
                  aria-live="polite"
                  className="flex items-center gap-1.5 text-sm font-medium text-success"
                >
                  <CircleCheck className="size-4 shrink-0" aria-hidden="true" />
                  <span>{t('validation.emailValid')}</span>
                </p>
              ) : (
                <p id="register-email-hint" className="text-xs text-muted-foreground">
                  {t('validation.emailFormatHint')}
                </p>
              )}
            </div>

            <div className="grid gap-2">
              <Label htmlFor="register-password">{t('auth.password')}</Label>
              <PasswordInput
                id="register-password"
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
                  id="register-password-server-error"
                  role="alert"
                  className="flex items-center gap-1.5 text-sm font-medium text-destructive"
                >
                  <CircleAlert className="size-4 shrink-0" aria-hidden="true" />
                  <span>{form.errors.password}</span>
                </p>
              ) : passwordError ? (
                <p
                  id="register-password-error"
                  role="alert"
                  className="flex items-center gap-1.5 text-sm font-medium text-destructive"
                >
                  <CircleAlert className="size-4 shrink-0" aria-hidden="true" />
                  <span>{passwordError}</span>
                </p>
              ) : null}
              {showPasswordStrength ? (
                <div id="register-password-strength" className="grid gap-2 pt-1">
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
              <Label htmlFor="register-password-confirmation">{t('auth.confirmPassword')}</Label>
              <PasswordInput
                id="register-password-confirmation"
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
                  id="register-password-confirmation-server-error"
                  role="alert"
                  className="flex items-center gap-1.5 text-sm font-medium text-destructive"
                >
                  <CircleAlert className="size-4 shrink-0" aria-hidden="true" />
                  <span>{form.errors.password_confirmation}</span>
                </p>
              ) : confirmMatchState !== 'idle' ? (
                <p
                  id="register-password-confirmation-match"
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
                  id="register-password-confirmation-error"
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
              ) : null}
              {t('auth.register')}
            </Button>
          </form>

          {socialProviders.length > 0 ? (
            <>
              <div className="flex items-center gap-3">
                <Separator className="flex-1" />
                <span className="text-xs font-medium uppercase tracking-wide text-muted-foreground">
                  {t('auth.orContinueWith')}
                </span>
                <Separator className="flex-1" />
              </div>

              <div className="grid gap-2">
                {socialProviders.map((provider) => (
                  <a
                    key={provider.id}
                    href={socialRedirectHref(provider.id)}
                    className={providerLinkClass}
                  >
                    <SocialProviderIcon providerId={provider.id} />
                    <span>
                      {t('auth.continueWith', {
                        provider: canonicalProviderLabel(provider.id, provider.label),
                      })}
                    </span>
                  </a>
                ))}
              </div>
            </>
          ) : null}

          {emailVerificationRequired ? (
            <p className="flex items-start gap-2 text-sm text-muted-foreground">
              <Info className="mt-0.5 size-4 shrink-0 text-info" aria-hidden="true" />
              <span>{t('auth.emailVerificationRequiredNote')}</span>
            </p>
          ) : null}
        </CardContent>

        <CardFooter className="flex-wrap justify-center gap-1 text-sm">
          <span className="text-muted-foreground">{t('auth.haveAccount')}</span>
          <Link href="/login" className={inlineLinkClass}>
            {t('auth.signIn')}
          </Link>
        </CardFooter>
      </Card>
    </AuthLayout>
  );
}
