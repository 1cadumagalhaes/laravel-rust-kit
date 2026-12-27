import { Head, Link } from '@inertiajs/react';
import type { LucideIcon } from 'lucide-react';
import {
  ArrowRight,
  Building2,
  CreditCard,
  Flag,
  FlaskConical,
  Inbox,
  ListChecks,
  Mail,
  ScrollText,
  TriangleAlert,
  Users,
} from 'lucide-react';
import {
  Alert,
  AlertDescription,
  Card,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
  Table,
} from '@/components/ui';
import AppLayout from '@/layouts/AppLayout';
import { useI18n } from '@/hooks/useI18n';
import type { AdminDashboardPageProps } from '@/types/admin';

interface KpiCard {
  id: string;
  label: string;
  value: number | null;
  icon: LucideIcon;
  href: string;
}

interface DestinationCard {
  href: string;
  title: string;
  description: string;
  icon: LucideIcon;
}

const LINK_CLASS =
  'inline-flex min-h-10 items-center justify-center gap-2 rounded-md border border-input bg-background px-4 text-sm font-medium text-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background';

export default function Dashboard(props: AdminDashboardPageProps) {
  const { t, formatDate, formatNumber } = useI18n();

  const kpis: KpiCard[] = [
    {
      id: 'users',
      label: t('admin.dashboard.users'),
      value: props.usersCount,
      icon: Users,
      href: '/admin/users',
    },
    {
      id: 'accounts',
      label: t('admin.dashboard.accounts'),
      value: props.accountsCount,
      icon: Building2,
      href: '/admin/accounts',
    },
    {
      id: 'subscriptions',
      label: t('admin.dashboard.activeSubscriptions'),
      value: props.billingAvailable ? props.activeSubscriptionsCount : null,
      icon: CreditCard,
      href: '/admin/billing',
    },
    {
      id: 'flags',
      label: t('admin.dashboard.flags'),
      value: props.flagsCount,
      icon: Flag,
      href: '/admin/flags',
    },
    {
      id: 'experiments',
      label: t('admin.dashboard.experiments'),
      value: props.experimentsCount,
      icon: FlaskConical,
      href: '/admin/flags',
    },
    {
      id: 'pending-jobs',
      label: t('admin.dashboard.pendingJobs'),
      value: props.jobsAvailable ? props.pendingJobsCount : null,
      icon: ListChecks,
      href: '/admin/jobs',
    },
    {
      id: 'failed-jobs',
      label: t('admin.dashboard.failedJobs'),
      value: props.failedJobsAvailable ? props.failedJobsCount : null,
      icon: TriangleAlert,
      href: '/admin/jobs',
    },
    {
      id: 'audit',
      label: t('admin.dashboard.auditEvents'),
      value: props.auditEventsCount,
      icon: ScrollText,
      href: '/admin/audit',
    },
  ];

  const destinations: DestinationCard[] = [
    {
      href: '/admin/users',
      title: t('admin.nav.users'),
      description: t('admin.dashboard.links.usersDesc'),
      icon: Users,
    },
    {
      href: '/admin/accounts',
      title: t('admin.nav.accounts'),
      description: t('admin.dashboard.links.accountsDesc'),
      icon: Building2,
    },
    {
      href: '/admin/billing',
      title: t('admin.nav.billing'),
      description: t('admin.dashboard.links.billingDesc'),
      icon: CreditCard,
    },
    {
      href: '/admin/flags',
      title: t('admin.nav.flags'),
      description: t('admin.dashboard.links.flagsDesc'),
      icon: Flag,
    },
    {
      href: '/admin/audit',
      title: t('admin.nav.audit'),
      description: t('admin.dashboard.links.auditDesc'),
      icon: ScrollText,
    },
    {
      href: '/admin/jobs',
      title: t('admin.nav.jobs'),
      description: t('admin.dashboard.links.jobsDesc'),
      icon: ListChecks,
    },
    {
      href: '/admin/leads',
      title: t('admin.nav.leads'),
      description: t('admin.dashboard.links.leadsDesc'),
      icon: Inbox,
    },
    {
      href: '/admin/mail',
      title: t('admin.nav.mail'),
      description: t('admin.dashboard.links.mailDesc'),
      icon: Mail,
    },
  ];

  const unavailableHints: string[] = [];
  if (!props.billingAvailable) {
    unavailableHints.push(t('admin.dashboard.billingUnavailable'));
  }
  if (!props.jobsAvailable || !props.failedJobsAvailable) {
    unavailableHints.push(t('admin.dashboard.jobsUnavailable'));
  }

  return (
    <AppLayout>
      <Head title={t('admin.dashboard.title')} />

      <div className="flex flex-col gap-6">
        <header className="grid gap-1">
          <h1 className="text-2xl font-semibold tracking-tight">{t('admin.dashboard.title')}</h1>
          <p className="text-sm text-muted-foreground">{t('admin.dashboard.description')}</p>
        </header>

        {unavailableHints.map((hint) => (
          <Alert key={hint} variant="warning" role="status">
            <TriangleAlert className="mt-0.5 size-5 shrink-0 text-warning" aria-hidden="true" />
            <AlertDescription className="text-foreground/90">{hint}</AlertDescription>
          </Alert>
        ))}

        <section className="grid gap-4 sm:grid-cols-2 lg:grid-cols-4" aria-label="Admin summary">
          {kpis.map((kpi) => {
            const Icon = kpi.icon;
            return (
              <Link
                key={kpi.id}
                href={kpi.href}
                className="group block rounded-xl focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
              >
                <Card className="h-full transition-colors group-hover:bg-accent/40">
                  <CardHeader className="gap-2">
                    <CardDescription className="flex items-center gap-2">
                      <Icon className="size-4 shrink-0" aria-hidden="true" />
                      {kpi.label}
                    </CardDescription>
                    <CardTitle as="h2" className="text-2xl tabular-nums">
                      {kpi.value === null ? t('admin.dash') : formatNumber(kpi.value)}
                    </CardTitle>
                  </CardHeader>
                  <CardContent>
                    {kpi.value === null ? (
                      <p className="text-xs text-muted-foreground">{t('admin.unavailable')}</p>
                    ) : (
                      <p className="text-xs font-medium text-primary">{t('admin.actions.view')}</p>
                    )}
                  </CardContent>
                </Card>
              </Link>
            );
          })}
        </section>

        <section aria-labelledby="admin-quick-links-heading" className="grid gap-3">
          <h2
            id="admin-quick-links-heading"
            className="text-sm font-semibold tracking-tight text-foreground"
          >
            {t('admin.dashboard.quickLinks')}
          </h2>
          <ul className="grid gap-3 sm:grid-cols-2 lg:grid-cols-3">
            {destinations.map((card) => {
              const Icon = card.icon;
              return (
                <li key={card.href}>
                  <Link
                    href={card.href}
                    className="group flex h-full min-h-24 items-start gap-3 rounded-xl border border-border bg-card p-4 transition-colors hover:bg-accent/40 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
                  >
                    <span
                      className="flex size-9 shrink-0 items-center justify-center rounded-lg bg-primary/10 text-primary"
                      aria-hidden="true"
                    >
                      <Icon className="size-4" />
                    </span>
                    <span className="grid min-w-0 flex-1 gap-1">
                      <span className="text-sm font-semibold text-foreground">{card.title}</span>
                      <span className="text-sm leading-snug text-muted-foreground">
                        {card.description}
                      </span>
                    </span>
                    <ArrowRight
                      className="mt-0.5 size-4 shrink-0 text-muted-foreground transition-transform group-hover:translate-x-0.5"
                      aria-hidden="true"
                    />
                  </Link>
                </li>
              );
            })}
          </ul>
        </section>

        <Card>
          <CardHeader className="flex flex-col gap-3 sm:flex-row sm:items-start sm:justify-between">
            <div className="grid gap-1.5">
              <CardTitle as="h2">{t('admin.dashboard.recentAudit')}</CardTitle>
              <CardDescription>{t('admin.audit.description')}</CardDescription>
            </div>
            <Link href="/admin/audit" className={LINK_CLASS}>
              <ScrollText className="size-4" aria-hidden="true" />
              {t('admin.dashboard.viewAllAudit')}
            </Link>
          </CardHeader>
          <CardContent>
            {props.recentAuditEvents.length === 0 ? (
              <div className="flex flex-col items-center gap-2 rounded-lg border border-dashed border-border px-6 py-10 text-center">
                <ScrollText className="size-6 text-muted-foreground" aria-hidden="true" />
                <p className="text-sm font-medium">{t('admin.audit.emptyRecent')}</p>
              </div>
            ) : (
              <Table caption={t('admin.dashboard.recentAudit')}>
                <thead>
                  <tr>
                    <th scope="col">{t('admin.audit.occurredAt')}</th>
                    <th scope="col">{t('admin.audit.action')}</th>
                    <th scope="col">{t('admin.audit.actor')}</th>
                    <th scope="col">{t('admin.audit.account')}</th>
                    <th scope="col">{t('admin.audit.target')}</th>
                  </tr>
                </thead>
                <tbody>
                  {props.recentAuditEvents.map((event) => (
                    <tr key={event.id}>
                      <td className="whitespace-nowrap tabular-nums">
                        {formatDate(event.occurredAt) || t('admin.dash')}
                      </td>
                      <td>
                        <code className="font-mono text-xs">{event.action}</code>
                      </td>
                      <td>
                        {event.actorId ? (
                          <code className="font-mono text-xs">{event.actorId}</code>
                        ) : (
                          <span className="text-muted-foreground">{t('admin.dash')}</span>
                        )}
                      </td>
                      <td>
                        {event.accountId ? (
                          <code className="font-mono text-xs">{event.accountId}</code>
                        ) : (
                          <span className="text-muted-foreground">{t('admin.dash')}</span>
                        )}
                      </td>
                      <td>
                        {event.targetType || event.targetId ? (
                          <span className="flex flex-col gap-0.5">
                            {event.targetType ? (
                              <span className="text-xs text-muted-foreground">
                                {event.targetType}
                              </span>
                            ) : null}
                            {event.targetId ? (
                              <code className="font-mono text-xs">{event.targetId}</code>
                            ) : null}
                          </span>
                        ) : (
                          <span className="text-muted-foreground">{t('admin.dash')}</span>
                        )}
                      </td>
                    </tr>
                  ))}
                </tbody>
              </Table>
            )}
          </CardContent>
        </Card>
      </div>
    </AppLayout>
  );
}
