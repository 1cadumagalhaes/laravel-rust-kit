import { useMemo, useState } from 'react';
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
  Info,
  ShieldCheck,
  Sparkles,
  TrendingUp,
  TriangleAlert,
  UserRound,
  Users,
  Wallet,
  X,
  type LucideIcon,
} from 'lucide-react';
import {
  BulletChart,
  RankedBarChart,
  SparklineChart,
  TimeSeriesChart,
  computeDeltaBadge,
  formatCompactCount,
  formatCompactMoney,
} from '@/components/charts';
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
import { useI18n } from '@/hooks/useI18n';
import { useShell } from '@/hooks/useShell';
import { hasStoredPreset, hasStoredTheme } from '@/hooks/useTheme';
import AppLayout from '@/layouts/AppLayout';
import { minorUnitExponent } from '@/lib/i18n';
import { useChartI18n } from '@/lib/i18n-charts';
import { cn } from '@/lib/utils';
import type {
  BulletItem,
  ChartEntityTone,
  DashboardMetricsV12Dto,
  DashboardPageV12Props,
  DeltaBadgeModel,
  DeltaDirection,
  RankedBarItem,
  TimeSeriesPoint,
} from '@/types/charts';
import type { AccountRole, FlashLevel } from '@/types/generated';
import type { DashboardAnnouncementDto } from '@/types/pages';

const ONBOARDING_DISMISSED_KEY = 'react-shell:dashboard-onboarding-dismissed';
const ONBOARDING_COMPLETED_KEY = 'react-shell:onboarding-completed';

const RANGE_OPTIONS = ['7d', '30d', '90d'] as const;

type KpiId = 'mrr' | 'periodRevenue' | 'activeProjects' | 'unreadNotifications';

interface AnnouncementAppearance {
  variant: 'info' | 'success' | 'warning' | 'destructive';
  icon: LucideIcon;
  labelKey: string;
  iconClass: string;
}

interface AnnouncementView extends DashboardAnnouncementDto {
  appearance: AnnouncementAppearance;
  publishedLabel: string;
  safeActionUrl: string | null;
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

interface KpiTileModel {
  id: KpiId;
  label: string;
  icon: LucideIcon;
  tone: ChartEntityTone;
  polarity: DeltaDirection;
  formattedValue: string;
  tooltip: string;
  delta: DeltaBadgeModel;
  sparkline: number[] | null;
}

interface MainTrendModel {
  title: string;
  headlineValue: string;
  seriesTag: string | null;
  tone: ChartEntityTone;
  polarity: DeltaDirection;
  deltaMinBase: number;
  seriesLabel: string;
  data: TimeSeriesPoint[];
  previousData: TimeSeriesPoint[] | undefined;
  yMinCeiling: number;
  formatValue: (value: number) => string;
  formatAxisTick: (value: number) => string;
  secondaryValues: number[] | undefined;
  secondaryLabel: string | undefined;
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
  const unit = units[unitIdx] ?? 'TB';
  return `${value >= 10 ? value.toFixed(0) : value.toFixed(1)} ${unit}`;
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

function deltaBadgeClasses(tone: DeltaBadgeModel['tone']): string {
  switch (tone) {
    case 'positive':
      return 'bg-success/10 text-success';
    case 'negative':
      return 'bg-destructive/10 text-destructive';
    case 'neutral':
    default:
      return 'bg-muted text-muted-foreground';
  }
}

function computeWeightedRefundRatePct(
  breakdown: readonly DashboardMetricsV12Dto['providerBreakdown'][number][],
): number | null {
  let weightedSum = 0;
  let totalWeight = 0;
  for (const entry of breakdown) {
    const maybeRate = (entry as { refundRatePct?: unknown }).refundRatePct;
    if (typeof maybeRate !== 'number' || !Number.isFinite(maybeRate)) {
      continue;
    }
    const weight =
      Number.isFinite(entry.paymentsCount) && entry.paymentsCount > 0
        ? entry.paymentsCount
        : Number.isFinite(entry.revenueMinor) && entry.revenueMinor > 0
          ? entry.revenueMinor
          : 0;
    if (weight <= 0) {
      continue;
    }
    weightedSum += maybeRate * weight;
    totalWeight += weight;
  }
  return totalWeight > 0 ? weightedSum / totalWeight : null;
}

export default function Dashboard({
  announcements,
  canAccessBilling,
  canAccessOrganizationSettings,
  metrics,
}: DashboardPageV12Props) {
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
  const { locale, t, formatDate, formatMoney, formatNumber } = useI18n();
  const { tc } = useChartI18n();

  const [onboardingDismissed, setOnboardingDismissed] = useState<boolean>(() =>
    readLocalFlag(ONBOARDING_DISMISSED_KEY),
  );
  const [onboardingCompleted] = useState<boolean>(() =>
    readLocalFlag(ONBOARDING_COMPLETED_KEY),
  );
  const [selectedKpi, setSelectedKpi] = useState<KpiId>('periodRevenue');

  function dismissOnboarding(): void {
    setOnboardingDismissed(true);
    writeLocalFlag(ONBOARDING_DISMISSED_KEY, true);
  }

  function reopenOnboarding(): void {
    setOnboardingDismissed(false);
    writeLocalFlag(ONBOARDING_DISMISSED_KEY, false);
  }

  const isPersonalAccount = activeAccount?.kind === 'personal';

  const accountKindLabel =
    activeAccount?.kind === 'organization'
      ? t('account.organization')
      : t('account.personal');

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

  const currency = metrics?.currency ?? 'BRL';
  const moneyMinBase = 5 * 10 ** minorUnitExponent(currency);

  function formatMoneyValue(minorUnits: number): string {
    return formatMoney({ minorUnits, currency });
  }

  const activeRange: string =
    metrics?.range && (RANGE_OPTIONS as readonly string[]).includes(metrics.range)
      ? metrics.range
      : '30d';

  function changeRange(range: string): void {
    router.get('/dashboard', { range }, { preserveState: true, preserveScroll: true });
  }

  function handleProviderSelect(item: RankedBarItem): void {
    router.get('/analytics', { provider: item.id, range: activeRange });
  }

  const freshnessText = (() => {
    const asOf = metrics?.dataAsOf;
    if (asOf) {
      const formattedTime = formatDate(asOf, { hour: '2-digit', minute: '2-digit' });
      if (formattedTime !== '') {
        return tc('charts.freshness.updatedAt', { time: formattedTime });
      }
    }
    return tc('charts.freshness.updatedNow');
  })();

  const freshnessTooltip: string | undefined = (() => {
    const asOf = metrics?.dataAsOf;
    if (!asOf) {
      return undefined;
    }
    const formattedTime = formatDate(asOf);
    if (formattedTime === '') {
      return undefined;
    }
    return tc('charts.freshness.dataAsOfTooltip', { time: formattedTime });
  })();

  function buildDelta(input: {
    current: number;
    previous: number | null | undefined;
    polarity: DeltaDirection;
    minBase: number;
    formatPrevious: (prev: number) => string;
  }): DeltaBadgeModel {
    return computeDeltaBadge({
      ...input,
      wasLabel: (formattedPrev) => tc('charts.delta.was', { value: formattedPrev }),
      flatLabel: tc('charts.delta.flat'),
      over999Label: tc('charts.delta.over999'),
    });
  }

  function kpiTileClasses(tile: KpiTileModel): string {
    const isSelected = selectedKpi === tile.id;
    if (!isSelected) {
      return 'bg-transparent hover:bg-muted/60';
    }
    if (tile.tone === 'money') {
      return 'bg-success/[0.07] ring-1 ring-inset ring-success/25';
    }
    return 'bg-primary/[0.06] ring-1 ring-inset ring-primary/20';
  }

  const hasNewMetricsFlag = Boolean(activeFlags['dashboard.new_metrics']);

  const revenueSeries = useMemo(() => metrics?.revenueSeries ?? [], [metrics?.revenueSeries]);

  const periodRevenueMinor = useMemo(() => {
    if (!metrics) {
      return 0;
    }
    if (
      typeof metrics.periodRevenueMinor === 'number' &&
      Number.isFinite(metrics.periodRevenueMinor)
    ) {
      return metrics.periodRevenueMinor;
    }
    return revenueSeries.reduce(
      (sum, point) => sum + (Number.isFinite(point.revenueMinor) ? point.revenueMinor : 0),
      0,
    );
  }, [metrics, revenueSeries]);

  const kpiTiles: KpiTileModel[] = (() => {
    if (!metrics) {
      return [];
    }

    const revenueSpark = revenueSeries.map((point) => point.revenueMinor);
    const unreadValue = unreadNotificationsCount;

    return [
      {
        id: 'mrr',
        label: t('dashboard.kpi.mrr'),
        icon: TrendingUp,
        tone: 'money',
        polarity: 'higher-is-better',
        formattedValue: formatMoneyValue(metrics.mrrMinor),
        tooltip: tc('charts.dashboard.kpi.mrrTooltip'),
        delta: buildDelta({
          current: metrics.mrrMinor,
          previous: metrics.previousMrrMinor,
          polarity: 'higher-is-better',
          minBase: moneyMinBase,
          formatPrevious: formatMoneyValue,
        }),
        sparkline: null,
      },
      {
        id: 'periodRevenue',
        label: tc('charts.dashboard.kpi.periodRevenue'),
        icon: Wallet,
        tone: 'money',
        polarity: 'higher-is-better',
        formattedValue: formatMoneyValue(periodRevenueMinor),
        tooltip: tc('charts.dashboard.kpi.periodRevenueTooltip'),
        delta: buildDelta({
          current: periodRevenueMinor,
          previous: metrics.previousPeriodRevenueMinor,
          polarity: 'higher-is-better',
          minBase: moneyMinBase,
          formatPrevious: formatMoneyValue,
        }),
        sparkline: revenueSpark,
      },
      {
        id: 'activeProjects',
        label: t('dashboard.kpi.activeProjects'),
        icon: FolderKanban,
        tone: 'accent',
        polarity: 'higher-is-better',
        formattedValue: formatNumber(metrics.activeProjects),
        tooltip: tc('charts.dashboard.kpi.activeProjectsTooltip', {
          total: metrics.totalProjects,
        }),
        delta: buildDelta({
          current: metrics.activeProjects,
          previous: metrics.previousActiveProjects,
          polarity: 'higher-is-better',
          minBase: 5,
          formatPrevious: formatNumber,
        }),
        sparkline: null,
      },
      {
        id: 'unreadNotifications',
        label: t('dashboard.kpi.unreadNotifications'),
        icon: Bell,
        tone: 'accent',
        polarity: 'lower-is-better',
        formattedValue: formatNumber(unreadValue),
        tooltip: `${tc('charts.dashboard.kpi.unreadTooltip', { keys: metrics.apiKeysCount })} · ${tc('charts.delta.lowerIsBetter')}`,
        delta: buildDelta({
          current: unreadValue,
          previous: metrics.previousUnreadNotifications,
          polarity: 'lower-is-better',
          minBase: 5,
          formatPrevious: formatNumber,
        }),
        sparkline: null,
      },
    ];
  })();

  const selectedKpiMeta: KpiTileModel | undefined =
    kpiTiles.find((tile) => tile.id === selectedKpi) ?? kpiTiles[0];

  const mainTrend: MainTrendModel | null = (() => {
    if (!metrics || !selectedKpiMeta) {
      return null;
    }

    const prevSeries = metrics.previousRevenueSeries;
    const hasPrevSeries = Array.isArray(prevSeries) && prevSeries.length > 0;
    const revenueLabel = t('dashboard.charts.revenueSeriesLabel');
    const eventsLabel = t('dashboard.charts.eventsSeriesLabel');
    const activeLocale = locale.locale;
    const activeCurrency = currency;

    if (selectedKpiMeta.id === 'mrr' || selectedKpiMeta.id === 'periodRevenue') {
      return {
        title: tc('charts.dashboard.metricTrendTitle', { metric: revenueLabel }),
        headlineValue: formatMoneyValue(periodRevenueMinor),
        seriesTag: null,
        tone: 'money',
        polarity: 'higher-is-better',
        deltaMinBase: moneyMinBase,
        seriesLabel: revenueLabel,
        data: revenueSeries.map((point) => ({
          label: point.label,
          value: point.revenueMinor,
        })),
        previousData: hasPrevSeries
          ? prevSeries.map((point) => ({ label: point.label, value: point.revenueMinor }))
          : undefined,
        yMinCeiling: 400,
        formatValue: formatMoneyValue,
        formatAxisTick: (value: number) =>
          formatCompactMoney(value, activeCurrency, activeLocale),
        secondaryValues: revenueSeries.map((point) => point.events),
        secondaryLabel: eventsLabel,
      };
    }

    if (selectedKpiMeta.id === 'activeProjects') {
      const totalEvents = revenueSeries.reduce(
        (sum, point) => sum + (Number.isFinite(point.events) ? point.events : 0),
        0,
      );
      return {
        title: tc('charts.dashboard.metricTrendTitle', { metric: eventsLabel }),
        headlineValue: formatNumber(totalEvents),
        seriesTag: null,
        tone: 'accent',
        polarity: 'higher-is-better',
        deltaMinBase: 5,
        seriesLabel: eventsLabel,
        data: revenueSeries.map((point) => ({
          label: point.label,
          value: point.events,
        })),
        previousData: hasPrevSeries
          ? prevSeries.map((point) => ({ label: point.label, value: point.events }))
          : undefined,
        yMinCeiling: 4,
        formatValue: (value: number) => formatNumber(value),
        formatAxisTick: (value: number) => formatCompactCount(value, activeLocale),
        secondaryValues: undefined,
        secondaryLabel: undefined,
      };
    }

    return {
      title: tc('charts.dashboard.metricTrendTitle', { metric: selectedKpiMeta.label }),
      headlineValue: selectedKpiMeta.formattedValue,
      seriesTag: null,
      tone: 'accent',
      polarity: 'lower-is-better',
      deltaMinBase: 5,
      seriesLabel: t('dashboard.kpi.unreadNotifications'),
      data: [],
      previousData: undefined,
      yMinCeiling: 4,
      formatValue: (value: number) => formatNumber(value),
      formatAxisTick: (value: number) => formatCompactCount(value, activeLocale),
      secondaryValues: undefined,
      secondaryLabel: undefined,
    };
  })();

  const providerBarItems: RankedBarItem[] = (metrics?.providerBreakdown ?? []).map((entry) => ({
    id: entry.provider,
    label: providerLabel(entry.provider),
    value: entry.revenueMinor,
    sharePct: entry.sharePct,
    count: entry.paymentsCount,
    meta: Number.isFinite(entry.paymentsCount)
      ? `${t('billing.payments.title')}: ${formatNumber(entry.paymentsCount)}`
      : undefined,
  }));

  const targetBulletItems: BulletItem[] = (() => {
    const targets = metrics?.targets;
    if (!metrics || !targets) {
      return [];
    }

    const items: BulletItem[] = [];

    if (
      typeof targets.periodRevenueTargetMinor === 'number' &&
      Number.isFinite(targets.periodRevenueTargetMinor) &&
      targets.periodRevenueTargetMinor > 0
    ) {
      items.push({
        id: 'periodRevenue',
        label: tc('charts.dashboard.targets.periodRevenue'),
        value: periodRevenueMinor,
        target: targets.periodRevenueTargetMinor,
        polarity: 'higher-is-better',
        formattedValue: formatMoneyValue(periodRevenueMinor),
        formattedTarget: formatMoneyValue(targets.periodRevenueTargetMinor),
      });
    }

    if (
      hasNewMetricsFlag &&
      typeof targets.conversionTargetPct === 'number' &&
      Number.isFinite(targets.conversionTargetPct) &&
      targets.conversionTargetPct > 0
    ) {
      const rawConversion = metrics.featureFlagStats?.conversionRatePct;
      const conversionValue =
        typeof rawConversion === 'number' && Number.isFinite(rawConversion) ? rawConversion : 0;
      items.push({
        id: 'conversion',
        label: tc('charts.dashboard.targets.conversion'),
        value: conversionValue,
        target: targets.conversionTargetPct,
        max: 100,
        polarity: 'higher-is-better',
        formattedValue: `${conversionValue.toFixed(1)}%`,
        formattedTarget: `${targets.conversionTargetPct.toFixed(1)}%`,
      });
    }

    const refundValue = computeWeightedRefundRatePct(metrics.providerBreakdown);
    if (
      refundValue !== null &&
      typeof targets.refundCeilingPct === 'number' &&
      Number.isFinite(targets.refundCeilingPct) &&
      targets.refundCeilingPct > 0
    ) {
      items.push({
        id: 'refundRate',
        label: tc('charts.dashboard.targets.refundRate'),
        value: refundValue,
        target: targets.refundCeilingPct,
        polarity: 'lower-is-better',
        directionCue: tc('charts.delta.lowerIsBetter'),
        formattedValue: `${refundValue.toFixed(1)}%`,
        formattedTarget: `${targets.refundCeilingPct.toFixed(1)}%`,
      });
    }

    return items;
  })();

  const onboardingSteps = [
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
  const onboardingProgressPct = Math.round((onboardingDoneCount / onboardingSteps.length) * 100);

  const announcementViews: AnnouncementView[] = (() => {
    const views = (announcements ?? []).map((announcement) => ({
      ...announcement,
      appearance: ANNOUNCEMENT_APPEARANCE[announcement.level],
      publishedLabel: formatDate(announcement.publishedAt),
      safeActionUrl: safeActionHref(announcement.actionHref),
    }));
    const needsAction = views.filter((view) => view.safeActionUrl && view.actionLabel);
    const informational = views.filter((view) => !(view.safeActionUrl && view.actionLabel));
    return [...needsAction, ...informational];
  })();

  const canShowOrgSettings =
    Boolean(canAccessOrganizationSettings) &&
    shell.accountMode !== 'personal_only' &&
    !isPersonalAccount;

  const primaryAction: PrimaryAction = (() => {
    if (canAccessBilling) {
      return {
        href: '/billing/plans',
        label: t('dashboard.action.billing'),
        icon: CreditCard,
      };
    }
    if (canShowOrgSettings) {
      return {
        href: '/organizations/settings',
        label: t('dashboard.action.organization'),
        icon: Building2,
      };
    }
    return {
      href: '/settings/profile',
      label: isPersonalAccount
        ? t('dashboard.personal.actionProfile')
        : t('dashboard.action.profile'),
      icon: UserRound,
    };
  })();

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

  const destinations: DestinationCard[] = (() => {
    const cards: DestinationCard[] = [];
    if (isPersonalAccount) {
      cards.push({
        href: '/settings/profile',
        title: t('dashboard.personal.settingsTitle'),
        description: t('dashboard.personal.settingsDescription'),
        icon: UserRound,
      });
    } else {
      if (canShowOrgSettings) {
        cards.push({
          href: '/organizations/settings',
          title: t('org.settings.title'),
          description: t('org.settings.description'),
          icon: Building2,
        });
      }
      if (canAccessMembers) {
        cards.push({
          href: '/settings/members',
          title: t('org.members.title'),
          description: t('org.members.description'),
          icon: Users,
        });
      }
    }
    if (canAccessBilling) {
      cards.push({
        href: '/billing',
        title: t('billing.overview.title'),
        description: t('billing.overview.description'),
        icon: CreditCard,
      });
    }
    if (canAccessSecurity) {
      cards.push({
        href: '/settings/security',
        title: t('nav.security'),
        description: t('settings.security.description'),
        icon: ShieldCheck,
      });
    }
    return cards;
  })();

  const PrimaryActionIcon = primaryAction.icon;

  return (
    <AppLayout>
      <Head title={t('nav.dashboard')} />
      <div className="grid min-w-0 gap-6">
        <header className="flex min-w-0 flex-wrap items-start justify-between gap-4">
          <div className="grid min-w-0 gap-1">
            <h1 className="text-2xl font-semibold tracking-tight text-foreground">
              {user ? t('dashboard.welcome', { name: user.name }) : t('nav.dashboard')}
            </h1>
            {activeAccount ? (
              <p className="truncate text-sm text-muted-foreground">
                {activeAccount.name}
                <span aria-hidden="true"> · </span>
                {roleLabel(activeAccount.role)}
              </p>
            ) : null}
          </div>

          <div className="flex min-w-0 flex-wrap items-center gap-2">
            {metrics ? (
              <span
                className="inline-flex min-h-10 items-center gap-2 rounded-full border border-border bg-card px-3 text-xs font-medium text-muted-foreground tabular-nums"
                title={freshnessTooltip}
              >
                <span className="size-2 shrink-0 rounded-full bg-success" aria-hidden="true" />
                <span>{freshnessText}</span>
              </span>
            ) : null}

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
                className="inline-flex min-w-0 flex-wrap rounded-lg border border-border bg-muted p-0.5"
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

            <Link
              href={primaryAction.href}
              className="inline-flex min-h-10 items-center justify-center gap-2 self-start whitespace-nowrap rounded-md bg-primary px-4 py-2 text-sm font-medium text-primary-foreground transition-colors hover:bg-primary/90 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
            >
              <PrimaryActionIcon className="size-4" aria-hidden="true" />
              {primaryAction.label}
            </Link>
          </div>
        </header>

        {!onboardingDismissed ? (
          <Card className="min-w-0 border-primary/25 bg-primary/5">
            <CardHeader className="flex flex-row items-start justify-between gap-4 pb-3">
              <div className="grid min-w-0 gap-1">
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

            <CardContent className="grid min-w-0 gap-4">
              <div
                className="h-2 w-full overflow-hidden rounded-full bg-background/80"
                aria-hidden="true"
              >
                <div
                  className="h-full rounded-full bg-primary transition-[width] duration-300 ease-out"
                  style={{ width: `${onboardingProgressPct}%` }}
                />
              </div>

              <ul className="grid min-w-0 gap-2 sm:grid-cols-2 lg:grid-cols-4">
                {onboardingSteps.map((step) => (
                  <li
                    key={step.id}
                    className="flex min-w-0 items-center gap-2 rounded-lg border border-border/80 bg-card px-3 py-2 text-xs"
                  >
                    {step.done ? (
                      <CheckCircle2 className="size-4 shrink-0 text-success" aria-hidden="true" />
                    ) : (
                      <Circle className="size-4 shrink-0 text-muted-foreground" aria-hidden="true" />
                    )}
                    <span
                      className={cn(
                        'min-w-0 truncate',
                        step.done ? 'font-medium text-foreground' : 'text-muted-foreground',
                      )}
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
            className="grid min-w-0 gap-3"
          >
            <h2
              id="dashboard-announcements-heading"
              className="text-sm font-semibold tracking-tight text-foreground"
            >
              {t('dashboard.announcements')}
            </h2>
            {announcementViews.map((announcement) => {
              const AnnouncementIcon = announcement.appearance.icon;
              return (
                <Alert
                  key={announcement.id}
                  variant={announcement.appearance.variant}
                  className="min-w-0"
                >
                  <AnnouncementIcon
                    className={cn('mt-0.5 size-5 shrink-0', announcement.appearance.iconClass)}
                    aria-hidden="true"
                  />
                  <div className="grid min-w-0 flex-1 gap-1.5">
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
                    {announcement.safeActionUrl && announcement.actionLabel ? (
                      <div>
                        {announcement.safeActionUrl.startsWith('/') ? (
                          <Link
                            href={announcement.safeActionUrl}
                            className="inline-flex min-h-10 items-center text-sm font-medium text-primary underline-offset-4 hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
                          >
                            {announcement.actionLabel}
                          </Link>
                        ) : (
                          <a
                            href={announcement.safeActionUrl}
                            rel="noopener noreferrer"
                            className="inline-flex min-h-10 items-center text-sm font-medium text-primary underline-offset-4 hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
                          >
                            {announcement.actionLabel}
                          </a>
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
            <Card className="min-w-0 overflow-hidden">
              <div
                role="group"
                aria-label={tc('charts.dashboard.kpiStripLabel')}
                className="grid min-w-0 grid-cols-1 sm:grid-cols-2 lg:grid-cols-4"
              >
                {kpiTiles.map((tile) => {
                  const TileIcon = tile.icon;
                  const isSelected = selectedKpi === tile.id;
                  return (
                    <div
                      key={tile.id}
                      className="min-w-0 border-b border-border p-2 last:border-b-0 sm:[&:nth-child(-n+2)]:border-b sm:[&:nth-child(n+3)]:border-b-0 sm:[&:nth-child(odd)]:border-r lg:border-b-0 lg:border-r lg:last:border-r-0 lg:[&:nth-child(-n+2)]:border-b-0"
                    >
                      <button
                        type="button"
                        aria-pressed={isSelected}
                        title={tile.tooltip}
                        className={cn(
                          'flex h-full w-full min-w-0 flex-col gap-2 rounded-xl p-3 text-left transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring',
                          kpiTileClasses(tile),
                        )}
                        onClick={() => setSelectedKpi(tile.id)}
                      >
                        <div className="flex min-w-0 items-center justify-between gap-2">
                          <span
                            className={cn(
                              'min-w-0 truncate text-xs',
                              isSelected
                                ? 'font-semibold text-foreground'
                                : 'font-medium text-muted-foreground',
                            )}
                          >
                            {tile.label}
                          </span>
                          <span
                            className="flex size-6 shrink-0 items-center justify-center rounded-md bg-muted/80 text-muted-foreground"
                            aria-hidden="true"
                          >
                            <TileIcon className="size-3.5" />
                          </span>
                        </div>

                        <span
                          className={cn(
                            'text-2xl font-semibold tracking-[-0.03em] tabular-nums',
                            isSelected ? 'text-foreground' : 'text-foreground/85',
                          )}
                        >
                          {tile.formattedValue}
                        </span>

                        <div className="flex min-h-5 min-w-0 flex-wrap items-center gap-1.5">
                          {tile.delta.kind !== 'none' ? (
                            <>
                              <span
                                className={cn(
                                  'inline-flex items-center rounded-md px-1.5 py-0.5 text-xs font-medium tabular-nums',
                                  deltaBadgeClasses(tile.delta.tone),
                                )}
                              >
                                {tile.delta.label}
                              </span>
                              <span className="text-xs text-muted-foreground">
                                {tc('charts.baseline.vsPrevPeriod')}
                              </span>
                              {tile.polarity === 'lower-is-better' &&
                              tile.delta.kind === 'delta' ? (
                                <span className="text-[11px] text-muted-foreground">
                                  · {tc('charts.delta.lowerIsBetter')}
                                </span>
                              ) : null}
                            </>
                          ) : null}
                        </div>

                        {tile.sparkline ? (
                          <div className="mt-auto min-w-0 pt-1">
                            <SparklineChart
                              data={tile.sparkline}
                              ariaLabel={tc('charts.a11y.sparkline', { label: tile.label })}
                              selected={isSelected}
                              tone={tile.tone}
                              height="32px"
                            />
                          </div>
                        ) : null}
                      </button>
                    </div>
                  );
                })}
              </div>
            </Card>

            <section className="grid min-w-0 gap-4 lg:grid-cols-12">
              {mainTrend ? (
                <Card className="min-w-0 lg:col-span-7">
                  <CardHeader className="pb-2">
                    <div className="flex min-w-0 flex-wrap items-baseline justify-between gap-2">
                      <div className="grid min-w-0 gap-0.5">
                        <span className="text-xs font-medium text-muted-foreground">
                          {mainTrend.title}
                        </span>
                        <div className="flex min-w-0 flex-wrap items-baseline gap-2">
                          <span className="text-2xl font-semibold tracking-tight text-foreground tabular-nums">
                            {mainTrend.headlineValue}
                          </span>
                          {mainTrend.seriesTag ? (
                            <Badge variant="outline" className="font-normal">
                              {mainTrend.seriesTag}
                            </Badge>
                          ) : null}
                        </div>
                      </div>
                      <span className="text-xs text-muted-foreground tabular-nums">
                        {t(`dashboard.range.${activeRange}`)}
                      </span>
                    </div>
                  </CardHeader>
                  <CardContent className="min-w-0">
                    <TimeSeriesChart
                      data={mainTrend.data}
                      previousData={mainTrend.previousData}
                      ariaLabel={mainTrend.title}
                      seriesLabel={mainTrend.seriesLabel}
                      tone={mainTrend.tone}
                      polarity={mainTrend.polarity}
                      deltaMinBase={mainTrend.deltaMinBase}
                      yMinCeiling={mainTrend.yMinCeiling}
                      formatValue={mainTrend.formatValue}
                      formatAxisTick={mainTrend.formatAxisTick}
                      secondaryValues={mainTrend.secondaryValues}
                      secondaryLabel={mainTrend.secondaryLabel}
                      emptyLabel={t('dashboard.charts.empty')}
                    />
                  </CardContent>
                </Card>
              ) : null}

              <Card className="min-w-0 lg:col-span-5">
                <CardHeader className="pb-2">
                  <CardTitle
                    as="h2"
                    className="text-base"
                    title={tc('charts.dashboard.providerClickHint')}
                  >
                    {t('dashboard.charts.providerTitle')}
                  </CardTitle>
                </CardHeader>
                <CardContent className="min-w-0">
                  <RankedBarChart
                    tone="money"
                    items={providerBarItems}
                    formatValue={formatMoneyValue}
                    clickable={true}
                    emptyLabel={t('dashboard.charts.empty')}
                    ariaLabel={t('dashboard.charts.providerTitle')}
                    onSelect={handleProviderSelect}
                  />
                </CardContent>
              </Card>
            </section>

            {targetBulletItems.length > 0 ? (
              <Card className="min-w-0">
                <CardHeader className="pb-2">
                  <CardTitle as="h2" className="text-base">
                    {tc('charts.dashboard.targets.title')}
                  </CardTitle>
                </CardHeader>
                <CardContent className="min-w-0">
                  <BulletChart
                    items={targetBulletItems}
                    ariaLabel={tc('charts.dashboard.targets.title')}
                    emptyLabel={t('dashboard.charts.empty')}
                  />
                </CardContent>
              </Card>
            ) : null}
          </>
        ) : null}

        <Card
          className={
            hasNewMetricsFlag
              ? 'min-w-0 border-primary/40 bg-primary/5'
              : 'min-w-0 border-dashed border-border bg-muted/30'
          }
        >
          <CardHeader className="flex flex-col gap-2 sm:flex-row sm:items-start sm:justify-between">
            <div className="grid min-w-0 gap-1">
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

            <div className="flex min-w-0 flex-wrap items-center gap-2">
              {hasNewMetricsFlag ? (
                <Link
                  href="/analytics"
                  className="inline-flex min-h-10 items-center gap-1.5 rounded-md border border-border bg-background px-3 text-xs font-medium text-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
                >
                  {t('analytics.title')}
                  <ArrowRight className="size-3.5" aria-hidden="true" />
                </Link>
              ) : null}
              <Link
                href="/admin/flags"
                className="inline-flex min-h-10 items-center gap-1.5 rounded-md border border-border bg-background px-3 text-xs font-medium text-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
              >
                {t('dashboard.flags.manageLink')}
              </Link>
            </div>
          </CardHeader>

          {hasNewMetricsFlag && metrics?.featureFlagStats ? (
            <CardContent className="min-w-0">
              <dl className="grid min-w-0 gap-3 sm:grid-cols-3">
                <div className="grid min-w-0 gap-1 rounded-lg border border-border bg-card p-3.5">
                  <dt className="text-xs font-medium text-muted-foreground">
                    {t('dashboard.flags.retentionLabel')}
                  </dt>
                  <dd className="text-xl font-semibold text-foreground tabular-nums">
                    {metrics.featureFlagStats.cohortRetentionPct.toFixed(1)}%
                  </dd>
                </div>
                <div className="grid min-w-0 gap-1 rounded-lg border border-border bg-card p-3.5">
                  <dt className="text-xs font-medium text-muted-foreground">
                    {t('dashboard.flags.conversionLabel')}
                  </dt>
                  <dd className="text-xl font-semibold text-foreground tabular-nums">
                    {metrics.featureFlagStats.conversionRatePct.toFixed(1)}%
                  </dd>
                </div>
                <div className="grid min-w-0 gap-1 rounded-lg border border-border bg-card p-3.5">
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

        <div className="grid min-w-0 gap-4 lg:grid-cols-2">
          {metrics ? (
            <Card className="min-w-0">
              <CardHeader className="flex flex-row items-start justify-between gap-3">
                <div className="grid min-w-0 gap-1">
                  <CardTitle as="h2" className="text-base">
                    {t('dashboard.recentProjects.title')}
                  </CardTitle>
                  <CardDescription>{t('dashboard.recentProjects.description')}</CardDescription>
                </div>
                <Link
                  href="/projects"
                  className="inline-flex min-h-10 shrink-0 items-center gap-1 rounded-md px-2 text-xs font-medium text-primary underline-offset-4 hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
                >
                  {t('dashboard.recentProjects.viewAll')}
                  <ArrowRight className="size-3.5" aria-hidden="true" />
                </Link>
              </CardHeader>
              <CardContent className="min-w-0">
                {metrics.recentProjects.length === 0 ? (
                  <p className="rounded-lg border border-dashed border-border px-4 py-8 text-center text-sm text-muted-foreground">
                    {t('dashboard.recentProjects.empty')}
                  </p>
                ) : (
                  <ul className="grid min-w-0 gap-2">
                    {metrics.recentProjects.map((project) => (
                      <li key={project.id} className="min-w-0">
                        <Link
                          href="/projects"
                          className="flex min-w-0 items-center justify-between gap-3 rounded-lg border border-border bg-background px-3.5 py-2.5 transition-colors hover:bg-accent/40 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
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
                            className="shrink-0"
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
              className={cn(
                'grid min-w-0 content-start gap-3',
                !metrics ? 'lg:col-span-2' : undefined,
              )}
            >
              <h2
                id="dashboard-next-steps-heading"
                className="text-sm font-semibold tracking-tight text-foreground"
              >
                {t('dashboard.nextSteps')}
              </h2>
              <ul
                className={cn('grid min-w-0 gap-3', !metrics ? 'sm:grid-cols-2' : undefined)}
              >
                {destinations.map((card) => {
                  const CardIcon = card.icon;
                  return (
                    <li key={card.href} className="min-w-0">
                      <Link
                        href={card.href}
                        className="group flex h-full min-h-20 min-w-0 items-start gap-3 rounded-xl border border-border bg-card p-4 transition-colors hover:bg-accent/40 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
                      >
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

        {activeAccount || metrics || shell.installedModules.length > 0 ? (
          <dl className="flex min-w-0 flex-wrap gap-x-6 gap-y-2 border-t border-border/60 pt-4 text-xs text-muted-foreground">
            {activeAccount ? (
              <div className="flex min-w-0 items-center gap-1.5">
                <dt>{t('dashboard.meta.slug')}</dt>
                <dd className="min-w-0 truncate font-medium text-foreground">
                  <code className="tabular-nums">{activeAccount.slug}</code>
                </dd>
              </div>
            ) : null}
            {activeAccount ? (
              <div className="flex min-w-0 items-center gap-1.5">
                <dt>{t('dashboard.meta.kind')}</dt>
                <dd className="font-medium text-foreground">{accountKindLabel}</dd>
              </div>
            ) : null}
            {activeAccount ? (
              <div className="flex min-w-0 items-center gap-1.5">
                <dt>{t('dashboard.meta.role')}</dt>
                <dd className="font-medium text-foreground">{roleLabel(activeAccount.role)}</dd>
              </div>
            ) : null}
            {metrics && !isPersonalAccount ? (
              <div className="flex min-w-0 items-center gap-1.5">
                <dt>{t('dashboard.kpi.members')}</dt>
                <dd className="font-medium text-foreground tabular-nums">
                  {formatNumber(metrics.membersCount)}
                </dd>
              </div>
            ) : null}
            {metrics ? (
              <div className="flex min-w-0 items-center gap-1.5">
                <dt>{t('nav.storage')}</dt>
                <dd className="font-medium text-foreground tabular-nums">
                  {formatBytes(metrics.storageBytes)}
                </dd>
              </div>
            ) : null}
            {shell.installedModules.length > 0 ? (
              <div className="flex min-w-0 items-center gap-1.5">
                <dt>{t('dashboard.meta.modules')}</dt>
                <dd className="min-w-0 truncate font-medium text-foreground">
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
