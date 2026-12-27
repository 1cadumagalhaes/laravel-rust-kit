/**
 * Core Inertia page prop contracts for the React shell.
 *
 * Core DTOs are generated from `kit-core` by `kit-cli export-types` and
 * re-exported from `./generated`. Module-specific DTOs live in `./auth`,
 * `./tenancy`, and `./billing` so lean generated applications that omit a
 * module never import missing generated files.
 */
import type {
  AccountMode,
  AccountRole,
  ActiveAccountDto,
  AuthUserDto,
  BillingEnvironment,
  BillingProviderId,
  FlashLevel,
  FlashMessageDto,
  LocaleDto,
  Money,
  NavItemDto,
  ProviderCapabilities,
  ShellProps,
  TaxIdPolicy,
} from './generated';

export type {
  AccountKind,
  AccountMode,
  AccountRole,
  ActiveAccountDto,
  AuthUserDto,
  BillingEnvironment,
  BillingProviderId,
  FlashLevel,
  FlashMessageDto,
  LocaleDto,
  Money,
  NavItemDto,
  ProviderCapabilities,
  ShellProps,
  TaxIdPolicy,
} from './generated';

/* -------------------------------------------------------------------------- */
/* Shell helpers                                                              */
/* -------------------------------------------------------------------------- */

/** Theme preference accepted by `useTheme` and the appearance settings page. */
export type ThemePreference = 'light' | 'dark' | 'system';

/** Curated color-theme preset identifier applied via `data-theme` on `<html>`. */
export type ThemePreset = 'default' | 'zinc' | 'emerald' | 'amber' | 'rose';

/** Theme Studio style pack applied through the eight `data-*` axes. */
export type ThemeStyle = 'default' | 'precision' | 'editorial' | 'forest' | 'brutal' | 'soft';

/** Corner radius axis applied via `data-radius` on `<html>`. */
export type ThemeRadius = 'sharp' | 'compact' | 'default' | 'soft' | 'pill';

/** Elevation axis applied via `data-shadow` on `<html>`. */
export type ThemeShadow = 'flat' | 'subtle' | 'elevated' | 'brutal';

/** Border weight and contrast axis applied via `data-border` on `<html>`. */
export type ThemeBorder = 'subtle' | 'crisp' | 'strong';

/** Typeface axis applied via `data-font` on `<html>`. */
export type ThemeFont = 'instrument' | 'editorial' | 'system' | 'mono';

/** Spacing axis applied via `data-density` on `<html>`. */
export type ThemeDensity = 'compact' | 'comfortable' | 'spacious';

/** Sidebar treatment axis applied via `data-sidebar` on `<html>`. */
export type ThemeSidebar = 'tinted' | 'canvas' | 'inverted';

/** Lucide icon stroke-weight axis applied via `data-icon-stroke` on `<html>`. */
export type ThemeIconStroke = 'thin' | 'regular' | 'bold';

/** Pagination metadata shared by list pages. */
export interface PaginationMetaDto {
  currentPage: number;
  lastPage: number;
  perPage: number;
  total: number;
  previousPageUrl: string | null;
  nextPageUrl: string | null;
}

/* -------------------------------------------------------------------------- */
/* Public and authenticated landing pages                                     */
/* -------------------------------------------------------------------------- */

export interface WelcomePageProps {
  /** Whether the sign-in entry point is available. */
  canLogin: boolean;
  /** Whether self-service registration is enabled. */
  canRegister: boolean;
}

export interface DashboardAnnouncementDto {
  id: string;
  title: string;
  body: string;
  level: FlashLevel;
  publishedAt: string | null;
  actionHref: string | null;
  actionLabel: string | null;
}

/**
 * Payload pushed by the live notification channel when a new notification is
 * delivered to the signed-in actor.
 */
export interface LiveNotificationToastDto {
  id: string;
  title: string;
  body: string;
  category?: string | null;
  actionUrl?: string | null;
  createdAt?: string | null;
}

/** One point of the dashboard revenue/events chart. */
export interface DashboardRevenuePointDto {
  label: string;
  revenueMinor: number;
  events: number;
}

/** Revenue split per billing provider for the dashboard. */
export interface DashboardProviderBreakdownDto {
  provider: string;
  revenueMinor: number;
  sharePct: number;
  paymentsCount: number;
}

/** Recently updated project surfaced on the dashboard. */
export interface DashboardRecentProjectDto {
  id: string;
  name: string;
  status: string;
  updatedAt: string;
}

/** Aggregated feature-flag and experiment insights shown on the dashboard. */
export interface DashboardFeatureFlagStatsDto {
  cohortRetentionPct: number;
  conversionRatePct: number;
  activeExperiments: number;
}

/** Aggregated dashboard snapshot returned by the server for the active account. */
export interface DashboardMetricsDto {
  range: string;
  activeProjects: number;
  totalProjects: number;
  membersCount: number;
  storageObjectsCount: number;
  storageBytes: number;
  unreadNotifications: number;
  apiKeysCount: number;
  mrrMinor: number;
  currency: string;
  revenueSeries: DashboardRevenuePointDto[];
  providerBreakdown: DashboardProviderBreakdownDto[];
  recentProjects: DashboardRecentProjectDto[];
  featureFlagStats: DashboardFeatureFlagStatsDto;
}

export interface DashboardPageProps {
  /** Optional announcements shown above the dashboard content, newest first. */
  announcements?: DashboardAnnouncementDto[];
  /** Whether billing is enabled for this application. */
  canAccessBilling?: boolean;
  /** Whether organization management is enabled for this application. */
  canAccessOrganizationSettings?: boolean;
  /** Aggregated dashboard metrics, when the server supplies them. */
  metrics?: DashboardMetricsDto | null;
}

export interface AnalyticsPageProps {
  /** Active filter selection for the analytics report. */
  filters: { range: string; provider: string; granularity: string };
  /** Headline revenue and engagement indicators. */
  kpis: {
    mrrMinor: number;
    arpuMinor: number;
    churnRatePct: number;
    conversionRatePct: number;
    activeUsers: number;
    netRevenueMinor: number;
    currency: string;
  };
  /** Revenue, active-user, and conversion trend points. */
  timeseries: { label: string; revenueMinor: number; activeUsers: number; conversions: number }[];
  /** Checkout funnel steps with absolute and relative conversion. */
  funnel: { step: string; count: number; ratePct: number }[];
  /** Revenue split per billing provider. */
  byProvider: {
    provider: string;
    revenueMinor: number;
    paymentsCount: number;
    refundRatePct: number;
    sharePct: number;
  }[];
  /** Weekly retention cohorts. */
  cohorts: { cohort: string; size: number; w1: number; w2: number; w3: number; w4: number }[];
  /** Experiment exposure and conversion results. */
  experiments: {
    experimentKey: string;
    name: string;
    status: string;
    totalExposures: number;
    variants: {
      key: string;
      label: string;
      exposures: number;
      conversions: number;
      conversionRatePct: number;
    }[];
  }[];
}

export interface OnboardingPageProps {
  /** The actor completing the wizard. */
  user: AuthUserDto;
  /** Locale tags the application can serve, such as `en` or `pt-BR`. */
  availableLocales: string[];
  /** IANA timezone identifiers the actor may pick. */
  availableTimezones: string[];
  /** Whether the actor already belongs to an organization. */
  hasOrganization: boolean;
  /** Projects already created in the active workspace. */
  projectsCount: number;
  /** Whether the actor may create an organization. */
  canCreateOrganization: boolean;
  /** Whether the actor may invite members. */
  canInviteMembers: boolean;
  /** Whether the actor may create projects. */
  canCreateProjects: boolean;
}

export interface ErrorPageProps {
  /** Nested error payload emitted by the Inertia error handler. */
  error?: {
    status: number;
    message: string;
  };
  /** HTTP status code of the rendered error (top-level fallback). */
  status?: number;
  /** Human-readable message for the visitor (top-level fallback). */
  message?: string;
}

/* -------------------------------------------------------------------------- */
/* Public pages & consent-gated telemetry (v1.3)                              */
/* -------------------------------------------------------------------------- */

export interface LegalMeta {
  appName: string;
  appUrl: string;
  companyName: string;
  contactEmail: string;
  updatedAt: string;
}

export interface LegalSectionDto {
  id: string;
  heading: string;
  body: string;
}

export interface LegalDocumentProps {
  title: string;
  subtitle: string;
  updatedAt: string;
  locale: string;
  meta: LegalMeta;
  sections: LegalSectionDto[];
}

export interface ContactLimitsDto {
  nameMax: number;
  emailMax: number;
  subjectMax: number;
  messageMin: number;
  messageMax: number;
}

export interface ContactPageProps {
  appName: string;
  contactEmail: string;
  supportNotice: string;
  honeypotField: string;
  limits: ContactLimitsDto;
}

export type ComponentHealth = 'operational' | 'degraded';

export interface StatusComponentDto {
  key: string;
  label: string;
  status: ComponentHealth;
  summary: string;
}

export interface StatusPageProps {
  appName: string;
  overall: ComponentHealth;
  checkedAt: string;
  components: StatusComponentDto[];
}

export type AnalyticsProvider = 'none' | 'ga4' | 'plausible' | 'posthog' | 'umami' | 'custom';

export interface TelemetryPublicDto {
  enabled: boolean;
  configured?: boolean;
  consentPolicyVersion: string;
  sentryDsn: string | null;
  sentryEnvironment: string | null;
  sentryTracesSampleRate: number;
  analyticsProvider: AnalyticsProvider;
  analyticsScriptUrl: string | null;
  analyticsSiteId: string | null;
  analyticsApiHost?: string | null;
}

/* -------------------------------------------------------------------------- */
/* Core settings pages                                                        */
/* -------------------------------------------------------------------------- */

export interface ProfileSettingsPageProps {
  /** The authenticated actor being edited. */
  user: AuthUserDto;
  /** Whether the e-mail address can still be changed. */
  canChangeEmail: boolean;
  /** One-request status message. */
  status?: string | null;
}

export interface AppearanceSettingsPageProps {
  /** Locale tags the application can serve, such as `en` or `pt-BR`. */
  availableLocales: string[];
  /** IANA timezone identifiers the actor may pick. */
  availableTimezones: string[];
  /** Theme stored for the actor, when persisted server-side. */
  currentTheme?: ThemePreference | null;
  /** Color theme preset stored for the actor, when persisted server-side. */
  currentThemePreset?: ThemePreset | null;
  /** Theme Studio style pack stored for the actor, when persisted server-side. */
  currentThemeStyle?: ThemeStyle | null;
  /** Corner radius axis stored for the actor, when persisted server-side. */
  currentThemeRadius?: ThemeRadius | null;
  /** Elevation axis stored for the actor, when persisted server-side. */
  currentThemeShadow?: ThemeShadow | null;
  /** Border axis stored for the actor, when persisted server-side. */
  currentThemeBorder?: ThemeBorder | null;
  /** Typeface axis stored for the actor, when persisted server-side. */
  currentThemeFont?: ThemeFont | null;
  /** Density axis stored for the actor, when persisted server-side. */
  currentThemeDensity?: ThemeDensity | null;
  /** Sidebar axis stored for the actor, when persisted server-side. */
  currentThemeSidebar?: ThemeSidebar | null;
  /** Icon stroke axis stored for the actor, when persisted server-side. */
  currentThemeIconStroke?: ThemeIconStroke | null;
  /** One-request status message. */
  status?: string | null;
}

/*
 * Compile-time exhaustiveness aid: every re-exported core DTO stays referenced
 * by this module's public surface.
 */
export type ShellCoreDto =
  | AccountMode
  | AccountRole
  | ActiveAccountDto
  | AuthUserDto
  | BillingEnvironment
  | BillingProviderId
  | FlashLevel
  | FlashMessageDto
  | LocaleDto
  | Money
  | NavItemDto
  | ProviderCapabilities
  | ShellProps
  | TaxIdPolicy;
