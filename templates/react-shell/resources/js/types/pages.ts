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

export interface DashboardPageProps {
  /** Optional announcements shown above the dashboard content, newest first. */
  announcements?: DashboardAnnouncementDto[];
  /** Whether billing is enabled for this application. */
  canAccessBilling?: boolean;
  /** Whether organization management is enabled for this application. */
  canAccessOrganizationSettings?: boolean;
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
