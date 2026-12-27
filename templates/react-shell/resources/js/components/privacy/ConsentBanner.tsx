import { useEffect, useRef, useState } from 'react';
import { Link, router } from '@inertiajs/react';
import { ShieldCheck, SlidersHorizontal } from 'lucide-react';
import { Badge, Button, Switch } from '@/components/ui';
import { useI18n } from '@/hooks/useI18n';
import { useShell } from '@/hooks/useShell';
import {
  DEFAULT_CONSENT_POLICY_VERSION,
  OPEN_CONSENT_BANNER_EVENT,
  applyTelemetry,
  identifyAnalyticsUser,
  readConsentPreferences,
  resetAnalyticsUser,
  syncConsentWithServer,
  writeConsentCookie,
  writeConsentPreferences,
  type ConsentPreferences,
} from '@/lib/telemetry';

export function ConsentBanner() {
  const { telemetry, user, hasModule } = useShell();
  const { locale, t } = useI18n();

  const policyVersion = telemetry?.consentPolicyVersion || DEFAULT_CONSENT_POLICY_VERSION;

  const [mounted, setMounted] = useState(false);
  const [savedPrefs, setSavedPrefs] = useState<ConsentPreferences | null>(null);
  const [open, setOpen] = useState(false);
  const [expanded, setExpanded] = useState(false);
  const [analytics, setAnalytics] = useState(false);
  const [errorReporting, setErrorReporting] = useState(false);

  const savedPrefsRef = useRef<ConsentPreferences | null>(null);
  savedPrefsRef.current = savedPrefs;

  useEffect(() => {
    const stored = readConsentPreferences(policyVersion);
    setSavedPrefs(stored);
    setAnalytics(stored?.analytics ?? false);
    setErrorReporting(stored?.errorReporting ?? false);
    setMounted(true);
  }, [policyVersion]);

  useEffect(() => {
    if (!mounted) {
      return;
    }
    applyTelemetry(telemetry, savedPrefs);
  }, [mounted, telemetry, savedPrefs]);

  const hasAnalyticsConsent = savedPrefs?.analytics === true;

  useEffect(() => {
    if (!mounted) {
      return;
    }
    if (user !== null && hasAnalyticsConsent) {
      identifyAnalyticsUser(user.id, { locale: locale.locale });
    } else if (user === null) {
      resetAnalyticsUser();
    }
  }, [mounted, user, hasAnalyticsConsent, locale.locale]);

  useEffect(() => {
    if (typeof window === 'undefined') {
      return;
    }

    function handleOpen(): void {
      const current = savedPrefsRef.current;
      setAnalytics(current?.analytics ?? false);
      setErrorReporting(current?.errorReporting ?? false);
      setExpanded(true);
      setOpen(true);
    }

    window.addEventListener(OPEN_CONSENT_BANNER_EVENT, handleOpen);
    return () => {
      window.removeEventListener(OPEN_CONSENT_BANNER_EVENT, handleOpen);
    };
  }, []);

  function persist(nextAnalytics: boolean, nextErrorReporting: boolean): void {
    const next: ConsentPreferences = {
      essential: true,
      analytics: nextAnalytics,
      errorReporting: nextErrorReporting,
      policyVersion,
      updatedAt: new Date().toISOString(),
    };

    writeConsentPreferences(next);
    writeConsentCookie(next.analytics || next.errorReporting);
    setSavedPrefs(next);
    setAnalytics(next.analytics);
    setErrorReporting(next.errorReporting);
    setOpen(false);
    setExpanded(false);
    applyTelemetry(telemetry, next);
    void syncConsentWithServer(user !== null, hasModule('privacy'), next, savedPrefsRef.current);

    if ((next.analytics || next.errorReporting) && telemetry && !telemetry.enabled) {
      router.reload({
        only: ['telemetry'],
      });
    }
  }

  const shouldAutoShow = savedPrefs === null && telemetry?.configured !== false;

  if (!mounted || (!shouldAutoShow && !open)) {
    return null;
  }

  return (
    <div
      role="region"
      aria-label={t('consent.regionLabel')}
      className="pointer-events-none fixed inset-x-0 bottom-0 z-40 p-4 sm:p-6"
    >
      <div className="pointer-events-auto mx-auto w-full max-w-2xl rounded-xl border border-border bg-card p-5 text-card-foreground shadow-lg">
        <div className="flex items-start gap-3">
          <span
            className="mt-0.5 flex size-9 shrink-0 items-center justify-center rounded-lg bg-primary/10 text-primary"
            aria-hidden="true"
          >
            <ShieldCheck className="size-4" />
          </span>
          <div className="grid min-w-0 flex-1 gap-1.5">
            <h2 className="text-sm font-semibold leading-snug text-foreground">
              {t('consent.title')}
            </h2>
            <p className="text-sm leading-relaxed text-muted-foreground">
              {t('consent.description')}{' '}
              <Link
                href="/privacy"
                className="font-medium text-primary underline-offset-4 hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
              >
                {t('consent.privacyLink')}
              </Link>
            </p>
          </div>
        </div>

        {expanded ? (
          <div className="mt-4 grid gap-3 rounded-lg border border-border bg-muted/40 p-4">
            <div className="flex items-center justify-between gap-4">
              <div className="grid gap-0.5">
                <div className="flex items-center gap-2">
                  <label
                    htmlFor="consent-essential"
                    className="text-sm font-medium text-foreground"
                  >
                    {t('consent.essentialLabel')}
                  </label>
                  <Badge variant="secondary">{t('consent.alwaysOn')}</Badge>
                </div>
                <p className="text-xs text-muted-foreground">
                  {t('consent.essentialDescription')}
                </p>
              </div>
              <Switch
                id="consent-essential"
                checked
                disabled
                ariaLabel={t('consent.essentialLabel')}
              />
            </div>

            <div className="h-px bg-border/80" aria-hidden="true" />

            <div className="flex items-center justify-between gap-4">
              <div className="grid gap-0.5">
                <label
                  htmlFor="consent-analytics"
                  className="text-sm font-medium text-foreground"
                >
                  {t('consent.analyticsLabel')}
                </label>
                <p className="text-xs text-muted-foreground">
                  {t('consent.analyticsDescription')}
                </p>
              </div>
              <Switch
                id="consent-analytics"
                checked={analytics}
                onCheckedChange={setAnalytics}
                ariaLabel={t('consent.analyticsLabel')}
              />
            </div>

            <div className="h-px bg-border/80" aria-hidden="true" />

            <div className="flex items-center justify-between gap-4">
              <div className="grid gap-0.5">
                <label
                  htmlFor="consent-error-reporting"
                  className="text-sm font-medium text-foreground"
                >
                  {t('consent.errorReportingLabel')}
                </label>
                <p className="text-xs text-muted-foreground">
                  {t('consent.errorReportingDescription')}
                </p>
              </div>
              <Switch
                id="consent-error-reporting"
                checked={errorReporting}
                onCheckedChange={setErrorReporting}
                ariaLabel={t('consent.errorReportingLabel')}
              />
            </div>
          </div>
        ) : null}

        <div className="mt-4 flex flex-wrap items-center justify-end gap-2">
          <Button
            variant="ghost"
            size="sm"
            onClick={() => setExpanded((current) => !current)}
          >
            <SlidersHorizontal className="size-4" aria-hidden="true" />
            {expanded ? t('consent.hideCustomize') : t('consent.customize')}
          </Button>
          <Button variant="outline" size="sm" onClick={() => persist(false, false)}>
            {t('consent.rejectOptional')}
          </Button>
          {expanded ? (
            <Button
              variant="secondary"
              size="sm"
              onClick={() => persist(analytics, errorReporting)}
            >
              {t('consent.savePreferences')}
            </Button>
          ) : null}
          <Button size="sm" onClick={() => persist(true, true)}>
            {t('consent.acceptAll')}
          </Button>
        </div>
      </div>
    </div>
  );
}

export default ConsentBanner;
