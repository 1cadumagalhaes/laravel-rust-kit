<script lang="ts">
  import { Link } from '@inertiajs/svelte';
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
  } from '@lucide/svelte';
  import type { LucideIcon } from '@lucide/svelte';
  import AppLayout from '@/layouts/AppLayout.svelte';
  import Alert from '@/components/ui/Alert.svelte';
  import AlertDescription from '@/components/ui/AlertDescription.svelte';
  import AlertTitle from '@/components/ui/AlertTitle.svelte';
  import { useI18n } from '@/lib/i18n.svelte';
  import { useShell } from '@/lib/shell.svelte';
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

  let {
    announcements = [],
    canAccessBilling = false,
    canAccessOrganizationSettings = false,
  }: DashboardPageProps = $props();

  const shell = useShell();
  const i18n = useI18n();
  const t = i18n.t;
  const formatDate = i18n.formatDate;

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

  const primaryAction = $derived.by<PrimaryAction>(() => {
    if (canAccessBilling) {
      return {
        href: '/billing/plans',
        label: t('dashboard.action.billing'),
        icon: CreditCard,
      };
    }
    if (canAccessOrganizationSettings && shell.props.accountMode !== 'personal_only') {
      return {
        href: '/organizations/settings',
        label: t('dashboard.action.organization'),
        icon: Building2,
      };
    }
    return {
      href: '/settings/profile',
      label: t('dashboard.action.profile'),
      icon: UserRound,
    };
  });

  const ActionIcon = $derived(primaryAction.icon);

  const canAccessMembers = $derived(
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
    if (canAccessOrganizationSettings && shell.props.accountMode !== 'personal_only') {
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
      <Link
        href={primaryAction.href}
        class="inline-flex min-h-10 items-center justify-center gap-2 self-start whitespace-nowrap rounded-md bg-primary px-4 py-2 text-sm font-medium text-primary-foreground transition-colors hover:bg-primary/90 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
      >
        <ActionIcon class="size-4" aria-hidden="true" />
        {primaryAction.label}
      </Link>
    </header>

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
                <div>
                  <Link
                    href={announcement.actionHref}
                    class="inline-flex min-h-10 items-center text-sm font-medium text-primary underline-offset-4 hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
                  >
                    {announcement.actionLabel}
                  </Link>
                </div>
              {/if}
            </div>
          </Alert>
        {/each}
      </section>
    {/if}

    {#if destinations.length > 0}
      <section aria-labelledby="dashboard-next-steps-heading" class="grid gap-3">
        <h2
          id="dashboard-next-steps-heading"
          class="text-sm font-semibold tracking-tight text-foreground"
        >
          {t('dashboard.nextSteps')}
        </h2>
        <ul class="grid gap-3 sm:grid-cols-2">
          {#each destinations as card (card.href)}
            {const CardIcon = $derived(card.icon)}
            <li>
              <Link
                href={card.href}
                class="group flex h-full min-h-24 items-start gap-3 rounded-xl border border-border bg-card p-4 transition-colors hover:bg-accent/40 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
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
