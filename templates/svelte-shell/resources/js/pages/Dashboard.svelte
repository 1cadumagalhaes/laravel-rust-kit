<script lang="ts">
  import { Link, router } from '@inertiajs/svelte';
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
  } from '@lucide/svelte';
  import type { LucideIcon } from '@lucide/svelte';
  import AppLayout from '@/layouts/AppLayout.svelte';
  import AreaLineChart from '@/components/charts/AreaLineChart.svelte';
  import BarBreakdownChart from '@/components/charts/BarBreakdownChart.svelte';
  import Alert from '@/components/ui/Alert.svelte';
  import AlertDescription from '@/components/ui/AlertDescription.svelte';
  import AlertTitle from '@/components/ui/AlertTitle.svelte';
  import Badge from '@/components/ui/Badge.svelte';
  import Button from '@/components/ui/Button.svelte';
  import Card from '@/components/ui/Card.svelte';
  import CardContent from '@/components/ui/CardContent.svelte';
  import CardDescription from '@/components/ui/CardDescription.svelte';
  import CardHeader from '@/components/ui/CardHeader.svelte';
  import CardTitle from '@/components/ui/CardTitle.svelte';
  import { useI18n } from '@/lib/i18n.svelte';
  import { useShell } from '@/lib/shell.svelte';
  import { hasStoredPreset, hasStoredTheme } from '@/lib/theme.svelte';
  import { cn } from '@/lib/utils';
  import type { AccountRole, FlashLevel } from '@/types/generated';
  import type { DashboardAnnouncementDto, DashboardPageProps } from '@/types/pages';

  const ONBOARDING_DISMISSED_KEY = 'svelte-shell:dashboard-onboarding-dismissed';
  const ONBOARDING_COMPLETED_KEY = 'svelte-shell:onboarding-completed';

  const RANGE_OPTIONS = ['7d', '30d', '90d'] as const;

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

  let {
    announcements = [],
    canAccessBilling = false,
    canAccessOrganizationSettings = false,
    metrics = null,
  }: DashboardPageProps = $props();

  const shell = useShell();
  const i18n = useI18n();
  const t = i18n.t;
  const formatDate = i18n.formatDate;
  const formatMoney = i18n.formatMoney;
  const formatNumber = i18n.formatNumber;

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

  let onboardingDismissed = $state(readLocalFlag(ONBOARDING_DISMISSED_KEY));
  let onboardingCompleted = $state(readLocalFlag(ONBOARDING_COMPLETED_KEY));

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

  function dismissOnboarding(): void {
    onboardingDismissed = true;
    writeLocalFlag(ONBOARDING_DISMISSED_KEY, true);
  }

  function reopenOnboarding(): void {
    onboardingDismissed = false;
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

  const isPersonalAccount = $derived(shell.activeAccount?.kind === 'personal');

  const accountKindLabel = $derived(
    shell.activeAccount?.kind === 'organization'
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

  const activeRange = $derived.by<string>(() => {
    const range = metrics?.range;
    return range && RANGE_OPTIONS.includes(range as (typeof RANGE_OPTIONS)[number])
      ? range
      : '30d';
  });

  function changeRange(range: string): void {
    router.get('/dashboard', { range }, { preserveState: true, preserveScroll: true });
  }

  const onboardingSteps = $derived([
    {
      id: 'profile',
      label: t('dashboard.onboarding.steps.profile'),
      done: Boolean(shell.user?.name?.trim()),
    },
    {
      id: 'workspace',
      label: t('dashboard.onboarding.steps.workspace'),
      done:
        shell.activeAccount?.kind === 'organization' ||
        shell.accounts.some((account) => account.kind === 'organization') ||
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
  ]);

  const onboardingDoneCount = $derived(onboardingSteps.filter((step) => step.done).length);

  const onboardingProgressPct = $derived(
    Math.round((onboardingDoneCount / onboardingSteps.length) * 100),
  );

  const announcementViews = $derived.by<AnnouncementView[]>(() => {
    const views = (announcements ?? []).map((announcement) => ({
      ...announcement,
      appearance: ANNOUNCEMENT_APPEARANCE[announcement.level],
      publishedLabel: formatDate(announcement.publishedAt),
    }));
    const needsAction = views.filter((view) => view.actionHref && view.actionLabel);
    const informational = views.filter((view) => !(view.actionHref && view.actionLabel));
    return [...needsAction, ...informational];
  });

  const canShowOrgSettings = $derived(
    Boolean(canAccessOrganizationSettings) &&
      shell.props.accountMode !== 'personal_only' &&
      !isPersonalAccount,
  );

  const primaryAction = $derived.by<PrimaryAction>(() => {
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
  });

  const ActionIcon = $derived(primaryAction.icon);

  const canAccessMembers = $derived(
    !isPersonalAccount &&
      shell.props.accountMode !== 'personal_only' &&
      shell.hasModule('tenancy') &&
      (shell.hasPermission('tenancy.members.read') ||
        shell.sortedNavigation.some((item) => {
          const path = item.href.split('?')[0]?.replace(/\/+$/, '') ?? '';
          return path === '/settings/members' || path === '/organizations/members';
        })),
  );

  const canAccessSecurity = $derived(
    shell.hasModule('auth') &&
      (shell.hasPermission('auth.sessions.manage') ||
        shell.sortedNavigation.some((item) => {
          const path = item.href.split('?')[0]?.replace(/\/+$/, '') ?? '';
          return path === '/settings/security';
        })),
  );

  const destinations = $derived.by<DestinationCard[]>(() => {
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
  });

  const revenueChartData = $derived(
    (metrics?.revenueSeries ?? []).map((point) => ({
      label: point.label,
      value: point.revenueMinor,
      secondary: point.events,
    })),
  );

  const providerChartData = $derived(
    (metrics?.providerBreakdown ?? []).map((entry) => ({
      label: providerLabel(entry.provider),
      value: entry.revenueMinor,
      meta: `${entry.sharePct.toFixed(1)}% · ${entry.paymentsCount}`,
    })),
  );

  const hasNewMetricsFlag = $derived(Boolean(shell.activeFlags['dashboard.new_metrics']));

  function formatMoneyValue(minorUnits: number): string {
    return formatMoney({ minorUnits, currency: metrics?.currency ?? 'BRL' });
  }
</script>

<svelte:head>
  <title>{t('nav.dashboard')}</title>
</svelte:head>

<AppLayout>
  <div class="grid gap-6">
    <header class="flex flex-wrap items-start justify-between gap-4">
      <div class="grid gap-1">
        <h1 class="text-2xl font-semibold tracking-tight text-foreground">
          {shell.user ? t('dashboard.welcome', { name: shell.user.name }) : t('nav.dashboard')}
        </h1>
        {#if shell.activeAccount}
          <p class="text-sm text-muted-foreground">
            {shell.activeAccount.name}<span aria-hidden="true"> · </span>{roleLabel(
              shell.activeAccount.role,
            )}
          </p>
        {/if}
      </div>

      <div class="flex flex-wrap items-center gap-2">
        {#if onboardingDismissed}
          <button
            type="button"
            class="inline-flex min-h-10 items-center justify-center gap-1.5 rounded-md border border-border bg-background px-3 py-2 text-xs font-medium text-muted-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
            onclick={reopenOnboarding}
          >
            <Sparkles class="size-3.5" aria-hidden="true" />
            {t('dashboard.onboarding.reopen')}
          </button>
        {/if}

        {#if metrics}
          <div
            role="group"
            aria-label={t('dashboard.range.label')}
            class="inline-flex rounded-lg border border-border bg-muted p-0.5"
          >
            {#each RANGE_OPTIONS as range (range)}
              <button
                type="button"
                aria-pressed={activeRange === range}
                class={cn(
                  'min-h-10 rounded-md px-3 text-xs font-medium transition-colors tabular-nums focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring',
                  activeRange === range
                    ? 'bg-background text-foreground shadow-sm'
                    : 'text-muted-foreground hover:text-foreground',
                )}
                onclick={() => changeRange(range)}
              >
                {t(`dashboard.range.${range}`)}
              </button>
            {/each}
          </div>
        {/if}

        <Link
          href={primaryAction.href}
          class="inline-flex min-h-10 items-center justify-center gap-2 self-start whitespace-nowrap rounded-md bg-primary px-4 py-2 text-sm font-medium text-primary-foreground transition-colors hover:bg-primary/90 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
        >
          <ActionIcon class="size-4" aria-hidden="true" />
          {primaryAction.label}
        </Link>
      </div>
    </header>

    {#if !onboardingDismissed}
      <Card class="border-primary/25 bg-primary/5">
        <CardHeader class="flex flex-row items-start justify-between gap-4 pb-3">
          <div class="grid gap-1">
            <div class="flex flex-wrap items-center gap-2">
              <CardTitle as="h2" class="text-base">{t('dashboard.onboarding.title')}</CardTitle>
              <Badge variant="secondary" class="tabular-nums">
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
            class="-me-1 -mt-1 inline-flex min-h-10 min-w-10 shrink-0 items-center justify-center rounded-lg text-muted-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
            aria-label={t('dashboard.onboarding.dismiss')}
            onclick={dismissOnboarding}
          >
            <X class="size-4" aria-hidden="true" />
          </button>
        </CardHeader>

        <CardContent class="grid gap-4">
          <div class="h-2 w-full overflow-hidden rounded-full bg-background/80" aria-hidden="true">
            <div
              class="h-full rounded-full bg-primary transition-[width] duration-300 ease-out"
              style="width: {onboardingProgressPct}%"
            ></div>
          </div>

          <ul class="grid gap-2 sm:grid-cols-2 lg:grid-cols-4">
            {#each onboardingSteps as step (step.id)}
              <li
                class="flex items-center gap-2 rounded-lg border border-border/80 bg-card px-3 py-2 text-xs"
              >
                {#if step.done}
                  <CheckCircle2 class="size-4 shrink-0 text-success" aria-hidden="true" />
                {:else}
                  <Circle class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" />
                {/if}
                <span class={step.done ? 'font-medium text-foreground' : 'text-muted-foreground'}>
                  {step.label}
                </span>
              </li>
            {/each}
          </ul>

          <div class="flex flex-wrap items-center justify-end gap-2">
            <Button variant="ghost" size="sm" type="button" onclick={dismissOnboarding}>
              {t('dashboard.onboarding.dismiss')}
            </Button>
            <Link
              href="/onboarding"
              class="inline-flex min-h-10 items-center justify-center gap-1.5 rounded-md bg-primary px-4 text-sm font-medium text-primary-foreground transition-colors hover:bg-primary/90 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
            >
              {t('dashboard.onboarding.cta')}
              <ArrowRight class="size-4" aria-hidden="true" />
            </Link>
          </div>
        </CardContent>
      </Card>
    {/if}

    {#if announcementViews.length > 0}
      <section aria-labelledby="dashboard-announcements-heading" class="grid gap-3">
        <h2
          id="dashboard-announcements-heading"
          class="text-sm font-semibold tracking-tight text-foreground"
        >
          {t('dashboard.announcements')}
        </h2>
        {#each announcementViews as announcement (announcement.id)}
          {const Icon = $derived(announcement.appearance.icon)}
          <Alert variant={announcement.appearance.variant}>
            <Icon
              class={cn('mt-0.5 size-5 shrink-0', announcement.appearance.iconClass)}
              aria-hidden="true"
            />
            <div class="grid flex-1 gap-1.5">
              <div class="flex flex-wrap items-center gap-2">
                <AlertTitle>{announcement.title}</AlertTitle>
                <span class="text-xs font-medium text-muted-foreground">
                  {t(announcement.appearance.labelKey)}
                </span>
                {#if announcement.publishedLabel}
                  <time
                    datetime={announcement.publishedAt ?? undefined}
                    class="text-xs text-muted-foreground tabular-nums"
                  >
                    {announcement.publishedLabel}
                  </time>
                {/if}
              </div>
              <AlertDescription class="text-foreground/90">{announcement.body}</AlertDescription>
              {#if announcement.actionHref && announcement.actionLabel}
                {const safeHref = $derived(safeActionHref(announcement.actionHref));}
                {#if safeHref}
                  <div>
                    {#if safeHref.startsWith('http://') || safeHref.startsWith('https://')}
                      <a
                        href={safeHref}
                        target="_blank"
                        rel="noopener noreferrer"
                        class="inline-flex min-h-10 items-center text-sm font-medium text-primary underline-offset-4 hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
                      >
                        {announcement.actionLabel}
                      </a>
                    {:else}
                      <Link
                        href={safeHref}
                        class="inline-flex min-h-10 items-center text-sm font-medium text-primary underline-offset-4 hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
                      >
                        {announcement.actionLabel}
                      </Link>
                    {/if}
                  </div>
                {/if}
              {/if}
            </div>
          </Alert>
        {/each}
      </section>
    {/if}

    {#if metrics}
      <section class="grid gap-4 sm:grid-cols-2 lg:grid-cols-4">
        <Card>
          <CardContent class="grid gap-1.5 p-5">
            <div
              class="flex items-center justify-between gap-2 text-xs font-medium text-muted-foreground"
            >
              <span>{t('dashboard.kpi.mrr')}</span>
              <TrendingUp class="size-4 shrink-0" aria-hidden="true" />
            </div>
            <p class="text-2xl font-semibold tracking-tight text-foreground tabular-nums">
              {formatMoneyValue(metrics.mrrMinor)}
            </p>
            <p class="text-xs text-muted-foreground tabular-nums">
              {t(`dashboard.range.${activeRange}`)}
            </p>
          </CardContent>
        </Card>

        <Card>
          <CardContent class="grid gap-1.5 p-5">
            <div
              class="flex items-center justify-between gap-2 text-xs font-medium text-muted-foreground"
            >
              <span>{t('dashboard.kpi.activeProjects')}</span>
              <FolderKanban class="size-4 shrink-0" aria-hidden="true" />
            </div>
            <p class="text-2xl font-semibold tracking-tight text-foreground tabular-nums">
              {formatNumber(metrics.activeProjects)}
            </p>
            <p class="text-xs text-muted-foreground tabular-nums">
              {t('dashboard.kpi.projectsOfTotal', { total: metrics.totalProjects })}
            </p>
          </CardContent>
        </Card>

        {#if !isPersonalAccount}
          <Card>
            <CardContent class="grid gap-1.5 p-5">
              <div
                class="flex items-center justify-between gap-2 text-xs font-medium text-muted-foreground"
              >
                <span>{t('dashboard.kpi.members')}</span>
                <Users class="size-4 shrink-0" aria-hidden="true" />
              </div>
              <p class="text-2xl font-semibold tracking-tight text-foreground tabular-nums">
                {formatNumber(metrics.membersCount)}
              </p>
              <p class="text-xs text-muted-foreground tabular-nums">
                {t('dashboard.kpi.storage', { size: formatBytes(metrics.storageBytes) })}
              </p>
            </CardContent>
          </Card>
        {:else}
          <Card>
            <CardContent class="grid gap-1.5 p-5">
              <div
                class="flex items-center justify-between gap-2 text-xs font-medium text-muted-foreground"
              >
                <span>{t('nav.storage')}</span>
                <HardDrive class="size-4 shrink-0" aria-hidden="true" />
              </div>
              <p class="text-2xl font-semibold tracking-tight text-foreground tabular-nums">
                {formatBytes(metrics.storageBytes)}
              </p>
              <p class="text-xs text-muted-foreground tabular-nums">
                {t('dashboard.kpi.storageObjects', { count: metrics.storageObjectsCount })}
              </p>
            </CardContent>
          </Card>
        {/if}

        <Card>
          <CardContent class="grid gap-1.5 p-5">
            <div
              class="flex items-center justify-between gap-2 text-xs font-medium text-muted-foreground"
            >
              <span>{t('dashboard.kpi.unreadNotifications')}</span>
              <Bell class="size-4 shrink-0" aria-hidden="true" />
            </div>
            <p class="text-2xl font-semibold tracking-tight text-foreground tabular-nums">
              {formatNumber(shell.unreadNotificationsCount)}
            </p>
            <p class="text-xs text-muted-foreground tabular-nums">
              {t('dashboard.kpi.apiKeys')}: {formatNumber(metrics.apiKeysCount)}
            </p>
          </CardContent>
        </Card>
      </section>

      <section class="grid gap-4 lg:grid-cols-2">
        <Card>
          <CardHeader>
            <CardTitle as="h2" class="text-base">{t('dashboard.charts.revenueTitle')}</CardTitle>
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
            <CardTitle as="h2" class="text-base">{t('dashboard.charts.providerTitle')}</CardTitle>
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
    {/if}

    <Card
      class={hasNewMetricsFlag
        ? 'border-primary/40 bg-primary/5'
        : 'border-dashed border-border bg-muted/30'}
    >
      <CardHeader class="flex flex-col gap-2 sm:flex-row sm:items-start sm:justify-between">
        <div class="grid gap-1">
          <div class="flex flex-wrap items-center gap-2">
            <Flag class="size-4 shrink-0 text-primary" aria-hidden="true" />
            <CardTitle as="h2" class="text-base">
              {hasNewMetricsFlag ? t('dashboard.flags.onTitle') : t('dashboard.flags.offTitle')}
            </CardTitle>
            <Badge variant={hasNewMetricsFlag ? 'success' : 'outline'}>
              {hasNewMetricsFlag ? t('dashboard.flags.badgeOn') : t('dashboard.flags.badgeOff')}
            </Badge>
          </div>
          <CardDescription>
            {hasNewMetricsFlag
              ? t('dashboard.flags.onDescription')
              : t('dashboard.flags.offDescription')}
          </CardDescription>
        </div>

        <div class="flex flex-wrap items-center gap-2">
          {#if hasNewMetricsFlag}
            <Link
              href="/analytics"
              class="inline-flex min-h-10 items-center gap-1.5 rounded-md border border-border bg-background px-3 text-xs font-medium text-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
            >
              {t('analytics.title')}
              <ArrowRight class="size-3.5" aria-hidden="true" />
            </Link>
          {/if}
          <Link
            href="/admin/flags"
            class="inline-flex min-h-10 items-center gap-1.5 rounded-md border border-border bg-background px-3 text-xs font-medium text-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
          >
            {t('dashboard.flags.manageLink')}
          </Link>
        </div>
      </CardHeader>

      {#if hasNewMetricsFlag && metrics?.featureFlagStats}
        <CardContent>
          <dl class="grid gap-3 sm:grid-cols-3">
            <div class="grid gap-1 rounded-lg border border-border bg-card p-3.5">
              <dt class="text-xs font-medium text-muted-foreground">
                {t('dashboard.flags.retentionLabel')}
              </dt>
              <dd class="text-xl font-semibold text-foreground tabular-nums">
                {metrics.featureFlagStats.cohortRetentionPct.toFixed(1)}%
              </dd>
            </div>
            <div class="grid gap-1 rounded-lg border border-border bg-card p-3.5">
              <dt class="text-xs font-medium text-muted-foreground">
                {t('dashboard.flags.conversionLabel')}
              </dt>
              <dd class="text-xl font-semibold text-foreground tabular-nums">
                {metrics.featureFlagStats.conversionRatePct.toFixed(1)}%
              </dd>
            </div>
            <div class="grid gap-1 rounded-lg border border-border bg-card p-3.5">
              <dt class="text-xs font-medium text-muted-foreground">
                {t('dashboard.flags.experimentsLabel')}
              </dt>
              <dd class="text-xl font-semibold text-foreground tabular-nums">
                {formatNumber(metrics.featureFlagStats.activeExperiments)}
              </dd>
            </div>
          </dl>
        </CardContent>
      {/if}
    </Card>

    <div class="grid gap-4 lg:grid-cols-2">
      {#if metrics}
        <Card>
          <CardHeader class="flex flex-row items-start justify-between gap-3">
            <div class="grid gap-1">
              <CardTitle as="h2" class="text-base">{t('dashboard.recentProjects.title')}</CardTitle>
              <CardDescription>{t('dashboard.recentProjects.description')}</CardDescription>
            </div>
            <Link
              href="/projects"
              class="inline-flex min-h-10 shrink-0 items-center gap-1 rounded-md px-2 text-xs font-medium text-primary underline-offset-4 hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
            >
              {t('dashboard.recentProjects.viewAll')}
              <ArrowRight class="size-3.5" aria-hidden="true" />
            </Link>
          </CardHeader>
          <CardContent>
            {#if metrics.recentProjects.length === 0}
              <p
                class="rounded-lg border border-dashed border-border px-4 py-8 text-center text-sm text-muted-foreground"
              >
                {t('dashboard.recentProjects.empty')}
              </p>
            {:else}
              <ul class="grid gap-2">
                {#each metrics.recentProjects as project (project.id)}
                  <li>
                    <Link
                      href="/projects"
                      class="flex items-center justify-between gap-3 rounded-lg border border-border bg-background px-3.5 py-2.5 transition-colors hover:bg-accent/40 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
                    >
                      <div class="grid min-w-0 gap-0.5">
                        <span class="truncate text-sm font-medium text-foreground">
                          {project.name}
                        </span>
                        <span class="text-xs text-muted-foreground tabular-nums">
                          {formatDate(project.updatedAt)}
                        </span>
                      </div>
                      <Badge variant={project.status === 'active' ? 'success' : 'secondary'}>
                        {project.status === 'active'
                          ? t('dashboard.recentProjects.statusActive')
                          : t('dashboard.recentProjects.statusArchived')}
                      </Badge>
                    </Link>
                  </li>
                {/each}
              </ul>
            {/if}
          </CardContent>
        </Card>
      {/if}

      {#if destinations.length > 0}
        <section
          aria-labelledby="dashboard-next-steps-heading"
          class={cn('grid content-start gap-3', !metrics ? 'lg:col-span-2' : '')}
        >
          <h2
            id="dashboard-next-steps-heading"
            class="text-sm font-semibold tracking-tight text-foreground"
          >
            {t('dashboard.nextSteps')}
          </h2>
          <ul class={cn('grid gap-3', !metrics ? 'sm:grid-cols-2' : '')}>
            {#each destinations as card (card.href)}
              {const CardIcon = $derived(card.icon)}
              <li>
                <Link
                  href={card.href}
                  class="group flex h-full min-h-20 items-start gap-3 rounded-xl border border-border bg-card p-4 transition-colors hover:bg-accent/40 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
                >
                  <span
                    class="flex size-9 shrink-0 items-center justify-center rounded-lg bg-primary/10 text-primary"
                    aria-hidden="true"
                  >
                    <CardIcon class="size-4" />
                  </span>
                  <span class="grid min-w-0 flex-1 gap-1">
                    <span class="text-sm font-semibold text-foreground">{card.title}</span>
                    <span class="text-sm leading-snug text-muted-foreground">
                      {card.description}
                    </span>
                  </span>
                  <ArrowRight
                    class="mt-0.5 size-4 shrink-0 text-muted-foreground transition-transform group-hover:translate-x-0.5"
                    aria-hidden="true"
                  />
                </Link>
              </li>
            {/each}
          </ul>
        </section>
      {/if}
    </div>

    {#if shell.activeAccount || shell.props.installedModules.length > 0}
      <dl
        class="flex flex-wrap gap-x-6 gap-y-2 border-t border-border/60 pt-4 text-xs text-muted-foreground"
      >
        {#if shell.activeAccount}
          <div class="flex items-center gap-1.5">
            <dt>{t('dashboard.meta.slug')}</dt>
            <dd class="font-medium text-foreground">
              <code class="tabular-nums">{shell.activeAccount.slug}</code>
            </dd>
          </div>
          <div class="flex items-center gap-1.5">
            <dt>{t('dashboard.meta.kind')}</dt>
            <dd class="font-medium text-foreground">{accountKindLabel}</dd>
          </div>
          <div class="flex items-center gap-1.5">
            <dt>{t('dashboard.meta.role')}</dt>
            <dd class="font-medium text-foreground">{roleLabel(shell.activeAccount.role)}</dd>
          </div>
        {/if}
        {#if shell.props.installedModules.length > 0}
          <div class="flex items-center gap-1.5">
            <dt>{t('dashboard.meta.modules')}</dt>
            <dd class="font-medium text-foreground">{shell.props.installedModules.join(', ')}</dd>
          </div>
        {/if}
      </dl>
    {/if}
  </div>
</AppLayout>
