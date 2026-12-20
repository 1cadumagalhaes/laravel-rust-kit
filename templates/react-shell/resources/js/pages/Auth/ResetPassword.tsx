import { Link, useForm } from '@inertiajs/react';
import { CircleAlert, CircleCheck, Loader2, Lock } from 'lucide-react';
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

  function submit(): void {
    form.post('/reset-password', { preserveScroll: true });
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
                <AlertTitle>Reset link problem</AlertTitle>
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
                aria-invalid={form.errors.email ? 'true' : undefined}
                aria-describedby={form.errors.email ? 'reset-password-email-error' : undefined}
                onChange={(event) => {
                  form.setData('email', event.target.value);
                }}
              />
              {form.errors.email ? (
                <p
                  id="reset-password-email-error"
                  role="alert"
                  className="text-sm font-medium text-destructive"
                >
                  {form.errors.email}
                </p>
              ) : null}
            </div>

            <div className="grid gap-2">
              <Label htmlFor="reset-password-password">{t('auth.newPassword')}</Label>
              <Input
                id="reset-password-password"
                type="password"
                autoComplete="new-password"
                name="password"
                required
                value={form.data.password}
                aria-invalid={form.errors.password ? 'true' : undefined}
                aria-describedby={
                  form.errors.password ? 'reset-password-password-error' : undefined
                }
                onChange={(event) => {
                  form.setData('password', event.target.value);
                }}
              />
              {form.errors.password ? (
                <p
                  id="reset-password-password-error"
                  role="alert"
                  className="text-sm font-medium text-destructive"
                >
                  {form.errors.password}
                </p>
              ) : null}
            </div>

            <div className="grid gap-2">
              <Label htmlFor="reset-password-confirmation">{t('auth.confirmPassword')}</Label>
              <Input
                id="reset-password-confirmation"
                type="password"
                autoComplete="new-password"
                name="password_confirmation"
                required
                value={form.data.password_confirmation}
                aria-invalid={form.errors.password_confirmation ? 'true' : undefined}
                aria-describedby={
                  form.errors.password_confirmation
                    ? 'reset-password-confirmation-error'
                    : undefined
                }
                onChange={(event) => {
                  form.setData('password_confirmation', event.target.value);
                }}
              />
              {form.errors.password_confirmation ? (
                <p
                  id="reset-password-confirmation-error"
                  role="alert"
                  className="text-sm font-medium text-destructive"
                >
                  {form.errors.password_confirmation}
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
