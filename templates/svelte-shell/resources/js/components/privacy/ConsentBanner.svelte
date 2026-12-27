<script lang="ts">
  import { Link, router } from '@inertiajs/svelte';
  import { Settings2, ShieldCheck, X } from '@lucide/svelte';
  import Button from '@/components/ui/Button.svelte';
  import Switch from '@/components/ui/Switch.svelte';
  import { useI18n } from '@/lib/i18n.svelte';
  import { useShell } from '@/lib/shell.svelte';
  import {
    OPEN_CONSENT_BANNER_EVENT,
    applyTelemetryIfConsented,
    identifyAnalyticsUser,
    readStoredConsent,
    resetAnalyticsUser,
    syncConsentWithServer,
    writeStoredConsent,
    type TelemetryConsentChoice,
  } from '@/lib/telemetry';

  const shell = useShell();
  const i18n = useI18n();
  const t = i18n.t;

  const policyVersion = $derived(shell.telemetry?.consentPolicyVersion ?? '2026-12');

  let open = $state(false);
  let customizing = $state(false);
  let analyticsEnabled = $state(false);
  let errorReportingEnabled = $state(false);
  let storedChoice = $state<TelemetryConsentChoice | null>(null);

  $effect(() => {
    if (typeof window === 'undefined') {
      return;
    }

    const version = policyVersion;
    const saved = readStoredConsent(version);
    storedChoice = saved;

    if (saved) {
      analyticsEnabled = saved.analytics;
      errorReportingEnabled = saved.errorReporting;
      open = false;
    } else {
      analyticsEnabled = false;
      errorReportingEnabled = false;
      open = shell.telemetry?.configured !== false;
    }

    const handleOpen = () => {
      const current = readStoredConsent(version);
      storedChoice = current;
      analyticsEnabled = current?.analytics ?? false;
      errorReportingEnabled = current?.errorReporting ?? false;
      customizing = true;
      open = true;
    };

    window.addEventListener(OPEN_CONSENT_BANNER_EVENT, handleOpen);
    return () => {
      window.removeEventListener(OPEN_CONSENT_BANNER_EVENT, handleOpen);
    };
  });

  $effect(() => {
    const telemetry = shell.telemetry;
    const choice = storedChoice;
    applyTelemetryIfConsented(telemetry, choice);
  });

  $effect(() => {
    const user = shell.user;
    const choice = storedChoice;
    const telemetry = shell.telemetry;
    const locale = i18n.locale.locale;

    if (!user) {
      resetAnalyticsUser();
      return;
    }

    if (
      choice?.analytics &&
      telemetry?.enabled &&
      choice.policyVersion === telemetry.consentPolicyVersion
    ) {
      identifyAnalyticsUser(user.id, { locale });
    }
  });

  function saveChoice(analytics: boolean, errorReporting: boolean): void {
    const previousGranted = Boolean(storedChoice?.analytics || storedChoice?.errorReporting);
    const choice: TelemetryConsentChoice = {
      policyVersion,
      analytics,
      errorReporting,
      updatedAt: new Date().toISOString(),
    };

    writeStoredConsent(choice);
    storedChoice = choice;
    analyticsEnabled = analytics;
    errorReportingEnabled = errorReporting;
    open = false;
    customizing = false;

    if (shell.user !== null) {
      void syncConsentWithServer(choice);
    }

    applyTelemetryIfConsented(shell.telemetry, choice);

    const nextGranted = Boolean(choice.analytics || choice.errorReporting);
    if (nextGranted !== previousGranted) {
      router.reload({ only: ['telemetry'] });
    }
  }

  function dismiss(): void {
    open = false;
    customizing = false;
  }
</script>

{#if open}
  <div class="pointer-events-none fixed inset-x-0 bottom-0 z-40 p-3 sm:p-4">
    <div
      role="region"
      aria-label={t('consent.bannerLabel')}
      class="pointer-events-auto mx-auto w-full max-w-3xl rounded-xl border border-border bg-card p-4 text-card-foreground shadow-lg sm:p-5"
    >
      <div class="flex items-start justify-between gap-3">
        <div class="flex items-start gap-3">
          <span
            class="mt-0.5 flex size-9 shrink-0 items-center justify-center rounded-lg bg-primary/10 text-primary"
            aria-hidden="true"
          >
            <ShieldCheck class="size-5" />
          </span>
          <div class="grid gap-1">
            <div class="flex flex-wrap items-center gap-2">
              <h2 class="text-sm font-semibold leading-snug text-foreground">
                {t('consent.title')}
              </h2>
              <span class="rounded bg-muted px-1.5 py-0.5 text-[11px] font-medium text-muted-foreground tabular-nums">
                {t('consent.policyVersion', { version: policyVersion })}
              </span>
            </div>
            <p class="text-xs leading-relaxed text-muted-foreground sm:text-sm">
              {t('consent.description')}
              <Link
                href="/privacy"
                class="ms-1 inline-flex items-center rounded-sm font-medium text-primary underline-offset-4 hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-card"
              >
                {t('consent.learnMore')}
              </Link>
            </p>
          </div>
        </div>

        <button
          type="button"
          class="-me-1.5 -mt-1.5 inline-flex min-h-10 min-w-10 shrink-0 items-center justify-center rounded-lg text-muted-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
          aria-label={t('app.dismiss')}
          onclick={dismiss}
        >
          <X class="size-4" aria-hidden="true" />
        </button>
      </div>

      {#if customizing}
        <div class="mt-4 grid gap-3 rounded-lg border border-border bg-background/60 p-3 sm:p-4">
          <div class="flex items-center justify-between gap-4">
            <div class="grid gap-0.5">
              <div class="flex flex-wrap items-center gap-2">
                <label for="consent-essential" class="text-sm font-medium text-foreground">
                  {t('consent.essentialLabel')}
                </label>
                <span class="rounded-full bg-muted px-2 py-0.5 text-[11px] font-medium text-muted-foreground">
                  {t('consent.essentialBadge')}
                </span>
              </div>
              <p class="text-xs text-muted-foreground">{t('consent.essentialDesc')}</p>
            </div>
            <Switch
              id="consent-essential"
              checked={true}
              disabled={true}
              ariaLabel={t('consent.essentialLabel')}
            />
          </div>

          <div class="h-px bg-border" aria-hidden="true"></div>

          <div class="flex items-center justify-between gap-4">
            <div class="grid gap-0.5">
              <label for="consent-analytics" class="text-sm font-medium text-foreground">
                {t('consent.analyticsLabel')}
              </label>
              <p class="text-xs text-muted-foreground">{t('consent.analyticsDesc')}</p>
            </div>
            <Switch
              id="consent-analytics"
              bind:checked={analyticsEnabled}
              ariaLabel={t('consent.analyticsLabel')}
            />
          </div>

          <div class="h-px bg-border" aria-hidden="true"></div>

          <div class="flex items-center justify-between gap-4">
            <div class="grid gap-0.5">
              <label for="consent-error-reporting" class="text-sm font-medium text-foreground">
                {t('consent.errorReportingLabel')}
              </label>
              <p class="text-xs text-muted-foreground">{t('consent.errorReportingDesc')}</p>
            </div>
            <Switch
              id="consent-error-reporting"
              bind:checked={errorReportingEnabled}
              ariaLabel={t('consent.errorReportingLabel')}
            />
          </div>
        </div>
      {/if}

      <div class="mt-4 flex flex-wrap items-center justify-end gap-2">
        <Button
          variant="ghost"
          type="button"
          class="min-h-10"
          onclick={() => (customizing = !customizing)}
        >
          <Settings2 class="size-4" aria-hidden="true" />
          {customizing ? t('consent.hidePreferences') : t('consent.customize')}
        </Button>

        <Button
          variant="outline"
          type="button"
          class="min-h-10"
          onclick={() => saveChoice(false, false)}
        >
          {t('consent.essentialOnly')}
        </Button>

        {#if customizing}
          <Button
            variant="default"
            type="button"
            class="min-h-10"
            onclick={() => saveChoice(analyticsEnabled, errorReportingEnabled)}
          >
            {t('consent.savePreferences')}
          </Button>
        {:else}
          <Button
            variant="default"
            type="button"
            class="min-h-10"
            onclick={() => saveChoice(true, true)}
          >
            {t('consent.acceptAll')}
          </Button>
        {/if}
      </div>
    </div>
  </div>
{/if}
