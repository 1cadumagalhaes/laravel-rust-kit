import type { ReactNode } from 'react';
import { Link } from '@inertiajs/react';
import { Lock, Moon, Sun } from 'lucide-react';
import { ConsentBanner } from '@/components/privacy/ConsentBanner';
import FlashBanner from '@/components/shell/FlashBanner';
import PullToRefresh from '@/components/shell/PullToRefresh';
import { PublicFooter } from '@/components/shell/PublicFooter';
import { Button } from '@/components/ui';
import { useI18n } from '@/hooks/useI18n';
import { useShell } from '@/hooks/useShell';
import { useTheme } from '@/hooks/useTheme';
import { cn } from '@/lib/utils';

export interface PublicLayoutProps {
  children?: ReactNode;
  appName?: string;
  maxWidth?: 'md' | '2xl' | '4xl' | '5xl' | '6xl';
  checkoutMode?: boolean;
}

const MAX_WIDTH_CLASS: Record<NonNullable<PublicLayoutProps['maxWidth']>, string> = {
  md: 'max-w-md',
  '2xl': 'max-w-2xl',
  '4xl': 'max-w-4xl',
  '5xl': 'max-w-5xl',
  '6xl': 'max-w-6xl',
};

function isPortugueseLocale(tag: string): boolean {
  const normalized = tag.trim().replace(/_/g, '-').toLowerCase();
  return normalized === 'pt' || normalized.startsWith('pt-');
}

export function PublicLayout({
  children,
  appName,
  maxWidth = '4xl',
  checkoutMode = false,
}: PublicLayoutProps) {
  const { shell, user } = useShell();
  const { locale, t, setLocale } = useI18n();
  const { resolvedTheme, toggleTheme } = useTheme();

  const resolvedAppName = appName ?? shell.appName;
  const brandLetter = resolvedAppName.trim().charAt(0);
  const brandInitial = brandLetter === '' ? 'K' : brandLetter.toUpperCase();
  const themeToggleLabel =
    resolvedTheme === 'dark' ? t('common.theme.light') : t('common.theme.dark');
  const activePtBr = isPortugueseLocale(locale.locale);
  const widthClass = MAX_WIDTH_CLASS[maxWidth];

  return (
    <div className="flex min-h-dvh flex-col bg-background text-foreground">
      <PullToRefresh />
      <a className="skip-link" href="#main-content">
        {t('app.skipToContent')}
      </a>

      <header className="border-b border-border/80 bg-background/95 px-4 py-3 sm:px-6">
        <div
          className={cn(
            'mx-auto flex w-full items-center justify-between gap-3',
            widthClass,
          )}
        >
          <Link
            href="/"
            className="inline-flex min-h-10 min-w-0 items-center gap-2 rounded-md px-1 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
          >
            <span
              className="flex size-8 shrink-0 items-center justify-center rounded-lg bg-primary text-sm font-semibold text-primary-foreground"
              aria-hidden="true"
            >
              {brandInitial}
            </span>
            <span className="truncate text-sm font-semibold tracking-tight sm:text-base">
              {resolvedAppName}
            </span>
          </Link>

          <div className="flex shrink-0 flex-wrap items-center gap-1.5 sm:gap-2">
            {checkoutMode ? (
              <span className="inline-flex min-h-8 items-center gap-1.5 rounded-full border border-border/80 bg-muted/50 px-2.5 text-xs font-medium text-muted-foreground">
                <Lock className="size-3.5 shrink-0 text-success" aria-hidden="true" />
                <span>{t('public.checkout.v2.secureHeaderBadge')}</span>
              </span>
            ) : null}

            <div
              role="group"
              aria-label={t('public.nav.localeLabel')}
              className="inline-flex items-center rounded-md border border-border bg-muted/40 p-0.5"
            >
              <button
                type="button"
                aria-pressed={!activePtBr}
                aria-label={t('public.nav.switchToEn')}
                className={cn(
                  'inline-flex min-h-8 items-center rounded px-2 text-xs font-medium transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring',
                  !activePtBr
                    ? 'bg-background text-foreground shadow-2xs'
                    : 'text-muted-foreground hover:text-foreground',
                )}
                onClick={() => setLocale('en')}
              >
                EN
              </button>
              <button
                type="button"
                aria-pressed={activePtBr}
                aria-label={t('public.nav.switchToPtBr')}
                className={cn(
                  'inline-flex min-h-8 items-center rounded px-2 text-xs font-medium transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring',
                  activePtBr
                    ? 'bg-background text-foreground shadow-2xs'
                    : 'text-muted-foreground hover:text-foreground',
                )}
                onClick={() => setLocale('pt-BR')}
              >
                PT-BR
              </button>
            </div>

            <Button
              variant="ghost"
              size="icon"
              aria-label={t('common.theme.toggle')}
              title={themeToggleLabel}
              onClick={toggleTheme}
            >
              {resolvedTheme === 'dark' ? (
                <Sun className="size-4" aria-hidden="true" />
              ) : (
                <Moon className="size-4" aria-hidden="true" />
              )}
            </Button>

            {!checkoutMode ? (
              user ? (
                <Link
                  href="/dashboard"
                  className="inline-flex min-h-9 items-center rounded-md px-3 text-sm font-medium text-muted-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
                >
                  {t('public.nav.dashboard')}
                </Link>
              ) : (
                <Link
                  href="/login"
                  className="inline-flex min-h-9 items-center rounded-md px-3 text-sm font-medium text-muted-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
                >
                  {t('public.nav.signIn')}
                </Link>
              )
            ) : null}
          </div>
        </div>
      </header>

      <FlashBanner className={cn('mx-auto mt-4 w-[calc(100%-2rem)] sm:w-[calc(100%-3rem)]', widthClass)} />

      <main
        id="main-content"
        tabIndex={-1}
        className="flex-1 px-4 py-8 focus-visible:outline-none sm:px-6 sm:py-10"
      >
        <div className={cn('mx-auto w-full', widthClass)}>{children}</div>
      </main>

      <PublicFooter
        appName={resolvedAppName}
        checkoutMode={checkoutMode}
        maxWidthClass={widthClass}
      />
      <ConsentBanner />
    </div>
  );
}

export default PublicLayout;
