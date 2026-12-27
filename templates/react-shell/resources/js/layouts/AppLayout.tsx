import { useEffect, type ReactNode } from 'react';
import { Link } from '@inertiajs/react';
import { Bell, ChevronRight, ExternalLink, X } from 'lucide-react';
import ChatWidget from '@/components/chat/ChatWidget';
import { ConsentBanner } from '@/components/privacy/ConsentBanner';
import AppSidebar from '@/components/shell/AppSidebar';
import FlashBanner from '@/components/shell/FlashBanner';
import PullToRefresh from '@/components/shell/PullToRefresh';
import { useI18n } from '@/hooks/useI18n';
import { useShell } from '@/hooks/useShell';
import { cn } from '@/lib/utils';

const MAX_WIDTH_CLASS: Record<'5xl' | '6xl' | '7xl' | 'full', string> = {
  '5xl': 'max-w-5xl',
  '6xl': 'max-w-6xl',
  '7xl': 'max-w-[1440px]',
  full: 'max-w-none',
};

/** A live toast must never stay on top of bottom-right content forever. */
const TOAST_AUTO_DISMISS_MS = 8000;

function safeToastUrl(raw: string | null | undefined): string {
  if (!raw) {
    return '/notifications';
  }
  const trimmed = raw.trim();
  if (
    trimmed === '' ||
    trimmed.includes('\\') ||
    trimmed.startsWith('//') ||
    (!trimmed.startsWith('/') &&
      !trimmed.startsWith('http://') &&
      !trimmed.startsWith('https://'))
  ) {
    return '/notifications';
  }
  try {
    const origin = typeof window !== 'undefined' ? window.location.origin : 'http://localhost';
    const parsed = new URL(trimmed, origin);
    if (parsed.protocol !== 'http:' && parsed.protocol !== 'https:') {
      return '/notifications';
    }
    if (trimmed.startsWith('/')) {
      return parsed.origin === origin
        ? `${parsed.pathname}${parsed.search}${parsed.hash}`
        : '/notifications';
    }
    if (parsed.origin === origin) {
      return `${parsed.pathname}${parsed.search}${parsed.hash}`;
    }
    return parsed.toString();
  } catch {
    return '/notifications';
  }
}

export interface AppLayoutProps {
  children?: ReactNode;
  maxWidth?: '5xl' | '6xl' | '7xl' | 'full';
}

export function AppLayout({ children, maxWidth = '5xl' }: AppLayoutProps) {
  const { t } = useI18n();
  const { page, user, activeToast, dismissToast } = useShell();
  const maxWidthClass = MAX_WIDTH_CLASS[maxWidth];

  const showChatWidget = (() => {
    if (!user) {
      return false;
    }
    const cleanPath = (page.url ?? '/').split('?')[0]?.split('#')[0] ?? '/';
    return cleanPath !== '/chat' && !cleanPath.startsWith('/chat/');
  })();

  useEffect(() => {
    if (activeToast === null || typeof window === 'undefined') {
      return;
    }

    const toastTimer = window.setTimeout(() => {
      dismissToast();
    }, TOAST_AUTO_DISMISS_MS);

    return () => {
      window.clearTimeout(toastTimer);
    };
  }, [activeToast, dismissToast]);

  const toastHref = safeToastUrl(activeToast?.actionUrl);
  const isExternalToastHref =
    toastHref.startsWith('http://') || toastHref.startsWith('https://');

  return (
    <div className="flex min-h-dvh flex-col bg-sidebar text-foreground md:flex-row">
      <a className="skip-link" href="#main-content">
        {t('app.skipToContent')}
      </a>

      <AppSidebar />

      <div className="flex min-w-0 flex-1 flex-col md:p-2 md:ps-0">
        <div className="flex min-h-0 flex-1 flex-col bg-background md:rounded-xl md:border md:border-sidebar-border/80 md:shadow-2xs">
          <PullToRefresh />
          <FlashBanner className="mx-4 mt-4 sm:mx-6" />

          <main
            id="main-content"
            tabIndex={-1}
            className="flex-1 px-4 py-6 focus-visible:outline-none sm:px-6 lg:px-8"
          >
            <div className={cn('mx-auto w-full', maxWidthClass)}>{children}</div>
          </main>
        </div>
      </div>

      {activeToast ? (
        <div
          role="status"
          aria-live="polite"
          aria-label={t('notifications.toast.regionLabel')}
          className="fixed end-4 bottom-4 z-50 w-[min(24rem,calc(100vw-2rem))] rounded-xl border border-primary/30 bg-card p-4 text-card-foreground shadow-lg transition-opacity duration-200 ease-out"
        >
          <div className="flex items-start gap-3">
            <span
              className="mt-0.5 flex size-8 shrink-0 items-center justify-center rounded-lg bg-primary/10 text-primary"
              aria-hidden="true"
            >
              <Bell className="size-4" />
            </span>

            <div className="grid min-w-0 flex-1 gap-1">
              <p className="text-sm font-semibold leading-snug text-foreground">
                {activeToast.title || t('notifications.toast.newTitle')}
              </p>
              {activeToast.body ? (
                <p className="line-clamp-2 text-xs leading-relaxed text-muted-foreground">
                  {activeToast.body}
                </p>
              ) : null}
              <div className="pt-1">
                {isExternalToastHref ? (
                  <a
                    href={toastHref}
                    target="_blank"
                    rel="noopener noreferrer"
                    className="inline-flex min-h-8 items-center gap-1 rounded text-xs font-medium text-primary underline-offset-4 hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
                    onClick={dismissToast}
                  >
                    {t('notifications.toast.open')}
                    <ExternalLink className="size-3.5" aria-hidden="true" />
                  </a>
                ) : (
                  <Link
                    href={toastHref}
                    className="inline-flex min-h-8 items-center gap-1 rounded text-xs font-medium text-primary underline-offset-4 hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
                    onClick={dismissToast}
                  >
                    {t('notifications.toast.open')}
                    <ChevronRight className="size-3.5" aria-hidden="true" />
                  </Link>
                )}
              </div>
            </div>

            <button
              type="button"
              className="-me-1.5 -mt-1.5 inline-flex min-h-10 min-w-10 shrink-0 items-center justify-center rounded-lg text-muted-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
              aria-label={t('notifications.toast.dismiss')}
              onClick={dismissToast}
            >
              <X className="size-4" aria-hidden="true" />
            </button>
          </div>
        </div>
      ) : null}

      {showChatWidget ? <ChatWidget /> : null}
      <ConsentBanner />
    </div>
  );
}

export default AppLayout;
