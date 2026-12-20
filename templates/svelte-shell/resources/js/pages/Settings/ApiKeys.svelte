<script lang="ts">
  import { router } from '@inertiajs/svelte';
  import { Check, Copy, KeyRound, Plus, Trash2, TriangleAlert } from '@lucide/svelte';
  import { untrack } from 'svelte';
  import Alert from '@/components/ui/Alert.svelte';
  import AlertDescription from '@/components/ui/AlertDescription.svelte';
  import AlertTitle from '@/components/ui/AlertTitle.svelte';
  import Badge from '@/components/ui/Badge.svelte';
  import Button from '@/components/ui/Button.svelte';
  import Card from '@/components/ui/Card.svelte';
  import CardContent from '@/components/ui/CardContent.svelte';
  import CardDescription from '@/components/ui/CardDescription.svelte';
  import CardHeader from '@/components/ui/CardHeader.svelte';
  import CardTitle from '@/components/ui/CardTitle.svelte';
  import Dialog from '@/components/ui/Dialog.svelte';
  import Input from '@/components/ui/Input.svelte';
  import Label from '@/components/ui/Label.svelte';
  import Select from '@/components/ui/Select.svelte';
  import Table from '@/components/ui/Table.svelte';
  import type { SelectOption } from '@/components/ui/types';
  import SettingsLayout from '@/layouts/SettingsLayout.svelte';
  import { useI18n } from '@/lib/i18n.svelte';
  import { csrfHeaders, extractErrorMessage } from '@/lib/webauthn';
  import type {
    ApiKeyDto,
    ApiKeyEnvironment,
    ApiKeysPageProps,
    CreatedApiKeyResponseDto,
  } from '@/types/api';

  type BadgeVariant =
    | 'default'
    | 'secondary'
    | 'destructive'
    | 'outline'
    | 'success'
    | 'warning'
    | 'info';

  let {
    keys = [],
    availableScopes = [],
    environments = [],
    defaultEnvironment,
    canManage = false,
    defaultRateLimitPerMinute = 0,
    maxRateLimitPerMinute = 0,
  }: ApiKeysPageProps = $props();

  const i18n = useI18n();
  const t = i18n.t;
  const formatDate = i18n.formatDate;
  const formatNumber = i18n.formatNumber;

  let keysList = $state<ApiKeyDto[]>(untrack(() => [...keys]));
  let createDialogOpen = $state(false);
  let revokeDialogOpen = $state(false);
  let keyToRevoke = $state<ApiKeyDto | null>(null);

  let name = $state('');
  let environment = $state<ApiKeyEnvironment>(untrack(() => defaultEnvironment));
  let selectedScopes = $state<string[]>([]);
  let rateLimitInput = $state(untrack(() => String(defaultRateLimitPerMinute)));
  let expiresAtInput = $state('');

  let creating = $state(false);
  let revoking = $state(false);
  let revealedSecret = $state<string | null>(null);
  let revealedName = $state('');
  let copied = $state(false);
  let errorMessage = $state<string | null>(null);

  const environmentOptions = $derived<SelectOption[]>(
    environments.map((env) => ({
      value: env,
      label: env === 'live' ? t('apiKeys.env.live') : t('apiKeys.env.test'),
    })),
  );

  const revokeDescription = $derived(
    keyToRevoke ? t('apiKeys.revoke.description', { name: keyToRevoke.name }) : '',
  );

  const submitDisabled = $derived(
    creating || name.trim() === '' || selectedScopes.length === 0,
  );

  function setEnvironment(value: string): void {
    if (value === 'live' || value === 'test') {
      environment = value;
    }
  }

  function toggleScope(scope: string): void {
    if (selectedScopes.includes(scope)) {
      selectedScopes = selectedScopes.filter((item) => item !== scope);
    } else {
      selectedScopes = [...selectedScopes, scope];
    }
  }

  function openCreateDialog(): void {
    errorMessage = null;
    name = '';
    environment = defaultEnvironment;
    selectedScopes = availableScopes.slice(0, 1).map((option) => option.scope);
    rateLimitInput = String(defaultRateLimitPerMinute);
    expiresAtInput = '';
    createDialogOpen = true;
  }

  function keyStatus(item: ApiKeyDto): 'revoked' | 'expired' | 'active' {
    if (item.revokedAt !== null) {
      return 'revoked';
    }
    if (item.expiresAt !== null) {
      const expiry = new Date(item.expiresAt);
      if (!Number.isNaN(expiry.getTime()) && expiry.getTime() <= Date.now()) {
        return 'expired';
      }
    }
    return 'active';
  }

  function keyStatusVariant(item: ApiKeyDto): BadgeVariant {
    const status = keyStatus(item);
    if (status === 'active') {
      return 'success';
    }
    return status === 'expired' ? 'warning' : 'outline';
  }

  function keyStatusLabel(item: ApiKeyDto): string {
    const status = keyStatus(item);
    if (status === 'active') {
      return t('apiKeys.status.active');
    }
    return status === 'expired' ? t('apiKeys.status.expired') : t('apiKeys.status.revoked');
  }

  function rateLimitLabel(item: ApiKeyDto): string {
    return item.rateLimitPerMinute !== null
      ? `${formatNumber(item.rateLimitPerMinute)}/min`
      : '—';
  }

  async function createKey(): Promise<void> {
    errorMessage = null;
    const trimmedName = name.trim();
    if (trimmedName === '') {
      errorMessage = t('apiKeys.errors.nameRequired');
      return;
    }
    if (selectedScopes.length === 0) {
      errorMessage = t('apiKeys.errors.scopesRequired');
      return;
    }

    let rateLimitPerMinute: number | null = null;
    const rawLimit = rateLimitInput.trim();
    if (rawLimit !== '') {
      const parsed = Number(rawLimit);
      if (!Number.isInteger(parsed) || parsed < 1 || parsed > maxRateLimitPerMinute) {
        errorMessage = t('apiKeys.errors.rateLimitRange', {
          max: formatNumber(maxRateLimitPerMinute),
        });
        return;
      }
      rateLimitPerMinute = parsed;
    }

    let expiresAt: string | null = null;
    if (expiresAtInput.trim() !== '') {
      const parsedDate = new Date(expiresAtInput);
      if (Number.isNaN(parsedDate.getTime()) || parsedDate.getTime() <= Date.now()) {
        errorMessage = t('apiKeys.errors.invalidExpiry');
        return;
      }
      expiresAt = parsedDate.toISOString();
    }

    creating = true;
    try {
      const response = await fetch('/settings/api-keys', {
        method: 'POST',
        headers: csrfHeaders(),
        credentials: 'same-origin',
        body: JSON.stringify({
          name: trimmedName,
          environment,
          scopes: selectedScopes,
          rateLimitPerMinute,
          expiresAt,
        }),
      });
      const payload: unknown = await response.json().catch(() => null);
      if (!response.ok) {
        errorMessage = extractErrorMessage(payload, t('apiKeys.errors.create'));
        return;
      }
      const created = payload as Partial<CreatedApiKeyResponseDto> | null;
      if (created?.apiKey) {
        keysList = [created.apiKey, ...keysList];
        revealedName = created.apiKey.name;
      }
      if (created?.plaintextKey) {
        revealedSecret = created.plaintextKey;
        copied = false;
      }
      createDialogOpen = false;
    } catch {
      errorMessage = t('apiKeys.errors.create');
    } finally {
      creating = false;
    }
  }

  async function copySecret(): Promise<void> {
    if (!revealedSecret || typeof navigator === 'undefined' || !navigator.clipboard) {
      return;
    }
    try {
      await navigator.clipboard.writeText(revealedSecret);
      copied = true;
    } catch {
      copied = false;
    }
  }

  function dismissSecret(): void {
    revealedSecret = null;
    revealedName = '';
    copied = false;
  }

  function requestRevoke(item: ApiKeyDto): void {
    keyToRevoke = item;
    revokeDialogOpen = true;
  }

  function confirmRevoke(): void {
    const target = keyToRevoke;
    if (!target || !canManage) {
      return;
    }
    errorMessage = null;
    revoking = true;
    router.delete(`/settings/api-keys/${encodeURIComponent(target.id)}`, {
      preserveScroll: true,
      onSuccess: () => {
        keysList = keysList.map((item) =>
          item.id === target.id ? { ...item, revokedAt: new Date().toISOString() } : item,
        );
        revokeDialogOpen = false;
        keyToRevoke = null;
      },
      onError: () => {
        errorMessage = t('apiKeys.errors.revoke');
      },
      onFinish: () => {
        revoking = false;
      },
    });
  }
</script>

<svelte:head>
  <title>{t('apiKeys.title')}</title>
</svelte:head>

<SettingsLayout>
  <div class="flex flex-col gap-6">
    <header class="flex flex-col gap-3 sm:flex-row sm:items-start sm:justify-between">
      <div class="grid gap-1">
        <h1 class="text-2xl font-semibold tracking-tight">{t('apiKeys.title')}</h1>
        <p class="text-sm text-muted-foreground">{t('apiKeys.description')}</p>
      </div>

      {#if canManage}
        <Button onclick={openCreateDialog}>
          <Plus class="size-4 shrink-0" aria-hidden="true" />
          {t('apiKeys.actions.create')}
        </Button>
      {/if}
    </header>

    {#if revealedSecret}
      <div role="alert">
        <Alert variant="warning">
          <TriangleAlert class="mt-0.5 size-5 shrink-0 text-warning" aria-hidden="true" />
          <div class="grid min-w-0 flex-1 gap-2">
            <AlertTitle>{t('apiKeys.reveal.title', { name: revealedName })}</AlertTitle>
            <AlertDescription class="grid gap-3">
              <p>{t('apiKeys.reveal.warning')}</p>
              <div class="flex flex-col gap-2 sm:flex-row sm:items-center">
                <code
                  class="block min-w-0 flex-1 select-all overflow-x-auto rounded-md border border-border bg-background px-3 py-2 font-mono text-xs text-foreground"
                >
                  {revealedSecret}
                </code>
                <div class="flex shrink-0 items-center gap-2">
                  <Button variant="outline" size="sm" onclick={copySecret}>
                    {#if copied}
                      <Check class="size-4 shrink-0 text-success" aria-hidden="true" />
                    {:else}
                      <Copy class="size-4 shrink-0" aria-hidden="true" />
                    {/if}
                    {copied ? t('apiKeys.reveal.copied') : t('apiKeys.reveal.copy')}
                  </Button>
                  <Button variant="ghost" size="sm" onclick={dismissSecret}>
                    {t('app.dismiss')}
                  </Button>
                </div>
              </div>
            </AlertDescription>
          </div>
        </Alert>
      </div>
    {/if}

    {#if errorMessage}
      <div role="alert">
        <Alert variant="destructive">
          <AlertDescription>{errorMessage}</AlertDescription>
        </Alert>
      </div>
    {/if}

    <Card>
      <CardHeader>
        <CardTitle as="h2">{t('apiKeys.list.title')}</CardTitle>
        <CardDescription class="tabular-nums">
          {t('apiKeys.list.description', { max: formatNumber(maxRateLimitPerMinute) })}
        </CardDescription>
      </CardHeader>
      <CardContent>
        {#if keysList.length === 0}
          <div
            class="flex flex-col items-center gap-2 rounded-lg border border-dashed border-border px-6 py-12 text-center"
          >
            <KeyRound class="size-6 text-muted-foreground" aria-hidden="true" />
            <p class="text-sm font-medium text-foreground">{t('apiKeys.empty.title')}</p>
            <p class="text-sm text-muted-foreground">{t('apiKeys.empty.description')}</p>
          </div>
        {:else}
          <Table caption={t('apiKeys.list.title')}>
            <thead>
              <tr>
                <th scope="col">{t('apiKeys.columns.name')}</th>
                <th scope="col">{t('apiKeys.columns.prefix')}</th>
                <th scope="col">{t('apiKeys.columns.scopes')}</th>
                <th scope="col"
                  ><span class="block text-end">{t('apiKeys.columns.rateLimit')}</span></th
                >
                <th scope="col">{t('apiKeys.columns.lastUsed')}</th>
                <th scope="col">{t('apiKeys.columns.status')}</th>
                <th scope="col"><span class="block text-end">{t('common.actions')}</span></th>
              </tr>
            </thead>
            <tbody>
              {#each keysList as item (item.id)}
                <tr>
                  <td>
                    <div class="grid gap-0.5">
                      <span class="font-medium text-foreground">{item.name}</span>
                      <span class="text-xs uppercase text-muted-foreground">
                        {item.environment}
                      </span>
                    </div>
                  </td>
                  <td class="whitespace-nowrap font-mono text-xs tabular-nums">
                    {item.keyPrefix}…
                  </td>
                  <td class="font-mono text-xs text-muted-foreground">
                    {item.scopes.join(', ')}
                  </td>
                  <td class="whitespace-nowrap tabular-nums">
                    <span class="block text-end">{rateLimitLabel(item)}</span>
                  </td>
                  <td class="whitespace-nowrap text-xs text-muted-foreground tabular-nums">
                    {formatDate(item.lastUsedAt) || '—'}
                  </td>
                  <td>
                    <Badge variant={keyStatusVariant(item)}>{keyStatusLabel(item)}</Badge>
                  </td>
                  <td>
                    {#if canManage && item.revokedAt === null}
                      <div class="flex justify-end">
                        <Button variant="destructive" size="sm" onclick={() => requestRevoke(item)}>
                          <Trash2 class="size-4 shrink-0" aria-hidden="true" />
                          {t('apiKeys.actions.revoke')}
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
      bind:open={createDialogOpen}
      title={t('apiKeys.create.title')}
      description={t('apiKeys.create.description')}
      closeLabel={t('app.close')}
    >
      <form
        class="grid gap-4"
        novalidate
        onsubmit={(event) => {
          event.preventDefault();
          void createKey();
        }}
      >
        <div class="grid gap-1.5">
          <Label for="api-key-name">{t('apiKeys.fields.name')}</Label>
          <Input
            id="api-key-name"
            bind:value={name}
            placeholder={t('apiKeys.fields.namePlaceholder')}
            disabled={creating}
            required
          />
        </div>

        <div class="grid gap-4 sm:grid-cols-2">
          <div class="grid gap-1.5">
            <Label for="api-key-env">{t('apiKeys.fields.environment')}</Label>
            <Select
              id="api-key-env"
              value={environment}
              options={environmentOptions}
              disabled={creating}
              onValueChange={setEnvironment}
            />
          </div>

          <div class="grid gap-1.5">
            <Label for="api-key-rate-limit">{t('apiKeys.fields.rateLimit')}</Label>
            <Input
              id="api-key-rate-limit"
              bind:value={rateLimitInput}
              type="number"
              min="1"
              max={maxRateLimitPerMinute}
              class="tabular-nums"
              disabled={creating}
            />
          </div>
        </div>

        <div class="grid gap-1.5">
          <Label for="api-key-expires">{t('apiKeys.fields.expiresAt')}</Label>
          <Input
            id="api-key-expires"
            bind:value={expiresAtInput}
            type="datetime-local"
            disabled={creating}
          />
        </div>

        <fieldset class="grid gap-2">
          <legend class="text-sm font-medium text-foreground">
            {t('apiKeys.fields.scopes')}
          </legend>
          {#if availableScopes.length === 0}
            <p class="text-xs text-muted-foreground">{t('apiKeys.fields.noScopes')}</p>
          {:else}
            <div class="grid max-h-48 gap-1.5 overflow-y-auto rounded-lg border border-border p-3">
              {#each availableScopes as option (option.scope)}
                <label class="flex cursor-pointer items-center gap-2.5 text-sm">
                  <input
                    type="checkbox"
                    checked={selectedScopes.includes(option.scope)}
                    disabled={creating}
                    class="size-4 accent-primary"
                    onchange={() => toggleScope(option.scope)}
                  />
                  <span class="min-w-0 truncate">
                    <span class="font-medium text-foreground">{option.label}</span>
                    <span class="ms-1.5 font-mono text-xs text-muted-foreground">
                      {option.scope}
                    </span>
                  </span>
                </label>
              {/each}
            </div>
          {/if}
        </fieldset>

        <div class="flex flex-wrap justify-end gap-2 pt-2">
          <Button variant="outline" disabled={creating} onclick={() => (createDialogOpen = false)}>
            {t('common.cancel')}
          </Button>
          <Button type="submit" disabled={submitDisabled}>
            {creating ? t('apiKeys.actions.creating') : t('apiKeys.actions.create')}
          </Button>
        </div>
      </form>
    </Dialog>

    <Dialog
      bind:open={revokeDialogOpen}
      title={t('apiKeys.revoke.title')}
      description={revokeDescription}
      closeLabel={t('app.close')}
    >
      <p class="text-sm text-muted-foreground">{t('apiKeys.revoke.warning')}</p>
      {#snippet footer()}
        <Button variant="outline" disabled={revoking} onclick={() => (revokeDialogOpen = false)}>
          {t('common.cancel')}
        </Button>
        <Button variant="destructive" disabled={revoking} onclick={confirmRevoke}>
          {t('apiKeys.actions.revoke')}
        </Button>
      {/snippet}
    </Dialog>
  </div>
</SettingsLayout>
