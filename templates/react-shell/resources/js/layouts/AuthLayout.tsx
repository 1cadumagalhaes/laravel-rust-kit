import type { ReactNode } from 'react';
import { Link } from '@inertiajs/react';
import { Moon, Sun } from 'lucide-react';
import { ConsentBanner } from '@/components/privacy/ConsentBanner';
import FlashBanner from '@/components/shell/FlashBanner';
import { PublicFooter } from '@/components/shell/PublicFooter';
import { Button } from '@/components/ui';
import { useI18n } from '@/hooks/useI18n';
import { useShell } from '@/hooks/useShell';
import { useTheme } from '@/hooks/useTheme';

export interface AuthLayoutProps {
  children?: ReactNode;
}

export function AuthLayout({ children }: AuthLayoutProps) {
  const { shell } = useShell();
  const { t } = useI18n();
  const { resolvedTheme, toggleTheme } = useTheme();

  const brandLetter = shell.appName.trim().charAt(0);
  const brandInitial = brandLetter === '' ? 'K' : brandLetter.toUpperCase();
  const themeToggleLabel =
    resolvedTheme === 'dark' ? t('common.theme.light') : t('common.theme.dark');

  return (
    <div className="flex min-h-dvh flex-col bg-background text-foreground">
      <a className="skip-link" href="#main-content">
        {t('app.skipToContent')}
      </a>

      <header className="flex items-center justify-between gap-3 px-4 py-4 sm:px-6">
        <Link
          href="/"
          className="inline-flex min-h-10 items-center gap-2 rounded-md px-1 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
        >
          <span
            className="flex size-9 items-center justify-center rounded-lg bg-primary text-base font-semibold text-primary-foreground"
            aria-hidden="true"
          >
            {brandInitial}
          </span>
          <span className="text-base font-semibold tracking-tight">{shell.appName}</span>
        </Link>

        <Button
          variant="ghost"
          size="icon"
          aria-label={t('common.theme.toggle')}
          title={themeToggleLabel}
          onClick={toggleTheme}
        >
          {resolvedTheme === 'dark' ? (
            <Sun className="size-5" aria-hidden="true" />
          ) : (
            <Moon className="size-5" aria-hidden="true" />
          )}
        </Button>
      </header>

      <FlashBanner className="mx-4 mb-2 sm:mx-auto sm:w-full sm:max-w-md" />

      <main
        id="main-content"
        tabIndex={-1}
        className="flex flex-1 items-start justify-center px-4 pb-12 pt-2 focus-visible:outline-none sm:items-center sm:px-6 sm:pt-6"
      >
        <div className="w-full max-w-md">{children}</div>
      </main>

      <PublicFooter />
      <ConsentBanner />
    </div>
  );
}

export default AuthLayout;
