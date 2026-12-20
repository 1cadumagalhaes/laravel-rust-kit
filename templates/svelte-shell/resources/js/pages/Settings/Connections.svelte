<script lang="ts">
  import { router } from '@inertiajs/svelte';
  import { ExternalLink, Link2, RefreshCw, ShieldCheck, Unlink } from '@lucide/svelte';
  import Alert from '@/components/ui/Alert.svelte';
  import AlertDescription from '@/components/ui/AlertDescription.svelte';
  import Badge from '@/components/ui/Badge.svelte';
  import Button from '@/components/ui/Button.svelte';
  import Card from '@/components/ui/Card.svelte';
  import CardContent from '@/components/ui/CardContent.svelte';
  import CardDescription from '@/components/ui/CardDescription.svelte';
  import CardHeader from '@/components/ui/CardHeader.svelte';
  import CardTitle from '@/components/ui/CardTitle.svelte';
  import Dialog from '@/components/ui/Dialog.svelte';
  import Table from '@/components/ui/Table.svelte';
  import SettingsLayout from '@/layouts/SettingsLayout.svelte';
  import { useI18n } from '@/lib/i18n.svelte';
  import { csrfHeaders, extractErrorMessage } from '@/lib/webauthn';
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

  let {
    providers = [],
    connections = [],
    canManage = false,
  }: ConnectionsSettingsPageProps = $props();

  const i18n = useI18n();
  const t = i18n.t;
  const formatDate = i18n.formatDate;

  let connectingProvider = $state<string | null>(null);
  let refreshingId = $state<string | null>(null);
  let revokeDialogOpen = $state(false);
  let connectionToRevoke = $state<OAuthConnectionDto | null>(null);
  let revoking = $state(false);
  let errorMessage = $state<string | null>(null);

  const revokeDescription = $derived(
    connectionToRevoke
      ? t('connections.revoke.description', { provider: connectionToRevoke.provider })
      : '',
  );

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
    if (!canManage) {
      return;
    }
    errorMessage = null;
    connectingProvider = provider.provider;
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
        errorMessage = extractErrorMessage(payload, t('connections.errors.authorize'));
        return;
      }
      const data = payload as { authorizationUrl?: string } | null;
      const authorizationUrl = data?.authorizationUrl?.trim() ?? '';
      if (authorizationUrl !== '' && isSafeHttpUrl(authorizationUrl)) {
        window.location.assign(authorizationUrl);
      } else {
        errorMessage = t('connections.errors.authorize');
      }
    } catch {
      errorMessage = t('connections.errors.authorize');
    } finally {
      connectingProvider = null;
    }
  }

  function refreshConnection(connection: OAuthConnectionDto): void {
    if (!canManage) {
      return;
    }
    errorMessage = null;
    refreshingId = connection.id;
    router.post(
      `/oauth/connections/${encodeURIComponent(connection.id)}/refresh`,
      {},
      {
        preserveScroll: true,
        onError: () => {
          errorMessage = t('connections.errors.refresh');
        },
        onFinish: () => {
          refreshingId = null;
        },
      },
    );
  }

  function requestRevoke(connection: OAuthConnectionDto): void {
    connectionToRevoke = connection;
    revokeDialogOpen = true;
  }

  function confirmRevoke(): void {
    const target = connectionToRevoke;
    if (!target || !canManage) {
      return;
    }
    errorMessage = null;
    revoking = true;
    router.post(
      `/oauth/connections/${encodeURIComponent(target.id)}/revoke`,
      {},
      {
        preserveScroll: true,
        onSuccess: () => {
          revokeDialogOpen = false;
          connectionToRevoke = null;
        },
        onError: () => {
          errorMessage = t('connections.errors.revoke');
        },
        onFinish: () => {
          revoking = false;
        },
      },
    );
  }
</script>

<svelte:head>
  <title>{t('connections.title')}</title>
</svelte:head>

<SettingsLayout>
  <div class="flex flex-col gap-6">
    <header class="grid gap-1">
      <h1 class="text-2xl font-semibold tracking-tight">{t('connections.title')}</h1>
      <p class="text-sm text-muted-foreground">{t('connections.description')}</p>
    </header>

    {#if errorMessage}
      <div role="alert">
        <Alert variant="destructive">
          <AlertDescription>{errorMessage}</AlertDescription>
        </Alert>
      </div>
    {/if}

    <Card>
      <CardHeader>
        <CardTitle as="h2">{t('connections.providers.title')}</CardTitle>
        <CardDescription>{t('connections.providers.description')}</CardDescription>
      </CardHeader>
      <CardContent>
        {#if providers.length === 0}
          <div
            class="flex flex-col items-center gap-2 rounded-lg border border-dashed border-border px-6 py-10 text-center"
          >
            <Link2 class="size-6 text-muted-foreground" aria-hidden="true" />
            <p class="text-sm font-medium text-foreground">
              {t('connections.providers.empty')}
            </p>
          </div>
        {:else}
          <ul class="grid gap-3">
            {#each providers as provider (provider.provider)}
              <li
                class="flex flex-col gap-3 rounded-lg border border-border p-4 sm:flex-row sm:items-center sm:justify-between"
              >
                <div class="grid gap-1.5">
                  <div class="flex flex-wrap items-center gap-2">
                    <h3 class="text-sm font-semibold text-foreground">
                      {provider.displayName}
                    </h3>
                    <Badge variant={provider.connected ? 'success' : 'outline'}>
                      {provider.connected
                        ? t('connections.providers.connected')
                        : t('connections.providers.notConnected')}
                    </Badge>
                    {#if provider.supportsPkce}
                      <Badge variant="secondary">
                        <ShieldCheck class="size-3.5 shrink-0" aria-hidden="true" />
                        PKCE
                      </Badge>
                    {/if}
                  </div>
                  {#if provider.defaultScopes.length > 0}
                    <p class="text-xs text-muted-foreground">
                      {t('connections.providers.defaultScopes')}:
                      <span class="font-mono">{provider.defaultScopes.join(', ')}</span>
                    </p>
                  {/if}
                </div>

                {#if canManage}
                  <div class="shrink-0">
                    <Button
                      variant={provider.connected ? 'outline' : 'default'}
                      size="sm"
                      disabled={connectingProvider === provider.provider}
                      onclick={() => void connectProvider(provider)}
                    >
                      <ExternalLink class="size-4 shrink-0" aria-hidden="true" />
                      {provider.connected
                        ? t('connections.providers.reconnect')
                        : t('connections.providers.connect')}
                    </Button>
                  </div>
                {/if}
              </li>
            {/each}
          </ul>
        {/if}
      </CardContent>
    </Card>

    <Card>
      <CardHeader>
        <CardTitle as="h2">{t('connections.list.title')}</CardTitle>
        <CardDescription>{t('connections.list.description')}</CardDescription>
      </CardHeader>
      <CardContent>
        {#if connections.length === 0}
          <div
            class="flex flex-col items-center gap-2 rounded-lg border border-dashed border-border px-6 py-10 text-center"
          >
            <Unlink class="size-6 text-muted-foreground" aria-hidden="true" />
            <p class="text-sm font-medium text-foreground">{t('connections.list.empty')}</p>
          </div>
        {:else}
          <Table caption={t('connections.list.title')}>
            <thead>
              <tr>
                <th scope="col">{t('connections.columns.provider')}</th>
                <th scope="col">{t('connections.columns.account')}</th>
                <th scope="col">{t('connections.columns.status')}</th>
                <th scope="col">{t('connections.columns.scopes')}</th>
                <th scope="col">{t('connections.columns.expires')}</th>
                <th scope="col"><span class="block text-end">{t('common.actions')}</span></th>
              </tr>
            </thead>
            <tbody>
              {#each connections as connection (connection.id)}
                <tr>
                  <td class="font-medium capitalize">{connection.provider}</td>
                  <td class="text-sm text-muted-foreground">
                    {connection.providerAccountLabel || connection.providerAccountId}
                  </td>
                  <td>
                    <Badge variant={statusVariant(connection.status)}>
                      {connectionStatusLabel(connection.status)}
                    </Badge>
                  </td>
                  <td class="font-mono text-xs text-muted-foreground">
                    {connection.scopes.length > 0 ? connection.scopes.join(', ') : '—'}
                  </td>
                  <td class="whitespace-nowrap text-xs text-muted-foreground tabular-nums">
                    {formatDate(connection.accessTokenExpiresAt) || '—'}
                  </td>
                  <td>
                    {#if canManage && connection.status !== 'revoked'}
                      <div class="flex justify-end gap-2">
                        {#if connection.hasRefreshToken}
                          <Button
                            variant="outline"
                            size="sm"
                            disabled={refreshingId === connection.id}
                            onclick={() => refreshConnection(connection)}
                          >
                            <RefreshCw class="size-4 shrink-0" aria-hidden="true" />
                            {t('connections.actions.refresh')}
                          </Button>
                        {/if}
                        <Button
                          variant="destructive"
                          size="sm"
                          onclick={() => requestRevoke(connection)}
                        >
                          <Unlink class="size-4 shrink-0" aria-hidden="true" />
                          {t('connections.actions.revoke')}
                        </Button>
                      </div>
                    {:else}
                      <span class="block text-end text-xs text-muted-foreground">—</span>
                    {/if}
                  </td>
                </tr>
              {/each}
            </tbody>
          </Table>
        {/if}
      </CardContent>
    </Card>

    <Dialog
      bind:open={revokeDialogOpen}
      title={t('connections.revoke.title')}
      description={revokeDescription}
      closeLabel={t('app.close')}
    >
      <p class="text-sm text-muted-foreground">{t('connections.revoke.warning')}</p>
      {#snippet footer()}
        <Button variant="outline" disabled={revoking} onclick={() => (revokeDialogOpen = false)}>
          {t('common.cancel')}
        </Button>
        <Button variant="destructive" disabled={revoking} onclick={confirmRevoke}>
          {t('connections.actions.revoke')}
        </Button>
      {/snippet}
    </Dialog>
  </div>
</SettingsLayout>
