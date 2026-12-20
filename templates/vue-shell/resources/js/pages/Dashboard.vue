<script setup lang="ts">
import { computed, type Component } from 'vue';
import { Head, Link } from '@inertiajs/vue3';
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
} from 'lucide-vue-next';
import AppLayout from '@/layouts/AppLayout.vue';
import Alert from '@/components/ui/Alert.vue';
import AlertDescription from '@/components/ui/AlertDescription.vue';
import AlertTitle from '@/components/ui/AlertTitle.vue';
import { useI18n } from '@/composables/useI18n';
import { useShell } from '@/composables/useShell';
import type { AccountRole, FlashLevel } from '@/types/generated';
import type {
  DashboardAnnouncementDto,
  DashboardPageProps,
} from '@/types/pages';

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

const { shell, user, activeAccount, hasModule, hasPermission, sortedNavigation } = useShell();
const { t, formatDate } = useI18n();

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

const primaryAction = computed<PrimaryAction>(() => {
  if (props.canAccessBilling) {
    return {
      href: '/billing/plans',
      label: t('dashboard.action.billing'),
      icon: CreditCard,
    };
  }
  if (props.canAccessOrganizationSettings && shell.value.accountMode !== 'personal_only') {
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

const canAccessMembers = computed(
  () =>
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
  if (props.canAccessOrganizationSettings && shell.value.accountMode !== 'personal_only') {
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
        <Link
          :href="primaryAction.href"
          class="inline-flex min-h-10 items-center justify-center gap-2 self-start whitespace-nowrap rounded-md bg-primary px-4 py-2 text-sm font-medium text-primary-foreground transition-colors hover:bg-primary/90 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
        >
          <component :is="primaryAction.icon" class="size-4" aria-hidden="true" />
          {{ primaryAction.label }}
        </Link>
      </header>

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

      <section
        v-if="destinations.length > 0"
        aria-labelledby="dashboard-next-steps-heading"
        class="grid gap-3"
      >
        <h2
          id="dashboard-next-steps-heading"
          class="text-sm font-semibold tracking-tight text-foreground"
        >
          {{ t('dashboard.nextSteps') }}
        </h2>
        <ul class="grid gap-3 sm:grid-cols-2">
          <li v-for="card in destinations" :key="card.href">
            <Link
              :href="card.href"
              class="group flex h-full min-h-24 items-start gap-3 rounded-xl border border-border bg-card p-4 transition-colors hover:bg-accent/40 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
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
