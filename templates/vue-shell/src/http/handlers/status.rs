//! Public operational status page (`GET /status`).
//!
//! Runs lightweight live checks against the application, database, cache, and
//! mail configuration without leaking DSNs, hostnames, credentials, or raw
//! error strings. Supports both Inertia (`Public/Status`) and JSON monitors
//! (`?format=json` or `Accept: application/json` without `X-Inertia`).
//! Always responds `200 OK` so uptime monitors can inspect `overall: "degraded"`
//! directly from the payload.

use std::time::Duration;

use kit_core::IsoDateTime;
use laravel::http::{IntoResponse, Json, Request, Response, StatusCode};
use laravel::inertia;
use serde::Serialize;
use uuid::Uuid;

use crate::config::kit;

/// Health state reported for each component and the overall service.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ComponentHealth {
    Operational,
    Degraded,
}

/// Public summary for one probed subsystem.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StatusComponentDto {
    pub key: String,
    pub label: String,
    pub status: ComponentHealth,
    pub summary: String,
}

/// Inertia props and JSON payload for `GET /status`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StatusPageProps {
    pub app_name: String,
    pub overall: ComponentHealth,
    pub checked_at: String,
    pub components: Vec<StatusComponentDto>,
}

/// Runs lightweight probes and renders `Public/Status` or JSON.
///
/// # Errors
///
/// Returns a Laravel error only if response serialization fails.
pub async fn show(request: Request) -> laravel::Result<Response> {
    let app_status = ComponentHealth::Operational;
    let db_status = probe_database().await;
    let cache_status = probe_cache().await;
    let mail_config = laravel::config().mail.clone();
    let mail_status = check_mail_readiness(&mail_config.default, mail_config.from.email(), |key| {
        std::env::var(key).ok()
    });

    let components = vec![
        StatusComponentDto {
            key: "app".to_owned(),
            label: "Application".to_owned(),
            status: app_status,
            summary: "Web process is accepting requests.".to_owned(),
        },
        StatusComponentDto {
            key: "database".to_owned(),
            label: "Database".to_owned(),
            status: db_status,
            summary: match db_status {
                ComponentHealth::Operational => "Primary database query succeeded.".to_owned(),
                ComponentHealth::Degraded => "Primary database check did not succeed.".to_owned(),
            },
        },
        StatusComponentDto {
            key: "cache".to_owned(),
            label: "Cache".to_owned(),
            status: cache_status,
            summary: match cache_status {
                ComponentHealth::Operational => "Cache read/write roundtrip succeeded.".to_owned(),
                ComponentHealth::Degraded => "Cache read/write check did not succeed.".to_owned(),
            },
        },
        StatusComponentDto {
            key: "mail".to_owned(),
            label: "Mail".to_owned(),
            status: mail_status,
            summary: match mail_status {
                ComponentHealth::Operational => "Outbound mail configuration is ready.".to_owned(),
                ComponentHealth::Degraded => {
                    "Outbound mail configuration is incomplete.".to_owned()
                }
            },
        },
    ];

    let overall = aggregate_overall(&components);
    let props = StatusPageProps {
        app_name: resolve_app_name(),
        overall,
        checked_at: IsoDateTime::now().to_rfc3339(),
        components,
    };

    if wants_json_response(&request) {
        Ok(Json(props).into_response().with_status(StatusCode::OK))
    } else {
        Ok(inertia::render("Public/Status", props)
            .into_response()
            .with_status(StatusCode::OK))
    }
}

/// Aggregate component health into a single overall status.
#[must_use]
pub fn aggregate_overall(components: &[StatusComponentDto]) -> ComponentHealth {
    if components
        .iter()
        .any(|component| component.status == ComponentHealth::Degraded)
    {
        ComponentHealth::Degraded
    } else {
        ComponentHealth::Operational
    }
}

/// Validate outbound mail configuration readiness without opening sockets.
#[must_use]
pub fn check_mail_readiness<F>(default_mailer: &str, from_email: &str, lookup: F) -> ComponentHealth
where
    F: Fn(&str) -> Option<String>,
{
    let mailer = default_mailer.trim();
    if mailer.is_empty() || mailer.chars().any(char::is_control) {
        return ComponentHealth::Degraded;
    }

    let from = from_email.trim();
    if !has_basic_email_shape(from) {
        return ComponentHealth::Degraded;
    }

    if mailer.eq_ignore_ascii_case("smtp") {
        let host_ok = lookup("SMTP_HOST")
            .or_else(|| lookup("MAIL_HOST"))
            .is_some_and(|value| !value.trim().is_empty() && !value.chars().any(char::is_control));
        if !host_ok {
            return ComponentHealth::Degraded;
        }
    } else if mailer.eq_ignore_ascii_case("resend") {
        let key_ok = lookup("RESEND_API_KEY")
            .is_some_and(|value| !value.trim().is_empty() && !value.chars().any(char::is_control));
        if !key_ok {
            return ComponentHealth::Degraded;
        }
    } else if mailer.eq_ignore_ascii_case("postmark") {
        let token_ok = lookup("POSTMARK_TOKEN")
            .is_some_and(|value| !value.trim().is_empty() && !value.chars().any(char::is_control));
        if !token_ok {
            return ComponentHealth::Degraded;
        }
    }

    ComponentHealth::Operational
}

async fn probe_database() -> ComponentHealth {
    match laravel::db::query!("SELECT 1").scalar::<i32>().await {
        Ok(Some(_)) => ComponentHealth::Operational,
        _ => ComponentHealth::Degraded,
    }
}

async fn probe_cache() -> ComponentHealth {
    let key = format!("health:status:{}", Uuid::now_v7());
    let expected = "ok";
    let put_ok = laravel::cache::put(&key, expected, Duration::from_secs(10))
        .await
        .is_ok();
    let get_ok = if put_ok {
        matches!(
            laravel::cache::get::<String>(&key).await,
            Ok(Some(ref value)) if value == expected
        )
    } else {
        false
    };
    let _ = laravel::cache::forget(&key).await;

    if get_ok {
        ComponentHealth::Operational
    } else {
        ComponentHealth::Degraded
    }
}

fn wants_json_response(request: &Request) -> bool {
    query_param(request.uri().query(), "format") == Some("json")
        || (request.wants_json() && request.header("x-inertia").is_none())
}

fn query_param<'a>(query: Option<&'a str>, name: &str) -> Option<&'a str> {
    query?.split('&').find_map(|pair| {
        let (key, value) = pair.split_once('=')?;
        if key == name { Some(value) } else { None }
    })
}

fn has_basic_email_shape(email: &str) -> bool {
    if email.is_empty() || email.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return false;
    }
    let Some((local, domain)) = email.split_once('@') else {
        return false;
    };
    !local.is_empty() && !domain.is_empty() && !domain.contains('@')
}

fn resolve_app_name() -> String {
    std::env::var("APP_NAME")
        .ok()
        .filter(|v| !v.trim().is_empty() && !v.chars().any(char::is_control))
        .or_else(|| {
            let config = laravel::config();
            let configured = config.app.name.trim();
            if configured.is_empty() {
                None
            } else {
                Some(configured.to_owned())
            }
        })
        .unwrap_or_else(|| kit::APP_NAME.to_owned())
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;

    fn lookup_from(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
        let map: BTreeMap<String, String> = pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect();
        move |key| map.get(key).cloned()
    }

    fn component(key: &str, status: ComponentHealth) -> StatusComponentDto {
        StatusComponentDto {
            key: key.to_owned(),
            label: key.to_owned(),
            status,
            summary: String::new(),
        }
    }

    #[test]
    fn aggregate_overall_returns_degraded_when_any_component_is_degraded() {
        assert_eq!(
            aggregate_overall(&[
                component("app", ComponentHealth::Operational),
                component("database", ComponentHealth::Operational),
            ]),
            ComponentHealth::Operational
        );
        assert_eq!(
            aggregate_overall(&[
                component("app", ComponentHealth::Operational),
                component("cache", ComponentHealth::Degraded),
                component("mail", ComponentHealth::Operational),
            ]),
            ComponentHealth::Degraded
        );
        assert_eq!(aggregate_overall(&[]), ComponentHealth::Operational);
    }

    #[test]
    fn mail_readiness_checks_driver_specific_env_vars() {
        assert_eq!(
            check_mail_readiness("log", "noreply@example.com", lookup_from(&[])),
            ComponentHealth::Operational
        );
        assert_eq!(
            check_mail_readiness("", "noreply@example.com", lookup_from(&[])),
            ComponentHealth::Degraded
        );
        assert_eq!(
            check_mail_readiness("log", "invalid-address", lookup_from(&[])),
            ComponentHealth::Degraded
        );
        assert_eq!(
            check_mail_readiness("smtp", "noreply@example.com", lookup_from(&[])),
            ComponentHealth::Degraded
        );
        assert_eq!(
            check_mail_readiness(
                "smtp",
                "noreply@example.com",
                lookup_from(&[("SMTP_HOST", "smtp.example.com")])
            ),
            ComponentHealth::Operational
        );
        assert_eq!(
            check_mail_readiness(
                "smtp",
                "noreply@example.com",
                lookup_from(&[("MAIL_HOST", "mail.example.com")])
            ),
            ComponentHealth::Operational
        );
        assert_eq!(
            check_mail_readiness("resend", "noreply@example.com", lookup_from(&[])),
            ComponentHealth::Degraded
        );
        assert_eq!(
            check_mail_readiness(
                "resend",
                "noreply@example.com",
                lookup_from(&[("RESEND_API_KEY", "re_test_key")])
            ),
            ComponentHealth::Operational
        );
        assert_eq!(
            check_mail_readiness("postmark", "noreply@example.com", lookup_from(&[])),
            ComponentHealth::Degraded
        );
        assert_eq!(
            check_mail_readiness(
                "postmark",
                "noreply@example.com",
                lookup_from(&[("POSTMARK_TOKEN", "pm_test_token")])
            ),
            ComponentHealth::Operational
        );
    }

    #[test]
    fn status_payload_serializes_in_camel_and_snake_case() {
        let props = StatusPageProps {
            app_name: "Example App".to_owned(),
            overall: ComponentHealth::Degraded,
            checked_at: "2026-12-27T12:00:00Z".to_owned(),
            components: vec![component("database", ComponentHealth::Degraded)],
        };
        let value = serde_json::to_value(&props).expect("serialize status props");
        assert_eq!(value["appName"], "Example App");
        assert_eq!(value["overall"], "degraded");
        assert_eq!(value["checkedAt"], "2026-12-27T12:00:00Z");
        assert_eq!(value["components"][0]["status"], "degraded");
    }
}
