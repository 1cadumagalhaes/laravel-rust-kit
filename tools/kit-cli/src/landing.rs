//! Opt-in standalone landing page (`--landing`) staging and template rendering.
//!
//! Keeps `templates/landing/**` embedded standalone under `landing/` inside the
//! generated application without running Node during `kit new`. The generated
//! `npm run build` compiles `landing/` into `public/landing/` (with
//! `--asset-base /landing/`), and the Rust server serves that compiled HTML at
//! `GET /` while propagating `data-lp-theme` and `data-default-scheme` parsed
//! from the single compiled `public/landing/index.html` into Inertia's root
//! view (no duplicate theme configuration).

use std::collections::BTreeMap;

use serde_json::Value;

use crate::LANDING_FILES;
use crate::errors::KitError;
use crate::manifest::validate_relative_path;

pub const BUILD_LANDING_SCRIPT: &str =
    "node landing/build.mjs public/landing --asset-base /landing/";
pub const BUILD_LANDING_SHOWCASE_SCRIPT: &str =
    "node landing/build.mjs public/landing --asset-base /landing/ --showcase";
pub const BUILD_WITH_LANDING_SCRIPT: &str = "npm run build:landing && vite build";

/// Conversion modes accepted by `landing/build.mjs` and `content.default.mjs`.
pub const VALID_LANDING_MODES: &[&str] = &["waitlist", "lead", "sale", "pwyw"];

/// Normalize and validate a landing page conversion mode.
///
/// Matching is case-insensitive and ignores surrounding whitespace so CLI input
/// such as `" PWYW "` resolves to the canonical lowercase mode the compiler
/// expects.
///
/// # Errors
///
/// Returns [`KitError::InvalidOption`] when `mode` is not one of
/// [`VALID_LANDING_MODES`].
pub fn validate_landing_mode(mode: &str) -> Result<&'static str, KitError> {
    let normalized = mode.trim().to_ascii_lowercase();
    VALID_LANDING_MODES
        .iter()
        .copied()
        .find(|candidate| *candidate == normalized)
        .ok_or_else(|| KitError::InvalidOption {
            message: format!(
                "unsupported landing mode `{mode}` (expected one of: {})",
                VALID_LANDING_MODES.join(", ")
            ),
        })
}

const LANDING_CONFIG_RS: &str = r##"//! Compiled landing page reader and theme attribute propagation.
//!
//! The landing page build configuration (`landing/content.default.mjs` or a
//! custom `--config` passed to `landing/build.mjs`) is the single source of
//! truth for the landing page theme (`data-lp-theme`) and default color scheme
//! (`data-default-scheme`). This module reads those values directly from the
//! compiled `public/landing/index.html` so no theme setting is duplicated in
//! Rust or in `resources/views/app.html`.

use std::fs;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use std::time::SystemTime;

/// Allowlisted theme attributes extracted from `public/landing/index.html`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LpThemeAttrs {
    pub theme: &'static str,
    pub default_scheme: &'static str,
}

impl Default for LpThemeAttrs {
    fn default() -> Self {
        Self {
            theme: "precision",
            default_scheme: "system",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FileStamp {
    Missing,
    Present { modified: SystemTime, len: u64 },
}

struct DebugCache {
    path: PathBuf,
    stamp: FileStamp,
    html: Option<String>,
    attrs: LpThemeAttrs,
}

fn landing_index_path() -> PathBuf {
    let base_path =
        std::env::var("APP_BASE_PATH").unwrap_or_else(|_| env!("CARGO_MANIFEST_DIR").to_owned());
    PathBuf::from(base_path).join("public/landing/index.html")
}

fn read_landing_html_from_disk() -> Option<String> {
    fs::read_to_string(landing_index_path()).ok()
}

fn read_debug_cached() -> (Option<String>, LpThemeAttrs) {
    static CACHE: Mutex<Option<DebugCache>> = Mutex::new(None);

    let path = landing_index_path();
    let current_stamp = match fs::metadata(&path) {
        Ok(meta) => meta
            .modified()
            .ok()
            .map(|modified| FileStamp::Present {
                modified,
                len: meta.len(),
            }),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Some(FileStamp::Missing),
        Err(_) => None,
    };

    if let Some(stamp) = current_stamp {
        let guard = CACHE.lock().unwrap_or_else(|err| err.into_inner());
        if let Some(cached) = guard.as_ref() {
            if cached.path == path && cached.stamp == stamp {
                return (cached.html.clone(), cached.attrs);
            }
        }
    }

    let html = if current_stamp == Some(FileStamp::Missing) {
        None
    } else {
        fs::read_to_string(&path).ok()
    };
    let attrs = html
        .as_deref()
        .map_or_else(LpThemeAttrs::default, parse_theme_attrs);

    if let Some(stamp) = current_stamp {
        let mut guard = CACHE.lock().unwrap_or_else(|err| err.into_inner());
        *guard = Some(DebugCache {
            path,
            stamp,
            html: html.clone(),
            attrs,
        });
    }

    (html, attrs)
}

/// Return the compiled `public/landing/index.html`, if it has been built.
///
/// Outside `APP_DEBUG=true`, the compiled document is cached in process memory
/// on first read, matching Laravel Rust's root-view caching behavior. Restart
/// the server after rebuilding `public/landing/` in production. When
/// `APP_DEBUG=true`, the file is re-read only when its `(mtime, len)` changes.
#[must_use]
pub fn landing_html() -> Option<String> {
    if laravel::config().app.debug {
        return read_debug_cached().0;
    }
    static CACHED: OnceLock<Option<String>> = OnceLock::new();
    CACHED.get_or_init(read_landing_html_from_disk).clone()
}

/// Return the allowlisted theme and color-scheme attributes matching the
/// compiled landing page.
#[must_use]
pub fn theme_attrs() -> LpThemeAttrs {
    if laravel::config().app.debug {
        return read_debug_cached().1;
    }
    static CACHED: OnceLock<LpThemeAttrs> = OnceLock::new();
    *CACHED.get_or_init(|| {
        landing_html()
            .as_deref()
            .map_or_else(LpThemeAttrs::default, parse_theme_attrs)
    })
}

/// Format allowlisted HTML attributes for the root `<html>` element.
#[must_use]
pub fn root_attrs_html(attrs: LpThemeAttrs) -> String {
    let scheme_class = match attrs.default_scheme {
        "dark" => " class=\"dark\"",
        "light" => " class=\"light\"",
        _ => "",
    };
    format!(
        " data-lp-theme=\"{}\" data-default-scheme=\"{}\"{scheme_class}",
        attrs.theme, attrs.default_scheme
    )
}

/// Parse `data-lp-theme` and `data-default-scheme` from the `<html>` start tag.
///
/// Unknown values fall back to `precision` / `system` so malformed or edited
/// HTML can never inject arbitrary markup into the Inertia root view.
#[must_use]
pub fn parse_theme_attrs(html: &str) -> LpThemeAttrs {
    let Some(start_tag) = extract_html_start_tag(html) else {
        return LpThemeAttrs::default();
    };
    let theme = match extract_attr(start_tag, "data-lp-theme") {
        Some("precision") => "precision",
        Some("editorial") => "editorial",
        Some("playful") => "playful",
        _ => "precision",
    };
    let default_scheme = match extract_attr(start_tag, "data-default-scheme") {
        Some("light") => "light",
        Some("dark") => "dark",
        Some("system") => "system",
        _ => "system",
    };
    LpThemeAttrs {
        theme,
        default_scheme,
    }
}

fn extract_html_start_tag(html: &str) -> Option<&str> {
    let bytes = html.as_bytes();
    let mut i = 0usize;
    while i + 5 <= bytes.len() {
        if bytes[i] == b'<'
            && bytes[i + 1..i + 5].eq_ignore_ascii_case(b"html")
            && bytes
                .get(i + 5)
                .is_some_and(|b| b.is_ascii_whitespace() || *b == b'>')
        {
            let rest = &html[i + 5..];
            let end = rest.find('>')?;
            return Some(&rest[..end]);
        }
        i += 1;
    }
    None
}

fn extract_attr<'a>(tag_attrs: &'a str, name: &str) -> Option<&'a str> {
    let mut rest = tag_attrs;
    while !rest.is_empty() {
        rest = rest.trim_start();
        if rest.is_empty() {
            break;
        }
        let name_end = rest
            .find(|c: char| c.is_ascii_whitespace() || c == '=')
            .unwrap_or(rest.len());
        let attr_name = &rest[..name_end];
        rest = rest[name_end..].trim_start();

        let value = if let Some(after_eq) = rest.strip_prefix('=') {
            let after_eq = after_eq.trim_start();
            if let Some(quoted) = after_eq.strip_prefix('"') {
                let end = quoted.find('"')?;
                rest = &quoted[end + 1..];
                &quoted[..end]
            } else if let Some(quoted) = after_eq.strip_prefix('\'') {
                let end = quoted.find('\'')?;
                rest = &quoted[end + 1..];
                &quoted[..end]
            } else {
                let end = after_eq
                    .find(|c: char| c.is_ascii_whitespace())
                    .unwrap_or(after_eq.len());
                rest = &after_eq[end..];
                &after_eq[..end]
            }
        } else {
            ""
        };

        if attr_name.eq_ignore_ascii_case(name) {
            return Some(value);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::{LpThemeAttrs, parse_theme_attrs, root_attrs_html};

    #[test]
    fn parses_editorial_dark_attrs() {
        let html = r#"<!doctype html><html lang="en" data-lp-theme="editorial" data-lp-mode="sale" data-default-scheme="dark" class="dark"><head></head></html>"#;
        let attrs = parse_theme_attrs(html);
        assert_eq!(
            attrs,
            LpThemeAttrs {
                theme: "editorial",
                default_scheme: "dark",
            }
        );
        assert_eq!(
            root_attrs_html(attrs),
            r#" data-lp-theme="editorial" data-default-scheme="dark" class="dark""#
        );
    }

    #[test]
    fn parses_single_quotes_and_ignores_prefixed_attrs() {
        let html = r#"<HTML x-data-lp-theme="playful" data-lp-theme='playful' data-default-scheme='light'>"#;
        let attrs = parse_theme_attrs(html);
        assert_eq!(
            attrs,
            LpThemeAttrs {
                theme: "playful",
                default_scheme: "light",
            }
        );
        assert_eq!(
            root_attrs_html(attrs),
            r#" data-lp-theme="playful" data-default-scheme="light" class="light""#
        );
    }

    #[test]
    fn parses_pwyw_mode_attrs() {
        let html = r#"<!doctype html><html lang="en" data-lp-theme="playful" data-lp-mode="pwyw" data-default-scheme="system"><head></head></html>"#;
        let attrs = parse_theme_attrs(html);
        assert_eq!(
            attrs,
            LpThemeAttrs {
                theme: "playful",
                default_scheme: "system",
            }
        );
        assert_eq!(
            root_attrs_html(attrs),
            r#" data-lp-theme="playful" data-default-scheme="system""#
        );
    }

    #[test]
    fn falls_back_on_unknown_or_injected_values() {
        let html = r#"<html data-lp-theme="evil\"><script>" data-default-scheme="neon">"#;
        let attrs = parse_theme_attrs(html);
        assert_eq!(attrs, LpThemeAttrs::default());
        assert_eq!(
            root_attrs_html(attrs),
            r#" data-lp-theme="precision" data-default-scheme="system""#
        );
    }
}
"##;

const WELCOME_SHOW_FN_RS: &str = r#"/// The public landing page.
///
/// Serves the compiled static SEO HTML (`public/landing/index.html`) for
/// standard browser visits. Inertia SPA visits (`X-Inertia: true`) receive
/// `409 Conflict` with `X-Inertia-Location: /` so the browser performs a full
/// document load instead of trying to parse HTML as an Inertia JSON payload.
pub async fn show(request: Request) -> Response {
    if request
        .header("x-inertia")
        .is_some_and(|value| value.eq_ignore_ascii_case("true"))
    {
        return Response::new("")
            .with_status(StatusCode::CONFLICT)
            .with_header("x-inertia-location", "/");
    }

    match landing::landing_html() {
        Some(html) => Response::new(Html::raw(html)),
        None => Response::new("Landing page has not been built yet. Run `npm run build`.")
            .with_status(StatusCode::SERVICE_UNAVAILABLE),
    }
}"#;

const HANDLE_INERTIA_REQUESTS_RS: &str = r#"use kit_core::{
    ActorContext, FlashMessageDto, LocaleDto, ModuleRegistry, NavigationRegistry, ShellProps,
};
use laravel::http::{Request, StatusCode};
use laravel::inertia::{self, IntoProps, Props, RootPage};
use laravel::view::Html;

use crate::config::{kit, landing};

/// Shares the shell contract with every Inertia page and propagates the
/// compiled landing page theme (`data-lp-theme` / `data-default-scheme`) onto
/// the root HTML element.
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

    fn root_view(&self, page: &RootPage<'_>) -> laravel::Result<Html> {
        let attrs = landing::theme_attrs();
        page.view("app")
            .with_html("lp_root_attrs", Html::raw(landing::root_attrs_html(attrs)))
            .render()
    }

    fn error_page(&self) -> Option<&str> {
        Some("Error")
    }
}
"#;

const GENERATED_LANDING_DOC: &str = r#"# Landing Page Integration

This application was generated with `kit-cli new --landing`. Only the standalone landing page compiler and assets (excluding the `originals/` design gallery and `*.test.mjs` tests) were copied into [`landing/`](../landing/) and are owned entirely by this repository.

## Build commands

- `npm run build:landing` — runs `node landing/build.mjs public/landing --asset-base /landing/` (production build, showcase excluded).
- `npm run build:landing:showcase` — runs the same compiler with `--showcase` to emit the opt-in `noindex, nofollow` 3×4 preview under `public/landing/showcase/`.
- `npm run build` — compiles the landing page first, then runs `vite build`.

## Single-source theme propagation

Configure `theme` (`precision`, `editorial`, or `playful`), `mode` (`waitlist`, `lead`, `sale`, or `pwyw`), and `defaultScheme` (`system`, `light`, or `dark`) in `landing/content.default.mjs` (or via a `--config` file passed to `build:landing`). There is no duplicate theme setting in `src/config/kit.rs` or `resources/views/app.html`.

1. `npm run build` emits `public/landing/index.html` (with `data-lp-theme` and `data-default-scheme` on `<html>`) and `public/landing/assets/theme.css`.
2. `resources/views/app.html` loads `/landing/assets/theme.css` and `/landing/assets/theme-init.js` before Vite's stylesheet so semantic tokens (`--background`, `--foreground`, `--primary`, `--sidebar`, `--border`, `--radius`, etc.) and any manual scheme preference apply pre-paint under strict `script-src 'self'`.
3. `src/config/landing.rs` reads `data-lp-theme` and `data-default-scheme` from `public/landing/index.html` (strictly allowlisted, cached outside `APP_DEBUG=true`) and `HandleInertiaRequests::root_view` stamps them onto `<html>` (plus `class="dark"` or `class="light"` when explicit).
4. When landing is enabled (`data-lp-theme` / `data-default-scheme` on `<html>`), the frontend theme helper shares manual light/dark/system changes bidirectionally across the landing page and the app via `localStorage['lrk-landing:scheme']`, falls back to the shell's legacy key (`vue-shell:theme`, `react-shell:theme`, or `svelte-shell:theme`) when absent, and finally falls back to `data-default-scheme`. User presets (`data-theme`) remain in a separate attribute namespace so explicit overrides in Settings → Appearance continue to work. Apps generated without `--landing` continue using only their shell key.

Note: In production (`APP_DEBUG=false`), restart the server after rebuilding `public/landing/` so the cached HTML and parsed theme attributes refresh.

## Routing and Inertia navigation

- `GET /` (standard browser request) returns `public/landing/index.html` as `text/html; charset=utf-8`. If it has not been built yet, `GET /` returns `503 Service Unavailable`.
- `GET /` with `X-Inertia: true` returns `409 Conflict` with `X-Inertia-Location: /` so Inertia `<Link href="/">` performs a clean full-page load to the static SEO landing page.
- `/login`, `/register`, `/dashboard`, and all other application routes keep standard Inertia navigation.
- Static assets under `public/landing/assets/*` are served automatically at `/landing/assets/*`.

## Docker and deployment

`Dockerfile` copies `landing/` into the `frontend` build stage before `npm run build`, and copies `/app/public/landing` from `frontend` into the `runtime` stage alongside `/app/public/build`.

`public/landing/` is ignored in `.gitignore` and `.dockerignore` because it is a build artifact.

## Content Security Policy

The compiled landing page uses external scripts (`/landing/assets/theme-init.js`, `/landing/assets/landing.js`) and zero inline executable scripts or event handlers, matching the strict `script-src 'self'` policy in `src/http/middleware/security_headers.rs`.

Default conversion forms run in safe `demo: true` mode. When switching `demo: false` with an external `https://` form `action`, update `form-action` in `src/http/middleware/security_headers.rs` to allow that origin.
"#;

/// Stage the embedded standalone `templates/landing` module and wire it into
/// `package.json`, `Dockerfile`, ignore files, `app.html`, `src/config/landing.rs`,
/// `welcome.rs`, and `HandleInertiaRequests`.
///
/// # Errors
///
/// Returns [`KitError::MissingTemplate`] if `LANDING_FILES` is empty, or
/// [`KitError::InvalidOption`] if expected template files are missing or
/// malformed.
pub fn stage_landing_integration(staged: &mut BTreeMap<String, Vec<u8>>) -> Result<(), KitError> {
    stage_landing_integration_with_mode(staged, None)
}

/// Stage the embedded standalone `templates/landing` module with an optional
/// conversion mode (`waitlist`, `lead`, `sale`, or `pwyw`) passed to
/// `landing/build.mjs` via `--mode`.
///
/// # Errors
///
/// Returns [`KitError::InvalidOption`] if `landing_mode` is unsupported or
/// expected template files are missing/malformed, or
/// [`KitError::MissingTemplate`] if `LANDING_FILES` is empty.
pub fn stage_landing_integration_with_mode(
    staged: &mut BTreeMap<String, Vec<u8>>,
    landing_mode: Option<&str>,
) -> Result<(), KitError> {
    let validated_mode = landing_mode.map(validate_landing_mode).transpose()?;
    if LANDING_FILES.is_empty() {
        return Err(KitError::MissingTemplate {
            module: "landing".to_owned(),
            path: "templates/landing (no landing files were embedded at build time)".to_owned(),
        });
    }

    for (raw_rel, bytes) in LANDING_FILES {
        let rel = raw_rel.replace('\\', "/");
        let rel = rel.strip_prefix("./").unwrap_or(&rel);
        validate_relative_path(rel, "templates/landing")?;
        staged.insert(format!("landing/{rel}"), bytes.to_vec());
    }

    patch_package_json(staged, validated_mode)?;
    patch_dockerfile(staged)?;
    patch_ignore_file(staged, ".gitignore", "/public/build/", "/public/landing/")?;
    patch_ignore_file(staged, ".dockerignore", "public/build/", "public/landing/")?;
    patch_app_html(staged)?;
    patch_config_mod(staged)?;
    patch_welcome_handler(staged)?;

    staged.insert(
        "src/config/landing.rs".to_owned(),
        LANDING_CONFIG_RS.as_bytes().to_vec(),
    );
    staged.insert(
        "src/http/middleware/handle_inertia_requests.rs".to_owned(),
        HANDLE_INERTIA_REQUESTS_RS.as_bytes().to_vec(),
    );
    staged.insert(
        "docs/landing.md".to_owned(),
        GENERATED_LANDING_DOC.as_bytes().to_vec(),
    );

    Ok(())
}

fn read_staged_utf8(staged: &BTreeMap<String, Vec<u8>>, path: &str) -> Result<String, KitError> {
    let bytes = staged
        .get(path)
        .ok_or_else(|| KitError::InvalidOption {
            message: format!("--landing requires `{path}` in the selected template"),
        })?;
    std::str::from_utf8(bytes)
        .map(str::to_owned)
        .map_err(|err| KitError::InvalidOption {
            message: format!("template `{path}` is not valid UTF-8: {err}"),
        })
}

fn patch_package_json(
    staged: &mut BTreeMap<String, Vec<u8>>,
    landing_mode: Option<&str>,
) -> Result<(), KitError> {
    let raw = read_staged_utf8(staged, "package.json")?;
    let mut pkg: Value = serde_json::from_str(&raw).map_err(|err| KitError::InvalidOption {
        message: format!("cannot parse template `package.json`: {err}"),
    })?;
    let scripts = pkg
        .get_mut("scripts")
        .and_then(Value::as_object_mut)
        .ok_or_else(|| KitError::InvalidOption {
            message: "template `package.json` is missing a `scripts` object".to_owned(),
        })?;
    let build_landing_script = match landing_mode {
        Some(mode) => format!("{BUILD_LANDING_SCRIPT} --mode {mode}"),
        None => BUILD_LANDING_SCRIPT.to_owned(),
    };
    scripts.insert(
        "build:landing".to_owned(),
        Value::String(build_landing_script),
    );
    scripts.insert(
        "build:landing:showcase".to_owned(),
        Value::String(BUILD_LANDING_SHOWCASE_SCRIPT.to_owned()),
    );
    scripts.insert(
        "build".to_owned(),
        Value::String(BUILD_WITH_LANDING_SCRIPT.to_owned()),
    );
    let mut rendered = serde_json::to_string_pretty(&pkg).map_err(|err| KitError::InvalidOption {
        message: format!("cannot serialize patched `package.json`: {err}"),
    })?;
    rendered.push('\n');
    staged.insert("package.json".to_owned(), rendered.into_bytes());
    Ok(())
}

fn patch_dockerfile(staged: &mut BTreeMap<String, Vec<u8>>) -> Result<(), KitError> {
    let mut text = read_staged_utf8(staged, "Dockerfile")?;
    let run_build = "RUN npm run build";
    if !text.contains(run_build) {
        return Err(KitError::InvalidOption {
            message: "template `Dockerfile` is missing `RUN npm run build`".to_owned(),
        });
    }
    if !text.contains("COPY landing ./landing") {
        text = text.replacen(run_build, "COPY landing ./landing\nRUN npm run build", 1);
    }
    let copy_build = "COPY --from=frontend /app/public/build /app/public/build";
    if !text.contains(copy_build) {
        return Err(KitError::InvalidOption {
            message: format!("template `Dockerfile` is missing `{copy_build}`"),
        });
    }
    if !text.contains("/app/public/landing") {
        text = text.replacen(
            copy_build,
            "COPY --from=frontend /app/public/build /app/public/build\nCOPY --from=frontend /app/public/landing /app/public/landing",
            1,
        );
    }
    staged.insert("Dockerfile".to_owned(), text.into_bytes());
    Ok(())
}

fn patch_ignore_file(
    staged: &mut BTreeMap<String, Vec<u8>>,
    path: &str,
    anchor: &str,
    entry: &str,
) -> Result<(), KitError> {
    let mut text = read_staged_utf8(staged, path)?;
    if text.lines().any(|line| line.trim() == entry) {
        return Ok(());
    }
    if text.contains(anchor) {
        text = text.replacen(anchor, &format!("{anchor}\n{entry}"), 1);
    } else {
        if !text.ends_with('\n') {
            text.push('\n');
        }
        text.push_str(entry);
        text.push('\n');
    }
    staged.insert(path.to_owned(), text.into_bytes());
    Ok(())
}

fn patch_app_html(staged: &mut BTreeMap<String, Vec<u8>>) -> Result<(), KitError> {
    let mut text = read_staged_utf8(staged, "resources/views/app.html")?;
    if !text.contains("<html lang=\"en\">") {
        return Err(KitError::InvalidOption {
            message: "template `resources/views/app.html` is missing `<html lang=\"en\">`"
                .to_owned(),
        });
    }
    text = text.replacen("<html lang=\"en\">", "<html lang=\"en\"{{ lp_root_attrs }}>", 1);

    let vite_anchor = "        {{ vite";
    if !text.contains(vite_anchor) {
        return Err(KitError::InvalidOption {
            message: "template `resources/views/app.html` is missing `{{ vite... }}`".to_owned(),
        });
    }
    let mut head_inject = String::new();
    if !text.contains("/landing/assets/theme.css") {
        head_inject.push_str("        <link rel=\"stylesheet\" href=\"/landing/assets/theme.css\">\n");
    }
    if !text.contains("/landing/assets/theme-init.js") {
        head_inject.push_str("        <script src=\"/landing/assets/theme-init.js\"></script>\n");
    }
    if !head_inject.is_empty() {
        head_inject.push('\n');
        head_inject.push_str(vite_anchor);
        text = text.replacen(vite_anchor, &head_inject, 1);
    }
    staged.insert("resources/views/app.html".to_owned(), text.into_bytes());
    Ok(())
}

fn patch_config_mod(staged: &mut BTreeMap<String, Vec<u8>>) -> Result<(), KitError> {
    let mut text = read_staged_utf8(staged, "src/config/mod.rs")?;
    if !text.contains("pub mod landing;") {
        if !text.ends_with('\n') {
            text.push('\n');
        }
        text.push_str("pub mod landing;\n");
    }
    staged.insert("src/config/mod.rs".to_owned(), text.into_bytes());
    Ok(())
}

fn find_matching_brace(text: &str, open_brace_idx: usize) -> Option<usize> {
    let mut depth = 0usize;
    for (offset, ch) in text[open_brace_idx..].char_indices() {
        match ch {
            '{' => depth += 1,
            '}' => {
                depth = depth.checked_sub(1)?;
                if depth == 0 {
                    return Some(open_brace_idx + offset);
                }
            }
            _ => {}
        }
    }
    None
}

fn patch_welcome_handler(staged: &mut BTreeMap<String, Vec<u8>>) -> Result<(), KitError> {
    let path = "src/http/handlers/welcome.rs";
    let mut text = read_staged_utf8(staged, path)?;

    if !text.contains("use laravel::http::{Request, Response, StatusCode};") {
        let http_import = "use laravel::http::Request;";
        if !text.contains(http_import) {
            return Err(KitError::InvalidOption {
                message: format!("template `{path}` is missing `{http_import}`"),
            });
        }
        text = text.replacen(
            http_import,
            "use laravel::http::{Request, Response, StatusCode};",
            1,
        );
    }

    if !text.contains("use laravel::view::Html;") {
        let inertia_import = "use laravel::inertia::{self, Page, props};";
        if !text.contains(inertia_import) {
            return Err(KitError::InvalidOption {
                message: format!("template `{path}` is missing `{inertia_import}`"),
            });
        }
        text = text.replacen(
            inertia_import,
            &format!("{inertia_import}\nuse laravel::view::Html;"),
            1,
        );
    }

    if !text.contains("use crate::config::{kit, landing};") {
        let kit_import = "use crate::config::kit;";
        if !text.contains(kit_import) {
            return Err(KitError::InvalidOption {
                message: format!("template `{path}` is missing `{kit_import}`"),
            });
        }
        text = text.replacen(kit_import, "use crate::config::{kit, landing};", 1);
    }

    if !text.contains("pub async fn show(request: Request) -> Response {") {
        let doc_and_sig = "/// The public landing page.\npub async fn show() -> Page {";
        let sig_only = "pub async fn show() -> Page {";
        let (replace_start, sig_start) = if let Some(idx) = text.find(doc_and_sig) {
            (idx, idx + "/// The public landing page.\n".len())
        } else if let Some(idx) = text.find(sig_only) {
            (idx, idx)
        } else {
            return Err(KitError::InvalidOption {
                message: format!("template `{path}` is missing `{sig_only}`"),
            });
        };
        let open_brace = sig_start + sig_only.len() - 1;
        let close_brace = find_matching_brace(&text, open_brace).ok_or_else(|| {
            KitError::InvalidOption {
                message: format!("template `{path}` has an unclosed `{sig_only}` block"),
            }
        })?;
        text.replace_range(replace_start..=close_brace, WELCOME_SHOW_FN_RS);
    }

    staged.insert(path.to_owned(), text.into_bytes());
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::{
        BUILD_LANDING_SCRIPT, GENERATED_LANDING_DOC, HANDLE_INERTIA_REQUESTS_RS,
        LANDING_CONFIG_RS, VALID_LANDING_MODES, patch_welcome_handler,
        stage_landing_integration_with_mode, validate_landing_mode,
    };
    use crate::errors::KitError;

    const VUE_WELCOME_RS: &str =
        include_str!("../../../templates/vue-shell/src/http/handlers/welcome.rs");

    #[test]
    fn patch_welcome_handler_updates_show_and_preserves_rest_verbatim() {
        let mut staged = BTreeMap::new();
        staged.insert(
            "src/http/handlers/welcome.rs".to_owned(),
            VUE_WELCOME_RS.as_bytes().to_vec(),
        );

        patch_welcome_handler(&mut staged).expect("patch welcome.rs");
        let patched = String::from_utf8(staged["src/http/handlers/welcome.rs"].clone())
            .expect("valid UTF-8");

        assert!(patched.contains("use laravel::http::{Request, Response, StatusCode};"));
        assert!(patched.contains("use laravel::view::Html;"));
        assert!(patched.contains("use crate::config::{kit, landing};"));
        assert!(!patched.contains("pub async fn show() -> Page {"));
        assert!(patched.contains("pub async fn show(request: Request) -> Response {"));
        assert!(patched.contains("x-inertia-location"));
        assert!(patched.contains("landing::landing_html()"));
        assert!(patched.contains("StatusCode::SERVICE_UNAVAILABLE"));

        // `dashboard()` and `query_param()` must remain byte-for-byte identical.
        let marker = "/// The signed-in dashboard.";
        let original_tail = VUE_WELCOME_RS
            .split_once(marker)
            .expect("template contains dashboard")
            .1;
        let patched_tail = patched
            .split_once(marker)
            .expect("patched contains dashboard")
            .1;
        assert_eq!(patched_tail, original_tail);

        // Calling again is a no-op.
        patch_welcome_handler(&mut staged).expect("idempotent re-patch");
        let repatched = String::from_utf8(staged["src/http/handlers/welcome.rs"].clone())
            .expect("valid UTF-8");
        assert_eq!(repatched, patched);
    }

    #[test]
    fn patch_welcome_handler_errors_when_show_missing() {
        let mut staged = BTreeMap::new();
        staged.insert(
            "src/http/handlers/welcome.rs".to_owned(),
            b"use laravel::http::Request;\nuse laravel::inertia::{self, Page, props};\nuse crate::config::kit;\n"
                .to_vec(),
        );
        assert!(patch_welcome_handler(&mut staged).is_err());
    }

    #[test]
    fn validate_landing_mode_accepts_every_supported_mode() {
        assert_eq!(VALID_LANDING_MODES, &["waitlist", "lead", "sale", "pwyw"]);
        for mode in VALID_LANDING_MODES {
            assert_eq!(
                validate_landing_mode(mode).expect("supported mode"),
                *mode,
                "mode `{mode}` must be accepted"
            );
        }
        assert_eq!(
            validate_landing_mode(" PWYW ").expect("trimmed mode"),
            "pwyw"
        );
        assert_eq!(
            validate_landing_mode("Waitlist").expect("cased mode"),
            "waitlist"
        );
    }

    #[test]
    fn validate_landing_mode_rejects_unknown_values() {
        for bad in [
            "",
            "   ",
            "pricing",
            "waitlists",
            "sale mode",
            "trial",
            "checkout",
        ] {
            let err = validate_landing_mode(bad).expect_err("unknown mode must be rejected");
            assert!(matches!(err, KitError::InvalidOption { .. }));
        }
        let err = validate_landing_mode("pricing").expect_err("unknown mode");
        let message = err.to_string();
        assert!(message.contains("unsupported landing mode"), "{message}");
        assert!(message.contains("pwyw"), "{message}");
    }

    #[test]
    fn generated_landing_doc_documents_pwyw_and_the_3x4_matrix() {
        assert!(GENERATED_LANDING_DOC.contains("3×4"));
        assert!(!GENERATED_LANDING_DOC.contains("3×3"));
        assert!(GENERATED_LANDING_DOC.contains("`pwyw`"));
        assert!(GENERATED_LANDING_DOC.contains("`mode` (`waitlist`, `lead`, `sale`, or `pwyw`)"));
    }

    #[test]
    fn embedded_landing_reader_template_covers_pwyw_mode_markup() {
        // The generated `src/config/landing.rs` owns `parse_theme_attrs`; its own
        // unit test must keep parsing documents emitted with `mode: pwyw`.
        assert!(LANDING_CONFIG_RS.contains("data-lp-mode=\"pwyw\""));
        assert!(LANDING_CONFIG_RS.contains("fn parses_pwyw_mode_attrs()"));
    }

    fn minimal_landing_staged() -> BTreeMap<String, Vec<u8>> {
        let mut staged = BTreeMap::new();
        staged.insert(
            "package.json".to_owned(),
            br#"{"name":"demo","scripts":{"build":"vite build"}}"#.to_vec(),
        );
        staged.insert(
            "Dockerfile".to_owned(),
            b"RUN npm run build\nCOPY --from=frontend /app/public/build /app/public/build\n"
                .to_vec(),
        );
        staged.insert(".gitignore".to_owned(), b"/public/build/\n".to_vec());
        staged.insert(".dockerignore".to_owned(), b"public/build/\n".to_vec());
        staged.insert(
            "resources/views/app.html".to_owned(),
            b"<html lang=\"en\"><head>\n        {{ vite }}\n</head></html>".to_vec(),
        );
        staged.insert(
            "src/config/mod.rs".to_owned(),
            b"pub mod kit;\n".to_vec(),
        );
        staged.insert(
            "src/http/handlers/welcome.rs".to_owned(),
            VUE_WELCOME_RS.as_bytes().to_vec(),
        );
        staged
    }

    #[test]
    fn stage_landing_integration_with_mode_sets_mode_flag_and_normalizes() {
        for (input, expected_suffix) in [
            (None, ""),
            (Some("pwyw"), " --mode pwyw"),
            (Some(" PWYW "), " --mode pwyw"),
        ] {
            let mut staged = minimal_landing_staged();
            stage_landing_integration_with_mode(&mut staged, input).expect("stage landing");
            let pkg: serde_json::Value =
                serde_json::from_slice(&staged["package.json"]).expect("parse package.json");
            let expected = format!("{BUILD_LANDING_SCRIPT}{expected_suffix}");
            assert_eq!(pkg["scripts"]["build:landing"], expected);
        }
    }

    #[test]
    fn stage_landing_integration_with_mode_rejects_invalid_mode() {
        let mut staged = minimal_landing_staged();
        let err = stage_landing_integration_with_mode(&mut staged, Some("pricing"))
            .expect_err("invalid mode must fail");
        assert!(matches!(err, KitError::InvalidOption { .. }));
    }

    #[test]
    fn handle_inertia_requests_template_shares_registration_and_telemetry() {
        assert!(HANDLE_INERTIA_REQUESTS_RS.contains(
            "let registration_enabled = crate::modules::registered::registration_enabled();"
        ));
        assert!(HANDLE_INERTIA_REQUESTS_RS.contains(
            "crate::config::telemetry::TelemetryConfig::from_env().to_public_dto("
        ));
        assert!(HANDLE_INERTIA_REQUESTS_RS.contains(
            "props.insert(\"registrationEnabled\", registration_enabled);"
        ));
        assert!(HANDLE_INERTIA_REQUESTS_RS.contains("props.insert(\"telemetry\", telemetry);"));
        assert!(HANDLE_INERTIA_REQUESTS_RS.contains("fn root_view("));
        assert!(HANDLE_INERTIA_REQUESTS_RS.contains("use crate::config::{kit, landing};"));
    }
}
