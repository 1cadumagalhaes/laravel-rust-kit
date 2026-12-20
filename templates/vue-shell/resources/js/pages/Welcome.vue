<script setup lang="ts">
import { computed } from 'vue';
import { Link } from '@inertiajs/vue3';
import { Building2, CircleCheck, LayoutDashboard, UserRound } from 'lucide-vue-next';
import AuthLayout from '@/layouts/AuthLayout.vue';
import Badge from '@/components/ui/Badge.vue';
import Card from '@/components/ui/Card.vue';
import CardContent from '@/components/ui/CardContent.vue';
import CardDescription from '@/components/ui/CardDescription.vue';
import CardFooter from '@/components/ui/CardFooter.vue';
import CardHeader from '@/components/ui/CardHeader.vue';
import { useI18n } from '@/composables/useI18n';
import { useShell } from '@/composables/useShell';
import type { AccountMode } from '@/types/generated';
import type { WelcomePageProps } from '@/types/pages';

const props = defineProps<WelcomePageProps>();

const { shell, user } = useShell();
const { t, formatNumber } = useI18n();

const ACCOUNT_MODE_LABELS: Record<AccountMode, string> = {
  personal_only: 'Personal accounts only',
  organizations_only: 'Organization accounts only',
  both: 'Personal and organization accounts',
};

const signedIn = computed(() => user.value !== null);
const accountModeLabel = computed(() => ACCOUNT_MODE_LABELS[shell.value.accountMode]);
const moduleCount = computed(() => formatNumber(shell.value.installedModules.length));
const brandInitial = computed(() => {
  const letter = shell.value.appName.trim().charAt(0);
  return letter === '' ? 'K' : letter.toUpperCase();
});

const primaryLinkClass =
  'inline-flex min-h-10 items-center justify-center gap-2 whitespace-nowrap rounded-md bg-primary px-4 py-2 text-sm font-medium text-primary-foreground transition-colors hover:bg-primary/90 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background';
const outlineLinkClass =
  'inline-flex min-h-10 items-center justify-center gap-2 whitespace-nowrap rounded-md border border-input bg-background px-4 py-2 text-sm font-medium text-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background';
</script>

<template>
  <AuthLayout>
    <Card>
      <CardHeader class="gap-3">
        <div class="flex items-center gap-3">
          <span
            class="flex size-11 shrink-0 items-center justify-center rounded-lg bg-primary text-lg font-semibold text-primary-foreground"
            aria-hidden="true"
          >
            {{ brandInitial }}
          </span>
          <div class="grid gap-1">
            <h1 class="text-xl font-semibold leading-none tracking-tight text-foreground">
              {{ t('welcome.title') }}
            </h1>
            <CardDescription>
              {{ t('welcome.description', { app: shell.appName }) }}
            </CardDescription>
          </div>
        </div>
      </CardHeader>

      <CardContent class="grid gap-4">
        <section
          aria-labelledby="welcome-status-heading"
          class="grid gap-3 rounded-lg border border-border bg-muted/40 p-4"
        >
          <h2 id="welcome-status-heading" class="text-sm font-semibold text-foreground">
            Quick status
          </h2>
          <dl class="grid gap-3 text-sm">
            <div class="flex flex-wrap items-center justify-between gap-2">
              <dt class="text-muted-foreground">Session</dt>
              <dd>
                <Badge :variant="signedIn ? 'success' : 'secondary'">
                  <CircleCheck v-if="signedIn" class="size-3" aria-hidden="true" />
                  <UserRound v-else class="size-3" aria-hidden="true" />
                  {{ signedIn ? 'Signed in' : 'Not signed in' }}
                </Badge>
              </dd>
            </div>
            <div class="flex flex-wrap items-center justify-between gap-2">
              <dt class="text-muted-foreground">Account mode</dt>
              <dd>
                <Badge variant="outline">
                  <Building2
                    v-if="shell.accountMode === 'organizations_only'"
                    class="size-3"
                    aria-hidden="true"
                  />
                  <UserRound v-else class="size-3" aria-hidden="true" />
                  {{ accountModeLabel }}
                </Badge>
              </dd>
            </div>
            <div class="flex flex-wrap items-center justify-between gap-2">
              <dt class="text-muted-foreground">Installed modules</dt>
              <dd class="font-medium tabular-nums text-foreground">{{ moduleCount }}</dd>
            </div>
          </dl>
        </section>
      </CardContent>

      <CardFooter class="flex-col items-stretch gap-2">
        <template v-if="signedIn">
          <Link href="/dashboard" :class="primaryLinkClass">
            <LayoutDashboard class="size-4" aria-hidden="true" />
            {{ t('nav.dashboard') }}
          </Link>
        </template>
        <template v-else>
          <Link v-if="props.canLogin" href="/login" :class="primaryLinkClass">
            {{ t('auth.signIn') }}
          </Link>
          <Link v-if="props.canRegister" href="/register" :class="outlineLinkClass">
            {{ t('auth.register') }}
          </Link>
          <p
            v-if="!props.canLogin && !props.canRegister"
            class="text-center text-sm text-muted-foreground"
          >
            Sign-in and registration are currently unavailable.
          </p>
        </template>
      </CardFooter>
    </Card>
  </AuthLayout>
</template>
