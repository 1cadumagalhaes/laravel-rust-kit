<script setup lang="ts">
import { computed, type Component } from 'vue';
import { Head, Link } from '@inertiajs/vue3';
import {
  ArrowLeft,
  CircleAlert,
  Clock,
  FileQuestion,
  Gauge,
  Home,
  LayoutDashboard,
  Lock,
  LogIn,
  RefreshCw,
  ServerCrash,
  ShieldBan,
  Wrench,
} from 'lucide-vue-next';
import AppLayout from '@/layouts/AppLayout.vue';
import AuthLayout from '@/layouts/AuthLayout.vue';
import Button from '@/components/ui/Button.vue';
import { useI18n } from '@/composables/useI18n';
import { useShell } from '@/composables/useShell';
import type { ErrorPageProps } from '@/types/pages';

interface ErrorMetadata {
  icon: Component;
  labelKey: string;
  titleKey: string;
  descriptionKey: string;
}

const props = defineProps<ErrorPageProps>();

const { page, user } = useShell();
const { t } = useI18n();

const statusCode = computed<number>(() => props.error?.status ?? props.status ?? 500);

const metadata = computed<ErrorMetadata>(() => {
  switch (statusCode.value) {
    case 401:
      return {
        icon: Lock,
        labelKey: 'error.401.label',
        titleKey: 'error.401.title',
        descriptionKey: 'error.401.description',
      };
    case 403:
      return {
        icon: ShieldBan,
        labelKey: 'error.403.label',
        titleKey: 'error.403.title',
        descriptionKey: 'error.403.description',
      };
    case 404:
      return {
        icon: FileQuestion,
        labelKey: 'error.404.label',
        titleKey: 'error.404.title',
        descriptionKey: 'error.404.description',
      };
    case 419:
      return {
        icon: Clock,
        labelKey: 'error.419.label',
        titleKey: 'error.419.title',
        descriptionKey: 'error.419.description',
      };
    case 429:
      return {
        icon: Gauge,
        labelKey: 'error.429.label',
        titleKey: 'error.429.title',
        descriptionKey: 'error.429.description',
      };
    case 500:
      return {
        icon: ServerCrash,
        labelKey: 'error.500.label',
        titleKey: 'error.500.title',
        descriptionKey: 'error.500.description',
      };
    case 503:
      return {
        icon: Wrench,
        labelKey: 'error.503.label',
        titleKey: 'error.503.title',
        descriptionKey: 'error.503.description',
      };
    default:
      return {
        icon: CircleAlert,
        labelKey: 'error.generic.label',
        titleKey: 'error.generic.title',
        descriptionKey: 'error.generic.description',
      };
  }
});

const statusLabel = computed(() => t(metadata.value.labelKey));
const headline = computed(() => t(metadata.value.titleKey));
const description = computed(() => t(metadata.value.descriptionKey));
const requestedPath = computed(() => (page.url ?? '/').split('?')[0] || '/');

const primaryAction = computed<'reload' | 'login' | 'dashboard' | 'home'>(() => {
  if (statusCode.value === 401 && !user.value) {
    return 'login';
  }
  if (
    statusCode.value === 419 ||
    statusCode.value === 429 ||
    statusCode.value === 500 ||
    statusCode.value === 503
  ) {
    return 'reload';
  }
  if (user.value) {
    return 'dashboard';
  }
  return statusCode.value === 403 ? 'login' : 'home';
});

const primaryLinkClass =
  'inline-flex min-h-10 items-center justify-center gap-2 whitespace-nowrap rounded-md bg-primary px-4 py-2 text-sm font-medium text-primary-foreground transition-colors hover:bg-primary/90 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background';

function reloadPage(): void {
  if (typeof window !== 'undefined') {
    window.location.reload();
  }
}

function goBack(): void {
  if (typeof window === 'undefined') {
    return;
  }
  if (window.history.length > 1) {
    window.history.back();
  } else {
    window.location.assign(user.value ? '/dashboard' : '/');
  }
}
</script>

<template>
  <component :is="user ? AppLayout : AuthLayout">
    <Head :title="`${statusCode} · ${statusLabel}`" />

    <div :class="user ? 'mx-auto max-w-lg py-10 sm:py-16' : 'py-4'">
      <div class="grid justify-items-center gap-4 text-center">
        <p
          class="inline-flex items-center gap-1.5 text-xs font-medium tabular-nums text-muted-foreground"
        >
          <component :is="metadata.icon" class="size-3.5 shrink-0" aria-hidden="true" />
          <span>{{ statusCode }} · {{ statusLabel }}</span>
        </p>

        <div class="grid gap-2">
          <h1 class="text-2xl font-semibold tracking-tight text-foreground">
            {{ headline }}
          </h1>
          <p class="mx-auto max-w-md text-sm leading-relaxed text-muted-foreground">
            {{ description }}
          </p>
        </div>

        <div class="mt-1 flex flex-wrap items-center justify-center gap-2.5">
          <Button v-if="primaryAction === 'reload'" @click="reloadPage">
            <RefreshCw class="size-4" aria-hidden="true" />
            {{ t('error.reload') }}
          </Button>
          <Link v-else-if="primaryAction === 'login'" href="/login" :class="primaryLinkClass">
            <LogIn class="size-4" aria-hidden="true" />
            {{ t('error.signIn') }}
          </Link>
          <Link v-else-if="primaryAction === 'dashboard'" href="/dashboard" :class="primaryLinkClass">
            <LayoutDashboard class="size-4" aria-hidden="true" />
            {{ t('error.goToDashboard') }}
          </Link>
          <Link v-else href="/" :class="primaryLinkClass">
            <Home class="size-4" aria-hidden="true" />
            {{ t('error.goHome') }}
          </Link>

          <Button variant="outline" @click="goBack">
            <ArrowLeft class="size-4" aria-hidden="true" />
            {{ t('error.goBack') }}
          </Button>
        </div>

        <details
          class="mt-2 w-full max-w-md rounded-lg border border-border/60 bg-surface-subtle/50 px-3 py-2 text-start text-xs text-muted-foreground"
        >
          <summary
            class="cursor-pointer select-none rounded-sm py-0.5 font-medium focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
          >
            {{ t('error.details') }}
          </summary>
          <p class="mt-2 text-[11px] font-medium text-muted-foreground">
            {{ t('error.requestedPath') }}
          </p>
          <code class="mt-0.5 block break-all font-mono text-xs text-foreground">
            {{ requestedPath }}
          </code>
        </details>
      </div>
    </div>
  </component>
</template>
