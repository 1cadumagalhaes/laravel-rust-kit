<script lang="ts">
  import { useForm } from '@inertiajs/svelte';
  import {
    Ban,
    CircleCheck,
    Clock,
    Mail,
    ShieldQuestion,
    XCircle,
  } from '@lucide/svelte';
  import type { LucideIcon } from '@lucide/svelte';
  import AppLayout from '@/layouts/AppLayout.svelte';
  import Badge from '@/components/ui/Badge.svelte';
  import Button from '@/components/ui/Button.svelte';
  import Card from '@/components/ui/Card.svelte';
  import CardContent from '@/components/ui/CardContent.svelte';
  import CardDescription from '@/components/ui/CardDescription.svelte';
  import CardFooter from '@/components/ui/CardFooter.svelte';
  import CardHeader from '@/components/ui/CardHeader.svelte';
  import CardTitle from '@/components/ui/CardTitle.svelte';
  import Dialog from '@/components/ui/Dialog.svelte';
  import Input from '@/components/ui/Input.svelte';
  import Label from '@/components/ui/Label.svelte';
  import Select from '@/components/ui/Select.svelte';
  import Table from '@/components/ui/Table.svelte';
  import type { SelectOption } from '@/components/ui';
  import { useI18n } from '@/lib/i18n.svelte';
  import type { AccountRole, InvitationDto, MembersPageProps } from '@/types/tenancy';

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

  let { account, pendingInvitations, canInvite, canRevokeInvitation }: MembersPageProps =
    $props();

  const i18n = useI18n();
  const t = i18n.t;
  const formatDate = i18n.formatDate;

  const inviteForm = useForm({ email: '', role: INVITABLE_ROLES[1] ?? 'member' });
  const revokeForm = useForm({});
  let revokeOpen = $state(false);
  let revokeTarget = $state<InvitationDto | null>(null);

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

  function roleLabel(role: AccountRole): string {
    const key = `org.role.${role}`;
    const label = t(key);
    return label === key ? role : label;
  }

  function statusLabel(status: InvitationStatus): string {
    return t(`org.invitations.status.${status}`);
  }

  const roleOptions = $derived<SelectOption[]>(
    INVITABLE_ROLES.map((role) => ({ value: role, label: roleLabel(role) })),
  );

  interface InvitationRow {
    invitation: InvitationDto;
    appearance: StatusAppearance;
  }

  const invitationRows = $derived<InvitationRow[]>(
    pendingInvitations.map((invitation) => ({
      invitation,
      appearance: STATUS_APPEARANCE[invitationStatus(invitation)],
    })),
  );

  const pendingCount = $derived(
    pendingInvitations.filter((invitation) => invitationStatus(invitation) === 'pending').length,
  );

  const revocableTargets = $derived(
    pendingInvitations.filter((invitation) => invitationStatus(invitation) === 'pending'),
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
    revokeTarget = invitation;
    revokeOpen = true;
  }

  function confirmRevoke(): void {
    const target = revokeTarget;
    if (!target) {
      return;
    }
    revokeForm.delete(`/organizations/invitations/${encodeURIComponent(target.id)}`, {
      preserveScroll: true,
      onSuccess: () => {
        revokeOpen = false;
        revokeTarget = null;
      },
    });
  }
</script>

<svelte:head>
  <title>{t('org.invitations.title')}</title>
</svelte:head>

{#snippet statusBadge(appearance: StatusAppearance, Icon: LucideIcon, label: string)}
  <Badge variant={appearance.variant}>
    <Icon class="size-3.5 shrink-0" aria-hidden="true" />
    {label}
  </Badge>
{/snippet}

<AppLayout>
  <div class="flex flex-col gap-6">
    <header class="grid gap-1">
      <h1 class="text-2xl font-semibold tracking-tight">{t('org.invitations.title')}</h1>
      <p class="text-sm text-muted-foreground">{t('org.invitations.description')}</p>
    </header>

    {#if canInvite}
      <Card>
        <CardHeader>
          <CardTitle as="h2">{t('org.invitations.inviteTitle')}</CardTitle>
          <CardDescription>
            {t('org.invitations.inviteDescription', { org: account.name })}
          </CardDescription>
        </CardHeader>

        <form
          class="grid gap-4"
          novalidate
          onsubmit={(event) => {
            event.preventDefault();
            submitInvite();
          }}
        >
          <CardContent class="grid gap-4 sm:grid-cols-[minmax(0,1fr)_12rem]">
            <div class="grid gap-2">
              <Label for="invitation-email">{t('auth.email')}</Label>
              <Input
                id="invitation-email"
                bind:value={inviteForm.email}
                type="email"
                name="email"
                inputmode="email"
                autocomplete="email"
                autocapitalize="none"
                spellcheck="false"
                required
                aria-invalid={inviteForm.errors.email ? 'true' : undefined}
                aria-describedby={inviteForm.errors.email ? 'invitation-email-error' : undefined}
              />
              {#if inviteForm.errors.email}
                <p
                  id="invitation-email-error"
                  role="alert"
                  class="text-sm font-medium text-destructive"
                >
                  {inviteForm.errors.email}
                </p>
              {/if}
            </div>

            <div class="grid gap-2">
              <Label for="invitation-role">{t('org.invitations.roleLabel')}</Label>
              <Select
                id="invitation-role"
                bind:value={inviteForm.role}
                name="role"
                options={roleOptions}
                disabled={inviteForm.processing}
                aria-invalid={inviteForm.errors.role ? 'true' : undefined}
                aria-describedby={inviteForm.errors.role ? 'invitation-role-error' : undefined}
              />
              {#if inviteForm.errors.role}
                <p
                  id="invitation-role-error"
                  role="alert"
                  class="text-sm font-medium text-destructive"
                >
                  {inviteForm.errors.role}
                </p>
              {/if}
            </div>
          </CardContent>

          <CardFooter>
            <Button type="submit" disabled={inviteForm.processing}>
              <Mail class="size-4" aria-hidden="true" />
              {t('org.invitations.sendAction')}
            </Button>
          </CardFooter>
        </form>
      </Card>
    {/if}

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

      <CardContent class="grid gap-3">
        {#if pendingInvitations.length === 0}
          <div
            class="flex flex-col items-center gap-2 rounded-lg border border-dashed border-border px-6 py-10 text-center"
          >
            <ShieldQuestion class="size-6 text-muted-foreground" aria-hidden="true" />
            <p class="text-sm font-medium">{t('org.invitations.emptyTitle')}</p>
            <p class="text-sm text-muted-foreground">
              {#if canInvite}
                {t('org.invitations.emptyCanInvite')}
              {:else}
                {t('org.invitations.emptyReadOnly')}
              {/if}
            </p>
          </div>
        {:else}
          <Table caption={t('org.invitations.caption')}>
            <thead>
              <tr>
                <th scope="col">{t('auth.email')}</th>
                <th scope="col">{t('org.invitations.colRole')}</th>
                <th scope="col">{t('org.invitations.colStatus')}</th>
                <th scope="col">{t('org.invitations.colExpires')}</th>
                <th scope="col"><span class="sr-only">{t('org.invitations.colActions')}</span></th>
              </tr>
            </thead>
            <tbody>
              {#each invitationRows as row (row.invitation.id)}
                <tr>
                  <td class="font-medium break-all">{row.invitation.email}</td>
                  <td>{roleLabel(row.invitation.role)}</td>
                  <td>
                    {@render statusBadge(
                      row.appearance,
                      row.appearance.icon,
                      statusLabel(invitationStatus(row.invitation)),
                    )}
                  </td>
                  <td class="whitespace-nowrap tabular-nums">
                    {formatDate(row.invitation.expiresAt) || '—'}
                  </td>
                  <td class="text-end">
                    {#if canRevokeInvitation && invitationStatus(row.invitation) === 'pending'}
                      <Button variant="ghost" size="sm" onclick={() => askRevoke(row.invitation)}>
                        Revoke
                        <span class="sr-only">{row.invitation.email}</span>
                      </Button>
                    {/if}
                  </td>
                </tr>
              {/each}
            </tbody>
          </Table>
        {/if}
      </CardContent>
    </Card>

    <Dialog
      bind:open={revokeOpen}
      title={t('org.invitations.revokeDialogTitle')}
      description={t('org.invitations.revokeDialogDescription')}
    >
      <p class="text-sm text-muted-foreground">
        {#if revokeTarget}
          {t('org.invitations.revokeDialogBody', { email: revokeTarget.email })}
        {:else}
          {t('org.invitations.revokeDialogBodyFallback', { count: revocableTargets.length })}
        {/if}
      </p>
      {#if revokeForm.hasErrors}
        <p class="text-sm font-medium text-destructive" role="alert">
          {t('org.invitations.revokeError')}
        </p>
      {/if}
      {#snippet footer()}
        <Button variant="outline" onclick={() => (revokeOpen = false)}>{t('common.cancel')}</Button>
        <Button variant="destructive" disabled={revokeForm.processing} onclick={confirmRevoke}>
          {t('org.invitations.revokeAction')}
        </Button>
      {/snippet}
    </Dialog>
  </div>
</AppLayout>
