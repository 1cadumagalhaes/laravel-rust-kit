<script setup lang="ts">
import { ref } from 'vue';
import { Head } from '@inertiajs/vue3';
import {
  Download,
  HardDrive,
  Search,
  Trash2,
  Upload,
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
import Input from '@/components/ui/Input.vue';
import Label from '@/components/ui/Label.vue';
import Table from '@/components/ui/Table.vue';
import AppLayout from '@/layouts/AppLayout.vue';
import { useI18n } from '@/composables/useI18n';
import { csrfHeaders, extractErrorMessage } from '@/lib/webauthn';
import type {
  SignedUrlDto,
  StorageIndexPageProps,
  StorageObjectDto,
} from '@/types/storage';

const props = defineProps<StorageIndexPageProps>();
const { t, formatDate, formatNumber } = useI18n();

const objects = ref<StorageObjectDto[]>([...props.objects]);
const prefixFilter = ref('');
const filtering = ref(false);

const selectedFile = ref<File | null>(null);
const uploadKey = ref('');
const uploading = ref(false);
const fileInput = ref<HTMLInputElement | null>(null);

const downloadingId = ref<string | null>(null);
const deleteDialogOpen = ref(false);
const objectToDelete = ref<StorageObjectDto | null>(null);
const deleting = ref(false);

const errorMessage = ref<string | null>(null);
const statusMessage = ref<string | null>(null);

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
  const target = event.target;
  if (!(target instanceof HTMLInputElement)) {
    return;
  }
  const file = target.files?.[0] ?? null;
  errorMessage.value = null;
  selectedFile.value = file;
  if (file && uploadKey.value.trim() === '') {
    uploadKey.value = `uploads/${file.name}`;
  }
}

async function applyPrefixFilter(): Promise<void> {
  filtering.value = true;
  errorMessage.value = null;
  try {
    const prefix = prefixFilter.value.trim();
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
      errorMessage.value = extractErrorMessage(payload, t('storage.errors.list'));
      return;
    }
    if (
      typeof payload === 'object' &&
      payload !== null &&
      Array.isArray((payload as { objects?: unknown }).objects)
    ) {
      objects.value = (payload as { objects: StorageObjectDto[] }).objects;
    }
  } catch {
    errorMessage.value = t('storage.errors.list');
  } finally {
    filtering.value = false;
  }
}

async function uploadSelectedFile(): Promise<void> {
  if (!props.canWrite) {
    return;
  }
  const file = selectedFile.value;
  const key = uploadKey.value.trim();
  errorMessage.value = null;
  statusMessage.value = null;

  if (!file) {
    errorMessage.value = t('storage.errors.fileRequired');
    return;
  }
  if (key === '') {
    errorMessage.value = t('storage.errors.keyRequired');
    return;
  }
  if (file.size > props.maxUploadBytes) {
    errorMessage.value = t('storage.errors.tooLarge', {
      max: formatBytes(props.maxUploadBytes),
    });
    return;
  }

  uploading.value = true;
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
      errorMessage.value = extractErrorMessage(payload, t('storage.errors.upload'));
      return;
    }
    if (prefixFilter.value.trim() !== '') {
      await applyPrefixFilter();
    } else if (
      typeof payload === 'object' &&
      payload !== null &&
      typeof (payload as { object?: unknown }).object === 'object' &&
      (payload as { object: StorageObjectDto | null }).object !== null
    ) {
      const created = (payload as { object: StorageObjectDto }).object;
      objects.value = [created, ...objects.value.filter((item) => item.id !== created.id)];
    }
    selectedFile.value = null;
    uploadKey.value = '';
    if (fileInput.value) {
      fileInput.value.value = '';
    }
    statusMessage.value = t('storage.status.uploaded');
  } catch {
    errorMessage.value = t('storage.errors.upload');
  } finally {
    uploading.value = false;
  }
}

async function openSignedDownload(item: StorageObjectDto): Promise<void> {
  downloadingId.value = item.id;
  errorMessage.value = null;
  try {
    const response = await fetch('/storage/objects/signed-download', {
      method: 'POST',
      headers: csrfHeaders(),
      credentials: 'same-origin',
      body: JSON.stringify({ key: item.objectKey }),
    });
    const payload: unknown = await response.json().catch(() => null);
    if (!response.ok) {
      errorMessage.value = extractErrorMessage(payload, t('storage.errors.download'));
      return;
    }
    const signed = payload as Partial<SignedUrlDto> | null;
    if (signed?.url && isSafeUrl(signed.url)) {
      window.open(signed.url, '_blank', 'noopener,noreferrer');
    } else {
      errorMessage.value = t('storage.errors.download');
    }
  } catch {
    errorMessage.value = t('storage.errors.download');
  } finally {
    downloadingId.value = null;
  }
}

function requestDelete(item: StorageObjectDto): void {
  objectToDelete.value = item;
  deleteDialogOpen.value = true;
}

async function confirmDelete(): Promise<void> {
  const target = objectToDelete.value;
  if (!target || !props.canDelete) {
    return;
  }
  deleting.value = true;
  errorMessage.value = null;
  statusMessage.value = null;
  try {
    const response = await fetch(`/storage/objects/${encodeURIComponent(target.id)}`, {
      method: 'DELETE',
      headers: csrfHeaders(),
      credentials: 'same-origin',
    });
    if (!response.ok) {
      const payload: unknown = await response.json().catch(() => null);
      errorMessage.value = extractErrorMessage(payload, t('storage.errors.delete'));
      return;
    }
    objects.value = objects.value.filter((item) => item.id !== target.id);
    deleteDialogOpen.value = false;
    objectToDelete.value = null;
    statusMessage.value = t('storage.status.deleted');
  } catch {
    errorMessage.value = t('storage.errors.delete');
  } finally {
    deleting.value = false;
  }
}
</script>

<template>
  <AppLayout>
    <Head :title="t('storage.title')" />

    <div class="flex flex-col gap-6">
      <header class="flex flex-col gap-3 sm:flex-row sm:items-start sm:justify-between">
        <div class="grid gap-1">
          <h1 class="text-2xl font-semibold tracking-tight">{{ t('storage.title') }}</h1>
          <p class="text-sm text-muted-foreground">{{ t('storage.description') }}</p>
        </div>
        <div class="flex flex-wrap items-center gap-2">
          <Badge variant="secondary" class="uppercase">
            {{ props.driver }}
          </Badge>
          <Badge variant="outline" class="tabular-nums">
            {{ t('storage.meta.maxUpload', { size: formatBytes(props.maxUploadBytes) }) }}
          </Badge>
          <Badge variant="outline" class="tabular-nums">
            {{
              t('storage.meta.signedTtl', {
                seconds: formatNumber(props.defaultSignedUrlTtlSecs),
              })
            }}
          </Badge>
        </div>
      </header>

      <Alert v-if="errorMessage" variant="destructive" role="alert">
        <AlertDescription>{{ errorMessage }}</AlertDescription>
      </Alert>

      <Alert v-if="statusMessage" variant="success" role="status">
        <AlertDescription>{{ statusMessage }}</AlertDescription>
      </Alert>

      <Card v-if="props.canWrite">
        <CardHeader>
          <CardTitle as="h2">{{ t('storage.upload.title') }}</CardTitle>
          <CardDescription class="tabular-nums">
            {{ t('storage.upload.description', { size: formatBytes(props.maxUploadBytes) }) }}
          </CardDescription>
        </CardHeader>
        <CardContent>
          <form class="grid gap-4 sm:grid-cols-12" novalidate @submit.prevent="uploadSelectedFile">
            <div class="grid gap-2 sm:col-span-5">
              <Label for="storage-file">{{ t('storage.upload.fileLabel') }}</Label>
              <input
                ref="fileInput"
                id="storage-file"
                type="file"
                class="flex min-h-10 w-full rounded-md border border-input bg-background px-3 py-1.5 text-sm text-foreground file:me-3 file:rounded file:border-0 file:bg-secondary file:px-2.5 file:py-1 file:text-xs file:font-medium file:text-secondary-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background disabled:opacity-50"
                :disabled="uploading"
                @change="onFileChange"
              />
            </div>

            <div class="grid gap-2 sm:col-span-5">
              <Label for="storage-key">{{ t('storage.upload.keyLabel') }}</Label>
              <Input
                id="storage-key"
                v-model="uploadKey"
                name="key"
                class="font-mono text-sm"
                :placeholder="t('storage.upload.keyPlaceholder')"
                :disabled="uploading"
              />
            </div>

            <div class="flex items-end sm:col-span-2">
              <Button
                type="submit"
                class="w-full"
                :disabled="uploading || !selectedFile || uploadKey.trim() === ''"
              >
                <Upload class="size-4 shrink-0" aria-hidden="true" />
                {{ uploading ? t('storage.upload.uploading') : t('storage.upload.submit') }}
              </Button>
            </div>
          </form>
        </CardContent>
      </Card>

      <Card>
        <CardHeader class="flex flex-col gap-4 sm:flex-row sm:items-end sm:justify-between">
          <div class="grid gap-1">
            <CardTitle as="h2">{{ t('storage.list.title') }}</CardTitle>
            <CardDescription class="tabular-nums">
              {{ t('storage.list.count', { count: objects.length }) }}
            </CardDescription>
          </div>

          <form class="flex flex-wrap items-end gap-2" @submit.prevent="applyPrefixFilter">
            <div class="grid gap-1.5">
              <Label for="storage-prefix">{{ t('storage.filter.label') }}</Label>
              <Input
                id="storage-prefix"
                v-model="prefixFilter"
                class="w-56 font-mono text-sm"
                :placeholder="t('storage.filter.placeholder')"
                :disabled="filtering"
              />
            </div>
            <Button type="submit" variant="outline" :disabled="filtering">
              <Search class="size-4 shrink-0" aria-hidden="true" />
              {{ t('storage.filter.apply') }}
            </Button>
          </form>
        </CardHeader>

        <CardContent>
          <div
            v-if="objects.length === 0"
            class="flex flex-col items-center gap-2 rounded-lg border border-dashed border-border px-6 py-12 text-center"
          >
            <HardDrive class="size-6 text-muted-foreground" aria-hidden="true" />
            <p class="text-sm font-medium text-foreground">{{ t('storage.empty.title') }}</p>
            <p class="text-sm text-muted-foreground">{{ t('storage.empty.description') }}</p>
          </div>

          <Table v-else :caption="t('storage.list.title')">
            <thead>
              <tr>
                <th scope="col">{{ t('storage.columns.object') }}</th>
                <th scope="col">{{ t('storage.columns.type') }}</th>
                <th scope="col"><span class="block text-end">{{ t('storage.columns.size') }}</span></th>
                <th scope="col">{{ t('storage.columns.sha256') }}</th>
                <th scope="col">{{ t('storage.columns.created') }}</th>
                <th scope="col"><span class="block text-end">{{ t('common.actions') }}</span></th>
              </tr>
            </thead>
            <tbody>
              <tr v-for="item in objects" :key="item.id">
                <td>
                  <div class="grid min-w-0 gap-0.5">
                    <span class="truncate font-mono text-xs font-medium text-foreground">
                      {{ item.objectKey }}
                    </span>
                    <span
                      v-if="item.originalFilename"
                      class="truncate text-xs text-muted-foreground"
                    >
                      {{ item.originalFilename }}
                    </span>
                  </div>
                </td>
                <td class="whitespace-nowrap text-xs text-muted-foreground">
                  {{ item.contentType || 'application/octet-stream' }}
                </td>
                <td class="whitespace-nowrap tabular-nums">
                  <span class="block text-end">{{ formatBytes(item.sizeBytes) }}</span>
                </td>
                <td class="whitespace-nowrap font-mono text-xs text-muted-foreground tabular-nums">
                  {{ item.sha256Hex ? item.sha256Hex.slice(0, 12) : '—' }}
                </td>
                <td class="whitespace-nowrap text-xs text-muted-foreground tabular-nums">
                  {{ formatDate(item.createdAt) || '—' }}
                </td>
                <td>
                  <div class="flex justify-end gap-2">
                    <Button
                      variant="outline"
                      size="sm"
                      :disabled="downloadingId === item.id"
                      @click="openSignedDownload(item)"
                    >
                      <Download class="size-4 shrink-0" aria-hidden="true" />
                      {{ t('storage.actions.download') }}
                    </Button>
                    <Button
                      v-if="props.canDelete"
                      variant="destructive"
                      size="sm"
                      @click="requestDelete(item)"
                    >
                      <Trash2 class="size-4 shrink-0" aria-hidden="true" />
                      <span class="sr-only">{{ t('common.delete') }}</span>
                    </Button>
                  </div>
                </td>
              </tr>
            </tbody>
          </Table>
        </CardContent>
      </Card>

      <Dialog
        v-model:open="deleteDialogOpen"
        :title="t('storage.delete.title')"
        :description="
          objectToDelete
            ? t('storage.delete.description', { key: objectToDelete.objectKey })
            : ''
        "
        :close-label="t('app.close')"
      >
        <p class="text-sm text-muted-foreground">{{ t('storage.delete.warning') }}</p>
        <template #footer>
          <Button variant="outline" :disabled="deleting" @click="deleteDialogOpen = false">
            {{ t('common.cancel') }}
          </Button>
          <Button variant="destructive" :disabled="deleting" @click="confirmDelete">
            {{ t('storage.delete.confirm') }}
          </Button>
        </template>
      </Dialog>
    </div>
  </AppLayout>
</template>
