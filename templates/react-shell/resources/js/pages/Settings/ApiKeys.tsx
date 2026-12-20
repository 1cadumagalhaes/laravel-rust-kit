import { useEffect, useState } from 'react';
import { Head, router } from '@inertiajs/react';
import { Check, Copy, KeyRound, Plus, Trash2, TriangleAlert } from 'lucide-react';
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
  ApiKeyDto,
  ApiKeyEnvironment,
  ApiKeysPageProps,
  CreatedApiKeyResponseDto,
} from '@/types/api';

export default function ApiKeys(props: ApiKeysPageProps) {
  const { t, formatDate, formatNumber } = useI18n();

  const [keys, setKeys] = useState<ApiKeyDto[]>(() => [...props.keys]);
  const [createDialogOpen, setCreateDialogOpen] = useState(false);
  const [revokeDialogOpen, setRevokeDialogOpen] = useState(false);
  const [keyToRevoke, setKeyToRevoke] = useState<ApiKeyDto | null>(null);

  const [name, setName] = useState('');
  const [environment, setEnvironment] = useState<ApiKeyEnvironment>(props.defaultEnvironment);
  const [selectedScopes, setSelectedScopes] = useState<string[]>([]);
  const [rateLimitInput, setRateLimitInput] = useState(String(props.defaultRateLimitPerMinute));
  const [expiresAtInput, setExpiresAtInput] = useState('');

  const [creating, setCreating] = useState(false);
  const [revoking, setRevoking] = useState(false);
  const [revealedSecret, setRevealedSecret] = useState<string | null>(null);
  const [revealedName, setRevealedName] = useState('');
  const [copied, setCopied] = useState(false);
  const [errorMessage, setErrorMessage] = useState<string | null>(null);
  const [createError, setCreateError] = useState<string | null>(null);

  useEffect(() => {
    setKeys([...props.keys]);
  }, [props.keys]);

  const environmentOptions: SelectOption[] = props.environments.map((env) => ({
    value: env,
    label: env === 'live' ? t('apiKeys.env.live') : t('apiKeys.env.test'),
  }));

  function handleEnvironmentChange(value: string | undefined): void {
    if (value === 'live' || value === 'test') {
      setEnvironment(value);
    }
  }

  function toggleScope(scope: string): void {
    setSelectedScopes((current) =>
      current.includes(scope)
        ? current.filter((item) => item !== scope)
        : [...current, scope],
    );
  }

  function openCreateDialog(): void {
    setCreateError(null);
    setName('');
    setEnvironment(props.defaultEnvironment);
    setSelectedScopes(props.availableScopes.slice(0, 1).map((opt) => opt.scope));
    setRateLimitInput(String(props.defaultRateLimitPerMinute));
    setExpiresAtInput('');
    setCreateDialogOpen(true);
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

  async function createKey(): Promise<void> {
    setCreateError(null);
    const trimmedName = name.trim();
    if (trimmedName === '') {
      setCreateError(t('apiKeys.errors.nameRequired'));
      return;
    }
    if (selectedScopes.length === 0) {
      setCreateError(t('apiKeys.errors.scopesRequired'));
      return;
    }

    let rateLimitPerMinute: number | null = null;
    const rawLimit = rateLimitInput.trim();
    if (rawLimit !== '') {
      const parsed = Number(rawLimit);
      if (!Number.isInteger(parsed) || parsed < 1 || parsed > props.maxRateLimitPerMinute) {
        setCreateError(
          t('apiKeys.errors.rateLimitRange', {
            max: formatNumber(props.maxRateLimitPerMinute),
          }),
        );
        return;
      }
      rateLimitPerMinute = parsed;
    }

    let expiresAt: string | null = null;
    if (expiresAtInput.trim() !== '') {
      const parsedDate = new Date(expiresAtInput);
      if (Number.isNaN(parsedDate.getTime()) || parsedDate.getTime() <= Date.now()) {
        setCreateError(t('apiKeys.errors.invalidExpiry'));
        return;
      }
      expiresAt = parsedDate.toISOString();
    }

    setCreating(true);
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
        setCreateError(extractErrorMessage(payload, t('apiKeys.errors.create')));
        return;
      }
      const created = payload as Partial<CreatedApiKeyResponseDto> | null;
      if (created?.apiKey) {
        const apiKey = created.apiKey;
        setKeys((current) => [apiKey, ...current]);
        setRevealedName(apiKey.name);
      }
      if (created?.plaintextKey) {
        setRevealedSecret(created.plaintextKey);
        setCopied(false);
      }
      setCreateDialogOpen(false);
    } catch {
      setCreateError(t('apiKeys.errors.create'));
    } finally {
      setCreating(false);
    }
  }

  async function copySecret(): Promise<void> {
    if (!revealedSecret || typeof navigator === 'undefined' || !navigator.clipboard) {
      return;
    }
    try {
      await navigator.clipboard.writeText(revealedSecret);
      setCopied(true);
    } catch {
      setCopied(false);
    }
  }

  function dismissSecret(): void {
    setRevealedSecret(null);
    setRevealedName('');
    setCopied(false);
  }

  function requestRevoke(item: ApiKeyDto): void {
    setKeyToRevoke(item);
    setRevokeDialogOpen(true);
  }

  function confirmRevoke(): void {
    const target = keyToRevoke;
    if (!target || !props.canManage) {
      return;
    }
    setErrorMessage(null);
    setRevoking(true);
    router.delete(`/settings/api-keys/${encodeURIComponent(target.id)}`, {
      preserveScroll: true,
      onSuccess: () => {
        setKeys((current) =>
          current.map((item) =>
            item.id === target.id ? { ...item, revokedAt: new Date().toISOString() } : item,
          ),
        );
        setRevokeDialogOpen(false);
        setKeyToRevoke(null);
      },
      onError: () => {
        setErrorMessage(t('apiKeys.errors.revoke'));
      },
      onFinish: () => {
        setRevoking(false);
      },
    });
  }

  return (
    <SettingsLayout>
      <Head title={t('apiKeys.title')} />

      <div className="flex flex-col gap-6">
        <header className="flex flex-col gap-3 sm:flex-row sm:items-start sm:justify-between">
          <div className="grid gap-1">
            <h1 className="text-2xl font-semibold tracking-tight">{t('apiKeys.title')}</h1>
            <p className="text-sm text-muted-foreground">{t('apiKeys.description')}</p>
          </div>

          {props.canManage ? (
            <Button onClick={openCreateDialog}>
              <Plus className="size-4 shrink-0" aria-hidden="true" />
              {t('apiKeys.actions.create')}
            </Button>
          ) : null}
        </header>

        {revealedSecret ? (
          <Alert variant="warning" role="alert">
            <TriangleAlert className="mt-0.5 size-5 shrink-0 text-warning" aria-hidden="true" />
            <div className="grid min-w-0 flex-1 gap-2">
              <AlertTitle>{t('apiKeys.reveal.title', { name: revealedName })}</AlertTitle>
              <AlertDescription className="grid gap-3">
                <p>{t('apiKeys.reveal.warning')}</p>
                <div className="flex flex-col gap-2 sm:flex-row sm:items-center">
                  <code className="block min-w-0 flex-1 overflow-x-auto rounded-md border border-border bg-background px-3 py-2 font-mono text-xs text-foreground select-all">
                    {revealedSecret}
                  </code>
                  <div className="flex shrink-0 items-center gap-2">
                    <Button
                      variant="outline"
                      size="sm"
                      onClick={() => {
                        void copySecret();
                      }}
                    >
                      {copied ? (
                        <Check className="size-4 shrink-0 text-success" aria-hidden="true" />
                      ) : (
                        <Copy className="size-4 shrink-0" aria-hidden="true" />
                      )}
                      {copied ? t('apiKeys.reveal.copied') : t('apiKeys.reveal.copy')}
                    </Button>
                    <Button variant="ghost" size="sm" onClick={dismissSecret}>
                      {t('app.dismiss')}
                    </Button>
                  </div>
                </div>
              </AlertDescription>
            </div>
          </Alert>
        ) : null}

        {errorMessage ? (
          <Alert variant="destructive" role="alert">
            <AlertDescription>{errorMessage}</AlertDescription>
          </Alert>
        ) : null}

        <Card>
          <CardHeader>
            <CardTitle as="h2">{t('apiKeys.list.title')}</CardTitle>
            <CardDescription className="tabular-nums">
              {t('apiKeys.list.description', {
                max: formatNumber(props.maxRateLimitPerMinute),
              })}
            </CardDescription>
          </CardHeader>
          <CardContent>
            {keys.length === 0 ? (
              <div className="flex flex-col items-center gap-2 rounded-lg border border-dashed border-border px-6 py-12 text-center">
                <KeyRound className="size-6 text-muted-foreground" aria-hidden="true" />
                <p className="text-sm font-medium text-foreground">
                  {t('apiKeys.empty.title')}
                </p>
                <p className="text-sm text-muted-foreground">
                  {t('apiKeys.empty.description')}
                </p>
              </div>
            ) : (
              <Table caption={t('apiKeys.list.title')}>
                <thead>
                  <tr>
                    <th scope="col">{t('apiKeys.columns.name')}</th>
                    <th scope="col">{t('apiKeys.columns.prefix')}</th>
                    <th scope="col">{t('apiKeys.columns.scopes')}</th>
                    <th scope="col">
                      <span className="block text-end">{t('apiKeys.columns.rateLimit')}</span>
                    </th>
                    <th scope="col">{t('apiKeys.columns.lastUsed')}</th>
                    <th scope="col">{t('apiKeys.columns.status')}</th>
                    <th scope="col">
                      <span className="block text-end">{t('common.actions')}</span>
                    </th>
                  </tr>
                </thead>
                <tbody>
                  {keys.map((item) => {
                    const status = keyStatus(item);
                    return (
                      <tr key={item.id}>
                        <td>
                          <div className="grid gap-0.5">
                            <span className="font-medium text-foreground">{item.name}</span>
                            <span className="text-xs uppercase text-muted-foreground">
                              {item.environment}
                            </span>
                          </div>
                        </td>
                        <td className="whitespace-nowrap font-mono text-xs tabular-nums">
                          {item.keyPrefix}…
                        </td>
                        <td className="font-mono text-xs text-muted-foreground">
                          {item.scopes.join(', ')}
                        </td>
                        <td className="whitespace-nowrap tabular-nums">
                          <span className="block text-end">
                            {item.rateLimitPerMinute !== null
                              ? `${formatNumber(item.rateLimitPerMinute)}/min`
                              : '—'}
                          </span>
                        </td>
                        <td className="whitespace-nowrap text-xs text-muted-foreground tabular-nums">
                          {formatDate(item.lastUsedAt) || '—'}
                        </td>
                        <td>
                          <Badge
                            variant={
                              status === 'active'
                                ? 'success'
                                : status === 'expired'
                                  ? 'warning'
                                  : 'outline'
                            }
                          >
                            {status === 'active'
                              ? t('apiKeys.status.active')
                              : status === 'expired'
                                ? t('apiKeys.status.expired')
                                : t('apiKeys.status.revoked')}
                          </Badge>
                        </td>
                        <td>
                          {props.canManage && item.revokedAt === null ? (
                            <div className="flex justify-end">
                              <Button
                                variant="destructive"
                                size="sm"
                                onClick={() => {
                                  requestRevoke(item);
                                }}
                              >
                                <Trash2 className="size-4 shrink-0" aria-hidden="true" />
                                {t('apiKeys.actions.revoke')}
                              </Button>
                            </div>
                          ) : (
                            <span className="block text-end text-xs text-muted-foreground">—</span>
                          )}
                        </td>
                      </tr>
                    );
                  })}
                </tbody>
              </Table>
            )}
          </CardContent>
        </Card>

        <Dialog
          open={createDialogOpen}
          onOpenChange={(open) => {
            setCreateDialogOpen(open);
            setCreateError(null);
          }}
          title={t('apiKeys.create.title')}
          description={t('apiKeys.create.description')}
          closeLabel={t('app.close')}
        >
          <form
            className="grid gap-4"
            noValidate
            onSubmit={(event) => {
              event.preventDefault();
              void createKey();
            }}
          >
            {createError ? (
              <Alert variant="destructive" role="alert">
                <AlertDescription>{createError}</AlertDescription>
              </Alert>
            ) : null}

            <div className="grid gap-1.5">
              <Label htmlFor="api-key-name">{t('apiKeys.fields.name')}</Label>
              <Input
                id="api-key-name"
                placeholder={t('apiKeys.fields.namePlaceholder')}
                value={name}
                onChange={(event) => {
                  setName(event.target.value);
                }}
                disabled={creating}
                required
              />
            </div>

            <div className="grid gap-4 sm:grid-cols-2">
              <div className="grid gap-1.5">
                <Label htmlFor="api-key-env">{t('apiKeys.fields.environment')}</Label>
                <Select
                  id="api-key-env"
                  value={environment}
                  options={environmentOptions}
                  disabled={creating}
                  onValueChange={handleEnvironmentChange}
                />
              </div>

              <div className="grid gap-1.5">
                <Label htmlFor="api-key-rate-limit">{t('apiKeys.fields.rateLimit')}</Label>
                <Input
                  id="api-key-rate-limit"
                  type="number"
                  min="1"
                  max={props.maxRateLimitPerMinute}
                  className="tabular-nums"
                  value={rateLimitInput}
                  onChange={(event) => {
                    setRateLimitInput(event.target.value);
                  }}
                  disabled={creating}
                />
              </div>
            </div>

            <div className="grid gap-1.5">
              <Label htmlFor="api-key-expires">{t('apiKeys.fields.expiresAt')}</Label>
              <Input
                id="api-key-expires"
                type="datetime-local"
                value={expiresAtInput}
                onChange={(event) => {
                  setExpiresAtInput(event.target.value);
                }}
                disabled={creating}
              />
            </div>

            <fieldset className="grid gap-2">
              <legend className="text-sm font-medium text-foreground">
                {t('apiKeys.fields.scopes')}
              </legend>
              {props.availableScopes.length === 0 ? (
                <p className="text-xs text-muted-foreground">{t('apiKeys.fields.noScopes')}</p>
              ) : (
                <div className="grid max-h-48 gap-1.5 overflow-y-auto rounded-lg border border-border p-3">
                  {props.availableScopes.map((option) => (
                    <label
                      key={option.scope}
                      className="flex cursor-pointer items-center gap-2.5 text-sm"
                    >
                      <input
                        type="checkbox"
                        checked={selectedScopes.includes(option.scope)}
                        disabled={creating}
                        className="size-4 accent-primary"
                        onChange={() => toggleScope(option.scope)}
                      />
                      <span className="min-w-0 truncate">
                        <span className="font-medium text-foreground">{option.label}</span>
                        <span className="ms-1.5 font-mono text-xs text-muted-foreground">
                          {option.scope}
                        </span>
                      </span>
                    </label>
                  ))}
                </div>
              )}
            </fieldset>

            <div className="flex flex-wrap justify-end gap-2 pt-2">
              <Button
                variant="outline"
                disabled={creating}
                onClick={() => {
                  setCreateDialogOpen(false);
                  setCreateError(null);
                }}
              >
                {t('common.cancel')}
              </Button>
              <Button
                type="submit"
                disabled={creating || name.trim() === '' || selectedScopes.length === 0}
              >
                {creating ? t('apiKeys.actions.creating') : t('apiKeys.actions.create')}
              </Button>
            </div>
          </form>
        </Dialog>

        <Dialog
          open={revokeDialogOpen}
          onOpenChange={setRevokeDialogOpen}
          title={t('apiKeys.revoke.title')}
          description={
            keyToRevoke ? t('apiKeys.revoke.description', { name: keyToRevoke.name }) : ''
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
                {t('apiKeys.actions.revoke')}
              </Button>
            </>
          }
        >
          <p className="text-sm text-muted-foreground">{t('apiKeys.revoke.warning')}</p>
        </Dialog>
      </div>
    </SettingsLayout>
  );
}
