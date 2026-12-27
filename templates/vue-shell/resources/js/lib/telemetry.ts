import { csrfHeaders } from '@/lib/webauthn';
import type { TelemetryPublicDto } from '@/types/pages';

export interface TelemetryConsentRecord {
  essential: true;
  analytics: boolean;
  errorReporting: boolean;
  policyVersion: string;
  updatedAt: string;
}

const CONSENT_STORAGE_PREFIX = 'lrk-telemetry-consent:';
const CONSENT_COOKIE_NAME = 'kit_consent';
const CONSENT_COOKIE_MAX_AGE_SECONDS = 31536000;
const CONTROL_OR_WHITESPACE_RE = /[\s\u0000-\u001f\u007f]/;

let dispatchedSentryKey: string | null = null;

export function consentStorageKey(policyVersion: string): string {
  return `${CONSENT_STORAGE_PREFIX}${policyVersion}`;
}

export function readStoredConsent(policyVersion: string): TelemetryConsentRecord | null {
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
      record.essential !== true ||
      typeof record.analytics !== 'boolean' ||
      typeof record.errorReporting !== 'boolean' ||
      record.policyVersion !== policyVersion ||
      typeof record.updatedAt !== 'string' ||
      record.updatedAt.trim() === ''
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

export function saveStoredConsent(record: TelemetryConsentRecord): void {
  if (typeof window === 'undefined') {
    return;
  }
  try {
    window.localStorage.setItem(consentStorageKey(record.policyVersion), JSON.stringify(record));
  } catch {
    /* Storage may be unavailable in restricted browser contexts. */
  }
  if (typeof document !== 'undefined') {
    try {
      const value = record.analytics || record.errorReporting ? 'granted' : 'denied';
      const secure = window.location.protocol === 'https:' ? '; Secure' : '';
      document.cookie = `${CONSENT_COOKIE_NAME}=${value}; Path=/; Max-Age=${CONSENT_COOKIE_MAX_AGE_SECONDS}; SameSite=Lax${secure}`;
    } catch {
      /* Cookie writes may fail in sandboxed contexts. */
    }
  }
}

export function isSafeHttpsScriptUrl(raw: string | null | undefined): raw is string {
  if (typeof raw !== 'string' || raw === '' || CONTROL_OR_WHITESPACE_RE.test(raw)) {
    return false;
  }
  try {
    const parsed = new URL(raw);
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

export function isSafeSentryDsn(raw: string | null | undefined): raw is string {
  if (typeof raw !== 'string' || raw === '' || CONTROL_OR_WHITESPACE_RE.test(raw)) {
    return false;
  }
  try {
    const parsed = new URL(raw);
    return (
      parsed.protocol === 'https:' &&
      parsed.username !== '' &&
      parsed.hostname !== '' &&
      parsed.pathname !== '' &&
      parsed.pathname !== '/'
    );
  } catch {
    return false;
  }
}

export async function syncPrivacyConsent(
  record: TelemetryConsentRecord,
  isAuthenticated: boolean,
): Promise<void> {
  if (!isAuthenticated || typeof window === 'undefined') {
    return;
  }
  const entries: ReadonlyArray<{ purpose: string; granted: boolean }> = [
    { purpose: 'telemetry_analytics', granted: record.analytics },
    { purpose: 'telemetry_error_reporting', granted: record.errorReporting },
  ];
  for (const entry of entries) {
    try {
      if (entry.granted) {
        await fetch('/settings/privacy/consents', {
          method: 'POST',
          credentials: 'same-origin',
          headers: csrfHeaders(),
          body: JSON.stringify({
            purpose: entry.purpose,
            policyVersion: record.policyVersion,
            source: 'consent_banner',
          }),
        });
      } else {
        await fetch('/settings/privacy/consents/withdraw', {
          method: 'POST',
          credentials: 'same-origin',
          headers: csrfHeaders(),
          body: JSON.stringify({ purpose: entry.purpose }),
        });
      }
    } catch {
      /* Best-effort sync; local preference remains authoritative. */
    }
  }
}

export function applyTelemetry(
  dto: TelemetryPublicDto | null | undefined,
  consent: TelemetryConsentRecord | null,
): void {
  if (typeof document === 'undefined' || !dto || dto.enabled !== true || !consent) {
    return;
  }

  if (
    consent.analytics === true &&
    dto.analyticsProvider !== 'none' &&
    isSafeHttpsScriptUrl(dto.analyticsScriptUrl) &&
    document.querySelector('script[data-lrk-telemetry="analytics"]') === null
  ) {
    const script = document.createElement('script');
    script.async = true;
    script.defer = true;
    script.src = dto.analyticsScriptUrl;
    script.dataset.lrkTelemetry = 'analytics';
    script.referrerPolicy = 'no-referrer';

    const siteId = dto.analyticsSiteId?.trim() ?? '';
    if (siteId !== '') {
      if (dto.analyticsProvider === 'plausible') {
        script.dataset.domain = siteId;
      } else if (dto.analyticsProvider === 'umami') {
        script.dataset.websiteId = siteId;
      } else if (dto.analyticsProvider === 'posthog') {
        script.dataset.projectKey = siteId;
      }
    }
    document.head.appendChild(script);
  }

  if (
    consent.errorReporting === true &&
    isSafeSentryDsn(dto.sentryDsn) &&
    typeof window !== 'undefined'
  ) {
    const environment = dto.sentryEnvironment ?? 'production';
    const key = `${dto.sentryDsn}|${environment}|${dto.sentryTracesSampleRate}`;
    if (dispatchedSentryKey !== key) {
      dispatchedSentryKey = key;
      window.dispatchEvent(
        new CustomEvent('lrk:telemetry-ready', {
          detail: {
            provider: 'sentry',
            dsn: dto.sentryDsn,
            environment,
            tracesSampleRate: dto.sentryTracesSampleRate,
          },
        }),
      );
    }
  }
}
