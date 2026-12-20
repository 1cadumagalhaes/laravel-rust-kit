import { Link, useForm } from '@inertiajs/react';
import { CircleAlert, CircleCheck, Loader2, LogOut, Mail } from 'lucide-react';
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
} from '@/components/ui';
import { useI18n } from '@/hooks/useI18n';
import AuthLayout from '@/layouts/AuthLayout';
import type { VerifyEmailPageProps } from '@/types/auth';

const inlineLinkClass =
  'inline-flex min-h-10 items-center justify-center gap-2 whitespace-nowrap rounded-md bg-primary px-4 py-2 text-sm font-medium text-primary-foreground transition-colors hover:bg-primary/90 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background';

export default function VerifyEmail({ verified, status }: VerifyEmailPageProps) {
  const { t } = useI18n();

  const resendForm = useForm({});
  const logoutForm = useForm({});

  function resendVerification(): void {
    resendForm.post('/email/verification-notification', { preserveScroll: true });
  }

  function logout(): void {
    logoutForm.post('/logout');
  }

  return (
    <AuthLayout>
      <Card>
        <CardHeader>
          <h1 className="text-xl font-semibold leading-none tracking-tight text-foreground">
            {t('auth.verifyEmailTitle')}
          </h1>
          <CardDescription>{t('auth.verifyEmailDescription')}</CardDescription>
        </CardHeader>

        <CardContent className="grid gap-4">
          {verified ? (
            <Alert variant="success" role="status" aria-live="polite">
              <CircleCheck className="mt-0.5 size-5 shrink-0 text-success" aria-hidden="true" />
              <div className="grid gap-1">
                <AlertTitle>E-mail verified</AlertTitle>
                <AlertDescription className="text-foreground/90">
                  Your e-mail address is confirmed. You can continue to your dashboard.
                </AlertDescription>
              </div>
            </Alert>
          ) : null}

          {status ? (
            <Alert variant="success" role="status" aria-live="polite">
              <CircleCheck className="mt-0.5 size-5 shrink-0 text-success" aria-hidden="true" />
              <div className="grid gap-1">
                <AlertTitle>{t('auth.status')}</AlertTitle>
                <AlertDescription className="text-foreground/90">{status}</AlertDescription>
              </div>
            </Alert>
          ) : null}

          {resendForm.hasErrors ? (
            <Alert variant="destructive" role="alert">
              <CircleAlert
                className="mt-0.5 size-5 shrink-0 text-destructive"
                aria-hidden="true"
              />
              <div className="grid gap-1">
                <AlertTitle>{t('flash.error')}</AlertTitle>
                <AlertDescription className="text-foreground/90">
                  We could not resend the verification e-mail. Please try again.
                </AlertDescription>
              </div>
            </Alert>
          ) : null}

          {!verified ? (
            <div className="grid gap-2">
              <form
                onSubmit={(event) => {
                  event.preventDefault();
                  resendVerification();
                }}
              >
                <Button
                  type="submit"
                  variant="outline"
                  className="w-full"
                  disabled={resendForm.processing}
                >
                  {resendForm.processing ? (
                    <Loader2 className="size-4 animate-spin" aria-hidden="true" />
                  ) : (
                    <Mail className="size-4" aria-hidden="true" />
                  )}
                  {t('auth.resendVerification')}
                </Button>
              </form>
            </div>
          ) : null}

          <div className="grid gap-2">
            {verified ? (
              <Link href="/dashboard" className={inlineLinkClass}>
                {t('nav.dashboard')}
              </Link>
            ) : null}
            <form
              onSubmit={(event) => {
                event.preventDefault();
                logout();
              }}
            >
              <Button
                type="submit"
                variant="outline"
                className="w-full"
                disabled={logoutForm.processing}
              >
                {logoutForm.processing ? (
                  <Loader2 className="size-4 animate-spin" aria-hidden="true" />
                ) : (
                  <LogOut className="size-4" aria-hidden="true" />
                )}
                {t('auth.logout')}
              </Button>
            </form>
          </div>
        </CardContent>

        {!verified && status !== undefined && status !== null ? (
          <CardFooter className="justify-center">
            <p className="text-center text-sm text-muted-foreground">
              {t('auth.verificationSent')}
            </p>
          </CardFooter>
        ) : null}
      </Card>
    </AuthLayout>
  );
}
