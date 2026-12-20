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
