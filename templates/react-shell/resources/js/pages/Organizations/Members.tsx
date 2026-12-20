import { useEffect, useState } from 'react';
import { Head, Link, useForm } from '@inertiajs/react';
import { Crown, UserPlus, UserX } from 'lucide-react';
import {
  Badge,
  Button,
  Card,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
  Dialog,
  Select,
  Table,
  type SelectOption,
} from '@/components/ui';
import { useI18n } from '@/hooks/useI18n';
import AppLayout from '@/layouts/AppLayout';
import type { AccountRole } from '@/types/generated';
import type { MemberDto, MembersPageProps } from '@/types/tenancy';

function isOwner(member: MemberDto, ownerUserId: string): boolean {
  return member.userId === ownerUserId;
}

export default function OrganizationMembers({
  account,
  members,
  availableRoles,
  canInvite,
  canUpdateRole,
  canRemoveMember,
}: MembersPageProps) {
  const { t, formatDate } = useI18n();

  const [roleDrafts, setRoleDrafts] = useState<Record<string, string>>(() =>
    Object.fromEntries(members.map((member) => [member.id, member.role])),
  );
  const [removeOpen, setRemoveOpen] = useState(false);
  const [removeTarget, setRemoveTarget] = useState<MemberDto | null>(null);

  const roleForm = useForm({ role: '' });
  const removeForm = useForm({});

  useEffect(() => {
    setRoleDrafts(Object.fromEntries(members.map((member) => [member.id, member.role])));
  }, [members]);

  function roleLabel(role: AccountRole): string {
    const key = `org.role.${role}`;
    const label = t(key);
    return label === key ? role : label;
  }

  const roleOptions: SelectOption[] = availableRoles.map((role) => ({
    value: role,
    label: roleLabel(role),
  }));

  function changeRole(member: MemberDto, role: string | undefined): void {
    if (role === undefined) {
      return;
    }
    const previous = roleDrafts[member.id] ?? member.role;
    if (role === previous) {
      return;
    }
    setRoleDrafts((drafts) => ({ ...drafts, [member.id]: role }));
    roleForm.transform(() => ({ role }));
    roleForm.patch(`/organizations/members/${encodeURIComponent(member.id)}`, {
      preserveScroll: true,
      onError: () => {
        setRoleDrafts((drafts) => ({ ...drafts, [member.id]: previous }));
      },
    });
  }

  function askRemove(member: MemberDto): void {
    setRemoveTarget(member);
    setRemoveOpen(true);
  }

  function confirmRemove(): void {
    const target = removeTarget;
    if (!target) {
      return;
    }
    removeForm.delete(`/organizations/members/${encodeURIComponent(target.id)}`, {
      preserveScroll: true,
      onSuccess: () => {
        setRemoveOpen(false);
        setRemoveTarget(null);
      },
    });
  }

  return (
    <AppLayout>
      <Head title={t('org.members.title')} />

      <div className="flex flex-col gap-6">
        <header className="flex flex-col gap-3 sm:flex-row sm:items-start sm:justify-between">
          <div className="grid gap-1">
            <h1 className="text-2xl font-semibold tracking-tight">{t('org.members.title')}</h1>
            <p className="text-sm text-muted-foreground">{t('org.members.description')}</p>
          </div>

          {canInvite ? (
            <Link
              href="/organizations/invitations"
              className="inline-flex min-h-10 items-center justify-center gap-2 rounded-md border border-input bg-background px-4 text-sm font-medium text-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
            >
              <UserPlus className="size-4" aria-hidden="true" />
              {t('nav.invitations')}
            </Link>
          ) : null}
        </header>

        <Card>
          <CardHeader>
            <CardTitle as="h2">{account.name}</CardTitle>
            <CardDescription>
              {t('org.members.description')}
              <span className="ms-1 tabular-nums">{members.length}</span>
            </CardDescription>
          </CardHeader>

          <CardContent className="grid gap-3">
            {roleForm.hasErrors ? (
              <p className="text-sm font-medium text-destructive" role="alert">
                {t('org.members.updateError')}
              </p>
            ) : null}

            {members.length === 0 ? (
              <p className="text-sm text-muted-foreground">{t('common.empty')}</p>
            ) : (
              <Table caption={t('org.members.caption')}>
                <thead>
                  <tr>
                    <th scope="col">{t('auth.name')}</th>
                    <th scope="col">{t('auth.email')}</th>
                    <th scope="col">{t('org.members.colRole')}</th>
                    <th scope="col">{t('org.members.colJoined')}</th>
                    <th scope="col">
                      <span className="sr-only">{t('org.members.colActions')}</span>
                    </th>
                  </tr>
                </thead>
                <tbody>
                  {members.map((member) => (
                    <tr key={member.id}>
                      <td className="font-medium">
                        <span className="flex flex-wrap items-center gap-2">
                          {member.name}
                          {isOwner(member, account.ownerUserId) ? (
                            <Badge variant="secondary">
                              <Crown className="size-3.5 shrink-0" aria-hidden="true" />
                              {roleLabel('owner')}
                            </Badge>
                          ) : null}
                        </span>
                      </td>
                      <td className="text-muted-foreground">{member.email}</td>
                      <td>
                        {canUpdateRole && !isOwner(member, account.ownerUserId) ? (
                          <Select
                            id={`member-role-${member.id}`}
                            value={roleDrafts[member.id] ?? member.role}
                            options={roleOptions}
                            ariaLabel={t('org.members.roleAria', { name: member.name })}
                            disabled={roleForm.processing}
                            className="min-w-36"
                            onValueChange={(value) => {
                              changeRole(member, value);
                            }}
                          />
                        ) : (
                          <span className="text-sm">{roleLabel(member.role)}</span>
                        )}
                      </td>
                      <td className="whitespace-nowrap tabular-nums">
                        {formatDate(member.joinedAt) || '—'}
                      </td>
                      <td className="text-end">
                        {canRemoveMember && !isOwner(member, account.ownerUserId) ? (
                          <Button
                            variant="ghost"
                            size="sm"
                            onClick={() => {
                              askRemove(member);
                            }}
                          >
                            <UserX className="size-4" aria-hidden="true" />
                            {t('org.members.removeAction')}
                            <span className="sr-only">{member.name}</span>
                          </Button>
                        ) : null}
                      </td>
                    </tr>
                  ))}
                </tbody>
              </Table>
            )}
          </CardContent>
        </Card>

        <Dialog
          open={removeOpen}
          onOpenChange={setRemoveOpen}
          title={t('org.members.removeDialogTitle')}
          description={t('org.members.removeDialogDescription')}
          footer={
            <>
              <Button variant="outline" onClick={() => setRemoveOpen(false)}>
                {t('common.cancel')}
              </Button>
              <Button
                variant="destructive"
                disabled={removeForm.processing}
                onClick={confirmRemove}
              >
                {t('org.members.removeAction')}
              </Button>
            </>
          }
        >
          <p className="text-sm text-muted-foreground">
            {removeTarget
              ? t('org.members.removeDialogBody', {
                  name: removeTarget.name,
                  email: removeTarget.email,
                  org: account.name,
                })
              : null}
          </p>
          {removeForm.hasErrors ? (
            <p className="text-sm font-medium text-destructive" role="alert">
              {t('org.members.removeError')}
            </p>
          ) : null}
        </Dialog>
      </div>
    </AppLayout>
  );
}
