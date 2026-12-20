import { useEffect, useState } from 'react';
import { Head, Link, useForm } from '@inertiajs/react';
import {
  ArrowLeft,
  Building2,
  ShieldBan,
  ShieldCheck,
  ShieldOff,
  UserRound,
} from 'lucide-react';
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
} from '@/components/ui';
import AppLayout from '@/layouts/AppLayout';
import { useI18n } from '@/hooks/useI18n';
import { useShell } from '@/hooks/useShell';
import type { AdminUserDetailPageProps } from '@/types/admin';

export default function UserDetail(props: AdminUserDetailPageProps) {
  const { t, formatDate } = useI18n();
  const { hasPermission } = useShell();

  const adminForm = useForm({ isPlatformAdmin: props.user.isPlatformAdmin });
  const [confirmOpen, setConfirmOpen] = useState(false);
  const [pendingValue, setPendingValue] = useState<boolean | null>(null);

  const canManage = hasPermission('admin.users.manage');
  const isPromote = pendingValue === true;
  const cannotPromoteAnonymized =
    props.user.anonymizedAt !== null && !props.user.isPlatformAdmin;
  const canToggle = canManage && !adminForm.processing && !cannotPromoteAnonymized;

  useEffect(() => {
    adminForm.setData('isPlatformAdmin', props.user.isPlatformAdmin);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [props.user.isPlatformAdmin]);

  const confirmTitle = isPromote
    ? t('admin.userDetail.promoteTitle')
    : t('admin.userDetail.demoteTitle');
  const confirmBody = isPromote
    ? t('admin.userDetail.promoteConfirm', { name: props.user.name })
    : t('admin.userDetail.demoteConfirm', { name: props.user.name });

  function askToggle(next: boolean): void {
    if (!canToggle) {
      return;
    }
    setPendingValue(next);
    setConfirmOpen(true);
  }

  function confirmToggle(): void {
    const next = pendingValue;
    if (next === null) {
      return;
    }
    adminForm.transform(() => ({ isPlatformAdmin: next }));
    adminForm.post(`/admin/users/${encodeURIComponent(props.user.id)}/platform-admin`, {
      preserveScroll: true,
      onSuccess: () => {
        setConfirmOpen(false);
        setPendingValue(null);
      },
      onError: () => {
        adminForm.setData('isPlatformAdmin', props.user.isPlatformAdmin);
      },
    });
  }

  return (
    <AppLayout>
      <Head title={t('admin.userDetail.title')} />

      <div className="flex flex-col gap-6">
        <header className="grid gap-3">
          <Link
            href="/admin/users"
            className="inline-flex min-h-10 w-fit items-center gap-2 text-sm font-medium text-primary underline-offset-4 hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
          >
            <ArrowLeft className="size-4" aria-hidden="true" />
            {t('admin.back')}
          </Link>
          <div className="grid gap-1">
            <h1 className="text-2xl font-semibold tracking-tight">
              {t('admin.userDetail.title')}
            </h1>
            <p className="flex flex-wrap items-center gap-2 text-sm text-muted-foreground">
              <span>{props.user.name}</span>
              <span aria-hidden="true">·</span>
              <span className="break-all">{props.user.email}</span>
              {props.user.isPlatformAdmin ? (
                <Badge variant="secondary">
                  <ShieldCheck className="size-3.5 shrink-0" aria-hidden="true" />
                  {t('admin.users.platformAdmin')}
                </Badge>
              ) : null}
              {props.user.anonymizedAt ? (
                <Badge variant="outline">
                  <ShieldBan className="size-3.5 shrink-0" aria-hidden="true" />
                  {t('admin.users.anonymized')}
                </Badge>
              ) : null}
            </p>
          </div>
        </header>

        <Card>
          <CardHeader>
            <CardTitle as="h2">{t('admin.userDetail.profile')}</CardTitle>
            <CardDescription>{t('admin.userDetail.description')}</CardDescription>
          </CardHeader>
          <CardContent>
            <dl className="grid gap-x-6 gap-y-4 sm:grid-cols-2">
              <div className="grid gap-1">
                <dt className="text-xs font-medium uppercase tracking-wide text-muted-foreground">
                  {t('admin.userDetail.id')}
                </dt>
                <dd>
                  <code className="break-all font-mono text-xs">{props.user.id}</code>
                </dd>
              </div>
              <div className="grid gap-1">
                <dt className="text-xs font-medium uppercase tracking-wide text-muted-foreground">
                  {t('admin.userDetail.name')}
                </dt>
                <dd className="text-sm">{props.user.name}</dd>
              </div>
              <div className="grid gap-1">
                <dt className="text-xs font-medium uppercase tracking-wide text-muted-foreground">
                  {t('admin.userDetail.email')}
                </dt>
                <dd className="break-all text-sm">{props.user.email}</dd>
              </div>
              <div className="grid gap-1">
                <dt className="text-xs font-medium uppercase tracking-wide text-muted-foreground">
                  {t('admin.userDetail.verifiedAt')}
                </dt>
                <dd className="text-sm tabular-nums">
                  {formatDate(props.user.emailVerifiedAt) || t('admin.userDetail.notRecorded')}
                </dd>
              </div>
              <div className="grid gap-1">
                <dt className="text-xs font-medium uppercase tracking-wide text-muted-foreground">
                  {t('admin.userDetail.locale')}
                </dt>
                <dd className="text-sm">
                  {props.user.locale ?? t('admin.userDetail.notRecorded')}
                </dd>
              </div>
              <div className="grid gap-1">
                <dt className="text-xs font-medium uppercase tracking-wide text-muted-foreground">
                  {t('admin.userDetail.timezone')}
                </dt>
                <dd className="text-sm">
                  {props.user.timezone ?? t('admin.userDetail.notRecorded')}
                </dd>
              </div>
              <div className="grid gap-1">
                <dt className="text-xs font-medium uppercase tracking-wide text-muted-foreground">
                  {t('admin.userDetail.createdAt')}
                </dt>
                <dd className="text-sm tabular-nums">
                  {formatDate(props.user.createdAt) || t('admin.userDetail.notRecorded')}
                </dd>
              </div>
              <div className="grid gap-1">
                <dt className="text-xs font-medium uppercase tracking-wide text-muted-foreground">
                  {t('admin.userDetail.updatedAt')}
                </dt>
                <dd className="text-sm tabular-nums">
                  {formatDate(props.user.updatedAt) || t('admin.userDetail.notRecorded')}
                </dd>
              </div>
              {props.user.anonymizedAt ? (
                <div className="grid gap-1">
                  <dt className="text-xs font-medium uppercase tracking-wide text-muted-foreground">
                    {t('admin.userDetail.anonymizedAt')}
                  </dt>
                  <dd className="text-sm tabular-nums">{formatDate(props.user.anonymizedAt)}</dd>
                </div>
              ) : null}
            </dl>
          </CardContent>
        </Card>

        <Card>
          <CardHeader>
            <CardTitle as="h2">{t('admin.userDetail.memberships')}</CardTitle>
            <CardDescription>
              {t('admin.userDetail.membershipsCount', { count: props.user.accountCount })}
            </CardDescription>
          </CardHeader>
          <CardContent className="flex flex-col gap-4 sm:flex-row sm:items-center sm:justify-between">
            <p className="text-sm text-muted-foreground">{t('admin.userDetail.membershipsHint')}</p>
            <Link
              href="/admin/accounts"
              className="inline-flex min-h-10 w-fit items-center justify-center gap-2 whitespace-nowrap rounded-md border border-input bg-background px-4 text-sm font-medium text-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
            >
              <Building2 className="size-4" aria-hidden="true" />
              {t('admin.userDetail.viewAccounts')}
            </Link>
          </CardContent>
        </Card>

        <Card>
          <CardHeader>
            <CardTitle as="h2">{t('admin.userDetail.access')}</CardTitle>
            <CardDescription>{t('admin.userDetail.accessDescription')}</CardDescription>
          </CardHeader>
          <CardContent className="grid gap-4">
            {props.user.anonymizedAt ? (
              <Alert variant="warning" role="status">
                <ShieldBan className="mt-0.5 size-5 shrink-0 text-warning" aria-hidden="true" />
                <AlertDescription className="text-foreground/90">
                  {t('admin.userDetail.anonymizedNotice')}
                </AlertDescription>
              </Alert>
            ) : null}

            <div className="flex flex-wrap items-center gap-3">
              <Badge variant={props.user.isPlatformAdmin ? 'success' : 'secondary'}>
                {props.user.isPlatformAdmin ? (
                  <ShieldCheck className="size-3.5 shrink-0" aria-hidden="true" />
                ) : (
                  <UserRound className="size-3.5 shrink-0" aria-hidden="true" />
                )}
                {props.user.isPlatformAdmin
                  ? t('admin.userDetail.currentAdmin')
                  : t('admin.userDetail.regularUser')}
              </Badge>
            </div>

            <div className="flex flex-wrap items-center gap-3">
              {canManage ? (
                <Button
                  variant={props.user.isPlatformAdmin ? 'destructive' : 'default'}
                  disabled={!canToggle}
                  onClick={() => askToggle(!props.user.isPlatformAdmin)}
                >
                  {props.user.isPlatformAdmin ? (
                    <ShieldOff className="size-4" aria-hidden="true" />
                  ) : (
                    <ShieldCheck className="size-4" aria-hidden="true" />
                  )}
                  {props.user.isPlatformAdmin
                    ? t('admin.userDetail.demote')
                    : t('admin.userDetail.promote')}
                </Button>
              ) : (
                <p className="text-sm text-muted-foreground">
                  {t('admin.userDetail.manageDenied')}
                </p>
              )}
            </div>

            {adminForm.hasErrors ? (
              <p className="text-sm font-medium text-destructive" role="alert">
                {t('admin.error')}
              </p>
            ) : null}
          </CardContent>
        </Card>

        <Dialog
          open={confirmOpen}
          onOpenChange={setConfirmOpen}
          title={confirmTitle}
          footer={
            <>
              <Button variant="outline" onClick={() => setConfirmOpen(false)}>
                {t('common.cancel')}
              </Button>
              <Button
                variant={isPromote ? 'default' : 'destructive'}
                disabled={adminForm.processing}
                onClick={confirmToggle}
              >
                {isPromote
                  ? t('admin.userDetail.confirmPromote')
                  : t('admin.userDetail.confirmDemote')}
              </Button>
            </>
          }
        >
          <p className="text-sm text-muted-foreground">{confirmBody}</p>
          {adminForm.hasErrors ? (
            <p className="text-sm font-medium text-destructive" role="alert">
              {t('admin.error')}
            </p>
          ) : null}
        </Dialog>
      </div>
    </AppLayout>
  );
}
