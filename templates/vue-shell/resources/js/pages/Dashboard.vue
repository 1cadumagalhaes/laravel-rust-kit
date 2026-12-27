<script setup lang="ts">
import { computed, ref, type Component } from 'vue';
import { Head, Link, router } from '@inertiajs/vue3';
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
} from 'lucide-vue-next';
import AppLayout from '@/layouts/AppLayout.vue';
import {
  BulletChart,
  RankedBarChart,
  SparklineChart,
  TimeSeriesChart,
  computeDeltaBadge,
  formatCompactCount,
  formatCompactMoney,
} from '@/components/charts';
import Alert from '@/components/ui/Alert.vue';
import AlertDescription from '@/components/ui/AlertDescription.vue';
import AlertTitle from '@/components/ui/AlertTitle.vue';
import Badge from '@/components/ui/Badge.vue';
import Button from '@/components/ui/Button.vue';
import Card from '@/components/ui/Card.vue';
import CardContent from '@/components/ui/CardContent.vue';
import CardDescription from '@/components/ui/CardDescription.vue';
import CardHeader from '@/components/ui/CardHeader.vue';
import CardTitle from '@/components/ui/CardTitle.vue';
import { useI18n } from '@/composables/useI18n';
import { useShell } from '@/composables/useShell';
import { hasStoredPreset, hasStoredTheme } from '@/composables/useTheme';
import { useChartI18n } from '@/lib/i18n-charts';
import { minorUnitExponent } from '@/lib/i18n';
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

const ONBOARDING_DISMISSED_KEY = 'vue-shell:dashboard-onboarding-dismissed';
const ONBOARDING_COMPLETED_KEY = 'vue-shell:onboarding-completed';

const RANGE_OPTIONS = ['7d', '30d', '90d'] as const;

type KpiId = 'mrr' | 'periodRevenue' | 'activeProjects' | 'unreadNotifications';

interface AnnouncementAppearance {
  variant: 'info' | 'success' | 'warning' | 'destructive';
  icon: Component;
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
  icon: Component;
}

interface PrimaryAction {
  href: string;
  label: string;
  icon: Component;
}

interface KpiTileModel {
  id: KpiId;
  label: string;
  icon: Component;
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

const props = defineProps<DashboardPageV12Props>();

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

const onboardingDismissed = ref(readLocalFlag(ONBOARDING_DISMISSED_KEY));
const onboardingCompleted = ref(readLocalFlag(ONBOARDING_COMPLETED_KEY));
const selectedKpi = ref<KpiId>('periodRevenue');

function dismissOnboarding(): void {
  onboardingDismissed.value = true;
  writeLocalFlag(ONBOARDING_DISMISSED_KEY, true);
}

function reopenOnboarding(): void {
  onboardingDismissed.value = false;
  writeLocalFlag(ONBOARDING_DISMISSED_KEY, false);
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

const isPersonalAccount = computed(() => activeAccount.value?.kind === 'personal');

const accountKindLabel = computed(() =>
  activeAccount.value?.kind === 'organization'
    ? t('account.organization')
    : t('account.personal'),
);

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

const currency = computed(() => props.metrics?.currency ?? 'BRL');
const moneyMinBase = computed(() => 5 * 10 ** minorUnitExponent(currency.value));

function formatMoneyValue(minorUnits: number): string {
  return formatMoney({ minorUnits, currency: currency.value });
}

const activeRange = computed<string>(() => {
  const range = props.metrics?.range;
  return range && RANGE_OPTIONS.includes(range as (typeof RANGE_OPTIONS)[number])
    ? range
    : '30d';
});

function changeRange(range: string): void {
  router.get('/dashboard', { range }, { preserveState: true, preserveScroll: true });
}

function handleProviderSelect(item: RankedBarItem): void {
  router.get('/analytics', { provider: item.id, range: activeRange.value });
}

const freshnessText = computed(() => {
  const asOf = props.metrics?.dataAsOf;
  if (asOf) {
    const formattedTime = formatDate(asOf, { hour: '2-digit', minute: '2-digit' });
    if (formattedTime !== '') {
      return tc('charts.freshness.updatedAt', { time: formattedTime });
    }
  }
  return tc('charts.freshness.updatedNow');
});

const freshnessTooltip = computed<string | undefined>(() => {
  const asOf = props.metrics?.dataAsOf;
  if (!asOf) {
    return undefined;
  }
  const formattedTime = formatDate(asOf);
  if (formattedTime === '') {
    return undefined;
  }
  return tc('charts.freshness.dataAsOfTooltip', { time: formattedTime });
});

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

function kpiTileClasses(tile: KpiTileModel): string {
  const isSelected = selectedKpi.value === tile.id;
  if (!isSelected) {
    return 'bg-transparent hover:bg-muted/60';
  }
  if (tile.tone === 'money') {
    return 'bg-success/[0.07] ring-1 ring-inset ring-success/25';
  }
  return 'bg-primary/[0.06] ring-1 ring-inset ring-primary/20';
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

const revenueSeries = computed(() => props.metrics?.revenueSeries ?? []);

const periodRevenueMinor = computed(() => {
  const metrics = props.metrics;
  if (!metrics) {
    return 0;
  }
  if (
    typeof metrics.periodRevenueMinor === 'number' &&
    Number.isFinite(metrics.periodRevenueMinor)
  ) {
    return metrics.periodRevenueMinor;
  }
  return revenueSeries.value.reduce(
    (sum, point) => sum + (Number.isFinite(point.revenueMinor) ? point.revenueMinor : 0),
    0,
  );
});

const kpiTiles = computed<KpiTileModel[]>(() => {
  const metrics = props.metrics;
  if (!metrics) {
    return [];
  }

  const revenueSpark = revenueSeries.value.map((point) => point.revenueMinor);
  const unreadValue = unreadNotificationsCount.value;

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
        minBase: moneyMinBase.value,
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
      formattedValue: formatMoneyValue(periodRevenueMinor.value),
      tooltip: tc('charts.dashboard.kpi.periodRevenueTooltip'),
      delta: buildDelta({
        current: periodRevenueMinor.value,
        previous: metrics.previousPeriodRevenueMinor,
        polarity: 'higher-is-better',
        minBase: moneyMinBase.value,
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
});

const selectedKpiMeta = computed<KpiTileModel | undefined>(
  () => kpiTiles.value.find((tile) => tile.id === selectedKpi.value) ?? kpiTiles.value[0],
);

const mainTrend = computed<MainTrendModel | null>(() => {
  const metrics = props.metrics;
  const active = selectedKpiMeta.value;
  if (!metrics || !active) {
    return null;
  }

  const prevSeries = metrics.previousRevenueSeries;
  const hasPrevSeries = Array.isArray(prevSeries) && prevSeries.length > 0;
  const revenueLabel = t('dashboard.charts.revenueSeriesLabel');
  const eventsLabel = t('dashboard.charts.eventsSeriesLabel');
  const activeLocale = locale.value.locale;
  const activeCurrency = currency.value;

  if (active.id === 'mrr' || active.id === 'periodRevenue') {
    return {
      title: tc('charts.dashboard.metricTrendTitle', { metric: revenueLabel }),
      headlineValue: formatMoneyValue(periodRevenueMinor.value),
      seriesTag: null,
      tone: 'money',
      polarity: 'higher-is-better',
      deltaMinBase: moneyMinBase.value,
      seriesLabel: revenueLabel,
      data: revenueSeries.value.map((point) => ({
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
      secondaryValues: revenueSeries.value.map((point) => point.events),
      secondaryLabel: eventsLabel,
    };
  }

  if (active.id === 'activeProjects') {
    const totalEvents = revenueSeries.value.reduce(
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
      data: revenueSeries.value.map((point) => ({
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
    title: tc('charts.dashboard.metricTrendTitle', { metric: active.label }),
    headlineValue: active.formattedValue,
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
});

const providerBarItems = computed<RankedBarItem[]>(() =>
  (props.metrics?.providerBreakdown ?? []).map((entry) => ({
    id: entry.provider,
    label: providerLabel(entry.provider),
    value: entry.revenueMinor,
    sharePct: entry.sharePct,
    count: entry.paymentsCount,
    meta: Number.isFinite(entry.paymentsCount)
      ? `${t('billing.payments.title')}: ${formatNumber(entry.paymentsCount)}`
      : undefined,
  })),
);

const targetBulletItems = computed<BulletItem[]>(() => {
  const metrics = props.metrics;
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
      value: periodRevenueMinor.value,
      target: targets.periodRevenueTargetMinor,
      polarity: 'higher-is-better',
      formattedValue: formatMoneyValue(periodRevenueMinor.value),
      formattedTarget: formatMoneyValue(targets.periodRevenueTargetMinor),
    });
  }

  if (
    hasNewMetricsFlag.value &&
    typeof targets.conversionTargetPct === 'number' &&
    Number.isFinite(targets.conversionTargetPct) &&
    targets.conversionTargetPct > 0
  ) {
    const conversionValue = Number.isFinite(metrics.featureFlagStats?.conversionRatePct)
      ? metrics.featureFlagStats.conversionRatePct
      : 0;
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
});

const onboardingSteps = computed(() => [
  {
    id: 'profile',
    label: t('dashboard.onboarding.steps.profile'),
    done: Boolean(user.value?.name?.trim()),
  },
  {
    id: 'workspace',
    label: t('dashboard.onboarding.steps.workspace'),
    done:
      activeAccount.value?.kind === 'organization' ||
      accounts.value.some((account) => account.kind === 'organization') ||
      onboardingCompleted.value,
  },
  {
    id: 'appearance',
    label: t('dashboard.onboarding.steps.appearance'),
    done: hasStoredTheme() || hasStoredPreset() || onboardingCompleted.value,
  },
  {
    id: 'project',
    label: t('dashboard.onboarding.steps.project'),
    done: (props.metrics?.totalProjects ?? 0) > 0,
  },
]);

const onboardingDoneCount = computed(
  () => onboardingSteps.value.filter((step) => step.done).length,
);

const onboardingProgressPct = computed(() =>
  Math.round((onboardingDoneCount.value / onboardingSteps.value.length) * 100),
);

const announcementViews = computed<AnnouncementView[]>(() => {
  const views = (props.announcements ?? []).map((announcement) => ({
    ...announcement,
    appearance: ANNOUNCEMENT_APPEARANCE[announcement.level],
    publishedLabel: formatDate(announcement.publishedAt),
  }));
  const needsAction = views.filter((view) => view.actionHref && view.actionLabel);
  const informational = views.filter((view) => !(view.actionHref && view.actionLabel));
  return [...needsAction, ...informational];
});

const canShowOrgSettings = computed(
  () =>
    Boolean(props.canAccessOrganizationSettings) &&
    shell.value.accountMode !== 'personal_only' &&
    !isPersonalAccount.value,
);

const primaryAction = computed<PrimaryAction>(() => {
  if (props.canAccessBilling) {
    return {
      href: '/billing/plans',
      label: t('dashboard.action.billing'),
      icon: CreditCard,
    };
  }
  if (canShowOrgSettings.value) {
    return {
      href: '/organizations/settings',
      label: t('dashboard.action.organization'),
      icon: Building2,
    };
  }
  return {
    href: '/settings/profile',
    label: isPersonalAccount.value
      ? t('dashboard.personal.actionProfile')
      : t('dashboard.action.profile'),
    icon: UserRound,
  };
});

const canAccessMembers = computed(
  () =>
    !isPersonalAccount.value &&
    shell.value.accountMode !== 'personal_only' &&
    hasModule('tenancy') &&
    (hasPermission('tenancy.members.read') ||
      sortedNavigation.value.some((item) => {
        const path = item.href.split('?')[0]?.replace(/\/+$/, '') ?? '';
        return path === '/settings/members' || path === '/organizations/members';
      })),
);

const canAccessSecurity = computed(
  () =>
    hasModule('auth') &&
    (hasPermission('auth.sessions.manage') ||
      sortedNavigation.value.some((item) => {
        const path = item.href.split('?')[0]?.replace(/\/+$/, '') ?? '';
        return path === '/settings/security';
      })),
);

const destinations = computed<DestinationCard[]>(() => {
  const cards: DestinationCard[] = [];
  if (isPersonalAccount.value) {
    cards.push({
      href: '/settings/profile',
      title: t('dashboard.personal.settingsTitle'),
      description: t('dashboard.personal.settingsDescription'),
      icon: UserRound,
    });
  } else {
    if (canShowOrgSettings.value) {
      cards.push({
        href: '/organizations/settings',
        title: t('org.settings.title'),
        description: t('org.settings.description'),
        icon: Building2,
      });
    }
    if (canAccessMembers.value) {
      cards.push({
        href: '/settings/members',
        title: t('org.members.title'),
        description: t('org.members.description'),
        icon: Users,
      });
    }
  }
  if (props.canAccessBilling) {
    cards.push({
      href: '/billing',
      title: t('billing.overview.title'),
      description: t('billing.overview.description'),
      icon: CreditCard,
    });
  }
  if (canAccessSecurity.value) {
    cards.push({
      href: '/settings/security',
      title: t('nav.security'),
      description: t('settings.security.description'),
      icon: ShieldCheck,
    });
  }
  return cards;
});

const hasNewMetricsFlag = computed(() => Boolean(activeFlags.value['dashboard.new_metrics']));
</script>

<template>
  <AppLayout>
    <Head :title="t('nav.dashboard')" />
    <div class="grid min-w-0 gap-6">
      <header class="flex min-w-0 flex-wrap items-start justify-between gap-4">
        <div class="grid min-w-0 gap-1">
          <h1 class="text-2xl font-semibold tracking-tight text-foreground">
            {{ user ? t('dashboard.welcome', { name: user.name }) : t('nav.dashboard') }}
          </h1>
          <p v-if="activeAccount" class="truncate text-sm text-muted-foreground">
            {{ activeAccount.name }}<span aria-hidden="true"> · </span>{{ roleLabel(activeAccount.role) }}
          </p>
        </div>

        <div class="flex min-w-0 flex-wrap items-center gap-2">
          <span
            v-if="props.metrics"
            class="inline-flex min-h-10 items-center gap-2 rounded-full border border-border bg-card px-3 text-xs font-medium text-muted-foreground tabular-nums"
            :title="freshnessTooltip"
          >
            <span class="size-2 shrink-0 rounded-full bg-success" aria-hidden="true" />
            <span>{{ freshnessText }}</span>
          </span>

          <button
            v-if="onboardingDismissed"
            type="button"
            class="inline-flex min-h-10 items-center justify-center gap-1.5 rounded-md border border-border bg-background px-3 py-2 text-xs font-medium text-muted-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
            @click="reopenOnboarding"
          >
            <Sparkles class="size-3.5" aria-hidden="true" />
            {{ t('dashboard.onboarding.reopen') }}
          </button>

          <div
            v-if="props.metrics"
            role="group"
            :aria-label="t('dashboard.range.label')"
            class="inline-flex min-w-0 flex-wrap rounded-lg border border-border bg-muted p-0.5"
          >
            <button
              v-for="range in RANGE_OPTIONS"
              :key="range"
              type="button"
              :aria-pressed="activeRange === range"
              :class="[
                'min-h-10 rounded-md px-3 text-xs font-medium transition-colors tabular-nums focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring',
                activeRange === range
                  ? 'bg-background text-foreground shadow-sm'
                  : 'text-muted-foreground hover:text-foreground',
              ]"
              @click="changeRange(range)"
            >
              {{ t(`dashboard.range.${range}`) }}
            </button>
          </div>

          <Link
            :href="primaryAction.href"
            class="inline-flex min-h-10 items-center justify-center gap-2 self-start whitespace-nowrap rounded-md bg-primary px-4 py-2 text-sm font-medium text-primary-foreground transition-colors hover:bg-primary/90 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
          >
            <component :is="primaryAction.icon" class="size-4" aria-hidden="true" />
            {{ primaryAction.label }}
          </Link>
        </div>
      </header>

      <Card v-if="!onboardingDismissed" class="min-w-0 border-primary/25 bg-primary/5">
        <CardHeader class="flex flex-row items-start justify-between gap-4 pb-3">
          <div class="grid min-w-0 gap-1">
            <div class="flex flex-wrap items-center gap-2">
              <CardTitle as="h2" class="text-base">{{ t('dashboard.onboarding.title') }}</CardTitle>
              <Badge variant="secondary" class="tabular-nums">
                {{
                  t('dashboard.onboarding.progress', {
                    done: onboardingDoneCount,
                    total: onboardingSteps.length,
                  })
                }}
              </Badge>
            </div>
            <CardDescription>{{ t('dashboard.onboarding.description') }}</CardDescription>
          </div>

          <button
            type="button"
            class="-me-1 -mt-1 inline-flex min-h-10 min-w-10 shrink-0 items-center justify-center rounded-lg text-muted-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
            :aria-label="t('dashboard.onboarding.dismiss')"
            @click="dismissOnboarding"
          >
            <X class="size-4" aria-hidden="true" />
          </button>
        </CardHeader>

        <CardContent class="grid min-w-0 gap-4">
          <div class="h-2 w-full overflow-hidden rounded-full bg-background/80" aria-hidden="true">
            <div
              class="h-full rounded-full bg-primary transition-[width] duration-300 ease-out"
              :style="{ width: `${onboardingProgressPct}%` }"
            />
          </div>

          <ul class="grid min-w-0 gap-2 sm:grid-cols-2 lg:grid-cols-4">
            <li
              v-for="step in onboardingSteps"
              :key="step.id"
              class="flex min-w-0 items-center gap-2 rounded-lg border border-border/80 bg-card px-3 py-2 text-xs"
            >
              <CheckCircle2
                v-if="step.done"
                class="size-4 shrink-0 text-success"
                aria-hidden="true"
              />
              <Circle v-else class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" />
              <span
                :class="[
                  'min-w-0 truncate',
                  step.done ? 'font-medium text-foreground' : 'text-muted-foreground',
                ]"
              >
                {{ step.label }}
              </span>
            </li>
          </ul>

          <div class="flex flex-wrap items-center justify-end gap-2">
            <Button variant="ghost" size="sm" type="button" @click="dismissOnboarding">
              {{ t('dashboard.onboarding.dismiss') }}
            </Button>
            <Link
              href="/onboarding"
              class="inline-flex min-h-10 items-center justify-center gap-1.5 rounded-md bg-primary px-4 text-sm font-medium text-primary-foreground transition-colors hover:bg-primary/90 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
            >
              {{ t('dashboard.onboarding.cta') }}
              <ArrowRight class="size-4" aria-hidden="true" />
            </Link>
          </div>
        </CardContent>
      </Card>

      <section
        v-if="announcementViews.length > 0"
        aria-labelledby="dashboard-announcements-heading"
        class="grid min-w-0 gap-3"
      >
        <h2
          id="dashboard-announcements-heading"
          class="text-sm font-semibold tracking-tight text-foreground"
        >
          {{ t('dashboard.announcements') }}
        </h2>
        <Alert
          v-for="announcement in announcementViews"
          :key="announcement.id"
          :variant="announcement.appearance.variant"
          class="min-w-0"
        >
          <component
            :is="announcement.appearance.icon"
            :class="['mt-0.5 size-5 shrink-0', announcement.appearance.iconClass]"
            aria-hidden="true"
          />
          <div class="grid min-w-0 flex-1 gap-1.5">
            <div class="flex flex-wrap items-center gap-2">
              <AlertTitle>{{ announcement.title }}</AlertTitle>
              <span class="text-xs font-medium text-muted-foreground">
                {{ t(announcement.appearance.labelKey) }}
              </span>
              <time
                v-if="announcement.publishedLabel"
                :datetime="announcement.publishedAt ?? undefined"
                class="text-xs text-muted-foreground tabular-nums"
              >
                {{ announcement.publishedLabel }}
              </time>
            </div>
            <AlertDescription class="text-foreground/90">{{ announcement.body }}</AlertDescription>
            <div v-if="announcement.actionHref && announcement.actionLabel">
              <Link
                :href="announcement.actionHref"
                class="inline-flex min-h-10 items-center text-sm font-medium text-primary underline-offset-4 hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
              >
                {{ announcement.actionLabel }}
              </Link>
            </div>
          </div>
        </Alert>
      </section>

      <template v-if="props.metrics">
        <Card class="min-w-0 overflow-hidden">
          <div
            role="group"
            :aria-label="tc('charts.dashboard.kpiStripLabel')"
            class="grid min-w-0 grid-cols-1 sm:grid-cols-2 lg:grid-cols-4"
          >
            <div
              v-for="tile in kpiTiles"
              :key="tile.id"
              class="min-w-0 border-b border-border p-2 last:border-b-0 sm:[&:nth-child(-n+2)]:border-b sm:[&:nth-child(n+3)]:border-b-0 sm:[&:nth-child(odd)]:border-r lg:border-b-0 lg:border-r lg:last:border-r-0 lg:[&:nth-child(-n+2)]:border-b-0"
            >
              <button
                type="button"
                :aria-pressed="selectedKpi === tile.id"
                :title="tile.tooltip"
                :class="[
                  'flex h-full w-full min-w-0 flex-col gap-2 rounded-xl p-3 text-left transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring',
                  kpiTileClasses(tile),
                ]"
                @click="selectedKpi = tile.id"
              >
                <div class="flex min-w-0 items-center justify-between gap-2">
                  <span
                    :class="[
                      'min-w-0 truncate text-xs',
                      selectedKpi === tile.id
                        ? 'font-semibold text-foreground'
                        : 'font-medium text-muted-foreground',
                    ]"
                  >
                    {{ tile.label }}
                  </span>
                  <span
                    class="flex size-6 shrink-0 items-center justify-center rounded-md bg-muted/80 text-muted-foreground"
                    aria-hidden="true"
                  >
                    <component :is="tile.icon" class="size-3.5" />
                  </span>
                </div>

                <span
                  :class="[
                    'text-2xl font-semibold tracking-[-0.03em] tabular-nums',
                    selectedKpi === tile.id ? 'text-foreground' : 'text-foreground/85',
                  ]"
                >
                  {{ tile.formattedValue }}
                </span>

                <div class="flex min-h-5 min-w-0 flex-wrap items-center gap-1.5">
                  <template v-if="tile.delta.kind !== 'none'">
                    <span
                      :class="[
                        'inline-flex items-center rounded-md px-1.5 py-0.5 text-xs font-medium tabular-nums',
                        deltaBadgeClasses(tile.delta.tone),
                      ]"
                    >
                      {{ tile.delta.label }}
                    </span>
                    <span class="text-xs text-muted-foreground">
                      {{ tc('charts.baseline.vsPrevPeriod') }}
                    </span>
                    <span
                      v-if="tile.polarity === 'lower-is-better' && tile.delta.kind === 'delta'"
                      class="text-[11px] text-muted-foreground"
                    >
                      · {{ tc('charts.delta.lowerIsBetter') }}
                    </span>
                  </template>
                </div>

                <div v-if="tile.sparkline" class="mt-auto min-w-0 pt-1">
                  <SparklineChart
                    :data="tile.sparkline"
                    :ariaLabel="tc('charts.a11y.sparkline', { label: tile.label })"
                    :selected="selectedKpi === tile.id"
                    :tone="tile.tone"
                    height="32px"
                  />
                </div>
              </button>
            </div>
          </div>
        </Card>

        <section class="grid min-w-0 gap-4 lg:grid-cols-12">
          <Card v-if="mainTrend" class="min-w-0 lg:col-span-7">
            <CardHeader class="pb-2">
              <div class="flex min-w-0 flex-wrap items-baseline justify-between gap-2">
                <div class="grid min-w-0 gap-0.5">
                  <span class="text-xs font-medium text-muted-foreground">
                    {{ mainTrend.title }}
                  </span>
                  <div class="flex min-w-0 flex-wrap items-baseline gap-2">
                    <span class="text-2xl font-semibold tracking-tight text-foreground tabular-nums">
                      {{ mainTrend.headlineValue }}
                    </span>
                    <Badge v-if="mainTrend.seriesTag" variant="outline" class="font-normal">
                      {{ mainTrend.seriesTag }}
                    </Badge>
                  </div>
                </div>
                <span class="text-xs text-muted-foreground tabular-nums">
                  {{ t(`dashboard.range.${activeRange}`) }}
                </span>
              </div>
            </CardHeader>
            <CardContent class="min-w-0">
              <TimeSeriesChart
                :data="mainTrend.data"
                :previous-data="mainTrend.previousData"
                :ariaLabel="mainTrend.title"
                :series-label="mainTrend.seriesLabel"
                :tone="mainTrend.tone"
                :polarity="mainTrend.polarity"
                :delta-min-base="mainTrend.deltaMinBase"
                :y-min-ceiling="mainTrend.yMinCeiling"
                :format-value="mainTrend.formatValue"
                :format-axis-tick="mainTrend.formatAxisTick"
                :secondary-values="mainTrend.secondaryValues"
                :secondary-label="mainTrend.secondaryLabel"
                :empty-label="t('dashboard.charts.empty')"
              />
            </CardContent>
          </Card>

          <Card class="min-w-0 lg:col-span-5">
            <CardHeader class="pb-2">
              <CardTitle
                as="h2"
                class="text-base"
                :title="tc('charts.dashboard.providerClickHint')"
              >
                {{ t('dashboard.charts.providerTitle') }}
              </CardTitle>
            </CardHeader>
            <CardContent class="min-w-0">
              <RankedBarChart
                tone="money"
                :items="providerBarItems"
                :format-value="formatMoneyValue"
                :clickable="true"
                :empty-label="t('dashboard.charts.empty')"
                :ariaLabel="t('dashboard.charts.providerTitle')"
                @select="handleProviderSelect"
              />
            </CardContent>
          </Card>
        </section>

        <Card v-if="targetBulletItems.length > 0" class="min-w-0">
          <CardHeader class="pb-2">
            <CardTitle as="h2" class="text-base">
              {{ tc('charts.dashboard.targets.title') }}
            </CardTitle>
          </CardHeader>
          <CardContent class="min-w-0">
            <BulletChart
              :items="targetBulletItems"
              :ariaLabel="tc('charts.dashboard.targets.title')"
              :empty-label="t('dashboard.charts.empty')"
            />
          </CardContent>
        </Card>
      </template>

      <Card
        :class="
          hasNewMetricsFlag
            ? 'min-w-0 border-primary/40 bg-primary/5'
            : 'min-w-0 border-dashed border-border bg-muted/30'
        "
      >
        <CardHeader class="flex flex-col gap-2 sm:flex-row sm:items-start sm:justify-between">
          <div class="grid min-w-0 gap-1">
            <div class="flex flex-wrap items-center gap-2">
              <Flag class="size-4 shrink-0 text-primary" aria-hidden="true" />
              <CardTitle as="h2" class="text-base">
                {{
                  hasNewMetricsFlag
                    ? t('dashboard.flags.onTitle')
                    : t('dashboard.flags.offTitle')
                }}
              </CardTitle>
              <Badge :variant="hasNewMetricsFlag ? 'success' : 'outline'">
                {{
                  hasNewMetricsFlag
                    ? t('dashboard.flags.badgeOn')
                    : t('dashboard.flags.badgeOff')
                }}
              </Badge>
            </div>
            <CardDescription>
              {{
                hasNewMetricsFlag
                  ? t('dashboard.flags.onDescription')
                  : t('dashboard.flags.offDescription')
              }}
            </CardDescription>
          </div>

          <div class="flex min-w-0 flex-wrap items-center gap-2">
            <Link
              v-if="hasNewMetricsFlag"
              href="/analytics"
              class="inline-flex min-h-10 items-center gap-1.5 rounded-md border border-border bg-background px-3 text-xs font-medium text-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
            >
              {{ t('analytics.title') }}
              <ArrowRight class="size-3.5" aria-hidden="true" />
            </Link>
            <Link
              href="/admin/flags"
              class="inline-flex min-h-10 items-center gap-1.5 rounded-md border border-border bg-background px-3 text-xs font-medium text-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
            >
              {{ t('dashboard.flags.manageLink') }}
            </Link>
          </div>
        </CardHeader>

        <CardContent v-if="hasNewMetricsFlag && props.metrics?.featureFlagStats" class="min-w-0">
          <dl class="grid min-w-0 gap-3 sm:grid-cols-3">
            <div class="grid min-w-0 gap-1 rounded-lg border border-border bg-card p-3.5">
              <dt class="text-xs font-medium text-muted-foreground">
                {{ t('dashboard.flags.retentionLabel') }}
              </dt>
              <dd class="text-xl font-semibold text-foreground tabular-nums">
                {{ props.metrics.featureFlagStats.cohortRetentionPct.toFixed(1) }}%
              </dd>
            </div>
            <div class="grid min-w-0 gap-1 rounded-lg border border-border bg-card p-3.5">
              <dt class="text-xs font-medium text-muted-foreground">
                {{ t('dashboard.flags.conversionLabel') }}
              </dt>
              <dd class="text-xl font-semibold text-foreground tabular-nums">
                {{ props.metrics.featureFlagStats.conversionRatePct.toFixed(1) }}%
              </dd>
            </div>
            <div class="grid min-w-0 gap-1 rounded-lg border border-border bg-card p-3.5">
              <dt class="text-xs font-medium text-muted-foreground">
                {{ t('dashboard.flags.experimentsLabel') }}
              </dt>
              <dd class="text-xl font-semibold text-foreground tabular-nums">
                {{ formatNumber(props.metrics.featureFlagStats.activeExperiments) }}
              </dd>
            </div>
          </dl>
        </CardContent>
      </Card>

      <div class="grid min-w-0 gap-4 lg:grid-cols-2">
        <Card v-if="props.metrics" class="min-w-0">
          <CardHeader class="flex flex-row items-start justify-between gap-3">
            <div class="grid min-w-0 gap-1">
              <CardTitle as="h2" class="text-base">{{ t('dashboard.recentProjects.title') }}</CardTitle>
              <CardDescription>{{ t('dashboard.recentProjects.description') }}</CardDescription>
            </div>
            <Link
              href="/projects"
              class="inline-flex min-h-10 shrink-0 items-center gap-1 rounded-md px-2 text-xs font-medium text-primary underline-offset-4 hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
            >
              {{ t('dashboard.recentProjects.viewAll') }}
              <ArrowRight class="size-3.5" aria-hidden="true" />
            </Link>
          </CardHeader>
          <CardContent class="min-w-0">
            <p
              v-if="props.metrics.recentProjects.length === 0"
              class="rounded-lg border border-dashed border-border px-4 py-8 text-center text-sm text-muted-foreground"
            >
              {{ t('dashboard.recentProjects.empty') }}
            </p>
            <ul v-else class="grid min-w-0 gap-2">
              <li
                v-for="project in props.metrics.recentProjects"
                :key="project.id"
                class="min-w-0"
              >
                <Link
                  href="/projects"
                  class="flex min-w-0 items-center justify-between gap-3 rounded-lg border border-border bg-background px-3.5 py-2.5 transition-colors hover:bg-accent/40 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
                >
                  <div class="grid min-w-0 gap-0.5">
                    <span class="truncate text-sm font-medium text-foreground">
                      {{ project.name }}
                    </span>
                    <span class="text-xs text-muted-foreground tabular-nums">
                      {{ formatDate(project.updatedAt) }}
                    </span>
                  </div>
                  <Badge
                    class="shrink-0"
                    :variant="project.status === 'active' ? 'success' : 'secondary'"
                  >
                    {{
                      project.status === 'active'
                        ? t('dashboard.recentProjects.statusActive')
                        : t('dashboard.recentProjects.statusArchived')
                    }}
                  </Badge>
                </Link>
              </li>
            </ul>
          </CardContent>
        </Card>

        <section
          v-if="destinations.length > 0"
          aria-labelledby="dashboard-next-steps-heading"
          :class="['grid min-w-0 content-start gap-3', !props.metrics ? 'lg:col-span-2' : '']"
        >
          <h2
            id="dashboard-next-steps-heading"
            class="text-sm font-semibold tracking-tight text-foreground"
          >
            {{ t('dashboard.nextSteps') }}
          </h2>
          <ul :class="['grid min-w-0 gap-3', !props.metrics ? 'sm:grid-cols-2' : '']">
            <li v-for="card in destinations" :key="card.href" class="min-w-0">
              <Link
                :href="card.href"
                class="group flex h-full min-h-20 min-w-0 items-start gap-3 rounded-xl border border-border bg-card p-4 transition-colors hover:bg-accent/40 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
              >
                <span
                  class="flex size-9 shrink-0 items-center justify-center rounded-lg bg-primary/10 text-primary"
                  aria-hidden="true"
                >
                  <component :is="card.icon" class="size-4" />
                </span>
                <span class="grid min-w-0 flex-1 gap-1">
                  <span class="text-sm font-semibold text-foreground">{{ card.title }}</span>
                  <span class="text-sm leading-snug text-muted-foreground">
                    {{ card.description }}
                  </span>
                </span>
                <ArrowRight
                  class="mt-0.5 size-4 shrink-0 text-muted-foreground transition-transform group-hover:translate-x-0.5"
                  aria-hidden="true"
                />
              </Link>
            </li>
          </ul>
        </section>
      </div>

      <dl
        v-if="activeAccount || props.metrics || shell.installedModules.length > 0"
        class="flex min-w-0 flex-wrap gap-x-6 gap-y-2 border-t border-border/60 pt-4 text-xs text-muted-foreground"
      >
        <div v-if="activeAccount" class="flex min-w-0 items-center gap-1.5">
          <dt>{{ t('dashboard.meta.slug') }}</dt>
          <dd class="min-w-0 truncate font-medium text-foreground">
            <code class="tabular-nums">{{ activeAccount.slug }}</code>
          </dd>
        </div>
        <div v-if="activeAccount" class="flex min-w-0 items-center gap-1.5">
          <dt>{{ t('dashboard.meta.kind') }}</dt>
          <dd class="font-medium text-foreground">{{ accountKindLabel }}</dd>
        </div>
        <div v-if="activeAccount" class="flex min-w-0 items-center gap-1.5">
          <dt>{{ t('dashboard.meta.role') }}</dt>
          <dd class="font-medium text-foreground">{{ roleLabel(activeAccount.role) }}</dd>
        </div>
        <div v-if="props.metrics && !isPersonalAccount" class="flex min-w-0 items-center gap-1.5">
          <dt>{{ t('dashboard.kpi.members') }}</dt>
          <dd class="font-medium text-foreground tabular-nums">
            {{ formatNumber(props.metrics.membersCount) }}
          </dd>
        </div>
        <div v-if="props.metrics" class="flex min-w-0 items-center gap-1.5">
          <dt>{{ t('nav.storage') }}</dt>
          <dd class="font-medium text-foreground tabular-nums">
            {{ formatBytes(props.metrics.storageBytes) }}
          </dd>
        </div>
        <div v-if="shell.installedModules.length > 0" class="flex min-w-0 items-center gap-1.5">
          <dt>{{ t('dashboard.meta.modules') }}</dt>
          <dd class="min-w-0 truncate font-medium text-foreground">
            {{ shell.installedModules.join(', ') }}
          </dd>
        </div>
      </dl>
    </div>
  </AppLayout>
</template>
