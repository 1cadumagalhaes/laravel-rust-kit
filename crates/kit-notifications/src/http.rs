//! Web routes for `kit-notifications`.
//!
//! Mount [`register_web_routes`] behind authentication and tenant resolution
//! middleware that inserts [`ActorContext`] and [`TenantContext`] into request
//! extensions. Handlers fail closed: missing authentication is `401`, missing
//! tenant context or permission is `403`.

use kit_core::inertia::render_page;
use kit_core::tenancy::{AccountId, ActorContext, TenantContext, UserId};
use laravel::container::Inject;
use laravel::http::{IntoResponse, Json, Request, Response, StatusCode};
use laravel::routing::{Params, Router};
use serde_json::{Map, Value, json};
use uuid::Uuid;

use crate::error::NotificationError;
use crate::provider::{PERMISSION_MANAGE, PERMISSION_READ};
use crate::service::{ListNotificationsQuery, NotificationsService, UpsertPreferenceInput};

/// Register the notification web routes.
pub fn register_web_routes(route: &mut Router) {
    route.get("/notifications", index_page);
    route.get("/notifications/unread-count", unread_count);
    route.get("/notifications/preferences", preferences_page);
    route.post("/notifications/read-all", read_all);
    route.post("/notifications/{id}/read", mark_read);
    route.put("/notifications/preferences", update_preferences);
    route.patch("/notifications/preferences", update_preferences);
}

struct RouteContext {
    account_id: AccountId,
    user_id: UserId,
    can_manage: bool,
}

fn require_context(request: &Request, permission: &str) -> Result<RouteContext, Response> {
    let Some(actor) = request.extension::<ActorContext>() else {
        return Err(error_json(
            StatusCode::UNAUTHORIZED,
            "authentication required",
        ));
    };
    if !actor.is_authenticated() {
        return Err(error_json(
            StatusCode::UNAUTHORIZED,
            "authentication required",
        ));
    }
    let Some(user_id) = actor.user_id else {
        return Err(error_json(
            StatusCode::UNAUTHORIZED,
            "authentication required",
        ));
    };
    let Some(tenant) = request.extension::<TenantContext>() else {
        return Err(error_json(StatusCode::FORBIDDEN, "active account required"));
    };
    if tenant.user_id != user_id {
        return Err(error_json(StatusCode::FORBIDDEN, "forbidden"));
    }
    if let Some(active_account) = actor.active_account_id
        && active_account != tenant.account_id
    {
        return Err(error_json(StatusCode::FORBIDDEN, "forbidden"));
    }
    if !actor.has_permission(permission) {
        return Err(error_json(StatusCode::FORBIDDEN, "forbidden"));
    }
    Ok(RouteContext {
        account_id: tenant.account_id,
        user_id,
        can_manage: actor.has_permission(PERMISSION_MANAGE),
    })
}

async fn index_page(service: Inject<NotificationsService>, request: Request) -> Response {
    let context = match require_context(&request, PERMISSION_READ) {
        Ok(context) => context,
        Err(response) => return response,
    };
    let query = match parse_list_query(&request) {
        Ok(query) => query,
        Err(response) => return response,
    };
    match service
        .index_page_props(
            context.account_id,
            context.user_id,
            query,
            context.can_manage,
        )
        .await
    {
        Ok(props) => render_page(props).into_response(),
        Err(error) => notification_error_response(&error),
    }
}

async fn unread_count(service: Inject<NotificationsService>, request: Request) -> Response {
    let context = match require_context(&request, PERMISSION_READ) {
        Ok(context) => context,
        Err(response) => return response,
    };
    match service
        .unread_count(context.account_id, context.user_id)
        .await
    {
        Ok(count) => Json(json!({ "unreadCount": count })).into_response(),
        Err(error) => notification_error_response(&error),
    }
}

async fn preferences_page(service: Inject<NotificationsService>, request: Request) -> Response {
    let context = match require_context(&request, PERMISSION_READ) {
        Ok(context) => context,
        Err(response) => return response,
    };
    match service
        .preferences_page_props(context.account_id, context.user_id, context.can_manage)
        .await
    {
        Ok(props) => render_page(props).into_response(),
        Err(error) => notification_error_response(&error),
    }
}

async fn mark_read(
    service: Inject<NotificationsService>,
    Params(id): Params<String>,
    request: Request,
) -> Response {
    let context = match require_context(&request, PERMISSION_MANAGE) {
        Ok(context) => context,
        Err(response) => return response,
    };
    let Ok(notification_id) = Uuid::parse_str(&id) else {
        return error_json(StatusCode::NOT_FOUND, "notification not found");
    };
    match service
        .mark_read(context.account_id, context.user_id, notification_id)
        .await
    {
        Ok(dto) => {
            if is_inertia_request(&request) {
                inertia_redirect(service.config().route_prefix.trim_end_matches('/'))
            } else {
                Json(dto).into_response()
            }
        }
        Err(error) => notification_error_response(&error),
    }
}

async fn read_all(service: Inject<NotificationsService>, request: Request) -> Response {
    let context = match require_context(&request, PERMISSION_MANAGE) {
        Ok(context) => context,
        Err(response) => return response,
    };
    let input = match request.content() {
        Some(bytes) if bytes.iter().all(u8::is_ascii_whitespace) => Map::new(),
        Some(bytes) => match serde_json::from_slice::<Map<String, Value>>(bytes) {
            Ok(input) => input,
            Err(_) => {
                return error_json(StatusCode::BAD_REQUEST, "invalid request body");
            }
        },
        None => match request.parse::<Map<String, Value>>() {
            Ok(input) => input,
            Err(_) => {
                return error_json(StatusCode::BAD_REQUEST, "invalid request body");
            }
        },
    };
    let category = match input.get("category") {
        None | Some(Value::Null) => None,
        Some(Value::String(value)) => Some(value.clone()),
        Some(_) => {
            return error_json(
                StatusCode::UNPROCESSABLE_ENTITY,
                "category must be a string",
            );
        }
    };
    match service
        .mark_all_read(context.account_id, context.user_id, category.as_deref())
        .await
    {
        Ok(updated) => {
            if is_inertia_request(&request) {
                return inertia_redirect(service.config().route_prefix.trim_end_matches('/'));
            }
            match service
                .unread_count(context.account_id, context.user_id)
                .await
            {
                Ok(unread) => {
                    Json(json!({ "updated": updated, "unreadCount": unread })).into_response()
                }
                Err(error) => notification_error_response(&error),
            }
        }
        Err(error) => notification_error_response(&error),
    }
}

async fn update_preferences(service: Inject<NotificationsService>, request: Request) -> Response {
    let context = match require_context(&request, PERMISSION_MANAGE) {
        Ok(context) => context,
        Err(response) => return response,
    };
    let input = match request.parse::<Map<String, Value>>() {
        Ok(input) => input,
        Err(_) => {
            return error_json(StatusCode::BAD_REQUEST, "invalid request body");
        }
    };
    let inputs = match parse_preference_inputs(&input) {
        Ok(inputs) => inputs,
        Err(error) => return notification_error_response(&error),
    };
    let result = if inputs.len() == 1 {
        let Some(input) = inputs.into_iter().next() else {
            return error_json(
                StatusCode::UNPROCESSABLE_ENTITY,
                "at least one preference is required",
            );
        };
        service
            .upsert_preference(context.account_id, context.user_id, input)
            .await
            .map(|preference| vec![preference])
    } else {
        service
            .upsert_preferences_batch(context.account_id, context.user_id, inputs)
            .await
    };
    match result {
        Ok(preferences) => {
            if is_inertia_request(&request) {
                let base = service.config().route_prefix.trim_end_matches('/');
                inertia_redirect(&format!("{base}/preferences"))
            } else {
                Json(json!({ "preferences": preferences })).into_response()
            }
        }
        Err(error) => notification_error_response(&error),
    }
}

fn parse_preference_inputs(
    input: &Map<String, Value>,
) -> Result<Vec<UpsertPreferenceInput>, NotificationError> {
    if let Some(value) = input.get("preferences") {
        let Value::Array(items) = value else {
            return Err(NotificationError::InvalidInput(
                "preferences must be an array".to_owned(),
            ));
        };
        if items.is_empty() {
            return Err(NotificationError::InvalidInput(
                "at least one preference is required".to_owned(),
            ));
        }
        let mut inputs = Vec::with_capacity(items.len());
        for item in items {
            let Value::Object(object) = item else {
                return Err(NotificationError::InvalidInput(
                    "each preference must be an object".to_owned(),
                ));
            };
            inputs.push(parse_preference_object(object)?);
        }
        return Ok(inputs);
    }
    Ok(vec![parse_preference_object(input)?])
}

fn parse_preference_object(
    object: &Map<String, Value>,
) -> Result<UpsertPreferenceInput, NotificationError> {
    let category = object
        .get("category")
        .and_then(Value::as_str)
        .ok_or_else(|| NotificationError::InvalidInput("category is required".to_owned()))?;
    let channel = object
        .get("channel")
        .and_then(Value::as_str)
        .ok_or_else(|| NotificationError::InvalidInput("channel is required".to_owned()))?;
    let enabled = match object.get("enabled") {
        Some(value) => parse_bool(value)?,
        None => {
            return Err(NotificationError::InvalidInput(
                "enabled is required".to_owned(),
            ));
        }
    };
    Ok(UpsertPreferenceInput {
        category: category.to_owned(),
        channel: channel.to_owned(),
        enabled,
    })
}

fn parse_bool(value: &Value) -> Result<bool, NotificationError> {
    match value {
        Value::Bool(flag) => Ok(*flag),
        Value::String(text) => match text.to_ascii_lowercase().as_str() {
            "true" | "1" | "on" => Ok(true),
            "false" | "0" | "off" => Ok(false),
            _ => Err(NotificationError::InvalidInput(
                "enabled must be a boolean".to_owned(),
            )),
        },
        _ => Err(NotificationError::InvalidInput(
            "enabled must be a boolean".to_owned(),
        )),
    }
}

fn parse_list_query(request: &Request) -> Result<ListNotificationsQuery, Response> {
    let pairs = query_pairs(request);
    let get = |name: &str| -> Option<String> {
        pairs
            .iter()
            .rev()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.clone())
    };
    let cursor = get("cursor").filter(|value| !value.is_empty());
    let limit = match get("limit") {
        Some(raw) => match raw.parse::<u32>() {
            Ok(value) if value > 0 => Some(value),
            _ => {
                return Err(error_json(
                    StatusCode::UNPROCESSABLE_ENTITY,
                    "invalid limit",
                ));
            }
        },
        None => None,
    };
    let unread_only = match get("unread_only").or_else(|| get("unreadOnly")) {
        None => false,
        Some(raw) => match raw.to_ascii_lowercase().as_str() {
            "" | "0" | "false" | "off" | "no" => false,
            "1" | "true" | "on" | "yes" => true,
            _ => {
                return Err(error_json(
                    StatusCode::UNPROCESSABLE_ENTITY,
                    "invalid unread_only flag",
                ));
            }
        },
    };
    let category = get("category").filter(|value| !value.is_empty());
    Ok(ListNotificationsQuery {
        cursor,
        limit,
        unread_only,
        category,
    })
}

fn query_pairs(request: &Request) -> Vec<(String, String)> {
    let Some(query) = request.uri().query() else {
        return Vec::new();
    };
    query
        .split('&')
        .filter(|part| !part.is_empty())
        .filter_map(|part| {
            let (key, value) = part.split_once('=').unwrap_or((part, ""));
            Some((percent_decode(key)?, percent_decode(value)?))
        })
        .collect()
}

fn percent_decode(input: &str) -> Option<String> {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'+' => {
                out.push(b' ');
                index += 1;
            }
            b'%' => {
                if index + 2 >= bytes.len() {
                    return None;
                }
                let high = hex_value(bytes[index + 1])?;
                let low = hex_value(bytes[index + 2])?;
                out.push((high << 4) | low);
                index += 3;
            }
            byte => {
                out.push(byte);
                index += 1;
            }
        }
    }
    String::from_utf8(out).ok()
}

fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

fn is_inertia_request(request: &Request) -> bool {
    request.header("x-inertia").is_some()
}

fn inertia_redirect(location: &str) -> Response {
    let target = if location.is_empty() { "/" } else { location };
    laravel::http::Redirect::to(target)
        .status(StatusCode::SEE_OTHER)
        .into_response()
}

fn error_json(status: StatusCode, message: &'static str) -> Response {
    (status, Json(json!({ "error": message }))).into_response()
}

fn notification_error_response(error: &NotificationError) -> Response {
    let (status, message) = match error {
        NotificationError::InvalidInput(_) => (
            StatusCode::UNPROCESSABLE_ENTITY,
            "invalid notification input",
        ),
        NotificationError::NotFound => (StatusCode::NOT_FOUND, "notification not found"),
        NotificationError::ChannelConflict(_) => {
            (StatusCode::CONFLICT, "notification channel conflict")
        }
        NotificationError::Forbidden => (StatusCode::FORBIDDEN, "forbidden"),
        NotificationError::Database(_) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            "internal notification error",
        ),
        NotificationError::Broadcast(_) => {
            (StatusCode::BAD_GATEWAY, "notification broadcast failed")
        }
        NotificationError::ExternalChannel { .. } => (
            StatusCode::BAD_GATEWAY,
            "external notification channel failed",
        ),
    };
    error_json(status, message)
}
