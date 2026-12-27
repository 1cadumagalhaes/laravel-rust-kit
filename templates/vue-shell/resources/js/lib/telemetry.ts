import { csrfHeaders } from '@/lib/webauthn';
import type { AnalyticsProvider, TelemetryPublicDto } from '@/types/pages';

export interface TelemetryConsentRecord {
  essential: true;
  analytics: boolean;
  errorReporting: boolean;
  policyVersion: string;
  updatedAt: string;
}

export const OPEN_CONSENT_BANNER_EVENT = 'lrk:open-consent-banner';

export type AnalyticsPropertyValue = string | number | boolean;

export type AnalyticsProperties = Record<string, AnalyticsPropertyValue | null | undefined>;

export interface AnalyticsAdapter {
  name: string;
  init?(config: TelemetryPublicDto): void;
  pageView?(path: string, title?: string): void;
  track(event: string, properties?: Record<string, AnalyticsPropertyValue>): void;
  identify?(userId: string, traits?: Record<string, AnalyticsPropertyValue>): void;
  reset?(): void;
  optOut?(): void;
}

interface TelemetryWindow extends Window {
  dataLayer?: unknown[];
  gtag?: (...args: unknown[]) => void;
  posthog?: {
    init?: (apiKey: string, config?: Record<string, unknown>) => void;
    capture?: (event: string, properties?: Record<string, unknown>) => void;
    identify?: (distinctId: string, properties?: Record<string, unknown>) => void;
    reset?: () => void;
    opt_out_capturing?: () => void;
    opt_in_capturing?: () => void;
  };
  plausible?: (
    event: string,
    options?: { props?: Record<string, AnalyticsPropertyValue> },
  ) => void;
  umami?: {
    track?: (event: string, properties?: Record<string, AnalyticsPropertyValue>) => void;
  };
}

interface QueuedAnalyticsEvent {
  event: string;
  properties: Record<string, AnalyticsPropertyValue>;
}

const CONSENT_STORAGE_PREFIX = 'lrk-telemetry-consent:';
const CONSENT_COOKIE_NAME = 'kit_consent';
const CONSENT_COOKIE_MAX_AGE_SECONDS = 31536000;
const CONTROL_OR_WHITESPACE_RE = /[\s\u0000-\u001f\u007f]/;
const GA4_MEASUREMENT_ID_RE = /^G-[A-Za-z0-9]{4,32}$/;
const SENSITIVE_KEY_RE =
  /email|password|token|secret|cpf|cnpj|tax_?id|phone|credit_?card|card_?number|authorization|cookie/i;
const MAX_QUEUED_EVENTS = 25;
const MAX_STRING_PROPERTY_LENGTH = 200;

let dispatchedSentryKey: string | null = null;
let analyticsConsentGranted = false;
let analyticsReady = false;
let activeAnalyticsProvider: AnalyticsProvider = 'none';
let activeAnalyticsConfig: TelemetryPublicDto | null = null;
let initializedProviderKey: string | null = null;
let lastPagePath: string | null = null;
let pendingIdentity: { userId: string; traits: Record<string, AnalyticsPropertyValue> } | null =
  null;

const eventQueue: QueuedAnalyticsEvent[] = [];
const registeredAdapters = new Set<AnalyticsAdapter>();

export function consentStorageKey(policyVersion: string): string {
  return `${CONSENT_STORAGE_PREFIX}${policyVersion}`;
}

export function openConsentPreferences(): void {
  if (typeof window === 'undefined') {
    return;
  }
  window.dispatchEvent(new CustomEvent(OPEN_CONSENT_BANNER_EVENT));
}

export function registerAnalyticsAdapter(adapter: AnalyticsAdapter): () => void {
  registeredAdapters.add(adapter);
  if (analyticsConsentGranted && activeAnalyticsProvider === 'custom' && activeAnalyticsConfig) {
    try {
      adapter.init?.(activeAnalyticsConfig);
    } catch {
      /* Swallow adapter initialization errors. */
    }
  }
  return () => {
    registeredAdapters.delete(adapter);
  };
}

export function sanitizeAnalyticsProperties(
  properties?: AnalyticsProperties,
): Record<string, AnalyticsPropertyValue> {
  const sanitized: Record<string, AnalyticsPropertyValue> = {};
  if (!properties || typeof properties !== 'object') {
    return sanitized;
  }
  for (const [key, value] of Object.entries(properties)) {
    if (key.trim() === '' || SENSITIVE_KEY_RE.test(key)) {
      continue;
    }
    if (value === null || value === undefined) {
      continue;
    }
    if (typeof value === 'string') {
      sanitized[key] =
        value.length > MAX_STRING_PROPERTY_LENGTH
          ? value.slice(0, MAX_STRING_PROPERTY_LENGTH)
          : value;
    } else if (typeof value === 'number') {
      if (Number.isFinite(value)) {
        sanitized[key] = value;
      }
    } else if (typeof value === 'boolean') {
      sanitized[key] = value;
    }
  }
  return sanitized;
}

export function redactAnalyticsPath(rawPath: string): string {
  let path = rawPath;
  try {
    if (/^[a-zA-Z][a-zA-Z0-9+.-]*:\/\//.test(rawPath)) {
      path = new URL(rawPath).pathname;
    }
  } catch {
    /* Fallback to manual path normalization below. */
  }
  const withoutHash = path.split('#')[0] ?? '';
  const withoutQuery = withoutHash.split('?')[0] ?? '';
  const normalized = withoutQuery.startsWith('/') ? withoutQuery : `/${withoutQuery}`;
  return normalized.replace(/(\/checkout\/public\/thanks\/)[^/]+/i, '$1[redacted]');
}

function resolvePostHogApiHost(dto: TelemetryPublicDto): string {
  if (isSafeHttpsScriptUrl(dto.analyticsApiHost)) {
    return dto.analyticsApiHost.replace(/\/+$/, '');
  }
  if (isSafeHttpsScriptUrl(dto.analyticsScriptUrl)) {
    try {
      const parsed = new URL(dto.analyticsScriptUrl);
      const host = parsed.hostname.toLowerCase();
      if (host === 'us-assets.i.posthog.com') {
        return 'https://us.i.posthog.com';
      }
      if (host === 'eu-assets.i.posthog.com') {
        return 'https://eu.i.posthog.com';
      }
      return parsed.origin;
    } catch {
      /* Fallback below. */
    }
  }
  return 'https://us.i.posthog.com';
}

function dispatchSingleEvent(
  event: string,
  properties: Record<string, AnalyticsPropertyValue>,
): void {
  if (typeof window === 'undefined') {
    return;
  }
  const win = window as TelemetryWindow;

  if (activeAnalyticsProvider === 'ga4' && typeof win.gtag === 'function') {
    try {
      win.gtag('event', event, properties);
    } catch {
      /* Swallow provider errors. */
    }
  } else if (
    activeAnalyticsProvider === 'posthog' &&
    typeof win.posthog?.capture === 'function'
  ) {
    try {
      win.posthog.capture(event, properties);
    } catch {
      /* Swallow provider errors. */
    }
  } else if (activeAnalyticsProvider === 'plausible' && typeof win.plausible === 'function') {
    try {
      win.plausible(event, { props: properties });
    } catch {
      /* Swallow provider errors. */
    }
  } else if (activeAnalyticsProvider === 'umami' && typeof win.umami?.track === 'function') {
    try {
      win.umami.track(event, properties);
    } catch {
      /* Swallow provider errors. */
    }
  }

  for (const adapter of registeredAdapters) {
    try {
      adapter.track(event, properties);
    } catch {
      /* Swallow adapter errors. */
    }
  }
}

function flushPendingIdentity(): void {
  if (!pendingIdentity || !analyticsConsentGranted || !analyticsReady) {
    return;
  }
  const { userId, traits } = pendingIdentity;
  pendingIdentity = null;
  identifyAnalyticsUser(userId, traits);
}

function flushEventQueue(): void {
  if (!analyticsConsentGranted || eventQueue.length === 0) {
    return;
  }
  const queued = eventQueue.splice(0, eventQueue.length);
  for (const item of queued) {
    dispatchSingleEvent(item.event, item.properties);
  }
}

function revokeAnalytics(): void {
  analyticsConsentGranted = false;
  analyticsReady = false;
  activeAnalyticsProvider = 'none';
  activeAnalyticsConfig = null;
  initializedProviderKey = null;
  lastPagePath = null;
  pendingIdentity = null;
  eventQueue.length = 0;

  if (typeof window === 'undefined') {
    return;
  }
  const win = window as TelemetryWindow;

  if (typeof win.gtag === 'function') {
    try {
      win.gtag('consent', 'update', { analytics_storage: 'denied' });
    } catch {
      /* Swallow provider errors. */
    }
  }
  if (typeof win.posthog?.opt_out_capturing === 'function') {
    try {
      win.posthog.opt_out_capturing();
    } catch {
      /* Swallow provider errors. */
    }
  }
  for (const adapter of registeredAdapters) {
    try {
      adapter.optOut?.();
    } catch {
      /* Swallow adapter errors. */
    }
  }
}

export function trackEvent(event: string, properties?: AnalyticsProperties): void {
  if (!analyticsConsentGranted) {
    return;
  }
  const name = event.trim();
  if (name === '') {
    return;
  }
  const sanitized = sanitizeAnalyticsProperties(properties);
  if (!analyticsReady) {
    if (eventQueue.length >= MAX_QUEUED_EVENTS) {
      eventQueue.shift();
    }
    eventQueue.push({ event: name, properties: sanitized });
    return;
  }
  dispatchSingleEvent(name, sanitized);
}

export function trackPageView(path?: string, title?: string): void {
  if (!analyticsConsentGranted || typeof window === 'undefined') {
    return;
  }
  const rawPath =
    path ?? `${window.location.pathname}${window.location.search}${window.location.hash}`;
  const redactedPath = redactAnalyticsPath(rawPath);
  if (redactedPath === lastPagePath) {
    return;
  }
  lastPagePath = redactedPath;

  const rawTitle = title ?? (typeof document !== 'undefined' ? document.title : undefined);
  const pageTitle =
    typeof rawTitle === 'string' && rawTitle !== ''
      ? rawTitle.slice(0, MAX_STRING_PROPERTY_LENGTH)
      : undefined;
  const win = window as TelemetryWindow;

  if (activeAnalyticsProvider === 'ga4' && typeof win.gtag === 'function') {
    try {
      win.gtag('event', 'page_view', {
        page_path: redactedPath,
        ...(pageTitle ? { page_title: pageTitle } : {}),
      });
    } catch {
      /* Swallow provider errors. */
    }
  } else if (
    activeAnalyticsProvider === 'posthog' &&
    analyticsReady &&
    typeof win.posthog?.capture === 'function'
  ) {
    try {
      win.posthog.capture('$pageview', {
        $current_url: `${window.location.origin}${redactedPath}`,
        $pathname: redactedPath,
        ...(pageTitle ? { title: pageTitle } : {}),
      });
    } catch {
      /* Swallow provider errors. */
    }
  }
  // Do NOT double-fire Plausible or Umami: both auto-track pushState navigation.

  for (const adapter of registeredAdapters) {
    try {
      adapter.pageView?.(redactedPath, pageTitle);
    } catch {
      /* Swallow adapter errors. */
    }
  }
}

export function identifyAnalyticsUser(
  userId: string | null | undefined,
  traits?: AnalyticsProperties,
): void {
  if (!analyticsConsentGranted || typeof window === 'undefined') {
    return;
  }
  const normalizedId = typeof userId === 'string' ? userId.trim() : '';
  if (normalizedId === '' || normalizedId.includes('@')) {
    return;
  }
  const sanitizedTraits = sanitizeAnalyticsProperties(traits);

  if (!analyticsReady) {
    pendingIdentity = { userId: normalizedId, traits: sanitizedTraits };
    return;
  }

  const win = window as TelemetryWindow;
  if (activeAnalyticsProvider === 'ga4' && typeof win.gtag === 'function') {
    try {
      win.gtag('set', { user_id: normalizedId });
    } catch {
      /* Swallow provider errors. */
    }
  } else if (
    activeAnalyticsProvider === 'posthog' &&
    typeof win.posthog?.identify === 'function'
  ) {
    try {
      win.posthog.identify(normalizedId, sanitizedTraits);
    } catch {
      /* Swallow provider errors. */
    }
  }

  for (const adapter of registeredAdapters) {
    try {
      adapter.identify?.(normalizedId, sanitizedTraits);
    } catch {
      /* Swallow adapter errors. */
    }
  }
}

export function resetAnalyticsUser(): void {
  pendingIdentity = null;
  if (typeof window === 'undefined') {
    return;
  }
  const win = window as TelemetryWindow;

  if (typeof win.gtag === 'function') {
    try {
      win.gtag('set', { user_id: null });
    } catch {
      /* Swallow provider errors. */
    }
  }
  if (typeof win.posthog?.reset === 'function') {
    try {
      win.posthog.reset();
    } catch {
      /* Swallow provider errors. */
    }
  }
  for (const adapter of registeredAdapters) {
    try {
      adapter.reset?.();
    } catch {
      /* Swallow adapter errors. */
    }
  }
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

function appendAnalyticsScript(
  src: string,
  configure?: (script: HTMLScriptElement) => void,
  onLoad?: () => void,
): HTMLScriptElement | null {
  if (
    typeof document === 'undefined' ||
    document.querySelector('script[data-lrk-telemetry="analytics"]') !== null
  ) {
    return null;
  }
  const script = document.createElement('script');
  script.async = true;
  script.defer = true;
  script.src = src;
  script.dataset.lrkTelemetry = 'analytics';
  script.referrerPolicy = 'no-referrer';
  configure?.(script);
  if (onLoad) {
    script.addEventListener('load', onLoad, { once: true });
  }
  document.head.appendChild(script);
  return script;
}

function initializeAnalyticsProvider(dto: TelemetryPublicDto): void {
  if (typeof window === 'undefined' || typeof document === 'undefined') {
    return;
  }
  const win = window as TelemetryWindow;
  const provider = dto.analyticsProvider;
  const siteId = dto.analyticsSiteId?.trim() ?? '';
  const apiHost = dto.analyticsApiHost?.trim() ?? '';
  const providerKey = `${provider}|${dto.analyticsScriptUrl ?? ''}|${siteId}|${apiHost}`;

  analyticsConsentGranted = true;
  activeAnalyticsProvider = provider;
  activeAnalyticsConfig = dto;

  if (initializedProviderKey === providerKey) {
    if (provider === 'ga4' && typeof win.gtag === 'function') {
      try {
        win.gtag('consent', 'update', { analytics_storage: 'granted' });
      } catch {
        /* Swallow provider errors. */
      }
    } else if (provider === 'posthog' && typeof win.posthog?.opt_in_capturing === 'function') {
      try {
        win.posthog.opt_in_capturing();
      } catch {
        /* Swallow provider errors. */
      }
    }
    return;
  }

  initializedProviderKey = providerKey;

  if (provider === 'ga4') {
    if (!GA4_MEASUREMENT_ID_RE.test(siteId)) {
      analyticsReady = false;
      return;
    }
    win.dataLayer = win.dataLayer || [];
    if (typeof win.gtag !== 'function') {
      win.gtag = function gtag() {
        win.dataLayer?.push(arguments);
      };
    }
    try {
      win.gtag('js', new Date());
      win.gtag('config', siteId, { send_page_view: false });
    } catch {
      /* Swallow provider errors. */
    }
    const scriptSrc = isSafeHttpsScriptUrl(dto.analyticsScriptUrl)
      ? dto.analyticsScriptUrl
      : `https://www.googletagmanager.com/gtag/js?id=${encodeURIComponent(siteId)}`;
    appendAnalyticsScript(scriptSrc);
    try {
      win.gtag('consent', 'update', { analytics_storage: 'granted' });
    } catch {
      /* Swallow provider errors. */
    }
    analyticsReady = true;
    flushPendingIdentity();
    flushEventQueue();
    trackPageView();
    return;
  }

  if (provider === 'posthog') {
    if (!isSafeHttpsScriptUrl(dto.analyticsScriptUrl)) {
      analyticsReady = false;
      return;
    }
    const resolvedApiHost = resolvePostHogApiHost(dto);
    const finishPostHogInit = (): void => {
      if (!analyticsConsentGranted) {
        return;
      }
      if (siteId !== '' && typeof win.posthog?.init === 'function') {
        try {
          win.posthog.init(siteId, {
            api_host: resolvedApiHost,
            capture_pageview: false,
            disable_session_recording: true,
          });
        } catch {
          /* Swallow provider errors. */
        }
      }
      analyticsReady = true;
      flushPendingIdentity();
      flushEventQueue();
      trackPageView();
    };
    const appended = appendAnalyticsScript(
      dto.analyticsScriptUrl,
      (script) => {
        if (siteId !== '') {
          script.dataset.projectKey = siteId;
        }
      },
      finishPostHogInit,
    );
    if (!appended) {
      if (typeof win.posthog?.opt_in_capturing === 'function') {
        try {
          win.posthog.opt_in_capturing();
        } catch {
          /* Swallow provider errors. */
        }
      }
      if (typeof win.posthog?.init === 'function') {
        finishPostHogInit();
      }
    }
    return;
  }

  if (provider === 'plausible') {
    if (!isSafeHttpsScriptUrl(dto.analyticsScriptUrl)) {
      analyticsReady = false;
      return;
    }
    const appended = appendAnalyticsScript(
      dto.analyticsScriptUrl,
      (script) => {
        if (siteId !== '') {
          script.dataset.domain = siteId;
        }
      },
      () => {
        if (!analyticsConsentGranted) {
          return;
        }
        analyticsReady = true;
        flushPendingIdentity();
        flushEventQueue();
      },
    );
    if (!appended && typeof win.plausible === 'function') {
      analyticsReady = true;
      flushPendingIdentity();
      flushEventQueue();
    }
    return;
  }

  if (provider === 'umami') {
    if (!isSafeHttpsScriptUrl(dto.analyticsScriptUrl)) {
      analyticsReady = false;
      return;
    }
    const appended = appendAnalyticsScript(
      dto.analyticsScriptUrl,
      (script) => {
        if (siteId !== '') {
          script.dataset.websiteId = siteId;
        }
      },
      () => {
        if (!analyticsConsentGranted) {
          return;
        }
        analyticsReady = true;
        flushPendingIdentity();
        flushEventQueue();
      },
    );
    if (!appended && typeof win.umami?.track === 'function') {
      analyticsReady = true;
      flushPendingIdentity();
      flushEventQueue();
    }
    return;
  }

  if (provider === 'custom') {
    if (isSafeHttpsScriptUrl(dto.analyticsScriptUrl)) {
      appendAnalyticsScript(
        dto.analyticsScriptUrl,
        (script) => {
          if (siteId !== '') {
            script.dataset.projectKey = siteId;
          }
        },
        () => {
          if (!analyticsConsentGranted) {
            return;
          }
          flushPendingIdentity();
          flushEventQueue();
        },
      );
    }
    for (const adapter of registeredAdapters) {
      try {
        adapter.init?.(dto);
      } catch {
        /* Swallow adapter errors. */
      }
    }
    analyticsReady = true;
    flushPendingIdentity();
    flushEventQueue();
    trackPageView();
  }
}

export function applyTelemetry(
  dto: TelemetryPublicDto | null | undefined,
  consent: TelemetryConsentRecord | null,
): void {
  if (!consent || consent.analytics !== true) {
    revokeAnalytics();
  }

  if (typeof document === 'undefined' || !dto || dto.enabled !== true || !consent) {
    return;
  }

  if (consent.analytics === true && dto.analyticsProvider !== 'none') {
    initializeAnalyticsProvider(dto);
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
