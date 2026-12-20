import type { ReactNode } from 'react';
import AppSidebar from '@/components/shell/AppSidebar';
import FlashBanner from '@/components/shell/FlashBanner';
import { useI18n } from '@/hooks/useI18n';

export interface AppLayoutProps {
  children?: ReactNode;
}

export function AppLayout({ children }: AppLayoutProps) {
  const { t } = useI18n();

  return (
    <div className="flex min-h-dvh flex-col bg-sidebar text-foreground md:flex-row">
      <a className="skip-link" href="#main-content">
        {t('app.skipToContent')}
      </a>

      <AppSidebar />

      <div className="flex min-w-0 flex-1 flex-col md:p-2 md:ps-0">
        <div className="flex min-h-0 flex-1 flex-col bg-background md:rounded-xl md:border md:border-sidebar-border/80 md:shadow-2xs">
          <FlashBanner className="mx-4 mt-4 sm:mx-6" />

          <main
            id="main-content"
            tabIndex={-1}
            className="flex-1 px-4 py-6 focus-visible:outline-none sm:px-6 lg:px-8"
          >
            <div className="mx-auto w-full max-w-5xl">{children}</div>
          </main>
        </div>
      </div>
    </div>
  );
}

export default AppLayout;
