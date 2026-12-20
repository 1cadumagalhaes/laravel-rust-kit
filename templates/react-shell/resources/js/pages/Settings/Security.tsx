import { useEffect, useRef, useState } from 'react';
import { Head, router, useForm } from '@inertiajs/react';
import {
  Check,
  Circle,
  CircleAlert,
  CircleCheck,
  KeyRound,
  Link2,
  Loader2,
  Lock,
  LogOut,
  RefreshCw,
  ShieldCheck,
  ShieldOff,
  Trash2,
  TriangleAlert,
  Unlink,
} from 'lucide-react';
import {
  SocialProviderIcon,
  canonicalProviderLabel,
} from '@/components/auth/SocialProviderIcon';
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
  PasswordInput,
  Table,
} from '@/components/ui';
import { useI18n } from '@/hooks/useI18n';
import { evaluatePasswordStrength } from '@/lib/validation';
import {
  csrfHeaders,
  extractErrorMessage,
  isWebAuthnSupported,
  serializeRegistrationCredential,
  toCreationOptions,
} from '@/lib/webauthn';
import SettingsLayout from '@/layouts/SettingsLayout';
import type { PasskeyDto, SecuritySettingsPageProps } from '@/types/auth';

interface TotpSetupPayload {
  secret: string;
  otpauthUrl: string;
  qrCodeSvg: string;
  recoveryCodes: string[];
}

interface PasswordFormData {
  current_password: string;
  password: string;
  password_confirmation: string;
}

export default function Security(props: SecuritySettingsPageProps) {
  const { t, formatDate } = useI18n();

  const passwordForm = useForm<PasswordFormData>({
    current_password: '',
    password: '',
    password_confirmation: '',
  });
  const [passwordDirty, setPasswordDirty] = useState({
    current_password: false,
    password: false,
    password_confirmation: false,
  });
  const [passwordSubmitAttempted, setPasswordSubmitAttempted] = useState(false);
  const [passkeyName, setPasskeyName] = useState('');
  const [totpConfirmCode, setTotpConfirmCode] = useState('');
  const [totpConfirmError, setTotpConfirmError] = useState<string | null>(null);

  const [totpSetup, setTotpSetup] = useState<TotpSetupPayload | null>(null);
  const [freshRecoveryCodes, setFreshRecoveryCodes] = useState<string[]>([]);
  const [totpBusy, setTotpBusy] = useState(false);
  const [totpError, setTotpError] = useState<string | null>(null);
  const [disableTotpError, setDisableTotpError] = useState<string | null>(null);

  const [passkeyBusy, setPasskeyBusy] = useState(false);
  const [passkeyError, setPasskeyError] = useState<string | null>(null);
  const [removePasskeyOpen, setRemovePasskeyOpen] = useState(false);
  const [passkeyToRemove, setPasskeyToRemove] = useState<PasskeyDto | null>(null);
  const [removePasskeyBusy, setRemovePasskeyBusy] = useState(false);

  const [disableTotpOpen, setDisableTotpOpen] = useState(false);

  const [revokingSessionId, setRevokingSessionId] = useState<string | null>(null);
  const [revokingOthers, setRevokingOthers] = useState(false);
  const [sessionError, setSessionError] = useState<string | null>(null);

  const [unlinkingProviderId, setUnlinkingProviderId] = useState<string | null>(null);
  const [socialError, setSocialError] = useState<string | null>(null);

  const [actionStatus, setActionStatus] = useState<string | null>(null);

  const shouldFocusPasswordErrors = useRef(false);

  useEffect(() => {
    if (!shouldFocusPasswordErrors.current) {
      return;
    }
    shouldFocusPasswordErrors.current = false;
    if (passwordForm.errors.current_password) {
      document.getElementById('security-current-password')?.focus();
      return;
    }
    if (passwordForm.errors.password) {
      document.getElementById('security-password')?.focus();
      return;
    }
    if (passwordForm.errors.password_confirmation) {
      document.getElementById('security-password-confirmation')?.focus();
    }
  }, [passwordForm.errors]);

  useEffect(() => {
    if (disableTotpError === null) {
      return;
    }
    document.getElementById('disable-totp-error')?.focus();
  }, [disableTotpError]);

  const totpQrDataUrl = totpSetup?.qrCodeSvg
    ? `data:image/svg+xml;charset=utf-8,${encodeURIComponent(totpSetup.qrCodeSvg)}`
    : null;
  const totpNeedsConfirmation =
    (props.totpEnabled && !props.totpConfirmed) || totpSetup !== null;
  const totpActive = props.totpEnabled && props.totpConfirmed;
  const totpStatusLabel = totpActive
    ? t('settings.security.totp.statusEnabled')
    : totpNeedsConfirmation
      ? t('settings.security.totp.statusPending')
      : t('settings.security.totp.statusDisabled');
  const removePasskeyDescription = t('settings.security.passkeys.removeDescription', {
    name: passkeyToRemove?.name ?? t('settings.security.passkeys.thisPasskey'),
  });
  const bannerStatus = actionStatus ?? props.status;

  function formattedDate(iso: string | null): string {
    const formatted = formatDate(iso);
    return formatted === '' ? '—' : formatted;
  }

  function isSocialLinked(providerId: string): boolean {
    return props.linkedSocialProviders.includes(providerId);
  }

  function socialRedirectHref(providerId: string): string {
    return `/auth/social/${encodeURIComponent(providerId)}/redirect`;
  }

  const currentPasswordError: string | null =
    (passwordDirty.current_password || passwordSubmitAttempted) &&
    passwordForm.data.current_password.length === 0
      ? t('validation.currentPasswordRequired')
      : null;

  const passwordStrength = evaluatePasswordStrength(passwordForm.data.password);
  const showPasswordStrength = passwordForm.data.password.length > 0;
  const strengthSegmentClass = (() => {
    switch (passwordStrength.level) {
      case 'weak':
        return 'bg-destructive';
      case 'fair':
        return 'bg-warning';
      case 'good':
        return 'bg-info';
      case 'strong':
        return 'bg-success';
    }
  })();
  const strengthTextClass = (() => {
    switch (passwordStrength.level) {
      case 'weak':
        return 'text-destructive';
      case 'fair':
        return 'text-warning';
      case 'good':
        return 'text-info';
      case 'strong':
        return 'text-success';
    }
  })();
  const passwordRuleItems = [
    {
      key: 'minLength',
      met: passwordStrength.rules.minLength,
      label: t('validation.passwordRules.minLength'),
    },
    {
      key: 'uppercase',
      met: passwordStrength.rules.uppercase,
      label: t('validation.passwordRules.uppercase'),
    },
    {
      key: 'lowercase',
      met: passwordStrength.rules.lowercase,
      label: t('validation.passwordRules.lowercase'),
    },
    {
      key: 'numberOrSymbol',
      met: passwordStrength.rules.numberOrSymbol,
      label: t('validation.passwordRules.numberOrSymbol'),
    },
  ];
  const newPasswordError: string | null =
    (passwordDirty.password || passwordSubmitAttempted) && passwordForm.data.password.length === 0
      ? t('validation.passwordRequired')
      : null;

  const confirmMatchState: 'idle' | 'match' | 'mismatch' =
    passwordForm.data.password_confirmation.length === 0
      ? 'idle'
      : passwordForm.data.password_confirmation === passwordForm.data.password
        ? 'match'
        : 'mismatch';
  const confirmPasswordError: string | null = (() => {
    if (!passwordDirty.password_confirmation && !passwordSubmitAttempted) {
      return null;
    }
    if (passwordForm.data.password_confirmation.length === 0) {
      return t('validation.confirmPasswordRequired');
    }
    if (passwordForm.data.password_confirmation !== passwordForm.data.password) {
      return t('validation.passwordMismatch');
    }
    return null;
  })();

  const hasPasswordClientErrors =
    currentPasswordError !== null || newPasswordError !== null || confirmPasswordError !== null;

  const currentPasswordDescribedBy = (() => {
    if (passwordForm.errors.current_password) {
      return 'security-current-password-server-error';
    }
    if (currentPasswordError) {
      return 'security-current-password-error';
    }
    return undefined;
  })();
  const newPasswordDescribedBy = (() => {
    const ids: string[] = [];
    if (passwordForm.errors.password) {
      ids.push('security-password-server-error');
    } else if (newPasswordError) {
      ids.push('security-password-error');
    }
    if (showPasswordStrength) {
      ids.push('security-password-strength');
    }
    return ids.length > 0 ? ids.join(' ') : undefined;
  })();
  const confirmPasswordDescribedBy = (() => {
    if (passwordForm.errors.password_confirmation) {
      return 'security-password-confirmation-server-error';
    }
    if (confirmMatchState !== 'idle') {
      return 'security-password-confirmation-match';
    }
    if (confirmPasswordError) {
      return 'security-password-confirmation-error';
    }
    return undefined;
  })();

  function savePassword(): void {
    setPasswordSubmitAttempted(true);
    setPasswordDirty({
      current_password: true,
      password: true,
      password_confirmation: true,
    });
    if (passwordForm.data.current_password.length === 0) {
      document.getElementById('security-current-password')?.focus();
      return;
    }
    if (passwordForm.data.password.length === 0) {
      document.getElementById('security-password')?.focus();
      return;
    }
    if (
      passwordForm.data.password_confirmation.length === 0 ||
      passwordForm.data.password_confirmation !== passwordForm.data.password
    ) {
      document.getElementById('security-password-confirmation')?.focus();
      return;
    }
    passwordForm.put('/user/password', {
      preserveScroll: true,
      onSuccess: () => {
        passwordForm.reset();
        setPasswordDirty({
          current_password: false,
          password: false,
          password_confirmation: false,
        });
        setPasswordSubmitAttempted(false);
      },
      onError: () => {
        shouldFocusPasswordErrors.current = true;
      },
    });
  }

  function openDisableTotpDialog(): void {
    setDisableTotpError(null);
    setDisableTotpOpen(true);
  }

  async function beginTotpSetup(): Promise<void> {
    setTotpError(null);
    setTotpConfirmError(null);
    setActionStatus(null);
    setTotpBusy(true);
    try {
      const response = await fetch('/user/two-factor-authentication', {
        method: 'POST',
        credentials: 'same-origin',
        headers: csrfHeaders(),
        body: JSON.stringify({}),
      });
      const payload: unknown = await response.json().catch(() => null);
      if (!response.ok || typeof payload !== 'object' || payload === null) {
        setTotpError(extractErrorMessage(payload, t('settings.security.errors.startTotp')));
        return;
      }
      const record = payload as Record<string, unknown>;
      const setup: TotpSetupPayload = {
        secret: typeof record.secret === 'string' ? record.secret : '',
        otpauthUrl: typeof record.otpauthUrl === 'string' ? record.otpauthUrl : '',
        qrCodeSvg: typeof record.qrCodeSvg === 'string' ? record.qrCodeSvg : '',
        recoveryCodes: Array.isArray(record.recoveryCodes)
          ? record.recoveryCodes.filter((code): code is string => typeof code === 'string')
          : [],
      };
      setTotpSetup(setup);
      setFreshRecoveryCodes(setup.recoveryCodes);
      router.reload();
    } catch (error) {
      setTotpError(
        error instanceof Error ? error.message : t('settings.security.errors.startTotp'),
      );
    } finally {
      setTotpBusy(false);
    }
  }

  async function confirmTotp(): Promise<void> {
    setTotpConfirmError(null);
    setTotpError(null);
    setActionStatus(null);
    if (totpConfirmCode.trim() === '') {
      setTotpConfirmError(t('settings.security.errors.totpCodeRequired'));
      document.getElementById('totp-confirm-code')?.focus();
      return;
    }
    setTotpBusy(true);
    try {
      const response = await fetch('/user/confirmed-two-factor-authentication', {
        method: 'POST',
        credentials: 'same-origin',
        headers: csrfHeaders(),
        body: JSON.stringify({ code: totpConfirmCode }),
      });
      const payload: unknown = await response.json().catch(() => null);
      if (!response.ok) {
        setTotpConfirmError(
          extractErrorMessage(payload, t('settings.security.errors.invalidCode')),
        );
        document.getElementById('totp-confirm-code')?.focus();
        return;
      }
      setTotpConfirmCode('');
      setTotpSetup(null);
      setActionStatus(t('settings.security.status.totpEnabled'));
      router.reload();
    } catch (error) {
      setTotpError(
        error instanceof Error ? error.message : t('settings.security.errors.confirmTotp'),
      );
    } finally {
      setTotpBusy(false);
    }
  }

  async function disableTotp(): Promise<void> {
    setDisableTotpError(null);
    setTotpError(null);
    setActionStatus(null);
    setTotpBusy(true);
    try {
      const response = await fetch('/user/two-factor-authentication', {
        method: 'DELETE',
        credentials: 'same-origin',
        headers: csrfHeaders(),
      });
      const payload: unknown = await response.json().catch(() => null);
      if (!response.ok) {
        setDisableTotpError(
          extractErrorMessage(payload, t('settings.security.errors.disableTotp')),
        );
        return;
      }
      setTotpSetup(null);
      setFreshRecoveryCodes([]);
      setDisableTotpOpen(false);
      setActionStatus(t('settings.security.status.totpDisabled'));
      router.reload();
    } catch (error) {
      setDisableTotpError(
        error instanceof Error ? error.message : t('settings.security.errors.disableTotp'),
      );
    } finally {
      setTotpBusy(false);
    }
  }

  async function regenerateRecoveryCodes(): Promise<void> {
    setTotpError(null);
    setActionStatus(null);
    setTotpBusy(true);
    try {
      const response = await fetch('/user/two-factor-recovery-codes', {
        method: 'POST',
        credentials: 'same-origin',
        headers: csrfHeaders(),
        body: JSON.stringify({}),
      });
      const payload: unknown = await response.json().catch(() => null);
      if (!response.ok || typeof payload !== 'object' || payload === null) {
        setTotpError(
          extractErrorMessage(payload, t('settings.security.errors.regenerateRecoveryCodes')),
        );
        return;
      }
      const record = payload as Record<string, unknown>;
      setFreshRecoveryCodes(
        Array.isArray(record.recoveryCodes)
          ? record.recoveryCodes.filter((code): code is string => typeof code === 'string')
          : [],
      );
      setActionStatus(t('settings.security.status.recoveryCodesRegenerated'));
      router.reload();
    } catch (error) {
      setTotpError(
        error instanceof Error
          ? error.message
          : t('settings.security.errors.regenerateRecoveryCodes'),
      );
    } finally {
      setTotpBusy(false);
    }
  }

  async function registerPasskey(): Promise<void> {
    setPasskeyError(null);
    setActionStatus(null);
    const trimmedName = passkeyName.trim();
    if (trimmedName === '') {
      setPasskeyError(t('settings.security.errors.passkeyNameRequired'));
      document.getElementById('passkey-name')?.focus();
      return;
    }
    if (!isWebAuthnSupported()) {
      setPasskeyError(t('settings.security.errors.passkeysUnsupported'));
      return;
    }

    setPasskeyBusy(true);
    try {
      const optionsResponse = await fetch('/user/passkeys/options', {
        method: 'POST',
        credentials: 'same-origin',
        headers: csrfHeaders(),
        body: JSON.stringify({}),
      });
      const optionsPayload: unknown = await optionsResponse.json().catch(() => null);
      if (!optionsResponse.ok) {
        setPasskeyError(
          extractErrorMessage(optionsPayload, t('settings.security.errors.startPasskey')),
        );
        return;
      }

      const credential = await navigator.credentials.create({
        publicKey: toCreationOptions(optionsPayload),
      });
      if (!(credential instanceof PublicKeyCredential)) {
        setPasskeyError(t('settings.security.errors.passkeyCanceled'));
        return;
      }

      const storeResponse = await fetch('/user/passkeys', {
        method: 'POST',
        credentials: 'same-origin',
        headers: csrfHeaders(),
        body: JSON.stringify({
          name: trimmedName,
          credential: serializeRegistrationCredential(credential),
        }),
      });
      const storePayload: unknown = await storeResponse.json().catch(() => null);
      if (!storeResponse.ok) {
        setPasskeyError(
          extractErrorMessage(storePayload, t('settings.security.errors.registerPasskey')),
        );
        return;
      }

      setPasskeyName('');
      setActionStatus(t('settings.security.status.passkeyRegistered'));
      router.reload();
    } catch (error) {
      setPasskeyError(
        error instanceof Error ? error.message : t('settings.security.errors.passkeyFailed'),
      );
    } finally {
      setPasskeyBusy(false);
    }
  }

  function openRemovePasskey(passkey: PasskeyDto): void {
    setPasskeyToRemove(passkey);
    setRemovePasskeyOpen(true);
  }

  function closeRemovePasskey(): void {
    setRemovePasskeyOpen(false);
    setPasskeyToRemove(null);
  }

  async function confirmRemovePasskey(): Promise<void> {
    const passkey = passkeyToRemove;
    if (!passkey) {
      return;
    }
    setPasskeyError(null);
    setRemovePasskeyBusy(true);
    try {
      const response = await fetch(`/user/passkeys/${encodeURIComponent(passkey.id)}`, {
        method: 'DELETE',
        credentials: 'same-origin',
        headers: csrfHeaders(),
      });
      if (!response.ok) {
        const payload: unknown = await response.json().catch(() => null);
        setPasskeyError(
          extractErrorMessage(payload, t('settings.security.errors.removePasskey')),
        );
        return;
      }
      closeRemovePasskey();
      setActionStatus(t('settings.security.status.passkeyRemoved'));
      router.reload();
    } catch (error) {
      setPasskeyError(
        error instanceof Error ? error.message : t('settings.security.errors.removePasskey'),
      );
    } finally {
      setRemovePasskeyBusy(false);
    }
  }

  async function revokeSession(sessionId: string): Promise<void> {
    setSessionError(null);
    setRevokingSessionId(sessionId);
    try {
      const response = await fetch(`/user/sessions/${encodeURIComponent(sessionId)}`, {
        method: 'DELETE',
        credentials: 'same-origin',
        headers: csrfHeaders(),
      });
      if (!response.ok) {
        const payload: unknown = await response.json().catch(() => null);
        setSessionError(
          extractErrorMessage(payload, t('settings.security.errors.revokeSession')),
        );
        return;
      }
      setActionStatus(t('settings.security.status.sessionRevoked'));
      router.reload();
    } catch (error) {
      setSessionError(
        error instanceof Error ? error.message : t('settings.security.errors.revokeSession'),
      );
    } finally {
      setRevokingSessionId(null);
    }
  }

  async function revokeOtherSessions(): Promise<void> {
    setSessionError(null);
    setRevokingOthers(true);
    try {
      const response = await fetch('/user/sessions', {
        method: 'DELETE',
        credentials: 'same-origin',
        headers: csrfHeaders(),
      });
      if (!response.ok) {
        const payload: unknown = await response.json().catch(() => null);
        setSessionError(
          extractErrorMessage(payload, t('settings.security.errors.revokeOtherSessions')),
        );
        return;
      }
      setActionStatus(t('settings.security.status.otherSessionsRevoked'));
      router.reload();
    } catch (error) {
      setSessionError(
        error instanceof Error
          ? error.message
          : t('settings.security.errors.revokeOtherSessions'),
      );
    } finally {
      setRevokingOthers(false);
    }
  }

  async function unlinkSocialProvider(providerId: string): Promise<void> {
    setSocialError(null);
    setUnlinkingProviderId(providerId);
    try {
      const response = await fetch(`/user/social/${encodeURIComponent(providerId)}`, {
        method: 'DELETE',
        credentials: 'same-origin',
        headers: csrfHeaders(),
      });
      if (!response.ok) {
        const payload: unknown = await response.json().catch(() => null);
        setSocialError(
          extractErrorMessage(payload, t('settings.security.errors.unlinkProvider')),
        );
        return;
      }
      setActionStatus(t('settings.security.status.socialDisconnected'));
      router.reload();
    } catch (error) {
      setSocialError(
        error instanceof Error ? error.message : t('settings.security.errors.unlinkProvider'),
      );
    } finally {
      setUnlinkingProviderId(null);
    }
  }

  const totpBadgeVariant = totpActive
    ? 'success'
    : totpNeedsConfirmation
      ? 'warning'
      : 'secondary';

  return (
    <SettingsLayout>
      <Head title={t('settings.security.title')} />
      <div className="grid gap-6">
        <header className="flex flex-wrap items-start justify-between gap-3">
          <div className="grid gap-1">
            <h1 className="text-2xl font-semibold tracking-tight text-foreground">
              {t('settings.security.title')}
            </h1>
            <p className="text-sm text-muted-foreground">
              {t('settings.security.description')}
            </p>
          </div>
          <Badge variant={props.emailVerified ? 'success' : 'warning'}>
            {props.emailVerified ? (
              <CircleCheck className="size-3" aria-hidden="true" />
            ) : (
              <TriangleAlert className="size-3" aria-hidden="true" />
            )}
            {props.emailVerified
              ? t('settings.profile.emailVerified')
              : t('user.emailUnverified')}
          </Badge>
        </header>

        {bannerStatus ? (
          <Alert variant="success" role="status" aria-live="polite">
            <CircleCheck className="mt-0.5 size-5 shrink-0 text-success" aria-hidden="true" />
            <div className="grid gap-1">
              <AlertTitle>{t('flash.success')}</AlertTitle>
              <AlertDescription className="text-foreground/90">{bannerStatus}</AlertDescription>
            </div>
          </Alert>
        ) : null}

        <Card>
          <CardHeader>
            <CardTitle as="h2" className="text-lg">
              {t('settings.security.password.title')}
            </CardTitle>
            <CardDescription>{t('settings.security.password.description')}</CardDescription>
          </CardHeader>
          <CardContent>
            <form
              className="grid gap-4"
              noValidate
              onSubmit={(event) => {
                event.preventDefault();
                savePassword();
              }}
            >
              {passwordSubmitAttempted && hasPasswordClientErrors ? (
                <Alert variant="destructive" role="alert">
                  <CircleAlert
                    className="mt-0.5 size-5 shrink-0 text-destructive"
                    aria-hidden="true"
                  />
                  <AlertDescription className="text-foreground/90">
                    {t('validation.fixErrors')}
                  </AlertDescription>
                </Alert>
              ) : null}

              <div className="grid gap-2">
                <Label htmlFor="security-current-password">
                  {t('settings.security.password.current')}
                </Label>
                <PasswordInput
                  id="security-current-password"
                  autoComplete="current-password"
                  name="current_password"
                  required
                  value={passwordForm.data.current_password}
                  onBlur={() => {
                    setPasswordDirty((current) => ({ ...current, current_password: true }));
                  }}
                  onChange={(event) => {
                    passwordForm.setData('current_password', event.target.value);
                    if (passwordForm.errors.current_password) {
                      passwordForm.clearErrors('current_password');
                    }
                  }}
                  aria-invalid={
                    passwordForm.errors.current_password || currentPasswordError
                      ? 'true'
                      : undefined
                  }
                  aria-describedby={currentPasswordDescribedBy}
                />
                {passwordForm.errors.current_password ? (
                  <p
                    id="security-current-password-server-error"
                    role="alert"
                    className="flex items-center gap-1.5 text-sm font-medium text-destructive"
                  >
                    <CircleAlert className="size-4 shrink-0" aria-hidden="true" />
                    <span>{passwordForm.errors.current_password}</span>
                  </p>
                ) : currentPasswordError ? (
                  <p
                    id="security-current-password-error"
                    role="alert"
                    className="flex items-center gap-1.5 text-sm font-medium text-destructive"
                  >
                    <CircleAlert className="size-4 shrink-0" aria-hidden="true" />
                    <span>{currentPasswordError}</span>
                  </p>
                ) : null}
              </div>

              <div className="grid gap-2">
                <Label htmlFor="security-password">{t('auth.newPassword')}</Label>
                <PasswordInput
                  id="security-password"
                  autoComplete="new-password"
                  name="password"
                  required
                  value={passwordForm.data.password}
                  onBlur={() => {
                    setPasswordDirty((current) => ({ ...current, password: true }));
                  }}
                  onChange={(event) => {
                    passwordForm.setData('password', event.target.value);
                    if (passwordForm.errors.password) {
                      passwordForm.clearErrors('password');
                    }
                  }}
                  aria-invalid={
                    passwordForm.errors.password || newPasswordError ? 'true' : undefined
                  }
                  aria-describedby={newPasswordDescribedBy}
                />
                {passwordForm.errors.password ? (
                  <p
                    id="security-password-server-error"
                    role="alert"
                    className="flex items-center gap-1.5 text-sm font-medium text-destructive"
                  >
                    <CircleAlert className="size-4 shrink-0" aria-hidden="true" />
                    <span>{passwordForm.errors.password}</span>
                  </p>
                ) : newPasswordError ? (
                  <p
                    id="security-password-error"
                    role="alert"
                    className="flex items-center gap-1.5 text-sm font-medium text-destructive"
                  >
                    <CircleAlert className="size-4 shrink-0" aria-hidden="true" />
                    <span>{newPasswordError}</span>
                  </p>
                ) : null}
                {showPasswordStrength ? (
                  <div id="security-password-strength" className="grid gap-2 pt-1">
                    <div className="flex items-center justify-between gap-2 text-xs">
                      <span className="text-muted-foreground">
                        {t('validation.passwordStrength.label')}
                      </span>
                      <span aria-live="polite" className={`font-medium ${strengthTextClass}`}>
                        {t(`validation.passwordStrength.${passwordStrength.level}`)}
                      </span>
                    </div>
                    <div className="grid grid-cols-4 gap-1.5" aria-hidden="true">
                      {[1, 2, 3, 4].map((segment) => (
                        <span
                          key={segment}
                          className={`h-1.5 rounded-full transition-colors ${
                            segment <= passwordStrength.score ? strengthSegmentClass : 'bg-muted'
                          }`}
                        />
                      ))}
                    </div>
                    <ul className="grid gap-1 text-xs sm:grid-cols-2">
                      {passwordRuleItems.map((rule) => (
                        <li
                          key={rule.key}
                          className={`flex items-center gap-1.5 ${
                            rule.met ? 'text-foreground' : 'text-muted-foreground'
                          }`}
                        >
                          {rule.met ? (
                            <Check className="size-3.5 shrink-0 text-success" aria-hidden="true" />
                          ) : (
                            <Circle
                              className="size-3.5 shrink-0 text-muted-foreground"
                              aria-hidden="true"
                            />
                          )}
                          <span>{rule.label}</span>
                        </li>
                      ))}
                    </ul>
                  </div>
                ) : null}
              </div>

              <div className="grid gap-2">
                <Label htmlFor="security-password-confirmation">
                  {t('auth.confirmPassword')}
                </Label>
                <PasswordInput
                  id="security-password-confirmation"
                  autoComplete="new-password"
                  name="password_confirmation"
                  required
                  value={passwordForm.data.password_confirmation}
                  onBlur={() => {
                    setPasswordDirty((current) => ({ ...current, password_confirmation: true }));
                  }}
                  onChange={(event) => {
                    passwordForm.setData('password_confirmation', event.target.value);
                    if (passwordForm.errors.password_confirmation) {
                      passwordForm.clearErrors('password_confirmation');
                    }
                  }}
                  aria-invalid={
                    passwordForm.errors.password_confirmation ||
                    confirmMatchState === 'mismatch' ||
                    confirmPasswordError
                      ? 'true'
                      : undefined
                  }
                  aria-describedby={confirmPasswordDescribedBy}
                />
                {passwordForm.errors.password_confirmation ? (
                  <p
                    id="security-password-confirmation-server-error"
                    role="alert"
                    className="flex items-center gap-1.5 text-sm font-medium text-destructive"
                  >
                    <CircleAlert className="size-4 shrink-0" aria-hidden="true" />
                    <span>{passwordForm.errors.password_confirmation}</span>
                  </p>
                ) : confirmMatchState !== 'idle' ? (
                  <p
                    id="security-password-confirmation-match"
                    aria-live="polite"
                    className={`flex items-center gap-1.5 text-sm font-medium ${
                      confirmMatchState === 'match' ? 'text-success' : 'text-destructive'
                    }`}
                  >
                    {confirmMatchState === 'match' ? (
                      <CircleCheck className="size-4 shrink-0" aria-hidden="true" />
                    ) : (
                      <CircleAlert className="size-4 shrink-0" aria-hidden="true" />
                    )}
                    <span>
                      {confirmMatchState === 'match'
                        ? t('validation.passwordMatch')
                        : t('validation.passwordMismatch')}
                    </span>
                  </p>
                ) : confirmPasswordError ? (
                  <p
                    id="security-password-confirmation-error"
                    role="alert"
                    className="flex items-center gap-1.5 text-sm font-medium text-destructive"
                  >
                    <CircleAlert className="size-4 shrink-0" aria-hidden="true" />
                    <span>{confirmPasswordError}</span>
                  </p>
                ) : null}
              </div>

              <div className="flex justify-end">
                <Button type="submit" disabled={passwordForm.processing}>
                  {passwordForm.processing ? (
                    <Loader2 className="size-4 animate-spin" aria-hidden="true" />
                  ) : (
                    <Lock className="size-4" aria-hidden="true" />
                  )}
                  {t('settings.security.password.submit')}
                </Button>
              </div>
            </form>
          </CardContent>
        </Card>

        <Card>
          <CardHeader>
            <div className="flex flex-wrap items-start justify-between gap-3">
              <div className="grid gap-1.5">
                <CardTitle as="h2" className="text-lg">
                  {t('settings.security.totp.title')}
                </CardTitle>
                <CardDescription>{t('settings.security.totp.description')}</CardDescription>
              </div>
              <Badge variant={totpBadgeVariant}>
                {totpActive ? (
                  <CircleCheck className="size-3" aria-hidden="true" />
                ) : totpNeedsConfirmation ? (
                  <TriangleAlert className="size-3" aria-hidden="true" />
                ) : (
                  <ShieldOff className="size-3" aria-hidden="true" />
                )}
                {totpStatusLabel}
              </Badge>
            </div>
          </CardHeader>
          <CardContent className="grid gap-5">
            {totpError ? (
              <Alert variant="destructive" role="alert">
                <CircleAlert className="mt-0.5 size-5 shrink-0 text-destructive" aria-hidden="true" />
                <AlertDescription className="text-foreground/90">{totpError}</AlertDescription>
              </Alert>
            ) : null}

            {freshRecoveryCodes.length > 0 ? (
              <Alert variant="warning" role="status">
                <TriangleAlert className="mt-0.5 size-5 shrink-0 text-warning" aria-hidden="true" />
                <div className="grid gap-2">
                  <div className="grid gap-1">
                    <AlertTitle>{t('settings.security.recoveryCodes.title')}</AlertTitle>
                    <AlertDescription className="text-foreground/90">
                      {t('settings.security.recoveryCodes.description')}
                    </AlertDescription>
                  </div>
                  <ul className="grid gap-2 sm:grid-cols-2">
                    {freshRecoveryCodes.map((code) => (
                      <li key={code}>
                        <code className="block rounded-md border border-border bg-background px-3 py-2 font-mono text-sm tabular-nums text-foreground">
                          {code}
                        </code>
                      </li>
                    ))}
                  </ul>
                </div>
              </Alert>
            ) : null}

            {!totpActive ? (
              <>
                {totpSetup ? (
                  <div className="grid gap-4 rounded-lg border border-border bg-muted/30 p-4 sm:grid-cols-[auto_minmax(0,1fr)]">
                    {totpQrDataUrl ? (
                      <img
                        src={totpQrDataUrl}
                        alt={t('settings.security.totp.qrAlt')}
                        className="size-40 rounded-md border border-border bg-white p-2"
                      />
                    ) : null}
                    <div className="grid gap-2 text-sm">
                      <p className="font-medium text-foreground">
                        {t('settings.security.totp.scan')}
                      </p>
                      <code className="w-fit break-all rounded-md border border-border bg-background px-2 py-1 font-mono text-xs text-foreground">
                        {totpSetup.secret}
                      </code>
                    </div>
                  </div>
                ) : (
                  <p className="text-sm text-muted-foreground">
                    {t('settings.security.totp.startHint')}
                  </p>
                )}

                <div className="flex flex-wrap items-center gap-2">
                  <Button
                    variant="outline"
                    type="button"
                    disabled={totpBusy}
                    onClick={() => {
                      void beginTotpSetup();
                    }}
                  >
                    {totpBusy ? (
                      <Loader2 className="size-4 animate-spin" aria-hidden="true" />
                    ) : (
                      <ShieldCheck className="size-4" aria-hidden="true" />
                    )}
                    {totpNeedsConfirmation
                      ? t('settings.security.totp.restart')
                      : t('settings.security.totp.start')}
                  </Button>
                  {totpNeedsConfirmation ? (
                    <Button
                      variant="ghost"
                      type="button"
                      disabled={totpBusy}
                      onClick={openDisableTotpDialog}
                    >
                      {t('settings.security.totp.cancelSetup')}
                    </Button>
                  ) : null}
                </div>

                {totpSetup ? (
                  <form
                    className="grid gap-4 border-t border-border pt-5"
                    noValidate
                    onSubmit={(event) => {
                      event.preventDefault();
                      void confirmTotp();
                    }}
                  >
                    <div className="grid gap-2 sm:max-w-xs">
                      <Label htmlFor="totp-confirm-code">
                        {t('settings.security.totp.codeLabel')}
                      </Label>
                      <Input
                        id="totp-confirm-code"
                        type="text"
                        inputMode="numeric"
                        autoComplete="one-time-code"
                        pattern="[0-9]{6}"
                        maxLength={6}
                        name="code"
                        required
                        className="tabular-nums"
                        value={totpConfirmCode}
                        onChange={(event) => {
                          setTotpConfirmCode(event.target.value);
                          setTotpConfirmError(null);
                        }}
                        aria-invalid={totpConfirmError ? 'true' : undefined}
                        aria-describedby={
                          totpConfirmError ? 'totp-confirm-code-error' : undefined
                        }
                      />
                      {totpConfirmError ? (
                        <p
                          id="totp-confirm-code-error"
                          role="alert"
                          className="text-sm font-medium text-destructive"
                        >
                          {totpConfirmError}
                        </p>
                      ) : null}
                    </div>
                    <div>
                      <Button type="submit" disabled={totpBusy}>
                        {totpBusy ? (
                          <Loader2 className="size-4 animate-spin" aria-hidden="true" />
                        ) : null}
                        {t('settings.security.totp.confirm')}
                      </Button>
                    </div>
                  </form>
                ) : null}
              </>
            ) : (
              <>
                <p className="text-sm text-muted-foreground">
                  {t('settings.security.recoveryCodes.remaining')}{' '}
                  <span className="font-medium tabular-nums text-foreground">
                    {props.recoveryCodesRemaining}
                  </span>
                </p>
                <div className="flex flex-wrap items-center gap-2">
                  <Button
                    variant="outline"
                    type="button"
                    disabled={totpBusy}
                    onClick={() => {
                      void regenerateRecoveryCodes();
                    }}
                  >
                    {totpBusy ? (
                      <Loader2 className="size-4 animate-spin" aria-hidden="true" />
                    ) : (
                      <RefreshCw className="size-4" aria-hidden="true" />
                    )}
                    {t('settings.security.recoveryCodes.regenerate')}
                  </Button>
                  <Button
                    variant="destructive"
                    type="button"
                    onClick={openDisableTotpDialog}
                  >
                    <ShieldOff className="size-4" aria-hidden="true" />
                    {t('settings.security.totp.disable')}
                  </Button>
                </div>
              </>
            )}
          </CardContent>
        </Card>

        <Card>
          <CardHeader>
            <CardTitle as="h2" className="text-lg">
              {t('settings.security.passkeys.title')}
            </CardTitle>
            <CardDescription>{t('settings.security.passkeys.description')}</CardDescription>
          </CardHeader>
          <CardContent className="grid gap-5">
            {passkeyError ? (
              <Alert id="passkey-error" variant="destructive" role="alert">
                <CircleAlert className="mt-0.5 size-5 shrink-0 text-destructive" aria-hidden="true" />
                <AlertDescription className="text-foreground/90">{passkeyError}</AlertDescription>
              </Alert>
            ) : null}

            {props.passkeys.length === 0 ? (
              <div className="rounded-lg border border-dashed border-border p-4 text-sm text-muted-foreground">
                {t('settings.security.passkeys.empty')}
              </div>
            ) : (
              <ul className="grid gap-3">
                {props.passkeys.map((passkey) => (
                  <li
                    key={passkey.id}
                    className="flex flex-wrap items-start justify-between gap-3 rounded-lg border border-border p-4"
                  >
                    <div className="grid min-w-0 gap-1">
                      <div className="flex flex-wrap items-center gap-2">
                        <KeyRound className="size-4 shrink-0 text-primary" aria-hidden="true" />
                        <p className="break-words font-medium text-foreground">{passkey.name}</p>
                      </div>
                      <p className="text-sm text-muted-foreground">
                        {t('settings.security.passkeys.added')}{' '}
                        <span className="tabular-nums">{formattedDate(passkey.createdAt)}</span>
                        {passkey.lastUsedAt ? (
                          <>
                            {' · '}
                            {t('settings.security.passkeys.lastUsed')}{' '}
                            <span className="tabular-nums">
                              {formattedDate(passkey.lastUsedAt)}
                            </span>
                          </>
                        ) : null}
                      </p>
                    </div>
                    <Button variant="outline" type="button" onClick={() => openRemovePasskey(passkey)}>
                      <Trash2 className="size-4" aria-hidden="true" />
                      {t('common.remove')}
                    </Button>
                  </li>
                ))}
              </ul>
            )}

            <form
              className="grid gap-4 border-t border-border pt-5"
              noValidate
              onSubmit={(event) => {
                event.preventDefault();
                void registerPasskey();
              }}
            >
              <div className="grid gap-2 sm:max-w-sm">
                <Label htmlFor="passkey-name">{t('settings.security.passkeys.nameLabel')}</Label>
                <Input
                  id="passkey-name"
                  type="text"
                  autoComplete="off"
                  name="name"
                  placeholder={t('settings.security.passkeys.namePlaceholder')}
                  value={passkeyName}
                  onChange={(event) => {
                    setPasskeyName(event.target.value);
                  }}
                  aria-invalid={passkeyError ? 'true' : undefined}
                  aria-describedby={passkeyError ? 'passkey-error' : undefined}
                  required
                />
              </div>
              <div>
                <Button type="submit" disabled={passkeyBusy}>
                  {passkeyBusy ? (
                    <Loader2 className="size-4 animate-spin" aria-hidden="true" />
                  ) : (
                    <KeyRound className="size-4" aria-hidden="true" />
                  )}
                  {t('settings.security.passkeys.register')}
                </Button>
              </div>
            </form>
          </CardContent>
        </Card>

        {props.socialProviders.length > 0 ? (
          <Card>
            <CardHeader>
              <CardTitle as="h2" className="text-lg">
                {t('settings.security.social.title')}
              </CardTitle>
              <CardDescription>{t('settings.security.social.description')}</CardDescription>
            </CardHeader>
            <CardContent className="grid gap-3">
              {socialError ? (
                <Alert variant="destructive" role="alert">
                  <CircleAlert className="mt-0.5 size-5 shrink-0 text-destructive" aria-hidden="true" />
                  <AlertDescription className="text-foreground/90">{socialError}</AlertDescription>
                </Alert>
              ) : null}

              <ul className="grid gap-3">
                {props.socialProviders.map((provider) => (
                  <li
                    key={provider.id}
                    className="flex flex-wrap items-center justify-between gap-3 rounded-lg border border-border p-4"
                  >
                    <div className="flex flex-wrap items-center gap-2">
                      <SocialProviderIcon providerId={provider.id} />
                      <span className="font-medium text-foreground">
                        {canonicalProviderLabel(provider.id, provider.label)}
                      </span>
                      {isSocialLinked(provider.id) ? (
                        <Badge variant="success">
                          <CircleCheck className="size-3" aria-hidden="true" />
                          {t('settings.security.social.connected')}
                        </Badge>
                      ) : (
                        <Badge variant="outline">{t('settings.security.social.notConnected')}</Badge>
                      )}
                    </div>
                    {isSocialLinked(provider.id) ? (
                      <Button
                        variant="outline"
                        type="button"
                        disabled={unlinkingProviderId === provider.id}
                        onClick={() => {
                          void unlinkSocialProvider(provider.id);
                        }}
                      >
                        {unlinkingProviderId === provider.id ? (
                          <Loader2 className="size-4 animate-spin" aria-hidden="true" />
                        ) : (
                          <Unlink className="size-4" aria-hidden="true" />
                        )}
                        {t('settings.security.social.disconnect')}
                      </Button>
                    ) : (
                      <a
                        href={socialRedirectHref(provider.id)}
                        className="inline-flex min-h-10 items-center justify-center gap-2 rounded-md border border-input bg-background px-4 py-2 text-sm font-medium text-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
                      >
                        <Link2 className="size-4" aria-hidden="true" />
                        {t('settings.security.social.connect')}
                      </a>
                    )}
                  </li>
                ))}
              </ul>
            </CardContent>
          </Card>
        ) : null}

        <Card>
          <CardHeader>
            <div className="flex flex-wrap items-start justify-between gap-3">
              <div className="grid gap-1.5">
                <CardTitle as="h2" className="text-lg">
                  {t('settings.security.sessions.title')}
                </CardTitle>
                <CardDescription>{t('settings.security.sessions.description')}</CardDescription>
              </div>
              {props.sessions.length > 1 ? (
                <Button
                  variant="outline"
                  type="button"
                  disabled={revokingOthers}
                  onClick={() => {
                    void revokeOtherSessions();
                  }}
                >
                  {revokingOthers ? (
                    <Loader2 className="size-4 animate-spin" aria-hidden="true" />
                  ) : (
                    <LogOut className="size-4" aria-hidden="true" />
                  )}
                  {t('settings.security.sessions.revokeOthers')}
                </Button>
              ) : null}
            </div>
          </CardHeader>
          <CardContent className="grid gap-3">
            {sessionError ? (
              <Alert variant="destructive" role="alert">
                <CircleAlert className="mt-0.5 size-5 shrink-0 text-destructive" aria-hidden="true" />
                <AlertDescription className="text-foreground/90">{sessionError}</AlertDescription>
              </Alert>
            ) : null}

            <Table
              caption={t('settings.security.sessions.title')}
              tableClassName="min-w-[40rem]"
            >
              <thead>
                <tr>
                  <th scope="col">{t('settings.security.sessions.ipAddress')}</th>
                  <th scope="col">{t('settings.security.sessions.device')}</th>
                  <th scope="col">{t('settings.security.sessions.lastActive')}</th>
                  <th scope="col">
                    <span className="sr-only">{t('common.actions')}</span>
                  </th>
                </tr>
              </thead>
              <tbody>
                {props.sessions.map((session) => (
                  <tr key={session.id}>
                    <td className="whitespace-nowrap tabular-nums">
                      {session.ipAddress ?? '—'}
                    </td>
                    <td className="max-w-[16rem] break-words">
                      <div className="grid gap-1">
                        <span>
                          {session.userAgent ??
                            t('settings.security.sessions.unknownDevice')}
                        </span>
                        {session.isCurrent ? (
                          <Badge variant="success" className="w-fit">
                            <CircleCheck className="size-3" aria-hidden="true" />
                            {t('settings.security.sessions.current')}
                          </Badge>
                        ) : null}
                      </div>
                    </td>
                    <td className="whitespace-nowrap tabular-nums">
                      {formattedDate(session.lastActivity)}
                    </td>
                    <td className="text-end">
                      {!session.isCurrent ? (
                        <Button
                          variant="outline"
                          type="button"
                          disabled={revokingSessionId === session.id}
                          onClick={() => {
                            void revokeSession(session.id);
                          }}
                        >
                          {revokingSessionId === session.id ? (
                            <Loader2 className="size-4 animate-spin" aria-hidden="true" />
                          ) : (
                            <Trash2 className="size-4" aria-hidden="true" />
                          )}
                          {t('settings.security.sessions.revoke')}
                        </Button>
                      ) : (
                        <span className="text-xs text-muted-foreground">
                          {t('settings.security.sessions.thisDevice')}
                        </span>
                      )}
                    </td>
                  </tr>
                ))}
              </tbody>
            </Table>
          </CardContent>
        </Card>

        <Dialog
          open={disableTotpOpen}
          onOpenChange={setDisableTotpOpen}
          title={t('settings.security.totp.disableDialogTitle')}
          description={t('settings.security.totp.disableDialogDescription')}
          closeLabel={t('app.close')}
          footer={
            <>
              <Button
                variant="outline"
                type="button"
                onClick={() => {
                  setDisableTotpOpen(false);
                }}
              >
                {t('common.cancel')}
              </Button>
              <Button
                variant="destructive"
                type="button"
                disabled={totpBusy}
                onClick={() => {
                  void disableTotp();
                }}
              >
                {totpBusy ? (
                  <Loader2 className="size-4 animate-spin" aria-hidden="true" />
                ) : null}
                {t('settings.security.totp.disableConfirm')}
              </Button>
            </>
          }
        >
          <div className="grid gap-3">
            <p className="text-sm text-muted-foreground">
              {t('settings.security.totp.disableDialogBody')}
            </p>
            {disableTotpError ? (
              <Alert
                id="disable-totp-error"
                tabIndex={-1}
                variant="destructive"
                role="alert"
                className="focus-visible:outline-none"
              >
                <CircleAlert className="mt-0.5 size-5 shrink-0 text-destructive" aria-hidden="true" />
                <AlertDescription className="text-foreground/90">
                  {disableTotpError}
                </AlertDescription>
              </Alert>
            ) : null}
          </div>
        </Dialog>

        <Dialog
          open={removePasskeyOpen}
          onOpenChange={setRemovePasskeyOpen}
          title={t('settings.security.passkeys.removeDialogTitle')}
          description={removePasskeyDescription}
          closeLabel={t('app.close')}
          footer={
            <>
              <Button variant="outline" type="button" onClick={closeRemovePasskey}>
                {t('common.cancel')}
              </Button>
              <Button
                variant="destructive"
                type="button"
                disabled={removePasskeyBusy}
                onClick={() => {
                  void confirmRemovePasskey();
                }}
              >
                {removePasskeyBusy ? (
                  <Loader2 className="size-4 animate-spin" aria-hidden="true" />
                ) : (
                  <Trash2 className="size-4" aria-hidden="true" />
                )}
                {t('settings.security.passkeys.removeDialogConfirm')}
              </Button>
            </>
          }
        >
          <p className="text-sm text-muted-foreground">
            {t('settings.security.passkeys.removeDialogBody')}
          </p>
        </Dialog>
      </div>
    </SettingsLayout>
  );
}
