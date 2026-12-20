<script setup lang="ts">
import { computed, onUnmounted, ref } from 'vue';
import { Head, Link, router } from '@inertiajs/vue3';
import {
  Bell,
  Check,
  CheckCheck,
  ChevronRight,
  Clock,
  ExternalLink,
  Loader2,
  Send,
  SlidersHorizontal,
} from 'lucide-vue-next';
import Alert from '@/components/ui/Alert.vue';
import AlertDescription from '@/components/ui/AlertDescription.vue';
import Badge from '@/components/ui/Badge.vue';
import Button from '@/components/ui/Button.vue';
import Card from '@/components/ui/Card.vue';
import CardContent from '@/components/ui/CardContent.vue';
import CardDescription from '@/components/ui/CardDescription.vue';
import CardHeader from '@/components/ui/CardHeader.vue';
import CardTitle from '@/components/ui/CardTitle.vue';
import Label from '@/components/ui/Label.vue';
import Select from '@/components/ui/Select.vue';
import Tabs from '@/components/ui/Tabs.vue';
import AppLayout from '@/layouts/AppLayout.vue';
import { useI18n } from '@/composables/useI18n';
import {
  emitNotificationUpdated,
  scheduleTestNotification,
  triggerTestNotification,
  useShell,
} from '@/composables/useShell';
import type { SelectOption, TabItem } from '@/components/ui';
import type { NotificationsIndexPageProps } from '@/types/notifications';

const props = defineProps<NotificationsIndexPageProps>();
const { t, formatDate } = useI18n();
const { canSimulateNotifications } = useShell();

const simCategory = ref('system');
const simKind = ref('info');
const simSending = ref(false);
const simScheduled = ref(false);
let simScheduledTimer: number | null = null;
const simFeedback = ref<{ type: 'success' | 'error'; message: string } | null>(null);

const simCategoryOptions = computed<SelectOption[]>(() => [
  { value: 'system', label: t('notifications.simulator.category.system') },
  { value: 'billing', label: t('notifications.simulator.category.billing') },
  { value: 'security', label: t('notifications.simulator.category.security') },
  { value: 'team', label: t('notifications.simulator.category.team') },
]);

const simKindOptions = computed<SelectOption[]>(() => [
  { value: 'info', label: t('notifications.simulator.kind.info') },
  { value: 'success', label: t('notifications.simulator.kind.success') },
  { value: 'warning', label: t('notifications.simulator.kind.warning') },
  { value: 'billing', label: t('notifications.simulator.kind.billing') },
]);

async function sendTestNow(): Promise<void> {
  if (simSending.value) {
    return;
  }
  simSending.value = true;
  simFeedback.value = null;
  clearScheduledHint();
  try {
    await triggerTestNotification({ category: simCategory.value, kind: simKind.value });
    simFeedback.value = { type: 'success', message: t('notifications.simulator.sentSuccess') };
    applyFilters();
  } catch {
    simFeedback.value = { type: 'error', message: t('notifications.simulator.sendError') };
  } finally {
    simSending.value = false;
  }
}

function sendTestDelayed(): void {
  simFeedback.value = null;
  scheduleTestNotification({ category: simCategory.value, kind: simKind.value }, 3000);
  simScheduled.value = true;
  scheduleHintClear();
}

/**
 * The scheduled toast is still created by the module-level timer; only the UI
 * hint needs to expire, otherwise it would stay on screen forever.
 */
function clearScheduledHint(): void {
  if (simScheduledTimer !== null && typeof window !== 'undefined') {
    window.clearTimeout(simScheduledTimer);
  }

  simScheduledTimer = null;
  simScheduled.value = false;
}

function scheduleHintClear(): void {
  if (typeof window === 'undefined') {
    return;
  }

  if (simScheduledTimer !== null) {
    window.clearTimeout(simScheduledTimer);
  }

  simScheduledTimer = window.setTimeout(() => {
    simScheduledTimer = null;
    simScheduled.value = false;
  }, 3500);
}

onUnmounted(clearScheduledHint);

const ALL_CATEGORIES = '__all__';

function readInitialQuery(): { tab: string; category: string } {
  if (typeof window === 'undefined') {
    return { tab: 'all', category: ALL_CATEGORIES };
  }
  const params = new URLSearchParams(window.location.search);
  const unreadOnly = params.get('unread_only') ?? params.get('unreadOnly');
  const category = params.get('category');
  return {
    tab: unreadOnly === '1' || unreadOnly === 'true' ? 'unread' : 'all',
    category: category && category.trim() !== '' ? category : ALL_CATEGORIES,
  };
}

const initial = readInitialQuery();
const activeTab = ref(initial.tab);
const selectedCategory = ref(initial.category);
const pendingId = ref<string | null>(null);
const markingAll = ref(false);
const actionError = ref<string | null>(null);

const filterTabs = computed<TabItem[]>(() => [
  { value: 'all', label: t('notifications.filters.all') },
  {
    value: 'unread',
    label: t('notifications.filters.unreadWithCount', { count: props.meta.unreadCount }),
  },
]);

const categoryOptions = computed<SelectOption[]>(() => [
  { value: ALL_CATEGORIES, label: t('notifications.filters.allCategories') },
  ...props.categories.map((category) => ({
    value: category.key,
    label: category.label,
  })),
]);

const categoryLabelByKey = computed<Record<string, string>>(() => {
  const map: Record<string, string> = {};
  for (const category of props.categories) {
    map[category.key] = category.label;
  }
  return map;
});

function buildQuery(extra?: { cursor?: string | null }): Record<string, string> {
  const query: Record<string, string> = {};
  if (activeTab.value === 'unread') {
    query.unread_only = 'true';
  }
  if (selectedCategory.value !== ALL_CATEGORIES) {
    query.category = selectedCategory.value;
  }
  if (extra?.cursor) {
    query.cursor = extra.cursor;
  }
  return query;
}

function applyFilters(cursor?: string | null): void {
  actionError.value = null;
  router.get('/notifications', buildQuery({ cursor }), {
    preserveState: true,
    preserveScroll: true,
  });
}

function onTabChange(value: string | undefined): void {
  if (value !== 'all' && value !== 'unread') {
    return;
  }
  activeTab.value = value;
  applyFilters(null);
}

function onCategoryChange(value: string | undefined): void {
  if (!value) {
    return;
  }
  selectedCategory.value = value;
  applyFilters(null);
}

function markAsRead(id: string): void {
  if (!props.canManage) {
    return;
  }
  actionError.value = null;
  pendingId.value = id;
  router.post(
    `/notifications/${encodeURIComponent(id)}/read`,
    {},
    {
      preserveScroll: true,
      onSuccess: () => {
        emitNotificationUpdated();
        applyFilters();
      },
      onError: () => {
        actionError.value = t('notifications.errors.markRead');
      },
      onFinish: () => {
        pendingId.value = null;
      },
    },
  );
}

function markAllRead(): void {
  if (!props.canManage || props.meta.unreadCount === 0) {
    return;
  }
  actionError.value = null;
  markingAll.value = true;
  const payload =
    selectedCategory.value !== ALL_CATEGORIES
      ? { category: selectedCategory.value }
      : {};
  router.post('/notifications/read-all', payload, {
    preserveScroll: true,
    onSuccess: () => {
      emitNotificationUpdated();
      applyFilters();
    },
    onError: () => {
      actionError.value = t('notifications.errors.markAllRead');
    },
    onFinish: () => {
      markingAll.value = false;
    },
  });
}

function safeActionUrl(raw: string | null): string | null {
  if (!raw) {
    return null;
  }
  const trimmed = raw.trim();
  if (trimmed === '' || trimmed.includes('\\') || trimmed.startsWith('//')) {
    return null;
  }
  try {
    const origin = typeof window !== 'undefined' ? window.location.origin : 'http://localhost';
    const parsed = new URL(trimmed, origin);
    if (parsed.protocol !== 'http:' && parsed.protocol !== 'https:') {
      return null;
    }
    if (trimmed.startsWith('/')) {
      return parsed.origin === origin
        ? `${parsed.pathname}${parsed.search}${parsed.hash}`
        : null;
    }
    if (parsed.origin === origin && !/^[a-zA-Z][a-zA-Z0-9+.-]*:/.test(trimmed)) {
      return `${parsed.pathname}${parsed.search}${parsed.hash}`;
    }
    return parsed.toString();
  } catch {
    return null;
  }
}

function isExternalUrl(url: string): boolean {
  return url.startsWith('http://') || url.startsWith('https://');
}
</script>

<template>
  <AppLayout>
    <Head :title="t('notifications.title')" />

    <div class="flex flex-col gap-6">
      <header class="flex flex-col gap-3 sm:flex-row sm:items-start sm:justify-between">
        <div class="grid gap-1">
          <div class="flex flex-wrap items-center gap-2">
            <h1 class="text-2xl font-semibold tracking-tight">{{ t('notifications.title') }}</h1>
            <Badge
              :variant="props.meta.unreadCount > 0 ? 'default' : 'secondary'"
              class="tabular-nums"
            >
              {{ t('notifications.unreadBadge', { count: props.meta.unreadCount }) }}
            </Badge>
          </div>
          <p class="text-sm text-muted-foreground">{{ t('notifications.description') }}</p>
        </div>

        <div class="flex flex-wrap items-center gap-2">
          <Button
            v-if="props.canManage"
            variant="outline"
            :disabled="markingAll || props.meta.unreadCount === 0"
            @click="markAllRead"
          >
            <CheckCheck class="size-4 shrink-0" aria-hidden="true" />
            {{ t('notifications.actions.markAllRead') }}
          </Button>
          <Link
            href="/notifications/preferences"
            class="inline-flex min-h-10 items-center justify-center gap-2 rounded-md border border-input bg-background px-4 text-sm font-medium text-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
          >
            <SlidersHorizontal class="size-4 shrink-0" aria-hidden="true" />
            {{ t('notifications.preferences.title') }}
          </Link>
        </div>
      </header>

      <Alert v-if="actionError" variant="destructive" role="alert">
        <AlertDescription>{{ actionError }}</AlertDescription>
      </Alert>

      <Card v-if="canSimulateNotifications" class="border-primary/30 bg-primary/5">
        <CardHeader>
          <CardTitle as="h2">{{ t('notifications.simulator.title') }}</CardTitle>
          <CardDescription>{{ t('notifications.simulator.description') }}</CardDescription>
        </CardHeader>
        <CardContent class="grid gap-4">
          <div class="grid gap-3 sm:grid-cols-2 lg:max-w-lg">
            <div class="grid gap-1.5">
              <Label for="sim-category">{{ t('notifications.simulator.categoryLabel') }}</Label>
              <Select
                id="sim-category"
                v-model="simCategory"
                :options="simCategoryOptions"
              />
            </div>
            <div class="grid gap-1.5">
              <Label for="sim-kind">{{ t('notifications.simulator.kindLabel') }}</Label>
              <Select
                id="sim-kind"
                v-model="simKind"
                :options="simKindOptions"
              />
            </div>
          </div>

          <div class="flex flex-wrap items-center gap-2">
            <Button type="button" :disabled="simSending" @click="sendTestNow">
              <Loader2 v-if="simSending" class="size-4 shrink-0 animate-spin" aria-hidden="true" />
              <Send v-else class="size-4 shrink-0" aria-hidden="true" />
              {{ simSending ? t('notifications.simulator.sending') : t('notifications.simulator.sendNow') }}
            </Button>
            <Button type="button" variant="outline" @click="sendTestDelayed">
              <Clock class="size-4 shrink-0" aria-hidden="true" />
              {{ t('notifications.simulator.sendDelayed') }}
            </Button>
          </div>

          <p
            v-if="simScheduled"
            role="status"
            aria-live="polite"
            class="text-xs font-medium text-foreground"
          >
            {{ t('notifications.simulator.scheduledHint') }}
          </p>

          <Alert
            v-if="simFeedback"
            :variant="simFeedback.type === 'success' ? 'success' : 'destructive'"
            role="status"
            aria-live="polite"
          >
            <AlertDescription>{{ simFeedback.message }}</AlertDescription>
          </Alert>
        </CardContent>
      </Card>

      <div class="flex flex-col gap-3 sm:flex-row sm:items-end sm:justify-between">
        <Tabs
          :model-value="activeTab"
          :tabs="filterTabs"
          @update:model-value="onTabChange"
        />

        <div v-if="props.categories.length > 0" class="grid gap-1.5 sm:w-60">
          <Label for="notifications-category">{{ t('notifications.filters.category') }}</Label>
          <Select
            id="notifications-category"
            :model-value="selectedCategory"
            :options="categoryOptions"
            @update:model-value="onCategoryChange"
          />
        </div>
      </div>

      <Card>
        <CardHeader>
          <CardTitle as="h2">{{ t('notifications.list.title') }}</CardTitle>
          <CardDescription class="tabular-nums">
            {{ t('notifications.list.showing', { count: props.notifications.length }) }}
          </CardDescription>
        </CardHeader>

        <CardContent class="grid gap-4">
          <div
            v-if="props.notifications.length === 0"
            class="flex flex-col items-center gap-2 rounded-lg border border-dashed border-border px-6 py-12 text-center"
          >
            <Bell class="size-6 text-muted-foreground" aria-hidden="true" />
            <p class="text-sm font-medium text-foreground">{{ t('notifications.empty.title') }}</p>
            <p class="text-sm text-muted-foreground">{{ t('notifications.empty.description') }}</p>
          </div>

          <ul v-else class="grid gap-3">
            <li
              v-for="item in props.notifications"
              :key="item.id"
              :class="[
                'flex flex-col gap-3 rounded-lg border p-4 transition-colors sm:flex-row sm:items-start sm:justify-between',
                item.readAt === null
                  ? 'border-l-4 border-l-primary border-border bg-primary/5'
                  : 'border-border bg-card/60',
              ]"
            >
              <div class="grid min-w-0 gap-1.5">
                <div class="flex flex-wrap items-center gap-2">
                  <span
                    v-if="item.readAt === null"
                    class="size-2 shrink-0 rounded-full bg-primary motion-safe:animate-pulse"
                  >
                    <span class="sr-only">{{ t('notifications.status.unread') }}</span>
                  </span>
                  <h3
                    :class="
                      item.readAt === null
                        ? 'text-sm font-semibold text-foreground'
                        : 'text-sm font-medium text-muted-foreground'
                    "
                  >
                    {{ item.title }}
                  </h3>
                  <Badge variant="outline">
                    {{ categoryLabelByKey[item.category] ?? item.category }}
                  </Badge>
                </div>
                <p class="text-sm text-muted-foreground">{{ item.body }}</p>
                <div class="flex flex-wrap items-center gap-3 text-xs text-muted-foreground">
                  <span class="tabular-nums">{{ formatDate(item.createdAt) || '—' }}</span>
                  <template v-if="safeActionUrl(item.actionUrl)">
                    <a
                      v-if="isExternalUrl(safeActionUrl(item.actionUrl) as string)"
                      :href="safeActionUrl(item.actionUrl) as string"
                      target="_blank"
                      rel="noopener noreferrer"
                      class="inline-flex items-center gap-1 font-medium text-primary underline-offset-4 hover:underline"
                    >
                      {{ t('notifications.actions.openLink') }}
                      <ExternalLink class="size-3.5" aria-hidden="true" />
                    </a>
                    <Link
                      v-else
                      :href="safeActionUrl(item.actionUrl) as string"
                      class="inline-flex items-center gap-1 font-medium text-primary underline-offset-4 hover:underline"
                    >
                      {{ t('notifications.actions.openLink') }}
                      <ChevronRight class="size-3.5" aria-hidden="true" />
                    </Link>
                  </template>
                </div>
              </div>

              <div v-if="props.canManage && item.readAt === null" class="shrink-0">
                <Button
                  variant="outline"
                  size="sm"
                  :disabled="pendingId === item.id"
                  @click="markAsRead(item.id)"
                >
                  <Check class="size-4 shrink-0" aria-hidden="true" />
                  {{ t('notifications.actions.markRead') }}
                </Button>
              </div>
              <Badge v-else-if="item.readAt !== null" variant="secondary" class="shrink-0">
                {{ t('notifications.status.read') }}
              </Badge>
            </li>
          </ul>

          <div
            v-if="props.meta.hasMore && props.meta.nextCursor"
            class="flex justify-end pt-2"
          >
            <Button variant="outline" @click="applyFilters(props.meta.nextCursor)">
              {{ t('notifications.actions.loadMore') }}
              <ChevronRight class="size-4 shrink-0" aria-hidden="true" />
            </Button>
          </div>
        </CardContent>
      </Card>
    </div>
  </AppLayout>
</template>
