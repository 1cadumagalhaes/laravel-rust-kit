import { Link } from '@inertiajs/react';
import { Building2, CircleCheck, LayoutDashboard, UserRound } from 'lucide-react';
import {
  Badge,
  Card,
  CardContent,
  CardDescription,
  CardFooter,
  CardHeader,
} from '@/components/ui';
import { useI18n } from '@/hooks/useI18n';
import { useShell } from '@/hooks/useShell';
import AuthLayout from '@/layouts/AuthLayout';
import type { WelcomePageProps } from '@/types/pages';

const primaryLinkClass =
  'inline-flex min-h-10 items-center justify-center gap-2 whitespace-nowrap rounded-md bg-primary px-4 py-2 text-sm font-medium text-primary-foreground transition-colors hover:bg-primary/90 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background';

const outlineLinkClass =
  'inline-flex min-h-10 items-center justify-center gap-2 whitespace-nowrap rounded-md border border-input bg-background px-4 py-2 text-sm font-medium text-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background';

export default function Welcome({ canLogin, canRegister }: WelcomePageProps) {
  const { shell, user, registrationEnabled } = useShell();
  const { t, formatNumber } = useI18n();

  const signedIn = user !== null;
  const showRegister = canRegister && registrationEnabled;
  const accountModeLabel = t(`welcome.accountMode.${shell.accountMode}`);
  const moduleCount = formatNumber(shell.installedModules.length);
  const brandLetter = shell.appName.trim().charAt(0);
  const brandInitial = brandLetter === '' ? 'K' : brandLetter.toUpperCase();

  return (
    <AuthLayout>
      <Card>
        <CardHeader className="gap-3">
          <div className="flex items-center gap-3">
            <span
              className="flex size-11 shrink-0 items-center justify-center rounded-lg bg-primary text-lg font-semibold text-primary-foreground"
              aria-hidden="true"
            >
              {brandInitial}
            </span>
            <div className="grid gap-1">
              <h1 className="text-xl font-semibold leading-none tracking-tight text-foreground">
                {t('welcome.title')}
              </h1>
              <CardDescription>{t('welcome.description', { app: shell.appName })}</CardDescription>
            </div>
          </div>
        </CardHeader>

        <CardContent className="grid gap-4">
          <section
            aria-labelledby="welcome-status-heading"
            className="grid gap-3 rounded-lg border border-border bg-muted/40 p-4"
          >
            <h2 id="welcome-status-heading" className="text-sm font-semibold text-foreground">
              {t('welcome.quickStatus')}
            </h2>
            <dl className="grid gap-3 text-sm">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <dt className="text-muted-foreground">{t('welcome.session')}</dt>
                <dd>
                  <Badge variant={signedIn ? 'success' : 'secondary'}>
                    {signedIn ? (
                      <CircleCheck className="size-3" aria-hidden="true" />
                    ) : (
                      <UserRound className="size-3" aria-hidden="true" />
                    )}
                    {signedIn ? t('welcome.signedIn') : t('welcome.notSignedIn')}
                  </Badge>
                </dd>
              </div>
              <div className="flex flex-wrap items-center justify-between gap-2">
                <dt className="text-muted-foreground">{t('welcome.accountMode')}</dt>
                <dd>
                  <Badge variant="outline">
                    {shell.accountMode === 'organizations_only' ? (
                      <Building2 className="size-3" aria-hidden="true" />
                    ) : (
                      <UserRound className="size-3" aria-hidden="true" />
                    )}
                    {accountModeLabel}
                  </Badge>
                </dd>
              </div>
              <div className="flex flex-wrap items-center justify-between gap-2">
                <dt className="text-muted-foreground">{t('welcome.installedModules')}</dt>
                <dd className="font-medium tabular-nums text-foreground">{moduleCount}</dd>
              </div>
            </dl>
          </section>
        </CardContent>

        <CardFooter className="flex-col items-stretch gap-2">
          {signedIn ? (
            <Link href="/dashboard" className={primaryLinkClass}>
              <LayoutDashboard className="size-4" aria-hidden="true" />
              {t('nav.dashboard')}
            </Link>
          ) : (
            <>
              {canLogin ? (
                <Link href="/login" className={primaryLinkClass}>
                  {t('auth.signIn')}
                </Link>
              ) : null}
              {showRegister ? (
                <Link href="/register" className={outlineLinkClass}>
                  {t('auth.register')}
                </Link>
              ) : null}
              {!canLogin && !showRegister ? (
                <p className="text-center text-sm text-muted-foreground">
                  {t('welcome.authUnavailable')}
                </p>
              ) : null}
            </>
          )}
        </CardFooter>
      </Card>
    </AuthLayout>
  );
}
