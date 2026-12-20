import { computed } from 'vue';
import { usePage } from '@inertiajs/vue3';
import type { NavItemDto, ShellProps } from '@/types/generated';

/**
 * Typed access to the shared shell props every Inertia response carries.
 *
 * Must be called from a component setup (or another composable) so the active
 * Inertia page is available.
 */
export function useShell() {
  const page = usePage<ShellProps>();

  const shell = computed<ShellProps>(() => page.props);

  const user = computed(() => shell.value.auth);
  const activeAccount = computed(() => shell.value.activeAccount);
  const accounts = computed(() => shell.value.accounts);

  /** Organization and invitation UI is hidden in `personal_only` mode. */
  const showAccountSwitcher = computed(() => shell.value.accountMode !== 'personal_only');

  /** Navigation entries in ascending `order`, ties broken by `id`. */
  const sortedNavigation = computed<NavItemDto[]>(() =>
    [...shell.value.navigation].sort(
      (left, right) => left.order - right.order || left.id.localeCompare(right.id),
    ),
  );

  /** Platform admin navigation entries, kept strictly separate from `navigation`. */
  const adminNavigation = computed<NavItemDto[]>(() =>
    [...(shell.value.adminNavigation ?? [])].sort(
      (left, right) => left.order - right.order || left.id.localeCompare(right.id),
    ),
  );

  const flash = computed(() => shell.value.flash);

  function hasPermission(key: string): boolean {
    const permissions = shell.value.auth?.permissions ?? [];
    return permissions.some((held) => held === key || held === '*');
  }

  function hasModule(id: string): boolean {
    return shell.value.installedModules.includes(id);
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
}
