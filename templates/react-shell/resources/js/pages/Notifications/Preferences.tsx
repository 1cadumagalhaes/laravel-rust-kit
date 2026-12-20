import { useState } from 'react';
import { Head, Link, router } from '@inertiajs/react';
import { ArrowLeft, BellRing } from 'lucide-react';
import {
  Alert,
  AlertDescription,
  Card,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
  Switch,
  Table,
} from '@/components/ui';
import AppLayout from '@/layouts/AppLayout';
import { useI18n } from '@/hooks/useI18n';
import type {
  NotificationCategoryDto,
  NotificationChannelDto,
  NotificationsPreferencesPageProps,
} from '@/types/notifications';

export function NotificationsPreferences(props: NotificationsPreferencesPageProps) {
  const { t } = useI18n();

  const [savingKey, setSavingKey] = useState<string | null>(null);
  const [errorMessage, setErrorMessage] = useState<string | null>(null);
  const [statusMessage, setStatusMessage] = useState<string | null>(null);

  const preferenceLookup = new Map<string, boolean>();
  for (const row of props.preferences) {
    preferenceLookup.set(`${row.category}:${row.channel}`, row.enabled);
  }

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
    if (!props.canManage) {
      return;
    }
    setSavingKey(`${category.key}:${channel.key}`);
    setErrorMessage(null);
    setStatusMessage(null);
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
          setStatusMessage(t('notifications.preferences.saved'));
        },
        onError: () => {
          setErrorMessage(t('notifications.preferences.errors.save'));
        },
        onFinish: () => {
          setSavingKey(null);
        },
      },
    );
  }

  return (
    <AppLayout>
      <Head title={t('notifications.preferences.title')} />

      <div className="flex flex-col gap-6">
        <header className="flex flex-col gap-3 sm:flex-row sm:items-start sm:justify-between">
          <div className="grid gap-1">
            <h1 className="text-2xl font-semibold tracking-tight">
              {t('notifications.preferences.title')}
            </h1>
            <p className="text-sm text-muted-foreground">
              {t('notifications.preferences.description')}
            </p>
          </div>

          <Link
            href="/notifications"
            className="inline-flex min-h-10 items-center justify-center gap-2 rounded-md border border-input bg-background px-4 text-sm font-medium text-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
          >
            <ArrowLeft className="size-4 shrink-0" aria-hidden="true" />
            {t('notifications.preferences.backToInbox')}
          </Link>
        </header>

        {errorMessage ? (
          <Alert variant="destructive" role="alert">
            <AlertDescription>{errorMessage}</AlertDescription>
          </Alert>
        ) : null}

        {statusMessage ? (
          <Alert variant="success" role="status">
            <AlertDescription>{statusMessage}</AlertDescription>
          </Alert>
        ) : null}

        {!props.canManage ? (
          <Alert variant="default" role="note">
            <AlertDescription className="text-muted-foreground">
              {t('notifications.preferences.readOnlyHint')}
            </AlertDescription>
          </Alert>
        ) : null}

        <Card>
          <CardHeader>
            <CardTitle as="h2">{t('notifications.preferences.matrixTitle')}</CardTitle>
            <CardDescription>{t('notifications.preferences.matrixDescription')}</CardDescription>
          </CardHeader>

          <CardContent>
            {props.categories.length === 0 || props.channels.length === 0 ? (
              <div className="flex flex-col items-center gap-2 rounded-lg border border-dashed border-border px-6 py-12 text-center">
                <BellRing className="size-6 text-muted-foreground" aria-hidden="true" />
                <p className="text-sm font-medium text-foreground">
                  {t('notifications.preferences.empty')}
                </p>
              </div>
            ) : (
              <Table caption={t('notifications.preferences.matrixTitle')}>
                <thead>
                  <tr>
                    <th scope="col">{t('notifications.preferences.categoryColumn')}</th>
                    {props.channels.map((channel) => (
                      <th key={channel.key} scope="col" className="text-center">
                        <span className="block text-center">{channel.displayName}</span>
                      </th>
                    ))}
                  </tr>
                </thead>
                <tbody>
                  {props.categories.map((category) => (
                    <tr key={category.key}>
                      <td>
                        <div className="grid gap-0.5">
                          <span className="font-medium text-foreground">{category.label}</span>
                          {category.description ? (
                            <span className="text-xs text-muted-foreground">
                              {category.description}
                            </span>
                          ) : null}
                        </div>
                      </td>
                      {props.channels.map((channel) => (
                        <td key={`${category.key}:${channel.key}`}>
                          <div className="flex items-center justify-center">
                            <Switch
                              id={`pref-${category.key}-${channel.key}`}
                              checked={isEnabled(category, channel)}
                              disabled={
                                !props.canManage ||
                                savingKey === `${category.key}:${channel.key}`
                              }
                              ariaLabel={t('notifications.preferences.toggleAria', {
                                category: category.label,
                                channel: channel.displayName,
                              })}
                              onCheckedChange={(value) =>
                                updatePreference(category, channel, value)
                              }
                            />
                          </div>
                        </td>
                      ))}
                    </tr>
                  ))}
                </tbody>
              </Table>
            )}
          </CardContent>
        </Card>
      </div>
    </AppLayout>
  );
}

export default NotificationsPreferences;
