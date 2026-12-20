<script lang="ts">
  import { untrack } from 'svelte';
  import {
    Download,
    HardDrive,
    Search,
    Trash2,
    Upload,
  } from '@lucide/svelte';
  import AppLayout from '@/layouts/AppLayout.svelte';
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
  import Input from '@/components/ui/Input.svelte';
  import Label from '@/components/ui/Label.svelte';
  import Table from '@/components/ui/Table.svelte';
  import { useI18n } from '@/lib/i18n.svelte';
  import { csrfHeaders, extractErrorMessage } from '@/lib/webauthn';
  import type {
    SignedUrlDto,
    StorageIndexPageProps,
    StorageObjectDto,
  } from '@/types/storage';

  let {
    driver,
    objects: initialObjects,
    defaultSignedUrlTtlSecs,
    maxUploadBytes,
    canWrite,
    canDelete,
  }: StorageIndexPageProps = $props();

  const i18n = useI18n();
  const t = i18n.t;
  const formatDate = i18n.formatDate;
  const formatNumber = i18n.formatNumber;

  let objects = $state<StorageObjectDto[]>(untrack(() => [...initialObjects]));
  let prefixFilter = $state('');
  let filtering = $state(false);

  let selectedFile = $state<File | null>(null);
  let uploadKey = $state('');
  let uploading = $state(false);
  let fileInput = $state<HTMLInputElement | null>(null);

  let downloadingId = $state<string | null>(null);
  let deleteDialogOpen = $state(false);
  let objectToDelete = $state<StorageObjectDto | null>(null);
  let deleting = $state(false);

  let errorMessage = $state<string | null>(null);
  let statusMessage = $state<string | null>(null);

  function formatBytes(bytes: number): string {
    if (!Number.isFinite(bytes) || bytes < 0) {
      return '0 B';
    }
    if (bytes < 1024) {
      return `${formatNumber(bytes)} B`;
    }
    const units = ['KB', 'MB', 'GB', 'TB'];
    let value = bytes / 1024;
    let unitIndex = 0;
    while (value >= 1024 && unitIndex < units.length - 1) {
      value /= 1024;
      unitIndex += 1;
    }
    return `${formatNumber(value, { maximumFractionDigits: 1 })} ${units[unitIndex]}`;
  }

  function arrayBufferToBase64(buffer: ArrayBuffer): string {
    const bytes = new Uint8Array(buffer);
    const chunkSize = 0x8000;
    const parts: string[] = [];
    for (let offset = 0; offset < bytes.length; offset += chunkSize) {
      const chunk = bytes.subarray(offset, offset + chunkSize);
      parts.push(String.fromCharCode(...chunk));
    }
    return btoa(parts.join(''));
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

  function onFileChange(event: Event): void {
    const target = event.currentTarget;
    if (!(target instanceof HTMLInputElement)) {
      return;
    }
    const file = target.files?.[0] ?? null;
    errorMessage = null;
    selectedFile = file;
    if (file && uploadKey.trim() === '') {
      uploadKey = `uploads/${file.name}`;
    }
  }

  async function applyPrefixFilter(): Promise<void> {
    filtering = true;
    errorMessage = null;
    try {
      const prefix = prefixFilter.trim();
      const url = prefix
        ? `/storage/objects?prefix=${encodeURIComponent(prefix)}`
        : '/storage/objects';
      const response = await fetch(url, {
        method: 'GET',
        headers: { Accept: 'application/json' },
        credentials: 'same-origin',
      });
      const payload: unknown = await response.json().catch(() => null);
      if (!response.ok) {
        errorMessage = extractErrorMessage(payload, t('storage.errors.list'));
        return;
      }
      if (
        typeof payload === 'object' &&
        payload !== null &&
        Array.isArray((payload as { objects?: unknown }).objects)
      ) {
        objects = (payload as { objects: StorageObjectDto[] }).objects;
      }
    } catch {
      errorMessage = t('storage.errors.list');
    } finally {
      filtering = false;
    }
  }

  async function uploadSelectedFile(): Promise<void> {
    if (!canWrite) {
      return;
    }
    const file = selectedFile;
    const key = uploadKey.trim();
    errorMessage = null;
    statusMessage = null;

    if (!file) {
      errorMessage = t('storage.errors.fileRequired');
      return;
    }
    if (key === '') {
      errorMessage = t('storage.errors.keyRequired');
      return;
    }
    if (file.size > maxUploadBytes) {
      errorMessage = t('storage.errors.tooLarge', {
        max: formatBytes(maxUploadBytes),
      });
      return;
    }

    uploading = true;
    try {
      const buffer = await file.arrayBuffer();
      const contentBase64 = arrayBufferToBase64(buffer);
      const response = await fetch('/storage/objects', {
        method: 'POST',
        headers: csrfHeaders(),
        credentials: 'same-origin',
        body: JSON.stringify({
          key,
          contentBase64,
          contentType: file.type || 'application/octet-stream',
          originalFilename: file.name,
        }),
      });
      const payload: unknown = await response.json().catch(() => null);
      if (!response.ok) {
        errorMessage = extractErrorMessage(payload, t('storage.errors.upload'));
        return;
      }
      if (prefixFilter.trim() !== '') {
        await applyPrefixFilter();
      } else if (
        typeof payload === 'object' &&
        payload !== null &&
        typeof (payload as { object?: unknown }).object === 'object' &&
        (payload as { object: StorageObjectDto | null }).object !== null
      ) {
        const created = (payload as { object: StorageObjectDto }).object;
        objects = [created, ...objects.filter((item) => item.id !== created.id)];
      }
      selectedFile = null;
      uploadKey = '';
      if (fileInput) {
        fileInput.value = '';
      }
      statusMessage = t('storage.status.uploaded');
    } catch {
      errorMessage = t('storage.errors.upload');
    } finally {
      uploading = false;
    }
  }

  async function openSignedDownload(item: StorageObjectDto): Promise<void> {
    downloadingId = item.id;
    errorMessage = null;
    try {
      const response = await fetch('/storage/objects/signed-download', {
        method: 'POST',
        headers: csrfHeaders(),
        credentials: 'same-origin',
        body: JSON.stringify({ key: item.objectKey }),
      });
      const payload: unknown = await response.json().catch(() => null);
      if (!response.ok) {
        errorMessage = extractErrorMessage(payload, t('storage.errors.download'));
        return;
      }
      const signed = payload as Partial<SignedUrlDto> | null;
      if (signed?.url && isSafeUrl(signed.url)) {
        window.open(signed.url.trim(), '_blank', 'noopener,noreferrer');
      } else {
        errorMessage = t('storage.errors.download');
      }
    } catch {
      errorMessage = t('storage.errors.download');
    } finally {
      downloadingId = null;
    }
  }

  function requestDelete(item: StorageObjectDto): void {
    objectToDelete = item;
    deleteDialogOpen = true;
  }

  async function confirmDelete(): Promise<void> {
    const target = objectToDelete;
    if (!target || !canDelete) {
      return;
    }
    deleting = true;
    errorMessage = null;
    statusMessage = null;
    try {
      const response = await fetch(`/storage/objects/${encodeURIComponent(target.id)}`, {
        method: 'DELETE',
        headers: csrfHeaders(),
        credentials: 'same-origin',
      });
      if (!response.ok) {
        const payload: unknown = await response.json().catch(() => null);
        errorMessage = extractErrorMessage(payload, t('storage.errors.delete'));
        return;
      }
      objects = objects.filter((item) => item.id !== target.id);
      deleteDialogOpen = false;
      objectToDelete = null;
      statusMessage = t('storage.status.deleted');
    } catch {
      errorMessage = t('storage.errors.delete');
    } finally {
      deleting = false;
    }
  }
</script>

<svelte:head>
  <title>{t('storage.title')}</title>
</svelte:head>

<AppLayout>
  <div class="flex flex-col gap-6">
    <header class="flex flex-col gap-3 sm:flex-row sm:items-start sm:justify-between">
      <div class="grid gap-1">
        <h1 class="text-2xl font-semibold tracking-tight">{t('storage.title')}</h1>
        <p class="text-sm text-muted-foreground">{t('storage.description')}</p>
      </div>
      <div class="flex flex-wrap items-center gap-2">
        <Badge variant="secondary" class="uppercase">
          {driver}
        </Badge>
        <Badge variant="outline" class="tabular-nums">
          {t('storage.meta.maxUpload', { size: formatBytes(maxUploadBytes) })}
        </Badge>
        <Badge variant="outline" class="tabular-nums">
          {t('storage.meta.signedTtl', {
            seconds: formatNumber(defaultSignedUrlTtlSecs),
          })}
        </Badge>
      </div>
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

    {#if canWrite}
      <Card>
        <CardHeader>
          <CardTitle as="h2">{t('storage.upload.title')}</CardTitle>
          <CardDescription class="tabular-nums">
            {t('storage.upload.description', { size: formatBytes(maxUploadBytes) })}
          </CardDescription>
        </CardHeader>
        <CardContent>
          <form
            class="grid gap-4 sm:grid-cols-12"
            novalidate
            onsubmit={(event) => {
              event.preventDefault();
              void uploadSelectedFile();
            }}
          >
            <div class="grid gap-2 sm:col-span-5">
              <Label for="storage-file">{t('storage.upload.fileLabel')}</Label>
              <input
                bind:this={fileInput}
                id="storage-file"
                type="file"
                class="flex min-h-10 w-full rounded-md border border-input bg-background px-3 py-1.5 text-sm text-foreground file:me-3 file:rounded file:border-0 file:bg-secondary file:px-2.5 file:py-1 file:text-xs file:font-medium file:text-secondary-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background disabled:opacity-50"
                disabled={uploading}
                onchange={onFileChange}
              />
            </div>

            <div class="grid gap-2 sm:col-span-5">
              <Label for="storage-key">{t('storage.upload.keyLabel')}</Label>
              <Input
                id="storage-key"
                bind:value={uploadKey}
                name="key"
                class="font-mono text-sm"
                placeholder={t('storage.upload.keyPlaceholder')}
                disabled={uploading}
              />
            </div>

            <div class="flex items-end sm:col-span-2">
              <Button
                type="submit"
                class="w-full"
                disabled={uploading || !selectedFile || uploadKey.trim() === ''}
              >
                <Upload class="size-4 shrink-0" aria-hidden="true" />
                {uploading ? t('storage.upload.uploading') : t('storage.upload.submit')}
              </Button>
            </div>
          </form>
        </CardContent>
      </Card>
    {/if}

    <Card>
      <CardHeader class="flex flex-col gap-4 sm:flex-row sm:items-end sm:justify-between">
        <div class="grid gap-1">
          <CardTitle as="h2">{t('storage.list.title')}</CardTitle>
          <CardDescription class="tabular-nums">
            {t('storage.list.count', { count: objects.length })}
          </CardDescription>
        </div>

        <form
          class="flex flex-wrap items-end gap-2"
          onsubmit={(event) => {
            event.preventDefault();
            void applyPrefixFilter();
          }}
        >
          <div class="grid gap-1.5">
            <Label for="storage-prefix">{t('storage.filter.label')}</Label>
            <Input
              id="storage-prefix"
              bind:value={prefixFilter}
              class="w-56 font-mono text-sm"
              placeholder={t('storage.filter.placeholder')}
              disabled={filtering}
            />
          </div>
          <Button type="submit" variant="outline" disabled={filtering}>
            <Search class="size-4 shrink-0" aria-hidden="true" />
            {t('storage.filter.apply')}
          </Button>
        </form>
      </CardHeader>

      <CardContent>
        {#if objects.length === 0}
          <div
            class="flex flex-col items-center gap-2 rounded-lg border border-dashed border-border px-6 py-12 text-center"
          >
            <HardDrive class="size-6 text-muted-foreground" aria-hidden="true" />
            <p class="text-sm font-medium text-foreground">{t('storage.empty.title')}</p>
            <p class="text-sm text-muted-foreground">{t('storage.empty.description')}</p>
          </div>
        {:else}
          <Table caption={t('storage.list.title')}>
            <thead>
              <tr>
                <th scope="col">{t('storage.columns.object')}</th>
                <th scope="col">{t('storage.columns.type')}</th>
                <th scope="col"><span class="block text-end">{t('storage.columns.size')}</span></th>
                <th scope="col">{t('storage.columns.sha256')}</th>
                <th scope="col">{t('storage.columns.created')}</th>
                <th scope="col"><span class="block text-end">{t('common.actions')}</span></th>
              </tr>
            </thead>
            <tbody>
              {#each objects as item (item.id)}
                <tr>
                  <td>
                    <div class="grid min-w-0 gap-0.5">
                      <span class="truncate font-mono text-xs font-medium text-foreground">
                        {item.objectKey}
                      </span>
                      {#if item.originalFilename}
                        <span class="truncate text-xs text-muted-foreground">
                          {item.originalFilename}
                        </span>
                      {/if}
                    </div>
                  </td>
                  <td class="whitespace-nowrap text-xs text-muted-foreground">
                    {item.contentType || 'application/octet-stream'}
                  </td>
                  <td class="whitespace-nowrap tabular-nums">
                    <span class="block text-end">{formatBytes(item.sizeBytes)}</span>
                  </td>
                  <td class="whitespace-nowrap font-mono text-xs text-muted-foreground tabular-nums">
                    {item.sha256Hex ? item.sha256Hex.slice(0, 12) : '—'}
                  </td>
                  <td class="whitespace-nowrap text-xs text-muted-foreground tabular-nums">
                    {formatDate(item.createdAt) || '—'}
                  </td>
                  <td>
                    <div class="flex justify-end gap-2">
                      <Button
                        variant="outline"
                        size="sm"
                        disabled={downloadingId === item.id}
                        onclick={() => void openSignedDownload(item)}
                      >
                        <Download class="size-4 shrink-0" aria-hidden="true" />
                        {t('storage.actions.download')}
                      </Button>
                      {#if canDelete}
                        <Button
                          variant="destructive"
                          size="sm"
                          onclick={() => requestDelete(item)}
                        >
                          <Trash2 class="size-4 shrink-0" aria-hidden="true" />
                          <span class="sr-only">{t('common.delete')}</span>
                        </Button>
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

    <Dialog
      bind:open={deleteDialogOpen}
      title={t('storage.delete.title')}
      description={objectToDelete
        ? t('storage.delete.description', { key: objectToDelete.objectKey })
        : ''}
      closeLabel={t('app.close')}
    >
      <p class="text-sm text-muted-foreground">{t('storage.delete.warning')}</p>
      {#snippet footer()}
        <Button variant="outline" disabled={deleting} onclick={() => (deleteDialogOpen = false)}>
          {t('common.cancel')}
        </Button>
        <Button variant="destructive" disabled={deleting} onclick={confirmDelete}>
          {t('storage.delete.confirm')}
        </Button>
      {/snippet}
    </Dialog>
  </div>
</AppLayout>
