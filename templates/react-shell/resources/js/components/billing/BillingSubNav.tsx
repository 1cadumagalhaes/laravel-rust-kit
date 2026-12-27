import { Link, usePage } from '@inertiajs/react';
import { useI18n } from '@/hooks/useI18n';
import { cn } from '@/lib/utils';

interface BillingNavItem {
  href: string;
  labelKey: string;
  exact?: boolean;
}

const BILLING_NAV_ITEMS: readonly BillingNavItem[] = [
  { href: '/billing/plans', labelKey: 'billing.rcd.subNav.plans' },
  { href: '/billing/subscription', labelKey: 'billing.rcd.subNav.subscription' },
  { href: '/billing/payments', labelKey: 'billing.rcd.subNav.payments' },
  { href: '/billing', labelKey: 'billing.rcd.subNav.overview', exact: true },
];

function normalizePath(rawUrl: string): string {
  const withoutHash = rawUrl.split('#')[0] ?? '/';
  const path = withoutHash.split('?')[0] ?? '/';
  const trimmed = path.replace(/\/+$/, '');
  return trimmed === '' ? '/' : trimmed;
}

export function BillingSubNav() {
  const page = usePage();
  const { t } = useI18n();
  const currentPath = normalizePath(page.url ?? '/');

  function isActive(item: BillingNavItem): boolean {
    if (item.exact) {
      return currentPath === item.href;
    }
    return currentPath === item.href || currentPath.startsWith(`${item.href}/`);
  }

  return (
    <nav
      aria-label={t('billing.rcd.subNavAria')}
      className="flex items-center gap-1 overflow-x-auto border-b border-border"
    >
      {BILLING_NAV_ITEMS.map((item) => {
        const active = isActive(item);
        return (
          <Link
            key={item.href}
            href={item.href}
            aria-current={active ? 'page' : undefined}
            className={cn(
              'inline-flex min-h-10 shrink-0 items-center whitespace-nowrap border-b-2 px-3 text-sm transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-inset',
              active
                ? 'border-primary font-semibold text-foreground'
                : 'border-transparent font-medium text-muted-foreground hover:border-border hover:text-foreground',
            )}
          >
            {t(item.labelKey)}
          </Link>
        );
      })}
    </nav>
  );
}

export default BillingSubNav;
