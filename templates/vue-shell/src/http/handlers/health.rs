use laravel::http::{Json, Response, StatusCode};
use serde_json::json;

/// Readiness probe: `200` only when the database answers.
///
/// Liveness stays on `/up`, which the kernel answers before routing and never
/// touches the database. An orchestrator that probes `/ready` therefore never
/// restarts a healthy process because PostgreSQL is briefly unavailable, and
/// never routes traffic to a process that cannot reach it.
pub async fn ready() -> Response {
    match laravel::db::query!("SELECT 1").scalar::<i32>().await {
        Ok(Some(_)) => Response::new(Json(json!({
            "status": "ready",
            "database": "ok",
        }))),
        _ => Response::new(Json(json!({
            "status": "degraded",
            "database": "unavailable",
        })))
        .with_status(StatusCode::SERVICE_UNAVAILABLE),
    }
}
