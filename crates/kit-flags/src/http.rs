//! Authenticated HTTP API routes for flag evaluation and experiment traffic.

use http::StatusCode;
use kit_core::controls::{ExperimentAssignment, ExperimentOutcome, ExperimentSubject};
use kit_core::tenancy::{AccountId, ActorContext, UserId};
use laravel::container::Inject;
use laravel::http::{IntoResponse, Json, Request, Response};
use laravel::routing::{Params, Router};
use serde::Serialize;
use serde_json::{Map, Value, json};

use crate::dto::ExperimentSubjectType;
use crate::error::FlagsError;
use crate::provider::{DEFAULT_ROUTE_PREFIX, PERMISSION_MANAGE, PERMISSION_READ};
use crate::service::{FlagsService, MAX_OUTCOME_VALUE};

/// Register the flags and experiments API routes on `route` at the default
/// prefix.
pub fn register_api_routes(route: &mut Router) {
    register_api_routes_with_prefix(route, DEFAULT_ROUTE_PREFIX);
}

/// Register the flags and experiments API routes under `prefix`.
///
/// Leading `/` is added when missing and trailing `/` is stripped.
pub fn register_api_routes_with_prefix(route: &mut Router, prefix: &str) {
    let trimmed = prefix.trim().trim_end_matches('/');
    let prefix = if trimmed.is_empty() {
        String::new()
    } else if trimmed.starts_with('/') {
        trimmed.to_owned()
    } else {
        format!("/{trimmed}")
    };
    route.get(&format!("{prefix}/flags/evaluate/{{key}}"), evaluate_flag);
    route.post(
        &format!("{prefix}/experiments/{{key}}/assign"),
        assign_experiment,
    );
    route.post(
        &format!("{prefix}/experiments/{{key}}/exposures"),
        record_exposure,
    );
    route.post(
        &format!("{prefix}/experiments/{{key}}/outcomes"),
        record_outcome,
    );
}

async fn evaluate_flag(
    service: Inject<FlagsService>,
    params: Params<String>,
    request: Request,
) -> Response {
    let actor = match require_authenticated(&request) {
        Ok(actor) => actor,
        Err(response) => return response,
    };
    let flag_key = params.0;
    match service
        .evaluate_for_context(&flag_key, actor.user_id, actor.active_account_id)
        .await
    {
        Ok(released) => Json(json!({ "flagKey": flag_key, "released": released })).into_response(),
        Err(error) => flags_error_response(&error),
    }
}

async fn assign_experiment(
    service: Inject<FlagsService>,
    params: Params<String>,
    request: Request,
) -> Response {
    let actor = match require_authenticated(&request) {
        Ok(actor) => actor,
        Err(response) => return response,
    };
    let input = match optional_body_map(&request) {
        Ok(input) => input,
        Err(response) => return response,
    };
    let selection = match resolve_subject(&actor, &input) {
        Ok(selection) => selection,
        Err(response) => return response,
    };
    if selection.requires_permission(&actor, &selection.subject)
        && !actor.has_permission(PERMISSION_READ)
    {
        return error_json(StatusCode::FORBIDDEN, "forbidden");
    }

    let experiment_key = params.0;
    match service
        .assign_inner(&experiment_key, &selection.subject)
        .await
    {
        Ok(assignment) => {
            let assignment = assignment.map(|assignment| {
                let (subject_type, subject_key) = subject_parts(&assignment.subject);
                AssignmentBody {
                    experiment_key: assignment.experiment_key,
                    variant: assignment.variant,
                    subject_type,
                    subject_key,
                }
            });
            Json(json!({ "assignment": assignment })).into_response()
        }
        Err(error) => flags_error_response(&error),
    }
}

async fn record_exposure(
    service: Inject<FlagsService>,
    params: Params<String>,
    request: Request,
) -> Response {
    let actor = match require_authenticated(&request) {
        Ok(actor) => actor,
        Err(response) => return response,
    };
    let input = match optional_body_map(&request) {
        Ok(input) => input,
        Err(response) => return response,
    };
    let selection = match resolve_subject(&actor, &input) {
        Ok(selection) => selection,
        Err(response) => return response,
    };
    let explicit_variant = match string_field(&input, &["variant"], "variant") {
        Ok(variant) => variant,
        Err(response) => return response,
    };
    if let Err(response) = authorize_write(&actor, &selection) {
        return response;
    }
    if explicit_variant.is_some() && !actor.has_permission(PERMISSION_MANAGE) {
        return error_json(StatusCode::FORBIDDEN, "forbidden");
    }

    let experiment_key = params.0;
    let assignment = match explicit_variant {
        Some(variant) => ExperimentAssignment {
            experiment_key: experiment_key.clone(),
            variant,
            subject: selection.subject.clone(),
        },
        None => match service
            .assign_inner(&experiment_key, &selection.subject)
            .await
        {
            Ok(Some(assignment)) => assignment,
            Ok(None) => {
                return error_json(StatusCode::CONFLICT, "experiment is not assigning subjects");
            }
            Err(error) => return flags_error_response(&error),
        },
    };

    match service.record_exposure_inner(&assignment).await {
        Ok(()) => Json(json!({ "ok": true })).into_response(),
        Err(error) => flags_error_response(&error),
    }
}

async fn record_outcome(
    service: Inject<FlagsService>,
    params: Params<String>,
    request: Request,
) -> Response {
    let actor = match require_authenticated(&request) {
        Ok(actor) => actor,
        Err(response) => return response,
    };
    let input = match optional_body_map(&request) {
        Ok(input) => input,
        Err(response) => return response,
    };
    let selection = match resolve_subject(&actor, &input) {
        Ok(selection) => selection,
        Err(response) => return response,
    };
    let explicit_variant = match string_field(&input, &["variant"], "variant") {
        Ok(variant) => variant,
        Err(response) => return response,
    };
    let outcome_key = match string_field(
        &input,
        &["outcomeKey", "outcome_key"],
        "outcomeKey",
    ) {
        Ok(Some(outcome_key)) => outcome_key,
        Ok(None) => return error_json(StatusCode::BAD_REQUEST, "outcomeKey is required"),
        Err(response) => return response,
    };
    let value = match optional_number(&input) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let idempotency_key = match string_field(
        &input,
        &["idempotencyKey", "idempotency_key"],
        "idempotencyKey",
    ) {
        Ok(idempotency_key) => idempotency_key,
        Err(response) => return response,
    };
    if let Err(response) = authorize_write(&actor, &selection) {
        return response;
    }
    if explicit_variant.is_some() && !actor.has_permission(PERMISSION_MANAGE) {
        return error_json(StatusCode::FORBIDDEN, "forbidden");
    }
    let variant = match explicit_variant {
        Some(variant) => variant,
        None => {
            let experiment_key = params.0.clone();
            match service
                .exposed_variant(&experiment_key, &selection.subject)
                .await
            {
                Ok(Some(variant)) => variant,
                Ok(None) => {
                    return error_json(
                        StatusCode::CONFLICT,
                        "subject has no recorded exposure for this experiment",
                    );
                }
                Err(error) => return flags_error_response(&error),
            }
        }
    };
    let outcome = ExperimentOutcome {
        experiment_key: params.0,
        variant,
        subject: selection.subject,
        outcome_key,
        value,
    };

    match service
        .record_outcome_idempotent(&outcome, idempotency_key.as_deref())
        .await
    {
        Ok(recorded) => Json(json!({ "ok": true, "recorded": recorded })).into_response(),
        Err(error) => flags_error_response(&error),
    }
}

// ---------------------------------------------------------------------------
// Request helpers
// ---------------------------------------------------------------------------

struct SubjectSelection {
    subject: ExperimentSubject,
    explicit: bool,
}

impl SubjectSelection {
    fn requires_permission(&self, actor: &ActorContext, subject: &ExperimentSubject) -> bool {
        if !self.explicit {
            return false;
        }
        match subject {
            ExperimentSubject::User(user) => actor.user_id != Some(*user),
            ExperimentSubject::Account(account) => actor.active_account_id != Some(*account),
            ExperimentSubject::Anonymous(_) => true,
        }
    }
}

fn require_authenticated(request: &Request) -> Result<ActorContext, Response> {
    let Some(actor) = request.extension::<ActorContext>() else {
        return Err(error_json(
            StatusCode::UNAUTHORIZED,
            "authentication required",
        ));
    };
    if !actor.is_authenticated() || actor.user_id.is_none() {
        return Err(error_json(
            StatusCode::UNAUTHORIZED,
            "authentication required",
        ));
    }
    Ok(actor.clone())
}

fn optional_body_map(request: &Request) -> Result<Map<String, Value>, Response> {
    let Some(bytes) = request.content() else {
        return Ok(Map::new());
    };
    if bytes.iter().all(|byte| byte.is_ascii_whitespace()) {
        return Ok(Map::new());
    }
    let value: Value = serde_json::from_slice(bytes).map_err(|_| {
        error_json(StatusCode::BAD_REQUEST, "invalid request body")
    })?;
    match value {
        Value::Object(map) => Ok(map),
        _ => Err(error_json(StatusCode::BAD_REQUEST, "invalid request body")),
    }
}

fn string_field(
    input: &Map<String, Value>,
    keys: &[&str],
    label: &str,
) -> Result<Option<String>, Response> {
    let mut found: Option<String> = None;
    for key in keys {
        match input.get(*key) {
            None | Some(Value::Null) => {}
            Some(Value::String(value)) => {
                if found.is_none() {
                    let trimmed = value.trim();
                    if !trimmed.is_empty() {
                        found = Some(trimmed.to_owned());
                    }
                }
            }
            Some(_) => {
                return Err(error_json(
                    StatusCode::BAD_REQUEST,
                    format!("{label} must be a string"),
                ));
            }
        }
    }
    Ok(found)
}

fn optional_number(input: &Map<String, Value>) -> Result<Option<f64>, Response> {
    match input.get("value") {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Number(number)) => {
            let Some(value) = number.as_f64() else {
                return Err(error_json(
                    StatusCode::BAD_REQUEST,
                    "value must be a finite number",
                ));
            };
            if !value.is_finite() || value.abs() > MAX_OUTCOME_VALUE {
                return Err(error_json(
                    StatusCode::BAD_REQUEST,
                    "value must be finite and within [-1e15, 1e15]",
                ));
            }
            Ok(Some(if value == 0.0 { 0.0 } else { value }))
        }
        Some(_) => Err(error_json(
            StatusCode::BAD_REQUEST,
            "value must be a number",
        )),
    }
}

fn authorize_write(actor: &ActorContext, selection: &SubjectSelection) -> Result<(), Response> {
    if actor.has_permission(PERMISSION_MANAGE) {
        return Ok(());
    }
    if matches!(selection.subject, ExperimentSubject::Account(_))
        || selection.requires_permission(actor, &selection.subject)
    {
        return Err(error_json(StatusCode::FORBIDDEN, "forbidden"));
    }
    Ok(())
}

fn resolve_subject(
    actor: &ActorContext,
    input: &Map<String, Value>,
) -> Result<SubjectSelection, Response> {
    let subject_type = string_field(input, &["subjectType", "subject_type"], "subjectType")?;
    let subject_key = string_field(input, &["subjectKey", "subject_key"], "subjectKey")?;
    match (subject_type, subject_key) {
        (None, None) => {
            let Some(user_id) = actor.user_id else {
                return Err(error_json(
                    StatusCode::UNAUTHORIZED,
                    "authentication required",
                ));
            };
            Ok(SubjectSelection {
                subject: ExperimentSubject::User(user_id),
                explicit: false,
            })
        }
        (Some(raw_type), Some(raw_key)) => {
            let subject_type = ExperimentSubjectType::parse(&raw_type).ok_or_else(|| {
                error_json(StatusCode::BAD_REQUEST, "invalid subject type")
            })?;
            let subject = match subject_type {
                ExperimentSubjectType::User => ExperimentSubject::User(
                    UserId::parse(&raw_key)
                        .map_err(|_| error_json(StatusCode::BAD_REQUEST, "invalid subject key"))?,
                ),
                ExperimentSubjectType::Account => ExperimentSubject::Account(
                    AccountId::parse(&raw_key)
                        .map_err(|_| error_json(StatusCode::BAD_REQUEST, "invalid subject key"))?,
                ),
                ExperimentSubjectType::Anonymous => ExperimentSubject::Anonymous(raw_key),
            };
            Ok(SubjectSelection {
                subject,
                explicit: true,
            })
        }
        _ => Err(error_json(
            StatusCode::BAD_REQUEST,
            "subjectType and subjectKey must be provided together",
        )),
    }
}

fn subject_parts(subject: &ExperimentSubject) -> (String, String) {
    match subject {
        ExperimentSubject::Account(account) => {
            ("account".to_owned(), account.as_uuid().to_string())
        }
        ExperimentSubject::User(user) => ("user".to_owned(), user.as_uuid().to_string()),
        ExperimentSubject::Anonymous(key) => ("anonymous".to_owned(), key.clone()),
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct AssignmentBody {
    experiment_key: String,
    variant: String,
    subject_type: String,
    subject_key: String,
}

fn flags_error_response(error: &FlagsError) -> Response {
    error_json(error.status_code(), error.public_message())
}

fn error_json(status: StatusCode, message: impl Into<String>) -> Response {
    (status, Json(json!({ "error": message.into() }))).into_response()
}
