import { usePage } from '@inertiajs/svelte';
import type { AuthUserDto, ActiveAccountDto, FlashMessageDto, NavItemDto, ShellProps } from '@/types/generated';

/**
 * Typed access to the shared shell props every Inertia response carries.
 *
 * The returned object exposes reactive getters backed by Inertia's rune-based
 * `page` store, so read them through the object (`shell.user`, `shell.url`,
 * …) inside templates and `$derived` expressions.
 */
export function useShell() {
  const page = usePage();

  function readProps(): ShellProps {
    return page.props as ShellProps;
  }

  function sortedNavigation(): NavItemDto[] {
    return [...readProps().navigation].sort(
      (left, right) => left.order - right.order || left.id.localeCompare(right.id),
    );
  }

  /** Platform admin navigation entries, kept strictly separate from `navigation`. */
  function adminNavigation(): NavItemDto[] {
    return [...(readProps().adminNavigation ?? [])].sort(
      (left, right) => left.order - right.order || left.id.localeCompare(right.id),
    );
  }

  function hasPermission(key: string): boolean {
    const permissions = readProps().auth?.permissions ?? [];
    return permissions.some((held) => held === key || held === '*');
  }

  function hasModule(id: string): boolean {
    return readProps().installedModules.includes(id);
  }

  return {
    page,
    get props(): ShellProps {
      return readProps();
    },
    get url(): string {
      return page.url || '/';
    },
    get user(): AuthUserDto | null {
      return readProps().auth;
    },
    get activeAccount(): ActiveAccountDto | null {
      return readProps().activeAccount;
    },
    get accounts(): ActiveAccountDto[] {
      return readProps().accounts;
    },
    /** Organization and invitation UI is hidden in `personal_only` mode. */
    get showAccountSwitcher(): boolean {
      return readProps().accountMode !== 'personal_only';
    },
    /** Navigation entries in ascending `order`, ties broken by `id`. */
    get sortedNavigation(): NavItemDto[] {
      return sortedNavigation();
    },
    get adminNavigation(): NavItemDto[] {
      return adminNavigation();
    },
    get flash(): FlashMessageDto | null {
      return readProps().flash;
    },
    hasPermission,
    hasModule,
  };
}
