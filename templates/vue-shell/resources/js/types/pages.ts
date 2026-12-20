/**
 * Inertia page prop contracts for the Vue shell.
 *
 * Core DTOs are generated from `kit-core` by `kit-cli export-types` and imported
 * from `./generated`. The interfaces below describe the page-specific props for
 * every shell page; shared props (`ShellProps`) are delivered by the Inertia
 * middleware and typed through `vite-env.d.ts`.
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
  /** HTTP status code of the rendered error. */
  status: number;
  /** Human-readable message for the visitor. */
  message: string;
}

/* -------------------------------------------------------------------------- */
/* Authentication                                                             */
/* -------------------------------------------------------------------------- */

export interface SocialProviderDto {
  /** Stable provider slug, such as `github` or `google`. */
  id: string;
  /** Human-readable provider name. */
  name: string;
  /** Authorization URL that starts the OAuth round trip (GET-safe). */
  redirectUrl: string;
}

export interface LoginPageProps {
  /** Third-party sign-in providers enabled for this application. */
  socialProviders: SocialProviderDto[];
  /** Whether passkey (WebAuthn) sign-in is enabled. */
  passkeyEnabled: boolean;
  /** Whether e-mail magic-link sign-in is enabled. */
  magicLinkEnabled: boolean;
  /** Whether the password reset flow is available. */
  canResetPassword: boolean;
  /** Whether the registration page is available. */
  canRegister: boolean;
  /** One-request status message, such as after a password reset. */
  status?: string | null;
}

export interface RegisterPageProps {
  /** Third-party sign-up providers enabled for this application. */
  socialProviders: SocialProviderDto[];
  /** Whether passkey registration is offered after signup. */
  passkeyEnabled: boolean;
  /** Account mode the application was generated with. */
  accountMode: AccountMode;
  /** Whether the sign-in page is available. */
  canLogin: boolean;
  /** One-request status message. */
  status?: string | null;
}

export interface ForgotPasswordPageProps {
  /** Whether the sign-in page is available. */
  canLogin: boolean;
  /** One-request status message confirming that a link was sent. */
  status?: string | null;
}

export interface ResetPasswordPageProps {
  /** One-time reset token from the e-mailed link. */
  token: string;
  /** E-mail address the reset link was sent to. */
  email: string;
  /** Whether the sign-in page is available. */
  canLogin: boolean;
  /** One-request status message. */
  status?: string | null;
}

export interface VerifyEmailPageProps {
  /** Whether the actor's e-mail address is already verified. */
  verified: boolean;
  /** One-request status message confirming that a new link was sent. */
  status?: string | null;
}

export interface MfaChallengePageProps {
  /** Whether a recovery-code fallback is offered. */
  recoveryCodeEnabled?: boolean;
  /** E-mail address of the account awaiting its second factor. */
  email?: string | null;
  /** One-request status message. */
  status?: string | null;
}

export interface MagicLinkConfirmPageProps {
  /** One-time magic-link token carried by the signed URL. */
  token: string;
  /** E-mail address the magic link was sent to, when disclosed. */
  email?: string | null;
  /** RFC 3339 expiry timestamp of the magic link, when disclosed. */
  expiresAt?: string | null;
  /**
   * POST endpoint that consumes the token. The GET that rendered this page
   * performs no writes, so mail scanners cannot burn the one-time link.
   */
  confirmAction: string;
}

/* -------------------------------------------------------------------------- */
/* Settings                                                                   */
/* -------------------------------------------------------------------------- */

export interface ProfileSettingsPageProps {
  /** The authenticated actor being edited. */
  user: AuthUserDto;
  /** Whether the e-mail address can still be changed. */
  canChangeEmail: boolean;
  /** One-request status message. */
  status?: string | null;
}

export interface PasskeyDto {
  id: string;
  name: string;
  createdAt: string | null;
  lastUsedAt: string | null;
}

export interface SessionDto {
  id: string;
  ipAddress: string | null;
  userAgent: string | null;
  lastActiveAt: string | null;
  isCurrent: boolean;
}

export interface SecuritySettingsPageProps {
  /** Whether TOTP two-factor authentication is enabled. */
  totpEnabled: boolean;
  /** Fresh recovery codes, shown once after enabling or regenerating TOTP. */
  recoveryCodes?: string[] | null;
  /** Registered WebAuthn passkeys. */
  passkeys: PasskeyDto[];
  /** Active sessions for the actor, current session first. */
  sessions: SessionDto[];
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
  /** One-request status message. */
  status?: string | null;
}

/* -------------------------------------------------------------------------- */
/* Organizations                                                              */
/* -------------------------------------------------------------------------- */

export interface OrganizationSettingsPageProps {
  /** The organization account being managed. */
  account: ActiveAccountDto;
  /** Whether the actor may rename or update the organization. */
  canUpdate: boolean;
  /** Whether the actor may delete the organization. */
  canDelete: boolean;
  /** One-request status message. */
  status?: string | null;
}

export interface OrganizationMemberDto {
  /** Membership identifier. */
  id: string;
  /** User identifier of the member. */
  userId: string;
  name: string;
  email: string;
  role: AccountRole;
  joinedAt: string | null;
  isOwner: boolean;
}

export interface OrganizationMembersPageProps {
  account: ActiveAccountDto;
  members: OrganizationMemberDto[];
  /** Roles the actor may assign. */
  availableRoles: AccountRole[];
  canInvite: boolean;
  canUpdateRole: boolean;
  canRemoveMember: boolean;
  status?: string | null;
}

/** Lifecycle of an organization invitation. */
export type InvitationStatus = 'pending' | 'accepted' | 'revoked' | 'expired';

export interface OrganizationInvitationDto {
  id: string;
  email: string;
  role: AccountRole;
  status: InvitationStatus;
  invitedBy: string | null;
  expiresAt: string | null;
  createdAt: string | null;
}

export interface OrganizationInvitationsPageProps {
  account: ActiveAccountDto;
  invitations: OrganizationInvitationDto[];
  canInvite: boolean;
  canRevoke: boolean;
  status?: string | null;
}

/* -------------------------------------------------------------------------- */
/* Billing                                                                    */
/* -------------------------------------------------------------------------- */

/*
 * String-literal unions below mirror `crates/kit-core/src/billing.rs` verbatim
 * (`#[serde(rename_all = "snake_case")]`).
 */
export type PaymentMethodKind = 'card' | 'pix_automatico' | 'pix_manual' | 'boleto' | 'other';

export type BillingInterval =
  | 'one_time'
  | 'weekly'
  | 'monthly'
  | 'quarterly'
  | 'semiannually'
  | 'annually';

export type SubscriptionStatus =
  | 'incomplete'
  | 'awaiting_mandate'
  | 'trialing'
  | 'active'
  | 'past_due'
  | 'paused'
  | 'canceled'
  | 'expired';

export type PaymentStatus =
  | 'pending'
  | 'processing'
  | 'succeeded'
  | 'failed'
  | 'expired'
  | 'refund_pending'
  | 'refunded'
  | 'partially_refunded'
  | 'disputed';

export type PaymentKind = 'one_time' | 'subscription_cycle' | 'refund';

export type EntitlementSourceType =
  | 'subscription'
  | 'one_time_payment'
  | 'manual_grant'
  | 'free_tier';

/** Payer details collected at checkout; tax identifiers stay masked by the server. */
export interface PayerMetadataDto {
  email: string;
  name?: string | null;
  taxId?: string | null;
  taxIdType?: string | null;
  phone?: string | null;
  country?: string | null;
}

export interface BillingProviderSummaryDto {
  id: BillingProviderId;
  environment: BillingEnvironment;
  displayName: string;
  capabilities: ProviderCapabilities;
  taxIdPolicy: TaxIdPolicy;
  supportedMethods: PaymentMethodKind[];
}

export interface BillingPlanPriceDto {
  provider: BillingProviderId;
  environment: BillingEnvironment;
  interval: BillingInterval;
  amount: Money;
  trialDays?: number | null;
}

export interface BillingPlanDto {
  /** Stable plan key used when starting checkout. */
  key: string;
  name: string;
  description: string;
  /** Feature bullets rendered on the plan card. */
  features: string[];
  prices: BillingPlanPriceDto[];
  /** Whether the plan is highlighted as the recommended option. */
  highlighted?: boolean;
  /** Whether the plan is free and requires no checkout. */
  isFree?: boolean;
}

export interface BillingSubscriptionDto {
  id: string;
  provider: BillingProviderId;
  environment: BillingEnvironment;
  planKey: string | null;
  status: SubscriptionStatus;
  paymentMethodKind: PaymentMethodKind;
  amount: Money;
  interval: BillingInterval;
  trialEndsAt: string | null;
  currentPeriodStart: string | null;
  currentPeriodEnd: string | null;
  cancelAtPeriodEnd: boolean;
  canceledAt: string | null;
}

export interface BillingEntitlementDto {
  id: string;
  featureKey: string;
  sourceType: EntitlementSourceType;
  sourceId: string | null;
  grantedAt: string;
  expiresAt: string | null;
  revokedAt: string | null;
}

export interface BillingPaymentDto {
  id: string;
  provider: BillingProviderId;
  environment: BillingEnvironment;
  providerPaymentId: string;
  kind: PaymentKind;
  status: PaymentStatus;
  amount: Money;
  refundedAmount: Money;
  paidAt: string | null;
  expiresAt: string | null;
}

export interface BillingPlansPageProps {
  plans: BillingPlanDto[];
  providers: BillingProviderSummaryDto[];
  /** Current subscription for the active account, when one exists. */
  subscription?: BillingSubscriptionDto | null;
  status?: string | null;
}

export interface BillingSubscriptionPageProps {
  /** Current subscription for the active account, when one exists. */
  subscription?: BillingSubscriptionDto | null;
  /** Active and historical entitlement grants for the active account. */
  entitlements: BillingEntitlementDto[];
  /** Capabilities of the provider backing the current subscription. */
  providerCapabilities?: ProviderCapabilities | null;
  status?: string | null;
}

export interface BillingPaymentsPageProps {
  payments: BillingPaymentDto[];
  pagination?: PaginationMetaDto | null;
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
