//! HTTP tenant middleware and handler.
//!
//! The middleware trusts only the [`AuthenticatedUser`] request extension
//! inserted by the authentication layer. The client-supplied `x-account-id`
//! header is a *requested* tenant only; it is never trusted without a matching
//! `account_memberships` row resolved through `app_account_role`.

use laravel::http::{Json, Middleware, Next, Request, Response, StatusCode};
use laravel::routing::Params;
use serde_json::json;
use uuid::Uuid;

use crate::db::membership_role;
use crate::domain::list_projects;
use crate::tenant::{AuthenticatedUser, TenantContext, current_account_id, current_tenant};

/// Middleware that resolves and verifies the active tenant for a request.
pub struct RequireTenant;

impl Middleware for RequireTenant {
    async fn handle(&self, mut request: Request, next: Next) -> laravel::Result<Response> {
        let Some(user) = request.extension::<AuthenticatedUser>().copied() else {
            return Ok(Response::new((
                StatusCode::UNAUTHORIZED,
                "authentication required",
            )));
        };

        let Some(requested) = request.header("x-account-id") else {
            return Ok(Response::new((
                StatusCode::BAD_REQUEST,
                "missing x-account-id header",
            )));
        };

        let Ok(account_id) = Uuid::parse_str(requested.trim()) else {
            return Ok(Response::new((
                StatusCode::BAD_REQUEST,
                "invalid x-account-id header",
            )));
        };

        // Never trust the header alone: verify a real membership row for the
        // authenticated user before attaching tenant context.
        let Some(role) = membership_role(account_id, user.user_id).await? else {
            return Ok(Response::new((
                StatusCode::FORBIDDEN,
                "user is not a member of the requested account",
            )));
        };

        let tenant = TenantContext {
            account_id,
            user_id: user.user_id,
            role,
        };

        laravel::context::add("account_id", account_id.to_string());
        laravel::context::add("tenant", tenant.clone());
        request.extensions_mut().insert(tenant);

        Ok(next.run(request).await)
    }
}

/// Handler used by HTTP tests: returns the resolved tenant context and the
/// tenant-scoped project rows visible through `with_tenant_tx`.
pub async fn tenant_projects_handler() -> laravel::Result<Response> {
    let Some(tenant) = current_tenant() else {
        return Ok(Response::new((
            StatusCode::INTERNAL_SERVER_ERROR,
            "tenant context missing",
        )));
    };

    let projects = list_projects(tenant.account_id).await?;
    let account_id_context = current_account_id();
    let typed_context = current_tenant();

    Ok(Response::new(Json(json!({
        "tenant": tenant,
        "account_id_context": account_id_context,
        "tenant_context": typed_context,
        "projects": projects,
    }))))
}

/// Channel authorization callback for `account.{account_id}.notifications`.
///
/// Membership is resolved through the same `app_account_role` database lookup
/// used by HTTP tenant middleware, so a non-member or cross-tenant subscription
/// is denied even if they know another account's UUID.
pub async fn authorize_account_notifications(
    Params(account_id): Params<String>,
    request: Request,
) -> laravel::Result<bool> {
    let Ok(account_id) = Uuid::parse_str(account_id.trim()) else {
        return Ok(false);
    };

    let Some(user) = request.extension::<AuthenticatedUser>().copied() else {
        return Ok(false);
    };

    Ok(membership_role(account_id, user.user_id).await?.is_some())
}
