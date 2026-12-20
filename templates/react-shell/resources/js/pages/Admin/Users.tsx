import { useEffect, useState } from 'react';
import { Head, Link, router } from '@inertiajs/react';
import {
  CheckCircle2,
  ChevronLeft,
  ChevronRight,
  Search,
  ShieldBan,
  ShieldCheck,
  Users as UsersIcon,
} from 'lucide-react';
import {
  Badge,
  Button,
  Card,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
  Input,
  Label,
  Switch,
  Table,
} from '@/components/ui';
import AppLayout from '@/layouts/AppLayout';
import { useI18n } from '@/hooks/useI18n';
import type { AdminUserDto, AdminUsersPageProps } from '@/types/admin';

export default function Users(props: AdminUsersPageProps) {
  const { t, formatDate, formatNumber } = useI18n();

  const [search, setSearch] = useState<string>(props.search ?? '');
  const [adminOnly, setAdminOnly] = useState<boolean>(props.adminOnly);

  useEffect(() => {
    setSearch(props.search ?? '');
  }, [props.search]);

  useEffect(() => {
    setAdminOnly(props.adminOnly);
  }, [props.adminOnly]);

  const hasPrev = props.pagination.page > 1;
  const hasNext = props.pagination.page < props.pagination.totalPages;

  const rangeStart =
    props.pagination.total === 0
      ? 0
      : (props.pagination.page - 1) * props.pagination.perPage + 1;

  const rangeEnd =
    props.pagination.total === 0
      ? 0
      : Math.min(props.pagination.page * props.pagination.perPage, props.pagination.total);

  function appliedQuery(page: number): Record<string, string> {
    const query: Record<string, string> = {};
    const term = (props.search ?? '').trim();
    if (term !== '') {
      query.search = term;
    }
    if (props.adminOnly) {
      query.adminOnly = 'true';
    }
    if (page > 1) {
      query.page = String(page);
    }
    return query;
  }

  function applyFilters(): void {
    const query: Record<string, string> = {};
    const term = search.trim();
    if (term !== '') {
      query.search = term;
    }
    if (adminOnly) {
      query.adminOnly = 'true';
    }
    router.get('/admin/users', query, { preserveScroll: true, preserveState: true });
  }

  function resetFilters(): void {
    setSearch('');
    setAdminOnly(false);
    router.get('/admin/users', {}, { preserveScroll: true, preserveState: true });
  }

  function goToPage(page: number): void {
    if (page < 1 || page > props.pagination.totalPages) {
      return;
    }
    router.get('/admin/users', appliedQuery(page), { preserveScroll: true, preserveState: true });
  }

  function userHref(user: AdminUserDto): string {
    return `/admin/users/${encodeURIComponent(user.id)}`;
  }

  return (
    <AppLayout>
      <Head title={t('admin.users.title')} />

      <div className="flex flex-col gap-6">
        <header className="grid gap-1">
          <h1 className="text-2xl font-semibold tracking-tight">{t('admin.users.title')}</h1>
          <p className="text-sm text-muted-foreground">{t('admin.users.description')}</p>
        </header>

        <Card>
          <CardHeader>
            <CardTitle as="h2">{t('admin.filter.heading')}</CardTitle>
          </CardHeader>
          <CardContent>
            <form
              className="flex flex-col gap-4 sm:flex-row sm:flex-wrap sm:items-end"
              noValidate
              onSubmit={(event) => {
                event.preventDefault();
                applyFilters();
              }}
            >
              <div className="grid min-w-0 flex-1 gap-2 sm:min-w-64">
                <Label htmlFor="users-search">{t('admin.users.search')}</Label>
                <Input
                  id="users-search"
                  value={search}
                  onChange={(event) => setSearch(event.target.value)}
                  type="search"
                  name="search"
                  placeholder={t('admin.users.searchPlaceholder')}
                  autoComplete="off"
                />
              </div>

              <div className="flex items-center gap-3 pb-1">
                <Switch id="users-admin-only" checked={adminOnly} onCheckedChange={setAdminOnly} />
                <Label htmlFor="users-admin-only">{t('admin.users.adminOnly')}</Label>
              </div>

              <div className="flex flex-wrap items-center gap-2">
                <Button type="submit">
                  <Search className="size-4" aria-hidden="true" />
                  {t('common.search')}
                </Button>
                <Button variant="outline" onClick={resetFilters}>
                  {t('admin.actions.reset')}
                </Button>
              </div>
            </form>
          </CardContent>
        </Card>

        <Card>
          <CardHeader className="flex flex-col gap-3 sm:flex-row sm:items-start sm:justify-between">
            <div className="grid gap-1.5">
              <CardTitle as="h2">{t('admin.users.caption')}</CardTitle>
              <CardDescription className="tabular-nums">
                {t('admin.pagination.total', { total: formatNumber(props.pagination.total) })}
              </CardDescription>
            </div>
            {props.adminOnly ? (
              <Badge variant="secondary">
                <ShieldCheck className="size-3.5 shrink-0" aria-hidden="true" />
                {t('admin.users.adminOnlyBadge')}
              </Badge>
            ) : null}
          </CardHeader>

          <CardContent className="grid gap-4">
            {props.users.length === 0 ? (
              <div className="flex flex-col items-center gap-2 rounded-lg border border-dashed border-border px-6 py-10 text-center">
                <UsersIcon className="size-6 text-muted-foreground" aria-hidden="true" />
                <p className="text-sm font-medium">{t('admin.users.empty')}</p>
                <p className="text-sm text-muted-foreground">{t('admin.users.emptyHint')}</p>
              </div>
            ) : (
              <Table caption={t('admin.users.caption')}>
                <thead>
                  <tr>
                    <th scope="col">{t('admin.users.name')}</th>
                    <th scope="col">{t('admin.users.email')}</th>
                    <th scope="col">{t('admin.users.platformAdmin')}</th>
                    <th scope="col">
                      <span className="block text-end">{t('admin.users.accounts')}</span>
                    </th>
                    <th scope="col">{t('admin.users.createdAt')}</th>
                    <th scope="col">
                      <span className="sr-only">{t('common.actions')}</span>
                    </th>
                  </tr>
                </thead>
                <tbody>
                  {props.users.map((user) => (
                    <tr key={user.id}>
                      <td>
                        <div className="flex flex-wrap items-center gap-2">
                          <Link
                            href={userHref(user)}
                            className="font-medium text-primary underline-offset-4 hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
                          >
                            {user.name}
                          </Link>
                          {user.anonymizedAt ? (
                            <Badge variant="outline">
                              <ShieldBan className="size-3.5 shrink-0" aria-hidden="true" />
                              {t('admin.users.anonymized')}
                            </Badge>
                          ) : null}
                        </div>
                      </td>
                      <td>
                        <div className="flex flex-wrap items-center gap-2">
                          <span className="break-all text-muted-foreground">{user.email}</span>
                          {user.emailVerifiedAt ? (
                            <Badge
                              variant="success"
                              title={formatDate(user.emailVerifiedAt)}
                            >
                              <CheckCircle2 className="size-3.5 shrink-0" aria-hidden="true" />
                              {t('admin.users.verified')}
                            </Badge>
                          ) : null}
                        </div>
                      </td>
                      <td>
                        {user.isPlatformAdmin ? (
                          <Badge variant="secondary">
                            <ShieldCheck className="size-3.5 shrink-0" aria-hidden="true" />
                            {t('admin.users.platformAdmin')}
                          </Badge>
                        ) : (
                          <span className="text-muted-foreground">{t('admin.dash')}</span>
                        )}
                      </td>
                      <td className="text-end tabular-nums">{formatNumber(user.accountCount)}</td>
                      <td className="whitespace-nowrap tabular-nums">
                        {formatDate(user.createdAt) || t('admin.dash')}
                      </td>
                      <td className="text-end">
                        <Link
                          href={userHref(user)}
                          className="inline-flex min-h-10 items-center justify-center gap-2 whitespace-nowrap rounded-md border border-input bg-background px-3 py-1.5 text-sm font-medium text-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
                        >
                          {t('admin.actions.view')}
                          <span className="sr-only">{user.name}</span>
                        </Link>
                      </td>
                    </tr>
                  ))}
                </tbody>
              </Table>
            )}

            {props.pagination.total > 0 ? (
              <nav
                className="flex flex-wrap items-center justify-between gap-3"
                aria-label={t('admin.pagination.label')}
              >
                <p className="text-sm text-muted-foreground tabular-nums">
                  {t('admin.pagination.range', {
                    from: formatNumber(rangeStart),
                    to: formatNumber(rangeEnd),
                    total: formatNumber(props.pagination.total),
                  })}
                </p>
                <div className="flex items-center gap-2">
                  <Button
                    variant="outline"
                    size="sm"
                    disabled={!hasPrev}
                    aria-label={t('admin.pagination.previous')}
                    onClick={() => goToPage(props.pagination.page - 1)}
                  >
                    <ChevronLeft className="size-4" aria-hidden="true" />
                    {t('common.previous')}
                  </Button>
                  <span className="text-sm text-muted-foreground tabular-nums">
                    {t('common.pageOf', {
                      current: props.pagination.page,
                      last: props.pagination.totalPages,
                    })}
                  </span>
                  <Button
                    variant="outline"
                    size="sm"
                    disabled={!hasNext}
                    aria-label={t('admin.pagination.next')}
                    onClick={() => goToPage(props.pagination.page + 1)}
                  >
                    {t('common.next')}
                    <ChevronRight className="size-4" aria-hidden="true" />
                  </Button>
                </div>
              </nav>
            ) : null}
          </CardContent>
        </Card>
      </div>
    </AppLayout>
  );
}
