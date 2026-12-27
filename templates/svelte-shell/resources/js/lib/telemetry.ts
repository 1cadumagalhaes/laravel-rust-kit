import { csrfHeaders } from '@/lib/webauthn';
import type {
  AnalyticsProvider,
  TelemetryAnalyticsProvider,
  TelemetryPublicDto,
} from '@/types/pages';

export type { AnalyticsProvider, TelemetryAnalyticsProvider };

export const OPEN_CONSENT_BANNER_EVENT = 'lrk:open-consent-banner';
export const CONSENT_COOKIE_NAME = 'kit_consent';

const CONSENT_COOKIE_MAX_AGE_SECONDS = 31536000;
const CONTROL_OR_WHITESPACE_RE = /[\s\u0000-\u001F\u007F]/;
const GA4_SITE_ID_RE = /^G-[A-Za-z0-9]{4,32}$/;
const PII_KEY_RE =
  /email|password|token|secret|cpf|cnpj|tax_?id|phone|credit_?card|card_?number|authorization|cookie/i;
const MAX_PROPERTY_STRING_LENGTH = 200;
const MAX_EVENT_QUEUE_SIZE = 25;

export interface TelemetryConsentChoice {
  policyVersion: string;
  analytics: boolean;
  errorReporting: boolean;
  updatedAt: string;
}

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

interface QueuedAnalyticsEvent {
  event: string;
  properties: Record<string, AnalyticsPropertyValue>;
}

interface SentryRuntimeConfig {
  dsn: string;
  environment: string | null;
  tracesSampleRate: number;
}

interface PostHogLike {
  init?(token: string, config?: Record<string, unknown>): void;
  capture?(event: string, properties?: Record<string, unknown>): void;
  identify?(distinctId: string, properties?: Record<string, unknown>): void;
  reset?(): void;
  opt_in_capturing?(): void;
  opt_out_capturing?(): void;
}

interface UmamiLike {
  track?(event: string, data?: Record<string, AnalyticsPropertyValue>): void;
}

type TelemetryWindow = Window & {
  __LRK_TELEMETRY_SENTRY__?: SentryRuntimeConfig;
  __LRK_TELEMETRY_SENTRY_READY__?: boolean;
  dataLayer?: unknown[];
  gtag?: (...args: unknown[]) => void;
  posthog?: PostHogLike;
  plausible?: (
    event: string,
    options?: { props?: Record<string, AnalyticsPropertyValue> },
  ) => void;
  umami?: UmamiLike;
};

let analyticsConsentGranted = false;
let analyticsProviderReady = false;
let activeProvider: TelemetryAnalyticsProvider = 'none';
let activeTelemetry: TelemetryPublicDto | null = null;
let activeGa4SiteId: string | null = null;
let ga4Initialized = false;
let posthogInitialized = false;
let lastPagePath: string | null = null;
let eventQueue: QueuedAnalyticsEvent[] = [];

const registeredAdapters = new Set<AnalyticsAdapter>();
const initializedCustomAdapters = new Set<AnalyticsAdapter>();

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

export function registerAnalyticsAdapter(adapter: AnalyticsAdapter): () => void {
  registeredAdapters.add(adapter);

  if (
    analyticsConsentGranted &&
    activeProvider === 'custom' &&
    activeTelemetry !== null &&
    !initializedCustomAdapters.has(adapter)
  ) {
    try {
      adapter.init?.(activeTelemetry);
      initializedCustomAdapters.add(adapter);
    } catch {
      /* Adapter init failures must never interrupt the app. */
    }
  }

  return () => {
    registeredAdapters.delete(adapter);
    initializedCustomAdapters.delete(adapter);
  };
}

export function sanitizeAnalyticsProperties(
  properties?: AnalyticsProperties,
): Record<string, AnalyticsPropertyValue> {
  if (!properties || typeof properties !== 'object') {
    return {};
  }

  const sanitized: Record<string, AnalyticsPropertyValue> = {};
  for (const [key, value] of Object.entries(properties)) {
    if (key.trim() === '' || PII_KEY_RE.test(key)) {
      continue;
    }
    if (value === null || value === undefined) {
      continue;
    }
    if (typeof value === 'string') {
      sanitized[key] =
        value.length > MAX_PROPERTY_STRING_LENGTH
          ? value.slice(0, MAX_PROPERTY_STRING_LENGTH)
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
  const trimmed = rawPath.trim();
  if (trimmed === '') {
    return '/';
  }
  let path = trimmed;
  if (/^https?:\/\//i.test(trimmed)) {
    try {
      path = new URL(trimmed).pathname;
    } catch {
      path = trimmed;
    }
  }
  const withoutQuery = (path.split(/[?#]/, 1)[0] ?? '').trim();
  if (withoutQuery === '') {
    return '/';
  }
  const normalized = withoutQuery.startsWith('/') ? withoutQuery : `/${withoutQuery}`;
  return normalized.replace(/(\/checkout\/public\/thanks\/)[^/]+/i, '$1[redacted]');
}

function dispatchAnalyticsEvent(
  event: string,
  properties: Record<string, AnalyticsPropertyValue>,
): void {
  if (typeof window === 'undefined') {
    return;
  }

  const win = window as TelemetryWindow;

  if (activeProvider === 'ga4' && typeof win.gtag === 'function') {
    try {
      win.gtag('event', event, properties);
    } catch {
      /* Provider failures must never interrupt the app. */
    }
  } else if (activeProvider === 'posthog' && typeof win.posthog?.capture === 'function') {
    try {
      win.posthog.capture(event, properties);
    } catch {
      /* Provider failures must never interrupt the app. */
    }
  } else if (activeProvider === 'plausible' && typeof win.plausible === 'function') {
    try {
      win.plausible(event, { props: properties });
    } catch {
      /* Provider failures must never interrupt the app. */
    }
  } else if (activeProvider === 'umami' && typeof win.umami?.track === 'function') {
    try {
      win.umami.track(event, properties);
    } catch {
      /* Provider failures must never interrupt the app. */
    }
  }

  for (const adapter of registeredAdapters) {
    try {
      adapter.track(event, properties);
    } catch {
      /* Adapter failures must never interrupt the app. */
    }
  }
}

function flushEventQueue(): void {
  if (!analyticsConsentGranted || eventQueue.length === 0) {
    return;
  }
  const pending = eventQueue;
  eventQueue = [];
  for (const entry of pending) {
    dispatchAnalyticsEvent(entry.event, entry.properties);
  }
}

export function trackEvent(event: string, properties?: AnalyticsProperties): void {
  if (typeof window === 'undefined' || !analyticsConsentGranted) {
    return;
  }

  const cleanEvent = event.trim();
  if (cleanEvent === '') {
    return;
  }

  const cleanProperties = sanitizeAnalyticsProperties(properties);

  if (!analyticsProviderReady) {
    if (eventQueue.length >= MAX_EVENT_QUEUE_SIZE) {
      eventQueue.shift();
    }
    eventQueue.push({ event: cleanEvent, properties: cleanProperties });
    return;
  }

  dispatchAnalyticsEvent(cleanEvent, cleanProperties);
}

export function trackPageView(path?: string, title?: string): void {
  if (typeof window === 'undefined' || !analyticsConsentGranted) {
    return;
  }

  const rawPath =
    path ?? `${window.location.pathname}${window.location.search}${window.location.hash}`;
  const redactedPath = redactAnalyticsPath(rawPath);
  if (redactedPath === lastPagePath) {
    return;
  }
  lastPagePath = redactedPath;

  const pageTitle = title ?? (typeof document !== 'undefined' ? document.title : undefined);
  const win = window as TelemetryWindow;

  if (activeProvider === 'ga4' && typeof win.gtag === 'function') {
    try {
      const payload: Record<string, AnalyticsPropertyValue> = { page_path: redactedPath };
      if (pageTitle) {
        payload.page_title = pageTitle.slice(0, MAX_PROPERTY_STRING_LENGTH);
      }
      win.gtag('event', 'page_view', payload);
    } catch {
      /* Provider failures must never interrupt the app. */
    }
  } else if (activeProvider === 'posthog' && typeof win.posthog?.capture === 'function') {
    try {
      const payload: Record<string, AnalyticsPropertyValue> = { $current_url: redactedPath };
      if (pageTitle) {
        payload.title = pageTitle.slice(0, MAX_PROPERTY_STRING_LENGTH);
      }
      win.posthog.capture('$pageview', payload);
    } catch {
      /* Provider failures must never interrupt the app. */
    }
  }
  // Plausible and Umami auto-track pushState pageviews; do not double-fire.

  for (const adapter of registeredAdapters) {
    try {
      adapter.pageView?.(redactedPath, pageTitle);
    } catch {
      /* Adapter failures must never interrupt the app. */
    }
  }
}

export function identifyAnalyticsUser(
  userId: string | null | undefined,
  traits?: AnalyticsProperties,
): void {
  if (typeof window === 'undefined' || !analyticsConsentGranted) {
    return;
  }

  const opaqueId = typeof userId === 'string' ? userId.trim() : '';
  if (opaqueId === '' || opaqueId.includes('@')) {
    return;
  }

  const cleanTraits = sanitizeAnalyticsProperties(traits);
  const win = window as TelemetryWindow;

  if (activeProvider === 'ga4' && typeof win.gtag === 'function') {
    try {
      win.gtag('set', { user_id: opaqueId });
    } catch {
      /* Provider failures must never interrupt the app. */
    }
  } else if (activeProvider === 'posthog' && typeof win.posthog?.identify === 'function') {
    try {
      win.posthog.identify(opaqueId, cleanTraits);
    } catch {
      /* Provider failures must never interrupt the app. */
    }
  }

  for (const adapter of registeredAdapters) {
    try {
      adapter.identify?.(opaqueId, cleanTraits);
    } catch {
      /* Adapter failures must never interrupt the app. */
    }
  }
}

export function resetAnalyticsUser(): void {
  if (typeof window === 'undefined') {
    return;
  }

  const win = window as TelemetryWindow;

  if ((activeProvider === 'ga4' || ga4Initialized) && typeof win.gtag === 'function') {
    try {
      win.gtag('set', { user_id: null });
    } catch {
      /* Provider failures must never interrupt the app. */
    }
  }

  if (
    (activeProvider === 'posthog' || posthogInitialized) &&
    typeof win.posthog?.reset === 'function'
  ) {
    try {
      win.posthog.reset();
    } catch {
      /* Provider failures must never interrupt the app. */
    }
  }

  for (const adapter of registeredAdapters) {
    try {
      adapter.reset?.();
    } catch {
      /* Adapter failures must never interrupt the app. */
    }
  }
}

function revokeAnalytics(): void {
  analyticsConsentGranted = false;
  analyticsProviderReady = false;
  eventQueue = [];
  lastPagePath = null;

  if (typeof window !== 'undefined') {
    const win = window as TelemetryWindow;
    if ((ga4Initialized || typeof win.gtag === 'function') && typeof win.gtag === 'function') {
      try {
        win.gtag('consent', 'update', { analytics_storage: 'denied' });
      } catch {
        /* Ignore provider revocation errors. */
      }
    }
    if (
      (posthogInitialized || typeof win.posthog?.opt_out_capturing === 'function') &&
      typeof win.posthog?.opt_out_capturing === 'function'
    ) {
      try {
        win.posthog.opt_out_capturing();
      } catch {
        /* Ignore provider revocation errors. */
      }
    }
  }

  for (const adapter of registeredAdapters) {
    try {
      adapter.optOut?.();
    } catch {
      /* Ignore adapter revocation errors. */
    }
  }
}

function clampSampleRate(rate: number): number {
  if (!Number.isFinite(rate)) {
    return 0;
  }
  return Math.min(1, Math.max(0, rate));
}

function resolvePosthogApiHost(telemetry: TelemetryPublicDto): string {
  if (isValidHttpsUrl(telemetry.analyticsApiHost)) {
    return telemetry.analyticsApiHost.trim().replace(/\/+$/, '');
  }
  if (isValidHttpsUrl(telemetry.analyticsScriptUrl)) {
    try {
      const parsed = new URL(telemetry.analyticsScriptUrl.trim());
      if (parsed.hostname === 'us-assets.i.posthog.com') {
        return 'https://us.i.posthog.com';
      }
      if (parsed.hostname === 'eu-assets.i.posthog.com') {
        return 'https://eu.i.posthog.com';
      }
      return parsed.origin;
    } catch {
      /* Fall back below. */
    }
  }
  return 'https://us.i.posthog.com';
}

function initPosthogIfNeeded(win: TelemetryWindow, siteId: string, apiHost: string): void {
  if (siteId === '' || typeof win.posthog?.init !== 'function') {
    return;
  }
  if (!posthogInitialized) {
    try {
      win.posthog.init(siteId, {
        api_host: apiHost,
        capture_pageview: false,
        disable_session_recording: true,
      });
      posthogInitialized = true;
    } catch {
      /* Ignore PostHog init failures. */
    }
  } else {
    try {
      win.posthog.opt_in_capturing?.();
    } catch {
      /* Ignore PostHog opt-in failures. */
    }
  }
}

function initCustomAdapters(telemetry: TelemetryPublicDto): void {
  for (const adapter of registeredAdapters) {
    if (initializedCustomAdapters.has(adapter)) {
      continue;
    }
    try {
      adapter.init?.(telemetry);
      initializedCustomAdapters.add(adapter);
    } catch {
      /* Adapter init failures must never interrupt the app. */
    }
  }
}

function injectAnalyticsScript(telemetry: TelemetryPublicDto): void {
  if (typeof window === 'undefined' || typeof document === 'undefined') {
    return;
  }

  const provider = telemetry.analyticsProvider;
  activeProvider = provider;
  activeTelemetry = telemetry;

  if (provider === 'none') {
    analyticsProviderReady = false;
    return;
  }

  const win = window as TelemetryWindow;
  const siteId = telemetry.analyticsSiteId?.trim() ?? '';
  const selector = `script[data-lrk-analytics="${provider}"]`;
  const existing = document.querySelector<HTMLScriptElement>(selector);

  if (provider === 'ga4') {
    if (!GA4_SITE_ID_RE.test(siteId)) {
      return;
    }
    const rawScriptUrl = telemetry.analyticsScriptUrl?.trim() ?? '';
    const scriptSrc =
      rawScriptUrl !== ''
        ? isValidHttpsUrl(rawScriptUrl)
          ? rawScriptUrl
          : null
        : `https://www.googletagmanager.com/gtag/js?id=${encodeURIComponent(siteId)}`;
    if (!scriptSrc) {
      return;
    }

    win.dataLayer = win.dataLayer ?? [];
    if (typeof win.gtag !== 'function') {
      win.gtag = function gtag(): void {
        win.dataLayer?.push(arguments);
      };
    }

    if (!ga4Initialized || activeGa4SiteId !== siteId) {
      win.gtag('js', new Date());
      win.gtag('config', siteId, { send_page_view: false });
      ga4Initialized = true;
      activeGa4SiteId = siteId;
    }

    if (!existing) {
      const script = document.createElement('script');
      script.async = true;
      script.src = scriptSrc;
      script.setAttribute('data-lrk-analytics', 'ga4');
      script.addEventListener('load', () => {
        if (!analyticsConsentGranted) {
          return;
        }
        analyticsProviderReady = true;
        flushEventQueue();
        trackPageView();
      });
      document.head.appendChild(script);
    }

    win.gtag('consent', 'update', { analytics_storage: 'granted' });
    analyticsProviderReady = true;
    flushEventQueue();
    trackPageView();
    return;
  }

  if (provider === 'posthog') {
    if (!isValidHttpsUrl(telemetry.analyticsScriptUrl)) {
      return;
    }
    const apiHost = resolvePosthogApiHost(telemetry);

    if (existing) {
      if (win.posthog) {
        initPosthogIfNeeded(win, siteId, apiHost);
        analyticsProviderReady = true;
        flushEventQueue();
        trackPageView();
      }
      return;
    }

    const script = document.createElement('script');
    script.defer = true;
    script.src = telemetry.analyticsScriptUrl.trim();
    script.setAttribute('data-lrk-analytics', 'posthog');
    if (siteId !== '') {
      script.setAttribute('data-ph-project-id', siteId);
    }
    script.addEventListener('load', () => {
      if (!analyticsConsentGranted) {
        try {
          win.posthog?.opt_out_capturing?.();
        } catch {
          /* Ignore provider revocation errors. */
        }
        return;
      }
      initPosthogIfNeeded(win, siteId, apiHost);
      analyticsProviderReady = true;
      flushEventQueue();
      trackPageView();
    });
    document.head.appendChild(script);
    return;
  }

  if (provider === 'plausible' || provider === 'umami') {
    if (!isValidHttpsUrl(telemetry.analyticsScriptUrl) || siteId === '') {
      return;
    }

    if (existing) {
      analyticsProviderReady = true;
      flushEventQueue();
      return;
    }

    const script = document.createElement('script');
    script.defer = true;
    script.src = telemetry.analyticsScriptUrl.trim();
    script.setAttribute('data-lrk-analytics', provider);
    script.setAttribute(provider === 'plausible' ? 'data-domain' : 'data-website-id', siteId);
    script.addEventListener('load', () => {
      if (!analyticsConsentGranted) {
        return;
      }
      analyticsProviderReady = true;
      flushEventQueue();
    });
    document.head.appendChild(script);
    return;
  }

  if (provider === 'custom') {
    if (isValidHttpsUrl(telemetry.analyticsScriptUrl) && !existing) {
      const script = document.createElement('script');
      script.defer = true;
      script.src = telemetry.analyticsScriptUrl.trim();
      script.setAttribute('data-lrk-analytics', 'custom');
      if (siteId !== '') {
        script.setAttribute('data-ph-project-id', siteId);
        script.setAttribute('data-project-key', siteId);
      }
      script.addEventListener('load', () => {
        if (!analyticsConsentGranted) {
          return;
        }
        flushEventQueue();
        trackPageView();
      });
      document.head.appendChild(script);
    }

    initCustomAdapters(telemetry);
    analyticsProviderReady = true;
    flushEventQueue();
    trackPageView();
  }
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
    revokeAnalytics();
    return;
  }

  if (choice.analytics) {
    analyticsConsentGranted = true;
    injectAnalyticsScript(telemetry);
  } else {
    revokeAnalytics();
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
