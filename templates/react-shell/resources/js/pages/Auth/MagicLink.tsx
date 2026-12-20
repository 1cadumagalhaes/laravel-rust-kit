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
import type { MagicLinkPageProps } from '@/types/auth';

const inlineLinkClass =
  'inline-flex min-h-10 items-center rounded-sm text-sm font-medium text-primary underline-offset-4 hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background';

const DEFAULT_CONFIRM_URL = '/auth/magic-link/confirm';

const CONTROL_CHAR_RE = /[\u0000-\u001f\u007f]/;

function safeConfirmationUrl(raw: string): string | null {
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
    if (typeof window === 'undefined' || parsed.origin !== window.location.origin) {
      return null;
    }
    return trimmed;
  } catch {
    return null;
  }
}

export default function MagicLink({ mode, confirmUrl, csrfToken, status }: MagicLinkPageProps) {
  const { t } = useI18n();

  const requestForm = useForm({ email: '' });

  const isConfirmMode = mode === 'confirm';
  const trimmedConfirmUrl = confirmUrl?.trim() ?? '';
  const confirmationTarget =
    trimmedConfirmUrl === ''
      ? null
      : (safeConfirmationUrl(trimmedConfirmUrl) ?? DEFAULT_CONFIRM_URL);

  function requestMagicLink(): void {
    requestForm.post('/auth/magic-link', {
      preserveScroll: true,
      onSuccess: () => {
        requestForm.reset('email');
      },
    });
  }

  return (
    <AuthLayout>
      <Card>
        <CardHeader>
          <h1 className="text-xl font-semibold leading-none tracking-tight text-foreground">
            {isConfirmMode ? t('auth.magicLinkTitle') : t('auth.emailMagicLink')}
          </h1>
          <CardDescription>
            {isConfirmMode
              ? t('auth.magicLinkConfirmDescription')
              : 'Enter your e-mail address and we will send you a one-time sign-in link.'}
          </CardDescription>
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

          {isConfirmMode ? (
            confirmationTarget === null ? (
              <Alert variant="destructive" role="alert">
                <CircleAlert
                  className="mt-0.5 size-5 shrink-0 text-destructive"
                  aria-hidden="true"
                />
                <div className="grid gap-1">
                  <AlertTitle>This sign-in link is incomplete</AlertTitle>
                  <AlertDescription className="text-foreground/90">
                    The confirmation target is missing. Request a new link from the sign-in page.
                  </AlertDescription>
                </div>
              </Alert>
            ) : (
              /* GET-safe confirmation: zero writes on mount or GET; user must submit explicitly. */
              <form method="post" action={confirmationTarget} className="grid gap-3">
                {csrfToken ? (
                  <input type="hidden" name="_token" value={csrfToken} readOnly />
                ) : null}
                <Button type="submit" className="w-full">
                  <Mail className="size-4" aria-hidden="true" />
                  {t('auth.magicLinkConfirm')}
                </Button>
              </form>
            )
          ) : (
            <form
              className="grid gap-4"
              noValidate
              onSubmit={(event) => {
                event.preventDefault();
                requestMagicLink();
              }}
            >
              <div className="grid gap-2">
                <Label htmlFor="magic-link-request-email">{t('auth.email')}</Label>
                <Input
                  id="magic-link-request-email"
                  type="email"
                  inputMode="email"
                  autoComplete="email"
                  name="email"
                  required
                  value={requestForm.data.email}
                  aria-invalid={requestForm.errors.email ? 'true' : undefined}
                  aria-describedby={
                    requestForm.errors.email ? 'magic-link-request-email-error' : undefined
                  }
                  onChange={(event) => {
                    requestForm.setData('email', event.target.value);
                  }}
                />
                {requestForm.errors.email ? (
                  <p
                    id="magic-link-request-email-error"
                    role="alert"
                    className="text-sm font-medium text-destructive"
                  >
                    {requestForm.errors.email}
                  </p>
                ) : null}
              </div>

              <Button type="submit" className="w-full" disabled={requestForm.processing}>
                {requestForm.processing ? (
                  <Loader2 className="size-4 animate-spin" aria-hidden="true" />
                ) : (
                  <Mail className="size-4" aria-hidden="true" />
                )}
                {t('auth.emailMagicLink')}
              </Button>
            </form>
          )}
        </CardContent>

        <CardFooter className="justify-center">
          <Link href="/login" className={inlineLinkClass}>
            {t('auth.backToSignIn')}
          </Link>
        </CardFooter>
      </Card>
    </AuthLayout>
  );
}
