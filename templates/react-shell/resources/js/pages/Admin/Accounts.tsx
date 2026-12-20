import { useEffect, useState } from 'react';
import { Head, router } from '@inertiajs/react';
import { Building2, ChevronLeft, ChevronRight, Search } from 'lucide-react';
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
  Select,
  Table,
  type SelectOption,
} from '@/components/ui';
import AppLayout from '@/layouts/AppLayout';
import { useI18n } from '@/hooks/useI18n';
import type { AdminAccountsPageProps } from '@/types/admin';

const ALL_KINDS = '__all__';

export default function Accounts(props: AdminAccountsPageProps) {
  const { t, formatDate, formatNumber } = useI18n();

  const [search, setSearch] = useState<string>(props.search ?? '');
  const [kindFilter, setKindFilter] = useState<string>(props.kind ?? ALL_KINDS);

  useEffect(() => {
    setSearch(props.search ?? '');
  }, [props.search]);

  useEffect(() => {
    setKindFilter(props.kind ?? ALL_KINDS);
  }, [props.kind]);

  const kindOptions: SelectOption[] = [
    { value: ALL_KINDS, label: t('admin.filter.allKinds') },
    { value: 'personal', label: t('admin.kind.personal') },
    { value: 'organization', label: t('admin.kind.organization') },
  ];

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
    if (props.kind !== null && props.kind !== '') {
      query.kind = props.kind;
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
    if (kindFilter !== ALL_KINDS) {
      query.kind = kindFilter;
    }
    router.get('/admin/accounts', query, { preserveScroll: true, preserveState: true });
  }

  function resetFilters(): void {
    setSearch('');
    setKindFilter(ALL_KINDS);
    router.get('/admin/accounts', {}, { preserveScroll: true, preserveState: true });
  }

  function goToPage(page: number): void {
    if (page < 1 || page > props.pagination.totalPages) {
      return;
    }
    router.get('/admin/accounts', appliedQuery(page), {
      preserveScroll: true,
      preserveState: true,
    });
  }

  function kindLabel(kind: string): string {
    if (kind === 'personal' || kind === 'organization') {
      return t(`admin.kind.${kind}`);
    }
    return kind;
  }

  function kindVariant(kind: string): 'secondary' | 'outline' {
    return kind === 'organization' ? 'secondary' : 'outline';
  }

  return (
    <AppLayout>
      <Head title={t('admin.accounts.title')} />

      <div className="flex flex-col gap-6">
        <header className="grid gap-1">
          <h1 className="text-2xl font-semibold tracking-tight">{t('admin.accounts.title')}</h1>
          <p className="text-sm text-muted-foreground">{t('admin.accounts.description')}</p>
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
                <Label htmlFor="accounts-search">{t('admin.accounts.search')}</Label>
                <Input
                  id="accounts-search"
                  value={search}
                  onChange={(event) => setSearch(event.target.value)}
                  type="search"
                  name="search"
                  placeholder={t('admin.accounts.searchPlaceholder')}
                  autoComplete="off"
                />
              </div>

              <div className="grid gap-2 sm:w-52">
                <Label htmlFor="accounts-kind">{t('admin.accounts.kind')}</Label>
                <Select
                  id="accounts-kind"
                  value={kindFilter}
                  onValueChange={setKindFilter}
                  name="kind"
                  options={kindOptions}
                  ariaLabel={t('admin.accounts.kind')}
                />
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
              <CardTitle as="h2">{t('admin.accounts.caption')}</CardTitle>
              <CardDescription className="tabular-nums">
                {t('admin.pagination.total', { total: formatNumber(props.pagination.total) })}
              </CardDescription>
            </div>
            {props.kind ? (
              <Badge variant="secondary">
                <Building2 className="size-3.5 shrink-0" aria-hidden="true" />
                {kindLabel(props.kind)}
              </Badge>
            ) : null}
          </CardHeader>

          <CardContent className="grid gap-4">
            {props.accounts.length === 0 ? (
              <div className="flex flex-col items-center gap-2 rounded-lg border border-dashed border-border px-6 py-10 text-center">
                <Building2 className="size-6 text-muted-foreground" aria-hidden="true" />
                <p className="text-sm font-medium">{t('admin.accounts.empty')}</p>
                <p className="text-sm text-muted-foreground">{t('admin.accounts.emptyHint')}</p>
              </div>
            ) : (
              <Table caption={t('admin.accounts.caption')}>
                <thead>
                  <tr>
                    <th scope="col">{t('admin.accounts.name')}</th>
                    <th scope="col">{t('admin.accounts.slug')}</th>
                    <th scope="col">{t('admin.accounts.kind')}</th>
                    <th scope="col">{t('admin.accounts.owner')}</th>
                    <th scope="col">
                      <span className="block text-end">{t('admin.accounts.members')}</span>
                    </th>
                    <th scope="col">{t('admin.accounts.createdAt')}</th>
                  </tr>
                </thead>
                <tbody>
                  {props.accounts.map((account) => (
                    <tr key={account.id}>
                      <td className="font-medium">{account.name}</td>
                      <td>
                        <code className="font-mono text-xs">{account.slug}</code>
                      </td>
                      <td>
                        <Badge variant={kindVariant(account.kind)}>
                          {kindLabel(account.kind)}
                        </Badge>
                      </td>
                      <td>
                        {account.ownerEmail ? (
                          <span className="break-all text-muted-foreground">
                            {account.ownerEmail}
                          </span>
                        ) : (
                          <span className="text-muted-foreground">{t('admin.dash')}</span>
                        )}
                      </td>
                      <td className="text-end tabular-nums">
                        {formatNumber(account.memberCount)}
                      </td>
                      <td className="whitespace-nowrap tabular-nums">
                        {formatDate(account.createdAt) || t('admin.dash')}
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
