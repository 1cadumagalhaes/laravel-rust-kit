<script setup lang="ts">
import { computed, onUnmounted, watch } from 'vue';
import { Link } from '@inertiajs/vue3';
import { Bell, ChevronRight, ExternalLink, X } from 'lucide-vue-next';
import AppSidebar from '@/components/shell/AppSidebar.vue';
import ConsentBanner from '@/components/privacy/ConsentBanner.vue';
import FlashBanner from '@/components/shell/FlashBanner.vue';
import PullToRefresh from '@/components/shell/PullToRefresh.vue';
import ChatWidget from '@/components/chat/ChatWidget.vue';
import { useI18n } from '@/composables/useI18n';
import { useShell } from '@/composables/useShell';

const props = withDefaults(
  defineProps<{ maxWidth?: '5xl' | '6xl' | '7xl' | 'full' }>(),
  { maxWidth: '5xl' },
);

const MAX_WIDTH_CLASS: Record<'5xl' | '6xl' | '7xl' | 'full', string> = {
  '5xl': 'max-w-5xl',
  '6xl': 'max-w-6xl',
  '7xl': 'max-w-[1440px]',
  full: 'max-w-none',
};

const maxWidthClass = computed(() => MAX_WIDTH_CLASS[props.maxWidth]);

const { t } = useI18n();
const { page, user, activeToast, dismissToast } = useShell();

const showChatWidget = computed(() => {
  if (!user.value) {
    return false;
  }
  const cleanPath = (page.url ?? '/').split('?')[0]?.split('#')[0] ?? '/';
  return cleanPath !== '/chat' && !cleanPath.startsWith('/chat/');
});

/** A live toast must never stay on top of bottom-right content forever. */
const TOAST_AUTO_DISMISS_MS = 8000;

let toastTimer: number | null = null;

function clearToastTimer(): void {
  if (toastTimer !== null && typeof window !== 'undefined') {
    window.clearTimeout(toastTimer);
  }

  toastTimer = null;
}

watch(
  activeToast,
  (toast) => {
    clearToastTimer();

    if (toast === null || typeof window === 'undefined') {
      return;
    }

    toastTimer = window.setTimeout(() => {
      toastTimer = null;
      dismissToast();
    }, TOAST_AUTO_DISMISS_MS);
  },
  { immediate: true },
);

onUnmounted(clearToastTimer);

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

const toastHref = computed(() => safeToastUrl(activeToast.value?.actionUrl));
const isExternalToastHref = computed(
  () => toastHref.value.startsWith('http://') || toastHref.value.startsWith('https://'),
);
</script>

<template>
  <div class="flex min-h-dvh flex-col bg-sidebar text-foreground md:flex-row">
    <a class="skip-link" href="#main-content">{{ t('app.skipToContent') }}</a>

    <AppSidebar />

    <div class="flex min-w-0 flex-1 flex-col md:p-2 md:ps-0">
      <div
        class="flex min-h-0 flex-1 flex-col bg-background md:rounded-xl md:border md:border-sidebar-border/80 md:shadow-2xs"
      >
        <PullToRefresh />
        <FlashBanner class="mx-4 mt-4 sm:mx-6" />

        <main
          id="main-content"
          tabindex="-1"
          class="flex-1 px-4 py-6 focus-visible:outline-none sm:px-6 lg:px-8"
        >
          <div :class="['mx-auto w-full', maxWidthClass]">
            <slot />
          </div>
        </main>
      </div>
    </div>

    <Transition
      enter-active-class="transition-opacity duration-200 ease-out"
      enter-from-class="opacity-0"
      enter-to-class="opacity-100"
      leave-active-class="transition-opacity duration-150 ease-in"
      leave-from-class="opacity-100"
      leave-to-class="opacity-0"
    >
      <div
        v-if="activeToast"
        role="status"
        aria-live="polite"
        :aria-label="t('notifications.toast.regionLabel')"
        class="fixed end-4 bottom-4 z-50 w-[min(24rem,calc(100vw-2rem))] rounded-xl border border-primary/30 bg-card p-4 text-card-foreground shadow-lg"
      >
        <div class="flex items-start gap-3">
          <span
            class="mt-0.5 flex size-8 shrink-0 items-center justify-center rounded-lg bg-primary/10 text-primary"
            aria-hidden="true"
          >
            <Bell class="size-4" />
          </span>

          <div class="grid min-w-0 flex-1 gap-1">
            <p class="text-sm font-semibold leading-snug text-foreground">
              {{ activeToast.title || t('notifications.toast.newTitle') }}
            </p>
            <p v-if="activeToast.body" class="line-clamp-2 text-xs leading-relaxed text-muted-foreground">
              {{ activeToast.body }}
            </p>
            <div class="pt-1">
              <a
                v-if="isExternalToastHref"
                :href="toastHref"
                target="_blank"
                rel="noopener noreferrer"
                class="inline-flex min-h-8 items-center gap-1 rounded text-xs font-medium text-primary underline-offset-4 hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
                @click="dismissToast()"
              >
                {{ t('notifications.toast.open') }}
                <ExternalLink class="size-3.5" aria-hidden="true" />
              </a>
              <Link
                v-else
                :href="toastHref"
                class="inline-flex min-h-8 items-center gap-1 rounded text-xs font-medium text-primary underline-offset-4 hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
                @click="dismissToast()"
              >
                {{ t('notifications.toast.open') }}
                <ChevronRight class="size-3.5" aria-hidden="true" />
              </Link>
            </div>
          </div>

          <button
            type="button"
            class="-me-1.5 -mt-1.5 inline-flex min-h-10 min-w-10 shrink-0 items-center justify-center rounded-lg text-muted-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
            :aria-label="t('notifications.toast.dismiss')"
            @click="dismissToast()"
          >
            <X class="size-4" aria-hidden="true" />
          </button>
        </div>
      </div>
    </Transition>

    <ChatWidget v-if="showChatWidget" />
    <ConsentBanner />
  </div>
</template>
