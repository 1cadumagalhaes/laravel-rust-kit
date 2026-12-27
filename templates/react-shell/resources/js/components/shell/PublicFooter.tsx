import { Link } from '@inertiajs/react';
import { useI18n } from '@/hooks/useI18n';
import { useShell } from '@/hooks/useShell';
import { openConsentPreferences } from '@/lib/telemetry';
import { cn } from '@/lib/utils';

export interface PublicFooterProps {
  appName?: string;
  checkoutMode?: boolean;
  maxWidthClass?: string;
  className?: string;
}

const footerLinkClass =
  'inline-flex min-h-9 items-center rounded-sm px-1 text-xs font-medium text-muted-foreground transition-colors hover:text-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background';

export function PublicFooter({
  appName,
  checkoutMode = false,
  maxWidthClass = 'max-w-5xl',
  className,
}: PublicFooterProps) {
  const { shell } = useShell();
  const { t } = useI18n();

  const resolvedAppName = appName ?? shell.appName;
  const year = new Date().getFullYear();

  return (
    <footer
      className={cn(
        'border-t border-border/80 bg-background/80 px-4 py-6 text-xs text-muted-foreground sm:px-6',
        className,
      )}
    >
      <div
        className={cn(
          'mx-auto flex w-full flex-col items-center justify-between gap-3 sm:flex-row',
          maxWidthClass,
        )}
      >
        <p className="text-center sm:text-start">
          {t('public.footer.rights', { year, app: resolvedAppName })}
        </p>

        <nav
          aria-label={t('public.footer.navLabel')}
          className="flex flex-wrap items-center justify-center gap-x-4 gap-y-1"
        >
          <Link href="/terms" className={footerLinkClass}>
            {t('public.footer.terms')}
          </Link>
          <Link href="/privacy" className={footerLinkClass}>
            {t('public.footer.privacy')}
          </Link>
          {!checkoutMode ? (
            <>
              <Link href="/contact" className={footerLinkClass}>
                {t('public.footer.contact')}
              </Link>
              <Link href="/status" className={footerLinkClass}>
                {t('public.footer.status')}
              </Link>
              <button type="button" className={footerLinkClass} onClick={openConsentPreferences}>
                {t('public.footer.cookiePreferences')}
              </button>
            </>
          ) : null}
        </nav>
      </div>
    </footer>
  );
}

export default PublicFooter;
