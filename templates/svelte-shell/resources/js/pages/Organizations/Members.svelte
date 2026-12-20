<script lang="ts">
  import { Link, useForm } from '@inertiajs/svelte';
  import { untrack } from 'svelte';
  import { Crown, UserPlus, UserX } from '@lucide/svelte';
  import AppLayout from '@/layouts/AppLayout.svelte';
  import Badge from '@/components/ui/Badge.svelte';
  import Button from '@/components/ui/Button.svelte';
  import Card from '@/components/ui/Card.svelte';
  import CardContent from '@/components/ui/CardContent.svelte';
  import CardDescription from '@/components/ui/CardDescription.svelte';
  import CardHeader from '@/components/ui/CardHeader.svelte';
  import CardTitle from '@/components/ui/CardTitle.svelte';
  import Dialog from '@/components/ui/Dialog.svelte';
  import Select from '@/components/ui/Select.svelte';
  import Table from '@/components/ui/Table.svelte';
  import type { SelectOption } from '@/components/ui';
  import { useI18n } from '@/lib/i18n.svelte';
  import type { AccountRole, MemberDto, MembersPageProps } from '@/types/tenancy';

  let {
    account,
    members,
    availableRoles,
    canInvite,
    canUpdateRole,
    canRemoveMember,
  }: MembersPageProps = $props();

  const i18n = useI18n();
  const t = i18n.t;
  const formatDate = i18n.formatDate;

  function isOwner(member: MemberDto): boolean {
    return member.userId === account.ownerUserId;
  }

  let roleDrafts = $state<Record<string, string>>(
    untrack(() => Object.fromEntries(members.map((member) => [member.id, member.role]))),
  );

  $effect(() => {
    const next = members;
    roleDrafts = Object.fromEntries(next.map((member) => [member.id, member.role]));
  });

  const roleForm = useForm({ role: '' });
  const removeForm = useForm({});
  let removeOpen = $state(false);
  let removeTarget = $state<MemberDto | null>(null);

  function roleLabel(role: AccountRole): string {
    const key = `org.role.${role}`;
    const label = t(key);
    return label === key ? role : label;
  }

  const roleOptions = $derived<SelectOption[]>(
    availableRoles.map((role) => ({ value: role, label: roleLabel(role) })),
  );

  function changeRole(member: MemberDto, role: string | undefined): void {
    if (role === undefined) {
      return;
    }
    const previous = roleDrafts[member.id] ?? member.role;
    if (role === previous) {
      return;
    }
    roleDrafts = { ...roleDrafts, [member.id]: role };
    roleForm.role = role;
    roleForm.patch(`/organizations/members/${encodeURIComponent(member.id)}`, {
      preserveScroll: true,
      onError: () => {
        roleDrafts = { ...roleDrafts, [member.id]: previous };
      },
    });
  }

  function askRemove(member: MemberDto): void {
    removeTarget = member;
    removeOpen = true;
  }

  function confirmRemove(): void {
    const target = removeTarget;
    if (!target) {
      return;
    }
    removeForm.delete(`/organizations/members/${encodeURIComponent(target.id)}`, {
      preserveScroll: true,
      onSuccess: () => {
        removeOpen = false;
        removeTarget = null;
      },
    });
  }
</script>

<svelte:head>
  <title>{t('org.members.title')}</title>
</svelte:head>

<AppLayout>
  <div class="flex flex-col gap-6">
    <header class="flex flex-col gap-3 sm:flex-row sm:items-start sm:justify-between">
      <div class="grid gap-1">
        <h1 class="text-2xl font-semibold tracking-tight">{t('org.members.title')}</h1>
        <p class="text-sm text-muted-foreground">{t('org.members.description')}</p>
      </div>

      {#if canInvite}
        <Link
          href="/organizations/invitations"
          class="inline-flex min-h-10 items-center justify-center gap-2 rounded-md border border-input bg-background px-4 text-sm font-medium text-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
        >
          <UserPlus class="size-4" aria-hidden="true" />
          {t('nav.invitations')}
        </Link>
      {/if}
    </header>

    <Card>
      <CardHeader>
        <CardTitle as="h2">{account.name}</CardTitle>
        <CardDescription>
          {t('org.members.description')}
          <span class="ms-1 tabular-nums">{members.length}</span>
        </CardDescription>
      </CardHeader>

      <CardContent class="grid gap-3">
        {#if roleForm.hasErrors}
          <p class="text-sm font-medium text-destructive" role="alert">
            {t('org.members.updateError')}
          </p>
        {/if}

        {#if members.length === 0}
          <p class="text-sm text-muted-foreground">
            {t('common.empty')}
          </p>
        {:else}
          <Table caption={t('org.members.caption')}>
            <thead>
              <tr>
                <th scope="col">{t('auth.name')}</th>
                <th scope="col">{t('auth.email')}</th>
                <th scope="col">{t('org.members.colRole')}</th>
                <th scope="col">{t('org.members.colJoined')}</th>
                <th scope="col"><span class="sr-only">{t('org.members.colActions')}</span></th>
              </tr>
            </thead>
            <tbody>
              {#each members as member (member.id)}
                <tr>
                  <td class="font-medium">
                    <span class="flex flex-wrap items-center gap-2">
                      {member.name}
                      {#if isOwner(member)}
                        <Badge variant="secondary">
                          <Crown class="size-3.5 shrink-0" aria-hidden="true" />
                          {roleLabel('owner')}
                        </Badge>
                      {/if}
                    </span>
                  </td>
                  <td class="text-muted-foreground">{member.email}</td>
                  <td>
                    {#if canUpdateRole && !isOwner(member)}
                      <Select
                        id={`member-role-${member.id}`}
                        value={roleDrafts[member.id] ?? member.role}
                        options={roleOptions}
                        ariaLabel={t('org.members.roleAria', { name: member.name })}
                        disabled={roleForm.processing}
                        class="min-w-36"
                        onValueChange={(value) => changeRole(member, value)}
                      />
                    {:else}
                      <span class="text-sm">
                        {roleLabel(member.role)}
                      </span>
                    {/if}
                  </td>
                  <td class="whitespace-nowrap tabular-nums">
                    {formatDate(member.joinedAt) || '—'}
                  </td>
                  <td class="text-end">
                    {#if canRemoveMember && !isOwner(member)}
                      <Button variant="ghost" size="sm" onclick={() => askRemove(member)}>
                        <UserX class="size-4" aria-hidden="true" />
                        {t('org.members.removeAction')}
                        <span class="sr-only">{member.name}</span>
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
      bind:open={removeOpen}
      title={t('org.members.removeDialogTitle')}
      description={t('org.members.removeDialogDescription')}
    >
      <p class="text-sm text-muted-foreground">
        {#if removeTarget}
          {t('org.members.removeDialogBody', {
            name: removeTarget.name,
            email: removeTarget.email,
            org: account.name,
          })}
        {/if}
      </p>
      {#if removeForm.hasErrors}
        <p class="text-sm font-medium text-destructive" role="alert">
          {t('org.members.removeError')}
        </p>
      {/if}
      {#snippet footer()}
        <Button variant="outline" onclick={() => (removeOpen = false)}>{t('common.cancel')}</Button>
        <Button variant="destructive" disabled={removeForm.processing} onclick={confirmRemove}>
          {t('org.members.removeAction')}
        </Button>
      {/snippet}
    </Dialog>
  </div>
</AppLayout>
