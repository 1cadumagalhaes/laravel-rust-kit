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
  HardDrive,
  Info,
  ShieldCheck,
  Sparkles,
  TrendingUp,
  TriangleAlert,
  UserRound,
  Users,
  X,
} from 'lucide-vue-next';
import AppLayout from '@/layouts/AppLayout.vue';
import AreaLineChart from '@/components/charts/AreaLineChart.vue';
import BarBreakdownChart from '@/components/charts/BarBreakdownChart.vue';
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
import type { AccountRole, FlashLevel } from '@/types/generated';
import type {
  DashboardAnnouncementDto,
  DashboardPageProps,
} from '@/types/pages';

const ONBOARDING_DISMISSED_KEY = 'vue-shell:dashboard-onboarding-dismissed';
const ONBOARDING_COMPLETED_KEY = 'vue-shell:onboarding-completed';

const RANGE_OPTIONS = ['7d', '30d', '90d'] as const;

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

const props = defineProps<DashboardPageProps>();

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

const activeRange = computed<string>(() => {
  const range = props.metrics?.range;
  return range && RANGE_OPTIONS.includes(range as (typeof RANGE_OPTIONS)[number])
    ? range
    : '30d';
});

function changeRange(range: string): void {
  router.get('/dashboard', { range }, { preserveState: true, preserveScroll: true });
}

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

const revenueChartData = computed(() =>
  (props.metrics?.revenueSeries ?? []).map((point) => ({
    label: point.label,
    value: point.revenueMinor,
    secondary: point.events,
  })),
);

const providerChartData = computed(() =>
  (props.metrics?.providerBreakdown ?? []).map((entry) => ({
    label: providerLabel(entry.provider),
    value: entry.revenueMinor,
    meta: `${entry.sharePct.toFixed(1)}% · ${entry.paymentsCount}`,
  })),
);

const hasNewMetricsFlag = computed(() => Boolean(activeFlags.value['dashboard.new_metrics']));

function formatMoneyValue(minorUnits: number): string {
  return formatMoney({ minorUnits, currency: props.metrics?.currency ?? 'BRL' });
}
</script>

<template>
  <AppLayout>
    <Head :title="t('nav.dashboard')" />
    <div class="grid gap-6">
      <header class="flex flex-wrap items-start justify-between gap-4">
        <div class="grid gap-1">
          <h1 class="text-2xl font-semibold tracking-tight text-foreground">
            {{ user ? t('dashboard.welcome', { name: user.name }) : t('nav.dashboard') }}
          </h1>
          <p v-if="activeAccount" class="text-sm text-muted-foreground">
            {{ activeAccount.name }}<span aria-hidden="true"> · </span>{{ roleLabel(activeAccount.role) }}
          </p>
        </div>

        <div class="flex flex-wrap items-center gap-2">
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
            class="inline-flex rounded-lg border border-border bg-muted p-0.5"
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

      <Card v-if="!onboardingDismissed" class="border-primary/25 bg-primary/5">
        <CardHeader class="flex flex-row items-start justify-between gap-4 pb-3">
          <div class="grid gap-1">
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

        <CardContent class="grid gap-4">
          <div class="h-2 w-full overflow-hidden rounded-full bg-background/80" aria-hidden="true">
            <div
              class="h-full rounded-full bg-primary transition-[width] duration-300 ease-out"
              :style="{ width: `${onboardingProgressPct}%` }"
            />
          </div>

          <ul class="grid gap-2 sm:grid-cols-2 lg:grid-cols-4">
            <li
              v-for="step in onboardingSteps"
              :key="step.id"
              class="flex items-center gap-2 rounded-lg border border-border/80 bg-card px-3 py-2 text-xs"
            >
              <CheckCircle2
                v-if="step.done"
                class="size-4 shrink-0 text-success"
                aria-hidden="true"
              />
              <Circle v-else class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" />
              <span :class="step.done ? 'font-medium text-foreground' : 'text-muted-foreground'">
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
        class="grid gap-3"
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
        >
          <component
            :is="announcement.appearance.icon"
            :class="['mt-0.5 size-5 shrink-0', announcement.appearance.iconClass]"
            aria-hidden="true"
          />
          <div class="grid flex-1 gap-1.5">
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
        <section class="grid gap-4 sm:grid-cols-2 lg:grid-cols-4">
          <Card>
            <CardContent class="grid gap-1.5 p-5">
              <div class="flex items-center justify-between gap-2 text-xs font-medium text-muted-foreground">
                <span>{{ t('dashboard.kpi.mrr') }}</span>
                <TrendingUp class="size-4 shrink-0" aria-hidden="true" />
              </div>
              <p class="text-2xl font-semibold tracking-tight text-foreground tabular-nums">
                {{ formatMoneyValue(props.metrics.mrrMinor) }}
              </p>
              <p class="text-xs text-muted-foreground tabular-nums">
                {{ t(`dashboard.range.${activeRange}`) }}
              </p>
            </CardContent>
          </Card>

          <Card>
            <CardContent class="grid gap-1.5 p-5">
              <div class="flex items-center justify-between gap-2 text-xs font-medium text-muted-foreground">
                <span>{{ t('dashboard.kpi.activeProjects') }}</span>
                <FolderKanban class="size-4 shrink-0" aria-hidden="true" />
              </div>
              <p class="text-2xl font-semibold tracking-tight text-foreground tabular-nums">
                {{ formatNumber(props.metrics.activeProjects) }}
              </p>
              <p class="text-xs text-muted-foreground tabular-nums">
                {{ t('dashboard.kpi.projectsOfTotal', { total: props.metrics.totalProjects }) }}
              </p>
            </CardContent>
          </Card>

          <Card v-if="!isPersonalAccount">
            <CardContent class="grid gap-1.5 p-5">
              <div class="flex items-center justify-between gap-2 text-xs font-medium text-muted-foreground">
                <span>{{ t('dashboard.kpi.members') }}</span>
                <Users class="size-4 shrink-0" aria-hidden="true" />
              </div>
              <p class="text-2xl font-semibold tracking-tight text-foreground tabular-nums">
                {{ formatNumber(props.metrics.membersCount) }}
              </p>
              <p class="text-xs text-muted-foreground tabular-nums">
                {{ t('dashboard.kpi.storage', { size: formatBytes(props.metrics.storageBytes) }) }}
              </p>
            </CardContent>
          </Card>

          <Card v-else>
            <CardContent class="grid gap-1.5 p-5">
              <div class="flex items-center justify-between gap-2 text-xs font-medium text-muted-foreground">
                <span>{{ t('nav.storage') }}</span>
                <HardDrive class="size-4 shrink-0" aria-hidden="true" />
              </div>
              <p class="text-2xl font-semibold tracking-tight text-foreground tabular-nums">
                {{ formatBytes(props.metrics.storageBytes) }}
              </p>
              <p class="text-xs text-muted-foreground tabular-nums">
                {{ t('dashboard.kpi.storageObjects', { count: props.metrics.storageObjectsCount }) }}
              </p>
            </CardContent>
          </Card>

          <Card>
            <CardContent class="grid gap-1.5 p-5">
              <div class="flex items-center justify-between gap-2 text-xs font-medium text-muted-foreground">
                <span>{{ t('dashboard.kpi.unreadNotifications') }}</span>
                <Bell class="size-4 shrink-0" aria-hidden="true" />
              </div>
              <p class="text-2xl font-semibold tracking-tight text-foreground tabular-nums">
                {{ formatNumber(unreadNotificationsCount) }}
              </p>
              <p class="text-xs text-muted-foreground tabular-nums">
                {{ t('dashboard.kpi.apiKeys') }}: {{ formatNumber(props.metrics.apiKeysCount) }}
              </p>
            </CardContent>
          </Card>
        </section>

        <section class="grid gap-4 lg:grid-cols-2">
          <Card>
            <CardHeader>
              <CardTitle as="h2" class="text-base">{{ t('dashboard.charts.revenueTitle') }}</CardTitle>
              <CardDescription>{{ t('dashboard.charts.revenueDescription') }}</CardDescription>
            </CardHeader>
            <CardContent>
              <AreaLineChart
                :data="revenueChartData"
                :ariaLabel="t('dashboard.charts.revenueTitle')"
                :format-value="formatMoneyValue"
                :empty-label="t('dashboard.charts.empty')"
                :value-label="t('dashboard.charts.revenueSeriesLabel')"
                :secondary-label="t('dashboard.charts.eventsSeriesLabel')"
              />
            </CardContent>
          </Card>

          <Card>
            <CardHeader>
              <CardTitle as="h2" class="text-base">{{ t('dashboard.charts.providerTitle') }}</CardTitle>
              <CardDescription>{{ t('dashboard.charts.providerDescription') }}</CardDescription>
            </CardHeader>
            <CardContent>
              <BarBreakdownChart
                :data="providerChartData"
                :ariaLabel="t('dashboard.charts.providerTitle')"
                :format-value="formatMoneyValue"
                :empty-label="t('dashboard.charts.empty')"
              />
            </CardContent>
          </Card>
        </section>
      </template>

      <Card
        :class="
          hasNewMetricsFlag
            ? 'border-primary/40 bg-primary/5'
            : 'border-dashed border-border bg-muted/30'
        "
      >
        <CardHeader class="flex flex-col gap-2 sm:flex-row sm:items-start sm:justify-between">
          <div class="grid gap-1">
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

          <div class="flex flex-wrap items-center gap-2">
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

        <CardContent v-if="hasNewMetricsFlag && props.metrics?.featureFlagStats">
          <dl class="grid gap-3 sm:grid-cols-3">
            <div class="grid gap-1 rounded-lg border border-border bg-card p-3.5">
              <dt class="text-xs font-medium text-muted-foreground">
                {{ t('dashboard.flags.retentionLabel') }}
              </dt>
              <dd class="text-xl font-semibold text-foreground tabular-nums">
                {{ props.metrics.featureFlagStats.cohortRetentionPct.toFixed(1) }}%
              </dd>
            </div>
            <div class="grid gap-1 rounded-lg border border-border bg-card p-3.5">
              <dt class="text-xs font-medium text-muted-foreground">
                {{ t('dashboard.flags.conversionLabel') }}
              </dt>
              <dd class="text-xl font-semibold text-foreground tabular-nums">
                {{ props.metrics.featureFlagStats.conversionRatePct.toFixed(1) }}%
              </dd>
            </div>
            <div class="grid gap-1 rounded-lg border border-border bg-card p-3.5">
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

      <div class="grid gap-4 lg:grid-cols-2">
        <Card v-if="props.metrics">
          <CardHeader class="flex flex-row items-start justify-between gap-3">
            <div class="grid gap-1">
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
          <CardContent>
            <p
              v-if="props.metrics.recentProjects.length === 0"
              class="rounded-lg border border-dashed border-border px-4 py-8 text-center text-sm text-muted-foreground"
            >
              {{ t('dashboard.recentProjects.empty') }}
            </p>
            <ul v-else class="grid gap-2">
              <li
                v-for="project in props.metrics.recentProjects"
                :key="project.id"
              >
                <Link
                  href="/projects"
                  class="flex items-center justify-between gap-3 rounded-lg border border-border bg-background px-3.5 py-2.5 transition-colors hover:bg-accent/40 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
                >
                  <div class="grid min-w-0 gap-0.5">
                    <span class="truncate text-sm font-medium text-foreground">
                      {{ project.name }}
                    </span>
                    <span class="text-xs text-muted-foreground tabular-nums">
                      {{ formatDate(project.updatedAt) }}
                    </span>
                  </div>
                  <Badge :variant="project.status === 'active' ? 'success' : 'secondary'">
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
          :class="['grid content-start gap-3', !props.metrics ? 'lg:col-span-2' : '']"
        >
          <h2
            id="dashboard-next-steps-heading"
            class="text-sm font-semibold tracking-tight text-foreground"
          >
            {{ t('dashboard.nextSteps') }}
          </h2>
          <ul :class="['grid gap-3', !props.metrics ? 'sm:grid-cols-2' : '']">
            <li v-for="card in destinations" :key="card.href">
              <Link
                :href="card.href"
                class="group flex h-full min-h-20 items-start gap-3 rounded-xl border border-border bg-card p-4 transition-colors hover:bg-accent/40 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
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
        v-if="activeAccount || shell.installedModules.length > 0"
        class="flex flex-wrap gap-x-6 gap-y-2 border-t border-border/60 pt-4 text-xs text-muted-foreground"
      >
        <div v-if="activeAccount" class="flex items-center gap-1.5">
          <dt>{{ t('dashboard.meta.slug') }}</dt>
          <dd class="font-medium text-foreground">
            <code class="tabular-nums">{{ activeAccount.slug }}</code>
          </dd>
        </div>
        <div v-if="activeAccount" class="flex items-center gap-1.5">
          <dt>{{ t('dashboard.meta.kind') }}</dt>
          <dd class="font-medium text-foreground">{{ accountKindLabel }}</dd>
        </div>
        <div v-if="activeAccount" class="flex items-center gap-1.5">
          <dt>{{ t('dashboard.meta.role') }}</dt>
          <dd class="font-medium text-foreground">{{ roleLabel(activeAccount.role) }}</dd>
        </div>
        <div v-if="shell.installedModules.length > 0" class="flex items-center gap-1.5">
          <dt>{{ t('dashboard.meta.modules') }}</dt>
          <dd class="font-medium text-foreground">{{ shell.installedModules.join(', ') }}</dd>
        </div>
      </dl>
    </div>
  </AppLayout>
</template>
