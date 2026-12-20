import { useEffect, useRef, useState } from 'react';
import { Head, useForm } from '@inertiajs/react';
import { CircleAlert, CircleCheck, Loader2, Mail, Save, TriangleAlert } from 'lucide-react';
import {
  Alert,
  AlertDescription,
  AlertTitle,
  Badge,
  Button,
  Card,
  CardContent,
  CardHeader,
  CardTitle,
  Input,
  Label,
} from '@/components/ui';
import { useI18n } from '@/hooks/useI18n';
import SettingsLayout from '@/layouts/SettingsLayout';
import { isValidEmail } from '@/lib/validation';
import type { ProfileSettingsPageProps } from '@/types/pages';

interface ProfileFormData {
  name: string;
  email: string;
}

export default function Profile(props: ProfileSettingsPageProps) {
  const { t, formatDate } = useI18n();

  const form = useForm<ProfileFormData>({
    name: props.user.name,
    email: props.user.email,
  });
  const resendForm = useForm({});
  const [dirty, setDirty] = useState({ name: false, email: false });
  const [submitAttempted, setSubmitAttempted] = useState(false);
  const shouldFocusErrors = useRef(false);

  useEffect(() => {
    if (!shouldFocusErrors.current) {
      return;
    }
    shouldFocusErrors.current = false;
    if (form.errors.name) {
      document.getElementById('profile-name')?.focus();
      return;
    }
    if (props.canChangeEmail && form.errors.email) {
      document.getElementById('profile-email')?.focus();
    }
  }, [form.errors, props.canChangeEmail]);

  const emailUnverified = props.user.emailVerifiedAt === null;
  const verifiedLabel = formatDate(props.user.emailVerifiedAt);

  const nameError: string | null =
    (dirty.name || submitAttempted) && form.data.name.trim() === ''
      ? t('validation.nameRequired')
      : null;

  const emailValid =
    props.canChangeEmail && form.data.email.trim() !== '' && isValidEmail(form.data.email);
  const emailError: string | null = (() => {
    if (!props.canChangeEmail) {
      return null;
    }
    if (!dirty.email && !submitAttempted) {
      return null;
    }
    if (form.data.email.trim() === '') {
      return t('validation.emailRequired');
    }
    if (!isValidEmail(form.data.email)) {
      return t('validation.emailInvalid');
    }
    return null;
  })();

  const hasClientErrors = nameError !== null || emailError !== null;

  const nameDescribedBy = (() => {
    if (form.errors.name) {
      return 'profile-name-server-error';
    }
    if (nameError) {
      return 'profile-name-error';
    }
    return undefined;
  })();

  const emailDescribedByIds: string[] = [];
  if (!props.canChangeEmail) {
    emailDescribedByIds.push('profile-email-hint');
  }
  if (form.errors.email) {
    emailDescribedByIds.push('profile-email-server-error');
  } else if (emailError) {
    emailDescribedByIds.push('profile-email-error');
  } else if (props.canChangeEmail && dirty.email && emailValid) {
    emailDescribedByIds.push('profile-email-valid');
  } else if (props.canChangeEmail) {
    emailDescribedByIds.push('profile-email-format-hint');
  }
  const emailDescribedBy =
    emailDescribedByIds.length > 0 ? emailDescribedByIds.join(' ') : undefined;

  function save(): void {
    setSubmitAttempted(true);
    setDirty((current) => ({
      name: true,
      email: props.canChangeEmail ? true : current.email,
    }));
    if (form.data.name.trim() === '') {
      document.getElementById('profile-name')?.focus();
      return;
    }
    if (
      props.canChangeEmail &&
      (form.data.email.trim() === '' || !isValidEmail(form.data.email))
    ) {
      document.getElementById('profile-email')?.focus();
      return;
    }
    form.post('/settings/profile', {
      preserveScroll: true,
      onError: () => {
        shouldFocusErrors.current = true;
      },
    });
  }

  function resendVerification(): void {
    resendForm.post('/email/verification-notification', { preserveScroll: true });
  }

  return (
    <SettingsLayout>
      <Head title={t('settings.profile.title')} />
      <div className="grid gap-6">
        <header className="grid gap-1">
          <h1 className="text-2xl font-semibold tracking-tight text-foreground">
            {t('settings.profile.title')}
          </h1>
          <p className="text-sm text-muted-foreground">{t('settings.profile.description')}</p>
        </header>

        {props.status ? (
          <Alert variant="success" role="status" aria-live="polite">
            <CircleCheck className="mt-0.5 size-5 shrink-0 text-success" aria-hidden="true" />
            <div className="grid gap-1">
              <AlertTitle>{t('flash.success')}</AlertTitle>
              <AlertDescription className="text-foreground/90">{props.status}</AlertDescription>
            </div>
          </Alert>
        ) : null}

        {emailUnverified ? (
          <Alert variant="warning" role="status">
            <TriangleAlert className="mt-0.5 size-5 shrink-0 text-warning" aria-hidden="true" />
            <div className="grid flex-1 gap-3">
              <div className="grid gap-1">
                <AlertTitle>{t('user.emailUnverified')}</AlertTitle>
                <AlertDescription className="text-foreground/90">
                  {t('settings.profile.verifyEmailDescription')}
                </AlertDescription>
              </div>
              <div>
                <Button
                  variant="outline"
                  type="button"
                  disabled={resendForm.processing}
                  onClick={resendVerification}
                >
                  {resendForm.processing ? (
                    <Loader2 className="size-4 animate-spin" aria-hidden="true" />
                  ) : (
                    <Mail className="size-4" aria-hidden="true" />
                  )}
                  {t('auth.resendVerification')}
                </Button>
              </div>
            </div>
          </Alert>
        ) : null}

        <Card>
          <CardHeader>
            <CardTitle as="h2" className="text-lg">
              {t('settings.profile.accountDetails')}
            </CardTitle>
          </CardHeader>
          <CardContent>
            <form
              className="grid gap-4"
              noValidate
              onSubmit={(event) => {
                event.preventDefault();
                save();
              }}
            >
              {submitAttempted && hasClientErrors ? (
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
                <Label htmlFor="profile-name">{t('auth.name')}</Label>
                <Input
                  id="profile-name"
                  type="text"
                  autoComplete="name"
                  name="name"
                  required
                  value={form.data.name}
                  onBlur={() => {
                    setDirty((current) => ({ ...current, name: true }));
                  }}
                  onChange={(event) => {
                    form.setData('name', event.target.value);
                    if (form.errors.name) {
                      form.clearErrors('name');
                    }
                  }}
                  aria-invalid={form.errors.name || nameError ? 'true' : undefined}
                  aria-describedby={nameDescribedBy}
                />
                {form.errors.name ? (
                  <p
                    id="profile-name-server-error"
                    role="alert"
                    className="flex items-center gap-1.5 text-sm font-medium text-destructive"
                  >
                    <CircleAlert className="size-4 shrink-0" aria-hidden="true" />
                    <span>{form.errors.name}</span>
                  </p>
                ) : nameError ? (
                  <p
                    id="profile-name-error"
                    role="alert"
                    className="flex items-center gap-1.5 text-sm font-medium text-destructive"
                  >
                    <CircleAlert className="size-4 shrink-0" aria-hidden="true" />
                    <span>{nameError}</span>
                  </p>
                ) : null}
              </div>

              <div className="grid gap-2">
                <Label htmlFor="profile-email">{t('auth.email')}</Label>
                <Input
                  id="profile-email"
                  type="email"
                  inputMode="email"
                  autoComplete="email"
                  name="email"
                  disabled={!props.canChangeEmail}
                  value={form.data.email}
                  onBlur={() => {
                    setDirty((current) => ({ ...current, email: true }));
                  }}
                  onChange={(event) => {
                    form.setData('email', event.target.value);
                    if (form.errors.email) {
                      form.clearErrors('email');
                    }
                  }}
                  aria-invalid={form.errors.email || emailError ? 'true' : undefined}
                  aria-describedby={emailDescribedBy}
                />
                {!props.canChangeEmail ? (
                  <p id="profile-email-hint" className="text-sm text-muted-foreground">
                    {t('settings.profile.emailDisabledHint')}
                  </p>
                ) : null}
                {form.errors.email ? (
                  <p
                    id="profile-email-server-error"
                    role="alert"
                    className="flex items-center gap-1.5 text-sm font-medium text-destructive"
                  >
                    <CircleAlert className="size-4 shrink-0" aria-hidden="true" />
                    <span>{form.errors.email}</span>
                  </p>
                ) : emailError ? (
                  <p
                    id="profile-email-error"
                    role="alert"
                    className="flex items-center gap-1.5 text-sm font-medium text-destructive"
                  >
                    <CircleAlert className="size-4 shrink-0" aria-hidden="true" />
                    <span>{emailError}</span>
                  </p>
                ) : props.canChangeEmail && dirty.email && emailValid ? (
                  <p
                    id="profile-email-valid"
                    aria-live="polite"
                    className="flex items-center gap-1.5 text-sm font-medium text-success"
                  >
                    <CircleCheck className="size-4 shrink-0" aria-hidden="true" />
                    <span>{t('validation.emailValid')}</span>
                  </p>
                ) : props.canChangeEmail ? (
                  <p id="profile-email-format-hint" className="text-xs text-muted-foreground">
                    {t('validation.emailFormatHint')}
                  </p>
                ) : null}
              </div>

              <div className="flex flex-wrap items-center gap-2 text-sm">
                <Badge variant={emailUnverified ? 'warning' : 'success'}>
                  {emailUnverified ? (
                    <CircleAlert className="size-3" aria-hidden="true" />
                  ) : (
                    <CircleCheck className="size-3" aria-hidden="true" />
                  )}
                  {emailUnverified
                    ? t('user.emailUnverified')
                    : t('settings.profile.emailVerified')}
                </Badge>
                {verifiedLabel ? (
                  <span className="text-muted-foreground tabular-nums">{verifiedLabel}</span>
                ) : null}
              </div>

              <div className="flex justify-end">
                <Button type="submit" disabled={form.processing}>
                  {form.processing ? (
                    <Loader2 className="size-4 animate-spin" aria-hidden="true" />
                  ) : (
                    <Save className="size-4" aria-hidden="true" />
                  )}
                  {t('common.save')}
                </Button>
              </div>
            </form>
          </CardContent>
        </Card>
      </div>
    </SettingsLayout>
  );
}
