<script lang="ts">
  import { Link } from '@inertiajs/svelte';
  import { Building2, CircleCheck, LayoutDashboard, UserRound } from '@lucide/svelte';
  import AuthLayout from '@/layouts/AuthLayout.svelte';
  import Badge from '@/components/ui/Badge.svelte';
  import Card from '@/components/ui/Card.svelte';
  import CardContent from '@/components/ui/CardContent.svelte';
  import CardDescription from '@/components/ui/CardDescription.svelte';
  import CardFooter from '@/components/ui/CardFooter.svelte';
  import CardHeader from '@/components/ui/CardHeader.svelte';
  import { useI18n } from '@/lib/i18n.svelte';
  import { useShell } from '@/lib/shell.svelte';
  import type { AccountMode } from '@/types/generated';
  import type { WelcomePageProps } from '@/types/pages';

  let { canLogin, canRegister }: WelcomePageProps = $props();

  const shell = useShell();
  const i18n = useI18n();
  const t = i18n.t;
  const formatNumber = i18n.formatNumber;

  const ACCOUNT_MODE_LABELS: Record<AccountMode, string> = {
    personal_only: 'Personal accounts only',
    organizations_only: 'Organization accounts only',
    both: 'Personal and organization accounts',
  };

  const signedIn = $derived(shell.user !== null);
  const accountModeLabel = $derived(ACCOUNT_MODE_LABELS[shell.props.accountMode]);
  const moduleCount = $derived(formatNumber(shell.props.installedModules.length));
  const brandInitial = $derived.by(() => {
    const letter = shell.props.appName.trim().charAt(0);
    return letter === '' ? 'K' : letter.toUpperCase();
  });

  const primaryLinkClass =
    'inline-flex min-h-10 items-center justify-center gap-2 whitespace-nowrap rounded-md bg-primary px-4 py-2 text-sm font-medium text-primary-foreground transition-colors hover:bg-primary/90 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background';
  const outlineLinkClass =
    'inline-flex min-h-10 items-center justify-center gap-2 whitespace-nowrap rounded-md border border-input bg-background px-4 py-2 text-sm font-medium text-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background';
</script>

<AuthLayout>
  <Card>
    <CardHeader class="gap-3">
      <div class="flex items-center gap-3">
        <span
          class="flex size-11 shrink-0 items-center justify-center rounded-lg bg-primary text-lg font-semibold text-primary-foreground"
          aria-hidden="true"
        >
          {brandInitial}
        </span>
        <div class="grid gap-1">
          <h1 class="text-xl font-semibold leading-none tracking-tight text-foreground">
            {t('welcome.title')}
          </h1>
          <CardDescription>
            {t('welcome.description', { app: shell.props.appName })}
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
              <Badge variant={signedIn ? 'success' : 'secondary'}>
                {#if signedIn}
                  <CircleCheck class="size-3" aria-hidden="true" />
                {:else}
                  <UserRound class="size-3" aria-hidden="true" />
                {/if}
                {signedIn ? 'Signed in' : 'Not signed in'}
              </Badge>
            </dd>
          </div>
          <div class="flex flex-wrap items-center justify-between gap-2">
            <dt class="text-muted-foreground">Account mode</dt>
            <dd>
              <Badge variant="outline">
                {#if shell.props.accountMode === 'organizations_only'}
                  <Building2 class="size-3" aria-hidden="true" />
                {:else}
                  <UserRound class="size-3" aria-hidden="true" />
                {/if}
                {accountModeLabel}
              </Badge>
            </dd>
          </div>
          <div class="flex flex-wrap items-center justify-between gap-2">
            <dt class="text-muted-foreground">Installed modules</dt>
            <dd class="font-medium tabular-nums text-foreground">{moduleCount}</dd>
          </div>
        </dl>
      </section>
    </CardContent>

    <CardFooter class="flex-col items-stretch gap-2">
      {#if signedIn}
        <Link href="/dashboard" class={primaryLinkClass}>
          <LayoutDashboard class="size-4" aria-hidden="true" />
          {t('nav.dashboard')}
        </Link>
      {:else}
        {#if canLogin}
          <Link href="/login" class={primaryLinkClass}>
            {t('auth.signIn')}
          </Link>
        {/if}
        {#if canRegister}
          <Link href="/register" class={outlineLinkClass}>
            {t('auth.register')}
          </Link>
        {/if}
        {#if !canLogin && !canRegister}
          <p class="text-center text-sm text-muted-foreground">
            Sign-in and registration are currently unavailable.
          </p>
        {/if}
      {/if}
    </CardFooter>
  </Card>
</AuthLayout>
