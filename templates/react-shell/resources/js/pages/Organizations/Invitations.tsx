import { useState } from 'react';
import { Head, useForm } from '@inertiajs/react';
import { Ban, CircleCheck, Clock, Mail, ShieldQuestion, XCircle, type LucideIcon } from 'lucide-react';
import {
  Badge,
  Button,
  Card,
  CardContent,
  CardDescription,
  CardFooter,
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
import AppLayout from '@/layouts/AppLayout';
import type { AccountRole } from '@/types/generated';
import type { InvitationDto, MembersPageProps } from '@/types/tenancy';

type BadgeVariant =
  | 'default'
  | 'secondary'
  | 'destructive'
  | 'outline'
  | 'success'
  | 'warning'
  | 'info';

type InvitationStatus = 'pending' | 'accepted' | 'revoked' | 'expired';

interface StatusAppearance {
  icon: LucideIcon;
  variant: BadgeVariant;
}

const STATUS_APPEARANCE: Record<InvitationStatus, StatusAppearance> = {
  pending: { icon: Clock, variant: 'warning' },
  accepted: { icon: CircleCheck, variant: 'success' },
  revoked: { icon: Ban, variant: 'outline' },
  expired: { icon: XCircle, variant: 'destructive' },
};

/* Owner is never offered: an invitation cannot grant ownership. */
const INVITABLE_ROLES: AccountRole[] = ['admin', 'member'];
const DEFAULT_INVITABLE_ROLE: AccountRole = INVITABLE_ROLES[1] ?? 'member';

function invitationStatus(invitation: InvitationDto): InvitationStatus {
  if (invitation.acceptedAt !== null) {
    return 'accepted';
  }
  if (invitation.revokedAt !== null) {
    return 'revoked';
  }
  const expiresAt = Date.parse(invitation.expiresAt);
  if (Number.isFinite(expiresAt) && expiresAt <= Date.now()) {
    return 'expired';
  }
  return 'pending';
}

export default function OrganizationInvitations({
  account,
  pendingInvitations,
  canInvite,
  canRevokeInvitation,
}: MembersPageProps) {
  const { t, formatDate } = useI18n();

  const [revokeOpen, setRevokeOpen] = useState(false);
  const [revokeTarget, setRevokeTarget] = useState<InvitationDto | null>(null);

  const inviteForm = useForm({ email: '', role: DEFAULT_INVITABLE_ROLE });
  const revokeForm = useForm({});

  function roleLabel(role: AccountRole): string {
    const key = `org.role.${role}`;
    const label = t(key);
    return label === key ? role : label;
  }

  function statusLabel(status: InvitationStatus): string {
    return t(`org.invitations.status.${status}`);
  }

  const roleOptions: SelectOption[] = INVITABLE_ROLES.map((role) => ({
    value: role,
    label: roleLabel(role),
  }));

  const pendingCount = pendingInvitations.filter(
    (invitation) => invitationStatus(invitation) === 'pending',
  ).length;

  const revocableTargets = pendingInvitations.filter(
    (invitation) => invitationStatus(invitation) === 'pending',
  );

  function submitInvite(): void {
    inviteForm.post('/organizations/invitations', {
      preserveScroll: true,
      onSuccess: () => {
        inviteForm.reset('email');
      },
    });
  }

  function askRevoke(invitation: InvitationDto): void {
    setRevokeTarget(invitation);
    setRevokeOpen(true);
  }

  function confirmRevoke(): void {
    const target = revokeTarget;
    if (!target) {
      return;
    }
    revokeForm.delete(`/organizations/invitations/${encodeURIComponent(target.id)}`, {
      preserveScroll: true,
      onSuccess: () => {
        setRevokeOpen(false);
        setRevokeTarget(null);
      },
    });
  }

  return (
    <AppLayout>
      <Head title={t('org.invitations.title')} />

      <div className="flex flex-col gap-6">
        <header className="grid gap-1">
          <h1 className="text-2xl font-semibold tracking-tight">{t('org.invitations.title')}</h1>
          <p className="text-sm text-muted-foreground">{t('org.invitations.description')}</p>
        </header>

        {canInvite ? (
          <Card>
            <CardHeader>
              <CardTitle as="h2">{t('org.invitations.inviteTitle')}</CardTitle>
              <CardDescription>
                {t('org.invitations.inviteDescription', { org: account.name })}
              </CardDescription>
            </CardHeader>

            <form
              className="grid gap-4"
              noValidate
              onSubmit={(event) => {
                event.preventDefault();
                submitInvite();
              }}
            >
              <CardContent className="grid gap-4 sm:grid-cols-[minmax(0,1fr)_12rem]">
                <div className="grid gap-2">
                  <Label htmlFor="invitation-email">{t('auth.email')}</Label>
                  <Input
                    id="invitation-email"
                    type="email"
                    name="email"
                    inputMode="email"
                    autoComplete="email"
                    autoCapitalize="none"
                    spellCheck={false}
                    required
                    value={inviteForm.data.email}
                    aria-invalid={inviteForm.errors.email ? 'true' : undefined}
                    aria-describedby={
                      inviteForm.errors.email ? 'invitation-email-error' : undefined
                    }
                    onChange={(event) => {
                      inviteForm.setData('email', event.target.value);
                    }}
                  />
                  {inviteForm.errors.email ? (
                    <p
                      id="invitation-email-error"
                      role="alert"
                      className="text-sm font-medium text-destructive"
                    >
                      {inviteForm.errors.email}
                    </p>
                  ) : null}
                </div>

                <div className="grid gap-2">
                  <Label htmlFor="invitation-role">{t('org.invitations.roleLabel')}</Label>
                  <Select
                    id="invitation-role"
                    name="role"
                    value={inviteForm.data.role}
                    options={roleOptions}
                    disabled={inviteForm.processing}
                    aria-invalid={inviteForm.errors.role ? 'true' : undefined}
                    aria-describedby={
                      inviteForm.errors.role ? 'invitation-role-error' : undefined
                    }
                    onValueChange={(value) => {
                      inviteForm.setData('role', value);
                    }}
                  />
                  {inviteForm.errors.role ? (
                    <p
                      id="invitation-role-error"
                      role="alert"
                      className="text-sm font-medium text-destructive"
                    >
                      {inviteForm.errors.role}
                    </p>
                  ) : null}
                </div>
              </CardContent>

              <CardFooter>
                <Button type="submit" disabled={inviteForm.processing}>
                  <Mail className="size-4" aria-hidden="true" />
                  {t('org.invitations.sendAction')}
                </Button>
              </CardFooter>
            </form>
          </Card>
        ) : null}

        <Card>
          <CardHeader>
            <CardTitle as="h2">{t('org.invitations.listTitle')}</CardTitle>
            <CardDescription>
              {t('org.invitations.listDescription', {
                pending: pendingCount,
                total: pendingInvitations.length,
              })}
            </CardDescription>
          </CardHeader>

          <CardContent className="grid gap-3">
            {pendingInvitations.length === 0 ? (
              <div className="flex flex-col items-center gap-2 rounded-lg border border-dashed border-border px-6 py-10 text-center">
                <ShieldQuestion className="size-6 text-muted-foreground" aria-hidden="true" />
                <p className="text-sm font-medium">{t('org.invitations.emptyTitle')}</p>
                <p className="text-sm text-muted-foreground">
                  {canInvite
                    ? t('org.invitations.emptyCanInvite')
                    : t('org.invitations.emptyReadOnly')}
                </p>
              </div>
            ) : (
              <Table caption={t('org.invitations.caption')}>
                <thead>
                  <tr>
                    <th scope="col">{t('auth.email')}</th>
                    <th scope="col">{t('org.invitations.colRole')}</th>
                    <th scope="col">{t('org.invitations.colStatus')}</th>
                    <th scope="col">{t('org.invitations.colExpires')}</th>
                    <th scope="col">
                      <span className="sr-only">{t('org.invitations.colActions')}</span>
                    </th>
                  </tr>
                </thead>
                <tbody>
                  {pendingInvitations.map((invitation) => {
                    const status = invitationStatus(invitation);
                    const appearance = STATUS_APPEARANCE[status];
                    const StatusIcon = appearance.icon;
                    return (
                      <tr key={invitation.id}>
                        <td className="font-medium break-all">{invitation.email}</td>
                        <td>{roleLabel(invitation.role)}</td>
                        <td>
                          <Badge variant={appearance.variant}>
                            <StatusIcon className="size-3.5 shrink-0" aria-hidden="true" />
                            {statusLabel(status)}
                          </Badge>
                        </td>
                        <td className="whitespace-nowrap tabular-nums">
                          {formatDate(invitation.expiresAt) || '—'}
                        </td>
                        <td className="text-end">
                          {canRevokeInvitation && status === 'pending' ? (
                            <Button
                              variant="ghost"
                              size="sm"
                              onClick={() => {
                                askRevoke(invitation);
                              }}
                            >
                              {t('org.invitations.revokeAction')}
                              <span className="sr-only">{invitation.email}</span>
                            </Button>
                          ) : null}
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
          open={revokeOpen}
          onOpenChange={setRevokeOpen}
          title={t('org.invitations.revokeDialogTitle')}
          description={t('org.invitations.revokeDialogDescription')}
          footer={
            <>
              <Button variant="outline" onClick={() => setRevokeOpen(false)}>
                {t('common.cancel')}
              </Button>
              <Button
                variant="destructive"
                disabled={revokeForm.processing}
                onClick={confirmRevoke}
              >
                {t('org.invitations.revokeAction')}
              </Button>
            </>
          }
        >
          <p className="text-sm text-muted-foreground">
            {revokeTarget
              ? t('org.invitations.revokeDialogBody', { email: revokeTarget.email })
              : t('org.invitations.revokeDialogBodyFallback', {
                  count: revocableTargets.length,
                })}
          </p>
          {revokeForm.hasErrors ? (
            <p className="text-sm font-medium text-destructive" role="alert">
              {t('org.invitations.revokeError')}
            </p>
          ) : null}
        </Dialog>
      </div>
    </AppLayout>
  );
}
