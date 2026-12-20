<script setup lang="ts">
import { computed, ref, watch } from 'vue';
import { Head, Link, useForm } from '@inertiajs/vue3';
import {
  ArrowLeft,
  Building2,
  ShieldBan,
  ShieldCheck,
  ShieldOff,
  UserRound,
} from 'lucide-vue-next';
import Alert from '@/components/ui/Alert.vue';
import AlertDescription from '@/components/ui/AlertDescription.vue';
import Badge from '@/components/ui/Badge.vue';
import Button from '@/components/ui/Button.vue';
import Card from '@/components/ui/Card.vue';
import CardContent from '@/components/ui/CardContent.vue';
import CardDescription from '@/components/ui/CardDescription.vue';
import CardHeader from '@/components/ui/CardHeader.vue';
import CardTitle from '@/components/ui/CardTitle.vue';
import Dialog from '@/components/ui/Dialog.vue';
import AppLayout from '@/layouts/AppLayout.vue';
import '@/lib/i18n-admin';
import { useI18n } from '@/composables/useI18n';
import { useShell } from '@/composables/useShell';
import type { AdminUserDetailPageProps } from '@/types/admin';

const props = defineProps<AdminUserDetailPageProps>();
const { t, formatDate } = useI18n();
const { hasPermission } = useShell();

const adminForm = useForm({ isPlatformAdmin: props.user.isPlatformAdmin });
const confirmOpen = ref(false);
const pendingValue = ref<boolean | null>(null);

const canManage = computed(() => hasPermission('admin.users.manage'));
const isPromote = computed(() => pendingValue.value === true);
const cannotPromoteAnonymized = computed(
  () => props.user.anonymizedAt !== null && !props.user.isPlatformAdmin,
);
const canToggle = computed(
  () => canManage.value && !adminForm.processing && !cannotPromoteAnonymized.value,
);

watch(
  () => props.user.isPlatformAdmin,
  (value) => {
    adminForm.isPlatformAdmin = value;
  },
);

const confirmTitle = computed(() =>
  isPromote.value ? t('admin.userDetail.promoteTitle') : t('admin.userDetail.demoteTitle'),
);
const confirmBody = computed(() =>
  isPromote.value
    ? t('admin.userDetail.promoteConfirm', { name: props.user.name })
    : t('admin.userDetail.demoteConfirm', { name: props.user.name }),
);

function askToggle(next: boolean): void {
  if (!canToggle.value) {
    return;
  }
  pendingValue.value = next;
  confirmOpen.value = true;
}

function confirmToggle(): void {
  const next = pendingValue.value;
  if (next === null) {
    return;
  }
  adminForm.isPlatformAdmin = next;
  adminForm.post(`/admin/users/${encodeURIComponent(props.user.id)}/platform-admin`, {
    preserveScroll: true,
    onSuccess: () => {
      confirmOpen.value = false;
      pendingValue.value = null;
    },
    onError: () => {
      adminForm.isPlatformAdmin = props.user.isPlatformAdmin;
    },
  });
}
</script>

<template>
  <AppLayout>
    <Head :title="t('admin.userDetail.title')" />

    <div class="flex flex-col gap-6">
      <header class="grid gap-3">
        <Link
          href="/admin/users"
          class="inline-flex min-h-10 w-fit items-center gap-2 text-sm font-medium text-primary underline-offset-4 hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
        >
          <ArrowLeft class="size-4" aria-hidden="true" />
          {{ t('admin.back') }}
        </Link>
        <div class="grid gap-1">
          <h1 class="text-2xl font-semibold tracking-tight">{{ t('admin.userDetail.title') }}</h1>
          <p class="flex flex-wrap items-center gap-2 text-sm text-muted-foreground">
            <span>{{ props.user.name }}</span>
            <span aria-hidden="true">·</span>
            <span class="break-all">{{ props.user.email }}</span>
            <Badge v-if="props.user.isPlatformAdmin" variant="secondary">
              <ShieldCheck class="size-3.5 shrink-0" aria-hidden="true" />
              {{ t('admin.users.platformAdmin') }}
            </Badge>
            <Badge v-if="props.user.anonymizedAt" variant="outline">
              <ShieldBan class="size-3.5 shrink-0" aria-hidden="true" />
              {{ t('admin.users.anonymized') }}
            </Badge>
          </p>
        </div>
      </header>

      <Card>
        <CardHeader>
          <CardTitle as="h2">{{ t('admin.userDetail.profile') }}</CardTitle>
          <CardDescription>{{ t('admin.userDetail.description') }}</CardDescription>
        </CardHeader>
        <CardContent>
          <dl class="grid gap-x-6 gap-y-4 sm:grid-cols-2">
            <div class="grid gap-1">
              <dt class="text-xs font-medium uppercase tracking-wide text-muted-foreground">
                {{ t('admin.userDetail.id') }}
              </dt>
              <dd>
                <code class="break-all font-mono text-xs">{{ props.user.id }}</code>
              </dd>
            </div>
            <div class="grid gap-1">
              <dt class="text-xs font-medium uppercase tracking-wide text-muted-foreground">
                {{ t('admin.userDetail.name') }}
              </dt>
              <dd class="text-sm">{{ props.user.name }}</dd>
            </div>
            <div class="grid gap-1">
              <dt class="text-xs font-medium uppercase tracking-wide text-muted-foreground">
                {{ t('admin.userDetail.email') }}
              </dt>
              <dd class="break-all text-sm">{{ props.user.email }}</dd>
            </div>
            <div class="grid gap-1">
              <dt class="text-xs font-medium uppercase tracking-wide text-muted-foreground">
                {{ t('admin.userDetail.verifiedAt') }}
              </dt>
              <dd class="text-sm tabular-nums">
                {{ formatDate(props.user.emailVerifiedAt) || t('admin.userDetail.notRecorded') }}
              </dd>
            </div>
            <div class="grid gap-1">
              <dt class="text-xs font-medium uppercase tracking-wide text-muted-foreground">
                {{ t('admin.userDetail.locale') }}
              </dt>
              <dd class="text-sm">{{ props.user.locale ?? t('admin.userDetail.notRecorded') }}</dd>
            </div>
            <div class="grid gap-1">
              <dt class="text-xs font-medium uppercase tracking-wide text-muted-foreground">
                {{ t('admin.userDetail.timezone') }}
              </dt>
              <dd class="text-sm">
                {{ props.user.timezone ?? t('admin.userDetail.notRecorded') }}
              </dd>
            </div>
            <div class="grid gap-1">
              <dt class="text-xs font-medium uppercase tracking-wide text-muted-foreground">
                {{ t('admin.userDetail.createdAt') }}
              </dt>
              <dd class="text-sm tabular-nums">
                {{ formatDate(props.user.createdAt) || t('admin.userDetail.notRecorded') }}
              </dd>
            </div>
            <div class="grid gap-1">
              <dt class="text-xs font-medium uppercase tracking-wide text-muted-foreground">
                {{ t('admin.userDetail.updatedAt') }}
              </dt>
              <dd class="text-sm tabular-nums">
                {{ formatDate(props.user.updatedAt) || t('admin.userDetail.notRecorded') }}
              </dd>
            </div>
            <div v-if="props.user.anonymizedAt" class="grid gap-1">
              <dt class="text-xs font-medium uppercase tracking-wide text-muted-foreground">
                {{ t('admin.userDetail.anonymizedAt') }}
              </dt>
              <dd class="text-sm tabular-nums">{{ formatDate(props.user.anonymizedAt) }}</dd>
            </div>
          </dl>
        </CardContent>
      </Card>

      <Card>
        <CardHeader>
          <CardTitle as="h2">{{ t('admin.userDetail.memberships') }}</CardTitle>
          <CardDescription>
            {{ t('admin.userDetail.membershipsCount', { count: props.user.accountCount }) }}
          </CardDescription>
        </CardHeader>
        <CardContent class="flex flex-col gap-4 sm:flex-row sm:items-center sm:justify-between">
          <p class="text-sm text-muted-foreground">{{ t('admin.userDetail.membershipsHint') }}</p>
          <Link
            href="/admin/accounts"
            class="inline-flex min-h-10 w-fit items-center justify-center gap-2 whitespace-nowrap rounded-md border border-input bg-background px-4 text-sm font-medium text-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
          >
            <Building2 class="size-4" aria-hidden="true" />
            {{ t('admin.userDetail.viewAccounts') }}
          </Link>
        </CardContent>
      </Card>

      <Card>
        <CardHeader>
          <CardTitle as="h2">{{ t('admin.userDetail.access') }}</CardTitle>
          <CardDescription>{{ t('admin.userDetail.accessDescription') }}</CardDescription>
        </CardHeader>
        <CardContent class="grid gap-4">
          <Alert v-if="props.user.anonymizedAt" variant="warning" role="status">
            <ShieldBan class="mt-0.5 size-5 shrink-0 text-warning" aria-hidden="true" />
            <AlertDescription class="text-foreground/90">
              {{ t('admin.userDetail.anonymizedNotice') }}
            </AlertDescription>
          </Alert>

          <div class="flex flex-wrap items-center gap-3">
            <Badge :variant="props.user.isPlatformAdmin ? 'success' : 'secondary'">
              <component
                :is="props.user.isPlatformAdmin ? ShieldCheck : UserRound"
                class="size-3.5 shrink-0"
                aria-hidden="true"
              />
              {{
                props.user.isPlatformAdmin
                  ? t('admin.userDetail.currentAdmin')
                  : t('admin.userDetail.regularUser')
              }}
            </Badge>
          </div>

          <div class="flex flex-wrap items-center gap-3">
            <Button
              v-if="canManage"
              :variant="props.user.isPlatformAdmin ? 'destructive' : 'default'"
              :disabled="!canToggle"
              @click="askToggle(!props.user.isPlatformAdmin)"
            >
              <component
                :is="props.user.isPlatformAdmin ? ShieldOff : ShieldCheck"
                class="size-4"
                aria-hidden="true"
              />
              {{
                props.user.isPlatformAdmin
                  ? t('admin.userDetail.demote')
                  : t('admin.userDetail.promote')
              }}
            </Button>
            <p v-else class="text-sm text-muted-foreground">
              {{ t('admin.userDetail.manageDenied') }}
            </p>
          </div>

          <p v-if="adminForm.hasErrors" class="text-sm font-medium text-destructive" role="alert">
            {{ t('admin.error') }}
          </p>
        </CardContent>
      </Card>

      <Dialog v-model:open="confirmOpen" :title="confirmTitle">
        <p class="text-sm text-muted-foreground">{{ confirmBody }}</p>
        <p v-if="adminForm.hasErrors" class="text-sm font-medium text-destructive" role="alert">
          {{ t('admin.error') }}
        </p>
        <template #footer>
          <Button variant="outline" @click="confirmOpen = false">
            {{ t('common.cancel') }}
          </Button>
          <Button
            :variant="isPromote ? 'default' : 'destructive'"
            :disabled="adminForm.processing"
            @click="confirmToggle"
          >
            {{
              isPromote
                ? t('admin.userDetail.confirmPromote')
                : t('admin.userDetail.confirmDemote')
            }}
          </Button>
        </template>
      </Dialog>
    </div>
  </AppLayout>
</template>
