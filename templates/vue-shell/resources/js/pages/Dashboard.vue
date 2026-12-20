<script setup lang="ts">
import { computed, type Component } from 'vue';
import { Link } from '@inertiajs/vue3';
import {
  Building2,
  Check,
  CircleAlert,
  CircleCheck,
  CreditCard,
  Info,
  Palette,
  ShieldCheck,
  TriangleAlert,
  UserRound,
} from 'lucide-vue-next';
import AppLayout from '@/layouts/AppLayout.vue';
import Alert from '@/components/ui/Alert.vue';
import AlertDescription from '@/components/ui/AlertDescription.vue';
import AlertTitle from '@/components/ui/AlertTitle.vue';
import Badge from '@/components/ui/Badge.vue';
import Card from '@/components/ui/Card.vue';
import CardContent from '@/components/ui/CardContent.vue';
import CardDescription from '@/components/ui/CardDescription.vue';
import CardHeader from '@/components/ui/CardHeader.vue';
import CardTitle from '@/components/ui/CardTitle.vue';
import { useI18n } from '@/composables/useI18n';
import { useShell } from '@/composables/useShell';
import type { AccountMode, AccountRole, FlashLevel } from '@/types/generated';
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

interface QuickLink {
  href: string;
  label: string;
  description: string;
  icon: Component;
}

const props = defineProps<DashboardPageProps>();

const { shell, user, activeAccount, accounts } = useShell();
const { t, formatDate, formatNumber } = useI18n();

const ACCOUNT_MODE_LABELS: Record<AccountMode, string> = {
  personal_only: 'Personal accounts only',
  organizations_only: 'Organization accounts only',
  both: 'Personal and organization accounts',
};

const ACCOUNT_MODE_HELP: Record<AccountMode, string> = {
  personal_only:
    'This application uses personal accounts only, so organization management is hidden.',
  organizations_only:
    'This application uses organization accounts only. Switch organizations from the header menu.',
  both: 'This application supports both personal and organization accounts. Switch between them from the header menu.',
};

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

const accountModeLabel = computed(() => ACCOUNT_MODE_LABELS[shell.value.accountMode]);
const accountModeHelp = computed(() => ACCOUNT_MODE_HELP[shell.value.accountMode]);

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

const announcementViews = computed<AnnouncementView[]>(() =>
  (props.announcements ?? []).map((announcement) => ({
    ...announcement,
    appearance: ANNOUNCEMENT_APPEARANCE[announcement.level],
    publishedLabel: formatDate(announcement.publishedAt),
  })),
);

const quickLinks = computed<QuickLink[]>(() => {
  const links: QuickLink[] = [
    {
      href: '/settings/profile',
      label: t('nav.profile'),
      description: t('settings.profile.description'),
      icon: UserRound,
    },
    {
      href: '/settings/security',
      label: t('nav.security'),
      description: t('settings.security.description'),
      icon: ShieldCheck,
    },
    {
      href: '/settings/appearance',
      label: t('nav.appearance'),
      description: t('settings.appearance.description'),
      icon: Palette,
    },
  ];
  if (props.canAccessOrganizationSettings && shell.value.accountMode !== 'personal_only') {
    links.push({
      href: '/organizations/settings',
      label: t('org.settings.title'),
      description: t('org.settings.description'),
      icon: Building2,
    });
  }
  if (props.canAccessBilling) {
    links.push({
      href: '/billing/plans',
      label: t('billing.plans.title'),
      description: t('billing.plans.description'),
      icon: CreditCard,
    });
  }
  return links;
});
</script>

<template>
  <AppLayout>
    <div class="grid gap-6">
      <header class="grid gap-1">
        <h1 class="text-2xl font-semibold tracking-tight text-foreground">
          {{ t('nav.dashboard') }}
        </h1>
        <p v-if="user" class="text-sm text-muted-foreground">
          Welcome back, {{ user.name }}.
        </p>
      </header>

      <section
        v-if="announcementViews.length > 0"
        aria-labelledby="dashboard-announcements-heading"
        class="grid gap-3"
      >
        <h2 id="dashboard-announcements-heading" class="text-lg font-semibold tracking-tight">
          Announcements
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

      <Card>
        <CardHeader>
          <CardTitle as="h2" class="text-lg">Active account</CardTitle>
        </CardHeader>
        <CardContent class="grid gap-4">
          <div
            v-if="activeAccount"
            class="flex flex-wrap items-start justify-between gap-3"
          >
            <div class="flex min-w-0 items-center gap-3">
              <span
                class="flex size-10 shrink-0 items-center justify-center rounded-lg bg-secondary text-secondary-foreground"
                aria-hidden="true"
              >
                <Building2
                  v-if="activeAccount.kind === 'organization'"
                  class="size-5"
                  aria-hidden="true"
                />
                <UserRound v-else class="size-5" aria-hidden="true" />
              </span>
              <div class="grid min-w-0 gap-1">
                <h3 class="truncate text-base font-semibold text-foreground">
                  {{ activeAccount.name }}
                </h3>
                <p class="truncate text-sm text-muted-foreground">
                  <code class="tabular-nums">{{ activeAccount.slug }}</code>
                </p>
              </div>
            </div>
            <div class="flex flex-wrap items-center gap-2">
              <Badge variant="outline">
                <Building2
                  v-if="activeAccount.kind === 'organization'"
                  class="size-3"
                  aria-hidden="true"
                />
                <UserRound v-else class="size-3" aria-hidden="true" />
                {{ accountKindLabel }}
              </Badge>
              <Badge variant="secondary">
                <ShieldCheck class="size-3" aria-hidden="true" />
                {{ roleLabel(activeAccount.role) }}
              </Badge>
            </div>
          </div>
          <p v-else class="text-sm text-muted-foreground">
            No active account is selected for this session.
          </p>

          <dl class="grid gap-2 text-sm sm:grid-cols-2">
            <div
              class="flex flex-wrap items-center justify-between gap-2 rounded-md border border-border bg-muted/30 px-3 py-2"
            >
              <dt class="text-muted-foreground">Account mode</dt>
              <dd class="font-medium text-foreground">{{ accountModeLabel }}</dd>
            </div>
            <div
              v-if="shell.accountMode !== 'personal_only'"
              class="flex flex-wrap items-center justify-between gap-2 rounded-md border border-border bg-muted/30 px-3 py-2"
            >
              <dt class="text-muted-foreground">Accounts</dt>
              <dd class="font-medium tabular-nums text-foreground">
                {{ formatNumber(accounts.length) }}
              </dd>
            </div>
          </dl>
          <p class="text-sm text-muted-foreground">{{ accountModeHelp }}</p>
        </CardContent>
      </Card>

      <Card>
        <CardHeader>
          <CardTitle as="h2" class="text-lg">Installed modules</CardTitle>
        </CardHeader>
        <CardContent>
          <ul v-if="shell.installedModules.length > 0" class="flex flex-wrap gap-2">
            <li v-for="moduleId in shell.installedModules" :key="moduleId">
              <Badge variant="outline">
                <Check class="size-3" aria-hidden="true" />
                {{ moduleId }}
              </Badge>
            </li>
          </ul>
          <p v-else class="text-sm text-muted-foreground">{{ t('common.empty') }}</p>
        </CardContent>
      </Card>

      <section aria-labelledby="dashboard-links-heading" class="grid gap-3">
        <h2 id="dashboard-links-heading" class="text-lg font-semibold tracking-tight">
          Quick links
        </h2>
        <ul class="grid gap-4 sm:grid-cols-2 lg:grid-cols-3">
          <li v-for="link in quickLinks" :key="link.href">
            <Link
              :href="link.href"
              class="group block h-full rounded-xl focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
            >
              <Card class="h-full transition-colors group-hover:bg-accent/40">
                <CardHeader>
                  <div class="flex items-center gap-2">
                    <component
                      :is="link.icon"
                      class="size-4 shrink-0 text-primary"
                      aria-hidden="true"
                    />
                    <CardTitle as="h3" class="text-base">{{ link.label }}</CardTitle>
                  </div>
                  <CardDescription>{{ link.description }}</CardDescription>
                </CardHeader>
              </Card>
            </Link>
          </li>
        </ul>
      </section>
    </div>
  </AppLayout>
</template>
