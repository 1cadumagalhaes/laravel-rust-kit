<script setup lang="ts">
import { computed, ref } from 'vue';
import { Head, Link, router } from '@inertiajs/vue3';
import { ArrowLeft, BellRing } from 'lucide-vue-next';
import Alert from '@/components/ui/Alert.vue';
import AlertDescription from '@/components/ui/AlertDescription.vue';
import Card from '@/components/ui/Card.vue';
import CardContent from '@/components/ui/CardContent.vue';
import CardDescription from '@/components/ui/CardDescription.vue';
import CardHeader from '@/components/ui/CardHeader.vue';
import CardTitle from '@/components/ui/CardTitle.vue';
import Switch from '@/components/ui/Switch.vue';
import Table from '@/components/ui/Table.vue';
import AppLayout from '@/layouts/AppLayout.vue';
import { useI18n } from '@/composables/useI18n';
import type {
  NotificationCategoryDto,
  NotificationChannelDto,
  NotificationsPreferencesPageProps,
} from '@/types/notifications';

const props = defineProps<NotificationsPreferencesPageProps>();
const { t } = useI18n();

const savingKey = ref<string | null>(null);
const errorMessage = ref<string | null>(null);
const statusMessage = ref<string | null>(null);

const preferenceLookup = computed<Map<string, boolean>>(() => {
  const map = new Map<string, boolean>();
  for (const row of props.preferences) {
    map.set(`${row.category}:${row.channel}`, row.enabled);
  }
  return map;
});

function isEnabled(
  category: NotificationCategoryDto,
  channel: NotificationChannelDto,
): boolean {
  const explicit = preferenceLookup.value.get(`${category.key}:${channel.key}`);
  if (explicit !== undefined) {
    return explicit;
  }
  if (channel.key === 'in_app') {
    return category.defaultInApp;
  }
  return channel.defaultEnabled;
}

function updatePreference(
  category: NotificationCategoryDto,
  channel: NotificationChannelDto,
  enabled: boolean,
): void {
  if (!props.canManage) {
    return;
  }
  const key = `${category.key}:${channel.key}`;
  savingKey.value = key;
  errorMessage.value = null;
  statusMessage.value = null;
  router.put(
    '/notifications/preferences',
    {
      category: category.key,
      channel: channel.key,
      enabled,
    },
    {
      preserveScroll: true,
      onSuccess: () => {
        statusMessage.value = t('notifications.preferences.saved');
      },
      onError: () => {
        errorMessage.value = t('notifications.preferences.errors.save');
      },
      onFinish: () => {
        savingKey.value = null;
      },
    },
  );
}
</script>

<template>
  <AppLayout>
    <Head :title="t('notifications.preferences.title')" />

    <div class="flex flex-col gap-6">
      <header class="flex flex-col gap-3 sm:flex-row sm:items-start sm:justify-between">
        <div class="grid gap-1">
          <h1 class="text-2xl font-semibold tracking-tight">
            {{ t('notifications.preferences.title') }}
          </h1>
          <p class="text-sm text-muted-foreground">
            {{ t('notifications.preferences.description') }}
          </p>
        </div>

        <Link
          href="/notifications"
          class="inline-flex min-h-10 items-center justify-center gap-2 rounded-md border border-input bg-background px-4 text-sm font-medium text-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
        >
          <ArrowLeft class="size-4 shrink-0" aria-hidden="true" />
          {{ t('notifications.preferences.backToInbox') }}
        </Link>
      </header>

      <Alert v-if="errorMessage" variant="destructive" role="alert">
        <AlertDescription>{{ errorMessage }}</AlertDescription>
      </Alert>

      <Alert v-if="statusMessage" variant="success" role="status">
        <AlertDescription>{{ statusMessage }}</AlertDescription>
      </Alert>

      <Alert v-if="!props.canManage" variant="default" role="note">
        <AlertDescription class="text-muted-foreground">
          {{ t('notifications.preferences.readOnlyHint') }}
        </AlertDescription>
      </Alert>

      <Card>
        <CardHeader>
          <CardTitle as="h2">{{ t('notifications.preferences.matrixTitle') }}</CardTitle>
          <CardDescription>
            {{ t('notifications.preferences.matrixDescription') }}
          </CardDescription>
        </CardHeader>

        <CardContent>
          <div
            v-if="props.categories.length === 0 || props.channels.length === 0"
            class="flex flex-col items-center gap-2 rounded-lg border border-dashed border-border px-6 py-12 text-center"
          >
            <BellRing class="size-6 text-muted-foreground" aria-hidden="true" />
            <p class="text-sm font-medium text-foreground">
              {{ t('notifications.preferences.empty') }}
            </p>
          </div>

          <Table v-else :caption="t('notifications.preferences.matrixTitle')">
            <thead>
              <tr>
                <th scope="col">{{ t('notifications.preferences.categoryColumn') }}</th>
                <th
                  v-for="channel in props.channels"
                  :key="channel.key"
                  scope="col"
                  class="text-center"
                >
                  <span class="block text-center">{{ channel.displayName }}</span>
                </th>
              </tr>
            </thead>
            <tbody>
              <tr v-for="category in props.categories" :key="category.key">
                <td>
                  <div class="grid gap-0.5">
                    <span class="font-medium text-foreground">{{ category.label }}</span>
                    <span v-if="category.description" class="text-xs text-muted-foreground">
                      {{ category.description }}
                    </span>
                  </div>
                </td>
                <td
                  v-for="channel in props.channels"
                  :key="`${category.key}:${channel.key}`"
                >
                  <div class="flex items-center justify-center">
                    <Switch
                      :id="`pref-${category.key}-${channel.key}`"
                      :model-value="isEnabled(category, channel)"
                      :disabled="!props.canManage || savingKey === `${category.key}:${channel.key}`"
                      :aria-label="
                        t('notifications.preferences.toggleAria', {
                          category: category.label,
                          channel: channel.displayName,
                        })
                      "
                      @update:model-value="
                        (value) => updatePreference(category, channel, value)
                      "
                    />
                  </div>
                </td>
              </tr>
            </tbody>
          </Table>
        </CardContent>
      </Card>
    </div>
  </AppLayout>
</template>
