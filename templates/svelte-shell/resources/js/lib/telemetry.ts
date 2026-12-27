import { csrfHeaders } from '@/lib/webauthn';
import type { TelemetryPublicDto } from '@/types/pages';

export const OPEN_CONSENT_BANNER_EVENT = 'lrk:open-consent-banner';
export const CONSENT_COOKIE_NAME = 'kit_consent';

const CONSENT_COOKIE_MAX_AGE_SECONDS = 31536000;
const CONTROL_OR_WHITESPACE_RE = /[\s\u0000-\u001F\u007F]/;

export interface TelemetryConsentChoice {
  policyVersion: string;
  analytics: boolean;
  errorReporting: boolean;
  updatedAt: string;
}

interface SentryRuntimeConfig {
  dsn: string;
  environment: string | null;
  tracesSampleRate: number;
}

type TelemetryWindow = Window & {
  __LRK_TELEMETRY_SENTRY__?: SentryRuntimeConfig;
  __LRK_TELEMETRY_SENTRY_READY__?: boolean;
};

export function consentStorageKey(policyVersion: string): string {
  return `lrk-telemetry-consent:${policyVersion}`;
}

export function readStoredConsent(policyVersion: string): TelemetryConsentChoice | null {
  if (typeof window === 'undefined') {
    return null;
  }

  try {
    const raw = window.localStorage.getItem(consentStorageKey(policyVersion));
    if (!raw) {
      return null;
    }
    const parsed: unknown = JSON.parse(raw);
    if (parsed === null || typeof parsed !== 'object') {
      return null;
    }
    const record = parsed as Record<string, unknown>;
    if (
      record.policyVersion !== policyVersion ||
      typeof record.analytics !== 'boolean' ||
      typeof record.errorReporting !== 'boolean' ||
      typeof record.updatedAt !== 'string' ||
      record.updatedAt.trim() === ''
    ) {
      return null;
    }
    return {
      policyVersion: record.policyVersion,
      analytics: record.analytics,
      errorReporting: record.errorReporting,
      updatedAt: record.updatedAt,
    };
  } catch {
    return null;
  }
}

export function writeStoredConsent(choice: TelemetryConsentChoice): void {
  if (typeof window === 'undefined') {
    return;
  }

  try {
    window.localStorage.setItem(consentStorageKey(choice.policyVersion), JSON.stringify(choice));
  } catch {
    /* Storage may be disabled in strict privacy contexts. */
  }

  if (typeof document !== 'undefined') {
    const value = choice.analytics || choice.errorReporting ? 'granted' : 'denied';
    const secure = window.location.protocol === 'https:' ? '; Secure' : '';
    document.cookie = `${CONSENT_COOKIE_NAME}=${value}; Path=/; SameSite=Lax; Max-Age=${CONSENT_COOKIE_MAX_AGE_SECONDS}${secure}`;
  }
}

export function isValidHttpsUrl(raw: string | null | undefined): raw is string {
  if (typeof raw !== 'string') {
    return false;
  }
  const trimmed = raw.trim();
  if (trimmed === '' || CONTROL_OR_WHITESPACE_RE.test(trimmed)) {
    return false;
  }
  try {
    const parsed = new URL(trimmed);
    return (
      parsed.protocol === 'https:' &&
      parsed.hostname !== '' &&
      parsed.username === '' &&
      parsed.password === ''
    );
  } catch {
    return false;
  }
}

export function isValidSentryDsn(raw: string | null | undefined): raw is string {
  if (typeof raw !== 'string') {
    return false;
  }
  const trimmed = raw.trim();
  if (trimmed === '' || CONTROL_OR_WHITESPACE_RE.test(trimmed)) {
    return false;
  }
  try {
    const parsed = new URL(trimmed);
    const pathSegment = parsed.pathname.replace(/^\/+|\/+$/g, '');
    return (
      parsed.protocol === 'https:' &&
      parsed.username !== '' &&
      parsed.hostname !== '' &&
      pathSegment !== ''
    );
  } catch {
    return false;
  }
}

export function openConsentBanner(): void {
  if (typeof window === 'undefined') {
    return;
  }
  window.dispatchEvent(new CustomEvent(OPEN_CONSENT_BANNER_EVENT));
}

function clampSampleRate(rate: number): number {
  if (!Number.isFinite(rate)) {
    return 0;
  }
  return Math.min(1, Math.max(0, rate));
}

function injectAnalyticsScript(telemetry: TelemetryPublicDto): void {
  if (typeof document === 'undefined') {
    return;
  }
  const provider = telemetry.analyticsProvider;
  if (provider === 'none' || !isValidHttpsUrl(telemetry.analyticsScriptUrl)) {
    return;
  }

  const selector = `script[data-lrk-analytics="${provider}"]`;
  if (document.querySelector(selector)) {
    return;
  }

  const siteId = telemetry.analyticsSiteId?.trim() ?? '';
  if ((provider === 'plausible' || provider === 'umami') && siteId === '') {
    return;
  }

  const script = document.createElement('script');
  script.defer = true;
  script.src = telemetry.analyticsScriptUrl;
  script.setAttribute('data-lrk-analytics', provider);

  if (provider === 'plausible') {
    script.setAttribute('data-domain', siteId);
  } else if (provider === 'umami') {
    script.setAttribute('data-website-id', siteId);
  } else if (provider === 'posthog' && siteId !== '') {
    script.setAttribute('data-ph-project-id', siteId);
  }

  document.head.appendChild(script);
}

function exposeSentryConfig(telemetry: TelemetryPublicDto): void {
  if (typeof window === 'undefined' || !isValidSentryDsn(telemetry.sentryDsn)) {
    return;
  }

  const win = window as TelemetryWindow;
  if (win.__LRK_TELEMETRY_SENTRY_READY__) {
    return;
  }

  const config: SentryRuntimeConfig = {
    dsn: telemetry.sentryDsn,
    environment: telemetry.sentryEnvironment,
    tracesSampleRate: clampSampleRate(telemetry.sentryTracesSampleRate),
  };

  win.__LRK_TELEMETRY_SENTRY__ = config;
  win.__LRK_TELEMETRY_SENTRY_READY__ = true;
  window.dispatchEvent(new CustomEvent<SentryRuntimeConfig>('lrk:sentry-ready', { detail: config }));
}

export function applyTelemetryIfConsented(
  telemetry: TelemetryPublicDto | null | undefined,
  choice: TelemetryConsentChoice | null,
): void {
  if (
    !telemetry ||
    !telemetry.enabled ||
    !choice ||
    choice.policyVersion !== telemetry.consentPolicyVersion
  ) {
    return;
  }

  if (choice.analytics) {
    injectAnalyticsScript(telemetry);
  }

  if (choice.errorReporting) {
    exposeSentryConfig(telemetry);
  }
}

export async function syncConsentWithServer(choice: TelemetryConsentChoice): Promise<void> {
  if (typeof window === 'undefined') {
    return;
  }

  const entries: readonly (readonly [string, boolean])[] = [
    ['telemetry_analytics', choice.analytics],
    ['telemetry_error_reporting', choice.errorReporting],
  ];

  const headers = csrfHeaders();

  for (const [purpose, granted] of entries) {
    try {
      if (granted) {
        await fetch('/settings/privacy/consents', {
          method: 'POST',
          credentials: 'same-origin',
          headers,
          body: JSON.stringify({
            purpose,
            policyVersion: choice.policyVersion,
            source: 'consent_banner',
            metadata: { updatedAt: choice.updatedAt },
          }),
        });
      } else {
        await fetch('/settings/privacy/consents/withdraw', {
          method: 'POST',
          credentials: 'same-origin',
          headers,
          body: JSON.stringify({ purpose }),
        });
      }
    } catch {
      /* Best-effort sync must never interrupt the user flow. */
    }
  }
}
