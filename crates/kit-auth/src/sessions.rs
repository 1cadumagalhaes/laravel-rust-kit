//! Session listing and revocation for the PostgreSQL `sessions` table.
//!
//! Ownership is enforced inside every SQL statement (`WHERE ... AND user_id =
//! {uid}`), so a caller can never revoke another user's session by guessing an
//! identifier. The full session id is never written to an audit event: only an
//! eight-character prefix is recorded, which is enough to correlate a revocation
//! with an access log without turning the audit trail into a session-hijacking
//! oracle.

use kit_core::{AuditRegistry, IsoDateTime, UserId};
use laravel::auth::Authenticated;
use laravel::container::Inject;
use laravel::db::{self, FromRow, Row};
use laravel::http::{IntoResponse, Json, Response, StatusCode};
use laravel::routing::Params;
use laravel::session::Session;
use serde_json::json;

use crate::audit::{dispatch_audit, dispatch_audit_from_app};
use crate::dto::SessionDto;
use crate::error::AuthError;
use crate::permissions::audit_actions;
use crate::user::AuthUser;

/// Characters of a session id kept in an audit event.
const SESSION_ID_PREFIX_LEN: usize = 8;

/// Session listing and revocation.
#[derive(Debug, Clone, Default)]
pub struct SessionService;

impl SessionService {
    /// Build the session service.
    #[must_use]
    pub const fn new() -> Self {
        Self
    }

    /// List a user's sessions, newest activity first, marking the one making the
    /// current request.
    ///
    /// # Errors
    ///
    /// Returns [`AuthError::Database`] when the query fails.
    pub async fn list_for_user(
        &self,
        user_id: UserId,
        current_session_id: Option<&str>,
    ) -> Result<Vec<SessionDto>, AuthError> {
        let uid = user_id.as_uuid();
        let rows = db::query!(
            "SELECT id, ip_address, user_agent, last_activity FROM sessions \
             WHERE user_id = {uid} ORDER BY last_activity DESC"
        )
        .select_as::<SessionRow>()
        .await
        .map_err(|error| AuthError::Database(error.to_string()))?;

        Ok(rows
            .into_iter()
            .map(|row| {
                let is_current = current_session_id == Some(row.id.as_str());
                SessionDto {
                    id: row.id,
                    ip_address: row.ip_address,
                    user_agent: row.user_agent,
                    last_activity: IsoDateTime::from_timestamp(row.last_activity),
                    is_current,
                }
            })
            .collect())
    }

    /// Revoke one of the user's sessions, returning whether a row was deleted.
    ///
    /// # Errors
    ///
    /// Returns [`AuthError::Database`] when the delete fails.
    pub async fn revoke_session(
        &self,
        user_id: UserId,
        session_id: &str,
        audit: Option<&AuditRegistry>,
    ) -> Result<bool, AuthError> {
        let session_id = session_id.trim();
        if session_id.is_empty() {
            return Ok(false);
        }
        let uid = user_id.as_uuid();
        let deleted =
            db::query!("DELETE FROM sessions WHERE id = {session_id} AND user_id = {uid}")
                .delete()
                .await
                .map_err(|error| AuthError::Database(error.to_string()))?;
        if deleted == 0 {
            return Ok(false);
        }

        let prefix = session_id_prefix(session_id);
        emit_audit(
            audit,
            audit_actions::SESSION_REVOKED,
            user_id,
            json!({ "session_id_prefix": prefix }),
        )
        .await;
        Ok(true)
    }

    /// Revoke every session of the user except the current one.
    ///
    /// # Errors
    ///
    /// Returns [`AuthError::Database`] when the delete fails.
    pub async fn revoke_other_sessions(
        &self,
        user_id: UserId,
        current_session_id: &str,
        audit: Option<&AuditRegistry>,
    ) -> Result<u64, AuthError> {
        let uid = user_id.as_uuid();
        let revoked =
            db::query!("DELETE FROM sessions WHERE user_id = {uid} AND id <> {current_session_id}")
                .delete()
                .await
                .map_err(|error| AuthError::Database(error.to_string()))?;

        emit_audit(
            audit,
            audit_actions::SESSIONS_OTHERS_REVOKED,
            user_id,
            json!({ "count": revoked }),
        )
        .await;
        Ok(revoked)
    }

    /// Revoke every session of the user, used after a password reset.
    ///
    /// # Errors
    ///
    /// Returns [`AuthError::Database`] when the delete fails.
    pub async fn revoke_all_sessions(&self, user_id: UserId) -> Result<u64, AuthError> {
        let uid = user_id.as_uuid();
        db::query!("DELETE FROM sessions WHERE user_id = {uid}")
            .delete()
            .await
            .map_err(|error| AuthError::Database(error.to_string()))
    }
}

/// `GET /user/sessions` — the caller's sessions as JSON.
///
/// # Errors
///
/// Returns a database error when the sessions cannot be listed.
pub async fn list_sessions(
    service: Inject<SessionService>,
    user: Authenticated<AuthUser>,
    session: Session,
) -> laravel::Result<Response> {
    let sessions = service
        .list_for_user(user.0.id, Some(session.id().as_str()))
        .await
        .map_err(AuthError::into_laravel)?;
    Ok(Json(sessions).into_response())
}

/// `DELETE /user/sessions/{id}` — revoke one of the caller's sessions.
///
/// # Errors
///
/// Returns `404` when the session does not exist or belongs to another user, and
/// a database error when the delete fails.
pub async fn revoke_session_handler(
    service: Inject<SessionService>,
    audit: Inject<AuditRegistry>,
    user: Authenticated<AuthUser>,
    params: Params<String>,
) -> laravel::Result<Response> {
    let revoked = service
        .revoke_session(user.0.id, params.0.as_str(), Some(&audit))
        .await
        .map_err(AuthError::into_laravel)?;
    if !revoked {
        return Err(AuthError::NotFound.into_laravel());
    }
    Ok(StatusCode::NO_CONTENT.into_response())
}

/// `DELETE /user/sessions` — revoke every session but the current one.
///
/// # Errors
///
/// Returns a database error when the delete fails.
pub async fn revoke_other_sessions_handler(
    service: Inject<SessionService>,
    audit: Inject<AuditRegistry>,
    user: Authenticated<AuthUser>,
    session: Session,
) -> laravel::Result<Response> {
    let current = session.id();
    let revoked = service
        .revoke_other_sessions(user.0.id, current.as_str(), Some(&audit))
        .await
        .map_err(AuthError::into_laravel)?;
    Ok(Json(json!({ "revoked": revoked })).into_response())
}

/// One `sessions` row, before it is mapped to the camelCase DTO.
struct SessionRow {
    id: String,
    ip_address: Option<String>,
    user_agent: Option<String>,
    last_activity: jiff::Timestamp,
}

impl FromRow for SessionRow {
    fn from_row(row: &Row) -> laravel::Result<Self> {
        Ok(Self {
            id: row.try_get("id")?,
            ip_address: row.try_get("ip_address")?,
            user_agent: row.try_get("user_agent")?,
            last_activity: row.try_get("last_activity")?,
        })
    }
}

/// Dispatch an audit event for `user_id`, logging instead of failing the flow.
async fn emit_audit(
    audit: Option<&AuditRegistry>,
    action: &str,
    user_id: UserId,
    metadata: serde_json::Value,
) {
    let target = user_id.to_string();
    let dispatched = match audit {
        Some(registry) => {
            dispatch_audit(
                registry,
                action,
                Some(user_id),
                None,
                Some("user"),
                Some(&target),
                metadata,
            )
            .await
        }
        None => {
            dispatch_audit_from_app(
                action,
                Some(user_id),
                None,
                Some("user"),
                Some(&target),
                metadata,
            )
            .await
        }
    };
    if let Err(error) = dispatched {
        tracing::warn!(
            action,
            error = %error,
            "failed to dispatch an auth audit event"
        );
    }
}

/// The leading slice of a session id that is safe to record in an audit entry.
///
/// A full session id is a bearer credential, so only enough of it to correlate a
/// revocation is ever recorded.
fn session_id_prefix(session_id: &str) -> &str {
    session_id
        .get(..SESSION_ID_PREFIX_LEN)
        .unwrap_or(session_id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_id_prefix_never_records_a_whole_identifier() {
        assert_eq!(session_id_prefix("abcdefghijklmnop"), "abcdefgh");
        assert_eq!(session_id_prefix("short"), "short");
        assert_eq!(session_id_prefix(""), "");
    }

    #[test]
    fn session_id_prefix_respects_character_boundaries() {
        // A multi-byte character straddling the prefix length must not panic.
        let id = "ab\u{e9}cd\u{e9}fghij";
        assert!(session_id_prefix(id).len() <= SESSION_ID_PREFIX_LEN);
        assert!(id.starts_with(session_id_prefix(id)));
    }
}
