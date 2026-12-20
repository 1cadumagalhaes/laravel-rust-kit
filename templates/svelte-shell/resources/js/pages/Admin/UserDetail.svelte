<script lang="ts">
  import { untrack } from 'svelte';
  import { Link, useForm } from '@inertiajs/svelte';
  import {
    ArrowLeft,
    Building2,
    ShieldBan,
    ShieldCheck,
    ShieldOff,
    UserRound,
  } from '@lucide/svelte';
  import AppLayout from '@/layouts/AppLayout.svelte';
  import Alert from '@/components/ui/Alert.svelte';
  import AlertDescription from '@/components/ui/AlertDescription.svelte';
  import Badge from '@/components/ui/Badge.svelte';
  import Button from '@/components/ui/Button.svelte';
  import Card from '@/components/ui/Card.svelte';
  import CardContent from '@/components/ui/CardContent.svelte';
  import CardDescription from '@/components/ui/CardDescription.svelte';
  import CardHeader from '@/components/ui/CardHeader.svelte';
  import CardTitle from '@/components/ui/CardTitle.svelte';
  import Dialog from '@/components/ui/Dialog.svelte';
  import { useI18n } from '@/lib/i18n.svelte';
  import { useShell } from '@/lib/shell.svelte';
  import type { AdminUserDetailPageProps } from '@/types/admin';

  let { user }: AdminUserDetailPageProps = $props();
  const i18n = useI18n();
  const t = i18n.t;
  const formatDate = i18n.formatDate;
  const shell = useShell();

  const adminForm = useForm({ isPlatformAdmin: untrack(() => user.isPlatformAdmin) });
  let confirmOpen = $state(false);
  let pendingValue = $state<boolean | null>(null);

  const canManage = $derived(shell.hasPermission('admin.users.manage'));
  const isPromote = $derived(pendingValue === true);
  const cannotPromoteAnonymized = $derived(user.anonymizedAt !== null && !user.isPlatformAdmin);
  const canToggle = $derived(
    canManage && !adminForm.processing && !cannotPromoteAnonymized,
  );

  $effect(() => {
    adminForm.isPlatformAdmin = user.isPlatformAdmin;
  });

  const confirmTitle = $derived(
    isPromote ? t('admin.userDetail.promoteTitle') : t('admin.userDetail.demoteTitle'),
  );
  const confirmBody = $derived(
    isPromote
      ? t('admin.userDetail.promoteConfirm', { name: user.name })
      : t('admin.userDetail.demoteConfirm', { name: user.name }),
  );

  function askToggle(next: boolean): void {
    if (!canToggle) {
      return;
    }
    pendingValue = next;
    confirmOpen = true;
  }

  function confirmToggle(): void {
    const next = pendingValue;
    if (next === null) {
      return;
    }
    adminForm.isPlatformAdmin = next;
    adminForm.post(`/admin/users/${encodeURIComponent(user.id)}/platform-admin`, {
      preserveScroll: true,
      onSuccess: () => {
        confirmOpen = false;
        pendingValue = null;
      },
      onError: () => {
        adminForm.isPlatformAdmin = user.isPlatformAdmin;
      },
    });
  }
</script>

<svelte:head>
  <title>{t('admin.userDetail.title')}</title>
</svelte:head>

<AppLayout>
  <div class="flex flex-col gap-6">
    <header class="grid gap-3">
      <Link
        href="/admin/users"
        class="inline-flex min-h-10 w-fit items-center gap-2 text-sm font-medium text-primary underline-offset-4 hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
      >
        <ArrowLeft class="size-4" aria-hidden="true" />
        {t('admin.back')}
      </Link>
      <div class="grid gap-1">
        <h1 class="text-2xl font-semibold tracking-tight">{t('admin.userDetail.title')}</h1>
        <p class="flex flex-wrap items-center gap-2 text-sm text-muted-foreground">
          <span>{user.name}</span>
          <span aria-hidden="true">·</span>
          <span class="break-all">{user.email}</span>
          {#if user.isPlatformAdmin}
            <Badge variant="secondary">
              <ShieldCheck class="size-3.5 shrink-0" aria-hidden="true" />
              {t('admin.users.platformAdmin')}
            </Badge>
          {/if}
          {#if user.anonymizedAt}
            <Badge variant="outline">
              <ShieldBan class="size-3.5 shrink-0" aria-hidden="true" />
              {t('admin.users.anonymized')}
            </Badge>
          {/if}
        </p>
      </div>
    </header>

    <Card>
      <CardHeader>
        <CardTitle as="h2">{t('admin.userDetail.profile')}</CardTitle>
        <CardDescription>{t('admin.userDetail.description')}</CardDescription>
      </CardHeader>
      <CardContent>
        <dl class="grid gap-x-6 gap-y-4 sm:grid-cols-2">
          <div class="grid gap-1">
            <dt class="text-xs font-medium uppercase tracking-wide text-muted-foreground">
              {t('admin.userDetail.id')}
            </dt>
            <dd>
              <code class="break-all font-mono text-xs">{user.id}</code>
            </dd>
          </div>
          <div class="grid gap-1">
            <dt class="text-xs font-medium uppercase tracking-wide text-muted-foreground">
              {t('admin.userDetail.name')}
            </dt>
            <dd class="text-sm">{user.name}</dd>
          </div>
          <div class="grid gap-1">
            <dt class="text-xs font-medium uppercase tracking-wide text-muted-foreground">
              {t('admin.userDetail.email')}
            </dt>
            <dd class="break-all text-sm">{user.email}</dd>
          </div>
          <div class="grid gap-1">
            <dt class="text-xs font-medium uppercase tracking-wide text-muted-foreground">
              {t('admin.userDetail.verifiedAt')}
            </dt>
            <dd class="text-sm tabular-nums">
              {formatDate(user.emailVerifiedAt) || t('admin.userDetail.notRecorded')}
            </dd>
          </div>
          <div class="grid gap-1">
            <dt class="text-xs font-medium uppercase tracking-wide text-muted-foreground">
              {t('admin.userDetail.locale')}
            </dt>
            <dd class="text-sm">{user.locale ?? t('admin.userDetail.notRecorded')}</dd>
          </div>
          <div class="grid gap-1">
            <dt class="text-xs font-medium uppercase tracking-wide text-muted-foreground">
              {t('admin.userDetail.timezone')}
            </dt>
            <dd class="text-sm">
              {user.timezone ?? t('admin.userDetail.notRecorded')}
            </dd>
          </div>
          <div class="grid gap-1">
            <dt class="text-xs font-medium uppercase tracking-wide text-muted-foreground">
              {t('admin.userDetail.createdAt')}
            </dt>
            <dd class="text-sm tabular-nums">
              {formatDate(user.createdAt) || t('admin.userDetail.notRecorded')}
            </dd>
          </div>
          <div class="grid gap-1">
            <dt class="text-xs font-medium uppercase tracking-wide text-muted-foreground">
              {t('admin.userDetail.updatedAt')}
            </dt>
            <dd class="text-sm tabular-nums">
              {formatDate(user.updatedAt) || t('admin.userDetail.notRecorded')}
            </dd>
          </div>
          {#if user.anonymizedAt}
            <div class="grid gap-1">
              <dt class="text-xs font-medium uppercase tracking-wide text-muted-foreground">
                {t('admin.userDetail.anonymizedAt')}
              </dt>
              <dd class="text-sm tabular-nums">{formatDate(user.anonymizedAt)}</dd>
            </div>
          {/if}
        </dl>
      </CardContent>
    </Card>

    <Card>
      <CardHeader>
        <CardTitle as="h2">{t('admin.userDetail.memberships')}</CardTitle>
        <CardDescription>
          {t('admin.userDetail.membershipsCount', { count: user.accountCount })}
        </CardDescription>
      </CardHeader>
      <CardContent class="flex flex-col gap-4 sm:flex-row sm:items-center sm:justify-between">
        <p class="text-sm text-muted-foreground">{t('admin.userDetail.membershipsHint')}</p>
        <Link
          href="/admin/accounts"
          class="inline-flex min-h-10 w-fit items-center justify-center gap-2 whitespace-nowrap rounded-md border border-input bg-background px-4 text-sm font-medium text-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
        >
          <Building2 class="size-4" aria-hidden="true" />
          {t('admin.userDetail.viewAccounts')}
        </Link>
      </CardContent>
    </Card>

    <Card>
      <CardHeader>
        <CardTitle as="h2">{t('admin.userDetail.access')}</CardTitle>
        <CardDescription>{t('admin.userDetail.accessDescription')}</CardDescription>
      </CardHeader>
      <CardContent class="grid gap-4">
        {#if user.anonymizedAt}
          <div role="status">
            <Alert variant="warning">
              <ShieldBan class="mt-0.5 size-5 shrink-0 text-warning" aria-hidden="true" />
              <AlertDescription class="text-foreground/90">
                {t('admin.userDetail.anonymizedNotice')}
              </AlertDescription>
            </Alert>
          </div>
        {/if}

        <div class="flex flex-wrap items-center gap-3">
          <Badge variant={user.isPlatformAdmin ? 'success' : 'secondary'}>
            {#if user.isPlatformAdmin}
              <ShieldCheck class="size-3.5 shrink-0" aria-hidden="true" />
            {:else}
              <UserRound class="size-3.5 shrink-0" aria-hidden="true" />
            {/if}
            {user.isPlatformAdmin
              ? t('admin.userDetail.currentAdmin')
              : t('admin.userDetail.regularUser')}
          </Badge>
        </div>

        <div class="flex flex-wrap items-center gap-3">
          {#if canManage}
            <Button
              variant={user.isPlatformAdmin ? 'destructive' : 'default'}
              disabled={!canToggle}
              onclick={() => askToggle(!user.isPlatformAdmin)}
            >
              {#if user.isPlatformAdmin}
                <ShieldOff class="size-4" aria-hidden="true" />
              {:else}
                <ShieldCheck class="size-4" aria-hidden="true" />
              {/if}
              {user.isPlatformAdmin
                ? t('admin.userDetail.demote')
                : t('admin.userDetail.promote')}
            </Button>
          {:else}
            <p class="text-sm text-muted-foreground">
              {t('admin.userDetail.manageDenied')}
            </p>
          {/if}
        </div>

        {#if adminForm.hasErrors}
          <p class="text-sm font-medium text-destructive" role="alert">
            {t('admin.error')}
          </p>
        {/if}
      </CardContent>
    </Card>

    <Dialog bind:open={confirmOpen} title={confirmTitle}>
      <p class="text-sm text-muted-foreground">{confirmBody}</p>
      {#if adminForm.hasErrors}
        <p class="text-sm font-medium text-destructive" role="alert">
          {t('admin.error')}
        </p>
      {/if}
      {#snippet footer()}
        <Button variant="outline" onclick={() => (confirmOpen = false)}>
          {t('common.cancel')}
        </Button>
        <Button
          variant={isPromote ? 'default' : 'destructive'}
          disabled={adminForm.processing}
          onclick={confirmToggle}
        >
          {isPromote
            ? t('admin.userDetail.confirmPromote')
            : t('admin.userDetail.confirmDemote')}
        </Button>
      {/snippet}
    </Dialog>
  </div>
</AppLayout>
