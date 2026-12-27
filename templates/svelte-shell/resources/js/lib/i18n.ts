import type { LocaleDto, Money } from '@/types/generated';
import { adminEnMessages, adminPtBrMessages } from './i18n-admin';
import { billingRcdEnMessages, billingRcdPtBrMessages } from './i18n-billing-rcd';
import { checkoutEnMessages, checkoutPtBrMessages } from './i18n-checkout';
import { mailEnMessages, mailPtBrMessages } from './i18n-mail';
import { publicEnMessages, publicPtBrMessages } from './i18n-public';
import { shellPtrEnMessages, shellPtrPtBrMessages } from './i18n-shell-ptr';
import { sidebarEnMessages, sidebarPtBrMessages } from './i18n-sidebar';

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
  'nav.home': 'Home',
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
  'nav.projects': 'Projects',
  'nav.notifications': 'Notifications',
  'nav.storage': 'Storage',
  'nav.privacy': 'Privacy',
  'nav.connections': 'Connections',
  'nav.apiKeys': 'API keys',
  'nav.platformAdmin': 'Platform Admin',
  'nav.admin.overview': 'Overview',
  'nav.admin.users': 'Users',
  'nav.admin.accounts': 'Accounts',
  'nav.admin.billing': 'Billing',
  'nav.admin.flags': 'Feature flags',
  'nav.admin.audit': 'Audit log',
  'nav.admin.jobs': 'Jobs',
  'nav.admin.leads': 'Leads',
  'nav.admin.mail': 'Mail templates',
  'nav.signOut': 'Sign out',
  'nav.group.workspace': 'Workspace',
  'nav.group.organization': 'Organization',
  'nav.group.billing': 'Billing',
  'nav.group.settings': 'Settings',
  'nav.workspaceSettings': 'Workspace settings',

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
  'common.remove': 'Remove',
  'common.actions': 'Actions',

  // Theme presets
  'theme.preset.title': 'Color theme',
  'theme.preset.description':
    'Pick a curated surface and accent palette. Changes apply immediately.',
  'theme.preset.quickLabel': 'Theme preset',
  'theme.preset.modeLabel': 'Color mode',
  'theme.preset.modeDescription':
    'Choose a light, dark, or system-following theme. Changes apply immediately.',
  'theme.preset.default': 'Default',
  'theme.preset.defaultDesc': 'Slate & Indigo',
  'theme.preset.zinc': 'Zinc',
  'theme.preset.zincDesc': 'Neutral monochrome',
  'theme.preset.emerald': 'Emerald',
  'theme.preset.emeraldDesc': 'Deep forest accent',
  'theme.preset.amber': 'Amber',
  'theme.preset.amberDesc': 'Warm charcoal & amber',
  'theme.preset.rose': 'Rose',
  'theme.preset.roseDesc': 'Slate & crimson rose',
  'theme.preset.customize': 'All appearance settings',

  // Workspaces and accounts
  'workspace.label': 'Workspace',
  'workspace.switchLabel': 'Switch workspace',
  'workspace.switcherAria': 'Workspace: {name}. Select to switch.',
  'workspace.current': 'Current',
  'workspace.personal': 'Personal',
  'workspace.organization': 'Organization',
  'workspace.createOrganization': 'Create organization',
  'workspace.createOrgTitle': 'Create organization',
  'workspace.createOrgDescription':
    'Set up a shared workspace to collaborate with your team.',
  'workspace.orgName': 'Organization name',
  'workspace.orgNamePlaceholder': 'Acme Inc.',
  'workspace.orgSlug': 'Slug (optional)',
  'workspace.orgSlugPlaceholder': 'acme-inc',
  'workspace.orgSlugHint':
    'Used in URLs. Leave blank to generate one from the name.',
  'workspace.orgSubmit': 'Create organization',
  'workspace.orgNameRequired': 'Enter an organization name.',

  // Legacy account keys and the user menu
  'account.switcherLabel': 'Switch workspace',
  'account.current': 'Current workspace',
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
  'error.httpBadge': 'HTTP {status} · {label}',
  'error.requestedPath': 'Requested path',
  'error.goToDashboard': 'Go to Dashboard',
  'error.goBack': 'Go back',
  'error.reload': 'Reload page',
  'error.signIn': 'Sign in',
  'error.401.label': 'Unauthorized',
  'error.401.title': 'Authentication required',
  'error.401.description': 'Your session is missing or has expired. Sign in to continue.',
  'error.403.label': 'Forbidden',
  'error.403.title': 'Access denied',
  'error.403.description':
    'You do not have permission to view this page with the current workspace or role.',
  'error.404.label': 'Not Found',
  'error.404.title': 'Page not found',
  'error.404.description':
    'The page you requested could not be found. It may have been moved or removed.',
  'error.419.label': 'Page Expired',
  'error.419.title': 'Your session expired',
  'error.419.description':
    'For your security, this page expired after inactivity. Reload the page or sign in again.',
  'error.429.label': 'Too Many Requests',
  'error.429.title': 'Slow down for a moment',
  'error.429.description':
    'You have made too many requests in a short period. Wait a moment and try again.',
  'error.500.label': 'Internal Server Error',
  'error.500.title': 'Something went wrong on our side',
  'error.500.description':
    'An unexpected error prevented this request from completing. Try reloading the page.',
  'error.503.label': 'Service Unavailable',
  'error.503.title': 'Temporarily unavailable',
  'error.503.description':
    'The service is undergoing maintenance or temporarily overloaded. Try again shortly.',
  'error.generic.label': 'Error',
  'error.generic.title': 'Something went wrong',
  'error.generic.description': 'An unexpected error occurred while loading this page.',
  'error.details': 'Request details',

  // Dashboard
  'dashboard.welcome': 'Welcome back, {name}',
  'dashboard.announcements': 'Announcements',
  'dashboard.nextSteps': 'Next steps',
  'dashboard.action.billing': 'View plans',
  'dashboard.action.organization': 'Workspace settings',
  'dashboard.action.profile': 'Edit profile',
  'dashboard.meta.slug': 'Slug',
  'dashboard.meta.kind': 'Account type',
  'dashboard.meta.role': 'Role',
  'dashboard.meta.modules': 'Modules',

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
  'settings.appearance.localeSection': 'Locale and timezone',
  'settings.appearance.localeDescription':
    'These settings control how dates, numbers, and currency are formatted.',
  'settings.appearance.previewTitle': 'Preview',
  'settings.appearance.previewDescription':
    'Sample formatting for the active locale and timezone.',
  'settings.appearance.previewDate': 'Date',
  'settings.appearance.previewNumber': 'Number',
  'settings.appearance.previewCurrency': 'Currency',
  'settings.appearance.updated': 'Appearance preferences updated.',
  'settings.profile.accountDetails': 'Account details',
  'settings.profile.verifyEmailDescription':
    'Verify your e-mail address to unlock every account feature. Check your inbox for the verification link.',
  'settings.profile.emailDisabledHint':
    'Your e-mail address cannot be changed for this account.',
  'settings.profile.emailVerified': 'E-mail verified',
  'settings.security.password.title': 'Update password',
  'settings.security.password.description':
    'Use a long, unique password you do not use on other sites.',
  'settings.security.password.current': 'Current password',
  'settings.security.password.submit': 'Update password',
  'settings.security.totp.title': 'Two-factor authentication',
  'settings.security.totp.description':
    'Require a time-based one-time code from an authenticator app when signing in.',
  'settings.security.totp.statusEnabled': 'Enabled',
  'settings.security.totp.statusPending': 'Pending confirmation',
  'settings.security.totp.statusDisabled': 'Disabled',
  'settings.security.totp.qrAlt': 'Authenticator setup QR code',
  'settings.security.totp.scan': 'Scan this QR code or enter the secret key:',
  'settings.security.totp.startHint':
    'Start setup to generate a new secret, add it to your authenticator app, then confirm the 6-digit code below.',
  'settings.security.totp.start': 'Start setup',
  'settings.security.totp.restart': 'Restart setup',
  'settings.security.totp.cancelSetup': 'Cancel setup',
  'settings.security.totp.codeLabel': 'Confirmation code',
  'settings.security.totp.confirm': 'Confirm and enable',
  'settings.security.totp.disable': 'Disable two-factor authentication',
  'settings.security.totp.disableDialogTitle': 'Disable two-factor authentication',
  'settings.security.totp.disableDialogDescription':
    'You will no longer be asked for a one-time code when signing in.',
  'settings.security.totp.disableDialogBody':
    'Existing recovery codes will stop working immediately.',
  'settings.security.totp.disableConfirm': 'Disable',
  'settings.security.recoveryCodes.title': 'Recovery codes',
  'settings.security.recoveryCodes.description':
    'Store these recovery codes in a safe place. Each code works once and they will not be shown again.',
  'settings.security.recoveryCodes.remaining': 'Recovery codes remaining:',
  'settings.security.recoveryCodes.regenerate': 'Regenerate recovery codes',
  'settings.security.passkeys.title': 'Passkeys',
  'settings.security.passkeys.description':
    'Sign in with a passkey stored on your device instead of a password.',
  'settings.security.passkeys.empty': 'No passkeys registered yet.',
  'settings.security.passkeys.added': 'Added',
  'settings.security.passkeys.lastUsed': 'Last used',
  'settings.security.passkeys.nameLabel': 'Passkey name',
  'settings.security.passkeys.namePlaceholder': 'e.g. Work laptop',
  'settings.security.passkeys.register': 'Register passkey',
  'settings.security.passkeys.thisPasskey': 'this passkey',
  'settings.security.passkeys.removeDescription':
    'Removing “{name}” will immediately sign it out on every device where it is registered.',
  'settings.security.passkeys.removeDialogTitle': 'Remove passkey',
  'settings.security.passkeys.removeDialogBody':
    'You can register a new passkey later from this page.',
  'settings.security.passkeys.removeDialogConfirm': 'Remove passkey',
  'settings.security.social.title': 'Connected social accounts',
  'settings.security.social.description':
    'Link or disconnect third-party sign-in providers for this account.',
  'settings.security.social.connected': 'Connected',
  'settings.security.social.notConnected': 'Not connected',
  'settings.security.social.connect': 'Connect',
  'settings.security.social.disconnect': 'Disconnect',
  'settings.security.sessions.title': 'Active sessions',
  'settings.security.sessions.description':
    'Devices currently signed in to your account. Revoke sessions you do not recognize.',
  'settings.security.sessions.revokeOthers': 'Revoke other sessions',
  'settings.security.sessions.ipAddress': 'IP address',
  'settings.security.sessions.device': 'Device',
  'settings.security.sessions.lastActive': 'Last active',
  'settings.security.sessions.unknownDevice': 'Unknown device',
  'settings.security.sessions.current': 'Current session',
  'settings.security.sessions.revoke': 'Revoke',
  'settings.security.sessions.thisDevice': 'This device',
  'settings.security.errors.startTotp': 'Could not start two-factor setup.',
  'settings.security.errors.confirmTotp':
    'Could not confirm two-factor authentication.',
  'settings.security.errors.invalidCode': 'Invalid confirmation code.',
  'settings.security.errors.totpCodeRequired': 'Enter the 6-digit code.',
  'settings.security.errors.disableTotp':
    'Could not disable two-factor authentication.',
  'settings.security.errors.regenerateRecoveryCodes':
    'Could not regenerate recovery codes.',
  'settings.security.errors.passkeyNameRequired':
    'Please enter a name for this passkey.',
  'settings.security.errors.passkeysUnsupported':
    'Passkeys are not supported in this browser.',
  'settings.security.errors.startPasskey':
    'Could not start passkey registration.',
  'settings.security.errors.passkeyCanceled': 'Passkey registration was canceled.',
  'settings.security.errors.registerPasskey': 'Could not register passkey.',
  'settings.security.errors.passkeyFailed': 'Passkey registration failed.',
  'settings.security.errors.removePasskey': 'Could not remove passkey.',
  'settings.security.errors.revokeSession': 'Could not revoke session.',
  'settings.security.errors.revokeOtherSessions':
    'Could not revoke other sessions.',
  'settings.security.errors.unlinkProvider': 'Could not unlink provider.',
  'settings.security.status.totpEnabled':
    'Two-factor authentication is enabled.',
  'settings.security.status.totpDisabled':
    'Two-factor authentication has been disabled.',
  'settings.security.status.recoveryCodesRegenerated':
    'Recovery codes regenerated.',
  'settings.security.status.passkeyRegistered': 'Passkey registered.',
  'settings.security.status.passkeyRemoved': 'Passkey removed.',
  'settings.security.status.sessionRevoked': 'Session revoked.',
  'settings.security.status.otherSessionsRevoked': 'Other sessions revoked.',
  'settings.security.status.socialDisconnected': 'Social provider disconnected.',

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
  'billing.provider.merchantOfRecord': 'Merchant of record',
  'billing.provider.polarBrazilNote':
    'Polar.sh acts as the Merchant of Record and handles taxes. Payouts exclude Brazil.',
  'billing.capability.noPrefix': 'No',
  'billing.capability.recurringCard': 'Recurring card',
  'billing.capability.pixOneTime': 'One-time Pix',
  'billing.capability.pixAutomatico': 'Pix Automático',
  'billing.capability.pixManualRebilling': 'Manual Pix rebilling',
  'billing.capability.freeTrials': 'Free trials',
  'billing.capability.customerPortal': 'Customer portal',
  'billing.capability.partialRefunds': 'Partial refunds',
  'billing.capability.cancelAtPeriodEnd': 'Cancel at period end',
  'billing.capability.isMerchantOfRecord': 'Merchant of record',
  'billing.payments.provider': 'Provider',
  'billing.subscription.cancelAction': 'Cancel subscription',
  'billing.subscription.cancelImmediatelyAction': 'Cancel immediately',
  'billing.subscription.cancelDialogTitle': 'Cancel subscription',
  'billing.subscription.cancelImmediateTitle': 'Cancel subscription immediately',
  'billing.subscription.cancelPeriodEndDescription':
    'The subscription stays active until the end of the current billing period.',
  'billing.subscription.cancelImmediateDescription':
    'Access ends right away and recurring billing stops immediately.',
  'billing.subscription.cancelTimingLegend': 'Cancellation timing',
  'billing.subscription.cancelAtPeriodEndOption': 'At the end of the billing period',
  'billing.subscription.cancelImmediatelyOption': 'Immediately',
  'billing.subscription.accessContinuesUntil': 'Access continues until {date}.',
  'billing.subscription.cancelImmediateWarning':
    'Immediate cancellation takes effect right now and cannot be undone. You can resubscribe later from the plans page.',
  'billing.subscription.cancelError': 'The subscription could not be canceled. Try again.',
  'billing.subscription.portalError': 'The customer portal is unavailable right now. Try again later.',
  'billing.plans.checkoutError': 'Could not start checkout. Try again.',

  // Projects (replaceable sample module)
  'projects.title': 'Projects',
  'projects.description': 'Manage projects scoped to the active workspace.',
  'projects.activeCount': '{count} active',
  'projects.totalCount': '{count} total',
  'projects.sampleNote':
    'Replaceable sample module demonstrating tenant-scoped CRUD with row-level security. Delete it when adding your first product domain.',
  'projects.create.title': 'Create project',
  'projects.create.description': 'Add a new project inside this workspace.',
  'projects.create.submit': 'Create',
  'projects.fields.name': 'Name',
  'projects.fields.namePlaceholder': 'Website redesign',
  'projects.fields.description': 'Description (optional)',
  'projects.fields.descriptionPlaceholder': 'Short summary of scope',
  'projects.list.title': 'Workspace projects',
  'projects.list.description': 'Newest projects appear first.',
  'projects.empty.title': 'No projects yet',
  'projects.empty.description': 'Create your first project above to see tenant isolation in action.',
  'projects.status.active': 'Active',
  'projects.status.archived': 'Archived',
  'projects.updatedAt': 'Updated {date}',
  'projects.actions.archive': 'Archive',
  'projects.actions.restore': 'Restore',
  'projects.delete.title': 'Delete project',
  'projects.delete.description': 'Permanently delete “{name}” from this workspace?',
  'projects.delete.warning': 'This action cannot be undone.',
  'projects.delete.confirm': 'Delete project',
  'projects.errors.toggle': 'Could not update the project status.',
  'projects.errors.delete': 'Could not delete the project.',

  // Notifications
  'notifications.title': 'Notifications',
  'notifications.description': 'Activity alerts and updates for your active workspace.',
  'notifications.unreadBadge': '{count} unread',
  'notifications.filters.all': 'All',
  'notifications.filters.unreadWithCount': 'Unread ({count})',
  'notifications.filters.category': 'Category',
  'notifications.filters.allCategories': 'All categories',
  'notifications.list.title': 'Inbox',
  'notifications.list.showing': 'Showing {count} notifications.',
  'notifications.empty.title': 'No notifications found',
  'notifications.empty.description': 'You are caught up for the selected filters.',
  'notifications.status.unread': 'Unread',
  'notifications.status.read': 'Read',
  'notifications.actions.markRead': 'Mark read',
  'notifications.actions.markAllRead': 'Mark all read',
  'notifications.actions.openLink': 'Open',
  'notifications.actions.loadMore': 'Next page',
  'notifications.errors.markRead': 'Could not mark the notification as read.',
  'notifications.errors.markAllRead': 'Could not mark notifications as read.',
  'notifications.preferences.title': 'Preferences',
  'notifications.preferences.description':
    'Choose which channels deliver each notification category.',
  'notifications.preferences.backToInbox': 'Back to inbox',
  'notifications.preferences.saved': 'Notification preference saved.',
  'notifications.preferences.readOnlyHint':
    'You have read-only access to notification preferences in this workspace.',
  'notifications.preferences.matrixTitle': 'Channel matrix',
  'notifications.preferences.matrixDescription':
    'Changes save immediately when you toggle a switch.',
  'notifications.preferences.categoryColumn': 'Category',
  'notifications.preferences.empty': 'No categories or channels configured yet.',
  'notifications.preferences.toggleAria': 'Toggle {channel} for {category}',
  'notifications.preferences.errors.save': 'Could not save the preference.',

  // Storage
  'storage.title': 'Storage',
  'storage.description': 'Private tenant-scoped files and signed downloads.',
  'storage.meta.maxUpload': 'Max {size}',
  'storage.meta.signedTtl': 'Signed TTL {seconds}s',
  'storage.upload.title': 'Upload file',
  'storage.upload.description': 'Files are stored privately. Maximum size: {size}.',
  'storage.upload.fileLabel': 'File',
  'storage.upload.keyLabel': 'Object key',
  'storage.upload.keyPlaceholder': 'uploads/report.pdf',
  'storage.upload.submit': 'Upload',
  'storage.upload.uploading': 'Uploading…',
  'storage.list.title': 'Stored objects',
  'storage.list.count': '{count} objects listed.',
  'storage.filter.label': 'Prefix filter',
  'storage.filter.placeholder': 'uploads/',
  'storage.filter.apply': 'Filter',
  'storage.empty.title': 'No stored objects',
  'storage.empty.description': 'Upload a file or clear the prefix filter.',
  'storage.columns.object': 'Object',
  'storage.columns.type': 'Type',
  'storage.columns.size': 'Size',
  'storage.columns.sha256': 'SHA-256',
  'storage.columns.created': 'Created',
  'storage.actions.download': 'Download',
  'storage.delete.title': 'Delete file',
  'storage.delete.description': 'Permanently delete “{key}” from storage?',
  'storage.delete.warning': 'Signed URLs for this object will stop working immediately.',
  'storage.delete.confirm': 'Delete file',
  'storage.status.uploaded': 'File uploaded.',
  'storage.status.deleted': 'File deleted.',
  'storage.errors.fileRequired': 'Choose a file to upload.',
  'storage.errors.keyRequired': 'Enter an object key.',
  'storage.errors.tooLarge': 'File exceeds the maximum upload size of {max}.',
  'storage.errors.upload': 'Could not upload the file.',
  'storage.errors.list': 'Could not load stored objects.',
  'storage.errors.download': 'Could not generate a signed download link.',
  'storage.errors.delete': 'Could not delete the file.',

  // Privacy
  'privacy.title': 'Privacy',
  'privacy.description': 'Export your data, manage consents, and submit deletion requests.',
  'privacy.scope.label': 'Scope',
  'privacy.scope.account': 'Current workspace',
  'privacy.scope.global': 'All workspaces (global)',
  'privacy.exports.title': 'Data exports',
  'privacy.exports.description':
    'Generate a sanitized JSON export of your personal records.',
  'privacy.exports.requestAction': 'Request export',
  'privacy.exports.requesting': 'Generating…',
  'privacy.exports.requested': 'Data export completed.',
  'privacy.exports.downloadAction': 'Download',
  'privacy.exports.empty': 'No data exports requested yet.',
  'privacy.exports.columns.scope': 'Scope',
  'privacy.exports.columns.status': 'Status',
  'privacy.exports.columns.size': 'Size',
  'privacy.exports.columns.redacted': 'Redacted fields',
  'privacy.exports.columns.created': 'Requested',
  'privacy.exports.status.pending': 'Pending',
  'privacy.exports.status.processing': 'Processing',
  'privacy.exports.status.completed': 'Completed',
  'privacy.exports.status.failed': 'Failed',
  'privacy.exports.status.expired': 'Expired',
  'privacy.consents.title': 'Consents',
  'privacy.consents.description': 'Record or withdraw explicit privacy consents.',
  'privacy.consents.purposeLabel': 'Purpose',
  'privacy.consents.purposePlaceholder': 'marketing_email',
  'privacy.consents.versionLabel': 'Policy version',
  'privacy.consents.grantAction': 'Grant consent',
  'privacy.consents.withdrawAction': 'Withdraw',
  'privacy.consents.granted': 'Consent recorded.',
  'privacy.consents.withdrawn': 'Consent withdrawn.',
  'privacy.consents.empty': 'No consent records yet.',
  'privacy.consents.columns.purpose': 'Purpose',
  'privacy.consents.columns.version': 'Version',
  'privacy.consents.columns.status': 'Status',
  'privacy.consents.columns.grantedAt': 'Granted',
  'privacy.consents.status.granted': 'Granted',
  'privacy.consents.status.withdrawn': 'Withdrawn',
  'privacy.deletion.title': 'Deletion & anonymization',
  'privacy.deletion.description':
    'Request removal or anonymization of your personal data.',
  'privacy.deletion.disabledNote':
    'Self-service deletion is disabled in this environment. Contact support to submit a request.',
  'privacy.deletion.modeLabel': 'Mode',
  'privacy.deletion.mode.delete': 'Delete data',
  'privacy.deletion.mode.anonymize': 'Anonymize in place',
  'privacy.deletion.status.pending': 'Pending',
  'privacy.deletion.status.processing': 'Processing',
  'privacy.deletion.status.completed': 'Completed',
  'privacy.deletion.status.retained': 'Retained',
  'privacy.deletion.status.blocked_sole_owner': 'Blocked (sole owner)',
  'privacy.deletion.status.failed': 'Failed',
  'privacy.deletion.reasonLabel': 'Reason (optional)',
  'privacy.deletion.reasonPlaceholder': 'Optional note for the audit log',
  'privacy.deletion.requestAction': 'Request deletion',
  'privacy.deletion.requested': 'Deletion request recorded.',
  'privacy.deletion.dialogTitle': 'Confirm privacy deletion',
  'privacy.deletion.dialogDescription': 'Mode: {mode} · Scope: {scope}.',
  'privacy.deletion.dialogWarning':
    'This action may permanently remove or anonymize your records. Sole owners of organizations with active members must transfer ownership first.',
  'privacy.deletion.confirmAction': 'Submit request',
  'privacy.deletion.blockedTitle': 'Deletion blocked by sole-owner rule',
  'privacy.deletion.blockedDescription':
    'Transfer ownership or delete the organizations below before retrying.',
  'privacy.deletion.blockMembers': '{count} other members',
  'privacy.deletion.historyTitle': 'Request history',
  'privacy.deletion.columns.mode': 'Mode',
  'privacy.deletion.columns.scope': 'Scope',
  'privacy.deletion.columns.status': 'Status',
  'privacy.deletion.columns.created': 'Requested',
  'privacy.errors.export': 'Could not create the data export.',
  'privacy.errors.downloadExport': 'Could not generate a download link for this export.',
  'privacy.errors.consentFields': 'Enter both purpose and policy version.',
  'privacy.errors.consentSave': 'Could not record consent.',
  'privacy.errors.consentWithdraw': 'Could not withdraw consent.',
  'privacy.errors.deletion': 'Could not submit the deletion request.',

  // OAuth Connections
  'connections.title': 'Connections',
  'connections.description': 'Manage external OAuth integrations for this workspace.',
  'connections.status.active': 'Active',
  'connections.status.expired': 'Expired',
  'connections.status.revoked': 'Revoked',
  'connections.status.error': 'Error',
  'connections.providers.title': 'Available providers',
  'connections.providers.description':
    'Authorize third-party services without exposing tokens to the browser.',
  'connections.providers.empty': 'No external OAuth providers are configured.',
  'connections.providers.connected': 'Connected',
  'connections.providers.notConnected': 'Not connected',
  'connections.providers.defaultScopes': 'Default scopes',
  'connections.providers.connect': 'Connect',
  'connections.providers.reconnect': 'Reconnect',
  'connections.list.title': 'Connected accounts',
  'connections.list.description': 'Metadata only — encrypted tokens stay server-side.',
  'connections.list.empty': 'No connected accounts yet.',
  'connections.columns.provider': 'Provider',
  'connections.columns.account': 'Account',
  'connections.columns.status': 'Status',
  'connections.columns.scopes': 'Scopes',
  'connections.columns.expires': 'Expires',
  'connections.actions.refresh': 'Refresh',
  'connections.actions.revoke': 'Revoke',
  'connections.revoke.title': 'Revoke connection',
  'connections.revoke.description': 'Disconnect {provider} from this workspace?',
  'connections.revoke.warning': 'Tokens will be revoked and integrations using this link will stop working.',
  'connections.errors.authorize': 'Could not start the OAuth authorization flow.',
  'connections.errors.refresh': 'Could not refresh the connection token.',
  'connections.errors.revoke': 'Could not revoke the connection.',

  // API Keys
  'apiKeys.title': 'API keys',
  'apiKeys.description': 'Issue scoped API keys for programmatic access to this workspace.',
  'apiKeys.env.live': 'Live',
  'apiKeys.env.test': 'Test',
  'apiKeys.actions.create': 'Create API key',
  'apiKeys.actions.creating': 'Creating…',
  'apiKeys.actions.revoke': 'Revoke',
  'apiKeys.reveal.title': 'API key created: {name}',
  'apiKeys.reveal.warning':
    'This secret is shown once. Copy and store it securely now — you will not be able to see it again.',
  'apiKeys.reveal.copy': 'Copy key',
  'apiKeys.reveal.copied': 'Copied',
  'apiKeys.list.title': 'Workspace keys',
  'apiKeys.list.description': 'Maximum rate limit per key: {max} requests/minute.',
  'apiKeys.empty.title': 'No API keys yet',
  'apiKeys.empty.description': 'Create a scoped API key to integrate with external services.',
  'apiKeys.columns.name': 'Name',
  'apiKeys.columns.prefix': 'Prefix',
  'apiKeys.columns.scopes': 'Scopes',
  'apiKeys.columns.rateLimit': 'Rate limit',
  'apiKeys.columns.lastUsed': 'Last used',
  'apiKeys.columns.status': 'Status',
  'apiKeys.status.active': 'Active',
  'apiKeys.status.expired': 'Expired',
  'apiKeys.status.revoked': 'Revoked',
  'apiKeys.create.title': 'Create API key',
  'apiKeys.create.description': 'Grant only the scopes this integration needs.',
  'apiKeys.fields.name': 'Name',
  'apiKeys.fields.namePlaceholder': 'CI deployment token',
  'apiKeys.fields.environment': 'Environment',
  'apiKeys.fields.rateLimit': 'Rate limit (req/min)',
  'apiKeys.fields.expiresAt': 'Expires at (optional)',
  'apiKeys.fields.scopes': 'Scopes',
  'apiKeys.fields.noScopes': 'No assignable scopes are available for your role.',
  'apiKeys.revoke.title': 'Revoke API key',
  'apiKeys.revoke.description': 'Revoke “{name}” immediately?',
  'apiKeys.revoke.warning': 'Any client using this key will immediately receive 401 errors.',
  'apiKeys.errors.nameRequired': 'Enter a name for the API key.',
  'apiKeys.errors.scopesRequired': 'Select at least one scope.',
  'apiKeys.errors.rateLimitRange': 'Rate limit must be an integer between 1 and {max}.',
  'apiKeys.errors.invalidExpiry': 'Enter a valid expiration date.',
  'apiKeys.errors.create': 'Could not create the API key.',
  'apiKeys.errors.revoke': 'Could not revoke the API key.',

  // Navigation (v1.1)
  'nav.analytics': 'Analytics',
  'nav.onboarding': 'Getting started',

  // Validation and password UX
  'validation.emailRequired': 'Enter your e-mail address.',
  'validation.emailInvalid': 'Enter a valid e-mail address.',
  'validation.emailValid': 'E-mail address looks good.',
  'validation.nameRequired': 'Enter your name.',
  'validation.passwordRequired': 'Enter your password.',
  'validation.currentPasswordRequired': 'Enter your current password.',
  'validation.confirmPasswordRequired': 'Confirm your new password.',
  'validation.passwordStrength.label': 'Password strength',
  'validation.passwordStrength.weak': 'Weak',
  'validation.passwordStrength.fair': 'Fair',
  'validation.passwordStrength.good': 'Good',
  'validation.passwordStrength.strong': 'Strong',
  'validation.passwordRules.minLength': 'At least 8 characters',
  'validation.passwordRules.uppercase': 'One uppercase letter',
  'validation.passwordRules.lowercase': 'One lowercase letter',
  'validation.passwordRules.numberOrSymbol': 'One number or symbol',
  'validation.passwordMatch': 'Passwords match',
  'validation.passwordMismatch': 'Passwords do not match',
  'validation.showPassword': 'Show password',
  'validation.hidePassword': 'Hide password',
  'validation.emailFormatHint': 'Use the format name@example.com.',
  'validation.fixErrors': 'Fix the highlighted fields before continuing.',

  // Authentication gaps
  'auth.accountModeNote.personal_only': 'This workspace serves personal accounts only.',
  'auth.accountModeNote.organizations_only': 'This workspace requires an organization account.',
  'auth.accountModeNote.both': 'Sign in with a personal account or an organization.',
  'auth.emailVerificationRequiredNote': 'Verify your e-mail address to unlock every feature.',
  'auth.magicLinkSentNotice': 'We sent a sign-in link to your e-mail address.',
  'auth.passkeyUnsupported': 'This browser does not support passkeys.',
  'auth.passkeyStartError': 'Could not start passkey sign-in. Try again.',
  'auth.passkeyCanceled': 'Passkey sign-in was canceled.',
  'auth.passkeyFailed': 'Passkey sign-in failed. Try another method.',
  'auth.resetLinkProblemTitle': 'This reset link is not valid',
  'auth.verifyEmailVerifiedTitle': 'E-mail verified',
  'auth.verifyEmailVerifiedDescription':
    'Your e-mail address is confirmed. You can keep using your account.',
  'auth.verifyEmailResendError': 'Could not resend the verification e-mail. Try again.',
  'auth.mfaRecoveryCodeLabel': 'Recovery code',
  'auth.mfaUseAuthenticatorCode': 'Use an authenticator code instead',

  // Welcome page status panel
  'welcome.quickStatus': 'Quick status',
  'welcome.session': 'Session',
  'welcome.signedIn': 'Signed in',
  'welcome.notSignedIn': 'Signed out',
  'welcome.accountMode': 'Account mode',
  'welcome.accountMode.personal_only': 'Personal accounts',
  'welcome.accountMode.organizations_only': 'Organizations only',
  'welcome.accountMode.both': 'Personal and organizations',
  'welcome.installedModules': 'Installed modules',
  'welcome.authUnavailable': 'Sign-in is unavailable in this deployment.',

  // Billing common vocabulary
  'billing.common.provider': 'Provider',
  'billing.common.free': 'Free',
  'billing.common.currentPlan': 'Current plan',
  'billing.common.included': 'Included',
  'billing.common.unavailable': 'Unavailable',
  'billing.common.none': 'None',
  'billing.common.card': 'Card',
  'billing.common.pixAutomatico': 'Pix Automático',
  'billing.common.pixManual': 'Manual Pix',
  'billing.common.boleto': 'Boleto',
  'billing.common.other': 'Other',
  'billing.provider.stripe': 'Stripe',
  'billing.provider.polar': 'Polar.sh',
  'billing.provider.abacate_pay': 'Abacate Pay',
  'billing.provider.woovi': 'Woovi',
  'billing.taxIdPolicy.required': 'Tax ID required',
  'billing.taxIdPolicy.optional': 'Tax ID optional',
  'billing.taxIdPolicy.prohibited': 'Tax ID not collected',
  'billing.taxIdType.cpf': 'CPF',
  'billing.taxIdType.cnpj': 'CNPJ',

  // Billing overview
  'billing.overview.noProvider': 'No billing provider is configured yet.',
  'billing.overview.summaryAria': 'Billing summary',
  'billing.overview.viewPlans': 'View plans',
  'billing.overview.manageSubscription': 'Manage subscription',
  'billing.overview.activeEntitlements': 'Active entitlements',
  'billing.overview.inspectEntitlements': 'Inspect entitlements',
  'billing.overview.viewPayments': 'View payments',
  'billing.overview.configuredProviders': 'Configured providers',
  'billing.overview.configuredProvidersDescription':
    'Providers whose credentials exist in this environment.',
  'billing.overview.noAdaptersActive': 'No provider adapter is active.',

  // Billing plans and checkout
  'billing.plans.noProviderNotice':
    'Configure billing provider credentials in .env to enable live checkout.',
  'billing.plans.noProviderCheckoutHint':
    'Checkout stays disabled until a billing provider is configured.',
  'billing.plans.providerDescription': 'Checkout for {country} is handled by this provider.',
  'billing.plans.selectProviderLabel': 'Payment provider',
  'billing.plans.selectProviderPlaceholder': 'Select a provider',
  'billing.plans.paymentMethodsCount': '{count} payment methods',
  'billing.plans.notAvailableFromProvider': 'Not available from this provider',
  'billing.plans.choosePlan': 'Choose plan',
  'billing.plans.checkoutDisabledNoProvider': 'Checkout disabled: no provider configured.',
  'billing.plans.pixAutoBadge': 'Pix Automático',
  'billing.plans.experimentBadge': 'A/B test: {variant}',
  'billing.plans.ctaControl': 'Subscribe to Pro',
  'billing.plans.ctaVariantA': 'Start now with Pro',
  'billing.plans.checkoutTitle': 'Checkout · {plan}',
  'billing.plans.checkoutTitleDefault': 'Complete your subscription',
  'billing.plans.checkoutDescription':
    'Review the plan and payment details before confirming.',
  'billing.plans.paymentMethodLabel': 'Payment method',
  'billing.plans.paymentMethodPlaceholder': 'Select a payment method',
  'billing.plans.nameOptional': 'Name on the card (optional)',
  'billing.plans.taxDetailsLegend': 'Tax details',
  'billing.plans.taxDetailsRequiredHint': 'This provider requires a tax ID.',
  'billing.plans.taxDetailsOptionalHint': 'A tax ID speeds up invoice approval.',
  'billing.plans.taxIdTypeLabel': 'Tax ID type',
  'billing.plans.taxIdLabel': 'Tax ID',
  'billing.plans.phoneLabel': 'Phone',
  'billing.plans.countryLabel': 'Country',
  'billing.plans.continueToPayment': 'Continue to payment',

  // Billing subscription
  'billing.subscription.status.incomplete': 'Incomplete',
  'billing.subscription.status.awaiting_mandate': 'Awaiting mandate',
  'billing.subscription.status.trialing': 'Trialing',
  'billing.subscription.status.active': 'Active',
  'billing.subscription.status.past_due': 'Past due',
  'billing.subscription.status.paused': 'Paused',
  'billing.subscription.status.canceled': 'Canceled',
  'billing.subscription.status.expired': 'Expired',
  'billing.subscription.source.subscription': 'Subscription',
  'billing.subscription.source.one_time_payment': 'One-time payment',
  'billing.subscription.source.manual_grant': 'Manual grant',
  'billing.subscription.source.free_tier': 'Free tier',
  'billing.subscription.noActiveTitle': 'No active subscription',
  'billing.subscription.noActiveDescription':
    'Choose a plan to unlock the paid features of this account.',
  'billing.subscription.defaultName': 'Subscription',
  'billing.subscription.endsAtPeriodEnd': 'Cancels at the end of the billing period',
  'billing.subscription.startDate': 'Started on',
  'billing.subscription.currentPeriodEnd': 'Current period ends',
  'billing.subscription.trialEnds': 'Trial ends',
  'billing.subscription.canceledAt': 'Canceled on',
  'billing.subscription.customerPortal': 'Customer portal',
  'billing.subscription.noSelfService':
    'This provider does not offer self-service subscription management.',
  'billing.subscription.entitlementsTitle': 'Entitlements',
  'billing.subscription.entitlementsDescription':
    'Features granted by this subscription, from every source.',
  'billing.subscription.entitlementsCaption': 'Active entitlements',
  'billing.subscription.colFeature': 'Feature',
  'billing.subscription.colSource': 'Source',
  'billing.subscription.colGranted': 'Granted',
  'billing.subscription.colExpires': 'Expires',
  'billing.subscription.colRevoked': 'Revoked',
  'billing.subscription.stateActive': 'Active',
  'billing.subscription.stateRevoked': 'Revoked',
  'billing.subscription.stateExpired': 'Expired',

  // Billing payments
  'billing.payments.historyTitle': 'Payment history',
  'billing.payments.historyDescription':
    '{count} payments recorded for {country} in {env}.',
  'billing.payments.emptyTitle': 'No payments yet',
  'billing.payments.emptyDescription': 'Completed and pending payments appear here.',
  'billing.payments.caption': 'Payments',
  'billing.payments.colPayment': 'Payment',
  'billing.payments.colKind': 'Type',
  'billing.payments.colStatus': 'Status',
  'billing.payments.colAmount': 'Amount',
  'billing.payments.colRefunded': 'Refunded',
  'billing.payments.colPaid': 'Paid at',
  'billing.payments.colExpires': 'Expires at',
  'billing.payments.kind.one_time': 'One-time',
  'billing.payments.kind.subscription_cycle': 'Subscription cycle',
  'billing.payments.kind.refund': 'Refund',
  'billing.payments.status.pending': 'Pending',
  'billing.payments.status.processing': 'Processing',
  'billing.payments.status.succeeded': 'Succeeded',
  'billing.payments.status.failed': 'Failed',
  'billing.payments.status.expired': 'Expired',
  'billing.payments.status.refund_pending': 'Refund pending',
  'billing.payments.status.refunded': 'Refunded',
  'billing.payments.status.partially_refunded': 'Partially refunded',
  'billing.payments.status.disputed': 'Disputed',

  // Organization settings
  'org.settings.profileTitle': 'Organization profile',
  'org.settings.slugLabel': 'Slug',
  'org.settings.slugHint': 'Used in URLs. Lowercase letters, numbers, and hyphens.',
  'org.settings.cannotUpdate': 'You do not have permission to update this organization.',
  'org.settings.dangerZoneTitle': 'Danger zone',
  'org.settings.dangerZoneDescription':
    'Irreversible actions that affect this organization and everyone in it.',
  'org.settings.deleteWarning': 'Deleting {name} removes every project, member, and invitation.',
  'org.settings.cannotDelete': 'You do not have permission to delete this organization.',
  'org.settings.deleteDialogTitle': 'Delete organization',
  'org.settings.deleteDialogDescription':
    'This action cannot be undone. Type the organization name to confirm.',
  'org.settings.deleteDialogBody':
    'Every project, member, and invitation is permanently removed.',
  'org.settings.deleteError': 'Could not delete the organization. Try again.',
  'org.settings.accountMode.personal_only': 'Personal accounts only',
  'org.settings.accountMode.organizations_only': 'Organizations only',
  'org.settings.accountMode.both': 'Personal accounts and organizations',

  // Organization members
  'org.members.updateError': 'Could not update the member role. Try again.',
  'org.members.caption': 'Organization members',
  'org.members.colRole': 'Role',
  'org.members.colJoined': 'Joined',
  'org.members.colActions': 'Actions',
  'org.members.roleAria': 'Role for {name}',
  'org.members.removeAction': 'Remove',
  'org.members.removeDialogTitle': 'Remove member',
  'org.members.removeDialogDescription':
    'The person loses access to this organization right away.',
  'org.members.removeDialogBody': 'Remove {name} ({email}) from {org}?',
  'org.members.removeError': 'Could not remove the member. Try again.',

  // Organization invitations
  'org.invitations.inviteTitle': 'Invite people',
  'org.invitations.inviteDescription': 'Send an invitation to join {org}.',
  'org.invitations.roleLabel': 'Role',
  'org.invitations.sendAction': 'Send invitation',
  'org.invitations.listTitle': 'Pending invitations',
  'org.invitations.listDescription': '{pending} of {total} invitations are still pending.',
  'org.invitations.emptyTitle': 'No invitations yet',
  'org.invitations.emptyCanInvite': 'Invite your teammates using the form above.',
  'org.invitations.emptyReadOnly': 'You have read-only access to invitations.',
  'org.invitations.caption': 'Invitations',
  'org.invitations.colRole': 'Role',
  'org.invitations.colStatus': 'Status',
  'org.invitations.colExpires': 'Expires',
  'org.invitations.colActions': 'Actions',
  'org.invitations.status.pending': 'Pending',
  'org.invitations.status.accepted': 'Accepted',
  'org.invitations.status.revoked': 'Revoked',
  'org.invitations.status.expired': 'Expired',
  'org.invitations.revokeAction': 'Revoke',
  'org.invitations.revokeDialogTitle': 'Revoke invitation',
  'org.invitations.revokeDialogDescription':
    'The invitation link stops working immediately.',
  'org.invitations.revokeDialogBody': 'Revoke the invitation sent to {email}?',
  'org.invitations.revokeDialogBodyFallback': 'Revoke {count} selected invitations?',
  'org.invitations.revokeError': 'Could not revoke the invitation. Try again.',

  // Live notification toast and simulator
  'notifications.toast.regionLabel': 'Live notifications',
  'notifications.toast.newTitle': 'New notification',
  'notifications.toast.open': 'Open notification',
  'notifications.toast.dismiss': 'Dismiss notification',
  'notifications.simulator.title': 'Test live notifications',
  'notifications.simulator.description':
    'Create a notification to watch the badge and the live toast update without leaving this page.',
  'notifications.simulator.categoryLabel': 'Category',
  'notifications.simulator.kindLabel': 'Kind',
  'notifications.simulator.sendNow': 'Send notification now',
  'notifications.simulator.sendDelayed': 'Send in 3 seconds',
  'notifications.simulator.sending': 'Sending…',
  'notifications.simulator.scheduledHint':
    'Scheduled. Navigate to another page to see the toast appear there.',
  'notifications.simulator.sentSuccess': 'Test notification sent.',
  'notifications.simulator.sendError': 'Could not send the test notification. Try again.',
  'notifications.simulator.kind.info': 'Information',
  'notifications.simulator.kind.success': 'Success',
  'notifications.simulator.kind.warning': 'Warning',
  'notifications.simulator.kind.billing': 'Billing',
  'notifications.simulator.category.system': 'System',
  'notifications.simulator.category.billing': 'Billing',
  'notifications.simulator.category.security': 'Security',
  'notifications.simulator.category.team': 'Team',

  // Dashboard metrics
  'dashboard.range.label': 'Period',
  'dashboard.range.7d': 'Last 7 days',
  'dashboard.range.30d': 'Last 30 days',
  'dashboard.range.90d': 'Last 90 days',
  'dashboard.personal.settingsTitle': 'Personal settings',
  'dashboard.personal.settingsDescription':
    'Update your profile, appearance, and security preferences.',
  'dashboard.personal.actionProfile': 'Edit profile',
  'dashboard.onboarding.title': 'Finish setting up your workspace',
  'dashboard.onboarding.description':
    'A few short steps unlock everything this workspace can do.',
  'dashboard.onboarding.progress': '{done} of {total} steps complete',
  'dashboard.onboarding.cta': 'Continue setup',
  'dashboard.onboarding.dismiss': 'Dismiss checklist',
  'dashboard.onboarding.reopen': 'Show checklist',
  'dashboard.onboarding.steps.profile': 'Complete your profile',
  'dashboard.onboarding.steps.workspace': 'Set up your workspace',
  'dashboard.onboarding.steps.appearance': 'Choose your appearance',
  'dashboard.onboarding.steps.project': 'Create your first project',
  'dashboard.kpi.mrr': 'MRR',
  'dashboard.kpi.activeProjects': 'Active projects',
  'dashboard.kpi.projectsOfTotal': '{total} total',
  'dashboard.kpi.members': 'Members',
  'dashboard.kpi.storage': '{size} used',
  'dashboard.kpi.storageObjects': '{count} objects',
  'dashboard.kpi.unreadNotifications': 'Unread notifications',
  'dashboard.kpi.apiKeys': 'API keys',
  'dashboard.charts.revenueTitle': 'Revenue and activity',
  'dashboard.charts.revenueDescription': 'Revenue and recorded events for the selected period.',
  'dashboard.charts.revenueSeriesLabel': 'Revenue',
  'dashboard.charts.eventsSeriesLabel': 'Events',
  'dashboard.charts.providerTitle': 'Revenue by provider',
  'dashboard.charts.providerDescription': 'Share of revenue per billing provider.',
  'dashboard.charts.empty': 'No data for the selected period.',
  'dashboard.flags.onTitle': 'Cohort insights enabled',
  'dashboard.flags.onDescription':
    'The retention and conversion card is visible for this account.',
  'dashboard.flags.offTitle': 'Cohort insights disabled',
  'dashboard.flags.offDescription':
    'Turn on the dashboard insight flag to show retention and conversion.',
  'dashboard.flags.retentionLabel': 'Cohort retention',
  'dashboard.flags.conversionLabel': 'Conversion rate',
  'dashboard.flags.experimentsLabel': 'Active experiments',
  'dashboard.flags.manageLink': 'Manage flags',
  'dashboard.flags.badgeOn': 'On',
  'dashboard.flags.badgeOff': 'Off',
  'dashboard.recentProjects.title': 'Recent projects',
  'dashboard.recentProjects.description': 'The projects updated most recently.',
  'dashboard.recentProjects.viewAll': 'View all projects',
  'dashboard.recentProjects.empty': 'No projects yet.',
  'dashboard.recentProjects.statusActive': 'Active',
  'dashboard.recentProjects.statusArchived': 'Archived',

  // Analytics
  'analytics.title': 'Analytics',
  'analytics.description': 'Revenue, funnel, and experiment insights for the active account.',
  'analytics.exportCsv': 'Export CSV',
  'analytics.empty': 'No data for the selected filters.',
  'analytics.filters.range': 'Period',
  'analytics.filters.provider': 'Provider',
  'analytics.filters.granularity': 'Granularity',
  'analytics.filters.allProviders': 'All providers',
  'analytics.filters.daily': 'Daily',
  'analytics.filters.weekly': 'Weekly',
  'analytics.filters.range7d': 'Last 7 days',
  'analytics.filters.range30d': 'Last 30 days',
  'analytics.filters.range90d': 'Last 90 days',
  'analytics.filters.range12m': 'Last 12 months',
  'analytics.kpi.mrr': 'MRR',
  'analytics.kpi.arpu': 'ARPU',
  'analytics.kpi.churnRate': 'Churn rate',
  'analytics.kpi.conversionRate': 'Conversion rate',
  'analytics.kpi.activeUsers': 'Active users',
  'analytics.kpi.netRevenue': 'Net revenue',
  'analytics.charts.timeseriesTitle': 'Trend over time',
  'analytics.charts.timeseriesDescription': 'Revenue, active users, and conversions for the period.',
  'analytics.charts.metricRevenue': 'Revenue',
  'analytics.charts.metricUsers': 'Active users',
  'analytics.charts.metricConversions': 'Conversions',
  'analytics.charts.providerTitle': 'Provider comparison',
  'analytics.charts.providerDescription': 'Revenue and payments per billing provider.',
  'analytics.funnel.title': 'Checkout funnel',
  'analytics.funnel.description': 'How visitors move from plan selection to paid checkout.',
  'analytics.funnel.empty': 'No funnel data for the selected period.',
  'analytics.funnel.conversionSuffix': '% of previous step',
  'analytics.providers.tableTitle': 'Revenue by provider',
  'analytics.providers.caption': 'Revenue, payments, refunds, and share per provider',
  'analytics.providers.colProvider': 'Provider',
  'analytics.providers.colRevenue': 'Revenue',
  'analytics.providers.colPayments': 'Payments',
  'analytics.providers.colRefundRate': 'Refund rate',
  'analytics.providers.colShare': 'Share',
  'analytics.cohorts.title': 'Retention cohorts',
  'analytics.cohorts.description': 'Weekly retention for each signup cohort.',
  'analytics.cohorts.caption': 'Retention by weekly cohort',
  'analytics.cohorts.colCohort': 'Cohort',
  'analytics.cohorts.colSize': 'Size',
  'analytics.cohorts.w1': 'Week 1',
  'analytics.cohorts.w2': 'Week 2',
  'analytics.cohorts.w3': 'Week 3',
  'analytics.cohorts.w4': 'Week 4',
  'analytics.cohorts.empty': 'No cohorts for the selected period.',
  'analytics.experiments.title': 'Experiments',
  'analytics.experiments.description': 'Exposures and conversions per variant.',
  'analytics.experiments.empty': 'No experiments have run in this period.',
  'analytics.experiments.exposures': 'Exposures',
  'analytics.experiments.conversions': 'Conversions',
  'analytics.experiments.conversionRate': 'Conversion rate',
  'analytics.experiments.colVariant': 'Variant',
  'analytics.experiments.colExposures': 'Exposures',
  'analytics.experiments.colConversions': 'Conversions',
  'analytics.experiments.colRate': 'Rate',
  'analytics.experiments.statusDraft': 'Draft',
  'analytics.experiments.statusRunning': 'Running',
  'analytics.experiments.statusPaused': 'Paused',
  'analytics.experiments.statusCompleted': 'Completed',

  // Onboarding wizard
  'onboarding.title': 'Getting started',
  'onboarding.description': 'Four short steps to finish setting up your workspace.',
  'onboarding.stepOf': 'Step {current} of {total}',
  'onboarding.skip': 'Skip for now',
  'onboarding.back': 'Back',
  'onboarding.next': 'Next',
  'onboarding.saveAndContinue': 'Save and continue',
  'onboarding.finish': 'Finish setup',
  'onboarding.completedTitle': 'You are all set',
  'onboarding.completedDescription': 'Your workspace is ready. Jump back to the dashboard.',
  'onboarding.goToDashboard': 'Go to dashboard',
  'onboarding.steps.profileTitle': 'Your profile',
  'onboarding.steps.profileDescription': 'Confirm your name, e-mail, locale, and timezone.',
  'onboarding.steps.workspaceTitle': 'Your workspace',
  'onboarding.steps.workspaceDescription': 'Work solo or create an organization for your team.',
  'onboarding.steps.appearanceTitle': 'Your appearance',
  'onboarding.steps.appearanceDescription': 'Pick the color mode and theme you prefer.',
  'onboarding.steps.projectTitle': 'Your first project',
  'onboarding.steps.projectDescription': 'Create a project and invite your teammates.',
  'onboarding.profile.nameLabel': 'Name',
  'onboarding.profile.emailLabel': 'E-mail address',
  'onboarding.profile.localeLabel': 'Language',
  'onboarding.profile.timezoneLabel': 'Timezone',
  'onboarding.profile.saved': 'Profile saved.',
  'onboarding.workspace.personalHint':
    'You are using a personal workspace. Create an organization whenever you need to collaborate.',
  'onboarding.workspace.orgNameLabel': 'Organization name',
  'onboarding.workspace.orgNamePlaceholder': 'Acme Inc.',
  'onboarding.workspace.orgSlugLabel': 'Slug (optional)',
  'onboarding.workspace.orgSlugPlaceholder': 'acme-inc',
  'onboarding.workspace.createOrg': 'Create organization',
  'onboarding.workspace.hasOrgNotice': 'You already belong to {count} organization(s).',
  'onboarding.workspace.skipHint': 'You can create an organization later in settings.',
  'onboarding.appearance.modeLabel': 'Color mode',
  'onboarding.appearance.presetLabel': 'Theme preset',
  'onboarding.appearance.saveAppearance': 'Save appearance',
  'onboarding.appearance.saved': 'Appearance saved.',
  'onboarding.project.projectNameLabel': 'Project name',
  'onboarding.project.projectNamePlaceholder': 'Website redesign',
  'onboarding.project.projectDescLabel': 'Description (optional)',
  'onboarding.project.projectDescPlaceholder': 'Short summary of the scope',
  'onboarding.project.createProject': 'Create project',
  'onboarding.project.projectCreated': 'Project created.',
  'onboarding.project.projectCountHint': 'You already have {count} project(s).',
  'onboarding.project.inviteTitle': 'Invite your teammates',
  'onboarding.project.inviteEmailLabel': 'E-mail address',
  'onboarding.project.inviteRoleLabel': 'Role',
  'onboarding.project.sendInvite': 'Send invitation',
  'onboarding.project.inviteSent': 'Invitation sent.',
  'onboarding.project.inviteDisabledHint':
    'Create an organization to invite teammates.',

  ...adminEnMessages,
  ...publicEnMessages,
  ...checkoutEnMessages,
  ...mailEnMessages,
  ...shellPtrEnMessages,
  ...sidebarEnMessages,
  ...billingRcdEnMessages,
};

/**
 * Brazilian Portuguese (`pt-BR`) catalog. Uses natural phrasing with "você".
 */
export const ptBrMessages: Readonly<Record<string, string>> = {
  // Shell chrome
  'app.skipToContent': 'Pular para o conteúdo',
  'app.primaryNavigation': 'Navegação principal',
  'app.settingsNavigation': 'Navegação de configurações',
  'app.toggleNavigation': 'Abrir menu de navegação',
  'app.closeNavigation': 'Fechar menu de navegação',
  'app.dismiss': 'Dispensar',
  'app.close': 'Fechar',
  'app.loading': 'Carregando…',

  // Navigation
  'nav.home': 'Início',
  'nav.dashboard': 'Painel',
  'nav.settings': 'Configurações',
  'nav.profile': 'Perfil',
  'nav.security': 'Segurança',
  'nav.appearance': 'Aparência',
  'nav.organization': 'Organização',
  'nav.members': 'Membros',
  'nav.invitations': 'Convites',
  'nav.billing': 'Cobrança',
  'nav.plans': 'Planos',
  'nav.subscription': 'Assinatura',
  'nav.payments': 'Pagamentos',
  'nav.projects': 'Projetos',
  'nav.notifications': 'Notificações',
  'nav.storage': 'Armazenamento',
  'nav.privacy': 'Privacidade',
  'nav.connections': 'Conexões',
  'nav.apiKeys': 'Chaves de API',
  'nav.platformAdmin': 'Administração da Plataforma',
  'nav.admin.overview': 'Visão geral',
  'nav.admin.users': 'Usuários',
  'nav.admin.accounts': 'Contas',
  'nav.admin.billing': 'Cobrança',
  'nav.admin.flags': 'Feature flags',
  'nav.admin.audit': 'Auditoria',
  'nav.admin.jobs': 'Jobs',
  'nav.admin.leads': 'Leads',
  'nav.admin.mail': 'Templates de e-mail',
  'nav.signOut': 'Sair',
  'nav.group.workspace': 'Workspace',
  'nav.group.organization': 'Organização',
  'nav.group.billing': 'Cobrança',
  'nav.group.settings': 'Configurações',
  'nav.workspaceSettings': 'Configurações do workspace',

  // Common labels
  'common.language': 'Idioma',
  'common.theme': 'Tema',
  'common.theme.light': 'Claro',
  'common.theme.dark': 'Escuro',
  'common.theme.system': 'Sistema',
  'common.theme.toggle': 'Alternar tema',
  'common.theme.current': 'Tema: {theme}',
  'common.save': 'Salvar',
  'common.cancel': 'Cancelar',
  'common.confirm': 'Confirmar',
  'common.delete': 'Excluir',
  'common.edit': 'Editar',
  'common.search': 'Buscar',
  'common.empty': 'Nada por aqui ainda.',
  'common.previous': 'Anterior',
  'common.next': 'Próxima',
  'common.pageOf': 'Página {current} de {last}',
  'common.remove': 'Remover',
  'common.actions': 'Ações',

  // Theme presets
  'theme.preset.title': 'Tema de cores',
  'theme.preset.description':
    'Escolha uma paleta curada de superfícies e destaque. As alterações são aplicadas imediatamente.',
  'theme.preset.quickLabel': 'Paleta de cores',
  'theme.preset.modeLabel': 'Modo de cor',
  'theme.preset.modeDescription':
    'Escolha um tema claro, escuro ou que siga o sistema. As alterações são aplicadas imediatamente.',
  'theme.preset.default': 'Padrão',
  'theme.preset.defaultDesc': 'Slate e Índigo',
  'theme.preset.zinc': 'Zinc',
  'theme.preset.zincDesc': 'Monocromático neutro',
  'theme.preset.emerald': 'Esmeralda',
  'theme.preset.emeraldDesc': 'Destaque verde profundo',
  'theme.preset.amber': 'Âmbar',
  'theme.preset.amberDesc': 'Carvão quente e âmbar',
  'theme.preset.rose': 'Rosa',
  'theme.preset.roseDesc': 'Slate e rosa carmim',
  'theme.preset.customize': 'Todas as configurações de aparência',

  // Workspaces and accounts
  'workspace.label': 'Workspace',
  'workspace.switchLabel': 'Trocar workspace',
  'workspace.switcherAria': 'Workspace: {name}. Selecione para trocar.',
  'workspace.current': 'Atual',
  'workspace.personal': 'Pessoal',
  'workspace.organization': 'Organização',
  'workspace.createOrganization': 'Criar organização',
  'workspace.createOrgTitle': 'Criar organização',
  'workspace.createOrgDescription':
    'Configure um workspace compartilhado para colaborar com sua equipe.',
  'workspace.orgName': 'Nome da organização',
  'workspace.orgNamePlaceholder': 'Acme Ltda.',
  'workspace.orgSlug': 'Slug (opcional)',
  'workspace.orgSlugPlaceholder': 'acme-ltda',
  'workspace.orgSlugHint':
    'Usado em URLs. Deixe em branco para gerar a partir do nome.',
  'workspace.orgSubmit': 'Criar organização',
  'workspace.orgNameRequired': 'Informe o nome da organização.',

  // Legacy account keys and the user menu
  'account.switcherLabel': 'Trocar workspace',
  'account.current': 'Workspace atual',
  'account.switchTo': 'Trocar para {name}',
  'account.personal': 'Pessoal',
  'account.organization': 'Organização',
  'user.menuLabel': 'Menu da conta',
  'user.signedInAs': 'Conectado como {name}',
  'user.settings': 'Configurações',
  'user.profile': 'Perfil',
  'user.security': 'Segurança',
  'user.appearance': 'Aparência',
  'user.signOut': 'Sair',
  'user.emailUnverified': 'E-mail não verificado',

  // Flash messages
  'flash.info': 'Informação',
  'flash.success': 'Sucesso',
  'flash.warning': 'Atenção',
  'flash.error': 'Erro',

  // Welcome and error pages
  'welcome.title': 'Boas-vindas',
  'welcome.description': '{app} está pronto para uso.',
  'welcome.getStarted': 'Começar',
  'error.title': 'Algo deu errado',
  'error.status': 'Erro {status}',
  'error.notFound': 'A página que você procura não foi encontrada.',
  'error.forbidden': 'Você não tem permissão para visualizar esta página.',
  'error.goHome': 'Voltar ao início',
  'error.httpBadge': 'HTTP {status} · {label}',
  'error.requestedPath': 'Caminho solicitado',
  'error.goToDashboard': 'Ir para o Painel',
  'error.goBack': 'Voltar',
  'error.reload': 'Recarregar página',
  'error.signIn': 'Entrar',
  'error.401.label': 'Não autorizado',
  'error.401.title': 'Autenticação necessária',
  'error.401.description':
    'Sua sessão não existe ou expirou. Entre novamente para continuar.',
  'error.403.label': 'Acesso negado',
  'error.403.title': 'Acesso negado',
  'error.403.description':
    'Você não tem permissão para acessar esta página com o workspace ou a função atual.',
  'error.404.label': 'Não encontrado',
  'error.404.title': 'Página não encontrada',
  'error.404.description':
    'A página solicitada não foi encontrada. Ela pode ter sido movida ou removida.',
  'error.419.label': 'Página expirada',
  'error.419.title': 'Sua sessão expirou',
  'error.419.description':
    'Por segurança, esta página expirou após inatividade. Recarregue a página ou entre novamente.',
  'error.429.label': 'Muitas requisições',
  'error.429.title': 'Aguarde um instante',
  'error.429.description':
    'Você fez muitas requisições em pouco tempo. Aguarde um instante e tente novamente.',
  'error.500.label': 'Erro interno do servidor',
  'error.500.title': 'Algo deu errado do nosso lado',
  'error.500.description':
    'Um erro inesperado impediu a conclusão desta requisição. Tente recarregar a página.',
  'error.503.label': 'Serviço indisponível',
  'error.503.title': 'Temporariamente indisponível',
  'error.503.description':
    'O serviço está em manutenção ou temporariamente sobrecarregado. Tente novamente em instantes.',
  'error.generic.label': 'Erro',
  'error.generic.title': 'Algo deu errado',
  'error.generic.description':
    'Ocorreu um erro inesperado ao carregar esta página.',
  'error.details': 'Detalhes da requisição',

  // Dashboard
  'dashboard.welcome': 'Bem-vindo de volta, {name}',
  'dashboard.announcements': 'Comunicados',
  'dashboard.nextSteps': 'Próximos passos',
  'dashboard.action.billing': 'Ver planos',
  'dashboard.action.organization': 'Configurações do workspace',
  'dashboard.action.profile': 'Editar perfil',
  'dashboard.meta.slug': 'Slug',
  'dashboard.meta.kind': 'Tipo de conta',
  'dashboard.meta.role': 'Função',
  'dashboard.meta.modules': 'Módulos',

  // Authentication
  'auth.signIn': 'Entrar',
  'auth.signInTitle': 'Entre na sua conta',
  'auth.signInDescription': 'Informe seu e-mail e sua senha abaixo para entrar.',
  'auth.email': 'Endereço de e-mail',
  'auth.password': 'Senha',
  'auth.confirmPassword': 'Confirmar senha',
  'auth.rememberMe': 'Lembrar de mim',
  'auth.forgotPassword': 'Esqueceu sua senha?',
  'auth.noAccount': 'Não tem uma conta?',
  'auth.register': 'Criar conta',
  'auth.registerTitle': 'Crie sua conta',
  'auth.registerDescription': 'Preencha seus dados abaixo para criar sua conta.',
  'auth.haveAccount': 'Já tem uma conta?',
  'auth.name': 'Nome',
  'auth.forgotPasswordTitle': 'Esqueceu sua senha?',
  'auth.forgotPasswordDescription':
    'Informe seu endereço de e-mail e enviaremos um link para redefinir sua senha.',
  'auth.emailPasswordResetLink': 'Enviar link de redefinição',
  'auth.resetPasswordTitle': 'Redefinir sua senha',
  'auth.resetPasswordDescription': 'Informe sua nova senha abaixo.',
  'auth.newPassword': 'Nova senha',
  'auth.resetPassword': 'Redefinir senha',
  'auth.verifyEmailTitle': 'Verifique seu endereço de e-mail',
  'auth.verifyEmailDescription':
    'Antes de continuar, verifique seu endereço de e-mail clicando no link que acabamos de enviar.',
  'auth.resendVerification': 'Reenviar e-mail de verificação',
  'auth.verificationSent':
    'Um novo link de verificação foi enviado para o seu endereço de e-mail.',
  'auth.logout': 'Sair',
  'auth.orContinueWith': 'Ou continue com',
  'auth.continueWith': 'Continuar com {provider}',
  'auth.signInWithPasskey': 'Entrar com passkey',
  'auth.emailMagicLink': 'Enviar link de acesso por e-mail',
  'auth.magicLinkTitle': 'Confirmar acesso',
  'auth.magicLinkDescription': 'Clique no botão abaixo para concluir o acesso como {email}.',
  'auth.magicLinkConfirmDescription':
    'Clique no botão abaixo para concluir o acesso à sua conta.',
  'auth.magicLinkConfirm': 'Confirmar acesso',
  'auth.magicLinkExpires': 'Este link expira em {date}.',
  'auth.mfaTitle': 'Autenticação em duas etapas',
  'auth.mfaDescription':
    'Informe o código de 6 dígitos do seu aplicativo autenticador para continuar.',
  'auth.mfaCode': 'Código de autenticação',
  'auth.mfaRecoveryCode': 'Usar um código de recuperação',
  'auth.mfaVerify': 'Verificar',
  'auth.backToSignIn': 'Voltar para o login',
  'auth.status': 'Aviso',

  // Settings
  'settings.title': 'Configurações',
  'settings.profile.title': 'Perfil',
  'settings.profile.description': 'Atualize seu nome e endereço de e-mail.',
  'settings.security.title': 'Segurança',
  'settings.security.description':
    'Gerencie autenticação em duas etapas, passkeys e sessões ativas.',
  'settings.appearance.title': 'Aparência',
  'settings.appearance.description':
    'Escolha como a aplicação aparece e o idioma utilizado.',
  'settings.appearance.theme': 'Tema',
  'settings.appearance.language': 'Idioma',
  'settings.appearance.timezone': 'Fuso horário',
  'settings.appearance.localeSection': 'Idioma e fuso horário',
  'settings.appearance.localeDescription':
    'Essas configurações controlam como datas, números e moedas são formatados.',
  'settings.appearance.previewTitle': 'Pré-visualização',
  'settings.appearance.previewDescription':
    'Exemplo de formatação para o idioma e fuso horário ativos.',
  'settings.appearance.previewDate': 'Data',
  'settings.appearance.previewNumber': 'Número',
  'settings.appearance.previewCurrency': 'Moeda',
  'settings.appearance.updated': 'Preferências de aparência atualizadas.',
  'settings.profile.accountDetails': 'Detalhes da conta',
  'settings.profile.verifyEmailDescription':
    'Verifique seu endereço de e-mail para desbloquear todos os recursos da conta. Confira sua caixa de entrada para o link de verificação.',
  'settings.profile.emailDisabledHint':
    'O endereço de e-mail não pode ser alterado para esta conta.',
  'settings.profile.emailVerified': 'E-mail verificado',
  'settings.security.password.title': 'Atualizar senha',
  'settings.security.password.description':
    'Use uma senha longa e exclusiva que você não use em outros sites.',
  'settings.security.password.current': 'Senha atual',
  'settings.security.password.submit': 'Atualizar senha',
  'settings.security.totp.title': 'Autenticação em duas etapas',
  'settings.security.totp.description':
    'Exija um código temporário de uso único de um aplicativo autenticador ao entrar.',
  'settings.security.totp.statusEnabled': 'Ativada',
  'settings.security.totp.statusPending': 'Aguardando confirmação',
  'settings.security.totp.statusDisabled': 'Desativada',
  'settings.security.totp.qrAlt': 'Código QR de configuração do autenticador',
  'settings.security.totp.scan': 'Escaneie este código QR ou informe a chave secreta:',
  'settings.security.totp.startHint':
    'Inicie a configuração para gerar um novo segredo, adicione-o ao seu aplicativo autenticador e confirme o código de 6 dígitos abaixo.',
  'settings.security.totp.start': 'Iniciar configuração',
  'settings.security.totp.restart': 'Reiniciar configuração',
  'settings.security.totp.cancelSetup': 'Cancelar configuração',
  'settings.security.totp.codeLabel': 'Código de confirmação',
  'settings.security.totp.confirm': 'Confirmar e ativar',
  'settings.security.totp.disable': 'Desativar autenticação em duas etapas',
  'settings.security.totp.disableDialogTitle': 'Desativar autenticação em duas etapas',
  'settings.security.totp.disableDialogDescription':
    'Você não precisará mais informar um código de uso único ao entrar.',
  'settings.security.totp.disableDialogBody':
    'Os códigos de recuperação existentes deixarão de funcionar imediatamente.',
  'settings.security.totp.disableConfirm': 'Desativar',
  'settings.security.recoveryCodes.title': 'Códigos de recuperação',
  'settings.security.recoveryCodes.description':
    'Guarde estes códigos de recuperação em um lugar seguro. Cada código funciona uma vez e não será exibido novamente.',
  'settings.security.recoveryCodes.remaining': 'Códigos de recuperação restantes:',
  'settings.security.recoveryCodes.regenerate': 'Gerar novos códigos de recuperação',
  'settings.security.passkeys.title': 'Passkeys',
  'settings.security.passkeys.description':
    'Entre com uma passkey armazenada no seu dispositivo em vez de uma senha.',
  'settings.security.passkeys.empty': 'Nenhuma passkey registrada ainda.',
  'settings.security.passkeys.added': 'Adicionada em',
  'settings.security.passkeys.lastUsed': 'Último uso',
  'settings.security.passkeys.nameLabel': 'Nome da passkey',
  'settings.security.passkeys.namePlaceholder': 'ex.: Notebook do trabalho',
  'settings.security.passkeys.register': 'Registrar passkey',
  'settings.security.passkeys.thisPasskey': 'esta passkey',
  'settings.security.passkeys.removeDescription':
    'Remover “{name}” desconectará imediatamente a passkey de todos os dispositivos em que ela está registrada.',
  'settings.security.passkeys.removeDialogTitle': 'Remover passkey',
  'settings.security.passkeys.removeDialogBody':
    'Você pode registrar uma nova passkey depois nesta página.',
  'settings.security.passkeys.removeDialogConfirm': 'Remover passkey',
  'settings.security.social.title': 'Contas sociais conectadas',
  'settings.security.social.description':
    'Vincule ou desconecte provedores de login de terceiros para esta conta.',
  'settings.security.social.connected': 'Conectada',
  'settings.security.social.notConnected': 'Não conectada',
  'settings.security.social.connect': 'Conectar',
  'settings.security.social.disconnect': 'Desconectar',
  'settings.security.sessions.title': 'Sessões ativas',
  'settings.security.sessions.description':
    'Dispositivos conectados atualmente à sua conta. Revogue sessões que você não reconhece.',
  'settings.security.sessions.revokeOthers': 'Revogar outras sessões',
  'settings.security.sessions.ipAddress': 'Endereço IP',
  'settings.security.sessions.device': 'Dispositivo',
  'settings.security.sessions.lastActive': 'Última atividade',
  'settings.security.sessions.unknownDevice': 'Dispositivo desconhecido',
  'settings.security.sessions.current': 'Sessão atual',
  'settings.security.sessions.revoke': 'Revogar',
  'settings.security.sessions.thisDevice': 'Este dispositivo',
  'settings.security.errors.startTotp':
    'Não foi possível iniciar a configuração de dois fatores.',
  'settings.security.errors.confirmTotp':
    'Não foi possível confirmar a autenticação em duas etapas.',
  'settings.security.errors.invalidCode': 'Código de confirmação inválido.',
  'settings.security.errors.totpCodeRequired': 'Informe o código de 6 dígitos.',
  'settings.security.errors.disableTotp':
    'Não foi possível desativar a autenticação em duas etapas.',
  'settings.security.errors.regenerateRecoveryCodes':
    'Não foi possível gerar novos códigos de recuperação.',
  'settings.security.errors.passkeyNameRequired':
    'Informe um nome para esta passkey.',
  'settings.security.errors.passkeysUnsupported':
    'Passkeys não são compatíveis com este navegador.',
  'settings.security.errors.startPasskey':
    'Não foi possível iniciar o registro da passkey.',
  'settings.security.errors.passkeyCanceled':
    'O registro da passkey foi cancelado.',
  'settings.security.errors.registerPasskey':
    'Não foi possível registrar a passkey.',
  'settings.security.errors.passkeyFailed': 'Falha no registro da passkey.',
  'settings.security.errors.removePasskey':
    'Não foi possível remover a passkey.',
  'settings.security.errors.revokeSession': 'Não foi possível revogar a sessão.',
  'settings.security.errors.revokeOtherSessions':
    'Não foi possível revogar as outras sessões.',
  'settings.security.errors.unlinkProvider':
    'Não foi possível desvincular o provedor.',
  'settings.security.status.totpEnabled':
    'A autenticação em duas etapas foi ativada.',
  'settings.security.status.totpDisabled':
    'A autenticação em duas etapas foi desativada.',
  'settings.security.status.recoveryCodesRegenerated':
    'Códigos de recuperação gerados novamente.',
  'settings.security.status.passkeyRegistered': 'Passkey registrada.',
  'settings.security.status.passkeyRemoved': 'Passkey removida.',
  'settings.security.status.sessionRevoked': 'Sessão revogada.',
  'settings.security.status.otherSessionsRevoked': 'Outras sessões revogadas.',
  'settings.security.status.socialDisconnected': 'Provedor social desconectado.',

  // Organizations
  'org.settings.title': 'Configurações da organização',
  'org.settings.description': 'Gerencie o perfil da organização e a zona de perigo.',
  'org.members.title': 'Membros',
  'org.members.description': 'Pessoas com acesso a esta organização.',
  'org.invitations.title': 'Convites',
  'org.invitations.description': 'Convites pendentes para entrar nesta organização.',
  'org.role.owner': 'Proprietário',
  'org.role.admin': 'Administrador',
  'org.role.member': 'Membro',

  // Billing
  'billing.overview.title': 'Cobrança',
  'billing.overview.description':
    'Planos, status da assinatura, direitos e histórico de pagamentos.',
  'billing.plans.title': 'Planos',
  'billing.plans.description': 'Escolha um plano para esta conta.',
  'billing.subscription.title': 'Assinatura',
  'billing.subscription.description': 'Gerencie a assinatura atual e seus direitos.',
  'billing.payments.title': 'Pagamentos',
  'billing.payments.description': 'Histórico de pagamentos desta conta.',
  'billing.interval.one_time': 'Pagamento único',
  'billing.interval.weekly': 'Semanal',
  'billing.interval.monthly': 'Mensal',
  'billing.interval.quarterly': 'Trimestral',
  'billing.interval.semiannually': 'Semestral',
  'billing.interval.annually': 'Anual',
  'billing.provider.merchantOfRecord': 'Merchant of record',
  'billing.provider.polarBrazilNote':
    'O Polar.sh atua como Merchant of Record e cuida dos impostos. Repasses excluem o Brasil.',
  'billing.capability.noPrefix': 'Sem',
  'billing.capability.recurringCard': 'Cartão recorrente',
  'billing.capability.pixOneTime': 'Pix avulso',
  'billing.capability.pixAutomatico': 'Pix Automático',
  'billing.capability.pixManualRebilling': 'Recobrança manual Pix',
  'billing.capability.freeTrials': 'Testes gratuitos',
  'billing.capability.customerPortal': 'Portal do cliente',
  'billing.capability.partialRefunds': 'Reembolso parcial',
  'billing.capability.cancelAtPeriodEnd': 'Cancelar ao fim do período',
  'billing.capability.isMerchantOfRecord': 'Merchant of record',
  'billing.payments.provider': 'Provedor',
  'billing.subscription.cancelAction': 'Cancelar assinatura',
  'billing.subscription.cancelImmediatelyAction': 'Cancelar imediatamente',
  'billing.subscription.cancelDialogTitle': 'Cancelar assinatura',
  'billing.subscription.cancelImmediateTitle': 'Cancelar assinatura imediatamente',
  'billing.subscription.cancelPeriodEndDescription':
    'A assinatura permanece ativa até o fim do período de cobrança atual.',
  'billing.subscription.cancelImmediateDescription':
    'O acesso termina agora e a cobrança recorrente é interrompida imediatamente.',
  'billing.subscription.cancelTimingLegend': 'Momento do cancelamento',
  'billing.subscription.cancelAtPeriodEndOption': 'Ao fim do período de cobrança',
  'billing.subscription.cancelImmediatelyOption': 'Imediatamente',
  'billing.subscription.accessContinuesUntil': 'O acesso continua até {date}.',
  'billing.subscription.cancelImmediateWarning':
    'O cancelamento imediato entra em vigor agora e não pode ser desfeito. Você pode assinar novamente depois na página de planos.',
  'billing.subscription.cancelError':
    'Não foi possível cancelar a assinatura. Tente novamente.',
  'billing.subscription.portalError':
    'O portal do cliente está indisponível no momento. Tente novamente mais tarde.',
  'billing.plans.checkoutError':
    'Não foi possível iniciar o checkout. Tente novamente.',

  // Projects (replaceable sample module)
  'projects.title': 'Projetos',
  'projects.description': 'Gerencie projetos vinculados ao workspace ativo.',
  'projects.activeCount': '{count} ativos',
  'projects.totalCount': '{count} no total',
  'projects.sampleNote':
    'Módulo de exemplo substituível demonstrando CRUD com isolamento por tenant e RLS. Remova-o ao adicionar o primeiro domínio do seu produto.',
  'projects.create.title': 'Criar projeto',
  'projects.create.description': 'Adicione um novo projeto neste workspace.',
  'projects.create.submit': 'Criar',
  'projects.fields.name': 'Nome',
  'projects.fields.namePlaceholder': 'Redesign do site',
  'projects.fields.description': 'Descrição (opcional)',
  'projects.fields.descriptionPlaceholder': 'Resumo curto do escopo',
  'projects.list.title': 'Projetos do workspace',
  'projects.list.description': 'Os projetos mais recentes aparecem primeiro.',
  'projects.empty.title': 'Nenhum projeto ainda',
  'projects.empty.description':
    'Crie seu primeiro projeto acima para ver o isolamento por tenant em ação.',
  'projects.status.active': 'Ativo',
  'projects.status.archived': 'Arquivado',
  'projects.updatedAt': 'Atualizado em {date}',
  'projects.actions.archive': 'Arquivar',
  'projects.actions.restore': 'Restaurar',
  'projects.delete.title': 'Excluir projeto',
  'projects.delete.description': 'Excluir permanentemente “{name}” deste workspace?',
  'projects.delete.warning': 'Esta ação não pode ser desfeita.',
  'projects.delete.confirm': 'Excluir projeto',
  'projects.errors.toggle': 'Não foi possível atualizar o status do projeto.',
  'projects.errors.delete': 'Não foi possível excluir o projeto.',

  // Notifications
  'notifications.title': 'Notificações',
  'notifications.description': 'Alertas de atividade e atualizações do seu workspace ativo.',
  'notifications.unreadBadge': '{count} não lidas',
  'notifications.filters.all': 'Todas',
  'notifications.filters.unreadWithCount': 'Não lidas ({count})',
  'notifications.filters.category': 'Categoria',
  'notifications.filters.allCategories': 'Todas as categorias',
  'notifications.list.title': 'Caixa de entrada',
  'notifications.list.showing': 'Exibindo {count} notificações.',
  'notifications.empty.title': 'Nenhuma notificação encontrada',
  'notifications.empty.description': 'Você está em dia para os filtros selecionados.',
  'notifications.status.unread': 'Não lida',
  'notifications.status.read': 'Lida',
  'notifications.actions.markRead': 'Marcar como lida',
  'notifications.actions.markAllRead': 'Marcar todas como lidas',
  'notifications.actions.openLink': 'Abrir',
  'notifications.actions.loadMore': 'Próxima página',
  'notifications.errors.markRead': 'Não foi possível marcar a notificação como lida.',
  'notifications.errors.markAllRead': 'Não foi possível marcar as notificações como lidas.',
  'notifications.preferences.title': 'Preferências',
  'notifications.preferences.description':
    'Escolha quais canais entregam cada categoria de notificação.',
  'notifications.preferences.backToInbox': 'Voltar para a caixa de entrada',
  'notifications.preferences.saved': 'Preferência de notificação salva.',
  'notifications.preferences.readOnlyHint':
    'Você tem acesso somente leitura às preferências de notificação neste workspace.',
  'notifications.preferences.matrixTitle': 'Matriz de canais',
  'notifications.preferences.matrixDescription':
    'As alterações são salvas imediatamente ao alternar um controle.',
  'notifications.preferences.categoryColumn': 'Categoria',
  'notifications.preferences.empty': 'Nenhuma categoria ou canal configurado ainda.',
  'notifications.preferences.toggleAria': 'Alternar {channel} para {category}',
  'notifications.preferences.errors.save': 'Não foi possível salvar a preferência.',

  // Storage
  'storage.title': 'Armazenamento',
  'storage.description': 'Arquivos privados por tenant e downloads assinados.',
  'storage.meta.maxUpload': 'Máx. {size}',
  'storage.meta.signedTtl': 'TTL assinado {seconds}s',
  'storage.upload.title': 'Enviar arquivo',
  'storage.upload.description': 'Os arquivos são armazenados de forma privada. Tamanho máximo: {size}.',
  'storage.upload.fileLabel': 'Arquivo',
  'storage.upload.keyLabel': 'Chave do objeto',
  'storage.upload.keyPlaceholder': 'uploads/relatorio.pdf',
  'storage.upload.submit': 'Enviar',
  'storage.upload.uploading': 'Enviando…',
  'storage.list.title': 'Objetos armazenados',
  'storage.list.count': '{count} objetos listados.',
  'storage.filter.label': 'Filtro por prefixo',
  'storage.filter.placeholder': 'uploads/',
  'storage.filter.apply': 'Filtrar',
  'storage.empty.title': 'Nenhum objeto armazenado',
  'storage.empty.description': 'Envie um arquivo ou limpe o filtro por prefixo.',
  'storage.columns.object': 'Objeto',
  'storage.columns.type': 'Tipo',
  'storage.columns.size': 'Tamanho',
  'storage.columns.sha256': 'SHA-256',
  'storage.columns.created': 'Criado em',
  'storage.actions.download': 'Baixar',
  'storage.delete.title': 'Excluir arquivo',
  'storage.delete.description': 'Excluir permanentemente “{key}” do armazenamento?',
  'storage.delete.warning': 'URLs assinadas para este objeto deixarão de funcionar imediatamente.',
  'storage.delete.confirm': 'Excluir arquivo',
  'storage.status.uploaded': 'Arquivo enviado.',
  'storage.status.deleted': 'Arquivo excluído.',
  'storage.errors.fileRequired': 'Escolha um arquivo para enviar.',
  'storage.errors.keyRequired': 'Informe uma chave para o objeto.',
  'storage.errors.tooLarge': 'O arquivo excede o tamanho máximo de envio de {max}.',
  'storage.errors.upload': 'Não foi possível enviar o arquivo.',
  'storage.errors.list': 'Não foi possível carregar os objetos armazenados.',
  'storage.errors.download': 'Não foi possível gerar o link de download assinado.',
  'storage.errors.delete': 'Não foi possível excluir o arquivo.',

  // Privacy
  'privacy.title': 'Privacidade',
  'privacy.description':
    'Exporte seus dados, gerencie consentimentos e solicite exclusão.',
  'privacy.scope.label': 'Escopo',
  'privacy.scope.account': 'Workspace atual',
  'privacy.scope.global': 'Todos os workspaces (global)',
  'privacy.exports.title': 'Exportações de dados',
  'privacy.exports.description':
    'Gere uma exportação JSON sanitizada dos seus registros pessoais.',
  'privacy.exports.requestAction': 'Solicitar exportação',
  'privacy.exports.requesting': 'Gerando…',
  'privacy.exports.requested': 'Exportação de dados concluída.',
  'privacy.exports.downloadAction': 'Baixar',
  'privacy.exports.empty': 'Nenhuma exportação solicitada ainda.',
  'privacy.exports.columns.scope': 'Escopo',
  'privacy.exports.columns.status': 'Status',
  'privacy.exports.columns.size': 'Tamanho',
  'privacy.exports.columns.redacted': 'Campos ocultados',
  'privacy.exports.columns.created': 'Solicitado em',
  'privacy.exports.status.pending': 'Pendente',
  'privacy.exports.status.processing': 'Processando',
  'privacy.exports.status.completed': 'Concluída',
  'privacy.exports.status.failed': 'Falhou',
  'privacy.exports.status.expired': 'Expirada',
  'privacy.consents.title': 'Consentimentos',
  'privacy.consents.description': 'Registre ou revogue consentimentos explícitos de privacidade.',
  'privacy.consents.purposeLabel': 'Finalidade',
  'privacy.consents.purposePlaceholder': 'marketing_email',
  'privacy.consents.versionLabel': 'Versão da política',
  'privacy.consents.grantAction': 'Conceder consentimento',
  'privacy.consents.withdrawAction': 'Revogar',
  'privacy.consents.granted': 'Consentimento registrado.',
  'privacy.consents.withdrawn': 'Consentimento revogado.',
  'privacy.consents.empty': 'Nenhum registro de consentimento ainda.',
  'privacy.consents.columns.purpose': 'Finalidade',
  'privacy.consents.columns.version': 'Versão',
  'privacy.consents.columns.status': 'Status',
  'privacy.consents.columns.grantedAt': 'Concedido em',
  'privacy.consents.status.granted': 'Concedido',
  'privacy.consents.status.withdrawn': 'Revogado',
  'privacy.deletion.title': 'Exclusão e anonimização',
  'privacy.deletion.description':
    'Solicite a remoção ou anonimização dos seus dados pessoais.',
  'privacy.deletion.disabledNote':
    'A autoexclusão está desativada neste ambiente. Entre em contato com o suporte para enviar uma solicitação.',
  'privacy.deletion.modeLabel': 'Modo',
  'privacy.deletion.mode.delete': 'Excluir dados',
  'privacy.deletion.mode.anonymize': 'Anonimizar no local',
  'privacy.deletion.status.pending': 'Pendente',
  'privacy.deletion.status.processing': 'Processando',
  'privacy.deletion.status.completed': 'Concluída',
  'privacy.deletion.status.retained': 'Retida',
  'privacy.deletion.status.blocked_sole_owner': 'Bloqueada (proprietário único)',
  'privacy.deletion.status.failed': 'Falhou',
  'privacy.deletion.reasonLabel': 'Motivo (opcional)',
  'privacy.deletion.reasonPlaceholder': 'Observação opcional para a auditoria',
  'privacy.deletion.requestAction': 'Solicitar exclusão',
  'privacy.deletion.requested': 'Solicitação de exclusão registrada.',
  'privacy.deletion.dialogTitle': 'Confirmar exclusão de privacidade',
  'privacy.deletion.dialogDescription': 'Modo: {mode} · Escopo: {scope}.',
  'privacy.deletion.dialogWarning':
    'Esta ação pode remover ou anonimizar seus registros permanentemente. Proprietários únicos de organizações com membros ativos precisam transferir a propriedade primeiro.',
  'privacy.deletion.confirmAction': 'Enviar solicitação',
  'privacy.deletion.blockedTitle': 'Exclusão bloqueada pela regra de proprietário único',
  'privacy.deletion.blockedDescription':
    'Transfira a propriedade ou exclua as organizações abaixo antes de tentar novamente.',
  'privacy.deletion.blockMembers': '{count} outros membros',
  'privacy.deletion.historyTitle': 'Histórico de solicitações',
  'privacy.deletion.columns.mode': 'Modo',
  'privacy.deletion.columns.scope': 'Escopo',
  'privacy.deletion.columns.status': 'Status',
  'privacy.deletion.columns.created': 'Solicitado em',
  'privacy.errors.export': 'Não foi possível criar a exportação de dados.',
  'privacy.errors.downloadExport':
    'Não foi possível gerar o link de download desta exportação.',
  'privacy.errors.consentFields': 'Informe a finalidade e a versão da política.',
  'privacy.errors.consentSave': 'Não foi possível registrar o consentimento.',
  'privacy.errors.consentWithdraw': 'Não foi possível revogar o consentimento.',
  'privacy.errors.deletion': 'Não foi possível enviar a solicitação de exclusão.',

  // OAuth Connections
  'connections.title': 'Conexões',
  'connections.description': 'Gerencie integrações OAuth externas deste workspace.',
  'connections.status.active': 'Ativa',
  'connections.status.expired': 'Expirada',
  'connections.status.revoked': 'Revogada',
  'connections.status.error': 'Erro',
  'connections.providers.title': 'Provedores disponíveis',
  'connections.providers.description':
    'Autorize serviços de terceiros sem expor tokens ao navegador.',
  'connections.providers.empty': 'Nenhum provedor OAuth externo configurado.',
  'connections.providers.connected': 'Conectado',
  'connections.providers.notConnected': 'Não conectado',
  'connections.providers.defaultScopes': 'Escopos padrão',
  'connections.providers.connect': 'Conectar',
  'connections.providers.reconnect': 'Reconectar',
  'connections.list.title': 'Contas conectadas',
  'connections.list.description': 'Apenas metadados — os tokens criptografados ficam no servidor.',
  'connections.list.empty': 'Nenhuma conta conectada ainda.',
  'connections.columns.provider': 'Provedor',
  'connections.columns.account': 'Conta',
  'connections.columns.status': 'Status',
  'connections.columns.scopes': 'Escopos',
  'connections.columns.expires': 'Expira em',
  'connections.actions.refresh': 'Atualizar',
  'connections.actions.revoke': 'Revogar',
  'connections.revoke.title': 'Revogar conexão',
  'connections.revoke.description': 'Desconectar {provider} deste workspace?',
  'connections.revoke.warning':
    'Os tokens serão revogados e as integrações que usam este vínculo deixarão de funcionar.',
  'connections.errors.authorize': 'Não foi possível iniciar o fluxo de autorização OAuth.',
  'connections.errors.refresh': 'Não foi possível atualizar o token da conexão.',
  'connections.errors.revoke': 'Não foi possível revogar a conexão.',

  // API Keys
  'apiKeys.title': 'Chaves de API',
  'apiKeys.description':
    'Emita chaves de API com escopo restrito para acesso programático a este workspace.',
  'apiKeys.env.live': 'Produção',
  'apiKeys.env.test': 'Teste',
  'apiKeys.actions.create': 'Criar chave de API',
  'apiKeys.actions.creating': 'Criando…',
  'apiKeys.actions.revoke': 'Revogar',
  'apiKeys.reveal.title': 'Chave de API criada: {name}',
  'apiKeys.reveal.warning':
    'Este segredo é exibido uma única vez. Copie e guarde-o em segurança agora — você não poderá vê-lo novamente.',
  'apiKeys.reveal.copy': 'Copiar chave',
  'apiKeys.reveal.copied': 'Copiada',
  'apiKeys.list.title': 'Chaves do workspace',
  'apiKeys.list.description': 'Limite máximo por chave: {max} requisições/minuto.',
  'apiKeys.empty.title': 'Nenhuma chave de API ainda',
  'apiKeys.empty.description':
    'Crie uma chave de API com escopo restrito para integrar com serviços externos.',
  'apiKeys.columns.name': 'Nome',
  'apiKeys.columns.prefix': 'Prefixo',
  'apiKeys.columns.scopes': 'Escopos',
  'apiKeys.columns.rateLimit': 'Limite',
  'apiKeys.columns.lastUsed': 'Último uso',
  'apiKeys.columns.status': 'Status',
  'apiKeys.status.active': 'Ativa',
  'apiKeys.status.expired': 'Expirada',
  'apiKeys.status.revoked': 'Revogada',
  'apiKeys.create.title': 'Criar chave de API',
  'apiKeys.create.description': 'Conceda apenas os escopos de que esta integração precisa.',
  'apiKeys.fields.name': 'Nome',
  'apiKeys.fields.namePlaceholder': 'Token de deploy de CI',
  'apiKeys.fields.environment': 'Ambiente',
  'apiKeys.fields.rateLimit': 'Limite (req/min)',
  'apiKeys.fields.expiresAt': 'Expira em (opcional)',
  'apiKeys.fields.scopes': 'Escopos',
  'apiKeys.fields.noScopes': 'Nenhum escopo atribuível está disponível para a sua função.',
  'apiKeys.revoke.title': 'Revogar chave de API',
  'apiKeys.revoke.description': 'Revogar “{name}” imediatamente?',
  'apiKeys.revoke.warning': 'Qualquer cliente usando esta chave receberá erros 401 imediatamente.',
  'apiKeys.errors.nameRequired': 'Informe um nome para a chave de API.',
  'apiKeys.errors.scopesRequired': 'Selecione pelo menos um escopo.',
  'apiKeys.errors.rateLimitRange': 'O limite deve ser um inteiro entre 1 e {max}.',
  'apiKeys.errors.invalidExpiry': 'Informe uma data de expiração válida.',
  'apiKeys.errors.create': 'Não foi possível criar a chave de API.',
  'apiKeys.errors.revoke': 'Não foi possível revogar a chave de API.',

  // Navigation (v1.1)
  'nav.analytics': 'Análises',
  'nav.onboarding': 'Primeiros passos',

  // Validation and password UX
  'validation.emailRequired': 'Informe seu e-mail.',
  'validation.emailInvalid': 'Informe um e-mail válido.',
  'validation.emailValid': 'O e-mail parece correto.',
  'validation.nameRequired': 'Informe seu nome.',
  'validation.passwordRequired': 'Informe sua senha.',
  'validation.currentPasswordRequired': 'Informe sua senha atual.',
  'validation.confirmPasswordRequired': 'Confirme sua nova senha.',
  'validation.passwordStrength.label': 'Força da senha',
  'validation.passwordStrength.weak': 'Fraca',
  'validation.passwordStrength.fair': 'Razoável',
  'validation.passwordStrength.good': 'Boa',
  'validation.passwordStrength.strong': 'Forte',
  'validation.passwordRules.minLength': 'Pelo menos 8 caracteres',
  'validation.passwordRules.uppercase': 'Uma letra maiúscula',
  'validation.passwordRules.lowercase': 'Uma letra minúscula',
  'validation.passwordRules.numberOrSymbol': 'Um número ou símbolo',
  'validation.passwordMatch': 'As senhas coincidem',
  'validation.passwordMismatch': 'As senhas não coincidem',
  'validation.showPassword': 'Mostrar senha',
  'validation.hidePassword': 'Ocultar senha',
  'validation.emailFormatHint': 'Use o formato nome@exemplo.com.',
  'validation.fixErrors': 'Corrija os campos destacados para continuar.',

  // Authentication gaps
  'auth.accountModeNote.personal_only': 'Este workspace atende apenas contas pessoais.',
  'auth.accountModeNote.organizations_only': 'Este workspace exige uma conta de organização.',
  'auth.accountModeNote.both': 'Entre com uma conta pessoal ou com uma organização.',
  'auth.emailVerificationRequiredNote': 'Confirme seu e-mail para liberar todos os recursos.',
  'auth.magicLinkSentNotice': 'Enviamos um link de acesso para o seu e-mail.',
  'auth.passkeyUnsupported': 'Este navegador não oferece suporte a passkeys.',
  'auth.passkeyStartError': 'Não foi possível iniciar o acesso com passkey. Tente novamente.',
  'auth.passkeyCanceled': 'O acesso com passkey foi cancelado.',
  'auth.passkeyFailed': 'O acesso com passkey falhou. Tente outro método.',
  'auth.resetLinkProblemTitle': 'Este link de redefinição não é válido',
  'auth.verifyEmailVerifiedTitle': 'E-mail confirmado',
  'auth.verifyEmailVerifiedDescription':
    'Seu e-mail está confirmado. Você pode continuar usando sua conta.',
  'auth.verifyEmailResendError':
    'Não foi possível reenviar o e-mail de confirmação. Tente novamente.',
  'auth.mfaRecoveryCodeLabel': 'Código de recuperação',
  'auth.mfaUseAuthenticatorCode': 'Usar um código do autenticador',

  // Welcome page status panel
  'welcome.quickStatus': 'Status rápido',
  'welcome.session': 'Sessão',
  'welcome.signedIn': 'Conectado',
  'welcome.notSignedIn': 'Desconectado',
  'welcome.accountMode': 'Modo de conta',
  'welcome.accountMode.personal_only': 'Contas pessoais',
  'welcome.accountMode.organizations_only': 'Apenas organizações',
  'welcome.accountMode.both': 'Contas pessoais e organizações',
  'welcome.installedModules': 'Módulos instalados',
  'welcome.authUnavailable': 'O acesso não está disponível nesta implantação.',

  // Billing common vocabulary
  'billing.common.provider': 'Provedor',
  'billing.common.free': 'Grátis',
  'billing.common.currentPlan': 'Plano atual',
  'billing.common.included': 'Incluído',
  'billing.common.unavailable': 'Indisponível',
  'billing.common.none': 'Nenhum',
  'billing.common.card': 'Cartão',
  'billing.common.pixAutomatico': 'Pix Automático',
  'billing.common.pixManual': 'Pix manual',
  'billing.common.boleto': 'Boleto',
  'billing.common.other': 'Outro',
  'billing.provider.stripe': 'Stripe',
  'billing.provider.polar': 'Polar.sh',
  'billing.provider.abacate_pay': 'Abacate Pay',
  'billing.provider.woovi': 'Woovi',
  'billing.taxIdPolicy.required': 'Documento fiscal obrigatório',
  'billing.taxIdPolicy.optional': 'Documento fiscal opcional',
  'billing.taxIdPolicy.prohibited': 'Documento fiscal não coletado',
  'billing.taxIdType.cpf': 'CPF',
  'billing.taxIdType.cnpj': 'CNPJ',

  // Billing overview
  'billing.overview.noProvider': 'Nenhum provedor de cobrança está configurado ainda.',
  'billing.overview.summaryAria': 'Resumo da cobrança',
  'billing.overview.viewPlans': 'Ver planos',
  'billing.overview.manageSubscription': 'Gerenciar assinatura',
  'billing.overview.activeEntitlements': 'Benefícios ativos',
  'billing.overview.inspectEntitlements': 'Ver benefícios',
  'billing.overview.viewPayments': 'Ver pagamentos',
  'billing.overview.configuredProviders': 'Provedores configurados',
  'billing.overview.configuredProvidersDescription':
    'Provedores com credenciais neste ambiente.',
  'billing.overview.noAdaptersActive': 'Nenhum adaptador de provedor está ativo.',

  // Billing plans and checkout
  'billing.plans.noProviderNotice':
    'Configure as credenciais de um provedor de cobrança no .env para ativar o checkout ao vivo.',
  'billing.plans.noProviderCheckoutHint':
    'O checkout fica desativado até que um provedor de cobrança seja configurado.',
  'billing.plans.providerDescription': 'O checkout para {country} é processado por este provedor.',
  'billing.plans.selectProviderLabel': 'Provedor de pagamento',
  'billing.plans.selectProviderPlaceholder': 'Selecione um provedor',
  'billing.plans.paymentMethodsCount': '{count} formas de pagamento',
  'billing.plans.notAvailableFromProvider': 'Indisponível neste provedor',
  'billing.plans.choosePlan': 'Escolher plano',
  'billing.plans.checkoutDisabledNoProvider': 'Checkout desativado: nenhum provedor configurado.',
  'billing.plans.pixAutoBadge': 'Pix Automático',
  'billing.plans.experimentBadge': 'Teste A/B: {variant}',
  'billing.plans.ctaControl': 'Assinar Pro',
  'billing.plans.ctaVariantA': 'Começar agora com Pro',
  'billing.plans.checkoutTitle': 'Checkout · {plan}',
  'billing.plans.checkoutTitleDefault': 'Conclua sua assinatura',
  'billing.plans.checkoutDescription':
    'Revise o plano e os dados de pagamento antes de confirmar.',
  'billing.plans.paymentMethodLabel': 'Forma de pagamento',
  'billing.plans.paymentMethodPlaceholder': 'Selecione uma forma de pagamento',
  'billing.plans.nameOptional': 'Nome no cartão (opcional)',
  'billing.plans.taxDetailsLegend': 'Dados fiscais',
  'billing.plans.taxDetailsRequiredHint': 'Este provedor exige um documento fiscal.',
  'billing.plans.taxDetailsOptionalHint':
    'Informar o documento fiscal agiliza a aprovação da nota.',
  'billing.plans.taxIdTypeLabel': 'Tipo de documento',
  'billing.plans.taxIdLabel': 'Documento fiscal',
  'billing.plans.phoneLabel': 'Telefone',
  'billing.plans.countryLabel': 'País',
  'billing.plans.continueToPayment': 'Continuar para o pagamento',

  // Billing subscription
  'billing.subscription.status.incomplete': 'Incompleta',
  'billing.subscription.status.awaiting_mandate': 'Aguardando autorização',
  'billing.subscription.status.trialing': 'Em teste',
  'billing.subscription.status.active': 'Ativa',
  'billing.subscription.status.past_due': 'Em atraso',
  'billing.subscription.status.paused': 'Pausada',
  'billing.subscription.status.canceled': 'Cancelada',
  'billing.subscription.status.expired': 'Expirada',
  'billing.subscription.source.subscription': 'Assinatura',
  'billing.subscription.source.one_time_payment': 'Pagamento único',
  'billing.subscription.source.manual_grant': 'Concessão manual',
  'billing.subscription.source.free_tier': 'Plano gratuito',
  'billing.subscription.noActiveTitle': 'Nenhuma assinatura ativa',
  'billing.subscription.noActiveDescription':
    'Escolha um plano para liberar os recursos pagos desta conta.',
  'billing.subscription.defaultName': 'Assinatura',
  'billing.subscription.endsAtPeriodEnd': 'Cancela no fim do período de cobrança',
  'billing.subscription.startDate': 'Início',
  'billing.subscription.currentPeriodEnd': 'Fim do período atual',
  'billing.subscription.trialEnds': 'Fim do teste',
  'billing.subscription.canceledAt': 'Cancelada em',
  'billing.subscription.customerPortal': 'Portal do cliente',
  'billing.subscription.noSelfService':
    'Este provedor não oferece gestão de assinatura em autoatendimento.',
  'billing.subscription.entitlementsTitle': 'Benefícios',
  'billing.subscription.entitlementsDescription':
    'Recursos concedidos por esta assinatura, de todas as origens.',
  'billing.subscription.entitlementsCaption': 'Benefícios ativos',
  'billing.subscription.colFeature': 'Recurso',
  'billing.subscription.colSource': 'Origem',
  'billing.subscription.colGranted': 'Concedido',
  'billing.subscription.colExpires': 'Expira',
  'billing.subscription.colRevoked': 'Revogado',
  'billing.subscription.stateActive': 'Ativo',
  'billing.subscription.stateRevoked': 'Revogado',
  'billing.subscription.stateExpired': 'Expirado',

  // Billing payments
  'billing.payments.historyTitle': 'Histórico de pagamentos',
  'billing.payments.historyDescription':
    '{count} pagamentos registrados para {country} em {env}.',
  'billing.payments.emptyTitle': 'Nenhum pagamento ainda',
  'billing.payments.emptyDescription': 'Pagamentos concluídos e pendentes aparecem aqui.',
  'billing.payments.caption': 'Pagamentos',
  'billing.payments.colPayment': 'Pagamento',
  'billing.payments.colKind': 'Tipo',
  'billing.payments.colStatus': 'Status',
  'billing.payments.colAmount': 'Valor',
  'billing.payments.colRefunded': 'Reembolsado',
  'billing.payments.colPaid': 'Pago em',
  'billing.payments.colExpires': 'Expira em',
  'billing.payments.kind.one_time': 'Pagamento único',
  'billing.payments.kind.subscription_cycle': 'Ciclo da assinatura',
  'billing.payments.kind.refund': 'Reembolso',
  'billing.payments.status.pending': 'Pendente',
  'billing.payments.status.processing': 'Processando',
  'billing.payments.status.succeeded': 'Concluído',
  'billing.payments.status.failed': 'Falhou',
  'billing.payments.status.expired': 'Expirado',
  'billing.payments.status.refund_pending': 'Reembolso pendente',
  'billing.payments.status.refunded': 'Reembolsado',
  'billing.payments.status.partially_refunded': 'Parcialmente reembolsado',
  'billing.payments.status.disputed': 'Em disputa',

  // Organization settings
  'org.settings.profileTitle': 'Perfil da organização',
  'org.settings.slugLabel': 'Slug',
  'org.settings.slugHint': 'Usado nas URLs. Letras minúsculas, números e hífens.',
  'org.settings.cannotUpdate': 'Você não tem permissão para atualizar esta organização.',
  'org.settings.dangerZoneTitle': 'Zona de risco',
  'org.settings.dangerZoneDescription':
    'Ações irreversíveis que afetam esta organização e todos os seus membros.',
  'org.settings.deleteWarning':
    'Excluir {name} remove todos os projetos, membros e convites.',
  'org.settings.cannotDelete': 'Você não tem permissão para excluir esta organização.',
  'org.settings.deleteDialogTitle': 'Excluir organização',
  'org.settings.deleteDialogDescription':
    'Esta ação não pode ser desfeita. Digite o nome da organização para confirmar.',
  'org.settings.deleteDialogBody':
    'Todos os projetos, membros e convites serão removidos definitivamente.',
  'org.settings.deleteError': 'Não foi possível excluir a organização. Tente novamente.',
  'org.settings.accountMode.personal_only': 'Apenas contas pessoais',
  'org.settings.accountMode.organizations_only': 'Apenas organizações',
  'org.settings.accountMode.both': 'Contas pessoais e organizações',

  // Organization members
  'org.members.updateError':
    'Não foi possível atualizar a função do membro. Tente novamente.',
  'org.members.caption': 'Membros da organização',
  'org.members.colRole': 'Função',
  'org.members.colJoined': 'Entrou em',
  'org.members.colActions': 'Ações',
  'org.members.roleAria': 'Função de {name}',
  'org.members.removeAction': 'Remover',
  'org.members.removeDialogTitle': 'Remover membro',
  'org.members.removeDialogDescription':
    'A pessoa perde o acesso a esta organização imediatamente.',
  'org.members.removeDialogBody': 'Remover {name} ({email}) de {org}?',
  'org.members.removeError': 'Não foi possível remover o membro. Tente novamente.',

  // Organization invitations
  'org.invitations.inviteTitle': 'Convidar pessoas',
  'org.invitations.inviteDescription': 'Envie um convite para entrar em {org}.',
  'org.invitations.roleLabel': 'Função',
  'org.invitations.sendAction': 'Enviar convite',
  'org.invitations.listTitle': 'Convites pendentes',
  'org.invitations.listDescription': '{pending} de {total} convites ainda estão pendentes.',
  'org.invitations.emptyTitle': 'Nenhum convite ainda',
  'org.invitations.emptyCanInvite': 'Convide sua equipe usando o formulário acima.',
  'org.invitations.emptyReadOnly': 'Você tem acesso somente leitura aos convites.',
  'org.invitations.caption': 'Convites',
  'org.invitations.colRole': 'Função',
  'org.invitations.colStatus': 'Status',
  'org.invitations.colExpires': 'Expira em',
  'org.invitations.colActions': 'Ações',
  'org.invitations.status.pending': 'Pendente',
  'org.invitations.status.accepted': 'Aceito',
  'org.invitations.status.revoked': 'Revogado',
  'org.invitations.status.expired': 'Expirado',
  'org.invitations.revokeAction': 'Revogar',
  'org.invitations.revokeDialogTitle': 'Revogar convite',
  'org.invitations.revokeDialogDescription':
    'O link do convite deixa de funcionar imediatamente.',
  'org.invitations.revokeDialogBody': 'Revogar o convite enviado para {email}?',
  'org.invitations.revokeDialogBodyFallback': 'Revogar {count} convites selecionados?',
  'org.invitations.revokeError': 'Não foi possível revogar o convite. Tente novamente.',

  // Live notification toast and simulator
  'notifications.toast.regionLabel': 'Notificações ao vivo',
  'notifications.toast.newTitle': 'Nova notificação',
  'notifications.toast.open': 'Abrir notificação',
  'notifications.toast.dismiss': 'Dispensar notificação',
  'notifications.simulator.title': 'Testar notificações ao vivo',
  'notifications.simulator.description':
    'Crie uma notificação para ver o badge e o toast ao vivo atualizarem sem sair desta página.',
  'notifications.simulator.categoryLabel': 'Categoria',
  'notifications.simulator.kindLabel': 'Tipo',
  'notifications.simulator.sendNow': 'Enviar notificação agora',
  'notifications.simulator.sendDelayed': 'Enviar em 3 segundos',
  'notifications.simulator.sending': 'Enviando…',
  'notifications.simulator.scheduledHint':
    'Agendada. Navegue para outra página para ver o toast aparecer lá.',
  'notifications.simulator.sentSuccess': 'Notificação de teste enviada.',
  'notifications.simulator.sendError':
    'Não foi possível enviar a notificação de teste. Tente novamente.',
  'notifications.simulator.kind.info': 'Informação',
  'notifications.simulator.kind.success': 'Sucesso',
  'notifications.simulator.kind.warning': 'Aviso',
  'notifications.simulator.kind.billing': 'Cobrança',
  'notifications.simulator.category.system': 'Sistema',
  'notifications.simulator.category.billing': 'Cobrança',
  'notifications.simulator.category.security': 'Segurança',
  'notifications.simulator.category.team': 'Equipe',

  // Dashboard metrics
  'dashboard.range.label': 'Período',
  'dashboard.range.7d': 'Últimos 7 dias',
  'dashboard.range.30d': 'Últimos 30 dias',
  'dashboard.range.90d': 'Últimos 90 dias',
  'dashboard.personal.settingsTitle': 'Configurações pessoais',
  'dashboard.personal.settingsDescription':
    'Atualize seu perfil, aparência e preferências de segurança.',
  'dashboard.personal.actionProfile': 'Editar perfil',
  'dashboard.onboarding.title': 'Conclua a configuração do seu workspace',
  'dashboard.onboarding.description':
    'Alguns passos curtos liberam tudo o que este workspace oferece.',
  'dashboard.onboarding.progress': '{done} de {total} etapas concluídas',
  'dashboard.onboarding.cta': 'Continuar configuração',
  'dashboard.onboarding.dismiss': 'Dispensar checklist',
  'dashboard.onboarding.reopen': 'Mostrar checklist',
  'dashboard.onboarding.steps.profile': 'Conclua seu perfil',
  'dashboard.onboarding.steps.workspace': 'Configure seu workspace',
  'dashboard.onboarding.steps.appearance': 'Escolha sua aparência',
  'dashboard.onboarding.steps.project': 'Crie seu primeiro projeto',
  'dashboard.kpi.mrr': 'MRR',
  'dashboard.kpi.activeProjects': 'Projetos ativos',
  'dashboard.kpi.projectsOfTotal': '{total} no total',
  'dashboard.kpi.members': 'Membros',
  'dashboard.kpi.storage': '{size} usados',
  'dashboard.kpi.storageObjects': '{count} objetos',
  'dashboard.kpi.unreadNotifications': 'Notificações não lidas',
  'dashboard.kpi.apiKeys': 'Chaves de API',
  'dashboard.charts.revenueTitle': 'Receita e atividade',
  'dashboard.charts.revenueDescription':
    'Receita e eventos registrados no período selecionado.',
  'dashboard.charts.revenueSeriesLabel': 'Receita',
  'dashboard.charts.eventsSeriesLabel': 'Eventos',
  'dashboard.charts.providerTitle': 'Receita por provedor',
  'dashboard.charts.providerDescription': 'Participação da receita por provedor de cobrança.',
  'dashboard.charts.empty': 'Nenhum dado para o período selecionado.',
  'dashboard.flags.onTitle': 'Insights de coorte ativados',
  'dashboard.flags.onDescription':
    'O card de retenção e conversão está visível para esta conta.',
  'dashboard.flags.offTitle': 'Insights de coorte desativados',
  'dashboard.flags.offDescription':
    'Ative a flag de insights do painel para mostrar retenção e conversão.',
  'dashboard.flags.retentionLabel': 'Retenção da coorte',
  'dashboard.flags.conversionLabel': 'Taxa de conversão',
  'dashboard.flags.experimentsLabel': 'Experimentos ativos',
  'dashboard.flags.manageLink': 'Gerenciar flags',
  'dashboard.flags.badgeOn': 'Ativada',
  'dashboard.flags.badgeOff': 'Desativada',
  'dashboard.recentProjects.title': 'Projetos recentes',
  'dashboard.recentProjects.description': 'Os projetos atualizados mais recentemente.',
  'dashboard.recentProjects.viewAll': 'Ver todos os projetos',
  'dashboard.recentProjects.empty': 'Nenhum projeto ainda.',
  'dashboard.recentProjects.statusActive': 'Ativo',
  'dashboard.recentProjects.statusArchived': 'Arquivado',

  // Analytics
  'analytics.title': 'Análises',
  'analytics.description': 'Insights de receita, funil e experimentos da conta ativa.',
  'analytics.exportCsv': 'Exportar CSV',
  'analytics.empty': 'Nenhum dado para os filtros selecionados.',
  'analytics.filters.range': 'Período',
  'analytics.filters.provider': 'Provedor',
  'analytics.filters.granularity': 'Granularidade',
  'analytics.filters.allProviders': 'Todos os provedores',
  'analytics.filters.daily': 'Diário',
  'analytics.filters.weekly': 'Semanal',
  'analytics.filters.range7d': 'Últimos 7 dias',
  'analytics.filters.range30d': 'Últimos 30 dias',
  'analytics.filters.range90d': 'Últimos 90 dias',
  'analytics.filters.range12m': 'Últimos 12 meses',
  'analytics.kpi.mrr': 'MRR',
  'analytics.kpi.arpu': 'ARPU',
  'analytics.kpi.churnRate': 'Taxa de cancelamento',
  'analytics.kpi.conversionRate': 'Taxa de conversão',
  'analytics.kpi.activeUsers': 'Usuários ativos',
  'analytics.kpi.netRevenue': 'Receita líquida',
  'analytics.charts.timeseriesTitle': 'Evolução no período',
  'analytics.charts.timeseriesDescription':
    'Receita, usuários ativos e conversões no período.',
  'analytics.charts.metricRevenue': 'Receita',
  'analytics.charts.metricUsers': 'Usuários ativos',
  'analytics.charts.metricConversions': 'Conversões',
  'analytics.charts.providerTitle': 'Comparativo por provedor',
  'analytics.charts.providerDescription': 'Receita e pagamentos por provedor de cobrança.',
  'analytics.funnel.title': 'Funil de checkout',
  'analytics.funnel.description':
    'Como os visitantes avançam da escolha do plano até o checkout pago.',
  'analytics.funnel.empty': 'Nenhum dado de funil no período selecionado.',
  'analytics.funnel.conversionSuffix': '% da etapa anterior',
  'analytics.providers.tableTitle': 'Receita por provedor',
  'analytics.providers.caption':
    'Receita, pagamentos, reembolsos e participação por provedor',
  'analytics.providers.colProvider': 'Provedor',
  'analytics.providers.colRevenue': 'Receita',
  'analytics.providers.colPayments': 'Pagamentos',
  'analytics.providers.colRefundRate': 'Taxa de reembolso',
  'analytics.providers.colShare': 'Participação',
  'analytics.cohorts.title': 'Coortes de retenção',
  'analytics.cohorts.description': 'Retenção semanal de cada coorte de cadastro.',
  'analytics.cohorts.caption': 'Retenção por coorte semanal',
  'analytics.cohorts.colCohort': 'Coorte',
  'analytics.cohorts.colSize': 'Tamanho',
  'analytics.cohorts.w1': 'Semana 1',
  'analytics.cohorts.w2': 'Semana 2',
  'analytics.cohorts.w3': 'Semana 3',
  'analytics.cohorts.w4': 'Semana 4',
  'analytics.cohorts.empty': 'Nenhuma coorte no período selecionado.',
  'analytics.experiments.title': 'Experimentos',
  'analytics.experiments.description': 'Exposições e conversões por variante.',
  'analytics.experiments.empty': 'Nenhum experimento rodou neste período.',
  'analytics.experiments.exposures': 'Exposições',
  'analytics.experiments.conversions': 'Conversões',
  'analytics.experiments.conversionRate': 'Taxa de conversão',
  'analytics.experiments.colVariant': 'Variante',
  'analytics.experiments.colExposures': 'Exposições',
  'analytics.experiments.colConversions': 'Conversões',
  'analytics.experiments.colRate': 'Taxa',
  'analytics.experiments.statusDraft': 'Rascunho',
  'analytics.experiments.statusRunning': 'Em execução',
  'analytics.experiments.statusPaused': 'Pausado',
  'analytics.experiments.statusCompleted': 'Concluído',

  // Onboarding wizard
  'onboarding.title': 'Primeiros passos',
  'onboarding.description': 'Quatro passos curtos para concluir a configuração do seu workspace.',
  'onboarding.stepOf': 'Etapa {current} de {total}',
  'onboarding.skip': 'Pular por enquanto',
  'onboarding.back': 'Voltar',
  'onboarding.next': 'Avançar',
  'onboarding.saveAndContinue': 'Salvar e continuar',
  'onboarding.finish': 'Concluir configuração',
  'onboarding.completedTitle': 'Tudo pronto',
  'onboarding.completedDescription': 'Seu workspace está pronto. Volte para o painel.',
  'onboarding.goToDashboard': 'Ir para o painel',
  'onboarding.steps.profileTitle': 'Seu perfil',
  'onboarding.steps.profileDescription': 'Confirme seu nome, e-mail, idioma e fuso horário.',
  'onboarding.steps.workspaceTitle': 'Seu workspace',
  'onboarding.steps.workspaceDescription':
    'Trabalhe sozinho ou crie uma organização para sua equipe.',
  'onboarding.steps.appearanceTitle': 'Sua aparência',
  'onboarding.steps.appearanceDescription':
    'Escolha o modo de cor e o tema que você prefere.',
  'onboarding.steps.projectTitle': 'Seu primeiro projeto',
  'onboarding.steps.projectDescription': 'Crie um projeto e convide sua equipe.',
  'onboarding.profile.nameLabel': 'Nome',
  'onboarding.profile.emailLabel': 'Endereço de e-mail',
  'onboarding.profile.localeLabel': 'Idioma',
  'onboarding.profile.timezoneLabel': 'Fuso horário',
  'onboarding.profile.saved': 'Perfil salvo.',
  'onboarding.workspace.personalHint':
    'Você está usando um workspace pessoal. Crie uma organização quando precisar colaborar.',
  'onboarding.workspace.orgNameLabel': 'Nome da organização',
  'onboarding.workspace.orgNamePlaceholder': 'Acme Ltda.',
  'onboarding.workspace.orgSlugLabel': 'Slug (opcional)',
  'onboarding.workspace.orgSlugPlaceholder': 'acme-ltda',
  'onboarding.workspace.createOrg': 'Criar organização',
  'onboarding.workspace.hasOrgNotice': 'Você já participa de {count} organização(ões).',
  'onboarding.workspace.skipHint':
    'Você pode criar uma organização depois, nas configurações.',
  'onboarding.appearance.modeLabel': 'Modo de cor',
  'onboarding.appearance.presetLabel': 'Tema',
  'onboarding.appearance.saveAppearance': 'Salvar aparência',
  'onboarding.appearance.saved': 'Aparência salva.',
  'onboarding.project.projectNameLabel': 'Nome do projeto',
  'onboarding.project.projectNamePlaceholder': 'Redesign do site',
  'onboarding.project.projectDescLabel': 'Descrição (opcional)',
  'onboarding.project.projectDescPlaceholder': 'Resumo curto do escopo',
  'onboarding.project.createProject': 'Criar projeto',
  'onboarding.project.projectCreated': 'Projeto criado.',
  'onboarding.project.projectCountHint': 'Você já tem {count} projeto(s).',
  'onboarding.project.inviteTitle': 'Convide sua equipe',
  'onboarding.project.inviteEmailLabel': 'Endereço de e-mail',
  'onboarding.project.inviteRoleLabel': 'Função',
  'onboarding.project.sendInvite': 'Enviar convite',
  'onboarding.project.inviteSent': 'Convite enviado.',
  'onboarding.project.inviteDisabledHint':
    'Crie uma organização para convidar sua equipe.',

  ...adminPtBrMessages,
  ...publicPtBrMessages,
  ...checkoutPtBrMessages,
  ...mailPtBrMessages,
  ...shellPtrPtBrMessages,
  ...sidebarPtBrMessages,
  ...billingRcdPtBrMessages,
};

const catalogs = new Map<string, Record<string, string>>([
  [DEFAULT_LOCALE, { ...defaultMessages }],
  ['pt-br', { ...ptBrMessages }],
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
