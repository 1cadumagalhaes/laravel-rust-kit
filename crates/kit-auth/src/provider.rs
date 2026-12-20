//! `AuthServiceProvider` wiring routes, registries, migrations, and service bindings.

use std::fmt;
use std::sync::{Arc, Mutex};

use kit_core::mail::AuthMailer;
use kit_core::{
    AuthMailConfig, AuthMailDriver, InertiaPage, KitCoreServiceProvider, ModuleDescriptor,
    ModuleRegistryExt, NavItemDto, NavigationRegistryExt, PageContractDef,
    PageContractRegistryExt, PermissionRegistryExt, PrivacyRegistryExt, render_page,
};
use kit_mail_smtp::KitMailSmtpServiceProvider;
use laravel::auth::{Authenticate, Authenticated};
use laravel::config::{Config, Env};
use laravel::container::{Container, Inject, Registrar};
use laravel::foundation::{Providers, ServiceProvider};
use laravel::http::middleware::ValidateSignature;
use laravel::inertia::Page;
use laravel::session::Session;

use crate::config::AuthConfig;
use crate::dto::{
    LoginPageProps, MagicLinkPageProps, MfaChallengePageProps, RegisterPageProps,
    SecuritySettingsPageProps,
};
use crate::error::AuthError;
use crate::mail::{AuthMailService, AuthMailSettings, configure_auth_mail};
use crate::magic_link::MagicLinkService;
use crate::passkeys::PasskeyService;
use crate::password::PasswordAuthService;
use crate::permissions::{
    AUTH_MODULE_ID, AUTH_MODULE_VERSION, PERMISSION_SESSIONS_MANAGE, audit_actions,
    auth_permissions,
};
use crate::privacy::AuthPrivacyHook;
use crate::sessions::SessionService;
use crate::social::{SocialAuthService, SocialClientResolver};
use crate::totp::TotpService;
use crate::user::{AuthUser, AuthUserProvider};

const DEFAULT_MAIL_FROM: &str = "auth@example.test";

/// Service provider for `kit-auth`.
///
/// Host applications must also resolve the auth guard for [`AuthUser`] via
/// `Application::configure().with_auth(|auth, _config| { auth.session::<AuthUserProvider>(); })`.
///
/// Two framework integrations are the host's to wire, because only the
/// application's own `with_auth`/`with_middleware` callbacks can reach them:
///
/// - `auth.discover("kit_auth")`, so the `#[laravel::auth::page(verify_email)]`
///   mark on [`crate::password::verify_email`] is picked up from this crate.
/// - `middleware.web().append(laravel::inertia::middleware(HandleInertiaRequests))`,
///   because the page handlers here render through `laravel::inertia`.
pub struct AuthServiceProvider {
    config: AuthConfig,
    mail_settings: Option<AuthMailSettings>,
    mail_config_error: Arc<Mutex<Option<AuthError>>>,
    mailer: Option<Arc<dyn AuthMailer>>,
    social_client_resolver: Option<Arc<dyn SocialClientResolver>>,
    ignore_migrations: bool,
    ignore_routes: bool,
}

impl fmt::Debug for AuthServiceProvider {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AuthServiceProvider")
            .field("config", &self.config)
            .field("mail_settings", &self.mail_settings)
            .field(
                "mail_config_error",
                &self
                    .mail_config_error
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .as_ref()
                    .map(ToString::to_string),
            )
            .field("mailer", &self.mailer.as_ref().map(|_| "[mailer]"))
            .field(
                "social_client_resolver",
                &self.social_client_resolver.as_ref().map(|_| "[resolver]"),
            )
            .field("ignore_migrations", &self.ignore_migrations)
            .field("ignore_routes", &self.ignore_routes)
            .finish()
    }
}

impl Clone for AuthServiceProvider {
    fn clone(&self) -> Self {
        Self {
            config: self.config.clone(),
            mail_settings: self.mail_settings.clone(),
            mail_config_error: Arc::clone(&self.mail_config_error),
            mailer: self.mailer.clone(),
            social_client_resolver: self.social_client_resolver.clone(),
            ignore_migrations: self.ignore_migrations,
            ignore_routes: self.ignore_routes,
        }
    }
}

impl Default for AuthServiceProvider {
    fn default() -> Self {
        Self::new()
    }
}

impl AuthServiceProvider {
    /// Create a provider with default auth configuration.
    #[must_use]
    pub fn new() -> Self {
        Self {
            config: AuthConfig::default(),
            mail_settings: None,
            mail_config_error: Arc::new(Mutex::new(None)),
            mailer: None,
            social_client_resolver: None,
            ignore_migrations: false,
            ignore_routes: false,
        }
    }

    /// Set the auth module configuration.
    #[must_use]
    pub fn with_config(mut self, config: AuthConfig) -> Self {
        self.config = config;
        self
    }

    /// Configure transactional mail through `kit-core` and the mail drivers.
    #[must_use]
    pub fn with_mail_settings(mut self, settings: AuthMailSettings) -> Self {
        self.mail_settings = Some(settings);
        self
    }

    /// Override the mailer with a custom [`AuthMailer`].
    #[must_use]
    pub fn with_mailer(mut self, mailer: Arc<dyn AuthMailer>) -> Self {
        self.mailer = Some(mailer);
        self
    }

    /// Attach a dynamic per-provider OAuth client resolver.
    #[must_use]
    pub fn with_social_client_resolver(
        mut self,
        resolver: Arc<dyn SocialClientResolver>,
    ) -> Self {
        self.social_client_resolver = Some(resolver);
        self
    }

    /// Do not register the auth migrations.
    #[must_use]
    pub const fn ignore_migrations(mut self) -> Self {
        self.ignore_migrations = true;
        self
    }

    /// Do not register the auth routes.
    #[must_use]
    pub const fn ignore_routes(mut self) -> Self {
        self.ignore_routes = true;
        self
    }
}

fn normalize_prefix(prefix: &str) -> String {
    let trimmed = prefix.trim().trim_matches('/');
    if trimmed.is_empty() {
        return String::new();
    }
    format!("/{trimmed}")
}

fn route_path(prefix: &str, path: &str) -> String {
    format!("{prefix}{path}")
}

impl ServiceProvider for AuthServiceProvider {
    fn providers(&self, providers: &mut Providers) {
        providers.add(KitCoreServiceProvider);
        providers.add(KitMailSmtpServiceProvider);
    }

    fn config(&self, config: &mut Config, _env: &Env) {
        config.set(self.config.clone());
        let result = match &self.mail_settings {
            Some(settings) => configure_auth_mail(config, settings),
            None => configure_auth_mail(config, &AuthMailSettings::log(DEFAULT_MAIL_FROM)),
        };
        if let Err(error) = result {
            *self
                .mail_config_error
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(error);
        }
    }

    fn register(&self, app: &mut Registrar) {
        if !self.ignore_migrations {
            app.migrations().add(crate::migrations());
        }

        app.modules()
            .register(ModuleDescriptor::new(AUTH_MODULE_ID, AUTH_MODULE_VERSION, [] as [&str; 0]));
        for permission in auth_permissions() {
            app.permissions().register(permission);
        }

        let prefix = normalize_prefix(&self.config.route_prefix);
        app.navigation().register(NavItemDto::new(
            "auth.security",
            AUTH_MODULE_ID,
            "Security",
            format!("{prefix}/settings/security"),
            "shield",
            Some(PERMISSION_SESSIONS_MANAGE.to_owned()),
            90,
        ));

        for (component, rust_type) in [
            (LoginPageProps::COMPONENT, "LoginPageProps"),
            (RegisterPageProps::COMPONENT, "RegisterPageProps"),
            (MagicLinkPageProps::COMPONENT, "MagicLinkPageProps"),
            (MfaChallengePageProps::COMPONENT, "MfaChallengePageProps"),
            (SecuritySettingsPageProps::COMPONENT, "SecuritySettingsPageProps"),
        ] {
            app.page_contracts()
                .register(PageContractDef::new(component, rust_type, AUTH_MODULE_ID));
        }

        app.privacy().register(Arc::new(AuthPrivacyHook));

        app.instance(self.config.clone());
        app.instance(AuthUserProvider::new());

        let mail_service = match &self.mailer {
            Some(mailer) => AuthMailService::new(mailer.clone()),
            None => {
                let mail_config = self
                    .mail_settings
                    .as_ref()
                    .map(|settings| settings.mail.clone())
                    .unwrap_or_else(|| {
                        AuthMailConfig::new(AuthMailDriver::Log, DEFAULT_MAIL_FROM)
                    });
                match AuthMailService::from_config(mail_config) {
                    Ok(service) => service,
                    Err(_) => AuthMailService::new(Arc::new(FallbackLogMailer)),
                }
            }
        };
        app.instance(mail_service);
        app.instance(TotpService::new(self.config.totp.clone()));
        app.instance(SessionService::new());
        app.instance(PasswordAuthService::new(self.config.clone()));
        app.instance(PasskeyService::new(self.config.passkey.clone()));
        app.instance(MagicLinkService::new(self.config.clone()));
        let social = match &self.social_client_resolver {
            Some(resolver) => SocialAuthService::new(self.config.clone())
                .with_client_resolver(resolver.clone()),
            None => SocialAuthService::new(self.config.clone()),
        };
        app.instance(social);

        if self.ignore_routes {
            return;
        }

        let flags = self.config.clone();
        app.routing().web(move |route| {
            if flags.email_password {
                route.get(&route_path(&prefix, "/login"), crate::password::show_login);
                route.post(&route_path(&prefix, "/login"), crate::password::login);
                route.get(&route_path(&prefix, "/register"), crate::password::show_register);
                route.post(&route_path(&prefix, "/register"), crate::password::register);
                route
                    .post(&route_path(&prefix, "/logout"), crate::password::logout)
                    .middleware(Authenticate);
                route
                    .put(&route_path(&prefix, "/user/password"), crate::password::update_password)
                    .middleware(Authenticate);
            }
            if flags.email_verification {
                route
                    .post(
                        &route_path(&prefix, "/email/verification-notification"),
                        crate::password::send_verification_email,
                    )
                    .middleware(Authenticate);
            }
            // The verification handler is the page `#[laravel::auth::page(verify_email)]`
            // marks, so its route must exist whenever the session guard's user type
            // verifies e-mail. The handler answers `404` when the feature is off, which is
            // what keeps the `email_verification` toggle observable on this path.
            route
                .get(
                    &route_path(&prefix, "/email/verify/{id}/{hash}"),
                    crate::password::verify_email,
                )
                .middleware((Authenticate, ValidateSignature));
            if flags.password_reset {
                route.post(
                    &route_path(&prefix, "/forgot-password"),
                    crate::password::request_password_reset,
                );
                route.post(
                    &route_path(&prefix, "/reset-password"),
                    crate::password::reset_password,
                );
            }
            if flags.totp_mfa {
                route.get(
                    &route_path(&prefix, "/two-factor-challenge"),
                    crate::totp::show_mfa_challenge,
                );
                route.post(
                    &route_path(&prefix, "/two-factor-challenge"),
                    crate::totp::verify_mfa_challenge,
                );
                route
                    .post(
                        &route_path(&prefix, "/user/two-factor-authentication"),
                        crate::totp::enable_totp,
                    )
                    .middleware(Authenticate);
                route
                    .post(
                        &route_path(&prefix, "/user/confirmed-two-factor-authentication"),
                        crate::totp::confirm_totp,
                    )
                    .middleware(Authenticate);
                route
                    .delete(
                        &route_path(&prefix, "/user/two-factor-authentication"),
                        crate::totp::disable_totp,
                    )
                    .middleware(Authenticate);
                route
                    .post(
                        &route_path(&prefix, "/user/two-factor-recovery-codes"),
                        crate::totp::regenerate_codes,
                    )
                    .middleware(Authenticate);
            }
            if flags.session_management {
                route
                    .get(&route_path(&prefix, "/user/sessions"), crate::sessions::list_sessions)
                    .middleware(Authenticate);
                route
                    .delete(
                        &route_path(&prefix, "/user/sessions/{id}"),
                        crate::sessions::revoke_session_handler,
                    )
                    .middleware(Authenticate);
                route
                    .delete(
                        &route_path(&prefix, "/user/sessions"),
                        crate::sessions::revoke_other_sessions_handler,
                    )
                    .middleware(Authenticate);
            }
            if flags.passkeys {
                route
                    .post(
                        &route_path(&prefix, "/user/passkeys/options"),
                        crate::passkeys::registration_options,
                    )
                    .middleware(Authenticate);
                route
                    .post(&route_path(&prefix, "/user/passkeys"), crate::passkeys::store_passkey)
                    .middleware(Authenticate);
                route
                    .delete(
                        &route_path(&prefix, "/user/passkeys/{id}"),
                        crate::passkeys::delete_passkey_handler,
                    )
                    .middleware(Authenticate);
                route.post(
                    &route_path(&prefix, "/passkeys/login/options"),
                    crate::passkeys::login_options,
                );
                route.post(
                    &route_path(&prefix, "/passkeys/login"),
                    crate::passkeys::login_passkey,
                );
            }
            if flags.magic_links {
                route.get(
                    &route_path(&prefix, "/auth/magic-link"),
                    crate::magic_link::show_request_page,
                );
                route.post(
                    &route_path(&prefix, "/auth/magic-link"),
                    crate::magic_link::send_magic_link,
                );
                route
                    .get(&route_path(&prefix, "/auth/magic/{token}"), crate::magic_link::show_magic_link)
                    .middleware(ValidateSignature);
                route
                    .post(
                        &route_path(&prefix, "/auth/magic/{token}"),
                        crate::magic_link::consume_magic_link,
                    )
                    .middleware(ValidateSignature);
            }
            if flags.social_login {
                route.get(
                    &route_path(&prefix, "/auth/social/{provider}/redirect"),
                    crate::social::redirect_to_provider,
                );
                route.get(
                    &route_path(&prefix, "/auth/social/{provider}/callback"),
                    crate::social::handle_callback,
                );
                route
                    .delete(
                        &route_path(&prefix, "/user/social/{provider}"),
                        crate::social::unlink_provider_handler,
                    )
                    .middleware(Authenticate);
            }
            route
                .get(&route_path(&prefix, "/settings/security"), show_security_settings)
                .middleware(Authenticate);
        });
    }

    async fn boot(&self, app: &Container) -> laravel::Result<()> {
        self.config.validate().map_err(AuthError::into_laravel)?;
        if let Some(error) = self
            .mail_config_error
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
        {
            return Err(error.into());
        }
        if let Some(settings) = &self.mail_settings {
            settings.validate().map_err(AuthError::into_laravel)?;
            if let AuthMailDriver::Custom(name) = &settings.mail.driver
                && !app.config().mail.mailers.contains_key(name.as_str())
            {
                return Err(AuthError::InvalidConfig(format!(
                    "custom mailer `{name}` is not configured in laravel mail settings"
                ))
                .into());
            }
        }
        Ok(())
    }
}

async fn show_security_settings(
    user: Authenticated<AuthUser>,
    session: Session,
    config: Inject<AuthConfig>,
    totp: Inject<TotpService>,
    passkeys: Inject<PasskeyService>,
    sessions: Inject<SessionService>,
    social: Inject<SocialAuthService>,
) -> laravel::Result<Page> {
    let user = &user.0;
    let recovery_codes_remaining = if config.totp_mfa {
        totp.remaining_recovery_codes(user.id)
            .await
            .map_err(AuthError::into_laravel)?
    } else {
        0
    };
    let passkeys = if config.passkeys {
        passkeys
            .list_for_user(user.id)
            .await
            .map_err(AuthError::into_laravel)?
    } else {
        Vec::new()
    };
    let sessions = if config.session_management {
        sessions
            .list_for_user(user.id, Some(session.id().as_str()))
            .await
            .map_err(AuthError::into_laravel)?
    } else {
        Vec::new()
    };
    let (social_providers, linked_social_providers) = if config.social_login {
        (
            social.enabled_provider_dtos(),
            social
                .list_linked_providers(user.id)
                .await
                .map_err(AuthError::into_laravel)?,
        )
    } else {
        (Vec::new(), Vec::new())
    };

    Ok(render_page(SecuritySettingsPageProps {
        email_verified: user.email_verified_at.is_some(),
        totp_enabled: user.two_factor_secret.is_some(),
        totp_confirmed: user.two_factor_confirmed_at.is_some(),
        recovery_codes_remaining,
        passkeys,
        sessions,
        social_providers,
        linked_social_providers,
        status: None,
    }))
}

/// A mailer used only when the supplied mail configuration could not be built
/// in `register`; `boot` fails closed on the invalid configuration before any
/// request is served.
struct FallbackLogMailer;

#[async_trait::async_trait]
impl AuthMailer for FallbackLogMailer {
    async fn send_verification(
        &self,
        _mail: &kit_core::mail::EmailVerificationMail,
    ) -> Result<(), kit_core::mail::AuthMailError> {
        Err(kit_core::mail::AuthMailError::InvalidConfig(
            "invalid auth mail configuration".to_owned(),
        ))
    }

    async fn send_password_reset(
        &self,
        _mail: &kit_core::mail::PasswordResetMail,
    ) -> Result<(), kit_core::mail::AuthMailError> {
        Err(kit_core::mail::AuthMailError::InvalidConfig(
            "invalid auth mail configuration".to_owned(),
        ))
    }

    async fn send_magic_link(
        &self,
        _mail: &kit_core::mail::MagicLinkMail,
    ) -> Result<(), kit_core::mail::AuthMailError> {
        Err(kit_core::mail::AuthMailError::InvalidConfig(
            "invalid auth mail configuration".to_owned(),
        ))
    }

    async fn send_org_invitation(
        &self,
        _mail: &kit_core::mail::OrgInvitationMail,
    ) -> Result<(), kit_core::mail::AuthMailError> {
        Err(kit_core::mail::AuthMailError::InvalidConfig(
            "invalid auth mail configuration".to_owned(),
        ))
    }
}

// Keep the unused audit action import path tied to the module for compile-time
// verification that the permissions module exposes it.
const _: &str = audit_actions::LOGIN;
