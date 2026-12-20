use kit_core::ActorContext;
use laravel::http::{IntoResponse, Json, Redirect, Request, Response, StatusCode};
use laravel::inertia;
use laravel::routing::Params;
use serde_json::{Map, Value, json};

/// Renders the `Analytics/Index` Inertia page.
pub async fn index(request: Request) -> Response {
    let Some(actor) = request.extension::<ActorContext>().cloned() else {
        return unauthenticated_response(&request);
    };
    if !actor.is_authenticated() {
        return unauthenticated_response(&request);
    }

    let query = request.uri().query();
    let range = match query_param(query, "range") {
        Some("7d") => "7d",
        Some("90d") => "90d",
        Some("12m") => "12m",
        _ => "30d",
    };
    let provider = match query_param(query, "provider") {
        Some("stripe") => "stripe",
        Some("woovi") => "woovi",
        Some("polar") => "polar",
        Some("abacate_pay") => "abacate_pay",
        _ => "all",
    };
    let granularity = match query_param(query, "granularity") {
        Some("weekly") => "weekly",
        _ => "daily",
    };

    let props =
        crate::modules::registered::analytics_props_json(&actor, range, provider, granularity)
            .await;
    inertia::render("Analytics/Index", props).into_response()
}

/// Records a demo outcome for the given experiment key.
pub async fn record_experiment_outcome(Params(key): Params<String>, request: Request) -> Response {
    let Some(actor) = request.extension::<ActorContext>().cloned() else {
        return error_json(StatusCode::UNAUTHORIZED, "authentication required");
    };
    if !actor.is_authenticated() {
        return error_json(StatusCode::UNAUTHORIZED, "authentication required");
    }

    let experiment_key = key.trim();
    if experiment_key.is_empty() {
        return error_json(
            StatusCode::UNPROCESSABLE_ENTITY,
            "experiment key is required",
        );
    }

    let body = match parse_optional_object_body(&request) {
        Ok(body) => body,
        Err(response) => return response,
    };

    let raw_outcome = body.get("outcomeKey").or_else(|| body.get("outcome_key"));
    let outcome_key = match raw_outcome {
        None | Some(Value::Null) => "checkout_started".to_owned(),
        Some(Value::String(value)) => {
            let trimmed = value.trim();
            if trimmed.is_empty() {
                "checkout_started".to_owned()
            } else {
                trimmed.to_owned()
            }
        }
        Some(_) => {
            return error_json(
                StatusCode::UNPROCESSABLE_ENTITY,
                "outcomeKey must be a string",
            );
        }
    };

    let recorded = crate::modules::registered::record_demo_experiment_outcome(
        &actor,
        experiment_key,
        &outcome_key,
    )
    .await;

    Json(json!({ "recorded": recorded })).into_response()
}

fn query_param<'a>(query: Option<&'a str>, name: &str) -> Option<&'a str> {
    query?.split('&').find_map(|pair| {
        let (key, value) = pair.split_once('=')?;
        if key == name { Some(value) } else { None }
    })
}

fn parse_optional_object_body(request: &Request) -> Result<Map<String, Value>, Response> {
    let Some(bytes) = request.content() else {
        return Ok(Map::new());
    };
    let text = std::str::from_utf8(bytes)
        .map_err(|_| error_json(StatusCode::BAD_REQUEST, "body must be valid UTF-8"))?;
    if text.trim().is_empty() {
        return Ok(Map::new());
    }
    let value: Value = serde_json::from_str(text)
        .map_err(|_| error_json(StatusCode::BAD_REQUEST, "body must be valid JSON"))?;
    match value {
        Value::Object(map) => Ok(map),
        _ => Err(error_json(
            StatusCode::BAD_REQUEST,
            "body must be a JSON object",
        )),
    }
}

fn unauthenticated_response(request: &Request) -> Response {
    if request.wants_json() && request.header("x-inertia").is_none() {
        error_json(StatusCode::UNAUTHORIZED, "authentication required")
    } else {
        Redirect::to("/login")
            .status(StatusCode::SEE_OTHER)
            .into_response()
    }
}

fn error_json(status: StatusCode, message: &'static str) -> Response {
    (status, Json(json!({ "error": message }))).into_response()
}
