import { csrfHeaders } from '@/lib/webauthn';
import type { TelemetryPublicDto } from '@/types/pages';

export const DEFAULT_CONSENT_POLICY_VERSION = '2026-12';
export const OPEN_CONSENT_BANNER_EVENT = 'lrk:open-consent-banner';
export const SENTRY_READY_EVENT = 'lrk:telemetry-sentry-ready';

const CONSENT_COOKIE_MAX_AGE_SECONDS = 15552000;
const CONTROL_OR_WHITESPACE_RE = /[\u0000-\u0020\u007f]/;

export interface ConsentPreferences {
  essential: true;
  analytics: boolean;
  errorReporting: boolean;
  policyVersion: string;
  updatedAt: string;
}

const emittedSentryDsns = new Set<string>();

export function consentStorageKey(policyVersion: string): string {
  return `lrk-telemetry-consent:${policyVersion}`;
}

export function readConsentPreferences(policyVersion: string): ConsentPreferences | null {
  if (typeof window === 'undefined' || typeof window.localStorage === 'undefined') {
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
      record.essential !== true ||
      typeof record.analytics !== 'boolean' ||
      typeof record.errorReporting !== 'boolean' ||
      record.policyVersion !== policyVersion ||
      typeof record.updatedAt !== 'string'
    ) {
      return null;
    }
    return {
      essential: true,
      analytics: record.analytics,
      errorReporting: record.errorReporting,
      policyVersion: record.policyVersion,
      updatedAt: record.updatedAt,
    };
  } catch {
    return null;
  }
}

export function writeConsentPreferences(prefs: ConsentPreferences): void {
  if (typeof window === 'undefined' || typeof window.localStorage === 'undefined') {
    return;
  }
  try {
    window.localStorage.setItem(consentStorageKey(prefs.policyVersion), JSON.stringify(prefs));
  } catch {
    /* Storage can be blocked in private mode or when quota is exceeded. */
  }
}

export function writeConsentCookie(granted: boolean): void {
  if (typeof document === 'undefined' || typeof window === 'undefined') {
    return;
  }
  const value = granted ? 'granted' : 'denied';
  const secure = window.location.protocol === 'https:' ? '; Secure' : '';
  document.cookie = `kit_consent=${value}; Path=/; Max-Age=${CONSENT_COOKIE_MAX_AGE_SECONDS}; SameSite=Lax${secure}`;
}

function isValidHost(hostname: string): boolean {
  if (
    hostname === '' ||
    hostname.startsWith('.') ||
    hostname.endsWith('.') ||
    hostname.includes('..')
  ) {
    return false;
  }
  return true;
}

export function isSafeHttpsUrl(raw: string | null | undefined): raw is string {
  if (typeof raw !== 'string') {
    return false;
  }
  const trimmed = raw.trim();
  if (trimmed === '' || CONTROL_OR_WHITESPACE_RE.test(trimmed)) {
    return false;
  }
  if (!trimmed.toLowerCase().startsWith('https://')) {
    return false;
  }
  const rest = trimmed.slice(8);
  const authorityEnd = rest.search(/[/?#]/);
  const authority = authorityEnd === -1 ? rest : rest.slice(0, authorityEnd);
  if (authority === '' || authority.includes('@')) {
    return false;
  }
  try {
    const parsed = new URL(trimmed);
    if (
      parsed.protocol !== 'https:' ||
      parsed.username !== '' ||
      parsed.password !== '' ||
      !isValidHost(parsed.hostname)
    ) {
      return false;
    }
    return true;
  } catch {
    return false;
  }
}

export function isSafeSentryDsn(raw: string | null | undefined): raw is string {
  if (typeof raw !== 'string') {
    return false;
  }
  const trimmed = raw.trim();
  if (trimmed === '' || CONTROL_OR_WHITESPACE_RE.test(trimmed)) {
    return false;
  }
  if (!trimmed.toLowerCase().startsWith('https://')) {
    return false;
  }
  const rest = trimmed.slice(8);
  const atIndex = rest.indexOf('@');
  if (atIndex <= 0) {
    return false;
  }
  const userinfo = rest.slice(0, atIndex);
  if (userinfo.includes(':') || userinfo.includes('/') || userinfo.includes('?') || userinfo.includes('#')) {
    return false;
  }
  try {
    const parsed = new URL(trimmed);
    if (
      parsed.protocol !== 'https:' ||
      parsed.username === '' ||
      parsed.password !== '' ||
      !isValidHost(parsed.hostname)
    ) {
      return false;
    }
    if (parsed.search !== '' || parsed.hash !== '') {
      return false;
    }
    const rawPath = parsed.pathname;
    if (rawPath === '' || rawPath === '/' || rawPath.endsWith('/')) {
      return false;
    }
    const segments = rawPath.split('/').filter(Boolean);
    const projectId = segments[segments.length - 1];
    if (!projectId) {
      return false;
    }
    return true;
  } catch {
    return false;
  }
}

export function applyTelemetry(
  telemetry: TelemetryPublicDto | null | undefined,
  prefs: ConsentPreferences | null,
): void {
  if (
    typeof document === 'undefined' ||
    !prefs ||
    !telemetry ||
    telemetry.enabled !== true
  ) {
    return;
  }

  if (
    prefs.analytics === true &&
    telemetry.analyticsProvider !== 'none' &&
    isSafeHttpsUrl(telemetry.analyticsScriptUrl)
  ) {
    const siteId = telemetry.analyticsSiteId?.trim() ?? '';
    const requiresSiteId =
      telemetry.analyticsProvider === 'plausible' || telemetry.analyticsProvider === 'umami';

    if (
      (!requiresSiteId || siteId !== '') &&
      !document.querySelector('script[data-lrk-telemetry="analytics"]')
    ) {
      const script = document.createElement('script');
      script.defer = true;
      script.async = true;
      script.src = telemetry.analyticsScriptUrl;
      script.dataset.lrkTelemetry = 'analytics';
      script.dataset.lrkProvider = telemetry.analyticsProvider;

      if (telemetry.analyticsProvider === 'plausible' && siteId !== '') {
        script.dataset.domain = siteId;
      } else if (telemetry.analyticsProvider === 'umami' && siteId !== '') {
        script.dataset.websiteId = siteId;
      } else if (telemetry.analyticsProvider === 'posthog' && siteId !== '') {
        script.dataset.projectKey = siteId;
      }

      document.head.appendChild(script);
    }
  }

  if (prefs.errorReporting === true && isSafeSentryDsn(telemetry.sentryDsn)) {
    const dsn = telemetry.sentryDsn;
    if (!emittedSentryDsns.has(dsn) && typeof window !== 'undefined') {
      emittedSentryDsns.add(dsn);
      window.dispatchEvent(
        new CustomEvent(SENTRY_READY_EVENT, {
          detail: {
            dsn,
            environment: telemetry.sentryEnvironment,
            tracesSampleRate: telemetry.sentryTracesSampleRate,
          },
        }),
      );
    }
  }
}

export async function syncConsentWithServer(
  isAuthenticated: boolean,
  hasPrivacyModule: boolean,
  prefs: ConsentPreferences,
  previousPrefs?: ConsentPreferences | null,
): Promise<void> {
  if (!isAuthenticated || !hasPrivacyModule) {
    return;
  }

  const headers = csrfHeaders();
  const entries: readonly [string, boolean, boolean][] = [
    ['telemetry_analytics', prefs.analytics, previousPrefs?.analytics === true],
    ['telemetry_error_reporting', prefs.errorReporting, previousPrefs?.errorReporting === true],
  ];

  const requests = entries.flatMap(([purpose, enabled, wasEnabled]) => {
    if (!enabled && !wasEnabled) {
      return [];
    }
    const url = enabled ? '/settings/privacy/consents' : '/settings/privacy/consents/withdraw';
    const body = enabled
      ? { purpose, policyVersion: prefs.policyVersion, source: 'consent_banner' }
      : { purpose };

    return [
      fetch(url, {
        method: 'POST',
        credentials: 'same-origin',
        headers,
        body: JSON.stringify(body),
      }).catch(() => undefined),
    ];
  });

  if (requests.length === 0) {
    return;
  }

  await Promise.allSettled(requests);
}

export function openConsentPreferences(): void {
  if (typeof window === 'undefined') {
    return;
  }
  window.dispatchEvent(new CustomEvent(OPEN_CONSENT_BANNER_EVENT));
}
