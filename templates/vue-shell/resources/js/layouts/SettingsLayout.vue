<script setup lang="ts">
import { computed } from 'vue';
import { Link } from '@inertiajs/vue3';
import AppLayout from '@/layouts/AppLayout.vue';
import { useI18n } from '@/composables/useI18n';
import { useShell } from '@/composables/useShell';
import { cn } from '@/lib/utils';

const { page } = useShell();
const { t } = useI18n();

const links = computed(() => [
  { href: '/settings/profile', label: t('nav.profile') },
  { href: '/settings/security', label: t('nav.security') },
  { href: '/settings/appearance', label: t('nav.appearance') },
]);

function normalizePath(rawUrl: string): string {
  const path = rawUrl.split('?')[0] ?? '/';
  const trimmed = path.replace(/\/+$/, '');
  return trimmed === '' ? '/' : trimmed;
}

function isActive(href: string): boolean {
  const current = normalizePath(page.url ?? '/');
  const target = normalizePath(href);
  return current === target || current.startsWith(`${target}/`);
}
</script>

<template>
  <AppLayout>
    <div class="grid gap-6 lg:grid-cols-[13rem_minmax(0,1fr)] lg:gap-8">
      <nav :aria-label="t('app.settingsNavigation')" class="lg:sticky lg:top-24 lg:self-start">
        <ul class="flex flex-wrap gap-2 lg:flex-col lg:gap-1">
          <li v-for="link in links" :key="link.href">
            <Link
              :href="link.href"
              :aria-current="isActive(link.href) ? 'page' : undefined"
              :class="
                cn(
                  'flex min-h-10 items-center rounded-md px-3 py-2 text-sm font-medium transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background',
                  isActive(link.href)
                    ? 'bg-primary/10 text-primary'
                    : 'text-muted-foreground hover:bg-accent hover:text-accent-foreground',
                )
              "
            >
              {{ link.label }}
            </Link>
          </li>
        </ul>
      </nav>

      <div class="min-w-0">
        <slot />
      </div>
    </div>
  </AppLayout>
</template>
