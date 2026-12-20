import { useMemo } from 'react';
import { usePage } from '@inertiajs/react';
import type { NavItemDto, ShellProps } from '@/types/generated';

/**
 * Typed access to the shared shell props every Inertia response carries.
 *
 * Must be called from a React component so the active Inertia page is
 * available.
 */
export function useShell() {
  const page = usePage<ShellProps>();

  return useMemo(() => {
    const shell = page.props;

    const user = shell.auth;
    const activeAccount = shell.activeAccount;
    const accounts = shell.accounts;

    /** Organization and invitation UI is hidden in `personal_only` mode. */
    const showAccountSwitcher = shell.accountMode !== 'personal_only';

    /** Navigation entries in ascending `order`, ties broken by `id`. */
    const sortedNavigation: NavItemDto[] = [...shell.navigation].sort(
      (left, right) => left.order - right.order || left.id.localeCompare(right.id),
    );

    /** Platform admin navigation entries, kept strictly separate from `navigation`. */
    const adminNavigation: NavItemDto[] = [...(shell.adminNavigation ?? [])].sort(
      (left, right) => left.order - right.order || left.id.localeCompare(right.id),
    );

    const flash = shell.flash;

    function hasPermission(key: string): boolean {
      const permissions = shell.auth?.permissions ?? [];
      return permissions.some((held) => held === key || held === '*');
    }

    function hasModule(id: string): boolean {
      return shell.installedModules.includes(id);
    }

    return {
      page,
      shell,
      user,
      activeAccount,
      accounts,
      showAccountSwitcher,
      sortedNavigation,
      adminNavigation,
      flash,
      hasPermission,
      hasModule,
    };
  }, [page]);
}
