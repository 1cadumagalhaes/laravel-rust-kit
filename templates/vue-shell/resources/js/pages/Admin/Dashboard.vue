<script setup lang="ts">
import { computed, type Component } from 'vue';
import { Head, Link } from '@inertiajs/vue3';
import {
  ArrowRight,
  Building2,
  CreditCard,
  Flag,
  FlaskConical,
  ListChecks,
  ScrollText,
  TriangleAlert,
  Users,
} from 'lucide-vue-next';
import Alert from '@/components/ui/Alert.vue';
import AlertDescription from '@/components/ui/AlertDescription.vue';
import Card from '@/components/ui/Card.vue';
import CardContent from '@/components/ui/CardContent.vue';
import CardDescription from '@/components/ui/CardDescription.vue';
import CardHeader from '@/components/ui/CardHeader.vue';
import CardTitle from '@/components/ui/CardTitle.vue';
import Table from '@/components/ui/Table.vue';
import AppLayout from '@/layouts/AppLayout.vue';
import '@/lib/i18n-admin';
import { useI18n } from '@/composables/useI18n';
import type { AdminDashboardPageProps } from '@/types/admin';

interface KpiCard {
  id: string;
  label: string;
  value: number | null;
  icon: Component;
  href: string;
}

interface DestinationCard {
  href: string;
  title: string;
  description: string;
  icon: Component;
}

const props = defineProps<AdminDashboardPageProps>();
const { t, formatDate, formatNumber } = useI18n();

const LINK_CLASS =
  'inline-flex min-h-10 items-center justify-center gap-2 rounded-md border border-input bg-background px-4 text-sm font-medium text-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background';

const kpis = computed<KpiCard[]>(() => [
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
]);

const destinations = computed<DestinationCard[]>(() => [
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
]);

const unavailableHints = computed<string[]>(() => {
  const hints: string[] = [];
  if (!props.billingAvailable) {
    hints.push(t('admin.dashboard.billingUnavailable'));
  }
  if (!props.jobsAvailable || !props.failedJobsAvailable) {
    hints.push(t('admin.dashboard.jobsUnavailable'));
  }
  return hints;
});
</script>

<template>
  <AppLayout>
    <Head :title="t('admin.dashboard.title')" />

    <div class="flex flex-col gap-6">
      <header class="grid gap-1">
        <h1 class="text-2xl font-semibold tracking-tight">{{ t('admin.dashboard.title') }}</h1>
        <p class="text-sm text-muted-foreground">{{ t('admin.dashboard.description') }}</p>
      </header>

      <Alert v-for="hint in unavailableHints" :key="hint" variant="warning" role="status">
        <TriangleAlert class="mt-0.5 size-5 shrink-0 text-warning" aria-hidden="true" />
        <AlertDescription class="text-foreground/90">{{ hint }}</AlertDescription>
      </Alert>

      <section class="grid gap-4 sm:grid-cols-2 lg:grid-cols-4" aria-label="Admin summary">
        <Link
          v-for="kpi in kpis"
          :key="kpi.id"
          :href="kpi.href"
          class="group block rounded-xl focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
        >
          <Card class="h-full transition-colors group-hover:bg-accent/40">
            <CardHeader class="gap-2">
              <CardDescription class="flex items-center gap-2">
                <component :is="kpi.icon" class="size-4 shrink-0" aria-hidden="true" />
                {{ kpi.label }}
              </CardDescription>
              <CardTitle as="h2" class="text-2xl tabular-nums">
                {{ kpi.value === null ? t('admin.dash') : formatNumber(kpi.value) }}
              </CardTitle>
            </CardHeader>
            <CardContent>
              <p v-if="kpi.value === null" class="text-xs text-muted-foreground">
                {{ t('admin.unavailable') }}
              </p>
              <p v-else class="text-xs font-medium text-primary">{{ t('admin.actions.view') }}</p>
            </CardContent>
          </Card>
        </Link>
      </section>

      <section aria-labelledby="admin-quick-links-heading" class="grid gap-3">
        <h2
          id="admin-quick-links-heading"
          class="text-sm font-semibold tracking-tight text-foreground"
        >
          {{ t('admin.dashboard.quickLinks') }}
        </h2>
        <ul class="grid gap-3 sm:grid-cols-2 lg:grid-cols-3">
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

      <Card>
        <CardHeader class="flex flex-col gap-3 sm:flex-row sm:items-start sm:justify-between">
          <div class="grid gap-1.5">
            <CardTitle as="h2">{{ t('admin.dashboard.recentAudit') }}</CardTitle>
            <CardDescription>{{ t('admin.audit.description') }}</CardDescription>
          </div>
          <Link href="/admin/audit" :class="LINK_CLASS">
            <ScrollText class="size-4" aria-hidden="true" />
            {{ t('admin.dashboard.viewAllAudit') }}
          </Link>
        </CardHeader>
        <CardContent>
          <div
            v-if="props.recentAuditEvents.length === 0"
            class="flex flex-col items-center gap-2 rounded-lg border border-dashed border-border px-6 py-10 text-center"
          >
            <ScrollText class="size-6 text-muted-foreground" aria-hidden="true" />
            <p class="text-sm font-medium">{{ t('admin.audit.emptyRecent') }}</p>
          </div>

          <Table v-else :caption="t('admin.dashboard.recentAudit')">
            <thead>
              <tr>
                <th scope="col">{{ t('admin.audit.occurredAt') }}</th>
                <th scope="col">{{ t('admin.audit.action') }}</th>
                <th scope="col">{{ t('admin.audit.actor') }}</th>
                <th scope="col">{{ t('admin.audit.account') }}</th>
                <th scope="col">{{ t('admin.audit.target') }}</th>
              </tr>
            </thead>
            <tbody>
              <tr v-for="event in props.recentAuditEvents" :key="event.id">
                <td class="whitespace-nowrap tabular-nums">
                  {{ formatDate(event.occurredAt) || t('admin.dash') }}
                </td>
                <td>
                  <code class="font-mono text-xs">{{ event.action }}</code>
                </td>
                <td>
                  <code v-if="event.actorId" class="font-mono text-xs">{{ event.actorId }}</code>
                  <span v-else class="text-muted-foreground">{{ t('admin.dash') }}</span>
                </td>
                <td>
                  <code v-if="event.accountId" class="font-mono text-xs">{{ event.accountId }}</code>
                  <span v-else class="text-muted-foreground">{{ t('admin.dash') }}</span>
                </td>
                <td>
                  <span v-if="event.targetType || event.targetId" class="flex flex-col gap-0.5">
                    <span v-if="event.targetType" class="text-xs text-muted-foreground">
                      {{ event.targetType }}
                    </span>
                    <code v-if="event.targetId" class="font-mono text-xs">{{ event.targetId }}</code>
                  </span>
                  <span v-else class="text-muted-foreground">{{ t('admin.dash') }}</span>
                </td>
              </tr>
            </tbody>
          </Table>
        </CardContent>
      </Card>
    </div>
  </AppLayout>
</template>
