import { useEffect, useRef, useState, type ChangeEvent } from 'react';
import { Head } from '@inertiajs/react';
import { Download, HardDrive, Search, Trash2, Upload } from 'lucide-react';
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
  Input,
  Label,
  Table,
} from '@/components/ui';
import AppLayout from '@/layouts/AppLayout';
import { useI18n } from '@/hooks/useI18n';
import { csrfHeaders, extractErrorMessage } from '@/lib/webauthn';
import type { SignedUrlDto, StorageIndexPageProps, StorageObjectDto } from '@/types/storage';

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

export function StorageIndex(props: StorageIndexPageProps) {
  const { t, formatDate, formatNumber } = useI18n();

  const [objects, setObjects] = useState<StorageObjectDto[]>([...props.objects]);
  const [prefixFilter, setPrefixFilter] = useState('');

  useEffect(() => {
    setObjects([...props.objects]);
  }, [props.objects]);
  const [filtering, setFiltering] = useState(false);

  const [selectedFile, setSelectedFile] = useState<File | null>(null);
  const [uploadKey, setUploadKey] = useState('');
  const [uploading, setUploading] = useState(false);
  const fileInput = useRef<HTMLInputElement | null>(null);

  const [downloadingId, setDownloadingId] = useState<string | null>(null);
  const [deleteDialogOpen, setDeleteDialogOpen] = useState(false);
  const [objectToDelete, setObjectToDelete] = useState<StorageObjectDto | null>(null);
  const [deleting, setDeleting] = useState(false);

  const [errorMessage, setErrorMessage] = useState<string | null>(null);
  const [statusMessage, setStatusMessage] = useState<string | null>(null);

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
    return `${formatNumber(value, { maximumFractionDigits: 1 })} ${units[unitIndex] ?? 'TB'}`;
  }

  function onFileChange(event: ChangeEvent<HTMLInputElement>): void {
    const file = event.target.files?.[0] ?? null;
    setErrorMessage(null);
    setSelectedFile(file);
    if (file && uploadKey.trim() === '') {
      setUploadKey(`uploads/${file.name}`);
    }
  }

  async function applyPrefixFilter(): Promise<void> {
    setFiltering(true);
    setErrorMessage(null);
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
        setErrorMessage(extractErrorMessage(payload, t('storage.errors.list')));
        return;
      }
      if (
        typeof payload === 'object' &&
        payload !== null &&
        Array.isArray((payload as { objects?: unknown }).objects)
      ) {
        setObjects((payload as { objects: StorageObjectDto[] }).objects);
      }
    } catch {
      setErrorMessage(t('storage.errors.list'));
    } finally {
      setFiltering(false);
    }
  }

  async function uploadSelectedFile(): Promise<void> {
    if (!props.canWrite) {
      return;
    }
    const file = selectedFile;
    const key = uploadKey.trim();
    setErrorMessage(null);
    setStatusMessage(null);

    if (!file) {
      setErrorMessage(t('storage.errors.fileRequired'));
      return;
    }
    if (key === '') {
      setErrorMessage(t('storage.errors.keyRequired'));
      return;
    }
    if (file.size > props.maxUploadBytes) {
      setErrorMessage(
        t('storage.errors.tooLarge', {
          max: formatBytes(props.maxUploadBytes),
        }),
      );
      return;
    }

    setUploading(true);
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
        setErrorMessage(extractErrorMessage(payload, t('storage.errors.upload')));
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
        setObjects((previous) => [created, ...previous.filter((item) => item.id !== created.id)]);
      }
      setSelectedFile(null);
      setUploadKey('');
      if (fileInput.current) {
        fileInput.current.value = '';
      }
      setStatusMessage(t('storage.status.uploaded'));
    } catch {
      setErrorMessage(t('storage.errors.upload'));
    } finally {
      setUploading(false);
    }
  }

  async function openSignedDownload(item: StorageObjectDto): Promise<void> {
    setDownloadingId(item.id);
    setErrorMessage(null);
    try {
      const response = await fetch('/storage/objects/signed-download', {
        method: 'POST',
        headers: csrfHeaders(),
        credentials: 'same-origin',
        body: JSON.stringify({ key: item.objectKey }),
      });
      const payload: unknown = await response.json().catch(() => null);
      if (!response.ok) {
        setErrorMessage(extractErrorMessage(payload, t('storage.errors.download')));
        return;
      }
      const signed = payload as Partial<SignedUrlDto> | null;
      if (signed?.url && isSafeUrl(signed.url)) {
        window.open(signed.url, '_blank', 'noopener,noreferrer');
      } else {
        setErrorMessage(t('storage.errors.download'));
      }
    } catch {
      setErrorMessage(t('storage.errors.download'));
    } finally {
      setDownloadingId(null);
    }
  }

  function requestDelete(item: StorageObjectDto): void {
    setObjectToDelete(item);
    setDeleteDialogOpen(true);
  }

  async function confirmDelete(): Promise<void> {
    const target = objectToDelete;
    if (!target || !props.canDelete) {
      return;
    }
    setDeleting(true);
    setErrorMessage(null);
    setStatusMessage(null);
    try {
      const response = await fetch(`/storage/objects/${encodeURIComponent(target.id)}`, {
        method: 'DELETE',
        headers: csrfHeaders(),
        credentials: 'same-origin',
      });
      if (!response.ok) {
        const payload: unknown = await response.json().catch(() => null);
        setErrorMessage(extractErrorMessage(payload, t('storage.errors.delete')));
        return;
      }
      setObjects((previous) => previous.filter((item) => item.id !== target.id));
      setDeleteDialogOpen(false);
      setObjectToDelete(null);
      setStatusMessage(t('storage.status.deleted'));
    } catch {
      setErrorMessage(t('storage.errors.delete'));
    } finally {
      setDeleting(false);
    }
  }

  return (
    <AppLayout>
      <Head title={t('storage.title')} />

      <div className="flex flex-col gap-6">
        <header className="flex flex-col gap-3 sm:flex-row sm:items-start sm:justify-between">
          <div className="grid gap-1">
            <h1 className="text-2xl font-semibold tracking-tight">{t('storage.title')}</h1>
            <p className="text-sm text-muted-foreground">{t('storage.description')}</p>
          </div>
          <div className="flex flex-wrap items-center gap-2">
            <Badge variant="secondary" className="uppercase">
              {props.driver}
            </Badge>
            <Badge variant="outline" className="tabular-nums">
              {t('storage.meta.maxUpload', { size: formatBytes(props.maxUploadBytes) })}
            </Badge>
            <Badge variant="outline" className="tabular-nums">
              {t('storage.meta.signedTtl', {
                seconds: formatNumber(props.defaultSignedUrlTtlSecs),
              })}
            </Badge>
          </div>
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

        {props.canWrite ? (
          <Card>
            <CardHeader>
              <CardTitle as="h2">{t('storage.upload.title')}</CardTitle>
              <CardDescription className="tabular-nums">
                {t('storage.upload.description', { size: formatBytes(props.maxUploadBytes) })}
              </CardDescription>
            </CardHeader>
            <CardContent>
              <form
                className="grid gap-4 sm:grid-cols-12"
                noValidate
                onSubmit={(event) => {
                  event.preventDefault();
                  void uploadSelectedFile();
                }}
              >
                <div className="grid gap-2 sm:col-span-5">
                  <Label htmlFor="storage-file">{t('storage.upload.fileLabel')}</Label>
                  <input
                    ref={fileInput}
                    id="storage-file"
                    type="file"
                    className="flex min-h-10 w-full rounded-md border border-input bg-background px-3 py-1.5 text-sm text-foreground file:me-3 file:rounded file:border-0 file:bg-secondary file:px-2.5 file:py-1 file:text-xs file:font-medium file:text-secondary-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background disabled:opacity-50"
                    disabled={uploading}
                    onChange={onFileChange}
                  />
                </div>

                <div className="grid gap-2 sm:col-span-5">
                  <Label htmlFor="storage-key">{t('storage.upload.keyLabel')}</Label>
                  <Input
                    id="storage-key"
                    value={uploadKey}
                    onChange={(event) => setUploadKey(event.target.value)}
                    name="key"
                    className="font-mono text-sm"
                    placeholder={t('storage.upload.keyPlaceholder')}
                    disabled={uploading}
                  />
                </div>

                <div className="flex items-end sm:col-span-2">
                  <Button
                    type="submit"
                    className="w-full"
                    disabled={uploading || !selectedFile || uploadKey.trim() === ''}
                  >
                    <Upload className="size-4 shrink-0" aria-hidden="true" />
                    {uploading ? t('storage.upload.uploading') : t('storage.upload.submit')}
                  </Button>
                </div>
              </form>
            </CardContent>
          </Card>
        ) : null}

        <Card>
          <CardHeader className="flex flex-col gap-4 sm:flex-row sm:items-end sm:justify-between">
            <div className="grid gap-1">
              <CardTitle as="h2">{t('storage.list.title')}</CardTitle>
              <CardDescription className="tabular-nums">
                {t('storage.list.count', { count: objects.length })}
              </CardDescription>
            </div>

            <form
              className="flex flex-wrap items-end gap-2"
              onSubmit={(event) => {
                event.preventDefault();
                void applyPrefixFilter();
              }}
            >
              <div className="grid gap-1.5">
                <Label htmlFor="storage-prefix">{t('storage.filter.label')}</Label>
                <Input
                  id="storage-prefix"
                  value={prefixFilter}
                  onChange={(event) => setPrefixFilter(event.target.value)}
                  className="w-56 font-mono text-sm"
                  placeholder={t('storage.filter.placeholder')}
                  disabled={filtering}
                />
              </div>
              <Button type="submit" variant="outline" disabled={filtering}>
                <Search className="size-4 shrink-0" aria-hidden="true" />
                {t('storage.filter.apply')}
              </Button>
            </form>
          </CardHeader>

          <CardContent>
            {objects.length === 0 ? (
              <div className="flex flex-col items-center gap-2 rounded-lg border border-dashed border-border px-6 py-12 text-center">
                <HardDrive className="size-6 text-muted-foreground" aria-hidden="true" />
                <p className="text-sm font-medium text-foreground">{t('storage.empty.title')}</p>
                <p className="text-sm text-muted-foreground">
                  {t('storage.empty.description')}
                </p>
              </div>
            ) : (
              <Table caption={t('storage.list.title')}>
                <thead>
                  <tr>
                    <th scope="col">{t('storage.columns.object')}</th>
                    <th scope="col">{t('storage.columns.type')}</th>
                    <th scope="col">
                      <span className="block text-end">{t('storage.columns.size')}</span>
                    </th>
                    <th scope="col">{t('storage.columns.sha256')}</th>
                    <th scope="col">{t('storage.columns.created')}</th>
                    <th scope="col">
                      <span className="block text-end">{t('common.actions')}</span>
                    </th>
                  </tr>
                </thead>
                <tbody>
                  {objects.map((item) => (
                    <tr key={item.id}>
                      <td>
                        <div className="grid min-w-0 gap-0.5">
                          <span className="truncate font-mono text-xs font-medium text-foreground">
                            {item.objectKey}
                          </span>
                          {item.originalFilename ? (
                            <span className="truncate text-xs text-muted-foreground">
                              {item.originalFilename}
                            </span>
                          ) : null}
                        </div>
                      </td>
                      <td className="whitespace-nowrap text-xs text-muted-foreground">
                        {item.contentType || 'application/octet-stream'}
                      </td>
                      <td className="whitespace-nowrap tabular-nums">
                        <span className="block text-end">{formatBytes(item.sizeBytes)}</span>
                      </td>
                      <td className="whitespace-nowrap font-mono text-xs text-muted-foreground tabular-nums">
                        {item.sha256Hex ? item.sha256Hex.slice(0, 12) : '—'}
                      </td>
                      <td className="whitespace-nowrap text-xs text-muted-foreground tabular-nums">
                        {formatDate(item.createdAt) || '—'}
                      </td>
                      <td>
                        <div className="flex justify-end gap-2">
                          <Button
                            variant="outline"
                            size="sm"
                            disabled={downloadingId === item.id}
                            onClick={() => {
                              void openSignedDownload(item);
                            }}
                          >
                            <Download className="size-4 shrink-0" aria-hidden="true" />
                            {t('storage.actions.download')}
                          </Button>
                          {props.canDelete ? (
                            <Button
                              variant="destructive"
                              size="sm"
                              onClick={() => requestDelete(item)}
                            >
                              <Trash2 className="size-4 shrink-0" aria-hidden="true" />
                              <span className="sr-only">{t('common.delete')}</span>
                            </Button>
                          ) : null}
                        </div>
                      </td>
                    </tr>
                  ))}
                </tbody>
              </Table>
            )}
          </CardContent>
        </Card>

        <Dialog
          open={deleteDialogOpen}
          onOpenChange={setDeleteDialogOpen}
          title={t('storage.delete.title')}
          description={
            objectToDelete
              ? t('storage.delete.description', { key: objectToDelete.objectKey })
              : ''
          }
          closeLabel={t('app.close')}
          footer={
            <>
              <Button
                variant="outline"
                disabled={deleting}
                onClick={() => setDeleteDialogOpen(false)}
              >
                {t('common.cancel')}
              </Button>
              <Button
                variant="destructive"
                disabled={deleting}
                onClick={() => {
                  void confirmDelete();
                }}
              >
                {t('storage.delete.confirm')}
              </Button>
            </>
          }
        >
          <p className="text-sm text-muted-foreground">{t('storage.delete.warning')}</p>
        </Dialog>
      </div>
    </AppLayout>
  );
}

export default StorageIndex;
