//! `AuthServiceProvider` wiring routes, registries, migrations, and service bindings.

use std::fmt;
use std::sync::{Arc, Mutex};

use kit_core::mail::AuthMailer;
use kit_core::{
    AuditRegistry, AuthMailConfig, AuthMailDriver, InertiaPage, KitCoreServiceProvider,
    ModuleDescriptor, ModuleRegistryExt, NavItemDto, NavigationRegistryExt, PageContractDef,
    PageContractRegistryExt, PermissionRegistryExt, PrivacyRegistryExt, render_page,
};
use kit_mail_smtp::{KitMailSmtpServiceProvider, SmtpConfig, SmtpTlsMode};
use laravel::auth::{Auth, Authenticate, Authenticated};
use laravel::config::{Config, Env};
use laravel::container::{Container, Inject, Registrar};
use laravel::db;
use laravel::foundation::{Providers, ServiceProvider};
use laravel::http::middleware::ValidateSignature;
use laravel::http::{IntoResponse, Json, Redirect, Request, Response, StatusCode};
use laravel::inertia::{Page, ValidationErrors};
use laravel::session::Session;
use serde_json::{Map, Value, json};

use crate::config::{AuthConfig, PasskeyConfig, TotpConfig};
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
use crate::user::{AuthUser, AuthUserProvider, normalize_email};

const DEFAULT_MAIL_FROM: &str = "auth@example.test";
const DEFAULT_APP_NAME: &str = "Laravel Rust Kit";
const PROFILE_STATUS_KEY: &str = "kit.settings.profile_status";
const APPEARANCE_STATUS_KEY: &str = "kit.settings.appearance_status";
const THEME_SESSION_KEY: &str = "kit.theme";
const THEME_PRESET_SESSION_KEY: &str = "kit.theme_preset";
const THEME_STYLE_SESSION_KEY: &str = "kit.theme_style";
const THEME_RADIUS_SESSION_KEY: &str = "kit.theme_radius";
const THEME_SHADOW_SESSION_KEY: &str = "kit.theme_shadow";
const THEME_BORDER_SESSION_KEY: &str = "kit.theme_border";
const THEME_FONT_SESSION_KEY: &str = "kit.theme_font";
const THEME_DENSITY_SESSION_KEY: &str = "kit.theme_density";
const THEME_SIDEBAR_SESSION_KEY: &str = "kit.theme_sidebar";
const THEME_ICON_STROKE_SESSION_KEY: &str = "kit.theme_icon_stroke";
const MAX_PROFILE_NAME_CHARS: usize = 120;
const MAX_PROFILE_EMAIL_CHARS: usize = 254;
const AVAILABLE_LOCALES: [&str; 2] = ["en", "pt-BR"];
const AVAILABLE_TIMEZONES: [&str; 9] = [
    "UTC",
    "America/Sao_Paulo",
    "America/New_York",
    "America/Chicago",
    "America/Los_Angeles",
    "Europe/London",
    "Europe/Lisbon",
    "Europe/Berlin",
    "Asia/Tokyo",
];
const VALID_THEMES: [&str; 3] = ["light", "dark", "system"];
const VALID_THEME_PRESETS: [&str; 5] = ["default", "zinc", "emerald", "amber", "rose"];
const VALID_THEME_STYLES: [&str; 6] = ["default", "precision", "editorial", "forest", "brutal", "soft"];
const VALID_THEME_RADII: [&str; 5] = ["sharp", "compact", "default", "soft", "pill"];
const VALID_THEME_SHADOWS: [&str; 4] = ["flat", "subtle", "elevated", "brutal"];
const VALID_THEME_BORDERS: [&str; 3] = ["subtle", "crisp", "strong"];
const VALID_THEME_FONTS: [&str; 4] = ["instrument", "editorial", "system", "mono"];
const VALID_THEME_DENSITIES: [&str; 3] = ["compact", "comfortable", "spacious"];
const VALID_THEME_SIDEBARS: [&str; 3] = ["tinted", "canvas", "inverted"];
const VALID_THEME_ICON_STROKES: [&str; 3] = ["thin", "regular", "bold"];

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
    resolved_config: Arc<Mutex<Option<AuthConfig>>>,
    resolved_mail_settings: Arc<Mutex<Option<AuthMailSettings>>>,
    from_env: bool,
    env_config_error: Arc<Mutex<Option<AuthError>>>,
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
            .field("from_env", &self.from_env)
            .field(
                "env_config_error",
                &self
                    .env_config_error
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .as_ref()
                    .map(ToString::to_string),
            )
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
            resolved_config: Arc::clone(&self.resolved_config),
            resolved_mail_settings: Arc::clone(&self.resolved_mail_settings),
            from_env: self.from_env,
            env_config_error: Arc::clone(&self.env_config_error),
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
            resolved_config: Arc::new(Mutex::new(None)),
            resolved_mail_settings: Arc::new(Mutex::new(None)),
            from_env: false,
            env_config_error: Arc::new(Mutex::new(None)),
            mail_config_error: Arc::new(Mutex::new(None)),
            mailer: None,
            social_client_resolver: None,
            ignore_migrations: false,
            ignore_routes: false,
        }
    }

    /// Create a provider that resolves auth configuration and mail settings from
    /// the environment during [`ServiceProvider::config`].
    ///
    /// Unset variables fall back to safe defaults: passkeys stay disabled unless
    /// both `PASSKEY_RP_ID` and `PASSKEY_ALLOWED_ORIGINS` are set (or
    /// `AUTH_PASSKEYS_ENABLED` overrides the decision), and mail uses the `log`
    /// driver.
    #[must_use]
    pub fn from_env() -> Self {
        Self {
            from_env: true,
            ..Self::new()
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

    fn active_config(&self) -> AuthConfig {
        if self.from_env
            && let Some(config) = lock(&self.resolved_config).clone()
        {
            return config;
        }
        self.config.clone()
    }

    fn active_mail_settings(&self) -> Option<AuthMailSettings> {
        if self.from_env
            && let Some(settings) = lock(&self.resolved_mail_settings).clone()
        {
            return Some(settings);
        }
        self.mail_settings.clone()
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn env_string(env: &Env, key: &str) -> Option<String> {
    env.get::<String>(key)
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
}

fn parse_optional_env_bool(env: &Env, key: &str) -> Result<Option<bool>, AuthError> {
    if env_string(env, key).is_none() {
        return Ok(None);
    }
    env.get::<bool>(key)
        .map(Some)
        .ok_or_else(|| AuthError::InvalidConfig(format!("invalid boolean value for {key}")))
}

fn resolve_env_auth_config(env: &Env) -> Result<AuthConfig, AuthError> {
    let app_name = env_string(env, "APP_NAME").unwrap_or_else(|| DEFAULT_APP_NAME.to_owned());
    let rp_id = env_string(env, "PASSKEY_RP_ID").unwrap_or_default();
    let allowed_origins: Vec<String> = env
        .get::<String>("PASSKEY_ALLOWED_ORIGINS")
        .map(|origins| {
            origins
                .split(',')
                .map(str::trim)
                .filter(|origin| !origin.is_empty())
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();
    let passkeys_configured = !rp_id.is_empty() && !allowed_origins.is_empty();
    let passkeys = parse_optional_env_bool(env, "AUTH_PASSKEYS_ENABLED")?
        .unwrap_or(passkeys_configured);
    let rp_name =
        env_string(env, "PASSKEY_RP_NAME").unwrap_or_else(|| app_name.clone());
    let passkey = PasskeyConfig {
        rp_id,
        rp_name,
        allowed_origins,
        allow_insecure_localhost: parse_optional_env_bool(env, "PASSKEY_ALLOW_INSECURE_LOCALHOST")?
            .unwrap_or(false),
        ..PasskeyConfig::default()
    };
    let totp = TotpConfig {
        issuer: env_string(env, "AUTH_TOTP_ISSUER").unwrap_or(app_name),
        ..TotpConfig::default()
    };
    Ok(AuthConfig {
        passkeys,
        registration_enabled: AuthConfig::registration_enabled_from_env(env)?,
        email_verification: parse_optional_env_bool(env, "AUTH_EMAIL_VERIFICATION")?
            .unwrap_or(true),
        route_prefix: env_string(env, "AUTH_ROUTE_PREFIX").unwrap_or_default(),
        home_redirect: env_string(env, "AUTH_HOME_REDIRECT")
            .unwrap_or_else(|| "/dashboard".to_owned()),
        passkey,
        totp,
        ..AuthConfig::default()
    })
}

fn resolve_env_mail_settings(env: &Env) -> Result<AuthMailSettings, AuthError> {
    let app_name = env_string(env, "APP_NAME").unwrap_or_else(|| DEFAULT_APP_NAME.to_owned());
    let from_address =
        env_string(env, "MAIL_FROM_ADDRESS").unwrap_or_else(|| DEFAULT_MAIL_FROM.to_owned());
    let from_name = env_string(env, "MAIL_FROM_NAME");
    let mailer = env_string(env, "MAIL_MAILER")
        .map(|value| value.to_ascii_lowercase())
        .unwrap_or_else(|| "log".to_owned());

    let settings = match mailer.as_str() {
        "log" => AuthMailSettings::log(from_address),
        "smtp" => {
            let host = env_string(env, "SMTP_HOST").unwrap_or_else(|| "127.0.0.1".to_owned());
            let port = env.get::<u16>("SMTP_PORT").unwrap_or(587);
            let tls = match env_string(env, "SMTP_TLS")
                .map(|value| value.to_ascii_lowercase())
                .as_deref()
            {
                None | Some("starttls") => SmtpTlsMode::StartTls,
                Some("none") => SmtpTlsMode::None,
                Some("implicit_tls") => SmtpTlsMode::ImplicitTls,
                Some(other) => {
                    return Err(AuthError::InvalidConfig(format!(
                        "unsupported SMTP_TLS `{other}` (expected starttls, implicit_tls, or none)"
                    )));
                }
            };
            let sender_name = from_name.as_deref().unwrap_or(app_name.as_str());
            let mut smtp = SmtpConfig::new(host, port)
                .tls(tls)
                .from(from_address.clone(), sender_name);
            if let Some(username) = env_string(env, "SMTP_USERNAME") {
                let password = env.get::<String>("SMTP_PASSWORD").unwrap_or_default();
                smtp = smtp.credentials(username, password);
            }
            if let Some(ehlo_name) = env_string(env, "SMTP_EHLO_NAME") {
                smtp = smtp.ehlo_name(ehlo_name);
            }
            AuthMailSettings::smtp(from_address, smtp)
        }
        "resend" => AuthMailSettings::resend(
            from_address,
            env.get::<String>("RESEND_API_KEY").unwrap_or_default(),
        ),
        "ses" => AuthMailSettings::ses(
            from_address,
            env_string(env, "AWS_REGION").unwrap_or_else(|| "us-east-1".to_owned()),
        ),
        "postmark" => {
            let mut postmark = AuthMailSettings::postmark(
                from_address,
                env.get::<String>("POSTMARK_TOKEN").unwrap_or_default(),
            );
            if let Some(stream) = env_string(env, "POSTMARK_MESSAGE_STREAM") {
                postmark = postmark.with_postmark_message_stream(stream);
            }
            if let Some(base_url) = env_string(env, "POSTMARK_BASE_URL") {
                postmark = postmark.with_postmark_base_url(base_url);
            }
            if let Some(raw_timeout) = env_string(env, "POSTMARK_TIMEOUT_SECS") {
                let timeout_secs = raw_timeout.parse::<u64>().map_err(|_| {
                    AuthError::InvalidConfig(
                        "POSTMARK_TIMEOUT_SECS must be a positive integer".to_owned(),
                    )
                })?;
                postmark = postmark.with_postmark_timeout_secs(timeout_secs);
            }
            postmark
        }
        other => {
            return Err(AuthError::InvalidConfig(format!(
                "unsupported MAIL_MAILER `{other}` (expected log, smtp, resend, ses, or postmark)"
            )));
        }
    };

    Ok(match from_name {
        Some(name) => settings.with_from_name(name),
        None => settings,
    })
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
        providers.add(kit_core::mail_postmark::KitMailPostmarkServiceProvider);
    }

    fn config(&self, config: &mut Config, env: &Env) {
        let auth_config = if self.from_env {
            match resolve_env_auth_config(env) {
                Ok(resolved) => {
                    *lock(&self.env_config_error) = None;
                    *lock(&self.resolved_config) = Some(resolved.clone());
                    resolved
                }
                Err(error) => {
                    *lock(&self.env_config_error) = Some(error);
                    self.config.clone()
                }
            }
        } else {
            self.config.clone()
        };
        config.set(auth_config);

        let mail_error = if self.from_env {
            match resolve_env_mail_settings(env) {
                Ok(resolved) => {
                    *lock(&self.resolved_mail_settings) = Some(resolved.clone());
                    configure_auth_mail(config, &resolved).err()
                }
                Err(error) => Some(error),
            }
        } else {
            match &self.mail_settings {
                Some(settings) => configure_auth_mail(config, settings).err(),
                None => configure_auth_mail(config, &AuthMailSettings::log(DEFAULT_MAIL_FROM)).err(),
            }
        };
        *lock(&self.mail_config_error) = mail_error;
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

        let config = self.active_config();
        let prefix = normalize_prefix(&config.route_prefix);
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

        app.instance(config.clone());
        app.instance(AuthUserProvider::new());

        let mail_service = match &self.mailer {
            Some(mailer) => AuthMailService::new(mailer.clone()),
            None => {
                let mail_config = self
                    .active_mail_settings()
                    .map(|settings| settings.mail)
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
        app.instance(TotpService::new(config.totp.clone()));
        app.instance(SessionService::new());
        app.instance(PasswordAuthService::new(config.clone()));
        app.instance(PasskeyService::new(config.passkey.clone()));
        app.instance(MagicLinkService::new(config.clone()));
        let social = match &self.social_client_resolver {
            Some(resolver) => SocialAuthService::new(config.clone())
                .with_client_resolver(resolver.clone()),
            None => SocialAuthService::new(config.clone()),
        };
        app.instance(social);

        if self.ignore_routes {
            return;
        }

        let flags = config;
        app.routing().web(move |route| {
            if flags.email_password {
                route.get(&route_path(&prefix, "/login"), show_login_page);
                route.post(&route_path(&prefix, "/login"), crate::password::login);
                route.get(&route_path(&prefix, "/register"), show_register_guarded);
                route.post(&route_path(&prefix, "/register"), register_guarded);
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
            route
                .get(&route_path(&prefix, "/settings/profile"), show_profile_settings)
                .middleware(Authenticate);
            route
                .post(&route_path(&prefix, "/settings/profile"), update_profile_settings)
                .middleware(Authenticate);
            route
                .get(
                    &route_path(&prefix, "/settings/appearance"),
                    show_appearance_settings,
                )
                .middleware(Authenticate);
            route
                .post(
                    &route_path(&prefix, "/settings/appearance"),
                    update_appearance_settings,
                )
                .middleware(Authenticate);
        });
    }

    async fn boot(&self, app: &Container) -> laravel::Result<()> {
        if let Some(error) = lock(&self.env_config_error).clone() {
            return Err(error.into());
        }
        let config = self.active_config();
        config.validate().map_err(AuthError::into_laravel)?;
        if let Some(error) = lock(&self.mail_config_error).clone() {
            return Err(error.into());
        }
        if let Some(settings) = self.active_mail_settings() {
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

/// `GET /login` — render the login page with the registration capability flags.
///
/// `LoginPageProps` is built by `crate::password::show_login`, which cannot gain
/// fields without its own change, so this handler renders the same shape plus
/// `registrationEnabled` for the frontends that hide the sign-up link.
async fn show_login_page(
    service: Inject<PasswordAuthService>,
    session: Session,
) -> laravel::Result<Page> {
    let config = service.config();
    let registration_enabled = config.registration_enabled;
    let can_register = config.can_register();
    let can_reset_password = config.password_reset;
    let can_magic_link = config.magic_links;
    let can_passkey = config.passkeys;
    let status = session.get::<String>("status");
    Ok(laravel::inertia::render(
        LoginPageProps::COMPONENT,
        json!({
            "canRegister": can_register,
            "canResetPassword": can_reset_password,
            "canMagicLink": can_magic_link,
            "canPasskey": can_passkey,
            "socialProviders": service.social_providers(),
            "status": status,
            "registrationEnabled": registration_enabled,
        }),
    ))
}

/// Answer a request that reached registration while it is closed.
///
/// Pure JSON callers get `403` with a stable `registration_disabled` code;
/// browsers and Inertia visits get the same sentence flashed and a `303` back to
/// the login page, which is where the sign-up link lives.
fn registration_disabled_response(
    request: &Request,
    session: &Session,
    config: &AuthConfig,
) -> Response {
    let message = laravel::lang::get!("Registration is currently disabled.");
    if wants_pure_json(request) {
        return Json(json!({
            "message": message,
            "code": "registration_disabled",
        }))
        .into_response()
        .with_status(StatusCode::FORBIDDEN);
    }
    session.flash("status", &message);
    let prefix = normalize_prefix(&config.route_prefix);
    Redirect::to(route_path(&prefix, "/login"))
        .status(StatusCode::SEE_OTHER)
        .into_response()
}

/// `GET /register` — render the registration page unless registration is closed.
async fn show_register_guarded(
    service: Inject<PasswordAuthService>,
    session: Session,
    request: Request,
) -> laravel::Result<Response> {
    if !service.config().registration_enabled {
        return Ok(registration_disabled_response(
            &request,
            &session,
            service.config(),
        ));
    }
    crate::password::show_register(service).await
}

/// `POST /register` — create an account unless registration is closed.
async fn register_guarded(
    service: Inject<PasswordAuthService>,
    mail: Inject<AuthMailService>,
    audit: Inject<AuditRegistry>,
    auth: Auth<AuthUser>,
    session: Session,
    request: Request,
) -> laravel::Result<Response> {
    if !service.config().registration_enabled {
        return Ok(registration_disabled_response(
            &request,
            &session,
            service.config(),
        ));
    }
    crate::password::register(service, mail, audit, auth, session, request).await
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

/// Whether the caller is a JSON API client rather than an Inertia visit.
///
/// An Inertia browser submit sends both `X-Inertia: true` and
/// `Accept: application/json`; it must get a `303` back with flashed errors, not
/// a `422` body.
pub(crate) fn wants_pure_json(request: &Request) -> bool {
    request.wants_json() && request.header("x-inertia").is_none()
}

/// Answer a failed validation to whichever kind of client submitted it.
///
/// Pure JSON callers get `422` with `message` and per-field `errors`; Inertia
/// visits and plain form posts get the errors flashed and a `303 See Other`
/// back to `redirect_path` under the configured route prefix.
pub(crate) fn validation_error_response(
    request: &Request,
    config: &AuthConfig,
    redirect_path: &str,
    errors: ValidationErrors,
) -> Response {
    if wants_pure_json(request) {
        let message = errors
            .iter()
            .find_map(|(_, messages)| messages.first().map(String::as_str))
            .unwrap_or("The given data was invalid.")
            .to_owned();
        return Json(json!({
            "message": message,
            "errors": errors,
        }))
        .into_response()
        .with_status(StatusCode::UNPROCESSABLE_ENTITY);
    }

    if let Some(inertia) = request.inertia() {
        inertia.with_errors(errors);
    }
    let prefix = normalize_prefix(&config.route_prefix);
    Redirect::to(route_path(&prefix, redirect_path))
        .status(StatusCode::SEE_OTHER)
        .into_response()
}

async fn show_profile_settings(
    user: Authenticated<AuthUser>,
    session: Session,
) -> laravel::Result<Page> {
    let dto = user
        .0
        .to_actor_context()
        .to_auth_user_dto()
        .ok_or_else(|| AuthError::Unauthenticated.into_laravel())?;
    let status = session.get::<String>(PROFILE_STATUS_KEY);
    Ok(laravel::inertia::render(
        "Settings/Profile",
        json!({
            "user": dto,
            "canChangeEmail": true,
            "status": status,
        }),
    ))
}

async fn update_profile_settings(
    user: Authenticated<AuthUser>,
    session: Session,
    config: Inject<AuthConfig>,
    mail: Inject<AuthMailService>,
    request: Request,
) -> laravel::Result<Response> {
    let input = request.parse::<Map<String, Value>>()?;
    let mut errors = ValidationErrors::new();

    let name = input
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_owned();
    if name.is_empty() {
        errors.add("name", "The name field is required.");
    } else if name.chars().count() > MAX_PROFILE_NAME_CHARS {
        errors.add("name", "The name may not be longer than 120 characters.");
    }

    let email = normalize_email(input.get("email").and_then(Value::as_str).unwrap_or(""));
    if email.is_empty() {
        errors.add("email", "The email field is required.");
    } else if email.chars().count() > MAX_PROFILE_EMAIL_CHARS
        || email.len() > MAX_PROFILE_EMAIL_CHARS
    {
        errors.add("email", "The email may not be longer than 254 characters.");
    } else if !crate::password::is_valid_email(&email) {
        errors.add("email", "The email field must be a valid email address.");
    }

    if !errors.is_empty() {
        return Ok(validation_error_response(
            &request,
            &config,
            "/settings/profile",
            errors,
        ));
    }

    let uid = user.0.id.as_uuid();
    let duplicate = db::query!(
        "SELECT id FROM users WHERE lower(email) = {email} AND id <> {uid} LIMIT 1"
    )
    .select_one()
    .await
    .map_err(|error| AuthError::Database(error.to_string()).into_laravel())?;
    if duplicate.is_some() {
        let errors =
            ValidationErrors::new().with("email", "This email address is already registered.");
        return Ok(validation_error_response(
            &request,
            &config,
            "/settings/profile",
            errors,
        ));
    }

    let email_changed = email != normalize_email(&user.0.email);
    let update_result = if email_changed {
        db::query!(
            "UPDATE users SET name = {name}, email = {email}, email_verified_at = NULL, updated_at = now() WHERE id = {uid}"
        )
        .update()
        .await
    } else {
        db::query!(
            "UPDATE users SET name = {name}, email = {email}, updated_at = now() WHERE id = {uid}"
        )
        .update()
        .await
    };
    match update_result {
        Ok(_) => {}
        Err(error) if db::is_unique_violation(&error) => {
            let errors =
                ValidationErrors::new().with("email", "This email address is already registered.");
            return Ok(validation_error_response(
                &request,
                &config,
                "/settings/profile",
                errors,
            ));
        }
        Err(error) => return Err(AuthError::Database(error.to_string()).into_laravel()),
    }

    if email_changed && config.email_verification {
        let mut updated_user = user.0.clone();
        updated_user.name = name;
        updated_user.email = email;
        updated_user.email_verified_at = None;
        crate::password::send_verification(&mail, &config, &updated_user).await;
    }

    if wants_pure_json(&request) {
        return Ok(Json(json!({
            "updated": true,
            "emailChanged": email_changed,
        }))
        .into_response());
    }

    let status = if email_changed {
        laravel::lang::get!("Profile updated. Please verify your new e-mail address.")
    } else {
        laravel::lang::get!("Profile updated.")
    };
    session.flash(PROFILE_STATUS_KEY, status);
    let prefix = normalize_prefix(&config.route_prefix);
    Ok(Redirect::to(route_path(&prefix, "/settings/profile"))
        .status(StatusCode::SEE_OTHER)
        .into_response())
}

/// Optional enum-typed appearance axis parsed from a request payload.
///
/// An absent or `null` field leaves the stored session value untouched, an
/// empty string is treated as absent, an allowlisted value is used verbatim
/// after trimming, and anything else (including non-string JSON) is rejected.
fn parse_optional_enum(
    input: &Map<String, Value>,
    key: &str,
    allowed: &[&str],
    error_message: &str,
    errors: &mut ValidationErrors,
) -> Option<String> {
    match input.get(key) {
        None | Some(Value::Null) => None,
        Some(Value::String(value)) => {
            let trimmed = value.trim();
            if trimmed.is_empty() {
                None
            } else if allowed.contains(&trimmed) {
                Some(trimmed.to_owned())
            } else {
                errors.add(key, error_message);
                None
            }
        }
        Some(_) => {
            errors.add(key, error_message);
            None
        }
    }
}

/// Theme Studio design axes, each optional so older clients keep working.
#[derive(Debug, Default, PartialEq, Eq)]
struct AppearanceThemeAxes {
    theme_preset: Option<String>,
    theme_style: Option<String>,
    theme_radius: Option<String>,
    theme_shadow: Option<String>,
    theme_border: Option<String>,
    theme_font: Option<String>,
    theme_density: Option<String>,
    theme_sidebar: Option<String>,
    theme_icon_stroke: Option<String>,
}

/// Whether the appearance payload explicitly clears the Theme Studio style
/// pack, as `"themeStyle": null` does when the UI resets to no pack.
///
/// An omitted key means "leave the stored pack alone", which keeps older
/// clients that never send `themeStyle` backward compatible.
fn clears_theme_style(input: &Map<String, Value>) -> bool {
    matches!(input.get("themeStyle"), Some(Value::Null))
}

fn parse_appearance_theme_axes(
    input: &Map<String, Value>,
    errors: &mut ValidationErrors,
) -> AppearanceThemeAxes {
    AppearanceThemeAxes {
        theme_preset: parse_optional_enum(
            input,
            "themePreset",
            &VALID_THEME_PRESETS,
            "The selected theme preset is invalid.",
            errors,
        ),
        theme_style: parse_optional_enum(
            input,
            "themeStyle",
            &VALID_THEME_STYLES,
            "The selected theme style is invalid.",
            errors,
        ),
        theme_radius: parse_optional_enum(
            input,
            "themeRadius",
            &VALID_THEME_RADII,
            "The selected theme radius is invalid.",
            errors,
        ),
        theme_shadow: parse_optional_enum(
            input,
            "themeShadow",
            &VALID_THEME_SHADOWS,
            "The selected theme shadow is invalid.",
            errors,
        ),
        theme_border: parse_optional_enum(
            input,
            "themeBorder",
            &VALID_THEME_BORDERS,
            "The selected theme border is invalid.",
            errors,
        ),
        theme_font: parse_optional_enum(
            input,
            "themeFont",
            &VALID_THEME_FONTS,
            "The selected theme font is invalid.",
            errors,
        ),
        theme_density: parse_optional_enum(
            input,
            "themeDensity",
            &VALID_THEME_DENSITIES,
            "The selected theme density is invalid.",
            errors,
        ),
        theme_sidebar: parse_optional_enum(
            input,
            "themeSidebar",
            &VALID_THEME_SIDEBARS,
            "The selected theme sidebar style is invalid.",
            errors,
        ),
        theme_icon_stroke: parse_optional_enum(
            input,
            "themeIconStroke",
            &VALID_THEME_ICON_STROKES,
            "The selected theme icon stroke is invalid.",
            errors,
        ),
    }
}

async fn show_appearance_settings(session: Session) -> laravel::Result<Page> {
    let current_theme = session
        .get::<String>(THEME_SESSION_KEY)
        .filter(|value| VALID_THEMES.contains(&value.as_str()));
    let current_theme_preset = session
        .get::<String>(THEME_PRESET_SESSION_KEY)
        .filter(|value| VALID_THEME_PRESETS.contains(&value.as_str()));
    let current_theme_style = session
        .get::<String>(THEME_STYLE_SESSION_KEY)
        .filter(|value| VALID_THEME_STYLES.contains(&value.as_str()));
    let current_theme_radius = session
        .get::<String>(THEME_RADIUS_SESSION_KEY)
        .filter(|value| VALID_THEME_RADII.contains(&value.as_str()));
    let current_theme_shadow = session
        .get::<String>(THEME_SHADOW_SESSION_KEY)
        .filter(|value| VALID_THEME_SHADOWS.contains(&value.as_str()));
    let current_theme_border = session
        .get::<String>(THEME_BORDER_SESSION_KEY)
        .filter(|value| VALID_THEME_BORDERS.contains(&value.as_str()));
    let current_theme_font = session
        .get::<String>(THEME_FONT_SESSION_KEY)
        .filter(|value| VALID_THEME_FONTS.contains(&value.as_str()));
    let current_theme_density = session
        .get::<String>(THEME_DENSITY_SESSION_KEY)
        .filter(|value| VALID_THEME_DENSITIES.contains(&value.as_str()));
    let current_theme_sidebar = session
        .get::<String>(THEME_SIDEBAR_SESSION_KEY)
        .filter(|value| VALID_THEME_SIDEBARS.contains(&value.as_str()));
    let current_theme_icon_stroke = session
        .get::<String>(THEME_ICON_STROKE_SESSION_KEY)
        .filter(|value| VALID_THEME_ICON_STROKES.contains(&value.as_str()));
    let status = session.get::<String>(APPEARANCE_STATUS_KEY);
    Ok(laravel::inertia::render(
        "Settings/Appearance",
        json!({
            "availableLocales": AVAILABLE_LOCALES
                .iter()
                .map(|locale| (*locale).to_owned())
                .collect::<Vec<String>>(),
            "availableTimezones": AVAILABLE_TIMEZONES
                .iter()
                .map(|tz| (*tz).to_owned())
                .collect::<Vec<String>>(),
            "currentTheme": current_theme,
            "currentThemePreset": current_theme_preset,
            "currentThemeStyle": current_theme_style,
            "currentThemeRadius": current_theme_radius,
            "currentThemeShadow": current_theme_shadow,
            "currentThemeBorder": current_theme_border,
            "currentThemeFont": current_theme_font,
            "currentThemeDensity": current_theme_density,
            "currentThemeSidebar": current_theme_sidebar,
            "currentThemeIconStroke": current_theme_icon_stroke,
            "status": status,
        }),
    ))
}

async fn update_appearance_settings(
    user: Authenticated<AuthUser>,
    session: Session,
    config: Inject<AuthConfig>,
    request: Request,
) -> laravel::Result<Response> {
    let input = request.parse::<Map<String, Value>>()?;
    let mut errors = ValidationErrors::new();

    let theme = input
        .get("theme")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_owned();
    if !VALID_THEMES.contains(&theme.as_str()) {
        errors.add("theme", "The selected theme is invalid.");
    }

    let axes = parse_appearance_theme_axes(&input, &mut errors);

    let locale = input
        .get("locale")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_owned();
    if !AVAILABLE_LOCALES.contains(&locale.as_str()) {
        errors.add("locale", "The selected locale is invalid.");
    }

    let timezone = input
        .get("timezone")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_owned();
    if !AVAILABLE_TIMEZONES.contains(&timezone.as_str()) {
        errors.add("timezone", "The selected timezone is invalid.");
    }

    if !errors.is_empty() {
        return Ok(validation_error_response(
            &request,
            &config,
            "/settings/appearance",
            errors,
        ));
    }

    let uid = user.0.id.as_uuid();
    db::query!(
        "UPDATE users SET locale = {locale}, timezone = {timezone}, updated_at = now() WHERE id = {uid}"
    )
    .update()
    .await
    .map_err(|error| AuthError::Database(error.to_string()).into_laravel())?;

    session.put(THEME_SESSION_KEY, &theme);
    if let Some(preset) = &axes.theme_preset {
        session.put(THEME_PRESET_SESSION_KEY, preset);
    }
    if let Some(style) = &axes.theme_style {
        session.put(THEME_STYLE_SESSION_KEY, style);
    } else if clears_theme_style(&input) {
        // An explicit JSON `null` asks for the pack to be cleared; an omitted key
        // keeps the stored pack so older clients stay compatible.
        session.forget(THEME_STYLE_SESSION_KEY);
    }
    if let Some(radius) = &axes.theme_radius {
        session.put(THEME_RADIUS_SESSION_KEY, radius);
    }
    if let Some(shadow) = &axes.theme_shadow {
        session.put(THEME_SHADOW_SESSION_KEY, shadow);
    }
    if let Some(border) = &axes.theme_border {
        session.put(THEME_BORDER_SESSION_KEY, border);
    }
    if let Some(font) = &axes.theme_font {
        session.put(THEME_FONT_SESSION_KEY, font);
    }
    if let Some(density) = &axes.theme_density {
        session.put(THEME_DENSITY_SESSION_KEY, density);
    }
    if let Some(sidebar) = &axes.theme_sidebar {
        session.put(THEME_SIDEBAR_SESSION_KEY, sidebar);
    }
    if let Some(icon_stroke) = &axes.theme_icon_stroke {
        session.put(THEME_ICON_STROKE_SESSION_KEY, icon_stroke);
    }

    if wants_pure_json(&request) {
        return Ok(Json(json!({
            "updated": true,
            "theme": theme,
            "themePreset": axes.theme_preset,
            "themeStyle": axes.theme_style,
            "themeRadius": axes.theme_radius,
            "themeShadow": axes.theme_shadow,
            "themeBorder": axes.theme_border,
            "themeFont": axes.theme_font,
            "themeDensity": axes.theme_density,
            "themeSidebar": axes.theme_sidebar,
            "themeIconStroke": axes.theme_icon_stroke,
            "locale": locale,
            "timezone": timezone,
        }))
        .into_response());
    }

    session.flash(
        APPEARANCE_STATUS_KEY,
        laravel::lang::get!("Appearance preferences updated."),
    );
    let prefix = normalize_prefix(&config.route_prefix);
    Ok(Redirect::to(route_path(&prefix, "/settings/appearance"))
        .status(StatusCode::SEE_OTHER)
        .into_response())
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

#[cfg(test)]
mod tests {
    use super::*;

    fn env_from(pairs: &[(&str, &str)]) -> Env {
        pairs.iter().copied().collect()
    }

    /// The translations the Vue shell ships in `templates/vue-shell/lang` must
    /// reach every flash through `laravel::lang::get!`, which returns the text
    /// as written when the current language has no file for it. `en` therefore
    /// keeps the exact strings the tests and pages already assert, and `pt_BR`
    /// answers in Portuguese.
    #[tokio::test]
    async fn lang_get_translates_the_statuses_into_brazilian_portuguese() {
        let base = tempfile::tempdir().expect("tempdir");
        let lang = base.path().join("lang");
        std::fs::create_dir(&lang).expect("create lang dir");
        std::fs::copy(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/lang/pt_BR.json"),
            lang.join("pt_BR.json"),
        )
        .expect("copy pt_BR.json");

        let app = laravel::Application::configure()
            .for_testing(base.path())
            .create();

        let (english, reset_english, portuguese, reset_portuguese) = app
            .scope(async || {
                let english = laravel::lang::get!("Appearance preferences updated.");
                let reset_english = laravel::lang::get!(crate::password::GENERIC_RESET_MESSAGE);

                laravel::lang::set_locale("pt_BR");

                let portuguese = laravel::lang::get!("Appearance preferences updated.");
                let reset_portuguese = laravel::lang::get!(crate::password::GENERIC_RESET_MESSAGE);
                (english, reset_english, portuguese, reset_portuguese)
            })
            .await;

        assert_eq!(english, "Appearance preferences updated.");
        assert_eq!(
            reset_english,
            "If an account exists for that email address, we have sent a password reset link."
        );
        assert_eq!(portuguese, "Preferências de aparência atualizadas.");
        assert_eq!(
            reset_portuguese,
            "Se existir uma conta para esse e-mail, enviamos um link de redefinição de senha."
        );
    }

    #[test]
    fn from_env_defaults_disable_passkeys_and_use_log_mail() {
        let env = Env::default();
        let provider = AuthServiceProvider::from_env();
        let mut config = Config::from_env(&env);
        provider.config(&mut config, &env);

        let resolved = config.get::<AuthConfig>().expect("auth config section");
        assert!(!resolved.passkeys);
        assert!(resolved.email_verification);
        assert_eq!(resolved.route_prefix, "");
        assert_eq!(resolved.home_redirect, "/dashboard");
        assert_eq!(resolved.totp.issuer, DEFAULT_APP_NAME);
        assert_eq!(resolved.passkey.rp_id, "");
        assert!(resolved.passkey.allowed_origins.is_empty());
        resolved.validate().expect("default env config validates");
        assert_eq!(provider.active_config(), *resolved);

        assert_eq!(config.mail.default, "log");
        assert!(config.mail.mailers.contains_key("log"));
        assert_eq!(config.mail.from.email(), DEFAULT_MAIL_FROM);
        assert!(lock(&provider.mail_config_error).is_none());
        let settings = provider.active_mail_settings().expect("resolved mail");
        settings.validate().expect("log settings validate");
        assert_eq!(settings.mail.from_address, DEFAULT_MAIL_FROM);
    }

    #[test]
    fn from_env_reads_passkey_and_smtp_settings() {
        let env = env_from(&[
            ("APP_NAME", "Kit App"),
            ("PASSKEY_RP_ID", "example.test"),
            (
                "PASSKEY_ALLOWED_ORIGINS",
                "https://example.test, https://app.example.test ,",
            ),
            ("PASSKEY_RP_NAME", "Kit Passkeys"),
            ("PASSKEY_ALLOW_INSECURE_LOCALHOST", "true"),
            ("AUTH_ROUTE_PREFIX", "/auth"),
            ("AUTH_HOME_REDIRECT", "/home"),
            ("AUTH_EMAIL_VERIFICATION", "false"),
            ("AUTH_TOTP_ISSUER", "Kit TOTP"),
            ("MAIL_MAILER", " SMTP "),
            ("MAIL_FROM_ADDRESS", "noreply@example.test"),
            ("MAIL_FROM_NAME", "Kit Mail"),
            ("SMTP_HOST", "smtp.example.test"),
            ("SMTP_PORT", "2525"),
            ("SMTP_TLS", "implicit_tls"),
            ("SMTP_USERNAME", "mailer"),
            ("SMTP_PASSWORD", "smtp-secret"),
            ("SMTP_EHLO_NAME", "kit.local"),
        ]);
        let provider = AuthServiceProvider::from_env();
        let mut config = Config::from_env(&env);
        provider.config(&mut config, &env);

        let resolved = config.get::<AuthConfig>().expect("auth config section");
        assert!(resolved.passkeys);
        assert_eq!(resolved.passkey.rp_id, "example.test");
        assert_eq!(resolved.passkey.rp_name, "Kit Passkeys");
        assert_eq!(
            resolved.passkey.allowed_origins,
            vec![
                "https://example.test".to_owned(),
                "https://app.example.test".to_owned(),
            ]
        );
        assert!(resolved.passkey.allow_insecure_localhost);
        assert_eq!(resolved.route_prefix, "/auth");
        assert_eq!(resolved.home_redirect, "/home");
        assert!(!resolved.email_verification);
        assert_eq!(resolved.totp.issuer, "Kit TOTP");
        resolved.validate().expect("env config validates");
        assert_eq!(provider.active_config(), *resolved);

        assert_eq!(config.mail.default, "smtp");
        assert_eq!(config.mail.from.email(), "noreply@example.test");
        assert_eq!(config.mail.from.name(), Some("Kit Mail"));
        assert!(lock(&provider.mail_config_error).is_none());

        let settings = provider.active_mail_settings().expect("resolved mail");
        let smtp = settings.smtp.as_ref().expect("smtp transport");
        assert_eq!(smtp.host, "smtp.example.test");
        assert_eq!(smtp.port, 2525);
        assert_eq!(smtp.tls, SmtpTlsMode::ImplicitTls);
        assert_eq!(smtp.ehlo_name.as_deref(), Some("kit.local"));
        let credentials = smtp.credentials.as_ref().expect("smtp credentials");
        assert_eq!(credentials.username, "mailer");
        assert_eq!(credentials.password, "smtp-secret");
        assert_eq!(smtp.from_address.as_deref(), Some("noreply@example.test"));
        assert_eq!(smtp.from_name.as_deref(), Some("Kit Mail"));
        settings.validate().expect("smtp settings validate");
    }

    #[test]
    fn from_env_honors_explicit_passkey_toggle_and_resend_driver() {
        let env = env_from(&[
            ("PASSKEY_RP_ID", "example.test"),
            ("PASSKEY_ALLOWED_ORIGINS", "https://example.test"),
            ("AUTH_PASSKEYS_ENABLED", "false"),
            ("MAIL_MAILER", "resend"),
            ("RESEND_API_KEY", "re_test_key"),
            ("MAIL_FROM_NAME", "Kit Auth"),
        ]);
        let provider = AuthServiceProvider::from_env();
        let mut config = Config::from_env(&env);
        provider.config(&mut config, &env);

        let resolved = config.get::<AuthConfig>().expect("auth config section");
        assert!(!resolved.passkeys);
        assert_eq!(config.mail.default, "resend");
        assert_eq!(config.mail.from.email(), DEFAULT_MAIL_FROM);
        assert_eq!(config.mail.from.name(), Some("Kit Auth"));
        assert!(lock(&provider.mail_config_error).is_none());
        let settings = provider.active_mail_settings().expect("resolved mail");
        assert_eq!(settings.resend_api_key.as_deref(), Some("re_test_key"));
    }

    #[test]
    fn from_env_captures_invalid_mail_config_for_boot() {
        let env = env_from(&[("MAIL_MAILER", "smtp"), ("SMTP_PORT", "0")]);
        let provider = AuthServiceProvider::from_env();
        let mut config = Config::from_env(&env);
        provider.config(&mut config, &env);

        assert!(lock(&provider.mail_config_error).is_some());
        let settings = provider.active_mail_settings().expect("resolved mail");
        assert!(settings.validate().is_err());
    }

    #[test]
    fn new_ignores_environment_and_keeps_explicit_config() {
        let env = env_from(&[
            ("PASSKEY_RP_ID", "example.test"),
            ("PASSKEY_ALLOWED_ORIGINS", "https://example.test"),
            ("MAIL_MAILER", "smtp"),
        ]);
        let explicit = AuthConfig::default()
            .with_passkeys(false)
            .with_route_prefix("/custom");
        let provider = AuthServiceProvider::new().with_config(explicit.clone());
        let mut config = Config::from_env(&Env::default());
        provider.config(&mut config, &env);

        assert_eq!(config.get::<AuthConfig>(), Some(&explicit));
        assert_eq!(config.mail.default, "log");
        assert!(provider.active_mail_settings().is_none());
    }

    #[test]
    fn from_env_rejects_unknown_mail_mailer() {
        let env = env_from(&[("MAIL_MAILER", "mailgun")]);
        let provider = AuthServiceProvider::from_env();
        let mut config = Config::from_env(&env);
        provider.config(&mut config, &env);

        let error = lock(&provider.mail_config_error)
            .clone()
            .expect("unknown MAIL_MAILER must be captured for boot");
        assert!(
            error.to_string().contains("MAIL_MAILER"),
            "unexpected error: {error}"
        );
    }

    #[test]
    fn from_env_reads_postmark_settings_with_custom_stream_base_url_and_timeout() {
        let env = env_from(&[
            ("MAIL_MAILER", "postmark"),
            ("POSTMARK_TOKEN", "pm-env-secret-token"),
            ("POSTMARK_MESSAGE_STREAM", "broadcast"),
            ("POSTMARK_BASE_URL", "https://pm.internal.test"),
            ("POSTMARK_TIMEOUT_SECS", "20"),
            ("MAIL_FROM_ADDRESS", "noreply@example.test"),
            ("MAIL_FROM_NAME", "Kit Mail"),
        ]);
        let provider = AuthServiceProvider::from_env();
        let mut config = Config::from_env(&env);
        provider.config(&mut config, &env);

        assert!(lock(&provider.mail_config_error).is_none());
        assert_eq!(config.mail.default, kit_core::mail_postmark::POSTMARK_DRIVER_NAME);
        assert_eq!(config.mail.from.email(), "noreply@example.test");
        assert_eq!(config.mail.from.name(), Some("Kit Mail"));

        let settings = provider.active_mail_settings().expect("resolved mail");
        assert_eq!(
            settings.postmark_message_stream.as_deref(),
            Some("broadcast")
        );
        assert_eq!(
            settings.postmark_base_url.as_deref(),
            Some("https://pm.internal.test")
        );
        assert_eq!(settings.postmark_timeout_secs, Some(20));

        let debug = format!("{settings:?}");
        assert!(!debug.contains("pm-env-secret-token"), "{debug}");
        assert!(debug.contains("[redacted]"), "{debug}");
    }

    #[test]
    fn from_env_rejects_postmark_without_token_or_invalid_timeout() {
        let missing_token = env_from(&[("MAIL_MAILER", "postmark")]);
        let provider = AuthServiceProvider::from_env();
        let mut config = Config::from_env(&missing_token);
        provider.config(&mut config, &missing_token);
        let error = lock(&provider.mail_config_error)
            .clone()
            .expect("missing POSTMARK_TOKEN must fail boot");
        assert!(
            error.to_string().contains("server token"),
            "unexpected error: {error}"
        );

        let bad_timeout = env_from(&[
            ("MAIL_MAILER", "postmark"),
            ("POSTMARK_TOKEN", "pm-env-secret-token"),
            ("POSTMARK_TIMEOUT_SECS", "abc"),
        ]);
        let provider = AuthServiceProvider::from_env();
        let mut config = Config::from_env(&bad_timeout);
        provider.config(&mut config, &bad_timeout);
        let error = lock(&provider.mail_config_error)
            .clone()
            .expect("invalid POSTMARK_TIMEOUT_SECS must fail boot");
        assert!(
            error.to_string().contains("POSTMARK_TIMEOUT_SECS"),
            "unexpected error: {error}"
        );
    }

    #[test]
    fn from_env_honors_auth_registration_enabled_toggle() {
        let disabled = env_from(&[("AUTH_REGISTRATION_ENABLED", "false")]);
        let provider = AuthServiceProvider::from_env();
        let mut config = Config::from_env(&disabled);
        provider.config(&mut config, &disabled);
        assert!(lock(&provider.env_config_error).is_none());
        let resolved = config.get::<AuthConfig>().expect("auth config");
        assert!(!resolved.registration_enabled);

        let invalid = env_from(&[("AUTH_REGISTRATION_ENABLED", "maybe")]);
        let provider = AuthServiceProvider::from_env();
        let mut config = Config::from_env(&invalid);
        provider.config(&mut config, &invalid);
        let error = lock(&provider.env_config_error)
            .clone()
            .expect("invalid AUTH_REGISTRATION_ENABLED must be captured for boot");
        assert!(
            error.to_string().contains("AUTH_REGISTRATION_ENABLED"),
            "unexpected error: {error}"
        );
    }

    #[test]
    fn from_env_rejects_unknown_smtp_tls() {
        let env = env_from(&[("MAIL_MAILER", "smtp"), ("SMTP_TLS", "ssl")]);
        let provider = AuthServiceProvider::from_env();
        let mut config = Config::from_env(&env);
        provider.config(&mut config, &env);

        let error = lock(&provider.mail_config_error)
            .clone()
            .expect("unknown SMTP_TLS must be captured for boot");
        assert!(
            error.to_string().contains("SMTP_TLS"),
            "unexpected error: {error}"
        );
    }

    #[test]
    fn from_env_rejects_invalid_passkeys_enabled_bool() {
        let env = env_from(&[("AUTH_PASSKEYS_ENABLED", "maybe")]);
        let provider = AuthServiceProvider::from_env();
        let mut config = Config::from_env(&env);
        provider.config(&mut config, &env);

        let error = lock(&provider.env_config_error)
            .clone()
            .expect("invalid AUTH_PASSKEYS_ENABLED must be captured for boot");
        assert!(
            error.to_string().contains("AUTH_PASSKEYS_ENABLED"),
            "unexpected error: {error}"
        );
    }

    /// Every optional appearance axis with the payload key it is read from and
    /// the allowlist that must accept it.
    fn appearance_axis_cases() -> Vec<(&'static str, &'static [&'static str])> {
        vec![
            ("themePreset", &VALID_THEME_PRESETS),
            ("themeStyle", &VALID_THEME_STYLES),
            ("themeRadius", &VALID_THEME_RADII),
            ("themeShadow", &VALID_THEME_SHADOWS),
            ("themeBorder", &VALID_THEME_BORDERS),
            ("themeFont", &VALID_THEME_FONTS),
            ("themeDensity", &VALID_THEME_DENSITIES),
            ("themeSidebar", &VALID_THEME_SIDEBARS),
            ("themeIconStroke", &VALID_THEME_ICON_STROKES),
        ]
    }

    fn appearance_axis_value<'a>(axes: &'a AppearanceThemeAxes, field: &str) -> Option<&'a str> {
        let stored = match field {
            "themePreset" => &axes.theme_preset,
            "themeStyle" => &axes.theme_style,
            "themeRadius" => &axes.theme_radius,
            "themeShadow" => &axes.theme_shadow,
            "themeBorder" => &axes.theme_border,
            "themeFont" => &axes.theme_font,
            "themeDensity" => &axes.theme_density,
            "themeSidebar" => &axes.theme_sidebar,
            "themeIconStroke" => &axes.theme_icon_stroke,
            other => panic!("unknown appearance axis {other}"),
        };
        stored.as_deref()
    }

    fn appearance_input(payload: &Value) -> Map<String, Value> {
        payload.as_object().cloned().expect("object payload")
    }

    fn parse_axes(payload: &Value) -> (AppearanceThemeAxes, ValidationErrors) {
        let input = appearance_input(payload);
        let mut errors = ValidationErrors::new();
        let axes = parse_appearance_theme_axes(&input, &mut errors);
        (axes, errors)
    }

    #[test]
    fn appearance_theme_axes_legacy_payload_produces_no_errors() {
        // Older clients (and `tests/pg_settings.rs`) omit every Theme Studio field.
        let (axes, errors) = parse_axes(&json!({
            "theme": "dark",
            "locale": "en",
            "timezone": "UTC",
        }));

        assert!(errors.is_empty(), "unexpected errors: {:?}", errors.iter().collect::<Vec<_>>());
        assert_eq!(axes, AppearanceThemeAxes::default());
    }

    #[test]
    fn appearance_theme_style_distinguishes_omitted_null_and_valid() {
        // Omitted: older clients keep whatever pack the session already holds.
        let (axes, errors) = parse_axes(&json!({"theme": "dark"}));
        assert!(errors.is_empty());
        assert_eq!(axes.theme_style, None);
        assert!(!clears_theme_style(&appearance_input(&json!({"theme": "dark"}))));

        // Explicit `null`: nothing is stored and the session key is cleared.
        let (axes, errors) = parse_axes(&json!({"theme": "dark", "themeStyle": null}));
        assert!(errors.is_empty());
        assert_eq!(axes.theme_style, None);
        assert!(clears_theme_style(&appearance_input(
            &json!({"theme": "dark", "themeStyle": null})
        )));

        // Valid pack: parsed for storage, never treated as a clear.
        let (axes, errors) = parse_axes(&json!({"theme": "dark", "themeStyle": "editorial"}));
        assert!(errors.is_empty());
        assert_eq!(axes.theme_style.as_deref(), Some("editorial"));
        assert!(!clears_theme_style(&appearance_input(
            &json!({"theme": "dark", "themeStyle": "editorial"})
        )));
    }

    #[test]
    fn appearance_theme_axes_accept_every_valid_value() {
        for (field, allowed) in appearance_axis_cases() {
            assert!(!allowed.is_empty(), "{field} has no allowlisted values");
            for value in allowed {
                let (axes, errors) = parse_axes(&json!({ field: value }));
                assert!(
                    errors.is_empty(),
                    "{field}={value} was rejected: {:?}",
                    errors.iter().collect::<Vec<_>>()
                );
                assert_eq!(
                    appearance_axis_value(&axes, field),
                    Some(*value),
                    "{field}={value} was not stored"
                );
            }

            // Surrounding whitespace is trimmed and the trimmed value is stored.
            let padded = format!("  {}  ", allowed[0]);
            let (axes, errors) = parse_axes(&json!({ field: padded }));
            assert!(errors.is_empty(), "{field} padded value was rejected");
            assert_eq!(appearance_axis_value(&axes, field), Some(allowed[0]));

            // Absent, `null`, empty and whitespace-only values preserve session state.
            for absent in [Value::Null, json!(""), json!("   ")] {
                let (axes, errors) = parse_axes(&json!({ field: absent }));
                assert!(
                    errors.is_empty(),
                    "{field}={absent} must not be an error: {:?}",
                    errors.iter().collect::<Vec<_>>()
                );
                assert_eq!(appearance_axis_value(&axes, field), None, "{field}={absent}");
            }
        }

        let (axes, errors) = parse_axes(&json!({}));
        assert!(errors.is_empty());
        assert_eq!(axes, AppearanceThemeAxes::default());
    }

    #[test]
    fn appearance_theme_axes_reject_invalid_and_non_string_values() {
        let rejected = [
            json!("not-a-valid-option"),
            json!("  bogus  "),
            json!(7),
            json!(true),
            json!(["default"]),
            json!({"value": "default"}),
        ];

        for (field, _) in appearance_axis_cases() {
            for value in &rejected {
                let (axes, errors) = parse_axes(&json!({ field: value }));
                assert!(
                    errors.has(field),
                    "{field}={value} must produce a `{field}` error"
                );
                assert_eq!(errors.get(field).len(), 1, "{field}={value}");
                assert!(
                    errors
                        .first(field)
                        .expect("message")
                        .ends_with("is invalid."),
                    "unexpected message for {field}: {:?}",
                    errors.first(field)
                );
                assert_eq!(
                    appearance_axis_value(&axes, field),
                    None,
                    "{field}={value} must not be stored"
                );
            }
        }
    }
}
