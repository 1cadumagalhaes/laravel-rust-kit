import { useState } from 'react';
import { Head, Link, router } from '@inertiajs/react';
import {
  ArrowRight,
  Bell,
  Building2,
  CheckCircle2,
  Circle,
  CircleAlert,
  CircleCheck,
  CreditCard,
  Flag,
  FolderKanban,
  HardDrive,
  Info,
  ShieldCheck,
  Sparkles,
  TrendingUp,
  TriangleAlert,
  UserRound,
  Users,
  X,
  type LucideIcon,
} from 'lucide-react';
import {
  Alert,
  AlertDescription,
  AlertTitle,
  Badge,
  Button,
  Card,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
} from '@/components/ui';
import { AreaLineChart, type AreaLinePoint } from '@/components/charts/AreaLineChart';
import { BarBreakdownChart, type BarBreakdownItem } from '@/components/charts/BarBreakdownChart';
import { useI18n } from '@/hooks/useI18n';
import { useShell } from '@/hooks/useShell';
import { hasStoredPreset, hasStoredTheme } from '@/hooks/useTheme';
import AppLayout from '@/layouts/AppLayout';
import { cn } from '@/lib/utils';
import type { AccountRole, FlashLevel } from '@/types/generated';
import type {
  DashboardAnnouncementDto,
  DashboardPageProps,
  DashboardProviderBreakdownDto,
  DashboardRevenuePointDto,
} from '@/types/pages';

const ONBOARDING_DISMISSED_KEY = 'react-shell:dashboard-onboarding-dismissed';
const ONBOARDING_COMPLETED_KEY = 'react-shell:onboarding-completed';

const RANGE_OPTIONS = ['7d', '30d', '90d'] as const;

type DashboardRange = (typeof RANGE_OPTIONS)[number];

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

interface OnboardingStep {
  id: string;
  label: string;
  done: boolean;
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

function safeActionHref(raw: string | null | undefined): string | null {
  if (!raw) {
    return null;
  }
  const trimmed = raw.trim();
  if (
    trimmed === '' ||
    trimmed.includes('\\') ||
    trimmed.startsWith('//') ||
    (!trimmed.startsWith('/') &&
      !trimmed.startsWith('http://') &&
      !trimmed.startsWith('https://'))
  ) {
    return null;
  }
  try {
    const origin = typeof window !== 'undefined' ? window.location.origin : 'http://localhost';
    const parsed = new URL(trimmed, origin);
    if (parsed.protocol !== 'http:' && parsed.protocol !== 'https:') {
      return null;
    }
    if (trimmed.startsWith('/')) {
      return parsed.origin === origin
        ? `${parsed.pathname}${parsed.search}${parsed.hash}`
        : null;
    }
    if (parsed.origin === origin) {
      return `${parsed.pathname}${parsed.search}${parsed.hash}`;
    }
    return parsed.toString();
  } catch {
    return null;
  }
}

const destinationLinkClass =
  'group flex h-full min-h-20 items-start gap-3 rounded-xl border border-border bg-card p-4 transition-colors hover:bg-accent/40 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background';

const secondaryLinkClass =
  'inline-flex min-h-10 items-center gap-1.5 rounded-md border border-border bg-background px-3 text-xs font-medium text-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring';

function normalizeNavPath(href: string): string {
  return href.split('?')[0]?.replace(/\/+$/, '') ?? '';
}

function readLocalFlag(key: string): boolean {
  if (typeof window === 'undefined' || typeof window.localStorage === 'undefined') {
    return false;
  }
  try {
    return window.localStorage.getItem(key) === 'true';
  } catch {
    return false;
  }
}

function writeLocalFlag(key: string, value: boolean): void {
  if (typeof window === 'undefined' || typeof window.localStorage === 'undefined') {
    return;
  }
  try {
    if (value) {
      window.localStorage.setItem(key, 'true');
    } else {
      window.localStorage.removeItem(key);
    }
  } catch {
    /* Storage can be unavailable in private contexts. */
  }
}

function formatBytes(bytes: number): string {
  const safe = Number.isFinite(bytes) && bytes > 0 ? bytes : 0;
  if (safe < 1024) {
    return `${safe} B`;
  }
  const units = ['KB', 'MB', 'GB', 'TB'];
  let value = safe / 1024;
  let unitIdx = 0;
  while (value >= 1024 && unitIdx < units.length - 1) {
    value /= 1024;
    unitIdx += 1;
  }
  return `${value >= 10 ? value.toFixed(0) : value.toFixed(1)} ${units[unitIdx]}`;
}

function providerLabel(provider: string): string {
  switch (provider) {
    case 'stripe':
      return 'Stripe';
    case 'woovi':
      return 'Woovi';
    case 'polar':
      return 'Polar';
    case 'abacate_pay':
      return 'AbacatePay';
    default:
      return provider;
  }
}

export default function Dashboard({
  announcements,
  canAccessBilling,
  canAccessOrganizationSettings,
  metrics,
}: DashboardPageProps) {
  const {
    shell,
    user,
    activeAccount,
    accounts,
    hasModule,
    hasPermission,
    sortedNavigation,
    unreadNotificationsCount,
    activeFlags,
  } = useShell();
  const { t, formatDate, formatMoney, formatNumber } = useI18n();

  const [onboardingDismissed, setOnboardingDismissed] = useState(() =>
    readLocalFlag(ONBOARDING_DISMISSED_KEY),
  );
  const onboardingCompleted = readLocalFlag(ONBOARDING_COMPLETED_KEY);

  function dismissOnboarding(): void {
    setOnboardingDismissed(true);
    writeLocalFlag(ONBOARDING_DISMISSED_KEY, true);
  }

  function reopenOnboarding(): void {
    setOnboardingDismissed(false);
    writeLocalFlag(ONBOARDING_DISMISSED_KEY, false);
  }

  const isPersonalAccount = activeAccount?.kind === 'personal';

  const accountKindLabel = isPersonalAccount
    ? t('account.personal')
    : t('account.organization');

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

  const activeRange: DashboardRange =
    metrics?.range && RANGE_OPTIONS.includes(metrics.range as DashboardRange)
      ? (metrics.range as DashboardRange)
      : '30d';

  function changeRange(range: DashboardRange): void {
    router.get('/dashboard', { range }, { preserveState: true, preserveScroll: true });
  }

  const onboardingSteps: OnboardingStep[] = [
    {
      id: 'profile',
      label: t('dashboard.onboarding.steps.profile'),
      done: Boolean(user?.name?.trim()),
    },
    {
      id: 'workspace',
      label: t('dashboard.onboarding.steps.workspace'),
      done:
        activeAccount?.kind === 'organization' ||
        accounts.some((account) => account.kind === 'organization') ||
        onboardingCompleted,
    },
    {
      id: 'appearance',
      label: t('dashboard.onboarding.steps.appearance'),
      done: hasStoredTheme() || hasStoredPreset() || onboardingCompleted,
    },
    {
      id: 'project',
      label: t('dashboard.onboarding.steps.project'),
      done: (metrics?.totalProjects ?? 0) > 0,
    },
  ];

  const onboardingDoneCount = onboardingSteps.filter((step) => step.done).length;
  const onboardingProgressPct = Math.round(
    (onboardingDoneCount / onboardingSteps.length) * 100,
  );

  const views: AnnouncementView[] = (announcements ?? []).map((announcement) => ({
    ...announcement,
    appearance: ANNOUNCEMENT_APPEARANCE[announcement.level],
    publishedLabel: formatDate(announcement.publishedAt),
  }));

  const needsAction = views.filter((view) => view.actionHref && view.actionLabel);
  const informational = views.filter((view) => !(view.actionHref && view.actionLabel));
  const announcementViews: AnnouncementView[] = [...needsAction, ...informational];

  const canShowOrgSettings =
    Boolean(canAccessOrganizationSettings) &&
    shell.accountMode !== 'personal_only' &&
    !isPersonalAccount;

  const primaryAction: PrimaryAction = canAccessBilling
    ? {
        href: '/billing/plans',
        label: t('dashboard.action.billing'),
        icon: CreditCard,
      }
    : canShowOrgSettings
      ? {
          href: '/organizations/settings',
          label: t('dashboard.action.organization'),
          icon: Building2,
        }
      : {
          href: '/settings/profile',
          label: isPersonalAccount
            ? t('dashboard.personal.actionProfile')
            : t('dashboard.action.profile'),
          icon: UserRound,
        };

  const canAccessMembers =
    !isPersonalAccount &&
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

  const destinations: DestinationCard[] = [];
  if (isPersonalAccount) {
    destinations.push({
      href: '/settings/profile',
      title: t('dashboard.personal.settingsTitle'),
      description: t('dashboard.personal.settingsDescription'),
      icon: UserRound,
    });
  } else {
    if (canShowOrgSettings) {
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

  const revenueChartData: AreaLinePoint[] = (metrics?.revenueSeries ?? []).map(
    (point: DashboardRevenuePointDto) => ({
      label: point.label,
      value: point.revenueMinor,
      secondary: point.events,
    }),
  );

  const providerChartData: BarBreakdownItem[] = (metrics?.providerBreakdown ?? []).map(
    (entry: DashboardProviderBreakdownDto) => ({
      label: providerLabel(entry.provider),
      value: entry.revenueMinor,
      meta: `${entry.sharePct.toFixed(1)}% · ${entry.paymentsCount}`,
    }),
  );

  const hasNewMetricsFlag = Boolean(activeFlags['dashboard.new_metrics']);

  function formatMoneyValue(minorUnits: number): string {
    return formatMoney({ minorUnits, currency: metrics?.currency ?? 'BRL' });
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

          <div className="flex flex-wrap items-center gap-2">
            {onboardingDismissed ? (
              <button
                type="button"
                className="inline-flex min-h-10 items-center justify-center gap-1.5 rounded-md border border-border bg-background px-3 py-2 text-xs font-medium text-muted-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
                onClick={reopenOnboarding}
              >
                <Sparkles className="size-3.5" aria-hidden="true" />
                {t('dashboard.onboarding.reopen')}
              </button>
            ) : null}

            {metrics ? (
              <div
                role="group"
                aria-label={t('dashboard.range.label')}
                className="inline-flex rounded-lg border border-border bg-muted p-0.5"
              >
                {RANGE_OPTIONS.map((range) => (
                  <button
                    key={range}
                    type="button"
                    aria-pressed={activeRange === range}
                    className={cn(
                      'min-h-10 rounded-md px-3 text-xs font-medium transition-colors tabular-nums focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring',
                      activeRange === range
                        ? 'bg-background text-foreground shadow-sm'
                        : 'text-muted-foreground hover:text-foreground',
                    )}
                    onClick={() => changeRange(range)}
                  >
                    {t(`dashboard.range.${range}`)}
                  </button>
                ))}
              </div>
            ) : null}

            <Link href={primaryAction.href} className={primaryLinkClass}>
              <PrimaryIcon className="size-4" aria-hidden="true" />
              {primaryAction.label}
            </Link>
          </div>
        </header>

        {!onboardingDismissed ? (
          <Card className="border-primary/25 bg-primary/5">
            <CardHeader className="flex flex-row items-start justify-between gap-4 pb-3">
              <div className="grid gap-1">
                <div className="flex flex-wrap items-center gap-2">
                  <CardTitle as="h2" className="text-base">
                    {t('dashboard.onboarding.title')}
                  </CardTitle>
                  <Badge variant="secondary" className="tabular-nums">
                    {t('dashboard.onboarding.progress', {
                      done: onboardingDoneCount,
                      total: onboardingSteps.length,
                    })}
                  </Badge>
                </div>
                <CardDescription>{t('dashboard.onboarding.description')}</CardDescription>
              </div>

              <button
                type="button"
                className="-me-1 -mt-1 inline-flex min-h-10 min-w-10 shrink-0 items-center justify-center rounded-lg text-muted-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
                aria-label={t('dashboard.onboarding.dismiss')}
                onClick={dismissOnboarding}
              >
                <X className="size-4" aria-hidden="true" />
              </button>
            </CardHeader>

            <CardContent className="grid gap-4">
              <div
                className="h-2 w-full overflow-hidden rounded-full bg-background/80"
                aria-hidden="true"
              >
                <div
                  className="h-full rounded-full bg-primary transition-[width] duration-300 ease-out"
                  style={{ width: `${onboardingProgressPct}%` }}
                />
              </div>

              <ul className="grid gap-2 sm:grid-cols-2 lg:grid-cols-4">
                {onboardingSteps.map((step) => (
                  <li
                    key={step.id}
                    className="flex items-center gap-2 rounded-lg border border-border/80 bg-card px-3 py-2 text-xs"
                  >
                    {step.done ? (
                      <CheckCircle2 className="size-4 shrink-0 text-success" aria-hidden="true" />
                    ) : (
                      <Circle className="size-4 shrink-0 text-muted-foreground" aria-hidden="true" />
                    )}
                    <span
                      className={step.done ? 'font-medium text-foreground' : 'text-muted-foreground'}
                    >
                      {step.label}
                    </span>
                  </li>
                ))}
              </ul>

              <div className="flex flex-wrap items-center justify-end gap-2">
                <Button variant="ghost" size="sm" type="button" onClick={dismissOnboarding}>
                  {t('dashboard.onboarding.dismiss')}
                </Button>
                <Link
                  href="/onboarding"
                  className="inline-flex min-h-10 items-center justify-center gap-1.5 rounded-md bg-primary px-4 text-sm font-medium text-primary-foreground transition-colors hover:bg-primary/90 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
                >
                  {t('dashboard.onboarding.cta')}
                  <ArrowRight className="size-4" aria-hidden="true" />
                </Link>
              </div>
            </CardContent>
          </Card>
        ) : null}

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
              const safeHref = announcement.actionLabel
                ? safeActionHref(announcement.actionHref)
                : null;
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
                    {safeHref ? (
                      <div>
                        {safeHref.startsWith('http://') || safeHref.startsWith('https://') ? (
                          <a
                            href={safeHref}
                            target="_blank"
                            rel="noopener noreferrer"
                            className={announcementLinkClass}
                          >
                            {announcement.actionLabel}
                          </a>
                        ) : (
                          <Link href={safeHref} className={announcementLinkClass}>
                            {announcement.actionLabel}
                          </Link>
                        )}
                      </div>
                    ) : null}
                  </div>
                </Alert>
              );
            })}
          </section>
        ) : null}

        {metrics ? (
          <>
            <section className="grid gap-4 sm:grid-cols-2 lg:grid-cols-4">
              <Card>
                <CardContent className="grid gap-1.5 p-5">
                  <div className="flex items-center justify-between gap-2 text-xs font-medium text-muted-foreground">
                    <span>{t('dashboard.kpi.mrr')}</span>
                    <TrendingUp className="size-4 shrink-0" aria-hidden="true" />
                  </div>
                  <p className="text-2xl font-semibold tracking-tight text-foreground tabular-nums">
                    {formatMoneyValue(metrics.mrrMinor)}
                  </p>
                  <p className="text-xs text-muted-foreground tabular-nums">
                    {t(`dashboard.range.${activeRange}`)}
                  </p>
                </CardContent>
              </Card>

              <Card>
                <CardContent className="grid gap-1.5 p-5">
                  <div className="flex items-center justify-between gap-2 text-xs font-medium text-muted-foreground">
                    <span>{t('dashboard.kpi.activeProjects')}</span>
                    <FolderKanban className="size-4 shrink-0" aria-hidden="true" />
                  </div>
                  <p className="text-2xl font-semibold tracking-tight text-foreground tabular-nums">
                    {formatNumber(metrics.activeProjects)}
                  </p>
                  <p className="text-xs text-muted-foreground tabular-nums">
                    {t('dashboard.kpi.projectsOfTotal', { total: metrics.totalProjects })}
                  </p>
                </CardContent>
              </Card>

              {!isPersonalAccount ? (
                <Card>
                  <CardContent className="grid gap-1.5 p-5">
                    <div className="flex items-center justify-between gap-2 text-xs font-medium text-muted-foreground">
                      <span>{t('dashboard.kpi.members')}</span>
                      <Users className="size-4 shrink-0" aria-hidden="true" />
                    </div>
                    <p className="text-2xl font-semibold tracking-tight text-foreground tabular-nums">
                      {formatNumber(metrics.membersCount)}
                    </p>
                    <p className="text-xs text-muted-foreground tabular-nums">
                      {t('dashboard.kpi.storage', { size: formatBytes(metrics.storageBytes) })}
                    </p>
                  </CardContent>
                </Card>
              ) : (
                <Card>
                  <CardContent className="grid gap-1.5 p-5">
                    <div className="flex items-center justify-between gap-2 text-xs font-medium text-muted-foreground">
                      <span>{t('nav.storage')}</span>
                      <HardDrive className="size-4 shrink-0" aria-hidden="true" />
                    </div>
                    <p className="text-2xl font-semibold tracking-tight text-foreground tabular-nums">
                      {formatBytes(metrics.storageBytes)}
                    </p>
                    <p className="text-xs text-muted-foreground tabular-nums">
                      {t('dashboard.kpi.storageObjects', {
                        count: metrics.storageObjectsCount,
                      })}
                    </p>
                  </CardContent>
                </Card>
              )}

              <Card>
                <CardContent className="grid gap-1.5 p-5">
                  <div className="flex items-center justify-between gap-2 text-xs font-medium text-muted-foreground">
                    <span>{t('dashboard.kpi.unreadNotifications')}</span>
                    <Bell className="size-4 shrink-0" aria-hidden="true" />
                  </div>
                  <p className="text-2xl font-semibold tracking-tight text-foreground tabular-nums">
                    {formatNumber(unreadNotificationsCount)}
                  </p>
                  <p className="text-xs text-muted-foreground tabular-nums">
                    {t('dashboard.kpi.apiKeys')}: {formatNumber(metrics.apiKeysCount)}
                  </p>
                </CardContent>
              </Card>
            </section>

            <section className="grid gap-4 lg:grid-cols-2">
              <Card>
                <CardHeader>
                  <CardTitle as="h2" className="text-base">
                    {t('dashboard.charts.revenueTitle')}
                  </CardTitle>
                  <CardDescription>{t('dashboard.charts.revenueDescription')}</CardDescription>
                </CardHeader>
                <CardContent>
                  <AreaLineChart
                    data={revenueChartData}
                    ariaLabel={t('dashboard.charts.revenueTitle')}
                    formatValue={formatMoneyValue}
                    emptyLabel={t('dashboard.charts.empty')}
                    valueLabel={t('dashboard.charts.revenueSeriesLabel')}
                    secondaryLabel={t('dashboard.charts.eventsSeriesLabel')}
                  />
                </CardContent>
              </Card>

              <Card>
                <CardHeader>
                  <CardTitle as="h2" className="text-base">
                    {t('dashboard.charts.providerTitle')}
                  </CardTitle>
                  <CardDescription>{t('dashboard.charts.providerDescription')}</CardDescription>
                </CardHeader>
                <CardContent>
                  <BarBreakdownChart
                    data={providerChartData}
                    ariaLabel={t('dashboard.charts.providerTitle')}
                    formatValue={formatMoneyValue}
                    emptyLabel={t('dashboard.charts.empty')}
                  />
                </CardContent>
              </Card>
            </section>
          </>
        ) : null}

        <Card
          className={
            hasNewMetricsFlag
              ? 'border-primary/40 bg-primary/5'
              : 'border-dashed border-border bg-muted/30'
          }
        >
          <CardHeader className="flex flex-col gap-2 sm:flex-row sm:items-start sm:justify-between">
            <div className="grid gap-1">
              <div className="flex flex-wrap items-center gap-2">
                <Flag className="size-4 shrink-0 text-primary" aria-hidden="true" />
                <CardTitle as="h2" className="text-base">
                  {hasNewMetricsFlag
                    ? t('dashboard.flags.onTitle')
                    : t('dashboard.flags.offTitle')}
                </CardTitle>
                <Badge variant={hasNewMetricsFlag ? 'success' : 'outline'}>
                  {hasNewMetricsFlag
                    ? t('dashboard.flags.badgeOn')
                    : t('dashboard.flags.badgeOff')}
                </Badge>
              </div>
              <CardDescription>
                {hasNewMetricsFlag
                  ? t('dashboard.flags.onDescription')
                  : t('dashboard.flags.offDescription')}
              </CardDescription>
            </div>

            <div className="flex flex-wrap items-center gap-2">
              {hasNewMetricsFlag ? (
                <Link href="/analytics" className={secondaryLinkClass}>
                  {t('analytics.title')}
                  <ArrowRight className="size-3.5" aria-hidden="true" />
                </Link>
              ) : null}
              <Link href="/admin/flags" className={secondaryLinkClass}>
                {t('dashboard.flags.manageLink')}
              </Link>
            </div>
          </CardHeader>

          {hasNewMetricsFlag && metrics?.featureFlagStats ? (
            <CardContent>
              <dl className="grid gap-3 sm:grid-cols-3">
                <div className="grid gap-1 rounded-lg border border-border bg-card p-3.5">
                  <dt className="text-xs font-medium text-muted-foreground">
                    {t('dashboard.flags.retentionLabel')}
                  </dt>
                  <dd className="text-xl font-semibold text-foreground tabular-nums">
                    {metrics.featureFlagStats.cohortRetentionPct.toFixed(1)}%
                  </dd>
                </div>
                <div className="grid gap-1 rounded-lg border border-border bg-card p-3.5">
                  <dt className="text-xs font-medium text-muted-foreground">
                    {t('dashboard.flags.conversionLabel')}
                  </dt>
                  <dd className="text-xl font-semibold text-foreground tabular-nums">
                    {metrics.featureFlagStats.conversionRatePct.toFixed(1)}%
                  </dd>
                </div>
                <div className="grid gap-1 rounded-lg border border-border bg-card p-3.5">
                  <dt className="text-xs font-medium text-muted-foreground">
                    {t('dashboard.flags.experimentsLabel')}
                  </dt>
                  <dd className="text-xl font-semibold text-foreground tabular-nums">
                    {formatNumber(metrics.featureFlagStats.activeExperiments)}
                  </dd>
                </div>
              </dl>
            </CardContent>
          ) : null}
        </Card>

        <div className="grid gap-4 lg:grid-cols-2">
          {metrics ? (
            <Card>
              <CardHeader className="flex flex-row items-start justify-between gap-3">
                <div className="grid gap-1">
                  <CardTitle as="h2" className="text-base">
                    {t('dashboard.recentProjects.title')}
                  </CardTitle>
                  <CardDescription>
                    {t('dashboard.recentProjects.description')}
                  </CardDescription>
                </div>
                <Link
                  href="/projects"
                  className="inline-flex min-h-10 shrink-0 items-center gap-1 rounded-md px-2 text-xs font-medium text-primary underline-offset-4 hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
                >
                  {t('dashboard.recentProjects.viewAll')}
                  <ArrowRight className="size-3.5" aria-hidden="true" />
                </Link>
              </CardHeader>
              <CardContent>
                {metrics.recentProjects.length === 0 ? (
                  <p className="rounded-lg border border-dashed border-border px-4 py-8 text-center text-sm text-muted-foreground">
                    {t('dashboard.recentProjects.empty')}
                  </p>
                ) : (
                  <ul className="grid gap-2">
                    {metrics.recentProjects.map((project) => (
                      <li key={project.id}>
                        <Link
                          href="/projects"
                          className="flex items-center justify-between gap-3 rounded-lg border border-border bg-background px-3.5 py-2.5 transition-colors hover:bg-accent/40 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
                        >
                          <div className="grid min-w-0 gap-0.5">
                            <span className="truncate text-sm font-medium text-foreground">
                              {project.name}
                            </span>
                            <span className="text-xs text-muted-foreground tabular-nums">
                              {formatDate(project.updatedAt)}
                            </span>
                          </div>
                          <Badge
                            variant={project.status === 'active' ? 'success' : 'secondary'}
                          >
                            {project.status === 'active'
                              ? t('dashboard.recentProjects.statusActive')
                              : t('dashboard.recentProjects.statusArchived')}
                          </Badge>
                        </Link>
                      </li>
                    ))}
                  </ul>
                )}
              </CardContent>
            </Card>
          ) : null}

          {destinations.length > 0 ? (
            <section
              aria-labelledby="dashboard-next-steps-heading"
              className={cn('grid content-start gap-3', !metrics && 'lg:col-span-2')}
            >
              <h2
                id="dashboard-next-steps-heading"
                className="text-sm font-semibold tracking-tight text-foreground"
              >
                {t('dashboard.nextSteps')}
              </h2>
              <ul className={cn('grid gap-3', !metrics && 'sm:grid-cols-2')}>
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
        </div>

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
