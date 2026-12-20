import { Link, useForm } from '@inertiajs/react';
import { CircleCheck, Info, Loader2 } from 'lucide-react';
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
  Separator,
} from '@/components/ui';
import { useI18n } from '@/hooks/useI18n';
import { useShell } from '@/hooks/useShell';
import AuthLayout from '@/layouts/AuthLayout';
import type { RegisterPageProps } from '@/types/auth';
import type { AccountMode } from '@/types/generated';

const ACCOUNT_MODE_NOTES: Record<AccountMode, string> = {
  personal_only: 'This application uses personal accounts.',
  organizations_only: 'This application uses organization accounts.',
  both: 'Personal and organization accounts are supported.',
};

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

  const accountModeNote = ACCOUNT_MODE_NOTES[shell.accountMode];

  function submit(): void {
    form.post('/register', { preserveScroll: true });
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
            <div className="grid gap-2">
              <Label htmlFor="register-name">{t('auth.name')}</Label>
              <Input
                id="register-name"
                type="text"
                autoComplete="name"
                name="name"
                required
                value={form.data.name}
                aria-invalid={form.errors.name ? 'true' : undefined}
                aria-describedby={form.errors.name ? 'register-name-error' : undefined}
                onChange={(event) => {
                  form.setData('name', event.target.value);
                }}
              />
              {form.errors.name ? (
                <p id="register-name-error" role="alert" className="text-sm font-medium text-destructive">
                  {form.errors.name}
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
                aria-invalid={form.errors.email ? 'true' : undefined}
                aria-describedby={form.errors.email ? 'register-email-error' : undefined}
                onChange={(event) => {
                  form.setData('email', event.target.value);
                }}
              />
              {form.errors.email ? (
                <p
                  id="register-email-error"
                  role="alert"
                  className="text-sm font-medium text-destructive"
                >
                  {form.errors.email}
                </p>
              ) : null}
            </div>

            <div className="grid gap-2">
              <Label htmlFor="register-password">{t('auth.password')}</Label>
              <Input
                id="register-password"
                type="password"
                autoComplete="new-password"
                name="password"
                required
                value={form.data.password}
                aria-invalid={form.errors.password ? 'true' : undefined}
                aria-describedby={form.errors.password ? 'register-password-error' : undefined}
                onChange={(event) => {
                  form.setData('password', event.target.value);
                }}
              />
              {form.errors.password ? (
                <p
                  id="register-password-error"
                  role="alert"
                  className="text-sm font-medium text-destructive"
                >
                  {form.errors.password}
                </p>
              ) : null}
            </div>

            <div className="grid gap-2">
              <Label htmlFor="register-password-confirmation">{t('auth.confirmPassword')}</Label>
              <Input
                id="register-password-confirmation"
                type="password"
                autoComplete="new-password"
                name="password_confirmation"
                required
                value={form.data.password_confirmation}
                aria-invalid={form.errors.password_confirmation ? 'true' : undefined}
                aria-describedby={
                  form.errors.password_confirmation
                    ? 'register-password-confirmation-error'
                    : undefined
                }
                onChange={(event) => {
                  form.setData('password_confirmation', event.target.value);
                }}
              />
              {form.errors.password_confirmation ? (
                <p
                  id="register-password-confirmation-error"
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
                    {t('auth.continueWith', { provider: provider.label })}
                  </a>
                ))}
              </div>
            </>
          ) : null}

          {emailVerificationRequired ? (
            <p className="flex items-start gap-2 text-sm text-muted-foreground">
              <Info className="mt-0.5 size-4 shrink-0 text-info" aria-hidden="true" />
              <span>You will need to verify your e-mail address after signing up.</span>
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
