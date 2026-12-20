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
        let actor = ActorContext::default();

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

        let flash = request
            .session()
            .ok()
            .and_then(|session| session.get::<FlashMessageDto>("flash"));

        ShellProps {
            app_name: laravel::config().app.name.clone(),
            account_mode: kit::ACCOUNT_MODE,
            auth: actor.to_auth_user_dto(),
            active_account: None,
            accounts: Vec::new(),
            navigation,
            flash,
            locale: LocaleDto {
                locale: kit::DEFAULT_LOCALE.to_owned(),
                fallback_locale: kit::DEFAULT_LOCALE.to_owned(),
                timezone: kit::DEFAULT_TIMEZONE.to_owned(),
                available_locales: vec![kit::DEFAULT_LOCALE.to_owned()],
            },
            installed_modules,
        }
        .into_props()
        .map_err(|error| laravel::Error::new(StatusCode::INTERNAL_SERVER_ERROR, error))
    }

    fn error_page(&self) -> Option<&str> {
        Some("Error")
    }
}
