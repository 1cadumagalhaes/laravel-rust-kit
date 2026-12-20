import type { LocaleDto, Money } from '@/types/generated';

/*
 * Tiny message catalog and Intl helpers. The Rust server owns locale
 * resolution (`LocaleDto`); the frontend only formats and looks up strings, and
 * extra locales can be registered at boot with `registerMessages`.
 */

export const DEFAULT_LOCALE = 'en';

/** Languages written right-to-left, matched by primary subtag. */
const RTL_LANGUAGES: ReadonlySet<string> = new Set(['ar', 'he', 'fa', 'ur']);

/**
 * Default English catalog. Keys are grouped by `shell/nav/common/auth/...`
 * and placeholders use `{name}` syntax.
 */
export const defaultMessages: Readonly<Record<string, string>> = {
  // Shell chrome
  'app.skipToContent': 'Skip to content',
  'app.primaryNavigation': 'Primary navigation',
  'app.settingsNavigation': 'Settings navigation',
  'app.toggleNavigation': 'Open navigation menu',
  'app.closeNavigation': 'Close navigation menu',
  'app.dismiss': 'Dismiss',
  'app.close': 'Close',
  'app.loading': 'Loading…',

  // Navigation
  'nav.dashboard': 'Dashboard',
  'nav.settings': 'Settings',
  'nav.profile': 'Profile',
  'nav.security': 'Security',
  'nav.appearance': 'Appearance',
  'nav.organization': 'Organization',
  'nav.members': 'Members',
  'nav.invitations': 'Invitations',
  'nav.billing': 'Billing',
  'nav.plans': 'Plans',
  'nav.subscription': 'Subscription',
  'nav.payments': 'Payments',
  'nav.signOut': 'Sign out',

  // Common labels
  'common.language': 'Language',
  'common.theme': 'Theme',
  'common.theme.light': 'Light',
  'common.theme.dark': 'Dark',
  'common.theme.system': 'System',
  'common.theme.toggle': 'Toggle theme',
  'common.theme.current': 'Theme: {theme}',
  'common.save': 'Save',
  'common.cancel': 'Cancel',
  'common.confirm': 'Confirm',
  'common.delete': 'Delete',
  'common.edit': 'Edit',
  'common.search': 'Search',
  'common.empty': 'Nothing here yet.',
  'common.previous': 'Previous',
  'common.next': 'Next',
  'common.pageOf': 'Page {current} of {last}',

  // Accounts and the user menu
  'account.switcherLabel': 'Switch account',
  'account.current': 'Current account',
  'account.switchTo': 'Switch to {name}',
  'account.personal': 'Personal',
  'account.organization': 'Organization',
  'user.menuLabel': 'Account menu',
  'user.signedInAs': 'Signed in as {name}',
  'user.settings': 'Settings',
  'user.profile': 'Profile',
  'user.security': 'Security',
  'user.appearance': 'Appearance',
  'user.signOut': 'Sign out',
  'user.emailUnverified': 'E-mail not verified',

  // Flash messages
  'flash.info': 'Information',
  'flash.success': 'Success',
  'flash.warning': 'Warning',
  'flash.error': 'Error',

  // Welcome and error pages
  'welcome.title': 'Welcome',
  'welcome.description': '{app} is ready to use.',
  'welcome.getStarted': 'Get started',
  'error.title': 'Something went wrong',
  'error.status': 'Error {status}',
  'error.notFound': 'The page you are looking for could not be found.',
  'error.forbidden': 'You do not have permission to view this page.',
  'error.goHome': 'Go back home',

  // Authentication
  'auth.signIn': 'Sign in',
  'auth.signInTitle': 'Sign in to your account',
  'auth.signInDescription': 'Enter your e-mail and password below to sign in.',
  'auth.email': 'E-mail address',
  'auth.password': 'Password',
  'auth.confirmPassword': 'Confirm password',
  'auth.rememberMe': 'Remember me',
  'auth.forgotPassword': 'Forgot your password?',
  'auth.noAccount': 'Do not have an account?',
  'auth.register': 'Create an account',
  'auth.registerTitle': 'Create your account',
  'auth.registerDescription': 'Enter your details below to create your account.',
  'auth.haveAccount': 'Already have an account?',
  'auth.name': 'Name',
  'auth.forgotPasswordTitle': 'Forgot your password?',
  'auth.forgotPasswordDescription':
    'Enter your e-mail address and we will send you a password reset link.',
  'auth.emailPasswordResetLink': 'E-mail password reset link',
  'auth.resetPasswordTitle': 'Reset your password',
  'auth.resetPasswordDescription': 'Enter your new password below.',
  'auth.newPassword': 'New password',
  'auth.resetPassword': 'Reset password',
  'auth.verifyEmailTitle': 'Verify your e-mail address',
  'auth.verifyEmailDescription':
    'Before continuing, please verify your e-mail address by clicking the link we just sent you.',
  'auth.resendVerification': 'Resend verification e-mail',
  'auth.verificationSent': 'A new verification link has been sent to your e-mail address.',
  'auth.logout': 'Log out',
  'auth.orContinueWith': 'Or continue with',
  'auth.continueWith': 'Continue with {provider}',
  'auth.signInWithPasskey': 'Sign in with a passkey',
  'auth.emailMagicLink': 'E-mail me a sign-in link',
  'auth.magicLinkTitle': 'Confirm sign-in',
  'auth.magicLinkDescription': 'Click the button below to finish signing in as {email}.',
  'auth.magicLinkConfirmDescription': 'Click the button below to finish signing in to your account.',
  'auth.magicLinkConfirm': 'Confirm sign-in',
  'auth.magicLinkExpires': 'This link expires at {date}.',
  'auth.mfaTitle': 'Two-factor authentication',
  'auth.mfaDescription':
    'Enter the 6-digit code from your authenticator app to continue.',
  'auth.mfaCode': 'Authentication code',
  'auth.mfaRecoveryCode': 'Use a recovery code',
  'auth.mfaVerify': 'Verify',
  'auth.backToSignIn': 'Back to sign in',
  'auth.status': 'Notice',

  // Settings
  'settings.title': 'Settings',
  'settings.profile.title': 'Profile',
  'settings.profile.description': 'Update your name and e-mail address.',
  'settings.security.title': 'Security',
  'settings.security.description':
    'Manage two-factor authentication, passkeys and active sessions.',
  'settings.appearance.title': 'Appearance',
  'settings.appearance.description':
    'Choose how the application looks and the language it uses.',
  'settings.appearance.theme': 'Theme',
  'settings.appearance.language': 'Language',
  'settings.appearance.timezone': 'Timezone',

  // Organizations
  'org.settings.title': 'Organization settings',
  'org.settings.description': 'Manage the organization profile and danger zone.',
  'org.members.title': 'Members',
  'org.members.description': 'People with access to this organization.',
  'org.invitations.title': 'Invitations',
  'org.invitations.description': 'Pending invitations to join this organization.',
  'org.role.owner': 'Owner',
  'org.role.admin': 'Admin',
  'org.role.member': 'Member',

  // Billing
  'billing.overview.title': 'Billing',
  'billing.overview.description': 'Plans, subscription status, entitlements, and payment history.',
  'billing.plans.title': 'Plans',
  'billing.plans.description': 'Choose a plan for this account.',
  'billing.subscription.title': 'Subscription',
  'billing.subscription.description': 'Manage the current subscription and entitlements.',
  'billing.payments.title': 'Payments',
  'billing.payments.description': 'Payment history for this account.',
  'billing.interval.one_time': 'One-time',
  'billing.interval.weekly': 'Weekly',
  'billing.interval.monthly': 'Monthly',
  'billing.interval.quarterly': 'Quarterly',
  'billing.interval.semiannually': 'Semiannual',
  'billing.interval.annually': 'Annually',
};

const catalogs = new Map<string, Record<string, string>>([
  [DEFAULT_LOCALE, { ...defaultMessages }],
]);

function normalizeLocaleTag(locale: string): string {
  return locale.trim().replace(/_/g, '-').toLowerCase();
}

function primarySubtag(tag: string): string {
  return tag.split('-')[0] ?? tag;
}

/**
 * Register (or extend) the message catalog for `locale`.
 * Locale tags are matched case-insensitively with `_` normalised to `-`.
 */
export function registerMessages(locale: string, messages: Record<string, string>): void {
  const tag = normalizeLocaleTag(locale);
  if (tag === '') {
    return;
  }
  const existing = catalogs.get(tag) ?? {};
  catalogs.set(tag, { ...existing, ...messages });
}

function lookupMessage(locale: string, key: string): string | undefined {
  const tag = normalizeLocaleTag(locale);
  if (tag === '') {
    return undefined;
  }
  const exact = catalogs.get(tag)?.[key];
  if (exact !== undefined) {
    return exact;
  }
  const base = primarySubtag(tag);
  if (base !== tag) {
    return catalogs.get(base)?.[key];
  }
  return undefined;
}

function interpolate(template: string, params?: Record<string, string | number>): string {
  if (!params) {
    return template;
  }
  return template.replace(/\{(\w+)\}/g, (match, token: string) => {
    const value = params[token];
    return value === undefined ? match : String(value);
  });
}

/**
 * Translate `key` for `localeDto`, falling back to its fallback locale, then
 * `en`, and finally to the key itself. `{name}` placeholders are filled from
 * `params`.
 */
export function translate(
  localeDto: Pick<LocaleDto, 'locale' | 'fallbackLocale'>,
  key: string,
  params?: Record<string, string | number>,
): string {
  const template =
    lookupMessage(localeDto.locale, key) ??
    lookupMessage(localeDto.fallbackLocale, key) ??
    defaultMessages[key] ??
    key;
  return interpolate(template, params);
}

/** Whether `locale` is written right-to-left (by primary subtag). */
export function isRtlLocale(locale: string): boolean {
  return RTL_LANGUAGES.has(primarySubtag(normalizeLocaleTag(locale)));
}

const DEFAULT_DATE_OPTIONS: Intl.DateTimeFormatOptions = {
  year: 'numeric',
  month: 'short',
  day: 'numeric',
  hour: '2-digit',
  minute: '2-digit',
};

function buildDateFormatOptions(
  localeDto: LocaleDto,
  options: Intl.DateTimeFormatOptions,
): Intl.DateTimeFormatOptions {
  const { timeZone, ...rest } = options;
  const resolvedTimeZone = timeZone ?? localeDto.timezone;
  if (rest.dateStyle !== undefined || rest.timeStyle !== undefined) {
    return { ...rest, timeZone: resolvedTimeZone };
  }
  return { ...DEFAULT_DATE_OPTIONS, ...rest, timeZone: resolvedTimeZone };
}

/**
 * Format an RFC 3339 timestamp in the locale's timezone. Returns an empty
 * string for missing or unparseable input.
 */
export function formatDate(
  iso: string | null | undefined,
  localeDto: LocaleDto,
  options: Intl.DateTimeFormatOptions = {},
): string {
  if (iso === null || iso === undefined || iso === '') {
    return '';
  }
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) {
    return '';
  }
  const merged = buildDateFormatOptions(localeDto, options);
  try {
    return new Intl.DateTimeFormat(localeDto.locale, merged).format(date);
  } catch {
    try {
      return new Intl.DateTimeFormat(localeDto.fallbackLocale, {
        ...merged,
        timeZone: 'UTC',
      }).format(date);
    } catch {
      return date.toISOString();
    }
  }
}

/** Format a number using the locale's grouping and decimal separators. */
export function formatNumber(
  value: number,
  localeDto: LocaleDto,
  options: Intl.NumberFormatOptions = {},
): string {
  try {
    return new Intl.NumberFormat(localeDto.locale, options).format(value);
  } catch {
    try {
      return new Intl.NumberFormat(localeDto.fallbackLocale, options).format(value);
    } catch {
      return String(value);
    }
  }
}

const ZERO_DECIMAL_CURRENCIES: ReadonlySet<string> = new Set([
  'BIF',
  'CLP',
  'DJF',
  'GNF',
  'ISK',
  'JPY',
  'KMF',
  'KRW',
  'PYG',
  'RWF',
  'UGX',
  'VND',
  'VUV',
  'XAF',
  'XOF',
  'XPF',
]);

const THREE_DECIMAL_CURRENCIES: ReadonlySet<string> = new Set([
  'BHD',
  'IQD',
  'JOD',
  'KWD',
  'LYD',
  'OMR',
  'TND',
]);

/**
 * Number of decimal digits in a currency's minor unit, matching
 * `CurrencyCode::minor_unit_exponent` in `crates/kit-core/src/billing.rs`.
 */
export function minorUnitExponent(currency: string): number {
  const code = currency.trim().toUpperCase();
  if (ZERO_DECIMAL_CURRENCIES.has(code)) {
    return 0;
  }
  if (THREE_DECIMAL_CURRENCIES.has(code)) {
    return 3;
  }
  return 2;
}

/**
 * Format integer minor units as a localized currency string.
 *
 * `Money.minorUnits` crosses the wire as a JS `number`, so the value stays
 * inside the safe integer range (±(2^53 − 1) minor units).
 */
export function formatMoney(
  money: Money,
  localeDto: LocaleDto,
  options: Intl.NumberFormatOptions = {},
): string {
  const currency = money.currency.trim().toUpperCase();
  const exponent = minorUnitExponent(currency);
  const major = money.minorUnits / 10 ** exponent;
  const fraction = { minimumFractionDigits: exponent, maximumFractionDigits: exponent };
  try {
    return new Intl.NumberFormat(localeDto.locale, {
      style: 'currency',
      currency,
      ...fraction,
      ...options,
    }).format(major);
  } catch {
    const formatted = formatNumber(major, localeDto, fraction);
    return `${formatted} ${currency}`;
  }
}
