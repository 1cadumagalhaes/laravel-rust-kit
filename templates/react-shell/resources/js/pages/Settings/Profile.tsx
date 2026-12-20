import { useEffect, useRef } from 'react';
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
    if (form.errors.email) {
      document.getElementById('profile-email')?.focus();
    }
  }, [form.errors]);

  const emailUnverified = props.user.emailVerifiedAt === null;
  const verifiedLabel = formatDate(props.user.emailVerifiedAt);
  const emailDescribedByIds: string[] = [];
  if (!props.canChangeEmail) {
    emailDescribedByIds.push('profile-email-hint');
  }
  if (form.errors.email) {
    emailDescribedByIds.push('profile-email-error');
  }
  const emailDescribedBy =
    emailDescribedByIds.length > 0 ? emailDescribedByIds.join(' ') : undefined;

  function save(): void {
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
              <div className="grid gap-2">
                <Label htmlFor="profile-name">{t('auth.name')}</Label>
                <Input
                  id="profile-name"
                  type="text"
                  autoComplete="name"
                  name="name"
                  required
                  value={form.data.name}
                  onChange={(event) => {
                    form.setData('name', event.target.value);
                  }}
                  aria-invalid={form.errors.name ? 'true' : undefined}
                  aria-describedby={form.errors.name ? 'profile-name-error' : undefined}
                />
                {form.errors.name ? (
                  <p id="profile-name-error" role="alert" className="text-sm font-medium text-destructive">
                    {form.errors.name}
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
                  onChange={(event) => {
                    form.setData('email', event.target.value);
                  }}
                  aria-invalid={form.errors.email ? 'true' : undefined}
                  aria-describedby={emailDescribedBy}
                />
                {!props.canChangeEmail ? (
                  <p id="profile-email-hint" className="text-sm text-muted-foreground">
                    {t('settings.profile.emailDisabledHint')}
                  </p>
                ) : null}
                {form.errors.email ? (
                  <p id="profile-email-error" role="alert" className="text-sm font-medium text-destructive">
                    {form.errors.email}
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
