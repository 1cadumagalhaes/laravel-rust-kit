import { csrfHeaders } from '@/lib/webauthn';
import type { AnalyticsProvider, TelemetryPublicDto } from '@/types/pages';

export const DEFAULT_CONSENT_POLICY_VERSION = '2026-12';
export const OPEN_CONSENT_BANNER_EVENT = 'lrk:open-consent-banner';
export const SENTRY_READY_EVENT = 'lrk:telemetry-sentry-ready';

const CONSENT_COOKIE_MAX_AGE_SECONDS = 15552000;
const MAX_ANALYTICS_QUEUE = 25;
const MAX_PROPERTY_STRING_LENGTH = 200;
const CONTROL_OR_WHITESPACE_RE = /[\u0000-\u0020\u007f]/;
const GA4_ID_RE = /^G-[A-Za-z0-9]{4,32}$/;
const PII_KEY_RE =
  /email|password|token|secret|cpf|cnpj|tax_?id|phone|credit_?card|card_?number|authorization|cookie/i;
const THANKS_TOKEN_RE = /(\/checkout\/public\/thanks\/)[^/]+/i;
const EMAIL_VALUE_RE = /^[^\s@]+@[^\s@]+\.[^\s@]+$/;

const POSTHOG_HOST_MAP: Record<string, string> = {
  'us-assets.i.posthog.com': 'https://us.i.posthog.com',
  'eu-assets.i.posthog.com': 'https://eu.i.posthog.com',
};

export interface ConsentPreferences {
  essential: true;
  analytics: boolean;
  errorReporting: boolean;
  policyVersion: string;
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

interface PendingPageView {
  path: string;
  title?: string;
}

interface PendingIdentity {
  userId: string;
  traits: Record<string, AnalyticsPropertyValue>;
}

interface PosthogClient {
  init?(
    apiKey: string,
    config: {
      api_host: string;
      capture_pageview: boolean;
      disable_session_recording: boolean;
    },
  ): void;
  capture?(event: string, properties?: Record<string, unknown>): void;
  identify?(distinctId: string, properties?: Record<string, AnalyticsPropertyValue>): void;
  reset?(): void;
  opt_in_capturing?(): void;
  opt_out_capturing?(): void;
}

interface UmamiClient {
  track?(event: string, data?: Record<string, AnalyticsPropertyValue>): void;
}

type PlausibleFn = (
  event: string,
  options?: { props?: Record<string, AnalyticsPropertyValue> },
) => void;

type GtagFn = (...args: unknown[]) => void;

interface AnalyticsWindow extends Window {
  dataLayer?: unknown[];
  gtag?: GtagFn;
  posthog?: PosthogClient;
  plausible?: PlausibleFn;
  umami?: UmamiClient;
}

const emittedSentryDsns = new Set<string>();
const adapters = new Set<AnalyticsAdapter>();
const initializedAdapters = new Set<AnalyticsAdapter>();
const eventQueue: QueuedAnalyticsEvent[] = [];

let analyticsConsentGranted = false;
let analyticsReady = false;
let activeProvider: AnalyticsProvider = 'none';
let activeCustomTelemetry: TelemetryPublicDto | null = null;
let ga4Initialized = false;
let posthogInitialized = false;
let lastPagePath: string | null = null;
let pendingPageView: PendingPageView | null = null;
let pendingIdentity: PendingIdentity | null = null;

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

export function registerAnalyticsAdapter(adapter: AnalyticsAdapter): () => void {
  adapters.add(adapter);
  if (
    analyticsConsentGranted &&
    activeProvider === 'custom' &&
    activeCustomTelemetry !== null &&
    !initializedAdapters.has(adapter)
  ) {
    try {
      adapter.init?.(activeCustomTelemetry);
      initializedAdapters.add(adapter);
    } catch {
      /* Isolate custom adapter errors. */
    }
  }
  return () => {
    adapters.delete(adapter);
    initializedAdapters.delete(adapter);
  };
}

export function sanitizeAnalyticsProperties(
  properties?: AnalyticsProperties,
): Record<string, AnalyticsPropertyValue> {
  if (!properties || typeof properties !== 'object') {
    return {};
  }
  const clean: Record<string, AnalyticsPropertyValue> = {};
  for (const [key, value] of Object.entries(properties)) {
    if (PII_KEY_RE.test(key)) {
      continue;
    }
    if (value === null || value === undefined) {
      continue;
    }
    if (typeof value === 'boolean') {
      clean[key] = value;
      continue;
    }
    if (typeof value === 'number') {
      if (Number.isFinite(value)) {
        clean[key] = value;
      }
      continue;
    }
    if (typeof value === 'string') {
      clean[key] =
        value.length > MAX_PROPERTY_STRING_LENGTH
          ? value.slice(0, MAX_PROPERTY_STRING_LENGTH)
          : value;
    }
  }
  return clean;
}

export function redactAnalyticsPath(rawPath: string): string {
  const trimmed = rawPath.trim();
  if (trimmed === '') {
    return '/';
  }
  let path = trimmed;
  try {
    if (/^https?:\/\//i.test(trimmed)) {
      path = new URL(trimmed).pathname;
    }
  } catch {
    path = trimmed;
  }
  const withoutQueryOrHash = path.split(/[?#]/, 1)[0] ?? '/';
  const normalized = withoutQueryOrHash.startsWith('/')
    ? withoutQueryOrHash
    : `/${withoutQueryOrHash}`;
  return normalized.replace(THANKS_TOKEN_RE, '$1[redacted]');
}

function getAnalyticsWindow(): AnalyticsWindow | null {
  if (typeof window === 'undefined') {
    return null;
  }
  return window as AnalyticsWindow;
}

function dispatchEvent(
  eventName: string,
  properties: Record<string, AnalyticsPropertyValue>,
): void {
  const win = getAnalyticsWindow();
  const hasProps = Object.keys(properties).length > 0;

  if (win) {
    if (activeProvider === 'ga4' && typeof win.gtag === 'function') {
      try {
        win.gtag('event', eventName, properties);
      } catch {
        /* Isolate provider errors. */
      }
    } else if (activeProvider === 'posthog' && typeof win.posthog?.capture === 'function') {
      try {
        win.posthog.capture(eventName, properties);
      } catch {
        /* Isolate provider errors. */
      }
    } else if (activeProvider === 'plausible' && typeof win.plausible === 'function') {
      try {
        win.plausible(eventName, hasProps ? { props: properties } : undefined);
      } catch {
        /* Isolate provider errors. */
      }
    } else if (activeProvider === 'umami' && typeof win.umami?.track === 'function') {
      try {
        win.umami.track(eventName, hasProps ? properties : undefined);
      } catch {
        /* Isolate provider errors. */
      }
    }
  }

  for (const adapter of adapters) {
    try {
      adapter.track(eventName, properties);
    } catch {
      /* Isolate custom adapter errors. */
    }
  }
}

function dispatchPageView(redactedPath: string, title?: string): void {
  const win = getAnalyticsWindow();
  if (!win) {
    return;
  }

  if (activeProvider === 'ga4' && typeof win.gtag === 'function') {
    try {
      const payload: Record<string, AnalyticsPropertyValue> = { page_path: redactedPath };
      if (title) {
        payload.page_title = title;
      }
      win.gtag('event', 'page_view', payload);
    } catch {
      /* Isolate provider errors. */
    }
  } else if (activeProvider === 'posthog' && typeof win.posthog?.capture === 'function') {
    try {
      const payload: Record<string, unknown> = {
        $current_url: `${win.location.origin}${redactedPath}`,
      };
      if (title) {
        payload.title = title;
      }
      win.posthog.capture('$pageview', payload);
    } catch {
      /* Isolate provider errors. */
    }
  }

  for (const adapter of adapters) {
    try {
      adapter.pageView?.(redactedPath, title);
    } catch {
      /* Isolate custom adapter errors. */
    }
  }
}

function dispatchIdentify(
  userId: string,
  traits: Record<string, AnalyticsPropertyValue>,
): void {
  const win = getAnalyticsWindow();
  const hasTraits = Object.keys(traits).length > 0;

  if (win) {
    if (activeProvider === 'ga4' && typeof win.gtag === 'function') {
      try {
        win.gtag('set', { user_id: userId });
      } catch {
        /* Isolate provider errors. */
      }
    } else if (activeProvider === 'posthog' && typeof win.posthog?.identify === 'function') {
      try {
        win.posthog.identify(userId, hasTraits ? traits : undefined);
      } catch {
        /* Isolate provider errors. */
      }
    }
  }

  for (const adapter of adapters) {
    try {
      adapter.identify?.(userId, hasTraits ? traits : undefined);
    } catch {
      /* Isolate custom adapter errors. */
    }
  }
}

function flushAnalyticsQueue(fireInitialPageView: boolean): void {
  if (!analyticsConsentGranted) {
    return;
  }
  analyticsReady = true;

  if (pendingIdentity !== null) {
    const identity = pendingIdentity;
    pendingIdentity = null;
    dispatchIdentify(identity.userId, identity.traits);
  }

  while (eventQueue.length > 0) {
    const item = eventQueue.shift();
    if (item) {
      dispatchEvent(item.event, item.properties);
    }
  }

  if (fireInitialPageView) {
    if (pendingPageView !== null) {
      const pv = pendingPageView;
      pendingPageView = null;
      dispatchPageView(pv.path, pv.title);
    } else {
      trackPageView();
    }
  } else {
    pendingPageView = null;
  }
}

function revokeAnalytics(): void {
  analyticsConsentGranted = false;
  analyticsReady = false;
  activeProvider = 'none';
  activeCustomTelemetry = null;
  initializedAdapters.clear();
  eventQueue.length = 0;
  pendingPageView = null;
  pendingIdentity = null;
  lastPagePath = null;

  const win = getAnalyticsWindow();
  if (win) {
    if (ga4Initialized && typeof win.gtag === 'function') {
      try {
        win.gtag('consent', 'update', { analytics_storage: 'denied' });
      } catch {
        /* Isolate provider errors. */
      }
    }
    if (typeof win.posthog?.opt_out_capturing === 'function') {
      try {
        win.posthog.opt_out_capturing();
      } catch {
        /* Isolate provider errors. */
      }
    }
  }

  for (const adapter of adapters) {
    try {
      adapter.optOut?.();
    } catch {
      /* Isolate custom adapter errors. */
    }
  }
}

export function trackEvent(event: string, properties?: AnalyticsProperties): void {
  if (!analyticsConsentGranted) {
    return;
  }
  const eventName = event.trim();
  if (eventName === '') {
    return;
  }
  const sanitized = sanitizeAnalyticsProperties(properties);
  if (!analyticsReady) {
    if (eventQueue.length >= MAX_ANALYTICS_QUEUE) {
      eventQueue.shift();
    }
    eventQueue.push({ event: eventName, properties: sanitized });
    return;
  }
  dispatchEvent(eventName, sanitized);
}

export function trackPageView(path?: string, title?: string): void {
  const win = getAnalyticsWindow();
  if (!win || !analyticsConsentGranted) {
    return;
  }
  const rawPath =
    path ?? `${win.location.pathname}${win.location.search}${win.location.hash}`;
  const redactedPath = redactAnalyticsPath(rawPath);
  if (redactedPath === lastPagePath) {
    return;
  }
  lastPagePath = redactedPath;

  const pageTitle =
    title ?? (typeof document !== 'undefined' && document.title !== '' ? document.title : undefined);

  if (!analyticsReady) {
    pendingPageView = { path: redactedPath, title: pageTitle };
    return;
  }
  dispatchPageView(redactedPath, pageTitle);
}

export function identifyAnalyticsUser(
  userId: string | null | undefined,
  traits?: AnalyticsProperties,
): void {
  if (!analyticsConsentGranted || typeof userId !== 'string') {
    return;
  }
  const normalized = userId.trim();
  if (normalized === '' || EMAIL_VALUE_RE.test(normalized)) {
    return;
  }
  const sanitized = sanitizeAnalyticsProperties(traits);
  if (!analyticsReady) {
    pendingIdentity = { userId: normalized, traits: sanitized };
    return;
  }
  dispatchIdentify(normalized, sanitized);
}

export function resetAnalyticsUser(): void {
  pendingIdentity = null;
  const win = getAnalyticsWindow();
  if (win) {
    if (ga4Initialized && typeof win.gtag === 'function') {
      try {
        win.gtag('set', { user_id: null });
      } catch {
        /* Isolate provider errors. */
      }
    }
    if (posthogInitialized && typeof win.posthog?.reset === 'function') {
      try {
        win.posthog.reset();
      } catch {
        /* Isolate provider errors. */
      }
    }
  }
  for (const adapter of adapters) {
    try {
      adapter.reset?.();
    } catch {
      /* Isolate custom adapter errors. */
    }
  }
}

function resolvePosthogApiHost(scriptUrl: string, explicitApiHost?: string | null): string {
  if (isSafeHttpsUrl(explicitApiHost)) {
    const parsed = new URL(explicitApiHost);
    const mapped = POSTHOG_HOST_MAP[parsed.hostname];
    if (mapped) {
      return mapped;
    }
    const cleanPath = parsed.pathname.replace(/\/+$/, '');
    return cleanPath === '' ? parsed.origin : `${parsed.origin}${cleanPath}`;
  }
  try {
    const parsed = new URL(scriptUrl);
    return POSTHOG_HOST_MAP[parsed.hostname] ?? parsed.origin;
  } catch {
    return 'https://us.i.posthog.com';
  }
}

function findAnalyticsScript(): HTMLScriptElement | null {
  if (typeof document === 'undefined') {
    return null;
  }
  return document.querySelector<HTMLScriptElement>('script[data-lrk-telemetry="analytics"]');
}

function appendAnalyticsScript(
  src: string,
  provider: AnalyticsProvider,
  configure?: (script: HTMLScriptElement) => void,
  onLoad?: () => void,
): void {
  const script = document.createElement('script');
  script.defer = true;
  script.async = true;
  script.src = src;
  script.dataset.lrkTelemetry = 'analytics';
  script.dataset.lrkProvider = provider;
  configure?.(script);
  if (onLoad) {
    script.addEventListener('load', onLoad, { once: true });
  }
  document.head.appendChild(script);
}

function initGa4(telemetry: TelemetryPublicDto, siteId: string): void {
  const win = getAnalyticsWindow();
  if (!win || !GA4_ID_RE.test(siteId)) {
    return;
  }
  analyticsConsentGranted = true;
  activeProvider = 'ga4';

  const dataLayer = (win.dataLayer = win.dataLayer || []);
  if (typeof win.gtag !== 'function') {
    win.gtag = function gtag(): void {
      // GA4 gtag.js expects the raw arguments object inside dataLayer.
      dataLayer.push(arguments);
    };
  }

  if (!ga4Initialized) {
    win.gtag('js', new Date());
    win.gtag('config', siteId, { send_page_view: false });
    ga4Initialized = true;
  }

  if (!findAnalyticsScript()) {
    const src = isSafeHttpsUrl(telemetry.analyticsScriptUrl)
      ? telemetry.analyticsScriptUrl
      : `https://www.googletagmanager.com/gtag/js?id=${encodeURIComponent(siteId)}`;
    appendAnalyticsScript(src, 'ga4');
  }

  win.gtag('consent', 'update', { analytics_storage: 'granted' });
  if (!analyticsReady) {
    flushAnalyticsQueue(true);
  }
}

function initPosthog(telemetry: TelemetryPublicDto, siteId: string): void {
  const win = getAnalyticsWindow();
  if (!win || !isSafeHttpsUrl(telemetry.analyticsScriptUrl)) {
    return;
  }
  analyticsConsentGranted = true;
  activeProvider = 'posthog';
  const apiHost = resolvePosthogApiHost(
    telemetry.analyticsScriptUrl,
    telemetry.analyticsApiHost,
  );

  const finalize = (): void => {
    if (!analyticsConsentGranted) {
      return;
    }
    if (siteId !== '' && !posthogInitialized && typeof win.posthog?.init === 'function') {
      try {
        win.posthog.init(siteId, {
          api_host: apiHost,
          capture_pageview: false,
          disable_session_recording: true,
        });
        posthogInitialized = true;
      } catch {
        /* Isolate provider init errors. */
      }
    }
    if (typeof win.posthog?.opt_in_capturing === 'function') {
      try {
        win.posthog.opt_in_capturing();
      } catch {
        /* Isolate provider errors. */
      }
    }
    if (!analyticsReady) {
      flushAnalyticsQueue(true);
    }
  };

  if (!findAnalyticsScript()) {
    appendAnalyticsScript(
      telemetry.analyticsScriptUrl,
      'posthog',
      (script) => {
        if (siteId !== '') {
          script.dataset.projectKey = siteId;
        }
      },
      finalize,
    );
  } else if (posthogInitialized || typeof win.posthog?.init === 'function') {
    finalize();
  }
}

function initPlausible(telemetry: TelemetryPublicDto, siteId: string): void {
  const win = getAnalyticsWindow();
  if (!win || siteId === '' || !isSafeHttpsUrl(telemetry.analyticsScriptUrl)) {
    return;
  }
  analyticsConsentGranted = true;
  activeProvider = 'plausible';

  const finalize = (): void => {
    if (!analyticsConsentGranted || analyticsReady) {
      return;
    }
    flushAnalyticsQueue(false);
  };

  if (!findAnalyticsScript()) {
    appendAnalyticsScript(
      telemetry.analyticsScriptUrl,
      'plausible',
      (script) => {
        script.dataset.domain = siteId;
      },
      finalize,
    );
  } else if (typeof win.plausible === 'function') {
    finalize();
  }
}

function initUmami(telemetry: TelemetryPublicDto, siteId: string): void {
  const win = getAnalyticsWindow();
  if (!win || siteId === '' || !isSafeHttpsUrl(telemetry.analyticsScriptUrl)) {
    return;
  }
  analyticsConsentGranted = true;
  activeProvider = 'umami';

  const finalize = (): void => {
    if (!analyticsConsentGranted || analyticsReady) {
      return;
    }
    flushAnalyticsQueue(false);
  };

  if (!findAnalyticsScript()) {
    appendAnalyticsScript(
      telemetry.analyticsScriptUrl,
      'umami',
      (script) => {
        script.dataset.websiteId = siteId;
      },
      finalize,
    );
  } else if (typeof win.umami?.track === 'function') {
    finalize();
  }
}

function initCustom(telemetry: TelemetryPublicDto, siteId: string): void {
  analyticsConsentGranted = true;
  activeProvider = 'custom';
  activeCustomTelemetry = telemetry;

  if (isSafeHttpsUrl(telemetry.analyticsScriptUrl) && !findAnalyticsScript()) {
    appendAnalyticsScript(telemetry.analyticsScriptUrl, 'custom', (script) => {
      if (siteId !== '') {
        script.dataset.projectKey = siteId;
      }
    });
  }

  for (const adapter of adapters) {
    if (initializedAdapters.has(adapter)) {
      continue;
    }
    try {
      adapter.init?.(telemetry);
      initializedAdapters.add(adapter);
    } catch {
      /* Isolate custom adapter errors. */
    }
  }

  if (!analyticsReady) {
    flushAnalyticsQueue(true);
  }
}

export function applyTelemetry(
  telemetry: TelemetryPublicDto | null | undefined,
  prefs: ConsentPreferences | null,
): void {
  if (!prefs) {
    return;
  }

  if (prefs.analytics === false) {
    revokeAnalytics();
  }

  if (typeof document === 'undefined' || !telemetry || telemetry.enabled !== true) {
    return;
  }

  if (prefs.analytics === true && telemetry.analyticsProvider !== 'none') {
    const siteId = telemetry.analyticsSiteId?.trim() ?? '';
    switch (telemetry.analyticsProvider) {
      case 'ga4':
        initGa4(telemetry, siteId);
        break;
      case 'posthog':
        initPosthog(telemetry, siteId);
        break;
      case 'plausible':
        initPlausible(telemetry, siteId);
        break;
      case 'umami':
        initUmami(telemetry, siteId);
        break;
      case 'custom':
        initCustom(telemetry, siteId);
        break;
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
