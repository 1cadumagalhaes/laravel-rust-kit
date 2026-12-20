<script setup lang="ts">
import { ref } from 'vue';
import { Head, router } from '@inertiajs/vue3';
import {
  ExternalLink,
  Link2,
  RefreshCw,
  ShieldCheck,
  Unlink,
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
import Dialog from '@/components/ui/Dialog.vue';
import Table from '@/components/ui/Table.vue';
import SettingsLayout from '@/layouts/SettingsLayout.vue';
import { useI18n } from '@/composables/useI18n';
import { csrfHeaders, extractErrorMessage } from '@/lib/webauthn';
import type {
  ConnectionsSettingsPageProps,
  OAuthConnectionDto,
  OAuthConnectionStatusDto,
  OAuthProviderDto,
} from '@/types/oauth';

type BadgeVariant = 'default' | 'secondary' | 'destructive' | 'outline' | 'success' | 'warning' | 'info';

const props = defineProps<ConnectionsSettingsPageProps>();
const { t, formatDate } = useI18n();

const connectingProvider = ref<string | null>(null);
const refreshingId = ref<string | null>(null);
const revokeDialogOpen = ref(false);
const connectionToRevoke = ref<OAuthConnectionDto | null>(null);
const revoking = ref(false);
const errorMessage = ref<string | null>(null);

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
  try {
    const parsed = new URL(raw);
    return parsed.protocol === 'https:' || parsed.protocol === 'http:';
  } catch {
    return false;
  }
}

async function connectProvider(provider: OAuthProviderDto): Promise<void> {
  if (!props.canManage) {
    return;
  }
  errorMessage.value = null;
  connectingProvider.value = provider.provider;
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
      errorMessage.value = extractErrorMessage(payload, t('connections.errors.authorize'));
      return;
    }
    const data = payload as { authorizationUrl?: string } | null;
    if (data?.authorizationUrl && isSafeHttpUrl(data.authorizationUrl)) {
      window.location.assign(data.authorizationUrl);
    } else {
      errorMessage.value = t('connections.errors.authorize');
    }
  } catch {
    errorMessage.value = t('connections.errors.authorize');
  } finally {
    connectingProvider.value = null;
  }
}

function refreshConnection(connection: OAuthConnectionDto): void {
  if (!props.canManage) {
    return;
  }
  errorMessage.value = null;
  refreshingId.value = connection.id;
  router.post(
    `/oauth/connections/${encodeURIComponent(connection.id)}/refresh`,
    {},
    {
      preserveScroll: true,
      onError: () => {
        errorMessage.value = t('connections.errors.refresh');
      },
      onFinish: () => {
        refreshingId.value = null;
      },
    },
  );
}

function requestRevoke(connection: OAuthConnectionDto): void {
  connectionToRevoke.value = connection;
  revokeDialogOpen.value = true;
}

function confirmRevoke(): void {
  const target = connectionToRevoke.value;
  if (!target || !props.canManage) {
    return;
  }
  errorMessage.value = null;
  revoking.value = true;
  router.post(
    `/oauth/connections/${encodeURIComponent(target.id)}/revoke`,
    {},
    {
      preserveScroll: true,
      onSuccess: () => {
        revokeDialogOpen.value = false;
        connectionToRevoke.value = null;
      },
      onError: () => {
        errorMessage.value = t('connections.errors.revoke');
      },
      onFinish: () => {
        revoking.value = false;
      },
    },
  );
}
</script>

<template>
  <SettingsLayout>
    <Head :title="t('connections.title')" />

    <div class="flex flex-col gap-6">
      <header class="grid gap-1">
        <h1 class="text-2xl font-semibold tracking-tight">{{ t('connections.title') }}</h1>
        <p class="text-sm text-muted-foreground">{{ t('connections.description') }}</p>
      </header>

      <Alert v-if="errorMessage" variant="destructive" role="alert">
        <AlertDescription>{{ errorMessage }}</AlertDescription>
      </Alert>

      <Card>
        <CardHeader>
          <CardTitle as="h2">{{ t('connections.providers.title') }}</CardTitle>
          <CardDescription>{{ t('connections.providers.description') }}</CardDescription>
        </CardHeader>
        <CardContent>
          <div
            v-if="props.providers.length === 0"
            class="flex flex-col items-center gap-2 rounded-lg border border-dashed border-border px-6 py-10 text-center"
          >
            <Link2 class="size-6 text-muted-foreground" aria-hidden="true" />
            <p class="text-sm font-medium text-foreground">
              {{ t('connections.providers.empty') }}
            </p>
          </div>

          <ul v-else class="grid gap-3">
            <li
              v-for="provider in props.providers"
              :key="provider.provider"
              class="flex flex-col gap-3 rounded-lg border border-border p-4 sm:flex-row sm:items-center sm:justify-between"
            >
              <div class="grid gap-1.5">
                <div class="flex flex-wrap items-center gap-2">
                  <h3 class="text-sm font-semibold text-foreground">
                    {{ provider.displayName }}
                  </h3>
                  <Badge :variant="provider.connected ? 'success' : 'outline'">
                    {{
                      provider.connected
                        ? t('connections.providers.connected')
                        : t('connections.providers.notConnected')
                    }}
                  </Badge>
                  <Badge v-if="provider.supportsPkce" variant="secondary">
                    <ShieldCheck class="size-3.5 shrink-0" aria-hidden="true" />
                    PKCE
                  </Badge>
                </div>
                <p v-if="provider.defaultScopes.length > 0" class="text-xs text-muted-foreground">
                  {{ t('connections.providers.defaultScopes') }}:
                  <span class="font-mono">{{ provider.defaultScopes.join(', ') }}</span>
                </p>
              </div>

              <div v-if="props.canManage" class="shrink-0">
                <Button
                  :variant="provider.connected ? 'outline' : 'default'"
                  size="sm"
                  :disabled="connectingProvider === provider.provider"
                  @click="connectProvider(provider)"
                >
                  <ExternalLink class="size-4 shrink-0" aria-hidden="true" />
                  {{
                    provider.connected
                      ? t('connections.providers.reconnect')
                      : t('connections.providers.connect')
                  }}
                </Button>
              </div>
            </li>
          </ul>
        </CardContent>
      </Card>

      <Card>
        <CardHeader>
          <CardTitle as="h2">{{ t('connections.list.title') }}</CardTitle>
          <CardDescription>{{ t('connections.list.description') }}</CardDescription>
        </CardHeader>
        <CardContent>
          <div
            v-if="props.connections.length === 0"
            class="flex flex-col items-center gap-2 rounded-lg border border-dashed border-border px-6 py-10 text-center"
          >
            <Unlink class="size-6 text-muted-foreground" aria-hidden="true" />
            <p class="text-sm font-medium text-foreground">{{ t('connections.list.empty') }}</p>
          </div>

          <Table v-else :caption="t('connections.list.title')">
            <thead>
              <tr>
                <th scope="col">{{ t('connections.columns.provider') }}</th>
                <th scope="col">{{ t('connections.columns.account') }}</th>
                <th scope="col">{{ t('connections.columns.status') }}</th>
                <th scope="col">{{ t('connections.columns.scopes') }}</th>
                <th scope="col">{{ t('connections.columns.expires') }}</th>
                <th scope="col"><span class="block text-end">{{ t('common.actions') }}</span></th>
              </tr>
            </thead>
            <tbody>
              <tr v-for="connection in props.connections" :key="connection.id">
                <td class="font-medium capitalize">{{ connection.provider }}</td>
                <td class="text-sm text-muted-foreground">
                  {{ connection.providerAccountLabel || connection.providerAccountId }}
                </td>
                <td>
                  <Badge :variant="statusVariant(connection.status)">
                    {{ connectionStatusLabel(connection.status) }}
                  </Badge>
                </td>
                <td class="font-mono text-xs text-muted-foreground">
                  {{ connection.scopes.length > 0 ? connection.scopes.join(', ') : '—' }}
                </td>
                <td class="whitespace-nowrap text-xs text-muted-foreground tabular-nums">
                  {{ formatDate(connection.accessTokenExpiresAt) || '—' }}
                </td>
                <td>
                  <div v-if="props.canManage && connection.status !== 'revoked'" class="flex justify-end gap-2">
                    <Button
                      v-if="connection.hasRefreshToken"
                      variant="outline"
                      size="sm"
                      :disabled="refreshingId === connection.id"
                      @click="refreshConnection(connection)"
                    >
                      <RefreshCw class="size-4 shrink-0" aria-hidden="true" />
                      {{ t('connections.actions.refresh') }}
                    </Button>
                    <Button
                      variant="destructive"
                      size="sm"
                      @click="requestRevoke(connection)"
                    >
                      <Unlink class="size-4 shrink-0" aria-hidden="true" />
                      {{ t('connections.actions.revoke') }}
                    </Button>
                  </div>
                  <span v-else class="block text-end text-xs text-muted-foreground">—</span>
                </td>
              </tr>
            </tbody>
          </Table>
        </CardContent>
      </Card>

      <Dialog
        v-model:open="revokeDialogOpen"
        :title="t('connections.revoke.title')"
        :description="
          connectionToRevoke
            ? t('connections.revoke.description', { provider: connectionToRevoke.provider })
            : ''
        "
        :close-label="t('app.close')"
      >
        <p class="text-sm text-muted-foreground">{{ t('connections.revoke.warning') }}</p>
        <template #footer>
          <Button variant="outline" :disabled="revoking" @click="revokeDialogOpen = false">
            {{ t('common.cancel') }}
          </Button>
          <Button variant="destructive" :disabled="revoking" @click="confirmRevoke">
            {{ t('connections.actions.revoke') }}
          </Button>
        </template>
      </Dialog>
    </div>
  </SettingsLayout>
</template>
