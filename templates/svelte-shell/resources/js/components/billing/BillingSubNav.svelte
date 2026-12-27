<script lang="ts">
  import { Link } from '@inertiajs/svelte';
  import { registerMessages } from '@/lib/i18n';
  import { billingRcdEnMessages, billingRcdPtBrMessages } from '@/lib/i18n-billing-rcd';
  import { useI18n } from '@/lib/i18n.svelte';
  import { useShell } from '@/lib/shell.svelte';

  registerMessages('en', { ...billingRcdEnMessages });
  registerMessages('pt-BR', { ...billingRcdPtBrMessages });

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

  const shell = useShell();
  const i18n = useI18n();
  const t = i18n.t;

  function normalizePath(rawUrl: string): string {
    const withoutHash = rawUrl.split('#')[0] ?? '/';
    const path = withoutHash.split('?')[0] ?? '/';
    const trimmed = path.replace(/\/+$/, '');
    return trimmed === '' ? '/' : trimmed;
  }

  const currentPath = $derived(normalizePath(shell.url));

  function isActive(item: BillingNavItem): boolean {
    if (item.exact) {
      return currentPath === item.href;
    }
    return currentPath === item.href || currentPath.startsWith(`${item.href}/`);
  }
</script>

<nav
  aria-label={t('billing.rcd.subNavAria')}
  class="flex items-center gap-1 overflow-x-auto border-b border-border"
>
  {#each BILLING_NAV_ITEMS as item (item.href)}
    {const active = $derived(isActive(item))}
    <Link
      href={item.href}
      aria-current={active ? 'page' : undefined}
      class="inline-flex min-h-10 shrink-0 items-center whitespace-nowrap border-b-2 px-3 text-sm transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-inset {active
        ? 'border-primary font-semibold text-foreground'
        : 'border-transparent font-medium text-muted-foreground hover:border-border hover:text-foreground'}"
    >
      {t(item.labelKey)}
    </Link>
  {/each}
</nav>
