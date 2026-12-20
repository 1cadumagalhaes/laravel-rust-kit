import type { LocaleDto, Money } from '@/types/generated';
import { adminEnMessages, adminPtBrMessages } from './i18n-admin';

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
  ...adminEnMessages,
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
  ...adminPtBrMessages,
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
