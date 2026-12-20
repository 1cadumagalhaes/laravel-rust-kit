import type { ReactNode } from 'react';
import { Link } from '@inertiajs/react';
import AppLayout from '@/layouts/AppLayout';
import { useI18n } from '@/hooks/useI18n';
import { useShell } from '@/hooks/useShell';
import { cn } from '@/lib/utils';

const EXTRA_SETTINGS_LINKS: ReadonlyArray<{ path: string; labelKey: string }> = [
  { path: '/settings/privacy', labelKey: 'nav.privacy' },
  { path: '/settings/connections', labelKey: 'nav.connections' },
  { path: '/settings/api-keys', labelKey: 'nav.apiKeys' },
];

function normalizePath(rawUrl: string): string {
  const path = rawUrl.split('?')[0] ?? '/';
  const trimmed = path.replace(/\/+$/, '');
  return trimmed === '' ? '/' : trimmed;
}

export interface SettingsLayoutProps {
  children?: ReactNode;
}

export function SettingsLayout({ children }: SettingsLayoutProps) {
  const { page, sortedNavigation } = useShell();
  const { t } = useI18n();

  const links = [
    { href: '/settings/profile', label: t('nav.profile') },
    { href: '/settings/security', label: t('nav.security') },
    { href: '/settings/appearance', label: t('nav.appearance') },
  ];
  for (const extra of EXTRA_SETTINGS_LINKS) {
    const match = sortedNavigation.find((item) => normalizePath(item.href) === extra.path);
    if (match) {
      links.push({ href: match.href, label: t(extra.labelKey) });
    }
  }

  function isActive(href: string): boolean {
    const current = normalizePath(page.url ?? '/');
    const target = normalizePath(href);
    return current === target || current.startsWith(`${target}/`);
  }

  return (
    <AppLayout>
      <div className="mx-auto grid w-full max-w-4xl gap-6">
        <nav aria-label={t('app.settingsNavigation')} className="md:hidden">
          <ul className="flex flex-wrap gap-2">
            {links.map((link) => (
              <li key={link.href}>
                <Link
                  href={link.href}
                  aria-current={isActive(link.href) ? 'page' : undefined}
                  className={cn(
                    'flex min-h-10 items-center rounded-full border px-3.5 py-2 text-sm font-medium transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background',
                    isActive(link.href)
                      ? 'border-primary/30 bg-primary/10 text-primary'
                      : 'border-border bg-background text-muted-foreground hover:bg-accent hover:text-accent-foreground',
                  )}
                >
                  {link.label}
                </Link>
              </li>
            ))}
          </ul>
        </nav>

        <div className="min-w-0">{children}</div>
      </div>
    </AppLayout>
  );
}

export default SettingsLayout;
