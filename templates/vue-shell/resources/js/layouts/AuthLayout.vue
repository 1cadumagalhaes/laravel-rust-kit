<script setup lang="ts">
import { computed } from 'vue';
import { Link } from '@inertiajs/vue3';
import { Moon, Sun } from 'lucide-vue-next';
import ConsentBanner from '@/components/privacy/ConsentBanner.vue';
import FlashBanner from '@/components/shell/FlashBanner.vue';
import Button from '@/components/ui/Button.vue';
import { useI18n } from '@/composables/useI18n';
import { useShell } from '@/composables/useShell';
import { useTheme } from '@/composables/useTheme';

const { shell } = useShell();
const { t } = useI18n();
const { resolvedTheme, toggleTheme } = useTheme();

const brandInitial = computed(() => {
  const letter = shell.value.appName.trim().charAt(0);
  return letter === '' ? 'K' : letter.toUpperCase();
});

const themeToggleLabel = computed(() =>
  resolvedTheme.value === 'dark' ? t('common.theme.light') : t('common.theme.dark'),
);
</script>

<template>
  <div class="flex min-h-dvh flex-col bg-background text-foreground">
    <a class="skip-link" href="#main-content">{{ t('app.skipToContent') }}</a>

    <header class="flex items-center justify-between gap-3 px-4 py-4 sm:px-6">
      <Link
        href="/"
        class="inline-flex min-h-10 items-center gap-2 rounded-md px-1 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
      >
        <span
          class="flex size-9 items-center justify-center rounded-lg bg-primary text-base font-semibold text-primary-foreground"
          aria-hidden="true"
        >
          {{ brandInitial }}
        </span>
        <span class="text-base font-semibold tracking-tight">{{ shell.appName }}</span>
      </Link>

      <Button
        variant="ghost"
        size="icon"
        :aria-label="t('common.theme.toggle')"
        :title="themeToggleLabel"
        @click="toggleTheme"
      >
        <Moon v-if="resolvedTheme === 'dark'" class="size-5" aria-hidden="true" />
        <Sun v-else class="size-5" aria-hidden="true" />
      </Button>
    </header>

    <FlashBanner class="mx-4 mb-2 sm:mx-auto sm:w-full sm:max-w-md" />

    <main
      id="main-content"
      tabindex="-1"
      class="flex flex-1 items-start justify-center px-4 pb-12 pt-2 focus-visible:outline-none sm:items-center sm:px-6 sm:pt-6"
    >
      <div class="w-full max-w-md">
        <slot />
      </div>
    </main>

    <footer class="border-t border-border/70 px-4 py-4 sm:px-6">
      <nav
        :aria-label="t('public.layout.footerLabel')"
        class="mx-auto flex max-w-4xl flex-wrap items-center justify-center gap-x-4 gap-y-1 text-xs text-muted-foreground"
      >
        <Link
          href="/terms"
          class="inline-flex min-h-8 items-center rounded-sm transition-colors hover:text-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
        >
          {{ t('public.layout.terms') }}
        </Link>
        <Link
          href="/privacy"
          class="inline-flex min-h-8 items-center rounded-sm transition-colors hover:text-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
        >
          {{ t('public.layout.privacy') }}
        </Link>
        <Link
          href="/contact"
          class="inline-flex min-h-8 items-center rounded-sm transition-colors hover:text-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
        >
          {{ t('public.layout.contact') }}
        </Link>
        <Link
          href="/status"
          class="inline-flex min-h-8 items-center rounded-sm transition-colors hover:text-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
        >
          {{ t('public.layout.status') }}
        </Link>
        <Link
          href="/checkout/public"
          class="inline-flex min-h-8 items-center rounded-sm transition-colors hover:text-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
        >
          {{ t('public.layout.checkout') }}
        </Link>
      </nav>
    </footer>

    <ConsentBanner />
  </div>
</template>
