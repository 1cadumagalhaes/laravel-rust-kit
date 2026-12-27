import { router } from '@inertiajs/react';
import { CircleAlert, MoreHorizontal } from 'lucide-react';
import { DropdownMenu, Separator, type DropdownMenuAction } from '@/components/ui';
import { useI18n } from '@/hooks/useI18n';
import { useShell } from '@/hooks/useShell';

export interface UserMenuProps {
  profileUrl?: string;
  securityUrl?: string;
  appearanceUrl?: string;
  logoutUrl?: string;
  /** Render compact avatar trigger for collapsed desktop sidebar rail. */
  collapsed?: boolean;
  className?: string;
}

export function UserMenu({
  profileUrl = '/settings/profile',
  securityUrl = '/settings/security',
  appearanceUrl = '/settings/appearance',
  logoutUrl = '/logout',
  collapsed = false,
  className,
}: UserMenuProps) {
  const { user } = useShell();
  const { t } = useI18n();

  if (!user) {
    return null;
  }

  const name = user.name.trim();
  let initials: string;
  if (name !== '') {
    const parts = name.split(/\s+/).filter((part) => part.length > 0);
    const letters = parts.slice(0, 2).map((part) => part.charAt(0).toUpperCase());
    initials = letters.length > 0 ? letters.join('') : '';
  } else {
    initials = '';
  }
  if (initials === '') {
    const email = user.email.trim();
    initials = email === '' ? '?' : email.slice(0, 2).toUpperCase();
  }

  const actions: DropdownMenuAction[] = [
    { id: 'profile', label: t('user.profile'), href: profileUrl },
    { id: 'security', label: t('user.security'), href: securityUrl },
    { id: 'appearance', label: t('user.appearance'), href: appearanceUrl },
    {
      id: 'logout',
      label: t('user.signOut'),
      method: 'post',
      href: logoutUrl,
      destructive: true,
      separatorBefore: true,
    },
  ];

  function onSelect(id: string): void {
    const action = actions.find((entry) => entry.id === id);
    if (!action) {
      return;
    }
    if (action.href === undefined) {
      return;
    }
    if (action.method === 'post') {
      router.post(action.href);
      return;
    }
    router.visit(action.href);
  }

  return (
    <DropdownMenu
      items={actions}
      side={collapsed ? 'right' : 'top'}
      align={collapsed ? 'end' : 'start'}
      contentClassName={className}
      onSelect={onSelect}
      trigger={
        <button
          type="button"
          className={
            collapsed
              ? 'mx-auto flex size-10 shrink-0 items-center justify-center rounded-lg transition-colors hover:bg-sidebar-accent/70 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring'
              : 'flex min-h-11 w-full min-w-0 items-center gap-2.5 rounded-lg px-2 py-1.5 text-start transition-colors hover:bg-sidebar-accent/70 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring'
          }
          title={collapsed ? user.name : undefined}
          aria-label={t('user.menuLabel')}
        >
          <span
            className="flex size-8 shrink-0 items-center justify-center rounded-full border border-sidebar-border bg-sidebar-accent text-sm font-semibold text-sidebar-accent-foreground"
            aria-hidden="true"
          >
            {initials}
          </span>
          {!collapsed ? (
            <>
              <span className="flex min-w-0 flex-1 flex-col text-start leading-tight">
                <span className="truncate text-sm font-medium text-sidebar-foreground">
                  {user.name}
                </span>
                <span className="truncate text-xs text-muted-foreground">{user.email}</span>
              </span>
              <MoreHorizontal className="size-4 shrink-0 text-muted-foreground" aria-hidden="true" />
            </>
          ) : null}
        </button>
      }
      header={
        <>
          <div className="grid gap-0.5 px-2 py-2">
            <p className="truncate text-sm font-semibold text-foreground">{user.name}</p>
            <p className="truncate text-xs text-muted-foreground">{user.email}</p>
            {!user.emailVerifiedAt ? (
              <p className="flex items-center gap-1 truncate text-xs font-medium text-warning">
                <CircleAlert className="size-3 shrink-0" aria-hidden="true" />
                {t('user.emailUnverified')}
              </p>
            ) : null}
          </div>
          <Separator className="my-1" />
        </>
      }
    />
  );
}

export default UserMenu;
