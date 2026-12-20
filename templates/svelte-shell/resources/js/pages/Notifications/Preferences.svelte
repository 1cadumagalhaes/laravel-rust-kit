<script lang="ts">
  import { Link, router } from '@inertiajs/svelte';
  import { ArrowLeft, BellRing } from '@lucide/svelte';
  import AppLayout from '@/layouts/AppLayout.svelte';
  import Alert from '@/components/ui/Alert.svelte';
  import AlertDescription from '@/components/ui/AlertDescription.svelte';
  import Card from '@/components/ui/Card.svelte';
  import CardContent from '@/components/ui/CardContent.svelte';
  import CardDescription from '@/components/ui/CardDescription.svelte';
  import CardHeader from '@/components/ui/CardHeader.svelte';
  import CardTitle from '@/components/ui/CardTitle.svelte';
  import Switch from '@/components/ui/Switch.svelte';
  import Table from '@/components/ui/Table.svelte';
  import { useI18n } from '@/lib/i18n.svelte';
  import type {
    NotificationCategoryDto,
    NotificationChannelDto,
    NotificationsPreferencesPageProps,
  } from '@/types/notifications';

  let { preferences, categories, channels, canManage }: NotificationsPreferencesPageProps =
    $props();

  const i18n = useI18n();
  const t = i18n.t;

  let savingKey = $state<string | null>(null);
  let errorMessage = $state<string | null>(null);
  let statusMessage = $state<string | null>(null);

  const preferenceLookup = $derived.by<Map<string, boolean>>(() => {
    const map = new Map<string, boolean>();
    for (const row of preferences) {
      map.set(`${row.category}:${row.channel}`, row.enabled);
    }
    return map;
  });

  function isEnabled(
    category: NotificationCategoryDto,
    channel: NotificationChannelDto,
  ): boolean {
    const explicit = preferenceLookup.get(`${category.key}:${channel.key}`);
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
    if (!canManage) {
      return;
    }
    const key = `${category.key}:${channel.key}`;
    savingKey = key;
    errorMessage = null;
    statusMessage = null;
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
          statusMessage = t('notifications.preferences.saved');
        },
        onError: () => {
          errorMessage = t('notifications.preferences.errors.save');
        },
        onFinish: () => {
          savingKey = null;
        },
      },
    );
  }
</script>

<svelte:head>
  <title>{t('notifications.preferences.title')}</title>
</svelte:head>

<AppLayout>
  <div class="flex flex-col gap-6">
    <header class="flex flex-col gap-3 sm:flex-row sm:items-start sm:justify-between">
      <div class="grid gap-1">
        <h1 class="text-2xl font-semibold tracking-tight">
          {t('notifications.preferences.title')}
        </h1>
        <p class="text-sm text-muted-foreground">
          {t('notifications.preferences.description')}
        </p>
      </div>

      <Link
        href="/notifications"
        class="inline-flex min-h-10 items-center justify-center gap-2 rounded-md border border-input bg-background px-4 text-sm font-medium text-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
      >
        <ArrowLeft class="size-4 shrink-0" aria-hidden="true" />
        {t('notifications.preferences.backToInbox')}
      </Link>
    </header>

    {#if errorMessage}
      <div role="alert">
        <Alert variant="destructive">
          <AlertDescription>{errorMessage}</AlertDescription>
        </Alert>
      </div>
    {/if}

    {#if statusMessage}
      <div role="status">
        <Alert variant="success">
          <AlertDescription>{statusMessage}</AlertDescription>
        </Alert>
      </div>
    {/if}

    {#if !canManage}
      <div role="note">
        <Alert variant="default">
          <AlertDescription class="text-muted-foreground">
            {t('notifications.preferences.readOnlyHint')}
          </AlertDescription>
        </Alert>
      </div>
    {/if}

    <Card>
      <CardHeader>
        <CardTitle as="h2">{t('notifications.preferences.matrixTitle')}</CardTitle>
        <CardDescription>
          {t('notifications.preferences.matrixDescription')}
        </CardDescription>
      </CardHeader>

      <CardContent>
        {#if categories.length === 0 || channels.length === 0}
          <div
            class="flex flex-col items-center gap-2 rounded-lg border border-dashed border-border px-6 py-12 text-center"
          >
            <BellRing class="size-6 text-muted-foreground" aria-hidden="true" />
            <p class="text-sm font-medium text-foreground">
              {t('notifications.preferences.empty')}
            </p>
          </div>
        {:else}
          <Table caption={t('notifications.preferences.matrixTitle')}>
            <thead>
              <tr>
                <th scope="col">{t('notifications.preferences.categoryColumn')}</th>
                {#each channels as channel (channel.key)}
                  <th scope="col" class="text-center">
                    <span class="block text-center">{channel.displayName}</span>
                  </th>
                {/each}
              </tr>
            </thead>
            <tbody>
              {#each categories as category (category.key)}
                <tr>
                  <td>
                    <div class="grid gap-0.5">
                      <span class="font-medium text-foreground">{category.label}</span>
                      {#if category.description}
                        <span class="text-xs text-muted-foreground">
                          {category.description}
                        </span>
                      {/if}
                    </div>
                  </td>
                  {#each channels as channel (channel.key)}
                    <td>
                      <div class="flex items-center justify-center">
                        <Switch
                          id={`pref-${category.key}-${channel.key}`}
                          checked={isEnabled(category, channel)}
                          disabled={!canManage || savingKey === `${category.key}:${channel.key}`}
                          ariaLabel={t('notifications.preferences.toggleAria', {
                            category: category.label,
                            channel: channel.displayName,
                          })}
                          onCheckedChange={(value) => updatePreference(category, channel, value)}
                        />
                      </div>
                    </td>
                  {/each}
                </tr>
              {/each}
            </tbody>
          </Table>
        {/if}
      </CardContent>
    </Card>
  </div>
</AppLayout>
