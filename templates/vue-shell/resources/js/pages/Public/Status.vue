<script setup lang="ts">
import { computed, ref, type Component } from 'vue';
import { Head, Link, router } from '@inertiajs/vue3';
import {
  Activity,
  CheckCircle2,
  Database,
  Mail,
  RefreshCw,
  Server,
  TriangleAlert,
  Zap,
} from 'lucide-vue-next';
import Badge from '@/components/ui/Badge.vue';
import Button from '@/components/ui/Button.vue';
import Card from '@/components/ui/Card.vue';
import CardContent from '@/components/ui/CardContent.vue';
import CardHeader from '@/components/ui/CardHeader.vue';
import CardTitle from '@/components/ui/CardTitle.vue';
import PublicLayout from '@/layouts/PublicLayout.vue';
import { useI18n } from '@/composables/useI18n';
import type { StatusComponentDto, StatusPageProps } from '@/types/pages';

const props = defineProps<StatusPageProps>();

const { t, formatDate } = useI18n();

const refreshing = ref(false);

const isOperational = computed(() => props.overall === 'operational');

const formattedCheckedAt = computed(() => formatDate(props.checkedAt) || props.checkedAt);

const COMPONENT_ICONS: Readonly<Record<string, Component>> = {
  app: Server,
  database: Database,
  cache: Zap,
  mail: Mail,
};

const KNOWN_COMPONENT_LABEL_KEYS: Readonly<Record<string, string>> = {
  app: 'public.status.component.app',
  database: 'public.status.component.database',
  cache: 'public.status.component.cache',
  mail: 'public.status.component.mail',
};

function componentIcon(key: string): Component {
  return COMPONENT_ICONS[key] ?? Activity;
}

function componentLabel(component: StatusComponentDto): string {
  const labelKey = KNOWN_COMPONENT_LABEL_KEYS[component.key];
  return labelKey ? t(labelKey) : component.label;
}

function refreshStatus(): void {
  if (refreshing.value) {
    return;
  }
  router.reload({
    preserveScroll: true,
    onStart: () => {
      refreshing.value = true;
    },
    onFinish: () => {
      refreshing.value = false;
    },
  });
}

const actionLinkClass =
  'inline-flex min-h-10 items-center justify-center rounded-md border border-input bg-background px-4 py-2 text-sm font-medium text-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-card';
</script>

<template>
  <Head :title="t('public.status.title')" />

  <PublicLayout :app-name="props.appName" max-width="4xl">
    <div class="grid gap-8">
      <Card>
        <CardContent class="grid gap-5 pt-6 sm:flex sm:items-start sm:justify-between">
          <div class="flex items-start gap-4">
            <span
              :class="
                isOperational
                  ? 'bg-success/15 text-success'
                  : 'bg-warning/15 text-warning'
              "
              class="mt-0.5 flex size-11 shrink-0 items-center justify-center rounded-xl"
              aria-hidden="true"
            >
              <CheckCircle2 v-if="isOperational" class="size-6" />
              <TriangleAlert v-else class="size-6" />
            </span>

            <div class="grid gap-2">
              <div class="flex flex-wrap items-center gap-2">
                <p class="text-xs font-medium uppercase tracking-wide text-muted-foreground">
                  {{ t('public.status.title') }}
                </p>
                <Badge v-if="isOperational" variant="success">
                  <CheckCircle2 class="size-3.5 shrink-0" aria-hidden="true" />
                  {{ t('public.status.badge.operational') }}
                </Badge>
                <Badge v-else variant="warning">
                  <TriangleAlert class="size-3.5 shrink-0" aria-hidden="true" />
                  {{ t('public.status.badge.degraded') }}
                </Badge>
              </div>

              <h1 class="text-2xl font-semibold tracking-tight text-foreground sm:text-3xl">
                {{
                  isOperational
                    ? t('public.status.overall.operational')
                    : t('public.status.overall.degraded')
                }}
              </h1>

              <p class="text-sm text-muted-foreground">
                {{
                  isOperational
                    ? t('public.status.headline.operational')
                    : t('public.status.headline.degraded')
                }}
              </p>

              <p class="text-xs text-muted-foreground tabular-nums">
                {{ t('public.status.checkedAt', { timestamp: formattedCheckedAt }) }}
              </p>
            </div>
          </div>

          <div class="flex shrink-0 items-center">
            <Button
              variant="outline"
              size="sm"
              :disabled="refreshing"
              :aria-busy="refreshing"
              @click="refreshStatus"
            >
              <RefreshCw
                :class="refreshing ? 'animate-spin' : ''"
                class="size-4 shrink-0"
                aria-hidden="true"
              />
              {{ refreshing ? t('public.status.refreshing') : t('public.status.refresh') }}
            </Button>
          </div>
        </CardContent>
      </Card>

      <section aria-labelledby="status-components-heading" class="grid gap-4">
        <div class="grid gap-1">
          <h2 id="status-components-heading" class="text-lg font-semibold tracking-tight">
            {{ t('public.status.componentsHeading') }}
          </h2>
          <p class="text-sm text-muted-foreground">
            {{ t('public.status.subtitle') }}
          </p>
        </div>

        <div class="grid gap-4 sm:grid-cols-2">
          <Card v-for="component in props.components" :key="component.key">
            <CardHeader class="flex-row items-center justify-between gap-3 space-y-0 pb-3">
              <div class="flex min-w-0 items-center gap-2.5">
                <span
                  class="flex size-8 shrink-0 items-center justify-center rounded-lg bg-muted text-muted-foreground"
                  aria-hidden="true"
                >
                  <component :is="componentIcon(component.key)" class="size-4" />
                </span>
                <CardTitle as="h3" class="truncate text-base">
                  {{ componentLabel(component) }}
                </CardTitle>
              </div>

              <Badge
                v-if="component.status === 'operational'"
                variant="success"
                class="shrink-0"
              >
                <CheckCircle2 class="size-3.5 shrink-0" aria-hidden="true" />
                {{ t('public.status.badge.operational') }}
              </Badge>
              <Badge v-else variant="warning" class="shrink-0">
                <TriangleAlert class="size-3.5 shrink-0" aria-hidden="true" />
                {{ t('public.status.badge.degraded') }}
              </Badge>
            </CardHeader>

            <CardContent>
              <p class="text-sm leading-relaxed text-muted-foreground">
                {{ component.summary }}
              </p>
            </CardContent>
          </Card>
        </div>
      </section>

      <Card>
        <CardContent class="flex flex-wrap items-center justify-between gap-4 pt-6">
          <p class="text-sm text-muted-foreground">
            {{ t('public.status.jsonHint') }}
          </p>
          <div class="flex flex-wrap items-center gap-3">
            <a href="/status?format=json" :class="actionLinkClass">
              {{ t('public.status.jsonLink') }}
            </a>
            <Link href="/contact" :class="actionLinkClass">
              {{ t('public.status.contactSupport') }}
            </Link>
          </div>
        </CardContent>
      </Card>
    </div>
  </PublicLayout>
</template>
