import { useEffect, useRef, useState } from 'react';
import { Link, useForm } from '@inertiajs/react';
import { CircleAlert, CircleCheck, KeyRound, Loader2, Mail } from 'lucide-react';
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
import { isValidEmail } from '@/lib/validation';
import {
  csrfHeaders,
  extractErrorMessage,
  isWebAuthnSupported,
  serializeAssertionCredential,
  toRequestOptions,
} from '@/lib/webauthn';
import type { LoginPageProps } from '@/types/auth';

const providerLinkClass =
  'inline-flex min-h-10 w-full items-center justify-center gap-2 whitespace-nowrap rounded-md border border-input bg-background px-4 py-2 text-sm font-medium text-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background';

const inlineLinkClass =
  'inline-flex min-h-10 items-center rounded-sm text-sm font-medium text-primary underline-offset-4 hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background';

function socialRedirectHref(providerId: string): string {
  return `/auth/social/${encodeURIComponent(providerId)}/redirect`;
}

const CONTROL_CHAR_RE = /[\u0000-\u001f\u007f]/;

function safeRedirectTarget(raw: string): string | null {
  const trimmed = raw.trim();
  if (trimmed === '' || trimmed.includes('\\') || CONTROL_CHAR_RE.test(trimmed)) {
    return null;
  }
  if (trimmed.startsWith('/')) {
    if (trimmed.startsWith('//')) {
      return null;
    }
    if (typeof window !== 'undefined') {
      try {
        if (new URL(trimmed, window.location.origin).origin !== window.location.origin) {
          return null;
        }
      } catch {
        return null;
      }
    }
    return trimmed;
  }
  try {
    const parsed = new URL(trimmed);
    if (parsed.protocol !== 'http:' && parsed.protocol !== 'https:') {
      return null;
    }
    if (
      typeof window === 'undefined' ||
      parsed.origin !== window.location.origin
    ) {
      return null;
    }
    return trimmed;
  } catch {
    return null;
  }
}

function readRedirect(payload: unknown): string {
  if (
    typeof payload === 'object' &&
    payload !== null &&
    typeof (payload as Record<string, unknown>).redirect === 'string'
  ) {
    const target = safeRedirectTarget((payload as Record<string, unknown>).redirect as string);
    if (target !== null) {
      return target;
    }
  }
  return '/dashboard';
}

export default function Login({
  canRegister,
  canResetPassword,
  canMagicLink,
  canPasskey,
  socialProviders,
  status,
}: LoginPageProps) {
  const { t } = useI18n();
  const { registrationEnabled } = useShell();

  const form = useForm({
    email: '',
    password: '',
    remember: false,
  });
  const magicForm = useForm({ email: '' });

  const [dirty, setDirty] = useState({
    email: false,
    password: false,
    magicEmail: false,
  });
  const [submitAttempted, setSubmitAttempted] = useState(false);
  const [magicSubmitAttempted, setMagicSubmitAttempted] = useState(false);
  const shouldFocusLoginErrors = useRef(false);
  const shouldFocusMagicError = useRef(false);

  const [passkeyProcessing, setPasskeyProcessing] = useState(false);
  const [passkeyError, setPasskeyError] = useState<string | null>(null);
  const [showMagicLink, setShowMagicLink] = useState(false);
  const [magicLinkSent, setMagicLinkSent] = useState(false);

  useEffect(() => {
    if (!shouldFocusLoginErrors.current) {
      return;
    }
    shouldFocusLoginErrors.current = false;
    if (form.errors.email) {
      document.getElementById('login-email')?.focus();
      return;
    }
    if (form.errors.password) {
      document.getElementById('login-password')?.focus();
    }
  }, [form.errors]);

  useEffect(() => {
    if (!shouldFocusMagicError.current) {
      return;
    }
    shouldFocusMagicError.current = false;
    if (magicForm.errors.email) {
      document.getElementById('magic-link-email')?.focus();
    }
  }, [magicForm.errors]);

  const hasAlternatives = socialProviders.length > 0 || canPasskey || canMagicLink;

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

  const passwordError: string | null = (() => {
    if (!dirty.password && !submitAttempted) {
      return null;
    }
    if (form.data.password.length === 0) {
      return t('validation.passwordRequired');
    }
    return null;
  })();

  const magicEmailValid =
    magicForm.data.email.trim() !== '' && isValidEmail(magicForm.data.email);
  const magicEmailError: string | null = (() => {
    if (!dirty.magicEmail && !magicSubmitAttempted) {
      return null;
    }
    if (magicForm.data.email.trim() === '') {
      return t('validation.emailRequired');
    }
    if (!isValidEmail(magicForm.data.email)) {
      return t('validation.emailInvalid');
    }
    return null;
  })();

  const hasClientErrors = emailError !== null || passwordError !== null;

  const emailDescribedBy = (() => {
    if (form.errors.email) {
      return 'login-email-server-error';
    }
    if (emailError) {
      return 'login-email-error';
    }
    if (dirty.email && emailValid) {
      return 'login-email-valid';
    }
    return 'login-email-hint';
  })();

  const passwordDescribedBy = (() => {
    if (form.errors.password) {
      return 'login-password-server-error';
    }
    if (passwordError) {
      return 'login-password-error';
    }
    return undefined;
  })();

  const magicEmailDescribedBy = (() => {
    if (magicForm.errors.email) {
      return 'magic-link-email-server-error';
    }
    if (magicEmailError) {
      return 'magic-link-email-error';
    }
    if (dirty.magicEmail && magicEmailValid) {
      return 'magic-link-email-valid';
    }
    return 'magic-link-email-hint';
  })();

  function submit(): void {
    setSubmitAttempted(true);
    setDirty((current) => ({ ...current, email: true, password: true }));
    const nextEmailInvalid = form.data.email.trim() === '' || !isValidEmail(form.data.email);
    const nextPasswordInvalid = form.data.password.length === 0;
    if (nextEmailInvalid) {
      document.getElementById('login-email')?.focus();
      return;
    }
    if (nextPasswordInvalid) {
      document.getElementById('login-password')?.focus();
      return;
    }
    trackEvent('auth_login_submitted', { method: 'password' });
    form.post('/login', {
      preserveScroll: true,
      onError: () => {
        shouldFocusLoginErrors.current = true;
      },
    });
  }

  async function signInWithPasskey(): Promise<void> {
    setPasskeyError(null);
    if (!isWebAuthnSupported()) {
      setPasskeyError(t('auth.passkeyUnsupported'));
      return;
    }

    setPasskeyProcessing(true);
    trackEvent('auth_login_submitted', { method: 'passkey' });
    try {
      const optionsResponse = await fetch('/passkeys/login/options', {
        method: 'POST',
        credentials: 'same-origin',
        headers: csrfHeaders(),
        body: JSON.stringify({}),
      });
      const optionsPayload: unknown = await optionsResponse.json().catch(() => null);
      if (!optionsResponse.ok) {
        setPasskeyError(extractErrorMessage(optionsPayload, t('auth.passkeyStartError')));
        return;
      }

      const credential = await navigator.credentials.get({
        publicKey: toRequestOptions(optionsPayload),
      });
      if (!(credential instanceof PublicKeyCredential)) {
        setPasskeyError(t('auth.passkeyCanceled'));
        return;
      }

      const verifyResponse = await fetch('/passkeys/login', {
        method: 'POST',
        credentials: 'same-origin',
        headers: csrfHeaders(),
        body: JSON.stringify(serializeAssertionCredential(credential)),
      });
      const verifyPayload: unknown = await verifyResponse.json().catch(() => null);
      if (!verifyResponse.ok) {
        setPasskeyError(extractErrorMessage(verifyPayload, t('auth.passkeyFailed')));
        return;
      }

      window.location.assign(readRedirect(verifyPayload));
    } catch (error) {
      setPasskeyError(
        error instanceof Error && error.message ? error.message : t('auth.passkeyFailed'),
      );
    } finally {
      setPasskeyProcessing(false);
    }
  }

  function toggleMagicLink(): void {
    const next = !showMagicLink;
    setShowMagicLink(next);
    if (next && magicForm.data.email === '') {
      magicForm.setData('email', form.data.email);
    }
    if (!next) {
      setMagicLinkSent(false);
      setMagicSubmitAttempted(false);
    }
  }

  function requestMagicLink(): void {
    setMagicSubmitAttempted(true);
    setDirty((current) => ({ ...current, magicEmail: true }));
    if (magicForm.data.email.trim() === '' || !isValidEmail(magicForm.data.email)) {
      document.getElementById('magic-link-email')?.focus();
      return;
    }
    trackEvent('auth_login_submitted', { method: 'magic_link' });
    magicForm.post('/auth/magic-link', {
      preserveScroll: true,
      onSuccess: () => {
        setMagicLinkSent(true);
      },
      onError: () => {
        shouldFocusMagicError.current = true;
      },
    });
  }

  return (
    <AuthLayout>
      <Card>
        <CardHeader>
          <h1 className="text-xl font-semibold leading-none tracking-tight text-foreground">
            {t('auth.signInTitle')}
          </h1>
          <CardDescription>{t('auth.signInDescription')}</CardDescription>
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
            {submitAttempted && hasClientErrors ? (
              <Alert variant="destructive" role="alert">
                <CircleAlert className="mt-0.5 size-5 shrink-0 text-destructive" aria-hidden="true" />
                <AlertDescription className="text-foreground/90">
                  {t('validation.fixErrors')}
                </AlertDescription>
              </Alert>
            ) : null}

            <div className="grid gap-2">
              <Label htmlFor="login-email">{t('auth.email')}</Label>
              <Input
                id="login-email"
                type="email"
                inputMode="email"
                autoComplete="username"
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
                  id="login-email-server-error"
                  role="alert"
                  className="flex items-center gap-1.5 text-sm font-medium text-destructive"
                >
                  <CircleAlert className="size-4 shrink-0" aria-hidden="true" />
                  <span>{form.errors.email}</span>
                </p>
              ) : emailError ? (
                <p
                  id="login-email-error"
                  role="alert"
                  className="flex items-center gap-1.5 text-sm font-medium text-destructive"
                >
                  <CircleAlert className="size-4 shrink-0" aria-hidden="true" />
                  <span>{emailError}</span>
                </p>
              ) : dirty.email && emailValid ? (
                <p
                  id="login-email-valid"
                  aria-live="polite"
                  className="flex items-center gap-1.5 text-sm font-medium text-success"
                >
                  <CircleCheck className="size-4 shrink-0" aria-hidden="true" />
                  <span>{t('validation.emailValid')}</span>
                </p>
              ) : (
                <p id="login-email-hint" className="text-xs text-muted-foreground">
                  {t('validation.emailFormatHint')}
                </p>
              )}
            </div>

            <div className="grid gap-2">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <Label htmlFor="login-password">{t('auth.password')}</Label>
                {canResetPassword ? (
                  <Link href="/forgot-password" className={inlineLinkClass}>
                    {t('auth.forgotPassword')}
                  </Link>
                ) : null}
              </div>
              <PasswordInput
                id="login-password"
                autoComplete="current-password"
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
                  id="login-password-server-error"
                  role="alert"
                  className="flex items-center gap-1.5 text-sm font-medium text-destructive"
                >
                  <CircleAlert className="size-4 shrink-0" aria-hidden="true" />
                  <span>{form.errors.password}</span>
                </p>
              ) : passwordError ? (
                <p
                  id="login-password-error"
                  role="alert"
                  className="flex items-center gap-1.5 text-sm font-medium text-destructive"
                >
                  <CircleAlert className="size-4 shrink-0" aria-hidden="true" />
                  <span>{passwordError}</span>
                </p>
              ) : null}
            </div>

            <label
              htmlFor="login-remember"
              className="flex min-h-10 w-fit cursor-pointer items-center gap-2 text-sm text-foreground"
            >
              <input
                id="login-remember"
                type="checkbox"
                name="remember"
                className="size-4 rounded border-input accent-primary"
                checked={form.data.remember}
                onChange={(event) => {
                  form.setData('remember', event.target.checked);
                }}
              />
              <span>{t('auth.rememberMe')}</span>
            </label>

            <Button type="submit" className="w-full" disabled={form.processing}>
              {form.processing ? (
                <Loader2 className="size-4 animate-spin" aria-hidden="true" />
              ) : null}
              {t('auth.signIn')}
            </Button>
          </form>

          {hasAlternatives ? (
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
                    onClick={() => {
                      trackEvent('auth_login_submitted', {
                        method: 'social',
                        provider: provider.id,
                      });
                    }}
                  >
                    <SocialProviderIcon providerId={provider.id} />
                    <span>
                      {t('auth.continueWith', {
                        provider: canonicalProviderLabel(provider.id, provider.label),
                      })}
                    </span>
                  </a>
                ))}

                {canPasskey ? (
                  <>
                    <Button
                      variant="outline"
                      type="button"
                      disabled={passkeyProcessing}
                      onClick={() => {
                        void signInWithPasskey();
                      }}
                    >
                      {passkeyProcessing ? (
                        <Loader2 className="size-4 animate-spin" aria-hidden="true" />
                      ) : (
                        <KeyRound className="size-4" aria-hidden="true" />
                      )}
                      {t('auth.signInWithPasskey')}
                    </Button>
                    {passkeyError ? (
                      <Alert variant="destructive" role="alert">
                        <CircleAlert
                          className="mt-0.5 size-5 shrink-0 text-destructive"
                          aria-hidden="true"
                        />
                        <AlertDescription className="text-foreground/90">
                          {passkeyError}
                        </AlertDescription>
                      </Alert>
                    ) : null}
                  </>
                ) : null}

                {canMagicLink ? (
                  <>
                    <Button
                      variant="outline"
                      type="button"
                      aria-expanded={showMagicLink}
                      aria-controls="magic-link-form"
                      onClick={toggleMagicLink}
                    >
                      <Mail className="size-4" aria-hidden="true" />
                      {t('auth.emailMagicLink')}
                    </Button>

                    {showMagicLink ? (
                      <form
                        id="magic-link-form"
                        className="grid gap-3 rounded-lg border border-border bg-muted/30 p-4"
                        noValidate
                        onSubmit={(event) => {
                          event.preventDefault();
                          requestMagicLink();
                        }}
                      >
                        <div className="grid gap-2">
                          <Label htmlFor="magic-link-email">{t('auth.email')}</Label>
                          <Input
                            id="magic-link-email"
                            type="email"
                            inputMode="email"
                            autoComplete="email"
                            name="email"
                            required
                            value={magicForm.data.email}
                            aria-invalid={
                              magicForm.errors.email || magicEmailError ? 'true' : undefined
                            }
                            aria-describedby={magicEmailDescribedBy}
                            onBlur={() => {
                              setDirty((current) => ({ ...current, magicEmail: true }));
                            }}
                            onChange={(event) => {
                              magicForm.setData('email', event.target.value);
                              if (magicForm.errors.email) {
                                magicForm.clearErrors('email');
                              }
                            }}
                          />
                          {magicForm.errors.email ? (
                            <p
                              id="magic-link-email-server-error"
                              role="alert"
                              className="flex items-center gap-1.5 text-sm font-medium text-destructive"
                            >
                              <CircleAlert className="size-4 shrink-0" aria-hidden="true" />
                              <span>{magicForm.errors.email}</span>
                            </p>
                          ) : magicEmailError ? (
                            <p
                              id="magic-link-email-error"
                              role="alert"
                              className="flex items-center gap-1.5 text-sm font-medium text-destructive"
                            >
                              <CircleAlert className="size-4 shrink-0" aria-hidden="true" />
                              <span>{magicEmailError}</span>
                            </p>
                          ) : dirty.magicEmail && magicEmailValid ? (
                            <p
                              id="magic-link-email-valid"
                              aria-live="polite"
                              className="flex items-center gap-1.5 text-sm font-medium text-success"
                            >
                              <CircleCheck className="size-4 shrink-0" aria-hidden="true" />
                              <span>{t('validation.emailValid')}</span>
                            </p>
                          ) : (
                            <p
                              id="magic-link-email-hint"
                              className="text-xs text-muted-foreground"
                            >
                              {t('validation.emailFormatHint')}
                            </p>
                          )}
                        </div>
                        <Button type="submit" disabled={magicForm.processing}>
                          {magicForm.processing ? (
                            <Loader2 className="size-4 animate-spin" aria-hidden="true" />
                          ) : null}
                          {t('auth.emailMagicLink')}
                        </Button>
                        {magicLinkSent ? (
                          <Alert variant="success" role="status" aria-live="polite">
                            <CircleCheck
                              className="mt-0.5 size-5 shrink-0 text-success"
                              aria-hidden="true"
                            />
                            <AlertDescription className="text-foreground/90">
                              {t('auth.magicLinkSentNotice')}
                            </AlertDescription>
                          </Alert>
                        ) : null}
                      </form>
                    ) : null}
                  </>
                ) : null}
              </div>
            </>
          ) : null}
        </CardContent>

        {canRegister && registrationEnabled ? (
          <CardFooter className="flex-wrap justify-center gap-1 text-sm">
            <span className="text-muted-foreground">{t('auth.noAccount')}</span>
            <Link href="/register" className={inlineLinkClass}>
              {t('auth.register')}
            </Link>
          </CardFooter>
        ) : null}
      </Card>
    </AuthLayout>
  );
}
