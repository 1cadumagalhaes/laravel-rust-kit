//! Chooses the language of each `web` request before its handlers run.

use kit_core::ActorContext;
use laravel::http::{Next, Response, middleware};
use laravel::prelude::*;

/// The session key that remembers a visitor's language between requests.
///
/// Nothing in the kit writes it today: the signed-in actor's stored locale is
/// the durable preference, and an anonymous visitor is answered from
/// `Accept-Language`. The key exists so a deployment can pin a language for a
/// visitor without asking them to sign in.
const SESSION_LOCALE_KEY: &str = "locale";

/// Set the language of the request, and of everything it renders.
///
/// Runs inside the `web` group right after `bridge_auth_middleware`, so the
/// `ActorContext` and the session are both available. The language is resolved
/// in this order, first non-empty wins:
///
/// 1. `actor.locale.locale` — the locale saved in the signed-in user's row.
/// 2. The [`SESSION_LOCALE_KEY`] session value.
/// 3. `Accept-Language`, negotiated against the application's languages by
///    [`Request::preferred_locale`].
/// 4. `APP_LOCALE`, which the negotiation already falls back to.
///
/// The chosen tag is normalized, so `pt-BR`, `pt-br` and `pt_br` all name the
/// `lang/pt_BR.json` translations, and handed to [`laravel::lang::set_locale`]
/// for the rest of the request.
#[middleware]
pub async fn localize(request: Request, next: Next) -> Response {
    laravel::lang::set_locale(resolve_locale(&request));

    next.run(request).await
}

/// The language this request speaks, before normalization.
fn resolve_locale(request: &Request) -> String {
    let from_actor = request
        .extension::<ActorContext>()
        .map(|actor| actor.locale.locale.clone())
        .unwrap_or_default();
    let from_session = request
        .session()
        .ok()
        .and_then(|session| session.get::<String>(SESSION_LOCALE_KEY))
        .unwrap_or_default();
    let from_header = request.preferred_locale();

    [from_actor, from_session, from_header]
        .into_iter()
        .find(|locale| !locale.trim().is_empty())
        .map_or_else(
            || normalize(&laravel::config().app.locale),
            |locale| normalize(&locale),
        )
}

/// Spell a locale the way a `lang` file does: `pt_BR` for `pt-BR`, `pt-br` and
/// `pt_br`, and `en` left as it is.
///
/// A tag with more than two subtags, such as `zh-Hant-TW`, is returned as
/// trimmed, because the framework resolves it through its own fallback chain.
fn normalize(locale: &str) -> String {
    let locale = locale.trim();
    let mut subtags = locale.split(['-', '_']);

    match (subtags.next(), subtags.next(), subtags.next()) {
        (Some(language), Some(region), None) if !language.is_empty() && !region.is_empty() => {
            format!(
                "{}_{}",
                language.to_ascii_lowercase(),
                region.to_ascii_uppercase()
            )
        }
        _ => locale.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::normalize;

    #[test]
    fn locales_normalize_to_the_language_file_spelling() {
        assert_eq!(normalize("pt-BR"), "pt_BR");
        assert_eq!(normalize("pt-br"), "pt_BR");
        assert_eq!(normalize("pt_br"), "pt_BR");
        assert_eq!(normalize(" pt_BR "), "pt_BR");
        assert_eq!(normalize("en"), "en");
        assert_eq!(normalize("en-US"), "en_US");
        assert_eq!(normalize("zh-Hant-TW"), "zh-Hant-TW");
    }
}
