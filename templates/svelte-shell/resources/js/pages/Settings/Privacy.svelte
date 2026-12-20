<script lang="ts">
  import {
    CheckCircle2,
    Download,
    FileDown,
    ShieldAlert,
    ShieldCheck,
    Trash2,
    TriangleAlert,
  } from '@lucide/svelte';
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
    PrivacyConsentDto,
    PrivacyConsentStatusDto,
    PrivacyDeletionModeDto,
    PrivacyDeletionRequestDto,
    PrivacyDeletionScopeDto,
    PrivacyDeletionStatusDto,
    PrivacyExportRequestDto,
    PrivacyExportStatusDto,
    PrivacySettingsPageProps,
  } from '@/types/privacy';

  interface SoleOwnerBlockPayload {
    accountId: string;
    accountName: string | null;
    memberCount: number;
    reason: string;
  }

  type BadgeVariant =
    | 'default'
    | 'secondary'
    | 'destructive'
    | 'outline'
    | 'success'
    | 'warning'
    | 'info';

  let {
    exports: initialExports = [],
    consents: initialConsents = [],
    deletions: initialDeletions = [],
    allowSelfDeletion = false,
  }: PrivacySettingsPageProps = $props();

  const i18n = useI18n();
  const t = i18n.t;
  const formatDate = i18n.formatDate;
  const formatNumber = i18n.formatNumber;

  let exportsList = $state<PrivacyExportRequestDto[]>(untrack(() => [...initialExports]));
  let consentsList = $state<PrivacyConsentDto[]>(untrack(() => [...initialConsents]));
  let deletionsList = $state<PrivacyDeletionRequestDto[]>(untrack(() => [...initialDeletions]));

  let exportScope = $state<'account' | 'global'>('account');
  let requestingExport = $state(false);
  let downloadingExportId = $state<string | null>(null);

  let consentPurpose = $state('');
  let consentPolicyVersion = $state('1.0');
  let consentSource = $state('privacy_settings');
  let savingConsent = $state(false);
  let withdrawingPurpose = $state<string | null>(null);

  let deletionMode = $state<PrivacyDeletionModeDto>('delete');
  let deletionScope = $state<PrivacyDeletionScopeDto>('account');
  let deletionReason = $state('');
  let deletionDialogOpen = $state(false);
  let requestingDeletion = $state(false);
  let soleOwnerBlocks = $state<SoleOwnerBlockPayload[]>([]);

  let errorMessage = $state<string | null>(null);
  let statusMessage = $state<string | null>(null);

  const scopeOptions = $derived<SelectOption[]>([
    { value: 'account', label: t('privacy.scope.account') },
    { value: 'global', label: t('privacy.scope.global') },
  ]);

  const deletionModeOptions = $derived<SelectOption[]>([
    { value: 'delete', label: t('privacy.deletion.mode.delete') },
    { value: 'anonymize', label: t('privacy.deletion.mode.anonymize') },
  ]);

  const grantDisabled = $derived(
    savingConsent ||
      consentPurpose.trim() === '' ||
      consentPolicyVersion.trim() === '',
  );

  const deletionDialogDescription = $derived(
    t('privacy.deletion.dialogDescription', {
      mode:
        deletionMode === 'delete'
          ? t('privacy.deletion.mode.delete')
          : t('privacy.deletion.mode.anonymize'),
      scope:
        deletionScope === 'account'
          ? t('privacy.scope.account')
          : t('privacy.scope.global'),
    }),
  );

  function exportStatusVariant(status: PrivacyExportStatusDto): BadgeVariant {
    switch (status) {
      case 'completed':
        return 'success';
      case 'failed':
        return 'destructive';
      case 'expired':
        return 'outline';
      case 'processing':
        return 'info';
      default:
        return 'warning';
    }
  }

  function deletionStatusVariant(status: PrivacyDeletionStatusDto): BadgeVariant {
    switch (status) {
      case 'completed':
        return 'success';
      case 'retained':
        return 'warning';
      case 'blocked_sole_owner':
      case 'failed':
        return 'destructive';
      case 'processing':
        return 'info';
      default:
        return 'outline';
    }
  }

  function formatBytes(bytes: number | null): string {
    if (bytes === null || !Number.isFinite(bytes)) {
      return '—';
    }
    if (bytes < 1024) {
      return `${formatNumber(bytes)} B`;
    }
    const units = ['KB', 'MB', 'GB'];
    let value = bytes / 1024;
    let index = 0;
    while (value >= 1024 && index < units.length - 1) {
      value /= 1024;
      index += 1;
    }
    const unit = units[index] ?? 'GB';
    return `${formatNumber(value, { maximumFractionDigits: 1 })} ${unit}`;
  }

  function exportStatusLabel(status: PrivacyExportStatusDto): string {
    switch (status) {
      case 'pending':
        return t('privacy.exports.status.pending');
      case 'processing':
        return t('privacy.exports.status.processing');
      case 'completed':
        return t('privacy.exports.status.completed');
      case 'failed':
        return t('privacy.exports.status.failed');
      case 'expired':
        return t('privacy.exports.status.expired');
    }
  }

  function consentStatusLabel(status: PrivacyConsentStatusDto): string {
    switch (status) {
      case 'granted':
        return t('privacy.consents.status.granted');
      case 'withdrawn':
        return t('privacy.consents.status.withdrawn');
    }
  }

  function deletionModeLabel(mode: PrivacyDeletionModeDto): string {
    switch (mode) {
      case 'delete':
        return t('privacy.deletion.mode.delete');
      case 'anonymize':
        return t('privacy.deletion.mode.anonymize');
    }
  }

  function deletionStatusLabel(status: PrivacyDeletionStatusDto): string {
    switch (status) {
      case 'pending':
        return t('privacy.deletion.status.pending');
      case 'processing':
        return t('privacy.deletion.status.processing');
      case 'completed':
        return t('privacy.deletion.status.completed');
      case 'retained':
        return t('privacy.deletion.status.retained');
      case 'blocked_sole_owner':
        return t('privacy.deletion.status.blocked_sole_owner');
      case 'failed':
        return t('privacy.deletion.status.failed');
    }
  }

  function isSafeUrl(raw: string): boolean {
    const trimmed = raw.trim();
    if (trimmed === '' || trimmed.includes('\\') || trimmed.startsWith('//')) {
      return false;
    }
    try {
      const origin = typeof window !== 'undefined' ? window.location.origin : 'http://localhost';
      const parsed = new URL(trimmed, origin);
      if (parsed.protocol !== 'http:' && parsed.protocol !== 'https:') {
        return false;
      }
      if (trimmed.startsWith('/')) {
        return parsed.origin === origin;
      }
      return true;
    } catch {
      return false;
    }
  }

  function setExportScope(value: string): void {
    if (value === 'account' || value === 'global') {
      exportScope = value;
    }
  }

  function setDeletionMode(value: string): void {
    if (value === 'delete' || value === 'anonymize') {
      deletionMode = value;
    }
  }

  function setDeletionScope(value: string): void {
    if (value === 'account' || value === 'global') {
      deletionScope = value;
    }
  }

  function openExportUrl(downloadUrl: string | null | undefined): boolean {
    if (!downloadUrl || !isSafeUrl(downloadUrl)) {
      return false;
    }
    window.open(downloadUrl, '_blank', 'noopener,noreferrer');
    return true;
  }

  function upsertExport(item: PrivacyExportRequestDto): void {
    exportsList = [item, ...exportsList.filter((row) => row.id !== item.id)];
  }

  function upsertConsent(item: PrivacyConsentDto): void {
    consentsList = [item, ...consentsList.filter((row) => row.id !== item.id)];
  }

  function upsertDeletion(item: PrivacyDeletionRequestDto): void {
    deletionsList = [item, ...deletionsList.filter((row) => row.id !== item.id)];
  }

  async function requestExport(): Promise<void> {
    requestingExport = true;
    errorMessage = null;
    statusMessage = null;
    try {
      const response = await fetch('/settings/privacy/exports', {
        method: 'POST',
        headers: csrfHeaders(),
        credentials: 'same-origin',
        body: JSON.stringify({ scope: exportScope }),
      });
      const payload: unknown = await response.json().catch(() => null);
      if (!response.ok) {
        errorMessage = extractErrorMessage(payload, t('privacy.errors.export'));
        return;
      }
      const data = payload as
        | { export?: PrivacyExportRequestDto; downloadUrl?: string | null }
        | null;
      if (data?.export) {
        upsertExport(data.export);
      }
      openExportUrl(data?.downloadUrl);
      statusMessage = t('privacy.exports.requested');
    } catch {
      errorMessage = t('privacy.errors.export');
    } finally {
      requestingExport = false;
    }
  }

  async function mintExportDownload(exportRow: PrivacyExportRequestDto): Promise<void> {
    downloadingExportId = exportRow.id;
    errorMessage = null;
    try {
      const response = await fetch(
        `/settings/privacy/exports/${encodeURIComponent(exportRow.id)}/download-url`,
        {
          method: 'POST',
          headers: csrfHeaders(),
          credentials: 'same-origin',
        },
      );
      const payload: unknown = await response.json().catch(() => null);
      if (!response.ok) {
        errorMessage = extractErrorMessage(payload, t('privacy.errors.downloadExport'));
        return;
      }
      const data = payload as
        | { export?: PrivacyExportRequestDto; downloadUrl?: string | null }
        | null;
      if (data?.export) {
        upsertExport(data.export);
      }
      if (!openExportUrl(data?.downloadUrl)) {
        errorMessage = t('privacy.errors.downloadExport');
      }
    } catch {
      errorMessage = t('privacy.errors.downloadExport');
    } finally {
      downloadingExportId = null;
    }
  }

  async function grantConsent(): Promise<void> {
    const purpose = consentPurpose.trim();
    const policyVersion = consentPolicyVersion.trim();
    errorMessage = null;
    statusMessage = null;
    if (purpose === '' || policyVersion === '') {
      errorMessage = t('privacy.errors.consentFields');
      return;
    }
    savingConsent = true;
    try {
      const response = await fetch('/settings/privacy/consents', {
        method: 'POST',
        headers: csrfHeaders(),
        credentials: 'same-origin',
        body: JSON.stringify({
          purpose,
          policyVersion,
          source: consentSource.trim() || 'privacy_settings',
        }),
      });
      const payload: unknown = await response.json().catch(() => null);
      if (!response.ok) {
        errorMessage = extractErrorMessage(payload, t('privacy.errors.consentSave'));
        return;
      }
      const data = payload as { consent?: PrivacyConsentDto } | null;
      if (data?.consent) {
        upsertConsent(data.consent);
      }
      consentPurpose = '';
      statusMessage = t('privacy.consents.granted');
    } catch {
      errorMessage = t('privacy.errors.consentSave');
    } finally {
      savingConsent = false;
    }
  }

  async function withdrawConsent(purpose: string): Promise<void> {
    withdrawingPurpose = purpose;
    errorMessage = null;
    statusMessage = null;
    try {
      const response = await fetch('/settings/privacy/consents/withdraw', {
        method: 'POST',
        headers: csrfHeaders(),
        credentials: 'same-origin',
        body: JSON.stringify({ purpose }),
      });
      const payload: unknown = await response.json().catch(() => null);
      if (!response.ok) {
        errorMessage = extractErrorMessage(payload, t('privacy.errors.consentWithdraw'));
        return;
      }
      const data = payload as { consent?: PrivacyConsentDto } | null;
      if (data?.consent) {
        upsertConsent(data.consent);
      }
      statusMessage = t('privacy.consents.withdrawn');
    } catch {
      errorMessage = t('privacy.errors.consentWithdraw');
    } finally {
      withdrawingPurpose = null;
    }
  }

  async function submitDeletion(): Promise<void> {
    requestingDeletion = true;
    errorMessage = null;
    statusMessage = null;
    soleOwnerBlocks = [];
    try {
      const response = await fetch('/settings/privacy/deletions', {
        method: 'POST',
        headers: csrfHeaders(),
        credentials: 'same-origin',
        body: JSON.stringify({
          mode: deletionMode,
          scope: deletionScope,
          reason: deletionReason.trim() || null,
        }),
      });
      const payload: unknown = await response.json().catch(() => null);
      if (response.status === 409) {
        const conflict = payload as
          | { error?: string; blocks?: SoleOwnerBlockPayload[] }
          | null;
        soleOwnerBlocks = Array.isArray(conflict?.blocks) ? conflict.blocks : [];
        errorMessage = soleOwnerBlocks.length > 0 ? null : t('privacy.deletion.blockedTitle');
        deletionDialogOpen = false;
        return;
      }
      if (!response.ok) {
        errorMessage = extractErrorMessage(payload, t('privacy.errors.deletion'));
        deletionDialogOpen = false;
        return;
      }
      const data = payload as { deletion?: PrivacyDeletionRequestDto } | null;
      if (data?.deletion) {
        upsertDeletion(data.deletion);
      }
      deletionReason = '';
      deletionDialogOpen = false;
      statusMessage = t('privacy.deletion.requested');
    } catch {
      errorMessage = t('privacy.errors.deletion');
      deletionDialogOpen = false;
    } finally {
      requestingDeletion = false;
    }
  }
</script>

<svelte:head>
  <title>{t('privacy.title')}</title>
</svelte:head>

<SettingsLayout>
  <div class="flex flex-col gap-6">
    <header class="grid gap-1">
      <h1 class="text-2xl font-semibold tracking-tight">{t('privacy.title')}</h1>
      <p class="text-sm text-muted-foreground">{t('privacy.description')}</p>
    </header>

    {#if errorMessage}
      <div role="alert">
        <Alert variant="destructive">
          <TriangleAlert class="mt-0.5 size-4 shrink-0 text-destructive" aria-hidden="true" />
          <AlertDescription>{errorMessage}</AlertDescription>
        </Alert>
      </div>
    {/if}

    {#if statusMessage}
      <div role="status">
        <Alert variant="success">
          <CheckCircle2 class="mt-0.5 size-4 shrink-0 text-success" aria-hidden="true" />
          <AlertDescription>{statusMessage}</AlertDescription>
        </Alert>
      </div>
    {/if}

    {#if soleOwnerBlocks.length > 0}
      <div role="alert">
        <Alert variant="destructive">
          <ShieldAlert class="mt-0.5 size-5 shrink-0 text-destructive" aria-hidden="true" />
          <div class="grid gap-2">
            <AlertTitle>{t('privacy.deletion.blockedTitle')}</AlertTitle>
            <AlertDescription>
              <p class="mb-2">{t('privacy.deletion.blockedDescription')}</p>
              <ul class="grid gap-1.5 text-sm">
                {#each soleOwnerBlocks as block (block.accountId)}
                  <li class="rounded-md border border-destructive/30 bg-background/60 px-3 py-2">
                    <p class="font-medium text-foreground">
                      {block.accountName || block.accountId}
                      <span class="ms-2 text-xs text-muted-foreground tabular-nums">
                        {t('privacy.deletion.blockMembers', { count: block.memberCount })}
                      </span>
                    </p>
                    <p class="text-xs text-muted-foreground">{block.reason}</p>
                  </li>
                {/each}
              </ul>
            </AlertDescription>
          </div>
        </Alert>
      </div>
    {/if}

    <!-- Data Exports -->
    <Card>
      <CardHeader>
        <CardTitle as="h2">{t('privacy.exports.title')}</CardTitle>
        <CardDescription>{t('privacy.exports.description')}</CardDescription>
      </CardHeader>
      <CardContent class="grid gap-5">
        <form
          class="flex flex-col gap-3 sm:flex-row sm:items-end"
          onsubmit={(event) => {
            event.preventDefault();
            void requestExport();
          }}
        >
          <div class="grid gap-1.5 sm:w-56">
            <Label for="privacy-export-scope">{t('privacy.scope.label')}</Label>
            <Select
              id="privacy-export-scope"
              value={exportScope}
              options={scopeOptions}
              disabled={requestingExport}
              onValueChange={setExportScope}
            />
          </div>
          <Button type="submit" disabled={requestingExport}>
            <FileDown class="size-4 shrink-0" aria-hidden="true" />
            {requestingExport
              ? t('privacy.exports.requesting')
              : t('privacy.exports.requestAction')}
          </Button>
        </form>

        {#if exportsList.length === 0}
          <p class="text-sm text-muted-foreground">{t('privacy.exports.empty')}</p>
        {:else}
          <Table caption={t('privacy.exports.title')}>
            <thead>
              <tr>
                <th scope="col">{t('privacy.exports.columns.scope')}</th>
                <th scope="col">{t('privacy.exports.columns.status')}</th>
                <th scope="col"
                  ><span class="block text-end">{t('privacy.exports.columns.size')}</span></th
                >
                <th scope="col"
                  ><span class="block text-end">{t('privacy.exports.columns.redacted')}</span></th
                >
                <th scope="col">{t('privacy.exports.columns.created')}</th>
                <th scope="col"><span class="block text-end">{t('common.actions')}</span></th>
              </tr>
            </thead>
            <tbody>
              {#each exportsList as row (row.id)}
                <tr>
                  <td class="capitalize">{row.scope}</td>
                  <td>
                    <Badge variant={exportStatusVariant(row.status)}>
                      {exportStatusLabel(row.status)}
                    </Badge>
                  </td>
                  <td class="whitespace-nowrap tabular-nums">
                    <span class="block text-end">{formatBytes(row.sizeBytes)}</span>
                  </td>
                  <td class="whitespace-nowrap tabular-nums">
                    <span class="block text-end">{formatNumber(row.redactedFieldCount)}</span>
                  </td>
                  <td class="whitespace-nowrap text-xs text-muted-foreground tabular-nums">
                    {formatDate(row.createdAt) || '—'}
                  </td>
                  <td>
                    <div class="flex justify-end">
                      {#if row.status === 'completed' && row.storageObjectKey}
                        <Button
                          variant="outline"
                          size="sm"
                          disabled={downloadingExportId === row.id}
                          onclick={() => void mintExportDownload(row)}
                        >
                          <Download class="size-4 shrink-0" aria-hidden="true" />
                          {t('privacy.exports.downloadAction')}
                        </Button>
                      {:else}
                        <span class="text-xs text-muted-foreground">—</span>
                      {/if}
                    </div>
                  </td>
                </tr>
              {/each}
            </tbody>
          </Table>
        {/if}
      </CardContent>
    </Card>

    <!-- Consents -->
    <Card>
      <CardHeader>
        <CardTitle as="h2">{t('privacy.consents.title')}</CardTitle>
        <CardDescription>{t('privacy.consents.description')}</CardDescription>
      </CardHeader>
      <CardContent class="grid gap-5">
        <form
          class="grid gap-4 sm:grid-cols-12"
          novalidate
          onsubmit={(event) => {
            event.preventDefault();
            void grantConsent();
          }}
        >
          <div class="grid gap-1.5 sm:col-span-5">
            <Label for="consent-purpose">{t('privacy.consents.purposeLabel')}</Label>
            <Input
              id="consent-purpose"
              bind:value={consentPurpose}
              placeholder={t('privacy.consents.purposePlaceholder')}
              disabled={savingConsent}
              required
            />
          </div>
          <div class="grid gap-1.5 sm:col-span-3">
            <Label for="consent-version">{t('privacy.consents.versionLabel')}</Label>
            <Input
              id="consent-version"
              bind:value={consentPolicyVersion}
              class="font-mono text-sm"
              disabled={savingConsent}
              required
            />
          </div>
          <div class="flex items-end sm:col-span-4">
            <Button type="submit" class="w-full" disabled={grantDisabled}>
              <ShieldCheck class="size-4 shrink-0" aria-hidden="true" />
              {t('privacy.consents.grantAction')}
            </Button>
          </div>
        </form>

        {#if consentsList.length === 0}
          <p class="text-sm text-muted-foreground">{t('privacy.consents.empty')}</p>
        {:else}
          <Table caption={t('privacy.consents.title')}>
            <thead>
              <tr>
                <th scope="col">{t('privacy.consents.columns.purpose')}</th>
                <th scope="col">{t('privacy.consents.columns.version')}</th>
                <th scope="col">{t('privacy.consents.columns.status')}</th>
                <th scope="col">{t('privacy.consents.columns.grantedAt')}</th>
                <th scope="col"><span class="block text-end">{t('common.actions')}</span></th>
              </tr>
            </thead>
            <tbody>
              {#each consentsList as consent (consent.id)}
                <tr>
                  <td class="font-mono text-xs font-medium">{consent.purpose}</td>
                  <td class="font-mono text-xs tabular-nums">{consent.policyVersion}</td>
                  <td>
                    <Badge variant={consent.status === 'granted' ? 'success' : 'outline'}>
                      {consentStatusLabel(consent.status)}
                    </Badge>
                  </td>
                  <td class="whitespace-nowrap text-xs text-muted-foreground tabular-nums">
                    {formatDate(consent.grantedAt) || '—'}
                  </td>
                  <td>
                    <div class="flex justify-end">
                      {#if consent.status === 'granted'}
                        <Button
                          variant="outline"
                          size="sm"
                          disabled={withdrawingPurpose === consent.purpose}
                          onclick={() => void withdrawConsent(consent.purpose)}
                        >
                          {t('privacy.consents.withdrawAction')}
                        </Button>
                      {:else}
                        <span class="text-xs text-muted-foreground tabular-nums">
                          {formatDate(consent.withdrawnAt) || '—'}
                        </span>
                      {/if}
                    </div>
                  </td>
                </tr>
              {/each}
            </tbody>
          </Table>
        {/if}
      </CardContent>
    </Card>

    <!-- Account Deletion / Anonymization -->
    <Card>
      <CardHeader>
        <CardTitle as="h2">{t('privacy.deletion.title')}</CardTitle>
        <CardDescription>{t('privacy.deletion.description')}</CardDescription>
      </CardHeader>
      <CardContent class="grid gap-5">
        {#if !allowSelfDeletion}
          <Alert variant="default" role="note">
            <AlertDescription class="text-muted-foreground">
              {t('privacy.deletion.disabledNote')}
            </AlertDescription>
          </Alert>
        {:else}
          <form
            class="grid gap-4"
            novalidate
            onsubmit={(event) => {
              event.preventDefault();
              deletionDialogOpen = true;
            }}
          >
            <div class="grid gap-4 sm:grid-cols-2">
              <div class="grid gap-1.5">
                <Label for="deletion-mode">{t('privacy.deletion.modeLabel')}</Label>
                <Select
                  id="deletion-mode"
                  value={deletionMode}
                  options={deletionModeOptions}
                  onValueChange={setDeletionMode}
                />
              </div>
              <div class="grid gap-1.5">
                <Label for="deletion-scope">{t('privacy.scope.label')}</Label>
                <Select
                  id="deletion-scope"
                  value={deletionScope}
                  options={scopeOptions}
                  onValueChange={setDeletionScope}
                />
              </div>
            </div>

            <div class="grid gap-1.5">
              <Label for="deletion-reason">{t('privacy.deletion.reasonLabel')}</Label>
              <Input
                id="deletion-reason"
                bind:value={deletionReason}
                placeholder={t('privacy.deletion.reasonPlaceholder')}
              />
            </div>

            <div class="flex justify-start">
              <Button type="submit" variant="destructive">
                <Trash2 class="size-4 shrink-0" aria-hidden="true" />
                {t('privacy.deletion.requestAction')}
              </Button>
            </div>
          </form>
        {/if}

        {#if deletionsList.length > 0}
          <div class="grid gap-2 pt-2">
            <h3 class="text-sm font-semibold text-foreground">
              {t('privacy.deletion.historyTitle')}
            </h3>
            <Table caption={t('privacy.deletion.historyTitle')}>
              <thead>
                <tr>
                  <th scope="col">{t('privacy.deletion.columns.mode')}</th>
                  <th scope="col">{t('privacy.deletion.columns.scope')}</th>
                  <th scope="col">{t('privacy.deletion.columns.status')}</th>
                  <th scope="col">{t('privacy.deletion.columns.created')}</th>
                </tr>
              </thead>
              <tbody>
                {#each deletionsList as item (item.id)}
                  <tr>
                    <td>{deletionModeLabel(item.mode)}</td>
                    <td class="capitalize">{item.scope}</td>
                    <td>
                      <Badge variant={deletionStatusVariant(item.status)}>
                        {deletionStatusLabel(item.status)}
                      </Badge>
                    </td>
                    <td class="whitespace-nowrap text-xs text-muted-foreground tabular-nums">
                      {formatDate(item.createdAt) || '—'}
                    </td>
                  </tr>
                {/each}
              </tbody>
            </Table>
          </div>
        {/if}
      </CardContent>
    </Card>

    <Dialog
      bind:open={deletionDialogOpen}
      title={t('privacy.deletion.dialogTitle')}
      description={deletionDialogDescription}
      closeLabel={t('app.close')}
    >
      <p class="text-sm text-muted-foreground">{t('privacy.deletion.dialogWarning')}</p>
      {#snippet footer()}
        <Button
          variant="outline"
          disabled={requestingDeletion}
          onclick={() => (deletionDialogOpen = false)}
        >
          {t('common.cancel')}
        </Button>
        <Button variant="destructive" disabled={requestingDeletion} onclick={() => void submitDeletion()}>
          {t('privacy.deletion.confirmAction')}
        </Button>
      {/snippet}
    </Dialog>
  </div>
</SettingsLayout>
