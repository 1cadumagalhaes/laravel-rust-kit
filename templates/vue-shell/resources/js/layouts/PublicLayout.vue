<script setup lang="ts">
import { computed } from 'vue';
import { Link } from '@inertiajs/vue3';
import { Lock, Moon, Sun } from 'lucide-vue-next';
import ConsentBanner from '@/components/privacy/ConsentBanner.vue';
import FlashBanner from '@/components/shell/FlashBanner.vue';
import PullToRefresh from '@/components/shell/PullToRefresh.vue';
import Button from '@/components/ui/Button.vue';
import { useI18n } from '@/composables/useI18n';
import { useShell } from '@/composables/useShell';
import { useTheme } from '@/composables/useTheme';
import { cn } from '@/lib/utils';

type PublicMaxWidth = 'md' | 'lg' | '2xl' | '4xl' | '5xl' | '6xl';

const MAX_WIDTH_CLASSES: Readonly<Record<PublicMaxWidth, string>> = {
  md: 'max-w-md',
  lg: 'max-w-lg',
  '2xl': 'max-w-2xl',
  '4xl': 'max-w-4xl',
  '5xl': 'max-w-5xl',
  '6xl': 'max-w-6xl',
};

const props = withDefaults(
  defineProps<{
    appName?: string;
    maxWidth?: PublicMaxWidth;
    checkoutMode?: boolean;
  }>(),
  {
    appName: undefined,
    maxWidth: '4xl',
    checkoutMode: false,
  },
);

const { shell, user, registrationEnabled } = useShell();
const { locale, t, setLocaleOverride } = useI18n();
const { resolvedTheme, toggleTheme } = useTheme();

const displayAppName = computed(
  () => props.appName?.trim() || shell.value.appName?.trim() || 'App',
);

const brandInitial = computed(() => {
  const letter = displayAppName.value.charAt(0);
  return letter === '' ? 'A' : letter.toUpperCase();
});

const containerClass = computed(() => cn('mx-auto w-full', MAX_WIDTH_CLASSES[props.maxWidth]));

const themeToggleLabel = computed(() =>
  resolvedTheme.value === 'dark' ? t('common.theme.light') : t('common.theme.dark'),
);

function isLocaleActive(tag: string): boolean {
  return locale.value.locale.trim().replace(/_/g, '-').toLowerCase() === tag.toLowerCase();
}

const navLinkClass =
  'inline-flex min-h-9 items-center justify-center rounded-md px-3 text-sm font-medium text-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background';
const primaryLinkClass =
  'inline-flex min-h-9 items-center justify-center rounded-md bg-primary px-3 text-sm font-medium text-primary-foreground transition-colors hover:bg-primary/90 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background';
const footerLinkClass =
  'inline-flex min-h-9 items-center rounded-sm text-xs font-medium text-muted-foreground transition-colors hover:text-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background';
</script>

<template>
  <div class="flex min-h-dvh flex-col bg-background text-foreground">
    <PullToRefresh />
    <a class="skip-link" href="#main-content">{{ t('app.skipToContent') }}</a>

    <header class="border-b border-border/70 bg-background/95">
      <div
        :class="
          cn(containerClass, 'flex flex-wrap items-center justify-between gap-3 px-4 py-3 sm:px-6')
        "
      >
        <Link
          href="/"
          class="inline-flex min-h-10 min-w-0 items-center gap-2 rounded-md px-1 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
        >
          <span
            class="flex size-8 shrink-0 items-center justify-center rounded-lg bg-primary text-sm font-semibold text-primary-foreground"
            aria-hidden="true"
          >
            {{ brandInitial }}
          </span>
          <span class="truncate text-sm font-semibold tracking-tight sm:text-base">
            {{ displayAppName }}
          </span>
        </Link>

        <div class="flex flex-wrap items-center gap-1.5 sm:gap-2">
          <span
            v-if="props.checkoutMode"
            class="inline-flex min-h-8 items-center gap-1.5 rounded-full border border-border/80 bg-muted/50 px-2.5 text-xs font-medium text-muted-foreground"
          >
            <Lock class="size-3.5 shrink-0 text-success" aria-hidden="true" />
            <span>{{ t('public.checkout.v2.secureHeaderBadge') }}</span>
          </span>

          <div
            role="group"
            :aria-label="t('public.layout.localeLabel')"
            class="inline-flex items-center rounded-md border border-border bg-muted/40 p-0.5"
          >
            <button
              type="button"
              :aria-pressed="isLocaleActive('en')"
              :class="
                cn(
                  'inline-flex min-h-8 items-center justify-center rounded px-2 text-xs font-medium transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring',
                  isLocaleActive('en')
                    ? 'bg-background text-foreground shadow-2xs'
                    : 'text-muted-foreground hover:text-foreground',
                )
              "
              @click="setLocaleOverride('en')"
            >
              EN
            </button>
            <button
              type="button"
              :aria-pressed="isLocaleActive('pt-BR')"
              :class="
                cn(
                  'inline-flex min-h-8 items-center justify-center rounded px-2 text-xs font-medium transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring',
                  isLocaleActive('pt-BR')
                    ? 'bg-background text-foreground shadow-2xs'
                    : 'text-muted-foreground hover:text-foreground',
                )
              "
              @click="setLocaleOverride('pt-BR')"
            >
              PT-BR
            </button>
          </div>

          <Button
            variant="ghost"
            size="icon"
            :aria-label="t('common.theme.toggle')"
            :title="themeToggleLabel"
            @click="toggleTheme"
          >
            <Moon v-if="resolvedTheme === 'dark'" class="size-4" aria-hidden="true" />
            <Sun v-else class="size-4" aria-hidden="true" />
          </Button>

          <template v-if="!props.checkoutMode">
            <Link v-if="user" href="/dashboard" :class="primaryLinkClass">
              {{ t('public.layout.dashboard') }}
            </Link>
            <template v-else>
              <Link href="/login" :class="navLinkClass">
                {{ t('public.layout.signIn') }}
              </Link>
              <Link v-if="registrationEnabled" href="/register" :class="primaryLinkClass">
                {{ t('public.layout.register') }}
              </Link>
            </template>
          </template>
        </div>
      </div>
    </header>

    <div :class="cn(containerClass, 'px-4 pt-4 sm:px-6')">
      <FlashBanner />
    </div>

    <main
      id="main-content"
      tabindex="-1"
      class="flex-1 px-4 py-6 focus-visible:outline-none sm:px-6 sm:py-8"
    >
      <div :class="containerClass">
        <slot />
      </div>
    </main>

    <footer class="border-t border-border/70">
      <div
        :class="
          cn(
            containerClass,
            'flex flex-wrap items-center justify-between gap-3 px-4 py-5 sm:px-6',
          )
        "
      >
        <p class="text-xs text-muted-foreground">{{ displayAppName }}</p>
        <nav
          :aria-label="t('public.layout.footerLabel')"
          class="flex flex-wrap items-center gap-x-4 gap-y-1"
        >
          <Link href="/terms" :class="footerLinkClass">{{ t('public.layout.terms') }}</Link>
          <Link href="/privacy" :class="footerLinkClass">{{ t('public.layout.privacy') }}</Link>
          <template v-if="!props.checkoutMode">
            <Link href="/contact" :class="footerLinkClass">{{ t('public.layout.contact') }}</Link>
            <Link href="/status" :class="footerLinkClass">{{ t('public.layout.status') }}</Link>
            <Link href="/checkout/public" :class="footerLinkClass">
              {{ t('public.layout.checkout') }}
            </Link>
          </template>
        </nav>
      </div>
    </footer>

    <ConsentBanner />
  </div>
</template>
