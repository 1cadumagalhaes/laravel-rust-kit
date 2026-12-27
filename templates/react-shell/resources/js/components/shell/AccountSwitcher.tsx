import { useState } from 'react';
import { router, useForm } from '@inertiajs/react';
import { Building2, Check, ChevronsUpDown, Loader2, Plus, User } from 'lucide-react';
import { Button, Dialog, DropdownMenu, Input, type DropdownMenuAction } from '@/components/ui';
import { useI18n } from '@/hooks/useI18n';
import { useShell } from '@/hooks/useShell';
import type { AccountRole, ActiveAccountDto } from '@/types/generated';

const CREATE_ORGANIZATION_ID = '__create_organization__';

export interface AccountSwitcherProps {
  /** POST endpoint that switches the active workspace for this session. */
  switchUrl?: string;
  /** POST endpoint that creates a new organization workspace. */
  createUrl?: string;
  /** Render compact icon-only trigger for collapsed desktop sidebar rail. */
  collapsed?: boolean;
  className?: string;
}

export function AccountSwitcher({
  switchUrl = '/account/switch',
  createUrl = '/organizations',
  collapsed = false,
  className,
}: AccountSwitcherProps) {
  const { accounts, activeAccount, shell, showAccountSwitcher } = useShell();
  const { t } = useI18n();

  const [createOpen, setCreateOpen] = useState(false);
  const createForm = useForm({
    name: '',
    slug: '',
  });

  const canCreateOrganization = shell.accountMode !== 'personal_only';

  function roleLabel(role: AccountRole): string {
    switch (role) {
      case 'owner':
        return t('org.role.owner');
      case 'admin':
        return t('org.role.admin');
      case 'member':
        return t('org.role.member');
      default:
        return role;
    }
  }

  function kindLabel(kind: 'personal' | 'organization'): string {
    return kind === 'organization' ? t('workspace.organization') : t('workspace.personal');
  }

  function workspaceInitials(name: string): string {
    const parts = name
      .trim()
      .split(/\s+/)
      .filter((part) => part.length > 0);
    const letters = parts.slice(0, 2).map((part) => part.charAt(0).toUpperCase());
    return letters.length > 0 ? letters.join('') : 'W';
  }

  const accountById = new Map<string, ActiveAccountDto>();
  for (const account of accounts) {
    accountById.set(account.id, account);
  }

  const items: DropdownMenuAction[] = accounts.map((account) => {
    const isCurrent = account.id === activeAccount?.id;
    const meta = `${kindLabel(account.kind)} · ${roleLabel(account.role)}`;
    return {
      id: account.id,
      label: account.name,
      description: isCurrent ? `${t('workspace.current')} · ${meta}` : meta,
      disabled: isCurrent,
    };
  });

  if (canCreateOrganization) {
    items.push({
      id: CREATE_ORGANIZATION_ID,
      label: t('workspace.createOrganization'),
      separatorBefore: true,
    });
  }

  function onSelect(id: string): void {
    if (id === CREATE_ORGANIZATION_ID) {
      createForm.clearErrors();
      setCreateOpen(true);
      return;
    }
    if (id === activeAccount?.id) {
      return;
    }
    router.post(switchUrl, { accountId: id }, { preserveScroll: true });
  }

  function closeCreateModal(): void {
    setCreateOpen(false);
    createForm.clearErrors();
  }

  function handleCreateOpenChange(next: boolean): void {
    if (next) {
      setCreateOpen(true);
      return;
    }
    closeCreateModal();
  }

  function focusField(field: 'name' | 'slug'): void {
    document
      .getElementById(field === 'name' ? 'create-org-name' : 'create-org-slug')
      ?.focus();
  }

  function submitCreateOrganization(): void {
    if (createForm.data.name.trim() === '') {
      createForm.setError('name', t('workspace.orgNameRequired'));
      focusField('name');
      return;
    }
    createForm.clearErrors();
    createForm.post(createUrl, {
      preserveScroll: true,
      onSuccess: () => {
        setCreateOpen(false);
        createForm.reset();
      },
      onError: (errors) => {
        if (errors.name) {
          focusField('name');
          return;
        }
        if (errors.slug) {
          focusField('slug');
        }
      },
    });
  }

  if (!showAccountSwitcher || !activeAccount) {
    return null;
  }

  return (
    <div className={className}>
      <DropdownMenu
        items={items}
        label={t('workspace.switchLabel')}
        side={collapsed ? 'right' : 'bottom'}
        align="start"
        contentClassName="min-w-64"
        onSelect={onSelect}
        trigger={
          <button
            type="button"
            className={
              collapsed
                ? 'mx-auto flex size-10 shrink-0 items-center justify-center rounded-lg border border-sidebar-border/80 bg-background/60 transition-colors hover:bg-sidebar-accent/70 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring'
                : 'flex min-h-10 w-full min-w-0 items-center gap-2.5 rounded-lg border border-sidebar-border/80 bg-background/60 px-2.5 py-1.5 text-start transition-colors hover:bg-sidebar-accent/70 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring'
            }
            title={collapsed ? activeAccount.name : undefined}
            aria-label={t('workspace.switcherAria', { name: activeAccount.name })}
          >
            <span
              className={[
                'flex size-7 shrink-0 items-center justify-center rounded-md border text-[11px] font-semibold leading-none',
                activeAccount.kind === 'organization'
                  ? 'border-primary/25 bg-primary/10 text-primary'
                  : 'border-sidebar-border bg-sidebar-accent text-sidebar-accent-foreground',
              ].join(' ')}
              aria-hidden="true"
            >
              {workspaceInitials(activeAccount.name)}
            </span>
            {!collapsed ? (
              <>
                <span className="min-w-0 flex-1 truncate text-sm font-semibold text-sidebar-foreground">
                  {activeAccount.name}
                </span>
                <ChevronsUpDown className="size-4 shrink-0 text-muted-foreground" aria-hidden="true" />
              </>
            ) : null}
          </button>
        }
        renderItem={(item) =>
          item.id === CREATE_ORGANIZATION_ID ? (
            <div className="flex w-full items-center gap-2.5 text-primary">
              <span
                className="flex size-7 shrink-0 items-center justify-center rounded-md border border-dashed border-primary/50 bg-primary/10"
                aria-hidden="true"
              >
                <Plus className="size-4" aria-hidden="true" />
              </span>
              <span className="truncate font-medium">{item.label}</span>
            </div>
          ) : (
            <div className="flex w-full min-w-0 items-center gap-2.5">
              <span
                className={[
                  'flex size-7 shrink-0 items-center justify-center rounded-md border text-xs font-semibold leading-none',
                  accountById.get(item.id)?.kind === 'organization'
                    ? 'border-primary/25 bg-primary/10 text-primary'
                    : 'border-border bg-secondary text-secondary-foreground',
                ].join(' ')}
                aria-hidden="true"
              >
                {accountById.get(item.id)?.kind === 'organization' ? (
                  <Building2 className="size-3.5" aria-hidden="true" />
                ) : (
                  <User className="size-3.5" aria-hidden="true" />
                )}
              </span>
              <span className="flex min-w-0 flex-1 flex-col">
                <span className="truncate text-sm font-medium text-foreground">{item.label}</span>
                {item.description ? (
                  <span className="truncate text-xs text-muted-foreground">
                    {item.description}
                  </span>
                ) : null}
              </span>
              {item.id === activeAccount.id ? (
                <Check className="size-4 shrink-0 text-primary" aria-hidden="true" />
              ) : null}
            </div>
          )
        }
      />

      {canCreateOrganization ? (
        <Dialog
          open={createOpen}
          onOpenChange={handleCreateOpenChange}
          title={t('workspace.createOrgTitle')}
          description={t('workspace.createOrgDescription')}
          closeLabel={t('app.close')}
          footer={
            <>
              <Button
                variant="outline"
                disabled={createForm.processing}
                onClick={closeCreateModal}
              >
                {t('common.cancel')}
              </Button>
              <Button
                type="submit"
                form="create-organization-form"
                disabled={createForm.processing}
              >
                {createForm.processing ? (
                  <Loader2 className="size-4 animate-spin" aria-hidden="true" />
                ) : null}
                {t('workspace.orgSubmit')}
              </Button>
            </>
          }
        >
          <form
            id="create-organization-form"
            className="grid gap-4"
            noValidate
            onSubmit={(event) => {
              event.preventDefault();
              submitCreateOrganization();
            }}
          >
            <div className="grid gap-2">
              <label
                htmlFor="create-org-name"
                className="text-sm font-medium leading-none text-foreground"
              >
                {t('workspace.orgName')}
              </label>
              <Input
                id="create-org-name"
                autoFocus
                value={createForm.data.name}
                onChange={(event) => createForm.setData('name', event.target.value)}
                name="name"
                type="text"
                autoComplete="organization"
                placeholder={t('workspace.orgNamePlaceholder')}
                aria-invalid={createForm.errors.name ? 'true' : undefined}
                aria-describedby={createForm.errors.name ? 'create-org-name-error' : undefined}
              />
              {createForm.errors.name ? (
                <p
                  id="create-org-name-error"
                  role="alert"
                  className="text-sm font-medium text-destructive"
                >
                  {createForm.errors.name}
                </p>
              ) : null}
            </div>

            <div className="grid gap-2">
              <label
                htmlFor="create-org-slug"
                className="text-sm font-medium leading-none text-foreground"
              >
                {t('workspace.orgSlug')}
              </label>
              <Input
                id="create-org-slug"
                value={createForm.data.slug}
                onChange={(event) => createForm.setData('slug', event.target.value)}
                name="slug"
                type="text"
                placeholder={t('workspace.orgSlugPlaceholder')}
                aria-invalid={createForm.errors.slug ? 'true' : undefined}
                aria-describedby={
                  createForm.errors.slug ? 'create-org-slug-error' : 'create-org-slug-hint'
                }
              />
              {createForm.errors.slug ? (
                <p
                  id="create-org-slug-error"
                  role="alert"
                  className="text-sm font-medium text-destructive"
                >
                  {createForm.errors.slug}
                </p>
              ) : (
                <p id="create-org-slug-hint" className="text-xs text-muted-foreground">
                  {t('workspace.orgSlugHint')}
                </p>
              )}
            </div>
          </form>
        </Dialog>
      ) : null}
    </div>
  );
}

export default AccountSwitcher;
