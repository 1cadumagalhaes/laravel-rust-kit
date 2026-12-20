import { Link, useForm } from '@inertiajs/react';
import { CircleCheck, Loader2, Mail } from 'lucide-react';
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
import type { ForgotPasswordPageProps } from '@/types/auth';

const inlineLinkClass =
  'inline-flex min-h-10 items-center rounded-sm text-sm font-medium text-primary underline-offset-4 hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background';

export default function ForgotPassword({ canLogin, status }: ForgotPasswordPageProps) {
  const { t } = useI18n();

  const form = useForm({ email: '' });

  function submit(): void {
    form.post('/forgot-password', { preserveScroll: true });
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
                aria-invalid={form.errors.email ? 'true' : undefined}
                aria-describedby={form.errors.email ? 'forgot-password-email-error' : undefined}
                onChange={(event) => {
                  form.setData('email', event.target.value);
                }}
              />
              {form.errors.email ? (
                <p
                  id="forgot-password-email-error"
                  role="alert"
                  className="text-sm font-medium text-destructive"
                >
                  {form.errors.email}
                </p>
              ) : null}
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
