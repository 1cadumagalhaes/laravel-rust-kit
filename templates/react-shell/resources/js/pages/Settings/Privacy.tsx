import { useEffect, useState } from 'react';
import { Head } from '@inertiajs/react';
import {
  CheckCircle2,
  Download,
  FileDown,
  ShieldAlert,
  ShieldCheck,
  Trash2,
  TriangleAlert,
} from 'lucide-react';
import {
  Alert,
  AlertDescription,
  AlertTitle,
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
  Select,
  Table,
  type SelectOption,
} from '@/components/ui';
import { useI18n } from '@/hooks/useI18n';
import { csrfHeaders, extractErrorMessage } from '@/lib/webauthn';
import SettingsLayout from '@/layouts/SettingsLayout';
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

export default function Privacy(props: PrivacySettingsPageProps) {
  const { t, formatDate, formatNumber } = useI18n();

  const [exportsList, setExportsList] = useState<PrivacyExportRequestDto[]>(() => [
    ...props.exports,
  ]);
  const [consentsList, setConsentsList] = useState<PrivacyConsentDto[]>(() => [
    ...props.consents,
  ]);
  const [deletionsList, setDeletionsList] = useState<PrivacyDeletionRequestDto[]>(() => [
    ...props.deletions,
  ]);

  useEffect(() => {
    setExportsList([...props.exports]);
  }, [props.exports]);

  useEffect(() => {
    setConsentsList([...props.consents]);
  }, [props.consents]);

  useEffect(() => {
    setDeletionsList([...props.deletions]);
  }, [props.deletions]);

  const [exportScope, setExportScopeState] = useState<'account' | 'global'>('account');
  const [requestingExport, setRequestingExport] = useState(false);
  const [downloadingExportId, setDownloadingExportId] = useState<string | null>(null);

  const [consentPurpose, setConsentPurpose] = useState('');
  const [consentPolicyVersion, setConsentPolicyVersion] = useState('1.0');
  const consentSource = 'privacy_settings';
  const [savingConsent, setSavingConsent] = useState(false);
  const [withdrawingPurpose, setWithdrawingPurpose] = useState<string | null>(null);

  const [deletionMode, setDeletionModeState] = useState<PrivacyDeletionModeDto>('delete');
  const [deletionScope, setDeletionScopeState] = useState<PrivacyDeletionScopeDto>('account');
  const [deletionReason, setDeletionReason] = useState('');
  const [deletionDialogOpen, setDeletionDialogOpen] = useState(false);
  const [requestingDeletion, setRequestingDeletion] = useState(false);
  const [soleOwnerBlocks, setSoleOwnerBlocks] = useState<SoleOwnerBlockPayload[]>([]);

  const [errorMessage, setErrorMessage] = useState<string | null>(null);
  const [statusMessage, setStatusMessage] = useState<string | null>(null);

  const scopeOptions: SelectOption[] = [
    { value: 'account', label: t('privacy.scope.account') },
    { value: 'global', label: t('privacy.scope.global') },
  ];

  const deletionModeOptions: SelectOption[] = [
    { value: 'delete', label: t('privacy.deletion.mode.delete') },
    { value: 'anonymize', label: t('privacy.deletion.mode.anonymize') },
  ];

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
    return `${formatNumber(value, { maximumFractionDigits: 1 })} ${units[index] ?? 'KB'}`;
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

  function setExportScope(value: string | undefined): void {
    if (value === 'account' || value === 'global') {
      setExportScopeState(value);
    }
  }

  function setDeletionMode(value: string | undefined): void {
    if (value === 'delete' || value === 'anonymize') {
      setDeletionModeState(value);
    }
  }

  function setDeletionScope(value: string | undefined): void {
    if (value === 'account' || value === 'global') {
      setDeletionScopeState(value);
    }
  }

  function upsertExport(item: PrivacyExportRequestDto): void {
    setExportsList((current) => [item, ...current.filter((row) => row.id !== item.id)]);
  }

  function upsertConsent(item: PrivacyConsentDto): void {
    setConsentsList((current) => [item, ...current.filter((row) => row.id !== item.id)]);
  }

  function upsertDeletion(item: PrivacyDeletionRequestDto): void {
    setDeletionsList((current) => [item, ...current.filter((row) => row.id !== item.id)]);
  }

  async function requestExport(): Promise<void> {
    setRequestingExport(true);
    setErrorMessage(null);
    setStatusMessage(null);
    try {
      const response = await fetch('/settings/privacy/exports', {
        method: 'POST',
        headers: csrfHeaders(),
        credentials: 'same-origin',
        body: JSON.stringify({ scope: exportScope }),
      });
      const payload: unknown = await response.json().catch(() => null);
      if (!response.ok) {
        setErrorMessage(extractErrorMessage(payload, t('privacy.errors.export')));
        return;
      }
      const data = payload as {
        export?: PrivacyExportRequestDto;
        downloadUrl?: string | null;
      } | null;
      if (data?.export) {
        upsertExport(data.export);
      }
      if (data?.downloadUrl && isSafeUrl(data.downloadUrl)) {
        window.open(data.downloadUrl, '_blank', 'noopener,noreferrer');
      }
      setStatusMessage(t('privacy.exports.requested'));
    } catch {
      setErrorMessage(t('privacy.errors.export'));
    } finally {
      setRequestingExport(false);
    }
  }

  async function mintExportDownload(exportRow: PrivacyExportRequestDto): Promise<void> {
    setDownloadingExportId(exportRow.id);
    setErrorMessage(null);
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
        setErrorMessage(extractErrorMessage(payload, t('privacy.errors.downloadExport')));
        return;
      }
      const data = payload as {
        export?: PrivacyExportRequestDto;
        downloadUrl?: string | null;
      } | null;
      if (data?.export) {
        upsertExport(data.export);
      }
      if (data?.downloadUrl && isSafeUrl(data.downloadUrl)) {
        window.open(data.downloadUrl, '_blank', 'noopener,noreferrer');
      } else {
        setErrorMessage(t('privacy.errors.downloadExport'));
      }
    } catch {
      setErrorMessage(t('privacy.errors.downloadExport'));
    } finally {
      setDownloadingExportId(null);
    }
  }

  async function grantConsent(): Promise<void> {
    const purpose = consentPurpose.trim();
    const policyVersion = consentPolicyVersion.trim();
    setErrorMessage(null);
    setStatusMessage(null);
    if (purpose === '' || policyVersion === '') {
      setErrorMessage(t('privacy.errors.consentFields'));
      return;
    }
    setSavingConsent(true);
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
        setErrorMessage(extractErrorMessage(payload, t('privacy.errors.consentSave')));
        return;
      }
      const data = payload as { consent?: PrivacyConsentDto } | null;
      if (data?.consent) {
        upsertConsent(data.consent);
      }
      setConsentPurpose('');
      setStatusMessage(t('privacy.consents.granted'));
    } catch {
      setErrorMessage(t('privacy.errors.consentSave'));
    } finally {
      setSavingConsent(false);
    }
  }

  async function withdrawConsent(purpose: string): Promise<void> {
    setWithdrawingPurpose(purpose);
    setErrorMessage(null);
    setStatusMessage(null);
    try {
      const response = await fetch('/settings/privacy/consents/withdraw', {
        method: 'POST',
        headers: csrfHeaders(),
        credentials: 'same-origin',
        body: JSON.stringify({ purpose }),
      });
      const payload: unknown = await response.json().catch(() => null);
      if (!response.ok) {
        setErrorMessage(extractErrorMessage(payload, t('privacy.errors.consentWithdraw')));
        return;
      }
      const data = payload as { consent?: PrivacyConsentDto } | null;
      if (data?.consent) {
        upsertConsent(data.consent);
      }
      setStatusMessage(t('privacy.consents.withdrawn'));
    } catch {
      setErrorMessage(t('privacy.errors.consentWithdraw'));
    } finally {
      setWithdrawingPurpose(null);
    }
  }

  async function submitDeletion(): Promise<void> {
    setRequestingDeletion(true);
    setErrorMessage(null);
    setStatusMessage(null);
    setSoleOwnerBlocks([]);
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
        const conflict = payload as {
          error?: string;
          blocks?: SoleOwnerBlockPayload[];
        } | null;
        const blocks = Array.isArray(conflict?.blocks) ? conflict.blocks : [];
        setSoleOwnerBlocks(blocks);
        setErrorMessage(
          blocks.length > 0 ? null : t('privacy.deletion.blockedTitle'),
        );
        setDeletionDialogOpen(false);
        return;
      }
      if (!response.ok) {
        setErrorMessage(extractErrorMessage(payload, t('privacy.errors.deletion')));
        setDeletionDialogOpen(false);
        return;
      }
      const data = payload as { deletion?: PrivacyDeletionRequestDto } | null;
      if (data?.deletion) {
        upsertDeletion(data.deletion);
      }
      setDeletionReason('');
      setDeletionDialogOpen(false);
      setStatusMessage(t('privacy.deletion.requested'));
    } catch {
      setErrorMessage(t('privacy.errors.deletion'));
      setDeletionDialogOpen(false);
    } finally {
      setRequestingDeletion(false);
    }
  }

  return (
    <SettingsLayout>
      <Head title={t('privacy.title')} />

      <div className="flex flex-col gap-6">
        <header className="grid gap-1">
          <h1 className="text-2xl font-semibold tracking-tight">{t('privacy.title')}</h1>
          <p className="text-sm text-muted-foreground">{t('privacy.description')}</p>
        </header>

        {errorMessage ? (
          <Alert variant="destructive" role="alert">
            <TriangleAlert className="mt-0.5 size-4 shrink-0 text-destructive" aria-hidden="true" />
            <AlertDescription>{errorMessage}</AlertDescription>
          </Alert>
        ) : null}

        {statusMessage ? (
          <Alert variant="success" role="status">
            <CheckCircle2 className="mt-0.5 size-4 shrink-0 text-success" aria-hidden="true" />
            <AlertDescription>{statusMessage}</AlertDescription>
          </Alert>
        ) : null}

        {soleOwnerBlocks.length > 0 ? (
          <Alert variant="destructive" role="alert">
            <ShieldAlert className="mt-0.5 size-5 shrink-0 text-destructive" aria-hidden="true" />
            <div className="grid gap-2">
              <AlertTitle>{t('privacy.deletion.blockedTitle')}</AlertTitle>
              <AlertDescription>
                <p className="mb-2">{t('privacy.deletion.blockedDescription')}</p>
                <ul className="grid gap-1.5 text-sm">
                  {soleOwnerBlocks.map((block) => (
                    <li
                      key={block.accountId}
                      className="rounded-md border border-destructive/30 bg-background/60 px-3 py-2"
                    >
                      <p className="font-medium text-foreground">
                        {block.accountName || block.accountId}
                        <span className="ms-2 text-xs text-muted-foreground tabular-nums">
                          {t('privacy.deletion.blockMembers', { count: block.memberCount })}
                        </span>
                      </p>
                      <p className="text-xs text-muted-foreground">{block.reason}</p>
                    </li>
                  ))}
                </ul>
              </AlertDescription>
            </div>
          </Alert>
        ) : null}

        {/* Data Exports */}
        <Card>
          <CardHeader>
            <CardTitle as="h2">{t('privacy.exports.title')}</CardTitle>
            <CardDescription>{t('privacy.exports.description')}</CardDescription>
          </CardHeader>
          <CardContent className="grid gap-5">
            <form
              className="flex flex-col gap-3 sm:flex-row sm:items-end"
              onSubmit={(event) => {
                event.preventDefault();
                void requestExport();
              }}
            >
              <div className="grid gap-1.5 sm:w-56">
                <Label htmlFor="privacy-export-scope">{t('privacy.scope.label')}</Label>
                <Select
                  id="privacy-export-scope"
                  value={exportScope}
                  options={scopeOptions}
                  disabled={requestingExport}
                  onValueChange={setExportScope}
                />
              </div>
              <Button type="submit" disabled={requestingExport}>
                <FileDown className="size-4 shrink-0" aria-hidden="true" />
                {requestingExport
                  ? t('privacy.exports.requesting')
                  : t('privacy.exports.requestAction')}
              </Button>
            </form>

            {exportsList.length === 0 ? (
              <p className="text-sm text-muted-foreground">{t('privacy.exports.empty')}</p>
            ) : (
              <Table caption={t('privacy.exports.title')}>
                <thead>
                  <tr>
                    <th scope="col">{t('privacy.exports.columns.scope')}</th>
                    <th scope="col">{t('privacy.exports.columns.status')}</th>
                    <th scope="col">
                      <span className="block text-end">{t('privacy.exports.columns.size')}</span>
                    </th>
                    <th scope="col">
                      <span className="block text-end">
                        {t('privacy.exports.columns.redacted')}
                      </span>
                    </th>
                    <th scope="col">{t('privacy.exports.columns.created')}</th>
                    <th scope="col">
                      <span className="block text-end">{t('common.actions')}</span>
                    </th>
                  </tr>
                </thead>
                <tbody>
                  {exportsList.map((row) => (
                    <tr key={row.id}>
                      <td className="capitalize">{row.scope}</td>
                      <td>
                        <Badge variant={exportStatusVariant(row.status)}>
                          {exportStatusLabel(row.status)}
                        </Badge>
                      </td>
                      <td className="whitespace-nowrap tabular-nums">
                        <span className="block text-end">{formatBytes(row.sizeBytes)}</span>
                      </td>
                      <td className="whitespace-nowrap tabular-nums">
                        <span className="block text-end">
                          {formatNumber(row.redactedFieldCount)}
                        </span>
                      </td>
                      <td className="whitespace-nowrap text-xs text-muted-foreground tabular-nums">
                        {formatDate(row.createdAt) || '—'}
                      </td>
                      <td>
                        <div className="flex justify-end">
                          {row.status === 'completed' && row.storageObjectKey ? (
                            <Button
                              variant="outline"
                              size="sm"
                              disabled={downloadingExportId === row.id}
                              onClick={() => {
                                void mintExportDownload(row);
                              }}
                            >
                              <Download className="size-4 shrink-0" aria-hidden="true" />
                              {t('privacy.exports.downloadAction')}
                            </Button>
                          ) : (
                            <span className="text-xs text-muted-foreground">—</span>
                          )}
                        </div>
                      </td>
                    </tr>
                  ))}
                </tbody>
              </Table>
            )}
          </CardContent>
        </Card>

        {/* Consents */}
        <Card>
          <CardHeader>
            <CardTitle as="h2">{t('privacy.consents.title')}</CardTitle>
            <CardDescription>{t('privacy.consents.description')}</CardDescription>
          </CardHeader>
          <CardContent className="grid gap-5">
            <form
              className="grid gap-4 sm:grid-cols-12"
              noValidate
              onSubmit={(event) => {
                event.preventDefault();
                void grantConsent();
              }}
            >
              <div className="grid gap-1.5 sm:col-span-5">
                <Label htmlFor="consent-purpose">{t('privacy.consents.purposeLabel')}</Label>
                <Input
                  id="consent-purpose"
                  placeholder={t('privacy.consents.purposePlaceholder')}
                  value={consentPurpose}
                  onChange={(event) => {
                    setConsentPurpose(event.target.value);
                  }}
                  disabled={savingConsent}
                  required
                />
              </div>
              <div className="grid gap-1.5 sm:col-span-3">
                <Label htmlFor="consent-version">{t('privacy.consents.versionLabel')}</Label>
                <Input
                  id="consent-version"
                  className="font-mono text-sm"
                  value={consentPolicyVersion}
                  onChange={(event) => {
                    setConsentPolicyVersion(event.target.value);
                  }}
                  disabled={savingConsent}
                  required
                />
              </div>
              <div className="flex items-end sm:col-span-4">
                <Button
                  type="submit"
                  className="w-full"
                  disabled={
                    savingConsent ||
                    consentPurpose.trim() === '' ||
                    consentPolicyVersion.trim() === ''
                  }
                >
                  <ShieldCheck className="size-4 shrink-0" aria-hidden="true" />
                  {t('privacy.consents.grantAction')}
                </Button>
              </div>
            </form>

            {consentsList.length === 0 ? (
              <p className="text-sm text-muted-foreground">{t('privacy.consents.empty')}</p>
            ) : (
              <Table caption={t('privacy.consents.title')}>
                <thead>
                  <tr>
                    <th scope="col">{t('privacy.consents.columns.purpose')}</th>
                    <th scope="col">{t('privacy.consents.columns.version')}</th>
                    <th scope="col">{t('privacy.consents.columns.status')}</th>
                    <th scope="col">{t('privacy.consents.columns.grantedAt')}</th>
                    <th scope="col">
                      <span className="block text-end">{t('common.actions')}</span>
                    </th>
                  </tr>
                </thead>
                <tbody>
                  {consentsList.map((consent) => (
                    <tr key={consent.id}>
                      <td className="font-mono text-xs font-medium">{consent.purpose}</td>
                      <td className="font-mono text-xs tabular-nums">{consent.policyVersion}</td>
                      <td>
                        <Badge variant={consent.status === 'granted' ? 'success' : 'outline'}>
                          {consentStatusLabel(consent.status)}
                        </Badge>
                      </td>
                      <td className="whitespace-nowrap text-xs text-muted-foreground tabular-nums">
                        {formatDate(consent.grantedAt) || '—'}
                      </td>
                      <td>
                        <div className="flex justify-end">
                          {consent.status === 'granted' ? (
                            <Button
                              variant="outline"
                              size="sm"
                              disabled={withdrawingPurpose === consent.purpose}
                              onClick={() => {
                                void withdrawConsent(consent.purpose);
                              }}
                            >
                              {t('privacy.consents.withdrawAction')}
                            </Button>
                          ) : (
                            <span className="text-xs text-muted-foreground tabular-nums">
                              {formatDate(consent.withdrawnAt) || '—'}
                            </span>
                          )}
                        </div>
                      </td>
                    </tr>
                  ))}
                </tbody>
              </Table>
            )}
          </CardContent>
        </Card>

        {/* Account Deletion / Anonymization */}
        <Card>
          <CardHeader>
            <CardTitle as="h2">{t('privacy.deletion.title')}</CardTitle>
            <CardDescription>{t('privacy.deletion.description')}</CardDescription>
          </CardHeader>
          <CardContent className="grid gap-5">
            {!props.allowSelfDeletion ? (
              <Alert variant="default" role="note">
                <AlertDescription className="text-muted-foreground">
                  {t('privacy.deletion.disabledNote')}
                </AlertDescription>
              </Alert>
            ) : (
              <form
                className="grid gap-4"
                noValidate
                onSubmit={(event) => {
                  event.preventDefault();
                  setDeletionDialogOpen(true);
                }}
              >
                <div className="grid gap-4 sm:grid-cols-2">
                  <div className="grid gap-1.5">
                    <Label htmlFor="deletion-mode">{t('privacy.deletion.modeLabel')}</Label>
                    <Select
                      id="deletion-mode"
                      value={deletionMode}
                      options={deletionModeOptions}
                      onValueChange={setDeletionMode}
                    />
                  </div>
                  <div className="grid gap-1.5">
                    <Label htmlFor="deletion-scope">{t('privacy.scope.label')}</Label>
                    <Select
                      id="deletion-scope"
                      value={deletionScope}
                      options={scopeOptions}
                      onValueChange={setDeletionScope}
                    />
                  </div>
                </div>

                <div className="grid gap-1.5">
                  <Label htmlFor="deletion-reason">{t('privacy.deletion.reasonLabel')}</Label>
                  <Input
                    id="deletion-reason"
                    placeholder={t('privacy.deletion.reasonPlaceholder')}
                    value={deletionReason}
                    onChange={(event) => {
                      setDeletionReason(event.target.value);
                    }}
                  />
                </div>

                <div className="flex justify-start">
                  <Button type="submit" variant="destructive">
                    <Trash2 className="size-4 shrink-0" aria-hidden="true" />
                    {t('privacy.deletion.requestAction')}
                  </Button>
                </div>
              </form>
            )}

            {deletionsList.length > 0 ? (
              <div className="grid gap-2 pt-2">
                <h3 className="text-sm font-semibold text-foreground">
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
                    {deletionsList.map((item) => (
                      <tr key={item.id}>
                        <td>{deletionModeLabel(item.mode)}</td>
                        <td className="capitalize">{item.scope}</td>
                        <td>
                          <Badge variant={deletionStatusVariant(item.status)}>
                            {deletionStatusLabel(item.status)}
                          </Badge>
                        </td>
                        <td className="whitespace-nowrap text-xs text-muted-foreground tabular-nums">
                          {formatDate(item.createdAt) || '—'}
                        </td>
                      </tr>
                    ))}
                  </tbody>
                </Table>
              </div>
            ) : null}
          </CardContent>
        </Card>

        <Dialog
          open={deletionDialogOpen}
          onOpenChange={setDeletionDialogOpen}
          title={t('privacy.deletion.dialogTitle')}
          description={t('privacy.deletion.dialogDescription', {
            mode:
              deletionMode === 'delete'
                ? t('privacy.deletion.mode.delete')
                : t('privacy.deletion.mode.anonymize'),
            scope:
              deletionScope === 'account'
                ? t('privacy.scope.account')
                : t('privacy.scope.global'),
          })}
          closeLabel={t('app.close')}
          footer={
            <>
              <Button
                variant="outline"
                disabled={requestingDeletion}
                onClick={() => {
                  setDeletionDialogOpen(false);
                }}
              >
                {t('common.cancel')}
              </Button>
              <Button
                variant="destructive"
                disabled={requestingDeletion}
                onClick={() => {
                  void submitDeletion();
                }}
              >
                {t('privacy.deletion.confirmAction')}
              </Button>
            </>
          }
        >
          <p className="text-sm text-muted-foreground">
            {t('privacy.deletion.dialogWarning')}
          </p>
        </Dialog>
      </div>
    </SettingsLayout>
  );
}
