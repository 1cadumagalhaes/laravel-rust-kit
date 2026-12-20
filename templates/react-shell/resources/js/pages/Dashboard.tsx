import { Head, Link } from '@inertiajs/react';
import {
  ArrowRight,
  Building2,
  CircleAlert,
  CircleCheck,
  CreditCard,
  Info,
  ShieldCheck,
  TriangleAlert,
  UserRound,
  Users,
  type LucideIcon,
} from 'lucide-react';
import { Alert, AlertDescription, AlertTitle } from '@/components/ui';
import { useI18n } from '@/hooks/useI18n';
import { useShell } from '@/hooks/useShell';
import AppLayout from '@/layouts/AppLayout';
import { cn } from '@/lib/utils';
import type { AccountRole, FlashLevel } from '@/types/generated';
import type { DashboardAnnouncementDto, DashboardPageProps } from '@/types/pages';

interface AnnouncementAppearance {
  variant: 'info' | 'success' | 'warning' | 'destructive';
  icon: LucideIcon;
  labelKey: string;
  iconClass: string;
}

interface AnnouncementView extends DashboardAnnouncementDto {
  appearance: AnnouncementAppearance;
  publishedLabel: string;
}

interface DestinationCard {
  href: string;
  title: string;
  description: string;
  icon: LucideIcon;
}

interface PrimaryAction {
  href: string;
  label: string;
  icon: LucideIcon;
}

const ANNOUNCEMENT_APPEARANCE: Record<FlashLevel, AnnouncementAppearance> = {
  info: {
    variant: 'info',
    icon: Info,
    labelKey: 'flash.info',
    iconClass: 'text-info',
  },
  success: {
    variant: 'success',
    icon: CircleCheck,
    labelKey: 'flash.success',
    iconClass: 'text-success',
  },
  warning: {
    variant: 'warning',
    icon: TriangleAlert,
    labelKey: 'flash.warning',
    iconClass: 'text-warning',
  },
  error: {
    variant: 'destructive',
    icon: CircleAlert,
    labelKey: 'flash.error',
    iconClass: 'text-destructive',
  },
};

const primaryLinkClass =
  'inline-flex min-h-10 items-center justify-center gap-2 self-start whitespace-nowrap rounded-md bg-primary px-4 py-2 text-sm font-medium text-primary-foreground transition-colors hover:bg-primary/90 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background';

const announcementLinkClass =
  'inline-flex min-h-10 items-center text-sm font-medium text-primary underline-offset-4 hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background';

const destinationLinkClass =
  'group flex h-full min-h-24 items-start gap-3 rounded-xl border border-border bg-card p-4 transition-colors hover:bg-accent/40 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background';

function normalizeNavPath(href: string): string {
  return href.split('?')[0]?.replace(/\/+$/, '') ?? '';
}

export default function Dashboard({
  announcements,
  canAccessBilling,
  canAccessOrganizationSettings,
}: DashboardPageProps) {
  const { shell, user, activeAccount, hasModule, hasPermission, sortedNavigation } = useShell();
  const { t, formatDate } = useI18n();

  const accountKindLabel =
    activeAccount?.kind === 'organization' ? t('account.organization') : t('account.personal');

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

  const views: AnnouncementView[] = (announcements ?? []).map((announcement) => ({
    ...announcement,
    appearance: ANNOUNCEMENT_APPEARANCE[announcement.level],
    publishedLabel: formatDate(announcement.publishedAt),
  }));

  const needsAction = views.filter((view) => view.actionHref && view.actionLabel);
  const informational = views.filter((view) => !(view.actionHref && view.actionLabel));
  const announcementViews: AnnouncementView[] = [...needsAction, ...informational];

  const primaryAction: PrimaryAction = canAccessBilling
    ? {
        href: '/billing/plans',
        label: t('dashboard.action.billing'),
        icon: CreditCard,
      }
    : canAccessOrganizationSettings && shell.accountMode !== 'personal_only'
      ? {
          href: '/organizations/settings',
          label: t('dashboard.action.organization'),
          icon: Building2,
        }
      : {
          href: '/settings/profile',
          label: t('dashboard.action.profile'),
          icon: UserRound,
        };

  const canAccessMembers =
    shell.accountMode !== 'personal_only' &&
    hasModule('tenancy') &&
    (hasPermission('tenancy.members.read') ||
      sortedNavigation.some((item) => {
        const path = normalizeNavPath(item.href);
        return path === '/settings/members' || path === '/organizations/members';
      }));

  const canAccessSecurity =
    hasModule('auth') &&
    (hasPermission('auth.sessions.manage') ||
      sortedNavigation.some((item) => normalizeNavPath(item.href) === '/settings/security'));

  const showOrganizationSettings =
    canAccessOrganizationSettings === true && shell.accountMode !== 'personal_only';

  const destinations: DestinationCard[] = [];
  if (showOrganizationSettings) {
    destinations.push({
      href: '/organizations/settings',
      title: t('org.settings.title'),
      description: t('org.settings.description'),
      icon: Building2,
    });
  }
  if (canAccessMembers) {
    destinations.push({
      href: '/settings/members',
      title: t('org.members.title'),
      description: t('org.members.description'),
      icon: Users,
    });
  }
  if (canAccessBilling) {
    destinations.push({
      href: '/billing',
      title: t('billing.overview.title'),
      description: t('billing.overview.description'),
      icon: CreditCard,
    });
  }
  if (canAccessSecurity) {
    destinations.push({
      href: '/settings/security',
      title: t('nav.security'),
      description: t('settings.security.description'),
      icon: ShieldCheck,
    });
  }

  const PrimaryIcon = primaryAction.icon;

  return (
    <AppLayout>
      <Head title={t('nav.dashboard')} />
      <div className="grid gap-6">
        <header className="flex flex-wrap items-start justify-between gap-4">
          <div className="grid gap-1">
            <h1 className="text-2xl font-semibold tracking-tight text-foreground">
              {user ? t('dashboard.welcome', { name: user.name }) : t('nav.dashboard')}
            </h1>
            {activeAccount ? (
              <p className="text-sm text-muted-foreground">
                {activeAccount.name}
                <span aria-hidden="true"> · </span>
                {roleLabel(activeAccount.role)}
              </p>
            ) : null}
          </div>
          <Link href={primaryAction.href} className={primaryLinkClass}>
            <PrimaryIcon className="size-4" aria-hidden="true" />
            {primaryAction.label}
          </Link>
        </header>

        {announcementViews.length > 0 ? (
          <section
            aria-labelledby="dashboard-announcements-heading"
            className="grid gap-3"
          >
            <h2
              id="dashboard-announcements-heading"
              className="text-sm font-semibold tracking-tight text-foreground"
            >
              {t('dashboard.announcements')}
            </h2>
            {announcementViews.map((announcement) => {
              const AnnouncementIcon = announcement.appearance.icon;
              const hasAction = Boolean(announcement.actionHref && announcement.actionLabel);
              return (
                <Alert key={announcement.id} variant={announcement.appearance.variant}>
                  <AnnouncementIcon
                    className={cn(
                      'mt-0.5 size-5 shrink-0',
                      announcement.appearance.iconClass,
                    )}
                    aria-hidden="true"
                  />
                  <div className="grid flex-1 gap-1.5">
                    <div className="flex flex-wrap items-center gap-2">
                      <AlertTitle>{announcement.title}</AlertTitle>
                      <span className="text-xs font-medium text-muted-foreground">
                        {t(announcement.appearance.labelKey)}
                      </span>
                      {announcement.publishedLabel ? (
                        <time
                          dateTime={announcement.publishedAt ?? undefined}
                          className="text-xs text-muted-foreground tabular-nums"
                        >
                          {announcement.publishedLabel}
                        </time>
                      ) : null}
                    </div>
                    <AlertDescription className="text-foreground/90">
                      {announcement.body}
                    </AlertDescription>
                    {hasAction ? (
                      <div>
                        <Link
                          href={announcement.actionHref ?? '/'}
                          className={announcementLinkClass}
                        >
                          {announcement.actionLabel}
                        </Link>
                      </div>
                    ) : null}
                  </div>
                </Alert>
              );
            })}
          </section>
        ) : null}

        {destinations.length > 0 ? (
          <section aria-labelledby="dashboard-next-steps-heading" className="grid gap-3">
            <h2
              id="dashboard-next-steps-heading"
              className="text-sm font-semibold tracking-tight text-foreground"
            >
              {t('dashboard.nextSteps')}
            </h2>
            <ul className="grid gap-3 sm:grid-cols-2">
              {destinations.map((card) => {
                const CardIcon = card.icon;
                return (
                  <li key={card.href}>
                    <Link href={card.href} className={destinationLinkClass}>
                      <span
                        className="flex size-9 shrink-0 items-center justify-center rounded-lg bg-primary/10 text-primary"
                        aria-hidden="true"
                      >
                        <CardIcon className="size-4" />
                      </span>
                      <span className="grid min-w-0 flex-1 gap-1">
                        <span className="text-sm font-semibold text-foreground">
                          {card.title}
                        </span>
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
        ) : null}

        {activeAccount || shell.installedModules.length > 0 ? (
          <dl className="flex flex-wrap gap-x-6 gap-y-2 border-t border-border/60 pt-4 text-xs text-muted-foreground">
            {activeAccount ? (
              <div className="flex items-center gap-1.5">
                <dt>{t('dashboard.meta.slug')}</dt>
                <dd className="font-medium text-foreground">
                  <code className="tabular-nums">{activeAccount.slug}</code>
                </dd>
              </div>
            ) : null}
            {activeAccount ? (
              <div className="flex items-center gap-1.5">
                <dt>{t('dashboard.meta.kind')}</dt>
                <dd className="font-medium text-foreground">{accountKindLabel}</dd>
              </div>
            ) : null}
            {activeAccount ? (
              <div className="flex items-center gap-1.5">
                <dt>{t('dashboard.meta.role')}</dt>
                <dd className="font-medium text-foreground">{roleLabel(activeAccount.role)}</dd>
              </div>
            ) : null}
            {shell.installedModules.length > 0 ? (
              <div className="flex items-center gap-1.5">
                <dt>{t('dashboard.meta.modules')}</dt>
                <dd className="font-medium text-foreground">
                  {shell.installedModules.join(', ')}
                </dd>
              </div>
            ) : null}
          </dl>
        ) : null}
      </div>
    </AppLayout>
  );
}
