import { useState } from 'react';
import { Link, useForm } from '@inertiajs/react';
import { CircleCheck, Loader2, ShieldCheck } from 'lucide-react';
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
import type { MfaChallengePageProps } from '@/types/auth';

const inlineLinkClass =
  'inline-flex min-h-10 items-center rounded-sm text-sm font-medium text-primary underline-offset-4 hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background';

export default function MfaChallenge({ recoveryCodesEnabled, status }: MfaChallengePageProps) {
  const { t } = useI18n();

  const [recoveryMode, setRecoveryMode] = useState(false);

  const totpForm = useForm({ code: '' });
  const recoveryForm = useForm({ recovery_code: '' });

  const recoveryAllowed = recoveryCodesEnabled;

  function submitTotp(): void {
    totpForm.post('/two-factor-challenge', { preserveScroll: true });
  }

  function submitRecovery(): void {
    recoveryForm.post('/two-factor-challenge', { preserveScroll: true });
  }

  function toggleRecoveryMode(): void {
    setRecoveryMode(!recoveryMode);
    totpForm.clearErrors();
    recoveryForm.clearErrors();
  }

  return (
    <AuthLayout>
      <Card>
        <CardHeader>
          <h1 className="text-xl font-semibold leading-none tracking-tight text-foreground">
            {t('auth.mfaTitle')}
          </h1>
          <CardDescription>{t('auth.mfaDescription')}</CardDescription>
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

          {!recoveryMode ? (
            <form
              className="grid gap-4"
              noValidate
              onSubmit={(event) => {
                event.preventDefault();
                submitTotp();
              }}
            >
              <div className="grid gap-2">
                <Label htmlFor="mfa-code">{t('auth.mfaCode')}</Label>
                <Input
                  id="mfa-code"
                  type="text"
                  inputMode="numeric"
                  autoComplete="one-time-code"
                  name="code"
                  pattern="[0-9]{6}"
                  maxLength={6}
                  required
                  className="text-center font-mono tracking-[0.35em] tabular-nums"
                  value={totpForm.data.code}
                  aria-invalid={totpForm.errors.code ? 'true' : undefined}
                  aria-describedby={totpForm.errors.code ? 'mfa-code-error' : undefined}
                  onChange={(event) => {
                    totpForm.setData('code', event.target.value);
                  }}
                />
                {totpForm.errors.code ? (
                  <p
                    id="mfa-code-error"
                    role="alert"
                    className="text-sm font-medium text-destructive"
                  >
                    {totpForm.errors.code}
                  </p>
                ) : null}
              </div>

              <Button type="submit" className="w-full" disabled={totpForm.processing}>
                {totpForm.processing ? (
                  <Loader2 className="size-4 animate-spin" aria-hidden="true" />
                ) : (
                  <ShieldCheck className="size-4" aria-hidden="true" />
                )}
                {t('auth.mfaVerify')}
              </Button>
            </form>
          ) : (
            <form
              className="grid gap-4"
              noValidate
              onSubmit={(event) => {
                event.preventDefault();
                submitRecovery();
              }}
            >
              <div className="grid gap-2">
                <Label htmlFor="mfa-recovery-code">{t('auth.mfaRecoveryCodeLabel')}</Label>
                <Input
                  id="mfa-recovery-code"
                  type="text"
                  inputMode="text"
                  autoComplete="off"
                  name="recovery_code"
                  spellCheck={false}
                  required
                  className="font-mono tabular-nums"
                  value={recoveryForm.data.recovery_code}
                  aria-invalid={recoveryForm.errors.recovery_code ? 'true' : undefined}
                  aria-describedby={
                    recoveryForm.errors.recovery_code ? 'mfa-recovery-code-error' : undefined
                  }
                  onChange={(event) => {
                    recoveryForm.setData('recovery_code', event.target.value);
                  }}
                />
                {recoveryForm.errors.recovery_code ? (
                  <p
                    id="mfa-recovery-code-error"
                    role="alert"
                    className="text-sm font-medium text-destructive"
                  >
                    {recoveryForm.errors.recovery_code}
                  </p>
                ) : null}
              </div>

              <Button type="submit" className="w-full" disabled={recoveryForm.processing}>
                {recoveryForm.processing ? (
                  <Loader2 className="size-4 animate-spin" aria-hidden="true" />
                ) : (
                  <ShieldCheck className="size-4" aria-hidden="true" />
                )}
                {t('auth.mfaVerify')}
              </Button>
            </form>
          )}

          {recoveryAllowed ? (
            <div className="flex justify-center">
              <Button
                variant="link"
                type="button"
                aria-pressed={recoveryMode}
                onClick={toggleRecoveryMode}
              >
                {recoveryMode ? t('auth.mfaUseAuthenticatorCode') : t('auth.mfaRecoveryCode')}
              </Button>
            </div>
          ) : null}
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
