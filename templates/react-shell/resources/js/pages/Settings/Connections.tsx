import { useState } from 'react';
import { Head, router } from '@inertiajs/react';
import { ExternalLink, Link2, RefreshCw, ShieldCheck, Unlink } from 'lucide-react';
import {
  Alert,
  AlertDescription,
  Badge,
  Button,
  Card,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
  Dialog,
  Table,
} from '@/components/ui';
import { useI18n } from '@/hooks/useI18n';
import { csrfHeaders, extractErrorMessage } from '@/lib/webauthn';
import SettingsLayout from '@/layouts/SettingsLayout';
import type {
  ConnectionsSettingsPageProps,
  OAuthConnectionDto,
  OAuthConnectionStatusDto,
  OAuthProviderDto,
} from '@/types/oauth';

type BadgeVariant =
  | 'default'
  | 'secondary'
  | 'destructive'
  | 'outline'
  | 'success'
  | 'warning'
  | 'info';

export default function Connections(props: ConnectionsSettingsPageProps) {
  const { t, formatDate } = useI18n();

  const [connectingProvider, setConnectingProvider] = useState<string | null>(null);
  const [refreshingId, setRefreshingId] = useState<string | null>(null);
  const [revokeDialogOpen, setRevokeDialogOpen] = useState(false);
  const [connectionToRevoke, setConnectionToRevoke] = useState<OAuthConnectionDto | null>(null);
  const [revoking, setRevoking] = useState(false);
  const [errorMessage, setErrorMessage] = useState<string | null>(null);

  function statusVariant(status: OAuthConnectionStatusDto): BadgeVariant {
    switch (status) {
      case 'active':
        return 'success';
      case 'expired':
        return 'warning';
      case 'error':
        return 'destructive';
      default:
        return 'outline';
    }
  }

  function connectionStatusLabel(status: OAuthConnectionStatusDto): string {
    switch (status) {
      case 'active':
        return t('connections.status.active');
      case 'expired':
        return t('connections.status.expired');
      case 'revoked':
        return t('connections.status.revoked');
      case 'error':
        return t('connections.status.error');
    }
  }

  function isSafeHttpUrl(raw: string): boolean {
    const trimmed = raw.trim();
    if (trimmed === '' || trimmed.includes('\\') || trimmed.startsWith('//')) {
      return false;
    }
    try {
      const parsed = new URL(trimmed);
      return parsed.protocol === 'https:' || parsed.protocol === 'http:';
    } catch {
      return false;
    }
  }

  async function connectProvider(provider: OAuthProviderDto): Promise<void> {
    if (!props.canManage) {
      return;
    }
    setErrorMessage(null);
    setConnectingProvider(provider.provider);
    try {
      const origin = typeof window !== 'undefined' ? window.location.origin : '';
      const redirectUri = `${origin}/oauth/connections/${encodeURIComponent(provider.provider)}/callback`;
      const response = await fetch(
        `/oauth/connections/${encodeURIComponent(provider.provider)}/authorize`,
        {
          method: 'POST',
          headers: csrfHeaders(),
          credentials: 'same-origin',
          body: JSON.stringify({
            redirectUri,
            returnTo: '/settings/connections',
          }),
        },
      );
      const payload: unknown = await response.json().catch(() => null);
      if (!response.ok) {
        setErrorMessage(extractErrorMessage(payload, t('connections.errors.authorize')));
        return;
      }
      const data = payload as { authorizationUrl?: string } | null;
      if (data?.authorizationUrl && isSafeHttpUrl(data.authorizationUrl)) {
        window.location.assign(data.authorizationUrl);
      } else {
        setErrorMessage(t('connections.errors.authorize'));
      }
    } catch {
      setErrorMessage(t('connections.errors.authorize'));
    } finally {
      setConnectingProvider(null);
    }
  }

  function refreshConnection(connection: OAuthConnectionDto): void {
    if (!props.canManage) {
      return;
    }
    setErrorMessage(null);
    setRefreshingId(connection.id);
    router.post(
      `/oauth/connections/${encodeURIComponent(connection.id)}/refresh`,
      {},
      {
        preserveScroll: true,
        onError: () => {
          setErrorMessage(t('connections.errors.refresh'));
        },
        onFinish: () => {
          setRefreshingId(null);
        },
      },
    );
  }

  function requestRevoke(connection: OAuthConnectionDto): void {
    setConnectionToRevoke(connection);
    setRevokeDialogOpen(true);
  }

  function confirmRevoke(): void {
    const target = connectionToRevoke;
    if (!target || !props.canManage) {
      return;
    }
    setErrorMessage(null);
    setRevoking(true);
    router.post(
      `/oauth/connections/${encodeURIComponent(target.id)}/revoke`,
      {},
      {
        preserveScroll: true,
        onSuccess: () => {
          setRevokeDialogOpen(false);
          setConnectionToRevoke(null);
        },
        onError: () => {
          setErrorMessage(t('connections.errors.revoke'));
        },
        onFinish: () => {
          setRevoking(false);
        },
      },
    );
  }

  return (
    <SettingsLayout>
      <Head title={t('connections.title')} />

      <div className="flex flex-col gap-6">
        <header className="grid gap-1">
          <h1 className="text-2xl font-semibold tracking-tight">{t('connections.title')}</h1>
          <p className="text-sm text-muted-foreground">{t('connections.description')}</p>
        </header>

        {errorMessage ? (
          <Alert variant="destructive" role="alert">
            <AlertDescription>{errorMessage}</AlertDescription>
          </Alert>
        ) : null}

        <Card>
          <CardHeader>
            <CardTitle as="h2">{t('connections.providers.title')}</CardTitle>
            <CardDescription>{t('connections.providers.description')}</CardDescription>
          </CardHeader>
          <CardContent>
            {props.providers.length === 0 ? (
              <div className="flex flex-col items-center gap-2 rounded-lg border border-dashed border-border px-6 py-10 text-center">
                <Link2 className="size-6 text-muted-foreground" aria-hidden="true" />
                <p className="text-sm font-medium text-foreground">
                  {t('connections.providers.empty')}
                </p>
              </div>
            ) : (
              <ul className="grid gap-3">
                {props.providers.map((provider) => (
                  <li
                    key={provider.provider}
                    className="flex flex-col gap-3 rounded-lg border border-border p-4 sm:flex-row sm:items-center sm:justify-between"
                  >
                    <div className="grid gap-1.5">
                      <div className="flex flex-wrap items-center gap-2">
                        <h3 className="text-sm font-semibold text-foreground">
                          {provider.displayName}
                        </h3>
                        <Badge variant={provider.connected ? 'success' : 'outline'}>
                          {provider.connected
                            ? t('connections.providers.connected')
                            : t('connections.providers.notConnected')}
                        </Badge>
                        {provider.supportsPkce ? (
                          <Badge variant="secondary">
                            <ShieldCheck className="size-3.5 shrink-0" aria-hidden="true" />
                            PKCE
                          </Badge>
                        ) : null}
                      </div>
                      {provider.defaultScopes.length > 0 ? (
                        <p className="text-xs text-muted-foreground">
                          {t('connections.providers.defaultScopes')}:{' '}
                          <span className="font-mono">{provider.defaultScopes.join(', ')}</span>
                        </p>
                      ) : null}
                    </div>

                    {props.canManage ? (
                      <div className="shrink-0">
                        <Button
                          variant={provider.connected ? 'outline' : 'default'}
                          size="sm"
                          disabled={connectingProvider === provider.provider}
                          onClick={() => {
                            void connectProvider(provider);
                          }}
                        >
                          <ExternalLink className="size-4 shrink-0" aria-hidden="true" />
                          {provider.connected
                            ? t('connections.providers.reconnect')
                            : t('connections.providers.connect')}
                        </Button>
                      </div>
                    ) : null}
                  </li>
                ))}
              </ul>
            )}
          </CardContent>
        </Card>

        <Card>
          <CardHeader>
            <CardTitle as="h2">{t('connections.list.title')}</CardTitle>
            <CardDescription>{t('connections.list.description')}</CardDescription>
          </CardHeader>
          <CardContent>
            {props.connections.length === 0 ? (
              <div className="flex flex-col items-center gap-2 rounded-lg border border-dashed border-border px-6 py-10 text-center">
                <Unlink className="size-6 text-muted-foreground" aria-hidden="true" />
                <p className="text-sm font-medium text-foreground">
                  {t('connections.list.empty')}
                </p>
              </div>
            ) : (
              <Table caption={t('connections.list.title')}>
                <thead>
                  <tr>
                    <th scope="col">{t('connections.columns.provider')}</th>
                    <th scope="col">{t('connections.columns.account')}</th>
                    <th scope="col">{t('connections.columns.status')}</th>
                    <th scope="col">{t('connections.columns.scopes')}</th>
                    <th scope="col">{t('connections.columns.expires')}</th>
                    <th scope="col">
                      <span className="block text-end">{t('common.actions')}</span>
                    </th>
                  </tr>
                </thead>
                <tbody>
                  {props.connections.map((connection) => (
                    <tr key={connection.id}>
                      <td className="font-medium capitalize">{connection.provider}</td>
                      <td className="text-sm text-muted-foreground">
                        {connection.providerAccountLabel || connection.providerAccountId}
                      </td>
                      <td>
                        <Badge variant={statusVariant(connection.status)}>
                          {connectionStatusLabel(connection.status)}
                        </Badge>
                      </td>
                      <td className="font-mono text-xs text-muted-foreground">
                        {connection.scopes.length > 0 ? connection.scopes.join(', ') : '—'}
                      </td>
                      <td className="whitespace-nowrap text-xs text-muted-foreground tabular-nums">
                        {formatDate(connection.accessTokenExpiresAt) || '—'}
                      </td>
                      <td>
                        {props.canManage && connection.status !== 'revoked' ? (
                          <div className="flex justify-end gap-2">
                            {connection.hasRefreshToken ? (
                              <Button
                                variant="outline"
                                size="sm"
                                disabled={refreshingId === connection.id}
                                onClick={() => {
                                  refreshConnection(connection);
                                }}
                              >
                                <RefreshCw className="size-4 shrink-0" aria-hidden="true" />
                                {t('connections.actions.refresh')}
                              </Button>
                            ) : null}
                            <Button
                              variant="destructive"
                              size="sm"
                              onClick={() => {
                                requestRevoke(connection);
                              }}
                            >
                              <Unlink className="size-4 shrink-0" aria-hidden="true" />
                              {t('connections.actions.revoke')}
                            </Button>
                          </div>
                        ) : (
                          <span className="block text-end text-xs text-muted-foreground">—</span>
                        )}
                      </td>
                    </tr>
                  ))}
                </tbody>
              </Table>
            )}
          </CardContent>
        </Card>

        <Dialog
          open={revokeDialogOpen}
          onOpenChange={setRevokeDialogOpen}
          title={t('connections.revoke.title')}
          description={
            connectionToRevoke
              ? t('connections.revoke.description', { provider: connectionToRevoke.provider })
              : ''
          }
          closeLabel={t('app.close')}
          footer={
            <>
              <Button
                variant="outline"
                disabled={revoking}
                onClick={() => {
                  setRevokeDialogOpen(false);
                }}
              >
                {t('common.cancel')}
              </Button>
              <Button variant="destructive" disabled={revoking} onClick={confirmRevoke}>
                {t('connections.actions.revoke')}
              </Button>
            </>
          }
        >
          <p className="text-sm text-muted-foreground">{t('connections.revoke.warning')}</p>
        </Dialog>
      </div>
    </SettingsLayout>
  );
}
