use kit_core::{
    ActorContext, FlashMessageDto, LocaleDto, ModuleRegistry, NavigationRegistry, ShellProps,
};
use laravel::http::{Request, StatusCode};
use laravel::inertia::{self, IntoProps, Props};

use crate::config::kit;

/// Shares the shell contract with every Inertia page.
pub struct HandleInertiaRequests;

impl inertia::Middleware for HandleInertiaRequests {
    async fn share(&self, request: &Request) -> laravel::Result<Props> {
        // The actor comes from server-side state only. `x-actor-*` request
        // headers are never trusted: the authentication slice populates this
        // context from the session.
        let actor = request
            .extension::<ActorContext>()
            .cloned()
            .unwrap_or_default();

        // `navigation` is filtered per actor, so a module contributes one entry
        // and the shell decides whether this actor sees it.
        let navigation = match laravel::resolve::<NavigationRegistry>().await {
            Ok(registry) => registry.visible_for(&actor),
            Err(_) => Vec::new(),
        };

        let installed_modules = match laravel::resolve::<ModuleRegistry>().await {
            Ok(registry) => registry.ids(),
            Err(_) => Vec::new(),
        };

        let accounts = crate::modules::registered::list_actor_accounts(&actor).await;
        let active_account = actor
            .active_account_id
            .and_then(|account_id| {
                accounts
                    .iter()
                    .find(|account| account.id == account_id)
                    .cloned()
            })
            .or_else(|| accounts.first().cloned());

        let flash = request
            .session()
            .ok()
            .and_then(|session| session.get::<FlashMessageDto>("flash"));

        let mut available_locales = vec![kit::DEFAULT_LOCALE.to_owned()];
        if !available_locales
            .iter()
            .any(|locale| locale.eq_ignore_ascii_case("pt-BR"))
        {
            available_locales.push("pt-BR".to_owned());
        }

        let can_simulate_notifications = !laravel::config()
            .app
            .env
            .as_str()
            .eq_ignore_ascii_case("production")
            && installed_modules.iter().any(|id| id == "notifications");
        let unread_notifications_count =
            crate::modules::registered::unread_notifications_count(&actor).await;
        let (active_flags, active_experiments) =
            crate::modules::registered::evaluated_flags_and_experiments(&actor).await;
        let registration_enabled = crate::modules::registered::registration_enabled();
        let telemetry = crate::config::telemetry::TelemetryConfig::from_env().to_public_dto(
            crate::config::telemetry::has_telemetry_consent_cookie(request.header("cookie")),
        );

        let mut props = ShellProps {
            app_name: laravel::config().app.name.clone(),
            account_mode: kit::ACCOUNT_MODE,
            auth: actor.to_auth_user_dto(),
            active_account,
            accounts,
            navigation,
            admin_navigation: crate::modules::registered::admin_navigation(&actor),
            flash,
            locale: LocaleDto {
                locale: actor.locale.locale.clone(),
                fallback_locale: actor.locale.fallback_locale.clone(),
                timezone: actor.locale.timezone.clone(),
                available_locales,
            },
            installed_modules,
        }
        .into_props()
        .map_err(|error| laravel::Error::new(StatusCode::INTERNAL_SERVER_ERROR, error))?;
        props.insert("unreadNotificationsCount", unread_notifications_count);
        props.insert("activeFlags", active_flags);
        props.insert("activeExperiments", active_experiments);
        props.insert("canSimulateNotifications", can_simulate_notifications);
        props.insert("registrationEnabled", registration_enabled);
        props.insert("telemetry", telemetry);
        Ok(props)
    }

    fn error_page(&self) -> Option<&str> {
        Some("Error")
    }
}
