<script lang="ts">
import { registerMessages } from '@/lib/i18n';
import { billingRcdEnMessages, billingRcdPtBrMessages } from '@/lib/i18n-billing-rcd';

registerMessages('en', { ...billingRcdEnMessages });
registerMessages('pt-BR', { ...billingRcdPtBrMessages });
</script>

<script setup lang="ts">
import { computed } from 'vue';
import { Link, usePage } from '@inertiajs/vue3';
import { useI18n } from '@/composables/useI18n';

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

const page = usePage();
const { t } = useI18n();

function normalizePath(rawUrl: string): string {
  const withoutHash = rawUrl.split('#')[0] ?? '/';
  const path = withoutHash.split('?')[0] ?? '/';
  const trimmed = path.replace(/\/+$/, '');
  return trimmed === '' ? '/' : trimmed;
}

const currentPath = computed(() => normalizePath(page.url ?? '/'));

function isActive(item: BillingNavItem): boolean {
  if (item.exact) {
    return currentPath.value === item.href;
  }
  return currentPath.value === item.href || currentPath.value.startsWith(`${item.href}/`);
}
</script>

<template>
  <nav
    :aria-label="t('billing.rcd.subNavAria')"
    class="flex items-center gap-1 overflow-x-auto border-b border-border"
  >
    <Link
      v-for="item in BILLING_NAV_ITEMS"
      :key="item.href"
      :href="item.href"
      :aria-current="isActive(item) ? 'page' : undefined"
      class="inline-flex min-h-10 shrink-0 items-center whitespace-nowrap border-b-2 px-3 text-sm transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-inset"
      :class="
        isActive(item)
          ? 'border-primary font-semibold text-foreground'
          : 'border-transparent font-medium text-muted-foreground hover:border-border hover:text-foreground'
      "
    >
      {{ t(item.labelKey) }}
    </Link>
  </nav>
</template>
